"""oracle 解码适配器：RAM/WRAM 字段解码、事件检测与观测流构造。

规格：docs/spec/presentation-contract.md §4.4–§4.6、§7。NES 地址只在
oracle/对拍边界出现（本文件 + 采集驱动/单测），领域侧不得使用本模块。
"""
from __future__ import annotations

from dataclasses import dataclass, field

from . import schema


SCHEMA_VERSION = schema.SCHEMA_VERSION

# 契约观察字段/事件所需的唯一地址表（与 data/contract/observation_map.json 的 evidence 对应）。
# 0x001D GameMode、0x001F TitleRoutine、0x004D SamusDir、0x005A RoomNumber、
# 0x0070 SamusInvincibleDelay、0x0074 InArea、0x0106-0x0107 Health、
# 0x010E MissileToggle、0x0300 SamusStatus、0x030D y、0x030E x、
# 0x0653-0x0655 音效通道 used-by-sfx、0x03D0/0x03E0/0x03F0 弹槽状态、
# 0x6872 EndingType、0x6878 SamusGear、0x6879 MissileCount、0x687A MaxMissiles、
# 0x6883 AtEnding、0x6886 NumberOfUniqueItems、
# 0x6AF4+slot*16 {status:+0, enemy_type:+0x0E}（6 个敌人槽）。
DETECTOR_ADDRESSES: tuple[int, ...] = (
    0x001D, 0x001F, 0x0049, 0x004D, 0x005A, 0x0070, 0x0074,
    0x0106, 0x0107, 0x010E,
    0x0300, 0x030D, 0x030E,
    0x0653, 0x0654, 0x0655,
    0x03D0, 0x03E0, 0x03F0,
    0x6872, 0x6878, 0x6879, 0x687A, 0x6883, 0x6886,
    *[0x6AF4 + slot * 16 + off for slot in range(6) for off in (0, 0x0E)],
)


@dataclass(frozen=True)
class RawFrame:
    """单帧稀疏原始内存。ram: 0x0000-0x1FFF；wram: 0x6000-0x7FFF。"""

    frame: int
    ram: dict[int, int] = field(default_factory=dict)
    wram: dict[int, int] = field(default_factory=dict)

    def read_u8(self, addr: int) -> int | None:
        # 原始采集帧只有实际采到的地址；按 NES 地址区域分派，越区命中不算数。
        if addr < 0x2000:
            return self.ram.get(addr)
        return self.wram.get(addr)

    def read_u16le(self, addr: int) -> int | None:
        lo = self.read_u8(addr)
        hi = self.read_u8(addr + 1)
        if lo is None or hi is None:
            return None
        return lo | (hi << 8)


_RAW_RULES = ("ram_u8", "ram_i8", "ram_u16le", "ram_bool", "ram_bits", "derived")


def _careful(addr: int, raw: RawFrame) -> int:
    value = raw.read_u8(addr)
    if value is None:
        raise KeyError(f"raw frame {raw.frame} 缺地址 0x{addr:04X}")
    return value


def _u16(addr: int, raw: RawFrame) -> int:
    value = raw.read_u16le(addr)
    if value is None:
        raise KeyError(f"raw frame {raw.frame} 缺地址 0x{addr:04X}+1")
    return value


def _mode(raw: RawFrame) -> str:
    game_mode = _careful(0x001D, raw)
    if game_mode == 0:
        return "game"
    title_routine = _title_routine(raw)
    if title_routine == 0x1D:
        return "ending"
    return "title"


def _area(raw: RawFrame) -> int:
    return _careful(0x0074, raw) & 0x0F


def _room(raw: RawFrame) -> int:
    return _careful(0x005A, raw)


_SCROLL_DIRECTION_NAMES = ("up", "down", "left", "right")


def _scroll_direction(raw: RawFrame) -> str:
    value = _careful(0x0049, raw)
    if value < len(_SCROLL_DIRECTION_NAMES):
        return _SCROLL_DIRECTION_NAMES[value]
    return "other"


def _title_routine(raw: RawFrame) -> int:
    return _careful(0x001F, raw)


def _at_ending(raw: RawFrame) -> int:
    return _careful(0x6883, raw)


def _ending_kind(raw: RawFrame) -> int:
    return _careful(0x6872, raw)


