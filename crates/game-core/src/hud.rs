//! HUD 语义投影（阶段 2 S2 Task 6）。
//!
//! 消费语义 [`Hud`]，产出屏幕坐标上的 HUD 精灵描述（不含硬件精灵表字节缓冲）。
//! 规则参照规格 R-HUD-1..4、旧 `ui/hud.rs` 与 ROM `DisplayBar`：
//! - 10 个 8×8 图标/槽位的显示条由 `game-data` 的 `data_display_tbl()` 描述；
//! - 生命两位数字覆盖槽 0/1（百位、十位）；
//! - 导弹非零时槽 2..4 显示三位十进制；无导弹能力时擦除槽 5/6 图标；
//! - 逃生计时启用时槽 2..4 显示千/百/十位，槽 5/6 为 `TI`/`ME` 标签；
//! - 能量罐从显示条之后追加，自右向左每罐递减 10 像素；满罐数按旧 HUD
//!   的 `$0107>>4` 语义（每 1000 点能量满一罐）由 `health/1000` 得出，其余用空罐图案。

/// 显示条中的图标/槽位数量。
pub const DISPLAY_BAR_SPRITES: usize = 10;
/// 显示条数据字节数（每个图标 4 字节：纵向偏移、图案、属性、横向偏移）。
pub const DISPLAY_BAR_BYTES: usize = 40;
/// 数字图案基值（叠加 0..=9 得到数字图案号）。
pub const DIGIT_TILE_BASE: u16 = 160;
/// 擦除图标用的空图案号。
pub const BLANK_TILE: u16 = 255;
/// `TI` 标签图案号。
pub const ESCAPE_LABEL_TI_TILE: u16 = 88;
/// `ME` 标签图案号。
pub const ESCAPE_LABEL_ME_TILE: u16 = 89;
/// 满能量罐图案号。
pub const ENERGY_TANK_FULL_TILE: u16 = 111;
/// 空能量罐图案号。
pub const ENERGY_TANK_EMPTY_TILE: u16 = 110;
/// 最右侧能量罐的横向屏幕坐标。
pub const ENERGY_TANK_FIRST_X: i32 = 64;
/// 相邻能量罐的横向步长（向左递减）。
pub const ENERGY_TANK_STEP_X: i32 = 10;
/// 能量罐的纵向屏幕坐标。
pub const ENERGY_TANK_Y: i32 = 24;
/// 能量罐属性写入的调色板编号（旧写属性字节 1）。
pub const ENERGY_TANK_PALETTE: u8 = 1;
/// 标签属性递增后的调色板编号（旧属性字节 0 + 1）。
pub const ESCAPE_LABEL_PALETTE: u8 = 1;

/// HUD 语义精灵：屏幕坐标 + 图案 + 调色板与翻转/层次属性。
///
/// `priority=true` 表示画在背景之前（旧属性字节第 5 位为 0）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct HudSprite {
    /// 屏幕左上角横坐标（像素）。
    pub x: i32,
    /// 屏幕左上角纵坐标（像素，已把旧纵向偏置转换为可见顶行）。
    pub y: i32,
    /// 图案号（8×8 语义图案）。
    pub tile: u16,
    /// 调色板组编号（0..=3）。
    pub palette: u8,
    /// 水平翻转。
    pub flip_horizontal: bool,
    /// 垂直翻转。
    pub flip_vertical: bool,
    /// 是否画在背景之前（`true` 在前，`false` 会被不透明背景遮挡）。
    pub priority: bool,
}

/// HUD 投影结果：屏幕精灵列表与已占用的精灵槽数量。
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct HudDisplay {
    /// 显示条图标、数字、标签与能量罐精灵（不含透明空缺）。
    pub sprites: Vec<HudSprite>,
    /// 显示条 10 槽 + 追加能量罐后的槽数量（旧精灵页位置推进语义）。
    pub used_sprite_slots: u16,
}

