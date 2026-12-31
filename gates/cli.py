#!/usr/bin/env python3
# -*- coding: utf-8 -*-
"""gates/cli.py —— 门禁工具链单一真相源（AGENTS.md §5 门禁表的命令映射）。

硬性契约（gates/README.md「设计原则」）：
1. SKIP 与 TOLERATED 显式打印，绝不静默通过；
2. 基线 ratchet：data/status/baselines/baseline.json 只升不降，更新必须留说明；
3. 失败先定位层（AGENTS.md §4），不许调阈值/加白名单掩盖；
4. 白名单唯一例外 = gates/visual_whitelist.json（S6 建立，需用户确认）；
5. 无第二套扫描逻辑：git hooks 只是薄封装，一切扫描/裁定逻辑只存在于本文件。

用法：
    python3 gates/cli.py status          # 只读预检（动手前必跑）
    python3 gates/cli.py check          # 总闸（pre-commit 调用）
    python3 gates/cli.py rom|seed|naming|trace|visual   # 单门禁
    python3 gates/cli.py all            # 全量（= 所有门禁 + selftest + ratchet）
    python3 gates/cli.py baseline show|update|tolerate  # 基线管理（留说明机制）
    python3 gates/cli.py commit-msg <msgfile>           # commit-msg 钩子入口
    python3 gates/cli.py selftest       # 门禁工具链自证（ratchet/commit-msg/SKIP 打印）
"""
from __future__ import annotations

import argparse
import hashlib
import json
import os
import re
import subprocess
import sys
import tempfile
import time
from datetime import datetime, timezone
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
BASELINE_DIR = ROOT / "data" / "status" / "baselines"
BASELINE_PATH = BASELINE_DIR / "baseline.json"
HISTORY_PATH = BASELINE_DIR / "baseline_history.jsonl"

# ROM sha256 锚点：优先 rom/SHA256SUMS（若日后由资产归档者建立），
# 否则 data/status/baselines/SHA256SUMS（当前唯一锚点，sha256sum -c 兼容格式）。
SHA_ANCHORS = (
    Path("rom/SHA256SUMS"),
    Path("data/status/baselines/SHA256SUMS"),
)

# docs-links / knowledge-format 扫描排除目录（可再生工作区与第三方目录）。
# refs/：只读第三方参考子模块（含 mzm 等，2026-12-29 接入），其文档链接不属本仓门禁面。
EXCLUDE_DIRS = {
    ".git",
    ".agent-teams",
    "target",
    "node_modules",
    "analysis",
    "assets",
    "mesen2",
    "refs",
}

PASS = "PASS"
FAIL = "FAIL"
SKIP = "SKIP"
TOLERATED = "TOLERATED"
DEFERRED = "DEFERRED"   # proof-checks v2：环境执行不能（≠证书失败，绝不计 PASS）

# ---------------------------------------------------------------- 门禁分层（2026-11-13 量化裁定）
# 实测（逐门单独计时，warm）：l4=440.03s / visual-diff=4.41s / rust-tests=4.16s / trace-diff=1.33s
# / docs-links=0.54s / 其余 10 门合计 0.60s ⇒ 总量 451s，l4 一门占 97.3%。
#
# 裁定：**慢层（SLOW_GATES）不进任何 git hook**——pre-commit 与 push 都不跑它们。
# 慢层只在显式命令下执行：`gates/cli.py l4`（或 `visual`）/ `gates/cli.py check --full`
# / 里程碑 `gates/cli.py all` / CI。pre-commit 只跑快层（实测 6.5–8.2s，预算 10s）。
#
# 依据：①440s 挂在 commit 上会诱导 `--no-verify` 绕过——门禁最坏结局不是慢，是被绕过；
# ②把它挪到 pre-push 只是换了等待位置、总等待不减（2026-11-13 实测 push 仍 449.62s，用户裁定移除）；
# ③l4 的失败面是 pixel/矩阵级回归，本就不该与「每次提交」同频——它属于里程碑/CI 的验收点。
SLOW_GATES = ()
FAST_TIER_BUDGET_S = 10.0

# baseline.json.metrics 的固定键集合（ratchet 计数器，均为"只增"型）。
METRIC_KEYS = (
    "rom_files_verified",
    "seed_projection_files",
    "naming_ledger_entries",
    "assets_manifest_entries",
    "knowledge_entries",
    "rust_test_count",
    # 【2026-12-31 Task 6】completeness-ratchet gate 已退役，但该 metric 仍保留为历史下界（57）：
    # `data/status/completeness_matrix.json` 不得删除，否则现值 0 < 57 会让 check FAIL；
    # 矩阵/函数保留为 NES 完备性历史证据。
    "completeness_cells",
)

# gap=已知缺口/deficiency（显式声明的缺失面/未实现能力——gap-load-snapshot.md 立类实录，Task 1 裁定）
KNOWLEDGE_TYPES = {"architecture", "gotcha", "pattern", "debug", "decision", "reference", "gap"}

# metric > 0 即视为对应门禁的前置对象已建立（established）；此后前置对象消失不得静默回
# SKIP/PASS，必须 FAIL（t10 R4②『前置对象存在后不得静默消失』守卫）。
METRIC_TO_GATE = {
    "rom_files_verified": "rom-integrity",
    "seed_projection_files": "seed-integrity",
    "naming_ledger_entries": "naming-ledger",
    "assets_manifest_entries": "assets-manifest",
    "knowledge_entries": "knowledge-format",
    "rust_test_count": "rust-tests",
    "completeness_cells": "completeness-ratchet",
}


class RatchetError(Exception):
    """基线 ratchet 违规（尝试把基线降下去）。"""


class BaselineFormatError(Exception):
    """baseline.json 结构不合法。"""


# ---------------------------------------------------------------- 基础工具

def rel(path: Path) -> str:
    try:
        return path.resolve().relative_to(ROOT).as_posix()
    except ValueError:
        return str(path)


def sha256_file(path: Path) -> str:
    h = hashlib.sha256()
    with open(path, "rb") as f:
        for chunk in iter(lambda: f.read(1 << 20), b""):
            h.update(chunk)
    return h.hexdigest()


def sha256_text_file(path: Path) -> str:
    """文本锚点哈希：LF 归一化字节面（\\r\\n→\\n）的 sha256（Windows 适配，2026-10-14）。

    锚点历史值按 LF 字节面计算（写侧 payload 以 "\\n" 拼接）；core.autocrlf=true 的检出
    与文本模式写盘会把工作文件变成 CRLF——按原始字节判"sha 不符/被手工改动"是平台假阳性
    （LF 归一后逐一吻合即证非篡改）。
    语义边界：换行符差异不算内容改动；内容篡改照常检出。**二进制锚点（rom/、资产）禁用本
    函数**——rom/ 任何字节改动=严重违规，必须原始字节判定。"""
    return hashlib.sha256(path.read_bytes().replace(b"\r\n", b"\n")).hexdigest()


def parse_sha256sums(path: Path) -> dict[str, str]:
    """解析 sha256sum 格式：`<hex>  <path>`（兼容单空格与 `*` 二进制标记）。"""
    entries: dict[str, str] = {}
    for lineno, raw in enumerate(path.read_text(encoding="utf-8").splitlines(), 1):
        line = raw.strip()
        if not line or line.startswith("#"):
            continue
        m = re.match(r"^([0-9a-fA-F]{64})\s+\*?(.+)$", line)
        if not m:
            raise ValueError(f"{rel(path)}:{lineno} 不是合法 sha256sum 行: {raw!r}")
        entries[m.group(2).strip()] = m.group(1).lower()
    return entries


def find_sha_anchor() -> Path | None:
    for candidate in SHA_ANCHORS:
        p = ROOT / candidate
        if p.is_file():
            return p
    return None


def find_sha_anchor_label() -> str:
    anchor = find_sha_anchor()
    return rel(anchor) if anchor else "（无锚点：rom/SHA256SUMS 与 data/status/baselines/SHA256SUMS 均缺失）"


def iter_markdown_files() -> list[Path]:
    out = []
    for p in sorted(ROOT.rglob("*.md")):
        if any(part in EXCLUDE_DIRS for part in p.relative_to(ROOT).parts[:-1]):
            continue
        out.append(p)
    return out


def parse_name_status(text: str) -> list[str]:
    """解析 `git diff --cached --name-status` 输出为触及路径集合。

    覆盖 A/M/D/T/C/R 全部状态：删除（D）与改名（R）的新旧两侧路径都算"触及"
    （t10 R4②：--diff-filter 排除 D 会让删敏感路径的提交免证据字段）。
    """
    paths: list[str] = []
    for line in text.splitlines():
        cols = line.rstrip("\n").split("\t")
        if len(cols) < 2:
            continue
        # A/M/D/T => [status, path]；R100/C75 => [status, old, new]
        paths.extend(p for p in cols[1:] if p)
    return paths


def git_staged_files() -> list[str]:
    """当前提交（暂存区）触及的文件。钩子裁定用；git 失败按拒绝处理（fail-closed）。"""
    proc = subprocess.run(
        ["git", "diff", "--cached", "--name-status", "-M"],
        cwd=ROOT,
        capture_output=True,
        text=True,
        encoding="utf-8",
        errors="replace",
        timeout=30,  # 事故②修复：有界（index.lock 竞争不无限阻塞——超时=FAIL 显式）
    )
    if proc.returncode != 0:
        raise RuntimeError(f"git diff --cached 失败（fail-closed）: {proc.stderr.strip()}")
    return parse_name_status(proc.stdout)


# ---------------------------------------------------------------- 基线（ratchet）

def load_baseline(path: Path | None = None) -> dict:
    p = path or BASELINE_PATH
    if not p.is_file():
        raise BaselineFormatError(f"{rel(p)} 缺失：基线不可用")
    try:
        data = json.loads(p.read_text(encoding="utf-8"))
    except json.JSONDecodeError as exc:
        raise BaselineFormatError(f"{rel(p)} 解析失败（JSON 损坏，显式裁定不裸抛）: {exc}") from exc
    validate_baseline(data)
    return data


def validate_baseline(data: dict) -> None:
    if not isinstance(data, dict):
        raise BaselineFormatError("baseline.json 根必须是对象")
    metrics = data.get("metrics")
    if not isinstance(metrics, dict):
        raise BaselineFormatError("baseline.json 缺 metrics 对象")
    for key, value in metrics.items():
        if key not in METRIC_KEYS:
            raise BaselineFormatError(f"metrics 含未知键 {key!r}（固定键集：{METRIC_KEYS}）")
        if not isinstance(value, int) or isinstance(value, bool) or value < 0:
            raise BaselineFormatError(f"metrics.{key} 必须是非负整数，实际 {value!r}")
    for key in ("assets", "seed"):
        if not isinstance(data.get(key), dict):
            raise BaselineFormatError(f"baseline.json 缺 {key} 对象")
    if not isinstance(data.get("tolerated"), list):
        raise BaselineFormatError("baseline.json 缺 tolerated 列表")
    for item in data["tolerated"]:
        if not isinstance(item, dict) or not item.get("gate") or not item.get("bug") or not item.get("reason"):
            raise BaselineFormatError(f"tolerated 条目必须含 gate/bug/reason（AGENTS.md §6）: {item!r}")
    established = data.setdefault("established", {})
    if not isinstance(established, dict):
        raise BaselineFormatError("baseline.json 的 established 必须是对象")
    for key, value in established.items():
        if key not in METRIC_TO_GATE.values() or value is not True:
            raise BaselineFormatError(f"established 含非法条目 {key!r}={value!r}")


def ratchet_compare(metric: str, old: int, new: int) -> None:
    """只升不降：new < old 即违规。等值/上调合法。"""
    if new < old:
        raise RatchetError(f"ratchet 违规：{metric} 基线 {old} 不允许降为 {new}（只升不降）")


def baseline_payload(data: dict) -> str:
    return json.dumps(data, ensure_ascii=False, indent=2, sort_keys=False) + "\n"


# 状态锚点文件（rom-integrity 同验；删/改状态文件即 FAIL —— t10 R1 / t14 F1）
STATE_ANCHOR_FILES = (
    "data/status/baselines/baseline.json",
    "data/status/baselines/baseline_history.jsonl",
    # 覆盖台账基线（coverage-ratchet 的锚）：与中央基线同档，手改即 rom-integrity FAIL
    "data/status/coverage_ledger.baseline.json",
)


def sync_state_anchors() -> None:
    """把状态文件（baseline.json + baseline_history.jsonl）的 sha256 写入 SHA256SUMS 锚点。

    t10 R1：baseline.json 手工改动可检出；t14 F1：删/改 baseline_history.jsonl 同样可检出。
    """
    anchor = BASELINE_DIR / "SHA256SUMS"
    lines = []
    if anchor.is_file():
        lines = [ln for ln in anchor.read_text(encoding="utf-8").splitlines() if ln.strip()]
    wanted = {}
    for relpath in STATE_ANCHOR_FILES:
        p = ROOT / relpath
        if p.is_file():
            wanted[relpath] = sha256_text_file(p)
    out: list[str] = []
    seen: set[str] = set()
    for ln in lines:
        m = re.match(r"^([0-9a-fA-F]{64})\s+\*?(.+)$", ln.strip())
        rpath = m.group(2).strip() if m else None
        if rpath in wanted:
            out.append(f"{wanted[rpath]}  {rpath}")
            seen.add(rpath)
        else:
            out.append(ln)
    for relpath in STATE_ANCHOR_FILES:
        if relpath in wanted and relpath not in seen:
            out.append(f"{wanted[relpath]}  {relpath}")
    anchor.write_text("\n".join(out) + "\n", encoding="utf-8", newline="\n")


def save_baseline(data: dict) -> str:
    """写 baseline.json 并同步 sha 锚点；返回 baseline.json 的 sha256（写入历史 sha 链）。"""
    validate_baseline(data)
    BASELINE_DIR.mkdir(parents=True, exist_ok=True)
    payload = baseline_payload(data)
    # newline="\n"：锚点按 LF 字节面登记，禁 Windows CRLF 翻译污染工作文件
    BASELINE_PATH.write_text(payload, encoding="utf-8", newline="\n")
    digest = hashlib.sha256(payload.encode("utf-8")).hexdigest()
    sync_state_anchors()
    return digest


def append_history(record: dict) -> None:
    BASELINE_DIR.mkdir(parents=True, exist_ok=True)
    with open(HISTORY_PATH, "a", encoding="utf-8", newline="\n") as f:
        f.write(json.dumps(record, ensure_ascii=False) + "\n")
    sync_state_anchors()


def history_records(path: Path | None = None) -> list[dict]:
    """读基线更新历史。**存在性前置校验（t14 F1）**：缺失/为空 ⇒ 抛错（下界不可验证，禁 vacuous 通过）。"""
    p = path or HISTORY_PATH
    if not p.is_file():
        raise BaselineFormatError(f"{rel(p)} 缺失：历史缺失，基线单调性下界不可验证")
    text = p.read_text(encoding="utf-8")
    if not [ln for ln in text.splitlines() if ln.strip()]:
        raise BaselineFormatError(f"{rel(p)} 为空：历史缺失，基线单调性下界不可验证")
    out = []
    for lineno, line in enumerate(text.splitlines(), 1):
        if not line.strip():
            continue
        try:
            rec = json.loads(line)
        except json.JSONDecodeError as exc:
            raise BaselineFormatError(f"{rel(p)}:{lineno} 解析失败（JSON 损坏，显式裁定不裸抛）: {exc}") from exc
        if not isinstance(rec, dict) or not str(rec.get("reason", "")).strip():
            raise BaselineFormatError(f"{rel(p)}:{lineno} 缺 reason（基线更新必须留说明）")
        out.append(rec)
    return out


def history_lower_bounds(records: list[dict]) -> tuple[dict[str, int], set[str]]:
    """历史下界与覆盖集（t14 F1）。

    下界来源：kind=metric 记录的 new，以及任意记录携带的 metrics 快照（baseline_update/tolerate
    每条记录都带快照）。返回 (每 metric 下界, 有下界可依的 metric 集合)。
    """
    bounds: dict[str, int] = {}
    covered: set[str] = set()
    for rec in records:
        if rec.get("metric") in METRIC_KEYS and rec.get("kind", "metric") in ("metric", "retire"):
            new = rec.get("new")
            if isinstance(new, int) and not isinstance(new, bool):
                covered.add(rec["metric"])
                if rec["kind"] == "retire":
                    bounds[rec["metric"]] = new  # 退役下调：下界重置（sanctioned）
                else:
                    bounds[rec["metric"]] = max(bounds.get(rec["metric"], 0), new)
        snap = rec.get("metrics")
        if isinstance(snap, dict):
            for key, val in snap.items():
                if key in METRIC_KEYS and isinstance(val, int) and not isinstance(val, bool):
                    covered.add(key)
                    bounds[key] = max(bounds.get(key, 0), val)
    return bounds, covered


def history_metric_last_new(records: list[dict]) -> dict[str, int]:
    """每 metric 的历史下界（兼容旧名；合法历史单调递增，故用 max 取下界）。"""
    return history_lower_bounds(records)[0]


def verify_baseline_integrity(baseline: dict, records: list[dict] | None = None,
                              baseline_path: Path | None = None) -> list[str]:
    """baseline.json ↔ baseline_history.jsonl 完整性校验（t10 R1 + t14 F1）。返回问题列表（空=完整）。

    检出手工绕过（非自洽/单侧改写机器不可见 = 不允许）：
    0. 历史缺失/为空/损坏 ⇒『历史缺失：基线单调性下界不可验证』（禁止 vacuous 通过）；
    0b. 任一 metric 无历史下界可依 ⇒ 同上（只留 genesis 记录的删改同样被拒）；
    1. 历史记录自身回退（new < old）；
    2. metric 现值低于历史下界 ⇒『基线被手工调低』；
    3. 最新历史记录的 baseline_sha256 与当前 baseline.json sha（LF 归一）不符 ⇒ sha 链断链。
    """
    problems: list[str] = []
    if records is None:
        try:
            records = history_records()
        except BaselineFormatError as exc:
            return [str(exc)]
    if not records:
        return ["历史缺失：基线单调性下界不可验证（history 为空）"]
    for i, rec in enumerate(records, 1):
        # kind=retire（退役下调）豁免自身回退检查（sanctioned 下调——下界重置语义）
        if rec.get("kind", "metric") == "metric" and rec.get("metric") in METRIC_KEYS:
            old, new = rec.get("old"), rec.get("new")
            if (rec.get("kind") != "retire"
                    and isinstance(old, int) and not isinstance(old, bool)
                    and isinstance(new, int) and not isinstance(new, bool) and new < old):
                problems.append(f"历史第 {i} 条记录自身回退：{rec['metric']} {old}→{new}")
    bounds, covered = history_lower_bounds(records)
    for metric in METRIC_KEYS:
        if metric not in covered:
            problems.append(f"历史缺失：{metric} 基线单调性下界不可验证（历史无该 metric 的 new/快照）")
    for metric, floor in sorted(bounds.items()):
        cur = int(baseline["metrics"].get(metric, 0))
        if cur < floor:
            problems.append(f"『基线被手工调低』：{metric} 现值 {cur} 低于该 metric 历史最后一条记录的 new={floor}")
    chain = [r for r in records if r.get("baseline_sha256")]
    if chain:
        want = chain[-1]["baseline_sha256"]
        got = sha256_text_file(baseline_path or BASELINE_PATH)
        if want != got:
            problems.append(
                f"baseline.json 被手工改动（与历史 sha 链不符）：历史 {want[:12]}… 实际 {got[:12]}…"
            )
    return problems


def gate_established(baseline: dict, gate_name: str) -> bool:
    """前置对象已建立？建立后对象消失不得静默回 SKIP/PASS（t10 R4② 守卫）。"""
    return bool(baseline.get("established", {}).get(gate_name))


def missing_precondition(baseline: dict, gate_name: str, fallback_verdict: str, fallback_detail: str) -> tuple[str, str]:
    """前置对象缺失时的统一裁定：已建立 ⇒ FAIL『前置对象消失』；未建立 ⇒ 显式 fallback（SKIP/PASS）。"""
    if gate_established(baseline, gate_name):
        return FAIL, f"『前置对象消失』：{gate_name} 前置对象曾建立（基线对应 metric>0）现不存在，不得静默消失"
    return fallback_verdict, fallback_detail


def baseline_update(data: dict, metric: str, value: int, reason: str,
                    hist_floor: dict[str, int] | None = None) -> tuple[dict, dict]:
    """基线唯一写入口：只升不降 + 不低于历史 new + 强制说明 + 历史留痕 + established 登记。"""
    if metric not in METRIC_KEYS:
        raise BaselineFormatError(f"未知指标 {metric!r}（固定键集：{METRIC_KEYS}）")
    if not isinstance(value, int) or isinstance(value, bool) or value < 0:
        raise ValueError(f"value 必须是非负整数，实际 {value!r}")
    reason = (reason or "").strip()
    if not reason:
        raise ValueError("基线更新必须 --reason 留说明（AGENTS.md §2：更新基线需写明『确认无回退』的证据）")
    if hist_floor is None:
        hist_floor = history_metric_last_new(history_records())
    old = int(data["metrics"].get(metric, 0))
    floor = int(hist_floor.get(metric, 0))
    ratchet_compare(metric, max(old, floor), value)
    data["metrics"][metric] = value
    if value > 0:
        data.setdefault("established", {})[METRIC_TO_GATE[metric]] = True
    record = {
        "ts": datetime.now(timezone.utc).isoformat(timespec="seconds"),
        "kind": "metric",
        "metric": metric,
        "old": old,
        "new": value,
        "reason": reason,
        "metrics": dict(data["metrics"]),  # 全量快照：任一 metric 的历史下界都可验证（t14 F1）
    }
    return data, record


def baseline_retire(data: dict, metric: str, value: int, reason: str, evidence: str) -> tuple[dict, dict]:
    """退役下调唯一写入口（kind=retire）：架构级删除（如 L2 投影层退役）sanctioned 下调。

    约束：reason（裁定说明）+ evidence（A 级证据指针）双留痕；kind=retire 记录在完整性
    校验中重置该 metric 历史下界为 new（豁免仅限本 kind；手工 json 改写依旧被 sha 链+
    下调检查拦截——AGENTS §5：改门禁须单独 commit 写明基线影响）。
    """
    if metric not in METRIC_KEYS:
        raise BaselineFormatError(f"未知指标 {metric!r}（固定键集：{METRIC_KEYS}）")
    if not isinstance(value, int) or isinstance(value, bool) or value < 0:
        raise ValueError(f"value 必须是非负整数，实际 {value!r}")
    reason = (reason or "").strip()
    evidence = (evidence or "").strip()
    if not reason or not evidence:
        raise ValueError("retire 必须 --reason（裁定）与 --evidence（A 级证据）双留痕")
    old = int(data["metrics"].get(metric, 0))
    data["metrics"][metric] = value
    record = {
        "ts": datetime.now(timezone.utc).isoformat(timespec="seconds"),
        "kind": "retire",
        "metric": metric,
        "old": old,
        "new": value,
        "reason": reason,
        "evidence": evidence,
        "metrics": dict(data["metrics"]),
    }
    return data, record


def baseline_tolerate(data: dict, gate: str, item: str, bug: str, reason: str) -> tuple[dict, dict]:
    """登记显式 TOLERATED 已知偏差（AGENTS.md §6：必须注明 BUG 编号）。"""
    reason = (reason or "").strip()
    bug = (bug or "").strip()
    if not reason:
        raise ValueError("TOLERATED 登记必须 --reason 留说明")
    if not bug:
        raise ValueError("TOLERATED 登记必须 --bug 注明 BUG 编号（AGENTS.md §6）")
    entry = {"gate": gate, "item": item, "bug": bug, "reason": reason}
    data["tolerated"].append(entry)
    record = {
        "ts": datetime.now(timezone.utc).isoformat(timespec="seconds"),
        "kind": "tolerated",
        "gate": gate,
        "item": item,
        "bug": bug,
        "reason": reason,
        "metrics": dict(data["metrics"]),  # 全量快照（t14 F1）
    }
    return data, record


def current_metrics(baseline: dict) -> dict[str, int]:
    """现值采集（单一实现，status/check/all/自检共用）。来源缺失 = 0，显式打印。"""
    metrics = dict.fromkeys(METRIC_KEYS, 0)

    anchor = find_sha_anchor()
    if anchor:
        try:
            entries = parse_sha256sums(anchor)
        except ValueError:
            entries = {}
        ok = 0
        for rpath, want in entries.items():
            if not rpath.startswith("rom/"):
                continue
            p = ROOT / rpath
            if p.is_file() and sha256_file(p) == want:
                ok += 1
        metrics["rom_files_verified"] = ok

    seed_dir = ROOT / "reference" / "seed"
    if seed_dir.is_dir():
        metrics["seed_projection_files"] = sum(1 for p in seed_dir.rglob("*") if p.is_file())

    ledger = ROOT / "data" / "naming" / "ledger.jsonl"
    if ledger.is_file():
        metrics["naming_ledger_entries"] = sum(
            1 for line in ledger.read_text(encoding="utf-8").splitlines() if line.strip()
        )

    metrics["assets_manifest_entries"] = len(baseline.get("assets", {}))

    knowledge_dir = ROOT / "docs" / "knowledge"
    if knowledge_dir.is_dir():
        metrics["knowledge_entries"] = sum(
            1 for p in knowledge_dir.rglob("*.md") if p.name != "README.md"
        )

    crates = ROOT / "crates"
    if crates.is_dir():
        count = 0
        for p in crates.rglob("*.rs"):
            count += p.read_text(encoding="utf-8", errors="replace").count("#[test]")
        metrics["rust_test_count"] = count

    matrix_path = ROOT / "data" / "status" / "completeness_matrix.json"
    if matrix_path.is_file():
        matrix = json.loads(matrix_path.read_text(encoding="utf-8"))
        cells = matrix.get("cells", {})
        metrics["completeness_cells"] = sum(
            1 for v in cells.values() if isinstance(v, dict) and v.get("covered")
        )
    return metrics


def ratchet_rows(baseline: dict) -> list[tuple[str, int, int, str]]:
    """返回 (metric, 基线, 现值, 状态)。现值低于基线 = FAIL；高于基线 = PENDING 显式提示。"""
    measured = current_metrics(baseline)
    rows = []
    for key in METRIC_KEYS:
        old = int(baseline["metrics"].get(key, 0))
        new = int(measured[key])
        if new < old:
            state = "FAIL（现值低于基线，ratchet 违规）"
        elif new > old:
            state = "PENDING（现值高于基线：请 baseline update --reason 上调并在 commit 说明）"
        else:
            state = "OK"
        rows.append((key, old, new, state))
    return rows


# ---------------------------------------------------------------- 门禁实现
# 每个 runner 返回 (verdict, detail)。未达启用前置 ⇒ (SKIP, 显式原因)。

