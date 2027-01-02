//! 应用层 UI 叠加与活动状态（P0-5/P0-6 扩展缝）。
//!
//! 本模块只做「可见帧上的叠加绘制」与只读活动状态；不改变 sim tick，
//! 不触碰 NES 默认渲染路径（默认关闭，由启动参数显式开启）。

use game_core::{Activity, MapProjection, ModernMapProjection, ABILITY_TOTAL, MAP_GRID, MODERN_MAP_CELL_PX};
use game_platform::PadState;
use game_render::{ColorRect, Overlay, Rgb, SpriteOverlay, TextOverlay};

/// 应用层输入路由：Map 状态下屏蔽 START，避免地图打开时直接退出暂停
/// （需先用 M 键关闭地图再按 START 恢复）；其余活动原样透传手柄位形。
#[must_use]
pub fn route_pad_input(activity: Activity, joy1: u8, joy2: u8) -> (u8, u8) {
    if activity.is_map() {
        (joy1 & !PadState::START, joy2)
    } else {
        (joy1, joy2)
    }
}

/// 地图叠加开关（默认关闭：不改变现有像素）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct MapOverlay {
    /// 启用实时小地图（HUD 角落）与暂停大地图。
    pub enabled: bool,
}

const EXPLORED_COLOR: [u8; 3] = [136, 136, 136];
const CURRENT_COLOR: [u8; 3] = [255, 224, 64];
const PAUSE_BACKDROP: [u8; 3] = [16, 16, 24];
const SAVED_FEEDBACK_COLOR: [u8; 3] = [64, 224, 96];
const LOADED_FEEDBACK_COLOR: [u8; 3] = [96, 160, 255];
const FAILED_FEEDBACK_COLOR: [u8; 3] = [255, 80, 80];
const FEEDBACK_BACKDROP: [u8; 3] = [16, 16, 24];

/// 存档/读档反馈类型（反馈以无文字像素块显示在左上角，持续 `FEEDBACK_FRAMES` 帧）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SaveFeedbackKind {
    /// 保存成功（绿色）。
    Saved,
    /// 读取成功（蓝色）。
    Loaded,
    /// 保存/读取失败或无存档（红色）。
    Failed,
}

impl SaveFeedbackKind {
    /// 现代文本反馈标签（NES 诊断后端忽略文本叠加层）。
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Saved => "SAVED",
            Self::Loaded => "LOADED",
            Self::Failed => "FAILED",
        }
    }
}

/// 短暂显示的存档/读档反馈；不进入 sim 状态。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SaveFeedback {
    /// 反馈类型。
    pub kind: SaveFeedbackKind,
    /// 剩余显示帧数。
    pub remaining_frames: u8,
}

/// 区域名横幅默认显示帧数（约 3 秒 @60Hz）。
pub const AREA_BANNER_FRAMES: u16 = 180;

/// 进入新区域时短暂显示的区域名横幅（不进入 sim 状态）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AreaBanner {
    name: String,
    remaining_frames: u16,
}

impl AreaBanner {
    /// 以区域名创建横幅，显示 `AREA_BANNER_FRAMES` 帧。
    #[must_use]
    pub fn new(name: String) -> Self {
        Self {
            name,
            remaining_frames: AREA_BANNER_FRAMES,
        }
    }

    /// 横幅文本。
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    /// 是否仍在显示。
    #[must_use]
    pub fn active(&self) -> bool {
        self.remaining_frames > 0
    }

    /// 消耗一帧。
    pub fn tick(&mut self) {
        self.remaining_frames = self.remaining_frames.saturating_sub(1);
    }
}

/// 区域名横幅叠加层：位于视口上部偏下（y=48；避开 NES HUD 的 framebuffer 行 24..51）。
#[must_use]
pub fn area_banner_overlays(banner: &AreaBanner) -> Vec<Overlay> {
    if !banner.active() {
        return Vec::new();
    }
    vec![Overlay::Text(TextOverlay {
        x: 8,
        y: 48,
        text: banner.name().to_owned(),
        color: rgb([255, 255, 255]),
        scale: 1,
    })]
}

/// 暂停菜单操作提示的键名标签（由组合根按已加载/重绑定的输入配置注入）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PauseKeyHints {
    /// 恢复键（开始/暂停）。
    pub resume: String,
    /// 存档键。
    pub save: String,
    /// 读档键。
    pub load: String,
}

impl Default for PauseKeyHints {
    /// 默认 ENTER/F5/F9，与 `InputBindings::default()` 的 start/save/load 保持一致；
    /// 生产路径由组合根按加载/重绑定后的配置注入，此处仅作库默认与测试默认。
    fn default() -> Self {
        Self {
            resume: "ENTER".to_owned(),
            save: "F5".to_owned(),
            load: "F9".to_owned(),
        }
    }
}

impl PauseKeyHints {
    /// 生成三行提示文本（键名 trim 后统一大写，还原可重绑定的实际键位）。
    #[must_use]
    pub fn hint_lines(&self) -> [String; 3] {
        [
            format!("{} RESUME", self.resume.trim().to_ascii_uppercase()),
            format!("{} SAVE", self.save.trim().to_ascii_uppercase()),
            format!("{} LOAD", self.load.trim().to_ascii_uppercase()),
        ]
    }
}

/// 暂停菜单可选项（现代 UI；A 确认执行对应动作）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum PauseMenuItem {
    /// 保存当前游戏内状态。
    #[default]
    Save,
    /// 读取当前存档槽。
    Load,
    /// 打开设置子菜单（上下切换选项、A 切换值、BACK 返回）。
    Settings,
}

impl PauseMenuItem {
    /// 菜单项显示标签。
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Save => "SAVE",
            Self::Load => "LOAD",
            Self::Settings => "SETTINGS",
        }
    }
}

/// 暂停菜单状态：当前选中项（默认 SAVE；上下输入循环切换）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct PauseMenu {
    selected: PauseMenuItem,
}

impl PauseMenu {
    /// 新建暂停菜单（默认选中 SAVE）。
    #[must_use]
    pub const fn new() -> Self {
        Self {
            selected: PauseMenuItem::Save,
        }
    }

    /// 当前选中项。
    #[must_use]
    pub const fn selected(&self) -> PauseMenuItem {
        self.selected
    }

    /// 循环移到下一项（SAVE → LOAD → SETTINGS → SAVE）。
    pub fn next(&mut self) {
        self.selected = match self.selected {
            PauseMenuItem::Save => PauseMenuItem::Load,
            PauseMenuItem::Load => PauseMenuItem::Settings,
            PauseMenuItem::Settings => PauseMenuItem::Save,
        };
    }

    /// 循环移到上一项（SAVE → SETTINGS → LOAD → SAVE）。
    pub fn previous(&mut self) {
        self.selected = match self.selected {
            PauseMenuItem::Save => PauseMenuItem::Settings,
            PauseMenuItem::Load => PauseMenuItem::Save,
            PauseMenuItem::Settings => PauseMenuItem::Load,
        };
    }
}

/// 设置菜单可选项（现代 UI；A 确认/切换，BACK 返回暂停菜单）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum SettingsMenuItem {
    /// 实时小地图与暂停大地图叠加开关。
    #[default]
    MapOverlay,
    /// 左下角能量/导弹文本读数开关。
    HudText,
    /// 暂停菜单 SAVE/LOAD 使用的存档槽（0..=2，A 循环切换）。
    SaveSlot,
    /// 音量档位（0..=4，A 循环切换，4=100%）。
    Volume,
    /// 窗口显示缩放（1..=4 倍，A 循环切换）。
    Scale,
    /// 宽屏可见视口开关（384×224，A 切换）。
    Widescreen,
    /// 返回暂停菜单。
    Back,
}

/// 设置菜单状态：当前选中项（默认 MAP OVERLAY；上下输入循环切换）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct SettingsMenu {
    selected: SettingsMenuItem,
}

impl SettingsMenu {
    /// 新建设置菜单（默认选中 MAP OVERLAY）。
    #[must_use]
    pub const fn new() -> Self {
        Self {
            selected: SettingsMenuItem::MapOverlay,
        }
    }

    /// 当前选中项。
    #[must_use]
    pub const fn selected(&self) -> SettingsMenuItem {
        self.selected
    }

    /// 循环移到下一项（MAP OVERLAY → HUD TEXT → SAVE SLOT → VOLUME → SCALE → WIDESCREEN → BACK → MAP OVERLAY）。
    pub fn next(&mut self) {
        self.selected = match self.selected {
            SettingsMenuItem::MapOverlay => SettingsMenuItem::HudText,
            SettingsMenuItem::HudText => SettingsMenuItem::SaveSlot,
            SettingsMenuItem::SaveSlot => SettingsMenuItem::Volume,
            SettingsMenuItem::Volume => SettingsMenuItem::Scale,
            SettingsMenuItem::Scale => SettingsMenuItem::Widescreen,
            SettingsMenuItem::Widescreen => SettingsMenuItem::Back,
            SettingsMenuItem::Back => SettingsMenuItem::MapOverlay,
        };
    }

    /// 循环移到上一项（MAP OVERLAY → BACK → WIDESCREEN → SCALE → VOLUME → SAVE SLOT → HUD TEXT → MAP OVERLAY）。
    pub fn previous(&mut self) {
        self.selected = match self.selected {
            SettingsMenuItem::MapOverlay => SettingsMenuItem::Back,
            SettingsMenuItem::HudText => SettingsMenuItem::MapOverlay,
            SettingsMenuItem::SaveSlot => SettingsMenuItem::HudText,
            SettingsMenuItem::Volume => SettingsMenuItem::SaveSlot,
            SettingsMenuItem::Scale => SettingsMenuItem::Volume,
            SettingsMenuItem::Widescreen => SettingsMenuItem::Scale,
            SettingsMenuItem::Back => SettingsMenuItem::Widescreen,
        };
    }
}

