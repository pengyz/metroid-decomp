# 阶段 0 表现层契约：oracle 相位实测（WP0.3）

日期：2026-12-16。任务：阶段 0 WP0.3（Task 9）。基线：HEAD `f0a950ba`（WP0.4 提交，含 Task 6/7/8 工具与实现侧观测）。

本文件记录 `data/contract/scenarios.json` 中 4 个 `scenario_case` 的 oracle 预热相位（`oracle_alignment.pre_roll_frames`）实测：`password-justin`、`input-conflict`、`elev-norf-room-load`、`elev-norfair-transition`，以及 T1 any% 的 oracle 输入路径实测。

## 1. 口径（A 级，代码可核）

`tools/contract/oracle_driver.py::prepare_capture_inputs` 对 `scenario_case` 的处理：把场景的 joy/joy2 按键帧与 fixtures 帧号整体加 `pre_roll_frames`（`P`），设 `base_raw = P`，输出流本地帧 = `raw - P`（`CaptureInputs.local_frame`）。因此：

- 对 Rust 侧与场景语义无任何影响；只是 oracle 原始采集在场景帧 1 之前先跑 P 帧空输入（预热），并让输入在原始帧 `f+P` 交付、在本地帧 `f` 记录。
- 输入驱控事件的本地帧时刻一般与 P 无关（输入与输出窗口同步平移）；P 能改变的是**输入落到游戏时间轴的位置**（典型：FCEUX 标题屏是否已就绪、是否接收 START）。
- 不使用旧 `--shift` 参数，不引入未登记相位字段。

oracle 采集命令（每个 P 用 `/tmp` 下的临时清单副本覆盖 `oracle_alignment`，不动已提交清单语义）：

```bash
# impl 侧（一次）
cargo build --release -p game-shell-pc
python3 tools/contract/run.py capture-impl <id> --out /tmp/phase/impl/<id>

# oracle 侧：临时 data-dir 中把场景 oracle_alignment.pre_roll_frames 设为 P
python3 tools/contract/run.py capture-oracle <id> --data-dir /tmp/phase/data-p<P> --out /tmp/phase/<id>-p<P>
```

环境：ROM `rom/Metroid (USA).nes`（sha256 `e6e6b7014685adae447ebb3833242815747bc1e5df83ade79f693fb67cf565b6`）、FCEUX 2.2.3（sha256 `6d5129bbf0e71fed54347583c024a04d671ebcbbd8bd52e5ab7b7d74beac013d`）、wine + xvfb-run、`target/release/game-shell-pc`。注意：多个 FCEUX 采集并行共享同一 WINEPREFIX 时，wineserver 可能继承管道导致 `subprocess.run` 阻塞（原始 raw 已写完但 oracle.jsonl 未收尾）；本实测中两个挂起的 P=16 采集已按 raw 重建流（`read_raw_jsonl` + `oracle_adapter.build_stream`），结果与串行采集一致。

## 2. password-justin（P=0 / 4 / 16）

| P | oracle 事件（本地帧） | impl 事件（本地帧） |
|---|---|---|
| 0 | `game_mode_changed@1196`；`room_entered@1203 room=2`、`@1204 room=240`、`@1205 room=255` | `game_mode_changed@1192`；`room_entered@1192 room=255` |
| 4 | 与 P=0 完全相同 | 同上 |
| 16 | 与 P=0 完全相同 | 同上 |

状态观察：1210 帧起两侧 `flow.mode=game`、`title_routine=24`、`health=768`、`position=(128,110)`、`area=1`、`room=255` 一致。启动期（1192 前）FCEUX 初始 RAM 为 `$0106/$0107=0xFF`（health=65535）、`$0074=0xFF`（area=15），而 Rust 初值为 0；这是**初始态语义差**，与 P 无关。

结论：`game_mode_changed` 的 4 帧差（oracle 1196 vs impl 1192）在 P=0/4/16 下不变，即它不是可用预热相位解释的帧相位，而是标题→游戏切换的帧时序差。按 Task 9 Step 2 规则：**不登记非零 `oracle_alignment`，`notes` 写明缺口**（该场景仍在 T2 基线中如实记为 diverge，非通过）。

## 3. input-conflict（P=0 / 16 / 20）

impl 事件：`game_mode_changed@18`、`room_entered@18 (room 255)`、`room_entered@481 room=23`、`@483 room=240`、`@484 room=241`、`@485 room=243`、`@486 room=244`、`@487 room=255`、`player_shot@670/671`、`room_entered@672 room=8`、`player_shot@672`…

| P | oracle 现象 |
|---|---|
| 0 | 整个 700 帧事件为空：场景首个 START（f8/f17）在 FCEUX 标题屏就绪前被吞，后续也不再进入游戏 |
| 16 | `game_mode_changed@18`；位置 475–486 与 impl 逐帧相同（x=119,118,116,115,113,112,…）；`room_entered` 帧 481/483/484/485/486 与 impl 对齐 |
| 20 | `game_mode_changed@18` 仍对齐，但位移比 impl 早约 4 帧（x@475 = 113 vs impl 119）→ 过冲 |

在 P=16 下残余差异（非相位）：oracle 多出启动瞬态 `room_entered@25 room=9`、`@27 room=255`；`room_entered` 的 data 在 483–486 为 241/242/244/255，impl 为 240/241/243/244/255（同一帧值差 1 且少一次事件）。

