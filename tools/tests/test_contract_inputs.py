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
