//! game-core::memmap::page1_residual_face —— **页 1 残余两段（198 B）的 typed 声明层**（#168）。
//!
//! 【这一面是什么】NES RAM 页 1 里两段 asm **没有字段语义**的字节，长期挂在 `nes-map` 的
//! Undeclared 上（`docs/spec/undeclared-slice2.md` 的段 H 与段 G）：
//! - `$0100-$0105`（6 B，段 H）：页 1 头部，`constants_ram.asm:826` 的 `.enum $0106` 之前。
//!   **唯一写者**是 `ClearSamusStats ;07:C578` 的 16 B 清零循环（`ldy #$0F / lda #$00 /
//!   @loop 07:C57C sta $0100,y / dey / bpl`，`prg7_engine.asm:1428-1439`，ROM 字节
//!   `07:C57C`=`99 00 01`）；越出本段的 `$0106-$010F` 已各有归属（Health 8 B、
//!   `StackPage` 8 B），所以本面只认领清零窗口的前 6 B。**没有任何读点**，不能证明是
//!   6 个字段 ⇒ 按不透明保留区处理（语义 C 级）。
//! - `$0110-$01CF`（192 B，段 G）：页 1 空档。全 asm **0 处显式访问**
//!   （`grep -rnE '\$01[1-9A-F][0-9A-F]\b' refs/m1disasm/SRC/*.asm | grep -v '\.word'` 为空）；
//!   只有 `jsr` 隐式压栈能触到页 1，而实测栈最深 `$01D7`，到不了本段 ⇒ 语义 C 级。
//!
//! 【证据级别】访问 A（ROM 字节 + asm 行号 / 0 命中可复跑）；语义 C（无命名、无读点），
//! 因此字段一律 `_todo_`，遵守 AGENTS §3.2「不确定含义就保留 `_todo_`」。
//! 运行时旁证：现格式（2272 B）trace 里两段全是 0（`undeclared-slice2.md` §2.2 的统计脚本，
//! 10071/10071 份非零只发生在 `$01D0` 以上的栈段）。
//!
//! 【为什么不声明 `$01D0-$01FF`】段 S 是 6502 硬件栈（`Startup 07:C01A` 的 `dex/txs` 置 S=$FF，
//! 每帧随调用深度变，实测 41 B 深）。Rust 没有 6502 栈模型，声明 `Owner` 后 `project()`
//! 必须给出这 48 B 的权威值而做不到；而 `nes_map_check.py` 的棘轮只许 `Unmodeled` 下降、
//! `ephemeral` 又不计 Owner，改判会破坏四态等式 ⇒ 按 `#155`/`#97` 的裁定继续留 Undeclared。
//!
//! 【风险】把 G 整段登记 Owner 后，将来若在 G 内发现真实字段，需要**拆分既有 Owner span**，
//! 那要单独的门禁裁定（`nes_map_check.py --write` 禁止既有 Owner span 变形）。当前 G 零访问、
//! 零命名，短期内不会再动，故按 `spare_face.rs` 的先例登记。
//!
//! 【不变量】本模块只提供按需解码视图，不持有跨帧状态；字节真源仍是 `storage`。
//! `decode`/`encode` 以 `&0x7FF` 镜像视图访问，与 `snapshot_nes()` 同源同值。

use crate::memmap::nesmap::{NesMapped, NesSpan, SpanKey};
use crate::memmap::storage::NesImage;

/// `$0100-$0105`：页 1 头部，`ClearSamusStats` 清零窗口的前 6 B（语义 C 级）。
pub const HEAD_BASE: u16 = 0x0100;
/// 见 [`HEAD_BASE`]。
pub const HEAD_LEN: usize = 6;

/// `$0110-$01CF`：页 1 空档，全 asm 0 处显式访问（语义 C 级）。
pub const GAP_BASE: u16 = 0x0110;
/// 见 [`GAP_BASE`]。
pub const GAP_LEN: usize = 0x01D0 - 0x0110;

/// 本面两段合计字节数（`nes-map` 的 Owner 应因此净增这么多）。
pub const FACE_LEN: usize = HEAD_LEN + GAP_LEN;

/// 页 1 残余面（C 级：字段语义待考）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Page1ResidualFace {
    /// `$0100-$0105`（6 B，C 级：`ClearSamusStats` 清零窗口的前半段，无独立读写者）。
    pub _todo_0100: [u8; HEAD_LEN],
    /// `$0110-$01CF`（192 B，C 级：页 1 空档，0 处显式访问）。
    pub _todo_0110: [u8; GAP_LEN],
}

