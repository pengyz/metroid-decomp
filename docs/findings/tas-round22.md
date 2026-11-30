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
2. span 分支结构上不跑世界更新：`crates/game-core/src/frame/engine.rs:239-247`（`iter_span_left -= 1` 后直接 `end_of_tick_gate`）。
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
cargo build -q -p game-core --bin rust_screenshot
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

`crates/game-core/src/enemy/slot_cycle.rs::tests_span_slot_update`（2 条，lib 1232 passed）：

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