/// 音量档位数（0..=4，共 5 档；4=100%）。与 `game-shell-pc::input_config::INPUT_CONFIG_VOLUME_LEVELS` 保持一致（由跨 crate 测试守护）。
pub const VOLUME_LEVELS: u8 = 5;
/// 显示缩放档位数（1..=4 倍，共 4 档）。与 `game-shell-pc::input_config::INPUT_CONFIG_SCALE_LEVELS` 保持一致（由跨 crate 测试守护）。
pub const SCALE_LEVELS: u8 = 4;
/// 默认窗口缩放档位。
pub const SCALE_DEFAULT: u8 = 2;
/// 显示缩放最小/最大值。
pub const SCALE_MIN: u8 = 1;
/// 显示缩放最大值。
pub const SCALE_MAX: u8 = SCALE_LEVELS;
/// 最高音量档位（100%）。
pub const VOLUME_MAX: u8 = VOLUME_LEVELS - 1;
/// 每档音量对应的百分比步长（25%）。
pub const VOLUME_PERCENT_STEP: u16 = 25;

/// 将音量档位换算成显示百分比；越界按最高档处理（防御）。
#[must_use]
pub fn volume_percent(volume: u8) -> u16 {
    u16::from(volume.min(VOLUME_MAX)) * VOLUME_PERCENT_STEP
}

/// 暂停菜单叠加层：全屏暗底 + 居中 PAUSED + 两行可选菜单项（`> ` 标记选中）+ 三行操作提示。
///
/// 菜单项与提示各自居中，保证 256 宽视口下最长合法键名（`NUMPADASTERISK`）也能完整显示。
#[must_use]
pub fn pause_menu_overlays(width: u16, height: u16, menu: &PauseMenu, hints: &PauseKeyHints) -> Vec<Overlay> {
    let title = "PAUSED";
    let title_scale = 2u8;
    let title_width = title.chars().count() * 6 * usize::from(title_scale) - usize::from(title_scale);
    let title_height = 7 * usize::from(title_scale);
    let menu_items = [PauseMenuItem::Save, PauseMenuItem::Load, PauseMenuItem::Settings];
    let menu_gap = 2usize;
    let menu_height = menu_items.len() * 7 + menu_gap * (menu_items.len() - 1);
    let hint_lines = hints.hint_lines();
    let hint_gap = 2usize;
    let hint_height = hint_lines.len() * 7 + hint_gap * (hint_lines.len() - 1);
    let block_gap = 8usize;
    let block_height = title_height + block_gap + menu_height + block_gap + hint_height;
    let top = usize::from(height).saturating_sub(block_height) / 2;
    let title_x = usize::from(width).saturating_sub(title_width) / 2;
    let mut overlays = vec![
        Overlay::Rect(ColorRect {
            x: 0,
            y: 0,
            width,
            height,
            color: rgb(PAUSE_BACKDROP),
        }),
        Overlay::Text(TextOverlay {
            x: i32::try_from(title_x).unwrap_or(0),
            y: i32::try_from(top).unwrap_or(0),
            text: title.to_owned(),
            color: rgb([255, 255, 255]),
            scale: title_scale,
        }),
    ];
    let menu_top = top + title_height + block_gap;
    for (i, item) in menu_items.iter().enumerate() {
        let selected = *item == menu.selected();
        let line = format!("{} {}", if selected { ">" } else { " " }, item.label());
        let line_width = line.chars().count() * 6 - 1;
        let line_x = usize::from(width).saturating_sub(line_width) / 2;
        overlays.push(Overlay::Text(TextOverlay {
            x: i32::try_from(line_x).unwrap_or(0),
            y: i32::try_from(menu_top + i * (7 + menu_gap)).unwrap_or(0),
            text: line,
            color: if selected {
                rgb([255, 255, 255])
            } else {
                rgb([180, 180, 190])
            },
            scale: 1,
        }));
    }
    let hint_top = menu_top + menu_height + block_gap;
    for (i, line) in hint_lines.iter().enumerate() {
        let line_width = line.chars().count() * 6 - 1;
        let line_x = usize::from(width).saturating_sub(line_width) / 2;
        overlays.push(Overlay::Text(TextOverlay {
            x: i32::try_from(line_x).unwrap_or(0),
            y: i32::try_from(hint_top + i * (7 + hint_gap)).unwrap_or(0),
            text: line.clone(),
            color: rgb([180, 180, 190]),
            scale: 1,
        }));
    }
    overlays
}

/// 设置菜单叠加层：全屏暗底 + 居中 SETTINGS + 七行设置项（`> ` 标记选中）+ 一行操作提示。
#[must_use]
pub fn settings_menu_overlays(
    width: u16,
    height: u16,
    menu: &SettingsMenu,
    map_overlay_enabled: bool,
    hud_text_enabled: bool,
    save_slot: u8,
    volume: u8,
    scale: u8,
    widescreen: bool,
) -> Vec<Overlay> {
    let title = "SETTINGS";
    let title_scale = 2u8;
    let title_width = title.chars().count() * 6 * usize::from(title_scale) - usize::from(title_scale);
    let title_height = 7 * usize::from(title_scale);
    let items = [
        (
            SettingsMenuItem::MapOverlay,
            format!("MAP OVERLAY: {}", if map_overlay_enabled { "ON" } else { "OFF" }),
        ),
        (
            SettingsMenuItem::HudText,
            format!("HUD TEXT: {}", if hud_text_enabled { "ON" } else { "OFF" }),
        ),
        (SettingsMenuItem::SaveSlot, format!("SAVE SLOT: {save_slot}")),
        (SettingsMenuItem::Volume, format!("VOLUME: {}%", volume_percent(volume))),
        (
            SettingsMenuItem::Scale,
            format!("SCALE: {}x", scale.clamp(SCALE_MIN, SCALE_MAX)),
        ),
        (
            SettingsMenuItem::Widescreen,
            format!("WIDESCREEN: {}", if widescreen { "ON" } else { "OFF" }),
        ),
        (SettingsMenuItem::Back, "BACK".to_owned()),
    ];
    let menu_gap = 2usize;
    let menu_height = items.len() * 7 + menu_gap * (items.len() - 1);
    let hint = "A TOGGLE  START RESUME";
    let hint_gap = 8usize;
    let hint_height = 7usize;
    let block_height = title_height + hint_gap + menu_height + hint_gap + hint_height;
    let top = usize::from(height).saturating_sub(block_height) / 2;
    let title_x = usize::from(width).saturating_sub(title_width) / 2;
    let mut overlays = vec![
        Overlay::Rect(ColorRect {
            x: 0,
            y: 0,
            width,
            height,
            color: rgb(PAUSE_BACKDROP),
        }),
        Overlay::Text(TextOverlay {
            x: i32::try_from(title_x).unwrap_or(0),
            y: i32::try_from(top).unwrap_or(0),
            text: title.to_owned(),
            color: rgb([255, 255, 255]),
            scale: title_scale,
        }),
    ];
    let menu_top = top + title_height + hint_gap;
    for (i, (item, label)) in items.iter().enumerate() {
        let selected = *item == menu.selected();
        let line = format!("{} {}", if selected { ">" } else { " " }, label);
        let line_width = line.chars().count() * 6 - 1;
        let line_x = usize::from(width).saturating_sub(line_width) / 2;
        overlays.push(Overlay::Text(TextOverlay {
            x: i32::try_from(line_x).unwrap_or(0),
            y: i32::try_from(menu_top + i * (7 + menu_gap)).unwrap_or(0),
            text: line,
            color: if selected {
                rgb([255, 255, 255])
            } else {
                rgb([180, 180, 190])
            },
            scale: 1,
        }));
    }
    let hint_top = menu_top + menu_height + hint_gap;
    let line_width = hint.chars().count() * 6 - 1;
    let line_x = usize::from(width).saturating_sub(line_width) / 2;
    overlays.push(Overlay::Text(TextOverlay {
        x: i32::try_from(line_x).unwrap_or(0),
        y: i32::try_from(hint_top).unwrap_or(0),
        text: hint.to_owned(),
        color: rgb([180, 180, 190]),
        scale: 1,
    }));
    overlays
}

/// 现代 HUD：在视口左下角显示能量图标（项目精灵页 1005）、能量读数、
/// 导弹图标（项目精灵页 1004）与导弹数（避开 NES HUD 与区域横幅）。
#[must_use]
pub fn hud_overlays(energy: u16, missiles: u8) -> Vec<Overlay> {
    vec![
        Overlay::Sprite(SpriteOverlay {
            x: 8,
            y: 208,
            asset: 1005,
            index: 0,
            flip_h: false,
            flip_v: false,
        }),
        Overlay::Text(TextOverlay {
            x: 18,
            y: 208,
            text: format!("ENERGY {energy}"),
            color: rgb([255, 255, 255]),
            scale: 1,
        }),
        Overlay::Sprite(SpriteOverlay {
            x: 8,
            y: 216,
            asset: 1004,
            index: 0,
            flip_h: false,
            flip_v: false,
        }),
        Overlay::Text(TextOverlay {
            x: 18,
            y: 216,
            text: format!("MISSILES {missiles:02}"),
            color: rgb([255, 255, 255]),
            scale: 1,
        }),
    ]
}

impl SaveFeedback {
    /// 默认反馈帧数（约 0.5 秒 @60Hz）。
    pub const DEFAULT_FRAMES: u8 = 30;

    /// 保存成功反馈。
    #[must_use]
    pub fn saved() -> Self {
        Self {
            kind: SaveFeedbackKind::Saved,
            remaining_frames: Self::DEFAULT_FRAMES,
        }
    }

    /// 读取成功反馈。
    #[must_use]
    pub fn loaded() -> Self {
        Self {
            kind: SaveFeedbackKind::Loaded,
            remaining_frames: Self::DEFAULT_FRAMES,
        }
    }

