"""契约清单加载/校验与规范序列化（实现规格：docs/spec/presentation-contract.md §4–§5）。"""
from __future__ import annotations

import hashlib
import json
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
TOOLS_DIR = Path(__file__).resolve().parents[1]
if str(TOOLS_DIR) not in sys.path:
    sys.path.insert(0, str(TOOLS_DIR))

SCHEMA_VERSION = "presentation-contract-v1"
OBSERVATION_MAP_VERSION = "observation-map-v1"
SCENARIOS_VERSION = "scenarios-v1"
TOLERANCES_VERSION = "tolerances-v1"

# phase_tolerance.reason 必须引用的证据指针（known-gap 编号 / ASM bank:addr / 帧号）。
# 各指针须独立成词（避免 "diff1"/"ref1"/"12:3456" 这类子串假阳性）；ASM 地址用大写十六进制。
_PHASE_REASON_RE = re.compile(
    r"(?<![0-9A-Za-z])known-gap \d+(?![0-9A-Za-z])"
    r"|(?<![0-9A-Za-z])[0-9A-F]{2}:[0-9A-F]{4}(?![0-9A-Za-z])"
    r"|(?<![0-9A-Za-z])f\d+(?![0-9A-Za-z])"
)

DEFAULT_DATA_DIR = ROOT / "data" / "contract"

FIELD_DOMAINS = ("player", "flow", "world", "enemy", "item", "audio", "system")
FIELD_TYPES = ("int", "bool", "str")
FIELD_RULES = ("ram_u8", "ram_i8", "ram_u16le", "ram_bool", "ram_bits", "derived")

EVENT_CATEGORIES: dict[str, tuple[str, ...]] = {
    "流程": ("game_mode_changed", "ending_reached"),
    "世界": ("room_entered", "area_changed", "door_opened", "elevator_used"),
    "玩家动作": (
        "player_jumped", "player_shot", "player_beam_fired",
        "player_missile_fired", "player_bomb_placed",
    ),
    "战斗": ("enemy_hit", "enemy_killed", "player_damaged", "player_died", "player_respawned"),
    "道具": ("item_spawned", "item_collected"),
    "音频": ("music_started", "sfx_triggered"),
    "流程文本": ("password_submitted",),
}
EVENT_IDS = tuple(eid for ids in EVENT_CATEGORIES.values() for eid in ids)

T1_REQUIRED_EVENTS = ("ending_reached", "area_changed", "item_collected", "enemy_killed", "room_entered")

PROVISION_NAMES: dict[str, tuple[int, int]] = {
    "gear": (0, 255),
    "missiles": (0, 255),
    "max_missiles": (0, 255),
    "health": (0, 999),
    "missile_mode": (0, 1),
    # 门过渡状态（原版 `$0056 DoorEntryStatus`）：pan 结束残留 5 需显式写回 0；
    # 非放置组 provision，允许任意帧，但不得与 room 组同帧（room 组已写 $0056=1）。
    # 范围只允许低值 0..=5；原版还使用 bit7 标记（$81..$84，`SamusInDoor ora #$80`）
    # 表示过门中段，当前不提供 MSB 值注入（需要时再评估扩展或用其它场景覆盖）。
    "door_entry_status": (0, 5),
    # 雕像/进度状态（原版 `$687B KraidStatueStatus` / `$687C RidleyStatueStatus`）：
    # 0=未击败；1/2=Boss 已击败（闪烁可抬升）；bit7 置位 = 已抬升（`UpdateStatue_Raise
    # 07:DA3D` `ora #$80`）。非放置组 provision，允许任意帧（不与放置组冲突）。
    "kraid_status": (0, 255),
    "ridley_status": (0, 255),
    # 分段验证放置组（room 触发，须同帧给 map_x/map_y；direction 仅用于 frame+140
    # 写回横向方向，不决定 pan 起始方向——起始固定 Right=原版夹具 $0049=3）。
    # 目标区域（0..=4：Brinstar/Norfair/Kraid/Tourian/Ridley）。只在放置组内
    # 与 room 同帧给出（缺省 = 当前区），跨区放置 = 换区语义；须与 room 同帧。
    # 仅用于跨区场景：显式 area == 当前区时 NES 夹具仍清敌/触发 BankInit，
    # 现代仅跨区切换，不作场景语义（见 known-gap 6）。
    "area": (0, 4),
    "room": (0, 255),
    "map_x": (0, 31),
    "map_y": (0, 31),
    "player_x": (0, 255),
    "player_y": (0, 255),
    "direction": (0, 3),
}

# 放置组 provision 名（同帧须有 room；room 所在帧须有 map_x/map_y）。
PLACEMENT_PROVISIONS = ("area", "room", "map_x", "map_y", "player_x", "player_y", "direction")

_KEBAB_RE = re.compile(r"^[a-z0-9]+(?:-[a-z0-9]+)*$")


def canonical_json(value: object) -> str:
    return json.dumps(value, ensure_ascii=False, sort_keys=True, separators=(",", ":"))


def parse_addr(value: object) -> int:
    """NES 地址：int 0..=0xFFFF 或十六进制字符串 "0x006E"。"""
    if isinstance(value, bool):
        raise ValueError(f"地址不能是 bool: {value!r}")
    if isinstance(value, int):
        addr = value
    elif isinstance(value, str) and value.lower().startswith("0x"):
        try:
            addr = int(value, 16)
        except ValueError as e:
            raise ValueError(f"非法十六进制地址: {value!r}") from e
    else:
        raise ValueError(f"地址必须是 int 或 0x 十六进制字符串: {value!r}")
    if not 0 <= addr <= 0xFFFF:
        raise ValueError(f"地址越界: {value!r}")
    return addr


