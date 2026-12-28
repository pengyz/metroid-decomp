"""表现层契约比较器（实现规格：docs/spec/presentation-contract.md §5.3、§7）。"""
from __future__ import annotations

from dataclasses import dataclass, field
from pathlib import Path
from typing import Any

from contract import schema

ROOT = schema.ROOT


@dataclass
class Outcome:
    """比较结果：status 为总体判定，result 为细分类别。

    `functional_result` 是场景显式声明 `frame_compare.phase_tolerance` 时的
    功能判定（未声明时与 strict `result` 相同）；顶层 `status/result` 始终严格。
    """

    scenario: str
    status: str
    result: str
    checks: list[dict[str, Any]] = field(default_factory=list)
    first_divergence: dict[str, Any] | None = None
    not_covered: list[dict[str, Any]] = field(default_factory=list)
    errors: list[str] = field(default_factory=list)
    functional_result: str = ""


def exit_code(result: str) -> int:
    """按规格 §7.1：match→0，diverge/not_covered→1，error→2。"""
    if result == "match":
        return 0
    if result == "error":
        return 2
    return 1


def _value_equal(a: object, b: object) -> bool:
    """JSON 标量按类型+值相等（bool 与 int 不等）。"""
    return type(a) is type(b) and a == b


def _data_equal(a: object, b: object) -> bool:
    return schema.canonical_json(a) == schema.canonical_json(b)


def _match_event_pairs_detail(
    oracle_pairs: list[tuple[int, dict]],
    impl_pairs: list[tuple[int, dict]],
    max_shift: int,
) -> tuple[bool, str | None, int | None]:
    """按出现次序一对一匹配两侧同类事件（规格 §5.3），并返回首个失败帧。

    长度不等 → event_mismatch；帧差超限 → phase_tolerance_exceeded；
    相对次序反转 → order_reversed；data 不等 → event_mismatch。
    """
    candidates: list[tuple[int, str]] = []
    n = min(len(oracle_pairs), len(impl_pairs))
    for idx in range(n):
        (of, od), (imf, idd) = oracle_pairs[idx], impl_pairs[idx]
        frame = min(int(of), int(imf))
        if abs(int(of) - int(imf)) > int(max_shift):
            candidates.append((frame, "phase_tolerance_exceeded"))
        if not _data_equal(od, idd):
            candidates.append((frame, "event_mismatch"))
    for k in range(n):
        for kp in range(k + 1, n):
            so = int(oracle_pairs[k][0]) - int(oracle_pairs[kp][0])
            si = int(impl_pairs[k][0]) - int(impl_pairs[kp][0])
            if so * si < 0:
                frames = (
                    int(oracle_pairs[k][0]),
                    int(oracle_pairs[kp][0]),
                    int(impl_pairs[k][0]),
                    int(impl_pairs[kp][0]),
                )
                candidates.append((min(frames), "order_reversed"))
    if len(oracle_pairs) != len(impl_pairs):
        extra = oracle_pairs[n] if n < len(oracle_pairs) else impl_pairs[n]
        candidates.append((int(extra[0]), "event_mismatch"))
    if candidates:
        first_frame = min(frame for frame, _ in candidates)
        cats = {cat for frame, cat in candidates if frame == first_frame}
        for pref in ("event_mismatch", "phase_tolerance_exceeded", "order_reversed"):
            if pref in cats:
                return False, pref, first_frame
    return True, None, None


def _match_event_pairs(
    oracle_pairs: list[tuple[int, dict]],
    impl_pairs: list[tuple[int, dict]],
    max_shift: int,
) -> tuple[bool, str | None]:
    """兼容包装：只返回 (ok, reason)。"""
    ok, reason, _ = _match_event_pairs_detail(oracle_pairs, impl_pairs, max_shift)
    return ok, reason


def _strict_event_failure_frame(
    oracle_pairs: list[tuple[int, dict]], impl_pairs: list[tuple[int, dict]]
) -> int:
    """严格事件比对中首个不一致事件的帧号（两侧都无则 0）。"""
    for idx in range(max(len(oracle_pairs), len(impl_pairs))):
        if idx >= len(oracle_pairs) or idx >= len(impl_pairs):
            extra = impl_pairs[idx] if idx < len(impl_pairs) else oracle_pairs[idx]
            return int(extra[0])
        (of, od), (imf, idd) = oracle_pairs[idx], impl_pairs[idx]
        if int(of) != int(imf) or not _data_equal(od, idd):
            return min(int(of), int(imf))
    return 0


