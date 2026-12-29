# 阶段 1 现代内核第一竖切 Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** 按 `docs/spec/modern-kernel-foundation.md` 落成阶段 1 竖切：新建 `game-rules-nes` / `game-render` 与阶段 1 领域值对象，引入 `architecture-boundary` 门禁与依赖方向更新；在新内核路径上跑通「开机 → 标题 → 开始 → 第一房间玩家移动/跳跃/射击」，用 `s1-*` 契约场景在 `--kernel modern` 下取得 T2 全绿；经中立场景与 `game-render-nes` 保真光栅化输出检查点截图诊断（记录 sha256）；旧 `game-core` 默认路径保持不变。

**Architecture:** `game-domain`（零依赖语义值对象）→ `game-rules-nes`（确定性 60Hz 模拟，只依赖 `game-domain`+`game-data`）→ `game-render`（中立 `Scene` + `Renderer` trait，只依赖 `game-domain`）→ `game-render-nes`（保真 `Renderer` 实现，依赖 `game-render`+`game-data`）→ `game-shell-pc`（`--kernel modern` 组装、输入调度、契约观测适配）。契约测试台 `tools/contract/` 增 `--kernel` 透传与 4 个 `s1-*` 场景；旧内核与全部既有门禁不变。

**Tech Stack:** Rust 2021（workspace 新增两个 crate；无第三方新依赖）/ Python 3 标准库（`tools/contract`、`gates`）/ FCEUX 2.2.3（既有 oracle 采集）。

**Spec:** `docs/spec/modern-kernel-foundation.md`（阶段 1 规格）；上位：`docs/design/modern-rewrite-charter.md` §3–§4、`docs/design/modern-rewrite-development-plan.md` §4 WP1.1–WP1.5；契约：`docs/spec/presentation-contract.md`。

**Global Constraints:**

- 规格 `docs/spec/modern-kernel-foundation.md` 是阶段 1 唯一行为口径（标题时间线、玩家物理数值、`s1-*` 场景、呈现诊断）；与旧核心/旧规格冲突时先取证，不得私自改常量或弱化判据。
- **每步执行后必须独立复核**（用户 m11809 指令 + AGENTS §5 + 宪章 §4）：每个 Task 完成后派独立 verifier（证伪立场、独立 worktree、不得为实施方）复核该 Task 改动与证据；**verdict=pass 才算 Task 完成**；WP1.1–WP1.5 各收口一次复核，阶段 1 出口单独复核。复核结论写进 findings/复核记录并入库。
- 每个任务动手前 `python3 gates/cli.py status`；Task 1（门禁）必须**单独 commit**（不得与功能混提）；每个 Task 提交前 `python3 gates/cli.py check` 无新增 FAIL / 无静默 SKIP；改 `game-core` 不在此阶段（除非明确要求并跑 `trace`）；收尾运行 `python3 gates/cli.py all` 并如实记录既存失败。
- 架构边界（宪章 §3.4）：`game-domain`/`game-rules-nes`/`game-render` 中不得出现 NES 标识符与地址字面量（`architecture-boundary` 硬检）；`game-rules-nes` 不依赖 `game-platform`/`game-render`/后端；`game-render` 不依赖 `game-data`/`game-rules-nes`/平台；新 crate 不依赖 `game-core`/`game-leaf`/`pack-tool`；`game-domain` 零依赖。`game-core` 冻结，不作实现基础（只作参考/回归网）。
- 新 crate 与 shell 新代码不得出现宪章 §3.4 禁用地址区间字面量（如 `0xFC00`/`0x0300`）；物理/契约常量用十进制或具名语义常量（跳跃初速 `-1024`、能量 300→契约 768 由语义转换函数计算），白名单初始为空且本阶段不新增条目。
- 复核与提交顺序：每个 Task 的步骤统一为 实现+测试 → 门禁 → 独立 verifier 复核（独立 worktree、凭工作树 diff/新文件清单或临时分支；不得为实施方）→ **verdict=pass 后正式 commit** 入库；Task 内不得先正式提交再等复核。verifier 复核记录随该 Task 的文档提交入库。
- 领域纯净：位置是世界像素坐标，不是屏幕坐标；速度用 Q8.8 定点语义；不出现 `$` 地址、RAM 缓冲镜像、NES 内存布局；内容（房间格/调色板/图形）只在边界从 `game-data` 读取。
- 测试台显式参数：`game-shell-pc --kernel <legacy|modern>`（缺省 `legacy`，行为必须与阶段 0 一致）；契约观测走既有 `--contract-*` 参数；禁止 `std::env::var*` 开关行为（`no-env-hooks`）。`--kernel modern` 与契约/截图模式只按显式参数触发，缺省不写文件。
- 视觉判据：阶段 1 不要求与 oracle 像素等值（宪章 §2.4：像素对比是诊断）；新路径按 checkpoints 生成原始 RGB 帧并存 `analysis/contract/<id>/` 等不入库目录，sha256 记入 finding；既有 L4 smoke（`python3 gates/cli.py l4`）结果不得回退。
- 旧核心 `crates/game-core`、`game-data`、`game-render-nes` 的既有公共 API 兼容；不得改 `game-core` 行为；不改门禁阈值/白名单来让任务过。新增 `data/status/architecture_boundary_allowlist.json` 只有非地址领域常量的独立 commit 才能增条目。
- 阶段 1 不做：滚动/相机/房间切换/门/电梯/房间加载任务、敌人/道具/伤害/死亡、密码/Continue/Intro 重放/结局、音频/存档/UI/现代化特性、弹体飞行与命中（规格 §1）。
- Rust 生产代码不得用测试钩子；`cargo test --workspace` 维护 `rust_test_count` 基线（只升不降；更新需 `baseline update --reason` 说明，并在提交信息写明）。
- 本计划不新增 `s1-*` 之外的场景字段/观测 schema；阶段 0 契约工具测试（`tools/tests/test_contract_*.py`）必须保持通过。

**Review Focus：**

- **规格一致性**：标题相位时间线（`PowerOn 7 / IntroInit 7 / IntroBackground 3 / IntroFadeDelay 2 / IntroFade 207 / TitleReady 等待 / StartTransition 2 / StartMenu 等待 / GameEntering 10`）、START 快捷门（仅 `IntroInit..TitleReady` 的 `TitleRoutine < 0x15` 阶段响应；`PowerOn` 的 255 不响应；各阶段 START 沿**同 tick**进 `StartTransition`）、`StartMenu` START→下一 tick mode=Game 且 `game_mode_changed@351`、`GameEntering`=切换后 10 过渡 tick、T+11(362) 就绪（health 768、pos 128,176）、随后 440 tick 开场控制锁至 f801（f802 起响应输入）、玩家物理（±48/256 加速、地面 384/256/空中 288/256 限幅、跳跃初速 -4、重力 24/256、钳位 [-6,+5]、`jump_displacement` 逐像素，变高跳=`speed_y<0 && jump_displacement>=32 && 本 tick 未按住 jump` 清速度、落地不清 jump_displacement、rx=4/ry=15、tile<160 阻挡、8px 对齐碰撞门、站立起跳事件 tick 无位移/下一 tick 起位移）与 `s1-*` 场景数值对齐（`s1-walk` hold 800–810 不滚动）。
- **架构边界**：新 crate 依赖只走允许方向；`game-rules-nes`/`game-render` 零 NES 词汇/地址；`game-domain` 零依赖；`game-data` 只读内容接口；`game-shell-pc` 的契约适配只做语义投影（不引入 NES 布局到 `game-rules-nes`）；`architecture-boundary` 与 `dependency-direction` 均 PASS，基线只减不增。
- **契约 T2 真实全绿**：`s1-title-start` / `s1-walk` / `s1-jump` / `s1-shoot` 在 `--kernel modern` 下 `run.py run <id> --kernel modern --runs 3` 全为 `match`（无 `not_covered`/`error`/`diverge`），且 `--kernel legacy` 既有 12 场景读数不变；oracle 流仍走 `capture-oracle`（scenario_case 采集）。
- **确定性**：同一输入三次运行产生的 impl 流 sha256 相同；`Sim` 无 I/O/时钟/随机/环境变量/全局态；输入沿计算不跨 tick 泄漏。
- **测试有效性**：每个任务先写失败测试；关键断言可被变异击红（改常量/上限/帧数/事件顺序/坐标）；不依赖本地 `.gitignore` 文件（`movies/`）才通过的测试不阻塞；测试无静默跳过。
- **呈现诊断**：`--kernel modern` 生成的检查点原始 RGB 帧存在、尺寸 256×240、sha256 记录到 finding；旧 `gates/cli.py l4` 结果与入口无回退；缺省路径不生成文件。
- **提交与复核**：任务级小步提交；门禁单独 commit；每个 Task 的独立复核 verdict 入库（findings `stage1-vertical-slice.md` 或 `docs/spec/modern-kernel-foundation.md` 进度节）；不伪造复核、不跳过 `status/check/all`。

