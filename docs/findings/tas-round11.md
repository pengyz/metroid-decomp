# TAS 第七轮：f1658 `$0426` 修复（UpdateEnemy_Resting 清错字段）

> 卡：#176「f1658 `$0426` 修复实现（按 #172 规格，首分歧后移）」。
> 规格：[docs/spec/f1658-fix-plan.md](../spec/f1658-fix-plan.md)（#172，**提交时仍为未跟踪文件**）。
> 结论：首分歧 **f1658 `$0426`（emu 0 / rust 0x11，1 B）→ f1861 `$0401`（8 B）**，与规格 §6 的帧号、字段、8 字节表**逐值一致**。

## 0. 结论

| 项 | 修前（round9 `163019a0`） | 修后（本轮） |
|---|---|---|
| `first_divergence` | `f1658 $0426` offset 38，emu 0 / rust 17，1 B | `f1861 $0401` offset 1，emu 110 / rust 109，8 B |
| 分歧帧数（2400 帧窗口） | —（round9 用 4000 帧窗口，2410/4000） | 536/2400（比较 2368 帧） |
| 原因 | `enemy_resting` 把 `movementInstrIndex` 清到 `$0407`（speedSubPixelX），`$0406` 残留 0x11 | 一行改为清 `$0406` |

修后下一处首分歧 `f1861 $0401` 不在本卡范围（规格 §7 预登记，属 #169 机制候选 C1 同族，`InitEnemyMotion 07:F81A-07:F839`），另开卡。

## 1. 改前必红（A）

ROM 依据（规格 §3.3，逐字节核过）：

```
07:F3C4  A9 00        lda #$00
07:F3C6  9D 01 6B     sta EnsExtra.0.status,x
07:F3C9  9D 06 04     sta Ens.0.movementInstrIndex,x   ← 本卡字段（$0406）
07:F3CC  9D 0A 04     sta Ens.0.data0A,x
07:F3CF  20 B9 F6     jsr EnemyForceSpeed
```

`ctwrite` 探针记到 `pc=F3CC` 是**写后 PC**（三字节 `sta` 在 `F3C9`），规格 §3.2 已写明该口径。

红灯测试（`crates/legacy-core/src/enemy/framework.rs::tests_f1658_resting_clear`）：

```
$ cargo test -p legacy-core --lib tests_f1658_resting_clear
test enemy::framework::tests_f1658_resting_clear::resting_clears_movement_instr_index_not_subpixel_x ... FAILED
  assertion `left == right` failed: 07:F3C9 必须清 $0406
    left: 17
   right: 0
test enemy::framework::tests_f1658_resting_clear::resting_bit6_set_clears_neither ... ok
test result: FAILED. 1 passed; 1 failed
```

两条测试的判别语义：

- `resting_clears_movement_instr_index_not_subpixel_x`：`data05 bit6=0`（30fps 标 clear）⇒ 必须清 `$0406`，且**不得**动 `$0407`（`speedSubPixelX` 保持预置的 `0x2A`）。
- `resting_bit6_set_clears_neither`：`bit6=1`（30fps 节拍跳过）⇒ 两个字段都不动。

## 2. 一行修复（最小变更）

`crates/legacy-core/src/enemy/framework.rs`（`enemy_resting` 内，`d & 0x40 == 0` 分支）：

```diff
-        mem.enemy(slot_of(x)).set_speed_subpixel_x(0); // movementInstrIndex←0
+        mem.enemy(slot_of(x)).set_data06(0); // movementInstrIndex←0（07:F3C9 `9D 06 04`；不是 $0407）
```

件序、其它字段写入、`enemy_react_to_projectile`/`choose_enemy_ai` 调用顺序均未改（对照规格 §5.1 一行对一行）。

绿灯：

```
$ cargo test -p legacy-core --lib tests_f1658_resting_clear
test result: ok. 2 passed; 0 failed
$ cargo test -p legacy-core
... passed=1227 failed=0
```

## 3. TAS 复验（A）

```
$ cargo build -p game-shell-pc
$ python3 tools/tas_replay_diff.py replay \
    --inputlog movies/lordtom-metroid-100p.inputlog \
    --frames 2400 --out /tmp/r176 --allow-rust-missing
分歧帧 536/2400（比较 2368 帧）；首分歧
{'frame': 1861, 'field': '$0401', 'offset': 1, 'emu': 110, 'rust': 109, 'diff_bytes': 8}
```

> **口径（复核提醒）**：这条读数**带 `--allow-rust-missing`**。`replay` 默认 fail-loud，
> 不带该标志会因 `rust 腿 32/2400 帧未 tick（前 8: [2,4,5,6,11,12,13,21]）`直接拒跑；
> 引用本卡读数时请连同这个标志一起写。

`report.json`：

