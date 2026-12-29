# M3 族修复规格（rev1，2026-12-01）

> 结论先行：**#276 与本次复核都表明 #278 卡面的「密码 4 帧连续触发、emu `$0431` 每帧 +1、Rust 只 +1」不成立。**
> M3 不是独立相位缺陷，而是 M2（f22448 起）对象页长差的第二签名阶段。
> 本规格不提供 M3 专用补丁；给出的是「先证伪卡面前提」＋「M3 归并到 M2 的修复契约」。

## 0. 卡面前提核对（A 级读数）

### 0.1 `$0431` 在 f22914–f22917 没有 +1 序列

数据源：
- emu：`/tmp/r257s/emu/seg-*.jsonl`（120540 帧，官方分段；`w.ens` 256 B = `$0400-$04FF`）
- rust：`/tmp/r257s/rust.state.jsonl`（`w.iram`，`$0100` 起，故 slot 偏移 = `0x300 + 16*slot`）

`$0431 = $0400 + 3*16 + 1 = Ens.3.x`（槽布局见 `crates/legacy-core/src/memmap/object_slot_face.rs:99-126`）。

| frame | emu `$0431` | rust `$0431` | 说明 |
|---:|---:|---:|---|
| 22912 | 0x88 | 0xE3 | 两侧常数，不相差 1 |
| 22913 | 0x88 | 0xE3 | 同上 |
| 22914 | 0x88 | 0xE3 | 卡面所谓「四帧起点」 |
| 22915 | 0x88 | 0xE3 | 卡面所谓「+1」 |
| 22916 | 0x88 | 0xE3 | 同上 |
| 22917 | 0x88 | 0xE3 | 同上 |

`emu − rust` 在六帧恒为 `0xA5`（0x88−0xE3 mod 256），不是 0x0C−0x07=0x05。
⇒ **卡面里的 0x0C/0x07 在当前产物中不存在；「每帧 +1」也不存在。**

### 0.2 M3 的起始不是密码触发的 4 帧

M3 四段（#276 复算）：`22915-23084`、`47280-64586`、`98454-101759`、`113949-114985`，合计 21820 帧。
但 f22448 起已经是 27 B 的同页差，22449–22452 27 B、22910 23 B、22915 26 B，22448→22915 **没有回到相等页**。
⇒ M3 是 M2 长差的延续/第二签名，不是「密码后新族」；#276 已按此归并。

## 1. 密码触发链路（A 级，为什么它不会产生 4 帧连续）

### 1.1 ROM 调用链

1. `PauseMode ; 07:C9B1`（`refs/m1disasm/SRC/prg7_engine.asm:2138-2166`）
   - 条件：`Joy2Status & (BUTTON_A|BUTTON_UP) == (BUTTON_A|BUTTON_UP)` 且 `EndTimer+1 == 0`。
   - 动作：`GamePaused←0`；`inc MainRoutine` **一次**。
   - 该例程在 MainRoutine 表中是索引 5；`inc` 后变 6=GoPassword。它是 **mr=6 的唯一产生点**。
2. `GoPassword ; 07:C9C4`（`prg7_engine.asm:2170-2182`）
   - `TitleRoutine←_id_DisplayPassword`（`$19`）
   - `BankSwitchPending←1`（切 intro 页）
   - `SFXNoiseInitFlags($0680) |= sfxNoise_SilenceMusic`，即 **bit0=0x01**，不是 bit7
   - `jmp ScreenOff`
3. `DisplayPassword ; 00:9359`（`prg0_title.asm:2795-2822`）
   - `Timer3` 归零后 `ClearAll`（关屏/清名表/清精灵，**不清 `$0400-$04FF`**）
   - 画 "PASS WORD"、`InitPasswordFontGFX`、`CalculatePassword`、`PasswordToScreen`

这条链是 **一次性移交**：`MainRoutine` 5→6 只发生一次；GoPassword 不回到 5，也不在每帧重触发。
所以「密码连续触发的四帧每帧 +1」在 ROM 语义上没有来源。

### 1.2 Rust 对应落点

| 环节 | 文件:行 | 行为 |
|---|---|---|
| PauseMode | `crates/legacy-core/src/frame/tick.rs:477-492` | `Joy2Status & 0x88 == 0x88` 且 `END_TIMER+1==0` 时 `MAIN_ROUTINE += 1`（5→6） |
| 主例程分派 | `crates/legacy-core/src/frame/tick.rs:406` | `5 => pause_mode`、`6 => go_password` |
| GoPassword | `crates/legacy-core/src/frame/tick.rs:502-511` | `TITLE_ROUTINE←0x19`、`BANK_SWITCH_PENDING←1`、`silence_music`、清 `$FE` bit3/4 |
| 移交面纯函数 | `crates/legacy-core/src/ui/password.rs:36-48` | 同三写集（`$1F/$24/$0680`） |

Rust 的 PauseMode 与 ROM 一样是「按一次、进一次」；没有逐帧重入点。
⇒ 候选 A（状态标志每帧被重触发）**在 ROM 与 Rust 两侧都不成立**；候选 B（输入事件锁存位置不同）也不能解释四帧，因为 `Joy2Status` 不是持续触发器，且 P2 事件在参考跑里只出现一次。

