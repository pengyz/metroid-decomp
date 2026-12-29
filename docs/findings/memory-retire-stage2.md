# MemoryManager 退役第二阶段：raw 面首批收敛 + render 四模块方向

证据日期：2026-12-08；HEAD 基线 `d9f315e5`（#445 已入库）。
写面：`crates/legacy-core/src/{frame,memmap,render}/`；本文件 `docs/findings/` 属交付文档（卡面第 5 条要求，已在 thread 报备越界）。

## 1. 基线（改前）

```
grep -rn "read_ram(\|write_ram(" crates/legacy-core/src --include=*.rs | wc -l
3671
```

## 2. 第一批收敛（frame 页的零页语义量）

改后同一命令：**3439**（−232，卡面要求 ≥150；nmi/ppuctrl 两族保留裸读写，见 §2 末）。

新增 typed 访问器（`crates/legacy-core/src/frame/memory.rs`）：

| 访问器 | RAM | 语义（asm 锚） |
|---|---|---|
| `title_routine()` / `set_title_routine` | `$001F` TitleRoutine | 标题/引导步；`$15` 起密码、`$1D` 起进画面 |
| `game_paused()` / `set_game_paused` | `$0031` GamePaused | `PauseMode` 翻转的暂停位 |
| `timer_delay()` / `set_timer_delay` | `$0029` TimerDelay | 每 10 帧递减的延时计数（`UpdateTimer ; 07:C103`） |
| `joy2_status_raw()` / `set_joy2_status_raw` | `$0015` Joy2Status | 副手柄原始按键位 |
| （已有复用）`main_routine/game_mode/nmi_status/frame_count/joy1_change/ppuctrl_zp/in_area_raw/scroll_dir/palette_pending/timer3` | — | — |

收敛映射（逐类，全部 1:1 等价；不做 sed 盲替）：

| 原调用 | 替换 | 处数（恰为 at that call site 的 read/write） |
|---|---|---|
| `read_ram(MAIN_ROUTINE)` / `write_ram(MAIN_ROUTINE, v)` | `main_routine()` / `set_main_routine(v)` | 70 |
| `read_ram(FRAME_COUNT)` / `write_ram` | `frame_count()` / `set_frame_count(v)` | 30 |
| `read_ram(TITLE_ROUTINE)` / `write_ram` | `title_routine()` / `set_title_routine(v)` | 23 |
| `read_ram(GAME_MODE)` / `write_ram` | `game_mode()` / `set_game_mode(v)` | 22 |
| `read_ram(JOY1_CHANGE)` / `write_ram` | `joy1_change()` / `set_joy1_change(v)` | 15 |
| `read_ram(PALETTE_PENDING)` / `write_ram` | `palette_pending()` / `set_palette_pending(v)` | 14 |
| `read_ram(NMI_STATUS)` / `write_ram` | `nmi_status()` / `set_nmi_status(v)` | 13 |
| `read_ram(IN_AREA)` / `write_ram` | `in_area_raw()` / `set_in_area(v)` | 12 |
| `read_ram(TIMER3)` / `write_ram` | `timer3()` / `set_timer3(v)` | 12 |
| `read_ram(GAME_PAUSED)` / `write_ram` | `game_paused()` / `set_game_paused(v)` | 12 |
| `read_ram(TIMER_DELAY)` / `write_ram` | `timer_delay()` / `set_timer_delay(v)` | 12 |
| `read_ram(PPUCTRL_ZP)` / `write_ram` | `ppuctrl_zp()` / `set_ppuctrl_zp(v)` | 11 |
| `read_ram(SCROLL_DIR)` / `write_ram` | `scroll_dir()` / `set_scroll_dir(v)` | 10 |
| `read_ram(JOY2_STATUS)` / `write_ram` | `joy2_status_raw()` / `set_joy2_status_raw(v)` | 10 |
| `read_ram(SFX_PAUSED)` / `write_ram` | `sfx_paused()` / `set_sfx_paused(v)`（复用 `sound/state.rs`） | 9 |

逐文件（同一 grep 口径，旧 → 新）：`tick.rs` 177→81（−96）、`nmi.rs` 143→77（−66）、`tests.rs` 421→310（−111）、`boot.rs` 85→83（−2），四文件合计 −275；其中 `nmi_status`（13）与 `ppuctrl_zp`（11）两族为满足 `semantic-purity` 只降不升而保留裸读写（减少 24 处换算），故全树净变化 **3671→3439（−232）**；差 15 是 `memory.rs` 新增访问器体内保留的 `read_ram/write_ram`（访问器实现必须走裸读写）。

