# asm 临时量 `$00-$0F` 族盘点与 typed 面规格

> 任务 #419（`tsk_01M97JGAYK1BCQSPWNV9NF`）。统计树 `37cb7174`（当前干净 HEAD；早期草稿曾用 `f0abed64`，2026-12-07 在 `37cb7174` 复跑 76 次/13 文件，计数不变）。
> 只读扫描：`analysis/verify/419/temp_scan.py` → `temp_scan.tsv`（analysis 被 gitignore；命令与计数在本文件可复跑）。
> 结论先行：这 16 字节是 **6502 调用点临时区，不是一组有稳定语义的持久字段**；不能做成一个带 16 个语义字段的 `AsmTempFace`。

## 0. 结论

- Rust 生产代码里 `$00-$0F` 的**直接** `read_ram/write_ram` 共 **76 次 / 13 文件**：逻辑 73、适配层 2（`frame/memory.rs:1282-1283` 的 16 位写帮）、测试 1（`world/room_draw.rs:1388` 的断言）。
- 读 17（逻辑 16 + 测试 1），写 59（逻辑 57 + 适配 2）。
- 16 个地址里，**只有 `$0C-$0D`（`JumpEngineRoutinePtr`）有单一、可命名的 16 位指针语义**，适合先做一个小 typed 面。
- `$00-$0B/$0E-$0F` 在 ROM 里按调用点复用（`Temp00_Diff` / `Temp00_RoomRAMPtr` / `Temp00_WorldMapPtr` / `Temp00_Bank` … 同址不同义）；且 asm 明确标注 **NMI 会覆盖 `$00/$01` 且不恢复**（`constants_ram.asm:246-248`），不能把它们当跨帧持久状态。
- 因此建议：**一个 `AsmTempWindow` 字节窗口 + 按调用点的临时视图**，而不是一个含 16 个字段的持久 `TypedFace`；`$04/$07/$08/$0E/$0F` 当前 Rust 直引为 0；`$05/$06` 各 1 次（GFX 清尺寸），先留裸面，等对应端口真正需要时再建视图。
- `ZeroPageFace` 已经在 `crates/legacy-core/src/memmap/zero_page_face.rs` 声明了 `$0000-$0032` 的字节布局（`temp_00..temp_0b` 等）；本规格不重复声明，也不把 asm 别名升级成 Rust 字段名。

## 1. 方法与口径

### 1.1 扫描范围

- 只扫 `crates/**/*.rs` 生产代码；排除 `target/`、`tests.rs`/`test_*.rs`/`tests/`、`#[cfg(test)]` 块、整行 `//` 注释。
- 命中形：

```text
(read|write)_ram(0x0X ...) / (read|write)_ram(0x000X ...)
(read|write)_wram(0x0X ...) / read_io/write_io(0x0X ...)
mem.ram()[0x0X] / ram_mut()[0x0X]
```

- 地址必须是字面量 `0x00..0x0F`；`0x0000`/`0x00` 都算同一地址。
- **不把“取地址作立即数”算进来**：本扫描要求 `read_ram/write_ram(...)` 的参数字面量；asm 的 `#$00`、Rust 的局部常量/`let x = 0`、以及 `addr_of!` 之类不命中。
- 分类：`logic`=业务/框架；`adapter`=`frame/memory.rs`、`memmap/raw.rs`、`verify_shim.rs`、`observe/dump.rs`；`test`=测试名/断言行。
- 同一行同一地址的“读+写”分别计数（例如 `mem.write_ram(0x0000, mem.read_ram(0x0000)-…` 记为1读1写）。

### 1.2 复跑

```bash
python3 analysis/verify/419/temp_scan.py
# 输出 analysis/verify/419/temp_scan.tsv

rg -n '(read|write)_ram\(0x0[0-9A-Fa-f][,)]' crates/legacy-core/src
rg -n 'Temp0[0-9A-F]' refs/m1disasm/SRC/constants_ram.asm
```

### 1.3 计数（逐地址）

