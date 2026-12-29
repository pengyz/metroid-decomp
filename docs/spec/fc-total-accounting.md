# FC 总量口径与金值重录规则

日期：2026-12-09　HEAD：`a18226f5`（本卡取证时代码 `2403d851`；两者 `crates/` 无差，本卡只写本文件）
承接：`docs/findings/boot-fc-parity.md`（#431）、`docs/findings/tas-round23.md`（#449）、
`docs/spec/boot-iter-state.md` / `boot-iter-impl-map.md`（#436/#438）
状态：**卡面的 1377/1378 未被复现**；本文给出可复算口径与实际值 441/453，并解释
它与 #431 的「12 次」、#449 的「f467 5B」为什么能同时成立。

## §0 结论

1. **「FC 总量」只有一个可机械复算的定义**：`C0C5exec` = 从复位到首次
   GameEngine 前，`07:C0C5 INC FrameCount` 的**实际执行次数**（包含随后被覆盖的增量）。
   本 HEAD 实测 **FCEUX 441 / Rust 453，差 12**；不是卡面的 1377/1378。
2. `$2D` 的**逐帧末值差**（net）为 **441 / 452，差 11**。两者差 1 的原因是
   上电初值：FCEUX `$2D=FF`，第一次 INC 落到 `$00`；Rust 默认 0，第一次 INC 落到 `$01`。
   因此「执行次数差 12」与「末值差 11」不是矛盾，而是同一个首帧偏移。
3. #431 的 12 次、本文的 12 次按 `C0C5exec` 计；当前 HEAD 多计帧经插桩逐帧实数为
   **12 帧**：f2/f5/f6/f8/**f12**/f13/f14/f15/f16/f19/f27/f28，每帧恰好多 1 次
   （`f7` 实测 0 次，**卡面「f7 +2」不复现**）。分段：f1–465 差 12、f466–467 差 0、f468 后 0。
4. **卡面 1377/1378 无法从本仓任何现有 artifact 复现**。仓库里唯一出现「首 LOOP mr03
   index1377」的地方是 CPU trace 的行号/序号语境，不是 FC 增量；把它当 FC 是口径错误（C 级线索）。
   复算命令见 §1，任何后续文档不得再引用 1377/1378 作为 FC 总量。

## §1 `C0C5exec` 的复现（两侧独立）

### 1.1 FCEUX 侧（寄存器执行钩子，不读 `$2D` 值）

`tools/fceux_updates.py:7-10` 已规定 `C0C5` 是唯一 `INC FrameCount` 写点。
用 FCEUX Lua 的 `memory.registerexec(0xC0C5, ...)` 计数，到首个 `GameMode=0 && MainRoutine=3`
帧停：

```lua
local total=0; local frames=0; local first=0
memory.registerexec(0xC0C5, function()
  total=total+1
  if first==0 and memory.readbyte(0x1D)==0 and memory.readbyte(0x1E)==3 then
    first=frames+1
  end
end)
emu.registerafter(function()
  frames=frames+1
  if first~=0 then print(frames,total,memory.readbyte(0x2D)); os.exit(0) end
end)
```

实跑（2026-12-09，当前 ROM sha 由 `rom/` 门禁保证）：

```
frames=467 totalC0C5=441 firstGEframe=467 gm=0 mr=3 fc=184
```

命令骨架（完整 argv 同 `tools/fceux_capture.py:89-92`）：

```bash
OUT='Z:\\tmp\\f451\\out.txt' WINEDEBUG=-all xvfb-run -a wine analysis/traces/fceux-poc/fceux223.exe \
  -nothrottle -pause 0 -readonly 1 -playmovie 'Z:\...\movies\lordtom-metroid-100p.fm2' \
  -lua 'Z:\...\count.lua' 'Z:\...\rom\Metroid (USA).nes'
```

### 1.2 Rust 侧（临时插桩副本；仓库 `crates/` 零改动）

在 `git worktree add --detach /tmp/w451 HEAD` 的副本里，对**全部四个** FC 增量点
（`crates/legacy-core/src/frame/engine.rs:223-224`、`:378-379`，
`crates/legacy-core/src/frame/tick.rs:305`、`:339`）各加一行 `eprintln!("FCINC ...")`，
构建 `cargo build -p game-oracle --bin rust_screenshot`，跑同一 467 帧调度：

