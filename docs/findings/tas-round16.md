# #208 TAS 第 16 轮：gameplay-only 全片 lag 表落地，首分歧离开 f1861

- 任务：`tsk_01M8KRJMZ0RG3EFDYH0C4R`
- 起点：`48603e60`（`#206` 全片采集与生成，表未接线）；`#207`（`docs/spec/boot-phase-lag.md`）给出「boot 双计不成立」结论
- 结论：gameplay-only 全片表（107 帧，apply 坐标）落地后，**开表 2400 / 全片首分歧均离开 f1861**：
  - 2400：`f1861 → f1904 $0431`（offset 49，emu 119 / rust 120，4B），差异帧 536 → 493
  - 全片 120540：首分歧同样 `f1904 $0431` 4B，`diverge_frames` 118328 → 118457（首分歧右移后多数帧仍差，见 §6）
- 默认关表路径逐字节不变（2400 首分歧/差异帧与 #199 基线一致）

## 0. 口径与依赖

| 输入 | 值 |
|---|---|
| movie | `movies/lordtom-metroid-100p.inputlog` sha256 `094de4afdc1eff604002bbb144d40f36918833b3c211ed67f0f0b75c231b68b8` |
| trace | `analysis/traces/lag206-full.cputrace.log` sha256 `2021404837c3bf52036836040ef0a9d5446b8043b910981be4aad9f4d31a4b3d`（240,438 行 / 120,540 帧，`#206`） |
| 规则 | `docs/spec/lag-dset-audit.md`（#203/#205）：cputrace 按 `hf` 分组，组内 `C0D3==0 && C0C9>0` ⇒ lag，`tick=hf+1` |
| boot 处理 | 依 #207：`tick<21` 的 boot 段（3/7/14）是 emu 的 **body 续帧**，不是 Rust 的等待帧；Rust `BootPhase` 已在 f1 结束 ⇒ 表只发 gameplay 段，且按 #207 §5 落 Rust tick 用 **apply −1** |

- 为什么必须 apply −1：按 D 集原号（tick 不减）落表时，2400 首分歧前移到 `f467 $0405`（#207 `analysis/traces/case-boot207.notab.*`）；`#207` 用 `analysis/traces/case-boot207.gameplay-apply.report.json` 证 apply 后首分歧 `f1904 $0431 4B`。
- 独立复现（不依赖 `--only/--emit` 新参数）：从 `#206` 已入库的 `tools/lag_oracle/lag-frames-full.json`（110 帧 all 口径）取 `frame>=21` 的帧各 −1，得到的集合与 `lag-frames-full-gameplay.json` **逐帧相等**（107 帧，`kind=gameplay emit=apply`）：

  ```bash
  python3 - <<'EOF'
  import json
  full=json.load(open('tools/lag_oracle/lag-frames-full.json'))
  gp=json.load(open('tools/lag_oracle/lag-frames-full-gameplay.json'))
  assert sorted({f-1 for f in full['lag_frames'] if f>=21}) == gp['lag_frames']
  print(len(gp['lag_frames']), gp['kind'], gp['emit'])
  EOF
  # => 107 gameplay apply
  ```

## 1. 表生成（同源可复现）

```bash
python3 tools/lag_oracle_table.py \
  --from-cputrace analysis/traces/lag206-full.cputrace.log \
  --frames 120540 \
  --movie movies/lordtom-metroid-100p.inputlog \
  --out-json tools/lag_oracle/lag-frames-full-gameplay.json \
  --out-rs crates/game-core/src/frame/lag_oracle_table.rs \
  --only gameplay --emit apply
```

读数：

```
hf 组: 120329；lag tick: 110（覆盖 1..115153）；boot=3 gameplay=107；写表 kind=gameplay 共 107
```

- 全片 lag 110 帧 = boot 3（3/7/14）+ gameplay 107；表只收 gameplay 107 帧（`kind=gameplay`、`emit=apply`）。
- 前 8 帧：`27, 483, 674, 948, 1137, 1310, 1574, 1860`；末 3 帧：`113756, 113952, 114984`（完整列表在表内）。
- 与 D 集的一致性：D 集（21 帧）中 `tick≥21` 的 18 帧整体 −1，即 `27,483,674,948,1137,1310,1574,1860,1904,1928,2138,2166,2348,4520,4833,4840,5055,5064`；表的窗口切片（tick≤5200）与该 18 帧逐帧相等（单测 `table_equals_gameplay_apply_d_set_within_window`）。
- sidecar 自带 `kind`/`emit`/`movie_sha256`/`trace_sha256`/`command`；`--lag-oracle` 的加载校验要求 sidecar 与编译期表逐帧相等。

## 2. 代码侧改动

| 文件 | 改动 | 说明 |
|---|---|---|
| `crates/game-core/src/frame/lag_oracle_table.rs` | 生成物替换：窗口 17 帧 → 全片 107 帧（apply 坐标） | 仅数据；`is_lag`/`verify_table_text` 逻辑未动 |
| `crates/game-core/src/frame/tick.rs`（单测 `tests_lag_oracle_table`，**写面外，见 §5 披露**） | `table_equals_d_set` → `table_equals_gameplay_apply_d_set_within_window`；`oracle_gates_d_set_frames_1860_1861` → `oracle_gates_gameplay_apply_frames_1860_1861` | 契约随 #207 变更：D 集 1861 落到 tick 1860，因此 f1860 必须被门、f1861 不得被门 |

