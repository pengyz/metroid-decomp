//! 标题密码屏输入状态与密码恢复语义（阶段 2 S5 Task2）。
//!
//! 证据：`docs/spec/stage5-slice5-flow-narrative.md` R5.1/R5.2、旧 core
//! `crates/legacy-core/src/title/mod.rs` 的 `enter_password_body`（核对快照 f922c960）
//! 与 `crates/legacy-core/src/title/bridge.rs` 的 `initialize_game`/`load_password_data`
//! （仅作语义参考，不引入依赖、不复制内存地址）。
//! 状态机只持有语义数据；Sim 负责把恢复结果应用到玩家/世界。

use crate::{AbilitySet, InputIntent, ItemHistory, ItemId, ItemKind, ProgressState};
use game_data::assets;

use crate::content::START_AREA;

/// 密码输入屏的可变状态（24 字符槽 + 5×13 网格光标 + 错误提示计时）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PasswordInputState {
    /// 已输入的 24 个字符索引。
    pub chars: PasswordChars,
    /// 当前输入槽（0..24）。
    pub cursor: u8,
    /// 字符选择网格行（0..5）。
    pub grid_row: u8,
    /// 字符选择网格列（0..13）。
    pub grid_col: u8,
    /// 无效密码错误提示剩余帧数（0 表示不显示）。
    pub error_frames: u16,
}

impl Default for PasswordInputState {
    fn default() -> Self {
        Self::new()
    }
}

impl PasswordInputState {
    /// 空白输入屏初始状态。
    #[must_use]
    pub fn new() -> Self {
        Self {
            chars: PasswordChars::zeroed(),
            cursor: 0,
            grid_row: 0,
            grid_col: 0,
            error_frames: 0,
        }
    }

    /// 清空输入（新流程/重新开始新游戏时调用）。
    pub fn clear(&mut self) {
        *self = Self::new();
    }

    /// 处理一 tick 的非 START 输入边沿：A(jump) 写字符+游标前进、
    /// B(shoot) 游标后退、方向键在 5×13 网格内回绕移动。
    pub fn handle_intent(&mut self, intent: &InputIntent) {
        let changed = intent.changed;
        if changed.jump {
            let ch = PasswordCodec::grid_char(self.grid_row, self.grid_col);
            let slot = usize::from(self.cursor.min(23));
            let mut chars = *self.chars.as_array();
            chars[slot] = ch;
            self.chars = PasswordChars::new(chars);
            self.cursor = (self.cursor + 1) % 24;
        }
        if changed.shoot {
            self.cursor = (self.cursor + 23) % 24;
        }
        // 方向键按按下沿（retrig 与 changed 之一）移动；网格 5 行 × 13 列。
        if intent.changed.right || intent.retrig.right {
            self.grid_col += 1;
            if self.grid_col >= 13 {
                self.grid_col = 0;
                self.grid_row = (self.grid_row + 1) % 5;
            }
        }
        if intent.changed.left || intent.retrig.left {
            if self.grid_col == 0 {
                self.grid_col = 12;
                self.grid_row = (self.grid_row + 4) % 5;
            } else {
                self.grid_col -= 1;
            }
        }
        if intent.changed.down || intent.retrig.down {
            self.grid_row = (self.grid_row + 1) % 5;
        }
        if intent.changed.up || intent.retrig.up {
            self.grid_row = (self.grid_row + 4) % 5;
        }
    }

    /// 当前网格选中的字符。
    #[must_use]
    pub fn selected_char(&self) -> u8 {
        PasswordCodec::grid_char(self.grid_row, self.grid_col)
    }
}

/// 密码校验通过后的结构化恢复数据（尚未写入 Sim/Player）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PasswordRestore {
    /// 装备/能力集合（由 gear 位与导弹能力推导）。
    pub abilities: AbilitySet,
    /// 能量罐数（0..=6）。
    pub energy_tanks: u8,
    /// 导弹上限（已应用旧 `adc` carry-in 语义与 255 饱和）。
    pub max_missiles: u8,
    /// 当前导弹数。
    pub missiles: u8,
    /// 密码位域还原出的唯一道具历史（顺序按道具表 0..59）。
    pub item_history: ItemHistory,
    /// 雕像/桥等持久进度（密码中的 Kraid/Ridley 状态位）。
    pub progress: ProgressState,
    /// 游戏年龄（4 字节，低字节在前）。
    pub samus_age: [u8; 4],
    /// 无装甲/特殊外观标记。
    pub just_in_bailey: bool,
    /// 原密码中的区域字段（6 位 InArea）。
    pub area: u8,
}