```
FCINC 总行数 453
site=tail 449 / site=settle 2 / site=sentinel 2
```

这与 `frame/tick.rs:338` 的 `title_no_return` 门、`engine.rs:218` 的 `pending_fc_inc`
分派一致；`engine.rs:302-303` 还有唯一一处 `wrapping_sub(1)`（撤销本拍尾 inc，不是增量）。

**复现边界**：插桩副本不是仓库交付物；交付物只有本 md。任何人可用上述 4 行 eprintln
在干净 worktree 复算 453；仓库代码没有为诊断加开关（AGENTS.md §3.8）。


### 1.3 三种口径对照（PMO 缩范围后必交）

| 口径 | FCEUX | Rust | 差 | 能解释什么 | 不能解释什么 |
|---|---:|---:|---:|---|---|
| `C0C5exec`（执行次数） | 441 | 453 | 12 | #431 的「12 帧多计」；总工作量差；f467 `$0405` 的相位偏移来源 | 首 GE 读值为 184 vs 195（差11） |
| `net $2D`（逐帧末值差之和） | 441 | 452 | 11 | 首 GE 读值 184 vs195；#449 的 f467 5B 是它的下游 | 执行次数的 12，因为上电首帧 FF→00 吞掉 1 |
| NMI 迭代（C0BC 入口） | 441 | 453 | 12 | 与 `C0C5exec` 同值：一次 C0BC 迭代收口恰一次 C0C5（`07:C0BC`/`07:C0C5`） | 独立信息量=0；不是第三个可分辨量 |

结论：#431 的 12、本文的执行差 12 用 `C0C5exec`；首次 GE 的 11 用 `net $2D`。
#449 的 f467 `$0405` 5B 不能用 FC 总量单独解释；它只说明两腿进入 GE 的相位/状态不同。
1377/1378 与上述三个口径都不匹配，按 §0.4 作废。

### 1.4 分段表（PMO 要求）

| 分段 | FCEUX `C0C5exec` | Rust `C0C5exec` | 差 | 说明 |
|---|---:|---:|---:|---|
| f1–465 | 439 | 451 | **+12** | 全部多计都在首次 GE 之前 |
| f466–467 | 2 | 2 | 0 | Rust 首 GE 在 f465（GM0/MR3），FCEUX 在 f467；两边各收口 2 次 |
| f468 起 | 0 | 0 | 0 | 本窗口已对齐 |

上表由 `/tmp/f451/r3.err` 的 `FRAMEBEGIN`/`FCINC` 逐帧计数 + `/tmp/f442/rams.bin` 生成；
合计 439+2=441、451+2=453。**卡面 1377/1378 的「差1」在分段表里没有对应格**：
两侧真正差 12（执行口径），且全部在 f1–465。

## §2 逐拍归属（当前 HEAD 实测）

口径：每帧 `07:C0C5` 实际执行次数（插桩 `FRAMEBEGIN/FCINC`）。
实测多计 **12 帧，每帧 +1**；FCEUX 逐帧 `$2D` 增量对照给出 `emu=0/rust=1`。

| 帧 | Rust 产生点 | GM/MR/TR | 触发例程（bank:addr） | 级 |
|---|---|---|---|---|
| f2 | settle（`engine.rs:376-380`） | 1/0/1 | boot 前导收口 `bank07:C0C5` ← `WaitNMIPass bank07:C42C`（B） | B |
| f5 | settle | 1/0/2 | 同上 | B |
| f6 | sentinel（`tick.rs:303-308`） | 1/0/2 | title 链完成拍 `bank07:C0C5`（cursor=0xFF） | B |
| f8 | tail（`tick.rs:338-340`） | 1/0/3 | title 链普通步 `bank07:C0C5` | B |
| f12 | sentinel | 1/0/22 | title 链完成拍 `bank07:C0C5` | B |
| f13 | tail | 1/0/22 | title 链 NmiYield 返回 `bank07:C0C5`（`WaitNMIPass 07:C42C`） | B |
| f14 | tail | 1/0/22 | 同上 | A（C0BC/C114 有事件、E.inc=0） |
| f15 | tail | 1/0/22 | 同上 | B |
| f16 | tail | 1/0/22 | 同上 | B |
| f19 | tail | **0/2**/22 | `MoreInit bank07:C81D` 入口（`ScreenOff bank07:C439` 前） | A（E.FC=1/E.inc=0） |
| f27 | tail | 0/8/22 | MoreInit 后段（`SetupRoom 07:EA2B` 窗口） | B |
| f28 | tail | 0/8/22 | MoreInit→SamusInit 边界（`ScreenOn bank07:C447`） | A（E.FC=1/E.inc=0） |

