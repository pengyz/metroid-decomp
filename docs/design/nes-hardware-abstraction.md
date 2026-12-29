# NES 硬件抽象隔离：Guardic 对照与本仓迁移方案

> 本卡只做方案（#416）。`crates/` 零改动；执行按步骤另开实现卡。
> 参考仓：`/home/peng/workspace/GuardicGaidenRemake/`（下述行号均为该仓当前树）。

## 1. Guardic 的真实分层（逐 crate）

| crate | 职责（`lib.rs`/`Cargo.toml` 证据） | 依赖方向 |
|---|---|---|
| `contract` | 「逆向契约常量（只含数据与纯函数，来源=ROM 表 + docs/reveng）」，`Cargo.toml` 无依赖 | 最底层 |
| `domain` | 「域契约层：子系统 trait + 按键/相位/事件类型（无实现、无 I/O）」；头注释铁律 1「不认识 nametable / OAM / 调色板地址 / bank / 分辨率」（`crates/domain/src/lib.rs:4`），铁律 3「状态对宿主不透明」（`:6`），依赖 `contract` | domain → contract |
| `subsystem/*` | 各子系统状态机（stg/password/boot/adventure/menu），只暴露输入集合与输出事件 | → domain/contract |
| `game` | 「纯逻辑核心（无 I/O、确定性；60Hz tick）」，依赖 ui/contract/domain/subsystem/present | game → 下层 |
| `present` | 「L3 呈现描述：一页精灵的中性表述（不含硬件存储/传输细节）」；`Layer`/`SpriteInstance`（`crates/present/src/lib.rs:9,18`），`order`=车道内槽序（`:5-7`），依赖 domain/game-data | present → domain |
| `game-platform` | 「平台 trait 缝」；**真正的 NES 硬件面落点**：`ppu.rs`/`loopy.rs`/`slots.rs`/`backend_pc.rs`/`visual.rs`，依赖 contract/present/assets | platform → present/contract |
| `pc-shell` | 宿主：窗口、资产、输入、把 present 描述映射成 platform 的硬件类型（`crates/pc-shell/src/render_state.rs:698` `game_platform::ppu::Sprite { y, tile, attr, x }`） | shell → game/platform |
| `verify` | 验证仪器（tas-compare/update-compare），零第三方依赖 | 独立 |

### 1.1 逐 crate 证据表（`Cargo.toml` 原文 + `lib.rs` 首行 + public 面）

| crate | `[dependencies]`（原文，节选） | `lib.rs` 首 1–2 行 | public 面（对外类型/trait 一句） |
|---|---|---|---|
| `contract` | **无**（`Cargo.toml` 的 `[dependencies]` 段为空） | `//! 逆向契约层：只放**有 ROM 出处**的常量与纯函数。` | `SlotRange`、`slot_of(lane, order)` 等纯函数（`contract/src/lib.rs`） |
| `domain` | `contract = { path = "../contract" }` | `//! 域契约层：只放**接口与类型**，不放实现、不放 ROM 事实。` | `pub mod {motion,boot,adventure,menu,password,present,stg,view}`、`PresentFrame`（re-export） |
| `subsystem/*`（统计 `stg`/`password`/`boot`/`adventure`/`menu` 五个） | 均 `domain = { path = "../../domain" }`；`adventure` 另加 `stg = { path = "../stg" }` | 各子系统状态机（如 `stg` 的 `lib.rs` 头注释即 dungeon/stage 语义） | 各 crate 只暴露 `pub mod`/状态机入口与输入输出事件类型 |
| `game` | `ui`、`contract`、`domain`、`stg`、`password`、`boot`、`adventure`、`menu`、`present`（全部 path 依赖） | `//! legacy-core —— 纯逻辑核心（AGENTS.md §2 红线：无 I/O、无平台依赖；` / `//! 确定性 = 虚拟时钟 Clock + GameRng；逻辑 tick 锁 60Hz）。` | `pub mod stg`、`pub use stg::dungeon` 等（语义模块） |
| `present` | `domain = { path = "../domain" }`、`game-data = { path = "../game-data" }` | `//! L3 呈现描述层：只描述「要画什么、属于哪条车道」，不含页、扫描线或任何 PPU 概念。` | `Layer`、`SpriteInstance`（`present/src/lib.rs:9,18`） |
| `game-platform` | `flate2 = "1"`、`contract`、`present`（+ `assets`，见 Cargo.toml） | `//! game-platform —— 平台 trait 缝（Stage A 扩展缝占位，AGENTS.md §2/D2）。` | `pub mod {slots,loopy,ppu,renderer,backend_pc,visual,…}`；硬件类型 `ppu::Sprite`、`compose` |
| `pc-shell` | `game`、`game-platform`、`game-oracle`、`assets`、`assetgen`、`minifb`、`serde_json` 等 | `//! pc-shell 通用库：宿主/渲染/对拍引擎。` | 宿主入口 `set_attrib_pixels`/`attrib_pixels`、`pub mod dump_util` 等；窗口/输入在 bin |
| `verify` | **无**（零第三方依赖） | `//! TAS 原生 ↔ 重放比对的可复用实现（零第三方依赖）。` | `pub mod updates`、`Row`、`parse_native`（对拍仪器） |

