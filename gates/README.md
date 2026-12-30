# gates/ — 门禁工具链

单一真相源是 `gates/cli.py`（AGENTS.md §5 的门禁表即其命令映射）。
**禁止**内嵌第二套扫描逻辑、禁止绕过/弱化/删除门禁；改门禁必须单独成 commit 并写明基线影响。
设计原则移植自 xiyou_remake（PAL3Decomp 教训）。

## 命令

| 命令 | 作用 | 何时跑 |
|---|---|---|
| `python3 gates/cli.py status` | 只读预检：门禁状态 + 基线对照（**动手前必跑**） | 每次会话开工 |
| `python3 gates/cli.py check` | **快层**总闸：≤10s（pre-commit 自动调用；慢层 `l4` 显式 SKIP 并注明兜底路径） | 任何 commit |
| `python3 gates/cli.py check --full` | **全量**总闸：含慢层 `l4`（**不进任何 git hook**，显式调用） | 里程碑 / CI |
| `python3 gates/cli.py rom` | ROM sha256 完整性 | 怀疑 `rom/` 被改 |
| `python3 gates/cli.py seed` | `reference/seed/` 投影完整性（D3 冻结基准） | 怀疑投影基准被改 |
| `python3 gates/cli.py naming` | 命名台账证据完整性 | 改 `data/naming/` 后 |
| `python3 gates/cli.py l4` | L4 自动对拍：FCEUX-wine/gen4 参考逐采集点判定（旧 Mesen 矩阵腿已随 Task 8 退役） | 改渲染后、里程碑收尾 |
| `python3 gates/cli.py all` | 全量（所有门禁 + selftest） | 里程碑收尾 |
| `python3 gates/cli.py report-only` | **report-only 门**（不参与 PASS/FAIL 计数）：`l4-reference-provenance` 校验 FCEUX 参考图 21 case/172 cell 的 12 字段 provenance、artifacts sha、matrix↔prov 一致；`dependency-direction` 扫 `crates/**/Cargo.toml` 直依赖（#372 起已**转为 check 阻断门**，见下文同名小节；此命令保留为只读诊断入口）；`core-shape` 按 #373 的 M1/M4 判 module SCC≤1、单文件≤3000、单模块≤16000（report-only，箭头由 dependency-direction 判）。`--gate` 选门，`--ref-dir`/`--root` 指定目录，`--json` 输出机器可读，`--selftest` 跑正/负 fixture | 采图后 / 复核参考图代际 / 重构依赖边界 |
| `python3 gates/cli.py selftest` | 工具链自证：ratchet 只升不降 / 基线↔历史完整性（历史下界·快照覆盖·sha 链·状态锚点）/ commit-msg 证据门禁/ SKIP·TOLERATED 显式打印 / 注册表↔本文件清单 + 命令面双向相等 L4 逐采集点 ratchet 反向打回（match 缩水·新增 blocked·9/10 换坏） | 改门禁后；`all` 内含 |
| `python3 gates/cli.py sync-anchors` | 状态文件由 sanctioned CLI 写盘后，把 `STATE_ANCHOR_FILES` 的 sha256 重新登记进 `data/status/baselines/SHA256SUMS`（唯一实现 `sync_state_anchors`） | 改基线/台账基线写盘后（工具自动调用） |
| `python3 gates/cli.py baseline show\|update\|tolerate` | 基线管理：show=基线+历史；update=只升不降+强制 `--reason` 留痕；tolerate=登记显式 TOLERATED（强制 `--bug` BUG-xxx） | 基线/tolerance 变更 |
| `python3 gates/cli.py commit-msg <msgfile>` | commit-msg 钩子入口（证据门禁本体） | 钩子自动调用 |

### 门禁分层（2026-11-13 量化裁定）

逐门单独计时（warm）实测：

| 门 | 秒 | 占比 |
|---|---|---|
| `l4`（run-all 矩阵） | 440.03 | 97.3% |
| `rust-tests` | 4.16 | 0.9% |
| `docs-links` | 0.54 | 0.1% |
| 其余 10 门合计 | 0.60 | 0.1% |
| **总计** | **451s** | |

