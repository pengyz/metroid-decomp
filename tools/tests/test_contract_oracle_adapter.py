from __future__ import annotations
import hashlib
import sys
from pathlib import Path

import pytest

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "tools"))
from contract import oracle_adapter as A  # noqa: E402
from contract import schema  # noqa: E402


def raw(frame=1, ram=None, wram=None):
    return A.RawFrame(frame=frame, ram=dict(ram or {}), wram=dict(wram or {}))


def test_ram_rules_decode_signed_and_endian():
    fr = raw(ram={0x10: 0xFF, 0x20: 0x34, 0x21: 0x12})
    assert A.eval_field({"id": "x.a", "type": "int", "oracle": {"rule": "ram_i8", "addr": 0x10}}, fr) == -1
    assert A.eval_field({"id": "x.b", "type": "int", "oracle": {"rule": "ram_u16le", "addr": 0x20}}, fr) == 0x1234
    assert A.eval_field({"id": "x.c", "type": "bool", "oracle": {"rule": "ram_bool", "addr": 0x10}}, fr) is True


def test_ram_bits_masks_then_shifts():
    fr = raw(ram={0x10: 0xB4})
    spec = {"id": "x.bits", "oracle": {"rule": "ram_bits", "addr": 0x10,
                                     "params": {"mask": 0x0F, "shift": 2}}}
    assert A.eval_field(spec, fr) == 1


def test_rawframe_reads_by_region_and_missing_fails_loud():
    fr = raw(ram={0x001F: 0x02}, wram={0x6886: 4})
    assert fr.read_u8(0x001F) == 2
    assert fr.read_u8(0x6886) == 4
    # 越区（WRAM 地址只出现在 ram 字典里）不得命中。
    assert raw(ram={0x6886: 4}).read_u8(0x6886) is None
    with pytest.raises(KeyError):
        A.eval_field({"id": "flow.mode", "oracle": {"rule": "derived"}}, raw(ram={0x001D: 1}))
    with pytest.raises(KeyError):
        A.eval_field({"id": "x.a", "oracle": {"rule": "ram_u8", "addr": 0x10}}, raw(1))


def test_derived_mode_and_area():
    assert A.eval_field({"id": "flow.mode", "oracle": {"rule": "derived"}},
                        raw(ram={0x1D: 1, 0x1F: 0x1D})) == "ending"
    assert A.eval_field({"id": "flow.mode", "oracle": {"rule": "derived"}},
                        raw(ram={0x1D: 0, 0x1F: 0x02})) == "game"
    assert A.eval_field({"id": "flow.mode", "oracle": {"rule": "derived"}},
                        raw(ram={0x1D: 1, 0x1F: 0x02})) == "title"
    assert A.eval_field({"id": "world.area", "oracle": {"rule": "derived"}},
                        raw(ram={0x74: 0x11})) == 1


def test_detect_mode_change_and_room_entered():
    obs, _, _ = schema.load_manifests(ROOT / "data" / "contract")
    scenario = {"observe_events": ["game_mode_changed", "room_entered"], "observe_fields": []}
    r1 = raw(1, ram={0x1D: 1, 0x1F: 0x02, 0x5A: 0x00, 0x74: 0x10})
    r2 = raw(2, ram={0x1D: 0, 0x5A: 0x12, 0x74: 0x10})
    out = A.detect_events(obs, [r1, r2], scenario)
    frames = {f["frame"]: f["events"] for f in out}
    assert any(e["type"] == "game_mode_changed" and e["data"] == {"mode": "game"} for e in frames[2])
    assert any(e["type"] == "room_entered" for e in frames[2])


def test_detect_enemy_killed_on_status_explode_transition():
    obs, _, _ = schema.load_manifests(ROOT / "data" / "contract")
    scenario = {"observe_events": ["enemy_killed"], "observe_fields": []}
    r1 = raw(1, wram={0x6AF4: 2, 0x6AF4 + 0x0E: 0x09})
    r2 = raw(2, wram={0x6AF4: 3, 0x6AF4 + 0x0E: 0x09})
    out = A.detect_events(obs, [r1, r2], scenario)
    ev = [e for f in out for e in f["events"] if e["type"] == "enemy_killed"]
    assert ev == [{"type": "enemy_killed", "data": {"enemy_type": 9}}]


