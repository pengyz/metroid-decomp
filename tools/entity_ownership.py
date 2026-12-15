#!/usr/bin/env python3
"""302 B 未建模字节 → 实体归属表（实体内存方案批次 0；批次 9 更正）。

背景：`data/status/nes_map.json` 的 `unmodeled`(197 B) + `undeclared`(153 B) = 350 B
是"没有任何 typed face 认领"的 RAM 字节。其中 **`$01D0-$01FF`（48 B）是 6502 硬件栈**
（`docs/spec/stack-face-0108.md` §0 段 C；`crates/game-core/src/memmap/stack_page_face.rs`
裁定：php/pha/jsr/rts 隐式写、Rust 侧无此栈、只能 ephemeral、留在 Undeclared），**不归任何实体**。
实体内存方案（`docs/design/entity-owned-memory-plan.md` §2.4）的实体分母因此是
**302 B = World 197 + Elevator 103 + Render 2**（Hud 0 B）。本工具把 302 B 逐段映射到实体，
并把 48 B 栈记入 `excluded`（不进 `entries`），并做三条机械对账：

1. **覆盖对账**：映射出的地址集合必须与 `nes_map.json` 的 unmodeled+undeclared **减去排除集**
   逐字节相等（漏一个字节或多一个字节都红）。
2. **排除对账**：`excluded` 的地址必须确实是 nes_map 的段、且与 `entries` 不相交。
3. **实体名对账**：实体名必须落在允许集内（`GameState` 字段名），防止臆造归属。

工具只做机械对账与生成，**不持有判定权**（AGENTS.md §2）：归属规则本身是设计决定，
落在本文件的 `RULES` 常量里，每条带证据指针（源码行号 / ram_map 常量）。

用法：
    python3 tools/entity_ownership.py --check   # 对账（门禁用，退出码 0/1/2）
    python3 tools/entity_ownership.py --write   # 重新生成 data/status/entity_ownership.json
    python3 tools/entity_ownership.py --list    # 打印归属表（人读）
"""

from __future__ import annotations

import argparse
import json
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
NES_MAP_REL = "data/status/nes_map.json"
OWNERSHIP_REL = "data/status/entity_ownership.json"

ALLOWED_ENTITIES = {"World", "Elevator", "Hud", "Render"}

# 非实体归属（排除集）：地址 → 理由。`$01D0-$01FF` 是 6502 硬件栈（ephemeral，见
# `docs/spec/stack-face-0108.md` §0 段 C 与 `crates/game-core/src/memmap/stack_page_face.rs` 的裁定），
# 不归任何实体、不进 `entries`，但仍在 nes_map 的 undeclared 里。
EXCLUDED_SPANS: dict[int, str] = {
    0x01D0: "6502 硬件栈（ephemeral）：docs/spec/stack-face-0108.md §0 段 C；crates/game-core/src/memmap/stack_page_face.rs 裁定留 Undeclared",
}

# 排除段必须恰为 6502 栈 $01D0-$01FF（48 B）——写死不变量，防止改 nes_map 段长/或换地址后静默接受
# （批次 9 复核 M4）。
STACK_SPAN: tuple[int, int] = (0x01D0, 48)

# 排除段的证据引用（不用 nes_map 段的旧 refs——旧的 `ui/hud.rs:47` 只是被推翻的旧依据）。
EXCLUDED_REFS: dict[int, tuple[str, ...]] = {
    0x01D0: (
        "docs/spec/stack-face-0108.md",
        "crates/game-core/src/memmap/stack_page_face.rs:3-37",
        "crates/game-core/src/memmap/nesmap.rs:340",
        "refs/m1disasm/SRC/prg7_engine.asm:233-241",
    ),
}