| 地址 | 读（logic/adapter/test） | 写（logic/adapter/test） | 合计 | 直接调用点（文件:行，节选） |
|---|---|---|---|---|
| `$00` | 7/0/0 | 27/1/0 | 35 | `enemy/motion.rs:558,568,587,602,625,629,659,681,686,691,699`；`frame/boot.rs:118-265,432`；`title/intro.rs:59,63,81,301,328`；`ui/hud.rs:89,101-102`；`frame/nmi.rs:110,311` |
| `$01` | 6/0/0 | 14/1/0 | 21 | `frame/boot.rs:118,122,152,432-433`；`title/intro.rs:60,64,82,301,329`；`ui/hud.rs:92,104-105`；`world/room_load.rs:77,80` |
| `$02` | 1/0/0 | 3/0/0 | 4 | `title/intro.rs:54,65-66`；`frame/boot.rs:434` |
| `$03` | 2/0/0 | 4/0/0 | 6 | `ui/hud.rs:88,108-109`；`title/intro.rs:55`；`frame/boot.rs:435` |
| `$04` | 0 | 0 | 0 | — |
| `$05` | 0 | 1/0/0 | 1 | `present_nes/gfx.rs:201` |
| `$06` | 0 | 1/0/0 | 1 | `present_nes/gfx.rs:202` |
| `$07` | 0 | 0 | 0 | — |
| `$08` | 0 | 0 | 0 | — |
| `$09` | 0/0/1 | 1/0/0 | 2 | `world/room_draw.rs:293`（写）；`:1388`（测试读） |
| `$0A` | 0 | 1/0/0 | 1 | `frame/boot.rs:239` |
| `$0B` | 0 | 1/0/0 | 1 | `frame/boot.rs:240` |
| `$0C` | 0 | 2/0/0 | 2 | `frame/tick.rs:376`、`title/bridge.rs:95` |
| `$0D` | 0 | 2/0/0 | 2 | `frame/tick.rs:377`、`title/bridge.rs:96` |
| `$0E` | 0 | 0 | 0 | — |
| `$0F` | 0 | 0 | 0 | — |
| **合计** | **17**（16/0/1） | **59**（57/2/0） | **76** | 13 文件 |

文件级合计：`frame/boot.rs`15、`title/intro.rs`14、`ui/hud.rs`12、`enemy/motion.rs`11、`title/bridge.rs`5、`frame/nmi.rs`4、`present_nes/gfx.rs`3、`world/room_load.rs`3、`enemy/framework.rs`2、`frame/memory.rs`2（adapter）、`frame/tick.rs`2、`world/room_draw.rs`2（含1测试）、`enemy/crawler.rs`1。

## 2. 逐地址语义（ROM 依据 + 写入链）

证据级：A=asm 标签/指令逐字节；B=同址别名+调用点语境；C=仅名字猜测。没有 A/B 的字段写 `_todo_`，不进结论。

### 2.1 `$00/$01`：16 位临时对（Diff/指针/坐标）

- ROM 别名（`constants_ram.asm:252-263`）：`Temp00_Diff= $00`、`Temp01_DiffHi= $01`；`Temp00_FramePtr`、`Temp00_RoomRAMPtr`、`Temp00_PPURAMPtr`、`Temp00_WorldMapPtr`、`Temp00_ItemData`、`Temp00_VRAMStructPtr`、`Temp00_Bank`、`Temp00_Delta` 等；`$01` 常是同一 16 位的高字节（`+1` 注释）。
- 写入链（A）：`UpdateNameTable 07:E590` 把 `ScrollY & $F8 << 2` 拆成 `Temp00_RoomRAMPtr` lo/hi（`prg7_engine.asm:7760-7777`）；`EndOfRoomVertical 07:E57C` 先写 `Temp00_RoomRAMPtr`。`JumpEngine` 不写 `$00`，它用 `$0C/$0D`。
- Rust 直引：35+21 次，最大是 `ui/hud.rs` HUD 计数（$00 走 X 坐标、$01 剩余罐）和 `title/intro.rs` 标题指针。
- NMI 风险（A）：`constants_ram.asm:246-248` 明写“NMI routine overwrites Temp00/Temp01 without restoring”；任何把它当跨 NMI 持久值的 typed face 都是错的。
- 结论：**不能做持久 typed 字段**；只能做函数内的 `TempPtr16`/`TempDiff16` 局部视图。

