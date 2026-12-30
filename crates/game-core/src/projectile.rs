//! 玩家投射物语义槽（阶段 2 S1 Task 4）。
//!
//! 语义来源：`refs/m1disasm/SRC/prg7_engine.asm` 的 `UpdateBullet` / `UpdateWaveBullet` /
//! `UpdateIceBullet` / `Bomb*`（状态、生命周期与碰撞规则）；不保存旧 RAM 地址或硬件字段。
//! 旧 `legacy-core` 只作参考，行为冲突以 ROM 为准（用户 m18418 / D3）。

use crate::{Facing, Position, RoomLayout};
use game_data::assets;

use crate::player::{FireDirection, Fixed};

/// `_id_FrameNone`：`animFrame` 取此值时 `ObjDrawFrame` 走 `ClearObjectCntrl`，
/// 爆炸态顶部据此清槽（与 `player/mod.rs` 同名常量一致）。
const FRAME_NONE: u8 = 247;

/// 投射物槽数（旧 3 槽，按 0→1→2 顺序查找与更新）。
pub const PROJECTILE_SLOTS: usize = 3;

/// 可通行瓦片下界（`tile >= 0xA0` 在市售 ROM 中视为空气/可通行）。
pub const WALKABLE_TILE_MIN: u16 = 160;

/// Brinstar 可炸瓦下界（`CheckBlastTile`: InArea==0x10 → tile >= 0x80）。
pub const BRINSTAR_BLAST_MIN: u16 = 128;

/// 可炸瓦上界（不含；`IsBlastTile`: tile >= 0x98 不可炸）。
pub const BRINSTAR_BLAST_LIMIT: u16 = 152;

/// 可见屏幕尺寸（S1 固定房间，无滚动）。
pub const SCREEN_WIDTH: i32 = 256;
/// 可见屏幕高度（S1 固定房间，无滚动）。
pub const SCREEN_HEIGHT: i32 = 240;

/// 普通弹/波/冰弹初始寿命（`SamusProjectileDieDelay = 0x0C`）。
pub const BEAM_DIE_DELAY: u8 = 12;
/// 导弹初始寿命（`SamusProjectileDieDelay = 0xFF`）。
pub const MISSILE_DIE_DELAY: u8 = 255;
/// 炸弹引信初始寿命（`BombInit`: `DieDelay = 0x18`）。
pub const BOMB_DIE_DELAY: u8 = 24;
/// 炸弹爆炸相位个数（中心、上、下、左、右）。
pub const BOMB_EXPLODE_PHASES: u8 = 5;
/// 炸弹爆炸槽持有的 tick 数（`BombExplode` 动画：`ObjAnim_BombExplode` 8 帧 × `DrawBomb` 的
/// 3 帧延迟；ROM 07:D691 在动画到 `FrameNone`（T0+21）后，下一 tick T0+22 顶部检查清槽；
/// 首帧在倒计时归零帧由 `BombCountdown` 的 `DrawBomb` 绘制）。
pub const BOMB_EXPLODE_TICKS: u8 = 22;
/// 波束轨迹步数（每表 12 项，每项 1 帧）。
pub const WAVE_TRAJECTORY_STEPS: u8 = 12;
/// 槽 1 的波束初始轨迹偏移（ROM `Adiv32` 进位 → 指令字节偏移 0x0C = 第 6 项）。
pub const WAVE_SLOT_ONE_START_STEP: u8 = 6;

/// 语义格坐标（像素 / 8，向下取整；负坐标返回 None）。
pub(crate) fn tile_coords(position: Position) -> Option<(u16, u16)> {
    if position.x < 0 || position.y < 0 {
        return None;
    }
    Some(((position.x / 8) as u16, (position.y / 8) as u16))
}

/// 取该位置所在格 tile；越界返回 None。
pub(crate) fn tile_at(position: Position, layout: &RoomLayout) -> Option<u16> {
    let (column, row) = tile_coords(position)?;
    layout.cell(column, row).map(|cell| cell.tile.tile)
}

/// 是否为 Brinstar 可炸瓦（`CheckBlastTile` 且 `IsBlastTile` 放行：0x80..0x97）。
pub(crate) fn is_blast_tile(tile: u16) -> bool {
    (BRINSTAR_BLAST_MIN..BRINSTAR_BLAST_LIMIT).contains(&tile)
}