impl Default for Page1ResidualFace {
    fn default() -> Self {
        Self {
            _todo_0100: [0; HEAD_LEN],
            _todo_0110: [0; GAP_LEN],
        }
    }
}

impl Page1ResidualFace {
    /// 该地址是否落在本面两段之内。
    pub fn contains(addr: u16) -> bool {
        Self::segment_of(addr).is_some()
    }

    /// 地址落在哪一段：`(段基址, 段长)`。
    fn segment_of(addr: u16) -> Option<(u16, usize)> {
        let segs: [(u16, usize); 2] = [(HEAD_BASE, HEAD_LEN), (GAP_BASE, GAP_LEN)];
        segs.into_iter()
            .find(|&(base, len)| addr >= base && (addr as usize) < base as usize + len)
    }

    /// 从 2 KB RAM 视图解出本面（越界缺失按 0 填）。
    pub fn decode(ram: &[u8]) -> Self {
        let mut face = Self::default();
        for (i, b) in face._todo_0100.iter_mut().enumerate() {
            *b = ram[((HEAD_BASE as usize + i) & 0x7FF)];
        }
        for (i, b) in face._todo_0110.iter_mut().enumerate() {
            *b = ram[((GAP_BASE as usize + i) & 0x7FF)];
        }
        face
    }

    /// 写回 2 KB RAM 视图（只触碰本面两段）。
    pub fn encode(&self, ram: &mut [u8]) {
        for (i, b) in self._todo_0100.iter().enumerate() {
            ram[(HEAD_BASE as usize + i) & 0x7FF] = *b;
        }
        for (i, b) in self._todo_0110.iter().enumerate() {
            ram[(GAP_BASE as usize + i) & 0x7FF] = *b;
        }
    }

    /// 面内索引化访问：`addr` 必须落在本面内，否则 `None`。
    pub fn get_byte(&self, addr: u16) -> Option<u8> {
        let (base, _) = Self::segment_of(addr)?;
        let off = (addr - base) as usize;
        Some(match base {
            HEAD_BASE => self._todo_0100[off],
            _ => self._todo_0110[off],
        })
    }

    /// 面内索引化写入：`addr` 不在本面内则返回 `false` 且不落值。
    pub fn set_byte(&mut self, addr: u16, value: u8) -> bool {
        let Some((base, _)) = Self::segment_of(addr) else {
            return false;
        };
        let off = (addr - base) as usize;
        match base {
            HEAD_BASE => self._todo_0100[off] = value,
            _ => self._todo_0110[off] = value,
        }
        true
    }
}

impl NesMapped for Page1ResidualFace {
    const DISCRIMINATOR: Option<u16> = None;

