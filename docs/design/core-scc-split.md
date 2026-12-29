# legacy-core 13 模块循环 SCC：消环方案与切分顺序

> 任务：#469（`tsk_01M9CZME72K2WW5HG88VJ4`）。只读方案；`crates/` 零改动。
> 统计树：`5e481302`（`git rev-parse --short HEAD`）。`legacy-core` 总量 144 文件 / 62,307 行；SCC 内 136 文件 / 61,293 行。
> 可复跑：`python3 analysis/arch-audit/scc_edges.py --json /tmp/scc.json`（本卡新增，只读；只读 `crates/legacy-core/src`）。
> 复用 `gates/cli.py` 的模块口径与 `crate::` import 正则，但**去掉 `//` 行注释**后再统计；这解释本文件 83 条代码边与 gate `core-shape` 96 条模块边的差：文档/注释里对 `crate::` 的引用不产生真实依赖。gate 的 `module_scc=1` 与成员清单不变。

## 0. 结论速览

1. `core-shape` 的循环 SCC 是 **13 个模块 / 83 条代码边 / 136 文件 / 61,293 行**；不是“一个圈”，而是以 `frame`、`state`、`memmap`、`present_nes` 为四个枢纽的多环网络。
2. 三条单案实测都只能把 SCC 从 13 降到 12：`memmap` 出边 7 条、`present_nes` 出边 8 条、`frame` 出边 8 条，各砍掉一个枢纽，但剩余 12 模块仍互达。
3. 因此本方案把“消环”定义为**分阶段减少 SCC 成员，最终为 0**，而不是一张卡一次改完：A（内存面契约）→ B（present 平台边界）→ C（帧时钟/编排）三步先把 SCC 降到 **10**；后续 D（子系统事件端口）、E（状态快照只读）两批才可能到 0。**单张实现卡不应承诺 module_scc=0**。
4. 推荐先做 A：它是纯搬运 + trait 归属调整，风险最低，且能把 `memmap` 从 SCC 中移出；B、C 分别会触碰 L4 渲染判据与 boot FC 相位（#451），必须独立成卡并单独回滚。
5. 独立测试要按**新 crate** 说：A 后 `game-memmap` 可独立跑 **29** 个泛型视图测试；B 后 `game-render-nes` 目标 **69** 个（现 3）；C 后 `game-clock` 目标 **69** 个（需 Memory 注入）。现有 `cargo test -p legacy-core module::` 只是测试名过滤，不等于独立编译，不能冒充。

---

## 1. 成员与边（SCC 内）

### 1.1 成员清单

| 模块 | 文件数 | 行数 |
|---|---:|---:|
| `enemy` | 34 | 13960 |
| `frame` | 14 | 8684 |
| `memmap` | 26 | 8978 |
| `pickup` | 3 | 596 |
| `present_nes` | 8 | 2390 |
| `render` | 4 | 435 |
| `samus` | 9 | 7498 |
| `sound` | 5 | 4192 |
| `state` | 1 | 262 |
| `title` | 8 | 4659 |
| `ui` | 3 | 488 |
| `weapon` | 4 | 1749 |
| `world` | 17 | 7402 |

合计：**13 模块 / 136 文件 / 61293 行**。

### 1.2 环内每条边（83 条，机械导出）

> `refs` 是该有向边的代码引用次数（import/路径 token，已去注释）；`kinds` 按 token 分类为 type/function/const/module。示例与每文件行号见 `analysis/arch-audit/scc_edges.json` 的 `examples`。

