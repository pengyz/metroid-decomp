# f1864「整页领先一拍」相位来源定界与最小变更

- 日期：2026-12-01
- 任务：#261（tsk_01M8QZGZC1BVMWFDEEY8KP）
- 前置：#259 已证明 f1864 的 7B 不是 `$0401` 写点 bug，而是整页跨拍（`emu f1864 == rust f1863`，256B 0B）。
- 边界：本卡只写规格，`crates/` 零改动；证据 A/B/C 分级逐条标注。

## 0. 结论

1. **「领先一拍」的起点不是 f1864，而是 f1860 的迭代尾部。** ROM 在 hf1859 启动的那次主循环迭代，世界更新（`C0BC→CB29→F345`）已在 hf1859 完成，但 `inc FrameCount`（`07:C0C5`）被 NMI1860 打断，拖到 hf1860 才执行；hf1860 **没有新的 C0BC/CB29/F345**，hf1861 起才恢复正常完整迭代。（A 级，见 §1 PC 表与 f1859/f1860/f1861 三张直采 capture）
2. **Rust 的 `main_loop_iter` 把「体（Random/CheckBankSwitch/UpdateTimer/GoMainRoutine）」与「尾（inc FrameCount + NMIStatus=0）」绑成一次调用**（`crates/legacy-core/src/frame/tick.rs:297-346`）。于是 Rust 在 f1860 同时做了「更新 + FC+1」，emu 在 f1860 只做 FC+1；从 f1860 起 Rust 的页/FC 都比 emu 多一拍，f1861 起整页对齐到 rust 前一拍。
3. **直采三帧页（`case-f1864cap`）证明：f1859→f1860 页前进（`78 6F 5A`→`78 6E 1A`），f1860→f1861 页不变（`78 6E 1A`）。** 这与 §1.2 的 PC 序一致：hf1859 的体在 f1859/f1860 之间提交，hf1860 只跑尾。最小变更不是给 `$0401` 打补丁，也不是少跑一次更新**：更新次数两侧相同（hf1859 都跑了一次）。要做的是把迭代拆成「体 / 尾」两段，并让 **尾部（inc FC）可跨帧挂起**，下一拍只跑尾、不跑新体；同时在挂起拍把对外状态按「尾执行前」发布，否则 FC 仍会早一拍。
4. 修后预测：f1860–f1865 的页与 FC 逐值对齐；f1864、f1869 的 7B 归零；首差异后移到 **f2044 12B**（#259 的独立内容差，字段见 §5）。失败形态见 §5.2。

## 1. 逐拍证据

### 1.1 页与 FC（B 级：页来自 #257 分段产物；FC 来自独立探针）

页取 **直接采到的 `analysis/traces/case-f1864cap_f0{1859,1860,1861}_f{...}.ram.hex`**（`capture` 三帧，`$0400-$04FF` 256B；`case-f1864pc2.frames.jsonl` 的 spin-exit 行缺 f1860，不能用它填这一行）与 Rust `/tmp/v257/rust.state.jsonl`（`w.iram` 偏移 `0x300..0x400`）；FC 取 `analysis/traces/case-f1864fc.frames.jsonl`（`FrameCount`，emu）与同一 Rust 状态 `zp[0x2D]`。

| f | emu 页头（Y/X/data05） | rust 页头 | emu FC | rust FC | 同帧页 | emu[f]==rust[f-1] |
|---|---|---|---|---|---|---|
| 1859 | `78 6F / 5A` | `78 6F / 5A` | 38 | 38 | 等 | — |
| 1860 | `78 6E / 1A` | `78 6E / 1A` | 38 | 39 | 等 | —（f1859 页不相等） |
| 1861 | `78 6E / 1A` | `78 6D / 5A` | 39 | 40 | 差 | **等（0B）** |
| 1862 | `78 6D / 5A` | `78 6D / 1A` | 40 | 41 | 差 | **等（0B）** |
| 1863 | `78 6D / 1A` | `78 6D / 5A` | 41 | 42 | 差 | **等（0B）** |
| 1864 | `78 6D / 5A` | `78 6C / 1A` | 42 | 43 | 差（7B） | **等（0B）** |
| 1865 | `78 6C / 1A` | `78 6B / 5A` | 43 | 44 | 差 | **等（0B）** |

