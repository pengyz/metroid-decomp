//! 共享脚本/TAS 调度解析：P1+P2 双玩家键形（现代测试台/产品共用）。
//!
//! 帧号 1-based；窗口重叠按位或。不同时解析只供 legacy 宿主的房间/内存注入参数
//! （它们留在 legacy 宿主，不进入本层）。

use game_platform::PadState;

/// 一段按键窗口（帧号 1-based，闭区间；`end = None` 表示到脚本结束）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KeyWindow {
    pub start: u64,
    pub end: Option<u64>,
    pub pad: PadState,
    pub pad2: PadState,
}

/// 整份脚本：按帧号取按键；窗口未覆盖的帧=无按键。
#[derive(Debug, Default, Clone)]
pub struct Script {
    windows: Vec<KeyWindow>,
}

/// 解析一行 `起始-结束 KEYS [KEYS2]`（第二手柄可选，默认 NONE）。
pub fn parse_line(line: &str) -> Result<Option<KeyWindow>, String> {
    let line = line.trim();
    if line.is_empty() || line.starts_with('#') {
        return Ok(None);
    }
    let mut it = line.split_whitespace();
    let range = it.next().ok_or_else(|| format!("缺帧区间：{line:?}"))?;
    let keys = it.next().unwrap_or("NONE");
    let keys2 = it.next().unwrap_or("NONE");
    if let Some(rest) = it.next() {
        return Err(format!("多余字段 {rest:?}（格式：`起始-结束 KEYS [KEYS2]`）"));
    }
    let (a, b) = range
        .split_once('-')
        .ok_or_else(|| format!("帧区间要写成 `起始-结束`：{range:?}"))?;
    let start: u64 = a.parse().map_err(|_| format!("起始帧不是整数：{a:?}"))?;
    if start == 0 {
        return Err("帧号从 1 开始（1-based）".into());
    }
    let end = if b.trim().is_empty() {
        None
    } else {
        let e: u64 = b.parse().map_err(|_| format!("结束帧不是整数：{b:?}"))?;
        if e < start {
            return Err(format!("结束帧 {e} 小于起始帧 {start}"));
        }
        Some(e)
    };
    Ok(Some(KeyWindow {
        start,
        end,
        pad: parse_keys(keys)?,
        pad2: parse_keys(keys2)?,
    }))
}

/// `RIGHT+A` → PadState（大小写不敏感；`NONE`/`-` = 空）。
pub fn parse_keys(spec: &str) -> Result<PadState, String> {
    let mut p = PadState::default();
    if spec.eq_ignore_ascii_case("NONE") || spec == "-" {
        return Ok(p);
    }
    for k in spec.split('+') {
        if k.is_empty() {
            return Err(format!("按键段为空：{spec:?}"));
        }
        let k = k.to_ascii_uppercase();
        p = match k.as_str() {
            "A" => p.with(PadState::A, true),
            "B" => p.with(PadState::B, true),
            "SELECT" => p.with(PadState::SELECT, true),
            "START" => p.with(PadState::START, true),
            "UP" => p.with(PadState::UP, true),
            "DOWN" => p.with(PadState::DOWN, true),
            "LEFT" => p.with(PadState::LEFT, true),
            "RIGHT" => p.with(PadState::RIGHT, true),
            other => {
                return Err(format!(
                    "未知按键 {other:?}（可用 A/B/SELECT/START/UP/DOWN/LEFT/RIGHT）"
                ))
            }
        };
    }
    Ok(p)
}

/// TAS 调度表（`.sched`）→ `Script` + frames。
///
/// 支持 `name <n>`、`frames <n>`、`joy <frame> <hex>`、`joy1 <frame> <hex>`、
/// `joy2 <frame> <hex>`（第二玩家）。解析失败带行号，不静默丢帧。
pub fn parse_tas_sched(text: &str) -> Result<(Script, u64), String> {
    let mut windows = Vec::new();
    let mut frames: u64 = 0;
    for (i, line) in text.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let mut it = line.split_whitespace();
        match it.next() {
            Some("name") => {
                if it.next().is_none() {
                    return Err(format!("第 {} 行：name 缺名字", i + 1));
                }
            }
            Some("frames") => {
                let n = it
                    .next()
                    .ok_or_else(|| format!("第 {} 行：frames 缺数值", i + 1))?;
                frames = n
                    .parse()
                    .map_err(|_| format!("第 {} 行：frames 不是整数 {n:?}", i + 1))?;
            }
            Some(k @ ("joy" | "joy1" | "joy2")) => {
                let f = it
                    .next()
                    .ok_or_else(|| format!("第 {} 行：{k} 缺帧号", i + 1))?;
                let frame: u64 = f
                    .parse()
                    .map_err(|_| format!("第 {} 行：帧号不是整数 {f:?}", i + 1))?;
                if frame == 0 {
                    return Err(format!("第 {} 行：帧号从 1 开始（1-based）", i + 1));
                }
                let hex = it
                    .next()
                    .ok_or_else(|| format!("第 {} 行：{k} 缺键位", i + 1))?;
                let digits = hex.trim_start_matches("0x").trim_start_matches("0X");
                let bits = u8::from_str_radix(digits, 16)
                    .map_err(|_| format!("第 {} 行：键位不是 16 进制 {hex:?}", i + 1))?;
                if let Some(rest) = it.next() {
                    return Err(format!("第 {} 行：多余字段 {rest:?}", i + 1));
                }
                let (pad, pad2) = if k == "joy2" {
                    (PadState::default(), PadState { bits })
                } else {
                    (PadState { bits }, PadState::default())
                };
                windows.push(KeyWindow {
                    start: frame,
                    end: Some(frame),
                    pad,
                    pad2,
                });
            }
            Some(other) => return Err(format!("第 {} 行：未识别的调度指令 {other:?}", i + 1)),
            None => {}
        }
    }
    if frames == 0 {
        frames = windows.iter().map(|w| w.start).max().unwrap_or(0);
    }
    Ok((Script { windows }, frames))
}

impl Script {
    pub fn parse(text: &str) -> Result<Self, String> {
        let mut windows = Vec::new();
        for (i, line) in text.lines().enumerate() {
            if let Some(w) = parse_line(line).map_err(|e| format!("第 {} 行：{e}", i + 1))? {
                windows.push(w);
            }
        }
        Ok(Self { windows })
    }

    /// 取 P1 按键（多窗口按位或）。
    pub fn pad_at(&self, frame: u64) -> PadState {
        self.pads_at(frame).0
    }

    /// 取 P2 按键（多窗口按位或）。
    pub fn pad2_at(&self, frame: u64) -> PadState {
        self.pads_at(frame).1
    }

    /// 取 `(P1, P2)` 按键；帧号 1-based。
    pub fn pads_at(&self, frame: u64) -> (PadState, PadState) {
        let mut p1 = PadState::default();
        let mut p2 = PadState::default();
        for w in &self.windows {
            let in_start = frame >= w.start;
            let in_end = w.end.map_or(true, |e| frame <= e);
            if in_start && in_end {
                p1.bits |= w.pad.bits;
                p2.bits |= w.pad2.bits;
            }
        }
        (p1, p2)
    }

    pub fn windows(&self) -> &[KeyWindow] {
        &self.windows
    }
}
