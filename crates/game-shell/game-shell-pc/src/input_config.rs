//! 现代输入与界面配置：键位重绑定、界面开关与 JSON 持久化。
//!
//! 配置文件为版本化 JSON（`schema_version: 1` + `bindings` 表 + 可选 `settings` 表；
//! 旧配置缺少 `settings` 或缺少 settings 中某个字段时按默认值补全）；缺失文件时使用
//! 默认键位（NES 手柄形：X=A、Z=B、Enter=Start、RightShift=Select、方向键=方向、
//! F5=保存、F9=读取、M=地图切换、左 Shift/右 Alt=对角瞄准）与默认界面设置
//! （地图叠加开启、HUD 文本读数开启、存档槽 0、音量 4=100%、窗口缩放 2 倍、宽屏开启）。
//! 加载时校验 schema 版本、键名与重复绑定；`rebind`/设置修改后由调用方原子写回。
//! 配置文件属于设置（与存档目录分离），不含任何游戏进度。
//! 兼容性：`schema_version` 保持 1；新增的 `settings` 字段对旧版二进制的
//! `deny_unknown_fields` 不向前兼容（旧版会拒绝含 `settings` 的配置文件，无降级支持）。

use std::fs;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};

use game_platform::PadState;
use minifb::Key;
use serde::{Deserialize, Serialize};

/// 当前输入配置 schema 版本。
pub const INPUT_CONFIG_SCHEMA_VERSION: u32 = 1;

/// 配置中允许的存档槽数量（与 game-core::save::SAVE_SLOT_COUNT 保持一致；
/// game-shell-pc 不依赖 game-core，故在此独立声明并校验）。
pub const INPUT_CONFIG_SAVE_SLOT_COUNT: u8 = 3;
/// 音量档位数量（0=静音，4=100%；与 game-app 设置菜单的档位数保持一致）。
pub const INPUT_CONFIG_VOLUME_LEVELS: u8 = 5;
/// 显示缩放档位数（1..=4 倍；与 game-app 设置菜单的档位保持一致）。
pub const INPUT_CONFIG_SCALE_LEVELS: u8 = 4;

/// 输入配置根。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InputConfig {
    pub schema_version: u32,
    pub bindings: InputBindings,
    /// 界面开关（地图叠加/HUD 文本读数）；旧配置文件缺省时使用默认值。
    #[serde(default)]
    pub settings: UiSettings,
}

impl Default for InputConfig {
    fn default() -> Self {
        Self {
            schema_version: INPUT_CONFIG_SCHEMA_VERSION,
            bindings: InputBindings::default(),
            settings: UiSettings::default(),
        }
    }
}

/// 可持久化的界面开关。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct UiSettings {
    /// 启用实时小地图与暂停大地图叠加（现代默认开启）。
    pub map_overlay: bool,
    /// 启用左下角 HUD 文本读数（默认开启）。
    pub hud_text: bool,
    /// 暂停菜单 SAVE/LOAD 使用的存档槽（0..INPUT_CONFIG_SAVE_SLOT_COUNT，默认 0）。
    pub save_slot: u8,
    /// 音量档位（0..INPUT_CONFIG_VOLUME_LEVELS，默认 4 = 100%）。
    pub volume: u8,
    /// 窗口显示缩放（1..=INPUT_CONFIG_SCALE_LEVELS，默认 2 倍）。
    pub scale: u8,
    /// 宽屏可见视口开关（384×224；现代默认开启，关闭才使用 256×224）。
    pub widescreen: bool,
}

impl Default for UiSettings {
    fn default() -> Self {
        Self {
            map_overlay: true,
            hud_text: true,
            save_slot: 0,
            volume: 4,
            scale: 2,
            widescreen: true,
        }
    }
}

/// 可持久化的键位绑定（键名是字符串，加载/编译时校验为合法按键）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InputBindings {
    pub a: String,
    pub b: String,
    pub select: String,
    pub start: String,
    pub up: String,
    pub down: String,
    pub left: String,
    pub right: String,
    pub save: String,
    pub load: String,
    pub map_toggle: String,
    pub diagonal_aim_1: String,
    pub diagonal_aim_2: String,
}