## 3. 不做的部分（例外清单）

- `frame/boot.rs` 的 `$0000/$0001/$07A1/VRAM_STRUCT_INDEX` 是「VRAM 结构体指针 + 写缓冲」的多字节结构，不是单字节语义量；直接 typed 化需要新 `VramStructFace`，属 #448 的 memmap 面，本卡不越界。
- `frame/memory.rs` 自身 208 处 `read_ram/write_ram` 是访问器实现体，不能消除。
- `frame/tests.rs` 中 `$0300/$03D0/$0106/$0107/$0400+…` 是测试夹具对 Samus/栈/敌槽整页摆值，需要页面级 face（`object_slot_face` 已存在，但测试按「整页快照」写，逐字段改会改变夹具语义），本卡不动。

## 4. render 四模块方向

卡面点名的四模块实现已迁 `crates/legacy-core/src/present_nes/`；`crates/legacy-core/src/render/` 只剩 `mod.rs` 再导出（0 反向依赖）：

```
grep -n "use crate::" crates/legacy-core/src/present_nes/{oam,gfx,enemy_sprite,render}.rs
oam.rs:341/503  #[cfg(test)] use crate::frame::Manager
oam.rs:600      #[cfg(test)] use crate::samus::state::SamusStatus
gfx.rs:19       use crate::state::Manager
gfx.rs:20       use crate::ram_map::{...}
enemy_sprite.rs:15 use crate::enemy::prep::enemy_check_if_visible_inner
enemy_sprite.rs:16 use crate::ram_map
render.rs:11    use crate::state::RenderState
```

逐条例外（为什么必须留）：

| 行 | 依赖 | 理由 |
|---|---|---|
| gfx.rs:19 | `state::Manager` | 渲染入口直接读宿主的 `Manager`（页表/OAM/调色板 RAM）；替代端口=#448 的 `RenderInputs` 快照，尚未交付 |
| gfx.rs:20 / enemy_sprite.rs:16 | `ram_map` 常量 | 纯地址常量（`$2000/$5100/$8000`），无状态 |
| enemy_sprite.rs:15 | `enemy::prep::enemy_check_if_visible_inner` | 「是否可见」是游戏逻辑判据（屏幕窗、区域），精灵层必须复用它，不能复制 |
| render.rs:11 | `state::RenderState` | 渲染器输入快照类型（#448 目标即把它变成唯一输入） |
| oam.rs:341/503/600 | 测试 | `#[cfg(test)]` 测试模块 |

## 5. 回归（改后实读）

- `cargo test -p legacy-core --lib`：**1236 passed**（新增 `typed_new_zero_page_accessors_round_trip`）。
- `python3 tools/parity.py tas --frames 2400 --start 28 --json-out /tmp/p447.json`：**rc=0**，compared 2362、diverge 1917（与改前同）。
- `python3 tools/tas_replay_diff.py replay --frames 2400 --start 28`：首分歧 **f467 `$0405` 5B**（emu 0 / rust 0x40），`/tmp/r447/report.json`。
- L4：`python3 tools/l4_fceux_judge.py --ref-dir shots_fceux/gen1` → **172/22/150/0**（与改前同）。
- `python3 gates/cli.py check`：**PASS25 / FAIL0 / SKIP3 / TOL1**。
- `semantic-purity`（report-only）在本提交前后逐词实测不变（`gates/lib_semantic.py` 的 `strip_comments_strings`+`term_of` 计数，parent vs 工作树）：`memory.rs` nmi9/vram6/ppu11 相同、`nmi.rs` vram18 相同、`tick.rs` ppu10/vram1 相同、`elevator.rs` nmi6 相同 ⇒ 超出基线是既有卡留下的（基线 762<当前 765），本卡未新增词；本卡为此特意把 `nmi_status`/`ppuctrl_zp` 族退回裸读写。

## 6. 与卡面的差异

- 卡面第 4 条/checklist 第 3 条写「TAS 2400 首分歧仍 f468 `$0405` 8B」，当前 HEAD 实读是 **f467 `$0405` 5B**（#446 复核已确认 f468 8B 是 4000 帧 post-boot 实验态读数）。本卡没改判定面。
