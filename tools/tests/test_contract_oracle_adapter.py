from __future__ import annotations
import sys
from pathlib import Path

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


def test_derived_mode_and_area():
    assert A.eval_field({"id": "flow.mode", "oracle": {"rule": "derived"}},
                        raw(ram={0x1D: 1, 0x1F: 0x1D})) == "ending"
    assert A.eval_field({"id": "flow.mode", "oracle": {"rule": "derived"}},
                        raw(ram={0x1D: 0, 0x1F: 0x02})) == "game"
    assert A.eval_field({"id": "world.area", "oracle": {"rule": "derived"}},
                        raw(ram={0x74: 0x11})) == 1


def test_detect_mode_change_and_room_entered():
    obs, _, _ = schema.load_manifests(ROOT / "data" / "contract")
    scenario = {"observe_events": ["game_mode_changed", "room_entered"], "observe_fields": []}
    r1 = raw(1, ram={0x1D: 1, 0x5A: 0x00, 0x74: 0x10})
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


def test_event_order_is_fixed_for_same_frame():
    obs, _, _ = schema.load_manifests(ROOT / "data" / "contract")
    events = ["game_mode_changed", "ending_reached", "area_changed", "room_entered",
              "player_jumped", "player_shot", "enemy_killed", "item_collected",
              "sfx_triggered"]
    scenario = {"observe_events": events, "observe_fields": []}
    base_ram = {0x001D: 1, 0x001F: 0x02, 0x005A: 0x10, 0x0074: 0x10,
                0x0300: 0, 0x03D0: 0, 0x03E0: 0, 0x03F0: 0,
                0x0653: 0, 0x0654: 0, 0x0655: 0,
                0x6872: 1, 0x6883: 1, 0x6886: 0}
    base_wram = {}
    for s in range(6):
        base_wram[0x6AF4 + s * 16] = 2
        base_wram[0x6AF4 + s * 16 + 0x0E] = s
    f1 = raw(1, ram=dict(base_ram), wram=dict(base_wram))
    r2 = {**base_ram, 0x001D: 0, 0x001F: 0x02, 0x005A: 0x12, 0x0074: 0x11,
          0x0300: 2, 0x03D0: 1, 0x0653: 1, 0x6883: 0, 0x6886: 2}
    w2 = dict(base_wram); w2[0x6AF4] = 3
    f2 = raw(2, ram=r2, wram=w2)
    r3 = {**r2, 0x001D: 1, 0x001F: 0x1D, 0x6883: 1, 0x6872: 2, 0x0653: 0}
    f3 = raw(3, ram=r3, wram=w2)
    out = A.detect_events(obs, [f1, f2, f3], scenario)
    by_frame = {f["frame"]: [e["type"] for e in f["events"]] for f in out}
    assert by_frame.get(1, []) == []
    assert by_frame[2] == ["game_mode_changed", "area_changed", "room_entered",
                           "player_jumped", "player_shot", "enemy_killed",
                           "item_collected", "sfx_triggered"]
    assert by_frame[3] == ["ending_reached", "game_mode_changed"]


def test_all_manifest_rules_and_detectors_registered():
    obs, sc, tol = schema.load_manifests(ROOT / "data" / "contract")
    errs = schema.validate_manifests(
        obs, sc, tol, data_dir=ROOT / "data" / "contract", repo_root=ROOT,
        registered_rules=A.REGISTERED_RULES, registered_detectors=A.REGISTERED_DETECTORS)
    assert errs == []
