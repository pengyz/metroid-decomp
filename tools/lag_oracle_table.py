#!/usr/bin/env python3
"""lag 帧表 oracle 生成器（#201）。

把 emu（Mesen）侧 cputrace 的**主循环体执行计数**整理成逐帧 lag 表，
再生成 Rust 侧可编译的常量模块与 JSON 侧车（同源、可复现、逐字节稳定）。

用法（两步分离，trace 采集与表生成各管一段）：

    # ① 采 trace（场景 DSL：cputrace C0D3 + cputrace C0C9）
    python3 tools/scenario_run.py run <scenario.txt>
    # ② 由 trace 生成表（只读 trace，不改 trace）
    python3 tools/lag_oracle_table.py --from-cputrace <name>.cputrace.log \
        --frames 5215 --movie movies/lordtom-metroid-100p.inputlog \
        --out-json tools/lag_oracle/lag-frames.json \
        --out-rs crates/game-core/src/frame/lag_oracle_table.rs

判据（本工具唯一实现，Rust 侧不重复判定；#203 `docs/spec/lag-dset-audit.md`）：

  按 cputrace 行的 `hf=`（harness 局部帧号）分组；
  `hf` 组内 `pc == $C0D3` 次数 == 0 且 `pc == $C0C9` 次数 > 0 ⇒ lag；
  输出 tick = hf + 1（与 Rust / TAS rust 腿帧号同锚）。

不使用 `f=`（Mesen frameCount，错位）；不做 boot 截断、不做经验偏移。
"""

from __future__ import annotations

import argparse
import hashlib
import json
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
C0D3 = "C0D3"
C0C9 = "C0C9"
HF_RE = re.compile(r"\bhf=(\d+)\b")
PC_RE = re.compile(r"\bpc=([0-9A-F]{4})\b")


def parse_cputrace(path: Path) -> dict[int, tuple[int, int]]:
    """返回 {hf: (C0D3 次数, C0C9 次数)}。

    只看 `pc=C0D3` / `pc=C0C9` 的执行回调行（#195 D 集判据两条件）。
    """
    hits: dict[int, list[int]] = {}
    with path.open("r", encoding="utf-8", errors="replace") as f:
        for line in f:
            if "pc=" not in line:
                continue
            mpc = PC_RE.search(line)
            if not mpc or mpc.group(1) not in (C0D3, C0C9):
                continue
            mh = HF_RE.search(line)
            if not mh:
                continue
            hf = int(mh.group(1))
            slot = hits.setdefault(hf, [0, 0])
            slot[0 if mpc.group(1) == C0D3 else 1] += 1
    return {hf: (v[0], v[1]) for hf, v in hits.items()}


def lag_ticks(hits: dict[int, tuple[int, int]]) -> list[int]:
    """lag tick = hf+1，其中 hf 组内 `C0D3==0 && C0C9>0`。"""
    return sorted(hf + 1 for hf, (c0d3, c0c9) in hits.items() if c0d3 == 0 and c0c9 > 0)


def sha256_file(path: Path) -> str:
    h = hashlib.sha256()
    with path.open("rb") as f:
        for chunk in iter(lambda: f.read(1 << 20), b""):
            h.update(chunk)
    return h.hexdigest()


def render_rs(ticks: list[int], *, movie_sha: str, trace_sha: str, frames: int,
              command: str) -> str:
    body = ",\n    ".join(str(t) for t in ticks)
    tpl = """//! 本文件由 `tools/lag_oracle_table.py` 生成，**禁止手改**（#201）。
//!
//! 来源（同源可复现）：
//! - movie: `movies/lordtom-metroid-100p.inputlog` sha256 `__MOVIE__`
//! - trace: Mesen cputrace（`cputrace C0D3` + `cputrace C0C9`）sha256 `__TRACE__`
//! - 生成命令: `__CMD__`
//! - 覆盖: 窗口 trace（tick 1..=__FRAMES__ 内共 __N__ 帧）
//!
//! 判据（#203 `docs/spec/lag-dset-audit.md`）：按 cputrace `hf` 分组，
//! `hf` 组内 `C0D3` 次数 == 0 且 `C0C9` 次数 > 0 ⇒ lag；tick = hf+1。
//! 不做 boot 截断、不做经验偏移。Rust 侧只做查表，不重算判定规则。

/// oracle lag 帧（升序）。`is_lag` 用二分查找。
pub(crate) const LAG_FRAMES: &[u32] = &[
    __BODY__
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
"""
    return (tpl.replace("__MOVIE__", movie_sha)
               .replace("__TRACE__", trace_sha)
               .replace("__CMD__", command)
               .replace("__FRAMES__", str(frames))
               .replace("__N__", str(len(ticks)))
               .replace("__BODY__", body))