_ACTION_NAMES = (
    "standing",
    "running",
    "jumping",
    "rolling",
    "aiming_up",
    "entering_door",
    "jumping_aiming_up",
    "dead",
    "exploding",
    "elevator",
)

_PROJECTILE_NAMES = {
    0: "empty",
    1: "normal_beam",
    2: "wave_beam",
    3: "ice_beam",
    4: "exploding",
    5: "bomb_placed",
    8: "bomb_placed",
    6: "bomb_countdown",
    9: "bomb_countdown",
    7: "bomb_explode",
    10: "bomb_explode",
    11: "missile",
}

_PROJECTILE_ADDRS = {
    "player.projectile_0": 0x03D0,
    "player.projectile_1": 0x03E0,
    "player.projectile_2": 0x03F0,
}


def _player_action(raw: RawFrame) -> str:
    value = _careful(0x0300, raw)
    if value & 0x80:
        return "standing"
    if 0x14 <= value <= 0x18:
        return "standing"
    if value < len(_ACTION_NAMES):
        return _ACTION_NAMES[value]
    return "other"


def _player_facing(raw: RawFrame) -> str:
    value = _careful(0x004D, raw)
    if value == 0:
        return "right"
    if value == 1:
        return "left"
    return "other"


def _player_projectile(addr: int, raw: RawFrame) -> str:
    value = _careful(addr, raw)
    return _PROJECTILE_NAMES.get(value, "other")


def _format_slot_rows(rows: list[list[int]]) -> str:
    return "|".join(",".join(str(value) for value in row) for row in rows)


def _enemy_slot_row(ram_base: int, extra_base: int, slot: int, raw: RawFrame) -> list[int]:
    ram = lambda off: _careful(ram_base + slot * 16 + off, raw)
    extra = lambda off: _careful(extra_base + slot * 16 + off, raw)
    return [
        extra(0), extra(14), ram(1), ram(0), extra(7), ram(11), ram(5), ram(10),
        ram(8), ram(6), ram(9), ram(13), ram(12), ram(14), ram(15), ram(4),
        extra(3), extra(6), extra(4), extra(5), extra(2), extra(1), ram(3), ram(2),
        ram(7), extra(8), extra(9), extra(10), extra(11), extra(13), extra(15), extra(12),
    ]


def _enemy_slots(ram_base: int, extra_base: int, raw: RawFrame) -> str:
    return _format_slot_rows([
        _enemy_slot_row(ram_base, extra_base, slot, raw) for slot in range(6)
    ])


def _enemy_explosions(raw: RawFrame) -> str:
    rows = []
    for slot in range(4):
        ram = lambda off: _careful(0x04C0 + slot * 8 + off, raw)
        extra = lambda off: _careful(0x6BB4 + slot * 8 + off, raw)
        rows.append([
            extra(0), ram(0), ram(1), ram(5), ram(6), ram(7),
            extra(1), extra(2), extra(3), extra(4), extra(5), extra(6), extra(7),
        ])
    return _format_slot_rows(rows)


def _enemy_skree_projectiles(raw: RawFrame) -> str:
    return _format_slot_rows([
        [_careful(0x00A0 + slot * 4 + off, raw) for off in range(4)]
        for slot in range(4)
    ])


def _enemy_mellows(raw: RawFrame) -> str:
    return _format_slot_rows([
        [_careful(0x00B0 + slot * 8 + off, raw) for off in range(7)]
        for slot in range(4)
    ])


def _enemy_pipe_bug_holes(raw: RawFrame) -> str:
    return _format_slot_rows([
        [_careful(0x0728 + slot * 8 + off, raw) for off in range(5)]
        for slot in range(4)
    ])


def _power_up_slots(raw: RawFrame) -> str:
    return _format_slot_rows([
        [_careful(0x0748 + slot * 8 + off, raw) for off in range(4)]
        for slot in range(2)
    ])


def _item_history(raw: RawFrame) -> str:
    count = _careful(0x6886, raw)
    if count > 256:
        raise KeyError(f"raw frame {raw.frame} 道具历史字节计数越界: {count}")
    if count % 2 != 0:
        raise KeyError(f"raw frame {raw.frame} 道具历史字节计数为奇数: {count}")
    return "".join(
        f"{_careful(0x6887 + offset, raw):02x}" for offset in range(count)
    )


