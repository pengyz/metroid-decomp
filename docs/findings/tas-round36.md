# TAS 对拍第 36 轮：#482 补采样——span tick 状态行 + 每槽 y 步数/移动失败种类

## §1 卡面

#481 判 `$0440/$0450` 终态位置差为「真差候选」，但现有采样分不清 H1（碰撞/边界规则）
与 H2（门控更新次数）；Rust 缺 f482/f483 状态行是因为 span tick 不采。本卡只补证据、
不改移动逻辑。

## §2 实现（只加观测，不改行为）

- `crates/legacy-core/src/frame/rom_trace.rs`：`FrameRomTrace` 加 `ens_y_steps[6]`（每槽
  `EnemyMoveOnePixelDown` 成功写 y 次数）与 `ens_move_fail[6]`（末次失败种类：0=瓦撞、
  1=离屏回滚）；`to_json_line` 在 `slots` 后追加两数组；`is_enabled()` 早退保持；新增
  单测 `ens_move_counters_accumulate_and_reset`（enable→计数→take 清零）。
- `crates/legacy-core/src/enemy/motion.rs::enemy_move_one_pixel_down`：三处打点
  （成功写 y → `note_ens_y_step(x/16)`；瓦撞 → `note_ens_move_fail(x/16,0)`；
  `y==0xEF` wrap 回滚 → `note_ens_move_fail(x/16,1)`）。只计数，不改任何写 RAM/返回。
- `crates/legacy-core/src/frame/engine.rs`：新增 `tick_frame_with_end(on_spin_exit, on_tick_end)`，
  每 tick 末尾调用一次只读回调；旧 `tick_frame_with` 委托 `|_| {}`，默认路径字节不变。
- 消费者（**写面外，需追认**）：`crates/game-oracle/src/bin/rust_screenshot.rs` 新增显式开关
  `--state-span-ticks`（默认关）：span tick 在 tick 末尾补采状态行；`tools/tas_replay_diff.py`
  同开关注解透传。

## §3 2400 帧读数（`--start 1`）

- span tick 行已出现：`/tmp/r482/rust.state.jsonl` 共 2400 行（默认口径仍 2375 行，缺 25 帧
  为原样）。
- f482/f483：Rust `$0441`=0xC6（198）、`$0451`=0x67；emu（同影片 FCEUX dump）
  f482 `$0441`=0xC7（199）、f483 `$0441`=0xC8（200），`$0451` 均 0x66。
- `--trace rom`（`/tmp/r482/rom.jsonl`）：

| 帧 | Rust f345 | Rust f351 | y_steps | move_fail |
|---|---|---|---|---|
| 481 | 1 | 6 | 全 0 | 全 0 |
| 482 | **0** | **0** | 全 0 | 全 0 |
| 483 | **0** | **0** | 全 0 | 全 0 |
| 484 | 1 | 6 | slot5=1 | 全 0 |
| 485 | 1 | 6 | slot4=1, slot5=1 | 全 0 |

- emu 侧同窗口（`docs/findings/f484-trace-diff.md` §1，A 级 cputrace）：f482/f483
  `F345=1/F351=6/F3AA=6/F37F=2`，即 emu 在 span 帧完整跑世界更新。

## §4 结论（H1/H2）

**f482/f483 的 H1 被排除、H2 成立**：Rust 两帧 `F345=0/F351=0`，`EnemyMoveOnePixelDown`
一次都没被调用（y_steps/fail 全 0）⇒ 位置差不是碰撞规则判负，而是**整帧更新被 span 门吞掉**
（更新次数 0 vs emu 6）。f484 起更新恢复，slot4/5 的 y 步数从 0 变 1，符合「span 结束后补跑」。

slot4 x 在 f482/f483 停滞（198），emu 每帧 +1（199→200），与「0 次更新」一致；这属保真缺口
（#484 已判到 f484 后被奇偶抵消），不是首分歧。

## §5 回归

- 默认口径（不带 `--state-span-ticks`）：report.json sha256
  `ea29c6b6c24aa1d1808cbe04d0b98bacd778085989ddb2093d135e70b4b872bc`，与 #473/#480 基线
  逐字节相同；比较 2375、rust 缺 25。
- `cargo test -p legacy-core --lib`：rom_trace 2 passed；`gates/cli.py check` 见提交说明。
- 边界：移动逻辑零变化（TAS 首分歧仍 f8? 由默认报告 sha 不变佐证）；写面外改动
  （rust_screenshot 开关 + tools 透传）已如实披露。
