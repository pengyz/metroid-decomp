# metroid-decomp — 《银河战士》(Metroid, NES/6502) 忠实 Rust 重制

以**证据链驱动**的逆向 → 内容管线 → Rust 移植 → 现代化验证流水线。

> 【2026-12-31 更正：去 NES 保真，用户 m46965/m47143/m47164】NES 保真阶段（Stage A）已结束，当前阶段为**去 NES 保真语义、只保留现代化语义**：NES ROM 仅作为内容数据源；内容以 `data/content` 作者源 + `ContentPack` 为唯一规范格式；验收改为 `content-equivalence` 内容转换等价、现代语义规格/60Hz 确定性功能脚本、工程质量门禁与每步独立 verifier（L4 像素矩阵/FCEUX contract/NES 保真门禁已退役或降级）。规划见 [docs/superpowers/plans/2026-12-30-de-nes-fidelity.md](docs/superpowers/plans/2026-12-30-de-nes-fidelity.md)。

> 纪律唯一权威：[AGENTS.md](AGENTS.md)（D1–D8 已锁定决策）；
> 管线设计：[docs/ai-decompile-pipeline.md](docs/ai-decompile-pipeline.md)；
> 内容格式：[docs/spec/room-content-format.md](docs/spec/room-content-format.md)、[docs/spec/content-pack-format.md](docs/spec/content-pack-format.md)；
> 进度看板：[docs/master-plan.md](docs/master-plan.md)。

## 当前入口与架构（2026-12-31 更新）

