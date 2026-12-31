#!/usr/bin/env python3
"""表现层契约测试台统一 CLI（此阶段实现 check / list）。"""
from __future__ import annotations

import argparse
import json
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
TOOLS_DIR = Path(__file__).resolve().parents[1]
if str(TOOLS_DIR) not in sys.path:
    sys.path.insert(0, str(TOOLS_DIR))

from contract import compare, inputs, report, schema  # noqa: E402


def _resolve_data_dir(text: str | None) -> Path:
    if text is None:
        return schema.DEFAULT_DATA_DIR
    path = Path(text)
    return path if path.is_absolute() else ROOT / path


def _load_and_validate(data_dir: Path, *, require_registry: bool) -> tuple[dict, dict, dict, list[str]]:
    try:
        obs, scenarios, tolerances = schema.load_manifests(data_dir)
    except FileNotFoundError as e:
        return {}, {}, {}, [f"缺少清单文件: {e.filename}"]
    except Exception as e:  # noqa: BLE001
        return {}, {}, {}, [f"清单读取失败: {e}"]
    rules: set[str] | None = None
    detectors: set[str] | None = None
    errs: list[str] = []
    if require_registry:
        try:
            from contract import oracle_adapter

            rules = set(oracle_adapter.REGISTERED_RULES)
            detectors = set(oracle_adapter.REGISTERED_DETECTORS)
        except (ImportError, AttributeError) as e:
            errs.append(f"缺少 oracle_adapter 注册表: {e}")
    if not errs:
        errs = schema.validate_manifests(
            obs,
            scenarios,
            tolerances,
            data_dir=data_dir,
            repo_root=ROOT,
            registered_rules=rules,
            registered_detectors=detectors,
        )
    return obs, scenarios, tolerances, errs


def cmd_check(args: argparse.Namespace) -> int:
    data_dir = _resolve_data_dir(args.data_dir)
    obs, scenarios, tolerances, errs = _load_and_validate(data_dir, require_registry=True)
    if errs:
        for e in errs:
            print(e, file=sys.stderr)
        return 2
    print(
        f"契约清单检查通过：{len(obs['fields'])} 字段、{len(obs['events'])} 事件、"
        f"{len(scenarios['scenarios'])} 场景、{len(tolerances['tolerances'])} 容差；"
        f"mapping_version={obs['mapping_version']}"
    )
    return 0


def cmd_list(args: argparse.Namespace) -> int:
    data_dir = _resolve_data_dir(args.data_dir)
    obs, scenarios, tolerances, errs = _load_and_validate(data_dir, require_registry=True)
    if errs:
        for e in errs:
            print(e, file=sys.stderr)
        return 2
    for s in scenarios["scenarios"]:
        kind = s["input"]["kind"]
        print(f"{s['id']}\t{s['tier']}\t{kind}\t{s['title']}")
    return 0



def _resolve_path(text: str | None, default: Path) -> Path:
    if text is None:
        return default
    path = Path(text)
    return path if path.is_absolute() else ROOT / path


def _load_manifests_for(
    data_dir: Path, scenarios_path: Path
) -> tuple[dict, dict, dict, list[str]]:
    """按 data_dir 读 obs/tol，按 scenarios_path 读场景清单并统一校验。"""
    try:
        obs, scenarios, tolerances = schema.load_manifests(data_dir)
    except FileNotFoundError as e:
        return {}, {}, {}, [f"缺少清单文件: {e.filename}"]
    except Exception as e:  # noqa: BLE001
        return {}, {}, {}, [f"清单读取失败: {e}"]
    if scenarios_path.resolve() != (data_dir / "scenarios.json").resolve():
        try:
            scenarios = json.loads(scenarios_path.read_text(encoding="utf-8"))
        except FileNotFoundError:
            return {}, {}, {}, [f"缺少场景清单: {scenarios_path}"]
        except Exception as e:  # noqa: BLE001
            return {}, {}, {}, [f"场景清单读取失败: {e}"]
    try:
        from contract import oracle_adapter

        rules = set(oracle_adapter.REGISTERED_RULES)
        detectors = set(oracle_adapter.REGISTERED_DETECTORS)
    except (ImportError, AttributeError) as e:
        return {}, {}, {}, [f"缺少 oracle_adapter 注册表: {e}"]
    errs = schema.validate_manifests(
        obs,
        scenarios,
        tolerances,
        data_dir=data_dir,
        repo_root=ROOT,
        registered_rules=rules,
        registered_detectors=detectors,
    )
    return obs, scenarios, tolerances, errs


