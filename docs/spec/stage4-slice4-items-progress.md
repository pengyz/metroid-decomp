# 阶段 2 切片 S4 规格：掉落拾取、道具与进度

> **状态：S4 实施完成并通过切片出口独立复核（2026-12-20，`v-stage4-exit` verdict=pass，无阻断）。** 本文件描述可观察行为与验收口径，不绑定实现代码。
> S4 是阶段 2 的第四个切片（S0 展示契约、S1 玩家与武器、S2 世界与展示、S3 敌人与投射物之后的道具/进度切片）。
> 证据等级与复现命令沿用既有规格；**A/B 级结论才可进入行为规则**。既有权威规格与本文件重叠处，以既有规格的证据与细节为准，本文件补齐新内核跨切片的接入规则与接口。

## 0. 摘要与范围

### 0.1 本切片要交付什么

把「敌人掉落被玩家拾取 → 奖励结算」「房间内能力/道具的生成、触摸、授予与唯一历史」「红/蓝/导弹门禁」「雕像/桥/Boss 进度门」迁入新内核（`game-domain` / `game-rules-nes` / `game-shell-pc` 的现代契约投影），并让新内核的玩家状态跨房/跨区保留。

### 0.2 本切片包含

1. **掉落接触奖励**：S3 已实现敌人死亡入 Pickup 槽与倒计时；S4 完成 `UpdateEnemy_Pickup` 的接触（`isHit & $24`）结算、移除与玩家奖励（导弹/能量，含 metroid 大奖励、上限/BCD/能量罐上限语义）。
2. **能力道具（PowerUp）**：房间载入扫描特项（type 2）、2 槽生成/存活/可见/埋入实心块淘汰、屏幕半径判定、触摸授予、槽清空与「道具房音乐」语义请求。
3. **道具唯一历史**：`ItemKind`/`ItemId` 语义模型；已收集判定、追加、重复语义；SpawnPowerUp 与门开写历史。
4. **玩家装备/能量/弹药扩展**：`energy_tank_count`（0..=6）、能量语义范围扩展（修正 S1 的 0..999 上限为 0..=9999 BCD 四位，满血=999+1000×罐数）；能力位授予；导弹罐 +5 当前/上限；能量罐满血。
5. **门禁**：红门（5 命中）、十发导弹门（10 命中）、蓝门（1 命中）的弹种识别、门 HP/开门移除/蓝门重关延迟、红/十发门开写历史并持久、非导弹弹不扣门 HP；能力门禁在新内核已有的行为（螺丝不破砖、波束撞实心瓦继续、长束不超时、高跳重力、Varia 半伤、冰束冻结、变形球半径）在 S4 中只在门/道具改动影响处回归确认，不重写。
6. **进度/雕像/桥**：双雕像持久状态（Kraid/Ridley）、小 Boss 死亡结算（LDD75：状态/延时旗/+75 导弹）、进房 Boss 重生门、雕像命中/升起/闪烁、桥生成 8 块 TileBlast 与本房间桥状态、房间内雕像背景瓦效应；接口为 S5 Boss 状态机预留，S4 不实现 Boss AI。
7. **契约与场景**：现代观测支持 `item_collected` 事件与 `player.energy_tanks`/`item.power_up_slots`/`item.history` 字段（`since: s4`）；S4 T2 场景覆盖可自然到达的拾取/掉落奖励/红门；进度/雕像/桥的 T2 满路径因 S5 Boss 未实现登记为跨切片缺口并在 S5 补齐。

### 0.3 本切片不包含

| 不纳入项 | 归属 | 说明 |
|---|---|---|
| Kraid/Ridley/MotherBrain/Zebetite 的 Boss 状态机、攻击、场景流程（含 KraidLint/Nail、RidleyFireball） | S5 | S3 已以 fail-loud 边界保留；S4 只实现 Boss 死亡后的进度结算入口与雕像/桥，不实现 Boss AI |
| Tourian Rinka spawner、EndTimer、MotherBrain/Zebetite/Ending、`ChooseEnding`、密码提交/导入结局流程 | S5 | 进度状态与密码导入/导出（`LoadTanksAndMissiles` 雕像位）留待 S5 统一接入 |
| 玩家死亡/重生/模式切换/标题/存档全流程 | S5 | 现有接口保持 |
| 音频完整实现（APU/SFX/音乐） | S6 | S4 可记录语义音乐/音效请求（如 ItemRoomMusicStatus 语义），不在本切片产出可听声音；不扩 `sfx_triggered` |
| 旧核心 `crates/game-core` 的行为修改或新内核对旧核心的调用 | — | 旧核心只作参考证据；strict 目录不得依赖旧 crate |
| 逐帧硬件拟合、L4 像素判定 | 冻结 | 遵循验收范式（`docs/spec/acceptance-paradigm.md`）：L4 smoke-only；不以逐帧强一致作为验收；S4 T2 差异按冻结窗口与已知偏差登记 |
| S1/S2/S3 既有行为的新改动 | — | 既有 29 个契约场景（28 个 T2 + 1 个 T1）与新内核既有单测保持通过；仅修正能量语义上限这一 S1 既有边界并注明 |

## 1. 验收

1. **规格/计划复核**：本规格与实施计划经独立 verifier 只读复核 pass（无阻断）。
2. **单元/集成**：`game-domain`/`game-rules-nes` 新逻辑有单元测试（每条行为规则至少一个正例与一个边界/反例：掉落接触并不重复奖励、历史去重语义、槽满/槽清、能量罐 6 罐满血与 0 罐满血、导弹罐溢出、红门非导弹不扣血、红门开门写历史、雕像阶段/桥门、Boss 重生门、每帧相位顺序）；`cargo test --workspace` 全绿，基线只升不降。
3. **契约**：`run.py check` 通过（新增字段/事件/场景的映射、validator 关卡）；S4 新增 T2 场景（见 §6）在新旧两侧差异判定为 pass，或按本文件 §6 的已知偏差条款明确登记；既有 T2/T1 场景不回归。`item_collected` 事件在新内核产出且与 oracle 的 `detect_item_collected`（历史条目总数）一致。
4. **门禁**：`python3 gates/cli.py check` 全绿（SKIP/TOLERATED 显式打印）；`python3 gates/cli.py l4` 视为 smoke，既有采集点不回归；`python3 gates/cli.py all` 按切片收口记录读数（既有 T1⑥ 账外项不作为本切片阻断）。
5. **不破坏旧证据**：ROM sha256、seed 投影、既有 29 个契约场景、既有单测基线均不变；不通过调阈值/加白名单掩盖差异。
6. **独立出口复核**：切片完成后由 verifier 只读证伪复核 verdict=pass（抽检覆盖 S4 全部新增规则与契约字段/事件），非阻断文档项收口。

**验收结果（2026-12-20）：** 独立规格/计划复核 `v-spec4-s4` pass；Task1–Task8 独立 verifier pass 并合并、Task9 文档收口 pass（`v-stage4-task9`）；Task10 出口复核 `v-stage4-exit` verdict=pass（无阻断，见 findings §8）。S4 新增 T2 `s4-item-pickup`、`s4-drop-pickup` 均 pass (match)；`s4-red-door` 为已登记 T2 缺口（无自然输入、未用 provisions/未伪造）。`cargo test --workspace --locked` 2020 passed/0 failed/1 ignored；`pytest tools/tests/test_contract_*.py` 128 passed；`run.py check` 35 字段/15 事件/31 场景/0 容差（mapping `c966da26…`）；`gates/cli.py check` PASS=26/FAIL=0/SKIP=3/TOLERATED=1；`gates/cli.py l4` PASS 172 格（match 21/diff 151/blocked 0，smoke）；`gates/cli.py all` EXIT=1、SELFTEST 172/173，唯一失败为既有 T1⑥（非本切片）；旧 29 oracle body 一致、旧 17 modern T2 15 pass + 2 条 S3 既有位移偏差；拾取后 WaitTimer 240 帧冻结、Boss/桥 T2 满路径等缺口登记见 §6.2/§10。

