from __future__ import annotations
import copy
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
DATA = ROOT / "data" / "contract"
sys.path.insert(0, str(ROOT / "tools"))
from contract import schema  # noqa: E402


def _load():
    return schema.load_manifests(DATA)


def _base_case():
    obs, scenarios, tol = _load()
    sc = copy.deepcopy(next(s for s in scenarios["scenarios"] if s["id"] == "boot-title-start"))
    return obs, tol, sc


def _validate(sc):
    obs, tol, _ = _base_case()
    manifest = {"schema_version": "scenarios-v1", "scenarios": [sc]}
    return schema.validate_scenarios(manifest, obs, tol, data_dir=DATA, repo_root=ROOT)


def _provision_errs(provisions):
    _, _, sc = _base_case()
    sc["provisions"] = provisions
    return [e for e in _validate(sc) if "provisions" in e]


def test_valid_case_provisions_are_accepted():
    _, _, sc = _base_case()
    end = sc["input"]["end_frame"]
    sc["provisions"] = [
        {"frame": 1, "name": "gear", "value": 0},
        {"frame": 1, "name": "missiles", "value": 255},
        {"frame": 10, "name": "max_missiles", "value": 0},
        {"frame": end, "name": "health", "value": 999},
        {"frame": end, "name": "missile_mode", "value": 1},
    ]
    assert _validate(sc) == []


def test_empty_provisions_list_is_accepted():
    _, _, sc = _base_case()
    sc["provisions"] = []
    assert _validate(sc) == []


def test_provisions_reject_bad_frame_name_and_value():
    cases = [
        [{"frame": 0, "name": "gear", "value": 1}],
        [{"frame": 1611, "name": "gear", "value": 1}],
        [{"frame": True, "name": "gear", "value": 1}],
        [{"frame": 1.0, "name": "gear", "value": 1}],
        [{"frame": "5", "name": "gear", "value": 1}],
        [{"frame": 5, "name": "unknown", "value": 1}],
        [{"frame": 5, "name": None, "value": 1}],
        [{"frame": 5, "name": "gear", "value": True}],
        [{"frame": 5, "name": "gear", "value": 1.0}],
        [{"frame": 5, "name": "gear", "value": "1"}],
        [{"frame": 5, "name": "gear", "value": 256}],
        [{"frame": 5, "name": "gear", "value": -1}],
        [{"frame": 5, "name": "missiles", "value": 256}],
        [{"frame": 5, "name": "max_missiles", "value": -1}],
        [{"frame": 5, "name": "health", "value": 1000}],
        [{"frame": 5, "name": "missile_mode", "value": 2}],
        [{"frame": 5, "name": "gear", "value": 1, "extra": 0}],
        ["not-an-object"],
    ]
    for provisions in cases:
        errs = _provision_errs(provisions)
        assert errs, f"应拒绝 provisions: {provisions!r}"
        assert all("boot-title-start" in e for e in errs), errs


def test_provisions_reject_duplicate_frame_name_but_allow_distinct_names():
    errs = _provision_errs([
        {"frame": 5, "name": "gear", "value": 1},
        {"frame": 5, "name": "gear", "value": 2},
    ])
    assert any("重复" in e and "boot-title-start" in e for e in errs), errs
    errs = _provision_errs([
        {"frame": 5, "name": "gear", "value": 1},
        {"frame": 5, "name": "health", "value": 300},
    ])
    assert errs == [], errs


def test_provisions_must_be_list():
    _, _, sc = _base_case()
    sc["provisions"] = {"frame": 1, "name": "gear", "value": 1}
    errs = _validate(sc)
    assert any("provisions" in e and "boot-title-start" in e for e in errs), errs


def test_movie_slice_rejects_nonempty_provisions():
    obs, scenarios, tol = _load()
    base = copy.deepcopy(next(s for s in scenarios["scenarios"] if s["id"] == "t1-any-6725m"))
    manifest_ok = {"schema_version": "scenarios-v1", "scenarios": [base]}
    assert schema.validate_scenarios(manifest_ok, obs, tol, data_dir=DATA, repo_root=ROOT) == []
    base["provisions"] = [{"frame": 10, "name": "gear", "value": 1}]
    errs = schema.validate_scenarios(
        {"schema_version": "scenarios-v1", "scenarios": [base]}, obs, tol,
        data_dir=DATA, repo_root=ROOT,
    )
    assert any("t1-any-6725m" in e and "provisions" in e and "movie_slice" in e for e in errs), errs


