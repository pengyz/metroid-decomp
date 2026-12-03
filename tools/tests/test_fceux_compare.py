"""fceux_compare 单测（#325）：锚点映射、相位字段忽略、lag 停拍跳过。"""

from __future__ import annotations

import json
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
TOOL = ROOT / "tools" / "fceux_compare.py"


def run(*args: str) -> subprocess.CompletedProcess:
    return subprocess.run([sys.executable, str(TOOL), *args], capture_output=True, text=True)


def page(overrides: dict[int, int] | None = None) -> bytes:
    buf = bytearray(256)
    for off, val in (overrides or {}).items():
        buf[off] = val
    return bytes(buf)


def write_emu(path: Path, frames: dict[int, bytes]) -> None:
    with path.open("w", encoding="utf-8") as fh:
        for f in sorted(frames):
            fh.write(json.dumps({"f": f, "w": {"ens": frames[f].hex()}}) + "\n")


def write_rust(path: Path, frames: dict[int, bytes], mr: dict[int, int]) -> None:
    with path.open("w", encoding="utf-8") as fh:
        for f in sorted(frames):
            zp = bytearray(256)
            zp[0x1E] = mr.get(f, 0)
            iram = bytearray(1792)
            iram[0x300:0x400] = frames[f]
            fh.write(json.dumps({"f": f, "w": {"zp": zp.hex(), "iram": iram.hex()}}) + "\n")


def write_lag(path: Path, rows: list[tuple[int, int, str, int]]) -> None:
    with path.open("w", encoding="utf-8") as fh:
        fh.write("f\tfc\tdfc\ta1a\tgm\tmr\ttd\tdnmain\tdnbody\tdnend\tstop\tkind\n")
        for f, stop, kind, mr in rows:
            fh.write(f"{f}\t0\t0\t0\t0\t{mr}\t0\t0\t0\t0\t{stop}\t{kind}\n")


def test_anchor_offset_and_alignment(tmp_path: Path) -> None:
    emu = {30: page(), 467: page(), 468: page({0x05: 0x40})}
    rust = {28: page(), 466: page(), 467: page({0x05: 0x40})}
    emu_p, rust_p = tmp_path / "emu.jsonl", tmp_path / "rust.jsonl"
    write_emu(emu_p, emu)
    write_rust(rust_p, rust, {28: 8, 466: 3, 467: 3})
    lag_p = tmp_path / "lag.tsv"
    write_lag(lag_p, [(30, 0, "run", 8), (467, 0, "run", 3), (468, 0, "run", 3)])
    proc = run(
        "--emu-frames", str(emu_p), "--rust-states", str(rust_p), "--lag-ledger", str(lag_p),
        "--start", "467", "--end", "468",
    )
    assert proc.returncode == 0, proc.stderr
    out = json.loads(proc.stdout)
    assert out["anchors"]["fceux"] == {"first_engine": 467, "samus_init": 30, "last_intro": 466}
    assert out["anchors"]["rust"]["first_engine"] == 466
    assert out["anchors"]["offset"] == 1
    assert out["groups"]["raw"]["first_divergence"]["frame"] == 467
    assert out["groups"]["anchor"]["diverged"] == 0


def test_phase_ignore_switch(tmp_path: Path) -> None:
    emu = {10: page(), 11: page({0x05: 0x40}), 12: page()}
    rust = {10: page(), 11: page(), 12: page()}
    emu_p, rust_p = tmp_path / "emu.jsonl", tmp_path / "rust.jsonl"
    write_emu(emu_p, emu)
    write_rust(rust_p, rust, {10: 8, 11: 3, 12: 3})
    lag_p = tmp_path / "lag.tsv"
    write_lag(lag_p, [(10, 0, "run", 8), (11, 0, "run", 3), (12, 0, "run", 3)])
    base = ["--emu-frames", str(emu_p), "--rust-states", str(rust_p), "--lag-ledger", str(lag_p),
            "--start", "10", "--end", "12"]
    plain = json.loads(run(*base).stdout)
    assert plain["groups"]["anchor_phase"]["diverged"] == 1
    masked = json.loads(run(*base, "--ignore-phase", "05").stdout)
    assert masked["groups"]["anchor_phase"]["diverged"] == 0


def test_lag_stop_frames_skipped(tmp_path: Path) -> None:
    emu = {10: page(), 11: page({0x05: 0x40}), 12: page()}
    rust = {9: page(), 10: page(), 11: page()}
    emu_p, rust_p = tmp_path / "emu.jsonl", tmp_path / "rust.jsonl"
    write_emu(emu_p, emu)
    write_rust(rust_p, rust, {9: 8, 10: 3, 11: 3})
    lag_p = tmp_path / "lag.tsv"
    write_lag(lag_p, [(10, 0, "run", 8), (11, 1, "idle", 3), (12, 0, "run", 3)])
    proc = run(
        "--emu-frames", str(emu_p), "--rust-states", str(rust_p), "--lag-ledger", str(lag_p),
        "--start", "10", "--end", "12",
    )
    out = json.loads(proc.stdout)
    assert out["groups"]["anchor_phase"]["diverged"] == 1
    assert out["groups"]["anchor_phase_lag"]["skipped_stop"] == 1
    assert out["groups"]["anchor_phase_lag"]["diverged"] == 0
