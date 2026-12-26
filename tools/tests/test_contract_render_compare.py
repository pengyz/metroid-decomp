from __future__ import annotations

import sys
from pathlib import Path

import numpy as np
from PIL import Image

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "tools"))
from contract import render_compare  # noqa: E402

W, H = render_compare.ROOM_WIDTH, render_compare.ROOM_HEIGHT
O_H = render_compare.ORACLE_HEIGHT

BLACK_ORACLE = (0, 0, 0)
CYAN_ORACLE = (0, 128, 136)
CYAN_MODERN = render_compare.PALETTE_MAP[CYAN_ORACLE]


def _write_pair(shots: Path, scenario: str, frame: int, *, diff: bool) -> None:
    oracle = np.zeros((O_H, W, 3), dtype=np.uint8)
    oracle[10:20, 10:20] = CYAN_ORACLE
    Image.fromarray(oracle).save(shots / f"{scenario}-f{frame}.png")
    impl = np.zeros((H, W, 3), dtype=np.uint8)
    # 上 8 行填红，证明被裁掉；可见区放与 oracle 映射后的青色块。
    impl[:8] = (255, 0, 0)
    impl[8 + 10:8 + 20, 10:20] = CYAN_MODERN
    if diff:
        impl[8 + 10:8 + 20, 10:20] = (0, 0, 0)
    (shots / f"{scenario}-f{frame}.rgb").write_bytes(impl.tobytes())


def test_render_compare_identical_diff_and_missing(tmp_path):
    shots = tmp_path / "shots"
    shots.mkdir()
    scenario = "demo"
    _write_pair(shots, scenario, 1, diff=False)
    _write_pair(shots, scenario, 2, diff=True)
    result = render_compare.compare_range(shots, scenario, 1, 3)
    assert result["frames_compared"] == 2
    assert result["identical_frames"] == 1
    assert result["differing_frames"] == 1
    assert result["missing_frames"] == [3]
    assert result["frames"][0]["diff_pixels"] == 0
    entry = result["frames"][1]
    assert entry["diff_pixels"] == 100
    assert entry["bbox"] == [10, 10, 19, 19]


def test_render_compare_rejects_unknown_oracle_color(tmp_path):
    shots = tmp_path / "shots"
    shots.mkdir()
    oracle = np.zeros((O_H, W, 3), dtype=np.uint8)
    oracle[0, 0] = (1, 2, 3)
    Image.fromarray(oracle).save(shots / "demo-f1.png")
    impl = np.zeros((H, W, 3), dtype=np.uint8)
    (shots / "demo-f1.rgb").write_bytes(impl.tobytes())
    try:
        render_compare.compare_range(shots, "demo", 1, 1)
        raise AssertionError("expected ValueError")
    except ValueError as exc:
        assert "未登记" in str(exc)


def test_render_compare_rejects_empty_or_reversed_range(tmp_path):
    shots = tmp_path / "shots"
    shots.mkdir()
    for bad in ((2, 1), (0, 1), (1, 0)):
        try:
            render_compare.compare_range(shots, "demo", *bad)
            raise AssertionError(f"expected ValueError for {bad}")
        except ValueError as exc:
            assert "帧范围非法" in str(exc)
