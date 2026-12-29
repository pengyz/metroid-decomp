# `$74 InArea` 全片恒 0 定界：未写 / 别名 / 载房不设

> 卡：#578。写面：本文件。`crates/` 零改动。
> 结论先行：Rust **有** `$74` 写点，地址就是 `$0074`，不是别名；120347 帧里
> **电梯换区核从未执行**（`Elevator.status` 全片恒 0），所以写到不了；
> `SetupRoom` 路径不设 `$74` 是 ROM 原样，不是移植漏写。
> 另外，卡面说的“FCEUX 133 段非零窗”不是 `$74`，是 `$FC ScrollY`；`$74`
> 实测是 **10 个值段、8 个非零段**，见 §3。

## 1. ROM 写点

`InArea` = `$74`（`refs/m1disasm/SRC/constants_ram.asm:627`）。

| 写点 | bank:addr | 写什么 |
|---|---|---|
| `SwitchBank` | `07:CA23` | `sta InArea`：把 A 原样存区号（含 `$10` 位），随后 `and #$0F` 选 `BankTable`。唯一运行期换区写点。 |
| `InitBank1` | `07:C552`（`sta InArea` 在 `07:C56D` 前的 `sta InArea`，本文件行 1412） | 若 `MainRoutine != GameEngine`，清 `MainRoutine=0` 并把 `InArea` 写成 **0**（Brinstar），随后 `ClearRAM_33_DF`。 |
| `LoadPasswordData` | `00:8D12`（`sta InArea` 在 `00:8D33` 前，`prg0_title.asm:1863`） | 从密码 `PasswordByte+$08 & $3F` 读起始区。仅密码/新游戏路径。 |
| `IsEngineRunning` | `07:CA18` | 本身不写；`MainRoutine==GameEngine` 时跳 `SwitchBank`，`MainRoutine==IncrementRoutine` 或其它时 RTS。 |

写入调用者只有两处：`ElevatorD8BF`（`07:D8BF`，换区核，`ora #$10` 后 `jsr
IsEngineRunning`）与 `AreaInit`（`07:C801`，`lda #$10 / jsr IsEngineRunning`，但此时
`MainRoutine` 已 `inc` 成 MoreInit，`IsEngineRunning` 直接 RTS，不写）。

### 1.1 ROM 读点

`InArea` 在 ROM 的读点（行号为 `refs/m1disasm/SRC/`）：

| 文件:行 | 上下文 | 读法 |
|---|---|---|
| `prg0_title.asm:1768` | 密码出码 | 原值存 `$6990` bits0-5 |
| `prg0_title.asm:2721/2752` | 标题/密码 | 原值 |
| `prg7_engine.asm:1997` | `SamusInit`（`07:C8D1`） | `and #$0F`；非 Brinstar 则 `lsr ScrollDir` |
| `prg7_engine.asm:2302` | `SaveGameData` | 原值 |
| `prg7_engine.asm:4555` | `ElevatorD8BF` 调色板 | `cmp #$12` 判 Kraid/Tourian/Ridley |
| `prg7_engine.asm:5024` | 电梯/淡入相关 | `ldy InArea` |
| `prg7_engine.asm:5946` | 爆炸绘制 | `cmp #$13` 判 Tourian |
| `prg7_engine.asm:6022/6049` | 结束/结局路径 | 原值 |
| `prg7_engine.asm:8632` | `CheckBlastTile`（`07:D651`） | `cmp #$11` 判 Norfair 四泡砖 |
| `prg7_engine.asm:8919` | 敌生成（Kraid/Ridley 雕像） | `and #$06 / lsr / tay` |
| `prg7_engine.asm:12032` | `EnemyBGCollideOrApplySpeed` | `cmp #$11` 判 Norfair |

复跑：`grep -RIn --include='*.asm' '\bInArea\b' refs/m1disasm/SRC`。

## 2. Rust 侧定位

### 2.1 有写点，地址正确，不是别名

