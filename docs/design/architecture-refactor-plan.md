# PC 平台壳层准入（game-shell-pc）

> 层准入账本条目：`data/status/layer-ledger.json` → `id=game-shell-pc, layer=pc-shell`。
> 本文件回答：**PC 壳为什么是独立层、凭哪份结构裁定获准、准入条件是什么**。

## 职责

`crates/game-shell/game-shell-pc` 是 win/linux/mac 的**可执行壳**：开窗、收键盘、按 60Hz 粗步定拍、
把 `legacy-core` 的帧缓冲交给 `minifb` 呈现；逻辑一行不碰。

| 面 | 实现 | 契约来源 |
|---|---|---|
| 窗体/呈现 | `PcVideo`（256×240 RGB888 → ARGB，`#536` 起追加「内容未变不提交」） | `game_platform::VideoSink` |
| 输入 | 键盘 → NES 手柄位形（X/Z=A/B、Enter=Start、RShift=Select、方向键、Esc 退出） | `game_platform::InputSource` |
| 帧钟 | 60Hz 粗步 `FrameClock::wait_next`（一次/帧，NTSC 定步） | `game_platform::FrameClock` |
| 音频 | v1 桩（cpal 合成随件；`AudioSink` 收 `$4000-$4017` 写流 + 帧界） | `game_platform::AudioSink` |
| 无头驱动 | `--headless`/`--script`/`--shot-frames`/`--state-out`/`--trace`/`--poke`/`--start-room` | 本 crate 自有 CLI |

## 为什么是独立 crate（结构裁定 r24）

- `game-platform` 只持**契约 + 泛型壳运行环**（`runtime::{run_frame, run_game, GameDriver}`，零平台依赖，全平台共用编排）。
- 平台实现各持**平台依赖与产物形态**：`game-shell/game-shell-pc`（minifb）、`game-shell-android`…（规划中）。
  把 minifb 放进 `game-platform` 会让「契约层」被迫携带平台依赖，并使 `legacy-core` 的确定性边界破口。
- 因此 `game-shell-pc` 的存在理由=**唯一允许接触平台 I/O 的层**，其余层对它零依赖。

## 准入条件

| # | 条件 | 判据 |
|---|---|---|
| 1 | 只依赖契约与逻辑核 | `Cargo.toml`：`game-platform` + `legacy-core` + `minifb`（无 `game-data` 直连、无 `game-tools`） |
| 2 | 不放玩法规则 | 壳内只做呈现/输入/定拍/CLI；状态推进一律经 `legacy_core::frame::FrameEngine` |
| 3 | 产物形态隔离 | 本 crate 同时提供 lib（`PcShell`，当前仅本 crate 的 bin 使用）与 bin（玩家入口）；`game-oracle` 与 `game-tools` 都不依赖它 |
| 4 | 无头可测 | `--headless --shot-frames` 能脱离窗口产出截图，供 L4 对拍 |
| 5 | 运行不需 ROM | 逻辑移植不是模拟器；`rom/` 只服务于验证轨（BYO-ROM） |

## 与相邻层的依赖方向

```
game-shell-pc ──→ game-platform（FrameClock/InputSource/VideoSink/AudioSink/PadState/PlatformShell）
      └────────→ legacy-core（FrameEngine + 渲染出口）
game-oracle ──→ legacy-core + game-data（差分宿主，不经 shell）
game-tools ──→ 无 workspace 依赖（只 serde_json，读 dump/state.jsonl）
```

**禁止**：`legacy-core`/`game-platform` 依赖 `game-shell-*`；`game-shell-pc` 承载任何 `BUG-xxx` 修复或玩法规则。

## 证据指针

- 契约与泛型环：`crates/game-platform/src/lib.rs`（头注「平台实现=独立 crate（`game-shell/` 目录制…）；本 crate 只持契约+环」）
- 呈现层隔离原则：`docs/design/nes-boundary-isolation.md` §2
- 结构路线：`docs/design/core-architecture-split.md`、`docs/design/stage-b-roadmap.md`
- 门禁读数：`dependency-direction`、`core-shape`、`l4`（`python3 gates/cli.py status`）

## 变更纪律

1. 新平台 = 新 crate，不改 `game-platform` 的契约签名（除非同步改所有壳）。
2. 输入位序改动必须带 `hardware.asm:89-96` 依据（r25 曾因位序反导致 Enter 被读成 UP）。
3. 壳层不得为了「跑通」而放宽 L4 判据或绕过 oracle。
