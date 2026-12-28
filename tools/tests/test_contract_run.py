from __future__ import annotations
import hashlib, json, sys
from pathlib import Path
ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "tools"))
from contract import schema  # noqa: E402


def _input_sha(scenario):
    data = (ROOT / scenario["input"]["file"]).read_bytes()
    return hashlib.sha256(data).hexdigest()


def _write_case_stream(path, scenario, mv, *, kind="impl"):
    import scenario_run
    n = scenario_run.parse_scenario(ROOT / scenario["input"]["file"])["frames"]
    h = {"kind": "header", "schema_version": "presentation-contract-v1",
         "scenario": scenario["id"], "profile": "fidelity",
         "emitter": {"kind": kind, "tool": "game-shell-pc" if kind == "impl" else "fceux-2.2.3",
                     "build": "test"},
         "input": {"source": "scenario_case", "file": scenario["input"]["file"],
                   "sha256": _input_sha(scenario), "start_frame": 1, "end_frame": n},
         "frames": n, "mapping_version": mv, "alignment": {"pre_roll_frames": 0}}
    frames = [{"kind": "frame", "frame": i, "state": {"flow.mode": "game"}, "events": []}
              for i in range(1, n + 1)]
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text("\n".join(schema.canonical_json(x) for x in [h, *frames]) + "\n",
                    encoding="utf-8")


def _write_stream(path, scenario, mv, *, mode="title", kind="impl"):
    path.parent.mkdir(parents=True, exist_ok=True)
    h = {"kind": "header", "schema_version": "presentation-contract-v1",
         "scenario": scenario["id"], "profile": "fidelity",
         "emitter": {"kind": kind,
                     "tool": "game-shell-pc" if kind == "impl" else "fceux-2.2.3",
                     "build": "test"},
         "input": {"source": scenario["input"]["kind"], "file": scenario["input"]["file"],
                   "sha256": _input_sha(scenario),
                   "start_frame": scenario["input"]["start_frame"],
                   "end_frame": scenario["input"]["end_frame"]},
         "frames": 2, "mapping_version": mv,
         "alignment": {"pre_roll_frames": 0}}
    frames = [{"kind": "frame", "frame": i, "state": {"flow.mode": mode}, "events": []}
              for i in (1, 2)]
    path.write_text("\n".join(schema.canonical_json(x) for x in [h, *frames]) + "\n",
                    encoding="utf-8")


def test_run_reports_determinism_failure_when_impl_stream_changes(monkeypatch, tmp_path):
    from contract import run as R, schema
    obs, _, tol = schema.load_manifests(ROOT / "data" / "contract")
    mv = obs["mapping_version"]
    sc = {"id": "t-run", "tier": "T2", "profile": "fidelity",
          "input": {"kind": "movie_slice", "file": "movies/eien86-6725M.inputlog", "start_frame": 1, "end_frame": 2},
          "observe_fields": ["flow.mode"], "observe_events": [],
          "checkpoints": [2], "tolerance_ids": []}

    def fake_oracle(scenario, obs_, out_dir, **kw):
        p = Path(out_dir) / "oracle.jsonl"
        _write_stream(p, scenario, mv, kind="oracle")
        return p

    calls = {"impl": 0}

    def fake_impl(scenario, obs_, out_dir, **kw):
        calls["impl"] += 1
        p = Path(out_dir) / "impl.jsonl"
        _write_stream(p, scenario, mv, mode=("game" if calls["impl"] == 2 else "title"))
        return p

    monkeypatch.setattr(R, "capture_oracle_for", fake_oracle)
    monkeypatch.setattr(R, "capture_impl_for", fake_impl)
    rc, rep = R.run_scenario(sc, obs, tol, runs=3, out_root=tmp_path)
    assert rc == 2 and rep["result"] == "error" and len(rep["runs"]["impl"]) == 3


