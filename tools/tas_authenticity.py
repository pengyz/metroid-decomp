#!/usr/bin/env python3
"""TAS 回放真实性门禁：L0 身份锚（manifest，不匹配即拒跑）+ L1 终局四态。

规格来源：`docs/spec/tas-replay-authenticity.md`（#156）。
本模块只做「判身份 + 判终局」，不跑模拟器、不改判等面、不碰 `crates/`。

判据（A 级语义，规格 §3.1/§3.2）：

- `AtEnding $6883` 结局期间 1；`EndingType $6872` 合法值 1..5（`ChooseEnding 07:CAF5`）；
  `IsCredits $7B` credits 期间 >=1；`CreditPageNumber $80` 0..6；
  `GameMode $1D`/`MainRoutine $1E` 见 `constants_ram.asm:499/500`。
- L1-PASS-ENDING：存在帧 `AtEnding==1`，且其后存在帧 `EndingType∈1..5` 且 `IsCredits>=1`。
- L1-PASS-RESTART：影片含 Restart 段时，末帧 `GameMode==1` 且 `EndingType∈1..5`。
- L1-FAIL-INCONSISTENT：末帧 `EndingType==0` 但出现过 `AtEnding==1`；或末帧 `EndingType∈1..5`
  却全程无 `AtEnding==1`/`IsCredits>=1` 阳性帧（证据互相矛盾，先补写点探针）。
- L1-FAIL-UNREACHED：末帧 `EndingType==0` 且全程无任何阳性帧 ⇒ 本跑未认证。

分流铁律（规格 §3.5）：**emu 自己没过 L1 时，禁止用它后续帧去判 Rust**。
`judge` 产出的 both 报告里 `rust_verdict` 会写成 `NOT_JUDGED`，并给出 `rule` 原文。

用法：
  python3 tools/tas_authenticity.py manifest --out tools/tas_authenticity_manifest.json
  python3 tools/tas_authenticity.py verify --manifest tools/tas_authenticity_manifest.json
  python3 tools/tas_authenticity.py judge --manifest tools/tas_authenticity_manifest.json \
      --run analysis/tas-100 --auth-out analysis/tas-100/auth
  python3 tools/tas_authenticity.py selftest

退出码：
  0 = 执行完成（verdict 在报告里）；verify 通过也是 0
  1 = 参数/文件缺失、格式不符
  2 = L0 身份不匹配 ⇒ 拒跑（不产生任何 L1 结论）
  3 = `judge --require-pass` 且 L1 非 PASS（未认证）
"""
from __future__ import annotations

import argparse
import os
import hashlib
import json
import sys
import tempfile
from datetime import datetime, timezone
from pathlib import Path

REPO = Path(__file__).resolve().parents[1]
SCHEMA = "metroid-tas-authenticity-v1"
MANIFEST_DEFAULT = REPO / "tools" / "tas_authenticity_manifest.json"

MOVIE = Path("movies/lordtom-metroid-100p.fm2")
INPUTLOG = Path("movies/lordtom-metroid-100p.inputlog")
ROM = Path("rom/Metroid (USA).nes")
# 【#445 2026-12-08】Mesen2 已退役：它不是真值（无法跑到 TAS 结局）。
# 活跃 oracle 入口只认 FCEUX 2.2.3（Windows/Wine）；METROID_ORACLE 可覆盖。
# 缺失时 fail-closed（不静默回退 Mesen）。历史 manifest 的 oracle.binary 仍按文件校验。
_FCEUX_CANDIDATES = (
    Path("analysis/traces/fceux-poc/fceux223.exe"),
    Path("analysis/fceux223-win/fceux.exe"),
    Path("tools/fceux223/fceux.exe"),
)


def resolve_oracle(repo: Path = REPO) -> Path:
    """活跃 oracle 定位：env > FCEUX 候选；缺失 fail-closed。"""
    env = os.environ.get("METROID_ORACLE")
    cands = [Path(env)] if env else list(_FCEUX_CANDIDATES)
    for c in cands:
        p = c if c.is_absolute() else repo / c
        if p.is_file():
            return p
    raise AuthError(
        "Mesen2 已退役（不是真值）；未找到 FCEUX 2.2.3，请用 METROID_ORACLE 指定"
        f"（候选：{', '.join(str(c) for c in cands)}）"
    )


ORACLE = Path(os.environ.get("MID_TAS_ORACLE", "analysis/traces/fceux-poc/fceux223.exe"))
PROVENANCE = Path("movies/lordtom-metroid-100p.provenance.json")

# 规格 §3.1 观察变量（地址 -> 名称）。
L1_ADDRS: list[tuple[str, int]] = [
    ("GameMode", 0x001D),
    ("MainRoutine", 0x001E),
    ("IsCredits", 0x007B),
    ("CreditPageNumber", 0x0080),
    ("EndingType", 0x6872),
    ("SamusAge", 0x687D),
    ("AtEnding", 0x6883),
]
L1_NAMES = [name for name, _ in L1_ADDRS]

