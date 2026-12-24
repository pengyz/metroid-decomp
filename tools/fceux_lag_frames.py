#!/usr/bin/env python3
"""FCEUX 实测「原版慢帧（body lag）」表生成（Task7 T1）。

为什么需要这张表
----------------
原版主循环体在个别帧超出单帧 CPU 预算（FCEUX 下表现为 `07:C0C5` 帧计数落点晚一帧）。
该帧的 NMI 看到 `NMIStatus != 0`（主循环未结束）→ **跳过输入/滚屏/视频读取**，
只做声音更新：世界状态零变化、该帧输入被丢弃。现代内核按 60Hz 每帧一 tick，
因此 100% TAS 的墙钟帧（含 f120784 AtEnding 等检查点）要对齐，回放调度层必须对
body-lag 完成帧跳过 tick、丢弃该帧输入（`.sched` 的 `lag <frame>` 指令，见
`crates/game-app/src/script.rs` / `crates/game-contract/src/runner.rs`）。

这是**回放调度属性**，不是引擎逻辑：可交互游玩与现代其它场景不受影响；
现代引擎不为 NES 机能约束（跨帧载入/掉帧）建模（见 docs/spec/acceptance-paradigm.md）。

判定口径（FCEUX 2.2.3，ROM + 100% TAS）
---------------------------------------
- 每帧统计 `07:C0BC`(MainLoop 入口)/`07:C0C5`(帧计数落点) 命中次数；
- 慢迭代 = 入口帧 (bc=1, c5=0) 起到下一个 c5=1 落点帧（含）的连续帧；
- `len == 2` 且完成帧 RAM 状态与上一帧相同（忽略声音状态 `$0653/$0654/$0655`
  = SQ1/SQ2/TriUsedBySFX）→ **body lag**（写进 `lag_frames`，回放该帧跳过 tick）；
- `len >= 3` 是载入/门窗口（现代载入状态机自己逐 tick 走），只记 `slow_iterations` 审计；
- `len == 2` 但完成帧状态有实质变化 → 不是 body lag：该帧正常推进（不 hold），
  记入 `non_hold_len2` 审计（全片实测 21 例：同一帧内两次帧计数落点 / 状态按帧正常推进）。

子命令
------
  scan  --inputlog movies/lordtom-metroid-100p.inputlog --end 122700 \
        --raw analysis/contract/<id>/raw/oracle.raw.jsonl \
        [--out-table data/contract/lag_frames.json] [--probe-out /tmp/upd.jsonl]
        跑 FCEUX 逐帧计数（`emu.speedmode("maximum")` 下全片约 6–10 分钟），分析并写表。
  build --probe /tmp/upd.jsonl --inputlog ... --raw ... [--out-table ...]
        只分析已有 probe 文件（每行首三列 `frame bc c5`），写表。

表是数据资产：按 `inputlog_sha256` 替换/追加条目；消费方 `tools/contract/inputs.py`
（movie_lag_frames）。证据纪律：表带 ROM/FCEUX/inputlog sha 锚与生成命令；
`docs/findings/tas-validation.md` 记录 N9 根因与验证。
"""
from __future__ import annotations

import argparse
import hashlib
import json
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
TOOLS_DIR = ROOT / "tools"
if str(TOOLS_DIR) not in sys.path:
    sys.path.insert(0, str(TOOLS_DIR))

TABLE_SCHEMA = "fceux-lag-frames-v1"
DEFAULT_TABLE = ROOT / "data" / "contract" / "lag_frames.json"
# body-lag 帧的 RAM 变化只允许出现在声音状态（`$0653` = SQ1UsedBySFX、`$0654` = SQ2UsedBySFX、
# `$0655` = TriUsedBySFX；NMI 声音路径仍在跑）。
# 出现其它地址变化 = 该慢迭代不是 body lag（状态按帧正常推进），classify 记入 non_hold_len2。
LAG_IGNORED_ADDRS = (0x0653, 0x0654, 0x0655)


