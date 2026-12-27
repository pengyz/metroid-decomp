"""oracle 采集驱动：场景输入 → FCEUX Lua 稀疏采集 → RawFrame → 规范观测流。

规格：docs/spec/presentation-contract.md §4.6（输入口径）、§6.1（oracle 采集）。
地址集合由 `contract.oracle_adapter.capture_addresses` 提供，本模块不自写地址表。
"""
from __future__ import annotations

import hashlib
import json
import os
import shutil
import subprocess
import sys
import tempfile
from dataclasses import dataclass
from pathlib import Path

from contract import oracle_adapter, schema

ROOT = schema.ROOT
ROM_SHA256 = "e6e6b7014685adae447ebb3833242815747bc1e5df83ade79f693fb67cf565b6"


@dataclass(frozen=True)
class CaptureInputs:
    """采集输入：帧号为「原始回放帧」，输出流帧号为本地帧 1..N。"""

    joy: dict[int, int]
    joy2: dict[int, int]
    fixtures: list[dict]
    base_raw: int
    frames: int
    pre_roll: int
    commands: dict[int, int] | None = None

    @property
    def total_raw_frames(self) -> int:
        return self.base_raw + self.frames

    def local_frame(self, raw: int) -> int:
        return raw - self.base_raw


_PROVISION_ADDRS = {
    "gear": (0x6878,),
    "missiles": (0x6879,),
    "max_missiles": (0x687A,),
    "missile_mode": (0x010E,),
    "door_entry_status": (0x0056,),
    "kraid_status": (0x687B,),
    "ridley_status": (0x687C,),
}
_PLACEMENT_PROVISION_NAMES = (
    "area",
    "room",
    "map_x",
    "map_y",
    "player_x",
    "player_y",
    "direction",
)
# BankTable 07:CA30（prg7_engine.asm:2274-2279）：每值 = 物理 bank 号 + 1。
# 下标 0..4 = Brinstar/Norfair/Kraid/Tourian/Ridley（area 值）。
_BANK_SWITCH_PENDING = (2, 3, 5, 4, 6)
# 各区 AreaPointers_ROM（$959A 起 14 字节，物理 bank 1..5；从 ROM 逐字节核验，A 级）。
_AREA_POINTERS = (
    bytes.fromhex("14 a3 72 a3 f0 ae e0 9d e0 9e 0e 9f 6a 9d"),  # area0 Brinstar
    bytes.fromhex("1b a2 77 a2 ec ae 64 9c 64 9d 78 9d da 9b"),  # area1 Norfair
    bytes.fromhex("d5 a1 1f a2 32 ac f7 9c f7 9d 25 9e 86 9c"),  # area2 Kraid
    bytes.fromhex("d1 a7 fb a7 49 ae 2c a4 2c a5 40 a5 06 a4"),  # area3 Tourian
    bytes.fromhex("7f a1 d3 a1 23 ab f0 9b f0 9c 04 9d 85 9b"),  # area4 Ridley
)
_ALL_PROVISION_NAMES = set(_PROVISION_ADDRS) | {"health"} | set(_PLACEMENT_PROVISION_NAMES)


def health_to_bcd_bytes(energy: int) -> tuple[int, int]:
    """语义能量 0..=999 → BCD 小端 (lo, hi)；例 300 → (0x00, 0x03)。"""
    if isinstance(energy, bool) or not isinstance(energy, int) or not (0 <= energy <= 999):
        raise ValueError(f"health 语义值必须 0..=999: {energy!r}")
    hundreds, rest = divmod(energy, 100)
    tens, ones = divmod(rest, 10)
    word = (hundreds << 8) | (tens << 4) | ones
    return word & 0xFF, (word >> 8) & 0xFF


