# DrawRoom 的 NMI 边界与跨 tick 续跑契约（#496）

Status: draft（可实施契约；`crates/` 零改动）
依据：#492 `docs/findings/iter-phase-origin.md`、FCEUX 现采 `/tmp/pc_e.tsv` 与 `/tmp/pc_frame2.tsv`、
`refs/m1disasm/SRC/prg7_engine.asm`、`reference/seed/metroid.asm`、`crates/legacy-core/src/world/room_draw.rs`。

## 0. 结论（先给可执行的那一句）

`DrawRoom` 里**没有 NMI 检查、没有 guest 主动 yield**；ROM 只在 `MainLoop 07:C0BC` 的
`C0C5`–`C0D0` 等待 NMI（`$1A=NMIStatus`）。f483/f484 之所以各占一拍，是
`GoMainRoutine` 里的 `DrawRoom` 连续跑过 VBlank 边界、主循环被“算太久”卡住（ROM 注释原话：
`bogged down with excess calculations. This causes the game to slow down.`），不是可恢复的协程。

因此本契约分两层：

1. **ROM 事实层**：可交出点只有 `MainLoop` 的 `C0CE` 自旋；`DrawRoom` 内部只有循环边界，没有 NMI 标志检查。
2. **Rust 模拟层**：为了在 60Hz tick 内表达“一个 `UpdateWorld` 跨三拍”，必须在
   `DrawRoom`/`DrawStruct`/`DrawStructRow` 的**安全循环边界**定义模拟器检查点，
   保存游标后主动结束本 tick；下一 tick 从游标续跑。这是模拟器的时间切片，不是 ROM 的 guest 语义。

**不能**用 `WaitNMIPass_` 做续跑：`DrawRoom` 域（`$E54A`–`F034`）全径没有显式
`WaitNMIPass_`/`WriteAndWait`；唯一 `jsr WaitNMIPass_` 在 `D7B3`（`prg7_engine.asm:5030`），
本窗口还没走到。

## 1. 已钉死的帧边界（A 级，现采）

`/tmp/pc_frame2.tsv`（FCEUX registerexec，1-based 帧）：

| 帧 | before PC | after PC | 含义 |
|---|---|---|---|
| f482 | `C0D0` | `C0CE` | 主循环等待 NMI |
| f483 | `C0CE` | **`EFA8`** | 本帧结束后 CPU 在 `UpdateAttrib` 内 `LDA $01`（seed bank07:EFA8） |
| f484 | **`EFA8`** | **`EA7D`** | 本帧结束后 CPU 在 `DrawRoomObject` 的 y 循环 `DEX`（seed bank07:EA7D） |
| f485 | `EA7D` | **`C0CE`** | 回到主循环等待 NMI |
| f486 | `C0CE` | `C0D0` | 正常等待 |

f483/f484 的入口计数（`/tmp/pc_e.tsv`）：

- f483：`ScrollDoor×2 … SetupRoom×1 → DrawRoom×1 → DrawRoomObject×1 → DrawStruct×1 → DrawStructRow×1 → UpdateAttrib×8`；
  **没有 `C0BC`、没有 `D4BF/CC0D/95C3/D7B3`、没有 `C0C5`**。
- f484：没有 `C0BC`/`C0C5`；只有 `DrawRoom×9 → DrawRoomObject×9 → DrawStruct×35 → DrawStructRow×26 → UpdateAttrib×84`，
  以及 `AddToRoomPtr×9`。这是 `SetupRoom` 被多次调用（滚动/邻房装载）后同一段 `DrawRoom` 继续跑。
- f485：`DrawRoom×3 → DrawRoomObject×2 → … → EndOfRoomObjects×1 → EnemyLoop×2 → LoadEnemy×1`
  → 返回 `95C3` 后缀（本 trace 8 个入口）→ `D7B3` → `C0C5=1`。

> 注：f483 的 `after PC=$EFA8` 不是“停在 `WaitNMIPass_`”，是停在 `UpdateAttrib` 的
> 属性指针计算里。任何“f483 跑到 95C3 后挂起”的旧说法均无 trace 支持（#492 已更正）。

## 2. 循环边界与 NMI 检查点

### 2.1 循环清单（bank:addr）