> 【2026-12-27 优化】`rust-tests` 用 `[profile.test] opt-level = 2`（Cargo.toml，热缓存 20.5s→4.0s，
> debug-assertions 保持开启、测试数不变）；`run_all_gates` 改为按注册顺序并行执行
> （墙钟≈最慢门，不再求和，输出顺序不变）；`check` 总耗时改按墙钟统计（8.1s，≤10s 预算）。
> 新增 `rust-fmt` 门（`cargo fmt --all -- --check`，rustfmt.toml max_width=120）。

裁定：**pre-commit 只跑快层（实测 6.5–8.2s，预算 `FAST_TIER_BUDGET_S=10s`）**，慢层
`SLOW_GATES = ("l4",)` 显式 SKIP 并打印显式调用路径；**慢层不进任何 git hook**
（commit 与 push 都不跑，只在 `gates/cli.py l4` / `check --full` / `all` / CI 里执行）。
理由：①440s 挂在 commit 上只会诱导 `--no-verify` 绕过——门禁最坏结局不是慢，是被绕过；
②挪到 pre-push 只是换等待位置、总等待不减（实测 push 仍 449.62s）；
③l4 失败面是 pixel/矩阵级回归，属里程碑/CI 验收点，不与每次提交同频。
每门耗时恒显式回显（`[PASS] 名称 ( 4.16s, ENABLED, …)`），超预算时 PASS 行附提示。

> 锚点与基线位置：ROM sha256 锚点 = `rom/SHA256SUMS`（若存在）否则 `data/status/baselines/SHA256SUMS`
> （sha256sum 兼容格式）；ratchet 基线 = `data/status/baselines/baseline.json`，
> 更新留痕 = `data/status/baselines/baseline_history.jsonl`（每条必须带 reason，且携带全量
> `metrics` 快照 + `baseline_sha256` 链）。**历史文件是下界锚，禁止删除/清空**；新仓库 bootstrap
> 需先落 genesis 记录（带 reason + metrics 快照），否则 baseline-integrity 按『历史缺失』FAIL。
>
> 覆盖台账 ratchet 锚 = `data/status/coverage_ledger.baseline.json`（`coverage-ratchet` 消费；
> 唯一写入口 = `tools/coverage_ledger.py --init`（仅首次建锚）/ `--update --reason TEXT`（只升不降），
> 不进入中央 baseline metrics 键集。删除台账不算停用：基线存在而台账缺失 ⇒ 门禁 FAIL。
>
> L4 逐采集点 ratchet 锚 = `data/status/l4_ratchet_baseline.json`（`l4` 门禁消费；match 集合
> 只增不减 + blocked 只减不增——**非**一致率百分比），唯一写入口 = `tools/baseline_update.py l4`
> （只升不降 + 强制 `--reason` 留痕，判定单源=gates/cli.py `l4_ratchet_violations`）。

## 门禁清单（随阶段启用，SKIP 显式打印）

