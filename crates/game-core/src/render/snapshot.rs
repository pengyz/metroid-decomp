//! 一帧的不可变语义快照（#382 迁移第①步，零行为变化）。
//!
//! 规格：`docs/design/nes-boundary-isolation.md` §2.2。本类型只含逻辑语义，
//! 不含 NES 地址/寄存器/页名；字段来源逐条注明（Manager 读点或 `RenderState`），
//! 不做凭空推断。本步只“建端口”，`FrameEngine`/shell 仍走旧渲染路径，
//! `Snapshot` 不参与任何判定。
//!
//! 取数口径（与 #382 卡面一致）：
//! - `frame_no`：`Manager::frame_count()`（`$2D` 的 typed 读点）。
//! - `vblank_seq`：本步**未独立建模**，暂与 `frame_no` 同值（缺独立 VBlank 计数源；
//!   见卡面“无凭空语义”——`present-nes` 落地后由该层提供真实事件计数）。
//! - `lag_skipped`：本步恒 `false`（没有可从 `Manager` 读出的“本帧被跳过”语义位；
//!   lag 判定在 `frame/tick.rs::lag_decision_measured`，不在本步接线）。
//! - 玩家/敌人槽：`Manager::samus()` 与 `Manager::enemy(slot)` 的 typed 视图（x/y/状态/动画）。
//! - 房间/相机：`Manager::in_area_raw()` 与 `Manager::scroll_x()`；`scroll_y` 当前
//!   无 typed 访问器，本步不填（避免在渲染层新增裸地址读点）。
//! - 绘制项：本步留空向量，来源应为 `RenderState` 的合成结果（下一步搬渲染时接入）。

use crate::frame::memory::Manager;
use crate::state::RenderState;

/// 一帧的时间语义（抽象帧，不是物理扫描线）。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FrameClock {
    /// 逻辑帧号：`Manager::frame_count()`（`$2D`）。
    pub frame_no: u64,
    /// VBlank 序号：本步暂同 `frame_no`（见模块注释的缺口说明）。
    pub vblank_seq: u64,
    /// 本帧是否被跳过：本步恒 `false`（无语义位可读，不猜）。
    pub lag_skipped: bool,
}

/// 逻辑输入（语义按钮，不是输入位流）。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct InputState {
    pub right: bool,
    pub left: bool,
    pub down: bool,
    pub up: bool,
    pub start: bool,
    pub select: bool,
    pub b: bool,
    pub a: bool,
}

impl InputState {
    /// 从 `Manager` 的当前输入变化面（`$14`）取语义按钮。
    pub fn from_manager(mem: &Manager) -> Self {
        let bits = mem.joy1_change();
        Self {
            right: bits & 0x01 != 0,
            left: bits & 0x02 != 0,
            down: bits & 0x04 != 0,
            up: bits & 0x08 != 0,
            start: bits & 0x10 != 0,
            select: bits & 0x20 != 0,
            b: bits & 0x40 != 0,
            a: bits & 0x80 != 0,
        }
    }
}

/// 玩家（Samus）的语义视图。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PlayerView {
    /// 世界坐标：`Manager::samus().x()/y()`（typed 视图）。
    pub x: u8,
    pub y: u8,
    /// 速度分量：`Manager::samus().speed_x()/speed_y()`。
    pub speed_x: i8,
    pub speed_y: i8,
    /// 状态字节与动画号：`Manager::samus().status_raw()/anim_index()`。
    pub status_raw: u8,
    pub anim_index: u8,
    /// 生命：`Manager::samus().health()`。
    pub health: u16,
    /// 朝向：本步未建模（无独立 typed 读点；不猜）。
    pub facing_left: Option<bool>,
}

/// 一个敌人槽的语义视图（不是 `$0400-$045F` 的字节视图）。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct EnemyView {
    /// 槽号 0..6（`Manager::enemy(slot)` 的 slot 参数）。
    pub slot: u8,
    /// 是否在使用：`Enemy::status()`（不是原始状态字节比较）。
    pub active: bool,
    /// 世界坐标与半径：`Enemy::x()/y()/radius_x()/radius_y()`。
    pub x: u8,
    pub y: u8,
    pub radius_x: u8,
    pub radius_y: u8,
    /// 状态与动画：`Enemy::status_raw()/anim_index()`。
    pub status_raw: u8,
    pub anim_index: u8,
    // data05 的 bit6 等语义位本步不展开（无 typed 访问器；不猜）。
}

