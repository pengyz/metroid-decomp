# gates/ — 门禁工具链

单一真相源是 `gates/cli.py`（AGENTS.md §5 的门禁表即其命令映射）。
**禁止**内嵌第二套扫描逻辑、禁止绕过/弱化/删除门禁；改门禁必须单独成 commit 并写明基线影响。
设计原则移植自 xiyou_remake（PAL3Decomp 教训）。

## 命令

| 命令 | 作用 | 何时跑 |
|---|---|---|
| `python3 gates/cli.py status` | 只读预检：门禁状态 + 基线对照（**动手前必跑**） | 每次会话开工 |
| `python3 gates/cli.py check` | **快层**总闸：≤10s（pre-commit 自动调用；慢层 `l4`/`visual-diff` 显式 SKIP 并注明兜底路径） | 任何 commit |
| `python3 gates/cli.py check --full` | **全量**总闸：含慢层 `l4`(run-all 440s)+`visual-diff`（**不进任何 git hook**，显式调用） | 里程碑 / CI |
| `python3 gates/cli.py rom` | ROM sha256 完整性 | 怀疑 `rom/` 被改 |
| `python3 gates/cli.py seed` | `reference/seed/` 投影完整性（D3 冻结基准） | 怀疑投影基准被改 |
| `python3 gates/cli.py naming` | 命名台账证据完整性 | 改 `data/naming/` 后 |
| `python3 gates/cli.py trace` | 差分 L1–L3（含子程序级 L2） | 改 game-data/game-core 后 |
| `python3 gates/cli.py visual` | 视觉 L4 | 改渲染后 |
| `python3 gates/cli.py l4` | L4 自动对拍：run-all 矩阵（用例×采集点三态）+ 逐采集点 ratchet（match 集合只增/blocked 只减，非聚合率） | 改 game-core/渲染后、里程碑收尾 |
| `python3 gates/cli.py all` | 全量（所有门禁 + selftest） | 里程碑收尾 |
| `python3 gates/cli.py report-only` | **report-only 门**（不参与 PASS/FAIL 计数）：`l4-reference-provenance` 校验 FCEUX 参考图 21 case/172 cell 的 12 字段 provenance、artifacts sha、matrix↔prov 一致；`dependency-direction` 扫 `crates/**/Cargo.toml` 直依赖（#372 起已**转为 check 阻断门**，见下文同名小节；此命令保留为只读诊断入口）；`core-shape` 按 #373 的 M1/M4 判 module SCC≤1、单文件≤3000、单模块≤16000（report-only，箭头由 dependency-direction 判）。`--gate` 选门，`--ref-dir`/`--root` 指定目录，`--json` 输出机器可读，`--selftest` 跑正/负 fixture | 采图后 / 复核参考图代际 / 重构依赖边界 |
| `python3 gates/cli.py selftest` | 工具链自证：ratchet 只升不降 / 基线↔历史完整性（历史下界·快照覆盖·sha 链·状态锚点）/ commit-msg 证据门禁（含 ProofDeferred）/ SKIP·TOLERATED 显式打印 / 注册表↔本文件清单 + 命令面双向相等 / proof 证书标记校验 + 触发判定 + DEFERRED 欠账（突变打回用例）/ L4 逐采集点 ratchet 反向打回（match 缩水·新增 blocked·9/10 换坏） | 改门禁后；`all` 内含 |
| `python3 gates/cli.py sync-anchors` | 状态文件由 sanctioned CLI 写盘后，把 `STATE_ANCHOR_FILES` 的 sha256 重新登记进 `data/status/baselines/SHA256SUMS`（唯一实现 `sync_state_anchors`） | 改基线/台账基线写盘后（工具自动调用） |
| `python3 gates/cli.py baseline show\|update\|tolerate` | 基线管理：show=基线+历史；update=只升不降+强制 `--reason` 留痕；tolerate=登记显式 TOLERATED（强制 `--bug` BUG-xxx） | 基线/tolerance 变更 |
| `python3 gates/cli.py commit-msg <msgfile>` | commit-msg 钩子入口（证据门禁本体） | 钩子自动调用 |

### 门禁分层（2026-11-13 量化裁定）

逐门单独计时（warm）实测：