| 边 | refs | kinds |
|---|---:|---|
| `enemy` → `frame` | 232 | const:6, function:53, module:26, type:147 |
| `enemy` → `memmap` | 7 | module:7 |
| `enemy` → `render` | 5 | module:5 |
| `enemy` → `samus` | 8 | module:8 |
| `enemy` → `sound` | 4 | function:1, module:3 |
| `enemy` → `state` | 1 | type:1 |
| `enemy` → `weapon` | 7 | module:7 |
| `enemy` → `world` | 23 | function:1, module:22 |
| `frame` → `enemy` | 20 | module:20 |
| `frame` → `memmap` | 8 | module:8 |
| `frame` → `render` | 26 | function:1, module:25 |
| `frame` → `samus` | 14 | module:14 |
| `frame` → `sound` | 12 | function:2, module:10 |
| `frame` → `state` | 8 | module:6, type:2 |
| `frame` → `title` | 12 | module:12 |
| `frame` → `ui` | 1 | module:1 |
| `frame` → `weapon` | 1 | module:1 |
| `frame` → `world` | 8 | module:8 |
| `memmap` → `enemy` | 23 | function:1, module:22 |
| `memmap` → `frame` | 4 | module:2, type:2 |
| `memmap` → `render` | 1 | module:1 |
| `memmap` → `samus` | 8 | module:8 |
| `memmap` → `sound` | 1 | module:1 |
| `memmap` → `state` | 6 | module:2, type:4 |
| `memmap` → `world` | 13 | module:13 |
| `pickup` → `enemy` | 2 | module:2 |
| `pickup` → `frame` | 2 | const:1, type:1 |
| `pickup` → `render` | 1 | module:1 |
| `pickup` → `state` | 1 | type:1 |
| `present_nes` → `enemy` | 3 | module:3 |
| `present_nes` → `frame` | 20 | module:9, type:11 |
| `present_nes` → `memmap` | 2 | module:2 |
| `present_nes` → `render` | 7 | const:1, function:4, module:2 |
| `present_nes` → `samus` | 3 | module:3 |
| `present_nes` → `state` | 6 | module:1, type:5 |
| `present_nes` → `world` | 1 | module:1 |
| `render` → `enemy` | 1 | module:1 |
| `render` → `frame` | 2 | module:2 |
| `render` → `present_nes` | 1 | module:1 |
| `render` → `state` | 2 | type:2 |
| `samus` → `enemy` | 4 | module:4 |
| `samus` → `frame` | 34 | const:14, module:12, type:8 |
| `samus` → `memmap` | 13 | module:13 |
| `samus` → `render` | 4 | module:4 |
| `samus` → `sound` | 2 | module:2 |
| `samus` → `state` | 24 | module:2, type:22 |
| `samus` → `title` | 7 | module:7 |
| `samus` → `weapon` | 7 | module:7 |
| `samus` → `world` | 28 | module:28 |
| `sound` → `frame` | 14 | const:1, module:6, type:7 |
| `sound` → `memmap` | 2 | module:2 |
| `sound` → `state` | 4 | module:3, type:1 |
| `state` → `enemy` | 3 | module:3 |
| `state` → `frame` | 1 | module:1 |
| `state` → `memmap` | 5 | module:5 |
| `state` → `render` | 1 | module:1 |
| `state` → `samus` | 4 | module:4 |
| `state` → `sound` | 2 | module:2 |
| `state` → `world` | 4 | module:4 |
| `title` → `frame` | 9 | const:1, module:6, type:2 |
| `title` → `render` | 11 | module:11 |
| `title` → `samus` | 1 | module:1 |
| `title` → `sound` | 1 | module:1 |
| `title` → `state` | 5 | type:5 |
| `title` → `ui` | 4 | module:4 |
| `ui` → `frame` | 4 | module:1, type:3 |
| `ui` → `sound` | 1 | module:1 |
| `weapon` → `enemy` | 9 | module:9 |
| `weapon` → `frame` | 27 | const:3, function:6, module:4, type:14 |
| `weapon` → `render` | 4 | module:4 |
| `weapon` → `samus` | 7 | module:7 |
| `weapon` → `sound` | 1 | module:1 |
| `weapon` → `world` | 7 | module:7 |
| `world` → `enemy` | 16 | module:16 |
| `world` → `frame` | 115 | const:6, function:9, module:37, type:63 |
| `world` → `memmap` | 14 | module:14 |
| `world` → `pickup` | 2 | module:2 |
| `world` → `render` | 9 | module:9 |
| `world` → `samus` | 26 | function:2, module:24 |
| `world` → `sound` | 3 | module:3 |
| `world` → `state` | 7 | module:1, type:6 |
| `world` → `title` | 1 | module:1 |
| `world` → `weapon` | 2 | module:2 |

**枢纽读数**：`enemy→frame` 232、`world→frame` 115、`samus→frame` 34、`weapon→frame` 27、`frame→render` 26、`world→samus` 26、`samus→state` 24。`frame` 被 9 个模块引用，`state`/`memmap` 被跨子系统当类型面引用，是三个主要回边源。

### 1.3 复跑与判据

