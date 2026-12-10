#!/usr/bin/env python3
"""B 迁移守卫：一条命令跑 parity TAS + L4，并与金值/改前树逐项比对。

用法：
    python3 tools/parity_guard.py
    python3 tools/parity_guard.py --before-ref HEAD --skip-tests
    python3 tools/parity_guard.py --selftest
    python3 tools/parity_guard.py --json-out /tmp/parity-guard.json

硬门（任一变化 => rc=1，必须回退）：
  TAS：首分歧 frame=467 / field=$0405 / diff_bytes=5
  L4 ：cells=172 / match=22 / diff=150 / blocked=0
  tests：`cargo test -q --workspace` rc=0（与 gates rust-tests 同口径；--skip-tests 显式降级为 WARN，不算硬门）

本工具只读：不写 data/status/、不改金值、不改 gates/、不改 crates/。
"""
from __future__ import annotations

import argparse
import copy
import json
import pathlib
import shutil
import subprocess
import sys
import tempfile

ROOT = pathlib.Path(__file__).resolve().parent.parent
PARITY = ROOT / "tools/parity.py"

GOLDEN_TAS = {"frame": 467, "field": "$0405", "diff_bytes": 5}
# #483 起 L4 判定腿=FCEUX（`gates/cli.py l4` → l4_fceux_judge），实测 172 格
# 21/151/0（#483/#487 同一读数）。旧值 22/150 是 Mesen 参考时代的读数，已过期。
GOLDEN_L4 = {"cells": 172, "match": 21, "diff": 151, "blocked": 0}
GOLDEN = {"tas": GOLDEN_TAS, "l4": GOLDEN_L4}
SYMLINK = ["rom", "movies", "assets", "shots", "shots_fceux", "refs", "analysis", "data", "tools/mesen2"]
# shots_rust 不链接：before 必须在干净树里重生成，才是真正的改前截图


def run(cmd: list[str], cwd: pathlib.Path, timeout: int = 1800) -> subprocess.CompletedProcess:
    return subprocess.run(cmd, cwd=str(cwd), capture_output=True, text=True,
                          encoding="utf-8", errors="replace", timeout=timeout)


def run_parity(cwd: pathlib.Path, sub: str, out: pathlib.Path) -> dict:
    cmd = [sys.executable, str(cwd / "tools/parity.py"), sub, "--json-out", str(out)]
    if sub == "tas":
        cmd = [sys.executable, str(cwd / "tools/parity.py"), "tas", "--frames", "2400",
               "--start", "28", "--json-out", str(out)]
    proc = run(cmd, cwd)
    if not out.exists():
        return {"rc": 2, "error": f"parity {sub} rc={proc.returncode}",
                "stdout_tail": proc.stdout.strip().splitlines()[-8:],
                "stderr_tail": proc.stderr.strip().splitlines()[-8:]}
    try:
        return json.loads(out.read_text(encoding="utf-8"))
    except Exception as exc:  # noqa: BLE001
        return {"rc": 2, "error": f"parity {sub} json 不可解析: {exc}"}


def read_tas(payload: dict) -> dict:
    if payload.get("rc") not in (0, None):
        raise ValueError(f"parity tas rc={payload.get('rc')}: {payload.get('error', payload.get('detail'))}")
    fd = (payload.get("compare") or {}).get("first_divergence")
    if not isinstance(fd, dict):
        raise ValueError("parity tas 缺 compare.first_divergence")
    return {k: fd.get(k) for k in ("frame", "field", "diff_bytes")}


def read_l4(payload: dict) -> dict:
    if payload.get("rc") not in (0, None):
        raise ValueError(f"parity l4 rc={payload.get('rc')}: {payload.get('error', payload.get('detail'))}")
    s = payload.get("summary") or {}
    return {k: s.get(k) for k in ("cells", "match", "diff", "blocked")}


def cmp_obj(label: str, got: dict, want: dict) -> list[str]:
    return [f"{label}.{k}: got={got.get(k)!r} want={want.get(k)!r}"
            for k in want if got.get(k) != want.get(k)]


