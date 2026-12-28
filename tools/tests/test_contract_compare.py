from __future__ import annotations

import hashlib
import json
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "tools"))
from contract import compare, report, schema  # noqa: E402


def input_sha(scenario):
    return hashlib.sha256((ROOT / scenario["input"]["file"]).read_bytes()).hexdigest()


def header(scenario, **kw):
    base = {
        "kind": "header",
        "schema_version": "presentation-contract-v1",
        "scenario": scenario["id"],
        "profile": "fidelity",
        "emitter": {"kind": "oracle", "tool": "fceux-2.2.3", "build": "capture-v1"},
        "input": {
            "source": scenario["input"]["kind"],
            "file": scenario["input"]["file"],
            "sha256": input_sha(scenario),
            "start_frame": scenario["input"]["start_frame"],
            "end_frame": scenario["input"]["end_frame"],
        },
        "frames": scenario["input"]["end_frame"] - scenario["input"]["start_frame"] + 1,
        "alignment": {"pre_roll_frames": 0},
        "mapping_version": "a" * 64,
    }
    base.update(kw)
    return base


def frames_for(n, state=None, events=None):
    out = []
    for i in range(1, n + 1):
        out.append(
            {
                "kind": "frame",
                "frame": i,
                "state": dict(state or {}),
                "events": list((events or {}).get(i, [])),
            }
        )
    return out


def _scenario(observe_events=None):
    return {
        "id": "t0",
        "tier": "T2",
        "observe_fields": ["flow.mode"],
        "observe_events": ["game_mode_changed"] if observe_events is None else observe_events,
        "checkpoints": [2],
        "tolerance_ids": [],
        "input": {
            "kind": "movie_slice",
            "file": "movies/eien86-6725M.inputlog",
            "start_frame": 1,
            "end_frame": 2,
        },
    }


def test_compare_match_exit_zero():
    obs, sc, tol = schema.load_manifests(ROOT / "data" / "contract")
    scenario = next(s for s in sc["scenarios"] if s["id"] == "shoot-aim-down")
    # 构造一个场景仅观察 1 字段、1 事件（用玩具场景避免真实场景依赖）
    s = _scenario()
    h = header(s, mapping_version=obs["mapping_version"])
    f = frames_for(
        2,
        {"flow.mode": "title"},
        {2: [{"type": "game_mode_changed", "data": {"mode": "game"}}]},
    )
    out = compare.compare_streams(h, f, h, f, s, obs, tol)
    assert out.result == "match" and out.status == "pass"
    assert compare.exit_code(out.result) == 0


def test_compare_diverge_state_and_event_data():
    obs, sc, tol = schema.load_manifests(ROOT / "data" / "contract")
    s = _scenario()
    h = header(s, mapping_version=obs["mapping_version"])
    ev_o = {1: [{"type": "game_mode_changed", "data": {"mode": "title"}}]}
    ev_i = {1: [{"type": "game_mode_changed", "data": {"mode": "game"}}]}
    out = compare.compare_streams(
        h,
        frames_for(2, {"flow.mode": "title"}, ev_o),
        h,
        frames_for(2, {"flow.mode": "title"}, ev_i),
        s,
        obs,
        tol,
    )
    assert out.result == "diverge"
    assert out.first_divergence["category"] == "event_mismatch"


def test_compare_not_covered_when_event_absent_both_sides():
    obs, sc, tol = schema.load_manifests(ROOT / "data" / "contract")
    s = _scenario()
    h = header(s, mapping_version=obs["mapping_version"])
    f = frames_for(2, {"flow.mode": "title"}, {})
    out = compare.compare_streams(h, f, h, f, s, obs, tol)
    assert out.result == "not_covered" and out.status == "fail"
    assert any(n["event"] == "game_mode_changed" for n in out.not_covered)


def test_stream_validation_rejects_bad_frame_count_and_dup():
    obs, sc, tol = schema.load_manifests(ROOT / "data" / "contract")
    s = _scenario(observe_events=None)
    s["checkpoints"] = [1]
    h = header(s, mapping_version=obs["mapping_version"])
    f = frames_for(2, {"flow.mode": "title"})
    f[1]["frame"] = 1  # 重复帧
    errs = schema.validate_stream(h, f, s, obs, obs_fields=["flow.mode"], obs_events=[])
    assert errs