def test_enemy_killed_negative_transitions():
    obs, _, _ = schema.load_manifests(ROOT / "data" / "contract")
    scenario = {"observe_events": ["enemy_killed"], "observe_fields": []}
    for before, after in ((3, 0), (2, 4), (3, 3), (2, 2)):
        r1 = raw(1, wram={0x6AF4: before, 0x6AF4 + 0x0E: 9})
        r2 = raw(2, wram={0x6AF4: after, 0x6AF4 + 0x0E: 9})
        out = A.detect_events(obs, [r1, r2], scenario)
        assert [e for f in out for e in f["events"]] == []


def test_detect_player_died():
    obs, _, _ = schema.load_manifests(ROOT / "data" / "contract")
    scenario = {"observe_events": ["player_died"], "observe_fields": []}
    r1 = raw(1, ram={0x300: 0})
    r2 = raw(2, ram={0x300: 7})
    r3 = raw(3, ram={0x300: 8})
    out = A.detect_events(obs, [r1, r2, r3], scenario)
    ev = [e for f in out for e in f["events"] if e["type"] == "player_died"]
    assert ev == [{"type": "player_died", "data": {}}]
    assert {f["frame"] for f in out} == {2}


def test_detect_password_submitted_accept_and_reject():
    obs, _, _ = schema.load_manifests(ROOT / "data" / "contract")
    scenario = {"observe_events": ["password_submitted"], "observe_fields": []}
    a = raw(1, ram={0x1F: 0x19, 0x1D: 1})
    b = raw(2, ram={0x1F: 0x18, 0x1D: 1})
    c = raw(3, ram={0x1F: 0x19, 0x1D: 1})
    d = raw(4, ram={0x1F: 0x02, 0x1D: 0})
    out = A.detect_events(obs, [a, b, c, d], scenario)
    frames = {f["frame"]: f["events"] for f in out}
    assert frames[2] == [{"type": "password_submitted", "data": {"accepted": False}}]
    assert frames[4] == [{"type": "password_submitted", "data": {"accepted": True}}]


def test_event_order_is_fixed_for_same_frame():
    obs, _, _ = schema.load_manifests(ROOT / "data" / "contract")
    events = ["game_mode_changed", "ending_reached", "area_changed", "room_entered",
              "player_jumped", "player_shot", "enemy_killed", "item_collected",
              "sfx_triggered"]
    scenario = {"observe_events": events, "observe_fields": []}
    base_ram = {0x001D: 1, 0x001F: 0x02, 0x005A: 0x10, 0x0074: 0x10,
                0x0300: 0, 0x03D0: 0, 0x03E0: 0, 0x03F0: 0,
                0x0653: 0, 0x0654: 0, 0x0655: 0}
    base_wram = {0x6872: 1, 0x6883: 1, 0x6886: 0}
    for s in range(6):
        base_wram[0x6AF4 + s * 16] = 2
        base_wram[0x6AF4 + s * 16 + 0x0E] = s
    f1 = raw(1, ram=dict(base_ram), wram=dict(base_wram))
    r2_ram = {**base_ram, 0x001D: 0, 0x005A: 0x12, 0x0074: 0x11,
              0x0300: 2, 0x03D0: 1, 0x0653: 1}
    w2 = {**base_wram, 0x6883: 0, 0x6886: 2}
    w2[0x6AF4] = 3
    f2 = raw(2, ram=r2_ram, wram=w2)
    r3_ram = {**r2_ram, 0x001D: 1, 0x001F: 0x1D, 0x0653: 0}
    w3 = {**w2, 0x6883: 1, 0x6872: 2}
    f3 = raw(3, ram=r3_ram, wram=w3)
    out = A.detect_events(obs, [f1, f2, f3], scenario)
    by_frame = {f["frame"]: [e["type"] for e in f["events"]] for f in out}
    assert by_frame.get(1, []) == []
    assert by_frame[2] == ["game_mode_changed", "area_changed", "room_entered",
                           "player_jumped", "player_shot", "enemy_killed",
                           "item_collected", "sfx_triggered"]
    assert by_frame[3] == ["ending_reached", "game_mode_changed"]