def gate_rom_integrity() -> tuple[str, str]:
    anchor = find_sha_anchor()
    if anchor is None:
        return FAIL, "SHA256SUMS 锚点缺失（rom/SHA256SUMS 或 data/status/baselines/SHA256SUMS）"
    try:
        entries = parse_sha256sums(anchor)
    except ValueError as exc:
        return FAIL, str(exc)
    if not entries:
        return FAIL, f"{rel(anchor)} 无任何登记条目"
    problems = []
    if "rom/Metroid (USA).nes" not in entries:
        problems.append("rom/Metroid (USA).nes 未登记于 SHA256SUMS")
    if "data/status/baselines/baseline.json" not in entries:
        problems.append("data/status/baselines/baseline.json 未纳入 sha 锚点管理（t10 R1）")
    if "data/status/baselines/baseline_history.jsonl" not in entries:
        problems.append("data/status/baselines/baseline_history.jsonl 未纳入 sha 锚点管理（t14 F1）")
    if "data/status/coverage_ledger.baseline.json" not in entries:
        problems.append(
            "data/status/coverage_ledger.baseline.json 未纳入 sha 锚点管理（覆盖 ratchet 锚可手改）"
        )
    for rpath, want in sorted(entries.items()):
        p = ROOT / rpath
        if not p.is_file():
            problems.append(f"{rpath}: 文件缺失")
            continue
        # 状态文件=文本锚点（LF 归一判定）；rom/ 及其他=二进制（原始字节判定）
        got = sha256_text_file(p) if rpath in STATE_ANCHOR_FILES else sha256_file(p)
        if got != want:
            extra = "【rom/ 任何字节改动=严重违规】" if rpath.startswith("rom/") else "【基线文件被手工改动】"
            problems.append(f"{rpath}: sha256 不符（锚点 {want[:12]}… 实际 {got[:12]}…）{extra}")
    if problems:
        return FAIL, "; ".join(problems)
    return PASS, (f"{len(entries)} 个锚点文件 sha256 一致（rom/Metroid (USA).nes={entries['rom/Metroid (USA).nes'][:16]}…"
                  f"；baseline.json 纳入 sha 锚点管理）")


def gate_seed_integrity() -> tuple[str, str]:
    seed_dir = ROOT / "reference" / "seed"
    if not seed_dir.is_dir():
        return missing_precondition(load_baseline(), "seed-integrity", SKIP,
                                    "reference/seed/ 不存在（S1 交付后启用；D3 冻结基准）")
    baseline = load_baseline()
    frozen = baseline.get("seed", {})
    if not frozen:
        return FAIL, "reference/seed/ 已存在但 baseline.json 的 seed 段为空：投影基准未冻结（D3：先冻结再改动）"
    problems = []
    actual = {p.relative_to(ROOT).as_posix(): p for p in seed_dir.rglob("*") if p.is_file()}
    for rpath, meta in sorted(frozen.items()):
        p = actual.get(rpath)
        if p is None:
            problems.append(f"{rpath}: 基线登记的投影文件缺失")
            continue
        got = sha256_text_file(p)
        if meta.get("sha256") != got:
            problems.append(f"{rpath}: sha256 与冻结基准不符")
        if meta.get("lines") != sum(1 for _ in open(p, encoding="utf-8", errors="replace")):
            problems.append(f"{rpath}: 行数与冻结基准不符")
    for rpath in sorted(set(actual) - set(frozen)):
        problems.append(f"{rpath}: 未登记于冻结基准（新增投影需 baseline 更新 + commit 说明）")
    if problems:
        return FAIL, "; ".join(problems)
    detail = f"{len(frozen)} 个投影文件 sha+行数 与冻结基准一致"
    if (ROOT / "reference" / "src").is_dir():
        detail += "; reference/src/ 轨道 trace 比对：SKIP（oracle trace 未建立，显式跳过）"
    return PASS, detail


def gate_assets_manifest() -> tuple[str, str]:
    baseline = load_baseline()
    assets = baseline.get("assets", {})
    if not assets:
        manifest_p = ROOT / "data" / "content" / "manifest.json"
        if not manifest_p.is_file():
            return FAIL, "data/content/manifest.json 缺失（ContentPack 作者清单必须存在；content-boundary 同判）"
        try:
            manifest = json.loads(manifest_p.read_text(encoding="utf-8"))
        except (OSError, json.JSONDecodeError) as exc:
            return FAIL, f"data/content/manifest.json 无法解析: {exc}"
        if manifest.get("schema_version") != 2:
            return FAIL, f"data/content/manifest.json schema_version={manifest.get('schema_version')!r} != 2"
        entries = manifest.get("assets", [])
        problems = []
        checked = 0
        for entry in entries:
            if not isinstance(entry, dict):
                problems.append("assets 条目不是对象")
                continue
            path = entry.get("path")
            if not isinstance(path, str) or not path or path.startswith("/") or ".." in Path(path).parts:
                problems.append(f"assets 条目 path 非法: {path!r}")
                continue
            if not (ROOT / "data" / "content" / path).is_file():
                problems.append(f"{path}: 作者资产文件缺失")
            checked += 1
        if problems:
            return FAIL, "; ".join(problems)
        return PASS, f"baseline assets 0 条；data/content 作者清单 {checked} 条路径存在（ContentPack 资产口径）"
    problems = []
    for rpath, meta in sorted(assets.items()):
        p = ROOT / rpath
        if not p.is_file():
            problems.append(f"{rpath}: 资产文件缺失")
            continue
        if meta.get("sha256") != sha256_file(p):
            problems.append(f"{rpath}: sha256 与清单不符")
        if "size" in meta and meta["size"] != p.stat().st_size:
            problems.append(f"{rpath}: size 与清单不符")
    if problems:
        return FAIL, "; ".join(problems)
    return PASS, f"{len(assets)} 条资产 sha256/size 与 baseline.json assets 一致"


def ledger_id_problems(ids: list[tuple[int, str]]) -> list[str]:
    """纯函数（自检可注入）：ids=[(行号, id)]——重复 ID ⇒ 撞号报错；N- 序列非单调 ⇒ 报错。"""
    errs: list[str] = []
    seen: dict[str, int] = {}
    for i, rid in ids:
        if rid in seen:
            errs.append(f"ID 撞号: {rid}（第{seen[rid]}行与第{i}行重复——并行 append 竞态面）")
        else:
            seen[rid] = i
    nums = [int(m.group(1)) for _, rid in ids for m in [re.match(r"^N-(\d+)$", rid)] if m]
    if nums != sorted(nums):
        errs.append("ID 序列非单调递增（乱序=并行写入/重排残留）")
    return errs


def gate_naming_ledger() -> tuple[str, str]:
    ledger = ROOT / "data" / "naming" / "ledger.jsonl"
    if not ledger.is_file():
        return missing_precondition(load_baseline(), "naming-ledger", SKIP,
                                    "data/naming/ledger.jsonl 不存在（台账创建后自动启用）")
    lines = [line for line in ledger.read_text(encoding="utf-8").splitlines() if line.strip()]
    if not lines:
        return SKIP, "台账为空（0 条记录，显式 SKIP；出现 rename 记录后自动启用）"
    problems: list[str] = []
    warnings: list[str] = []
    for i, line in enumerate(lines, 1):
        try:
            rec = json.loads(line)
        except json.JSONDecodeError as exc:
            problems.append(f"第{i}行 JSON 解析失败: {exc}")
            continue
        if not isinstance(rec, dict):
            problems.append(f"第{i}行不是 JSON 对象")
            continue
        evidence = rec.get("evidence", rec.get("证据"))
        if not isinstance(evidence, str) or not evidence.strip():
            problems.append(f"第{i}行缺 evidence（每条 rename 必须有可复现指针，AGENTS.md §2/§3）")
        elif not re.search(r"(0x[0-9A-Fa-f]+|bank\d+|[:：#/]|\.\w)", evidence):
            problems.append(f"第{i}行 evidence 不含可复现指针: {evidence!r}")
        confidence = rec.get("confidence", rec.get("置信"))
        if confidence is None:
            warnings.append(f"第{i}行缺 confidence（建议与 evidence 配套记录 0-100）")
        elif isinstance(confidence, bool) or not isinstance(confidence, (int, float)) or not 0 <= confidence <= 100:
            problems.append(f"第{i}行 confidence 非 0-100 数值: {confidence!r}")
    # ID 唯一性+单调性（撞号案机械护栏，lead 2026-10-15：链规 13a 人规的机械兜底——
    # port2/porter 并行 append 双写 N-0061..64 案；重复 ID 或逆序 ⇒ FAIL）
    ids = []
    for i, line in enumerate(lines, 1):
        try:
            rec = json.loads(line)
        except json.JSONDecodeError:
            continue
        rid = rec.get("id") if isinstance(rec, dict) else None
        if isinstance(rid, str):
            ids.append((i, rid))
    problems.extend(ledger_id_problems(ids))
    detail = f"{len(lines)} 条记录逐条校验证据指针"
    if warnings:
        detail += "；WARN（显式）: " + "; ".join(warnings)
    if problems:
        return FAIL, "; ".join(problems)
    return PASS, detail


def gate_knowledge_format() -> tuple[str, str]:
    knowledge_dir = ROOT / "docs" / "knowledge"
    if not knowledge_dir.is_dir():
        return missing_precondition(load_baseline(), "knowledge-format", PASS,
                                    "0 检对象（docs/knowledge/ 尚不存在，建立后自动开始校验；显式打印非静默）")
    entries = [p for p in sorted(knowledge_dir.rglob("*.md")) if p.name != "README.md"]
    if not entries:
        return PASS, "0 检对象（docs/knowledge/ 为空）"
    problems = []
    for p in entries:
        text = p.read_text(encoding="utf-8", errors="replace")
        m = re.match(r"^---\n(.*?)\n---\n", text, re.S)
        if not m:
            problems.append(f"{rel(p)}: 缺 frontmatter")
            continue
        tm = re.search(r"^type:\s*([A-Za-z_-]+)\s*$", m.group(1), re.M)
        if not tm:
            problems.append(f"{rel(p)}: frontmatter 缺 type")
            continue
        ktype = tm.group(1)
        if ktype not in KNOWLEDGE_TYPES:
            problems.append(f"{rel(p)}: type={ktype!r} 不在 {sorted(KNOWLEDGE_TYPES)}")
        elif not p.name.startswith(f"{ktype}-"):
            problems.append(f"{rel(p)}: 文件名须以 '{ktype}-' 前缀（写入规则见 docs/knowledge/README.md）")
    if problems:
        return FAIL, "; ".join(problems)
    return PASS, f"{len(entries)} 条知识条目 frontmatter/type/文件名前缀合规"


MD_LINK_RE = re.compile(r"\[[^\]]*\]\(([^)]+)\)")


def gate_docs_links() -> tuple[str, str]:
    problems = []
    n_files = 0
    n_links = 0
    for md in iter_markdown_files():
        n_files += 1
        text = md.read_text(encoding="utf-8", errors="replace")
        for m in MD_LINK_RE.finditer(text):
            target = m.group(1).strip()
            if target.startswith(("http://", "https://", "#", "mailto:")):
                continue
            target = target.split("#")[0]
            if not target:
                continue
            n_links += 1
            resolved = (md.parent / target).resolve()
            if not resolved.exists():
                problems.append(f"{rel(md)} → {m.group(1)}（目标不存在）")
    if problems:
        shown = "; ".join(problems[:10])
        if len(problems) > 10:
            shown += f"；…共 {len(problems)} 条"
        return FAIL, shown
    return PASS, f"{n_files} 个 md / {n_links} 条本地链接全部有效"


def gate_rust_tests() -> tuple[str, str]:
    if not (ROOT / "crates").is_dir() or not (ROOT / "Cargo.toml").is_file():
        return SKIP, "crates/ 尚未创建（创建后自动启用）"
    try:
        proc = subprocess.run(
            ["cargo", "test", "--workspace"],
            cwd=ROOT,
            capture_output=True,
            text=True,
            encoding="utf-8",
            errors="replace",
            env=_child_env(),
            timeout=1200,  # infra scaling：穷举测试迭代数增长（39 穷举循环+4 重嵌套（256^4=4.3e9 迭代））——warm cache 647s 已超 600s 预算——600s→1200s（基线影响：rust_test_count 587→1241（PENDING）+timeout 600s→1200s）
        )
    except subprocess.TimeoutExpired:
        return FAIL, "cargo test --workspace 超时（>600s）——事故②修复面：锁等待/挂死测不无限阻塞，超时=FAIL 显式"
    if proc.returncode != 0:
        tail = ((proc.stdout or "") + (proc.stderr or "")).strip().splitlines()[-5:]
        return FAIL, "cargo test --workspace 失败: " + " | ".join(tail)
    baseline = load_baseline()
    measured = current_metrics(baseline)["rust_test_count"]
    floor = int(baseline["metrics"].get("rust_test_count", 0))
    if measured < floor:
        return FAIL, f"测试数 ratchet 违规：现值 {measured} < 基线 {floor}"
    return PASS, f"cargo test --workspace 通过；测试数 {measured}（基线 {floor}）"


def gate_rust_fmt() -> tuple[str, str]:
    """全库 rustfmt 一致性：`cargo fmt --all -- --check`（2026-12-27 用户裁定，pre-commit 强制格式）。

    配置源 = 仓库根 `rustfmt.toml`（max_width = 120）。只做纯格式检查，不改写文件。
    """
    if not (ROOT / "crates").is_dir() or not (ROOT / "Cargo.toml").is_file():
        return SKIP, "crates/ 尚未创建（创建后自动启用）"
    try:
        proc = subprocess.run(
            ["cargo", "fmt", "--all", "--", "--check"],
            cwd=ROOT,
            capture_output=True,
            text=True,
            encoding="utf-8",
            errors="replace",
            env=_child_env(),
            timeout=180,
        )
    except subprocess.TimeoutExpired:
        return FAIL, "cargo fmt --all -- --check 超时（>180s）"
    if proc.returncode != 0:
        tail = ((proc.stdout or "") + (proc.stderr or "")).strip().splitlines()[-8:]
        return FAIL, "rustfmt 不一致（请先 cargo fmt --all）: " + " | ".join(tail)
    return PASS, "cargo fmt --all -- --check 通过（rustfmt.toml max_width=120）"


def _child_env() -> dict:
    """子进程固定 UTF-8 输出（Windows 适配：缺省 locale=GBK 时子进程中文/UTF-8 字节
    与父侧解码不匹配——轻则乱码，重则 reader 线程炸掉把 stdout 变 None 掩盖真因）。
    CARGO_TARGET_DIR 每窗隔离（选项③（避免共享锁））：多窗并行 gates check（commit-msg hook（cargo test --workspace（共享 build 目录锁（串行化））））——每窗独立 build 目录（避免共享锁）。
    基线影响：CARGO_TARGET_DIR 每窗独立（避免共享锁（串行化））——infra scaling（非调阈值/加白名单掩盖）。"""
    env = dict(os.environ, PYTHONUTF8="1")
    # CARGO_TARGET_DIR 每 worktree 隔离（选项③（避免共享锁））——per-worktree（保留增量编译缓存（避免跨 worktree 锁争））
    # 非 per-PID（per-PID 每次全量重建（增量编译缓存被摧毁））——锁堆根因修复（§4（门禁/并发锁层（非代码层）））
    if "CARGO_TARGET_DIR" not in env:
        import hashlib
        wt_key = hashlib.sha256(str(ROOT).encode()).hexdigest()[:8]
        env["CARGO_TARGET_DIR"] = f"/tmp/tgt-gates-{wt_key}"
    return env


# ---------------------------------------------------------------- L4 自动对拍门禁（FCEUX-wine/gen4，#455）
L4_FCEUX_REF_DIR = Path("shots_fceux") / "gen4"
L4_FCEUX_MATRIX_REL = Path("shots_rust") / "matrix.fceux.json"
L4_RUN_TIMEOUT_S = 1800  # L4 对拍外层篱笆（防挂死；FCEUX-wine 采集耗时视机器计）


def gate_l4_fceux() -> tuple[str, str] | None:
    """L4 判定腿切 FCEUX-wine/gen4（#455）。返回 None = 参考面不存在（调用方 fail-closed）。

    fail-closed：参考目录/矩阵缺失、judge rc≠0、矩阵非 l4-fceux-gen4、cells 非法 ⇒ FAIL。
    ratchet 基线（按旧 Mesen 世代登记）不在此代际比较——显式注记「腿切换、基线未动」。
    """
    judge = ROOT / "tools" / "l4_fceux_judge.py"
    ref_dir = ROOT / L4_FCEUX_REF_DIR
    out = ROOT / L4_FCEUX_MATRIX_REL
    if not judge.is_file():
        return None
    if not ref_dir.is_dir():
        return FAIL, (f"L4 FCEUX 参考缺位（{rel(ref_dir)} 不存在）——Mesen2 已退役，"
                      "不得回退旧腿；fail-closed（见 docs/findings/l4-gate-leg-switch.md）")
    try:
        proc = subprocess.run(
            [sys.executable, str(judge), "--ref-dir", str(ref_dir), "--out", str(out)],
            cwd=ROOT, capture_output=True, text=True, encoding="utf-8",
            errors="replace", env=_child_env(), timeout=L4_RUN_TIMEOUT_S)
    except subprocess.TimeoutExpired:
        return FAIL, f"L4 FCEUX 判定腿超时（>{L4_RUN_TIMEOUT_S}s）"
    tail = " | ".join(((proc.stdout or "") + (proc.stderr or "")).strip().splitlines()[-3:])
    if proc.returncode not in (0, 1):
        return FAIL, f"L4 FCEUX 判定腿 exit {proc.returncode}（fail-closed）: {tail}"
    if not out.is_file():
        return FAIL, f"FCEUX 判定腿未产出 {rel(out)}（fail-closed）"
    try:
        matrix = json.loads(out.read_text(encoding="utf-8"))
    except Exception as exc:  # noqa: BLE001
        return FAIL, f"{rel(out)} 解析失败（fail-closed）: {exc}"
    if matrix.get("schema") != "l4-fceux-gen4":
        return FAIL, f"{rel(out)} 非 gen4 FCEUX 矩阵（schema={matrix.get('schema')!r}，fail-closed）"
    summ = matrix.get("summary") or {}
    try:
        cells = int(summ.get("cells", 0)); match = int(summ.get("match", 0))
        diff = int(summ.get("diff", 0)); blocked = int(summ.get("blocked", 0))
    except Exception as exc:  # noqa: BLE001
        return FAIL, f"FCEUX 矩阵 summary 不可解析（fail-closed）: {exc}"
    if cells <= 0 or match + diff + blocked != cells:
        return FAIL, f"FCEUX 矩阵计数不自洽（cells={cells} match={match} diff={diff} blocked={blocked}）"
    note = ("判定腿=FCEUX-wine/gen4（visible-224 + 调色板最近邻，无容差）；"
            "旧 Mesen ratchet 基线未改、本代际不比 ratchet（腿切换，见 docs/findings/l4-gate-leg-switch.md）")
    if blocked:
        return FAIL, f"L4 FCEUX 判定腿有未判定格 {blocked} 个（fail-closed）｜{note}"
    return PASS, (f"L4 FCEUX 判定腿可跑：{cells} 格（match {match} diff {diff} blocked {blocked}）"
                  f"｜{note}｜judge: {tail[:200]}")


def gate_l4() -> tuple[str, str]:
    """L4 自动对拍门禁：FCEUX-wine/gen4 判定腿（#455；旧 Mesen 腿随 Task 8 退役）。

    fail-closed：参考目录/矩阵/judge 缺失或异常 ⇒ FAIL（不静默跳过）。"""
    leg = gate_l4_fceux()
    if leg is None:
        return FAIL, (
            f"L4 FCEUX 判定腿前置缺失（{L4_FCEUX_REF_DIR.as_posix()} 或 tools/l4_fceux_judge.py 不存在）；"
            "旧 Mesen 判定腿已随 Task 8 退役，不得静默跳过。")
    return leg


def gate_completeness_ratchet() -> tuple[str, str]:
    matrix_path = ROOT / "data" / "status" / "completeness_matrix.json"
    if not matrix_path.is_file():
        return SKIP, "完备性矩阵未建立（data/status/completeness_matrix.json；矩阵建立后自动启用）"
    baseline = load_baseline()
    measured = current_metrics(baseline)["completeness_cells"]
    floor = int(baseline["metrics"].get("completeness_cells", 0))
    if measured < floor:
        return FAIL, f"完备性覆盖 ratchet 违规：已覆盖格 {measured} < 基线 {floor}"
    return PASS, f"完备性已覆盖格 {measured}（基线 {floor}，只增不降）"


# ---------------------------------------------------------------- coverage-ratchet（Task 4）

COVERAGE_LEDGER_PATH = ROOT / "data" / "status" / "coverage_ledger.json"
COVERAGE_BASELINE_PATH = ROOT / "data" / "status" / "coverage_ledger.baseline.json"
COVERAGE_KINDS = ("mechanism",)
COVERAGE_STATES = ("unobserved", "route-only", "verified")
COVERAGE_STATE_RANK = {state: index for index, state in enumerate(COVERAGE_STATES)}


def _coverage_counts(items: list[dict]) -> dict[str, int]:
    return {state: sum(1 for item in items if item.get("state") == state) for state in COVERAGE_STATES}


def _coverage_at_least(counts: dict[str, int], state: str) -> int:
    return sum(counts[s] for s in COVERAGE_STATES[COVERAGE_STATE_RANK[state]:])


def coverage_ratchet_violations(ledger: dict, baseline: dict) -> list[str]:
    """覆盖台账只升不降：累计 state 计数不减 + id 集合不减 + 条目证据可机械核验。"""
    problems: list[str] = []
    items = ledger.get("items") if isinstance(ledger, dict) else None
    if not isinstance(items, list):
        return ["台账根必须含 items 列表"]
    seen: set[str] = set()
    counts = dict.fromkeys(COVERAGE_STATES, 0)
    states: dict[str, str] = {}
    for item in items:
        if not isinstance(item, dict):
            problems.append("台账条目必须是对象")
            continue
        entry_id = item.get("id")
        state = item.get("state")
        if not isinstance(entry_id, str) or not entry_id:
            problems.append("台账条目缺 id")
            continue
        if entry_id in seen:
            problems.append(f"台账 id 重复：{entry_id}")
            continue
        seen.add(entry_id)
        kind = item.get("kind")
        if kind not in COVERAGE_KINDS:
            problems.append(f"台账 {entry_id} 的 kind 非法：{kind!r}")
        evidence = item.get("evidence")
        if not isinstance(evidence, list) or not evidence:
            problems.append(f"evidence 缺失：{entry_id}")
        elif not all(isinstance(path, str) and path for path in evidence):
            problems.append(f"evidence 含非字符串/空路径：{entry_id}")
        else:
            for path in evidence:
                target = ROOT / path
                if not target.exists() or target.is_dir():
                    problems.append(f"evidence 不存在：{entry_id} -> {path}")
        if state not in COVERAGE_STATE_RANK:
            problems.append(f"台账 {entry_id} 的 state 非法：{state!r}")
            continue
        states[entry_id] = state
        counts[state] += 1
    base_counts = baseline.get("counts") if isinstance(baseline, dict) else None
    if not isinstance(base_counts, dict):
        return problems + ["基线缺 counts 对象"]
    for index, state in enumerate(COVERAGE_STATES):
        got = sum(counts[s] for s in COVERAGE_STATES[index:])
        floor = sum(
            int(base_counts.get(s, 0)) for s in COVERAGE_STATES[index:]
            if isinstance(base_counts.get(s, 0), int) and not isinstance(base_counts.get(s, 0), bool)
        )
        if any(
            not isinstance(base_counts.get(s, 0), int) or isinstance(base_counts.get(s, 0), bool)
            or base_counts.get(s, 0) < 0
            for s in COVERAGE_STATES
        ):
            problems.append("基线 counts 含非法值")
            break
        if got < floor:
            problems.append(f"state 累计计数回退：{state} {got} < 基线 {floor}")
    base_ids = baseline.get("ids")
    if not isinstance(base_ids, list) or not all(isinstance(x, str) for x in base_ids):
        problems.append("基线缺 ids 字符串列表")
        base_ids = []
    missing = [entry_id for entry_id in base_ids if entry_id not in seen]
    if missing:
        problems.append("条目 id 集合减少：" + ", ".join(missing))
    base_states = baseline.get("states")
    if isinstance(base_states, dict):
        for entry_id, old_state in base_states.items():
            if entry_id not in states or old_state not in COVERAGE_STATE_RANK:
                continue
            if COVERAGE_STATE_RANK[states[entry_id]] < COVERAGE_STATE_RANK[old_state]:
                problems.append(
                    f"条目 state 回退：{entry_id} {states[entry_id]} < 基线 {old_state}"
                )
    return problems

def gate_coverage_ratchet(
    ledger_path: Path | None = None,
    baseline_path: Path | None = None,
) -> tuple[str, str]:
    ledger_path = ledger_path or COVERAGE_LEDGER_PATH
    baseline_path = baseline_path or COVERAGE_BASELINE_PATH
    ledger_exists = ledger_path.is_file()
    baseline_exists = baseline_path.is_file()
    if not ledger_exists and not baseline_exists:
        return SKIP, "覆盖台账与基线均未建立（tools/coverage_ledger.py --init 后启用）"
    if not ledger_exists:
        return FAIL, (
            "台账被删除（基线存在）：data/status/coverage_ledger.json 缺失；"
            "删台账不算停用，必须恢复台账或显式裁定"
        )
    if not baseline_exists:
        return FAIL, "覆盖台账基线缺失（data/status/coverage_ledger.baseline.json）；拒绝无基线通过"
    try:
        ledger = json.loads(ledger_path.read_text(encoding="utf-8"))
        baseline = json.loads(baseline_path.read_text(encoding="utf-8"))
    except json.JSONDecodeError as exc:
        return FAIL, f"覆盖台账/基线 JSON 损坏：{exc}"
    provenance = [
        key for key in ("reason", "updated_at")
        if not isinstance(baseline.get(key), str) or not baseline.get(key).strip()
    ]
    if provenance:
        return FAIL, (
            "覆盖台账基线缺 CLI 留痕（" + "/".join(provenance) + "）：基线只能由 "
            "tools/coverage_ledger.py --init|--update --reason 产生，手工编辑不可采信"
        )
    problems = coverage_ratchet_violations(ledger, baseline)
    if problems:
        return FAIL, "覆盖 ratchet 违规：" + "；".join(problems)
    counts = {state: 0 for state in COVERAGE_STATES}
    for item in ledger["items"]:
        counts[item["state"]] += 1
    return PASS, (
        f"覆盖条目 {len(ledger['items'])}（unobserved {counts['unobserved']} / "
        f"route-only {counts['route-only']} / verified {counts['verified']}）；"
        "累计 state 计数与 id 集合只增不降，evidence 路径存在"
    )

# ---------------------------------------------------------------- proof-checks 退役（Task 8）
# 旧核心 int-x/int-y 形式化证明（int_x_smt_proof.py + game-oracle int-x/int-y 二进制）随
# legacy-core/game-oracle 退役；证明覆盖降级登记于 gates/README.md 与退役账本。
# PROOF_ROM_REL 仍被 asset-pack 门禁（:2787+）使用，保留。
PROOF_ROM_REL = Path("rom") / "Metroid (USA).nes"


# ---------------------------------------------------------------- tree-coherence（提交树一致性）
# 事故根因（945fe41 缺 nmi.rs，2026-10-15）：pre-commit 验的是**工作树**——未跟踪件在盘
# 掩盖提交树破（mod 引用目标没进 commit，新 checkout/CI 构建即炸）。机械门：staged/tracked
# Rust 源的 `mod X;` 引用目标必须在**提交树**（git ls-files ∪ staged）内；工作区存在而
# 提交树缺失 = 破树掩蔽，FAIL 并点名 git add。

RUST_MOD_DECL_RE = re.compile(
    r"^\s*(?:pub(?:\([^)]*\))?\s+)?mod\s+([A-Za-z_][A-Za-z0-9_]*)\s*;", re.M)


