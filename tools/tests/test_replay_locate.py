"""replay_locate 单测：锚、全等、全分叉、越界、两跑不一致（#305）。"""
from __future__ import annotations

import json
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
TOOL = ROOT / "tools" / "replay_locate.py"
FB = 2048


def run(*a: str) -> subprocess.CompletedProcess:
    return subprocess.run([sys.executable, str(TOOL), *a], capture_output=True, text=True)


def rf(f: int, page: dict[int, int]) -> dict:
    zp = bytearray(256)
    iram = bytearray(1792)
    for a, v in page.items():
        if a < 0x100:
            zp[a] = v
        else:
            iram[a - 0x100] = v
    return {"f": f, "w": {"zp": zp.hex(), "iram": iram.hex()}}


def build(tmp_path: Path, frames=470, rust_changes=None):
    rust_changes = rust_changes or {}
    dp = tmp_path / "rams.bin"
    dp.write_bytes(b"\x00" * (FB * frames))
    rp = tmp_path / "rust.state.jsonl"
    with rp.open("w") as fh:
        for f in range(1, frames + 1):
            fh.write(json.dumps(rf(f, rust_changes.get(f, {}))) + "\n")
    return dp, rp


ANCHOR = {0x0405: 0x40, 0x0425: 0x40, 0x0445: 0x42, 0x0455: 0x1A}


def test_known_anchor_466_467(tmp_path):
    dp, rp = build(tmp_path, rust_changes={467: ANCHOR})
    p = run("--dump", str(dp), "--rust", str(rp), "--lo", "28", "--hi", "470",
            "--twice", "--json")
    assert p.returncode == 0, p.stderr
    rep = json.loads(p.stdout)
    assert rep["last_equal"] == 466
    assert rep["first_diverge"] == 467
    assert [b["addr"] for b in rep["first_diverge_bytes"]] == ["$0405", "$0425", "$0445", "$0455"]
    assert rep["deterministic"] is True


def test_all_equal(tmp_path):
    dp, rp = build(tmp_path)
    rep = json.loads(run("--dump", str(dp), "--rust", str(rp), "--lo", "1", "--hi", "470", "--json").stdout)
    assert rep["first_diverge"] is None
    assert rep["last_equal"] == 470


def test_all_diverged(tmp_path):
    dp, rp = build(tmp_path, rust_changes={f: ANCHOR for f in range(1, 471)})
    rep = json.loads(run("--dump", str(dp), "--rust", str(rp), "--lo", "1", "--hi", "470", "--json").stdout)
    assert rep["first_diverge"] == 1
    assert rep["last_equal"] is None


def test_window_out_of_range(tmp_path):
    dp, rp = build(tmp_path)
    assert run("--dump", str(dp), "--rust", str(rp), "--lo", "1", "--hi", "999").returncode == 2
    assert run("--dump", str(dp), "--rust", str(rp), "--lo", "5", "--hi", "2").returncode == 2


def test_nondeterministic_two_runs(tmp_path):
    dp, rp = build(tmp_path, rust_changes={467: ANCHOR})
    dp2 = tmp_path / "rams2.bin"
    dp2.write_bytes(b"\x00" * (FB * 470))
    rp2 = tmp_path / "rust2.state.jsonl"
    with rp2.open("w") as fh:
        for f in range(1, 471):
            fh.write(json.dumps(rf(f, {} if f != 300 else {0x0405: 0x11})) + "\n")
    p = run("--dump", str(dp), "--rust", str(rp), "--lo", "28", "--hi", "470",
            "--dump-b", str(dp2), "--rust-b", str(rp2))
    assert p.returncode == 5
    assert "确定性断言失败" in p.stderr
    assert "last_equal" in p.stderr and "first_diverge" in p.stderr


def test_non_monotonic_returns_earliest_true(tmp_path):
    """先分叉、再回全等、再分叉：first_diverge 必须是最早分叉（线性真值）。"""
    dp, rp = build(tmp_path, frames=200, rust_changes={100: ANCHOR, 150: {0x0405: 0x11}})
    rep = json.loads(run("--dump", str(dp), "--rust", str(rp), "--lo", "1", "--hi", "200",
                         "--json").stdout)
    assert rep["first_diverge"] == 100
    assert rep["last_equal"] == 99
    assert rep["monotonic"] is False
    assert rep["status"] == "non_monotonic"
    assert rep["holes_after_first_count"] == 99   # 101..149（49）+ 151..200（50）
    assert rep["holes_after_first"][:5] == [101, 102, 103, 104, 105]
    assert rep["method"] == "linear_scan"


def test_lo_inside_divergence_still_reports_real_first(tmp_path):
    """从已分叉帧起扫（lo=468 场景）：first_diverge 不能晚于 lo。"""
    dp, rp = build(tmp_path, frames=500, rust_changes={468: ANCHOR})
    rep = json.loads(run("--dump", str(dp), "--rust", str(rp), "--lo", "468", "--hi", "500",
                         "--json").stdout)
    assert rep["first_diverge"] == 468