def provision_fixtures(scenario: dict, *, pre_roll: int) -> list[dict]:
    """场景 provisions → 夹具写列表（追加在场景 DSL fixtures 之后，同帧后写覆盖）。

    分段验证放置组（area/room/map_x/map_y/player_x/player_y/direction）按需转成
    FCEUX 的 WRAM 写（area 见 `SwitchBank 07:CA23`/`CheckBankSwitch 07:C4DE`/
    `CopyAreaPointers 07:C8B0`/`DestroyEnemies 07:C8BB` 夹具）：`room` 用 room sweep 验证过的 4 写（$005A 房号、$0049=3、$00FD=2、
    $0056=1）触发门滚 pan，pan 完成后（原版 raw：从 ScrollX=2 到 entry=5 约 130 帧，含 SetupRoom $5A 链启动延迟；保守取 +140）再把 ScrollDir 写回
    横向方向（缺省 Left=2）；map_x/map_y 写 $0050/$004F 让 ScanForItems 用正确
    地图位；player_x/player_y 写 $030E/$030D 并写 $030C 页位。

    放置组（含 room）写 `$030C=1`：原版过门时 `MoveOutDoor 07:D3F7` 在
    `Samus.x` 回绕 255↔0 时调 `ToggleSamusHi 07:E249`，使 `Samus.hi` 与目标房
    所在页对齐（目标房经 `GetNameTableAtScrollDir 07:EB85`
    `=(PPUCTRL_ZP^ScrollDir)&1` 画入页 1：注入时 `PPUCTRL_ZP=0`、夹具写
    `$0049=3`）。若写 0，玩家与房间敌人分处两页（Samus 不绘制、子弹/接触不
    命中），见 `docs/findings/placement-provision-known-gaps.md` 已知差 3。
    不带 room 的 player_x/player_y 仍写 `$030C=0`。
    """
    provisions = scenario.get("provisions")
    if not provisions:
        return []
    if not isinstance(provisions, list):
        raise ValueError(f"场景 {scenario.get('id')} 的 provisions 必须是列表")
    groups: dict[int, dict[str, int]] = {}
    for prov in provisions:
        if not isinstance(prov, dict):
            raise ValueError(f"场景 {scenario.get('id')} 的 provision 必须是对象")
        name = prov.get("name")
        value = prov.get("value")
        frame = prov.get("frame")
        if isinstance(frame, bool) or not isinstance(frame, int):
            raise ValueError(f"场景 {scenario.get('id')} provision.frame 必须是 int")
        if isinstance(value, bool) or not isinstance(value, int):
            raise ValueError(f"场景 {scenario.get('id')} provision.value 必须是 int")
        if name not in _ALL_PROVISION_NAMES:
            raise ValueError(f"场景 {scenario.get('id')} 未知 provision: {name!r}")
        if name in groups.get(frame, {}):
            raise ValueError(
                f"场景 {scenario.get('id')} 重复 provision (frame={frame}, name={name!r})"
            )
        groups.setdefault(frame, {})[name] = value

    out: list[dict] = []

    def emit(frame: int, addr: int, byte: int) -> None:
        out.append({
            "frame": frame,
            "addr": f"0x{addr:04x}",
            "value": f"0x{byte:02x}",
            "persistence": "invariant",
            "source": "provision",
        })

    for frame in sorted(groups):
        values = groups[frame]
        raw_frame = frame + pre_roll
        if "room" in values and "door_entry_status" in values:
            raise ValueError(
                f"场景 {scenario.get('id')} 同帧（frame={frame}）provisions 不得同时含 "
                "room 与 door_entry_status（room 组已写 $0056=1）"
            )
        if "room" in values:
            room = values["room"]
            if not (0 <= room <= 255):
                raise ValueError(f"场景 {scenario.get('id')} provision room 越界: {room!r}")
            emit(raw_frame, 0x005A, room)
            emit(raw_frame, 0x0049, 0x03)
            emit(raw_frame, 0x00FD, 0x02)
            emit(raw_frame, 0x0056, 0x01)
        if "area" in values:
            area = values["area"]
            if not (0 <= area <= 4):
                raise ValueError(
                    f"场景 {scenario.get('id')} provision area 越界: {area!r}"
                )
            # 换区夹具（按 SwitchBank 07:CA23 / CheckBankSwitch 07:C4DE /
            # CopyAreaPointers 07:C8B0 / DestroyEnemies 07:C8BB 拼装，A 级）：
            # InArea = 0x10|area；BankSwitchPending = BankTable[area]（下一
            # MainLoop 触发 InitBankN GFX 重载）；AreaPointers_RAM $3B..$48；
            # 清 $0097..$00DE、EnsExtra $6AF4..$6BF3、MetroidOnSamus $92、
            # MetroidLatch $77F8..$77FD。注意该夹具不含电梯的调色板/音乐/淡入。
            emit(raw_frame, 0x0074, 0x10 | area)
            emit(raw_frame, 0x0024, _BANK_SWITCH_PENDING[area])
            for offset, byte in enumerate(_AREA_POINTERS[area]):
                emit(raw_frame, 0x003B + offset, byte)
            for addr in range(0x0097, 0x00DF):
                emit(raw_frame, addr, 0)
            for addr in range(0x6AF4, 0x6BF4):
                emit(raw_frame, addr, 0)
            emit(raw_frame, 0x0092, 0)
            for addr in range(0x77F8, 0x77FE):
                emit(raw_frame, addr, 0)
        for name, addr, hi in (
            ("map_x", 0x0050, 31),
            ("map_y", 0x004F, 31),
            ("player_x", 0x030E, 255),
            ("player_y", 0x030D, 255),
        ):
            if name in values:
                value = values[name]
                if not (0 <= value <= hi):
                    raise ValueError(
                        f"场景 {scenario.get('id')} provision {name} 越界: {value!r}"
                    )
                emit(raw_frame, addr, value)
                if name in ("player_x", "player_y"):
                    # 放置组把 Samus.hi 对齐目标房页 1（`ToggleSamusHi 07:E249` /
                    # `GetNameTableAtScrollDir 07:EB85`，PPUCTRL_ZP=0、ScrollDir=3）。
                    emit(raw_frame, 0x030C, 0x01 if "room" in values else 0x00)
        for name in (
            "gear",
            "missiles",
            "max_missiles",
            "missile_mode",
            "door_entry_status",
            "kraid_status",
            "ridley_status",
        ):
            if name in values:
                value = values[name]
                hi = 5 if name == "door_entry_status" else 255
                if not (0 <= value <= hi):
                    raise ValueError(
                        f"场景 {scenario.get('id')} provision {name} 越界: {value!r}"
                    )
                emit(raw_frame, _PROVISION_ADDRS[name][0], value)
        if "health" in values:
            lo, hi = health_to_bcd_bytes(values["health"])
            emit(raw_frame, 0x0106, lo)
            emit(raw_frame, 0x0107, hi)
        direction = values.get("direction")
        if direction is not None and not (0 <= direction <= 3):
            raise ValueError(f"场景 {scenario.get('id')} provision direction 越界: {direction!r}")
        if "room" in values:
            # 门滚 pan 完成后 ScrollDir 被 ToggleScroll 翻成 0(Up)，写回横向方向
            # 供后续移动/碰撞按横向页处理（modern 侧默认 viewport.direction=Left）。
            restore = 2 if direction is None else direction
            emit(raw_frame + 140, 0x0049, restore)
    return out


