#!/usr/bin/env python3
"""FCEUX 参考图采集（#342 执行器，按 #340 规格 §4）。

- 复用 `tools/scenario_run.py` 的 `parse_scenario`/`expand_schedule`（唯一 DSL 解析/输入展开），
  不写第二套解析。
- 每帧 `joypad.set(1, buttons)` → `emu.frameadvance()`；`fixture` 在与 Rust `.sched` 相同的
  时点（该帧 frameadvance 之前）写 RAM。
- `capture` 帧调用 `gui.savescreenshotas`，落 `<out>/<case>_f<NNNNN>_<tag>.png`；
  退出前再推进 3 帧冲洗（实测坑：立刻 os.exit 会丢图）。
- 每 case 写 `schema=3` 的 `<case>.l4prov.json`（oracle=fceux-2.2.3、双 sha、逐格 png sha）。

失败一律 fail-loud（exit 2）：缺 case/fixture 非法/截图缺失或非 256×240/双跑 sha 不同。
"""
from __future__ import annotations

import argparse
import hashlib
import json
import os
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT / "tools"))

import scenario_run  # noqa: E402  —— 唯一 DSL 解析/展开

FCEUX_SHA = "6d5129bbf0e71fed54347583c024a04d671ebcbbd8bd52e5ab7b7d74beac013d"
# FCEUX 2.2.3 的 joypad.set 键名是**首字母大写的官方名**：小写 "a"/"right" 不报错但被忽略
# （#349 实测：lowercase 只有 Start/Select 的路径偶然通，A/方向全部丢，密码屏因此一个字都进不去）。
BUTTON_ORDER = ["a", "b", "select", "start", "up", "down", "left", "right"]
# 实测（#349）：FCEUX 2.2.3 对本批键名的接受并不统一——
#   start/select 必须小写（大写 Start/Select 被静默忽略 → 留在标题屏）；
#   A/方向必须首字母大写（小写 a 被静默忽略）。
# 这是该版本实现的怪癖，不是笔误；改动前先跑 /tmp 单键对照。
# 实测（#349）：
#   A/B 大写；start/select/方向 小写。大写 Start/Select/Right 会被静默忽略；
#   小写 a/b 也会被忽略。改动前先跑 /tmp 单键对照（hold 100 帧看 $0322）。
FCEUX_BUTTON_NAME = {"a": "A", "b": "B", "select": "select", "start": "start",
                     "up": "up", "down": "down", "left": "left", "right": "right"}


def _win_path(p: Path) -> str:
    return "Z:" + str(Path(p).resolve()).replace("/", "\\")


def _sha256(p: Path) -> str:
    return hashlib.sha256(p.read_bytes()).hexdigest()


def _find_fceux(override: str | None) -> Path:
    if override:
        p = Path(override)
        if not p.is_file():
            raise SystemExit(f"--fceux 不存在: {p}")
        return p
    for c in (ROOT / "analysis/traces/fceux-poc/fceux223.exe",
              ROOT / "analysis/fceux223-win/fceux.exe",
              ROOT / "tools/fceux/fceux.exe"):
        if c.is_file():
            return c
    raise SystemExit("找不到 FCEUX 2.2.3（用 --fceux 指定）")


def _letters(addr: str) -> str:
    """fixture addr 只支持 RAM（2/4 位 hex）；寄存器不支持 → fail-loud。"""
    a = addr.lower()
    if a in ("a", "x", "y", "p"):
        raise SystemExit(f"FCEUX 采集暂不支持寄存器 fixture: {addr}")
    if not (len(a) in (2, 4) and all(ch in "0123456789abcdef" for ch in a)):
        raise SystemExit(f"fixture 地址非法: {addr}")
    return a


