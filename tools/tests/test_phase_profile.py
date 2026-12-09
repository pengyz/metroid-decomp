import json
import sys
from pathlib import Path

import pytest

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import tas_replay_diff as t  # noqa: E402


def _profile(tmp_path, rules, name="p"):
    p = tmp_path / f"{name}.json"
    p.write_text(json.dumps({"name": name, "rules": rules}), encoding="utf-8")
    return str(p)


def _rule(cat="boot_prefix", a=1, b=10):
    return {"category": cat, "evidence": "#463 P1", "window": {"start": a, "end": b}}


def test_load_valid_profile():
    prof = t.load_phase_profile("boot-prefix")
    assert prof["name"] == "boot-prefix"
    assert prof["rules"][0]["category"] == "boot_prefix"


def test_unknown_category_rejected(tmp_path):
    with pytest.raises(t.ProfileError):
        t.load_phase_profile(_profile(tmp_path, [_rule("mystery_phase")]))


def test_logical_phase_rejected(tmp_path):
    with pytest.raises(t.ProfileError):
        t.load_phase_profile(_profile(tmp_path, [_rule("logical_phase")]))


def test_bad_window_rejected(tmp_path):
    with pytest.raises(t.ProfileError):
        t.load_phase_profile(_profile(tmp_path, [_rule(a=10, b=3)]))


def test_missing_evidence_rejected(tmp_path):
    bad = {"category": "boot_prefix", "window": {"start": 1, "end": 2}}
    with pytest.raises(t.ProfileError):
        t.load_phase_profile(_profile(tmp_path, [bad]))


def _frames(vals):
    return {f: {"range": bytes([v])} for f, v in vals.items()}


def test_compare_profile_absorbs_window_and_first_divergence_moves():
    emu = _frames({1: 0, 2: 0, 3: 0})
    rust = _frames({1: 1, 2: 0, 3: 5})
    prof = {"name": "p", "path": "x", "rules": [_rule(a=1, b=3)]}
    out = t.compare(emu, rust, 0, 3, profile=prof)
    assert out["first_divergence"] is None
    assert out["suppressed_frames"] == [1, 3]
    assert out["profile"]["name"] == "p"


def test_compare_default_has_no_effective_or_profile():
    emu = _frames({1: 0})
    rust = _frames({1: 1})
    out = t.compare(emu, rust, 0, 1)
    assert "profile" not in out  # 默认报告与改动前逐字节一致（不带 profile 字段）
    assert "effective" not in out
    assert out["first_divergence"]["frame"] == 1