| 位置 | 内容 |
|---|---|
| `crates/legacy-core/src/ram_map.rs:179` | `pub const IN_AREA: u16 = 0x0074;` |
| `crates/legacy-core/src/frame/tick.rs:1037` | `pub fn is_engine_running(mem, a_in)`：`main_routine==7`→RTS；`!=3`→RTS；否则 `mem.set_in_area(a_in)` |
| `crates/legacy-core/src/frame/tick.rs:1046` | `mem.set_in_area( a_in);` |
| `crates/legacy-core/src/frame/memory.rs:1236` | `pub fn set_in_area(&mut self, v: u8) { self.write_ram(crate::ram_map::IN_AREA, v); }` |
| `crates/legacy-core/src/world/elevator.rs:294` | `crate::frame::tick::is_engine_running(mem, dest \| 0x10);`（`ElevatorD8BF` 换区核） |
| `crates/legacy-core/src/frame/mod.rs:60` | `set_in_area_raw`（测试/壳工具） |
| `crates/legacy-core/src/memmap/zero_page_extra_face.rs:85/157/211/256` | typed 面 `in_area` 字段，读/写 `ram[0x0074]` |

`grep -RIn --include='*.rs' 'set_in_area' crates/legacy-core/src` 的调用点除测试外，生产路径只有
`tick.rs:1046`（被 `is_engine_running`）与 `elevator.rs:294`；没有“写到 `$0774` 或 typed
镜像但漏 `$74`”的代码。`write_ram` 的地址就是 `$0074` ⇒ **别名假设不成立**。

### 2.2 载房路径不设 `$74` 是 ROM 原样

`SetupRoom 07:EA2B` 的写点只有 `RoomPtr/$33-$34`、`RoomPalette/$68`、`ObjectPalette/$67`、
`RoomRAMWorkPtr/$37-$38` 等，**没有 `InArea`**；ROM 同样在 `SwitchBank`/`InitBank1`/
`LoadPasswordData` 三处写。因此“载房不设 `$74`”不是 Rust 漏写，而是保真行为。

### 2.3 运行期为什么全 0

| 证据 | 值 |
|---|---|
| Rust 全片 `$74` | `/tmp/r513off_full/rust.state.jsonl` 120347 行，`Counter({0:120347})` |
| Rust `$1E MainRoutine==3` | 43257 帧（其余 4/8/9/…），不是“从未进 GameEngine” |
| Rust `Elevator.status`（`$0320`） | 同一 120347 行全 0；`$0307 SamusOnElevator` 也全 0 |
| Rust 单测 `world/elevator.rs::transition_writes_area_bank_and_palette` | 手置 `status=6/type=2/MainRoutine=3` 后断言 `$74=0x12`、`status=7` —— 写点本身可达 |

⇒ 全片 0 的原因是 **`status=6` 的换区核从未发生**，不是 `set_in_area` 写错。该现象与
`docs/findings/camera-scrolly-audit.md` §3 同根：f467 之后先分歧，TAS 路线在 Rust 侧没有
走到电梯换区。写 `$74` 的代码路径正确，但无法从“全片 0”推断“未移植”。

## 3. FCEUX 非零窗：133 是 `$FC`，不是 `$74`

### 3.1 卡面前提更正

“FCEUX 有 133 段非零窗”实际来自 `$FC ScrollY`：

- `docs/findings/camera-scrolly-audit.md:23-35`：「首个真实非零段 f3001–f3120…之后
  `3122–3941、4469–4792、…` 共 133 段」；
- `docs/findings/enemy-y-scroll-fix.md:33`：同句写「FCEUX 的 133 段 `$FC` 非零窗从
  f3001 起」。

对 `$74` 用同一份 `/tmp/r513off_full/emu-traces/run1/rams.bin`（120540 帧×2048B）
逐帧取 `$74`，得到 **10 个值段、8 个非零段**（不是 133）：

| 帧段 | `$74` | 区 |
|---|---|---|
| 0–18 | `0xFF` | 上电 RAM（仅 19 帧） |
| 19–31294 | `0x00` | Brinstar（初始） |
| 31295–62270 | `0x11` | Norfair（首次电梯后） |
| 62271–78015 | `0x14` | Ridley |
| 78016–91780 | `0x11` | Norfair（返回） |
| 91781–91810 | `0x10` | Brinstar（区切换时 `$10` 位） |
| 91811–93785 | `0x00` | 标题复位（`$1E=0`，非游戏区） |
| 93786–106557 | `0x12` | Kraid |
| 106558–112654 | `0x10` | Brinstar（返回） |
| 112655–120539 | `0x13` | Tourian |

边界同帧读数（`$74/$4F/$50/$5A/$1E/$49/$FD/$FC`）：

