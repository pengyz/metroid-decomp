from __future__ import annotations

import hashlib
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "tools"))
from contract import compare, schema  # noqa: E402


def base_scenario():
    return {
        "id": "tol",
        "tier": "T2",
        "observe_fields": ["flow.mode"],
        "observe_events": ["game_mode_changed"],
        "checkpoints": [5, 10],
        "tolerance_ids": ["w1"],
        "input": {
            "file": "movies/eien86-6725M.inputlog",
            "kind": "movie_slice",
            "start_frame": 1,
            "end_frame": 10,
        },
    }


def tol_doc(max_shift=2, to_frame=6):
    return {
        "schema_version": "tolerances-v1",
        "tolerances": [
            {
                "id": "w1",
                "kind": "lag_window",
                "segment": {"from_frame": 4, "to_frame": to_frame},
                "events": ["game_mode_changed"],
                "max_shift_frames": max_shift,
                "reason": "test",
                "evidence": "test",
            }
        ],
    }


def input_sha(scenario):
    return hashlib.sha256(Path(ROOT / scenario["input"]["file"]).read_bytes()).hexdigest()


def mk_header(obs, scenario, n):
    inp = scenario["input"]
    return {
        "kind": "header",
        "schema_version": "presentation-contract-v1",
        "scenario": scenario["id"],
        "profile": "fidelity",
        "emitter": {"kind": "oracle", "tool": "fceux-2.2.3", "build": "capture-v1"},
        "input": {
            "source": inp["kind"],
            "file": inp["file"],
            "sha256": input_sha(scenario),
            "start_frame": inp["start_frame"],
            "end_frame": inp["end_frame"],
        },
        "frames": n,
        "mapping_version": obs["mapping_version"],
        "alignment": {"pre_roll_frames": 0},
    }


def mk_stream(obs, scenario, n, ev_oracle, ev_impl, state_o=None, state_i=None):
    h = mk_header(obs, scenario, n)

    def fr(ev, st):
        evs = set(ev)
        return [
            {
                "kind": "frame",
                "frame": f,
                "state": dict(st if st is not None else {"flow.mode": "title"}),
                "events": (
                    [{"type": "game_mode_changed", "data": {"mode": "game"}}]
                    if f in evs
                    else []
                ),
            }
            for f in range(1, n + 1)
        ]

    return h, fr(ev_oracle, state_o), h, fr(ev_impl, state_i)


def test_tolerance_plus_minus_one_passes():
    obs, _, _ = schema.load_manifests(ROOT / "data/contract")
    sc = base_scenario()
    tol = tol_doc(2)
    h, fo, _, fi = mk_stream(obs, sc, 10, {5}, {4})
    out = compare.compare_streams(h, fo, h, fi, sc, obs, tol)
    assert out.result == "match", out


def test_tolerance_exceed_max_shift_fails():
    obs, _, _ = schema.load_manifests(ROOT / "data/contract")
    sc = base_scenario()
    tol = tol_doc(1, to_frame=8)  # 5 与 7 都在窗口 [4,8] 内
    h, fo, _, fi = mk_stream(obs, sc, 10, {5}, {7})
    out = compare.compare_streams(h, fo, h, fi, sc, obs, tol)
    assert out.result == "diverge"
    assert out.first_divergence["category"] == "phase_tolerance_exceeded"


def test_tolerance_missing_or_extra_event_in_window_fails():
    obs, _, _ = schema.load_manifests(ROOT / "data/contract")
    sc = base_scenario()
    tol = tol_doc(2)
    h, fo, _, fi = mk_stream(obs, sc, 10, {5}, {4, 6})
    out = compare.compare_streams(h, fo, h, fi, sc, obs, tol)
    assert out.result == "diverge"
    assert out.first_divergence["category"] == "event_mismatch"


def test_tolerance_order_reversal_fails():
    ok, reason = compare._match_event_pairs(
        [(5, {"mode": "game"}), (6, {"mode": "game"})],
        [(6, {"mode": "game"}), (5, {"mode": "game"})],
        2,
    )
    assert not ok and reason in ("order_reversed", "event_mismatch")


def test_tolerance_end_frame_state_mismatch_fails():
    obs, _, _ = schema.load_manifests(ROOT / "data/contract")
    sc = base_scenario()
    tol = tol_doc(2)
    h, fo, _, fi = mk_stream(obs, sc, 10, {5}, {4})
    fi[9]["state"]["flow.mode"] = "game"
    out = compare.compare_streams(h, fo, h, fi, sc, obs, tol)
    assert out.result == "diverge"
    assert out.first_divergence["category"] == "state_mismatch"