| 门禁 | 内容 | 状态 |
|---|---|---|
| `rom-integrity` | `rom/` sha256 对照 SHA256SUMS | 启用（P0） |
| `seed-integrity` | `reference/seed/` 反汇编投影 sha+行数对照 baseline | S1 交付后启用 |
| `assets-manifest` | CHR/PRG 资产清单 ratchet（对照 baseline.json） | 启用 |
| `naming-ledger` | 每条 rename 带 evidence 可复现指针 | 台账创建后自动启用 |
| `knowledge-format` | 知识库 frontmatter/type/文件名前缀 | 启用 |
| `docs-links` | 文档相对链接有效性 | 启用 |
| `rust-tests` | `cargo test --workspace` + 测试数 ratchet | crates/ 创建后自动启用 |
| `rust-fmt` | 全库 `cargo fmt --all -- --check`（rustfmt.toml max_width=120，pre-commit 强制格式） | 启用（2026-12-27） |
| `l4` | L4 自动对拍：FCEUX-wine/gen4 参考逐采集点判定（旧 Mesen 矩阵腿已随 Task 8 退役） | 启用（Task 6） |
| `completeness-ratchet` | 完备性矩阵覆盖只增不降 | 矩阵建立后启用 |
| `coverage-ratchet` | 覆盖台账**累计计数**（rank≥state 的条目数）只增不降、条目 id 不减、逐条 rank 不回退、evidence 路径须存在、基线须带 CLI 留痕 | 台账建立后启用 |
| `staged-surface` | 暂存面≡工作树（提交面一致性：门禁结论必须描述被提交的树） | 启用（W5） |
| `tree-coherence` | Rust mod 引用⊆提交树（未跟踪件掩盖破树侦测） | 启用 |
| `doc-sync` | 双写片段逐字同文（pipeline↔design，F3 类漂移拦截） | 启用 |
| `shared-inode-locks` | CARGO_HOME 锁文件跨家共享 inode 机检（事故③护栏——硬链快照忘删锁复发面拦截） | 启用（事故③护栏） |
| `arch-contract` | analysis/ 不入库红线（G11 依赖方向判据已按 m21400 移除，重构期放开；拆分完成后再立新门禁） | 启用（r19→m21400 裁剪） |
| `data-boundary` | 数据边界 v2：三分母（`data` 只减不增 / `fixture` 禁进包 / `symbol` 免检，账本 `data/status/data_boundary_allowlist.json`）+ 全字面量形识别（十进制/元组/结构体）+ `assets/*.pack` 不入库 | 启用（W1/v2） |
| `tools-boundary` | 工具边界：`rom: &[u8]` 只允许出现在 `extract.rs` / `pack-tool`（运行期不读 ROM） | 启用（W1） |
| `asset-pack` | 资产包自证：包内每段 == 从 ROM 重算（`pack-tool verify`；缺 rom/pack 显式 SKIP） | 启用（W4） |
| `no-env-hooks` | 禁逻辑层环境变量测试钩子：诊断只能走独立测试用例或 `--trace` 启动参数（用户裁定 2026-11-15） | 启用（2026-11-15） |
| `bankvars` | 按区变量账本：`pending` 只减不增 + `covered` 必须带按区访问器（`tools/bankvars.py`） | 启用（结构驱动） |
| `dependency-direction` | crate 依赖方向：禁止方向/反向依赖 oracle/未登记 crate/清单不可解析 ⇒ FAIL | 启用（#372 阻断） |
| `architecture-boundary` | 新 crate 零命中（禁用标识符/地址区间字面量）+ 存量迁移目录基线只减不增/白名单（`gates/architecture_boundary.py`） | 启用（阶段 1） |
| `content-equivalence` | 内容等价：NES 旧解码 vs ContentPack 字段级比较（`pack-tool equivalence`；缺资产显式 SKIP + synthetic 常跑） | 启用（Task 4） |
| `content-boundary` | 内容边界：data/content 只放作者 JSON/PNG（禁 seed/生成物/大文件；manifest schema=2；项目资产登记许可） | 启用（Task 4.5） |

## 退役门禁（Task 8，2026-12-29）

随旧核心 `legacy-core`/`game-leaf`/`game-oracle` 退役，以下门禁已从 `GATES` 移除：`trace-diff`、`visual-diff`、`proof-checks`、`routine-inventory`、`arch-coupling`、`no-raw-addr`、`nes-map`、`raw-surface`；`semantic-purity` report-only 一并退役。对应工具与旧二进制删除（`tools/int_x_smt_proof.py`、`tools/routine_inventory.py`、`tools/no_raw_addr.py`、`tools/raw_surface.py`、`tools/nes_map_check.py` 等），`data/status/<对应>.json` 冻结为历史台账（不再执行 `--write`）。

- 形式化证明覆盖降级：`int-x`/`int-y` 证明仅覆盖旧 `legacy-core` 实现，modern（`game-core`）无等价证明，接受该风险（由功能覆盖 + 差分对拍承担）。
- 例程清单分母退役：376 条 override / 147 条 candidate 绑定旧 `legacy-core` 例程，modern 内核无 1:1 例程映射；覆盖改由 `docs/findings/functional-coverage.md` 承担。
- L4 活跃路径为 `gate_l4_fceux`（`tools/l4_fceux_judge.py` + `shots_fceux/gen4`）；旧 Mesen 矩阵回退与 `l4_touchlist` selftest（T1⑥）删除；`l4` 命令走 FCEUX。

## 设计原则

