# 电梯下行换区 Y 2px：十态相位修复（#550）

## 0. 结论

`ElevatorD8BF`（换区核）里的三处 `WaitNMIPass_` 与 `init_bank2` 已挂的 3 门落在**同一连续
NMI 窗口**里；Rust 此前额外 `iter_wait()` 三次，使该迭代冻结 6 帧（FCEUX 只 3 帧），
`status 7` 迟到 3 帧，Samus 电梯移动整体滞后 → f1212 起固定 Y 差 2px。删去这三次压帧后，
`case-elev-norfair-transition` 的 f1190–1260 四路寄存器（ElevStatus/ElevY/SamusY/SamusStatus）
与 FCEUX **逐帧 0 差**。

## 1. 先红（HEAD）

命令：

```bash
python3 tools/sem.py case case-elev-norfair-transition   # Rust 腿
# emu: analysis/traces/.archive/case-elev-norfair-transition-20261212-160005/*.frames.jsonl
```

逐帧（emu 见 `w.ElevStatus/ElevY/SamusY`；Rust 见 `rust.jsonl`）：

| f | emu ElevStatus | emu SamusY | Rust ElevStatus | Rust SamusY |
|---|---|---|---|---|
| 1205 | 6 | 112 | 6 | 112 |
| 1206–1208 | 6（3 帧冻结） | 112 | 无状态行（冻结 6 帧） | — |
| 1209 | 7 | 112 | 无状态行 | — |
| 1210 | 8 | 112 | 无状态行 | — |
| 1211 | 8 | **113** | 无状态行 | — |
| 1212 | 8 | **114** | 7 | **112** |
| 1213 | 8 | 115 | 8 | 112 |
| 1214 | 8 | 116 | 8 | 113 |

⇒ f1212 差 2px、f1213+ 差 3px（固定相位落后 3 帧）。

## 2. 根因与 ROM 对照

- 换区核 `ElevatorD8BF`（`reference/seed/metroid.asm` 电梯段）：`WaitNMIPass_`（07:D8FA）、
  `ScreenOn` 内 `WaitNMIPass_`（07:D906/C447）——三次等待都在同一次 NMI 交还窗口内。
- `init_bank2`（`frame/boot.rs`）自己在同一迭代挂 **3 门**（`iter_wait` + `iter_bogged(2)`，
  `world/elevator.rs` 的 `transition_waits_three_nmi_passes` 断言）。
- 旧实现又对三处等待各压 1 门 ⇒ 6 门 = 6 帧冻结；FCEUX 实录 f1205–1208 为 3 帧（status 6×3），
  f1209 即 7、f1210 即 8、f1211 起 Y+1。

## 3. 修复

`crates/game-core/src/world/elevator.rs::elev_transition`：三处 `iter_wait()` 删除，
保留 `NMI_STATUS←1`（等待语义仍表达为「交出本拍」）；同文件测试
`transition_waits_three_nmi_passes` 的期望由 `bank_only + 3` 改为 `bank_only`，并把
「FCEUX status 6 只占 f1206–f1208」写入判据注释（#414 旧断言把「三次等待各吃 1 帧」
当事实，与 FCEUX 实录相反）。

## 4. 后绿

- 同窗口 f1190–1260：ElevStatus/ElevY/SamusY/SamusStatus **0 mismatch**；
  f1209 status7、f1210 status8、f1211 Y=113，与 emu 逐帧一致。
- `cargo test -p game-core --lib`：**1259 passed**。
- L4：`gates/cli.py l4` PASS，172 格 **21/151/0**（不变）。
- TAS 2400（`--start 28 --emu fceux`）：首分歧仍 **f484 `$0405`**（#483 后基线），不退化。

## 5. 边界

- 只改电梯换区核的帧会计与同文件测试；未引入全局 Y 补偿、未动相机/投影层。
- Rust 状态行在冻结拍（`spin 出口采样缝`）仍不产出行，属既有采样口径，非本次缺陷。