| 门 | 秒 | 占比 |
|---|---|---|
| `l4`（run-all 矩阵） | 440.03 | 97.3% |
| `visual-diff` | 4.41 | 1.0% |
| `rust-tests` | 4.16 | 0.9% |
| `trace-diff` | 1.33 | 0.3% |
| `docs-links` | 0.54 | 0.1% |
| 其余 10 门合计 | 0.60 | 0.1% |
| **总计** | **451s** | |

> 【2026-12-27 优化】`rust-tests` 用 `[profile.test] opt-level = 2`（Cargo.toml，热缓存 20.5s→4.0s，
> debug-assertions 保持开启、测试数不变）；`run_all_gates` 改为按注册顺序并行执行
> （墙钟≈最慢门，不再求和，输出顺序不变）；`check` 总耗时改按墙钟统计（8.1s，≤10s 预算）。
> 新增 `rust-fmt` 门（`cargo fmt --all -- --check`，rustfmt.toml max_width=120）。

裁定：**pre-commit 只跑快层（实测 6.5–8.2s，预算 `FAST_TIER_BUDGET_S=10s`）**，慢层
`SLOW_GATES = ("l4", "visual-diff")` 显式 SKIP 并打印显式调用路径；**慢层不进任何 git hook**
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
| `trace-diff` | L3：帧级状态向量逐 tick 比对（oracle vs Rust） | 启用（oracle 腿；game-core 腿 S5 自动启用） |
| `visual-diff` | L4：截图逐像素（白名单外） | S6 启用 |
| `l4` | L4 自动对拍：run-all 矩阵（用例×采集点三态）+ 逐采集点 ratchet（match 集合只增/blocked 只减，非聚合率） | 启用（Task 6） |
| `completeness-ratchet` | 完备性矩阵覆盖只增不降 | 矩阵建立后启用 |
| `coverage-ratchet` | 覆盖台账**累计计数**（rank≥state 的条目数）只增不降、条目 id 不减、逐条 rank 不回退、evidence 路径须存在、基线须带 CLI 留痕 | 台账建立后启用 |
| `proof-checks` | int_x SMT 证明+公式↔Rust 桥接复跑（证书防腐） | 启用（按变更面触发；SMT+桥接内联；int_y 穷举留 CI/里程碑） |
| `staged-surface` | 暂存面≡工作树（提交面一致性：门禁结论必须描述被提交的树） | 启用（W5） |
| `tree-coherence` | Rust mod 引用⊆提交树（未跟踪件掩盖破树侦测） | 启用 |
| `doc-sync` | 双写片段逐字同文（pipeline↔design，F3 类漂移拦截） | 启用 |
| `shared-inode-locks` | CARGO_HOME 锁文件跨家共享 inode 机检（事故③护栏——硬链快照忘删锁复发面拦截） | 启用（事故③护栏） |
| `arch-contract` | analysis/ 不入库红线（G11 依赖方向判据已按 m21400 移除，重构期放开；拆分完成后再立新门禁） | 启用（r19→m21400 裁剪） |
| `arch-coupling` | 业务层禁止新增 FC 内存结构直接依赖（字面量地址/`ram_map` 符号进访问器、绕过访问器直接索引 `.ram`/`.wram`/`.oam`/`.io`）；存量以 `data/status/arch_coupling_allowlist.json` 放行，账本 `file+kind+指纹+count` 只减不增 | 启用（B0） |
| `data-boundary` | 数据边界 v2：三分母（`data` 只减不增 / `fixture` 禁进包 / `symbol` 免检，账本 `data/status/data_boundary_allowlist.json`）+ 全字面量形识别（十进制/元组/结构体）+ `assets/*.pack` 不入库 | 启用（W1/v2） |
| `tools-boundary` | 工具边界：`rom: &[u8]` 只允许出现在 `extract.rs` / `pack-tool`（运行期不读 ROM） | 启用（W1） |
| `asset-pack` | 资产包自证：包内每段 == 从 ROM 重算（`pack-tool verify`；缺 rom/pack 显式 SKIP） | 启用（W4） |
| `no-env-hooks` | 禁逻辑层环境变量测试钩子：诊断只能走独立测试用例或 `--trace` 启动参数（用户裁定 2026-11-15） | 启用（2026-11-15） |
| `routine-inventory` | 例程清单：`unported` 只减不增 + 分母指纹不漂移（`tools/routine_inventory.py --check`） | 启用（结构驱动） |
| `bankvars` | 按区变量账本：`pending` 只减不增 + `covered` 必须带按区访问器（`tools/bankvars.py`） | 启用（结构驱动） |
| `no-raw-addr` | typed 绕过面只减不增（字面量识别含 `u16` 后缀与大小写变体；**不含 `0x400` 短形**——它同时是名表段长，会产生假阳）：**生产面**裸地址字面量 + `ram_map::X` 具名常量（`tools/no_raw_addr.py`，双账本；测试面单独统计不参与棘轮——测试钉 NES 字节是断言，用 typed 视图会让断言读回自己） | 启用（typed 域） |
| `nes-map` | 静态腿三态（P2）：比对面 = `$0000-$07FF ∪ $6AF4-$6BD3`（2272 B，与 `memmap/observe/dump.rs` 的 `DUMP_LEN` 同源）；Owner 每字节恰一个、View 必须叠在 Owner 上、Unmodeled 不得抢已声明位；比对面内无任何声明 = Undeclared，登记 `data/status/nes_map.json` 且**只减不增**、每段 reason 指向真实代码位置；重叠/跨域冲突/账本外新空洞 = FAIL（`tools/nes_map_check.py`） | 启用（P2 收尾） |
| `raw-surface` | 裸字节读写面（`memmap/raw.rs`）**文件级**棘轮：新文件不许接入、总量只减不增（`tools/raw_surface.py`）。与 `no-raw-addr` 互补——本门管整片裸面、`no-raw-addr` 管受监控地址族的字面量 | 启用（typed 域） |
| `dependency-direction` | crate 依赖方向：禁止方向/反向依赖 oracle/未登记 crate/清单不可解析 ⇒ FAIL | 启用（#372 阻断） |
| `architecture-boundary` | 新 crate 零命中（禁用标识符/地址区间字面量）+ 存量迁移目录基线只减不增/白名单（`gates/architecture_boundary.py`） | 启用（阶段 1） |

