# TAS 对拍第 37 轮：#484 修 span tick 吞世界更新——否定结果与定界

## §1 卡面

#482 证明 H2：f482/f483 Rust 的 span tick 把整帧世界更新吞掉（F345=0/F351=0），
emu 同期 F345=1/F351=6。本卡要求 span tick 内也跑世界更新，并验证 `$0441` 与
f517/f583 的 `$0440/$0450` 终态差。

## §2 尝试（已回滚；可复现补丁 `docs/findings/tas-round37-experiment.patch`）

补丁内容（`frame/engine.rs` span 分支）：

```diff
@@
                 if in_span {
                     self.mem.iter_span_left -= 1;
+                    if self.mem.main_routine() == 3 {
+                        crate::world::update::update_world(&mut self.mem);
+                    }
                 } else {
```

复现：`git apply docs/findings/tas-round37-experiment.patch` → 下列读数 → `git checkout -- crates/legacy-core/src/frame/engine.rs`。

`frame/engine.rs` 的 span 分支改为：`iter_span_left -= 1` 后，若 `MainRoutine==3`
则 `mem.world_update_world()`（只跑世界更新；不跑主循环体/FCI/渲染）。另做过一版
无条件（不分 MR）调用，结论相同但更差。

## §3 读数

- F345/F351：改后 f482/f483 = **1/6**（与 emu 一致；改前 0/0）✅ 判据 1 的计数部分成立。
- `$0441`：f482=0xC7(199)、f483=0xC8(200)，与 emu 同值；f481 落后 1（197 vs 198）。
- `$0440`（f517/f583）：旧 0x3F（emu 0x41，差 2）→ 改后 **0x41 与 emu 相等** ✅。
- `$0450`（f517/f583）：旧 0x41/0x62（emu 0x3F/0x61）→ 改后 **0x43/0x65**，差从 2/1
  扩大为 4/4 ❌。
- 默认口径 2400：首分歧仍 f1 `$0404` 128B（上电初始化），diverge 1917→**1908**，
  compared 2375→2368（rust 缺行 25→32）。
- **金值锚红**：`cargo test -p game-oracle --test morphball_traj_anchor` 失败——
  f820 敌 B 位形 `[45,200,26]` vs 金值 `[43,200,26]`（+2）；`check` 因 rust-tests FAIL。

## §4 结论（否证）

「span 帧补一次 `world_update_world()`」能对齐 F345/F351 计数并修好 `$0440`，但会：

1. 把 slot5 的 y 多推 2–4px（`$0450` 变差）；
2. 打穿已冻结的 morphball 金值锚（f820 +2），说明更新**顺序/相位**与 ROM 不同——
   ROM 是「一帧一次完整迭代」，不是「在迭代中间补一次世界更新」。

⇒ 正确修法不是补一次 UpdateWorld，而是让 span 帧走**完整迭代完成**语义（含
`inc FrameCount` 的时序与门队列收口），这需要同时重录/重算受影响金值锚，超出本卡
写面与「不许改判据」边界。按卡面第 4 条「默认口径允许变」也不能以金值红为代价，故
本卡按否定结果交：证据、读数、缺口与建议实现卡（迭代完成语义 + 金值重录）如下。

## §5 回归

回滚后 `morphball_traj_anchor` PASS；`gates/cli.py check` PASS25/0/3/1（见提交说明）。
crates 零改动（本卡只交本节 + 实验读数），默认口径恢复基线
`report.json` sha `ea29c6b6…b872bc`。