def build_lua(plan: dict, out_dir: Path, frames: int, shift: int = 0) -> str:
    """shift：输入/夹具相对场景帧的平移（负=提前）。FCEUX 的启动相位比 Rust 晚 2 帧，
    固定帧号的 press 会落在错误的 MainRoutine/InArea 上（#348 的三族 diff 即此），
    故允许按实测平移整张输入表；capture 帧保持契约帧号不动，便于同帧对拍。"""
    joy = scenario_run.expand_schedule(plan)
    caps = [c for c in plan.get("captures") or [] if int(c["frame"]) <= frames]
    if not caps:
        raise SystemExit("case 没有 capture 行")
    lines = ["local frames=%d" % frames, "local caps={}", "local press={}"]
    for f in sorted(joy):
        bits = int(joy[f])
        tf = int(f) + shift
        if tf < 1 or tf > frames:
            continue
        bn = [b for b in BUTTON_ORDER if bits & scenario_run.BUTTON_BITS[b]]
        if bn:
            body = ",".join(f"{FCEUX_BUTTON_NAME[b]}=true" for b in bn)
            # 注意：不落成 `sched[tf]={...}` 表再 `sched[f]` 查表——FCEUX 2.2.3 下该写法实测
            # 不生效（表里有键、取值正确，但游戏收不到按键）；逐帧 if 链才稳定（#349 实测）。
            lines.append(f'press[#press+1]={{f={tf},b={{{body}}}}}')
    for c in caps:
        fn = f'{plan["name"]}_f{int(c["frame"]):05d}_{c["tag"]}.png'
        lines.append(f'caps[{int(c["frame"])}]={json.dumps(_win_path(out_dir / fn))}')
    fj = [e for e in plan.get("fixtures") or [] if int(e["frame"]) + shift <= frames]
    fx = [e for e in fj]
    lines.append("local fx={}")
    watches = []
    for w in plan.get("watch") or []:
        try:
            wa = int(str(w["addr"]), 16)
        except (TypeError, ValueError):
            continue
        watches.append(wa)
    if not watches:
        # 卡面要求采到「已离标题」但用例本身没有 watch 行时，仍落四个核心地址，
        # 让 ram.txt 不再为空（#349 复核意见 2）。
        watches = [0x001D, 0x001E, 0x0074, 0x005A]
    lines.append("local wa={}")
    for wa in watches:
        lines.append(f"wa[#wa+1]={{a=0x{wa:04x}}}")
    ram_path = out_dir / f'{plan["name"]}.ram.txt'
    lines.append(f'local ram_f=io.open({json.dumps(_win_path(ram_path))},"w")')
    for e in fx:
        ef = int(e["frame"]) + shift
        if ef < 1:
            continue
        a = _letters(e["addr"])
        v = int(str(e["value"]), 16) if all(ch in "0123456789abcdefABCDEF" for ch in str(e["value"])) and \
            not str(e["value"]).isdigit() else int(e["value"])
        lines.append(f'fx[#fx+1]={{f={ef},a=0x{a},v={v}}}')
    lines.append(r'''
for f=1,frames do
  for _,e in ipairs(fx) do if e.f==f then memory.writebyte(e.a,e.v) end end
  local s=nil
  for _,p in ipairs(press) do if p.f==f then s=p.b end end
  joypad.set(1, s or {})
  emu.frameadvance()
  if ram_f then
    for _,w in ipairs(wa) do
      ram_f:write(string.format("%d %04X %d\n", f, w.a, memory.readbyte(w.a)))
    end
  end
  if caps[f] then
    gui.savescreenshotas(caps[f])
  end
end
-- 冲洗：截图后必须再推进几帧，否则 os.exit 丢图（团队实测 #340 thread seq3）
for i=1,3 do emu.frameadvance() end
if ram_f then ram_f:close() end
os.exit(0)
''')
    return "\n".join(lines)


