#!/usr/bin/env python3
"""对拍三件只读包装（#360）：把 L4 / TAS / 音频统一成 `parity` 子命令与 JSON 契约。

契约来源：`docs/design/parity-pipeline-contract.md`（#356）。

用法：
    python3 tools/parity.py audio [--kernel legacy|modern] --json-out /tmp/p-audio.json
    python3 tools/parity.py l4 --json-out /tmp/p-l4.json
    python3 tools/parity.py tas --frames 2400 --start 28 --json-out /tmp/p-tas.json
    python3 tools/parity.py all --json-out /tmp/p-all.json

退出码（与契约 §2 一致）：
    0  全绿或基线尚未建立（只输出观测值）
    1  同一口径下的回归（低于基线/非确定/断言失败）
    2  输入缺失或口径漂移（工件缺、report 不完整、start 不是 28）

本工具**只读**：不写 `data/status/baselines/`、不写 `data/status/parity_baseline.json`、
不改任何门禁；基线只在存在时读取。
"""
from __future__ import annotations

import argparse
import json
import pathlib
import subprocess
import sys
import tempfile

ROOT = pathlib.Path(__file__).resolve().parent.parent
BASELINE = ROOT / "data/status/parity_baseline.json"
L4_JUDGE = ROOT / "tools/l4_fceux_judge.py"
TAS_REPLAY = ROOT / "tools/tas_replay_diff.py"
AUDIO_GATE = ROOT / "tools/audio_gate.sh"


def load_baseline() -> dict | None:
    if not BASELINE.exists():
        return None
    try:
        return json.loads(BASELINE.read_text(encoding="utf-8"))
    except Exception as exc:  # noqa: BLE001 - 基线坏 = 口径漂移
        raise SystemExit(f"parity: 基线不可解析：{exc}")


def emit(payload: dict, json_out: str | None) -> None:
    text = json.dumps(payload, ensure_ascii=False, indent=2)
    print(text)
    if json_out:
        pathlib.Path(json_out).parent.mkdir(parents=True, exist_ok=True)
        pathlib.Path(json_out).write_text(text + "\n", encoding="utf-8")


def run_l4(json_out: str | None) -> dict:
    with tempfile.TemporaryDirectory(prefix="parity-l4-") as td:
        out = pathlib.Path(td) / "l4.json"
        proc = subprocess.run(
            [sys.executable, str(L4_JUDGE), "--out", str(out)],
            cwd=ROOT, capture_output=True, text=True, timeout=1800,
        )
        if proc.returncode != 0 or not out.exists():
            return {"schema": 1, "tool": "l4", "rc": 2,
                    "error": f"l4_fceux_judge 失败 rc={proc.returncode}",
                    "stderr_tail": proc.stderr.strip().splitlines()[-5:]}
        data = json.loads(out.read_text())
    summary = data.get("summary") or {}
    rows = data.get("rows") or []
    cells_sum = sum(len(r.get("cells") or []) for r in rows)
    consistent = cells_sum == summary.get("cells")
    base = load_baseline()
    rc = 0
    detail = {"baseline": "absent" if base is None else "present"}
    if base is not None:
        b = base.get("l4") or {}
        fail = []
        if summary.get("match", -1) < b.get("match_min", 10**9):
            fail.append("match<match_min")
        if summary.get("blocked", 10**9) > b.get("blocked_max", -1):
            fail.append("blocked>blocked_max")
        if summary.get("cells") != b.get("cells"):
            fail.append("cells changed")
        rc = 1 if fail else 0
        detail["fail"] = fail
    if not consistent:
        rc = 2
        detail["self_check"] = {"cells_sum": cells_sum, "summary_cells": summary.get("cells"), "consistent": False}
    return {"schema": 1, "tool": "l4", "rc": rc, "judge": data.get("judge"),
            "summary": summary, "rows": len(rows), "detail": detail}