# 归属规则：起始地址 → (实体, 证据指针)。证据指针必须能在仓内复核。
RULES: dict[int, tuple[str, str]] = {
    0x0317: ("World", "crates/game-core/src/world/object.rs:11（OBJECTS_BASE=0x0300/SLOT_STRIDE=16；$0317 起 185 B = 对象池尾部门/子弹/道具）"),
    0x0033: ("World", "crates/game-core/src/world/room_ram.rs:162"),
    0x0037: ("World", "crates/game-core/src/world/room_ram.rs:162"),
    0x0039: ("World", "crates/game-core/src/world/room_ram.rs:162"),
    0x0049: ("World", "crates/game-core/src/memmap/ram_map.rs:75（SCROLL_DIR=$0049）"),
    0x004F: ("World", "crates/game-core/src/memmap/ram_map.rs:308（MAP_POS_Y=$004F）"),
    0x0050: ("World", "crates/game-core/src/memmap/ram_map.rs:307（MAP_POS_X=$0050）"),
    0x0051: ("World", "crates/game-core/src/memmap/ram_map.rs:326（SAMUS_SCR_X=$0051）"),
    0x0052: ("World", "crates/game-core/src/memmap/ram_map.rs:330（SAMUS_SCR_Y=$0052）"),
    0x00FC: ("World", "crates/game-core/src/world/camera/mod.rs:96"),
    0x00FD: ("World", "crates/game-core/src/world/camera/mod.rs:96"),
    0x0091: ("Elevator", "crates/game-core/src/world/elevator.rs:425"),
    0x0097: ("Elevator", "crates/game-core/src/world/elevator.rs:425（含 MotherBrain status $0098-$009F）"),
    0x00FE: ("Render", "crates/game-core/src/world/room_load.rs:32（PPUMASK_ZP）"),
}


def load_nes_map() -> dict:
    p = ROOT / NES_MAP_REL
    if not p.is_file():
        raise ValueError(f"{NES_MAP_REL} 不存在")
    return json.loads(p.read_text(encoding="utf-8"))


def build_entries(nes_map: dict) -> list[dict]:
    """把 nes_map.json 的 unmodeled+undeclared 逐段映射到实体（排除集跳过）。"""
    entries = []
    for kind in ("unmodeled", "undeclared"):
        for span in nes_map.get(kind, []):
            start = int(span["start"])
            length = int(span["len"])
            if start in EXCLUDED_SPANS:
                continue
            if start not in RULES:
                raise ValueError(f"地址 ${start:04X}（{length} B，{kind}）没有归属规则")
            entity, evidence = RULES[start]
            entries.append(
                {
                    "start": start,
                    "len": length,
                    "kind": kind,
                    "entity": entity,
                    "evidence": evidence,
                    "refs": span.get("refs", []),
                }
            )
    entries.sort(key=lambda e: e["start"])
    return entries


def build_excluded(nes_map: dict) -> list[dict]:
    """把 nes_map.json 里落入 EXCLUDED_SPANS 的段单独列出（不归实体）。"""
    excluded = []
    for kind in ("unmodeled", "undeclared"):
        for span in nes_map.get(kind, []):
            start = int(span["start"])
            if start in EXCLUDED_SPANS:
                length = int(span["len"])
                if (start, length) != STACK_SPAN:
                    raise ValueError(
                        f"排除段必须恰为 6502 栈 $01D0-$01FF（48 B），"
                        f"实际 ${start:04X} {length} B（{kind}）"
                    )
                excluded.append(
                    {
                        "start": start,
                        "len": length,
                        "kind": kind,
                        "reason": EXCLUDED_SPANS[start],
                        "refs": list(EXCLUDED_REFS.get(start, ())),
                    }
                )
    excluded.sort(key=lambda e: e["start"])
    return excluded


def coverage_bytes(entries: list[dict]) -> set[int]:
    out: set[int] = set()
    for e in entries:
        out.update(range(e["start"], e["start"] + e["len"]))
    return out


def excluded_bytes(nes_map: dict) -> set[int]:
    out: set[int] = set()
    for e in build_excluded(nes_map):
        out.update(range(e["start"], e["start"] + e["len"]))
    return out


def expected_bytes(nes_map: dict) -> set[int]:
    out: set[int] = set()
    for kind in ("unmodeled", "undeclared"):
        for span in nes_map.get(kind, []):
            out.update(range(int(span["start"]), int(span["start"]) + int(span["len"])))
    return out - excluded_bytes(nes_map)