`.ram` 表完整 `$0400-$04FF` 的跨拍比较在 #259 已做：f1864 vs rust f1863 = 0B、f1869 vs rust f1868 = 0B。这里补充的是 **FC 从 f1860 起就恒差 1**，页从 f1861 起才跨拍——说明「多出来的一拍」发生在 f1860 的内部（尾 vs 体），不是 f1864 的敌人写点。

### 1.2 ROM 执行序（A 级：cputrace `case-f1864pc`/`case-f1864pc2`）

`MainLoop ;07:C0BC` 的机器序（`refs/m1disasm/SRC/prg7_engine.asm:200-207`）：

```
C0BC  jsr CheckBankSwitch     ; C4DE
C0C0  jsr UpdateTimer         ; C266
C0C3  jsr GoMainRoutine       ; C114（世界更新，内部 CB29/F345）
C0C5  inc FrameCount          ; ROM 208/seed:100226 = E6 2D
C0C7  lda #0
C0C9  sta NMIStatus
C0CB  ... wait NMI
```

实测（cyc 为 CPU cycleCount，`hf` 为 harness 帧）：

| hf | 事件（cyc） |
|---|---|
| 1859 | `C0D9`55776502 → `C113`55781600 → `C0BC`55781769 → `CB29`55781986 → `F345`55781997（6 槽 F351/F3AA） |
| 1860 | `C0D9`55806285 → `C113`55810579 → **`C0C5`55810913**（只有闭尾；无 C0BC/CB29/F345） |
| 1861 | `C0D9`55836065 → `C113`55841287 → `C0BC`55841461 → `CB29`55841660 → `F345`55841671 → `C0C5`55864613 |

⇒ hf1859 的体在 NMI1860 前已完成并提交，但 `inc FC` 被 NMI 切断；hf1860 只执行了尾。ROM 在 hf1860 **没有第二次世界更新**。

### 1.3 与 #259 的关系

#259 的「整页领先一拍」结论成立，但「多跑的那一拍」在此定位为 **hf1859 体的尾部拖到 hf1860**，不是 f1864 附近发生的新更新。f1864/1869 的 7B 只是这条相位一直延续到该帧后的可见点。

## 2. Rust 对照

`crates/legacy-core/src/frame/tick.rs:297-346 main_loop_iter` 的顺序：

```
random_numbers
check_bank_switch
update_timer
go_main_routine          // = ROM C114，世界更新
[title_chain_iter 分支]
frame_count += 1         // = ROM C0C5
nmi_status = 0
```

它没有「体 / 尾」状态，也无法表示「体已提交、尾尚未执行」。`crates/legacy-core/src/frame/engine.rs:232-247` 的 tick 只区分 `in_span`（整拍不跑）与正常（整拍跑 `main_loop_iter`）；因此只要该拍不是 span，就必然体+尾一起完成。

## 3. 最小变更规格（伪代码）

### 3.1 状态

在 `Manager` 增加两个字段（命名可调）：

```rust
pub enum IterPhase { Body, TailPending }
pub struct Manager {
    // ...
    pub iter_phase: IterPhase,       // 默认 Body
    pub tail_due_frame: Option<u64>, // 仅调试/断言用
}
```

### 3.2 拆分 `main_loop_iter`

```rust
fn main_loop_body(mem: &mut Manager) {
    random_numbers(mem);
    check_bank_switch(mem);
    update_timer(mem);
    go_main_routine(mem);          // C114
}

fn main_loop_tail(mem: &mut Manager) {
    frame_count += 1;              // C0C5
    nmi_status = 0;                // C0C9
}
```

### 3.3 tick 调度（engine）