def test_event_outside_window_not_exempted():
    obs, _, _ = schema.load_manifests(ROOT / "data/contract")
    sc = base_scenario()
    tol = tol_doc(2)
    h, fo, _, fi = mk_stream(obs, sc, 10, {8}, {9})
    out = compare.compare_streams(h, fo, h, fi, sc, obs, tol)
    assert out.result == "diverge"


def test_not_covered_is_per_event_type_not_whole_scenario():
    obs, _, _ = schema.load_manifests(ROOT / "data/contract")
    sc = base_scenario()
    sc["observe_events"] = ["game_mode_changed", "room_entered"]
    tol = tol_doc(2)
    h = mk_header(obs, sc, 10)

    def frames(with_room):
        return [
            {
                "kind": "frame",
                "frame": f,
                "state": {"flow.mode": "title"},
                "events": (
                    [
                        {"type": "game_mode_changed", "data": {"mode": "game"}}
                    ]
                    if f == 5
                    else []
                )
                + (
                    [{"type": "room_entered", "data": {"area": 0, "room": 1}}]
                    if with_room and f == 4
                    else []
                ),
            }
            for f in range(1, 11)
        ]

    out = compare.compare_streams(h, frames(True), h, frames(False), sc, obs, tol)
    assert out.result == "not_covered"
    assert any(n["event"] == "room_entered" for n in out.not_covered)


def test_window_only_applies_to_listed_event_types():
    obs, _, _ = schema.load_manifests(ROOT / "data/contract")
    sc = base_scenario()
    sc["observe_events"] = ["game_mode_changed", "room_entered"]
    tol = tol_doc(2)  # 窗口只列 game_mode_changed
    h = mk_header(obs, sc, 10)

    def fr(evs):
        return [
            {
                "kind": "frame",
                "frame": f,
                "state": {"flow.mode": "title"},
                "events": [
                    {
                        "type": t,
                        "data": (
                            {"mode": "game"}
                            if t == "game_mode_changed"
                            else {"area": 0, "room": 1}
                        ),
                    }
                    for t, ef in evs
                    if ef == f
                ],
            }
            for f in range(1, 11)
        ]

    out = compare.compare_streams(
        h,
        fr([("game_mode_changed", 5), ("room_entered", 5)]),
        h,
        fr([("game_mode_changed", 5), ("room_entered", 6)]),
        sc,
        obs,
        tol,
    )
    assert out.result == "diverge"
    assert out.first_divergence["category"] == "event_mismatch"


def test_overlap_or_out_of_range_windows_is_manifest_error():
    obs, _, _ = schema.load_manifests(ROOT / "data/contract")
    sc = base_scenario()
    tol = {
        "schema_version": "tolerances-v1",
        "tolerances": [
            {
                "id": "w1",
                "kind": "lag_window",
                "segment": {"from_frame": 4, "to_frame": 6},
                "events": ["game_mode_changed"],
                "max_shift_frames": 2,
                "reason": "r",
                "evidence": "e",
            },
            {
                "id": "w2",
                "kind": "lag_window",
                "segment": {"from_frame": 6, "to_frame": 8},
                "events": ["game_mode_changed"],
                "max_shift_frames": 2,
                "reason": "r",
                "evidence": "e",
            },
        ],
    }
    sc["tolerance_ids"] = ["w1", "w2"]
    assert schema.validate_scenario_tolerances(sc, tol, obs) != []
    tol["tolerances"][1]["segment"] = {"from_frame": 7, "to_frame": 11}
    assert schema.validate_scenario_tolerances(sc, tol, obs) != []


def t1_scenario():
    return {
        "id": "t1",
        "tier": "T1",
        "observe_fields": ["flow.mode", "flow.ending_kind", "player.health"],
        "observe_events": [
            "ending_reached",
            "area_changed",
            "item_collected",
            "enemy_killed",
            "room_entered",
        ],
        "checkpoints": [10],
        "tolerance_ids": [],
        "input": {
            "file": "movies/eien86-6725M.inputlog",
            "kind": "movie_slice",
            "start_frame": 1,
            "end_frame": 10,
        },
    }


def t1_events():
    return {
        1: [
            {"type": "ending_reached", "data": {"ending_kind": 0}},
            {"type": "area_changed", "data": {"area": 0}},
            {"type": "item_collected", "data": {"total": 1}},
            {"type": "enemy_killed", "data": {"enemy_type": 9}},
            {"type": "room_entered", "data": {"area": 0, "room": 0}},
        ]
    }