impl Default for InputBindings {
    fn default() -> Self {
        Self {
            a: "X".into(),
            b: "Z".into(),
            select: "RightShift".into(),
            start: "Enter".into(),
            up: "Up".into(),
            down: "Down".into(),
            left: "Left".into(),
            right: "Right".into(),
            save: "F5".into(),
            load: "F9".into(),
            map_toggle: "M".into(),
            diagonal_aim_1: "LeftShift".into(),
            diagonal_aim_2: "RightAlt".into(),
        }
    }
}

/// 校验并编译后的键位表；每帧轮询直接用这里的 `Key`，不再查字符串。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CompiledInputBindings {
    pub a: Key,
    pub b: Key,
    pub select: Key,
    pub start: Key,
    pub up: Key,
    pub down: Key,
    pub left: Key,
    pub right: Key,
    pub save: Key,
    pub load: Key,
    pub map_toggle: Key,
    pub diagonal_aim_1: Key,
    pub diagonal_aim_2: Key,
}

impl CompiledInputBindings {
    /// 所有按键绑定的 (动作名, 绑定字符串, 键) 列表，用于校验与测试。
    pub fn entries<'a>(&'a self, config: &'a InputBindings) -> [(&'static str, &'a str, Key); 13] {
        [
            ("a", config.a.as_str(), self.a),
            ("b", config.b.as_str(), self.b),
            ("select", config.select.as_str(), self.select),
            ("start", config.start.as_str(), self.start),
            ("up", config.up.as_str(), self.up),
            ("down", config.down.as_str(), self.down),
            ("left", config.left.as_str(), self.left),
            ("right", config.right.as_str(), self.right),
            ("save", config.save.as_str(), self.save),
            ("load", config.load.as_str(), self.load),
            ("map_toggle", config.map_toggle.as_str(), self.map_toggle),
            ("diagonal_aim_1", config.diagonal_aim_1.as_str(), self.diagonal_aim_1),
            ("diagonal_aim_2", config.diagonal_aim_2.as_str(), self.diagonal_aim_2),
        ]
    }
}

impl InputConfig {
    /// 校验并编译键盘绑定：schema 版本、键名合法、无重复绑定。
    pub fn compile(&self) -> Result<CompiledInputBindings, String> {
        if self.schema_version != INPUT_CONFIG_SCHEMA_VERSION {
            return Err(format!(
                "不支持的输入配置 schema_version={}（期望 {}）",
                self.schema_version, INPUT_CONFIG_SCHEMA_VERSION
            ));
        }
        if self.settings.save_slot >= INPUT_CONFIG_SAVE_SLOT_COUNT {
            return Err(format!(
                "设置 save_slot={} 超出范围 0..={}",
                self.settings.save_slot,
                INPUT_CONFIG_SAVE_SLOT_COUNT - 1
            ));
        }
        if self.settings.volume >= INPUT_CONFIG_VOLUME_LEVELS {
            return Err(format!(
                "设置 volume={} 超出范围 0..={}",
                self.settings.volume,
                INPUT_CONFIG_VOLUME_LEVELS - 1
            ));
        }
        if self.settings.scale == 0 || self.settings.scale > INPUT_CONFIG_SCALE_LEVELS {
            return Err(format!(
                "设置 scale={} 超出范围 1..={}",
                self.settings.scale, INPUT_CONFIG_SCALE_LEVELS
            ));
        }
        let b = &self.bindings;
        let compiled = CompiledInputBindings {
            a: parse_key_name(&b.a)?,
            b: parse_key_name(&b.b)?,
            select: parse_key_name(&b.select)?,
            start: parse_key_name(&b.start)?,
            up: parse_key_name(&b.up)?,
            down: parse_key_name(&b.down)?,
            left: parse_key_name(&b.left)?,
            right: parse_key_name(&b.right)?,
            save: parse_key_name(&b.save)?,
            load: parse_key_name(&b.load)?,
            map_toggle: parse_key_name(&b.map_toggle)?,
            diagonal_aim_1: parse_key_name(&b.diagonal_aim_1)?,
            diagonal_aim_2: parse_key_name(&b.diagonal_aim_2)?,
        };
        let entries = compiled.entries(b);
        for (index, (action, name, key)) in entries.iter().enumerate() {
            for (other_action, other_name, other_key) in entries.iter().skip(index + 1) {
                if key == other_key {
                    return Err(format!(
                        "按键绑定冲突：{action}={name} 与 {other_action}={other_name} 指向同一个键"
                    ));
                }
            }
        }
        Ok(compiled)
    }

