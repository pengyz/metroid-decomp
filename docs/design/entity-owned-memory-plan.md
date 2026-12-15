# 实体持有自己的内存：目标架构与迁移方案

> 状态：**supersede** `docs/design/ram-layer-retirement-plan.md`（该文已加日期更正注）。
> 起因：用户裁定——「把 `mem.read_mem` 改成 `mem.ctrl_shadow`，是把通用读写语义替换成了操作语义，但 mem
> 这个实体还在，和我的诉求不对应。我的要求是**不存在全局 mem 对象，每个类有自己的内存，比如 Samus、Enemy，
> 它们不会在内部把内存写入全局**」。

## 摘要

现在全部游戏状态存在一个全局字节容器里，实体只是"往里读写的视图"。本方案把内存所有权交还给实体：
`Samus`、`Enemy` 各自持有类型化字段，方法体内只碰 `self`；NES 字节布局只在**装载**与**投影**两个边界出现，
供 oracle 逐帧对拍。迁移按域分批推进，每批都要过独立复核与 oracle 等价验证。

与旧方案（typed 访问器）的根本区别：**typed 访问器只消灭地址字面量，没消灭全局容器**——那不是目标。

---

## 1. 现状：内存归属是倒的

```
现在（全局内存 + 视图）                    目标（实体内存 + 边界投影）

  Manager                                   GameState
   ├─ NesStorage (RAM 0x800 + WRAM 0x2000)   ├─ samus:   Samus   ──┐
   ├─ Samus<'_>  ─┐                          ├─ enemies: [Enemy; 12] │
   ├─ Ens/EnsExtra│ 全是"往里读写"的视图       ├─ world:   World   ──┘  实体只碰自己的字段
   ├─ World       │                          ├─ render:  Render  (PPU/CHR/nametable/scroll)
   ├─ FrameState ─┘                          ├─ oam:     Oam     ($0200-$02FF)
   └─ 全部状态都在一个字节数组里               ├─ apu_log: ApuLog  (APU 寄存器写日志)
                                             └─ frame:   FrameState (帧计数/手柄/区域/NMI)

                                             边界（不进入游戏运行期）
                                             ① 装载：NesImage → 实体字段
                                             ② 投影：实体字段 → NesImage（只给 oracle）
```

| 现状 | 问题 |
|---|---|
| `Manager` 持有 `NesStorage`（`[u8; 0x800]` RAM + `[u8; 0x2000]` WRAM） | 所有状态在一个字节数组里 |
| `Samus<'a> { mem: &'a mut Manager }` | Samus 不持有任何状态，只是全局内存的借用视图 |
| `mem.enemy82()` / `mem.ctrl_shadow()` 等 typed 访问器 | 地址换成了方法名，**容器没变**；仍是"全局内存换皮" |
| 各例程共享 `$00-$0F` zero-page 临时区 | 原版是"共享寄存器"，被固化成了全局字段 |
| 跨实体读写靠 `mem.read_ram(SAMUS_X)` | 实体之间通过全局内存隐式耦合 |
| `data/status/nes_map.json`：face 2272 B = Owner 1922 + View 23 + **Unmodeled 197 + Undeclared 153** | **350 字节无 typed 归属**——实体化前必须先给它们指定归属 |

---

## 2. 目标架构

### 2.1 内存归属

