#!/usr/bin/env python3
"""#363 更新轴 fail-closed 与相位口径的单测（合成 events，不跑模拟器）。"""
import importlib.util
import json
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
spec = importlib.util.spec_from_file_location("fceux_updates", ROOT / "tools/fceux_updates.py")
fu = importlib.util.module_from_spec(spec)
sys.modules["fceux_updates"] = fu
spec.loader.exec_module(fu)


def ev(lines):
    return "\n".join(lines) + "\n"


def frame(f, joy, gm=0, mr=3, fc=0, load=0):
    return f"F {f} {gm} {mr} {fc} {joy} {load}"


def hit(name, f, joy, gm=0, mr=3, fc=0, load=0):
    return f"H {name} {f} {gm} {mr} {fc} {joy} {load}"


def write_inputlog(p, vals):
    p.write_text("\n".join(f"{v:02X}" for v in vals) + "\n", encoding="utf-8")


def test_phase_boot_and_updates(tmp_path):
    il = tmp_path / "in.inputlog"
    write_inputlog(il, [0, 0, 2, 0, 2, 2])
    lines = []
    for f, mr, joy in ((1, 8, 0), (2, 8, 0), (3, 3, 2), (4, 3, 0), (5, 3, 2), (6, 3, 2)):
        lines.append(frame(f, joy, mr=mr))
        lines += [hit("C0BC", f, joy, mr=mr), hit("C0C5", f, joy, mr=mr),
                  hit("C265", f, joy, mr=mr), hit("C265", f, joy, mr=mr)]
    data = fu.build_updates(ev(lines), il)
    assert data["updateCount"] == 4, data["updateCount"]
    assert data["bootPrelude"]["firstGameplayFrame"] == 3
    assert data["bootPreludeInputsExcluded"] == 2
    assert data["nativeToInputOffset"] == 0
    assert data["boundary"]["candidates"]["C265"]["multi_frame_count"] == 6
    assert data["updates"][0]["input"]["pressed"] == 2  # f3 2, f2 0


def test_same_frame_double_boundary_fails(tmp_path):
    il = tmp_path / "in.inputlog"
    write_inputlog(il, [0, 0, 0, 0])
    lines = [frame(i, 0) for i in range(1, 5)]
    lines += [hit("C0BC", 1, 0), hit("C0C5", 1, 0), hit("C0C5", 1, 0)]
    for f in (2, 3, 4):
        lines += [hit("C0BC", f, 0), hit("C0C5", f, 0)]
    try:
        fu.build_updates(ev(lines), il)
    except SystemExit as e:
        assert "同帧多次" in str(e)
    else:
        raise AssertionError("应 fail-closed")


def test_boundary_without_caller_fails(tmp_path):
    il = tmp_path / "in.inputlog"
    write_inputlog(il, [0, 0, 0, 0])
    lines = [frame(i, 0) for i in range(1, 5)]
    lines += [hit("C0C5", 1, 0)]  # 无 C0BC
    for f in (2, 3, 4):
        lines += [hit("C0BC", f, 0), hit("C0C5", f, 0)]
    try:
        fu.build_updates(ev(lines), il)
    except SystemExit as e:
        assert "未知 caller" in str(e)
    else:
        raise AssertionError("应 fail-closed")


def test_non_contiguous_frames_fail():
    try:
        fu.parse_events(ev([frame(1, 0), frame(3, 0)]))
    except SystemExit as e:
        assert "连续" in str(e)
    else:
        raise AssertionError("应 fail-closed")


def test_phase_ambiguous_fails(tmp_path):
    il = tmp_path / "in.inputlog"
    write_inputlog(il, [2, 2, 2, 2, 2, 2])  # 无变更边
    lines = [frame(i, 2) for i in range(1, 7)]
    for f in range(1, 7):
        lines += [hit("C0BC", f, 2), hit("C0C5", f, 2)]
    try:
        fu.build_updates(ev(lines), il)
    except SystemExit as e:
        assert "变更边不足" in str(e)
    else:
        raise AssertionError("应 fail-closed")