/// 单个投射物槽的语义状态。
///
/// 字段只表达游戏语义（位置/速度/方向/阶段/寿命），不含旧 RAM 字段布局。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Projectile {
    /// 当前语义状态（空槽/普通/波/冰/爆炸/炸弹三阶段/导弹）。
    pub state: ProjectileState,
    /// 语义位置（像素）。
    pub position: Position,
    /// 水平速度（Q8.8 语义）。
    pub velocity_x: Fixed,
    /// 垂直速度（Q8.8 语义）。
    pub velocity_y: Fixed,
    /// 发射时的朝向（决定前进/波束水平方向）。
    pub facing: Facing,
    /// 发射方向（现代 5 方向；波束仅 `Upwards` 取垂直轨迹表）。
    pub direction: FireDirection,
    /// 斜向弹道每轴 Q8.8 小数余量（向零截断累计；`frac=0` 速度恒为 0）。
    pub subpixel_x: i16,
    pub subpixel_y: i16,
    /// 剩余寿命（`SamusProjectileDieDelay` 语义；长束跳过递减）。
    pub die_delay: u8,
    /// 波束轨迹表步进（0..12；槽 1 初始为 6）。
    pub wave_step: u8,
    /// `Exploding` 状态剩余 tick 数。
    /// 冰弹冻结标志语义（旧 `ObjectCntrl = 0x81`；S3 消费）。
    pub freezes_enemies: bool,
    /// 已由外部标记命中敌人，下一个更新 tick 转入 `Exploding`（仍执行本 tick 碰撞/移动）。
    pub pending_enemy_hit: bool,
    /// 名表页（旧 `Objects.0.hi`）：发射时取玩家页位 + 偏移进位；横向越界回绕时翻转。
    pub name_table_page: u8,
    /// 旧 `Objects.0.onScreen`：上一 tick `ObjDrawFrame 07:DE4A` → `IsObjectVisible 07:DFDF`
    /// 写入的可见性标志。下一 tick 顶部 `UpdateBullet_DeleteIfOffScreen 07:D5FC` 读它，
    /// 为 0 则清槽。`FireSamusProjectile*` 建立新弹时显式置 1。
    pub on_screen: bool,
    /// 碰撞半径（旧 `Objects.0.radiusY`/`radiusX`）：`InitBullet` 建槽时写 2，
    /// 之后每 tick `ObjDrawFrame 07:DE4A` 从帧流 byte1/byte2 覆盖（如导弹首帧 4/8）。
    /// 玩家弹碰撞半径和取这两个值，不是固定 2。
    pub radius_y: u8,
    pub radius_x: u8,
    /// 当前精灵帧号（旧 `animFrame`；渲染按 `ObjFramePtrTable` 取帧）。
    pub anim_frame: u8,
    /// 本 tick 在清槽后仍写了一帧 OAM（旧 `UpdateBulletExplode 07:D5C8`：
    /// `animFrame == FrameNone` 时把 `status` 清 0，但随后仍 `jmp DrawBullet` →
    /// `AnimDrawObject(1)`，动画回 reset 首帧并 `ObjDrawFrame` 绘制一次）。
    /// 只在这一拍为 true，下一拍 `update_one` 顶部复位；`state` 保持 `Empty`
    /// （观测/语义仍是空槽），仅渲染投影需要这一帧。
    pub draw_after_clear: bool,
    /// 动画索引 / 复位索引 / 延迟（旧 `animIndex` / `animResetIndex` / `animDelay`）。
    anim_index: u8,
    anim_reset: u8,
    anim_delay: u8,
}

impl Default for Projectile {
    fn default() -> Self {
        Self::empty()
    }
}

impl Projectile {
    /// 空槽。
    pub fn empty() -> Self {
        Self {
            state: ProjectileState::Empty,
            position: Position { x: 0, y: 0 },
            velocity_x: Fixed::ZERO,
            velocity_y: Fixed::ZERO,
            facing: Facing::Right,
            direction: FireDirection::Forwards,
            subpixel_x: 0,
            subpixel_y: 0,
            die_delay: 0,
            wave_step: 0,
            freezes_enemies: false,
            pending_enemy_hit: false,
            name_table_page: 0,
            on_screen: false,
            radius_y: 0,
            radius_x: 0,
            anim_frame: 0,
            anim_index: 0,
            anim_reset: 0,
            anim_delay: 0,
            draw_after_clear: false,
        }
    }

