# AGENTS.md — AI 纪律总纲（单一真相源）

> 面向所有 AI 实例（DSH/Claude Code/Codex/其他）。本文件是纪律的**唯一权威**；
> 其他文档与本文件冲突时，以本文件为准并提交更正。方法论背景见
> [docs/methodology.md](docs/methodology.md)，自动化管线设计见
> [docs/ai-decompile-pipeline.md](docs/ai-decompile-pipeline.md)。
> 纪律框架移植自 gunnac_remake（NES/6502 同构场景，再上溯 xiyou_remake/PAL3Decomp 教训）。

## 0. 项目与已锁定决策

《银河战士 / Metroid》（Nintendo R&D1，1986，NES USA/NTSC，Mapper 1/MMC1，
PRG 128KB（8×16KB bank）+ CHR-RAM 8KB）重制：**以社区匹配反汇编与 ROM 取证为证据基础** →
理解 → **Rust 改写为 PC 原生游戏** → 差分验证。
两阶段：**Stage A 行为一致** → **Stage B 现代化**。
> 【2026-12-30 更正：用户 m46965/m47143/m47164】去 NES 保真后保真期（Stage A）已结束；现行阶段为现代化语义迁移与验证（见 D2 更正）。

**ROM 身份锚点**（`rom/Metroid (USA).nes`，BYO-ROM，仓库不含版权数据）：

| 项 | 值 |
|---|---|
| SHA-256 | `e6e6b7014685adae447ebb3833242815747bc1e5df83ade79f693fb67cf565b6` |
| MD5 / 整文件 CRC32 | `d77c8053168da14b360bf5caeccc5964` / `A2C89CB9` |
| headerless PRG+CHR CRC32 | `70080810`（内容指纹，社区通用） |
| 结构 | 8×16KB PRG：bank0–6 映射 `$8000` 切换，bank7 固定 `$C000`；CHR-RAM（图案表由 PPU 写入） |

