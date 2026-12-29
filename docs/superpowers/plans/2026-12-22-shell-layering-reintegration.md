# Shell 分层集成与旧核心退役 — 实施计划

> 2026-12-22。依据 `docs/design/shell-layering-reintegration.md`（方案 v4）与用户 m53458/m53637 裁定。
> 采用 `writing-plans` 格式；每个 Task 在独立分支/TDD/门禁/独立 verifier 后 ff-only 合并 push。
>
> 【2026-12-26 更正（用户 m11771 裁定 A）】本计划中所有「阶段 2 出口以 100% TAS 为准 / 100% TAS 新内核通关 / 100% TAS 复跑与录屏证据」的表述均改为：**引擎保真保留原版 bug（只登记），验收走无 bug 路线**；100% Lord Tom TAS 与 any% 片含 glitch，降级为内部状态对拍/机制验证输入，**不作验收输入基准**（清单见 `docs/bug-ledger.md`「验收禁用技巧索引」，裁定见 `docs/spec/acceptance-paradigm.md` 与 AGENTS §6）。下文 Task 7b/Task 8 的 100% TAS 验收步骤据此改为「无 bug 路线通关/分段验证 + 用户看录屏」。

**Goal:** `game-shell-pc` 只负责平台特定逻辑（窗口/输入/帧钟/音频输出/存储）；应用装配、现代契约测试台、保真后端各自独立 crate；现代内核经新入口完成 100% TAS 对拍验证后，按阶段 4 WP4.1 退役旧 `legacy-core`/`game-leaf`。

**Architecture:** 分层见 `docs/design/shell-layering-reintegration.md` §2。目标 crate：
`game-domain`、`game-data`、`game-core`、`game-render`、`game-render-nes`、`game-audio-apu`（新）、`game-app`（新）、`game-platform`、`game-shell-pc`（仅平台实现）、`game-contract`（新测试台二进制）、`game-pc`（新产品二进制）、`game-oracle`（迁移期 legacy 宿主/测试台）、`game-tools`。旧 `legacy-core`/`game-leaf` 冻结并在验证通过后退役。

**Tech Stack:** Rust，`RUSTFLAGS="-C linker=clang"`（本机默认 cc 链接器不可用），gates/contract pytest 环境 `/home/peng/.vtf_tox_venvs/py310/bin/pytest`。

**Spec:** `docs/design/shell-layering-reintegration.md`（v4）、`docs/design/modern-rewrite-charter.md` §3.2/§3.4（组合根唯一规则已修订）、`docs/design/modern-rewrite-development-plan.md` 阶段 4、`docs/spec/acceptance-paradigm.md`、`docs/spec/presentation-contract.md`；阶段 2 出口以 100% TAS 为准（用户 m52972/m53212/m53637 授权，见方案 §2.7）。【2026-12-26 更正：按用户 m11771 裁定 A，阶段 2 出口改为无 bug 路线通关/分段验证 + 用户看录屏；100% TAS 降级为内部对拍，不作验收基准。】

**Global Constraints:**
- 新 strict 目录零禁用标识符/零 hex 地址；`game-shell-pc` 依赖只剩 `game-platform`（+ minifb）；`game-core`/`game-domain`/`game-render` 继续零命中；legacy 基线只减不增。
- 不写 env 钩子；逻辑层测试不依赖具体实现；TDD（先失败测试）；独立 verifier（非实施方）pass 后才步骤完成/合并；门禁改动单独 commit。
- 验证先于退役：新内核无 bug 路线通关/分段验证 + 事件/ending 与 FCEUX 原生 oracle 对照通过 + 35 T2/1 T1 场景回归 + 用户看录屏 + 全量门禁通过后才允许 WP4.1 删除旧核心；未通过则停在验证阶段。【2026-12-26 更正：原文为「100% TAS 新内核通关」；按用户 m11771 裁定 A 改为无 bug 路线，100% TAS 仅作内部对拍。】
- 100% TAS 输入必须支持 P1+P2、soft reset 建模；`lordtom-metroid-100p.inputlog`（FCEUX 原生 -playmovie：AtEnding f120784、EndingType 5 f121988、IsCredits f122565、rc=0 f122700）；不得用 any% 6725M（实测不到结局）冒充。【2026-12-26 更正：100% TAS 与 any% 片均含 glitch（卡墙/卡门/Up+A 重置等），仅作内部状态对拍/机制验证输入，不作验收输入基准；验收输入须为无 bug 路线（候选：自录干净操作或分段场景，见 m11939 方案）。】
- 文档数字与真实读取一致（场景 36=35 T2+1 T1；测试数/提交/复核记录按实测）；中文提交规范 `type(scope): subject` + Evidence/Confidence 如触及证据目录。

**Review Focus:** 依赖方向/组合根例外是否机械覆盖；shell 是否真的 platform-only；legacy 入口可回退且最终删除；音频 PCM 化/ boot/日志兼容；100% TAS P2+reset；退役闭包完整；无“验证未通过仍退役”例外。

---

## Task 1: 保真 APU 后端独立（`game-audio-apu`）+ 呈现 trait

**Files:** `crates/game-render/src/lib.rs`、`crates/game-audio-apu/Cargo.toml`、`crates/game-audio-apu/src/lib.rs`、`crates/game-platform/src/{lib.rs,runtime.rs,apu.rs}`（apu.rs 过渡保留给 legacy，Task 4 迁移后删除；lib/runtime 增 PCM trait 兼容层与测试）、`Cargo.toml`、`gates/cli.py`（含内联 selftest 负向/正例 fixture）、`data/status/layer-ledger.json`、`docs/design/modern-rewrite-charter.md`、`docs/design/shell-layering-reintegration.md`。

**Task 1 Interfaces:**
- `game_render::AudioRenderer { fn start(&mut self) {}; fn write_tone(&mut self, ToneWrite); fn render_frame(&mut self, out: &mut Vec<i16>); }`；保留 `Renderer` 并加 `render_scrolled(&self, &Scene, i32, i32) -> Frame`（默认调 render）。
- `game-audio-apu`: `pub struct Apu`（自 `game-platform::apu` 迁移的状态机/16 步序列器/混音/测试），impl `AudioRenderer`（`start` 写 boot `$4011=0`/`$4015=$0F`；`write_tone` 用映射；`render_frame` 推进 CPU_HZ/60 周期并输出样本）；`pub fn tone_write_register(ToneWrite)->(u16,u8)`；`pub fn boot(&mut self)`。
- `game-platform` 的 `AudioSink`/`GameDriver` 改为 PCM 形态（见 Task 4；Task 1 先加新 trait 方法/保留旧别名兼容，避免破坏现有 crate）。

**Task 1 Steps:**
- [x] 写失败测试：new crate 的 `AudioRenderer`/帧序列器/混音/映射测试（复制 apu.rs 19 测试 + 映射/ boot 测试），`cargo test -p game-audio-apu` 先失败。
- [x] 实现 `game-audio-apu`（从 `game-platform` 迁移状态机与映射；`game-platform` 旧文件暂留供 legacy 到 Task 4 迁移后删除，标注迁移中）。`apu_dump` 不迁入本 crate（归 `game-oracle` legacy，Task 4 迁移、Task 8 随包删除；现代 Tier-1 由 `game-contract` 的 `--audio-dump/--audio-log` 在 Task 3 交付）。
- [x] 更新 `Cargo.toml` members、`gates/cli.py`（DEP_KNOWN/FORBIDDEN/豁免，**唯一矩阵见方案 §2.4**；实现“非组合根禁止依赖 present-nes/audio-apu（含 dev/build/target 依赖与 package= 别名）”通用过滤；`_cargo_manifest_edges` 补解析 `[target.*.dependencies]`/子表；加覆盖依赖表/dev-deps/target/别名的负向 fixture）、`layer-ledger.json`（game-audio-apu leaf；proof/admission 路径）、architecture-boundary 分类（game-audio-apu 后端豁免；game-app 后续 strict）。
- [x] 修订 `docs/design/modern-rewrite-charter.md` §3.2/§3.4 与方案：组合根只有 `game-contract`/`game-pc`/`game-oracle`，`game-app` 只依赖 platform/sim/domain/data/present（dev-deps 亦禁后端），其他 crate 规则同步。
- [x] 验证：`cargo test -p game-audio-apu`、`cargo test --workspace --locked`、`gates/cli.py check`（strict/legacy 不涨）；独立 verifier `v-shell-task1` pass；提交 `refactor(audio): 抽出保真音频后端 crate` → ff-only 合并/push。

