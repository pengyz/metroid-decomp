//! 应用装配层产出的中立视图类型（不含后端细节）。

use std::sync::Arc;

use game_core::content::ContentPack;
use game_core::{Facing, ModernAim, ModernPose, ShotDirection, TileRef};

use crate::scene::{Scene, Sprite, WideView};

/// 一页房间网格的中立投影输入（由应用装配层从仿真态采样）。
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct PageGrid {
    pub columns: u16,
    pub rows: u16,
    pub cells: Vec<TileRef>,
    /// 该页所属房间的项目 tileset id；`None` 表示使用默认 NES 图案表。
    pub tileset: Option<u16>,
}

impl PageGrid {
    pub fn cell(&self, column: u16, row: u16) -> Option<TileRef> {
        if column >= self.columns || row >= self.rows {
            return None;
        }
        self.cells
            .get(usize::from(row) * usize::from(self.columns) + usize::from(column))
            .copied()
    }
}

/// 玩家精灵投影输入。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct PlayerView {
    pub position_x: i32,
    pub position_y: i32,
    /// 旧 `Samus.hi`（§0 对象跨页位）：`ObjDrawFrame 07:DE4A` → `IsObjectVisible 07:DFDF`
    /// 据此与 `PPUCTRL_ZP` 显示页比较决定是否绘制（与页不同时按跨页可见性裁剪）。
    pub name_table_page: u8,
    pub animation_reset_index: u8,
    /// 当前动画帧号（旧 `animFrame $0303`；渲染按帧表直接取帧）。
    pub animation_frame: u8,
    /// 朝向（旧 `SamusDir`：0=右、1=左）；渲染据此给 `ObjectCntrl` 置镜像位
    /// bit4（旧 `SetMirrorCntrlBit`），正面帧由投影强制不镜像。
    pub facing: Facing,
    /// 旧 `ObjectCounter`：Samus 爆炸动画 place7 的可见帧计数（1..24）。
    /// 渲染用它取 `ExplodePlacementTbl` 位移与 `ExplodeRotationTbl` 旋转位。
    pub explode_draw_counter: u8,
    /// 旧 `SamusDead2`（`Exploding`）期间每 tick 只 `dec animDelay`、不调用
    /// `ObjDrawFrame`，因此不写入 Samus 的 OAM 精灵。
    pub hidden: bool,
    /// 现代动作瞬态姿态（Phase 1；默认 `Standing`，规则关闭时保持默认）。
    pub modern_pose: ModernPose,
    /// 现代动作瞬态瞄准方向（Phase 1；默认 `Forward`，规则关闭时保持默认）。
    pub modern_aim: ModernAim,
}

/// 敌人/敌弹精灵投影输入。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct EnemyView {
    pub status: u8,
    pub x: u8,
    pub y: u8,
    pub name_table_page: u8,
    pub anim_frame: u8,
    pub radius_x: u8,
    pub special_attributes: u8,
}

/// 敌人爆炸子槽精灵投影输入（旧 `EnExplosions` 4×8 字节槽）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct EnemyExplosionView {
    pub x: u8,
    pub y: u8,
    /// 名表页（旧 `EnExplosions.0.hi`；可见性判定用）。
    pub name_table_page: u8,
    /// 当前动画帧号（旧 `animFrame`；`0xF7`=FrameNone 不绘制，`0xFF`=未推进）。
    pub anim_frame: u8,
}

/// Skree 爆体弹精灵投影输入（旧 `SkreeProjectiles` 4×4 字节槽）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct SkreeProjectileView {
    pub x: u8,
    pub y: u8,
    /// 名表页（旧 `SkreeProjectiles.0.hi`；可见性判定用）。
    pub name_table_page: u8,
}

/// 玩家投射物精灵投影输入（旧 `Objects.0` 槽；`sim.projectiles()`）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ProjectileView {
    pub position_x: i32,
    pub position_y: i32,
    /// 名表页（旧 `Objects.0.hi`；可见性判定用）。
    pub name_table_page: u8,
    /// 当前精灵帧号（旧 `animFrame`；渲染按 `ObjFramePtrTable` 取帧）。
    pub anim_frame: u8,
    /// 发射方向（现代 5 方向；供后续现代弹道帧选择，当前仅透传）。
    pub direction: ShotDirection,
}