| # | 决策 | 内容 |
|---|---|---|
| D1 | 语言 | Rust（桌面优先，预留 wasm）。C++/TS 已否决 |
| D2 | 路线 | 先行为一致后现代化；A 阶段预留扩展缝（分辨率/输入/音频/存档/UI）。【2026-12-30 更正：用户 m46965/m47143/m47164】正式放弃 NES 保真兼容，中心转向「去 NES 保真语义、只保留现代化语义」，保真期结束；迁移方案见 [docs/superpowers/plans/2026-12-30-de-nes-fidelity.md](docs/superpowers/plans/2026-12-30-de-nes-fidelity.md)，legacy 基线 tag `legacy-nes-semantics` |
| D3 | 锚点 | **ROM 字节 + Mesen2 执行是最终真相**（`rom/` 永不修改，sha256 门禁校验）。IDA/Ghidra/反汇编与伪代码是**可再生投影**，不是真相；`reference/seed/` 投影冻结为基准。（2026-12-16 更正：按 #445，Mesen2 已退役，活跃判定 oracle 为 FCEUX 2.2.3；Mesen2 仅作历史证据或显式交叉校验。见 [docs/findings/mesen-retirement.md](docs/findings/mesen-retirement.md)）【2026-12-30 更正：去保真后】ROM 字节仍是内容数据源与考证真源（sha256 保留），但不再是运行时行为/验收裁判；FCEUX/oracle 仅作内容取证与历史证据 |
| D4 | Bug | Stage A **保真保留原版 quirks**（8 sprites/scanline、闪烁、掉帧、溢出、密码系统怪癖），只登记 [docs/bug-ledger.md](docs/bug-ledger.md)（`BUG-xxx`），Stage B 修复。【2026-12-30 更正：去保真后】保真期结束，运行时不保留 NES quirk；`docs/bug-ledger.md` 作为历史记录与现代修复清单保留 |
| D5 | 反编译路线 | 6502 **没有 Hex-Rays**，四方交叉：**m1disasm 社区匹配反汇编（已验证与 ROM 逐字节等价）** + IDA（`m65` 模块）静态分析/数据表/xref + Ghidra（6502 SLEIGH）伪代码 + Mesen2 动态 trace（2026-12-16 更正：现行动态采集/判定用 FCEUX，Mesen2 为历史/显式交叉校验）；**LLM 负责语义化，判定权在门禁**。第三方命名只作线索，语义结论必须自证（台账隔离） |
| D6 | 版本范围 | 保真期只做 **NES_NTSC**（等价性证据：[docs/findings/rom-disasm-equivalence.md](docs/findings/rom-disasm-equivalence.md)）。PAL/FDS/MZM/CNS 等官方变体差异不进保真期，单列 findings。【2026-12-30 更正：去保真后】保真期结束；ROM 数据源仍固定 NES_NTSC，MZM 仅作格式/设计参考（不搬运代码数据） |
| D7 | 完备性 | **分母独立于测试、机械可导出——仅限 S 符号面 / D 数据面**（`tools/completeness_denoms.py`）。B 行为面分母=已登记场景清单（**行为空间无机械分母**）、R 规则面**完备性不可证**（S4 起登记）——两面属声明性覆盖，不是机械完备。对拍只裁「对不对」、不证「全不全」（绿≠完整）。**未覆盖缺口类（显式声明，rounds/r2 F3）**：D 面字段切分（S3 出字段级分母）、跨模块交互（调用序/共享 RAM 契约/NMI 同步）、时序边界（帧相位/NMI 时序）、R 面未写规则。缺口左移四机制：① L2 勾格清单（S 面有限分母逐格走 `未实现→已实现→有L2→已验证`）② Rust 侧 `unported!` fail-loud 桩（缺口确定性爆在 bank:addr）③ oracle 覆盖（**语义验证前=未验证线索**，自校验不过即降级，禁止派生任务卡）④ 首分歧点分类路由（pipeline §4.2 现行 6 类；缺口=一张任务卡）。详见 [docs/ai-decompile-pipeline.md](docs/ai-decompile-pipeline.md) §4。【2026-12-30 更正：去保真后】完备性改为现代口径：内容字段覆盖矩阵（房间/对象/门/电梯/WorldMap/资产）+ 声明式玩法场景清单；S/D 符号完备性、`unported!` 桩与 NES oracle 覆盖随保真门禁退役 |
| D8 | 验收出口（2026-12-28，用户 m31185） | 验收出口改为**功能用例覆盖游戏主要玩法 + 人看录像**（不再要求完整可通关；保留人看录像）；先修 Y 轴显示错位；差一帧相位在不影响手感/核心逻辑时可**显式**放宽（`frame_compare.phase_tolerance`，仅声明字段共用统一 k ≤1 帧，默认 strict 不变）；视觉白名单/判定阈值/tolerance_ids 不变。取代 m41866 的「能通关」出口，保留「人看录像」。详见 [docs/spec/acceptance-paradigm.md](docs/spec/acceptance-paradigm.md)。【2026-12-30 更正：去保真后】验收判据改为：**内容转换等价（`content-equivalence` gate）+ 现代语义规格与 60Hz 确定性功能脚本 + 人看录像 + 工程质量门禁 + 每步独立 verifier**；NES contract/trace/L4 像素矩阵/默认 NES 路径不变/`unported!` 完备性作为验收门随保真期退役（迁移期可保留旧新路径差分作安全网） |

## 1. 哲学（决策优先级）

**逻辑一致性 > 代码优雅 > 工具便利 > 个人偏好。**

> 【2026-12-30 更正：用户 m46965/m47143/m47164】「去 NES 保真语义、只保留现代化语义」：以下保真期哲学条目作为 2026-12-30 前的历史结论保留；现行裁判是**内容转换字段级等价（`content-equivalence`）+ 现代语义规格/60Hz 确定性功能测试 + 人看录像 + 工程质量门禁 + 每步独立 verifier**。旧新路径差分仅作迁移期安全网；保真期行为与 quirk 不再作为运行时/验收要求（legacy 基线 tag `legacy-nes-semantics`）。详见 [docs/superpowers/plans/2026-12-30-de-nes-fidelity.md](docs/superpowers/plans/2026-12-30-de-nes-fidelity.md) §1.1。

- **裁判是差分测试，不是"看起来对"**。6502→Rust 搬运的正确性由 trace/状态快照/截图 diff 判定；
  人肉 review 只能发现风格问题，不能证明等价。