def sha256_file(path: Path) -> str:
    return hashlib.sha256(Path(path).read_bytes()).hexdigest()


def _repo_relative(path: Path) -> str:
    p = Path(path).resolve()
    try:
        return p.relative_to(ROOT.resolve()).as_posix()
    except ValueError as e:
        raise ValueError(f"路径必须在仓库内（表条目用仓库相对路径）: {p}") from e


# ---------------------------------------------------------------- FCEUX probe


def build_probe_lua(inputs, out_jsonl: str) -> str:
    """逐帧计数 Lua：复刻 oracle_driver.build_capture_lua 的输入/命令编码，只挂计数 hook。"""
    from contract import oracle_driver

    lines = [
        f"local frames={inputs.total_raw_frames}",
        "local press={}",
        "local press2={}",
        "local cmds={}",
    ]
    for f in sorted(inputs.joy):
        bits = int(inputs.joy[f])
        if bits and 1 <= int(f) <= inputs.total_raw_frames:
            lines.append(
                f"press[#press+1]={{f={int(f)},b={oracle_driver._buttons_lua(bits)}}}"
            )
    for f in sorted(inputs.joy2):
        bits = int(inputs.joy2[f])
        if bits and 1 <= int(f) <= inputs.total_raw_frames:
            lines.append(
                f"press2[#press2+1]={{f={int(f)},b={oracle_driver._buttons_lua(bits)}}}"
            )
    for f, bits in sorted((inputs.commands or {}).items()):
        if not (1 <= int(f) <= inputs.total_raw_frames):
            continue
        raw_bits = int(bits) & 0x03
        if raw_bits & 0x02:
            action = "hard"
        elif raw_bits & 0x01:
            action = "soft"
        else:
            continue
        lines.append(f'cmds[#cmds+1]={{f={int(f)},a="{action}"}}')
    lines += [
        f"local out=io.open({json.dumps(out_jsonl)},\"w\")",
        'emu.speedmode("maximum")',
        "local nbc=0; local nc5=0; local nc9=0; local nd3=0",
        "local function onbc() nbc=nbc+1 end",
        "local function onc5() nc5=nc5+1 end",
        "local function onc9() nc9=nc9+1 end",
        "local function ond3() nd3=nd3+1 end",
        "memory.registerexec(0xC0BC, onbc)",
        "memory.registerexec(0xC0C5, onc5)",
        "memory.registerexec(0xC0C9, onc9)",
        "memory.registerexec(0xC0D3, ond3)",
        "for f=1,frames do",
        "  for _,c in ipairs(cmds) do",
        '    if c.f==f then if c.a=="hard" then emu.poweron() else emu.softreset() end end',
        "  end",
        "  local s=nil",
        "  for _,p in ipairs(press) do if p.f==f then s=p.b end end",
        "  joypad.set(1, s or {})",
        "  local s2=nil",
        "  for _,p in ipairs(press2) do if p.f==f then s2=p.b end end",
        "  joypad.set(2, s2 or {})",
        "  nbc=0; nc5=0; nc9=0; nd3=0",
        "  emu.frameadvance()",
        '  out:write(string.format("%d %d %d %d %d\\n", f, nbc, nc5, nc9, nd3))',
        "end",
        "out:close()",
        "os.exit(0)",
    ]
    return "\n".join(lines) + "\n"


def capture_probe(
    inputlog: Path, end: int, probe_out: Path, *, timeout_s: int = 2400
) -> Path:
    """跑 FCEUX 逐帧计数，输出每行 `frame bc c5 c9 d3`。"""
    from contract import oracle_driver

    inputlog = Path(inputlog)
    rel = _repo_relative(inputlog)
    scenario = {
        "id": "lag-probe",
        "input": {
            "kind": "movie_slice",
            "file": rel,
            "start_frame": 1,
            "end_frame": int(end),
        },
    }
    inputs = oracle_driver.prepare_capture_inputs(scenario, repo_root=ROOT)
    lua = build_probe_lua(inputs, _win_path(str(probe_out)))
    oracle_driver.run_fceux_lua(lua, repo_root=ROOT, timeout_s=timeout_s)
    return Path(probe_out)