---

## File Structure

| 文件 | 责任 | 任务 |
|---|---|---|
| `gates/architecture_boundary.py` | 新门禁：禁用标识符/地址区间扫描、存量基线与白名单校验 | Task 1 |
| `gates/cli.py` | 更新 `DEP_KNOWN_PACKAGES`/`DEP_FORBIDDEN`、修 `_cargo_manifest_edges` 子表、注册 `architecture-boundary` | Task 1 |
| `gates/README.md` | 记录 `architecture-boundary` 判据与 `dependency-direction` 更新 | Task 1 |
| `data/status/architecture_boundary_legacy_baseline.json` | 2026-12-16 存量基线（契约宪章 §3.4，只减不增） | Task 1 |
| `data/status/architecture_boundary_allowlist.json` | 白名单（初始空；新增独立 commit + 证据） | Task 1 |
| `tools/tests/test_architecture_boundary.py` | 门禁扫描/基线/子表解析 pytest | Task 1 |
| `crates/game-domain/src/world.rs` | `0xFFFF` → `u16::MAX`（去掉地址字面量） | Task 1 |
| `crates/game-domain/src/{input,mode,player,event,room}.rs` | 领域值对象（输入/模式/玩家/事件/房间格） | Task 2 |
| `crates/game-domain/src/lib.rs` | 导出新类型 | Task 2 |
| `crates/game-render/Cargo.toml`/`src/lib.rs` | 新 crate：`Rgb`/`TileGrid`/`Sprite`/`Scene`/`Frame`/`Renderer` | Task 2 |
| `crates/game-rules-nes/Cargo.toml`/`src/lib.rs` | 新 crate 骨架（仅依赖 game-domain+game-data） | Task 2 |
| `Cargo.toml` | workspace members 增 game-rules-nes/game-render | Task 2 |
| `data/status/layer-ledger.json` | 登记 game-rules-nes/game-render 层 | Task 2 |
| `crates/game-rules-nes/src/content.rs` | `game-data` 房间流→`RoomLayout`（32×30，tile/passable/palette） | Task 3 |
| `crates/game-rules-nes/src/flow.rs` | 标题/开始语义状态机（相位/START 沿/定时） | Task 4 |
| `crates/game-rules-nes/src/player.rs` | 玩家状态/跳跃/移动/射击语义与静态碰撞 | Task 5 |
| `crates/game-rules-nes/src/sim.rs` | `Sim` 组合（tick、模式、事件顺序、玩家就绪） | Task 6 |
| `tools/contract/run.py` | `--kernel` 透传（capture-impl/run） | Task 7 |
| `tools/contract/inputs.py` | 新场景输入调度（复用 sched/pokes） | Task 7 |
| `data/contract/scenarios.json` | 新增 `s1-title-start`/`s1-walk`/`s1-jump`/`s1-shoot` | Task 7 |
| `cases/s1-title-start.txt`/`s1-walk.txt`/`s1-jump.txt`/`s1-shoot.txt` | 阶段 1 输入文件 | Task 7 |
| `tools/tests/test_contract_inputs.py` / `test_contract_run.py` | `--kernel` 与 s1 输入测试 | Task 7 |
| `crates/game-shell/game-shell-pc/Cargo.toml` | 增 `game-rules-nes`/`game-render`/`game-render-nes`/`game-data` 依赖 | Task 7 |
| `crates/game-shell/game-shell-pc/src/modern.rs` | 新内核路径：输入调度、契约观测适配、截图回调 | Task 7、9 |
| `crates/game-shell/game-shell-pc/src/main.rs` | 解析 `--kernel`/`--contract-shots`，接新内核循环 | Task 7、9 |
| `crates/game-shell/game-shell-pc/src/lib.rs` | 导出 `modern` | Task 7 |
| `crates/game-render-nes/src/present.rs` | 保真 `Renderer` 实现（Scene→256×240 RGB） | Task 9 |
| `docs/findings/stage1-vertical-slice.md` | 阶段 1 读数、截图 sha256、复核记录 | Task 8、9、10 |
| `docs/design/legacy-retirement-ledger.md` | 阶段 1 退役项/替代项更新 | Task 10 |
| `docs/design/modern-rewrite-development-plan.md` | WP1.1–1.5 进度勾选 | Task 10 |

---

### Task 1: `architecture-boundary` 门禁与依赖方向修正（WP1.1，单独 gate commit）

**Files (Task 1):**
- Create: `gates/architecture_boundary.py`
- Modify: `gates/cli.py`（`DEP_KNOWN_PACKAGES`/`DEP_FORBIDDEN`、`_cargo_manifest_edges`、门禁函数与 `GATES` 注册）
- Modify: `gates/README.md`
- Create: `data/status/architecture_boundary_legacy_baseline.json`
- Create: `data/status/architecture_boundary_allowlist.json`
- Modify: `crates/game-domain/src/world.rs`（`0xFFFF`→`u16::MAX`）
- Test: `tools/tests/test_architecture_boundary.py`

**Interfaces (Task 1):**
- `gates/architecture_boundary.py` 提供：
  ```python
  STRICT_DIRS = ("crates/game-domain/src", "crates/game-rules-nes/src", "crates/game-render/src")
  LEGACY_DIRS = ("crates/game-platform/src", "crates/game-shell", "crates/game-data/src")
  BANNED_IDENTIFIERS = ("read_ram", "write_ram", "read_wram", "write_wram", "memmap", "ram_map",
                        "oam", "ppu", "vram", "wram", "nmi", "bank", "zero_page", "zeropage",
                        "NesImage", "NesStorage", "NesMapped", "Manager", "apu", "pulse",
                        "triangle", "noise", "duty_cycle", "length_counter")
  ADDRESS_RANGES = ((0x0000, 0x07FF), (0x2000, 0x2007), (0x4000, 0x4017), (0x6000, 0xFFFF))
  def evaluate_architecture_boundary(root: Path = ROOT) -> dict:
      # {"gate": "architecture-boundary", "state": "PASS"|"FAIL", "problems": [...], "hits": {...}}
  def write_baseline(root: Path = ROOT) -> Path  # CLI `--write-baseline` 生成 2026-12-16 快照
  ```
  禁用标识符按「代码 token 内子串、大小写不敏感」匹配（注释与字符串字面量不参与）；十六进制字面量按整数落区间即命中（`0x1_0002` 不命中）；`STRICT_DIRS` 任何未在白名单的命中 ⇒ FAIL；`LEGACY_DIRS` 对 `(path, kind, value)` 计数超过基线 ⇒ FAIL，新条目 ⇒ FAIL，减少/消失仅告警；允许 `--write-baseline` 只在显式命令下运行。