/// 用资产包中的显示条描述表投影 HUD。
///
/// 资产包未就绪时返回空投影（不 panic；调用方通常已保证资产就绪）。
#[must_use]
pub fn project_hud(hud: &Hud) -> HudDisplay {
    if !game_data::assets::ensure_ready() {
        return HudDisplay::default();
    }
    project_hud_with_table(hud, game_data::assets::data_display_tbl())
}

/// 用显式给出的显示条描述表投影 HUD（便于纯语义单测）。
#[must_use]
pub fn project_hud_with_table(hud: &Hud, table: &[u8]) -> HudDisplay {
    let mut sprites: Vec<HudSprite> = Vec::with_capacity(DISPLAY_BAR_SPRITES + usize::from(hud.energy_tanks));
    for slot in 0..DISPLAY_BAR_SPRITES {
        let base = slot * 4;
        let raw_y = table.get(base).copied().unwrap_or(0);
        let tile = table.get(base + 1).copied().unwrap_or(0);
        let attr = table.get(base + 2).copied().unwrap_or(0);
        let x = table.get(base + 3).copied().unwrap_or(0);
        sprites.push(HudSprite {
            x: i32::from(x),
            y: i32::from(raw_y.wrapping_add(1)),
            tile: u16::from(tile),
            palette: attr & 3,
            flip_horizontal: attr & 64 != 0,
            flip_vertical: attr & 128 != 0,
            priority: attr & 32 == 0,
        });
    }

    // ① 生命两位数字：旧 asm 取 `Health+1 & 0x0F` 与 `Health >> 4`，等价语义
    //    `energy / 100 % 10` 与 `energy / 10 % 10`（300→"30"，6999→"99"）。
    let energy = hud.health;
    set_digit(&mut sprites[0], (energy / 100 % 10) as u8);
    set_digit(&mut sprites[1], (energy / 10 % 10) as u8);

    // ② 逃生计时 / 导弹 / 无导弹擦除三分支。
    if let Some(timer) = hud.escape_timer {
        set_digit(&mut sprites[2], (timer / 1000 % 10) as u8);
        set_digit(&mut sprites[3], (timer / 100 % 10) as u8);
        set_digit(&mut sprites[4], (timer / 10 % 10) as u8);
        sprites[5].tile = ESCAPE_LABEL_TI_TILE;
        sprites[5].palette = ESCAPE_LABEL_PALETTE;
        sprites[6].tile = ESCAPE_LABEL_ME_TILE;
        sprites[6].palette = ESCAPE_LABEL_PALETTE;
    } else if hud.max_missiles != 0 {
        set_digit(&mut sprites[2], (hud.missiles / 100) % 10);
        set_digit(&mut sprites[3], (hud.missiles / 10) % 10);
        set_digit(&mut sprites[4], hud.missiles % 10);
    } else {
        sprites[5].tile = BLANK_TILE;
        sprites[6].tile = BLANK_TILE;
    }

    // ③ 能量罐：从显示条之后追加，自右（第一个/最右）向左排列。
    // 旧 `DisplayBar` 取 `$0107 >> 4`（四千位/满罐计数），energy 每 1000 点满一罐。
    let full_tanks = (hud.health / 1000).min(u16::from(hud.energy_tanks)) as u8;
    for index in 0..hud.energy_tanks {
        sprites.push(HudSprite {
            x: ENERGY_TANK_FIRST_X - i32::from(index) * ENERGY_TANK_STEP_X,
            y: ENERGY_TANK_Y,
            tile: if index < full_tanks {
                ENERGY_TANK_FULL_TILE
            } else {
                ENERGY_TANK_EMPTY_TILE
            },
            palette: ENERGY_TANK_PALETTE,
            flip_horizontal: false,
            flip_vertical: false,
            priority: true,
        });
    }

    HudDisplay {
        sprites,
        used_sprite_slots: (DISPLAY_BAR_SPRITES as u16).saturating_add(u16::from(hud.energy_tanks)),
    }
}