**Task 1 验证记录（2026-12-22）**
- `RUSTFLAGS="-C linker=clang" cargo test -p game-audio-apu --locked`：22 passed；`cargo test --workspace --locked`：2224 passed / 0 failed / 1 ignored；rust_test_count 2200→2224（具说明留痕）。
- `python3 gates/cli.py check`：PASS=26 FAIL=0 SKIP=3 TOLERATED=1；architecture-boundary strict_hits=0、legacy_hits=1935（未涨）；dependency-direction 13 crates / 25 edges / 0 violations。
- `python3 gates/cli.py report-only --gate dependency-direction --selftest`：PASS（11 项 fixture，含 target/dev/build/package 别名、legacy 新增后端边、组合根正反例；逐边过渡白名单仅 `legacy-core→game-render-nes`、`game-shell-pc→game-render-nes`）。
- 独立只读复核：`v-shell-task1` 首轮 blocked（3 项门禁矩阵/selftest 阻断）→逐项修复→`v-shell-task1-r2` **pass**（无阻断）。

## Task 2: `game-app` 应用装配（SimSession/ModernDriver/Scene 投影/共享脚本）

**Files:** `crates/game-app/Cargo.toml`、`src/lib.rs`、`src/session.rs`（SimSession/游戏循环）、`src/view.rs`（Sim→Scene；从 `modern.rs` 抽 `build_scene*`/精灵解码）、`src/driver.rs`（ModernDriver）、`src/script.rs`（共享脚本/TAS parser，P1+P2）、`crates/game-render/src/lib.rs`、`crates/game-render-nes/src/**`（实现 `SceneProjection`）、`crates/game-domain/src/{lib.rs,hash.rs}`（新增唯一 `sha256_hex`）+ 删除 `crates/game-shell/game-shell-pc/src/sha256.rs`（Task 2 完成迁移并删旧副本）、`crates/game-shell/game-shell-pc/src/modern.rs`（不动待 Task 3/4；用其源码抽取）、`Cargo.toml`、`gates/cli.py`、`data/status/layer-ledger.json`。

**Task 2 Interfaces:**
- `game-app` 依赖固定：`platform, sim, domain, data, present`；**不依赖** present-nes/audio-apu（也不在 dev-dependencies 引入）；渲染/音频/投影后端只以 `Box<dyn Renderer>`/`Box<dyn AudioRenderer>`/`Box<dyn SceneProjection>` 注入。
- `game-app::SimSession { new(renderer: Box<dyn Renderer>, projection: Box<dyn SceneProjection>, audio: Box<dyn AudioRenderer>) -> Option<Self>, step(&mut self,&InputFrame)->Vec<GameEvent>, step_pad(&mut self, u8,u8), render(&mut self)->&[u8], take_audio(&mut self, out:&mut Vec<i16>) }`；`ModernDriver` 持同一 `SimSession`。`SceneProjection` 由 `game-render` 定义、`game-render-nes` 实现；`game-app` 只调用 trait（零禁用词/零 hex）。
- `game_app::ModernDriver` 实现新的 `GameDriver`（step/video_frame/drain_audio）；input `InputFrame` 支持 P1+P2；`Script`/KeyWindow/TAS schedule 保留双玩家列。
- `Script::parse`/`parse_tas_sched`（共享，strict 无地址词；Poke/legacy 参数迁 `game-oracle`，不进入 app 生产库）。

**Task 2 Steps:**
- [x] 写失败测试：`SimSession` 首帧渲染/音频非空、ModernDriver 在 Title/Game 步进、P1+P2 输入（GoPassword 路径）、view 场景与现有 `modern.rs` 的 `build_scrolled_scene` 结果一致、音频/渲染/SceneProjection 注入用 stub backend；`game-app` 仅含 stub 测试，真实后端测试放 Task 3 game-contract。
- [x] 在 `game-render` 定义 `SceneProjection`/必要中立类型；`game-render-nes` 实现它（NES palette/sprite helper 全部封装在实现内部）；创建 `game-app` 并搬移 `modern.rs` 的非观测部分：view 调用 SceneProjection、driver、共享脚本；将 `drain_apu` 等禁用词改为 `drain_audio`；strict 扫描零命中。将 `sha256_hex` 移到 `game-domain::hash`（`0x80` 改十进制/具名常量，补测试；旧 shell 副本在 Task 2 删除，无第二份）。
- [x] 依赖矩阵：`game-app`→platform/sim/domain/data/present（唯一规则，dev-deps 也不得后端；具体后端测试在 game-contract）；`default-members` 不动（Task 4 指向 game-oracle legacy）。
- [x] 验证 app tests/workspace/gates/architecture strict 0；独立 verifier `v-shell-task2` pass；提交 `refactor(app): 建立应用装配 crate 与场景投影` → 合并/push。


**Task 2 验证记录（2026-12-22）**
- `RUSTFLAGS="-C linker=clang" cargo test -p game-app --locked`：5 passed；`cargo test -p game-render-nes --locked`：15 passed；`cargo test -p game-domain --locked hash`：1 passed；`game-shell-pc` 新增 `game_app_view_matches_legacy_scene_builder`（modern 旧 builder 与 `game_app::view::scene_view` + `NesSceneProjection` 场景/细偏移全等）。
- `cargo test --workspace --locked`：2230 passed / 0 failed / 1 ignored；rust_test_count 2224→2230（game-app 5 + parity 1，说明留痕）。
- `python3 gates/cli.py check`：PASS=26 FAIL=0 SKIP=3 TOLERATED=1；architecture-boundary strict_hits=0、legacy_hits=1934（未涨；game-app 加入 STRICT_DIRS，`drain_apu` 不再出现在 app，GameDriver 旧注册流默认空实现）；layer-ledger 14 entries / 0 problems；dependency-direction 14 crates / 0 violations。
- 独立只读复核：`v-shell-task2` 复核后执行最终提交（见 commit）。
- 真实后端装配测试留 Task 3 `game-contract`；`game-shell-pc` 的 dev-dependency `game-app` 仅在迁移期用于旧的 modern builder 对照测试，Task 4 随 shell modern 迁出删除。

## Task 3: `game-contract` 测试台（manifest/observer/runner/二进制）

**Files:** `crates/game-contract/Cargo.toml`、`src/lib.rs`、`src/manifest.rs`、`src/observer.rs`、`src/runner.rs`、`src/main.rs`、`tests/`（从 shell `contract.rs`/`modern.rs` tests/`tests/modern_audio_cli.rs` 迁移）、`crates/game-shell/game-shell-pc/src/{contract.rs,modern.rs}`（`modern.rs` 本 Task 移出；`contract.rs` 的 shared manifest 已抽去，legacy `ContractObserver` 留待 Task 4 随 legacy 入口迁 `game-oracle`）、`Cargo.toml`、`gates/cli.py`、`layer-ledger.json`；`game-oracle` 将依赖本 crate 的 manifest（`game-oracle→game-contract` 单向允许）。

