//! OAM 影子页（`$0200-$02FF`，64 槽 × 4 B）的**类型真源**（无逻辑侧依赖）。
//!
//! 证据（A 级）：`refs/m1disasm/SRC/constants_ram.asm` `SpriteRAM ; 06:0200`
//! 是 256 B 页；槽布局 `OAM[slot*4 + {0,1,2,3}] = {Y, tile, attributes, X}`。
//! 形态纪律：真相面保留 `[u8; 0x100]` 页，`OamEntry` 只是 4 B 槽的语义视图。
//! `NesMapped` 投影与 `Manager` 取页入口在 `game-core` 适配层实现。

/// OAM 页基址（`SpriteRAM=$0200`）。
pub const OAM_BASE: u16 = 0x0200;
/// OAM 页字节数（64 槽 × 4 B）。
pub const OAM_LEN: usize = 0x100;
/// 槽数。
pub const OAM_SLOTS: usize = 64;
/// 每槽字节数（Y/tile/attributes/X）。
pub const OAM_STRIDE: usize = 4;

/// 单个精灵槽的 4 字节语义视图（顺序即硬件 OAM 字节序）。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct OamEntry {
    /// Y 坐标（PPU 侧带 +1 行偏置，渲染层处理）。
    pub y: u8,
    /// 图案号。
    pub tile: u8,
    /// 属性（调色板/翻转/优先级）。
    pub attr: u8,
    /// X 坐标。
    pub x: u8,
}

impl OamEntry {
    pub fn to_bytes(self) -> [u8; OAM_STRIDE] {
        [self.y, self.tile, self.attr, self.x]
    }

    pub fn from_bytes(b: [u8; OAM_STRIDE]) -> Self {
        Self {
            y: b[0],
            tile: b[1],
            attr: b[2],
            x: b[3],
        }
    }
}

/// OAM 页 typed 真源（`$0200-$02FF`）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OamShadow {
    page: [u8; OAM_LEN],
}

impl OamShadow {
    /// 整页（渲染腿/对拍腿的直接消费面）。
    pub fn page(&self) -> &[u8; OAM_LEN] {
        &self.page
    }

    /// 从整页字节构造（`restore_mss` 回灌用；调用方保证页长）。
    pub fn from_page(page: [u8; OAM_LEN]) -> Self {
        Self { page }
    }

    /// 页内字节（偏移按 0xFF 回绕）。
    pub fn get(&self, off: usize) -> u8 {
        self.page[off & 0xFF]
    }

    pub fn set(&mut self, off: usize, v: u8) {
        self.page[off & 0xFF] = v;
    }

    /// 槽视图（越界槽按 64 回绕）。
    pub fn entry(&self, slot: usize) -> OamEntry {
        let base = (slot & (OAM_SLOTS - 1)) * OAM_STRIDE;
        OamEntry {
            y: self.page[base],
            tile: self.page[base + 1],
            attr: self.page[base + 2],
            x: self.page[base + 3],
        }
    }

    pub fn set_entry(&mut self, slot: usize, e: OamEntry) {
        let base = (slot & (OAM_SLOTS - 1)) * OAM_STRIDE;
        self.page[base..base + OAM_STRIDE].copy_from_slice(&e.to_bytes());
    }

    /// 整页填充（`ClearSpriteRam` 的 `$F0` 初始化）。
    pub fn clear(&mut self, fill: u8) {
        self.page = [fill; OAM_LEN];
    }

    /// 地址 → 字节（不在本域返回 `None`）。
    pub fn get_byte(&self, addr: u16) -> Option<u8> {
        let off = addr.wrapping_sub(OAM_BASE) as usize;
        if off < OAM_LEN {
            Some(self.page[off])
        } else {
            None
        }
    }

    /// 字节 → 地址（不在本域返回 `false`）。
    pub fn set_byte(&mut self, addr: u16, v: u8) -> bool {
        let off = addr.wrapping_sub(OAM_BASE) as usize;
        if off < OAM_LEN {
            self.page[off] = v;
            true
        } else {
            false
        }
    }

    /// 迁入 typed 的地址清单。
    pub fn addrs() -> impl Iterator<Item = u16> {
        (0..OAM_LEN as u16).map(|i| OAM_BASE + i)
    }
}

impl Default for OamShadow {
    fn default() -> Self {
        Self {
            page: [0u8; OAM_LEN],
        }
    }
}
