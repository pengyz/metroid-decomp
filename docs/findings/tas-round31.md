# TAS 复盘 31 —— SamusIntro/Timer3 相位（#307）

## 结论（A 级读数，未达成目标）
Rust 比 FCEUX **早 1 帧**走完 `Timer3` 的倒计时网格：Rust 在 f436/f446/f456/f466 各减一次
（`$2C` 4→3→2→1→0），emu 在 f437/f447/f457/f467。因此 SamusIntro 在 Rust 的 f466 看到
`Timer3==0` 并写 `MainRoutine=3`，GameEngine 同帧生效；emu 到 f467 才写、f468 才首次
`F345`。这与 #302 §5.1 的分派结论一致（Rust f466 `f345=1`，f467 亦然）。

## 证据
- 复现表：`analysis/verify/307/repro.md`（命令、逐帧 `$2C/$29/$1E/$2D` 双列）。
- ROM：`SamusInit 07:C8D1` 置 `Timer3=$2C`、`MainRoutine=8`；`UpdateTimer 07:C266`
  `dec TimerDelay`，`bpl` 不递减 Timer3，wrap 当帧 `Timer3--`；
  `SamusIntro 07:C9D7` 读 `Timer3` 为 0 时写 `_id_GameEngine`，注释「next frame」。
- Rust：`frame/tick.rs:328` 区顺序 `update_timer`→`go_main_routine`；`samus_intro` 的
  `Timer3==0` 分支写 MR=3 并 return——写法与 ROM 同拍语义一致。

## 定界到上游（非本卡写面）
两侧 `Timer3` 网格相差 1 帧，但 `FrameCount` 在 f466 相差 12（Rust 195 / emu 183），
`SamusInit` 生效帧 Rust≈f27、emu≈f29 ⇒ 差异来自 **title→game 的进入相位**
（`MoreInit/SamusInit` 前的等待与 `ScreenOn` 消费），不是 `samus_intro` 写入时机。
本卡 writeScope 为 `samus/`+`frame/`，`MoreInit/ScreenOn` 在 `frame/boot.rs`/`world/`，
按卡面「禁帧号特判、禁调阈值」不做拟合式补丁。

## 试过且回滚
1) 去掉 `if !continuation` 对 `update_timer` 的跳过（让续段也计时）：f464 `$0415` 5B、
   Delay 与 emu 差 4，更差。
2) `samus_intro` 不写 MR=3（留到下一帧）：f466 附近提前分歧。
3) `update_timer` 移到 `go_main_routine` 之后：提前分歧。
三例均已 `git checkout` 回滚，工作树无残留。

## 下一步建议（需 PMO 裁）
把写面扩到 `crates/game-core/src/frame/boot.rs`（`ScreenOn/MoreInit` 的等待消费）或
`crates/game-core/src/world/`，在那里对齐 boot→SamusInit 的相位；`UpdateTimer` 的
10 帧网格语义本身与 ROM 一致，不要再调它。
