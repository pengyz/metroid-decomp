"""frame_inspect 单测：已知帧、零变化、越界、两种输入解析、JSON 稳定（#304）。"""
from __future__ import annotations

import json
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
TOOL = ROOT / "tools" / "frame_inspect.py"
FB = 2048


def run(*a: str) -> subprocess.CompletedProcess:
    return subprocess.run([sys.executable, str(TOOL), *a], capture_output=True, text=True)


def rf(f: int, page: dict[int, int], upper: bool = False) -> dict:
    zp = bytearray(256)
    iram = bytearray(1792)
    for a, v in page.items():
        if a < 0x100:
            zp[a] = v
        else:
            iram[a - 0x100] = v
    h = (lambda b: b.hex().upper()) if upper else (lambda b: b.hex())
    return {"f": f, "w": {"zp": h(zp), "iram": h(iram)}}


def build(tmp_path: Path, frames=470, emu_changes=None, rust_changes=None, upper=False):
    """emu_changes/rust_changes: {frame: {addr: (prev, now)}}；其余帧全 0。"""
    emu_changes = emu_changes or {}
    rust_changes = rust_changes or {}
    dump = bytearray(FB * frames)
    for f, ch in emu_changes.items():
        base = (f - 1) * FB
        for a, (_prev, now) in ch.items():
            dump[base + a] = now
    dp = tmp_path / "rams.bin"
    dp.write_bytes(bytes(dump))
    rp = tmp_path / "rust.state.jsonl"
    with rp.open("w") as fh:
        for f in range(1, frames + 1):
            page = {a: v[1] for a, v in rust_changes.get(f, {}).items()}
            fh.write(json.dumps(rf(f, page, upper)) + "\n")
    return dp, rp


ANCHOR_RUST = {0x0405: (0x00, 0x40), 0x0425: (0x00, 0x40), 0x0445: (0x00, 0x42),
               0x0455: (0x00, 0x1A)}
ANCHOR_EMU = {0x0459: (0x00, 0x01)}


def test_known_frame_467(tmp_path):
    dp, rp = build(tmp_path, emu_changes={467: ANCHOR_EMU}, rust_changes={467: ANCHOR_RUST})
    p = run("--dump", str(dp), "--rust", str(rp), "--frame", "467", "--json")
    assert p.returncode == 0, p.stderr
    rep = json.loads(p.stdout)
    addrs = {c["addr"] for c in rep["rust"]["changes"]}
    for a in ("$0405", "$0425", "$0445", "$0455"):
        assert a in addrs
    vals = {c["addr"]: c["now"] for c in rep["rust"]["changes"]}
    assert vals["$0405"] == "40" and vals["$0425"] == "40" and vals["$0445"] == "42" and vals["$0455"] == "1A"
    assert rep["diverging"]["count"] == 5
    assert [b["addr"] for b in rep["diverging"]["bytes"]] == ["$0405", "$0425", "$0445", "$0455", "$0459"]


def test_zero_change(tmp_path):
    dp, rp = build(tmp_path)
    rep = json.loads(run("--dump", str(dp), "--rust", str(rp), "--frame", "100", "--json").stdout)
    assert rep["emu"]["change_count"] == 0
    assert rep["rust"]["change_count"] == 0
    assert rep["diverging"]["count"] == 0


def test_out_of_range_and_errors(tmp_path):
    dp, rp = build(tmp_path)
    assert run("--dump", str(dp), "--rust", str(rp), "--frame", "1").returncode == 2
    assert run("--dump", str(dp), "--rust", str(rp), "--frame", "999").returncode == 2
    assert run("--dump", str(tmp_path / "nope.bin"), "--rust", str(rp), "--frame", "10").returncode == 2
    bad = tmp_path / "bad.bin"
    bad.write_bytes(b"\x00" * 100)
    assert run("--dump", str(bad), "--rust", str(rp), "--frame", "10").returncode == 2


def test_two_formats_uppercase_hex(tmp_path):
    dp, rp = build(tmp_path, emu_changes={467: ANCHOR_EMU}, rust_changes={467: ANCHOR_RUST}, upper=True)
    rep = json.loads(run("--dump", str(dp), "--rust", str(rp), "--frame", "467", "--json").stdout)
    assert rep["diverging"]["count"] == 5


def test_json_keys_stable(tmp_path):
    dp, rp = build(tmp_path, rust_changes={467: ANCHOR_RUST})
    a = json.loads(run("--dump", str(dp), "--rust", str(rp), "--frame", "467", "--json").stdout)
    b = json.loads(run("--dump", str(dp), "--rust", str(rp), "--frame", "467", "--json").stdout)
    assert list(a) == list(b)
    assert list(a["rust"]["changes"][0]) == ["addr", "prev", "now", "typed", "module", "page"]
    assert list(a["diverging"]["bytes"][0]) == ["addr", "emu", "rust", "typed", "module"]