    /// 当前动画 reset 索引（测试断言占位帧用）。
    pub(crate) fn anim_reset_index(&self) -> u8 {
        self.anim_reset
    }

    /// 设动画（旧 `InitObjectXSlotAnimIndex` / `SetBulletAnim`：reset=index、delay=0）。
    pub(crate) fn set_animation(&mut self, reset: u8) {
        self.anim_reset = reset;
        self.anim_index = reset;
        self.anim_delay = 0;
    }

    /// 推进一帧动画（旧 `UpdateObjAnim`：delay 非零先递减；归零或为 0 时按
    /// `ObjectAnimIndexTbl[animIndex]` 取帧号，0xFF 回 `animResetIndex` 重取；`animIndex++`）。
    pub(crate) fn update_animation(&mut self, frame_delay: u8) {
        if self.anim_delay != 0 {
            self.anim_delay -= 1;
            if self.anim_delay != 0 {
                return;
            }
        }
        self.anim_delay = frame_delay;
        let table = assets::obj_anim_index_tbl();
        let mut index = self.anim_index;
        loop {
            let Some(&frame) = table.get(usize::from(index)) else {
                return;
            };
            if frame != 255 {
                self.anim_frame = frame;
                self.anim_index = index.wrapping_add(1);
                return;
            }
            index = self.anim_reset;
            if index == self.anim_index {
                return;
            }
        }
    }

    /// 槽是否被占用（任一非空状态）。
    pub fn is_active(&self) -> bool {
        !self.state.is_empty()
    }

    /// 进入 `Exploding`（已处于 `Exploding` 时不重置计时）。
    pub(crate) fn enter_exploding(&mut self) {
        if self.state != ProjectileState::Exploding {
            // 旧 `UpdateBullet_Explode`：`InitObjectXSlotAnimIndex(ObjAnim_BulletHit=29)`；
            // 导弹用 `ObjAnim_MissileExplode=145`。
            let anim = if self.state == ProjectileState::Missile {
                145
            } else {
                29
            };
            self.state = ProjectileState::Exploding;
            self.pending_enemy_hit = false;
            self.set_animation(anim);
        }
    }

    /// 清空槽（状态与语义字段复位）。
    pub(crate) fn clear(&mut self) {
        *self = Self::empty();
    }

    /// 推进爆炸状态（旧 `UpdateBulletExplode 07:D5C8`）：顶部检查 `animFrame`，
    /// 等于 `_id_FrameNone` 时清槽，否则本 tick 继续绘制/推进动画。
    /// 清槽时机由爆炸动画表决定（`ObjAnim_BulletHit` 2 拍、`ObjAnim_MissileExplode` 7 拍），
    /// 不是固定 tick 数。
    /// 注意 `07:D5D7` 清 `status` 后仍 `jmp DrawBullet` → `AnimDrawObject(1)`：本 tick
    /// 动画回到 reset 首帧并再画一帧（`draw_after_clear`），`state` 保持 `Empty`。
    pub(crate) fn update_exploding(&mut self) {
        if self.state != ProjectileState::Exploding {
            return;
        }
        if self.anim_frame == FRAME_NONE {
            self.state = ProjectileState::Empty;
            self.pending_enemy_hit = false;
            self.draw_after_clear = true;
        }
    }

    /// 按旧 `WeaponWaveDir`（右=0/左=1/上=2）设置本 tick 的波束速度并前进一步。
    ///
    /// `SignMagSpeed` 前 xSpd 后 ySpd：水平表 x 恒为 3、y 为
    /// `-7,-5,-1,1,5,7,7,5,1,-1,-5,-7`；垂直表 y 恒为 -3、x 为
    /// `7,5,1,-1,-5,-7,-7,-5,-1,1,5,7`。朝左时仅水平分量的 x 速度取反（ROM 07:D580）。
    pub(crate) fn apply_wave_step(&mut self, step: u8) {
        const HORIZONTAL_Y: [i32; 12] = [-7, -5, -1, 1, 5, 7, 7, 5, 1, -1, -5, -7];
        const VERTICAL_X: [i32; 12] = [7, 5, 1, -1, -5, -7, -7, -5, -1, 1, 5, 7];
        let index = usize::from(step % WAVE_TRAJECTORY_STEPS);
        let (dx, dy) = if self.direction == FireDirection::Upwards {
            (VERTICAL_X[index], -3)
        } else {
            let magnitude = 3;
            let signed = if self.facing == Facing::Left {
                -magnitude
            } else {
                magnitude
            };
            (signed, HORIZONTAL_Y[index])
        };
        self.velocity_x = Fixed::from_int(dx as i8);
        self.velocity_y = Fixed::from_int(dy as i8);
    }
}

