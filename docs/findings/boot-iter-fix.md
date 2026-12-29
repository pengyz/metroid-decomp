# boot 迭代计数修正（#339）：frame/ 写面内无解，需要 title 等待点接线

> 任务：#339　日期：2026-12-03　证据：A=实测　B=归因
> 写面：`crates/legacy-core/src/frame/` + 本文件 + `analysis/verify/339/`

## 0. 结论

1. 复现成立：首 GE 处 Rust `$2D`=195（奇）、FCEUX=184（偶），差 **+11**；f468 首残 8B（emu468↔rust467）。
   证据沿用 #338 `analysis/verify/338/{fceux,rust}_boot_iterations.tsv`。
2. 在 frame/ 内做了最小尝试：把「title 链续段拍（`title_chain_iter && iter_gates 空`）不自增 `$2D`」
   加进 `main_tick_iter` 尾（不改全局语义、无帧号/奇偶特判）。**实测无效果**：
   首 GE `$2D` 仍 195、f468 仍 8B、600 帧分歧 126/600（基线 1917/2362 口径下这一窗同量级，
   `analysis/verify/339/r600-nogate.json`）。
3. 原因（B）：多出来的 11 次自增发生在 **title 例程体内部等待（NmiYield/SpinWait）的拍**上；
   这些拍在 `main_loop_iter` 里 `title_chain_iter` 不成立（`title_cursor` 为 0 或 0xFF），
   判据拿不到「本拍是等待不是新迭代」的信息。该信息当前只存在于
   `crates/legacy-core/src/title/bridge.rs`（`ShellCall::NmiYield` 与 `title_no_return` 消费点）。
4. 因此 **只在 `crates/legacy-core/src/frame/` 内无法实现 #338 规格 §4.2**；需要把
   `crates/legacy-core/src/title/`（至少 `bridge.rs`）加入写面，在 `dispatch_title` 的
   `step.shell` 含 `NmiYield`/等价等待时置 `title_no_return`（现有消费点 `tick.rs:338` 已认该旗）。

## 1. 本轮尝试（已回滚，代码零改动）

`frame/tick.rs` 尾部改：

```rust
if title_chain_iter && !mem.iter_gates.is_empty() {
    mem.iter_span_fc = true;
} else if title_chain_iter && !mem.title_no_return && !mem.fc_inced_this_tick {
    // #339：title 续段拍不算新迭代（不回写全局 $2D）
} else if !mem.title_no_return && !mem.fc_inced_this_tick {
    mem.write_ram(FRAME_COUNT, mem.read_ram(FRAME_COUNT).wrapping_add(1));
}
```

600 帧实测（`--start 28 --emu fceux`，`/tmp/r339a`）：

| 读数 | 改前 | 改后 |
|---|---:|---:|
| 首 GE `$2D` | 195 | 195 |
| emu468↔rust467 | 8B | 8B |
| emu467↔rust466 | 0B | 0B |
| 分歧帧 | 132/571?（见基线窗） | 126/600 |

（两窗宽度不同，均按比较帧数记录；关键量是首 GE `$2D` 未变。）
回滚后 `crates/` 零改动。

## 2. 下一步（二选一，需 PMO 定）

- 甲：把 `crates/legacy-core/src/title/` 加入 #339 写面，按 #338 §4.2 在 `NmiYield` 处置
  `title_no_return`；预期首 GE `$2D`=184。**但注意**：#336 已实测「首 GE 置 184」使 L4 66/172，
  #339 只翻 F3AA 奇偶也 91/172 —— 若 L4 基线仍锚 Mesen（首 GE `$2D`=196），修成 184 后
  L4 判据大概率不成立；建议同时启动甲/乙裁定（重录 L4 基线 vs 放弃奇偶对齐）。
- 乙：承认 frame-only 无解，本卡按否证收，转「title 等待点接线 + L4 基线甲乙」新卡。

## 3. 复跑命令（QA 要求）

```bash
# 600 帧尝试（补丁生效时；当前 HEAD 已回滚）
python3 tools/tas_replay_diff.py replay \
  --inputlog movies/lordtom-metroid-100p.inputlog --frames 600 --start 28 \
  --emu fceux --allow-rust-missing --out analysis/verify/339/r600

# 2400 基线（当前 HEAD，crates 零改动）
python3 tools/tas_replay_diff.py replay \
  --inputlog movies/lordtom-metroid-100p.inputlog --frames 2400 --start 28 \
  --emu fceux --allow-rust-missing --out analysis/verify/339/base2400
python3 tools/fceux_compare.py \
  --emu-frames analysis/verify/339/base2400/emu-traces/frames.jsonl \
  --rust-states analysis/verify/339/base2400/rust.state.jsonl --start 28 --end 2400

# L4（当前 HEAD 应为 171/172；l4-xor.json 是 F3AA 奇偶补丁生效时的产物）
python3 tools/l4_diff_run.py run-all --allow-dirty
```

口径说明：`analysis/verify/339/l4-xor.json`/`r2400` 是**补丁生效时**抓的；当前 HEAD 复跑 L4 应为
171/172、2400 首分歧 f467 `$0405` 5B（QA 对影已实测）。

## 4. 产物

- 本轮 600 帧：`/tmp/r339a/{report.json,emu-traces/frames.jsonl,rust.state.jsonl}`（analysis 外，未入库）。
- 基线证据：#336 的 `analysis/verify/339/{base2400,r2400,cmp.json,l4-xor.json}`（本目录，已在 #339 提交中）。
