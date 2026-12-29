# 阶段 1 规格：现代内核第一竖切（开机/标题/开始 → 第一房间移动/跳跃/射击 → 中性场景/保真呈现）

> 【2026-12-29 命名】本规格的 NES 保真规则内核 crate 于 2026-12-29 由 `game-rules-nes` 改名为 `game-core`（用户 m39058 裁定）；旧核心已退役，历史路径记为 `legacy-core`。


> 状态：通过（2026-12-17；阶段 1 实现与验收锚见 §10 与 `docs/findings/stage1-vertical-slice.md`）。
> 上位：[现代化等价重写宪章](../design/modern-rewrite-charter.md) §3（目标架构与结构硬规则）、§4（阶段 1）。
> 配套：[现代化等价重写开发规划（阶段 0–4）](../design/modern-rewrite-development-plan.md) §4 阶段 1；
> 表现层契约：[表现层契约测试台规格](presentation-contract.md)。

## 1. 范围与出口

阶段 1 只做一条竖切：**开机 → 标题 → 开始 → 第一房间玩家的移动 / 跳跃 / 射击**，由新的语义内核（`game-domain` + `game-core` + `game-render`）产生中性场景，交给保真呈现后端（`game-render-nes`）光栅化；旧 `legacy-core` 保持冻结，不作实现基础，只作交叉对照与回归网。

竖切以契约测试台的显式路径运行：`game-shell-pc --kernel modern`（缺省仍是旧内核，阶段 2 出口才切换默认路径）。阶段 1 的表现层判据是契约 T2 场景（`s1-*`）全等；画面以检查点截图诊断与既有 L4 smoke 不回退为准（宪章 §2.4：像素对拍是诊断，不是验收门）。

**不在阶段 1 范围**（登记为后续切片，不偷偷实现）：

- 滚屏 / 相机 / 房间切换 / 门 / 电梯 / 房间加载任务（`RoomNumber` 只是加载游标，属 S2）；
- 敌人、敌弹、道具、掉落、伤害与无敌、死亡与重生（S1/S3/S4）；
- 下蹲、变球、瞄准、穿门、电梯等其余玩家动作（S1 后续）；
- 密码 / Continue / Intro 重放循环 / 结局（S5）；
- 音频（S6）；存档 / UI / 地图 / 现代化特性（阶段 3）；
- 弹体飞行与命中（阶段 1 只做开火触发与 `player_shot` 事件，见 §4.4）。

## 2. 架构与 crate 边界

| crate | 阶段 1 职责 | 依赖 |
|---|---|---|
| `game-domain` | 语义值对象：输入、模式、玩家状态、位置/生命、事件、房间格 | 无 |
| `game-core`（新） | 确定性模拟：标题流程、开始、玩家移动/跳跃/射击、静态房间碰撞 | `game-domain`、`game-data` |
| `game-render`（新） | 中立场景模型与 `Renderer` trait | `game-domain` |
| `game-render-nes` | 实现保真 `Renderer`（256×240 RGB 光栅） | `game-render`、`game-data` |
| `game-shell-pc` | 组装、输入调度、`--kernel modern`、契约观测导出 | `game-platform`、`game-core`、`game-render`、`game-render-nes`、`game-data` |
| 旧 `legacy-core` | 冻结参考实现与回归网；不参与新路径 | 原依赖不变 |

`game-domain` 与 `game-core` 里不出现：NES 内存地址、寄存器、bank、零页、PPU/APU 概念、屏幕坐标（世界坐标由领域/模拟定义，屏幕投影在呈现层）。`game-data` 读取内容（房间/瓦片/图形/调色板）在新内核里由 `game-core` 调用（只读、零 I/O），呈现后端从 `game-data` 取图形与调色板。

### 2.1 结构硬规则

按宪章 §3.4 落地：