**结论**：12 次不是一个点位的算错，而是三段不同控制流各多收口一次：
title 链（f2/f5/f6/f8/f12/f13/f14/f15/f16）、MoreInit 入口（f19）、MoreInit 后段/边界（f27/f28）。
ROM 唯一写点始终是 **`bank07:C0C5`**（`refs/m1disasm/SRC/prg7_engine.asm:207`）；
上表「例程」是触发该写点的控制流位置，不是第二个写点。

**f7 +2 的更正**：卡面要求解释 f7 的 +2；当前 HEAD 插桩实测 `f7` 的 `C0C5` 执行 **0 次**
（f7 帧末 `$2D` 与 f6 相同）。`f7 +2` 是 #431 之前某版分析/卡面遗留，不可在本文复现，
按「卡面前提不成立」登记，不硬编一个理由。

**归属边界**：上表 bank:addr 只到「触发例程」级；每帧精确调用返回地址需 CPU trace
（在 `C0C5` 读栈返回地址），本卡不做，也不伪造。

### 2.2 #431 的 12 帧（历史基线，供对照）

#431 基线 HEAD `e8d24442`，`analysis/verify/431/extra_incs.csv` 给出
f2/5/6/8/9/13/14/15/16/19/20/28（每帧 +1，无 +2）。与当前 HEAD 的差异：
f9/f20 已消失，f12/f27 新出现，帧集合整体平移；**总数仍 12**。
历史表里的 `settle/sentinel/tail/pending` 与本文同名，ROM 对应同为 `bank07:C0C5`。

## §3 上电初值## §3 上电初值 `$2D=FF` vs Rust 0（单独成节）

- FCEUX 上电 `$2D=FF` 是 RAM 未初始化（A：`rams.bin` f1 页偏移 `$2D`）；Rust
  `Manager::default` 不写 `$2D`，读取为 0（`crates/legacy-core/src/state.rs:210` 附近手写 Default）。
- 第一次 `INC`：FCEUX `FF→00`，Rust `00→01`。所以**执行次数相同**时，两侧末值天然差 1；
  反过来，末值差 11 对应执行差 12。
- 「只补 no-return 会差 2」**实测不成立**：上电初值造成的固定偏移是 **1**（执行差 12 −
  末值差 11 = 1），不是 2。no-return 只覆盖 title 链（当前 HEAD 的 f3/f7/f9/f13–16），
  不覆盖 f19/f27/f28 的 AreaInit/MoreInit；按本文口径，只补 no-return 的预测是
  「执行差从 12 降到 ≥3」。任何声称「差 2」的文档必须给出另一次生成者，
  否则按本文数字更正。
- 上电初值不应通过「Rust 也初始化为 FF」来对齐：ROM 没有写 `$2D=FF` 的指令，FF 是硬件
  RAM 随机态；把它写进代码会制造一个新的未取证行为。正确做法是让首帧执行次数对齐，
  末值差自然收敛为 0。

## §4 金值重录规则（card_e / h3 / morphball）

### 4.1 现有金值来源