### 2.2 `$02/$03`：ScrollDir ↔ PositionX 的同址复用

- ROM 别名：`Temp02_ScrollDir/$02`、`Temp03_ScrollDir/$03`（`constants_ram.asm:254,270`）与 `Temp02_PositionY/$02`、`Temp03_PositionX/$03`（`:278-279`）、`Temp02_PPURAMPtr/$02`、`Temp02_PlacePtr/$02`、`Temp03_GFXDestination/$03`、`Temp03_DistToCenterX/$03`。
- 写入链（B/A）：`UpdateNameTable 07:E590` 写 `Temp02_PPURAMPtr+1`；`LoadPositionFromTemp` 族把对象坐标拆到 `$02/$03`（调用点见 `weapon/projectile.rs:123,187,444` 注释）。精确 bank:addr 逐调用点未全部取证，标 **B**。
- Rust 直引：4+6 次，`title/intro.rs` 写成 GFX 指针，`ui/hud.rs` 用 `$03` 作罐数。
- 结论：同址在不同调用点分别是“滚动方向”和“坐标”，**不能合并成一个字段**；typed 视图必须按调用点命名。

### 2.3 `$04-$08`：对象位置/半径/速度/控制位的临时区

- ROM 别名（`constants_ram.asm:255-259`）：`Temp04_YSlotRadiusY`、`Temp05_YSlotRadiusX`、`Temp06_YSlotPositionY`、`Temp07_XSlotPositionY`、`Temp08_YSlotPositionX`；另一组 `Temp04_SpeedY`、`Temp05_SpeedX`、`Temp08_PositionY`、`Temp09_PositionX`；`Temp04_MetaspriteFlipFlags`、`Temp05_Cntrl`、`Temp06_ItemID`、`Temp08_ItemHi` 等。
- 写入链：`UpdateEnemy`/`LoadObjectPositionFromTemp`/`WriteSpriteRAM` 族共享这些字节；本卡只对 Rust 直引取证，未逐例把 bank:addr 定死，**整段标 `_todo_`（B 级别名，C 级具体用途）**。
- Rust 直引：`$04/$07/$08` 为 0；`$05/$06` 各 1（`present_nes/gfx.rs:201-202` 的 GFX 尺寸清零）。
- 结论：**留裸面**。没有 Rust 消费者，也没有单一生命周期；强行建 face 只会把错误别名固化成字段名。

### 2.4 `$09-$0B`：ItemType / 位置高字节 / 除数

- ROM 别名：`Temp09_ItemType/$09`、`Temp0A_Divisor/$0A`、`Temp0A_EnProjectileMovementPtr/$0A`、`Temp0A_BankInitPtr/$0A`、`Temp0A_EnSpecialAttribs/$0A`、`Temp0B_PositionHi/$0B`。
- 写入链：`world/room_draw.rs:293` 写 `$09=0x0A`（PrepareItemID 的 item type）；`frame/boot.rs:239-240` 写 `$0A/$0B=0x31/0xC5`（bank init ptr，B）。`$0B` 的位置高字节在 `LoadObjectPositionFromTemp` 中写回（`weapon/projectile.rs:114/187/228` 注释，B）。
- Rust 直引：`$09` 1写+1测试读；`$0A/$0B` 各1写。
- 结论：`$09` 可按“PrepareItemID 的局部变量”做调用点视图；`$0A/$0B` 的三种别名（除数/项目指针/bank 指针/位置高）互相冲突，**留裸面**。

### 2.5 `$0C/$0D`：`JumpEngineRoutinePtr`（唯一稳定 16 位指针）

- ROM：`constants_ram.asm:477-478` 声明 `JumpEngineRoutinePtr = $0C` / `+1=$0D`；`JumpEngine 07:C27C`（`prg7_engine.asm:687`）从栈取指针表地址写 `$0C/$0D`（`:698,700`），取目标后把 routine ptr 再写回同一对（`:708-709`），最后 `jmp (JumpEngineRoutinePtr)`（`:713`）。
- Rust 直引：4 次写，无读——`frame/tick.rs:376-377` 与 `title/bridge.rs:95-96` 写目标地址；读/跳转由各自的 `jmp` 端口完成。
- 证据级 **A**（asm 指令逐条）。生命周期=一次 `JumpEngine` 调用；**这是唯一适合先做 typed 面的地址对**。

