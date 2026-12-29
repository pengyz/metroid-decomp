# TAS round9：f1575 `$0410` 4B 修复与账面残差（#170）

- 任务：`tsk_01M8F602573X899W9PE689`（#170），按 `docs/spec/f1575-fix-plan.md`（#166 规格）实现。
- 结论先行：**f1575 `$0410` 的 4B 相位差已消除**（f1574–f1577 帧内 hash 两侧逐帧相等），首分歧后移到 **f1658 `$0426`**；该新首分歧是**本卡之前就存在**的敌人 AI 初始化缺口，被 `$0410` 掩盖，不是本卡引入。规格 §6 的 **P3 预测（「首分歧后移到 ≥f1906 的下一载房窗」）被否证**，按卡面第 5 条如实交。

## 0. 一句话链路

房 `$18` 的载房工作量 `work` 决定掉帧窗长度：`dropped=((28454+work)/29780).max(1)`。
`work=55308` ⇒ 2 帧（Rust 旧形，丢 1572/1573）；`work=60886` ⇒ 3 帧（emu 实录，丢 1572/1573/1575）。
差 5578 = ROW 1932 + SHELL 1822 + C4 1824（#164 §2 的三块闭环）。

## 1. 改前必红（先红后绿）

新增 `crates/legacy-core/src/world/room_draw.rs::tests_f1575_window`，**改前**跑：

```
cargo test -q -p legacy-core --lib tests_f1575_window
→ world::room_draw::tests_f1575_window::room18_load_work_reaches_three_frame_threshold --- FAILED
  assertion `left == right` failed: 房 $18 的 work 必须正好 60886（#164 §2 三块 1932+1822+1824 的闭环）
  left: 57132
 right: 60886
```

（`57132` 是「140 元 tile 全走全径」的上界；实测 55308 = 57132 − 1824，即 4 个对象被守卫停画。）

三块落地后：

```
cargo test -q -p legacy-core --lib tests_f1575_window
→ test result: ok. 3 passed; 0 failed
```

## 2. 改动（三块，均在 `crates/legacy-core/src/frame/cycles.rs` + `world/room_load.rs`）

| 块 | 旧值 | 新值 | 依据 |
|---|---|---|---|
| ROW | `ship(model, residual::ROW)` = 30 | `model_draw_struct_row()` = **72** | `DrawStructRow` 逐条 asm 重建；46 行 ×42 = **1932** |
| SHELL | `legacy::SHELL` = 1300 | `LOAD_SHELL_MODELED 2706` + `LOAD_SHELL_UNATTRIBUTED 416` = **3122** | 2706 = 1300+1406（`DeleteOffscreenRoomSprites`+`ScanForItems`+指针段）；416 是**无模型支撑的闭环反推**，单独登记 |
| C4 | 不存在 | `LOAD_C4_UNMODELED = 1824` | 结构流上界与实测之差：4 个对象行/元 tile 被 `metatile_out_of_bounds` 停画，emu 仍付周期；`setup_room` 每载房加一次 |

- 删 `residual::ROW`（-42）：模型已采纳，不再是「差额」；`UNEXPLAINED` 5→4 条，`residuals_are_registered` 同步。
- 新增测试：`row_cost_adopts_asm_model`（`(LOAD_ROW-30)*46==1932`）、`shell_split_is_explicit`（2706==1300+1406、3122==2706+416）、`c4_is_registered_as_constant`（1824）。
- **不改**：`LOAD_BASE_CYCLES=28454`、判等阈值、任何房间/帧特判（卡面禁忌）。

算术闭环（测试 `three_block_deltas_match_164` 钉住）：`55308+1932+1822+1824=60886`，`(28454+60886)/29780=3`。

## 3. TAS 前后（A 级，同命令同帧集）

命令：

```
python3 tools/tas_replay_diff.py replay \
  --inputlog movies/lordtom-metroid-100p.inputlog --frames 4000 \
  --range 0400-04FF --allow-rust-missing --out /tmp/r170
```

| 项 | 改前（`/tmp/r165`，HEAD ec145a41） | 改后（`/tmp/r170`） |
|---|---|---|
| 首分歧 | `f1575 $0410` offset16 emu155 / rust154 diff4 | **`f1658 $0426` offset38 emu0 / rust17 diff1** |
| f1575 帧内 hash | rust ≠ emu | `1d21f392…` = `1d21f392…`（相等） |
| f1576 帧内 hash | rust ≠ emu | `e04a8643…` = `e04a8643…`（相等） |
| 分歧帧数 | 2410 / 4000 | 2337 / 4000 |

§6 预测逐条：

- **P1 成立**：f1575 不再有 `$0410` 差异。
- **P2 成立**：f1576 两侧 hash 相等（`e04a8643…`）。
- **P3 否证**：首分歧没有后移到「下一载房窗 ≥f1906」，而是出现在 **f1658 `$0426`**。
- **P4 未触发**：`dropped` 确为 3（见 §2 测试）。

## 4. 新首分歧 `f1658 $0426` 的归因（不是本卡引入）

