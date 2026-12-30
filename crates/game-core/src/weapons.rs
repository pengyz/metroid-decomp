//! 玩家武器系统（阶段 2 S1 Task 4）：3 槽投射物、开火、炸弹与 `SELECT` 导弹模式。
//!
//! 规则依据：`docs/spec/stage2-slice1-player-weapons.md` §4.5/§4.6 与
//! `refs/m1disasm/SRC/prg7_engine.asm`（`FireSamusProjectile*` 07:D210/D275、
//! `SearchOpenSamusProjectileslot` 07:D1F7、`UpdateBullet` 07:D4EB、`UpdateWaveBullet`
//! 07:D52C、`UpdateIceBullet` 07:D5C1、`UpdateBulletExplode` 07:D5C8、
//! `BombInit`/`BombCountdown`/`BombExplode` 07:D65E/D670/D691、`CheckBombLaunch` 07:D150、
//! `CheckMissileToggle` 07:DB17）。旧 `legacy-core` 仅作参考（用户 m18418）。

use game_data::assets;
use game_domain::{AbilitySet, Facing, InputIntent, Position, ProjectileState, RoomLayout, ScrollDirection};

use crate::enemies::visibility::is_object_visible;
use crate::player::{FireDirection, FireRequest, PlaceBombRequest, Player, PlayerEvent};
use crate::tile_blast::TileBlastClaim;
const AREA_NUMBER_MASK: u8 = 15;
const BRINSTAR_AREA: u8 = 0;
const TOURIAN_AREA: u8 = 3;
const BRINSTAR_BLAST_TILE_START: u16 = 128;
const OTHER_BLAST_TILE_START: u16 = 112;
const BLAST_TILE_END: u16 = 152;
const GLASS_TILE: u16 = 152;
const ZEBETITE_TILE_START: u16 = 144;
const ZEBETITE_TILE_END: u16 = 151;
const MOTHER_BRAIN_TILE_START: u16 = 94;
const MOTHER_BRAIN_TILE_END: u16 = 113;

use crate::projectile::{
    is_blast_tile, tile_at, tile_coords, Projectile, BEAM_DIE_DELAY, BOMB_DIE_DELAY, BOMB_EXPLODE_PHASES,
    BOMB_EXPLODE_TICKS, MISSILE_DIE_DELAY, PROJECTILE_SLOTS, SCREEN_HEIGHT, WALKABLE_TILE_MIN,
    WAVE_SLOT_ONE_START_STEP,
};

/// 冰束音效语义位（旧 `HasBeamSFX` bit0）。
pub const HAS_BEAM_SFX_ICE: u8 = 1;
/// 长束音效语义位（旧 `HasBeamSFX` bit7）。
pub const HAS_BEAM_SFX_LONG: u8 = 128;

/// 击中门瓦的语义弹种。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DoorHitKind {
    /// 普通/冰/波束（蓝门接受，红/十发拒绝）。
    Beam,
    /// 导弹直击（红/十发/蓝均接受）。
    Missile,
    /// 导弹爆炸帧（仅红色/十发且爆炸动画重置值为 0x91 时接受）。
    BulletExplode,
}

/// 本 tick 一次门命中的语义记录。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DoorHit {
    pub position: Position,
    pub kind: DoorHitKind,
    /// 旧 `animResetIndex`；`BulletExplode` 需为 0x91（145）。
    pub anim_reset: u8,
}

impl DoorHit {
    #[must_use]
    pub const fn new(position: Position, kind: DoorHitKind, anim_reset: u8) -> Self {
        Self {
            position,
            kind,
            anim_reset,
        }
    }
}

/// 投射物更新的房间/滚动上下文。
///
/// 对应旧 `UpdateBullet`/`UpdateBullet_Move`/`ObjDrawFrame` 用到的：
/// - `RoomRAMA` 两页布局（`Objects.0.hi` 选页，`MakeRoomRAMPtr 07:E96A`）；
/// - `ApplySpeedToPosition 07:FD8F` 的 `ScrollDir & 2`（横滚/竖滚）；
/// - `IsObjectVisible 07:DFDF` 的 `ScrollX`/`ScrollY`/`PPUCTRL_ZP`。
#[derive(Debug, Clone, Copy)]
pub struct ProjectileContext<'a> {
    /// 活动页布局（`RoomState::layout`）。
    pub layout: &'a RoomLayout,
    /// 另一页布局（用于跨名表页的弹体取瓦，`Objects.0.hi` 选页）。
    pub other_layout: Option<&'a RoomLayout>,
    /// 活动页（`RoomState::active_page`）。
    pub active_page: u8,
    /// 本 tick 绘制滚动 X（`ScrollX`）。
    pub scroll_x: u8,
    /// 本 tick 绘制滚动 Y（`ScrollY`）。
    pub scroll_y: u8,
    /// 显示页（`PPUCTRL_ZP` 位 0）。
    pub display_page: u8,
    /// 滚动方向（`ScrollDir`：横滚为 Left/Right，竖滚为 Up/Down）。
    pub scroll_direction: ScrollDirection,
}

impl<'a> ProjectileContext<'a> {
    /// 单页固定屏上下文（测试/旧调用兼容）。
    #[must_use]
    pub fn single_page(layout: &'a RoomLayout) -> Self {
        Self {
            layout,
            other_layout: None,
            active_page: 0,
            scroll_x: 0,
            scroll_y: 0,
            display_page: 0,
            scroll_direction: ScrollDirection::Right,
        }
    }

    /// 按 `Objects.0.hi` 取布局：与活动页同页则 `layout`，异页则 `other_layout`
    /// （无另一页时退回 `layout`）。
    fn layout_for(&self, page: u8) -> &RoomLayout {
        if page & 1 == self.active_page & 1 {
            self.layout
        } else {
            self.other_layout.unwrap_or(self.layout)
        }
    }

    /// 旧 `ScrollDir & 2 != 0`：横向滚动房间。
    fn horizontal(&self) -> bool {
        self.scroll_direction.code() & 2 != 0
    }
}

/// Tourian 实瓦命中类别（`$98` 玻璃 / `$90-$97` Zebetite / `$5E-$71` MotherBrain）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TourianWeaponHit {
    Glass(Position),
    Zebetite(Position),
    MotherBrain(Position),
}

/// 3 槽武器系统：投射物、音效语义位、炸瓦结果。
#[derive(Debug, Clone)]
pub struct WeaponSystem {
    /// 3 个语义槽（下标 0..=2，对应旧槽 0→1→2 查找/更新顺序）。
    pub projectiles: [Projectile; PROJECTILE_SLOTS],
    /// 旧 `HasBeamSFX` 语义位（bit0=冰束、bit7=长束；仅音频 S6 消费，不进契约）。
    pub has_beam_sfx: u8,
    /// 已炸毁的瓦片（按发现顺序追加、去重；语义格坐标 `(column, row)`）。
    pub destroyed_tiles: Vec<(u8, u8)>,
    /// 本 tick 命中可炸瓦产生的 TileBlast 占槽请求（每 tick 清空，Sim 相位⑬消费）。
    pub tile_blast_claims: Vec<TileBlastClaim>,
    /// 本 tick 击中门瓦（0x4E）的投射物语义记录（每 tick 清空）。
    pub door_hits: Vec<DoorHit>,
    /// 本 tick Tourian 特殊瓦/本体命中（每 tick 清空；由 Sim 交 TourianSystem 处理）。
    pub tourian_hits: Vec<TourianWeaponHit>,
    /// 与 `Player.missile_mode` 同步的镜像字段（供只读检查）。
    pub missile_mode: bool,
    /// 长束能力镜像（旧 `CheckBulletStat` 读 `SamusGear & LONG_BEAM`；`fire`/`Sim` 同步）。
    pub long_beam: bool,
    /// 本帧待消费的玩法音效（语义 ID）。
    pub pending_sfx: Vec<game_domain::sound::SfxId>,
    /// 武器更新的内部帧计数（旧 `FrameCount`；`update_projectiles` 开头递增，用于炸弹奇偶帧）。
    frame_count: u32,
}

impl Default for WeaponSystem {
    fn default() -> Self {
        Self::new()
    }
}

impl WeaponSystem {
    /// 空武器系统。
    pub fn new() -> Self {
        Self {
            projectiles: [Projectile::empty(); PROJECTILE_SLOTS],
            has_beam_sfx: 0,
            destroyed_tiles: Vec::new(),
            tile_blast_claims: Vec::new(),
            door_hits: Vec::new(),
            tourian_hits: Vec::new(),
            missile_mode: false,
            long_beam: false,
            pending_sfx: Vec::new(),
            frame_count: 0,
        }
    }

    /// 同步玩家能力/模式到武器系统（`Sim` 每 tick 更新前调用；`fire`/`place_bomb` 也会刷新）。
    pub fn sync_from_player(&mut self, player: &Player) {
        self.long_beam = player.abilities.has(AbilitySet::LONG_BEAM);
        self.missile_mode = player.missile_mode;
    }

    /// 推进一帧所有投射物（默认 Brinstar 可炸瓦语义；旧调用兼容）。
    pub fn update_projectiles(&mut self, layout: &RoomLayout) {
        self.update_projectiles_with_context(ProjectileContext::single_page(layout), 0);
    }

    /// 取走本帧累积的玩法音效请求。
    pub fn take_pending_sfx(&mut self) -> Vec<game_domain::sound::SfxId> {
        std::mem::take(&mut self.pending_sfx)
    }

    /// 推进一帧所有投射物（按区域区分可炸瓦/Tourian 实瓦规则：区域 3 为 Tourian）。
    pub fn update_projectiles_for_area(&mut self, layout: &RoomLayout, area: u8) {
        self.update_projectiles_with_context(ProjectileContext::single_page(layout), area);
    }

    /// 推进一帧所有投射物（带名表页/滚动上下文；`Sim` 每 tick 调用）。
    pub fn update_projectiles_with_context(&mut self, context: ProjectileContext<'_>, area: u8) {
        self.frame_count = self.frame_count.wrapping_add(1);
        self.door_hits.clear();
        self.tourian_hits.clear();
        self.pending_sfx.clear();
        for slot in 0..PROJECTILE_SLOTS {
            let mut projectile = self.projectiles[slot];
            self.update_one(&mut projectile, &context, area);
            self.projectiles[slot] = projectile;
        }
    }

