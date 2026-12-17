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