```rust
pub struct GameState {
    pub samus:   Samus,             // 实体，持自己的字段
    pub enemies: [Enemy; 12],
    pub world:   World,             // 房间 / 滚动 / 地形 / 房间缓冲
    pub render:  Render,            // PPU：CHR 8KB + nametable + palette + scroll + ppuctrl
    pub oam:     Oam,               // $0200-$02FF（256 B 精灵表）
    pub apu_log: ApuLog,            // APU 寄存器写日志（写序/写次/字节值必须保真）
    pub frame:   FrameState,        // 帧计数 / 手柄 / 区域 / NMI / 中断相位
}

// Samus 直接沿用现有 SamusState 的字段集（crates/game-core/src/samus/state.rs:182-230，
// 已是实体字段模型，含非 RAM 行为字段），不另造字段名：
pub struct Samus {
    status: SamusStatus,            // 具名类型（enum），不是 u8
    speed_y: i8, speed_x: i8,       // $0308/$0309
    accel_y: i8, accel_x: i8,       // $0314/$0315
    pos: Position,                  // $030C/$030D/$030E
    anim: Anim,                     // $0303-$0306
    radius: Radius,                 // $0301/$0302
    on_elevator: u8,                // $0307
    is_hit: u8, on_screen: u8,      // $030A/$030B（位域保持 u8）
    jump_disp: u8,                  // $030F
    sub: SubPixel,                  // $0310-$0313
    horz_speed_max: u8,             // $0316
    vitals: SamusVitals,            // $0106/$0107 —— u16 BCD，不是 u8
    load_consumed_frame: bool,      // 非 RAM：行为相位记账
    deferred_horz_px: i16,          // 非 RAM：行为相位记账
}

pub struct Enemy {
    status: EnemyStatus,            // 具名类型
    pos: Position, speed: Speed,
    health: u8, radius: Radius,
    movement_index: u8,             // $0406（movementInstrIndex）
    delay: u8,                      // $0409
    type_flags: u8,                 // $6B02 —— 位域，保持 u8（&0x0F/&0x1F/&0x3F 皆有）
    // …字段名沿用现有 Ens/EnsExtra 的语义命名，逐条给 asm 证据指针
}
```

**字段证据纪律**（AGENTS.md §3）：每个字段的命名必须带 A/B 级证据（asm 符号/地址/trace id）。
没有证据的语义名一律退回现状名（`data06`/`movement_index` 这类），**不得凭"看起来像"改名**。

**不设 `EnemyType`/`Action` 这类 enum**：type 字节是位域（`&0x0F`、`:337 &0x1F`、`:714 &0x3F`、
`:718` 写 0/$20、`pipe_bug_hole.rs:98` 写 0xFF），enum 表达不了位操作；也没有单一 `action` 字节
（Ens 布局是 MOVEMENT_INDEX=8 / WEAPON_ACTION=14 / DELAY=9）。

### 2.2 三条规则

1. **实体方法只碰 `self` 的字段**：`impl Enemy { fn move_x(&mut self, dx: i8) { … } }`，
   方法体内不出现 `mem`、不出现 `read_ram`/`write_ram`。
2. **跨实体靠显式传参**（Rust 不相交字段借用天然支持）：

```rust
impl Enemies {
    fn step(&mut self, samus: &Samus, world: &mut World, oam: &mut Oam, sfx: &mut Sfx) { … }
}
// 调用侧：enemies.step(&state.samus, &mut state.world, &mut state.oam, &mut state.sfx);
// 各字段是 GameState 的不相交成员 ⇒ 借用检查器放行，不需要全局内存
```

3. **NES 字节布局只活在两个边界**：装载（`NesImage` → 实体字段）与投影（实体字段 → `NesImage`，
   只服务 oracle）。

### 2.3 zero-page 临时区：三类处理

NES 原版用 zero-page 当"共享寄存器"，各例程反复读写同一批字节。**在实体内存模型里它们分三类**：

| 类 | 例 | 处理 |
|---|---|---|
| A. 纯例程内临时量 | `$00/$01` 作 `decide_anim` 的两个即时量 | **返回值**：`fn decide_anim(&self) -> AnimDecision`（`enemy/framework.rs:868-895` 已有先例） |
| B. 跨例程共享的指针/参数 | `$00/$01` 作 16 位指针（`title/intro.rs:58/61` 置 ptr00 → `:331` 读 dst → `:358` 写回推进后 dst）；NMI 也写 ptr00（`frame/nmi.rs:110`） | **参数贯穿**：把指针作为 `&mut u16` 参数在调用链里传，不进内存 |
| C. oracle 需要看到的 zp 字节 | L3 zp 腿逐字节比 `$0000-$00FF` | **边界 scratch 影子**：投影时把当时的临时量写回字节；**不进实体字段** |

