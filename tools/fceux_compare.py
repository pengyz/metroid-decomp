#!/usr/bin/env python3
"""FCEUX 腿比较口径（#325）：锚点映射 / `$2D` 相位归一 / lag 账本对齐。

职责：把 FCEUX dump 与 Rust 活动轴对齐后逐帧比较 `$0400-$04FF` 页，输出四组读数：
  raw         同号比较（现状）
  anchor      仅按三锚点映射（FCEUX f ↔ 活动轴 f-offset）
  anchor_phase anchor + 忽略指定相位字段（默认 `$2C,$2D`）
  anchor_phase_lag 再按 #324 lag 账本跳过停拍帧（stop=1）

所有开关独立可关；结果只描述「归一后还剩什么」，不做抹平。

输入：
  --emu-frames   fceux_oracle capture 的 frames.jsonl（每行 {"f","w":{"ens":2048B hex}}）
  --rust-states  tas_replay_diff 的 rust.state.jsonl（每行 {"f","w":{"iram":...}}）
  --lag-ledger   可选，analysis/verify/324/lagframes.tsv
  --start/--end  只比较 [start, end]（FCEUX 帧号，含端点；默认全部）
  --ignore-phase 逗号分隔的页内 offset（十六进制，如 "2C,2D"；默认 2C,2D）

用法：
  python3 tools/fceux_compare.py --emu-frames DIR/frames.jsonl --rust-states DIR/rust.state.jsonl \
      --start 28 --end 2400 --lag-ledger analysis/verify/324/lagframes.tsv
"""

from __future__ import annotations

import argparse
import json
from pathlib import Path

PAGE_START = 0x400
PAGE_LEN = 0x100
ANCHOR_MR = 0x1E


def _hex_bytes(value: str | list[int]) -> bytes:
    if isinstance(value, str):
        return bytes.fromhex(value)
    return bytes(value)


def load_emu(path: Path) -> tuple[dict[int, bytes], dict[int, int]]:
    pages: dict[int, bytes] = {}
    joy: dict[int, int] = {}
    with path.open(encoding="utf-8") as fh:
        for line in fh:
            if not line.strip():
                continue
            rec = json.loads(line)
            w = rec.get("w") or {}
            ens = _hex_bytes(w.get("ens", ""))
            page = ens if len(ens) == PAGE_LEN else ens[PAGE_START : PAGE_START + PAGE_LEN]
            pages[int(rec["f"])] = page
            raw_joy = w.get("Joy1Status")
            if raw_joy is not None:
                joy[int(rec["f"])] = int(str(raw_joy), 0)
    return pages, joy


def load_rust(path: Path) -> tuple[dict[int, bytes], dict[int, int]]:
    pages: dict[int, bytes] = {}
    mr: dict[int, int] = {}
    with path.open(encoding="utf-8") as fh:
        for line in fh:
            if not line.strip():
                continue
            rec = json.loads(line)
            w = rec.get("w") or {}
            iram = _hex_bytes(w.get("iram", ""))
            pages[int(rec["f"])] = iram[PAGE_START - 0x100 : PAGE_START - 0x100 + PAGE_LEN]
            zp = _hex_bytes(w.get("zp", ""))
            if len(zp) > ANCHOR_MR:
                mr[int(rec["f"])] = zp[ANCHOR_MR]
    return pages, mr


def find_anchors(mr: dict[int, int]) -> dict[str, int | None]:
    frames = sorted(mr)
    samus_init = next((f for f in frames if mr[f] == 8), None)
    first_engine = next(
        (f for f in frames if samus_init is not None and f > samus_init and mr[f] == 3),
        None,
    )
    return {
        "first_engine": first_engine,
        "samus_init": samus_init,
        "last_intro": None if first_engine is None else first_engine - 1,
    }


def anchor_offset(emu_anchors: dict[str, int | None], rust_anchors: dict[str, int | None]) -> int:
    """活动轴 = FCEUX - offset；优先用首 F345，退化为 SamusInit。"""
    for key in ("first_engine", "samus_init"):
        e, r = emu_anchors.get(key), rust_anchors.get(key)
        if e is not None and r is not None:
            return e - r
    return 0