| 金值 | 文件:行 | 断言对象 | 当前锚 |
|---|---|---|---|
| card_e 淡入轨迹 | `crates/game-oracle/tests/card_e_animi_anchor.rs:18`（`FADE_GOLDEN`）、`:116-117` | f350–800 逐帧 `$2C Timer3` + `$300 status` | 双腿 0 差 |
| card_e f800 四件 | 同文件 `:137-139` | `$303..$306` | 10/02/0C/0D |
| h3 敌槽 | `crates/game-oracle/tests/h3_enemy_slot_anchor.rs:62-69` | f800 `$441/$451/$445/$455` + 全槽 bit6 | BD/5D/1A/5A |
| morphball 敌/轨迹 | `crates/game-oracle/tests/morphball_traj_anchor.rs:15`、`:22`、`:89-90` | f820–860 位形、f1524/1560 轨迹 | 双腿 0 差 |

### 4.2 重录的硬门槛（缺一不可）

1. **A 级来源**：新金值必须来自一次可复现的原生运行 artifact（FCEUX 截屏/RAM dump 或
   CPU trace），附 `run_id`/`sha256`/帧号/域（native_h=224, model_h=240, y_offset=8）；
   不得从 Rust 输出反推，也不得因为「测试红了」直接改常量。
2. **同一输入**：ROM sha256、movie/inputlog sha256、调度文件 sha256 与旧金值记录一致；
   换 ROM/换 movie 必须另立金值与版本号。
3. **批准人**：Human 或 PMO 在 Thread 明确批准重录；实现者不得自批（#425 教训：
   card_e f797 status 255↔1 可由首 GE 相位翻转，任何「顺手对齐」都会掩盖真差）。
4. **记录位置**：金值常量旁写 `// 重录：<日期> <run_id> <artifact sha>`；
   同时在 `docs/findings/` 追加一节，列旧值/新值/差异帧/批准人，不删除旧记录。
5. **双向验证**：重录后必须同时跑该锚与 `tools/parity_guard.py tas --frames 2400 --start 28`，
   并给出 TAS 首分歧与 L4 是否变化；只让锚绿、TAS/L4 变红 = 不通过。

### 4.3 禁止事项

- 禁止把 `FADE_GOLDEN`/`ENEMY_GOLDEN`/`TRAJ_GOLDEN` 改成 Rust 当前输出；
- 禁止用容差/白名单吸收金值差；
- 禁止只改 `card_e` 而不说明它对 h3/morphball 的影响（三者共享首 GE 相位）。

## §5 可证伪预测

| # | 预测 | 判据 | 否证 |
|---|---|---|---|
| P1 | 若只补 title no-return，`C0C5exec` Rust 从 453 降到 444±1 | 按 §1 重跑 | 若仍453，no-return 未覆盖 f3/f7/f9/f13–16 |
| P2 | 若同时补 title+AreaInit+MoreInit 三段的「不返回主循环」语义，`C0C5exec` =441 | 按 §1 重跑 | 若 ≠441，存在第四类多计 |
| P3 | 执行次数对齐后，f467 `$2D` 末值 =184（FCEUX） | `/tmp/f451` 同法跑 467 帧 | 若末值188/195，仍有初值或撤销拍 |
| P4 | 执行次数对齐后，`$2D` 逐帧末值差 11→0 | 逐帧表 | 若 0 但 `$0405` 仍 5B，则 5B 不由 FC 总量单独决定 |
| P5 | 1377/1378 在任何现有 artifact 中无法复算 | 全仓/analysis grep + §1 | 若给出生成者与命令，按新证据更正本文 |
| P6 | FC 总量实现对齐后，首分歧落在 **f467 之后某帧**（不承诺具体帧号） | `tas_replay_diff.py replay --frames 2400 --start 28` | 若首分歧仍 ≤f467，FC 总量不是唯一原因 |

## §6 边界与假设

- **已证实（A）**：`C0C5` 唯一写点；FCEUX `C0C5exec=441`、首 GE f467、`$2D=184`；
  当前 HEAD 四产生点与 453 次执行；`$2D` 初值 FF/0 的首次落点差。
- **B 级**：上表逐帧归属；四产生点的语义命名；#431 12 帧与当前 10 帧的对照。
- **C 级假设（未采纳）**：1377 曾是 CPU trace 行号；`$2D` 初值 FF 可能与 PPU 上电时序有关。
- **未覆盖**：f1 的首帧「执行1、末值0」如何进入 #431 表；title 每个 NmiYield 的
  ROM 行号映射；`card_e` 金值重录只在本文给规则，未执行重录。
