// 槽级时间线：FCEUX 2KB/帧 dump 与 Rust state.jsonl 的逐帧逐槽对照，自动指认首个翻转槽+字段。
//
// 本模块由 `src/bin/slot_timeline.rs` 以 `#[path]` 引入；不依赖 crate 内其它模块，
// 以便在只允许写这三个文件的卡里独立演进。

use std::collections::BTreeMap;

pub const SLOT_BASE: u16 = 0x0400;
pub const SLOT_STRIDE: u16 = 16;

/// 槽内要输出的字段（偏移, 名字）。`data05..data0A` 与 y/x/anim 均按 0x0400+16*slot+off 取。
pub const SLOT_FIELDS: &[(u16, &str)] = &[
    (0x00, "y"),
    (0x03, "x"),
    (0x05, "data05"),
    (0x06, "data06"),
    (0x07, "data07"),
    (0x09, "data09"),
    (0x0A, "data0A"),
];

pub fn field_addr(slot: u8, off: u16) -> u16 {
    SLOT_BASE + SLOT_STRIDE * slot as u16 + off
}

/// 解析 FCEUX 无头 dump：每帧 2048 字节，f1 从偏移 0 开始；字节数非 2048 的整数倍即 fail-loud。
pub fn parse_dump(bytes: &[u8]) -> Result<Vec<Vec<u8>>, String> {
    if bytes.is_empty() {
        return Err("dump 为空".into());
    }
    if bytes.len() % 2048 != 0 {
        return Err(format!(
            "dump 长度 {} 不是 2048 的整数倍（缺帧或截断）",
            bytes.len()
        ));
    }
    Ok(bytes.chunks(2048).map(|c| c.to_vec()).collect())
}

#[derive(Debug, Clone)]
pub struct StateRow {
    pub frame: u32,
    pub page: Option<Vec<u8>>, // $0400-$04FF（256B）
}

/// 解析 Rust state.jsonl：每行 `{"f":N,"w":{"iram":"<1792B hex>",...}}`；坏 JSON/坏 hex 报行号。
pub fn parse_state_jsonl(text: &str) -> Result<Vec<StateRow>, String> {
    let mut out = Vec::new();
    for (i, line) in text.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let v: serde_json::Value = serde_json::from_str(line)
            .map_err(|e| format!("state 第 {} 行 JSON 解析失败: {e}", i + 1))?;
        let frame = v
            .get("f")
            .and_then(|x| x.as_u64())
            .ok_or_else(|| format!("state 第 {} 行缺 f", i + 1))? as u32;
        let iram = v
            .get("w")
            .and_then(|w| w.get("iram"))
            .and_then(|x| x.as_str());
        let page = match iram {
            Some(hex) => {
                if hex.len() != 1792 * 2 {
                    return Err(format!(
                        "state 第 {} 行 iram 长度 {} != 3584",
                        i + 1,
                        hex.len()
                    ));
                }
                let mut page = Vec::with_capacity(256);
                for addr in 0x0400u16..=0x04FF {
                    let idx = ((addr - 0x0100) as usize) * 2;
                    page.push(
                        u8::from_str_radix(&hex[idx..idx + 2], 16)
                            .map_err(|e| format!("state 第 {} 行 iram hex 坏: {e}", i + 1))?,
                    );
                }
                Some(page)
            }
            None => None,
        };
        out.push(StateRow { frame, page });
    }
    if out.is_empty() {
        return Err("state 文件没有可解析行".into());
    }
    out.sort_by_key(|r| r.frame);
    Ok(out)
}

#[derive(Debug, Clone)]
pub struct Row {
    pub frame: u32,
    pub slot: u8,
    pub field: &'static str,
    pub addr: u16,
    pub emu: Option<u8>,
    pub rust: Option<u8>,
}

impl Row {
    pub fn diff(&self) -> bool {
        match (self.emu, self.rust) {
            (Some(a), Some(b)) => a != b,
            _ => false,
        }
    }
}

pub struct Matrix {
    pub rows: Vec<Row>,
    pub emu_frames: u32,
    pub rust_frames: usize,
    pub missing_rust: Vec<u32>,
}

/// 生成 [start,end] 内的逐帧逐槽矩阵；`only_diff` 只保留两侧都有且不等的行。
pub fn build_matrix(
    dump: &[Vec<u8>],
    states: &[StateRow],
    slots: std::ops::RangeInclusive<u8>,
    start: u32,
    end: u32,
    only_diff: bool,
    rust_phase: u32,
) -> Matrix {
    let by_frame: BTreeMap<u32, &StateRow> = states.iter().map(|r| (r.frame, r)).collect();
    let mut rows = Vec::new();
    let mut missing_rust = Vec::new();
    let mut cur_slot = *slots.start();
    while cur_slot <= *slots.end() {
        for f in start..=end {
            let emu = dump.get((f - 1) as usize);
            let st = f
                .checked_sub(rust_phase)
                .and_then(|g| by_frame.get(&g).copied());
            if st.is_none() {
                missing_rust.push(f);
            }
            for (off, name) in SLOT_FIELDS {
                let addr = field_addr(cur_slot, *off);
                let ridx = (addr - SLOT_BASE) as usize; // rust 页覆盖 $0400-$04FF；dump 是整帧 2048B
                let e = emu.map(|page| page[addr as usize]);
                let r = st.and_then(|s| s.page.as_ref().map(|p| p[ridx]));
                let row = Row {
                    frame: f,
                    slot: cur_slot,
                    field: name,
                    addr,
                    emu: e,
                    rust: r,
                };
                if !only_diff || row.diff() {
                    rows.push(row);
                }
            }
        }
        cur_slot += 1;
    }
    Matrix {
        rows,
        emu_frames: dump.len() as u32,
        rust_frames: states.len(),
        missing_rust,
    }
}

pub struct FirstFlip {
    pub frame: u32,
    pub entries: Vec<Row>,
    pub window: Vec<Row>,
}

/// 首个出现差值的帧；entries=该帧所有有值且不等的行；window=该帧前2后2的对照行（仅差值行）。
pub fn first_flip(matrix: &Matrix) -> Option<FirstFlip> {
    let frame = matrix
        .rows
        .iter()
        .filter(|r| r.diff())
        .map(|r| r.frame)
        .min()?;
    let entries: Vec<Row> = matrix
        .rows
        .iter()
        .filter(|r| r.frame == frame && r.diff())
        .cloned()
        .collect();
    let window: Vec<Row> = matrix
        .rows
        .iter()
        .filter(|r| r.frame + 2 >= frame && r.frame <= frame + 2 && r.diff())
        .cloned()
        .collect();
    Some(FirstFlip {
        frame,
        entries,
        window,
    })
}

pub fn csv(rows: &[Row]) -> String {
    let mut s = String::from("frame,slot,field,addr,emu,rust,diff\n");
    for r in rows {
        let fmt = |v: Option<u8>| v.map(|x| format!("{x}")).unwrap_or_default();
        s.push_str(&format!(
            "{},{},{},{:#06x},{},{},{}\n",
            r.frame,
            r.slot,
            r.field,
            r.addr,
            fmt(r.emu),
            fmt(r.rust),
            r.diff() as u8
        ));
    }
    s
}