impl PasswordRestore {
    /// 新密码恢复后要载入的区域索引（低 4 位；越界时回落到 Brinstar 起始区）。
    #[must_use]
    pub fn area_index(&self) -> u8 {
        let raw = self.area & 15;
        if raw <= 4 {
            raw
        } else {
            START_AREA
        }
    }
}

/// 由 `PasswordData` 还原语义进度（不修改任何运行状态）。
#[must_use]
pub fn restore_from_password(data: &PasswordData) -> PasswordRestore {
    let mut history = ItemHistory::new();
    for item in 0..59usize {
        let byte = data.unique_item_bits[item / 8];
        if byte & (1 << (item % 8)) == 0 {
            continue;
        }
        let Some(word) = assets::item_data_at(item) else {
            continue;
        };
        let low = (word & 255) as u8;
        let high = (word >> 8) as u8;
        let kind_no = high >> 2;
        let Some(kind) = ItemKind::try_from_u8(kind_no) else {
            continue;
        };
        let map_x = ((low >> 5) & 7) | ((high & 3) << 3);
        let map_y = low & 31;
        history.push(ItemId::new(kind, map_x, map_y));
    }

    let mut etanks = 0u8;
    let mut mtanks = 0u8;
    for entry in history.entries() {
        match entry.kind {
            ItemKind::EnergyTank => etanks = etanks.saturating_add(1),
            ItemKind::MissileTank => mtanks = mtanks.saturating_add(1),
            _ => {}
        }
    }
    let energy_tanks = etanks.min(6);

    // 旧 `load_tanks_and_missiles` 的 6502 `adc` carry-in 语义：
    // `c` 先来自 `etank >= 6`；只有 mtank != 0 时在该分支里 `clc` 后循环加 5；
    // Kraid 击败 +75 与 Ridley 击败 +75 沿用前一步的 carry；任一溢出即 255。
    let mut carry = etanks >= 6;
    let mut max_missiles = 0u8;
    if mtanks != 0 {
        carry = false;
        for _ in 0..mtanks {
            let (value, overflow) = adc8(max_missiles, 5, carry);
            max_missiles = value;
            carry = overflow;
        }
    }
    // 旧 `LoadTanksAndMissiles` 以雕像状态字节非零判断 +75（up 位或 defeated 位都算）：
    // `ldy KraidStatueStatus / beq`。不能只看 defeated 位。
    for statue_status in [data.kraid_status, data.ridley_status] {
        if statue_status != 0 {
            let (value, overflow) = adc8(max_missiles, 75, carry);
            if overflow {
                max_missiles = u8::MAX;
                break;
            }
            max_missiles = value;
            carry = overflow;
        }
    }

    let abilities = abilities_from_gear(data.gear, max_missiles, data.missiles);
    let mut progress = ProgressState::new();
    progress.restore_statuses(data.kraid_status, data.ridley_status);

    PasswordRestore {
        abilities,
        energy_tanks,
        max_missiles,
        missiles: data.missiles,
        item_history: history,
        progress,
        samus_age: data.samus_age,
        just_in_bailey: data.just_in_bailey,
        area: data.area,
    }
}

fn adc8(value: u8, addend: u8, carry: bool) -> (u8, bool) {
    let sum = u16::from(value) + u16::from(addend) + u16::from(carry);
    ((sum & 255) as u8, sum > 255)
}

