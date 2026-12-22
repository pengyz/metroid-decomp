from __future__ import annotations
import hashlib, json, sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "tools"))
from contract import inputs  # noqa: E402
from contract import schema  # noqa: E402


def _scenario(sc_id):
    _, sc, _ = schema.load_manifests(ROOT / "data" / "contract")
    return next(s for s in sc["scenarios"] if s["id"] == sc_id)


def test_case_sched_has_no_fixture_lines_and_pokes_are_hex(tmp_path):
    sc = _scenario("elev-norf-room-load")
    sched, pokes, frames = inputs.write_case_sched(sc, repo_root=ROOT,
                                                   data_dir=ROOT / "data" / "contract",
                                                   out_dir=tmp_path)
    text = sched.read_text(encoding="utf-8")
    assert text.startswith("name ") and "\nfixture " not in text and "capture " not in text
    assert f"frames {frames}" in text
    assert len(pokes) >= 1 and pokes[0].split(":")[0].isdigit()
    assert pokes[0].split("=")[0].endswith(":0x0320") and pokes[0].split("=")[1].isdigit()


def test_movie_sched_covers_prefix_to_end_frame(tmp_path):
    sc = {"id": "m", "input": {"kind": "movie_slice",
                               "file": "movies/eien86-6725M.inputlog",
                               "start_frame": 2, "end_frame": 20}}
    sched, sha, total, conv = inputs.write_movie_sched(
        sc, repo_root=ROOT, data_dir=ROOT / "data" / "contract", out_dir=tmp_path)
    text = sched.read_text(encoding="utf-8")
    assert total == 20 and "frames 20" in text
    joy_frames = [int(line.split()[1]) for line in text.splitlines() if line.startswith("joy ")]
    assert joy_frames and max(joy_frames) <= 20  # 不输出 end 之后的按键
    assert sha == hashlib.sha256((ROOT / "movies/eien86-6725M.inputlog").read_bytes()).hexdigest()
    assert conv == []  # inputlog 直接使用，无转换


def test_normalize_scenario_fills_omitted_case_frames(tmp_path):
    obs, sc, tol = schema.load_manifests(ROOT / "data" / "contract")
    target = next(s for s in sc["scenarios"] if s["id"] == "boot-title-start")
    target = {**target, "input": {k: v for k, v in target["input"].items()
                                  if k not in ("start_frame", "end_frame")}}
    path = inputs.normalize_scenario_for_impl(
        target, repo_root=ROOT, scenarios_path=ROOT / "data" / "contract" / "scenarios.json",
        out_dir=tmp_path)
    data = json.loads(path.read_text(encoding="utf-8"))
    got = next(s for s in data["scenarios"] if s["id"] == "boot-title-start")
    assert got["input"]["start_frame"] == 1 and got["input"]["end_frame"] == 1610


def test_s1_scenarios_generate_expected_joy_windows(tmp_path):
    import scenario_run
    obs, manifests, _ = schema.load_manifests(ROOT / "data" / "contract")
    by_id = {s["id"]: s for s in manifests["scenarios"]}
    expected = {
        "s1-title-start": 400,
        "s1-walk": 900,
        "s1-jump": 960,
        "s1-shoot": 960,
    }
    for sid, frames in expected.items():
        sc = by_id[sid]
        assert (ROOT / sc["input"]["file"]).is_file()
        sched, _pokes, got_frames = inputs.write_case_sched(
            sc, repo_root=ROOT, data_dir=ROOT / "data" / "contract", out_dir=tmp_path / sid
        )
        assert got_frames == frames
        text = sched.read_text(encoding="utf-8")
        assert f"frames {frames}" in text and "fixture " not in text
        # .sched joy 展开应与 scenario_run 单一展开器一致（位形→joy 行）。
        plan = scenario_run.parse_scenario(ROOT / sc["input"]["file"])
        joy, _joy2 = scenario_run.expand_pads(plan)
        for frame in (310, 311, 350, 351):
            assert joy.get(frame) == 0x10, (sid, frame, joy.get(frame))
            assert f"joy {frame} 10" in text, (sid, frame)
        if sid == "s1-walk":
            for frame in range(800, 811):
                assert joy.get(frame) == 0x01
                assert f"joy {frame} 01" in text
        elif sid == "s1-jump":
            for frame in (900, 901):
                assert joy.get(frame) == 0x80
                assert f"joy {frame} 80" in text
        elif sid == "s1-shoot":
            for frame in (950, 951):
                assert joy.get(frame) == 0x40
                assert f"joy {frame} 40" in text


