# span 帧 FC 相位：#245 规格的实现结论与 checkpoint 设计（#246）

日期：2026-11-30。任务：`tsk_01M8NW2GM8FG08K8ZGWSQS`（#246）。
依据：`docs/spec/fc-span-timing.md`（#245，已验收）。

**结论：按 #245 规格，本卡不做 `crates/` 改动。** 规格 §4 明确禁止三种朴素修复（span 内调 `world_update_only`、span 内临时改 `FrameCount`、复用整个 `main_loop_iter`），并要求先完成「`F345` 入口 checkpoint/resume」设计；规格同时写明「本卡不落任何 crates 改动；#246 应停在设计」。本文补齐设计、复现读数与下一步探针。

## 1. E1 在干净树的复现（本卡自测）

HEAD `8a0f6bbf` 干净树上按 #243 首版形态（span 分支补 `world_update_only` + `pending_fc_inc` 在 tick 首兑现）实测：

| 跑 | 命令/产物 | 结果 |
|---|---|---|
| E0 基线 | `/tmp/r243base`（600 帧） | 0/584 分歧 |
| E1 | `/tmp/r243b`（600 帧） | 首分歧 f484 `$0405` 12B（emu0/rust64，bit6 六槽反相），117/584 |
| E1 整片 | `/tmp/r243a`（2400 帧） | 首分歧 f484 `$0405` 12B，1757/2368 |

与 #245 §2 的 E1 一致；E2/E3（压缩 FC 到 210）的 6B 槽4 X 40/41 由 #245 实测（A），本卡不重复。

## 2. 无法用 FC 单点闭合的原因（引用 #245 结论）

- `UpdateEnemy_UpdateEnData05Bit6`（07:F3AA）与 `CrawlerAIRoutine_ShouldCrawlerMove`（07:F852）在同一次世界更新里都读 `$2D`，但需要的值不同（bit6 要 210、移动门要 211）⇒ 二者不能同时由同一 FC 值满足。
- 根因是**入口级重入**：emu 的 span 是同一 `GoMainRoutine` 被 `WaitNMIPass` 暂停后继续；在 span 帧重跑一次 `UpdateWorld` 会重跑移动/转向/外角检查。

## 3. checkpoint/resume 设计（B 级，待探针升 A）

目标：span 帧不重跑入口，而是从暂停点继续同一次世界更新，并让每个读点看到 emu 同一 hf 的 `$2D`。

### 3.1 状态

在 `Manager`（`frame/` 内）保存：

- `world_ckpt: WorldCheckpoint`，字段 `phase: WorldPhase`（`Idle`/`AllEnemies`/`EnemySlots`/`Collision`/`Hud`/`Done`）、`slot: u8`（下一个待处理槽）、`fc_at_resume: u8`（恢复时读到的 FC，仅用于断言）；
- `world_ckpt_pending: bool`（本次 tick 是 span tick、应 resume 世界更新）。

### 3.2 暂停点（与 UpdateWorld 结构对齐）

`crates/game-core/src/world/update.rs::update_world` 当前顺序：`UpdateAllEnemies` → 碰撞 → HUD 等。span 帧需要「每帧只推进一段」：

1. 第一次调用（f482）设 `phase=AllEnemies, slot=0`，执行 `UpdateAllEnemies`（该函数内部按槽循环）；
2. 第二次（f483）从 `slot` 继续，完成后 `phase=Collision` 等后续段；
3. span 排空帧（f484）不再 resume，回到正常 `main_loop_iter`。

> 该拆分需要把 `world/update.rs` 与 `enemy/slot_cycle.rs` 的函数内部循环暴露为「可暂停」接口（或把 `UpdateAllEnemies` 的槽循环上移到 `frame/engine.rs`）。这两处**不在 #246 写面**（`frame/engine.rs`、`frame/tick.rs`、`docs/findings/tas-round22.md`），需 PMO 扩写面或另开卡。

### 3.3 FC 语义

- resume 时**不**改 `FrameCount`；`F3AA` 读 `$2D` 的现值（f482/f483=210，f484 不再 resume）；
- `F852` 移动门只在 `all_enemies` 段结束时读一次，且此时仍为 210（与 emu 的 211 差 1）——这是需探针确认的关键：若 emu 在同一 hf 内先读 210 再读 211，则 checkpoint 应把「移动门」放在 resume 完成后的正常迭代里（f484）执行。

### 3.4 逐帧预期（判据，#245 §5）

| 帧 | F345 | F351 | F3AA | F37F | bit6 六槽 | 说明 |
|---|---|---|---|---|---|---|
| f482 | 1 | 6 | 6 | 2 | `[0,1,0,1,0,1]` | resume 段 1，FC=210 |
| f483 | 1 | 6 | 6 | 2 | `[0,1,0,1,0,1]` | resume 段 2，FC=210 |
| f484 | 1 | 6 | 6 | 2 | 与 emu f484 同相 | 正常迭代，FC=211 |

## 4. 下一步探针（升 A 的必需证据）

按 #245 §4 的判据，在真实 emu 上打点（不改仓库代码）：

- `F3AA` 入口：读 `$2D`、写 `$0405+slot*16` 的 bit6；
- `F852` 入口：读 `$2D`、返回的移动门；
- `F345`/`F351` 入口：记录 hf 与 `$2D`；
- 判据：若同一 hf 内 `F3AA` 读到 210 而 `F852` 读到 211 ⇒ checkpoint/「更新跨过 FC 增量点」成立（A），否则差异在移动/外角检查内部，需要拆 `CrawlerInside/OutsideCornerCheck`。

工具：`tools/scenario_run.py run <scenario>`，场景加 `watch_range 002d` 与 `cputrace`（hf 粒度），脚本窗口取 f480–f486。

## 5. 边界与结论

- `crates/` 零改动（`git status` 仅本文件；实验补丁未落树）。
- 本卡实现判据（600 帧 0 分歧、f482/f483 计数与 bit6 同对、2400 帧首分歧仍 f1904）在 checkpoint 落地前**不可达**；按 #245 §4「#246 应停在设计」执行。
- 建议 PMO：把 #246 收口为设计交付（本文件），另开「world/ 可暂停接口」实现卡（写面含 `world/update.rs`、`enemy/slot_cycle.rs`），再做整片双腿。