| 帧 | `$74` | `$4F` | `$50` | `$5A` | `$1E` | `$49` | `$FD` | `$FC` |
|---|---|---|---|---|---|---|---|---|
| 31294 | 00 | 0C | 16 | FF | 03 | 01 | 00 | 00 |
| 31295 | 11 | 0C | 16 | FF | 03 | 01 | 00 | 00 |
| 91810 | 10 | 00 | 00 | 00 | 01 | 00 | 00 | 00 |
| 91811 | 00 | 00 | 00 | 00 | 00 | 00 | 00 | 00 |
| 93785 | 00 | 13 | 07 | FF | 03 | 01 | 00 | 00 |
| 93786 | 12 | 13 | 07 | FF | 03 | 01 | 00 | 00 |

触发条件：`$74` 只在 `SwitchBank` 写；`0x11`/`0x14`/`0x12`/`0x13` 分别是电梯换区到
Norfair/Ridley/Kraid/Tourian，`0x10`/`0x00` 是 `InitBank1` 的起始区复位。

### 3.2 判据

```bash
python3 - <<'PY'
d=open('/tmp/r513off_full/emu-traces/run1/rams.bin','rb').read()
n=len(d)//2048
runs=[]; s=0; p=d[0x74]
for f in range(1,n):
    v=d[f*2048+0x74]
    if v!=p:
        runs.append((s,f-1,p)); s=f; p=v
runs.append((s,n-1,p))
print(len(runs), len([r for r in runs if r[2]!=0]))
PY
```

输出：`10 8`。

## 4. 三选一判定

| 选项 | 判定 | 证据 |
|---|---|---|
| **未写** | 代码有写点，**运行时未执行** | §2.1 写点；§2.3 `$0320` 全 0、`$1E==3` 有 43257 帧 ⇒ 不是写点缺失，是换区核没到 |
| **别名** | 否 | `IN_AREA=0x0074`；`set_in_area→write_ram` 直写，typed 面同址；全仓无 `0x0774` 生产写 |
| **载房不设** | 是（ROM 原样，不算缺陷） | `SetupRoom` 无 `$74` 写点；ROM 只在 SwitchBank/InitBank1/LoadPasswordData 写 |

**合成结论**：`$74` 全片 0 = “写点存在但运行期未达（电梯换区未执行）”
+ “载房路径本来就不设 `$74`（ROM 保真）”；不是别名，不是 `$74` 移植漏写。

证据等级：
- A：Rust/emu 两份 120k 帧 RAM 的 `$74` 逐帧值、`$0320` 全 0、ROM 写点字节、typed 面读写测试。
- B：`$0320` 全 0 与“f467 后未走到电梯换区”的因果（结论依赖 #566/#564 已验收的 fn 轴失步）。
- C：各区段与电梯动画的逐条对应（只由 `$74` 值推，未逐段读电梯 `status`）。

## 5. 可证伪预测

| # | 预测 | 判据 |
|---|---|---|
| P1 | 在 Rust 侧手置 `$0320=6` + `MainRoutine=3`，下一帧 `$74` 必须变为 `dest\|0x10` | 单测/600 帧脚本；不变则 §2.1 写点结论被推翻 |
| P2 | 修掉 f467 前分歧、让 TAS 真走到电梯后，`$74` 应出现与 §3 同序的 `0x11/0x14/0x11/0x12/0x10/0x13` | 逐帧 `$74` 序列；缺任一区则本文件 §3 因果需重开 |
| P3 | 任何只改 `SetupRoom` 的补丁都不会让 `$74` 离 0 | 600 帧 `$74` 仍全 0；若变则“载房不设”判定被推翻 |
| P4 | `$FC` 有 133 段非零窗，`$74` 只有 8 段非零窗 | §3.2 脚本输出 `10 8`；若 `$74` 也得 133 则卡面前提成立、本 §3.1 被推翻 |

## 6. 边界

- 未做的事：没有逐段读电梯 `status=6` 的帧号来给 §3 每条加上“哪座电梯”的证明；
  这不影响“`$74` 不是别名、全片 0 是下游”的结论。
- `$74` 高半字节 `$10` 位不是“区号”而是“进区/起始区标记”，所有读点先 `and #$0F`；
  本文件按原值列段，避免与区序号混淆。
