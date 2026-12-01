# f1864 相位修复（#264）：体/尾拆分与 TailPending 尝试 + 负结果

## 1. 做了什么
- `crates/game-core/src/frame/tick.rs` 拆出 `main_loop_body`（RandomNumbers/CheckBankSwitch/UpdateTimer/GoMainRoutine）与 `main_loop_tail`（`inc FrameCount` + `sta NMIStatus`），`main_loop_iter` 仍=体+尾（行为等价）。
- `crates/game-core/src/frame/engine.rs` 尝试加 `tail_pending`：体后若 `lag_body_pred(slots, samus_run) + NMI_FIXED > FRAME_CYCLES` 则把尾挂到下一拍，下一拍只跑尾。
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