- `compare.coverage_note`：`判等覆盖 2368/2400 帧，rust 缺 32 帧（前 5: [2, 4, 5, 6, 11]）`；
- `frames[1861]`：`diff_bytes=8`、`first_field=$0401`、两侧 `joy=0x01`、sha emu `75322f18…` / rust `c2998902…`。

逐字节复核（emu `w.ens` 与 rust `zp`/`iram` 同址，单位 = 十六进制）：

| 地址 | emu | rust | 规格 §6 预测 |
|---|---|---|---|
| `$0401` | `6E` (110) | `6D` (109) | 6E/6D ✅ |
| `$0405` | `1A` (26) | `5A` (90) | 1A/5A ✅ |
| `$0421` | `65` (101) | `66` (102) | 65/66 ✅ |
| `$0425` | `1E` (30) | `5E` (94) | 1E/5E ✅ |
| `$0431` | `97` (151) | `96` (150) | 97/96 ✅ |
| `$0435` | `5A` (90) | `1A` (26) | 5A/1A ✅ |
| `$0445` | `18` (24) | `58` (88) | 18/58 ✅ |
| `$0455` | `58` (88) | `18` (24) | 58/18 ✅ |

8 字节全中 ⇒ **规格 §6 的预测成立**（f1658 不再差、下一处首分歧为 f1861 `$0401`）。`$0405/$0425/$0435/$0455` 是 `data05` 的镜像对（槽 4/5 的 bit6 相位相反），`$0401` 是 `Ens.0.y` 差 1 px——与规格 §7 归因一致：`InitEnemyMotion` 的 y 轴力相位，另卡。

## 4. 门禁

```
$ python3 gates/cli.py check
SUMMARY: PASS=24 FAIL=0 SKIP=3 TOLERATED=1
CHECK: PASS（10.44s）
```

- 唯一 WARN：`ratchet:rust_test_count 基线 1318 / 现值 1320 —— PENDING`。`data/status/baselines/` 不在本卡 writeScope，按 #165/#168 先例留给后续卡（新增 2 条净测试：`resting_clears_movement_instr_index_not_subpixel_x`、`resting_bit6_set_clears_neither`）。
- L4：`python3 tools/l4_diff_run.py run-all` 的读数见 §5（跑在 commit 之后的干净树上，矩阵 `dirty=None`）。

## 5. L4 读数（commit 后干净树）

```
$ python3 tools/l4_diff_run.py run-all          # EXIT=1：唯一 diff 为既有格，非新增
用例 21 · 采集点格 172（分母=用例×采集点总数，含 blocked 0）
match 171 · diff 1 · blocked 0 ｜ pass 171/172
```

`shots_rust/matrix.json`：`head=6a0892991762445a56416a3d4bb6beecd13eeff8`（=本卡 commit）、
`at=2026-11-27T20:57:42Z`、`cases_total=21 / cells_total=172 / match=171 / diff=1 / blocked=0`。
唯一非 match 格：`case-mechanism-input-conflict` f674 `c674`，84 px / 61440（与 round10 同格同值；
#6 已定谳为载房窗精灵页切写的背景面）⇒ **无新增视觉回归**。

`run-all` 退出码 1 是「未全 match」的既有语义（该既有 diff 格一直计入分母），不是本卡引入的失败。

## 6. 下一候选（不在本卡修）

`f1861 $0401`（`Ens.0.y`，8 B）——规格 §7 已给出归因方向：`InitEnemyMotion 07:F81A-07:F839`（y 轴力/`speedSubPixelY` 清零），属 #169 机制候选 C1 同族。本卡只登记，不扩范围。

## 7. 复跑清单

```bash
cargo test -p legacy-core --lib tests_f1658_resting_clear          # 2 passed
cargo test -p legacy-core                                          # 1227 passed / 0 failed
cargo build -p game-shell-pc
python3 tools/tas_replay_diff.py replay \
  --inputlog movies/lordtom-metroid-100p.inputlog \
  --frames 2400 --out /tmp/r176 --allow-rust-missing             # 首分歧 f1861 $0401 8B
python3 gates/cli.py check                                       # PASS=24
python3 tools/l4_diff_run.py run-all                             # 21/172 · 171/1/0
```

## 8. 证据指针

| 结论 | 指针 |
|---|---|
| ROM 清 `$0406` 的指令 | `refs/m1disasm/SRC/prg7_engine.asm` 07:F3C4–07:F3CF（`9D 06 04` @ F3C9） |
| 修复点 | `crates/legacy-core/src/enemy/framework.rs`（`enemy_resting`，原 `set_speed_subpixel_x(0)` 行） |
| 红灯/绿灯 | `framework.rs::tests_f1658_resting_clear`（2 条） |
| TAS 复验 | `/tmp/r176/report.json`（首分歧 f1861 `$0401`，`diff_bytes=8`） |
| 规格 | `docs/spec/f1658-fix-plan.md` §3.3/§5.1/§6（#172，未跟踪） |
| 上一轮基线 | `docs/findings/tas-round10.md`（f1658 `$0426` 1 B） |