def rust_mod_coherence_errors(sources: dict[str, str], present: set[str]) -> list[str]:
    """纯函数（自检可注入）：sources={路径:内容}，present=提交树内 .rs 路径集。
    每个 `mod X;` 声明须解析到 <dir>/X.rs 或 <dir>/X/mod.rs ∈ present；否则报错。
    （行内 `mod X { … }` 块不在声明形，不匹配；`#[path=…]` 特例记局限不做展开。）"""
    errs: list[str] = []
    for path in sorted(sources):
        base = path.rsplit("/", 1)[0] if "/" in path else ""
        for m in RUST_MOD_DECL_RE.finditer(sources[path]):
            name = m.group(1)
            cands = ([f"{base}/{name}.rs", f"{base}/{name}/mod.rs"] if base
                     else [f"{name}.rs", f"{name}/mod.rs"])
            if not any(c in present for c in cands):
                errs.append(
                    f"{path}: `mod {name};` 解析失败——{cands[0]}（或 {cands[1]}）不在提交树"
                    f"（若工作区存在=未跟踪件掩盖破树，git add 后重提）")
    return errs


def gate_tree_coherence() -> tuple[str, str]:
    """提交树 mod 引用解析（未跟踪件掩盖破树侦测）。

    v2 语义修正（pathspec commit 实证，2026-10-15）：git 查询**剥 GIT_INDEX_FILE**——
    pathspec commit 时 hook 持 temp index（仅 commit 内容），混用它与 worktree 内容
    =跨源误报（docs-only 提交被他人未入库 WIP 连坐）。真 index 语义=「tracked∪staged
    全景」，专抓「目标文件真不在树」（untracked 掩蔽类）。"""
    clean_env = {k: v for k, v in os.environ.items() if k != "GIT_INDEX_FILE"}
    try:
        tracked = subprocess.run(["git", "ls-files", "*.rs"], cwd=ROOT, capture_output=True,
                                 text=True, encoding="utf-8", errors="replace", env=clean_env)
        staged = subprocess.run(["git", "diff", "--cached", "--name-only"], cwd=ROOT,
                                capture_output=True, text=True, encoding="utf-8",
                                errors="replace", env=clean_env)
        if tracked.returncode != 0 or staged.returncode != 0:
            return FAIL, "git 查询失败（fail-loud，提交树一致性不可判）"
    except OSError as exc:
        return FAIL, f"git 不可达（fail-loud）: {exc}"
    tracked_rs = {p for p in tracked.stdout.splitlines() if p.strip().endswith(".rs")}
    staged_rs = {p for p in staged.stdout.splitlines() if p.strip().endswith(".rs")}
    present = tracked_rs | staged_rs          # 提交树面（tracked ∪ staged-new）
    sources: dict[str, str] = {}
    for p in sorted(present):
        # v3 语义（WIP 连坐封堵，2026-10-15）：读 **index 内容**（git show :path）——
        # 判「staged/committed 引用缺席文件」之破；worktree 未暂存 WIP（他人在途）
        # 不连坐拦提交。945fe41 形态（mod.rs 已提交而目标未入库）仍拦 ✓。
        blob = subprocess.run(["git", "show", f":{p}"], cwd=ROOT, capture_output=True,
                              text=True, encoding="utf-8", errors="replace", env=clean_env)
        if blob.returncode == 0:
            sources[p] = blob.stdout
    errs = rust_mod_coherence_errors(sources, present)
    if errs:
        shown = "; ".join(errs[:5])
        if len(errs) > 5:
            shown += f"；…共 {len(errs)} 条"
        return FAIL, shown
    return PASS, (f"{len(present)} 个提交树 .rs 文件 mod 引用全部解析"
                  f"（未跟踪件掩盖破树侦测就位；行内 mod 块/#[path] 特例记局限）")


# ---------------------------------------------------------------- doc-sync（双写同文门禁）
# r12 遗留-7（F3 类漂移防再发）：pipeline↔design 双写片段必须逐字同文——v5 的 CANON
# 提取手法泛化为机械门。提取正则对 (文件, 正则) 成对登记；捕获组去空白后须相等。

DOC_SYNC_PAIRS: list[tuple[str, tuple[str, str], tuple[str, str]]] = [
    ("unported-hit-face",
     ("docs/ai-decompile-pipeline.md", r"检测面=(panic payload.*?)；spec-writer"),
     ("docs/design/l3-gamecore-leg-verification.md", r"\| 实现缺口·unported!-hit \|([^|]*)\|")),
]


def doc_sync_errors(pairs, texts: dict[str, str]) -> list[str]:
    """纯函数（自检可注入）：texts={路径:全文}；每对提取捕获组比对。"""
    errs: list[str] = []
    for name, (pa, ra), (pb, rb) in pairs:
        ta, tb = texts.get(pa), texts.get(pb)
        if ta is None or tb is None:
            errs.append(f"{name}: 文件缺失（{pa if ta is None else pb}）")
            continue
        ma, mb = re.search(ra, ta), re.search(rb, tb)
        if not ma or not mb:
            errs.append(f"{name}: 片段提取失败（{pa if not ma else pb}——锚正则漂移）")
            continue
        if ma.group(1).strip() != mb.group(1).strip():
            errs.append(f"{name}: 不同文（{pa} vs {pb}）——F3 类漂移，改双侧同步")
    return errs


def gate_doc_sync() -> tuple[str, str]:
    texts: dict[str, str] = {}
    for _name, (pa, _ra), (pb, _rb) in DOC_SYNC_PAIRS:
        for p in (pa, pb):
            fp = ROOT / p
            if p not in texts:
                if not fp.is_file():
                    return FAIL, f"双写文件缺失（fail-loud）: {p}"
                texts[p] = fp.read_text(encoding="utf-8", errors="replace")
    errs = doc_sync_errors(DOC_SYNC_PAIRS, texts)
    if errs:
        return FAIL, "; ".join(errs)
    return PASS, (f"{len(DOC_SYNC_PAIRS)} 对双写片段逐字同文（提取锚核过；"
                  f"F3 类漂移机械拦截就位）")


SURFACE_PREFIXES = ("crates/", "gates/", "tools/", "data/status/")


def staged_surface_conflicts(unstaged: set[str], staged: set[str]) -> list[str]:
    """提交面一致性（纯函数）：判定「暂存面与工作树是否同源」。

    门禁跑在**工作树**上，提交进库的是**暂存面**。两者在门禁相关路径上不一致时，
    门禁结论描述的就不是被提交的树——c9ddefeb 实证：`extract.rs` 改了签名进库，
    `pack-tool/main.rs` 的调用点修复留在工作树 ⇒ 提交树不可构建，而 check 全绿。

    只在**本次提交触及门禁相关面**时才判（docs-only 提交不被他人 WIP 连坐——2026-10-15 教训）。
    返回冲突文件列表（空=一致）。
    """
    def surface(paths: set[str]) -> set[str]:
        return {p for p in paths if p.replace("\\", "/").lstrip("./").startswith(SURFACE_PREFIXES)}

    staged_s = surface(staged)
    if not staged_s:
        return []
    return sorted(surface(unstaged))


def gate_staged_surface() -> tuple[str, str]:
    """提交面一致性：暂存面触及门禁相关路径时，工作树不得再有同域未暂存改动。"""
    clean_env = {k: v for k, v in os.environ.items() if k != "GIT_INDEX_FILE"}
    try:
        staged = subprocess.run(["git", "diff", "--cached", "--name-only"], cwd=ROOT,
                                capture_output=True, text=True, encoding="utf-8",
                                errors="replace", env=clean_env)
        unstaged = subprocess.run(["git", "diff", "--name-only"], cwd=ROOT,
                                  capture_output=True, text=True, encoding="utf-8",
                                  errors="replace", env=clean_env)
        if staged.returncode != 0 or unstaged.returncode != 0:
            return FAIL, "git 查询失败（fail-loud，提交面一致性不可判）"
    except OSError as exc:
        return FAIL, f"git 不可达（fail-loud）: {exc}"
    conflicts = staged_surface_conflicts(
        {p.strip() for p in unstaged.stdout.splitlines() if p.strip()},
        {p.strip() for p in staged.stdout.splitlines() if p.strip()},
    )
    if conflicts:
        head = ", ".join(conflicts[:6]) + ("…" if len(conflicts) > 6 else "")
        return FAIL, (
            f"暂存面与工作树不同源：本次提交触及门禁相关路径，但这些同域改动未暂存——{head}"
            "｜门禁跑在工作树上，结论不描述被提交的树（c9ddefeb 破树实证）。"
            "处理：git add 一并提交，或 git checkout -- 丢弃。"
        )
    staged_n = len([l for l in staged.stdout.splitlines() if l.strip()])
    if staged_n == 0:
        return PASS, "无暂存内容（非提交态，不判）"
    return PASS, f"暂存面 {staged_n} 个文件；门禁相关域无未暂存改动（结论即被提交的树）"


def gate_shared_inode_locks() -> tuple[str, str]:
    """事故③护栏（2026-10-17）：CARGO_HOME 锁文件跨家共享 inode 机检。

    真因回顾：`cp -al` 硬链快照使 ~/.cargo 与 /tmp/cargo-home-* 的 .global-cache
    等锁文件**共享 inode**——fcntl 锁按 inode 记账，一家持锁=全家阻塞（「跑验证必
    卡死」）。重建快照忘删旧锁=复发面。机检：三锁文件（.global-cache/.package-cache/
    .package-cache-mutate）在全部 CARGO_HOME 候选间 inode 必须唯一（= `ls -i` uniq -d
    为空的跨家版）；共享 inode ⇒ FAIL（fail-loud）。
    """
    import glob as _glob
    homes = [Path.home() / ".cargo"]
    homes += [Path(p) for p in sorted(_glob.glob("/tmp/cargo-home-*"))]
    lock_names = (".global-cache", ".package-cache", ".package-cache-mutate")
    inode_map: dict[int, list[str]] = {}
    checked = 0
    for home in homes:
        if not home.is_dir():
            continue
        for name in lock_names:
            p = home / name
            if p.exists():
                try:
                    st = p.stat()
                except OSError:
                    continue
                inode_map.setdefault(st.st_ino, []).append(str(p))
                checked += 1
    shared = {ino: paths for ino, paths in inode_map.items() if len(paths) > 1}
    if shared:
        detail = "；".join(f"inode {ino}×{paths}" for ino, paths in list(shared.items())[:3])
        return FAIL, (f"共享 inode 锁检出（事故③复发面）: {detail}——"
                      "硬链快照忘删锁：断链或重建独立快照后复检")
    return PASS, f"共享 inode 锁 0（{checked} 锁文件/{len(homes)} 家 inode 全唯一）"


def gate_arch_contract() -> tuple[str, str]:
    """仓库红线哨（原 G12 结构哨，2026-11-15 按用户裁定 m21400 裁剪）：
    保留 `analysis/` 不入库红线（AGENTS §2）；**移除 G11 依赖方向判据**——
    重构期（域目录重划分）不设文件级依赖限制，拆分完成后再按新形态另立门禁。
    """
    problems: list[str] = []
    try:
        out = subprocess.run(["git", "ls-files", "analysis/"], capture_output=True,
                             text=True, check=False).stdout.strip()
        if out:
            problems.append("analysis/ 入库违线（红线）：" + out.splitlines()[0]
                            + ("…" if len(out.splitlines()) > 1 else ""))
    except OSError as exc:
        problems.append(f"git ls-files 失败: {exc}")
    if problems:
        return ("FAIL", "；".join(problems[:6]))
    return ("PASS", "analysis/ 不入库红线在位（G11 依赖方向判据已按 m21400 移除，重构期放开）")

# ---------------------------------------------------------------- 门禁注册表
# readme_state 必须与 gates/README.md「门禁清单」表的"状态"列逐字一致（selftest 自动比对）。

# --- 数据/代码边界（W1 起；设计见 docs/spec/data-code-separation.md）--------------------

DATA_BOUNDARY_REL = "data/status/data_boundary_allowlist.json"
# 账本三分母（W4 复盘·方案 A）：种类决定判据，不再用一个「字节字面量条数」判所有文件。
#   data    = 运行时游戏数据：必须进资产包，只减不增，迁完当次删条目
#   fixture = 验证期望数据：留仓、禁进包（extract 不得引用），不受 ratchet
#   symbol  = 符号元知识（地址表/表长等小表）：不受 ratchet，仅登记与说明
DATA_BOUNDARY_KINDS = ("data", "fixture", "symbol")
# const/static 数组头：本轮起按「顶层元素数」计（十进制/十六进制/元组/结构体一视同仁，
# 旧口径只认 `0xNN,` ⇒ items.rs（十进制结构体）、sound_data.rs（<512 条）整类隐身）。
_CONST_ARRAY_HEAD_RE = re.compile(
    r"\b(?:pub\s+)?(?:const|static)\s+([A-Za-z_][A-Za-z0-9_]*)\s*:[^=]*?=\s*(?:&\s*)?\[",
    re.S,
)
_BYTE_LIT_RE = re.compile(r"0x[0-9A-Fa-f]{2}\s*,")
# 允许接收 ROM 字节的路径（`tools-boundary`）——只有提取器与它的运行器。
ROM_BYTES_WHITELIST = {
    "crates/game-data/src/extract.rs",
    "crates/pack-tool/src/main.rs",
}
_ROM_PARAM_RE = re.compile(r"rom\s*:\s*&\s*\[\s*u8\s*\]")


def strip_rust_comments(text: str) -> str:
    """去 `//` 与 `/* */` 注释，保留字符串/字节串原文（注释里的 `0xNN` 不许计数）。"""
    out: list[str] = []
    i, n = 0, len(text)
    while i < n:
        c = text[i]
        if c == '"':
            j = i + 1
            while j < n:
                if text[j] == "\\":
                    j += 2
                    continue
                if text[j] == '"':
                    j += 1
                    break
                j += 1
            out.append(text[i:j])
            i = j
            continue
        if c == "/" and i + 1 < n and text[i + 1] == "/":
            while i < n and text[i] != "\n":
                i += 1
            continue
        if c == "/" and i + 1 < n and text[i + 1] == "*":
            j = text.find("*/", i + 2)
            i = n if j < 0 else j + 2
            continue
        out.append(c)
        i += 1
    return "".join(out)


def array_literal_elements(text: str) -> list[tuple[str, int]]:
    """纯函数：列出 `const/static NAME: T = [ … ]`（含 `= &[ … ]`）的顶层元素数。

    按括号深度数顶层逗号 ⇒ 对 `[u8; N]` 的十进制/十六进制嵌套、`[&[(u16,u8)]; 8]` 的
    元组、`&[Struct { … }]` 的结构体切片同样成立（旧 `0xNN,` 正则对后两者全盲）。
    """
    t = strip_rust_comments(text)
    found: list[tuple[str, int]] = []
    for m in _CONST_ARRAY_HEAD_RE.finditer(t):
        name = m.group(1)
        i = m.end() - 1
        depth = 0
        j = i
        while j < len(t):
            ch = t[j]
            if ch in "[({":
                depth += 1
            elif ch in "])}":
                depth -= 1
                if depth == 0:
                    break
            j += 1
        body = t[i + 1:j]
        if not body.strip():
            found.append((name, 0))
            continue
        d = 0
        count = 0
        k = 0
        while k < len(body):
            ch = body[k]
            if ch == '"':
                k += 1
                while k < len(body):
                    if body[k] == "\\":
                        k += 2
                        continue
                    if body[k] == '"':
                        k += 1
                        break
                    k += 1
                continue
            if ch in "[({":
                d += 1
            elif ch in "])}":
                d -= 1
            elif ch == "," and d == 0:
                count += 1
            k += 1
        if not body.rstrip().endswith(","):
            count += 1
        found.append((name, count))
    return found


def data_boundary_metrics(root: Path) -> dict[str, dict[str, int]]:
    """纯函数：逐文件算「数据体量」= max(const 数组顶层元素数, `0xNN` 字节字面量数)。

    两个分量互补：元素数抓十进制/结构体（items.rs）、字节数抓「一条记录摊成多字节」的
    字面量行（password_init.rs 的 19176 条 hex、sound_hook.rs 的 2701 条）。
    """
    out: dict[str, dict[str, int]] = {}
    for p in sorted((root / "crates").rglob("*.rs")):
        text = p.read_text(encoding="utf-8", errors="replace")
        elements = sum(n for _, n in array_literal_elements(text))
        bytes_ = len(_BYTE_LIT_RE.findall(strip_rust_comments(text)))
        try:
            key = str(p.relative_to(root)).replace(os.sep, "/")
        except ValueError:  # 理论不可达（p 由 root 派生）；保守退回 rel()
            key = rel(p)
        out[key] = {"elements": elements, "byte_literals": bytes_,
                    "metric": max(elements, bytes_)}
    return out


def data_boundary_warnings(root: Path, entries: list[dict]) -> list[str]:
    """账本条目里的越界形态（不是违规，但要显式打印——不静默）。"""
    warns: list[str] = []
    for e in entries:
        f, kind = e["file"], e["kind"]
        if kind == "fixture" and "/tests/" not in f and not f.split("/")[-1].startswith("test"):
            warns.append(f"{f}: fixture 类不在测试面（应移入 tests/ 或 #[cfg(test)]）——待挪")
        # 只降不留白：数据迁走后 max 必须随之下调/删条目，否则留出的余量就是将来的软化窗口
        if kind == "data":
            cur = data_boundary_metrics(root).get(f, {}).get("metric", 0)
            mx = int(e.get("max", 0))
            if 0 < cur < mx:
                warns.append(f"{f}: data 体量已降到 {cur}（登记 max={mx}）——"
                             "请下调 max 或删除条目（未下调=收益未锁定）")
    return warns


def data_boundary_violations(root: Path) -> list[str]:
    """数据边界（纯函数，可单测）：

    ①`crates/**/*.rs` 体量 > `threshold` 且不在账内 ⇒ 红（新增数据必须显式登记）
    ②`data` 类条目体量不得增长（只减不增：数据只许迁出，不许再进来）
    ③`data` 类条目体量归零 ⇒ 红（迁完必须当次删条目，防软化）
    ④`fixture` 类条目被提取器引用 ⇒ 红（验证数据绝不许进包）
    ⑤账本条目必须带 kind ∈ {data,fixture,symbol} 与 max
    ⑥`assets/*.pack` 必须在 .gitignore，且仓库里不得有 tracked 的 *.pack
    """
    problems: list[str] = []
    path = root / DATA_BOUNDARY_REL
    if not path.is_file():
        return [f"{DATA_BOUNDARY_REL} 缺失（数据边界账本——见 docs/spec/data-code-separation.md）"]
    try:
        data = json.loads(path.read_text(encoding="utf-8"))
    except (OSError, json.JSONDecodeError) as exc:
        return [f"{DATA_BOUNDARY_REL} 不可解析: {exc}"]
    threshold = int(data.get("threshold", 512))
    entries = data.get("files", [])
    if not entries:
        return [f"{DATA_BOUNDARY_REL} 的 files 为空（账本必须显式登记现存数据文件）"]

    seen = data_boundary_metrics(root)
    allow: dict[str, dict] = {}
    for e in entries:
        f = e.get("file")
        kind = e.get("kind")
        if not f or "max" not in e:
            problems.append(f"{DATA_BOUNDARY_REL} 条目缺 file/max：{json.dumps(e, ensure_ascii=False)}")
            continue
        if kind not in DATA_BOUNDARY_KINDS:
            problems.append(f"{DATA_BOUNDARY_REL} 条目 {f} 的 kind={kind!r} 非法"
                            f"（须为 {'/'.join(DATA_BOUNDARY_KINDS)}）")
            continue
        allow[f] = {"kind": kind, "max": int(e["max"]), "note": e.get("note", "")}

    for f, m in seen.items():
        cur = m["metric"]
        if cur <= threshold:
            continue
        if f not in allow:
            problems.append(
                f"{f}: 数据体量 {cur}（elem {m['elements']} / bytes {m['byte_literals']}）"
                f" > {threshold} 且不在数据边界账内——ROM 派生数据须走资产包"
                "（pack-tool extract），不许把常量数组提交进仓；确属符号/验证数据则登记其 kind"
            )
        elif allow[f]["kind"] == "data" and cur > allow[f]["max"]:
            problems.append(f"{f}: data 类体量 {allow[f]['max']} → {cur}"
                            "（只减不增：数据只许迁出，不许再进来）")

    for f, e in allow.items():
        cur = seen.get(f, {}).get("metric", 0)
        if e["kind"] == "data" and cur == 0:
            problems.append(
                f"{DATA_BOUNDARY_REL} 条目 {f} 的 data 类体量已归零（或文件已删）"
                "——迁移完成后须在同一 commit 删除该条目（防软化）"
            )

    # fixture 禁进包：提取器一旦引用验证数据模块，就是「把期望值当游戏数据」的类别错误
    extract_src = root / "crates/game-data/src/extract.rs"
    extract_text = extract_src.read_text(encoding="utf-8", errors="replace") if extract_src.is_file() else ""
    for f, e in allow.items():
        if e["kind"] != "fixture":
            continue
        # 模块名：`x/mod.rs` 取父目录名，其余取文件 stem（裸词匹配会把 `mod`/`test` 全部误中）
        parts = f.split("/")
        stem = parts[-1].removesuffix(".rs")
        mod_name = parts[-2] if stem == "mod" and len(parts) >= 2 else stem
        if len(mod_name) > 3 and f"{mod_name}::" in extract_text:
            problems.append(f"fixture 类 {f} 被 crates/game-data/src/extract.rs 引用"
                            "（验证期望数据绝不许进包）")

    gi = root / ".gitignore"
    gitignore_text = gi.read_text(encoding="utf-8", errors="replace") if gi.is_file() else ""
    if "assets/*.pack" not in gitignore_text:
        problems.append(".gitignore 缺 `assets/*.pack`（资产包绝不入库）")
    try:
        tracked = subprocess.run(["git", "ls-files", "*.pack"], cwd=str(root),
                                 capture_output=True, text=True, check=False).stdout.strip()
        if tracked:
            problems.append("仓库里有 tracked 的 *.pack（资产包绝不入库）：" + tracked.splitlines()[0])
    except OSError as exc:
        problems.append(f"git ls-files 失败: {exc}")
    return problems


def gate_data_boundary() -> tuple[str, str]:
    """G-DB 数据边界：仓内不得长出新的大块 ROM 派生数据；资产包不入库。"""
    problems = data_boundary_violations(ROOT)
    if problems:
        return FAIL, "数据边界违规：\n  - " + "\n  - ".join(problems)
    path = ROOT / DATA_BOUNDARY_REL
    data = json.loads(path.read_text(encoding="utf-8"))
    entries = data.get("files", [])
    counts = {k: sum(1 for e in entries if e.get("kind") == k) for k in DATA_BOUNDARY_KINDS}
    detail = (f"{len(entries)} 条登记（data {counts['data']} / fixture {counts['fixture']} / "
              f"symbol {counts['symbol']}）；阈值 {data.get('threshold', 512)}"
              "（体量=const 数组元素数与 0xNN 字面量数取大）；assets/*.pack 已忽略且无 tracked 包")
    warns = data_boundary_warnings(ROOT, entries)
    if warns:
        detail += "；WARN（显式）: " + "; ".join(warns)
    return PASS, detail


def tools_boundary_violations(root: Path) -> list[str]:
    """工具边界（纯函数）：只有提取器与它的运行器可以接收 `rom: &[u8]`。"""
    problems: list[str] = []
    for p in sorted((root / "crates").rglob("*.rs")):
        try:
            f = str(p.relative_to(root)).replace(os.sep, "/")
        except ValueError:
            f = rel(p)
        if f in ROM_BYTES_WHITELIST:
            continue
        text = p.read_text(encoding="utf-8", errors="replace")
        for i, line in enumerate(text.splitlines(), 1):
            if _ROM_PARAM_RE.search(line):
                problems.append(
                    f"{f}:{i} 接收 `rom: &[u8]`（工具边界违规——只有 "
                    "crates/game-data/src/extract.rs 与 crates/pack-tool/src/main.rs 允许）"
                )
    return problems


def gate_tools_boundary() -> tuple[str, str]:
    """G-TB 工具边界：ROM 字节入口收敛到提取工具，运行期不许读 ROM。"""
    problems = tools_boundary_violations(ROOT)
    if problems:
        return FAIL, "工具边界违规：\n  - " + "\n  - ".join(problems)
    return PASS, f"ROM 字节入口仅 {len(ROM_BYTES_WHITELIST)} 处（extract.rs / pack-tool），其余 crate 不接收 rom 字节"


# 允许在**非 bin** 源码里读环境变量的路径（`no-env-hooks`）——只有资产包定位这一处
# （`METROID_PACK` 是运行时配置，不是测试钩子；包 gitignored，用户自备 ROM 生成）。
ENV_HOOK_WHITELIST = {"crates/game-data/src/pack.rs"}
_ENV_VAR_RE = re.compile(r"std::env::(?:var|var_os|vars|vars_os)\s*\(")


def env_hook_violations(root: Path) -> list[str]:
    """G-EH 禁环境变量测试钩子：逻辑里不许用 env 做诊断/开关。

    纪律（用户裁定 2026-11-15）：诊断要么写成独立测试用例，要么由**启动参数**控制
    （`crates/legacy-core/src/bin/rust_screenshot.rs --trace <name>`）；逻辑层（域件/引擎）
    读 `std::env` 会让「构建行为」与「生产行为」分叉，且 legacy-core 本就不许 I/O。
    """
    bad: list[str] = []
    for p in sorted((root / "crates").glob("*/src/**/*.rs")):
        rel = p.relative_to(root).as_posix()
        if "/src/bin/" in "/" + rel:
            continue  # 二进制工具：允许启动参数/环境配置（诊断回放具）
        if rel in ENV_HOOK_WHITELIST:
            continue
        try:
            text = p.read_text(encoding="utf-8")
        except OSError:
            continue
        for i, line in enumerate(text.splitlines(), 1):
            code = line.split("//", 1)[0]
            if _ENV_VAR_RE.search(code):
                bad.append(f"{rel}:{i} 逻辑层读环境变量（应改为测试用例或启动参数）：{line.strip()[:110]}")
    return bad


def gate_no_env_hooks() -> tuple[str, str]:
    """G-EH 禁环境变量测试钩子（逻辑层）。"""
    problems = env_hook_violations(ROOT)
    if problems:
        return FAIL, "逻辑层环境变量钩子：\n  - " + "\n  - ".join(problems)
    return PASS, f"逻辑层无 std::env 钩子（白名单 {len(ENV_HOOK_WHITELIST)} 处=资产包定位）；诊断走 --trace 启动参数/独立测试"


BANKVARS_LEDGER_REL = Path("data/status/bankvars.json")
BANKVARS_TIMEOUT_S = 120


def gate_bankvars() -> tuple[str, str]:
    """G-BV 按区变量账本：`pending` 只减不增 + 每条 covered 必须有按区访问器。

    结构驱动的**第二个分母门**（第一个是 routine-inventory）：ROM 里同一地址在五个区
    bank 各有一份不同数据（`$95C3-$95E6` 区头、`$960B-$97D5` 敌表区），Rust 侧若用单张表
    承载就会读到别人的字节，而且测试也只看一个区⇒永远绿。清单由 tools/bankvars.py 机械生成
    （扫 asm 标签 + 比 ROM 字节），判据：①发现的按区变量必须已登记②账本字节锚不得与 ROM
    漂移③covered 必须写 accessor（否则是假 covered）。地址相等判据抓不到「不同地址同一
    角色」，那类由 extract.rs::ENEMY_SPRITES 规格覆盖（见 docs/findings/per-bank-assets.md）。
    """
    if not (ROOT / BANKVARS_LEDGER_REL).is_file():
        return FAIL, f"缺 {BANKVARS_LEDGER_REL.as_posix()}（先跑 python3 tools/bankvars.py --write）"
    try:
        proc = subprocess.run(
            [sys.executable, "tools/bankvars.py"],
            cwd=ROOT, capture_output=True, text=True, encoding="utf-8", errors="replace",
            env=_child_env(), timeout=BANKVARS_TIMEOUT_S,
        )
    except subprocess.TimeoutExpired:
        return FAIL, f"bankvars 校验超时（>{BANKVARS_TIMEOUT_S}s）"
    out = ((proc.stdout or "") + (proc.stderr or "")).strip()
    if proc.returncode != 0:
        bad = [ln for ln in out.splitlines() if ln.strip()][-8:]
        return FAIL, "按区变量账本不齐：\n  - " + "\n  - ".join(bad)
    last = out.splitlines()[-1] if out else ""
    return PASS, last