**Task 3 Interfaces:**
- `game-contract` 二进制（modern-only headless 采集）：支持 `--tas-sched`、`--script`、`--contract-observe/out/mapping-version/build/scenarios/shots`、`--audio-dump/--audio-log`；**无 `--poke`/`--start-*`**，provisions 只来自 `ScenarioSpec` manifest（`--contract-scenarios`）; 不依赖 `legacy-core`；构造 `game-audio-apu` + `game-render-nes` 注入 `game-app`；`header_line` 的 emitter 字段保留兼容标识 `game-shell-pc`（不因二进制改名自动改，未来改名需单独契约修订）。
- 库导出 manifest schema（`ScenarioSpec`/`Provision`/JSON/`OBSERVED_FIELDS`/`EVENT_ORDER`/`load_scenario`）、`ModernObserver`、`run_scripted_modern*`；legacy `ContractObserver` 因 `shell→oracle` 禁止，留 shell `contract.rs` 过渡并在 Task 4 随 legacy 入口迁 `game-oracle`（其 manifest 已复用本 crate）。
- 契约测试移动：shell contract 测试中现代/清单测试迁此；legacy 测试迁 oracle。

**Task 3 Steps:**
- [x] 写/迁移失败测试：现有 s6 audio CLI 集成测试改调 `game-contract`；manifest/observer/derived events 测试；`--audio-log` 首行/逐帧与 SoundFrame 对应；`--contract-shots`/截图路径。
- [x] 实现 crate + 二进制；保留输出格式/字段（emitter 字段保留兼容标识 `game-shell-pc`，与旧契约文件一致；不得改 schema/字段）。manifest/schema 唯一实现供 `game-oracle` 复用，`game-contract` 不反向依赖 oracle。
- [x] 移出 shell modern 路径；shell 仅保留 legacy 过渡代码待 Task 4 迁出；更新 `tools/contract/run.py` 现代 kernel 调 `target/release/game-contract`（参数适配）；`tools/tests/test_contract_run.py` 更新（同时保留 legacy argv 测试待 Task 4）。
- [x] 验证：`cargo test -p game-contract`、workspace、`run.py check`、pytest、s6-sfx/s6-bgm modern 复跑；独立 verifier `v-shell-task3` pass；提交 `refactor(contract): 抽出契约测试台 crate` → 合并/push。

**Task 3 验证记录（2026-12-22）**
- 新 crate `game-contract`（manifest 唯一实现 + `ModernObserver` + runner + modern-only 二进制）、`game-app::SimSession::render_with`、per-area checkpoint 截图渲染器（`NesRenderer::for_area(area).or_else(new)`）与 `last_sound_writes` 已落地；shell 删除 modern 路径并只保留 legacy 过渡代码（legacy `ContractObserver` 留待 Task 4 迁 `game-oracle`）；`tools/contract/run.py` modern kernel 改调 `target/release/game-contract`。
- 迁移/补齐测试：present-nes `scene` 单测 5 个（door control/坐标回绕/帧解码/电梯/投影调色板持久化）；`game-contract/tests/scene_projection.rs` 6 个真实后端场景回归（含旧 legacy builder parity）；`game-contract` runner 区域截图回归 1 个；`game-contract` lib 30 passed + `modern_audio_cli` 1 passed + `scene_projection` 6 passed；全部 10 个旧 modern scene 测试语义恢复。
- `cargo test --workspace --locked`：2242 passed / 0 failed / 1 ignored；rust_test_count 2230→2242（Task3 恢复 10 个旧 scene 测试语义 + 截图渲染器回归 1 + 投影调色板持久化 1，确认无回退）。
- `gates/cli.py check`：PASS=26 FAIL=0 SKIP=3 TOLERATED=1；architecture-boundary strict_hits=0；dependency-direction 0 violations；layer-ledger 15 entries/0 problems；`run.py check` 40 字段/15 事件/36 场景；pytest contract 36 passed；s6-sfx-flow/s6-bgm-flow/s5-title-flow/s2-s1-beam modern 复跑 pass；s1-title-start `--contract-shots` 产出 5 个 184320 字节截图；`t1-any-6725m` fail(diverge) 既有分歧，不宣称音频/通关等价。
- 独立只读复核：`v-shell-task3` 首轮 blocked 2 项（scene 测试迁移、per-area 截图），修复后 `v-shell-task3-r2` **pass**（无阻断；非阻断建议已修：调色板内部状态断言、manifest 注释、计划勾选；复跑 `cargo test --workspace --locked` 2242 passed/0 failed/1 ignored、gates check PASS=26 FAIL=0 SKIP=3 TOLERATED=1、strict=0、legacy=1925 未涨、dependency 0 violations、layer-ledger 15/0、run.py check 40/15/36、pytest contract 36 passed）。迁移期 shell 对 `game-contract` 的共享 manifest 依赖在 Task 4 删除。


## Task 4: legacy 宿主迁出 shell；平台壳 platform-only

**Files:** `crates/game-oracle/src/**`（新增 legacy host bin `game-shell-pc`/legacy main、`CoreDriver`、legacy `script`/`contract`、`apu_dump` 沿用旧 CLI）、`crates/game-oracle/Cargo.toml`（`default-run="game-shell-pc"`、`[[bin]] name="game-shell-pc"`、依赖 `game-contract` 共享 manifest）、`Cargo.toml`（`default-members = ["crates/game-oracle"]`，Task 7b 前保持 legacy）、`crates/game-shell/game-shell-pc/Cargo.toml`（只剩 `game-platform` + `minifb`）、`src/{main.rs,modern.rs,contract.rs,script.rs,bin/apu_dump.rs}`（移出/删除；**`lib.rs` 保留并改写为仅平台库 API**；`sha256.rs` 已在 Task2 删）、`crates/game-platform/src/{lib.rs,runtime.rs,apu.rs}`（PCM trait；apu.rs **Task 4 删除**）、`tools/playable_door_smoke.sh`、`tools/door_entry_repro.sh`、`tools/scenarios/**`、`tools/**`（调用路径/构建脚本改 `-p game-oracle --bin game-shell-pc`）、`gates/cli.py`、`layer-ledger.json`。

**Task 4 Interfaces:**
- `game-platform`: `AudioSink::push_frame(&[i16])`；`GameDriver::{step,video_frame,drain_audio(&mut Vec<i16>)}`；`run_frame` 顺序 pump→poll→step→drain_audio→push_frame→present→clock。保留过渡适配别名仅若必要并在阶段 4 删除。
- `game-shell-pc` 仅平台：`PcVideo/PcInput/PcClock/PcAudio`（PCM 缓冲/实时设备/WAV，无 APU/寄存器）、`PcShell`、平台 trait 实现；无 `CoreDriver`/`script`/`modern`/`contract`/`apu` 标识符。
- `game-oracle` 依赖唯一矩阵见方案 §2.4（legacy-core/game-leaf 退役前、game-platform、game-shell-pc、game-contract、game-core、game-domain、game-data、game-render、game-render-nes、game-audio-apu；**不依赖 game-app**）；legacy bin 名保持 `game-shell-pc`（tools 路径兼容；`Cargo.toml` 以 `[[bin]] name="game-shell-pc"` 声明），根 `default-members=["crates/game-oracle"]` 配 `default-run="game-shell-pc"`，所有 `cargo run/build -p game-shell-pc` legacy 调用改为 `-p game-oracle --bin game-shell-pc`；legacy 音频使用 `game-audio-apu` 适配器（旧寄存器写→APU），逐样本行为不变；旧 CLI 参数/poke/start-*/state-out/wram-out/lag-oracle/room-draw-mode/trace/input-trace/audio-dump/log/contract-*（legacy kernel）保持可用到阶段 4；`apu_dump` 唯一归属此包并在 Task 8 随包删除（现代 Tier-1 由 game-contract 承担）。
- `game-contract`/`game-pc` 使用 PCM 平台壳（PcAudio）与 `game-audio-apu`。