    /// 读取配置文件。文件不存在返回默认配置；读取/解析/校验失败返回明确错误。
    pub fn load_or_default(path: &Path) -> Result<Self, String> {
        let text = match fs::read_to_string(path) {
            Ok(text) => text,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Self::default()),
            Err(error) => return Err(format!("读取输入配置 {} 失败：{error}", path.display())),
        };
        let config: Self =
            serde_json::from_str(&text).map_err(|error| format!("解析输入配置 {} 失败：{error}", path.display()))?;
        config
            .compile()
            .map_err(|error| format!("输入配置 {} 无效：{error}", path.display()))?;
        Ok(config)
    }

    /// 原子保存配置：先写同目录临时文件，再 rename 覆盖目标。
    pub fn save_atomic(&self, path: &Path) -> Result<(), String> {
        self.compile()?;
        let text = serde_json::to_string_pretty(self).map_err(|error| format!("序列化输入配置失败：{error}"))?;
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                fs::create_dir_all(parent)
                    .map_err(|error| format!("创建配置目录 {} 失败：{error}", parent.display()))?;
            }
        }
        let file_name = path
            .file_name()
            .ok_or_else(|| format!("配置文件路径无效：{}", path.display()))?;
        static TMP_COUNTER: AtomicU64 = AtomicU64::new(0);
        let nonce = TMP_COUNTER.fetch_add(1, Ordering::Relaxed);
        let mut tmp_name = file_name.to_os_string();
        tmp_name.push(format!(".tmp.{}.{nonce}", std::process::id()));
        let tmp = path.with_file_name(tmp_name);
        if let Err(error) = fs::write(&tmp, text.as_bytes()) {
            let _ = fs::remove_file(&tmp);
            return Err(format!("写入临时输入配置 {} 失败：{error}", tmp.display()));
        }
        if let Err(error) = fs::rename(&tmp, path) {
            let _ = fs::remove_file(&tmp);
            return Err(format!("替换输入配置 {} 失败：{error}", path.display()));
        }
        Ok(())
    }

    /// 按动作名重绑定一个键；校验失败时不改变自身。
    pub fn rebind(&mut self, action: &str, key: &str) -> Result<(), String> {
        let key = key.trim();
        if key.is_empty() {
            return Err("键名不能为空".into());
        }
        parse_key_name(key)?;
        let mut next = self.clone();
        match action {
            "a" => next.bindings.a = key.into(),
            "b" => next.bindings.b = key.into(),
            "select" => next.bindings.select = key.into(),
            "start" => next.bindings.start = key.into(),
            "up" => next.bindings.up = key.into(),
            "down" => next.bindings.down = key.into(),
            "left" => next.bindings.left = key.into(),
            "right" => next.bindings.right = key.into(),
            "save" => next.bindings.save = key.into(),
            "load" => next.bindings.load = key.into(),
            "map_toggle" => next.bindings.map_toggle = key.into(),
            "diagonal_aim_1" => next.bindings.diagonal_aim_1 = key.into(),
            "diagonal_aim_2" => next.bindings.diagonal_aim_2 = key.into(),
            other => {
                return Err(format!(
                    "未知输入动作 {other}（可用：a, b, select, start, up, down, left, right, save, load, map_toggle, diagonal_aim_1, diagonal_aim_2）"
                ));
            }
        }
        next.compile()?;
        *self = next;
        Ok(())
    }
}

/// 将 minifb 按键状态映射为 NES 手柄位形（纯函数；键位来自编译后的绑定）。
pub fn pad_state_from_keys(bindings: &CompiledInputBindings, mut key_down: impl FnMut(Key) -> bool) -> PadState {
    let mut pad = PadState::default();
    for (key, button) in [
        (bindings.a, PadState::A),
        (bindings.b, PadState::B),
        (bindings.select, PadState::SELECT),
        (bindings.start, PadState::START),
        (bindings.up, PadState::UP),
        (bindings.down, PadState::DOWN),
        (bindings.left, PadState::LEFT),
        (bindings.right, PadState::RIGHT),
    ] {
        if key_down(key) {
            pad = pad.with(button, true);
        }
    }
    pad
}