def test_derived_fields_declare_sorted_address_ranges():
    obs, _, _ = _load()
    expected = {
        "flow.mode": ["0x001D", "0x001F"],
        "world.area": ["0x0074"],
        "world.scroll_direction": ["0x0049"],
        "player.action": ["0x0300"],
        "player.facing": ["0x004D"],
        "player.projectile_0": ["0x03D0"],
        "player.projectile_1": ["0x03E0"],
        "player.projectile_2": ["0x03F0"],
        "enemy.slots": ["0x0400-0x045F", "0x6AF4-0x6B53"],
        "enemy.projectile_slots": ["0x0460-0x04BF", "0x6B54-0x6BB3"],
        "enemy.explosions": ["0x04C0-0x04DF", "0x6BB4-0x6BD3"],
        "enemy.skree_projectiles": ["0x00A0-0x00AF"],
        "enemy.mellows": ["0x00B0-0x00CF"],
        "enemy.pipe_bug_holes": ["0x0728-0x0747"],
    }
    by_id = {f["id"]: f for f in obs["fields"]}
    for fid, ranges in expected.items():
        assert fid in by_id, fid
        field = by_id[fid]
        assert field["oracle"]["rule"] == "derived"
        assert field["oracle"]["addresses"] == ranges
        if fid.startswith("enemy."):
            assert field["type"] == "str"


def _rehash(obs):
    obs["mapping_version"] = schema.mapping_version(obs)


def test_validate_observation_map_rejects_bad_derived_addresses():
    obs, _, _ = _load()
    cases = [
        ("missing", None),
        ("empty", []),
        ("reversed", ["0x045F-0x0400"]),
        ("unsorted", ["0x6AF4-0x6B53", "0x0400-0x045F"]),
        ("overlap", ["0x0400-0x0410", "0x0408-0x045F"]),
        ("malformed", ["0x0400..0x045F"]),
    ]
    for name, addresses in cases:
        base = copy.deepcopy(obs)
        field = next(f for f in base["fields"] if f["id"] == "enemy.slots")
        if addresses is None:
            del field["oracle"]["addresses"]
        else:
            field["oracle"]["addresses"] = addresses
        _rehash(base)
        errs = schema.validate_observation_map(base)
        assert any("addresses" in e for e in errs), (name, errs)


def test_placement_group_requires_room_and_map():
    cases = [
        [{"frame": 10, "name": "map_x", "value": 16}],
        [{"frame": 10, "name": "room", "value": 21}],
        [
            {"frame": 10, "name": "room", "value": 21},
            {"frame": 10, "name": "map_x", "value": 16},
        ],
    ]
    for provisions in cases:
        errs = _provision_errs(provisions)
        assert errs, f"应拒绝放置组: {provisions!r}"


def test_placement_groups_must_be_spaced_beyond_pan_window():
    def group(frame, room, map_x):
        return [
            {"frame": frame, "name": "room", "value": room},
            {"frame": frame, "name": "map_x", "value": map_x},
            {"frame": frame, "name": "map_y", "value": 11},
        ]

    def placement_errs(provisions):
        _, _, sc = _base_case()
        sc["provisions"] = provisions
        return [e for e in _validate(sc) if "放置组" in e]

    assert placement_errs(group(10, 21, 16) + group(151, 20, 15)) == []
    errs = placement_errs(group(10, 21, 16) + group(150, 20, 15))
    assert any("141" in e for e in errs), errs


def test_shot_range_and_frame_compare_valid_values_accepted():
    _, _, sc = _base_case()
    start, end = sc["input"]["start_frame"], sc["input"]["end_frame"]
    sc["shot_range"] = [start, end]
    sc["frame_compare"] = {"from_frame": start, "to_frame": end, "shift": 0}
    assert _validate(sc) == []


def test_shot_range_rejects_bad_ranges():
    _, _, sc = _base_case()
    start, end = sc["input"]["start_frame"], sc["input"]["end_frame"]
    for bad in (
        [end + 1, end],
        [end, start - 1],
        [start],
        [start, end, end],
        [True, end],
        "9..12",
    ):
        sc["shot_range"] = bad
        assert any("shot_range" in e for e in _validate(sc)), bad