def eval_field(spec: dict, raw: RawFrame) -> object:
    """按字段映射的 oracle 规则求值；缺字节抛 KeyError（不写默认值）。"""
    oracle = spec.get("oracle") or {}
    rule = oracle.get("rule")
    fid = spec.get("id", "?")
    if rule == "derived":
        if fid == "flow.mode":
            return _mode(raw)
        if fid == "world.area":
            return _area(raw)
        if fid == "world.scroll_direction":
            return _scroll_direction(raw)
        if fid == "player.action":
            return _player_action(raw)
        if fid == "player.facing":
            return _player_facing(raw)
        if fid == "enemy.slots":
            return _enemy_slots(0x0400, 0x6AF4, raw)
        if fid == "enemy.projectile_slots":
            return _enemy_slots(0x0460, 0x6B54, raw)
        if fid == "enemy.explosions":
            return _enemy_explosions(raw)
        if fid == "enemy.skree_projectiles":
            return _enemy_skree_projectiles(raw)
        if fid == "enemy.mellows":
            return _enemy_mellows(raw)
        if fid == "enemy.pipe_bug_holes":
            return _enemy_pipe_bug_holes(raw)
        if fid == "item.power_up_slots":
            return _power_up_slots(raw)
        if fid == "item.history":
            return _item_history(raw)
        addr = _PROJECTILE_ADDRS.get(fid)
        if addr is not None:
            return _player_projectile(addr, raw)
        raise KeyError(f"未注册的 derived 字段: {fid}")
    if rule not in _RAW_RULES:
        raise KeyError(f"未注册的 oracle 规则: {rule!r}")
    addr = schema.parse_addr(oracle.get("addr"))
    if rule == "ram_u8":
        return _careful(addr, raw)
    if rule == "ram_i8":
        value = _careful(addr, raw)
        return value if value < 128 else value - 256
    if rule == "ram_u16le":
        return _u16(addr, raw)
    if rule == "ram_bool":
        return _careful(addr, raw) != 0
    if rule == "ram_bits":
        params = oracle.get("params") or {}
        return (_careful(addr, raw) & params["mask"]) >> params["shift"]
    raise KeyError(f"未注册的 oracle 规则: {rule!r}")


# ---- 事件检测器：签名 (prev, cur) -> list[dict]；每个 dict 是事件 data ----

def detect_mode_change(prev: RawFrame | None, cur: RawFrame) -> list[dict]:
    if prev is None:
        return []
    before, after = _mode(prev), _mode(cur)
    return [{"mode": after}] if before != after else []


def detect_ending_reached(prev: RawFrame | None, cur: RawFrame) -> list[dict]:
    def holds(raw: RawFrame) -> bool:
        return _title_routine(raw) == 0x1D and _at_ending(raw) != 0

    if holds(cur) and (prev is None or not holds(prev)):
        return [{"ending_kind": _ending_kind(cur)}]
    return []


def detect_room_entered(prev: RawFrame | None, cur: RawFrame) -> list[dict]:
    if prev is None:
        return []
    if _room(prev) != _room(cur) and _mode(cur) == "game":
        return [{"area": _area(cur), "room": _room(cur)}]
    return []


def detect_area_changed(prev: RawFrame | None, cur: RawFrame) -> list[dict]:
    if prev is None:
        return []
    before, after = _area(prev), _area(cur)
    return [{"area": after}] if before != after else []


_JUMP_STATUSES = (2, 6)
_DEAD_STATUSES = (7, 8)


def detect_player_jumped(prev: RawFrame | None, cur: RawFrame) -> list[dict]:
    if prev is None:
        return []
    before = _careful(0x0300, prev)
    after = _careful(0x0300, cur)
    if before not in _JUMP_STATUSES and after in _JUMP_STATUSES:
        return [{"player_status": after}]
    return []


_SLOT_ADDRS = (0x03D0, 0x03E0, 0x03F0)


def detect_player_shot(prev: RawFrame | None, cur: RawFrame) -> list[dict]:
    if prev is None:
        return []
    for addr in _SLOT_ADDRS:
        if _careful(addr, prev) == 0 and _careful(addr, cur) != 0:
            return [{}]
    return []