def main() -> int:
    ap = argparse.ArgumentParser(description="生成 lag 帧表（hf+1 口径，#203）")
    ap.add_argument("--from-cputrace", required=True, type=Path, help="Mesen cputrace 日志")
    ap.add_argument("--frames", type=int, default=0, help="窗口覆盖上限（仅校验用，不参与判定）")
    ap.add_argument("--movie", type=Path, default=ROOT / "movies" / "lordtom-metroid-100p.inputlog",
                    help="对应影片（用于记录 sha256）")
    ap.add_argument("--out-json", required=True, type=Path)
    ap.add_argument("--out-rs", required=True, type=Path)
    ap.add_argument("--expect-d", default="", help="逗号分隔的期望 lag tick（D 集校验）")
    args = ap.parse_args()

    if not args.from_cputrace.exists():
        print(f"trace 不存在: {args.from_cputrace}", file=sys.stderr)
        return 1
    if not args.movie.exists():
        print(f"movie 不存在: {args.movie}", file=sys.stderr)
        return 1

    trace = args.from_cputrace
    movie_sha = sha256_file(args.movie)
    trace_sha = sha256_file(trace)
    hits = parse_cputrace(trace)
    ticks = lag_ticks(hits)
    if args.frames:
        over = [t for t in ticks if t > args.frames]
        if over:
            print(f"警告: {len(over)} 帧超出 --frames 窗口（前3: {over[:3]}）", file=sys.stderr)

    coverage = max(ticks) if ticks else 0
    command = " ".join([sys.executable, "tools/lag_oracle_table.py",
                        "--from-cputrace", str(trace), "--frames", str(args.frames),
                        "--movie", str(args.movie), "--out-json", str(args.out_json),
                        "--out-rs", str(args.out_rs)])

    payload = {
        "rule": "hf group: count(C0D3)==0 && count(C0C9)>0; tick = hf+1",
        "movie": str(args.movie.relative_to(ROOT) if args.movie.is_absolute() and args.movie.is_relative_to(ROOT) else args.movie),
        "movie_sha256": movie_sha,
        "trace": str(trace),
        "trace_sha256": trace_sha,
        "frames": args.frames,
        "lag_frames": ticks,
        "command": command,
    }
    args.out_json.parent.mkdir(parents=True, exist_ok=True)
    args.out_json.write_text(json.dumps(payload, ensure_ascii=False, indent=2) + "\n",
                             encoding="utf-8")
    args.out_rs.parent.mkdir(parents=True, exist_ok=True)
    args.out_rs.write_text(render_rs(ticks, movie_sha=movie_sha, trace_sha=trace_sha,
                                     frames=args.frames, command=command),
                           encoding="utf-8")

    hf_total = len(hits)
    print(f"hf 组: {hf_total}；lag tick: {len(ticks)}（覆盖 1..{coverage}）")
    print(f"  json: {args.out_json}")
    print(f"  rust: {args.out_rs}")
    if args.expect_d:
        expect = [int(x) for x in args.expect_d.split(",") if x.strip()]
        missing = sorted(set(expect) - set(ticks))
        extra = sorted(set(ticks) - set(expect))
        print(f"D 集校验: 缺 {len(missing)}，多 {len(extra)}")
        if missing:
            print(f"  缺: {missing[:20]}")
        if extra:
            print(f"  多: {extra[:20]}")
        if missing or extra:
            return 4
    return 0


if __name__ == "__main__":
    sys.exit(main())