def t1_stream(obs, sc, events):
    h = mk_header(obs, sc, 10)
    frames = [
        {
            "kind": "frame",
            "frame": f,
            "state": {
                "flow.mode": "ending",
                "flow.ending_kind": 0,
                "player.health": 10,
            },
            "events": events.get(f, []),
        }
        for f in range(1, 11)
    ]
    return h, frames


def test_t1_requires_both_ending_and_event_counts():
    obs, _, _ = schema.load_manifests(ROOT / "data/contract")
    sc = t1_scenario()
    ho, fo = t1_stream(obs, sc, t1_events())
    hi, fi = t1_stream(obs, sc, {})
    out = compare.compare_streams(
        ho,
        fo,
        hi,
        fi,
        sc,
        obs,
        {"schema_version": "tolerances-v1", "tolerances": []},
    )
    assert out.result == "not_covered"


def test_t1_pass_requires_all_declared_fields_equal_at_end_frame():
    obs, _, _ = schema.load_manifests(ROOT / "data/contract")
    sc = t1_scenario()
    ho, fo = t1_stream(obs, sc, t1_events())
    hi, fi = t1_stream(obs, sc, t1_events())
    tol = {"schema_version": "tolerances-v1", "tolerances": []}
    out = compare.compare_streams(ho, fo, hi, fi, sc, obs, tol)
    assert out.result == "match"
    fi[9]["state"]["player.health"] = 9
    out = compare.compare_streams(ho, fo, hi, fi, sc, obs, tol)
    assert out.result == "diverge"
    assert out.first_divergence["category"] == "state_mismatch"


def test_selftest_cli_returns_zero():
    r = subprocess.run(
        [sys.executable, "tools/contract/run.py", "selftest"],
        cwd=ROOT,
        capture_output=True,
        text=True,
    )
    assert r.returncode == 0, r.stdout + r.stderr


def test_compare_cli_exit_codes_0_1_2(tmp_path):
    obs, _, _ = schema.load_manifests(ROOT / "data/contract")
    sc = {
        "schema_version": "scenarios-v1",
        "scenarios": [
            {
                "id": "t-cli",
                "title": "t",
                "purpose": "t",
                "tier": "T2",
                "input": {
                    "kind": "movie_slice",
                    "file": "movies/eien86-6725M.inputlog",
                    "start_frame": 1,
                    "end_frame": 2,
                },
                "profile": "fidelity",
                "observe_fields": ["flow.mode"],
                "observe_events": [],
                "checkpoints": [2],
                "tolerance_ids": [],
                "media": {},
                "notes": "t",
            }
        ],
    }
    dd = tmp_path / "data"
    dd.mkdir()
    (dd / "observation_map.json").write_text(schema.canonical_json(obs), encoding="utf-8")
    (dd / "scenarios.json").write_text(schema.canonical_json(sc), encoding="utf-8")
    (dd / "tolerances.json").write_text(
        schema.canonical_json({"schema_version": "tolerances-v1", "tolerances": []}),
        encoding="utf-8",
    )
    h = mk_header(obs, {"id": "t-cli", "input": sc["scenarios"][0]["input"]}, 2)

    def wr(p, fs):
        p.write_text(
            "\n".join(schema.canonical_json(x) for x in [h, *fs]) + "\n",
            encoding="utf-8",
        )

    def fr(mode):
        return [
            {"kind": "frame", "frame": f, "state": {"flow.mode": mode}, "events": []}
            for f in (1, 2)
        ]

    def run_compare(o, i):
        r = subprocess.run(
            [
                sys.executable,
                "tools/contract/run.py",
                "compare",
                "--scenario",
                "t-cli",
                "--data-dir",
                str(dd),
                "--oracle",
                str(o),
                "--impl",
                str(i),
                "--report",
                str(tmp_path / "rep.json"),
            ],
            cwd=ROOT,
            capture_output=True,
            text=True,
        )
        return r.returncode

    o = tmp_path / "o.jsonl"
    i = tmp_path / "i.jsonl"
    wr(o, fr("title"))
    wr(i, fr("title"))
    assert run_compare(o, i) == 0
    wr(i, fr("game"))
    assert run_compare(o, i) == 1
    i.write_text("not json\n", encoding="utf-8")
    assert run_compare(o, i) == 2


