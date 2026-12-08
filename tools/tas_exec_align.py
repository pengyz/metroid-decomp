#!/usr/bin/env python3
"""#446 执行轴对齐（locator only）。

只读 `emu/frames.jsonl` 与 `rust.state.jsonl`，按 #444 清单 §2 的「状态向量」
做 cost alignment（match 0 / mismatch 1 / 单侧跳 1），吸收 lag 后给出首个
状态不匹配；不改变 `tas_replay_diff.py` 的帧轴判据、不进 baseline。

状态向量（B 级映射，见 docs/findings/tas-align-impl.md）：
  area=$74、y=$030D、x=$030E、scrollX=$FC-$FD、MR=$1E、room=$5A
不包含 $2D/$0405/敌人槽（它们是整页/相位判据，放进来会退化成第二套整页判据）。

输入格式（两种都支持，按行 JSON）：
  1) 平铺字段：{"f":N,"area":..,"y":..,"x":..,"sx":..,"mr":..,"room":..}
  2) 页 HEX：{"f":N,"w":{"zp":"<256B hex>","iram":"<0x0300 起 hex>"}}
     - emu 侧 iram 从 $0300 起（DMA 落盘语义）
     - rust.state.jsonl 的 iram 从 $0100 起（1792B），$030D/$030E 偏移为 0x20D/0x20E

退出码：0 identical / 3 lag_only / 1 divergent|truncated|flag_over_budget / 2 输入错。
输出：verdict、first_unmatched、lag_events/lag_frames/lag_fraction、
truncated_missing/truncated_extra、locator_only=true。
"""
from __future__ import annotations

import argparse
import json
import sys
from pathlib import Path

DEFAULT_BAND = 8
DEFAULT_MAX_LAG_FRACTION = 0.05
FIELDS = ("area", "y", "x", "sx", "mr", "room")


class AlignError(Exception):
    pass


def _hexbyte(page: bytes, addr: int, base: int) -> int:
    off = addr - base
    if not (0 <= off < len(page)):
        raise AlignError(f"页内偏移越界: addr=0x{addr:04X} base=0x{base:04X} len={len(page)}")
    return page[off]


def parse_emu_row(row: dict) -> tuple[int, tuple[int, ...]]:
    f = row.get("f")
    if not isinstance(f, int):
        raise AlignError("emu 行缺 f")
    if all(k in row for k in FIELDS):
        return f, tuple(int(row[k]) & 0xFF for k in FIELDS)
    w = row.get("w") or {}
    zp_hex = w.get("zp")
    iram_hex = w.get("iram")
    if not zp_hex or not iram_hex:
        raise AlignError("emu 行需平铺字段或 w.zp+w.iram（$0300 起）")
    zp = bytes.fromhex(zp_hex)
    iram = bytes.fromhex(iram_hex)
    return f, (
        _hexbyte(zp, 0x74, 0x00),
        _hexbyte(iram, 0x030D, 0x0300),
        _hexbyte(iram, 0x030E, 0x0300),
        _hexbyte(zp, 0xFC, 0x00) | (_hexbyte(zp, 0xFD, 0x00) << 8),
        _hexbyte(zp, 0x1E, 0x00),
        _hexbyte(zp, 0x5A, 0x00),
    )


def parse_rust_row(row: dict) -> tuple[int, tuple[int, ...]]:
    f = row.get("f")
    if not isinstance(f, int):
        raise AlignError("rust 行缺 f")
    if all(k in row for k in FIELDS):
        return f, tuple(int(row[k]) & 0xFF for k in FIELDS)
    w = row.get("w") or {}
    zp_hex = w.get("zp")
    iram_hex = w.get("iram")
    if not zp_hex or not iram_hex:
        raise AlignError("rust 行需平铺字段或 w.zp+w.iram（$0100 起）")
    zp = bytes.fromhex(zp_hex)
    iram = bytes.fromhex(iram_hex)
    # rust.state.jsonl 的 iram 默认从 $0100 起（1792B）；测试/裁剪输入可能只给 $0300 起 256B。
    base = 0x0100 if len(iram) >= 0x700 else 0x0300
    return f, (
        _hexbyte(zp, 0x74, 0x00),
        _hexbyte(iram, 0x030D, base),
        _hexbyte(iram, 0x030E, base),
        _hexbyte(zp, 0xFC, 0x00) | (_hexbyte(zp, 0xFD, 0x00) << 8),
        _hexbyte(zp, 0x1E, 0x00),
        _hexbyte(zp, 0x5A, 0x00),
    )


