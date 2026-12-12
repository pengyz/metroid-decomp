"""y_compare 单测（#549）：一条命令出表、n/a 语义、退出码契约。"""

from __future__ import annotations

import json
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

import y_compare  # noqa: E402


def _emu(path: Path, frames: dict[int, dict]) -> Path:
    with path.open("w", encoding="utf-8") as fh:
        for f in sorted(frames):
            fh.write(json.dumps({"f": f, "w": frames[f]}) + "\n")
    return path


def _rust(path: Path, frames: dict[int, dict]) -> Path:
    """frames: {f: {addr: value}} → 生成 iram（0x100 起，一字节一址）。"""
    with path.open("w", encoding="utf-8") as fh:
        for f in sorted(frames):
            base = 0x100
            top = max(frames[f]) if frames[f] else 0x400
            n = top - base + 1
            buf = bytearray(n)
            for addr, val in frames[f].items():
                buf[addr - base] = val
            fh.write(json.dumps(
                {"f": f, "w": {"iram": buf.hex(), "wram": ""}}) + "\n")
    return path


def test_equal_window_returns_zero(tmp_path: Path) -> None:
    emu = _emu(tmp_path / "e.jsonl", {1: {"SamusY": 10}, 2: {"SamusY": 11}})
    rust = _rust(tmp_path / "r.jsonl",
                 {1: {0x030D: 10}, 2: {0x030D: 11}})
    assert y_compare.main(["--emu-frames", str(emu), "--rust-state", str(rust),
                           "--start", "1", "--end", "2", "--enemies", "0"]) == 0


def test_diff_window_returns_three(tmp_path: Path) -> None:
    emu = _emu(tmp_path / "e.jsonl", {1: {"SamusY": 10}, 2: {"SamusY": 11}})
    rust = _rust(tmp_path / "r.jsonl",
                 {1: {0x030D: 10}, 2: {0x030D: 9}})
    assert y_compare.main(["--emu-frames", str(emu), "--rust-state", str(rust),
                           "--start", "1", "--end", "2", "--enemies", "0"]) == 3


def test_missing_input_returns_two(tmp_path: Path) -> None:
    emu = _emu(tmp_path / "e.jsonl", {1: {"SamusY": 10}})
    assert y_compare.main(["--emu-frames", str(emu),
                           "--rust-state", str(tmp_path / "nope.jsonl")]) == 2


def test_missing_emu_watch_is_na_not_zero(tmp_path: Path) -> None:
    emu = _emu(tmp_path / "e.jsonl", {1: {"SamusY": 10}})
    rust = _rust(tmp_path / "r.jsonl", {1: {0x040D: 7}})
    rows, diffs, missing = y_compare.compare(
        y_compare.load_emu_frames(emu), y_compare.load_rust_frames(rust),
        1, 1, 1)
    assert rows[0]["Enemy0"]["emu"] == "n/a"
    assert rows[0]["Enemy0"]["rust"] == 7
    # iram 覆盖到 $040D ⇒ $030D 读 0（真实值），所以 Samus 一列算 1 处差异；
    # Enemy0 缺 emu 侧 → n/a 记 1 处缺字段，不计差异。
    assert missing >= 1 and diffs == 1


def test_rust_iram_index_is_addr_minus_0x100(tmp_path: Path) -> None:
    rust = _rust(tmp_path / "r.jsonl", {5: {0x030D: 0x74, 0x040D: 0x21}})
    frames = y_compare.load_rust_frames(rust)
    assert y_compare.rust_y(frames[5], 0x030D) == 0x74
    assert y_compare.rust_y(frames[5], 0x040D) == 0x21


def test_enemies_limit_validation(tmp_path: Path) -> None:
    emu = _emu(tmp_path / "e.jsonl", {1: {"SamusY": 1}})
    rust = _rust(tmp_path / "r.jsonl", {1: {0x030D: 1}})
    assert y_compare.main(["--emu-frames", str(emu), "--rust-state", str(rust),
                           "--enemies", "7"]) == 2
