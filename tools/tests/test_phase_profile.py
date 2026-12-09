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


# ---- #475 crawler_move_gate_phase：逐帧谓词（只吸收 x 差、需收敛证据） ----

def _pred_rule(a=1, b=6, **kw):
    r = {"category": "crawler_move_gate_phase", "type": "predicate",
         "evidence": "#475 裁定甲+", "window": {"start": a, "end": b},
         "slots": [4, 5], "field_offset": 1, "max_delta": 2, "x_limit": 200,
         "type_value": 5, "status_value": 2, "require_convergence": True}
    r.update(kw)
    return r


def _page(vals=None):
    b = bytearray(256)
    for off, v in (vals or {}).items():
        b[off] = v
    return bytes(b)


def _extras(slot4_type=5, slot5_type=5):
    e = bytearray(256)
    e[4 * 16 + 0x0E] = slot4_type
    e[5 * 16 + 0x0E] = slot5_type
    e[4 * 16] = 2
    e[5 * 16] = 2
    return bytes(e)


def _with_extras(frames, extras):
    return {f: {**v, "extras": extras} for f, v in frames.items()}


def _prof(tmp_path, rules):
    return {"name": "t", "path": "x", "rules": rules}


def test_predicate_absorbs_x_phase_until_non_x(tmp_path):
    ex = _extras()
    emu = {1: {"range": _page({0x41: 100})}, 2: {"range": _page({0x41: 101})},
           3: {"range": _page({0x41: 100, 0x51: 96})}, 4: {"range": _page({0x41: 200, 0x05: 0})},
           5: {"range": _page({0x41: 100})}}
    rust = {1: {"range": _page({0x41: 101})}, 2: {"range": _page({0x41: 101})},
            3: {"range": _page({0x41: 102, 0x51: 98})}, 4: {"range": _page({0x41: 198, 0x05: 0x40})},
            5: {"range": _page({0x41: 100})}}
    out = t.compare(emu, _with_extras(rust, ex), 0x400, 5,
                    profile=_prof(tmp_path, [_pred_rule(1, 6)]))
    assert out["first_divergence"]["frame"] == 4
    assert out["suppressed_frames"] == [1, 3]


def test_predicate_rejects_non_crawler_slot(tmp_path):
    emu = {1: {"range": _page({0x41: 100})}, 2: {"range": _page({0x41: 101})}}
    rust = {1: {"range": _page({0x41: 101})}, 2: {"range": _page({0x41: 101})}}
    out = t.compare(emu, _with_extras(rust, _extras(slot4_type=4)), 0x400, 2,
                    profile=_prof(tmp_path, [_pred_rule(1, 3)]))
    assert out["first_divergence"]["frame"] == 1
    assert out["suppressed_frames"] == []


def test_predicate_rejects_dx_over_max_delta(tmp_path):
    emu = {1: {"range": _page({0x41: 100})}, 2: {"range": _page({0x41: 101})}}
    rust = {1: {"range": _page({0x41: 103})}, 2: {"range": _page({0x41: 101})}}
    out = t.compare(emu, _with_extras(rust, _extras()), 0x400, 2,
                    profile=_prof(tmp_path, [_pred_rule(1, 3)]))
    assert out["first_divergence"]["frame"] == 1


def test_predicate_requires_convergence(tmp_path):
    emu = {1: {"range": _page({0x41: 100})}, 2: {"range": _page({0x41: 101})},
           3: {"range": _page({0x41: 102})}}
    rust = {1: {"range": _page({0x41: 101})}, 2: {"range": _page({0x41: 103})},
            3: {"range": _page({0x41: 105})}}
    out = t.compare(emu, _with_extras(rust, _extras()), 0x400, 3,
                    profile=_prof(tmp_path, [_pred_rule(1, 4)]))
    assert out["first_divergence"]["frame"] == 1
    assert out["suppressed_frames"] == []


def test_predicate_rule_validation_rejects_wide_delta(tmp_path):
    with pytest.raises(t.ProfileError):
        t.load_phase_profile(_profile(tmp_path, [_pred_rule(1, 3, max_delta=3)]))