def _detect_slot_transition(prev: RawFrame | None, cur: RawFrame, targets: tuple[int, ...]) -> list[dict]:
    if prev is None:
        return []
    for addr in _SLOT_ADDRS:
        if _careful(addr, prev) == 0 and _careful(addr, cur) in targets:
            return [{}]
    return []


def detect_player_beam_fired(prev: RawFrame | None, cur: RawFrame) -> list[dict]:
    return _detect_slot_transition(prev, cur, (1, 2, 3))


def detect_player_missile_fired(prev: RawFrame | None, cur: RawFrame) -> list[dict]:
    return _detect_slot_transition(prev, cur, (11,))


def detect_player_bomb_placed(prev: RawFrame | None, cur: RawFrame) -> list[dict]:
    return _detect_slot_transition(prev, cur, (5, 8))


def detect_player_damaged(prev: RawFrame | None, cur: RawFrame) -> list[dict]:
    if prev is None:
        return []
    before = _u16(0x0106, prev)
    after = _u16(0x0106, cur)
    if after < before:
        return [{"health": after}]
    return []


def detect_player_died(prev: RawFrame | None, cur: RawFrame) -> list[dict]:
    if prev is None:
        return []
    before = _careful(0x0300, prev)
    after = _careful(0x0300, cur)
    if before not in _DEAD_STATUSES and after in _DEAD_STATUSES:
        return [{}]
    return []


def detect_enemy_killed(prev: RawFrame | None, cur: RawFrame) -> list[dict]:
    if prev is None:
        return []
    out: list[dict] = []
    for slot in range(6):
        base = 0x6AF4 + slot * 16
        before = prev.read_u8(base)
        after = cur.read_u8(base)
        if before is None or after is None:
            continue
        if before != 3 and after == 3:
            out.append({"enemy_type": _careful(base + 0x0E, cur)})
    return out


