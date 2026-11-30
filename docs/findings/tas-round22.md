# #226 f1904 槽 4/5「生成时序」实现：span 帧补更新的否证

> 卡：#226（tsk_01M8N6ERR0XK2A4ZFNAM48）
> 规格：#225 `docs/spec/f1904-spawn-timing.md`（rev7，C5 被否证；根因方向 C3）
> HEAD：`72297828`（工作树另有他人未跟踪/暂存文件，本卡只写本文件）
> 结论：**按 #225 §3「span 帧补跑敌更新」盲改会引入更早的首分歧，属否证交付**（PMO thread seq5：若 span 帧是「部分跑」就按否证交，另开规格卡）。

## 0. 结论

1. **Rust 的 span 帧清单（探针实测，27 拍）**：`f2, 5, 21–27, 482, 483, 672–674, 947, 948, 1136, 1137, 1309, 1310, 1572–1574, 1901, 1902, 2253, 2254`。其中 f1901/f1902 与 emu 的 `data05` bit6 翻转帧（1901、1902）**恰好重合**，f1903 不是 span（Rust 该帧照常跑主循环体）。
2. **span 分支当前确实不跑任何世界更新**（`crates/game-core/src/frame/engine.rs:239-247`：`iter_span_left -= 1`，随后直接 `end_of_tick_gate`），这是代码结构事实，不需要靠 state 行推。
3. **实验：给 span 帧补 `update_all_enemies` 反而更坏**。
   - 改法：`enemy/slot_cycle.rs` 新增 `update_enemies_during_span()`（内部就是 `update_all_enemies`），`engine.rs` 的 span 分支调用它。
   - 结果（同一 schedule + 同一 lag 表、2400 帧）：首分歧从 **f1904（4B）前移到 f3（3B）**：
     `$0415/$0435/$0455` emu=`00` vs rust=`40`（boot span f2/f5 上就多翻了一次 bit6）。
   - f1904 的差从 4B 变成 **7B**（多出 `$0405/$0421/$0425`）。
   ⇒ 「span 帧一律补跑敌更新」不是 ROM 行为：boot span（f2/f5/21–27）与 gameplay span（1901/1902）不能同一处理，且 f1903（非 span）本身就要跑更新。
4. **因此本卡不改任何 crates 代码**，把 `$0431` 的 4B 留在 f1904，并按 #225 §5 的 B 级待钉项交回：需要一张规格卡先钉「哪些 span 帧 ROM 真的跑 `UpdateAllEnemies`、跑哪些槽/哪些子步」，再开实现卡。

## 1. 探针方法与产物（可复跑）

临时探针（跑完已 `git checkout` 复位，未入库）：

- `crates/game-core/src/frame/engine.rs` span 分支加 `eprintln!("PROBE span tick f={} left={}", …)`；
- `crates/game-core/src/enemy/slot_cycle.rs` 的 `update_enemies_during_span` 入口加一行 `eprintln!("PROBE span enemy update …")`；
- 命令与产物：

```bash
cargo build -q -p game-core --bin rust_screenshot
target/debug/rust_screenshot --schedule /tmp/r208-on/scenario-rust.sched \
  --state-out /tmp/r226-probe.jsonl 2>/tmp/r226-probe.log
grep -c 'PROBE span tick' /tmp/r226-probe.log       # 27
grep 'PROBE span tick' /tmp/r226-probe.log | head   # f2/5/21…
```

实验版读数：`/tmp/r226-after.jsonl`（带 lag 表）+ 与 emu `$0400-$04FF` 逐字节比：

```bash
target/debug/rust_screenshot --schedule /tmp/r208-on/scenario-rust.sched \
  --lag-oracle tools/lag_oracle/lag-frames-full-gameplay.json \
  --state-out /tmp/r226-after.jsonl
```

对照（未改代码，带表）：`/tmp/r226-before.jsonl`，首分歧 f1904 `$0431` 4B（emu `77 5A 58 18` / rust `78 1A 18 58`）。

## 2. 改前必红（#224 守卫，实测两次输出）

当前登记 = f1904，守卫对未改代码是绿（登记与实况一致）：

```
计算首分歧: f1904 $0431 emu=119 rust=120 diff_bytes=4
PASS ✓ 首分歧与登记一致（tools/tas_expectations.json）
rc=0
```

把「期望」设成修复后的目标（f1905）即红（这就是本卡要消掉的失败）：

```
计算首分歧: f1904 $0431 emu=119 rust=120 diff_bytes=4
FAIL ✗ 首分歧与登记/报告不一致：
  - frame: 期望 1905 实际 1904
rc=1
```

命令：

```bash
python3 tools/tas_firstdiv_guard.py \
  --report /tmp/r208-on/report.json \
  --emu /tmp/r208-on/emu-traces/tas-lordtom-metroid-100p-2400.frames.jsonl \
  --rust /tmp/r226-before.jsonl --expect tools/tas_expectations.json
```

## 3. 为什么「span 帧补更新」不能照抄

| 帧 | emu 槽4/5 data05 | Rust span？ | 说明 |
|---:|---|---|---|
| 1900 | 58/18 | 否 | 正常帧 |
| 1901 | 18/58 | **是** | 翻转，与 span 重合 |
| 1902 | 58/18 | **是** | 翻转，与 span 重合 |
| 1903 | 58/18 | 否（主循环照跑） | 不翻转 ⇒ Rust 若在 span 只补 1901/1902 也必须保证 1903 不多翻 |
| 1904 | 58/18（生成后保留） | 否（表跳过） | 4B 首分歧帧 |

⇒ 「span 帧跑/不跑」不足以决定行为：1903 是普通帧但不翻转（emu 停拍），1901/1902 是 span 且翻转。补更新必须同时满足「1903 不翻」，这不是在 span 分支加一次 `update_all_enemies` 能表达的。

## 4. 边界与遗留

- 未改 `crates/`、未改 `tools/tas_expectations.json`；首分歧仍是 f1904 `$0431` 4B。
- 未做：2400 首分歧不前移的验证（因为否证交付，没有可交付的修复）；#225 §5 的「span 帧具体跑哪些子步」仍是 B 级，需要逐帧 `UpdateAllEnemies` 入口探针（NMI/cycle 级）先钉。
- boot span 与 gameplay span 必须分开处理：本卡实验已证 boot span 上补更新会把首分歧推到 f3。
