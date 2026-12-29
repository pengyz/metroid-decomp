# f467 `$0405` 5B 首分歧定界与最小修复规格（#397）

Status: 规格待实现
Scope: 只写本文件；`crates/` 零改动。
Repro tree: 干净 worktree `/tmp/g397`，HEAD `fbd03f76`（#393）。主共享树当前 `cargo` 编不过（他人在途），读数不取脏树。

## §0 结论

- 首分歧：`f467`，`$0405` 起 **5B**：`$0405 00/40`、`$0425 00/40`、`$0445 00/42`、`$0455 00/1A`、`$0459 01/00`（emu/rust）。
- `f466` 两侧 `$0400-$04FF` **0B**；`f468` 两侧 **2B**（`$0455 42/5A`、`$0459 01/00`）；`f469` 两侧 **0B**。
- 这 5B 是**只在 f467 出现的一帧跳变**，不是持续槽位偏移。Rust 在 f467 已有一次 F345/F3AA 写入，FCEUX 的第一次 F345 在 f468。
- 根因层：**GameEngine/F345 的首次执行相位**（Rust 早一拍），不是 `$0405` 的语义/公式/槽位定义错。修 F3AA 公式或按 f467 特判都会把 f466/f468/f469 的已对齐打坏。

## §1 复现锚

```bash
# 干净树（HEAD fbd03f76；先备 assets/movies/refs/shots/rom）
python3 tools/parity.py tas --frames 600 --start 28 --json-out /tmp/f397.json
```

实跑结果（`/tmp/f397.json`）：

```json
{"frame": 467, "field": "$0405", "diff_bytes": 5, "emu": 0, "rust": 64}
```

`compare.compared=571`、`diverge_frames=126`、`coverage_note` 记 rust 缺 2 帧（482/483）；`--start 28` 只裁比较窗口，回放仍从第1帧跑。全量可用 `python3 tools/parity_guard.py`（TAS 2400 + L4）。

## §2 `$0405` 定名与邻域

`$0405` = `ObjectSlots` 的 `Ens.0.DATA05`（6 个敌人槽，16B/槽；字段偏移见 `crates/legacy-core/src/memmap/object_slot_face.rs:90-110`）。
bit6 是 Resting 翻转位；`$0405/$0425/$0445/$0455` 分别为 slot0/2/4/5 的 DATA05，`$0459` 是 slot5 的 DELAY（`ens::DELAY`）。

f464–f469（FCEUX 全片 dump / Rust `--state-out`，5 个差异地址，十六进制）：

| 帧 | F 0405 | R 0405 | F 0425 | R 0425 | F 0445 | R 0445 | F 0455 | R 0455 | F 0459 | R 0459 |
|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| 464 | 00 | 00 | 00 | 00 | 00 | 00 | 00 | 00 | 01 | 01 |
| 465 | 00 | 00 | 00 | 00 | 00 | 00 | 00 | 00 | 01 | 01 |
| 466 | 00 | 00 | 00 | 00 | 00 | 00 | 00 | 00 | 01 | 01 |
| 467 | 00 | **40** | 00 | **40** | 00 | **42** | 00 | **1A** | 01 | **00** |
| 468 | 00 | 00 | 00 | 00 | 1A | 1A | 42 | 5A | 01 | 00 |
| 469 | 40 | 40 | 40 | 40 | 5A | 5A | 1A | 1A | 00 | 00 |

`$0400-$0407` 邻域：`$0400-$0404`、`$0406-$0407` 在 f464–f469 两侧全 0；只有 `$0405` 在 f467 不同（表内第一列）。所以不是 `$0404`/`$0406` 的索引或 DELAY 串位。

## §3 写点与帧内先后

ROM 写点（`reference/seed/metroid.asm`）：

```text
bank07:F3AA  BD 05 04   LDA $0405,X      ; 旧 DATA05
bank07:F3AD  0A         ASL A
bank07:F3AE  2A         ROL A
bank07:F3AF  A8         TAY
bank07:F3B0  8A         TXA
bank07:F3B1  20 BF C2   JSR $C2BF        ; slot/16 相关
bank07:F3B4  45 2D      EOR $2D          ; 读 FrameCount（未 INC）
bank07:F3B6  4A         LSR A
bank07:F3B7  98         TYA
bank07:F3B8  6A         ROR A
bank07:F3B9  6A         ROR A
bank07:F3BA  9D 05 04   STA $0405,X      ; ← 实际写；每槽每次 F345 一次
bank07:F3BD  60         RTS
```