    /// 两段各一条 `Owner` span（H 与 G 不连续，不合并成一条，避免假装连续）。
    const SPANS: &'static [(NesSpan, SpanKey)] = &[
        (NesSpan::value(HEAD_BASE, HEAD_LEN as u16), SpanKey::Owner),
        (NesSpan::value(GAP_BASE, GAP_LEN as u16), SpanKey::Owner),
    ];

    fn project(&self, out: &mut NesImage) {
        self.encode(&mut out.ram);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn image() -> NesImage {
        NesImage {
            ram: [0u8; 0x800],
            wram: [0u8; 0x2000],
        }
    }

    #[test]
    fn face_geometry_matches_page1_boundaries() {
        assert_eq!(FACE_LEN, 198, "两段合计必须 198 B（6 + 192）");
        assert_eq!(HEAD_BASE, 0x0100);
        assert_eq!(HEAD_BASE as usize + HEAD_LEN - 1, 0x0105, "H 止于 $0105");
        assert_eq!(GAP_BASE, 0x0110);
        assert_eq!(
            GAP_BASE as usize + GAP_LEN - 1,
            0x01CF,
            "G 止于 $01CF（$01D0 起是 6502 栈，本卡不声明）"
        );
    }

    #[test]
    fn spans_cover_two_segments_without_overlap() {
        let mut covered = Vec::new();
        for (span, key) in Page1ResidualFace::SPANS {
            assert!(matches!(key, SpanKey::Owner), "两段都必须登记 Owner");
            for a in span.start..span.start + span.len {
                covered.push(a);
            }
        }
        covered.sort_unstable();
        let before = covered.len();
        covered.dedup();
        assert_eq!(before, covered.len(), "span 之间不得重叠");
        assert_eq!(covered.len(), FACE_LEN, "span 覆盖必须恰好等于面长");
    }

    #[test]
    fn byte_accessors_cover_exactly_the_two_segments() {
        let mut face = Page1ResidualFace::default();
        let mut covered = 0usize;
        for a in 0u16..0x0800 {
            let inside = Page1ResidualFace::contains(a);
            assert_eq!(
                inside,
                face.get_byte(a).is_some(),
                "contains 与 get_byte 必须同判"
            );
            if inside {
                covered += 1;
                assert!(face.set_byte(a, (a & 0xFF) as u8));
                assert_eq!(face.get_byte(a), Some((a & 0xFF) as u8));
            } else {
                assert!(!face.set_byte(a, 0xAA), "面外地址不得被写入");
            }
        }
        assert_eq!(covered, FACE_LEN);
    }

    #[test]
    fn each_segment_has_a_working_read_write_path() {
        // 段 H：首尾两字节各写一次，再经 decode 复原。
        let mut face = Page1ResidualFace::default();
        assert!(face.set_byte(HEAD_BASE, 0x5A));
        assert!(face.set_byte(HEAD_BASE + HEAD_LEN as u16 - 1, 0xA5));
        let mut ram = [0u8; 0x800];
        face.encode(&mut ram);
        let back = Page1ResidualFace::decode(&ram);
        assert_eq!(back.get_byte(HEAD_BASE), Some(0x5A));
        assert_eq!(back.get_byte(HEAD_BASE + HEAD_LEN as u16 - 1), Some(0xA5));

        // 段 G：首、中、尾三字节，边界地址必须精确落在段内。
        let mut face = Page1ResidualFace::default();
        for (addr, v) in [
            (GAP_BASE, 0x01),
            (GAP_BASE + 0x60, 0x60),
            (GAP_BASE + GAP_LEN as u16 - 1, 0xFF),
        ] {
            assert!(face.set_byte(addr, v), "{addr:#06X} 必须落在 G 内");
            assert_eq!(face.get_byte(addr), Some(v));
        }
        let mut ram = [0u8; 0x800];
        face.encode(&mut ram);
        assert_eq!(ram[GAP_BASE as usize], 0x01);
        assert_eq!(ram[GAP_BASE as usize + 0x60], 0x60);
        assert_eq!(ram[GAP_BASE as usize + GAP_LEN - 1], 0xFF);
        assert_eq!(ram[0x0106], 0, "写 G 不得溢出到 $0106");
    }

    #[test]
    fn neighbours_are_not_claimed() {
        // $0106-$010F 已有 Health/SamPage 归属，$01D0+ 是栈，$00FF 属页 0 尾段。
        for a in [0x00FFu16, 0x0106, 0x010F, 0x01D0, 0x01FF, 0x0200] {
            assert!(
                !Page1ResidualFace::contains(a),
                "{a:#06X} 不得被本面认领"
            );
        }
    }

    #[test]
    fn face_round_trip_is_byte_exact() {
        for seed in [0u8, 0xFF, 0x37, 0x91] {
            let mut ram = [0u8; 0x800];
            let mut v = seed.wrapping_mul(31).wrapping_add(7);
            for b in ram.iter_mut() {
                v = v.wrapping_mul(37).wrapping_add(11);
                *b = v;
            }
            let face = Page1ResidualFace::decode(&ram);
            let mut out = [0u8; 0x800];
            face.encode(&mut out);
            for a in 0u16..0x0800 {
                if Page1ResidualFace::contains(a) {
                    assert_eq!(
                        out[a as usize], ram[a as usize],
                        "面内 {a:#06X} 往返必须逐字节相等"
                    );
                } else {
                    assert_eq!(out[a as usize], 0, "面外 {a:#06X} 不得被写");
                }
            }
        }
    }

    #[test]
    fn project_writes_only_this_face() {
        let mut ram = [0u8; 0x800];
        for (i, b) in ram.iter_mut().enumerate() {
            *b = (i & 0xFF) as u8;
        }
        let face = Page1ResidualFace::decode(&ram);
        let mut img = image();
        face.project(&mut img);
        for a in 0u16..0x0800 {
            if Page1ResidualFace::contains(a) {
                assert_eq!(img.ram[a as usize], ram[a as usize]);
            } else {
                assert_eq!(img.ram[a as usize], 0, "project 只写本面两段");
            }
        }
    }
}
