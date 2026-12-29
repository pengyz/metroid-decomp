//! 中立呈现层：语义场景描述与渲染接口（不依赖任何具体后端）。

#![forbid(unsafe_code)]

pub use game_domain::sound::ToneWrite;
pub use game_domain::{DoorKind, DoorSide, Facing, TileRef};

/// 逻辑帧缓冲高度（NES NTSC 256×240 的帧缓冲高度；可见窗口在其内垂直居中裁剪）。
pub const FRAMEBUFFER_HEIGHT: u16 = 240;

/// 可见视口几何（逻辑像素，宽×高）。**可见窗口**宽 `width`、高 `height`；
/// 帧缓冲宽 `width`、高固定 [`FRAMEBUFFER_HEIGHT`]（240）。默认 NES 256×224 时
/// 可见窗口裁去上下各 8 行（`y_first=8`）；宽屏 384×224 对应帧缓冲 384×240。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ViewportGeometry {
    pub width: u16,
    pub height: u16,
}

/// NES 可见窗口（256×224，帧缓冲 256×240，`y_first=8`）。
pub const NES_VIEWPORT: ViewportGeometry = ViewportGeometry {
    width: 256,
    height: 224,
};
/// 宽屏可见窗口（384×224，帧缓冲 384×240，`y_first=8`）。
pub const WIDESCREEN_VIEWPORT: ViewportGeometry = ViewportGeometry {
    width: 384,
    height: 224,
};

impl Default for ViewportGeometry {
    fn default() -> Self {
        NES_VIEWPORT
    }
}

impl ViewportGeometry {
    /// 构造视口几何（不做校验；校验用 [`Self::is_valid`] / [`Self::parse`]）。
    pub const fn new(width: u16, height: u16) -> Self {
        Self { width, height }
    }

    /// 可见窗口在帧缓冲中的首行（居中裁剪）。宽度为 0、高度超过帧缓冲或余量非偶数
    /// （不能居中）时返回 `None`。
    pub fn y_first(self) -> Option<u16> {
        if self.width == 0 {
            return None;
        }
        let slack = FRAMEBUFFER_HEIGHT.checked_sub(self.height)?;
        if slack % 2 != 0 {
            return None;
        }
        Some(slack / 2)
    }

    /// 是否为可渲染的合法视口几何。
    pub fn is_valid(self) -> bool {
        self.y_first().is_some()
    }

    /// 解析 `"<width>x<height>"`（小写 x，十进制像素）；非法/不能居中裁剪返回 `None`。
    pub fn parse(s: &str) -> Option<Self> {
        let (w, h) = s.split_once('x')?;
        let width = w.parse::<u16>().ok()?;
        let height = h.parse::<u16>().ok()?;
        let geometry = Self { width, height };
        geometry.is_valid().then_some(geometry)
    }
}

/// 从帧缓冲 RGB（宽=`geometry.width`、高=`FRAMEBUFFER_HEIGHT`）裁剪出可见窗口
/// （宽 `geometry.width`、高 `geometry.height`，自 `y_first` 起）。长度不符返回 `None`。
pub fn crop_visible_rgb(fb: &[u8], geometry: ViewportGeometry) -> Option<Vec<u8>> {
    let y_first = usize::from(geometry.y_first()?);
    let width = usize::from(geometry.width);
    let height = usize::from(geometry.height);
    let fb_height = usize::from(FRAMEBUFFER_HEIGHT);
    if width == 0 || fb.len() != width * fb_height * 3 {
        return None;
    }
    let mut out = Vec::with_capacity(width * height * 3);
    for row in y_first..y_first + height {
        let start = row * width * 3;
        out.extend_from_slice(&fb[start..start + width * 3]);
    }
    Some(out)
}

/// 一页房间网格的中立投影输入（由应用装配层从仿真态采样）。
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct PageGrid {
    pub columns: u16,
    pub rows: u16,
    pub cells: Vec<TileRef>,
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
    pub side: game_domain::DoorSide,
    pub kind: game_domain::DoorKind,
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
}

/// 后端场景投影接口：应用装配层只产出中立视图，具体后端负责调色板/精灵/素材解码。
pub trait SceneProjection {
    /// 返回场景与视口细偏移（0..7）。
    fn project(&mut self, view: &ScreenView) -> (Scene, i32, i32);

    /// 最近一次投影所用调色板字节（`$3F00-$3F1F` 共 32 字节）；后端可提供，默认 `None`。
    fn palette_bytes(&self) -> Option<[u8; 32]> {
        None
    }
}

/// 8 位 RGB 颜色。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Rgb {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

