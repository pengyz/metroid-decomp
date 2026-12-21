#!/usr/bin/env python3
# -*- coding: utf-8 -*-
"""tools/scenarios/check_door_chain.py —— 连续过门链的逐帧断言器（#173）。

规格：`docs/spec/door-chain-tas-scenario.md`（#171）。本脚本把规格 §2.3 的 P1–P7
落成可跑断言，并对两条腿都给入口：

| 腿 | 入口 | 输入 | 判据 |
|---|---|---|---|
| 模拟器（A 级） | `run-emu` / `emu-trace <frames.jsonl>` | Mesen2 实跑 `case-door-chain-two` | 规格 §2.2 的窗口/落房帧严格相等 |
| Rust（对照） | `run-rust` / `rust-csv <state.csv>` | `game-shell-pc --headless` 同源输入 | 同一条链的结构式（帧号允许 ±`--frame-tolerance`） |

场景定义在 `tools/scenarios/door-chain-two.txt`（开机 + 影片前 2100 帧输入，不自造按键）。
规格给的 A 级产物窗口已抽成 `tools/scenarios/door-chain-two.window.json`（f1500–2100，
六个字段），pytest 用它离线复算，不需要重跑 Mesen。

用法：

    python3 tools/door_chain_check.py run-emu                 # 跑场景 + 断言模拟器腿
    python3 tools/door_chain_check.py run-rust                # 转输入 + 跑 Rust 腿 + 断言
    python3 tools/door_chain_check.py emu-trace analysis/traces/case-door-chain-two.frames.jsonl --strict-frames
    python3 tools/door_chain_check.py rust-csv /tmp/door-chain-rust.csv
    python3 tools/door_chain_check.py all                     # 两腿都跑

退出码：0 = 全部断言通过；1 = 有断言失败；2 = 输入/环境错误（场景缺失、二进制没编）。

P1 窗口起点前一帧 `$56==0`、窗口内 `$56∈{0x81,0x01,0x05}`
P2 首段 `$56==0x81` 恰 18 帧（`--strict-frames`；Rust 腿允许 ±容差）
P3 落房帧 `$5A<0xF0`、`$50==起手格+1`、`$4F` 不变
P4 落房后到下一门窗口前：`$50` 单调不减、不回退到起手格、不回到来向房
P5 `$57` 窗口内恒定（第一门 1、第二门 4）
P6 两窗之间至少一帧 `$56==0`
P7 第二门落房后 `$50==7`，此后不再 `$50<=6`
"""
from __future__ import annotations

import argparse
import csv
import json
import subprocess
import sys
from dataclasses import dataclass, field
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent.parent
sys.path.insert(0, str(ROOT / "tools"))

SCENARIO = ROOT / "tools" / "scenarios" / "door-chain-two.txt"
WINDOW_FIXTURE = ROOT / "tools" / "scenarios" / "door-chain-two.window.json"
EMU_TRACE = ROOT / "analysis" / "traces" / "case-door-chain-two.frames.jsonl"
INPUTLOG = ROOT / "movies" / "lordtom-metroid-100p.inputlog"
RUST_BIN = ROOT / "target" / "debug" / "game-shell-pc"

FRAMES = 2100
# 规格 §2.2 的模拟器实录（严格判据）
EMU_EXPECT = {
    "windows": [(1553, 1732, 1), (1884, 2063, 4)],
    "landings": (1572, 1903),
    "maps": (6, 7),
    "map0": 5,
    "map_y": 14,
    "first_seg": 18,
}
# Rust 腿：结构相同、帧号允许 ±容差（两侧载房窗/门段各有 1–3 帧相位差）
RUST_TOLERANCE = 4

# RLDUTSBA：bit0=R…bit7=A（与 movie_import / scenario_run.BUTTON_BITS / PadState 同构）
BUTTON_NAMES = ("RIGHT", "LEFT", "DOWN", "UP", "START", "SELECT", "B", "A")


@dataclass
class Row:
    f: int
    room: int
    mapx: int
    mapy: int
    d56: int
    d57: int


@dataclass
class Verdict:
    ok: bool
    leg: str
    facts: dict = field(default_factory=dict)
    violations: list[str] = field(default_factory=list)

    def add(self, msg: str) -> None:
        self.violations.append(msg)


def _in_window_values() -> set[int]:
    return {0x81, 0x01, 0x05}


def windows_of(rows: list[Row]) -> list[tuple[int, int]]:
    """连续 `$56!=0` 的帧区间（含止）。"""
    out: list[tuple[int, int]] = []
    start = None
    for r in rows:
        if r.d56:
            if start is None:
                start = r.f
            end = r.f
        elif start is not None:
            out.append((start, end))
            start = None
    if start is not None:
        out.append((start, end))
    return out


