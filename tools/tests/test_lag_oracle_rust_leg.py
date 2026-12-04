"""#204：TAS rust 腿的 `--lag-oracle` 只显式传参时转发；默认命令行与改前逐字节一致。"""
from __future__ import annotations

import subprocess

import pytest
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent.parent
sys.path.insert(0, str(ROOT / "tools"))
import tas_replay_diff as trd  # noqa: E402


class _Rec:
    def __init__(self):
        self.cmds = []

    def __call__(self, cmd, **kwargs):
        self.cmds.append(list(cmd))

        class R:
            returncode = 0
            stdout = ""
            stderr = ""
        return R()


def _run(tmp_path: Path, lag: str | None):
    rec = _Rec()
    orig = trd.subprocess.run
    trd.subprocess.run = rec
    try:
        trd.run_rust(tmp_path / "sched.txt", tmp_path / "shots",
                     tmp_path / "state.jsonl", lag)
    finally:
        trd.subprocess.run = orig
    assert len(rec.cmds) == 1
    return rec.cmds[0]


def test_default_rust_leg_cmd_unchanged(tmp_path: Path):
    cmd = _run(tmp_path, None)
    assert cmd == ["cargo", "run", "-q", "-p", "game-oracle", "--bin",
                   "rust_screenshot", "--",
                   "--schedule", str(tmp_path / "sched.txt"),
                   "--out", str(tmp_path / "shots"),
                   "--state-out", str(tmp_path / "state.jsonl")]
    assert "--lag-oracle" not in cmd


def test_lag_oracle_forwarded_only_when_given(tmp_path: Path):
    sidecar = tmp_path / "lag-frames.json"
    cmd = _run(tmp_path, str(sidecar))
    assert cmd[-2:] == ["--lag-oracle", str(sidecar)]


def test_parser_accepts_lag_oracle():
    p = trd.build_parser()
    args = p.parse_args(["replay", "--inputlog", "m.inputlog", "--frames", "10",
                         "--out", "o", "--lag-oracle", "t.json"])
    assert args.lag_oracle == "t.json"
    args2 = p.parse_args(["replay", "--inputlog", "m.inputlog", "--frames", "10", "--out", "o"])
    assert args2.lag_oracle is None


def _sidecar(tmp_path: Path, movie_sha: str, frames=(3, 7, 1861)):
    import json as _json
    p = tmp_path / "lag.json"
    p.write_text(_json.dumps({
        "rule": "hf frame has zero exec at C0D3 and >0 at C0C9; tick_frame=hf+1",
        "movie_sha256": movie_sha,
        "trace_sha256": "b" * 64,
        "lag_frames": list(frames),
    }), encoding="utf-8")
    return p


def _inputlog(tmp_path: Path) -> Path:
    make = tmp_path / "movie.inputlog"
    make.write_text("# test\n00\n01\n", encoding="utf-8")
    return make


def test_verify_sidecar_accepts_matching_movie(tmp_path: Path):
    mov = _inputlog(tmp_path)
    sc = _sidecar(tmp_path, trd.sha256_file(mov))
    trd.verify_lag_oracle_sidecar(str(sc), mov)  # 不抛


def test_verify_sidecar_rejects_sha_mismatch(tmp_path: Path):
    mov = _inputlog(tmp_path)
    sc = _sidecar(tmp_path, "a" * 64)
    with pytest.raises(trd.ReplayError):
        trd.verify_lag_oracle_sidecar(str(sc), mov)


def test_verify_sidecar_rejects_missing_and_bad_frames(tmp_path: Path):
    mov = _inputlog(tmp_path)
    with pytest.raises(trd.ReplayError):
        trd.verify_lag_oracle_sidecar(str(tmp_path / "nope.json"), mov)
    sc = _sidecar(tmp_path, trd.sha256_file(mov), frames=(7, 3))
    with pytest.raises(trd.ReplayError):
        trd.verify_lag_oracle_sidecar(str(sc), mov)