def test_run_accepts_three_equal_runs(monkeypatch, tmp_path):
    from contract import run as R, schema
    obs, _, tol = schema.load_manifests(ROOT / "data" / "contract")
    mv = obs["mapping_version"]
    sc = {"id": "t-run", "tier": "T2", "profile": "fidelity",
          "input": {"kind": "movie_slice", "file": "movies/eien86-6725M.inputlog", "start_frame": 1, "end_frame": 2},
          "observe_fields": ["flow.mode"], "observe_events": [],
          "checkpoints": [2], "tolerance_ids": []}

    def fake_oracle(scenario, obs_, out_dir, **kw):
        p = Path(out_dir) / "oracle.jsonl"; _write_stream(p, scenario, mv, kind="oracle"); return p

    def fake_impl(scenario, obs_, out_dir, **kw):
        p = Path(out_dir) / "impl.jsonl"; _write_stream(p, scenario, mv); return p

    monkeypatch.setattr(R, "capture_oracle_for", fake_oracle)
    monkeypatch.setattr(R, "capture_impl_for", fake_impl)
    rc, rep = R.run_scenario(sc, obs, tol, runs=3, out_root=tmp_path)
    assert rc == 0 and rep["result"] == "match" and len(rep["runs"]["oracle"]) == 3


def test_run_scenario_passes_normalized_case_manifest(monkeypatch, tmp_path):
    from contract import run as R, schema
    obs, _, tol = schema.load_manifests(ROOT / "data" / "contract")
    sc = {"id": "t-case", "title": "t", "purpose": "t", "tier": "T2",
          "profile": "fidelity",
          "input": {"kind": "scenario_case", "file": "cases/case-fcprobe.txt"},
          "observe_fields": ["flow.mode"], "observe_events": [],
          "checkpoints": [460], "tolerance_ids": [], "media": {}, "notes": "t"}
    manifest = tmp_path / "scenarios.json"
    manifest.write_text(json.dumps({"scenarios": [sc]}), encoding="utf-8")
    seen = {}

    def fake_impl(scenario, obs_, out_dir, **kw):
        p = Path(kw["scenarios_path"])
        seen["manifest"] = p
        data = json.loads(p.read_text(encoding="utf-8"))
        got = next(s for s in data["scenarios"] if s["id"] == scenario["id"])
        assert got["input"]["start_frame"] == 1 and got["input"]["end_frame"] == 460
        out = Path(out_dir) / "impl.jsonl"
        _write_case_stream(out, got, obs_["mapping_version"], kind="impl")
        return out

    def fake_oracle(scenario, obs_, out_dir, **kw):
        out = Path(out_dir) / "oracle.jsonl"
        _write_case_stream(out, scenario, obs_["mapping_version"], kind="oracle")
        return out

    monkeypatch.setattr(R, "capture_oracle_for", fake_oracle)
    monkeypatch.setattr(R, "capture_impl_for", fake_impl)
    rc, rep = R.run_scenario(sc, obs, tol, runs=1, out_root=tmp_path,
                             scenarios_path=manifest)
    assert "manifest" in seen and rc == 0 and rep["result"] == "match"


def test_run_reports_error_when_capture_raises_systemexit(monkeypatch, tmp_path):
    from contract import run as R, schema
    obs, _, tol = schema.load_manifests(ROOT / "data" / "contract")
    mv = obs["mapping_version"]
    sc = {"id": "t-sysexit", "tier": "T2", "profile": "fidelity",
          "input": {"kind": "movie_slice", "file": "movies/eien86-6725M.inputlog", "start_frame": 1, "end_frame": 2},
          "observe_fields": ["flow.mode"], "observe_events": [],
          "checkpoints": [2], "tolerance_ids": []}

    def fake_oracle(scenario, obs_, out_dir, **kw):
        raise SystemExit("找不到 FCEUX 2.2.3（用 --fceux 指定）")

    def fake_impl(scenario, obs_, out_dir, **kw):
        p = Path(out_dir) / "impl.jsonl"
        _write_stream(p, scenario, mv)
        return p

    monkeypatch.setattr(R, "capture_oracle_for", fake_oracle)
    monkeypatch.setattr(R, "capture_impl_for", fake_impl)
    rc, rep = R.run_scenario(sc, obs, tol, runs=1, out_root=tmp_path)
    assert rc == 2 and rep["result"] == "error"
    assert any("FCEUX" in e for e in rep.get("errors", []))
    assert (tmp_path / "t-sysexit" / "report.json").is_file()