`python3 analysis/arch-audit/scc_edges.py --json /tmp/scc.json`（应输出 `scc=13 scc_edges=83`）；`python3 gates/cli.py report-only --gate core-shape`（应报 13 模块 SCC）。

> 判据不是“边数变少”，而是 `module_scc` 的成员数下降，且 `dependency-direction` 仍 0 violation、`cargo test --workspace` 与 `l4` 21/151/0 不变。

---

## 2. 三个候选切法

### 候选 A：内存面契约下沉（`memmap` 出边全断）

**断的边（7 条 / 56 refs）**

| 边 | refs | kinds |
|---|---:|---|
| `memmap` → `enemy` | 23 | function:1, module:22 |
| `memmap` → `frame` | 4 | module:2, type:2 |
| `memmap` → `render` | 1 | module:1 |
| `memmap` → `samus` | 8 | module:8 |
| `memmap` → `sound` | 1 | module:1 |
| `memmap` → `state` | 6 | module:2, type:4 |
| `memmap` → `world` | 13 | module:13 |

- **做法**：把 `nesmap::{NesSpan, SpanKey}`、`storage::NesImage`、`observe`、`verify_shim` 与泛型 `NesMapped` trait 收进新的 `game-memmap`（contract 层）；把 26 个 `*_face.rs` 的 typed 视图按 owner 上浮到 `enemy`/`samus`/`sound`/`world`/`frame`/`render`/`state` 各自的 `faces/`。`memmap` 不再 import 任何 domain 模块。
- **窄接口**：`NesSpan { key, addr, len }` + `SpanKey` + `NesMapped::SPANS`；owner 侧只提供 `pub const SPANS`，memmap 只做注册表与字节视图，不知道实体语义。
- **模块下沉/上浮**：`memmap` 下沉到 contract crate；typed faces 上浮到 owner 子系统（它们是“该子系统的视图”，不是全局内存面）。
- **改动量**：26 文件 / 8,978 行搬运，其中泛型 5 文件 / 约 1,500 行、faces 21 文件 / 约 7,400 行；约 60 处 import 重写；无行为改动。
- **风险（中低）**：`span` 的 base/len 与 `$0317-$03FF`、`$6AFB-$6BD3` 的边界证据不能被搬运改错；`nes_map`/`raw-surface` 门禁会检查 typed owner；`memmap` 的 140 个测试中仅 29 个泛型测试可随新 crate 走，111 个 face 测试要随 owner 走。
- **预期 SCC**：13 → **12**（`memmap` 出 SCC；其余 12 仍一环）。
- **独立测试（拆后）**：`cargo test -p game-memmap` 目标 **29**（`nesmap`16 + `storage`5 + `observe`4 + `verify_shim`4）；`cargo test -p legacy-core memmap::` 只剩 face 测试 111。当前 `legacy-core` 总测试 **1263**（模块 1237 + `tests/` 集成 26）。

### 候选 B：present 平台边界（`present_nes` + `render` 出 core）

**断的边（8 条 / 43 refs）**

| 边 | refs | kinds |
|---|---:|---|
| `present_nes` → `enemy` | 3 | module:3 |
| `present_nes` → `frame` | 20 | module:9, type:11 |
| `present_nes` → `memmap` | 2 | module:2 |
| `present_nes` → `render` | 7 | const:1, function:4, module:2 |
| `present_nes` → `samus` | 3 | module:3 |
| `present_nes` → `state` | 6 | module:1, type:5 |
| `present_nes` → `world` | 1 | module:1 |
| `render` → `present_nes` | 1 | module:1 |

