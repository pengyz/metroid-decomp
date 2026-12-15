# 实体持有自己的内存：目标架构与迁移方案

> 状态：**待对抗复核**（复核通过后按本方案落地）。
> 起因：用户裁定——「把 `mem.read_mem` 改成 `mem.ctrl_shadow`，是把通用读写语义替换成了操作语义，但 mem
> 这个实体还在，和我的诉求不对应。我的要求是**不存在全局 mem 对象，每个类有自己的内存，比如 Samus、Enemy，
> 它们不会在内部把内存写入全局**」。

## 摘要

现在全部游戏状态存在一个全局字节容器里，实体只是"往里读写的视图"。本方案把内存所有权交还给实体：
`Samus`、`Enemy` 各自持有类型化字段，方法体内只碰 `self`；`Manager` 退化为调度器；NES 字节布局只在
**装载**与**投影**两个边界出现，供 oracle 逐帧对拍。迁移按域分批推进，每批都要过独立复核与 oracle 等价验证。

---

## 1. 现状：内存归属是倒的

```
现在（全局内存 + 视图）                    目标（实体内存 + 边界投影）

  Manager                                   GameState
   ├─ NesStorage (0x800 RAM + 0x2000 WRAM)    ├─ samus: Samus ──┐
   ├─ Samus<'_>  ─┐                           ├─ enemies: [Enemy; 12]
   ├─ Ens/EnsExtra│ 全是"往里读写"的视图        ├─ world: World ──┘  实体只碰自己的字段
   ├─ World       │                           └─ frame: FrameState
   └─ FrameState ─┘
                                             边界（不进入游戏运行期）
  问题：Samus 的方法把字节写进全局容器          ① 装载：ROM 房间数据 → 实体字段
       实体没有自己的状态                        ② 投影：实体字段 → NesImage 字节（只给 oracle）
```

| 现状 | 问题 |
|---|---|
| `Manager` 持有 `NesStorage`（`[u8; 0x800]` RAM + `[u8; 0x2000]` WRAM） | 所有状态在一个字节数组里 |
| `Samus<'a> { mem: &'a mut Manager }` | Samus 不持有任何状态，只是全局内存的借用视图 |
| `mem.enemy82()` / `mem.ctrl_shadow()` 等 typed 访问器 | 地址换成了方法名，**容器没变**；仍是"全局内存换皮" |
| 各例程共享 `$00-$0F` zero-page 临时区 | 原版是"共享寄存器"，被固化成了全局字段 |
| 跨实体读取靠 `mem.read_ram(SAMUS_X)` | 实体之间通过全局内存隐式耦合 |

**为什么不能停在 typed 访问器**：它只消灭了地址字面量，没有消灭全局状态容器。游戏逻辑依然依赖 NES
内存布局，"现代化"无从谈起——这正是用户否决的形态。

---

## 2. 目标架构

### 2.1 内存归属

```rust
pub struct GameState {
    pub samus:   Samus,            // 实体，持自己的字段
    pub enemies: [Enemy; 12],
    pub world:   World,            // 房间 / 滚动 / 地形
    pub frame:   FrameState,       // 帧计数 / 手柄 / 区域 / NMI 等非实体量
}

pub struct Samus {
    pub status:  SamusStatus,      // 具名类型，不是 u8
    pub pos:     Pos,              // { x: u16, y: u16 }
    pub speed:   Speed,            // { x: i8, y: i8 }
    pub health:  u8,
    pub gear:    Gear,             // bitflags
    pub facing:  SamusDir,
    // …全是自己的字段，没有 mem
}

pub struct Enemy {
    pub status:  EnemyStatus,
    pub pos:     Pos,
    pub speed:   Speed,
    pub health:  u8,
    pub r#type:  EnemyType,        // 专用 enum，不是 u8
    pub facing:  SamusDir,
    pub action:  Action,
    // …
}
```

### 2.2 三条规则