```rust
// 每 tick：
if mem.iter_phase == TailPending {
    // 上一拍体已提交、尾未跑：本拍只补尾，然后按“尾前状态”导出快照
    export_state_before_tail(mem);   // 见 3.4，必须在 FC+1 之前
    main_loop_tail(mem);
    mem.iter_phase = Body;
    return end_of_tick_gate(...);
}

// 正常体
main_loop_body(mem);

// 体是否跨过帧预算？判据用既有周期模型：
//   body_cycles（这次 main_loop_body 的实测/估算）
//   + tail_cycles（inc+sta，固定 ~20 clc）
//   > FRAME_CYCLES - NMI_OVERHEAD
// 若超，体已提交但尾本帧不跑：
if overrun_at_tail(mem) {
    mem.iter_phase = TailPending;
    return end_of_tick_gate(...);   // 不 inc FC、不清 NMIStatus
}
main_loop_tail(mem);
```

要点：
- **不能**把整拍跳过（#245 的 E1 就是整拍跳/整拍跑，仍 117/600）。
- **不能**在体前 inc FC（#245 的 E2 已否证：首差异回 f484）。
- 判据必须来自**周期模型**（`FRAME_CYCLES`/实际 cycle 计量），不能按帧号/房间/敌人特判；具体用现有 `frame/cycles.rs` 还是新增实测探针，由实现卡定。

### 3.4 对外状态发布（否则 FC 仍差 1）

emu 的采样点是 **NMI 入口（`spin-exit`）**：hf1860 的 `C0C5` 在 NMI 之后执行，所以 f1860 导出的 FC 是 38（尾前）；hf1861 采样时 FC=39。Rust 的 `--state-out` 在 tick 尾导出，若尾在本 tick 执行就会得到 39。

因此 `TailPending` 被置位的那一拍，**状态导出必须发生在 `main_loop_tail` 之前**（或导出器在 `iter_phase==TailPending` 时用 `fc_before_tail` 覆盖 `$2D`）。实现上有两种等价落法：

- A：`engine.tick` 在体后返回「体后/尾前」快照，尾改为下一拍开头执行；
- B：`state-out`/比较器读到 `iter_phase==TailPending` 时，导出 `FC-1` 的投影值。

推荐 A（引擎内自洽），B 只作为工具侧兜底。必须在实现卡的单测里断言：`TailPending` 拍导出的 `$2D` 等于体尾前的值。

## 4. 验收与可证伪判据

### 4.1 修后期望（逐帧）

- f1860：页 = 现 rust f1860，FC=38；
- f1861：页 = 现 rust f1860（不前进），FC=39；
- f1862：页 = 现 rust f1861，FC=40；
- f1864：`emu f1864` 与 rust 同帧 256B **0B**；f1869 同样 0B。
- 首差异后移到 **f2044**，12B：`$0401`60/61、`$0405`24/88、`$0411`217/218、`$0415`94/30、`$0420`216/217、`$0421`167/168、`$0425`93/29、`$042A`0/3、`$0431`89/90、`$0435`88/24、`$0445`19/83、`$0455`83/19。

### 4.2 失败形态

- 若 f1860 页前进（出现新 F345 的页效果）⇒ 体又被跑了一次，调度写错。
- 若 f1860 FC=39 ⇒ 尾仍在同拍执行/导出器没取尾前值。
- 若 f1861 页前进 ⇒ 下一拍没有只跑尾，而是又跑了体。
- 若 f1864 仍 7B 但 f1860–63 全对 ⇒ 还有第二个独立相位源，需按 §1 的 PC 表继续找。
- 若 f2044 也归零 ⇒ f2044 只是本条相位延后，不是独立内容差；此时 42 族统计需重算。

## 5. 边界与分级

- A：§1.2 的 PC/cyc 序列、ROM 字节序（`C0BC/C0C5/CB29/C0D9/C113` 与 `E6 2D`）；§1.1 的跨拍 0B（#259 已做）。
- B：FC 从 f1860 恒差 1 与「Rust 体尾原子」的因果；`overrun_at_tail` 用哪套周期模型；`export_state_before_tail` 的具体落点（引擎 vs 导出器）。
- C：不排除另有第二个相位源；f2044 的 12B 是否有独立根因未定（本卡不覆盖）。
- 本卡不修改 `crates/`、不新增工具；`check PASS24/0/3/1`。
