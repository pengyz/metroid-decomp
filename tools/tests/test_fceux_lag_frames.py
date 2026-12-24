"""tools/fceux_lag_frames.py 的慢迭代配对（body-lag 表生成）回归测试。

FCEUX 实测 f4535 的计数为 bc=1,c5=1：上一慢迭代 (4534,4535) 在该帧完成，
同时下一迭代也在该帧启动（完成于 f4536，bc=0,c5=1）。按单帧 `bc and not c5`
配对会漏掉 (4535,4536) → 漏记 body-lag 帧 4536（TAS 回放多走一 tick）。这里锁定
FIFO 配对的语义。
"""

from __future__ import annotations

import sys
from pathlib import Path

import pytest

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "tools"))

from fceux_lag_frames import slow_iterations  # noqa: E402


def _rows(spec: dict[int, tuple[int, int]], last: int) -> list[tuple[int, int, int]]:
    return [(f, *spec.get(f, (0, 0))) for f in range(1, last + 1)]


def test_normal_frames_are_not_slow():
    rows = _rows({1: (1, 1), 2: (1, 1), 3: (1, 1)}, 3)
    assert slow_iterations(rows) == []


def test_two_frame_slow_iteration_is_detected():
    # f1 入口（bc=1,c5=0），f2 完成（c5=1）→ 慢迭代 (1,2)
    rows = _rows({1: (1, 0), 2: (0, 1), 3: (1, 1)}, 3)
    assert slow_iterations(rows) == [{"start": 1, "complete": 2, "frames": 2}]


def test_overlapping_slow_iterations_are_paired_fifo():
    """f4534 起 A、f4535 完成 A 且启动 B、f4536 完成 B → 两条慢迭代都须出现。"""
    rows = _rows(
        {
            1: (1, 1),
            2: (1, 0),
            3: (1, 1),
            4: (0, 1),
            5: (1, 0),
            6: (0, 1),
            7: (1, 1),
        },
        7,
    )
    assert slow_iterations(rows) == [
        {"start": 2, "complete": 3, "frames": 2},
        {"start": 3, "complete": 4, "frames": 2},
        {"start": 5, "complete": 6, "frames": 2},
    ]


def test_truncated_probe_with_pending_iteration_raises():
    rows = _rows({1: (1, 0), 2: (0, 0)}, 2)
    with pytest.raises(ValueError, match="未完成"):
        slow_iterations(rows)


def test_c5_without_bc_raises():
    rows = _rows({1: (0, 1)}, 1)
    with pytest.raises(ValueError, match="无对应 bc"):
        slow_iterations(rows)
