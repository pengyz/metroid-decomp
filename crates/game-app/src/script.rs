//! 共享脚本/TAS 调度解析：P1+P2 双玩家键形（现代测试台/产品共用）。
//!
//! 帧号 1-based；窗口重叠按位或。不同时解析只供 legacy 宿主的房间/内存注入参数
//! （它们留在 legacy 宿主，不进入本层）。

use game_domain::ModernInput;
use game_platform::PadState;

/// 一段按键窗口（帧号 1-based，闭区间；`end = None` 表示到脚本结束）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KeyWindow {
    pub start: u64,
    pub end: Option<u64>,
    pub pad: PadState,
    pub pad2: PadState,
    /// 现代对角瞄准输入（Phase 1；`DIAG` token；不进入 `PadState`）。
    pub diagonal_aim: bool,
}

/// 整份脚本：按帧号取按键；窗口未覆盖的帧=无按键。
#[derive(Debug, Default, Clone)]
pub struct Script {
    windows: Vec<KeyWindow>,
    commands: Vec<(u64, u8)>,
    /// 原版慢帧（FCEUX 实测主循环体跨帧的 lag 帧）墙钟帧号：该帧回放不推进一 tick，
    /// 状态保持（`Sim::tick` 不调用），输入丢弃——由 `.sched` 的 `lag <frame>` 行给出。
    lags: Vec<u64>,
}

/// 录像复位命令：bit0 软复位、bit1 硬复位（上电）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ResetCommand {
    Soft,
    PowerOn,
}

/// `cmd` 位形掩码：bit0 软复位、bit1 硬复位（上电）。
const CMD_MASK: u8 = 3;
/// `cmd` 软复位位。
const CMD_SOFT_RESET: u8 = 1;
/// `cmd` 硬复位/上电位。
const CMD_POWER_ON: u8 = 2;

fn parse_command_fields(frame_text: Option<&str>, hex_text: Option<&str>, line_no: usize) -> Result<(u64, u8), String> {
    let frame_text = frame_text.ok_or_else(|| format!("第 {line_no} 行：cmd 缺帧号"))?;
    let frame: u64 = frame_text
        .parse()
        .map_err(|_| format!("第 {line_no} 行：帧号不是整数 {frame_text:?}"))?;
    if frame == 0 {
        return Err(format!("第 {line_no} 行：帧号从 1 开始（1-based）"));
    }
    let hex_text = hex_text.ok_or_else(|| format!("第 {line_no} 行：cmd 缺命令位"))?;
    let digits = hex_text.trim_start_matches("0x").trim_start_matches("0X");
    let bits =
        u8::from_str_radix(digits, 16).map_err(|_| format!("第 {line_no} 行：命令位不是 16 进制 {hex_text:?}"))?;
    if bits & !CMD_MASK != 0 {
        return Err(format!(
            "第 {line_no} 行：cmd 只支持 bit0(软复位)/bit1(硬复位)，收到 {hex_text:?}"
        ));
    }
    Ok((frame, bits))
}

/// 解析一行 `起始-结束 KEYS [KEYS2] [DIAG]`（第二手柄与 DIAG 可选，默认 NONE）。
pub fn parse_line(line: &str) -> Result<Option<KeyWindow>, String> {
    let line = line.trim();
    if line.is_empty() || line.starts_with('#') {
        return Ok(None);
    }
    let mut it = line.split_whitespace();
    let range = it.next().ok_or_else(|| format!("缺帧区间：{line:?}"))?;
    let raw_fields: Vec<&str> = it.collect();
    if raw_fields.len() > 3 {
        return Err(format!(
            "多余字段 {:?}（格式：`起始-结束 KEYS [KEYS2] [DIAG]`）",
            raw_fields[3]
        ));
    }
    let last_idx = raw_fields.len().saturating_sub(1);
    let mut diagonal_aim = false;
    let mut pad_fields: Vec<String> = Vec::new();
    for (idx, field) in raw_fields.iter().enumerate() {
        let parts: Vec<&str> = field.split('+').collect();
        let kept: Vec<&str> = parts
            .iter()
            .copied()
            .filter(|part| !part.eq_ignore_ascii_case("DIAG"))
            .collect();
        let had_diag = kept.len() != parts.len();
        if had_diag {
            // DIAG 只允许出现在最后一个字段（独立 `DIAG` 或 `KEYS+DIAG`）；
            // 否则会被静默当成 P1/P2 与 DIAG 重排，格式 `KEYS [KEYS2] [DIAG]` 必须固定列位。
            if idx != last_idx {
                return Err(format!(
                    "DIAG 必须位于行尾：{field:?}（格式：`起始-结束 KEYS [KEYS2] [DIAG]`）"
                ));
            }
            diagonal_aim = true;
        }
        if !kept.is_empty() {
            pad_fields.push(kept.join("+"));
        }
    }
    if pad_fields.len() > 2 {
        return Err(format!(
            "多余字段 {:?}（格式：`起始-结束 KEYS [KEYS2] [DIAG]`）",
            raw_fields[2]
        ));
    }
    let keys = pad_fields.first().map(String::as_str).unwrap_or("NONE");
    let keys2 = pad_fields.get(1).map(String::as_str).unwrap_or("NONE");
    let (a, b) = range
        .split_once('-')
        .ok_or_else(|| format!("帧区间要写成 `起始-结束`：{range:?}"))?;
    let start: u64 = a.parse().map_err(|_| format!("起始帧不是整数：{a:?}"))?;
    if start == 0 {
        return Err("帧号从 1 开始（1-based）".into());
    }
    let end = if b.trim().is_empty() {
        None
    } else {
        let e: u64 = b.parse().map_err(|_| format!("结束帧不是整数：{b:?}"))?;
        if e < start {
            return Err(format!("结束帧 {e} 小于起始帧 {start}"));
        }
        Some(e)
    };
    Ok(Some(KeyWindow {
        start,
        end,
        pad: parse_keys(keys)?,
        pad2: parse_keys(keys2)?,
        diagonal_aim,
    }))
}