| 循环 | 边界 | 每次迭代做什么 | 可否作为检查点 |
|---|---|---|---|
| `DrawRoom` 对象环 | `07:EAAA`–`EAC9`；对象入口 `EAAA`，对象结束 `AddToRoomPtr EAC0` | 读 1B 类型（`$FF/$FE/$FD`）；普通对象走 `DrawRoomObject`；`$FD` 转 `EndOfRoomObjects` | **可（最粗、最安全）**：`AddToRoomPtr` 返回后所有局部寄存器死 |
| `DrawRoomObject` y 循环 | `07:EA72`–`EA7E`（`@loop_posY`） | 每次 `RoomRAMWorkPtr += $40`（一 y 单元=2 行），`dex/bne` | 可，但一般不必单独切；f484 的 after PC 正在这里 |
| `DrawStructRow` 元 tile 环 | `07:EF2B`（`@DrawMetatile`）–`EF72`；行尾 `EF78`–`EF8C` | 4 tile 写入（`EF4B`–`EF55`）→ `UpdateAttrib` → `AddYToPtr00` → 行满/计数递减 | **可（推荐）**：`AddYToPtr00` 返回后、下一元 tile 前 |
| `DrawStruct` 行环 | `EF8C` 读行头 → `jmp DrawStructRow EF13`；回落到 `EF8C` | 每行头（低半字节=元 tile 数 0→16，高半字节=x 偏移） | 可（行边界 `EF81`–`EF8C`） |
| 4 tile 复制内环 | `EF4B`–`EF55` | 4 次读 `MetatileDefs` 写 `RoomRAM` | **禁止**：四字节写在飞行中 |
| `UpdateAttrib` 位移内环 | `EFE8`–`EFEF` | 最多 3 次 `asl` 对齐属性位 | **禁止**：属性字节读改写未闭合 |
| `EnemyLoop` 敌/门/电梯环 | `07:EAD4`–`EAF4` | 按低 4 位跳 `JumpEngine` | 可（`DrawRoom` 之后；本卡只管 DrawRoom 段） |

### 2.2 NMI 检查点（ROM 侧唯一一处）

`MainLoop 07:C0BC`（`prg7_engine.asm:199-220`）：

```
C0C5  E6 2D        INC $2D          ; FrameCount++
C0C7  A9 00        LDA #0
C0C9  85 1A        STA $1A          ; NMIStatus=0（进入等待）
C0CB  A8           TAY
C0CC  A5 1A        LDA $1A
C0CE  D0 03        BNE C0D3         ; 非 0 ⇒ NMI 已结束
C0D0  4C CB C0     JMP C0CB         ; 自旋
C0D3  20 00 C0     JSR RandomNumbers
C0D6  4C BC C0     JMP MainLoop
```

NMI 末尾（`prg7_engine.asm:280`）：

```
C109  A0 01        LDY #1
C10B  84 1A        STY $1A          ; NMIStatus=1（NMI 已结束）
```

**机械判据**：ROM 在 `DrawRoom` 期间不读 `$1A`；NMI 可以随时打断 CPU，但主循环要等
`GoMainRoutine` 返回后才回到 `C0CE` 检查。因此：

- 若 `GoMainRoutine` 在下一 VBlank 前返回 ⇒ `C0C5` 每 VBlank 一次、正常。
- 若没返回 ⇒ `$2D` 在 `DrawRoom` 内不增（f483/f484 的 `INC $2D` 都没发生），下一拍不是“新的主循环”，
  而是同一段 `DrawRoom` 的继续；`C0CE` 要等它彻底返回才执行。
- 这**不是**“跨帧从某条指令续跑”的 guest 协议；ROM 的续跑是 CPU 的 PC 自然前进，没有保存/恢复点。

## 3. Rust 契约：跨 tick 续跑 `DrawRoom`

### 3.1 设计原则

1. 只在 §2.1“可”边界 yield，且选择**不持有未提交的 PPU/RoomRAM 写**的边界。
2. yield 必须保存“下一拍从哪继续”的全部高层状态；不保存 6502 栈（模拟器不用 guest 栈）。
3. 续跑必须与一次性跑完全等价：相同 `RoomRAM` 字节、相同 `work_cycles` 累计、相同对象顺序。
4. 每 tick 的预算沿用现有 `frame::Manager::work_cycles` 与 `FRAME_CYCLES`，不新增墙钟/线程。

最小形态（字段级，类型为 Rust 侧建议）：

```rust
/// 一次 DrawRoom 的续跑游标；None=未开始/已完成。
pub struct DrawRoomCursor {
    /// 当前区（0..5）；ROM `InArea & $0F`。
    pub area: u8,
    /// 房间号（流下标）；ROM `RoomNumber` 只在 `$FE` 分支被写，这里保存流起点。
    pub room: u8,
    /// 房间流内的对象字节偏移（= `RoomPtr` 的低层等价物）。
    /// ROM 对应 `$33/$34`（RoomPtr），指向**下一个**待处理对象首字节。
    pub room_stream_index: usize,
    /// ROM `RoomRAMPtr` `$39/$3A`：RoomRAMA($6000)/RoomRAMB($6400)。
    pub room_ram_base: u16,
    /// ROM `RoomRAMWorkPtr` `$37/$38`：当前对象/行的写入起点。
    pub room_ram_work: u16,
    /// ROM `StructPtr` `$35/$36`：当前结构流在 ROM 区的地址（bank7 内 16 位）。
    pub struct_ptr: u16,
    /// ROM `Temp10_StructIndex` `$10`：结构流内下一个元 tile 的索引。
    pub struct_index: u8,
    /// ROM `Temp0E_MetatileCounter` `$0E`：当前行剩余元 tile 数。
    pub metatile_counter: u8,
    /// ROM `Temp00_RoomRAMPtr` `$00/$01`：当前元 tile 的目标地址。
    pub metatile_ptr: u16,
    /// ROM `ObjectPalette` `$67`：当前对象的属性（0..3）。
    pub object_palette: u8,
    /// ROM `RoomPalette` `$68`：房间默认属性（早退判据）。
    pub room_palette: u8,
    /// 当前对象 pos 的高半字节（y 单元数）与已走 y 单元；仅在 `ObjectPosition` 阶段需要。
    pub object_pos: u8,
    pub y_units_left: u8,
    /// 下一步从哪个子步骤开始。
    pub stage: DrawRoomStage,
}

#[derive(Clone, Copy)]
pub enum DrawRoomStage {
    /// 读 `room_stream_index` 处的对象类型字节；`$FF/$FE/$FD` 走各自分支。
    NextObject,
    /// 正在 `DrawRoomObject` 的 y 定位循环（`EA72`–`EA7E`）。
    ObjectPosition,
    /// 正在 `DrawStructRow` 的元 tile 环（`EF2B`–`EF72`）。
    Metatile,
    /// 一行结束、`RoomRAMWork` 已 +$40，下一拍读下一行头（`EF81`–`EF8C`）。
    NextRow,
    /// `DrawRoom` 已结束（`$FF` 或 `$FD`）；下一拍走敌门环/EndOfRoom。
    Done,
}
```

