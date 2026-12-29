# render 抽壳方案：`present_nes/render.rs` 反向依赖三分类与批次判据

Status: proposal（只读方案，`crates/` 零改动）
Scope: 卡面「`crates/legacy-core/src/render.rs` 755 行」在当前树对应
`crates/legacy-core/src/present_nes/render.rs`（**755 行 / 34,121 B**）。当前树没有
`crates/legacy-core/src/render.rs` 这个文件；`crates/legacy-core/src/render/` 是模块目录
（`mod.rs`/`presenter.rs`/`snapshot.rs`）。`crates/game-render-nes/src/` 下也没有
`render.rs`。本文仍按卡面语义覆盖「render.rs 755 行」= `present_nes/render.rs`，
并把 `render/mod.rs`、`render/presenter.rs`、`render/snapshot.rs` 作为相邻面单列。

## 0. 结论（先看这里）

1. `present_nes/render.rs` **自身没有逻辑副作用**：全部 7 个公开函数只吃
   `RenderState`/切片/调色板，不接收 `Manager`，不调用 `samus/enemy/world` 任何函数。
   它可以直接抽到 `game-render-nes`，前提只是给 `RenderState` 一个只读视图。
2. 反向依赖只有 2 个外部符号：`crate::state::RenderState`（:11）与
   `game_data::render::render_data::NES_PALETTE`（:142）。`:12`
   `use super::{enemy_sprite, gfx, ppu, vram};` 四个名字全文未再使用（只有 :26 注释
   出现 `ppu`），迁移时可删。
3. 抽壳分 3 批：**纯光栅化 → 写面/清屏/载图 → OAM/精灵评估**。前两批可行为零变，
   第三批不应继续拆（见 §4）。
4. `oam`/`enemy_sprite` 的保留理由成立：`anim_draw_object` 调 `update_obj_anim`
   改动画字段，`samus_explode_draw` 切 `Dead2`，`draw_at` 调
   `enemy_complete_death` 改 status/掉落/配额。这些不是绘制，是逻辑副作用；
   继续拆需要 `SpriteEffects` 回调端口，收益小于风险，本阶段留 core。

## 1. 反向依赖清单（机械导出）

### 1.1 直接依赖（`present_nes/render.rs`）

命令：

```bash
rg -n 'crate::|game_data|super::' crates/legacy-core/src/present_nes/render.rs
```

输出：

```text
11:use crate::state::RenderState;
12:use super::{enemy_sprite, gfx, ppu, vram};
142:pub use game_data::render::render_data::NES_PALETTE;
```

| 行 | 符号 | 归属 | 用途 |
|---|---|---|---|
| :11 | `crate::state::RenderState` | legacy-core | 全部公开函数的唯一状态入参（只读或 `&mut`） |
| :12 | `super::{enemy_sprite,gfx,ppu,vram}` | legacy-core | **未使用**；四个名字在全文只出现于本行与 :26 注释，迁移时删 |
| :142 | `game_data::render::render_data::NES_PALETTE` | game-data（contract） | 64 色 RGB 表；不依赖 legacy-core |

### 1.2 `RenderState` 字段面（真正要抽的 read-only 面）

命令：

```bash
for f in scroll_x scroll_y ppuctrl ppumask mirror nametable chr; do
  printf '%-10s ' "$f"
  rg -n "rs\\.$f" crates/legacy-core/src/present_nes/render.rs | cut -d: -f1 | paste -sd,
done
```

输出（只列 `rs.<field>` 的行号，测试行也在内）：