VERDICT_PASS_ENDING = "PASS-ENDING"
VERDICT_PASS_RESTART = "PASS-RESTART"
VERDICT_FAIL_UNREACHED = "FAIL-UNREACHED"
VERDICT_FAIL_INCONSISTENT = "FAIL-INCONSISTENT"
VERDICTS = (
    VERDICT_PASS_ENDING,
    VERDICT_PASS_RESTART,
    VERDICT_FAIL_UNREACHED,
    VERDICT_FAIL_INCONSISTENT,
)
PASS_VERDICTS = (VERDICT_PASS_ENDING, VERDICT_PASS_RESTART)

RUST_NOT_JUDGED_RULE = (
    "emu 自己没过 L1 时禁止用后续帧判 Rust"
    "（docs/spec/tas-replay-authenticity.md §3.5）"
)


class AuthError(RuntimeError):
    """参数/文件/格式错误（rc=1），与 L0 拒跑（rc=2）区分。"""


# ---------------------------------------------------------------- 基础计量


def sha256_file(path: Path) -> str:
    h = hashlib.sha256()
    with open(path, "rb") as fh:
        for chunk in iter(lambda: fh.read(1 << 20), b""):
            h.update(chunk)
    return h.hexdigest()


def md5_file(path: Path, skip: int = 0) -> str:
    """整文件 md5（skip=0）；iNES ROM 身份用 skip=16 取 headerless 内容指纹。"""
    h = hashlib.md5()
    with open(path, "rb") as fh:
        if skip:
            fh.seek(skip)
        for chunk in iter(lambda: fh.read(1 << 20), b""):
            h.update(chunk)
    return h.hexdigest()


def inputlog_counts(path: Path) -> tuple[int, int, int]:
    """(file_lines, header_lines, data_lines)；data_lines 只数非 `#` 行。"""
    total = 0
    header = 0
    data = 0
    with open(path, "rb") as fh:
        for raw in fh:
            total += 1
            if raw.lstrip().startswith(b"#"):
                header += 1
            else:
                data += 1
    return total, header, data


def sample_points(total_frames: int, count: int = 50) -> list[int]:
    """规格 §4.1：f_k = round(1 + k*(total-1)/(count-1))；去重保序。"""
    if total_frames <= 0 or count < 2:
        raise AuthError(f"采样点参数非法: total={total_frames} count={count}")
    pts = [round(1 + k * (total_frames - 1) / (count - 1)) for k in range(count)]
    out: list[int] = []
    for p in pts:
        if not out or p != out[-1]:
            out.append(p)
    return out


def fm2_header(path: Path) -> dict[str, str]:
    keys = {
        "version",
        "emuVersion",
        "rerecordCount",
        "romChecksum",
        "romFilename",
        "palFlag",
        "NewPPU",
        "comment",
        "subtitle",
        "author",
    }
    out: dict[str, str] = {}
    with open(path, "r", encoding="utf-8", errors="replace") as fh:
        for line in fh:
            line = line.strip()
            if not line or line.startswith("|"):
                break  # `|` 起为本体（input log）段
            body = line
            if body.startswith("|"):
                body = body.lstrip("|")
            key, _, val = body.partition(" ")
            if key in keys and key not in out:
                out[key] = val.strip()
    return out


def find_version_embedded(binary: Path) -> str | None:
    """oracle 二进制内嵌版本串（规格 §1.1：`2.1.1+<commit>`）。"""
    try:
        data = binary.read_bytes()
    except OSError:
        return None
    marker = b"2.1.1+"
    idx = data.find(marker)
    if idx < 0:
        return None
    start = idx
    while start > 0 and 0x20 < data[start - 1] < 0x7F:
        start -= 1
    end = idx
    while end < len(data) and 0x20 < data[end] < 0x7F:
        end += 1
    return data[start:end].decode("ascii", "replace")


def embedded_binary_version(binary: Path) -> str | None:
    """返回形如 `2.1.1+<commit>` 的版本串；`find_version_embedded` 会带上前缀。"""
    raw = find_version_embedded(binary)
    if not raw:
        return None
    pos = raw.find("2.1.1+")
    return raw[pos:] if pos >= 0 else raw


# ---------------------------------------------------------------- L0 manifest


def build_manifest(repo: Path = REPO) -> dict:
    movie = repo / MOVIE
    inp = repo / INPUTLOG
    rom = repo / ROM
    oracle = resolve_oracle(repo)
    prov = repo / PROVENANCE
    for p in (movie, inp, rom, oracle):
        if not p.is_file():
            raise AuthError(f"缺少文件: {p}")
    prov_d = json.loads(prov.read_text(encoding="utf-8")) if prov.is_file() else {}
    file_lines, header_lines, data_lines = inputlog_counts(inp)
    hdr = fm2_header(movie)
    manifest = {
        "schema": SCHEMA,
        "movie": {
            "path": str(MOVIE),
            "sha256": sha256_file(movie),
            "format": "fm2",
            "recording_core": "FCEUX 9816",
            "rerecord_count": int(hdr.get("rerecordCount", 0) or 0),
            "reset_frames": prov_d.get("reset_frames", [0]),
            "total_frames": data_lines,
            "from_savestate": bool(prov_d.get("from_savestate", False)),
        },
        "input": {
            "path": str(INPUTLOG),
            "sha256": sha256_file(inp),
            "file_lines": file_lines,
            "header_lines": header_lines,
            "data_lines": data_lines,
        },
        "rom": {
            "path": str(ROM),
            "sha256": sha256_file(rom),
            "headerless_md5": md5_file(rom, skip=16),
        },
        "oracle": {
            "name": "FCEUX 2.2.3 (Windows/Wine)",
            "version_embedded": embedded_binary_version(oracle),
            "binary": str(oracle.relative_to(repo)) if oracle.is_relative_to(repo) else str(oracle),
            "binary_sha256": sha256_file(oracle),
            "binary_size": oracle.stat().st_size,
            "core": "fceux-2.2.3",
        },
        "run": {
            "frames": data_lines,
            "compare_range": "0400-04FF",
            "start_preset": None,
            "sample_points": sample_points(data_lines),
        },
    }
    return manifest


