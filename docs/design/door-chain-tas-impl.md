# #173 连续过门链 TAS 场景：落地说明（入口 / 矩阵 / 红绿证据）

上位规格：[`docs/spec/door-chain-tas-scenario.md`](../spec/door-chain-tas-scenario.md)（#171）。
本文件只记录**实现形态与实测读数**，判据条文以规格为准。

## 0. 一句话

把「首房→二房→再向右过门」与「同房连续两次进门」从 `/tmp` 一次性脚本变成仓库里的
**场景 DSL + 逐帧断言器 + pytest 契约**，并证明它在 **#154 修复回退**时会红。

## 1. 文件清单（全部在 `tools/` 内，`crates/` 零改动）

> 【2026-12-29 更正】Task 8 旧核心退役：`tools/scenarios/check_door_chain.py` 与 `tools/tests/test_door_chain_scenario.py` 已随 legacy 工具链删除，本文第 1–4 节命令与文件引用为历史记录（不再可执行）；现代等价覆盖由 `tools/contract/run.py` 场景与 D8 功能用例承担。

| 文件 | 作用 |
|---|---|
| `tools/scenarios/door-chain-two.txt` | DSL 场景（开机 + 影片前 2100 帧，读 `$56/$57/$5A/$50/$4F`），由 `tools/scenario_run.py` 解析 |
| `tools/scenarios/door-chain-two.window.json` | 真实产物离线快照：从 `analysis/traces/case-door-chain-two.frames.jsonl` 抽 f1200–f2100 六字段（901 行），供无 Mesen 环境下复跑断言 |
| `tools/scenarios/check_door_chain.py` | 逐帧断言器（P1–P7）+ 两腿读入 + `run-emu`/`run-rust`/`all` |
| `tools/tests/test_door_chain_scenario.py` | pytest 契约 14 条：DSL 可解析、真实产物 PASS、P1–P7 各一条负例、Rust 腿旧形态必红、位序契约 |
| 本文件 | 入口、矩阵、红绿证据、边界 |

## 2. 入口

```bash
# 模拟器腿（Mesen2，约 46s）：跑场景 → 断言（窗口/落房帧逐帧 == 规格 §2.2）
python3 tools/scenarios/check_door_chain.py run-emu

# Rust 腿：inputlog → game-shell-pc 脚本 → headless 2100 帧 → 断言（帧号允许 ±4，值必须对）
python3 tools/scenarios/check_door_chain.py run-rust

# 两腿顺序跑（评审/CI 建议只跑这一条）
python3 tools/scenarios/check_door_chain.py all

# 只断言已有产物（无模拟器/无二进制时）
python3 tools/scenarios/check_door_chain.py emu-trace analysis/traces/case-door-chain-two.frames.jsonl --strict-frames
python3 tools/scenarios/check_door_chain.py rust-csv /tmp/door-chain-rust.csv

# pytest 契约（0.3s，不需要模拟器）
python3 -m pytest tools/tests/test_door_chain_scenario.py -q
```

`check_door_chain.py --help` 对每个子命令有说明；场景本体靠 `tools/scenario_run.py run <path>`
驱动（本场景路径在 `tools/scenarios/`，runner 接受任意路径，不污染 `oracle/scenarios/`）。

## 3. 实测读数（2026-11-28，HEAD 含 #154 修复）

| 腿 | 门窗口（`$56≠0`） | 落房帧（`$5A<0xF0`） | 首段 `$56=0x81` | 窗内 `$57` | 断言 |
|---|---|---|---|---|---|
| Mesen2（真机 trace） | (1553, 1732) / (1884, 2063) | f1572 / f1903 | 18 / 18 帧 | 1 / 4 | `[PASS] emu`（strict） |
| Rust（game-shell-pc） | (1552, 1731) / (1881, 2059) | f1571 / f1900 | 18 / 18 帧 | 1 / 4 | `[PASS] rust`（±4） |

- emu 腿逐值 = 规格 §2.2（含 f1552 `$56=0`、f1571 `=1`、f1572 `$5A=0x24/$50=6`、
  f1902 `=1/$57=4`、f1903 `$5A=0x18/$50=7`、f2064 `=0`）。
- 两腿帧号系统性差 1–3 帧（门进/出门相位，属已知残差），所以 Rust 腿用结构断言 + ±4 帧容差；
  `cargo test` 侧的精确相位仍由 `world/tests.rs` 的 `vertical_door_*` 三条负责。
- **Rust 腿的 inputlog→脚本必须 +1 帧**：inputlog 第 f 行 = Rust 帧 f+1 消费的输入
  （影片首帧复位被消费一拍）。实测对齐证据：inputlog f=9 START ⇒ TAS 腿 `.sched` 里
  `joy 10 10`，与 `movie_ref/movie_sched.py` 逐行一致。改这个偏移会立刻让 Rust 腿掉到
  别的房间序列（本次实施中踩过一次：窗口=0、地图格全错）。