PACK_REL = Path("assets") / "metroid.pack"
ASSET_PACK_TIMEOUT_S = 240


def asset_pack_skip_detail(rom_present: bool, pack_present: bool) -> str | None:
    """纯函数：资产包自证的前置条件判定（无 rom 或无包 ⇒ 返回显式 SKIP 措辞）。

    两者缺一都**不得静默通过**：ROM 是 BYO（仓内不发版权数据），包 gitignored
    （用户用 pack-tool 从自己的 ROM 生成）。缺件时门禁必须显式 SKIP 并给出生成命令。
    """
    missing = []
    if not rom_present:
        missing.append(PROOF_ROM_REL.as_posix())
    if not pack_present:
        missing.append(PACK_REL.as_posix())
    if not missing:
        return None
    return (f"缺 {', '.join(missing)}（BYO-ROM + 包 gitignored："
            f"`cargo run -p pack-tool -- extract --rom \"{PROOF_ROM_REL.as_posix()}\" "
            f"--out {PACK_REL.as_posix()}` 生成）——显式跳过，不得静默通过")


def gate_asset_pack() -> tuple[str, str]:
    """G-AP 资产包自证：包内每一段 == 从 ROM 重算（`pack-tool verify`）。

    补的是「资产退役」判据缺口：旧流程每批手写临时脚本比对旧常量、拿到 True 就删旧文件，
    旧常量一旦删掉比对就**永不可复跑**，证据只剩终端输出与 commit 行文（违反
    「判定逻辑只在 gates/」）。本闸把机械判据搬进门禁，且随时可重跑：
    提取器改动而包未重生成、手工改包、ROM 版本不符——任一情况当场红。
    """
    rom_ok = (ROOT / PROOF_ROM_REL).is_file()
    pack_ok = (ROOT / PACK_REL).is_file()
    manifest_ok = (ROOT / "data" / "content" / "manifest.json").is_file()
    seed_ok = (ROOT / "target" / "seed" / "content.json").is_file()
    if manifest_ok and seed_ok:
        cmd = ["cargo", "run", "-q", "-p", "pack-tool", "--", "build",
               "--profile", "release", "--content", "data/content",
               "--seed", "target/seed/content.json",
               "--out", "target/content-gate", "--force"]
        if rom_ok:
            cmd += ["--rom", PROOF_ROM_REL.as_posix()]
        try:
            proc = subprocess.run(cmd, cwd=ROOT, capture_output=True, text=True,
                                  encoding="utf-8", errors="replace", env=_child_env(),
                                  timeout=ASSET_PACK_TIMEOUT_S)
        except subprocess.TimeoutExpired:
            return FAIL, f"ContentPack 构建校验超时（>{ASSET_PACK_TIMEOUT_S}s）"
        except OSError as exc:
            return FAIL, f"cargo 不可达（fail-loud）: {exc}"
        out = ((proc.stdout or "") + (proc.stderr or "")).strip()
        if proc.returncode != 0:
            tail = out.splitlines()[-12:]
            return FAIL, ("ContentPack 构建校验失败（data/content + target/seed → release MDPK）：\n  - "
                          + "\n  - ".join(tail))
        return PASS, "ContentPack 构建校验通过（release MDPK；data/content + target/seed）"
    if manifest_ok != seed_ok:
        if manifest_ok:
            missing = "target/seed/content.json"
            hint = ("`cargo run -q -p pack-tool -- import-nes --out target/seed --force "
                    "--rom 'rom/Metroid (USA).nes'`")
        else:
            missing = "data/content/manifest.json"
            hint = "`data/content/manifest.json`（作者内容源清单）"
        return SKIP, (
            f"ContentPack 内容不完整（缺 {missing}）；补齐方式：{hint}，"
            "再运行 `cargo run -q -p pack-tool -- build --profile release --content data/content "
            "--seed target/seed/content.json --out target/content --force`；"
            "不回退历史 pack 校验"
        )
    skip = asset_pack_skip_detail(rom_ok, pack_ok)
    if skip:
        return SKIP, skip
    try:
        proc = subprocess.run(
            ["cargo", "run", "-q", "-p", "pack-tool", "--", "verify",
             "--rom", PROOF_ROM_REL.as_posix(), "--pack", PACK_REL.as_posix()],
            cwd=ROOT, capture_output=True, text=True, encoding="utf-8", errors="replace",
            env=_child_env(), timeout=ASSET_PACK_TIMEOUT_S,
        )
    except subprocess.TimeoutExpired:
        return FAIL, f"pack-tool verify 超时（>{ASSET_PACK_TIMEOUT_S}s）"
    except OSError as exc:
        return FAIL, f"cargo 不可达（fail-loud）: {exc}"
    out = ((proc.stdout or "") + (proc.stderr or "")).strip()
    if proc.returncode != 0:
        tail = out.splitlines()[-12:]
        return FAIL, ("资产包自证失败（段内容 != ROM 重算——提取器/包/ROM 三者已漂移）：\n  - "
                      + "\n  - ".join(tail))
    ok_lines = [ln for ln in out.splitlines() if " OK " in ln]
    return PASS, f"{len(ok_lines)} 段逐段 == ROM 重算（pack-tool verify；历史 pack 流程）"


CONTENT_EQUIV_BASELINE_REL = Path("data") / "status" / "baselines" / "content_equivalence.json"
CONTENT_EQUIV_REPORT_REL = Path("target") / "content-equivalence.json"


def content_equivalence_baseline_diffs(baseline: dict, report: dict) -> list[str]:
    """纯函数：比较等价基线与当前报告的关键字段（确定性顺序）。"""
    keys = (
        "ok", "schema_version", "rooms", "instances", "door_edges", "elevator_edges",
        "open_edges", "legacy_quirks", "unresolved_edges", "out_of_range_cells", "checksum",
    )
    return [
        f"{key}: 基线={baseline.get(key)!r} 当前={report.get(key)!r}"
        for key in keys
        if baseline.get(key) != report.get(key)
    ]


def gate_content_equivalence() -> tuple[str, str]:
    """G-CONTENT 内容等价（Task 4）：NES 旧解码 vs ContentPack 字段级比较。

    synthetic fixture 不依赖 ROM，始终运行；缺 rom/pack 时显式 SKIP 并给生成命令。
    有资产时跑 `pack-tool equivalence --report target/content-equivalence.json`，
    并与基线 `data/status/baselines/content_equivalence.json` 逐字段比对。
    """
    try:
        proc = subprocess.run(
            ["cargo", "run", "-q", "-p", "pack-tool", "--", "equivalence", "--synthetic"],
            cwd=ROOT, capture_output=True, text=True, encoding="utf-8", errors="replace",
            env=_child_env(), timeout=ASSET_PACK_TIMEOUT_S,
        )
    except subprocess.TimeoutExpired:
        return FAIL, f"pack-tool equivalence --synthetic 超时（>{ASSET_PACK_TIMEOUT_S}s）"
    except OSError as exc:
        return FAIL, f"cargo 不可达（fail-loud）: {exc}"
    synthetic_out = ((proc.stdout or "") + (proc.stderr or "")).strip()
    if proc.returncode != 0:
        tail = synthetic_out.splitlines()[-12:]
        return FAIL, "内容等价 synthetic fixture 失败：\n  - " + "\n  - ".join(tail)

    rom_ok = (ROOT / PROOF_ROM_REL).is_file()
    pack_ok = (ROOT / PACK_REL).is_file()
    skip = asset_pack_skip_detail(rom_ok, pack_ok)
    if skip:
        return SKIP, f"synthetic fixture PASS；{skip}"

    report_path = ROOT / CONTENT_EQUIV_REPORT_REL
    report_path.parent.mkdir(parents=True, exist_ok=True)
    try:
        proc = subprocess.run(
            ["cargo", "run", "-q", "-p", "pack-tool", "--", "equivalence",
             "--report", CONTENT_EQUIV_REPORT_REL.as_posix()],
            cwd=ROOT, capture_output=True, text=True, encoding="utf-8", errors="replace",
            env=_child_env(), timeout=ASSET_PACK_TIMEOUT_S,
        )
    except subprocess.TimeoutExpired:
        return FAIL, f"pack-tool equivalence 超时（>{ASSET_PACK_TIMEOUT_S}s）"
    except OSError as exc:
        return FAIL, f"cargo 不可达（fail-loud）: {exc}"
    out = ((proc.stdout or "") + (proc.stderr or "")).strip()
    if proc.returncode != 0:
        tail = out.splitlines()[-15:]
        return FAIL, ("内容等价比较失败（旧解码 vs ContentPack 字段级差异）：\n  - "
                      + "\n  - ".join(tail))
    try:
        report = json.loads(report_path.read_text(encoding="utf-8"))
    except (OSError, ValueError) as exc:
        return FAIL, f"等价报告不可读（{CONTENT_EQUIV_REPORT_REL.as_posix()}）：{exc}"
    if not report.get("ok") or report.get("diff_count") != 0:
        return FAIL, (f"等价报告未通过：ok={report.get('ok')} "
                      f"diff_count={report.get('diff_count')}")
    baseline_path = ROOT / CONTENT_EQUIV_BASELINE_REL
    if not baseline_path.is_file():
        return FAIL, (f"缺基线 {CONTENT_EQUIV_BASELINE_REL.as_posix()}："
                      f"`cargo run -p pack-tool -- equivalence --report "
                      f"{CONTENT_EQUIV_BASELINE_REL.as_posix()}` 生成并提交")
    try:
        baseline = json.loads(baseline_path.read_text(encoding="utf-8"))
    except (OSError, ValueError) as exc:
        return FAIL, f"等价基线不可读（{CONTENT_EQUIV_BASELINE_REL.as_posix()}）：{exc}"
    diffs = content_equivalence_baseline_diffs(baseline, report)
    if diffs:
        return FAIL, ("内容等价基线漂移（确认是有意变更后更新 "
                      f"{CONTENT_EQUIV_BASELINE_REL.as_posix()} 并在 commit 说明）：\n  - "
                      + "\n  - ".join(diffs))
    return PASS, (
        f"{report['rooms']} 房 / {report['instances']} 实例 / {report['door_edges']} 门边 / "
        f"{report['elevator_edges']} 电梯边 / {report['open_edges']} 开放边字段级等价，"
        f"0 差异（checksum {report['checksum'][:12]}…）"
    )



# ---------------------------------------------------------------- 内容边界（Task 4.5）
CONTENT_DIR_REL = "data/content"
CONTENT_ALLOWED_EXTS = {".json", ".png"}
CONTENT_MAX_FILE_BYTES = 2 * 1024 * 1024
CONTENT_ASSET_KINDS = {"tileset", "palette", "sprite_page", "image", "frame_table", "audio", "other"}
CONTENT_FORBIDDEN_DIRS = {"dev", "release", "seed", "target"}


def _content_json_has_key(obj, key: str) -> bool:
    if isinstance(obj, dict):
        if key in obj:
            return True
        return any(_content_json_has_key(v, key) for v in obj.values())
    if isinstance(obj, list):
        return any(_content_json_has_key(v, key) for v in obj)
    return False


def content_boundary_violations(root: Path) -> list[str]:
    """内容边界（纯函数，可单测）：`data/content/` 只放作者 JSON/PNG。

    规则：manifest 必存（schema=2 / name 非空 / 无 seed 字段 / assets id>=1000 唯一且
    name/source/license/kind/path 合法且文件存在）；扩展名只许 .json/.png；单文件
    ≤2MiB；顶层禁生成物/种子目录；JSON 递归禁 `seed_provenance`；tilesets/*.json
    须 id>=1000 且在 manifest 登记、source.kind 不得为 nes；PNG 必须在 manifest 登记。
    """
    problems: list[str] = []
    base = root / CONTENT_DIR_REL
    if not base.is_dir():
        return [f"{CONTENT_DIR_REL}/ 缺失（作者内容目录必须存在且含 manifest.json）"]
    manifest_path = base / "manifest.json"
    manifest = None
    if not manifest_path.is_file():
        problems.append(f"{CONTENT_DIR_REL}/manifest.json 缺失")
    else:
        try:
            manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
        except (OSError, json.JSONDecodeError) as exc:
            problems.append(f"{CONTENT_DIR_REL}/manifest.json 不可解析: {exc}")
    registered: set[str] = set()
    registered_ids: set[int] = set()
    if isinstance(manifest, dict):
        if manifest.get("schema_version") != 2:
            problems.append(f"{CONTENT_DIR_REL}/manifest.json schema_version 必须为 2，实为 {manifest.get('schema_version')!r}")
        if not isinstance(manifest.get("name"), str) or not manifest["name"].strip():
            problems.append(f"{CONTENT_DIR_REL}/manifest.json name 不能为空")
        if "seed" in manifest:
            problems.append(f"{CONTENT_DIR_REL}/manifest.json 含 seed 字段（seed bundle 不得入库）")
        if "seed_provenance" in manifest:
            problems.append(f"{CONTENT_DIR_REL}/manifest.json 含 seed_provenance 字段（seed 不得入库）")
        assets = manifest.get("assets")
        if not isinstance(assets, list):
            problems.append(f"{CONTENT_DIR_REL}/manifest.json assets 必须是数组")
            assets = []
        for i, e in enumerate(assets):
            if not isinstance(e, dict):
                problems.append(f"manifest.assets[{i}] 必须是对象")
                continue
            aid = e.get("id")
            if not isinstance(aid, int) or isinstance(aid, bool) or aid < 1000:
                problems.append(f"manifest.assets[{i}].id={aid!r} 必须为 >=1000 的整数")
            elif aid in registered_ids:
                problems.append(f"manifest.assets[{i}].id={aid} 重复")
            else:
                registered_ids.add(aid)
            for field in ("name", "source", "license"):
                if not isinstance(e.get(field), str) or not e[field].strip():
                    problems.append(f"manifest.assets[{i}] 缺 {field}（必填）")
            if e.get("kind") not in CONTENT_ASSET_KINDS:
                problems.append(f"manifest.assets[{i}].kind={e.get('kind')!r} 非法（须为 {'/'.join(sorted(CONTENT_ASSET_KINDS))}）")
            path = e.get("path")
            if not isinstance(path, str) or not path.strip():
                problems.append(f"manifest.assets[{i}] 缺 path")
            else:
                pp = Path(path)
                if pp.is_absolute() or ".." in pp.parts:
                    problems.append(f"manifest.assets[{i}].path={path!r} 必须为 data/content 内安全相对路径")
                else:
                    if pp.suffix.lower() not in CONTENT_ALLOWED_EXTS:
                        problems.append(f"manifest.assets[{i}].path={path!r} 扩展名须为 .json/.png")
                    if not (base / path).is_file():
                        problems.append(f"manifest.assets[{i}].path={path!r} 指向的文件不存在")
                    registered.add(pp.as_posix())
    elif manifest is not None:
        problems.append(f"{CONTENT_DIR_REL}/manifest.json 必须是 JSON 对象")

    for f in sorted(base.rglob("*")):
        if not f.is_file():
            continue
        rel = f.relative_to(base).as_posix()
        rp = Path(rel)
        if rp.parts and rp.parts[0] in CONTENT_FORBIDDEN_DIRS:
            problems.append(f"data/content/{rel}: 生成物/种子目录不得入库（生成物只放 target/）")
        ext = f.suffix.lower()
        if ext not in CONTENT_ALLOWED_EXTS:
            problems.append(f"data/content/{rel}: 扩展名 {ext or '(无)'} 不允许（仅 .json/.png；ROM/资产包/二进制不得入库）")
        size = f.stat().st_size
        if size > CONTENT_MAX_FILE_BYTES:
            problems.append(f"data/content/{rel}: {size} B 超过上限 {CONTENT_MAX_FILE_BYTES} B（大文件不得入库）")
        if ext == ".json":
            try:
                data = json.loads(f.read_text(encoding="utf-8"))
            except (OSError, json.JSONDecodeError) as exc:
                problems.append(f"data/content/{rel}: JSON 不可解析: {exc}")
                continue
            if _content_json_has_key(data, "seed_provenance"):
                problems.append(f"data/content/{rel}: 含 seed_provenance 字段（seed 不得入库）")
            if rp.parts and rp.parts[0] == "tilesets":
                tid = data.get("id") if isinstance(data, dict) else None
                if not isinstance(tid, int) or isinstance(tid, bool) or tid < 1000:
                    problems.append(f"data/content/{rel}: tileset id={tid!r} 必须为 >=1000 的整数")
                elif tid not in registered_ids:
                    problems.append(f"data/content/{rel}: tileset id={tid} 未在 manifest.assets 登记")
                src = data.get("source") if isinstance(data, dict) else None
                if isinstance(src, dict) and src.get("kind") == "nes":
                    problems.append(f"data/content/{rel}: tileset source.kind=nes（NES 派生元数据不得入库）")
        elif ext == ".png" and rel not in registered:
            problems.append(f"data/content/{rel}: PNG 未在 manifest.assets 登记（license/source 必须声明）")
    return problems


def gate_content_boundary() -> tuple[str, str]:
    """G-CB 内容边界（Task 4.5）：`data/content/` 只放作者 JSON/PNG 与许可登记。"""
    problems = content_boundary_violations(ROOT)
    if problems:
        return FAIL, "内容边界违规：\n  - " + "\n  - ".join(problems)
    base = ROOT / CONTENT_DIR_REL
    count = sum(1 for f in base.rglob("*") if f.is_file())
    return PASS, f"data/content/{count} 个文件通过内容边界（仅作者 JSON/PNG、无 seed/生成物、manifest schema=2、PNG 已登记许可）"


# ---------------------------------------------------------------- report-only 门（#369）
# #367 迁移顺序第 1 条：l4-reference-provenance，先 report-only，不进入 GATES 计数，
# 因此 report-only 不参与 check 的 PASS/FAIL 计数；但每次 check 都单独打印一行计数/状态，绝不静默。
L4_REFERENCE_DIR = ROOT / "shots_fceux" / "gen1"
REPORT_ONLY_GATE_NAME = "l4-reference-provenance"
_REPORT_ONLY_REQUIRED = (
    "schema", "side", "oracle", "fceux_sha256", "rom_sha256",
    "scenario_sha256", "case", "input_schedule_sha256", "capture_api",
    "frame_origin", "frames", "artifacts",
)
_HEX64 = re.compile(r"^[0-9a-f]{64}$")


def _sha256_file(path: Path) -> str:
    h = hashlib.sha256()
    with path.open("rb") as fh:
        for chunk in iter(lambda: fh.read(1 << 20), b""):
            h.update(chunk)
    return h.hexdigest()


def evaluate_l4_reference_provenance(ref_dir: Path) -> dict:
    """report-only 判据（#367 §4.3）：
    - matrix.json 的每 case 必须有同名 .l4prov.json；
    - 每份 prov 必带 12 字段（schema/side/oracle/fceux_sha256/rom_sha256/
      scenario_sha256/case/input_schedule_sha256/capture_api/frame_origin/frames/artifacts）；
    - 每个 cell 的 file 必须在 artifacts 中、sha 对 cell.ref_sha256、文件存在且 sha 一致；
    - matrix 不得有未声明 artifacts / 多余 png；summary.cells 必须等于实际 cells。
    目录不存在时返回 WARN（干净 checkout 无 shots_fceux，不阻断）。
    """
    report = {
        "gate": REPORT_ONLY_GATE_NAME,
        "dir": str(ref_dir),
        "state": "PASS",
        "counts": {
            "cases": 0, "cells": 0, "prov_files": 0, "png_files": 0,
            "artifacts": 0, "missing_fields": 0, "sha_mismatch": 0,
            "orphan_artifacts": 0, "matrix_prov_mismatch": 0,
        },
        "problems": [],
        "warnings": [],
    }
    counts = report["counts"]
    problems = report["problems"]
    warnings = report["warnings"]

    if not ref_dir.is_dir():
        report["state"] = "WARN"
        warnings.append(f"参考目录不存在（干净 checkout/未采图）：{ref_dir}")
        return report

    matrix_path = ref_dir / "matrix.json"
    try:
        matrix = json.loads(matrix_path.read_text(encoding="utf-8"))
    except (OSError, json.JSONDecodeError) as exc:
        report["state"] = "RED"
        problems.append(f"matrix.json 不可读/非法 JSON: {exc}")
        return report

    rows = matrix.get("rows", [])
    if not isinstance(rows, list) or not rows:
        report["state"] = "RED"
        problems.append("matrix.json 无 rows")
        return report
    counts["cases"] = len(rows)

    expected_cells = 0
    for row in rows:
        case = row.get("case") if isinstance(row, dict) else None
        if not case:
            problems.append("matrix row 缺 case")
            continue
        prov_path = ref_dir / f"{case}.l4prov.json"
        if not prov_path.is_file():
            problems.append(f"{case}: 缺 {prov_path.name}")
            continue
        try:
            prov = json.loads(prov_path.read_text(encoding="utf-8"))
        except (OSError, json.JSONDecodeError) as exc:
            problems.append(f"{case}: prov 不可读/非法 JSON: {exc}")
            continue
        counts["prov_files"] += 1

        for key in _REPORT_ONLY_REQUIRED:
            if key not in prov or prov.get(key) in (None, "", {}):
                counts["missing_fields"] += 1
                problems.append(f"{case}: prov 缺字段 {key}")
        if prov.get("schema") != 3:
            problems.append(f"{case}: prov.schema={prov.get('schema')} != 3")
        if prov.get("side") != "emu":
            problems.append(f"{case}: prov.side={prov.get('side')} != emu")
        oracle = str(prov.get("oracle") or "")
        if not oracle:
            problems.append(f"{case}: prov.oracle 为空")
        if oracle.startswith("fceux") and not _HEX64.match(str(prov.get("fceux_sha256") or "")):
            problems.append(f"{case}: oracle={oracle} 但 fceux_sha256 不是 64 hex")
        if not isinstance(prov.get("frames"), int) or prov["frames"] <= 0:
            problems.append(f"{case}: prov.frames 必须是正整数")
        if not isinstance(prov.get("artifacts"), dict) or not prov["artifacts"]:
            problems.append(f"{case}: prov.artifacts 必须是非空 dict")

        row_prov = row.get("prov") or {}
        for key in ("oracle", "fceux_sha256", "rom_sha256", "scenario_sha256", "case"):
            if row_prov.get(key) != prov.get(key):
                counts["matrix_prov_mismatch"] += 1
                problems.append(f"{case}: matrix.prov.{key} 与 prov 不一致")

        cells = row.get("cells") or []
        expected_cells += len(cells)
        declared = prov.get("artifacts") or {}
        counts["artifacts"] += len(declared)
        cell_files = set()
        for cell in cells:
            fname = cell.get("file")
            if not fname:
                problems.append(f"{case}: cell 缺 file")
                continue
            cell_files.add(fname)
            want = str(cell.get("ref_sha256") or "")
            if fname not in declared:
                counts["orphan_artifacts"] += 1
                problems.append(f"{case}: cell {fname} 未在 prov.artifacts 声明")
            elif declared.get(fname) != want:
                counts["sha_mismatch"] += 1
                problems.append(f"{case}: cell {fname} 的 ref_sha 与 prov.artifacts 不一致")
            png = ref_dir / fname
            if not png.is_file():
                problems.append(f"{case}: 缺图 {fname}")
                continue
            if _sha256_file(png) != want:
                counts["sha_mismatch"] += 1
                problems.append(f"{case}: 图 {fname} sha 与 cell.ref_sha256 不一致")
        for fname in declared:
            if fname not in cell_files:
                counts["orphan_artifacts"] += 1
                problems.append(f"{case}: prov.artifacts 多出未使用图 {fname}")

    counts["cells"] = expected_cells
    counts["png_files"] = len(list(ref_dir.glob("*.png")))
    summary = matrix.get("summary") or {}
    if summary.get("cells") not in (None, expected_cells):
        problems.append(f"matrix.summary.cells={summary.get('cells')} != 实际 {expected_cells}")
    if counts["png_files"] != expected_cells:
        warnings.append(f"目录 png={counts['png_files']} 与矩阵 cells={expected_cells} 不等（可能有多余中间图）")

    if problems:
        report["state"] = "RED"
    elif warnings:
        report["state"] = "WARN"
    return report


CORE_SHAPE_GATE_NAME = "core-shape"
CORE_SRC_REL = Path("crates") / "game-core" / "src"
CORE_MAX_FILE_LINES = 3000
CORE_MAX_MODULE_LINES = 16000
_CORE_MOD_PAT = re.compile(r"crate::(\w+)(?:::([A-Za-z_]\w*))?")
_CORE_BRACE_PAT = re.compile(r"crate::\{([^}]*)\}")


def _core_shape_module(rel: str) -> str:
    if "/" in rel:
        return rel.split("/")[0]
    stem = rel[:-3] if rel.endswith(".rs") else rel
    return "(root)" if stem == "lib" else stem


def _core_shape_brace_names(body: str) -> list[str]:
    """crate::{a, b::c, d::{e,f}} 的顶层项名（不展开嵌套）。"""
    out, cur, depth = [], "", 0
    for ch in body:
        if ch == "{":
            depth += 1
            cur += ch
        elif ch == "}":
            depth -= 1
            cur += ch
        elif ch == "," and depth == 0:
            out.append(cur)
            cur = ""
        else:
            cur += ch
    if cur:
        out.append(cur)
    return [x.strip() for x in out if x.strip()]