    /// 从玩家 tick 请求开火（旧 `FireSamusProjectileForwards/Upwards`）。
    ///
    /// 只使用请求里的 `direction`/`facing`/`origin`（handler 相位、位移前捕获的值）。
    pub fn fire(&mut self, request: FireRequest, player: &mut Player, events: &mut Vec<PlayerEvent>) {
        self.sync_from_player(player);
        let Some(slot) = self.projectiles.iter().position(|p| p.state.is_empty()) else {
            return;
        };
        // ROM 07:D205-D20F：导弹模式下只有槽 0 能发弹；若首个空槽不是槽 0 则整次开火退出。
        // （旧 legacy-core 行为不完整；spec §4.5 的“槽 1/2 仍发普通弹”表述经 asm 证伪。）
        if player.missile_mode && slot != 0 {
            return;
        }

        let mut projectile = Projectile::empty();
        // 新弹在生成 tick 不绘制：旧 `UpdateWorld 07:CB29` 先跑
        // `UpdateSamusProjectiles 07:D4BF`（更新 + 画 OAM）再跑 `UpdateSamus 07:CC0D`
        // （此处才 `FireSamusProjectile` 建槽）；新槽的 `animFrame` 要到下一 tick 的
        // `UpdateObjAnim 07:DC8F` 才写入真实帧号。0xFF 让场景投影跳过本 tick 的弹精灵。
        projectile.anim_frame = 255;
        // 旧 `FireSamusProjectileForwards/Upwards` 初始化后都 `lda #$01; sta Objects.0.onScreen,y`。
        projectile.on_screen = true;
        // 旧 `InitBullet 07:D2EB`：radiusY=radiusX=2（生成 tick 的碰撞用 2/2；下一 tick
        // `ObjDrawFrame` 才按帧流改写，如导弹首帧 4/8）。
        projectile.radius_y = 2;
        projectile.radius_x = 2;
        projectile.state = ProjectileState::NormalBeam;
        projectile.facing = request.facing;
        projectile.direction = request.direction;
        projectile.die_delay = BEAM_DIE_DELAY;

        if player.abilities.has(AbilitySet::WAVE_BEAM) && !player.missile_mode {
            projectile.state = ProjectileState::WaveBeam;
            projectile.wave_step = if slot == 1 { WAVE_SLOT_ONE_START_STEP } else { 0 };
        }
        if player.abilities.has(AbilitySet::ICE_BEAM) && !player.missile_mode {
            projectile.state = ProjectileState::IceBeam;
            projectile.freezes_enemies = true;
            self.has_beam_sfx |= HAS_BEAM_SFX_ICE;
        }
        if player.abilities.has(AbilitySet::LONG_BEAM) {
            self.has_beam_sfx |= HAS_BEAM_SFX_LONG;
        }

        if player.missile_mode && slot == 0 {
            projectile.state = ProjectileState::Missile;
            projectile.die_delay = MISSILE_DIE_DELAY;
            player.missiles = player.missiles.wrapping_sub(1);
            if player.missiles == 0 {
                player.missile_mode = false;
            }
            self.missile_mode = player.missile_mode;
        }

        // 起点：向前按最终状态取左右偏移并 y-6；向上 x 偏移 ±1、y 偏移按 status & 1；
        // 现代斜向/向下偏移按 spec §4.5（设计值）。
        let beam = projectile.state == ProjectileState::WaveBeam;
        let dir_x = if request.facing == Facing::Right { 1 } else { -1 };
        let (offset_x, offset_y) = match request.direction {
            FireDirection::Forwards => {
                let magnitude = if beam { 12 } else { 8 };
                (dir_x * magnitude, -6)
            }
            FireDirection::Upwards => (dir_x, if beam { -20 } else { -16 }),
            FireDirection::DiagonalUp => {
                let magnitude = if beam { 12 } else { 8 };
                (dir_x * magnitude, if beam { -20 } else { -16 })
            }
            FireDirection::DiagonalDown => {
                let magnitude = if beam { 12 } else { 8 };
                (dir_x * magnitude, if beam { 12 } else { 8 })
            }
            FireDirection::Downwards => (dir_x, if beam { 12 } else { 8 }),
        };
        // 旧 `PlaceBulletAtArmCannon 07:D306`：`StoreObjectPositionToTemp` → `ApplySpeedToPosition
        // 07:FD8F` → `LoadObjectPositionFromTemp 07:D638`（hi 写回 `and #$01`）。
        // `Temp02_ScrollDir = ScrollDir & #$02`：横向房（Left/Right，bit1=1）Y 越界失败、
        // 竖向房（Up/Down，bit1=0）X 越界失败；失败轴保留原 Samus 坐标（y 轴失败连带跳过
        // X 轴，x 轴失败保留已成功的 Y 更新）。`place_*` 忽略 carry 继续装弹。
        let horizontal = player.scroll_state().viewport.direction.code() & 2 != 0;
        let (y, x, page) =
            place_at_arm_cannon(request.origin, player.name_table_page(), offset_x, offset_y, horizontal);
        projectile.name_table_page = page;
        projectile.position = Position { x, y };

        match request.direction {
            FireDirection::Forwards => {
                let speed = if request.facing == Facing::Right { 4 } else { -4 };
                projectile.velocity_x = crate::player::Fixed::from_int(speed);
                projectile.velocity_y = crate::player::Fixed::ZERO;
            }
            FireDirection::Upwards => {
                projectile.velocity_x = crate::player::Fixed::ZERO;
                projectile.velocity_y = crate::player::Fixed::from_int(-4);
            }
            FireDirection::DiagonalUp => {
                // ±2.8008 px/tick：Q8.8 二补码（+2.8008 = 2+205/256，−2.8008 = −3+51/256）。
                let horizontal = if request.facing == Facing::Right {
                    crate::player::Fixed::new(2, 205)
                } else {
                    crate::player::Fixed::new(-3, 51)
                };
                projectile.velocity_x = horizontal;
                projectile.velocity_y = crate::player::Fixed::new(-3, 51);
            }
            FireDirection::DiagonalDown => {
                let horizontal = if request.facing == Facing::Right {
                    crate::player::Fixed::new(2, 205)
                } else {
                    crate::player::Fixed::new(-3, 51)
                };
                projectile.velocity_x = horizontal;
                projectile.velocity_y = crate::player::Fixed::new(2, 205);
            }
            FireDirection::Downwards => {
                projectile.velocity_x = crate::player::Fixed::ZERO;
                projectile.velocity_y = crate::player::Fixed::from_int(4);
            }
        }

        // 旧 `InitBullet` + `SetBulletAnim`（07:D16B/07:D35E）：常规/冰弹=RegularBullet(27)、
        // 波束=WaveBeam(125)、导弹=右/左/上（141/139/143）。
        let anim = match projectile.state {
            ProjectileState::WaveBeam => 125,
            ProjectileState::Missile => match (projectile.direction, projectile.facing) {
                (FireDirection::Upwards, _) => 143,
                (FireDirection::Forwards, Facing::Right) => 141,
                (FireDirection::Forwards, Facing::Left) => 139,
                // 现代斜向/向下导弹：沿用左右导弹帧号标识朝向，渲染层按方向重排图块。
                (FireDirection::DiagonalUp | FireDirection::DiagonalDown, Facing::Right) => 141,
                (FireDirection::DiagonalUp | FireDirection::DiagonalDown, Facing::Left) => 139,
                (FireDirection::Downwards, _) => 141,
            },
            _ => 27,
        };
        projectile.set_animation(anim);
        events.push(PlayerEvent::Shot);
        match projectile.state {
            ProjectileState::NormalBeam | ProjectileState::WaveBeam | ProjectileState::IceBeam => {
                events.push(PlayerEvent::BeamFired)
            }
            ProjectileState::Missile => events.push(PlayerEvent::MissileFired),
            _ => {}
        }
        self.projectiles[slot] = projectile;
    }

    /// 从玩家 tick 请求放置炸弹（旧 `CheckBombLaunch` 07:D150）。
    ///
    /// 资格（Rolling 路径、BOMBS、物理前 `speed_y==0`、`!on_elevator`）由 `Player::tick`
    /// 固化在请求存在性中；本方法不重查 post-tick 状态。
    pub fn place_bomb(&mut self, request: PlaceBombRequest, player: &mut Player, events: &mut Vec<PlayerEvent>) {
        self.sync_from_player(player);
        let Some(slot) = self.projectiles.iter().position(|p| p.state.is_empty()) else {
            return;
        };
        let mut projectile = Projectile::empty();
        // 同 `fire`：炸弹在 `UpdateSamus` 生成，本 tick 的 `UpdateSamusProjectiles`
        // 已经跑完，故生成 tick 不画（旧 07:CB29 调用序）。
        projectile.anim_frame = 255;
        projectile.on_screen = true;
        projectile.radius_y = 2;
        projectile.radius_x = 2;
        projectile.state = ProjectileState::BombPlaced;
        projectile.position = Position {
            x: request.origin.x,
            y: request.origin.y + 4,
        };
        // 炸弹页位 = Samus 页位（旧 `CheckBombLaunch` 抄 `hi`）。
        projectile.name_table_page = player.name_table_page();
        projectile.facing = player.facing;
        projectile.die_delay = BOMB_DIE_DELAY;
        // 旧 `BombInit`：`InitObjectXSlotAnimIndex(ObjAnim_BombTick=127)`。
        projectile.set_animation(127);
        events.push(PlayerEvent::Shot);
        events.push(PlayerEvent::BombPlaced);
        self.projectiles[slot] = projectile;
    }

    /// 帧尾 `CheckMissileToggle`（旧 07:DB17）：`SELECT` 沿/连发且 `missiles>0` → 翻转导弹模式。
    pub fn check_missile_toggle(&mut self, intent: &InputIntent, player: &mut Player) {
        if player.missiles > 0 && (intent.changed.select || intent.retrig.select) {
            player.missile_mode = !player.missile_mode;
        }
        self.missile_mode = player.missile_mode;
    }

    /// 外部标记某槽命中敌人：该槽在下一次更新 tick 进入 `Exploding`（命中本身不清槽）。
    pub fn mark_enemy_hit(&mut self, slot: usize) {
        if let Some(projectile) = self.projectiles.get_mut(slot) {
            if projectile.state.is_beam() || projectile.state == ProjectileState::Missile {
                projectile.pending_enemy_hit = true;
            }
        }
    }

    /// 当前帧计数（测试/诊断）。
    pub fn frame_count(&self) -> u32 {
        self.frame_count
    }

    // ---- 内部更新 ----

    fn update_one(&mut self, projectile: &mut Projectile, context: &ProjectileContext<'_>, area: u8) {
        // `draw_after_clear` 只表达「上一拍清槽后补画的一帧」，本拍开始复位。
        projectile.draw_after_clear = false;
        match projectile.state {
            ProjectileState::Empty => {}
            ProjectileState::NormalBeam | ProjectileState::IceBeam | ProjectileState::Missile => {
                self.update_straight(projectile, context, area);
            }
            ProjectileState::WaveBeam => self.update_wave(projectile, context, area),
            ProjectileState::Exploding => projectile.update_exploding(),
            ProjectileState::BombPlaced => {
                // BombInit：引信 0x18、进入 BombCountdown。
                projectile.state = ProjectileState::BombCountdown;
                projectile.die_delay = BOMB_DIE_DELAY;
            }
            ProjectileState::BombCountdown => self.update_bomb_countdown(projectile),
            ProjectileState::BombExplode => {
                self.update_bomb_explode(projectile, context.layout_for(projectile.name_table_page), area)
            }
        }
        // 旧 `DrawBullet` → `AnimDrawObject(1)`；`DrawBomb` → `AnimDrawObject(3)`。
        // 清槽后仍 `jmp DrawBullet`（`UpdateBulletExplode 07:D5C8`）→ 这一拍仍要推进动画并画一帧。
        let drawn = projectile.state != ProjectileState::Empty || projectile.draw_after_clear;
        if drawn {
            match projectile.state {
                ProjectileState::BombPlaced | ProjectileState::BombCountdown | ProjectileState::BombExplode => {
                    projectile.update_animation(3)
                }
                _ => projectile.update_animation(1),
            }
            // 旧 `ObjDrawFrame 07:DE4A`：`animFrame == FrameNone` 走 `ClearObjectCntrl`，不更新
            // `onScreen`；其余从帧流第 3 字节取 `radiusX` 后 `IsObjectVisible 07:DFDF`。
            if let Some((radius_y, radius_x)) = assets::obj_frame_radii(projectile.anim_frame) {
                projectile.radius_y = radius_y;
                projectile.radius_x = radius_x;
                projectile.on_screen = is_object_visible(
                    (projectile.position.x & 255) as u8,
                    (projectile.position.y & 255) as u8,
                    radius_x,
                    projectile.name_table_page,
                    context.display_page,
                    context.scroll_direction,
                    context.scroll_x,
                    context.scroll_y,
                );
            }
        }
    }

    fn is_area_blast_tile(tile: u16, area: u8) -> bool {
        if area & AREA_NUMBER_MASK == TOURIAN_AREA {
            return false;
        }
        if area & AREA_NUMBER_MASK == BRINSTAR_AREA {
            return (BRINSTAR_BLAST_TILE_START..BLAST_TILE_END).contains(&tile);
        }
        (OTHER_BLAST_TILE_START..BLAST_TILE_END).contains(&tile)
    }

    fn record_tourian_special_hit(&mut self, projectile: &Projectile, tile: u16, position: Position) {
        // 旧 `CheckBlastTile` 的 Tourian 分支：仅 Missile 命中特殊瓦/本体时登记；
        // 玻璃的 3×2 清瓦由 TileBlast（ptr.lo=$8C/ptr.hi=命中页+1/VRAMString01）实现，
        // 几何锚点 C-04 尚未反解，这里只上报命中，不伪造固定瓦格破坏。
        if projectile.state != ProjectileState::Missile {
            return;
        }
        if tile == GLASS_TILE {
            self.tourian_hits.push(TourianWeaponHit::Glass(position));
        } else if (ZEBETITE_TILE_START..=ZEBETITE_TILE_END).contains(&tile) {
            self.tourian_hits.push(TourianWeaponHit::Zebetite(position));
        } else if (MOTHER_BRAIN_TILE_START..=MOTHER_BRAIN_TILE_END).contains(&tile) {
            self.tourian_hits.push(TourianWeaponHit::MotherBrain(position));
        }
    }

