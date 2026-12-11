"""#533：相位片段判据的纯函数测试（不依赖 FCEUX/Rust 产物）。"""
import importlib.util
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]


def _mod():
    sys.path.insert(0, str(ROOT / "tools"))
    import tas_replay_diff as m
    return m


def _rows(pairs):
    return {f: {"frame": f, "equal": False, "joy_emu": None, "joy_rust": None} for f in []} | {
        f: {"frame": f, "equal": False, "joy_emu": e, "joy_rust": r}
        for f, (e, r) in pairs.items()
    }


def test_shift_equal_events_accepted():
    m = _mod()
    emu = _rows({100: ("30", None), 101: ("40", None)})
    rust = _rows({98: (None, "30"), 99: (None, "40")})
    per = [{"frame": 100, "equal": False, "joy_emu": "30", "joy_rust": None},
           {"frame": 101, "equal": False, "joy_emu": "40", "joy_rust": None}]
    for f in (98, 99):
        per.insert(0, {"frame": f, "equal": True, "joy_emu": "30" if f == 98 else "40",
                       "joy_rust": "30" if f == 98 else "40"})
    runs = m._phase_fragment_runs(per, emu, rust)
    assert runs and runs[0]["shift"] == 2


def test_event_lost_rejected():
    m = _mod()
    emu = _rows({100: ("30", None), 101: ("40", None)})
    rust = _rows({98: (None, "99"), 99: (None, "40")})
    per = [{"frame": 98, "equal": True, "joy_emu": "30", "joy_rust": "99"},
           {"frame": 99, "equal": True, "joy_emu": "40", "joy_rust": "40"},
           {"frame": 100, "equal": False, "joy_emu": "30", "joy_rust": None},
           {"frame": 101, "equal": False, "joy_emu": "40", "joy_rust": None}]
    assert m._phase_fragment_runs(per, emu, rust) == []


def test_disjoint_runs_split():
    m = _mod()
    emu = _rows({})
    rust = _rows({})
    per = [{"frame": 10, "equal": False}, {"frame": 12, "equal": False}]
    v = m.phase_fragment_verdict([10], emu, rust)
    assert v["emulator_missing_frames"] == [10, 10] and not v["accepted"]
