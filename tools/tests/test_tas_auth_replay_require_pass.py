#!/usr/bin/env python3
# -*- coding: utf-8 -*-
"""tools/tests/test_tas_auth_replay_require_pass.py —— #157 replay 级 require-pass 契约。

背景（对影 seq2 复核退回）：`replay --auth-require-pass` 曾是死开关——`_auth_reports()`
调 judge 时没把 `--require-pass` 传下去（judge 对 FAIL-UNREACHED 返回 0），且 rc==3 走
`ReplayError` → main 统一 rc=2。两个缺陷任一都让「未认证跑」以 0 退出，门禁形同虚设。

契约（本文件冻结）：
1. `--auth-require-pass` 必须把 `--require-pass` 传给 judge；
2. judge 返回 3 时 `_auth_reports` 返回 3（由 `cmd_replay` 原样作为进程退出码，不折成 2）；
3. 不带该 flag 时不得传 `--require-pass`，judge 返回 3 时也返回 3（只报告不拦截）；
4. 无 `--auth-run` 时不调 judge，返回 0。
"""
from __future__ import annotations

import json
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent.parent
sys.path.insert(0, str(ROOT / "tools"))

import tas_replay_diff as tard  # noqa: E402


def _args(auth_out: Path, *, require: bool, run: str | None = "analysis/tas-100"):
    return tard.argparse.Namespace(
        manifest=str(ROOT / "tools" / "tas_authenticity_manifest.json"),
        auth_out=str(auth_out),
        auth_run=run,
        auth_require_pass=require,
    )


def test_require_pass_flag_forwarded_and_rc3_returned():
    calls: list[list[str]] = []

    def fake_judge(argv):
        calls.append(list(argv))
        return 3

    with tempfile.TemporaryDirectory() as td:
        rc = tard._auth_reports(_args(Path(td), require=True), judge_main=fake_judge)
        assert rc == 3, f"必须把 judge 的 3 原样返回（拿去做进程退出码），实际 {rc}"
        assert (Path(td) / "auth-l0.json").is_file(), "L0 报告仍须落盘"
    assert len(calls) == 1 and calls[0][0] == "judge"
    assert "--require-pass" in calls[0], f"flag 没传给 judge: {calls[0]}"


def test_without_flag_no_forward_and_still_reports_rc3():
    calls: list[list[str]] = []

    def fake_judge(argv):
        calls.append(list(argv))
        return 3

    with tempfile.TemporaryDirectory() as td:
        rc = tard._auth_reports(_args(Path(td), require=False), judge_main=fake_judge)
        assert rc == 3
    assert "--require-pass" not in calls[0], f"未给 flag 却传了下去: {calls[0]}"


def test_pass_verdict_returns_zero():
    with tempfile.TemporaryDirectory() as td:
        rc = tard._auth_reports(_args(Path(td), require=True), judge_main=lambda argv: 0)
        assert rc == 0


def test_no_auth_run_skips_judge():
    called = []
    with tempfile.TemporaryDirectory() as td:
        rc = tard._auth_reports(_args(Path(td), require=True, run=None),
                                judge_main=lambda argv: called.append(argv) or 3)
        assert rc == 0 and not called, "无 --auth-run 时不得调 judge"
        l0 = json.loads((Path(td) / "auth-l0.json").read_text(encoding="utf-8"))
        assert l0["l0"] == "PASS" and l0["auth_run"] is None


def test_unexpected_judge_rc_is_fail_loud():
    with tempfile.TemporaryDirectory() as td:
        try:
            tard._auth_reports(_args(Path(td), require=True), judge_main=lambda argv: 1)
        except tard.ReplayError as exc:
            assert "judge rc=1" in str(exc)
        else:
            raise AssertionError("judge 异常码必须 fail-loud")


if __name__ == "__main__":
    test_require_pass_flag_forwarded_and_rc3_returned()
    test_without_flag_no_forward_and_still_reports_rc3()
    test_pass_verdict_returns_zero()
    test_no_auth_run_skips_judge()
    test_unexpected_judge_rc_is_fail_loud()
    print("OK test_tas_auth_replay_require_pass（5 用例）")