    fn update_straight(&mut self, projectile: &mut Projectile, context: &ProjectileContext<'_>, area: u8) {
        if projectile.pending_enemy_hit {
            projectile.pending_enemy_hit = false;
            projectile.enter_exploding();
        }
        // 旧 `UpdateBullet_DeleteIfOffScreen 07:D5FC`：读上一 tick `ObjDrawFrame` 写入的
        // `onScreen` 位，0 则清槽（跨名表页后若落到不可见窗口，下一 tick 清）。
        if !projectile.on_screen {
            projectile.clear();
            return;
        }
        let layout = context.layout_for(projectile.name_table_page);
        let Some(tile) = tile_at(projectile.position, layout) else {
            projectile.clear();
            return;
        };
        if tile >= WALKABLE_TILE_MIN {
            // 空气/可通行：CollisionWithBG 直接 Move；失败（越界）清槽。
            if !move_projectile(projectile, context.horizontal()) {
                projectile.clear();
                return;
            }
            self.decrement_lifetime(projectile);
            return;
        }
        // 固实瓦（tile < 0xA0）：先判门瓦 `$4E`（Tourian 门同样必须先被通知），
        // 然后 Tourian 走 `CheckBlastTile` 双返回（所有弹种都爆炸消失；导弹另登记
        // 玻璃/Zebetite/MotherBrain，但玻璃不在此处伪造 3×2 瓦格破坏）；其余区域
        // 按可炸瓦区域规则（Brinstar 0x80..0x97 / 其他 0x70..0x97）记录并爆炸。
        if tile == 78 {
            self.door_hits.push(DoorHit::new(
                projectile.position,
                if projectile.state == ProjectileState::Missile {
                    DoorHitKind::Missile
                } else {
                    DoorHitKind::Beam
                },
                0,
            ));
        }
        if area & AREA_NUMBER_MASK == TOURIAN_AREA {
            self.record_tourian_special_hit(projectile, tile, projectile.position);
            projectile.enter_exploding();
            return;
        }
        if Self::is_area_blast_tile(tile, area) {
            self.record_blast_at(projectile.position, layout, projectile.name_table_page, area);
        }
        projectile.enter_exploding();
    }

    fn update_wave(&mut self, projectile: &mut Projectile, context: &ProjectileContext<'_>, area: u8) {
        if projectile.pending_enemy_hit {
            projectile.pending_enemy_hit = false;
            projectile.enter_exploding();
        }
        if !projectile.on_screen {
            projectile.clear();
            return;
        }
        let layout = context.layout_for(projectile.name_table_page);
        let Some(tile) = tile_at(projectile.position, layout) else {
            projectile.clear();
            return;
        };
        // 波束/导弹是可穿透波形：Tourian 实瓦不触发 `tourian_bullet_hit` 的
        // straight 弹双返回，仍移动到下一格并留在槽内（旧 `UpdateWaveBullet` 以
        // carry 区分两种路径的净效果均为移动一次）。门瓦先登记命中，导弹特瓦
        // 命中登记（Wave 非导弹不会登记）后继续移动。
        if tile == 78 {
            self.door_hits
                .push(DoorHit::new(projectile.position, DoorHitKind::Beam, 0));
        }
        if area & AREA_NUMBER_MASK == TOURIAN_AREA && tile < WALKABLE_TILE_MIN {
            self.record_tourian_special_hit(projectile, tile, projectile.position);
        }
        // 取本帧速度（旧 InstrID 当前项）；随后前进一步。
        // 现代斜向/向下波束（Phase 1 新增方向）不套 NES 水平/垂直波表：
        // 波表会把方向速度覆写成水平轨迹，见 verifier-p1-final P1。
        if matches!(projectile.direction, FireDirection::Forwards | FireDirection::Upwards) {
            let step = projectile.wave_step;
            projectile.apply_wave_step(step);
            projectile.wave_step = (step + 1) % crate::projectile::WAVE_TRAJECTORY_STEPS;
        }

        // 07:D580-D588：CollisionWithBG 对空气已 Move（carry set ⇒ 跳过第二次 Move）；
        // 对固实瓦只记可炸瓦/不移动（carry clear ⇒ 仍执行 UpdateBullet_Move，波束穿瓦
        // 继续前进，撞瓦不爆——D522 纠正）。两种路径净效果都是本 tick 移动一次。
        if tile < WALKABLE_TILE_MIN && Self::is_area_blast_tile(tile, area) {
            self.record_blast_at(projectile.position, layout, projectile.name_table_page, area);
        }
        if !move_projectile(projectile, context.horizontal()) {
            projectile.clear();
            return;
        }
        self.decrement_lifetime(projectile);
    }

    fn update_bomb_countdown(&mut self, projectile: &mut Projectile) {
        // 旧 07:D670：仅奇数 FrameCount 递减；到 0 切 BombExplode。
        if self.frame_count & 1 == 1 {
            if projectile.die_delay > 0 {
                projectile.die_delay -= 1;
            }
            if projectile.die_delay == 0 {
                projectile.state = ProjectileState::BombExplode;
                // 旧 `BombCountdown`：`InitObjectXSlotAnimIndex(ObjAnim_BombExplode=130)`。
                projectile.set_animation(130);
                self.pending_sfx.push(game_domain::sound::SfxId::BombExplode);
            }
        }
    }

    fn update_bomb_explode(&mut self, projectile: &mut Projectile, layout: &RoomLayout, area: u8) {
        // 旧 07:D691：每帧 `inc DieDelay`；DieDelay 1..5 对应 5 个爆炸相位（中心/上/下/左/右）。
        // `BombExplode` 动画（`ObjAnim_BombExplode` 8 帧、`DrawBomb` 每 3 帧换帧）到 `FrameNone`
        // 后下一 tick（T0+22）顶部 `animFrame == FrameNone` 清槽（`BOMB_EXPLODE_TICKS`）。
        projectile.die_delay = projectile.die_delay.wrapping_add(1);
        if projectile.die_delay <= BOMB_EXPLODE_PHASES {
            self.blast_bomb_phase(projectile, layout, area);
        }
        if projectile.die_delay >= BOMB_EXPLODE_TICKS {
            projectile.clear();
        }
    }

    fn blast_bomb_phase(&mut self, projectile: &Projectile, layout: &RoomLayout, area: u8) {
        let Some((column, row)) = tile_coords(projectile.position) else {
            return;
        };
        let (delta_column, delta_row) = match projectile.die_delay {
            1 => (0, 0),
            2 => (0, -2),
            3 => (0, 2),
            4 => (-2, 0),
            5 => (2, 0),
            _ => return,
        };
        let Some((target_column, target_row)) = offset_tile(column, row, delta_column, delta_row) else {
            return;
        };
        let Some(cell) = layout.cell(target_column, target_row) else {
            return;
        };
        if Self::is_area_blast_tile(cell.tile.tile, area) {
            self.record_blast_metatile(
                target_column,
                target_row,
                projectile.name_table_page,
                cell.tile.tile as u8,
                area,
            );
        }
    }

    fn record_blast_at(&mut self, position: Position, layout: &RoomLayout, page: u8, area: u8) {
        let Some((column, row)) = tile_coords(position) else {
            return;
        };
        let Some(cell) = layout.cell(column, row) else {
            return;
        };
        if is_blast_tile(cell.tile.tile) {
            self.record_blast_metatile(column, row, page, cell.tile.tile as u8, area);
        }
    }

    /// 旧 `IsBlastTile 07:E9BE`：命中的房间 RAM 指针先 `and #$DE` 对齐到 2×2 大瓦
    /// 左上角（清列 bit0、清行 bit0），随后 `TileBlasts`/`DrawTileBlast 07:FEDC` 按
    /// `VRAMString` 整块写 2×2 大瓦（`prg1_brinstar.asm:961` 等）。因此一次破坏会
    /// 记录整个 2×2 大瓦的四个房间瓦格，而非仅命中格。
    fn record_blast_metatile(&mut self, column: u16, row: u16, page: u8, tile: u8, area: u8) {
        let left = column & !1;
        let top = row & !1;
        self.record_destroyed(left, top);
        self.record_destroyed(left | 1, top);
        self.record_destroyed(left, top | 1);
        self.record_destroyed(left | 1, top | 1);
        if let (Ok(column), Ok(row)) = (u8::try_from(left), u8::try_from(top)) {
            self.tile_blast_claims
                .push(TileBlastClaim::new(column, row, page, tile, area));
        }
    }

    fn record_destroyed(&mut self, column: u16, row: u16) {
        let (Ok(column), Ok(row)) = (u8::try_from(column), u8::try_from(row)) else {
            return;
        };
        let entry = (column, row);
        if !self.destroyed_tiles.contains(&entry) {
            self.destroyed_tiles.push(entry);
        }
    }

    fn decrement_lifetime(&mut self, projectile: &mut Projectile) {
        if self.long_beam {
            return;
        }
        if projectile.die_delay > 0 {
            projectile.die_delay -= 1;
        }
        if projectile.die_delay == 0 {
            projectile.clear();
        }
    }
}

/// 新位置叠加速度整数部（像素/tick）。
///
/// ROM `ApplySpeedToPosition 07:FD8F`：
/// - 横向滚动房间（`ScrollDir & 2 != 0`）：X 越过 256 或 `<0` 不是失败，而是名表页
///   `hi` 进/借位（`inc Temp0B_PositionHi`，即 `name_table_page ^= 1`）并回绕继续飞；
///   Y 越出 `0..240` 失败（调用方清槽）。
/// - 竖向滚动房间：X 越界失败；Y 越出 `0..240` 时 `hi` 进/借位并回绕（`adc/sbc #$0F`
///   等价于 `mod 240`）。
///
/// 跨页后本 tick 仍存活：`ObjDrawFrame` 用新页/新滚动重算 `on_screen`，
/// `UpdateBullet_DeleteIfOffScreen 07:D5FC` 在**下一 tick 顶部**按该位清槽。
fn move_projectile(projectile: &mut Projectile, horizontal: bool) -> bool {
    // 每轴 Q8.8 余量向零截断累计（`frac == 0` 时步长与旧路径逐 tick 相同）。
    let total_x = i32::from(projectile.subpixel_x) + i32::from(projectile.velocity_x.q8());
    let total_y = i32::from(projectile.subpixel_y) + i32::from(projectile.velocity_y.q8());
    let step_x = total_x / 256;
    let step_y = total_y / 256;
    projectile.subpixel_x = (total_x - step_x * 256) as i16;
    projectile.subpixel_y = (total_y - step_y * 256) as i16;
    let next_x = projectile.position.x + step_x;
    let next_y = projectile.position.y + step_y;
    if horizontal {
        if !(0..SCREEN_HEIGHT).contains(&next_y) {
            return false;
        }
        if !(0..crate::projectile::SCREEN_WIDTH).contains(&next_x) {
            projectile.name_table_page ^= 1;
        }
        projectile.position.x = next_x.rem_euclid(crate::projectile::SCREEN_WIDTH);
        projectile.position.y = next_y;
        return true;
    }
    if !(0..crate::projectile::SCREEN_WIDTH).contains(&next_x) {
        return false;
    }
    if !(0..SCREEN_HEIGHT).contains(&next_y) {
        projectile.name_table_page ^= 1;
    }
    projectile.position.x = next_x;
    projectile.position.y = next_y.rem_euclid(SCREEN_HEIGHT);
    true
}

/// 对 `(column,row)` 施加有符号格偏移并在 `u16` 范围内返回。
fn offset_tile(column: u16, row: u16, delta_column: i32, delta_row: i32) -> Option<(u16, u16)> {
    let column = i32::from(column) + delta_column;
    let row = i32::from(row) + delta_row;
    if column < 0 || row < 0 {
        return None;
    }
    Some((u16::try_from(column).ok()?, u16::try_from(row).ok()?))
}