def _find_scenario(scenarios: dict, scenario_id: str) -> dict | None:
    for sc in scenarios.get("scenarios") or []:
        if isinstance(sc, dict) and sc.get("id") == scenario_id:
            return sc
    return None


def cmd_compare(args: argparse.Namespace) -> int:
    data_dir = _resolve_data_dir(args.data_dir)
    obs, scenarios, tolerances, errs = _load_and_validate(data_dir, require_registry=True)
    if errs:
        for e in errs:
            print(e, file=sys.stderr)
        return 2
    scenario = _find_scenario(scenarios, args.scenario)
    if scenario is None:
        print(f"未知场景: {args.scenario}", file=sys.stderr)
        return 2
    try:
        oracle_header, oracle_frames = schema.read_stream(Path(args.oracle))
        impl_header, impl_frames = schema.read_stream(Path(args.impl))
    except schema.StreamError as e:
        print(f"观测流读取失败: {e}", file=sys.stderr)
        return 2
    outcome = compare.compare_streams(
        oracle_header,
        oracle_frames,
        impl_header,
        impl_frames,
        scenario,
        obs,
        tolerances,
        repo_root=ROOT,
    )
    shas = {
        "oracle": [schema.stream_sha256(oracle_header, oracle_frames)],
        "impl": [schema.stream_sha256(impl_header, impl_frames)],
    }
    commands = [
        {
            "command": (
                f"python3 tools/contract/run.py compare --scenario {args.scenario} "
                f"--oracle {args.oracle} --impl {args.impl}"
            ),
            "input_sha256": {
                "oracle_stream": shas["oracle"][0],
                "impl_stream": shas["impl"][0],
            },
        }
    ]
    rep = report.build_report(
        args.scenario,
        outcome,
        oracle_header=oracle_header,
        impl_header=impl_header,
        stream_shas=shas,
        commands=commands,
    )
    report_path = (
        Path(args.report)
        if args.report
        else ROOT / "analysis" / "contract" / args.scenario / "report.json"
    )
    report_path.parent.mkdir(parents=True, exist_ok=True)
    report_path.write_text(schema.canonical_json(rep) + "\n", encoding="utf-8")
    print(report.summary_text(rep))
    rc = compare.exit_code(outcome.result)
    if (
        getattr(args, "functional_exit", False)
        and outcome.result == "diverge"
        and outcome.functional_result == "match"
    ):
        rc = 0
    return rc


def cmd_capture_oracle(args: argparse.Namespace) -> int:
    data_dir = _resolve_data_dir(args.data_dir)
    obs, scenarios, tolerances, errs = _load_and_validate(data_dir, require_registry=True)
    if errs:
        for e in errs:
            print(e, file=sys.stderr)
        return 2
    if _find_scenario(scenarios, args.scenario) is None:
        print(f"未知场景: {args.scenario}", file=sys.stderr)
        return 2
    out_dir = None
    if args.out:
        out_dir = Path(args.out)
        if not out_dir.is_absolute():
            out_dir = ROOT / out_dir
    try:
        from contract import oracle_driver

        stream_path = oracle_driver.capture_oracle(
            args.scenario,
            data_dir=data_dir,
            out_dir=out_dir,
            raw_only=args.raw_only,
            timeout_s=args.timeout_s,
        )
    except (Exception, SystemExit) as e:  # noqa: BLE001 - CLI 边界统一转退出码 2
        print(f"oracle 采集失败: {e}", file=sys.stderr)
        return 2
    target = out_dir or ROOT / "analysis" / "contract" / args.scenario
    raw_path = target / "raw" / "oracle.raw.jsonl"
    if args.raw_only:
        print(f"oracle 原始采集: {raw_path}")
        return 0
    frames = max(0, sum(1 for _ in stream_path.open(encoding="utf-8")) - 1)
    print(f"oracle 观测流: {stream_path}（{frames} 帧）")
    return 0