def _normalized_alignment(header: dict) -> dict:
    align = header.get("alignment")
    if not isinstance(align, dict):
        return {"pre_roll_frames": 0}
    return {"pre_roll_frames": align.get("pre_roll_frames", 0)}


def _cross_header_mismatches(oracle_header: dict, impl_header: dict) -> list[str]:
    mismatches: list[str] = []
    for key in ("scenario", "profile", "frames", "mapping_version"):
        if oracle_header.get(key) != impl_header.get(key):
            mismatches.append(key)
    if schema.canonical_json(oracle_header.get("input")) != schema.canonical_json(
        impl_header.get("input")
    ):
        mismatches.append("input")
    if _normalized_alignment(oracle_header) != _normalized_alignment(impl_header):
        mismatches.append("alignment")
    return mismatches


def _frame_range_comparison(
    oracle_frames: list[dict],
    impl_frames: list[dict],
    obs_fields: list[str],
    frame_compare: dict[str, Any],
    not_covered: list[dict[str, Any]],
) -> tuple[dict[str, Any], list[dict[str, Any]]]:
    """逐帧字段比较（场景显式声明 `frame_compare`）。

    对 `from_frame..=to_frame` 的每个本地帧，用同一 `observe_fields` 比较两侧
    state（impl 侧取 `frame + shift`，shift 只用于显式登记的已知相位差）。
    缺失字段按检查点口径记 not_covered（每字段每侧一次）。返回 (check, divergences)。
    """
    fc_from = int(frame_compare.get("from_frame", 0))
    fc_to = int(frame_compare.get("to_frame", 0))
    shift = int(frame_compare.get("shift", 0))
    runs: list[dict[str, Any]] = []
    divergences: list[dict[str, Any]] = []
    missing: set[str] = set()
    for frame in range(fc_from, fc_to + 1):
        impl_frame = frame + shift
        if not (1 <= frame <= len(oracle_frames) and 1 <= impl_frame <= len(impl_frames)):
            continue
        o_state = oracle_frames[frame - 1].get("state", {})
        i_state = impl_frames[impl_frame - 1].get("state", {})
        bad: list[str] = []
        for fid in obs_fields:
            in_o = fid in o_state
            in_i = fid in i_state
            if not in_o or not in_i:
                if fid not in missing:
                    missing.add(fid)
                    if not any(
                        n.get("field") == fid and n.get("reason") == "missing_field"
                        for n in not_covered
                    ):
                        missing_sides = [
                            side
                            for side, present in (("oracle", in_o), ("impl", in_i))
                            if not present
                        ]
                        side_label = missing_sides[0] if len(missing_sides) == 1 else "both"
                        not_covered.append(
                            {
                                "side": side_label,
                                "field": fid,
                                "frame": frame,
                                "reason": "missing_field",
                            }
                        )
                continue
            if not _value_equal(o_state[fid], i_state[fid]):
                bad.append(fid)
        if bad:
            if runs and runs[-1]["to_frame"] == frame - 1:
                runs[-1]["to_frame"] = frame
                runs[-1]["fields"] = sorted(set(runs[-1]["fields"]) | set(bad))
            else:
                runs.append(
                    {"from_frame": frame, "to_frame": frame, "fields": sorted(bad)}
                )
            divergences.append(
                {
                    "frame": frame,
                    "category": "state_mismatch",
                    "field": bad[0],
                    "expected": o_state[bad[0]],
                    "actual": i_state[bad[0]],
                    "frame_compare": True,
                    "impl_frame": impl_frame,
                }
            )
    if runs:
        status = "diverge"
    elif missing:
        status = "not_covered"
    else:
        status = "match"
    check = {
        "kind": "frame_fields",
        "from_frame": fc_from,
        "to_frame": fc_to,
        "shift": shift,
        "frames": fc_to - fc_from + 1,
        "status": status,
        "runs": runs[:20],
        "run_count": len(runs),
    }
    phase = frame_compare.get("phase_tolerance")
    if isinstance(phase, dict):
        check["functional"] = _functional_frame_comparison(
            oracle_frames, impl_frames, obs_fields, frame_compare
        )
    return check, divergences


def _phase_offset_order(frames_tol: int) -> list[int]:
    """候选统一 offset：|k| 小的优先，同 |k| 时较小 k 优先。"""
    return sorted(range(-frames_tol, frames_tol + 1), key=lambda k: (abs(k), k))