- 基线 JSON：`{"schema":"architecture-boundary-legacy-baseline-v1","snapshot":"2026-12-16","entries":[{"path":"...","kind":"identifier"|"hex","value":"...","count":N}]}`；白名单 JSON：`{"schema":"architecture-boundary-allowlist-v1","entries":[{"path":"...","kind":"...","value":"...","reason":"...","evidence":"..."}]}`。
- `gates/cli.py`：`DEP_KNOWN_PACKAGES` 增 `game-rules-nes`、`game-render`；`DEP_FORBIDDEN` 增 `game-rules-nes`（禁 `game-core`/`game-platform`/`game-render`/`game-render-nes`/`game-shell-pc`/`game-oracle`/`game-tools`/`pack-tool`/`game-leaf`；允许 `game-domain` 与 `game-data`）；`game-render` 禁除 `game-domain` 外全部本仓 crate；`game-domain` 禁列表补 `game-rules-nes`/`game-render`；`game-render-nes` 禁列表删除 `game-data`（与宪章 §3.2 对齐）；`_cargo_manifest_edges` 识别 `[dependencies.<name>]`/`[dev-dependencies.<name>]`/`[build-dependencies.<name>]` 子表（修正漏读 `crates/game-render-nes/Cargo.toml`）；新增 `gate_architecture_boundary()` 并注册到 `GATES`（`check` 阻断门）。
- `gates/README.md` 增 `### architecture-boundary` 节（判据、基线/白名单、扫描面、豁免；引用宪章 §3.4）并更新 `dependency-direction` 节（新 crate 与子表修复）。

**Steps (Task 1):**
- [x] Step 1: `python3 gates/cli.py status` 记录基线（当前 PASS=25/FAIL=0/SKIP=3/TOLERATED=1）。
- [x] Step 2: 先写 `tools/tests/test_architecture_boundary.py`（至少 6 测）：
  - `test_scan_ignores_comments_and_strings_but_hits_code_identifiers`（注释/字符串内的 `ppu`/`vram` 不命中；代码中 `let vram = 1;` 命中）；
  - `test_hex_address_ranges`（`0x0400`/`0x6000`/`0xFFFF` 命中；`0x1_0002`/`0x10000`/十进制 1024 不命中）；
  - `test_strict_dir_hit_fails`（临时根 `crates/game-rules-nes/src/lib.rs` 命中 → FAIL；空 → PASS）；
  - `test_legacy_baseline_count_must_not_increase`（基线 1 次；文件 2 次 → FAIL；1 次 → PASS；新路径命中 → FAIL；白名单条目豁免）；
  - `test_cargo_subtable_dependency_edge_is_read`（临时 `Cargo.toml` 用 `[dependencies.game-data] path=...`，`gates.cli._cargo_manifest_edges` 返回该依赖；`[dependencies.game-core]` 在 `game-rules-nes` 下被 `evaluate_dependency_direction` 判违规；`game-render-nes` 依赖 `game-data` 不违规）；
  - `test_baseline_and_allowlist_schema`（必需字段/类型）。
- [x] Step 3: 实现 `gates/architecture_boundary.py`（注释/字符串分词器、命中扫描、基线/白名单加载与比较、`evaluate_architecture_boundary`、`write_baseline`、`python3 gates/architecture_boundary.py --write-baseline` CLI）。
- [x] Step 4: 更新 `gates/cli.py`（依赖表、子表解析、门禁注册）与 `gates/README.md`；把 `crates/game-domain/src/world.rs` 的 `0xFFFF`/`u16::MAX` 改为 `u16::MAX`（`clamp_add` 与测试期望不变）。
- [x] Step 5: 生成基线 `python3 gates/architecture_boundary.py --write-baseline`，写入 `data/status/architecture_boundary_legacy_baseline.json`（2026-12-16 快照）；白名单初始 `{"schema":"architecture-boundary-allowlist-v1","entries":[]}`；检查基线不含 `STRICT_DIRS` 条目且覆盖 `LEGACY_DIRS` 当前命中。
- [x] Step 6: 跑 `python3 -m pytest tools/tests/test_architecture_boundary.py -q`、`python3 gates/cli.py report-only --gate dependency-direction --json`（或 `check` 的 dependency-direction 行）、`python3 gates/cli.py check`（新门 PASS、无新增失败、无静默跳过；记录新 PASS 计数与耗时）、`cargo test -p game-domain`。
- [x] Step 7: 派独立 verifier `v-wp1-gate` 复核 Task 1（只读 + 变异抽验：注释内命中不误报、新 crate 命中必红、基线计数+1 必红、子表可读、`dependency-direction` 违规必红）；verdict=pass 才继续。
- [x] Step 8: **单独 commit**（不得混功能代码）：`gate(arch): 新增 architecture-boundary 门禁并更新阶段 1 依赖方向`；正文写证据（passed 测试、基线快照日期、依赖表变更）+ `Evidence:`/`Confidence:`。

---

### Task 2: 新 crate 骨架与领域/呈现值类型（WP1.1）

**Files (Task 2):**
- Create: `crates/game-domain/src/{input,mode,player,event,room}.rs`; Modify `crates/game-domain/src/lib.rs`
- Create: `crates/game-render/Cargo.toml`, `crates/game-render/src/lib.rs`
- Create: `crates/game-rules-nes/Cargo.toml`, `crates/game-rules-nes/src/lib.rs`
- Modify: `Cargo.toml`（members 增 `crates/game-rules-nes`、`crates/game-render`）
- Modify: `data/status/layer-ledger.json`（登记 game-rules-nes、game-render）

**Interfaces (Task 2):**
- `game-domain`：
  ```rust
  pub struct Buttons { pub left: bool, pub right: bool, pub up: bool, pub down: bool,
                       pub jump: bool, pub shoot: bool, pub start: bool, pub select: bool }
  impl Buttons { pub const fn none() -> Self }
  pub struct InputFrame { pub held: Buttons }
  pub enum Mode { Title, Game, Ending }
  pub enum PlayerAction { Standing, Running, Jumping }
  pub enum Facing { Left, Right }
  pub struct Position { pub x: i32, pub y: i32 }
  pub struct Health { pub energy: u16 }
  pub enum GameEvent { GameModeChanged { mode: Mode }, PlayerJumped, PlayerShot }
  pub struct TileRef { pub tile: u16, pub palette: u8 }
  pub struct RoomCell { pub tile: TileRef, pub passable: bool }
  pub struct RoomLayout { pub columns: u16, pub rows: u16, pub cells: Vec<RoomCell> }
  impl RoomLayout {
      pub fn cell(&self, column: u16, row: u16) -> Option<&RoomCell>;
      pub fn is_passable(&self, column: u16, row: u16) -> bool;
  }
  ```
- `game-render`（只依赖 `game-domain`）：
  ```rust
  pub struct Rgb { pub r: u8, pub g: u8, pub b: u8 }
  pub struct TileGrid { pub columns: u16, pub rows: u16, pub cells: Vec<game_domain::TileRef> }
  pub struct Sprite { pub x: i32, pub y: i32, pub tile: u16, pub palette: u8,
                      pub flip_horizontal: bool, pub flip_vertical: bool, pub priority: bool }
  pub struct Scene { pub background: TileGrid, pub sprites: Vec<Sprite>,
                     pub palette_background: [[Rgb; 4]; 4],
                     pub palette_sprite: [[Rgb; 4]; 4], pub backdrop: Rgb }
  pub struct Frame { pub width: u32, pub height: u32, pub rgb: Vec<u8> }
  pub trait Renderer { fn render(&self, scene: &Scene) -> Frame; }
  ```
- `game-rules-nes`：`Cargo.toml` 依赖 `game-domain`、`game-data`（path）；`src/lib.rs` 当前仅文档与模块占位（后续 Task 增 `content`/`flow`/`player`/`sim`）。
- 层登记：`game-rules-nes` 层 `game`、`game-render` 层 `domain`（`proof` 指向 `docs/spec/modern-kernel-foundation.md`、`admission` 用现有 `tools/scenarios` 与 `shots_fceux/gen1/matrix.json`）。

**Steps (Task 2):**
- [x] Step 1: 先写 `game-domain` 与 `game-render` 的 `#[cfg(test)]` 单元测试（结构体字段/`Buttons::none`、`RoomLayout::cell` 边界与 `is_passable`、`TileGrid`/`Scene`/`Frame` 构造、`Renderer` 可被测试桩实现——确认 trait 不引后端类型）。
- [x] Step 2: 写 `game-domain` 五个新模块与 `lib.rs` 导出；写 `game-render` crate；写 `game-rules-nes` 骨架与 root `Cargo.toml` members。
- [x] Step 3: 更新 `data/status/layer-ledger.json`（两条新层条目）。
- [x] Step 4: 跑 `cargo test -p game-domain -p game-render -p game-rules-nes`、`python3 gates/cli.py check`（architecture-boundary 应 PASS：新 crate 零命中；dependency-direction 应 PASS：新 crate 仅允许依赖）、`python3 gates/cli.py report-only --gate layer-ledger`（应 PASS/或记录）。
- [x] Step 5: 派 `v-wp11` 独立复核 WP1.1（Task 1 gate + Task 2 骨架/边界方向）：确认无 NES 概念、依赖方向符合宪章、边界门禁新 crate 零命中且 legacy 基线只减不增、门禁单独 commit、任务测试真实；verdict=pass 才继续。
- [x] Step 6: 提交 `feat(domain): 阶段 1 领域值对象与中立呈现骨架`（`Evidence`/`Confidence`）；提交后进入 WP1.2。

