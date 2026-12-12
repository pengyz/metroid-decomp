"""#542 T1 可玩门：判定/调度/输入解析的单元测试（合成状态行，不跑整片）。"""
import json
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import playable_gate as pg


def state_line(f, at_ending=0, ending_type=0, credits=0):
    wram = bytearray(8192)
    wram[pg.AT_ENDING - pg.WRAM_BASE] = at_ending
    wram[pg.ENDING_TYPE - pg.WRAM_BASE] = ending_type
    zp = bytearray(256)
    zp[pg.IS_CREDITS] = credits
    return json.dumps({"f": f, "rl": 0, "w": {"zp": zp.hex(), "wram": wram.hex()}})


def write(tmp_path, lines):
    p = tmp_path / "states.jsonl"
    p.write_text("\n".join(lines) + "\n", encoding="utf-8")
    return p


def test_pass_requires_ending_and_valid_type(tmp_path):
    p = write(tmp_path, [state_line(1), state_line(10, 1, 3, 1), state_line(11, 1, 3, 1)])
    r = pg.verdict_from_states(p)
    assert r["verdict"] == "PASS"
    assert r["first_ending"]["frame"] == 10
    assert r["first_ending"]["ending_type"] == 3


def test_fail_when_type_out_of_range(tmp_path):
    p = write(tmp_path, [state_line(5, 1, 9)])
    r = pg.verdict_from_states(p)
    assert r["verdict"] == "FAIL"
    assert r["bad_ending_type"]["ending_type"] == 9


def test_unreached_when_no_ending(tmp_path):
    p = write(tmp_path, [state_line(1), state_line(2)])
    r = pg.verdict_from_states(p)
    assert r["verdict"] == "UNREACHED"
    assert r["last_frame"] == 2


def test_schedule_dedupes_and_keeps_zero_input():
    text = pg.build_schedule({1: 0x08, 2: 0x08, 3: 0x00}, 5, "t")
    lines = text.splitlines()
    assert lines[0] == "name t" and lines[1] == "frames 5"
    assert lines[2:] == ["joy 1 0x08", "joy 3 0x00"]
    assert "joy 1 0x00" in pg.build_schedule({}, 3, "z").splitlines()


def test_read_inputlog_skips_comments(tmp_path):
    p = tmp_path / "x.inputlog"
    p.write_text("# header\n# frames 3\n00 00 01\n08 00 00\n", encoding="utf-8")
    assert pg.read_inputlog(p) == {1: 0, 2: 8}


def test_state_row_missing_wram_is_not_swallowed(tmp_path):
    p = tmp_path / "bad.jsonl"
    p.write_text('{"f": 1, "w": {"zp": "00"}}\n', encoding="utf-8")
    try:
        pg.verdict_from_states(p)
    except ValueError as exc:
        assert "wram" in str(exc)
    else:
        raise AssertionError("缺 wram 必须报错，不得静默 UNREACHED")