## 2. 证据基线

| 领域 | 权威规格/证据 | 本切片要用的要点 |
|---|---|---|
| 掉落与 Pickup 奖励 | `docs/spec/drops-and-pickups.md`（`07:DCF5`/`07:F483`/`07:DD2A-53`） | 奖励时机、弹种/奖励数值、1 帧延迟、Tourian 重试、配额；S3 遗留的接触奖励 |
| 道具/装备/历史 | `docs/spec/items-equipment.md`（`07:DB2F`/`07:DBF7`/`07:DD97`/`07:DC1C-67`）、`docs/spec/pickup-powerup-slot.md`（2 槽 $0748-$0757 布局） | pu 类型映射、历史 ID 编码、能量罐/导弹罐语义、门历史 `pu_MISSILEDOOR=0A`；注意本规格 §4.7 对能量满血的更正 |
| 门与能力门禁 | `docs/spec/items-equipment.md` §门、`docs/spec/doors-elevators.md`、`docs/spec/samus-movement.md`、`docs/spec/player-damage-chain.md` | 红门 hp=5、十发门 hp=10、蓝门 hp=1；弹种过滤、蓝门重关延迟 $50（80×2 帧）、红/十发门开启后移除不重关、可炸砖范围 |
| 雕像/桥/进度 | `docs/spec/statue-bridge-chain.md`、`docs/spec/game-progress.md`、`docs/spec/boss-ai-tables.md`（边界） | `$687B/$687C` 写/读点、`$01/$02` 选择性写入、bit7 抬起、LDD75、LoadStatues、桥 8 块 TileBlast、已击败 Boss 跳过装载 |
| 新内核现状 | `crates/game-rules-nes/src/player.rs`、`sim.rs`、`room.rs`、`door.rs`、`weapons.rs`、`enemies/common.rs`；S3 规格 | 相位顺序、现有字段/API、S3 保留的 S4 边界（PowerUps/TourianItems/AreaRoutine/Statues） |
| 契约/场景 | `data/contract/observation_map.json`、`data/contract/scenarios.json`、`tools/contract/`、`crates/game-shell/game-shell-pc/src/{contract.rs,modern.rs}` | 当前 35 字段/15 事件/31 场景、provisions 规则、场景 schema、`item_collected` 检测器、字段字符串编码格式 |
| 验收范式 | `docs/spec/acceptance-paradigm.md`（2026-12-16 更正）、用户裁定（m41866/m41834/m41862/m37473） | 通关 TAS + 人看录屏；逐帧拟合冻结；L4 smoke-only；对抗复核抽检；已知时序偏差登记不追逐 |

**对既有规格的日期更正（A 级 asm 证据）**：`docs/spec/items-equipment.md:35` 的「6 罐=999、5 罐=899」与 `$0106/$0107` 字节换算不符。按 `Health+1 $0107=(EnergyTankCount<<4)|$09`、`Health $0106=$99` 逐字节读作四位 BCD：0 罐满血 999，n 罐满血 = 999 + 1000×n（6 罐=6999；5 罐=5999）。S1 语义能量 0..=999 是 4 位 BCD 的子集；S4 将语义容量扩展到 0..=9999，`health_raw` 边界改为四位 BCD 编码（300→0x0300、6999→0x6999）。详见 §4.5，代码与规格更正随 Task 1。

## 3. 领域模型与接入架构

### 3.1 语义类型（`crates/game-domain`）

- **`ItemKind`**（`#[repr(u8)]` 或等价语义枚举，0..=10）：`Bombs=0, HighJump=1, LongBeam=2, ScrewAttack=3, MorphBall=4, VariaSuit=5, WaveBeam=6, IceBeam=7, EnergyTank=8, MissileTank=9, MissileDoor=10`。它只表达**道具种类语义**，不携带 RAM 地址；编号 0..=10 是历史 ID 编码/gear 位的稳定语义编号（A 级：`pu_*` 常量与 `1<<type` 授予、`CreateItemID` 的类型字段）。
- **`ItemId { kind: ItemKind, map_x: u8, map_y: u8 }`**：一条唯一道具记录，坐标是 `GetItemXYPos`/当前图格语义坐标（具体取整规则在 spawn 阶段按 `items-equipment.md`/`pickup-powerup-slot.md` 执行）。`ItemId` 等值比较按三者全等；`ItemHistory { entries: Vec<ItemId> }` 保持追加顺序，`contains(&ItemId)` 反向语义等价（线性查找即可）、`push` 总是追加（不因重复而拒绝；与 `AddItemToHistory` 一致）。历史上限由运行期存储决定，语义层不截断（旧 RAM 128 字节边界是存储投影问题）。
- **`PowerUpSlot`**（`crates/game-rules-nes` 或 domain 语义）：`kind: Option<ItemKind>`（空槽=`None`）、`x,y: u8`、`name_table: u8`（0/1）；不保留无用的 `unused[3]`/`data07` 字段。初始两槽空。
- **`StatueKind`** `{ Kraid, Ridley }`；**`BossProgress`** 为每座雕像的持久语义状态：
  - `Defeated`（原版状态字节 `$01`/`$02` 的选择子：Kraid 写 `1`，Ridley 写 `2`；语义上均为「Boss 已击败/像在闪、可打」）；
  - `Raised`（原版 bit7 置位：`$81`/`$82`，像已抬起、桥门条件）；
  - `NotDefeated`（0）。
  - 为了逐字节等价与契约投影，`ProgressState` 仍可保留两个 `u8` 状态字段 `kraid_status`/`ridley_status`（内部行为值），但对外语义 API 只暴露 `is_defeated(kind)`、`is_raised(kind)`、`record_boss_defeated(kind)`、`mark_raised(kind)`；代码注释说明这些值来自原版状态字节但不暴露 NES 地址。
- **`ProgressState { kraid_status: u8, ridley_status: u8, bridge_spawned: bool }`**：跨房间持久字段（`kraid_status`、`ridley_status`）与**本房间易失**的 `bridge_spawned`（LoadStatues 进有雕像房间时清 false；S4 中由 Room 载入/Sim 管理，不在持久跨区状态里）。`kraid_ridley_present` 保留在 Sim（Boss 是否在本房装载），由 Boss 重生门维护。
- **`ItemReward`/`Event`**：玩家奖励在 `game-domain` 以语义方法执行；`GameEvent` 增加 `ItemCollected { total: u32 }`（总历史条目数，等价于 `NumberOfUniqueItems/2`）。拾取音效/道具房音乐以**语义请求**记录（不扩音频契约，S6 消费；若需要事件，仅内部语义，不写入契约 15 事件集）。
- **玩家扩展**：`Player` 增加 `energy_tank_count: u8`（初值 0，合法 0..=6），`History` 不放进 `Player`（历史属于游戏进度/静态世界状态，放在 `Sim` 的 `ProgressState`/`ItemHistory`）。能力仍由既有 `AbilitySet` 表达（gear 位 0..7 的映射不变）；`MISSILES` 不属于 gear 位，导弹计数/上限仍用 `Player.missiles/max_missiles`。