def capture_oracle_for(
    scenario: dict, obs: dict, out_dir: Path, *, shots_dir: str | None = None
) -> Path:
    """可替换的 oracle 采集接口（测试 monkeypatch 用）。"""
    del obs
    from contract import oracle_driver

    return oracle_driver.capture_oracle(
        scenario["id"], out_dir=Path(out_dir), shots_dir=shots_dir
    )


def capture_impl_for(
    scenario: dict,
    obs: dict,
    out_dir: Path,
    *,
    bin_path: Path,
    build: str,
    data_dir: Path,
    scenarios_path: Path,
    kernel: str = "modern",
    contract_shots: str | None = None,
    content: Path | None = None,
) -> Path:
    """可替换的实现侧采集接口：调度输入 → 实现侧契约观测流。"""
    inputs.check_kernel_provisions(scenario, kernel)
    out_dir = Path(out_dir)
    out_dir.mkdir(parents=True, exist_ok=True)
    kind = (scenario.get("input") or {}).get("kind")
    if kind == "scenario_case":
        sched, _pokes, _frames = inputs.write_case_sched(
            scenario, repo_root=ROOT, data_dir=data_dir, out_dir=out_dir
        )
    elif kind == "movie_slice":
        sched, _sha, _total, _conv = inputs.write_movie_sched(
            scenario, repo_root=ROOT, data_dir=data_dir, out_dir=out_dir
        )
    else:
        raise ValueError(f"未知输入类型: {kind!r}")
    out_path = out_dir / "impl.jsonl"
    argv = [str(bin_path), "--headless", "--tas-sched", str(sched)]
    if content is not None:
        argv += ["--content", str(content)]
    if contract_shots:
        argv += ["--contract-shots", contract_shots]
    argv += [
        "--contract-observe",
        scenario["id"],
        "--contract-out",
        str(out_path),
        "--contract-mapping-version",
        schema.mapping_version(obs),
        "--contract-build",
        build,
        "--contract-scenarios",
        str(scenarios_path),
    ]
    res = subprocess.run(argv, cwd=ROOT, capture_output=True, text=True)
    if res.returncode != 0:
        raise RuntimeError(
            f"{bin_path.name} 失败 rc={res.returncode}: {res.stderr[-500:]}"
        )
    if not out_path.is_file():
        raise RuntimeError(f"{bin_path.name} 未写出观测流: {out_path}")
    return out_path


def _run_entries(header: dict, frames: list[dict]) -> dict:
    emitter = header.get("emitter") if isinstance(header, dict) else {}
    if not isinstance(emitter, dict):
        emitter = {}
    return {
        "sha256": schema.stream_sha256(header, frames),
        "build": emitter.get("build"),
        "tool": emitter.get("tool"),
    }