def test_capture_impl_for_modern_uses_contract_cli_and_contract_shots(monkeypatch, tmp_path):
    from contract import run as R, schema
    obs, manifests, _ = schema.load_manifests(ROOT / "data" / "contract")
    sc = next(s for s in manifests["scenarios"] if s["id"] == "s1-walk")
    seen = {}

    class _Completed:
        returncode = 0
        stderr = ""

    def fake_run(argv, cwd=None, capture_output=False, text=False, **kw):
        del cwd, capture_output, text, kw
        seen["argv"] = list(argv)
        out_path = Path(argv[argv.index("--contract-out") + 1])
        out_path.parent.mkdir(parents=True, exist_ok=True)
        out_path.write_text('{"kind":"header"}\n', encoding="utf-8")
        return _Completed()

    monkeypatch.setattr(R.subprocess, "run", fake_run)
    shots = str(tmp_path / "shots")
    path = R.capture_impl_for(
        sc, obs, tmp_path / "out",
        bin_path=ROOT / "target" / "release" / "game-contract",
        build="test", data_dir=ROOT / "data" / "contract",
        scenarios_path=ROOT / "data" / "contract" / "scenarios.json",
        kernel="modern", contract_shots=shots,
    )
    argv = seen["argv"]
    assert path.is_file()
    assert argv[0].endswith("game-contract")
    assert "--kernel" not in argv
    assert "--poke" not in argv
    assert argv[argv.index("--contract-shots") + 1] == shots
    assert "--contract-observe" in argv and "s1-walk" in argv


def test_capture_impl_for_defaults_to_legacy_without_shots(monkeypatch, tmp_path):
    from contract import run as R, schema
    obs, manifests, _ = schema.load_manifests(ROOT / "data" / "contract")
    sc = next(s for s in manifests["scenarios"] if s["id"] == "s1-title-start")
    seen = {}

    class _Completed:
        returncode = 0
        stderr = ""

    def fake_run(argv, cwd=None, capture_output=False, text=False, **kw):
        del cwd, capture_output, text, kw
        seen["argv"] = list(argv)
        out_path = Path(argv[argv.index("--contract-out") + 1])
        out_path.write_text('{"kind":"header"}\n', encoding="utf-8")
        return _Completed()

    monkeypatch.setattr(R.subprocess, "run", fake_run)
    R.capture_impl_for(
        sc, obs, tmp_path / "out",
        bin_path=tmp_path / "game-shell-pc",
        build="test", data_dir=ROOT / "data" / "contract",
        scenarios_path=ROOT / "data" / "contract" / "scenarios.json",
    )
    argv = seen["argv"]
    assert argv[argv.index("--kernel") + 1] == "legacy"
    assert "--contract-shots" not in argv


def test_run_scenario_forwards_kernel_and_contract_shots(monkeypatch, tmp_path):
    from contract import run as R, schema
    obs, _, tol = schema.load_manifests(ROOT / "data" / "contract")
    mv = obs["mapping_version"]
    sc = {"id": "t-kernel", "tier": "T2", "profile": "fidelity",
          "input": {"kind": "movie_slice", "file": "movies/eien86-6725M.inputlog", "start_frame": 1, "end_frame": 2},
          "observe_fields": ["flow.mode"], "observe_events": [],
          "checkpoints": [2], "tolerance_ids": []}
    seen = {}

    def fake_oracle(scenario, obs_, out_dir, **kw):
        p = Path(out_dir) / "oracle.jsonl"
        _write_stream(p, scenario, mv, kind="oracle")
        return p

    def fake_impl(scenario, obs_, out_dir, **kw):
        seen["kernel"] = kw.get("kernel")
        seen["contract_shots"] = kw.get("contract_shots")
        p = Path(out_dir) / "impl.jsonl"
        _write_stream(p, scenario, mv)
        return p

    monkeypatch.setattr(R, "capture_oracle_for", fake_oracle)
    monkeypatch.setattr(R, "capture_impl_for", fake_impl)
    rc, rep = R.run_scenario(
        sc, obs, tol, runs=1, out_root=tmp_path,
        kernel="modern", contract_shots=str(tmp_path / "shots"),
    )
    assert rc == 0 and rep["result"] == "match"
    assert seen == {"kernel": "modern", "contract_shots": str(tmp_path / "shots")}