def evaluate(after: dict, before: dict | None, tests: dict | None) -> dict:
    diffs: list[str] = []
    diffs += cmp_obj("tas", after["tas"], GOLDEN_TAS)
    diffs += cmp_obj("l4", after["l4"], GOLDEN_L4)
    if before is not None:
        for tool in ("tas", "l4"):
            for k in after[tool]:
                if before[tool].get(k) != after[tool][k]:
                    diffs.append(f"before/after {tool}.{k}: {before[tool].get(k)!r} -> {after[tool][k]!r}")
    hard = True
    if tests is None:
        hard = False
        tests_status = "SKIP"
    else:
        tests_status = "PASS" if tests.get("rc") == 0 else "FAIL"
        if tests.get("rc") != 0:
            diffs.append(f"tests rc={tests.get('rc')}")
    rc = 1 if diffs else 0
    return {"rc": rc, "hard_gate": hard, "diffs": diffs,
            "tests": {"status": tests_status, **(tests or {})}}


def collect(cwd: pathlib.Path, with_tests: bool) -> dict:
    with tempfile.TemporaryDirectory(prefix="parity-guard-") as td:
        td = pathlib.Path(td)
        tas_raw = run_parity(cwd, "tas", td / "tas.json")
        l4_raw = run_parity(cwd, "l4", td / "l4.json")
    tas = read_tas(tas_raw)
    l4 = read_l4(l4_raw)
    tests = None
    if with_tests:
        p = run(["cargo", "test", "-q", "--workspace"], cwd)
        tests = {"rc": p.returncode,
                 "stderr_tail": p.stderr.strip().splitlines()[-8:] if p.stderr else []}
    return {"tas": tas, "l4": l4, "tests": tests, "raw": {"tas": tas_raw, "l4": l4_raw}}


def make_before(ref: str, with_tests: bool) -> tuple[dict, str, str | None]:
    tmp = tempfile.mkdtemp(prefix="parity-before-")
    wt = pathlib.Path(tmp) / "wt"
    p = run(["git", "worktree", "add", "--detach", str(wt), ref], ROOT, timeout=120)
    if p.returncode != 0:
        return {}, ref, f"git worktree add 失败 rc={p.returncode}: {p.stderr.strip()[-500:]}"
    err = None
    try:
        for name in SYMLINK:
            src = ROOT / name
            dst = wt / name
            if not src.exists():
                continue
            if not dst.exists():
                dst.symlink_to(src, target_is_directory=src.is_dir())
                continue
            if src.is_dir() and dst.is_dir():
                for child in src.iterdir():
                    cdst = dst / child.name
                    if not cdst.exists():
                        cdst.symlink_to(child, target_is_directory=child.is_dir())
                continue
            if src.is_file() and dst.is_file():
                # 保留 worktree 自身文件（如 .gitkeep），不覆盖
                pass
        # 真正的改前 L4：在干净树里重生成 Rust 截图（不拿当前 shots_rust）
        gen = run([sys.executable, str(wt / "tools/l4_diff_run.py"), "run-all", "--skip-emu", "--allow-dirty"], wt)
        # l4_diff_run 把已知 diff 也当非零退出（当前基线 150 diff）——rc1 仍可能已生成 shots_rust。
        if gen.returncode not in (0, 1):
            raise RuntimeError(f"before l4_diff_run rc={gen.returncode}: {gen.stderr.strip().splitlines()[-3:]}")
        if not (wt / "shots_rust" / "matrix.json").exists():
            raise RuntimeError(f"before l4_diff_run 未生成 shots_rust/matrix.json (rc={gen.returncode})")
        data = collect(wt, with_tests)
    except Exception as exc:  # noqa: BLE001
        data = {}
        err = f"before 运行失败: {exc}"
    finally:
        run(["git", "worktree", "remove", "--force", str(wt)], ROOT, timeout=120)
        shutil.rmtree(tmp, ignore_errors=True)
    return data, ref, err


