# #226 f1904 槽 4/5「生成时序」实现：补算实测无效（否证交付，rev2）

> 卡：#226（tsk_01M8N6ERR0XK2A4ZFNAM48）
> 规格：#225 rev7 `docs/spec/f1904-spawn-timing.md`（C3=span 帧世界更新缺失，B 级）
> HEAD：`3b240351`（基线上）；本文件随 rev2 更新
> 结论：**按 #225 §3 的「gameplay span 补敌人更新」实测会让首分歧前移**（f1904→f484），
> 故不落该实现；这是 QA seq7「若前移就贴读数，那才算补算无效的否证」所指的否证路径。

## 0. 结论（rev2 更正 rev1）

1. **Rust span 帧清单（探针，干净代码 + lag 表，2400 帧）**：
   `f2, 5, 21–27, 482, 483, 672–674, 947, 948, 1136, 1137, 1309, 1310, 1572–1574, 1902, 1903, 2165, 2166, 2346, 2347`。
   （rev1 写的 f1901/f1902 是**实验版带 `update_enemies_during_span` 时的帧号**；干净版是 f1902/f1903。rev1 的偏差已在此更正。）
2. span 分支结构上不跑世界更新：`crates/legacy-core/src/frame/engine.rs:239-247`（`iter_span_left -= 1` 后直接 `end_of_tick_gate`）。
3. **补算实测（两版，都退回）**：
   - 版 A（所有 gameplay span 补 `update_all_enemies`）：首分歧 **f1904 4B → f484 12B**；
   - 版 B（只在该迭代第一个 span tick，`iter_span_left==2` 时补）：首分歧 **f484 10B**。
   - 两版都**前移 1420 帧**，命中验收条款 3 的「不得前移」⇒ 判为无效。
4. **前移的现场**（`$0435/$0445`，emu vs 版 A）：emu f482 已翻转（`40/1A`），而 Rust 的 f484 主循环又翻一次（`00/5A`）——Rust 的 30fps 动画标相位与 emu 在 f482–f484 差一帧；补算把 f482 的翻转补上后，f484 就多翻一次 ⇒ **残差是每敌动画定时器/FC 相位，不是「span 帧漏跑世界更新」**。
5. **不落实现的理由**：任何把首分歧从 f1904 前移到 f484 的改动都是回退；本卡按否证交，建议 PMO 另开一张「enemy data05 bit6 / FC 相位 vs span」规格卡（本卡 §4 给判据）。

## 1. 探针（先钉）

临时 eprintln（跑完 `git checkout` 复位，未入库）：

- `frame/engine.rs` span 分支打印 `frame_index / MainRoutine / iter_span_left / iter_gates`；
- 命令：

```bash
cargo build -q -p legacy-core --bin rust_screenshot
target/debug/rust_screenshot --schedule /tmp/r208-on/scenario-rust.sched \
  --lag-oracle tools/lag_oracle/lag-frames-full-gameplay.json \
  --state-out /tmp/r226-probe3.jsonl 2>/tmp/r226-probe3.log
```

- 读数：boot span `f2/f5`（MainRoutine `00`）、`f21–27`（MainRoutine `02`）；gameplay span 全部 `MainRoutine=03`。
- gameplay 段内：`f482 left=2 gates=[0]`、`f483 left=1 gates=[]`、`f1902 left=2 gates=[0]`、`f1903 left=1 gates=[]`。

## 2. 版 A：所有 gameplay span 补算

```rust
if self.mem.read_ram(crate::ram_map::MAIN_ROUTINE) == 3 {
    crate::enemy::slot_cycle::update_enemies_during_span(&mut self.mem);
}
```

读数（`/tmp/r226-spanall.jsonl` 与 `/tmp/r208-on/emu-traces/*2400.frames.jsonl` 逐字节比）：

```
首分歧: f484，12B：$0405 $0415 $0425 $0435 $0440 $0441 $0445 $044A $0450 $0451 $0455 $045A
```

## 3. 版 B：只在第一个 span tick 补算

```rust
if mr == 3 && self.mem.iter_span_left == 2 { update_enemies_during_span(..); }
```

读数（`/tmp/r226-spanfirst.jsonl`）：

```
首分歧: f484，10B（比版 A 少 $044A/$045A）
```

两版共因：f482 是 span（emu 该帧翻 `$0435/$0445`），补算后 Rust 在 f482 也翻；但 Rust f484 的主循环更新**又翻一次**（`$0435` 从 `40` 回到 `00`），而 emu f484 保持 `40` ⇒ 前移。

## 4. 结构测试（清单第 4 条，落在写点）

`crates/legacy-core/src/enemy/slot_cycle.rs::tests_span_slot_update`（2 条，lib 1232 passed）：

