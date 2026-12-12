#!/usr/bin/env python3
"""同输入下的 APU 写序列对照（FCEUX registerwrite TSV vs Rust --audio-log JSONL）。

判据（机械，不含语义）：
- 同一帧内，按 `$4000-$400F` 写出「(帧, 地址, 值)」序列；
- 对每帧比较两侧序列（顺序敏感）：完全相同 ⇒ 该帧相同；
- 首个不同帧 = 首差帧，打印两侧该帧的完整写序列。

输入格式：
- FCEUX：`<frame> <addr-hex> <val>`（每行一条写；帧号从 1 起，地址不带 `$`）
- Rust：`{"frame":N,"writes":[["0x4000",184], ...]}`（每帧一行；只取 APU 范围）

退出码：0 = 对照完成（即使有差异）；2 = 输入错误。
"""
import argparse
import json
import sys

APU_LO, APU_HI = 0x4000, 0x400F


def _apu(addr: int) -> bool:
    return APU_LO <= addr <= APU_HI


def parse_fceux(path):
    frames = {}
    with open(path, encoding="utf-8") as f:
        for ln, line in enumerate(f, 1):
            line = line.strip()
            if not line:
                continue
            parts = line.split()
            if len(parts) < 3:
                raise ValueError(f"{path}:{ln}: 期望 '帧 地址 值'，得到 {line!r}")
            try:
                frame = int(parts[0], 0)
                addr = int(parts[1].lstrip("$"), 16)
                val = int(parts[2], 0)
            except ValueError as e:
                raise ValueError(f"{path}:{ln}: 解析失败：{e}") from e
            if _apu(addr):
                frames.setdefault(frame, []).append((addr, val))
    return frames


def parse_rust(path):
    frames = {}
    with open(path, encoding="utf-8") as f:
        for ln, line in enumerate(f, 1):
            line = line.strip()
            if not line:
                continue
            try:
                o = json.loads(line)
                frame = int(o["frame"])
            except (json.JSONDecodeError, KeyError, TypeError, ValueError) as e:
                raise ValueError(f"{path}:{ln}: 解析失败：{e}") from e
            seq = []
            for item in o.get("writes") or []:
                try:
                    addr = int(str(item[0]), 0)
                    val = int(item[1])
                except (IndexError, TypeError, ValueError):
                    continue
                if _apu(addr):
                    seq.append((addr, val))
            if seq:
                frames.setdefault(frame, []).extend(seq)
    return frames


def compare(emu, rust, start=None, end=None):
    lo = start if start is not None else 1
    hi = end if end is not None else max([lo - 1, *emu.keys(), *rust.keys()])
    rows = []
    identical = 0
    for f in range(lo, hi + 1):
        e = emu.get(f, [])
        r = rust.get(f, [])
        same = e == r
        if same:
            identical += 1
        rows.append({"frame": f, "same": same, "emu": e, "rust": r})
    first = next((row for row in rows if not row["same"]), None)
    return {
        "window": [lo, hi],
        "compared_frames": len(rows),
        "identical_frames": identical,
        "first_divergence": None
        if first is None
        else {
            "frame": first["frame"],
            "emu": [{"addr": f"0x{a:04x}", "val": v} for a, v in first["emu"]],
            "rust": [{"addr": f"0x{a:04x}", "val": v} for a, v in first["rust"]],
        },
        "rows": rows,
    }


def main(argv=None):
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--fceux", required=True, help="FCEUX registerwrite TSV")
    ap.add_argument("--rust", required=True, help="Rust --audio-log JSONL")
    ap.add_argument("--start", type=int, default=None)
    ap.add_argument("--end", type=int, default=None)
    ap.add_argument("--json", default=None, help="把完整对照写到该 JSON（含逐帧序列）")
    args = ap.parse_args(argv)

    try:
        emu = parse_fceux(args.fceux)
        rust = parse_rust(args.rust)
        rep = compare(emu, rust, args.start, args.end)
    except (OSError, ValueError) as e:
        print(f"apu_write_diff: ERROR: {e}", file=sys.stderr)
        return 2

    print(
        f"帧窗 {rep['window'][0]}..{rep['window'][1]}：比较 {rep['compared_frames']} 帧，"
        f"写序列完全相同 {rep['identical_frames']} 帧"
    )
    fd = rep["first_divergence"]
    if fd is None:
        print("首差：无（窗口内全部相同）")
    else:
        print(f"首差：f{fd['frame']}  emu={fd['emu']}  rust={fd['rust']}")
    if args.json:
        with open(args.json, "w", encoding="utf-8") as f:
            json.dump(rep, f, indent=2)
        print(f"明细写出：{args.json}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