def load_rams(path: Path, frames: int | None = None) -> list[tuple[int, tuple[int, ...]]]:
    """从 FCEUX 原始 rams.bin（2048B/帧、无头，帧 k 对应 f=k+1）取状态向量。"""
    if not path.is_file():
        raise AlignError(f"--emu-rams 不存在: {path}")
    data = path.read_bytes()
    if len(data) % 2048 != 0:
        raise AlignError(f"--emu-rams 长度不是 2048 的整数倍: {len(data)}")
    total = len(data) // 2048
    if frames is not None:
        total = min(total, frames)
    if total <= 0:
        raise AlignError("--emu-rams 为空")
    out: list[tuple[int, tuple[int, ...]]] = []
    for k in range(total):
        page = data[k * 2048:(k + 1) * 2048]
        out.append((k + 1, (
            page[0x74],
            page[0x030D],
            page[0x030E],
            page[0xFC] | (page[0xFD] << 8),
            page[0x1E],
            page[0x5A],
        )))
    return out


def load_jsonl(path: Path, parser) -> list[tuple[int, tuple[int, ...]]]:
    if not path.is_file():
        raise AlignError(f"输入不存在: {path}")
    out: list[tuple[int, tuple[int, ...]]] = []
    with path.open("r", encoding="utf-8") as fh:
        for lineno, line in enumerate(fh, 1):
            line = line.strip()
            if not line:
                continue
            try:
                row = json.loads(line)
            except json.JSONDecodeError as exc:
                raise AlignError(f"{path}:{lineno} 不是合法 JSON: {exc}") from exc
            out.append(parser(row))
    if not out:
        raise AlignError(f"输入为空: {path}")
    out.sort(key=lambda x: x[0])
    return out


def _field_diff(a: tuple[int, ...], b: tuple[int, ...]) -> list[dict]:
    return [
        {"field": name, "emu": av, "rust": bv}
        for name, av, bv in zip(FIELDS, a, b)
        if av != bv
    ]


def _lcs_pairs(emu: list[tuple[int, tuple[int, ...]]],
               rust: list[tuple[int, tuple[int, ...]]],
               band: int) -> list[tuple[int, int]]:
    """按状态向量相等求带窗口的 LCS（精确锚点）。"""
    n, m = len(emu), len(rust)
    width = max(band, abs(n - m)) + 1
    prev: dict[int, int] = {0: 0}
    back: list[dict[int, str]] = []
    for i in range(1, n + 1):
        cur: dict[int, int] = {}
        bk: dict[int, str] = {}
        for j in range(max(0, i - width), min(m, i + width) + 1):
            best = prev.get(j, 0)
            choice = "up"
            if j > 0 and (j - 1) in prev and emu[i - 1][1] == rust[j - 1][1]:
                v = prev[j - 1] + 1
                if v > best:
                    best, choice = v, "diag"
            if (j - 1) in cur and cur[j - 1] > best:
                best, choice = cur[j - 1], "left"
            cur[j] = best
            bk[j] = choice
        prev = cur
        back.append(bk)
    pairs: list[tuple[int, int]] = []
    i, j = n, m
    for idx in range(n, 0, -1):
        choice = back[idx - 1].get(j)
        if choice is None:
            break
        if choice == "diag":
            pairs.append((idx - 1, j - 1))
            i, j = idx - 1, j - 1
        elif choice == "left":
            j -= 1
        else:
            i -= 1
    pairs.reverse()
    return pairs