/// 背景瓦片网格（列优先展开的行优先存储）。
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct TileGrid {
    pub columns: u16,
    pub rows: u16,
    pub cells: Vec<TileRef>,
}

/// 场景精灵（中立坐标，由具体后端的渲染器解释）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Sprite {
    pub x: i32,
    pub y: i32,
    pub tile: u16,
    pub palette: u8,
    pub flip_horizontal: bool,
    pub flip_vertical: bool,
    pub priority: bool,
}

/// 一帧的中立场景：背景网格、精灵、两组调色板与底色。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Scene {
    pub background: TileGrid,
    pub sprites: Vec<Sprite>,
    pub palette_background: [[Rgb; 4]; 4],
    pub palette_sprite: [[Rgb; 4]; 4],
    pub backdrop: Rgb,
}

/// 渲染结果（RGB 字节流，宽度×高度×3）。
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Frame {
    pub width: u32,
    pub height: u32,
    pub rgb: Vec<u8>,
}

/// 呈现后端接口：消费场景、产出帧；实现方由组合根组装。
pub trait Renderer {
    fn render(&self, scene: &Scene) -> Frame;

    /// 按视口原点偏移渲染；默认忽略偏移（不感知滚动的后端可复用 `render`）。
    fn render_scrolled(&self, scene: &Scene, offset_x: i32, offset_y: i32) -> Frame {
        let _ = (offset_x, offset_y);
        self.render(scene)
    }

    /// 按可见视口几何渲染：帧缓冲宽 `geometry.width`、高 [`FRAMEBUFFER_HEIGHT`]；
    /// 默认忽略几何，退化为 `render_scrolled`（未适配的可变宽度后端）。
    fn render_scrolled_viewport(
        &self,
        scene: &Scene,
        offset_x: i32,
        offset_y: i32,
        geometry: ViewportGeometry,
    ) -> Frame {
        let _ = geometry;
        self.render_scrolled(scene, offset_x, offset_y)
    }

    /// 按画面类别/区域选择素材集（幂等；默认 no-op）。
    fn select(&mut self, _kind: ScreenKind, _area: u8) {}

    /// 渲染调色板索引面（与 `render_scrolled` 同尺寸，每像素 NES 调色板索引 0..=63，
    /// 行数与 `render` 一致）。`palette_bytes` 为当帧 `$3F00-$3F1F` 的 32 字节状态；
    /// 后端不支持索引面时返回 `None`。用于与 FCEUX 索引面逐像素对拍（非生产路径）。
    fn render_index(
        &self,
        _scene: &Scene,
        _offset_x: i32,
        _offset_y: i32,
        _palette_bytes: &[u8; 32],
    ) -> Option<Vec<u8>> {
        None
    }
}

/// 音频后端接口：语义写入（`ToneWrite`）→ 帧界合成 PCM；实现方由组合根组装。
pub trait AudioRenderer {
    /// 启动时序（后端可在此完成上电初始化）。
    fn start(&mut self) {}
    /// 消费一条语义音频写入。
    fn write_tone(&mut self, write: ToneWrite);
    /// 推进一个 NTSC 帧并追加 PCM 采样（44.1 kHz 单声道 i16）。
    fn render_frame(&mut self, out: &mut Vec<i16>);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scene() -> Scene {
        Scene {
            background: TileGrid {
                columns: 2,
                rows: 1,
                cells: vec![TileRef { tile: 1, palette: 0 }, TileRef { tile: 2, palette: 1 }],
            },
            sprites: vec![Sprite {
                x: 12,
                y: 20,
                tile: 7,
                palette: 2,
                ..Sprite::default()
            }],
            palette_background: [[Rgb { r: 1, g: 2, b: 3 }; 4]; 4],
            palette_sprite: [[Rgb { r: 4, g: 5, b: 6 }; 4]; 4],
            backdrop: Rgb { r: 0, g: 0, b: 0 },
        }
    }

    struct StubRenderer;

    impl Renderer for StubRenderer {
        fn render(&self, scene: &Scene) -> Frame {
            let pixel = scene.backdrop;
            Frame {
                width: 2,
                height: 1,
                rgb: vec![pixel.r, pixel.g, pixel.b, pixel.r, pixel.g, pixel.b],
            }
        }
    }

    #[test]
    fn scene_carries_grid_sprites_and_palettes() {
        let s = scene();
        assert_eq!(s.background.columns, 2);
        assert_eq!(s.background.cells.len(), 2);
        assert_eq!(s.sprites.len(), 1);
        assert_eq!(s.sprites[0].tile, 7);
        assert_eq!(s.palette_background[0][0], Rgb { r: 1, g: 2, b: 3 });
        assert_eq!(s.palette_sprite[0][0], Rgb { r: 4, g: 5, b: 6 });
    }