def _pre_roll(scenario: dict) -> int:
    align = scenario.get("oracle_alignment")
    if not isinstance(align, dict):
        return 0
    value = align.get("pre_roll_frames", 0)
    if not isinstance(value, int) or isinstance(value, bool) or value < 0:
        raise ValueError("oracle_alignment.pre_roll_frames 必须是非负 int")
    return value


def _scenario_path(scenario: dict, repo_root: Path) -> Path:
    inp = scenario.get("input") or {}
    path = repo_root / str(inp.get("file", ""))
    if not path.is_file():
        raise FileNotFoundError(f"输入文件不存在: {path}")
    return path


def _convert_fm2_to_inputlog(src: Path, repo_root: Path) -> Path:
    """fm2 → inputlog（临时文件），走 tools/movie_import.py 唯一转换实现。"""
    tmp = Path(tempfile.mkstemp(prefix="contract_movie_", suffix=".inputlog")[1])
    argv = [
        sys.executable,
        str(repo_root / "tools" / "movie_import.py"),
        "convert",
        str(src),
        "-o",
        str(tmp),
    ]
    res = subprocess.run(argv, capture_output=True, text=True)
    if res.returncode != 0:
        tmp.unlink(missing_ok=True)
        raise ValueError(f"movie_import convert 失败 rc={res.returncode}: {res.stderr[-500:]}")
    return tmp


