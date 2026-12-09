#!/usr/bin/env python3
"""Compare per-frame FrameCount ($2D) increment sequences (read-only).

Inputs are two sequences:

  FCEUX side
    * a two-column TSV produced from memory.registerexec(0xC0C5):
      ``frame<TAB>count`` where count is cumulative C0C5 executions
      (auto-detected; override with --fceux-format), or
    * a raw RAM dump: one fixed-size record per frame, FC byte at
      ``--fc-offset`` (default 0x2D).  Frame i (1-based) = record i-1.
  Rust side
    * a Rust state JSONL (``--state-out``): each line has
      ``{"f": N, "w": {"zp": "<hex>"}}`` and $2D is zp[0x2D], or
    * the same two-column TSV (delta or cumulative).

Output is the per-frame $2D value, the per-frame increment, and the
first frame whose increment differs, plus total increments.  No game
code or thresholds are touched.

Exit codes: 0 = all compared increments equal, 3 = differences,
2 = usage/input error.
"""
from __future__ import annotations

import argparse
import json
import sys
from dataclasses import dataclass
from pathlib import Path
from typing import Iterable


FC_ADDR = 0x2D


@dataclass
class Frame:
    f: int
    fc: int


def die(msg: str) -> "NoReturn":
    print(f"fc_series: {msg}", file=sys.stderr)
    raise SystemExit(2)


def _read_tsv(path: Path, frames: int | None) -> tuple[list[tuple[int, int]], str]:
    rows: list[tuple[int, int]] = []
    for lineno, line in enumerate(path.read_text(errors="replace").splitlines(), 1):
        line = line.strip()
        if not line or line.startswith("#"):
            continue
        parts = line.replace(",", "\t").split()
        if len(parts) < 2:
            die(f"{path}:{lineno}: expected 'frame count', got {line!r}")
        try:
            f, v = int(parts[0]), int(parts[1])
        except ValueError:
            die(f"{path}:{lineno}: non-integer field in {line!r}")
        if frames is not None and f > frames:
            break
        rows.append((f, v))
    if not rows:
        die(f"{path}: no data rows")
    if rows != sorted(rows, key=lambda r: r[0]) or len({r[0] for r in rows}) != len(rows):
        die(f"{path}: frames are not strictly increasing")
    values = [v for _, v in rows]
    total = sum(values)
    last = values[-1]
    monotonic = all(b >= a for a, b in zip(values, values[1:]))
    # A non-monotonic column cannot be a cumulative count.  When the column
    # is monotonic and its last value equals its sum, both readings fit; we
    # prefer delta (the producer that emits all-ones deltas is common).
    fmt = "cumulative" if monotonic and last != total else "delta"
    return rows, fmt


def _cumulative_from_delta(rows: list[tuple[int, int]]) -> list[Frame]:
    out: list[Frame] = []
    acc = 0
    for f, d in rows:
        acc += d
        out.append(Frame(f, acc))
    return out


def _frames_from_tsv(
    path: Path, frames: int | None, fmt: str | None
) -> tuple[list[Frame], str]:
    rows, detected = _read_tsv(path, frames)
    fmt = fmt or detected
    if fmt == "cumulative":
        base = rows[0][1]
        return [Frame(f, v - base) for f, v in rows], "cumulative"
    if fmt == "delta":
        return _cumulative_from_delta(rows), "delta"
    die(f"unknown TSV format {fmt!r}")


def _frames_from_raw(
    path: Path, record_size: int, offset: int, frames: int | None
) -> list[Frame]:
    size = path.stat().st_size
    if record_size <= 0 or size % record_size:
        die(f"{path}: size {size} is not a multiple of --record-size {record_size}")
    n = size // record_size
    if frames is not None:
        n = min(n, frames)
    out: list[Frame] = []
    with path.open("rb") as fh:
        for i in range(n):
            fh.seek(i * record_size + offset)
            b = fh.read(1)
            if not b:
                die(f"{path}: short read at record {i + 1}")
            out.append(Frame(i + 1, b[0]))
    return out


def _unwrap_fc(frames: list[Frame]) -> list[Frame]:
    """Convert absolute $2D values to cumulative increments (mod 256)."""
    if not frames:
        return []
    out: list[Frame] = [Frame(frames[0].f, 0)]
    for prev, cur in zip(frames, frames[1:]):
        if cur.f != prev.f + 1:
            # gaps: cannot infer interval increments, keep 0 and report later
            out.append(Frame(cur.f, out[-1].fc))
            continue
        out.append(Frame(cur.f, out[-1].fc + ((cur.fc - prev.fc) & 0xFF)))
    return out


def _frames_from_state(path: Path, frames: int | None) -> list[Frame]:
    out: list[Frame] = []
    with path.open("r", errors="replace") as fh:
        for lineno, line in enumerate(fh, 1):
            line = line.strip()
            if not line:
                continue
            try:
                rec = json.loads(line)
                f = int(rec["f"])
            except (ValueError, KeyError, TypeError) as exc:
                die(f"{path}:{lineno}: not a Rust state record: {exc}")
            if frames is not None and f > frames:
                break
            zp = rec.get("w", {}).get("zp")
            if not isinstance(zp, str) or len(zp) < (FC_ADDR + 1) * 2:
                die(f"{path}:{lineno}: missing w.zp[$2D]")
            try:
                fc = int(zp[FC_ADDR * 2 : FC_ADDR * 2 + 2], 16)
            except ValueError:
                die(f"{path}:{lineno}: bad hex at w.zp[$2D]")
            out.append(Frame(f, fc))
    if not out:
        die(f"{path}: no state records")
    if out != sorted(out, key=lambda r: r.f):
        die(f"{path}: frames are not increasing")
    return out


