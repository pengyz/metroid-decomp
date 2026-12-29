# 阶段 0 表现层契约基线报告

日期：2026-12-16
代码基线：`0bc53ecb`（阶段 0 实现起点；含 WP0.1–WP0.4 提交与 WP0.4 复核修复）
规格：`docs/spec/presentation-contract.md`、`docs/superpowers/plans/2026-12-16-stage0-presentation-contract.md`

> 阶段 0 的判据是“测试台建好 + 基线如实记录 + 缺口透明”，**不要求 T2 场景全绿**。本报告读数来自仓库根下 ignored 产物 `analysis/contract/<id>/report.json`（不入库的可再生产物）与真实采集；T1 any% 读数来自 `analysis/contract/t1-any-6725m/oracle.jsonl`（未生成 T1 report.json）；未将缺口改写为通过。

## 1. 环境与运行命令

- ROM：`rom/Metroid (USA).nes`，sha256 `e6e6b7014685adae447ebb3833242815747bc1e5df83ade79f693fb67cf565b6`
- Oracle：FCEUX 2.2.3，`analysis/traces/fceux-poc/fceux223.exe` sha256 `6d5129bbf0e71fed54347583c024a04d671ebcbbd8bd52e5ab7b7d74beac013d`；`xvfb-run` + `wine-6.0.3`
- 实现侧：`cargo build --release -p game-shell-pc`，`build` 标签由 `--build 0bc53ecb` 传入；Python 3.10.12
- 逐场景采集（串行执行；每次 `run` 内部 oracle 与 impl 各采集 3 次、比较并写报告）：

```bash
cargo build --release -p game-shell-pc
for s in boot-title-start password-justin leftwalk jumpledge shootprobe shoot-aim-down \
         door-transition killenemy elev-norf-room-load elev-norfair-transition input-conflict; do
  python3 tools/contract/run.py run "$s" --runs 3 --build 0bc53ecb
done
python3 tools/contract/run.py selftest
python3 tools/contract/run.py check
python3 gates/cli.py check
```

产物：`analysis/contract/<id>/{oracle.jsonl,impl.jsonl,runs/*.jsonl,report.json,raw/oracle.raw.jsonl}`（`analysis/` 不入库）。

注：复现比较时必须保留 `--build 0bc53ecb` 标签——缺省时 `emitter.build="unknown"` 会改变 impl header 哈希（`door-transition` 实测 `beb9bb48…` vs 基线 `ad025586…`），这是元数据差异而非行为差异。

工具读数：`run.py check` → 9 字段 / 11 事件 / 12 场景 / 0 容差，mapping_version `4435802f751d542220d9876af78afad1a6c639dcc5443d2bfb5cd111e809e394`；`run.py selftest` → 90 passed / 1 deselected（排除 selftest 自身）；`pytest tools/tests/test_contract_*.py` → 91 passed（采集时读数；收口处 §7 为 93/94）；`cargo test --workspace` → 1564 passed；`gates/cli.py check` → `PASS=25 FAIL=0 SKIP=3 TOLERATED=1`。

## 2. T2 场景基线

所有 11 个场景两侧各 3 次采集流 sha256 一致（确定性成立），`runs` 中不出现 error。`result` 列按比较器分类：`diverge` 或 `not_covered`（没有 `match`）。

| 场景 | 帧数（o/i） | 观测字段/事件数 | 结果 | 首分歧分类/事件或字段@帧 | 未覆盖（整场景缺失） |
|---|---|---|---|---|---|
| boot-title-start | 1610 / 1610 | 8 / 5 | diverge | event_mismatch / room_entered @ 351 | player_died（both） |
| password-justin | 2600 / 2600 | 8 / 3 | diverge | event_mismatch / game_mode_changed @ 1192 | password_submitted（both） |
| leftwalk | 1270 / 1270 | 8 / 4 | diverge | event_mismatch / room_entered @ 351 | player_jumped、player_shot（both） |
| jumpledge | 1460 / 1460 | 8 / 4 | diverge | event_mismatch / room_entered @ 351 | player_jumped、player_shot（both） |
| shootprobe | 1360 / 1360 | 8 / 4 | diverge | event_mismatch / room_entered @ 351 | — |
| shoot-aim-down | 1300 / 1300 | 8 / 4 | diverge | event_mismatch / room_entered @ 351 | — |
| door-transition | 600 / 600 | 8 / 2 | diverge | state_mismatch / flow.mode @ 600（expected `title`，actual `game`） | room_entered、game_mode_changed（oracle 侧缺失） |
| killenemy | 1560 / 1560 | 8 / 3 | not_covered | —（无分歧） | enemy_killed（both） |
| elev-norf-room-load | 1800 / 1800 | 8 / 3 | diverge | event_mismatch / room_entered @ 351 | — |
| elev-norfair-transition | 1600 / 1600 | 8 / 3 | diverge | event_mismatch / room_entered @ 351 | — |
| input-conflict | 700 / 700 | 8 / 4 | diverge | event_mismatch / room_entered @ 18 | player_jumped（both） |