def parse_address_range(value: object) -> tuple[int, int]:
    """地址范围：单点 "0xNNNN" 或闭区间 "0xNNNN-0xMMMM"（升序）。"""
    if not isinstance(value, str) or not value.strip():
        raise ValueError(f"地址范围必须是非空字符串: {value!r}")
    text = value.strip()
    if "-" in text:
        parts = text.split("-")
        if len(parts) != 2:
            raise ValueError(f"格式错误的地址范围: {value!r}")
        start = parse_addr(parts[0].strip())
        end = parse_addr(parts[1].strip())
        if start > end:
            raise ValueError(f"地址范围起止倒置: {value!r}")
        return start, end
    addr = parse_addr(text)
    return addr, addr


def mapping_version(obs_map: dict) -> str:
    body = {k: v for k, v in obs_map.items() if k != "mapping_version"}
    return hashlib.sha256(canonical_json(body).encode("utf-8")).hexdigest()


def category_of(event_id: str) -> str:
    for category, ids in EVENT_CATEGORIES.items():
        if event_id in ids:
            return category
    raise KeyError(f"未知事件 id: {event_id!r}")


def load_manifests(data_dir: Path) -> tuple[dict, dict, dict]:
    base = Path(data_dir)
    obs = json.loads((base / "observation_map.json").read_text(encoding="utf-8"))
    scenarios = json.loads((base / "scenarios.json").read_text(encoding="utf-8"))
    tolerances = json.loads((base / "tolerances.json").read_text(encoding="utf-8"))
    return obs, scenarios, tolerances


def _is_kebab(value: object) -> bool:
    return isinstance(value, str) and bool(_KEBAB_RE.match(value))


def _nonempty_str(value: object) -> bool:
    return isinstance(value, str) and bool(value.strip())


def _evidence_ok(value: object) -> bool:
    return isinstance(value, list) and bool(value) and all(_nonempty_str(v) for v in value)


def validate_observation_map(
    obs: dict,
    registered_rules: set[str] | None = None,
    registered_detectors: set[str] | None = None,
) -> list[str]:
    errs: list[str] = []
    if not isinstance(obs, dict):
        return ["observation_map 必须是对象"]
    if obs.get("schema_version") != OBSERVATION_MAP_VERSION:
        errs.append(f"observation_map.schema_version 应为 {OBSERVATION_MAP_VERSION}")
    mv = obs.get("mapping_version")
    if not isinstance(mv, str):
        errs.append("observation_map 缺 mapping_version")
    else:
        expect = mapping_version(obs)
        if mv != expect:
            errs.append(f"mapping_version 不符：声明 {mv}，计算 {expect}")
    fields = obs.get("fields")
    events = obs.get("events")
    if not isinstance(fields, list) or not fields:
        errs.append("observation_map.fields 必须是非空列表")
        fields = []
    if not isinstance(events, list) or not events:
        errs.append("observation_map.events 必须是非空列表")
        events = []

    seen_fields: set[str] = set()
    for i, field in enumerate(fields):
        if not isinstance(field, dict):
            errs.append(f"fields[{i}] 必须是对象")
            continue
        fid = field.get("id")
        if not isinstance(fid, str) or "." not in fid:
            errs.append(f"fields[{i}] 缺合法 id（<域>.<名字>）")
        else:
            if fid in seen_fields:
                errs.append(f"字段 id 重复: {fid}")
            seen_fields.add(fid)
            domain = fid.split(".", 1)[0]
            if domain not in FIELD_DOMAINS:
                errs.append(f"字段 {fid} 域非法: {domain}")
        if field.get("type") not in FIELD_TYPES:
            errs.append(f"字段 {fid} type 非法: {field.get('type')!r}")
        oracle = field.get("oracle")
        rule = oracle.get("rule") if isinstance(oracle, dict) else None
        if rule not in FIELD_RULES:
            errs.append(f"字段 {fid} oracle.rule 非法: {rule!r}")
        elif rule == "derived":
            addresses = oracle.get("addresses") if isinstance(oracle, dict) else None
            if not isinstance(addresses, list) or not addresses:
                errs.append(f"字段 {fid} derived 缺非空 oracle.addresses")
            else:
                prev_end = -1
                for item in addresses:
                    try:
                        start, end = parse_address_range(item)
                    except ValueError as e:
                        errs.append(f"字段 {fid} oracle.addresses 非法: {e}")
                        continue
                    if start <= prev_end:
                        errs.append(f"字段 {fid} oracle.addresses 必须按地址升序且不得重叠")
                    prev_end = max(prev_end, end)
        else:
            if not isinstance(oracle, dict) or "addr" not in oracle:
                errs.append(f"字段 {fid} 规则 {rule} 缺 addr")
            else:
                try:
                    parse_addr(oracle["addr"])
                except ValueError as e:
                    errs.append(f"字段 {fid} addr 非法: {e}")
        if rule == "ram_bits":
            params = oracle.get("params") if isinstance(oracle, dict) else None
            if not isinstance(params, dict) or not all(
                isinstance(params.get(k), int) and not isinstance(params.get(k), bool)
                for k in ("mask", "shift")
            ):
                errs.append(f"字段 {fid} ram_bits 需要 int 参数 mask/shift")
        since = field.get("since")
        if not isinstance(since, str) or not since.strip():
            errs.append(f"字段 {fid} 缺非空 since")
        if field.get("status") != "verified":
            errs.append(f"字段 {fid} 必须 status=verified")
        if not _evidence_ok(field.get("evidence")):
            errs.append(f"字段 {fid} 缺非空 evidence")
        if registered_rules is not None and rule not in registered_rules:
            errs.append(f"字段 {fid} rule {rule!r} 未在 oracle_adapter 注册")

    seen_events: set[str] = set()
    for i, event in enumerate(events):
        if not isinstance(event, dict):
            errs.append(f"events[{i}] 必须是对象")
            continue
        eid = event.get("id")
        if eid not in EVENT_IDS:
            errs.append(f"events[{i}] 事件 id 非法（不在规格 §4.5 目录）: {eid!r}")
        if isinstance(eid, str):
            if eid in seen_events:
                errs.append(f"事件 id 重复: {eid}")
            seen_events.add(eid)
        data = event.get("data")
        if not isinstance(data, dict) or not all(t in FIELD_TYPES for t in data.values()):
            errs.append(f"事件 {eid} data 必须是 字段名→类型 字典（类型在 {FIELD_TYPES}）")
        oracle = event.get("oracle")
        detector = oracle.get("detector") if isinstance(oracle, dict) else None
        if not _nonempty_str(detector):
            errs.append(f"事件 {eid} 缺 oracle.detector")
        elif registered_detectors is not None and detector not in registered_detectors:
            errs.append(f"事件 {eid} 检测器 {detector!r} 未在 oracle_adapter 注册")
        if event.get("status") != "verified":
            errs.append(f"事件 {eid} 必须 status=verified")
        if not _evidence_ok(event.get("evidence")):
            errs.append(f"事件 {eid} 缺非空 evidence")

    for category, ids in EVENT_CATEGORIES.items():
        if not any(eid in seen_events for eid in ids):
            errs.append(f"事件类别 {category} 未登记任何事件")

    return errs