### proof-checks（证书防腐 v2，2026-10-15）

证明证书（SMT unsat / 桥接 0 分歧 / 穷举 0 分歧）入库后若无机器复跑机制，代码改动后旧声明
**静默腐烂**（int-x 复审遗留 3）。v2（设计真相源：rounds/r7 proof-checks v2 设计节）：

- **按变更面触发**：delta（staged∪worktree-vs-HEAD）∩ S_intx = ∅ ⇒ 显式 `SKIP` 行
  （docs-only commit 免 ~43s 全量）。S_intx = integrators.rs /
  int_x_smt_proof.py / int-x-bridge.rs / int-y-proof.rs（可影响证书三面的文件全入面）；
  `GATES_PROOF_FORCE=1 python3 gates/cli.py check` 无视变更面强制全量（CI/里程碑/销账）。
  fail-safe：git 不可判 ⇒ 跑全量（**不确定绝不导向跳过**）；S_intx 文件消失 ⇒
  FAIL『前置对象消失』。
- **常驻腿**：`tools/int_x_smt_proof.py`（SMT miter 2^40 + 公式↔Rust 桥接 66,976 点）；
  前置 `cargo build --release -p game-oracle --bin int-x-bridge` **新鲜构建**——stale 桥接
  二进制=假绿，正是腐烂面本身。
- **可选腿**：int_y 2^32 穷举（实测 ~4 分钟）——`GATES_PROOF_FULL=1` 启用（CI/里程碑）；
  默认显式 `SKIP` 打印，绝不静默。
- **证书输出标记校验**：`SMT PROOF…unsat`、`BRIDGE…分歧 0`、`EXHAUSTIVE PROOF…
  4294967296…0 分歧`——exit 0 但标记消失/枚举面缩水/分歧非零一律 FAIL（selftest 含突变
  打回用例）。
- **环境超时 ≠ 证书失败（DEFERRED 欠账制）**：证书坏=FAIL（无豁免）；wall-clock 超时等
  执行不能=原样重试 1 次后 `DEFERRED(环境)` + 欠账登记 `gates/proof_deferred.jsonl`。
  防绿底线：DEFERRED 绝不计 PASS——收尾行打 `CHECK: PASS-WITH-DEFERRED` 不打裸 PASS；
  欠账不静默消失（未销账持续显式 WARN；欠账文件入 sha 锚点，删账=rom-integrity FAIL）。
  **解锁判据**：任一次全量 proof-checks PASS 自动销账（settled 落 PASS 输出原文）；
  欠账期含 S_intx 变更的 commit 必须带 `ProofDeferred: <欠账 id>`（commit-msg 强制）。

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
- 慢层 `l4`/`visual-diff` → **无钩子**：`gates/cli.py l4` / `check --full` / `all` / CI 显式调用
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

