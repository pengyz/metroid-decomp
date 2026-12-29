# Rust 侧 ROM 执行入口 trace（#233）

> 卡：`tsk_01M8NETXT8B8EEP2TVDCVJ`。交付物：`--trace rom --trace-out FILE` 逐帧 JSONL
> （`f`、`f345`/`f351`/`f3aa`/`f37f`/`uip` 命中数、六槽 `data05` 与 X 低/高位），
> 以及 f481–485 与 emu `case-span227rom.cputrace.log` 的并排表。
> 证据格式：Rust 侧读数为 `crates/legacy-core/src/frame/rom_trace.rs` 实现 + 启动参数触发
> （AGENTS §3.8 禁 env 钩子）；emu 侧读数为 `analysis/traces/case-span227rom.cputrace.log`
> 逐行计数（`memop=` 字段，帧号 `hf`）。

## 1. 开关与语义

- 开关：`game-shell-pc --headless --script S --frames N --trace rom --trace-out FILE`
  （`crates/game-shell/game-shell-pc/src/main.rs` 参数分支；`script.rs::run_scripted` 建 sink 时
  `rom_trace::enable()`）。不传该参数时 `rom_trace` 全部 `note_*` 只做一次 thread-local 布尔判断，
  不写 RAM/输出。
- 入口映射（Rust 侧）：
  | ROM 入口 | Rust 落点 |
  |---|---|
  | `07:F345 UpdateAllEnemies` | `crates/legacy-core/src/enemy/slot_cycle.rs::update_all_enemies` 入口 |
  | `07:F351 UpdateEnemy` | 同函数槽环每槽一次（`note_f351()` 在 `loop` 首行） |
  | `07:F3AA UpdateEnData05Bit6` | `update_en_data05_bit6(mem, x)` 调用点前 |
  | `07:F37F CheckIfVisible` | `enemy_check_if_visible` 入口（仅 status 1/2 时被调用） |
  | `UIP` | **仓库无既有定义**；本实现取「本帧进入 `main_loop_iter` 的次数」并在 JSONL `uip` 字段导出。需 PMO 确认该映射（见 §5）。 |
- 槽字段：`Ens.i = $0400 + i*16`，`data05 = $0405`（`ens::DATA05`），`x = $0401`（`ens::X`），
  `x_high = data05 & 1`（与 #194 探针同口径）。

## 2. f481–485 并排表

emu `f`/`hf` 差 15（`[cputrace] hf=24 f=39` 起）；表中按 `hf` 列。Rust 侧帧号从 movie 第 1 帧起算，
与 emu `hf` 同值（同一 movie、同一输入）。

| hf | emu CB29 | emu F345 | emu F351 | emu F37F | Rust f345 | Rust f351 | Rust f37f | Rust f3aa | Rust uip |
|---|---|---|---|---|---|---|---|---|---|
| 478 | 1 | 1 | 6 | 2 | 1 | 6 | 2 | 6 | 1 |
| 479 | 1 | 1 | 6 | 2 | 1 | 6 | 2 | 6 | 1 |
| 480 | 1 | 1 | 6 | 2 | 1 | 6 | 2 | 6 | 1 |
| 481 | 1 | 1 | 6 | 2 | 1 | 6 | 2 | 6 | 1 |
| 482 | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 0 |
| 483 | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 0 |
| 484 | 1 | 1 | 6 | 2 | 1 | 6 | 2 | 6 | 1 |
| 485 | 1 | 1 | 6 | 2 | 1 | 6 | 2 | 6 | 1 |
| 486 | 1 | 1 | 6 | 2 | 1 | 6 | 2 | 6 | 1 |

- **f482/f483 两侧同为 0/0/0/0**：这就是 #227 的 span 帧（世界段不跑）在 Rust 侧的真实形状，
  trace 能把它与「跑但净零」分开。
- **F3AA 在 emu cputrace 不可见**：`F3AA` 是 JSR 入口，cputrace 只记录 `memop=` 指令的地址，
  入口本身不产生 memop 行；Rust 侧每次调用计 6（六槽各一次）。这是口径差，不是行为差。
- 六槽 `data05` 快照（`f482`）：emu RAM 转储 `case-span227rom_f00482_s482.ram.hex`（基址 0 偏移）
  解出 `[0,64,0,64,26,90]`，Rust trace f482 同值；X 低字节 `[0,0,0,0,198,103]` 亦同。
  f484 六槽 `data05` 由 `[0,64,0,64,26,90]` 翻成 `[64,0,64,0,90,26]`，与 #228 §10.1 记录一致。

## 3. 零副作用

- 同一 486 帧脚本加/不加 `--trace rom`，`--state-out` CSV **sha256 相同**
  （`45cb57ef…a98f8ca9a`，两文件实测一致）。
- 2400 帧复跑（未分段）：首分歧 **f1861 `$0401` offset1 emu110/rust109 `diff_bytes=8`**，
  分歧 536/2368 —— 与同一配置的 `#231` 复跑（`/tmp/r231`）逐项一致，未提前。
  分段版（`--segments 1200`）同样 f1861，见 `/tmp/r233replay.log`。
- 说明：卡面写的「2400 帧首分歧 f1904 `$0431` 4B」是 #208 的读数口径；本树在当前输入链上
  的读数就是 f1861（#231 已登记），本次 trace 未使其前移。

## 4. 回归与证据

- `cargo test -p legacy-core --lib rom_trace`：1 passed（禁用时快照为零、启用后计数与槽快照正确）。
- `cargo build -q -p game-shell-pc`、`cargo build -q -p legacy-core --bin rust_screenshot`：通过。
- `python3 gates/cli.py check`：见提交说明（PASS24/0/3/1）。

## 5. 假设与未覆盖

- `UIP` 映射（主循环迭代入口）是**本卡自定口径**，仓库/spec 无既有定义；若 PMO 指别的量
  （如 `$001D` 主循环状态或迭代指针），改 1 处 hook 即可。
- `f37f` 计数只覆盖 `enemy_check_if_visible`（status 1/2）；ROM `CheckIfVisible` 若还有直接
  跳入路径，需在对应调用点再挂一个 `note_f37f()`。
- 本 trace 只覆盖 `game-shell-pc --script` 路径；`rust_screenshot`/`tas_replay_diff` 未接
  `--trace rom`（2400 复跑用现有 state/sched 判等，不依赖本 trace）。