### 3.2 模块边界（strict 目录纪律）

- 新代码位于 `crates/game-domain/src/`、`crates/game-rules-nes/src/`、`crates/game-shell/game-shell-pc/src/`（契约适配层）。**strict 文件（game-domain/game-rules-nes 生产逻辑）不得出现 NES 地址字面量/`$xxxx`/内存布局标识/`std::env` 开关**；所有地址到语义的转换只在装载/契约适配边界。
- `game-rules-nes` 不依赖 `game-core`；不复制旧 core 代码到新内核（行为语义可依据既有规格/测试重写）。
- 房间解析（`game-data`/`game-rules-nes::room`）可读 ROM 资产表，但输出语义 `RoomLayout`/`SpecialItem`/`StatuePresence`；不在 `game-rules-nes` 领域字段保留 NES 布局字节。
- 事件发送顺序遵循既有 Sim 的帧内事件排序（按契约事件序）；同一帧可以有多个事件。
- 确定性：不引入时钟/随机源；所有随机性继续使用 `Sim` 的 `RngState`，每帧尾一步；不改变既有 RNG 步进次数/相位（S3 场景保持）。

### 3.3 新内核每帧接入点（与 S3 相位对应）

保持 `Sim::tick` 既有相位相对顺序，替换 S3 的空操作边界（确切的相位插入点必须与旧核心 JSR 顺序一致，并在 Task 1/Spec 核对中固化）：

1. 载房冻结窗（S2）提前返回；
2. 敌人帧计数与 `UpdateAllEnemies`（含 S4 的 Pickup 接触奖励结算；奖励写入 Player 需在该相位后续玩家更新之前完成）；
3. 武器/投射物更新、门命中（S4 红/十发门 HP/弹种）、玩家 tick、炸弹；
4. **S4 AreaRoutine 的特项相关部分**（不包含 Boss 区域例程——Boss/区域脚本仍 S5 空操作边界；如旧顺序中 PowerUp 位于 Area 内，按实际 JSR 次序插入）；
5. 电梯/雕像更新（S4 双雕像状态机、Raise、桥；Boss AI 仍 S5 边界）；
6. 爆炸/Mellow/敌弹/Skree 等（S3）；
7. 门入口/门系统更新（含红/蓝门 HP 与重关延迟）；
8. 瓦片爆炸/碰撞；
9. HUD/玩家状态同步；
10. PipeBugHole（S3）、**PowerUps 更新**、TourianItems（S5 空操作边界）；
11. 滚动/房间载入（S4 在载入中接 ScanForItems/雕像/已击败 Boss 跳过）；
12. 事件、RNG 步进。

> 注：上述编号是描述性接入点；实现时必须按 `refs/m1disasm` 的 JSR 顺序核对（S3 规格 §4.1 的相位表），凡 S4 相位顺序与旧不同均需差分验证与偏差登记，不得静默交换。

## 4. 行为规则

### 4.1 R4.1 掉落接触奖励（S3 遗留）

- **前置**：S3 已把死亡敌人槽置为 Pickup、设定 animFrame（PickupTypeTable 80/81/89）、`data0D=$60`、配额与 Tourian 重试；S4 不改变掉落生成规则（S3 规则原样保留）。
- **接触条件**：在 Pickup 更新相位，若 `isHit & $24 != 0`：
  1. 先从持久槽/相关列表移除该 Pickup（等价 RemoveEnemy：槽清空/死亡移除语义，后续本帧不再参与敌人/弹碰撞与绘制）；
  2. 再按 animFrame/原类型结算奖励；奖励顺序与 S3/旧 asm 一致（先移除后结算，保证无重复奖励）；
  3. 无接触时：每 4 帧递减 `data0D`（384 帧后消失/移除），闪烁帧相位由既有 `sprite_control`/FrameCount 语义（S3）保持；无运动、无地形吸收；接触不触发冷冻/伤害路径（Frozen/≥Frozen 状态不因奖励产生伤害）。
  4. 接触判定复用 S3 的 Samus/敌碰撞结果（`isHit` 的位语义与 S3 一致）；**1 帧延迟**保持：碰撞帧 N 置位，N+1 的 Pickup 更新结算。不得在碰撞结算同帧提前发奖励。
- **奖励规则（A 级）**：
  - 导弹掉落（animFrame `$80`）：`Player.missiles` 当前值 +2；若掉落敌人的 `EnsExtra.type != 0`（Metroid 掉落，A 级 `prg7_engine.asm:10914/10936`）则 +`$1E`=30；先加再钳到当前 `max_missiles`（不改变 `max_missiles`，不环绕）。只有导弹配额已消费判定成功的 Pickup 存在（配额在 S3 死亡生成时已扣）。
  - 小能量（`$81`）：向 Player 按 AddHealth 的 BCD 加法增加 `$0050`（S1 语义 +50，即显示 +5）；经过 S4 的 `add_health_bcd` 上限/夹取。
  - 大能量（`$89`）：`+$0200`（S1 语义 +200，即显示 +20）；Metroid 大能量 `+$0300`（S1 语义 +300，即显示 +30）。上限按 Player 当前 `energy_tank_count` 的满血值（999+1000×罐数）与 BCD 夹取；超上限按 AddHealth 规则钳到满血（`Health=$99/Health+1=(count<<4)|$09` 的等价语义）。
  - 以上奖励不改变 `energy_tank_count`，不写道具历史，不发 `item_collected`。
  - 旧 `$0681` SFX 标志等价语义：产生内部音效请求（Pickup 类），但不作为 S4 契约事件；不得因此阻塞奖励。
- **配额与类型**：S4 不重复扣减/复位配额（S3 生成时已处理）；S4 仅在接触时移除并结算。Tourian 失败重试的截断 BUG-094 行为保持。

### 4.2 R4.2 PowerUp 房间生成与槽

- **房间特项输出**：`RoomState::load`/房间对象解析需暴露 type `2`（PowerUp）特项的原始语义位置（图格/坐标）；type `3`（Mellow）、`4`（电梯）、`5`（Cannon）、`6`（MotherBrain）、`7`（Zebetite）、`8`（Rinka）等不属于 S4 的特项保持现有/后续切片边界，不误当 PowerUp。`ScanForItems` 的普通 PowerUp 分派只处理 type2。
- **扫描条件**：房间载入（SetupRoom 语义）时按当前图格 `(MapPosX, MapPosY)` 查 `SpecItmsTbl`（现有 `game-data::area::items` 已有表入口）；找到记录后按低 nibble 分派：仅 `2` 走 `SpawnPowerUp`；其他类型维持 S3/既有行为或 S5 边界。`PrepareItemID` 使用当前图格坐标（非 item 表坐标，A 级：`07:EDFE`）。
- **历史跳过**：若 `ItemHistory` 已包含该道具 ID（按 `CreateItemID` 的语义等价 ID），不生成；`ItemHistory` 不改名/不暴露字节地址（ID 编码在 domain 或契约边界完成）。
- **槽分配**：两个槽按槽 0→槽 1 顺序找空槽；槽满则本次生成不产生对象（不覆盖现有槽，A 级 `SpawnPowerUp`）。空槽初始为 None；房间载入/换房时按旧 Room 清槽语义处理（S3 的 DeleteOffscreenRoomSprites 边界；PowerUp 槽的清除时机必须与旧 `GotoDeleteOffscreenRoomSprites`/`LoadRoom` 一致，Task 3 核对）。
- **生成位置**：`y = (pos & $F0) | $08`、`x = ((pos << 4) & $F0) | $08`、`hi = (PPUCTRL ^ SCROLL_DIR) & 1`（旧 A 级公式；新内核用 `world/scroll` 的当前方向与名表语义，注意这里的 `x/y` 是房间/屏幕语义坐标，按新内核既有 `Position` 约定转换；不得把 hi 计入碰撞距离）。
- **槽内容**：`type` 为 `pu_*` 类型（0..10）；位置/名表位按上式；生成不产生额外事件（契约 `item_collected` 只在拾取时）。