fn abilities_from_gear(gear: u8, max_missiles: u8, missiles: u8) -> AbilitySet {
    let mut abilities = AbilitySet::empty();
    if gear & 1 != 0 {
        abilities = abilities.with(AbilitySet::BOMBS);
    }
    if gear & 2 != 0 {
        abilities = abilities.with(AbilitySet::HIGH_JUMP);
    }
    if gear & 4 != 0 {
        abilities = abilities.with(AbilitySet::LONG_BEAM);
    }
    if gear & 8 != 0 {
        abilities = abilities.with(AbilitySet::SCREW_ATTACK);
    }
    if gear & 16 != 0 {
        abilities = abilities.with(AbilitySet::MORPH_BALL);
    }
    if gear & 32 != 0 {
        abilities = abilities.with(AbilitySet::VARIA_SUIT);
    }
    if gear & 64 != 0 {
        abilities = abilities.with(AbilitySet::WAVE_BEAM);
    }
    if gear & 128 != 0 {
        abilities = abilities.with(AbilitySet::ICE_BEAM);
    }
    // MISSILES 不是 SamusGear 位；可由导弹/导弹罐存在派生，便于语义层判断武器可用。
    if max_missiles > 0 || missiles > 0 {
        abilities = abilities.with(AbilitySet::MISSILES);
    }
    abilities
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Buttons;

    fn intent(changed: Buttons) -> InputIntent {
        InputIntent {
            held: changed,
            changed,
            retrig: changed,
        }
    }

    #[test]
    fn input_a_writes_grid_char_and_advances_cursor_with_wrap() {
        let mut input = PasswordInputState::new();
        input.handle_intent(&intent(Buttons {
            jump: true,
            ..Buttons::none()
        }));
        assert_eq!(input.chars.as_array()[0], 0);
        assert_eq!(input.cursor, 1);

        input.cursor = 23;
        input.grid_col = 1;
        input.handle_intent(&intent(Buttons {
            jump: true,
            ..Buttons::none()
        }));
        assert_eq!(input.chars.as_array()[23], 1);
        assert_eq!(input.cursor, 0);
    }

    #[test]
    fn input_b_wraps_cursor_back_from_zero_to_last_slot() {
        let mut input = PasswordInputState::new();
        input.handle_intent(&intent(Buttons {
            shoot: true,
            ..Buttons::none()
        }));
        assert_eq!(input.cursor, 23);
        input.handle_intent(&intent(Buttons {
            shoot: true,
            ..Buttons::none()
        }));
        assert_eq!(input.cursor, 22);
    }

    #[test]
    fn input_dpad_moves_grid_with_row_and_col_wrap() {
        let mut input = PasswordInputState::new();
        input.grid_row = 4;
        input.grid_col = 12;
        input.handle_intent(&intent(Buttons {
            right: true,
            ..Buttons::none()
        }));
        assert_eq!((input.grid_row, input.grid_col), (0, 0));
        input.handle_intent(&intent(Buttons {
            left: true,
            ..Buttons::none()
        }));
        assert_eq!((input.grid_row, input.grid_col), (4, 12));
        input.grid_col = 5;
        input.handle_intent(&intent(Buttons {
            down: true,
            ..Buttons::none()
        }));
        assert_eq!((input.grid_row, input.grid_col), (0, 5));
        input.handle_intent(&intent(Buttons {
            up: true,
            ..Buttons::none()
        }));
        assert_eq!((input.grid_row, input.grid_col), (4, 5));
    }

    #[test]
    fn restore_counts_tanks_and_applies_gear_bits() {
        // 直接构造带 bit 的 PasswordData，检查 gear→AbilitySet 映射与空历史。
        let data = PasswordData {
            gear: 0b1010_0101,
            missiles: 10,
            kraid_status: 129,
            ridley_status: 130,
            area: 2,
            ..PasswordData::default()
        };
        let restored = restore_from_password(&data);
        assert!(restored.abilities.has(AbilitySet::BOMBS));
        assert!(restored.abilities.has(AbilitySet::LONG_BEAM));
        assert!(restored.abilities.has(AbilitySet::VARIA_SUIT));
        assert!(restored.abilities.has(AbilitySet::ICE_BEAM));
        assert!(restored.abilities.has(AbilitySet::MISSILES));
        assert!(!restored.abilities.has(AbilitySet::WAVE_BEAM));
        assert_eq!(restored.area_index(), 2);
        assert_eq!(restored.energy_tanks, 0);
        assert_eq!(restored.max_missiles, 150);
    }

    #[test]
    fn restore_uses_item_data_for_tank_counts() {
        // 在 Brinstar 道具表里找两个能量罐/导弹罐并置位，验证历史与计数。
        let mut data = PasswordData::default();
        let mut etanks = 0u8;
        let mut mtanks = 0u8;
        for item in 0..59usize {
            let Some(word) = assets::item_data_at(item) else {
                continue;
            };
            let high = ((word >> 8) & 255) as u8;
            match high >> 2 {
                8 if etanks < 1 => {
                    data.unique_item_bits[item / 8] |= 1 << (item % 8);
                    etanks += 1;
                }
                9 if mtanks < 1 => {
                    data.unique_item_bits[item / 8] |= 1 << (item % 8);
                    mtanks += 1;
                }
                _ => {}
            }
        }
        let restored = restore_from_password(&data);
        assert_eq!(restored.energy_tanks, etanks);
        assert_eq!(restored.item_history.len(), 2);
        assert_eq!(restored.max_missiles, 5);
        assert!(!restored.progress.bridge_spawned());
    }

    fn set_tank_bits(data: &mut PasswordData, energy_target: usize, missile_target: usize) {
        let mut etanks = 0usize;
        let mut mtanks = 0usize;
        for item in 0..59usize {
            let Some(word) = assets::item_data_at(item) else {
                continue;
            };
            let high = ((word >> 8) & 255) as u8;
            let is_energy = high >> 2 == 8 && etanks < energy_target;
            let is_missile = high >> 2 == 9 && mtanks < missile_target;
            if is_energy || is_missile {
                data.unique_item_bits[item / 8] |= 1 << (item % 8);
                if is_energy {
                    etanks += 1;
                } else {
                    mtanks += 1;
                }
            }
        }
    }

    #[test]
    fn restore_keeps_carry_quirk_and_up_statue_status_adds_boss_bonus() {
        // 6 能量罐 ⇒ etank>=6 残留 carry=1；无导弹罐且只有雕像 up 位（0x80）时，
        // 旧 `if kraid != 0` 仍会 +75 并带上残留 carry：75+1=76。
        let mut data = PasswordData::default();
        set_tank_bits(&mut data, 6, 0);
        data.kraid_status = 128;
        let restored = restore_from_password(&data);
        assert_eq!(restored.energy_tanks, 6);
        assert_eq!(restored.max_missiles, 76);

        let mut both_up = PasswordData {
            kraid_status: 128,
            ridley_status: 128,
            ..PasswordData::default()
        };
        assert_eq!(restore_from_password(&both_up).max_missiles, 150);
        both_up.unique_item_bits = data.unique_item_bits;
        // 6 能量罐残留 carry=1：Kraid +75+1=76、Ridley +75=151。
        assert_eq!(restore_from_password(&both_up).max_missiles, 151);
    }

    #[test]
    fn restore_preserves_tourian_special_items() {
        let mut data = PasswordData::default();
        // ItemData 53..58 = Zebetite1..5 + MotherBrain。
        for index in 53..=58usize {
            data.unique_item_bits[index / 8] |= 1 << (index % 8);
        }
        let restored = restore_from_password(&data);
        for kind in [
            ItemKind::Zebetite1,
            ItemKind::Zebetite2,
            ItemKind::Zebetite3,
            ItemKind::Zebetite4,
            ItemKind::Zebetite5,
            ItemKind::MotherBrain,
        ] {
            assert!(restored.item_history.contains(&ItemId::new(kind, 0, 0)));
        }
        assert_eq!(restored.item_history.len(), 6);
    }
}