| 字段 | 使用行 | 语义（定义见 `crates/legacy-core/src/state.rs:223-249`） |
|---|---|---|
| `scroll_x` | 149 | PPUSCROLL X，$2005 首写 |
| `scroll_y` | 150 | PPUSCROLL Y，$2005 次写 |
| `ppuctrl` | 156,174,252,696,730 | $2000 影子（bit0-1 名表、bit3 精灵图案、bit4 BG 图案、bit5 精灵尺寸） |
| `ppumask` | 201,248,716,746,750 | $2001 影子（bit3 BG 可见、bit4 精灵可见） |
| `mirror` | 40,157,162 | `MirrorCntrl($FA)` bit3，名表镜像排布 |
| `nametable` | 41,111,119,179,191,220,309,326,327,328,382,404,422,426,428,445,464-468,599,661,663,714,729 | 2KB 名表+属性（`$2000-$27FF` 逻辑视图） |
| `chr` | 180,181,279,280,310,329,386,387,406,407,423,470,554,565,577,588,603,616,664,683,694,695,715,732 | 8KB CHR-RAM 图案表 |

`palette` 字段在本文件**无** `rs.palette` 引用：`render_frame*` 的调色板由调用方作为
`bg_palette`/`sprite_palette` 传入，不读 `RenderState.palette`。

### 1.3 相邻面

| 文件:行 | 符号 | 结论 |
|---|---|---|
| `render/mod.rs:10` | `pub use crate::present_nes::render::*;` | 旧路径兼容 re-export；抽壳后保留 shim |
| `render/mod.rs:11` | `pub use crate::present_nes::{enemy_sprite,gfx,oam,oam_shadow,ppu,vram};` | 与 render.rs 无关；拆 oam 时一并处理 |
| `render/presenter.rs:10-12` | `crate::render::{render_frame,FrameBuffer}`、`snapshot::Snapshot`、`state::RenderState` | 端口边界，留 core；只把 `render_frame` 换成 present-nes 实现 |
| `render/snapshot.rs:19-20` | `crate::frame::memory::Manager`、`crate::state::RenderState` | **逻辑快照**（InputState/Snapshot），不是渲染实现，留 core |
| `frame/engine.rs:114` | `crate::render::render_frame(&self.mem.render, ..., self.mem.oam_shadow())` | 唯一生产调用点 |
| `game-oracle/src/bin/render-dump.rs:93` | `legacy_core::render::render_frame(...)` | 诊断调用点 |
| `render/test_presenter_snapshot.rs:6` | `use crate::render::render_frame;` | 测试调用点 |
| `present_nes/ppu.rs:14,172,226,282` | `crate::render::nt_offset_with` / `render_frame_bg` | 仅测试调用 + 一个 `nt_offset_with` 使用 |
| `present_nes/ppu.rs:211` | `crate::render::NES_PALETTE` | 测试色值读取 |
| `title/gfx.rs:61` | 另一个 `load_gfx` 实现（CHR 8KB 拷贝） | 与 `present_nes/render.rs:585` 重复；抽壳后合并到一个 helper |

## 2. 三分类与判据

### A 类：可整体迁（纯函数/纯查表）

| 函数/类型 | 行 | 输入 | 输出/副作用 |
|---|---|---|---|
| `FrameBuffer` | :139 | — | `Vec<u8>` 值类型 |
| `NES_PALETTE` | :142 | — | 64×RGB 常量表（本来在 game-data） |
| `nt_offset`/`nt_offset_with` | :15/:27 | `u8`/`bool` | 偏移（纯） |
| `bg_lookup`（私有） | :148 | `&RenderState` | 查表坐标（纯） |
| `bg_pix_grid`（私有） | :173 | `&RenderState` | 256×240 像素值网格（纯） |
| `render_frame_bg` | :194 | `&RenderState`, `[u8;16]` | `FrameBuffer`（纯） |
| `render_frame` | :244 | `&RenderState`, 两个调色板, OAM 切片 | `FrameBuffer`（纯；OAM 只读） |

判据：函数体内无 `&mut Manager`、无 `mem.`、无 `write_ram`/`write_io`、无 `read_ram`；
输入全部来自参数；同输入同输出（本文件已有确定性测试）。`render_frame` 的
8 精灵/扫描线、PPUMASK 门、调色板映射都是纯计算。