    /// 失败反馈。
    #[must_use]
    pub fn failed() -> Self {
        Self {
            kind: SaveFeedbackKind::Failed,
            remaining_frames: Self::DEFAULT_FRAMES,
        }
    }

    /// 是否仍在显示。
    #[must_use]
    pub fn active(&self) -> bool {
        self.remaining_frames > 0
    }

    /// 消耗一帧。
    pub fn tick(&mut self) {
        self.remaining_frames = self.remaining_frames.saturating_sub(1);
    }

    fn color(&self) -> [u8; 3] {
        match self.kind {
            SaveFeedbackKind::Saved => SAVED_FEEDBACK_COLOR,
            SaveFeedbackKind::Loaded => LOADED_FEEDBACK_COLOR,
            SaveFeedbackKind::Failed => FAILED_FEEDBACK_COLOR,
        }
    }
}

/// RGB 帧上的叠加绘制错误（尺寸不匹配）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OverlayError {
    /// 帧缓冲长度不是 `width*height*3`。
    BadFrameLength,
    /// 宽度或高度为 0。
    EmptyFrame,
}

impl std::fmt::Display for OverlayError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::BadFrameLength => write!(f, "帧缓冲长度与宽高不匹配"),
            Self::EmptyFrame => write!(f, "帧宽高不能为 0"),
        }
    }
}

impl std::error::Error for OverlayError {}

fn check_frame(frame: &[u8], width: u16, height: u16) -> Result<(), OverlayError> {
    let w = usize::from(width);
    let h = usize::from(height);
    if w == 0 || h == 0 {
        return Err(OverlayError::EmptyFrame);
    }
    if frame.len() != w.saturating_mul(h).saturating_mul(3) {
        return Err(OverlayError::BadFrameLength);
    }
    Ok(())
}

fn plot(frame: &mut [u8], width: usize, height: usize, x: usize, y: usize, color: [u8; 3]) {
    if x >= width || y >= height {
        return;
    }
    let idx = (y * width + x) * 3;
    if idx + 3 <= frame.len() {
        frame[idx..idx + 3].copy_from_slice(&color);
    }
}

fn fill_rect(frame: &mut [u8], width: usize, height: usize, x: usize, y: usize, w: usize, h: usize, color: [u8; 3]) {
    for py in y..y.saturating_add(h).min(height) {
        for px in x..x.saturating_add(w).min(width) {
            plot(frame, width, height, px, py, color);
        }
    }
}

/// 在地图格绘制位置画一个地图格方块；返回是否成功画到任意像素。
fn draw_map_cell(
    frame: &mut [u8],
    width: usize,
    height: usize,
    projection: &MapProjection,
    cell_x: usize,
    cell_y: usize,
    origin_x: usize,
    origin_y: usize,
    cell_px: usize,
) -> usize {
    let grid = usize::from(MAP_GRID);
    let mut drawn = 0usize;
    for gy in 0..grid {
        for gx in 0..grid {
            let cell = game_core::MapCell::new(gx as u16, gy as u16);
            if !projection.is_visible(cell) {
                continue;
            }
            let color = if projection.is_current(cell) {
                CURRENT_COLOR
            } else {
                EXPLORED_COLOR
            };
            let px = origin_x + gx * cell_px;
            let py = origin_y + gy * cell_px;
            // 至少要有一个像素落在帧内才计数。
            if px < width && py < height {
                fill_rect(frame, width, height, px, py, cell_px, cell_px, color);
                drawn += 1;
            }
        }
    }
    let _ = (cell_x, cell_y);
    drawn
}

fn rgb(color: [u8; 3]) -> Rgb {
    Rgb {
        r: color[0],
        g: color[1],
        b: color[2],
    }
}

fn cell_overlays(projection: &MapProjection, origin_x: i32, origin_y: i32, cell_px: u16) -> Vec<Overlay> {
    let grid = u16::from(MAP_GRID);
    let mut overlays = Vec::new();
    for gy in 0..grid {
        for gx in 0..grid {
            let cell = game_core::MapCell::new(gx, gy);
            if !projection.is_visible(cell) {
                continue;
            }
            let color = if projection.is_current(cell) {
                CURRENT_COLOR
            } else {
                EXPLORED_COLOR
            };
            overlays.push(Overlay::Rect(ColorRect {
                x: origin_x + i32::from(gx) * i32::from(cell_px),
                y: origin_y + i32::from(gy) * i32::from(cell_px),
                width: cell_px,
                height: cell_px,
                color: rgb(color),
            }));
        }
    }
    overlays
}

/// 实时小地图的叠加层（可见视口坐标，锚定右上角；显示当前格周围 3×3 已探索/当前格）。
///
/// 3×3 局部窗对齐 MZM HUD 小地图（`refs/mzm/src/minimap.c:384-445`）；
/// 每格 8px。`projection.current` 为空时无小地图。
#[must_use]
pub fn minimap_overlays(width: u16, projection: &MapProjection) -> Vec<Overlay> {
    const CELL_PX: u16 = 8;
    const WINDOW: i32 = 3;
    let Some(current) = projection.current else {
        return Vec::new();
    };
    let grid_px = u16::try_from(WINDOW).unwrap_or(3) * CELL_PX;
    let origin_x = i32::from(width.saturating_sub(grid_px + 4));
    let origin_y = 4i32;
    let mut overlays = Vec::new();
    for dy in -(WINDOW / 2)..=(WINDOW / 2) {
        for dx in -(WINDOW / 2)..=(WINDOW / 2) {
            let x = i32::from(current.x) + dx;
            let y = i32::from(current.y) + dy;
            if x < 0 || y < 0 {
                continue;
            }
            let cell = game_core::MapCell::new(
                u16::try_from(x).unwrap_or(u16::MAX),
                u16::try_from(y).unwrap_or(u16::MAX),
            );
            if !projection.is_visible(cell) {
                continue;
            }
            let color = if projection.is_current(cell) {
                CURRENT_COLOR
            } else {
                EXPLORED_COLOR
            };
            overlays.push(Overlay::Rect(ColorRect {
                x: origin_x + (dx + WINDOW / 2) * i32::from(CELL_PX),
                y: origin_y + (dy + WINDOW / 2) * i32::from(CELL_PX),
                width: CELL_PX,
                height: CELL_PX,
                color: rgb(color),
            }));
        }
    }
    overlays
}

/// 暂停大地图的叠加层（全视口深色底板 + 居中 32×32 网格）。
#[must_use]
pub fn pause_map_overlays(width: u16, height: u16, projection: &MapProjection) -> Vec<Overlay> {
    let mut overlays = vec![Overlay::Rect(ColorRect {
        x: 0,
        y: 0,
        width,
        height,
        color: rgb(PAUSE_BACKDROP),
    })];
    let w = usize::from(width);
    let h = usize::from(height);
    let margin = 16usize;
    let available = w.min(h).saturating_sub(margin);
    let cell_px = u16::try_from((available / usize::from(MAP_GRID)).max(1)).unwrap_or(u16::MAX);
    let grid_px = usize::from(cell_px) * usize::from(MAP_GRID);
    let origin_x = (w.saturating_sub(grid_px)) / 2;
    let origin_y = (h.saturating_sub(grid_px)) / 2;
    overlays.extend(cell_overlays(
        projection,
        i32::try_from(origin_x).unwrap_or(0),
        i32::try_from(origin_y).unwrap_or(0),
        cell_px,
    ));
    overlays.push(Overlay::Text(TextOverlay {
        x: 8,
        y: 6,
        text: "PAUSE MAP".to_string(),
        color: Rgb { r: 255, g: 255, b: 255 },
        scale: 1,
    }));
    overlays
}

const MODERN_MAP_BACKDROP: [u8; 3] = [10, 12, 20];
const MODERN_MAP_UNEXPLORED: [u8; 3] = [52, 56, 68];
const MODERN_MAP_EXPLORED: [u8; 3] = [72, 132, 232];
const MODERN_MAP_HIDDEN: [u8; 3] = [68, 190, 104];
const MODERN_MAP_CURRENT: [u8; 3] = [255, 224, 64];

fn modern_room_color(projection: &ModernMapProjection, cell: game_core::MapCell) -> Option<[u8; 3]> {
    let room = projection.room_at(cell)?;
    if !room.visible() {
        return None;
    }
    if room.current {
        return Some(MODERN_MAP_CURRENT);
    }
    if room.explored {
        return Some(if room.hidden {
            MODERN_MAP_HIDDEN
        } else {
            MODERN_MAP_EXPLORED
        });
    }
    Some(MODERN_MAP_UNEXPLORED)
}

fn modern_cell_overlays(
    projection: &ModernMapProjection,
    cell: game_core::MapCell,
    x: i32,
    y: i32,
    window: &[game_core::MapCell],
) -> Vec<Overlay> {
    let mut overlays = Vec::new();
    if let Some(color) = modern_room_color(projection, cell) {
        overlays.push(Overlay::Rect(ColorRect {
            x,
            y,
            width: MODERN_MAP_CELL_PX,
            height: MODERN_MAP_CELL_PX,
            color: rgb(color),
        }));
    }
    if let Some(room) = projection.room_at(cell) {
        let marker_cell = room
            .marker_cell()
            .filter(|marker| window.contains(marker))
            .or_else(|| room.cells.iter().copied().find(|candidate| window.contains(candidate)));
        if room.visible() && marker_cell == Some(cell) {
            let marker = room.kind.marker();
            if !marker.is_empty() {
                overlays.push(Overlay::Text(TextOverlay {
                    x: x + 6,
                    y: y + 4,
                    text: marker.to_string(),
                    color: rgb([255, 255, 255]),
                    scale: 1,
                }));
            }
        }
    }
    if projection.current == Some(cell) {
        overlays.extend(border_overlays(
            x,
            y,
            i32::from(MODERN_MAP_CELL_PX),
            rgb([255, 255, 255]),
        ));
    }
    overlays
}

