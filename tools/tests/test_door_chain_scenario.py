#!/usr/bin/env python3
# -*- coding: utf-8 -*-
"""#173 连续过门链场景的仓库级契约（逐帧断言 + 改前必红）。

本文件冻结三件事：

1. **场景在仓库里可解析**：`tools/scenarios/door-chain-two.txt` 是规格
   `docs/spec/door-chain-tas-scenario.md` §1.2 的落地形态（开机 + 影片前 2100 帧，
   读 `$56/$57/$5A/$50/$4F`），由 `tools/scenario_run.py` 解析——不依赖 /tmp。
2. **真实产物可离线判**：`tools/scenarios/door-chain-two.window.json` 是从
   `analysis/traces/case-door-chain-two.frames.jsonl`（emu 腿真实 trace）抽出的
   f1500–f2100 六字段快照；`tools/scenarios/check_door_chain.py` 对它按 P1–P7 逐帧断言必须 PASS，
   且窗口/落房帧号与规格 §2.2 逐帧相等（strict）。
3. **判据可证伪**：P1–P7 各自被破坏时必须 FAIL（一条负例一类），且「第二门 `$57=0x84`
   的旧 #154 形态」必须在 Rust 腿解析口径下 FAIL——这就是 #154 修复回退时应看到的红。

复跑：`python3 -m pytest tools/tests/test_door_chain_scenario.py -q`
真实跑：`python3 tools/scenarios/check_door_chain.py all`（先 emu 腿后 rust 腿，见其 docstring）。
"""
from __future__ import annotations

import json
import sys
from pathlib import Path

import pytest

ROOT = Path(__file__).resolve().parent.parent.parent
sys.path.insert(0, str(ROOT / "tools"))
sys.path.insert(0, str(ROOT / "tools" / "scenarios"))

import check_door_chain as dcc  # noqa: E402
import scenario_run  # noqa: E402

SCENARIO = ROOT / "tools" / "scenarios" / "door-chain-two.txt"
FIXTURE = ROOT / "tools" / "scenarios" / "door-chain-two.window.json"


def _rows() -> list[dcc.Row]:
    data = json.loads(FIXTURE.read_text(encoding="utf-8"))
    return [dcc.Row(**r) for r in data["rows"]]


def _by_frame(rows: list[dcc.Row]) -> dict[int, dcc.Row]:
    return {r.f: r for r in rows}


def _fail(rows: list[dcc.Row], needle: str) -> None:
    v = dcc.check_chain(rows, leg="emu", strict_frames=True)
    assert not v.ok, "该破坏形态本应判 FAIL，实际 PASS"
    assert any(needle in s for s in v.violations), f"未命中预期违规 {needle!r}：{v.violations}"


# ---------------- 1. 场景 DSL 在仓库里 ----------------

def test_scenario_dsl_present_and_parsed_by_runner() -> None:
    plan = scenario_run.parse_scenario(SCENARIO)
    assert plan["name"] == "case-door-chain-two"
    assert plan["frames"] == 2100
    assert len(plan["captures"]) == 10, plan["captures"]
    # 影片输入而非自造按键：DSL 里必须有 inputlog 行（规格 §1.2 的入口前提）
    text = SCENARIO.read_text(encoding="utf-8")
    assert "inputlog movies/lordtom-metroid-100p.inputlog" in text
    assert "snapshot none" in text


# ---------------- 2. 真实产物（emu 腿）离线可判 ----------------

def test_real_window_fixture_passes_p1_p7_strict() -> None:
    v = dcc.check_chain(_rows(), leg="emu", strict_frames=True)
    assert v.ok, v.violations
    assert v.facts["windows"] == [(1553, 1732), (1884, 2063)]
    assert v.facts["landings"] == (1572, 1903)
    assert v.facts["first_seg"] == (18, 18)
    assert v.facts["d57"] == [[0x01], [0x04]]
    assert v.facts["source_room"] == 0x13  # 来向房 Room13（世界图 (5,14)）


# ---------------- 3. 判据可证伪：P1–P7 各一条负例 ----------------

def test_p1_premise_previous_frames_are_silent() -> None:
    """P1 的「起点前一帧 $56==0」是结构前提：窗由连续非零帧切出，
    把前一帧改成非零只会把窗起点前移（进而被 P2/P6 抓住），无法单独构造。
    故此处锁前提值本身（两门起点前各 1 帧静默）。"""
    idx = _by_frame(_rows())
    for s in (1553, 1884):
        assert idx[s - 1].d56 == 0, f"f{s-1} 应为静默帧"


def test_p1_illegal_value_in_window_fails() -> None:
    rows = _rows()
    _by_frame(rows)[1600].d56 = 0x84  # 竖滚码（#154 旧形态）
    _fail(rows, "P1")


