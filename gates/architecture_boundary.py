#!/usr/bin/env python3
# -*- coding: utf-8 -*-
"""architecture-boundary 门禁（阶段 1 WP1.1，宪章 §3.4）。

判据（单源在本文件；gates/cli.py 只调用本模块并注册门）：
- 扫描面：新 crate 源码（STRICT_DIRS，零命中硬检）；存量迁移目录（LEGACY_DIRS，按
  2026-12-16 快照基线只减不增，新条目/计数上涨 ⇒ FAIL）；`*.rs` 测试模块同样在扫描面内。
- 命中类型：
  · identifier：代码 token 内包含禁用标识符（大小写不敏感；注释与字符串字面量不参与）；
  · hex：十六进制整数字面量落在禁用地址区间（0x0000-0x07FF / 0x2000-0x2007 /
    0x4000-0x4017 / 0x6000-0xFFFF；`0x1_0002` 这类区间外值不命中，十进制不算）。
- 白名单：`data/status/architecture_boundary_allowlist.json`（仅非地址领域常量；条目带
  reason/evidence；本阶段初始为空，新增须独立 commit + 复核）。
- 豁免：pack-tool / game-tools / tools / 后端 crate（game-render-nes、game-audio-apu）
  （本门不扫描这些目录）；旧 game-core/game-leaf/game-oracle 已随 Task 8（2026-12-29）退役删除。
  依赖方向由 dependency-direction 唯一判定。
- 基线：`data/status/architecture_boundary_legacy_baseline.json`，只在显式
  `python3 gates/architecture_boundary.py --write-baseline` 下生成。
"""
from __future__ import annotations

import argparse
import json
import re
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent

STRICT_DIRS = (
    "crates/game-domain/src",
    "crates/game-engine/src",
    "crates/game-rules-nes/src",
    "crates/game-render/src",
    "crates/game-app/src",
)
LEGACY_DIRS = (
    "crates/game-platform/src",
    "crates/game-shell",
    "crates/game-data/src",
)

BANNED_IDENTIFIERS = (
    "read_ram", "write_ram", "read_wram", "write_wram", "memmap", "ram_map",
    "oam", "ppu", "vram", "wram", "nmi", "bank", "zero_page", "zeropage",
    "NesImage", "NesStorage", "NesMapped", "Manager", "apu", "pulse",
    "triangle", "noise", "duty_cycle", "length_counter",
)
ADDRESS_RANGES = ((0x0000, 0x07FF), (0x2000, 0x2007), (0x4000, 0x4017), (0x6000, 0xFFFF))

BASELINE_REL = Path("data/status/architecture_boundary_legacy_baseline.json")
ALLOWLIST_REL = Path("data/status/architecture_boundary_allowlist.json")
BASELINE_SCHEMA = "architecture-boundary-legacy-baseline-v1"
ALLOWLIST_SCHEMA = "architecture-boundary-allowlist-v1"
BASELINE_SNAPSHOT = "2026-12-16"

_IDENT_RE = re.compile(r"[A-Za-z_][A-Za-z0-9_]*")
_HEX_RE = re.compile(r"(?<![A-Za-z0-9_])0[xX][0-9A-Fa-f_]+")
_BANNED_LOWER = tuple((s.lower(), s) for s in BANNED_IDENTIFIERS)