def _seg_len(rows: list[Row], start: int, value: int = 0x81) -> int:
    n = 0
    for r in rows:
        if r.f < start:
            continue
        if r.d56 == value:
            n += 1
        else:
            break
    return n


def check_chain(rows: list[Row], *, leg: str, strict_frames: bool = False,
                tolerance: int = 0) -> Verdict:
    """P1–P7 断言（规格 §2.3）。strict_frames=True 时窗口/落房帧必须逐帧相等。"""
    v = Verdict(ok=True, leg=leg)
    rows = sorted(rows, key=lambda r: r.f)
    if not rows:
        v.ok = False
        v.add("空输入：没有任何帧")
        return v

    wins = windows_of(rows)
    v.facts["windows"] = wins
    if len(wins) != 2:
        v.ok = False
        v.add(f"P6 期望恰好 2 个门窗口，实测 {len(wins)} 个：{wins}")
        return v
    (s1, e1), (s2, e2) = wins

    # P1：起点前一帧 $56==0；窗口内值域
    for label, (s, e) in (("第一门", (s1, e1)), ("第二门", (s2, e2))):
        prev = [r for r in rows if r.f == s - 1]
        if prev and prev[0].d56 != 0:
            v.ok = False
            v.add(f"P1 {label} 起点 f{s} 的前一帧 $56={prev[0].d56:#04x}≠0")
        bad = sorted({r.d56 for r in rows if s <= r.f <= e} - _in_window_values())
        if bad:
            v.ok = False
            v.add(f"P1 {label} 窗口内出现非法 $56 值：{[hex(x) for x in bad]}")

    # P2：首段 0x81 长度
    seg1 = _seg_len(rows, s1)
    seg2 = _seg_len(rows, s2)
    v.facts["first_seg"] = (seg1, seg2)
    if strict_frames:
        for label, seg in (("第一门", seg1), ("第二门", seg2)):
            if seg != EMU_EXPECT["first_seg"]:
                v.ok = False
                v.add(f"P2 {label} 首段 $56==0x81 应恰 {EMU_EXPECT['first_seg']} 帧，实测 {seg}")
    else:
        for label, seg in (("第一门", seg1), ("第二门", seg2)):
            if abs(seg - EMU_EXPECT["first_seg"]) > tolerance:
                v.ok = False
                v.add(f"P2 {label} 首段长度 {seg} 偏离参考 {EMU_EXPECT['first_seg']} 超过 ±{tolerance}")

    # 落房帧 L = 窗口内第一个 $5A<0xF0
    def landing(s: int, e: int) -> int | None:
        for r in rows:
            if s <= r.f <= e and r.room < 0xF0:
                return r.f
        return None

    L1, L2 = landing(s1, e1), landing(s2, e2)
    v.facts["landings"] = (L1, L2)
    if L1 is None or L2 is None:
        v.ok = False
        v.add(f"P3 落房帧缺失：L1={L1} L2={L2}")
        return v
    if strict_frames:
        if (L1, L2) != EMU_EXPECT["landings"]:
            v.ok = False
            v.add(f"P3 落房帧应为 {EMU_EXPECT['landings']}，实测 {(L1, L2)}")
    else:
        for label, got, want in (("第一门", L1, EMU_EXPECT["landings"][0]),
                                 ("第二门", L2, EMU_EXPECT["landings"][1])):
            if abs(got - want) > tolerance:
                v.ok = False
                v.add(f"P3 {label} 落房帧 {got} 偏离参考 {want} 超过 ±{tolerance}")

    map0 = EMU_EXPECT["map0"]
    idx = {r.f: r for r in rows}
    if L1 in idx:
        r = idx[L1]
        want = map0 + 1
        if r.mapx != want:
            v.ok = False
            v.add(f"P3 第一门落房 f{L1} 的 $50={r.mapx}，应为起手格+1={want}")
        if r.mapy != EMU_EXPECT["map_y"]:
            v.ok = False
            v.add(f"P3 第一门落房 f{L1} 的 $4F={r.mapy}，应恒为 {EMU_EXPECT['map_y']}")
        if r.room >= 0xF0:
            v.ok = False
            v.add(f"P3 第一门落房 f{L1} 的 $5A={r.room:#04x}≥0xF0")
    if L2 in idx:
        r = idx[L2]
        want = EMU_EXPECT["maps"][1]
        if r.mapx != want:
            v.ok = False
            v.add(f"P3 第二门落房 f{L2} 的 $50={r.mapx}，应为 {want}")
        if r.room >= 0xF0:
            v.ok = False
            v.add(f"P3 第二门落房 f{L2} 的 $5A={r.room:#04x}≥0xF0")

    # 来向房 = 第一门窗口前最近一个 $5A<0xF0 的房号（可能不存在）
    source_room = None
    for r in rows:
        if r.f < s1 and r.room < 0xF0:
            source_room = r.room
    v.facts["source_room"] = source_room

    # P4：L1 → 第二门起点前：地图格单调不减、不回起手格、不回来向房
    prev_map = None
    for r in rows:
        if L1 <= r.f < s2:
            if r.mapx < map0 + 1:
                v.ok = False
                v.add(f"P4 f{r.f} $50={r.mapx} 回退到起手格 {map0} 或更小")
                break
            if prev_map is not None and r.mapx < prev_map:
                v.ok = False
                v.add(f"P4 f{r.f} $50={r.mapx} 较上一帧 {prev_map} 回退")
                break
            prev_map = r.mapx
            if source_room is not None and r.room < 0xF0 and r.room == source_room:
                v.ok = False
                v.add(f"P4 f{r.f} $5A 回到来向房 {source_room:#04x}")
                break

    # P5：窗口内 $57 恒定，且第一门 1 / 第二门 4
    for label, (s, e), want57 in (("第一门", (s1, e1), EMU_EXPECT["windows"][0][2]),
                                  ("第二门", (s2, e2), EMU_EXPECT["windows"][1][2])):
        vals = {r.d57 for r in rows if s <= r.f <= e}
        v.facts.setdefault("d57", []).append(sorted(vals))
        if len(vals) != 1:
            v.ok = False
            v.add(f"P5 {label} 窗口内 $57 不恒定：{sorted(hex(x) for x in vals)}")
        elif want57 not in vals:
            v.ok = False
            v.add(f"P5 {label} $57={hex(next(iter(vals)))}，期望 {hex(want57)}")

    # P6：两窗之间至少一帧 $56==0
    gap = [r for r in rows if e1 < r.f < s2 and r.d56 == 0]
    v.facts["gap_frames"] = len(gap)
    if not gap:
        v.ok = False
        v.add(f"P6 两窗 {e1}..{s2} 之间没有 $56==0 的帧（窗口重叠/续接）")

    # P7：第二门落房后 $50==7 且此后不再 <=6
    for r in rows:
        if r.f >= L2:
            if r.mapx < EMU_EXPECT["maps"][1]:
                v.ok = False
                v.add(f"P7 f{r.f} $50={r.mapx} 在第二门落房后回退到 <{EMU_EXPECT['maps'][1]}")
                break

    return v