### 4.3 R4.3 PowerUp 更新、触碰与授予

- **更新顺序**：每个 PowerUp 槽每帧：
  1. `PageIndex=$40` 等价语义：PowerUp 绘制/投影使用独立对象槽而非玩家/敌人槽（新内核以语义字段，不写 NES PageIndex）；
  2. 若槽所在房间字节 `< $A0`（实心/不可见地形）则本槽不生成/退出可见/触碰处理（旧 `UpdateOnePowerUp` 语义：`room_byte < $A0` ⇒ 退出）；
  3. 计算 animFrame `(type & $0F) | $50` 与闪烁控制相位（FrameCount 语义；不引入渲染帧副作用）；按 `ObjDrawFrame` 的 `SpritePagePos` 可见性条件检查：新内核以当前 Scroll/视野投影计算是否在屏/页内（旧检查依赖 PageIndex/名表位），不在可见范围则跳过触碰；**具体可见性公式必须与旧规格 `pickup-powerup-slot.md`/`ObjDrawFrame` 对齐并由 Task 3 单测锚定**；
  4. 触碰判定：Samus 与道具的 `|Δy| < radiusY_samus + radiusY_powerup` 且 `|Δx| < radiusX_samus + radiusX_powerup`，**忽略 hi（名表位）差异**（2026-10-31 更正，A 级）；PowerUp 半径取对象帧数据语义（`animFrame=(type&0F)|50` 的帧半径，PowerUp 对象半径为 3/3，见旧 OAM 帧表与旧 core 测试；Task 3 需在单测固化）；Samus 半径取当前动作半径。
  5. 触碰成功后：`ItemId` 由 `GetItemXYPos`（按 MapPos/ScrollDir/Scroll 偏移与名表位修正坐标）与类型算出；**仅当类型不是光束（`LongBeam=2`、`WaveBeam=6`、`IceBeam=7`）时**追加历史（A 级：`constants_ram.asm:1250-1252`「Does not count different beams」与 `prg7_engine.asm:5558-5600` 将光束类型替换为 `$FF` 跳过 `GetItemXYPos`/`AddItemToHistory`；光束路径不调用 `AddItemToHistory`，重复判定对光束不适用；非光束历史应不含，因生成时已有 CheckForItem），光束类不追加历史；随后执行授予；最后清槽 `kind=None`、PowerUpDelayFlag 置 `$FF`（新内核等价语义：道具拾取延迟帧）、ItemsRoomMusicStatus 若非 0 置 1（语义音乐请求，不扩契约）。
- **授予（按 ItemKind）**：
  - 能力 0..=5（Bombs/HighJump/LongBeam/ScrewAttack/MorphBall/VariaSuit）：置对应 `AbilitySet` 位；不改变其它位（**gear OR 语义**）。
  - WaveBeam（6）/IceBeam（7）：先清 gear 的 `$C0` 两位（Wave/Ice 互斥）再置对应位（A 级旧 `UpdateAllPowerUps` 先清后置）；不改变其它能力位。
  - EnergyTank（8）：`energy_tank_count = min(6, count+1)`（即使已为 6 仍满血）；随后满血：`energy = 999 + 1000*count`（4 位 BCD 模型；6 罐=6999）；不改变导弹/其他能力。
  - MissileTank（9）及 type≥9：`missiles = saturating_add(5)`、`max_missiles = saturating_add(5)`（各封顶 255）；不扣当前导弹（旧 AddToMaxMissiles 同时加当前/上限），不改变能量。A 级：`prg7_engine.asm:5574-5577` `cpy #pu_ENERGYTANK; bcs MissileEnergyTank`，类型 9 与 10 均落到该分支（`MissileDoor` 正常由门开写历史产生、不应出现在 PowerUp 槽，但槽内出现 10 也走同一分支而非普通能力/能量）。
- **事件**：仅当成功追加历史（非光束道具或门开）时产生语义 `ItemCollected { total }`（光束不追加历史、不产生事件）；`total` 为追加后的历史条目数（不是字节数）；同一帧多次追加时按契约规则聚合（旧 detector 只比较前后总数，若同帧多个 `AddItemToHistory`，oracle 只发一个 `total=after//2` 的差分事件；新内核在同帧历史增加多次时必须按旧 detector 输出：只发一个 `ItemCollected`，`total=最终条目数`）。Task 6/7 校验并单测；不要在契约层输出多条事件造成差异。
- **拾取结果**：能力位变更可经既有 `player.gear` 观察；导弹/血量经既有字段观察；`player.energy_tanks` 新字段观察能量罐；`item.power_up_slots`/`item.history` 新字段观察槽/历史。

### 4.4 R4.4 道具历史编码与去重

- `ItemId` 的**语义身份**由 `(kind, map_x, map_y)` 决定。旧 `CreateItemID` 的字节编码 `b0=((MapX&7)<<5)|MapY`、`b1=((type<<2)&$FC)|(MapX>>3)` 只用于 oracle/契约投影（`item.history` 输出）；`CheckForItem` 的尾部反向遍历与正向线性 contains 结果等价（无重复/顺序语义差异）。
- 追加后 `total` = 条目数（旧 `NumberOfUniqueItems/2`）；历史为空时 `total=0`。`item.history` 契约值按收集顺序输出每件 2 字节（十六进制小写拼接，例 `"0020..."`），无分隔符；oracle 读 `$6886` 字节数并截取 `$6887` 起的字节，输出相同格式。**不能把 `$6886` 原始字节数直接当条目数**（API 语义为条目计数）。
- `SpawnDoor` 的导弹/红门开历史、`SpawnPowerUp` 历史、`CheckForItem`、`AddItemToHistory` 在新内核统一走 `ItemHistory`；S5 的 MotherBrain/Zebetite 历史预留同一 API，不在 S4 实现 Boss/Tourian 逻辑。
- **光束例外**：`LongBeam`(2)、`WaveBeam`(6)、`IceBeam`(7) 不进入 `ItemHistory`（A 级 `constants_ram.asm:1250-1252`、`prg7_engine.asm:5558-5600`）；这使 `CheckForItem` 对光束不产生去重记录（原版 quirk，S4 保真不修）。光束仍产生 gear 变化，但不发 `item_collected`。
- 历史持久性：跨房间/跨区保留（`Sim` 的进度状态），新游戏初始化清空；`CreateItemID` 坐标由拾取时的屏幕/图格语义坐标计算，必须与 oracle 一致（Task 7 编码与 Task 8 通过第一件非光束道具/红门场景验证）。

### 4.5 R4.5 玩家能量语义修正（S4 跨切片更正）