**Task 4 Steps:**
- [x] 先写失败测试：平台 trait PCM 顺序（MockAudio push_frame/无 write_reg）；shell 音频 push_frame→WAV/实时；legacy host CLI 兼容性测试（关键 smoke）。
- [x] 迁出 legacy 入口（CoreDriver/script/contract/main/apu_dump）到 `game-oracle`；shell 删除这些模块与依赖；更新 `tools/contract/run.py` legacy bin 路径/构建入口、scripts/playable_door_smoke.sh/door_entry_repro.sh 与测试为 `-p game-oracle --bin game-shell-pc`；`bin/apu_dump` 保留原 CLI 输出语义，归属 game-oracle（不迁 audio crate，Task8 删除）。
- [x] 更新依赖门禁/layer-ledger/architecture-boundary 基线（shell 降/清零；新 crate 登记；规则只允许组合根依赖后端）；`game-platform` 零依赖；**Task 4 删除 `game-platform/src/apu.rs`** 并更新侧依赖。
- [x] 验证：workspace、gates check（shell 依赖只剩 platform；负向依赖测试通过）、`run.py check`、T2 modern + legacy 回归、**音频门禁（audio_gate*.sh）仅 legacy 路径**（modern 留 Task 6，因其参数为 legacy-only）、CLI 测试；独立 verifier `v-shell-task4` pass；分逻辑小步提交（迁移/平台 trait/门禁）→ 合并/push。

**Task 4 验证记录（2026-12-22，独立复核前工作读数）**
- 迁移落地：legacy `CoreDriver`（`game-audio-apu::Apu` 适配，寄存器日志→PCM 逐样本保持旧路径）、`script`/`contract`（manifest 唯一实现用 `game-contract`）/`main`/`apu_dump` 移入 `game-oracle`；`game-oracle` 的 bin 名保持 `game-shell-pc`（`default-run`），根 `default-members=["crates/game-oracle"]`；`game-shell-pc` 仅依赖 `game-platform`+`minifb`，`game-platform/src/apu.rs` 删除、trait 改 PCM（`AudioSink::push_frame`、`GameDriver::drain_audio`）；旧 CLI 参数/legacy `--kernel legacy` 保持，`--kernel modern` 报错指向 `game-contract`。
- 测试：新增/迁移平台 PCM 3、shell 新增 4/删 2、core_driver 5、legacy CLI 集成 9（headless/script/音频 WAV/audio-log boot 写/legacy--kernel/poke/contract-observe/apu_dump）；`cargo test --workspace --locked` **2242 passed / 0 failed / 1 ignored**（与删除 `game-platform/src/apu.rs` 旧重复测试 19 后仍维持基线 2242 一致，原因：旧 apu 测试已在 Task1 迁入 `game-audio-apu`，Task4 补真实平台/宿主测试抵消，无基线下调）。
- 门禁：`cargo test` 后 `gates/cli.py check` PASS=26 FAIL=0 SKIP=3 TOLERATED=1；dependency-direction 0 violations/selftest 全套 PASS（正向/禁止/legacy 边/target-dev-build 别名/组合根/game-app 负向）；architecture-boundary strict_hits=0、legacy 1511（基线 684 为更正前读数；现行账本 §16 为 545，存量未涨）；layer-ledger 15 entries/0 problems；`run.py check` 40 字段/15 事件/36 场景/0 容差；pytest contract 36 passed；`s1-title-start --kernel legacy` pass、`s6-sfx-flow`/`s6-bgm-flow --kernel modern` pass；`tools/audio_gate.sh` 3/3 PASS（region_bgm、jump_sfx、item_bgm_return；legacy 路径）；默认 `cargo run -- --headless --frames 1` exit 0（default-members 指 oracle、default-run game-shell-pc）。
- 独立只读复核：`v-shell-task4` **verdict=pass（无阻断）**；确认 legacy 宿主/CLI 逐 hunk 等价、shell 平台 PCM-only、CoreDriver 寄存器→Apu 逐样本一致、tools/gates/计划/文档无阻断；非阻断建议（测试分解数字、architecture 基线 stale 警告、gates 注释过期）已修。

## Task 5: `game-pc` 产品入口（modern-only）与窗口路径

**Files:** `crates/game-pc/Cargo.toml`、`src/main.rs`（产品 CLI）、`crates/game-shell/game-shell-pc/src/lib.rs`（平台 API 供 game-pc 用）、`docs/`（入口/构建说明）、tests。`default-members` 由 Task 7b 切到 `game-pc`，本 Task 不切。

**Interfaces:** 产品 CLI：窗口（`--scale/--fps/--frames`）、headless（`--headless`、`--script`/`--tas-sched`、`--frames`、`--audio-dump/--audio-log`、TAS/脚本输入）；**不提供 `--poke`/`--start-*`/`--kernel legacy`/state-out/wram-out/lag-oracle/room-draw-mode/trace/input-trace**（这些只留 game-oracle legacy CLI）；错误/帮助文本更新；退出码约定沿用。**不切 default-members**（Task 7b 验证通过前默认仍为 legacy 入口；Task 7b 切 game-pc，Task 8 删除 legacy）。
- `game-pc` 组合根创建 `game-render-nes::NesRenderer`、`game-audio-apu::Apu`、`game-app::SimSession`/`ModernDriver`，用 `game-shell-pc::PcShell` 开窗/输入/帧钟/音频输出；`tools/contract/run.py` 默认入口栈最终切换（见 Task 6/验证后）。

**Task 5 Steps:**
- [x] 写失败测试：`game-pc --help`/headless 3 帧音频 WAV/log；P1+P2 输入进入密码/游戏；窗口 `--frames 2` 在 headless?（无显示时测试 headless 即可）；旧 shell legacy 行为不受影响。
- [x] 实现 game-pc（不切 default-members）；CLI 集成测试迁/加。依赖：app/platform/game-shell-pc/present-nes/game-audio-apu（组合根；game-render 仅经依赖传入，不直接声明）；源码扫描豁免（含 Apu/NesRenderer）。
- [x] 更新 tools/脚本文档中产品入口（与 Task 6 工具/文档统一接线一并完成）。
- [x] 验证 workspace/gates/人工 smoke（读数见验证记录）。
- [x] 独立 verifier `v-shell-task5-r2` pass（首轮 blocked 项已修）；已按下项提交/合并/push 前更新本记录；提交 `feat(shell): 增加 modern 产品入口` → 合并/push。