/// `RIGHT+A` → PadState（大小写不敏感；`NONE`/`-` = 空）。
pub fn parse_keys(spec: &str) -> Result<PadState, String> {
    let mut p = PadState::default();
    if spec.eq_ignore_ascii_case("NONE") || spec == "-" {
        return Ok(p);
    }
    for k in spec.split('+') {
        if k.is_empty() {
            return Err(format!("按键段为空：{spec:?}"));
        }
        let k = k.to_ascii_uppercase();
        p = match k.as_str() {
            "A" => p.with(PadState::A, true),
            "B" => p.with(PadState::B, true),
            "SELECT" => p.with(PadState::SELECT, true),
            "START" => p.with(PadState::START, true),
            "UP" => p.with(PadState::UP, true),
            "DOWN" => p.with(PadState::DOWN, true),
            "LEFT" => p.with(PadState::LEFT, true),
            "RIGHT" => p.with(PadState::RIGHT, true),
            other => {
                return Err(format!(
                    "未知按键 {other:?}（可用 A/B/SELECT/START/UP/DOWN/LEFT/RIGHT）"
                ))
            }
        };
    }
    Ok(p)
}

/// TAS 调度表（`.sched`）→ `Script` + frames。
///
/// 支持 `name <n>`、`frames <n>`、`joy <frame> <hex>`、`joy1 <frame> <hex>`、
/// `joy2 <frame> <hex>`（第二玩家）、`cmd <frame> <hex>`（bit0 软复位/bit1 硬复位）、
/// `lag <frame>`（原版慢帧：回放该墙钟帧不推进 tick）。
/// 解析失败带行号，不静默丢帧。
pub fn parse_tas_sched(text: &str) -> Result<(Script, u64), String> {
    let mut windows = Vec::new();
    let mut commands = Vec::new();
    let mut lags = Vec::new();
    let mut frames: u64 = 0;
    for (i, line) in text.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let mut it = line.split_whitespace();
        match it.next() {
            Some("name") => {
                if it.next().is_none() {
                    return Err(format!("第 {} 行：name 缺名字", i + 1));
                }
            }
            Some("frames") => {
                let n = it.next().ok_or_else(|| format!("第 {} 行：frames 缺数值", i + 1))?;
                frames = n
                    .parse()
                    .map_err(|_| format!("第 {} 行：frames 不是整数 {n:?}", i + 1))?;
            }
            Some(k @ ("joy" | "joy1" | "joy2")) => {
                let f = it.next().ok_or_else(|| format!("第 {} 行：{k} 缺帧号", i + 1))?;
                let frame: u64 = f.parse().map_err(|_| format!("第 {} 行：帧号不是整数 {f:?}", i + 1))?;
                if frame == 0 {
                    return Err(format!("第 {} 行：帧号从 1 开始（1-based）", i + 1));
                }
                let hex = it.next().ok_or_else(|| format!("第 {} 行：{k} 缺键位", i + 1))?;
                let digits = hex.trim_start_matches("0x").trim_start_matches("0X");
                let bits =
                    u8::from_str_radix(digits, 16).map_err(|_| format!("第 {} 行：键位不是 16 进制 {hex:?}", i + 1))?;
                if let Some(rest) = it.next() {
                    return Err(format!("第 {} 行：多余字段 {rest:?}", i + 1));
                }
                let (pad, pad2) = if k == "joy2" {
                    (PadState::default(), PadState { bits })
                } else {
                    (PadState { bits }, PadState::default())
                };
                windows.push(KeyWindow {
                    start: frame,
                    end: Some(frame),
                    pad,
                    pad2,
                    diagonal_aim: false,
                });
            }
            Some("cmd") => {
                let (frame, bits) = parse_command_fields(it.next(), it.next(), i + 1)?;
                if let Some(rest) = it.next() {
                    return Err(format!("第 {} 行：多余字段 {rest:?}", i + 1));
                }
                commands.push((frame, bits));
            }
            Some("lag") => {
                let f = it.next().ok_or_else(|| format!("第 {} 行：lag 缺帧号", i + 1))?;
                let frame: u64 = f.parse().map_err(|_| format!("第 {} 行：帧号不是整数 {f:?}", i + 1))?;
                if frame == 0 {
                    return Err(format!("第 {} 行：帧号从 1 开始（1-based）", i + 1));
                }
                if let Some(rest) = it.next() {
                    return Err(format!("第 {} 行：多余字段 {rest:?}", i + 1));
                }
                lags.push(frame);
            }
            Some(other) => return Err(format!("第 {} 行：未识别的调度指令 {other:?}", i + 1)),
            None => {}
        }
    }
    if frames == 0 {
        frames = windows
            .iter()
            .map(|w| w.start)
            .chain(commands.iter().map(|(f, _)| *f))
            .max()
            .unwrap_or(0);
    }
    lags.sort_unstable();
    lags.dedup();
    Ok((
        Script {
            windows,
            commands,
            lags,
        },
        frames,
    ))
}