def _parse_side(
    role: str,
    path: Path,
    frames: int | None,
    tsv_format: str | None,
    record_size: int | None,
    fc_offset: int,
) -> tuple[list[Frame], str]:
    suffix = path.suffix.lower()
    if suffix == ".jsonl":
        if tsv_format is not None:
            die(f"--{role}-format is only for TSV inputs")
        raw = _frames_from_state(path, frames)
        return _unwrap_fc(raw), "state-jsonl"
    if suffix in (".tsv", ".txt", ".log") or tsv_format is not None:
        return _frames_from_tsv(path, frames, tsv_format)
    if record_size is not None or suffix == ".bin":
        if tsv_format is not None:
            die(f"--{role}-format is only for TSV inputs")
        rs = record_size if record_size is not None else 2048
        raw = _frames_from_raw(path, rs, fc_offset, frames)
        return _unwrap_fc(raw), f"raw-record-{rs}-offset-0x{fc_offset:02X}"
    die(f"{path}: cannot infer input format; use .tsv/.jsonl/.bin or --record-size")


def _diff(a: list[Frame], b: list[Frame]) -> dict:
    am = {x.f: x.fc for x in a}
    bm = {x.f: x.fc for x in b}
    common = sorted(set(am) & set(bm))
    if not common:
        return {"first_diff": None, "common": 0, "rows": []}
    rows = []
    first = None
    prev_a = prev_b = 0
    for f in common:
        da = am[f] - am[common[0]]
        db = bm[f] - bm[common[0]]
        if first is None and da != db:
            first = f
        rows.append({"f": f, "fceux_cum": da, "rust_cum": db,
                     "fceux_delta": da - prev_a, "rust_delta": db - prev_b})
        prev_a, prev_b = da, db
    return {"first_diff": first, "common": len(common), "rows": rows}


def main(argv: Iterable[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--fceux", required=True, type=Path, help="FCEUX TSV or raw RAM dump")
    ap.add_argument("--rust", required=True, type=Path, help="Rust state JSONL or TSV")
    ap.add_argument("--frames", type=int, default=None, help="compare frames 1..N only")
    ap.add_argument("--fceux-format", choices=("cumulative", "delta"), default=None,
                    help="TSV count semantics (default: auto-detect)")
    ap.add_argument("--rust-format", choices=("cumulative", "delta"), default=None,
                    help="TSV count semantics (default: auto-detect)")
    ap.add_argument("--record-size", type=int, default=None,
                    help="FCEUX raw dump record size (default 2048 for .bin)")
    ap.add_argument("--fc-offset", type=lambda s: int(s, 0), default=FC_ADDR,
                    help="offset of $2D in a raw record (default 0x2D)")
    ap.add_argument("--json", action="store_true", help="emit JSON to stdout instead of a table")
    ap.add_argument("--out", type=Path, default=None, help="write JSON report to this file")
    args = ap.parse_args(list(argv) if argv is not None else None)

    if args.frames is not None and args.frames < 1:
        die("--frames must be >= 1")

    fa, famt = _parse_side("fceux", args.fceux, args.frames, args.fceux_format,
                           args.record_size, args.fc_offset)
    rb, rbmt = _parse_side("rust", args.rust, args.frames, args.rust_format,
                           args.record_size, args.fc_offset)
    d = _diff(fa, rb)
    totals = {
        "fceux": fa[-1].fc - fa[0].fc if fa else 0,
        "rust": rb[-1].fc - rb[0].fc if rb else 0,
    }
    report = {
        "schema": "fc-series/v1",
        "inputs": {
            "fceux": {"path": str(args.fceux), "format": famt, "rows": len(fa)},
            "rust": {"path": str(args.rust), "format": rbmt, "rows": len(rb)},
        },
        "frames": {
            "fceux": {"first": fa[0].f if fa else None, "last": fa[-1].f if fa else None},
            "rust": {"first": rb[0].f if rb else None, "last": rb[-1].f if rb else None},
        },
        "total_increment": totals,
        "first_diff": d["first_diff"],
        "common_frames": d["common"],
        "rows": d["rows"],
        "verdict": "equal" if totals["fceux"] == totals["rust"] and d["first_diff"] is None else "diff",
    }
    if args.out:
        args.out.parent.mkdir(parents=True, exist_ok=True)
        args.out.write_text(json.dumps(report, ensure_ascii=False, indent=2) + "\n")
    if args.json:
        print(json.dumps(report, ensure_ascii=False, indent=2))
    else:
        print("frame  fceux_cum  rust_cum  fceux_delta  rust_delta")
        for r in d["rows"]:
            print(f"{r['f']:5d}  {r['fceux_cum']:9d}  {r['rust_cum']:8d}  "
                  f"{r['fceux_delta']:11d}  {r['rust_delta']:10d}")
        print(f"total increment: fceux={totals['fceux']} rust={totals['rust']} "
              f"first_diff={d['first_diff']} verdict={report['verdict']}")
    return 0 if report["verdict"] == "equal" else 3


if __name__ == "__main__":
    raise SystemExit(main())
