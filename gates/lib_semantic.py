#!/usr/bin/env python3
"""semantic-purity 词表口径（#380）：与 #379 普查同一 strip/term 实现。

口径（docs/design/nes-boundary-isolation.md §3.2）：
- 扫描 `crates/game-core/src/**/*.rs`；
- 去注释（`//`、`/* */`）与字符串/字符字面量；
- 标识符子串（不区分大小写）命中 `oam/ppu/nmi/vram/nametable/chr/scanline/mapper`；
- 十六进制字面量 `$2000-$2007`、`0x2000-0x2007` 归并为 `ppu_reg`；
- 排除测试文件（`/tests/`、`tests.rs`、`test_*.rs`）、`present-nes` 适配层与 `exempt` 列表。
"""

from __future__ import annotations

import os
import re
from pathlib import Path

TERMS = ("oam", "ppu", "nmi", "vram", "nametable", "chr", "scanline", "mapper", "ppu_reg")
SCAN_ROOT = Path("crates/game-core/src")
EXEMPT_PREFIXES = ("crates/present-nes", "crates/game-core/src/present_nes", "crates/game-present-nes")
TOK = re.compile(r"[A-Za-z_][A-Za-z0-9_]*|\$200[0-9A-Fa-f]|0x200[0-9A-Fa-f]")
_NOISE_SHORT = ("chr",)  # 单独的裸词也计（历史口径只统计「包含」）


def term_of(tok: str) -> str:
    """标识符按「词边界」命中 NES 词：词首/`_` 后/大小写转折处，避免 character/supply 这类误报。"""
    t = tok.lower()
    if t.startswith("$200") or t.startswith("0x200"):
        return "ppu_reg"
    for k in ("nametable", "scanline", "mapper", "oam", "ppu", "nmi", "vram", "chr"):
        pos = t.find(k)
        while pos >= 0:
            if pos == 0:
                return k
            prev = tok[pos - 1]
            cur = tok[pos]
            if prev == "_" or prev.isupper() or (cur.isupper() and prev.islower()):
                return k
            if pos + len(k) == len(t) and (prev == "_" or prev.isupper()):
                return k
            pos = t.find(k, pos + 1)
    return "other"


def strip_comments_strings(s: str) -> str:
    """把注释/字符串/字符字面量替换为空格（保留换行），与 census.py 同实现。"""
    out = []
    i = 0
    n = len(s)
    mode = "code"
    while i < n:
        c = s[i]
        c2 = s[i:i + 2]
        if mode == "code":
            if c2 == "//":
                mode = "line"; out.extend("  "); i += 2; continue
            if c2 == "/*":
                mode = "block"; out.extend("  "); i += 2; continue
            if c == '"':
                mode = "str"; out.append(" "); i += 1; continue
            if c == "'":
                j = i + 1
                if j < n and s[j] == "\\":
                    j += 2
                else:
                    j += 1
                if j < n and s[j] == "'":
                    out.extend(" " * (j - i + 1)); i = j + 1; continue
            out.append(c); i += 1
        elif mode == "line":
            if c == "\n":
                mode = "code"; out.append("\n")
            else:
                out.append(" ")
            i += 1
        elif mode == "block":
            if c2 == "*/":
                mode = "code"; out.extend("  "); i += 2
            else:
                out.append("\n" if c == "\n" else " "); i += 1
        else:  # str
            if c == "\\":
                out.extend("  "); i += 2; continue
            if c == '"':
                mode = "code"; out.append(" "); i += 1; continue
            out.append("\n" if c == "\n" else " "); i += 1
    return "".join(out)


def _is_test_file(rel: str, name: str) -> bool:
    return "/tests/" in rel or name in ("tests.rs",) or name.startswith("test_")


def _is_exempt(root: Path, path: Path, exempt: tuple[str, ...]) -> bool:
    rel = path.relative_to(root).as_posix()
    return any(rel == p or rel.startswith(p.rstrip("/") + "/") for p in exempt)


def census(root: Path, exempt: tuple[str, ...] = ()) -> tuple[dict[str, dict[str, int]], dict[str, int]]:
    """返回 (files, totals)：files 以 game-core/src 为根的 posix 相对路径。"""
    src = root / SCAN_ROOT
    files: dict[str, dict[str, int]] = {}
    totals: dict[str, int] = {t: 0 for t in TERMS}
    if not src.is_dir():
        return files, totals
    for dirpath, _dirnames, filenames in os.walk(src):
        for name in filenames:
            if not name.endswith(".rs"):
                continue
            path = Path(dirpath) / name
            rel = path.relative_to(src).as_posix()
            if _is_test_file(rel, name) or _is_exempt(root, path, exempt):
                continue
            code = strip_comments_strings(path.read_text(encoding="utf-8", errors="replace"))
            per: dict[str, int] = {}
            for m in TOK.finditer(code):
                t = term_of(m.group(0))
                if t == "other":
                    continue
                per[t] = per.get(t, 0) + 1
                totals[t] = totals.get(t, 0) + 1
            if per:
                files[rel] = per
    return files, totals


def load_baseline(path: Path) -> dict:
    import json
    data = json.loads(path.read_text(encoding="utf-8"))
    data.setdefault("files", {})
    data.setdefault("words", {})
    data.setdefault("terms", list(TERMS))
    data.setdefault("exempt", [])
    return data


def check(root: Path, baseline: dict) -> dict:
    """按 (file, term) only-shrink：新文件/新词/超量 → RED。"""
    exempt = tuple(EXEMPT_PREFIXES) + tuple(baseline.get("exempt", []))
    cur, totals = census(root, exempt)
    problems: list[str] = []
    for f, terms in sorted(cur.items()):
        for term, n in sorted(terms.items()):
            allowed = int(baseline["files"].get(f, {}).get(term, 0))
            if n > allowed:
                problems.append(f"{f}: {term} {n} > allow {allowed}（only-shrink）")
    for f in baseline["files"]:
        if f not in cur:
            pass  # 只减不增：文件清零是好事
    cur_total = sum(totals.values())
    base_total = int(baseline.get("total_hits", sum(
        sum(v.values()) for v in baseline["files"].values())))
    return {"files": cur, "totals": totals, "cur_total": cur_total,
            "base_total": base_total, "problems": problems,
            "state": "RED" if problems else "PASS"}


class BaselineGrowthError(Exception):
    """--write 只允许缩小基线；任何 (file,term) 增长都拒绝。"""

    def __init__(self, growth: list[str]):
        self.growth = growth
        super().__init__("基线只减不增：" + "；".join(growth))


def write_baseline(root: Path, path: Path, note: str, allow_grow: bool = False) -> dict:
    cur, totals = census(root, tuple(EXEMPT_PREFIXES))
    if path.exists() and not allow_grow:
        old = load_baseline(path)
        growth = []
        for f, terms in sorted(cur.items()):
            for t, n in sorted(terms.items()):
                allowed = int(old["files"].get(f, {}).get(t, 0))
                if n > allowed:
                    growth.append(f"{f}: {t} {n} > {allowed}")
        if growth:
            raise BaselineGrowthError(growth)
    import json
    data = {
        "schema": "semantic-purity-baseline/v2",
        "note": note,
        "terms": list(TERMS),
        "exempt": [],
        "total_files": len(cur),
        "total_hits": sum(totals.values()),
        "words": {t: totals.get(t, 0) for t in TERMS},
        "files": cur,
    }
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(json.dumps(data, ensure_ascii=False, indent=2, sort_keys=True) + "\n",
                    encoding="utf-8")
    return data