// ---- 自 game-domain::password 合并（D0.2 概念所有权重构） ----
// 密码语义：24 字符输入、18 字节校验与 128-bit 旋转、NAR 特殊串、进度恢复数据。
//
// 证据：`docs/spec/stage5-slice5-flow-narrative.md` §3.1/R5.2、
// `refs/m1disasm/SRC/prg0_title.asm`（ConsolidatePassword / PasswordChecksum /
// UnscramblePassword / PasswordScramble / LoadPasswordChar / ValidatePassword /
// CalculatePassword / LoadPasswordData）、旧 core `crates/legacy-core/src/ui/password.rs`
// 与 `crates/legacy-core/src/title/bridge.rs`（核对快照 f922c960，仅作证据，不引入依赖）。
//
// 本模块是纯数据 + 纯函数：不读内存、不含地址、不含随机源。

/// 密码字符槽数（24 字符 = 6 组 × 4 字符）。
pub const PASSWORD_CHAR_COUNT: usize = 24;
/// 密码字节数（18 字节 = 6 组 × 3 字节）。
pub const PASSWORD_BYTE_COUNT: usize = 18;
/// 唯一道具位域字节数（bit 0..58 有义；bit 59..63 属旧表边界投影）。
pub const PASSWORD_ITEM_BYTES: usize = 8;
/// 年龄字节数（4 字节，低字节在前）。
pub const PASSWORD_AGE_BYTES: usize = 4;
/// 字符选择网格行列。
pub const PASSWORD_GRID_ROWS: usize = 5;
pub const PASSWORD_GRID_COLS: usize = 13;
/// 网格单元数（5×13=65，末格为空白标记 255）。
pub const PASSWORD_GRID_LEN: usize = PASSWORD_GRID_ROWS * PASSWORD_GRID_COLS;
/// NAR 特殊串的 16 个字符索引（`NARPASSWORDTbl`，旧表 00:8E07；末尾补 0 到 16）。
pub const NAR_PASSWORD_TABLE: [u8; 16] = [23, 10, 27, 25, 10, 28, 28, 32, 24, 27, 13, 0, 0, 0, 0, 0];

