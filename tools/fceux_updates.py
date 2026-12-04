#!/usr/bin/env python3
"""FCEUX 原生「游戏更新轴」提取（#363）。

机制移植自 GuardicGaidenRemake 的 ADR（docs/findings/tas-update-boundary-adr.md），
边界锚点必须由本 ROM 自己实测（不照抄 $D68A / -1）：

- 候选边界（均用 `memory.registerexec` 逐指令计数）：
  C0BC MainLoop 入口 / C114 GoMainRoutine 入口 / C0C5 `INC $2D`（一次迭代完成）/ C265 ReadJoyPads RTS。
- 采用：**C0C5 且同帧已见 C0BC**（caller 白名单=MainLoop 路径；`$1D==0` 且 `$1E==3` 时算 gameplay 更新）。
  理由：C0C5 是 `INC FrameCount` 的唯一写点（seed bank07:C0C5），一次迭代=一次更新；
  C265 是 NMI 输入采样返回，lag 帧可同帧多次（实测 300 帧 562 次），不能当更新。
- 输入相位 `NATIVE_TO_INPUT_OFFSET` 由本 ROM 实测选定（候选 -2..0，与帧内输入比对）。
- boot prelude：首条 gameplay 更新前的输入帧显式排除并计数。
- fail-closed：同帧多条更新、C0C5 无 C0BC、边界倒序、输入缺帧、未知 caller/无证据间隔 → rc=2 或 ambiguities[]。

用法：
    python3 tools/fceux_updates.py capture --frames 1200 --out analysis/verify/363/lv1200
    python3 tools/fceux_updates.py analyze --dir analysis/verify/363/lv1200 --out updates.json
退出码：0 成功；2 fail-closed（输入/结构/一致性）。
"""
from __future__ import annotations

import argparse
import hashlib
import json
import os
import shutil
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
FCEUX_SHA = "6d5129bbf0e71fed54347583c024a04d671ebcbbd8bd52e5ab7b7d74beac013d"
FORMAT = "metroid-gameplay-updates-v1"

LUA = r"""
local out = os.getenv("OUT")
local maxf = tonumber(os.getenv("MAXF") or "1200")
local f = io.open(out, "w")
local frame = 0
local seen = {}
local function hit(name, pc)
  local fc = memory.readbyte(0x2D)
  local gm = memory.readbyte(0x1D)
  local mr = memory.readbyte(0x1E)
  local joy = memory.readbyte(0x14)
  local load = memory.readbyte(0x1A)
  f:write(string.format("H %s %d %d %d %d %d %d\n", name, frame, gm, mr, fc, joy, load))
  if name == "C0BC" then seen[frame] = true end
end
memory.registerexec(0xC0BC, function() hit("C0BC", 0xC0BC) end)
memory.registerexec(0xC114, function() hit("C114", 0xC114) end)
memory.registerexec(0xC0C5, function() hit("C0C5", 0xC0C5) end)
memory.registerexec(0xC265, function() hit("C265", 0xC265) end)
emu.registerafter(function()
  frame = frame + 1
  f:write(string.format("F %d %d %d %d %d %d\n", frame,
    memory.readbyte(0x1D), memory.readbyte(0x1E), memory.readbyte(0x2D),
    memory.readbyte(0x14), memory.readbyte(0x1A)))
  if frame >= maxf then f:close(); os.exit(0) end
end)
"""


def _win(p: Path) -> str:
    return "Z:" + str(Path(p).resolve()).replace("/", "\\")


def _find_fceux(override: str | None) -> Path:
    if override:
        p = Path(override)
        if not p.is_file():
            raise SystemExit(f"--fceux 不存在: {p}")
        return p
    p = ROOT / "analysis/traces/fceux-poc/fceux223.exe"
    if not p.is_file():
        raise SystemExit("找不到 FCEUX 2.2.3（analysis/traces/fceux-poc/fceux223.exe）")
    return p