def test_window_data_mismatch_fails_even_within_shift():
    obs, _, _ = schema.load_manifests(ROOT / "data/contract")
    sc = base_scenario()
    tol = tol_doc(2)
    h = mk_header(obs, sc, 10)
    o = [
        {"kind": "frame", "frame": f, "state": {"flow.mode": "title"},
         "events": ([{"type": "game_mode_changed", "data": {"mode": "game"}}] if f == 5 else [])}
        for f in range(1, 11)
    ]
    i = [
        {"kind": "frame", "frame": f, "state": {"flow.mode": "title"},
         "events": ([{"type": "game_mode_changed", "data": {"mode": "title"}}] if f == 6 else [])}
        for f in range(1, 11)
    ]
    out = compare.compare_streams(h, o, h, i, sc, obs, tol)
    assert out.result == "diverge"
    assert out.first_divergence["category"] == "event_mismatch"


def test_window_first_failure_frame_uses_failing_pair():
    ok, reason, frame = compare._match_event_pairs_detail(
        [(4, {"mode": "game"}), (8, {"mode": "game"})],
        [(4, {"mode": "game"}), (10, {"mode": "game"})],
        1,
    )
    assert not ok and reason == "phase_tolerance_exceeded" and frame == 8



def test_earliest_divergence_selected_across_types_and_frames():
    obs, _, _ = schema.load_manifests(ROOT / "data/contract")
    sc = base_scenario()
    tol = tol_doc(2)
    h = mk_header(obs, sc, 10)

    def fr(event_frame, state_at_5):
        return [
            {
                "kind": "frame",
                "frame": f,
                "state": {"flow.mode": "game" if (f == 5 and state_at_5) else "title"},
                "events": (
                    [{"type": "game_mode_changed", "data": {"mode": "game"}}]
                    if f == event_frame
                    else []
                ),
            }
            for f in range(1, 11)
        ]

    out = compare.compare_streams(h, fr(2, False), h, fr(3, True), sc, obs, tol)
    assert out.result == "diverge"
    assert out.first_divergence["frame"] == 2
    assert out.first_divergence["category"] == "event_mismatch"


def _frames_with_events(n, events):
    """events: list of (frame, data) 均为 game_mode_changed。"""
    by_frame = {}
    for f, data in events:
        by_frame.setdefault(f, []).append({"type": "game_mode_changed", "data": data})
    return [
        {"kind": "frame", "frame": f, "state": {"flow.mode": "title"},
         "events": by_frame.get(f, [])}
        for f in range(1, n + 1)
    ]


def test_window_multiple_failures_first_frame_is_earliest():
    obs, _, _ = schema.load_manifests(ROOT / "data/contract")
    sc = base_scenario()
    tol = tol_doc(2, to_frame=8)
    h = mk_header(obs, sc, 10)
    o = _frames_with_events(10, [(4, {"mode": "game"}), (7, {"mode": "game"})])
    i = _frames_with_events(10, [(4, {"mode": "title"})])
    out = compare.compare_streams(h, o, h, i, sc, obs, tol)
    assert out.result == "diverge"
    assert out.first_divergence["frame"] == 4
    assert out.first_divergence["category"] == "event_mismatch"


def test_window_data_and_phase_failures_pick_earliest_frame():
    obs, _, _ = schema.load_manifests(ROOT / "data/contract")
    sc = base_scenario()
    tol = tol_doc(1, to_frame=8)
    h = mk_header(obs, sc, 10)
    o = _frames_with_events(10, [(4, {"mode": "game"}), (6, {"mode": "game"})])
    i = _frames_with_events(10, [(4, {"mode": "title"}), (8, {"mode": "game"})])
    out = compare.compare_streams(h, o, h, i, sc, obs, tol)
    assert out.result == "diverge"
    assert out.first_divergence["frame"] == 4
    assert out.first_divergence["category"] == "event_mismatch"


def test_window_first_divergence_uses_failing_pair_not_window_start():
    obs, _, _ = schema.load_manifests(ROOT / "data/contract")
    sc = base_scenario()
    tol = tol_doc(2, to_frame=8)
    h = mk_header(obs, sc, 10)
    o = _frames_with_events(10, [(5, {"mode": "game"}), (8, {"mode": "game"})])
    i = _frames_with_events(10, [(5, {"mode": "game"}), (8, {"mode": "title"})])
    out = compare.compare_streams(h, o, h, i, sc, obs, tol)
    assert out.result == "diverge"
    assert out.first_divergence["frame"] == 8
    assert out.first_divergence["category"] == "event_mismatch"