---

### Task 3: `game-rules-nes` 房间内容加载器

**Files (Task 3):**
- Create: `crates/game-rules-nes/src/content.rs`; Modify `crates/game-rules-nes/src/lib.rs`（`pub mod content;`）

**Interfaces (Task 3):**
```rust
pub const START_AREA: u8 = 0;
pub const START_ROOM: u8 = 9;
pub const TILE_COLUMNS: u16 = 32;
pub const TILE_ROWS: u16 = 30;
pub fn load_room_layout(area: u8, room: u8) -> Option<RoomLayout>;
pub fn load_start_room_layout() -> Option<RoomLayout>;
```
- 转换语义：`game_data::assets::room_streams(area)?[room]` → 首字节房间调色板（`base_attr`）；`game_data::parse_room(stream)` 得 `RoomDef{base_attr,objects,tail}`；初始 32×30 网格按旧 `InitTables`：tile 全 255（可走），每格调色板组 = 房间调色板低 2 位（`base_attr & 3`）；对每个 `RoomObject{pos,struct_idx,attr}`：结构行取 `game_data::assets::structures(area)?[struct_idx]` 并按结构流格式逐行读取（行头低 4 位元 tile 数 0→16、高 4 位列偏移×2；直接按行头解析，不调用 `parse_structure`——后者按整字节行长解析，无法表达高 4 位列偏移）；每个元 tile 索引取 `metatile_defs(area)[idx]` → `parse_metatile` → `MetatileDef{lr,ll,ur,ul}` 按 `TILE_POS`（左上 `(0,0)`、右上 `(1,0)`、左下 `(0,1)`、右下 `(1,1)`）落到 32×30 网格；`pos` 高 4 位 = 行单位（×2 行）、低 4 位 = 列单位（×2 列）；调色板组按旧 `UpdateAttrib`：`attr == room_palette` 时不写属性表（保留该格已有调色板组），仅 `attr != room_palette` 时把该结构覆盖格调色板组写为 `attr & 3`（每元 tile 内所有 tile 同组）；`passable = tile >= 160`（`tile < 160` 为阻挡；原版 halftile 阈值 0xA0=160；见规格 §3/§5 与旧 `collision_point_samus`/`tile_blocks_non_projectile`）；越界结构索引跳过、结构流截断/元 tile 越界/网格越界按原版忽略（不 panic，测试覆盖）。
- 不调用旧 `game-core`、不写 RAM、不保留 nametable 镜像。

**Steps (Task 3):**
- [x] Step 1: 先写失败测试（`#[cfg(test)]`）：
  - `load_start_room_layout` 存在且 `columns=32, rows=30, cells.len()=960`；
  - 与 oracle 第一房间几何钉：站在 `(128,176)` 时脚底下一格 `(128,192)` 所在 tile 为阻挡（`is_passable(col,row)=false`），而玩家周围空位 `(128,160)` 可走；起始房地板行=24；
  - `passable` 与内容 tile 对应：构造/读取一个可走瓦 tile≥160 为 true、固实 tile<160 为 false（用真实房间数据找到两类格子断言一致性，可扫全网格验证规则）；
  - 元 tile 落位：取一个小型合成 metatile 列表或直接断言 `TILE_COLUMNS*TILE_ROWS` 与 `structures/metatile_defs` 尺寸一致；`load_room_layout(0, 0xFF)` 返回 `None`。
  - 调色板/属性语义：直接断言 `tile_passable(159)=false`、`tile_passable(160)=true`；合成结构覆盖验证 `attr == room_palette` 时保持覆盖前调色板组（tile 仍更新）、`attr != room_palette` 时写入 `attr & 3`（含 >3 的 attr 掩码）；越界结构索引跳过且后续对象继续；截断元 tile 流/整块列越界不 panic、不写越界格；房 9 全网格调色板与旧核心 `room9_attrib_table` 输出 64 B 属性表逐格一致。
  - 测试前若 `!game_data::assets::ensure_ready()` 直接 `panic!`/显式失败（不得静默 return）。
- [x] Step 2: 实现 `content.rs`（解析函数错误路径返回 `None`；不 panic）。
- [x] Step 3: 跑 `cargo test -p game-rules-nes`；跑 `python3 gates/cli.py check`（边界门禁不得出现新命中）。
- [x] Step 4: 派 `v-wp13-content` 独立复核 Task 3（内容转换与测试真实性；只读+变异抽验）；verdict=pass 才继续。
- [x] Step 5: 提交 `feat(sim): 从内容数据生成语义房间格（RoomLayout）`。

---

### Task 4: 标题 / 开始语义状态机（WP1.2）

**Files (Task 4):**
- Create: `crates/game-rules-nes/src/flow.rs`; Modify `crates/game-rules-nes/src/lib.rs`（`pub mod flow;`）

**Interfaces (Task 4):**
```rust
pub enum TitlePhase { PowerOn, IntroInit, IntroBackground, IntroFadeDelay, IntroFade, TitleReady, StartTransition, StartMenu }
pub enum FlowOutcome { None, StartGame }
pub struct TitleFlow { phase: TitlePhase, ticks_left: u32, started: bool }
impl TitleFlow {
    pub fn new() -> Self;
    pub fn phase(&self) -> TitlePhase;
    pub fn tick(&mut self, held: &Buttons, prev_held: &Buttons) -> FlowOutcome;
}
```
- 相位时长与转移（规格 §4.2）：`PowerOn` 7、`IntroInit` 7、`IntroBackground` 3、`IntroFadeDelay` 2、`IntroFade` 207、`TitleReady` 等待、`StartTransition` 2、`StartMenu` 等待；
  - 标题期（`IntroInit`..`TitleReady`，即原版 `TitleRoutine < 0x15` 且非 `PowerOn`）任意 tick 的 `Start` 按下沿 → **同一 tick** 进入 `StartTransition`（重置 2 tick 倒计时）；`PowerOn`（255/未就绪态）不响应 START；
  - `StartTransition` 2 tick 后 → `StartMenu`；
  - `StartMenu` 中 `Start` 按下沿 → 返回 `FlowOutcome::StartGame`（由 `Sim` 在**下一 tick** 切换模式，保证 oracle `game_mode_changed@351`：press 350 沿 → 351 事件）；
  - 按下沿 `held.start && !prev_held.start`。
- 单元测试（用 case-001 输入：start 沿 310、350）钉：
  - tick 1..7 `PowerOn`；8..14 `IntroInit`；15..17 `IntroBackground`；18..19 `IntroFadeDelay`；20..226 `IntroFade`；227..309 `TitleReady`；310..311 `StartTransition`；312..350 `StartMenu`；
  - tick 310 返回 `None`，tick 350 返回 `StartGame`；
  - 标题期 `IntroInit..TitleReady` 任意阶段（如 tick 20）按 START 沿 → **同一 tick** 进入 `StartTransition`（2 tick 后 `StartMenu`）；`PowerOn`（tick 2）按 START 被忽略；
  - 不按 START：tick > 400 仍 `TitleReady`（无超时）；
  - `StartMenu` 只有按下沿触发一次（持续按住不重复 `StartGame`）。

**Steps (Task 4):**
- [x] Step 1: 先写上述测试。
- [x] Step 2: 实现 `flow.rs`；`TitleFlow::new()` 从 `PowerOn` 开始。
- [x] Step 3: `cargo test -p game-rules-nes`；`python3 gates/cli.py check`。
- [x] Step 4: 派 `v-wp12-flow` 独立复核 Task 4（相位/快捷门时序与测试真实性）；verdict=pass 才继续。
- [x] Step 5: 提交 `feat(sim): 标题/开始语义状态机（开机→标题→开始竖切）`。