def _win_path(path: str) -> str:
    import fceux_capture

    return fceux_capture._win_path(path)


# ---------------------------------------------------------------- analysis


def parse_probe(path: Path) -> list[tuple[int, int, int]]:
    """读 probe：返回按帧号升序的 (frame, bc, c5)。"""
    rows: list[tuple[int, int, int]] = []
    for lineno, line in enumerate(Path(path).read_text(encoding="utf-8").splitlines(), 1):
        line = line.strip()
        if not line:
            continue
        parts = line.split()
        if len(parts) < 3:
            raise ValueError(f"probe 第 {lineno} 行缺列（需 f bc c5）: {line!r}")
        try:
            f, bc, c5 = int(parts[0]), int(parts[1]), int(parts[2])
        except ValueError as e:
            raise ValueError(f"probe 第 {lineno} 行非整数: {line!r}") from e
        rows.append((f, bc, c5))
    if not rows:
        raise ValueError(f"probe 为空: {path}")
    rows.sort(key=lambda r: r[0])
    expected = list(range(1, rows[-1][0] + 1))
    if [r[0] for r in rows] != expected:
        raise ValueError(f"probe 帧号不连续（1..{rows[-1][0]}）: {path}")
    return rows


def read_raw_states(raw_path: Path, frames: set[int]) -> dict[int, dict[str, int]]:
    """oracle.raw.jsonl → {frame: {addr_hex_lower: value}}（只保留请求的帧，逐行流式）。"""
    wanted = {int(f) for f in frames}
    states: dict[int, dict[str, int]] = {}
    with Path(raw_path).open(encoding="utf-8") as fh:
        for line in fh:
            line = line.strip()
            if not line or '"f":' not in line:
                continue
            head = line[:32]
            rec_f = None
            try:
                start = head.index('"f":') + 4
                end = start
                while end < len(head) and head[end].isdigit():
                    end += 1
                if end > start:
                    rec_f = int(head[start:end])
            except ValueError:
                rec_f = None
            if rec_f is None or rec_f not in wanted:
                continue
            rec = json.loads(line)
            values = rec.get("v")
            if not isinstance(values, dict):
                raise ValueError(f"raw 记录缺 v: frame={rec.get('f')!r}")
            states[rec_f] = {
                str(k).lower().replace("0x", ""): int(v) for k, v in values.items()
            }
    missing = sorted(wanted - set(states))
    if missing:
        raise ValueError(
            f"raw 缺少帧 {missing[:8]}{'…' if len(missing) > 8 else ''}"
            f"（共 {len(missing)} 帧；body-lag 冻结判定需要逐帧状态）"
        )
    return states


def _changed_addrs(
    states: dict[int, dict[str, int]], frame: int
) -> list[str]:
    cur = states.get(frame)
    prev = states.get(frame - 1)
    if cur is None or prev is None:
        raise ValueError(f"raw 缺少帧 {frame - 1}/{frame}（body-lag 判定需要逐帧状态）")
    changed = []
    for k in sorted(set(cur) | set(prev)):
        if cur.get(k) != prev.get(k):
            changed.append(k)
    return changed