def _functional_frame_comparison(
    oracle_frames: list[dict],
    impl_frames: list[dict],
    obs_fields: list[str],
    frame_compare: dict[str, Any],
) -> dict[str, Any]:
    """phase_tolerance 下的 frame_compare 功能判定（规格 §7.1）。

    - 未声明字段：与 strict 同口径（impl 帧 `frame + shift`，offset=0）；
    - 声明字段：共用全窗统一整数 offset k ∈ [-frames, +frames]，跨字段跨帧
      统一（不得逐字段各选 k、不得同字段逐帧换 k）；
    - 缺失字段按 not_covered 处理，与 strict 同 precedence。
    """
    phase = frame_compare.get("phase_tolerance") or {}
    declared = [f for f in (phase.get("fields") or []) if isinstance(f, str)]
    frames_tol = int(phase.get("frames", 0))
    declared_set = set(declared)
    undeclared = [f for f in obs_fields if f not in declared_set]
    fc_from = int(frame_compare.get("from_frame", 0))
    fc_to = int(frame_compare.get("to_frame", 0))
    shift = int(frame_compare.get("shift", 0))
    frames = list(range(fc_from, fc_to + 1))
    offset_order = _phase_offset_order(frames_tol)

    missing: set[str] = set()
    undeclared_bad: set[str] = set()
    for frame in frames:
        impl_frame = frame + shift
        if not (1 <= frame <= len(oracle_frames) and 1 <= impl_frame <= len(impl_frames)):
            continue
        o_state = oracle_frames[frame - 1].get("state", {})
        i_state = impl_frames[impl_frame - 1].get("state", {})
        for fid in undeclared:
            if fid not in o_state or fid not in i_state:
                missing.add(fid)
            elif not _value_equal(o_state[fid], i_state[fid]):
                undeclared_bad.add(fid)

    fields_out: dict[str, dict[str, str]] = {}
    declared_bad = False
    for fid in declared:
        field_missing = False
        field_ok = False
        for k in offset_order:
            ok = True
            present = False
            for frame in frames:
                impl_frame = frame + shift + k
                if not (
                    1 <= frame <= len(oracle_frames) and 1 <= impl_frame <= len(impl_frames)
                ):
                    ok = False
                    break
                o_state = oracle_frames[frame - 1].get("state", {})
                i_state = impl_frames[impl_frame - 1].get("state", {})
                if fid not in o_state or fid not in i_state:
                    field_missing = True
                    continue
                present = True
                if not _value_equal(o_state[fid], i_state[fid]):
                    ok = False
                    break
            if ok and present:
                field_ok = True
                break
        if field_missing:
            missing.add(fid)
            fields_out[fid] = {"status": "not_covered"}
        elif field_ok:
            fields_out[fid] = {"status": "match"}
        else:
            fields_out[fid] = {"status": "diverge"}
            declared_bad = True

    # 统一 k：所有声明字段都必须在该 k 下匹配（缺失字段跳过，按 not_covered 处理）。
    chosen_k: int | None = None
    for k in offset_order:
        ok = True
        for frame in frames:
            impl_frame = frame + shift + k
            if not (1 <= frame <= len(oracle_frames) and 1 <= impl_frame <= len(impl_frames)):
                ok = False
                break
            o_state = oracle_frames[frame - 1].get("state", {})
            i_state = impl_frames[impl_frame - 1].get("state", {})
            for fid in declared:
                if fid not in o_state or fid not in i_state:
                    continue
                if not _value_equal(o_state[fid], i_state[fid]):
                    ok = False
                    break
            if not ok:
                break
        if ok:
            chosen_k = k
            break

    if undeclared_bad or declared_bad or chosen_k is None:
        status = "diverge"
    elif missing:
        status = "not_covered"
    else:
        status = "match"
    return {
        "status": status,
        "frames": len(frames),
        "offset": chosen_k,
        "undeclared_offset": 0,
        "fields": fields_out,
    }


def _functional_outcome_result(
    scenario: dict[str, Any],
    checks: list[dict[str, Any]],
    divergences: list[dict[str, Any]],
    not_covered: list[dict[str, Any]],
    strict_result: str,
) -> str:
    """场景级 functional_result：无声明时等于 strict；有声明时放宽只作用于
    frame_compare 的声明字段，其余（检查点/事件/未声明字段）仍严格。"""
    if strict_result == "error":
        return "error"
    frame_compare = scenario.get("frame_compare")
    phase = frame_compare.get("phase_tolerance") if isinstance(frame_compare, dict) else None
    if not isinstance(phase, dict):
        return strict_result
    other_divergences = [d for d in divergences if not d.get("frame_compare")]
    fc_func_status = None
    for check in checks:
        if check.get("kind") == "frame_fields" and isinstance(check.get("functional"), dict):
            fc_func_status = check["functional"].get("status")
    if other_divergences or fc_func_status == "diverge" or fc_func_status is None:
        return "diverge"
    if not_covered or fc_func_status == "not_covered":
        return "not_covered"
    return "match"