> 证据取法：上表每格直接抄自 `/home/peng/workspace/GuardicGaidenRemake/crates/<crate>/Cargo.toml` 与 `src/lib.rs`（2026-12-07 当前树）。

## 2. Guardic 的硬件抽象切法（3 个真实例子）

1. **硬件类型单点**：`crates/game-platform/src/ppu.rs:51` `pub struct Sprite { y, tile, attr, x }`（OAM 条目 4B 布局），`compose()`（`:156`）产出 `ComposedFrame` —— PPU/OAM/扫描线语义只在 platform 层出现。
2. **语义描述不带硬件**：`crates/present/src/lib.rs:18` `SpriteInstance { layer, order, x, y, tile, attr… }`；文档明写「不含页、扫描线或任何 PPU 概念」（`:1`）。逻辑侧只产出这个结构。
3. **宿主做边界翻译**：`crates/pc-shell/src/render_state.rs:698` 把描述映射为 `game_platform::ppu::Sprite`；`:808-813` 调 `compose_attrib` 得到像素帧。翻译只发生在 shell，不回流到 game。

一句话：**硬件概念收敛在 `game-platform`，逻辑层只认识 `present` 的中性描述，`domain` 用注释与依赖门禁禁止硬件词。**

## 3. 对照本仓（`metroid-decomp`）

现状口径：`crates/legacy-core/src` 共 **143 个 `.rs`**（统计命令：`find crates/legacy-core/src -name '*.rs' | wc -l`）；硬件面集中在 `frame/memory.rs`、`state.rs::RenderState`、`present_nes/{ppu,vram,oam_shadow,render}.rs`、`frame/nmi.rs`。

本仓已有方向：
- `crates/game-render-nes/`（无逻辑依赖的呈现基座：`oam_shadow.rs`、`ppu.rs`、`vram.rs`，见 `crates/game-render-nes/src/lib.rs:1-7`）；
- `render/snapshot.rs:153` `Snapshot`（一帧不可变语义快照）与 `render/presenter.rs:31` `Presenter` trait、`:39` `SnapshotPresenter`；
- `game-data`（资产）、`game-platform`（APU/输入设备缝）、`game-oracle`（验证）。

仍是硬件细节泄漏的落点（逐条）：

| 泄漏点 | 证据 | 问题 |
|---|---|---|
| 寄存器面裸字节写 | `crates/legacy-core/src/frame/memory.rs:15-40` `write_io` 按 `0x2000/0x2001/0x2005/0x2006/0x2007` 分支，直接改 `self.render` | PPU 寄存器语义在**逻辑 crate** |
| 渲染态全裸 | `crates/legacy-core/src/state.rs:223-246` `RenderState { chr, nametable, ppuaddr, latch_hi, palette[32], ppuctrl, scroll_x/y, … }` | `$2000-$3FFF` 地址空间与锁存器是逻辑层公共结构 |
| OAM 影子页字节 | `crates/legacy-core/src/present_nes/oam_shadow.rs:8-20` 适配 `OamShadow` 整页投影到 `$0200-$02FF` | 页布局/`NesMapped` 投影与逻辑侧同文件 |
| 渲染函数吃硬件态 | `crates/legacy-core/src/present_nes/render.rs:194,244` `render_frame_bg/render_frame(rs: &RenderState, …)` | 呈现实现与硬件态强耦合 |
| NMI/APU 直接驱动 | `crates/legacy-core/src/frame/nmi.rs` 每帧调 `sound_engine`/`render` 写面 | 时序语义与硬件事件混杂 |