def slow_iterations(rows: list[tuple[int, int, int]]) -> list[dict]:
    """从逐帧计数提取慢迭代（入口 bc 事件到下一个 c5 落点事件）。

    按帧序把 `bc`（MainLoop 入口）与 `c5`（`inc FrameCount` 落点）做 FIFO 配对：
    同一帧可以既「完成上一迭代（c5）」又「启动下一迭代（bc）」（FCEUX 实测
    f4535：bc=1,c5=1，下一迭代完成于 f4536），因此不能只按单帧 `bc and not c5`
    判定，否则会漏掉交叠的慢迭代（4535,4536）→ 漏记 body-lag 帧 4536。
    """
    pending: list[int] = []
    slow: list[dict] = []
    for frame, bc, c5 in rows:
        for _ in range(bc):
            pending.append(frame)
        for _ in range(c5):
            if not pending:
                raise ValueError(f"probe 帧 {frame} 的 c5 无对应 bc（计数错位）")
            start = pending.pop(0)
            if start != frame:
                slow.append(
                    {"start": start, "complete": frame, "frames": frame - start + 1}
                )
    if pending:
        raise ValueError(
            f"probe 结束时仍有未完成的慢迭代（入口帧 {pending[:4]}）——probe 覆盖不足，请延长 --end"
        )
    return slow


def classify(
    rows: list[tuple[int, int, int]],
    *,
    raw_path: Path | None = None,
    raw_states: dict[int, dict[str, int]] | None = None,
) -> dict:
    """probe 帧计数 → 慢迭代列表与 body-lag 帧（需 raw 状态做冻结判定）。

    raw 读取只针对 len==2 候选帧（{complete-1, complete}），流式读取不占内存。
    """
    if raw_path is None and raw_states is None:
        raise ValueError("classify 需要 raw 状态做 body-lag 冻结判定（raw_path/raw_states）")
    slow = slow_iterations(rows)
    len2 = [it for it in slow if it["frames"] == 2]
    needed: set[int] = set()
    for it in len2:
        needed.add(it["complete"] - 1)
        needed.add(it["complete"])
    if raw_states is None:
        raw_states = read_raw_states(Path(raw_path), needed)
    lag_iters: list[dict] = []
    non_hold_len2: list[dict] = []
    for it in len2:
        changed = _changed_addrs(raw_states, it["complete"])
        relevant = [k for k in changed if int(k, 16) not in LAG_IGNORED_ADDRS]
        if relevant:
            # 完成帧状态有实质变化 = 该帧按帧正常推进（不 hold）；只记审计。
            non_hold_len2.append(
                {"start": it["start"], "complete": it["complete"], "changed_addrs": relevant[:16]}
            )
        else:
            lag_iters.append({"start": it["start"], "complete": it["complete"]})
    return {
        "lag_frames": [it["complete"] for it in lag_iters],
        "lag_iterations": lag_iters,
        "non_hold_len2": non_hold_len2,
        "slow_iterations": slow,
    }


def raw_frame_range(raw_path: Path) -> tuple[int, int]:
    """raw 首末帧号（校验覆盖范围用，不载入全文件）。"""
    first = None
    last = None
    with Path(raw_path).open(encoding="utf-8") as fh:
        for line in fh:
            line = line.strip()
            if not line:
                continue
            try:
                f = int(line.split('"f":', 1)[1].split(",", 1)[0])
            except (IndexError, ValueError) as e:
                raise ValueError(f"raw 行缺 f: {line[:80]!r}") from e
            if first is None:
                first = f
            last = f
    if first is None or last is None:
        raise ValueError(f"raw 为空: {raw_path}")
    return first, last