def detect_item_collected(prev: RawFrame | None, cur: RawFrame) -> list[dict]:
    if prev is None:
        return []
    before = _careful(0x6886, prev)
    after = _careful(0x6886, cur)
    if after > before:
        return [{"total": after // 2}]
    return []


def detect_sfx_triggered(prev: RawFrame | None, cur: RawFrame) -> list[dict]:
    if prev is None:
        return []
    out: list[dict] = []
    for channel, addr in enumerate((0x0653, 0x0654, 0x0655), start=1):
        if _careful(addr, prev) == 0 and _careful(addr, cur) != 0:
            out.append({"channel": channel})
    return out


def detect_password_submitted(prev: RawFrame | None, cur: RawFrame) -> list[dict]:
    if prev is None:
        return []
    before = _title_routine(prev)
    after = _title_routine(cur)
    if before != 0x19 or after == 0x19:
        return []
    if after == 0x18:
        return [{"accepted": False}]
    if _careful(0x001D, cur) == 0:
        return [{"accepted": True}]
    return []


# 事件产生顺序固定（Task 3/Task 7 一致；不按 observe_events 声明顺序重排）。
_EVENT_ORDER = (
    "ending_reached",
    "game_mode_changed",
    "area_changed",
    "room_entered",
    "player_jumped",
    "player_shot",
    "player_beam_fired",
    "player_missile_fired",
    "player_bomb_placed",
    "player_damaged",
    "player_died",
    "enemy_killed",
    "item_collected",
    "sfx_triggered",
    "password_submitted",
)
_DETECTORS = {
    "detect_mode_change": detect_mode_change,
    "detect_ending_reached": detect_ending_reached,
    "detect_room_entered": detect_room_entered,
    "detect_area_changed": detect_area_changed,
    "detect_player_jumped": detect_player_jumped,
    "detect_player_shot": detect_player_shot,
    "detect_player_beam_fired": detect_player_beam_fired,
    "detect_player_missile_fired": detect_player_missile_fired,
    "detect_player_bomb_placed": detect_player_bomb_placed,
    "detect_player_damaged": detect_player_damaged,
    "detect_player_died": detect_player_died,
    "detect_enemy_killed": detect_enemy_killed,
    "detect_item_collected": detect_item_collected,
    "detect_sfx_triggered": detect_sfx_triggered,
    "detect_password_submitted": detect_password_submitted,
}
REGISTERED_RULES: set[str] = set(schema.FIELD_RULES)
REGISTERED_DETECTORS: set[str] = set(_DETECTORS)


def detector_addresses() -> tuple[int, ...]:
    return DETECTOR_ADDRESSES


def capture_addresses(obs_map: dict) -> list[int]:
    addrs: set[int] = set(DETECTOR_ADDRESSES)
    for field_spec in obs_map.get("fields", []):
        oracle = field_spec.get("oracle") or {}
        if oracle.get("rule") == "derived":
            for item in oracle.get("addresses") or []:
                start, end = schema.parse_address_range(item)
                addrs.update(range(start, end + 1))
            continue
        addr = schema.parse_addr(oracle.get("addr"))
        addrs.add(addr)
        if oracle.get("rule") == "ram_u16le":
            addrs.add(addr + 1)
    return sorted(addrs)


def compute_mapping_version(obs: dict) -> str:
    return schema.mapping_version(obs)


def _event_detector(obs: dict, event_id: str):
    for event in obs.get("events", []):
        if event.get("id") == event_id:
            name = (event.get("oracle") or {}).get("detector")
            fn = _DETECTORS.get(name)
            if fn is None:
                raise KeyError(f"未注册检测器 {name!r}（事件 {event_id}）")
            return fn
    raise KeyError(f"observation_map 缺事件 {event_id!r}")


def detect_events(obs: dict, raws: list[RawFrame], scenario: dict) -> list[dict]:
    """按固定事件顺序输出有事件的帧：``[{"frame": f, "events": [...]}]``。"""
    declared = set(scenario.get("observe_events") or [])
    ordered = [eid for eid in _EVENT_ORDER if eid in declared]
    detectors = {eid: _event_detector(obs, eid) for eid in ordered}
    ordered_raws = sorted(raws, key=lambda r: r.frame)
    out: list[dict] = []
    prev: RawFrame | None = None
    for cur in ordered_raws:
        events: list[dict] = []
        for eid in ordered:
            for data in detectors[eid](prev, cur):
                events.append({"type": eid, "data": data})
        if events:
            out.append({"frame": cur.frame, "events": events})
        prev = cur
    return out


def _scenario_range(scenario: dict) -> tuple[int, int]:
    """清单显式帧范围（scenario_case 缺省时按 DSL 解析补齐）。"""
    inp = scenario.get("input") or {}
    start, end = inp.get("start_frame"), inp.get("end_frame")
    if inp.get("kind") == "scenario_case" and (start is None or end is None):
        from scenario_run import parse_scenario

        frames = parse_scenario(schema.ROOT / inp["file"])["frames"]
        start, end = 1, frames
    return int(start), int(end)


def build_stream(
    obs: dict,
    scenario: dict,
    raws: list[RawFrame],
    *,
    mapping_version: str,
    emitter: dict,
    input_sha256: str,
    pre_roll_frames: int = 0,
) -> tuple[dict, list[dict]]:
    """产出 (header, frame records)；state 只写声明字段，缺失不写默认值。"""
    start, end = _scenario_range(scenario)
    n = end - start + 1
    header = {
        "kind": "header",
        "schema_version": SCHEMA_VERSION,
        "scenario": scenario["id"],
        "profile": "fidelity",
        "emitter": emitter,
        "input": {
            "source": (scenario.get("input") or {}).get("kind"),
            "file": (scenario.get("input") or {}).get("file"),
            "sha256": input_sha256,
            "start_frame": start,
            "end_frame": end,
        },
        "frames": n,
        "mapping_version": mapping_version,
        "alignment": {"pre_roll_frames": pre_roll_frames},
    }
    field_specs = {f["id"]: f for f in obs.get("fields", [])}
    event_map = {f["frame"]: f["events"] for f in detect_events(obs, raws, scenario)}
    by_frame = {r.frame: r for r in raws}
    records: list[dict] = []
    for f in range(1, n + 1):
        raw = by_frame.get(f)
        state: dict = {}
        if raw is not None:
            for fid in scenario.get("observe_fields") or []:
                try:
                    state[fid] = eval_field(field_specs[fid], raw)
                except KeyError:
                    continue
        records.append(
            {"kind": "frame", "frame": f, "state": state, "events": list(event_map.get(f, []))}
        )
    return header, records