def validate_tolerances(
    tolerances: dict,
    *,
    obs: dict,
    scenarios: dict | None = None,
) -> list[str]:
    errs: list[str] = []
    if not isinstance(tolerances, dict):
        return ["tolerances 必须是对象"]
    if tolerances.get("schema_version") != TOLERANCES_VERSION:
        errs.append(f"tolerances.schema_version 应为 {TOLERANCES_VERSION}")
    entries = tolerances.get("tolerances")
    if not isinstance(entries, list):
        errs.append("tolerances.tolerances 必须是列表")
        entries = []
    verified_events = {
        e.get("id")
        for e in (obs.get("events") or [])
        if isinstance(e, dict) and e.get("status") == "verified"
    }
    seen: set[str] = set()
    for i, tol in enumerate(entries):
        if not isinstance(tol, dict):
            errs.append(f"tolerances[{i}] 必须是对象")
            continue
        tid = tol.get("id")
        if not _is_kebab(tid):
            errs.append(f"tolerances[{i}] id 必须 kebab-case: {tid!r}")
        elif tid in seen:
            errs.append(f"容差 id 重复: {tid}")
        else:
            seen.add(tid)
        if tol.get("kind") != "lag_window":
            errs.append(f"容差 {tid} kind 必须为 lag_window")
        segment = tol.get("segment")
        if not isinstance(segment, dict):
            errs.append(f"容差 {tid} 缺 segment")
        else:
            lo, hi = segment.get("from_frame"), segment.get("to_frame")
            if not all(isinstance(v, int) and not isinstance(v, bool) for v in (lo, hi)):
                errs.append(f"容差 {tid} segment.from_frame/to_frame 必须是 int")
            elif not (1 <= lo <= hi):
                errs.append(f"容差 {tid} segment 窗口非法: {lo}..{hi}")
        events = tol.get("events")
        if not isinstance(events, list) or not events:
            errs.append(f"容差 {tid} events 必须是非空列表")
        elif not all(isinstance(eid, str) for eid in events):
            errs.append(f"容差 {tid} events 必须是非空字符串列表")
        else:
            for eid in events:
                if eid not in verified_events:
                    errs.append(f"容差 {tid} 引用未 verified 事件: {eid!r}")
            if len(set(events)) != len(events):
                errs.append(f"容差 {tid} events 有重复")
        shift = tol.get("max_shift_frames")
        if not isinstance(shift, int) or isinstance(shift, bool) or shift < 0:
            errs.append(f"容差 {tid} max_shift_frames 必须是非负 int")
        if not _nonempty_str(tol.get("reason")):
            errs.append(f"容差 {tid} 缺 reason")
        if not _nonempty_str(tol.get("evidence")):
            errs.append(f"容差 {tid} 缺 evidence")
    return errs


