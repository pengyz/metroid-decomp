# 整片对拍基准裁决：以 Mesen 为主基准，FCEUX 作交叉校验（#320）

> 任务：#320「boot 基准裁决落地：Rust 对齐 ROM 真值或记录无需变更」。
> 依赖：#319 `docs/findings/boot-phase-crossemu.md`（跨模拟器 boot 相位取证）。
> 结论：**Rust 不改代码**；主基准腿 = Mesen 场景帧（与 Rust 同迭代锚），FCEUX 只作交叉校验腿。

## 0. 一句话结论

#319 已证明 FCEUX 与 Mesen **执行 ROM 的事件序和等待拍数完全一致**，差的是 framecount 前导/滞后
（FCEUX 在首 MainLoop 前预跑 13 帧，Mesen 从 hf1 起；cputrace 的 `f` 相对场景帧偏 12/15 且随 lag 变）。
因此「ROM 真值」只能落在**迭代语义**上（哪个拍做了什么），不能落在「第几帧」上。
Rust 的迭代语义与 Mesen 腿同构（§2），故不改代码；对拍口径改为「Mesen 为主基准、FCEUX 交叉校验」（§4）。

## 1. #319 的裁决引用（A 级）

| 锚点（PC 地址） | FCEUX（`analysis/verify/319/evidence/fceux-phase.tsv`，fc=framecount） | Mesen（`mesen-pc.cputrace.log`，hf） |
|---|---|---|
| 首次 MainLoop `07:C0BC` | 14 | 1 |
| MoreInit `07:C81D` | 23 | 20 |
| SamusInit `07:C8D1` | 30 | 27 |
| 首次 SamusIntro `07:C9D7` | 31 | 28 |
| 最后一次 SamusIntro | 467 | 465 |
| 首次 F345 | 468 | 466 |

- 相邻间隔（MoreInit→ScreenOn→SamusInit→SamusIntro）两侧同为 **5/2/1**；SamusIntro→首 F345 两侧都是 **1**。
- `$1E/$2C/$2D` 帧末表：`fceux-frame-end.tsv` / `mesen-frame-end.tsv`（#319 复核算过 sha 与逐格）。
- Mesen 帧末：f465 `$1E=08 $2C=01`，f466 `$1E=03 $2C=00`；FCEUX 帧末：f466 `08/01`，f467 `03/00`。
- 复核结论原文（#319 thread seq5）：「两侧执行 ROM 的事件次序与等待拍数完全一致，差的是起始帧计数……
  ROM 只规定 WaitNMIPass 的次数，不规定第几帧，所以不存在一边违反 ROM 逻辑。」

**裁决**：FCEUX 与 Mesen 都符合 ROM；不是「谁对谁错」，而是两种 frame 计数口径。主基准必须选与 Rust
同迭代锚的腿 ⇒ **Mesen 场景帧**。

## 2. Rust 现状即 ROM：逐帧证据（不改代码）

### 2.1 迭代语义与 ROM 的对应（asm 锚）

- `SamusInit` `07:C8D1`：写 `MainRoutine=SamusIntro($08)` + `Timer3=$2C` 后直接 `rts`
  （`refs/m1disasm/SRC/prg7_engine.asm:1971-2010`）。
- `SamusIntro` `07:C9D7`：`Timer3==0` 当拍写 `MainRoutine=3`，仍在本拍绘制（`:2186-2237`）。
- 下一拍 `GoMainRoutine 07:C114` 才分派 GameEngine→`UpdateEnemy 07:F351`（`:301-346`、`:2026`、`:2494`）。
  ⇒ ROM 硬约束：**末拍写 MR=3，下一拍才首次 F345**。

### 2.2 Rust 实测（480 帧，`analysis/verify/320/scenario-rust.sched`）

- `--trace rom --trace-out analysis/verify/320/rust-rom-trace.jsonl`（sha `d128db2e…`）：
  f451–f465 `f345=0`，**f466 `f345=1`**（首次命中），f466–f480 恒 1；`uip=1` 全程。
- 分派探针（临时 `eprintln` 加在 `crates/legacy-core/src/frame/tick.rs::game_main_routine`，已 revert；
  证据 `analysis/verify/320/dispatch-probe.txt`，sha `85152cd9…`）：
  `fc=C2 mr=08 t3=00` → `fc=C3 mr=03 t3=00`，下一拍 F345 ⇒ 与 §2.1 的「写 MR、下一拍 F345」完全同构。
- 对照 Mesen 帧末（同锚）：f465 `08/01` → f466 `03/00`，首 F345=f466；Rust 与 Mesen 的
  「写 MR=3 的拍 / 首 F345 的拍」相对关系一致；FCEUX 对应 f466/f467/f468，仅 framecount 前导差 13。

**结论**：Rust 已符合 ROM 迭代语义，**不需要改 boot/分派相位**（禁改的 +1/帧号/场景开关也无需触碰）。

## 3. 两条腿的读数（都报，不只报有利一侧）

判等口径：`$0400-$04FF`、逐帧、与 TAS 报告一致；Rust = 同输入 TAS 影片 `movies/lordtom-metroid-100p.inputlog`。