def _mismatch(field: str, expected, actual) -> dict:
    return {"field": field, "expected": expected, "actual": actual}


def verify_manifest(manifest: dict, repo: Path = REPO) -> tuple[list[dict], list[str]]:
    """返回 (mismatches, warnings)。mismatch 非空 = 拒跑（rc=2）。"""
    bad: list[dict] = []
    warn: list[str] = []
    if manifest.get("schema") != SCHEMA:
        bad.append(_mismatch("schema", SCHEMA, manifest.get("schema")))

    mv = manifest.get("movie") or {}
    mv_path = repo / str(mv.get("path", MOVIE))
    if not mv_path.is_file():
        bad.append(_mismatch("movie.path", str(mv_path), "缺失"))
    else:
        bad_sha = sha256_file(mv_path)
        if bad_sha != mv.get("sha256"):
            bad.append(_mismatch("movie.sha256", mv.get("sha256"), bad_sha))

    inp = manifest.get("input") or {}
    inp_path = repo / str(inp.get("path", INPUTLOG))
    if not inp_path.is_file():
        bad.append(_mismatch("input.path", str(inp_path), "缺失"))
    else:
        act_sha = sha256_file(inp_path)
        if act_sha != inp.get("sha256"):
            bad.append(_mismatch("input.sha256", inp.get("sha256"), act_sha))
        file_lines, header_lines, data_lines = inputlog_counts(inp_path)
        if header_lines != inp.get("header_lines"):
            bad.append(
                _mismatch("input.header_lines", inp.get("header_lines"), header_lines)
            )
        if data_lines != inp.get("data_lines"):
            bad.append(_mismatch("input.data_lines", inp.get("data_lines"), data_lines))
        if file_lines != data_lines + header_lines:
            warn.append(
                f"AUTH-WARN input.file_lines={file_lines} 与 data_lines+header_lines "
                f"={data_lines + header_lines} 不等（仅记录）"
            )
        run = manifest.get("run") or {}
        if run.get("frames") != data_lines:
            bad.append(_mismatch("run.frames", run.get("frames"), data_lines))
        mv_total = mv.get("total_frames")
        if mv_total is not None and mv_total != data_lines:
            bad.append(_mismatch("movie.total_frames", mv_total, data_lines))
        want_pts = sample_points(data_lines)
        got_pts = run.get("sample_points")
        if got_pts != want_pts:
            bad.append(
                _mismatch(
                    "run.sample_points",
                    f"{len(want_pts)} 点等距表（首 {want_pts[0]} 末 {want_pts[-1]}）",
                    f"{len(got_pts) if isinstance(got_pts, list) else got_pts} 点",
                )
            )

    rom = manifest.get("rom") or {}
    rom_path = repo / str(rom.get("path", ROM))
    if not rom_path.is_file():
        bad.append(_mismatch("rom.path", str(rom_path), "缺失"))
    else:
        act = sha256_file(rom_path)
        if act != rom.get("sha256"):
            bad.append(_mismatch("rom.sha256", rom.get("sha256"), act))
        act_md5 = md5_file(rom_path, skip=16)
        if rom.get("headerless_md5") and act_md5 != rom.get("headerless_md5"):
            bad.append(_mismatch("rom.headerless_md5", rom.get("headerless_md5"), act_md5))

    orc = manifest.get("oracle") or {}
    orc_path = repo / str(orc.get("binary", ORACLE))
    if not orc_path.is_file():
        bad.append(_mismatch("oracle.binary", str(orc_path), "缺失"))
    else:
        act = sha256_file(orc_path)
        if act != orc.get("binary_sha256"):
            bad.append(_mismatch("oracle.binary_sha256", orc.get("binary_sha256"), act))
        size = orc_path.stat().st_size
        if orc.get("binary_size") is not None and size != orc.get("binary_size"):
            bad.append(_mismatch("oracle.binary_size", orc.get("binary_size"), size))
        want_ver = orc.get("version_embedded")
        if want_ver:
            got_ver = embedded_binary_version(orc_path)
            if got_ver != want_ver:
                bad.append(_mismatch("oracle.version_embedded", want_ver, got_ver))

    core = mv.get("recording_core")
    if core and core not in ("FCEUX 9816", "FCEUX9816"):
        warn.append(f"AUTH-WARN movie.recording_core={core!r} 与规格记录的 FCEUX 9816 不同")
    return bad, warn