def _code_without_comments_and_strings(text: str) -> str:
    """把 Rust 注释与字符串/字符字面量内容替换为空格（保留换行与长度）。"""
    out: list[str] = []
    i = 0
    n = len(text)

    def blank(seg: str) -> str:
        return "".join("\n" if ch == "\n" else " " for ch in seg)

    while i < n:
        c = text[i]
        # line comment
        if c == "/" and i + 1 < n and text[i + 1] == "/":
            j = text.find("\n", i)
            if j < 0:
                j = n
            out.append(blank(text[i:j]))
            i = j
            continue
        # nested block comment
        if c == "/" and i + 1 < n and text[i + 1] == "*":
            depth = 1
            j = i + 2
            while j < n and depth:
                if text.startswith("/*", j):
                    depth += 1
                    j += 2
                elif text.startswith("*/", j):
                    depth -= 1
                    j += 2
                else:
                    j += 1
            out.append(blank(text[i:j]))
            i = j
            continue
        # raw string: r"..." / r#"..."# / br#"..."# / cr#"..."#
        if c in ("r", "b", "c"):
            m = re.match(r'(?:b|c)?r(#*)"', text[i:])
            if m:
                hashes = m.group(1)
                close = '"' + hashes
                j = text.find(close, i + m.end())
                j = n if j < 0 else j + len(close)
                out.append(blank(text[i:j]))
                i = j
                continue
        # normal string literal
        if c == '"':
            j = i + 1
            while j < n:
                if text[j] == "\\":
                    j += 2
                    continue
                if text[j] == '"':
                    j += 1
                    break
                j += 1
            out.append(blank(text[i:j]))
            i = j
            continue
        # char literal vs lifetime
        if c == "'":
            if i + 1 < n and (text[i + 1] == "\\" or (i + 2 < n and text[i + 2] == "'")):
                j = i + 1
                if text[j] == "\\":
                    k = j + 1
                    if k < n and text[k] == "x":
                        k += 3
                    elif k < n and text[k] == "u":
                        e = text.find("}", k)
                        k = n if e < 0 else e + 1
                    else:
                        k += 1
                    if k < n and text[k] == "'":
                        j = k + 1
                    else:
                        # fall back: find closing quote on same line
                        e = text.find("'", j)
                        j = n if e < 0 or "\n" in text[j:e] else e + 1
                else:
                    j = i + 3 if i + 2 < n and text[i + 2] == "'" else i + 1
                out.append(blank(text[i:j]))
                i = j
                continue
            # lifetime or invalid: emit the quote and continue
            out.append(c)
            i += 1
            continue
        out.append(c)
        i += 1
    return "".join(out)


def _match_banned_identifier(token: str) -> str | None:
    low = token.lower()
    hit: tuple[int, str] | None = None
    for term_low, term in _BANNED_LOWER:
        if term_low in low and (hit is None or len(term_low) > hit[0]):
            hit = (len(term_low), term)
    return hit[1] if hit else None


def _scan_file(path: Path, rel_path: str) -> dict[tuple[str, str, str], int]:
    text = path.read_text(encoding="utf-8")
    code = _code_without_comments_and_strings(text)
    counts: dict[tuple[str, str, str], int] = {}
    for token in _IDENT_RE.findall(code):
        banned = _match_banned_identifier(token)
        if banned is not None:
            key = (rel_path, "identifier", banned)
            counts[key] = counts.get(key, 0) + 1
    for m in _HEX_RE.finditer(code):
        raw = m.group(0)[2:].replace("_", "")
        if not raw:
            continue
        try:
            value = int(raw, 16)
        except ValueError:
            continue
        for lo, hi in ADDRESS_RANGES:
            if lo <= value <= hi:
                key = (rel_path, "hex", f"0x{value:04X}")
                counts[key] = counts.get(key, 0) + 1
                break
    return counts


def _scan_dirs(root: Path, dirs: tuple[str, ...]) -> tuple[dict[tuple[str, str, str], int], list[str]]:
    counts: dict[tuple[str, str, str], int] = {}
    errors: list[str] = []
    for rel in dirs:
        base = root / rel
        if not base.exists():
            continue
        files = [base] if base.is_file() else sorted(base.rglob("*.rs"))
        for p in files:
            if not p.is_file() or p.suffix != ".rs":
                continue
            rel_path = p.relative_to(root).as_posix()
            try:
                file_counts = _scan_file(p, rel_path)
            except (OSError, UnicodeDecodeError) as exc:
                errors.append(f"读取失败 {rel_path}: {exc}")
                continue
            for key, count in file_counts.items():
                counts[key] = counts.get(key, 0) + count
    return counts, errors


def _in_dirs(path: str, dirs: tuple[str, ...]) -> bool:
    return any(path == d or path.startswith(d.rstrip("/") + "/") for d in dirs)


def _entries_from_counts(counts: dict[tuple[str, str, str], int]) -> list[dict]:
    return [
        {"path": path, "kind": kind, "value": value, "count": count}
        for (path, kind, value), count in sorted(counts.items())
    ]


