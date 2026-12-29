# metroid-decomp — 《银河战士》(Metroid, NES/6502) 忠实 Rust 重制

以**证据链驱动**的逆向 → 规格 → Rust 移植 → 差分验证流水线。当前阶段：**行为对拍 + 实体化改造并行**
（ROM 取证 ✔ / 纪律骨架 ✔ / seed 冻结 ✔ / 数据代码分离 ✔ / 观测面与字节归属 ✔）。

> 纪律唯一权威：[AGENTS.md](AGENTS.md)（D1–D7 已锁定决策）；
> 管线设计：[docs/ai-decompile-pipeline.md](docs/ai-decompile-pipeline.md)；
> 字节归属规格：[docs/spec/entity-ownership-and-nesmap.md](docs/spec/entity-ownership-and-nesmap.md)；
> 进度看板：[docs/master-plan.md](docs/master-plan.md)。

## 当前入口与架构（2026-12-29 更新）

- **现代产品入口（默认）**：`cargo build --release` → `./target/release/game-pc`（`default-members=["crates/game-pc"]`；窗口/无头/TAS/音频；不含 `--poke`/`--start-*`/`--kernel` 等旧参数）。`tools/contract/run.py` 仅支持 `--kernel modern`。
- **现代契约测试台**：`cargo build --release -p game-contract` → `target/release/game-contract`；`tools/contract/run.py` 使用它。实现适配器 header 的 `emitter.tool` 仍保留兼容标识 `game-shell-pc`，不表示二进制名。
- **依赖/层分工**：`game-app`（产品装配）/`game-contract`（测试台组合根）/`game-pc`（产品组合根）已拆分；`game-engine`（引擎语义）/`game-rules-nes`（NES 保真规则内核）/`game-domain`（领域）/`game-render`+`game-render-nes`+`game-audio-apu`（呈现契约/渲染/音频后端）为核心模块；`game-shell-pc` 仅保留平台实现（窗口/帧钟/PCM 音频输出），依赖只剩 `game-platform`+`minifb`；`game-platform` 不再持有 APU 状态机。方案见 [docs/design/shell-layering-reintegration.md](docs/design/shell-layering-reintegration.md)。
- **旧核心退役（2026-12-29 Task 8 完成）**：`game-core`、`game-leaf`、`game-oracle` 整包及 legacy 路径/字节面门禁已删除；`trace-diff`/`visual-diff`/`proof-checks`/`arch-coupling`/`routine-inventory`/`no-raw-addr`/`raw-surface`/`nes-map`/`semantic-purity` 门禁退役；L4 走 FCEUX-wine/gen4 路径（`gate_l4_fceux`）。历史台账冻结见 `docs/design/legacy-retirement-ledger.md`。
- **当前读数（2026-12-29）**：`cargo test --workspace --locked` 全通过（门禁计数 `rust_test_count`=967 声明数）；`gates/cli.py check` **PASS=22 / FAIL=0 / SKIP=1 / TOLERATED=0**（strict_hits=0；selftest 87/87）；契约 `run.py check` **43 字段 / 15 事件 / 84 场景 / 0 容差**，strict 汇总 **29 match / 54 diverge / 1 not_covered**（无 `phase_tolerance`；残留 known-gap 7/8/11/12/13/20 已登记、退役后继续修；13 条录像仅部分观看待确认）。下方 2026-11-23 状态表为历史快照，保留不改。

## 当前状态（截至 2026-11-23）