fn border_overlays(x: i32, y: i32, size: i32, color: Rgb) -> Vec<Overlay> {
    const THICKNESS: i32 = 2;
    vec![
        Overlay::Rect(ColorRect {
            x,
            y,
            width: u16::try_from(size).unwrap_or(0),
            height: u16::try_from(THICKNESS).unwrap_or(0),
            color,
        }),
        Overlay::Rect(ColorRect {
            x,
            y: y + size - THICKNESS,
            width: u16::try_from(size).unwrap_or(0),
            height: u16::try_from(THICKNESS).unwrap_or(0),
            color,
        }),
        Overlay::Rect(ColorRect {
            x,
            y,
            width: u16::try_from(THICKNESS).unwrap_or(0),
            height: u16::try_from(size).unwrap_or(0),
            color,
        }),
        Overlay::Rect(ColorRect {
            x: x + size - THICKNESS,
            y,
            width: u16::try_from(THICKNESS).unwrap_or(0),
            height: u16::try_from(size).unwrap_or(0),
            color,
        }),
    ]
}

/// 现代 HUD 小地图：3×3、16px/格、房间语义三态配色 + 当前格白框 + 特殊房字母。
#[must_use]
pub fn modern_minimap_overlays(width: u16, projection: &ModernMapProjection) -> Vec<Overlay> {
    const CELL: i32 = MODERN_MAP_CELL_PX as i32;
    const WINDOW: i32 = 3;
    let Some(current) = projection.current else {
        return Vec::new();
    };
    let grid_px = u16::try_from(WINDOW * CELL).unwrap_or(48);
    let origin_x = i32::from(width.saturating_sub(grid_px + 4));
    let origin_y = 18;
    let mut overlays = vec![Overlay::Rect(ColorRect {
        x: origin_x,
        y: origin_y,
        width: grid_px,
        height: grid_px,
        color: rgb(MODERN_MAP_BACKDROP),
    })];
    if !projection.area_name.is_empty() {
        let name = projection.area_name.to_uppercase();
        let name_width = i32::try_from(name.chars().count() * 8).unwrap_or(0);
        overlays.push(Overlay::Text(TextOverlay {
            x: (i32::from(width) - 4 - name_width).max(0),
            y: 6,
            text: name,
            color: rgb([255, 255, 255]),
            scale: 1,
        }));
    }
    let mut window = Vec::with_capacity(9);
    for dy in -1..=1 {
        for dx in -1..=1 {
            let x = i32::from(current.x) + dx;
            let y = i32::from(current.y) + dy;
            if x < 0 || y < 0 {
                continue;
            }
            window.push(game_core::MapCell::new(
                u16::try_from(x).unwrap_or(u16::MAX),
                u16::try_from(y).unwrap_or(u16::MAX),
            ));
        }
    }
    for dy in -1..=1 {
        for dx in -1..=1 {
            let x = i32::from(current.x) + dx;
            let y = i32::from(current.y) + dy;
            if x < 0 || y < 0 {
                continue;
            }
            let cell = game_core::MapCell::new(
                u16::try_from(x).unwrap_or(u16::MAX),
                u16::try_from(y).unwrap_or(u16::MAX),
            );
            overlays.extend(modern_cell_overlays(
                projection,
                cell,
                origin_x + (dx + WINDOW / 2) * CELL,
                origin_y + (dy + WINDOW / 2) * CELL,
                &window,
            ));
        }
    }
    overlays
}

fn modern_item_lines(projection: &ModernMapProjection) -> Vec<String> {
    let mut names = Vec::new();
    let abilities = projection.abilities;
    for (flag, name) in [
        (game_core::AbilitySet::MORPH_BALL, "MORPH"),
        (game_core::AbilitySet::MISSILES, "MISSILE"),
        (game_core::AbilitySet::BOMBS, "BOMB"),
        (game_core::AbilitySet::ICE_BEAM, "ICE"),
        (game_core::AbilitySet::WAVE_BEAM, "WAVE"),
        (game_core::AbilitySet::LONG_BEAM, "LONG"),
        (game_core::AbilitySet::HIGH_JUMP, "HIGH"),
        (game_core::AbilitySet::VARIA_SUIT, "VARIA"),
        (game_core::AbilitySet::SCREW_ATTACK, "SCREW"),
    ] {
        if abilities.has(flag) {
            names.push(name);
        }
    }
    let text = if names.is_empty() {
        "ITEMS NONE".to_string()
    } else {
        format!("ITEMS {}", names.join(" "))
    };
    let mut lines = Vec::new();
    let mut line = String::new();
    for word in text.split(' ') {
        if !line.is_empty() && line.len() + 1 + word.len() > 40 {
            lines.push(std::mem::take(&mut line));
        }
        if !line.is_empty() {
            line.push(' ');
        }
        line.push_str(word);
    }
    if !line.is_empty() {
        lines.push(line);
    }
    lines
}

/// 现代暂停大地图：16px/格、以当前位置为中心的视口窗，保留区域名/道具/特殊房/当前位置。
#[must_use]
pub fn modern_pause_map_overlays(width: u16, height: u16, projection: &ModernMapProjection) -> Vec<Overlay> {
    const CELL: u16 = MODERN_MAP_CELL_PX;
    let mut overlays = vec![Overlay::Rect(ColorRect {
        x: 0,
        y: 0,
        width,
        height,
        color: rgb(MODERN_MAP_BACKDROP),
    })];
    let item_lines = modern_item_lines(projection);
    let header_h = 20u16.saturating_add(8u16.saturating_mul(u16::try_from(item_lines.len()).unwrap_or(0)));
    let footer_h = 14u16;
    let usable_w = width.saturating_sub(16);
    let usable_h = height.saturating_sub(header_h + footer_h + 8);
    let cols = u16::try_from(usize::from(usable_w / CELL)).unwrap_or(1).clamp(1, 32);
    let rows = u16::try_from(usize::from(usable_h / CELL)).unwrap_or(1).clamp(1, 32);
    let grid_w = cols * CELL;
    let grid_h = rows * CELL;
    let origin_x = i32::from((width.saturating_sub(grid_w)) / 2);
    let origin_y = i32::from(header_h + (height.saturating_sub(header_h + footer_h).saturating_sub(grid_h)) / 2);
    let (start_x, start_y) = projection.current.map_or((0, 0), |current| {
        let cx = u16::try_from(current.x).unwrap_or(0);
        let cy = u16::try_from(current.y).unwrap_or(0);
        (
            cx.saturating_sub(cols / 2).min(32u16.saturating_sub(cols)),
            cy.saturating_sub(rows / 2).min(32u16.saturating_sub(rows)),
        )
    });
    let window: Vec<game_core::MapCell> = (0..rows)
        .flat_map(|row| (0..cols).map(move |col| game_core::MapCell::new(start_x + col, start_y + row)))
        .collect();
    for row in 0..rows {
        for col in 0..cols {
            let cell = game_core::MapCell::new(start_x + col, start_y + row);
            overlays.extend(modern_cell_overlays(
                projection,
                cell,
                origin_x + i32::from(col) * i32::from(CELL),
                origin_y + i32::from(row) * i32::from(CELL),
                &window,
            ));
        }
    }
    overlays.push(Overlay::Text(TextOverlay {
        x: 8,
        y: 6,
        text: format!(
            "{}  ET {}  MT {}  AB {}/{}",
            projection.area_name.to_uppercase(),
            projection.energy_tanks,
            projection.missile_tanks,
            projection.ability_count(),
            ABILITY_TOTAL
        ),
        color: rgb([255, 255, 255]),
        scale: 1,
    }));
    for (index, line) in item_lines.iter().enumerate() {
        overlays.push(Overlay::Text(TextOverlay {
            x: 8,
            y: 16 + i32::try_from(index).unwrap_or(0) * 8,
            text: line.clone(),
            color: rgb([200, 208, 224]),
            scale: 1,
        }));
    }
    overlays.push(Overlay::Text(TextOverlay {
        x: 8,
        y: i32::from(height.saturating_sub(footer_h)),
        text: "S START E ELEV B BOSS R SAVE M MAP I ITEM".to_string(),
        color: rgb([160, 168, 184]),
        scale: 1,
    }));
    overlays
}

/// 存档/读档反馈的叠加层（左上角 12×12 底板 + 8×8 颜色块）。
#[must_use]
pub fn save_feedback_overlays(feedback: &SaveFeedback) -> Vec<Overlay> {
    vec![
        Overlay::Rect(ColorRect {
            x: 4,
            y: 4,
            width: 12,
            height: 12,
            color: rgb(FEEDBACK_BACKDROP),
        }),
        Overlay::Rect(ColorRect {
            x: 6,
            y: 6,
            width: 8,
            height: 8,
            color: rgb(feedback.color()),
        }),
        Overlay::Text(TextOverlay {
            x: 20,
            y: 6,
            text: feedback.kind.label().to_string(),
            color: rgb(feedback.color()),
            scale: 1,
        }),
    ]
}

/// 在可见帧上绘制实时小地图（HUD 角落；只画已探索/当前房间格）。
///
/// `origin_x/origin_y` 为地图 32×32 网格左上角在帧内的像素坐标，
/// `cell_px` 为每格边长（像素）。返回实际画出的格数。
///
/// 遗留测试辅助：仍按整区 32×32 网格绘制，生产路径已改用 [`minimap_overlays`]
/// 的 3×3 局部窗；保留用于叠加层与像素参考的对照测试。
pub fn draw_minimap(
    frame: &mut [u8],
    width: u16,
    height: u16,
    projection: &MapProjection,
    origin_x: u16,
    origin_y: u16,
    cell_px: u16,
) -> Result<usize, OverlayError> {
    check_frame(frame, width, height)?;
    let cell_px = usize::from(cell_px.max(1));
    Ok(draw_map_cell(
        frame,
        usize::from(width),
        usize::from(height),
        projection,
        0,
        0,
        usize::from(origin_x),
        usize::from(origin_y),
        cell_px,
    ))
}