**关键**：C 类是"投影才存在的字节"，实体不持有它们。这样既不违反"实体不碰全局"，又保住 zp 腿逐字节对拍。

### 2.4 与 ROM 物理内存的映射（不丢 oracle）

**接口在 `NesImage` 级，不是 `&[u8; 0x800]`**：Enemy 的 status/type/radius/anim 在 **EnsExtra = WRAM
`$6AF4`**（`crates/game-core/src/state.rs:102-110` 投影到 `0x6AF4 + slot*16 + off`），只给 2KB RAM 装不出来。

```rust
impl Enemy {
    const RAM_BASE:   u16 = 0x0400;   // Ens 表基址（RAM）
    const WRAM_BASE:  u16 = 0x6AF4;   // EnsExtra 表基址（WRAM）
    const STRIDE:     u16 = 0x10;     // 每槽 16 B
    pub fn from_nes(img: &NesImage, slot: usize) -> Self;   // 装载
    pub fn write_nes(&self, dst: &mut NesImage, slot: usize); // 投影
}
```

**恒等判据（重定义）**：不是"对任意 x"，而是

1. **边界恒等**：`to_nes(from_nes(x)) == x`，x = oracle 实测的 `NesImage`（RAM 0x800 + WRAM 0x2000）；
2. **运行等价**：推进 N 帧后 `to_nes(state)` 与 Mesen2 实测 RAM **逐字节相等**（保留现有逐帧对拍能力）；
3. **未建模字节直通**：nes_map 里 Unmodeled 197 + Undeclared 153 = 350 字节无 typed 归属——
   它们在投影里**直通**（由边界 scratch 影子承载），不参与实体字段，也不假装已建模。

**为什么不能"对任意 x 恒等"**：350 字节是 zero-page 临时量、栈 $0100-$01FF、OAM 影子等，
本就不该有实体字段；要求任意 x 恒等等于要求给它们造字段，那正好违背"实体不碰全局"。

**现有证据工具保留并适配**：

| 工具 | 现状 | 实体化后 |
|---|---|---|
| oracle 逐帧 RAM dump | 比全局 Manager 字节 | 比 `to_nes()` 输出，逐字节不变 |
| `ram.hex` / `ppu.hex` 腿 | `snapshot_nes()` 起底 | 同上；`ppu.hex` 来自 `GameState.render` |
| L3 `WATCH_FACES` | zp `$0000-$00FF` + iram `$0100-$07FF` + **wram 全 8KB** + pw `$6988-$69B3` | zp/iram/wram 由投影提供；wram 全 8KB 含房间缓冲 $6000-$67FF |
| `--state-out` 结构化快照 | 实体字段 | 不变 |
| 独立 hex 文件 | `.gitattributes` 标 `-diff` | 不变（不作 diff 载体） |

**L3 game-core 腿现状**：`gates/cli.py status` 明说 L3 **game-core 腿未启用**（S5 生成
`analysis/dump/*.frames.jsonl` 后才自动启用）。所以每批验收**不能**写成"oracle 逐帧对拍"，
本方案改用 **ram.hex 腿（L4 慢层）** + **边界恒等 + 运行等价** 作为可执行判据；S5 落地后再把
逐帧对拍接回来。

---

## 3. 迁移策略

### 3.1 批次顺序（按实体化重排，supersede 旧计划）

> 本方案取代 `docs/design/ram-layer-retirement-plan.md` 的"typed 访问器"路线。旧文已加日期更正注。

