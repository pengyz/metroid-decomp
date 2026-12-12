#!/usr/bin/env python3
"""Y 对照工具：Samus/敌人 Y 逐帧 Rust vs emu（#549）。

一条命令输入帧窗，输出 Samus 与最多 6 个敌人的 Y（两侧并排）+ 差值列。
数据源只读现有产物：
  * emu：Mesen 场景 trace `.frames.jsonl`（逐帧 `w` 命名 watch，如 `SamusY`/`ElevY`）；
  * Rust：`rust.state.jsonl`（`w.iram` 覆盖 `$0100-$07FF`，**索引 = addr-0x100**）。

缺字段（某侧没有该 watch / 该槽为空）显式写 `n/a`，不猜、不补 0。

退出码：0=窗口全等；3=有差异；2=输入缺失/参数错。
"""

from __future__ import annotations

import argparse
import json
import sys
from pathlib import Path

SAMUS_Y = 0x030D
ENEMY_BASE = 0x0400          # Ens[$0400+16*i]；y 字段偏移 +0x0D
ENEMY_Y_OFF = 0x0D
MAX_ENEMIES = 6
N_EMU_WATCHES = ("SamusY", "ElevY")


def load_emu_frames(path: Path) -> dict[int, dict]:
    frames: dict[int, dict] = {}
    with path.open(encoding="utf-8") as fh:
        for ln, line in enumerate(fh, 1):
            line = line.strip()
            if not line:
                continue
            try:
                row = json.loads(line)
            except json.JSONDecodeError as exc:
                raise ValueError(f"{path}:{ln}: 非法 JSON：{exc}") from exc
            f = int(row["f"])
            frames[f] = row.get("w") or {}
    return frames


def load_rust_frames(path: Path) -> dict[int, dict]:
    frames: dict[int, dict] = {}
    with path.open(encoding="utf-8") as fh:
        for ln, line in enumerate(fh, 1):
            line = line.strip()
            if not line:
                continue
            try:
                row = json.loads(line)
            except json.JSONDecodeError as exc:
                raise ValueError(f"{path}:{ln}: 非法 JSON：{exc}") from exc
            f = int(row["f"])
            w = row.get("w") or {}
            try:
                iram = bytes.fromhex(w.get("iram", ""))
            except ValueError:
                iram = b""
            frames[f] = {"iram": iram, "w": w}
    return frames


def iram_byte(iram: bytes, addr: int) -> int | None:
    idx = addr - 0x100
    if iram and 0 <= idx < len(iram):
        return iram[idx]
    return None


def rust_y(rust_row: dict, addr: int) -> int | None:
    return iram_byte(rust_row.get("iram", b""), addr)


def emu_y(emu_row: dict, names: tuple[str, ...]) -> int | None:
    for name in names:
        if name in emu_row:
            try:
                return int(emu_row[name])
            except (TypeError, ValueError):
                return None
    return None


def enemy_names(slot: int) -> tuple[str, ...]:
    return (f"Enemy{slot}Y", f"Ens{slot}Y", f"E{slot}Y")


def compare(emu: dict[int, dict], rust: dict[int, dict], start: int, end: int,
            enemies: int) -> tuple[list[dict], int, int]:
    rows: list[dict] = []
    diffs = 0
    missing = 0
    for f in range(start, end + 1):
        e = emu.get(f)
        r = rust.get(f)
        rec: dict = {"f": f}
        pairs = [("Samus", ("SamusY",) + N_EMU_WATCHES[0:1], SAMUS_Y)]
        for slot in range(enemies):
            pairs.append((f"Enemy{slot}", enemy_names(slot),
                          ENEMY_BASE + 16 * slot + ENEMY_Y_OFF))
        for label, names, raddr in pairs:
            ev = emu_y(e, tuple(names)) if e is not None else None
            rv = rust_y(r, raddr) if r is not None else None
            if ev is None or rv is None:
                missing += 1
                rec[label] = {"emu": "n/a" if ev is None else ev,
                              "rust": "n/a" if rv is None else rv,
                              "diff": "n/a"}
            else:
                d = rv - ev
                if d != 0:
                    diffs += 1
                rec[label] = {"emu": ev, "rust": rv, "diff": d}
        rows.append(rec)
    return rows, diffs, missing