def load_manifest(path: Path) -> dict:
    if not path.is_file():
        raise AuthError(f"manifest 不存在: {path}")
    try:
        obj = json.loads(path.read_text(encoding="utf-8"))
    except json.JSONDecodeError as exc:
        raise AuthError(f"manifest 不是合法 JSON: {path}: {exc}") from exc
    if not isinstance(obj, dict):
        raise AuthError(f"manifest 顶层必须是对象: {path}")
    return obj


# ---------------------------------------------------------------- L1 终局


def _addr_key(addr: int) -> str:
    return f"{addr:04x}"


def checkpoint_readings(path: Path) -> dict:
    """emu 检查点（`cp-120540.json`）：ram 2048 B、wram 8192 B，均按 hex 字符串存。"""
    obj = json.loads(path.read_text(encoding="utf-8"))
    ram = bytes.fromhex(obj["ram"])
    wram = bytes.fromhex(obj["wram"])
    if len(ram) < 0x800:
        raise AuthError(f"{path}: ram 只有 {len(ram)} B（期望 2048）")
    if len(wram) < 0x2000:
        raise AuthError(f"{path}: wram 只有 {len(wram)} B（期望 8192）")

    def get(addr: int) -> int:
        if addr < 0x800:
            return ram[addr]
        if 0x6000 <= addr < 0x8000:
            return wram[addr - 0x6000]
        raise AuthError(f"地址 ${addr:04X} 不在检查点采集面内")

    return {
        "frame": obj.get("frame"),
        "values": {name: get(addr) for name, addr in L1_ADDRS},
    }


def _last_jsonl(path: Path) -> dict:
    size = path.stat().st_size
    with open(path, "rb") as fh:
        fh.seek(max(0, size - (1 << 20)))
        tail = fh.read()
    for raw in reversed(tail.splitlines()):
        raw = raw.strip()
        if raw.startswith(b"{") and raw.endswith(b"}"):
            try:
                return json.loads(raw)
            except json.JSONDecodeError:
                continue
    raise AuthError(f"{path}: 末行不是合法 JSON 对象")


def rust_final_readings(path: Path) -> dict:
    """rust 末帧状态（`full.state.jsonl`）：w.zp 256 B / w.iram 1792 B / w.wram 8192 B，均 hex。"""
    obj = _last_jsonl(path)
    w = obj.get("w") or {}
    zp = bytes.fromhex(w.get("zp", ""))
    iram = bytes.fromhex(w.get("iram", ""))
    wram = bytes.fromhex(w.get("wram", ""))
    if len(zp) != 0x100 or len(iram) != 0x700 or len(wram) != 0x2000:
        raise AuthError(
            f"{path}: 段长异常 zp={len(zp)} iram={len(iram)} wram={len(wram)}"
            "（期望 256/1792/8192）"
        )

    def get(addr: int) -> int:
        if addr < 0x100:
            return zp[addr]
        if addr < 0x800:
            return iram[addr - 0x100]
        if 0x6000 <= addr < 0x8000:
            return wram[addr - 0x6000]
        raise AuthError(f"地址 ${addr:04X} 不在 rust 状态采集面内")

    return {"frame": obj.get("f"), "values": {name: get(addr) for name, addr in L1_ADDRS}}


def probe_rows(path: Path) -> list[dict]:
    rows: list[dict] = []
    with open(path, "r", encoding="utf-8") as fh:
        for line in fh:
            line = line.strip()
            if not line:
                continue
            obj = json.loads(line)
            frame = obj.get("f")
            w = obj.get("w")
            if not isinstance(frame, int) or not isinstance(w, dict):
                raise AuthError(f"{path}: 行格式不符（需要 f/w）: {line[:80]}")
            vals: dict[str, int] = {}
            for name, addr in L1_ADDRS:
                key = _addr_key(addr)
                if key not in w:
                    raise AuthError(f"{path}: 帧 {frame} 缺 {key}（{name}）读数")
                vals[name] = int(w[key])
            rows.append({"f": frame, "values": vals})
    if not rows:
        raise AuthError(f"{path}: 没有数据行")
    rows.sort(key=lambda r: r["f"])
    return rows