def load_lag(path: Path) -> dict[int, dict[str, int | str]]:
    rows: dict[int, dict[str, int | str]] = {}
    with path.open(encoding="utf-8") as fh:
        header = fh.readline().rstrip("\n").split("\t")
        for line in fh:
            parts = line.rstrip("\n").split("\t")
            if len(parts) != len(header):
                continue
            rec: dict[str, int | str] = {}
            for key, value in zip(header, parts):
                rec[key] = value if key == "kind" else int(value or 0)
            rows[int(rec["f"])] = rec
    return rows


def _masked(page: bytes, ignore: set[int]) -> bytes:
    if not ignore:
        return page
    arr = bytearray(page)
    for off in ignore:
        if 0 <= off < len(arr):
            arr[off] = 0
    return bytes(arr)


def compare(
    emu: dict[int, bytes],
    rust: dict[int, bytes],
    *,
    start: int,
    end: int,
    offset: int,
    ignore: set[int],
    skip_stop: bool,
    lag: dict[int, dict[str, int | str]] | None,
) -> dict:
    compared = 0
    diverged = 0
    skipped = 0
    first = None
    by_kind: dict[str, int] = {}
    for f in range(start, end + 1):
        ep = emu.get(f)
        if ep is None:
            continue
        if skip_stop and lag is not None:
            row = lag.get(f)
            if row is not None and int(row.get("stop", 0)) == 1:
                skipped += 1
                continue
        rp = rust.get(f - offset)
        if rp is None:
            continue
        compared += 1
        a, b = _masked(ep, ignore), _masked(rp, ignore)
        if a == b:
            continue
        diverged += 1
        if lag is not None:
            kind = str(lag.get(f, {}).get("kind", "?"))
            by_kind[kind] = by_kind.get(kind, 0) + 1
        if first is None:
            diffs = [i for i, (x, y) in enumerate(zip(a, b)) if x != y]
            first = {
                "frame": f,
                "rust_frame": f - offset,
                "offset": PAGE_START + diffs[0] if diffs else None,
                "emu": ep[diffs[0]] if diffs else None,
                "rust": rp[diffs[0]] if diffs else None,
                "diff_bytes": len(diffs),
            }
    return {
        "compared": compared,
        "diverged": diverged,
        "skipped_stop": skipped,
        "first_divergence": first,
        "diverged_by_lag_kind": by_kind,
    }


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--emu-frames", type=Path, required=True)
    ap.add_argument("--rust-states", type=Path, required=True)
    ap.add_argument("--lag-ledger", type=Path)
    ap.add_argument("--start", type=int, default=1)
    ap.add_argument("--end", type=int, default=10**9)
    ap.add_argument("--ignore-phase", default="2C,2D")
    ap.add_argument("--out", type=Path)
    args = ap.parse_args(argv)

    emu, _joy = load_emu(args.emu_frames)
    rust, rust_mr = load_rust(args.rust_states)
    lag = load_lag(args.lag_ledger) if args.lag_ledger else None
    ignore = {int(x, 16) for x in args.ignore_phase.split(",") if x.strip()}

    emu_mr = {f: int(row.get("mr", 0)) for f, row in (lag or {}).items()}
    emu_anchors = find_anchors(emu_mr)
    rust_anchors = find_anchors(rust_mr)
    off = anchor_offset(emu_anchors, rust_anchors)

    end = min(args.end, max(emu))
    groups = {
        "raw": compare(emu, rust, start=args.start, end=end, offset=0, ignore=set(), skip_stop=False, lag=None),
        "anchor": compare(emu, rust, start=args.start, end=end, offset=off, ignore=set(), skip_stop=False, lag=None),
        "anchor_phase": compare(emu, rust, start=args.start, end=end, offset=off, ignore=ignore, skip_stop=False, lag=lag),
        "anchor_phase_lag": compare(emu, rust, start=args.start, end=end, offset=off, ignore=ignore, skip_stop=True, lag=lag),
    }
    result = {
        "input": {
            "emu_frames": str(args.emu_frames),
            "rust_states": str(args.rust_states),
            "lag_ledger": str(args.lag_ledger) if args.lag_ledger else None,
            "start": args.start,
            "end": end,
        },
        "anchors": {"fceux": emu_anchors, "rust": rust_anchors, "offset": off},
        "phase_ignored_offsets": sorted(ignore),
        "groups": groups,
    }
    text = json.dumps(result, ensure_ascii=False, indent=2)
    if args.out:
        args.out.parent.mkdir(parents=True, exist_ok=True)
        args.out.write_text(text + "\n", encoding="utf-8")
    print(text)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