/// 地图上的 PowerUp 道具球投影输入（旧 `PowerUps`/`UpdateAllPowerUps`）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ItemView {
    /// `pu_*` 类型码（旧 `PowerUps.0.type & 0x0F`）。
    pub kind: u8,
    pub x: u8,
    pub y: u8,
    /// 名表页（旧 `PowerUps.0.hi`；可见性判定用）。
    pub name_table_page: u8,
}

/// 门精灵投影输入。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DoorView {
    pub page: u8,
    pub side: game_core::DoorSide,
    pub kind: game_core::DoorKind,
    pub slot: u8,
    pub phase: u8,
    pub anim_frame: u8,
    /// 本帧是否调用了 DrawDoor（status=0 当拍仍画一帧）。
    pub drawn: bool,
}

/// 电梯精灵投影输入。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ElevatorView {
    pub page: u8,
    pub position_x: u8,
    pub position_y: u8,
    pub anim_frame: u8,
}

/// 雕像精灵投影输入（旧 `UpdateAllStatues 07:D9D4` → `UpdateStatue 07:DA1A` →
/// `ObjDrawFrame 07:DE4A`）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct StatueView {
    pub x: u8,
    pub y: u8,
    /// 名表页（旧 `Statue.hi`，`LoadStatues 07:EC2F` 经 `GetNameTableAtScrollDir`）。
    pub name_table_page: u8,
    /// 旧 `KraidStatueStatus`/`RidleyStatueStatus`：0 或 bit7 置位时总显示，
    /// 其余（闪烁态）只在奇数 `FrameCount` 帧显示。
    pub status: u8,
    /// 旧 `StatueAnimFrameTable 07:DA3B` 帧号（101=Kraid / 102=Ridley）。
    pub frame_id: u8,
}

/// 画面类别（由应用层按仿真模式/相位判定）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ScreenKind {
    /// 标题屏（boot、标题背景+星、淡入、过渡黑屏）。
    #[default]
    Title,
    /// START/CONTINUE 选择菜单。
    Menu,
    /// 开场（SamusIntro）：起始房间背景 + 可选正面 Samus。
    Intro,
    /// 进入游戏的黑屏窗（玩家尚未就绪）。
    Entering,
    /// 正常 gameplay 场景。
    Game,
}

/// 标题屏视图（`visible=false` 时渲染黑屏）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct TitleView {
    pub visible: bool,
    /// 淡入档位 0..=7（对应可见调色板档）。
    pub fade_step: u8,
    /// 星调色板条目（0..=7）；`None` = 基础色。
    pub star_override: Option<u8>,
}

/// START/CONTINUE 菜单选择项。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum MenuSelection {
    #[default]
    Start,
    Continue,
}

/// START/CONTINUE 菜单视图。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct MenuView {
    pub selection: MenuSelection,
    /// 是否绘制选择游标。
    pub show_cursor: bool,
}

/// 开场（SamusIntro）视图：起始房间背景 + 可选正面 Samus。
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct IntroView {
    pub area: u8,
    pub layout: PageGrid,
    pub samus: Option<PlayerView>,
    /// 0 = 基础色；1..=4 = 开场淡入档（Palette13..16）。
    pub samus_palette_stage: u8,
}

/// 进入窗视图：玩家尚未就绪期间；`room_visible=false` 为纯黑（`entering_remaining>1`），
/// `true` 为房间背景（末拍 `entering_remaining<=1`）。
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct EnteringView {
    pub layout: PageGrid,
    pub room_visible: bool,
}

/// 一帧画面视图（按画面类别分派）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ScreenView {
    Game(SceneView),
    Title(TitleView),
    Menu(MenuView),
    Intro(IntroView),
    Entering(EnteringView),
}

