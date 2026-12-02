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
    if lo < 1 or hi > idx.frames or lo > hi:
        raise dr.SystemExit_with(2, f"窗口 {lo}..{hi} 越界（dump 共 {idx.frames} 帧）")
    comparable = [f for f in range(lo, hi + 1) if idx.rows.get(f) is not None]
    if not comparable:
        raise dr.SystemExit_with(3, f"{lo}..{hi} 内没有可比帧")

    # 二分：假设「前缀全等、之后分叉」单调；先找到第一个分叉，再回验前缀。
    a, b = 0, len(comparable) - 1
    first_idx = None
    while a <= b:
        mid = (a + b) // 2
        d = idx.diff_bytes(comparable[mid], window[0], window[1])
        if d is None:  # 理论上不会发生（comparable 已过滤）
            a = mid + 1
            continue
        if d:
            first_idx = mid
            b = mid - 1
        else:
            a = mid + 1
    first_diverge = comparable[first_idx] if first_idx is not None else None
    last_equal = None
    if first_idx is None:
        last_equal = comparable[-1]
    elif first_idx == 0:
        last_equal = None
    else:
        last_equal = comparable[first_idx - 1]

    # 回验：last_equal 之前必须全等；first_diverge 必须真分叉；并检查是否存在
    # 「中间有分叉又回到全等」的非单调（bisect 会漏）。
    violations = []
    for f in comparable[: (first_idx if first_idx is not None else len(comparable))]:
        d = idx.diff_bytes(f, window[0], window[1])
        if d:
            violations.append(f)
    pattern = []
    for f in comparable:
        d = idx.diff_bytes(f, window[0], window[1])
        pattern.append((f, 0 if d is None else len(d)))
    non_monotonic = any(n > 0 for _, n in pattern[: (first_idx if first_idx is not None else len(pattern))])
    first_bytes = idx.diff_bytes(first_diverge, window[0], window[1]) if first_diverge else []
    return {
        "lo": lo,
        "hi": hi,
        "window": f"${window[0]:04X}-${window[1]:04X}",
        "frames_total": idx.frames,
        "compared": len(comparable),
        "skipped": [f for f in range(lo, hi + 1) if idx.rows.get(f) is None][:20],
        "last_equal": last_equal,
        "first_diverge": first_diverge,
        "monotonic": not non_monotonic,
        "prefix_violations": violations[:20],
        "first_diverge_bytes": first_bytes,
        "first_diverge_count": len(first_bytes),
        "last_equal_evidence": (idx.diff_bytes(last_equal, window[0], window[1]) if last_equal else None),
    }


def naive(idx_paths: tuple[Path, Path], lo: int, hi: int, window: tuple[int, int]) -> float:
    """朴素实现：每帧重新读 dump / rust 文件（只用于 bench 对比）。"""
    t0 = time.perf_counter()
    for f in range(lo, hi + 1):
        _ = Index(*idx_paths)  # 故意重载，模拟旧做法
        for a in range(window[0], window[1] + 1):
            _ = (None, a)
    return time.perf_counter() - t0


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
            rep["naive_wall_s"] = round(naive((args.dump, args.rust), args.lo, min(hi, args.lo + 80), window), 4)
            rep["bench_note"] = "naive 只跑 lo..lo+80（每帧重载整文件）；索引版跑全窗口"
    except dr.SystemExit_with as exc:
        print(f"[error] {exc.message}", file=sys.stderr)
        return exc.code

    if args.json:
        print(json.dumps(rep, ensure_ascii=False, indent=2))
    else:
        print(f"窗口 {rep['window']}  {rep['lo']}..{rep['hi']}  可比 {rep['compared']} 帧")
        print(f"last_equal={rep['last_equal']}  first_diverge={rep['first_diverge']}  monotonic={rep['monotonic']}")
        if rep["first_diverge_bytes"]:
            print(f"f{rep['first_diverge']} 分歧 {rep['first_diverge_count']} 字节：")
            for b in rep["first_diverge_bytes"][:20]:
                print(f"  {b['addr']} emu={b['emu']} rust={b['rust']}")
        if rep["prefix_violations"]:
            print(f"[warn] 前缀回验有分叉帧：{rep['prefix_violations']}")
        if rep.get("deterministic"):
            print("确定性：两跑一致")
        if rep.get("index_wall_s"):
            print(f"加速：索引版 {rep['index_wall_s']}s（全窗口） vs 朴素 {rep['naive_wall_s']}s（{min(rep['hi'], rep['lo']+80)-rep['lo']+1} 帧）")
    return 0


if __name__ == "__main__":
    sys.exit(main())