### 2.1 每场景流 sha256（3 次运行各自相同；oracle / impl）

| 场景 | oracle 流 sha256 | impl 流 sha256 |
|---|---|---|
| boot-title-start | `e9bbdac0e3a53969728d72cc51daae1034e9b27e0dc5df16b28fe640dcd021b8` | `42c5573f5db53fd34023767093d67467cf8bb2320d4b37a432f46569feae7b5f` |
| password-justin | `a88a0542d7badd9ced166125fd3635c9e73d275a62a051bcbb95a6e034c359b1` | `578e1c986b543909e4849fc926eb8f004cb2618c7a93f208473682c256763143` |
| leftwalk | `034567c247edd4e9a478b710425ac01ef97ff7da7ccd0692bec49028b6c16b6c` | `a09905b6ac528a01a2d9fe1894013598117739ca17b685868bf177dc5c2f0259` |
| jumpledge | `5f56fb41049621a80ca9b507215c1914a6e4d59625dcc78a8b99991091bcde61` | `2b8fb25e806cb5f2d96a7aaf7a82501b2c336d5862ccd3aab7e958d1e5a1cbba` |
| shootprobe | `6903089c98f469724647663352bf9674794898009e32c7d0e3f5c27580833293` | `ab8df7ce7842cc9f6d3404ad2c4f2fa6cef6b830183fdd5979a40ec8820131ea` |
| shoot-aim-down | `3fd171b760ca32831d97738abaf8be93dd668a729456fcb235812a2bf78ac887` | `0168de0073e2c6d2fa9a5c083a960939579012494cb8162f24d6892054221c83` |
| door-transition | `976f776a3781177dc99b298fc47f868eee6c449e6cfaeb3ce742579a99870b8f` | `ad0255863482474db15d10735c405e336e1ddbd2b5ca0141990c33169af0cdb7` |
| killenemy | `976c3bd603879a9d0c83238733a8abd482d5eb4a042fe1c993d7d5880ae0a382` | `928494fbc485beaea57c626f15abc48ba51a19c7cb0e29c1aaca5305ca81d907` |
| elev-norf-room-load | `1f83e9002c9750947e18313c0f67d9e8891f4943bd30aeb7168187a037ca65a6` | `d5dd2f8704fdb551f90cdc473207ddeebdf8178afb725778d9dff5fcecd83dbd` |
| elev-norfair-transition | `e73d023aa8863378f727ca2d6e4eec21d3fb7cb8a141d1358fa3ab5959b5785a` | `53ce6ad8cd5d4b373ea98c485a865b24ff552469f67fc47774698eb4e5794e36` |
| input-conflict | `520d3de0ad8a02c9ca19eb0888cb51dfca30fe113ffb0ceb6748f04d9f2895af` | `eac92172a39145454e12cb2cf67fa1cdacb70c24e0bd3a22cdd9d3c03985adc4` |

（以上 sha 为 `report.json` 的 runs 值；完整值以各场景 report.json 为准。）

> 【2026-12-18 更新（阶段 2 S1 Task 7 重采/回归，A 级读数）】`mapping_version` 更新为 `13ae7d54c568a44201b6217d56cca9ab73206e1d89a4c4557aedc9d609d63db6`。11 个 legacy 场景 oracle 已按新清单重采（body 自第 2 行逐字节相同，仅 header `mapping_version` 变；上表为旧 mapping 历史值保留），legacy impl 以 `--kernel legacy --runs 1 --skip-oracle --build 0bc53ecb` 重跑；结果表（diverge/not_covered/首分歧）与 §2.1 结论完全一致、无回归。新流 sha：