| 批次 | 域 | 理由（实测口径，非"成本最低"臆测） |
|---|---|---|
| **0** | **归属表（纯文档，零风险）** | 350 未建模字节 + 630 裸调用族的"字节→实体/边界"归属表。没有这张表，任何批次的"迁移完成"都不可证 |
| 1 | enemies / explosion | 业务裸调用已 0（195 处已迁），真工作是把 `SlotState` 从 7 字节 typed 补到 15 字节 + 实体持有 + `$0406` 三语义 + `$00/$01` 共享。**实测后再定工作量** |
| 2 | title / sound | 重开已关闭批次：typed 访问器是过渡态，实体化要在它们之上再做一层 |
| 3 | world | 269 处（room_draw 112 + elevator 93 + room_load 36 + camera 10 + update 9 + door 7 + statue 2） |
| 4 | samus | 已关闭批次 5；还登记着 `OnFrozenEnemy` 写点未移植（冻敌挡重力死代码） |
| 5 | frame / render / memmap | 77（boot 46 + nmi 30 + engine 1）+ 35（present_nes/oam 17 + gfx 10 + enemy_sprite 4 + vram 4） |

### 3.2 每批三件套

| 步骤 | 动作 | 判据 |
|---|---|---|
| 契约 | 盘点该域所有"读/写 RAM 点"→ 归入实体字段 | 清单 = 实际调用点（**命令固定**：`python3 tools/raw_surface.py --list`、`python3 tools/nes_map_check.py --list`、`python3 tools/no_raw_addr.py --list`、`python3 gates/cli.py status`） |
| 实现 | 建实体结构 + 装载/投影 + 迁移调用点 | 测试全绿；**实体内没有任何 `write_ram`** |
| 等价 | 边界恒等 + 运行等价（ram.hex 腿） | 逐字节一致 |

### 3.3 硬约束（写进每批验收）

1. 实体方法体内**不得出现** `read_ram`/`write_ram`；
2. 实体结构**不持有** `&mut Manager`；
3. `Manager` 只保留调度 + 装载/投影；按地址的读写 API（`ram()`/`ram_mut()`）**最终消失**；
4. 测试读字段（`e.status`），不读地址（`mem.ram()[0x0400+…]`）；
5. 现有 typed 访问器（`ctrl_shadow()`/`enemy82()` 等）**逐域退场**，不保留兼容层；
6. **门禁口径变更须单独 commit + 基线影响说明**（AGENTS.md §5），涉及：
   raw-surface / arch-coupling / nes-map / bankvars / no-raw-addr 五个门禁；
   "天然归零"对 350 未建模字节不成立，须按 §2.4 的直通口径重定义；
7. 不加"同域直改违规"类文本扫描门禁；域隔离由 `pub(crate)`/私有可见性承担。

---

## 4. 对现有资产的影响

| 资产 | 影响 | 处置 |
|---|---|---|
| 最近 6 批的 typed 访问器（weapon/pickup/title/sound/samus/enemy） | **大面积退场** | 过渡态；退场时逐域删除。**语义命名与 asm 证据可复用，验证层要重做**——spec 验收判据（raw_surface 760→531、arch-coupling 252→163）随访问器退场作废，arch-coupling/no-raw-addr 账本指纹键全变需重生成 |
| `NesStorage`（`memmap/storage.rs`） | 从"运行期存储"降为"装载/投影边界" | 逐域退场，最终只剩边界编解码 |
| raw-surface / arch-coupling / nes-map / bankvars / no-raw-addr | 口径重定义 | **单独 commit + 基线影响说明** |
| oracle 对拍 | 不变 | 对拍点改接 `to_nes()` 输出 |
| L4 像素 smoke | 不变 | 判据仍是 smoke-only |
| `write_io`（20 处 PPU/APU/OAM-DMA/MMC1 直写） | **必须保留写序、写次与字节值**（`docs/design/memory-retirement-frame.md` §0） | 实体模型不替换它们；归入 `render`/`oam`/`apu_log` 边界 |

**文档关系**：

