#!/usr/bin/env python3
"""T1 可玩门：一条命令从冷启动跑到结局，按 T1 不变量判定 PASS/FAIL/UNREACHED。

判定依据（#521 T1 口径，不做截图肉眼判断）：
- `AtEnding`（$6883）!= 0：结局场景已开始；
- `EndingType`（$6872）∈ 1..=5：结局档位合法；
- PASS = 结局开始且档位合法；FAIL = 结局开始但档位非法；UNREACHED = 帧预算内未进入结局。

输入：`--inputlog`（movie_import 产物的 `p1 p2 cmd` 每帧一行），内部生成 `rust_screenshot`
调度表并跑 Rust 单腿；`--state-out` JSONL 的 `w.wram` 是 `$6000-$7FFF` 8192 B，直接读寄存器。

用法：
  python3 tools/playable_gate.py --inputlog movies/lordtom-metroid-100p.inputlog
  python3 tools/playable_gate.py --inputlog movies/lordtom-metroid-100p.inputlog --frames 600   # 负例：截断
退出码：0=PASS，1=FAIL，2=UNREACHED（含超时/崩溃，stderr 给 rc 与最后帧），3=输入/环境错误。
"""

from __future__ import annotations

import argparse
import json
import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent

# 寄存器（refs/m1disasm/SRC/constants_ram.asm: ATENDING、ENDINGTYPE）
AT_ENDING = 0x6883
ENDING_TYPE = 0x6872
IS_CREDITS = 0x007B
WRAM_BASE = 0x6000

ENDING_TYPES = range(1, 6)


def read_inputlog(path: Path) -> dict[int, int]:
    """返回 {帧号(1-based): p1 键位字节}；只取 p1（TAS 录像 p2 恒空）。"""
    table: dict[int, int] = {}
    frame = 0
    for raw in path.read_text(encoding="utf-8").splitlines():
        line = raw.strip()
        if not line or line.startswith("#"):
            continue
        parts = line.split()
        frame += 1
        try:
            table[frame] = int(parts[0], 16)
        except (ValueError, IndexError) as exc:  # 不吞错：报文并定位行号
            raise ValueError(f"{path}:{frame + 1}: 无法解析 p1 hex（{line!r}）") from exc
    return table


def build_schedule(table: dict[int, int], frames: int, name: str) -> str:
    """生成 rust_screenshot --schedule 文本；joy 只在值变化帧写（与 replay 的压缩口径一致）。"""
    lines = [f"name {name}", f"frames {frames}"]
    prev = 0
    for f in range(1, frames + 1):
        v = table.get(f, 0)
        if v != prev:
            lines.append(f"joy {f} 0x{v:02X}")
            prev = v
    if len(lines) == 2:  # 全程零输入也允许：空跑结果由判定负责，不在此静默通过
        lines.append("joy 1 0x00")
    return "\n".join(lines) + "\n"


def wram_byte(wram_hex: str, addr: int) -> int:
    idx = addr - WRAM_BASE
    return int(wram_hex[idx * 2: idx * 2 + 2], 16)


def verdict_from_states(state_path: Path) -> dict:
    """逐帧读 AtEnding/EndingType，返回首证据帧与判定（PASS/FAIL/UNREACHED）。"""
    first_ending = None
    last_frame = 0
    bad_type = None
    credits_seen = False
    with state_path.open("r", encoding="utf-8") as fh:
        for line in fh:
            line = line.strip()
            if not line:
                continue
            obj = json.loads(line)
            last_frame = int(obj.get("f", last_frame))
            wram = obj.get("w", {}).get("wram")
            zp = obj.get("w", {}).get("zp")
            if not wram or not zp:
                raise ValueError(f"状态行缺 w.wram/zp（f={last_frame}）——不是 rust_screenshot 产物")
            at_ending = wram_byte(wram, AT_ENDING)
            ending_type = wram_byte(wram, ENDING_TYPE)
            credits = int(zp[IS_CREDITS * 2: IS_CREDITS * 2 + 2], 16)
            credits_seen = credits_seen or credits != 0
            if at_ending != 0:
                if first_ending is None:
                    first_ending = {"frame": last_frame, "at_ending": at_ending,
                                    "ending_type": ending_type, "is_credits": credits}
                if ending_type not in ENDING_TYPES and bad_type is None:
                    bad_type = {"frame": last_frame, "ending_type": ending_type}
    if first_ending is None:
        return {"verdict": "UNREACHED", "first_ending": None, "last_frame": last_frame,
                "credits_seen": credits_seen}
    if bad_type is not None:
        return {"verdict": "FAIL", "first_ending": first_ending, "bad_ending_type": bad_type,
                "last_frame": last_frame, "credits_seen": credits_seen}
    return {"verdict": "PASS", "first_ending": first_ending, "last_frame": last_frame,
            "credits_seen": credits_seen}