def run_scenario(
    scenario: dict,
    obs: dict,
    tolerances: dict,
    *,
    runs: int,
    out_root: Path,
    skip_oracle: bool = False,
    skip_impl: bool = False,
    bin_path: Path | None = None,
    build: str = "unknown",
    data_dir: Path | None = None,
    scenarios_path: Path | None = None,
    kernel: str = "modern",
    contract_shots: str | None = None,
    functional_exit: bool = False,
    content: Path | None = None,
) -> tuple[int, dict]:
    """重复采集两侧流、校验确定性并比较，写 report.json，返回 (退出码, 报告)。"""
    data_dir = Path(data_dir) if data_dir is not None else schema.DEFAULT_DATA_DIR
    scenarios_path = (
        Path(scenarios_path) if scenarios_path is not None else data_dir / "scenarios.json"
    )
    run_out_dir = Path(out_root) / scenario["id"]
    run_out_dir.mkdir(parents=True, exist_ok=True)
    norm_path = inputs.normalize_scenario_for_impl(
        scenario, repo_root=ROOT, scenarios_path=scenarios_path, out_dir=run_out_dir
    )
    bin_path = (
        Path(bin_path)
        if bin_path is not None
        else ROOT / "target" / "release" / "game-contract"
    )
    runs_entries: dict[str, list[dict]] = {"oracle": [], "impl": []}
    commands: list[dict] = []
    errors: list[str] = []
    streams: dict[str, tuple[dict, list[dict]]] = {}

    for side, skip, capture in (
        (
            "oracle",
            skip_oracle,
            lambda: capture_oracle_for(
                scenario, obs, run_out_dir, shots_dir=contract_shots
            ),
        ),
        (
            "impl",
            skip_impl,
            lambda: capture_impl_for(
                scenario,
                obs,
                run_out_dir,
                bin_path=bin_path,
                build=build,
                data_dir=data_dir,
                scenarios_path=norm_path,
                kernel=kernel,
                contract_shots=contract_shots,
                content=content,
            ),
        ),
    ):
        try:
            if skip:
                existing = run_out_dir / f"{side}.jsonl"
                header, frames = schema.read_stream(existing)
                runs_entries[side].append(_run_entries(header, frames))
                streams[side] = (header, frames)
                commands.append(
                    {
                        "command": f"reuse existing {existing}",
                        "input_sha256": {f"{side}_stream": runs_entries[side][0]["sha256"]},
                    }
                )
                continue
            for k in range(1, runs + 1):
                path = capture()
                header, frames = schema.read_stream(Path(path))
                entry = _run_entries(header, frames)
                dest = run_out_dir / "runs" / f"{side}-{k}.jsonl"
                dest.parent.mkdir(parents=True, exist_ok=True)
                dest.write_text(Path(path).read_text(encoding="utf-8"), encoding="utf-8")
                runs_entries[side].append(entry)
                streams[side] = (header, frames)
                commands.append(
                    {
                        "command": f"capture {side} run {k}",
                        "input_sha256": {f"{side}_stream": entry["sha256"]},
                    }
                )
        except (Exception, SystemExit) as e:  # noqa: BLE001 - 采集失败统一进 error 报告
            errors.append(f"{side} 采集失败: {e}")

    for side in ("oracle", "impl"):
        shas = [entry["sha256"] for entry in runs_entries[side]]
        if len(set(shas)) > 1:
            errors.append(f"{side} {runs} 次采集 sha256 不一致")

    if errors or "oracle" not in streams or "impl" not in streams:
        outcome = compare.Outcome(
            scenario=scenario["id"],
            status="error",
            result="error",
            errors=errors,
            functional_result="error",
        )
        report_path = run_out_dir / "report.json"
        rep = report.build_report(
            scenario["id"],
            outcome,
            stream_shas={
                "oracle": [e["sha256"] for e in runs_entries["oracle"]],
                "impl": [e["sha256"] for e in runs_entries["impl"]],
            },
            runs=runs_entries,
            commands=commands,
        )
        report_path.write_text(schema.canonical_json(rep) + "\n", encoding="utf-8")
        return 2, rep

    oracle_header, oracle_frames = streams["oracle"]
    impl_header, impl_frames = streams["impl"]
    outcome = compare.compare_streams(
        oracle_header,
        oracle_frames,
        impl_header,
        impl_frames,
        scenario,
        obs,
        tolerances,
        repo_root=ROOT,
    )
    rep = report.build_report(
        scenario["id"],
        outcome,
        oracle_header=oracle_header,
        impl_header=impl_header,
        stream_shas={
            "oracle": [e["sha256"] for e in runs_entries["oracle"]],
            "impl": [e["sha256"] for e in runs_entries["impl"]],
        },
        runs=runs_entries,
        commands=commands,
    )
    (run_out_dir / "report.json").write_text(
        schema.canonical_json(rep) + "\n", encoding="utf-8"
    )
    rc = compare.exit_code(outcome.result)
    if functional_exit and outcome.result == "diverge" and outcome.functional_result == "match":
        rc = 0
    return rc, rep