`$2D` 的 INC 在 `bank07:C0C5  E6 2D`，位于 `C0C2 JSR $C114` 之后；`C114`（GoMainRoutine）→ `C92B`（GameEngine）→ `CB29`（UpdateWorld）→ `F345`（UpdateAllEnemies）→ `F351`（UpdateEnemy）→ `F3AA`。所以 F3AA 读的是 **INC 前**的 `$2D`，而判等面（Rust state / FCEUX frameadvance 后）在整拍末，能看到这次写。

F345 命中计数（A 级，`analysis/verify/343`/`#302` 探针；当前 HEAD 行为未变）：

| 帧 | FCEUX F345 | Rust F345 | 说明 |
|---:|---:|---:|---|
| 465 | 0 | 0 | 两侧都在 SamusIntro/等待 |
| 466 | 0 | 1 | Rust 先跑第一次 F345；此拍槽还未“可见”，F3AA 没有落 bit6 |
| 467 | **0** | **1** | Rust 第二次 F345 落 bit6；FCEUX 仍在 SamusIntro，无 F345 |
| 468 | 1 | 1 | FCEUX 第一次 F345 落 3B；Rust 继续跑 |
| 469 | 1 | 1 | 两侧对齐，5B 消失 |

**为什么 f466 页相等、f467 才差**：判等是整页末态。f466 Rust 虽已进 F345，但该槽的 `status` 仍是不可见/未激活（`F351` 的 status 1/2 且不可见会 `pla/pla` 跳过 `F3AA`，见 `bank07:F3A2` 的 `BNE F3A7` 双返回路径），所以没有 `$0405` 写入；到 f467 槽激活后 F3AA 才写 `40`。FCEUX 在 f466 还是 SamusIntro（`$1E=8`），f467 末才写 `3`，第一次 GameEngine/F345 在 f468，故 f467 页仍 0。**不是 $0405 槽位/索引/表值不同，而是首次 F345 的相位 + 槽首次可见拍**。

## §4 最小变更规格

**不做**：不改 `F3AA` 的 bit6 公式；不改槽扫描顺序/槽位；不加 `frame==467` 特判；不改判等窗口。

**做**：把 Rust 的首次 GameEngine/F345 延后一拍，对齐 FCEUX 的 boot 相位。落点（当前 HEAD）：

- `crates/legacy-core/src/frame/tick.rs:330-344` 的 `main_loop_iter`：`go_main_routine` 在 tick 头读 `$1E` 后只分派一次；GameEngine 路径 `:339` 才 `INC $2D`。
- `crates/legacy-core/src/frame/tick.rs:595-638` 的 `samus_intro`：`T3==0` 时写 `$1E=3` 并 return；下一 tick 才应 GameEngine。
- `crates/legacy-core/src/frame/memory.rs:193-200` 的 `title_no_return` 是现有“等待续段不推进”的状态门（#341/#343 已用过）；本卡要求在 `$1E` 从 8 变为 3 的**下一 tick**仍消费一次 title 等待（状态谓词，不用帧号），把第一次 `game_engine→update_world→update_all_enemies` 推到 FCEUX 的 f468。
- 受影响调用点：`frame/tick.rs:330-344` 分派、`:675-685 game_engine`、`:339` FC inc；`world/update.rs:103-110` 的 `update_all_enemies` 不改。
- 不碰：`crates/legacy-core/src/enemy/slot_cycle.rs`（F345/F3AA 本体）、`frame/engine.rs` 的 gate（#392 端口不改语义）。

### 可证伪预测

1. 修后 f466 两侧仍 0B（f466 的 F345 不写可见槽，延后不改变已对齐页）。
2. f467 5B → **0B**（Rust 不在 f467 写 `$0405/$0425/$0445/$0455/$0459`）。
3. 首分歧右移：f468 的 2B 可能消失或保留（取决于 FCEUX f468 第一次写入与 Rust 的第二次写入是否同值）；下一步首个 >0 差应在 f469 之后，优先查 f484/f485 的既有 lag 窗，而不是回到 f467。
4. f469 仍 0B（已对齐不能被推走）。
5. L4 不因本改动新增 diff；TAS 2400 的 f467 5B 必须归零，若只把 5B 换成 4B/3B 即失败。

## §5 边界

- 本卡只写本文件；`crates/`、`gates/`、`data/status/baselines/` 零改动；`check` 目标 PASS25/FAIL0/SKIP3/TOLERATED1。
- 证据级别：A=`$0405-$0459` 逐帧值、ROM 写点 `F3AA/F3BA`、`$2D` INC 顺序；B=“槽首次可见拍”的归因（需要 F345 调用内的 status 可见性探针复核，当前用 F351 `F3A2` 的双返回路径解释）。
- 不声称本卡能消除 f468 的 2B：f468 是另一拍，需在修后按新首分歧另开卡。
- 不使用“$2D 全局减1/减2”这种会打穿 L4 的补丁（#330 已验证 L4 50/172、#337 记录 121 格相位敏感）。