/// 旧 `PlaceBulletAtArmCannon 07:D306`：Samus 位置（`StoreObjectPositionToTemp 07:E8BE`）
/// 叠加上臂炮偏移（`ApplySpeedToPosition 07:FD8F`）后 `LoadObjectPositionFromTemp 07:D638`
/// 写回（hi `and #$01`）。返回 `(y, x, name_table_page)`；失败轴的回退语义与敌人
/// `apply_speed_to_position_parts` 相同：横向房（`ScrollDir & 2 != 0`）Y 越界失败并
/// 跳过 X；竖向房 X 越界失败，已成功的 Y 与 hi 进位保留（`PlaceBulletAtArmCannon`
/// 不检查 carry，仍照常装弹）。
fn place_at_arm_cannon(
    origin: Position,
    origin_page: u8,
    offset_x: i32,
    offset_y: i32,
    horizontal: bool,
) -> (i32, i32, u8) {
    let mut y = origin.y as u8;
    let mut x = origin.x as u8;
    let mut page = origin_page;
    let dy = offset_y as i8;
    if dy != 0 {
        let (value, carry) = y.overflowing_add(dy as u8);
        if dy > 0 {
            if carry || value >= 240 {
                let adjusted = value.wrapping_add(16);
                if horizontal {
                    return (i32::from(y), i32::from(x), page & 1);
                }
                y = adjusted;
                page = page.wrapping_add(1);
            } else {
                y = value;
            }
        } else if !carry {
            let adjusted = value.wrapping_sub(16);
            if horizontal {
                return (i32::from(y), i32::from(x), page & 1);
            }
            y = adjusted;
            page = page.wrapping_add(1);
        } else {
            y = value;
        }
    }
    let dx = offset_x as i8;
    if dx != 0 {
        let (value, carry) = x.overflowing_add(dx as u8);
        if dx > 0 {
            if carry {
                if !horizontal {
                    return (i32::from(y), i32::from(x), page & 1);
                }
                x = value;
                page = page.wrapping_add(1);
            } else {
                x = value;
            }
        } else if !carry {
            if !horizontal {
                return (i32::from(y), i32::from(x), page & 1);
            }
            x = value;
            page = page.wrapping_add(1);
        } else {
            x = value;
        }
    }
    (i32::from(y), i32::from(x), page & 1)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::player::{Fixed, Player, PlayerEvent};
    use game_domain::{Buttons, InputIntent, ProjectileState};
    use std::collections::BTreeMap;

    fn no_intent() -> InputIntent {
        InputIntent {
            held: Buttons::none(),
            changed: Buttons::none(),
            retrig: Buttons::none(),
        }
    }

    fn press_intent(button: &str) -> InputIntent {
        let mut buttons = Buttons::none();
        match button {
            "shoot" => buttons.shoot = true,
            "select" => buttons.select = true,
            other => panic!("unknown button {other}"),
        }
        InputIntent {
            held: buttons,
            changed: buttons,
            retrig: buttons,
        }
    }

    fn fire_request(player: &Player, direction: FireDirection) -> FireRequest {
        FireRequest {
            direction,
            facing: player.facing,
            origin: player.position,
        }
    }

    fn empty_weapons() -> (WeaponSystem, Player) {
        (WeaponSystem::new(), Player::new_ready())
    }

    fn all_blast_room() -> RoomLayout {
        let columns = 32u16;
        let rows = 30u16;
        let cells = (0..rows)
            .flat_map(|_| {
                (0..columns).map(|_| game_domain::RoomCell {
                    tile: game_domain::TileRef { tile: 140, palette: 0 },
                    passable: false,
                })
            })
            .collect();
        RoomLayout {
            columns,
            rows,
            cells,
            palette: 0,
        }
    }

    fn room_with_blasts(coords: &[(u16, u16)]) -> RoomLayout {
        let columns = 32u16;
        let rows = 30u16;
        let mut tiles: BTreeMap<(u16, u16), u16> = BTreeMap::new();
        for &(c, r) in coords {
            tiles.insert((c, r), 140);
        }
        let mut cells = Vec::new();
        for row in 0..rows {
            for column in 0..columns {
                let tile = tiles.get(&(column, row)).copied().unwrap_or(255);
                cells.push(game_domain::RoomCell {
                    tile: game_domain::TileRef { tile, palette: 0 },
                    passable: tile >= WALKABLE_TILE_MIN,
                });
            }
        }
        assert_eq!(cells.len(), usize::from(columns) * usize::from(rows));
        RoomLayout {
            columns,
            rows,
            cells,
            palette: 0,
        }
    }

    #[test]
    fn fire_finds_first_empty_slot_in_order() {
        let (mut weapons, mut player) = empty_weapons();
        let mut events = Vec::new();
        weapons.fire(fire_request(&player, FireDirection::Forwards), &mut player, &mut events);
        assert_eq!(weapons.projectiles[0].state, ProjectileState::NormalBeam);
        assert_eq!(weapons.projectiles[1].state, ProjectileState::Empty);
        assert_eq!(events, vec![PlayerEvent::Shot, PlayerEvent::BeamFired]);

        events.clear();
        weapons.fire(fire_request(&player, FireDirection::Forwards), &mut player, &mut events);
        assert_eq!(weapons.projectiles[1].state, ProjectileState::NormalBeam);
        events.clear();
        weapons.fire(fire_request(&player, FireDirection::Forwards), &mut player, &mut events);
        assert_eq!(weapons.projectiles[2].state, ProjectileState::NormalBeam);
        events.clear();
        weapons.fire(fire_request(&player, FireDirection::Forwards), &mut player, &mut events);
        assert!(events.is_empty(), "槽满时无事件、不覆盖");
    }

    #[test]
    fn wave_and_ice_priority_and_long_beam_sfx_bits() {
        let (mut weapons, mut player) = empty_weapons();
        player.abilities = AbilitySet::empty()
            .with(AbilitySet::WAVE_BEAM)
            .with(AbilitySet::ICE_BEAM)
            .with(AbilitySet::LONG_BEAM);
        let mut events = Vec::new();
        weapons.fire(fire_request(&player, FireDirection::Forwards), &mut player, &mut events);
        assert_eq!(weapons.projectiles[0].state, ProjectileState::IceBeam);
        assert!(weapons.projectiles[0].freezes_enemies);
        assert_eq!(weapons.has_beam_sfx, HAS_BEAM_SFX_ICE | HAS_BEAM_SFX_LONG);
        assert_eq!(events, vec![PlayerEvent::Shot, PlayerEvent::BeamFired]);
    }

    #[test]
    fn wave_only_starts_slot_one_at_sixth_step_and_slots_zero_two_at_zero() {
        let (mut weapons, mut player) = empty_weapons();
        player.abilities = AbilitySet::empty().with(AbilitySet::WAVE_BEAM);
        let mut events = Vec::new();
        weapons.fire(fire_request(&player, FireDirection::Forwards), &mut player, &mut events);
        weapons.fire(fire_request(&player, FireDirection::Forwards), &mut player, &mut events);
        weapons.fire(fire_request(&player, FireDirection::Forwards), &mut player, &mut events);
        assert_eq!(weapons.projectiles[0].wave_step, 0);
        assert_eq!(weapons.projectiles[1].wave_step, WAVE_SLOT_ONE_START_STEP);
        assert_eq!(weapons.projectiles[2].wave_step, 0);
        assert_eq!(weapons.projectiles[0].position.x, 140);
        assert_eq!(weapons.projectiles[0].position.y, 170);
    }

    #[test]
    fn slot_one_wave_actually_starts_at_step_six() {
        let (mut weapons, mut player) = empty_weapons();
        player.abilities = AbilitySet::empty().with(AbilitySet::WAVE_BEAM);
        let mut events = Vec::new();
        let empty = all_tiles_room(255);
        // 前两发都走波束：槽 0 起始 step 0（dy=-7），槽 1 起始 step 6（dy=+7）。
        weapons.fire(fire_request(&player, FireDirection::Forwards), &mut player, &mut events);
        weapons.fire(fire_request(&player, FireDirection::Forwards), &mut player, &mut events);
        assert_eq!(weapons.projectiles[0].wave_step, 0);
        assert_eq!(weapons.projectiles[1].wave_step, WAVE_SLOT_ONE_START_STEP);
        weapons.update_projectiles(&empty);
        assert_eq!(
            weapons.projectiles[0].position,
            Position { x: 143, y: 163 },
            "槽 0 用 step 0（dx=3, dy=-7）"
        );
        assert_eq!(
            weapons.projectiles[1].position,
            Position { x: 143, y: 177 },
            "槽 1 从 step 6 开始（dx=3, dy=+7），非 step 0"
        );
    }

    #[test]
    fn fire_offsets_follow_facing_and_direction() {
        let (mut weapons, mut player) = empty_weapons();
        let mut events = Vec::new();
        // 向右：+8, y-6。
        weapons.fire(fire_request(&player, FireDirection::Forwards), &mut player, &mut events);
        assert_eq!(weapons.projectiles[0].position, Position { x: 136, y: 170 });
        assert_eq!(weapons.projectiles[0].velocity_x.int_part(), 4);
        // 向左：-8, y-6。
        player.facing = Facing::Left;
        weapons.fire(fire_request(&player, FireDirection::Forwards), &mut player, &mut events);
        assert_eq!(weapons.projectiles[1].position, Position { x: 120, y: 170 });
        assert_eq!(weapons.projectiles[1].velocity_x.int_part(), -4);
        // 向上：x +1, y -16；速度 (0,-4)。
        weapons.fire(fire_request(&player, FireDirection::Upwards), &mut player, &mut events);
        assert_eq!(weapons.projectiles[2].position, Position { x: 127, y: 160 });
        assert_eq!(weapons.projectiles[2].velocity_y.int_part(), -4);
    }

    #[test]
    fn fire_upwards_in_vertical_room_wraps_y_and_increments_page() {
        let (mut weapons, mut player) = empty_weapons();
        player.position = Position { x: 128, y: 8 };
        let mut scroll = player.scroll_state().clone();
        scroll.viewport.direction = game_domain::ScrollDirection::Up;
        player.set_scroll_state(scroll);
        let mut events = Vec::new();
        weapons.fire(fire_request(&player, FireDirection::Upwards), &mut player, &mut events);
        // PlaceBulletAtArmCannon: y=8-16 越 0 → 竖滚房按 mod 240 回绕 + hi 进位；x+1。
        let projectile = &weapons.projectiles[0];
        assert_eq!(projectile.position, Position { x: 129, y: 232 });
        assert_eq!(projectile.name_table_page, 1);
    }

    #[test]
    fn fire_upwards_in_horizontal_room_keeps_origin_when_y_underflows() {
        let (mut weapons, mut player) = empty_weapons();
        player.position = Position { x: 128, y: 8 };
        let mut scroll = player.scroll_state().clone();
        scroll.viewport.direction = game_domain::ScrollDirection::Right;
        player.set_scroll_state(scroll);
        let mut events = Vec::new();
        weapons.fire(fire_request(&player, FireDirection::Upwards), &mut player, &mut events);
        // 横滚房 ApplySpeedToPosition 在 Y 轴越界失败并返回：X 偏移未应用（仍 128），
        // 装弹忽略 carry，写回原 Samus 位置/页位（即不翻转 hi）。
        let projectile = &weapons.projectiles[0];
        assert_eq!(projectile.position, Position { x: 128, y: 8 });
        assert_eq!(projectile.name_table_page, 0);
    }

    #[test]
    fn fire_in_vertical_room_x_failure_keeps_updated_y_and_page() {
        let (mut weapons, mut player) = empty_weapons();
        player.position = Position { x: 0, y: 100 };
        player.facing = Facing::Left;
        let mut scroll = player.scroll_state().clone();
        scroll.viewport.direction = game_domain::ScrollDirection::Up;
        player.set_scroll_state(scroll);
        let mut events = Vec::new();
        weapons.fire(fire_request(&player, FireDirection::Forwards), &mut player, &mut events);
        // 竖滚房：y=100-6=94 成功；x=0-8 借位失败（回退 X，保留 Y 更新，页位不变）。
        let projectile = &weapons.projectiles[0];
        assert_eq!(projectile.position, Position { x: 0, y: 94 });
        assert_eq!(projectile.name_table_page, 0);
    }

    #[test]
    fn fire_in_horizontal_room_x_wrap_flips_page_like_apply_speed_to_position() {
        let (mut weapons, mut player) = empty_weapons();
        player.position = Position { x: 250, y: 100 };
        let mut scroll = player.scroll_state().clone();
        scroll.viewport.direction = game_domain::ScrollDirection::Right;
        player.set_scroll_state(scroll);
        let mut events = Vec::new();
        weapons.fire(fire_request(&player, FireDirection::Forwards), &mut player, &mut events);
        let projectile = &weapons.projectiles[0];
        assert_eq!(projectile.position, Position { x: 2, y: 94 });
        assert_eq!(projectile.name_table_page, 1);
    }

    #[test]
    fn wave_upwards_offset_uses_minus_twenty() {
        let (mut weapons, mut player) = empty_weapons();
        player.abilities = AbilitySet::empty().with(AbilitySet::WAVE_BEAM);
        let mut events = Vec::new();
        weapons.fire(fire_request(&player, FireDirection::Upwards), &mut player, &mut events);
        assert_eq!(weapons.projectiles[0].position, Position { x: 129, y: 156 });
    }

    #[test]
    fn missile_mode_fires_only_into_slot_zero_and_blocks_other_slots() {
        let (mut weapons, mut player) = empty_weapons();
        player.missile_mode = true;
        player.missiles = 2;
        let mut events = Vec::new();

        // 槽 0 空：导弹入槽 0。
        weapons.fire(fire_request(&player, FireDirection::Forwards), &mut player, &mut events);
        assert_eq!(weapons.projectiles[0].state, ProjectileState::Missile);
        assert_eq!(player.missiles, 1);
        assert!(player.missile_mode);
        assert_eq!(events, vec![PlayerEvent::Shot, PlayerEvent::MissileFired]);

        // 槽 0 已占：即使槽 1/2 空也不能发普通弹（ROM 07:D1F7-D20F）。
        events.clear();
        weapons.fire(fire_request(&player, FireDirection::Forwards), &mut player, &mut events);
        assert!(events.is_empty());
        assert_eq!(player.missiles, 1);
        assert_eq!(weapons.projectiles[1].state, ProjectileState::Empty);
        assert!(player.missile_mode);
    }

    #[test]
    fn last_missile_clears_missile_mode_and_count_wraps_for_zero() {
        let (mut weapons, mut player) = empty_weapons();
        player.missile_mode = true;
        player.missiles = 1;
        let mut events = Vec::new();
        weapons.fire(fire_request(&player, FireDirection::Forwards), &mut player, &mut events);
        assert_eq!(player.missiles, 0);
        assert!(!player.missile_mode);
        assert!(!weapons.missile_mode);

        let (mut weapons, mut player) = empty_weapons();
        player.missile_mode = true;
        player.missiles = 0;
        weapons.fire(fire_request(&player, FireDirection::Forwards), &mut player, &mut events);
        assert_eq!(weapons.projectiles[0].state, ProjectileState::Missile);
        assert_eq!(player.missiles, 255);
        assert!(player.missile_mode, "wrapping_sub 非零时不退出模式（ROM dec/bne）");
    }

    #[test]
    fn select_toggles_missile_mode_only_when_missiles_remaining() {
        let (mut weapons, mut player) = empty_weapons();
        let intent = press_intent("select");
        weapons.check_missile_toggle(&intent, &mut player);
        assert!(!player.missile_mode, "missiles=0 不切换");
        player.missiles = 1;
        weapons.check_missile_toggle(&intent, &mut player);
        assert!(player.missile_mode);
        assert!(weapons.missile_mode);
        weapons.check_missile_toggle(&press_intent("select"), &mut player);
        assert!(!player.missile_mode);
        assert!(!weapons.missile_mode);
        // retrig 同样触发。
        weapons.check_missile_toggle(
            &InputIntent {
                held: Buttons::none(),
                changed: Buttons::none(),
                retrig: Buttons {
                    select: true,
                    ..Buttons::none()
                },
            },
            &mut player,
        );
        assert!(player.missile_mode);
    }

    #[test]
    fn normal_beam_moves_four_pixels_per_tick_and_expires_after_twelve_ticks() {
        let (mut weapons, mut player) = empty_weapons();
        let mut events = Vec::new();
        let layout = room_with_blasts(&[]);
        weapons.fire(fire_request(&player, FireDirection::Forwards), &mut player, &mut events);
        let start_x = weapons.projectiles[0].position.x;
        for tick in 1..=11u8 {
            weapons.update_projectiles(&layout);
            assert_eq!(weapons.projectiles[0].state, ProjectileState::NormalBeam, "tick {tick}");
            assert_eq!(weapons.projectiles[0].position.x, start_x + 4 * i32::from(tick));
        }
        // 第 12 帧：移动后寿命归零 ⇒ 清槽。
        weapons.update_projectiles(&layout);
        assert_eq!(weapons.projectiles[0].state, ProjectileState::Empty);
    }

    #[test]
    fn newly_spawned_projectile_is_not_drawn_until_next_tick_animation_update() {
        // 旧 `UpdateWorld 07:CB29`：`UpdateSamusProjectiles 07:D4BF` 先跑（更新 + 画 OAM），
        // `UpdateSamus 07:CC0D` 后跑（此处 `FireSamusProjectile 07:D1EE` 才建槽）；
        // 新槽的 `animFrame` 在生成 tick 没写，下一 tick `UpdateObjAnim 07:DC8F` 才写。
        // 场景投影因此必须跳过生成 tick 的弹精灵（anim_frame=0xFF 与敌方 0xFF 哨兵同义）。
        let (mut weapons, mut player) = empty_weapons();
        let mut events = Vec::new();
        let layout = room_with_blasts(&[]);
        weapons.fire(fire_request(&player, FireDirection::Forwards), &mut player, &mut events);
        assert_eq!(weapons.projectiles[0].anim_frame, 255);
        weapons.update_projectiles(&layout);
        assert_eq!(weapons.projectiles[0].anim_frame, 40);

        // 炸弹同理：`place_bomb` 在 UpdateSamus 侧生成，生成 tick 不画。
        let (mut weapons, mut player) = empty_weapons();
        let mut events = Vec::new();
        weapons.place_bomb(
            PlaceBombRequest {
                origin: Position { x: 100, y: 160 },
            },
            &mut player,
            &mut events,
        );
        assert_eq!(weapons.projectiles[0].anim_frame, 255);
        weapons.update_projectiles(&layout);
        // ObjAnim_BombTick=127 → 资产表 frame 78，下一 tick 首帧动画。
        assert_eq!(weapons.projectiles[0].anim_frame, 78);
    }

    #[test]
    fn straight_beam_survives_horizontal_offscreen_one_tick_and_clears_next() {
        let (mut weapons, mut player) = empty_weapons();
        player.abilities = AbilitySet::empty().with(AbilitySet::LONG_BEAM);
        player.position = Position { x: 244, y: 176 };
        let mut events = Vec::new();
        weapons.fire(fire_request(&player, FireDirection::Forwards), &mut player, &mut events);
        let layout = room_with_blasts(&[]);
        assert_eq!(weapons.projectiles[0].position.x, 252);
        assert_eq!(weapons.projectiles[0].name_table_page, 0);
        // 本 tick 可见并跨过右边界：ROM 07:FD8F 横向滚动房回绕低字节并翻转名表页。
        weapons.update_projectiles(&layout);
        assert_eq!(weapons.projectiles[0].state, ProjectileState::NormalBeam);
        assert_eq!(weapons.projectiles[0].position.x, 0);
        assert_eq!(weapons.projectiles[0].name_table_page, 1);
        // 回绕后落在另一页（与 display_page 不同且 carry=1）→ onScreen=0；
        // 下一 tick 顶部 DeleteIfOffScreen 才清槽（ROM 07:D5FC）。
        weapons.update_projectiles(&layout);
        assert_eq!(weapons.projectiles[0].state, ProjectileState::Empty);
    }

    #[test]
    fn straight_beam_is_cleared_same_tick_when_vertical_bounds_fail() {
        let (mut weapons, mut player) = empty_weapons();
        let mut events = Vec::new();
        let layout = room_with_blasts(&[]);
        weapons.fire(fire_request(&player, FireDirection::Forwards), &mut player, &mut events);
        // 构造贴顶向上速度：Y 越出 0..240 在 ApplySpeedToPosition 直接失败，调用方清槽。
        weapons.projectiles[0].position = Position { x: 128, y: 2 };
        weapons.projectiles[0].velocity_y = Fixed::from_int(-4);
        weapons.update_projectiles(&layout);
        assert_eq!(weapons.projectiles[0].state, ProjectileState::Empty);
    }

    #[test]
    fn horizontal_room_wraps_bullet_across_left_edge_and_flips_page() {
        let layout = room_with_blasts(&[]);
        let mut weapons = WeaponSystem::new();
        let mut beam = Projectile::empty();
        beam.state = ProjectileState::NormalBeam;
        beam.position = Position { x: 0, y: 128 };
        beam.velocity_x = Fixed::from_int(-4);
        beam.die_delay = BEAM_DIE_DELAY;
        beam.on_screen = true;
        weapons.projectiles[0] = beam;
        weapons.update_projectiles(&layout);
        assert_eq!(weapons.projectiles[0].state, ProjectileState::NormalBeam);
        assert_eq!(weapons.projectiles[0].position.x, 252);
        assert_eq!(weapons.projectiles[0].name_table_page, 1);
    }

    #[test]
    fn horizontal_room_clears_bullet_when_y_goes_out_of_bounds() {
        let layout = room_with_blasts(&[]);
        let mut weapons = WeaponSystem::new();
        let mut beam = Projectile::empty();
        beam.state = ProjectileState::NormalBeam;
        beam.position = Position { x: 128, y: 236 };
        beam.velocity_y = Fixed::from_int(4);
        beam.die_delay = BEAM_DIE_DELAY;
        beam.on_screen = true;
        weapons.projectiles[0] = beam;
        weapons.update_projectiles(&layout);
        assert_eq!(weapons.projectiles[0].state, ProjectileState::Empty);
    }

    #[test]
    fn vertical_room_clears_bullet_on_x_escape_and_wraps_y_with_page_flip() {
        let layout = room_with_blasts(&[]);
        let context = ProjectileContext {
            layout: &layout,
            other_layout: None,
            active_page: 0,
            scroll_x: 0,
            scroll_y: 0,
            display_page: 0,
            scroll_direction: ScrollDirection::Down,
        };
        let mut weapons = WeaponSystem::new();
        let mut horizontal = Projectile::empty();
        horizontal.state = ProjectileState::NormalBeam;
        horizontal.position = Position { x: 252, y: 128 };
        horizontal.velocity_x = Fixed::from_int(4);
        horizontal.die_delay = BEAM_DIE_DELAY;
        horizontal.on_screen = true;
        weapons.projectiles[0] = horizontal;
        weapons.update_projectiles_with_context(context, 0);
        assert_eq!(weapons.projectiles[0].state, ProjectileState::Empty);

        let mut falling = Projectile::empty();
        falling.state = ProjectileState::NormalBeam;
        falling.position = Position { x: 128, y: 236 };
        falling.velocity_y = Fixed::from_int(4);
        falling.die_delay = BEAM_DIE_DELAY;
        falling.on_screen = true;
        weapons.projectiles[1] = falling;
        weapons.update_projectiles_with_context(context, 0);
        assert_eq!(weapons.projectiles[1].state, ProjectileState::NormalBeam);
        assert_eq!(weapons.projectiles[1].position.y, 0);
        assert_eq!(weapons.projectiles[1].name_table_page, 1);
    }

    #[test]
    fn long_beam_skips_lifetime_decrement() {
        let (mut weapons, mut player) = empty_weapons();
        player.abilities = AbilitySet::empty().with(AbilitySet::LONG_BEAM);
        let mut events = Vec::new();
        let layout = room_with_blasts(&[]);
        weapons.fire(fire_request(&player, FireDirection::Forwards), &mut player, &mut events);
        assert!(weapons.long_beam);
        for _ in 0..20 {
            weapons.update_projectiles(&layout);
        }
        assert_eq!(weapons.projectiles[0].state, ProjectileState::NormalBeam);
        // 出屏清槽（不依赖寿命）。
        while weapons.projectiles[0].state != ProjectileState::Empty {
            weapons.update_projectiles(&layout);
        }
    }

    #[test]
    fn wave_trajectory_follows_rom_table_and_turns_left() {
        let (mut weapons, mut player) = empty_weapons();
        player.abilities = AbilitySet::empty().with(AbilitySet::WAVE_BEAM);
        let mut events = Vec::new();
        let layout = room_with_blasts(&[]);
        weapons.fire(fire_request(&player, FireDirection::Forwards), &mut player, &mut events);
        // 波束前向偏移 +12, y-6；(128,176) → (140,170)。
        let mut expected = weapons.projectiles[0].position;
        assert_eq!(expected, Position { x: 140, y: 170 });
        // 水平表：x 恒 +3；y = -7,-5,-1,1,5,7,7,5,1,-1,-5,-7。
        let expected_y_offsets = [-7, -5, -1, 1, 5, 7, 7, 5, 1, -1, -5];
        for offset in expected_y_offsets {
            weapons.update_projectiles(&layout);
            expected.x += 3;
            expected.y += offset;
            assert_eq!(weapons.projectiles[0].position, expected);
            assert_eq!(weapons.projectiles[0].state, ProjectileState::WaveBeam);
        }
        // 第 12 帧：移动后寿命归零 ⇒ 清槽。
        weapons.update_projectiles(&layout);
        assert_eq!(weapons.projectiles[0].state, ProjectileState::Empty);
    }

    #[test]
    fn wave_upwards_uses_vertical_table() {
        let (mut weapons, mut player) = empty_weapons();
        player.abilities = AbilitySet::empty().with(AbilitySet::WAVE_BEAM);
        let mut events = Vec::new();
        let layout = room_with_blasts(&[]);
        weapons.fire(fire_request(&player, FireDirection::Upwards), &mut player, &mut events);
        // 向上波束：x+1, y-20 → (129,156)。
        let mut expected = weapons.projectiles[0].position;
        assert_eq!(expected, Position { x: 129, y: 156 });
        // 垂直表：y 恒 -3；x = 7,5,1,-1,-5,-7,-7,-5,-1,1,5（第 12 步后寿命尽）。
        let expected_x_offsets = [7, 5, 1, -1, -5, -7, -7, -5, -1, 1, 5];
        for dx in expected_x_offsets {
            weapons.update_projectiles(&layout);
            expected.x += dx;
            expected.y -= 3;
            assert_eq!(weapons.projectiles[0].position, expected);
        }
        weapons.update_projectiles(&layout);
        assert_eq!(weapons.projectiles[0].state, ProjectileState::Empty);
    }

    #[test]
    fn wave_hits_solid_without_exploding_and_still_moves() {
        let (mut weapons, mut player) = empty_weapons();
        player.abilities = AbilitySet::empty().with(AbilitySet::WAVE_BEAM);
        let mut events = Vec::new();
        // 全房 tile=100（Brinstar 固实且不可炸）：波束按 ROM 仍 Move（7:D580-D588）。
        let room = all_tiles_room(100);
        weapons.fire(fire_request(&player, FireDirection::Forwards), &mut player, &mut events);
        weapons.update_projectiles(&room);
        assert_eq!(
            weapons.projectiles[0].state,
            ProjectileState::WaveBeam,
            "波束撞固实瓦不爆炸（D522 纠正）"
        );
        assert_eq!(weapons.projectiles[0].position, Position { x: 143, y: 163 });
        assert!(weapons.destroyed_tiles.is_empty());
        // 路径继续（下一帧仍移动）。
        weapons.update_projectiles(&room);
        assert_eq!(weapons.projectiles[0].position, Position { x: 146, y: 158 });
    }

    fn all_tiles_room(tile: u16) -> RoomLayout {
        let columns = 32u16;
        let rows = 30u16;
        let mut cells = Vec::new();
        for _row in 0..rows {
            for _column in 0..columns {
                cells.push(game_domain::RoomCell {
                    tile: game_domain::TileRef { tile, palette: 0 },
                    passable: tile >= WALKABLE_TILE_MIN,
                });
            }
        }
        RoomLayout {
            columns,
            rows,
            cells,
            palette: 0,
        }
    }

    #[test]
    fn tiles_152_through_159_are_solid_and_not_blastable() {
        // 8x16 对齐固定阈值：152=0x98..159=0x9F 属固实碰撞（<160）但不可炸（>=152）。
        for tile in [152u16, 159] {
            let room = all_tiles_room(tile);
            let (mut weapons, mut player) = empty_weapons();
            let mut events = Vec::new();
            weapons.fire(fire_request(&player, FireDirection::Forwards), &mut player, &mut events);
            weapons.update_projectiles(&room);
            assert_eq!(
                weapons.projectiles[0].state,
                ProjectileState::Exploding,
                "tile {tile} 应为固实碰撞而非可通行"
            );
            assert_eq!(weapons.projectiles[0].position, Position { x: 136, y: 170 });
        }
        // 160 则可通行（阈值上方）。
        let room = all_tiles_room(160);
        let (mut weapons, mut player) = empty_weapons();
        let mut events = Vec::new();
        weapons.fire(fire_request(&player, FireDirection::Forwards), &mut player, &mut events);
        weapons.update_projectiles(&room);
        assert_eq!(weapons.projectiles[0].position, Position { x: 140, y: 170 });
        assert_eq!(weapons.projectiles[0].state, ProjectileState::NormalBeam);
    }

    #[test]
    fn normal_beam_collides_with_solid_without_moving_and_enters_exploding() {
        let (mut weapons, mut player) = empty_weapons();
        let mut events = Vec::new();
        // 普通弹前向起点 (136,170)；col18 (x>=144) 固实且不可炸。
        let columns = 32usize;
        let rows = 30usize;
        let cells = (0..rows)
            .flat_map(|row| {
                (0..columns).map(move |column| {
                    let tile = if column == 18 && row >= 15 { 100 } else { 255 };
                    game_domain::RoomCell {
                        tile: game_domain::TileRef { tile, palette: 0 },
                        passable: tile >= WALKABLE_TILE_MIN,
                    }
                })
            })
            .collect();
        let layout = RoomLayout {
            columns: 32,
            rows: 30,
            cells,
            palette: 0,
        };
        weapons.fire(fire_request(&player, FireDirection::Forwards), &mut player, &mut events);
        weapons.update_projectiles(&layout); // 136→140（检查点 col17）
        assert_eq!(weapons.projectiles[0].position.x, 140);
        weapons.update_projectiles(&layout); // 140→144（检查点 col17）
        assert_eq!(weapons.projectiles[0].position.x, 144);
        weapons.update_projectiles(&layout); // 检查点 col18 固实 → 不移动、Exploding
        assert_eq!(weapons.projectiles[0].state, ProjectileState::Exploding);
        assert_eq!(weapons.projectiles[0].position.x, 144);
        weapons.update_projectiles(&layout); // Exploding 2→1
        assert_eq!(weapons.projectiles[0].state, ProjectileState::Exploding);
        weapons.update_projectiles(&layout); // 1→清槽
        assert_eq!(weapons.projectiles[0].state, ProjectileState::Empty);
    }

    #[test]
    fn exploding_projectile_draws_one_frame_after_status_cleared() {
        // 旧 `UpdateBulletExplode 07:D5C8`：`animFrame == FrameNone` 时把 `status` 清 0
        // （`07:D5D7`），但随后仍 `jmp DrawBullet` → `AnimDrawObject(1)`（`07:D5EC`），
        // 本 tick 动画回 reset 首帧并 `ObjDrawFrame` 写一帧 OAM。原版行为如此（quirk）。
        let (mut weapons, mut player) = empty_weapons();
        let mut events = Vec::new();
        let columns = 32usize;
        let rows = 30usize;
        let cells = (0..rows)
            .flat_map(|row| {
                (0..columns).map(move |column| {
                    let tile = if column == 18 && row >= 15 { 100 } else { 255 };
                    game_domain::RoomCell {
                        tile: game_domain::TileRef { tile, palette: 0 },
                        passable: tile >= WALKABLE_TILE_MIN,
                    }
                })
            })
            .collect();
        let layout = RoomLayout {
            columns: 32,
            rows: 30,
            cells,
            palette: 0,
        };
        weapons.fire(fire_request(&player, FireDirection::Forwards), &mut player, &mut events);
        weapons.update_projectiles(&layout); // 136→140
        weapons.update_projectiles(&layout); // 140→144
        weapons.update_projectiles(&layout); // 撞 col18 → Exploding（首帧）
        assert_eq!(weapons.projectiles[0].state, ProjectileState::Exploding);
        let explode_frame = weapons.projectiles[0].anim_frame;
        weapons.update_projectiles(&layout); // 取到 FrameNone，仍 Exploding
        assert_eq!(weapons.projectiles[0].state, ProjectileState::Exploding);
        weapons.update_projectiles(&layout); // 清槽，但本拍仍补画 reset 首帧
        assert_eq!(weapons.projectiles[0].state, ProjectileState::Empty);
        assert!(weapons.projectiles[0].draw_after_clear);
        assert_eq!(weapons.projectiles[0].anim_frame, explode_frame);
        weapons.update_projectiles(&layout); // 下一拍复位，不再绘制
        assert!(!weapons.projectiles[0].draw_after_clear);
    }

    #[test]
    fn normal_beam_blast_tile_records_destroyed_and_explodes() {
        let (mut weapons, mut player) = empty_weapons();
        let mut events = Vec::new();
        let layout = all_blast_room();
        weapons.fire(fire_request(&player, FireDirection::Forwards), &mut player, &mut events);
        // 起点 (136,170) 格 (17,21) 可炸 → 对齐 2×2 大瓦并爆炸，不移动。
        weapons.update_projectiles(&layout);
        assert_eq!(weapons.projectiles[0].state, ProjectileState::Exploding);
        assert_eq!(weapons.projectiles[0].position, Position { x: 136, y: 170 });
        assert_eq!(weapons.destroyed_tiles, vec![(16, 20), (17, 20), (16, 21), (17, 21)]);
    }

    #[test]
    fn enemy_hit_marks_exploding_but_movement_continues_this_tick() {
        let (mut weapons, mut player) = empty_weapons();
        let mut events = Vec::new();
        let layout = room_with_blasts(&[]);
        weapons.fire(fire_request(&player, FireDirection::Forwards), &mut player, &mut events);
        weapons.mark_enemy_hit(0);
        weapons.update_projectiles(&layout);
        assert_eq!(weapons.projectiles[0].state, ProjectileState::Exploding);
        assert_eq!(weapons.projectiles[0].position.x, 140);
        weapons.update_projectiles(&layout); // 2→1
        assert_eq!(weapons.projectiles[0].state, ProjectileState::Exploding);
        weapons.update_projectiles(&layout); // 清槽
        assert_eq!(weapons.projectiles[0].state, ProjectileState::Empty);
    }

    #[test]
    fn missile_hits_solid_and_explodes_after_moving_in_air() {
        let (mut weapons, mut player) = empty_weapons();
        player.missile_mode = true;
        player.missiles = 1;
        let mut events = Vec::new();
        let layout = room_with_blasts(&[(18, 21)]);
        weapons.fire(fire_request(&player, FireDirection::Forwards), &mut player, &mut events);
        assert_eq!(weapons.projectiles[0].state, ProjectileState::Missile);
        assert_eq!(weapons.projectiles[0].die_delay, MISSILE_DIE_DELAY);
        weapons.update_projectiles(&layout); // 136→140
        weapons.update_projectiles(&layout); // 140→144
        weapons.update_projectiles(&layout); // 检查点 col18 可炸 → 炸瓦 + Exploding 不移动
        assert_eq!(weapons.destroyed_tiles, vec![(18, 20), (19, 20), (18, 21), (19, 21)]);
        assert_eq!(weapons.projectiles[0].state, ProjectileState::Exploding);
        assert_eq!(weapons.projectiles[0].position.x, 144);
    }

    #[test]
    fn ice_projectile_physics_matches_normal_beam() {
        let (mut weapons, mut player) = empty_weapons();
        player.abilities = AbilitySet::empty().with(AbilitySet::ICE_BEAM);
        let mut events = Vec::new();
        let layout = room_with_blasts(&[]);
        weapons.fire(fire_request(&player, FireDirection::Forwards), &mut player, &mut events);
        let p = &weapons.projectiles[0];
        assert_eq!(p.state, ProjectileState::IceBeam);
        assert_eq!(p.die_delay, 12);
        assert!(p.freezes_enemies);
        assert_eq!(weapons.has_beam_sfx & HAS_BEAM_SFX_ICE, HAS_BEAM_SFX_ICE);
        weapons.update_projectiles(&layout);
        assert_eq!(weapons.projectiles[0].position.x, 140);
        assert_eq!(weapons.projectiles[0].die_delay, 11);
    }

    #[test]
    fn bomb_placement_uses_origin_plus_four_and_empties_slots() {
        let (mut weapons, mut player) = empty_weapons();
        let mut events = Vec::new();
        let origin = Position { x: 100, y: 180 };
        weapons.place_bomb(PlaceBombRequest { origin }, &mut player, &mut events);
        assert_eq!(weapons.projectiles[0].state, ProjectileState::BombPlaced);
        assert_eq!(weapons.projectiles[0].position, Position { x: 100, y: 184 });
        assert_eq!(events, vec![PlayerEvent::Shot, PlayerEvent::BombPlaced]);
        events.clear();
        weapons.place_bomb(PlaceBombRequest { origin }, &mut player, &mut events);
        weapons.place_bomb(PlaceBombRequest { origin }, &mut player, &mut events);
        assert_eq!(weapons.projectiles[2].state, ProjectileState::BombPlaced);
        events.clear();
        weapons.place_bomb(PlaceBombRequest { origin }, &mut player, &mut events);
        assert!(events.is_empty(), "槽满不放置、不产生事件");
    }

    #[test]
    fn bomb_placed_counter_ticks_on_odd_frames_and_reaches_countdown() {
        let (mut weapons, mut player) = empty_weapons();
        let mut events = Vec::new();
        let layout = room_with_blasts(&[]);
        weapons.place_bomb(
            PlaceBombRequest {
                origin: Position { x: 100, y: 180 },
            },
            &mut player,
            &mut events,
        );
        // update #1: BombPlaced → BombCountdown（DieDelay=0x18=24）。
        weapons.update_projectiles(&layout);
        assert_eq!(weapons.projectiles[0].state, ProjectileState::BombCountdown);
        assert_eq!(weapons.projectiles[0].die_delay, 24);
        // 帧计数从 #1 起每次 update +1；#2（偶）不递减、#3（奇）递减。
        for update in 2..=48u32 {
            weapons.update_projectiles(&layout);
            let decrements = (update - 1) / 2;
            assert_eq!(
                weapons.projectiles[0].die_delay,
                24 - decrements as u8,
                "update {update}"
            );
            assert_eq!(
                weapons.projectiles[0].state,
                ProjectileState::BombCountdown,
                "update {update}"
            );
        }
        assert_eq!(weapons.projectiles[0].die_delay, 1);
        // update #49（奇帧）→ DieDelay 0 ⇒ 进入 BombExplode。
        weapons.update_projectiles(&layout);
        assert_eq!(weapons.projectiles[0].state, ProjectileState::BombExplode);
        assert_eq!(weapons.projectiles[0].die_delay, 0);
        assert_eq!(weapons.take_pending_sfx(), vec![game_domain::sound::SfxId::BombExplode]);
    }

    #[test]
    fn bomb_explosion_five_phases_destroys_expected_tiles_and_clears() {
        let (mut weapons, mut player) = empty_weapons();
        let mut events = Vec::new();
        // 炸弹在 (100, 184) → col 12, row 23；五个相位分别命中 (12,23)、(12,21)、(12,25)、(10,23)、(14,23)。
        let blast_coords = [(12u16, 23u16), (12, 21), (12, 25), (10, 23), (14, 23)];
        let layout = room_with_blasts(&blast_coords);
        weapons.place_bomb(
            PlaceBombRequest {
                origin: Position { x: 100, y: 180 },
            },
            &mut player,
            &mut events,
        );
        // 直接让 die_delay 到临界之前：更新至 BombCountdown die_delay=24。
        weapons.update_projectiles(&layout);
        // 手动等到切换点：偶数帧不递减；共 24 次奇数递减 → 48 tick，从 frame1 到 frame49 后……为确定切换
        // 直接逐帧跑到状态变化。
        let mut guard = 0;
        while weapons.projectiles[0].state == ProjectileState::BombCountdown {
            weapons.update_projectiles(&layout);
            guard += 1;
            assert!(guard < 200);
        }
        assert_eq!(weapons.projectiles[0].state, ProjectileState::BombExplode);
        assert!(weapons.destroyed_tiles.is_empty(), "切换帧不炸");
        // 之后 5 个 update → 5 个相位依次炸；动画时长内（到第 21 tick）槽保持 BombExplode，
        // 第 22 个 update 顶部（动画到 FrameNone 后的下一 tick）清槽（ROM 07:D691）。
        for phase in 1..=5u8 {
            weapons.update_projectiles(&layout);
            assert_eq!(weapons.projectiles[0].die_delay, phase);
            assert_eq!(weapons.destroyed_tiles.len(), usize::from(phase) * 4, "phase {phase}");
        }
        assert_eq!(
            weapons.destroyed_tiles,
            vec![
                (12, 22),
                (13, 22),
                (12, 23),
                (13, 23),
                (12, 20),
                (13, 20),
                (12, 21),
                (13, 21),
                (12, 24),
                (13, 24),
                (12, 25),
                (13, 25),
                (10, 22),
                (11, 22),
                (10, 23),
                (11, 23),
                (14, 22),
                (15, 22),
                (14, 23),
                (15, 23),
            ]
        );
        // tick 6..=21：槽仍为 BombExplode，不再产生炸瓦。
        for tick in 6..=21u8 {
            weapons.update_projectiles(&layout);
            assert_eq!(
                weapons.projectiles[0].state,
                ProjectileState::BombExplode,
                "tick {tick} 动画未完，槽应保持 BombExplode"
            );
            assert_eq!(weapons.projectiles[0].die_delay, tick);
        }
        // tick 22：清槽（T0+22）。
        weapons.update_projectiles(&layout);
        assert_eq!(weapons.projectiles[0].state, ProjectileState::Empty);
        assert_eq!(
            weapons.destroyed_tiles,
            vec![
                (12, 22),
                (13, 22),
                (12, 23),
                (13, 23),
                (12, 20),
                (13, 20),
                (12, 21),
                (13, 21),
                (12, 24),
                (13, 24),
                (12, 25),
                (13, 25),
                (10, 22),
                (11, 22),
                (10, 23),
                (11, 23),
                (14, 22),
                (15, 22),
                (14, 23),
                (15, 23),
            ]
        );
    }

    #[test]
    fn bomb_explosion_skips_out_of_bounds_and_non_blastable_tiles() {
        let (mut weapons, mut player) = empty_weapons();
        let mut events = Vec::new();
        // 炸弹在左上角：上/左 2 格越界；只保留中心、下、右 可炸。
        let coords = [(0u16, 0u16), (0, 2), (2, 0)];
        let layout = room_with_blasts(&coords);
        weapons.place_bomb(
            PlaceBombRequest {
                origin: Position { x: 0, y: 0 },
            },
            &mut player,
            &mut events,
        );
        weapons.update_projectiles(&layout);
        let mut guard = 0;
        while weapons.projectiles[0].state == ProjectileState::BombCountdown {
            weapons.update_projectiles(&layout);
            guard += 1;
            assert!(guard < 200);
        }
        for _ in 0..6 {
            weapons.update_projectiles(&layout);
        }
        assert_eq!(
            weapons.destroyed_tiles,
            vec![
                (0, 0),
                (1, 0),
                (0, 1),
                (1, 1),
                (0, 2),
                (1, 2),
                (0, 3),
                (1, 3),
                (2, 0),
                (3, 0),
                (2, 1),
                (3, 1),
            ]
        );
    }

    #[test]
    fn bomb_blast_limit_excludes_152_through_159_and_includes_151() {
        // 爆炸中心 (136,170) → tile 格 (17,21)。
        for tile in [152u16, 159] {
            let (mut weapons, mut player) = empty_weapons();
            let _ = &mut player;
            let mut bomb = Projectile::empty();
            bomb.state = ProjectileState::BombExplode;
            bomb.position = Position { x: 136, y: 170 };
            weapons.projectiles[0] = bomb;
            weapons.update_projectiles(&all_tiles_room(tile));
            assert!(
                weapons.destroyed_tiles.is_empty(),
                "tile {tile} 不应可炸（IsBlastTile < 152）"
            );
        }
        let (mut weapons, _player) = empty_weapons();
        let mut bomb = Projectile::empty();
        bomb.state = ProjectileState::BombExplode;
        bomb.position = Position { x: 136, y: 170 };
        weapons.projectiles[0] = bomb;
        weapons.update_projectiles(&all_tiles_room(151));
        assert_eq!(weapons.destroyed_tiles, vec![(16, 20), (17, 20), (16, 21), (17, 21)]);
    }

    #[test]
    fn destroyed_tiles_are_deduplicated_in_discovery_order() {
        let (mut weapons, _player) = empty_weapons();
        weapons.record_destroyed(3, 4);
        weapons.record_destroyed(1, 2);
        weapons.record_destroyed(3, 4);
        weapons.record_destroyed(0, 0);
        assert_eq!(weapons.destroyed_tiles, vec![(3, 4), (1, 2), (0, 0)]);
    }

    #[test]
    fn long_beam_wave_passes_all_trajectory_steps() {
        let (mut weapons, mut player) = empty_weapons();
        player.abilities = AbilitySet::empty()
            .with(AbilitySet::WAVE_BEAM)
            .with(AbilitySet::LONG_BEAM);
        let mut events = Vec::new();
        let layout = all_blast_room();
        // 用全可炸房验证长束波束穿瓦、记录炸瓦但不清槽（寿命不减）。
        weapons.fire(fire_request(&player, FireDirection::Forwards), &mut player, &mut events);
        for _ in 0..12 {
            weapons.update_projectiles(&layout);
        }
        assert_eq!(weapons.projectiles[0].state, ProjectileState::WaveBeam);
        assert!(!weapons.destroyed_tiles.is_empty());
    }
    #[test]
    fn wave_ice_and_missile_enemy_hits_enter_exploding_and_still_move_this_tick() {
        // 命中标记（mark_enemy_hit）在 update 开头转 Exploding；旧 UpdateWave/UpdateBullet
        // 随后仍执行本 tick 移动，撞敌不阻止移动/不阻止后续撞瓦检查（07:D4EB / 07:D52C）。
        let layout = all_tiles_room(255);

        // Wave：起点 (140,170)，step0 (dx=3,dy=-7) → 命中当 tick 仍移至 (143,163)。
        let (mut weapons, mut player) = empty_weapons();
        player.abilities = AbilitySet::empty().with(AbilitySet::WAVE_BEAM);
        let mut events = Vec::new();
        weapons.fire(fire_request(&player, FireDirection::Forwards), &mut player, &mut events);
        assert_eq!(weapons.projectiles[0].state, ProjectileState::WaveBeam);
        weapons.mark_enemy_hit(0);
        weapons.update_projectiles(&layout);
        assert_eq!(weapons.projectiles[0].state, ProjectileState::Exploding);
        assert_eq!(
            weapons.projectiles[0].position,
            Position { x: 143, y: 163 },
            "Wave 命中当 tick 仍按轨迹移动"
        );
        weapons.update_projectiles(&layout);
        assert_eq!(weapons.projectiles[0].state, ProjectileState::Exploding);
        weapons.update_projectiles(&layout);
        assert_eq!(weapons.projectiles[0].state, ProjectileState::Empty);

        // Ice：起点 (136,170)，命中当 tick 仍 +4 → (140,170)。
        let (mut weapons, mut player) = empty_weapons();
        player.abilities = AbilitySet::empty().with(AbilitySet::ICE_BEAM);
        let mut events = Vec::new();
        weapons.fire(fire_request(&player, FireDirection::Forwards), &mut player, &mut events);
        assert_eq!(weapons.projectiles[0].state, ProjectileState::IceBeam);
        assert_eq!(weapons.projectiles[0].position, Position { x: 136, y: 170 });
        weapons.mark_enemy_hit(0);
        weapons.update_projectiles(&layout);
        assert_eq!(weapons.projectiles[0].state, ProjectileState::Exploding);
        assert_eq!(weapons.projectiles[0].position, Position { x: 140, y: 170 });

        // Missile：起点 (136,170)，命中当 tick 仍 +4 → (140,170)。
        let (mut weapons, mut player) = empty_weapons();
        player.missile_mode = true;
        player.missiles = 1;
        let mut events = Vec::new();
        weapons.fire(fire_request(&player, FireDirection::Forwards), &mut player, &mut events);
        assert_eq!(weapons.projectiles[0].state, ProjectileState::Missile);
        weapons.mark_enemy_hit(0);
        weapons.update_projectiles(&layout);
        assert_eq!(weapons.projectiles[0].state, ProjectileState::Exploding);
        assert_eq!(weapons.projectiles[0].position, Position { x: 140, y: 170 });
        // 导弹爆炸动画为 `ObjAnim_MissileExplode`（9 帧表：0x67×3, 0x68×2, 0x69,
        // FrameNone, FrameEnd）→ 命中当 tick 进入后还显示 6 拍，到 FrameNone 的下一拍清槽。
        for _ in 0..6 {
            weapons.update_projectiles(&layout);
            assert_eq!(weapons.projectiles[0].state, ProjectileState::Exploding);
        }
        weapons.update_projectiles(&layout);
        assert_eq!(weapons.projectiles[0].state, ProjectileState::Empty);
    }

    #[test]
    fn tourian_wave_passes_solid_tiles_and_still_registers_door_hit() {
        let (mut weapons, mut player) = empty_weapons();
        player.abilities = AbilitySet::empty().with(AbilitySet::WAVE_BEAM);
        let mut events = Vec::new();
        let room = all_tiles_room(78);
        weapons.fire(fire_request(&player, FireDirection::Forwards), &mut player, &mut events);
        weapons.update_projectiles_for_area(&room, 3);
        assert_eq!(weapons.projectiles[0].state, ProjectileState::WaveBeam);
        assert!(!weapons.door_hits.is_empty());
        assert!(weapons.destroyed_tiles.is_empty());
        assert!(weapons.tourian_hits.is_empty());
    }

    #[test]
    fn tourian_missile_glass_records_hit_without_inventing_tile_destruction() {
        let layout = all_tiles_room(152);
        let mut weapons = WeaponSystem::new();
        let mut missile = Projectile::empty();
        missile.state = ProjectileState::Missile;
        missile.position = Position { x: 100, y: 96 };
        missile.on_screen = true;
        weapons.projectiles[0] = missile;
        weapons.update_projectiles_for_area(&layout, 3);
        let hits = weapons.tourian_hits;
        assert_eq!(hits.len(), 1);
        assert!(matches!(hits[0], TourianWeaponHit::Glass(Position { x: 100, y: 96 })));
        assert!(weapons.destroyed_tiles.is_empty());
    }

    #[test]
    fn door_hits_record_beam_and_missile_kinds() {
        let layout = RoomLayout {
            columns: 32,
            rows: 30,
            cells: (0..(32 * 30))
                .map(|_| game_domain::RoomCell {
                    tile: game_domain::TileRef { tile: 78, palette: 0 },
                    passable: false,
                })
                .collect(),
            palette: 0,
        };
        let mut weapons = WeaponSystem::new();
        let mut beam = Projectile::empty();
        beam.state = ProjectileState::NormalBeam;
        beam.position = Position { x: 100, y: 96 };
        beam.on_screen = true;
        weapons.projectiles[0] = beam;
        let mut missile = Projectile::empty();
        missile.state = ProjectileState::Missile;
        missile.position = Position { x: 116, y: 96 };
        missile.on_screen = true;
        weapons.projectiles[1] = missile;
        weapons.update_projectiles(&layout);
        assert_eq!(weapons.door_hits.len(), 2);
        assert_eq!(weapons.door_hits[0].kind, DoorHitKind::Beam);
        assert_eq!(weapons.door_hits[1].kind, DoorHitKind::Missile);
        weapons.update_projectiles(&layout);
        assert!(weapons.door_hits.is_empty());
    }

    #[test]
    fn modern_shot_directions_set_offsets_velocities_and_frames() {
        let cases = [
            (FireDirection::Forwards, Facing::Right, 8, -6, 1024, 0, 27),
            (FireDirection::Upwards, Facing::Right, 1, -16, 0, -1024, 27),
            (FireDirection::DiagonalUp, Facing::Right, 8, -16, 717, -717, 27),
            (FireDirection::DiagonalDown, Facing::Right, 8, 8, 717, 717, 27),
            (FireDirection::Downwards, Facing::Right, 1, 8, 0, 1024, 27),
            (FireDirection::DiagonalDown, Facing::Left, -8, 8, -717, 717, 27),
            (FireDirection::DiagonalUp, Facing::Left, -8, -16, -717, -717, 27),
        ];
        for (direction, facing, dx, dy, vx, vy, frame) in cases {
            let (mut weapons, mut player) = empty_weapons();
            player.abilities = AbilitySet::empty();
            player.facing = facing;
            let start = player.position;
            let mut events = Vec::new();
            weapons.fire(fire_request(&player, direction), &mut player, &mut events);
            let p = weapons.projectiles[0];
            assert_eq!(p.direction, direction);
            assert_eq!(
                p.position,
                Position {
                    x: start.x + dx,
                    y: start.y + dy
                }
            );
            assert_eq!(p.velocity_x.q8(), vx);
            assert_eq!(p.velocity_y.q8(), vy);
            assert_eq!(p.anim_reset_index(), frame);
        }
    }

    #[test]
    fn modern_wave_beam_diagonal_and_downward_muzzle_offsets() {
        for (direction, dx, dy) in [
            (FireDirection::DiagonalUp, 12, -20),
            (FireDirection::DiagonalDown, 12, 12),
            (FireDirection::Downwards, 1, 12),
        ] {
            let (mut weapons, mut player) = empty_weapons();
            player.abilities = AbilitySet::empty().with(AbilitySet::WAVE_BEAM);
            let start = player.position;
            let mut events = Vec::new();
            weapons.fire(fire_request(&player, direction), &mut player, &mut events);
            let p = weapons.projectiles[0];
            assert_eq!(p.state, ProjectileState::WaveBeam);
            assert_eq!(
                p.position,
                Position {
                    x: start.x + dx,
                    y: start.y + dy
                }
            );
            assert_eq!(p.anim_reset_index(), 125);
        }
    }

    #[test]
    fn modern_wave_beam_diagonal_and_downward_keep_direction_velocity() {
        let room = all_tiles_room(255);
        let cases = [
            (
                FireDirection::DiagonalUp,
                Facing::Right,
                [2, 5, 8, 11, 14],
                [-2, -5, -8, -11, -14],
            ),
            (
                FireDirection::DiagonalDown,
                Facing::Left,
                [-2, -5, -8, -11, -14],
                [2, 5, 8, 11, 14],
            ),
            (
                FireDirection::Downwards,
                Facing::Right,
                [0, 0, 0, 0, 0],
                [4, 8, 12, 16, 20],
            ),
        ];
        for (direction, facing, expected_x, expected_y) in cases {
            let (mut weapons, mut player) = empty_weapons();
            player.abilities = AbilitySet::empty().with(AbilitySet::WAVE_BEAM);
            player.facing = facing;
            let mut events = Vec::new();
            weapons.fire(fire_request(&player, direction), &mut player, &mut events);
            let start = weapons.projectiles[0].position;
            for tick in 0..5 {
                weapons.update_projectiles_for_area(&room, 0);
                let p = weapons.projectiles[0];
                assert_eq!(p.state, ProjectileState::WaveBeam);
                assert_eq!(p.direction, direction);
                assert_eq!(p.position.x - start.x, expected_x[tick]);
                assert_eq!(p.position.y - start.y, expected_y[tick]);
            }
        }
    }

    #[test]
    fn modern_missile_frames_follow_facing_for_self_made_sprites() {
        for (direction, facing, frame) in [
            (FireDirection::Forwards, Facing::Right, 141),
            (FireDirection::Forwards, Facing::Left, 139),
            (FireDirection::Upwards, Facing::Right, 143),
            (FireDirection::DiagonalUp, Facing::Right, 141),
            (FireDirection::DiagonalUp, Facing::Left, 139),
            (FireDirection::DiagonalDown, Facing::Left, 139),
            (FireDirection::Downwards, Facing::Right, 141),
            (FireDirection::Downwards, Facing::Left, 141),
        ] {
            let (mut weapons, mut player) = empty_weapons();
            player.abilities = AbilitySet::empty();
            player.missiles = 10;
            player.missile_mode = true;
            player.facing = facing;
            let mut events = Vec::new();
            weapons.fire(fire_request(&player, direction), &mut player, &mut events);
            let p = weapons.projectiles[0];
            assert_eq!(p.state, ProjectileState::Missile);
            assert_eq!(p.anim_reset_index(), frame);
        }
    }

    #[test]
    fn diagonal_projectile_accumulates_q8_steps_toward_zero() {
        let room = all_tiles_room(255);
        let cases = [
            (
                FireDirection::DiagonalDown,
                Facing::Right,
                [2, 5, 8, 11, 14],
                [2, 5, 8, 11, 14],
            ),
            (
                FireDirection::DiagonalUp,
                Facing::Left,
                [-2, -5, -8, -11, -14],
                [-2, -5, -8, -11, -14],
            ),
            (
                FireDirection::DiagonalUp,
                Facing::Right,
                [2, 5, 8, 11, 14],
                [-2, -5, -8, -11, -14],
            ),
            (
                FireDirection::DiagonalDown,
                Facing::Left,
                [-2, -5, -8, -11, -14],
                [2, 5, 8, 11, 14],
            ),
        ];
        for (direction, facing, expected_x, expected_y) in cases {
            let (mut weapons, mut player) = empty_weapons();
            player.abilities = AbilitySet::empty();
            player.facing = facing;
            let mut events = Vec::new();
            weapons.fire(fire_request(&player, direction), &mut player, &mut events);
            let start = weapons.projectiles[0].position;
            for tick in 0..5 {
                weapons.update_projectiles_for_area(&room, 0);
                let p = weapons.projectiles[0];
                assert_eq!(p.state, ProjectileState::NormalBeam);
                assert_eq!(p.position.x - start.x, expected_x[tick]);
                assert_eq!(p.position.y - start.y, expected_y[tick]);
            }
        }
    }

    #[test]
    fn default_projectile_speeds_keep_integer_steps_with_zero_remainder() {
        let room = all_tiles_room(255);
        let (mut weapons, mut player) = empty_weapons();
        player.abilities = AbilitySet::empty();
        let mut events = Vec::new();
        weapons.fire(fire_request(&player, FireDirection::Forwards), &mut player, &mut events);
        let start = weapons.projectiles[0].position;
        for tick in 0..5 {
            weapons.update_projectiles_for_area(&room, 0);
            let p = weapons.projectiles[0];
            assert_eq!(p.position.x - start.x, (tick + 1) * 4);
            assert_eq!(p.position.y, start.y);
            assert_eq!(p.subpixel_x, 0);
        }
        let (mut weapons, mut player) = empty_weapons();
        player.abilities = AbilitySet::empty();
        weapons.fire(fire_request(&player, FireDirection::Upwards), &mut player, &mut events);
        let start = weapons.projectiles[0].position;
        for tick in 0..5 {
            weapons.update_projectiles_for_area(&room, 0);
            let p = weapons.projectiles[0];
            assert_eq!(p.position.y - start.y, -(tick as i32 + 1) * 4);
            assert_eq!(p.subpixel_y, 0);
        }
    }
}