def test_build_stream_header_state_and_events():
    obs, _, _ = schema.load_manifests(ROOT / "data" / "contract")
    scenario = {
        "id": "t0",
        "input": {"kind": "movie_slice", "file": "movies/eien86-6725M.inputlog",
                  "start_frame": 1, "end_frame": 2},
        "observe_fields": ["flow.mode", "player.health"],
        "observe_events": ["game_mode_changed"],
    }
    sha = hashlib.sha256((ROOT / scenario["input"]["file"]).read_bytes()).hexdigest()
    r1 = raw(1, ram={0x001D: 1, 0x001F: 0x02, 0x0106: 0x10, 0x0107: 0, 0x005A: 0x10})
    r2 = raw(2, ram={0x001D: 0, 0x0106: 0x0A, 0x0107: 0, 0x005A: 0x12})
    emitter = {"kind": "oracle", "tool": "fceux-2.2.3", "build": "test"}
    header, frames = A.build_stream(
        obs, scenario, [r1, r2], mapping_version=obs["mapping_version"],
        emitter=emitter, input_sha256=sha, pre_roll_frames=0)
    assert header == {
        "kind": "header", "schema_version": "presentation-contract-v1",
        "scenario": "t0", "profile": "fidelity", "emitter": emitter,
        "input": {"source": "movie_slice", "file": "movies/eien86-6725M.inputlog",
                  "sha256": sha, "start_frame": 1, "end_frame": 2},
        "frames": 2, "mapping_version": obs["mapping_version"],
        "alignment": {"pre_roll_frames": 0},
    }
    assert [f["frame"] for f in frames] == [1, 2]
    assert frames[0]["state"] == {"flow.mode": "title", "player.health": 16}
    assert frames[1]["state"] == {"flow.mode": "game", "player.health": 10}
    assert frames[0]["events"] == []
    assert frames[1]["events"] == [
        {"type": "game_mode_changed", "data": {"mode": "game"}}]


def test_build_stream_missing_raw_frame_leaves_state_empty():
    obs, _, _ = schema.load_manifests(ROOT / "data" / "contract")
    scenario = {
        "id": "t0",
        "input": {"kind": "movie_slice", "file": "movies/eien86-6725M.inputlog",
                  "start_frame": 1, "end_frame": 3},
        "observe_fields": ["flow.mode", "player.health"],
        "observe_events": ["game_mode_changed"],
    }
    sha = hashlib.sha256((ROOT / scenario["input"]["file"]).read_bytes()).hexdigest()
    r1 = raw(1, ram={0x001D: 1, 0x001F: 0x02, 0x0106: 0x10, 0x0107: 0, 0x005A: 0x10})
    r3 = raw(3, ram={0x001D: 0, 0x0106: 0x0A, 0x0107: 0, 0x005A: 0x12})
    header, frames = A.build_stream(
        obs, scenario, [r1, r3], mapping_version=obs["mapping_version"],
        emitter={"kind": "oracle", "tool": "fceux-2.2.3", "build": "test"},
        input_sha256=sha, pre_roll_frames=0)
    assert header["frames"] == 3 and [f["frame"] for f in frames] == [1, 2, 3]
    assert frames[1] == {"kind": "frame", "frame": 2, "state": {}, "events": []}
    assert frames[0]["state"] == {"flow.mode": "title", "player.health": 16}
    assert frames[2]["state"] == {"flow.mode": "game", "player.health": 10}


def test_capture_addresses_covers_fields_and_detectors():
    obs, _, _ = schema.load_manifests(ROOT / "data" / "contract")
    assert any(f["id"] == "enemy.slots" for f in obs["fields"])
    addrs = A.capture_addresses(obs)
    assert addrs == sorted(set(addrs))
    assert set(A.detector_addresses()) <= set(addrs)
    for field in obs["fields"]:
        oracle = field["oracle"]
        if oracle["rule"] == "derived":
            continue
        addr = schema.parse_addr(oracle["addr"])
        assert addr in addrs
        if oracle["rule"] == "ram_u16le":
            assert addr + 1 in addrs
    assert 0x6AF4 in addrs and 0x6AF4 + 5 * 16 + 0x0E in addrs
    for forbidden in (0x04E0, 0x6BD4, 0x6BE4, 0x6988):
        assert forbidden not in addrs


def test_all_manifest_rules_and_detectors_registered():
    obs, sc, tol = schema.load_manifests(ROOT / "data" / "contract")
    errs = schema.validate_manifests(
        obs, sc, tol, data_dir=ROOT / "data" / "contract", repo_root=ROOT,
        registered_rules=A.REGISTERED_RULES, registered_detectors=A.REGISTERED_DETECTORS)
    assert errs == []


def _events(obs, event_type, frames):
    scenario = {"observe_events": [event_type], "observe_fields": []}
    out = A.detect_events(obs, frames, scenario)
    return [e for f in out for e in f["events"] if e["type"] == event_type]