- 新增 `gates/architecture_boundary.py`，注册进 `gates/cli.py`（单独 gate commit）；
- 扫描面：`crates/game-domain/src`、`crates/game-core/src`、`crates/game-render/src` 零命中硬检；存量迁移目录（`game-platform/src`、`game-shell/*/src`、`game-data/src`）按 `data/status/architecture_boundary_legacy_baseline.json`（2026-12-16 快照）逐条指纹只减不增；白名单 `data/status/architecture_boundary_allowlist.json`；
- 禁用标识符、禁用十六进制地址区间、豁免面按宪章 §3.4 原文；源码测试模块同样扫描（注释与字符串不参与）；
- `dependency-direction` 同批更新：`DEP_KNOWN_PACKAGES` 增 `game-core` / `game-render`；`DEP_FORBIDDEN` 删除与宪章冲突的 `game-render-nes → game-data` 项；修复 `_cargo_manifest_edges`，能读 `[dependencies.<crate>]` 子表（现漏读 `crates/game-render-nes/Cargo.toml`）；未登记 crate 仍阻断；
- 新 crate 与 shell 新代码（`game-domain`/`game-core`/`game-render`、`game-shell-pc/src/modern.rs` 等）不得出现宪章 §3.4 的禁用地址区间字面量（如物理常量 `0xFC00` 或契约投影的 `0x0300`）；物理/契约常量一律用十进制或具名语义常量（如跳跃初速 `-1024`、能量 300 → 契约 768 由语义转换函数计算），白名单初始为空且本阶段不新增条目；
- `crates/game-domain/src/world.rs` 的 `0xFFFF` 在门禁引入同批改为 `u16::MAX`，不靠白名单跳过。

## 3. 领域模型（`game-domain` 新增）

阶段 1 新数据只放在语义值对象里（示例签名，命名以实现为准；不得出现 `$` 地址、`u8` 缓冲镜像语义）：

```rust
pub struct InputFrame { pub held: Buttons }
pub struct Buttons { pub left: bool, pub right: bool, pub up: bool, pub down: bool,
                     pub jump: bool, pub shoot: bool, pub start: bool, pub select: bool }

pub enum Mode { Title, Game, Ending }

pub enum PlayerAction { Standing, Running, Jumping }
pub enum Facing { Left, Right }
pub struct Position { pub x: i32, pub y: i32 }         // 房间世界像素坐标
pub struct Health { pub energy: u16 }                   // 语义能量值（起始 300）

pub enum GameEvent {
    GameModeChanged { mode: Mode },
    PlayerJumped,                                       // 对应契约 player_jumped
    PlayerShot,                                         // 对应契约 player_shot
}

pub struct TileRef { pub tile: u16, pub palette: u8 }   // 不透明内容 tile id + 调色板组
pub struct RoomCell { pub tile: TileRef, pub passable: bool }
pub struct RoomLayout { pub columns: u16, pub rows: u16, pub cells: Vec<RoomCell> }
```

- `Position` 为世界像素；第一阶段无滚动，契约 `player.position_x/y` 的屏幕坐标由适配器直接投影（滚动时再减相机，S2）。
- `Health` 存储语义能量（如 300）；契约 `player.health` 是 BCD 两字节小端值（`300 → 0x0300 → 768`），BCD 编码是**保真适配器**的职责，不进领域规则。
- `RoomLayout` 是内容无关的语义房间格：32×30 个 8×8 瓦片；`tile` 是内容 tile id，`palette` 是调色板组；`passable` 由内容转换时按原版碰撞规则（tile id `< 0xA0` 为阻挡）一次算出，模拟只读语义结果。
- 输入为设备无关的持握状态；按键沿（按下/松开）由模拟内核与上一 tick 比较得出；规则不读平台按键或地址位。

## 4. 模拟内核语义（`game-core`）

### 4.1 tick 与帧对齐

- 固定 60Hz tick；输入在每个 tick 开始采样；tick N 完成后的状态对应契约帧 N。
- 一次 `step(&InputFrame) -> Vec<GameEvent>` 产出该 tick 的事件（按 §4.5 的固定顺序）。
- 无墙钟、无 I/O、无随机、无平台依赖；内容（房间格、起始位置等）在 `Sim::new` 时由 `game-data` 只读加载。

### 4.2 开机 / 标题 / 开始流程