/// 在可见帧上绘制暂停界面大地图（整屏居中 32×32 网格，二态灰/黑 + 当前房间高亮）。
///
/// 先铺深色底板覆盖当前画面，再画已探索格。返回画出的格数。
///
/// 遗留测试辅助：生产路径已改用 [`pause_map_overlays`]；保留用于叠加层与像素参考的对照测试。
pub fn draw_pause_map(
    frame: &mut [u8],
    width: u16,
    height: u16,
    projection: &MapProjection,
) -> Result<usize, OverlayError> {
    check_frame(frame, width, height)?;
    let w = usize::from(width);
    let h = usize::from(height);
    for y in 0..h {
        for x in 0..w {
            plot(frame, w, h, x, y, PAUSE_BACKDROP);
        }
    }
    let margin = 16usize;
    let available = w.min(h).saturating_sub(margin);
    let cell_px = (available / usize::from(MAP_GRID)).max(1);
    let grid_px = cell_px * usize::from(MAP_GRID);
    let origin_x = (w.saturating_sub(grid_px)) / 2;
    let origin_y = (h.saturating_sub(grid_px)) / 2;
    Ok(draw_map_cell(
        frame, w, h, projection, 0, 0, origin_x, origin_y, cell_px,
    ))
}

/// 在可见帧左上角绘制存档/读档反馈块（12×12 底板 + 8×8 颜色块）。
///
/// 遗留测试辅助：生产路径已改用 [`save_feedback_overlays`]；保留用于叠加层与像素参考的对照测试。
pub fn draw_save_feedback(
    frame: &mut [u8],
    width: u16,
    height: u16,
    feedback: &SaveFeedback,
) -> Result<(), OverlayError> {
    check_frame(frame, width, height)?;
    let w = usize::from(width);
    let h = usize::from(height);
    fill_rect(frame, w, h, 4, 4, 12, 12, FEEDBACK_BACKDROP);
    fill_rect(frame, w, h, 6, 6, 8, 8, feedback.color());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use game_core::{AreaId, MapCell, ModernMapRoom};

    fn projection() -> MapProjection {
        MapProjection {
            area: AreaId::from_raw(0),
            explored: vec![MapCell::new(1, 1)],
            current: Some(MapCell::new(2, 1)),
        }
    }

    fn pixel(frame: &[u8], width: usize, x: usize, y: usize) -> [u8; 3] {
        let idx = (y * width + x) * 3;
        [frame[idx], frame[idx + 1], frame[idx + 2]]
    }

    #[test]
    fn minimap_overlays_anchor_to_viewport_corner_and_mark_explored_current() {
        let overlays = minimap_overlays(384, &projection());
        assert_eq!(
            overlays,
            vec![
                Overlay::Rect(ColorRect {
                    x: 356,
                    y: 12,
                    width: 8,
                    height: 8,
                    color: Rgb { r: 136, g: 136, b: 136 },
                }),
                Overlay::Rect(ColorRect {
                    x: 364,
                    y: 12,
                    width: 8,
                    height: 8,
                    color: Rgb { r: 255, g: 224, b: 64 },
                }),
            ]
        );
    }

    #[test]
    fn minimap_overlays_show_only_3x3_window_around_current() {
        let projection = MapProjection {
            area: AreaId::from_raw(0),
            explored: vec![
                MapCell::new(0, 0),
                MapCell::new(1, 0),
                MapCell::new(2, 0),
                MapCell::new(31, 31),
            ],
            current: Some(MapCell::new(0, 0)),
        };
        let overlays = minimap_overlays(256, &projection);
        // 窗口中心 (0,0)：只画 (0,0) 当前格与 (1,0) 已探索格；x 负方向与窗口外的 (2,0)/(31,31) 不画。
        assert_eq!(
            overlays,
            vec![
                Overlay::Rect(ColorRect {
                    x: 236,
                    y: 12,
                    width: 8,
                    height: 8,
                    color: Rgb { r: 255, g: 224, b: 64 },
                }),
                Overlay::Rect(ColorRect {
                    x: 244,
                    y: 12,
                    width: 8,
                    height: 8,
                    color: Rgb { r: 136, g: 136, b: 136 },
                }),
            ]
        );
        let empty = MapProjection {
            area: AreaId::from_raw(0),
            explored: vec![MapCell::new(5, 5)],
            current: None,
        };
        assert!(minimap_overlays(256, &empty).is_empty());
    }

    #[test]
    fn minimap_overlays_clip_at_grid_edge() {
        let projection = MapProjection {
            area: AreaId::from_raw(0),
            explored: vec![MapCell::new(31, 31), MapCell::new(30, 31)],
            current: Some(MapCell::new(31, 31)),
        };
        let overlays = minimap_overlays(256, &projection);
        assert_eq!(
            overlays,
            vec![
                Overlay::Rect(ColorRect {
                    x: 228,
                    y: 12,
                    width: 8,
                    height: 8,
                    color: Rgb { r: 136, g: 136, b: 136 },
                }),
                Overlay::Rect(ColorRect {
                    x: 236,
                    y: 12,
                    width: 8,
                    height: 8,
                    color: Rgb { r: 255, g: 224, b: 64 },
                }),
            ]
        );
    }

    #[test]
    fn minimap_overlays_clip_at_top_and_bottom_grid_edges() {
        let top = MapProjection {
            area: AreaId::from_raw(0),
            explored: vec![MapCell::new(5, 0), MapCell::new(5, 1)],
            current: Some(MapCell::new(5, 0)),
        };
        assert_eq!(
            minimap_overlays(256, &top),
            vec![
                Overlay::Rect(ColorRect {
                    x: 236,
                    y: 12,
                    width: 8,
                    height: 8,
                    color: Rgb { r: 255, g: 224, b: 64 },
                }),
                Overlay::Rect(ColorRect {
                    x: 236,
                    y: 20,
                    width: 8,
                    height: 8,
                    color: Rgb { r: 136, g: 136, b: 136 },
                }),
            ]
        );
        let bottom = MapProjection {
            area: AreaId::from_raw(0),
            explored: vec![MapCell::new(5, 30), MapCell::new(5, 31)],
            current: Some(MapCell::new(5, 31)),
        };
        assert_eq!(
            minimap_overlays(256, &bottom),
            vec![
                Overlay::Rect(ColorRect {
                    x: 236,
                    y: 4,
                    width: 8,
                    height: 8,
                    color: Rgb { r: 136, g: 136, b: 136 },
                }),
                Overlay::Rect(ColorRect {
                    x: 236,
                    y: 12,
                    width: 8,
                    height: 8,
                    color: Rgb { r: 255, g: 224, b: 64 },
                }),
            ]
        );
    }

    #[test]
    fn pause_map_overlays_cover_viewport_and_center_grid() {
        let overlays = pause_map_overlays(384, 224, &projection());
        assert_eq!(
            overlays,
            vec![
                Overlay::Rect(ColorRect {
                    x: 0,
                    y: 0,
                    width: 384,
                    height: 224,
                    color: Rgb { r: 16, g: 16, b: 24 },
                }),
                Overlay::Rect(ColorRect {
                    x: 102,
                    y: 22,
                    width: 6,
                    height: 6,
                    color: Rgb { r: 136, g: 136, b: 136 },
                }),
                Overlay::Rect(ColorRect {
                    x: 108,
                    y: 22,
                    width: 6,
                    height: 6,
                    color: Rgb { r: 255, g: 224, b: 64 },
                }),
                Overlay::Text(TextOverlay {
                    x: 8,
                    y: 6,
                    text: "PAUSE MAP".to_string(),
                    color: Rgb { r: 255, g: 255, b: 255 },
                    scale: 1,
                }),
            ]
        );
    }

    #[test]
    fn save_feedback_overlays_use_shared_corner_geometry() {
        let saved = save_feedback_overlays(&SaveFeedback::saved());
        assert_eq!(
            saved,
            vec![
                Overlay::Rect(ColorRect {
                    x: 4,
                    y: 4,
                    width: 12,
                    height: 12,
                    color: Rgb { r: 16, g: 16, b: 24 },
                }),
                Overlay::Rect(ColorRect {
                    x: 6,
                    y: 6,
                    width: 8,
                    height: 8,
                    color: Rgb { r: 64, g: 224, b: 96 },
                }),
                Overlay::Text(TextOverlay {
                    x: 20,
                    y: 6,
                    text: "SAVED".to_string(),
                    color: Rgb { r: 64, g: 224, b: 96 },
                    scale: 1,
                }),
            ]
        );
        let failed = save_feedback_overlays(&SaveFeedback::failed());
        assert_eq!(
            failed[1],
            Overlay::Rect(ColorRect {
                x: 6,
                y: 6,
                width: 8,
                height: 8,
                color: Rgb { r: 255, g: 80, b: 80 },
            })
        );
        assert_eq!(
            failed[2],
            Overlay::Text(TextOverlay {
                x: 20,
                y: 6,
                text: "FAILED".to_string(),
                color: Rgb { r: 255, g: 80, b: 80 },
                scale: 1,
            })
        );
        let loaded = save_feedback_overlays(&SaveFeedback::loaded());
        assert_eq!(
            loaded[2],
            Overlay::Text(TextOverlay {
                x: 20,
                y: 6,
                text: "LOADED".to_string(),
                color: Rgb { r: 96, g: 160, b: 255 },
                scale: 1,
            })
        );
    }

    #[test]
    fn route_pad_input_masks_start_only_in_map_activity() {
        assert_eq!(
            route_pad_input(Activity::Map, PadState::START | PadState::RIGHT, PadState::SELECT),
            (PadState::RIGHT, PadState::SELECT)
        );
        assert_eq!(
            route_pad_input(Activity::Paused, PadState::START, 0),
            (PadState::START, 0)
        );
        assert_eq!(
            route_pad_input(Activity::Explore, PadState::START | PadState::A | PadState::LEFT, 3),
            (PadState::START | PadState::A | PadState::LEFT, 3)
        );
    }

    #[test]
    fn save_feedback_draws_colored_block_and_counts_down() {
        let (w, h) = (32u16, 32u16);
        let mut frame = vec![0u8; 32 * 32 * 3];
        let mut feedback = SaveFeedback::saved();
        assert!(feedback.active());
        draw_save_feedback(&mut frame, w, h, &feedback).unwrap();
        assert_eq!(pixel(&frame, 32, 8, 8), SAVED_FEEDBACK_COLOR);
        assert_eq!(pixel(&frame, 32, 4, 4), FEEDBACK_BACKDROP);
        for _ in 0..SaveFeedback::DEFAULT_FRAMES {
            feedback.tick();
        }
        assert!(!feedback.active());
        let loaded = SaveFeedback::loaded();
        draw_save_feedback(&mut frame, w, h, &loaded).unwrap();
        assert_eq!(pixel(&frame, 32, 8, 8), LOADED_FEEDBACK_COLOR);
        let failed = SaveFeedback::failed();
        draw_save_feedback(&mut frame, w, h, &failed).unwrap();
        assert_eq!(pixel(&frame, 32, 8, 8), FAILED_FEEDBACK_COLOR);
        assert_eq!(
            draw_save_feedback(&mut vec![0u8; 4], 4, 4, &failed),
            Err(OverlayError::BadFrameLength)
        );
    }

    #[test]
    fn minimap_draws_explored_and_current_cells_only() {
        let (w, h) = (256u16, 224u16);
        let mut frame = vec![0u8; usize::from(w) * usize::from(h) * 3];
        let p = projection();
        // origin (0,0), 每格 1px：已探索 (1,1) 灰、当前 (2,1) 高亮、其他格不动。
        let drawn = draw_minimap(&mut frame, w, h, &p, 0, 0, 1).unwrap();
        assert_eq!(drawn, 2);
        assert_eq!(pixel(&frame, usize::from(w), 1, 1), EXPLORED_COLOR);
        assert_eq!(pixel(&frame, usize::from(w), 2, 1), CURRENT_COLOR);
        assert_eq!(pixel(&frame, usize::from(w), 0, 0), [0, 0, 0]);
    }

    #[test]
    fn minimap_clips_to_frame_bounds() {
        let (w, h) = (8u16, 8u16);
        let mut frame = vec![0u8; 8 * 8 * 3];
        let p = projection();
        // origin 很远：全部落在帧外 → 0 格被画出，且不 panic。
        let drawn = draw_minimap(&mut frame, w, h, &p, 100, 100, 4).unwrap();
        assert_eq!(drawn, 0);
        assert!(frame.iter().all(|&b| b == 0));
    }

    #[test]
    fn pause_map_paints_backdrop_and_centers_grid_with_current_highlight() {
        let (w, h) = (256u16, 224u16);
        let mut frame = vec![255u8; usize::from(w) * usize::from(h) * 3];
        let p = projection();
        let drawn = draw_pause_map(&mut frame, w, h, &p).unwrap();
        assert_eq!(drawn, 2);
        // 角落变成深色底板（不再保留原画面）。
        assert_eq!(pixel(&frame, usize::from(w), 0, 0), PAUSE_BACKDROP);
        // 计算居中网格位置：available=224-16=208，cell_px=6，grid=192，origin=(32,16)。
        let origin_x = 32usize;
        let origin_y = 16usize;
        assert_eq!(
            pixel(&frame, usize::from(w), origin_x + 6, origin_y + 6),
            EXPLORED_COLOR
        );
        assert_eq!(
            pixel(&frame, usize::from(w), origin_x + 12, origin_y + 6),
            CURRENT_COLOR
        );
        // 未探索格保持底板。
        assert_eq!(pixel(&frame, usize::from(w), origin_x, origin_y), PAUSE_BACKDROP);
    }

    #[test]
    fn minimap_rejects_bad_frame_geometry() {
        let p = projection();
        let mut bad = vec![0u8; 10];
        assert_eq!(
            draw_minimap(&mut bad, 4, 4, &p, 0, 0, 1),
            Err(OverlayError::BadFrameLength)
        );
        let mut empty = Vec::new();
        assert_eq!(
            draw_minimap(&mut empty, 0, 0, &p, 0, 0, 1),
            Err(OverlayError::EmptyFrame)
        );
    }

    #[test]
    fn hud_overlays_show_energy_missile_icons_and_two_digit_missiles() {
        let overlays = hud_overlays(420, 8);
        assert_eq!(overlays.len(), 4);
        let Overlay::Sprite(energy_icon) = &overlays[0] else {
            panic!("expected energy icon sprite overlay");
        };
        assert_eq!(
            (
                energy_icon.x,
                energy_icon.y,
                energy_icon.asset,
                energy_icon.index,
                energy_icon.flip_h,
                energy_icon.flip_v
            ),
            (8, 208, 1005, 0, false, false)
        );
        let Overlay::Text(energy) = &overlays[1] else {
            panic!("expected energy text overlay");
        };
        assert_eq!(energy.text, "ENERGY 420");
        assert_eq!((energy.x, energy.y, energy.scale), (18, 208, 1));
        assert_eq!(energy.color, rgb([255, 255, 255]));
        let Overlay::Sprite(icon) = &overlays[2] else {
            panic!("expected missile icon sprite overlay");
        };
        assert_eq!(
            (icon.x, icon.y, icon.asset, icon.index, icon.flip_h, icon.flip_v),
            (8, 216, 1004, 0, false, false)
        );
        let Overlay::Text(missiles) = &overlays[3] else {
            panic!("expected missiles text overlay");
        };
        assert_eq!(missiles.text, "MISSILES 08");
        assert_eq!((missiles.x, missiles.y, missiles.scale), (18, 216, 1));
    }

    #[test]
    fn pause_menu_overlays_center_paused_title_menu_and_hint_over_dark_backdrop() {
        let hints = PauseKeyHints::default();
        let overlays = pause_menu_overlays(256, 224, &PauseMenu::new(), &hints);
        assert_eq!(overlays.len(), 8);
        let Overlay::Rect(backdrop) = &overlays[0] else {
            panic!("expected pause backdrop");
        };
        assert_eq!(
            (backdrop.x, backdrop.y, backdrop.width, backdrop.height),
            (0, 0, 256, 224)
        );
        assert_eq!(backdrop.color, rgb(PAUSE_BACKDROP));
        let Overlay::Text(title) = &overlays[1] else {
            panic!("expected paused title");
        };
        assert_eq!(title.text, "PAUSED");
        assert_eq!((title.x, title.y, title.scale), (93, 72, 2));
        assert_eq!(title.color, rgb([255, 255, 255]));
        let Overlay::Text(save) = &overlays[2] else {
            panic!("expected save item");
        };
        assert_eq!(save.text, "> SAVE");
        assert_eq!((save.x, save.y, save.scale), (110, 94, 1));
        assert_eq!(save.color, rgb([255, 255, 255]));
        let Overlay::Text(load) = &overlays[3] else {
            panic!("expected load item");
        };
        assert_eq!(load.text, "  LOAD");
        assert_eq!((load.x, load.y, load.scale), (110, 103, 1));
        assert_eq!(load.color, rgb([180, 180, 190]));
        let Overlay::Text(settings) = &overlays[4] else {
            panic!("expected settings item");
        };
        assert_eq!(settings.text, "  SETTINGS");
        assert_eq!((settings.x, settings.y, settings.scale), (98, 112, 1));
        assert_eq!(settings.color, rgb([180, 180, 190]));
        let lines: Vec<&TextOverlay> = overlays[5..]
            .iter()
            .map(|overlay| {
                let Overlay::Text(text) = overlay else {
                    panic!("expected hint line");
                };
                text
            })
            .collect();
        assert_eq!(lines.len(), 3);
        assert_eq!(lines[0].text, "ENTER RESUME");
        assert_eq!((lines[0].x, lines[0].y, lines[0].scale), (92, 127, 1));
        assert_eq!(lines[1].text, "F5 SAVE");
        assert_eq!((lines[1].x, lines[1].y, lines[1].scale), (107, 136, 1));
        assert_eq!(lines[2].text, "F9 LOAD");
        assert_eq!((lines[2].x, lines[2].y, lines[2].scale), (107, 145, 1));
        assert_eq!(lines[0].color, rgb([180, 180, 190]));

        let wide = pause_menu_overlays(384, 224, &PauseMenu::new(), &hints);
        let Overlay::Text(title) = &wide[1] else {
            panic!("expected paused title");
        };
        assert_eq!(title.x, 157);
        let Overlay::Text(first_line) = &wide[5] else {
            panic!("expected first hint line");
        };
        assert_eq!(first_line.x, 156);
        let Overlay::Text(third_line) = &wide[7] else {
            panic!("expected third hint line");
        };
        assert_eq!(third_line.x, 171);

        let rebound = PauseKeyHints {
            resume: "Tab".to_owned(),
            save: "F6".to_owned(),
            load: "F7".to_owned(),
        };
        let overlays = pause_menu_overlays(384, 224, &PauseMenu::new(), &rebound);
        let texts: Vec<String> = overlays[5..]
            .iter()
            .map(|overlay| match overlay {
                Overlay::Text(text) => text.text.clone(),
                Overlay::Rect(_) | Overlay::Sprite(_) => panic!("expected hint line"),
            })
            .collect();
        assert_eq!(texts, ["TAB RESUME", "F6 SAVE", "F7 LOAD"]);
        let Overlay::Text(first_line) = &overlays[5] else {
            panic!("expected rebound first line");
        };
        assert_eq!(first_line.x, 162);
    }

    #[test]
    fn pause_menu_overlays_fit_256_width_with_longest_key_names_and_trim() {
        let hints = PauseKeyHints {
            resume: "NumPadAsterisk".to_owned(),
            save: "RightBracket".to_owned(),
            load: " LeftBracket ".to_owned(),
        };
        let overlays = pause_menu_overlays(256, 224, &PauseMenu::new(), &hints);
        let lines: Vec<&TextOverlay> = overlays[5..]
            .iter()
            .map(|overlay| {
                let Overlay::Text(text) = overlay else {
                    panic!("expected hint line");
                };
                text
            })
            .collect();
        assert_eq!(
            lines.iter().map(|line| line.text.as_str()).collect::<Vec<_>>(),
            ["NUMPADASTERISK RESUME", "RIGHTBRACKET SAVE", "LEFTBRACKET LOAD"]
        );
        assert_eq!((lines[0].x, lines[0].y), (65, 127));
        assert_eq!((lines[1].x, lines[1].y), (77, 136));
        assert_eq!((lines[2].x, lines[2].y), (80, 145));
        for line in &lines {
            let width = i32::try_from(line.text.chars().count() * 6 - 1).unwrap_or(i32::MAX);
            assert!(
                line.x >= 0 && line.x + width <= 256,
                "line {:?} 超出 256 视口",
                line.text
            );
            assert!(line.y + 7 <= 224, "line {:?} 超出高度", line.text);
        }
        for overlay in &overlays {
            if let Overlay::Text(text) = overlay {
                let width = i32::try_from(text.text.chars().count() * 6 - 1).unwrap_or(i32::MAX);
                assert!(
                    text.x >= 0 && text.x + width <= 256,
                    "text {:?} 超出 256 视口",
                    text.text
                );
                assert!(
                    text.y + 7 * i32::from(text.scale) <= 224,
                    "text {:?} 超出高度",
                    text.text
                );
            }
        }
    }

    #[test]
    fn pause_menu_cycles_save_load_and_settings() {
        let mut menu = PauseMenu::new();
        assert_eq!(menu.selected(), PauseMenuItem::Save);
        menu.next();
        assert_eq!(menu.selected(), PauseMenuItem::Load);
        menu.next();
        assert_eq!(menu.selected(), PauseMenuItem::Settings);
        menu.next();
        assert_eq!(menu.selected(), PauseMenuItem::Save);
        menu.previous();
        assert_eq!(menu.selected(), PauseMenuItem::Settings);
        menu.previous();
        assert_eq!(menu.selected(), PauseMenuItem::Load);
        menu.previous();
        assert_eq!(menu.selected(), PauseMenuItem::Save);
    }

    #[test]
    fn pause_menu_overlays_mark_selected_item_and_keep_all_lines_inside_256_viewport() {
        let hints = PauseKeyHints::default();
        let mut menu = PauseMenu::new();
        let overlays = pause_menu_overlays(256, 224, &menu, &hints);
        let texts: Vec<&TextOverlay> = overlays
            .iter()
            .filter_map(|overlay| match overlay {
                Overlay::Text(text) => Some(text),
                Overlay::Rect(_) | Overlay::Sprite(_) => None,
            })
            .collect();
        assert_eq!(
            texts.iter().map(|text| text.text.as_str()).collect::<Vec<_>>(),
            [
                "PAUSED",
                "> SAVE",
                "  LOAD",
                "  SETTINGS",
                "ENTER RESUME",
                "F5 SAVE",
                "F9 LOAD"
            ]
        );
        let selected = texts.iter().find(|text| text.text == "> SAVE").expect("selected SAVE");
        let unselected = texts
            .iter()
            .find(|text| text.text == "  LOAD")
            .expect("unselected LOAD");
        assert_eq!(selected.color, rgb([255, 255, 255]));
        assert_eq!(unselected.color, rgb([180, 180, 190]));
        for text in &texts {
            let width = i32::try_from(text.text.chars().count() * 6 - 1).unwrap_or(i32::MAX);
            assert!(
                text.x >= 0 && text.x + width <= 256,
                "text {:?} 超出 256 视口",
                text.text
            );
            assert!(
                text.y >= 0 && text.y + 7 * i32::from(text.scale) <= 224,
                "text {:?} 超出高度",
                text.text
            );
        }

        menu.next();
        let toggled = pause_menu_overlays(256, 224, &menu, &hints);
        let toggled_texts: Vec<&TextOverlay> = toggled
            .iter()
            .filter_map(|overlay| match overlay {
                Overlay::Text(text) => Some(text),
                Overlay::Rect(_) | Overlay::Sprite(_) => None,
            })
            .collect();
        let selected = toggled_texts
            .iter()
            .find(|text| text.text == "> LOAD")
            .expect("selected LOAD");
        let unselected = toggled_texts
            .iter()
            .find(|text| text.text == "  SAVE")
            .expect("unselected SAVE");
        assert_eq!(selected.color, rgb([255, 255, 255]));
        assert_eq!(unselected.color, rgb([180, 180, 190]));
    }

    #[test]
    fn settings_menu_overlays_center_title_rows_and_hint_with_toggle_states() {
        let overlays = settings_menu_overlays(256, 224, &SettingsMenu::new(), false, true, 0, 4, 2, false);
        assert_eq!(overlays.len(), 10);
        let Overlay::Rect(backdrop) = &overlays[0] else {
            panic!("expected settings backdrop");
        };
        assert_eq!(
            (backdrop.x, backdrop.y, backdrop.width, backdrop.height),
            (0, 0, 256, 224)
        );
        let Overlay::Text(title) = &overlays[1] else {
            panic!("expected settings title");
        };
        assert_eq!(title.text, "SETTINGS");
        assert_eq!((title.x, title.y, title.scale), (81, 63, 2));
        let Overlay::Text(map) = &overlays[2] else {
            panic!("expected map overlay item");
        };
        assert_eq!(map.text, "> MAP OVERLAY: OFF");
        assert_eq!((map.x, map.y, map.scale), (74, 85, 1));
        assert_eq!(map.color, rgb([255, 255, 255]));
        let Overlay::Text(hud) = &overlays[3] else {
            panic!("expected hud text item");
        };
        assert_eq!(hud.text, "  HUD TEXT: ON");
        assert_eq!((hud.x, hud.y, hud.scale), (86, 94, 1));
        assert_eq!(hud.color, rgb([180, 180, 190]));
        let Overlay::Text(slot) = &overlays[4] else {
            panic!("expected save slot item");
        };
        assert_eq!(slot.text, "  SAVE SLOT: 0");
        assert_eq!((slot.x, slot.y, slot.scale), (86, 103, 1));
        let Overlay::Text(volume) = &overlays[5] else {
            panic!("expected volume item");
        };
        assert_eq!(volume.text, "  VOLUME: 100%");
        assert_eq!((volume.x, volume.y, volume.scale), (86, 112, 1));
        let Overlay::Text(scale) = &overlays[6] else {
            panic!("expected scale item");
        };
        assert_eq!(scale.text, "  SCALE: 2x");
        assert_eq!((scale.x, scale.y, scale.scale), (95, 121, 1));
        let Overlay::Text(widescreen) = &overlays[7] else {
            panic!("expected widescreen item");
        };
        assert_eq!(widescreen.text, "  WIDESCREEN: OFF");
        assert_eq!((widescreen.x, widescreen.y, widescreen.scale), (77, 130, 1));
        let Overlay::Text(back) = &overlays[8] else {
            panic!("expected back item");
        };
        assert_eq!(back.text, "  BACK");
        assert_eq!((back.x, back.y, back.scale), (110, 139, 1));
        let Overlay::Text(hint) = &overlays[9] else {
            panic!("expected settings hint");
        };
        assert_eq!(hint.text, "A TOGGLE  START RESUME");
        assert_eq!((hint.x, hint.y, hint.scale), (62, 154, 1));

        let wide = settings_menu_overlays(384, 224, &SettingsMenu::new(), true, false, 0, 2, 3, true);
        let Overlay::Text(title) = &wide[1] else {
            panic!("expected wide settings title");
        };
        assert_eq!(title.x, 145);
        let Overlay::Text(map) = &wide[2] else {
            panic!("expected wide map item");
        };
        assert_eq!(map.text, "> MAP OVERLAY: ON");
        assert_eq!(map.x, 141);
        let Overlay::Text(hud) = &wide[3] else {
            panic!("expected wide hud item");
        };
        assert_eq!(hud.text, "  HUD TEXT: OFF");
        let Overlay::Text(slot) = &wide[4] else {
            panic!("expected wide save slot item");
        };
        assert_eq!(slot.text, "  SAVE SLOT: 0");
        let Overlay::Text(volume) = &wide[5] else {
            panic!("expected wide volume item");
        };
        assert_eq!(volume.text, "  VOLUME: 50%");
        let Overlay::Text(scale) = &wide[6] else {
            panic!("expected wide scale item");
        };
        assert_eq!(scale.text, "  SCALE: 3x");
        assert_eq!(scale.x, 159);
        let Overlay::Text(widescreen) = &wide[7] else {
            panic!("expected wide widescreen item");
        };
        assert_eq!(widescreen.text, "  WIDESCREEN: ON");
        assert_eq!(widescreen.x, 144);
        let Overlay::Text(back) = &wide[8] else {
            panic!("expected wide back item");
        };
        assert_eq!(back.text, "  BACK");
        let Overlay::Text(hint) = &wide[9] else {
            panic!("expected wide hint");
        };
        assert_eq!(hint.x, 126);

        let low = settings_menu_overlays(256, 224, &SettingsMenu::new(), false, true, 0, 4, 0, false);
        let Overlay::Text(low_scale) = &low[6] else {
            panic!("expected clamped low scale item");
        };
        assert_eq!(low_scale.text, "  SCALE: 1x");
        let high = settings_menu_overlays(256, 224, &SettingsMenu::new(), false, true, 0, 4, 99, false);
        let Overlay::Text(high_scale) = &high[6] else {
            panic!("expected clamped high scale item");
        };
        assert_eq!(high_scale.text, "  SCALE: 4x");
    }

    #[test]
    fn settings_menu_cycles_map_overlay_hud_text_and_back() {
        let mut menu = SettingsMenu::new();
        assert_eq!(menu.selected(), SettingsMenuItem::MapOverlay);
        menu.next();
        assert_eq!(menu.selected(), SettingsMenuItem::HudText);
        menu.next();
        assert_eq!(menu.selected(), SettingsMenuItem::SaveSlot);
        menu.next();
        assert_eq!(menu.selected(), SettingsMenuItem::Volume);
        menu.next();
        assert_eq!(menu.selected(), SettingsMenuItem::Scale);
        menu.next();
        assert_eq!(menu.selected(), SettingsMenuItem::Widescreen);
        menu.next();
        assert_eq!(menu.selected(), SettingsMenuItem::Back);
        menu.next();
        assert_eq!(menu.selected(), SettingsMenuItem::MapOverlay);
        menu.previous();
        assert_eq!(menu.selected(), SettingsMenuItem::Back);
        menu.previous();
        assert_eq!(menu.selected(), SettingsMenuItem::Widescreen);
        menu.previous();
        assert_eq!(menu.selected(), SettingsMenuItem::Scale);
        menu.previous();
        assert_eq!(menu.selected(), SettingsMenuItem::Volume);
        menu.previous();
        assert_eq!(menu.selected(), SettingsMenuItem::SaveSlot);
        menu.previous();
        assert_eq!(menu.selected(), SettingsMenuItem::HudText);
        menu.previous();
        assert_eq!(menu.selected(), SettingsMenuItem::MapOverlay);
    }

    #[test]
    fn area_banner_overlay_uses_area_name_and_expires_after_its_frames() {
        let mut banner = AreaBanner::new("Norfair".to_owned());
        let overlays = area_banner_overlays(&banner);
        assert_eq!(
            overlays,
            vec![Overlay::Text(TextOverlay {
                x: 8,
                y: 48,
                text: "Norfair".to_owned(),
                color: rgb([255, 255, 255]),
                scale: 1,
            })]
        );
        let Overlay::Text(text) = &overlays[0] else {
            panic!("expected banner text overlay");
        };
        assert!(text.y + 8 >= 52, "区域名横幅不得覆盖 NES HUD（framebuffer 24..51）");
        for _ in 0..AREA_BANNER_FRAMES {
            banner.tick();
        }
        assert!(!banner.active());
        assert!(area_banner_overlays(&banner).is_empty());
    }

    fn modern_projection() -> ModernMapProjection {
        ModernMapProjection {
            area: AreaId::from_raw(0),
            area_name: "Brinstar".to_owned(),
            rooms: vec![
                ModernMapRoom {
                    cells: vec![MapCell::new(1, 1)],
                    explored: true,
                    hidden: false,
                    kind: game_core::MapRoomKind::Start,
                    current: false,
                    marker: Some(MapCell::new(1, 1)),
                },
                ModernMapRoom {
                    cells: vec![MapCell::new(1, 2)],
                    explored: true,
                    hidden: true,
                    kind: game_core::MapRoomKind::Item,
                    current: false,
                    marker: Some(MapCell::new(1, 2)),
                },
                ModernMapRoom {
                    cells: vec![MapCell::new(3, 1)],
                    explored: false,
                    hidden: true,
                    kind: game_core::MapRoomKind::Item,
                    current: false,
                    marker: Some(MapCell::new(3, 1)),
                },
                ModernMapRoom {
                    cells: vec![MapCell::new(2, 1)],
                    explored: false,
                    hidden: false,
                    kind: game_core::MapRoomKind::Normal,
                    current: true,
                    marker: None,
                },
            ],
            current: Some(MapCell::new(2, 1)),
            energy_tanks: 2,
            missile_tanks: 1,
            abilities: game_core::AbilitySet::MISSILES,
        }
    }

    #[test]
    fn modern_minimap_uses_16px_three_states_and_hides_unexplored_hidden_rooms() {
        let projection = modern_projection();
        let overlays = modern_minimap_overlays(256, &projection);
        let cell_color = |x: i32, y: i32| {
            overlays.iter().find_map(|overlay| match overlay {
                Overlay::Rect(rect) if rect.x == x && rect.y == y && rect.width == 16 && rect.height == 16 => {
                    Some([rect.color.r, rect.color.g, rect.color.b])
                }
                _ => None,
            })
        };
        // 3×3 窗口以 (2,1) 为中心：x=1..=3, y=0..=2；origin=(204,18)。
        assert_eq!(cell_color(204, 34), Some([72, 132, 232]), "已探索普通房应画 16px 蓝格");
        assert_eq!(cell_color(204, 50), Some([68, 190, 104]), "已探索隐藏房应画 16px 绿格");
        assert_eq!(cell_color(220, 34), Some([255, 224, 64]), "当前房应画黄色");
        assert_eq!(cell_color(236, 34), None, "未探索隐藏房不应显示");
        assert!(
            !overlays.iter().any(|overlay| matches!(overlay, Overlay::Text(text)
                if text.text == "I" && text.x == 242 && text.y == 38)),
            "未探索隐藏房不得泄漏道具标记"
        );
        assert!(
            overlays.iter().any(|overlay| matches!(overlay, Overlay::Text(text)
                if text.text == "I" && text.x == 210 && text.y == 54)),
            "已探索隐藏房应显示道具标记"
        );
        assert!(
            overlays.iter().any(|overlay| matches!(overlay, Overlay::Text(text)
                if text.text == "BRINSTAR")),
            "HUD 应显示区域名"
        );
        assert!(
            overlays.iter().any(|overlay| matches!(overlay, Overlay::Text(text)
                if text.text == "S" && text.x == 210 && text.y == 38)),
            "HUD 应显示起始房标记"
        );
    }

    #[test]
    fn modern_minimap_real_start_room_is_current_yellow_and_marked_at_start() {
        crate::ensure_test_content_pack();
        let pack = game_core::content::installed_content_pack().expect("test content pack");
        let projection = game_core::project_modern_map(
            &pack,
            &game_core::Progress::new(),
            AreaId::from_raw(0),
            Some(MapCell::new(3, 14)),
        )
        .expect("projection");
        let start = projection.room_at(MapCell::new(3, 14)).expect("start room");
        assert_eq!(start.kind, game_core::MapRoomKind::Start);
        assert!(start.current);
        assert!(
            !start.hidden,
            "the start room must not be treated as a hidden item room"
        );
        assert_eq!(start.marker_cell(), Some(MapCell::new(3, 14)));
        let overlays = modern_minimap_overlays(256, &projection);
        for x in [204, 220, 236] {
            assert!(
                overlays.iter().any(|overlay| matches!(overlay, Overlay::Rect(rect)
                    if rect.x == x && rect.y == 34 && [rect.color.r, rect.color.g, rect.color.b] == [255, 224, 64])),
                "every visible cell of the current Start room must be yellow, not hidden green"
            );
        }
        assert!(
            overlays.iter().any(|overlay| matches!(overlay, Overlay::Text(text)
                if text.text == "S" && text.x == 226 && text.y == 38)),
            "the S marker belongs on the actual Start room cell"
        );
    }

    #[test]
    fn modern_minimap_keeps_a_clipped_room_marker_visible() {
        let projection = ModernMapProjection {
            area: AreaId::from_raw(0),
            area_name: "Brinstar".to_owned(),
            rooms: vec![ModernMapRoom {
                cells: vec![MapCell::new(7, 18), MapCell::new(7, 19), MapCell::new(9, 19)],
                explored: true,
                hidden: false,
                kind: game_core::MapRoomKind::Elevator,
                current: true,
                marker: Some(MapCell::new(7, 18)),
            }],
            current: Some(MapCell::new(9, 19)),
            energy_tanks: 0,
            missile_tanks: 0,
            abilities: game_core::AbilitySet::empty(),
        };
        let overlays = modern_minimap_overlays(256, &projection);
        assert!(
            overlays.iter().any(|overlay| matches!(overlay, Overlay::Text(text)
                if text.text == "E" && text.x == 226 && text.y == 38)),
            "房间首格在 3×3 窗口外时，标记应落在窗口内的可见格"
        );
    }

    #[test]
    fn modern_pause_map_shows_area_items_and_special_room_legend() {
        let projection = modern_projection();
        let overlays = modern_pause_map_overlays(384, 224, &projection);
        assert!(
            overlays.iter().any(|overlay| matches!(overlay, Overlay::Text(text)
                if text.text.starts_with("BRINSTAR  ET 2  MT 1  AB 1/9"))),
            "暂停地图应显示区域名与已获容器/能力计数"
        );
        assert!(
            overlays.iter().any(|overlay| matches!(overlay, Overlay::Text(text)
                if text.text == "ITEMS MISSILE")),
            "暂停地图应列出已获道具"
        );
        assert!(
            overlays.iter().any(|overlay| matches!(overlay, Overlay::Text(text)
                if text.text.contains("S START") && text.text.contains("B BOSS"))),
            "暂停地图应保留特殊房图例"
        );
        assert!(
            overlays.iter().any(|overlay| matches!(overlay, Overlay::Rect(rect)
                if rect.width == 16 && rect.height == 16)),
            "暂停地图应使用 16px/格"
        );
        assert_eq!(
            overlays
                .iter()
                .filter(|overlay| matches!(overlay, Overlay::Text(text) if text.text == "I"))
                .count(),
            1,
            "暂停地图只显示已探索隐藏房的 I，不显示未探索隐藏房"
        );
    }
}
