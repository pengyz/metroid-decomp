#!/usr/bin/env python3
"""首分歧二分定位 + 确定性断言。

  --dump  FCEUX rams*.bin（2048B/帧）
  --rust  rust.state.jsonl（zp/iram）
  --lo/--hi  帧窗口（1 基；缺 rust 行的帧算 skipped，不算分叉）
  --window   比较页，默认 0400-04FF

输出 last_equal / first_diverge（若分叉不是单调前缀，monotonic=false 并给证据）。
--twice：同输入读两次并比对结果（与文件 sha）；--rust-b/--dump-b 可指第二份输入，
两跑不一致 → 退出码 5 并给差异摘要，绝不静默取一次。
--bench：额外跑一遍「逐帧重读文件」的朴素实现，打印两者 wall（证明加速不是只给结论）。
退出码：0 ok；2 输入/窗口错；3 无可比帧；5 确定性不一致。
"""
from __future__ import annotations

import argparse
import hashlib
import json
import sys
import time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import divergence_report as dr  # noqa: E402

FRAME_BYTES = 2048
DEFAULT_WINDOW = "0400-04FF"


def sha(path: Path) -> str:
    h = hashlib.sha256()
    with path.open("rb") as fh:
        for c in iter(lambda: fh.read(1 << 20), b""):
            h.update(c)
    return h.hexdigest()


class Index:
    """一次性载入：dump 全文件 + rust 行字典；之后所有比较只走内存。"""

    def __init__(self, dump_path: Path, rust_path: Path):
        self.dump = dump_path.read_bytes()
        if len(self.dump) % FRAME_BYTES:
            raise dr.SystemExit_with(2, f"dump 长度 {len(self.dump)} 不是 2048 的倍数")
        self.frames = len(self.dump) // FRAME_BYTES
        self.rows, bad = dr.load_rust_state(rust_path)
        if bad:
            raise dr.SystemExit_with(2, f"rust.state.jsonl 坏行：{bad[:5]}")

    def rust_page(self, f: int) -> bytes | None:
        row = self.rows.get(f)
        if row is None:
            return None
        buf = bytearray(FRAME_BYTES)
        for a in range(0x100):
            if a < len(row["zp"]):
                buf[a] = row["zp"][a]
        for i in range(FRAME_BYTES - 0x100):
            if i < len(row["iram"]):
                buf[0x100 + i] = row["iram"][i]
        return bytes(buf)

    def diff_bytes(self, f: int, lo: int, hi: int) -> list[dict] | None:
        """None = 该帧不可比（rust 缺行）。"""
        rp = self.rust_page(f)
        if rp is None:
            return None
        base = (f - 1) * FRAME_BYTES
        out = []
        for a in range(lo, hi + 1):
            e = self.dump[base + a]
            r = rp[a]
            if e != r:
                out.append({"addr": f"${a:04X}", "emu": f"{e:02X}", "rust": f"{r:02X}"})
        return out


def locate(idx: Index, lo: int, hi: int, window: tuple[int, int]) -> dict:
    """线性扫描求真实最早分叉；不假设「前缀全等」（非单调窗口也正确）。"""
    win_lo, win_hi = window
    if lo < 1 or lo > idx.frames:
        raise dr.SystemExit_with(2, f"lo={lo} 超出 1..{idx.frames}")
    if hi > idx.frames:
        raise dr.SystemExit_with(2, f"hi={hi} 超出 1..{idx.frames}")
    if lo > hi:
        raise dr.SystemExit_with(2, f"可比较帧为空：lo={lo} 超过 hi={hi}")
    pattern: list[tuple[int, bool]] = []
    skipped_in = []
    for f in range(lo, hi + 1):
        d = idx.diff_bytes(f, win_lo, win_hi)
        if d is None:
            skipped_in.append(f)
            continue
        pattern.append((f, not d))

    first_eq = next((i for i, (_, eq) in enumerate(pattern) if not eq), None)
    first_diverge = pattern[first_eq][0] if first_eq is not None else None
    # last_equal = 首个分叉之前的最后一个零差帧（与 first_diverge 配对；不是窗口内最后一个零差帧）
    pre = pattern[:first_eq] if first_eq is not None else pattern
    last_equal = pre[-1][0] if pre and pre[-1][1] else None
    holes = [f for f, eq in pattern if eq and first_diverge is not None and f > first_diverge]
    monotonic = not holes
    first_bytes = idx.diff_bytes(first_diverge, win_lo, win_hi) if first_diverge is not None else []
    return {
        "lo": lo, "hi": hi, "compared": len(pattern),
        "last_equal": last_equal, "first_diverge": first_diverge,
        "monotonic": monotonic, "status": "ok" if monotonic else "non_monotonic",
        "holes_after_first": holes[:20], "holes_after_first_count": len(holes),
        "first_diverge_bytes": first_bytes or [],
        "skipped": skipped_in[:20], "skipped_count": len(skipped_in),
        "window": f"{win_lo:04X}-{win_hi - 1:04X}",
        "method": "linear_scan",
    }