| 场景 | oracle 流 sha256（13ae7d54） | legacy impl 流 sha256（13ae7d54） |
|---|---|---|
| boot-title-start | `996a9218246093cda6c737e1d9a946e0fca8269775518daec6c3b888480960c9` | `b15aa8bc93d3dd4d30300388888a2e2be2cb338e14857244e11458db94844101` |
| password-justin | `2d2cf109bc2858b0f060efb6a66ea30a491a59e555cc677f6de986bc5ae6c6ed` | `e1952e9be6e24aed627c606c93b029b9dccc62ecd8c77fc208cd6006113fdc45` |
| leftwalk | `4ad6bf64b9a1e428f6e8b92a0eb9cdb407d9a9ba4a7bfb8e9107a0ef3ad7b28c` | `96ed3135568e80efeb9bbd9c34dd8c096f02678089c73f77e02c12e79a7da7bf` |
| jumpledge | `ab9666467fe2f17022b829be4a0d39938562ea6d1eabd19ba17b94baa1142ad7` | `0cebb614dd52462bb4ddf13613238665d7ae255f505f0e3f14faa19621115f1f` |
| shootprobe | `7f6ae221bf18df3f6e474bba2b3100e7c3cfc5f05acd9c45ab85b1bbe26b41a7` | `a13a6aa68659ec6393f07e3212e7378e2af98b4919eb98c2c31fd87746ebbaf1` |
| shoot-aim-down | `1c0c9aa46da6d071e4c2cee9b7b2bbafa75dc2d57b48721aff039e040d25cc9b` | `49b5570ab8b79c7b021821ed76897d1ee653c9eaa7e0e7f0434db9c112882062` |
| door-transition | `a664ef89d1d7ecb8dc2fafa4754cb8d960eea4a926c68db29c54e238481bd643` | `4cb70275e274c9f3f300a26d4cd7a100bb1d33ec3f9b0c28d587edbad6d43e04` |
| killenemy | `f5088b471cddf7f1448090e4f445a079b7c7710b41c00b169393fa1f8c0695ea` | `fb2820f2a134c35dda09dbcc307186e2be25363db2e670999573ae7865d59994` |
| elev-norf-room-load | `617cc86fb2c3f784bf5721d3697949ad1accebf0021bebe3462b232fc993c80e` | `28e072cd8e1c63485ba301f66dc3a366e274e94795c3ca20a0461958e3573581` |
| elev-norfair-transition | `982b911ab6e954e95085cf9d54ec8c6253baea9daf8e8a24d1a71d639269c729` | `3488c010d09553fd1409c9d281710ee001751898bd7eaa0d0218459f6822bc4b` |
| input-conflict | `64b06ec171bb3388b9b2a0b9a3003852c11ee2e390361ebaec17968b7e75d94a` | `a910eb9b96a8a6a2d8ad2d6bfb86aff9b1626be5e127fef2084ee079697b93a1` |

### 2.2 首分歧的期望/实际（摘要）

- **boot-title-start / leftwalk / jumpledge / shootprobe / shoot-aim-down / elev 两案**：`room_entered` 两侧序列长度/帧号/room 值不同。oracle 侧先出现启动瞬态 `room 9`（358）与 `room 255`（360），impl 侧 `room_entered` 首事件为 351（room 255）；此后房间序列普遍相差 1 帧与 room 值差 1（如 boot-title-start：oracle 925 帧 room 20、926 帧 241、928 帧 242；impl 925 帧 room 20、927 帧 240、928 帧 241）。属于阶段 0 如实记录的行为分歧，比较器未放宽。
- **password-justin**：`game_mode_changed` oracle 1196 / impl 1192（4 帧差，`docs/findings/presentation-contract-phase.md` §3 已证明不是预热相位可解释的）。
- **door-transition**：帧 600 `flow.mode` expected `title`（oracle）/ actual `game`（impl）；因此该场景末尾 room/mode 事件在 oracle 侧不存在（not_covered 两条）。
- **input-conflict**（`pre_roll_frames=16`）：oracle 启动瞬态 room 9/255（25/27）导致首分歧帧 18；后续 481–486 帧与 impl 位置对齐、房间序列仍有 room 值/帧差（见 §5 相位实测）。
- **killenemy**：两侧都未出现 `enemy_killed` 事件（整场景缺失 → `not_covered`），不伪造事件。

## 3. T1 any% 读数

`t1-any-6725m`：`movie_slice`，`movies/eien86-6725M.inputlog` 1..28690，`pre_roll_frames=0`。采集命令：

```bash
python3 tools/contract/run.py capture-oracle t1-any-6725m --out analysis/contract/t1-any-6725m
```

