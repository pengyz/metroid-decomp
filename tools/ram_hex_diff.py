#!/usr/bin/env python3
"""ram.hex 逐字节比对（oracle 腿的 RAM 面）。

背景：`rust_screenshot`（rust 侧）与 `scenario_capture.lua`（emu 侧）都会产出 `*.ram.hex`
（0x800 B = 2KB RAM 的 hex 串），但仓内**没有任何工具**把两者逐字节比对——L4 只比像素，
所以"运行等价（RAM 逐字节一致）"这条判据一直是手工比对、不可复现。

本工具只做**比对与报告**，不持有判定权（判定在 `gates/`，AGENTS.md §2）：
- 退出码 0 = 逐字节一致；1 = 有差异；2 = 输入错误（缺文件/长度不符/非法 hex）。
- 差异按地址升序输出，默认最多 40 条，`--limit 0` 不截断。
- `--json` 输出机器可读结果（供 gates/ 或其他工具消费）。

用法：
    python3 tools/ram_hex_diff.py A.ram.hex B.ram.hex
    python3 tools/ram_hex_diff.py A.ram.hex B.ram.hex --limit 0 --json
"""

from __future__ import annotations

import argparse
import json
import sys
from pathlib import Path

RAM_LEN = 0x800  # 2KB RAM（$0000-$07FF）


def parse_hex(text: str, path: str) -> bytes:
    """把 ram.hex 文本解析成字节串：容忍空白/换行，允许 `0x` 前缀与 `:` 分隔。"""
    cleaned = []
    for line in text.splitlines():
        line = line.split("//", 1)[0].split("#", 1)[0]
        cleaned.append(line)
    blob = "".join(cleaned)
    for ch in ("0x", "0X", ":", ",", " ", "\t", "\r"):
        blob = blob.replace(ch, "")
    if len(blob) % 2 != 0:
        raise ValueError(f"{path}: hex 长度 {len(blob)} 为奇数")
    try:
        return bytes.fromhex(blob)
    except ValueError as exc:  # 非法字符
        raise ValueError(f"{path}: 非法 hex（{exc}）") from exc


def load(path: str) -> bytes:
    p = Path(path)
    if not p.is_file():
        raise ValueError(f"{path}: 文件不存在")
    data = parse_hex(p.read_text(encoding="utf-8", errors="replace"), path)
    if len(data) != RAM_LEN:
        raise ValueError(
            f"{path}: 长度 {len(data)} B，应为 {RAM_LEN} B（2KB RAM）"
        )
    return data


def diff(a: bytes, b: bytes) -> list[dict]:
    out = []
    for i in range(RAM_LEN):
        if a[i] != b[i]:
            out.append({"addr": i, "a": a[i], "b": b[i]})
    return out


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description="ram.hex 逐字节比对")
    ap.add_argument("a", help="基准 ram.hex（如 emu 侧）")
    ap.add_argument("b", help="对照 ram.hex（如 rust 侧）")
    ap.add_argument("--limit", type=int, default=40, help="最多打印多少条差异（0=不截断）")
    ap.add_argument("--json", action="store_true", help="输出 JSON")
    args = ap.parse_args(argv)

    try:
        a = load(args.a)
        b = load(args.b)
    except ValueError as exc:
        print(f"错误: {exc}", file=sys.stderr)
        return 2

    diffs = diff(a, b)
    if args.json:
        print(
            json.dumps(
                {
                    "a": args.a,
                    "b": args.b,
                    "ram_len": RAM_LEN,
                    "diff_count": len(diffs),
                    "diffs": diffs,
                    "verdict": "identical" if not diffs else "diff",
                },
                ensure_ascii=False,
                indent=2,
            )
        )
    else:
        print(f"比对面 {RAM_LEN} B；差异 {len(diffs)} 处")
        shown = diffs if args.limit == 0 else diffs[: args.limit]
        for d in shown:
            print(f"  ${d['addr']:04X}: {d['a']:02X} != {d['b']:02X}")
        if args.limit and len(diffs) > args.limit:
            print(f"  …另有 {len(diffs) - args.limit} 处（--limit 0 看全部）")

    return 0 if not diffs else 1


if __name__ == "__main__":
    raise SystemExit(main())