def test_item_collected_total_is_half_byte_count():
    obs, _, _ = schema.load_manifests(ROOT / "data" / "contract")
    e1 = _events(obs, "item_collected",
                 [raw(1, wram={0x6886: 0}), raw(2, wram={0x6886: 2})])
    assert e1 == [{"type": "item_collected", "data": {"total": 1}}]
    e2 = _events(obs, "item_collected",
                 [raw(1, wram={0x6886: 0}), raw(2, wram={0x6886: 4})])
    assert e2 == [{"type": "item_collected", "data": {"total": 2}}]


def test_sfx_triggered_reports_each_channel_number():
    obs, _, _ = schema.load_manifests(ROOT / "data" / "contract")
    for channel, addr in ((1, 0x0653), (2, 0x0654), (3, 0x0655)):
        before = {0x0653: 0, 0x0654: 0, 0x0655: 0}
        after = dict(before)
        after[addr] = 1
        ev = _events(obs, "sfx_triggered", [raw(1, ram=before), raw(2, ram=after)])
        assert ev == [{"type": "sfx_triggered", "data": {"channel": channel}}]


def test_ending_reached_prev_suppression_and_kind():
    obs, _, _ = schema.load_manifests(ROOT / "data" / "contract")
    holds = raw(1, ram={0x001F: 0x1D}, wram={0x6883: 1, 0x6872: 4})
    not_held = raw(1, ram={0x001F: 0x02}, wram={0x6883: 0, 0x6872: 0})
    # 首帧即满足条件也触发，且带 ending_kind。
    first = raw(1, ram={0x001F: 0x1D}, wram={0x6883: 1, 0x6872: 5})
    ev = _events(obs, "ending_reached", [first])
    assert ev == [{"type": "ending_reached", "data": {"ending_kind": 5}}]
    # 已满足 → 再次满足不重复触发（只在前一帧未满足时触发一次）。
    again = raw(3, ram={0x001F: 0x1D}, wram={0x6883: 1, 0x6872: 5})
    assert _events(obs, "ending_reached", [not_held, holds, again]) == [
        {"type": "ending_reached", "data": {"ending_kind": 4}}]
    # 未满足 → 满足：触发。
    later = raw(2, ram={0x001F: 0x1D}, wram={0x6883: 1, 0x6872: 3})
    assert _events(obs, "ending_reached", [not_held, later]) == [
        {"type": "ending_reached", "data": {"ending_kind": 3}}]


def test_room_entered_requires_game_mode():
    obs, _, _ = schema.load_manifests(ROOT / "data" / "contract")
    title_prev = raw(1, ram={0x001D: 1, 0x001F: 0x02, 0x005A: 0x10, 0x0074: 0x10})
    title_next = raw(2, ram={0x001D: 1, 0x001F: 0x02, 0x005A: 0x11, 0x0074: 0x11})
    assert _events(obs, "room_entered", [title_prev, title_next]) == []
    game_next = raw(2, ram={0x001D: 0, 0x005A: 0x11, 0x0074: 0x11})
    assert _events(obs, "room_entered", [title_prev, game_next]) == [
        {"type": "room_entered", "data": {"area": 1, "room": 0x11}}]


def test_player_jumped_statuses_2_and_6_with_data():
    obs, _, _ = schema.load_manifests(ROOT / "data" / "contract")
    for after in (2, 6):
        ev = _events(obs, "player_jumped", [raw(1, ram={0x0300: 1}), raw(2, ram={0x0300: after})])
        assert ev == [{"type": "player_jumped", "data": {"player_status": after}}]
    # 已在跳跃/上射状态（2/6）内互切不触发。
    for before, after in ((2, 6), (6, 2)):
        ev = _events(obs, "player_jumped", [raw(1, ram={0x0300: before}), raw(2, ram={0x0300: after})])
        assert ev == []


def test_mode_title_routine_boundary_0x1d_exact():
    fr = raw(ram={0x001D: 1, 0x001F: 0x1E})
    assert A.eval_field({"id": "flow.mode", "oracle": {"rule": "derived"}}, fr) == "title"
    assert A.eval_field({"id": "flow.mode", "oracle": {"rule": "derived"}},
                        raw(ram={0x001D: 1, 0x001F: 0x1D})) == "ending"