def _effective_frame_range(
    scenario: dict,
    *,
    repo_root: Path,
) -> tuple[int, int, list[str]]:
    """按输入种类返回 (start_frame, end_frame, errors)，顺带检查清单声明。"""
    errs: list[str] = []
    sid = scenario.get("id", "?")
    inp = scenario.get("input")
    if not isinstance(inp, dict):
        return 1, 0, [f"场景 {sid} 缺 input"]
    kind = inp.get("kind")
    file = inp.get("file")
    if kind not in ("scenario_case", "movie_slice"):
        return 1, 0, [f"场景 {sid} input.kind 非法: {kind!r}"]
    if not _nonempty_str(file):
        return 1, 0, [f"场景 {sid} input.file 缺失"]
    path = Path(repo_root) / file
    if not path.is_file():
        return 1, 0, [f"场景 {sid} 输入文件不存在: {file}"]
    start, end = inp.get("start_frame"), inp.get("end_frame")
    if kind == "scenario_case":
        try:
            from scenario_run import parse_scenario

            frames = parse_scenario(path).get("frames")
        except Exception as e:  # noqa: BLE001 - 解析失败一律记清单错误
            return 1, 0, [f"场景 {sid} 输入 DSL 解析失败: {e}"]
        if not isinstance(frames, int) or isinstance(frames, bool) or frames <= 0:
            return 1, 0, [f"场景 {sid} 输入 DSL 缺正整数 frames"]
        if start is not None or end is not None:
            if not _is_int(start) or not _is_int(end):
                errs.append(f"场景 {sid} scenario_case 的 start_frame/end_frame 必须是 int")
            elif start != 1 or end != frames:
                errs.append(f"场景 {sid} scenario_case 的 start_frame/end_frame 必须为 1/{frames}，或省略")
        return 1, frames, errs
    if not (isinstance(start, int) and not isinstance(start, bool)):
        errs.append(f"场景 {sid} movie_slice 必须显式给出 int start_frame")
        return 1, 0, errs
    if not (isinstance(end, int) and not isinstance(end, bool)):
        errs.append(f"场景 {sid} movie_slice 必须显式给出 int end_frame")
        return 1, 0, errs
    if not (1 <= start <= end):
        errs.append(f"场景 {sid} movie_slice 帧范围非法: {start}..{end}")
    return start, end, errs