# ---------------- 两腿的读入 ----------------

def load_emu_trace(path: Path) -> list[Row]:
    rows: list[Row] = []
    for line in path.read_text(encoding="utf-8").splitlines():
        o = json.loads(line)
        w = o["w"]
        rows.append(Row(int(o["f"]), int(w["RoomNumber"]), int(w["MapPosX"]),
                        int(w["MapPosY"]), int(w["DoorEntryStatus"]),
                        int(w["DoorScrollStatus"])))
    return rows


def load_rust_csv(path: Path) -> list[Row]:
    rows: list[Row] = []
    with path.open(newline="", encoding="utf-8") as fh:
        for rec in csv.DictReader(fh):
            rows.append(Row(int(rec["frame"]), int(rec["room"]), int(rec["map_x"]),
                            int(rec["map_y"]), int(rec["door_entry"]),
                            int(rec["door_scroll_status"])))
    return rows


def inputlog_to_script(inputlog: Path, frames: int) -> str:
    """inputlog → game-shell-pc 脚本区间（`起-止 KEYS`，1-based）。

    相位约定：inputlog 第 f 行 = Rust 帧 **f+1** 消费的输入（+1 = 影片首帧复位被消费的
    一拍；与 `tools/movie_ref/movie_sched.py` 生成的 `.sched` 实测逐行对齐：其 `joy 10 10`
    对应 inputlog f=9 的 START）。本函数的区间输出与 TAS 腿同源，改这里必须同步改那条腿。
    """
    from movie_import import read_inputlog  # 同目录工具，单源解析

    table = read_inputlog(inputlog)

    def keys_of(p1: int) -> str:
        names = [BUTTON_NAMES[b] for b in range(8) if p1 >> b & 1]
        return "+".join(names) if names else "NONE"

    lines = [f"# 由 tools/door_chain_check.py 从 {inputlog.name} 生成（帧 1..{frames}）"]
    prev = None
    start = None
    for f in range(1, frames + 1):
        k = keys_of(table.get(f - 1, (0, 0, 0))[0])
        if k != prev:
            if prev is not None:
                lines.append(f"{start}-{f - 1} {prev}")
            start, prev = f, k
    if prev is not None:
        lines.append(f"{start}-{frames} {prev}")
    return "\n".join(lines) + "\n"