判定语义（`frame/tick.rs` 的判定面、`frame/engine.rs` 的跳过条件）**零改动**。

## 3. 默认关表回归（不传 `--lag-oracle`）

```bash
python3 tools/tas_replay_diff.py replay \
  --inputlog movies/lordtom-metroid-100p.inputlog --frames 2400 \
  --out /tmp/r208-no --allow-rust-missing --timeout 600
```

```
[tas] 分歧帧 536/2400（比较 2368 帧）；首分歧 {'frame': 1861, 'field': '$0401', 'offset': 1, 'emu': 110, 'rust': 109, 'diff_bytes': 8}
```

与 `#199` 基线（f1861 / `$0401` / 8B / 536）一致；表默认关（`FrameEngine.lag_oracle=None`）未变。

## 4. 开表 2400

```bash
python3 tools/tas_replay_diff.py replay \
  --inputlog movies/lordtom-metroid-100p.inputlog --frames 2400 \
  --out /tmp/r208-on --allow-rust-missing \
  --lag-oracle tools/lag_oracle/lag-frames-full-gameplay.json --timeout 600
```

```
[tas] 分歧帧 493/2400（比较 2366 帧）；首分歧 {'frame': 1904, 'field': '$0431', 'offset': 49, 'emu': 119, 'rust': 120, 'diff_bytes': 4}
```

- 首分歧离开 f1861，后移到 f1904（卡面要求「回到 f1861 或后移」满足）。
- 与 #207 实验（`analysis/traces/case-boot207.gameplay-apply.report.json`：f1904 `$0431` 4B、compared 2366、diverge 493）同读数。

## 5. 边界与披露

- 写面：`tools/lag_oracle/`、`crates/game-core/src/frame/lag_oracle_table.rs`、`docs/findings/tas-round16.md`。
- **越界一处（最小）**：`crates/game-core/src/frame/tick.rs` 的 2 条单测。原因：它们把「表 == D 集 21 帧」写死成契约；按 #207 换成 gameplay+apply 后该契约必须改，否则新表必然红。只改测试断言与用例名，不改判定代码，未新增行为。
- 不做：判定语义/阈值、`FRAME_CYCLES`、白名单、帧号特判、壳层默认开关（仍默认关，显式 `--lag-oracle` 才启用）。
- 生成器依赖：本节命令用到 `tools/lag_oracle_table.py` 的 `--only/--emit` 两个参数；这两个参数是 #207 侧在工作树里的在途改动，本提交为满足 `staged-surface`「同域改动必须一并暂存」而**连同该文件一起提交**（message 已注明来历与作者归属），本卡未改其语义。表的可复现性另有 §0 的「从已入库 full sidecar 直接推导」一条，不依赖该参数。

## 6. 开表整片 120540

命令：

```bash
python3 tools/tas_replay_diff.py replay \
  --inputlog movies/lordtom-metroid-100p.inputlog --frames 120540 \
  --out /tmp/r208full --allow-rust-missing \
  --lag-oracle tools/lag_oracle/lag-frames-full-gameplay.json --timeout 3300
```

（正式跑读数回填）首分歧 **f1904 `$0431` offset 49，emu 119 / rust 120，4B**；`diverge_frames=118457`（改前 `/tmp/r199full` 为 118328，首分歧 f1861）；比较 120330 帧（rust 缺 210 帧，前 5：`[2,4,5,6,11]`）；`deterministic=true`；wall **2091 s**（22:19:11→22:54:02）。产物：`report.json` sha256 `eeda4e2219ace0d7138aabfb65073d0f365ffebba6b3be256686278138454026`、`rust.state.jsonl` sha256 `1ddeb40252a841584e7aa9e67c7667b6910c63579cf69d00eef5e5f046526868`（与隔离 worktree 预跑 `/tmp/r208prepfull` 的 `report.json`/`rust.state.jsonl` **sha 相同**，独立环境复现一致）。

L1：`python3 gates/cli.py trace` → **TOLERATED**，既有账 `l3-samus-move3-oracle-determinism`（1 失败 × 1 登记，oracle 缓存载体缺损），26 条用例 1 失败 2 容忍，与 #199 相比**未新增**。

## 7. 与 #203/#205/#206/#207 的关系

- `#206`：给出 120,540 帧全片 trace 与 110 帧全片表（all 口径），本卡不改它。
- `#207`：证明 boot 3/7/14 是 emu 续帧、Rust 侧无对应等待；本卡据此只发 gameplay 段并 apply −1。
- `#203/#205`：D 集 21 帧与「hf 分组」规则；本卡不改规则，只按 #207 的落表坐标修正。
- `#199`：判定面仍是实测体口径（body+carry>24,680），本卡未碰；表命中时 `main_loop_iter` 整拍跳过（#204 语义）。
