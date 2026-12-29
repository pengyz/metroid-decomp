# DrawRoom rom 模式端到端 + f482–f485 双键表（#510）

> 范围：`crates/legacy-core/src/frame/`（`rom_trace.rs`、`engine.rs`）、`crates/legacy-core/src/world/mod.rs`
> （`RoomDrawMode` 重导出）、`crates/game-shell/game-shell-pc/src/main.rs`（**越界 2 处，见 §6**）。
> 默认 `off` 路径零变化。

## 1. 端到端命令与 sha

- rom 模式（`--room-draw-mode rom` ⇒ `RoomDrawMode::ObjectBudget(1)`）：
  `cargo run -q -p game-shell-pc --bin game-shell-pc -- --headless --room-draw-mode rom --tas-sched analysis/verify/473/full-profile/scenario-rust.sched --frames 480 --state-out /tmp/t510rom.csv --trace rom --trace-out /tmp/t510rom.jsonl`
  → rc=0，state CSV sha256 `50c43c8e82f9836760631b8413fe439911def969a36f08e38020fc816f61d641`。
- off（默认）同 sched 480 帧：
  `… --frames 480 --state-out /tmp/t510off.csv` → sha256
  `699c409257fe353d4c21bbe825f0d454fc9760a2eba92f7107f7588990d3f08b`，与 #509 基线 `cmp` 相等。
- 说明：rom 模式是「DrawRoom 按步交出」的实验口径，**不承诺**与 off 同 sha；off 才是金值口径。

## 2. f480–f490 双键表

Rust 侧来自 `--trace rom` 新增 `c0bc/c0c5` 字段；FCEUX 侧 `C0C5` 来自
`analysis/verify/456/fceux-exec.tsv`（#456 用 `registerexec(0xC0C5)` 采集的**累计**口径，下表已换算逐帧增量）。

| frame | Rust rom c0bc | Rust rom c0c5 | Rust off c0c5 | FCEUX C0C5 增量 | FCEUX c0bc |
|---|---|---|---|---|---|
| 480 | 1 | 1 | 1 | 1 | n/a |
| 481 | 1 | 0 | 1 | 1 | n/a |
| 482 | 0 | 0 | 1 | 1 | n/a |
| 483 | 0 | 0 | 1 | 0 | n/a |
| 484 | 0 | 0 | 1 | 0 | n/a |
| 485 | 0 | 0 | 1 | 1 | n/a |
| 486 | 0 | 0 | 1 | 1 | n/a |
| 487 | 0 | 0 | 1 | 1 | n/a |
| 488 | 0 | 0 | 1 | 1 | n/a |
| 489 | 0 | 0 | 1 | 1 | n/a |
| 490 | 0 | 0 | 1 | 1 | n/a |

- FCEUX `C0C5` 累计：480=454、481=455、482=456、483=456、484=456、485=457（`analysis/verify/456/fceux-exec.tsv:480-485`）。
- FCEUX `c0bc` **n/a**：现有采集脚本只注册 `0xC0C5`（run 级），未注册 `0xC0BC`；本卡未补采集（`tools/` 只许采集脚本，未新增）。

## 3. f482–f485 进入/退出对齐

- FCEUX：f482–f484 无 C0C5（DrawRoom 未收口），f485 C0C5 456→457 ⇒ 一次完整迭代落在 **f485**。
- Rust rom 模式：f481 起 `c0bc=0`，直到 f499 才 `c0c5 0→1`，f500 恢复 ⇒ 同一迭代落在 **f499**，**晚 14 帧**。
- 原因：`ObjectBudget(1)` 是「每 tick 一个交出点」的测试口径，没有 ROM 的**周期预算驱动**
  （ROM 在同一迭代内按 cycle 预算连续画、只在超预算时交给 NMI）；R3 只把交出粒度细化到元 tile，
  没有把「一帧内画多少」接到 `work_cycles`。⇒ 端到端时序对齐需 #502b（boot/执行轴）或另卡做周期预算。

## 4. 回归

- `morphball_traj_anchor` 1 passed；`capture_seam` 1 passed。
- TAS 2400（`--emu fceux --start 28`）：首分歧 f467 `$0405` 5B（emu 0 / rust 0x40）、compared 2362、diverge 1917。
- `gates/cli.py l4`：172 格 21 match / 151 diff / 0 blocked。
- `gates/cli.py check`：PASS25/FAIL0/SKIP3/TOL1。

## 5. 判据映射

| 卡面判据 | 结果 |
|---|---|
| ①rom 端到端可跑 + 命令/帧数/sha | 达成（§1） |
| ②f480–f490 双键表、缺侧 n/a | 达成（§2；FCEUX `c0bc` n/a） |
| ③f482–f485 对齐或给差异帧/原因 | **未对齐**：Rust f499 vs FCEUX f485，原因见 §3 |
| ④TAS/l4/两锚/check | 达成（§4） |
| ⑤边界 | frame/world 内合规；shell `main.rs` 2 处越界（§6） |

## 6. 越界披露（请追认）

- `crates/game-shell/game-shell-pc/src/main.rs`：①`--room-draw-mode {off,rom}` 参数解析；
  ②`driver.engine.set_room_draw_mode(ObjectBudget(1))` 一行。无此入口卡面①的命令不可跑。
- 备选：PMO 若不追认，可把入口移到 `game-oracle` 侧或撤回本卡①。