---

### Task 5: 玩家移动 / 跳跃 / 射击语义与静态碰撞（WP1.3）

**Files (Task 5):**
- Create: `crates/game-rules-nes/src/player.rs`; Modify `crates/game-rules-nes/src/lib.rs`（`pub mod player;`）

**Interfaces (Task 5):**
```rust
pub struct Player {
    pub action: PlayerAction,
    pub facing: Facing,
    pub position: Position,
    pub health: Health,
    velocity_x: Fixed,   // Q8.8 (i16.8)
    velocity_y: Fixed,
    accel_x: i8,         // 右 +48 / 左 -48（Q8.8/256）或 0
    accel_y: i8,         // 24 / 0（8-bit 重力/256）
    subpixel_x: u8,
    subpixel_y: u8,
    jump_displacement: u8,
    on_ground: bool,
    physics_active: bool,
}
pub enum PlayerEvent { Jumped, Shot }
impl Player {
    pub fn new_ready() -> Self; // (128,176), energy 300, Standing
    pub fn tick(&mut self, held: &Buttons, prev_held: &Buttons, layout: &RoomLayout) -> Vec<PlayerEvent>;
    pub fn is_ready(&self) -> bool;
}
```
- 物理数值（规格 §4.3，证据 `docs/spec/samus-movement.md` + `crates/game-core/src/samus/integrators.rs` + `handler.rs`）：
  - Q8.8 定点；水平加速度 `±48/256`（具名常量 `RUN_ACCEL`）；地面最大速度源 24（限幅 `384/256 = 1.5` px/tick），空中/跑跳最大速度源 18（`288/256 = 1.125` px/tick）；`int_x` 语义与旧 `int_x` 一致（含负向取负、16 位无符号比较限幅、`subpixel += speed_f` 进位、`disp = speed_i + carry`）。
  - 垂直：初速 `-4.0`（-1024/256）；重力 `24/256`（高跳 18/256 不在范围）；`int_y`（+accel、正钳 5/负钳 -6、subpix 进位）；落地/地面 `accel_y=0`；并实现旧 `vert_accelerate` 前处理：`accel_y==0` 时若下方碰撞点未受阻则置 `accel_y=26/256`，受阻保持 0（`physics.rs:130-152`）；与 oracle 轨迹对齐：press 900 a（Standing+Jump 沿）事件 tick 900 y 仍 176、901 y=172、920 y=147、960 y=177；`s1-walk` 首个输入后 f805 起 x/y 开始位移。
  - `jump_displacement` 是**逐像素垂直位移计数**：向上每像素 +1、向下每像素 −1（u8 环绕）；`set_samus_jump` 时清 0，落地**不清零**（`physics.rs:1341/1359/1362`）；变高跳条件 = `speed_y < 0 && jump_displacement >= 32 && 本 tick 未按住 jump`（非“松开沿”，`handler.rs:1373-1379`）；满足时清垂直速度整/小数、保留重力加速度。
  - 状态：`Standing`（持方向→Running 并设 accel；无方向保持静止/清速度）、`Running`（同/反向加速；无方向→Standing 并清速度）、`Jumping`（Standing+Jump 沿**同一 tick** 切 Jumping 并发 `PlayerEvent::Jumped`，但初速/`jump_displacement=0`/重力在 tick 末尾 `set_samus_jump` 写入，所以事件 tick 无垂直位移；下一 tick 起位移）；Running+Jump 沿保持 Running 不产生 Jumped 事件；落地判据 `accel_y==0`：Jumping→Standing，跑跳→Running（有方向）/Standing；`shoot` 按下沿（B）→每 tick 至多 `PlayerEvent::Shot` 一次，按住不重复；物理每 tick 的 `lava_and_move_check` 语义（仅 status<7）也适用于 Standing/Running；就绪初态为 `physics_active=false`（原版 Begin）：就绪首帧（f362）无输入不改变位置，首个非 START/SELECT 操控输入清该标志并按 tick 顺序执行（清零速度/加速度→置态→`set_samus_data` 物理→JumpEngine 末尾 `set_samus_jump`）。
  - 碰撞：半宽 4、半高 15（位置为中心，脚底 y+15）；**8px 对齐门**：垂直向下查撞点 `(y+ry)&7==0`、向上 `(y-ry-8)&7==0`、水平右 `(x+rx)&7==0`、水平左 `(x-rx)&7==0`（未对齐该像素不做碰撞查询，`physics.rs:62-68/1728/1686`）；查撞点落入 32×30 网格 `passable`（阻挡 tile<160）；逐像素移动、受阻贴住边界/落地清垂直速度与 `accel_y=0`；仅静态网格、无滚动/敌人/伤害。
  - 玩家只在 `Player::new_ready()` 后 tick；`Sim` 负责在就绪后 440 tick 开场控制锁内屏蔽输入（f362..f801）。
- 测试：
  - 合成 32×30 房间（地板 row 24 以下为空/可走、地板 row 24 固实/不可走）：`new_ready()` 位置 (128,176) 稳定站立（`physics_active=false` 时连续 10 tick 无输入 y 不变；激活后先下落 1px 到 y=177 后稳定不穿地，与 s1-shoot f953 y=177 一致）；另测 8px 对齐门（`(y+ry)&7 != 0` 的像素不做碰撞查询；对齐像素遇阻挡才停下）；
  - 向右按住且已激活时的轨迹与 oracle `s1-walk` 一致：第 3 tick 首像素位移（f805=129,177）、f810=134,177；连续输入到 850 时 x=194（无滚动接口；oracle 191 的 3 px 差来自旧核心滚动/载房窗 `defer_if_load_consumed` 吞掉 x 递增——oracle f817 x=143 停、f819 x=145 停，`physics.rs:1725-1750`，阶段 1 明确不滚动）；
  - 左/右减速、转向：反向输入后速度反转、无输入回 Standing；
  - 跳跃：Standing+Jump 沿 → 事件 tick 900 y=176、下一 tick 901 y=172、920 y=147、960 y=177；变高跳（按住 vs 中途未按住）高度差（条件含 `jump_displacement>=32` 且**本 tick 未按住**）；跑跳不产生 `Jumped`；落地回 Standing/Running；`jump_displacement` 落地不清零；
  - 射击：`press 950 b` → 事件 tick 950、y=176；之后物理继续（953 y=177、960 y=177）；持续按住不重复（`prev_held` 门）；不实现弹体飞行/muzzle 动画；
  - 天花板/地板阻挡：y 不穿过阻挡瓦；
  - 不触滚动（测试中无滚动接口；x 保持 < 143 的窗口或可达 143 但不触发任何相机逻辑）。
- **注意**：若 oracle/旧核心与规格 §4.3 数值有出入，先在此任务用 A 级证据（旧 integrators 测试 + oracle 帧位置）钉死；若规格须更正，先提交 spec 更正（带证据）再改代码，不私自改。

**Steps (Task 5):**
- [x] Step 1: 写上述失败测试（合成房间 + probe 轨迹常量）。
- [x] Step 2: 实现 `player.rs`（Q8.8 定点/积分器语义、碰撞、事件沿）。
- [x] Step 3: `cargo test -p game-rules-nes`；`python3 gates/cli.py check`；`cargo test --workspace`（基线更新如需）。
- [x] Step 4: 派 `v-wp13-player` 独立复核 Task 5（物理/碰撞/测试真实性，优先查 oracle 序列与 8px 门）；verdict=pass 才继续。
- [x] Step 5: 提交 `feat(sim): 第一房间玩家移动/跳跃/射击语义与静态碰撞`。

---

### Task 6: `Sim` 组合与契约适配层（WP1.2/1.3）

**Files (Task 6):**
- Create: `crates/game-rules-nes/src/sim.rs`; Modify `crates/game-rules-nes/src/lib.rs`（`pub mod sim;`）

