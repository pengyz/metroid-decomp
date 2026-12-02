#!/usr/bin/env python3
"""首分歧报告：FCEUX RAM dump vs Rust state，逐字节差异 + 字段语义表。

输入
  --dump FCEUX `rams*.bin`：每帧 2048 字节（CPU RAM $0000-$07FF），
         第 1 帧在 offset 0，第 f 帧在 (f-1)*2048（见 docs/findings/tas-round23.md）。
  --rust `rust.state.jsonl`：每行 {"f":帧号,"w":{"zp":256B hex,"iram":1792B hex,...}}；
         `$0000-$00FF` 取 zp，`$0100-$07FF` 取 iram（iram 偏移 (addr-0x100)）。
  --table 字段表（#306 `data/status/divergence_fields.json`，缺省读该路径；
         文件不存在时全部字段标 `_todo_` 并告警，不猜名）。

输出：默认窗口 `$0400-$04FF`；人类可读表 + `--json`。
退出码：0 有/无差异都成功；2 输入/规格错误（缺文件、sha 不符、帧越界、缺帧且
        --require-all、坏 JSON）；3 Rust 侧无可比帧；4 表文件非法。
"""
from __future__ import annotations

import argparse
import hashlib
import json
import sys
from pathlib import Path

FRAME_BYTES = 2048
DEFAULT_TABLE = Path("data/status/divergence_fields.json")
WINDOW_DEFAULT = "0400-04FF"


def frame_page(dump: bytes, f: int) -> bytes:
    """第 f 帧的 2048 字节记录（f 从 1 开始）。"""
    return dump[(f - 1) * FRAME_BYTES : f * FRAME_BYTES]


def load_rust_state(path: Path) -> tuple[dict[int, dict[str, bytes]], list[int]]:
    """返回 (按帧号索引的 zp/iram 解码字节, 解析中跳过的坏行号)。"""
    rows: dict[int, dict[str, bytes]] = {}
    bad: list[int] = []
    with path.open(encoding="utf-8") as fh:
        for lineno, line in enumerate(fh, 1):
            line = line.strip()
            if not line:
                continue
            try:
                obj = json.loads(line)
                f = int(obj["f"])
                w = obj["w"]
                rows[f] = {
                    "zp": bytes.fromhex(w["zp"]),
                    "iram": bytes.fromhex(w["iram"]),
                }
            except (KeyError, ValueError, TypeError):
                bad.append(lineno)
    return rows, bad


def rust_byte(row: dict[str, bytes], addr: int) -> int | None:
    if addr < 0x100:
        zp = row["zp"]
        return zp[addr] if addr < len(zp) else None
    iram = row["iram"]
    idx = addr - 0x100
    return iram[idx] if idx < len(iram) else None


def load_table(path: Path | None) -> dict[int, dict]:
    """字段表：支持 {"fields": {...}} / 顶层字典 / 列表三种形态；键可写 0405/$0405。"""
    if path is None:
        return {}
    if not path.exists():
        print(f"[warn] 字段表不存在：{path}（全部字段标 _todo_，等 #306 落库）", file=sys.stderr)
        return {}
    try:
        raw = json.loads(path.read_text(encoding="utf-8"))
    except (OSError, json.JSONDecodeError) as exc:
        raise SystemExit_with(4, f"字段表非法：{path}: {exc}")

    entries: list = []
    if isinstance(raw, dict) and isinstance(raw.get("fields"), dict):
        for key, val in raw["fields"].items():
            item = dict(val) if isinstance(val, dict) else {"typed": str(val)}
            item.setdefault("addr", key)
            entries.append(item)
    elif isinstance(raw, dict):
        for key, val in raw.items():
            item = dict(val) if isinstance(val, dict) else {"typed": str(val)}
            item.setdefault("addr", key)
            entries.append(item)
    elif isinstance(raw, list):
        entries = raw
    else:
        raise SystemExit_with(4, f"字段表形态无法识别：{path}")

    table: dict[int, dict] = {}
    for item in entries:
        if not isinstance(item, dict) or "addr" not in item:
            raise SystemExit_with(4, f"字段表条目缺 addr：{item!r}")
        key = str(item["addr"]).strip().lower().replace("$", "")
        try:
            addr = int(key, 16)
        except ValueError:
            raise SystemExit_with(4, f"字段表 addr 非十六进制：{item['addr']!r}")
        table[addr] = item
    return table


class SystemExit_with(SystemExit):
    def __init__(self, code: int, message: str):
        super().__init__(code)
        self.message = message


def parse_window(text: str) -> tuple[int, int]:
    try:
        lo, hi = text.split("-")
        a, b = int(lo.strip().replace("$", ""), 16), int(hi.strip().replace("$", ""), 16)
    except ValueError:
        raise SystemExit_with(2, f"--window 需形如 0400-04FF：{text!r}")
    if not (0 <= a <= b <= 0x7FF):
        raise SystemExit_with(2, f"--window 越界：{text!r}")
    return a, b


def sha256_file(path: Path) -> str:
    h = hashlib.sha256()
    with path.open("rb") as fh:
        for chunk in iter(lambda: fh.read(1 << 20), b""):
            h.update(chunk)
    return h.hexdigest()