1. **实体方法只碰 `self` 的字段**：`impl Enemy { fn move_x(&mut self, dx: i8) { … } }`，
   方法体内不出现 `mem`、不出现 `read_ram`/`write_ram`。
2. **跨实体靠显式传参**：`Enemies::step(&mut self, samus: &Samus, input: &Input)`；需要读多个实体时用
   只读视图（`&WorldView`），不引入全局内存。
3. **NES 字节布局只活在两个边界**：装载（ROM → 实体字段）与投影（实体字段 → `NesImage`，只服务 oracle）。

### 2.3 zero-page 临时区：从"共享内存"变"局部变量"

NES 原版用 `$00-$0F` 等 zero-page 临时区当"共享寄存器"，各例程反复读写同一批字节。**在实体内存模型里，
它们不该是内存，应该是 Rust 局部变量/返回值**：

```
原版：  decide_anim_active 把结果写 $00/$01 → 调用方再读 $00/$01
目标：  fn decide_anim(&self) -> AnimDecision   // 结果直接作为返回值
```

这也是"把 `$00/$01` 做成 `mem.decide_anim_active()`"仍然错误的原因——它把共享寄存器**永久固化**成了全局字段。

### 2.4 与 ROM 物理内存的映射（不丢 oracle）

每个实体结构带两个编解码方法，物理布局只在这里出现：

```rust
impl Enemy {
    const NES_BASE:   u16 = 0x0400;   // Ens 表基址
    const NES_STRIDE: u16 = 0x10;     // 每槽 16 B
    pub fn from_nes(src: &[u8; 0x800], slot: usize) -> Self;   // 装载
    pub fn write_nes(&self, dst: &mut [u8; 0x800], slot: usize); // 投影
}
```

| 边界 | 方向 | 用途 |
|---|---|---|
| 装载 | ROM 房间数据 / oracle RAM → 实体字段 | 进房、回放、诊断 |
| 投影 | 实体字段 → `NesImage` 字节 | **只给 oracle 对拍** |

**恒等判据**：`to_nes(from_nes(x)) == x`（任意 x）；且推进后 `to_nes(state) == oracle 实测 RAM`。
这样 `$0400+16i` 变成 `enemies[i]` 的**编码细节**，而不是每条语句的寻址细节。

**现有证据工具保留并适配**：

- oracle 逐帧 RAM dump → 对拍点从"全局 Manager 字节"改为"`GameState::to_nes()` 的输出"，逐字节不变；
- `ram.hex` / `ppu.hex` 腿逻辑不动，仍是 NES 布局；
- 结构化快照（`--state-out`）给出各实体字段，供诊断；
- 独立 hex 文件在 `.gitattributes` 标 `-diff`，不作为 diff 载体，主证放在域结构化测试。

---

## 3. 迁移策略

### 3.1 顺序：先小实体，后大实体

| 批次 | 域 | 为什么这个顺序 |
|---|---|---|
| 1 | enemies / explosion 池 | 已有部分 typed 结构，迁移成本最低，适合先把闭环跑通 |
| 2 | title / sound | 与渲染耦合低，风险小 |
| 3 | world / samus / render / memmap / frame | 主战场，工作量最大，放最后 |

### 3.2 每批三件套

| 步骤 | 动作 | 判据 |
|---|---|---|
| 契约 | 盘点该域所有"读/写 RAM 点"→ 归入实体字段 | 清单 = 实际调用点（脚本复算，不手抄） |
| 实现 | 建实体结构 + 装载/投影 + 迁移调用点 | 测试全绿；**实体内没有任何 `write_ram`** |
| 等价 | oracle 逐帧对拍 + `to_nes(from_nes)` 恒等 | 逐字节一致 |

### 3.3 硬约束（写进每批验收）