语义状态机（`flow.mode` 投影为 `title` → `game`；`ending` 不在阶段 1 出现）。标题序列按原版 60Hz 时间线（`boot-title-start` oracle 实测：标题相位 f1–7=255、f8–14=0、f15–17=1、f18–19=2、f20–226=3、f227–309=4、f310–311=27、f312–350=22、f351 mode=game；`cases/case-001-game-start-samus-interaction.txt` press start 310/350）：

| 语义阶段 | 时长（tick） | 行为 |
|---|---|---|
| `PowerOn` | 7 | 启动，无标题相位（mode=title） |
| `IntroInit` | 7 | 标题初始化阶段 |
| `IntroBackground` | 3 | 背景引入 |
| `IntroFadeDelay` | 2 | 淡入延迟 |
| `IntroFade` | 207 | 淡入/标题入场 |
| `TitleReady` | 等待 START | 标题主画面（可按下开始；无超时） |
| `StartTransition` | 2 | START 沿离开标题主画面后的过渡 |
| `StartMenu` | 等待 START | 开始/继续选择画面（阶段 1 只认 START = 开始新游戏） |
| `GameEntering` | 10 | 进入游戏：切换 tick T（case-001 下 351）发 `game_mode_changed` 后，T+1..T+10 为过渡 tick，T+11（362）玩家初始化完成就绪 |

- START 沿在 `IntroInit`/`IntroBackground`/`IntroFadeDelay`/`IntroFade`/`TitleReady` 任一阶段（即原版 `TitleRoutine < 0x15` 且非 `PowerOn`；`PowerOn` 是启动 255（0xFF）未就绪态，不响应 START，其 7 tick 不可跳过）→ **同一 tick** 进入 `StartTransition`（跳过剩余标题序列，与原版快捷开始一致）；
- `StartMenu` 中 START 沿（选择在新游戏）→ 下一 tick `mode=Game`，发出 `game_mode_changed { mode: game }` 事件并开始 `GameEntering`；切换 tick 记为 T（case-001 下 T=351），T+1..T+10 为 10 个过渡 tick，T+11（362）就绪；
- `GameEntering` 完成后玩家就绪：起始房间 Brinstar 9，位置 `(128, 176)`，能量 `300`（契约投影 `player.health=768`）；初始化前（mode 已为 `game` 的 T+1..T+10，health=0/位置 0,0）`flow.mode=game`，`player.health`/位置为领域定义的过渡值（契约场景的检查点避开这些过渡 tick）；就绪后进入 440 tick 开场淡入/控制锁（旧 `SamusIntro` `Timer3=0x2C`×10：就绪帧 362..801 忽略方向/跳跃/射击输入，802 起响应；oracle 探针 f800/f801 的 right 被吞、f805 首帧位移），期间玩家 `physics_active=false`（不因重力改变位置）；
- 阶段 1 不实现 Continue/密码/Intro 重放/结局；标题画面相位的时间线常量是保真规则（频次语义），证据指向 `analysis/contract/boot-title-start/oracle.jsonl` 与旧 `title/mod.rs`（`title_tick_head` / `menu_choose`）。

### 4.3 玩家移动 / 跳跃（第一房间）

状态（阶段 1 子集）：`Standing`（status 0）、`Running`（status 1）、`Jumping`（status 2）。位置为世界像素；垂直/水平速度用 1/256 像素固定点（等价于旧 Q8.8 语义）；亚像素进位保留；以下为必须满足的语义规则：