def report(dump_path: Path, rust_path: Path, table: dict[int, dict], window: tuple[int, int],
           start: int, frames: int | None, require_all: bool,
           dump_sha: str | None, rust_sha: str | None) -> dict:
    dump = dump_path.read_bytes()
    if len(dump) % FRAME_BYTES != 0:
        raise SystemExit_with(2, f"dump 长度 {len(dump)} 不是 {FRAME_BYTES} 的整数倍")
    total = len(dump) // FRAME_BYTES
    if start < 1:
        raise SystemExit_with(2, f"--start 从 1 开始：{start}")
    last = total if frames is None else start + frames - 1
    if start > total or last > total:
        raise SystemExit_with(2, f"帧范围 {start}..{last} 超出 dump 的 {total} 帧")
    if dump_sha and sha256_file(dump_path) != dump_sha.lower():
        raise SystemExit_with(2, f"--dump-sha 不符：actual={sha256_file(dump_path)}")

    rows, bad = load_rust_state(rust_path)
    if bad:
        raise SystemExit_with(2, f"rust.state.jsonl 有坏行：{bad[:5]}")
    if rust_sha and sha256_file(rust_path) != rust_sha.lower():
        raise SystemExit_with(2, f"--rust-sha 不符：actual={sha256_file(rust_path)}")

    req = list(range(start, last + 1))
    missing = [f for f in req if f not in rows]
    if missing and require_all:
        raise SystemExit_with(2, f"--require-all：rust 缺 {len(missing)} 帧，首缺 f{missing[0]}")
    compared = [f for f in req if f in rows]
    if not compared:
        raise SystemExit_with(3, f"Rust 侧无可比帧（要求 {req[0]}..{req[-1]}，rust 覆盖 {sorted(rows)[:1]}..{sorted(rows)[-1:] if rows else '空'}）")

    lo, hi = window
    per_frame: list[dict] = []
    first: dict | None = None
    for f in compared:
        rec = frame_page(dump, f)
        row = rows[f]
        diffs = []
        for addr in range(lo, hi + 1):
            emu = rec[addr]
            rust = rust_byte(row, addr)
            if rust is None:
                raise SystemExit_with(2, f"rust 行 f{f} 缺地址 ${addr:04X}（iram 长度不足）")
            if emu != rust:
                meta = table.get(addr, {})
                diffs.append({
                    "addr": f"${addr:04X}",
                    "emu": f"{emu:02X}",
                    "rust": f"{rust:02X}",
                    "typed": meta.get("typed", "_todo_"),
                    "module": meta.get("module", "_todo_"),
                    "owner": meta.get("owner", "_todo_"),
                    "ref": meta.get("ref", ""),
                })
        if diffs and first is None:
            first = {"frame": f, "bytes": diffs}
        per_frame.append({"frame": f, "diff_count": len(diffs), "diffs": diffs})

    trend = per_frame[-10:]
    return {
        "ok": first is None,
        "dump": str(dump_path),
        "dump_sha256": sha256_file(dump_path),
        "rust": str(rust_path),
        "rust_sha256": sha256_file(rust_path),
        "window": f"${lo:04X}-${hi:04X}",
        "frames_compared": len(compared),
        "frames_missing": missing,
        "first": first,
        "trend": [{"frame": t["frame"], "diff_count": t["diff_count"]} for t in trend],
        "table": str(DEFAULT_TABLE) if table else "",
    }


def print_human(rep: dict) -> None:
    print(f"窗口 {rep['window']}  比较 {rep['frames_compared']} 帧  缺 {len(rep['frames_missing'])} 帧")
    if rep["first"] is None:
        print("首分歧：无（窗口内逐字节全等）")
    else:
        fb = rep["first"]
        print(f"首分歧：f{fb['frame']}  {len(fb['bytes'])} 字节")
        print(f"{'addr':>6} {'emu':>4} {'rust':>5}  {'typed':<26} {'module':<18} owner")
        for b in fb["bytes"]:
            print(f"{b['addr']:>6} {b['emu']:>4} {b['rust']:>5}  {b['typed']:<26} {b['module']:<18} {b['owner']}")
        if any(b["typed"] == "_todo_" for b in fb["bytes"]):
            print("[warn] 有字段未映射（_todo_）：等 #306 的 data/status/divergence_fields.json 落库后用 --table 指过去")
    print("前 10 帧趋势（帧:差异字节数）：" + "  ".join(f"{t['frame']}:{t['diff_count']}" for t in rep["trend"]))


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--dump", required=True, type=Path)
    ap.add_argument("--rust", required=True, type=Path)
    ap.add_argument("--table", type=Path, default=None)
    # f1–f27 是上电初始化差异（BIOS 时长/首帧 RAM 清空），不是玩法分歧；#295 起
    # 所有首分歧口径都从 f28 起算。要连初始化一起看就显式 --start 1。
    ap.add_argument("--start", type=int, default=28)
    ap.add_argument("--frames", type=int, default=None)
    ap.add_argument("--window", default=WINDOW_DEFAULT)
    ap.add_argument("--require-all", action="store_true")
    ap.add_argument("--dump-sha", default=None)
    ap.add_argument("--rust-sha", default=None)
    ap.add_argument("--json", action="store_true")
    args = ap.parse_args(argv)

    try:
        if not args.dump.is_file():
            raise SystemExit_with(2, f"缺 dump：{args.dump}")
        if not args.rust.is_file():
            raise SystemExit_with(2, f"缺 rust state：{args.rust}")
        table_path = args.table if args.table is not None else (DEFAULT_TABLE if DEFAULT_TABLE.exists() else None)
        table = load_table(table_path)
        rep = report(args.dump, args.rust, table, parse_window(args.window), args.start,
                     args.frames, args.require_all, args.dump_sha, args.rust_sha)
    except SystemExit_with as exc:
        print(f"[error] {exc.message}", file=sys.stderr)
        return exc.code

    if args.json:
        print(json.dumps(rep, ensure_ascii=False, indent=2))
    else:
        print_human(rep)
    return 0


if __name__ == "__main__":
    sys.exit(main())