## arch-coupling（B0 架构止血）口径

**要解决的问题**：FC 内存投影（$0000–$07FF、PPU 寄存器、bank 窗口、OAM）是保真手段，不是业务
API。存量业务层大量以字面量地址「直接摸内存」，重构期若继续新增，等于边改边加债。本门禁只回答
一个问题：**业务层有没有新增对 FC 内存结构的直接依赖**（依赖方向），不回答地址取值对不对。

**扫描面**：`crates/game-core/src/` 下 12 个业务目录（`samus` `weapon` `enemy` `world` `object`
`render` `title` `ui` `sound` `pickup` `input` `ending`）。允许面是 `memmap/` 边界与访问器内部；
业务层应走 typed 字段或域句柄（见 `docs/design/fc-memory-projection-architecture.md` §2.1）。

**三类命中**（注释内不算，复用 `strip_rust_comments`）：

| kind | 形态 | 例 |
|---|---|---|
| `lit` | 字面量地址进访问器 | `mem.read_ram(0x0302)` / `mem.write_wram(0x6014)` |
| `sym` | `ram_map` 符号进访问器 | `mem.read_ram(ram_map::SAMUS_X)` |
| `direct` | 绕过访问器直接索引投影 | `out.ram[lo] = self.tri;` |

`sym` 与 `lit` 同权：符号只是地址的另一种写法，否则「把字面量改写成符号」即可绕过门禁。

**账本形状**：`data/status/arch_coupling_allowlist.json`，每条 = `file + kind + 归一化指纹 + count`。
指纹 = 行内空白折叠 + `0xNN`/`$NN`/十进制地址归一化为 `HEX` ⇒ **插行、改地址取值都不改变账本**，
账本只描述依赖形状。不带行号（行号随插行抖动，会让每次无关改动都红）。

**报告口径（lead 2026-11-23 裁定）**：新增类违规报 `file:line + kind + 指纹`（行号可用于定位）；`count` 上调类只报 `file + kind + count 变化`，**行号不作判据**（同一指纹多处出现，首行行号只作参考）。

**账本 `count` 的语义（唯一口径）**：`count` = **该指纹（同一表达式）在本文件出现的点数**，
不是行号、不是最大行号，也不是「出现过几次」以外的任何量。账本必须自洽：
`sum(count) == total_points`，且同一 `(file, kind, 指纹)` 只允许一条。
（历史上 `analysis/_probe/gate15_apply_and_verify.sh` 曾用 `max(v)`（v 是行号列表）生成 `count`，
把 ratchet 变成「涨到最大行号才红」；该脚本不入库，重生成一律按下面「如何重生成账本」一节做。）

**基线的取法（2026-11-24 加固，#28）**：基线**只认已提交的账本** `git show HEAD:data/status/arch_coupling_allowlist.json`，
工作树账本不作基线。理由：以工作树为基线时，「代码里新增一条依赖 + 同一 commit 往账本追加一条匹配
条目」可自证清白（对影 2026-11-24 实测的绕过路径，`write_wram(0x00AB,7)` + 追加条目 ⇒ 旧实现 PASS）。
HEAD 缺账本时退到暂存区（`:路径`）并**显式打印**「首次落地例外」；暂存区也没有则 **红**（fail-loud），
不接受以工作树自适应为基线。

**只减不增的机械判据**（四条，互斥、可代入复算）：
- 工作树账本不自洽（重复条目 / `count<1` / `sum(count) != total_points`）⇒ **红**；
- 工作树账本出现基线（HEAD）里没有的条目、或同键 `count` 大于基线值 ⇒ **红**（账本侧放宽）；
- 扫描出（file, kind, 指纹）不在**工作树账本** ⇒ **红**（新增直接依赖；也覆盖「删账本但代码仍在」——
  删账本不等于修代码，这正是 ratchet 的牙齿）；
- 扫描出该指纹的处数大于工作树账本 `count` ⇒ **红**（同一语句多了一处）；
- 账本条目多于扫描结果 ⇒ **绿**（修掉一处后允许保留旧条目，报告里显式写「账本比当前树多 N 条，
  可 `--write` 下调，不阻塞」）。