- **水平加速**：地面 `Running` 时每 tick 加速度 `±0x30/256` 像素/tick²（右 `+0x30`、左 `-0x30`）；水平速度幅值上限 `0x180/256 = 1.5` 像素/tick（由 `max_speed_source = 0x18` 决定：`limit = 16 × max_speed_source / 256`）；
- **水平积分**：速度积分到 16 位 Q8.8；超过上限钳到 `±limit`；`subpixel_x += speed_fraction` 进位加到像素位移；`x += disp`；
- **停下 / 转身**：地面 `Running` 无方向输入 → 立即回到 `Standing` 并清水平速度与加速度；按反方向 → 加速度反向（减速/反向）；`Standing` 无方向输入保持静止（速度清零）；
- **跳跃入口**：`Standing` + 跳跃沿 → **同一 tick** 置 `Jumping` 并发 `player_jumped` 事件（契约 data `player_status: 2`）；但 `set_samus_jump` 在 tick 末尾 JumpEngine 才写入垂直速度 `-4.0`（`-1024/256`）、重力 `0x18/256` 与 `jump_displacement=0`，所以事件 tick **无垂直位移**，首位移在下一 tick（oracle：900 事件 y=176、901 y=172）；`Running` 地面 + 跳跃沿 → 状态保持 `Running`（旧版跑跳不产生 `player_jumped`），同样获得 `-4.0` 垂直速度与 `0x18` 重力；落地后回到 `Running`（方向仍按下）或 `Standing`（无方向）；
- **垂直积分**：`speed_y += accel_y`（重力 `+0x18/256`）；速度整数部分钳位 `[-6, +5]`（负向幅值 ≥6 钳到 `-6`，正向 ≥5 钳到 `+5`，同时清小数）；`subpixel_y += speed_fraction` 进位加入像素位移；`y += disp`；
- **重力激活（旧 `vert_accelerate` 语义）**：`accel_y != 0` 直接跳过；否则 `horz_speed_max=0x18`；若下方碰撞点未受阻（含未对齐 8px 门的视作未受阻）→ 置 `accel_y=0x1A`（26/256）；受阻则保持 `accel_y=0`；落地时 `accel_y=0`；
- **空中水平控制**：`Jumping` 空中每 tick 读方向输入直接置水平速度 `+1/0/-1` 像素/tick（原版 `samus_jump_check_horz_movement`；跑跳保留 `±0x30` 加速与 `0x12` 上限）；水平速度/位移按空中上限 `0x120/256 = 1.125` 像素/tick 积分；落地判据 `accel_y==0`：`Jumping → Standing`、跑跳 → `Running`（有方向）/`Standing`；
- **变高跳**：处于上升（`speed_y < 0`）且**本 tick 未按住 jump**、且 `jump_displacement >= 0x20` 时，清垂直速度（整/小数）并保留重力加速度；`jump_displacement` 是**逐像素垂直位移计数**：向上每像素 +1、向下每像素 −1（u8 环绕，`physics.rs:1341/1359/1362`）；`set_samus_jump` 时清 0，落地**不清零**；
- **碰撞几何与 8px 对齐门**：半宽 rx=4、半高 ry=15（位置为包围盒中心，脚底 `y + ry`）；**8px 对齐门**：垂直向下查撞点 `(y+ry)&7==0`、向上 `(y-ry-8)&7==0`、水平右 `(x+rx)&7==0`、水平左 `(x-rx)&7==0`（未对齐该像素不做碰撞查询，`physics.rs:62-68/1728/1686`）；查撞点落 32×30 网格 `passable`（阻挡 tile<0xA0）；逐像素移动、受阻贴住边界/落地清垂直速度且 `accel_y=0`；仅静态网格；无滚动/敌人/伤害；
- **就绪初态与物理激活**：`Player::new_ready()` 给定 (128,176)、energy 300、`Standing`，`physics_active=false`（原版 Begin：就绪后无输入不跑玩家物理，f362..f801 位置保持 128,176）；就绪后 440 tick 开场控制锁内 `Sim` 不 tick 玩家（f362..f801）；首个非 START/SELECT 操控输入（f802 起）清除 `physics_active` 并按原版 tick 顺序执行：`set_samus_stand_no_footstep` 清零速度/加速度→置态→`set_samus_data`（物理）→JumpEngine 末尾 `set_samus_jump`；物理激活后即使无输入也执行物理（`lava_and_move_check` 仅 status<7 的语义）；`shoot` 按下沿（B）每 tick 至多一次 `PlayerEvent::Shot`（按住不重复；物理同 tick 继续：s1-shoot f950 事件 y=176、f953 y=177）；
- 具体以旧核心逐字节行为与 oracle 帧位置为证据：`analysis/contract/boot-title-start/oracle.jsonl`、`s1-*` 采集（`samus/handler.rs`、`samus/physics.rs`、`samus/integrators.rs` 为保真参考实现）。

### 4.4 射击