def _collect_events(frames: list[dict], event_type: str) -> list[tuple[int, dict]]:
    pairs: list[tuple[int, dict]] = []
    for fr in frames:
        events = fr.get("events")
        if not isinstance(events, list):
            continue
        for ev in events:
            if isinstance(ev, dict) and ev.get("type") == event_type:
                pairs.append((int(fr.get("frame")), ev.get("data", {})))
    return pairs


def _window_of(frame: int, windows: list[dict]) -> dict | None:
    for w in windows:
        seg = w.get("segment", {})
        if seg.get("from_frame", 0) <= frame <= seg.get("to_frame", -1):
            return w
    return None


def _events_summary(pairs: list[tuple[int, dict]]) -> dict:
    return {
        "frames": [int(f) for f, _ in pairs],
        "data": [d for _, d in pairs],
    }


def compare_streams(
    oracle_header: dict,
    oracle_frames: list[dict],
    impl_header: dict,
    impl_frames: list[dict],
    scenario: dict,
    obs: dict,
    tolerances: dict,
    *,
    repo_root: Path = ROOT,
) -> Outcome:
    """比较两条规范观测流：字段（检查点全等）+ 事件（逐类型，lag_window 容差）。"""
    sid = scenario.get("id", "?")
    obs_fields = [f for f in (scenario.get("observe_fields") or []) if isinstance(f, str)]
    obs_events = [e for e in (scenario.get("observe_events") or []) if isinstance(e, str)]

    errors: list[str] = []
    for side, header, frames in (
        ("oracle", oracle_header, oracle_frames),
        ("impl", impl_header, impl_frames),
    ):
        for err in schema.validate_stream(
            header,
            frames,
            scenario,
            obs,
            obs_fields=obs_fields,
            obs_events=obs_events,
            repo_root=repo_root,
        ):
            errors.append(f"{side}: {err}")
    if errors:
        return Outcome(
            scenario=sid,
            status="error",
            result="error",
            first_divergence={
                "frame": 0,
                "category": "adapter_error",
                "expected": None,
                "actual": None,
            },
            errors=errors,
            functional_result="error",
        )

    cross = _cross_header_mismatches(oracle_header, impl_header)
    if cross:
        return Outcome(
            scenario=sid,
            status="error",
            result="error",
            first_divergence={
                "frame": 0,
                "category": "header_mismatch",
                "expected": None,
                "actual": ",".join(cross),
            },
            errors=[f"两侧 header 不一致: {','.join(cross)}"],
            functional_result="error",
        )

    checks: list[dict[str, Any]] = []
    not_covered: list[dict[str, Any]] = []
    divergences: list[dict[str, Any]] = []

    # 检查点字段比较（忽略 state 中未声明字段）。
    for cp in sorted(scenario.get("checkpoints") or []):
        if not (1 <= cp <= len(oracle_frames) and 1 <= cp <= len(impl_frames)):
            continue
        o_state = oracle_frames[cp - 1].get("state", {})
        i_state = impl_frames[cp - 1].get("state", {})
        for fid in obs_fields:
            in_o = fid in o_state
            in_i = fid in i_state
            if not in_o or not in_i:
                missing = [
                    side
                    for side, present in (("oracle", in_o), ("impl", in_i))
                    if not present
                ]
                side_label = missing[0] if len(missing) == 1 else "both"
                not_covered.append(
                    {
                        "side": side_label,
                        "field": fid,
                        "frame": cp,
                        "reason": "missing_field",
                    }
                )
                checks.append(
                    {
                        "kind": "field",
                        "frame": cp,
                        "field": fid,
                        "status": "not_covered",
                        "missing_sides": missing,
                    }
                )
                continue
            ov = o_state[fid]
            iv = i_state[fid]
            if _value_equal(ov, iv):
                checks.append(
                    {
                        "kind": "field",
                        "frame": cp,
                        "field": fid,
                        "status": "match",
                    }
                )
            else:
                divergences.append(
                    {
                        "frame": cp,
                        "category": "state_mismatch",
                        "field": fid,
                        "expected": ov,
                        "actual": iv,
                    }
                )
                checks.append(
                    {
                        "kind": "field",
                        "frame": cp,
                        "field": fid,
                        "status": "diverge",
                    }
                )

    # 逐帧字段比较（场景显式开启 frame_compare；与检查点字段同口径）。
    frame_compare = scenario.get("frame_compare")
    if isinstance(frame_compare, dict):
        check, fc_divergences = _frame_range_comparison(
            oracle_frames, impl_frames, obs_fields, frame_compare, not_covered
        )
        checks.append(check)
        divergences.extend(fc_divergences)

    # 事件比较（逐类型；容差窗口仅按 events 列出的类型生效）。
    tol_entries = tolerances.get("tolerances") if isinstance(tolerances, dict) else []
    tol_by_id = {t.get("id"): t for t in (tol_entries or []) if isinstance(t, dict)}
    sc_tols = [
        tol_by_id[tid]
        for tid in (scenario.get("tolerance_ids") or [])
        if tid in tol_by_id and isinstance(tol_by_id[tid], dict)
    ]

    for etype in obs_events:
        o_pairs = _collect_events(oracle_frames, etype)
        i_pairs = _collect_events(impl_frames, etype)
        if not o_pairs or not i_pairs:
            missing = []
            if not o_pairs:
                missing.append("oracle")
            if not i_pairs:
                missing.append("impl")
            side_label = missing[0] if len(missing) == 1 else "both"
            not_covered.append(
                {
                    "side": side_label,
                    "event": etype,
                    "reason": "missing_event",
                }
            )
            checks.append(
                {
                    "kind": "event",
                    "event": etype,
                    "status": "not_covered",
                    "missing_sides": missing,
                }
            )
            continue

        windows = [w for w in sc_tols if etype in (w.get("events") or [])]
        windows.sort(key=lambda w: w["segment"]["from_frame"])

        strict_o: list[tuple[int, dict]] = []
        strict_i: list[tuple[int, dict]] = []
        for f, d in o_pairs:
            if _window_of(f, windows) is None:
                strict_o.append((f, d))
        for f, d in i_pairs:
            if _window_of(f, windows) is None:
                strict_i.append((f, d))

        event_ok = True
        strict_ok = len(strict_o) == len(strict_i) and all(
            _value_equal(oa[0], ia[0]) and _data_equal(oa[1], ia[1])
            for oa, ia in zip(strict_o, strict_i)
        )
        if not strict_ok:
            event_ok = False
            first_frame = _strict_event_failure_frame(strict_o, strict_i)
            divergences.append(
                {
                    "frame": first_frame,
                    "category": "event_mismatch",
                    "event": etype,
                    "expected": _events_summary(strict_o),
                    "actual": _events_summary(strict_i),
                }
            )

        for w in windows:
            seg = w["segment"]
            w_o = [
                (f, d)
                for f, d in o_pairs
                if seg["from_frame"] <= f <= seg["to_frame"]
            ]
            w_i = [
                (f, d)
                for f, d in i_pairs
                if seg["from_frame"] <= f <= seg["to_frame"]
            ]
            ok, reason, fail_frame = _match_event_pairs_detail(
                w_o, w_i, w.get("max_shift_frames", 0)
            )
            if not ok:
                event_ok = False
                category = (
                    "phase_tolerance_exceeded"
                    if reason == "phase_tolerance_exceeded"
                    else "event_mismatch"
                )
                first_frame = fail_frame if fail_frame is not None else (
                    w_o[0][0] if w_o else (w_i[0][0] if w_i else seg["from_frame"])
                )
                divergences.append(
                    {
                        "frame": first_frame,
                        "category": category,
                        "event": etype,
                        "tolerance": w.get("id"),
                        "reason": reason,
                        "expected": _events_summary(w_o),
                        "actual": _events_summary(w_i),
                    }
                )

        checks.append(
            {
                "kind": "event",
                "event": etype,
                "status": "match" if event_ok else "diverge",
                "windows": [w.get("id") for w in windows],
            }
        )

    if divergences:
        strict_result = "diverge"
    elif not_covered:
        strict_result = "not_covered"
    else:
        strict_result = "match"
    functional_result = _functional_outcome_result(
        scenario, checks, divergences, not_covered, strict_result
    )
    if strict_result == "diverge":
        first = min(divergences, key=lambda d: d.get("frame", 0))
        return Outcome(
            scenario=sid,
            status="fail",
            result="diverge",
            checks=checks,
            first_divergence=first,
            not_covered=not_covered,
            functional_result=functional_result,
        )
    if strict_result == "not_covered":
        return Outcome(
            scenario=sid,
            status="fail",
            result="not_covered",
            checks=checks,
            not_covered=not_covered,
            functional_result=functional_result,
        )
    return Outcome(
        scenario=sid,
        status="pass",
        result="match",
        checks=checks,
        functional_result=functional_result,
    )
