#!/usr/bin/env python3
"""表现层契约测试台统一 CLI（此阶段实现 check / list）。"""
from __future__ import annotations

import argparse
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
TOOLS_DIR = Path(__file__).resolve().parents[1]
if str(TOOLS_DIR) not in sys.path:
    sys.path.insert(0, str(TOOLS_DIR))

from contract import compare, report, schema  # noqa: E402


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
    return compare.exit_code(outcome.result)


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
            args.scenario, data_dir=data_dir, out_dir=out_dir
        )
    except Exception as e:  # noqa: BLE001 - CLI 边界统一转退出码 2
        print(f"oracle 采集失败: {e}", file=sys.stderr)
        return 2
    target = out_dir or ROOT / "analysis" / "contract" / args.scenario
    raw_path = target / "raw" / "oracle.raw.jsonl"
    if args.raw_only:
        stream_path.unlink(missing_ok=True)
        print(f"oracle 原始采集: {raw_path}")
        return 0
    frames = max(0, sum(1 for _ in stream_path.open(encoding="utf-8")) - 1)
    print(f"oracle 观测流: {stream_path}（{frames} 帧）")
    return 0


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
    p_compare.set_defaults(func=cmd_compare)
    p_cap = sub.add_parser("capture-oracle")
    p_cap.add_argument("scenario")
    p_cap.add_argument("--data-dir", default=None)
    p_cap.add_argument("--out", default=None)
    p_cap.add_argument("--raw-only", action="store_true")
    p_cap.set_defaults(func=cmd_capture_oracle)
    args = parser.parse_args(argv)
    return args.func(args)


if __name__ == "__main__":
    raise SystemExit(main())