def evaluate_core_shape(root: Path | None = None) -> dict:
    """report-only M1/M4（#373）：模块级循环 SCC、单文件/单模块行数。

    M1 管「形状」：模块依赖图里的循环 SCC 数（size>1）不得超过 1；
    M4 管「体积」：单文件 <=3000 行、单模块 <=16000 行。
    箭头方向由 dependency-direction 门负责，本门不重复判箭头。
    目录不存在（干净 checkout/裁剪）返回 WARN，不阻断。
    """
    root = Path(root) if root else ROOT
    src = root / CORE_SRC_REL
    report: dict = {
        "gate": CORE_SHAPE_GATE_NAME,
        "dir": str(src),
        "state": "PASS",
        "counts": {
            "modules": 0, "files": 0, "lines": 0, "edges": 0,
            "module_scc": 0, "max_file_lines": 0, "max_module_lines": 0,
        },
        "thresholds": {"file": CORE_MAX_FILE_LINES, "module": CORE_MAX_MODULE_LINES},
        "max_file": "", "max_module": "", "problems": [], "warnings": [],
    }
    if not src.is_dir():
        report["state"] = "WARN"
        report["warnings"].append(f"{CORE_SRC_REL.as_posix()} 源目录不存在：{src}")
        return report
    mods: dict[str, dict] = {}
    edges: set[tuple[str, str]] = set()
    for path in sorted(src.rglob("*.rs")):
        rel = path.relative_to(src).as_posix()
        mod = _core_shape_module(rel)
        text = path.read_text(encoding="utf-8", errors="ignore")
        lines = text.count("\n") + (0 if text.endswith("\n") else 1)
        m = mods.setdefault(mod, {"files": 0, "lines": 0, "max_file": 0, "max_path": ""})
        m["files"] += 1
        m["lines"] += lines
        if lines > m["max_file"]:
            m["max_file"], m["max_path"] = lines, rel
        report["counts"]["files"] += 1
        report["counts"]["lines"] += lines
        for hit in _CORE_MOD_PAT.finditer(text):
            tgt = hit.group(1)
            if tgt != mod:
                edges.add((mod, tgt))
        for hit in _CORE_BRACE_PAT.finditer(text):
            for part in _core_shape_brace_names(hit.group(1)):
                tgt = part.split("::")[0].strip()
                if re.fullmatch(r"\w+", tgt) and tgt not in ("self", "super", "crate") and tgt != mod:
                    edges.add((mod, tgt))
    known = set(mods)
    edges = {(s, t) for s, t in edges if s in known and t in known}
    report["counts"]["modules"] = len(mods)
    report["counts"]["edges"] = len(edges)
    report["counts"]["max_module_lines"] = max((v["lines"] for v in mods.values()), default=0)
    report["max_module"] = max(mods, key=lambda k: mods[k]["lines"]) if mods else ""
    if mods:
        mf = max(mods.values(), key=lambda v: v["max_file"])
        report["counts"]["max_file_lines"] = mf["max_file"]
        report["max_file"] = mf["max_path"]
    # Tarjan SCC（模块级；只把 size>1 计为循环 SCC）
    graph: dict[str, set[str]] = {m: set() for m in mods}
    for a, b in edges:
        graph[a].add(b)
    idx: dict[str, int] = {}
    low: dict[str, int] = {}
    stack: list[str] = []
    on: set[str] = set()
    cyclic: list[list[str]] = []
    counter = [0]

    def strong(v: str) -> None:
        idx[v] = low[v] = counter[0]
        counter[0] += 1
        stack.append(v)
        on.add(v)
        for w in graph.get(v, ()):
            if w not in idx:
                strong(w)
                low[v] = min(low[v], low[w])
            elif w in on:
                low[v] = min(low[v], idx[w])
        if low[v] == idx[v]:
            comp = []
            while True:
                w = stack.pop()
                on.discard(w)
                comp.append(w)
                if w == v:
                    break
            if len(comp) > 1:
                cyclic.append(sorted(comp))

    for v in mods:
        if v not in idx:
            strong(v)
    report["counts"]["module_scc"] = len(cyclic)
    if cyclic:
        report["warnings"].append("循环 SCC: " + "; ".join(",".join(c) for c in cyclic))
    if len(cyclic) > 1:
        report["problems"].append(f"M1 模块循环 SCC={len(cyclic)} > 1")
    if report["counts"]["max_file_lines"] > CORE_MAX_FILE_LINES:
        report["problems"].append(
            f"M4 单文件 {report['max_file']} {report['counts']['max_file_lines']} > {CORE_MAX_FILE_LINES}")
    if report["counts"]["max_module_lines"] > CORE_MAX_MODULE_LINES:
        report["problems"].append(
            f"M4 单模块 {report['max_module']} {report['counts']['max_module_lines']} > {CORE_MAX_MODULE_LINES}")
    if report["problems"]:
        report["state"] = "RED"
    return report


def run_core_shape() -> dict:
    t0 = time.monotonic()
    report = evaluate_core_shape(ROOT)
    report["seconds"] = time.monotonic() - t0
    return report


def format_core_shape(report: dict) -> str:
    c = report.get("counts", {})
    t = report.get("thresholds", {})
    state = report.get("state", "WARN")
    return (f"[REPORT-ONLY {state:<9}] {report.get('gate', CORE_SHAPE_GATE_NAME):<24} "
            f"({report.get('seconds', 0.0):6.2f}s, ENABLED, README: report-only) "
            f"modules={c.get('modules', 0)} files={c.get('files', 0)} lines={c.get('lines', 0)} "
            f"module_scc={c.get('module_scc', 0)} "
            f"max_file={report.get('max_file', '')}:{c.get('max_file_lines', 0)}/{t.get('file', CORE_MAX_FILE_LINES)} "
            f"max_module={report.get('max_module', '')}:{c.get('max_module_lines', 0)}/{t.get('module', CORE_MAX_MODULE_LINES)}"
            f" —— M1/M4 只判形状；箭头由 dependency-direction 判；"
            f"report-only：不参与 PASS 计数；问题={len(report.get('problems', []))} 警告={len(report.get('warnings', []))}")


def selftest_core_shape() -> int:
    """自检：临时 fixture 正向 PASS，>3000 行文件与模块环必须 RED。"""
    ok = True
    with tempfile.TemporaryDirectory(prefix="core-shape-selftest-") as td:
        root = Path(td)
        src = root / CORE_SRC_REL
        src.mkdir(parents=True)
        (src / "a.rs").write_text("pub fn a() {}\n", encoding="utf-8")
        (src / "b.rs").write_text("pub fn b() {}\n", encoding="utf-8")
        good = evaluate_core_shape(root)
        ok = ok and good["state"] == "PASS"
        print(f"[{'PASS' if good['state'] == 'PASS' else 'FAIL'}] core-shape 正向 fixture：state={good['state']}")
        for a, b in (("bad_cycle_a", "bad_cycle_b"), ("bad_cycle_c", "bad_cycle_d")):
            (src / f"{a}.rs").write_text(f"pub fn a() {{ crate::{b}::b(); }}\n", encoding="utf-8")
            (src / f"{b}.rs").write_text(f"pub fn b() {{ crate::{a}::a(); }}\n", encoding="utf-8")
        red_cycle = evaluate_core_shape(root)
        ok = ok and red_cycle["state"] == "RED"
        print(f"[{'PASS' if red_cycle['state'] == 'RED' else 'FAIL'}] core-shape 负向 fixture（2个模块环）：state={red_cycle['state']}")
        for n in ("bad_cycle_a", "bad_cycle_b", "bad_cycle_c", "bad_cycle_d"):
            (src / f"{n}.rs").unlink()
        (src / "big.rs").write_text("\n" * (CORE_MAX_FILE_LINES + 1), encoding="utf-8")
        red_size = evaluate_core_shape(root)
        ok = ok and red_size["state"] == "RED"
        print(f"[{'PASS' if red_size['state'] == 'RED' else 'FAIL'}] core-shape 负向 fixture（>{CORE_MAX_FILE_LINES}行）：state={red_size['state']}")
    print(f"core-shape selftest: {'PASS' if ok else 'FAIL'}")
    return 0 if ok else 1


# ---------------------------------------------------------------- report-only 门：layer-ledger（#378）
LAYER_LEDGER_REL = Path("data/status/layer-ledger.json")
LAYER_ALLOWED = {"contract", "domain", "engine", "game", "pc-shell", "tool", "leaf"}


def _workspace_layer_crates(root: Path) -> list[tuple[str, str]]:
    """从 workspace `members` 解析（包名, 目录），包名取各 crate 的 Cargo.toml `name`。"""
    manifest = root / "Cargo.toml"
    if not manifest.is_file():
        return []
    m = re.search(r"members\s*=\s*\[(.*?)\]", manifest.read_text(encoding="utf-8"), re.S)
    if not m:
        return []
    out: list[tuple[str, str]] = []
    for raw in re.findall(r'"([^"]+)"', m.group(1)):
        cargo = root / raw / "Cargo.toml"
        if not cargo.is_file():
            continue
        mm = re.search(r'^\s*name\s*=\s*"([^"]+)"', cargo.read_text(encoding="utf-8"), re.M)
        if mm:
            out.append((mm.group(1), raw))
    return out


def evaluate_layer_ledger(root: Path = ROOT) -> dict:
    """层准入账本（#378）：每层为何存在、凭哪份证据获准、准入条件是否可解析。

    判据：workspace 每个 crate 都要有登记；`id/layer/proof/date/admission` 齐全；
    `proof`/`scenario_pool`/`zero_diff_evidence` 必须指向仓内真实路径；`min_n>=3`；
    `layer` 取值受限。**只管「层是否获准存在」**：箭头由 `dependency-direction`、
    大小由 `core-shape` 各自判，本门不重复它们。
    """
    problems: list[str] = []
    warnings: list[str] = []
    crates = _workspace_layer_crates(root)
    crate_names = [n for n, _ in crates]
    counts = {"entries": 0, "crates": len(crate_names), "min_n_min": None}
    path = root / LAYER_LEDGER_REL
    if not path.is_file():
        return {"gate": "layer-ledger", "state": "RED",
                "problems": [f"缺 {LAYER_LEDGER_REL.as_posix()}（层准入账本未落地）"],
                "warnings": [], "counts": counts}
    try:
        data = json.loads(path.read_text(encoding="utf-8"))
    except Exception as exc:  # noqa: BLE001 - 账本损坏按 RED 报
        return {"gate": "layer-ledger", "state": "RED",
                "problems": [f"{LAYER_LEDGER_REL.as_posix()} 不是合法 JSON：{exc}"],
                "warnings": [], "counts": counts}

    def _exists(rel: str) -> bool:
        return bool(rel) and (root / rel).exists()

    def _is_date(s: str) -> bool:
        return bool(re.fullmatch(r"\d{4}-\d{2}-\d{2}", s or ""))

    entries = data.get("layers") if isinstance(data, dict) else None
    if not isinstance(entries, list):
        return {"gate": "layer-ledger", "state": "RED",
                "problems": [f"{LAYER_LEDGER_REL.as_posix()} 缺 layers 数组"],
                "warnings": [], "counts": counts}
    counts["entries"] = len(entries)
    seen: dict[str, int] = {}
    for i, e in enumerate(entries):
        where = f"layers[{i}]"
        if not isinstance(e, dict):
            problems.append(f"{where} 不是对象")
            continue
        eid = e.get("id")
        if not isinstance(eid, str) or not eid.strip():
            problems.append(f"{where} 缺 id")
            continue
        seen[eid] = seen.get(eid, 0) + 1
        layer = e.get("layer")
        if layer not in LAYER_ALLOWED:
            problems.append(f"{eid} 的 layer={layer!r} 不在 {sorted(LAYER_ALLOWED)}")
        proof = e.get("proof")
        if not isinstance(proof, str) or not proof.strip():
            problems.append(f"{eid} 缺 proof")
        elif not _exists(proof):
            problems.append(f"{eid} 的 proof 不存在：{proof}")
        if not _is_date(str(e.get("date", ""))):
            problems.append(f"{eid} 的 date 不是 YYYY-MM-DD：{e.get('date')!r}")
        adm = e.get("admission")
        if not isinstance(adm, dict):
            problems.append(f"{eid} 缺 admission")
            continue
        n = adm.get("min_n")
        if not isinstance(n, int) or isinstance(n, bool) or n < 3:
            problems.append(f"{eid} 的 admission.min_n 必须为 >=3 的整数：{n!r}")
        else:
            counts["min_n_min"] = n if counts["min_n_min"] is None else min(counts["min_n_min"], n)
        pool = adm.get("scenario_pool")
        if not isinstance(pool, str) or not pool.strip():
            problems.append(f"{eid} 的 admission.scenario_pool 缺失")
        elif not _exists(pool):
            problems.append(f"{eid} 的 scenario_pool 不存在：{pool}")
        zd = adm.get("zero_diff_evidence")
        if not isinstance(zd, str) or not zd.strip():
            problems.append(f"{eid} 的 admission.zero_diff_evidence 缺失")
        elif not _exists(zd):
            problems.append(f"{eid} 的 zero_diff_evidence 不存在：{zd}")
    for eid, c in seen.items():
        if c > 1:
            problems.append(f"层 {eid} 重复登记 {c} 次")
    for name in crate_names:
        if name not in seen:
            problems.append(
                "未登记层：workspace crate `" + name + "` 不在 "
                + LAYER_LEDGER_REL.as_posix() + " 里")
    for eid in seen:
        if crate_names and eid not in crate_names:
            problems.append(f"账本登记了不存在的层：`{eid}`（workspace 无此 crate）")
    return {"gate": "layer-ledger",
            "state": "RED" if problems else "PASS",
            "problems": problems, "warnings": warnings, "counts": counts}


def selftest_layer_ledger() -> int:
    """自检：正向 fixture PASS；缺 admission、未登记 crate、min_n<3 必须 RED。"""
    ok = True
    with tempfile.TemporaryDirectory(prefix="layer-ledger-selftest-") as td:
        root = Path(td)
        members = ["crates/alpha", "crates/beta"]
        for m in members:
            (root / m).mkdir(parents=True)
            (root / m / "Cargo.toml").write_text(
                f'[package]\nname = "{m.split("/")[-1]}"\nversion = "0.1.0"\n', encoding="utf-8")
        (root / "Cargo.toml").write_text(
            "[workspace]\nmembers = [" + ", ".join(f'"{m}"' for m in members) + "]\n",
            encoding="utf-8")
        (root / "scenarios").mkdir()
        (root / "scenarios" / "a.txt").write_text("x\n", encoding="utf-8")
        (root / "zero.json").write_text("{}\n", encoding="utf-8")
        ledger = {"layers": [
            {"id": "alpha", "layer": "game", "proof": "scenarios/a.txt", "date": "2026-12-04",
             "admission": {"min_n": 3, "scenario_pool": "scenarios",
                           "zero_diff_evidence": "zero.json"}},
            {"id": "beta", "layer": "tool", "proof": "scenarios/a.txt", "date": "2026-12-04",
             "admission": {"min_n": 3, "scenario_pool": "scenarios",
                           "zero_diff_evidence": "zero.json"}},
        ]}
        (root / LAYER_LEDGER_REL).parent.mkdir(parents=True)
        (root / LAYER_LEDGER_REL).write_text(json.dumps(ledger), encoding="utf-8")
        good = evaluate_layer_ledger(root)
        ok = ok and good["state"] == "PASS"
        print(f"[{'PASS' if good['state'] == 'PASS' else 'FAIL'}] layer-ledger 正向 fixture：state={good['state']}")

        del ledger["layers"][1]["admission"]
        (root / LAYER_LEDGER_REL).write_text(json.dumps(ledger), encoding="utf-8")
        red_adm = evaluate_layer_ledger(root)
        ok = ok and red_adm["state"] == "RED"
        print(f"[{'PASS' if red_adm['state'] == 'RED' else 'FAIL'}] layer-ledger 负向（删 admission）：state={red_adm['state']}")

        ledger["layers"][1]["admission"] = {"min_n": 2, "scenario_pool": "scenarios",
                                            "zero_diff_evidence": "zero.json"}
        (root / LAYER_LEDGER_REL).write_text(json.dumps(ledger), encoding="utf-8")
        red_n = evaluate_layer_ledger(root)
        ok = ok and red_n["state"] == "RED"
        print(f"[{'PASS' if red_n['state'] == 'RED' else 'FAIL'}] layer-ledger 负向（min_n<3）：state={red_n['state']}")

        ledger["layers"][1]["admission"] = {"min_n": 3, "scenario_pool": "scenarios",
                                            "zero_diff_evidence": "zero.json"}
        (root / LAYER_LEDGER_REL).write_text(json.dumps(ledger), encoding="utf-8")
        (root / "crates/gamma").mkdir()
        (root / "crates/gamma/Cargo.toml").write_text(
            '[package]\nname = "gamma"\nversion = "0.1.0"\n', encoding="utf-8")
        (root / "Cargo.toml").write_text(
            "[workspace]\nmembers = [" + ", ".join(f'"{m}"' for m in members + ["crates/gamma"]) + "]\n",
            encoding="utf-8")
        red_unknown = evaluate_layer_ledger(root)
        ok = ok and red_unknown["state"] == "RED"
        print(f"[{'PASS' if red_unknown['state'] == 'RED' else 'FAIL'}] layer-ledger 负向（未登记 crate）：state={red_unknown['state']}")
    print(f"layer-ledger selftest: {'PASS' if ok else 'FAIL'}")
    return 0 if ok else 1


def run_report_only() -> dict:
    """report-only 门：l4-reference-provenance 已随 l4 退役归档（Task 6, 2026-12-31），仅保留 layer-ledger。"""
    return {"gate": "layer-ledger", "layer": evaluate_layer_ledger(ROOT)}


def format_report_only(report: dict) -> str:
    return _format_layer_ledger(report).lstrip("\n")

def _format_layer_ledger(report: dict) -> str:
    layer = report.get("layer")
    if not isinstance(layer, dict):
        return ""
    c = layer.get("counts", {})
    probs = layer.get("problems", [])
    body = (f"\n[REPORT-ONLY {layer.get('state', 'WARN'):<9}] "
            f"{layer.get('gate', 'layer-ledger'):<24} "
            f"(ENABLED, README: report-only) entries={c.get('entries', 0)} "
            f"crates={c.get('crates', 0)} min_n_min={c.get('min_n_min')} "
            f"—— 本门只判「层是否获准存在」；箭头=dependency-direction，大小=core-shape；"
            f"report-only 不计 PASS，问题={len(probs)}")
    if probs:
        body += "\n" + "\n".join(f"  - {x}" for x in probs[:8])
    return body


def cmd_report_only(args) -> int:
    gate = getattr(args, "gate", "all")
    if args.selftest:
        rc = 0
        if gate in ("all", "dependency-direction"):
            rc = max(rc, selftest_dependency_direction())
        if gate in ("all", "layer-ledger"):
            rc = max(rc, selftest_layer_ledger())
        if gate in ("all", "core-shape"):
            rc = max(rc, selftest_core_shape())
        return rc
    reports: list[dict] = []
    if gate in ("all", "dependency-direction"):
        root = Path(args.root) if args.root else ROOT
        t0 = time.monotonic()
        report = evaluate_dependency_direction(root)
        report["seconds"] = time.monotonic() - t0
        reports.append(report)
    if gate in ("all", "core-shape"):
        t0 = time.monotonic()
        report = evaluate_core_shape(Path(args.root) if args.root else ROOT)
        report["seconds"] = time.monotonic() - t0
        reports.append(report)
    if gate in ("all", "layer-ledger"):
        t0 = time.monotonic()
        report = evaluate_layer_ledger(Path(args.root) if args.root else ROOT)
        report["seconds"] = time.monotonic() - t0
        reports.append(report)
    for report in reports:
        if report.get("gate") == "layer-ledger":
            print(_format_layer_ledger({"layer": report}).strip())
            for line in report.get("problems", [])[:20]:
                print(f"  RED: {line}")
            continue
        if report.get("gate") == DEPENDENCY_GATE_NAME:
            print(format_dependency_direction(report))
        elif report.get("gate") == CORE_SHAPE_GATE_NAME:
            print(format_core_shape(report))
        else:
            print(format_report_only(report))
        for line in report.get("problems", [])[:20]:
            print(f"  RED: {line}")
        for line in report.get("warnings", [])[:20]:
            print(f"  WARN: {line}")
    if args.json:
        print(json.dumps(reports if len(reports) != 1 else reports[0],
                         ensure_ascii=False, indent=2))
    return 0 if all(r.get("state") != "RED" for r in reports) else 1



def selftest_report_only() -> int:
    """自检：临时 fixture 正向 PASS，去掉 oracle 字段后必须 RED。"""
    ok = True
    with tempfile.TemporaryDirectory(prefix="l4prov-selftest-") as td:
        d = Path(td)
        png = d / "case-selftest_f00001_tag.png"
        png.write_bytes(b"png-selftest")
        sha = _sha256_file(png)
        prov = {
            "schema": 3, "side": "emu", "oracle": "fceux-2.2.3",
            "fceux_sha256": "6d5129bbf0e71fed54347583c024a04d671ebcbbd8bd52e5ab7b7d74beac013d",
            "rom_sha256": "e6e6b7014685adae447ebb3833242815747bc1e5df83ade79f693fb67cf565b6",
            "scenario_sha256": sha, "case": "case-selftest",
            "input_schedule_sha256": sha, "capture_api": "gui.savescreenshotas",
            "frame_origin": "frame-start", "frames": 1,
            "artifacts": {png.name: sha},
        }
        row = {
            "case": "case-selftest", "prov": dict(prov),
            "cells": [{"file": png.name, "ref_sha256": sha, "frame": 1, "tag": "tag"}],
        }
        (d / "matrix.json").write_text(json.dumps({
            "schema": "l4-fceux-gen1", "rows": [row],
            "summary": {"cells": 1, "match": 1, "diff": 0, "blocked": 0},
        }), encoding="utf-8")
        (d / "case-selftest.l4prov.json").write_text(json.dumps(prov), encoding="utf-8")
        good = evaluate_l4_reference_provenance(d)
        ok = ok and good["state"] == "PASS"
        print(f"[{'PASS' if good['state']=='PASS' else 'FAIL'}] report-only 正向 fixture：state={good['state']}")

        bad = dict(prov)
        bad.pop("oracle")
        (d / "case-selftest.l4prov.json").write_text(json.dumps(bad), encoding="utf-8")
        red = evaluate_l4_reference_provenance(d)
        ok = ok and red["state"] == "RED"
        print(f"[{'PASS' if red['state']=='RED' else 'FAIL'}] report-only 负向 fixture（缺 oracle）：state={red['state']}")
    print(f"report-only selftest: {'PASS' if ok else 'FAIL'}")
    return 0 if ok else 1


# ---------------------------------------------------------------- report-only 门（#371）
# #367 迁移顺序第 2 条：dependency-direction。只报告，不参与 PASS/FAIL 计数。
DEPENDENCY_GATE_NAME = "dependency-direction"
DEP_KNOWN_PACKAGES = {
    "game-data", "game-platform",
    "game-shell-pc", "game-tools", "pack-tool", "game-render-nes", "game-render-modern", "game-render-scene",
    "game-core", "game-render", "game-audio-apu",
    "game-app", "game-contract", "game-pc",
}
# 唯一组合根（docs/design/shell-layering-reintegration.md §2/§2.4）：只有它们可依赖
# 保真后端 game-render-nes / game-audio-apu；game-app 等非组合根禁止（含 dev/build/target）。
DEP_COMPOSITION_ROOTS = {"game-contract", "game-pc"}
DEP_BACKEND_PACKAGES = {"game-render-nes", "game-render-modern", "game-audio-apu"}
# 过渡期仅保留既有边（Task4 已清 shell→present-nes；Task8 清 core→present-nes）。
# 不按 crate 整体豁免，避免掩盖新增违规。
# 目标边界（本仓当前状态；只锁已确认的方向，不把“未来分层”写成既成事实）：
# - 生产 crate 不得被观测/对拍 crate（game-oracle）反向依赖；
# - game-core 不得依赖 shell/platform/oracle；
# - game-data 不得依赖 core/platform/shell/oracle；
# - game-platform 不得依赖 core/shell/oracle；
# - shell 不得直接依赖 oracle（Task4 后仅允许 platform，见分层方案）；
# - 工具 crate 不得依赖 oracle（工具不得借对拍宿主）。
DEP_FORBIDDEN = {
    "game-data": {"game-platform", "game-shell-pc", "game-oracle", "game-core", "game-render", "game-render-nes", "game-render-modern", "game-render-scene", "game-audio-apu", "game-app", "game-contract", "game-pc", "game-tools", "pack-tool", "game-leaf"},
    "game-platform": {"game-data", "game-core", "game-render", "game-render-nes", "game-render-modern", "game-render-scene", "game-audio-apu", "game-shell-pc", "game-oracle", "game-app", "game-contract", "game-pc", "game-tools", "pack-tool", "game-leaf"},
    # Task4 后 shell 是平台库：只依赖 game-platform + minifb，其他本仓 crate 全部禁止。
    "game-shell-pc": {"game-data", "game-oracle", "game-tools", "pack-tool", "game-leaf", "game-core", "game-render", "game-render-nes", "game-render-modern", "game-render-scene", "game-audio-apu", "game-app", "game-contract", "game-pc"},
    "game-tools": {"game-oracle", "game-render-scene", "game-render-modern"},
    "pack-tool": {"game-oracle", "game-render-scene", "game-render-modern"},
    # 保真呈现后端按宪章 §3.2 依赖 game-render + game-data（不再禁止 game-data）。
    "game-render-nes": {"game-platform", "game-shell-pc", "game-oracle", "game-leaf", "game-core", "game-app", "game-contract", "game-pc"},
    "game-render-modern": {"game-platform", "game-shell-pc", "game-oracle", "game-leaf", "game-core", "game-app", "game-contract", "game-pc"},
    "game-render-scene": {"game-platform", "game-shell-pc", "game-oracle", "game-leaf", "game-core", "game-app", "game-contract", "game-pc"},
    # #374：叶子 crate 只收零跨模块依赖的原语（arith/rng/gap），不得反向依赖任何本仓 crate。
    # 阶段 1 新内核（docs/spec/modern-kernel-foundation.md §2）：game-core 依赖 game-data；
    # 不得依赖平台/呈现/后端/旧核心/工具/对拍宿主。
    "game-core": {"game-platform", "game-render", "game-render-nes", "game-render-modern", "game-render-scene", "game-shell-pc", "game-oracle", "game-tools", "pack-tool", "game-leaf", "game-app", "game-contract", "game-pc"},
    # 中立呈现层依赖 game-core（D0.1 引擎语义、D0.2 领域类型均归 game-core）：不得依赖数据/后端/平台。
    "game-render": {"game-data", "game-platform", "game-render-nes", "game-render-modern", "game-render-scene", "game-shell-pc", "game-oracle", "game-tools", "pack-tool", "game-leaf", "game-app", "game-contract", "game-pc", "game-audio-apu"},
    # 音频后端依赖 game-render + game-core（D0.2 声音类型归 game-core）；不得访问其它层。
    "game-audio-apu": {"game-leaf", "game-platform", "game-shell-pc", "game-oracle", "game-tools", "pack-tool", "game-render-nes", "game-render-modern", "game-render-scene", "game-app", "game-contract", "game-pc", "game-data"},
    # 应用装配：只依赖 platform/game-core/render/data；禁止任何后端（含 dev/build/target）。
    "game-app": {"game-leaf", "game-render-nes", "game-render-modern", "game-render-scene", "game-audio-apu", "game-oracle", "game-tools", "pack-tool", "game-contract", "game-pc"},
    # 测试台组合根：允许后端与 game-core，但不得依赖旧宿主/产品入口/工具。
    "game-contract": {"game-leaf", "game-oracle", "game-pc", "game-tools", "pack-tool"},
    # 产品组合根：允许后端，但不得依赖 game-core（内核）/旧宿主/测试台/工具。
    "game-pc": {"game-leaf", "game-oracle", "game-contract", "game-core", "game-tools", "pack-tool"},
}
_DEP_SECTIONS = ("dependencies", "dev-dependencies", "build-dependencies")


def _dep_section_base(section: str) -> tuple[str, str] | None:
    """返回 (section_kind, subtable_dep_name|None)；支持 target.* 前缀。"""
    m = re.search(r"(?:^|\.)(dependencies|dev-dependencies|build-dependencies)(?:\.(.+))?$", section)
    if not m:
        return None
    prefix = section[:m.start()].strip(".")
    if prefix and not prefix.startswith("target."):
        return None
    return m.group(1), (m.group(2).strip().strip('"') if m.group(2) else None)


def _cargo_manifest_edges(path: Path) -> tuple[str, list[tuple[str, str, str]]]:
    """极简 Cargo.toml 直依赖读取：返回 (package, [(dep, section, path?)])。

    读 `[dependencies]`/`[dev-dependencies]`/`[build-dependencies]` 及 `target.*`
    下的同类表与子表（如 `[target.'cfg(unix)'.dependencies]` /
    `[target.x.dev-dependencies.foo]`）；子表内 `package = "real"` 可覆盖依赖包名；
    inline `dep = { package = "real", path = ".." }` 也取 `package` 名。
    """
    pkg = ""
    deps: list[tuple[str, str, str]] = []
    section = ""
    subtable_idx: int | None = None
    for raw in path.read_text(encoding="utf-8").splitlines():
        line = raw.split("#", 1)[0].strip()
        if not line:
            continue
        if line.startswith("[") and line.endswith("]"):
            section = line.strip("[]").strip()
            subtable_idx = None
            parsed = _dep_section_base(section)
            if parsed and parsed[1]:
                deps.append((parsed[1], parsed[0], path.parent.as_posix()))
                subtable_idx = len(deps) - 1
            continue
        if section == "package":
            m = re.match(r'^name\s*=\s*"([^"]+)"', line)
            if m:
                pkg = m.group(1)
            continue
        if subtable_idx is not None:
            pm = re.match(r'^package\s*=\s*"([^"]+)"', line)
            if pm:
                old_dep, base, parent = deps[subtable_idx]
                deps[subtable_idx] = (pm.group(1), base, parent)
            continue
        parsed = _dep_section_base(section)
        if not parsed or parsed[1] or "=" not in line:
            continue
        key, val = line.split("=", 1)
        key = key.strip().strip('"')
        dep = key
        pm = re.search(r'package\s*=\s*"([^"]+)"', val)
        if pm:
            dep = pm.group(1)
        deps.append((dep, parsed[0], path.parent.as_posix()))
    return pkg, deps

