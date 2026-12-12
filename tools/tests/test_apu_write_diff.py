"""apu_write_diff 单测：解析两种输入 + 比较判据（同帧序列/首差/APU 范围过滤）。"""
import json
import subprocess
import sys
from pathlib import Path

REPO = Path(__file__).resolve().parents[2]
TOOL = REPO / "tools" / "apu_write_diff.py"
sys.path.insert(0, str(REPO / "tools"))

import apu_write_diff as awd  # noqa: E402


def _write(tmp_path, name, text):
    p = tmp_path / name
    p.write_text(text, encoding="utf-8")
    return p


def test_parse_fceux_only_apu(tmp_path):
    p = _write(tmp_path, "a.tsv", "1 4015 15\n1 4000 64\n2 4004 64\n2 0000 99\n")
    got = awd.parse_fceux(p)
    assert got[1] == [(0x4000, 64)]
    assert got[2] == [(0x4004, 64)]


def test_parse_rust_skips_bad_entries(tmp_path):
    p = _write(
        tmp_path,
        "r.jsonl",
        "\n".join(
            [
                json.dumps({"frame": 1, "writes": [["0x4000", 64], ["bogus", 1]]}),
                json.dumps({"frame": 2, "writes": [["0x4004", 52], ["0x4008", 255]]}),
            ]
        ),
    )
    got = awd.parse_rust(p)
    assert got[1] == [(0x4000, 64)]
    assert got[2] == [(0x4004, 52), (0x4008, 255)]


def test_compare_first_divergence_and_identical_count(tmp_path):
    emu = {1: [(0x4000, 64)], 2: [(0x4004, 64)], 3: [(0x4008, 255)]}
    rust = {1: [(0x4000, 64)], 2: [(0x4004, 64)], 3: [(0x4008, 0)]}
    rep = awd.compare(emu, rust, 1, 3)
    assert rep["compared_frames"] == 3
    assert rep["identical_frames"] == 2
    assert rep["first_divergence"]["frame"] == 3


def test_compare_identical_has_no_first_divergence():
    emu = {1: [(0x4000, 64)], 2: []}
    rust = {1: [(0x4000, 64)]}
    rep = awd.compare(emu, rust, 1, 2)
    assert rep["first_divergence"] is None
    assert rep["identical_frames"] == 2


def test_cli_exit_codes(tmp_path):
    f = _write(tmp_path, "f.tsv", "1 4000 64\n")
    r = _write(tmp_path, "r.jsonl", json.dumps({"frame": 1, "writes": [["0x4000", 64]]}) + "\n")
    ok = subprocess.run(
        [sys.executable, str(TOOL), "--fceux", str(f), "--rust", str(r)],
        capture_output=True,
        text=True,
    )
    assert ok.returncode == 0
    assert "首差：无" in ok.stdout
    bad = subprocess.run(
        [sys.executable, str(TOOL), "--fceux", str(tmp_path / "nope"), "--rust", str(r)],
        capture_output=True,
        text=True,
    )
    assert bad.returncode == 2