def test_frame_compare_rejects_bad_ranges():
    _, _, sc = _base_case()
    start, end = sc["input"]["start_frame"], sc["input"]["end_frame"]
    for bad in (
        {"from_frame": end + 1, "to_frame": end},
        {"from_frame": start, "to_frame": start - 1},
        {"from_frame": start, "to_frame": end, "shift": 1},
        {"from_frame": start, "to_frame": end, "extra": 1},
        {"from_frame": start},
        "1..9",
    ):
        sc["frame_compare"] = bad
        assert any("frame_compare" in e for e in _validate(sc)), bad


def test_shot_range_and_frame_compare_use_local_frames_for_movie_slice():
    """movie_slice start_frame!=1 时 shot_range/frame_compare 是本地帧 1..=frames。"""
    _, _, sc = _base_case()
    sc["input"].update(
        {
            "kind": "movie_slice",
            "file": "movies/eien86-6725M.inputlog",
            "start_frame": 100,
            "end_frame": 109,
        }
    )
    # base case 的 checkpoints 可能不含新 end_frame；T2 无容差时不需要 end。
    sc["checkpoints"] = [101]
    sc["shot_range"] = [1, 10]
    sc["frame_compare"] = {"from_frame": 1, "to_frame": 10, "shift": 0}
    assert _validate(sc) == []
    # 调度帧语义（100..109）必须被拒绝。
    sc["shot_range"] = [100, 109]
    assert any("shot_range" in e for e in _validate(sc))
    sc["shot_range"] = [1, 10]
    sc["frame_compare"] = {"from_frame": 100, "to_frame": 109}
    assert any("frame_compare" in e for e in _validate(sc))
    # shift 后超本地帧范围被拒绝。
    sc["frame_compare"] = {"from_frame": 10, "to_frame": 10, "shift": 1}
    assert any("frame_compare" in e for e in _validate(sc))
    sc["frame_compare"] = {"from_frame": 1, "to_frame": 10, "shift": 0}
    sc["shot_range"] = [0, 10]
    assert any("shot_range" in e for e in _validate(sc))


def test_door_entry_status_provision_accepted_with_range():
    _, _, sc = _base_case()
    for value in (0, 1, 5):
        sc["provisions"] = [{"frame": 10, "name": "door_entry_status", "value": value}]
        assert _validate(sc) == [], value
    for value in (-1, 6):
        sc["provisions"] = [{"frame": 10, "name": "door_entry_status", "value": value}]
        assert any("door_entry_status" in e for e in _validate(sc)), value


def test_statue_status_provisions_accepted_with_range():
    _, _, sc = _base_case()
    for name in ("kraid_status", "ridley_status"):
        for value in (0, 1, 2, 129, 130, 255):
            sc["provisions"] = [{"frame": 10, "name": name, "value": value}]
            assert _validate(sc) == [], (name, value)
        for value in (-1, 256):
            sc["provisions"] = [{"frame": 10, "name": name, "value": value}]
            assert any(name in e for e in _validate(sc)), (name, value)


def test_door_entry_status_conflicts_with_room_same_frame():
    _, _, sc = _base_case()
    group = [
        {"frame": 10, "name": "room", "value": 21},
        {"frame": 10, "name": "map_x", "value": 16},
        {"frame": 10, "name": "map_y", "value": 11},
        {"frame": 10, "name": "door_entry_status", "value": 0},
    ]
    sc["provisions"] = group
    errs = _validate(sc)
    assert any("door_entry_status" in e and "room" in e for e in errs), errs
    # 不同帧合法（pan 后显式清 entry）。
    sc["provisions"] = group[:3] + [
        {"frame": 151, "name": "door_entry_status", "value": 0}
    ]
    assert _validate(sc) == []

