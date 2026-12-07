# boot init 逐拍等待序列与状态机规格

日期：2026-12-07　HEAD：`12058964`　写面：本文件　`crates/` 零改动

> 卡面引用“#433 证明 Rust 一拍跑完 ROM 约 12 个 NMI 的 boot init”。本文件把“12”拆成可实现的
> 等待/迭代边界，不把 12 当成 12 次显式 `WaitNMIPass`——实测见 §3。
> 前序：`docs/spec/boot-wait-ownership.md`（#426，状态机所有权）、`docs/findings/boot-fc-parity.md`（#431，f1–60 表）。

## §0 结论

1. **一次 MainLoop 迭代只由 `C0BC` 打开、由 `C0C5 INC $2D` 关闭**；二者之间的所有等待
   （`WaitNMIPass`/`WaitNMIPass_`/`ScreenOff`/`ScreenOn`/`ScreenNmiOff`）都属于**当前已打开的迭代**，
   不得新开 `C0BC`，也不得 `INC $2D`。
2. **boot init 不是一次迭代**：`boot_pre_spin` 里的 RAM/VRAM/OAM 清理、InitBank 的
   `ScreenNmiOff` 等待、`MoreInit` 的 ScreenOff/ScreenOn 等待、title 的 NmiYield 都是
   **跨帧 continuation**。Rust 当前把它们放在一拍里跑完，而 ROM 在这些点把 CPU 停在
   `WaitNMIPass` 自旋里等下一个 NMI。
3. **实现卡应落显式状态机**（§4）：`Reset→PreSpin→IterOpen→GoMain→Waiting(n)→Closing→Closed`；
   等待用“保存 continuation（调用点）”而不是“保存帧号”；`INC $2D` 只允许在 `Closing→Closed` 一步。
4. 可证伪：实现后 FCEUX f1–f16 仍无新 `C0BC`，Rust 也不得在 f1–f16 新开迭代；
   Rust f1–60 的 INC 从 46 降到 34（#431 口径），首 GE `$2D` 从 195 到 184。

## §1 ROM 等待序列（按 bank:addr）

数据源：`refs/m1disasm/SRC/prg7_engine.asm`（行号均实读）。

### 1.1 三个底层等待原语

| 原语 | 地址 | 行为 | 退出条件 |
|---|---|---|---|
| `WaitNMIPass` | `07:C42C`（`:1108`） | `jsr ClearNMIStat`（`$1A←0`）→ `lda NMIStatus / beq` 自旋 | NMI 把 `$1A` 置 1 |
| `WaitNMIPass_` | `07:C43F`（`:1133`） | 同 `WaitNMIPass`，但入口带 `A`（写 `PPUMASK_ZP`） | 同上 |
| MainLoop 尾等待 | `07:C0CB`（`:214`） | `sta NMIStatus`→`lda NMIStatus/bne` 自旋 | NMI 置 `$1A=1` |

`ClearNMIStat 07:C434`（`:1119`）：`lda #$00 / sta NMIStatus / rts`。

### 1.2 包装原语

| 例程 | 地址 | 组成的等待 |
|---|---|---|
| `ScreenOff` | `07:C439`（`:1123`） | 清 `PPUMASK` 的 BG/OBJ 位 → fallthrough `WriteAndWait` → `WaitNMIPass_`（**1 次**） |
| `ScreenOn` | `07:C447`（`:1142`） | 置 BG/OBJ 位 → `WriteAndWait` → `WaitNMIPass_`（**1 次**） |
| `ScreenNmiOff` | `07:C45D`（`:1165`） | `jsr WriteAndWait`（**1 次**）→ 写 `PPUCTRL` 关 NMI |
| `NMIOn` | `07:C487` | 只写 `PPUCTRL` 使能 NMI，**不等** |

### 1.3 boot/init 的实际调用链

| 阶段 | ROM 链 | 跨帧点 |
|---|---|---|
| 上电 prelude | `Reset → boot_pre_spin`（RAM 清、PPU 初始化、`ClearNameTables C158`、`EraseAllSprites C1A3`、`CheckBankSwitch C4DE`） | 不显式 `WaitNMIPass`；但 VRAM/CHR 写入量按 ROM 周期远超一帧，硬件上必然跨 NMI（B） |
| bank init | `CheckBankSwitch C4DE → BankInitTable C51F → InitBank0 C531`：`ScreenNmiOff C45D` → CopyMap/清名表/装星/InitTitleGFX → `NMIOn` | `ScreenNmiOff` **1 次等待** |
| 进游戏 | `IsEngineRunning CA18 → SwitchBank CA23`→ bank1 `InitBank1 C552`：`ScreenNmiOff` → GFX → `NMIOn` | 每次换区 **1 次等待** |
| AreaInit | `AreaInit 07:C801`（`:1826`） | **无等待**（只 inc MainRoutine、清精灵、`IsEngineRunning`） |
| MoreInit | `MoreInit 07:C81D`（`:1843`）：首 `jsr ScreenOff C439`（`:1871`）→ 清 RAM/SetupRoom/按行写名表 → 尾 `jmp ScreenOn C447`（`:1925`） | **2 次等待**：ScreenOff、ScreenOn |
| SamusInit | `SamusInit 07:C8D1`（`:1971`） | **无等待**（写 MR=8/Timer3、音乐、坐标、rts） |
| 标题链 | `prg0_title.asm` 的 `ClearAll :2331`、`DisplayPassword :2811`、`PasswordToScreen :2888` 等 `jsr WaitNMIPass C42C` | 每个 NmiYield **1 次等待** |