def run_capture(frames: int, out_dir: Path, movie: Path, rom: Path, fceux: Path) -> Path:
    out_dir.mkdir(parents=True, exist_ok=True)
    lua = out_dir / "updates.lua"
    lua.write_text(LUA, encoding="utf-8")
    events = out_dir / "events.txt"
    env = dict(os.environ, WINEDEBUG="-all", OUT=_win(events), MAXF=str(frames))
    if not shutil.which("xvfb-run") or not shutil.which("wine"):
        raise SystemExit("缺 xvfb-run 或 wine")
    argv = ["xvfb-run", "-a", "wine", str(fceux),
            "-nothrottle", "-pause", "0", "-readonly", "1",
            "-playmovie", _win(movie), "-lua", _win(lua), _win(rom)]
    r = subprocess.run(argv, env=env, cwd=str(out_dir))
    if r.returncode != 0:
        raise SystemExit(f"FCEUX 运行失败 rc={r.returncode}")
    if not events.is_file():
        raise SystemExit(f"未产出 events：{events}")
    return events


def parse_events(text: str) -> tuple[list[dict], list[dict]]:
    hits, frames = [], []
    for ln in text.splitlines():
        p = ln.split()
        if not p:
            continue
        if p[0] == "H" and len(p) == 8:
            hits.append({"name": p[1], "frame": int(p[2]), "gm": int(p[3]),
                         "mr": int(p[4]), "fc": int(p[5]), "joy": int(p[6]), "load": int(p[7])})
        elif p[0] == "F" and len(p) == 7:
            frames.append({"frame": int(p[1]), "gm": int(p[2]), "mr": int(p[3]),
                           "fc": int(p[4]), "joy": int(p[5]), "load": int(p[6])})
        else:
            raise SystemExit(f"events 行格式非法：{ln!r}")
    if not frames:
        raise SystemExit("events 无 F 行（帧循环缺失）")
    fs = [x["frame"] for x in frames]
    if fs != list(range(1, len(frames) + 1)):
        raise SystemExit("F 行帧号非连续递增（fail-closed）")
    return hits, frames


def per_frame_counts(hits: list[dict], candidate: str, n: int) -> list[int]:
    c = [0] * (n + 1)
    for h in hits:
        if h["name"] == candidate and 1 <= h["frame"] <= n:
            c[h["frame"]] += 1
    return c


def choose_boundary(hits: list[dict], n: int) -> dict:
    cands = {}
    for name in ("C0BC", "C114", "C0C5", "C265"):
        c = per_frame_counts(hits, name, n)
        cands[name] = {
            "hits": sum(c),
            "frames_with_hits": sum(1 for x in c[1:] if x),
            "max_per_frame": max(c),
            "multi_frame_count": sum(1 for x in c[1:] if x > 1),
        }
    # 采用 C0C5：按「入口-完成」配对（一次迭代可跨帧边界：C0BC 在 f-1、C0C5 在 f）
    c5 = per_frame_counts(hits, "C0C5", n)
    if any(x > 1 for x in c5[1:]):
        raise SystemExit("C0C5 同帧多次（同帧多边界）→ fail-closed")
    pending = 0
    bad = []
    for h in sorted(hits, key=lambda x: (x["frame"], x["name"] != "C0BC")):
        if h["name"] == "C0BC":
            pending += 1
        elif h["name"] == "C0C5":
            if pending == 0:
                bad.append(h["frame"])
            else:
                pending -= 1
    if bad or pending:
        raise SystemExit(f"C0C5 无未消费的 C0BC 入口（未知 caller）帧={bad[:5]} pending={pending} → fail-closed")
    return {
        "chosen": "C0C5",
        "edge": "07:C0C5 INC $2D（MainLoop 迭代完成；唯一写点 seed bank07:C0C5）",
        "caller_whitelist": ["07:C0BC MainLoop"],
        "candidates": cands,
    }


def _inputlog_joys(path: Path, n: int) -> list[int]:
    vals = []
    for ln in path.read_text(encoding="utf-8").splitlines():
        ln = ln.strip()
        if not ln or ln.startswith("#"):
            continue
        vals.append(int(ln.split()[0], 16))
        if len(vals) >= n:
            break
    return vals