def judge_l1(
    rows: list[dict],
    final: dict,
    has_restart_segment: bool = False,
) -> dict:
    """规格 §3.2 四态判定。rows 为末段逐帧读数（按帧升序），final 为末帧读数。"""
    if not rows:
        raise AuthError("judge_l1: rows 为空")
    fvals = final["values"]
    first_ending = next((r for r in rows if r["values"]["AtEnding"] == 1), None)
    positive_ending = None
    if first_ending is not None:
        for r in rows:
            if r["f"] <= first_ending["f"]:
                continue
            et = r["values"]["EndingType"]
            cr = r["values"]["IsCredits"]
            if 1 <= et <= 5 and cr >= 1:
                positive_ending = r
                break
    credits_frames = sum(1 for r in rows if r["values"]["IsCredits"] >= 1)
    ending_frames = sum(1 for r in rows if r["values"]["AtEnding"] == 1)

    notes: list[str] = []
    if first_ending is not None and positive_ending is None:
        notes.append(
            f"AtEnding==1 出现于 f{first_ending['f']}，但其后没有 "
            "EndingType∈1..5 且 IsCredits>=1 的帧"
        )

    if positive_ending is not None:
        verdict = VERDICT_PASS_ENDING
        reason = (
            f"f{first_ending['f']} AtEnding==1，f{positive_ending['f']} "
            f"EndingType={positive_ending['values']['EndingType']}、"
            f"IsCredits={positive_ending['values']['IsCredits']}"
        )
    elif has_restart_segment and fvals["GameMode"] == 1 and 1 <= fvals["EndingType"] <= 5:
        verdict = VERDICT_PASS_RESTART
        reason = (
            "影片含 Restart 段，末帧 GameMode==1 且"
            f" EndingType={fvals['EndingType']}（SamusAge={fvals['SamusAge']}）"
        )
    elif fvals["EndingType"] == 0 and (ending_frames or credits_frames):
        verdict = VERDICT_FAIL_INCONSISTENT
        reason = (
            f"末帧 EndingType==0 但末段出现过阳性帧"
            f"（AtEnding==1 帧数={ending_frames}、IsCredits>=1 帧数={credits_frames}）"
            "⇒ 需补 EndingType 写点探针（规格 §3.4），不得据此裁 Rust"
        )
    elif fvals["EndingType"] == 0:
        verdict = VERDICT_FAIL_UNREACHED
        reason = (
            f"末帧 EndingType==0，末段 {len(rows)} 帧无 AtEnding==1、无 IsCredits>=1 ⇒ "
            "本跑未认证，不得用于「100% 通关」类结论"
        )
    else:
        verdict = VERDICT_FAIL_INCONSISTENT
        reason = (
            f"末帧 EndingType={fvals['EndingType']}∈1..5，但末段无 AtEnding==1/IsCredits>=1 "
            "阳性证据（且 manifest 未标 Restart 段）⇒ 证据不一致"
        )
    if verdict not in VERDICTS:  # pragma: no cover - 防御性
        raise AssertionError(verdict)
    return {
        "verdict": verdict,
        "reason": reason,
        "evidence": {
            "frames_scanned": len(rows),
            "frame_first": rows[0]["f"],
            "frame_last": rows[-1]["f"],
            "final": fvals,
            "first_ending_frame": first_ending["f"] if first_ending else None,
            "positive_ending_frame": positive_ending["f"] if positive_ending else None,
            "at_ending_frames": ending_frames,
            "is_credits_frames": credits_frames,
            "has_restart_segment": has_restart_segment,
            "notes": notes,
        },
    }


def _diff_fields(a: dict[str, int], b: dict[str, int]) -> list[dict]:
    out = []
    for name in L1_NAMES:
        if a.get(name) != b.get(name):
            out.append({"field": name, "emu": a.get(name), "rust": b.get(name)})
    return out