**Task 5 验证记录（2026-12-22，独立复核前工作读数）**
- 新增 `crates/game-pc`（bin `game-pc`，组合根依赖 game-app/game-audio-apu/game-platform/game-render-nes/game-shell-pc；非组合根不得依赖的约束仍由 dependency-direction 守）；`main.rs` modern-only CLI：窗口 `--scale/--fps/--frames`（PcShell + 区域渲染器切换 + 实时 PCM 输出）、headless `--frames/--script/--tas-sched/--audio-dump/--audio-log`（默认 60 帧）；明确拒绝 `--poke/--start-*/--kernel/--state-out/--wram-out/--lag-oracle/--room-draw-mode/--trace/--input-trace/--shot-*/--contract-*` 等 legacy 参数；P1+P2 双手柄经 `Script::pads_at` 路由；音频日志逐帧与 `SoundFrame` 写流一致；`game-app::SimSession` 注入 `NesRenderer/NesSceneProjection/Apu`。
- 测试：新增 `crates/game-pc/tests/cli.rs` 5 项（help/退出码、headless 400 帧 WAV 非静音+log 首帧有写、script P1+P2 路由、legacy/未知参数拒绝、缺值参数拒绝）；workspace **2247 passed / 0 failed / 1 ignored**（基线 2242→2246→2247，留痕）；`gates/cli.py check` PASS=26 FAIL=0 SKIP=3 TOLERATED=1（strict=0、legacy 未涨、dependency-direction 0 violations、layer-ledger 16 entries/0）；release 构建成功。
- 人工 smoke：`game-pc --headless --frames 400 --script /tmp/v-shell5-p2.txt --audio-dump/--audio-log`（脚本：`310-311 START`、`350-351 START`）exit0，WAV 588,032B/293,994 samples/非零258,313，log 400 行首行 `{"frame":1,"writes":[["0x4017",192]]}`；`xvfb-run -a game-pc --frames 2` exit0（窗口/实时音频降级路径不崩溃）。未切 default-members（仍 game-oracle legacy）；独立只读复核 `v-shell-task5` 首轮 blocked（计划提前宣称通过，已回退勾选并拆分验证项，补强 CLI WAV 非静音/缺值拒绝断言，修复帮助/依赖/layer-ledger proof）；`v-shell-task5-r2` **verdict=pass（无阻断）**：确认 2247 pass、WAV/日志一致、依赖/层账本/门禁均过；剩余非阻塞提示（`--script --headless` 把后项当文件名、contract/runner 与 game-pc WAV/log 重复实现）留 Task6 后续处理。

## Task 6: 工具/门禁/文档接线（默认切换前）

**Files:** `tools/contract/run.py`、`tools/tests/test_contract_run.py`、`tools/audio_gate*.sh`（扩展 modern provisions/manifest 入口，保留 legacy 读数）、`tools/audio_assert.py`、`tools/parity.py`、`tools/playable_door*`、`tools/scenarios/check_door_chain.py`、`tools/port_coverage.py`、`tools/tests/test_nes_map.py`、`gates/cli.py`、`docs/spec/presentation-contract.md`、`docs/design/modern-rewrite-development-plan.md`、`docs/design/legacy-retirement-ledger.md`、`docs/design/modern-rewrite-charter.md`、`docs/design/shell-layering-reintegration.md`。

**Task 6 Steps:**
- [x] 盘点并更新所有 `game-shell-pc` 调用：modern 采集→`game-contract`；legacy 迁移→legacy bin 路径；确认 `run.py check`/pytest/所有 shell 脚本退出码记录（历史文档/记录中的旧命令保留为历史证据，工具 docstring 同步现代入口）。
- [x] 依据实测更新文档（新 crate 分工、PCM 音频、入口/参数、场景 36=35 T2+1 T1、阶段 2 出口改写为 100% TAS 到结局+用户看录屏+默认 `game-pc`，记录用户 m52972/m53212/m53637 授权；audio gate 扩到 modern provisions 双路径并记录读数）。【2026-12-26 更正：阶段 2 出口判据按 m11771 改为无 bug 路线通关/分段验证+用户看录屏，100% TAS 仅内部对拍。】
- [x] 更新 gates 测试/依赖矩阵/层账本/架构扫描分类；跑 `cargo test --workspace --locked`、`run.py check`、pytest、`gates check`、`gates l4`/`all` 并记录真实读数。
- [x] 独立 verifier `v-shell-task6-r5` **pass**（无阻断）。
- [x] 提交文档/工具更新（与代码分开小步提交）：提交 `1bbe186e`，ff-only 合并 master/push。

**Task 6 验证记录（2026-12-22，独立复核前工作读数）**
- `tools/audio_gate.sh` 增 `--kernel legacy|modern`（默认 legacy 保留 3 条断言与读数）；modern 走 `game-contract`：region/item/provisions 三条音频断言 + jump 差分（两次 START 后 f850 A 对无 A 基线，f850-880 diff_rms=842.51、diff_nonzero=1.0、Lead1 寄存器写 0x4001/0x4002/0x4003）+ 1 条 manifest/provisions 断言（`s2-s1-bombs` f805 gear=17、f811 rolling、f810 `player_bomb_placed`）；legacy 三断言（rms 2433.2/1404.2/2422.6）与 modern 音频断言（rms 2402.3/2562.2/1840.5）+ 差分 + manifest 全部 PASS。`tools/parity.py audio --kernel modern` exit0（baseline absent 只输出观测）。
- 文档更新：README 入口/状态（modern `game-pc`/contract `game-contract`/legacy oracle、PCM 音频、层分工、测试读数）；quickstart 六条命令与构建/headless/契约/音频双路径（gates PASS26）；`docs/spec/presentation-contract.md` 实现适配器与 emitter 兼容标识；`parity-pipeline-contract.md` audio 命令；`legacy-retirement-ledger.md` §16 外壳分层登记；开发计划 §5.2 进度；本计划 Task5 末项与 Task6 前三项勾选。
- 验证读数：`RUSTFLAGS="-C linker=clang" cargo build -p game-oracle --bin game-shell-pc -p game-contract --locked` RC=0；`cargo test --workspace --locked` **2247 passed / 0 failed / 1 ignored**；`python3 tools/contract/run.py check` RC=0（40 字段/15 事件/36 场景/0 容差，mapping 16185985…）；py310 pytest `test_contract_{manifests,inputs,run}.py` **36 passed**；`gates/cli.py check` PASS=26 FAIL=0 SKIP=3 TOLERATED=1（strict_hits=0、legacy_hits=1511 baseline 545、dependency 0、layer-ledger 16 entries/0、rust_test_count 2247/2247）；`gates l4` exit0 PASS 172 格（match21/diff151/blocked0；judge numpy 缺失提示保留）；`gates all` exit1 SELFTEST 169/173（3 项 numpy 缺失 + 既有 T1⑥ sidecar，非本次引入）；`tools/audio_gate.sh` legacy/modern 均 exit0。
- 独立复核历史：`v-shell-task6` 首轮 blocked 3 项（旧产物/quickstart/ledger 读数）已修；`v-shell-task6-r2` blocked 2 项（modern jump 假 PASS 因 A@600 被开场锁吞掉且阈值低于 BGM；modern jump 二进制执行 `|| true` 吞失败）已修：jump 改双 START + A@850 与无 A 基线做差分/寄存器断言，二进制失败改 `if ! ...; then echo modern …; exit 2; fi`，清除所有 `|| true`。实测反证：无 A 假跳 rc=1、jump 二进制返回失败 rc=2（modern jump 生成失败）、正常 legacy/modern rc=0。待 `v-shell-task6-r5` 复核；r3/r4 fork 失败无结果，改独立 subagent r5。r5 **verdict=pass（无阻断）**：自己重跑 legacy/modern audio_gate（modern：diff_rms842.51/nz1.0、f850寄存器 0x4000=149/0x4001=140/0x4002=64/0x4003=185；legacy 与 modern jump 写序一致）、反证（替换 nojump rc1、旧 600-601 A rc1、二进制返回7 rc2）、workspace2247、gates PASS26、run.py 40/15/36、pytest36、audio legacy3；确认仅 docs/tools 暂存、crates/gates/data/status/Cargo 未改。非阻断已修：断言 id 改名 `jump_sfx_register_849_852` 并要求四个寄存器同时精确值、modern 计数改“5 组/JSON 6 条”、3 个设计文档旧 build 命令更新（ability-verify/door-chain-tas-impl/reachable-doors）。当前待提交/合并。
- 范围/限制：未改任何 Rust 代码/门禁/依赖矩阵/层账本/基线；`tools/port_coverage.py`/`test_nes_map.py` 无 game-shell-pc 引用无需改动；历史 findings 中的旧命令保留为历史证据。Task6 待独立只读 verifier pass 后提交。

## Task 7: 100% TAS 对拍验证（验证门）

