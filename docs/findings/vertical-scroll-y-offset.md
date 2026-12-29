# 竖滚后 Y 坐标错位：复现、层判定与指针（#546，2026-12-12）

> 结论：**可复现**。竖滚（电梯房换区）后 `Samus.y`（`$030D`）与 `Elevator.y`（`$032D`）
> 与 FCEUX 差 **2px**、并整窗保持；误差在**世界 Y / 电梯十态相位**这一层，不是相机换算、
> 也不是 OAM 投影。根因指向 `Elevator.status` 6→7→8 的段相位（与 #414 未决的
> 「电梯 1 帧相位」同源），本卡时间盒内未做修复。

## 1. 复现

- 用例：`cases/case-elev-norfair-transition.txt`（`snapshot none`，f900 fixture 合成电梯对象、
  f920 把 Samus 摆到台面，f960–1560 `hold down` 骑梯下行并换区）。
- 两侧：
  - emu：`analysis/traces/.archive/case-elev-norfair-transition-20261212-160005/case-elev-norfair-transition.frames.jsonl`
    （Mesen，1600 帧；`watch` 含 `SamusY/SamusX/ElevY/ElevX/ElevStatus`）。
  - Rust：`--schedule <同展开 sched> --state-out /tmp/r546/rust.state.jsonl`
    （`rust_screenshot`，1580 行 spin 出口采样；`$030D`/`$0320` 等从 `w.iram` 取，
    **索引 = addr-0x100**，不是 ×2）。
- 首分歧：**f1212**——emu `Status=8 / SamusY=114 / ElevY=133`；Rust `Status=7 / Y=112 / EY=131`。
  f1213 两侧都进 status 8，但 Y 差已固定为 2，之后每帧同步 +1，差值不再变化。

## 2. 逐帧对照（关键窗口）

| f | emu St / Y / EY | rust St / Y / EY | rust `$0310/0314/$030A/$030C/$0316` |
|---|---|---|---|
| 960 | 1 / 116 / 131 | 1 / 116 / 131 | 0 / 0 / 0 / 0 / 0 |
| 1000 | 3 / 149 / 168 | 3 / 149 / 168 | 108 / 0 / 0 / 0 / 24 |
| 1040 | 3 / 189 / 208 | 3 / 189 / 208 | 108 / 0 / 0 / 0 / 24 |
| 1200 | 3 / 109 / 128 | 3 / 109 / 128 | 108 / 0 / 0 / 1 / 24 |
| 1203 | 4 / 112 / 131 | 4 / 112 / 131 | 108 / 0 / 0 / 1 / 24 |
| 1205 | 6 / 112 / 131 | 6 / 112 / 131 | 108 / 0 / 0 / 1 / 24 |
| **1212** | **8 / 114 / 133** | **7 / 112 / 131** | 108 / 0 / 0 / 1 / 24 |
| 1213 | 8 / 115 / 134 | 8 / 112 / 131 | 108 / 0 / 0 / 1 / 24 |
| 1240 | 8 / 142 / 161 | 8 / 139 / 158 | 108 / 0 / 0 / 1 / 24 |
| 1280 | 8 / 182 / 201 | 8 / 179 / 198 | 108 / 0 / 0 / 1 / 24 |

`$030A/$030C/$0310/$0314/$0316` 在 Rust 侧整窗不变（0/0/108/0/24），与 Y 差无关 ⇒ 不是
「加速度/子像素/碰撞位」被写坏。emu 侧未设这些 watch，只能给 Y/状态；这是本表的已知缺口。

## 3. 层判定（三选一）

- **不是相机换算**：`SCROLL_Y` 在 emu 侧整窗恒 64、Rust 侧同一常量口径下同步；且误差出现在
  世界变量本身，先于任何投影。
- **不是 OAM 投影**：`$030D/$032D` 已差 2px；OAM 由世界 Y 派生，世界值先错，投影无责。
- **是世界 Y / 电梯十态相位**：status 6→8 的段长两侧不同（emu f1205 已 6、f1212 已 8；
  Rust f1205 6、f1212 仍 7、f1213 才 8），而 `samus_elevator` 只在 `status∈{3,8}` 每帧
  +1px 驱动 Samus Y（`crates/legacy-core/src/world/elevator.rs:363-410`）；相位短 1 帧
  ⇒ 少走 1–2px，之后整窗保持。
- 世界 Y 的写点：`crates/legacy-core/src/world/elevator.rs:375-383`（`$030D += 1` 下行）；
  `Elevator.y` 同函数上方（`$032D`）。
- ROM 对照：`UpdateElevator ; 07:D7B3` 十态表（`reference/seed/metroid.asm` 电梯段）；
  `ScreenOn`/`WaitNMIPass_` 的等待口径见 `world/elevator.rs:305-320`（`iter_wait` 只记帧账、
  不交出执行权）。

## 4. 为何本轮不修

- 该相位与 #414「电梯 1 帧相位（`$0320` 6→7）」是同一处模型问题，修法需要改
  `elev_transition` 的等待/续跑结构（>20 行）或先落 #414 的相位结论。
- 卡面缩版（PMO seq6/seq7）要求：层判定+逐帧表，否则交否证与指针；本卡按此提交。

## 5. 未覆盖 / 下一步指针

- 未覆盖：敌人 Y 对照（电梯房无敌人）；`$030A/$030C/$0310/$0314/$0316` 的 emu 侧读数
  （trace 未 watch）——需要给 Mesen 场景补 watch 范围重跑。
- 下一步：把 `Elevator.status` 6/7/8 的段长与 `iter_wait` 记账改成「跨帧可恢复相位」
  （#414/#517 同族），再复测本表 f1212–f1280 全等。
