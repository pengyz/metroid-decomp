#!/usr/bin/env python3
"""TAS M1：inputlog → 双侧逐帧报告（emu 腿默认 FCEUX；--emu mesen 显式交叉校验 + Rust 腿）。

只出报告、不做判定：判等粒度（整片/断点帧/关卡出口）留在工具外，由调用方按报告里的
`first_divergence` 与逐帧表自行裁定。

用法（详见 docs/design/tas-replay-pipeline.md）：

    python3 tools/tas_replay_diff.py replay \
        --inputlog movies/eien86-6725M.inputlog --frames 1200 \
        --out analysis/tas-m1/eien86-1200

自测（不启 emu）：

    python3 tools/tas_replay_diff.py selftest
"""
from __future__ import annotations

import argparse
import hashlib
import json
import os
import re
import shutil
import subprocess
import time
import sys
from datetime import datetime, timezone
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT / "tools"))
sys.path.insert(0, str(ROOT / "tools" / "movie_ref"))


class ReplayError(RuntimeError):
    """fail-loud：缺帧/超时/rc 非 0/字段缺失一律抛，调用方按 rc=2 退出。"""


# #470：声明式相位配置档。允许吸收的「非逻辑」相位类别；逻辑相位（#463 判定的 0 项）
# 永不被吸收——出现在 profile 里直接拒跑。
PHASE_CATEGORIES = ("boot_prefix", "room_load", "lag_compensation", "capture_phase",
                    "crawler_move_gate_phase", "post_crawler_clamp_phase",
                    "crawler_vertical_beat_phase")
LOGICAL_PHASE_CATEGORIES = ("logical_phase",)
PROFILE_DIR = ROOT / "tools" / "phase_profiles"


class ProfileError(ValueError):
    """配置档非法：未知类别/逻辑相位/缺字段，一律拒跑，不做默认猜测。"""


def load_phase_profile(name_or_path: str) -> dict:
    p = Path(name_or_path)
    if not p.is_file():
        p = PROFILE_DIR / f"{name_or_path}.json"
    if not p.is_file():
        raise ProfileError(f"找不到相位配置档 {name_or_path!r}（查 {PROFILE_DIR}）")
    try:
        data = json.loads(p.read_text(encoding="utf-8"))
    except Exception as exc:  # noqa: BLE001
        raise ProfileError(f"相位配置档不是合法 JSON：{exc}") from exc
    if not isinstance(data, dict) or not isinstance(data.get("rules"), list) or not data["rules"]:
        raise ProfileError("相位配置档必须是对象且含非空 rules 数组")
    seen = set()
    for i, rule in enumerate(data["rules"]):
        cat = rule.get("category")
        if cat in LOGICAL_PHASE_CATEGORIES:
            raise ProfileError(f"rules[{i}] 是逻辑相位 {cat!r}——逻辑相位永不被吸收（#463 判定）")
        if cat not in PHASE_CATEGORIES:
            raise ProfileError(f"rules[{i}] 未知类别 {cat!r}（允许 {PHASE_CATEGORIES}）")
        if not isinstance(rule.get("evidence"), str) or not rule["evidence"].strip():
            raise ProfileError(f"rules[{i}] 缺可证伪依据 evidence")
        win = rule.get("window")
        if not isinstance(win, dict):
            raise ProfileError(f"rules[{i}] 缺 window（start/end）")
        a, b = win.get("start"), win.get("end")
        if not isinstance(a, int) or not isinstance(b, int) or a < 1 or b < a:
            raise ProfileError(f"rules[{i}] window 非法：{win!r}")
        if rule.get("type") == "predicate":
            slots = rule.get("slots")
            if (not isinstance(slots, list) or not slots or len(slots) > 16
                    or not all(isinstance(s, int) and 0 <= s < 16 for s in slots)):
                raise ProfileError(f"rules[{i}] predicate.slots 非法：{slots!r}")
            off = rule.get("field_offset")
            if not isinstance(off, int) or not 0 <= off < 16:
                raise ProfileError(f"rules[{i}] predicate.field_offset 非法：{off!r}")
            md = rule.get("max_delta")
            if not isinstance(md, int) or not 1 <= md <= 2:
                raise ProfileError(f"rules[{i}] predicate.max_delta 只允许 1..2（#475 裁定）：{md!r}")
            xlim = rule.get("x_limit")
            if not isinstance(xlim, int) or not 1 <= xlim <= 0xFF:
                raise ProfileError(f"rules[{i}] predicate.x_limit 非法：{xlim!r}")
            if rule.get("require_convergence") is False:
                raise ProfileError(f"rules[{i}] predicate 必须带收敛证据（require_convergence 不得为 false）")
        if rule.get("type") == "clamp_tail":
            anc = rule.get("anchor")
            if not isinstance(anc, dict) or not isinstance(anc.get("slot"), int) \
                    or not 0 <= anc["slot"] < 16 or not isinstance(anc.get("value"), int):
                raise ProfileError(f"rules[{i}] clamp_tail.anchor 非法：{anc!r}")
            mf = rule.get("max_frames", 16)
            if not isinstance(mf, int) or not 2 <= mf <= 64:
                raise ProfileError(f"rules[{i}] clamp_tail.max_frames 非法：{mf!r}")
        if rule.get("type") == "beat":
            slots = rule.get("slots")
            if (not isinstance(slots, list) or not slots
                    or not all(isinstance(s, int) and 0 <= s < 16 for s in slots)):
                raise ProfileError(f"rules[{i}] beat.slots 非法：{slots!r}")
            length = rule.get("beat_len", 8)
            if not isinstance(length, int) or not 2 <= length <= 16:
                raise ProfileError(f"rules[{i}] beat.beat_len 非法：{length!r}")
            md = rule.get("max_delta", 1)
            if not isinstance(md, int) or not 1 <= md <= 2:
                raise ProfileError(f"rules[{i}] beat.max_delta 只允许 1..2：{md!r}")
        if cat in seen:
            raise ProfileError(f"类别 {cat!r} 重复声明")
        seen.add(cat)
        exp = rule.get("expected_absorbed")
        if exp is not None and (not isinstance(exp, int) or exp < 0):
            raise ProfileError(f"rules[{i}] expected_absorbed 非法")
    return {"name": data.get("name") or p.stem, "description": data.get("description") or "",
            "path": str(p), "rules": data["rules"]}