/// 5×13 字符选择网格（0..=63 为可选字符，末格 255 为空白）。
pub const PASSWORD_GRID: [u8; PASSWORD_GRID_LEN] = [
    0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23, 24, 25, 26, 27, 28, 29, 30,
    31, 32, 33, 34, 35, 36, 37, 38, 39, 40, 41, 42, 43, 44, 45, 46, 47, 48, 49, 50, 51, 52, 53, 54, 55, 56, 57, 58, 59,
    60, 61, 62, 63, 255,
];

/// 24 个密码字符索引（正常值 0..=63；255 表示网格空白格被写入的原始内容）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct PasswordChars(pub [u8; PASSWORD_CHAR_COUNT]);

impl PasswordChars {
    pub const fn new(chars: [u8; PASSWORD_CHAR_COUNT]) -> Self {
        Self(chars)
    }

    /// 24 个零字符（字符索引 0，即显示为 `0`；不是网格空白格的 255）。
    pub const fn zeroed() -> Self {
        Self([0; PASSWORD_CHAR_COUNT])
    }

    pub const fn as_array(&self) -> &[u8; PASSWORD_CHAR_COUNT] {
        &self.0
    }
}

/// 18 个密码字节（寄存器/校验口径；前 16 字节受旋转保护）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct PasswordBytes(pub [u8; PASSWORD_BYTE_COUNT]);

impl PasswordBytes {
    pub const fn new(bytes: [u8; PASSWORD_BYTE_COUNT]) -> Self {
        Self(bytes)
    }

    pub const fn as_array(&self) -> &[u8; PASSWORD_BYTE_COUNT] {
        &self.0
    }
}

/// 从有效密码还原出的进度输入（编码/显示时由进度导出）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct PasswordData {
    /// 唯一道具位域：字节 i 的 bit j = 道具序号 i*8+j（小端位序，LSB 先）。
    pub unique_item_bits: [u8; PASSWORD_ITEM_BYTES],
    /// 区域号（6 位，旧密码用低 6 位）。
    pub area: u8,
    /// 装备位（8 个能力位）。
    pub gear: u8,
    /// 当前导弹数。
    pub missiles: u8,
    /// 游戏年龄（4 字节，低字节在前）。
    pub samus_age: [u8; PASSWORD_AGE_BYTES],
    /// 无装甲/特殊外观标记。
    pub just_in_bailey: bool,
    /// Kraid 雕像状态语义位（bit7 已抬起，bit0 已击败）。
    pub kraid_status: u8,
    /// Ridley 雕像状态语义位（bit7 已抬起，bit1 已击败）。
    pub ridley_status: u8,
}

/// 密码校验结果。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PasswordValidation {
    /// 校验失败（或输入包含非字符但校验和不匹配）。
    Invalid,
    /// 正常有效密码及其解码数据。
    Valid(PasswordData),
    /// 未激活 NAR 时命中 NAR 特殊串（跳过旋转；数据为直接分组结果，仅作诊断）。
    /// 激活后恢复路径必须跳过数据恢复（原版 `LoadPasswordData` 在 NAR 激活时跳过）。
    NarPassword(PasswordData),
}

/// 密码编解码与校验（对应 ConsolidatePassword / PasswordChecksum /
/// UnscramblePassword / PasswordScramble / ValidatePassword）。
pub struct PasswordCodec;

impl PasswordCodec {
    /// 24 字符 → 18 字节：每 4 字符 3 字节，6 组。
    pub fn consolidate(chars: &PasswordChars) -> PasswordBytes {
        let c = &chars.0;
        let mut out = [0u8; PASSWORD_BYTE_COUNT];
        for i in 0..6usize {
            let y = i * 4;
            out[i * 3] = (c[y] << 2) | (c[y + 1] >> 4);
            out[i * 3 + 1] = ((c[y + 1] & 15) << 4) | (c[y + 2] >> 2);
            out[i * 3 + 2] = ((c[y + 2] << 6) & 192) | c[y + 3];
        }
        PasswordBytes(out)
    }