- **机器码是最终真相，反汇编/伪代码只是投影**。反编译是有损的：我们不是"恢复"原源码，
  而是再创作一个行为完全一致的程序。任何投影与 ROM 行为冲突时，以 ROM 为准。
- **参考轨道永久存活**：`rom/` 与 Mesen2 oracle 一切验证的基准，永不删除、永不迁就 Rust 侧。（2026-12-16 更正：活跃判定 oracle 按 #445 为 FCEUX 2.2.3；Mesen2 已退役）
- **保真期的行为只增不减**：原版有的行为（含 bug）必须保留；原版没有的行为（含修复）禁止引入。

## 2. 仓库结构与红线

| 路径 | 职责 | 红线 |
|---|---|---|
| `rom/` | 原始 ROM 只读归档（唯一资产真相源） | **任何字节修改 = 严重违规**；`gates/cli.py rom` 校验 sha256 |
| `reference/seed/` | 冻结投影：规范化 6502 反汇编 listing | 不可变基准，重生成需 commit 说明 |
| `reference/src/` | 命名/注释后的参考汇编轨道（可汇编、可比对） | 只允许语义等价的改名/注释/拆分；行为变化必须差分证据不变 |
| `refs/` | 社区参考源码（m1disasm / MetroidMMC3 / nmikstas / mzm——Metroid: Zero Mission 反编译，2026-12-29 作为现代化设计参考接入），**git submodule 钉死**（= 等价性验证所用版本，证据锚点机械化） | **只作线索**（D5 命名不背书的纪律不变）；版本 bump 须单独 commit 并注明证据影响；只读不修改；mzm 的 ROM 为 BYO（`refs/mzm` 的 `.gitignore` 递归忽略 `*.gba`，不入库） |
| `oracle/` | 自动化宿主（活跃判定 oracle=FCEUX 2.2.3；Mesen2 历史宿主已退役，仅历史证据/显式交叉校验，见 #445）：输入回放、trace/RAM dump、截图 | 比对逻辑不得为"通过测试"放宽阈值【2026-12-30 更正：去 NES 保真后 oracle/FCEUX 仅作内容取证与历史证据，不再是运行时行为/验收裁判】 |
| `analysis/` | 可再生工作区（IDA idb、Ghidra project、trace 导出） | 不入库；由 `rom/` + 工具可复现 |
| `docs/spec/` | 规格书（S4 产物） | 每条结论必须带证据指针（汇编地址/字节偏移/trace id） |
| `docs/findings/` | 考证记录 | **必须区分"已证实 / 假设"**，假设不得混入结论 |
| `docs/knowledge/` | 跨会话共享知识库 | 写入规则见其 README；引用前必须验证仍存在 |
| `data/naming/` | 命名台账（rename 证据账本，两层：机械 remap + 语义 ledger） | 每条 rename 必须有 evidence 字段（可复现指针） |
| `data/golden/`、`data/status/baselines/` | golden 与门禁基线（ratchet） | 基线只升不降，更新必须写 commit 说明 |
| `crates/` | game-data（资产解析）/ game-core（唯一规则、状态、内容模型与引擎语义所有者：玩家/敌人/房间/门/电梯/滚屏/相机/地图投影/模式/视口/领域值对象/纯编解码；纯逻辑）/ game-render+game-render-scene+game-render-nes+game-render-modern+game-audio-apu（呈现契约/共享场景投影与内容资产/NES 与现代表现后端/音频后端）/ game-app+game-contract+game-pc（装配/测试台/产品入口）/ game-platform（trait+泛型壳运行环）/ game-shell/（平台壳目录：game-shell-pc/…） | game-core 无 I/O、确定性（虚拟时钟 + GameRng）；禁止平台依赖；平台实现=独立 crate（依赖/产物形态隔离——r24 裁定）；旧核心（历史路径别名 legacy-core，见退役账本）/game-leaf/game-oracle 已于 2026-12-29 Task 8 退役删除；新内核 game-core 于同日由 game-rules-nes 改名启用（用户 m39058 裁定；更早名 game-sim）；2026-12-30 D0.1 起 game-engine、D0.2 起 game-domain 已解散并入 game-core（见 `docs/design/repo-map.md`、`docs/design/concept-ownership.md`） |
| `gates/` | 门禁工具与 git hooks | 不得绕过/弱化/删除门禁；改门禁必须单独 commit 并写明基线影响 |
| `prompts/` | 角色提示词 | 新任务必须先选角色 prompt（见 §7） |
| `tools/` | 可再生工具链（WLA-DX、seed 归一化、diff 裁定器、FCEUX harness；Mesen harness 为历史/显式交叉校验——2026-12-16 更正） | 工具自身不持有判定权；判定逻辑只在 `gates/` |
| `assets/` `target/` | 可再生工作区 | 不入库 |

