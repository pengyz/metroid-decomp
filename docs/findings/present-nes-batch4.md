# present_nes 批四：oam 纯面迁入 + 逻辑副作用边界（#504）

> 范围按 PMO 缩卡裁定：首版只迁 `oam.rs` 的纯数据/纯查表面；`enemy_sprite.rs`
> 按其逻辑副作用依赖（`enemy_complete_death`/`Dead2`/`$030B` 写）**延后到下一批**（§5）。

## 0. 结论

- `legacy-core/src/present_nes/oam.rs` 的纯面（常量表 + 两个无 `Manager` 入参的查表函数）
  迁入 `game-render-nes/src/oam_impl.rs`；core 只 `pub use`/`use`，不复制实现。
- 逻辑副作用面（`anim_draw_object`/`draw_sprite_stream`/`samus_explode_draw`/`obj_draw_frame`）
  全部留在 `legacy-core`：它们读写 `Manager` 的 OAM 页/`$030B`/`ObjectCntrl`，并调
  `samus::physics::update_obj_anim` 与 `SamusStatus::Dead2`。
- 零行为变化：OAM 页指纹（迁移前基线）与门禁读数不变（§3/§4）。

## 1. 读写清单（行号按迁移前 HEAD）

| 符号 | 行为 | `Manager`/RAM 读写 | 归类 |
|---|---|---|---|
| `EXPLODE_ROTATION`（`:20`） | 爆炸旋转表 `00 80 C0 40` | 无 | 纯常量 → 迁 |
| `new_ctrl_byte`（`:52`） | `GetNewControlByte $DF3B` 取值律 | 无 | 纯函数 → 迁 |
| `place_disp`（`:329`） | Y/XDisplacement，翻转=二补-8 | 无 | 纯函数 → 迁 |
| `blob`（`:23`） | sprite blob 字节（OOB→0xFF） | 只读资产包 | 纯数据（留在 core：与 `sd` 资产段/`BLOB_BASE` 绑定） |
| `anim_draw_object`（`:35`） | `$DE47`=UpdateObjAnim+ObjDrawFrame | 调 `update_obj_anim`（`:39`）、写 OAM | 逻辑副作用 → 留 |
| `draw_sprite_stream`（`:81`） | 帧流环唯一实现 | 读 `sprite_page_pos`（`:96`）；写 `$0200-$0203`（`:113-116`）；`set_obj_cntrl(0)`（`:146`）；写 `sprite_page_pos`（`:147`） | 逻辑副作用 → 留 |
| `samus_explode_draw`（`:172`） | `$DE62` 爆炸 25 帧 | `object_counter` 读写、`SamusStatus::Dead2`（`:185`）、`animDelay=$28` | 逻辑副作用 → 留 |
| `obj_draw_frame`（`:193`） | `$DE4A` 纯绘制 | 读 `$0303` animFrame（`:195/:238`）；写 `$030B` onScreen（`:308`）；`set_obj_cntrl`（`:310/:325`） | 逻辑副作用 → 留 |

## 1.5 `enemy_sprite.rs` 读写清单（行号按迁移前 HEAD；本批只出清单、不迁，按 PMO seq2 裁定）

| 符号 | 行为 | `Manager`/RAM/表读写 | 归类 |
|---|---|---|---|
| `View::from_scene`（`:36`） | 边界入口取相机 | 读 `SCROLL_X`(ram_map)、`SCROLL_Y`、`SCROLL_DIR&0x02`、`IN_AREA`（`:38-41`） | 逻辑副作用（读 Manager）→ 留 |
| `draw_enemy`（`:47`） | 敌人绘制入口 | 由 `x` 取 `ens_face`（`$0400+` 池） | 逻辑副作用 → 留 |
| `draw_explosion`（`:54`） | 爆炸池入口 | `ens_offset(slot)`（x≥0xC0） | 逻辑副作用 → 留 |
| `draw_at`（`:60`） | 敌帧绘制主径 | 读 `ens_face(x).anim_frame()`（`:73`）；`$FF`→`set_obj_cntrl(0)`（`:75`）；读 `assets::enemy_frame_off/enemy_frames(area, fi)`（`:79-88`）；place==1 时写 `data06`（chunkyExplosionTimer `$0406`，`:112`）；写 `radius_y/radius_x`（`:117-123`）；调 `enemy_check_if_visible_inner(mem,x)`（`:127`）；写 `data05` bit1（`:128-129`）；`enemy_complete_death(mem,x)`（`:112`，仅 x<0xC0）；读 `assets::enemy_place_off` 并走 `draw_sprite_stream` 写 OAM 页 | 逻辑副作用 → 留 |
| `assets::enemy_frame_off/enemy_frames/enemy_place_off` | 按区敌帧/位表（`game-data`） | 只读资产包 | 纯数据（已在 `game-data`，无迁移动作） |

结论：`enemy_sprite.rs` 的读全部经 `Manager`（`ens_face`/`ram_map`），写含 `data06` 自增、
`data05` 可见闩、`enemy_complete_death` 与 OAM 页——**没有可独立切出的纯函数面**，
按裁甲下一批（或改为 `PresentHooks` 端口）再做。

## 2. 迁移什么、怎么接线

- 新文件：`crates/game-render-nes/src/oam_impl.rs`（`EXPLODE_ROTATION`/`new_ctrl_byte`/`place_disp`，含 3 条边界单测）。
- `crates/game-render-nes/src/lib.rs`：`pub mod oam_impl;`。
- `crates/legacy-core/src/present_nes/oam.rs`：删本地定义，改为
  `use game_render_nes::oam_impl::EXPLODE_ROTATION;` +
  `pub use game_render_nes::oam_impl::{new_ctrl_byte, place_disp};`（只 re-export，不复制）。
- 无新依赖：`game-render-nes` 只依赖 `game-data`（原有）。

## 3. 零行为变化：OAM 页指纹

固定输入（`IsSamus=1`、animFrame=0、hi=0、PPUCTRL=0、y=x=0x80；`anim_draw_object(slot0, a=0)`）
后对 `$0200-$02DF` 做 FNV-1a：

```
OAMFP c905cfd0e16cf4e2
```

该值由 `crates/legacy-core/src/present_nes/oam.rs` 的
`samus_sprite_writes_oam` 断言（迁移前基线、迁移后同值）：

```
cargo test -p legacy-core --lib samus_sprite_writes_oam     # 1 passed
```

## 4. 门禁读数（迁移后）

| 项 | 读数 |
|---|---|
| `cargo check -p legacy-core -p game-render-nes` | 过 |
| `cargo test -p game-render-nes` | 7 passed |
| `cargo test -p legacy-core --lib` | 1249 passed |
| `gates/cli.py l4` | 172 格：match 21 / diff 151 / blocked 0（与迁移前一致） |
| `tools/parity_guard.py` | GUARD: PASS（TAS f467 `$0405` 5B、L4 21/151/172、TESTS PASS） |
| `gates/cli.py check` | PASS=25 FAIL=0 SKIP=3 TOLERATED=1 |

## 5. 未做/下一批

- `enemy_sprite.rs`（207 行）**未迁**：§1.5 已给逐符号读写清单；它写 `$030B`、调 `enemy_complete_death`/`enemy_check_if_visible_inner`，
  属逻辑副作用面；按 PMO 裁甲移到下一批，单独开卡。
- 本卡不改 L4 金值、不改判据、不动 `render/`/`frame/`。