def evaluate_dependency_direction(root: Path = ROOT) -> dict:
    """report-only 判据（#367 §3.1 dependency-direction）：
    - 扫 `root/crates/**/Cargo.toml`，读取 package 与 dependencies/dev/build 直依赖；
    - 生产 crate 被 `game-oracle` 反向依赖 ⇒ RED；
    - 按 DEP_FORBIDDEN 检查明确禁止的方向；
    - 未知 package 记 WARN（不把新 crate 当已知层）；
    - 外部依赖不进入判定，只计数。
    说明：`use` 不可能跨 crate 而不在 Cargo.toml 声明直依赖，故本门以 manifest
    为充分判据；`cargo tree` 只用于人工复核传递依赖。
    """
    report = {
        "gate": DEPENDENCY_GATE_NAME,
        "dir": str(root),
        "state": "PASS",
        "counts": {
            "crates": 0, "edges": 0, "path_edges": 0,
            "violations": 0, "unknown_crates": 0, "manifest_errors": 0,
        },
        "problems": [],
        "warnings": [],
        "crates": {},
    }
    counts = report["counts"]
    problems = report["problems"]
    warnings = report["warnings"]
    crates_dir = root / "crates"
    manifests = sorted(crates_dir.rglob("Cargo.toml")) if crates_dir.is_dir() else []
    if not manifests:
        report["state"] = "WARN"
        warnings.append(f"未找到 crates/*/Cargo.toml：{crates_dir}")
        return report
    parsed: dict[str, list[tuple[str, str, str]]] = {}
    for mf in manifests:
        try:
            pkg, deps = _cargo_manifest_edges(mf)
        except OSError as exc:
            counts["manifest_errors"] += 1
            problems.append(f"{mf}: 读取失败 {exc}")
            continue
        if not pkg:
            counts["manifest_errors"] += 1
            problems.append(f"{mf}: 缺 [package].name")
            continue
        counts["crates"] += 1
        parsed[pkg] = deps
        report["crates"][pkg] = mf.relative_to(root).as_posix()
        if pkg not in DEP_KNOWN_PACKAGES:
            counts["unknown_crates"] += 1
            warnings.append(f"{pkg}: 未登记层（新 crate 需登记后再转阻断）")
    for pkg, deps in sorted(parsed.items()):
        for dep, section, parent in deps:
            counts["edges"] += 1
            if dep in DEP_KNOWN_PACKAGES:
                counts["path_edges"] += 1
            if dep == "game-oracle" and pkg != "game-oracle":
                counts["violations"] += 1
                problems.append(f"{pkg}: {section} 依赖 game-oracle（生产/工具不得依赖对拍宿主）")
            if dep in DEP_FORBIDDEN.get(pkg, set()):
                counts["violations"] += 1
                problems.append(f"{pkg}: {section} 依赖 {dep}（禁止方向）")
            if (dep in DEP_BACKEND_PACKAGES
                    and pkg not in DEP_COMPOSITION_ROOTS):
                counts["violations"] += 1
                problems.append(
                    f"{pkg}: {section} 依赖后端 {dep}（仅组合根 game-contract/game-pc/game-oracle 可依赖）")
    if problems:
        report["state"] = "RED"
    elif warnings:
        report["state"] = "WARN"
    return report


def run_dependency_direction() -> dict:
    t0 = time.monotonic()
    report = evaluate_dependency_direction()
    report["seconds"] = time.monotonic() - t0
    return report


def _load_architecture_boundary():
    import importlib.util as _ilu
    spec = _ilu.spec_from_file_location(
        "gates_architecture_boundary", Path(__file__).with_name("architecture_boundary.py"))
    mod = _ilu.module_from_spec(spec)
    assert spec.loader is not None
    spec.loader.exec_module(mod)
    return mod


def gate_architecture_boundary() -> tuple[str, str]:
    """阶段 1 WP1.1 阻断门：新 crate 零命中 + 存量迁移目录基线只减不增/白名单。

    判定（docs/design/modern-rewrite-charter.md §3.4；实现单源 gates/architecture_boundary.py）：
    strict 目录任何未豁免命中 ⇒ FAIL；legacy 目录新条目/计数上涨/基线不可解析/缺失 ⇒ FAIL；
    依赖方向由 dependency-direction 唯一判定，本门不重复判箭头。
    """
    mod = _load_architecture_boundary()
    report = mod.evaluate_architecture_boundary(ROOT)
    c = report["counts"]
    line = (
        f"architecture-boundary：strict_hits={c['strict']} legacy_hits={c['legacy']} "
        f"baseline={c['baseline']} allowlist={c['allowlist']}"
    )
    if report["state"] != "PASS":
        return FAIL, f"{line} — {'; '.join(report['problems'][:6])}"
    if report["warnings"]:
        return PASS, f"{line}（警告 {len(report['warnings'])}：{report['warnings'][0]}）"
    return PASS, line


def gate_dependency_direction() -> tuple[str, str]:
    """#372 阻断门：crate 依赖方向。

    判定（写死于 README §dependency-direction）：
    - violations>0 ⇒ FAIL（禁止方向/反向依赖 game-oracle）；
    - manifest_errors>0 ⇒ FAIL（清单不可解析=边界不可判定，不能按绿放行）；
    - unknown_crates>0 ⇒ FAIL（新 crate 未登记层；登记 DEP_KNOWN_PACKAGES 后才放行）；
    - 其余 PASS。WARN 仅用于「没有 crates/ 目录」的自举态。
    """
    return _dep_verdict(evaluate_dependency_direction(ROOT))


def _dep_verdict(report: dict) -> tuple[str, str]:
    """把 evaluate 的 report 映射成门禁裁决（纯函数，selftest 可直测）。"""
    c = report["counts"]
    line = (
        f"dependency-direction：crates={c['crates']} edges={c['edges']} "
        f"path_edges={c['path_edges']} violations={c['violations']} "
        f"unknown_crates={c['unknown_crates']} manifest_errors={c['manifest_errors']}"
    )
    bad = c["violations"] + c["manifest_errors"] + c["unknown_crates"]
    if bad:
        names = "; ".join((report["problems"] + report["warnings"])[:6])
        return FAIL, f"{line} — {names}"
    if report["state"] == "WARN":
        return PASS, line + "（自举态：无 crates/ 目录）"
    return PASS, line


def format_dependency_direction(report: dict) -> str:
    c = report.get("counts", {})
    state = report.get("state", "WARN")
    return (f"[REPORT-ONLY {state:<9}] {DEPENDENCY_GATE_NAME:<24} "
            f"({report.get('seconds', 0.0):6.2f}s, ENABLED, README: report-only) "
            f"crates={c.get('crates', 0)} edges={c.get('edges', 0)} "
            f"path_edges={c.get('path_edges', 0)} violations={c.get('violations', 0)} "
            f"unknown_crates={c.get('unknown_crates', 0)} manifest_errors={c.get('manifest_errors', 0)}"
            f" —— report-only：不参与 PASS/FAIL 计数，RED 也不阻断 CHECK；"
            f"问题={len(report.get('problems', []))} 警告={len(report.get('warnings', []))}")


def selftest_dependency_direction() -> int:
    """自检：正向树 PASS；明文禁止/后端矩阵/target-dev-build 别名/组合根正例逐项隔离断言。"""
    ok = True
    with tempfile.TemporaryDirectory(prefix="depdir-selftest-") as td:
        root = Path(td)
        crates = root / "crates"
        def write(name: str, body: str) -> None:
            d = crates / name
            d.mkdir(parents=True, exist_ok=True)
            (d / "Cargo.toml").write_text(body, encoding="utf-8")
        def remove(name: str) -> None:
            (crates / name / "Cargo.toml").unlink(missing_ok=True)
        write("game-data", '[package]\nname = "game-data"\n[dependencies]\n')
        write("game-platform", '[package]\nname = "game-platform"\n[dependencies]\n')
        write("game-render-scene", '[package]\nname = "game-render-scene"\n[dependencies]\n')
        write("game-shell-pc", '[package]\nname = "game-shell-pc"\n[dependencies]\n'
                               'game-platform = { path = "../game-platform" }\n')
        write("game-core", '[package]\nname = "game-core"\n[dependencies]\n')
        write("game-render", '[package]\nname = "game-render"\n[dependencies]\n'
                               'game-core = { path = "../game-core" }\n')
        write("game-render-nes", '[package]\nname = "game-render-nes"\n[dependencies]\n'
                                   'game-render = { path = "../game-render" }\n')
        write("game-audio-apu", '[package]\nname = "game-audio-apu"\n[dependencies]\n'
                                 'game-render = { path = "../game-render" }\n'
                                 'game-core = { path = "../game-core" }\n')
        good = evaluate_dependency_direction(root)
        ok = ok and good["state"] == "PASS" and good["counts"]["violations"] == 0
        print(f"[{'PASS' if good['state']=='PASS' else 'FAIL'}] dependency-direction 正向 fixture：state={good['state']} violations={good['counts']['violations']}")

        # 1) 明确禁止方向（game-platform → game-shell-pc）。
        write("game-platform", '[package]\nname = "game-platform"\n[dependencies]\n'
                               'game-shell-pc = { path = "../game-shell-pc" }\n')
        red = evaluate_dependency_direction(root)
        v, _ = _dep_verdict(red)
        ok = ok and red["counts"]["violations"] == 1 and v == FAIL and any(
            "game-platform" in pr and "game-shell-pc" in pr and "禁止方向" in pr for pr in red["problems"])
        print(f"[{'PASS' if red['counts']['violations']==1 else 'FAIL'}] 禁止方向 fixture（game-platform→game-shell-pc）：violations={red['counts']['violations']}")
        write("game-platform", '[package]\nname = "game-platform"\n[dependencies]\n')

        # 1b) 共享呈现支持 game-render-scene 对 game-core 等非呈现层禁止（verifier-slice6 P2）。
        write("game-core", '[package]\nname = "game-core"\n[dependencies]\n'
                           'game-render-scene = { path = "../game-render-scene" }\n')
        scene_red = evaluate_dependency_direction(root)
        ok = ok and scene_red["counts"]["violations"] == 1 and any(
            "game-core" in pr and "game-render-scene" in pr and "禁止方向" in pr for pr in scene_red["problems"])
        print(f"[{'PASS' if scene_red['counts']['violations']==1 else 'FAIL'}] game-core→game-render-scene 禁止 fixture：violations={scene_red['counts']['violations']}")
        write("game-core", '[package]\nname = "game-core"\n[dependencies]\n')

        # 2) 组合根允许集正反例。
        write("game-contract", '[package]\nname = "game-contract"\n[dependencies]\n'
                               'game-tools = { path = "../game-tools" }\n')
        c_red = evaluate_dependency_direction(root)
        ok = ok and c_red["counts"]["violations"] == 1 and any(
            "game-contract" in pr and "game-tools" in pr and "禁止方向" in pr for pr in c_red["problems"])
        print(f"[{'PASS' if c_red['counts']['violations']==1 else 'FAIL'}] game-contract→game-tools 禁止 fixture：violations={c_red['counts']['violations']}")
        remove("game-contract")
        write("game-pc", '[package]\nname = "game-pc"\n[dependencies]\n'
                         'game-core = { path = "../game-core" }\n')
        pc_red = evaluate_dependency_direction(root)
        ok = ok and pc_red["counts"]["violations"] == 1 and any(
            "game-pc" in pr and "game-core" in pr and "禁止方向" in pr for pr in pc_red["problems"])
        print(f"[{'PASS' if pc_red['counts']['violations']==1 else 'FAIL'}] game-pc→game-core 禁止 fixture：violations={pc_red['counts']['violations']}")
        remove("game-contract")
        remove("game-pc")

        # 3) 通用后端矩阵：非 game-app 的非组合根 + target/dev/package 别名 → 恰好 1 条。
        write("game-core", '[package]\nname = "game-core"\n[dependencies]\n'
                          '[target.\'cfg(unix)\'.dev-dependencies.alias]\n'
                          'package = "game-audio-apu"\npath = "../game-audio-apu"\n')
        red_backend = evaluate_dependency_direction(root)
        ok = ok and red_backend["counts"]["violations"] == 1 and any(
            "game-core" in pr and "game-audio-apu" in pr and "仅组合根" in pr for pr in red_backend["problems"])
        print(f"[{'PASS' if red_backend['counts']['violations']==1 else 'FAIL'}] 非组合根 target/dev 别名后端 fixture：violations={red_backend['counts']['violations']}")
        write("game-core", '[package]\nname = "game-core"\n[dependencies]\n')

        # 4) build-dependencies 子表 + package 别名 → 2 条（禁止方向 + 仅组合根后端兜底）。
        write("game-render", '[package]\nname = "game-render"\n[dependencies]\n'
                               'game-core = { path = "../game-core" }\n'
                               '[build-dependencies.alias]\npackage = "game-audio-apu"\npath = "../game-audio-apu"\n')
        build_red = evaluate_dependency_direction(root)
        ok = ok and build_red["counts"]["violations"] == 2 and any(
            "game-render" in pr and "game-audio-apu" in pr and "禁止方向" in pr for pr in build_red["problems"]) and any(
            "game-render" in pr and "game-audio-apu" in pr and "仅组合根" in pr for pr in build_red["problems"])
        print(f"[{'PASS' if build_red['counts']['violations']==2 else 'FAIL'}] build-dependencies 别名后端 fixture：violations={build_red['counts']['violations']}")
        write("game-render", '[package]\nname = "game-render"\n[dependencies]\n'
                               'game-core = { path = "../game-core" }\n')

        # 5) 组合根正例：game-contract / game-pc 可依赖后端。
        write("game-contract", '[package]\nname = "game-contract"\n[dependencies]\n'
                               'game-audio-apu = { path = "../game-audio-apu" }\n'
                               'game-render-nes = { path = "../game-render-nes" }\n')
        write("game-pc", '[package]\nname = "game-pc"\n[dependencies]\n'
                         'game-audio-apu = { path = "../game-audio-apu" }\n'
                         'game-render-nes = { path = "../game-render-nes" }\n')
        good_roots = evaluate_dependency_direction(root)
        ok = ok and good_roots["state"] == "PASS" and good_roots["counts"]["violations"] == 0
        print(f"[{'PASS' if good_roots['state']=='PASS' else 'FAIL'}] 组合根正例（contract/pc→后端）：state={good_roots['state']}")
        remove("game-contract")
        remove("game-pc")

        # 6) game-app 矩阵无后端（且通用规则仍兜底）。
        write("game-app", '[package]\nname = "game-app"\n[dependencies]\n'
                           'game-core = { path = "../game-core" }\n')
        write("new-probe", '[package]\nname = "new-probe"\n[dependencies]\n')
        unknown = evaluate_dependency_direction(root)
        v2, line2 = _dep_verdict(unknown)
        ok = ok and unknown["counts"]["unknown_crates"] == 1
        ok = ok and v2 == FAIL and "new-probe" in line2
        print(f"[{'PASS' if v2==FAIL else 'FAIL'}] 未登记 crate ⇒ FAIL：{line2[:120]}")
        remove("new-probe")
        good2 = evaluate_dependency_direction(root)
        ok = ok and good2["state"] == "PASS" and good2["counts"]["violations"] == 0
        print(f"[{'PASS' if good2['state']=='PASS' else 'FAIL'}] game-app 无后端依赖 fixture：state={good2['state']}")
    print(f"dependency-direction selftest: {'PASS' if ok else 'FAIL'}")
    return 0 if ok else 1

GATES: list[tuple[str, str, str, str, object]] = [
    # (name, readme_state, 所属命令, 一句话内容, runner)
    ("rom-integrity", "启用（P0）", "rom", "rom/ sha256 对照 SHA256SUMS", gate_rom_integrity),
    ("seed-integrity", "S1 交付后启用", "seed", "reference/seed/ 反汇编投影 sha+行数对照 baseline", gate_seed_integrity),
    ("assets-manifest", "启用", "check", "ContentPack/资产清单 ratchet（baseline assets 或 data/content/manifest.json）", gate_assets_manifest),
    ("naming-ledger", "台账创建后自动启用", "naming", "每条 rename 带 evidence 可复现指针", gate_naming_ledger),
    ("knowledge-format", "启用", "check", "知识库 frontmatter/type/文件名前缀", gate_knowledge_format),
    ("docs-links", "启用", "check", "文档相对链接有效性", gate_docs_links),
    ("rust-tests", "crates/ 创建后自动启用", "check", "cargo test --workspace + 测试数 ratchet", gate_rust_tests),
    ("rust-fmt", "启用（2026-12-27）", "check", "全库 rustfmt 一致性（cargo fmt --all -- --check）", gate_rust_fmt),
    ("scenario-coverage-ledger", "台账建立后启用", "check",
     "现代场景覆盖台账累计计数（rank≥state）只增不降、条目 id 不减、逐条 rank 不回退、evidence 路径须存在",
     gate_coverage_ratchet),
    ("staged-surface", "启用（W5）", "check",
     "暂存面≡工作树（提交面一致性：门禁结论必须描述被提交的树）", gate_staged_surface),
    ("tree-coherence", "启用", "check",
     "Rust mod 引用⊆提交树（未跟踪件掩盖破树侦测）", gate_tree_coherence),
    ("doc-sync", "启用", "check",
     "双写片段逐字同文（pipeline↔design，F3 类漂移拦截）", gate_doc_sync),
    ("shared-inode-locks", "启用（事故③护栏）", "check",
     "CARGO_HOME 锁文件跨家共享 inode 机检（硬链快照忘删锁=挂死复发面拦截）", gate_shared_inode_locks),
    ("arch-contract", "启用（r19→m21400 裁剪）", "check",
     "analysis/ 不入库红线（G11 依赖方向判据已按用户裁定移除，重构期放开）", gate_arch_contract),
    ("data-boundary", "启用（W1/v2）", "check",
     "数据边界 v2：三分母（data 只减不增/fixture 禁进包/symbol 免检）+ 全字面量形识别 + assets/*.pack 不入库",
     gate_data_boundary),
    ("tools-boundary", "启用（W1）", "check",
     "工具边界：rom: &[u8] 只允许出现在 extract.rs / pack-tool（运行期不读 ROM）", gate_tools_boundary),
    ("asset-pack", "启用（W4；Task 6 适配 ContentPack）", "check",
     "内容包/资产包自证：ContentPack 构建校验优先，回退历史 pack verify（缺 rom/pack 显式 SKIP）", gate_asset_pack),
    ("no-env-hooks", "启用（2026-11-15）", "check",
     "禁逻辑层环境变量测试钩子：诊断只能走独立测试用例或 --trace 启动参数（用户裁定）",
     gate_no_env_hooks),
    ("dependency-direction", "启用（#372 阻断）", "check",
     "crate 依赖方向：禁止方向/非组合根后端依赖/未登记 crate/清单不可解析 ⇒ FAIL",
     gate_dependency_direction),
    ("architecture-boundary", "启用（阶段 1）", "check",
     "新 crate 零命中（禁用标识符/地址区间字面量）+ 存量迁移目录基线只减不增/白名单（gates/architecture_boundary.py）",
     gate_architecture_boundary),
    ("content-equivalence", "启用（Task 4）", "check",
     "内容等价：NES 旧解码 vs ContentPack 字段级比较（pack-tool equivalence；缺资产显式 SKIP + synthetic 常跑）",
     gate_content_equivalence),
    ("content-boundary", "启用（Task 4.5）", "check",
     "内容边界：data/content 只放作者 JSON/PNG（禁 seed/生成物/大文件；manifest schema=2；项目资产登记许可）",
     gate_content_boundary),
]


def run_gate(entry) -> dict:
    """跑单门禁并计时（seconds 进结果=耗时量化可见，非隐性成本）。"""
    name, readme_state, command, summary, runner = entry
    t0 = time.monotonic()
    try:
        verdict, detail = runner()
    except (RatchetError, BaselineFormatError, ValueError) as exc:
        verdict, detail = FAIL, f"{type(exc).__name__}: {exc}"
    elapsed = time.monotonic() - t0
    return {
        "name": name,
        "readme_state": readme_state,
        "command": command,
        "summary": summary,
        "verdict": verdict,
        "detail": detail,
        "seconds": elapsed,
    }


def run_all_gates(fast_only: bool = False) -> list[dict]:
    """跑门禁。fast_only=True 时慢层（SLOW_GATES）显式 SKIP——绝不静默缺席。

    慢层 SKIP 的 detail 必须写明「由哪条路径兜底」，否则 README 的「SKIP 显式打印」承诺失效。
    门禁之间无共享可变状态（只读扫描/git 读/独立子进程），按注册顺序并行执行、
    结果按注册顺序返回（输出顺序不变）。墙钟 = max(最慢门, 其余门)，不再求和。
    """
    results: list[dict | None] = [None] * len(GATES)
    pending: list[tuple[int, tuple]] = []
    for index, entry in enumerate(GATES):
        if fast_only and entry[0] in SLOW_GATES:
            results[index] = {
                "name": entry[0],
                "readme_state": entry[1],
                "command": entry[2],
                "summary": entry[3],
                "verdict": SKIP,
                "detail": ("慢层（实测 "
                           f"{'440s' if entry[0] == 'l4' else '4.4s'}）——**不进任何 git hook**；"
                           f"显式命令才跑：`gates/cli.py {'l4' if entry[0] == 'l4' else 'visual'}` "
                           "/ `check --full` / 里程碑 `all` / CI"),
                "seconds": 0.0,
            }
            continue
        pending.append((index, entry))
    if pending:
        from concurrent.futures import ThreadPoolExecutor

        with ThreadPoolExecutor(max_workers=min(8, len(pending))) as pool:
            futures = [(index, pool.submit(run_gate, entry)) for index, entry in pending]
            for index, future in futures:
                results[index] = future.result()
    return [r for r in results if r is not None]


def format_gate_lines(results: list[dict]) -> list[str]:
    lines = []
    for r in results:
        state = "SKIP" if r["verdict"] == SKIP else "ENABLED"
        secs = r.get("seconds", 0.0)
        lines.append(f"[{r['verdict']:<9}] {r['name']:<20} ({secs:6.2f}s, {state}, "
                     f"README: {r['readme_state']}) {r['detail']}")
    return lines


def tolerated_lines(baseline: dict) -> list[str]:
    items = baseline.get("tolerated", [])
    if not items:
        return ["[TOLERATED ] （无）"]
    out = []
    for item in items:
        out.append(
            f"[TOLERATED ] {item['gate']} / {item['item']} —— {item['bug']}: {item['reason']}（显式登记，绝不静默）"
        )
    return out


def summarize(results: list[dict], baseline: dict) -> str:
    counts = {PASS: 0, FAIL: 0, SKIP: 0, TOLERATED: 0}
    for r in results:
        counts[r["verdict"]] = counts.get(r["verdict"], 0) + 1
    # TOLERATED=门禁级 TOLERATED 裁定数 + baseline.tolerated 登记项数（各自显式打印）。
    # 修显式性缺口：原 counts[TOLERATED] 被登记项数覆盖⇒门禁级 TOLERATED（l2_gap_map/现状账
    # 降级面）不进 SUMMARY=「不阻塞≠绿」注释失真。两面相加=显式打印的容忍对象总数。
    counts[TOLERATED] = counts.get(TOLERATED, 0) + len(baseline.get("tolerated", []))
    extra = f" DEFERRED={counts.get(DEFERRED, 0)}" if counts.get(DEFERRED) else ""
    return (
        f"SUMMARY: PASS={counts[PASS]} FAIL={counts[FAIL]} "
        f"SKIP={counts[SKIP]} TOLERATED={counts[TOLERATED]}{extra}"
    )


# ---------------------------------------------------------------- commit-msg 证据门禁

# 别名集合与 gates/README.md 承诺严格一致（t10 R4①）：Evidence:/证据: 与 Confidence:/置信度:
# —— 不接受未文档化别名（如『信心:』/『置信:』）。
EVIDENCE_RE = re.compile(r"^(?:Evidence|证据)\s*[:：]", re.I | re.M)
CONFIDENCE_RE = re.compile(r"^(?:Confidence|置信度)\s*[:：]", re.I | re.M)
# 敏感路径（触及即要求 Evidence/Confidence）。data/status/ 纳入 = t14 F1 攻击链"降基线无痕
# 提交"封口：baseline 更新本就有 --reason 证据，提交摩擦可接受（captain 裁定 + t15 复审共同确认）。
SENSITIVE_PREFIXES = ("data/naming/", "data/status/", "reference/", "rom/")
SENSITIVE_TEXT = "、".join(SENSITIVE_PREFIXES)  # 由集合派生，无第二份文案（t10 R3）


def touched_sensitive(paths: list[str]) -> list[str]:
    hits = []
    for p in paths:
        norm = p.replace("\\", "/").lstrip("./")
        for prefix in SENSITIVE_PREFIXES:
            if norm == prefix.rstrip("/") or norm.startswith(prefix):
                hits.append(norm)
                break
    return hits


def commit_msg_check(message: str, touched: list[str]) -> tuple[bool, str]:
    """触及 data/naming/、reference/、rom/ 的提交必须含 Evidence/Confidence 字段（AGENTS.md §9）。

    删除（D）与改名（R）的路径同样计为"触及"（t10 R4②）。
    """
    hits = touched_sensitive(touched)
    body = "\n".join(ln for ln in message.splitlines() if not ln.lstrip().startswith("#"))
    if not hits:
        base = f"未触及 {SENSITIVE_TEXT}（触及文件 {len(touched)} 个），无需 Evidence/Confidence 字段"
    else:
        missing = []
        if not EVIDENCE_RE.search(body):
            missing.append("Evidence")
        if not CONFIDENCE_RE.search(body):
            missing.append("Confidence")
        if missing:
            return False, (
                f"拒绝 commit：触及 {', '.join(sorted(set(hits)))} 的提交必须含 Evidence/Confidence 字段"
                f"（AGENTS.md §9），缺 {', '.join(missing)}"
            )
        base = f"证据门禁通过：触及 {', '.join(sorted(set(hits)))}，Evidence/Confidence 字段齐备"
    return True, base


# ---------------------------------------------------------------- 命令实现

def integrity_lines(problems: list[str]) -> list[str]:
    if problems:
        return [f"[FAIL     ] baseline-integrity: {p}" for p in problems]
    return ["[OK       ] baseline-integrity: 历史存在且非空；全部 metric 有历史下界可依；sha 链与状态锚点一致（非自洽/单侧改写可检出）"]


def baseline_section() -> tuple[dict | None, list[str], list[tuple[str, int, int, str]], str | None]:
    """基线段统一装配：解析/校验错误一律转显式问题（t14 F2：禁止裸 traceback）。"""
    try:
        baseline = load_baseline()
        integrity = verify_baseline_integrity(baseline)
        rows = ratchet_rows(baseline)
        return baseline, integrity, rows, None
    except (BaselineFormatError, ValueError) as exc:
        return None, [f"{exc}"], [], None