def align(emu: list[tuple[int, tuple[int, ...]]], rust: list[tuple[int, tuple[int, ...]]],
          band: int = DEFAULT_BAND) -> dict:
    """LCS 锚点 + 段内配对；返回 pairs/skip 与 lag 统计。

    段内规则：两侧等长则逐帧配对（不等即 mismatch）；一侧更长则多出的帧记
    skip（lag/多余）；这样 lag 优先被吸收，真实分歧仍报 first_unmatched。
    """
    n, m = len(emu), len(rust)
    anchors = _lcs_pairs(emu, rust, band)
    pairs: list[tuple[int, int]] = []
    skips_emu: list[int] = []
    skips_rust: list[int] = []
    prev_i = prev_j = 0
    for ai, aj in anchors:
        a_len, b_len = ai - prev_i, aj - prev_j
        common = min(a_len, b_len)
        for k in range(common):
            pairs.append((prev_i + k, prev_j + k))
        skips_emu.extend(range(prev_i + common, ai))
        skips_rust.extend(range(prev_j + common, aj))
        pairs.append((ai, aj))
        prev_i, prev_j = ai + 1, aj + 1
    a_len, b_len = n - prev_i, m - prev_j
    common = min(a_len, b_len)
    for k in range(common):
        pairs.append((prev_i + k, prev_j + k))
    skips_emu.extend(range(prev_i + common, n))
    skips_rust.extend(range(prev_j + common, m))
    first = None
    for ei, ri in pairs:
        d = _field_diff(emu[ei][1], rust[ri][1])
        if d:
            first = {"emu_frame": emu[ei][0], "rust_frame": rust[ri][0], "diff": d}
            break
    last_e = emu[-1][0] if emu else 0
    last_r = rust[-1][0] if rust else 0
    truncated_extra = max(0, last_e - last_r) if last_e - last_r > DEFAULT_BAND else 0
    truncated_missing = max(0, last_r - last_e) if last_r - last_e > DEFAULT_BAND else 0
    lag_frames = sorted(emu[k][0] for k in skips_emu)
    return {
        "pairs": pairs,
        "first_unmatched": first,
        "lag_events": len(skips_emu),
        "lag_frames": lag_frames,
        "lag_fraction": round(len(skips_emu) / max(1, n), 6),
        "skipped_rust": sorted(rust[k][0] for k in skips_rust),
        "truncated_missing": truncated_missing,
        "truncated_extra": truncated_extra,
    }


def classify_stage(prev: tuple[int, ...] | None, cur: tuple[int, ...]) -> str:
    """B 级分段口径：area 变化=load；MR!=3=not_ready；位置变化=move；否则 spawn。"""
    if prev is None or prev[0] != cur[0]:
        return "load"
    if cur[4] != 3:
        return "not_ready"
    if prev[1] != cur[1] or prev[2] != cur[2] or prev[3] != cur[3]:
        return "move"
    return "spawn"