def test_legacy_cli_rejects_provisions_with_rc2(tmp_path):
    import shutil, subprocess
    data = tmp_path / "data"
    data.mkdir()
    for name in ("observation_map.json", "tolerances.json"):
        shutil.copy(ROOT / "data" / "contract" / name, data / name)
    obs, manifests, _ = schema.load_manifests(ROOT / "data" / "contract")
    del obs
    target = next(s for s in manifests["scenarios"] if s["id"] == "boot-title-start")
    target = {**target, "provisions": [{"frame": 5, "name": "gear", "value": 1}]}
    (data / "scenarios.json").write_text(
        json.dumps({"schema_version": schema.SCENARIOS_VERSION, "scenarios": [target]},
                   ensure_ascii=False),
        encoding="utf-8",
    )
    for args in (
        ["capture-impl", "boot-title-start", "--kernel", "legacy",
         "--out", str(tmp_path / "impl.jsonl")],
        ["run", "boot-title-start", "--kernel", "legacy", "--runs", "1",
         "--out-root", str(tmp_path / "out")],
    ):
        res = subprocess.run(
            [sys.executable, "tools/contract/run.py", *args, "--data-dir", str(data)],
            cwd=ROOT, capture_output=True, text=True,
        )
        assert res.returncode == 2, (args, res.stdout, res.stderr)
        text = res.stdout + res.stderr
        assert "boot-title-start" in text and "provisions" in text and "modern" in text, text


def _phase_cli_setup(tmp_path):
    """写临时 data-dir + 一组 ±1 帧相位差异的 oracle/impl 流。"""
    import shutil
    data = tmp_path / "data"
    data.mkdir()
    for name in ("observation_map.json", "tolerances.json"):
        shutil.copy(ROOT / "data" / "contract" / name, data / name)
    sc = {
        "id": "t-phase", "title": "t", "purpose": "t", "tier": "T2",
        "profile": "fidelity",
        "input": {"kind": "movie_slice",
                  "file": "movies/eien86-6725M.inputlog",
                  "start_frame": 1, "end_frame": 6},
        "observe_fields": ["flow.mode"], "observe_events": [],
        "checkpoints": [], "tolerance_ids": [],
        "frame_compare": {
            "from_frame": 2, "to_frame": 5,
            "phase_tolerance": {
                "frames": 1, "fields": ["flow.mode"], "reason": "known-gap 7",
            },
        },
    }
    (data / "scenarios.json").write_text(
        json.dumps({"schema_version": schema.SCENARIOS_VERSION, "scenarios": [sc]},
                   ensure_ascii=False),
        encoding="utf-8",
    )
    mv = schema.load_manifests(ROOT / "data" / "contract")[0]["mapping_version"]
    o = ["a", "b", "c", "c", "c", "c"]
    i = ["a", "b", "b", "c", "c", "c"]  # impl 整体晚 1 帧（窗口 2..5 需 k=+1）
    streams = {}
    for kind, vals in (("oracle", o), ("impl", i)):
        h = {
            "kind": "header", "schema_version": "presentation-contract-v1",
            "scenario": sc["id"], "profile": "fidelity",
            "emitter": {"kind": kind,
                        "tool": "fceux-2.2.3" if kind == "oracle" else "game-contract",
                        "build": "test"},
            "input": {"source": "movie_slice",
                      "file": "movies/eien86-6725M.inputlog",
                      "sha256": _input_sha(sc), "start_frame": 1, "end_frame": 6},
            "frames": 6, "mapping_version": mv,
            "alignment": {"pre_roll_frames": 0},
        }
        frames = [{"kind": "frame", "frame": n, "state": {"flow.mode": v}, "events": []}
                  for n, v in enumerate(vals, 1)]
        p = tmp_path / f"{kind}.jsonl"
        p.write_text("\n".join(schema.canonical_json(x) for x in [h, *frames]) + "\n",
                     encoding="utf-8")
        streams[kind] = p
    return data, sc, streams


