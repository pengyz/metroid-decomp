//! 本文件由 `tools/lag_oracle_table.py` 生成，**禁止手改**（#201/#205）。
//!
//! 来源（同源可复现）：
//! - movie: `movies/lordtom-metroid-100p.inputlog` sha256 `094de4afdc1eff604002bbb144d40f36918833b3c211ed67f0f0b75c231b68b8`
//! - trace: Mesen cputrace（`cputrace C0D3` + `cputrace C0C9`）sha256 `2021404837c3bf52036836040ef0a9d5446b8043b910981be4aad9f4d31a4b3d`
//! - 生成命令: `/usr/bin/python3 tools/lag_oracle_table.py --from-cputrace analysis/traces/lag206-full.cputrace.log --frames 120540 --movie movies/lordtom-metroid-100p.inputlog --out-json tools/lag_oracle/lag-frames-full-gameplay.json --out-rs crates/game-core/src/frame/lag_oracle_table.rs --only gameplay`
//! - 覆盖: 窗口 trace（tick 1..=120540 内共 107 帧）；kind=`gameplay/emit=apply`
//!
//! 【#285】`LAG_PLANS` 为 e/d 计划（来源 `docs/findings/tas-round25.md` §2），生成器补 e/d 输出前手工维护。
//! 判据（#203/#205 `docs/spec/lag-dset-audit.md`）：按 cputrace `hf` 分组，
//! `hf` 组内 `C0D3` 次数 == 0 且 `C0C9` 次数 > 0 ⇒ lag；tick = hf+1。
//! boot/gameplay 以 `tick < 21` 拆分（GameMode 首次为 0 在 f21）。
//! Rust 侧只做查表，不重算判定规则。

/// oracle lag 帧（升序）。`is_lag` 用二分查找。
pub(crate) const LAG_FRAMES: &[u32] = &[
    27,
    483,
    674,
    948,
    1137,
    1310,
    1574,
    1860,
    1904,
    1928,
    2138,
    2166,
    2348,
    4520,
    4833,
    4840,
    5055,
    5064,
    5267,
    5272,
    5435,
    22452,
    22460,
    22911,
    23083,
    24919,
    24924,
    25087,
    45742,
    45750,
    46203,
    46447,
    47991,
    47996,
    48159,
    64586,
    64594,
    65045,
    65513,
    66003,
    66008,
    66171,
    68937,
    68945,
    69397,
    71379,
    72991,
    73737,
    74281,
    75240,
    77271,
    77278,
    77286,
    77294,
    77932,
    78028,
    78035,
    78043,
    78051,
    78511,
    78758,
    79811,
    79816,
    79979,
    91035,
    91043,
    91679,
    91792,
    91799,
    91808,
    91816,
    92272,
    92444,
    94118,
    94452,
    94457,
    94620,
    97498,
    97506,
    97956,
    98258,
    98924,
    98929,
    99092,
    100477,
    100485,
    100938,
    101363,
    101846,
    101851,
    102014,
    105810,
    105818,
    106456,
    106815,
    107663,
    108001,
    108422,
    108427,
    108590,
    113298,
    113306,
    113756,
    113952,
    114984,
    114989,
    115152
];

/// 表是否已启用（表非空）。空表时保持 #199 模型判定原行为。
pub(crate) const ACTIVE: bool = !LAG_FRAMES.is_empty();

/// 编译进二进制的窗口表（供壳层/命令行核对传入 sidecar 是否与本构建一致）。
pub fn frames() -> &'static [u32] {
    LAG_FRAMES
}

/// 只解析 sidecar 文本里的 `lag_frames` 数组（不校验 sha；sha 期望值由调用方给）。
/// 供壳层/`rust_screenshot` 的命令行入口使用：纯函数、无 I/O。
pub fn sidecar_frames(text: &str) -> Result<Vec<u32>, TableError> {
    let arr = find_array(text, "lag_frames").ok_or(TableError::MissingFrames)?;
    let mut out: Vec<u32> = Vec::new();
    for tok in arr.split(',') {
        let tok = tok.trim();
        if tok.is_empty() {
            continue;
        }
        match tok.parse::<u32>() {
            Ok(v) => out.push(v),
            Err(_) => return Err(TableError::BadFrame(tok.to_string())),
        }
    }
    if out.windows(2).any(|w| w[0] >= w[1]) {
        return Err(TableError::NotSorted);
    }
    Ok(out)
}

/// 本帧是否 oracle 记录的 lag 帧。
pub(crate) fn is_lag(frame: u32) -> bool {
    is_lag_in(LAG_FRAMES, frame)
}