def build_entry(
    *,
    inputlog: Path,
    probe_path: Path,
    raw_path: Path,
    probe_frames: int,
) -> dict:
    from contract import oracle_driver

    inputlog = Path(inputlog)
    if inputlog.suffix.lower() != ".inputlog":
        raise ValueError(f"inputlog 必须是 .inputlog: {inputlog}")
    rows = parse_probe(probe_path)
    if rows[-1][0] != int(probe_frames):
        raise ValueError(
            f"probe 末帧 {rows[-1][0]} 与期望 probe_frames={probe_frames} 不一致"
        )
    first_raw, last_raw = raw_frame_range(raw_path)
    if first_raw > 1 or last_raw < int(probe_frames):
        raise ValueError(
            f"raw 覆盖范围 {first_raw}..{last_raw} 不足以判定 probe 1..{probe_frames}"
        )
    info = classify(rows, raw_path=raw_path)
    import fceux_capture

    try:
        exe = Path(fceux_capture._find_fceux(None))
    except (SystemExit, Exception):  # noqa: BLE001 - 表仍可生成，exe 锚留空
        exe = None
    entry: dict = {
        "inputlog": _repo_relative(inputlog),
        "inputlog_sha256": sha256_file(inputlog),
        "rom_sha256": oracle_driver.ROM_SHA256,
        "oracle": {
            "name": "FCEUX 2.2.3",
            "exe_sha256": sha256_file(exe) if exe and exe.is_file() else None,
        },
        "probe_frames": int(probe_frames),
        "rule": "slow_iteration_len2_state_frozen",
        "lag_frames": info["lag_frames"],
        "lag_iterations": info["lag_iterations"],
        "non_hold_len2": info["non_hold_len2"],
        "slow_iterations": info["slow_iterations"],
        "evidence": {
            "generator": "tools/fceux_lag_frames.py",
            "command": (
                "python3 tools/fceux_lag_frames.py scan "
                f"--inputlog {_repo_relative(inputlog)} --end {int(probe_frames)} "
                "--raw <oracle.raw.jsonl>"
            ),
        },
    }
    movie = inputlog.with_suffix(".fm2")
    if movie.is_file():
        entry["movie"] = _repo_relative(movie)
        entry["movie_sha256"] = sha256_file(movie)
    return entry


def load_table(path: Path) -> dict:
    path = Path(path)
    if not path.is_file():
        return {"schema": TABLE_SCHEMA, "entries": []}
    table = json.loads(path.read_text(encoding="utf-8"))
    if not isinstance(table, dict) or table.get("schema") != TABLE_SCHEMA:
        raise ValueError(f"不是 {TABLE_SCHEMA} 表: {path}")
    if not isinstance(table.get("entries"), list):
        raise ValueError(f"表 entries 必须是列表: {path}")
    return table


def write_table(path: Path, entry: dict, *, note: str) -> None:
    path = Path(path)
    table = load_table(path)
    entries = [
        e
        for e in table["entries"]
        if e.get("inputlog_sha256") != entry.get("inputlog_sha256")
    ]
    entries.append(entry)
    entries.sort(key=lambda e: str(e.get("inputlog", "")))
    out = {"schema": TABLE_SCHEMA, "note": note, "entries": entries}
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(
        json.dumps(out, ensure_ascii=False, sort_keys=True, indent=2) + "\n",
        encoding="utf-8",
    )


TABLE_NOTE = (
    "FCEUX 2.2.3 实测「原版慢帧（body lag）」表：lag_frames = 2 帧慢迭代（主循环体跨帧）"
    "中完成帧 RAM 状态冻结（忽略声音地址 $0653/$0654/$0655）的那些帧，该墙钟帧世界状态"
    "零变化、输入被丢弃；现代 TAS 回放调度在 lag 帧跳过 tick（.sched `lag <frame>`）。"
    "len>=3 的慢迭代是载入/门窗口（现代载入状态机逐 tick 走），只记 slow_iterations 审计；"
    "len==2 但完成帧状态有实质变化（同一帧两次帧计数落点，状态按帧正常推进）不 hold，"
    "记 non_hold_len2。生成/校验：tools/fceux_lag_frames.py；"
    "消费：tools/contract/inputs.py (movie_lag_frames)；规范：docs/spec/gameplay-updates.md。"
)


# ---------------------------------------------------------------- CLI