**最少 trait 面**（在 `game-render-nes` 定义，core 适配）：

```rust
pub trait RasterSource {
    fn chr(&self) -> &[u8];        // 8KB
    fn nametable(&self) -> &[u8];  // 2KB
    fn ppuctrl(&self) -> u8;
    fn ppumask(&self) -> u8;
    fn scroll_x(&self) -> u8;
    fn scroll_y(&self) -> u8;
    fn mirror(&self) -> bool;
}
```

core 侧只加 `impl RasterSource for RenderState`（一个适配文件），不搬 `RenderState` 本体。
比把 `RenderState` 整个搬 contract 风险小：`RenderState` 还有 `$2006` 地址/写序语义，
属 NES 呈现层但不是光栅化只读面。

### B 类：需端口/需改签名后可迁

| 函数 | 行 | 现状 | 端口方案 |
|---|---|---|---|
| `clear_name_table` | :38 | 写 `rs.nametable[off..off+0x400]`，返回 `Vec<(u16,u8)>` + 新 PPUCTRL | 改成 `&mut [u8]` + `mirror: bool` 入参，返回 `NameTableWrite { nametable_range, ram_events, ppuctrl }`；core 适配器负责把事件写回 `RenderState`/RAM |
| `clear_name_tables` | :50 | 调两次 `clear_name_table`；`GameMode/TitleRoutine` 只用于选 NT | 随上一件迁，保留模式分路 |
| `load_gfx` | :585 | `rs.chr[i]=gfx_data[i]` | `&mut [u8]` 入参，纯；与 `title/gfx.rs:61` 合并成一个 helper |
| `fill_render_state` | :596 | 已委托 `game_render_nes::ppu::clear_boot_render_state` | 直接迁薄包装，或删重复面 |

判据：有写面（`nametable`/`chr`），但写目标可以表示为切片或显式 write 请求；不需要
`Manager`/typed 视图。迁后 core 只保留适配器（`RenderState`→切片/事件回写）。

### C 类：须留 core（有逻辑副作用）

| 面 | 证据 | 为什么不能按纯绘制迁 |
|---|---|---|
| `oam::anim_draw_object` | `present_nes/oam.rs:35-40` 调 `crate::samus::physics::update_obj_anim`；后者 `physics.rs:1086-1118` 写 `$0304/$0303/$0306` | 绘制前推进动画状态（含 `PageIndex` 选择），不是只写 OAM |
| `oam::samus_explode_draw` | `oam.rs:159-190`：`counter==0x19` 时 `SamusStatus::Dead2` + `animDelay=0x28` + 清 `ObjectCntrl` | 死亡态切换；纯绘制层不能拥有 Samus 状态 |
| `enemy_sprite::draw_at` | `enemy_sprite.rs:102-113`：爆炸满 25 帧调 `crate::enemy::framework::enemy_complete_death` | `enemy_complete_death` 写 `status=Pickup`、`data0D=$60`、掉落/配额（`framework.rs:568+`） |
| `enemy_sprite::draw_at` 半径回装 | `enemy_sprite.rs:120-125` 写 `EnsExtra.radiusY/X`，读 `data05` bit1 闩 | 逻辑字段写，不是呈现层私有缓存 |
| `render/snapshot.rs` | `:19-20` 直接依赖 `Manager`/`RenderState`，`InputState::from_manager` | 逻辑快照（玩家/敌人/房间/输入），不是渲染 |
| `render/presenter.rs` | `:9-11` 依赖 `Snapshot`；`SnapshotPresenter::present` 用 `snap.render` | 端口边界本身，留 core 直到 shell 完成端口切换 |

判据：函数签名含 `&mut Manager` 或调用 `samus/enemy/world` 的写函数，或读写逻辑 typed
视图（`mem.samus()`/`mem.enemy()`/`ens_face`）。此类不是「渲染实现太大」，而是
「渲染入口顺带做了逻辑更新」；应拆的是入口里的副作用，不是把副作用搬进 present 层。