- oracle 观测流：28,690 帧；`input.sha256 = 9ae2aa9c2e619f2ae0e91e693c2547915a243e0f38e47775b49823a9c66513cf`。
- 事件计数：`game_mode_changed=5`、`area_changed=1`、`room_entered=47`、`player_shot=42`、`sfx_triggered=238`、`player_died=2`、`player_jumped=1`；**`ending_reached=0`、`item_collected=0`、`enemy_killed=0`、`password_submitted=0`**。
- 关键帧：`game_mode→game@5998`、`area_changed→0@5999`、`player_died@8945`、`game_mode→title@9072`、`game_mode→game@14156`、`player_died@17425`、`game_mode→title@17549`、`game_mode→game@25571`；末帧 `flow.mode=game`、`flow.ending_kind=0`、`player.health=768`。
- 结论：**oracle 输入路径（movie_slice + FCEUX Lua 逐帧注入）实测可产出完整规范流，但影片未达结局**（缺 `ending_reached`，中途两次死亡重开）；按规格 §5.2 如实登记为 T1 缺口，不伪装通过。详见 `docs/findings/presentation-contract-phase.md` §5。

## 4. 相位结论引用

`docs/findings/presentation-contract-phase.md`：`input-conflict` 登记 `oracle_alignment.pre_roll_frames=16`（P=0 标题屏未就绪吞键、P=20 位移早 4 帧）；`password-justin` 的 4 帧入场差不是预热相位，登记缺口（该场景列入 T2 基线但按实测如实记为 diverge，非通过）；两电梯案 P=0 关键锚对齐（P=16 结果相同），其启动瞬态与 room 序列差异作为行为分歧保留在基线报告。

## 5. 未覆盖类别缺口

| 类别 | 现状 | 处置 |
|---|---|---|
| 道具/拾取（`item_collected`） | 现有 T2 场景无道具事件；T1 oracle 流 `item_collected=0`（且 `enemy_killed=0`），无可信切片源帧 | 登记缺口；需阶段 1–2 构造/取证真实道具场景，不伪造场景 |
| 死亡/重生（`player_died`） | 无独立 T2 场景；T1 流在 8945/17425 有 `player_died`（其后回到标题） | 登记缺口；后续可从 T1 时间轴切片并做场景，需复核切片边界 |
| Boss/结局（`ending_reached`） | 无独立场景；T1 流未到结局 | 登记缺口；依赖 T1 路径与流程切片 |
| 电梯相位 | 已实测（见 §4） | 两案已纳入 baseline；`elev` 场景启动瞬态差保留 |
| 100% fm2 自检 | 未跑 `lordtom-metroid-100p.fm2` 的 fm2 自检路径 | 登记缺口；阶段 0 只完成声明，未纳入本基线 |
| T1 any% oracle 路径 | 路径可运行，未达 `ending_reached` | 按 §5.2 登记缺口，需用户/lead 裁定后续 |

## 6. 复现与门禁读数

- `python3 tools/contract/run.py check` → `契约清单检查通过：9 字段、11 事件、12 场景、0 容差`
- `python3 tools/contract/run.py selftest` → `90 passed, 1 deselected`
- `python3 -m pytest tools/tests/test_contract_*.py -q` → `91 passed`
- `cargo test --workspace` → `1564 passed`
- `python3 gates/cli.py check` → `SUMMARY: PASS=25 FAIL=0 SKIP=3 TOLERATED=1`（无静默跳过）

## 7. 阶段 0 出口验收读数（Task 12 / WP0.7）

基线流采集时的代码基线为 `0bc53ecb`（采集 `build` 标签同）；本验收在阶段 0 收口提交（`4b07f614`，其后仅追加本验收记录）上复跑。逐条对应 `docs/spec/presentation-contract.md` §8.2：