结论：**登记 `oracle_alignment: {"pre_roll_frames": 16, "evidence": "docs/findings/presentation-contract-phase.md#input-conflict"}`**（P=16 是唯一同时对齐入场帧、移动相位与房间事件帧的值）。

## 4. elev-norf-room-load / elev-norfair-transition（P=0 / 16）

两个电梯场景的入场与换区事件一致；`room_entered@1500` 只出现在 `elev-norf-room-load`（`elev-norfair-transition` 两侧在 1500 帧均无该事件，1500 帧状态保持 `area=1, room=255`）：

| 事件 | oracle（P=0 与 P=16 相同） | impl |
|---|---|---|
| `game_mode_changed`（两案） | 351 | 351 |
| `area_changed`（启动瞬态，两案） | 352（area→0） | — |
| `room_entered`（启动瞬态，两案） | 358（room=9）、360（room=255） | 351（room=255） |
| `area_changed`（两案，电梯换区） | 1205（area=1） | 1205（area=1） |
| `room_entered@1500`（elev-norf-room-load） | 1500（area=1, room=0） | 1500（area=1, room=0） |
| `room_entered@1500`（elev-norfair-transition） | 无 | 无 |

- 关键锚：入场帧 351、电梯换区 `area_changed` 1205 两个场景均与 impl 对齐；`elev-norf-room-load` 另有 `room_entered@1500` 对齐，`elev-norfair-transition` 两侧均无 1500 事件（不是缺失缺口）。**电梯转场在 oracle 采集里确实发生**（旧 `--shift` 采集器遗留的「电梯未换区」缺口已由契约采集驱动消除）。
- 试图用 P=16 对齐启动瞬态：无效（P 平移不改变输入驱控事件本地帧；电动/电梯阶段锚点也不变）。
- 启动瞬态额外事件与 FCEUX 初始 RAM（`$0074=0xFF`→area 15、`$0106/$0107=0xFF`→health 65535，Rust 初值 0）及两侧入场序列（oracle room 0→9→255 vs impl 351 直接 255）一致；362 帧起两侧 health=768、pos=(128,176)、room=255 相同。属**语义差/初始态差而非相位**，按 Task 9 记录，不影响相位结论。

结论：**无需非零 `oracle_alignment`**（P=0 已对齐关键锚；P=16 实测无变化），`notes` 更新为实测结论；电梯两案纳入 T2 基线（其残余差异在基线报告如实列为 diverge）。

## 5. T1 any% oracle 输入路径（`t1-any-6725m`）

命令：`python3 tools/contract/run.py capture-oracle t1-any-6725m --out analysis/contract/t1-any-6725m`（28,690 帧，后台串行采集，耗时约 8 分钟，exit 0）。

产出 `analysis/contract/t1-any-6725m/{raw/oracle.raw.jsonl,oracle.jsonl}`，流 28,690 帧；header：`frames=28690`、`input={source:"movie_slice",file:"movies/eien86-6725M.inputlog",sha256:"9ae2aa9c2e619f2ae0e91e693c2547915a243e0f38e47775b49823a9c66513cf",start_frame:1,end_frame:28690}`、`alignment.pre_roll_frames=0`、emitter `fceux-2.2.3`/`capture-v1`。

事件读数（按类型计数）：`game_mode_changed=5`、`area_changed=1`、`room_entered=47`、`player_shot=42`、`sfx_triggered=238`、`player_died=2`、`player_jumped=1`；**没有 `ending_reached`、`item_collected`、`enemy_killed`、`password_submitted`**。关键帧：`game_mode_changed→game@5998`、`area_changed→0@5999`、`player_died@8945`、`game_mode_changed→title@9072`、`game_mode_changed→game@14156`、`player_died@17425`、`game_mode_changed→title@17549`、`game_mode_changed→game@25571`；末帧状态 `flow.mode=game`、`flow.ending_kind=0`、`player.health=768`。

结论：**T1 any% 的 oracle 输入路径（movie_slice + FCEUX Lua 逐帧注入 + 稀疏采集）实测可行**——28,690 帧完整规范观测流产出、SHA/清单校验通过；但该路径下影片未打到结局（`ending_reached` 缺失，且中途两次 `player_died` 回到标题屏），按 §5.2/Task 9 Step 3 **如实登记缺口**：T1 整片通关结论不成立，不得伪造通过；是否属于输入注入帧相位/影片内容/行为分歧留给后续任务定位（不在本卡改比较器或裁剪帧数）。

## 6. 边角与缺口

- FCEUX 初始 RAM 与 Rust 初值差异（`$0074`/`$0106`/`$0107` 等为 0xFF）是阶段 0 观测层面的已知语义差，不是相位；如需处理须单独任务卡（Rust 初始值/上电语义），不得在本批调比较器或白名单掩盖。
- password-justin 的 4 帧入场时序差登记为缺口（Task 9 规则：不登记非零预热；该场景仍列入 T2 基线，结果如实为 diverge），后续阶段（行为对齐或帧时序任务）处理。
- 未做其它未知 P 的全扫描：password 在 P=0/4/16 已证 P 不影响入场帧；input-conflict 在 P=0/16/20 已证 P=16 唯一对齐；电梯在 P=0/16 无变化。
