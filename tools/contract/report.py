"""契约比较报告与摘要（实现规格：docs/spec/presentation-contract.md §7.2）。"""
from __future__ import annotations

from typing import Any

from contract import schema


def build_report(
    scenario_id: str,
    outcome: Any,
    oracle_header: dict | None = None,
    impl_header: dict | None = None,
    stream_shas: dict | None = None,
    runs: dict | None = None,
    commands: list | None = None,
    *,
    media: list | None = None,
) -> dict:
    """组装规格 §7.2 报告 JSON（字段：scenario/schema_version/status/runs/checks/
    first_divergence/not_covered/media/commands）。"""
    shas = stream_shas or {}
    if runs is None:
        runs = {}
        for side, header in (("oracle", oracle_header), ("impl", impl_header)):
            side_shas = list(shas.get(side, []) or [])
            entry: dict[str, Any] = {
                "runs": len(side_shas) if side_shas else (1 if header else 0),
                "sha256": side_shas,
            }
            if isinstance(header, dict):
                entry["emitter"] = header.get("emitter")
            runs[side] = entry
    report: dict[str, Any] = {
        "scenario": scenario_id,
        "schema_version": schema.SCHEMA_VERSION,
        "status": outcome.status,
        "result": outcome.result,
        "functional_result": getattr(outcome, "functional_result", "") or outcome.result,
        "runs": runs,
        "checks": list(getattr(outcome, "checks", []) or []),
        "first_divergence": getattr(outcome, "first_divergence", None),
        "not_covered": list(getattr(outcome, "not_covered", []) or []),
        "media": list(media or []),
        "commands": list(commands or []),
    }
    errors = list(getattr(outcome, "errors", []) or [])
    if errors:
        report["errors"] = errors
    return report


def summary_text(report: dict) -> str:
    """一行中文摘要 + 首分歧 + not_covered 数量。"""
    line = f"{report.get('scenario')}: {report.get('status')} ({report.get('result')})"
    fd = report.get("first_divergence")
    if isinstance(fd, dict):
        parts = [str(fd.get("category"))]
        if fd.get("field"):
            parts.append(f"字段 {fd.get('field')}")
        if fd.get("event"):
            parts.append(f"事件 {fd.get('event')}")
        if fd.get("frame"):
            parts.append(f"帧 {fd.get('frame')}")
        parts.append(f"期望={fd.get('expected')!r} 实际={fd.get('actual')!r}")
        line += "｜首分歧 " + " ".join(parts)
    fr = report.get("functional_result")
    has_phase_block = any(
        isinstance(c, dict) and isinstance(c.get("functional"), dict)
        for c in (report.get("checks") or [])
    )
    if fr and (fr != report.get("result") or has_phase_block):
        line += f"｜functional={fr}"
    nc = report.get("not_covered") or []
    if nc:
        line += f"｜未覆盖 {len(nc)} 项"
    errors = report.get("errors")
    if errors:
        line += f"｜错误: {errors[0]}"
    return line
