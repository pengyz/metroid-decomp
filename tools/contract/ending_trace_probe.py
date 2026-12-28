#!/usr/bin/env python3
"""M10 结局链 FCEUX 探针：逐帧 $002D FrameCount / $001F TitleRoutine / $0300 采样，并跟踪 $0300 写入 PC。

用于复现 `docs/findings/placement-provision-known-gaps.md` 已知差 17/18 的证据：

  - 已知差 17：FCEUX `$002D FrameCount` 冻结 12 帧（f1249–f1260）——f1249 TitleRoutine 排入 EndGame，
    f1250–f1255 为 BankInit/标题 GFX 载入、f1256–f1260 为 EndGame 入口的 LoadEndGFX/ClearAll（f1256 起执行）。
  - 已知差 18：`EndGame 00:9AA7` 每帧 `jsr LoadEndStarSprites`，向 `SpriteRAM.28`($0270)
    写 0x9C 字节，覆盖 Objects 槽 0（`$0300..$030B`）→ `$0300`=0x7C → 合同 `player.action`='other'。

用法（仓库根目录）：

    python3 tools/contract/ending_trace_probe.py --out-dir /tmp/ending-trace

输出：

  - `<out-dir>/raw.jsonl`      每帧 `{"f": <场景帧>, "v": {"002d": fc, "001f": tr, "0300": status}}`
  - `<out-dir>/watch300.txt`   `$0300` 每次写入：`f=<场景帧> a=0300 sz=<写入宽度> v=<写入值> pc=<PC>`
  - stdout                     关键帧表（f1245..f1265）与冻结/写跟踪摘要

本脚本只读（不改仓库文件；临时 case 写在 `<out-dir>`），FCEUX 调用走 `oracle_driver.run_fceux_lua`。
"""

from __future__ import annotations

import argparse
import json
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "tools"))
sys.path.insert(0, str(ROOT / "tools" / "contract"))


def _truncate_case(src: str, end_frame: int) -> str:
    """把 case 截到 end_frame 帧：改 frames 行并把超出尾帧的 a-b 区间钳到 end_frame。"""
    out_lines: list[str] = []
    for line in src.splitlines():
        parts = line.split()
        if parts and parts[0] == "frames":
            parts = ["frames", str(end_frame)]
        else:
            for i, tok in enumerate(parts):
                if "-" in tok and tok.replace("-", "").isdigit():
                    a, b = tok.split("-", 1)
                    if int(b) > end_frame:
                        parts[i] = f"{a}-{end_frame}"
        out_lines.append(" ".join(parts))
    return "\n".join(out_lines) + "\n"


def _parse_raw(path: Path, base_raw: int) -> list[tuple[int, dict[str, int]]]:
    out: list[tuple[int, dict[str, int]]] = []
    for line in path.read_text().splitlines():
        if not line.strip():
            continue
        rec = json.loads(line)
        frame = int(rec["f"]) + base_raw
        out.append((frame, {str(k).lower(): int(v) for k, v in rec["v"].items()}))
    return sorted(out, key=lambda e: e[0])


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--out-dir", default="/tmp/ending-trace")
    ap.add_argument("--end-frame", type=int, default=1270)
    ap.add_argument("--skip-run", action="store_true", help="只解析已有 raw.jsonl/watch300.txt")
    args = ap.parse_args()

    import fceux_capture
    from contract import oracle_driver

    out = Path(args.out_dir)
    out.mkdir(parents=True, exist_ok=True)
    scenarios = json.loads((ROOT / "data/contract/scenarios.json").read_text())
    spec = next(s for s in scenarios["scenarios"] if s["id"] == "place-room-ending-slice")
    spec = dict(spec)
    spec["input"] = dict(spec["input"])

    case_src = (ROOT / spec["input"]["file"]).read_text()
    case_short = out / f"ending-case-{args.end_frame}.txt"
    case_short.write_text(_truncate_case(case_src, args.end_frame))
    spec["input"]["file"] = str(case_short)
    spec["input"]["end_frame"] = args.end_frame

    inputs = oracle_driver.prepare_capture_inputs(spec, repo_root=ROOT)
    raw_path = out / "raw.jsonl"
    watch_path = out / "watch300.txt"
    if not args.skip_run:
        raw_path.unlink(missing_ok=True)
        watch_path.unlink(missing_ok=True)
        raw_win = fceux_capture._win_path(str(raw_path))
        lua = oracle_driver.build_capture_lua(inputs, [0x2D, 0x1F, 0x300], raw_win)
        watch_win = fceux_capture._win_path(str(watch_path))
        hook = (
            "local curf=0\n"
            f"local wf=io.open({json.dumps(watch_win)},\"w\")\n"
            "memory.registerwrite(0x300, function(a,sz,v) "
            "local vv = v; if vv == nil then vv = memory.readbyte(a) end "
            "wf:write(string.format(\"f=%d a=%04X sz=%d v=%d pc=%04X\\n\", curf, a, sz, vv, memory.getregister(\"pc\"))) "
            "wf:flush() end)\n"
        )
        lua = hook + lua
        lua = lua.replace("  emu.frameadvance()", "  curf=f\n  emu.frameadvance()", 1)
        oracle_driver.run_fceux_lua(lua, repo_root=ROOT, timeout_s=600)

    raws = _parse_raw(raw_path, inputs.base_raw if hasattr(inputs, "base_raw") else 0)
    # locate freeze runs of FrameCount
    print("frame  fc  tr  status300")
    for frame, v in raws:
        if 1245 <= frame <= 1265:
            print(f"{frame:5d} {v.get('002d', -1):3d} {v.get('001f', -1):3d} {v.get('0300', -1):4d}")
    runs: list[tuple[int, int, int]] = []
    prev = None
    prev_frame = None
    for frame, v in raws:
        fc = v.get("002d")
        if prev is not None and fc == prev and frame >= 1000:
            if runs and runs[-1][1] == fc and runs[-1][2] == prev_frame:
                runs[-1] = (runs[-1][0], fc, frame)
            else:
                runs.append((prev_frame, fc, frame))
        prev = fc
        prev_frame = frame
    print("fc constant runs (>=1000):", [(a, b, c) for a, b, c in runs])
    first_7c = next((f for f, v in raws if v.get("0300") == 0x7C), None)
    print("first frame with $0300=0x7C:", first_7c)
    if watch_path.exists():
        pcs: dict[str, int] = {}
        lines = [ln for ln in watch_path.read_text().splitlines() if ln.strip()]
        for ln in lines:
            pc = ln.rsplit("pc=", 1)[-1].strip().upper()
            pcs[pc] = pcs.get(pc, 0) + 1
        print("watch300 writes:", len(lines), "pcs:", pcs)
        for ln in lines[:5]:
            print("  ", ln)
        if lines:
            print("   ...")
            print("  ", lines[-1])
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
