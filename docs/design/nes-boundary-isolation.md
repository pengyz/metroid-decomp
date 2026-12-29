# NES 硬件抽象隔离（现状与 P1 边界）

本文件回答三个问题：现在哪些东西在 `legacy-core` 里、哪些已经搬到 `game-render-nes`、
下一批（ppu/oam/vram/gfx/enemy_sprite）为什么**不能**按「搬过去 + re-export」直接做。
结论均可在本仓 grep/构建复算，不含未来愿景。

## 1. 现状（HEAD 实测）

| 位置 | 内容 | 依赖方向 |
|---|---|---|
| `game-render-nes` | 仅 `oam_shadow.rs`：OAM 页 `$0200-$02FF` 的类型真源（64 槽×4 B） | **零依赖**（叶 crate） |
| `legacy-core` | `present_nes/{ppu,oam,vram,gfx,enemy_sprite,render}.rs` + `oam_shadow.rs` 适配层、`render::{snapshot,presenter}` 端口 | 依赖 `game-render-nes`（仅为 `oam_shadow` 类型）、`game-leaf`、`game-data` |

外部调用面：`crate::render::{ppu,oam,vram,gfx,enemy_sprite}` 的门面再导出在
`crates/legacy-core/src/render/mod.rs:10-11`；逻辑侧引用约 **65 处**（oam 29、gfx 19、
enemy_sprite 10、vram 7，`grep -rn "crate::render::<mod>" crates/legacy-core/src`）。

## 2. P1：呈现层搬迁边界

### 2.1 已落地

- `OamShadow` 的**纯值类型**在 `game-render-nes`（无逻辑侧依赖，可被方向门单独卡住）；
  `NesMapped` 投影、`Manager` 取页入口留在 `legacy-core/src/present_nes/oam_shadow.rs`
  （trait 内在方法只能在逻辑侧定义）。

### 2.2 端口（#382 第①步，零行为变化）

- `Snapshot`（`render/snapshot.rs`）：一帧的**不可变语义快照**，字段来源逐条注明，
  不含 NES 地址/寄存器/页名。
- `Presenter`（`render/presenter.rs`）：逻辑侧唯一依赖的呈现 trait；默认实现包装现有
  `render::render_frame`，输出逐字节不变。本步不参与判定、shell 未改。

### 2.3 待搬五模块的阻断点（#418 实测）

五个模块**全部反向引用逻辑侧**：

| 模块 | 行数 | 反向依赖（示例） |
|---|---:|---|
| `ppu.rs` | 316 | `state::RenderState`、`render::nt_offset_with` |
| `oam.rs` | 647 | `frame::Manager`、`samus::physics/state`、`ram_map` |
| `vram.rs` | 129 | `state::Manager`、`frame::boot::io::PPU_CTRL` |
| `gfx.rs` | 286 | `state::Manager`、`ram_map`、`frame::boot::{mmc1_serial_write,io}` |
| `enemy_sprite.rs` | 207 | `enemy::prep`、`frame::Manager`、`ram_map` |

因此「把这五个文件搬进 `game-render-nes`，再让 `legacy-core` re-export」会形成
**Cargo 双向依赖**：`legacy-core → game-render-nes`（re-export 需要）且
`game-render-nes → legacy-core`（`use legacy_core::…` 需要），不可编译。

反向也不行：这些函数由**逻辑侧调用**（`crate::render::oam/…` 65 处），
若 `game-render-nes` 依赖 `legacy-core` 而 `legacy-core` 删门面，逻辑侧无法 import 上层 crate。

## 3. 可执行的搬迁路径（需先选一条）

- **甲**：先按 §2.2 端口把「逻辑→呈现」的调用点改成 `Presenter`/`Snapshot`，
  再把五模块整体搬入 `game-render-nes`（该 crate 只依赖端口所需数据，不依赖 `legacy-core`）。
- **乙**：只搬**无逻辑侧依赖**的纯函数/常量（如 `vram` 的寄存器写序 helper、`ppu` 的调色板常量），
  Manager 耦合部分留 `legacy-core`；旧路径由 `legacy-core` re-export。
- **丙**：允许破坏兼容——`game-render-nes` 依赖 `legacy-core`、`legacy-core` 删门面、
  逻辑侧 65 处调用改为经新 trait；超出「行为零变搬迁」范围。

在选定之前，本卡不搬文件：按字面搬只会得到无法编译的树（证据见 #418 thread seq3）。

## 4. 判据（搬迁时统一用）

- 行为零变：`tools/parity.py guard` rc=0、`l4_diff_run run-all` 172/22/150/0、
  `cargo test --workspace` 不降、`gates/cli.py check` PASS25/0/3/1。
- 方向：`dependency-direction` violations 不增；`legacy-core` 不再出现
  `pub mod ppu/oam/vram/gfx/enemy_sprite`（只在甲达成后成立）。
- 引用不悬空：本文件即 §2/§2.2 引用的实体。

## 5. 本轮（#418 乙批）实际搬迁范围

按 PMO #418 seq5 裁定「只搬无逻辑侧依赖的纯函数」，本轮搬入 `game-render-nes`：

| 新位置 | 内容 | 消费方 |
|---|---|---|
| `game-render-nes/src/vram.rs` | VRAMStruct 记录纯解析（`for_each_record`/`VramRecord`/`VramData`）、`name_table_base`、`NAME_TABLE_CLEAR_LEN` | `legacy-core/src/present_nes/vram.rs` 的写面消费 |
| `game-render-nes/src/ppu.rs` | `NES_PALETTE` re-export（真源 game-data）、`classify`/`palette_index`/`ppuaddr_compose` | `legacy-core/src/present_nes/ppu.rs` 的 `RenderState` 实现 |

留在 `legacy-core`（反向依赖 Manager/ram_map/samus/enemy，按裁定归 #416 端口卡）：

- `vram.rs` 的 `vram_struct_write`/`clear_name_table_ppu`（寄存器写面，仍由 Manager 驱动）；
- `ppu.rs` 的 `RenderState` 四个写方法（地址锁存/分域写状态）；
- `gfx.rs`/`oam.rs`/`enemy_sprite.rs`/`render.rs` 全部（Manager 与逻辑侧数据耦合）。

行为零变证据（本轮实测）：`cargo test --workspace` 1414 passed（基线 1411）；
`tools/parity.py tas` 首分歧仍 f467 `$0405` 5B；`tools/parity.py l4` 172/22/150/0；
`gates/cli.py check` PASS25/FAIL0/SKIP3/TOLERATED1。