1. **SKIP/TOLERATED 显式打印**：静默通过的门禁等于没有门禁。
2. **基线 ratchet**：`data/status/baselines/baseline.json` 只升不降；更新基线必须在 commit 中说明
   "确认无回退"的证据。**手工改写/删历史机器可检出（t10 R1 + t14 F1 修复）**，缺一不可：
   - 唯一写入口 `baseline update --reason`（拒绝下调、拒绝低于历史下界、拒绝空说明）；
   - `baseline_history.jsonl` **存在性前置**：缺失/为空/损坏 ⇒ FAIL『历史缺失：基线单调性下界不可验证』
     （禁 vacuous 通过）；每条记录带全量 `metrics` 快照 + `baseline_sha256`（sha 链），
     任一 metric 无下界可依 ⇒ FAIL；『metric 现值 < 历史下界』⇒ FAIL『基线被手工调低』；
     『当前 baseline.json sha ≠ 历史链尾』⇒ FAIL 断链；损坏 JSON ⇒ 显式 [FAIL] 解析失败行（禁裸 traceback）；
   - `baseline.json` 与 `baseline_history.jsonl` 均纳入 `SHA256SUMS` sha 锚点（rom-integrity 同验：
     删/改任一状态文件即 FAIL）。
   非自洽/单侧改写不复存在（协调一致的多侧伪造仍靠 `data/status/` 证据门禁与评审把关）：
   污染状态上跑 `baseline update` 会在历史永久留下 `tamper_recovered` 痕迹；
   降基线的提交本身也走 `data/status/` 敏感路径证据门禁（见 hooks）。
3. **失败先定位层**（AGENTS.md §4）：门禁红 ≠ 反复重跑；也 ≠ 调阈值/加白名单。
4. **白名单唯一例外**：`gates/visual_whitelist.json`（S6 建立），变更需用户确认。
5. **门禁命令必须可本地复跑**：CI 与本地 `check` 完全等效，不许存在"只有 CI 会跑"的检查。

## hooks

```bash
bash gates/install-hooks.sh   # 挂接 pre-commit + commit-msg（慢层不进 hook）
```

- `pre-commit` → `gates/cli.py check`（快层 ≤10s）
- 慢层 `l4` → **无钩子**：`gates/cli.py l4` / `check --full` / `all` / CI 显式调用
- `commit-msg` → 触及 `data/naming/`、`data/status/`、`reference/`、`rom/` 的提交必须含
  `Evidence`/`Confidence` 字段（别名集合与本表严格一致：仅 `Evidence:`/`证据:` 与
  `Confidence:`/`置信度:`，不接受未文档化别名如『信心:』/『置信:』；缺失即拒）

敏感路径集合以 `gates/cli.py` 的 `SENSITIVE_PREFIXES` 为唯一源（文案由集合派生，防漂移）。
`data/status/` 纳入（t14 F1）：基线/历史是裁判的尺子，"降基线无痕提交"必须带证据字段；
baseline 更新本就强制 `--reason`，摩擦可接受。

触及语义（t10 R4②）：删除（D）与改名（R/C）的新旧两侧路径均计入"触及"，删敏感路径同样要证据字段。
另有『前置对象不得静默消失』守卫：门禁前置对象（台账/知识库/seed 等）一旦建立（对应 baseline 指标 >0
即登记 `established`），此后对象消失必须 FAIL『前置对象消失』，不得静默回 SKIP/PASS。

钩子本体是 `gates/hooks/pre-commit`、`gates/hooks/commit-msg` 薄封装，只 `exec python3 gates/cli.py …`；
扫描/裁定逻辑唯一存在于 `gates/cli.py`（无第二套扫描逻辑）。挂接幂等，外来 hook 自动备份。

## backlog（低优先）

- FAIL 文案归属线索（port2 提议，lead 2026-10-15 入账）：门禁 FAIL 时标注「哪个文件/谁的 diff
  引入的红」——现排查靠人肉对圈；实现面=FAIL detail 附相关文件路径/近期改动 hint。

### dependency-direction（#372 起为阻断门）

判据（每次 `check` 跑，进入 `GATES` 与 SUMMARY；`PASS24` 口径随之 +1 条）：