    /// 18 字节 → 24 字符（LoadPasswordChar，编码显示面）。
    pub fn characters(bytes: &PasswordBytes) -> PasswordChars {
        let b = &bytes.0;
        let mut out = [0u8; PASSWORD_CHAR_COUNT];
        for i in 0..6usize {
            let y = i * 3;
            out[i * 4] = b[y] >> 2;
            out[i * 4 + 1] = ((b[y] & 3) << 4) | (b[y + 1] >> 4);
            out[i * 4 + 2] = ((b[y + 1] & 15) << 2) | (b[y + 2] >> 6);
            out[i * 4 + 3] = b[y + 2] & 63;
        }
        PasswordChars(out)
    }

    /// 校验和：字节 0..=16 的和（低 8 位，溢出丢弃）。
    pub fn checksum(bytes: &PasswordBytes) -> u8 {
        let sum: u16 = bytes.0[..=16].iter().map(|&b| b as u16).sum();
        sum as u8
    }

    /// 编码面 128-bit 右旋，轮数 = 字节 16（0 视为 256 轮）。
    pub fn scramble(bytes: &mut PasswordBytes) {
        let rounds = Self::rounds(bytes.0[16]);
        for _ in 0..rounds {
            rotate_right(&mut bytes.0);
        }
    }

    /// 解码面 128-bit 左旋，轮数 = 字节 16（0 视为 256 轮）。
    pub fn unscramble(bytes: &mut PasswordBytes) {
        let rounds = Self::rounds(bytes.0[16]);
        for _ in 0..rounds {
            rotate_left(&mut bytes.0);
        }
    }

    /// 按 5×13 网格的 (row, col) 取字符；行/列分别钳到末行/末列（与旧 asm 的
    /// `row.min(4)` / `col.min(12)` 一致），不是越界整格空白；输入回绕由调用方负责。
    pub fn grid_char(row: u8, col: u8) -> u8 {
        let index = (row as usize).min(PASSWORD_GRID_ROWS - 1) * PASSWORD_GRID_COLS
            + (col as usize).min(PASSWORD_GRID_COLS - 1);
        PASSWORD_GRID[index]
    }

    /// 校验 24 字符并解码数据。
    ///
    /// - `!nar_active` 且前 16 字符命中 NAR 表 → `NarPassword`（跳过旋转，保真旧 quirk）；
    /// - 否则先左旋（解码方向）再比较 checksum，不符合返回 `Invalid`。
    pub fn validate(chars: &PasswordChars, nar_active: bool) -> PasswordValidation {
        let mut bytes = Self::consolidate(chars);
        if !nar_active && chars.0[..16] == NAR_PASSWORD_TABLE[..] {
            return PasswordValidation::NarPassword(parse_data(&bytes));
        }
        Self::unscramble(&mut bytes);
        if Self::checksum(&bytes) == bytes.0[17] {
            PasswordValidation::Valid(parse_data(&bytes))
        } else {
            PasswordValidation::Invalid
        }
    }

    /// `validate` 的别名（解码入口；返回数据或失败原因）。
    pub fn decode(chars: &PasswordChars, nar_active: bool) -> PasswordValidation {
        Self::validate(chars, nar_active)
    }

    /// 由进度数据生成密码字符（确定性测试/简化入口，固定种子 1；正式导出必须使用
    /// `encode_with_seed`，由调用方按随机源选取低 4 位非 0 的种子字节）。
    pub fn encode(data: &PasswordData) -> PasswordChars {
        Self::encode_with_seed(data, 1)
    }

    /// 由进度数据 + 旋转种子字节生成密码字符（种子低 4 位应为非 0，由调用方按随机源选取）。
    pub fn encode_with_seed(data: &PasswordData, seed: u8) -> PasswordChars {
        let mut bytes = [0u8; PASSWORD_BYTE_COUNT];
        bytes[..8].copy_from_slice(&data.unique_item_bits);
        bytes[8] = (data.area & 63) | if data.just_in_bailey { 128 } else { 0 };
        bytes[9] = data.gear;
        bytes[10] = data.missiles;
        bytes[11..15].copy_from_slice(&data.samus_age);
        bytes[15] = (data.kraid_status & 128)
            | ((data.kraid_status & 1) << 6)
            | ((data.ridley_status & 128) >> 2)
            | ((data.ridley_status & 2) << 3);
        bytes[16] = seed;
        let mut packed = PasswordBytes(bytes);
        packed.0[17] = Self::checksum(&packed);
        Self::scramble(&mut packed);
        Self::characters(&packed)
    }

    fn rounds(seed: u8) -> usize {
        if seed == 0 {
            256
        } else {
            seed as usize
        }
    }
}