**Interfaces (Task 6):**
```rust
pub struct Sim {
    mode: Mode,
    flow: TitleFlow,
    player: Option<Player>,
    layout: RoomLayout,
    pending_mode_switch: bool,
    entering_remaining: u32,
    intro_lock_remaining: u32,
    prev_held: Buttons,
    tick_count: u32,
}
impl Sim {
    pub fn new() -> Option<Self>; // 加载起始房间内容；内容缺失返回 None
    pub fn tick(&mut self, input: &InputFrame) -> Vec<GameEvent>;
    pub fn mode(&self) -> Mode;
    pub fn player(&self) -> Option<&Player>;
    pub fn room_layout(&self) -> &RoomLayout;
    pub fn title_phase(&self) -> TitlePhase;
    pub fn tick_count(&self) -> u32;
}
```
- tick 语义（与 oracle case-001 对齐）：
  - 每 tick（按 oracle 精确对齐，状态在 tick 末尾供契约投影）：
    ① 若 `pending_mode_switch`（上 tick `StartMenu` START 沿）→ `mode=Game`、发 `GameEvent::GameModeChanged{Game}`、`player=None`、`entering_remaining=10`，本 tick **跳过 ②–③（不递减），仍执行 ④**；
    ② 否则若 `mode==Title` → `flow.tick(held,&prev_held)`；返回 `StartGame` → 置 `pending_mode_switch=true`；
    ③ 若 `mode==Game`：
       a. `if entering_remaining > 0` → `entering_remaining -= 1`（tick 352..361 共递减 10 次，到现在 `entering_remaining=0`，**本 tick 不创建玩家**）；
       b. `else if player.is_none()` → `player = Some(Player::new_ready())`；`intro_lock_remaining = 440`（**仅 tick 362 触发**，此后 player 非 None；即 tick 361 结束时仍 `player=None`）；
       c. `if player.is_some() && intro_lock_remaining > 0` → `intro_lock_remaining -= 1`，**不 tick 玩家、忽略输入**（覆盖 tick 362..801：tick 362 由 440 减 439，tick 801 由 1 减 0）；
       d. `else if player.is_some()` → `player.tick(held,&prev_held,&layout)` 并把 `PlayerEvent` 映射成 `GameEvent`（tick 802 起响应输入；`hold 800-810 right` 下 f804 仍 (128,176)、f805=(129,177)）；
    ④ `prev_held = held`；`tick_count += 1`。
  - 事件顺序按规格 §4.5：`GameModeChanged` 在切换 tick 发出；`PlayerJumped`/`PlayerShot` 在对应 tick 发出；同一 tick 多事件按 `[GameModeChanged, PlayerJumped, PlayerShot]` 固定顺序。
  - 就绪前 `player=None`：契约适配层在 player 缺失时投影 `player.health=0`、`position_x=0`、`position_y=0`；就绪后 `health.energy=300` → 契约 `player.health=768`（两字节 BCD 值由能量按 BCD 编码计算，不写十六进制字面量）、`position_x=128`、`position_y=176`；`flow.mode`：`Mode::Title`→`title`、`Game`→`game`；`Mode::Ending` 不在阶段 1。
- 单元测试（用 `game-data` 真实起始房间；`ensure_ready()` 失败直接 panic/明确失败）：
  - 以 case-001 输入（press 310 start、press 350 start）驱动 400 tick：事件仅在 tick 351 `GameModeChanged{Game}`；tick 350 mode=Title；tick 361 仍 `player.is_none()`（契约投影 health=0、pos=(0,0)）；tick 362 `player.is_some()` 且 `health=300`、`pos=128,176`；tick 100/300/350/362/400 状态符合规格；
  - 开场控制锁：press 310/350 序列下 tick 362 player Some（health=300/pos 128,176），tick 362..801 忽略输入（hold 800 right 不改 pos；f804 仍 (128,176)），f802 起响应输入（s1-walk f805=(129,177)、f810=(134,177)、f900=(134,177)）；press 900 a 的输入在 960 tick 内产生 `PlayerJumped`@900；press 950 b 产生 `PlayerShot`@950；无输入时 `TitleReady` 等待；
  - 事件顺序测试：同一 tick 模拟 `GameModeChanged`+`PlayerJumped` 的顺序（可按内部 helper/直接构造事件列表验证固定顺序）；
  - 确定性：同一输入序列跑两遍事件/状态完全相同（无时间/随机）。

**Steps (Task 6):**
- [x] Step 1: 写上述测试。
- [x] Step 2: 实现 `sim.rs`（注意就绪 tick 与 oracle 的 351/362 对齐；`GameEntering` 10 tick 的定义见上）。
- [x] Step 3: `cargo test -p game-rules-nes`；`python3 gates/cli.py check`。
- [x] Step 4: 派 `v-wp12-sim` 独立复核 Task 6（Sim tick 顺序/就绪锁/事件顺序与测试真实性）；verdict=pass 才继续。
- [x] Step 5: 提交 `feat(sim): Sim 组合（标题→开始→第一房间）与事件顺序`。

---

### Task 7: `--kernel modern` 外壳路径 + 契约 `--kernel` 透传 + `s1-*` 场景（WP1.2/1.3 接入）

**Files (Task 7):**
- Modify: `crates/game-shell/game-shell-pc/Cargo.toml`（加 `game-rules-nes`/`game-render`/`game-render-nes`/`game-data` 路径依赖）
- Create: `crates/game-shell/game-shell-pc/src/modern.rs`
- Modify: `crates/game-shell/game-shell-pc/src/{main.rs,lib.rs}`
- Modify: `tools/contract/{run.py,inputs.py}`
- Modify: `data/contract/scenarios.json`; Create `cases/s1-title-start.txt`、`s1-walk.txt`、`s1-jump.txt`、`s1-shoot.txt`
- Test: `tools/tests/test_contract_inputs.py`、`tools/tests/test_contract_run.py`

**Interfaces (Task 7):**
- `game-shell-pc` CLI 增 `--kernel <legacy|modern>`（缺省 `legacy`；非法值报错退 2）；`--kernel modern` 时：
  - 用 `script::parse_tas_sched`/`--script` 的既有输入调度（`press`/`hold`/`tap` 等）驱动 `Sim`：每帧取 `PadState.bits`，在 shell 适配层映射为 `InputFrame { held: Buttons }`（位映射与契约 BUTTON_BITS 一致：right bit0、left bit1、down bit2、up bit3、start bit4、select bit5、shoot=bit6、jump=bit7；新代码不得出现禁用地址字面量/标识符）；
  - 支持 `--contract-observe/--contract-out/--contract-mapping-version/--contract-build/--contract-scenarios`：读 `ScenarioSpec`（复用 `contract.rs` 的 JSON 解析/`load_scenario`/`local_frame`/`file_sha256`），每 tick 后用 `Sim` 状态投影为契约 `state`/`events`（`flow.mode`：title/game；`player.health`：两字节 BCD（语义能量 300→契约 raw 768，0→0；编码由适配函数计算）；`player.position_x`/`position_y`：位置像素，player 缺失时 0；`game_mode_changed{data:{"mode":"game"}}`、`player_jumped{data:{"player_status":2}}`、`player_shot{data:{}}`）；写 header（emitter.kind=impl、tool=`game-shell-pc`、build 来自 `--contract-build`）、规范 JSONL、mapping_version、input sha256、frames、alignment（沿用 scenario `oracle_alignment.pre_roll_frames`）；
  - `--contract-shots <DIR>`（仅 `--kernel modern` + contract 模式）：在场景 checkpoints 帧把渲染帧写为 `<id>-f<frame>.rgb`（256×240×3 原始字节）；无此参数/无 checkpoints 不写；非契约模式 `--kernel modern` 不写文件（除 `--state-out` 等既有参数外）；
  - `--kernel legacy`（缺省）路径保持阶段 0 行为完全不变（所有既有 `--contract-*` 走旧 `game-core` 观测）。
- `tools/contract/run.py`：`capture-impl` 与 `run` 增 `--kernel`（`legacy|modern`，默认 legacy）与可选 `--contract-shots <DIR>`（仅 `capture-impl`/`run` 透传给 shell；默认不传），`capture_impl_for(...)`/`run_scenario(...)` 增 `kernel: str = "legacy"`、`contract_shots: str | None = None`，argv 加 `--kernel <kernel>` 并在非空时加 `--contract-shots <dir>`（`capture-impl`/`run` 的 CLI 解析器也透传两者）；`tests` 断言 argv 含 `--kernel modern`（monkeypatch capture 捕获）；`inputs.py` 无新函数（复用 write_case_sched）。
- `data/contract/scenarios.json` 新增 4 场景（与规格 §7.1 一致；`input.file` 新文件；`observe_fields`/`observe_events`/`checkpoints` 按规格）：