| 情形 | 处置 |
|---|---|
| 禁止方向（`DEP_FORBIDDEN`，如 `game-data → game-platform`） | **FAIL**，错误行点名 `crate: section 依赖 dep` |
| `Cargo.toml` 缺 `[package].name` 或读取失败 | **FAIL**（边界不可判定=不能按绿放行） |
| `crates/` 下出现未登记 crate（不在 `DEP_KNOWN_PACKAGES`） | **FAIL**：先登记分层意图（并更新本表）再放行 |
| 仓库尚无 `crates/` 目录（自举态） | PASS（行内注明「自举态」） |
| 外部依赖（非本仓 crate） | 只计数，不判定 |

豁免白名单：**当前为空**，本门不接受例外。确需临时放行时，必须在本节逐条写明
「crate、方向、理由、到期任务卡」，并在 `DEP_FORBIDDEN` 中显式收窄；禁止用
`--allow-*`/环境变量绕过（门禁不接受静默豁免）。

只读诊断：`python3 gates/cli.py report-only --gate dependency-direction [--root DIR] [--json] [--selftest]`

阶段 1 更新（WP1.1，宪章 §3.2）：

- 【2026-12-30 D0.1】`game-engine` 已删除并入 `game-core`：`DEP_KNOWN_PACKAGES`/`DEP_FORBIDDEN` 移除 `game-engine`，`game-render` 允许依赖 `game-core`；旧记录 `game-engine` 只允许 `game-domain`、`game-render` 依赖 `game-domain`+`game-engine` 等仅作历史。
- 【2026-12-30 D0.2】`game-domain` 已解散，领域类型与纯编解码并入 `game-core`：`DEP_KNOWN_PACKAGES`/`DEP_FORBIDDEN`/selftest fixture 移除 `game-domain`，`game-audio-apu` 允许并改为依赖 `game-core`；`game-domain` 相关旧记录仅作历史。
- 按宪章 §3.2 删除 `game-render-nes → game-data` 禁止项（保真呈现后端允许读 `game-data`）；
- 清单解析修正：`_cargo_manifest_edges` 同时识别 `[dependencies.<name>]` /
  `[dev-dependencies.<name>]` / `[build-dependencies.<name>]` 子表（此前漏读
  `crates/game-render-nes/Cargo.toml` 的 `[dependencies.game-data]`）；
- 依赖方向仍由本门唯一判定；NES 词汇/地址字面量扫描由 `architecture-boundary` 负责。

阶段 2 分层重构（`shell-layering-reintegration` Task 1）：

- `DEP_KNOWN_PACKAGES` 增 `game-audio-apu`、`game-app`、`game-contract`、`game-pc`；
- 唯一组合根为 `game-contract`/`game-pc`，仅它们可依赖保真后端
  `game-render-nes`/`game-audio-apu`；2026-12-29 Task 8 退役旧核心后 `legacy-core→game-render-nes`
  过渡白名单边（`DEP_LEGACY_BACKEND_EXIT`）已删除、`DEP_KNOWN_PACKAGES`/`DEP_COMPOSITION_ROOTS` 中旧三包条目已删除；`DEP_FORBIDDEN` 值集保留旧 `game-leaf`/`game-oracle` 名作防回归黑名单（旧核心 token 已统一为 `legacy-core` 并移出禁止集；`game-core` 现为新内核，按各 crate 规则禁止或允许），
  `game-shell-pc` 禁止全部非 platform 依赖，新增后端边一律红线；
- `game-app` 禁止全部后端（含 dev/build/target/package 别名），
  `game-audio-apu` 仅依赖 `game-render`/`game-core`（D0.2 后声音类型归 game-core）；
- `_cargo_manifest_edges` 增解析 `[target.*.dependencies]` /
  `[target.*.dev-dependencies]` / `[target.*.build-dependencies]` 及子表与 `package=` 别名；
- selftest 覆盖 target/dev/build/别名、legacy 新增后端边与组合根正反 fixture。

### architecture-boundary（阶段 1 WP1.1，阻断门）

实现单源：`gates/architecture_boundary.py`（`gates/cli.py` 调用并注册进 `GATES`/`check`）。
判据来自 `docs/design/modern-rewrite-charter.md` §3.4：