def test_run_check_accepts_s1_scenarios_and_lists_them():
    import subprocess
    obs, manifests, _ = schema.load_manifests(ROOT / "data" / "contract")
    del obs
    ids = {s["id"] for s in manifests["scenarios"]}
    assert {"s1-title-start", "s1-walk", "s1-jump", "s1-shoot"} <= ids
    assert {
        "s2-s1-actions", "s2-s1-aim", "s2-s1-beam",
        "s2-s1-missile", "s2-s1-bombs", "s2-s1-guard",
    } <= ids
    assert {"s2-s2-scroll", "s2-s2-room-load", "s2-s2-door"} <= ids
    assert {"s4-item-pickup", "s4-drop-pickup"} <= ids
    assert {"s5-title-flow", "s5-password-flow", "s5-gameover-password"} <= ids
    assert {"s6-sfx-flow", "s6-bgm-flow"} <= ids
    res = subprocess.run(
        [sys.executable, "tools/contract/run.py", "check"],
        cwd=ROOT, capture_output=True, text=True,
    )
    assert res.returncode == 0, res.stderr
    assert "36 场景" in res.stdout
    res = subprocess.run(
        [sys.executable, "tools/contract/run.py", "list"],
        cwd=ROOT, capture_output=True, text=True,
    )
    assert res.returncode == 0
    for sid in ("s1-title-start", "s1-walk", "s1-jump", "s1-shoot",
                "s2-s2-scroll", "s2-s2-room-load", "s2-s2-door",
                "s3-enemy-activate-kill", "s3-enemy-death-drop",
                "s3-enemy-touch-damage", "s3-skree-mellow",
                "s4-item-pickup", "s4-drop-pickup",
                "s6-sfx-flow", "s6-bgm-flow"):
        assert sid in res.stdout


def test_check_kernel_provisions_rejects_legacy_only():
    sc = _scenario("boot-title-start")
    with_prov = {**sc, "provisions": [{"frame": 10, "name": "gear", "value": 1}]}
    try:
        inputs.check_kernel_provisions(with_prov, "legacy")
    except ValueError as exc:
        msg = str(exc)
        assert "boot-title-start" in msg and "provisions" in msg and "modern" in msg
    else:
        raise AssertionError("legacy 应拒绝含 provisions 的场景")
    inputs.check_kernel_provisions(with_prov, "modern")
    inputs.check_kernel_provisions(sc, "legacy")


def test_normalize_scenario_keeps_provisions(tmp_path):
    sc = _scenario("boot-title-start")
    prov = [{"frame": 5, "name": "health", "value": 300}]
    sc = {**sc, "provisions": prov}
    path = inputs.normalize_scenario_for_impl(
        sc, repo_root=ROOT,
        scenarios_path=ROOT / "data" / "contract" / "scenarios.json",
        out_dir=tmp_path,
    )
    data = json.loads(path.read_text(encoding="utf-8"))
    got = next(s for s in data["scenarios"] if s["id"] == "boot-title-start")
    assert got["provisions"] == prov

def test_movie_sched_zero_fills_frames_past_inputlog_end(tmp_path):
    """TAS 全片：end_frame 超出 inputlog 帧数时，尾部帧不报错且输入为 0（补零）。

    100% TAS `movies/lordtom-metroid-100p.inputlog` 只有 120540 帧，通关判定点
    到 122700；`write_movie_sched` 不得因越界少写 frames，也不得把尾部帧填非零输入。
    """
    inp = ROOT / "movies" / "lordtom-metroid-100p.inputlog"
    if not inp.is_file():
        import pytest
        pytest.skip("movies/lordtom-metroid-100p.inputlog 不在本地")
    sc = {"id": "t1-100p", "input": {"kind": "movie_slice",
                                     "file": "movies/lordtom-metroid-100p.inputlog",
                                     "start_frame": 1, "end_frame": 122700}}
    sched, sha, total, conv = inputs.write_movie_sched(
        sc, repo_root=ROOT, data_dir=ROOT / "data" / "contract", out_dir=tmp_path)
    text = sched.read_text(encoding="utf-8")
    assert total == 122700 and "frames 122700" in text
    frames = [int(l.split()[1]) for l in text.splitlines() if l.startswith("joy ")]
    assert frames and max(frames) == 120540  # 尾部 120541..122700 无按键行（=0）
    assert "joy 120541 " not in text and "joy 122700 " not in text
    assert sha == hashlib.sha256(inp.read_bytes()).hexdigest()
    assert conv == []