impl Script {
    pub fn parse(text: &str) -> Result<Self, String> {
        let mut windows = Vec::new();
        let mut commands = Vec::new();
        for (i, line) in text.lines().enumerate() {
            let trimmed = line.trim();
            if let Some(rest) = trimmed.strip_prefix("cmd") {
                if rest.is_empty() || rest.chars().next().map_or(false, |c| c.is_whitespace()) {
                    let mut it = rest.split_whitespace();
                    let (frame, bits) = parse_command_fields(it.next(), it.next(), i + 1)?;
                    if let Some(extra) = it.next() {
                        return Err(format!("第 {} 行：多余字段 {extra:?}", i + 1));
                    }
                    commands.push((frame, bits));
                    continue;
                }
            }
            if let Some(w) = parse_line(line).map_err(|e| format!("第 {} 行：{e}", i + 1))? {
                windows.push(w);
            }
        }
        Ok(Self {
            windows,
            commands,
            lags: Vec::new(),
        })
    }

    /// 取 P1 按键（多窗口按位或）。
    pub fn pad_at(&self, frame: u64) -> PadState {
        self.pads_at(frame).0
    }

    /// 取 P2 按键（多窗口按位或）。
    pub fn pad2_at(&self, frame: u64) -> PadState {
        self.pads_at(frame).1
    }

    /// 取 `(P1, P2)` 按键；帧号 1-based。
    pub fn pads_at(&self, frame: u64) -> (PadState, PadState) {
        let mut p1 = PadState::default();
        let mut p2 = PadState::default();
        for w in &self.windows {
            let in_start = frame >= w.start;
            let in_end = w.end.map_or(true, |e| frame <= e);
            if in_start && in_end {
                p1.bits |= w.pad.bits;
                p2.bits |= w.pad2.bits;
            }
        }
        (p1, p2)
    }

    /// 取某一帧的现代输入（Phase 1；`DIAG` token 映射为 `ModernInput.diagonal_aim`）。
    pub fn modern_input_at(&self, frame: u64) -> ModernInput {
        let mut diagonal_aim = false;
        for w in &self.windows {
            let in_start = frame >= w.start;
            let in_end = w.end.map_or(true, |e| frame <= e);
            if in_start && in_end && w.diagonal_aim {
                diagonal_aim = true;
            }
        }
        ModernInput { diagonal_aim }
    }

    pub fn windows(&self) -> &[KeyWindow] {
        &self.windows
    }

    /// 取某一帧的原始命令位（多行按位或；0=无命令）。
    pub fn command_at(&self, frame: u64) -> u8 {
        self.commands
            .iter()
            .filter(|(f, _)| *f == frame)
            .fold(0, |acc, (_, bits)| acc | *bits)
    }