1. `slot4_bit6_follows_frame_count_parity`：FC 0→1 时槽 4 的 `$0405` bit6 必须翻转（`update_en_data05_bit6`，asm `07:F3AA`）；
2. `slot5_bit6_shares_same_write_path`：槽 5 同一写点、公式 `((x>>4)^FC)&1` 的 bit0。

这两条钉住「槽 4/5 在该帧更新」的**唯一写点**；span 分支本身只是调用方。补算实现没入库，因此没有把「所有 span 都更新」钉成契约。

## 5. 改前必红（#224 守卫）

```
python3 tools/tas_firstdiv_guard.py \
  --report /tmp/r208-on/report.json \
  --emu /tmp/r208-on/emu-traces/tas-lordtom-metroid-100p-2400.frames.jsonl \
  --rust /tmp/r226-before.jsonl --expect tools/tas_expectations.json
# → 计算首分歧: f1904 $0431 emu=119 rust=120 diff_bytes=4
# → PASS ✓ rc=0
```

```
# 期望设成 f1905 即红
# → FAIL ✗ frame: 期望 1905 实际 1904，rc=1
```

## 6. 边界与遗留

- `crates/` 只加了 2 条结构测试（`enemy/slot_cycle.rs` 的 `tests_span_slot_update`）；`frame/` 无改动；`tools/tas_expectations.json` 未改（首分歧仍是 f1904）。
- 未做 2400「不前移」的通过验证——因为交付是否证，补算版读数已贴（前移 f484），可作为后续卡的反例锚。
- 后续卡建议判据（给规格卡用）：`$0435/$0445` 的 30fps 翻转相位在 f482–f484 与 f1895–f1908 两段都对齐后，再看 f1904 的 4B 是否消失；单独补 span 帧的敌更新不能改变相位。

## 7. 应答 QA seq8：停拍窗不是统一的「2 帧错位」，而是按槽不同（新证据）

QA seq8 提出「emu 停拍窗 1903–1904 vs Rust span 窗 1901–1902 ⇒ 窗整体前移 2 帧」。我逐帧拉 emu
`/tmp/r208-on/emu-traces/tas-lordtom-metroid-100p-2400.frames.jsonl` 的 `w.ens`（`$0400` 页）
核对三个槽的 `data05`（bit6=可见闩）：

| 帧 | 槽0 `$0405` | 槽4 `$0435` | 槽5 `$0445` | Rust span |
|---|---|---|---|---|
| 1900 | 5A | 58 | 18 | |
| 1901 | 1A | 18 | 58 | |
| 1902 | 5A | 58 | 18 | **span** |
| 1903 | 5A | 58 | 18 | **span** |
| 1904 | 5A | 58 | 18 | |
| 1905 | 1A | 58 | 18 | |
| 1906 | 5A | 58 | 18 | |
| 1907 | 1A | 58 | 18 | |

停拍窗（bit6 不翻）逐槽不同：

- 槽 0：**1903–1904**（1905 恢复翻转）；
- 槽 4：**1902 起连续**（到 1907 仍未恢复）；
- 槽 5：**1903 起连续**（到 1907 仍未恢复）。

Rust span 窗是 `1902/1903`（§1 探针）。所以：

1. 对槽 0，Rust span 窗比 emu 停拍窗早 1 帧（不是 2 帧）；
2. 对槽 4，Rust span 窗正落在 emu 停拍窗起点（1902）内，并不「错位」；
3. 对槽 5，span 帧 1902 该翻（emu 1902 翻），1903 起才是停拍。

⇒ 「把 span 窗整体前移 2 帧」的判据在槽 4/5 上**不成立**（前移会把 1900/1901 的翻转也吃进
span，而 emu 那两帧在翻）；槽 0 的偏移只有 1 帧，且槽 0 的停拍与槽 4/5 不同时。这支持结论
「残差是每槽动画定时器/`data05` bit6 相位」，而不是「span 窗统一错位」。

可执行的后续判据（替代「窗前移 2 帧」）：

- 若按槽标定：把各槽的「该槽 bit6 停拍窗」与 Rust span 对齐后逐槽比，槽 4 应在 1902 停、
  槽 5 应在 1903 停、槽 0 应在 1903 停——任一槽的停拍窗与 Rust span 不一致，才能归因到 span；
- 若仍要统一窗口：须先证明「三个槽停拍窗逐帧相同」，本表已证不同 ⇒ 统一窗外移在本 trace 上
  必把某一槽的翻转吃错。


---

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

`crates/legacy-core/src/world/update.rs::update_world` 当前顺序：`UpdateAllEnemies` → 碰撞 → HUD 等。span 帧需要「每帧只推进一段」：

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