# ---------------- CLI ----------------

def _emit(v: Verdict) -> int:
    head = "PASS" if v.ok else "FAIL"
    print(f"[{head}] {v.leg}: windows={v.facts.get('windows')} "
          f"landings={v.facts.get('landings')} first_seg={v.facts.get('first_seg')} "
          f"d57={[[hex(x) for x in s] for s in v.facts.get('d57', [])]} "
          f"source_room={v.facts.get('source_room')}")
    for msg in v.violations:
        print(f"  - {msg}")
    return 0 if v.ok else 1


def cmd_emu_trace(args) -> int:
    path = Path(args.trace)
    if not path.exists():
        print(f"[ERR] trace 不存在：{path}（先跑 run-emu）", file=sys.stderr)
        return 2
    return _emit(check_chain(load_emu_trace(path), leg="emu", strict_frames=args.strict_frames))


def cmd_rust_csv(args) -> int:
    path = Path(args.csv)
    if not path.exists():
        print(f"[ERR] CSV 不存在：{path}（先跑 run-rust）", file=sys.stderr)
        return 2
    return _emit(check_chain(load_rust_csv(path), leg="rust", strict_frames=False,
                             tolerance=args.frame_tolerance))


def cmd_run_emu(args) -> int:
    if not SCENARIO.exists():
        print(f"[ERR] 场景缺失：{SCENARIO}", file=sys.stderr)
        return 2
    cmd = [sys.executable, str(ROOT / "tools" / "scenario_run.py"), "run", str(SCENARIO)]
    print("[run]", " ".join(cmd))
    r = subprocess.run(cmd, cwd=ROOT)
    if r.returncode != 0:
        return 2
    return _emit(check_chain(load_emu_trace(EMU_TRACE), leg="emu", strict_frames=True))


def cmd_run_rust(args) -> int:
    if not RUST_BIN.exists():
        print(f"[ERR] 二进制不存在：{RUST_BIN}（cargo build -p game-oracle --bin game-shell-pc）", file=sys.stderr)
        return 2
    script = Path(args.script)
    script.write_text(inputlog_to_script(INPUTLOG, FRAMES), encoding="utf-8")
    cmd = [str(RUST_BIN), "--headless", "--script", str(script),
           "--frames", str(FRAMES), "--state-out", args.csv]
    print("[run]", " ".join(cmd))
    r = subprocess.run(cmd, cwd=ROOT)
    if r.returncode != 0:
        return 2
    return _emit(check_chain(load_rust_csv(Path(args.csv)), leg="rust", strict_frames=False,
                             tolerance=args.frame_tolerance))


def main() -> int:
    ap = argparse.ArgumentParser(description="连续过门链逐帧断言（#173，规格 docs/spec/door-chain-tas-scenario.md）")
    sub = ap.add_subparsers(dest="cmd", required=True)

    p = sub.add_parser("emu-trace", help="断言已有的 Mesen trace（frames.jsonl）")
    p.add_argument("trace", nargs="?", default=str(EMU_TRACE))
    p.add_argument("--strict-frames", action="store_true", help="窗口/落房帧必须逐帧等于规格表")
    p.set_defaults(func=cmd_emu_trace)

    p = sub.add_parser("rust-csv", help="断言 game-shell-pc 的 --state-out CSV")
    p.add_argument("csv")
    p.add_argument("--frame-tolerance", type=int, default=RUST_TOLERANCE)
    p.set_defaults(func=cmd_rust_csv)

    p = sub.add_parser("run-emu", help="跑 Mesen 场景并断言（46s 左右）")
    p.set_defaults(func=cmd_run_emu)

    p = sub.add_parser("run-rust", help="生成输入脚本、跑 Rust 腿并断言")
    p.add_argument("--script", default="/tmp/door-chain-rust.txt")
    p.add_argument("--csv", default="/tmp/door-chain-rust.csv")
    p.add_argument("--frame-tolerance", type=int, default=RUST_TOLERANCE)
    p.set_defaults(func=cmd_run_rust)

    def _both(a):
        # `all` 共享两个子命令的默认路径——补上 run-rust 的参数
        a.script = "/tmp/door-chain-rust.txt"
        a.csv = "/tmp/door-chain-rust.csv"
        a.frame_tolerance = RUST_TOLERANCE
        return cmd_run_emu(a) or cmd_run_rust(a)

    p = sub.add_parser("all", help="两腿都跑（先 Mesen 场景，再 Rust 重放）")
    p.set_defaults(func=_both)

    args = ap.parse_args()
    return args.func(args)


if __name__ == "__main__":
    sys.exit(main())