def write_baseline(root: Path = ROOT) -> Path:
    """生成存量迁移目录当前快照基线（仅显式 CLI 调用；不要在其他路径自动调用）。"""
    counts, errors = _scan_dirs(Path(root), LEGACY_DIRS)
    if errors:
        raise RuntimeError("; ".join(errors))
    data = {
        "schema": BASELINE_SCHEMA,
        "snapshot": BASELINE_SNAPSHOT,
        "entries": _entries_from_counts(counts),
    }
    out = Path(root) / BASELINE_REL
    out.parent.mkdir(parents=True, exist_ok=True)
    out.write_text(json.dumps(data, ensure_ascii=False, indent=2, sort_keys=True) + "\n", encoding="utf-8")
    return out


def load_baseline(path: Path) -> dict[tuple[str, str, str], int]:
    """读取并校验存量基线；缺文件抛 FileNotFoundError，格式问题抛 ValueError。"""
    text = Path(path).read_text(encoding="utf-8")
    try:
        data = json.loads(text)
    except json.JSONDecodeError as exc:
        raise ValueError(f"基线不是合法 JSON: {exc}") from exc
    if not isinstance(data, dict):
        raise ValueError("基线顶层必须是对象")
    if data.get("schema") != BASELINE_SCHEMA:
        raise ValueError(f"基线 schema 必须是 {BASELINE_SCHEMA}")
    if not isinstance(data.get("snapshot"), str) or not data["snapshot"].strip():
        raise ValueError("基线 snapshot 必须是非空字符串")
    entries = data.get("entries")
    if not isinstance(entries, list):
        raise ValueError("基线 entries 必须是数组")
    out: dict[tuple[str, str, str], int] = {}
    for i, entry in enumerate(entries):
        if not isinstance(entry, dict):
            raise ValueError(f"基线 entries[{i}] 必须是对象")
        path_s = entry.get("path")
        kind = entry.get("kind")
        value = entry.get("value")
        count = entry.get("count")
        if not isinstance(path_s, str) or not path_s:
            raise ValueError(f"基线 entries[{i}].path 必须是非空字符串")
        if kind not in ("identifier", "hex"):
            raise ValueError(f"基线 entries[{i}].kind 必须是 identifier|hex")
        if not isinstance(value, str) or not value:
            raise ValueError(f"基线 entries[{i}].value 必须是非空字符串")
        if not isinstance(count, int) or isinstance(count, bool) or count <= 0:
            raise ValueError(f"基线 entries[{i}].count 必须是正整数")
        key = (path_s, kind, value)
        if key in out:
            raise ValueError(f"基线 entries[{i}] 重复: {key}")
        out[key] = count
    return out


def load_allowlist(path: Path) -> set[tuple[str, str, str]]:
    """读取并校验白名单；缺文件由调用方决定是否视为空白名单（本函数返回空集合）。"""
    if not Path(path).exists():
        return set()
    try:
        data = json.loads(Path(path).read_text(encoding="utf-8"))
    except json.JSONDecodeError as exc:
        raise ValueError(f"白名单不是合法 JSON: {exc}") from exc
    if not isinstance(data, dict):
        raise ValueError("白名单顶层必须是对象")
    if data.get("schema") != ALLOWLIST_SCHEMA:
        raise ValueError(f"白名单 schema 必须是 {ALLOWLIST_SCHEMA}")
    entries = data.get("entries")
    if not isinstance(entries, list):
        raise ValueError("白名单 entries 必须是数组")
    out: set[tuple[str, str, str]] = set()
    for i, entry in enumerate(entries):
        if not isinstance(entry, dict):
            raise ValueError(f"白名单 entries[{i}] 必须是对象")
        path_s = entry.get("path")
        kind = entry.get("kind")
        value = entry.get("value")
        reason = entry.get("reason")
        evidence = entry.get("evidence")
        if not isinstance(path_s, str) or not path_s:
            raise ValueError(f"白名单 entries[{i}].path 必须是非空字符串")
        if kind not in ("identifier", "hex"):
            raise ValueError(f"白名单 entries[{i}].kind 必须是 identifier|hex")
        if not isinstance(value, str) or not value:
            raise ValueError(f"白名单 entries[{i}].value 必须是非空字符串")
        if not isinstance(reason, str) or not reason.strip():
            raise ValueError(f"白名单 entries[{i}].reason 必须是非空字符串")
        if not isinstance(evidence, str) or not evidence.strip():
            raise ValueError(f"白名单 entries[{i}].evidence 必须是非空字符串")
        out.add((path_s, kind, value))
    return out