def test_unknown_state_field_and_undeclared_event_are_ignored():
    obs, sc, tol = schema.load_manifests(ROOT / "data" / "contract")
    s = _scenario()
    h = header(s, mapping_version=obs["mapping_version"])
    f = frames_for(
        2,
        {"flow.mode": "title", "player.position_x": 99},
        {1: [{"type": "sfx_triggered", "data": {"channel": 1}}]},
    )
    assert (
        schema.validate_stream(
            h, f, s, obs, obs_fields=["flow.mode"], obs_events=["game_mode_changed"]
        )
        == []
    )
    out = compare.compare_streams(h, f, h, f, s, obs, tol)
    assert out.result == "not_covered"  # 只有声明事件缺席；额外字段/未声明事件不参与比较


def test_compare_error_result_for_invalid_header():
    obs, sc, tol = schema.load_manifests(ROOT / "data" / "contract")
    s = _scenario()
    h = header(s, mapping_version=obs["mapping_version"])
    f = frames_for(2, {"flow.mode": "title"})
    bad = dict(h, emitter={"kind": "bogus", "tool": "x", "build": "y"})
    out = compare.compare_streams(bad, f, h, f, s, obs, tol)
    assert out.result == "error" and out.status == "error"
    assert compare.exit_code(out.result) == 2


def test_report_contains_required_fields():
    obs, sc, tol = schema.load_manifests(ROOT / "data" / "contract")
    s = _scenario()
    h = header(s, mapping_version=obs["mapping_version"])
    f = frames_for(
        2,
        {"flow.mode": "title"},
        {2: [{"type": "game_mode_changed", "data": {"mode": "game"}}]},
    )
    out = compare.compare_streams(h, f, h, f, s, obs, tol)
    rep = report.build_report(
        s["id"],
        out,
        oracle_header=h,
        impl_header=h,
        stream_shas={
            "oracle": [schema.stream_sha256(h, f)],
            "impl": [schema.stream_sha256(h, f)],
        },
        commands=[],
    )
    for key in (
        "scenario",
        "schema_version",
        "status",
        "runs",
        "checks",
        "first_divergence",
        "not_covered",
        "media",
        "commands",
    ):
        assert key in rep
    assert rep["status"] == "pass"
    assert s["id"] in report.summary_text(rep)
    json.dumps(rep, ensure_ascii=False)


def test_first_divergence_frame_is_first_mismatching_event_not_list_head():
    obs, sc, tol = schema.load_manifests(ROOT / "data" / "contract")
    s = _scenario()
    h = header(s, mapping_version=obs["mapping_version"])
    o = frames_for(
        2,
        {"flow.mode": "title"},
        {
            1: [{"type": "game_mode_changed", "data": {"mode": "title"}}],
            2: [{"type": "game_mode_changed", "data": {"mode": "title"}}],
        },
    )
    i = frames_for(
        2,
        {"flow.mode": "title"},
        {
            1: [{"type": "game_mode_changed", "data": {"mode": "title"}}],
            2: [{"type": "game_mode_changed", "data": {"mode": "game"}}],
        },
    )
    out = compare.compare_streams(h, o, h, i, s, obs, tol)
    assert out.result == "diverge"
    assert out.first_divergence["frame"] == 2


def test_first_divergence_frame_for_extra_event_uses_extra_frame():
    obs, sc, tol = schema.load_manifests(ROOT / "data" / "contract")
    s = _scenario()
    h = header(s, mapping_version=obs["mapping_version"])
    ev = [{"type": "game_mode_changed", "data": {"mode": "title"}}]
    o = frames_for(2, {"flow.mode": "title"}, {1: ev})
    i = frames_for(2, {"flow.mode": "title"}, {1: ev, 2: ev})
    out = compare.compare_streams(h, o, h, i, s, obs, tol)
    assert out.result == "diverge"
    assert out.first_divergence["frame"] == 2
    assert out.first_divergence["category"] == "event_mismatch"


def test_event_order_reversal_reason_is_exact():
    ok, reason = compare._match_event_pairs(
        [(1, {"mode": "a"}), (2, {"mode": "b"})],
        [(2, {"mode": "a"}), (1, {"mode": "b"})],
        3,
    )
    assert not ok
    assert reason == "order_reversed"


def test_error_report_contains_errors_field():
    obs, sc, tol = schema.load_manifests(ROOT / "data" / "contract")
    s = _scenario()
    h = header(s, mapping_version=obs["mapping_version"])
    f = frames_for(2, {"flow.mode": "title"})
    out = compare.compare_streams(dict(h, profile="bogus"), f, h, f, s, obs, tol)
    assert out.result == "error" and out.errors
    rep = report.build_report(s["id"], out, oracle_header=h, impl_header=h, commands=[])
    assert rep["status"] == "error" and rep["errors"]