def naive(paths: tuple[Path, Path], lo: int, hi: int, window: tuple[int, int]) -> float:
    """朴素实现（对照用，不是执行路径）：每帧重读整份 dump 与 rust 状态。"""
    import time as _t
    dump_path, rust_path = paths
    win_lo, win_hi = window
    import divergence_report as _dr
    t0 = _t.perf_counter()
    for f in range(lo, hi + 1):
        page = dump_path.read_bytes()[(f - 1) * FRAME_BYTES:f * FRAME_BYTES]
        rows, _bad = _dr.load_rust_state(rust_path)
        if f not in rows:
            continue
        r = rows[f]
        rp = r["zp"][:256] + r["iram"][:1792]
        page[win_lo:win_hi] == rp[win_lo:win_hi]
    return _t.perf_counter() - t0


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description="首分歧二分定位 + 确定性断言")
    ap.add_argument("--dump", required=True, type=Path)
    ap.add_argument("--rust", required=True, type=Path)
    ap.add_argument("--dump-b", type=Path, default=None)
    ap.add_argument("--rust-b", type=Path, default=None)
    ap.add_argument("--lo", type=int, default=2)
    ap.add_argument("--hi", type=int, default=None)
    ap.add_argument("--window", default=DEFAULT_WINDOW)
    ap.add_argument("--twice", action="store_true", help="同一输入读两次并比对（确定性断言）")
    ap.add_argument("--bench", action="store_true", help="额外跑朴素实现并打印 wall 对比")
    ap.add_argument("--json", action="store_true")
    args = ap.parse_args(argv)
    try:
        for p in [args.dump, args.rust] + [x for x in (args.dump_b, args.rust_b) if x]:
            if not p.is_file():
                raise dr.SystemExit_with(2, f"缺文件：{p}")
        window = dr.parse_window(args.window)
        idx = Index(args.dump, args.rust)
        hi = args.hi if args.hi is not None else idx.frames
        t0 = time.perf_counter()
        rep = locate(idx, args.lo, hi, window)
        rep["wall_s"] = round(time.perf_counter() - t0, 4)
        rep["dump_sha256"] = sha(args.dump)
        rep["rust_sha256"] = sha(args.rust)

        if args.twice or args.dump_b or args.rust_b:
            idx2 = Index(args.dump_b or args.dump, args.rust_b or args.rust)
            rep2 = locate(idx2, args.lo, hi, window)
            keys = ("last_equal", "first_diverge", "monotonic")
            if {k: rep[k] for k in keys} != {k: rep2[k] for k in keys} or \
               sha(args.dump_b or args.dump) != rep["dump_sha256"] or \
               sha(args.rust_b or args.rust) != rep["rust_sha256"]:
                print("[error] 确定性断言失败：两跑结果不一致", file=sys.stderr)
                for k in keys:
                    print(f"  {k}: run1={rep[k]} run2={rep2[k]}", file=sys.stderr)
                print(f"  dump sha: {rep['dump_sha256'][:12]} vs {sha(args.dump_b or args.dump)[:12]}", file=sys.stderr)
                print(f"  rust sha: {rep['rust_sha256'][:12]} vs {sha(args.rust_b or args.rust)[:12]}", file=sys.stderr)
                return 5
            rep["deterministic"] = True
        if args.bench:
            t1 = time.perf_counter()
            idx2 = Index(args.dump, args.rust)  # 索引构建一次的成本
            locate(idx2, args.lo, hi, window)
            rep["index_wall_s"] = round(time.perf_counter() - t1, 4)
            rep["naive_wall_s"] = round(naive((args.dump, args.rust), args.lo, min(hi, args.lo + 12), window), 4)
            rep["bench_note"] = "naive 只跑 lo..lo+12（每帧重载整份 dump+rust 状态）；索引版跑全窗口"
    except dr.SystemExit_with as exc:
        print(f"[error] {exc.message}", file=sys.stderr)
        return exc.code

    if args.json:
        print(json.dumps(rep, ensure_ascii=False, indent=2))
    else:
        print(f"窗口 {rep['window']}  {rep['lo']}..{rep['hi']}  可比 {rep['compared']} 帧")
        print(f"last_equal={rep['last_equal']}  first_diverge={rep['first_diverge']}  monotonic={rep['monotonic']}")
        if rep["first_diverge_bytes"]:
            print(f"f{rep['first_diverge']} 分歧 {len(rep['first_diverge_bytes'])} 字节：")
            for b in rep["first_diverge_bytes"][:20]:
                print(f"  {b['addr']} emu={b['emu']} rust={b['rust']}")
        if rep["holes_after_first"]:
            print(f"[warn] 首个分叉之后仍有全等帧 {rep['holes_after_first_count']} 个：{rep['holes_after_first']}")
            print("[warn] 非单调窗口：first_diverge 已按线性扫描取真实最早分叉")
        if rep.get("deterministic"):
            print("确定性：两跑一致")
        if rep.get("index_wall_s"):
            print(f"加速：索引版 {rep['index_wall_s']}s（全窗口） vs 朴素 {rep['naive_wall_s']}s（{min(rep['hi'], rep['lo']+80)-rep['lo']+1} 帧）")
    return 0


if __name__ == "__main__":
    sys.exit(main())