/// 查表（二分；`table` 必须升序）——测试可注入合成表。
pub(crate) fn is_lag_in(table: &[u32], frame: u32) -> bool {
    table.binary_search(&frame).is_ok()
}


/// 【#285】lag 拍的 e/d 相位计划：`e_start` 是停拍首拍、`d_frame` 是延迟恢复拍。
/// 由 emu 帧表（`$0400-$04FF` 整页）机械判定：e 段内页面逐拍不变、d 拍相对前一拍变化。
/// 覆盖 36/107 个 lag 帧（其余 lag 帧的页面在 emu 侧无静止窗，见 findings §2），
/// 未覆盖的帧由 `gate_step` 退回 #201 的整帧跳过。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct LagPlan {
    pub e_start: u32,
    pub d_frame: u32,
}

/// 覆盖到的 lag 帧计划（升序，按 `e_start`）。
pub(crate) const LAG_PLANS: &[LagPlan] = &[
    LagPlan { e_start: 483, d_frame: 485 },
    LagPlan { e_start: 674, d_frame: 676 },
    LagPlan { e_start: 1137, d_frame: 1139 },
    LagPlan { e_start: 1574, d_frame: 1576 },
    LagPlan { e_start: 1860, d_frame: 1862 },
    LagPlan { e_start: 1902, d_frame: 1904 },
    LagPlan { e_start: 1928, d_frame: 1930 },
    LagPlan { e_start: 2138, d_frame: 2140 },
    LagPlan { e_start: 2166, d_frame: 2168 },
    LagPlan { e_start: 2348, d_frame: 2350 },
    LagPlan { e_start: 4833, d_frame: 4835 },
    LagPlan { e_start: 4840, d_frame: 4842 },
    LagPlan { e_start: 5055, d_frame: 5057 },
    LagPlan { e_start: 5064, d_frame: 5066 },
    LagPlan { e_start: 22911, d_frame: 22913 },
    LagPlan { e_start: 46203, d_frame: 46205 },
    LagPlan { e_start: 65045, d_frame: 65047 },
    LagPlan { e_start: 69397, d_frame: 69399 },
    LagPlan { e_start: 71379, d_frame: 71381 },
    LagPlan { e_start: 73737, d_frame: 73739 },
    LagPlan { e_start: 74281, d_frame: 74283 },
    LagPlan { e_start: 75240, d_frame: 75242 },
    LagPlan { e_start: 77932, d_frame: 77934 },
    LagPlan { e_start: 78511, d_frame: 78513 },
    LagPlan { e_start: 78758, d_frame: 78760 },
    LagPlan { e_start: 91679, d_frame: 91681 },
    LagPlan { e_start: 92272, d_frame: 92274 },
    LagPlan { e_start: 94118, d_frame: 94120 },
    LagPlan { e_start: 97956, d_frame: 97958 },
    LagPlan { e_start: 100938, d_frame: 100940 },
    LagPlan { e_start: 101363, d_frame: 101365 },
    LagPlan { e_start: 106456, d_frame: 106458 },
    LagPlan { e_start: 106815, d_frame: 106817 },
    LagPlan { e_start: 107663, d_frame: 107665 },
    LagPlan { e_start: 108001, d_frame: 108003 },
    LagPlan { e_start: 113756, d_frame: 113758 },
];

/// 查询本帧是否有 e/d 计划。
pub(crate) fn plan_for(frame: u32) -> Option<LagPlan> {
    LAG_PLANS.iter().copied().find(|p| p.e_start == frame || p.d_frame == frame)
}

/// 单步推进跳过门：返回（本帧是否跳过主循环体，下一帧剩余 e 拍数）。
///
/// 语义（规格 `docs/spec/span-phase-model.md` §0）：
/// - `hit=true` 且计划 `d_frame==frame`：本帧是 d 拍 ⇒ 不跳、不再续 e；
/// - `hit=true` 且计划从本帧起 e：跳，剩余 `d-e_start-1` 拍；
/// - 表外帧：`prev_left>0` ⇒ 仍在 e 段内，继续跳并减一；
/// - 都没有 ⇒ 不跳。
pub(crate) fn gate_step(frame: u32, prev_left: u8, hit: bool, plan: Option<LagPlan>) -> (bool, u8) {
    if hit {
        if let Some(p) = plan {
            if p.d_frame == frame {
                return (false, 0);
            }
            let left = p.d_frame.saturating_sub(frame).saturating_sub(1);
            return (true, left.min(u8::MAX as u32) as u8);
        }
        return (true, prev_left);
    }
    if prev_left > 0 {
        return (true, prev_left - 1);
    }
    (false, 0)
}