### 2.6 `$0E/$0F`：DrawRoomObject / WriteSpriteRAM 的局部值

- ROM 别名：`Temp0E_RoomObjectPosition`、`Temp0E_TempX`、`Temp0E_ScreenX`、`Temp0E_MetatileCounter`、`Temp0F_DistX`、`Temp0F_PlaceIndex`（`constants_ram.asm:283-299`）。
- 写入链：只在对应绘制/碰撞例程内；Rust 直引 **0**。
- 结论：当前没有消费者，**留裸面**；不建空 face。

### 2.7 假设与 `_todo_` 清单（C 级/未取证项集中区）

以下条目**不进入 typed 面结论**，只作为待升级假设；每条给出缺的证据级与可执行的升级观测。

| 地址 | 当前别名/用途（假设） | 现有级 | 缺什么 | 升到 A/B 的观测 |
|---|---|---|---|---|
| `$02/$03` | `ScrollDir` ↔ `PositionX` 同址复用 | B（ROM 别名）；具体调用点归属 C | 没有把每个 `$02/$03` 读写点绑到唯一例程 | 在 `EndOfRoomVertical 07:E57C` / `UpdateNameTable 07:E590` 入口挂 PC 探针，记录 `$02/$03` 的读写值与调用者 bank:addr |
| `$04` | `Temp04_YSlotRadiusY` / `SpeedY` / `MetaspriteFlipFlags` | C（B 级别名，用途未定） | 无 Rust 消费者；未逐例定 bank:addr | 在 `LoadObjectPositionFromTemp`/`WriteSpriteRAM` 调用点 trace 该字节的写入者与随后消费者 |
| `$05/$06` | `Temp05_YSlotRadiusX`/`Cntrl`、`Temp06_YSlotPositionY`/`ItemID`；Rust 只 GFX 清尺寸 | C | GFX 清尺寸之外的真实语义未取证 | 对 `present_nes/gfx.rs:201-202` 与 ROM 绘制例程做同帧 `$05/$06` 值对照，确认是同一用途还是同名不同义 |
| `$07/$08` | `Temp07_XSlotPositionY`、`Temp08_YSlotPositionX`/`PositionY`/`ItemHi` | C | 无 Rust 消费者；别名冲突未解 | 在 `LoadObjectPositionFromTemp` 追一次对象位置装载，记录 `$07/$08` 的写读链 |
| `$09` | `Temp09_ItemType`（PrepareItemID 局部） | B（`world/room_draw.rs:293` 写 0x0A） | 只有唯一写点，缺读侧消费者定界 | 在该写点后的物品生成路径 trace `$09` 的读取者；若只在同调用内读，可升 A 并做局部视图 |
| `$0A/$0B` | `Divisor`/`EnProjectileMovementPtr`/`BankInitPtr`/`PositionHi` | C（别名互相冲突） | 三种用途的调用点未逐一定 bank:addr | 对 `frame/boot.rs:239-240` 的 bank init ptr 写点与 `weapon/projectile.rs` 的 PositionHi 注释分别 trace，确认是否同址不同生命周期 |
| `$0E/$0F` | `RoomObjectPosition`/`TempX`/`ScreenX`/`MetatileCounter`/`DistX`/`PlaceIndex` | C | 无 Rust 消费者；无调用点证据 | 在 `DrawRoomObject`/`WriteSpriteRAM` 例程入口 trace `$0E/$0F`，确认绘制局部值的生命周期与复用关系 |

升级判据：只有拿到「调用点 bank:addr + 同帧读写值 + 唯一消费者」三项，才允许把对应地址从假设区移入 typed 面；否则保持裸面，不把别名固化成 Rust 字段名。`$00/$01` 的 NMI 覆盖已是 A 级（`constants_ram.asm:246-247`），不在此表；`$0C/$0D` 已是 A 级，已单列 §2.5。

