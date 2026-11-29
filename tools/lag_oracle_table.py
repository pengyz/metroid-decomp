#!/usr/bin/env python3
"""lag 帧表 oracle 生成器（#201）。

把 emu（Mesen）侧 cputrace 的**主循环体入口执行计数**整理成逐帧 lag 表，
再生成 Rust 侧可编译的常量模块与 JSON 侧车（同源、可复现、逐字节稳定）。

用法（两步分离，trace 采集与表生成各管一段）：

    # ① 采 trace（场景 DSL：cputrace C0D3 + cputrace_window 1 N）
    python3 tools/scenario_run.py run <scenario.txt>
    # ② 由 trace 生成表（只读 trace，不改 trace）
    python3 tools/lag_oracle_table.py --from-cputrace <name>.cputrace.log \
        --frames 120540 --out-json tools/lag_oracle/lag-frames.json \
        --out-rs crates/game-core/src/frame/lag_oracle_table.rs \
        --movie movies/lordtom-metroid-100p.inputlog

判据（本工具唯一实现，Rust 侧不重复判定）：

  frame f 记为 lag ⇔ 该帧内 `pc == $C0D3`（主循环体入口）出现次数 == 0。

`f` 字段取 Mesen cputrace 行的 `f=`（`scenario_capture.lua:382-395` 写入口），
与 `tools/tas_replay_diff.py` 的 rust 腿帧号同锚；不用 `hf=`（硬件帧，错位）。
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
F_RE = re.compile(r"\bf=(\d+)\b")
PC_RE = re.compile(r"\bpc=([0-9A-F]{4})\b")


def parse_cputrace(path: Path) -> dict[int, int]:
    """返回 {frame: C0D3 执行次数}。只看 `pc=C0D3` 的执行回调行。"""
    hits: dict[int, int] = {}
    with path.open("r", encoding="utf-8", errors="replace") as f:
        for line in f:
            if "pc=" not in line:
                continue
            mpc = PC_RE.search(line)
            if not mpc or mpc.group(1) != C0D3:
                continue
            mf = F_RE.search(line)
            if not mf:
                continue
            fr = int(mf.group(1))
            hits[fr] = hits.get(fr, 0) + 1
    return hits


def lag_frames(hits: dict[int, int], frames: int) -> list[int]:
    """[1, frames] 内没有 C0D3 执行的帧。缺 trace 覆盖的尾部不臆测：返回 ≤ max(hits)。"""
    if not hits:
        return []
    top = min(frames, max(hits))
    return [f for f in range(1, top + 1) if hits.get(f, 0) == 0]


def sha256(path: Path) -> str:
    h = hashlib.sha256()
    with path.open("rb") as f:
        for chunk in iter(lambda: f.read(1 << 20), b""):
            h.update(chunk)
    return h.hexdigest()


def render_rs(lag: list[int], *, movie_sha: str, trace_sha: str, frames: int,
              command: str) -> str:
    body = ",\n    ".join(", ".join(str(x) for x in lag[i:i + 12])
                           for i in range(0, len(lag), 12))
    return f"""//! 本文件由 `tools/lag_oracle_table.py` 生成，**禁止手改**（#201）。
//!
//! 来源（同源可复现）：
//! - movie: `movies/lordtom-metroid-100p.inputlog` sha256 `{movie_sha}`
//! - trace: Mesen cputrace（`cputrace C0D3`）sha256 `{trace_sha}`
//! - 生成命令: `{command}`
//! - 覆盖帧: 1..={frames}（trace 实际覆盖到 {max(lag) if lag else 0}）
//!
//! 判据：帧内没有 `pc == $C0D3`（主循环体入口）执行 ⇒ 该帧 lag。
//! Rust 侧只做查表，不在这里重算判定规则。

/// oracle lag 帧（升序）。`is_lag` 用二分查找。
pub(crate) const LAG_FRAMES: &[u32] = &[
    {body}
];

/// 本帧是否 oracle 记录的 lag 帧。
pub(crate) fn is_lag(frame: u32) -> bool {{
    LAG_FRAMES.binary_search(&frame).is_ok()
}}
"""


def main(argv: list[str]) -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--from-cputrace", required=True, type=Path)
    ap.add_argument("--frames", type=int, required=True)
    ap.add_argument("--movie", type=Path, required=True)
    ap.add_argument("--out-json", type=Path, required=True)
    ap.add_argument("--out-rs", type=Path, required=True)
    ap.add_argument("--expect-d", default="", help="逗号分隔的期望 lag 帧（#195 D 集校验）")
    args = ap.parse_args(argv)

    trace = args.from_cputrace
    if not trace.exists():
        print(f"trace 不存在: {trace}", file=sys.stderr)
        return 2
    hits = parse_cputrace(trace)
    lag = lag_frames(hits, args.frames)
    if not lag:
        print(f"未从 trace 解出任何 C0D3 行（{trace}）——先确认 cputrace C0D3 已注册", file=sys.stderr)
        return 3

    movie_sha = sha256(args.movie)
    trace_sha = sha256(trace)
    command = " ".join([sys.executable, "tools/lag_oracle_table.py",
                        "--from-cputrace", str(trace), "--frames", str(args.frames),
                        "--movie", str(args.movie), "--out-json", str(args.out_json),
                        "--out-rs", str(args.out_rs)])
    doc = {
        "schema": 1,
        "rule": "frame has zero exec at $C0D3",
        "movie": str(args.movie),
        "movie_sha256": movie_sha,
        "trace": str(trace),
        "trace_sha256": trace_sha,
        "frames": args.frames,
        "lag_frames": lag,
        "generator": "tools/lag_oracle_table.py",
        "command": command,
    }
    args.out_json.parent.mkdir(parents=True, exist_ok=True)
    args.out_json.write_text(json.dumps(doc, ensure_ascii=False, indent=2) + "\n",
                             encoding="utf-8")

    args.out_rs.parent.mkdir(parents=True, exist_ok=True)
    args.out_rs.write_text(render_rs(lag, movie_sha=movie_sha, trace_sha=trace_sha,
                                     frames=args.frames, command=command),
                           encoding="utf-8")

    print(f"lag 帧: {len(lag)}（覆盖 1..{max(lag)}）")
    print(f"  json: {args.out_json}")
    print(f"  rust: {args.out_rs}")

    if args.expect_d:
        expect = [int(x) for x in args.expect_d.split(",") if x.strip()]
        missing = [f for f in expect if f not in set(lag)]
        extra = [f for f in lag if f not in set(expect)][:20]
        print(f"D 集校验: 期望 {len(expect)} 帧，缺 {len(missing)}，多 {len(extra)}（前20）")
        if missing:
            print(f"  缺: {missing}")
        if extra:
            print(f"  多: {extra}")
        return 0 if not missing else 4
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
