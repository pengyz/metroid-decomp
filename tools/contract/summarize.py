#!/usr/bin/env python3
"""汇总契约场景的 strict 结果。

读取 `data/contract/scenarios.json` 的 84 条场景，逐条查找
`analysis/contract/<id>/report.json` 并按 `result` 计数。用于 Task 7b/8
的 v-shell-exit 读数复现（只读，不改报告）。

用法：
  python3 tools/contract/summarize.py
  python3 tools/contract/summarize.py --json
"""
from __future__ import annotations

import argparse
import collections
import json
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]


def summarize(manifest_path: Path, reports_root: Path) -> dict:
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    scenarios = manifest["scenarios"]
    counts: collections.Counter[str] = collections.Counter()
    rows: list[dict] = []
    missing: list[str] = []
    tolerance_ids: list[str] = []
    for scenario in scenarios:
        sid = scenario["id"]
        if scenario.get("tolerance_ids"):
            tolerance_ids.append(sid)
        if "phase_tolerance" in scenario:
            tolerance_ids.append(f"{sid}#phase_tolerance")
        report_path = reports_root / sid / "report.json"
        if not report_path.exists():
            missing.append(sid)
            continue
        report = json.loads(report_path.read_text(encoding="utf-8"))
        result = str(report.get("result"))
        counts[result] += 1
        tools = sorted({str(r.get("tool")) for r in (report.get("runs", {}).get("impl") or [])})
        rows.append({"id": sid, "result": result, "tools": tools})
    return {
        "manifest": str(manifest_path),
        "reports_root": str(reports_root),
        "scenarios": len(scenarios),
        "counts": dict(counts),
        "missing": missing,
        "tolerance_ids": tolerance_ids,
        "rows": rows,
    }


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--manifest", default=str(ROOT / "data" / "contract" / "scenarios.json"))
    parser.add_argument("--reports", default=str(ROOT / "analysis" / "contract"))
    parser.add_argument("--json", action="store_true")
    args = parser.parse_args(argv)
    summary = summarize(Path(args.manifest), Path(args.reports))
    if args.json:
        print(json.dumps(summary, ensure_ascii=False, indent=2, sort_keys=True))
    else:
        counts = summary["counts"]
        print(
            f"scenarios={summary['scenarios']} counts={json.dumps(counts, sort_keys=True)} "
            f"missing={len(summary['missing'])} tolerance_ids={len(summary['tolerance_ids'])}"
        )
        for row in summary["rows"]:
            print(f"{row['id']}: {row['result']} tools={','.join(row['tools'])}")
    return 0 if not summary["missing"] else 1


if __name__ == "__main__":
    sys.exit(main())
