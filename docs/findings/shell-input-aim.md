# #196 PC 壳输入层：按住 Up 连射时瞄准态丢失排查

结论（先写）：**在 HEAD 构型的 PC 窗口实跑里，Up 位没有丢失**——五发全部在
`joy1=0x88`（Up+A 同帧）下发出，Up 在 190–250 帧的连续持有区间内**零缺口**，
`$0300` 全程停留在瞄准族（0x04 PointUp / 0x06 JumpUp），没有出现「回到横向」
（Stand=0x00）的帧。因此本卡描述的症状**无法在当前构型复现**；此前「每发后回到横向」
的可见现象与 #193 修掉的动画回写缺陷（`fire_samus_projectile_upwards` 写 StandFire，
`crates/legacy-core/src/samus/handler.rs:530`，commit `9f1af584` 只改 handler.rs、未动 weapon.rs）吻合——状态一直是 PointUp，
但动画被写成横向站立，看起来像「回到横向」。壳层输入链本身是逐帧直读、无状态缓存，见下。

## 1. 采集/传递链（文件:行）

| 环节 | 位置 | 事实 |
|---|---|---|
| 键盘→位形 | `crates/game-shell/game-shell-pc/src/lib.rs:55-70` | `PcInput::poll()` 每帧对 9 个键做 `w.is_key_down(...)`：X→A、Z→B、RShift→SELECT、Enter→START、方向键→方向；无缓存、无边沿逻辑 |
| 环序 | `crates/game-platform/src/runtime.rs:18-26` | `run_frame`：`video().pump_events()` → `input().poll()` → `driver.step(joy1,joy2)`，一帧一次 |
| 位形→引擎 | `crates/game-shell/game-shell-pc/src/lib.rs:231-234` | `CoreDriver::step` 先写 `engine.mem.joy1=joy1`，再 `tick_frame()` |
| 引擎读点 | `crates/legacy-core/src/frame/nmi.rs:305` | NMI 用 `mem.joy1` 生成 `$14 Joy1Status/$12 Joy1Change`（引擎侧唯一输入面） |
| 观测面 | `crates/game-shell/game-shell-pc/src/main.rs:301-335`（`--input-trace`） | 窗口路径逐帧落 `frame,joy1,$0300,$001E,room`，每帧 flush |

`game-shell-pc` 的窗口路径就是上面的环，没有第二条输入源；脚本/headless 路径
（`script.rs`）在 `driver.step` 之前替换 `joy1`，与窗口路径共用同一读点。

## 2. 实跑方法（非 headless）

环境：无物理键盘的 CI 机；`Xwayland :0` + `xdotool` XTEST 注入（等同于真实键盘事件，
不是脚本位形）。要点：**必须 `unset WAYLAND_DISPLAY`**（否则 minifb 走 Wayland，
窗口起不来，`Failed to create surface decoration`）；纯 `Xvfb :99` 下 minifb 报
`Failed to create window`，不可用。

```
unset WAYLAND_DISPLAY
DISPLAY=:0 ./target/debug/game-shell-pc --input-trace /tmp/trace.csv --frames 12000 &
# 标题前 ~480 帧是开场；第一次 START 进密码页（$1E=2），第二次 START 的加载链（$1E=8→3）后进游戏
xdotool windowfocus <win>; xdotool key Return; sleep .7; xdotool key Return
# 进游戏后按住 Up，点 5 次 X（A）
xdotool keydown Up; for i in 1 2 3 4 5; do xdotool key x; sleep .5; done; xdotool keyup Up
```

## 3. 逐帧读数（两轮，窗口实跑）

| 轮 | 帧数 | Up 连续区间 | 缺口 | 射击帧（joy1/`$0300`/`$001E`） |
|---|---|---|---|---|
| A（`/tmp/196l.csv`） | 2507 | f1114–f1305（192 帧） | 0 | f1151、f1182、f1213、f1243、f1244、f1274、f1275：全 `0x88` / 0x06 / 3 |
| B（`/tmp/196m.csv`） | 9000+ | f1115–f1361（247 帧） | 0 | f1206、f1237、f1268、f1299、f1330：全 `0x88` / 0x06 / 3 |

- Up 持有期间的 `$0300` 取值分布：A 轮 `{0x06:120 帧, 0x04:72 帧}`；B 轮 `{0x04:146 帧, 0x06:101 帧}`。
  即全程是 PointUp/JumpUp 族，**没有一帧 Stand(0x00)**，也没有 `joy1 & 0x08 == 0` 的射击帧。
- 射击前一帧的 `joy1` 均为 `0x08`（B 轮 f1205/f1236/f1298 为 `0x08`），说明 A 键按下的瞬间
  Up 已经在位，不是「这一帧才补上」。
- 对照：核心 headless 的 #193 证据（同一读点、脚本位形）给了同样结果——Up 持有不变、状态不回落。
  两径唯一的差别是输入来源（键盘 vs 脚本），而两者在 `CoreDriver::step` 之后完全同路。

## 4. 判定

1. 壳层没有「Up 被吞」的帧：采集是逐帧直读、无状态机、无帧内缓存；实跑逐帧 CSV 也没有缺口。
2. 症状与 #193 的动画缺陷吻合，且 #193 已修（`9f1af584`）；本卡落到 HEAD 后不再复现。
3. 若 Human 在最新构建仍能复现，需要构建 SHA 或录屏（当前证据表明不是壳层丢键；剩余可能
   是特定帧相位/输入设备差异，需要那台机器上的 `--input-trace` 读数）。

## 5. 复跑命令

```
cargo build -q -p game-shell-pc
python3 gates/cli.py check        # 期望 PASS24/0/3/1
cargo test -q -p game-shell-pc    # 本 crate 无单测（0 tests）；回归以窗口 --input-trace 实跑为准
cargo test -q -p legacy-core --lib  # 1223 passed，与 #193 后一致
```