> 除标注「未重测」的行外，下列读数均为 2026-11-23 实测（采样时 HEAD `495426ae`；其后 HEAD 前进到 `915763b9`，只新增 `docs/design/` 一份文档，未触及代码/门禁/基线，故读数仍成立）；取证命令与新旧值对照见 [master-plan 的文档口径同步记录](docs/master-plan.md#文档口径同步记录2026-11-23)。

| 轴 | 数字 | 说明 |
|---|---|---|
| L4 像素对拍 | 21 案 / 172 格 · **match 166 · diff 6 · blocked 0** | 2026-11-23 21:15 独跑 `python3 tools/l4_diff_run.py run-all`（采样时 HEAD `495426ae`，产物 `shots_rust/matrix.json`）；逐像素零容差，矩阵只防回退 |
| 100% 录像 | 连续 0px 到 **f4017 / 120540**（3.3%） | 输入来自社区 TAS，唯一持续产出真缺陷的仪器；2026-11-17 读数，本轮未重测。机器账本口径见 `data/status/movie_ledger.json`（当前记 `frames_synced` 3889 / 首分歧 f3890），两个数是不同轮读段，重测以 ledger 为准 |
| any% 录像 | f1039 / 28690（3.6%） | 2P 通道已通，段未推完；2026-11-17 读数，本轮未重测 |
| 测试 | **1,087 passed / 0 failed** | `cargo test --workspace`；门禁 rust-tests 基线 1,087 |
| 门禁 | 27 项：**PASS=23 · FAIL=0 · SKIP=3 · TOLERATED=1** | `python3 gates/cli.py status`；`check` 空载实测 8.1–8.4s（2026-11-23 本机两次：8.13s / 8.42s；与 emu 采集并行会显著变慢）；l4/visual 慢层不进 hook |
| 字节归属 | 面 2272 B：Owner **374** / Unmodeled 611 / Undeclared **1287** | 静态声明 |
| 动态触达 | **964 / 2272（42%）** | 三场景实测（2026-11-17，本轮未重测），见 findings |
| 例程分母 | code 1135 / ported 380 / **candidate 152** / unported 603 | 结构分母，非完备性证明（`python3 tools/routine_inventory.py --stats`）；candidate=仅命中 Rust 符号名、未按 asm 复核行为等价，不计入已端口（1135 = 380+152+603） |

## 红线（版权口径）

- **仓库不含 ROM 及其二进制衍生数据**（BYO-ROM：使用者自备合法取得的卡带 dump）。
  全部提交历史经审计零版权二进制；`rom/`、`shots/`、`analysis/`、`movies/` 永不入库。
- `reference/seed/`（冻结反汇编 listing）含全量 ROM 字节的十六进制列 —— 转公开前须按
  [docs/methodology.md](docs/methodology.md) §6 做权利评估。
- ROM 指纹与校验：[rom/README.md](rom/README.md) + `python3 tools/verify_rom.py <rom>`
  （USA/NTSC：CRC32 `A2C89CB9`，headerless `70080810`）。
- 游戏数据不入库：`assets/metroid.pack` 由 `crates/pack-tool` 从使用者自备 ROM 提取（gitignored）。

## 仓库结构

| 路径 | 内容 | 入库 |
|---|---|---|
| `AGENTS.md` `prompts/` | AI 纪律总纲 + 四角色契约（decomp-analyst / spec-writer / porter / verifier） | ✅ |
| `crates/game-rules-nes/` `crates/game-domain/` `crates/game-engine/` | NES 保真规则内核（纯逻辑、确定性、无 I/O）、领域模型与引擎语义 | ✅ |
| `crates/game-app/` `crates/game-contract/` `crates/game-pc/` | 应用装配 / 契约测试台 / 产品入口 | ✅ |
| `crates/game-render/` `crates/game-render-nes/` `crates/game-audio-apu/` | 中立呈现契约 / NES 渲染后端 / APU 音频后端 | ✅ |
| `crates/game-platform/` `crates/game-shell/game-shell-pc/` | 平台 trait+泛型运行环 / PC 平台壳 | ✅ |
| `crates/game-data/` | 资产消费端（包格式、`assets` 唯一访问面）；`extract` feature 只服务提取侧 | ✅ |
| `crates/pack-tool/` | `extract` / `verify` / `list`（BYO-ROM 提取器与逐段校验） | ✅ |
| `docs/` | 方法论、管线、findings 考证、rounds 对抗复核、knowledge 知识库、spec 规格 | ✅ |
| `gates/` | 门禁 + ratchet 基线 + git hooks（`python3 gates/cli.py status`；Task 8 后 22 项） | ✅ |
| `tools/` | 可再生工具链（seed 归一化、契约场景驱动、FCEUX L4 对拍、覆盖工具） | ✅ |
| `reference/seed/` | **冻结投影**：规范化 6502 反汇编（sha 锚定） | ✅ |
| `refs/` | 社区参考源码（**submodule 钉死**，只作线索，D5 命名不背书） | ✅ gitlink |
| `rom/` `shots/` `analysis/` `movies/` | ROM、截图产物、trace 工作区、TAS 录像 | ❌ |

## 常用命令

```bash
python3 gates/cli.py status      # 只读预检（SKIP/TOLERATED 显式打印）
python3 gates/cli.py check       # 快层总闸（实测约 8–9s）
python3 gates/cli.py l4                         # L4 FCEUX-wine/gen4 逐采集点对拍（慢层，不进 hook）
python3 tools/contract/run.py check             # 契约场景清单/字段/事件校验
python3 tools/contract/run.py run <id>          # 场景采集/比对（--kernel 仅 modern）
cargo test --workspace                          # 全量测试
```

## 三条不可违的验收纪律

1. **判定权只在门禁**：asm 是唯一真相源（`refs/m1disasm`，逐行读完再实现），commit 带 `bank:addr` 锚。
2. **像素零容差**：L4（FCEUX-wine/gen4 路径）不用阈值、不用白名单兜底；`ram.hex` 是显微镜，不参与 pass/fail。
3. **缺证据 fail-loud**：不静默回退、不猜、不"顺手修 bug"（原版 quirk 一律登记 `docs/bug-ledger.md`）。
