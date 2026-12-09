"""#464：加载/掉帧相位吸收（suppressed_phases）与时间轴报告口径的单测。

只测纯函数 compare()/write_report()：合成两侧页面，不跑 emu/rust 腿。
判据来源：#463 §2 P1–P3（boot/FC 迭代边界整组槽位早/晚一帧，归加载-掉帧相位）。
"""
from __future__ import annotations

import json
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent.parent
sys.path.insert(0, str(ROOT / "tools"))
import tas_replay_diff as trd  # noqa: E402


def _frames(diff_frames: set[int], n: int = 20, lo: int = 0x400) -> tuple[dict, dict]:
    """合成两侧 range：diff_frames 里 $0405 不同，其余全同。"""
    emu, rust = {}, {}
    for f in range(1, n + 1):
        e = bytearray(16)
        r = bytearray(16)
        if f in diff_frames:
            e[0x05] = 0x00
            r[0x05] = 0x40
        emu[f] = {"range": bytes(e), "Joy1Status": b"\x09"}
        rust[f] = {"range": bytes(r), "Joy1Status": b"\x09"}
    return emu, rust


def test_suppressed_phases_lists_frames_and_fields_and_moves_first_divergence():
    emu, rust = _frames({5})
    rep = trd.compare(emu, rust, 0x400, 20, start=1, suppress_boot_phase=True,
                      boot_window_end=10, align="frames")
    assert rep["first_divergence"] is None, "吸收窗内唯一分歧应被移出首分歧判定"
    assert rep["suppressed_frames"] == [5]
    item = rep["suppressed_phases"][0]
    assert item["frame"] == 5
    assert item["fields"] == [{"field": "$0405", "emu": 0, "rust": 0x40}]
    assert "#463" in item["basis"]


def test_suppressed_phases_does_not_hide_later_divergence():
    emu, rust = _frames({5, 15})
    rep = trd.compare(emu, rust, 0x400, 20, start=1, suppress_boot_phase=True,
                      boot_window_end=10)
    assert rep["suppressed_frames"] == [5]
    assert rep["first_divergence"]["frame"] == 15
    assert rep["first_divergence"]["field"] == "$0405"


def test_suppression_off_keeps_default_first_divergence():
    emu, rust = _frames({5, 15})
    rep = trd.compare(emu, rust, 0x400, 20, start=1)
    assert rep["first_divergence"]["frame"] == 5
    assert rep["suppressed_phases"] == []


def test_suppression_is_deterministic():
    emu, rust = _frames({5, 15})
    a = trd.compare(emu, rust, 0x400, 20, start=1, suppress_boot_phase=True,
                    boot_window_end=10)
    b = trd.compare(emu, rust, 0x400, 20, start=1, suppress_boot_phase=True,
                    boot_window_end=10)
    assert json.dumps(a["suppressed_phases"], sort_keys=True) == \
        json.dumps(b["suppressed_phases"], sort_keys=True)


def test_write_report_marks_suppression(tmp_path):
    emu, rust = _frames({5})
    rep = trd.compare(emu, rust, 0x400, 20, start=1, suppress_boot_phase=True,
                      boot_window_end=10, align="frames")
    payload = {
        "input": {"inputlog": "x.inputlog", "frames": 20, "start": 1,
                  "range": "0400-04FF", "tag": "ens", "axis": "frames",
                  "align": "frames", "boot_prefix_offset": None,
                  "suppress_boot_phase": True},
        "compare": rep,
        "coverage": {"emu_frames": 20, "rust_frames": 20, "compared": 20,
                     "rust_missing": []},
    }
    trd.write_report(tmp_path, payload)
    md = (tmp_path / "report.md").read_text(encoding="utf-8")
    assert "加载/掉帧相位吸收清单" in md
    assert "`$0405`" in md
    assert "#463" in md