- **现代产品入口（默认）**：`cargo build --release` → `./target/release/game-pc`（默认自动发现内容包：exe 旁 `content.pak`/`content/dev`、安装数据目录与开发期 `target/content/{content.pak,dev}`；显式 `--content <路径>` 作为覆盖项，可指定 dev bundle 目录或 release `content.pak`；`default-members=["crates/game-pc"]`；窗口/无头/TAS/音频；不含 `--poke`/`--start-*`/`--kernel` 等旧参数；`--config PATH` 输入配置 JSON（默认 `./config.json`），`--rebind ACTION=KEY` 可重绑定键位并原子写回（暂停叠加层提示键名随绑定更新）；Esc 保留为窗口退出键、F12 保留为截图键不可重绑；窗口模式可选 `--borderless` 无边框、`--topmost` 置顶（仅 Windows/macOS 生效，Linux/minifb 0.27 忽略并提示）、F12 截图 PNG（`--screenshot-dir` 输出目录，默认 `./screenshots`，相对进程 cwd，文件名 `screenshot-<帧号>.png`，同名文件会被覆盖）；暂停菜单含 SAVE/LOAD/SETTINGS，设置菜单可开关地图叠加与 HUD 文本读数、循环选择暂停菜单/ F5/F9 使用的存档槽（0..=2）、音量档位（0..=4，4=100%）、窗口缩放（1x..=4x，切换后实时重建窗口并重新启动实时音频）与宽屏可见视口（OFF/ON，切换后实时重建窗口；默认取 `config.json` 的 `settings.widescreen`，`--viewport`/`--widescreen` 显式覆盖），并写回 `config.json` 的 `settings.map_overlay`/`settings.hud_text`/`settings.save_slot`/`settings.volume`/`settings.scale`/`settings.widescreen`；`--scale N`（1..=4）可覆盖配置缩放（随后在设置菜单修改会按有效状态写回 `settings.scale`）；CLI `--save-slot N` 可覆盖配置的存档槽（未指定时取配置值，缺省 0；若随后在设置菜单修改存档槽，将按有效状态写回 `settings.save_slot`）（现代默认开启宽屏与地图叠加：`settings.widescreen=true`、`settings.map_overlay=true`；旧配置缺少 `settings` 或缺少其中字段按现代默认值补全（已保存的显式 `false` 保留，不自动覆盖）；写回失败会告警并保留 dirty 在后续帧重试；脚本/TAS 模式不落盘）；CLI `--map-overlay` 强制开启地图叠加（优先于配置），若随后在设置菜单保存，将按当前有效状态写回 `settings.map_overlay`；配置含 `settings` 时旧版二进制因 `deny_unknown_fields` 会拒绝读取（无降级支持））。`tools/contract/run.py` 仅支持 `--kernel modern`。
- **现代契约测试台**：`cargo build --release -p game-contract` → `target/release/game-contract`；`tools/contract/run.py` 使用它。实现适配器 header 的 `emitter.tool` 仍保留兼容标识 `game-shell-pc`，不表示二进制名。
- **依赖/层分工**：`game-app`（产品装配）/`game-contract`（测试台组合根）/`game-pc`（产品组合根）已拆分；`game-core`（规则、状态、引擎语义与领域值对象/纯编解码的唯一所有者）/`game-render`+`game-render-scene`+`game-render-nes`+`game-render-modern`+`game-audio-apu`（呈现契约/共享场景投影与内容资产/NES 与现代表现后端/音频后端）为核心模块；原 `game-engine`（D0.1）与 `game-domain`（D0.2）已解散并入 `game-core`；`game-shell-pc` 仅保留平台实现（窗口/帧钟/PCM 音频输出/键位配置），依赖为 `game-platform`+`minifb`+`serde`/`serde_json`；`game-platform` 不再持有 APU 状态机。方案见 [docs/design/shell-layering-reintegration.md](docs/design/shell-layering-reintegration.md)。
- **旧核心退役（2026-12-29 Task 8 完成）**：`legacy-core`、`game-leaf`、`game-oracle` 整包及 legacy 路径/字节面门禁已删除；`trace-diff`/`visual-diff`/`proof-checks`/`arch-coupling`/`routine-inventory`/`no-raw-addr`/`raw-surface`/`nes-map`/`semantic-purity` 门禁退役；L4/NES 像素矩阵判定已随去 NES 保真退役（2026-12-31 Task 6，脚本与基线保留为历史证据，不再执行）。历史台账冻结见 `docs/design/legacy-retirement-ledger.md`。
- **当前读数（2027-01-02，清理 Samus 占位素材后）**：内容管线为 `data/content`（作者源 JSON/PNG）→ `pack-tool import-nes/build --profile dev|release` → `target/content`（dev bundle / `content.pak`），运行时 `game-pc` 默认自动发现并安装 `ContentPack`，显式 `--content <path>` 可覆盖；`cargo test --workspace --locked` 1288 passed/1 ignored（`rust_test_count` 基线 1289；`data/content` 含项目 tileset 1000（PNG）与作者房间覆盖 4:40/4:41、HUD 图标 1004（8×8 PNG，导弹图标）与 1005（8×8 PNG，能量图标）；Samus 现代帧表全部复用 NES 精灵页（`crouch_idle` 7 元素、`crouch_aim_*` 各 8 元素、`aim_diag_up_*` 复用完整 NES 上瞄帧；`crouch_fire` 与项目精灵页 1001–1003 占位素材已删除）；现代渲染后端、内容资产、项目 tileset PNG、项目精灵页、现代 UI 文本叠加/暂停叠加层/暂停菜单/设置菜单（含存档槽选择、音量档位与窗口缩放）与持久化开关/区域名横幅/HUD 读数、现代输入配置与输入语义层、音频事件层（`--audio-log` 输出 `events` 语义事件）、窗口显示/截图钩子、项目 PNG 半透明混合、切片 28 项目精灵页示例/切片 29 窗口缩放设置与持久化/切片 30 跳跃缓冲生产接线（Sim::tick 集成 EdgeDecoder+InputBuffer，6 帧缓冲）/切片 31 音频语义事件落盘（SimSession.last_audio_events → game-pc --audio-log）/切片 32 headless 最终帧截图与可见视口应用（`game-pc --headless --screenshot FILE`、`--viewport/--widescreen` 决定截图可见尺寸）/切片 33 项目 PNG 实际瓦片数校验（`game-app` loader 统一校验帧表 index 与房间 tile_id 不越界）/切片 34 headless 逐帧/序列截图（`game-pc --headless --record-dir DIR --record-every N` 从第 1 帧起每 N 帧写 `frame-<帧号>.png`（`(frame-1)%N==0`），可见视口裁剪，与 `--screenshot` 同管线）/切片 35 用户数据目录（`--data-dir DIR` 为未显式指定的 `--config`/`--save-dir`/`--screenshot-dir` 提供 DIR 下的默认路径，显式参数优先，不读 HOME/XDG）/切片 36 开火下蹲帧项目精灵页 1002（`crouch_fire` 6 个项目躯干 + 1 个 NES 开火臂）/切片 37 第二个原创作者房间覆盖 4:41（32×30 原创布局，使用项目 tileset 1000）/切片 38 headless 输入记录/回放（`game-pc --headless --record-input FILE`/`--replay-input FILE`，JSONL 每帧 `frame/lag/reset/pad1/pad2/diagonal_aim`；回放按日志长度或 `--frames` 前缀，支持 reset/lag 语义；verifier 收口补重复字段拒绝、中途软复位与过 intro lock 对角瞄准可观测测试、回放路径摘要与窗口模式拒绝）/切片 39 站姿对角瞄准项目精灵页 1003（`aim_diag_up_0` 的 8 个项目躯干 + 1 个 NES 手臂；`AUTHORED_FRAMES` 与导出器同步；verifier 收口补 bbox/注释/1003 投影回归测试）/切片 40 站姿三方向瞄准复用项目躯干 1003（`aim_diag_up_0`/`aim_diag_down_0`/`aim_down_0` 均 8 个项目躯干 + 各自 NES 手臂几何；`AUTHORED_FRAMES`/生成器/内容断言/投影测试同步）/切片 41 HUD 导弹图标叠加层（`Overlay::Sprite` + 1004 项目精灵页，`game-render-modern` 绘制、`game-render-nes` 忽略，`hud_overlays` 输出图标与移位后的导弹文本）后更新；切片 42 蹲姿三方向瞄准复用项目躯干 1001（`crouch_aim_diag_up`/`crouch_aim_diag_down`/`crouch_aim_down` 均 6 个项目躯干 + 各自 NES 手臂，生成器/帧表/AUTHORED_FRAMES/内容与投影断言同步）/切片 43 HUD 能量图标项目精灵叠加层（1005 项目精灵页，HUD 能量图标在 `(8,208)`、能量文本移到 x=18，生成器/manifest/内容与渲染断言同步）/切片 44 宽屏设置项持久化与运行时切换（`settings.widescreen` 2027-01-02 更正为现代默认 true；设置菜单 WIDESCREEN 项切换并写回配置；`--viewport`/`--widescreen` 显式参数优先于配置；窗口在宽屏切换后重建；headless 截图遵循配置宽屏）后更新）【2027-01-02 更正】切片 28/36/39/40/42 曾引入的项目 Samus 精灵页 1001–1003 与 `crouch_fire` 帧已按用户要求全部删除，生成器/测试/文档同步清理；蹲姿前向开火复用 `crouch_idle`，子弹起点为立绘半高（`CROUCH_FIRE_ORIGIN_Y_SHIFT=5`）。`gates/cli.py check` **PASS=22 / FAIL=0 / SKIP=0 / TOLERATED=0**（前提：存在 `data/content/manifest.json` 与已生成 `target/seed/content.json`；否则 `asset-pack` 显式 SKIP，读数 PASS=21/SKIP=1；`target/content` 不是该门禁的读取对象；selftest 100/100；`content-equivalence` 0 差异，checksum `4970ebfdfc7a…`）；现代默认已开启宽屏与地图叠加（`settings.widescreen=true`、`settings.map_overlay=true`；`--viewport`/`--widescreen`/`--map-overlay` 保留为覆盖项，legacy 体验请回到 `legacy-nes-semantics` 标签）。`l4`/`completeness-ratchet`/`bankvars` 已从 GATES 与 CLI 子命令退役（脚本/基线保留为历史证据）。`tools/contract/run.py` 为历史/过渡项。下方 2026-11-23 状态表为历史快照，保留不改。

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
| `crates/game-core/` | 规则内核 + 领域类型 + 引擎语义（纯逻辑、确定性、无 I/O） | ✅ |
| `crates/game-app/` `crates/game-contract/` `crates/game-pc/` | 应用装配 / 契约测试台 / 产品入口 | ✅ |
| `crates/game-render/` `crates/game-render-scene/` `crates/game-render-nes/` `crates/game-render-modern/` `crates/game-audio-apu/` | 中立呈现契约 / 共享场景投影与内容资产 / NES 渲染后端（`--index-face` 诊断） / 现代渲染后端（默认） / APU 音频后端 | ✅ |
| `crates/game-platform/` `crates/game-shell/game-shell-pc/` | 平台 trait+泛型运行环 / PC 平台壳 | ✅ |
| `crates/game-data/` | 资产消费端（包格式、`assets` 唯一访问面）；`extract` feature 只服务提取侧 | ✅ |
| `crates/pack-tool/` | `extract`/`import-nes`/`build`/`verify`/`list`/`equivalence`（BYO-ROM 提取、内容源编译、seed 导入、MDPK 构建与内容等价校验） | ✅ |
| `docs/` | 方法论、管线、findings 考证、rounds 对抗复核、knowledge 知识库、spec 规格 | ✅ |
| `gates/` | 门禁 + ratchet 基线 + git hooks（`python3 gates/cli.py status`；Task 8 后 22 项） | ✅ |
| `tools/` | 可再生工具链（seed 归一化、契约场景驱动、FCEUX L4 对拍、覆盖工具） | ✅ |
| `reference/seed/` | **冻结投影**：规范化 6502 反汇编（sha 锚定） | ✅ |
| `refs/` | 社区参考源码（**submodule 钉死**，只作线索，D5 命名不背书） | ✅ gitlink |
| `rom/` `shots/` `analysis/` `movies/` | ROM、截图产物、trace 工作区、TAS 录像 | ❌ |

