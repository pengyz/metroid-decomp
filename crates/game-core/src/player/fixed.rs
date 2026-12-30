//! Q8.8 有符号速度字节对（原 `player.rs` 内 `Fixed`，拆分自 `player` 模块）。

/// Q8.8 有符号速度的字节对（高字节整数部、低字节小数部）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Fixed {
    pub(super) int: u8,
    pub(super) frac: u8,
}

impl Fixed {
    pub const ZERO: Self = Self { int: 0, frac: 0 };

    /// 以整数像素构造 Q8.8 速度（小数部为 0）。
    pub fn from_int(int: i8) -> Self {
        Self {
            int: int as u8,
            frac: 0,
        }
    }

    /// 以二补码 Q8.8 的 `(int, frac)` 构造；值 = `int + frac/256`（`frac` 恒为正小数部）。
    /// 例：`Fixed::new(2, 205)` = +2.8008；负向等值用 `Fixed::new(-3, 51)` = −2.8008。
    pub const fn new(int: i8, frac: u8) -> Self {
        Self { int: int as u8, frac }
    }

    /// 原始 Q8.8 有符号值（`int_part()*256 + frac`），供小数余量累计使用。
    pub fn q8(self) -> i16 {
        self.int_part() as i16 * 256 + i16::from(self.frac)
    }

    /// 有符号整数部（像素/tick 的整数部分）。
    pub fn int_part(&self) -> i32 {
        i32::from(self.int as i8)
    }

    pub(super) fn clear(&mut self) {
        self.int = 0;
        self.frac = 0;
    }

    pub(super) fn is_negative(&self) -> bool {
        self.int & 128 != 0
    }

    pub(super) fn int_byte(&self) -> u8 {
        self.int
    }

    pub(super) fn frac_byte(&self) -> u8 {
        self.frac
    }

    /// 只写整数部，保留小数部（`SetSamusJump` / 空中水平控制只写整数部）。
    pub(super) fn set_int(&mut self, int: i8) {
        self.int = int as u8;
    }
}
