#!/usr/bin/env python3
"""P3 标题屏/开场逐帧基线采集：FCEUX 调色板索引面 p + 寄存器表。

为什么用索引面
--------------
FCEUX 与 modern 的 RGB 调色板表不同（docs/findings/tas-validation.md C3），像素对拍
不能比 RGB；比 NES 调色板索引 p（0..63）可绕开调色板映射差异。FCEUX
`emu.getscreenpixel(x, y, true)` 返回 r,g,b,p：
  - 坐标 y 是 240 行 NES 屏幕；**可见 224 行 = y 8..231**（实测：截图行 0..223 ↔ y=8..231
    逐行一致；shift=8 时 224/224 行匹配、absdiff=0）。
  - 因此索引面固定采 y=8..231，行优先 224×256 u8，与 screenshots 行 0..223 对齐。
  - 不能 `emu.speedmode("maximum")`（会关渲染）；保持默认速度 + FCEUX `-nothrottle`。

场景（与 docs/superpowers/plans/2026-12-25-title-intro-rendering.md §4 一致）
----------------------------------------------------------------------------
  title-none   无输入；frames 539；严格对拍窗 f19..539（f540+ METROID 闪烁特效范围外）
  title-start  标准路线（press 310 START、press 350 START）；frames 810；
               严格窗 f310..804：f310 标题、f311–312 黑、f313–314 菜单文本无游标、f315–351 菜单+游标、
               f352–360 黑、f361 半写（冻结例外）、f362–501 房间、f502 首 Samus（偶数帧）、f803 首 Game/HUD；
               f805+ 为既有 Skree 移动相位差（范围外）
  intro-tas    TAS 路线（movies/lordtom-metroid-100p.inputlog，含 f1 cmd=01 软复位）；
               frames 470；严格窗 f19..470（f19 菜单残影/游标例外 A10、f29 半写冻结例外、f30.. 背景、
               f168 首 Samus（偶数帧）、f469 首 Game/HUD）

用法
----
  python3 tools/title_probe.py capture --case title-none --out /tmp/p3_base
  python3 tools/title_probe.py capture --case title-start --out /tmp/p3_base
  python3 tools/title_probe.py capture --case intro-tas --out /tmp/p3_base

输出（OUT/）
  <case>.p          调色板索引面：surface_from..surface_to 逐帧 224×256 u8（行优先）
  <case>.regs.txt   每帧一行：`f tr tm gm t3 td pdi pdp iso st x y`
  <case>.meta.json  元数据（场景、帧窗、调色板索引面每帧 sha256、源 sha256、寄存器列名）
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

SCHEMA = "title-probe-v1"
WIDTH = 256
HEIGHT = 224
Y_FIRST = 8  # NES 240 行屏幕上可见 224 行的起始行

# 寄存器顺序与 regs.txt 列一致。
REG_FIELDS: tuple[tuple[str, int], ...] = (
    ("tr", 0x1F),   # TitleRoutine
    ("tm", 0x1E),   # MainRoutine
    ("gm", 0x1D),   # GameMode
    ("t3", 0x2C),   # Timer3
    ("td", 0x29),   # TimerDelay
    ("pdi", 0xC1),  # PaletteDataIndex
    ("pdp", 0x1C),  # PaletteDataPending
    ("iso", 0xC3),  # IntroStarOffset
    ("st", 0x300),  # Samus.status
    ("x", 0x30E),   # Samus.x
    ("y", 0x30D),   # Samus.y
)

CASES: dict[str, dict] = {
    "title-none": {
        "scenario": {
            "id": "title-none",
            "input": {
                "kind": "scenario_case",
                "file": "tools/scenarios/title-none.txt",
                "start_frame": 1,
                "end_frame": 539,
            },
        },
        "surface": (19, 539),
    },
    "title-start": {
        "scenario": {
            "id": "title-start",
            "input": {
                "kind": "scenario_case",
                "file": "tools/scenarios/title-start.txt",
                "start_frame": 1,
                "end_frame": 810,
            },
        },
        "surface": (310, 810),
    },
    "intro-tas": {
        "scenario": {
            "id": "intro-tas",
            "input": {
                "kind": "movie_slice",
                "file": "movies/lordtom-metroid-100p.inputlog",
                "start_frame": 1,
                "end_frame": 470,
                "oracle_alignment": {"pre_roll_frames": 0},
            },
        },
        "surface": (19, 470),
    },
}


def sha256_of(path: Path) -> str:
    return hashlib.sha256(Path(path).read_bytes()).hexdigest()


def _win_path(path: str) -> str:
    import fceux_capture

    return fceux_capture._win_path(path)


def build_title_lua(
    inputs, out_bin_win: str, out_regs_win: str, frames: int, surface_from: int, surface_to: int
) -> str:
    """生成 Lua：逐帧喂输入/处理复位命令、读寄存器、对指定帧窗采索引面。"""
    from contract import oracle_driver

    lines = [
        f"local frames={int(frames)}",
        f"local sfrom={int(surface_from)}",
        f"local sto={int(surface_to)}",
        "local press={}",
        "local press2={}",
        "local cmds={}",
    ]
    for f in sorted(inputs.joy):
        bits = int(inputs.joy[f])
        if bits and 1 <= int(f) <= int(frames):
            lines.append(
                f"press[#press+1]={{f={int(f)},b={oracle_driver._buttons_lua(bits)}}}"
            )
    for f in sorted(inputs.joy2):
        bits = int(inputs.joy2[f])
        if bits and 1 <= int(f) <= int(frames):
            lines.append(
                f"press2[#press2+1]={{f={int(f)},b={oracle_driver._buttons_lua(bits)}}}"
            )
    for f, bits in sorted((inputs.commands or {}).items()):
        if not (1 <= int(f) <= int(frames)):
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
        f"local fhp=io.open({json.dumps(out_bin_win)},\"wb\")",
        f"local fhr=io.open({json.dumps(out_regs_win)},\"w\")",
        "local function rb(a) return memory.readbyte(a) end",
        "for f=1,frames do",
        "  for _,c in ipairs(cmds) do",
        "    if c.f==f then",
        '      if c.a=="hard" then emu.poweron() else emu.softreset() end',
        "    end",
        "  end",
        "  local s=nil",
        "  for _,p in ipairs(press) do if p.f==f then s=p.b end end",
        "  joypad.set(1, s or {})",
        "  local s2=nil",
        "  for _,p in ipairs(press2) do if p.f==f then s2=p.b end end",
        "  joypad.set(2, s2 or {})",
        "  emu.frameadvance()",
        "  fhr:write(string.format(\"%d %d %d %d %d %d %d %d %d %d %d %d\\n\",",
        "    f, rb(0x1F), rb(0x1E), rb(0x1D), rb(0x2C), rb(0x29), rb(0xC1), rb(0x1C), rb(0xC3), rb(0x300), rb(0x30E), rb(0x30D)))",
        "  if f>=sfrom and f<=sto then",
        "    local frame={}",
        "    for y=8,231 do",
        "      local row={}",
        "      for x=0,255 do",
        "        local r,g,b,p=emu.getscreenpixel(x,y,true)",
        "        row[#row+1]=string.char(p or 0)",
        "      end",
        "      frame[#frame+1]=table.concat(row)",
        "    end",
        "    fhp:write(table.concat(frame))",
        "  end",
        "end",
        "fhp:close()",
        "fhr:close()",
        "os.exit(0)",
    ]
    return "\n".join(lines) + "\n"


def parse_regs(path: Path) -> list[dict]:
    rows: list[dict] = []
    for lineno, line in enumerate(path.read_text(encoding="utf-8").splitlines(), 1):
        line = line.strip()
        if not line:
            continue
        parts = line.split()
        if len(parts) != len(REG_FIELDS) + 1:
            raise ValueError(f"{path}:{lineno} 列数 {len(parts)} != {len(REG_FIELDS) + 1}: {line!r}")
        row = {"f": int(parts[0])}
        for (name, _addr), val in zip(REG_FIELDS, parts[1:]):
            row[name] = int(val)
        rows.append(row)
    return rows


def cmd_capture(args: argparse.Namespace) -> int:
    from contract import oracle_driver

    if args.case not in CASES:
        print(f"[title_probe] 未知 case: {args.case}（可选: {', '.join(CASES)}）", file=sys.stderr)
        return 2
    spec = CASES[args.case]
    scenario = spec["scenario"]
    out_dir = Path(args.out)
    out_dir.mkdir(parents=True, exist_ok=True)
    # 场景帧范围（用于 surface 默认值）
    frames = int(scenario["input"].get("end_frame") or 0)
    sfrom, sto = args.surface_from, args.surface_to
    if sfrom is None:
        sfrom = spec["surface"][0]
    if sto is None:
        sto = spec["surface"][1]
    if not (1 <= sfrom <= sto <= frames):
        print(f"[title_probe] 非法 surface 窗: {sfrom}..{sto}（frames={frames}）", file=sys.stderr)
        return 2

    inputs = oracle_driver.prepare_capture_inputs(scenario, repo_root=ROOT)
    if args.dry_run:
        print(json.dumps({
            "case": args.case, "frames": frames, "surface": [sfrom, sto],
            "joy_frames": len(inputs.joy), "joy2_frames": len(inputs.joy2),
            "commands": {str(k): v for k, v in (inputs.commands or {}).items()},
            "total_raw_frames": inputs.total_raw_frames, "base_raw": inputs.base_raw,
        }, ensure_ascii=False))
        return 0

    bin_path = out_dir / f"{args.case}.p"
    regs_path = out_dir / f"{args.case}.regs.txt"
    lua = build_title_lua(
        inputs, _win_path(str(bin_path)), _win_path(str(regs_path)), frames, sfrom, sto
    )
    if args.lua_out:
        Path(args.lua_out).write_text(lua, encoding="utf-8")
    oracle_driver.run_fceux_lua(lua, repo_root=ROOT, timeout_s=int(args.timeout_s))

    if not bin_path.is_file():
        print(f"[title_probe] FCEUX 未写出索引面: {bin_path}", file=sys.stderr)
        return 1
    expect = (sto - sfrom + 1) * HEIGHT * WIDTH
    got = bin_path.stat().st_size
    if got != expect:
        print(f"[title_probe] 索引面大小 {got} != 期望 {expect}", file=sys.stderr)
        return 1
    regs = parse_regs(regs_path)
    if len(regs) != frames or [r["f"] for r in regs] != list(range(1, frames + 1)):
        print(f"[title_probe] 寄存器行数/帧号异常: {len(regs)} frames={frames}", file=sys.stderr)
        return 1
    # 每帧 p 面 sha256
    surf_hashes: list[str] = []
    raw = bin_path.read_bytes()
    stride = HEIGHT * WIDTH
    for i in range(sto - sfrom + 1):
        surf_hashes.append(hashlib.sha256(raw[i * stride:(i + 1) * stride]).hexdigest())
    meta = {
        "schema": SCHEMA,
        "case": args.case,
        "scenario": scenario,
        "frames": frames,
        "surface_from": sfrom,
        "surface_to": sto,
        "width": WIDTH,
        "height": HEIGHT,
        "y_first": Y_FIRST,
        "regs_fields": [name for name, _ in REG_FIELDS],
        "surface_sha256": surf_hashes,
        "surface_sha256_file": sha256_of(bin_path),
        "regs_sha256": sha256_of(regs_path),
        "rom_sha256": sha256_of(ROOT / "rom" / "Metroid (USA).nes"),
        "inputlog_sha256": (
            sha256_of(ROOT / scenario["input"]["file"])
            if scenario["input"]["kind"] == "movie_slice"
            else None
        ),
        "run": "python3 tools/title_probe.py capture --case " + args.case,
    }
    (out_dir / f"{args.case}.meta.json").write_text(
        json.dumps(meta, ensure_ascii=False, indent=2) + "\n", encoding="utf-8"
    )
    print(f"[title_probe] {args.case}: {frames} 帧寄存器 + {sto - sfrom + 1} 帧索引面 → {out_dir}")
    return 0


def cmd_sched(args: argparse.Namespace) -> int:
    """把一个 CASE 的输入展开为 `game-pc --tas-sched` 的 `.sched`（与 FCEUX 腿同源输入）。

    复用契约侧的 `tools/contract/inputs.py`（唯一展开/序列化实现）：scenario_case 走
    `write_case_sched`（`<out>/case.sched`），movie_slice 走 `write_movie_sched`
    （`<out>/movie.sched`，含 lag 帧与软复位命令）。
    """
    sys.path.insert(0, str(ROOT / "tools" / "contract"))
    import inputs as contract_inputs

    spec = CASES[args.case]
    scenario = {"id": args.case, **spec["scenario"]}
    out_dir = Path(args.out)
    out_dir.mkdir(parents=True, exist_ok=True)
    kind = scenario["input"]["kind"]
    if kind == "scenario_case":
        sched, _pokes, _frames = contract_inputs.write_case_sched(
            scenario, repo_root=ROOT, data_dir=ROOT / "data", out_dir=out_dir
        )
    else:
        sched, _sha, _end, _conv = contract_inputs.write_movie_sched(
            scenario, repo_root=ROOT, data_dir=ROOT / "data", out_dir=out_dir
        )
    print(sched)
    return 0


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description="P3 标题/开场 FCEUX 逐帧基线采集")
    sub = ap.add_subparsers(dest="cmd", required=True)
    cap = sub.add_parser("capture", help="采集一个场景（FCEUX）")
    cap.add_argument("--case", required=True, choices=sorted(CASES))
    cap.add_argument("--out", required=True, help="输出目录")
    cap.add_argument("--timeout-s", type=int, default=3600)
    cap.add_argument("--surface-from", type=int, default=None)
    cap.add_argument("--surface-to", type=int, default=None)
    cap.add_argument("--lua-out", default=None, help="调试：把生成 Lua 写到文件")
    cap.add_argument("--dry-run", action="store_true", help="只解析输入并打印")
    cap.set_defaults(func=cmd_capture)
    sch = sub.add_parser("sched", help="生成该场景的 modern .sched（输入与 FCEUX 腿同源）")
    sch.add_argument("--case", required=True, choices=sorted(CASES))
    sch.add_argument("--out", required=True, help="输出目录（case.sched / movie.sched）")
    sch.set_defaults(func=cmd_sched)
    args = ap.parse_args(argv)
    return int(args.func(args))


if __name__ == "__main__":
    raise SystemExit(main())