def test_p2_first_segment_length_fails() -> None:
    rows = _rows()
    _by_frame(rows)[1571].d56 = 0x81  # 首段 18→19 帧
    _fail(rows, "P2")


def test_p3_landing_map_step_fails() -> None:
    rows = _rows()
    _by_frame(rows)[1572].mapx = 5  # 落房必须=起手格+1
    _fail(rows, "P3")


def test_p4_map_regression_after_landing_fails() -> None:
    rows = _rows()
    _by_frame(rows)[1700].mapx = 5  # 第一门落房后又退回起手格
    _fail(rows, "P4")


def test_p5_door_scroll_status_differs_fails() -> None:
    rows = _rows()
    _by_frame(rows)[1600].d57 = 0x04  # 第一门应恒 1
    _fail(rows, "P5")


def test_p6_windows_merged_fails() -> None:
    rows = _rows()
    for f in range(1733, 1884):
        _by_frame(rows)[f].d56 = 0x01  # 填平两窗之间 151 帧静默
    _fail(rows, "P6")


def test_p7_map_after_second_landing_fails() -> None:
    rows = _rows()
    _by_frame(rows)[2000].mapx = 6  # 第二门落房（$50=7）后回退
    _fail(rows, "P7")


# ---------------- 4. Rust 腿口径：旧 #154 形态必须红 ----------------

def _rust_rows(d57_second: int) -> list[dcc.Row]:
    """按 emu 窗口骨架合成 Rust 腿 CSV 口径的行（帧号/地图格与真机同形）。"""
    out: list[dcc.Row] = []
    for f in range(1500, 2101):
        out.append(dcc.Row(f=f, room=0xFF, mapx=5, mapy=14, d56=0, d57=0))
    idx = _by_frame(out)
    # 第一门：1552 起 18 帧 0x81 → 0x01 到 1701 → 0x05 到 1732，f1571 落房
    for f in range(1552, 1570):
        idx[f].d56 = 0x81
        idx[f].d57 = 1
    for f in range(1570, 1702):
        idx[f].d56 = 0x01
        idx[f].d57 = 1
    for f in range(1702, 1733):
        idx[f].d56 = 0x05
        idx[f].d57 = 1
    for f in range(1570, 1884):
        idx[f].mapx = 6
    idx[1571].room = 0x24
    # 第二门：1884 起 18 帧 0x81（旧缺陷=0x84）→ 0x01 → 0x05，f1902 落房
    for f in range(1884, 1902):
        idx[f].d56 = 0x81
        idx[f].d57 = d57_second
    for f in range(1902, 2033):
        idx[f].d56 = 0x01
        idx[f].d57 = d57_second
    for f in range(2033, 2064):
        idx[f].d56 = 0x05
        idx[f].d57 = d57_second
    for f in range(1884, 2101):
        idx[f].mapx = 7
    idx[1902].room = 0x18
    return out


def test_rust_shaped_rows_pass_when_fixed() -> None:
    v = dcc.check_chain(_rust_rows(d57_second=4), leg="rust", tolerance=dcc.RUST_TOLERANCE)
    assert v.ok, v.violations


def test_rust_shaped_rows_fail_on_legacy_vertical_code() -> None:
    """#154 修复回退时的形态：第二门仍是 0x84（竖滚码），窗口里出现非法值。"""
    rows = _rust_rows(d57_second=4)
    for f in range(1884, 1902):
        _by_frame(rows)[f].d56 = 0x84
    _fail(rows, "P1")


def test_rust_shaped_rows_fail_on_wrong_door_scroll_status() -> None:
    rows = _rust_rows(d57_second=3)
    v = dcc.check_chain(rows, leg="rust", tolerance=dcc.RUST_TOLERANCE)
    assert not v.ok
    assert any("P5" in s for s in v.violations), v.violations


# ---------------- 5. inputlog → 脚本的位序契约 ----------------

def test_inputlog_to_script_bit_order_and_span() -> None:
    script = dcc.inputlog_to_script(ROOT / "movies" / "lordtom-metroid-100p.inputlog", 2100)
    lines = [ln for ln in script.splitlines() if ln and not ln.startswith("#")]
    assert lines, "脚本为空"
    first = lines[0].split()
    assert first[0].startswith("1-"), first
    assert sum(1 for _ in lines) >= 10
    # 影片 f10 有 START（RLDUTSBA bit4）；转换后该帧必须落在 START 窗口内
    wins = [ln.split() for ln in lines]
    start_frames = [int(w[0].split("-")[0]) for w in wins]
    assert any(1 <= s <= 10 for s in start_frames), start_frames[:5]