- `Health.energy` 的合法范围改为 `0..=9999`（四位 BCD），默认起始 300；`set_energy` 夹取上限 9999。S1 既有 0..999 范围内的所有行为不变（300、伤害 BCD、Varia、无敌帧等）。
- `energy_to_bcd`/`bcd_to_energy`/契约 `health_raw` 均按四位 BCD：`0x6999`↔6999；`health_raw(300)=0x0300`、`health_raw(6999)=0x6999`。`provisions.health` 边界暂保持 0..=999（既有 schema 不扩大；S4 场景不靠 health provision 写入 >999；如后续 Task 需要，另立变更并更新 schema/validator 与工具测试，不在 Task 中静默扩大）。Task 1 需同步检查 `crates/game-rules-nes/src/sim.rs`、HUD 相关 `min(999)`、`modern.rs::health_raw`、`script.rs` 旧预设兼容与 S1 测试；旧内核预设不改，更正旧规格中把 `$0106/$0107=0x99/0x69` 注成「6罐=999」的地方。
- `add_health_bcd(amount: u16)`（S4 语义入口）：按旧 `AddHealth 07:CEF9`：低/高字节各自 BCD 相加（丢弃跨字节进位），上限 `(tank_count<<4)|$0F` 对应满血 = 999+1000×tank_count；若相加后高字节 > 上限高字节（比较 BCD 高字节），则取 `(max_hi & $F9, $99)` 等价语义；否则保留相加结果；用语义值直接表达时需用 BCD 字节运算再解码，保证与旧 BCD 进位 quirk 相同（不写简单 `min(9999, energy+amount)`）。
  > 【2026-12-19 复核更正】上句“丢弃跨字节进位”有误：`AddHealth 07:CEF9` 的低字节调用 `Base10Add` 前 `clc`，返回的进位保留在 C 标志；高字节调用 `Base10Add` 前没有重新 `clc`，因此低字节进位会进入高字节低半字节（例：`0x0160 + 0x0050 = 0x0210`；`0x0995 + 0x0050 = 0x1045`，超过 0 罐上限 `0x0F` 后回落 `0x0999`）。被丢弃的是高字节向更下一字节的进位。`stage4` Task1 实现与单测按此修正；A 级证据：`refs/m1disasm/SRC/prg7_engine.asm:3282-3302`（两次 `jsr Base10Add` 之间无 `clc`）与 `refs/m1disasm/SRC/prg7_engine.asm:1049-1070`（`Base10Add` 入口 `adc $01` 使用 C）。
- `collect_energy_tank`：count 若 <6 则 +1；满血 `health.energy=999+1000*count`（等价 raw `Health=$99, Health+1=(count<<4)|$09`，即使 count 到 6 仍满血）。
- **既有规格更正**：在 `docs/spec/items-equipment.md` 与 `docs/spec/stage2-slice1-player-weapons.md` 的对应处加入 `> 【2026-12-19 更正】` 说明（不删除历史主张）：能量满血按 4 位 BCD 为 999+1000×罐数（0 罐 999、6 罐 6999）；S1 原 0..999 是未含能量罐时的边界，S4 扩为 0..=9999。`modern.rs::health_raw` 与 `player.rs` 转换、S1 相关测试同步更新（`set_energy(1500)` 不再夹到 999，改为 1500；其余 <1000 断言保持）。

### 4.6 R4.6 红/十发/蓝门门禁

- **门类型与 HP**：蓝门 1 命中；红门 5；十发导弹门 10（A 级旧规格/asm）。S2 已实现蓝门开/关/过渡；S4 实现红/十发门的 HP、弹种过滤、开门移除与历史持久；蓝门保持既有行为并通过回归。
- **弹种识别**：`WeaponSystem` 需在门命中接口提供投射物类型/爆炸帧语义（至少区分 `Missile`、`BulletExplode`、其他 Beam；以及爆炸动画 reset index 是否 `$91` 语义）。红/十发门只接受导弹或 `BulletExplode`+`ObjAnim_MissileExplode`（符号值 `$91`，Task 4 按 `ObjectAnimIndexTbl` 核实后固化）；其他弹（含普通/波/冰/长束、炸弹）命中只产生弹开音效/不扣门 HP，不得改变门 HP；命中后子弹自身按既有武器规则消失/继续（非导弹弹不得穿门，按旧碰撞弹开语义）。
- **开门**：红/十发门 HP 减到 0 进入开门动画；**完全打开的第一帧**向 `ItemHistory` 追加 `MissileDoor` 项（`Temp09=$0A`+门坐标语义；此追加产生 `item_collected` 事件，`total` 更新；蓝门不写历史），随后门对象从房间移除（`Objects.status=0`，A 级 `areas_common.asm:1500-1570`：remove door completely / cannot close again）。若房间载入时历史已含该门，则该门对象不生成（SpawnDoor 查历史跳过；S2 门列表/碰撞面需与之一致）；不得重复初始化 HP 为关闭状态。
- **蓝门重关 vs 红/十发门**：只有蓝门（DoorType 1/3）走 `$50` 重关延迟：开门后延迟值 80，每 2 帧减 1（80×2 帧）后回到关闭；S2 既有蓝门行为不回归。红/十发门开启后**不会重关**，也无需再次命中/重复写历史；不得把 `$50` 重关延迟套用到红/十发门。
- **开门后的通过性**：红/十发门移除后，门位置/相邻房间切换按 S2 门入口/滚动/切房机制可通行；碰撞面/门对象不得残留阻挡。
- **能力门禁回归**：螺丝攻击只杀敌不破可炸砖；波束/冰/长束撞固实瓦继续移动；长束弹不超时；高跳重力（18 vs 24）；Varia 半伤；冰束冻结；变形球半径；这些在 S4 中不改变，受影响处补回归测试（若实现门/道具改动触及 weapon/player 边界）。

### 4.7 R4.7 雕像、桥与 Boss 进度

- **持久状态**：`ProgressState` 的 Kraid/Ridley 状态字节只有在「对应 Boss 被击杀」或「雕像升起完成」时改变；新游戏清零；密码导入/导出（S5）不实现，但 S4 的 `ProgressState` 应能被 S5 直接写入。
- **Boss 击杀结算**：`EnemyCompleteDeath` 的小 Boss 分支（`prev_status` 含 miniboss 位）S3 已有导弹 +75 和清槽；S4 扩展为：
  1. 写入对应区域雕像状态：Kraid 区域（area=2）→ Kraid 状态=1；Ridley 区域（area=4）→ Ridley 状态=2（原版 LDD75 `lsr` 后按区域索引：Kraid 1、Ridley 2，A 级）；
  2. 设置 MiniBossKillDelayFlag 语义：area 低 4 位（Kraid=2、Ridley=4），供 S5/后续 240 帧暂停流程；S4 可保存语义字段但不实现暂停时停；
  3. 执行既有的 `AddToMaxMissiles(75)`（S3 已实现，核对裁剪/顺序）；不转 Pickup/不产生掉落；
  4. 区域非 Tourian 分支清槽；Tourian 边界保持 S3（小 Boss 不应出现 in Tourian；若出现，保留旧路径/边界）。
  - 在 S4 中，Boss 实体 AI 仍走 S3 的 S5 fail-loud 边界，所以该结算只能由**单元/集成构造的小 Boss 死亡**触发或 S5 接续；T2 场景暂不覆盖。