## 4. 迁移方案（6 步，每步可独立验收、可回滚）

统一判据（每步都跑）：`tools/parity.py tas`（首分歧仍 f467 `$0405` 5B）、`tools/parity.py l4`（172/22/150/0）、`cargo test --workspace`（≥1411，显式 `METROID_PACK=assets/metroid.pack`）、`gates/cli.py check`（PASS25/0/3/1）、`dependency-direction` violations=0。

| 步 | 动作 | 改前判据 → 改后判据 |
|---|---|---|
| S1 | 新建 `game-render-nes::ppu_state`：`PpuState { ppuaddr, latch_hi, chr, nametable, palette, ctrl, mask, scroll }` + 只读访问器；`legacy-core` `RenderState` 改为持有它（保留 re-export/字段读） | 上面四门全绿；`state.rs` 只剩 `RenderState(PpuState)` 与语义字段 |
| S2 | `game-render-nes::bus::decode(addr, v) -> RegWrite` 纯解码；`write_io` 只分派，不解释位 | 同一 L2 trace 字节相等；`frame/memory.rs` 不出现 `0x2000..0x2007` 字面量 |
| S3 | `OamShadow` 整页写/取视图搬 `game-render-nes::oam_page`，core 只留 `NesMapped` 适配 | parity l4 不变；`present_nes/oam_shadow.rs` < 40 行 |
| S4 | 定义 `game-render-nes::FrameInputs`（语义输入：调色板字节、页、滚动）并由 `Snapshot` 构造；`render_frame*` 搬 `game-render-nes::render` | parity l4 不变；core 不再导入 `RenderState` 到 render 调用点 |
| S5 | 逻辑侧只经 `Presenter` trait 出帧（已有 `render/presenter.rs:31`），删除 core 内直接调 `render_*` 的路径；加 grep 门禁（core 禁 `render_frame` 直调） | check 新门 PASS；`parity tas/l4` 不变；回滚=恢复调用点 |
| S6 | NMI/APU 事件收口为 `ApuSink`/`FrameEvent` 注入（`sound/regs.rs::AudioSink` 已存在），`frame/nmi.rs` 只派发事件 | `parity tas` 不变；`semantic-purity` 既有 6 项不增加 |

回滚点：每步一个 commit；S1/S2 可单独 revert 不影响行为；S4/S5 若 parity 任一格变化立即 revert（Stage A 逐像素优先）。

## 5. 不照搬 Guardic 的部分（风险）

1. **不新增 `domain` 契约 crate**：本仓已有 `game-leaf`（零依赖）+ 既有 `present_nes` 门面；再插一层会凭空多一跳依赖，违反「能复用不重造」。
2. **不做一次性大重构**：`Memory` 地址归一（`ram() & 0x7FF`）被 L2/L3 契约与 `memmap` 分区依赖引用，整体搬动会打穿逐帧对拍；只按 S1–S6 增量收口。
3. **不改 `iter_gates`/帧相位/`Snapshot` 字段语义**：这些是 `parity_guard` 与 boot 相位判定锚，任何搬迁必须保持逐帧字节相等。
4. **不把 `render.rs` 一次搬走**：它依赖 `RenderState` 与调色板 LUT 顺序，按 S4 先搬纯输入面再搬实现。
5. **不为了「层数对齐」牺牲对拍口径**：Guardic 的 `present`/`platform` 分工可借鉴，但本仓验收锚是 Stage A 逐像素 + TAS 首分歧，优先级高于结构对称。

## 6. 边界

本卡只写本文档；`crates/` 零改动；`check` 需 PASS25/0/3/1。