def validate_scenarios(
    scenarios: dict,
    obs: dict,
    tolerances: dict,
    *,
    data_dir: Path,
    repo_root: Path,
) -> list[str]:
    del data_dir  # 清单交叉检查只用传入的已加载对象
    errs: list[str] = []
    if not isinstance(scenarios, dict):
        return ["scenarios 必须是对象"]
    if scenarios.get("schema_version") != SCENARIOS_VERSION:
        errs.append(f"scenarios.schema_version 应为 {SCENARIOS_VERSION}")
    items = scenarios.get("scenarios")
    if not isinstance(items, list):
        errs.append("scenarios.scenarios 必须是列表")
        return errs

    verified_fields = {
        f.get("id")
        for f in (obs.get("fields") or [])
        if isinstance(f, dict) and f.get("status") == "verified"
    }
    verified_events = {
        e.get("id")
        for e in (obs.get("events") or [])
        if isinstance(e, dict) and e.get("status") == "verified"
    }
    tol_entries = tolerances.get("tolerances") if isinstance(tolerances, dict) else []
    tol_ids = {
        t.get("id") for t in (tol_entries or []) if isinstance(t, dict)
    }
    has_ending_kind = "flow.ending_kind" in verified_fields

    seen: set[str] = set()
    for i, sc in enumerate(items):
        if not isinstance(sc, dict):
            errs.append(f"scenarios[{i}] 必须是对象")
            continue
        sid = sc.get("id")
        if not _is_kebab(sid):
            errs.append(f"scenarios[{i}] id 必须 kebab-case: {sid!r}")
        elif sid in seen:
            errs.append(f"场景 id 重复: {sid}")
        else:
            seen.add(sid)
        if not _nonempty_str(sc.get("title")) or not _nonempty_str(sc.get("purpose")):
            errs.append(f"场景 {sid} 需要非空 title/purpose")
        tier = sc.get("tier")
        if tier not in ("T1", "T2"):
            errs.append(f"场景 {sid} tier 非法: {tier!r}")
        if sc.get("profile") != "fidelity":
            errs.append(f"场景 {sid} profile 必须为 fidelity")

        start, end, inp_errs = _effective_frame_range(sc, repo_root=repo_root)
        errs.extend(inp_errs)

        obs_fields = sc.get("observe_fields")
        obs_events = sc.get("observe_events")
        if not isinstance(obs_fields, list) or not all(isinstance(x, str) for x in obs_fields):
            errs.append(f"场景 {sid} observe_fields 必须是字符串列表")
            obs_fields = []
        if not isinstance(obs_events, list) or not all(isinstance(x, str) for x in obs_events):
            errs.append(f"场景 {sid} observe_events 必须是字符串列表")
            obs_events = []
        if not obs_fields and not obs_events:
            errs.append(f"场景 {sid} observe_fields/observe_events 至少一项非空")
        for fid in obs_fields:
            if fid not in verified_fields:
                errs.append(f"场景 {sid} 引用未 verified 字段: {fid}")
        for eid in obs_events:
            if eid not in verified_events:
                errs.append(f"场景 {sid} 引用未 verified 事件: {eid}")

        checkpoints = sc.get("checkpoints")
        if not isinstance(checkpoints, list) or not all(
            isinstance(c, int) and not isinstance(c, bool) for c in checkpoints
        ):
            errs.append(f"场景 {sid} checkpoints 必须是 int 列表")
            checkpoints = []
        else:
            if any(b <= a for a, b in zip(checkpoints, checkpoints[1:])):
                errs.append(f"场景 {sid} checkpoints 必须严格升序且唯一")
            for c in checkpoints:
                if not (start <= c <= end):
                    errs.append(f"场景 {sid} 检查点 {c} 不在帧范围 {start}..{end}")

        ids = sc.get("tolerance_ids")
        if not isinstance(ids, list) or not all(isinstance(x, str) for x in ids):
            errs.append(f"场景 {sid} tolerance_ids 必须是字符串列表")
            ids = []
        for tid in ids:
            if tid not in tol_ids:
                errs.append(f"场景 {sid} 引用不存在的容差: {tid}")

        if (ids or tier == "T1") and end not in checkpoints:
            errs.append(f"场景 {sid} 使用容差或 T1 时 checkpoints 必须含 end_frame={end}")

        # shot_range / frame_compare 的消费端（manifest.rs::wants_shot、
        # observer.rs 按 local_frame 截图、compare.py 按本地帧列表索引）都用
        # 本地帧 1..=frames（frames = end - start + 1），不是调度帧 start..=end。
        # movie_slice 且 start_frame != 1 时两者不同，校验必须按本地帧。
        frames_count = end - start + 1

        shot_range = sc.get("shot_range")
        if shot_range is not None:
            if (
                not isinstance(shot_range, list)
                or len(shot_range) != 2
                or not all(_is_int(x) for x in shot_range)
            ):
                errs.append(f"场景 {sid} shot_range 必须是 [from_frame,to_frame] 两个 int")
            else:
                s0, s1 = shot_range
                if not (1 <= s0 <= s1 <= frames_count):
                    errs.append(
                        f"场景 {sid} shot_range {s0}..{s1} 须满足 1 <= from <= to <= {frames_count}（本地帧）"
                    )

        frame_compare = sc.get("frame_compare")
        if frame_compare is not None:
            label = f"场景 {sid} frame_compare"
            if not isinstance(frame_compare, dict):
                errs.append(f"{label} 必须是对象")
            else:
                extra = set(frame_compare) - {"from_frame", "to_frame", "shift", "phase_tolerance"}
                if extra:
                    errs.append(f"{label} 有未知键: {sorted(extra)}")
                fc_from = frame_compare.get("from_frame")
                fc_to = frame_compare.get("to_frame")
                if not _is_int(fc_from) or not _is_int(fc_to):
                    errs.append(f"{label} 需要整数字段 from_frame/to_frame")
                elif not (1 <= fc_from <= fc_to <= frames_count):
                    errs.append(
                        f"{label} 区间 {fc_from}..{fc_to} 须满足 1 <= from_frame <= to_frame <= {frames_count}（本地帧）"
                    )
                shift = frame_compare.get("shift", 0)
                if not _is_int(shift):
                    errs.append(f"{label}.shift 必须是 int")
                elif _is_int(fc_from) and _is_int(fc_to):
                    if not (1 <= fc_from + shift and fc_to + shift <= frames_count):
                        errs.append(
                            f"{label} 区间加 shift={shift} 后超出本地帧范围 1..{frames_count}"
                        )
                if "phase_tolerance" in frame_compare:
                    phase = frame_compare["phase_tolerance"]
                    plabel = f"{label}.phase_tolerance"
                    if not isinstance(phase, dict):
                        errs.append(f"{plabel} 必须是对象")
                    else:
                        p_extra = set(phase) - {"frames", "fields", "reason", "evidence"}
                        if p_extra:
                            errs.append(f"{plabel} 有未知键: {sorted(p_extra)}")
                        p_frames = phase.get("frames")
                        if not _is_int(p_frames):
                            errs.append(f"{plabel}.frames 必须是 int")
                        elif p_frames not in (0, 1):
                            errs.append(f"{plabel}.frames 只允许 0 或 1")
                        p_fields = phase.get("fields")
                        sc_fields = [
                            f for f in (sc.get("observe_fields") or []) if isinstance(f, str)
                        ]
                        if (
                            not isinstance(p_fields, list)
                            or not p_fields
                            or not all(isinstance(f, str) for f in p_fields)
                        ):
                            errs.append(f"{plabel}.fields 必须是非空字符串列表")
                        else:
                            bad = [f for f in p_fields if f not in sc_fields]
                            if bad:
                                errs.append(
                                    f"{plabel}.fields 含未在 observe_fields 声明的字段: {bad}"
                                )
                        p_reason = phase.get("reason")
                        if not isinstance(p_reason, str) or not p_reason.strip():
                            errs.append(f"{plabel}.reason 必须是非空字符串")
                        elif not _PHASE_REASON_RE.search(p_reason):
                            errs.append(
                                f"{plabel}.reason 须引用证据指针（known-gap 编号 / ASM bank:addr / 报告帧号）"
                            )
                        if "evidence" in phase and (
                            not isinstance(phase["evidence"], str)
                            or not phase["evidence"].strip()
                        ):
                            errs.append(f"{plabel}.evidence 必须是非空字符串")

        alignment = sc.get("oracle_alignment")
        if alignment is not None:
            kind = sc.get("input", {}).get("kind") if isinstance(sc.get("input"), dict) else None
            if not isinstance(alignment, dict):
                errs.append(f"场景 {sid} oracle_alignment 必须是对象")
            else:
                pre = alignment.get("pre_roll_frames")
                if not isinstance(pre, int) or isinstance(pre, bool) or pre < 0:
                    errs.append(f"场景 {sid} oracle_alignment.pre_roll_frames 必须是非负 int")
                else:
                    if kind != "scenario_case" and pre != 0:
                        errs.append(
                            f"场景 {sid} movie_slice 不得登记非零 oracle_alignment（pre_roll_frames 必须为 0 或省略）"
                        )
                    if pre > 0 and not _nonempty_str(alignment.get("evidence")):
                        errs.append(f"场景 {sid} pre_roll_frames={pre} 非零必须附 evidence")
                extra = set(alignment) - {"pre_roll_frames", "evidence"}
                if extra:
                    errs.append(f"场景 {sid} oracle_alignment 有未知键: {sorted(extra)}")

        kind = sc.get("input", {}).get("kind") if isinstance(sc.get("input"), dict) else None
        provisions = sc.get("provisions")
        if provisions is not None:
            if not isinstance(provisions, list):
                errs.append(f"场景 {sid} 的 provisions 必须是列表")
            else:
                if kind != "scenario_case" and provisions:
                    errs.append(
                        f"场景 {sid} 是 {kind} 输入，不得含非空 provisions"
                    )
                seen_provisions: set[tuple[int, str]] = set()
                for pi, prov in enumerate(provisions):
                    label = f"场景 {sid} provisions[{pi}]"
                    if not isinstance(prov, dict):
                        errs.append(f"{label} 必须是对象")
                        continue
                    extra = set(prov) - {"frame", "name", "value"}
                    if extra:
                        errs.append(f"{label} 有未知键: {sorted(extra)}")
                    pframe = prov.get("frame")
                    if not _is_int(pframe) or not (1 <= pframe <= end):
                        errs.append(f"{label}.frame 必须是 int 且 1..={end}: {pframe!r}")
                    name = prov.get("name")
                    if name not in PROVISION_NAMES:
                        errs.append(f"{label}.name 非法: {name!r}（允许 {sorted(PROVISION_NAMES)}）")
                    value = prov.get("value")
                    if not _is_int(value):
                        errs.append(f"{label}.value 必须是 int: {value!r}")
                    elif isinstance(name, str) and name in PROVISION_NAMES:
                        lo, hi = PROVISION_NAMES[name]
                        if not (lo <= value <= hi):
                            errs.append(f"{label}.value 越界（{name} 需 {lo}..={hi}）: {value!r}")
                    if isinstance(name, str) and _is_int(pframe):
                        key = (pframe, name)
                        if key in seen_provisions:
                            errs.append(f"{label} 重复的 (frame,name)=({pframe},{name!r})")
                        seen_provisions.add(key)
                provision_groups: dict[int, set[str]] = {}
                for prov in provisions:
                    if not isinstance(prov, dict):
                        continue
                    pframe = prov.get("frame")
                    name = prov.get("name")
                    if isinstance(name, str) and _is_int(pframe):
                        provision_groups.setdefault(pframe, set()).add(name)
                for pframe, names in sorted(provision_groups.items()):
                    if "room" in names and "door_entry_status" in names:
                        errs.append(
                            f"场景 {sid} provisions(frame={pframe}) 同帧不得同时给出 room 与 "
                            "door_entry_status（room 组已写 $0056=1，会静默覆盖）"
                        )
                    placement_used = sorted(set(names) & set(PLACEMENT_PROVISIONS))
                    if not placement_used:
                        continue
                    if "room" not in names:
                        errs.append(
                            f"场景 {sid} provisions(frame={pframe}) 的 {','.join(placement_used)} 须与 room 同帧成组"
                        )
                        continue
                    for need in ("map_x", "map_y"):
                        if need not in names:
                            errs.append(
                                f"场景 {sid} provisions(frame={pframe}) 的 room 组须同时给出 {need}"
                            )
                # 放置组间隔 ≥141 帧：pan（约 130 帧）+ +140 方向写回窗口内
                # 不允许第二组，避免写回与另一段 pan 交错。
                room_frames = sorted(
                    pframe for pframe, names in provision_groups.items() if "room" in names
                )
                for prev, cur in zip(room_frames, room_frames[1:]):
                    if cur - prev < 141:
                        errs.append(
                            f"场景 {sid} room 放置组间隔 {cur - prev} 帧（frame={prev}→{cur}）< 141"
                            "（pan+方向写回窗口内禁止第二组）"
                        )

        if tier == "T1":
            missing = [e for e in T1_REQUIRED_EVENTS if e not in obs_events]
            if missing:
                errs.append(f"场景 {sid} T1 缺必备事件: {','.join(missing)}")
            if "flow.mode" not in obs_fields:
                errs.append(f"场景 {sid} T1 的 observe_fields 必须含 flow.mode")
            if has_ending_kind and "flow.ending_kind" not in obs_fields:
                errs.append(f"场景 {sid} T1 的 observe_fields 必须含已登记的 flow.ending_kind")
            if not any(
                (f.startswith("player.") or f.startswith("flow.")) and f != "flow.mode"
                for f in obs_fields
            ):
                errs.append(
                    f"场景 {sid} T1 的 observe_fields 除 flow.mode 外还需至少一个 player./flow. 字段"
                )
        if isinstance(ids, list):
            errs.extend(
                validate_scenario_tolerances(sc, tolerances, obs, repo_root=repo_root)
            )
    return errs