def test_area_provision_range_and_room_group():
    _, _, sc = _base_case()
    for value in (0, 4):
        sc["provisions"] = [
            {"frame": 10, "name": "area", "value": value},
            {"frame": 10, "name": "room", "value": 21},
            {"frame": 10, "name": "map_x", "value": 20},
            {"frame": 10, "name": "map_y", "value": 11},
        ]
        assert _validate(sc) == [], value
    for value in (-1, 5):
        sc["provisions"] = [
            {"frame": 10, "name": "area", "value": value},
            {"frame": 10, "name": "room", "value": 21},
            {"frame": 10, "name": "map_x", "value": 20},
            {"frame": 10, "name": "map_y", "value": 11},
        ]
        assert any("area" in e for e in _validate(sc)), value
    # area 属放置组：不得脱离 room 同帧成组。
    sc["provisions"] = [{"frame": 10, "name": "area", "value": 1}]
    errs = _validate(sc)
    assert any("area" in e and "room" in e for e in errs), errs
    # 缺省 area（只有 room 组）仍合法 = 当前区。
    sc["provisions"] = [
        {"frame": 10, "name": "room", "value": 21},
        {"frame": 10, "name": "map_x", "value": 16},
        {"frame": 10, "name": "map_y", "value": 11},
    ]
    assert _validate(sc) == []



def _phase_compare(phase, **extra):
    fc = {"from_frame": 1, "to_frame": 10}
    if phase is not None:
        fc["phase_tolerance"] = phase
    fc.update(extra)
    return fc


def test_phase_tolerance_valid_shapes_accepted():
    _, _, sc = _base_case()
    variants = [
        {"frames": 1, "fields": ["flow.mode"], "reason": "known-gap 7"},
        {"frames": 0, "fields": ["flow.mode", "player.health"], "reason": "07:C0C5"},
        {"frames": 1, "fields": ["flow.mode"], "reason": "f1100 观察"},
        {
            "frames": 1,
            "fields": ["flow.mode"],
            "reason": "known-gap 17",
            "evidence": "f1249/f1250",
        },
    ]
    for phase in variants:
        sc["frame_compare"] = _phase_compare(phase)
        assert _validate(sc) == [], phase


def test_phase_tolerance_rejects_unknown_keys_and_bad_frames():
    _, _, sc = _base_case()
    bads = [
        {"frames": 1, "fields": ["flow.mode"], "reason": "known-gap 7", "extra": 1},
        {"frames": 2, "fields": ["flow.mode"], "reason": "known-gap 7"},
        {"frames": -1, "fields": ["flow.mode"], "reason": "known-gap 7"},
        {"frames": True, "fields": ["flow.mode"], "reason": "known-gap 7"},
        {"frames": 1, "fields": [], "reason": "known-gap 7"},
        {"frames": 1, "fields": "flow.mode", "reason": "known-gap 7"},
        {"frames": 1, "fields": ["not.in.observe_fields"], "reason": "known-gap 7"},
        {"frames": 1, "fields": ["flow.mode"], "reason": ""},
        {"frames": 1, "fields": ["flow.mode"], "reason": "because"},
        {"frames": 1, "fields": ["flow.mode"], "reason": "known-gap 7", "evidence": ""},
        {"frames": 1, "fields": ["flow.mode"], "reason": "known-gap 7", "evidence": 3},
        "not-an-object",
    ]
    for phase in bads:
        sc["frame_compare"] = _phase_compare(phase)
        assert any("phase_tolerance" in e for e in _validate(sc)), phase


def test_phase_tolerance_still_rejects_unknown_frame_compare_keys():
    _, _, sc = _base_case()
    sc["frame_compare"] = _phase_compare(
        {"frames": 1, "fields": ["flow.mode"], "reason": "known-gap 7"},
        tolerance_window=1,
    )
    assert any("frame_compare" in e for e in _validate(sc))


def test_phase_tolerance_reason_requires_standalone_evidence_pointer():
    _, _, sc = _base_case()
    bad_reasons = ["diff1", "ref1", "x07:C0C5", "F1100", "known-gap1", "012:C0C5"]
    for reason in bad_reasons:
        sc["frame_compare"] = _phase_compare(
            {"frames": 1, "fields": ["flow.mode"], "reason": reason}
        )
        assert any("reason" in e for e in _validate(sc)), reason
    for reason in ["07:C0C5", "known-gap 7", "f1100", "f12 对比"]:
        sc["frame_compare"] = _phase_compare(
            {"frames": 1, "fields": ["flow.mode"], "reason": reason}
        )
        assert _validate(sc) == [], reason


def test_phase_tolerance_null_is_rejected():
    _, _, sc = _base_case()
    sc["frame_compare"] = {"from_frame": 1, "to_frame": 10, "phase_tolerance": None}
    assert any("phase_tolerance" in e for e in _validate(sc))