def fmt_table(rows: list[dict], enemies: int, title: str) -> str:
    cols = ["Samus"] + [f"Enemy{i}" for i in range(enemies)]
    head = "frm | " + " | ".join(f"{c}(emu/rust/Δ)" for c in cols)
    lines = [title, head, "-" * len(head)]
    for rec in rows:
        cells = []
        for c in cols:
            v = rec[c]
            cells.append(f"{v['emu']}/{v['rust']}/{v['diff']}")
        lines.append(f"{rec['f']:>5} | " + " | ".join(cells))
    return "\n".join(lines)


def write_csv(rows: list[dict], path: Path, enemies: int) -> None:
    cols = ["Samus"] + [f"Enemy{i}" for i in range(enemies)]
    for rec in rows:
        rec.setdefault("_cols", cols)
    header = ["frame"]
    for c in cols:
        header += [f"{c}_emu", f"{c}_rust", f"{c}_diff"]
    with path.open("w", encoding="utf-8", newline="\n") as fh:
        fh.write(",".join(header) + "\n")
        for rec in rows:
            vals = [str(rec["f"])]
            for c in cols:
                v = rec[c]
                vals += [str(v["emu"]), str(v["rust"]), str(v["diff"])]
            fh.write(",".join(vals) + "\n")


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(
        description="Y 对照：Samus/敌人 Y 逐帧 Rust vs emu（一条命令出表）")
    ap.add_argument("--emu-frames", required=True, type=Path,
                    help="Mesen 场景 trace .frames.jsonl（逐帧命名 watch）")
    ap.add_argument("--rust-state", required=True, type=Path,
                    help="rust_screenshot --state-out 的 rust.state.jsonl")
    ap.add_argument("--start", type=int, default=1, help="窗口起始帧（含）")
    ap.add_argument("--end", type=int, default=0,
                    help="窗口结束帧（含）；0=到数据末尾")
    ap.add_argument("--enemies", type=int, default=MAX_ENEMIES,
                    help=f"敌人数（0–{MAX_ENEMIES}，默认 6）")
    ap.add_argument("--csv", type=Path, default=None, help="CSV 输出路径（可选）")
    args = ap.parse_args(argv)

    if not 0 <= args.enemies <= MAX_ENEMIES:
        print(f"错误：--enemies 需 0–{MAX_ENEMIES}", file=sys.stderr)
        return 2
    for p in (args.emu_frames, args.rust_state):
        if not p.is_file():
            print(f"错误：输入不存在 {p}", file=sys.stderr)
            return 2

    try:
        emu = load_emu_frames(args.emu_frames)
        rust = load_rust_frames(args.rust_state)
    except (OSError, ValueError, KeyError) as exc:
        print(f"错误：读输入失败：{exc}", file=sys.stderr)
        return 2
    if not emu or not rust:
        print("错误：输入为空", file=sys.stderr)
        return 2

    end = args.end or max(max(emu), max(rust))
    if args.start > end:
        print("错误：--start 大于 --end", file=sys.stderr)
        return 2
    rows, diffs, missing = compare(emu, rust, args.start, end, args.enemies)
    title = (f"Y 对照 [{args.start}..{end}] emu={args.emu_frames} "
             f"rust={args.rust_state} 差异格={diffs} 缺字段格={missing}")
    print(fmt_table(rows, args.enemies, title))
    if args.csv is not None:
        write_csv(rows, args.csv, args.enemies)
        print(f"CSV → {args.csv}")
    return 0 if diffs == 0 else 3


if __name__ == "__main__":
    sys.exit(main())
