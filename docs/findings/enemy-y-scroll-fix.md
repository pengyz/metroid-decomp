# 竖滚敌人 OAM Y：异名表 `-0x0F` 分支落地（#571）

> **本卡不依赖 #567 的验收状态**（#567 thread 结论只作引用）。

## 1. 先红（推导值）

ROM `IsObjectVisible ; 07:DFDF` 的 `VertScrollCheck ; 07:DFF6`（`refs/m1disasm/SRC/prg7_engine.asm:6522`）：

- 同名表（`(Temp06_PositionHi ^ PPUCTRL_ZP) & 1 == 0`）：`Temp10_ScreenY = y-ScrollY`；
- **异名表且 `y < ScrollY`**：再 `sbc #$0F`（carry 已被前一条 `cpy ScrollY` 的清零带走 ⇒ 有效 −16）。

Rust 旧形（`crates/legacy-core/src/present_nes/enemy_sprite.rs:151-156`）只有 `y-ScrollY`：

| 输入 | 旧值 | ROM 值 | 差 |
|---|---|---|---|
| y=`0x10`, ScrollY=`0x20`, 异名表 | `0xF0` | `0xE0` | 16px（低 15/16） |
| y=`0x05`, ScrollY=`0x08`, 异名表 | `0xFD` | `0xED` | 16px |

## 2. 修 A：补异名表分支

- 新增纯函数 `enemy_screen_y(y, scroll_y, horizontal, hi, ppuctrl)`：横滚房返回 `y`；竖滚房 `y-ScrollY`；
  `(hi^ppuctrl)&1!=0 && y<scroll_y` 时再 `wrapping_sub(0x10)`（与 `oam.rs:280-297` 的可见性推导同一口径）。
- 绘制路径改用它，`hi` 取 `mem.enemy(x >> 4).hi()`（`EnsExtra.hi`），`ppuctrl` 取 typed `mem.ppuctrl_zp()`；
  无帧号/房间特判。
- 单测 `present_nes::enemy_sprite::tests_view::enemy_screen_y_matches_vert_scroll_check`（4 分支）：
  修前公式在异名表两例给 `0xF0/0xFD`，修后 `0xE0/0xED`；已先跑红再改绿。

## 3. 修 B：`$FC ScrollY` 恒 0 的归因

- **未发现缺失写点**（B 级）：`$FC` 的唯一统一入口是 `crates/legacy-core/src/world/camera/mod.rs:49-51`
  `Camera::set_scroll_y → mem.write_ram(SCROLL_Y)`；另有 `title/mod.rs:1234/1238` 的事件写与
  `world/elevator.rs` 的单测写入。`grep -rn "SCROLL_Y" crates/legacy-core/src` 只出现读写两侧，无旁路。
- 同树 TAS 2400（`--start 28`，`/tmp/p571-base-tas.json`）首分歧 **f484 `$0405` 10B**；FCEUX 的 133 段
  `$FC` 非零窗从 **f3001** 起（#567 thread），都在该分歧之后 ⇒ Rust 从未到达竖滚段，`$FC` 恒 0 是
  **下游现象**，不是独立写点 bug。给出证据而非改代码。

## 4. 回归（同树，改前/改后）

| 项 | 改前 | 改后 |
|---|---|---|
| TAS 2400 首分歧 | f484 `$0405` 10B（`/tmp/p571-base-tas.json`） | f484 `$0405` 10B（`/tmp/p571-main-tas.json`） |
| L4 judge（`shots_fceux/gen4`） | 21/151/0 | 21/151/0 |
| 新单测 | 红（0xF0/0xFD） | 绿（0xE0/0xED） |

**check 说明**：交付树为本 worktree（干净 HEAD + 本卡补丁），主共享树的 215 个他人改动未动；
主树 `check` 的 `rust-tests`/`arch-coupling` FAIL 来自那些他人改动（见 #571 thread seq1）。

## 5. 边界

- 不改 `enemy/` 判定与 `oam.rs`；不改金值/门禁。
- 跨名表的可见性判定仍由既有的 `enemy_check_if_visible_inner` 负责；本卡只修绘制 Y。