- `Standing` / `Running` / `Jumping` 中任意时刻 `shoot` 按下沿（B）→ 发出 `player_shot` 事件（契约 data `{}`）；
- 阶段 1 不建模弹体飞行、命中、动画、连发（`joy1_retrig`）；同一 tick 只发一个事件；重复按住不重复触发；最多保持"单次开火"的最小事实现，用于阶段 1 契约场景（弹体系统留给阶段 2 S1）。

### 4.5 事件与契约映射

领域事件到契约事件的映射在 `game-shell-pc` 的契约适配层完成（与旧适配器共用 schema）：

| 领域事件 | 契约事件 | data |
|---|---|---|
| `GameModeChanged{mode}` | `game_mode_changed` | `{"mode": "game"}` |
| `PlayerJumped` | `player_jumped` | `{"player_status": 2}` |
| `PlayerShot` | `player_shot` | `{}` |

- 同帧多事件按契约 §4.3 固定产生顺序（`ending_reached → game_mode_changed → area_changed → room_entered → player_jumped → player_shot → player_died → enemy_killed → item_collected → sfx_triggered → password_submitted`）；
- 阶段 1 场景不声明 `flow.ending_kind` / `flow.title_routine` 等未实现字段（除非实现恰好对齐，场景最小化声明；见 §7.1）。

## 5. 内容数据边界（`game-data`）

- `game-core` 从 `game-data::assets` 只读读取：Brinstar 房间流（`room_streams(0)` 的 Room 9）、结构流、元 tile 定义（`MetatileDef { lr, ll, ur, ul }`）、调色板流；把房间流解析为 `RoomLayout`（32×30 瓦片，`tile` 为 CHR 瓦片号、`passable` 按 `< 0xA0` 阻挡语义算出；初始 tile 全 255 可走、调色板组为房间调色板低 2 位 `base_attr & 3`；结构对象 `attr == 房间调色板` 时按旧 `UpdateAttrib` 不写属性、保留该格已有调色板组，`attr != 房间调色板` 时写入 `attr & 3`；对象/结构/网格越界按原版守卫忽略不 panic）；不调用旧 `legacy-core` 的 `draw_room`，不保留 nametable/VRAM 镜像；
- 瓦片图形/调色板解析只在保真呈现后端（`game-render-nes`）使用 `game-data` 的图形/调色板接口；`game-core` 不依赖呈现；
- 内容加载只在 `Sim::new` 时一次完成（不可变内容对象）；阶段 1 不实现内容包/文件 I/O（由 `game-shell-pc`/测试程序初始化 pack，沿用现有 `game-data` 约定）。

## 6. 呈现层

### 6.1 中立场景（`game-render`）

```rust
pub struct Rgb { pub r: u8, pub g: u8, pub b: u8 }
pub struct Scene {
    pub background: TileGrid,          // 32×30 cells: tile id + palette group
    pub sprites: Vec<Sprite>,          // x/y（像素）、tile id、palette、flip、priority
    pub palette_background: [[Rgb; 4]; 4],
    pub palette_sprite: [[Rgb; 4]; 4],
    pub backdrop: Rgb,
}
pub trait Renderer { fn render(&self, scene: &Scene) -> Frame; }
pub struct Frame { pub width: u32, pub height: u32, pub rgb: Vec<u8> }
```

- `Renderer` 不引用具体后端类型；`game-render` 不依赖 `game-data`/平台/模拟内核；
- 场景是只读描述：背景瓦片网格、精灵槽、调色板、底色。阶段 1 场景包含：标题/开始/游戏模式的背景（房间 9 瓦片与调色板；标题画面阶段 1 可用语义场景表示，不要求逐像素复刻旧标题动画）、玩家作为精灵的最小位置表示（可选实现，但不得引入 NES OAM 结构）；
- `game-render-nes` 实现 `Renderer`：从 `Scene` 生成 256×240 RGB 帧；瓦片图形与色表由 `game-data` 保真数据解析（复用其已有图形/调色板接口，不依赖旧 `legacy-core`）；输出帧用于检查点截图诊断。

### 6.2 画面判据