#[cfg(test)]
mod plans {
    use super::*;

    /// 计划表对四个规格窗口逐字段核对（e 首拍/d 拍），并验证 e 段至少 1 拍、d>e。
    #[test]
    fn lag_plans_match_spec_windows() {
        for (e, d) in [(483u32, 485u32), (1860, 1862), (1902, 1904), (1928, 1930)] {
            let p = LAG_PLANS.iter().find(|p| p.e_start == e).expect("缺计划");
            assert_eq!(p.d_frame, d, "e_start {e}");
        }
        for p in LAG_PLANS {
            assert!(p.d_frame > p.e_start, "d 必须晚于 e_start: {p:?}");
        }
    }

    /// 门序：e 首拍跳、e 续拍跳、d 拍跑；d 首拍命中不跳（f1902 形态）。
    #[test]
    fn gate_step_spans_e_window_and_releases_on_d() {
        let p = LagPlan { e_start: 100, d_frame: 102 };
        let (skip, left) = gate_step(100, 0, true, Some(p));
        assert!(skip);
        assert_eq!(left, 1);
        let (skip, left) = gate_step(101, left, false, None);
        assert!(skip);
        assert_eq!(left, 0);
        let (skip, _) = gate_step(102, left, false, None);
        assert!(!skip, "101 之后 e 已排空，102 必须跑世界");
        // d 首拍命中（规格 f1902）：1904 报 lag 但它是 d 拍，不跳。
        let p = LagPlan { e_start: 1902, d_frame: 1904 };
        let (skip, left) = gate_step(1904, 0, true, Some(p));
        assert!(!skip);
        assert_eq!(left, 0);
    }

    /// 无计划的 lag 帧退回整帧跳过（#201 语义），不产生续 e。
    #[test]
    fn gate_step_unknown_plan_keeps_single_frame_skip() {
        let (skip, left) = gate_step(7, 0, true, None);
        assert!(skip);
        assert_eq!(left, 0);
        let (skip, _) = gate_step(8, left, false, None);
        assert!(!skip);
    }
}

/// sidecar 表文件不合格（sha 不符/结构缺失/帧非法）——调用方必须 fail-loud。
#[derive(Debug, PartialEq, Eq)]
pub enum TableError {
    MissingMovieSha,
    MissingTraceSha,
    MovieShaMismatch,
    TraceShaMismatch,
    MissingFrames,
    BadFrame(String),
    NotSorted,
}

/// 校验 sidecar JSON 文本对**本构建期望的 movie/trace sha** 与帧表；返回帧表。
///
/// 「表文件与构建对不上就必须报错而不是静默跳过」的唯一实现（#201 卡面③）：
/// 只扫固定两键+数组，不引入 serde 依赖。
pub(crate) fn verify_table_text(text: &str, expected_movie_sha: &str,
                                expected_trace_sha: &str) -> Result<Vec<u32>, TableError> {
    let movie = find_str(text, "movie_sha256").ok_or(TableError::MissingMovieSha)?;
    let trace = find_str(text, "trace_sha256").ok_or(TableError::MissingTraceSha)?;
    if movie != expected_movie_sha {
        return Err(TableError::MovieShaMismatch);
    }
    if trace != expected_trace_sha {
        return Err(TableError::TraceShaMismatch);
    }
    let arr = find_array(text, "lag_frames").ok_or(TableError::MissingFrames)?;
    let mut out: Vec<u32> = Vec::new();
    for tok in arr.split(',') {
        let tok = tok.trim();
        if tok.is_empty() {
            continue;
        }
        match tok.parse::<u32>() {
            Ok(v) => out.push(v),
            Err(_) => return Err(TableError::BadFrame(tok.to_string())),
        }
    }
    if out.windows(2).any(|w| w[0] >= w[1]) {
        return Err(TableError::NotSorted);
    }
    Ok(out)
}

fn find_str<'a>(text: &'a str, key: &str) -> Option<&'a str> {
    let pat = format!("{q}{key}{q}", q = '"');
    let start = text.find(&pat)?;
    let after = &text[start + pat.len()..];
    let colon = after.find(':')?;
    let rest = after[colon + 1..].trim_start();
    let rest = rest.strip_prefix('"')?;
    let end = rest.find('"')?;
    Some(&rest[..end])
}

fn find_array<'a>(text: &'a str, key: &str) -> Option<&'a str> {
    let pat = format!("{q}{key}{q}", q = '"');
    let start = text.find(&pat)?;
    let after = &text[start + pat.len()..];
    let open = after.find('[')?;
    let close = after[open..].find(']')?;
    Some(&after[open + 1..open + close])
}
