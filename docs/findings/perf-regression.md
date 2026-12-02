# #283 可玩性能回归：卡顿定位与修复

> 基线：HEAD `a6756761`（#282 后）。本机 Linux + xvfb（60Hz）+ PulseAudio。
> 生成命令在每节给出；数字均为实测，采集口径：`--trace-frames`（本次新增）。

## 0. 结论

1. **在本机测不到「两天前不卡、现在卡」的帧率回归**：release 与 debug 的窗口 60s 会话都稳定 60fps（p99 ≤16.8ms，无掉帧）；3 天前提交（`17eec5b6`）与当前 HEAD 的 headless 计算耗时只差 2.4%（20.45s vs 20.95s/2400 帧，同机同 debug），属噪声。
2. **找到并修掉一个真实的「卡死」路径**：音频后端（aplay/paplay 子进程）不读 stdin 时，`PcAudio::frame_boundary` 的同步 `write_all` 会永久阻塞主线程——管道缓冲满后整局卡住。旧代码上新增的 200 帧测试会挂死（`timeout 20` → rc=124），改后同一测试 0.08s 通过。
3. 修复方式：音频改「写线程 + 有界通道（4 帧）」，主线程 `try_send` 永不阻塞；后端退出则降级静音。**合成/PCM/离线 WAV 路径不变**。

## 1. 量化（release / debug 分开）

采集：`xvfb-run -a ./target/<profile>/game-shell-pc --frames N --trace-frames`

| profile | 场景 | frames | p50 | p95 | p99 | max |
|---|---|---|---|---|---|---|
| release | 窗口 60s | 3600 | 16,665µs | 16,748µs | 16,777µs | 17,020µs |
| debug | 窗口 20s | 1200 | 16,665µs | 16,751µs | 16,770µs | 16,835µs（一次 21,010µs） |
| release | 窗口 + gameplay（xdotool Enter/Right） | 1800 | 16,666µs | 16,744µs | 16,759µs | 16,833µs |

> 整帧 p50≈16.66ms 是 vsync 睡眠（minifb update），不含计算。为把计算单独量出来，`--trace-frames` 同时输出 `driver.step`（模拟+渲染）分布：

| profile | 场景 | frames | step p50 | step p95 | step p99 | step max |
|---|---|---|---|---|---|---|
| release | gameplay | 1800 | 512µs | 1,037µs | 1,133µs | 1,569µs |
| debug | gameplay | 900 | 8,647µs | 10,089µs | 11,402µs | 14,700µs |

release 计算余量 ≈16×；debug ≈1.6×（p95 10.1ms），debug 在更慢的机器上会逼近 16.7ms 预算——这是「debug 跑起来卡」的机制，不是回归。

## 2. 二分（近 3 天 crates/ 提交）

- `git log --oneline --since='3 days' -- crates/game-shell crates/game-platform`：只有 `b664f6b3`(#279，headless sched 参数)、`c4de66a5/cc42365f/92a795ce/ad87a4dc`(#269/#267 APU) 触到壳/平台；窗口帧环与 `driver.step` 路径无改动。
- 单变量对照：`git worktree add /tmp/w283old 17eec5b6` + 同 debug 构建，`--headless --frames 2400` 20.45s；当前 HEAD 同命令 20.95s；release 1.08s ⇒ **无数量级回归**（差 2.4%，在噪声内）。
- 窗口 60fps 由 vsync 封顶，帧耗回归只会以「整帧 >16.7ms」出现；上表 release 无水花。

## 3. 唯一可复现的卡死路径与修复

**现象机制（A 级）**：`PcAudio.frame_boundary` 把本帧 PCM 同步 `write_all` 到播放器 stdin。播放器若卡住（设备切换、Pulse 挂起、播放器不读），64KB 管道缓冲约 0.7s 音频即满，`write_all` 阻塞主线程 → 画面整局定格。

**红**：在 `17eec5b6` 的树上加同一条测试（`sleep 60` 当卡住的播放器，跑 200 帧）：
`CARGO_TARGET_DIR=/tmp/w283t cargo test -p game-shell-pc --lib stalled_backend -- --nocapture` → `timeout 20` 后 rc=124（挂死，无测试结果）。

**修复**（`crates/game-shell/game-shell-pc/src/lib.rs`）：
- `LiveSink` 改为 `SyncSender<Vec<i16>> + JoinHandle + Child`；`start_live_with` 起写线程，线程内 `write_all`，错误即退出。
- `frame_boundary` 用 `try_send`：通道满（后端卡）→ 丢本帧音频继续跑；通道断开（后端死）→ 置 `live=None` 降级静音。
- `Drop` 顺序改为「杀子进程 → 关通道 → join → wait」：否则卡住的播放器会让退出也挂住（写线程的 `write_all` 永不返回）。

**绿**：`cargo test -p game-shell-pc --lib` → 19 passed，`stalled_backend_never_blocks_frame_boundary` 通过（整套 0.08s）。

## 4. 回归

- TAS 2400 帧：首分歧仍 `f1861 $0401` 8B（`/tmp/r283/report.json`）。
- 三区音频门禁：`bash tools/audio_gate_regions.sh ./target/release/game-shell-pc /tmp/g283` → brinstar/norfair/kraid 3/3 PASS。
- 离线 WAV/`apu_dump` 路径未改（`PcAudio` 的 PCM 缓冲与 `write_wav` 不动）。

## 5. 未覆盖

- 真机显示器（非 xvfb）与 Windows 未测；若用户仍见卡，请用 `--trace-frames` 回报 p50/p95/p99/step 分布，可区分「vsync/合成器问题」与「计算问题」。
- debug 构建接近预算（p95 10.1ms）是已知模式；日常试玩建议 release（`cargo run --release`）。
