#!/usr/bin/env python3
"""表现层契约测试台统一 CLI（此阶段实现 check / list）。"""
from __future__ import annotations

import argparse
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
TOOLS_DIR = Path(__file__).resolve().parents[1]
if str(TOOLS_DIR) not in sys.path:
    sys.path.insert(0, str(TOOLS_DIR))

from contract import schema  # noqa: E402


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


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(prog="run.py", description=__doc__)
    sub = parser.add_subparsers(dest="cmd", required=True)
    for name, fn in (("check", cmd_check), ("list", cmd_list)):
        p = sub.add_parser(name)
        p.add_argument("--data-dir", default=None)
        p.set_defaults(func=fn)
    args = parser.parse_args(argv)
    return args.func(args)


if __name__ == "__main__":
    raise SystemExit(main())
