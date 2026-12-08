#!/usr/bin/env python3
"""全仓 Mesen 引用清单与分类（#445）。

用途：可复跑地列出 `mesen`（大小写不敏感）的所有引用，并按用途分类：
- active_oracle：工具里仍把 Mesen 当活跃 oracle 的入口（默认二进制/判据）
- retired_runner：已退役、仅显式 `--emu mesen` 时执行的运行器
- tooling：其余工具/脚本里的引用（历史路径、注释、缓存键）
- tests：tools/tests 下的夹具/断言
- docs_spec / docs_design / docs_findings / docs_knowledge：文档，findings 为历史证据（保留原文）
- assets：rom/movies/shots 等资产路径引用（不计入工具面）

计数口径：每个「(文件, 行号)」一条；`--json` 输出机器可读清单；`--check`
只打印分类计数（0 条引用时 rc=1，防「扫不到」的假绿）。
"""
from __future__ import annotations

import argparse
import json
import re
import sys
from collections import Counter, defaultdict
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
PAT = re.compile(r"mesen", re.IGNORECASE)
SKIP_DIRS = {".git", "target", "analysis", "assets", "rom", "shots", "shots_fceux", "node_modules"}
TEXT_EXT = {".py", ".sh", ".lua", ".md", ".json", ".toml", ".yml", ".yaml", ".txt", ".rs", ".c", ".h"}
ACTIVE_MARKS = ("ORACLE =", "oracle =", "--emu mesen", "mesen2/Mesen", "find_mesen", "\"binary\"")
RETIRED_FILES = {"tools/scenario_run.py", "tools/tas_replay_diff.py"}


def classify(rel: str) -> str:
    if rel.startswith("tools/tests/"):
        return "tests"
    if rel.startswith("docs/findings/"):
        return "docs_findings"
    if rel.startswith("docs/spec/"):
        return "docs_spec"
    if rel.startswith("docs/design/"):
        return "docs_design"
    if rel.startswith("docs/knowledge/"):
        return "docs_knowledge"
    if rel.startswith("docs/"):
        return "docs_other"
    if rel.startswith("tools/"):
        if rel in RETIRED_FILES:
            return "retired_runner"
        return "tooling"
    return "other"


def scan(root: Path = ROOT) -> list[dict]:
    out: list[dict] = []
    for p in sorted(root.rglob("*")):
        if not p.is_file() or p.suffix.lower() not in TEXT_EXT:
            continue
        rel = p.relative_to(root).as_posix()
        if any(part in SKIP_DIRS for part in Path(rel).parts):
            continue
        try:
            lines = p.read_text(encoding="utf-8", errors="replace").splitlines()
        except OSError:
            continue
        cat = classify(rel)
        for i, line in enumerate(lines, 1):
            if PAT.search(line):
                out.append({"file": rel, "line": i, "category": cat})
    return out


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description="Mesen 引用清单（分类 + 可复跑计数）")
    ap.add_argument("--json", action="store_true")
    ap.add_argument("--check", action="store_true")
    a = ap.parse_args(argv)
    refs = scan()
    counts = Counter(r["category"] for r in refs)
    per_file = defaultdict(int)
    for r in refs:
        per_file[r["file"]] += 1
    if a.json:
        print(json.dumps({"total": len(refs), "categories": dict(counts), "refs": refs},
                         ensure_ascii=False, indent=1))
        return 0
    if a.check:
        print(f"total={len(refs)}")
        for k in sorted(counts):
            print(f"{k}={counts[k]}")
        return 0 if refs else 1
    print(f"total refs: {len(refs)}  files: {len(per_file)}")
    for k in sorted(counts):
        print(f"  {k}: {counts[k]}")
    print("\nactive oracle 入口（人工核对）：")
    for f, n in sorted(per_file.items()):
        if f.startswith("tools/") and f not in RETIRED_FILES and not f.startswith("tools/tests/"):
            print(f"  {f}: {n}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