def test_enemy_killed_slots_1_to_5():
    obs, _, _ = schema.load_manifests(ROOT / "data" / "contract")
    for slot in range(1, 6):
        base = 0x6AF4 + slot * 16
        before = raw(1, wram={base: 2, base + 0x0E: slot})
        after = raw(2, wram={base: 3, base + 0x0E: slot})
        ev = _events(obs, "enemy_killed", [before, after])
        assert ev == [{"type": "enemy_killed", "data": {"enemy_type": slot}}]


def test_player_shot_multi_slots_same_frame_is_one_event():
    obs, _, _ = schema.load_manifests(ROOT / "data" / "contract")
    before = raw(1, ram={0x03D0: 0, 0x03E0: 0, 0x03F0: 0})
    after = raw(2, ram={0x03D0: 1, 0x03E0: 1, 0x03F0: 1})
    ev = _events(obs, "player_shot", [before, after])
    assert ev == [{"type": "player_shot", "data": {}}]


def test_capture_addresses_excludes_whole_password_range():
    obs, _, _ = schema.load_manifests(ROOT / "data" / "contract")
    assert any(f["id"] == "enemy.slots" for f in obs["fields"])
    addrs = A.capture_addresses(obs)
    assert not any(0x6988 <= a <= 0x6999 for a in addrs)


def _obs():
    obs, _, _ = schema.load_manifests(ROOT / "data" / "contract")
    return obs


def test_derived_player_action_facing_and_projectile_fields():
    def ev(fid, ram):
        return A.eval_field({"id": fid, "oracle": {"rule": "derived"}}, raw(ram=ram))

    names = ("standing", "running", "jumping", "rolling", "aiming_up",
             "entering_door", "jumping_aiming_up", "dead", "exploding", "elevator")
    for value, name in enumerate(names):
        assert ev("player.action", {0x0300: value}) == name
    for value in (0x14, 0x15, 0x18, 0xFF, 0x80, 0x9A):
        assert ev("player.action", {0x0300: value}) == "standing"
    for value in (0x0A, 0x13, 0x19, 0x7F):
        assert ev("player.action", {0x0300: value}) == "other"

    assert ev("player.facing", {0x004D: 0}) == "right"
    assert ev("player.facing", {0x004D: 1}) == "left"
    assert ev("player.facing", {0x004D: 2}) == "other"
    assert ev("player.facing", {0x004D: 0xFF}) == "other"

    mapping = {0: "empty", 1: "normal_beam", 2: "wave_beam", 3: "ice_beam",
               4: "exploding", 5: "bomb_placed", 8: "bomb_placed",
               6: "bomb_countdown", 9: "bomb_countdown",
               7: "bomb_explode", 10: "bomb_explode", 11: "missile",
               12: "other", 0xFF: "other"}
    for addr, fid in ((0x03D0, "player.projectile_0"),
                      (0x03E0, "player.projectile_1"),
                      (0x03F0, "player.projectile_2")):
        for value, name in mapping.items():
            assert ev(fid, {addr: value}) == name


def test_derived_world_scroll_direction():
    def ev(ram):
        return A.eval_field({"id": "world.scroll_direction", "oracle": {"rule": "derived"}},
                            raw(ram=ram))
    for value, name in enumerate(("up", "down", "left", "right")):
        assert ev({0x0049: value}) == name
    for value in (4, 5, 0x7F, 0xFF):
        assert ev({0x0049: value}) == "other"


def test_derived_s4_power_up_slots_and_history():
    fr = raw(
        ram={
            0x0748: 8, 0x0749: 24, 0x074A: 40, 0x074B: 1,
            0x0750: 255, 0x0751: 0, 0x0752: 0, 0x0753: 0,
        },
        wram={
            0x6886: 4,
            0x6887: 0x65, 0x6888: 0x00, 0x6889: 0x51, 0x688A: 0x19,
        },
    )
    slots_spec = {"id": "item.power_up_slots", "oracle": {"rule": "derived"}}
    hist_spec = {"id": "item.history", "oracle": {"rule": "derived"}}
    assert A.eval_field(slots_spec, fr) == "8,24,40,1|255,0,0,0"
    assert A.eval_field(hist_spec, fr) == "65005119"
    assert A.eval_field(hist_spec, raw(wram={0x6886: 0})) == ""
    with pytest.raises(KeyError):
        A.eval_field(hist_spec, raw(wram={0x6886: 3, 0x6887: 1, 0x6888: 2, 0x6889: 3}))
    with pytest.raises(KeyError):
        A.eval_field(hist_spec, raw(wram={0x6886: 4, 0x6887: 1, 0x6888: 2}))