`$0426` = 敌槽 2 的 `Ens+6`，即 `chunkyExplosionTimer`/`speedSubPixelY` 共址字节。

| 帧 | emu `$0425`(data05) | emu `$0426` | rust `$0425` | rust `$0426` |
|---|---|---|---|---|
| 1657 | `0x56` | `0x11` | `0x56` | `0x11` |
| 1658 | `0x1E` | **`0x00`** | `0x1E` | **`0x11`** |

- 两侧 `data05` 同步 `0x56→0x1E`（bit6 30fps 门翻转），**只有 `$0426` 分叉**：emu 清零、Rust 保持 17。
- 改前就分叉：`/tmp/r165` 的 rust 侧 f1658 也是 `$0426=0x11`、emu 侧同为 0（当时 `data05` 还有 `0x5E` 的 1 帧滞后，被这条差异一起掩盖）。
- ROM 侧唯一「清零」写点：`InitEnemyMotion`（`07:F81A-07:F839`）在敌型「用加速度/速度/子像素」时 `sta Ens.0.speedSubPixelY,x`（即 `$0406`）；Rust 对应在 `enemy/framework.rs:93-95`（`enemy_facing[type] & 0x40` 分支里 `set_data06(0)`）。⇒ 分叉点是**该帧这一支 AI 初始化在 Rust 侧没有跑到**（或跑在另一帧），属敌人 AI 初始化面，与本卡的载房常量无关。
- 结论：这是「被掩盖的既有残差」，与 #152 交付时 `$0410` 被 `$0406` 掩盖同型。建议另开卡（暂记 `$0426` AI-init 族）。

## 5. 门禁与回归

| 项 | 读数 |
|---|---|
| `cargo test -p legacy-core` | **1198 passed / 0 failed** |
| `gates/cli.py check` | **PASS=24 FAIL=0 SKIP=3 TOLERATED=1**（13.75s） |
| `tools/l4_diff_run.py run-all` | 21 案 / 172 格：**match 171 / diff 1 / blocked 0**；唯一 diff 仍是 `case-mechanism-input-conflict` f674 84px（既有背景面） |
| 边界 | 只动 `crates/legacy-core/src/{frame/cycles.rs, world/room_load.rs, world/room_draw.rs}` + 本文件；`tools/`、`oracle/`、`data/` 零改动 |

## 6. 已知风险 / 未覆盖（如实登记）

1. **`room45` 的降帧副作用**：`work` 常量是全局抬升（SHELL +1822、C4 +1824 对每个载房都加；ROW 按行加）。既有校准点 `(30766, 1, "room45")` 是 emu 实录，但测试里的 work 字面量**不会随常量重算**——按新常量，room45 的 work 至少 +3646 ⇒ `(28454+34412)/29780=2`，窗口会从 1 帧翻成 2 帧，与 emu 实录冲突。本次 L4 172 格与 TAS 4000 帧都未覆盖 room45，故未被门禁捕获；需要一张专门卡用 room45 帧窗实测后再决定是给 C4/SHELL 加**按房条件**还是修正 416。
2. `LOAD_SHELL_UNATTRIBUTED=416` 仍是无模型支撑的闭环反推值（#164 §3.2 三条未证来源），拿到周期级 Mesen trace 后应归因或删除。
3. `tests_f1575_window` 只钉「房 `$18` 达到 3 帧门槛」与三块算术，不验证窗内逐帧相位（规格 §5.3 接受 `iter_bogged(3)` 与 emu「停/跑交错」同窗末不同窗内）。
4. f1658 `$0426` 族未修（超出本卡写面与规格），留作后续卡。
5. `ratchet:rust_test_count` 基线 1300 / 现值 1318 的 PENDING WARN：`data/status/baselines/` 不在本卡 writeScope，按 #165 先例留后续卡上调。

## 7. 复跑清单

```bash
cargo test -q -p legacy-core --lib tests_f1575_window           # 3 passed
cargo test -q -p legacy-core                                     # 1198 passed
cargo build -p game-shell-pc
python3 tools/tas_replay_diff.py replay --inputlog movies/lordtom-metroid-100p.inputlog \
  --frames 4000 --range 0400-04FF --allow-rust-missing --out /tmp/r170
python3 tools/l4_diff_run.py run-all
python3 gates/cli.py check
```

## 8. 证据指针

- 规格：`docs/spec/f1575-fix-plan.md`（§5.2 三块 / §5.3 窗形 / §6 预测）
- 计数来源：`docs/findings/room-sweep-fixture-phase.md:58`（room18 work=55308）
- 改前 TAS：`/tmp/r165/report.json`；改后：`/tmp/r170/report.json`（`compare.frames[*].sha256_emu/rust`）
- 逐字节对照：`/tmp/r170/emu-traces/tas-lordtom-metroid-100p-4000.frames.jsonl`（`w.ens`）与 `/tmp/r170/rust.state.jsonl`（`w.iram`，取址 `$0400+off−$0100`）
- ROM：`refs/m1disasm/SRC/prg7_engine.asm:11635`（`sta Ens.0.speedSubPixelY,x`）、`:6134-6156`（DrawEnemy place==1 的 `inc`/死亡）