### 1.4 `C0BC` 与 `C114`

```
MainLoop 07:C0BC
  jsr CheckBankSwitch C4DE
  jsr UpdateTimer C266
  jsr GoMainRoutine C114   ; 内部分派 title/AreaInit/MoreInit/SamusInit/GameEngine
  inc FrameCount C0C5      ; ← 唯一关闭迭代/自增点
  sta NMIStatus / 自旋 C0CB ; ← 等待下一次 NMI
```

- `C114` 是**迭代体内**的分派，不是新边界；`C0BC` 才是边界。
- 任何在 `C114` 内部发生的 `WaitNMIPass`，都还在**同一次** `C0BC` 迭代内：恢复后继续 `C114`，
  回到 `C0C5` 才 `INC`，然后 `C0CB` 等下一 NMI。
- 因此“一个 Rust tick 压缩 12 个 NMI”不是“12 次 C0BC”，而是**一次 C0BC 内部跨了 12 个 NMI 才走到 C0C5**（或 boot prelude 的 12 个 NMI 长度）。

## §2 FCEUX f1–f16 vs Rust 逐拍表

数据源：`analysis/verify/431/boot_frames.csv`（行 f1–f16，生成脚本 `analysis/verify/431/analyze_boot.py`）。
FCEUX `$2D` 在 f1–f16 恒 `FF`（不可读，A）；`C0BC` 只在 f14 命中一次（A）；其余帧无 C0BC/C114（A）。

| f | FCEUX 阶段（B） | F FC | F C0BC/C114 | Rust 阶段 | R FC(入→出) | R 迭代源 | 等级 |
|---:|---|---:|---|---|---:|---|---|
| 1 | 上电/PPU 预热 | FF | 0/0 | boot_pre_spin 后的 title 首拍 | 0→0 | — | A 事件 / B 阶段 |
| 2 | 预热 | FF | 0/0 | title 链 | 0→1 | settle | A |
| 3 | 预热 | FF | 0/0 | title 链 | 1→1 | — | A |
| 4 | 预热 | FF | 0/0 | title 链 | 1→1 | — | A |
| 5 | 预热 | FF | 0/0 | title 链 | 1→2 | settle | A |
| 6 | 预热 | FF | 0/0 | title 链 | 2→3 | sentinel | A |
| 7 | title 可见（GM=1） | FF | 0/0 | title 链 | 3→3 | — | A |
| 8 | title 等待 | FF | 0/0 | title 链 | 3→4 | tail | A |
| 9 | title 等待 | FF | 0/0 | title 链 | 4→5 | tail | A |
| 10 | title 等待 | FF | 0/0 | title 链 | 5→5 | — | A |
| 11 | title 等待 | FF | 0/0 | title 链 | 5→5 | — | A |
| 12 | title 等待 | FF | 0/0 | title 链 | 5→5 | — | A |
| 13 | title 等待 | FF | 0/0 | title 链 | 5→6 | sentinel | A |
| 14 | **首个 C0BC/C114**（仍在 init 链） | FF | 1/1 | title 链 | 6→7 | tail | A 事件 / B 解释 |
| 15 | 首迭代等待尾 | FF | 0/0 | title 链 | 7→8 | tail | A |
| 16 | 首迭代等待尾 | FF | 0/0 | title 链 | 8→9 | tail | A |

- FCEUX 的 FC 在 f1–f16 不可读（`$2D=FF`）是**上电 RAM 未初始化**，不是“没有 FC”；A 级只到“值不可读”，阶段标签是 B。
- Rust f1–f16 已有 9 次 INC（f2/5/6/8/9/13/14/15/16）；FCEUX 到 f16 仍未产生可读 INC。**#431 的 12 帧多计是 f1–f28 全表统计，不是 f1–f16 的9帧**：f19/f20/f28 再加3。

## §3 “一拍压缩 12 个 NMI”对应哪些真实跨帧点

`docs/findings/tas-round20.md` 的“约 12 个 NMI”是**周期/边界等价**，不是 12 个显式 `WaitNMIPass` 调用。可实现的拆分：

