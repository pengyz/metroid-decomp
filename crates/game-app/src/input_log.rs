//! Deterministic headless input log (JSONL) for record/replay.
//!
//! Each line captures the exact per-frame input decision applied to a headless
//! session: reset command, lag frame, pad 1/2 button bits, and the modern
//! diagonal-aim flag. Replaying the log through the same `--frames` count
//! reproduces the same simulation state and rendered frames.

use std::fmt;

use serde::de::{MapAccess, Visitor};
use serde::Deserialize;
use serde_json::Value;

use crate::script::ResetCommand;

/// Reset kind recorded in an input log line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InputReset {
    /// Soft reset (`reset_soft`).
    Soft,
    /// Power-on reset (`reset_power_on`).
    PowerOn,
}

impl InputReset {
    /// Wire name used in JSONL.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Soft => "soft",
            Self::PowerOn => "power_on",
        }
    }

    /// Convert a script reset command into a log record reset kind.
    #[must_use]
    pub fn from_command(command: ResetCommand) -> Self {
        match command {
            ResetCommand::Soft => Self::Soft,
            ResetCommand::PowerOn => Self::PowerOn,
        }
    }

    /// Parse a wire name; returns `None` for unknown values.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "soft" => Some(Self::Soft),
            "power_on" => Some(Self::PowerOn),
            _ => None,
        }
    }
}

/// One headless frame input record.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InputRecord {
    /// 1-based frame number.
    pub frame: u64,
    /// Whether this frame was a lag frame (state holds, input discarded).
    pub lag: bool,
    /// Optional reset applied before this frame.
    pub reset: Option<InputReset>,
    /// Pad 1 button bits (`PadState::bits`).
    pub pad1: u8,
    /// Pad 2 button bits (`PadState::bits`).
    pub pad2: u8,
    /// Modern diagonal-aim held flag for this frame.
    pub diagonal_aim: bool,
}

impl InputRecord {
    /// Serialize to a single deterministic JSONL line (key order is fixed).
    #[must_use]
    pub fn to_json_line(&self) -> String {
        let reset = match self.reset {
            Some(InputReset::Soft) => "\"soft\"",
            Some(InputReset::PowerOn) => "\"power_on\"",
            None => "null",
        };
        format!(
            "{{\"frame\":{},\"lag\":{},\"reset\":{},\"pad1\":{},\"pad2\":{},\"diagonal_aim\":{}}}",
            self.frame, self.lag, reset, self.pad1, self.pad2, self.diagonal_aim
        )
    }
}

/// Top-level JSON object that rejects duplicate keys (serde_json::Value last-wins would hide them).
struct StrictObject;

impl<'de> Deserialize<'de> for StrictObject {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        struct ObjectVisitor;

        impl<'de> Visitor<'de> for ObjectVisitor {
            type Value = StrictObject;

            fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                formatter.write_str("a JSON object")
            }

            fn visit_map<A>(self, mut access: A) -> Result<Self::Value, A::Error>
            where
                A: MapAccess<'de>,
            {
                let mut keys = std::collections::HashSet::new();
                while let Some(key) = access.next_key::<String>()? {
                    if !keys.insert(key.clone()) {
                        return Err(serde::de::Error::custom(format!("重复字段 `{key}`")));
                    }
                    let _value = access.next_value::<Value>()?;
                }
                Ok(StrictObject)
            }
        }

        deserializer.deserialize_map(ObjectVisitor)
    }
}

fn parse_u8(value: &serde_json::Value, field: &str, line_no: usize) -> Result<u8, String> {
    match value.as_u64() {
        Some(n) if n <= u64::from(u8::MAX) => Ok(n as u8),
        _ => Err(format!("第 {line_no} 行：{field} 需要 0..=255 的整数")),
    }
}