def pick_offset(updates: list[dict], frames: list[dict], inputlog: Path | None) -> tuple[int, dict]:
    """输入相位：用**变更边**对齐，不用恒值帧（恒值会把所有偏移都算成 100%）。

    口径：取逐帧 `$14` 与上一帧不同、且前后都非 0xFF 的帧（boot 未初始化读），
    要求 `joy(F) == inputlog[F+off-1]` 的边命中率 ≥0.95；最优边数并列 → fail-closed。
    """
    if inputlog is None:
        return 0, {"matchFraction": None, "edges": 0, "note": "无 inputlog：退回 0（低证据）"}
    vals = _inputlog_joys(inputlog, len(frames) + 4)
    joy = {x["frame"]: x["joy"] for x in frames}
    edges = [f for f in sorted(joy) if f > 1 and joy[f] != 0xFF and joy[f - 1] != 0xFF
             and joy[f] != joy[f - 1]]
    if len(edges) < 3:
        raise SystemExit(f"输入变更边不足（{len(edges)} 条）→ 相位不可判（fail-closed）")
    scores = {}
    for off in (-2, -1, 0, 1, 2):
        hit = sum(1 for f in edges if 0 <= f + off - 1 < len(vals) and joy[f] == vals[f + off - 1])
        scores[off] = hit
    best = max(scores.values())
    winners = [o for o, h in scores.items() if h == best]
    if len(winners) != 1:
        raise SystemExit(f"输入相位并列（{scores}）→ fail-closed")
    off = winners[0]
    frac = best / len(edges)
    if frac < 0.95:
        raise SystemExit(f"输入相位不可判（off={off} {best}/{len(edges)}={frac:.3f}）→ fail-closed")
    return off, {"matchFraction": round(frac, 4), "edges": len(edges), "scores": scores,
                 "inputlog": str(inputlog),
                 "note": "变更边对齐：joy(F)==inputlog[F+off-1]"}