def prepare_capture_inputs(
    scenario: dict, *, repo_root: Path = ROOT, data_dir: Path | None = None
) -> CaptureInputs:
    """按场景 input（scenario_case DSL / movie_slice inputlog）生成采集输入。"""
    del data_dir
    import scenario_run

    inp = scenario.get("input") or {}
    kind = inp.get("kind")
    path = _scenario_path(scenario, repo_root)
    pre_roll = _pre_roll(scenario)

    if kind == "scenario_case":
        plan = scenario_run.parse_scenario(path)
        frames = int(plan["frames"])
        start, end = inp.get("start_frame"), inp.get("end_frame")
        if start is not None or end is not None:
            if start != 1 or end != frames:
                raise ValueError(f"scenario_case 帧范围必须为 1/{frames} 或省略")
        joy, joy2 = scenario_run.expand_pads(plan)
        commands = scenario_run.expand_commands(plan)
        fixtures = []
        for fx in plan.get("fixtures") or []:
            frame = int(fx["frame"]) + pre_roll
            raw_frame = int(fx["frame"])
            if raw_frame < 0 or raw_frame > frames:
                raise ValueError(f"fixture 帧越界: {raw_frame}")
            fixtures.append({**fx, "frame": frame})
        fixtures = fixtures + provision_fixtures(scenario, pre_roll=pre_roll)
        return CaptureInputs(
            joy={int(f) + pre_roll: int(b) for f, b in joy.items()},
            joy2={int(f) + pre_roll: int(b) for f, b in joy2.items()},
            fixtures=fixtures,
            base_raw=pre_roll,
            frames=frames,
            pre_roll=pre_roll,
            commands={
                int(f) + pre_roll: int(b) for f, b in commands.items()
            },
        )

    if kind == "movie_slice":
        if pre_roll != 0:
            raise ValueError("movie_slice 的 oracle_alignment.pre_roll_frames 必须为 0")
        if scenario.get("provisions"):
            raise ValueError("movie_slice 不得含非空 provisions")
        from movie_ref import movie_sched

        converted: Path | None = None
        try:
            inputlog = path
            if path.suffix.lower() == ".fm2":
                converted = _convert_fm2_to_inputlog(path, repo_root)
                inputlog = converted
            start = inp.get("start_frame")
            end = inp.get("end_frame")
            if not isinstance(start, int) or not isinstance(end, int):
                raise ValueError("movie_slice 必须显式给出 int start_frame/end_frame")
            plan = movie_sched.build_plan(inputlog, end, scenario["id"])
            joy, joy2 = scenario_run.expand_pads(plan)
            commands = scenario_run.expand_commands(plan)
            joy = {f: b for f, b in joy.items() if 1 <= f <= end}
            joy2 = {f: b for f, b in joy2.items() if 1 <= f <= end}
            commands = {f: b for f, b in commands.items() if 1 <= f <= end}
            return CaptureInputs(
                joy=joy,
                joy2=joy2,
                fixtures=[],
                base_raw=start - 1,
                frames=end - start + 1,
                pre_roll=0,
                commands=commands,
            )
        finally:
            if converted is not None:
                converted.unlink(missing_ok=True)

    raise ValueError(f"未知 input.kind: {kind!r}")


