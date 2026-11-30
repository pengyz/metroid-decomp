#!/usr/bin/env python3
"""首分歧守卫（#224）：从现有 TAS 产物算首分歧并与独立期望登记对照。

输入（全部是已有产物，不重跑整片）：
  --report  report.json（只用来核对覆盖信息与 report 里记的首分歧，不参与计算）
  --emu     emu 逐帧 trace（w.ens = $0400-$04FF 256B hex，键 f=绝对帧）
  --rust    rust.state.jsonl（w.iram 覆盖 $0100-$07FF，键 f=绝对帧）
  --expect  tools/tas_expectations.json（独立登记，代码里不写死任何帧号/字节）

判定：
  1) 逐帧比 $0400-$04FF，取第一个不等帧 → 帧号、首差字段、emu/rust 字节、该帧差异字节数；
  2) 与 expectations.first_divergence 的四项（frame/field/emu/rust/diff_bytes）逐项相等才通过；
  3) expectations 里若给了 diverge_frames，也要求相等；
  4) report 里的 first_divergence 也要求与计算一致（防 report 与本工具口径分叉）。

退出码：0=通过；1=不一致（红）；2=输入缺失/格式错。
"""
from __future__ import annotations

import argparse
import json
import sys
from pathlib import Path

RANGE_LO, RANGE_HI = 0x0400, 0x04FF


def load_json(path: Path) -> dict:
    try:
        return json.loads(path.read_text(encoding="utf-8"))
    except FileNotFoundError:
        die(2, f"缺文件: {path}")
    except json.JSONDecodeError as exc:
        die(2, f"{path} 不是合法 JSON: {exc}")


def die(code: int, msg: str):
    print(f"ERROR: {msg}", file=sys.stderr)
    raise SystemExit(code)


def iter_jsonl(path: Path):
    with path.open(encoding="utf-8") as fh:
        for line in fh:
            line = line.strip()
            if line:
                yield json.loads(line)


def load_emu(path: Path) -> dict[int, bytes]:
    out = {}
    for d in iter_jsonl(path):
        f = d.get("f")
        w = d.get("w") or {}
        if not isinstance(f, int):
            die(2, f"{path}: 行缺整数 f")
        if "ens" not in w:
            die(2, f"{path}: 帧 {f} 缺 w.ens（场景未挂 watch_range？）")
        try:
            out[f] = bytes.fromhex(w["ens"])
        except ValueError as exc:
            die(2, f"{path}: 帧 {f} w.ens 非 hex: {exc}")
    return out


def load_rust(path: Path) -> dict[int, bytes]:
    out = {}
    for d in iter_jsonl(path):
        f = d.get("f")
        w = d.get("w") or {}
        iram = w.get("iram")
        if not isinstance(f, int) or not isinstance(iram, str):
            die(2, f"{path}: 行缺 f/w.iram")
        try:
            raw = bytes.fromhex(iram)
        except ValueError as exc:
            die(2, f"{path}: 帧 {f} iram 非 hex: {exc}")
        # iram 覆盖 $0100-$07FF，索引 = addr-$0100
        out[f] = raw[RANGE_LO - 0x0100: RANGE_HI - 0x0100 + 1]
    return out


def compute_first(emu: dict[int, bytes], rust: dict[int, bytes]) -> dict:
    common = sorted(set(emu) & set(rust))
    if not common:
        die(2, "emu 与 rust 没有共同帧——空跑不得绿")
    for f in common:
        e, r = emu[f], rust[f]
        if len(e) != len(r):
            die(2, f"帧 {f} 两侧面长度不等 {len(e)} vs {len(r)}")
        if e != r:
            off = next(i for i, (a, b) in enumerate(zip(e, r)) if a != b)
            return {
                "frame": f,
                "field": f"${RANGE_LO + off:04X}",
                "offset": off,
                "emu": e[off],
                "rust": r[off],
                "diff_bytes": sum(1 for a, b in zip(e, r) if a != b),
                "compared": len(common),
            }
    return {"frame": None, "compared": len(common)}


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument("--report", required=True, type=Path)
    ap.add_argument("--emu", required=True, type=Path)
    ap.add_argument("--rust", required=True, type=Path)
    ap.add_argument("--expect", default="tools/tas_expectations.json", type=Path)
    args = ap.parse_args()

    emu = load_emu(args.emu)
    rust = load_rust(args.rust)
    got = compute_first(emu, rust)
    exp = load_json(args.expect).get("first_divergence") or {}
    report = load_json(args.report)

    print(f"emu 帧数={len(emu)}  rust 帧数={len(rust)}  common={got['compared']}")
    print("计算首分歧: " + (
        f"f{got['frame']} {got['field']} emu={got['emu']} rust={got['rust']} "
        f"diff_bytes={got['diff_bytes']}" if got["frame"] is not None else "无（两侧全部相等）"))

    fails = []
    if got["frame"] is None:
        fails.append("计算首分歧为空（两侧全部相等）")
    else:
        for k in ("frame", "field", "emu", "rust", "diff_bytes"):
            if exp.get(k) != got[k]:
                fails.append(f"{k}: 期望 {exp.get(k)!r} 实际 {got[k]!r}")
    if "diverge_frames" in exp:
        report_cmp = report.get("compare") or {}
        actual_div = report_cmp.get("diverge_frames")
        if exp["diverge_frames"] != actual_div:
            fails.append(f"diverge_frames: 期望 {exp['diverge_frames']} report={actual_div}")

    rep_first = (report.get("compare") or {}).get("first_divergence") or {}
    if got["frame"] is not None:
        for k in ("frame", "field", "emu", "rust", "diff_bytes"):
            if rep_first.get(k) != got[k]:
                fails.append(f"report.first_divergence.{k}={rep_first.get(k)!r} 与计算 {got[k]!r} 不符")
        print("report 首分歧: " + f"f{rep_first.get('frame')} {rep_first.get('field')} "
              f"({rep_first.get('diff_bytes')}B)")

    if fails:
        print("FAIL ✗ 首分歧与登记/报告不一致：")
        for f in fails:
            print("  - " + f)
        return 1
    print(f"PASS ✓ 首分歧与登记一致（{args.expect}）")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
