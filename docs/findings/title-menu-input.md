# 标题菜单输入：START/CONTINUE 用 SELECT 切、START 确认（#235）

> 结论（Human 2026-11-30 更正）：**对齐原版，不做改动**。菜单上下键不切换**不是缺陷**——
> ROM `00:90D7 ChooseStartContinue` 用 `Joy1Change & $30`，只认 START($10)/SELECT($20)，
> UP($08)/DOWN($04) 被掩码滤掉。Rust 同构。保真期不加「上下键切菜单」。

## §1 ROM 证据（A 级）

- `reference/seed/metroid.asm:2070` 起 `ChooseStartContinue`：
  ```
  LDA $12          ; joypad1
  AND #$30         ; 只保留 bit4=START($10)、bit5=SELECT($20)
  CMP #$10         ; START → 确认
  CMP #$20         ; SELECT → START/CONTINUE 光标翻转
  ```
- 光标 `$0325`（StartContinue）：SELECT 边沿 0↔1；START 时
  - `$0325=0` → `jmp InitializeStats`（`$932B`）开始新游戏；
  - `$0325=1` → `jmp CheckPassword`（`$8C5E`）进密码屏。

## §2 Rust 落点

- `crates/legacy-core/src/title/mod.rs::menu_choose`：`masked = joy_change & 0x30`；
  `masked == 0x20` 才 `sc ^= 1` 并写 `$0325`；`masked == 0x10` 走 START 分支
  （`sc==0` 返回 `jumped` → 桥接跳 `0x932B`；`sc!=0` 写 `$001F=0x17` 进密码屏）。
- 调用点：`title/mod.rs:989` 的 `0x16` 臂把 `JOY1_CHANGE` 喂给 `menu_choose`。
- 与 ROM 的 both-quirk 一致：START|SELECT 同按（掩后 `$30`）两路皆不入。

## §3 实测（headless 脚本，改前/改后同一行为）

- f310 按 START → 进菜单，光标在 START（`$0325=0`）；
- f330 按 SELECT → 光标到 CONTINUE（`$0325=1`）；
- f350 按 START → 进入 `PASSWORD PLEASE`（`$001F=0x17`）；
- 菜单期间按 UP/DOWN → 光标不动、`$0325` 不变（`AND #$30` 滤掉）。

## §4 不改代码，但留一条不变量测试

`crates/legacy-core/src/title/mod.rs` 的 `tests_menu_updown::up_down_do_not_toggle_cursor`：
断言 UP/DOWN（`$08/$04/$0C`）**不**写 `$0325`、不触发 START 分支；SELECT 仍 0↔1；
START 在 START 光标仍跳；both-quirk 不变。它是**原版语义的不变量扫描**（改前改后都绿），
不是「修复」的判别测试——防止以后有人误把 UP/DOWN 当菜单键加进来。

## §5 回归

- `cargo test -p legacy-core --lib`：1234 passed（含新增不变量测试）。
- TAS 2400：首分歧仍 `f1861 $0401`（8B，比较 2368 帧）——与本次改动前一致（无行为变化）。
- `gates/cli.py check`：见交付说明。