- 新路径检查点截图：`--kernel modern` 运行时按场景 `checkpoints` 生成截图（PNG 或原始 RGB 帧，存 `analysis/contract/<id>/` 等不入库目录），记录 sha256 到 finding；**阶段 1 不做与 oracle 的像素等值门禁**（宪章 §2.4，像素对比是诊断）；
- 既有 L4 smoke（旧路径）与 `python3 gates/cli.py l4` 的结果不得回退；新路径不得改变缺省（旧内核）行为。

## 7. 契约测试台接入

### 7.1 阶段 1 场景（`data/contract/scenarios.json`）

在现有契约 schema 下新增 4 个 `s1-*` T2 场景（新输入文件在 `cases/`；不新增场景字段、不扩大观测 schema）：

| 场景 id | 输入 | 帧范围 | 观测字段 | 观测事件 | 检查点 |
|---|---|---|---|---|---|
| `s1-title-start` | `cases/s1-title-start.txt`（press 310 start、press 350 start） | 1..400 | flow.mode、player.position_x、player.position_y | game_mode_changed | 100、300、350、362、400 |
| `s1-walk` | `cases/s1-walk.txt`（同上开始 + hold 800–810 right，避免触发横滚；x 最大 134） | 1..900 | flow.mode、player.health、player.position_x、player.position_y | game_mode_changed | 362、400、800、810、900 |
| `s1-jump` | `cases/s1-jump.txt`（同样开始 + press 900 a） | 1..960 | flow.mode、player.position_x、player.position_y | game_mode_changed、player_jumped | 362、400、900、901、920、960 |
| `s1-shoot` | `cases/s1-shoot.txt`（同样开始 + press 950 b） | 1..960 | flow.mode、player.position_x、player.position_y、player.health | game_mode_changed、player_shot | 362、400、950、960 |

- 所有场景 `profile=fidelity`、显式 `start_frame=1`、`end_frame=N`、checkpoints 升序且在范围内、`tolerance_ids=[]`、`oracle_alignment` 缺省（scenario_case 预热 0）；不观测 `world.room` / `room_entered` / `flow.title_routine`（S2 或未实现项）；`player.health` 选 checkpoint 均在过渡完成之后（≥362）；
- 输入文件与场景数值（帧号、checkpoint）以 FCEUX oracle 实测为准；输入窗设计须证明不发生滚动（屏幕 x 落在 (112, 143)）且不引入伤害帧；oracle 实测基准（`s1-*` 采集）：所有 s1 场景 `game_mode_changed@351`；`s1-title-start` f100/300/350 mode=title、pos 0,0，f362/400 mode=game、pos 128,176；`s1-walk` f800=128,176、f805=129,177、f810=134,177、f900=134,177；`s1-jump` `player_jumped@900 {player_status:2}`、f900=(128,176)、f901=(128,172)、f920=(128,147)、f960=(128,177)；`s1-shoot` `player_shot@950`、f950=(128,176)、f953=(128,177)、f960=(128,177)；`s1-title-start` 不声明 `player.health`（标题期 raw 未初始化）；
- 阶段 1 场景的 oracle 侧流沿用阶段 0 采集（`run.py capture-oracle`）；实现侧流经 `game-shell-pc --kernel modern`。

### 7.2 测试台接口

- `game-shell-pc` 新增显式启动参数 `--kernel <legacy|modern>`（缺省 `legacy`，行为与阶段 0 完全一致）；`--kernel modern` 时驱动 `game-core`，输入调度沿用既有 `--tas-sched`/脚本宏（press/hold 等离线输入），契约观测走同一 schema、同 `--contract-*` 参数（mapping_version、build、scenarios）；
- `--kernel modern` 的契约观测边界适配器在 `game-shell-pc`（不改动 `game-core` 的领域纯净性）：把领域状态投影为契约 `state`（`flow.mode`、`player.health` 的 BCD 两字节、位置像素等）与 `events`（§4.5）；运行时禁止用环境变量开关行为（AGENTS §3.8）；
- `tools/contract/run.py` 的 `capture-impl` 与 `run` 增 `--kernel`（缺省 legacy）与可选 `--contract-shots <DIR>`（透传 shell；缺省不传、不写文件），并在调用 shell 时给 `--kernel <val>`；场景采集/比较/报告仍走同一退出码与报告格式；
- `tools/contract/run.py selftest` 的现有契约测试保持绿；新场景必须被 `run.py check` 接受且 oracle/impl 两次采集确定性成立。