- **已击败 Boss 重生门**：房间载入 type1 敌人记录中，若为 Boss 类且对应 `ProgressState` 非 0（已击败，无论是否升起），跳过该记录、不创建 Boss 槽；仅正常加载存活 Boss 时置 `kraid_ridley_present=true`（S3 字段语义保留）。不得因已击败而把普通敌人误跳过（仅 Boss 类/区域映射）。
- **雕像房间载入**：房间流 type6（Statue 记录）在 `RoomState`/Sim 中暴露存在；载入时：`hi=(PPUCTRL^SCROLL_DIR)&1` 语义名表位；按持久状态 bit7 决定初始抬升 Y（Kraid 已抬=0x50 未抬=0x60；Ridley 已抬=0x30 未抬=0x40 的语义坐标），清 `bridge_spawned=false`，房间内雕像活动状态重新激活（原版 status=1 语义：房内有雕像条目）。每个房间载入/切房按旧 LoadStatues 执行；S4 只需处理有雕像的房间（Room2B 等），其它房间不创建雕像槽。
- **每帧更新（UpdateAllStatues 语义，A 级）**：当房间有雕像时，依次：
  1. 初始 `status`（房内本地过渡状态）按 1/2/3 的旧语义推进（画未抬/抬起的背景瓦语义并通过 `TileBlast`/瓦面效果反映；新内核无实际 PPU，桥/背景瓦需通过房间破坏瓦/碰撞面/进度字段语义体现，具体可观察面按 Task 5 设计；至少 `bridge_spawned` 与可通行瓦面必须正确）；
  2. 对 Kraid/Ridley 分别执行 `StartRaising` → `Raise` → 动画帧/闪烁语义（闪烁只影响绘制，不影响碰撞/计时）；
  3. `StartRaising`：仅当对应 Boss 状态非 0/未抬、本像已准备好（RaiseState 初值 1 语义）、且 `is_hit` 非 0 时：Y 减 1 并置雕像升起音效语义请求；**所有出口清 `is_hit`**；
  4. `Raise`：每帧将 Y 向上推 1（直到 Y&0x0F==0 的 16 像素边界/旧高度规则）；到达边界时置 `raised` 位（状态 bit7 语义：Kraid/Ridley 对应状态变为 `$81`/`$82` 等价语义）并重绘抬起瓦；
  5. **桥门**：当 `bridge_spawned` 为 false、`door_entry_status==0`、且双雕像状态均 `raised`（两者 bit7 与非 0；旧 AND 语义）时，置 `bridge_spawned=true`（旧 `$54=$80` 语义）并生成/启用桥的 8 块瓦/碰撞面（旧生成 8 个 TileBlast：routine=3、delay=y×2（y=8..1）、type=4、位置由 `hi`/坐标决定；新内核语义化桥瓦列表/可通行面，需在 Task 5 验证 8 块数量、位置与出现时序）。
- **命中登记**：玩家投射物命中门后若未命中门/未消耗，则按房间门/雕像语义判定是否命中雕像（旧 `SamusProjectileHitDoorOrStatue` 在门不命中时按门/房间指针选择雕像），命中的投射物按既有武器碰撞规则处理（弹消失/穿透按旧）；登记 `is_hit` 计数（+1，无上限 quirk 保留），下一帧 `StartRaising` 消费并清零。S4 只在有雕像的房间启用。
- **状态读点**：Boss 房重生门读两状态；雕像抬起/桥读状态；S5 密码读写这两状态。`progress` 的契约投影（若增加）在 S5 与 Boss T1 一起验证；S4 通过单元/集成语义断言（状态值、桥/瓦面、跳过 Boss）验证。
- **边界/差异登记**：旧 `statue-bridge-chain.md` §8 的 C1（桥可见形态未实测）与 C2（连打多帧 is_hit quirk）保持为假设/待验证；S4 按旧 asm 语义实现并单测，不宣称像素级桥形态已实证。

### 4.8 R4.8 S3 既有行为保持

- 既有 29 个契约场景（其中 4 个 id 为 `s3-*`；S3 的 2 条已知时序偏差继续按 S3 登记，不因 S4 改变）的既有结果不变；S4 不得用逐帧强一致要求去改 S3 行为。
- S3 的 Pickup 槽生成不加奖励；S4 加奖励后既有 29 个契约场景（含 S3 场景）如出现差异，先按 §4 定位层（是否误触发接触奖励），不得调阈值掩盖。
- 既有事件 `enemy_killed`、`player_damaged` 等语义不变；`item_collected` 仅由历史追加触发。

## 5. 契约扩展（S4）

### 5.1 新字段（`since: "s4"`）

| 字段 | 规则/类型 | oracle 投影 | modern 投影 |
|---|---|---|---|
| `player.energy_tanks` | `ram_u8` int | `$6877` 原始值 | `Sim` Player 的能量罐数（0..=6 对应原值） |
| `item.power_up_slots` | `derived` str | 读 `$0748-$0757` 两槽各 4 字节 `[type,y,x,hi]`，按 `encode_slot_rows`：`t,y,x,hi\|t,y,x,hi`（type 空槽=`255`） | `Sim` 两槽同一语义（空=255）按相同格式 |
| `item.history` | `derived` str | 读 `$6886` 字节数 N，取 `$6887..$6887+N` 原始字节，按小写十六进制拼接（每字节两位） | `Sim` 的 `ItemHistory` 按同一 ID 编码转换为字节后小写十六进制拼接（顺序一致） |

- 字段 `evidence` 引用既有规格/旧常量；`observation_map.json` 的 `since` 写 `s4`；observation_map 校验要求 `status="verified"`（当前以既有规格/旧常量证据登记，T2 场景证据在 Task 8 回填 finding）；`derived` 的 `addresses` 必须升序不重叠：`item.power_up_slots` 用 `0x0748-0x0757`；`item.history` 用 `0x6886-0x6986`（含 `$6886` 计数与 `$6887-$6986` 的 256B 历史区；oracle 规则函数按计数截取；旧规格注释 `$68FC` 与 `ds $100`/下一条 `$6987` 矛盾，按 256B 区）。`item.power_up_slots` 的空槽值：初始/清槽按旧 `$FF`（255）投影；`item.history` 为空串时长度 0。
- modern 字段支持列表、`ModernObserver::state_json`、`modern.rs` 的 `supported_field`/`apply_provisions` 同步；`contract.rs` 的 `OBSERVED_FIELDS` 更新为 35（32+3）并保持排序/测试同步；S1 `provisions` 行为不变（不能因新字段改变既有 29 场景）。
- `item.history` 的现代 ID 编码遵循 `ItemId` 语义；若编译期/运行时不能表示某历史坐标，fail-loud 而非静默省略（Task 7 单测）。
- **不新增** `progress.*` 契约字段（S5 与 Boss/T1 场景一起加，避免 S4 无可自然观测场景的字段）；`item_collected` 事件已存在于 15 事件表，modern 的 `supported_event`/`events_json` 在 S4 打开支持（数据 `{total:int}`，按历史条目总数增量检测；同帧多次追加按旧 detector 只发一个最终 total 事件，顺序遵循 EVENT_ORDER 的 `item_collected` 位置）。legacy 事件保持不动。

### 5.2 工具/验证