- `docs/design/ram-layer-retirement-plan.md` —— 本方案 **supersede** 它（原文加日期更正注）；
- `docs/design/typed-struct-plan.md`（"NES memory 变成投影"，15 个 typed 面是机制）——
  本方案取代其机制，但保留"投影"概念；关系须在文内显式声明；
- `docs/design/core-module-boundaries.md`（"memmap 地址只此一层"）——
  本方案把 `RAM_BASE/WRAM_BASE/STRIDE` 放进实体模块，属对那条红线的**有意偏离**，须在该文档登记。

---

## 5. 验收标准（可证伪）

1. **实体内无全局写入**：`grep` 各实体域方法体，零 `read_ram`/`write_ram`/`&mut Manager`；
2. **边界恒等**：`to_nes(from_nes(x)) == x`，x = oracle 实测 `NesImage`；
3. **运行等价**：推进后 `to_nes(state)` 与 Mesen2 实测 RAM 逐字节相等（ram.hex 腿）；
4. **类型化**：实体字段使用具名类型（`SamusStatus`/`EnemyStatus`/专用 `enum`），不是 `u8`；
5. **跨实体显式**：实体间调用签名能看出数据依赖（`&Samus`、`&mut World`），无隐式全局读写；
6. **门禁不回退**：`gates/cli.py check` 全绿；五个门禁口径按新定义只降不升，且变更有单独 commit + 基线说明。

---

## 6. 风险与缓解

| 风险 | 缓解 |
|---|---|
| 迁移过程中丢失 oracle 等价性 | 每批"装载→投影→边界恒等→运行等价"闭环先跑通，再迁逻辑 |
| zero-page 临时区语义在改局部变量时出错 | 逐例程对照 asm 确认读写顺序；改完必须过运行等价；zp 投影由边界 scratch 承载 |
| 350 未建模字节无人认领 | 批次 0 先出归属表，作为所有批次的分母 |
| 工作量失控（架构级重写，非几百个调用点） | 分批推进，每批可独立验证与回滚；先小实体后大实体 |
| 与现有 6 批工作冲突 | 明确 typed 访问器是过渡态，退场不保留兼容层；验证层重做成本已计入 |
| 实体字段与 ROM 布局不一致导致隐蔽 bug | 实体字段只经 `from_nes`/`write_nes` 与外界交换，边界集中，便于核对 |
| L3 game-core 腿未启用，逐帧对拍跑不了 | 验收改用 ram.hex 腿；S5 落地后再接回 |

---

## 7. 三问的推荐（已收敛）

| 问题 | 推荐 | 理由 |
|---|---|---|
| 实体是否允许"自己持有 ROM 布局的字节数组"作为内部存储？ | **不允许**。实体内是类型化字段；**字节缓冲是边界状态**，以具名类型存在（`RoomBuffer` newtype，带具名访问器，不暴露裸 `[u8;N]`） | 房间缓冲 $6000-$67FF 是字节缓冲不是游戏状态，归 `World` 的具名字段；与"实体不碰全局"不冲突 |
| 跨实体读取/写入用传参还是只读视图？ | **显式传参**：`&mut Enemy, &Samus, &mut World, &mut Oam, &mut Sfx` 等 | Rust 不相交字段借用天然支持；敌域 1078 处 mem 调用含大量跨实体写，必须显式化 |
| `Manager` 最终是否彻底消失？ | **保留为调度器**（`Manager { state: GameState }`），但**彻底删掉** `read_ram`/`write_ram`/`ram()` 这类按地址 API | 与 `GameState` 含 `frame` 不重复；地址 API 是全局内存的最后残留 |

---

## 8. 下一步

1. **批次 0（纯文档，零风险）**：350 未建模字节 + 630 裸调用族的归属表；
2. 批次 1（enemies/explosion）：按 §3.2 三件套推进，先做"实体持有 + 装载/投影"的最小闭环，
   跑通边界恒等与运行等价，再迁逻辑；
3. 每批独立复核（证伪立场）通过后才算完成。
