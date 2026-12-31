//! 区域调色板持久状态与 NES 调色板字节解码（原 `game-render-nes::present` 共享到现代投影层）。
//!
//! 调色板流来自已安装内容资产（`content_content_assets::palette_stream`），未安装时回退 `game-data`。

use crate::content_assets;
use game_render::Rgb;

/// 区域号 → 区域调色板流所在存储块（语义化 `AREA_TO_ROM_BANK`）。
fn palette_bank(area: u8) -> Option<usize> {
    match area {
        0 => Some(1),
        1 => Some(2),
        2 => Some(4),
        3 => Some(3),
        4 => Some(5),
        _ => None,
    }
}

/// 区域调色板持久状态：旧 NMI 以 `$3F00-$3F1F` 的 32 字节硬件状态累积
/// `Palette00`-`Palette05` 等部分写入流。先从 `Palette00` 初始化，再按请求值
/// 把对应 `PaletteNN` 流叠加到同一份 32 字节上，避免部分写入流（如只写
/// `$3F12` 2 字节的 `Palette01`、写 `$3F00` 16B + `$3F14` 12B 的 `Palette05`）
/// 被当作完整调色板从 0 解码导致背景色崩溃。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RoomPalette {
    bank: usize,
    bytes: [u8; 32],
}

/// 把区域调色板流 `(bank, index)` 的 `$3F00-$3F1F` 写入记录叠加到 32 字节状态。
pub(crate) fn apply_palette_stream(bytes: &mut [u8; 32], bank: usize, index: usize) -> bool {
    let Some(data) = content_assets::palette_stream(bank, index) else {
        return false;
    };
    let Some((records, _)) = game_data::parse_vram_struct(data) else {
        return false;
    };
    for rec in records {
        match rec {
            game_data::VramRecord::Data { ppu_addr, data } => {
                if !(0x3F00..=0x3F1F).contains(&ppu_addr) {
                    continue;
                }
                let mut pos = usize::from(ppu_addr - 0x3F00);
                for b in data {
                    if pos < bytes.len() {
                        bytes[pos] = b;
                    }
                    pos += 1;
                }
            }
            game_data::VramRecord::Repeat { ppu_addr, reps, value } => {
                if !(0x3F00..=0x3F1F).contains(&ppu_addr) {
                    continue;
                }
                let mut pos = usize::from(ppu_addr - 0x3F00);
                for _ in 0..reps {
                    if pos < bytes.len() {
                        bytes[pos] = value;
                    }
                    pos += 1;
                }
            }
        }
    }
    true
}

pub(crate) fn colors_from_palette_bytes(bytes: &[u8; 32]) -> ([[Rgb; 4]; 4], [[Rgb; 4]; 4], Rgb) {
    let color = |raw: u8| {
        let c = game_data::render::render_data::NES_PALETTE[usize::from(raw & 0x3F)];
        Rgb {
            r: c[0],
            g: c[1],
            b: c[2],
        }
    };
    let mut bg = [[Rgb::default(); 4]; 4];
    let mut sp = [[Rgb::default(); 4]; 4];
    for g in 0..4 {
        for i in 0..4 {
            bg[g][i] = color(bytes[g * 4 + i]);
            sp[g][i] = color(bytes[16 + g * 4 + i]);
        }
    }
    let backdrop = bg[0][0];
    (bg, sp, backdrop)
}

impl RoomPalette {
    /// 以区域 `Palette00` 初始化 32 字节持久调色板状态。
    #[must_use]
    pub fn for_area(area: u8) -> Option<Self> {
        let bank = palette_bank(area)?;
        let mut bytes = [0u8; 32];
        if !apply_palette_stream(&mut bytes, bank, 0) {
            return None;
        }
        Some(Self { bank, bytes })
    }

    /// 按区域当前调色板请求（0 表示初始 `Palette00`；非 0 按旧 1 基索引取
    /// 第 `request-1` 项）把流叠加到持久状态。区域变化时先重载该区 `Palette00`。
    pub fn apply_request(&mut self, area: u8, palette_request: u8) -> bool {
        let Some(bank) = palette_bank(area) else {
            return false;
        };
        if bank != self.bank {
            let Some(reloaded) = Self::for_area(area) else {
                return false;
            };
            *self = reloaded;
        }
        let index = if palette_request == 0 {
            0
        } else {
            usize::from(palette_request - 1)
        };
        apply_palette_stream(&mut self.bytes, self.bank, index)
    }

    /// 持久 32 字节的只读视图（`$3F00-$3F1F` 原始颜色索引）。
    #[must_use]
    pub fn bytes(&self) -> &[u8; 32] {
        &self.bytes
    }

    /// 解码为 4 组背景色、4 组精灵色与底色。
    #[must_use]
    pub fn colors(&self) -> ([[Rgb; 4]; 4], [[Rgb; 4]; 4], Rgb) {
        colors_from_palette_bytes(&self.bytes)
    }
}

/// 区域当前房间调色板：`palette_request` 为区域调色板请求值（0 表示初始
/// `Palette00`；非 0 按旧 1 基索引取第 `request-1` 项，例如 `Palette05` 为 6）。
/// 先加载该区 `Palette00` 再把请求流叠加到同一 32 字节状态。
///
/// 区域号越界、请求越界或资产缺失返回 `None`。
pub fn room_palette_for_area(area: u8, palette_request: u8) -> Option<([[Rgb; 4]; 4], [[Rgb; 4]; 4], Rgb)> {
    let mut palette = RoomPalette::for_area(area)?;
    if !palette.apply_request(area, palette_request) {
        return None;
    }
    Some(palette.colors())
}

/// 起始房间（Brinstar room 9）的区域调色板：读取 Brinstar 区域调色板流首项
/// （旧房间加载的 Palette00 对应项）。
pub fn brinstar_room_palette() -> Option<([[Rgb; 4]; 4], [[Rgb; 4]; 4], Rgb)> {
    RoomPalette::for_area(0).map(|palette| palette.colors())
}