def test_event_order_has_fifteen_fixed_entries():
    assert A._EVENT_ORDER == (
        "ending_reached", "game_mode_changed", "area_changed", "room_entered",
        "player_jumped", "player_shot", "player_beam_fired",
        "player_missile_fired", "player_bomb_placed", "player_damaged",
        "player_died", "enemy_killed", "item_collected", "sfx_triggered",
        "password_submitted",
    )


def test_detect_player_beam_missile_bomb_transitions():
    obs = _obs()
    for eid in ("player_beam_fired", "player_missile_fired", "player_bomb_placed"):
        def call(prev_ram, cur_ram):
            raws = [raw(1, ram=prev_ram), raw(2, ram=cur_ram)]
            return [e for f in A.detect_events(obs, raws, {"observe_events": [eid], "observe_fields": []})
                    for e in f["events"]]
        # 首帧无 prev 不触发
        assert A.detect_events(obs, [raw(1, ram={0x3D0: 1})],
                               {"observe_events": [eid], "observe_fields": []}) == []

    def call(eid, a0, a1, b0=0, b1=0, c0=0, c1=0):
        prev_ram = {0x03D0: a0, 0x03E0: b0, 0x03F0: c0}
        cur_ram = {0x03D0: a1, 0x03E0: b1, 0x03F0: c1}
        out = A.detect_events(obs, [raw(1, ram=prev_ram), raw(2, ram=cur_ram)],
                              {"observe_events": [eid], "observe_fields": []})
        return [e for f in out for e in f["events"]]

    for t in (1, 2, 3):
        assert call("player_beam_fired", 0, t) == [{"type": "player_beam_fired", "data": {}}]
    for t in (4, 5, 6, 7, 8, 9, 10, 11):
        assert call("player_beam_fired", 0, t) == []
    assert call("player_beam_fired", 1, 2) == []
    assert call("player_beam_fired", 2, 0) == []

    assert call("player_missile_fired", 0, 11) == [{"type": "player_missile_fired", "data": {}}]
    for t in (1, 2, 3, 4, 5, 6, 7, 8, 9, 10):
        assert call("player_missile_fired", 0, t) == []
    assert call("player_missile_fired", 11, 0) == []

    for t in (5, 8):
        assert call("player_bomb_placed", 0, t) == [{"type": "player_bomb_placed", "data": {}}]
    for t in (1, 2, 3, 4, 6, 7, 9, 10, 11):
        assert call("player_bomb_placed", 0, t) == []
    assert call("player_bomb_placed", 5, 6) == []

    # 同帧多槽满足同条件 → 该事件类只一次
    assert call("player_beam_fired", 0, 1, 0, 2, 0, 3) == [
        {"type": "player_beam_fired", "data": {}}
    ]
    assert call("player_missile_fired", 0, 11, 0, 11, 0, 11) == [
        {"type": "player_missile_fired", "data": {}}
    ]
    assert call("player_bomb_placed", 0, 8, 0, 5, 0, 8) == [
        {"type": "player_bomb_placed", "data": {}}
    ]


def test_player_shot_keeps_old_any_nonzero_semantics():
    obs = _obs()
    for target in (1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11):
        raws = [raw(1, ram={0x03D0: 0, 0x03E0: 0, 0x03F0: 0}),
                raw(2, ram={0x03D0: target, 0x03E0: 0, 0x03F0: 0})]
        out = A.detect_events(obs, raws, {"observe_events": ["player_shot"], "observe_fields": []})
        assert [e for f in out for e in f["events"]] == [{"type": "player_shot", "data": {}}]
    # 非零→其它非零不算新生成
    raws = [raw(1, ram={0x03D0: 1, 0x03E0: 0, 0x03F0: 0}),
            raw(2, ram={0x03D0: 2, 0x03E0: 0, 0x03F0: 0})]
    assert A.detect_events(obs, raws, {"observe_events": ["player_shot"], "observe_fields": []}) == []