def cmd_status(_args) -> int:
    # 只读预检走快层（≤10s）；慢层显式 SKIP 并注明兜底路径（预检不需要 440s 矩阵）。
    results = run_all_gates(fast_only=True)
    baseline, integrity, rows, parse_error = baseline_section()
    parse_error = parse_error or (None if baseline else "baseline 解析失败，见上方 baseline-integrity 行")
    print("== gates/cli.py status —— 只读预检（SKIP/TOLERATED 显式打印，绝不静默通过） ==")
    print(f"门禁清单 {len(GATES)} 项（与 gates/README.md 对齐）：")
    for line in format_gate_lines(results):
        print(line)
    print("-- 基线对照（data/status/baselines/baseline.json，只升不降） --")
    print(f"{'metric':<26} {'基线':>6} {'现值':>6}  状态")
    ratchet_ok = True
    for key, old, new, state in rows:
        if state.startswith("FAIL"):
            ratchet_ok = False
        print(f"{key:<26} {old:>6} {new:>6}  {state}")
    for line in integrity_lines(integrity):
        print(line)
    if baseline is not None:
        for line in tolerated_lines(baseline):
            print(line)
    print(summarize(results, baseline or {"tolerated": []}))
    any_fail = (any(r["verdict"] == FAIL for r in results) or not ratchet_ok or bool(integrity)
                or baseline is None)
    if any_fail:
        print("STATUS: FAIL（见上方 FAIL 行）")
    else:
        print("STATUS: OK（可动手；先看清 SKIP 项）")
    return 1 if any_fail else 0


def cmd_check(args) -> int:
    """总闸。默认「快层」（≤10s，pre-commit 调用）；--full 跑全量（里程碑/CI 显式调用）。

    分层依据（2026-11-13 实测）：l4=440s 占 97.3%，visual-diff=44s 全 TOLERATED；
    其余 14 门合计 6.6s。把 440s 挂在每次 commit 上只会诱导 --no-verify 绕过。
    """
    full = bool(getattr(args, "full", False))
    wall_started = time.monotonic()
    results = run_all_gates(fast_only=not full)
    baseline, integrity, rows, parse_error = baseline_section()
    parse_error = parse_error or (None if baseline else "baseline 解析失败，见上方 baseline-integrity 行")
    tier = "全量（历史慢层门禁已随 Task 6 退役）" if full else f"快层（预算 {FAST_TIER_BUDGET_S:.0f}s）"
    print(f"== gates/cli.py check —— 总闸 [{tier}]（SKIP/TOLERATED 显式打印） ==")
    for line in format_gate_lines(results):
        print(line)
    # report-only 门（#369/#371）：单独打印，不进入 GATES/summarize。
    # dependency-direction 已按 #372 转入 GATES/阻断（不再在此打印）。
    print(format_report_only(run_report_only()))
    print(format_core_shape(run_core_shape()))
    ratchet_ok = True
    for key, old, new, state in rows:
        verdict = "FAIL" if state.startswith("FAIL") else ("WARN" if state.startswith("PENDING") else "OK")
        if verdict == "FAIL":
            ratchet_ok = False
        print(f"[{verdict:<9}] ratchet:{key} 基线 {old} / 现值 {new} —— {state}")
    for line in integrity_lines(integrity):
        print(line)
    if baseline is not None:
        for line in tolerated_lines(baseline):
            print(line)
    print(summarize(results, baseline or {"tolerated": []}))
    failed = [r["name"] for r in results if r["verdict"] == FAIL]
    if failed or not ratchet_ok or integrity or baseline is None:
        print(f"CHECK: FAIL —— {'; '.join(failed) if failed else ''}"
              f"{'' if ratchet_ok else ' [ratchet]'}"
              f"{'' if not integrity else ' [baseline-integrity: 历史缺失/基线被手工改动/调低，非自洽/单侧改写绕过已被检出]'}。"
              f"按 AGENTS.md §4 定位层后修复根因，禁止调阈值/加白名单掩盖。")
        return 1
    total_s = time.monotonic() - wall_started
    note = ""
    if not full and total_s > FAST_TIER_BUDGET_S:
        note = (f"（超预算 {FAST_TIER_BUDGET_S:.0f}s——请检查新门是否属于慢层，"
                f"SLOW_GATES 无覆盖：{', '.join(sorted((r['name'], round(r.get('seconds', 0.0), 1)) and r['name'] for r in results if r.get('seconds', 0.0) > 1.0))}）")
    print(f"CHECK: PASS（含 0 个静默跳过：所有 SKIP 均已显式打印；本层耗时 {total_s:.2f}s）{note}")
    return 0


def cmd_single(invoked: str, gate_name: str):
    def run(_args) -> int:
        entry = next(e for e in GATES if e[0] == gate_name)
        result = run_gate(entry)
        print(f"== gates/cli.py {invoked} —— 单门禁 {gate_name} ==")
        for line in format_gate_lines([result]):
            print(line)
        return 1 if result["verdict"] == FAIL else 0
    return run


def cmd_all(_args) -> int:
    rc = cmd_check(_args)
    print("-- selftest（门禁工具链自证） --")
    rc_self = cmd_selftest(_args)
    return 1 if (rc or rc_self) else 0


def cmd_baseline(args) -> int:
    baseline = load_baseline()
    if args.baseline_action == "show":
        print(json.dumps(baseline, ensure_ascii=False, indent=2))
        for line in integrity_lines(verify_baseline_integrity(baseline)):
            print(line)
        print(f"-- 历史（{rel(HISTORY_PATH)}，每条更新必须留说明） --")
        for rec in history_records():
            print(json.dumps(rec, ensure_ascii=False))
        return 0
    if args.baseline_action == "update":
        try:
            prior_problems = verify_baseline_integrity(baseline)
            baseline, record = baseline_update(baseline, args.metric, args.value, args.reason)
        except (RatchetError, BaselineFormatError, ValueError) as exc:
            print(f"BASELINE UPDATE 拒绝: {exc}")
            return 1
        record["baseline_sha256"] = save_baseline(baseline)
        if prior_problems:
            record["tamper_recovered"] = prior_problems
        append_history(record)
        print(f"BASELINE UPDATE: {record['metric']} {record['old']} -> {record['new']}")
        if prior_problems:
            print("【留痕】更新前基线处于污染状态（本次更新记为 tamper_recovered，历史永久可见）：")
            for p in prior_problems:
                print(f"  - {p}")
        print(f"说明已留痕 {rel(HISTORY_PATH)}；commit message 必须写明『确认无回退』的证据（AGENTS.md §2）")
        return 0
    if args.baseline_action == "retire":
        try:
            baseline, record = baseline_retire(baseline, args.metric, args.value,
                                               args.reason, args.evidence)
        except (RatchetError, BaselineFormatError, ValueError) as exc:
            print(f"BASELINE RETIRE 拒绝: {exc}")
            return 1
        record["baseline_sha256"] = save_baseline(baseline)
        append_history(record)
        print(f"BASELINE RETIRE: {record['metric']} {record['old']} -> {record['new']}（退役下调）")
        print(f"说明已留痕；commit message 必须写明架构裁定与 A 级证据（AGENTS.md §2/§5）")
        return 0
    if args.baseline_action == "tolerate":
        try:
            baseline, record = baseline_tolerate(baseline, args.gate, args.item, args.bug, args.reason)
        except (RatchetError, BaselineFormatError, ValueError) as exc:
            print(f"BASELINE TOLERATE 拒绝: {exc}")
            return 1
        record["baseline_sha256"] = save_baseline(baseline)
        append_history(record)
        print(f"BASELINE TOLERATE 已登记（显式打印，绝不静默）: {json.dumps(record, ensure_ascii=False)}")
        return 0
    print(f"未知 baseline 子命令: {args.baseline_action}")
    return 2



# ---- goal 循环纪律机械闸（v2 F 波（2026-11-02））--------------------------------

# 探针标签形：行内首个 [tag] token（如 [ifm]/[ifn]/[probe-x]）——归一化=剥该 token 后比对。
PROBE_TAG_RE = re.compile(r"\[[A-Za-z0-9_.-]{1,24}\]")
PROBE_FIX_RE = re.compile(r"^Probe-Fix\s*[:：]", re.I | re.M)
SEMANTIC_SUBJECT_RE = re.compile(r"^(?:feat|fix|refactor|perf)\b", re.I)


def git_staged_diff() -> str:
    """暂存 diff（-U0（改动行纯量））。无暂存⇒空串。"""
    r = subprocess.run(["git", "diff", "--cached", "-U0"], capture_output=True, text=True, cwd=ROOT)
    return r.stdout


def _diff_changed_lines(diff_text: str) -> tuple[list[str], list[str]]:
    """(removed, added) 改动行（去 +/- 前缀（不含 +++/--- 头））。"""
    removed, added = [], []
    for ln in diff_text.splitlines():
        if ln.startswith("+++") or ln.startswith("---"):
            continue
        if ln.startswith("+"):
            added.append(ln[1:])
        elif ln.startswith("-"):
            removed.append(ln[1:])
    return removed, added


def probe_tag_rename_only(diff_text: str) -> bool:
    """纯探针标签改名判据（机械）：改动行非空且（剥 [tag] 归一化后）removed/added 逐行全等。

    机械判据（lead 定稿）：全部改动行仅 [tag] 字节变、归一化后全等。空 diff/含非标签变⇒False。"""
    removed, added = _diff_changed_lines(diff_text)
    if not removed or len(removed) != len(added):
        return False
    for r, a in zip(removed, added):
        nr, na = PROBE_TAG_RE.sub("[TAG]", r), PROBE_TAG_RE.sub("[TAG]", a)
        if nr != na:
            return False
        if r == a:  # 无标签变的行（纯同行）不计改（混入即非"纯改名"）
            return False
    return True


def diff_has_semantic_lines(diff_text: str) -> bool:
    """语义行判定：改动行含代码语义（非空/非纯注释/非纯文档/非纯标签）。"""
    removed, added = _diff_changed_lines(diff_text)
    for ln in removed + added:
        s = ln.strip()
        if not s:
            continue
        if s.startswith(("#", "//", "///", "//!", "*", "/*")):
            continue  # 注释/文档注
        if s.startswith(("--", ";")):
            continue  # asm/lua 注释
        # 纯标签行（剥标签后空）非语义
        if not PROBE_TAG_RE.sub("", s).strip():
            continue
        return True
    return False


# 【2026-11-04 F③ 结构排除（gate 单独 commit）】F③ 本意拦「逐字对表散文污染」
# （goal 循环同段落×N 追加），误伤 markdown 结构行——表格行/分隔/标题/栅栏是文档
# 合法重复（survey 614 行表 10 分隔 8 表头实测误拦）。散文重复照判（自测锚不变）。
_MD_STRUCT = re.compile(r"^(?:\||#{1,6}\s|-{3,}$|~~~|```)")


def doc_dup_line_violation(diff_text: str, path_filter=r"^(?:docs/|.*\.md$)") -> list[str]:
    """文档重复行 lint：同一非空新增行在本 commit 文档 diff 中出现 >2 次 ⇒ 违规行清单。

    结构行排除（_MD_STRUCT：表格行/标题/hr/栅栏）——散文重复仍全量计数。"""
    pf = re.compile(path_filter)
    counts: dict[str, int] = {}
    cur_ok = False
    in_fence = False
    for ln in diff_text.splitlines():
        if ln.startswith("+++ "):
            m = re.search(r" b/(\S+)$", ln)
            cur_ok = bool(m and pf.search(m.group(1)))
            in_fence = False
            continue
        if ln.startswith("+") and not ln.startswith("+++"):
            s = ln[1:].strip()
            if not cur_ok or not s:
                continue
            # 【2026-11-25 F③ 代码块豁免（Human 批准 A 方案）】取证脚本体（heredoc 标记、
            # 同一行 replay 命令、asm 片段）在 fenced code block 内重复是文档本身需要的，
            # 不属「逐字对表散文污染」；围栏外的重复仍全量计数。
            if s.startswith("```") or s.startswith("~~~"):
                in_fence = not in_fence
                continue
            if in_fence or _MD_STRUCT.match(s):
                continue
            counts[s] = counts.get(s, 0) + 1
    return [ln for ln, n in counts.items() if n > 2]


def goal_loop_gate(message: str, diff_text: str) -> tuple[bool, str]:
    """goal 循环纪律机械闸（v2 F）：①纯探针标签改名禁 feat/fix（probe-fix 白名单可放行）
    ②subject 语义声称×diff 无语义行⇒拒 ③文档重复行>2⇒拒。"""
    subject = next((ln.strip() for ln in message.splitlines() if ln.strip()), "")
    probe_fix = bool(PROBE_FIX_RE.search(message))
    tag_only = probe_tag_rename_only(diff_text)
    if tag_only and SEMANTIC_SUBJECT_RE.match(subject) and not probe_fix:
        return False, (
            "拒绝 commit：纯探针标签改名 diff 禁挂 feat/fix subject"
            "——须 chore(instrument) 或 Probe-Fix: <理由> 白名单（v2 F①）"
        )
    if SEMANTIC_SUBJECT_RE.match(subject) and not diff_has_semantic_lines(diff_text):
        return False, (
            "拒绝 commit：subject 声称语义变更而 diff 无语义行"
            "（注释/文档/标签行非语义）——v2 F②"
        )
    dups = doc_dup_line_violation(diff_text)
    if dups:
        return False, (
            f"拒绝 commit：文档重复行 >2 次追加（{len(dups)} 行违规（如 {dups[0][:40]!r}））"
            "——防逐字对表污染（v2 F③）"
        )
    return True, (f"goal 循环机械闸过（tag_only={tag_only} probe_fix={probe_fix}）")


def cmd_commit_msg(args) -> int:
    msg_path = Path(args.msgfile)
    if not msg_path.is_file():
        print(f"commit-msg: 消息文件不存在: {msg_path}")
        return 1
    message = msg_path.read_text(encoding="utf-8")
    try:
        touched = git_staged_files()
    except RuntimeError as exc:
        print(f"commit-msg 拒绝（fail-closed）: {exc}")
        return 1
    ok, detail = commit_msg_check(message, touched)
    if ok:
        g_ok, g_detail = goal_loop_gate(message, git_staged_diff())
        if not g_ok:
            print(f"commit-msg: {g_detail}")
            return 1
        detail += f"；{g_detail}"
    print(f"commit-msg: {detail}")
    return 0 if ok else 1


# ---------------------------------------------------------------- selftest（自证）