def build_updates(events_text: str, inputlog: Path | None = None) -> dict:
    hits, frames = parse_events(events_text)
    n = len(frames)
    boundary = choose_boundary(hits, n)
    # gameplay 更新 = C0C5 命中时 gm==0 且 mr==3
    ups = [h for h in hits if h["name"] == "C0C5" and h["gm"] == 0 and h["mr"] == 3]
    ups.sort(key=lambda h: h["frame"])
    if len({u["frame"] for u in ups}) != len(ups):
        raise SystemExit("同帧多条 gameplay 更新 → fail-closed")
    if [u["frame"] for u in ups] != sorted(u["frame"] for u in ups):
        raise SystemExit("边界倒序 → fail-closed")
    for u in ups:
        u["nativeFrame"] = u["frame"]
    if ups:
        off, off_evidence = pick_offset(ups, frames, inputlog)
    else:
        off, off_evidence = 0, {"matchFraction": None, "edges": 0}
    for i, u in enumerate(ups, 1):
        u["update"] = i
        u["sourceFrame"] = u["frame"] + off
        src = u["sourceFrame"]
        rec = next((x for x in frames if x["frame"] == u["nativeFrame"]), None)
        if rec is None:
            raise SystemExit(f"更新 {i} 的 nativeFrame={u['nativeFrame']} 无输入记录 → fail-closed")
        prev = next((x for x in frames if x["frame"] == u["nativeFrame"] - 1), None)
        prev_joy = prev["joy"] if prev else 0
        pressed = rec["joy"] & ~prev_joy & 0xFF
        u["input"] = {"held": rec["joy"], "pressed": pressed, "sourceFrame": src}
        u["videoFrames"] = u["frame"] - (ups[i - 2]["frame"] if i > 1 else 0)
    first = ups[0]["frame"] if ups else None
    boot = [x for x in frames if first is None or x["frame"] < first]
    # ambiguities：连续 ≥2 帧无 C0C5、无输入、且无载入证据（$1A!=0 或 gm 变化）→ 不猜
    c5 = per_frame_counts(hits, "C0C5", n)
    amb, run = [], []
    prev_fc = None
    for x in frames:
        no_upd = c5[x["frame"]] == 0
        no_input = x["joy"] == 0
        changed = prev_fc is not None and x["fc"] != prev_fc
        if no_upd and no_input and not changed and x["load"] == 0:
            run.append(x)
        else:
            if len(run) >= 2:
                amb.append({"start": run[0]["frame"], "end": run[-1]["frame"],
                            "videoFrames": len(run), "reason": "no-input-no-loader-evidence"})
            run = []
        prev_fc = x["fc"]
    if len(run) >= 2:
        amb.append({"start": run[0]["frame"], "end": run[-1]["frame"],
                    "videoFrames": len(run), "reason": "no-input-no-loader-evidence"})
    return {
        "format": FORMAT,
        "source": {"frames": n, "frameBytes": 2048,
                   "sha256": hashlib.sha256(events_text.encode()).hexdigest()},
        "fceux": {"sha256": FCEUX_SHA, "boundaryPc": "C0C5", "edgeStatePc": "C0BC",
                  "joyAddress": "0014", "frameCountAddress": "002D"},
        "boundary": boundary,
        "nativeToInputOffset": off,
        "nativeToInputOffsetEvidence": off_evidence,
        "bootPrelude": {"firstGameplayFrame": first,
                        "lastExcludedFrame": (first - 1) if first else None,
                        "videoFrames": len(boot)},
        "bootPreludeInputsExcluded": len(boot),
        "updateCount": len(ups),
        "timingCounts": {"videoFrames": n},
        "rules": [
            {"name": "input-read-boundary", "admitted": True, "boundary": "C0C5",
             "note": "C0C5 唯一写点；同帧须见 C0BC 入口"},
            {"name": "boot-prelude", "admitted": True,
             "note": "首条 gameplay 更新前输入帧排除并计数"},
            {"name": "hardware-lag-refresh", "admitted": False,
             "note": "C265 输入采样 lag 帧可多次，不参与更新计数"},
            {"name": "unclassified-continuation", "admitted": False,
             "note": "无输入无装载证据 → ambiguities[]，不猜"},
        ],
        "ambiguities": amb,
        "updates": [{"update": u["update"], "nativeFrame": u["frame"],
                     "sourceFrame": u["sourceFrame"], "input": u["input"],
                     "videoFrames": u["videoFrames"]} for u in ups],
    }



def _hex(v):
    if isinstance(v, str):
        return bytes.fromhex(v)
    return bytes(v or b"")


def _iram_of_rust(row: dict) -> bytes:
    """rust.state.jsonl：w.iram 是 1792B hex（$0100-$07FF），取 [0x300:0x400] = $0400-$04FF。"""
    w = row.get("w") or {}
    b = _hex(w.get("iram"))
    return b[0x300:0x400]


def cmd_compare(a) -> int:
    """按更新轴对拍：首个分歧给 update 序号 + sourceFrame + 字段 + 两侧值。

    输入：updates.json（本工具 analyze/capture 产物）、rust.state.jsonl、emu frames.jsonl。
    任一更新缺一侧状态 → 记入 missing 并 fail-closed（rc=2），不猜。
    """
    up = json.loads(Path(a.updates).read_text(encoding="utf-8"))
    rmap = {}
    for row in (json.loads(x) for x in Path(a.rust).read_text(encoding="utf-8").splitlines() if x.strip()):
        rmap[int(row.get("f", row.get("frame", 0)))] = row
    emap = {}
    for row in (json.loads(x) for x in Path(a.emu).read_text(encoding="utf-8").splitlines() if x.strip()):
        emap[int(row.get("f", row.get("frame", 0)))] = row
    missing, first = [], None
    for u in up["updates"]:
        f = int(u["nativeFrame"])
        r, e = rmap.get(f), emap.get(f)
        if r is None or e is None:
            missing.append({"update": u["update"], "nativeFrame": f,
                            "rust": r is not None, "emu": e is not None})
            continue
        rb = _iram_of_rust(r)
        eb = _hex((e.get("w") or {}).get("ens"))[:256]
        if len(rb) < 256 or len(eb) < 256:
            return int(_emit_compare({"schema": 1, "tool": "fceux_updates.compare", "rc": 2,
                                      "error": "状态页长度不足 256B"}))
        for i in range(256):
            if rb[i] != eb[i]:
                first = {"update": u["update"], "nativeFrame": f,
                         "sourceFrame": u["sourceFrame"],
                         "address": f"0x{0x400 + i:04X}", "emu": f"0x{eb[i]:02X}",
                         "rust": f"0x{rb[i]:02X}"}
                break
        if first:
            break
    payload = {"schema": 1, "tool": "fceux_updates.compare",
               "rc": 0 if first is None and not missing else (1 if first else 2),
               "updateCount": up.get("updateCount"), "sourceFrames": up.get("sourceFrames"),
               "first_divergence": first,
               "first_update_checked": up["updates"][0]["update"] if up.get("updates") else None,
               "missing": missing[:20], "missingCount": len(missing),
               "axis": "updates", "lagIgnored": True}
    return int(_emit_compare(payload))


