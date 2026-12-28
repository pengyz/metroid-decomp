from __future__ import annotations
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "tools"))
from contract import oracle_adapter, schema  # noqa: E402


def toy_map():
    fields = [
        {"id": "flow.mode", "type": "str", "meaning": "模式", "since": "v1",
         "oracle": {"rule": "derived", "addresses": ["0x001D", "0x001F"]}, "evidence": ["spec §7.4"], "status": "verified"},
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
    s["input"] = {"kind": "movie_slice", "file": "movies/eien86-6725M.inputlog",
                  "start_frame": 1, "end_frame": 100}
    s["observe_events"] = ["ending_reached"]  # 缺 area_changed/item_collected/enemy_killed/room_entered
    s["checkpoints"] = [99]  # 缺 end_frame=100
    errs = schema.validate_scenarios(sc, obs, tol, data_dir=ROOT / "data" / "contract", repo_root=ROOT)
    assert any("T1 缺必备事件" in e and "area_changed" in e for e in errs)
    assert any("checkpoints 必须含 end_frame=100" in e for e in errs)


def test_t1_requires_flow_mode_and_player_field():
    obs = toy_map()
    tol = toy_tolerances()
    sc = toy_scenarios()
    s = sc["scenarios"][0]
    s["tier"] = "T1"
    s["input"] = {"kind": "movie_slice", "file": "movies/eien86-6725M.inputlog",
                  "start_frame": 1, "end_frame": 100}
    s["observe_fields"] = ["player.health"]
    s["observe_events"] = list(schema.T1_REQUIRED_EVENTS)
    s["checkpoints"] = [100]
    errs = schema.validate_scenarios(sc, obs, tol, data_dir=ROOT / "data" / "contract", repo_root=ROOT)
    assert any("T1 的 observe_fields 必须含 flow.mode" in e for e in errs)


def test_movie_slice_alignment_zero_allowed_nonzero_rejected():
    obs = toy_map()
    tol = toy_tolerances()
    sc = toy_scenarios()
    s = sc["scenarios"][0]
    s["input"] = {"kind": "movie_slice", "file": "movies/eien86-6725M.inputlog",
                  "start_frame": 1, "end_frame": 100}
    s["observe_events"] = ["game_mode_changed"]
    s["checkpoints"] = [100]
    s["oracle_alignment"] = {"pre_roll_frames": 0}
    assert schema.validate_scenarios(sc, obs, tol, data_dir=ROOT / "data" / "contract", repo_root=ROOT) == []
    s["oracle_alignment"] = {"pre_roll_frames": 2, "evidence": "e"}
    errs = schema.validate_scenarios(sc, obs, tol, data_dir=ROOT / "data" / "contract", repo_root=ROOT)
    assert any("movie_slice 不得登记非零 oracle_alignment" in e for e in errs)


def test_tolerance_events_must_be_strings():
    obs = toy_map()
    tol = {"schema_version": "tolerances-v1", "tolerances": [{
        "id": "w1", "kind": "lag_window", "segment": {"from_frame": 10, "to_frame": 20},
        "events": [1], "max_shift_frames": 2, "reason": "r", "evidence": "e",
    }]}
    errs = schema.validate_tolerances(tol, obs=obs, scenarios=toy_scenarios())
    assert any("events 必须是非空字符串列表" in e for e in errs)


def test_validate_observation_map_rejects_unregistered_rule():
    obs = toy_map()
    dets = {e["oracle"]["detector"] for e in obs["events"]}
    errs = schema.validate_observation_map(obs, {"derived"}, dets)
    assert any("ram_u16le" in e and "未在 oracle_adapter 注册" in e for e in errs)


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


def _movie_scenario(observe_fields, observe_events):
    sc = toy_scenarios()
    s = sc["scenarios"][0]
    s["tier"] = "T1"
    s["input"] = {"kind": "movie_slice", "file": "movies/eien86-6725M.inputlog",
                  "start_frame": 1, "end_frame": 100}
    s["observe_fields"] = observe_fields
    s["observe_events"] = observe_events
    s["checkpoints"] = [100]
    return sc


def test_t1_requires_non_mode_player_or_flow_field():
    obs = toy_map()
    sc = _movie_scenario(["flow.mode"], list(schema.T1_REQUIRED_EVENTS))
    errs = schema.validate_scenarios(sc, obs, toy_tolerances(),
                                     data_dir=ROOT / "data" / "contract", repo_root=ROOT)
    assert any("除 flow.mode 外还需至少一个 player./flow. 字段" in e for e in errs)


def test_t1_requires_ending_kind_when_mapped():
    obs = toy_map()
    obs["fields"].append({
        "id": "flow.ending_kind", "type": "int", "meaning": "结局档位", "since": "v1",
        "oracle": {"rule": "derived"}, "evidence": ["x"], "status": "verified",
    })
    obs["mapping_version"] = schema.mapping_version(obs)
    sc = _movie_scenario(["flow.mode", "player.health"], list(schema.T1_REQUIRED_EVENTS))
    errs = schema.validate_scenarios(sc, obs, toy_tolerances(),
                                     data_dir=ROOT / "data" / "contract", repo_root=ROOT)
    assert any("必须含已登记的 flow.ending_kind" in e for e in errs)


def test_t1_reports_each_missing_required_event():
    obs = toy_map()
    required = ("ending_reached", "area_changed", "item_collected", "enemy_killed", "room_entered")
    assert schema.T1_REQUIRED_EVENTS == required
    for missing in required:
        events = [e for e in required if e != missing]
        sc = _movie_scenario(["flow.mode", "player.health"], events)
        errs = schema.validate_scenarios(sc, obs, toy_tolerances(),
                                         data_dir=ROOT / "data" / "contract", repo_root=ROOT)
        assert any("T1 缺必备事件" in e and missing in e for e in errs), (missing, errs)


def test_repo_s2_fields_and_scenarios_are_declared():
    obs, manifests, _ = schema.load_manifests(ROOT / "data" / "contract")
    assert len(obs["fields"]) == 43
    assert len(obs["events"]) == 15
    by_id = {f["id"]: f for f in obs["fields"]}
    for fid, typ, rule, addr in (
        ("world.kraid_status", "int", "ram_u8", "0x687B"),
        ("world.ridley_status", "int", "ram_u8", "0x687C"),
        ("world.bridge_spawned", "bool", "ram_bool", "0x0054"),
        ("world.mother_brain_status", "int", "ram_u8", "0x0098"),
        ("world.end_timer", "int", "ram_u16le", "0x010A"),
    ):
        assert by_id[fid]["since"] == "s5"
        assert by_id[fid]["type"] == typ
        assert by_id[fid]["oracle"]["rule"] == rule
        assert by_id[fid]["oracle"]["addr"] == addr
    for fid in ("world.scroll_x", "world.scroll_y", "world.scroll_direction",
                "world.map_x", "world.map_y", "world.door_entry_status",
                "world.door_scroll_status"):
        field = by_id[fid]
        assert field["since"] == "s2"
        assert field["status"] == "verified"
        assert field["evidence"]
    s4_fields = {
        "player.energy_tanks": ("ram_u8", "0x6877"),
        "item.power_up_slots": ("derived", ["0x0748-0x0757"]),
        "item.history": ("derived", ["0x6886-0x6986"]),
    }
    for fid, (rule, addr) in s4_fields.items():
        field = by_id[fid]
        assert field["since"] == "s4"
        assert field["status"] == "verified"
        assert field["evidence"]
        assert field["oracle"]["rule"] == rule
        if rule == "derived":
            assert field["oracle"]["addresses"] == addr
        else:
            assert field["oracle"]["addr"] == addr
    assert obs["mapping_version"] == schema.mapping_version(obs)
    scenarios = {s["id"]: s for s in manifests["scenarios"]}
    assert len(scenarios) == 66
    for sid in ("s2-s2-scroll", "s2-s2-room-load", "s2-s2-door"):
        sc = scenarios[sid]
        assert sc["tier"] == "T2"
        assert sc["observe_events"] == []
        assert sc["input"]["kind"] == "scenario_case"
        assert not sc.get("provisions") and not sc.get("fixtures")
        assert sc["checkpoints"]
    assert "world.door_entry_status" in scenarios["s2-s2-door"]["observe_fields"]
    assert "world.door_scroll_status" in scenarios["s2-s2-door"]["observe_fields"]
    assert "world.scroll_x" in scenarios["s2-s2-scroll"]["observe_fields"]
    s3_fields = {
        "flow.mode", "player.health", "player.position_x", "player.position_y",
        "player.action", "world.area", "world.room",
        "enemy.slots", "enemy.projectile_slots", "enemy.explosions",
        "enemy.skree_projectiles", "enemy.mellows", "enemy.pipe_bug_holes",
    }
    for sid in ("s3-enemy-activate-kill", "s3-enemy-death-drop",
                "s3-enemy-touch-damage", "s3-skree-mellow"):
        sc = scenarios[sid]
        assert sc["tier"] == "T2"
        assert sc["input"]["kind"] == "scenario_case"
        assert not sc.get("provisions") and not sc.get("fixtures")
        assert sc["checkpoints"]
        assert s3_fields <= set(sc["observe_fields"])
    assert scenarios["s3-enemy-touch-damage"]["observe_events"] == ["player_damaged"]
    assert scenarios["s3-skree-mellow"]["observe_events"] == ["player_damaged"]
    assert scenarios["s3-enemy-activate-kill"]["observe_events"] == []
    assert scenarios["s3-enemy-death-drop"]["observe_events"] == []
    s4_fields = {
        "flow.mode", "player.health", "player.position_x", "player.position_y",
        "player.action", "player.gear", "player.energy_tanks",
        "item.power_up_slots", "item.history", "world.area", "world.room",
    }
    for sid in ("s4-item-pickup", "s4-drop-pickup"):
        sc = scenarios[sid]
        assert sc["tier"] == "T2"
        assert sc["input"]["kind"] == "scenario_case"
        assert not sc.get("provisions") and not sc.get("fixtures")
        assert sc["checkpoints"]
        assert s4_fields <= set(sc["observe_fields"])
    assert scenarios["s4-item-pickup"]["observe_events"] == ["item_collected"]
    assert scenarios["s4-drop-pickup"]["observe_events"] == []
    assert {"player.missiles", "player.max_missiles", "enemy.slots"} <= set(
        scenarios["s4-drop-pickup"]["observe_fields"])
    for sid in ("s5-title-flow", "s5-password-flow", "s5-gameover-password"):
        sc = scenarios[sid]
        assert sc["tier"] == "T2"
        assert sc["input"]["kind"] == "scenario_case"
        assert not sc.get("provisions") and not sc.get("fixtures")
        assert sc["checkpoints"]
    assert "flow.title_routine" in scenarios["s5-title-flow"]["observe_fields"]
    assert "item.history" in scenarios["s5-password-flow"]["observe_fields"]
    assert scenarios["s5-password-flow"]["observe_events"] == ["game_mode_changed"]
    assert scenarios["s5-password-flow"]["checkpoints"] == [1207, 1400]
    assert scenarios["s5-gameover-password"]["observe_events"] == ["player_died"]
    assert {"flow.mode", "flow.title_routine", "player.health"} <= set(
        scenarios["s5-gameover-password"]["observe_fields"])
    s6_sfx = scenarios["s6-sfx-flow"]
    s6_bgm = scenarios["s6-bgm-flow"]
    for sc in (s6_sfx, s6_bgm):
        assert sc["tier"] == "T2"
        assert sc["input"]["kind"] == "scenario_case"
        assert not sc.get("provisions") and not sc.get("fixtures")
        assert sc["checkpoints"]
    assert s6_sfx["observe_events"] == ["sfx_triggered"]
    assert "player.health" in s6_sfx["observe_fields"]
    assert s6_bgm["observe_events"] == []
    assert {"flow.mode", "player.gear", "item.history"} <= set(s6_bgm["observe_fields"])


def test_run_cli_check_and_list_exit_codes(tmp_path):
    def run(*args):
        return subprocess.run(
            [sys.executable, "tools/contract/run.py", *args],
            cwd=ROOT, capture_output=True, text=True, check=False)

    assert run("check").returncode == 0
    ls = run("list")
    assert ls.returncode == 0 and "t1-any-6725m" in ls.stdout
    assert run("check", "--data-dir", str(tmp_path / "missing")).returncode == 2
    bad = tmp_path / "bad"
    bad.mkdir()
    (bad / "observation_map.json").write_text("{not json", encoding="utf-8")
    assert run("check", "--data-dir", str(bad)).returncode == 2
    assert run("list", "--data-dir", str(bad)).returncode == 2


def test_scenario_case_frame_range_rejects_bool_and_float():
    obs = toy_map()
    tol = toy_tolerances()
    for bad in (True, 1.0, False):
        for field in ("start_frame", "end_frame"):
            sc = toy_scenarios()
            s = sc["scenarios"][0]
            s["input"]["start_frame"] = 1
            s["input"]["end_frame"] = 100
            s["input"][field] = bad
            errs = schema.validate_scenarios(
                sc, obs, tol, data_dir=ROOT / "data" / "contract", repo_root=ROOT
            )
            assert any("start_frame/end_frame 必须是 int" in e for e in errs), (bad, field, errs)


def test_phase_evidence_and_movie_slice_alignment_rules():
    obs, sc, tol = schema.load_manifests(ROOT / "data" / "contract")
    for s in sc["scenarios"]:
        align = s.get("oracle_alignment")
        if align and align.get("pre_roll_frames", 0) > 0:
            assert s["input"]["kind"] == "scenario_case"
            assert align.get("evidence")
        if s["input"]["kind"] == "movie_slice":
            assert not align or align.get("pre_roll_frames", 0) == 0


def test_s5_oracle_codec_and_default_vectors():
    obs, _, _ = schema.load_manifests(ROOT / "data" / "contract")
    by_id = {f["id"]: f for f in obs["fields"]}
    raw = oracle_adapter.RawFrame(
        frame=1,
        ram={0x0054: 0x80, 0x0098: 0x0A, 0x010A: 0x34, 0x010B: 0x12},
        wram={0x687B: 0x80, 0x687C: 0x02},
    )
    assert oracle_adapter.eval_field(by_id["world.kraid_status"], raw) == 0x80
    assert oracle_adapter.eval_field(by_id["world.ridley_status"], raw) == 0x02
    assert oracle_adapter.eval_field(by_id["world.bridge_spawned"], raw) is True
    assert oracle_adapter.eval_field(by_id["world.mother_brain_status"], raw) == 0x0A
    assert oracle_adapter.eval_field(by_id["world.end_timer"], raw) == 0x1234
    default = oracle_adapter.RawFrame(
        frame=1,
        ram={0x0054: 0, 0x0098: 0, 0x010A: 0x00, 0x010B: 0xFF},
        wram={0x687B: 0, 0x687C: 0},
    )
    assert oracle_adapter.eval_field(by_id["world.bridge_spawned"], default) is False
    assert oracle_adapter.eval_field(by_id["world.end_timer"], default) == 0xFF00
    in_timer = oracle_adapter.RawFrame(frame=1, ram={0x010A: 0x99, 0x010B: 0x99})
    assert oracle_adapter.eval_field(by_id["world.end_timer"], in_timer) == 0x9999


def test_s5_fields_appended_without_changing_previous_manifest():
    obs, _, _ = schema.load_manifests(ROOT / "data" / "contract")
    field_ids = [f["id"] for f in obs["fields"]]
    assert field_ids == [
        "flow.mode", "flow.title_routine", "flow.ending_kind", "flow.at_ending",
        "player.health", "player.position_x", "player.position_y",
        "world.area", "world.room", "world.scroll_x", "world.scroll_y",
        "world.scroll_direction", "world.map_x", "world.map_y",
        "world.door_entry_status", "world.door_scroll_status",
        "player.action", "player.facing", "player.invulnerable", "player.gear",
        "player.missiles", "player.max_missiles", "player.missile_mode",
        "player.projectile_0", "player.projectile_1", "player.projectile_2",
        "enemy.slots", "enemy.projectile_slots", "enemy.explosions",
        "enemy.skree_projectiles", "enemy.mellows", "enemy.pipe_bug_holes",
        "player.energy_tanks", "item.power_up_slots", "item.history",
        "world.kraid_status", "world.ridley_status", "world.bridge_spawned",
        "world.mother_brain_status", "world.end_timer",
        "world.samus_in_lava", "player.jump_displacement", "player.velocity_y",
    ]
    assert [e["id"] for e in obs["events"]] == [
        "game_mode_changed", "ending_reached", "room_entered", "area_changed",
        "player_jumped", "player_shot", "player_died", "enemy_killed",
        "item_collected", "sfx_triggered", "password_submitted",
        "player_beam_fired", "player_missile_fired", "player_bomb_placed",
        "player_damaged",
    ]