/// 一帧的语义场景输入：房间页、视口、玩家/门/电梯/HUD 语义数据。
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SceneView {
    pub area: u8,
    pub palette_request: u8,
    pub scroll_x: u8,
    pub scroll_y: u8,
    pub display_page: u8,
    /// 敌人/玩家投射物绘制所用的滚动（旧 `UpdateWorld` 里它们在 `UpdateSamus` 的
    /// 移动/滚屏之前绘制，取滚动更新前的值；与 `scroll_x/scroll_y/display_page`
    /// 之差即滚动变化拍精灵相对背景的 1px 偏移）。
    pub draw_scroll_x: u8,
    pub draw_scroll_y: u8,
    pub draw_display_page: u8,
    pub horizontal: bool,
    pub smooth: bool,
    pub active_page: u8,
    pub layout: PageGrid,
    pub other_layout: Option<PageGrid>,
    pub player: Option<PlayerView>,
    pub projectiles: Vec<ProjectileView>,
    /// 普通敌人（旧 `UpdateAllEnemies 07:F345`，OAM 绘制序槽 5→0）。
    pub enemies: Vec<EnemyView>,
    /// 敌方弹（旧 `UpdateAllEnProjectiles 07:F93B`，OAM 绘制序槽 5→0；在
    /// `UpdateSamus`/`UpdateElevator` 之后、`UpdateAllDoors` 之前写入 OAM）。
    pub enemy_projectiles: Vec<EnemyView>,
    /// 敌人爆炸子槽（旧 `UpdateAllEnemyExplosions 07:FA9D`，OAM 绘制序槽 0→3；
    /// 在 `UpdateElevator` 之后、`UpdateAllEnProjectiles` 之前写入 OAM）。
    pub enemy_explosions: Vec<EnemyExplosionView>,
    /// Skree 爆体弹（旧 `UpdateAllSkreeProjectiles 07:FBDD`，OAM 绘制序槽 3→0；
    /// 在 `UpdateAllEnProjectiles` 之后、`UpdateAllDoors` 之前写入 OAM）。
    pub skree_projectiles: Vec<SkreeProjectileView>,
    /// 地图上的 PowerUp 道具球（旧 `UpdateAllPowerUps`，OAM 序在 HUD 之后）；
    /// 由 `Sim` 保留最近一次 `UpdateWorld` 真正写入 OAM 的绘制快照（冻结期不变）。
    pub items: Vec<ItemView>,
    pub doors: Vec<DoorView>,
    pub elevator: Option<ElevatorView>,
    /// 雕像（旧 `UpdateAllStatues 07:D9D4`；OAM 序在电梯之后、敌人爆炸之前）。
    pub statues: Vec<StatueView>,
    pub frame_count: u32,
    /// 最近一次 `UpdateWorld` 绘制 OAM 时记录的 NES `FrameCount`（$2D）快照
    /// （`inc FrameCount` 发生在迭代末尾，绘制用的是递增前的值；WaitTimer/暂停/
    /// 载房冻结期不重写 OAM，此快照保持不变）。凡按 NES FrameCount 位做闪烁/
    /// 调色板相位的绘制（道具球调色板、status 5 拾取闪、电梯 bit0）都必须用它。
    pub draw_frame_count: u8,
    pub hud_sprites: Vec<Sprite>,
    /// 当前安装的内容包（数据驱动帧表等；`None` = 未加载内容包/旧路径兜底）。
    pub content: Option<Arc<ContentPack>>,
}

/// 后端场景投影接口：应用装配层只产出中立视图，具体后端负责调色板/精灵/素材解码。
pub trait SceneProjection {
    /// 返回场景与视口细偏移（0..7）。
    fn project(&mut self, view: &ScreenView) -> (Scene, i32, i32);

    /// 宽视口连续世界取景投影；默认忽略宽视口信息，退回 [`Self::project`]。
    fn project_wide(&mut self, view: &ScreenView, wide: &WideView) -> (Scene, i32, i32) {
        let _ = wide;
        self.project(view)
    }

    /// 最近一次投影所用调色板字节（`$3F00-$3F1F` 共 32 字节）；后端可提供，默认 `None`。
    fn palette_bytes(&self) -> Option<[u8; 32]> {
        None
    }
}