def segment_report(emu: list[tuple[int, tuple[int, ...]]]) -> list[dict]:
    segs: list[dict] = []
    cur = None
    for i, (f, v) in enumerate(emu):
        prev_v = emu[i - 1][1] if i > 0 else None
        stage = classify_stage(prev_v, v)
        if cur is None or stage == "load" or cur["stage"] != stage:
            cur = {"start_frame": f, "end_frame": f, "stage": stage,
                   "area": v[0], "room": v[5], "frames": 1}
            segs.append(cur)
        else:
            cur["end_frame"] = f
            cur["frames"] += 1
    return segs


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description="执行轴对齐（locator only，#446）")
    src = ap.add_mutually_exclusive_group(required=True)
    src.add_argument("--emu", type=Path, help="emu 向量 JSONL（平铺字段或 w.zp+w.iram）")
    src.add_argument("--emu-rams", type=Path, help="FCEUX 原始 rams.bin（2048B/帧，帧 k=f=k+1）")
    ap.add_argument("--rust", required=True, type=Path)
    ap.add_argument("--frames", type=int, default=None, help="只比前 N 帧（两侧同限）")
    ap.add_argument("--start", type=int, default=1, help="只比 f>=start（两侧同限，默认 1）")
    ap.add_argument("--anchor-first-engine", action="store_true",
                    help="从两侧首个 MR==3（GameEngine）起对齐（等价 #323 锚点），丢弃之前 boot 前缀")
    ap.add_argument("--rust-shift", type=int, default=0,
                    help="把 rust 帧号加该偏移再对齐（-1=按 #323：rust f 对应 emu f+1）")
    ap.add_argument("--band", type=int, default=DEFAULT_BAND)
    ap.add_argument("--max-lag-fraction", type=float, default=DEFAULT_MAX_LAG_FRACTION)
    ap.add_argument("--segments", action="store_true", help="附带 B 级分段报告")
    ap.add_argument("--json", type=Path, default=None)
    args = ap.parse_args(argv)
    try:
        emu = (load_rams(args.emu_rams, args.frames) if args.emu_rams
               else load_jsonl(args.emu, parse_emu_row))
        rust = load_jsonl(args.rust, parse_rust_row)
        if args.frames is not None:
            rust = [r for r in rust if r[0] <= args.frames]
        if args.rust_shift:
            rust = [(f + args.rust_shift, v) for f, v in rust]
        if args.anchor_first_engine:
            def first_engine(seq):
                for f, v in seq:
                    if v[4] == 3:
                        return f
                raise AlignError("找不到 MR==3 的帧，无法 anchor")
            e0, r0 = first_engine(emu), first_engine(rust)
            emu = [x for x in emu if x[0] >= e0]
            rust = [x for x in rust if x[0] >= r0]
            print(f"exec-align anchor: emu={e0} rust={r0}", file=sys.stderr)
        if args.start > 1:
            emu = [e for e in emu if e[0] >= args.start]
            rust = [r for r in rust if r[0] >= args.start]
        res = align(emu, rust, band=args.band)
    except AlignError as exc:
        print(f"exec-align: {exc}", file=sys.stderr)
        return 2
    truncated = res["truncated_missing"] > 0 or res["truncated_extra"] > 0
    over_budget = res["lag_fraction"] > args.max_lag_fraction
    if truncated:
        verdict = "truncated"
    elif res["first_unmatched"]:
        verdict = "divergent"
    elif over_budget:
        verdict = "lag_over_budget"
    elif res["lag_events"] > 0:
        verdict = "lag_only"
    else:
        verdict = "identical"
    payload = {
        "tool": "tas_exec_align",
        "version": 1,
        "locator_only": True,
        "note": "执行轴只做定位；等价仍看 $0100-$07FF 整页逐字节判据（L1）",
        "verdict": verdict,
        "frames": {"emu": len(emu), "rust": len(rust)},
        "state_vector": list(FIELDS),
        "band": args.band,
        "max_lag_fraction": args.max_lag_fraction,
        "lag_events": res["lag_events"],
        "lag_frames": res["lag_frames"],
        "lag_fraction": res["lag_fraction"],
        "first_unmatched": res["first_unmatched"],
        "truncated_missing": res["truncated_missing"],
        "truncated_extra": res["truncated_extra"],
        "skipped_rust_frames": res["skipped_rust"],
    }
    if args.segments:
        payload["segments"] = segment_report(emu)
    if args.json:
        args.json.parent.mkdir(parents=True, exist_ok=True)
        args.json.write_text(json.dumps(payload, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
    print(json.dumps(payload, ensure_ascii=False))
    return {"identical": 0, "lag_only": 3}.get(verdict, 1)


if __name__ == "__main__":
    raise SystemExit(main())