// ---- 自 game-domain::projectile 合并（D0.2 概念所有权重构） ----
// 玩家投射物语义状态（阶段 2 S1）。

/// 单个投射物槽的语义状态（空槽/三系光束/爆炸/炸弹阶段/导弹）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ProjectileState {
    #[default]
    Empty,
    NormalBeam,
    WaveBeam,
    IceBeam,
    Exploding,
    BombPlaced,
    BombCountdown,
    BombExplode,
    Missile,
}

impl ProjectileState {
    /// 全部 9 个语义状态。
    pub const ALL: [ProjectileState; 9] = [
        ProjectileState::Empty,
        ProjectileState::NormalBeam,
        ProjectileState::WaveBeam,
        ProjectileState::IceBeam,
        ProjectileState::Exploding,
        ProjectileState::BombPlaced,
        ProjectileState::BombCountdown,
        ProjectileState::BombExplode,
        ProjectileState::Missile,
    ];

    /// 契约 `player.projectile_*` 字符串（`"other"` 为边界兜底，不属于本枚举）。
    pub const fn contract_name(self) -> &'static str {
        match self {
            ProjectileState::Empty => "empty",
            ProjectileState::NormalBeam => "normal_beam",
            ProjectileState::WaveBeam => "wave_beam",
            ProjectileState::IceBeam => "ice_beam",
            ProjectileState::Exploding => "exploding",
            ProjectileState::BombPlaced => "bomb_placed",
            ProjectileState::BombCountdown => "bomb_countdown",
            ProjectileState::BombExplode => "bomb_explode",
            ProjectileState::Missile => "missile",
        }
    }

    /// 是否光束类（Normal / Wave / Ice）。
    pub const fn is_beam(self) -> bool {
        matches!(
            self,
            ProjectileState::NormalBeam | ProjectileState::WaveBeam | ProjectileState::IceBeam
        )
    }

    /// 是否炸弹类（放置/倒计时/爆炸）。
    pub const fn is_bomb(self) -> bool {
        matches!(
            self,
            ProjectileState::BombPlaced | ProjectileState::BombCountdown | ProjectileState::BombExplode
        )
    }

    /// 是否为空槽。
    pub const fn is_empty(self) -> bool {
        matches!(self, ProjectileState::Empty)
    }
}

#[cfg(test)]
mod domain_tests {
    use super::*;

    #[test]
    fn projectile_state_names_match_spec_and_are_unique() {
        let names: Vec<&str> = ProjectileState::ALL.iter().map(|s| s.contract_name()).collect();
        assert_eq!(
            names,
            vec![
                "empty",
                "normal_beam",
                "wave_beam",
                "ice_beam",
                "exploding",
                "bomb_placed",
                "bomb_countdown",
                "bomb_explode",
                "missile",
            ]
        );
        for (i, a) in names.iter().enumerate() {
            for (j, b) in names.iter().enumerate() {
                assert_eq!(i == j, a == b, "name collision {a} vs {b}");
            }
        }
        assert_eq!(ProjectileState::default(), ProjectileState::Empty);
    }

    #[test]
    fn projectile_state_categories() {
        for st in ProjectileState::ALL {
            let (beam, bomb, empty) = match st {
                ProjectileState::NormalBeam | ProjectileState::WaveBeam | ProjectileState::IceBeam => {
                    (true, false, false)
                }
                ProjectileState::BombPlaced | ProjectileState::BombCountdown | ProjectileState::BombExplode => {
                    (false, true, false)
                }
                ProjectileState::Empty => (false, false, true),
                ProjectileState::Exploding | ProjectileState::Missile => (false, false, false),
            };
            assert_eq!(st.is_beam(), beam, "{st:?}");
            assert_eq!(st.is_bomb(), bomb, "{st:?}");
            assert_eq!(st.is_empty(), empty, "{st:?}");
        }
    }
}