/// 房间与相机。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RoomView {
    /// 区域：`Manager::in_area_raw()`。
    pub area: u8,
    /// 横向相机：`Manager::scroll_x()`。
    pub scroll_x: u8,
    /// 纵向相机：本步不填（无 typed 访问器；见模块注释）。
    pub scroll_y: Option<u8>,
    /// 当前房间号：本步不填（无 typed 访问器；不猜）。
    pub room_id: Option<u8>,
}

/// 绘制项（语义 sprite，不是 OAM 条目）。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SpriteDrawItem {
    pub x: u8,
    pub y: u8,
    pub tile: u8,
    pub palette: u8,
    pub behind_bg: bool,
}

/// 渲染输入（#386）：逻辑侧采集后整体交给 Presenter。
///
/// 取数口径：`state`=`Manager.render`（渲染面）、调色板来自 `RenderState.palette`
/// 的 0..16/16..32、`sprite_bytes`=`Manager::oam_shadow()` 整页。快照内**只放值**，
/// Presenter 不再回读 `Manager`。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RenderInputs {
    pub state: RenderState,
    pub bg_palette: [u8; 16],
    pub sprite_palette: [u8; 16],
    pub sprite_bytes: Vec<u8>,
}

impl RenderInputs {
    pub fn from_manager(mem: &Manager, sprite_bytes: Vec<u8>) -> Self {
        let pal = &mem.render.palette;
        let mut bg = [0u8; 16];
        let mut spr = [0u8; 16];
        bg.copy_from_slice(&pal[0..16]);
        spr.copy_from_slice(&pal[16..32]);
        Self {
            state: mem.render.clone(),
            bg_palette: bg,
            sprite_palette: spr,
            sprite_bytes,
        }
    }
}

/// 一帧的不可变语义快照。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Snapshot {
    pub render: RenderInputs,
    pub frame: FrameClock,
    pub input: InputState,
    pub player: PlayerView,
    pub room: RoomView,
    pub enemies: [EnemyView; 6],
    pub projectiles: Vec<SpriteDrawItem>,
    pub effects: Vec<SpriteDrawItem>,
}

impl Snapshot {
    /// 从 `Manager` 采集一帧语义快照；只读（`samus()/enemy()` 是 &mut 视图，故取 &mut，
    /// 但本函数不写任何状态）。
    pub fn capture(mem: &mut Manager, sprite_bytes: Vec<u8>) -> Self {
        let frame_no = mem.frame_count() as u64;
        let player = {
            let samus = mem.samus();
            PlayerView {
                x: samus.x(),
                y: samus.y(),
                speed_x: samus.speed_x(),
                speed_y: samus.speed_y(),
                status_raw: samus.status_raw(),
                anim_index: samus.anim_index(),
                health: samus.health(),
                facing_left: None,
            }
        };
        let mut enemies = [EnemyView::default(); 6];
        for (slot, out) in enemies.iter_mut().enumerate() {
            let enemy = mem.enemy(slot as u8);
            *out = EnemyView {
                slot: slot as u8,
                active: enemy.status() != crate::enemy::state::EnemyStatus::NoEnemy,
                x: enemy.x(),
                y: enemy.y(),
                radius_x: enemy.radius_x(),
                radius_y: enemy.radius_y(),
                status_raw: enemy.status_raw(),
                anim_index: enemy.anim_index(),
            };
        }
        Self {
            frame: FrameClock {
                frame_no,
                vblank_seq: frame_no,
                lag_skipped: false,
            },
            input: InputState::from_manager(mem),
            player,
            room: RoomView {
                area: mem.in_area_raw(),
                scroll_x: mem.scroll_x(),
                scroll_y: None,
                room_id: None,
            },
            enemies,
            projectiles: Vec::new(),
            effects: Vec::new(),
            render: RenderInputs::from_manager(mem, sprite_bytes),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn capture_reads_typed_views_without_mutation() {
        let mut mem = Manager::default();
        mem.samus().set_x(0x40);
        mem.samus().set_y(0x30);
        let before = (mem.samus().x(), mem.samus().y(), mem.frame_count());
        let snap = Snapshot::capture(&mut mem, vec![0u8; 256]);
        assert_eq!(snap.player.x, 0x40);
        assert_eq!(snap.player.y, 0x30);
        assert_eq!(snap.frame.frame_no, before.2 as u64);
        assert_eq!(snap.frame.vblank_seq, before.2 as u64);
        assert!(!snap.frame.lag_skipped);
        assert_eq!((mem.samus().x(), mem.samus().y(), mem.frame_count()), before);
    }
}
