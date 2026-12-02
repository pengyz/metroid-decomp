"""divergence_report 单测：锚、全等、错误路径、JSON 稳定（#303）。"""
from __future__ import annotations

import json
import subprocess
import sys
from pathlib import Path

import pytest

ROOT = Path(__file__).resolve().parents[2]
TOOL = ROOT / "tools" / "divergence_report.py"
FRAME_BYTES = 2048


def run(*args: str) -> subprocess.CompletedProcess:
    return subprocess.run([sys.executable, str(TOOL), *args], capture_output=True, text=True)


def make_rust_frame(f: int, page: dict[int, int]) -> dict:
    zp = bytearray(256)
    iram = bytearray(1792)
    for addr, val in page.items():
        if addr < 0x100:
            zp[addr] = val
        else:
            iram[addr - 0x100] = val
    return {"f": f, "w": {"zp": zp.hex(), "iram": iram.hex()}}


def make_inputs(tmp_path: Path, frames: int = 470, emu_page=None, rust_page=None,
                rust_frames: list[int] | None = None):
    emu_page = emu_page or {}
    rust_page = rust_page or {}
    dump = bytearray(FRAME_BYTES * frames)
    for f in range(1, frames + 1):
        page = emu_page if f == 467 else {}
        base = (f - 1) * FRAME_BYTES
        for addr, val in page.items():
            dump[base + addr] = val
    d = tmp_path / "rams.bin"
    d.write_bytes(bytes(dump))
    rf = tmp_path / "rust.state.jsonl"
    wanted = rust_frames if rust_frames is not None else list(range(1, frames + 1))
    with rf.open("w") as fh:
        for f in wanted:
            fh.write(json.dumps(make_rust_frame(f, rust_page if f == 467 else {})) + "\n")
    return d, rf


ANCHOR_EMU = {0x0405: 0x00, 0x0425: 0x00, 0x0445: 0x00, 0x0455: 0x00, 0x0459: 0x01}
ANCHOR_RUST = {0x0405: 0x40, 0x0425: 0x40, 0x0445: 0x42, 0x0455: 0x1A, 0x0459: 0x00}


def test_known_anchor_f467_five_bytes(tmp_path):
    d, rf = make_inputs(tmp_path, emu_page=ANCHOR_EMU, rust_page=ANCHOR_RUST)
    p = run("--dump", str(d), "--rust", str(rf), "--start", "28", "--frames", "440")
    assert p.returncode == 0, p.stderr
    rep = json.loads(run("--dump", str(d), "--rust", str(rf), "--start", "28",
                         "--frames", "440", "--json").stdout)
    assert rep["first"]["frame"] == 467
    assert [b["addr"] for b in rep["first"]["bytes"]] == ["$0405", "$0425", "$0445", "$0455", "$0459"]
    assert [(b["emu"], b["rust"]) for b in rep["first"]["bytes"]] == [("00", "40"), ("00", "40"), ("00", "42"), ("00", "1A"), ("01", "00")]


def test_table_mapping_and_todo(tmp_path):
    d, rf = make_inputs(tmp_path, emu_page=ANCHOR_EMU, rust_page=ANCHOR_RUST)
    table = {"fields": {"0405": {"typed": "enemy_slot0.data05", "module": "enemy", "owner": "洞渊"}}}
    tp = tmp_path / "fields.json"
    tp.write_text(json.dumps(table))
    rep = json.loads(run("--dump", str(d), "--rust", str(rf), "--start", "28", "--frames", "440",
                         "--json", "--table", str(tp)).stdout)
    got = {b["addr"]: b for b in rep["first"]["bytes"]}
    assert got["$0405"]["typed"] == "enemy_slot0.data05"
    assert got["$0405"]["module"] == "enemy"
    assert got["$0425"]["typed"] == "_todo_"


def test_zero_diff(tmp_path):
    d, rf = make_inputs(tmp_path)
    p = run("--dump", str(d), "--rust", str(rf), "--start", "28", "--frames", "400")
    assert p.returncode == 0, p.stderr
    rep = json.loads(run("--dump", str(d), "--rust", str(rf), "--start", "28",
                         "--frames", "400", "--json").stdout)
    assert rep["first"] is None


def test_error_paths(tmp_path):
    d, rf = make_inputs(tmp_path)
    bad = tmp_path / "bad.bin"
    bad.write_bytes(b"\x00" * 100)
    assert run("--dump", str(bad), "--rust", str(rf)).returncode == 2
    assert run("--dump", str(tmp_path / "nope.bin"), "--rust", str(rf)).returncode == 2
    assert run("--dump", str(d), "--rust", str(rf), "--start", "1", "--frames", "999").returncode == 2
    assert run("--dump", str(d), "--rust", str(rf), "--dump-sha", "0" * 64).returncode == 2
    # 缺帧：默认容错但列出；--require-all 必须报错
    d2, rf2 = make_inputs(tmp_path, rust_frames=[f for f in range(1, 471) if f != 400])
    rep = json.loads(run("--dump", str(d2), "--rust", str(rf2), "--start", "28",
                         "--frames", "440", "--json").stdout)
    assert 400 in rep["frames_missing"]
    assert run("--dump", str(d2), "--rust", str(rf2), "--start", "28",
               "--frames", "440", "--require-all").returncode == 2
    # rust 完全无交集 → 3
    rf3 = tmp_path / "r3.jsonl"
    rf3.write_text(json.dumps(make_rust_frame(5000, {})) + "\n")
    assert run("--dump", str(d), "--rust", str(rf3), "--start", "28", "--frames", "10").returncode == 3


def test_json_keys_stable(tmp_path):
    d, rf = make_inputs(tmp_path, emu_page=ANCHOR_EMU, rust_page=ANCHOR_RUST)
    a = json.loads(run("--dump", str(d), "--rust", str(rf), "--start", "28", "--frames", "440", "--json").stdout)
    b = json.loads(run("--dump", str(d), "--rust", str(rf), "--start", "28", "--frames", "440", "--json").stdout)
    assert list(a) == list(b)
    assert list(a["first"]["bytes"][0]) == ["addr", "emu", "rust", "typed", "module", "owner", "ref"]
    assert list(a["trend"][0]) == ["frame", "diff_count"]