## 4. 三层覆盖矩阵（按 #171 §3 落表，不重复计覆盖）

| 层 | 用例/产物 | 覆盖什么 | 不覆盖什么 |
|---|---|---|---|
| 单测 | `crates/legacy-core/src/world/tests.rs`：`vertical_door_while_centered_toggles_scroll_and_writes_horizontal_code`、`..._left_half_writes_left_code`、`vertical_door_not_centered_keeps_vertical_code`；+ `room_chain_right_door_passes_to_next_map_cell_and_never_returns`、`row14_right_door_matches_world_map_for_every_cell` | `$56` 方向码语义（居中竖门→1/2）、非居中保持 3/4、右门房链不回头、世界图 row14 全行落房 | 真实按键时序、房间装载窗相位、相机滚动时序 |
| L4 像素 | `case-mechanism-door-transition`、`door-negative`、`case-002-door-blue-interaction`（`shots_rust/matrix.json` 171/172） | 门开/进/换房画面与状态在采集点一致 | 门链连续两段（单场景只跨一次）、`$57` 序列 |
| 整片 TAS | `tools/tas_replay_diff.py replay --frames 4000 --range 0400-04FF`（`docs/findings/door-bidirectional.md`） | 全 4000 帧 `$56` 剩 12 帧时相差 1–2 帧、落房同序 | 零页不可比；`$56` 之外的零页变量无判据 |
| **本场景** | `tools/scenarios/door-chain-two.txt` + `check_door_chain.py`（两腿） | **连续两门**的 `$56` 分段/`$57`/落房/地图格逐帧；Rust 腿可红可绿 | 门型只有蓝门；同房连续两次进门的**自然影片路线**（整片 20000 帧内无）；无像素级断言（状态面） |

与规格 §3 相比：缺口 ①（Rust 腿无覆盖）**被本场景补上**；缺口 ②（同房连续两次进门无自然
路线）**仍是缺口**——本次用合成帧骨架在 pytest 里冻结该形态（`_rust_rows` 正例），
但没有真实影片路线；缺口 ③（只有蓝门）与 ④（无两次连续 `$57=1`）保持开放。

## 5. 改前必红（#154 修复回退）

程序：把 `crates/legacy-core/src/world/update.rs::uw_samus_enter_door` 的续步条件临时改成
`if false && …`（仅本地、不提交）→ `cargo build -p game-oracle --bin game-shell-pc` → `run-rust`。

红（修复回退）：

```
[FAIL] rust: windows=[(1552, 1731), (1881, 2060)] landings=(1571, 1900) first_seg=(18, 0) d57=[['0x1'], ['0x4']] source_room=19
  - P1 第二门 窗口内出现非法 $56 值：['0x4', '0x84']
  - P2 第二门 首段长度 0 偏离参考 18 超过 ±4
```

绿（恢复修复，`git checkout -- crates/legacy-core/src/world/update.rs` + 重建）：

```
[PASS] rust: windows=[(1552, 1731), (1881, 2059)] landings=(1571, 1900) first_seg=(18, 18) d57=[['0x1'], ['0x4']] source_room=19
```

即：旧缺陷形态（第二门 `$56=0x84` 竖滚码）在**本场景的 Rust 腿**上必红，修复后转绿；
`P1` 与 `P2` 两条断言就是这个缺陷的判据入口。

## 6. 门禁与边界

- `cargo test -p legacy-core`：lib 1198 passed / 0 failed（全仓 `cargo test -p legacy-core` 亦 0 failed）。
- `python3 gates/cli.py check`：`SUMMARY: PASS=24 FAIL=0 SKIP=3 TOLERATED=1`（12.06s，
  `ratchet:rust_test_count` 1318/1318）。
- `python3 -m pytest tools/tests/test_door_chain_scenario.py -q`：14 passed。
- 边界：本卡只动 `tools/scenarios/`、`tools/tests/` 与本文件；`crates/`、`oracle/`、
  `data/status/` 零改动（红证时的临时改动未提交、已 `git checkout` 还原）。

## 7. 风险与遗留

1. `door-chain-two.window.json` 是**真实 trace 的抽取**；trace 本身可再生
   （`analysis/traces/case-door-chain-two.frames.jsonl`，`run.json` 有 wall/head 字段）。
   若 ROM 身份或场景 DSL 变了，fixture 必须重新抽取，否则 pytest 锁的是旧字节。
2. Rust 腿帧号与 emu 腿有 1–3 帧系统性差；容差 4 是「结构断言」的边界，不是放开判据——
   相位差异的原因（门进/出门 ±1–2 帧）仍记在 `docs/findings/door-bidirectional.md` §4。
3. 同房连续两次进门的**真实影片路线**仍缺；pytest 里的合成帧骨架只能保证断言器语义正确。
4. 本场景不含像素断言；门链的画面正确性仍由 L4 三条用例承担。