**盲区（明写，不许当成已覆盖）**：地址取值的正确性、typed 字段是否真的对上 ROM 语义、运行时
行为差异——本门禁一概不管，由 L4 对拍与单测覆盖。基线在门禁合入时生成；并行未提交的改动会让
它红，属预期（提交面一致性由 `staged-surface` 门禁另行约束）。

**如何重生成账本（唯一口径，替代 `analysis/_probe` 的旧交接脚本）**：

```bash
python3 - <<'PY'
import importlib.util, json, pathlib
root = pathlib.Path(".").resolve()
spec = importlib.util.spec_from_file_location("g", root / "gates/cli.py")
m = importlib.util.module_from_spec(spec); spec.loader.exec_module(m)
hits = m.arch_coupling_scan(root)
entries = [{"file": f, "kind": k, "fingerprint": fp, "count": len(v)}   # count = 出现点数，不是行号
           for (f, k, fp), v in sorted(hits.items())]
doc = {"schema": 1,
       "note": "B0 架构止血基线：业务层 FC 内存结构直接依赖。账本 file + kind + 归一化指纹 + count"
               "（count=该指纹出现点数），只减不增；改地址取值不触发（0xNN 已归一化为 HEX），"
               "取值正确性由 L4/单测覆盖。",
       "scan_dirs": list(m.ARCH_COUPLING_DIRS),
       "kinds": {"lit": "字面量地址进访问器", "sym": "ram_map 符号进访问器",
                 "direct": "绕过访问器直接索引 .ram/.wram/.oam/.io"},
       "total_points": sum(len(v) for v in hits.values()),
       "entries": entries}
assert doc["total_points"] == sum(e["count"] for e in entries), "自检：sum(count) 必须等于总点数"
(root / m.ARCH_COUPLING_REL).write_text(json.dumps(doc, ensure_ascii=False, indent=1) + "\n", encoding="utf-8")
print(f"账本已写：{len(entries)} 指纹 / {doc['total_points']} 点")
PY
```

生成后必须留在同一 commit 里，并遵守两条：账本条目对 HEAD **只减不增**（新增代码依赖会先红，
不要用重生成把红冲掉）；`sum(count)==total_points` 自检通过。**不要**用工作树账本当基线，
也不要为了过门禁手工删条目——删账本不删代码，判据 3 仍会红。

## backlog（低优先）

- FAIL 文案归属线索（port2 提议，lead 2026-10-15 入账）：门禁 FAIL 时标注「哪个文件/谁的 diff
  引入的红」——现排查靠人肉对圈；实现面=FAIL detail 附相关文件路径/近期改动 hint。

### dependency-direction（#372 起为阻断门）

判据（每次 `check` 跑，进入 `GATES` 与 SUMMARY；`PASS24` 口径随之 +1 条）：

| 情形 | 处置 |
|---|---|
| 禁止方向（`DEP_FORBIDDEN`，如 `game-core → game-platform`） | **FAIL**，错误行点名 `crate: section 依赖 dep` |
| 任意 crate（非 `game-oracle` 自身）依赖 `game-oracle` | **FAIL**（生产/工具不得依赖对拍宿主） |
| `Cargo.toml` 缺 `[package].name` 或读取失败 | **FAIL**（边界不可判定=不能按绿放行） |
| `crates/` 下出现未登记 crate（不在 `DEP_KNOWN_PACKAGES`） | **FAIL**：先登记分层意图（并更新本表）再放行 |
| 仓库尚无 `crates/` 目录（自举态） | PASS（行内注明「自举态」） |
| 外部依赖（非本仓 crate） | 只计数，不判定 |

豁免白名单：**当前为空**，本门不接受例外。确需临时放行时，必须在本节逐条写明
「crate、方向、理由、到期任务卡」，并在 `DEP_FORBIDDEN` 中显式收窄；禁止用
`--allow-*`/环境变量绕过（门禁不接受静默豁免）。

只读诊断：`python3 gates/cli.py report-only --gate dependency-direction [--root DIR] [--json] [--selftest]`

阶段 1 更新（WP1.1，宪章 §3.2）：

- `DEP_KNOWN_PACKAGES` 增 `game-sim`、`game-present`；`game-sim` 禁止除 `game-domain`/`game-data`
  外的本仓依赖，`game-present` 禁止除 `game-domain` 外的本仓依赖；`game-domain` 增禁
  `game-sim`/`game-present`；