def validate_manifests(
    obs: dict,
    scenarios: dict,
    tolerances: dict,
    *,
    data_dir: Path,
    repo_root: Path,
    registered_rules: set[str] | None = None,
    registered_detectors: set[str] | None = None,
) -> list[str]:
    errs = validate_observation_map(obs, registered_rules, registered_detectors)
    errs += validate_tolerances(tolerances, obs=obs, scenarios=scenarios)
    errs += validate_scenarios(scenarios, obs, tolerances, data_dir=data_dir, repo_root=repo_root)
    return errs


class StreamError(Exception):
    """观测流读取/结构错误（由 CLI 捕获转退出码 2）。"""


def _nonempty_str(value: object) -> bool:
    return isinstance(value, str) and bool(value.strip())


def read_stream(path: Path) -> tuple[dict, list[dict]]:
    try:
        text = Path(path).read_text(encoding="utf-8")
    except (OSError, UnicodeDecodeError) as e:
        raise StreamError(f"读取观测流失败: {e}") from e
    lines = text.splitlines()
    if not lines:
        raise StreamError("观测流为空")
    records: list[dict] = []
    for i, line in enumerate(lines, 1):
        if not line.strip():
            raise StreamError(f"第 {i} 行为空行")
        try:
            rec = json.loads(line)
        except json.JSONDecodeError as e:
            raise StreamError(f"第 {i} 行 JSON 解析失败: {e}") from e
        if not isinstance(rec, dict):
            raise StreamError(f"第 {i} 行必须是 JSON 对象")
        records.append(rec)
    header = records[0]
    if header.get("kind") != "header":
        raise StreamError("第 1 行必须是 header 记录")
    frames: list[dict] = []
    for i, rec in enumerate(records[1:], 2):
        if rec.get("kind") != "frame":
            raise StreamError(f"第 {i} 行不是 frame 记录")
        frames.append(rec)
    return header, frames