## 3. typed 面建议（可执行）

### 3.1 不做“16 字段持久 struct”

判据：
1. 同一字节在不同调用点是否只有一个语义？（`$00-$0B/$0E-$0F` 否）
2. 生命周期是否跨 NMI？`$00/$01` 明确被 NMI 覆盖（A），否。
3. 是否有 ≥2 个 Rust 直引调用点可共享同一形状？只有 `$0C/$0D` 是 4 写、同一 u16。
4. 字段名是否能给出 A/B 级唯一用途？不能就 `_todo_`，不命名。

因此：**一个 16 字节窗口类型 + 若干调用点局部视图**，而不是 `AsmTempFace { temp00_diff, temp01_diff_hi, ... }`。

### 3.2 建议的 Rust 形状

```rust
/// `$00-$0F` 的字节窗口：只锁地址范围，不锁语义。
pub struct AsmTempWindow<'a> { bytes: &'a mut [u8; 0x10] }
impl<'a> AsmTempWindow<'a> {
    pub fn u8(&self, off: u8) -> u8;             // off 0..=0xF
    pub fn set_u8(&mut self, off: u8, v: u8);
    pub fn u16_le(&self, off: u8) -> u16;       // off 0,2,4,...,0xE
    pub fn set_u16_le(&mut self, off: u8, v: u16);
}
```

调用点视图（建议放 `memmap/zero_page_face.rs` 或 `asm_temp_face.rs`，**不进 domain 模块**）：

```rust
/// `$0C/$0D`：一次 JumpEngine 调用的目标指针（A 级）。
pub struct JumpEnginePtr(u16);
impl JumpEnginePtr { pub fn from_window(w: &AsmTempWindow<'_>) -> Self; pub fn write_to(self, w: &mut AsmTempWindow<'_>); }

/// `$00/$01`：一次指针/差值操作内的 16 位对；**不得跨 NMI 保存**。
pub struct TempPair16(u16); // 构造时读、用完即弃；不放进持久 state

/// `$02/$03`：标题 intro 的 GFX 指针（仅 title 调用点；不与 ScrollDir 混名）。
pub struct TitleGfxPtr(u16);

/// `$00/$01/$03`：HUD 罐计数循环的局部组（仅 ui/hud.rs）。
pub struct HudTankScratch { pub x: u8, pub remaining: u8, pub tanks: u8 }
```

不建议给 `$04-$08/$0E/$0F` 建类型：Rust 没有消费者，asm 别名随调用点变化。

### 3.3 哪些必须留裸面

| 地址 | 处置 | 理由 |
|---|---|---|
| `$0C-$0D` | **先收 typed `JumpEnginePtr`** | 唯一单一语义、A 级；4 个写点可机械替换 |
| `$00-$01` | 只做调用点 `TempPair16`/`Ptr16`；不持久 | NMI 覆盖（A）；同址有 Diff/Ptr/Bank/HUD 多重别名 |
| `$02-$03` | 按调用点局部类型；不合并 | ScrollDir 与 PositionX/GFXPtr 同址复用 |
| `$04-$08` | **留裸面** | Rust 0 消费者（$05/$06 仅 GFX 清尺寸）；别名族无单一语义 |
| `$09` | 可做 `ItemTypeScratch` 局部；或留裸面 | 当前唯一写点 `room_draw.rs:293`，局部生命周期 |
| `$0A-$0B` | **留裸面** | Divisor/ProjectilePtr/BankInitPtr/PositionHi 多义 |
| `$0E-$0F` | **留裸面** | Rust 0 消费者；绘制局部值 |

## 4. 迁移影响（直接调用点 → 对拍面）