- `tools/contract/oracle_adapter.py` 注册 `item.power_up_slots`/`item.history` 的 derived 求值与 `EVAL` 分支；`item.history` 读取 `$6886` 与 `$6887...`，`$6886` 计数超过 256 或地址越界时明确报错（不静默截断）；`_format_slot_rows` 继续复用。
- `tools/contract/schema.py` 无需新增 provision 名称（S4 T2 方案不依赖新 provision）；`run.py check` 通过。
- 契约测试覆盖新字段/事件的现代与 oracle 编码一致性、空值、非空历史/槽、越界/畸形历史报错（工具侧单测）。

## 6. T2 场景与验收边界

### 6.1 T2 场景与缺口登记

S4 T2 场景以**自然输入路线**为优先（不新增 provision 来绕过逻辑；S2/S3 既有 provisions 规则不变）：

| id | 输入来源 | 覆盖 | 观察 |
|---|---|---|---|
| `s4-item-pickup` | 自然 `scenario_case`（`cases/s4-item-pickup.txt`，源自 `case-morphball-probe` 的自然路线，截到 f2028；不改用 T1 any% movie slice——旧 T1 trace/inputlog 不一致已在 findings §2.1 记录；无 provisions/fixtures） | 房间特项扫描、槽生成、PowerUp 触碰/授予/清槽、非光束历史追加、`item_collected`、能力 gear 变化 | `flow.mode`、`player.gear`、`player.missiles`、`player.max_missiles`、`player.energy_tanks`、`item.power_up_slots`、`item.history`、`item_collected`、`world.area`/`room`；实际观察含 health/position/action/map/scroll 调试字段 |
| `s4-red-door` | **T2 缺口（未伪造）**：无自然红/十发门输入路线；`cases/` 无自然病例，旧 T1 trace 无道具/门历史且 inputlog/provenance 不一致，movie 扫描亦无证据；不使用 provisions/fixtures。规则由 Task4 单元/集成测试覆盖，S5 配 T1/T2 全片补齐 | 导弹命中红门、HP/开门移除、写门历史一次、`item_collected`、穿门/房切换；非导弹/不重关在单测覆盖（S4 已验证单测/集成，非 T2） | 预期字段 `player.missiles`、`item.history`、`item_collected`、`world.room`/`door_entry_status`、`flow.mode` 等（缺口登记） |
| `s4-drop-pickup` | 自然短路线 `cases/s4-drop-pickup.txt`（基于 `s3-enemy-death-drop`，1232..1236 跳跃射击击杀 Crawler，1300..1319 右移触碰；frames 1..1320，无 provisions/fixtures） | Pickup 接触奖励（此路线为 +$0050 小能量 +50 语义，槽移除、不重复、不发事件/不写历史；max_missiles 不变）；导弹/大能量奖励由 Task2 单测覆盖 | `player.health`（768→848，即 $0300→$0350）、`player.missiles`/`max_missiles`（保持 0 不变）、`enemy.slots`（slot1 移除）、`item.history`（空）、`item.power_up_slots` |

- 能量罐/导弹罐/十发门/蓝门重关延迟/红门移除、Boss 结算/雕像/桥/重生门：S4 以 `game-rules-nes` 单元/集成测试覆盖（规则密集、无自然 T2 路线或需要 S5 Boss）；**T2 满路径缺口登记为 S4 已知边界，由 S5 的 Boss/T1 场景补齐**（S5 需在 T2/T1 中覆盖 Boss 击杀→雕像→桥→Tourian 门链）。不得把单元测试覆盖写成 T2 通过。
- 若 `s4-item-pickup`/`s4-red-door` 的 movie slice 在实现后出现时序/动画级已知偏差，按 S3 口径登记（`since`/描述/原因/是否阻断），以新验收范式（通关 TAS + 人工看录像）为最终判据，不追逐帧强一致；但功能性差异（道具未授予、历史/事件缺失、门未开/误扣血）必须修复，不得登记为了时序偏差。
- 现有 T1 `t1-any-6725m`（T1 整片）的结局/道具/Killing 覆盖继续保留；S4 新内核尚未实现 Boss/结局，因此 S4 不要求 T1 现代内核全通过；S4 只需既有 S3 T2 与新增 S4 T2 通过（以及 run.py check 全场景 schema/映射通过）。T1 的现代内核通过仍属后续 S5 任务。

### 6.2 验收缺口显式声明

- Progress/statue/bridge 无 S4 T2 自然路径（Boss AI S5 未实现）：S4 提供单元/集成测试与契约字段不扩展的边界；S5 必须补 T2/T1 覆盖。
- `s4-red-door` 登记为 T2 缺口（无自然输入路线；不伪造、不用 provisions/fixtures）；红/十发/蓝门规则由 Task4 单元/集成测试覆盖，S5 以 T1/T2 全片补齐。
- 能量罐/导弹罐拾取、十发门、蓝门重关延迟、红/十发门移除、雕像/桥/Boss 结算与重生门的完整 T2 路径为 S4 已知 T2 缺口，由 Task1–6 单元/集成测试覆盖，S5 补 T2/T1；不得把单测写成 T2 pass。
- 拾取后 `WaitTimer` 240 帧冻结归 S5 时序边界（s4-item-pickup 截到拾取帧 f2028 只验证事件/授予）；`s4-drop-pickup` 使用 f1237 击杀使 oracle/modern 掉落类型一致，不宣称已修 S3 RNG 相位偏差。
- 上述缺口在 `docs/findings/stage4-slice4-items-progress.md` 与 legacy retirement ledger 中如实登记，不宣称 S4 已覆盖全部行为空间。

## 7. 旧核心差异与边界（不复制旧代码）

- 旧 core 的 `pickup/spawn.rs`、`world/statue.rs`、门实现作为语义参考；新内核按本规格/证据重写，不调用旧 crate。
- 旧 core 中已知错误/修复（如 2026-10-31 PowerUp 触碰按屏距忽略 hi、AddToMaxMissiles 旧写错地址、Drop 1/16 等）作为回归用例（正例）；S4 新内核必须采用正确语义，不得照抄历史错误。
- 旧 core 的 `EnergyTankCount` 写入视为 `$6877`；S4 新内核的语义能量扩展已在上文注明。
- 新内核 S3 已存在 `EnemyCompleteDeath` 的 +75 导弹分支，但没有写雕像状态/延时旗；S4 扩展该分支（不得重复 +75）。S3 `EnemyCompleteDeath` 当前在 Tourian 小 Boss 分支的截断 BUG-094 行为保持，不在 S4 修。
- 旧核心 `UpdateAllPowerUps` 的 type≥9 分支已按 asm 明确：type 9/10 均走导弹罐 +5（当前/上限）；PowerUp 槽正常不出现 10（MissileDoor 由门开历史产生），但实现不得把 10 误当普通能力/能量。
- 旧核心无「状态对象」架构；新内核的 Progress/History/Player 扩展必须用显式参数传递，不引入全局 mem/静态可变状态。
- 本节旧核心行号以冻结版本 `f922c960` 为快照依据；相关行为证据锚在 `docs/spec/statue-bridge-chain.md`、`docs/spec/items-equipment.md`、`docs/spec/drops-and-pickups.md` 与 §8 所列证据锚，跨版本引用时以对应文件/符号为准。

## 8. 证据锚（每条规则对应）