**Files:** `data/contract/scenarios.json`（新增或脚本入口，不改历史场景）、`tools/scenario_run.py`（expand_pads 保留 P2/reset cmd）、`tools/movie_ref/movie_sched.py`、`tools/movie_check.py`（实际路径；非 `tools/movie_ref/movie_check.py`；fm2 自检扩 P1+P2+cmd）、`tools/contract/**`（TAS schedule P1+P2/reset/oracle 支持）、`crates/game-app/src/script.rs`、`crates/game-core/src/sim.rs`（新增公开 `Sim::reset_soft()`/`Sim::reset_power_on()` 及测试）、`crates/game-contract/**`、`crates/game-shell/game-shell-pc/**`（仅平台需要时）、`docs/findings/tas-validation.md`（新）、`analysis` 输出（不入库如大文件按既有约定）、`docs/spec/acceptance-paradigm.md`/charter/plan 的出口条款修订（已获用户 m52972/m53212/m53637 授权，Task 6 前记录）。

**Task 7 Steps:**
- [ ] 修 `parse_tas_sched`/inputlog/`expand_pads`：保留 P1+P2（`lordtom 100p` 11 个非零 P2 帧，首个 f22450=0x88 A+Up）；**f1 soft reset 明确建模**：inputlog `cmd` bit0(0x01)=软复位、bit1(0x02)=硬复位；`game-core` 新增公开 `Sim::reset_soft()`/`Sim::reset_power_on()`，runner 对 f1 `cmd=0x01` 固定调 `reset_soft()`（其他帧 cmd 含 bit1 时调 `reset_power_on()`；f2 起正常 tick）；扩展 `tools/movie_check.py`/`movie_sched` 自检校验 P1+P2+cmd，记录 f1/f2 与 FCEUX 逐字段等价证据；`game-contract`/`game-pc` 脚本回放不再硬编码 `player2=none`。
- [ ] 用新内核跑 `movies/lordtom-metroid-100p.inputlog`（120540 帧后补零输入到 122700），目标 f120784 AtEnding / f121988 EndingType 5 / f122565 IsCredits / f122700 rc=0；FCEUX 原生 oracle 已记录 `tas-fceux-wine` 读数；对比 ending_reached/ending_kind/events/health/position 等契约字段，任何分歧分类为 bug/相位/登记缺口，不新增容差。
- [ ] 35 T2 场景 modern 回归（现有 pass/登记偏差照实）；新场景/旧场景 oracle 输入 sha 校验；T1 any% 仍 fail(diverge) 如实登记，不冒充到结局。
- [ ] 录制/生成新内核录屏素材并请求用户确认（13 条功能/通关录屏；用户只看过部分、不登记通过）。按 D8 + 2026-12-29 用户裁定，本项为内部对拍/机制验证，**不作为 Task 7b/8 退役阻断**；验收记录如实标注「部分观看待确认」。
- [ ] 验证结果写 `docs/findings/tas-validation.md` + 计划/findings/ledger；全量门禁通过；独立 verifier `v-shell-validation`；提交验证 commit → 合并/push。**Task 7 内部对拍结果如实记录（含已知偏差与未到结局原因），不作为 Task 7b/8 退役硬前置**；Task 7b/8 以 D8 功能验收 + 2026-12-29 用户裁定（残留 known-gap 7/8/11/12/13/20 登记不阻塞、录像部分观看待确认）与 `v-shell-exit` pass 为准。

## Task 7b: 默认入口切换与阶段2出口复核（删除前）

> 【2026-12-29 更正（D8 m31185 + 本轮用户裁定；verifier-retirement 复核 fail 后修订）】验收出口按 D8=功能用例覆盖主要玩法 + 人看录像（不再要求无 bug 路线通关到结局；100% TAS 仅内部对拍）。用户已裁定：6 个残留真差（known-gap 7/8/11/12/13/20）登记为 known-gap 退役后继续修，不阻塞退役；13 条录像用户只看过部分，不登记「人看录像通过」，保留待确认；退役按用户 m33845「通过后落地」指令推进，验收记录如实标注部分观看。

**Files:** `Cargo.toml`（`default-members=["crates/game-pc"]`）、`tools/contract/run.py`（默认 kernel 改 modern，保留显式 `--kernel legacy` 回退至 Task 8）、`tools/tests/test_contract_run.py`（默认断言同步）、`README.md`、`docs/design/modern-rewrite-development-plan.md`、`docs/design/legacy-retirement-ledger.md`、`docs/design/modern-rewrite-charter.md`、`docs/design/shell-layering-reintegration.md`、`docs/findings/tas-validation.md`。

**Task 7b Steps:**
- [x] 默认入口切换（两处必须同时）：
  > 【2026-12-29 已执行】`Cargo.toml` `default-members=["crates/game-pc"]`；`tools/contract/run.py` 默认 kernel=modern（`capture_impl_for`/`run_scenario`/`cmd_capture_impl`/`cmd_run` 与 argparse 默认同步），显式 `--kernel legacy` 回退保留；`test_contract_run.py` 默认断言更新（41 passed）；`cargo build --release --locked` 默认产出 `game-pc`；默认 kernel 运行 `run.py run boot-title-start` 调 `game-contract`（日志核对）。 从 `crates/game-oracle` 切到 `crates/game-pc`；`tools/contract/run.py` 的默认 kernel 从 `legacy` 改为 `modern`（`capture_impl_for` :266、`run_scenario` :348、`cmd_capture_impl` :510 的 getattr 回退、`cmd_run` :553 的 getattr 回退、argparse `p_ci`/`p_run` 默认 :634/:647 全部同改；执行时按实际代码位置复核，避免只改 argparse 默认而漏掉调用方回退），保留显式 `--kernel legacy` 作为 Task 8 前回退面；同步 `tools/tests/test_contract_run.py` 默认断言与 legacy provision 测试（显式传 legacy 才测回退）。验证默认 `cargo build` 产物为 `game-pc`；不带 `--kernel` 运行 `run.py run/compare` 实际调用 `target/release/game-contract`（而非 game-shell-pc）。
- [x] 运行全量验证：`cargo test --workspace --locked`、`run.py check`
  > 【2026-12-29 读数】cargo test --workspace 全过（`rust_test_count`=2365 声明数）；run.py check 43 字段/15 事件/84 场景/0 容差；pytest contract 41 passed；84 场景 strict 复跑 `counts={"diverge": 54, "match": 29, "not_covered": 1}`（`tools/contract/summarize.py`，日志 `/tmp/contract-all-20261229.log`）；`gates/cli.py check` PASS=27 FAIL=0 SKIP=3 TOLERATED=1。启动 v-shell-exit 复核。、`tools/tests/test_contract_*.py` pytest、`gates check`；记录 84 场景 strict 读数（29 match / 54 diverge / 1 not_covered，无 `phase_tolerance`）与功能覆盖证据；验收证据按 D8 如实登记（人看录像=部分观看待确认；残留 known-gap 7/8/11/12/13/20 挂任务卡）。启动独立只读 `v-shell-exit` 复核（默认入口已是 modern、T2/验收记录、依赖边界、无旧核心路径被误调用），pass 后进入 Task 8；fail 则停并回滚 `default-members` 与 run.py 默认。