- **做法**：在 `game-render-nes` 定义中性 `RenderScene`（层/槽序/精灵实例/调色板选择），`legacy-core` 只产出 `RenderScene`；`present_nes/*` 8 文件与 `render/{snapshot,presenter}.rs` 4 文件整体迁入 `game-render-nes`，core 不再 `pub use present_nes`。
- **窄接口**：`trait SceneSink { fn submit(&mut self, scene: &RenderScene); }`；`RenderScene` 不含 `$2006/$2000/OAMADDR/扫描线` 等 NES 概念。
- **模块下沉/上浮**：`present_nes`/`render` 上浮到 present-nes crate；`state::RenderState` 下沉为 present 私有态，core 只保留中性描述。
- **改动量**：12 文件 / 2,825 行（present_nes 8/2,390 + render 4/435）搬迁；`render::oam::*` 在 core 的 **24 处/11 文件**调用点改为产出描述或 `SceneSink`；L4 参考图必须重跑。
- **风险（中高）**：任何 OAM 槽序/扫描线裁剪变化都会红 L4；`game-render-nes` 现有 4 文件/343 行与 core 内 8 文件/2,390 行重复实现，先合并再搬；`present_nes→state` 的 5 个 type 面要先有 `RenderScene`。
- **预期 SCC**：13 → **11**（`present_nes` 与 `render` 出 SCC；若只断边不迁 crate，仍是12）。
- **独立测试（拆后）**：`cargo test -p game-render-nes` 目标 **69**（迁入 present_nes 62 + render 4 + 现有 3）；在 `RenderScene` 落地前它们仍 import `frame::Manager`，**不能**独立编译，这是本候选必须先做接口再搬的原因。

### 候选 C：帧时钟与编排分离（`frame` 出边全断）

**断的边（8 条 / 94 refs）**

| 边 | refs | kinds |
|---|---:|---|
| `frame` → `enemy` | 20 | module:20 |
| `frame` → `render` | 26 | function:1, module:25 |
| `frame` → `samus` | 14 | module:14 |
| `frame` → `sound` | 12 | function:2, module:10 |
| `frame` → `title` | 12 | module:12 |
| `frame` → `ui` | 1 | module:1 |
| `frame` → `weapon` | 1 | module:1 |
| `frame` → `world` | 8 | module:8 |

- **做法**：`frame::{tick,nmi,lag_phase,cycles}` 抽成 `game-clock`（只拥有 FC/NMI 边沿/迭代闸门/输入锁存）；`frame` 对 `title/samus/world/render/enemy/sound/ui/weapon` 的调用全部上浮到新的 `Game::step`（建议落在 `state` 之外的 `game/` 顶层模块），`frame` 只暴露 `tick()` 与 `TickOutcome`。
- **窄接口**：`trait Clock { fn wait_nmi(&mut self); fn frame_count(&self) -> u8; fn iter_gate(&self) -> IterGate; }`；子系统不拿 `frame::Manager`，只拿 `Clock`/事件。
- **模块下沉/上浮**：`frame` 的时钟部分下沉 `game-clock`；编排逻辑上浮 `Game::step`；`state` 仍是内存快照，不获得调度权。
- **改动量**：14 文件 / 8,684 行；`frame` 出边 94 refs；boot 期 NMI/FC 的 4 个产生点（`engine.rs:223-224`/`:378-379`、`tick.rs:305`/`:339`）与 #451 的 12 帧多计必须逐条保留语义。
- **风险（高）**：TAS 相位与 L4 全依赖 FC/NMI 顺序；`frame/tests.rs` 很多测试直接构造 `Manager`；任何“顺手修 boot FC”都会改变 f467 `$0405` 5B 基线。必须先有 `Clock` 注入与测试替身，再搬调度。
- **预期 SCC**：13 → **12**（`frame` 出边断；节点仍在 SCC 时环仍存在）；与 B 组合后 12 → 11。
- **独立测试（拆后）**：`cargo test -p game-clock` 目标 **69**（`frame::tick`34 + `nmi`20 + `lag_phase`8 + `cycles`7）；剩余 `frame` 编排测试 129 留在 `legacy-core`。当前这些测试全部依赖 `frame::Manager`，拆前不能独立跑。

---

## 3. 推荐顺序与 ≥5 步落地

推荐 **A → B → C → D → E**；前 3 步是本卡的 3 个候选，D/E 是达到 0 的后续实现卡（本卡不执行）。每步独立 commit，任一红门禁只回滚该步。