## 3. 迁移批次（每批独立可回滚）

### 批次 1：纯光栅化只读面（A 类）

改动面：

- 新增 `crates/game-render-nes/src/render.rs`：`FrameBuffer`、`RasterSource`、
  `nt_offset*`、`bg_lookup`、`bg_pix_grid`、`render_frame_bg`、`render_frame`。
- `crates/game-render-nes/src/lib.rs`：`pub mod render;`（如需 `NES_PALETTE` 再导出）。
- `crates/legacy-core/src/present_nes/render.rs`：保留同名薄包装（`pub use`/`impl RasterSource`），
  旧路径 `crate::render::render_frame` 不变。
- `render/presenter.rs`、`frame/engine.rs`、`game-oracle/src/bin/render-dump.rs` 不改调用点
  （先靠 shim 零行为）。

判据：

```bash
cargo test -p game-render-nes -p legacy-core
python3 gates/cli.py check          # PASS=25 FAIL=0 SKIP=3 TOLERATED=1
python3 tools/parity_guard.py       # TAS 467/$0405/5B；L4 172/21/151/0；workspace tests rc=0
```

回滚：`git revert <batch1-commit>`；shim 让消费者无需跟着回滚。

### 批次 2：写面/清屏/载图（B 类）

改动面：

- `game-render-nes/src/render.rs` 增 `clear_name_table`、`clear_name_tables`、
  `load_gfx`（切片入参）、`NameTableWrite`。
- core `present_nes/render.rs` 的 `clear_name_*`/`load_gfx`/`fill_render_state` 改适配器：
  从 `RenderState` 借切片、调 present-nes、把 `NameTableWrite.ram_events` 原序回写。
- `title/gfx.rs:61` 的重复 `load_gfx` 合并到同一个 helper（只改函数体，不改行为）。
- `present_nes/ppu.rs:14` 的 `nt_offset_with` 改从 present-nes 取。

判据：批次 1 的全部 + 额外逐字节：

```bash
cargo test -p legacy-core -- --list | grep -c 'present_nes::render'   # 迁移前 24
python3 tools/parity_guard.py --before-ref HEAD                    # 前后对照
```

即 `parity_guard` rc=0（TAS 467/`$0405`/5B；L4 172 格 21 match/151 diff/0 blocked；
`cargo test -q --workspace` rc=0）。

回滚：`git revert <batch2-commit>`；core 适配器回退到直接写 `RenderState`。

### 批次 3：OAM/精灵副作用评估（默认不迁）

改动面（只在批次 1/2 都绿后决定）：

- 可选：把 `oam::draw_sprite_stream`/`new_ctrl_byte` 等**纯帧流 helper**抽到
  `game-render-nes`，输入 `SpriteStream`/`&mut [u8]`，不碰 `Manager`。
- 不迁：`anim_draw_object`、`obj_draw_frame`、`samus_explode_draw`、`draw_at` 的副作用入口。
- 若未来要迁，先加端口：

```rust
pub trait SpriteEffects {
    fn advance_obj_anim(&mut self, page_index: u8, a_in: u8);
    fn on_samus_explode_complete(&mut self); // Dead2 + animDelay=$28 + clear cntrl
    fn on_enemy_explode_complete(&mut self, slot: u8); // enemy_complete_death
}
```

判据：`cargo test -p legacy-core`（`oam/enemy_sprite` 现有单测全绿）、
`parity_guard` rc=0（TAS 467/`$0405`/5B；L4 172 格 21/151/0）、`l4` 精灵格不退化。
回滚：批次 3 不可能影响逻辑，若 `l4` 任一精灵格退化则 revert，不调阈值。

## 4. `oam`/`enemy_sprite` 保留 core 的复核

问题：那三族副作用能不能端口化？

