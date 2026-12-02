# TAS 复盘 31 —— SamusIntro/Timer3 相位（#307）

## 结论（A 级读数，未达成目标）
Rust 进 `SamusInit` 比 FCEUX **早 2 帧**（Rust f28 `MR=8/T3=$2C`，emu f30 才到），
随后 `Timer3` 网格从 f436 起差 **1 拍**（Rust f436/f446/f456/f466 各减一次，emu 在
f437/f447/f457/f467）；`MainRoutine` 进 GameEngine 也早 1 帧（Rust f466，emu f467），
于是 Rust f466 `f345=1`、f467 首次物理差 5B，而 emu f467 才进 GameEngine、f468 才产生
首次差异（对 emu 自身 f467 为 2B `$0445/$0455`，f469 再 2B `$0441/$0451`）。差异不只
相位：**emu 的第一次 GameEngine 迭代（f467）什么槽都没写（0B），Rust 的第一次迭代（f467）
却写了槽 0/2/4/5 + 槽5.delay**。这是否决「把整次迭代整体 wait 一拍」的第二条独立证据
（第一条：拆骨 `/tmp/f307fix` 后移一拍得 f468 8B，与 emu 首拍内容/槽组不符）。

## 证据
- 复现表：`analysis/verify/307/repro.md`（命令、逐帧 `$2C/$29/$1E/$2D` 双列）。
- **复现口径更正（2026-12-02）**：rev3 提交时误把 emu `rams2400.bin` 当作带 11 字节头、
  并把 iram 索引用成 `(addr-0x100)*2`。正确口径：该文件无头（第 0 行=第 1 帧，每帧 2048B），
  `w.iram` 是 1792 字节、按 `addr-0x100` 直接索引；`w.zp` 才是 `$00xx` 面。按正确口径
  重算的 f27–f30、f436–f468 双列表见 repro.md 的「复算」节；`f467=5B`/`f468=3B` 与更正前一致。
- ROM：`SamusInit 07:C8D1` 置 `Timer3=$2C`、`MainRoutine=8`；`UpdateTimer 07:C266`
  `dec TimerDelay`，`bpl` 不递减 Timer3，wrap 当帧 `Timer3--`；
  `SamusIntro 07:C9D7` 读 `Timer3` 为 0 时写 `_id_GameEngine`，注释「next frame」。
- Rust：`frame/tick.rs:328` 区顺序 `update_timer`→`go_main_routine`；`samus_intro` 的
  `Timer3==0` 分支写 MR=3 并 return——写法与 ROM 同拍语义一致。

## 定界到上游（非本卡写面）
两侧 `Timer3` 网格相差 1 帧，但 `FrameCount` 在 f466 相差 12（Rust 195 / emu 183），
`SamusInit` 生效帧 Rust=f28、emu=f30（早 2 帧）⇒ 差异来自 **title→game 的进入相位**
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
