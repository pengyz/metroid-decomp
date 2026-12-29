# 窗口模式卡顿剖析：采集默认值、每帧耗时分解、优化候选（#529）

> 结论级别：A=本机实测可复算；B=由代码/构建配置推断。环境：Linux + Xvfb（`xvfb-run -a`），
> 窗口 1x，`--frames 600`；日期 2026-12-11；HEAD 见 commit。

## 0. 结论

1. **采集默认不开**：`--trace`/`--trace-out`/`--input-trace`/`--trace-frames` 默认全关（代码位置见 §2），
   且 `--trace lag|rom` 必须与 `--trace-out` 成对，缺一直接报错。卡顿不是采集造成的。
2. **主因是 debug 构建**（A）：同一台机、同一 600 帧：
   | 构建 | 整帧 p50 | 整帧 p95 | 超 16.7ms 帧数 | `step(tick+渲染到CPU缓冲)` p50 |
   |---|---|---|---|---|
   | debug（默认 `cargo run`） | **22,056µs** | 29,089µs | **595/600** | 15,959µs |
   | release | **16,666µs（锁 60fps）** | 16,685µs | 278/600（vsync 抖动，非掉帧） | **1,074µs** |
   ⇒ debug 的 step 是 release 的 ~15×；release 下 CPU 每帧只占 ~4ms（present 2.8ms + step 1.1ms + audio 0.2ms），余下是 vsync 等待。
3. **debug 下第二大开销是窗口事件轮询**（A）：`pump_events` p50 4,072µs（release 22µs）——
   Xvfb 下 X11 事件等待被计入；真桌面可能不同，但 debug 构建放大了它。
4. release 下 `present` 2,789µs 是剩余最大单项（A），优化候选见 §4。

## 1. 命令与原始输出

窗口模式（debug，启用分解）：
```
xvfb-run -a target/debug/game-shell-pc --frames 600 --trace-frames
```
```
[perf] events(pump): p50=4072us p95=4138us p99=4450us max=6359us over16.7ms=0
[perf] input(poll): p50=2us p95=4us p99=6us
[perf] step(tick+渲染到CPU缓冲): p50=15959us p95=22039us p99=22762us max=25424us over16.7ms=289
[perf] audio(drain+mix): p50=739us p95=937us
[perf] present: p50=1569us p95=2166us
[perf] vsync 等待: p50=1us
[perf] 整帧: p50=22056us p95=29089us over16.7ms=595/600
```
release（`cargo build --release -p game-shell-pc`）同命令：
```
[perf] events(pump): p50=22us
[perf] step:        p50=1074us p95=1165us
[perf] audio:       p50=196us
[perf] present:     p50=2789us p95=3254us
[perf] vsync 等待:  p50=12578us
[perf] 整帧:        p50=16666us p95=16685us over16.7ms=278/600
```
「默认 vs 带参」对照：不带 `--trace-frames` 的窗口 600 帧 wall=14.47s（≈24.1ms/帧，含启动）；
带参实测整帧 p50=22.06ms，两者同量级 ⇒ 该开关本身不是主因。

## 2. 采集默认值（文件:行）

| 参数 | 默认 | 位置 |
|---|---|---|
| `--trace` | `None` | `crates/game-shell/game-shell-pc/src/main.rs:39` |
| `--trace-out` | `None` | `main.rs:40` |
| `--input-trace` | `None` | `main.rs:44` |
| `--trace-frames` | `false` | `main.rs:45` |

解析与门控：`main.rs:91-96`；`--trace` 与 `--trace-out` 必须成对（`main.rs:317-340`，缺一直接 `eprintln!` 并退出）。
窗口路径每帧只做 `step → drain_apu/mix → present → vsync`（`main.rs:436-472`），无默认日志/落盘。

## 3. 每帧分解（debug 构建，占比按 p50）

| 段 | p50 | 占整帧 p50 |
|---|---|---|
| events(pump_events) | 4,072µs | 18.5% |
| input(poll) | 2µs | ~0 |
| **step（tick + 渲染到 CPU 缓冲）** | **15,959µs** | **72.4%** |
| audio（drain + mix） | 739µs | 3.4% |
| present（提交到窗口） | 1,569µs | 7.1% |
| vsync 等待 | 1µs | ~0 |
| 合计 | 22,056µs | 100% |

`step` 在 shell 里不可再拆（`CoreDriver::step` = `tick_frame()` + `render_rgb_into()`，`game-shell-pc/src/lib.rs:354-359`）；
release 下它降到 1,074µs ⇒ 其中绝大部分是未优化的渲染/模拟代码。

## 4. 优化候选（按收益/风险排序）

| # | 候选 | 预计收益 | 风险 |
|---|---|---|---|
| 1 | **跑 release 构建**（文档/启动脚本固定 `cargo run --release -p game-shell-pc`；或给 `[profile.dev]` 的 legacy-core/game-render-nes 加 `opt-level=1`，只测不默认启用） | 整帧 22.1ms→16.7ms（锁 60fps），step −93% | 无行为变化 |
| 2 | present 降成本：仅在画面变化时提交，或直接 present 到窗口 buffer 不做中间拷贝；release 下 present 2.8ms 是最大单项 | 预计 −1～2ms/帧（需实测） | 低（只影响提交方式，不改帧内容） |
| 3 | debug 下的 events 轮询：`pump_events` 在 debug 4ms（release 22µs），属未优化路径；发布构建已解决，若坚持 debug 可把轮询放独立线程/合并等待 | debug 下 −4ms/帧 | 中（异步事件线程引入竞态） |

优先级：1（立即、零风险）> 2（release 下才有意义）> 3（只在必须 debug 运行时）。

## 5. 未覆盖

- 真桌面（非 Xvfb）的 events/present 占比可能不同；本表是 Xvfb 实测。
- `step` 内 tick 与 render 的细分未测（shell 层不暴露拆分点），由 release 前后 15× 差值推断渲染/模拟占大头。
- 未在 4K/缩放窗口下测 present。