fn parse_data(bytes: &PasswordBytes) -> PasswordData {
    let b = &bytes.0;
    let mut unique_item_bits = [0u8; PASSWORD_ITEM_BYTES];
    unique_item_bits.copy_from_slice(&b[..8]);
    let mut samus_age = [0u8; PASSWORD_AGE_BYTES];
    samus_age.copy_from_slice(&b[11..15]);
    let statue_bits = b[15];
    PasswordData {
        unique_item_bits,
        area: b[8] & 63,
        gear: b[9],
        missiles: b[10],
        samus_age,
        just_in_bailey: (b[8] & 128) != 0,
        kraid_status: (statue_bits & 128) | ((statue_bits & 64) >> 6),
        ridley_status: ((statue_bits & 32) << 2) | ((statue_bits & 16) >> 3),
    }
}

/// 128-bit 左旋（字节 0..=15；旧 UnscramblePassword 单轮）。
fn rotate_left(bytes: &mut [u8; PASSWORD_BYTE_COUNT]) {
    let first_high = bytes[0] >> 7;
    for i in 0..16usize {
        let carry = if i < 15 { bytes[i + 1] >> 7 } else { first_high };
        bytes[i] = (bytes[i] << 1) | carry;
    }
}

/// 128-bit 右旋（字节 0..=15；旧 PasswordScramble 单轮）。
fn rotate_right(bytes: &mut [u8; PASSWORD_BYTE_COUNT]) {
    let last_low = bytes[15] & 1;
    for i in (0..16usize).rev() {
        let carry = if i > 0 { (bytes[i - 1] & 1) << 7 } else { last_low << 7 };
        bytes[i] = (bytes[i] >> 1) | carry;
    }
}

#[cfg(test)]
mod domain_tests {
    use super::*;

    fn sample_data() -> PasswordData {
        PasswordData {
            unique_item_bits: [1, 2, 4, 8, 16, 32, 64, 128],
            area: 17,
            gear: 127,
            missiles: 255,
            samus_age: [7, 11, 13, 17],
            just_in_bailey: true,
            kraid_status: 129,
            ridley_status: 130,
        }
    }

    #[test]
    fn grid_has_expected_layout() {
        assert_eq!(PASSWORD_GRID.len(), 65);
        for i in 0..64usize {
            assert_eq!(PASSWORD_GRID[i], i as u8);
        }
        assert_eq!(PASSWORD_GRID[64], 255);
        assert_eq!(PasswordCodec::grid_char(0, 0), 0);
        assert_eq!(PasswordCodec::grid_char(4, 12), 255);
        assert_eq!(PasswordCodec::grid_char(9, 0), 52);
        assert_eq!(PasswordCodec::grid_char(9, 99), 255);
    }

    #[test]
    fn consolidate_group0_manual_and_all_ff() {
        let mut chars = [0u8; 24];
        chars[0] = 19;
        chars[1] = 30;
        chars[2] = 28;
        chars[3] = 29;
        let bytes = PasswordCodec::consolidate(&PasswordChars(chars));
        assert_eq!(bytes.0[0], (19u8 << 2) | (30 >> 4));
        assert_eq!(bytes.0[1], ((30u8 & 15) << 4) | (28 >> 2));
        assert_eq!(bytes.0[2], ((28u8 << 6) & 192) | 29);
        let all_ff = PasswordCodec::consolidate(&PasswordChars([255; 24]));
        assert!(all_ff.0.iter().all(|&b| b == 255));
    }

    #[test]
    fn checksum_includes_byte_sixteen_and_wraps() {
        let zero = PasswordBytes([0; 18]);
        assert_eq!(PasswordCodec::checksum(&zero), 0);
        let ff = PasswordBytes([255; 18]);
        assert_eq!(PasswordCodec::checksum(&ff), 239);
        let mut bytes = PasswordBytes([0; 18]);
        bytes.0[16] = 9;
        assert_eq!(PasswordCodec::checksum(&bytes), 9);
    }

    #[test]
    fn scramble_unscramble_are_inverse_for_all_seed_edges() {
        for seed in [0u8, 1, 7, 15, 128, 255] {
            let mut bytes = PasswordBytes([1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, seed, 200]);
            let original = bytes;
            PasswordCodec::scramble(&mut bytes);
            PasswordCodec::unscramble(&mut bytes);
            assert_eq!(bytes, original, "seed {}", seed);
        }
    }