def test_frame_compare_matches_whole_range():
    obs, sc, tol = schema.load_manifests(ROOT / "data" / "contract")
    s = _scenario(observe_events=[])
    s["checkpoints"] = []
    s["input"]["end_frame"] = 4
    s["frame_compare"] = {"from_frame": 1, "to_frame": 3}
    h = header(s, mapping_version=obs["mapping_version"])
    f = frames_for(4, {"flow.mode": "title"})
    out = compare.compare_streams(h, f, h, f, s, obs, tol)
    assert out.result == "match" and out.status == "pass"
    check = next(c for c in out.checks if c.get("kind") == "frame_fields")
    assert check["status"] == "match"
    assert check["frames"] == 3 and check["run_count"] == 0


def test_frame_compare_reports_runs_and_first_divergence():
    obs, sc, tol = schema.load_manifests(ROOT / "data" / "contract")
    s = _scenario(observe_events=[])
    s["checkpoints"] = []
    s["input"]["end_frame"] = 4
    s["frame_compare"] = {"from_frame": 1, "to_frame": 4}
    h = header(s, mapping_version=obs["mapping_version"])
    o = frames_for(4, {"flow.mode": "title"})
    i = frames_for(4, {"flow.mode": "title"})
    i[1]["state"]["flow.mode"] = "game"
    i[2]["state"]["flow.mode"] = "game"
    out = compare.compare_streams(h, o, h, i, s, obs, tol)
    assert out.result == "diverge"
    check = next(c for c in out.checks if c.get("kind") == "frame_fields")
    assert check["status"] == "diverge" and check["run_count"] == 1
    assert check["runs"] == [
        {"from_frame": 2, "to_frame": 3, "fields": ["flow.mode"]}
    ]
    assert out.first_divergence["frame"] == 2
    assert out.first_divergence["field"] == "flow.mode"
    assert out.first_divergence["frame_compare"] is True


def test_frame_compare_shift_absorbs_explicit_phase():
    obs, sc, tol = schema.load_manifests(ROOT / "data" / "contract")
    s = _scenario(observe_events=[])
    s["checkpoints"] = []
    s["input"]["end_frame"] = 4
    s["frame_compare"] = {"from_frame": 1, "to_frame": 3, "shift": 1}
    h = header(s, mapping_version=obs["mapping_version"])
    o = frames_for(4, {"flow.mode": "title"})
    i = frames_for(4, {"flow.mode": "title"})
    i[0]["state"]["flow.mode"] = "game"  # 帧 1 不参与比较（被 shift 跳过）
    out = compare.compare_streams(h, o, h, i, s, obs, tol)
    check = next(c for c in out.checks if c.get("kind") == "frame_fields")
    assert out.result == "match"
    assert check["status"] == "match" and check["shift"] == 1


def test_frame_compare_missing_field_is_not_covered():
    obs, sc, tol = schema.load_manifests(ROOT / "data" / "contract")
    s = _scenario(observe_events=[])
    s["checkpoints"] = []
    s["input"]["end_frame"] = 4
    s["frame_compare"] = {"from_frame": 1, "to_frame": 2}
    h = header(s, mapping_version=obs["mapping_version"])
    f = frames_for(4, {})
    out = compare.compare_streams(h, f, h, f, s, obs, tol)
    assert out.result == "not_covered"
    check = next(c for c in out.checks if c.get("kind") == "frame_fields")
    assert check["status"] == "not_covered"
    missing = [n for n in out.not_covered if n.get("field") == "flow.mode"]
    assert len(missing) == 1


def _phase_scenario(fields, *, frames_tol=1, reason="known-gap 7"):
    s = _scenario(observe_events=[])
    s["observe_fields"] = fields
    s["checkpoints"] = []
    s["input"]["end_frame"] = 6
    s["frame_compare"] = {
        "from_frame": 2,
        "to_frame": 5,
        "phase_tolerance": {
            "frames": frames_tol,
            "fields": fields,
            "reason": reason,
        },
    }
    return s


def _states(n, **by_field):
    out = []
    for i in range(1, n + 1):
        out.append({fid: vals[i - 1] for fid, vals in by_field.items()})
    return out