fn set_digit(sprite: &mut HudSprite, digit: u8) {
    sprite.tile = DIGIT_TILE_BASE + u16::from(digit % 10);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 显示条 40 字节描述表（旧 HUD 测试的同一份数据；与资产包内表值一致）。
    const DISPLAY_TABLE: [u8; 40] = [
        33, 160, 1, 48, 33, 160, 1, 56, 43, 255, 1, 40, 43, 255, 1, 48, 43, 255, 1, 56, 43, 94, 0, 24, 43, 95, 0, 32,
        33, 118, 1, 24, 33, 127, 1, 32, 33, 58, 0, 40,
    ];

    fn base_hud() -> Hud {
        Hud {
            health: 0,
            missiles: 0,
            max_missiles: 0,
            energy_tanks: 0,
            escape_timer: None,
        }
    }

    #[test]
    fn display_bar_copies_ten_icon_entries_and_maps_attributes() {
        let display = project_hud_with_table(&base_hud(), &DISPLAY_TABLE);
        assert_eq!(display.sprites.len(), 10);
        assert_eq!(display.used_sprite_slots, 10);
        // 表内纵向偏移 33/43 转为可见顶行 34/44；属性 bit0/1 为调色板。
        assert_eq!((display.sprites[0].x, display.sprites[0].y), (48, 34));
        assert_eq!(display.sprites[0].tile, 160); // 生命百位 0：160 + 0
        assert_eq!(display.sprites[0].palette, 1);
        assert!(display.sprites[0].priority);
        assert_eq!((display.sprites[5].x, display.sprites[5].y), (24, 44));
    }

    #[test]
    fn health_digits_use_hundreds_then_tens() {
        let mut hud = base_hud();
        hud.health = 300;
        let display = project_hud_with_table(&hud, &DISPLAY_TABLE);
        assert_eq!(display.sprites[0].tile, 160 + 3);
        assert_eq!(display.sprites[1].tile, 160 + 0);
        hud.health = 45;
        let display = project_hud_with_table(&hud, &DISPLAY_TABLE);
        assert_eq!(display.sprites[0].tile, 160 + 0);
        assert_eq!(display.sprites[1].tile, 160 + 4);
        hud.health = 6999;
        let display = project_hud_with_table(&hud, &DISPLAY_TABLE);
        assert_eq!(display.sprites[0].tile, 160 + 9);
        assert_eq!(display.sprites[1].tile, 160 + 9);
    }

    #[test]
    fn missile_branch_shows_three_digits_when_capacity_nonzero() {
        let mut hud = base_hud();
        hud.max_missiles = 20;
        hud.missiles = 155;
        let display = project_hud_with_table(&hud, &DISPLAY_TABLE);
        assert_eq!(display.sprites[2].tile, 160 + 1);
        assert_eq!(display.sprites[3].tile, 160 + 5);
        assert_eq!(display.sprites[4].tile, 160 + 5);
        assert_eq!(display.sprites[5].tile, 94);
        assert_eq!(display.sprites[6].tile, 95);
    }

    #[test]
    fn missile_icons_are_erased_without_missile_capacity() {
        let display = project_hud_with_table(&base_hud(), &DISPLAY_TABLE);
        assert_eq!(display.sprites[5].tile, BLANK_TILE);
        assert_eq!(display.sprites[6].tile, BLANK_TILE);
    }

    #[test]
    fn escape_timer_shows_three_digits_and_ti_me_labels() {
        let mut hud = base_hud();
        hud.escape_timer = Some(1234);
        let display = project_hud_with_table(&hud, &DISPLAY_TABLE);
        assert_eq!(display.sprites[2].tile, 160 + 1);
        assert_eq!(display.sprites[3].tile, 160 + 2);
        assert_eq!(display.sprites[4].tile, 160 + 3);
        // TI/ME 标签属性 +1（旧属性字节 0→1，调色板变 1）且使用对应图案。
        // ROM 字面值：TI tile $58=88、ME tile $59=89。
        assert_eq!(display.sprites[5].tile, 88);
        assert_eq!(display.sprites[5].palette, 1);
        assert_eq!(display.sprites[6].tile, 89);
        assert_eq!(display.sprites[6].palette, 1);
    }

    #[test]
    fn energy_tanks_append_right_to_left_with_full_then_empty_tiles() {
        let mut hud = base_hud();
        hud.health = 2500;
        hud.energy_tanks = 3;
        let display = project_hud_with_table(&hud, &DISPLAY_TABLE);
        assert_eq!(display.sprites.len(), 13);
        assert_eq!(display.used_sprite_slots, 13);
        // 满罐数 = 2500/1000 = 2（旧 `$0107>>4`），因此前两罐（最右）满、第三罐空。
        let tanks = &display.sprites[10..13];
        let expected_x = [64, 54, 44];
        // 旧 HUD 字面值：满罐 0x6F=111、空罐 0x6E=110。
        let expected_tile = [111, 111, 110];
        for (index, tank) in tanks.iter().enumerate() {
            assert_eq!(tank.x, expected_x[index]);
            // OAM y=0x17，可见顶行 0x18=24。
            assert_eq!(tank.y, 24);
            assert_eq!(tank.tile, expected_tile[index]);
            assert_eq!(tank.palette, 1);
        }
    }

    #[test]
    fn energy_tank_full_count_uses_thousands_digit() {
        let mut hud = base_hud();
        hud.health = 250;
        hud.energy_tanks = 3;
        let display = project_hud_with_table(&hud, &DISPLAY_TABLE);
        let tanks = &display.sprites[10..13];
        assert_eq!([tanks[0].tile, tanks[1].tile, tanks[2].tile], [110, 110, 110]);
    }

    #[test]
    fn no_energy_tanks_keeps_display_bar_only() {
        let display = project_hud_with_table(&base_hud(), &DISPLAY_TABLE);
        assert_eq!(display.sprites.len(), DISPLAY_BAR_SPRITES);
        assert_eq!(display.used_sprite_slots, DISPLAY_BAR_SPRITES as u16);
    }
}