    /// 取某一帧的复位语义（硬复位优先于软复位）。
    pub fn reset_at(&self, frame: u64) -> Option<ResetCommand> {
        let bits = self.command_at(frame);
        if bits & CMD_POWER_ON != 0 {
            Some(ResetCommand::PowerOn)
        } else if bits & CMD_SOFT_RESET != 0 {
            Some(ResetCommand::Soft)
        } else {
            None
        }
    }

    pub fn commands(&self) -> &[(u64, u8)] {
        &self.commands
    }

    /// 原版慢帧（lag）墙钟帧号（升序）。
    pub fn lags(&self) -> &[u64] {
        &self.lags
    }

    /// 该帧是否为原版慢帧（回放不推进 tick）。
    pub fn is_lag(&self, frame: u64) -> bool {
        self.lags.binary_search(&frame).is_ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sched_retains_command_frames_and_buttons() {
        let text = "name demo\nframes 3\njoy 1 80\njoy2 2 01\ncmd 1 01\ncmd 3 02\n";
        let (script, frames) = parse_tas_sched(text).unwrap();
        assert_eq!(frames, 3);
        assert_eq!(script.pad_at(1).bits, PadState::A);
        assert_eq!(script.pad2_at(2).bits, PadState::RIGHT);
        assert_eq!(script.command_at(1), CMD_SOFT_RESET);
        assert_eq!(script.reset_at(1), Some(ResetCommand::Soft));
        assert_eq!(script.reset_at(3), Some(ResetCommand::PowerOn));
        assert_eq!(script.reset_at(2), None);
    }

    #[test]
    fn plain_script_accepts_cmd_line() {
        let script = Script::parse("1-2 START\ncmd 5 01\n").unwrap();
        assert_eq!(script.pad_at(2).bits, PadState::START);
        assert_eq!(script.reset_at(5), Some(ResetCommand::Soft));
    }

    #[test]
    fn sched_parses_lag_frames() {
        let text = "name demo\nframes 10\njoy 1858 01\nlag 1858\nlag 2135\nlag 2137\n";
        let (script, frames) = parse_tas_sched(text).unwrap();
        assert_eq!(frames, 10);
        assert_eq!(script.lags(), &[1858, 2135, 2137]);
        assert!(script.is_lag(1858));
        assert!(script.is_lag(2137));
        assert!(!script.is_lag(1859));
        assert!(!script.is_lag(0));
        // 普通脚本无 lag 行 = 空集
        let plain = Script::parse("1-2 START\n").unwrap();
        assert!(plain.lags().is_empty());
        assert!(parse_tas_sched("frames 1\nlag\n").is_err());
        assert!(parse_tas_sched("frames 1\nlag 0\n").is_err());
        assert!(parse_tas_sched("frames 1\nlag 1 extra\n").is_err());
    }

    #[test]
    fn invalid_command_lines_are_rejected() {
        assert!(parse_tas_sched("frames 1\ncmd 1\n").is_err());
        assert!(parse_tas_sched("frames 1\ncmd 1 04\n").is_err());
        assert!(Script::parse("cmd 0 01\n").is_err());
    }

    #[test]
    fn script_diag_token_maps_to_modern_input_not_pad() {
        let window = parse_line("10-20 RIGHT+DIAG").unwrap().unwrap();
        assert_ne!(window.pad.bits & PadState::RIGHT, 0);
        assert!(window.diagonal_aim);
        assert_eq!(window.pad.bits, PadState::RIGHT);
        assert!(parse_keys("DIAG").is_err());
        assert!(parse_line("1-5 DIAG").unwrap().unwrap().pad.bits == 0);
        assert!(parse_line("1-5 RIGHT A EXTRA DIAG").is_err());
        let trailing = parse_line("1-5 RIGHT NONE DIAG").unwrap().unwrap();
        assert_eq!(trailing.pad.bits, PadState::RIGHT);
        assert_eq!(trailing.pad2.bits, 0);
        assert!(trailing.diagonal_aim);
        let after_down = parse_line("1-5 DOWN DIAG").unwrap().unwrap();
        assert_eq!(after_down.pad.bits, PadState::DOWN);
        assert_eq!(after_down.pad2.bits, 0);
        assert!(after_down.diagonal_aim);
        assert!(parse_line("1-5 DIAG DOWN").is_err());
        assert!(parse_line("1-5 RIGHT+DIAG NONE").is_err());
    }

    #[test]
    fn script_modern_input_at_covers_window() {
        let script = Script::parse("1-5 DIAG\n6-10 NONE\n").unwrap();
        assert!(script.modern_input_at(1).diagonal_aim);
        assert!(script.modern_input_at(5).diagonal_aim);
        assert!(!script.modern_input_at(6).diagonal_aim);
        assert!(!script.modern_input_at(0).diagonal_aim);
    }
}