def build_reports(
    manifest: dict,
    manifest_path: Path,
    emu_final: dict,
    emu_rows: list[dict],
    rust_final: dict | None,
    run_dir: Path,
) -> tuple[dict, dict]:
    """按规格 §5 生成两份报告：emu-only 与双侧。"""
    has_restart = bool((manifest.get("movie") or {}).get("reset_frames"))
    judged = judge_l1(emu_rows, emu_final, has_restart_segment=False)
    may_judge_rust = judged["verdict"] in PASS_VERDICTS
    stamp = datetime.now(timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")
    manifest_sha = sha256_file(manifest_path)
    common = {
        "schema": SCHEMA,
        "generated_at": stamp,
        "manifest": str(manifest_path),
        "manifest_sha256": manifest_sha,
        "run_dir": str(run_dir),
        "oracle": (manifest.get("oracle") or {}).get("version_embedded"),
        "oracle_binary_sha256": (manifest.get("oracle") or {}).get("binary_sha256"),
    }
    emu_report = dict(common)
    emu_report.update(
        {
            "scope": "emu-only",
            "emu": {
                "verdict": judged["verdict"],
                "reason": judged["reason"],
                "evidence": judged["evidence"],
                "final_frame": emu_final.get("frame"),
            },
            "may_judge_rust": may_judge_rust,
            "rule": RUST_NOT_JUDGED_RULE,
        }
    )
    both = dict(common)
    rust_part: dict = {"present": rust_final is not None}
    if rust_final is not None:
        diffs = _diff_fields(emu_final["values"], rust_final["values"])
        rust_part.update(
            {
                "final_frame": rust_final.get("frame"),
                "final": rust_final["values"],
                "deviates": bool(diffs),
                "diff_fields": diffs,
            }
        )
    if not may_judge_rust:
        rust_verdict = "NOT_JUDGED"
        conclusion = (
            f"未认证：emu 腿 {judged['verdict']}；按 §3.5 禁止用后续帧判 Rust，"
            "本报告不对 Rust 下结论（影片漂移/oracle 不忠实优先）。"
            "注意：rust 末帧亦未到结局（AtEnding=0/EndingType=0），两侧同相"
            "≠ 互为证明——同一段漂移输入可以让 emu 与 Rust 同时停在未结局态。"
        )
    elif rust_final is None:
        rust_verdict = "NOT_JUDGED"
        conclusion = "emu 腿 L1 通过，但缺 rust 末帧状态，无法比较"
    elif rust_part.get("deviates"):
        rust_verdict = "DEVIATES"
        conclusion = (
            f"emu 腿 {judged['verdict']}（oracle 可信），rust 末帧在 "
            f"{len(rust_part['diff_fields'])} 个终局字段上与 emu 不同 ⇒ 按 §3.5 归 Rust 侧"
        )
    else:
        rust_verdict = "NO_DEVIATION"
        conclusion = f"emu 腿 {judged['verdict']}，rust 末帧终局字段与 emu 全等"
    both.update(
        {
            "scope": "both",
            "emu": {
                "verdict": judged["verdict"],
                "reason": judged["reason"],
                "evidence": judged["evidence"],
                "final_frame": emu_final.get("frame"),
            },
            "rust": rust_part,
            "may_judge_rust": may_judge_rust,
            "rust_verdict": rust_verdict,
            "conclusion": conclusion,
            "rule": RUST_NOT_JUDGED_RULE,
        }
    )
    return emu_report, both


def write_json(path: Path, payload: dict) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(json.dumps(payload, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")


# ---------------------------------------------------------------- CLI


def cmd_manifest(args) -> int:
    manifest = build_manifest(REPO)
    out = Path(args.out)
    if not out.is_absolute():
        out = REPO / out
    bad, warn = verify_manifest(manifest, REPO)
    write_json(out, manifest)
    for w in warn:
        print(w)
    if bad:
        for item in bad:
            print(f"AUTH-REJECT {item['field']}: expected={item['expected']} actual={item['actual']}")
        print(f"AUTH-REJECT 生成的 manifest 自校验失败（{len(bad)} 项）: {out}")
        return 2
    print(f"AUTH-OK manifest 已生成并自校验通过: {out}")
    print(f"  movie.sha256={manifest['movie']['sha256']}")
    print(f"  input.sha256={manifest['input']['sha256']} data_lines={manifest['input']['data_lines']}")
    print(f"  oracle.version_embedded={manifest['oracle']['version_embedded']}")
    return 0


def cmd_verify(args) -> int:
    path = Path(args.manifest)
    if not path.is_absolute():
        path = REPO / path
    manifest = load_manifest(path)
    bad, warn = verify_manifest(manifest, REPO)
    for w in warn:
        print(w)
    if bad:
        for item in bad:
            print(f"AUTH-REJECT {item['field']}: expected={item['expected']} actual={item['actual']}")
        print(f"AUTH-REJECT 拒跑（{len(bad)} 项不匹配）: {path}")
        return 2
    print(f"AUTH-OK {path} 身份锚全部匹配")
    print(
        f"  movie={manifest['movie']['sha256'][:16]}… "
        f"input={manifest['input']['sha256'][:16]}… "
        f"rom={manifest['rom']['sha256'][:16]}… "
        f"oracle={manifest['oracle']['binary_sha256'][:16]}…"
    )
    print(
        f"  data_lines={manifest['input']['data_lines']} "
        f"header_lines={manifest['input']['header_lines']} "
        f"binary_size={manifest['oracle']['binary_size']}"
    )
    return 0


def _resolve(p: str | Path) -> Path:
    path = Path(p)
    return path if path.is_absolute() else REPO / path


def cmd_judge(args) -> int:
    manifest_path = _resolve(args.manifest)
    manifest = load_manifest(manifest_path)
    bad, warn = verify_manifest(manifest, REPO)
    for w in warn:
        print(w)
    if bad:
        for item in bad:
            print(f"AUTH-REJECT {item['field']}: expected={item['expected']} actual={item['actual']}")
        print(f"AUTH-REJECT 拒跑（{len(bad)} 项不匹配）: {manifest_path}")
        return 2

    run_dir = _resolve(args.run)
    checkpoint = _resolve(args.checkpoint) if args.checkpoint else run_dir / "checkpoints/cp-120540.json"
    probe = _resolve(args.probe) if args.probe else REPO / "analysis/traces/probe156.frames.jsonl"
    rust_state = _resolve(args.rust_state) if args.rust_state else run_dir / "rust/full.state.jsonl"
    for p, label in ((checkpoint, "checkpoint"), (probe, "probe")):
        if not p.is_file():
            raise AuthError(f"缺少 {label}: {p}")

    emu_final = checkpoint_readings(checkpoint)
    rows = probe_rows(probe)
    rust_final = rust_final_readings(rust_state) if rust_state.is_file() else None
    emu_report, both = build_reports(manifest, manifest_path, emu_final, rows, rust_final, run_dir)

    out_dir = _resolve(args.auth_out)
    emu_out = out_dir / "auth-emu-only.json"
    both_out = out_dir / "auth-both.json"
    write_json(emu_out, emu_report)
    write_json(both_out, both)

    ev = emu_report["emu"]["evidence"]
    fv = ev["final"]
    print(f"L1 {emu_report['emu']['verdict']}: {emu_report['emu']['reason']}")
    print(
        "  末帧读数: "
        f"GameMode($1D)={fv['GameMode']} MainRoutine($1E)={fv['MainRoutine']} "
        f"IsCredits($7B)={fv['IsCredits']} CreditPageNumber($80)={fv['CreditPageNumber']} "
        f"EndingType($6872)={fv['EndingType']} AtEnding($6883)={fv['AtEnding']} "
        f"SamusAge($687D)={fv['SamusAge']}"
    )
    print(
        f"  末段 {ev['frames_scanned']} 帧（f{ev['frame_first']}..f{ev['frame_last']}）："
        f"AtEnding==1 {ev['at_ending_frames']} 帧、IsCredits>=1 {ev['is_credits_frames']} 帧"
    )
    print(f"AUTH-REPORT emu-only: {emu_out}（may_judge_rust={emu_report['may_judge_rust']}）")
    print(f"AUTH-REPORT both:     {both_out}（rust_verdict={both['rust_verdict']}）")
    if both.get("rust", {}).get("deviates") and both["may_judge_rust"]:
        for d in both["rust"]["diff_fields"]:
            print(f"  RUST-DIFF {d['field']}: emu={d['emu']} rust={d['rust']}")
    if args.require_pass and emu_report["emu"]["verdict"] not in PASS_VERDICTS:
        print(f"AUTH-FAIL 未认证（verdict={emu_report['emu']['verdict']}）")
        return 3
    return 0


# ---------------------------------------------------------------- selftest


def _rows_with(map_fn) -> list[dict]:
    rows = []
    for f in range(1, 7):
        vals = {name: 0 for name in L1_NAMES}
        vals.update({"GameMode": 0, "MainRoutine": 3, "SamusAge": 100 + f})
        vals.update(map_fn(f))
        rows.append({"f": f, "values": vals})
    return rows


def _final(**kw) -> dict:
    vals = {name: 0 for name in L1_NAMES}
    vals.update({"GameMode": 0, "MainRoutine": 4, "SamusAge": 106})
    vals.update(kw)
    return {"frame": 6, "values": vals}


def selftest() -> int:
    fails: list[str] = []

    def check(name: str, cond: bool, detail: str = "") -> None:
        if cond:
            print(f"ok   {name}")
        else:
            fails.append(name)
            print(f"FAIL {name} {detail}")

    # 四态：各构造一个最小样例，冻结判据（互斥）。
    case_ending = judge_l1(
        _rows_with(
            lambda f: (
                {"AtEnding": 1} if f == 3 else
                {"EndingType": 3, "IsCredits": 1, "CreditPageNumber": 1} if f >= 4 else {}
            )
        ),
        _final(EndingType=3, IsCredits=1),
    )
    check("PASS-ENDING 判据", case_ending["verdict"] == VERDICT_PASS_ENDING, case_ending["verdict"])

    case_restart = judge_l1(
        _rows_with(lambda f: {}),
        _final(GameMode=1, EndingType=5, SamusAge=9),
        has_restart_segment=True,
    )
    check("PASS-RESTART 判据", case_restart["verdict"] == VERDICT_PASS_RESTART, case_restart["verdict"])

    case_unreached = judge_l1(_rows_with(lambda f: {}), _final())
    check(
        "FAIL-UNREACHED 判据",
        case_unreached["verdict"] == VERDICT_FAIL_UNREACHED,
        case_unreached["verdict"],
    )

    case_inconsistent = judge_l1(
        _rows_with(lambda f: {"AtEnding": 1} if f == 3 else {}),
        _final(EndingType=0),
    )
    check(
        "FAIL-INCONSISTENT 判据（AtEnding 后 EndingType 归零）",
        case_inconsistent["verdict"] == VERDICT_FAIL_INCONSISTENT,
        case_inconsistent["verdict"],
    )

    case_ending_without_credits = judge_l1(
        _rows_with(lambda f: {"AtEnding": 1, "EndingType": 2} if f >= 2 else {}),
        _final(EndingType=2),
    )
    check(
        "FAIL-INCONSISTENT 判据（有 EndingType 无 IsCredits 阳性）",
        case_ending_without_credits["verdict"] == VERDICT_FAIL_INCONSISTENT,
        case_ending_without_credits["verdict"],
    )

    # 采样点公式与规格固定表逐点对照（§4.1 自证）。
    want = [
        1, 2461, 4921, 7381, 9841, 12301, 14761, 17221, 19681, 22141,
        24601, 27061, 29521, 31981, 34441, 36901, 39361, 41821, 44281, 46741,
        49201, 51661, 54121, 56581, 59041, 61500, 63960, 66420, 68880, 71340,
        73800, 76260, 78720, 81180, 83640, 86100, 88560, 91020, 93480, 95940,
        98400, 100860, 103320, 105780, 108240, 110700, 113160, 115620, 118080, 120540,
    ]
    got = sample_points(120540)
    check("50 点采样表与规格一致", got == want, f"got={got[:3]}… len={len(got)}")

    # L0：临时小 fixture 上「篡改 → 拒跑、还原 → 通过」。
    with tempfile.TemporaryDirectory() as td:
        root = Path(td)
        (root / "movies").mkdir()
        (root / "rom").mkdir()
        (root / ORACLE).parent.mkdir(parents=True)
        (root / MOVIE).write_bytes(b"|version 3\n|rerecordCount 74462\n")
        (root / INPUTLOG).write_text("#h1\n#h2\n0100\n0200\n", encoding="utf-8")
        (root / ROM).write_bytes(b"ROMDATA")
        (root / ORACLE).write_bytes(b"2.1.1+deadbeef")
        man = {
            "schema": SCHEMA,
            "movie": {
                "path": str(MOVIE),
                "sha256": sha256_file(root / MOVIE),
                "format": "fm2",
                "recording_core": "FCEUX 9816",
                "rerecord_count": 74462,
                "reset_frames": [0],
                "total_frames": 2,
                "from_savestate": False,
            },
            "input": {
                "path": str(INPUTLOG),
                "sha256": sha256_file(root / INPUTLOG),
                "file_lines": 4,
                "header_lines": 2,
                "data_lines": 2,
            },
            "rom": {
                "path": str(ROM),
                "sha256": sha256_file(root / ROM),
                "headerless_md5": md5_file(root / ROM, skip=16),
            },
            "oracle": {
                "name": "Mesen2",
                "version_embedded": "2.1.1+deadbeef",
                "binary": str(ORACLE),
                "binary_sha256": sha256_file(root / ORACLE),
                "binary_size": (root / ORACLE).stat().st_size,
                "core": "MesenCore",
            },
            "run": {"frames": 2, "compare_range": "0400-04FF", "start_preset": None,
                    "sample_points": sample_points(2)},
        }
        ok, warn = verify_manifest(man, root)
        check("L0 完好 manifest 通过", not ok, f"bad={ok} warn={warn}")

        tampered = json.loads(json.dumps(man))
        tampered["oracle"]["binary_sha256"] = "0" * 64
        bad, _ = verify_manifest(tampered, root)
        check(
            "L0 篡改 oracle.binary_sha256 被拒",
            any(m["field"] == "oracle.binary_sha256" for m in bad),
            f"bad={bad}",
        )

        tampered2 = json.loads(json.dumps(man))
        tampered2["input"]["sha256"] = "0" * 64
        bad2, _ = verify_manifest(tampered2, root)
        check(
            "L0 篡改 input.sha256 被拒",
            any(m["field"] == "input.sha256" for m in bad2),
            f"bad={bad2}",
        )

        bad3, _ = verify_manifest(man, root)
        check("L0 改回后恢复通过", not bad3, f"bad={bad3}")
        # 行数口径：file_lines 含头，data_lines 只数非 # 行（不能直接比 wc -l）。
        lines, header, data = inputlog_counts(root / INPUTLOG)
        check("行数口径 header/data 分离", (lines, header, data) == (4, 2, 2), f"{lines}/{header}/{data}")

    if fails:
        print(f"\nSELFTEST FAIL: {len(fails)} 项: {', '.join(fails)}")
        return 1
    print("\nSELFTEST PASS（L1 四态 + 采样表 + L0 拒跑/恢复 + 行数口径）")
    return 0


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description="TAS 回放真实性门禁（L0 + L1）")
    sub = ap.add_subparsers(dest="cmd", required=True)

    mf = sub.add_parser("manifest", help="从仓库实算 manifest 并自校验")
    mf.add_argument("--out", default=str(MANIFEST_DEFAULT.relative_to(REPO)))

    vf = sub.add_parser("verify", help="只做 L0 校验（不匹配 rc=2）")
    vf.add_argument("--manifest", default=str(MANIFEST_DEFAULT.relative_to(REPO)))

    jd = sub.add_parser("judge", help="L0 + L1 判定，落 emu-only 与双侧两份报告")
    jd.add_argument("--manifest", default=str(MANIFEST_DEFAULT.relative_to(REPO)))
    jd.add_argument("--run", default="analysis/tas-100", help="全片产物目录")
    jd.add_argument("--checkpoint", default=None, help="默认 <run>/checkpoints/cp-120540.json")
    jd.add_argument("--probe", default=None, help="默认 analysis/traces/probe156.frames.jsonl")
    jd.add_argument("--rust-state", default=None, help="默认 <run>/rust/full.state.jsonl")
    jd.add_argument("--auth-out", required=True, help="两份报告的输出目录")
    jd.add_argument("--require-pass", action="store_true", help="L1 非 PASS 时 rc=3")

    sub.add_parser("selftest", help="内置判据自检（四态 + L0 拒跑）")

    args = ap.parse_args(argv)
    try:
        if args.cmd == "manifest":
            return cmd_manifest(args)
        if args.cmd == "verify":
            return cmd_verify(args)
        if args.cmd == "judge":
            return cmd_judge(args)
        if args.cmd == "selftest":
            return selftest()
    except AuthError as exc:
        print(f"AUTH-ERROR {exc}", file=sys.stderr)
        return 1
    return 1


if __name__ == "__main__":
    sys.exit(main())