## 8. 验收与门禁

每个工作包收口（顺序：实现+测试 → 门禁 → 独立复核 pass → 提交）：

- `python3 gates/cli.py check`（无新增失败、无静默 skip；`semantic-purity` 等报告只读门槛不新增违规）；
- `cargo test --workspace`（旧核心回归网保持通过；新增 crate 测试通过）；
- `python3 tools/contract/run.py check` 与 `selftest`；
- Stage 1 出口：
  1. `data/contract/scenarios.json` 中 4 个 `s1-*` 场景全部 `run.py run <id> --kernel modern --runs 3` 为 `match`（T2 全绿；无 `not_covered`/`error`）；
  2. `architecture-boundary` 与 `dependency-direction` 门禁 PASS；新 crate 零命中；存量基线不增；
  3. 旧核心测试/旧门禁/L4 smoke 无回退；缺省 `--kernel legacy` 契约场景读数不变；
  4. 呈现：新路径检查点截图诊断记录 sha256（finding），旧 L4 smoke 不回退；
  5. 每个 WP 的工作与门禁记录经独立 verifier 复核 pass（verdict=pass）；阶段 1 出口独立复核 pass；
  6. 退役账本与规划进度更新（本切片替代项登记）。

## 9. 主要证据锚

- 契约与场景：`docs/spec/presentation-contract.md`、`data/contract/{observation_map,scenarios}.json`、`tools/contract/`；
- 标题流程：`analysis/contract/boot-title-start/oracle.jsonl`、`docs/spec/core-state-machine.md`、`crates/legacy-core/src/title/{mod,step_glue,bridge}.rs`；
- 玩家物理/动作：`docs/spec/samus-movement.md`、`docs/spec/samus-action-state-machine.md`、`crates/legacy-core/src/samus/{handler,physics,integrators,state}.rs`；
- 房间/内容：`docs/spec/room-data-format.md`、`docs/spec/room-structures.md`、`crates/game-data/src/lib.rs`、`crates/legacy-core/src/world/room_draw.rs`；
- 呈现：`crates/game-render-nes/src/render.rs`、`crates/legacy-core/src/present_nes/render.rs`、`docs/design/modern-architecture-foundation.md`；
- 宪章与计划：`docs/design/modern-rewrite-charter.md` §3–§4、`docs/design/modern-rewrite-development-plan.md` §4。

## 10. 实现与复核锚（2026-12-17）

- 实现提交：`574148e7`（architecture-boundary 门禁 + dependency-direction 更新）、`607c3d05`（领域/呈现值对象与 `game-core` 骨架）、`731cebc2`（起始房内容加载）、`e83f1e7c`（TitleFlow）、`31c368c2`（Player 物理/事件）、`1a8ef01b`（Sim 组合）、`6a6ecc25`（`--kernel modern` 接入与 s1 场景）、`1a1a57a7`（4 场景 T2 全绿）、`117507a9`（`NesRenderer` 与检查点截图诊断）、`2b73e6b2`（Task 9 复核记录）。
- §8 出口 1–6 项读数：4 个 `s1-*` 场景 `run --kernel modern --runs 3` 全 `pass (match)`；`gates/cli.py check` PASS=26/FAIL=0/SKIP=3/TOLERATED=1、`gates/cli.py l4` PASS 172 格（match 21/diff 151/blocked 0）、architecture-boundary strict=0/legacy=2058/baseline=684/allowlist=0、dependency-direction violations=0；`cargo test --workspace` 1622 passed/1 ignored；缺省 legacy 的 11 个既有 T2 场景 status/首分歧与流 sha256 与阶段 0 基线一致；截图 sha256 见 findings Task 9 节。
- 各 WP 与出口独立 verifier verdict 记录见 `docs/findings/stage1-vertical-slice.md`。
- 未实现范围（滚动/相机/房间切换/敌人/伤害/死亡/道具/音频/密码/Continue/结局/弹体飞行/T1 整片通关）不属于阶段 1 验收，不据此判通过；缺省路径仍为 `--kernel legacy`。