def _predicate_absorb(rule: dict, row: dict, emu: dict, rust: dict) -> bool:
    """#475 predicate 类别的逐帧判定：只针对规则声明的槽位字段做相位吸收。

    - 差异地址必须全部落在 `0x0400 + 16*slot + field_offset`；
    - 每槽 |dx| ≤ max_delta 且两侧值 < x_limit；
    - Rust 侧该槽 EnsExtra.type/status 必须等于声明值（emu 侧不采集，见 findings 局限）；
    - 必须存在收敛证据：窗口内更晚的某一帧，两腿在这些槽位上**全部相等**。
    """
    slots = rule["slots"]
    off = rule["field_offset"]
    md = rule.get("max_delta", 2)
    xlim = rule.get("x_limit", 200)
    f = row["frame"]
    diffs = row.get("_bytes") or []
    if not diffs:
        return False
    allowed = {0x400 + 16 * s + off for s in slots}
    hit_slots = set()
    for addr, eb, rb in diffs:
        if addr not in allowed:
            return False
        if abs(eb - rb) > md or eb >= xlim or rb >= xlim:
            return False
        hit_slots.add((addr - 0x400 - off) // 16)
    ex = (rust.get(f) or {}).get("extras")
    if not ex:
        return False
    tv, sv = rule.get("type_value"), rule.get("status_value")
    for s in hit_slots:
        base = 16 * s
        if len(ex) < base + 16:
            return False
        if tv is not None and ex[base + 0x0E] != tv:
            return False
        if sv is not None and ex[base + 0] != sv:
            return False
    # 收敛证据：窗口内更晚帧这些槽位全部相等（不是「永不相等」的漂移）。
    for g in range(f + 1, rule["window"]["end"] + 1):
        e2, r2 = emu.get(g), rust.get(g)
        if not e2 or not r2 or "extras" not in r2:
            continue
        ok = True
        for s in slots:
            addr = 0x400 + 16 * s + off
            ei = addr - 0x400
            if e2["range"][ei] != r2["range"][ei]:
                ok = False
                break
        if ok:
            return True
    return False


def _page_equal(emu: dict, rust: dict, f: int) -> bool:
    e, r = emu.get(f), rust.get(f)
    return bool(e and r and e["range"] == r["range"])


def _entry(rule: dict, row: dict, profile_name: str, reason: str, basis: str) -> dict:
    fields = [{"field": f"${addr:04X}", "emu": eb, "rust": rb}
              for addr, eb, rb in row.get("_bytes", [])]
    return {"frame": row["frame"], "diff_bytes": row.get("diff_bytes", 0),
            "fields": fields, "category": rule["category"],
            "reason": reason, "basis": basis}


def _crawler_ok(rule: dict, rust: dict, f: int) -> bool:
    ex = (rust.get(f) or {}).get("extras")
    if not ex:
        return False
    tv, sv = rule.get("type_value"), rule.get("status_value")
    for s in rule["slots"]:
        base = 16 * s
        if len(ex) < base + 16:
            return False
        if tv is not None and ex[base + 0x0E] != tv:
            return False
        if sv is not None and ex[base] != sv:
            return False
    return True


def _beat_ok(rule: dict, rows: dict, rust: dict, start: int) -> bool:
    length = rule.get("beat_len", 8)
    endf = start + length - 1
    row_end = rows.get(endf)
    if row_end is None or not row_end["equal"]:
        return False
    allowed = set()
    for s in rule["slots"]:
        for off in rule.get("field_offsets", [0, 1]):
            allowed.add(0x400 + 16 * s + off)
    md = rule.get("max_delta", 1)
    if not _crawler_ok(rule, rust, start):
        return False
    for g in range(start, endf):
        row = rows.get(g)
        if row is None:
            return False
        for addr, eb, rb in row.get("_bytes", []):
            if addr not in allowed or abs(eb - rb) > md:
                return False
    return True


def _profile_absorb(per: list, profile: dict,
                    emu: dict[int, dict[str, bytes]],
                    rust: dict[int, dict[str, bytes]]) -> tuple[list, set]:
    absorb, absorbed = [], set()
    rows = {row["frame"]: row for row in per}
    cursor = 1
    for rule in profile["rules"]:
        a, b = rule["window"]["start"], rule["window"]["end"]
        typ = rule.get("type")
        if typ == "clamp_tail":
            start = max(a, cursor)
            stop = None
            for f in range(start, b + 1):
                if _page_equal(emu, rust, f):
                    stop = f
                    break
            if stop is None or stop - start > rule.get("max_frames", 16):
                cursor = start
                continue
            anchor = rule["anchor"]
            slot, off, val = anchor["slot"], anchor.get("field_offset", 0), anchor["value"]
            found = False
            for g in range(start, stop):
                rr = rust.get(g)
                idx = 0x400 + 16 * slot + off - 0x400
                if rr and len(rr["range"]) > idx and rr["range"][idx] == val:
                    found = True
                    break
            if not found:
                cursor = start
                continue
            for g in range(start, stop):
                row = rows.get(g)
                if row is not None and not row["equal"]:
                    absorb.append(_entry(rule, row, profile["name"],
                                         f"profile {profile['name']}：{rule['category']} clamp 尾迹",
                                         f"{rule['evidence']}；锚 slot{slot} field+{off}={val}，"
                                         f"整页于 f{stop} 重新相等（吸收 [{start},{stop})）"))
                    absorbed.add(g)
            cursor = stop + 1
            continue
        if typ == "beat":
            start = max(a, cursor)
            f = start
            length = rule.get("beat_len", 8)
            while f <= b:
                row = rows.get(f)
                if row is None or row["equal"]:
                    f += 1
                    continue
                if not _beat_ok(rule, rows, rust, f):
                    break
                for g in range(f, f + length - 1):
                    r2 = rows.get(g)
                    if r2 is not None and not r2["equal"]:
                        absorb.append(_entry(rule, r2, profile["name"],
                                             f"profile {profile['name']}：{rule['category']} 垂直步进拍",
                                             f"{rule['evidence']}；拍 [{f},{f + length - 1}]，"
                                             f"拍末 f{f + length - 1} 整页相等"))
                        absorbed.add(g)
                f += length
            cursor = f
            continue
        for row in per:
            f = row["frame"]
            if row["equal"] or f < a or f > b:
                continue
            if typ == "predicate":
                if not _predicate_absorb(rule, row, emu, rust):
                    continue
                absorb.append(_entry(rule, row, profile["name"],
                                     f"profile {profile['name']}：{rule['category']} 逐帧谓词",
                                     f"{rule['evidence']}；谓词槽 {rule['slots']} 字段 +{rule['field_offset']} "
                                     f"max_delta={rule.get('max_delta', 2)} x_limit={rule.get('x_limit', 200)}"))
                absorbed.add(f)
                continue
            absorb.append(_entry(rule, row, profile["name"],
                                 f"profile {profile['name']}：{rule['category']} 相位",
                                 f"{rule['evidence']}；吸收窗 [{a},{b}]"))
            absorbed.add(f)
    return absorb, absorbed


def sha256_bytes(b: bytes) -> str:
    return hashlib.sha256(b).hexdigest()


def sha256_file(p: Path) -> str:
    return sha256_bytes(p.read_bytes())


def parse_range(spec: str) -> tuple[int, int]:
    m = re.fullmatch(r"([0-9A-Fa-f]{4})-([0-9A-Fa-f]{4})", spec.strip())
    if not m:
        raise ReplayError(f"--range 需形如 0400-04FF，收到 {spec!r}")
    lo, hi = int(m.group(1), 16), int(m.group(2), 16)
    if hi < lo:
        raise ReplayError(f"--range 起止颠倒: {spec}")
    return lo, hi


def build_scenarios(inputlog: Path, frames: int, name: str, out_dir: Path,
                    rng: tuple[int, int], tag: str,
                    captures: list[str]) -> tuple[Path, Path]:
    """两条腿各自的调度面（**同源**：都来自 movie_sched 的同一 inputlog 展开）。

    - emu 腿：`--format mesen2`（场景内带 `inputlog`，由 scenario_run 展开）+ watch 观察面；
    - rust 腿：`--format sched`（展开成逐帧 `joy` 行——rust parser 不认 `inputlog` 指令）。
    """
    lo, hi = rng
    out_dir.mkdir(parents=True, exist_ok=True)
    mesen = out_dir / "scenario-mesen.txt"
    sched = out_dir / "scenario-rust.sched"
    for fmt, dest in (("mesen2", mesen), ("sched", sched)):
        cmd = [sys.executable, str(ROOT / "tools" / "movie_ref" / "movie_sched.py"),
               "--inputlog", str(inputlog), "--frames", str(frames), "--format", fmt,
               "--name", name]
        for c in captures:
            cmd += ["--capture", c]
        cmd += ["--out", str(dest)]
        r = subprocess.run(cmd, cwd=ROOT, capture_output=True, text=True,
                           encoding="utf-8", errors="replace")
        if r.returncode != 0:
            raise ReplayError(f"movie_sched({fmt}) 失败 rc={r.returncode}: {r.stderr[-800:]}")
        if not dest.exists():
            raise ReplayError(f"movie_sched({fmt}) 未产出: {dest}")
    extra = f"watch_range {lo:04X}-{hi:04X} {tag}\nwatch 0014 Joy1Status\n"
    text = mesen.read_text(encoding="utf-8")
    if not text.endswith("\n"):
        text += "\n"
    mesen.write_text(text + extra, encoding="utf-8")
    return mesen, sched


def run_emu(scen: Path, timeout: float, traces: Path, shots: Path,
            expect: Path | None = None, lag_policy: str | None = None) -> None:
    """跑 emu 腿。产物一律落 `--out`（`GUNNAC_TRACES`/`GUNNAC_SHOTS` 覆盖），
    不往仓库的 `analysis/traces`、`shots/` 写——卡面边界要求不碰 shots/。"""
    traces.mkdir(parents=True, exist_ok=True)
    shots.mkdir(parents=True, exist_ok=True)
    env = dict(os.environ, GUNNAC_TRACES=str(traces), GUNNAC_SHOTS=str(shots))
    cmd = [sys.executable, str(ROOT / "tools" / "scenario_run.py"), "run", str(scen),
           "--timeout", str(timeout), "--emu", "mesen"]
    if lag_policy:
        cmd += ["--lag-policy", lag_policy]
    r = subprocess.run(cmd, cwd=ROOT, env=env, capture_output=True, text=True,
                       encoding="utf-8", errors="replace")
    if r.returncode != 0:
        raise ReplayError(f"emu 腿 rc={r.returncode}\nstdout:{r.stdout[-800:]}\nstderr:{r.stderr[-800:]}")
    # scenario_run 在串行锁被占等情况下可能「打一行错、退出码 0」，不校验产物就会
    # 变成上层一句没信息的「缺产物」。这里把它的输出带上，锁冲突才能被重试逻辑识别。
    if expect is not None and not expect.exists():
        raise ReplayError(f"emu 腿没产出 {expect.name}\nstdout:{r.stdout[-800:]}\nstderr:{r.stderr[-800:]}")


def run_emu_fceux(inputlog: Path, frames: int, out_dir: Path, movie: Path | None) -> Path:
    """FCEUX 腿（#322 默认腿）：用配套 .fm2 跑 FCEUX capture，落 frames.jsonl。

    FCEUX 是唯一能跑通 TAS 到结局的仿真腿；捕获的 `$0400-$04FF`（ens）与 `$0014`
    正是 compare() 要的两面。显式 `--emu mesen` 才走 scenario_run（Mesen2）。
    """
    mv = Path(movie) if movie else inputlog.with_suffix(".fm2")
    if not mv.is_absolute():
        mv = ROOT / mv
    if not mv.is_file():
        raise ReplayError(f"FCEUX 腿缺影片文件: {mv}（--movie 指定，或与 inputlog 同名的 .fm2）")
    out_dir.mkdir(parents=True, exist_ok=True)
    cmd = [sys.executable, str(ROOT / "tools" / "fceux_oracle.py"), "capture",
           "--movie", str(mv), "--frames", str(frames), "--out", str(out_dir)]
    r = subprocess.run(cmd, cwd=ROOT, capture_output=True, text=True,
                       encoding="utf-8", errors="replace")
    if r.returncode != 0:
        raise ReplayError(f"FCEUX 腿 rc={r.returncode}\nstdout:{r.stdout[-800:]}\nstderr:{r.stderr[-800:]}")
    jl = out_dir / "frames.jsonl"
    if not jl.is_file():
        raise ReplayError(f"FCEUX 腿没产出 frames.jsonl\nstdout:{r.stdout[-800:]}")
    print(f"[tas] FCEUX 腿完成: {jl}（{frames} 帧）")
    return jl


def verify_lag_oracle_sidecar(path: str, inputlog: Path) -> None:
    """#204：显式 `--lag-oracle <path>` 时先校验 sidecar 再交给 rust 腿。

    校验项（失败即 ReplayError，不静默跳过）：
    - 文件存在、JSON 里 `movie_sha256` 与 `trace_sha256` 是 64 位 hex；
    - `movie_sha256` 必须等于本次 inputlog 的 sha256（表属于哪条片子，必须对得上）；
    - `lag_frames` 为升序整数数组。
    """
    p = Path(path)
    if not p.is_absolute():
        p = ROOT / p
    if not p.exists():
        raise ReplayError(f"--lag-oracle 表文件不存在: {p}")
    try:
        obj = json.loads(p.read_text(encoding="utf-8"))
    except Exception as exc:  # noqa: BLE001 — 统一转成 ReplayError
        raise ReplayError(f"--lag-oracle 表不是合法 JSON: {p}（{exc}）")
    if not isinstance(obj, dict):
        raise ReplayError(f"--lag-oracle 表顶层必须是对象: {p}")
    for key in ("movie_sha256", "trace_sha256"):
        v = obj.get(key)
        if not isinstance(v, str) or len(v) != 64 or any(c not in "0123456789abcdef" for c in v):
            raise ReplayError(f"--lag-oracle 表字段 {key} 不是 64 位小写 hex: {p}")
    actual = sha256_file(inputlog)
    if obj["movie_sha256"] != actual:
        raise ReplayError(
            f"--lag-oracle 表的 movie_sha256 与 inputlog 不符：表 {obj['movie_sha256']}，"
            f"实际 {actual}（{inputlog}）")
    frames = obj.get("lag_frames")
    if not isinstance(frames, list) or not frames:
        raise ReplayError(f"--lag-oracle 表字段 lag_frames 必须是非空数组: {p}")
    if any((not isinstance(f, int)) or isinstance(f, bool) or f < 1 for f in frames):
        raise ReplayError(f"--lag-oracle 表 lag_frames 必须全是正整数: {p}")
    if frames != sorted(set(frames)):
        raise ReplayError(f"--lag-oracle 表 lag_frames 必须严格升序且无重复: {p}")


def run_rust(scen: Path, out_dir: Path, state_out: Path,
             lag_oracle: str | None = None,
             state_span_ticks: bool = False,
             room_draw_mode: str | None = None) -> None:
    """rust 腿。

    `lag_oracle` 为 None 时命令行与 #204 之前逐字节一致（默认零注入）；
    显式传 `--lag-oracle <path>` 时才把该参数转发给 `rust_screenshot`。
    """
    out_dir.mkdir(parents=True, exist_ok=True)
    cmd = ["cargo", "run", "-q", "-p", "game-oracle", "--bin", "rust_screenshot", "--",
           "--schedule", str(scen), "--out", str(out_dir), "--state-out", str(state_out)]
    if lag_oracle is not None:
        cmd += ["--lag-oracle", lag_oracle]
    if state_span_ticks:  # #482：span tick 状态行（显式开关，默认字节不变）
        cmd += ["--state-span-ticks"]
    if room_draw_mode is not None:  # #516：DrawRoom off/rom（显式开关；不传=命令行逐字节不变）
        cmd += ["--room-draw-mode", room_draw_mode]
    r = subprocess.run(cmd, cwd=ROOT, capture_output=True, text=True, encoding="utf-8", errors="replace")
    if r.returncode != 0:
        raise ReplayError(f"rust 腿 rc={r.returncode}\n{r.stderr[-1200:]}")


def count_inputlog_frames(path: Path) -> int:
    """inputlog 行数（跳过 `#` 头与空行）——用于 --frames 越界早失败。"""
    n = 0
    for line in path.read_text(encoding="utf-8").splitlines():
        t = line.strip()
        if t and not t.startswith("#"):
            n += 1
    if n == 0:
        raise ReplayError(f"{path} 没有输入行")
    return n


def iter_jsonl(path: Path):
    """流式逐行解析（长片 state.jsonl 可达 GB 级：read_text 会把整文件读进内存）。"""
    if not path.exists():
        raise ReplayError(f"缺产物: {path}")
    with path.open(encoding="utf-8") as fh:
        for ln, line in enumerate(fh, 1):
            line = line.strip()
            if not line:
                continue
            try:
                yield json.loads(line)
            except json.JSONDecodeError as exc:
                raise ReplayError(f"{path}:{ln} JSON 解析失败: {exc}") from exc


def load_jsonl(path: Path) -> list[dict]:
    rows = list(iter_jsonl(path))
    if not rows:
        raise ReplayError(f"{path} 无记录（空跑不得绿）")
    return rows


def emu_frames(path: Path, tag: str, joy_key: str, n: int) -> dict[int, dict[str, bytes]]:
    out: dict[int, dict[str, bytes]] = {}
    for d in load_jsonl(path):
        f = d.get("f")
        w = d.get("w") or {}
        if not isinstance(f, int):
            raise ReplayError(f"{path} 行缺 f: {d}")
        if tag not in w:
            raise ReplayError(f"emu 帧 {f} 缺观察面 {tag!r}（场景未挂 watch_range？）")
        try:
            raw = bytes.fromhex(w[tag])
        except ValueError as exc:
            raise ReplayError(f"emu 帧 {f} 面 {tag} 非 hex: {exc}") from exc
        joy = w.get(joy_key) if joy_key else None
        if joy_key and joy is None:
            raise ReplayError(f"emu 帧 {f} 缺按键面 {joy_key!r}")
        if joy is None:
            out[f] = {"range": raw, "tag": tag}
            continue
        if isinstance(joy, int):  # `watch` 单字节面落整数
            joy = bytes([joy & 0xFF])
        else:
            joy = bytes.fromhex(str(joy))
        out[f] = {"range": raw, "tag": tag, joy_key: joy}
    missing = [f for f in range(1, n + 1) if f not in out]
    if missing:
        raise ReplayError(f"emu 腿缺帧 {len(missing)} 个（前 5: {missing[:5]}）——fail-loud")
    return {f: out[f] for f in range(1, n + 1)}


def rust_frames(path: Path, lo: int, hi: int, n: int) -> dict[int, dict[str, bytes]]:
    out: dict[int, dict[str, bytes]] = {}
    for d in load_jsonl(path):
        f = d.get("f")
        w = (d.get("w") or {})
        iram = w.get("iram")
        zp = w.get("zp")
        if not isinstance(f, int) or not isinstance(iram, str) or not isinstance(zp, str):
            raise ReplayError(f"{path} 行缺 f/iwram 面")
        ir = bytes.fromhex(iram)  # $0100-$07FF
        if lo < 0x100 or hi > 0x7FF:
            raise ReplayError("本工具只支持 $0100-$07FF 范围的判等面")
        extras = None
        wram = w.get("wram")
        if isinstance(wram, str):
            wb = bytes.fromhex(wram)  # $6000-$7FFF
            off = 0x6AF4 - 0x6000
            extras = wb[off:off + 0x100]  # EnsExtra 16 槽 × 16B
        out[f] = {"range": ir[lo - 0x100: hi - 0x100 + 1],
                  "Joy1Status": bytes.fromhex(zp)[0x14:0x15],
                  "extras": extras}
    # Rust 腿在 span/载房窗帧**不跑 tick**（引擎一跳多帧），这些帧没有状态行是引擎行为，
    # 不是工具故障：记进 coverage.rust_missing 并在报告里显式列出，绝不静默当成一致。
    return out



# ---- #533：相位片段（missing-frame fragment）判据 ---------------------------------
# 纯函数：给定两侧逐帧行（含 joy_emu/joy_rust 十六进制串）与可选状态事件流，
# 判定「[a,b] 这段差异是否只是帧轴片段」——不静默跳过，只在事件流可复算等价时吸收。
def _event_stream(rows: dict, key: str, lo: int, hi: int) -> list:
    out = []
    for f in range(lo, hi + 1):
        row = rows.get(f)
        if not row:
            continue
        v = row.get(key)
        if v is None:
            continue
        out.append((f, v))
    return out


def _streams_equal(emu_events: list, rust_events: list) -> bool:
    if len(emu_events) != len(rust_events):
        return False
    return all(a[1] == b[1] for a, b in zip(emu_events, rust_events))


def _state_events_after(page_stream, frame: int) -> list:
    return [v for (f, v) in page_stream if f > frame]


def phase_fragment_verdict(frames: list, emu: dict, rust: dict, *,
                           state_emu=None, state_rust=None):
    """判定一段连续差异帧是否可吸收为「帧轴片段」（#533）。

    判据（互斥、可复算）：把 Rust 的事件流整体提前 shift 帧后，与 emu 的事件流
    **逐值相等**，且片段之后的下一条事件相同；若给状态事件流，则 b 之后尾部一致。
    shift = 片段长度。
    """
    a, b = min(frames), max(frames)
    shift = b - a + 1

    def seq(rows, key, lo, hi):
        return [v for (f, v) in _event_stream(rows, key, lo, hi)]

    e_seq = seq(emu, "joy_emu", a, b)
    r_seq = seq(rust, "joy_rust", max(1, a - shift), max(1, b - shift))
    ok_shift = bool(e_seq or r_seq) and e_seq == r_seq
    e_next = next(((f, r.get("joy_emu")) for f, r in sorted(emu.items())
                   if f > b and r.get("joy_emu") is not None), None)
    r_next = next(((f, r.get("joy_rust")) for f, r in sorted(rust.items())
                   if f > b and r.get("joy_rust") is not None), None)
    ok_next = (e_next is None and r_next is None) or (
        e_next is not None and r_next is not None and e_next[1] == r_next[1])
    ok_state = True
    if state_emu is not None and state_rust is not None:
        ok_state = _state_events_after(state_emu, b) == _state_events_after(state_rust, b)
    accepted = ok_shift and ok_next and ok_state
    return {
        "accepted": accepted,
        "emulator_missing_frames": [a, b],
        "shift": shift,
        "checks": {"joy_shift": ok_shift, "next_event": ok_next,
                   "state_events": ok_state},
        "evidence": (f"[{a},{b}] shift={shift}；Rust 事件提前 {shift} 帧后逐值相等={ok_shift}，"
                     f"下一条事件相同={ok_next}，状态尾部一致={ok_state}"),
    }


def _phase_fragment_runs(per: list, emu: dict, rust: dict) -> list:
    """把仍不等的帧按连续区间分组，逐区间给判据（joy 取自 per 行）。"""
    emu_joy = {r["frame"]: {"joy_emu": r.get("joy_emu")} for r in per}
    rust_joy = {r["frame"]: {"joy_rust": r.get("joy_rust")} for r in per}
    runs, cur = [], []
    for row in per:
        if row["equal"]:
            if cur:
                runs.append(cur)
                cur = []
            continue
        if cur and row["frame"] != cur[-1] + 1:
            runs.append(cur)
            cur = []
        cur.append(row["frame"])
    if cur:
        runs.append(cur)
    out = []
    for run in runs:
        v = phase_fragment_verdict(run, emu_joy, rust_joy)
        if v["accepted"]:
            out.append({"frames": [run[0], run[-1]], "frames_list": run,
                        "shift": v["shift"], "checks": v["checks"],
                        "reason": "相位片段：同一事件流被压缩/延后，内容未丢",
                        "evidence": v["evidence"]})
    return out

def compare(emu: dict[int, dict[str, bytes]], rust: dict[int, dict[str, bytes]],
            lo: int, n: int, axis: str = "frames",
            update_frames: set[int] | None = None, start: int = 1,
            suppress_boot_phase: bool = False,
            boot_window_end: int | None = None,
            align: str | None = None,
            boot_prefix_offset: int | None = None,
            profile: dict | None = None) -> dict:
    per = []
    first = None
    suppressed_rows: list[dict] = []
    common_all = sorted(f for f in (set(emu) & set(rust)) if f >= start)
    if not common_all:
        raise ReplayError("两侧无共同帧——空跑不得绿")
    # emu_missing 记账（#150 / #149 B 批）：交集判等会把单侧缺帧静默退出比较，
    # 首分歧可能被右移（#143 实测：emu 缺 f1572-1574 ⇒ 真实首分歧 f1574 被报成 f1575）。
    # 这里把两侧缺帧都显式带出，报告必须标注「覆盖 M/N 帧、缺 k 帧」。
    emu_missing = [f for f in range(start, n + 1) if f not in emu]
    rust_missing_cmp = [f for f in range(start, n + 1) if f not in rust]
    # B1 --axis updates（#150）：只比「inputlog 输入字变更帧」（B2 读键边界更新清单
    # 未落地前的工具侧近似，见设计文档 §2.3）；no-input 帧显式记为设计内跳过，
    # 与缺帧（意外不可比）分开，绝不静默。
    if axis == "updates":
        if not update_frames:
            raise ReplayError("updates 轴缺更新帧清单（inputlog 全零输入？空跑不得绿）")
        skipped_no_input = [f for f in common_all if f not in update_frames]
        common = [f for f in common_all if f in update_frames]
        if not common:
            raise ReplayError("updates 轴下无可比更新帧——空跑不得绿")
    else:
        skipped_no_input = []
        common = common_all
    for f in common:
        e, r = emu[f]["range"], rust[f]["range"]
        if len(e) != len(r):
            raise ReplayError(f"帧 {f} 两侧判等面长度不等 {len(e)} vs {len(r)}")
        eq = e == r
        # 本函数只服务 Mesen 腿（#301）：Mesen 的 `$14[f]` 是**应用前**采样
        # （== 第 f-1 帧生效值），所以比 rust[f-1]；同帧比会出 18 帧假差。
        # FCEUX 腿的 `$14[f]` 与 Rust `zp[0x14][f]` **同帧相等**（修复后 28..1200
        # 0 mismatch；docs/findings/input-frame-align.md），该比对在 fceux_oracle.py /
        # dump 直接比对侧完成，不在本函数里做腿分支。joy_raw_equal 保留同帧口径作溯源。
        prev = rust.get(f - 1)
        ej = emu[f].get("Joy1Status")
        rj = rust[f].get("Joy1Status")
        je = None if (prev is None or ej is None or rj is None) else ej == prev["Joy1Status"]
        row = {"frame": f, "equal": eq,
               "sha256_emu": sha256_bytes(e), "sha256_rust": sha256_bytes(r),
               "joy_emu": ej.hex() if ej is not None else None,
               "joy_rust": rj.hex() if rj is not None else None,
               "joy_equal": je,
               "joy_raw_equal": (ej == rj) if (ej is not None and rj is not None) else None}
        if not eq:
            row["diff_bytes"] = sum(1 for a, b in zip(e, r) if a != b)
            row["_bytes"] = [(lo + i, a, b) for i, (a, b) in enumerate(zip(e, r)) if a != b]
        per.append(row)
    # #533：相位片段判据（报告恒带；净首分歧默认跳过已证片段）。
    frag_bytes = {row["frame"]: row.get("_bytes") for row in per if not row["equal"]}
    phase_frags = _phase_fragment_runs(per, emu, rust)
    frag_frames = {f for x in phase_frags for f in x["frames_list"]}
    net_first = None
    for row in per:
        if row["equal"] or row["frame"] in frag_frames:
            continue
        b = row.get("_bytes") or []
        if b:
            fa, eb, rb = b[0]
            net_first = {"frame": row["frame"], "field": f"${fa:04X}",
                         "offset": fa - lo, "emu": eb, "rust": rb,
                         "diff_bytes": row["diff_bytes"]}
        break
    # #464：加载/掉帧相位吸收（显式开关，默认关）。
    # 判据来自 #463 §2 P1–P3：boot/FC 迭代边界造成的整组槽位早/晚一帧，
    # 逐条列出吸收项（帧、字段、两侧字节、依据），不静默跳过。
    absorb = []
    if profile is not None:
        absorb, absorbed_frames = _profile_absorb(per, profile, emu, rust)
        first = None
        for row in per:
            if row["equal"] or row["frame"] in absorbed_frames:
                continue
            b = row.get("_bytes") or []
            if b:
                a, eb, rb = b[0]
                first = {"frame": row["frame"], "field": f"${a:04X}",
                         "offset": a - lo, "emu": eb, "rust": rb,
                         "diff_bytes": row["diff_bytes"]}
            break
        for row in per:
            row.pop("_bytes", None)
    elif suppress_boot_phase and boot_window_end:
        absorbed_frames = set()
        for row in per:
            if row["equal"] or row["frame"] > boot_window_end:
                continue
            fields = [{"field": f"${a:04X}", "emu": b, "rust": c}
                      for a, b, c in row.get("_bytes", [])]
            absorb.append({"frame": row["frame"], "diff_bytes": row["diff_bytes"],
                           "fields": fields,
                           "reason": "加载/掉帧相位（boot/FC 迭代边界整组槽位早/晚一帧）",
                           "basis": (f"#463 §2 P1–P3；吸收窗 [1,{boot_window_end}]"
                                     + ("（boot_prefix_offset 抵消）" if boot_prefix_offset is not None
                                        else "（未取到事件锚，按显式窗吸收）"))})
            absorbed_frames.add(row["frame"])
        first = None
        for row in per:
            if row["equal"] or row["frame"] in absorbed_frames:
                continue
            b = row.get("_bytes") or []
            if b:
                a, eb, rb = b[0]
                first = {"frame": row["frame"], "field": f"${a:04X}",
                         "offset": a - lo, "emu": eb, "rust": rb,
                         "diff_bytes": row["diff_bytes"]}
            break
        for row in per:
            row.pop("_bytes", None)
    else:
        for row in per:
            if row.get("_bytes") is not None:
                b = row["_bytes"]
                if b and not row["equal"]:
                    a, eb, rb = b[0]
                    first = {"frame": row["frame"], "field": f"${a:04X}",
                             "offset": a - lo, "emu": eb, "rust": rb,
                             "diff_bytes": row["diff_bytes"]}
                    row["first_field"] = first["field"]
                    break
        for row in per:
            row.pop("_bytes", None)
    if phase_frags:
        first = net_first if net_first is not None else None
    result = {"frames": per, "first_divergence": first,
            "phase_fragments": phase_frags,
            "missing_frame_fragment": phase_frags,
            "phase_diff_empty": [],
            "phase_fragment_frames": sorted(frag_frames),
            "diverge_frames": sum(1 for r in per if not r["equal"]),
            "compared": len(common),
            "suppressed_phases": absorb,
            "suppressed_frames": [x["frame"] for x in absorb],
            "profile": ({"name": profile["name"], "path": profile["path"]}
                        if profile is not None else None),
            "align": align or axis,
            "boot_prefix_offset": boot_prefix_offset,
            "boot_window_end": boot_window_end,
            "emu_missing_frames": emu_missing,
            "rust_missing_frames": rust_missing_cmp,
            "axis": axis,
            "axis_skipped_no_input_frames": skipped_no_input,
            "coverage_note": (f"判等覆盖 {len(common)}/{n} 帧"
                              + (f"，emu 缺 {len(emu_missing)} 帧"
                                 f"（前 5: {emu_missing[:5]}）" if emu_missing else "")
                              + (f"，rust 缺 {len(rust_missing_cmp)} 帧"
                                 f"（前 5: {rust_missing_cmp[:5]}）" if rust_missing_cmp else "")
                              + ("；缺帧帧退出比较，首分歧可能右移"
                                 if emu_missing or rust_missing_cmp else "")
                              + (f"；updates 轴跳过 {len(skipped_no_input)} 个无输入变化帧"
                                 if skipped_no_input else "")),
            "range": f"${lo:04X}-${lo + len(emu[common[0]]['range']) - 1:04X}"}
    if profile is None:
        result.pop("profile", None)
    return result


def shot_report(emu_shots: dict[int, Path], rust_shots: dict[int, Path]) -> list[dict]:
    """采集点画面：给两侧文件 sha 与**像素**比对。

    两侧 PNG 编码器不同（Mesen 截图 vs Rust png crate）⇒ 文件 sha 不等也可能像素全同，
    故 `equal` 以像素为准；`sha256_*` 只作溯源。像素尺寸不一致直接 fail-loud。
    """
    from PIL import Image  # 延迟导入：只有比画面时的依赖

    out = []
    for f in sorted(set(emu_shots) | set(rust_shots)):
        e, r = emu_shots.get(f), rust_shots.get(f)
        if e is None or r is None:
            raise ReplayError(f"采集帧 {f} 单侧缺图（emu={bool(e)} rust={bool(r)}）——fail-loud")
        ia, ib = Image.open(e).convert("RGB"), Image.open(r).convert("RGB")
        if ia.size != ib.size:
            raise ReplayError(f"采集帧 {f} 画面尺寸不等 {ia.size} vs {ib.size}")
        pa, pb = ia.tobytes(), ib.tobytes()
        diff = sum(1 for i in range(0, len(pa), 3) if pa[i:i + 3] != pb[i:i + 3])
        out.append({"frame": f, "sha256_emu": sha256_file(e), "sha256_rust": sha256_file(r),
                    "pixel_diff": diff, "equal": diff == 0})
    return out


def collect_shots(prefix: str, pattern_dirs: list[Path]) -> dict[int, Path]:
    got: dict[int, Path] = {}
    for d in pattern_dirs:
        for p in sorted(d.glob(f"*_f[0-9]*.png")):
            m = re.search(r"_f(\d{5})", p.name)
            if m:
                got[int(m.group(1))] = p
    return got


# ---------------------------------------------------------------------------
# B4 紧凑轨迹（#149 路线一第一批 / #150）：初始全量 + 逐帧 XOR 差分 + 固定布局哈希。
#
# 压缩在工具侧：oracle/Mesen 与 Rust 腿的 jsonl 产物格式不变；本节把逐行
# `{"f": N, "w": {面: hex, ...}}` 转成紧凑文件（首帧各面全量 + 其后每帧只存与上一帧
# 的 XOR 差分段），解码还原出的行与原行在 JSON 语义上逐字节一致（canonical 序列化
# 相等）。两个哈希各管一件事：`layout_sha256` 锁「面的名字与字节布局」，`content_sha256`
# 锁「解码内容与编码输入一致」——后者是完整性校验，篡改/损坏必然解码失败。
# 面向 ≤ 数十万行；GB 级整片请按 --segments 分段产物逐段 encode。
COMPACT_FORMAT = "tas-compact-trace-v1"


def _face_layout(rows: list[dict]) -> dict[str, int]:
    """每行 w 里所有 hex 字符串面 → 固定布局 {面名: 字节长}；长度漂移/非 hex/嵌套值 fail-loud。"""
    layout: dict[str, int] = {}
    for d in rows:
        w = d.get("w")
        if not isinstance(w, dict):
            raise ReplayError(f"compact: 行缺 w 对象: {str(d)[:120]}")
        for k, v in w.items():
            if isinstance(v, dict):
                raise ReplayError(f"compact: 面 {k!r} 是嵌套对象，超出固定布局契约")
            if isinstance(v, str):
                if len(v) % 2 or any(c not in "0123456789abcdefABCDEF" for c in v):
                    raise ReplayError(f"compact: 面 {k!r} 值不是 hex 字符串: {str(v)[:60]}")
                n = len(v) // 2
                if k in layout and layout[k] != n:
                    raise ReplayError(
                        f"compact: 面 {k!r} 字节长漂移 {layout[k]} → {n}（固定布局要求恒长）")
                layout[k] = n
    if not layout:
        raise ReplayError("compact: 没有任何 hex 面可编码（w 全空？）")
    return layout


def _xor_runs(prev: bytes, cur: bytes) -> list[list]:
    """相邻帧逐字节 XOR 的非零分段 [[offset, hex], ...]；等值帧返回 []。

    相异字节 XOR 必非零、相同字节 XOR 必为零，故非零段恰为差异段，无需另存判定位。
    """
    runs: list[list] = []
    i, n = 0, len(prev)
    while i < n:
        if prev[i] != cur[i]:
            j = i
            while j < n and prev[j] != cur[j]:
                j += 1
            runs.append([i, bytes(a ^ b for a, b in zip(prev[i:j], cur[i:j])).hex()])
            i = j
        else:
            i += 1
    return runs


def _rows_content_sha(rows: list[dict]) -> str:
    """行列表的 canonical 内容哈希（每行 sort_keys JSON，换行连接）。

    hex 面先经 `bytes.fromhex(v).hex()` 归一成小写再入哈希：真实产物里
    rust 腿全大写、emu 腿混排（#150 复核 seq4 实测），decode 重建恒小写，
    不归一则编码侧自校验对真实文件必挂。非 hex 字符串（如整型已 str 的值）
    不满足 fromhex，原样保留。
    """
    def _canon(d: dict) -> dict:
        w = d.get("w")
        if not isinstance(w, dict):
            return d
        w2 = {}
        for k, v in w.items():
            if isinstance(v, str):
                try:
                    w2[k] = bytes.fromhex(v).hex()
                except ValueError:
                    w2[k] = v
            else:
                w2[k] = v
        return {**d, "w": w2}

    return sha256_bytes("\n".join(
        json.dumps(_canon(d), sort_keys=True, ensure_ascii=False) for d in rows).encode())


def encode_compact_trace(rows: list[dict]) -> dict:
    """rows（jsonl 已解析行）→ 紧凑 dict。首帧各面全量存 `initial`；其余帧只存 XOR 差分。"""
    if not rows:
        raise ReplayError("compact: 输入 0 行（空跑不得编码）")
    for d in rows:
        if not isinstance(d.get("f"), int):
            raise ReplayError(f"compact: 行缺整数 f: {str(d)[:120]}")
    layout = _face_layout(rows)
    first_w = rows[0]["w"]
    initial = {k: first_w[k] for k in layout}
    frames = []
    prev = {k: bytes.fromhex(initial[k]) for k in layout}
    for d in rows:
        w = d["w"]
        x: dict[str, list[list]] = {}
        cur = {}
        for k in layout:
            b = bytes.fromhex(w[k])
            runs = _xor_runs(prev[k], b)
            if runs:
                x[k] = runs
            cur[k] = b
        row = {"f": d["f"], "x": x}
        # 非 hex 的 w 值（如 emu 的 Joy1Status 整数）与行级附加键原样保留
        extra_w = {k: v for k, v in w.items() if k not in layout}
        if extra_w:
            row["w_extra"] = extra_w
        extra_top = {k: v for k, v in d.items() if k not in ("f", "w")}
        if extra_top:
            row["extra"] = extra_top
        frames.append(row)
        prev = cur
    obj = {"format": COMPACT_FORMAT, "layout": layout,
           "layout_sha256": sha256_bytes(json.dumps(layout, sort_keys=True).encode()),
           "initial": initial, "frames": frames}
    # 编码侧自校验：先写入内容哈希，再走同一条解码路径验证——这就是「新旧格式逐字节
    # 对照」契约的机械执行点。
    obj["content_sha256"] = _rows_content_sha(rows)
    rows_rt = decode_compact_trace(obj)
    if _rows_content_sha(rows_rt) != obj["content_sha256"]:
        raise ReplayError("compact: 编码往返与输入不一致（内部错误，禁止交付）")
    return obj


def decode_compact_trace(obj: dict) -> list[dict]:
    """紧凑 dict → 原始行列表；布局/内容哈希不符 fail-loud。"""
    if obj.get("format") != COMPACT_FORMAT:
        raise ReplayError(f"compact: format 不是 {COMPACT_FORMAT}: {obj.get('format')!r}")
    layout = obj.get("layout")
    if not isinstance(layout, dict) or not layout:
        raise ReplayError("compact: 缺 layout")
    if obj.get("layout_sha256") != sha256_bytes(json.dumps(layout, sort_keys=True).encode()):
        raise ReplayError("compact: layout_sha256 与 layout 不一致（布局被篡改或跨版本）")
    initial, frames = obj.get("initial"), obj.get("frames")
    if not isinstance(initial, dict) or not isinstance(frames, list) or not frames:
        raise ReplayError("compact: 缺 initial/frames 或 frames 为空")
    for k, n in layout.items():
        v = initial.get(k)
        if not isinstance(v, str) or len(v) != n * 2:
            raise ReplayError(f"compact: initial 面 {k!r} 长度不符（应 {n * 2} hex 字符）")
    prev = {k: bytes.fromhex(v) for k, v in initial.items()}
    rows: list[dict] = []
    for fr in frames:
        if not isinstance(fr.get("f"), int):
            raise ReplayError(f"compact: 帧行缺整数 f: {str(fr)[:120]}")
        w: dict = {}
        cur = {}
        for k, n in layout.items():
            b = bytearray(prev[k])
            for off, hx in (fr.get("x") or {}).get(k, []):
                diff = bytes.fromhex(hx)
                if off < 0 or off + len(diff) > n:
                    raise ReplayError(
                        f"compact: 帧 {fr['f']} 面 {k!r} 差分段越界 off={off} len={len(diff)} n={n}")
                for i, db in enumerate(diff):
                    b[off + i] ^= db
            cur[k] = bytes(b)
            w[k] = bytes(b).hex()
        extra_w = fr.get("w_extra") or {}
        overlap = set(extra_w) & set(layout)
        if overlap:
            raise ReplayError(f"compact: w_extra 与固定布局面冲突: {sorted(overlap)}")
        w.update(extra_w)
        row = {"f": fr["f"], "w": w}
        row.update(fr.get("extra") or {})
        rows.append(row)
        prev = cur
    want, got = obj.get("content_sha256"), _rows_content_sha(rows)
    if want != got:
        raise ReplayError(f"compact: content_sha256 不一致（内容被篡改或损坏）want={want} got={got}")
    return rows


def write_compact_trace(path: Path, obj: dict) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    payload = json.dumps(obj, ensure_ascii=False, sort_keys=True, indent=1) + "\n"
    if path.suffix == ".gz":
        import gzip
        with gzip.open(path, "wt", encoding="utf-8") as fh:
            fh.write(payload)
    else:
        path.write_text(payload, encoding="utf-8")


def read_compact_trace(path: Path) -> dict:
    if not path.exists():
        raise ReplayError(f"compact: 文件不存在: {path}")
    if path.suffix == ".gz":
        import gzip
        with gzip.open(path, "rt", encoding="utf-8") as fh:
            return json.load(fh)
    return json.loads(path.read_text(encoding="utf-8"))


def cmd_compact(args) -> int:
    if bool(args.encode) == bool(args.decode):
        raise ReplayError("compact: --encode 与 --decode 必须二选一")
    if args.encode:
        src = Path(args.encode)
        rows = load_jsonl(src if src.is_absolute() else ROOT / src)
        obj = encode_compact_trace(rows)
        dst = Path(args.out)
        write_compact_trace(dst if dst.is_absolute() else ROOT / dst, obj)
        print(f"[tas] compact encode: {len(rows)} 行 → {dst}"
              f"（布局 {obj['layout']}；内容 sha {obj['content_sha256'][:12]}）")
        return 0
    src = Path(args.decode)
    obj = read_compact_trace(src if src.is_absolute() else ROOT / src)
    rows = decode_compact_trace(obj)
    dst = Path(args.out)
    dst = dst if dst.is_absolute() else ROOT / dst
    dst.parent.mkdir(parents=True, exist_ok=True)
    dst.write_text("".join(json.dumps(d, ensure_ascii=False, sort_keys=True) + "\n"
                           for d in rows), encoding="utf-8")
    print(f"[tas] compact decode: {len(rows)} 行 ← {src}"
          f"（内容 sha {obj['content_sha256'][:12]} 校验通过）")
    return 0


def write_report(out: Path, payload: dict) -> None:
    out.mkdir(parents=True, exist_ok=True)
    canon = json.dumps(payload, ensure_ascii=False, sort_keys=True, indent=2) + "\n"
    (out / "report.json").write_text(canon, encoding="utf-8")
    cmp_ = payload["compare"]
    cov = payload["coverage"]
    # emu_missing 记账（#150）：缺帧清单从 compare 结果透传，报告显式标注「缺帧帧
    # 退出比较、首分歧可能右移」（#143 实测 f1574→f1575 右移教训），不再静默交集。
    emu_miss = cmp_.get("emu_missing_frames") or []
    cmp_note = cmp_.get("coverage_note") or ""
    lines = ["# TAS 回放对拍报告", "",
             f"- inputlog: `{payload['input']['inputlog']}`",
             f"- frames: {payload['input']['frames']}",
             f"- 判等轴: `{payload['input'].get('axis', 'frames')}`"
             + ("（更新号 = inputlog 输入字变更帧号；无输入变化帧标 no-input，"
                "B2 读键边界更新清单未落地前的工具侧近似，见设计文档 §2.3）"
                if payload['input'].get('axis') == 'updates' else ""),
             f"- 判等面: `{cmp_['range']}`（逐帧 sha256）",
             f"- 报告时间轴: `{payload['input'].get('align') or payload['input'].get('axis', 'frames')}`"
             f"（boot_prefix_offset = {payload['input'].get('boot_prefix_offset')}；"
             f"首个 $0451=0x80 事件锚，见 #463 §3.3）",
             f"- 首分歧: {cmp_['first_divergence'] or '无'}",
             (f"- 事件轴首分歧（boot_prefix_offset={payload['input'].get('boot_prefix_offset')}）: "
              f"{cmp_.get('execution_first_divergence') or '—'}"
              if payload['input'].get('align') == 'execution' else None),
             f"- 分歧帧数: {cmp_['diverge_frames']}",
             f"- 覆盖: emu {cov['emu_frames']} 帧 / rust {cov['rust_frames']} 帧 / "
             f"可比 {cov['compared']} 帧",
              f"- rust 未 tick 帧（span/载房窗，一跳多帧；**记为不可比、不算一致**）: "
              f"{len(cov['rust_missing'])} 个"
              + ("（本次以 --allow-rust-missing 放行）" if cov['rust_missing'] else ""),
             f"- emu 缺帧（不可比，判等已跳过）: {len(emu_miss)} 个"
             + (f"，前 10: {emu_miss[:10]}" if emu_miss else ""),
             (f"- {cmp_note}" if cmp_note else "- 判等覆盖完整（无缺帧退出）"),
             "",
             ]
    eff = cmp_.get("effective")
    if eff:
        lines += ["", "## 有效对拍（`effective`，profile 口径）", "",
                  f"- profile: `{eff['profile']}`",
                  f"- 参与比较帧数: {eff['compared']}；吸收帧数: {eff['absorbed']}",
                  f"- 首分歧（吸收后）: {eff['first_divergence'] or '无'}",
                  "", "| 类别 | 吸收窗 | 命中帧数 | 依据 |", "|---|---|---|---|"]
        for rule in eff["rules"]:
            lines.append(f"| {rule['category']} | [{rule['window'][0]},{rule['window'][1]}] | "
                         f"{rule['hits']} | {rule['evidence']} |")
    sup = cmp_.get("suppressed_phases") or []
    if payload["input"].get("suppress_boot_phase"):
        lines += ["", "## 加载/掉帧相位吸收清单（`suppressed_phases`，不静默跳过）", ""]
        if not sup:
            lines += ["本次开窗内无可吸收分歧（首 GE 前无差异）。"]
        else:
            lines += ["| 帧 | 字段 | emu | rust | 吸收依据 |", "|---|---|---|---|---|"]
            for item in sup:
                for fld in item["fields"]:
                    lines.append(f"| {item['frame']} | `{fld['field']}` | "
                                 f"`{fld['emu']:02X}` | `{fld['rust']:02X}` | {item['basis']} |")
            lines += ["", f"共 {len(sup)} 帧 / {sum(len(i['fields']) for i in sup)} 字段被吸收；"
                          "这些帧不再参与首分歧判定，但仍逐条列出（#464 / #463 §2 P1–P3）。"]
    lines += [
             "> 按键列：emu 采的是**应用前**（inputlog 第 f−1 行），rust 是**应用后**（第 f 行）；"
             "表中已按 emu[f] ↔ rust[f−1] 对齐，`joy_raw_equal` 只作溯源、不是判据。", "",
             "| 帧 | 内存一致 | emu sha | rust sha | 按键对齐一致 |", "|---|---|---|---|---|"]
    for row in payload["compare"]["frames"]:
        lines.append(f"| {row['frame']} | {'✅' if row['equal'] else '❌'} | "
                     f"`{row['sha256_emu'][:12]}` | `{row['sha256_rust'][:12]}` | "
                     f"{'—' if row['joy_equal'] is None else ('✅' if row['joy_equal'] else '❌')} |")
    if payload.get("shots"):
        lines += ["", "## 采集点画面", "", "| 帧 | 像素一致 | 差异像素 | emu sha | rust sha |",
                  "|---|---|---|---|---|"]
        for s in payload["shots"]:
            lines.append(f"| {s['frame']} | {'✅' if s['equal'] else '❌'} | {s['pixel_diff']} | "
                         f"`{s['sha256_emu'][:12]}` | `{s['sha256_rust'][:12]}` |")
    lines += ["", "## 已知限制", "",
              "- 端口 2（`joy2`）在 Mesen 腿不可驱动（`tools/scenario_capture.lua:1109-1120`），"
              "含 2P 输入的片段只能比 1P 面。",
              "- 判等粒度不在本工具：报告只给逐帧事实与首分歧，整片/断点帧/出口由调用方裁。",
              "- 画面 sha 只覆盖场景里 `capture` 声明的帧（逐帧截图成本高），内存面逐帧全覆盖。"]
    lines = [x for x in lines if x is not None]
    (out / "report.md").write_text("\n".join(lines) + "\n", encoding="utf-8")


def rebuild_report(out: Path, args) -> int:
    """只用已有的 `coverage.json` 重写报告（不跑 emu/rust）。

    用途：长片整跑几十分钟，报告口径（如「首个真实分歧」标注）改进后不该为了几行表格
    重跑一遍。读入既有 entries，按当前口径重算并覆盖 `coverage.json` / `coverage.md`。
    """
    path = out / "coverage.json"
    if not path.exists():
        raise ReplayError(f"没有可重建的报告: {path}（先跑一次 --segments）")
    old = json.loads(path.read_text(encoding="utf-8"))
    inputlog = old["input"]["inputlog"]
    il = Path(inputlog)
    il = il if il.is_absolute() else ROOT / il
    write_coverage(out, il, old["total_frames"], old["segment_size"], args,
                   old["segments"], old["ran_frames"], old["input"]["movie_frames"],
                   rust_anchor=old.get("rust_anchor"))
    new = json.loads(path.read_text(encoding="utf-8"))
    fd = new.get("first_divergence")
    print(f"[tas] 报告已重建: {path} / {out / 'coverage.md'}"
          + (f"；首个真实分歧 f{fd['frame']} {fd['field']}" if fd else "；无分歧"))
    return 0


def input_change_frames(inputlog: Path, n: int) -> set[int]:
    """B1 --axis updates 的更新帧清单（工具侧可算，零 crates/oracle 改动）。

    inputlog 第 f 行 = Rust 帧 f 消费的输入（movie_sched.py:16 约定）。更新帧 = 输入字
    (p1,p2,cmd) 相对上一行发生变化的帧号；零输入帧（read_inputlog 不入表，movie_import.py:321）
    若与上一行同为全零则也不是更新帧。这是 B2 读键边界更新清单落地前的近似口径，
    报告必须写明（设计文档 §2.3）。
    """
    import movie_import
    table = movie_import.read_inputlog(inputlog)
    changes: set[int] = set()
    prev = (0, 0, 0)
    for f in range(1, n + 1):
        cur = table.get(f, (0, 0, 0))
        if cur != prev:
            changes.add(f)
            prev = cur
    if not changes:
        raise ReplayError("inputlog 全程无输入变化——updates 轴无帧可比（空跑不得绿）")
    return changes


def _auth_manifest_path(args) -> Path:
    import tas_authenticity as auth

    mp = getattr(args, "manifest", None)
    if mp:
        p = Path(mp)
        return p if p.is_absolute() else ROOT / p
    return auth.MANIFEST_DEFAULT


def _auth_precheck(args) -> None:
    """#157 L0 身份锚：manifest 任一字段不匹配 ⇒ 拒跑（ReplayError → rc=2），不进入回放。

    默认 manifest 路径缺失时只打 AUTH-WARN（兼容既有调用方）；显式 `--manifest` 给出但缺失
    则按拒跑处理——门禁语义下「指定了锚却没有锚文件」不能静默放行。
    """
    import tas_authenticity as auth

    path = _auth_manifest_path(args)
    explicit = bool(getattr(args, "manifest", None))
    if not path.is_file():
        if explicit:
            raise ReplayError(f"--manifest 不存在: {path}")
        print(f"[tas] AUTH-WARN manifest 缺失，L0 未执行: {path}", file=sys.stderr)
        return
    manifest = auth.load_manifest(path)
    bad, warn = auth.verify_manifest(manifest, ROOT)
    for w in warn:
        print(f"[tas] {w}", file=sys.stderr)
    if bad:
        for m in bad:
            print(f"[tas] AUTH-REJECT {m['field']}: expected={m['expected']} "
                  f"actual={m['actual']}", file=sys.stderr)
        raise ReplayError(f"L0 身份锚不匹配（{len(bad)} 项）⇒ 拒跑: {path}")
    print(f"[tas] AUTH-OK 身份锚匹配: {path}", file=sys.stderr)


def _auth_reports(args, judge_main=None) -> int:
    """#157 报告面：`--auth-out` 落 L0 报告；给了 `--auth-run` 再落 L1 两份（emu-only/双侧）。

    返回 L1 判定码（0=PASS/3=未认证且给了 `--auth-require-pass`）；无 `--auth-run` 时返回 0。
    `judge_main` 仅测试注入（默认 `tas_authenticity.main`）。
    """
    import tas_authenticity as auth

    dest = getattr(args, "auth_out", None)
    if not dest:
        return 0
    out = Path(dest)
    out = out if out.is_absolute() else ROOT / out
    path = _auth_manifest_path(args)
    manifest = auth.load_manifest(path)
    l0 = {
        "schema": auth.SCHEMA + "-l0",
        "generated_at": datetime.now(timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ"),
        "manifest": str(path),
        "manifest_sha256": auth.sha256_file(path),
        "oracle": (manifest.get("oracle") or {}).get("version_embedded"),
        "oracle_binary_sha256": (manifest.get("oracle") or {}).get("binary_sha256"),
        "l0": "PASS",
        "auth_run": getattr(args, "auth_run", None),
    }
    auth.write_json(out / "auth-l0.json", l0)
    print(f"[tas] AUTH-REPORT L0: {out / 'auth-l0.json'}")
    run = getattr(args, "auth_run", None)
    if not run:
        print("[tas] AUTH-WARN 未给 --auth-run，L1 未执行"
              "（需产物目录含 checkpoints/cp-*.json 与 rust 末态）", file=sys.stderr)
        return 0
    main = judge_main or auth.main
    require_pass = bool(getattr(args, "auth_require_pass", False))
    argv = ["judge", "--manifest", str(path), "--run", str(run), "--auth-out", str(out)]
    if require_pass:
        # 必须把 flag 传下去：judge 不带它时对 FAIL-UNREACHED 返回 0（死开关的根因之一）。
        argv.append("--require-pass")
    rc = main(argv)
    if rc not in (0, 3):
        raise ReplayError(f"L1 判定执行失败（tas_authenticity judge rc={rc}）")
    if rc == 3:
        if require_pass:
            print("[tas] AUTH-FAIL L1 未认证（判定见 auth-both.json）且 --auth-require-pass "
                  "⇒ rc=3", file=sys.stderr)
        return 3
    return 0


def cmd_replay(args) -> int:
    _auth_precheck(args)
    inputlog = Path(args.inputlog)
    if not inputlog.is_absolute():
        inputlog = ROOT / inputlog
    if not inputlog.exists():
        raise ReplayError(f"inputlog 不存在: {inputlog}")
    if getattr(args, "lag_oracle", None):
        verify_lag_oracle_sidecar(args.lag_oracle, inputlog)
    rng = parse_range(args.range)
    have = count_inputlog_frames(inputlog)
    frames = args.frames or have
    if frames < 1 or frames > have:
        raise ReplayError(f"--frames {frames} 越界：inputlog 只有 {have} 帧（movie 长度上限）")
    axis = getattr(args, "axis", "frames")
    update_frames = input_change_frames(inputlog, frames) if axis == "updates" else None
    if getattr(args, "report_only", False):
        out = Path(args.out)
        out = out if out.is_absolute() else ROOT / out
        return rebuild_report(out, args)
    if getattr(args, "segments", 0) and args.segments > 0:
        if args.start != 1 or (args.chunk or 0) > 0:
            print("[tas] --segments 模式下 --start/--chunk 不适用（分段本身即窗口化），已忽略",
                  file=sys.stderr)
        return run_segments(args, inputlog, have, frames, args.start)
    start = args.start
    if not (1 <= start <= frames):
        raise ReplayError(f"--start {start} 越界：应在 1..{frames}")
    out = Path(args.out)
    if not out.is_absolute():
        out = ROOT / out
    name = args.name or f"tas-{inputlog.stem}-{frames}"
    scen, sched = build_scenarios(inputlog, frames, name, out, rng,
                                  args.tag, args.capture)
    # emu 产物必须先落**仓库内**：scenario_run 用 relative_to(ROOT) 记 run.json 的 shots 列表，
    # 直接指到 /tmp 会炸。故先 staging 到 analysis/.tas-m1-runs/<name>，比完再搬进 --out。
    stage = ROOT / "analysis" / ".tas-m1-runs" / name
    emu_traces, emu_shots_dir = stage / "emu-traces", stage / "emu-shots"
    if stage.exists():
        shutil.rmtree(stage)
    # finally 包住**整个** replay 主体：emu 腿之后的 rust 腿、fail-loud、报告写入任一处抛错，
    # staging 都不会留在 analysis/.tas-m1-runs/ 里（#32 复核抓到的缺陷）。
    try:
        emu_leg = getattr(args, "emu", "fceux")
        if emu_leg == "fceux":
            emu_jsonl = run_emu_fceux(inputlog, frames, emu_traces,
                                      getattr(args, "movie", None))
        else:
            run_emu(scen, args.timeout, emu_traces, emu_shots_dir,
                    lag_policy=getattr(args, "lag_policy", None))
            emu_jsonl = emu_traces / f"{name}.frames.jsonl"
        emu_shots = collect_shots(name, [emu_shots_dir])
        run_rust(sched, out / "rust-shots", out / "rust.state.jsonl",
                 getattr(args, "lag_oracle", None),
                 state_span_ticks=args.state_span_ticks,
                 room_draw_mode=getattr(args, "room_draw_mode", None))
        rust_jsonl = out / "rust.state.jsonl"
        emu = emu_frames(emu_jsonl, args.tag, "Joy1Status", frames)
        rust = rust_frames(rust_jsonl, *rng, frames)
        # #464：boot 前缀偏移（首个 $0451=0x80 事件锚，来自 #463 §3.3）
        def _first_ge_anchor(frames_map):
            for _f in sorted(frames_map):
                _r = frames_map[_f].get("range") or b""
                if len(_r) > 0x51 and _r[0x51] == 0x80:
                    return _f
            return None
        emu_anchor = _first_ge_anchor(emu)
        rust_anchor = _first_ge_anchor(rust)
        boot_prefix_offset = (emu_anchor - rust_anchor
                              if emu_anchor is not None and rust_anchor is not None else None)
        align = getattr(args, "align", None) or axis
        profile = (load_phase_profile(getattr(args, "profile", None))
                   if getattr(args, "profile", None) else None)
        cmp_ = compare(emu, rust, rng[0], frames, axis=axis, update_frames=update_frames,
                       start=start, profile=profile,
                       suppress_boot_phase=getattr(args, "suppress_boot_phase", False),
                       boot_window_end=(getattr(args, "boot_window_end", None)
                                        if getattr(args, "boot_window_end", None) is not None
                                        else emu_anchor),
                       align=align,
                       boot_prefix_offset=boot_prefix_offset)
        if (align == "execution" and boot_prefix_offset is not None
                and cmp_.get("first_divergence")):
            fd = dict(cmp_["first_divergence"])
            fd["frame"] = fd["frame"] + boot_prefix_offset
            fd["note"] = ("事件轴读数：首分歧帧号按 boot_prefix_offset 平移后报；"
                          "判等面与判定逻辑未变")
            cmp_["execution_first_divergence"] = fd
        if profile is not None:
            cmp_["effective"] = {
                "profile": profile["name"],
                "compared": cmp_["compared"],
                "absorbed": len(cmp_["suppressed_phases"]),
                "first_divergence": cmp_["first_divergence"],
                "rules": [{"category": rule["category"],
                           "window": [rule["window"]["start"], rule["window"]["end"]],
                           "evidence": rule["evidence"],
                           "hits": sum(1 for x in cmp_["suppressed_phases"]
                                       if x.get("category") == rule["category"])}
                          for rule in profile["rules"]],
            }
        missing = [f for f in range(1, frames + 1) if f not in rust]
        if missing and not args.allow_rust_missing:
            raise ReplayError(
                f"rust 腿 {len(missing)}/{frames} 帧未 tick（前 8: {missing[:8]}）。"
                "卡面要求覆盖双侧各 N 帧：默认 fail-loud；确认是 span/载房窗跳帧、"
                "接受把这些帧记为「不可比」时，显式加 --allow-rust-missing 重跑。")
        # 采集点画面：emu 侧 shots/<name>_f*_{tag}.png，rust 侧 out/rust-shots
        emu_caps = {f: p for f, p in emu_shots.items() if f in {int(c.split(":")[0]) for c in args.capture}}
        rust_caps = {f: p for f, p in collect_shots(name, [out / "rust-shots"]).items()
                     if f in emu_caps}
        payload = {
            "input": {"inputlog": str(inputlog.relative_to(ROOT)), "frames": frames,
                      "start": start, "range": args.range, "tag": args.tag,
                      "align": align, "boot_prefix_offset": boot_prefix_offset,
                      "suppress_boot_phase": getattr(args, "suppress_boot_phase", False),
                      "chunk": args.chunk or 0,
                      "axis": axis,
                      "update_frames": sorted(update_frames) if update_frames else None},
            "compare": cmp_,
            "coverage": {"emu_frames": len(emu), "rust_frames": len(rust),
                         "compared": len(set(emu) & set(rust)),
                         "rust_missing": missing,
                         "rust_missing_policy": "listed-not-compared" if missing else "none",
                         "frame_window": [start, frames] if start > 1 else [1, frames],
                         "start_note": ("--start 只裁剪比较窗口；emu 无法寻址，回放仍从第 1 帧跑"
                                        "（耗时≈frames，不是窗口长度）") if start > 1 else ""},
            "shots": shot_report(emu_caps, rust_caps) if emu_caps else [],
            "deterministic": True,
        }
        if profile is not None:
            payload["input"]["profile"] = profile["name"]
        write_report(out, payload)
        write_parts(out, payload, start)
        # staging → --out（/tmp 也可用）：产物随报告走，仓库里不留残渣
        for src in (emu_traces, emu_shots_dir):
            if not src.exists():  # FCEUX 腿不产截图（capture 只有 RAM dump）
                continue
            dst = out / src.name
            if dst.exists():
                shutil.rmtree(dst)
            shutil.move(str(src), str(dst))
    finally:
        shutil.rmtree(stage, ignore_errors=True)
    auth_rc = _auth_reports(args)
    print(f"[tas] 报告: {out / 'report.json'} / {out / 'report.md'}")
    print(f"[tas] 分歧帧 {cmp_['diverge_frames']}/{frames}（比较 {cmp_['compared']} 帧）；首分歧 "
          f"{cmp_['first_divergence'] or '无'}")
    return auth_rc


def write_parts(out: Path, payload: dict, start: int) -> None:
    """`--chunk N`：把同一份逐帧表切成每 N 帧一个 part 文件，便于分段审阅与跨进程比对。

    注意：切的是**报告**，不是回放。Mesen 无法从任意帧起播（CLI 无 load-savestate），
    分段回放只能每段从第 1 帧重放，总耗时≈Σ段末帧，因此不提供那种「假分段」。
    """
    chunk = payload["input"].get("chunk") or 0
    if chunk <= 0:
        return
    frames = payload["compare"]["frames"]
    d = out / "parts"
    d.mkdir(parents=True, exist_ok=True)
    idx = []
    for lo in range(start, payload["input"]["frames"] + 1, chunk):
        hi = min(lo + chunk - 1, payload["input"]["frames"])
        sel = [r for r in frames if lo <= r["frame"] <= hi]
        part = {"input": payload["input"], "coverage": payload["coverage"],
                "window": [lo, hi], "frames": sel,
                "diverge_frames": sum(1 for r in sel if not r["equal"]),
                "first_divergence": next((r["frame"] for r in sel if not r["equal"]), None),
                "deterministic": True}
        fn = f"part-{lo:05d}-{hi:05d}.json"
        (d / fn).write_text(json.dumps(part, ensure_ascii=False, sort_keys=True, indent=2) + "\n",
                            encoding="utf-8")
        idx.append({"window": [lo, hi], "file": f"parts/{fn}", "frames": len(sel),
                    "diverge_frames": part["diverge_frames"],
                    "first_divergence": part["first_divergence"]})
    (d / "index.json").write_text(json.dumps({"chunk": chunk, "parts": idx}, ensure_ascii=False,
                                             sort_keys=True, indent=2) + "\n", encoding="utf-8")


# ---------------------------------------------------------------- 分段链（task-45）
#
# 为什么不用「先单独跑一遍落所有检查点」：`scenario_capture.lua` 每次 run 只落一个
# `bundle_capture`，且 §实验（task-45）已证「spin-exit 缝落档 → 续跑逐字节一致」。
# 于是让**每段顺带落下一段入口**：
#   段 k [a,b)：emu `frames=b` + (`snapshot cp_a` + `resume_at a`，k>0) + `bundle_capture b cp_b`
#              rust 相对帧调度表（joy 行 1..b-a 取自影片 a+1..b）+ `snapshot cp_a`
# ⇒ 整片总耗时 ≈ 一遍全长；中断后 `--resume` 从 coverage.json 里第一个未 pass 的段继续。
#
# rust 腿为什么必须用相对帧表：`rust_screenshot` 的调度表没有帧偏移指令、主循环恒
# `for frame in 1..=plan.frames` 且按 `joy[frame]` 取键（crates/ 卡面禁改）⇒ 只能把
# 「段内第 i 帧」当 1 起编号，比较时按 `abs = from + i` 映射（同 findings/
# bundle-first-arbitrary-start.md §1 的「ff 行 k ↔ 连续 F_a+k」口径）。


def _run_movie_sched(inputlog: Path, frames: int, fmt: str, name: str, dest: Path) -> None:
    dest.parent.mkdir(parents=True, exist_ok=True)
    cmd = [sys.executable, str(ROOT / "tools" / "movie_ref" / "movie_sched.py"),
           "--inputlog", str(inputlog), "--frames", str(frames), "--format", fmt,
           "--name", name, "--out", str(dest)]
    r = subprocess.run(cmd, cwd=ROOT, capture_output=True, text=True,
                       encoding="utf-8", errors="replace")
    if r.returncode != 0:
        raise ReplayError(f"movie_sched({fmt}) 失败 rc={r.returncode}: {r.stderr[-800:]}")
    if not dest.exists():
        raise ReplayError(f"movie_sched({fmt}) 未产出: {dest}")


def build_segment_emu_scenario(inputlog: Path, to: int, name: str, dest: Path,
                               cp_from: Path | None, cp_to: Path | None,
                               from_: int = 0, rng: tuple[int, int] = (0x400, 0x4FF),
                               tag: str = "ens") -> None:
    """emu 场景：绝对帧号（`frames=to`）；k>0 时装载 cp_from 并把帧号续到 from_，
    段末把状态落成 cp_to（下一段的入口）。"""
    _run_movie_sched(inputlog, to, "mesen2", name, dest)
    text = dest.read_text(encoding="utf-8")
    if not text.endswith("\n"):
        text += "\n"
    text += "sample_point spin-exit\n"
    lo, hi = rng
    text += f"watch_range {lo:04X}-{hi:04X} {tag}\nwatch 0014 Joy1Status\n"
    if cp_from is not None:
        text += f"snapshot {cp_from}\nresume_at {from_}\n"
    if cp_to is not None:
        text += f"bundle_capture {to - 1} {cp_to}\n"
    dest.write_text(text, encoding="utf-8")


def build_segment_rust_sched(inputlog: Path, from_: int, to: int, name: str,
                             dest: Path, cp_from: Path | None) -> None:
    """rust 场景：相对帧表（joy 1..to-from_ = 影片 from_+1..to 的输入）。"""
    full = dest.with_suffix(".full.sched")
    _run_movie_sched(inputlog, to, "sched", name, full)
    out = [f"name {name}", f"frames {to - from_}"]
    for raw in full.read_text(encoding="utf-8").splitlines():
        line = raw.strip()
        if not line or line.startswith("#"):
            continue
        parts = line.split()
        if parts[0] in ("joy", "joy2") and len(parts) >= 3:
            f = int(parts[1])
            if f > from_:
                out.append(f"{parts[0]} {f - from_} {parts[2]}")
        elif parts[0] == "name" or parts[0] == "frames":
            continue  # 已重写
    if cp_from is not None:
        out.append(f"snapshot {cp_from}")
    dest.write_text("\n".join(out) + "\n", encoding="utf-8")
    full.unlink(missing_ok=True)


def emu_rows_abs(path: Path, tag: str, joy_key: str) -> dict[int, dict[str, bytes]]:
    """emu 逐帧面（不要求 1..n 连号——段跑只覆盖自己的窗口）。"""
    out: dict[int, dict[str, bytes]] = {}
    for d in load_jsonl(path):
        f = d.get("f")
        w = d.get("w") or {}
        if not isinstance(f, int):
            raise ReplayError(f"{path} 行缺 f: {d}")
        if tag not in w:
            raise ReplayError(f"emu 帧 {f} 缺观察面 {tag!r}（场景未挂 watch_range？）")
        try:
            raw = bytes.fromhex(w[tag])
        except ValueError as exc:
            raise ReplayError(f"emu 帧 {f} 面 {tag} 非 hex: {exc}") from exc
        joy = w.get(joy_key)
        if isinstance(joy, int):
            joy = bytes([joy & 0xFF])
        elif isinstance(joy, str):
            joy = bytes.fromhex(joy)
        out[f] = {"range": raw, "Joy1Status": joy or b""}
    return out


def rust_rows_rel(path: Path, lo: int, hi: int) -> dict[int, dict[str, bytes]]:
    """rust 逐帧面（相对帧号 1..len）；返回 {rel_frame: {range, Joy1Status}}。"""
    out: dict[int, dict[str, bytes]] = {}
    for d in iter_jsonl(path):
        f = d.get("f")
        w = (d.get("w") or {})
        iram, zp = w.get("iram"), w.get("zp")
        if not isinstance(f, int) or not isinstance(iram, str) or not isinstance(zp, str):
            raise ReplayError(f"{path} 行缺 f/iwram 面")
        ir = bytes.fromhex(iram)
        if lo < 0x100 or hi > 0x7FF:
            raise ReplayError("本工具只支持 $0100-$07FF 范围的判等面")
        extras = None
        wram = w.get("wram")
        if isinstance(wram, str):
            wb = bytes.fromhex(wram)  # $6000-$7FFF
            off = 0x6AF4 - 0x6000
            extras = wb[off:off + 0x100]  # EnsExtra 16 槽 × 16B
        out[f] = {"range": ir[lo - 0x100: hi - 0x100 + 1],
                  "Joy1Status": bytes.fromhex(zp)[0x14:0x15],
                  "extras": extras}
    return out


def compare_window(emu: dict[int, dict[str, bytes]], rust_rel: dict[int, dict[str, bytes]],
                   from_: int, lo: int, rust_base: int | None = None,
                   axis: str = "frames", update_frames: set[int] | None = None) -> dict:
    """段内逐帧比：rust 行号 r ↔ 绝对帧 rust_base+r（emu 侧已是绝对帧）。

    `rust_base` 缺省 = `from_`（分段相对表）；rust 腿若为全片连续跑（行号即绝对帧），
    传 `rust_base=0`，否则会把绝对行号再叠一次偏移，整段全红（实测踩过）。
    """
    if rust_base is None:
        rust_base = from_
    per, first = [], None
    rust_abs = {rust_base + r for r in rust_rel}
    common_all = sorted(rust_abs & set(emu))
    if not common_all:
        raise ReplayError(f"段内无共同帧（emu={len(emu)} rust={len(rust_rel)}）——空跑不得绿")
    # emu_missing 记账（#150）：交集判等会把单侧缺帧静默退出比较（#143 实测首分歧被
    # 右移一帧）。这里在「两侧并集窗口」内显式列出各自缺的绝对帧号，报告必须标注。
    window = sorted(set(emu) | rust_abs)
    emu_missing = [f for f in window if f not in emu]
    rust_missing = [f for f in window if (f - rust_base) not in rust_rel]
    # B1 --axis updates（#150）：段内只比更新帧；无输入变化帧记 axis_skipped_no_input。
    if axis == "updates":
        if not update_frames:
            raise ReplayError("updates 轴缺更新帧清单（空跑不得绿）")
        skipped_no_input = [f for f in common_all if f not in update_frames]
        common = [f for f in common_all if f in update_frames]
        if not common:
            raise ReplayError(f"段 [{from_},] 内 updates 轴无可比更新帧——空跑不得绿")
    else:
        skipped_no_input = []
        common = common_all
    for ap in common:
        e = emu[ap]["range"]
        r = rust_rel[ap - rust_base]["range"]
        if len(e) != len(r):
            raise ReplayError(f"帧 {ap} 两侧判等面长度不等 {len(e)} vs {len(r)}")
        eq = e == r
        row = {"frame": ap, "equal": eq,
               "sha256_emu": sha256_bytes(e), "sha256_rust": sha256_bytes(r)}
        if not eq:
            row["diff_bytes"] = sum(1 for a, b in zip(e, r) if a != b)
            if first is None:
                off = next(i for i, (a, b) in enumerate(zip(e, r)) if a != b)
                first = {"frame": ap, "field": f"${lo + off:04X}", "offset": off,
                         "emu": e[off], "rust": r[off], "diff_bytes": row["diff_bytes"]}
        per.append(row)
    window_total = len(window)
    return {"frames": per, "first_divergence": first,
            "compared": len(common),
            "diverge_frames": sum(1 for r in per if not r["equal"]),
            "emu_missing_frames": emu_missing,
            "rust_missing_frames": rust_missing,
            "axis": axis,
            "axis_skipped_no_input_frames": skipped_no_input,
            "coverage_note": (f"判等覆盖 {len(common)}/{window_total} 帧"
                              + (f"，emu 缺 {len(emu_missing)} 帧"
                                 f"（前 5: {emu_missing[:5]}）" if emu_missing else "")
                              + (f"，rust 缺 {len(rust_missing)} 帧"
                                 f"（前 5: {rust_missing[:5]}）" if rust_missing else "")
                              + ("；缺帧帧退出比较，首分歧可能右移"
                                 if emu_missing or rust_missing else "")
                              + (f"；updates 轴跳过 {len(skipped_no_input)} 个无输入变化帧"
                                 if skipped_no_input else "")),
            "sha256_agg_emu": sha256_bytes(b"".join(emu[f]["range"] for f in common)),
            "sha256_agg_rust": sha256_bytes(b"".join(rust_rel[f - rust_base]["range"] for f in common))}


def _lua_tail(log_path: Path, n: int = 6) -> str:
    if not log_path.exists():
        return ""
    lines = [ln for ln in log_path.read_text(encoding="utf-8", errors="replace").splitlines() if ln.strip()]
    return " | ".join(lines[-n:])


def _run_emu_wait_lock(scen: Path, timeout: float, traces: Path, shots: Path,
                       *, polls: int = 60, wait_s: float = 20.0,
                       expect: Path | None = None) -> None:
    """跑一段 emu；撞上仓库级串行锁（`analysis/.scenario.lock` 被别的 agent 占）时排队重试。

    长片整跑要几十分钟，别人一次几十秒的场景就会把整链打断；这里只对「串行锁被占用」
    这一类错误重试（其它错误立即抛，不许被重试掩盖）。上限 = polls*wait_s（默认 20 分钟）。
    """
    last: ReplayError | None = None
    for i in range(polls):
        try:
            run_emu(scen, timeout, traces, shots, expect=expect,
                    lag_policy=getattr(args, "lag_policy", None))
            if i:
                print(f"[tas] 串行锁等待 {i} 轮后取得，继续")
            return
        except ReplayError as exc:
            msg = str(exc)
            if "被占用" not in msg and "串行纪律" not in msg and "另一场景运行中" not in msg:
                raise
            last = exc
            print(f"[tas] 串行锁被占用（第 {i + 1}/{polls} 轮），{wait_s:.0f}s 后重试")
            time.sleep(wait_s)
    raise ReplayError(f"串行锁等待超时（{polls} 轮 × {wait_s:.0f}s）：{last}")


def _current_rust_anchor(out: Path, frames: int) -> dict:
    """段结论必须绑定的 rust 腿锚（#115）。

    只记 HEAD 不够：同一 HEAD 上工作树带别人 WIP、或二进制被重建，逐帧 sha 都会变
    （见 write_coverage 里的实测记录）。故锚 = HEAD + rust 二进制 sha + rust 帧表 sha + 帧数，
    再取一个短指纹方便逐段比对。
    """
    env = _env_fingerprint()
    trace = out / "rust" / "full.state.jsonl"
    anchor = {
        "git_head": env.get("git_head"),
        "rust_binary_sha256": env.get("rust_screenshot_sha256"),
        "frames": frames,
        "rust_trace_sha256": (sha256_file(trace)
                              if trace.exists() and trace.stat().st_size > 0 else None),
    }
    anchor["anchor_sha"] = _anchor_sha(anchor)
    return anchor


def _anchor_sha(anchor: dict) -> str:
    import json as _json
    payload = {k: v for k, v in anchor.items() if k != "anchor_sha"}
    return sha256_bytes(_json.dumps(payload, sort_keys=True, ensure_ascii=False).encode())[:16]


def _pair_key(rust_anchor_sha: str, emu_sha256: str) -> str:
    """emu 段工件与 rust 腿锚的世代配对键（#231）。

    单看任意一侧都不够：rust 腿变了 `_check_resume_anchor` 会拒；但 emu 段工件被换成
    另一世代（同尺寸不同内容）时旧锚仍一致、结论却是混跑的。配对键把两侧绑在一起。
    """
    return sha256_bytes(f"{rust_anchor_sha}:{emu_sha256}".encode())[:16]


def _emu_artifact(out: Path, idx: int, a: int, b: int, rows: int) -> dict:
    """emu 段工件指纹：文件 sha256/size/mtime + 行数（写进段结论，resume 时复核）。"""
    rel = Path("emu") / f"seg-{a:06d}-{b:06d}.jsonl"
    p = out / rel
    if not p.exists():
        raise ReplayError(f"emu 段工件不存在：{p}（段 {idx} [{a},{b})）")
    return {"file": str(rel), "sha256": sha256_file(p), "size": p.stat().st_size,
            "mtime": int(p.stat().st_mtime), "rows": rows}


def _check_resume_pairing(old: dict, current_anchor: dict, out: Path) -> None:
    """`--resume` 前校验 emu 段工件与 rust 腿的世代配对（#231）。

    拒绝的三种情形：缺 emu 段工件（旧格式）、文件缺失/内容被换、pair_key 与当前 rust 锚不符。
    缺任何一条就把「另一世代」的段结论当旧结论沿用 = 假分歧/假绿，所以一律 rc=2。
    """
    for e in old.get("segments", []):
        if e.get("status") not in ("pass", "diverge"):
            continue
        idx, a, b = e.get("index"), e.get("from"), e.get("to")
        art = e.get("emu_artifact")
        if not isinstance(art, dict) or not art.get("sha256"):
            raise ReplayError(
                f"缺 emu 段工件（emu_artifact）：段 {idx} [{a},{b}) 的结论无法判断世代配对，"
                f"拒绝 --resume；请去掉 --resume 从头重跑（旧格式 coverage 不能直接续跑）")
        p = out / art["file"]
        if not p.exists():
            raise ReplayError(
                f"emu 段工件缺失：seg{idx} [{a},{b}) 记录 {art['file']} 但文件不存在，"
                f"拒绝 --resume（混跑其它世代会造出假分歧）")
        cur_sha = sha256_file(p)
        if cur_sha != art["sha256"] or p.stat().st_size != art.get("size"):
            raise ReplayError(
                f"emu 段工件世代不匹配：seg{idx} [{a},{b}) 记录 sha {art['sha256'][:16]}/"
                f"{art.get('size')}B，磁盘上 {art['file']} 现在是 {cur_sha[:16]}/"
                f"{p.stat().st_size}B；换回原世代或去掉 --resume 重跑该段")
        if e.get("pair_key") != _pair_key(current_anchor["anchor_sha"], cur_sha):
            raise ReplayError(
                f"emu/rust 世代配对不匹配：seg{idx} [{a},{b}) 记录 pair_key {e.get('pair_key')}，"
                f"当前 rust 锚 {current_anchor['anchor_sha']} + emu sha {cur_sha[:16]} ⇒ "
                f"{_pair_key(current_anchor['anchor_sha'], cur_sha)}；两侧工件不同代，拒绝 --resume")


def _check_resume_anchor(old: dict, current: dict) -> None:
    """`--resume` 前逐段校验 rust 腿锚；缺锚或锚不一致必须 fail-loud（#115）。

    允许沿用的唯一情形：coverage.json 自带 rust_anchor，且每个 pass/diverge 段都带
    同一 anchor_sha，且当前 HEAD/二进制/rust 帧表 sha 与记录一致。
    """
    old_anchor = old.get("rust_anchor")
    if not isinstance(old_anchor, dict) or not old_anchor.get("anchor_sha"):
        raise ReplayError(
            "coverage.json 缺 rust 腿锚（rust_anchor）：无法判断旧段结论是否仍有效，"
            "拒绝 --resume；请去掉 --resume 从头重跑（或先用带锚的版本重跑一次）")
    for e in old.get("segments", []):
        if e.get("status") not in ("pass", "diverge"):
            continue
        if not e.get("rust_anchor_sha"):
            raise ReplayError(
                f"coverage.json 段 {e.get('index')} [{e.get('from')},{e.get('to')}) 缺 rust 腿锚"
                f"（rust_anchor_sha）：拒绝 --resume，需重跑该段")
        if e["rust_anchor_sha"] != old_anchor["anchor_sha"]:
            raise ReplayError(
                f"coverage.json 段 {e.get('index')} 的 rust 腿锚 {e['rust_anchor_sha']} 与报告的 "
                f"{old_anchor['anchor_sha']} 不一致：段结论失效、需重跑")
    diffs = []
    for key, label in (("git_head", "HEAD"), ("rust_binary_sha256", "rust 二进制 sha"),
                       ("rust_trace_sha256", "rust 帧表 sha"), ("frames", "帧数")):
        if old_anchor.get(key) != current.get(key):
            diffs.append(f"{label} {old_anchor.get(key)} → {current.get(key)}")
    if diffs:
        raise ReplayError(
            "段结论失效、需重跑：rust 腿锚变化（" + "；".join(diffs) + "）。"
            "旧段是在另一份 rust 腿上跑的，沿用会得出「改了代码仍报旧首分歧」的假绿")


def run_segments(args, inputlog: Path, have: int, frames: int, seed: int) -> int:
    rng = parse_range(args.range)
    axis = getattr(args, "axis", "frames")
    update_frames = input_change_frames(inputlog, frames) if axis == "updates" else None
    out = Path(args.out) if Path(args.out).is_absolute() else ROOT / args.out
    out.mkdir(parents=True, exist_ok=True)
    seg = args.segments
    bounds = list(range(0, frames, seg)) + [frames]
    cps = out / "checkpoints"
    cps.mkdir(parents=True, exist_ok=True)
    cov_path = out / "coverage.json"
    prior = {}
    if args.resume and cov_path.exists():
        try:
            old = json.loads(cov_path.read_text(encoding="utf-8"))
        except json.JSONDecodeError as exc:
            raise ReplayError(f"coverage.json 不可解析，拒绝 --resume（{exc}）") from exc
        # #115：段结论必须与当前 rust 腿同一锚，否则改代码后 --resume 会沿用旧结论（假绿）。
        _check_resume_anchor(old, _current_rust_anchor(out, frames))
        # #231：rust 腿锚只看单侧；emu 段工件换世代同样会让旧结论混跑，必须成对校验。
        _check_resume_pairing(old, _current_rust_anchor(out, frames), out)
        # 已完成 = pass 或 diverge（分歧是合法结论，段本身已跑完并落了下一段检查点）；
        # 只有 fail/缺条目才需要重跑。否则中断一次就要把几十分钟的分段重跑一遍。
        prior = {e["index"]: e for e in old.get("segments", [])
                 if e.get("status") in ("pass", "diverge")}
    # rust 腿**不分段**：`restore_mss` 只恢复 ram/wram/regs，实测从第 700 帧存档续跑后
    # 第 922 帧起与连续跑分叉（476/697 帧不一致，见 docs/design/tas-replay-pipeline.md
    # 「已知限制」）⇒ 分段只作用于 emu 腿；rust 全片连续跑一次（成本低），按绝对帧对齐。
    rust_all = out / "rust" / "full.state.jsonl"
    rust_all.parent.mkdir(parents=True, exist_ok=True)
    if not (args.resume and rust_all.exists() and rust_all.stat().st_size > 0):
        rust_sched_all = out / "rust" / "full.sched"
        _run_movie_sched(inputlog, frames, "sched", f"tas-rust-full-{frames}", rust_sched_all)
        print(f"[tas] rust 腿：全片连续跑 {frames} 帧（不分段，见 coverage.md 已知限制）")
        t_rust = time.time()
        run_rust(rust_sched_all, out / "rust" / "shots", rust_all)
        print(f"[tas] rust 腿完成 {round(time.time() - t_rust, 1)}s → {rust_all}")
    rust_rows = rust_rows_rel(rust_all, *rng)
    # #115：段结论要带 rust 腿锚，写入时逐段盖同一个 anchor_sha。
    rust_anchor = _current_rust_anchor(out, frames)

    entries: list[dict] = []
    ran_to = 0
    for idx in range(len(bounds) - 1):
        a, b = bounds[idx], bounds[idx + 1]
        if idx in prior:
            entries.append(prior[idx])
            ran_to = b
            print(f"[tas] seg {idx} [{a},{b}) 已完成（{prior[idx]['status']}，--resume 跳过）")
            continue
        if a > 0 and not (cps / f"cp-{a:06d}.mss").exists():
            raise ReplayError(f"缺段入口检查点 {cps / f'cp-{a:06d}'}.mss；"
                              f"先跑段 {idx-1}（或去掉 --resume 从头跑）——不静默回退上电起跑")
        name = f"tas-seg{idx:03d}-{a}to{b}"
        work = out / "work" / name
        work.mkdir(parents=True, exist_ok=True)
        emu_scen = work / "scenario-mesen.txt"
        rust_sched = work / "scenario-rust.sched"
        cp_in = cps / f"cp-{a:06d}" if a > 0 else None
        cp_out = cps / f"cp-{b:06d}"
        t0 = time.time()
        entry = {"index": idx, "from": a, "to": b, "status": "fail", "attempts": 1,
                 "rust_anchor_sha": rust_anchor["anchor_sha"],
                 # --out 允许绝对路径（单段模式历来如此，/tmp 常见）；分段这边也要能算，
                 # 算不出相对路径就存绝对路径，别在 1.9s 就 ValueError 崩掉。
                 "checkpoint_out": (str(cp_out.relative_to(ROOT))
                                    if str(cp_out).startswith(str(ROOT)) else str(cp_out))}
        try:
            # 边界帧 b 的 spin 出口在 frames=b 时刚好落在收尾之后（实测 capture 不触发）
            # ⇒ emu 腿多跑 1 帧，让 checkpoints/cp-<b> 真的落盘；比较窗口仍是 [a,b]。
            emu_end = b + 1 if cp_out is not None else b
            build_segment_emu_scenario(inputlog, emu_end, name, emu_scen, cp_in, cp_out,
                                       from_=a, rng=rng, tag=args.tag)
            stage = ROOT / "analysis" / ".tas-m1-runs" / name
            if stage.exists():
                shutil.rmtree(stage)
            emu_traces, emu_shots = stage / "emu-traces", stage / "emu-shots"
            try:
                _run_emu_wait_lock(emu_scen, args.timeout, emu_traces, emu_shots,
                                   expect=emu_traces / f"{name}.frames.jsonl")
                emu_jsonl = emu_traces / f"{name}.frames.jsonl"
                emu = emu_rows_abs(emu_jsonl, args.tag, "Joy1Status")
                cmp_ = compare_window(emu, rust_rows, a, rng[0], rust_base=0,
                                      axis=axis, update_frames=update_frames)
                (out / "emu").mkdir(exist_ok=True)
                shutil.copy2(emu_jsonl, out / "emu" / f"seg-{a:06d}-{b:06d}.jsonl")
                art = _emu_artifact(out, idx, a, b, len(emu))
                entry["emu_artifact"] = art
                entry["pair_key"] = _pair_key(rust_anchor["anchor_sha"], art["sha256"])
                entry.update({"status": "pass" if cmp_["diverge_frames"] == 0 else "diverge",
                              "emu_rows": len(emu), "rust_rows": len(rust_rows),
                              "compared": cmp_["compared"],
                              "diverge_frames": cmp_["diverge_frames"],
                              "first_divergence": cmp_["first_divergence"],
                              "emu_missing_frames": cmp_.get("emu_missing_frames") or [],
                              "rust_missing_frames": cmp_.get("rust_missing_frames") or [],
                              "axis_skipped_no_input_frames": cmp_.get("axis_skipped_no_input_frames") or [],
                              "sha256_agg_emu": cmp_["sha256_agg_emu"],
                              "sha256_agg_rust": cmp_["sha256_agg_rust"]})
            finally:
                shutil.rmtree(stage, ignore_errors=True)
        except ReplayError as exc:
            log_tail = _lua_tail(work / "emu-traces" / f"{name}.lua.log")
            reached = 0
            trace = work / "emu-traces" / f"{name}.frames.jsonl"
            if trace.exists():
                try:
                    reached = max((d.get("f", 0) for d in load_jsonl(trace)), default=0)
                except ReplayError:
                    reached = 0
            entry.update({"failure": {"frame": reached or a,
                                      "reason": str(exc)[:400],
                                      "lua_log_tail": log_tail}})
        entry["wall_s"] = round(time.time() - t0, 1)
        entries.append(entry)
        ran_to = b if entry["status"] != "fail" else a
        write_coverage(out, inputlog, frames, seg, args, entries, ran_to, have,
                       rust_anchor=rust_anchor)
        print(f"[tas] seg {idx} [{a},{b}) {entry['status']} {entry['wall_s']}s"
              + (f" 首分歧 {entry.get('first_divergence')}" if entry.get("first_divergence") else "")
              + (f" 失败 {entry['failure']['reason'][:120]}" if entry.get("failure") else ""))
        if entry["status"] == "fail":
            print("[tas] 该段失败：后续段依赖它的检查点，停止推进（可用 --resume 重试本段）")
            break
    write_coverage(out, inputlog, frames, seg, args, entries, ran_to, have,
                   rust_anchor=rust_anchor)
    # 「问题段」只算 fail（段没跑完）；diverge 是合法结论——分叉一旦发生不会自愈，
    # 后续段全都 diverge，按 fail 统计会把 13/13 报成「13 个问题」。
    fails = [e for e in entries if e["status"] == "fail"]
    diverged = [e for e in entries if e["status"] == "diverge"]
    fd = next((e["first_divergence"] for e in entries if e.get("first_divergence")), None)
    print(f"[tas] 覆盖率报告: {out / 'coverage.json'} / {out / 'coverage.md'}")
    print(f"[tas] 段 {len(entries)}/{len(bounds) - 1} 已跑；到帧 {ran_to}/{frames}；"
          f"失败段 {len(fails)}；分歧段 {len(diverged)}"
          + (f"；首个真实分歧 f{fd['frame']} {fd['field']}" if fd else "；无分歧"))
    # 退出码只看「有没有段失败」：diverge 是合法结论（分叉不会自愈，后续段必然也 diverge），
    # 不能当失败；ran_to 只在有段失败时才不等于 frames，故失败即 rc=2。
    return 0 if not fails else 2


def _env_fingerprint() -> dict:
    """记录报告产出时的代码环境，便于判断两份 coverage 是否同口径。

    2026-11-25（#72）：`git_head` 由 12 位短 sha 改为 **40 位提交号**，并补 `at`（ISO 时间）——
    短 sha 无法判断「这份报告是哪棵树跑的」，lane 树与主线在前 12 位之外分叉时尤其危险。
    规则见 `docs/design/evidence-binding.md`。
    """
    import hashlib
    import subprocess
    env: dict = {}
    try:
        env["git_head"] = subprocess.run(["git", "rev-parse", "HEAD"], cwd=ROOT,
                                         capture_output=True, text=True,
                                         timeout=10).stdout.strip()
        env["at"] = datetime.now(timezone.utc).replace(microsecond=0).isoformat().replace("+00:00", "Z")
        env["git_dirty_crates"] = subprocess.run(
            ["git", "status", "--porcelain", "--", "crates/"], cwd=ROOT,
            capture_output=True, text=True, timeout=10).stdout.strip().splitlines()
    except (OSError, subprocess.SubprocessError):
        env["git_head"] = None
    bin_ = ROOT / "target" / "debug" / "rust_screenshot"
    if bin_.exists():
        env["rust_screenshot_sha256"] = hashlib.sha256(bin_.read_bytes()).hexdigest()[:16]
        env["rust_screenshot_mtime"] = int(bin_.stat().st_mtime)
    return env


def write_coverage(out: Path, inputlog: Path, frames: int, seg: int, args,
                   entries: list[dict], ran_to: int, have: int,
                   rust_anchor: dict | None = None) -> None:
    # 分段各自报的「首分歧帧」在后继段里只会重复同一个已存在分歧（一旦分叉就不会自愈），
    # 直接用逐段数字当结论会误报成 N 个独立缺陷。这里标出全局首个真实分歧，并把其后的
    # 段标为 post_divergence（承接已分歧后的漂移），只作覆盖推进与漂移量参考。
    global_fd = None
    for e in entries:
        fd = e.get("first_divergence")
        if fd and (global_fd is None or fd["frame"] < global_fd["frame"]):
            global_fd = fd
    for e in entries:
        fd = e.get("first_divergence")
        e["post_divergence"] = bool(global_fd and fd and fd["frame"] > global_fd["frame"])

    payload = {
        "first_divergence": global_fd,
        # #115：rust 腿锚。resume 时必须逐段比对，缺锚或锚变了一律拒绝沿用旧段结论。
        "rust_anchor": rust_anchor,
        # 环境指纹：逐帧 sha 依赖 rust 二进制与树内代码，工作树被别人改过就会变
        # （实测：同一 HEAD、工作树带别人 WIP 时 sha 从 1bb9ddea 变成 a81abf70）。
        # 记下 HEAD 与二进制 sha，才能判断两次报告是不是同一口径。
        "env": _env_fingerprint(),
        "input": {"inputlog": str(inputlog.relative_to(ROOT)) if str(inputlog).startswith(str(ROOT)) else str(inputlog),
                  "movie_frames": have, "total_frames": frames, "segment_size": seg,
                  "range": args.range, "tag": args.tag,
                  "axis": getattr(args, "axis", "frames"),
                  # 本函数没有 update_frames 形参（分段/单段调用点各自持有），按同一口径现算，
                  # 否则 axis=updates 的 coverage 写入直接 NameError（阻塞 --resume 复跑）。
                  "update_frames": (sorted(input_change_frames(inputlog, frames))
                                    if getattr(args, "axis", "frames") == "updates" else None)},
        "total_frames": frames, "segment_size": seg, "ran_frames": ran_to,
        "coverage_pct": round(100.0 * ran_to / frames, 2),
        "segments": entries,
        "all_pass": all(e["status"] == "pass" for e in entries) and ran_to == frames,
        "deterministic": True,
    }
    (out / "coverage.json").write_text(
        json.dumps(payload, ensure_ascii=False, sort_keys=True, indent=2) + "\n", encoding="utf-8")
    lines = ["# TAS 长片分段回放覆盖率报告", "",
             f"- 影片: `{payload['input']['inputlog']}`（{have} 帧）",
             f"- 目标帧数: {frames}；段长: {seg}",
             f"- 已跑: {ran_to}/{frames}（{payload['coverage_pct']}%）",
             f"- 判等轴: `{payload['input'].get('axis', 'frames')}`"
             + ("（updates 轴 = inputlog 输入字变更帧，B2 更新清单落地前的工具侧近似）"
                if payload['input'].get('axis') == 'updates' else ""),
             f"- 判等面: `{args.range}`（逐帧 sha256 聚合）", "",
             "| 段 | 区间 | 判定 | 比较帧 | 分歧帧 | emu 缺帧 | rust 缺帧 | 无输入跳过 | emu sha | rust sha | 耗时(s) |",
             "|---|---|---|---|---|---|---|---|---|---|---|"]
    for e in entries:
        mark = "（承接已分歧）" if e.get("post_divergence") else ""
        em = e.get("emu_missing_frames") or []
        rm = e.get("rust_missing_frames") or []
        ns = e.get("axis_skipped_no_input_frames") or []
        lines.append(f"| {e['index']} | [{e['from']},{e['to']}) | {e['status']}{mark} | "
                     f"{e.get('compared', 0)} | {e.get('diverge_frames', 0)} | "
                     f"{len(em) if em else ('0' if e.get('emu_rows') is not None else '-')}"
                     f"{'（前5: ' + str(em[:5]) + '）' if em else ''} | "
                     f"{len(rm) if rm else ('0' if e.get('rust_rows') is not None else '-')} | "
                     f"{len(ns) if ns else ('0' if payload['input'].get('axis') == 'updates' else '-')} | "
                     f"`{str(e.get('sha256_agg_emu', '-'))[:12]}` | `{str(e.get('sha256_agg_rust', '-'))[:12]}` | "
                     f"{e.get('wall_s', '-')} |")
    if global_fd:
        lines += ["", "## 首个真实分歧", "",
                  f"- 帧 {global_fd['frame']} 字段 `{global_fd['field']}`：emu={global_fd['emu']:02X} / "
                  f"rust={global_fd['rust']:02X}（{global_fd['diff_bytes']} 字节）",
                  "- 该帧之前的全部段逐帧一致；其后各段的分歧帧数只表示漂移规模，不是新增缺陷。",
                  "- 缺帧记账口径：emu/rust 缺帧列 = 段窗口内未参与判等的帧数（交集判等会"
                  "静默跳过它们，首分歧可能右移——#143 f1574→f1575 实测）；"
                  "无输入跳过列仅 updates 轴有意义。"]
    fails = [e for e in entries if e.get("failure")]
    if fails:
        lines += ["", "## 失败点", ""]
        for e in fails:
            f = e["failure"]
            lines.append(f"- 段 {e['index']} [{e['from']},{e['to']})：停在帧 {f['frame']}；原因 `{f['reason']}`")
            if f.get("lua_log_tail"):
                lines.append(f"  - lua.log: `{f['lua_log_tail']}`")
    lines += ["", "## 已知限制", "",
              "- 段间靠 savestate 续跑；task-45 实测 600→1199 共 595 帧逐字节一致。",
              "- rust 腿是相对帧表（`abs = from + rel`）；比较按该映射对齐。",
              "- 段失败时后续段停止（下一段入口检查点由上一段产出）。"]
    (out / "coverage.md").write_text("\n".join(lines) + "\n", encoding="utf-8")


def cmd_selftest(_args) -> int:
    """差异检测自测：合成两份逐帧面，注入一字节差异，必须被指出。"""
    n = 60
    lo = 0x400
    base = {f: {"range": bytes((f + i) & 0xFF for i in range(16)), "Joy1Status": bytes([0x09])}
            for f in range(1, n + 1)}
    good = compare(dict(base), dict(base), lo, n)
    if good["first_divergence"] is not None or good["diverge_frames"] != 0:
        raise ReplayError(f"selftest 阴性样本误报: {good['first_divergence']}")
    bad = {f: {k: bytes(v) for k, v in d.items()} for f, d in base.items()}
    bad[33]["range"] = bytes(list(bad[33]["range"][:5]) + [bad[33]["range"][5] ^ 0x01]
                             + list(bad[33]["range"][6:]))
    rep = compare(dict(bad), dict(base), lo, n)
    fd = rep["first_divergence"]
    if not fd or fd["frame"] != 33 or fd["field"] != f"${lo + 5:04X}":
        raise ReplayError(f"selftest 未指出注入差异: {fd}")
    # 缺帧记账（#150）：emu 侧挖掉 3 帧，first_divergence 右移到注入帧之后的下一个可比帧
    # 且 coverage_note 必须显式报缺帧数——静默交集=本卡要消灭的缺陷。
    hole = {f: {k: bytes(v) for k, v in d.items()} for f, d in bad.items() if f not in (10, 20, 30)}
    rep2 = compare(hole, dict(base), lo, n)
    if len(rep2["emu_missing_frames"]) != 3 or rep2["emu_missing_frames"] != [10, 20, 30]:
        raise ReplayError(f"selftest 缺帧记账失效: {rep2['emu_missing_frames']}")
    if f"emu 缺 3 帧" not in rep2["coverage_note"]:
        raise ReplayError(f"selftest coverage_note 未报缺帧: {rep2['coverage_note']}")
    print("[selftest] OK 缺帧记账 emu_missing=[10,20,30] 显式入账")
    # B4 紧凑轨迹往返（#150）：编码→解码必须与输入逐字节一致；篡改任何帧必被
    # content_sha256 抓出。
    rows = [{"f": f, "w": {"ens": bytes((f + i) & 0xFF for i in range(16)).hex(),
                           "Joy1Status": 0x09}} for f in range(1, n + 1)]
    obj = encode_compact_trace(rows)
    rows_rt = decode_compact_trace(obj)
    if _rows_content_sha(rows_rt) != _rows_content_sha(rows):
        raise ReplayError("selftest B4 往返内容不一致")
    if len(obj["frames"]) != n:
        raise ReplayError(f"selftest B4 帧行数不符: {len(obj['frames'])}")
    tampered = json.loads(json.dumps(obj))
    tampered["frames"][32]["x"]["ens"] = [[0, "ff"]]
    try:
        decode_compact_trace(tampered)
        raise ReplayError("selftest B4 篡改未被 content_sha256 抓出")
    except ReplayError as exc:
        if "content_sha256 不一致" not in str(exc):
            raise ReplayError(f"selftest B4 篡改报错口径不对: {exc}")
    print(f"[selftest] OK B4 往返 {n} 帧（initial+XOR {len(obj['frames'])} 行，"
          f"内容 sha {obj['content_sha256'][:12]}）")
    # updates 轴（#150 B1）：只比更新帧；无输入变化帧显式记 skipped，不静默。
    upd = {11, 23}
    rep3 = compare(dict(base), dict(base), lo, n, axis="updates", update_frames=upd)
    if rep3["compared"] != len(upd & set(range(1, n + 1))) or rep3["axis"] != "updates":
        raise ReplayError(f"selftest updates 轴比较帧数不对: {rep3['compared']}")
    if len(rep3["axis_skipped_no_input_frames"]) != n - len(upd):
        raise ReplayError(f"selftest updates 轴 no-input 跳帧未显式记账: "
                          f"{len(rep3['axis_skipped_no_input_frames'])}")
    print(f"[selftest] OK updates 轴：比较 {rep3['compared']}/{n} 帧，"
          f"无输入跳过 {len(rep3['axis_skipped_no_input_frames'])} 帧显式入账")
    print(f"[selftest] OK 阴性 0 分歧；阳性首分歧 f{fd['frame']} {fd['field']} "
          f"emu={fd['emu']:02X} rust={fd['rust']:02X}")
    return 0


def build_parser() -> argparse.ArgumentParser:
    ap = argparse.ArgumentParser(description="TAS M1 双侧逐帧对拍（只出报告，不做判定）")
    sub = ap.add_subparsers(dest="cmd", required=True)
    r = sub.add_parser("replay")
    r.add_argument("--inputlog", required=True)
    r.add_argument("--emu", choices=("fceux", "mesen"), default="fceux",
                   help="emu 腿：fceux=默认（唯一能跑到结局，用配套 .fm2 捕获）；"
                        "mesen=显式交叉校验（Mesen2，已退役，仅 --emu mesen 时可用）")
    r.add_argument("--movie", type=Path, default=None,
                   help="--emu fceux 的影片（.fm2）；缺省取 inputlog 同名 .fm2")
    r.add_argument("--frames", type=int, default=None,
                   help="回放帧数；省略=取 inputlog 全长")
    r.add_argument("--state-span-ticks", dest="state_span_ticks", action="store_true",
                   help="#482：rust 腿对 span tick 也采状态行（新增 f482/f483 等行；默认关=字节不变）")
    r.add_argument("--room-draw-mode", choices=("off", "rom"), default=None,
                   help="#516：DrawRoom 模式；不传=off（命令行与旧版逐字节一致），rom=ObjectBudget(1) 跨帧续跑")
    r.add_argument("--start", type=int, default=1,
                   help="比较窗口起点（1 基）；回放仍从第 1 帧跑，见文档「分段」节")
    r.add_argument("--report-only", dest="report_only", action="store_true",
                   help="只按现有 coverage.json 重写报告（不跑 emu/rust）")
    r.add_argument("--segments", type=int, default=0,
                   help="段长（帧）；>0 时走分段链：每段 emu 跑完顺带落下一段检查点，"
                        "rust 走相对帧表，产出 coverage.json/md")
    r.add_argument("--resume", action="store_true",
                   help="按已有 coverage.json 跳过已完成的段（pass 或 diverge），"
                        "从第一个 fail/缺条目继续，不重跑已完成段")
    r.add_argument("--chunk", type=int, default=0,
                   help="把逐帧表切成每 N 帧一个 parts/part-*.json（0=不切）")
    r.add_argument("--out", required=True)
    r.add_argument("--range", default="0400-04FF")
    r.add_argument("--tag", default="ens")
    r.add_argument("--align", choices=["frames", "updates", "execution"], default=None,
                   help="对拍时间轴报告口径（#464）：frames=绝对帧号（默认）；updates=只比输入变更帧；"
                        "execution=事件轴（按首个 $0451=0x80 的 boot_prefix_offset 报告首分歧）"
                        "——只影响报告的读数口径，不改判等面与首分歧判定逻辑")
    r.add_argument("--boot-window-end", type=int, default=None,
                   help="吸收窗右端帧（含）；仅在 --suppress-boot-phase 下使用。"
                        "不给则尝试用首个 $0451=0x80 事件锚（不可得时吸收为空，不静默猜）")
    r.add_argument("--profile", default=None, metavar="NAME_OR_PATH",
                   help="声明式相位配置档（tools/phase_profiles/<name>.json）；"
                        "逐条吸收并输出 effective 段；逻辑相位命中即拒跑。")
    r.add_argument("--suppress-boot-phase", action="store_true",
                   help="显式吸收加载/掉帧相位（#463 §2 P1–P3 的 boot/FC 边界）：首 GE 事件之前的"
                        "分歧不再参与首分歧判定，但逐条写进 suppressed_phases（帧/字段/两侧字节/依据）；"
                        "默认关闭，默认读数不变")
    r.add_argument("--axis", choices=["frames", "updates"], default="frames",
                   help="判等轴：frames=逐帧全比（默认，与 tas_firstdiv_guard/expectations 登记一致）；"
                        "updates=只比 inputlog 输入字变更帧（TAS 主报告口径，须显式传；"
                        "无输入变化帧含 lag 帧被跳过，报告强制带 axis 字段）"
                        "（B2 读键边界更新清单未落地前的工具侧近似）")
    r.add_argument("--name")
    r.add_argument("--capture", action="append", default=[])
    r.add_argument("--timeout", type=float, default=600)
    r.add_argument("--manifest", default=None,
                   help="L0 身份锚 manifest（默认 tools/tas_authenticity_manifest.json；"
                        "显式给出但缺失 ⇒ rc=2）")
    r.add_argument("--auth-out", dest="auth_out", default=None,
                   help="L0 报告输出目录（落 auth-l0.json）")
    r.add_argument("--auth-run", dest="auth_run", default=None,
                   help="给定时再对该产物目录判 L1，落 auth-emu-only.json/auth-both.json")
    r.add_argument("--auth-require-pass", dest="auth_require_pass", action="store_true",
                   help="L1 非 PASS 时 rc=3")
    r.add_argument("--lag-policy", default=None, metavar="P",
                   help="#282 emu 腿 lag 重放策略 none|movie|fixed:N（默认读场景=movie=现行为）")
    r.add_argument("--lag-oracle", default=None, metavar="PATH",
                   help="把 lag oracle 帧表 sidecar 传给 rust 腿（默认不传；"
                        "只在显式给出时转发，其余命令行与改前逐字节一致）。"
                        "【辅助、非 FCEUX 真值】该表由 Mesen 生成；FCEUX 判等请用 "
                        "tools/fceux_oracle.py，不得用本表修正 FCEUX 相位")
    r.add_argument("--allow-rust-missing", action="store_true",
                   help="允许 rust 腿在 span/载房窗未 tick 的帧只记「不可比」而不 fail-loud")
    r.set_defaults(func=cmd_replay)
    st = sub.add_parser("selftest")
    st.set_defaults(func=cmd_selftest)
    cp = sub.add_parser("compact", help="B4 紧凑轨迹：逐帧 XOR 差分编码/解码（tas-compact-trace-v1）")
    cp.add_argument("--encode", help="输入 jsonl（相对路径按仓库根解析）")
    cp.add_argument("--decode", help="输入紧凑轨迹（.json/.json.gz）")
    cp.add_argument("--out", required=True, help="输出文件")
    cp.set_defaults(func=cmd_compact)
    return ap


def main(argv=None) -> int:
    ap = build_parser()
    args = ap.parse_args(argv)
    try:
        return args.func(args)
    except ReplayError as exc:
        print(f"[tas] FAIL: {exc}", file=sys.stderr)
        return 2


if __name__ == "__main__":
    sys.exit(main())