def cmd_capture_impl(args: argparse.Namespace) -> int:
    data_dir = _resolve_data_dir(args.data_dir)
    scenarios_path = _resolve_path(args.scenarios, data_dir / "scenarios.json")
    obs, scenarios, _tol, errs = _load_manifests_for(data_dir, scenarios_path)
    if errs:
        for e in errs:
            print(e, file=sys.stderr)
        return 2
    scenario = _find_scenario(scenarios, args.scenario)
    if scenario is None:
        print(f"未知场景: {args.scenario}", file=sys.stderr)
        return 2
    out_path = _resolve_path(
        args.out, ROOT / "analysis" / "contract" / scenario["id"] / "impl.jsonl"
    )
    out_dir = out_path.parent
    try:
        norm_path = inputs.normalize_scenario_for_impl(
            scenario,
            repo_root=ROOT,
            scenarios_path=scenarios_path,
            out_dir=out_dir,
        )
        kernel = getattr(args, "kernel", "modern")
        bin_path = _resolve_path(args.bin, ROOT / "target" / "release" / "game-contract")
        path = capture_impl_for(
            scenario,
            obs,
            out_dir,
            bin_path=bin_path,
            build=args.build,
            data_dir=data_dir,
            scenarios_path=norm_path,
            kernel=kernel,
            contract_shots=getattr(args, "contract_shots", None),
            content=_resolve_path(getattr(args, "content", None), ROOT / "target" / "content" / "dev"),
        )
        if path != out_path:
            out_path.write_text(path.read_text(encoding="utf-8"), encoding="utf-8")
        frames = max(0, sum(1 for _ in out_path.open(encoding="utf-8")) - 1)
    except (Exception, SystemExit) as e:  # noqa: BLE001 - CLI 边界统一转退出码 2
        print(f"impl 采集失败: {e}", file=sys.stderr)
        return 2
    print(f"impl 观测流: {out_path}（{frames} 帧）")
    return 0


def cmd_run(args: argparse.Namespace) -> int:
    data_dir = _resolve_data_dir(args.data_dir)
    scenarios_path = _resolve_path(args.scenarios, data_dir / "scenarios.json")
    obs, scenarios, tolerances, errs = _load_manifests_for(data_dir, scenarios_path)
    if errs:
        for e in errs:
            print(e, file=sys.stderr)
        return 2
    if args.scenario == "all":
        targets = [s for s in scenarios.get("scenarios") or [] if isinstance(s, dict)]
    else:
        scenario = _find_scenario(scenarios, args.scenario)
        if scenario is None:
            print(f"未知场景: {args.scenario}", file=sys.stderr)
            return 2
        targets = [scenario]
    out_root = _resolve_path(args.out_root, ROOT / "analysis" / "contract")
    kernel_default = getattr(args, "kernel", "modern")
    bin_path = _resolve_path(args.bin, ROOT / "target" / "release" / "game-contract")
    for scenario in targets:
        try:
            inputs.check_kernel_provisions(scenario, getattr(args, "kernel", "modern"))
        except ValueError as e:
            print(f"运行失败: {e}", file=sys.stderr)
            return 2
    worst = 0
    for scenario in targets:
        rc, rep = run_scenario(
            scenario,
            obs,
            tolerances,
            runs=args.runs,
            out_root=out_root,
            skip_oracle=args.skip_oracle,
            skip_impl=args.skip_impl,
            bin_path=bin_path,
            build=args.build,
            data_dir=data_dir,
            scenarios_path=scenarios_path,
            kernel=getattr(args, "kernel", "modern"),
            contract_shots=getattr(args, "contract_shots", None),
            functional_exit=getattr(args, "functional_exit", False),
            content=_resolve_path(getattr(args, "content", None), ROOT / "target" / "content" / "dev"),
        )
        print(report.summary_text(rep))
        worst = max(worst, rc)
    return worst


