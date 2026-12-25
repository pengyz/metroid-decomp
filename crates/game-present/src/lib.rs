//! 中立呈现层：语义场景描述与渲染接口（不依赖任何具体后端）。

#![forbid(unsafe_code)]

pub use game_domain::sound::ToneWrite;
pub use game_domain::{DoorKind, DoorSide, Facing, TileRef};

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
    pub animation_reset_index: u8,
    /// 当前动画帧号（旧 `animFrame $0303`；渲染按帧表直接取帧）。
    pub animation_frame: u8,
    /// 朝向（旧 `SamusDir`：0=右、1=左）；渲染据此给 `ObjectCntrl` 置镜像位
    /// bit4（旧 `SetMirrorCntrlBit`），正面帧由投影强制不镜像。
    pub facing: Facing,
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

/// 门精灵投影输入。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DoorView {
    pub page: u8,
    pub side: game_domain::DoorSide,
    pub kind: game_domain::DoorKind,
    pub slot: u8,
    pub phase: u8,
    pub anim_base: u8,
}

/// 电梯精灵投影输入。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ElevatorView {
    pub page: u8,
    pub position_x: u8,
    pub position_y: u8,
    pub anim_frame: u8,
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
    pub horizontal: bool,
    pub smooth: bool,
    pub active_page: u8,
    pub layout: PageGrid,
    pub other_layout: Option<PageGrid>,
    pub player: Option<PlayerView>,
    pub enemies: Vec<EnemyView>,
    pub doors: Vec<DoorView>,
    pub elevator: Option<ElevatorView>,
    pub frame_count: u32,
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
                cells: vec![
                    TileRef {
                        tile: 1,
                        palette: 0,
                    },
                    TileRef {
                        tile: 2,
                        palette: 1,
                    },
                ],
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
        let mut audio = StubAudio { writes: Vec::new(), started: false };
        audio.start();
        audio.write_tone(ToneWrite::FrameCounter(192));
        let mut pcm = Vec::new();
        audio.render_frame(&mut pcm);
        assert!(audio.started);
        assert_eq!(audio.writes, vec![ToneWrite::FrameCounter(192)]);
        assert_eq!(pcm, vec![1]);
    }
}