def run_rust(inputlog: Path, frames: int, timeout: int, workdir: Path) -> tuple[int, Path, str]:
    table = read_inputlog(inputlog)
    sched = workdir / "playable.sched"
    sched.write_text(build_schedule(table, frames, inputlog.stem), encoding="utf-8")
    states = workdir / "states.jsonl"
    shots = workdir / "shots"
    shots.mkdir(exist_ok=True)
    binary = ROOT / "target/release/rust_screenshot"
    if binary.exists():
        cmd = [str(binary)]
    else:
        cmd = ["cargo", "run", "-q", "--release", "-p", "game-oracle", "--bin", "rust_screenshot", "--"]
    cmd += ["--schedule", str(sched), "--out", str(shots), "--state-out", str(states)]
    try:
        proc = subprocess.run(cmd, cwd=ROOT, capture_output=True, text=True, timeout=timeout)
    except subprocess.TimeoutExpired as exc:
        return 124, states, f"超时 {timeout}s（最后帧见 states）: {exc}"
    tail = (proc.stderr or "").strip().splitlines()
    return proc.returncode, states, ("\n".join(tail[-3:]) if tail else "")


def last_frame_of(state_path: Path) -> int | None:
    if not state_path.exists():
        return None
    last = None
    with state_path.open("r", encoding="utf-8") as fh:
        for line in fh:
            if line.strip():
                last = json.loads(line).get("f", last)
    return last


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description="T1 可玩门：冷启动跑结局并按不变量判定")
    ap.add_argument("--inputlog", type=Path,
                    default=ROOT / "movies/lordtom-metroid-100p.inputlog")
    ap.add_argument("--frames", type=int, default=None, help="帧预算（默认取 inputlog 的 frames 头，缺省 120540）")
    ap.add_argument("--timeout", type=int, default=1800, help="整条命令墙钟上限（秒）")
    ap.add_argument("--workdir", type=Path, default=None, help="中间产物目录（默认临时目录，命令后保留路径打印）")
    args = ap.parse_args(argv)

    if not args.inputlog.exists():
        print(f"[playable] 输入 log 不存在: {args.inputlog}", file=sys.stderr)
        return 3
    frames = args.frames
    if frames is None:
        frames = 120540
        for line in args.inputlog.read_text(encoding="utf-8").splitlines()[:12]:
            if line.startswith("# frames "):
                frames = int(line.split()[2])
                break

    workdir = args.workdir or Path(tempfile.mkdtemp(prefix="playable-542-"))
    workdir.mkdir(parents=True, exist_ok=True)
    rc, states, detail = run_rust(args.inputlog, frames, args.timeout, workdir)
    if rc != 0:
        print(json.dumps({"verdict": "UNREACHED", "rc": rc, "frames": frames,
                          "last_frame": last_frame_of(states), "detail": detail,
                          "workdir": str(workdir)}, ensure_ascii=False))
        return 2
    try:
        result = verdict_from_states(states)
    except ValueError as exc:
        print(json.dumps({"verdict": "UNREACHED", "rc": rc, "frames": frames,
                          "detail": f"状态解析失败: {exc}", "workdir": str(workdir)},
                         ensure_ascii=False))
        return 2
    result.update({"rc": rc, "frames": frames, "workdir": str(workdir)})
    print(json.dumps(result, ensure_ascii=False))
    return {"PASS": 0, "FAIL": 1, "UNREACHED": 2}[result["verdict"]]


if __name__ == "__main__":
    raise SystemExit(main())