def _buttons_lua(bits: int) -> str:
    import fceux_capture
    import scenario_run

    names = [
        f"{fceux_capture.FCEUX_BUTTON_NAME[b]}=true"
        for b in fceux_capture.BUTTON_ORDER
        if int(bits) & scenario_run.BUTTON_BITS[b]
    ]
    return "{" + ",".join(names) + "}"


def build_capture_lua(
    inputs: CaptureInputs,
    addresses: list[int],
    out_jsonl_win_path: str,
    shots: list[tuple[int, str]] | None = None,
) -> str:
    """生成稀疏采集 Lua：输入/夹具按原始帧，输出键按升序地址保证确定性。

    ``shots`` 为 `(原始帧, Win 路径)` 列表：该帧状态写出后调用
    `gui.savescreenshotas`（FCEUX 2.2.3，`tools/fceux_capture.py` 同 API）。
    """
    addrs = sorted(set(int(a) for a in addresses))
    lines = [
        f"local frames={inputs.total_raw_frames}",
        "local addrs={}",
        "local press={}",
        "local press2={}",
        "local cmds={}",
        "local fx={}",
        "local caps={}",
    ]
    for f, path in sorted(shots or []):
        lines.append(f"caps[{int(f)}]={json.dumps(path)}")
    for f in sorted(inputs.joy):
        if int(f) < 1 or int(f) > inputs.total_raw_frames:
            continue
        bits = int(inputs.joy[f])
        if not bits:
            continue
        lines.append(f"press[#press+1]={{f={int(f)},b={_buttons_lua(bits)}}}")
    for f in sorted(inputs.joy2):
        if int(f) < 1 or int(f) > inputs.total_raw_frames:
            continue
        bits = int(inputs.joy2[f])
        if not bits:
            continue
        lines.append(f"press2[#press2+1]={{f={int(f)},b={_buttons_lua(bits)}}}")
    for f, bits in sorted((inputs.commands or {}).items()):
        if int(f) < 1 or int(f) > inputs.total_raw_frames:
            continue
        raw_bits = int(bits) & 0x03
        if raw_bits & 0x02:
            action = "hard"
        elif raw_bits & 0x01:
            action = "soft"
        else:
            continue
        lines.append(f'cmds[#cmds+1]={{f={int(f)},a="{action}"}}')
    for a in addrs:
        lines.append(f"addrs[#addrs+1]=0x{a:04x}")
    for fx in sorted(inputs.fixtures, key=lambda e: int(e["frame"])):
        frame = int(fx["frame"])
        if frame < 1 or frame > inputs.total_raw_frames:
            continue
        addr = int(str(fx["addr"]), 16)
        value = int(str(fx["value"]), 16)
        lines.append(f"fx[#fx+1]={{f={frame},a=0x{addr:x},v={value}}}")
    lines.append(
        f"local out=io.open({json.dumps(out_jsonl_win_path)},\"a\")"
    )
    # 不节流：仿真帧由 CPU 周期决定，与墙钟无关；省掉逐帧等待，全片采集从 ~35min 降到 ~10min。
    lines.append('emu.speedmode("maximum")')
    has2 = bool(inputs.joy2)
    body = [
        "for f=1,frames do",
        "  for _,c in ipairs(cmds) do",
        "    if c.f==f then",
        "      if c.a==\"hard\" then emu.poweron() else emu.softreset() end",
        "    end",
        "  end",
        "  for _,e in ipairs(fx) do if e.f==f then memory.writebyte(e.a,e.v) end end",
        "  local s=nil",
        "  for _,p in ipairs(press) do if p.f==f then s=p.b end end",
        "  joypad.set(1, s or {})",
    ]
    if has2:
        body += [
            "  local s2=nil",
            "  for _,p in ipairs(press2) do if p.f==f then s2=p.b end end",
            "  joypad.set(2, s2 or {})",
        ]
    body += [
        "  emu.frameadvance()",
        f"  if f > {inputs.base_raw} and f <= {inputs.total_raw_frames} then",
        "    local t={}",
        "    for _,a in ipairs(addrs) do t[#t+1]=memory.readbyte(a) end",
        "    local parts={}",
        '    for i,a in ipairs(addrs) do parts[#parts+1]=string.format(\'"%04x":%d\', a, t[i]) end',
        f"    local head = string.format('\"f\":%d', f - {inputs.base_raw})",
        "    out:write(\"{\" .. head .. ',\"v\":{' .. table.concat(parts, \",\") .. '}}\\n')",
        "  end",
        "  if caps[f] then gui.savescreenshotas(caps[f]) end",
        "end",
        "out:close()",
    ]
    if shots:
        # 实测坑（tools/fceux_capture.py 注释）：截图后立刻 os.exit 会丢图，须再推进数帧。
        body += ["for i=1,3 do emu.frameadvance() end"]
    body += ["os.exit(0)"]
    return "\n".join(lines + body) + "\n"