1. **映射清单校验**：`python3 tools/contract/run.py check` → rc=0，`契约清单检查通过：9 字段、11 事件、12 场景、0 容差；mapping_version=4435802f751d542220d9876af78afad1a6c639dcc5443d2bfb5cd111e809e394`。
2. **测试台自测**：`python3 tools/contract/run.py selftest` → rc=0（93 passed, 1 deselected，排除递归自身）；`python3 -m pytest tools/tests/test_contract_*.py -q` → 94 passed（含 `header.schema_version` 负例）。schema、比较器、`lag_window` 七向量、`not_covered`、`error`、退出码 0/1/2 均有合成用例。
3. **oracle 侧**：`boot-title-start` 在 `analysis/contract/boot-title-start/report.json` 中 3 次 runs sha 均为 `e9bbdac0e3a53969728d72cc51daae1034e9b27e0dc5df16b28fe640dcd021b8`；2026-12-16 重新执行 `run.py capture-oracle boot-title-start --out /tmp/t12-boot`（独立临时目录，非缓存）得到 `oracle.jsonl` 文件 sha `00d793f720848152b1586ff82b1e59950144a1ac40365b6b8f34dfad867aa69a`，其 `stream_sha256` 同为 `e9bbdac0…21b8`；`raw/oracle.raw.jsonl` 474,820 B 保留。映射字段地址超出 case `watch` 列表：该 case watch 共 9 个地址（`0x002D,0x0300,0x030D,0x030E,0x03D0,0x03D8,0x03D9,0x03DD,0x03DE`），而 `capture_addresses` 30 个地址中 `0x001D`（flow.mode）/`0x001F`（flow.title_routine）/`0x005A`（world.room）等不在 watch 内，仍被产出到 `oracle.jsonl` 的 state。电梯相位：两案 P=0（与 P=16 事件相同）在 `docs/findings/presentation-contract-phase.md` §4 已实测并登记；`password-justin` 未对齐，按 §5.2 登记缺口。
4. **实现侧**：`boot-title-start` 3 次 runs sha 均为 `42c5573f5db53fd34023767093d67467cf8bb2320d4b37a432f46569feae7b5f`；`cargo test --workspace` → 1564 passed；`python3 gates/cli.py check` → `SUMMARY: PASS=25 FAIL=0 SKIP=3 TOLERATED=1`（0 静默跳过；17.43s）。
5. **比较与报告**：各场景 `analysis/contract/<id>/report.json` 含 `first_divergence`（如 `boot-title-start`：`event_mismatch` / `room_entered` @ 351）与 `not_covered`（如 `player_died`：both）；`run.py run <id> --runs 3` 端到端可复现（11 场景已实测，`analysis/` 不入库）。
6. **基线报告**：本文件 §1–§7 已含逐场景 status/首分歧/缺口清单/T1 读数/运行命令/构建与 oracle 信息；未把缺口写成通过。
7. **退役账本**：`docs/design/legacy-retirement-ledger.md` 已建账并经独立复核 PASS（`presentation-contract-reviews.md` WP0.6）。
8. **复核与门禁**：WP0.1–WP0.6 均有独立对抗复核 PASS 记录、WP0.7 出口复核 `v-wp07` 对 `1bc1d156` **VERDICT: pass（无阻断）**（`docs/findings/presentation-contract-reviews.md`）；阶段 0 未改 `gates/`、未放宽阈值；`gates/cli.py check` 无新增失败。附：`python3 gates/cli.py all`（里程碑全量）在 2026-12-16 运行 EXIT=1，`check` 段 PASS（PASS=25 FAIL=0 SKIP=3 TOLERATED=1）、`selftest` 段 `171/173` 通过；两条失败均为阶段 0 未触及的既存问题：(a)「注册表与 README 门禁清单一致」——`gates/README.md` 最后修改 `8d09960e`（12-04）早于 `gates/cli.py` 的新门登记（`01167ae1` 12-15），README 门禁清单未同步；(b)「T1⑥ 真仓库现态」读取本地 ignored 产物 `shots_rust/matrix.json` + 14 个 `*.divergences.json`（11 月历史 L4 产物，含 0xCB96 未登记地址）与 `data/status/handler_touchlist.json` 不一致。两项均非阶段 0 改动引入，留待对应责任面处理。
9. **T1 any% oracle 输入路径**：已实测 `run.py capture-oracle t1-any-6725m` → 28,690 帧规范流；观测到 `ending_reached=0/item_collected=0/enemy_killed=0/password_submitted=0`，按 §5.2 如实登记缺口（见 §3 与 `presentation-contract-phase.md` §5），未裁剪/未伪造。

阶段 0 改动范围（`git diff --stat 62fc283a..4b07f614`）：31 文件 +4924/-81，仅 `crates/legacy-core/src/{ram_map.rs,frame/memory.rs,world/object_globals.rs}`、`crates/game-shell/game-shell-pc/src/{contract,sha256,lib,main,script}.rs`、`tools/contract/*`、`tools/tests/test_contract_*`、`data/contract/*`、`data/status/baselines/*`（rust_test_count 1553→1564 的 CLI 留痕）、`docs/{design,findings,superpowers/plans}`；未碰 `gates/`。
