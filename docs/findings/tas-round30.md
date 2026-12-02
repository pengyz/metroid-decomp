# f467 5B：#298 规格实现实验与「整拍相位」假设的证伪

状态：**未完成修复**（实验代码已回滚，f467 仍是 5B）。日期：2026-12-02。任务：#298。
证据级别：读数 A（FCEUX dump + Rust state 同帧逐字节）、归因 B（槽扫描起点仍未定界）。

## 0. 结论

按 #295 规格 §5 的最小变更（`more_init` 的 ScreenOn 收尾补一次 `iter_wait`，条件
`MAIN_ROUTINE==0x02 && GAME_MODE==0x00`）落地后：

- **f467 的 5B 消失（→0B）**，这一条与规格预测一致；
- 但 **f468 从 3B 变成 8B**，且 `R_f468` 的槽组（0/2/4/5）就是**改前 `R_f467` 的槽组**——
  也就是说更新流被整体**后移了一拍**，不是「消除了一次多余更新」；
- f469–f472 由 2/2/1/2B 扩大到 7/7/6/7B，构成回归；
- #295 规格 §6.1 早已写明：「若 f468 仍出现 0/2 组翻转，说明槽扫描起点还有独立相位，
  **不得宣称本修复完成**」。本实验正落在这个分支 ⇒ 按卡面 §3「按 ROM 语义应与实测对照」，
  结论是**规格的整拍相位假设被证伪**，代码回滚。

## 1. 改前复现（FCEUX oracle，口径按 #294 工具）

```bash
# Rust 状态行（2400 帧；schedule 由 movies/lordtom-metroid-100p.inputlog 的 p1/p2 逐帧转 hex）
cargo run -q -p game-core --bin rust_screenshot -- \
  --schedule /tmp/s298.sched --out /tmp/v298 --state-out /tmp/v298/rust.state.jsonl
python3 tools/fceux_oracle.py diff --dump analysis/traces/fceux-poc/rams2400.bin \
  --rust /tmp/v298/rust.state.jsonl
```

读数（改前）：

```
first divergence f467: 5 bytes
  $0405: fceux=00 rust=40
  $0425: fceux=00 rust=40
  $0445: fceux=00 rust=42
  $0455: fceux=00 rust=1A
  $0459: fceux=01 rust=00
```

与 #295 规格 §2.2 完全一致（地址组 0/2/4/5）。

## 2. 实验代码（已回滚）

`crates/game-core/src/world/room_load.rs::more_init` 末尾（ScreenOn 的 `iter_wait()` 之后）：

```rust
if mem.read_ram(crate::ram_map::MAIN_ROUTINE) == 0x02
    && mem.read_ram(crate::ram_map::GAME_MODE) == 0x00
{
    mem.iter_wait();
}
```

实测触发点是 **`MainRoutine=1→2` 的那次装载调用**（函数内先 `inc MainRoutine`，再判 2）：
临时打印 `[p298] extra wait fired mr=02 gm=00` 只出现一次，随后回填。

TDD 用例（仅实验分支，已随回滚删除）：`more_init_extra_wait_only_when_main_routine_two`，
断言 `MainRoutine=1/GAME_MODE=0` 的装载比旧路径多挂 1 拍（门数 4→5）。
- 旧代码：门数 4 ⇒ 断言红（`left 4, right 5`，已验证）；
- 加变更：门数 5 ⇒ 绿。红/绿都跑过，但**行为验证否决了它**。

## 3. 实验后逐帧对照（A）

| 帧 | 改前 R vs F | 实验后 R vs F |
|---|---|---|
| f466 | 0B | 0B |
| **f467** | **5B**（$405/425/445/455/459） | **0B** |
| **f468** | 3B（$451/455/459） | **8B**（$405/415/425/435/445/449/455/459） |
| f469 | 2B（$441/451） | 7B（$405/415/425/435/445/451/455） |
| f470 | 2B | 7B |
| f471 | 1B（$441） | 6B |
| f472 | 0B | 7B |

关键读法：`R_实验_f468` 的页面 = `R_改前_f467` 的页面（同槽组、同值），所以补一次等待
只是**把每帧的敌人更新整体推迟一拍**；FCEUX 在 f467→f468 确实有一次更新（5B，槽 1/3/4/5），
并不是「FC467 没更新」——#295 §0 把「f467 多出来的一次更新」描述为整拍缺失，
但其 §2.1 自己的页变化表就显示 f467→f468 有 5B 更新。两处读数互相矛盾，本次实验证明
**§0 的整拍假设不成立**。

## 4. 为什么不是拟合/不是阈值

- 改动只有一条条件等待，能指回 ROM 语义（ScreenOn/WriteAndWait 的帧等待，#295 §4）；
- 没有任何帧号特判、没有 lag 表、没有改判据；
- 结果不是「差一点」而是**结构性**：更新流后移一拍，f468 起整段错帧；
- 依 §6.1 的证伪条件主动放弃并回滚，不把 f467 的 0B 当成功。

## 5. 下一步（建议另开卡）

`R_f468` 与 `F_f467` 同组说明：FCEUX 在 f467 的更新用的槽组（1/3/4/5）与 Rust 用的
（0/2/4/5）**互补**。这指向 `UpdateAllEnemies`（`refs/m1disasm/SRC/prg7_engine.asm:10662`，
`07:F345`）的**扫描起点/可见性门**相位，而不是主循环整拍：

1. 在 FCEUX 侧挂 `registerexec(0xF345)` 记录每帧进入次数与 `PageIndex`（`$?`）起始值；
2. 在 Rust `enemy/slot_cycle.rs` 打印同样的起始槽与 `CheckIfVisible` 双返回位置；
3. 对照 f467/f468 两帧，定界「从哪个槽起扫」与 `data05 bit1` 的判读差；
4. 该卡需要 `crates/game-core/src/enemy/` 写面（本卡已有）。

## 6. 边界与未覆盖

- 只比 `$0400-$04FF`；全 2KB 差含栈/OAM 残迹，不作结论。
- Rust state 行数 2383/2400（f1/f3 无行、f2384+ 缺行），首分歧在 f467 不受影响。
- 本卡实验代码已 `git checkout` 回滚，工作树无 `room_load.rs` 改动。
- f484 的 10B 属 #288/#292 的 e/d 窗，与本次实验无关，未动。