def run_fceux_lua(
    lua_text: str,
    *,
    repo_root: Path = ROOT,
    fceux_exe: Path | None = None,
    timeout_s: int = 900,
) -> None:
    """把 Lua 交给 FCEUX（xvfb-run + wine）执行；缺工具/失败抛 RuntimeError。"""
    import fceux_capture

    rom = repo_root / "rom" / "Metroid (USA).nes"
    if not rom.is_file():
        raise RuntimeError(f"ROM 不存在: {rom}")
    if hashlib.sha256(rom.read_bytes()).hexdigest() != ROM_SHA256:
        raise RuntimeError("ROM SHA-256 不符")
    try:
        exe = fceux_capture._find_fceux(str(fceux_exe) if fceux_exe else None)
    except SystemExit as exc:
        # fceux_capture._find_fceux 以 SystemExit 报缺工具；这里转 RuntimeError，
        # 让 capture-oracle / run 按「采集失败 → 退 2 / error 报告」处理。
        raise RuntimeError(str(exc)) from None
    if hashlib.sha256(exe.read_bytes()).hexdigest() != fceux_capture.FCEUX_SHA:
        raise RuntimeError("FCEUX SHA-256 不符")
    if not shutil.which("xvfb-run") or not shutil.which("wine"):
        raise RuntimeError("缺 xvfb-run 或 wine")
    tmp = Path(tempfile.mkdtemp(prefix="contract_oracle_lua_"))
    try:
        lua_path = tmp / "capture.lua"
        lua_path.write_text(lua_text, encoding="utf-8")
        argv = [
            "xvfb-run",
            "-a",
            "wine",
            str(exe),
            "-nothrottle",
            "-pause",
            "0",
            "-readonly",
            "1",
            "-lua",
            fceux_capture._win_path(str(lua_path)),
            fceux_capture._win_path(str(rom)),
        ]
        env = dict(os.environ, WINEDEBUG="-all")
        res = subprocess.run(argv, env=env, capture_output=True, text=True, timeout=timeout_s)
        if res.returncode != 0:
            raise RuntimeError(f"FCEUX 失败 rc={res.returncode}: {res.stderr[-1000:]}")
    finally:
        shutil.rmtree(tmp, ignore_errors=True)


def read_raw_jsonl(path: Path) -> list[oracle_adapter.RawFrame]:
    """读取稀疏原始采集 JSONL，按帧号升序返回 RawFrame。"""
    raws: list[oracle_adapter.RawFrame] = []
    for i, line in enumerate(Path(path).read_text(encoding="utf-8").splitlines(), 1):
        if not line.strip():
            continue
        try:
            rec = json.loads(line)
            frame = rec["f"]
            values = rec["v"]
        except (ValueError, KeyError, TypeError) as e:
            raise ValueError(f"第 {i} 行原始采集记录非法: {e}") from e
        if not isinstance(frame, int) or isinstance(frame, bool) or frame < 1:
            raise ValueError(f"第 {i} 行帧号非法: {frame!r}")
        if not isinstance(values, dict):
            raise ValueError(f"第 {i} 行 v 必须是对象")
        ram: dict[int, int] = {}
        wram: dict[int, int] = {}
        for key, val in values.items():
            try:
                addr = int(str(key), 16)
            except ValueError as e:
                raise ValueError(f"第 {i} 行地址非法: {key!r}") from e
            if not isinstance(val, int) or isinstance(val, bool) or not (0 <= val <= 0xFF):
                raise ValueError(f"第 {i} 行值非法: {val!r}")
            if addr < 0x2000:
                ram[addr] = val
            else:
                wram[addr] = val
        raws.append(oracle_adapter.RawFrame(frame=frame, ram=ram, wram=wram))
    raws.sort(key=lambda r: r.frame)
    return raws