def test_detect_player_damaged_strict_health_drop_with_raw_bcd_data():
    obs = _obs()
    def call(before, after):
        raws = [raw(1, ram={0x0106: before & 0xFF, 0x0107: before >> 8}),
                raw(2, ram={0x0106: after & 0xFF, 0x0107: after >> 8})]
        return A.detect_events(obs, raws, {"observe_events": ["player_damaged"], "observe_fields": []})

    out = call(0x0300, 0x0299)
    assert out == [{"frame": 2, "events": [{"type": "player_damaged", "data": {"health": 0x0299}}]}]
    assert call(0x0300, 0x0300) == []
    assert call(0x0299, 0x0300) == []
    assert A.detect_events(obs, [raw(1, ram={0x0106: 0, 0x0107: 3})],
                           {"observe_events": ["player_damaged"], "observe_fields": []}) == []


def test_new_player_events_follow_fixed_order_in_same_frame():
    obs = _obs()
    prev = raw(1, ram={0x0300: 0, 0x03D0: 0, 0x03E0: 0, 0x03F0: 0,
                       0x0106: 0x00, 0x0107: 0x03})
    cur = raw(2, ram={0x0300: 7, 0x03D0: 2, 0x03E0: 11, 0x03F0: 8,
                      0x0106: 0x99, 0x0107: 0x02})
    events = ["player_shot", "player_beam_fired", "player_missile_fired",
              "player_bomb_placed", "player_damaged", "player_died"]
    out = A.detect_events(obs, [prev, cur], {"observe_events": list(reversed(events)),
                                             "observe_fields": []})
    assert [e["type"] for e in out[0]["events"]] == [
        "player_shot", "player_beam_fired", "player_missile_fired",
        "player_bomb_placed", "player_damaged", "player_died",
    ]
    assert out[0]["events"][4]["data"] == {"health": 0x0299}


def test_capture_addresses_include_s2_field_addresses():
    addrs = A.capture_addresses(_obs())
    for addr in (0x0049, 0x004D, 0x004F, 0x0050, 0x0056, 0x0057,
                 0x0070, 0x00FC, 0x00FD, 0x010E, 0x6878, 0x6879, 0x687A):
        assert addr in addrs
    assert 0x6988 not in addrs and 0x6999 not in addrs


def _zero_for_field(field, frame=1):
    ram = {}
    wram = {}
    for item in field["oracle"].get("addresses", []):
        if "-" in item:
            lo, hi = item.split("-", 1)
        else:
            lo = hi = item
        for addr in range(int(lo, 16), int(hi, 16) + 1):
            (ram if addr < 0x2000 else wram)[addr] = 0
    return raw(frame, ram=ram, wram=wram)


def _s3_fields():
    obs, _, _ = schema.load_manifests(ROOT / "data" / "contract")
    return {f["id"]: f for f in obs["fields"] if f["id"].startswith("enemy.")}


def _enemy_field(fid, frame=1):
    field = _s3_fields()[fid]
    base = _zero_for_field(field, frame)
    return field, base.ram, base.wram


def test_s3_derived_enemy_slots_decimal_vector():
    field, ram, wram = _enemy_field("enemy.slots")
    # slot 1 full field vector
    for off, value in {
        0: 9, 1: 7, 2: 255, 3: 254, 4: 40, 5: 182, 6: 51, 7: 18, 8: 3,
        9: 10, 10: 5, 11: 5, 12: 2, 13: 64, 14: 11, 15: 64,
    }.items():
        ram[0x0400 + 16 + off] = value
    for off, value in {
        0: 2, 1: 8, 2: 12, 3: 7, 4: 9, 5: 17, 6: 34, 7: 1,
        8: 52, 9: 86, 10: 254, 11: 251, 12: 90, 13: 68, 14: 13, 15: 192,
    }.items():
        wram[0x6AF4 + 16 + off] = value
    # empty slot 2 retains En body residue
    ram[0x0400 + 32 + 0] = 77
    ram[0x0400 + 32 + 1] = 99
    ram[0x0400 + 32 + 3] = 37
    ram[0x0400 + 32 + 11] = 9
    value = A.eval_field(field, raw(1, ram=ram, wram=wram))
    rows = value.split("|")
    assert len(rows) == 6
    zero = ",".join(["0"] * 32)
    assert rows[0] == zero
    assert rows[1] == "2,13,7,9,1,5,182,5,3,51,10,64,2,11,64,40,7,34,9,17,12,8,254,255,18,52,86,254,251,68,192,90"
    assert rows[2] == "0,0,99,77,0,9,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,37,0,0,0,0,0,0,0,0,0"
    assert rows[3:] == [zero, zero, zero]