**命名消歧（2026-12-29，用户 m39058 裁定）**：新内核 `game-core`（包名 `game-core`、库名 `game_core`）由 `game-rules-nes` 改名启用（S1 前为 `game-sim`）；旧核心已于 2026-12-29 Task 8 退役删除（详见 [docs/design/legacy-retirement-ledger.md](docs/design/legacy-retirement-ledger.md)），其在文档与代码注释中的历史路径统一记为 `legacy-core` / `legacy_core`（不指向现存 crate；原始源码见 `git show 6847cd3d^:crates/`）。`grep -r game-core` 只应命中新内核；`game-render-nes` 暂保留 NES 后缀。

## 3. 证据纪律（本项目最核心的纪律）

证据分级（与台账/commit message 中的 `Confidence` 配套）：

| 级 | 定义 | 例 |
|---|---|---|
| **A** | 硬证据：字节偏移、汇编行（bank:addr）、FCEUX/Mesen2 trace（活跃采集用 FCEUX；Mesen2 为历史/显式交叉校验——2026-12-16 更正）、RAM dump、资源 hexdump | `bank7:$FFB0` 处 `sei/cld/…/jmp $C01A` 与 ROM 字节 `78 D8 … 4C 1A C0` 逐字节一致 |
| **B** | 代码语境 + 调用图/数据流推断（可复现的静态推理） | 子程序只被 NMI 路径调用 ⇒ 帧同步逻辑；数据表两端被同一索引寄存器寻址 |
| **C** | 直觉/剧情猜测/命名相似 | "这个表可能是敌人速度表"（仅凭名字像） |

规则：

1. **A/B 级才能落台账、改名、写入 spec 结论**；C 级只能进 findings 的"假设区"，禁止据此 rename。
2. **禁止伪语义命名**：`table_0320`、`enemyThing2` 这类地址/序号后缀伪装的名字没有语义价值。
   不确定含义就保留 `_todo_`，并在台账记 C 级假设。
3. **禁止猜测性格式结论**：数据表/资源格式的"已证实"必须能给出字节级复现命令（hexdump/python 一行验证）
   或运行时 trace 佐证。
4. **禁止批量未验证 rename**：一个符号一条台账记录，证据独立可查。
5. **禁止试错式修改**：不理解机制前不动解析器/核心逻辑。先考证（hexdump → 反汇编 → FCEUX 插桩 trace；Mesen2 为历史/显式交叉校验），
   画出完整使用图景，再动手。
6. **证伪更正文化**：结论被推翻后，在原文**原地标注日期更正**（`> 【YYYY-MM-DD 更正】…`），
   不删除历史主张。
7. **第三方命名不背书**（D5）：m1disasm/MetroidMMC3 的符号名是别人的语义结论，
   采用前必须自证并落台账；直接照抄第三方名 = 未取证改名。
8. **禁止逻辑层测试钩子**（用户裁定 2026-11-15）：生产逻辑（`crates/*/src/`，`src/bin/` 除外）
   **不得**用 `std::env::var*` 开关诊断/调试行为。要验证的行为写**独立测试用例**（单元/集成）；
   需要整机级观测量时用**启动参数**（如 `rust_screenshot --trace sprite`），由二进制解析后显式传参。
   门禁 `no-env-hooks` 机械执行本条（白名单仅 `crates/game-data/src/pack.rs` 的资产包路径）。
   历史教训：三个 `DSH_*_TRACE` 钩子曾在热路径里调用积分件再回滚状态，构成「诊断构建行为分叉」。