def shot_frames(scenario: dict, frames: int) -> list[int]:
    """截图本地帧集合：checkpoints ∪ shot_range（逐帧截图的闭区间）。"""
    wanted = {int(cp) for cp in scenario.get("checkpoints") or []}
    shot_range = scenario.get("shot_range")
    if isinstance(shot_range, list) and len(shot_range) == 2:
        s0, s1 = int(shot_range[0]), int(shot_range[1])
        wanted.update(range(s0, s1 + 1))
    return sorted(f for f in wanted if 1 <= f <= frames)

def capture_oracle(
    scenario_id: str,
    *,
    data_dir: Path = schema.DEFAULT_DATA_DIR,
    repo_root: Path = ROOT,
    out_dir: Path | None = None,
    fceux_exe: Path | None = None,
    raw_only: bool = False,
    timeout_s: int = 900,
    shots_dir: Path | None = None,
) -> Path:
    """采集一个场景的 oracle 原始内存并产出规范观测流，返回 oracle.jsonl 路径。"""
    obs, scenarios, _tolerances = schema.load_manifests(data_dir)
    scenario = next(
        (s for s in scenarios.get("scenarios", []) if s.get("id") == scenario_id), None
    )
    if scenario is None:
        raise ValueError(f"未知场景: {scenario_id}")
    inp = prepare_capture_inputs(scenario, repo_root=repo_root, data_dir=data_dir)
    addresses = oracle_adapter.capture_addresses(obs)
    target = Path(out_dir) if out_dir is not None else repo_root / "analysis" / "contract" / scenario_id
    raw_dir = target / "raw"
    raw_dir.mkdir(parents=True, exist_ok=True)
    raw_path = raw_dir / "oracle.raw.jsonl"
    if raw_path.exists():
        raw_path.unlink()
    shots: list[tuple[int, str]] = []
    if shots_dir is not None:
        shots_dir = Path(shots_dir)
        shots_dir.mkdir(parents=True, exist_ok=True)
        for cp in shot_frames(scenario, inp.frames):
            shots.append(
                (
                    cp + inp.base_raw,
                    fceux_capture_win_path(shots_dir / f"{scenario_id}-f{cp}.png"),
                )
            )
    lua = build_capture_lua(
        inp, addresses, fceux_capture_win_path(raw_path), shots=shots
    )
    run_fceux_lua(lua, repo_root=repo_root, fceux_exe=fceux_exe, timeout_s=timeout_s)
    raws = read_raw_jsonl(raw_path)
    if raw_only:
        (target / "oracle.jsonl").unlink(missing_ok=True)
        return raw_path
    input_file = repo_root / str((scenario.get("input") or {}).get("file", ""))
    input_sha = hashlib.sha256(input_file.read_bytes()).hexdigest()
    header, records = oracle_adapter.build_stream(
        obs,
        scenario,
        raws,
        mapping_version=schema.mapping_version(obs),
        emitter={"kind": "oracle", "tool": "fceux-2.2.3", "build": "capture-v1"},
        input_sha256=input_sha,
        pre_roll_frames=inp.pre_roll,
    )
    stream_path = target / "oracle.jsonl"
    lines = [schema.canonical_json(header)] + [schema.canonical_json(r) for r in records]
    stream_path.write_text("\n".join(lines) + "\n", encoding="utf-8")
    return stream_path


def fceux_capture_win_path(path: Path) -> str:
    import fceux_capture

    return fceux_capture._win_path(str(path))