def cmd_check() -> int:
    try:
        nes_map = load_nes_map()
        entries = build_entries(nes_map)
        excluded = build_excluded(nes_map)
    except ValueError as exc:
        print(f"错误: {exc}", file=sys.stderr)
        return 2

    cov = coverage_bytes(entries)
    exp = expected_bytes(nes_map)
    excl = excluded_bytes(nes_map)
    ok = True

    missing = sorted(exp - cov)
    extra = sorted(cov - exp)
    if missing:
        ok = False
        print(f"FAIL 覆盖缺口 {len(missing)} B: " + ", ".join(f"${a:04X}" for a in missing[:20]))
    if extra:
        ok = False
        print(f"FAIL 越界覆盖 {len(extra)} B: " + ", ".join(f"${a:04X}" for a in extra[:20]))
    if cov & excl:
        ok = False
        print(
            "FAIL 排除集与实体归属重叠 "
            + ", ".join(f"${a:04X}" for a in sorted(cov & excl)[:20])
        )

    # 每条排除规则必须真的命中 nes_map 的某段（防规则腐烂）
    for start in EXCLUDED_SPANS:
        if not any(e["start"] == start for e in excluded):
            ok = False
            print(f"FAIL 排除规则 ${start:04X} 未命中 nes_map 任何段")

    bad_entity = [e for e in entries if e["entity"] not in ALLOWED_ENTITIES]
    if bad_entity:
        ok = False
        for e in bad_entity:
            print(f"FAIL 实体名不在允许集: ${e['start']:04X} → {e['entity']}")

    by_entity: dict[str, int] = {}
    for e in entries:
        by_entity[e["entity"]] = by_entity.get(e["entity"], 0) + e["len"]
    total = sum(by_entity.values())
    if total != len(exp):
        ok = False
        print(f"FAIL 归属总字节 {total} != nes_map 实体归属总字节 {len(exp)}（未建模总字节减去排除集）")

    # 与已提交文件对账（若存在）
    p = ROOT / OWNERSHIP_REL
    if p.is_file():
        committed = json.loads(p.read_text(encoding="utf-8"))
        if committed.get("entries") != entries:
            ok = False
            print(f"FAIL {OWNERSHIP_REL} 与当前 nes_map.json 派生结果不一致（先跑 --write）")
        if committed.get("excluded") != excluded:
            ok = False
            print(f"FAIL {OWNERSHIP_REL} 的 excluded 与当前 nes_map.json 派生结果不一致（先跑 --write）")
        if committed.get("schema") != "entity-ownership-v2":
            ok = False
            print(f"FAIL {OWNERSHIP_REL} 的 schema {committed.get('schema')!r} != 'entity-ownership-v2'")
        if committed.get("total_bytes") != total:
            ok = False
            print(
                f"FAIL {OWNERSHIP_REL} 的 total_bytes {committed.get('total_bytes')!r} != 派生合计 {total}"
            )
    else:
        ok = False
        print(f"FAIL {OWNERSHIP_REL} 不存在（先跑 --write）")

    print(
        f"{'PASS' if ok else 'FAIL'} 实体归属：{len(exp)} B / {len(entries)} 段"
        f"（" + "、".join(f"{k} {v} B" for k, v in sorted(by_entity.items())) + "）"
        + f"；排除 {len(excl)} B"
    )
    return 0 if ok else 1


def cmd_write() -> int:
    try:
        nes_map = load_nes_map()
        entries = build_entries(nes_map)
        excluded = build_excluded(nes_map)
    except ValueError as exc:
        print(f"错误: {exc}", file=sys.stderr)
        return 2
    payload = {
        "schema": "entity-ownership-v2",
        "source": NES_MAP_REL,
        "total_bytes": sum(e["len"] for e in entries),
        "excluded": excluded,
        "entries": entries,
    }
    (ROOT / OWNERSHIP_REL).write_text(
        json.dumps(payload, ensure_ascii=False, indent=2) + "\n", encoding="utf-8"
    )
    print(
        f"已写入 {OWNERSHIP_REL}：{len(entries)} 段 / {payload['total_bytes']} B"
        f"（另排除 {sum(e['len'] for e in excluded)} B 栈）"
    )
    return 0


def cmd_list() -> int:
    try:
        nes_map = load_nes_map()
        entries = build_entries(nes_map)
    except ValueError as exc:
        print(f"错误: {exc}", file=sys.stderr)
        return 2
    print("| 起始 | 长度 | 类别 | 实体 | 证据 |")
    print("|---|---|---|---|---|")
    for e in entries:
        print(f"| `${e['start']:04X}` | {e['len']} | {e['kind']} | {e['entity']} | {e['evidence']} |")
    by_entity: dict[str, int] = {}
    for e in entries:
        by_entity[e["entity"]] = by_entity.get(e["entity"], 0) + e["len"]
    print()
    print("按实体合计：" + "、".join(f"{k} {v} B" for k, v in sorted(by_entity.items())))
    return 0


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description="302 B 实体归属字节（+48 B 栈排除）→ 实体归属表")
    g = ap.add_mutually_exclusive_group(required=True)
    g.add_argument("--check", action="store_true", help="对账（门禁用）")
    g.add_argument("--write", action="store_true", help="重新生成归属表 JSON")
    g.add_argument("--list", action="store_true", help="打印归属表")
    args = ap.parse_args(argv)
    if args.check:
        return cmd_check()
    if args.write:
        return cmd_write()
    return cmd_list()


if __name__ == "__main__":
    raise SystemExit(main())