## 4. 动手前三问（跨层修改的强制预检）

修改任何跨层内容（ROM 投影/参考轨道/oracle/核心逻辑/门禁/台账规则）前，必须**只读地**回答，
并把答案写进 commit message：

1. **问题在哪一层？**（反汇编投影错？数据表理解错？Rust 移植错？oracle/门禁本身错？）
2. **消费者实际读的是哪个文件/哪份数据？**（解析器读 ROM 原始字节还是转换产物？golden 从哪来？）
3. **证据是什么级别？**（答不出 A/B 级证据 ⇒ 不许动手，先去取证。）

## 5. 强制检查点（门禁表）

> 【2026-12-30 更正：用户 m46965/m47143/m47164 去 NES 保真】现行验收/门禁（细节见 `docs/superpowers/plans/2026-12-30-de-nes-fidelity.md`）：
> - **内容转换等价**：`content-equivalence` 门禁（Task 4 建设，NES 数据→ContentPack 字段级 exhaustive 等价；无 ROM/pack 时显式 SKIP 并打印生成命令）。
> - **规则正确性**：现代语义规格（`docs/spec/`）+ 60Hz 确定性功能脚本（语义状态/事件断言）+ 人看录像。
> - **工程门禁**：`cargo fmt --all -- --check`、`cargo test --workspace --locked`、依赖/分层边界（`dependency-direction`）、`no-env-hooks`、`core-shape`（report-only）、`docs-links`、`rom-integrity`/`seed-integrity`（仅数据源/投影完整性）、每步独立 verifier。
> - **随保真期退役/降级**：NES contract/trace/L4 像素矩阵、`visual`/`l4` 作为验收门（保留作调试/迁移期安全网）、`unported!` 完备性计数、`bug-ledger` TOLERATED 机制、默认 NES 路径零变化。
> - `tools/contract/run.py check`（D8 功能用例）为历史/过渡项，按方案归档；`python3 gates/cli.py l4` 已于 2026-12-31 Task 6 从 `GATES` 与 CLI 子命令移除（脚本与基线保留为历史证据）。【2026-12-31 更正：Task 6 切片】`l4`/`completeness-ratchet`/`bankvars` 已从 `GATES` 退役（`gates check` 现默认 22 项，PASS=22/SKIP=0）；`l4-reference-provenance` 报告门随 l4 归档；report-only 保留 `dependency-direction`/`core-shape`/`layer-ledger`；`visual` 门禁早已移除。【2026-12-31 更正：Task 6 切片 2】`coverage-ratchet` 更名/改口径为 `scenario-coverage-ledger`（现代场景覆盖台账）；`assets-manifest` 改为 ContentPack/资产清单口径（baseline assets 为空时校验 `data/content/manifest.json` 作者资产路径）；`asset-pack` 优先执行 ContentPack release MDPK 构建校验，回退历史 `pack-tool verify`。

先跑只读预检 `python3 gates/cli.py status`。**SKIP 与 TOLERATED 必须显式打印，绝不静默通过。**

| 时机 | 门禁 | 命令 | 失败处理 |
|---|---|---|---|
| 动手前 | 状态预检 | `python3 gates/cli.py status` | 看清 SKIP/恒红项再动 |
| **任何 commit** | 总闸（pre-commit 自动） | `python3 gates/cli.py check` | 任一 FAIL ⇒ 不提交 |
| 改 `data/naming/` `data/status/` `reference/` `rom/` | 证据门禁（commit-msg 自动） | commit message 含 `Evidence`/`证据` | 缺证据字段 ⇒ 拒绝 commit |
| **任何步骤完成后** | **独立对抗复核**（用户裁定，继承自 gunnac_remake） | 审核 agent（verifier 角色，**不得为实施方**）以**证伪立场**独立重导证据 | **复核 verdict=pass 才算步骤完成** |
| 改内容模型/转换器/规则/应用后 | 测试 + 内容等价 + 功能脚本 | `cargo test --workspace --locked` + `content-equivalence`（Task 4 起）+ 场景脚本 | 任何回退 ⇒ 停止，先定位层（§4）；过渡期的 `tools/contract/run.py check` 暂留作安全网 |
| 改参考投影/轨道后（历史/取证） | 投影回归 | `python3 gates/cli.py seed` | seed sha 不变；src 轨道 trace 不变 |
| 改渲染后（历史调试/迁移期可选） | 视觉（L4，**已退役**非现行门） | `gates/cli.py l4` 已于 2026-12-31 Task 6 从 GATES 与 CLI 子命令移除；历史脚本 `tools/l4_fceux_judge.py` 与基线保留仅作取证参考，无需执行 | 去保真后不作验收；现行验收 = 现代语义/功能脚本 + `content-equivalence` + 工程质量门禁 + verifier |
| 里程碑收尾 | 全量（现行工程门禁） | `python3 gates/cli.py all` | 对照管线文档阶段 Gate |