### 1.3 `$0680` 的位义

`SFXNoiseInitFlags`（`constants_ram.asm:1145`）只有 bit0=`sfxNoise_SilenceMusic` 在本链被置位；bit7 无任何本链使用者。
卡面「`$0680` bit7 判定点」是把声音静音旗当密码判定点，**事实错误**。

## 2. M3 的真实形态（承接 #276）

f22915 槽级（emu/rust）：

| slot | emu `$0430-$043F` 关键 | rust | 差 |
|---|---|---|---|
| 0 | `1C 48 ...` | `78 BC ...` | Y/X 整页残留 |
| 3 | `C8 88 ...` | `28 E3 ...` | Y/X 整页残留 |
| 4 | `29 C8 ...` | `28 B1 ...` | Y/X 整页残留 |
| 5 | `2B 68 ...` | `28 50 ...` | Y/X 整页残留 |
| 2 | `38 8C ... d05 54` | `38 8C ... d05 56` | 仅 data05 bit6 |

与 f22448 几乎同形（#276 表），不是密码屏新建的对象。

## 3. 根因候选（含否证路径）

- **A（选定，B→A 需要一次实验）**：对象页 `$0400-$04FF` 在死亡/密码/新游戏路径上没有被完全重建，旧槽残留；Rust 与 emu 的写集在某一步不同，导致 f22448 起整页分叉，f22915 只是同一长差的后续签名。
  - 否证：若在 f22448 之前两侧对象页逐字节相等、且 f22448 后某一步写集相同，则 A 假。
- **B**：`MoreInit`（`07:C81D`）里的 `DestroyEnemies($C8BB)` / `SetupRoom` 写集与 Rust `world/room_load.rs:39` 的实现不完全相同（清除范围/顺序/调用次数）。
  - 否证：逐写点对齐两侧 `$0400-$04FF` 写日志；若写集完全相同，B 假。
- **C（已排除）**：密码/PauseMode 逐帧重触发。见 §1：5→6 只一次，`$0680` bit0 与 bit7 无关。

## 4. 修复契约（不写 M3 专用补丁）

### 4.1 先做 M2 定界（必须）

在 f22440–f22920 窗口，以 `ctwrite 0400-04FF` 逐笔记录两侧对象页写：
- emu：`tools/scenario_capture.lua` 的 `ctwrite`（注意窗口帧）。
- Rust：`rust_screenshot` 的 APU/RAM 桶或新增 `write_ram` 追踪（仅测试构建）。

对齐三项：
1. 谁清 `$0400-$04FF`（应为 0 次；ROM `DestroyEnemies` 只清 `$0097-$00DE` 与 `$6AF4-$6BF3`）；
2. MoreInit 的 `DestroyEnemies` 调用次数（ROM 1 次/新游戏）；
3. `SetupRoom` 写哪些槽（只写本房对象）。

### 4.2 最小变更（伪代码，待 4.1 读数二选一）

```text
more_init():
    erase_all_sprites()
    destroy_enemies()          # 精确 ROM 写集：$97-$DE + EnsExtra，不清 $0400-$04FF
    setup_room()               # 只写本房对象
    # 不要新增“清对象页”补丁：ROM 没有这一步
```

若 4.1 证明 Rust 在 MoreInit 之外多写/少写了一页，则只改对应写点，不引入 M3 特判。

### 4.3 禁止

- 不得按 f22915/f22917 帧号或 `$0431` 值特判。
- 不得给对象页加「新游戏清 256 B」——那会改变 ROM 保真行为（D4）。
- 不得改 PauseMode/GoPassword 的调用次数来凑四帧。

## 5. 可证伪预测

- P1：若 M2 在 f22448 的首次 27 B 差被修到 0，则 f22915 的 26 B 应消失或降为 0，M3 并入 M2。
- P2：若 f22448 修好后 f22915 仍差，则 M3 是第二个独立写集问题，届时再开 M3 卡；本规格的归并结论被否证。
- P3：若在 f22448 前就已差，则 M3 起点应前移到该帧，而不是 22915；#276 的区间需更正。

## 6. 边界

- 本卡只写 `docs/spec/m3-fix-plan.md`；`crates/` 零改动。
- `/tmp/r257s` 与 `/tmp/r199full` 为可再生分析产物；本规格的读数命令见 §0/§1。
- 卡面事实错误（0x0C/0x07、4 帧 +1、`$0680` bit7）已在 §0/§1 逐条更正；若 PMO 要保留原编号，请以本规格的实测前提为准。

## 7. 证据分级

| 结论 | 级别 | 证据 |
|---|---|---|
| `$0431` 六帧常数 0x88/0xE3，无 +1 | A | `/tmp/r257s` 两侧帧表 |
| 密码链一次移交（5→6），无四帧重触发 | A | `prg7_engine.asm:2138-2182`、`frame/tick.rs:477-511` |
| `$0680` 本链只置 bit0 | A | `constants_ram.asm:1145`、`GoPassword` 原文 |
| M3 起点 22915 前无相等页 | A | f22448/22910/22915 字节表 |
| M3 并入 M2（对象页长差） | B | #276 槽级表 + 尚无写日志 |
| A/B 候选哪个为真 | B | 需 §4.1 ctwrite 实验 |