- `07:DCF5` EnemyCompleteDeath、`07:DD75` LDD75、`07:DD97` AddToMaxMissiles、`07:F483` UpdateEnemy_Pickup：`refs/m1disasm/SRC/prg7_engine.asm:5939/6044/6075/...`；详见 `docs/spec/drops-and-pickups.md` 与 `docs/spec/items-equipment.md`。
- `07:ED98` ScanForItems、`07:EDFE` SpawnPowerUp、`07:DB37` UpdateAllPowerUps、`07:DC1C` GetItemXYPos、`07:DC54` AddItemToHistory、`07:DC67` CreateItemID、`07:EE4A` CheckForItem：`pickup-powerup-slot.md`、`items-equipment.md`；`AreObjectsTouching` 屏距修正在 `crates/game-core/src/pickup/spawn.rs` 2026-10-31 注释 + 旧 `pool` 测试；PowerUp 帧半径/对象帧表见 `docs/spec/rendering-chain.md`/OAM 帧表（Task 3 固化）。
- 门：`docs/spec/items-equipment.md` §门、`docs/spec/doors-elevators.md`、`crates/game-core/src/weapon/projectile.rs` 与 `world/` 门实现；门重关延迟/`$50`/`$C0` 清除在规格内。
- 雕像/桥：`docs/spec/statue-bridge-chain.md`（A 级写/读点表、LDD75 22 字节复现命令、桥门 `07:DADA`、LoadStatues `07:EC2F`）；`docs/spec/game-progress.md`；旧 `crates/game-core/src/world/statue.rs` 头注。
- 能量语义：`crates/game-core/src/samus/health_change.rs:116-140` AddHealth；`crates/game-core/src/pickup/spawn.rs:309-323` collect_energy_tank；`refs/m1disasm/SRC/prg7_engine.asm` `MissileEnergyTank 07:DBF7`/AddHealth `07:CEF9`；S1 `crates/game-rules-nes/src/player.rs:1389-1416` 转换器；日期更正见 §2/§4.5。
- 契约现状：`data/contract/observation_map.json` 35 字段/15 事件/31 场景；`tools/contract/oracle_adapter.py` `detect_item_collected` 与 derived 分支；`crates/game-shell/game-shell-pc/src/contract.rs` `EVENT_ORDER`/`OBSERVED_FIELDS`；`modern.rs` `supported_event`/`events_json`/`state_json`。
- 新内核接入：`crates/game-rules-nes/src/sim.rs` 相位（S4 空操作边界）、`room.rs` 特项/雕像解析缺口、`door.rs` 红/十米门边界的既有注释与测试、`enemies/common.rs::complete_enemy_death` 的 +75 分支。

## 9. 工作包（实施计划 Task 映射）

| 工作包 | 内容 | 完成判据 |
|---|---|---|
| WP4.1 | Domain 类型、ItemHistory/ProgressState/PowerUpSlot、Player 能量范围修正、公共 API 与单测 | `cargo test` 新单测绿；S1 <1000 行为不变；S4 规格更正文档同步 |
| WP4.2 | 掉落接触奖励结算（enemies common/sim 接入、奖励/移除/1 帧延迟、事件边界） | 掉落奖励单测（导弹/能量/metroid/上限/无重复）；S3 场景不回归 |
| WP4.3 | Room 特项/雕像暴露 + PowerUp 生成/更新/触碰/授予/历史 | PowerUp 单测矩阵；能量罐/导弹罐/能力/互斥光束/槽满/历史跳过 |
| WP4.4 | 门系统红/十发/蓝门 + WeaponSystem 弹种接口 + 历史写 | 门 HP/弹种过滤/开门/重关/历史持久单测；既有蓝门 T2 不回归 |
| WP4.5 | 进度/雕像/桥/Boss 重生门/小 Boss 结算 | 状态机/桥/重生门/结算单测；S5 边界保持 fail-loud |
| WP4.6 | 契约字段/事件/工具/oracle 映射与 validator | `run.py check` 通过；契约工具单测；modern/oracle 编码一致 |
| WP4.7 | S4 T2 场景、findings、缺口、ledger；出口复核与收口 | 场景判定记录；verifier pass；`gates all` 读数入档 |

## 10. 待验证项与假设

1. **PowerUp 对象帧半径**：§4.3 的半径 3/3 已在 Task 3 核对并由 `crates/game-rules-nes/src/pickup.rs` 的 `are_objects_touching`/`power_up_visible`（`RADIUS_X=3`）单测固化；旧 core `AreObjectsTouching` 屏距修正锚点见 §8，对象帧表语义沿用旧规格证据。
2. **PowerUp 可见性/`SpritePagePos` 条件**：新内核无图像管线，Task 3 已将旧 `ObjDrawFrame` 可见性条件等价映射到 Scroll/屏幕位置语义（`power_up_visible`，含异页/上下边界单测）；非仅用「在屏」近似，见 `crates/game-rules-nes/src/pickup.rs` 与 findings §7。
3. **`item.history` 契约格式/空值**：S4 规定小写十六进制字节串；Task 7 需与 oracle 读法一致并覆盖空串、重复历史、门历史、`item_collected` 同帧多次追加（oracle 只发一个 total）；Task 8 场景覆盖自然路线。
4. **S4 T2 自然路线（Task 8 实测结论）**：`s4-item-pickup` 用 `case-morphball-probe` 自然路线（f2028 首次非光束 Maru Mari 拾取，pass match）；`s4-drop-pickup` 用短自然路线（f1237 掉落、f1311 触碰，pass match）；`s4-red-door` 无自然输入（旧 T1 trace/movie 证据不成立），登记为 T2 缺口，不放伪造 case、不用 provisions/fixtures。进一步：跨页横向查撞修复见 findings §3（S1/S2 投影缺口），拾取后 240 帧 WaitTimer 冻结归 S5。
5. **桥可见形态/连打 quirk**：沿用 `statue-bridge-chain.md` §8 C1/C2，未实测，S4 不宣称像素级桥已实证。
6. **能量语义上限扩展对既有现代 shell/脚本预设的影响**：旧 `script.rs` 预设（如 missile-start）保留 raw 旧值以便旧内核对照；S4 新内核路径的 `health_raw` 改为四位 BCD，需 Task 1 检查所有调用点与既有契约场景（<1000 值不变）并更新相应测试；旧内核 legacy 轨不改。
7. **进度契约字段**：S4 不新增 `progress.*` 字段，S5 与 Boss/T1 场景一并添加；若实施中发现需要提前观察，必须补 oracle 映射与场景，不能只加 modern 侧。
8. **验收范式约束**：S4 不做逐帧强一致/硬件拟合；T2 只冻结窗口与已知偏差登记；L4 为 smoke；最终判据仍是通关 TAS + 人看录像（S5 全流程）。
9. **显示单位说明**：S1 语义能量是显示值的 ×10（300=显示 30.0，6999=显示 699.9；`AddHealth` 低字节低 nibble 为小数位，死亡判定看 `Health&$F0`）；规格与测试断言均用 S1 语义单位，不把 6999 写成「6999 点」。S4 不把 `provisions.health` 上限扩到 >999。
10. **S4 延时旗/音乐状态边界**：PowerUpDelayFlag 在 Sim 的 PowerUps 相位后按旧 GameEngine 清除（同 tick），其 240 帧 WaitTimer 暂停不纳入 S4（T2 如遇拾取停顿按已知时序偏差/冻结窗处理，S5 统一）；MiniBossKillDelayFlag 仅保留语义字段（Kraid=2/Ridley=4）供 S5 消费，不实现 240 帧暂停；ItemRoomMusicStatus 仅记录语义并在初始 RoomFadeIn 完成清 0，音频/房间过渡音乐切换留 S6。