## 常用命令

```bash
python3 gates/cli.py status      # 只读预检（SKIP/TOLERATED 显式打印）
python3 gates/cli.py check       # 总闸（22 项：含 content-equivalence / content-boundary / rust-tests / 质量门禁）
cargo run -q -p pack-tool -- import-nes --rom "rom/Metroid (USA).nes" --out target/seed --force
cargo run -q -p pack-tool -- build --profile dev --content data/content --seed target/seed/content.json \
    --rom "rom/Metroid (USA).nes" --out target/content --force
cargo run -q -p game-pc -- --headless --frames 60   # 默认自动发现 target/content/dev；运行时只读构建产物
cargo run -q -p game-pc -- --content target/content/dev --headless --frames 60 --screenshot shots/headless.png  # 显式 --content 覆盖 + 最终帧可见视口 PNG
cargo run -q -p pack-tool -- equivalence --report target/equivalence.json --rom "rom/Metroid (USA).nes"
cargo test --workspace --locked  # 全量测试
```

（`gates/cli.py l4` 与 `tools/contract/run.py` 已随去保真退役/降级为历史脚本与证据，不作现行验收门。）

## 三条不可违的验收纪律

1. **判定权只在门禁与规格**：内容转换等价由 `content-equivalence` 门禁判定；现代语义由 `docs/spec/` + 60Hz 确定性功能脚本 + 每步独立 verifier 判定。
2. **缺证据 fail-loud**：不静默回退、不猜；验证失败必须定位根因，不许调阈值/加白名单掩盖。
3. **保真历史归档**：NES 保真期行为、quirk 与像素矩阵作为历史证据保留（`docs/bug-ledger.md`、legacy tag），不作为现行运行时/验收要求。
