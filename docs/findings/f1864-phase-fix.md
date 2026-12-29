# f1864 相位修复（#264）：体/尾拆分与 TailPending 尝试 + 负结果

## 1. 做了什么
- `crates/legacy-core/src/frame/tick.rs` 拆出 `main_loop_body`（RandomNumbers/CheckBankSwitch/UpdateTimer/GoMainRoutine）与 `main_loop_tail`（`inc FrameCount` + `sta NMIStatus`），`main_loop_iter` 仍=体+尾（行为等价）。
- `crates/legacy-core/src/frame/engine.rs` 尝试加 `tail_pending`：体后若 `lag_body_pred(slots, samus_run) + NMI_FIXED > FRAME_CYCLES` 则把尾挂到下一拍，下一拍只跑尾。
- **该接线已回滚**（`git checkout`）；当前树里只有“拆分”候选未保留（见 §4）。

## 2. 负结果（A 级读数）
- 干净 HEAD+1870 帧：首分歧 **f1861 `$0401` 8B（emu110/rust109）**、10/1870（`/tmp/r264c`）。
- 加 TailPending 接线后同命令：首分歧 **f1312 `$0425` 5B（emu90/rust26）**、559/1870（`/tmp/r264b`）⇒ 比基线更早，判回归。
- 原因（数值可复算）：`lag_body_pred(6,false)=14,164+6×1,782=24,856`，`+NMI_FIXED(5,100)=29,956 > FRAME_CYCLES(29,780)` ⇒ **只有 6 个活跃槽时谓词才为真**；f1312 附近（载房/满槽窗）正好 6 槽 ⇒ 尾被挂起、整页相位错；而 f1859 是 4 槽（21,292+5,100=26,392 < 29,780）⇒ 谓词为假，f1860 不会挂尾，判据 P1（f1860 FC=38 / f1861 页不前进）无法达成。

## 3. 结论
- “体+尾超帧预算”这个谓词与 #261 §3.3 设想的“按周期模型判体跨拍”**不等价**：它只区分 6 槽重帧，不区分“体完成得极晚、NMI 恰好切断尾”的事件（f1859→1860）。
- 即使保留拆分，也无法用 `lag_body_pred` 这组常数把 f1860 钉住；要做对需要 NMI 入口/体退出时刻的 cycle 直接计量（`frame/cycles.rs` 新增实测项），或按 ROM `C113/C0C5` 之间的 PC 时间窗判据。
- 本卡按可证伪规则以**否证**收口：拆分方案本身可留作结构件，但判据未找到；`crates/` 回滚到干净 HEAD，无净改动。

## 4. 复跑命令
```
python3 tools/tas_replay_diff.py replay --inputlog movies/lordtom-metroid-100p.inputlog \
  --frames 1870 --out /tmp/r264c --allow-rust-missing
```

## 7. #266 v2：emu 实测 lag 表驱动「整次跳过」

### 7.1 机制与本次补的洞
- 自 #201 起 `FrameEngine::tick_frame_with` 已有 oracle 门：`frame_index` 命中
  `tools/lag_oracle/lag-frames-full-gameplay.json`（`crates/legacy-core/src/frame/lag_oracle_table.rs`
  生成的 `LAG_FRAMES`）⇒ `oracle_lag=true`，本 tick **不跑** `main_loop_iter`（因此不跑
  `UpdateWorld`、也不 inc `FrameCount`），NMI 尾与门收口照旧。默认 `lag_oracle=None`，
  只有重放该 movie 时 `enable_lag_oracle()` 显式开启。
- #266 补两处：
  1. `BootPhase::AwaitNmi` 的唤醒拍此前**直接调用** `main_loop_iter`，绕过 oracle 门——
     已加 `if !self.oracle_lag`（与 `MainLoop` 臂同门）。
  2. 空表 fail-loud：`tick_frame_with` 里 `lag_oracle` 为 `Some` 但表为空时 panic；
     TAS 侧 `--lag-oracle` 指向不存在的文件已在 tool 层 `FAIL: --lag-oracle 表文件不存在`
     （实测，rc 非 0）。

### 7.2 读数
| 场景 | 命令 | 首分歧 | f1864 页（`$0400-$04FF`） |
|---|---|---|---|
| 红（不开表） | `replay --frames 1870 --range 0400-04ff --allow-rust-missing` | f1861 `$0401` 8B | `diff_bytes=7` |
| 绿（开表） | 同上 + `--lag-oracle tools/lag_oracle/lag-frames-full-gameplay.json` | **f1904 `$0431` 4B** | `equal=true`（sha 相等） |

- 2400 帧（开表）：首分歧 f1904 `$0431` 4B、分歧 493/2366 ⇒ 「不早于 f1904」成立。
- 窗内 lag 帧页相等率（≤2400）：表内帧 13 个；可比对 5（`rust_missing_frames` 8）；
  相等 1（f1860）、不等 4（f1904/f1928/f2138/f2348）⇒ **1/13=7.7%（可比口径 1/5=20%）**。
  说明「整次跳过」只对齐了 f1860 这一拍；f1904 起仍有 4B 差，与 #261 记的
  `$0431` 族同源，不是本门引入。
- 全片 120540 帧的 107 个 lag 帧相等率：见 7.3（跑完回填）。

### 7.3 全片取样（已测窗口 + 未测区间，B 级）

整片 120540 帧的 emu 腿在默认 `--timeout 600` 下于 f36604 截断（fail-loud：缺帧 83937）；
`--timeout 3000` 重跑跑到 emu 腿完成后，rust 腿状态文件（>2.3GB）在本机 OOM 中断，
未产出 report。因此**全片 107 帧相等率未取得**，如实列遗留项；下面是可复跑的已测窗口：

- 窗口 `--frames 36000 --range 0400-04ff --lag-oracle ...`：首分歧 **f1904 `$0431` 4B**、
  分歧 34062/35935。
- lag 表内帧 ≤36000：**29** 个（总表 108，其中 gameplay 107）。
  - 可比对 20 个，页相等 **2** 个（f32、f1860），比值 2/20=10%。
  - 其余 9 个在 Rust 行簿记中缺行（`rust_missing_frames`；整次跳过拍无 spin 出口行），
    不是页面不相等。
- 只看首分歧之前（f<1904）：表内帧 9 个 = 2 可比（f32、f1860，**均相等**）+ 7 个 rust 缺行。
  ⇒ 跳过生效且不引入页面差；f1904 之后所有帧全页差是既有 `$0431` 相位差（#261），
  与 lag 门无关（这些帧即便不是 lag 帧也差）。

复跑命令：
```
python3 tools/tas_replay_diff.py replay --inputlog movies/lordtom-metroid-100p.inputlog \
  --frames 36000 --out /tmp/r266w --allow-rust-missing \
  --lag-oracle tools/lag_oracle/lag-frames-full-gameplay.json --range 0400-04ff
```

### 7.4 结论
- 本卡判据达成：f1864 页 emu==rust、f1864 不再是首差异、2400 帧首分歧 f1904（不早于）、
  表缺失/空表 fail-loud。
- 但「表内帧全等于 emu」**不成立**：lag 表只标出「哪拍该跳过」，不解决跳过之后
  `$0431` 族的 4B/8B 差（#261/#264 已定层为 NMI 入口 cycle 计量与后续相位卡）。
  这是如实边界，不是本卡回归。