def run_case(case: Path, out_dir: Path, rom: Path, exe: Path, frames: int | None,
             double: bool, timeout: float, shift: int = 0) -> dict:
    plan = scenario_run.parse_scenario(case)
    all_frames = int(plan["frames"] or 0)
    frames = frames or all_frames
    if frames <= 0:
        raise SystemExit("case 缺 frames")
    out_dir.mkdir(parents=True, exist_ok=True)
    caps = [c for c in plan["captures"] if int(c["frame"]) <= frames]
    if not caps:
        raise SystemExit(f"{plan['name']}: capture 帧都超过 frames")
    lua = build_lua(plan, out_dir, frames, shift)
    lua_path = out_dir / f"{plan['name']}.capture.lua"
    lua_path.write_text(lua, encoding="utf-8")
    env = dict(os.environ, WINEDEBUG="-all")
    runs = 2 if double else 1
    shas: list[dict[str, str]] = []
    for r in range(runs):
        # 双跑：第二遍写到临时目录，再比较 sha
        tdir = out_dir if r == 0 else Path(tempfile.mkdtemp(prefix="fceux_cap_"))
        lua_r = build_lua(plan, tdir, frames, shift) if r else lua
        lp = lua_path if r == 0 else Path(tempfile.mkdtemp(prefix="fceux_lua_")) / "cap.lua"
        if r:
            lp.write_text(lua_r, encoding="utf-8")
        argv = ["xvfb-run", "-a", "wine", str(exe), "-nothrottle", "-pause", "0",
                "-readonly", "1", "-lua", _win_path(lp), _win_path(rom)]
        if not shutil.which("xvfb-run") or not shutil.which("wine"):
            raise SystemExit("缺 xvfb-run 或 wine")
        res = subprocess.run(argv, env=env, capture_output=True, text=True, timeout=timeout)
        if res.returncode != 0:
            sys.stderr.write(res.stderr[-2000:])
            raise SystemExit(f"FCEUX 失败 rc={res.returncode}（{plan['name']} run{r+1}）")
        got = {}
        for c in caps:
            fn = f"{plan['name']}_f{int(c['frame']):05d}_{c['tag']}.png"
            p = tdir / fn
            if not p.is_file():
                raise SystemExit(f"缺截图 {p}（run{r+1}）")
            got[fn] = _sha256(p)
        shas.append(got)
        if r == 1:
            if got != shas[0]:
                raise SystemExit(f"双跑 sha 不一致：{plan['name']}")
            shutil.rmtree(tdir, ignore_errors=True)
    # 尺寸校验（PIL）
    from PIL import Image
    for c in caps:
        fn = f"{plan['name']}_f{int(c['frame']):05d}_{c['tag']}.png"
        with Image.open(out_dir / fn) as im:
            if im.size not in ((256, 240), (256, 224)):
                raise SystemExit(f"{fn} 尺寸 {im.size} 非 256x240/224")
    prov = {
        "schema": 3, "side": "emu", "oracle": "fceux-2.2.3",
        "fceux_sha256": _sha256(exe), "rom_sha256": _sha256(rom),
        "scenario_sha256": _sha256(case), "case": plan["name"],
        "input_schedule_sha256": hashlib.sha256(json.dumps(scenario_run.expand_schedule(plan), sort_keys=True).encode()).hexdigest(),
        "capture_api": "gui.savescreenshotas", "frame_origin": "frame-start",
        "frames": frames, "artifacts": shas[0],
        "checklist": {"double_run": "pass" if double else "single-run"},
    }
    (out_dir / f"{plan['name']}.l4prov.json").write_text(json.dumps(prov, ensure_ascii=False, indent=2), encoding="utf-8")
    print(f"[fceux_capture] {plan['name']}: {len(caps)} 张 → {out_dir}（double_run={double}）")
    return prov


def main() -> int:
    ap = argparse.ArgumentParser()
    sub = ap.add_subparsers(dest="action", required=True)
    cap = sub.add_parser("capture")
    cap.add_argument("--case", required=True)
    cap.add_argument("--out", required=True)
    cap.add_argument("--rom", default=str(ROOT / "rom/Metroid (USA).nes"))
    cap.add_argument("--fceux", default=None)
    cap.add_argument("--frames", type=int, default=None)
    cap.add_argument("--double-run", action="store_true")
    cap.add_argument("--timeout", type=float, default=300.0)
    cap.add_argument("--shift", type=int, default=0,
                     help="输入/夹具相对场景帧平移（负=提前；FCEUX 启动相位晚 2 帧时用 -2）")
    a = ap.parse_args()
    if a.action == "capture":
        case = Path(a.case)
        if not case.is_absolute():
            case = ROOT / case
        if not case.is_file():
            raise SystemExit(f"case 不存在: {case}")
        rom = Path(a.rom)
        if not rom.is_file():
            raise SystemExit(f"rom 不存在: {rom}")
        run_case(case, Path(a.out), rom, _find_fceux(a.fceux), a.frames, a.double_run, a.timeout, a.shift)
        return 0
    return 2


if __name__ == "__main__":
    raise SystemExit(main())