1. **boot prelude 的硬件长度**：`ClearNameTables C158`（4 页 ×1280B PPUDATA 写）、`EraseAllSprites C1A3`、CHR 装载等，按 ROM 周期合计 >1 帧；Rust 在其一拍内无 NMI 打断地跑完（B，由 PPU 写量与帧预算推断；本卡不做周期级重算）。
2. **InitBank 的 `ScreenNmiOff`**：每个 bank 一次 `WriteAndWait`（A）。
3. **MoreInit 的 ScreenOff/ScreenOn**：两次 `WaitNMIPass_`（A）。
4. **title 链的 NmiYield**：`prg0_title.asm` 的 `WaitNMIPass`，每个 shell 步一次（A）。
5. **MainLoop 尾 `C0CB`**：每次正常迭代一次（A）。

因此状态机要覆盖的不是“12 个固定分支”，而是**上述五类跨帧点**；每类消耗一拍、保存 continuation、不新开 C0BC、不 INC。

## §4 状态机转移表（实现卡可直接照写）

### 4.1 状态

```text
Reset        // 上电，FC 未初始化
PreSpin      // boot_pre_spin：RAM/VRAM/OAM 初始化；可跨多拍
IterOpen     // 已执行 C0BC、尚未 INC
GoMain       // C114 内部分派
Waiting      // 当前迭代内等待 NMI；保存 resume 点
Closing      // 等待清零，准备 C0C5
Closed       // 已 INC，等下一 C0BC
Fault        // 非法转移（fail-loud）
```

### 4.2 事件与转移

| 当前 | 事件 | 动作 | 下一 |
|---|---|---|---|
| Reset | 上电 | 清 `iter_state`；不碰 FC | PreSpin |
| PreSpin | 一拍预算到 / 显式 wait | 保存 `resume=stage_index`；不 INC | Waiting |
| PreSpin | 全部完成 | 置 `C0BC` 入口 | IterOpen |
| IterOpen | `C0BC` 进入 | `open_iteration()`；记录 `waits=0` | GoMain |
| GoMain | `C114` 分派 | 执行 title/AreaInit/MoreInit/SamusInit/GameEngine | GoMain 或 Waiting |
| GoMain | `ScreenOff/ScreenOn/ScreenNmiOff/WaitNMIPass` | `request_wait()`；保存 `resume=call_site`；结束本拍 | Waiting |
| Waiting | NMI 到（`$1A=1`） | `waits-=1`；若 >0 继续等；若0恢复 `resume` | GoMain / Closing |
| GoMain | 返回 `C114` 且无等待 | 进入 `C0C5` | Closing |
| Closing | `waits==0` | `INC $2D`；`close_iteration()` | Closed |
| Closed | `C0CB` 等到 NMI | 下一拍 `C0BC` | IterOpen |
| 任意 | 二次 close / 未 Open 就 wait | `Fault`（debug panic，release fail-loud） | Fault |

### 4.3 resume 语义（必须与帧号解耦）

- 保存的是**调用点 token**（例 `MoreInit/screen_off`、`MoreInit/screen_on`、`title/NmiYield`），不是帧号或“剩余帧数”。
- 恢复时从 token 的**下一条指令**继续；`C0BC` 不重入，`C114` 不重跑。
- 一个等待消耗**恰好一拍**；同一拍内不得“等完再开新迭代”。
- `C0BC`/`C114`/`C0C5` 三者的关系固定为：`C0BC` 只在 Closed 后；`C114` 只在 IterOpen 内；`C0C5` 只在 Closing 一次。

### 4.4 与现有实现的接口

- `frame::open_iteration/request_wait/close_iteration`（同 #426 §4.1）。
- `world::request_wait(resume_token)` 只声明等待，不 close/不 INC。
- `title::NmiYield` 转成 `request_wait(TitleYield)`；`ScreenOff/ScreenOn/ScreenNmiOff` 各转成对应 token。
- `boot_pre_spin` 拆成 stage 列表（copy_map/clear_pages/clear_name_tables/erase_sprites/check_bank_switch），每 stage 完成后检查本拍预算；超预算则 `Waiting(PreSpin,stage)`。

## §5 可证伪预测

1. 实现后 FCEUX f1–f16 仍无新 C0BC，Rust 也不得在 f1–f16 新开迭代；Rust f1–60 INC 从 46 → 34（#431 口径）。
2. 首 GE `$2D` 195 → 184；`f467 $0405` 5B 是否消失**不在本卡断言**（#425 已证相位机制单独不能保 card_e）。
3. 反例：若只做“等待拍不 INC”而不保存 continuation，会出现 f14/15/16 反复进入同一 `C114` 或永久 Waiting；测试应断言“每个 token 只恢复一次”。

## §6 边界与复跑

- 本卡只写本文件；`crates/` 零改动；不按帧号/奇偶特判。
- 数据源：`analysis/verify/431/boot_frames.csv`、`analysis/verify/338/{fceux,rust}_boot_iterations.tsv`、`refs/m1disasm/SRC/prg7_engine.asm`。
- 复跑：

```bash
python3 gates/cli.py check          # PASS=25/FAIL=0/SKIP=3/TOLERATED=1
head -17 analysis/verify/431/boot_frames.csv | column -s, -t
sed -n '199,230p;1108,1185p;1826,1930p' refs/m1disasm/SRC/prg7_engine.asm
```
