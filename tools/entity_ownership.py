#!/usr/bin/env python3
"""350 B 未建模字节 → 实体归属账本（v4：258 B 语义实体 + 92 B 排除）。

背景：`data/status/nes_map.json` 的 `unmodeled`(197 B) + `undeclared`(153 B) = 350 B
是"没有任何 typed face 认领"的 RAM 字节。按用户裁定（2026-12-16，`docs/design/entity-owned-memory-plan.md`
§2.3 / `docs/spec/entity-ownership-0091-00fb.md` §10）：**不对零页机制建模**，运行期只保留语义状态；
本账本记录每个字节承载哪个实体的语义状态、或为什么出账（排除），**账本不驱动代码结构**。

分类（v3.5 / v4）：

- **258 B 语义实体**（owner 口径 World 199 + Samus 1 + Enemies 53 + Title 12 + Render 2；
  其中 `$00BC-$00BD/$00C0-$00C4/$00C6/$00C8` 9 B 是 Enemies/Title phase-shared，唯一字节 258）。
- **92 B 排除**：
  - `write-only` 18 B：`$00B7/$00CF/$00D0-$00D7/$00D9-$00DF/$00F0`（只写不读保留字节，asm "never accessed"/"Never used"）；
  - `scratch` 12 B：`$00E0-$00E7/$00EA-$00ED`（声音引擎例程指针/临时量；→ 局部/参数/返回值，不建实体字段）；
  - `zero-access` 14 B：`$00E8-$00E9/$00EE-$00EF/$00F1-$00F9/$00FB`（gameplay 零访问保留位）；
  - `stack` 48 B：`$01D0-$01FF`（6502 硬件栈，ephemeral）。

本工具按**地址区间**逐段映射并做机械对账：

1. **覆盖对账**：语义条目 + 排除条目必须与 nes_map 的 unmodeled+undeclared 逐字节相等。
2. **类别不变量**：排除各类合计固定（write-only 18 / scratch 12 / zero-access 14 / stack 48），
   语义唯一字节 258，总计 350；不符即退出码 2。
3. **实体名对账**：`owners` 必须落在 `ALLOWED_OWNERS` 内；一条多 owner 只允许 phase-shared（双 owner）。

工具只做机械对账与生成，**不持有判定权**（AGENTS.md §2）：归属规则落在 `SEMANTIC_RULES`/`EXCLUDED_RULES`
常量里，每条带证据指针（源码行号 / spec 行）。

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

SCHEMA = "entity-ownership-v4"

ALLOWED_OWNERS = {"World", "Samus", "Enemies", "Title", "Render"}

EXPECTED_SEMANTIC_BYTES = 258
EXPECTED_TOTAL_BYTES = 350
EXPECTED_EXCLUDED = {
    "write-only": 18,
    "scratch": 12,
    "zero-access": 14,
    "stack": 48,
}

# ── 语义归属规则：区间 → (owners, 证据指针) ─────────────────────────────────────
# 同一 nes_map 段（如 $0097-$00FB 101 B）由多条语义规则/排除段切分，必须精确铺满。
# 双 owner 只用于 phase-shared 字节（Enemies/Title 两个实体在不同阶段使用同一地址）。
SEMANTIC_RULES: list[tuple[int, int, tuple[str, ...], str]] = [
    # 对象池尾部 $0317-$03CF（185 B）—— World
    (0x0317, 185, ("World",), f"{SPEC_REL} §9.1/§10；crates/game-core/src/world/object.rs:11（OBJECTS_BASE=0x0300/SLOT_STRIDE=16）"),
    # room_ram 5 B —— World
    (0x0033, 1, ("World",), "crates/game-core/src/world/room_ram.rs:162（$0033 房间号）"),
    (0x0037, 2, ("World",), "crates/game-core/src/world/room_ram.rs:162（RoomRAMWorkPtr dw，小端）"),
    (0x0039, 2, ("World",), "crates/game-core/src/world/room_ram.rs:162（RoomRAMPtr dw，小端）"),
    # camera 7 B —— World
    (0x0049, 1, ("World",), "crates/game-core/src/ram_map.rs:75（SCROLL_DIR=$0049）"),
    (0x004F, 1, ("World",), "crates/game-core/src/ram_map.rs:308（MAP_POS_Y=$004F）"),
    (0x0050, 1, ("World",), "crates/game-core/src/ram_map.rs:307（MAP_POS_X=$0050）"),
    (0x0051, 1, ("World",), "crates/game-core/src/ram_map.rs:326（SAMUS_SCR_X=$0051）"),
    (0x0052, 1, ("World",), "crates/game-core/src/ram_map.rs:330（SAMUS_SCR_Y=$0052）"),
    (0x00FC, 1, ("World",), "crates/game-core/src/world/camera/mod.rs:96"),
    (0x00FD, 1, ("World",), "crates/game-core/src/world/camera/mod.rs:96"),
    # DoorPaletteChangeDir / MirrorCntrl —— World
    (0x0091, 1, ("World",), f"{SPEC_REL} §9 Q6；crates/game-core/src/world/room_load.rs:91；crates/game-core/src/world/room_draw.rs:880,888；refs/m1disasm/SRC/constants_ram.asm:691"),
    (0x00FA, 1, ("World",), f"{SPEC_REL} §9 Q6；crates/game-core/src/ram_map.rs:79；crates/game-core/src/world/elevator.rs:159-160"),
    # MetroidOnSamus —— Samus
    (0x0092, 1, ("Samus",), f"{SPEC_REL} §9；crates/game-core/src/ram_map.rs:207；crates/game-core/src/world/elevator.rs:426"),
    # CannonIndex / MotherBrain $0098-$009F / SkreeProjectiles $00A0-$00AF —— Enemies
    (0x0097, 1, ("Enemies",), f"{SPEC_REL} §9 Q5（CannonIndex）；crates/game-core/src/world/elevator.rs:419"),
    (0x0098, 8, ("Enemies",), f"{SPEC_REL} §9 Q1/Q5/§10（MotherBrainStatus…FlashDelay $0098-$009F）；crates/game-core/src/frame/memory.rs:686-716"),
    (0x00A0, 16, ("Enemies",), f"{SPEC_REL} §9 Q1/§10（SkreeProjectiles 4×4 B $00A0-$00AF）；crates/game-core/src/frame/memory.rs:1033"),
    # $00B0-$00CF Mellow 4 槽（每槽 8 B：status/y/x/hi/attack_state/attack_timer/is_hit/unused）
    # 与 Title 准星/标题状态重叠的 9 B 记双 owner；single-owner 的 19 B 归 Enemies；
    # $BF/$C7 是 Mellow 槽 unused / Title 活跃（Title），$B7/$CF 两边都只写 → 排除。
    (0x00B0, 7, ("Enemies",), f"{SPEC_REL} §9 Q2/§10（Mellow 槽 0 status/y/x/hi/attack_state/attack_timer/is_hit）；crates/game-core/src/world/room_draw.rs:637（MELLOWS=0x00B0）；refs/m1disasm/SRC/constants_ram.asm:743-745"),
    (0x00B8, 4, ("Enemies",), f"{SPEC_REL} §10（Mellow 槽 1 status/y/x/hi）；refs/m1disasm/SRC/constants_ram.asm:743-745"),
    (0x00BC, 2, ("Enemies", "Title"), f"{SPEC_REL} §10 phase-shared（Mellow 槽 1 attack_state/attack_timer ↔ Title CrossMsl0to3SlowDelay/CrossMsl4to7SpawnDelay）；crates/game-core/src/title/state.rs:110；refs/m1disasm/SRC/constants_ram.asm:749-752"),
    (0x00BE, 1, ("Enemies",), f"{SPEC_REL} §10（Mellow 槽 1 is_hit）；refs/m1disasm/SRC/constants_ram.asm:743-745"),
    (0x00BF, 1, ("Title",), f"{SPEC_REL} §10（SecondCrosshairSprites；Mellow 槽 1 unused）；refs/m1disasm/SRC/constants_ram.asm:754"),
    (0x00C0, 5, ("Enemies", "Title"), f"{SPEC_REL} §10 phase-shared（Mellow 槽 2 status/y/x/hi/attack_state ↔ Title FlashScreen/PaletteDataIndex/ScreenFlashPaletteIndex/IntroStarOffset/FadeDataIndex）；crates/game-core/src/title/state.rs:110；refs/m1disasm/SRC/constants_ram.asm:756-763"),
    (0x00C5, 1, ("Enemies",), f"{SPEC_REL} §10（Mellow 槽 2 attack_timer；Title SpareMemC5 只写）；refs/m1disasm/SRC/constants_ram.asm:743-745"),
    (0x00C6, 1, ("Enemies", "Title"), f"{SPEC_REL} §10 phase-shared（Mellow 槽 2 is_hit ↔ Title CrossExplodeLengthIndex）；refs/m1disasm/SRC/constants_ram.asm:765-766"),
    (0x00C7, 1, ("Title",), f"{SPEC_REL} §10（IsUpdatingCrossExplode；Mellow 槽 2 unused）；refs/m1disasm/SRC/constants_ram.asm:767"),
    (0x00C8, 1, ("Enemies", "Title"), f"{SPEC_REL} §10 phase-shared（Mellow 槽 3 status ↔ Title SpriteLoadPending）；refs/m1disasm/SRC/constants_ram.asm:768"),
    (0x00C9, 6, ("Enemies",), f"{SPEC_REL} §10（Mellow 槽 3 y/x/hi/attack_state/attack_timer/is_hit）；refs/m1disasm/SRC/constants_ram.asm:743-745"),
    # Title IntroMusicRestart $D8
    (0x00D8, 1, ("Title",), f"{SPEC_REL} §10；crates/game-core/src/title/state.rs:110；refs/m1disasm/SRC/constants_ram.asm:778"),
    # 下一 vblank 提交的 PPUMASK/PPUCTRL —— Render
    (0x00FE, 2, ("Render",), f"{SPEC_REL} §10；crates/game-core/src/world/room_load.rs:32,33,137,138,189；crates/game-core/src/frame/memory.rs:198"),
]

# ── 排除规则：区间 → (class, 原因, 证据指针) ───────────────────────────────────
EXCLUDED_RULES: list[tuple[int, int, str, str, tuple[str, ...]]] = [
    # write-only 18 B
    (
        0x00B7,
        1,
        "write-only",
        "Mellow 槽 0 unused / Title SpareMemB7（只写不读；asm: Written to in title routine, accessed by unused routine）",
        ("refs/m1disasm/SRC/constants_ram.asm:747", f"{SPEC_REL} §10"),
    ),
    (
        0x00CF,
        1,
        "write-only",
        "Mellow 槽 3 unused / Title SpareMemCF（只写不读）",
        ("refs/m1disasm/SRC/constants_ram.asm:771", f"{SPEC_REL} §10"),
    ),
    (
        0x00D0,
        8,
        "write-only",
        "Title SpareMemD0/D1/D2/D3(4)/D7（只写不读；asm: Written to in title routine, never accessed）",
        ("refs/m1disasm/SRC/constants_ram.asm:772-775,777", f"{SPEC_REL} §10"),
    ),
    (
        0x00D9,
        7,
        "write-only",
        "Title SpareMemD9 ds 7（只写不读；ClearRAM 清环写 0）",
        ("refs/m1disasm/SRC/constants_ram.asm:779", f"{SPEC_REL} §10"),
    ),
    (
        0x00F0,
        1,
        "write-only",
        "ABStatus（asm: Stores A and B button status in AreaInit. Never used.；写入保留由 frame/tick.rs:562 边界承担）",
        ("refs/m1disasm/SRC/constants_ram.asm:811", "crates/game-core/src/frame/tick.rs:562", f"{SPEC_REL} §10"),
    ),
    # scratch 12 B（声音引擎例程指针/临时量）
    (
        0x00E0,
        8,
        "scratch",
        "声音引擎例程指针 APURegisterPtr/SoundRoutineTablePtr/SFXDataPtr/SoundRoutinePtr/GetSoundRoutineDataPtr/MusicChannelBase（瞬时 scratch；→ 局部/参数/返回值，不建实体字段）",
        ("docs/spec/sound-ram-face.md §1/§2.4", "crates/game-core/src/sound/state.rs:146-166", "crates/game-core/src/sound/music.rs:760-761", f"{SPEC_REL} §10"),
    ),
    (
        0x00EA,
        4,
        "scratch",
        "声音引擎临时量 Cntrl0Data/VolumeEnvelopeIndex/VolumeEnvelopePtr（瞬时 scratch）",
        ("crates/game-core/src/sound/music.rs:334,562,588-602", "crates/game-core/src/sound/hook.rs:459", f"{SPEC_REL} §10"),
    ),
    # zero-access 14 B
    (
        0x00E8,
        2,
        "zero-access",
        "SpareMemE8 dw：gameplay 运行期零访问（asm 声明 constants_ram.asm:797；无具名引用与清环写入）",
        ("refs/m1disasm/SRC/constants_ram.asm:797", f"{SPEC_REL} §9 Q4/§9.2"),
    ),
    (
        0x00EE,
        2,
        "zero-access",
        "SpareMemEE dw：gameplay 运行期零访问（asm 声明 constants_ram.asm:805）",
        ("refs/m1disasm/SRC/constants_ram.asm:805", f"{SPEC_REL} §9 Q4/§9.2"),
    ),
    (
        0x00F1,
        9,
        "zero-access",
        "SpareMemF1 ds 9：gameplay 运行期零访问（asm 声明 constants_ram.asm:813）",
        ("refs/m1disasm/SRC/constants_ram.asm:813", f"{SPEC_REL} §9 Q4/§9.2"),
    ),
    (
        0x00FB,
        1,
        "zero-access",
        "SpareMemFB：gameplay 运行期零访问（asm 声明 constants_ram.asm:815）",
        ("refs/m1disasm/SRC/constants_ram.asm:815", f"{SPEC_REL} §9 Q4/§9.2"),
    ),
    # stack 48 B
    (
        0x01D0,
        48,
        "stack",
        "6502 硬件栈（ephemeral）：docs/spec/stack-face-0108.md §0 段 C；stack_page_face.rs 裁定留 Undeclared",
        (
            "docs/spec/stack-face-0108.md",
            "crates/game-core/src/memmap/stack_page_face.rs:3-37",
            "crates/game-core/src/memmap/nesmap.rs:340",
            "refs/m1disasm/SRC/prg7_engine.asm:233-241",
        ),
    ),
]


def load_nes_map() -> dict:
    p = ROOT / NES_MAP_REL
    if not p.is_file():
        raise ValueError(f"{NES_MAP_REL} 不存在")
    return json.loads(p.read_text(encoding="utf-8"))


def _range_ok(start: int, length: int, lo: int, hi: int) -> bool:
    return start >= lo and start + length <= hi


def _nes_map_spans(nes_map: dict) -> list[tuple[int, int]]:
    return [
        (int(s["start"]), int(s["start"]) + int(s["len"]))
        for kind in ("unmodeled", "undeclared")
        for s in nes_map.get(kind, [])
    ]


def _validate_invariants(nes_map: dict) -> None:
    """规则不变量：全部落在 nes_map 段内；彼此不重叠；排除各类合计固定；语义合计 258。"""
    spans = _nes_map_spans(nes_map)

    for start, length, owners, _ in SEMANTIC_RULES:
        if not any(_range_ok(start, length, s, s + l) for s, l in spans):
            raise ValueError(f"语义规则 ${start:04X}+{length} 未落在 nes_map 任何段内（规则腐烂）")
        if not owners:
            raise ValueError(f"语义规则 ${start:04X}+{length} 没有 owner")
        bad = [o for o in owners if o not in ALLOWED_OWNERS]
        if bad:
            raise ValueError(f"语义规则 ${start:04X}+{length} 的 owner 不在允许集: {bad}")
        if len(set(owners)) != len(owners):
            raise ValueError(f"语义规则 ${start:04X}+{length} 的 owner 重复: {owners}")
    for start, length, cls, _, _ in EXCLUDED_RULES:
        if not any(_range_ok(start, length, s, s + l) for s, l in spans):
            raise ValueError(f"排除规则 ${start:04X}+{length} 未落在 nes_map 任何段内（规则腐烂）")

    rule_bytes: set[int] = set()
    for start, length, _, _ in SEMANTIC_RULES:
        rs = set(range(start, start + length))
        if rule_bytes & rs:
            raise ValueError(f"语义规则区间重叠：${start:04X}+{length}")
        if rs & set().union(*(set(range(s, s + l)) for s, l, *_ in EXCLUDED_RULES)):
            raise ValueError(f"语义规则与排除集重叠：${start:04X}+{length}")
        rule_bytes |= rs
    excl: set[int] = set()
    for start, length, _, _, _ in EXCLUDED_RULES:
        es = set(range(start, start + length))
        if excl & es:
            raise ValueError(f"排除区间重叠：${start:04X}+{length}")
        excl |= es

    semantic_total = sum(l for _, l, _, _ in SEMANTIC_RULES)
    if semantic_total != EXPECTED_SEMANTIC_BYTES:
        raise ValueError(f"语义合计必须为 {EXPECTED_SEMANTIC_BYTES} B，实际 {semantic_total}")
    by_class: dict[str, int] = {}
    for _, length, cls, _, _ in EXCLUDED_RULES:
        if cls not in EXPECTED_EXCLUDED:
            raise ValueError(f"未知排除类别: {cls}")
        by_class[cls] = by_class.get(cls, 0) + length
    for cls, want in EXPECTED_EXCLUDED.items():
        got = by_class.get(cls, 0)
        if got != want:
            raise ValueError(f"排除类别 {cls} 必须合计 {want} B，实际 {got}")
    if semantic_total + sum(by_class.values()) != EXPECTED_TOTAL_BYTES:
        raise ValueError(f"语义 + 排除必须合计 {EXPECTED_TOTAL_BYTES} B")


def build_entries(nes_map: dict) -> tuple[list[dict], list[dict]]:
    """按 nes_map 逐段切分成 (语义 entries, 排除 excluded)。"""
    entries: list[dict] = []
    excluded: list[dict] = []
    for kind in ("unmodeled", "undeclared"):
        for span in nes_map.get(kind, []):
            lo = int(span["start"])
            hi = lo + int(span["len"])
            pieces: list[tuple[int, int, str, object]] = []
            for start, length, owners, evidence in SEMANTIC_RULES:
                if _range_ok(start, length, lo, hi):
                    pieces.append((start, length, "semantic", (owners, evidence)))
            for start, length, cls, reason, refs in EXCLUDED_RULES:
                if _range_ok(start, length, lo, hi):
                    pieces.append((start, length, "excluded", (cls, reason, refs)))
            pieces.sort(key=lambda p: p[0])
            cursor = lo
            for start, length, what, payload in pieces:
                if start < cursor:
                    raise ValueError(f"${start:04X}（{length} B）与前一段重叠（期望从 ${cursor:04X} 起）")
                if start > cursor:
                    raise ValueError(f"地址 ${cursor:04X} 起 {start - cursor} B 没有归属规则（段 ${lo:04X}+{hi - lo}）")
                cursor = start + length
                if what == "semantic":
                    owners, evidence = payload  # type: ignore[misc]
                    entries.append(
                        {
                            "start": start,
                            "len": length,
                            "kind": kind,
                            "owners": list(owners),
                            "evidence": evidence,
                            "refs": span.get("refs", []),
                        }
                    )
                else:
                    cls, reason, refs = payload  # type: ignore[misc]
                    excluded.append(
                        {
                            "start": start,
                            "len": length,
                            "kind": kind,
                            "class": cls,
                            "reason": reason,
                            "refs": list(refs),
                        }
                    )
            if cursor != hi:
                raise ValueError(f"地址 ${cursor:04X} 起 {hi - cursor} B 没有归属规则（段 ${lo:04X}+{hi - lo}）")
    entries.sort(key=lambda e: e["start"])
    excluded.sort(key=lambda e: e["start"])
    return entries, excluded


def expected_bytes(nes_map: dict) -> set[int]:
    out: set[int] = set()
    for lo, hi in _nes_map_spans(nes_map):
        out.update(range(lo, hi))
    return out


def _span_bytes(items: list[dict]) -> set[int]:
    out: set[int] = set()
    for e in items:
        out.update(range(e["start"], e["start"] + e["len"]))
    return out


def cmd_check() -> int:
    try:
        nes_map = load_nes_map()
        _validate_invariants(nes_map)
        entries, excluded = build_entries(nes_map)
    except ValueError as exc:
        print(f"错误: {exc}", file=sys.stderr)
        return 2

    ok = True
    exp = expected_bytes(nes_map)
    sem = _span_bytes(entries)
    exc = _span_bytes(excluded)
    missing = sorted(exp - (sem | exc))
    extra = sorted((sem | exc) - exp)
    if missing:
        ok = False
        print(f"FAIL 覆盖缺口 {len(missing)} B: " + ", ".join(f"${a:04X}" for a in missing[:20]))
    if extra:
        ok = False
        print(f"FAIL 越界覆盖 {len(extra)} B: " + ", ".join(f"${a:04X}" for a in extra[:20]))
    if sem & exc:
        ok = False
        print("FAIL 语义与排除重叠 " + ", ".join(f"${a:04X}" for a in sorted(sem & exc)[:20]))

    by_class: dict[str, int] = {}
    for e in excluded:
        by_class[e["class"]] = by_class.get(e["class"], 0) + e["len"]
    by_owner: dict[str, int] = {}
    for e in entries:
        for o in e["owners"]:
            by_owner[o] = by_owner.get(o, 0) + e["len"]

    p = ROOT / OWNERSHIP_REL
    if p.is_file():
        committed = json.loads(p.read_text(encoding="utf-8"))
        if committed.get("schema") != SCHEMA:
            ok = False
            print(f"FAIL {OWNERSHIP_REL} 的 schema {committed.get('schema')!r} != {SCHEMA!r}")
        if committed.get("entries") != entries:
            ok = False
            print(f"FAIL {OWNERSHIP_REL} 的 entries 与当前 nes_map.json 派生结果不一致（先跑 --write）")
        if committed.get("excluded") != excluded:
            ok = False
            print(f"FAIL {OWNERSHIP_REL} 的 excluded 与当前 nes_map.json 派生结果不一致（先跑 --write）")
        if committed.get("semantic_bytes") != len(sem):
            ok = False
            print(f"FAIL {OWNERSHIP_REL} 的 semantic_bytes {committed.get('semantic_bytes')!r} != {len(sem)}")
        if committed.get("excluded_bytes") != len(exc):
            ok = False
            print(f"FAIL {OWNERSHIP_REL} 的 excluded_bytes {committed.get('excluded_bytes')!r} != {len(exc)}")
        if committed.get("classes") != by_class:
            ok = False
            print(f"FAIL {OWNERSHIP_REL} 的 classes {committed.get('classes')!r} != 派生 {by_class}")
    else:
        ok = False
        print(f"FAIL {OWNERSHIP_REL} 不存在（先跑 --write）")

    print(
        f"{'PASS' if ok else 'FAIL'} 实体归属：{len(sem)} B 语义 / {len(entries)} 段"
        f"（" + "、".join(f"{k} {v} B" for k, v in sorted(by_owner.items())) + "；owner 口径）"
        + f"；排除 {len(exc)} B（" + "、".join(f"{k} {v}" for k, v in sorted(by_class.items())) + "）"
    )
    return 0 if ok else 1


def cmd_write() -> int:
    try:
        nes_map = load_nes_map()
        _validate_invariants(nes_map)
        entries, excluded = build_entries(nes_map)
    except ValueError as exc:
        print(f"错误: {exc}", file=sys.stderr)
        return 2
    classes: dict[str, int] = {}
    for e in excluded:
        classes[e["class"]] = classes.get(e["class"], 0) + e["len"]
    payload = {
        "schema": SCHEMA,
        "source": NES_MAP_REL,
        "semantic_bytes": sum(e["len"] for e in entries),
        "excluded_bytes": sum(e["len"] for e in excluded),
        "classes": classes,
        "entries": entries,
        "excluded": excluded,
    }
    (ROOT / OWNERSHIP_REL).write_text(
        json.dumps(payload, ensure_ascii=False, indent=2) + "\n", encoding="utf-8"
    )
    print(
        f"已写入 {OWNERSHIP_REL}：{len(entries)} 段语义 / {payload['semantic_bytes']} B"
        f"（排除 {payload['excluded_bytes']} B：" + "、".join(f"{k} {v}" for k, v in sorted(classes.items())) + "）"
    )
    return 0


def cmd_list() -> int:
    try:
        nes_map = load_nes_map()
        entries, excluded = build_entries(nes_map)
    except ValueError as exc:
        print(f"错误: {exc}", file=sys.stderr)
        return 2
    print("| 起始 | 长度 | 类别 | 实体 | 证据 |")
    print("|---|---|---|---|---|")
    for e in entries:
        print(f"| `${e['start']:04X}` | {e['len']} | {e['kind']} | {'+'.join(e['owners'])} | {e['evidence']} |")
    print("| 起始 | 长度 | 排除类别 | 原因 |")
    print("|---|---|---|---|")
    for e in excluded:
        print(f"| `${e['start']:04X}` | {e['len']} | {e['class']} | {e['reason']} |")
    by_owner: dict[str, int] = {}
    for e in entries:
        for o in e["owners"]:
            by_owner[o] = by_owner.get(o, 0) + e["len"]
    print()
    print("按 owner 合计：" + "、".join(f"{k} {v} B" for k, v in sorted(by_owner.items())))
    return 0


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description="350 B 未建模字节 → 258 B 语义实体 + 92 B 排除（v4）")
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