def cmd_scan(args: argparse.Namespace) -> int:
    inputlog = Path(args.inputlog)
    if not inputlog.is_absolute():
        inputlog = ROOT / inputlog
    raw = Path(args.raw)
    if not raw.is_absolute():
        raw = ROOT / raw
    if not raw.is_file():
        raise SystemExit(f"raw 不存在（先 capture-oracle --raw-only）: {raw}")
    probe_out = Path(args.probe_out) if args.probe_out else Path("/tmp/fceux_lag_probe.jsonl")
    if not args.reuse_probe or not probe_out.is_file():
        print(
            f"[scan] FCEUX 逐帧计数 1..{args.end}（约 6–10 分钟，speedmode=maximum）…",
            file=sys.stderr,
            flush=True,
        )
        capture_probe(inputlog, args.end, probe_out, timeout_s=args.timeout_s)
    rows = parse_probe(probe_out)
    if rows[-1][0] < args.end:
        raise SystemExit(
            f"probe 只到 {rows[-1][0]} 帧（要求 {args.end}）；加 --timeout-s 重跑"
        )
    entry = build_entry(
        inputlog=inputlog, probe_path=probe_out, raw_path=raw, probe_frames=args.end
    )
    table_path = Path(args.out_table) if args.out_table else DEFAULT_TABLE
    if not table_path.is_absolute():
        table_path = ROOT / table_path
    write_table(table_path, entry, note=TABLE_NOTE)
    print(
        f"[scan] probe_frames={entry['probe_frames']} "
        f"slow_iterations={len(entry['slow_iterations'])} "
        f"body_lag={len(entry['lag_frames'])} "
        f"non_hold_len2={len(entry.get('non_hold_len2', []))} "
        f"table={table_path}",
        file=sys.stderr,
        flush=True,
    )
    return 0


def cmd_build(args: argparse.Namespace) -> int:
    inputlog = Path(args.inputlog)
    if not inputlog.is_absolute():
        inputlog = ROOT / inputlog
    raw = Path(args.raw)
    if not raw.is_absolute():
        raw = ROOT / raw
    probe = Path(args.probe)
    if not probe.is_absolute():
        probe = ROOT / probe
    if not raw.is_file():
        raise SystemExit(f"raw 不存在: {raw}")
    rows = parse_probe(probe)
    end = args.end if args.end else rows[-1][0]
    if rows[-1][0] < end:
        raise SystemExit(f"probe 只到 {rows[-1][0]} 帧（要求 {end}）")
    entry = build_entry(
        inputlog=inputlog, probe_path=probe, raw_path=raw, probe_frames=end
    )
    table_path = Path(args.out_table) if args.out_table else DEFAULT_TABLE
    if not table_path.is_absolute():
        table_path = ROOT / table_path
    write_table(table_path, entry, note=TABLE_NOTE)
    print(
        f"[build] slow_iterations={len(entry['slow_iterations'])} "
        f"body_lag={len(entry['lag_frames'])} "
        f"non_hold_len2={len(entry.get('non_hold_len2', []))} table={table_path}",
        file=sys.stderr,
        flush=True,
    )
    return 0


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = ap.add_subparsers(dest="cmd", required=True)
    p_scan = sub.add_parser("scan", help="跑 FCEUX 逐帧计数并写表")
    p_scan.add_argument("--inputlog", required=True)
    p_scan.add_argument("--end", type=int, required=True)
    p_scan.add_argument("--raw", required=True, help="oracle.raw.jsonl（冻结判定用）")
    p_scan.add_argument("--out-table", default=None)
    p_scan.add_argument("--probe-out", default=None)
    p_scan.add_argument("--reuse-probe", action="store_true", help="复用已存在的 probe 文件")
    p_scan.add_argument("--timeout-s", type=int, default=2400)
    p_scan.set_defaults(func=cmd_scan)
    p_build = sub.add_parser("build", help="只分析已有 probe 并写表")
    p_build.add_argument("--probe", required=True)
    p_build.add_argument("--inputlog", required=True)
    p_build.add_argument("--raw", required=True)
    p_build.add_argument("--end", type=int, default=None)
    p_build.add_argument("--out-table", default=None)
    p_build.set_defaults(func=cmd_build)
    args = ap.parse_args(argv)
    return int(args.func(args))


if __name__ == "__main__":
    raise SystemExit(main())