    #[test]
    fn encode_decode_roundtrip_preserves_fields() {
        let data = sample_data();
        for seed in [0u8, 1, 6, 15, 231, 255] {
            let chars = PasswordCodec::encode_with_seed(&data, seed);
            assert_eq!(
                PasswordCodec::validate(&chars, false),
                PasswordValidation::Valid(data),
                "seed {}",
                seed
            );
        }
    }

    #[test]
    fn encode_preserves_statue_bit_order() {
        // 旧 CalculatePassword: Kraid bit7→PB15 bit7, bit0→PB15 bit6;
        // Ridley bit7→PB15 bit5, bit1→PB15 bit4；LoadPasswordData 逆映射。
        let mut data = PasswordData::default();
        data.kraid_status = 128;
        data.ridley_status = 2;
        let chars = PasswordCodec::encode(&data);
        let pb = PasswordCodec::consolidate(&chars);
        let mut canonical = pb;
        PasswordCodec::unscramble(&mut canonical);
        assert_eq!(canonical.0[15], 128 | 16);
        assert_eq!(PasswordCodec::validate(&chars, false), PasswordValidation::Valid(data));
        data.kraid_status = 1;
        data.ridley_status = 128;
        let chars = PasswordCodec::encode(&data);
        let mut canonical = PasswordCodec::consolidate(&chars);
        PasswordCodec::unscramble(&mut canonical);
        assert_eq!(canonical.0[15], 64 | 32);
        assert_eq!(PasswordCodec::validate(&chars, false), PasswordValidation::Valid(data));
    }

    #[test]
    fn nar_string_short_circuits_validation_until_activated() {
        let mut chars = [63u8; 24];
        chars[..16].copy_from_slice(&NAR_PASSWORD_TABLE);
        let validation = PasswordCodec::validate(&PasswordChars(chars), false);
        assert!(matches!(validation, PasswordValidation::NarPassword(_)));
        let active = PasswordCodec::validate(&PasswordChars(chars), true);
        assert!(!matches!(active, PasswordValidation::NarPassword(_)));
    }

    #[test]
    fn zero_password_is_valid_and_matches_nar_active_checksum_path() {
        let zero = PasswordChars([0; 24]);
        assert_eq!(
            PasswordCodec::validate(&zero, false),
            PasswordValidation::Valid(PasswordData::default())
        );
        assert_eq!(
            PasswordCodec::validate(&zero, true),
            PasswordValidation::Valid(PasswordData::default())
        );
    }

    #[test]
    fn corrupt_checksum_is_invalid() {
        let chars = PasswordChars([0; 24]);
        let mut bytes = PasswordCodec::consolidate(&chars);
        bytes.0[17] = 1;
        let mut encoded = PasswordBytes(bytes.0);
        PasswordCodec::scramble(&mut encoded);
        let bad = PasswordCodec::characters(&encoded);
        assert_eq!(PasswordCodec::validate(&bad, false), PasswordValidation::Invalid);
        assert_eq!(
            PasswordCodec::validate(&PasswordChars([255; 24]), false),
            PasswordValidation::Invalid
        );
    }

    #[test]
    fn justin_bailey_reference_vector_decodes_expected_fields() {
        // 旧 core/ui/password.rs tests_real_rules::justin_bailey_anchor 铁证向量。
        let chars = PasswordChars([
            19, 30, 28, 29, 18, 23, 11, 10, 18, 21, 14, 34, 63, 63, 63, 63, 63, 63, 63, 63, 63, 63, 63, 63,
        ]);
        let validation = PasswordCodec::validate(&chars, false);
        let data = match validation {
            PasswordValidation::Valid(data) => data,
            other => panic!("expected valid, got {:?}", other),
        };
        assert_eq!(data.unique_item_bits, [166, 243, 142, 164, 185, 101, 36, 169]);
        assert_eq!(data.area, 17);
        assert_eq!(data.gear, 127);
        assert_eq!(data.missiles, 255);
        assert_eq!(data.samus_age, [255; 4]);
        assert!(data.just_in_bailey);
        assert_eq!(data.kraid_status, 129);
        assert_eq!(data.ridley_status, 130);
    }

    #[test]
    fn consolidate_and_characters_roundtrip_for_byte_vectors() {
        let chars = PasswordChars([
            19, 30, 28, 29, 18, 23, 11, 10, 18, 21, 14, 34, 63, 63, 63, 63, 63, 63, 63, 63, 63, 63, 63, 63,
        ]);
        let bytes = PasswordCodec::consolidate(&chars);
        let back = PasswordCodec::characters(&bytes);
        assert_eq!(back, chars);
    }
}
