#!/usr/bin/env python3
"""#446 执行轴对齐单测（不依赖真实 ROM/产物）。"""
from __future__ import annotations

import json
import subprocess
import sys
from pathlib import Path

TOOL = Path(__file__).resolve().parents[1] / "tas_exec_align.py"


def write_jsonl(path: Path, rows: list[dict]) -> Path:
    path.write_text("\n".join(json.dumps(r) for r in rows) + "\n", encoding="utf-8")
    return path


def run(tmp_path: Path, emu_rows: list[dict], rust_rows: list[dict], *extra: str):
    emu = write_jsonl(tmp_path / "emu.jsonl", emu_rows)
    rust = write_jsonl(tmp_path / "rust.jsonl", rust_rows)
    p = subprocess.run(
        [sys.executable, str(TOOL), "--emu", str(emu), "--rust", str(rust), *extra],
        capture_output=True, text=True,
    )
    rep = json.loads(p.stdout) if p.stdout.strip() else {}
    return p.returncode, rep, p.stderr


def vec(f: int, area=0, y=0, x=0, sx=0, mr=3, room=0) -> dict:
    return {"f": f, "area": area, "y": y, "x": x, "sx": sx, "mr": mr, "room": room}


def test_identical(tmp_path):
    rows = [vec(1), vec(2, y=8), vec(3, y=16)]
    rc, rep, _ = run(tmp_path, rows, rows)
    assert rc == 0, rep
    assert rep["verdict"] == "identical"
    assert rep["lag_events"] == 0
    assert rep["locator_only"] is True


def test_lag_only(tmp_path):
    emu = [vec(1), vec(2, y=8), vec(3, y=8), vec(4, y=16)]  # f3 是 lag（重复）
    rust = [vec(1), vec(2, y=8), vec(4, y=16)]
    rc, rep, _ = run(tmp_path, emu, rust, "--max-lag-fraction", "0.5")
    assert rc == 3, rep
    assert rep["verdict"] == "lag_only"
    assert rep["lag_events"] == 1
    assert rep["lag_frames"] == [3]


def test_divergent_first_unmatched(tmp_path):
    emu = [vec(1), vec(2, y=8), vec(3, y=16)]
    rust = [vec(1), vec(2, y=8), vec(3, y=17)]
    rc, rep, _ = run(tmp_path, emu, rust)
    assert rc == 1, rep
    assert rep["verdict"] == "divergent"
    assert rep["first_unmatched"]["emu_frame"] == 3
    assert rep["first_unmatched"]["diff"] == [{"field": "y", "emu": 16, "rust": 17}]


def test_truncated(tmp_path):
    emu = [vec(f, y=f * 8) for f in range(1, 21)]
    rust = [vec(1), vec(2, y=8), vec(3, y=16)]
    rc, rep, _ = run(tmp_path, emu, rust)
    assert rc == 1, rep
    assert rep["verdict"] == "truncated"
    assert rep["truncated_extra"] == 17


def test_lag_over_budget(tmp_path):
    emu = [vec(1)]
    for f in range(2, 30):
        emu.append(vec(f, y=8))
    rust = [vec(1)]
    rc, rep, _ = run(tmp_path, emu, rust, "--max-lag-fraction", "0.05")
    assert rc == 1, rep
    assert rep["verdict"] in {"truncated", "lag_over_budget"}


def test_page_hex_input(tmp_path):
    # zp: $74=area, $FC/FC=scrollX, $1E=MR, $5A=room；iram: $030D=y, $030E=x
    def page_row(f: int, area=1, y=2, x=3, sx=4, mr=3, room=5) -> dict:
        zp = bytearray(256)
        zp[0x74], zp[0xFC], zp[0xFD], zp[0x1E], zp[0x5A] = area, sx & 0xFF, (sx >> 8) & 0xFF, mr, room
        iram = bytearray(0x100)
        iram[0x0D], iram[0x0E] = y, x
        return {"f": f, "w": {"zp": bytes(zp).hex(), "iram": bytes(iram).hex()}}

    emu = [page_row(1), page_row(2)]
    rust = [page_row(1), page_row(2)]
    rc, rep, _ = run(tmp_path, emu, rust)
    assert rc == 0, (rc, rep)
    assert rep["verdict"] == "identical"


def test_segments_report(tmp_path):
    emu = [vec(1, mr=8), vec(2, mr=8), vec(3, y=8), vec(4, y=8), vec(5, area=1, y=8)]
    rust = [vec(1, mr=8), vec(2, mr=8), vec(3, y=8), vec(4, y=8), vec(5, area=1, y=8)]
    rc, rep, _ = run(tmp_path, emu, rust, "--segments")
    assert rc == 0
    stages = [s["stage"] for s in rep["segments"]]
    assert stages[0] == "load"
    assert "not_ready" in stages and "move" in stages and "spawn" in stages