1. 实体方法体内**不得出现** `read_ram`/`write_ram`；
2. 实体结构**不持有** `&mut Manager`；
3. `Manager` 只保留调度 + 装载/投影；按地址的读写 API（`ram()`/`ram_mut()`）**最终消失**；
4. 测试读字段（`e.status`），不读地址（`mem.ram()[0x0400+…]`）；
5. 现有 typed 访问器（`ctrl_shadow()`/`enemy82()` 等）**逐域退场**；
6. 门禁口径随模型调整：raw-surface / arch-coupling 度量的是"裸地址调用"，在实体模型里应**天然归零**——
   若它们因为实体化而下降，是正确结果，不是放宽；
7. 不加"同域直改违规"类文本扫描门禁；域隔离由 `pub(crate)`/私有可见性承担。

---

## 4. 对现有资产的影响

| 资产 | 影响 | 处置 |
|---|---|---|
| 最近 6 批的 typed 访问器（weapon/pickup/title/sound/samus/enemy） | **大面积退场** | 它们是过渡态；退场时逐域删除，不保留兼容层 |
| `NesStorage`（`memmap/storage.rs`） | 从"运行期存储"降为"装载/投影边界" | 逐域退场，最终只剩边界编解码 |
| raw-surface / arch-coupling 棘轮 | 口径重定义 | 目标从"减少裸地址调用"变成"实体化后天然归零" |
| oracle 对拍 | 不变 | 对拍点改接 `to_nes()` 输出 |
| L4 像素 smoke | 不变 | 判据仍是 smoke-only |
| 门禁 `gates/checks.json` | 不改 | 迁移不改门禁规则 |

---

## 5. 验收标准（可证伪）

1. **实体内无全局写入**：`grep` 各实体域方法体，零 `read_ram`/`write_ram`/`&mut Manager`；
2. **装载/投影恒等**：`to_nes(from_nes(x)) == x` 对任意 RAM 镜像成立；
3. **oracle 逐帧一致**：`to_nes(state)` 与 Mesen2 实测 RAM 逐字节相同（保留现有逐帧对拍能力）；
4. **类型化**：实体字段使用具名类型（`SamusStatus`/`EnemyType`/专用 `enum`/`bitflags`），不是 `u8`；
5. **跨实体显式**：实体间调用签名能看出数据依赖（`&Samus`、`&Input`），无隐式全局读写；
6. **门禁不回退**：`gates/cli.py check` 全绿；raw-surface/arch-coupling 按新口径重定后只降不升。

---

## 6. 风险与缓解

| 风险 | 缓解 |
|---|---|
| 迁移过程中丢失 oracle 等价性 | 每批"装载→投影→逐帧对拍"闭环先跑通，再迁逻辑 |
| zero-page 临时区语义在改局部变量时出错 | 逐例程对照 asm 确认读写顺序；改完必须过 oracle 逐帧对拍 |
| 工作量失控（架构级重写，非几百个调用点） | 分批推进，每批可独立验证与回滚；先小实体后大实体 |
| 与现有 6 批工作冲突 | 明确 typed 访问器是过渡态，退场不保留兼容层；棘轮口径同步重定义 |
| 实体字段与 ROM 布局不一致导致隐蔽 bug | 实体字段只经 `from_nes`/`write_nes` 与外界交换，边界集中，便于核对 |

---

## 7. 待用户拍板（决定第一批的接口形状）

| 问题 | 我的推荐 |
|---|---|
| 实体是否允许"自己持有 ROM 布局的字节数组"作为内部存储？ | **允许，但只在装载/投影边界**；实体内部是类型化字段，不留 `[u8; N]` 作为字段本体 |
| 跨实体读取（如敌人读 Samus 位置）用传参还是只读视图？ | **传参**（`&mut Enemy, &Samus`）；需要多个实体时用只读视图，不引入全局内存 |
| `Manager` 最终是否彻底消失？ | **保留为调度器**（`Manager { state: GameState, frame: FrameState }`），但彻底删掉 `read_ram`/`write_ram`/`ram()` 这类按地址 API |

三条定了之后，我把第一批（enemies / explosion 实体化）写成可执行契约，按"先做 → 独立复核"推进。