def _emit_compare(payload: dict) -> int:
    print(json.dumps(payload, ensure_ascii=False, indent=2))
    return 2 if payload.get("rc") == 2 else 0

def cmd_capture(a) -> int:
    movie = Path(a.movie).resolve()
    rom = Path(a.rom).resolve()
    if not movie.is_file() or not rom.is_file():
        raise SystemExit("--movie/--rom 不存在")
    ev = run_capture(a.frames, Path(a.out).resolve(), movie, rom, _find_fceux(a.fceux))
    print(f"[capture] events={ev} sha256={hashlib.sha256(ev.read_bytes()).hexdigest()}")
    if a.out_updates:
        data = build_updates(ev.read_text(encoding="utf-8"), Path(a.inputlog))
        p = Path(a.out_updates)
        p.write_text(json.dumps(data, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
        print(f"[capture] updates={p} count={data['updateCount']}")
    return 0


def cmd_analyze(a) -> int:
    ev = Path(a.dir) / "events.txt"
    if not ev.is_file():
        raise SystemExit(f"缺 events：{ev}")
    data = build_updates(ev.read_text(encoding="utf-8"), Path(a.inputlog))
    p = Path(a.out) if a.out else Path(a.dir) / "updates.json"
    p.write_text(json.dumps(data, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
    print(json.dumps({k: data[k] for k in
                      ("updateCount", "nativeToInputOffset", "bootPrelude",
                       "bootPreludeInputsExcluded", "ambiguities")},
                     ensure_ascii=False, indent=2))
    return 0


def main(argv=None) -> int:
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    sub = ap.add_subparsers(dest="cmd", required=True)
    cap = sub.add_parser("capture")
    cap.add_argument("--frames", type=int, default=1200)
    cap.add_argument("--out", required=True)
    cap.add_argument("--movie", default=str(ROOT / "movies/lordtom-metroid-100p.fm2"))
    cap.add_argument("--rom", default=str(ROOT / "rom/Metroid (USA).nes"))
    cap.add_argument("--fceux", default=None)
    cap.add_argument("--out-updates", default=None)
    cap.add_argument("--inputlog", default=str(ROOT / "movies/lordtom-metroid-100p.inputlog"))
    cap.set_defaults(func=cmd_capture)
    an = sub.add_parser("analyze")
    an.add_argument("--dir", required=True)
    an.add_argument("--out", default=None)
    an.add_argument("--inputlog", default=str(ROOT / "movies/lordtom-metroid-100p.inputlog"))
    an.set_defaults(func=cmd_analyze)
    cmp_ = sub.add_parser("compare", help="按更新轴对拍 rust/emu 状态")
    cmp_.add_argument("--updates", required=True)
    cmp_.add_argument("--rust", required=True)
    cmp_.add_argument("--emu", required=True)
    cmp_.set_defaults(func=cmd_compare)
    a = ap.parse_args(argv)
    try:
        return a.func(a)
    except SystemExit:
        raise
    except Exception as exc:  # noqa: BLE001 - fail-closed
        print(f"fceux_updates: {exc}", file=sys.stderr)
        return 2


if __name__ == "__main__":
    raise SystemExit(main())
