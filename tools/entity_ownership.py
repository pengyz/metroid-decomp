#!/usr/bin/env python3
"""350 B 未建模字节 → 实体归属表（实体内存方案批次 0；批次 10 v3 重写）。

背景：`data/status/nes_map.json` 的 `unmodeled`(197 B) + `undeclared`(153 B) = 350 B
是"没有任何 typed face 认领"的 RAM 字节。按 `docs/spec/entity-ownership-0091-00fb.md`
§9 裁定与 §9.2 更正，归属分母是 **288 B 实体字节**，另 **62 B 排除**：

- 48 B `$01D0-$01FF`：6502 硬件栈（`docs/spec/stack-face-0108.md` §0 段 C；
  `crates/game-core/src/memmap/stack_page_face.rs` 裁定留 Undeclared），ephemeral，不归实体。
- 14 B gameplay 运行期零访问 SpareMem（`$00E8-$00E9`、`$00EE-$00EF`、`$00F1-$00F9`、`$00FB`），
  判据 = gameplay 运行期读写（含具名引用与按索引清环；不含开机 `$0000-$07FF` 全清）。

288 B 实体归属：World 199 + Samus 1 + Enemies 25 + SharedZp 44 + Title 16 + Frame 1 + Render 2。

本工具把 288 B 按**地址区间**逐段映射到实体（同一 nes_map 段会被切成多段），并做机械对账：

1. **覆盖对账**：实体条目 + 排除条目必须与 nes_map 的 unmodeled+undeclared 逐字节相等。
2. **排除对账**：排除集合固定为栈 48 B + 零访问 14 B（不变量，改错即退出码 2），且与实体不相交。
3. **实体名对账**：实体名必须落在 `ALLOWED_ENTITIES`（GameState 字段名）内。

工具只做机械对账与生成，**不持有判定权**（AGENTS.md §2）：归属规则落在 `RULES` 常量里，
每条带证据指针（源码行号 / spec 行）。

用法：
    python3 tools/entity_ownership.py --check   # 对账（退出码 0/1/2）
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
SPEC_REL = "docs/spec/entity-ownership-0091-00fb.md"

ALLOWED_ENTITIES = {"World", "Samus", "Enemies", "SharedZp", "Title", "Frame", "Render"}

# ── 排除集（不归实体，但仍在 nes_map 的 undeclared 里） ─────────────────────────

# 6502 硬件栈 $01D0-$01FF（48 B），固定不变量（批次 9 复核 M4）。
STACK_SPAN: tuple[int, int] = (0x01D0, 48)
STACK_REASON = (
    "6502 硬件栈（ephemeral）：docs/spec/stack-face-0108.md §0 段 C；"
    "crates/game-core/src/memmap/stack_page_face.rs 裁定留 Undeclared"
)
STACK_REFS: tuple[str, ...] = (
    "docs/spec/stack-face-0108.md",
    "crates/game-core/src/memmap/stack_page_face.rs:3-37",
    "crates/game-core/src/memmap/nesmap.rs:340",
    "refs/m1disasm/SRC/prg7_engine.asm:233-241",
)

# gameplay 运行期零访问 SpareMem（14 B，§9 Q4 / §9.2 更正）。
ZERO_ACCESS_SPANS: list[tuple[int, int]] = [
    (0x00E8, 2),  # SpareMemE8 dw
    (0x00EE, 2),  # SpareMemEE dw
    (0x00F1, 9),  # SpareMemF1 ds9
    (0x00FB, 1),  # SpareMemFB
]
ZERO_ACCESS_REASON = (
    "gameplay 运行期零访问 SpareMem（判据见 docs/spec/entity-ownership-0091-00fb.md §9 Q4/§9.2；"
    "不含开机 $0000-$07FF 全清）：仅 asm 声明（constants_ram.asm:797/805/809/:813）、无具名引用与清环写入"
)
ZERO_ACCESS_REFS: tuple[str, ...] = (
    f"{SPEC_REL} §9 Q4 / §9.2",
    "refs/m1disasm/SRC/constants_ram.asm:797",
    "refs/m1disasm/SRC/constants_ram.asm:805",
    "refs/m1disasm/SRC/constants_ram.asm:809",
    "refs/m1disasm/SRC/constants_ram.asm:815",
)

# ── 归属规则：区间 → (实体, 证据指针) ─────────────────────────────────────────
# 同一 nes_map 段（如 $0097-$00FB 101 B）由多条规则/排除段切分，必须精确铺满。
RULES: list[tuple[int, int, str, str]] = [
    # 对象池尾部 $0317-$03CF（185 B）—— World
    (0x0317, 185, "World", "docs/spec/entity-ownership-0091-00fb.md §9.1；crates/game-core/src/world/object.rs:11（OBJECTS_BASE=0x0300/SLOT_STRIDE=16）"),
    # room_ram 5 B —— World
    (0x0033, 1, "World", "crates/game-core/src/world/room_ram.rs:162（$0033 房间号）"),
    (0x0037, 2, "World", "crates/game-core/src/world/room_ram.rs:162（RoomRAMWorkPtr dw，小端）"),
    (0x0039, 2, "World", "crates/game-core/src/world/room_ram.rs:162（RoomRAMPtr dw，小端）"),
    # camera 7 B —— World
    (0x0049, 1, "World", "crates/game-core/src/ram_map.rs:75（SCROLL_DIR=$0049）"),
    (0x004F, 1, "World", "crates/game-core/src/ram_map.rs:308（MAP_POS_Y=$004F）"),
    (0x0050, 1, "World", "crates/game-core/src/ram_map.rs:307（MAP_POS_X=$0050）"),
    (0x0051, 1, "World", "crates/game-core/src/ram_map.rs:326（SAMUS_SCR_X=$0051）"),
    (0x0052, 1, "World", "crates/game-core/src/ram_map.rs:330（SAMUS_SCR_Y=$0052）"),
    (0x00FC, 1, "World", "crates/game-core/src/world/camera/mod.rs:96"),
    (0x00FD, 1, "World", "crates/game-core/src/world/camera/mod.rs:96"),
    # v3 归属（§9 Q6）：DoorPaletteChangeDir / MirrorCntrl —— World
    (0x0091, 1, "World", f"{SPEC_REL} §9 Q6；crates/game-core/src/world/room_load.rs:91；crates/game-core/src/world/room_draw.rs:880,888；refs/m1disasm/SRC/constants_ram.asm:691"),
    (0x00FA, 1, "World", f"{SPEC_REL} §9 Q6；crates/game-core/src/ram_map.rs:79；crates/game-core/src/world/elevator.rs:159-160"),
    # MetroidOnSamus —— Samus
    (0x0092, 1, "Samus", f"{SPEC_REL} §9；crates/game-core/src/ram_map.rs:207；crates/game-core/src/world/elevator.rs:426"),
    # CannonIndex / MotherBrain $0098-$009F / SkreeProjectiles $00A0-$00AF —— Enemies
    (0x0097, 1, "Enemies", f"{SPEC_REL} §9 Q5（CannonIndex）；crates/game-core/src/world/elevator.rs:419"),
    (0x0098, 8, "Enemies", f"{SPEC_REL} §9 Q1/Q5（MotherBrainStatus…FlashDelay $0098-$009F）；crates/game-core/src/frame/memory.rs:686-716"),
    (0x00A0, 16, "Enemies", f"{SPEC_REL} §9 Q1（SkreeProjectiles 4×4 B $00A0-$00AF）；crates/game-core/src/frame/memory.rs:1033"),
    # $00B0-$00CF Mellow/Title union（一个存储两个视图）—— SharedZp
    (0x00B0, 32, "SharedZp", f"{SPEC_REL} §9 Q2（$00B0-$00CF phase-union：Mellow 32 B / Title 32 B 视图）；crates/game-core/src/world/room_draw.rs:637（MELLOWS=0x00B0）；crates/game-core/src/title/state.rs:110"),
    # Title $00D0-$00DF（16 B；只写 $D0-$D3/$D7、清环 $D4-$D6/$D9-$DF、$D8 IntroMusicRestart）
    (0x00D0, 16, "Title", f"{SPEC_REL} §9 Q4（$00D0-$00DF 全归 Title，spare_mem_* 原名）；refs/m1disasm/SRC/constants_ram.asm:772-780"),
    # sound zero-page —— SharedZp.sound_zp（活跃 12 B；$E8-$E9/$EE-$EF 排除）
    (0x00E0, 8, "SharedZp", f"{SPEC_REL} §9 Q3（$00E0-$00E7 声音指针）；crates/game-core/src/sound/state.rs:148-166（$00E0-$00E3）；crates/game-core/src/sound/mod.rs:24,137-138（$00E4-$00E5）；crates/game-core/src/sound/music.rs:760-761（$00E6-$00E7）"),
    (0x00EA, 4, "SharedZp", f"{SPEC_REL} §9 Q3（$00EA-$00ED Cntrl0Data…VolumeEnvelopePtr）；crates/game-core/src/sound/music.rs:334,562,588-602；crates/game-core/src/sound/hook.rs:459"),
    # ABStatus —— Frame（只写兼容位）
    (0x00F0, 1, "Frame", f"{SPEC_REL} §9 Q6；crates/game-core/src/frame/tick.rs:562；refs/m1disasm/SRC/prg7_engine.asm:1836"),
    # ppuctrl_zp / PPUMASK 影子 —— Render
    (0x00FE, 2, "Render", "crates/game-core/src/world/room_load.rs:32,33,137,138,189（PPUMASK_ZP $00FE / $00FF 消费）；crates/game-core/src/frame/boot.rs:87-88,125"),
]


def load_nes_map() -> dict:
    p = ROOT / NES_MAP_REL
    if not p.is_file():
        raise ValueError(f"{NES_MAP_REL} 不存在")
    return json.loads(p.read_text(encoding="utf-8"))


def _all_excluded_spans() -> list[tuple[int, int, str, tuple[str, ...]]]:
    spans = [(STACK_SPAN[0], STACK_SPAN[1], STACK_REASON, STACK_REFS)]
    for start, length in ZERO_ACCESS_SPANS:
        spans.append((start, length, ZERO_ACCESS_REASON, ZERO_ACCESS_REFS))
    return spans


def _range_ok(start: int, length: int, lo: int, hi: int) -> bool:
    return start >= lo and start + length <= hi


def build_entries(nes_map: dict) -> list[dict]:
    """把 nes_map.json 的 unmodeled+undeclared 逐段按规则切分到实体。"""
    entries = []
    for kind in ("unmodeled", "undeclared"):
        for span in nes_map.get(kind, []):
            lo = int(span["start"])
            hi = lo + int(span["len"])
            pieces: list[tuple[int, int, str, str]] = []
            for start, length, entity, evidence in RULES:
                if _range_ok(start, length, lo, hi):
                    pieces.append((start, length, entity, evidence))
            # 排除段也参与铺满，确保切分无缺口
            for start, length, _, _ in _all_excluded_spans():
                if _range_ok(start, length, lo, hi):
                    pieces.append((start, length, "", ""))
            pieces.sort()
            cursor = lo
            for start, length, entity, evidence in pieces:
                if start < cursor:
                    raise ValueError(f"${start:04X}（{length} B）与前一段重叠（期望从 ${cursor:04X} 起）")
                if start > cursor:
                    raise ValueError(f"地址 ${cursor:04X} 起 {start - cursor} B 没有归属规则（段 ${lo:04X}+{hi - lo}）")
                cursor = start + length
                if not entity:
                    continue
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
            if cursor != hi:
                raise ValueError(f"地址 ${cursor:04X} 起 {hi - cursor} B 没有归属规则（段 ${lo:04X}+{hi - lo}）")
    entries.sort(key=lambda e: e["start"])
    return entries


def build_excluded(nes_map: dict) -> list[dict]:
    """把 nes_map.json 里落入排除段的字节单独列出（不归实体）。"""
    excluded = []
    for kind in ("unmodeled", "undeclared"):
        for span in nes_map.get(kind, []):
            lo = int(span["start"])
            hi = lo + int(span["len"])
            for start, length, reason, refs in _all_excluded_spans():
                if _range_ok(start, length, lo, hi):
                    excluded.append(
                        {
                            "start": start,
                            "len": length,
                            "kind": kind,
                            "reason": reason,
                            "refs": list(refs),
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


def _validate_invariants(nes_map: dict) -> None:
    """排除集合不变量：栈恰为 STACK_SPAN；零访问 14 B 齐备；都在 nes_map 内。"""
    spans = {(int(s["start"]), int(s["len"])) for k in ("unmodeled", "undeclared") for s in nes_map.get(k, [])}
    # 栈：必须恰为 STACK_SPAN 且落在 nes_map 段内
    if not any(s <= STACK_SPAN[0] and STACK_SPAN[0] + STACK_SPAN[1] <= s + l for s, l in spans):
        raise ValueError("STACK_SPAN $01D0+48 未落在 nes_map 任何段内")
    if sum(l for _, l in ZERO_ACCESS_SPANS) != 14:
        raise ValueError(f"零访问排除集必须合计 14 B，实际 {sum(l for _, l in ZERO_ACCESS_SPANS)}")
    for start, length in ZERO_ACCESS_SPANS:
        if not any(_range_ok(start, length, s, s + l) for s, l in spans):
            raise ValueError(f"零访问排除段 ${start:04X}+{length} 未落在 nes_map 任何段内")
    # 每条 RULES 必须落在某个 nes_map 段内（防规则腐烂/段边界移动后静默失效）
    for start, length, _, _ in RULES:
        if not any(_range_ok(start, length, s, s + l) for s, l in spans):
            raise ValueError(f"归属规则 ${start:04X}+{length} 未落在 nes_map 任何段内（规则腐烂）")
    # 规则与排除不得重叠
    rule_bytes: set[int] = set()
    for start, length, _, _ in RULES:
        rs = set(range(start, start + length))
        if rule_bytes & rs:
            raise ValueError(f"归属规则区间重叠：${start:04X}+{length}")
        rule_bytes |= rs
    excl: set[int] = set()
    for start, length, _, _ in _all_excluded_spans():
        es = set(range(start, start + length))
        if excl & es:
            raise ValueError(f"排除区间重叠：${start:04X}+{length}")
        excl |= es
    overlap = rule_bytes & excl
    if overlap:
        raise ValueError("归属规则与排除集重叠：" + ", ".join(f"${a:04X}" for a in sorted(overlap)[:10]))


def cmd_check() -> int:
    try:
        nes_map = load_nes_map()
        _validate_invariants(nes_map)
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
    for start, _, _, _ in _all_excluded_spans():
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
        if committed.get("schema") != "entity-ownership-v3":
            ok = False
            print(f"FAIL {OWNERSHIP_REL} 的 schema {committed.get('schema')!r} != 'entity-ownership-v3'")
        if committed.get("entries") != entries:
            ok = False
            print(f"FAIL {OWNERSHIP_REL} 与当前 nes_map.json 派生结果不一致（先跑 --write）")
        if committed.get("excluded") != excluded:
            ok = False
            print(f"FAIL {OWNERSHIP_REL} 的 excluded 与当前 nes_map.json 派生结果不一致（先跑 --write）")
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
        + f"；排除 {len(excl)} B（栈 48 + 零访问 14）"
    )
    return 0 if ok else 1


def cmd_write() -> int:
    try:
        nes_map = load_nes_map()
        _validate_invariants(nes_map)
        entries = build_entries(nes_map)
        excluded = build_excluded(nes_map)
    except ValueError as exc:
        print(f"错误: {exc}", file=sys.stderr)
        return 2
    payload = {
        "schema": "entity-ownership-v3",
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
        f"（另排除 {sum(e['len'] for e in excluded)} B：栈 48 + 零访问 14）"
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
    ap = argparse.ArgumentParser(description="350 B 未建模字节 → 288 B 实体归属 + 62 B 排除")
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