| id | input.file | start..end | observe_fields | observe_events | checkpoints |
|---|---|---|---|---|---|
| `s1-title-start` | `cases/s1-title-start.txt` | 1..400 | flow.mode, player.position_x, player.position_y | game_mode_changed | 100,300,350,362,400 |
| `s1-walk` | `cases/s1-walk.txt` | 1..900 | flow.mode, player.health, player.position_x, player.position_y | game_mode_changed | 362,400,800,810,900 |
| `s1-jump` | `cases/s1-jump.txt` | 1..960 | flow.mode, player.position_x, player.position_y | game_mode_changed, player_jumped | 362,400,900,901,920,960 |
| `s1-shoot` | `cases/s1-shoot.txt` | 1..960 | flow.mode, player.position_x, player.position_y, player.health | game_mode_changed, player_shot | 362,400,950,960 |

  - 场景 JSON 必须含 `title`/`purpose`/`tier`/`profile` 等必填键（满足 `tools/contract/schema.py` 校验），`tolerance_ids=[]`、`oracle_alignment` 缺省；
  - 输入文件（DSL，name/frames/snapshot none）：`s1-title-start.txt`：press 310 start、press 350 start；`s1-walk.txt`：同上 + hold 800-810 right（窗口设计使 x 最大 134，不触横滚阈值 143）；`s1-jump.txt`：同上 + press 900 a；`s1-shoot.txt`：同上 + press 950 b。oracle 期望读数以规格 §7.1 为准（`s1-walk` f805=129,177、f810=134,177、f900=134,177；`s1-jump` 事件 900/y901=172/y920=147/y960=177；`s1-shoot` 事件 950/y953=177/y960=177）；若 oracle 实测与规格不符，先按证据更正规格再落代码（不猜）。

**Steps (Task 7):**
- [x] Step 1: 写测试 `tools/tests/test_contract_inputs.py` 增：`s1-*` 场景输入生成的 sched 含预期 `joy` 行（press/hold 正确）、`run.py check` 接受 4 场景、manifest 场景列表覆盖新 id；`test_contract_run.py` 增 `capture_impl_for(..., kernel="modern")` 的 argv 断言（含 `--kernel modern`）与 `run` 透传测试。
- [x] Step 2: 实现 `modern.rs` 与 `main.rs`/`lib.rs` 接线；`--kernel` 参数解析与 `--kernel legacy` 缺省测试（现有契约测试保持）；实现契约观测适配（用 `contract::ScenarioSpec`/JSON 发射；或复用 contract 的 emitter 辅助）。
- [x] Step 3: 写 4 个 `cases/s1-*.txt`，改 `data/contract/scenarios.json`；跑 `python3 tools/contract/run.py check`、`python3 -m pytest tools/tests/test_contract_*.py -q`（全绿）、`cargo build --release -p game-shell-pc`、`python3 gates/cli.py check`。
- [x] Step 4: 手工/CLI 采集验证：`for id in s1-title-start s1-walk s1-jump s1-shoot; do python3 tools/contract/run.py capture-oracle "$id"; done`（oracle 侧）与 `for id in ...; do python3 tools/contract/run.py capture-impl "$id" --kernel modern; done`，检查 impl 流结构经 `schema.validate_stream` 合法；确认无 `world.room`/`room_entered` 观测；`run.py run s1-title-start --kernel modern --runs 1` 记录首读数（可能 diverge，留 Task 8 对齐）。
- [x] Step 5: 派 `v-wp12` 复核 WP1.2（标题/开始语义+契约场景）可行性（可先复核到 Task 7 的标题部分，待 Task 8 T2 全绿后复核 WP1.2 出口）；verdict=pass 才继续。（`v-wp12-modern` 已复核 Task 7 接入，verdict=pass；WP1.2/WP1.3 出口在 Task 8 复核）
- [x] Step 6: 提交 `feat(shell): --kernel modern 新内核路径与契约 s1-* 场景`（含 Evidence/Confidence）。

---

### Task 8: 契约 T2 全绿（s1-* `--kernel modern --runs 3`）与 WP1.2/WP1.3 收口

**Files (Task 8):**
- Modify: `crates/game-rules-nes/src/{flow,player,sim}.rs`（按 contract 差异修正实现）；实际仅按 Step 5 对新代码 rustfmt：`crates/game-rules-nes/src/{content,flow,player,sim}.rs`、`crates/game-domain/src/{input,room}.rs`、`crates/game-render/src/lib.rs`、`crates/game-shell/game-shell-pc/src/modern.rs`（工具链自动格式化，无行为变化）
- Modify: `docs/spec/modern-kernel-foundation.md`（仅当 oracle/旧实现证伪规格数值时，先提交带证据更正）
- Create: `docs/findings/stage1-vertical-slice.md`（阶段 1 读数、场景结果、复核记录）

**Steps (Task 8):**
- [x] Step 1: 重采 oracle：`for id in s1-title-start s1-walk s1-jump s1-shoot; do python3 tools/contract/run.py capture-oracle "$id"; done`（产物 `analysis/contract/<id>/oracle.jsonl`，不入库）；用 `schema.validate_stream` 校验。
- [x] Step 2: `python3 tools/contract/run.py run s1-title-start --kernel modern --runs 3`；解析 report 的首分歧（若 diverge），按证据定位在 `flow.rs`/`sim.rs`（不应改比较器或场景来掩盖）；逐场景修到 `status=pass/result=match`；再逐个跑 `s1-walk`、`s1-jump`、`s1-shoot` 同样 3 次。
- [x] Step 3: 复跑 `run.py run <id> --kernel legacy --runs 1` 核对旧内核读数不变；`python3 tools/contract/run.py check`；`run.py selftest`；`pytest tools/tests/test_contract_*.py -q`。
- [x] Step 4: 更新 `docs/findings/stage1-vertical-slice.md`：4 场景 `run --kernel modern --runs 3` 结果、首分歧修正记录（如果有）、每场景流的 sha256、oracle/impl 帧数；勾选本计划 Task 1–8 进度（WP1.2/WP1.3）。
- [x] Step 5: `cargo test --workspace`（若测试数变化，`baseline update --metric rust_test_count --value N --reason "..."` 并在提交写理由）；`gates/cli.py check`（无新增失败/静默跳过）；`cargo fmt --check`（仅新 crate/新代码，旧代码不格式化）。
- [x] Step 6: 派 `v-wp12`/`v-wp13` 独立复核 WP1.2（开机/标题/开始）与 WP1.3（第一房间移动/跳跃/射击 + T2 全绿）：verdict=pass 才视 WP 完成；复核记录入库 finding。
- [x] Step 7: 提交（`feat(sim): 阶段 1 竖切 T2 全绿（s1-* 四场景 match）` + 文档）。

---

### Task 9: 中性场景 → 保真呈现后端（WP1.4）

**Files (Task 9):**
- Create: `crates/game-render-nes/src/present.rs`（`NesRenderer` 实现 `game_render::Renderer`；`brinstar_room_palette()` 调色板解码）
- Modify: `crates/game-render-nes/src/lib.rs`（导出模块；`Cargo.toml` 增 `game-render` 依赖）
- Modify: `crates/game-render/src/lib.rs`（`pub use game_domain::TileRef` 供后端测试/调用）
- Modify: `crates/game-domain/src/room.rs`、`crates/game-rules-nes/src/content.rs`（`RoomLayout` 增 `palette` 字段承载 `base_attr & 3`）
- Modify: `crates/game-shell/game-shell-pc/src/{modern.rs,main.rs,contract.rs}`（`ScenarioSpec.checkpoints` 解析、`build_scene`、`--contract-shots` 输出）
- Modify: `crates/game-rules-nes/src/player.rs`（测试字面量补 `palette`）
- Modify: `docs/findings/stage1-vertical-slice.md`（截图 sha256 诊断）