def cmd_selftest(_args: argparse.Namespace) -> int:
    tests = sorted((ROOT / "tools" / "tests").glob("test_contract_*.py"))
    if not tests:
        print("没有找到 tools/tests/test_contract_*.py", file=sys.stderr)
        return 2
    cmd = [
        sys.executable,
        "-m",
        "pytest",
        *[str(p.relative_to(ROOT)) for p in tests],
        "-q",
        "-k",
        "not test_selftest_cli_returns_zero",
    ]
    result = subprocess.run(cmd, cwd=ROOT)
    return 0 if result.returncode == 0 else 2


def _kernel_choice(value: str) -> str:
    if value != "modern":
        raise argparse.ArgumentTypeError(
            f"--kernel {value} 已随 Task 8（2026-12-29）退役；请使用 --kernel modern"
        )
    return value


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(prog="run.py", description=__doc__)
    sub = parser.add_subparsers(dest="cmd", required=True)
    for name, fn in (("check", cmd_check), ("list", cmd_list), ("selftest", cmd_selftest)):
        p = sub.add_parser(name)
        p.add_argument("--data-dir", default=None)
        p.set_defaults(func=fn)
    p_compare = sub.add_parser("compare")
    p_compare.add_argument("--scenario", required=True)
    p_compare.add_argument("--oracle", required=True)
    p_compare.add_argument("--impl", required=True)
    p_compare.add_argument("--report", default=None)
    p_compare.add_argument("--data-dir", default=None)
    p_compare.add_argument("--functional-exit", action="store_true")
    p_compare.set_defaults(func=cmd_compare)
    p_cap = sub.add_parser("capture-oracle")
    p_cap.add_argument("scenario")
    p_cap.add_argument("--data-dir", default=None)
    p_cap.add_argument("--out", default=None)
    p_cap.add_argument("--raw-only", action="store_true")
    p_cap.add_argument("--timeout-s", type=int, default=900)
    p_cap.set_defaults(func=cmd_capture_oracle)
    p_ci = sub.add_parser("capture-impl")
    p_ci.add_argument("scenario")
    p_ci.add_argument("--out", default=None)
    p_ci.add_argument("--data-dir", default=None)
    p_ci.add_argument("--scenarios", default=None)
    p_ci.add_argument("--bin", default=None)
    p_ci.add_argument("--build", default="unknown")
    p_ci.add_argument("--kernel", type=_kernel_choice, default="modern",
                      help="内核（仅 modern；legacy 已随 Task 8 退役）")
    p_ci.add_argument("--contract-shots", default=None)
    p_ci.add_argument("--content", default=None)
    p_ci.set_defaults(func=cmd_capture_impl)
    p_run = sub.add_parser("run")
    p_run.add_argument("scenario")
    p_run.add_argument("--runs", type=int, default=3)
    p_run.add_argument("--data-dir", default=None)
    p_run.add_argument("--scenarios", default=None)
    p_run.add_argument("--out-root", default=None)
    p_run.add_argument("--skip-oracle", action="store_true")
    p_run.add_argument("--skip-impl", action="store_true")
    p_run.add_argument("--bin", default=None)
    p_run.add_argument("--build", default="unknown")
    p_run.add_argument("--kernel", type=_kernel_choice, default="modern",
                       help="内核（仅 modern；legacy 已随 Task 8 退役）")
    p_run.add_argument("--contract-shots", default=None)
    p_run.add_argument("--functional-exit", action="store_true")
    p_run.add_argument("--content", default=None)
    p_run.set_defaults(func=cmd_run)
    args = parser.parse_args(argv)
    return args.func(args)


if __name__ == "__main__":
    raise SystemExit(main())