def selftest() -> int:
    ok = True
    base = {"tas": dict(GOLDEN_TAS), "l4": dict(GOLDEN_L4)}
    checks = []
    for name, mut in [
        ("equal", None),
        ("tas_diff_bytes", lambda d: d["tas"].__setitem__("diff_bytes", 6)),
        ("l4_match", lambda d: d["l4"].__setitem__("match", 21)),
    ]:
        d = copy.deepcopy(base)
        if mut:
            mut(d)
        res = evaluate(d, None, {"rc": 0})
        want = 0 if name == "equal" else 1
        passed = res["rc"] == want
        checks.append({"name": name, "rc": res["rc"], "want": want, "pass": passed, "diffs": res["diffs"]})
        ok &= passed
    print(json.dumps({"selftest": checks, "pass": ok}, ensure_ascii=False, indent=2))
    return 0 if ok else 1


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description="B 迁移守卫：parity TAS+L4 双跑与回退判据")
    ap.add_argument("--before-ref", default=None, help="干净 worktree/commit，跑改前对照")
    ap.add_argument("--skip-tests", action="store_true", help="跳过 cargo test（软提示，不算硬门）")
    ap.add_argument("--selftest", action="store_true", help="只跑比对逻辑的负例自测")
    ap.add_argument("--json-out", default=None)
    args = ap.parse_args(argv)
    if args.selftest:
        return selftest()

    after_raw = collect(ROOT, with_tests=not args.skip_tests)
    before_raw = None
    before_err = None
    before_ref = None
    if args.before_ref:
        before_ref = args.before_ref
        before_raw, _, before_err = make_before(args.before_ref, with_tests=False)
        if before_err:
            payload = {"schema": 1, "tool": "parity-guard", "rc": 2, "golden": GOLDEN,
                       "after": {k: after_raw[k] for k in ("tas", "l4")}, "before": None,
                       "error": before_err, "before_raw": before_raw}
            if args.json_out:
                pathlib.Path(args.json_out).parent.mkdir(parents=True, exist_ok=True)
                pathlib.Path(args.json_out).write_text(json.dumps(payload, ensure_ascii=False, indent=2) + "\n",
                                                       encoding="utf-8")
            print(json.dumps(payload, ensure_ascii=False, indent=2))
            return 2
    eval_after = {k: after_raw[k] for k in ("tas", "l4")}
    eval_before = {k: before_raw[k] for k in ("tas", "l4")} if before_raw else None
    ev = evaluate(eval_after, eval_before, after_raw["tests"])
    payload = {"schema": 1, "tool": "parity-guard", "rc": ev["rc"], "golden": GOLDEN,
               "after": eval_after, "before": eval_before, "before_ref": before_ref,
               "diffs": ev["diffs"], "hard_gate": ev["hard_gate"], "tests": ev["tests"]}
    if args.json_out:
        pathlib.Path(args.json_out).parent.mkdir(parents=True, exist_ok=True)
        pathlib.Path(args.json_out).write_text(json.dumps(payload, ensure_ascii=False, indent=2) + "\n",
                                               encoding="utf-8")
    print(f"GOLDEN TAS {GOLDEN_TAS} | L4 {GOLDEN_L4}")
    print(f"AFTER  TAS {eval_after['tas']} | L4 {eval_after['l4']}")
    if eval_before:
        print(f"BEFORE {before_ref} TAS {eval_before['tas']} | L4 {eval_before['l4']}")
    print(f"TESTS {ev['tests']['status']} (hard={'yes' if ev['hard_gate'] else 'no/skip'})")
    if ev["diffs"]:
        print("DIFFS:")
        for d in ev["diffs"]:
            print(" -", d)
    print("GUARD:", "PASS" if ev["rc"] == 0 else "FAIL/REVERT")
    return ev["rc"]


if __name__ == "__main__":
    sys.exit(main())