/// 解析键名（大小写不敏感；字母/数字/功能键/方向键/常用修饰键与标点）。
pub fn parse_key_name(name: &str) -> Result<Key, String> {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return Err("键名不能为空".into());
    }
    if trimmed.eq_ignore_ascii_case("Escape") {
        return Err("Escape 为窗口退出保留键，不能绑定到输入动作".into());
    }
    if trimmed.eq_ignore_ascii_case("F12") {
        return Err("F12 为截图保留键，不能绑定到输入动作".into());
    }
    KEY_NAMES
        .iter()
        .find(|(candidate, _)| candidate.eq_ignore_ascii_case(trimmed))
        .map(|(_, key)| *key)
        .ok_or_else(|| {
            format!(
                "未知键名 {trimmed:?}（支持 A-Z、0-9、F1-F11、方向键、Enter/Space/Tab/Backspace/Delete/Insert/Home/End/PageUp/PageDown、修饰键与常见标点；Escape 为窗口退出保留键，F12 为截图保留键）"
            )
        })
}

impl std::fmt::Display for InputConfig {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "InputConfig(schema_version={}, bindings={:?}, settings={:?})",
            self.schema_version, self.bindings, self.settings
        )
    }
}

/// 支持的键名表（名称 → minifb Key）。
const KEY_NAMES: &[(&str, Key)] = &[
    ("0", Key::Key0),
    ("1", Key::Key1),
    ("2", Key::Key2),
    ("3", Key::Key3),
    ("4", Key::Key4),
    ("5", Key::Key5),
    ("6", Key::Key6),
    ("7", Key::Key7),
    ("8", Key::Key8),
    ("9", Key::Key9),
    ("A", Key::A),
    ("B", Key::B),
    ("C", Key::C),
    ("D", Key::D),
    ("E", Key::E),
    ("F", Key::F),
    ("G", Key::G),
    ("H", Key::H),
    ("I", Key::I),
    ("J", Key::J),
    ("K", Key::K),
    ("L", Key::L),
    ("M", Key::M),
    ("N", Key::N),
    ("O", Key::O),
    ("P", Key::P),
    ("Q", Key::Q),
    ("R", Key::R),
    ("S", Key::S),
    ("T", Key::T),
    ("U", Key::U),
    ("V", Key::V),
    ("W", Key::W),
    ("X", Key::X),
    ("Y", Key::Y),
    ("Z", Key::Z),
    ("F1", Key::F1),
    ("F2", Key::F2),
    ("F3", Key::F3),
    ("F4", Key::F4),
    ("F5", Key::F5),
    ("F6", Key::F6),
    ("F7", Key::F7),
    ("F8", Key::F8),
    ("F9", Key::F9),
    ("F10", Key::F10),
    ("F11", Key::F11),
    ("Up", Key::Up),
    ("Down", Key::Down),
    ("Left", Key::Left),
    ("Right", Key::Right),
    ("Enter", Key::Enter),
    ("Space", Key::Space),
    ("Tab", Key::Tab),
    ("Backspace", Key::Backspace),
    ("Delete", Key::Delete),
    ("Insert", Key::Insert),
    ("Home", Key::Home),
    ("End", Key::End),
    ("PageUp", Key::PageUp),
    ("PageDown", Key::PageDown),
    ("Pause", Key::Pause),
    ("CapsLock", Key::CapsLock),
    ("NumLock", Key::NumLock),
    ("ScrollLock", Key::ScrollLock),
    ("LeftShift", Key::LeftShift),
    ("RightShift", Key::RightShift),
    ("LeftCtrl", Key::LeftCtrl),
    ("RightCtrl", Key::RightCtrl),
    ("LeftAlt", Key::LeftAlt),
    ("RightAlt", Key::RightAlt),
    ("Menu", Key::Menu),
    ("Apostrophe", Key::Apostrophe),
    ("Backquote", Key::Backquote),
    ("Backslash", Key::Backslash),
    ("Comma", Key::Comma),
    ("Equal", Key::Equal),
    ("LeftBracket", Key::LeftBracket),
    ("Minus", Key::Minus),
    ("Period", Key::Period),
    ("RightBracket", Key::RightBracket),
    ("Semicolon", Key::Semicolon),
    ("Slash", Key::Slash),
    ("NumPad0", Key::NumPad0),
    ("NumPad1", Key::NumPad1),
    ("NumPad2", Key::NumPad2),
    ("NumPad3", Key::NumPad3),
    ("NumPad4", Key::NumPad4),
    ("NumPad5", Key::NumPad5),
    ("NumPad6", Key::NumPad6),
    ("NumPad7", Key::NumPad7),
    ("NumPad8", Key::NumPad8),
    ("NumPad9", Key::NumPad9),
    ("NumPadDot", Key::NumPadDot),
    ("NumPadSlash", Key::NumPadSlash),
    ("NumPadAsterisk", Key::NumPadAsterisk),
    ("NumPadMinus", Key::NumPadMinus),
    ("NumPadPlus", Key::NumPadPlus),
    ("NumPadEnter", Key::NumPadEnter),
];

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    fn temp_config_path(tag: &str) -> std::path::PathBuf {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        std::env::temp_dir().join(format!("metroid-input-config-{tag}-{}-{n}.json", std::process::id()))
    }

    fn cleanup(path: &Path) {
        let _ = fs::remove_file(path);
    }

    #[test]
    fn default_bindings_compile_to_nes_shape_keys() {
        let compiled = InputConfig::default().compile().expect("默认绑定必须合法");
        assert_eq!(compiled.a, Key::X);
        assert_eq!(compiled.b, Key::Z);
        assert_eq!(compiled.select, Key::RightShift);
        assert_eq!(compiled.start, Key::Enter);
        assert_eq!(compiled.up, Key::Up);
        assert_eq!(compiled.down, Key::Down);
        assert_eq!(compiled.left, Key::Left);
        assert_eq!(compiled.right, Key::Right);
        assert_eq!(compiled.save, Key::F5);
        assert_eq!(compiled.load, Key::F9);
        assert_eq!(compiled.map_toggle, Key::M);
        assert_eq!(compiled.diagonal_aim_1, Key::LeftShift);
        assert_eq!(compiled.diagonal_aim_2, Key::RightAlt);
    }

    #[test]
    fn pad_state_mapping_uses_compiled_bindings() {
        let compiled = InputConfig::default().compile().unwrap();
        let pad = pad_state_from_keys(&compiled, |key| matches!(key, Key::X | Key::Right));
        assert_eq!(pad.bits, PadState::A | PadState::RIGHT);
        let pad = pad_state_from_keys(&compiled, |key| {
            matches!(
                key,
                Key::Z | Key::Enter | Key::Up | Key::Down | Key::Left | Key::RightShift
            )
        });
        assert_eq!(
            pad.bits,
            PadState::B | PadState::START | PadState::UP | PadState::DOWN | PadState::LEFT | PadState::SELECT
        );
    }

    #[test]
    fn rebind_changes_mapping_and_rejects_invalid_or_conflicting_keys() {
        let mut config = InputConfig::default();
        config.rebind("a", "c").expect("重绑定到 C 应成功");
        let compiled = config.compile().unwrap();
        assert_eq!(compiled.a, Key::C);
        let pad = pad_state_from_keys(&compiled, |key| key == Key::C);
        assert_eq!(pad.bits, PadState::A);

        let err = config.rebind("b", "c").expect_err("重复按键应拒绝");
        assert!(err.contains("按键绑定冲突"), "错误应说明冲突: {err}");
        assert_eq!(config.bindings.b, "Z", "失败的重绑定不应改动配置");

        let err = config.rebind("a", "NOT_A_KEY").expect_err("未知键名应拒绝");
        assert!(err.contains("未知键名"), "错误应说明未知键名: {err}");
        let err = config.rebind("no_such_action", "Q").expect_err("未知动作应拒绝");
        assert!(err.contains("未知输入动作"), "错误应说明未知动作: {err}");
    }

    #[test]
    fn parse_key_names_supports_common_keys_and_is_case_insensitive() {
        assert_eq!(parse_key_name("x").unwrap(), Key::X);
        assert_eq!(parse_key_name("X").unwrap(), Key::X);
        assert_eq!(parse_key_name("0").unwrap(), Key::Key0);
        assert_eq!(parse_key_name("f5").unwrap(), Key::F5);
        assert_eq!(parse_key_name("LeftShift").unwrap(), Key::LeftShift);
        assert_eq!(parse_key_name("Space").unwrap(), Key::Space);
        assert_eq!(parse_key_name("NumPadEnter").unwrap(), Key::NumPadEnter);
        assert!(parse_key_name("NotAKey").is_err());
        assert!(parse_key_name(" ").is_err());
    }

    #[test]
    fn config_round_trips_json_and_missing_file_uses_defaults() {
        let path = temp_config_path("roundtrip");
        let missing = path.with_extension("json.missing");
        assert_eq!(InputConfig::load_or_default(&missing).unwrap(), InputConfig::default());

        let mut config = InputConfig::default();
        config.rebind("start", "Q").unwrap();
        config.rebind("save", "S").unwrap();
        config.save_atomic(&path).unwrap();
        let loaded = InputConfig::load_or_default(&path).unwrap();
        assert_eq!(loaded, config);
        assert!(!path.with_extension(format!("json.tmp.{}", std::process::id())).exists());
        cleanup(&path);
    }

    #[test]
    fn settings_defaults_legacy_config_and_roundtrip_are_supported() {
        let config = InputConfig::default();
        assert!(config.settings.map_overlay, "现代默认地图叠加应开启");
        assert!(config.settings.hud_text, "默认 HUD 文本应开启");
        assert_eq!(config.settings.save_slot, 0, "默认存档槽应为 0");
        assert_eq!(config.settings.volume, 4, "默认音量应为 4（100%）");
        assert_eq!(config.settings.scale, 2, "默认窗口缩放应为 2 倍");
        assert!(config.settings.widescreen, "现代默认宽屏应开启");

        let mut legacy = serde_json::to_value(InputConfig::default()).unwrap();
        legacy.as_object_mut().unwrap().remove("settings");
        let loaded: InputConfig = serde_json::from_value(legacy).unwrap();
        assert_eq!(
            loaded.settings,
            UiSettings::default(),
            "旧配置缺少 settings 应使用默认值"
        );

        let mut partial = serde_json::to_value(InputConfig::default()).unwrap();
        partial["settings"] = serde_json::json!({ "map_overlay": true });
        let loaded: InputConfig = serde_json::from_value(partial).unwrap();
        assert!(loaded.settings.map_overlay);
        assert!(loaded.settings.hud_text, "settings 缺 hud_text 字段应回落到默认值 true");
        assert_eq!(
            loaded.settings.save_slot, 0,
            "settings 缺 save_slot 字段应回落到默认值 0"
        );
        assert_eq!(loaded.settings.volume, 4, "settings 缺 volume 字段应回落到默认值 4");
        assert_eq!(loaded.settings.scale, 2, "settings 缺 scale 字段应回落到默认值 2");
        assert!(
            loaded.settings.widescreen,
            "settings 缺 widescreen 字段应回落到现代默认值 true"
        );

        let path = temp_config_path("settings");
        let mut config = InputConfig::default();
        config.settings.map_overlay = true;
        config.settings.hud_text = false;
        config.settings.save_slot = 2;
        config.settings.volume = 1;
        config.settings.scale = 3;
        config.settings.widescreen = true;
        config.save_atomic(&path).unwrap();
        let loaded = InputConfig::load_or_default(&path).unwrap();
        assert_eq!(loaded.settings, config.settings);
        cleanup(&path);
    }

    #[test]
    fn config_rejects_unknown_fields_bad_schema_unknown_key_and_duplicates() {
        let unknown_field = r#"{
            "schema_version": 1,
            "bindings": {
                "a": "X", "b": "Z", "select": "RightShift", "start": "Enter",
                "up": "Up", "down": "Down", "left": "Left", "right": "Right",
                "save": "F5", "load": "F9", "map_toggle": "M",
                "diagonal_aim_1": "LeftShift", "diagonal_aim_2": "RightAlt",
                "extra": "Q"
            }
        }"#;
        assert!(serde_json::from_str::<InputConfig>(unknown_field).is_err());

        let mut bad_schema = InputConfig::default();
        bad_schema.schema_version = 2;
        assert!(bad_schema.compile().unwrap_err().contains("schema_version"));

        let mut bad_slot = InputConfig::default();
        bad_slot.settings.save_slot = 3;
        assert!(bad_slot.compile().unwrap_err().contains("save_slot"));

        let mut bad_volume = InputConfig::default();
        bad_volume.settings.volume = 5;
        assert!(bad_volume.compile().unwrap_err().contains("volume"));
        let mut bad_scale = InputConfig::default();
        bad_scale.settings.scale = 0;
        assert!(bad_scale.compile().unwrap_err().contains("scale"));
        bad_scale.settings.scale = 5;
        assert!(bad_scale.compile().unwrap_err().contains("scale"));

        let mut bad_key = InputConfig::default();
        bad_key.bindings.a = "NOPE".into();
        assert!(bad_key.compile().unwrap_err().contains("未知键名"));

        let mut duplicate = InputConfig::default();
        duplicate.bindings.b = "X".into();
        assert!(duplicate.compile().unwrap_err().contains("按键绑定冲突"));
    }

    #[test]
    fn escape_is_reserved_for_window_exit_and_rejected() {
        assert!(parse_key_name("Escape").unwrap_err().contains("退出保留键"));
        let mut config = InputConfig::default();
        let err = config.rebind("start", "Escape").expect_err("Escape 不能绑定");
        assert!(err.contains("退出保留键"), "错误应说明保留键: {err}");
        assert_eq!(config.bindings.start, "Enter", "失败的重绑定不改动配置");
    }

    #[test]
    fn f12_is_reserved_for_screenshot_and_rejected() {
        assert!(parse_key_name("F12").unwrap_err().contains("截图保留键"));
        assert!(parse_key_name("f12").is_err());
        let mut config = InputConfig::default();
        let err = config.rebind("start", "F12").expect_err("F12 不能绑定");
        assert!(err.contains("截图保留键"), "错误应说明保留键: {err}");
        assert_eq!(config.bindings.start, "Enter", "失败的重绑定不改动配置");
    }

    #[test]
    fn load_or_default_rejects_semantically_invalid_files() {
        let dir = std::env::temp_dir().join(format!("metroid-input-bad-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let write = |name: &str, body: &str| {
            let path = dir.join(name);
            fs::write(&path, body).unwrap();
            path
        };
        let bad_schema = write(
            "schema.json",
            &r#"{"schema_version":2,"bindings":{"a":"X","b":"Z","select":"RightShift","start":"Enter","up":"Up","down":"Down","left":"Left","right":"Right","save":"F5","load":"F9","map_toggle":"M","diagonal_aim_1":"LeftShift","diagonal_aim_2":"RightAlt"}}"#,
        );
        assert!(InputConfig::load_or_default(&bad_schema)
            .unwrap_err()
            .contains("schema_version"));
        let unknown_key = write(
            "key.json",
            &r#"{"schema_version":1,"bindings":{"a":"NOPE","b":"Z","select":"RightShift","start":"Enter","up":"Up","down":"Down","left":"Left","right":"Right","save":"F5","load":"F9","map_toggle":"M","diagonal_aim_1":"LeftShift","diagonal_aim_2":"RightAlt"}}"#,
        );
        assert!(InputConfig::load_or_default(&unknown_key)
            .unwrap_err()
            .contains("未知键名"));
        let duplicate = write(
            "dup.json",
            &r#"{"schema_version":1,"bindings":{"a":"X","b":"X","select":"RightShift","start":"Enter","up":"Up","down":"Down","left":"Left","right":"Right","save":"F5","load":"F9","map_toggle":"M","diagonal_aim_1":"LeftShift","diagonal_aim_2":"RightAlt"}}"#,
        );
        assert!(InputConfig::load_or_default(&duplicate)
            .unwrap_err()
            .contains("按键绑定冲突"));
        let bad_volume = write(
            "volume.json",
            &r#"{"schema_version":1,"bindings":{"a":"X","b":"Z","select":"RightShift","start":"Enter","up":"Up","down":"Down","left":"Left","right":"Right","save":"F5","load":"F9","map_toggle":"M","diagonal_aim_1":"LeftShift","diagonal_aim_2":"RightAlt"},"settings":{"volume":5}}"#,
        );
        assert!(InputConfig::load_or_default(&bad_volume)
            .unwrap_err()
            .contains("volume=5"));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn atomic_save_replaces_existing_config_and_persists_rebind() {
        let path = temp_config_path("atomic");
        let mut config = InputConfig::default();
        config.save_atomic(&path).unwrap();
        config.rebind("map_toggle", "Tab").unwrap();
        config.save_atomic(&path).unwrap();
        let loaded = InputConfig::load_or_default(&path).unwrap();
        assert_eq!(loaded.bindings.map_toggle, "Tab");
        cleanup(&path);
    }
}