def test_s3_derived_enemy_projectile_slots_decimal_vector():
    field, ram, wram = _enemy_field("enemy.projectile_slots")
    for off, value in {0: 31, 1: 21, 2: 0, 3: 2, 5: 2, 6: 0, 8: 1, 9: 2, 10: 4, 11: 3, 12: 0, 13: 0, 14: 0, 15: 0, 4: 0, 7: 0}.items():
        ram[0x0460 + off] = value
    for off, value in {0: 2, 1: 2, 2: 2, 3: 5, 4: 1, 5: 0, 6: 6, 7: 1, 8: 0, 9: 0, 10: 0, 11: 0, 12: 0, 13: 0, 14: 7, 15: 0}.items():
        wram[0x6B54 + off] = value
    value = A.eval_field(field, raw(1, ram=ram, wram=wram))
    rows = value.split("|")
    assert len(rows) == 6
    assert rows[0] == "2,7,21,31,1,3,2,4,1,0,2,0,0,0,0,0,5,6,1,0,2,2,2,0,0,0,0,0,0,0,0,0"
    assert rows[1:] == [",".join(["0"] * 32)] * 5


def test_s3_derived_auxiliary_pools_decimal_vectors():
    fields = _s3_fields()
    zero13 = ",".join(["0"] * 13)
    zero4 = ",".join(["0"] * 4)
    zero7 = ",".join(["0"] * 7)
    zero5 = ",".join(["0"] * 5)

    f, ram, wram = _enemy_field("enemy.explosions")
    for off, value in {0: 10, 1: 20, 5: 2, 6: 12, 7: 3}.items():
        ram[0x04C0 + off] = value
    for off, value in {0: 1, 1: 4, 2: 6, 3: 8, 4: 9, 5: 11, 6: 12, 7: 1}.items():
        wram[0x6BB4 + off] = value
    assert A.eval_field(f, raw(1, ram=ram, wram=wram)) == "|".join(
        ["1,10,20,2,12,3,4,6,8,9,11,12,1"] + [zero13] * 3
    )

    f, ram, wram = _enemy_field("enemy.skree_projectiles")
    for off, value in enumerate([5, 6, 7, 1]):
        ram[0x00A0 + 2 * 4 + off] = value
    assert A.eval_field(f, raw(1, ram=ram, wram=wram)) == "|".join(
        [zero4, zero4, "5,6,7,1", zero4]
    )

    f, ram, wram = _enemy_field("enemy.mellows")
    for off, value in enumerate([2, 3, 4, 1, 2, 80, 4]):
        ram[0x00B0 + off] = value
    assert A.eval_field(f, raw(1, ram=ram, wram=wram)) == "|".join(
        ["2,3,4,1,2,80,4"] + [zero7] * 3
    )

    f, ram, wram = _enemy_field("enemy.pipe_bug_holes")
    for off, value in enumerate([255, 16, 5, 6, 1]):
        ram[0x0728 + 3 * 8 + off] = value
    assert A.eval_field(f, raw(1, ram=ram, wram=wram)) == "|".join(
        [zero5, zero5, zero5, "255,16,5,6,1"]
    )
    assert fields.keys() >= {
        "enemy.slots", "enemy.projectile_slots", "enemy.explosions",
        "enemy.skree_projectiles", "enemy.mellows", "enemy.pipe_bug_holes",
    }


def test_s3_derived_fields_fail_loud_on_missing_bytes():
    for fid in (
        "enemy.slots", "enemy.projectile_slots", "enemy.explosions",
        "enemy.skree_projectiles", "enemy.mellows", "enemy.pipe_bug_holes",
    ):
        field = _s3_fields()[fid]
        with pytest.raises(KeyError):
            A.eval_field(field, raw(1))


def test_capture_addresses_covers_s3_fields_and_excludes_out_of_range():
    obs, _, _ = schema.load_manifests(ROOT / "data" / "contract")
    assert any(f["id"] == "enemy.slots" for f in obs["fields"])
    addrs = A.capture_addresses(obs)
    for field in obs["fields"]:
        if not field["id"].startswith("enemy."):
            continue
        for item in field["oracle"]["addresses"]:
            if "-" in item:
                lo, hi = item.split("-", 1)
            else:
                lo = hi = item
            for addr in range(int(lo, 16), int(hi, 16) + 1):
                assert addr in addrs, (field["id"], hex(addr))
    for excluded in (0x04E0, 0x04FF, 0x6BD4, 0x6BE3, 0x6988):
        assert excluded not in addrs, hex(excluded)
