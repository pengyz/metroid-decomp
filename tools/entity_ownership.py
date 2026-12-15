#!/usr/bin/env python3
"""350 B 未建模字节 → 实体归属表（实体内存方案批次 0）。

背景：`data/status/nes_map.json` 的 `unmodeled`(197 B) + `undeclared`(153 B) = 350 B
是"没有任何 typed face 认领"的 RAM 字节。实体内存方案
（`docs/design/entity-owned-memory-plan.md` §2.4）要求**每个字节都有实体字段**，
而不是"直通/边界 scratch"。本工具把 350 B 逐段映射到实体，并做两条机械对账：

1. **覆盖对账**：映射出的地址集合必须与 `nes_map.json` 的 unmodeled+undeclared **逐字节相等**
   （漏一个字节或多一个字节都红）。
2. **实体名对账**：实体名必须落在允许集内（`GameState` 字段名），防止臆造归属。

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
    0x01D0: ("Hud", "crates/game-core/src/ui/hud.rs:47（读 $010A/$010B 写 $0200+x）"),
    0x00FE: ("Render", "crates/game-core/src/world/room_load.rs:32（PPUMASK_ZP）"),
}


def load_nes_map() -> dict:
    p = ROOT / NES_MAP_REL
    if not p.is_file():
        raise ValueError(f"{NES_MAP_REL} 不存在")
    return json.loads(p.read_text(encoding="utf-8"))


def build_entries(nes_map: dict) -> list[dict]:
    """把 nes_map.json 的 unmodeled+undeclared 逐段映射到实体。"""
    entries = []
    for kind in ("unmodeled", "undeclared"):
        for span in nes_map.get(kind, []):
            start = int(span["start"])
            length = int(span["len"])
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


def coverage_bytes(entries: list[dict]) -> set[int]:
    out: set[int] = set()
    for e in entries:
        out.update(range(e["start"], e["start"] + e["len"]))
    return out


def expected_bytes(nes_map: dict) -> set[int]:
    out: set[int] = set()
    for kind in ("unmodeled", "undeclared"):
        for span in nes_map.get(kind, []):
            out.update(range(int(span["start"]), int(span["start"]) + int(span["len"])))
    return out


def cmd_check() -> int:
    try:
        nes_map = load_nes_map()
        entries = build_entries(nes_map)
    except ValueError as exc:
        print(f"错误: {exc}", file=sys.stderr)
        return 2

    cov = coverage_bytes(entries)
    exp = expected_bytes(nes_map)
    ok = True

    missing = sorted(exp - cov)
    extra = sorted(cov - exp)
    if missing:
        ok = False
        print(f"FAIL 覆盖缺口 {len(missing)} B: " + ", ".join(f"${a:04X}" for a in missing[:20]))
    if extra:
        ok = False
        print(f"FAIL 越界覆盖 {len(extra)} B: " + ", ".join(f"${a:04X}" for a in extra[:20]))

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
        print(f"FAIL 归属总字节 {total} != nes_map 未建模总字节 {len(exp)}")

    # 与已提交文件对账（若存在）
    p = ROOT / OWNERSHIP_REL
    if p.is_file():
        committed = json.loads(p.read_text(encoding="utf-8"))
        if committed.get("entries") != entries:
            ok = False
            print(f"FAIL {OWNERSHIP_REL} 与当前 nes_map.json 派生结果不一致（先跑 --write）")
    else:
        ok = False
        print(f"FAIL {OWNERSHIP_REL} 不存在（先跑 --write）")

    print(
        f"{'PASS' if ok else 'FAIL'} 实体归属：{len(exp)} B / {len(entries)} 段"
        f"（" + "、".join(f"{k} {v} B" for k, v in sorted(by_entity.items())) + "）"
    )
    return 0 if ok else 1


def cmd_write() -> int:
    try:
        nes_map = load_nes_map()
        entries = build_entries(nes_map)
    except ValueError as exc:
        print(f"错误: {exc}", file=sys.stderr)
        return 2
    payload = {
        "schema": "entity-ownership-v1",
        "source": NES_MAP_REL,
        "total_bytes": sum(e["len"] for e in entries),
        "entries": entries,
    }
    (ROOT / OWNERSHIP_REL).write_text(
        json.dumps(payload, ensure_ascii=False, indent=2) + "\n", encoding="utf-8"
    )
    print(f"已写入 {OWNERSHIP_REL}：{len(entries)} 段 / {payload['total_bytes']} B")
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
    ap = argparse.ArgumentParser(description="350 B 未建模字节 → 实体归属表")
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
