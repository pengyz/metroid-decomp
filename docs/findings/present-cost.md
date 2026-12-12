# 窗口 present 成本：同机前后对照（#536）

> 机器=本开发机（Xvfb 显示，scale=1，release）；命令：
> `xvfb-run -a target/release/game-shell-pc --frames 600 --scale 1 --trace-frames [--present-dirty]`
> 窗口=256×240×scale1；帧率 60。p50/p95 取自 `--trace-frames` 的分段统计（n=600）。

## §1 基线（HEAD 不带 flag）

| 分段 | p50 | p95 | p99 | max |
|---|---:|---:|---:|---:|
| step（模拟+渲染） | 1094µs | 1210µs | 1294µs | 2707µs |
| audio（drain+mix） | 190µs | 231µs | 295µs | 722µs |
| present（转换+提交） | **2783µs** | 2862µs | 3744µs | 5840µs |
| vsync 等待 | 12574µs | 12606µs | 13232µs | 15177µs |
| 整帧 | 16666µs | 16699µs | 17329µs | 19297µs |

整帧被 vsync 钉在 16.67ms，`over16.7ms=261` 只来自偶发 max 超时，不是平均超预算。

## §2 尝试的优化：`--present-dirty`（默认关）

实现（`crates/game-shell/game-shell-pc/src/lib.rs`）：present 前对 RGB 帧做 FNV-1a 哈希，与上一帧相同则跳过 argb 转换与 `update_with_buffer`，只 `update()` 维持窗口/事件；新增启动参数 `--present-dirty`，不带时行为与 HEAD 完全一致（`present_dirty_only=false` → 旧路径）。

| 分段 | 基线 p50/p95 | `--present-dirty` p50/p95 |
|---|---:|---:|
| present | 2783 / 2862µs | **2794 / 2845µs** |
| 整帧 | 16666 / 16699µs | 16666 / 16680µs |

## §3 结论

- **无收益（<1ms）**：present p50 2794µs vs 基线 2783µs，差 +11µs（哈希本身约等于省下的转换），同一窗口整帧完全被 vsync 钉住。
- 原因：窗口模式 present 的成本不是「重复帧转换」，而是每帧帧缓冲写 + minifb 提交本身；本卡不动 render/tick（写面限制），不改默认路径。
- 保留 flag 作为可选开关（默认关），便于后续在别的显示后端/更大窗口上复测；不改变默认行为。
- 未覆盖：其它机器/显示后端（X11 软件 vsync）差异；更大 scale；真实 vsync 显示器。

## §4 复现

```bash
cargo build --release -p game-shell-pc
xvfb-run -a target/release/game-shell-pc --frames 600 --scale 1 --trace-frames
xvfb-run -a target/release/game-shell-pc --frames 600 --scale 1 --trace-frames --present-dirty
```
