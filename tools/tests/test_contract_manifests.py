from __future__ import annotations
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "tools"))
from contract import schema  # noqa: E402


def toy_map():
    fields = [
        {"id": "flow.mode", "type": "str", "meaning": "模式", "since": "v1",
         "oracle": {"rule": "derived"}, "evidence": ["spec §7.4"], "status": "verified"},
        {"id": "player.health", "type": "int", "meaning": "生命", "since": "v1",
         "oracle": {"rule": "ram_u16le", "addr": "0x0106"}, "evidence": ["refs/m1disasm/SRC/constants_ram.asm:806"], "status": "verified"},
    ]
    events = [
        {"id": "game_mode_changed", "meaning": "模式切换", "data": {"mode": "str"},
         "oracle": {"detector": "detect_mode_change"}, "evidence": ["x"], "status": "verified"},
        {"id": "ending_reached", "meaning": "结局", "data": {"ending_kind": "int"},
         "oracle": {"detector": "detect_ending_reached"}, "evidence": ["x"], "status": "verified"},
        {"id": "room_entered", "meaning": "进房", "data": {"area": "int", "room": "int"},
         "oracle": {"detector": "detect_room_entered"}, "evidence": ["x"], "status": "verified"},
        {"id": "area_changed", "meaning": "区域切换", "data": {"area": "int"},
         "oracle": {"detector": "detect_area_changed"}, "evidence": ["x"], "status": "verified"},
        {"id": "player_jumped", "meaning": "跳跃", "data": {},
         "oracle": {"detector": "detect_player_jumped"}, "evidence": ["x"], "status": "verified"},
        {"id": "enemy_killed", "meaning": "击杀", "data": {"enemy_type": "int"},
         "oracle": {"detector": "detect_enemy_killed"}, "evidence": ["x"], "status": "verified"},
        {"id": "item_collected", "meaning": "拾取", "data": {"total": "int"},
         "oracle": {"detector": "detect_item_collected"}, "evidence": ["x"], "status": "verified"},
        {"id": "sfx_triggered", "meaning": "音效", "data": {"channel": "int"},
         "oracle": {"detector": "detect_sfx_triggered"}, "evidence": ["x"], "status": "verified"},
        {"id": "password_submitted", "meaning": "密码提交", "data": {"accepted": "bool"},
         "oracle": {"detector": "detect_password_submitted"}, "evidence": ["x"], "status": "verified"},
    ]
    obs = {"schema_version": "observation-map-v1", "fields": fields, "events": events}
    obs["mapping_version"] = schema.mapping_version(obs)
    return obs


def toy_tolerances():
    return {"schema_version": "tolerances-v1", "tolerances": []}


def toy_scenarios():
    return {"schema_version": "scenarios-v1", "scenarios": [{
        "id": "boot-title-start", "title": "开机", "purpose": "t", "tier": "T2",
        "input": {"kind": "scenario_case", "file": "cases/case-001-game-start-samus-interaction.txt"},
        "profile": "fidelity", "observe_fields": ["flow.mode", "player.health"],
        "observe_events": ["game_mode_changed"], "checkpoints": [100], "tolerance_ids": [],
        "media": {}, "notes": "t",
    }]}


def test_mapping_version_roundtrip():
    obs = toy_map()
    assert obs["mapping_version"] == schema.mapping_version(obs)
    obs2 = dict(obs)
    obs2.pop("mapping_version")
    assert schema.mapping_version(obs) == schema.mapping_version(obs2)


def test_validate_observation_map_ok_and_unknown_detector():
    obs = toy_map()
    rules = {"derived", "ram_u16le"}
    dets = {e["oracle"]["detector"] for e in obs["events"]}
    assert schema.validate_observation_map(obs, rules, dets) == []
    bad = toy_map()
    bad["events"][0]["oracle"]["detector"] = "detect_missing"
    assert any("detect_missing" in e for e in schema.validate_observation_map(bad, rules, dets))


def test_validate_observation_map_requires_verified_and_evidence():
    obs = toy_map()
    obs["fields"][0]["status"] = "draft"
    errs = schema.validate_observation_map(obs, {"derived"}, {e["oracle"]["detector"] for e in obs["events"]})
    assert any("flow.mode" in e and "verified" in e for e in errs)


def test_t1_scenario_requires_events_and_end_frame():
    obs = toy_map()
    tol = toy_tolerances()
    sc = toy_scenarios()
    s = sc["scenarios"][0]
    s["tier"] = "T1"
    s["observe_events"] = ["ending_reached"]  # 缺 area_changed/item_collected/enemy_killed/room_entered
    s["checkpoints"] = [100]  # 缺 end_frame
    errs = schema.validate_scenarios(sc, obs, tol, data_dir=ROOT / "data" / "contract", repo_root=ROOT)
    assert any("ending_reached" in e or "area_changed" in e for e in errs)


def test_tolerance_scenario_requires_end_frame_checkpoint():
    obs = toy_map()
    tol = {"schema_version": "tolerances-v1", "tolerances": [{
        "id": "w1", "kind": "lag_window", "segment": {"from_frame": 10, "to_frame": 20},
        "events": ["game_mode_changed"], "max_shift_frames": 2,
        "reason": "r", "evidence": "e",
    }]}
    sc = toy_scenarios()
    s = sc["scenarios"][0]
    s["tolerance_ids"] = ["w1"]
    s["checkpoints"] = [100]  # scenario_case 的帧范围省略时按解析器口径 N=1610，end_frame=1610 不在检查点
    errs = schema.validate_scenarios(sc, obs, tol, data_dir=ROOT / "data" / "contract", repo_root=ROOT)
    assert any("end_frame" in e for e in errs)


def test_canonical_json_is_deterministic():
    assert schema.canonical_json({"b": 1, "a": [2, 3]}) == '{"a":[2,3],"b":1}'


def test_repo_manifests_pass_schema_validation():
    data_dir = ROOT / "data" / "contract"
    obs, sc, tol = schema.load_manifests(data_dir)
    errs = schema.validate_manifests(
        obs, sc, tol, data_dir=data_dir, repo_root=ROOT,
        registered_rules=None, registered_detectors=None)
    assert errs == [], "\n".join(errs)


def test_repo_observation_map_covers_spec_categories_and_has_evidence():
    obs, _, _ = schema.load_manifests(ROOT / "data" / "contract")
    seen = {schema.category_of(e["id"]) for e in obs["events"]}
    assert seen == set(schema.EVENT_CATEGORIES)
    for e in obs["events"]:
        assert e["status"] == "verified" and e["evidence"]