/// Parse a JSONL input log. Lines must be contiguous from frame 1; blank
/// lines are ignored; an empty log is rejected.
pub fn parse_input_log(text: &str) -> Result<Vec<InputRecord>, String> {
    let mut records = Vec::new();
    for (line_index, raw) in text.lines().enumerate() {
        let line_no = line_index + 1;
        let line = raw.trim();
        if line.is_empty() {
            continue;
        }
        let value: serde_json::Value =
            serde_json::from_str(line).map_err(|error| format!("第 {line_no} 行：不是合法 JSON：{error}"))?;
        let Some(object) = value.as_object() else {
            return Err(format!("第 {line_no} 行：应为 JSON 对象"));
        };
        let expected_keys = ["frame", "lag", "reset", "pad1", "pad2", "diagonal_aim"];
        if object.len() != expected_keys.len() || !expected_keys.iter().all(|key| object.contains_key(*key)) {
            return Err(format!(
                "第 {line_no} 行：字段集合必须恰为 frame/lag/reset/pad1/pad2/diagonal_aim"
            ));
        }
        serde_json::from_str::<StrictObject>(line).map_err(|error| format!("第 {line_no} 行：{error}"))?;
        let frame = object["frame"]
            .as_u64()
            .ok_or_else(|| format!("第 {line_no} 行：frame 需要正整数"))?;
        let expected = records.len() as u64 + 1;
        if frame != expected {
            return Err(format!("第 {line_no} 行：帧号应为 {expected}，实际 {frame}"));
        }
        let lag = object["lag"]
            .as_bool()
            .ok_or_else(|| format!("第 {line_no} 行：lag 需要布尔值"))?;
        let reset = match &object["reset"] {
            serde_json::Value::Null => None,
            serde_json::Value::String(text) => Some(
                InputReset::parse(text)
                    .ok_or_else(|| format!("第 {line_no} 行：reset 只接受 \"soft\"、\"power_on\" 或 null"))?,
            ),
            _ => return Err(format!("第 {line_no} 行：reset 只接受 \"soft\"、\"power_on\" 或 null")),
        };
        let pad1 = parse_u8(&object["pad1"], "pad1", line_no)?;
        let pad2 = parse_u8(&object["pad2"], "pad2", line_no)?;
        let diagonal_aim = object["diagonal_aim"]
            .as_bool()
            .ok_or_else(|| format!("第 {line_no} 行：diagonal_aim 需要布尔值"))?;
        records.push(InputRecord {
            frame,
            lag,
            reset,
            pad1,
            pad2,
            diagonal_aim,
        });
    }
    if records.is_empty() {
        return Err("输入日志为空".to_string());
    }
    Ok(records)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn input_record_round_trips_through_jsonl() {
        let records = vec![
            InputRecord {
                frame: 1,
                lag: false,
                reset: None,
                pad1: 0,
                pad2: 0,
                diagonal_aim: false,
            },
            InputRecord {
                frame: 2,
                lag: false,
                reset: Some(InputReset::Soft),
                pad1: 8,
                pad2: 1,
                diagonal_aim: true,
            },
            InputRecord {
                frame: 3,
                lag: true,
                reset: Some(InputReset::PowerOn),
                pad1: 255,
                pad2: 128,
                diagonal_aim: false,
            },
        ];
        let text = records
            .iter()
            .map(InputRecord::to_json_line)
            .collect::<Vec<_>>()
            .join("\n");
        assert_eq!(parse_input_log(&text).unwrap(), records);
        assert_eq!(
            records[1].to_json_line(),
            "{\"frame\":2,\"lag\":false,\"reset\":\"soft\",\"pad1\":8,\"pad2\":1,\"diagonal_aim\":true}"
        );
    }

    #[test]
    fn input_log_rejects_non_sequential_frames() {
        let text = "{\"frame\":1,\"lag\":false,\"reset\":null,\"pad1\":0,\"pad2\":0,\"diagonal_aim\":false}\n{\"frame\":3,\"lag\":false,\"reset\":null,\"pad1\":0,\"pad2\":0,\"diagonal_aim\":false}\n";
        let error = parse_input_log(text).unwrap_err();
        assert!(error.contains("帧号应为 2"), "{error}");
    }

    #[test]
    fn input_log_rejects_invalid_pad_and_reset_values() {
        let bad_pad = "{\"frame\":1,\"lag\":false,\"reset\":null,\"pad1\":256,\"pad2\":0,\"diagonal_aim\":false}\n";
        assert!(parse_input_log(bad_pad).unwrap_err().contains("pad1"));
        let bad_reset = "{\"frame\":1,\"lag\":false,\"reset\":\"warm\",\"pad1\":0,\"pad2\":0,\"diagonal_aim\":false}\n";
        assert!(parse_input_log(bad_reset).unwrap_err().contains("reset"));
    }

    #[test]
    fn input_log_rejects_missing_extra_and_non_object_lines() {
        let missing = "{\"frame\":1,\"lag\":false,\"reset\":null,\"pad1\":0,\"pad2\":0}\n";
        assert!(parse_input_log(missing).unwrap_err().contains("字段集合"));
        let extra = "{\"frame\":1,\"lag\":false,\"reset\":null,\"pad1\":0,\"pad2\":0,\"diagonal_aim\":false,\"x\":1}\n";
        assert!(parse_input_log(extra).unwrap_err().contains("字段集合"));
        assert!(parse_input_log("[1,2,3]\n").unwrap_err().contains("JSON 对象"));
    }

    #[test]
    fn input_log_rejects_duplicate_fields() {
        let duplicate_frame =
            "{\"frame\":1,\"lag\":false,\"reset\":null,\"pad1\":0,\"pad2\":0,\"diagonal_aim\":false,\"frame\":1}\n";
        let error = parse_input_log(duplicate_frame).unwrap_err();
        assert!(error.contains("重复字段"), "{error}");
        let duplicate_pad =
            "{\"frame\":1,\"lag\":false,\"reset\":null,\"pad1\":300,\"pad2\":0,\"diagonal_aim\":false,\"pad1\":1}\n";
        let error = parse_input_log(duplicate_pad).unwrap_err();
        assert!(error.contains("重复字段"), "{error}");
    }

    #[test]
    fn input_log_rejects_empty_or_non_json() {
        assert!(parse_input_log(" \n\n").unwrap_err().contains("输入日志为空"));
        let error = parse_input_log("not json\n").unwrap_err();
        assert!(error.contains("第 1 行") && error.contains("不是合法 JSON"), "{error}");
    }
}