| 腿 | 2400 帧 | 6000 帧 | 整片 120540 |
|---|---|---|---|
| **Mesen（主基准）** | 0/2375，首分歧 **无**（`analysis/verify/320/mesen2400/report.json` sha `910aaa66…`） | 0/5967，首分歧 **无**（`mesen6000/report.json` sha `70af978a…`） | **未跑**：Mesen 侧没有整片 dump（另卡） |
| **FCEUX（交叉校验）** | 1912/2368，首分歧 **f1 `$0404` 128B**（`fceux2400.json` sha `21688391…`） | 5500/5956，首分歧 **f1 `$0404` 128B**（`fceux6000.json` sha `4f3a443e…`） | 119876/120332，首分歧 **f1 `$0404` 128B**（`fceux_full.json` sha `5df0c18e…`） |

> 字段名：工具输出的 `diverge_frames` 即表中「差异帧数」（如 1912/2368），`first_divergence` 是首分歧对象；
> 0 差异时 `diverge_frames=0`、`first_divergence=null`。

FCEUX 腿的差异解释（与 #318 审计 bucket 一致）：
1. **f1 `power_on_ram_init`（128B）**：`$0404/$0405/…` 各槽 `isHit/data05/data06`，FCEUX 上电填 `0xFF`，
   Rust 按 ROM 清零环/初始化序为 `0x00`。上电未初始化字节不是 ROM 定义的行为，不可作为「Rust 错」。
2. **f27 `enemy_spawn_phase`（4B）**：敌人生成相位（FCEUX f27 已 spawn，Mesen/Rust f28），非逻辑错。
3. **f467 起 `lag_phase_after_title`**：lag 帧的相位不同（FCEUX 帧计数前导/lag 口径），#319 §5 已量化。

## 4. 以后整片对拍的口径

- **主基准腿 = Mesen**：同一 TAS 输入、同一迭代锚（MainLoop/GoMainRoutine 分派次数），比较 `$0400-$04FF`。
  首分歧按帧号报，但「帧号」含义是 Mesen 场景帧。
- **FCEUX = 交叉校验腿**：只用于「另一模拟器是否也一致」的对照；其 f1 上电字节、f27 spawn、f467 lag
  相位差异**不计入 Rust 缺陷**。跨腿比较前先按 §1 锚点对齐（禁止常数平移：cputrace `f` 对场景帧的
  offset 随 lag 变化，hf1–19 差 12、hf20 起差 15）。
- **整片判定**：目前只有 FCEUX 整片 dump；Mesen 整片需另卡补（本卡不外推、不把 6000 帧当整片）。

## 5. 复现命令

```bash
# sched 由 movie_sched 从 movies/lordtom-metroid-100p.inputlog 生成（已拷副本见 analysis/verify/320/scenario-rust.sched）
# Mesen 2400 / 6000
python3 tools/tas_replay_diff.py replay --inputlog movies/lordtom-metroid-100p.inputlog \
  --frames 2400 --out analysis/verify/320/mesen2400 --allow-rust-missing
python3 tools/tas_replay_diff.py replay --inputlog movies/lordtom-metroid-100p.inputlog \
  --frames 6000 --out analysis/verify/320/mesen6000 --allow-rust-missing
# FCEUX 2400 / 6000 / 整片（dump 来自 #318）
head -c 4915200  analysis/verify/318/native120540/rams120540.bin > /tmp/fceux2400.bin
head -c 12288000 analysis/verify/318/native120540/rams120540.bin > /tmp/fceux6000.bin
python3 tools/fceux_ram_diff.py --fceux /tmp/fceux2400.bin --rust analysis/verify/317/rust/rust.state.jsonl --frames 2400  --out analysis/verify/320/fceux2400.json
python3 tools/fceux_ram_diff.py --fceux /tmp/fceux6000.bin --rust analysis/verify/317/rust/rust.state.jsonl --frames 6000  --out analysis/verify/320/fceux6000.json
python3 tools/fceux_ram_diff.py --fceux analysis/verify/318/native120540/rams120540.bin --rust analysis/verify/317/rust/rust.state.jsonl --frames 120540 --out analysis/verify/320/fceux_full.json
# Rust 的 F345 时序（480 帧）
game-shell-pc --headless --tas-sched analysis/verify/320/scenario-rust.sched --frames 480 \
  --trace rom --trace-out analysis/verify/320/rust-rom-trace.jsonl
```

## 6. 边界与未覆盖

- Mesen 整片（120540）未跑：本卡只报 2400/6000 两条腿；整片判定等 Mesen 整片 dump 卡。
- FCEUX f468 与 Mesen f467 的**槽组差异**（0/2 组 vs 1/3 组）沿用 #319 §6 的已知边界，不在本卡解释。
- 上电 RAM 字节（`$0404-$04FF` 的 128B）在真实硬件上不可复现，任何「对齐 FCEUX 上电值」的改动都不是保真，
  且会破坏 Rust 确定性（`--frames` 两次 sha 相同）。