def evaluate_architecture_boundary(root: Path = ROOT) -> dict:
    """返回 {gate, state, problems, warnings, hits, counts}；任一问题 ⇒ FAIL。"""
    root = Path(root)
    problems: list[str] = []
    warnings: list[str] = []

    strict_counts, strict_errors = _scan_dirs(root, STRICT_DIRS)
    legacy_counts_raw, legacy_errors = _scan_dirs(root, LEGACY_DIRS)
    problems.extend(strict_errors)
    problems.extend(legacy_errors)

    allow_path = root / ALLOWLIST_REL
    allow: set[tuple[str, str, str]] = set()
    try:
        allow = load_allowlist(allow_path)
        if not allow_path.exists():
            warnings.append(f"白名单文件不存在，按空白名单处理: {allow_path}")
    except (OSError, ValueError) as exc:
        problems.append(f"architecture-boundary 白名单不可解析: {exc}")

    base_path = root / BASELINE_REL
    baseline: dict[tuple[str, str, str], int] = {}
    baseline_ok = False
    try:
        baseline = load_baseline(base_path)
        baseline_ok = True
    except FileNotFoundError:
        problems.append(f"缺少存量基线文件: {base_path}")
    except (OSError, ValueError) as exc:
        problems.append(f"存量基线不可解析: {exc}")

    strict_hits = {k: c for k, c in strict_counts.items() if k not in allow}
    legacy_hits = {k: c for k, c in legacy_counts_raw.items() if k not in allow}

    for (path, kind, value), count in sorted(strict_hits.items()):
        problems.append(f"严格目录命中 {path} [{kind}] {value} ×{count}")

    for (path, kind, value), count in sorted(baseline.items()):
        if _in_dirs(path, STRICT_DIRS):
            problems.append(f"基线含严格目录条目（只允许存量迁移目录）: {path} [{kind}] {value}")

    if baseline_ok:
        for key, count in sorted(legacy_hits.items()):
            path, kind, value = key
            base = baseline.get(key)
            if base is None:
                problems.append(f"存量目录新增命中 {path} [{kind}] {value} ×{count}")
            elif count > base:
                problems.append(f"存量基线计数上涨 {path} [{kind}] {value}: 当前 {count} > 基线 {base}")
            elif count < base:
                warnings.append(f"存量基线计数下降 {path} [{kind}] {value}: {count} < {base}")
        for key, base in sorted(baseline.items()):
            if key in allow:
                continue
            if key not in legacy_counts_raw:
                warnings.append(f"存量命中已消失 {key[0]} [{key[1]}] {key[2]}（基线 {base}）")

    state = "PASS" if not problems else "FAIL"
    return {
        "gate": "architecture-boundary",
        "state": state,
        "problems": problems,
        "warnings": warnings,
        "hits": {
            "strict": _entries_from_counts(strict_hits),
            "legacy": _entries_from_counts(legacy_hits),
        },
        "counts": {
            "strict": sum(strict_hits.values()),
            "legacy": sum(legacy_hits.values()),
            "baseline": len(baseline),
            "allowlist": len(allow),
        },
    }


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description="architecture-boundary 门禁")
    ap.add_argument("--root", default=str(ROOT), help="仓库根（默认本仓）")
    ap.add_argument("--write-baseline", action="store_true",
                    help="显式生成存量迁移目录快照基线（2026-12-16）")
    args = ap.parse_args(argv)
    root = Path(args.root)
    if args.write_baseline:
        path = write_baseline(root)
        print(f"已写入存量基线: {path}")
        return 0
    report = evaluate_architecture_boundary(root)
    print(json.dumps(report, ensure_ascii=False, indent=2))
    return 0 if report["state"] == "PASS" else 1


if __name__ == "__main__":
    raise SystemExit(main())