**Interfaces (Task 9):**
- `game-render-nes`:
  ```rust
  pub struct NesRenderer { /* 私有：CHR 数据、背景/精灵调色板 */ }
  impl NesRenderer { pub fn new() -> Option<Self>; } // 资产未就绪返回 None；成功则只读装载图形（gfx_info/gfx_block/gfx_data）
  impl game_render::Renderer for NesRenderer {
      fn render(&self, scene: &game_render::Scene) -> game_render::Frame;
  }
  ```
  - 从 `Scene.background` 32×30 的 `TileRef{tile,palette}`、`Scene.palette_background`/`palette_sprite`/`backdrop`、`Scene.sprites`（x/y/tile/palette/flip/priority）生成 256×240 RGB 帧；瓦片图形取 `game-data::assets` 的图形数据（`gfx_info`/`gfx_block`/`gfx_data`，CHR tile id 对应）；可复用 `game-render-nes::render` 的光栅化算法（`render_frame_bg`/`render_frame`/`bg_lookup`/`nt_offset_with`/`NES_PALETTE`），但不得依赖 `game-core` 或写旧核心 RAM；精灵渲染至少支持无翻转的水平/垂直翻转与优先级（阶段 1 玩家精灵可用简单两 tile 占位或真实 Samus 图块；视觉诊断只需确定性输出，不要求与 oracle 像素相等）。
- shell 侧 `build_scene(sim: &Sim) -> Scene`：背景由 `sim.room_layout()` 的 `RoomLayout` 转 `TileGrid`（每格 `TileRef`，palette 组按内容）；`palette_background`/`palette_sprite` 由 `game-data::assets::palette_stream(1, 0)`（Brinstar 区域 bank1 首项；bank0 为标题 19 项、bank1–5 为区域 28 项，`assets.rs::PALETTE_ENTRIES`）+ `game-data::parse_vram_struct` 解码 32 B（`$3F00-$3F1F` 背景 16 B + 精灵 16 B）再经 `game-data::render::render_data::NES_PALETTE` 解析（4 组 × 4 色）；标题阶段可输出空白/语义场景（规格 §6.1：不要求逐像素复刻标题动画）；`sprites` 至少一个玩家占位（位置来自 `Player.position`，tile 取 Samus 图形首 tile 或占位；不得引入 OAM 结构，只产出语义 `Sprite`）。
- `--contract-shots <DIR>`：契约模式下 checkpoints 帧写 `<id>-f<frame>.rgb`（256×240×3 raw bytes）；不传则不写；目录不入库；finding 记录每个文件 sha256 与尺寸。

**Steps (Task 9):**
- [x] Step 1: 写 `game-render-nes` 的 `#[cfg(test)]`：小场景（单色背景+一个 tile）渲染为 256×240 RGB、长度正确、确定性（两次渲染相同）；调色板索引到颜色映射正确（用 `NES_PALETTE` 公开表断言某像素值）；非零 sprite 区域按位置绘制/翻转可选；不依赖旧 `game-core`。
- [x] Step 2: 实现 `present.rs`/`NesRenderer`（只读 game-data 图形数据；构造固定为 `NesRenderer::new() -> Option<Self>`，资产未就绪返回 None、shell 报错退 2；不用 env）。
- [x] Step 3: shell 侧 `build_scene` + `--contract-shots`（仅 `--kernel modern` + `--contract-observe` + `--contract-out`）；对 s1 场景跑 `run.py run s1-title-start --kernel modern --contract-shots <DIR>` 生成检查点截图（可 `--runs 1`）；记录 4 场景检查点帧的 sha256 与文件 byte 数到 `docs/findings/stage1-vertical-slice.md`；同输入两次截图 sha256 相同。
- [x] Step 4: 跑 `python3 gates/cli.py l4`（记录与阶段 0 相同 PASS 读数；不回退）；`gates/cli.py check`；`cargo test --workspace`；`run.py check`/`pytest`；`python3 gates/cli.py all` 如实记录既存失败项。
- [x] Step 5: 派 `v-wp14` 独立复核 WP1.4（Scene 纯度、无旧核心依赖/无 NES 结构进 game-rules-nes、`--kernel legacy`/无参数不写文件、截图 sha 可复算、L4 不回退）；verdict=pass 才继续。
- [x] Step 6: 提交 `feat(present): 阶段 1 中性场景保真光栅化与检查点截图诊断`。

---

### Task 10: 阶段 1 收口（WP1.5）与出口独立复核

**Files (Task 10):**
- Modify: `docs/design/legacy-retirement-ledger.md`（登记本切片替代项：S1 玩家/武器仅子集，S2 未动，S5 标题子集；后续切片引用）
- Modify: `docs/design/modern-rewrite-development-plan.md`（WP1.1–WP1.5 进度/出口读数）
- Modify: `docs/spec/modern-kernel-foundation.md`（状态从待评审→通过；补充实测/复核锚）
- Modify: `docs/findings/stage1-vertical-slice.md`（出口验收读数、各 WP verifier verdict、缺口）

**Steps (Task 10):**
- [x] Step 1: 更新退役账本与开发规划的阶段 1 进度：登记已替代：
  - 标题/开始语义（旧 `title` 子集）、第一房间玩家移动/跳跃/射击（旧 `samus handler/physics` 子集）、中性场景/保真呈现（旧 `present_nes` 子集）；
  - 明确未替代项（滚动/敌人/伤害/音频/密码/Continue/结局/弹体飞行）留待后续切片。
- [x] Step 2: 运行出口门禁并记录读数：`python3 gates/cli.py check`（全部 PASS/FAIL/SKIP 显式）；`python3 gates/cli.py l4`；`python3 gates/cli.py all`（如实记录既存失败，不掩盖）；`cargo test --workspace`；`python3 tools/contract/run.py check`、`selftest`、`pytest tools/tests/test_contract_*.py`；4 个 s1 场景 `run --kernel modern --runs 3` 均 match；`--kernel legacy` 既有 12 场景读数不变。
- [x] Step 3: 写 finding 的入口验收节 + 各 WP 复核 verdict 记录（各 WP verifier 身份/范围/结论），更新 spec 状态行（未提交，供复核）。
- [x] Step 4: 派 `v-stage1-exit` 独立 verifier（证伪立场）按规格 §8 出口 6 条逐条复核（4 s1 T2 全绿、两门禁 PASS/新 crate 零命中/基线不增、旧核心/门禁/L4 smoke 不回退、截图诊断 sha、WP 复核记录真实、退役账本/规划更新）；要求 verdict=pass，且核对其结论与仓库证据一致。
- [x] Step 5: 若出口复核 fail → 修并重派；pass 后提交 `docs(stage1): 阶段 1 竖切收口与出口记录`，并向用户汇报阶段 1 完成读数与遗留项（不得把未实现的阶段 1 非范围项写为完成）。

---

## 阶段 1 出口验收（对应规格 §8）

（规格 §8 的 3 条收口门禁由 Task 10 Step 2 执行：`check`/`l4`/`all` + workspace 测试 + 契约测试；下表第 2–7 条对应规格 §8 的 6 条出口 1–6；第 1 条为规格状态前置。）

1. `docs/spec/modern-kernel-foundation.md` 已定稿/通过（含复核记录锚）。
2. 依赖与边界：`architecture-boundary` / `dependency-direction` PASS，新 crate 零命中、存量基线不增（基线只减不增）；门禁单独 commit 且 `check` 无新增失败/静默 SKIP。
3. 契约：4 个 `s1-*` 场景 `run.py run <id> --kernel modern --runs 3` 全 `match`；`--kernel legacy` 不回归。
4. 旧核心/旧门禁/L4 smoke 不回退：`gates/cli.py check`、`l4` 结果与阶段 0 出口一致（L4 PASS 21/151/0 等）；`gates/cli.py all` 的既存失败项只如实记录。
5. 呈现：新路径检查点截图 256×240、sha256 确定性记录；旧 L4 smoke 不回退；缺省路径不写文件。
6. 复核：每个 WP（WP1.1–WP1.5）与阶段 1 出口的独立 verifier verdict=pass 已记录，复核者非实施方。
7. 退役账本/开发规划更新；遗留缺口（非范围项）显式登记。
