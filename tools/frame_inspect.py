#!/usr/bin/env python3
"""单帧变化地址显微镜：这一拍到底谁动了什么。

  --dump  FCEUX rams*.bin（2048B/帧，第 f 帧在 (f-1)*2048）
  --rust  rust.state.jsonl（zp $00-$FF / iram $0100-$07FF）
  --frame N  看第 N 帧相对 N-1 的变化；同时给出「emu vs rust 同帧分歧」

输出：分侧变化地址（按模块分组，未知进 unmapped 并保留页号分组）、每地址 prev/now、
      emu/rust 同帧分歧地址（与 divergence-report 的锚一致）、OAM/PPU 是否可比
      （两侧都只有 CPU RAM，故为 null 并注明）。--json 键序固定。
退出码：0 成功；2 输入/规格错误（缺文件、帧越界、坏行）；4 字段表非法。
"""
from __future__ import annotations

import argparse
import json
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import divergence_report as dr  # noqa: E402  复用 RAM 解码/表加载

FRAME_BYTES = 2048
DEFAULT_TABLE = Path("data/status/divergence_fields.json")
DEFAULT_WINDOW = "0400-04FF"


def side_bytes(dump: bytes, f: int) -> bytes:
    return dr.frame_page(dump, f)


def collect_changes(prev: bytes, now: bytes, table: dict, window: tuple[int, int]) -> list[dict]:
    out = []
    for addr in range(window[0], window[1] + 1):
        a, b = prev[addr], now[addr]
        if a == b:
            continue
        meta = table.get(addr, {})
        out.append({
            "addr": f"${addr:04X}",
            "prev": f"{a:02X}",
            "now": f"{b:02X}",
            "typed": meta.get("typed", "_todo_"),
            "module": meta.get("module", "unmapped"),
            "page": f"${addr & 0xFF00:04X}",
        })
    return out


def group(changes: list[dict]) -> dict[str, list[str]]:
    groups: dict[str, list[str]] = {}
    for c in changes:
        key = c["module"] if c["module"] != "unmapped" else f"unmapped:{c['page']}"
        groups.setdefault(key, []).append(c["addr"])
    return groups


def rust_side(rows: dict[int, dict], f: int) -> bytes | None:
    row = rows.get(f)
    if row is None:
        return None
    buf = bytearray(FRAME_BYTES)
    for addr in range(0x100):
        if addr < len(row["zp"]):
            buf[addr] = row["zp"][addr]
    for idx in range(FRAME_BYTES - 0x100):
        if idx < len(row["iram"]):
            buf[0x100 + idx] = row["iram"][idx]
    return bytes(buf)


def diverging(emu: bytes, rust: bytes, table: dict, window: tuple[int, int]) -> list[dict]:
    out = []
    for addr in range(window[0], window[1] + 1):
        if emu[addr] == rust[addr]:
            continue
        meta = table.get(addr, {})
        out.append({
            "addr": f"${addr:04X}",
            "emu": f"{emu[addr]:02X}",
            "rust": f"{rust[addr]:02X}",
            "typed": meta.get("typed", "_todo_"),
            "module": meta.get("module", "unmapped"),
        })
    return out


def inspect(dump_path: Path, rust_path: Path, frame: int, table: dict, window: tuple[int, int]) -> dict:
    dump = dump_path.read_bytes()
    if len(dump) % FRAME_BYTES:
        raise dr.SystemExit_with(2, f"dump 长度 {len(dump)} 不是 {FRAME_BYTES} 的整数倍")
    total = len(dump) // FRAME_BYTES
    if not (2 <= frame <= total):
        raise dr.SystemExit_with(2, f"--frame 需在 2..{total}（要对比 N-1）：{frame}")
    rows, bad = dr.load_rust_state(rust_path)
    if bad:
        raise dr.SystemExit_with(2, f"rust.state.jsonl 有坏行：{bad[:5]}")

    emu_prev, emu_now = side_bytes(dump, frame - 1), side_bytes(dump, frame)
    rust_prev, rust_now = rust_side(rows, frame - 1), rust_side(rows, frame)
    emu_changes = collect_changes(emu_prev, emu_now, table, window)
    rust_changes = collect_changes(rust_prev, rust_now, table, window) if rust_prev and rust_now else []

    div = diverging(emu_now, rust_now, table, window) if rust_now else []
    return {
        "frame": frame,
        "prev_frame": frame - 1,
        "window": f"${window[0]:04X}-${window[1]:04X}",
        "dump": str(dump_path),
        "rust": str(rust_path),
        "emu": {
            "available": True,
            "change_count": len(emu_changes),
            "changes": emu_changes,
            "groups": group(emu_changes),
        },
        "rust": {
            "available": bool(rust_prev and rust_now),
            "change_count": len(rust_changes),
            "changes": rust_changes,
            "groups": group(rust_changes),
        },
        "diverging": {
            "compare_available": bool(rust_now),
            "count": len(div),
            "bytes": div,
        },
        "oam": None,
        "ppu": None,
        "notes": ["两侧输入都只有 CPU RAM（FCEUX dump 2KB / Rust zp+iram），OAM/PPU 不可比，故为 null"],
        "table": str(DEFAULT_TABLE) if table else "",
    }


def print_side(name: str, side: dict) -> None:
    print(f"== {name}：{side['change_count']} 个地址变化（相对第 N-1 帧）")
    if not side["available"]:
        print("   （该侧无数据）")
        return
    for key in sorted(side["groups"]):
        addrs = side["groups"][key]
        print(f"  {key}: {len(addrs)} 个  " + " ".join(addrs[:40]) + (" …" if len(addrs) > 40 else ""))


def print_human(rep: dict) -> None:
    print(f"帧 {rep['frame']}（对比 {rep['prev_frame']}）")
    print_side("Rust", rep["rust"])
    print_side("FCEUX", rep["emu"])
    if rep["rust"]["change_count"] == 0:
        print("== Rust：本帧无变化")
    d = rep["diverging"]
    print(f"== 同帧分歧（emu vs rust）：{d['count']} 字节" if d["compare_available"] else "== 同帧分歧：rust 无该帧")
    for b in d["bytes"][:40]:
        print(f"  {b['addr']} emu={b['emu']} rust={b['rust']} {b['typed']} [{b['module']}]")
    print("== OAM/PPU：两侧均无数据，不可比（null）")


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description="单帧变化地址显微镜")
    ap.add_argument("--dump", type=Path)
    ap.add_argument("--rust", type=Path)
    ap.add_argument("--frame", type=int, required=True)
    ap.add_argument("--window", default=DEFAULT_WINDOW)
    ap.add_argument("--table", type=Path, default=None)
    ap.add_argument("--json", action="store_true")
    args = ap.parse_args(argv)
    try:
        if args.dump is None or args.rust is None:
            raise dr.SystemExit_with(2, "需要 --dump 与 --rust")
        for p in (args.dump, args.rust):
            if not p.is_file():
                raise dr.SystemExit_with(2, f"缺文件：{p}")
        table_path = args.table if args.table is not None else (DEFAULT_TABLE if DEFAULT_TABLE.exists() else None)
        table = dr.load_table(table_path)
        rep = inspect(args.dump, args.rust, args.frame, table, dr.parse_window(args.window))
    except dr.SystemExit_with as exc:
        print(f"[error] {exc.message}", file=sys.stderr)
        return exc.code
    if args.json:
        print(json.dumps(rep, ensure_ascii=False, indent=2))
    else:
        print_human(rep)
    return 0


if __name__ == "__main__":
    sys.exit(main())