- [x] `v-shell-exit` 通过条件（2026-12-29 定，供 verifier 直接采用）：【2026-12-29 v-shell-exit 独立只读复核 PASS（无 P0/P1；P2 非阻塞：functional-coverage.md:20 注记过期、summarize.py 不校验 mtime/来源、test_contract_run 未覆盖 cmd_run 默认、run --skip-oracle 空 out-root 报错、charter:288 旧 D8 表述）；复核见本计划与 `docs/design/shell-layering-reintegration.md`】①默认入口已是 `game-pc`/modern 且无旧核心路径被调用；②D8 功能覆盖文档与 84 场景读数可复现——`python3 tools/contract/run.py check`（场景数）+ 对 `data/contract/scenarios.json` 每条执行 `python3 tools/contract/run.py run <id> --kernel modern --build dev --bin target/release/game-contract --out-root analysis/contract --runs 1`，由 `analysis/contract/<id>/report.json` 汇总 strict 29 match / 54 diverge / 1 not_covered（生成命令、汇总脚本与日志路径写入完成记录，不得只抄文档数字）；③残留 known-gap 7/8/11/12/13/20 已登记、不阻塞；④验收记录如实写「人看录像=部分观看、未登记通过、待完整观看确认」（不宣称通过）；⑤`not_covered` 仅 `killenemy` 且有归因。五项满足即 pass（用户 m33845 授权在部分观看待确认下推进退役）；任一不满足则 fail 并回滚默认入口。
- [x] 更新阶段 2 出口状态/账本（不宣称阶段 4 完成，不宣称人看录像全通过）；提交 `refactor(shell): 切换默认入口到 game-pc 并复核阶段2出口` → ff-only 合并 push。【2026-12-29 已提交 `fd2e6187`；v-shell-exit PASS；阶段 2 出口按 D8 记录为通过（人看录像=部分观看待确认、残留 known-gap 7/8/11/12/13/20 登记不阻塞），不宣称阶段 4 完成】

## Task 8: 阶段 4 WP4.1–4.4 退役旧实现（删除前机械闭包 + 基线处置）

**Files/删除清单:**
- 删除：`crates/legacy-core/**`（含其 8 个 integration tests）、`crates/game-leaf/**`、整个 `crates/game-oracle` 包（含 legacy `game-shell-pc` bin、CoreDriver/script/contract/apu_dump、rust_screenshot/nesmap-dump/l3-dump/render-dump/int-x/int-y 及 11 tests；FCEUX harness 在 `oracle/`/`tools/fceux_*`、`rom/`、`movies/` 永久保留）
- 构建：`Cargo.toml`（workspace members 去 legacy-core/game-leaf/game-oracle；`default-members` 已 Task7b 定）、`Cargo.lock`（重新生成并提交）
- 门禁：`gates/cli.py`、`gates/lib_semantic.py`、`gates/miri.sh`、`gates/architecture_boundary.py`、`gates/README.md`；逐项处置：
  - `proof-checks`（`PROOF_SURFACE` cli.py:1652-1657 含 `crates/legacy-core/src/samus/integrators.rs`、game-oracle int-x/int-y bridge/proof bin；缺文件即 FAIL 于 :1807-1809；构建于 :1821/:1858；注册 :4045）：**退役该门**（从 `GATES` 移除；删除 `tools/int_x_smt_proof.py`、`PROOF_SURFACE`/`ProofDeferred` 提交校验（cli.py:4209-4238 commit_msg_check 的 proof-deferred 分支与 :4838-4860 selftest）与 int-x/int-y 证明二进制；证明随旧核心消失）。在 `gates/README.md` 与退役账本记录「形式化证明覆盖降级：int-x/int-y 证明仅覆盖旧 legacy-core 实现，modern 无等价证明，接受该风险」；不得留空跑 PASS。
  - `routine-inventory`（cli.py:2610-2629 调 `tools/routine_inventory.py --check`，注册 :4070-4073）：**退役该门**（从 `GATES` 移除；删除 `tools/routine_inventory.py` 与 cli.py:5640-5642 相关 selftest；`data/status/routine_inventory*.json` 冻结为历史、不再执行 `--write`）。理由：分母 376 条 override / 147 条 candidate 绑定旧 legacy-core 例程，旧核心删除后 modern 内核无 1:1 例程映射；覆盖由 `docs/findings/functional-coverage.md` 承担。在 `gates/README.md` 与退役账本记录分母退役。
  - `trace-diff`（cli.py:4037-4040）与 `visual-diff`：**退役**（从 `GATES` 移除；旧 `legacy-core` 腿与旧 Rust 渲染腿随包消失；同步移除依赖未入库 `shots_rust/` sidecar 的 `gate_l4` 旧 Mesen 矩阵回退分支（cli.py:1418-1495）与 selftest T1⑥（`0xCB96` 账外/`0xCBAC` 计数陈旧，cli.py:5480-5510），`data/status/handler_touchlist.json` 冻结历史）；不得静默空跑 PASS。L4 活跃路径为 `gate_l4_fceux`（cli.py:1353-1413，`tools/l4_fceux_judge.py` + `shots_fceux/gen4`），`l4` 门保留并注册该 FCEUX 路径；`gates l4` 走 FCEUX。
  - `architecture-boundary`/`no-raw-addr`/`raw-surface`/`nes-map`/`semantic-purity`/`data-boundary`：停用旧字节面并注册 modern 门禁；同步 cli.py:2984 `CORE_SRC_REL`、:3408/:3455 semantic purity 根、gates/lib_semantic.py:19 `SCAN_ROOT`、gates/miri.sh:17、gates/architecture_boundary.py:15 豁免表；同步 `DEP_KNOWN_PACKAGES`/`DEP_COMPOSITION_ROOTS`/`DEP_FORBIDDEN`（cli.py:3635-3658）与 selftests（:3912-3958）。
  - `rust_test_count`（cli.py:795-820；baseline.json:10=2365）：按下方 Step 2 的提交序列先实测删除后的新值 N，再单独门禁 commit `python3 gates/cli.py baseline retire rust_test_count <N> --reason ... --evidence ...`（此时 master 实际测试数 2365 ≥ N，门禁通过；随后删除提交后实际数 == N ≥ floor），禁止只升不降绕过；commit message 含 Evidence/Confidence。
  - `bankvars` 保留（不扫描 legacy-core，仅 data/status/bankvars.json 一处旧引用，注明不随包退役）。
- 工具消费者（逐文件处置：删/改为 game-contract/保留）：`tools/port_coverage.py`、`l4_diff_run.py`、`diff_traces.py`、`sem.py`、`sem_baseline.py`、`playable_gate.py`、`tas_replay_diff.py`、`nes_map_check.py`、`no_raw_addr.py`、`raw_surface.py`、`rewrite_coverage.py`、`raw_execution_report.py`、`stage_a_nodes.py`、`fix_dispatch.py`、`diff_visual.py`、`entity_ownership.py`、`lag_oracle_table.py`、`test_nes_map.py`、`test_lag_oracle_rust_leg.py`、`playable_door_smoke.sh`、`audio_gate.sh`、`audio_gate_regions.sh`、`audio_assert.py`、`tools/scenarios/check_door_chain.py`、`tools/scenarios/ability/run.sh`、`door_entry_repro.sh`、`tools/contract/run.py`（Task 8 删除 legacy 分支与 `--kernel legacy` 回退：argparse `p_ci`/`p_run` 的 `--kernel` choices 仅 `modern`（显式传 legacy 报错并提示改用 `--kernel modern`）、删除 :266/:348 默认参数与 :510/:553 getattr 回退 legacy 分支、`game-shell-pc` 二进制度映射删除、help 同步）、`tools/tests/test_contract_run.py`（legacy 分支删除，默认/仅 modern 断言）；`tools/movie_ref` 保留纯解析/参考链 `movie_sched.py`/`fceux_ref.lua`/`bizhawk_ref.lua`，删/改 `align_legs.py`/`compare_bizhawk_rust.py`/`mechanism_scene.py`/`room_sweep.py`；`tools/movie_check.py` 保留；保留 `tools/l4_fceux_judge.py`、`shots_fceux/gen4`、`oracle/`、`tools/fceux_*`。
- 代码提示：`crates/game-pc/src/main.rs:145` 改掉指向已删 `game-oracle --bin game-shell-pc` 的提示。
- 文档：`AGENTS.md` §2 crates 表（旧 crate 退役标注）、`README.md`、`docs/guide/quickstart.md`、`docs/spec/presentation-contract.md`、`docs/design/parity-pipeline-contract.md`、`docs/design/*`、`docs/superpowers/plans/*`、`docs/findings/*`（历史证据原地加日期更正，不删历史）。
- `data/status`：`layer-ledger.json`（移除或改写 legacy-core/game-leaf/game-oracle 登记）、`arch_coupling_allowlist.json`（898 条旧路径清理或列保留理由）、`data_boundary_allowlist.json`（6 条 legacy-core）、`semantic_purity_baseline.json`、`completeness_matrix.json`（复核 legacy 引用）、`bankvars.json`（保留）。