def _is_int(value: object) -> bool:
    return isinstance(value, int) and not isinstance(value, bool)


def _stream_expected_frames(scenario: dict, *, repo_root: Path) -> tuple[int, int, int, list[str]]:
    start, end, errs = _effective_frame_range(scenario, repo_root=repo_root)
    expected = end - start + 1 if end >= start else 0
    return start, end, expected, errs


def validate_stream(
    header: dict,
    frames: list[dict],
    scenario: dict,
    obs: dict,
    *,
    obs_fields: list[str] | None = None,
    obs_events: list[str] | None = None,
    repo_root: Path = ROOT,
) -> list[str]:
    """按规格 §4.2/§4.3 校验一条规范观测流。"""
    del obs_fields, obs_events  # 逐帧结构校验与声明无关：额外字段/未声明事件忽略
    errs: list[str] = []
    if not isinstance(header, dict):
        return ["header 必须是 JSON 对象"]
    if header.get("kind") != "header":
        errs.append("header.kind 必须为 header")
    if header.get("schema_version") != SCHEMA_VERSION:
        errs.append(f"header.schema_version 应为 {SCHEMA_VERSION}")
    if header.get("scenario") != scenario.get("id"):
        errs.append(f"header.scenario 与场景不一致: {header.get('scenario')!r}")
    if header.get("profile") != "fidelity":
        errs.append("header.profile 必须为 fidelity")
    emitter = header.get("emitter")
    if not isinstance(emitter, dict):
        errs.append("header.emitter 必须是对象")
    else:
        if emitter.get("kind") not in ("oracle", "impl"):
            errs.append("header.emitter.kind 必须为 oracle 或 impl")
        if not _nonempty_str(emitter.get("tool")):
            errs.append("header.emitter.tool 必须是非空字符串")
        if not _nonempty_str(emitter.get("build")):
            errs.append("header.emitter.build 必须是非空字符串")
    start, end, expected, range_errs = _stream_expected_frames(scenario, repo_root=repo_root)
    errs.extend(range_errs)
    inp = header.get("input")
    sinp = scenario.get("input") if isinstance(scenario.get("input"), dict) else {}
    if not isinstance(inp, dict):
        errs.append("header.input 必须是对象")
    else:
        if inp.get("source") != sinp.get("kind"):
            errs.append(f"header.input.source 应为 {sinp.get('kind')!r}")
        if inp.get("file") != sinp.get("file"):
            errs.append("header.input.file 与场景不一致")
        file = inp.get("file")
        if _nonempty_str(file):
            path = Path(repo_root) / file
            if not path.is_file():
                errs.append(f"header.input.file 不存在: {file}")
            else:
                sha = hashlib.sha256(path.read_bytes()).hexdigest()
                if inp.get("sha256") != sha:
                    errs.append("header.input.sha256 与输入文件实际 SHA-256 不符")
        else:
            errs.append("header.input.file 必须是非空字符串")
        inp_start, inp_end = inp.get("start_frame"), inp.get("end_frame")
        if not (_is_int(inp_start) and _is_int(inp_end)):
            errs.append("header.input.start_frame/end_frame 必须是 int")
        elif inp_start != start or inp_end != end:
            errs.append(f"header.input 帧范围应为 {start}..{end}")
    if not isinstance(frames, list):
        errs.append("frames 必须是列表")
        return errs
    hdr_frames = header.get("frames")
    if not _is_int(hdr_frames):
        errs.append("header.frames 必须是 int")
    elif hdr_frames != len(frames):
        errs.append(f"header.frames={hdr_frames!r} 与帧记录数 {len(frames)} 不符")
    if len(frames) != expected:
        errs.append(f"帧记录数 {len(frames)} 与有效帧数 {expected} 不符")
    if header.get("mapping_version") != obs.get("mapping_version"):
        errs.append("header.mapping_version 与观测映射表不一致")
    if "alignment" in header:
        align = header.get("alignment")
        if not isinstance(align, dict) or set(align) - {"pre_roll_frames"}:
            errs.append("header.alignment 只允许 pre_roll_frames 键")
        else:
            pre = align.get("pre_roll_frames", 0)
            if not _is_int(pre) or pre < 0:
                errs.append("header.alignment.pre_roll_frames 必须是非负 int")
            else:
                sc_align = scenario.get("oracle_alignment")
                sc_pre = sc_align.get("pre_roll_frames", 0) if isinstance(sc_align, dict) else 0
                if pre != sc_pre:
                    errs.append(f"header.alignment.pre_roll_frames 应为 {sc_pre}")
                if sinp.get("kind") == "movie_slice" and pre != 0:
                    errs.append("movie_slice 的 alignment.pre_roll_frames 必须为 0")
    elif isinstance(scenario.get("oracle_alignment"), dict) and scenario["oracle_alignment"].get("pre_roll_frames", 0) != 0:
        errs.append("场景登记了非零 oracle_alignment，header 缺 alignment")
    for idx, fr in enumerate(frames, start=1):
        if not isinstance(fr, dict):
            errs.append(f"帧记录 {idx} 必须是 JSON 对象")
            continue
        if fr.get("kind") != "frame":
            errs.append(f"帧 {idx} 的 kind 必须为 frame")
        if fr.get("frame") != idx or not _is_int(fr.get("frame")):
            errs.append(f"帧号必须从 1 连续递增：第 {idx} 条为 {fr.get('frame')!r}")
        state = fr.get("state")
        if not isinstance(state, dict):
            errs.append(f"帧 {idx} 的 state 必须是对象")
        else:
            for k, v in state.items():
                if not isinstance(k, str):
                    errs.append(f"帧 {idx} 的 state 键必须是字符串")
                elif not isinstance(v, (bool, int, str)):
                    errs.append(f"帧 {idx} 的 state[{k!r}] 必须是 JSON 标量")
        events = fr.get("events")
        if not isinstance(events, list):
            errs.append(f"帧 {idx} 的 events 必须是列表")
        else:
            for j, ev in enumerate(events):
                if not isinstance(ev, dict):
                    errs.append(f"帧 {idx} 事件 {j} 必须是对象")
                    continue
                if not _nonempty_str(ev.get("type")):
                    errs.append(f"帧 {idx} 事件 {j} 缺非空 type")
                if not isinstance(ev.get("data"), dict):
                    errs.append(f"帧 {idx} 事件 {j} 的 data 必须是对象")
    return errs