def test_compare_cli_functional_exit_flag(tmp_path):
    from contract import run as R
    data, sc, streams = _phase_cli_setup(tmp_path)
    report_path = tmp_path / "report.json"
    base = [
        "compare", "--scenario", sc["id"],
        "--oracle", str(streams["oracle"]), "--impl", str(streams["impl"]),
        "--report", str(report_path), "--data-dir", str(data),
    ]
    assert R.main(base) == 1  # 默认仍按 strict
    rep = json.loads(report_path.read_text(encoding="utf-8"))
    assert rep["result"] == "diverge" and rep["functional_result"] == "match"
    assert R.main([*base, "--functional-exit"]) == 0


def test_run_cli_functional_exit_flag(tmp_path):
    from contract import run as R
    data, sc, streams = _phase_cli_setup(tmp_path)
    out_root = tmp_path / "out"
    sc_dir = out_root / sc["id"]
    sc_dir.mkdir(parents=True)
    (sc_dir / "oracle.jsonl").write_text(streams["oracle"].read_text(encoding="utf-8"),
                                         encoding="utf-8")
    (sc_dir / "impl.jsonl").write_text(streams["impl"].read_text(encoding="utf-8"),
                                       encoding="utf-8")
    base = [
        "run", sc["id"], "--runs", "1", "--data-dir", str(data),
        "--out-root", str(out_root), "--skip-oracle", "--skip-impl",
    ]
    assert R.main(base) == 1
    assert R.main([*base, "--functional-exit"]) == 0


def test_compare_cli_functional_exit_error_stays_2(tmp_path):
    from contract import run as R
    data, sc, streams = _phase_cli_setup(tmp_path)
    report_path = tmp_path / "report_err.json"
    rc = R.main([
        "compare", "--scenario", sc["id"],
        "--oracle", str(tmp_path / "missing.jsonl"), "--impl", str(streams["impl"]),
        "--report", str(report_path), "--data-dir", str(data), "--functional-exit",
    ])
    assert rc == 2


def test_run_cli_functional_exit_worst_error(tmp_path):
    """run all：一个场景 --functional-exit 得 0，另一场景采集错误 rc=2，整体应取 worst=2。"""
    from contract import run as R
    data, sc, streams = _phase_cli_setup(tmp_path)
    # 追加一个没有 oracle/impl 流的场景（skip 读取不存在的文件→error）。
    # 放在 t-phase 之前、t-phase 放在最后：worst=max 得 2，而“返回最后一个场景 rc”会得 0。
    broken = dict(sc, id="t-broken")
    m = json.loads((data / "scenarios.json").read_text(encoding="utf-8"))
    m["scenarios"] = [broken, sc]
    (data / "scenarios.json").write_text(
        json.dumps(m, ensure_ascii=False), encoding="utf-8")
    out_root = tmp_path / "out"
    sc_dir = out_root / sc["id"]
    sc_dir.mkdir(parents=True)
    (sc_dir / "oracle.jsonl").write_text(streams["oracle"].read_text(encoding="utf-8"),
                                         encoding="utf-8")
    (sc_dir / "impl.jsonl").write_text(streams["impl"].read_text(encoding="utf-8"),
                                       encoding="utf-8")
    single = [
        "run", sc["id"], "--runs", "1", "--data-dir", str(data),
        "--out-root", str(out_root), "--skip-oracle", "--skip-impl",
    ]
    assert R.main([*single, "--functional-exit"]) == 0
    base = [
        "run", "all", "--runs", "1", "--data-dir", str(data),
        "--out-root", str(out_root), "--skip-oracle", "--skip-impl",
    ]
    assert R.main([*base, "--functional-exit"]) == 2