def cmd_selftest(_args) -> int:
    cases: list[tuple[str, bool, str]] = []

    def check(name: str, ok: bool, detail: str = "") -> None:
        cases.append((name, ok, detail))

    # 1) ratchet：只升不降
    try:
        ratchet_compare("rust_test_count", 5, 4)
        check("ratchet 拒绝下降", False, "未抛 RatchetError")
    except RatchetError:
        check("ratchet 拒绝下降", True, "下降被 RatchetError 拒绝")
    try:
        ratchet_compare("rust_test_count", 5, 5)
        ratchet_compare("rust_test_count", 5, 6)
        check("ratchet 允许持平/上调", True, "5→5、5→6 合法")
    except RatchetError as exc:
        check("ratchet 允许持平/上调", False, str(exc))

    # 2) 基线更新：强制说明 + 只升不降 + 不低于历史 new + established 自动登记
    with tempfile.TemporaryDirectory() as td:
        tmp = Path(td)
        data = {"schema": 1, "metrics": dict.fromkeys(METRIC_KEYS, 0), "assets": {}, "seed": {},
                "tolerated": [], "established": {}}
        try:
            baseline_update(data, "rom_files_verified", 2, "", hist_floor={})
            check("基线更新拒绝空说明", False, "空 reason 被接受")
        except ValueError:
            check("基线更新拒绝空说明", True, "空 reason 被拒绝")
        data["metrics"]["rom_files_verified"] = 5
        try:
            baseline_update(data, "rom_files_verified", 4, "试图下调", hist_floor={})
            check("基线更新拒绝下调", False, "5→4 下调被接受")
        except RatchetError:
            check("基线更新拒绝下调", True, "5→4 下调被 RatchetError 拒绝")
        try:
            baseline_update(data, "rust_test_count", 3, "试图低于历史 new", hist_floor={"rust_test_count": 5})
            check("基线更新拒绝低于历史 new", False, "历史 new=5 时 value=3 被接受")
        except RatchetError:
            check("基线更新拒绝低于历史 new", True, "历史 new=5 时 value=3 被 RatchetError 拒绝")
        data["metrics"]["rom_files_verified"] = 0
        data, record = baseline_update(data, "rom_files_verified", 2, "M0 自证：ROM 校验计数上调", hist_floor={})
        (tmp / "baseline.json").write_text(baseline_payload(data), encoding="utf-8")
        hist = tmp / "history.jsonl"
        with open(hist, "a", encoding="utf-8") as f:
            f.write(json.dumps(record, ensure_ascii=False) + "\n")
        rec = json.loads(hist.read_text(encoding="utf-8").splitlines()[0])
        check(
            "基线更新留说明机制",
            rec.get("reason") == "M0 自证：ROM 校验计数上调" and rec.get("old") == 0 and rec.get("new") == 2,
            f"history 记录: {json.dumps(rec, ensure_ascii=False)}",
        )
        check("metric>0 自动登记 established", data.get("established", {}).get("rom-integrity") is True,
              f"established={data.get('established')}")
        try:
            baseline_tolerate(data, "docs-links", "docs/x.md", "", "无 bug 编号")
            check("TOLERATED 必须带 BUG 编号", False, "空 bug 被接受")
        except ValueError:
            check("TOLERATED 必须带 BUG 编号", True, "空 BUG 编号被拒绝")

    # 3) baseline.json ↔ history 完整性（t10 R1 + t14 F1：手工旁路必须机器可检出）
    with tempfile.TemporaryDirectory() as td:
        bpath = Path(td) / "baseline.json"
        hpath = Path(td) / "baseline_history.jsonl"

        def mk(v: int) -> dict:
            m = dict.fromkeys(METRIC_KEYS, 0)
            m["rust_test_count"] = v
            return {"schema": 1, "metrics": m, "assets": {}, "seed": {}, "tolerated": [], "established": {}}

        base = mk(5)
        bpath.write_text(baseline_payload(base), encoding="utf-8")
        records = [{
            "ts": "t", "kind": "metric", "metric": "rust_test_count", "old": 0, "new": 5,
            "reason": "初始化", "metrics": dict(base["metrics"]),
            "baseline_sha256": sha256_text_file(bpath),
        }]
        probs = verify_baseline_integrity(base, records, bpath)
        check("完整性校验通过（未污染且快照覆盖全指标）", probs == [], f"problems={probs}")
        tampered = mk(0)                       # 复现 t4 取证：手工把 rust_test_count 5→0
        bpath.write_text(baseline_payload(tampered), encoding="utf-8")
        probs = verify_baseline_integrity(tampered, records, bpath)
        check("手工调低基线被检出（『基线被手工调低』）", any("『基线被手工调低』" in p for p in probs), "; ".join(probs))
        check("手工改动断 sha 链被检出", any("sha 链" in p for p in probs), "; ".join(probs))
        lifted = mk(5)                         # 非下调的非自洽/单侧手改（如塞 tolerated）也必须断链
        lifted["tolerated"] = [{"gate": "x", "item": "y", "bug": "BUG-1", "reason": "r"}]
        bpath.write_text(baseline_payload(lifted), encoding="utf-8")
        probs = verify_baseline_integrity(lifted, records, bpath)
        check("非下调手改同样断链（非自洽/单侧改写不可行）", any("sha 链" in p for p in probs), "; ".join(probs))
        forged = records + [{
            "ts": "t2", "kind": "metric", "metric": "rust_test_count", "old": 5, "new": 1,
            "reason": "伪造", "baseline_sha256": "0" * 64,
        }]
        bpath.write_text(baseline_payload(mk(5)), encoding="utf-8")
        probs = verify_baseline_integrity(mk(5), forged, bpath)
        check("历史记录自身回退被检出", any("回退" in p for p in probs), "; ".join(probs))

        # t14 F1：删历史/空历史 ⇒ FAIL『历史缺失：基线单调性下界不可验证』（禁 vacuous 通过）
        probs = verify_baseline_integrity(mk(5), [], bpath)
        check("删/空历史被检出（禁 vacuous 通过）",
              any("历史缺失：基线单调性下界不可验证" in p for p in probs), "; ".join(probs))
        hpath.write_text("", encoding="utf-8")
        try:
            history_records(hpath)
            check("history_records 空文件前置校验", False, "空历史被接受")
        except BaselineFormatError as exc:
            check("history_records 空文件前置校验", "历史缺失" in str(exc), str(exc))
        hpath.unlink()
        try:
            history_records(hpath)
            check("history_records 缺失前置校验", False, "缺失历史被接受")
        except BaselineFormatError as exc:
            check("history_records 缺失前置校验", "历史缺失" in str(exc), str(exc))
        partial = [{                       # 只留单条记录 ≠ 下界锚：未覆盖 metric 必须报
            "ts": "t", "kind": "metric", "metric": "rust_test_count", "old": 0, "new": 5,
            "reason": "r", "baseline_sha256": sha256_text_file(bpath),
        }]
        probs = verify_baseline_integrity(base, partial, bpath)
        check("下界覆盖缺口被检出（只留部分记录不算下界锚）",
              any("rom_files_verified 基线单调性下界不可验证" in p for p in probs), "; ".join(probs))
        # t14 F2：损坏 JSON ⇒ BaselineFormatError（显式裁定行，禁裸 traceback）
        hpath.write_text("{broken json\n", encoding="utf-8")
        try:
            history_records(hpath)
            check("history JSON 损坏转 BaselineFormatError", False, "损坏历史被接受")
        except BaselineFormatError as exc:
            check("history JSON 损坏转 BaselineFormatError", "解析失败" in str(exc), str(exc))
        bpath.write_text("{broken", encoding="utf-8")
        try:
            load_baseline(bpath)
            check("baseline JSON 损坏转 BaselineFormatError", False, "损坏基线被接受")
        except BaselineFormatError as exc:
            check("baseline JSON 损坏转 BaselineFormatError", "解析失败" in str(exc), str(exc))

    # 4) commit-msg 证据门禁（t10 R4① 别名收紧 + R4② 删除/改名路径语义）
    ok, _ = commit_msg_check("feat(data): rename", ["data/naming/ledger.jsonl"])
    check("commit-msg 拒绝缺 Evidence 的触及提交", not ok, "触及 data/naming/ 且缺 Evidence ⇒ 拒绝")
    ok, _ = commit_msg_check("feat(data): rename\n\nEvidence: bank3:$9A2C", ["rom/Metroid (USA).nes"])
    check("commit-msg 拒绝缺 Confidence 的触及提交", not ok, "触及 rom/ 且缺 Confidence ⇒ 拒绝")
    ok, _ = commit_msg_check(
        "refactor(ref): 拆分\n\nEvidence: bank3:$9A2C STA $0320\nConfidence: 90",
        ["reference/src/a.s"],
    )
    check("commit-msg 接受带 Evidence/Confidence 的触及提交", ok, "字段齐备 ⇒ 接受")
    ok, _ = commit_msg_check("docs(kb): 知识条目", ["docs/knowledge/x.md"])
    check("commit-msg 非触及提交免证据字段", ok, "未触及 data/naming/、reference/、rom/ ⇒ 免除")
    ok, _ = commit_msg_check(
        "feat(data): rename\n\n证据: bank3:$9A2C\n置信度: 90",
        ["data/naming/ledger.jsonl"],
    )
    check("commit-msg 中文 证据/置信度 别名可识别", ok, "文档化中文别名接受")
    ok, _ = commit_msg_check(
        "feat(data): rename\n\n证据: bank3:$9A2C\n信心: 90",
        ["data/naming/ledger.jsonl"],
    )
    check("commit-msg 拒绝未文档化别名『信心:』（R4①）", not ok, "『信心:』不再通过（README 仅承诺 Evidence/证据 + Confidence/置信度）")
    ok, _ = commit_msg_check(
        "feat(data): rename\n\n证据: bank3:$9A2C\n置信: 90",
        ["data/naming/ledger.jsonl"],
    )
    check("commit-msg 拒绝未文档化别名『置信:』（R4①）", not ok, "裸『置信:』不再通过")
    ok, _ = commit_msg_check("# Evidence: 仅在注释行\nfeat: x", ["rom/Metroid (USA).nes"])
    check("commit-msg 注释行 Evidence 不算数", not ok, "仅注释行 ⇒ 拒绝（t4 回归项）")
    ns_text = "D\trom/Metroid (USA).nes\nR100\tdata/naming/ledger.jsonl\tdrafts/old.jsonl\nA\tcrates/x.rs\n"
    ns_paths = parse_name_status(ns_text)
    ok, _ = commit_msg_check("feat: 删除与改名", ns_paths)
    check("删除/改名两侧路径均计入触及（R4②）", not ok and "rom/Metroid (USA).nes" in ns_paths
          and "drafts/old.jsonl" in ns_paths and "data/naming/ledger.jsonl" in ns_paths,
          f"parse_name_status => {ns_paths}")
    ok, msg = commit_msg_check("feat: 删普通文件", parse_name_status("D\tcrates/x.rs\n"))
    check("文案 join 无双斜杠且与敏感集派生一致（R3）",
          ok and SENSITIVE_TEXT in msg and "//" not in msg and SENSITIVE_TEXT == "、".join(SENSITIVE_PREFIXES), msg)
    ok, _ = commit_msg_check("feat(status): 基线调整", ["data/status/baselines/baseline.json"])
    check("data/status/ 计入敏感路径（t14 F1 攻击链封口）", not ok,
          "触及 data/status/ 的提交缺 Evidence/Confidence ⇒ 拒绝（降基线提交必须带证据）")

    # 5) SKIP/TOLERATED 显式打印（不许静默通过）+ 前置对象消失守卫
    # 快层：selftest 验证的是工具链逻辑（ratchet/账/打印），不是矩阵内容——
    # 原跑全量会白等 440s 的 l4（2026-11-13 量化裁定）。
    results = run_all_gates(fast_only=True)
    text = "\n".join(format_gate_lines(results))
    silent = [r["name"] for r in results if r["verdict"] == SKIP and ("SKIP" not in text or not r["detail"].strip())]
    check("SKIP 显式打印（含原因）", not silent, f"违规项: {silent}" if silent else f"{sum(1 for r in results if r['verdict'] == SKIP)} 个 SKIP 全部带原因打印")
    check(
        "TOLERATED 显式打印",
        all("TOLERATED" in ln for ln in tolerated_lines(load_baseline())),
        "baseline.tolerated 全部显式打印",
    )
    check(
        "每个门禁都有裁定行",
        all(r["verdict"] in (PASS, FAIL, SKIP, TOLERATED, DEFERRED) and r["detail"].strip() for r in results),
        f"{len(results)} 个门禁均有 verdict+detail",
    )
    v1, _ = missing_precondition({"established": {}}, "naming-ledger", SKIP, "台账不存在")
    v2, d2 = missing_precondition({"established": {"naming-ledger": True}}, "naming-ledger", SKIP, "台账不存在")
    check("前置对象消失守卫（established ⇒ FAIL『前置对象消失』）", v1 == SKIP and v2 == FAIL,
          f"未建立={v1} 已建立={v2} :: {d2}")

    # 6) 注册表 ↔ gates/README.md 门禁清单逐字对齐 + 命令面双向相等（t10 R2）
    readme = (ROOT / "gates" / "README.md").read_text(encoding="utf-8")
    # "\n## " 切分：`###` 子标题不终止本节（"## " 裸串会误切在 "### " 处，proof-checks 小节实伤）
    section = readme.split("## 门禁清单", 1)[1].split("\n## ", 1)[0]
    rows = re.findall(r"^\|\s*`([a-z0-9-]+)`\s*\|[^|]*\|\s*([^|]+?)\s*\|", section, re.M)
    readme_pairs = [(name, state) for name, state in rows]
    reg_pairs = [(e[0], e[1]) for e in GATES]
    check("注册表与 README 门禁清单一致", readme_pairs == reg_pairs,
          f"README={readme_pairs}" if readme_pairs != reg_pairs else f"{len(reg_pairs)} 项逐字一致")
    # 命令名提取面含数字（Task 6：`l4` 命令名带数字——原 `[a-z-]+` 只抽到 `l` 假不一致）
    cmds = set(re.findall(r"gates/cli\.py ([a-z0-9-]+)", readme))
    actual_cmds = parser_command_names()
    check("CLI 子命令面 ↔ README 命令表双向相等", cmds == actual_cmds,
          f"README={sorted(cmds)} CLI={sorted(actual_cmds)}")

    # 7) rom 锚点校验逻辑（临时文件篡改可检出）
    with tempfile.TemporaryDirectory() as td:
        tmp = Path(td)
        f = tmp / "x.bin"
        f.write_bytes(b"metroid")
        digest = sha256_file(f)
        sums = tmp / "SHA256SUMS"
        sums.write_text(f"{digest}  x.bin\n", encoding="utf-8")
        entries = parse_sha256sums(sums)
        ok = entries.get("x.bin") == sha256_file(f)
        f.write_bytes(b"tampered")
        detected = entries.get("x.bin") != sha256_file(f)
        check("SHA256SUMS 篡改可检出", ok and detected, "一致→通过，改 1 字节→检出不符")

    # 10) tree-coherence：提交树 mod 引用解析（945fe41 缺 nmi.rs 事故的机械门）
    errs = rust_mod_coherence_errors(
        {"crates/x/mod.rs": "pub mod nmi;\n"}, {"crates/x/mod.rs"})
    check("tree-coherence 打回破树掩蔽（mod 目标不在提交树）",
          len(errs) == 1 and "git add" in errs[0], errs[0] if errs else "未报错")
    errs = rust_mod_coherence_errors(
        {"crates/x/mod.rs": "pub mod nmi;\n", "crates/x/nmi.rs": "// ok\n"},
        {"crates/x/mod.rs", "crates/x/nmi.rs"})
    check("tree-coherence 全解析 ⇒ 0 错", errs == [], f"errs={errs}")
    errs = rust_mod_coherence_errors(
        {"crates/x/mod.rs": "mod inline_demo { fn f() {} }\npub mod ok;\n",
         "crates/x/ok.rs": ""},
        {"crates/x/mod.rs", "crates/x/ok.rs"})
    check("tree-coherence 行内 mod 块不误报（仅 `mod X;` 声明形）", errs == [], f"errs={errs}")
    errs = rust_mod_coherence_errors(
        {"crates/x/deep/mod.rs": "pub mod leaf;\n"},
        {"crates/x/deep/mod.rs"})
    check("tree-coherence 嵌套目录解析（deep/leaf.rs 缺 ⇒ 报）",
          len(errs) == 1 and "deep/leaf.rs" in errs[0], errs[0] if errs else "未报错")
    v, d = gate_tree_coherence()
    check("tree-coherence 门禁实跑（本仓）", v == PASS, d)

    # 10b) staged-surface：提交面一致性（c9ddefeb 破树实证——门禁结论须描述被提交的树）
    check("staged-surface 暂存面触及码面 + 同域未暂存 ⇒ 报冲突",
          staged_surface_conflicts({"crates/a.rs", "docs/x.md"}, {"crates/b.rs"})
          == ["crates/a.rs"], staged_surface_conflicts({"crates/a.rs"}, {"crates/b.rs"}))
    check("staged-surface 工作树干净 ⇒ 无冲突",
          staged_surface_conflicts(set(), {"crates/b.rs"}) == [], "unstaged 空")
    check("staged-surface docs-only 提交不被 WIP 连坐",
          staged_surface_conflicts({"crates/a.rs"}, {"docs/x.md"}) == [], "staged 不涉码面")
    check("staged-surface 非码面未暂存（shots/analysis）不报",
          staged_surface_conflicts({"shots_rust/matrix.json"}, {"crates/b.rs"}) == [],
          "产物面不入门禁相关域")
    v, d = gate_staged_surface()
    check("staged-surface 门禁实跑（本仓）", v == PASS, d)

    # 11) doc-sync：双写片段逐字同文（r12 遗留-7 机械门）
    pairs = [("t", ("a.md", r"X=(.*?)\."), ("b.md", r"Y=([^|]*)\|"))]
    errs = doc_sync_errors(pairs, {"a.md": "X=同文片段.", "b.md": "Y=同文片段|"})
    check("doc-sync 同文 ⇒ 0 错", errs == [], f"errs={errs}")
    errs = doc_sync_errors(pairs, {"a.md": "X=甲侧文本.", "b.md": "Y=乙侧文本|"})
    check("doc-sync 打回不同文（F3 类漂移）", len(errs) == 1 and "不同文" in errs[0], errs)
    errs = doc_sync_errors(pairs, {"a.md": "X=甲.", "b.md": "无锚文本"})
    check("doc-sync 打回锚漂移（提取失败）", len(errs) == 1 and "提取失败" in errs[0], errs)
    errs = doc_sync_errors(pairs, {"a.md": "X=甲."})
    check("doc-sync 打回文件缺失", len(errs) == 1 and "缺失" in errs[0], errs)
    v, d = gate_doc_sync()
    check("doc-sync 门禁实跑（本仓 unported-hit-face 对）", v == PASS, d)

    # 12) 台账 ID 唯一+单调（撞号案机械护栏，链规 13a 兜底）
    errs = ledger_id_problems([(1, "N-0001"), (2, "N-0002"), (3, "N-0002")])
    check("台账 ID 撞号打回", len(errs) == 1 and "撞号" in errs[0], errs)
    errs = ledger_id_problems([(1, "N-0002"), (2, "N-0001")])
    check("台账 ID 乱序打回", len(errs) == 1 and "非单调" in errs[0], errs)
    errs = ledger_id_problems([(1, "N-0001"), (2, "N-0002"), (3, "N-0010")])
    check("台账 ID 唯一单调 ⇒ 0 错", errs == [], f"errs={errs}")
    v, d = gate_naming_ledger()
    check("naming-ledger 门禁实跑（本仓 69 条含 ID 校验）", v == PASS, d)

    # 13) knowledge 类型面（Task 1：gap 缺口/deficiency 类——gap-load-snapshot.md 立类实录）
    check("KNOWLEDGE_TYPES 含 gap（缺口/deficiency 类）", "gap" in KNOWLEDGE_TYPES,
          f"KNOWLEDGE_TYPES={sorted(KNOWLEDGE_TYPES)}")
    v, d = gate_knowledge_format()
    check("gap-load-snapshot.md（type:gap）过 gate_knowledge_format 实跑", v == PASS, d)

    # 15) SUMMARY TOLERATED 显式计数（门禁级 TOLERATED 裁定不许被登记项计数覆盖——不阻塞≠静默）
    line = summarize([{"verdict": TOLERATED}], {"tolerated": []})
    check("SUMMARY 计入门禁级 TOLERATED 裁定（显式≠静默）", "TOLERATED=1" in line, line)

    # 19) 资产包自证门禁前置判定（W4：缺 ROM/缺包必须显式 SKIP，不得静默通过）
    check("asset-pack 齐备 ⇒ 不 SKIP", asset_pack_skip_detail(True, True) is None)
    d = asset_pack_skip_detail(False, True)
    check("asset-pack 缺 ROM ⇒ 显式 SKIP 且带生成命令",
          d is not None and "rom/Metroid (USA).nes" in d and "pack-tool" in d, d or "")
    d = asset_pack_skip_detail(True, False)
    check("asset-pack 缺包 ⇒ 显式 SKIP（点名 metroid.pack）",
          d is not None and "assets/metroid.pack" in d, d or "")
    d = asset_pack_skip_detail(False, False)
    check("asset-pack 双缺 ⇒ 两件都点名（不许只说一半）",
          d is not None and "rom/Metroid (USA).nes" in d and "assets/metroid.pack" in d, d or "")
    with tempfile.TemporaryDirectory(prefix="asset-pack-selftest-") as td:
        root = Path(td)
        (root / "data/content").mkdir(parents=True)
        manifest = root / "data/content/manifest.json"
        manifest.write_text("{}", encoding="utf-8")
        (root / "target/seed").mkdir(parents=True)
        seed = root / "target/seed/content.json"
        seed.write_text("{}", encoding="utf-8")
        calls = []

        class _Proc:
            returncode = 0
            stdout = "ok"
            stderr = ""

        def _fake_run(cmd, **kwargs):
            calls.append(cmd)
            return _Proc()

        orig_root, orig_run = globals()["ROOT"], subprocess.run
        try:
            globals()["ROOT"] = root
            subprocess.run = _fake_run
            v, det = gate_asset_pack()
            check("asset-pack ContentPack 无 ROM 环境进入 build 且不传 --rom",
                  v == PASS and calls and "build" in calls[0] and "--rom" not in calls[0],
                  f"{v}: {det}")
            (root / "rom").mkdir()
            (root / "rom/Metroid (USA).nes").write_bytes(b"")
            calls.clear()
            v, det = gate_asset_pack()
            check("asset-pack 有 ROM 时 build 追加 --rom",
                  v == PASS and calls and "--rom" in calls[0], f"{v}: {det}")

            class _FailProc:
                returncode = 1
                stdout = "boom"
                stderr = "oops"

            def _fail_run(cmd, **kwargs):
                calls.append(cmd)
                return _FailProc()

            calls.clear()
            subprocess.run = _fail_run
            v, det = gate_asset_pack()
            check("asset-pack ContentPack build 失败 ⇒ FAIL",
                  v == FAIL and calls and "build" in calls[0], f"{v}: {det}")

            (root / "assets").mkdir()
            (root / "assets/metroid.pack").write_text("legacy", encoding="utf-8")
            seed.unlink()
            calls.clear()
            subprocess.run = _fake_run
            v, det = gate_asset_pack()
            check("asset-pack 仅 manifest 缺 seed ⇒ 显式 SKIP（不退回历史 verify）",
                  v == SKIP and "import-nes" in det and not calls, f"{v}: {det}")

            seed.write_text("{}", encoding="utf-8")
            manifest.unlink()
            calls.clear()
            v, det = gate_asset_pack()
            check("asset-pack 仅 seed 缺 manifest ⇒ 显式 SKIP",
                  v == SKIP and "manifest.json" in det and not calls, f"{v}: {det}")
        finally:
            globals()["ROOT"] = orig_root
            subprocess.run = orig_run
    v, det = gate_asset_pack()
    check("asset-pack 门禁实跑（本仓：verify 通过或显式 SKIP）",
          v in (PASS, SKIP), f"{v}: {det}")

    # 20) 数据边界 v2：三分母 + 全字面量形（W4 第一性复盘·方案 A）
    check("v2 元素计数：十进制数组",
          array_literal_elements("const A: [u8; 3] = [1, 2, 3];") == [("A", 3)])
    check("v2 元素计数：结构体切片（旧口径 0 命中）",
          array_literal_elements(
              "pub const B: &[S] = &[\n  S { x: 1, y: [2, 3] },\n  S { x: 4, y: [5, 6] },\n];"
          ) == [("B", 2)])
    check("v2 元素计数：嵌套元组切片",
          array_literal_elements(
              "const C: [&[(u16,u8)];2] = [ &[(1,2u8),(3,4u8)], &[(5,6u8)] ];"
          ) == [("C", 2)])
    check("v2 注释里的数组不计数",
          array_literal_elements("// const X: [u8;9] = [1,2,3];\nconst D: [u8;2] = [7, 8];")
          == [("D", 2)])
    with tempfile.TemporaryDirectory() as td:
        root = Path(td)
        (root / "crates/x").mkdir(parents=True)
        (root / "data/status").mkdir(parents=True)
        (root / ".gitignore").write_text("assets/*.pack\n", encoding="utf-8")
        src = root / "crates/x/y.rs"
        led = root / DATA_BOUNDARY_REL

        def write_ledger(entries: list[dict], threshold: int = 200) -> None:
            led.write_text(json.dumps({"schema": "data-boundary/v2", "threshold": threshold,
                                       "files": entries}), encoding="utf-8")

        src.write_text("pub const T: [u8; 300] = [" + ",".join(["1"] * 300) + "];\n",
                       encoding="utf-8")
        write_ledger([])
        check("v2 空账本 ⇒ 红", any("files 为空" in p for p in data_boundary_violations(root)))
        write_ledger([{"file": "crates/x/y.rs", "kind": "data", "max": 300}])
        check("v2 已登记 data 持平 ⇒ 绿", data_boundary_violations(root) == [],
              str(data_boundary_violations(root)))
        write_ledger([{"file": "crates/x/y.rs", "kind": "data", "max": 299}])
        check("v2 data 增长 ⇒ 红", any("只减不增" in p for p in data_boundary_violations(root)))
        write_ledger([{"file": "crates/x/y.rs", "kind": "symbol", "max": 300}])
        check("v2 symbol 不受 ratchet ⇒ 绿", data_boundary_violations(root) == [])
        write_ledger([{"file": "crates/x/y.rs", "kind": "mystery", "max": 300}])
        check("v2 kind 非法 ⇒ 红", any("非法" in p for p in data_boundary_violations(root)))
        src.write_text("pub const T: [u8; 0] = [];\n", encoding="utf-8")
        write_ledger([{"file": "crates/x/y.rs", "kind": "data", "max": 300}])
        check("v2 data 归零未删条目 ⇒ 红", any("已归零" in p for p in data_boundary_violations(root)))
        src.write_text("// 文件已清空\n", encoding="utf-8")
        check("v2 data 文件删/清空仍留条目 ⇒ 红",
              any("已归零" in p for p in data_boundary_violations(root)))
        (root / "crates/game-data/src").mkdir(parents=True)
        (root / "crates/game-data/src/extract.rs").write_text(
            "use crate::tests::vectors::V;\n", encoding="utf-8")
        (root / "crates/tests").mkdir(parents=True)
        (root / "crates/tests/vectors.rs").write_text("pub const V: [u8; 2] = [1, 2];\n",
                                                      encoding="utf-8")
        write_ledger([{"file": "crates/tests/vectors.rs", "kind": "fixture", "max": 2}])
        check("v2 fixture 被 extract 引用 ⇒ 红",
              any("绝不许进包" in p for p in data_boundary_violations(root)),
              str(data_boundary_violations(root)))
        (root / "crates/game-data/src/extract.rs").write_text("// 无引用\n", encoding="utf-8")
        check("v2 fixture 未被引用 ⇒ 绿（不受 ratchet）", data_boundary_violations(root) == [],
              str(data_boundary_violations(root)))
        (root / "crates/tests/vectors.rs").write_text("pub const V: [u8; 9] = [1];\n",
                                                      encoding="utf-8")
        check("v2 fixture 体量任意变化 ⇒ 绿（不 ratchet）", data_boundary_violations(root) == [])

    # 19) scenario-coverage-ledger：state 累计计数只增不降 + id 集合不减 + 逐条 rank 不回退
    cov_ev = "docs/findings/movie-6725m-f1031-unroll.md"
    cov_base = {"counts": {"unobserved": 1, "route-only": 2, "verified": 0},
                "ids": ["a", "b", "c"],
                "states": {"a": "unobserved", "b": "route-only", "c": "route-only"}}
    good = {"items": [
        {"id": "a", "kind": "mechanism", "state": "unobserved", "evidence": [cov_ev]},
        {"id": "b", "kind": "mechanism", "state": "route-only", "evidence": [cov_ev]},
        {"id": "c", "kind": "mechanism", "state": "route-only", "evidence": [cov_ev]},
    ]}
    check("scenario-coverage-ledger 持平/新增条目 ⇒ 绿", coverage_ratchet_violations(good, cov_base) == [],
          str(coverage_ratchet_violations(good, cov_base)))
    promoted = {"items": [
        {"id": "a", "kind": "mechanism", "state": "unobserved", "evidence": [cov_ev]},
        {"id": "b", "kind": "mechanism", "state": "verified", "evidence": [cov_ev]},
        {"id": "c", "kind": "mechanism", "state": "route-only", "evidence": [cov_ev]},
    ]}
    check("scenario-coverage-ledger 合法升级 route-only→verified ⇒ 绿（累计口径不误杀）",
          coverage_ratchet_violations(promoted, cov_base) == [],
          str(coverage_ratchet_violations(promoted, cov_base)))
    dropped = {"items": [
        {"id": "a", "kind": "mechanism", "state": "unobserved", "evidence": [cov_ev]},
        {"id": "c", "kind": "mechanism", "state": "route-only", "evidence": [cov_ev]},
    ]}
    check("scenario-coverage-ledger 删条目 id ⇒ 红",
          any("id 集合减少" in p for p in coverage_ratchet_violations(dropped, cov_base)),
          str(coverage_ratchet_violations(dropped, cov_base)))
    downgraded = {"items": [
        {"id": "a", "kind": "mechanism", "state": "unobserved", "evidence": [cov_ev]},
        {"id": "b", "kind": "mechanism", "state": "unobserved", "evidence": [cov_ev]},
        {"id": "c", "kind": "mechanism", "state": "route-only", "evidence": [cov_ev]},
    ]}
    check("scenario-coverage-ledger 条目 rank 回退 ⇒ 红",
          any("state 回退" in p for p in coverage_ratchet_violations(downgraded, cov_base)),
          str(coverage_ratchet_violations(downgraded, cov_base)))
    forged = {"items": [
        {"id": "a", "kind": "mechanism", "state": "verified",
         "evidence": ["docs/definitely-missing-coverage-evidence.md"]},
    ]}
    check("scenario-coverage-ledger evidence 路径不存在 ⇒ 红",
          any("evidence 不存在" in p for p in coverage_ratchet_violations(forged, cov_base)),
          str(coverage_ratchet_violations(forged, cov_base)))
    with tempfile.TemporaryDirectory() as td:
        bp = Path(td) / "coverage_ledger.baseline.json"
        bp.write_text(json.dumps(cov_base), encoding="utf-8")
        v, d = gate_coverage_ratchet(Path(td) / "missing-ledger.json", bp)
        check("scenario-coverage-ledger 台账缺失但基线存在 ⇒ 红（删台账不算停用）",
              v == FAIL and "台账被删除" in d, f"{v}: {d}")
        v, d = gate_coverage_ratchet(Path(td) / "missing-ledger.json",
                                     Path(td) / "missing-baseline.json")
        check("scenario-coverage-ledger 台账与基线均缺失 ⇒ SKIP", v == SKIP, f"{v}: {d}")
        bare = {k: v for k, v in cov_base.items() if k not in ("reason", "updated_at")}
        bp.write_text(json.dumps(bare), encoding="utf-8")
        (Path(td) / "led.json").write_text(json.dumps(good), encoding="utf-8")
        v, d = gate_coverage_ratchet(Path(td) / "led.json", bp)
        check("scenario-coverage-ledger 基线缺 CLI 留痕（手编辑）⇒ 红",
              v == FAIL and "CLI 留痕" in d, f"{v}: {d}")
    v, d = gate_coverage_ratchet()
    check("scenario-coverage-ledger 门禁实跑（本仓台账 vs 基线）", v == PASS, d)

    with tempfile.TemporaryDirectory(prefix="content-boundary-selftest-") as td:
        root = Path(td)
        cdir = root / "data/content"
        (cdir / "assets").mkdir(parents=True)
        (cdir / "assets/a.png").write_bytes(b"png-selftest")
        (cdir / "tilesets").mkdir()
        (cdir / "tilesets/1000.json").write_text(json.dumps({
            "id": 1000, "name": "tiles", "source": {"kind": "project", "path": "assets/a.png"}, "tiles": {},
        }), encoding="utf-8")
        good_manifest = {
            "schema_version": 2, "name": "selftest",
            "assets": [{"id": 1000, "name": "tiles", "kind": "tileset", "path": "assets/a.png",
                        "source": "self", "license": "CC0"}],
        }
        mpath = cdir / "manifest.json"
        mpath.write_text(json.dumps(good_manifest), encoding="utf-8")
        check("content-boundary 正向 fixture ⇒ 绿", content_boundary_violations(root) == [],
              str(content_boundary_violations(root)))
        (cdir / "assets/b.png").write_bytes(b"png-unregistered")
        check("content-boundary 未登记 PNG ⇒ 红",
              any("未在 manifest.assets 登记" in p for p in content_boundary_violations(root)))
        (cdir / "assets/b.png").unlink()
        m = dict(good_manifest); m["seed_provenance"] = {"rom_sha256": "00"}
        mpath.write_text(json.dumps(m), encoding="utf-8")
        check("content-boundary manifest 含 seed_provenance ⇒ 红",
              any("seed_provenance" in p for p in content_boundary_violations(root)))
        m = {"schema_version": 2, "name": "selftest",
             "assets": [{"id": 1000, "name": "tiles", "kind": "tileset", "path": "assets/a.png",
                         "source": "self"}]}
        mpath.write_text(json.dumps(m), encoding="utf-8")
        check("content-boundary 资产缺 license ⇒ 红",
              any("缺 license" in p for p in content_boundary_violations(root)))
        mpath.write_text(json.dumps(good_manifest), encoding="utf-8")
        (cdir / "tilesets/1000.json").write_text(json.dumps({
            "id": 1000, "name": "tiles", "source": {"kind": "nes"}, "tiles": {},
        }), encoding="utf-8")
        check("content-boundary tileset source.kind=nes ⇒ 红",
              any("source.kind=nes" in p for p in content_boundary_violations(root)))
        (cdir / "tilesets/1000.json").write_text(json.dumps({
            "id": 1000, "name": "tiles", "source": {"kind": "project", "path": "assets/a.png"}, "tiles": {},
        }), encoding="utf-8")
        (cdir / "content.pak").write_bytes(b"MDPK")
        check("content-boundary .pak 入库 ⇒ 红",
              any("扩展名" in p for p in content_boundary_violations(root)))
        (cdir / "content.pak").unlink()
        (cdir / "big.json").write_bytes(b" " * (2 * 1024 * 1024 + 1))
        check("content-boundary 超过 2MiB ⇒ 红",
              any("超过上限" in p for p in content_boundary_violations(root)))
        (cdir / "big.json").unlink()
        (cdir / "seed").mkdir()
        (cdir / "seed/content.json").write_text("{}", encoding="utf-8")
        check("content-boundary seed 目录入库 ⇒ 红",
              any("生成物/种子目录" in p for p in content_boundary_violations(root)))

    failed = [c for c in cases if not c[1]]
    for name, ok, detail in cases:
        print(f"  [{'ok' if ok else 'FAIL'}] {name}" + (f" —— {detail}" if detail else ""))
    print(f"SELFTEST: {len(cases) - len(failed)}/{len(cases)} 通过")
    return 1 if failed else 0


# ---------------------------------------------------------------- 入口

def build_parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(prog="gates/cli.py", description="门禁工具链单一真相源（AGENTS.md §5）")
    sub = parser.add_subparsers(dest="command", required=True)

    sub.add_parser("status", help="只读预检：门禁清单 + 启用/SKIP 状态 + 基线对照").set_defaults(func=cmd_status)
    p_chk = sub.add_parser("check", help="总闸（pre-commit 调用快层 ≤10s；--full 为兼容参数，慢层门禁已退役）")
    p_chk.add_argument("--full", action="store_true",
                       help="兼容参数：历史慢层门禁（l4 run-all / visual-diff）已退役，当前与快层相同")
    p_chk.set_defaults(func=cmd_check)
    # 单门禁命令只有 README 命令表所列的 6 个（t10 R2：CLI 子命令面与 README 双向一致，
    # 不再注册门禁名别名；l4/completeness-ratchet/bankvars 已于 Task 6 退役）。
    for cmd_name, gate_name in (("rom", "rom-integrity"), ("seed", "seed-integrity"),
                                ("naming", "naming-ledger")):
        p = sub.add_parser(cmd_name, help=f"单门禁 {gate_name}")
        p.set_defaults(func=cmd_single(cmd_name, gate_name))
    sub.add_parser("all", help="全量：所有门禁 + selftest").set_defaults(func=cmd_all)
    p_ro = sub.add_parser(
        "report-only",
        help="report-only 门（不参与 PASS/FAIL 计数）：dependency-direction / core-shape / layer-ledger",
    )
    p_ro.add_argument("--gate", choices=("all", "dependency-direction", "core-shape", "layer-ledger"),
                      default="all", help="选择 report-only 门（默认全部；l4-reference-provenance 已随 l4 退役归档）")
    p_ro.add_argument("--root", help="dependency-direction 仓库根（默认本仓）")
    p_ro.add_argument("--json", action="store_true", help="额外输出机器可读 JSON")
    p_ro.add_argument("--selftest", action="store_true", help="临时 fixture 正向 PASS/负向 RED 自检")
    p_ro.set_defaults(func=cmd_report_only)
    sub.add_parser(
        "sync-anchors",
        help="把 STATE_ANCHOR_FILES 的 sha256 重新登记进 SHA256SUMS（状态文件写盘后调用）",
    ).set_defaults(func=cmd_sync_anchors)
    sub.add_parser("selftest", help="门禁工具链自证（ratchet/commit-msg/SKIP 打印/清单对齐）").set_defaults(func=cmd_selftest)

    p_base = sub.add_parser("baseline", help="基线管理（只升不降 + 强制说明）")
    base_sub = p_base.add_subparsers(dest="baseline_action", required=True)
    base_sub.add_parser("show", help="显示基线与更新历史")
    p_up = base_sub.add_parser("update", help="上调基线指标（拒绝下调/空说明）")
    p_up.add_argument("--metric", required=True, choices=METRIC_KEYS)
    p_up.add_argument("--value", required=True, type=int)
    p_up.add_argument("--reason", required=True, help="必须写明『确认无回退』的证据")
    p_ret = base_sub.add_parser("retire", help="退役下调（架构级删除 sanctioned；双留痕强制）")
    p_ret.add_argument("metric", choices=sorted(METRIC_KEYS))
    p_ret.add_argument("value", type=int)
    p_ret.add_argument("--reason", required=True)
    p_ret.add_argument("--evidence", required=True)
    p_tol = base_sub.add_parser("tolerate", help="登记显式 TOLERATED 已知偏差（需 BUG 编号）")
    p_tol.add_argument("--gate", required=True)
    p_tol.add_argument("--item", required=True)
    p_tol.add_argument("--bug", required=True, help="BUG-xxx（AGENTS.md §6）")
    p_tol.add_argument("--reason", required=True)
    p_base.set_defaults(func=cmd_baseline)

    p_msg = sub.add_parser("commit-msg", help="commit-msg 钩子入口：证据门禁")
    p_msg.add_argument("msgfile", help="commit message 文件路径")
    p_msg.set_defaults(func=cmd_commit_msg)
    return parser


def parser_command_names() -> set[str]:
    """CLI 实际注册的子命令面（从 argparse 解析器提取，非第二份手写清单）。"""
    parser = build_parser()
    names: set[str] = set()
    for action in parser._actions:  # noqa: SLF001 —— 自检需要读取子命令面
        if isinstance(action, argparse._SubParsersAction):  # noqa: SLF001
            names.update(action.choices.keys())
    return names


def cmd_sync_anchors(args) -> int:
    """状态文件由 sanctioned CLI 写盘后，同步 SHA256SUMS 锚点（唯一实现：sync_state_anchors）。"""
    sync_state_anchors()
    print(f"ANCHORS: 已同步 {len(STATE_ANCHOR_FILES)} 个状态锚点 → data/status/baselines/SHA256SUMS")
    return 0


def main() -> int:
    args = build_parser().parse_args()
    return args.func(args)


if __name__ == "__main__":
    sys.exit(main())