- **门禁失败不是"多跑几次"能解决的**：按 §4 定位层，修复根因，不许调阈值/加白名单掩盖。
- 视觉白名单（字体/调色板映射等）是**唯一**允许的例外清单，变更需用户确认并记录。

## 6. Bug 台账纪律（D4 的执行细则）

> 【2026-12-30 更正：去 NES 保真】保真期结束：运行时不再为 NES quirk/bug 保留行为；`docs/bug-ledger.md` 保留为历史记录与现代修复清单。以下保真期细则仅作历史；现代化修复按显式设计决策与规格执行，不再用「顺手修 bug」禁令约束现代行为。

- 运行/差分中发现原版可疑行为 ⇒ 记入 `docs/bug-ledger.md`（现象/复现/影响/trace id），
  代码侧以 `BUG-xxx` 注释引用，**Stage A 不修**。
- 差分测试遇到已登记 bug：登记为"已知偏差"，基线显式 TOLERATED 并注明 BUG 编号。
- 禁止"顺手修 bug"——那会直接击穿一致性验证。
- 验收路线（用户 2026-12-26 裁定，m11771）：引擎按 D4 **保真保留** bug（只登记不修）；但通关/演示**验收走无 bug 路线**——验收路线不得使用 `docs/bug-ledger.md`「验收禁用技巧索引」中的 glitch（卡墙/卡门/穿墙/离屏冻结/空中弹跳/2P A+UP 重置等）。台账是 Stage B 修复清单与验收禁用技巧的单一真相源，须建全。

## 7. 提示词纪律

详见 [prompts/README.md](prompts/README.md)。要点：

- 新任务必须先选定角色 prompt（decomp-analyst / spec-writer / porter / verifier）；
- 任何 prompt 的产出必须包含：证据引用、完成判据（跑哪个门禁）、遗留假设清单；
- **产出的归宿是仓库**（台账/spec/代码/知识库），不是聊天记录——聊天里的结论不许作为后续依据；
- 全自动回路中任务卡由完备性矩阵派生（[docs/ai-decompile-pipeline.md](docs/ai-decompile-pipeline.md) §4）。
  > 【2026-12-30 更正：去 NES 保真】`unported!`/完备性矩阵随保真门禁退役（见 D7 更正与 `docs/design/legacy-retirement-ledger.md` §17）；现代阶段任务卡由方案/声明式场景清单派生。

## 8. 知识库

`docs/knowledge/`：跨会话共享知识（7 类：architecture/gotcha/pattern/debug/decision/reference/gap）。
遇到平台坑（FCEUX/历史 Mesen2/IDA/WLA-DX/6502 banking/MMC1 写序）、门禁失效、被纠正的方法、确认有效的取舍时写入；
**引用前必须验证**文件/命令仍存在。

## 9. 提交规范

```
<type>(<scope>): <subject>          # type: feat/fix/docs/kb/gate/refactor/test/chore
                                    # scope: rom/ref/oracle/data/core/platform/gates/docs/tools
<空行>
<正文：改了什么、为什么、证据与影响>
<触及 data/naming/ / data/status/ / reference/ / rom/ 时必须含：>
Evidence: <A/B 级证据描述>
Confidence: <0-100>
```

小步提交：一个 commit 一个逻辑变更。门禁改动单独成 commit，不得与功能变更混提。
安全网：本地 `pre-commit`（gates check）+ `commit-msg`（证据门禁）实时拦截；CI 在 push/PR 时跑同等检查。