def _streams(scenario, ostates, istates):
    obs, sc, tol = schema.load_manifests(ROOT / "data" / "contract")
    h = header(scenario, mapping_version=obs["mapping_version"])
    of = [
        {"kind": "frame", "frame": i, "state": st, "events": []}
        for i, st in enumerate(ostates, 1)
    ]
    inf = [
        {"kind": "frame", "frame": i, "state": st, "events": []}
        for i, st in enumerate(istates, 1)
    ]
    return obs, tol, h, of, inf


def test_phase_tolerance_declared_field_offset_matches_functionally():
    s = _phase_scenario(["flow.mode"])
    s["frame_compare"]["from_frame"] = 1
    s["frame_compare"]["to_frame"] = 4
    s["input"]["end_frame"] = 5
    o = _states(5, **{"flow.mode": ["title", "game", "game", "game", "game"]})
    i = _states(5, **{"flow.mode": ["title", "title", "game", "game", "game"]})
    obs, tol, h, of, inf = _streams(s, o, i)
    out = compare.compare_streams(h, of, h, inf, s, obs, tol)
    assert out.result == "diverge" and out.functional_result == "match"
    check = next(c for c in out.checks if c.get("kind") == "frame_fields")
    assert check["functional"]["status"] == "match"
    assert check["functional"]["offset"] == 1
    assert check["functional"]["fields"] == {"flow.mode": {"status": "match"}}
    assert out.first_divergence["field"] == "flow.mode"


def test_phase_tolerance_fields_need_different_offsets_is_functional_diverge():
    s = _phase_scenario(["flow.mode", "player.health"])
    o = _states(
        6,
        **{
            "flow.mode": ["a", "b", "c", "c", "c", "c"],
            "player.health": [7, 8, 9, 9, 9, 9],
        },
    )
    i = _states(
        6,
        **{
            "flow.mode": ["a", "b", "b", "c", "c", "c"],
            "player.health": [8, 9, 9, 9, 9, 9],
        },
    )
    obs, tol, h, of, inf = _streams(s, o, i)
    out = compare.compare_streams(h, of, h, inf, s, obs, tol)
    assert out.result == "diverge"
    assert out.functional_result == "diverge"
    check = next(c for c in out.checks if c.get("kind") == "frame_fields")
    assert check["functional"]["status"] == "diverge"
    assert check["functional"]["offset"] is None
    assert check["functional"]["fields"]["flow.mode"]["status"] == "match"
    assert check["functional"]["fields"]["player.health"]["status"] == "match"


def test_phase_tolerance_same_field_needs_different_offset_per_frame():
    s = _phase_scenario(["flow.mode"])
    s["frame_compare"]["from_frame"] = 2
    s["frame_compare"]["to_frame"] = 3
    s["input"]["end_frame"] = 4
    o = _states(4, **{"flow.mode": ["w", "p", "q", "q"]})
    i = _states(4, **{"flow.mode": ["w", "p", "z", "q"]})
    obs, tol, h, of, inf = _streams(s, o, i)
    out = compare.compare_streams(h, of, h, inf, s, obs, tol)
    assert out.result == "diverge" and out.functional_result == "diverge"
    check = next(c for c in out.checks if c.get("kind") == "frame_fields")
    assert check["functional"]["fields"]["flow.mode"]["status"] == "diverge"


def test_phase_tolerance_undeclared_field_one_frame_diff_is_functional_diverge():
    s = _phase_scenario(["flow.mode"])
    s["observe_fields"] = ["flow.mode", "player.health"]
    o = _states(6, **{"flow.mode": ["t"] * 6, "player.health": [10] * 6})
    i = _states(6, **{"flow.mode": ["t"] * 6, "player.health": [10, 10, 11, 10, 10, 10]})
    obs, tol, h, of, inf = _streams(s, o, i)
    out = compare.compare_streams(h, of, h, inf, s, obs, tol)
    assert out.result == "diverge"
    assert out.functional_result == "diverge"
    check = next(c for c in out.checks if c.get("kind") == "frame_fields")
    # 未声明字段在 func 检查里不列入 fields（只列声明字段），但整体 functional=diverge
    assert check["functional"]["status"] == "diverge"
    assert check["functional"]["fields"] == {"flow.mode": {"status": "match"}}