- 按宪章 §3.2 删除 `game-present-nes → game-data` 禁止项（保真呈现后端允许读 `game-data`）；
- 清单解析修正：`_cargo_manifest_edges` 同时识别 `[dependencies.<name>]` /
  `[dev-dependencies.<name>]` / `[build-dependencies.<name>]` 子表（此前漏读
  `crates/game-present-nes/Cargo.toml` 的 `[dependencies.game-data]`）；
- 依赖方向仍由本门唯一判定；NES 词汇/地址字面量扫描由 `architecture-boundary` 负责。

阶段 2 分层重构（`shell-layering-reintegration` Task 1）：

- `DEP_KNOWN_PACKAGES` 增 `game-audio-apu`、`game-app`、`game-contract`、`game-pc`；
- 唯一组合根为 `game-contract`/`game-pc`/`game-oracle`，仅它们可依赖保真后端
  `game-present-nes`/`game-audio-apu`；Task4 后仅剩 `game-core→game-present-nes` 一条既有过渡白名单边
  （Task8 清零；`game-leaf` 不豁免、`game-shell-pc` 已禁止全部非 platform 依赖），新增后端边一律红线；
- `game-app` 禁止全部后端（含 dev/build/target/package 别名），
  `game-audio-apu` 仅依赖 `game-present`/`game-domain`/`game-data`；
- `_cargo_manifest_edges` 增解析 `[target.*.dependencies]` /
  `[target.*.dev-dependencies]` / `[target.*.build-dependencies]` 及子表与 `package=` 别名；
- selftest 覆盖 target/dev/build/别名、legacy 新增后端边与组合根正反 fixture。

### architecture-boundary（阶段 1 WP1.1，阻断门）

实现单源：`gates/architecture_boundary.py`（`gates/cli.py` 调用并注册进 `GATES`/`check`）。
判据来自 `docs/design/modern-rewrite-charter.md` §3.4：

- **扫描面**：新 crate 源码 `crates/game-domain/src`、`crates/game-sim/src`、`crates/game-present/src`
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
- **豁免扫描面**：pack-tool / game-oracle / game-tools / tools / 后端 crate（`game-present-nes`）/
  `game-core` / `game-leaf`；依赖方向由 `dependency-direction` 唯一判定，本门不重复判箭头。

只读诊断：`python3 gates/architecture_boundary.py [--root DIR] [--write-baseline]`

### core-shape（#375，report-only）

按 #373 的机械判据接进 `check`，只判**形状**，不判箭头：

- M1：`crates/game-core/src` 模块级循环 SCC 数 ≤1（当前 1 个 12 模块 SCC）；
- M4：单文件 ≤3000 行、单模块 ≤16000 行（当前 max file 2931、max module 13969）；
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

## semantic-purity：NES 词泄漏词表门（#380，report-only）

口径在 `gates/lib_semantic.py`（与 `analysis/verify/379/census.py` 同 strip/term 思路）：扫描
`crates/game-core/src/**/*.rs`，去注释/字符串、排除测试文件与 `crates/present-nes/**`，
按**标识符词边界**（词首 / `_` 后 / 大小写转折）命中 `oam|ppu|nmi|vram|nametable|chr|scanline|mapper`，
`$2000-$2007`/`0x2000-0x2007` 归并 `ppu_reg`。only-shrink：基线 `data/status/semantic_purity_baseline.json`
按 `(file,term)` 冻结，新文件/新词/超量都 RED。

```bash
python3 gates/cli.py report-only --gate semantic-purity [--write] [--root DIR] [--json]
python3 gates/cli.py report-only --gate semantic-purity --selftest
```

> 计数口径说明：#379 普查的正则漏掉了「标识符以 NES 词开头」的情形（`OamShadow`、`ppuctrl`、`oam`
> 全不命中），所以它报 51 文件/282 次；本门按卡面负例（`OamShadow` 必须 RED）计入这些标识符，
> 冻结基线为 75 文件/1025 次（5 术语子集 853 次）。present-nes 落地前，`render/` 与 `frame/nmi.rs` 并**不豁免**，它们计入基线（比卡面括注更严）。`--write` 只允许缩小基线：任何 `(file,term)` 增长都会被拒绝（`[REFUSE]` + rc=1），改大必须手工编辑 JSON 并单独 commit 说明。
