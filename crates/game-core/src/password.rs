//! 标题密码屏输入状态与密码恢复语义（阶段 2 S5 Task2）。
//!
//! 证据：`docs/spec/stage5-slice5-flow-narrative.md` R5.1/R5.2、旧 core
//! `crates/legacy-core/src/title/mod.rs` 的 `enter_password_body`（核对快照 f922c960）
//! 与 `crates/legacy-core/src/title/bridge.rs` 的 `initialize_game`/`load_password_data`
//! （仅作语义参考，不引入依赖、不复制内存地址）。
//! 状态机只持有语义数据；Sim 负责把恢复结果应用到玩家/世界。

use game_data::assets;
use game_domain::{
    AbilitySet, InputIntent, ItemHistory, ItemId, ItemKind, PasswordChars, PasswordCodec, PasswordData, ProgressState,
};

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
    use game_domain::Buttons;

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