def test_phase_tolerance_value_difference_is_functional_diverge():
    s = _phase_scenario(["flow.mode"])
    o = _states(6, **{"flow.mode": ["title"] * 6})
    i = _states(6, **{"flow.mode": ["title", "title", "game", "title", "title", "title"]})
    obs, tol, h, of, inf = _streams(s, o, i)
    out = compare.compare_streams(h, of, h, inf, s, obs, tol)
    assert out.result == "diverge" and out.functional_result == "diverge"
    check = next(c for c in out.checks if c.get("kind") == "frame_fields")
    assert check["functional"]["fields"]["flow.mode"]["status"] == "diverge"


def test_phase_tolerance_missing_field_is_not_covered():
    s = _phase_scenario(["flow.mode"])
    o = _states(6, **{"flow.mode": ["t"] * 6})
    i = _states(6, **{"flow.mode": ["t"] * 6})
    i[2] = {}
    obs, tol, h, of, inf = _streams(s, o, i)
    out = compare.compare_streams(h, of, h, inf, s, obs, tol)
    assert out.result == "not_covered"
    assert out.functional_result == "not_covered"
    check = next(c for c in out.checks if c.get("kind") == "frame_fields")
    assert check["functional"]["status"] == "not_covered"
    assert check["functional"]["fields"]["flow.mode"]["status"] == "not_covered"


def test_phase_tolerance_window_edge_offset_out_of_range_is_functional_diverge():
    s = _phase_scenario(["flow.mode"])
    s["frame_compare"]["from_frame"] = 2
    s["frame_compare"]["to_frame"] = 5
    s["input"]["end_frame"] = 5
    o = _states(5, **{"flow.mode": ["title", "game", "game", "game", "game"]})
    i = _states(5, **{"flow.mode": ["title", "title", "game", "game", "game"]})
    obs, tol, h, of, inf = _streams(s, o, i)
    out = compare.compare_streams(h, of, h, inf, s, obs, tol)
    # k=+1 需要 impl 帧 6（越界）→ 不能对齐；k=0 有差异
    assert out.result == "diverge"
    assert out.functional_result == "diverge"
    check = next(c for c in out.checks if c.get("kind") == "frame_fields")
    assert check["functional"]["offset"] is None


def test_functional_result_equals_strict_without_phase_declaration():
    obs, sc, tol = schema.load_manifests(ROOT / "data" / "contract")
    s = _scenario(observe_events=[])
    s["checkpoints"] = []
    s["input"]["end_frame"] = 4
    s["frame_compare"] = {"from_frame": 1, "to_frame": 3}
    h = header(s, mapping_version=obs["mapping_version"])
    f = frames_for(4, {"flow.mode": "title"})
    out = compare.compare_streams(h, f, h, f, s, obs, tol)
    assert out.result == "match" and out.functional_result == "match"
    check = next(c for c in out.checks if c.get("kind") == "frame_fields")
    assert "functional" not in check
    rep = report.build_report(s["id"], out, oracle_header=h, impl_header=h, commands=[])
    assert rep["functional_result"] == "match" and rep["result"] == "match"


def test_phase_tolerance_does_not_absorb_checkpoint_or_event_divergence():
    for kind in ("checkpoint", "event"):
        s = _phase_scenario(["flow.mode"])
        if kind == "checkpoint":
            s["checkpoints"] = [2]
        else:
            s["observe_events"] = ["game_mode_changed"]
        o = _states(6, **{"flow.mode": ["title", "game", "game", "game", "game", "game"]})
        i = _states(6, **{"flow.mode": ["title", "title", "game", "game", "game", "game"]})
        obs, tol, h, of, inf = _streams(s, o, i)
        if kind == "event":
            of[2]["events"] = [{"type": "game_mode_changed", "data": {}}]
            inf[4]["events"] = [{"type": "game_mode_changed", "data": {}}]
        out = compare.compare_streams(h, of, h, inf, s, obs, tol)
        assert out.result == "diverge", kind
        assert out.functional_result == "diverge", kind


def test_summary_text_shows_functional_result_for_relaxed_frame_compare():
    s = _phase_scenario(["flow.mode"])
    o = _states(6, **{"flow.mode": ["title", "game", "game", "game", "game", "game"]})
    i = _states(6, **{"flow.mode": ["title", "title", "game", "game", "game", "game"]})
    obs, tol, h, of, inf = _streams(s, o, i)
    out = compare.compare_streams(h, of, h, inf, s, obs, tol)
    assert out.result == "diverge" and out.functional_result == "match"
    rep = report.build_report(s["id"], out, oracle_header=h, impl_header=h, commands=[])
    assert "functional=match" in report.summary_text(rep)