- **动画推进**（`update_obj_anim`）：写 `animDelay/animFrame/animIndex`，并且依赖
  `PageIndex($4B)` 选 base。端口化需要把「当前对象槽」传给 present 层，再让 present 层
  反向写逻辑字段；方向不对（present→game 写逻辑）。**不建议**。
- **Samus 爆炸/死亡态**（`samus_explode_draw`）：写 `SamusStatus::Dead2` 与
  `animDelay=$28`。这是死亡链的一部分，且 `frame/tick.rs` 的 `samus_dead2` 每帧读
  `animDelay` 递减。搬到 present 会把死亡状态机切成两半。**不建议**。
- **敌人死亡/掉落**（`enemy_complete_death`）：写 `EnemyStatus::Pickup`、`data0D=$60`、
  随机掉落、Tourian 配额。这是经济/进度逻辑。**不建议**。

结论：`oam`/`enemy_sprite` 继续留 core；只把其中**不读写状态**的纯帧流 helper
（`draw_sprite_stream`/`new_ctrl_byte`/`SpriteStream`）作为批次 3 可选项评估。
这符合 `game-render-nes` 的既定边界：present 层不依赖逻辑侧可变入口；目前
`oam`/`enemy_sprite` 的入口名是 `draw_*`，实际是「绘制 + 逻辑推进」混合体。

## 5. 风险与边界

- **签名变化风险**：A 类改成 `RasterSource` 后，所有消费者必须经 shim；批次 1 只改
  core 内部实现，不改 `crate::render::*` 公共路径。
- **写序风险**：`clear_name_table` 的 `Vec<(u16,u8)>` 是 RAM 事件序，批次 2 必须原序
  回写，不能排序/去重；否则 boot 写序对拍（trace-diff）会红。
- **重复实现**：`title/gfx.rs:61` 与 `present_nes/render.rs:585` 两个 `load_gfx`；
  `ppu.rs:157` 与 `render.rs:596` 两个 `fill_render_state`。批次 2 合并时只删重复体，
  不改语义。
- **测试面**：`present_nes/render` 24 个测试（`cargo test -p legacy-core -- --list`），
  搬迁后测试要么随实现走 `game-render-nes`，要么在 core 用 `RasterSource` 假体；
  不能删测试来换绿。
- 本文只读：`crates/` 零改动；本文不实现任何一批。

## 6. 复现命令

```bash
rg -n 'crate::|game_data|super::' crates/legacy-core/src/present_nes/render.rs
for f in scroll_x scroll_y ppuctrl ppumask mirror nametable chr; do
  printf '%-10s ' "$f"; rg -n "rs\\.$f" crates/legacy-core/src/present_nes/render.rs | cut -d: -f1 | paste -sd,
done
rg -n '^pub fn |^fn |^pub type |^pub use ' crates/legacy-core/src/present_nes/render.rs
rg -n 'render_frame|load_gfx|fill_render_state|clear_name_table' crates/legacy-core/src crates/game-oracle/src -g '*.rs'
cargo test -p legacy-core -- --list | grep -c 'present_nes::render'   # 24
cargo test -p game-render-nes -- --list | grep -c ': test$'      # 3
python3 gates/cli.py check
python3 tools/parity_guard.py
```

## 7. 证据级别

- A：`present_nes/render.rs` 的导入行、字段行、函数行由 `rg -n` 直接读出；调用点
  `frame/engine.rs:114`、`game-oracle/.../render-dump.rs:93` 是源码行；测试数由
  `cargo test -- --list` 计数。
- B：三分类与「oam/enemy_sprite 留 core」是调用链/副作用静态归因（行号已给），
  没有运行时 trace 证伪；批次 1/2 的判据是门禁，不是本文证明。
- C：`RasterSource` 的字段集合是否足够覆盖后续 `render_frame` 变体，属设计假设；
  若新增字段（如 `palette` 面）需重新评估。