| 调用点 | 地址/行 | 改动后会对什么 | 最小验证 |
|---|---|---|---|
| `enemy/motion.rs` 11 写 | `$00` 558–699 | 敌人碰撞/wrap 判定 → TAS 敌人族、L4 精灵格 | `python3 tools/parity_guard.py --skip-tests` |
| `frame/boot.rs` 15 | `$00/$01/$02/$03/$0A/$0B` 118–435 | boot 分派/bank init → TAS boot 相位、f467 首分歧 | `python3 tools/parity_guard.py` |
| `title/intro.rs` 14 | `$00-$03` 54–329 | 标题 GFX 指针/淡入 → L4 title、tests | `cargo test -q -p legacy-core --lib` |
| `ui/hud.rs` 12 | `$00/$01/$03` 88–109 | HUD 罐计数 → L4 HUD、tests | `python3 tools/parity_guard.py` |
| `title/bridge.rs` 5 | `$00/$01/$0C/$0D` 95–304 | JumpEngine/清表 → TAS title、tests | `python3 tools/parity_guard.py` |
| `frame/tick.rs` 2 | `$0C/$0D` 376–377 | JumpEngine 跳转 → TAS 首分歧 | `python3 tools/parity_guard.py` |
| `frame/nmi.rs` 4 | `$00/$01` 110–311 | NMI VRAM struct/scratch → TAS 帧相位 | `python3 tools/parity_guard.py` |
| `present_nes/gfx.rs` 3 | `$00/$05/$06` 201–210 | GFX 拷贝 bank/尺寸 → L4 视觉、tests | `python3 tools/parity_guard.py` |
| `world/room_load.rs` 3 | `$00/$01` 76–80 | RoomPtr 临时 → TAS load 窗 | `python3 tools/parity_guard.py` |
| `world/room_draw.rs` 2 | `$09` 293/1388 | item type / 测试断言 | `cargo test -q -p legacy-core --lib` |
| `enemy/framework.rs` 2 | `$00/$01` 792–793 | 敌人 active/resting → TAS 敌人族 | `python3 tools/parity_guard.py` |
| `enemy/crawler.rs` 1 | `$00` 129 | Crawler 碰撞 → L4 精灵 | `python3 tools/parity_guard.py` |

注意：`$00-$0F` 不在 TAS 判等面 `$0400-$04FF` 内，**不会直接改变 TAS 的页字节**；风险在间接行为（NMI 覆盖、boot 跳转、敌人分支）。所以每次迁移先跑 tests + L4，再用 TAS 看首分歧是否移动。

## 5. 建议实施顺序（本卡只给规格）

1. `$0C-$0D` `JumpEnginePtr`：4 写点（tick/bridge），A 级、无读；先做 typed 面与单测。
2. `$00/$01` 的适配层 `frame/memory.rs:1282-1283`：把 16 位写帮改成 `TempPair16::write`，保持 NMI 覆盖语义（不持久）。
3. `$09` item type 局部视图（room_draw 写/测试读）。
4. `$02/$03` 标题 GFX 指针局部视图（title/intro）。
5. `$00/$01/$03` HUD 计数局部组（ui/hud）。
6. 敌人 motion 的 `$00` 旗标：它实际是“碰撞/离屏”的局部枚举，不是通用 diff；按调用点局部 enum。
7. boot 的 `$00-$03/$0A/$0B`：角色最多，放最后，先拆 boot 状态机。
8. `$04/$07/$08/$0E/$0F`：当前 0 消费者；`$05/$06` 各有 1 处 GFX 清尺寸。全部留裸面，等对应端口出现再加视图。

## 6. 边界

- 本卡只出规格/清单，不改 `crates/`；实现另开迁移卡。
- 76 是**直接 `read_ram/write_ram` 字面量**的计数；不走这些函数（局部变量/编译期常量/宏）不计。asm 立即数 `#$00`、`Tempxx` 符号读取也不计入。
- `$00/$01` 的 NMI 覆盖是 A 级 asm 注释，不是推测；任何“持久 typed state”方案都与此冲突。
- 逐地址的具体 bank:addr 写入链只对 `$0C/$0D`（A）、`$00/$01` 的 UpdateNameTable（A）、`$02/$03` 的 UpdateNameTable（B）给出；其余别名族标 `_todo_`，不把 C 级用途写成结论。

## 7. 复跑

```bash
python3 analysis/verify/419/temp_scan.py
python3 gates/cli.py check
```

`temp_scan.py` 输出 76 条 `temp_scan.tsv`；`check` 应 PASS=25/FAIL=0/SKIP=3/TOLERATED=1。