def run_tas(args: argparse.Namespace, json_out: str | None) -> dict:
    if getattr(args, "axis", "frames") == "updates":
        if not getattr(args, "updates_json", None):
            return {"schema": 1, "tool": "tas", "rc": 2,
                    "error": "updates 轴需要 --updates-json（fceux_updates 产物）"}
        if not getattr(args, "rust", None) or not getattr(args, "emu", None):
            return {"schema": 1, "tool": "tas", "rc": 2,
                    "error": "updates 轴需要 --rust/--emu（含状态页的 jsonl）"}
        proc = subprocess.run(
            [sys.executable, str(ROOT / "tools/fceux_updates.py"), "compare",
             "--updates", str(args.updates_json), "--rust", str(args.rust), "--emu", str(args.emu)],
            cwd=ROOT, capture_output=True, text=True, timeout=1800)
        if proc.returncode not in (0, 2):
            return {"schema": 1, "tool": "tas", "rc": 2,
                    "error": f"fceux_updates compare 失败 rc={proc.returncode}",
                    "stderr_tail": proc.stderr.strip().splitlines()[-5:]}
        try:
            data = json.loads(proc.stdout)
        except Exception:  # noqa: BLE001
            return {"schema": 1, "tool": "tas", "rc": 2, "error": "compare 输出非 JSON"}
        return data
    if args.start != 28:
        return {"schema": 1, "tool": "tas", "rc": 2,
                "error": f"start={args.start} 不是契约要求的 28（首分歧不可比）"}
    with tempfile.TemporaryDirectory(prefix="parity-tas-") as td:
        outdir = pathlib.Path(td)
        proc = subprocess.run(
            [sys.executable, str(TAS_REPLAY), "replay",
             "--inputlog", str(args.inputlog), "--frames", str(args.frames),
             "--out", str(outdir), "--allow-rust-missing", "--start", str(args.start)],
            cwd=ROOT, capture_output=True, text=True, timeout=1800,
        )
        report = outdir / "report.json"
        if proc.returncode != 0 or not report.exists():
            return {"schema": 1, "tool": "tas", "rc": 2,
                    "error": f"tas_replay_diff 失败 rc={proc.returncode}",
                    "stderr_tail": proc.stderr.strip().splitlines()[-5:]}
        data = json.loads(report.read_text())
    compare = data.get("compare") or {}
    coverage = data.get("coverage") or {}
    fd = compare.get("first_divergence")
    missing = coverage.get("rust_missing") or []
    deterministic = data.get("deterministic")
    base = load_baseline()
    rc = 0
    detail = {"baseline": "absent" if base is None else "present"}
    if deterministic is not True:
        rc = 1
        detail["fail"] = ["non-deterministic"]
    if base is not None:
        b = base.get("tas2400") or {}
        fails = []
        if fd is None or fd.get("frame", -1) < b.get("first_divergence_frame_min", 10**9):
            fails.append("first_divergence earlier")
        bset = set(b.get("rust_missing_max_set") or [])
        extra = sorted(set(missing) - bset)
        if extra:
            fails.append(f"new rust_missing: {extra[:5]}")
        rc = max(rc, 1 if fails else 0)
        detail["fail"] = fails
    return {"schema": 1, "tool": "tas", "rc": rc, "start": args.start,
            "frames": args.frames, "compare": compare, "coverage": coverage,
            "deterministic": deterministic, "detail": detail}


def run_audio(json_out: str | None, kernel: str = "legacy") -> dict:
    with tempfile.TemporaryDirectory(prefix="parity-audio-") as td:
        out = pathlib.Path(td) / "audio.json"
        argv = ["bash", str(AUDIO_GATE), "--json-out", str(out)]
        if kernel != "legacy":
            argv += ["--kernel", kernel]
        proc = subprocess.run(
            argv,
            cwd=ROOT, capture_output=True, text=True, timeout=600,
        )
        if not out.exists():
            return {"schema": 1, "tool": "audio", "rc": 2,
                    "error": f"audio_gate 失败 rc={proc.returncode}",
                    "stderr_tail": proc.stderr.strip().splitlines()[-5:]}
        data = json.loads(out.read_text())
    asserts = data.get("asserts") or []
    ok = data.get("pass") is True and all(a.get("pass") for a in asserts)
    rc = 0 if ok else 1
    base = load_baseline()
    detail = {"baseline": "absent" if base is None else "present"}
    if base is not None:
        want = (base.get("audio") or {}).get("asserts") or []
        got = [a.get("id") for a in asserts]
        if sorted(want) != sorted(got):
            rc = 1
            detail["fail"] = [f"assert set mismatch: want={want} got={got}"]
    return {"schema": 1, "tool": "audio", "rc": rc, "asserts": asserts,
            "pass": ok, "detail": detail}


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description="对拍三件只读包装（JSON 契约，rc 0/1/2）")
    sub = ap.add_subparsers(dest="cmd", required=True)

    p_l4 = sub.add_parser("l4", help="包 l4_fceux_judge.py")
    p_l4.add_argument("--json-out")
    p_tas = sub.add_parser("tas", help="包 tas_replay_diff.py replay")
    p_tas.add_argument("--inputlog", default="movies/lordtom-metroid-100p.inputlog")
    p_tas.add_argument("--frames", type=int, default=2400)
    p_tas.add_argument("--start", type=int, default=28)
    p_tas.add_argument("--json-out")
    p_tas.add_argument("--axis", choices=["frames", "updates"], default="frames")
    p_tas.add_argument("--updates-json", default=None)
    p_tas.add_argument("--rust", default=None)
    p_tas.add_argument("--emu", default=None)
    p_audio = sub.add_parser("audio", help="包 audio_gate.sh（legacy 3 条 / modern 5 组（JSON 6 条））")
    p_audio.add_argument("--kernel", choices=["legacy", "modern"], default="legacy")
    p_audio.add_argument("--json-out")
    p_all = sub.add_parser("all", help="音频 → L4 → TAS 顺序跑（慢）")
    p_all.add_argument("--inputlog", default="movies/lordtom-metroid-100p.inputlog")
    p_all.add_argument("--frames", type=int, default=2400)
    p_all.add_argument("--start", type=int, default=28)
    p_all.add_argument("--json-out")
    args = ap.parse_args(argv)

    if args.cmd == "l4":
        payload = run_l4(args.json_out)
        emit(payload, args.json_out)
        return payload["rc"]
    if args.cmd == "tas":
        payload = run_tas(args, args.json_out)
        emit(payload, args.json_out)
        return payload["rc"]
    if args.cmd == "audio":
        payload = run_audio(args.json_out, args.kernel)
        emit(payload, args.json_out)
        return payload["rc"]

    audio = run_audio(None)
    l4 = run_l4(None)
    tas = run_tas(args, None)
    rc = max(audio["rc"], l4["rc"], tas["rc"])
    payload = {"schema": 1, "tool": "all", "rc": rc, "audio": audio, "l4": l4, "tas": tas}
    emit(payload, args.json_out)
    return rc


if __name__ == "__main__":
    sys.exit(main())