// ---- 自 game-domain::hud 合并（D0.2 概念所有权重构） ----
// HUD 语义模型：生命、导弹、能量罐与逃生计时的显示输入。
//
// 本类型只保存渲染 HUD 所需的语义值；像素/精灵/布局属呈现层。

/// HUD 状态语义。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Hud {
    /// 当前生命值。
    pub health: u16,
    /// 当前导弹数。
    pub missiles: u8,
    /// 导弹上限。
    pub max_missiles: u8,
    /// 能量罐数量。
    pub energy_tanks: u8,
    /// 逃生计时剩余；`None` 表示不显示逃生计时。
    pub escape_timer: Option<u16>,
}

#[cfg(test)]
mod domain_tests {
    use super::Hud;

    #[test]
    fn default_hud_is_empty_zeroed_state() {
        let hud = Hud::default();
        assert_eq!(hud.health, 0);
        assert_eq!(hud.missiles, 0);
        assert_eq!(hud.max_missiles, 0);
        assert_eq!(hud.energy_tanks, 0);
        assert_eq!(hud.escape_timer, None);
    }

    #[test]
    fn hud_carries_semantic_fields_independently() {
        let hud = Hud {
            health: 999,
            missiles: 15,
            max_missiles: 20,
            energy_tanks: 4,
            escape_timer: Some(120),
        };
        assert_eq!(hud.health, 999);
        assert_eq!(hud.missiles, 15);
        assert_eq!(hud.max_missiles, 20);
        assert_eq!(hud.energy_tanks, 4);
        assert_eq!(hud.escape_timer, Some(120));

        let without_timer = Hud {
            escape_timer: None,
            ..hud
        };
        assert_eq!(without_timer.escape_timer, None);
        assert_eq!(without_timer.health, 999);
    }
}
