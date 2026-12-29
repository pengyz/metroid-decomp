# present_nes 第三批：oam / gfx / enemy_sprite 反向依赖抽端口

> 卡 #487。写面：`crates/legacy-core/src/present_nes/` + `crates/game-render-nes/` + 本文件。
> 机械清单命令（可复跑）：
> `grep -n "crate::\|legacy_core::" crates/legacy-core/src/present_nes/{oam,gfx,enemy_sprite}.rs`

## 1. 反向依赖清单（动手前）

| 文件 | 处数 | 关键符号（行号） |
|---|---|---|
| `oam.rs` | 17 | `frame::Manager`(35,81,173,193)、`samus::physics::update_obj_anim`(39)、`samus::state::SamusStatus::Dead2`(185)、`ram_map::{SCROLL_Y,SCROLL_X,SCROLL_DIR}`(263-269) |
| `gfx.rs` | 5 | `state::Manager`(19)、`ram_map::*`(20)、`unported!`(40,137)、`frame::boot::mmc1_serial_write`(183) |
| `enemy_sprite.rs` | 13 | `enemy::prep::enemy_check_if_visible_inner`(15)、`ram_map::IN_AREA`(16,41)、`frame::Manager`(36,47,54,60,193)、`world::room_load::area_idx`(41)、`enemy::explosion::ens_offset`(55)、`enemy::framework::enemy_complete_death`(112)、`render::oam::draw_sprite_stream`(173-175) |

## 2. gfx：已切净（实现迁入 `game-render-nes`）

- 新文件 `crates/game-render-nes/src/gfx_impl.rs`：原 `present_nes/gfx.rs` 的 7 个公开函数与 `bank_switch` 原样迁入，签名改 `&mut impl GfxMem`。
- 最小端口 `GfxMem`（只读/写面，不含任何逻辑）：
  `read_ram` / `write_ram` / `read_wram` / `write_io` / `set_a` / `mmc1_serial_write_prg` / `unported`。
- `legacy-core/src/present_nes/gfx.rs` 只剩：`pub use game_render_nes::{gfx_id, gfx_impl::*}`、`impl GfxMem for Manager`（每个方法一行委托）、原 4 条核心测试 + 1 条新增常量同步测试（`gfx_addr_consts_match_ram_map`，防两处地址常量漂移）。
- 5 处反向依赖全部消除：`Manager` 由 trait 参数替换；`ram_map` 常量以同值常量迁入 crate（同步测试钉死）；`unported!` 仅剩两处纯函数越界，改为 `panic!("unported: …")`（无状态可记录，语义仍是 fail-loud）；`mmc1_serial_write` 走 trait。
- 验证：`cargo build -p legacy-core -p game-render-nes` 过；`present_nes::gfx` 测试 5 passed。

## 3. oam / enemy_sprite：保留在 core（卡面第 4 条）

这两个文件不是「呈现」而是**带逻辑副作用的绘制入口**，切断会引入环或复制实现：

- `oam.rs:39` `update_obj_anim(mem, a_in)`——对象动画由游戏逻辑推进（含 Samus 物理/敌方对象状态机）；要搬到 present 侧必须把该逻辑以回调注入，等于把 core 逻辑表翻到 crate，且 `samus::state::SamusStatus::Dead2` 写回（`oam.rs:185`）是状态变更，不是呈现。
- `enemy_sprite.rs` 调 `enemy_check_if_visible_inner`（可见性=逻辑判定）、`enemy_complete_death`（死亡状态迁移）、`ens_offset`（槽基址），并通过 `Manager` 整页读写；这些是敌方逻辑链的一部分。
- 若坚持迁出，只能做「绘制回调 trait」把上述逻辑反注回 core（回调里再调 core），调用方与实现分居两 crate，形成间接环、且行为等价难证；违背卡面「不许硬拆成环」。
- 后续端口设计（建议另卡，不与本批混提）：`PresentHooks { fn update_obj_anim(&mut self,u8); fn samus_dead2(&mut self); fn enemy_visible_inner(&mut self,u8)->bool; fn enemy_death(&mut self,u8); fn ens_offset(u8)->u8 }`，先把「逻辑调用点」与「页写入」分离，再迁绘制循环。

## 4. 回归读数

（提交前实跑，见卡面 evidence）

## 5. `parity_guard --before-ref` 为什么不可比

- `tools/parity_guard.py --before-ref HEAD` 的 before 腿 l4 读出来是 `19/131/22`（blocked=22），
  after 腿是 `21/151/0`。原因是 before 干净树里的 `shots_rust/matrix.json` 仍是 Mesen 时代的
  旧矩阵（blocked=22），而当前 `gates/cli.py l4` 走 FCEUX 腿写 `matrix.fceux.json`；
  guard 的 before 腿复用 symlink 的 `shots_rust`，没有重新生成 FCEUX 矩阵。
- 因此 `--before-ref` 模式只用于 TAS 对照；L4 对照以 `gates/cli.py l4` 与默认模式
  （AFTER vs GOLDEN）为准。默认模式实测 `GUARD: PASS`。