| 步 | 改动面 | 判据 | 回滚 |
|---|---|---|---|
| 0. 基线 | `analysis/arch-audit/scc_edges.py` + 本文件；`crates/` 零改 | `cargo test --workspace` 全绿；`check` PASS25/0/3/1；`l4` 21/151/0；脚本 `scc=13 scc_edges=83` | 删脚本/文件 |
| 1. A1 泛型 memmap 抽 crate | 新 `crates/game-memmap`；`nesmap/storage/observe/verify_shim`；`legacy-core` 依赖改 crate | `cargo test --workspace` 全绿；`cargo test -p game-memmap`=29；`cargo test -p legacy-core`=1234；`check` PASS25/0/3/1；`l4` 21/151/0 | 删除新 crate，恢复 core 内模块（单 commit revert） |
| 2. A2 faces 上浮 owner | 21 个 `*_face.rs` → owner `faces/`；import/owner 常量 | `cargo test --workspace` 全绿；`legacy-core` 111 face 测试全绿；`module_scc` 降为12；`check` PASS25/0/3/1；`l4` 21/151/0 | 按文件组 revert，faces 不跨 owner 混提 |
| 3. B1 `RenderScene` + present 迁出 | `game-render-nes` 新模块；`legacy-core` 24 处 OAM 调用改描述 | `cargo test --workspace` 全绿；`cargo test -p game-render-nes`=69；`check` PASS25/0/3/1；`l4` 21/151/0 | 恢复 core `present_nes`，删 DTO |
| 4. B2 render 门面迁出 | `render/{snapshot,presenter}.rs`；`state::RenderState` 私有化 | `cargo test --workspace` 全绿；`legacy-core` 1197 测试；`module_scc` 降为11（A 后 12→11）；`check` PASS25/0/3/1；`l4` 21/151/0 | 恢复两个文件与 re-export |
| 5. C 时钟/编排分离 | `game-clock`；`Game::step`；4 个 FC 产生点语义不变 | `cargo test --workspace` 全绿；`cargo test -p game-clock`=69；`cargo test -p legacy-core` 编排129；`tas` f467 `$0405` 5B 不变；`check` PASS25/0/3/1；`l4` 21/151/0 | 恢复 `frame` 调度入口，删 Clock 注入 |
| 6. 验收度量 | 只改脚本/文档 | `cargo test --workspace` 全绿；`module_scc` 预期 **10**（不是0）；`dependency-direction` 0 violation；`check` PASS25/0/3/1；`l4` 21/151/0 | 无代码 |

**为什么预期只到 10**：实测把 `memmap`、`present_nes`、`render` 三个节点移出 core 后，剩余 `enemy/frame/pickup/samus/sound/state/title/ui/weapon/world` 仍互达；再断 `frame` 的 8 条出边也不会消掉 `enemy↔samus↔weapon↔world` 的环。**0 需要 D/E**：

- **D（子系统事件端口，单独 epic）**：把 `enemy`、`samus`、`weapon` 对彼此的直调改为事件/只读世界视图（当前 `enemy` 出边 8 条/287 refs、`samus` 9 条/123 refs、`weapon` 6 条/55 refs）。拆完 `cargo test -p legacy-core enemy::` 312、`samus::`191、`weapon::`31 可分别跑（模块级），但仍非独立 crate。
- **E（状态快照只读）**：`state` 对 7 个模块的 type 面改为只读快照 trait，`cargo test -p legacy-core state::`（当前 0 个测试）需要新增快照契约测试 ≥6。

> 本卡只到第 0 步；1–6 是给实现卡的施工图，不声称已经落地。`crates/` 零改动。

---

## 4. 风险与边界

- **边数口径**：83 是去注释后的代码边；gate 的 96 含注释/文档路径。两者成员一致，但**不能混用**。若 QA 只看 `core-shape` 的 96，应理解 13 条是注释引用。
- **只按模块粒度**：模块内文件循环（`samus/handler.rs` 调 `samus/physics.rs`）不在本图；拆 crate 后仍可能文件级循环，需要 `core-shape` 的文件/模块两级同时看。
- **没有行为等价证明**：本卡是结构方案，不证明拆分后行为不变；每步必须用 TAS/L4 判据，不能只看 `cargo test`。
- **最多估计**：D 的 485 refs 是跨子系统直调的上界；真正改事件端口时，部分 refs 是类型/常量，不需要事件化。不要把这个数当工作量承诺。
- **未做**：没有跑 `cargo test --workspace` 全量（只列测试名与门禁），没有改任何 `crates/`；L4 只在第 3–5 步判据里要求，不在本卡执行。

## 5. 复跑

`python3 analysis/arch-audit/scc_edges.py --json /tmp/scc.json`；`cargo test -p legacy-core -- --list | grep -c ': test$'`（1263）；`python3 gates/cli.py check`（PASS25/0/3/1）。