def stream_sha256(header: dict, frames: list[dict]) -> str:
    payload = "\n".join(canonical_json(r) for r in [header, *frames])
    return hashlib.sha256(payload.encode("utf-8")).hexdigest()


def validate_scenario_tolerances(
    scenario: dict,
    tolerances: dict,
    obs: dict,
    *,
    repo_root: Path = ROOT,
) -> list[str]:
    """按规格 §5.3 校验场景引用的 lag_window 窗口约束。"""
    del obs
    errs: list[str] = []
    sid = scenario.get("id", "?")
    ids = scenario.get("tolerance_ids")
    if not isinstance(ids, list) or not all(isinstance(x, str) for x in ids):
        return [f"场景 {sid} tolerance_ids 必须是字符串列表"]
    if not ids:
        return []
    entries = tolerances.get("tolerances") if isinstance(tolerances, dict) else None
    if not isinstance(entries, list):
        return [f"场景 {sid} 引用容差但 tolerances.tolerances 非法"]
    by_id = {t.get("id"): t for t in entries if isinstance(t, dict)}
    inp = scenario.get("input") if isinstance(scenario.get("input"), dict) else {}
    start, end, range_errs = _effective_frame_range(scenario, repo_root=repo_root)
    if range_errs:
        errs.extend(range_errs)
    checkpoints = sc_cps = scenario.get("checkpoints")
    if not isinstance(sc_cps, list):
        checkpoints = []
    windows: list[tuple[int, int, str]] = []
    for tid in ids:
        t = by_id.get(tid)
        if t is None:
            errs.append(f"场景 {sid} 引用不存在的容差: {tid}")
            continue
        if t.get("kind") != "lag_window":
            errs.append(f"场景 {sid} 容差 {tid} kind 必须为 lag_window")
        seg = t.get("segment")
        if not isinstance(seg, dict) or not all(
            _is_int(seg.get(k)) for k in ("from_frame", "to_frame")
        ):
            errs.append(f"场景 {sid} 容差 {tid} 缺合法 segment")
            continue
        lo, hi = seg["from_frame"], seg["to_frame"]
        if not (1 <= lo <= hi <= end):
            errs.append(f"场景 {sid} 容差 {tid} 窗口 {lo}..{hi} 越出场景帧范围 1..{end}")
            continue
        windows.append((lo, hi, tid))
        if hi == end:
            if end not in checkpoints:
                errs.append(f"场景 {sid} 容差 {tid} 窗口到达 end_frame={end} 但 checkpoints 未含 end_frame")
        elif not any(_is_int(c) and c > hi for c in checkpoints):
            errs.append(f"场景 {sid} 容差 {tid} 窗口 to_frame={hi} 之后缺检查点")
    windows.sort()
    for (lo1, hi1, t1), (lo2, hi2, t2) in zip(windows, windows[1:]):
        if lo2 <= hi1:
            errs.append(f"场景 {sid} 容差窗口重叠: {t1}({lo1}..{hi1}) 与 {t2}({lo2}..{hi2})")
    return errs