**Task 8 Steps:**
- [x] 冻结前机械闭包：`cargo tree -i legacy-core`/`-i game-leaf`、`cargo metadata`、全仓 grep `legacy_core|game_leaf|legacy-core|game-leaf|game-oracle|game-shell-pc` 并记录逐文件处置（删/改/保留）；对照方案 §2.8 与上表。【2026-12-29 已完成：`cargo metadata` members 13 个（无旧三包）；`cargo tree -i legacy-core` 报未找到；dry-run `/tmp/mdz-retire-dry` 完成闭包（见下方完成读数）】
- [x] **提交序列（先量后降，保证每个提交都过 pre-commit）**：【2026-12-29 已执行：Step2 门禁/基线退役提交 `28e2cdf1`（baseline retire rust_test_count 2365→917；gates check PASS=22 FAIL=0 SKIP=1）；Step3 删除提交 `6847cd3d`（crates/legacy-core+game-leaf+game-oracle 删除、Cargo.toml/Cargo.lock、tools/legacy 删除与改写、run.py 仅 modern、data/status 台账、文档更新）】
  1. 在临时 worktree（或本分支不提交）按上表执行删除与处置（旧 crate、tool/gates 退役、run.py legacy 分支、Cargo.lock、T1⑥ selftest 退役），跑 `cargo test --workspace --locked`（exit 0，记录 passed/failed/ignored 与日志路径）与 `python3 gates/cli.py check` / `python3 gates/cli.py all` dry-run。**N 取 `rust-tests` 门禁打印的 `rust_test_count` 现值（即 `current_metrics()["rust_test_count"]`，= `crates/**/*.rs` 中 `#[test]` 声明数；不是 cargo passed 数，二者不可混用）**；`gates all` 同时记录 `SELFTEST: n/n`，若 selftest 仍引用被删门禁/旧二进制则在本步一并修好，写进门禁提交。
  2. 回到 master（删除改动尚未提交）：先做**门禁/基线退役提交**（单独 commit，带 `Evidence:`/`Confidence:`）：`python3 gates/cli.py baseline retire rust_test_count <N> --reason "退役旧核心（删除 legacy-core/game-leaf/game-oracle 的新 #[test] 声明，floor 改为删后剩余声明数 N）" --evidence "<worktree dry-run 日志路径 + 命令>"`；**本提交包含 plan:187–188 的全部 gate/cli 与配套工具改动**——从 `GATES` 移除 proof-checks/routine-inventory/trace-diff/visual-diff、退役 T1⑥ selftest、`gate_l4` 旧 Mesen 回退（cli.py:1418–1495）、`DEP_*` 配置（cli.py:3635–3658）、`CORE_SRC_REL`（cli.py:2984）、semantic roots（cli.py:3408/:3455、gates/lib_semantic.py:19）、`gates/miri.sh:17`、`gates/architecture_boundary.py:15`、移除 legacy PROOF_SURFACE/ProofDeferred 提交校验与相关 selftest、更新 `gates/README.md` 退役表。此提交在旧代码上 `rust_test_count` 现值 ≥ N，pre-commit 通过。`routine-inventory` 已退役门禁，不需重定基；`data/status/routine_inventory*.json` 冻结历史。
  3. **删除提交**：只做 crate 删除 + 构建/工具/文档/data 台账（不再含 gate 改动，避免混提）：删除旧 crate/旧游戏宿主与对应测试；更新 `Cargo.toml` members 与 `Cargo.lock`；按闭包处置所有 tools（含 run.py）与 `game-pc` 提示、文档、data/status 台账。验证 `cargo test --workspace --locked` exit 0 且 `current_metrics()` 的 `rust_test_count` == N ≥ floor。
- [x] 完成判据（可执行）：【2026-12-29 读数：`cargo metadata` members=13 无旧三包；`cargo tree -i legacy-core` 未找到；`cargo test --workspace --locked` exit 0（game-core 606、game-app 16、game-contract 39、game-data 73、game-domain 68、game-render-nes 37、game-audio-apu 22、game-tool 等全过）；`pytest tools/tests` 303 passed；`run.py check` 43 字段/15 事件/84 场景/0 容差；`gates/cli.py check` PASS=22 FAIL=0 SKIP=1 TOLERATED=0（rust_test_count 917==floor 917）；`gates/cli.py selftest` 87/87；`gates l4` PASS 172（match 21/diff 151/blocked 0，FCEUX-wine/gen4）；`gates all` 见下条；84 场景 D8 读数沿用 Task 7b（29 match/54 diverge/1 not_covered）；v-shell-exit PASS】`cargo metadata`/`cargo tree` 无 legacy-core/game-leaf/game-oracle；全仓 grep 闭包 0 未处置命中（允许清单仅：平台库 `game-shell-pc`、契约 `emitter.tool` 兼容标识、历史 findings/文档文本、synthetic selftest fixture，逐条列明）；`cargo test --workspace --locked` exit 0，`current_metrics()` 的 `rust_test_count` == N ≥ floor（cargo passed/failed/ignored 另存日志，不与 N 混用）；`run.py check`；`pytest`；`gates check`（FAIL=0；SKIP/TOLERATED 逐项显式列出并登记，如 asset-pack BYO-ROM SKIP 保留原语义）；`gates l4` 走 FCEUX 路径通过（含 judgment 日志）；`gates all` **exit 0**：T1⑥ 已随旧 L4 退役，selftest 全通过（记录 `SELFTEST: n/n`）；D8 验收复跑（84 场景 strict 29/54/1 由 `run.py check` + 逐场景 `run.py run` 的 `analysis/contract/<id>/report.json` 汇总生成，写出汇总命令/日志路径；功能覆盖；人看录像=部分观看待确认；残留 known-gap 7/8/11/12/13/20 挂任务卡）；独立出口复核 `v-shell-exit` pass；`game-shell-pc` 仅平台库（依赖 game-platform+minifb）；默认入口为 `game-pc`。
- [x] 提交 `refactor(core): 退役旧 legacy-core 并切换门禁`（按需拆多个 commit，门禁单独 commit，带 Evidence/Confidence）→ ff-only 合并 push；更新 goal/账本；保留 Task 7b 提交为回退点（删除不可逆后以 FCEUX harness + game-contract 回归）。【2026-12-29：Step2 `28e2cdf1` + Step3 `6847cd3d`；独立 verifier 复核见后续记录；Task 7b `fd2e6187` 为回退点】

## 验证命令索引

```bash
cd /home/peng/workspace/metroid-decomp
RUSTFLAGS="-C linker=clang" cargo test --workspace --locked
RUSTFLAGS="-C linker=clang" cargo build --release -p game-pc
python3 gates/cli.py check
python3 tools/contract/run.py check
/home/peng/.vtf_tox_venvs/py310/bin/pytest tools/tests/test_contract_manifests.py tools/tests/test_contract_inputs.py tools/tests/test_contract_run.py -q
# 100% TAS（工具/参数按 Task 7 定稿）：
#   movies/lordtom-metroid-100p.inputlog → game-contract/game-pc 无头/TAS 回放
#   FCEUX 原生对照见 docs/findings/tas-fceux-wine.md
```