    #[test]
    fn renderer_trait_is_implementable_without_backend_types() {
        let frame = StubRenderer.render(&scene());
        assert_eq!(frame.width, 2);
        assert_eq!(frame.height, 1);
        assert_eq!(frame.rgb.len(), 6);
        assert_eq!(frame.rgb[0..3], [0, 0, 0]);
    }

    #[test]
    fn render_scrolled_defaults_to_render() {
        let s = scene();
        let a = StubRenderer.render_scrolled(&s, 12, -7);
        let b = StubRenderer.render(&s);
        assert_eq!(a, b);
    }

    struct StubAudio {
        writes: Vec<ToneWrite>,
        started: bool,
    }

    impl AudioRenderer for StubAudio {
        fn start(&mut self) {
            self.started = true;
        }
        fn write_tone(&mut self, write: ToneWrite) {
            self.writes.push(write);
        }
        fn render_frame(&mut self, out: &mut Vec<i16>) {
            out.push(1);
        }
    }

    #[test]
    fn audio_renderer_trait_is_implementable_without_backend_types() {
        let mut audio = StubAudio {
            writes: Vec::new(),
            started: false,
        };
        audio.start();
        audio.write_tone(ToneWrite::FrameCounter(192));
        let mut pcm = Vec::new();
        audio.render_frame(&mut pcm);
        assert!(audio.started);
        assert_eq!(audio.writes, vec![ToneWrite::FrameCounter(192)]);
        assert_eq!(pcm, vec![1]);
    }
}

#[cfg(test)]
mod viewport_tests {
    use super::*;

    #[test]
    fn nes_and_widescreen_geometry_are_valid_and_centered() {
        assert_eq!(NES_VIEWPORT.y_first(), Some(8));
        assert_eq!(NES_VIEWPORT.is_valid(), true);
        assert_eq!(WIDESCREEN_VIEWPORT.y_first(), Some(8));
        assert_eq!(ViewportGeometry::default(), NES_VIEWPORT);
        assert_eq!(ViewportGeometry::new(384, 240).y_first(), Some(0));
        assert_eq!(ViewportGeometry::new(0, 224).y_first(), None);
        assert_eq!(ViewportGeometry::new(384, 239).y_first(), None);
        assert_eq!(ViewportGeometry::new(384, 241).is_valid(), false);
    }

    #[test]
    fn parse_accepts_only_valid_lowercase_x_geometry() {
        assert_eq!(ViewportGeometry::parse("256x224"), Some(NES_VIEWPORT));
        assert_eq!(ViewportGeometry::parse("384x224"), Some(WIDESCREEN_VIEWPORT));
        assert_eq!(ViewportGeometry::parse("384X224"), None);
        assert_eq!(ViewportGeometry::parse("384"), None);
        assert_eq!(ViewportGeometry::parse("0x224"), None);
        assert_eq!(ViewportGeometry::parse("384x239"), None);
    }

    #[test]
    fn crop_visible_rgb_drops_nes_overscan_rows_on_both_widths() {
        let nes_fb: Vec<u8> = (0..256 * 240 * 3).map(|i| (i % 251) as u8).collect();
        let nes = crop_visible_rgb(&nes_fb, NES_VIEWPORT).unwrap();
        assert_eq!(nes.len(), 256 * 224 * 3);
        assert_eq!(&nes[..256 * 3], &nes_fb[8 * 256 * 3..8 * 256 * 3 + 256 * 3]);

        let wide_fb: Vec<u8> = (0..384 * 240 * 3).map(|i| ((i * 7) % 253) as u8).collect();
        let wide = crop_visible_rgb(&wide_fb, WIDESCREEN_VIEWPORT).unwrap();
        assert_eq!(wide.len(), 384 * 224 * 3);
        assert_eq!(&wide[..384 * 3], &wide_fb[8 * 384 * 3..8 * 384 * 3 + 384 * 3]);
        assert_eq!(
            &wide[wide.len() - 384 * 3..],
            &wide_fb[(8 + 223) * 384 * 3..(8 + 223) * 384 * 3 + 384 * 3]
        );
    }

    #[test]
    fn crop_visible_rgb_rejects_bad_buffer_lengths() {
        assert_eq!(crop_visible_rgb(&[], NES_VIEWPORT), None);
        assert_eq!(crop_visible_rgb(&vec![0u8; 256 * 240 * 2], NES_VIEWPORT), None);
    }
}