- **扫描面**：新 crate 源码 `crates/game-core/src`、`crates/game-render/src`、`crates/game-app/src`（`crates/game-domain/src` 已于 2026-12-30 D0.2 解散、`crates/game-engine/src` 已于 D0.1 合并删除）
  零命中硬检（strict）；存量迁移目录 `crates/game-platform/src`、`crates/game-shell`、
  `crates/game-data/src` 按 `data/status/architecture_boundary_legacy_baseline.json` 的
  2026-12-16 快照只减不增（legacy）。`*.rs` 测试模块同样在扫描面内。
- **命中类型**：代码 token 内含禁用标识符（大小写不敏感；注释与字符串/字符字面量不参与）：
  `read_ram/write_ram/read_wram/write_wram/memmap/ram_map/oam/ppu/vram/wram/nmi/bank/zero_page/
  zeropage/NesImage/NesStorage/NesMapped/Manager/apu/pulse/triangle/noise/duty_cycle/length_counter`；
  十六进制整数字面量落入禁用地址区间 `0x0000–0x07FF`、`0x2000–0x2007`、`0x4000–0x4017`、
  `0x6000–0xFFFF`（`0x1_0002` 等区间外值、十进制不算）。
- **判定**：strict 任何未豁免命中、legacy 新 `(path,kind,value)` 条目、计数大于基线、基线缺失/不可解析
  ⇒ FAIL；legacy 计数减少/命中消失只告警（只减不增）；白名单文件缺失按空白名单告警，格式非法 FAIL。
- **存量基线**：`data/status/architecture_boundary_legacy_baseline.json`
  （`schema="architecture-boundary-legacy-baseline-v1"`、`snapshot="2026-12-16"`、逐条 `path/kind/value/count`），
  仅在显式命令 `python3 gates/architecture_boundary.py --write-baseline` 下生成，不自动刷新。
- **白名单**：`data/status/architecture_boundary_allowlist.json`
  （`schema="architecture-boundary-allowlist-v1"`，条目 `path/kind/value/reason/evidence`）；
  初始为空，仅非地址领域常量可加，须独立 commit + 证据 + 独立复核。本阶段不新增条目。
- **豁免扫描面**：pack-tool / game-tools / tools / 后端 crate（`game-render-nes`、`game-audio-apu`）；
  旧 `legacy-core`/`game-leaf`/`game-oracle` 已随 Task 8（2026-12-29）退役删除。依赖方向由
  `dependency-direction` 唯一判定，本门不重复判箭头。

只读诊断：`python3 gates/architecture_boundary.py [--root DIR] [--write-baseline]`

### core-shape（#375，report-only）

按 #373 的机械判据接进 `check`，只判**形状**，不判箭头：

- M1：`crates/game-core/src` 模块级循环 SCC 数 ≤1（2026-12-29 现状 2 个 SCC——report-only 报告不阻断）；
- M4：单文件 ≤3000 行、单模块 ≤16000 行（2026-12-29 现状 max file sim.rs 6881、max module enemies 9710）；
- 与 `dependency-direction` 分工：本门只看“多大/是否成环”，箭头方向由前者管，不重复判定。

```bash
python3 gates/cli.py report-only --gate core-shape [--root DIR] [--json]
python3 gates/cli.py report-only --gate core-shape --selftest
```

`--selftest` 临时 fixture：正向 PASS，模块环 RED，>3000 行文件 RED。
（不影响 `check` 的 PASS/FAIL 计数）。

## layer-ledger：层准入账本（#378，report-only）

`data/status/layer-ledger.json` 回答「这一层/这个 crate 凭什么存在」：每个 workspace crate 一条
`id/layer/proof/date/admission`，其中 `admission` 含 `min_n`（≥3）、`scenario_pool`（可解析路径）、
`zero_diff_evidence`（真实产物或门禁读数）。

判 RED 的条件：workspace 有未登记 crate、缺字段、`layer` 不在允许集合、`proof`/`scenario_pool`/
`zero_diff_evidence` 路径不存在、`min_n<3`、重复 id、账本登记了不存在的 crate。

分工：本门只判「层是否获准存在」；箭头方向由 `dependency-direction` 判，模块/文件大小由
`core-shape` 判，三者不重复。起步为 report-only，不参与 `check` 的 PASS/FAIL 计数。

```bash
python3 gates/cli.py report-only --gate layer-ledger [--root DIR] [--json]
python3 gates/cli.py report-only --gate layer-ledger --selftest
```