### 3.2 各检查点的保存/恢复语义

| 检查点 | 保存后下一拍从哪开始 | 不必保存的量 |
|---|---|---|
| `AddToRoomPtr` 返回（`EAC9`） | `NextObject`，读新 `RoomPtr` | 所有 `DrawStructRow` 局部（`StructPtr` 已回到结构尾） |
| `AddYToPtr00` 返回、元 tile 完成（`EF6E` 后） | `Metatile`，用 `metatile_ptr/struct_index/metatile_counter` 继续 | y 循环计数（对象内已稳定） |
| 一行尾（`EF81`–`EF8C`） | `NextRow`，读 `StructPtr` 行头 | `metatile_counter`（已 0/已跳过量） |
| y 定位循环中途（`EA7D`） | `ObjectPosition` | `StructPtr` 尚未改变 |

`DrawRoomStage::Metatile` 的续跑必须从“四 tile 已全写、`UpdateAttrib` 已闭合、`AddYToPtr00` 已推进”开始；
不能在 `EF4B`–`EF55` 中间保存。

## 4. 可证伪预测（实现后逐条核）

以下预测以 `#492` 同一 trace（`/tmp/pc_e.tsv`、`/tmp/pc_frame2.tsv`）为准；任何一条不成立，
说明契约选错了检查点/预算，不得改判据迁就。

1. **f483**：`C0BC=1`、`C0C5=0`；`DrawRoom` 至少进入一次但**不完成**；`D4BF/CC0D/95C3/D7B3` 全为 0。
   `after PC` 必须落在 §2.1 的可交出边界，而不是 `C0CE`。
2. **f484**：`C0BC=0`、`C0C5=0`（“空”=无主循环入口，**不是无工作**）；继续 `DrawRoom`，
   会看到 `DrawRoom/DrawRoomObject/DrawStruct/DrawStructRow/UpdateAttrib` 的多次入口（当前参考为 9/9/35/26/84）。
3. **f485**：从 f484 的游标续跑；`DrawRoom` 收尾后出现 `EndOfRoomObjects → EnemyLoop → LoadEnemy`，
   然后返回 `95C3` 后缀（当前参考 8 个入口）→ `D7B3`，最后 `C0C5=1`。`C0BC` 仍 0（本拍是同一主循环的续跑）。
4. **f486**：`C0BC=1`、`C0C5=1`，回到正常每拍一次。
5. **RoomRAM 字节**：f485 结束时 `$6000–$63BF/$6400–$67BF` 与一次性 `draw_room` 完全一致；
   `work_cycles` 累计与 §0 的周期模型一致，不因切片多计。
6. **反事实（必须仍被否证）**：若按“整体推迟一帧”实现（在 `world/update.rs:139` 前后移判定），
   f820 morphball 金值会从 FCEUX 的 43 变成 44；契约实现不得改变 f820。

## 5. 边界与未决

- 本卡只写本文件；`crates/` 零改动，`check` 目标 PASS25/0/3/1。
- 本契约不声称 ROM 是协程；“可交出/可续跑”是 Rust 模拟层为对齐三拍而引入的切片，
  需要一个显式的 `DrawRoomCursor` 才成立（当前 `draw_room` 是同步函数，无此结构）。
- f484 的 `DrawRoom×9` 是否全部来自 `SetupRoom` 的滚动重复装载，需另卡用 `SetupRoom` 返址/`ScrollDoor`
  序列钉死；本卡只要求不改变这些入口的**顺序与次数**。
- `StructPtr`/`Temp10_StructIndex` 等在 Rust 侧是 `draw_struct` 的局部变量；落地时必须提升到
  `DrawRoomCursor` 或 `Manager`，否则跨 tick 后无法恢复（本卡给出字段清单，不含实现）。
