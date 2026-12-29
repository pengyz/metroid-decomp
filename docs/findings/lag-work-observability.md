# lag 计费可观测化：逐帧 work 分量导出（#182）

> 结论先行：`--trace lag --trace-out FILE` 现在能把**每帧工作量计费的每一项**导出成 JSONL（`base` / `columns` / 逐槽 `slots` / `enemy_total` / `total` / `FRAME_CYCLES` / `bogged`），字段与 `frame/tick.rs`、`world/room_draw.rs` 的常量同源，且**计费判定与导出来自同一次计算**。不带该参数时输出逐字节不变。

## 0. 结论表

| 项 | 读数 | 口径 |
|---|---|---|
| 导出开关 | `--trace lag --trace-out FILE`（启动参数；缺一个即 rc=2 报错） | 无 `std::env` 钩子（AGENTS.md §3.8） |
| 字段 | `frame, applied, base, columns, slots[[slot,type,cost]], enemy_total, total, frame_cycles, bogged` | `frame/tick.rs::WorkBreakdown` |
| 同源 | `account_iteration_work` 直接调用 `work_breakdown()`，bog 判定用同一 `bogged` 字段 | `frame/tick.rs`（单点实现，无并行第二份） |
| 实跑（1870 帧） | 1870 行；`applied=false` 37 行（载房窗）；`bogged=true` 0 行；`total` 最大 27400 | `/tmp/r182/lag.jsonl` |
| f1859/f1860/f1861 | 三行都是 `total=19200`（18000 + 4×300，四只 type5） | 与 #179 手算、`/tmp/r177/rust.state.jsonl` 对齐 |
| 零副作用 | 不带 trace 的 `--state-out` CSV：改前/改后 sha256 **相同**；`rust_screenshot` 产物内容 sha **相同** | §4 |
| 门禁 | `cargo test --workspace` 全绿（`rust_test_count` 1320→1327，+5 core / +2 shell）；`check` PASS24/0/3/1 | §5 |

## 1. 实现

### 1.1 legacy-core：把计费抽成可导出的结构（`crates/legacy-core/src/frame/tick.rs`）

```rust
pub struct WorkBreakdown {
    pub applied: bool,      // 载房窗（room_load_phase != 0）不计费，与旧早退同门
    pub base: u32,          // BASE_FRAME_CYCLES
    pub columns: u32,       // COLUMN_STREAM_CYCLES 或 0
    pub slots: Vec<SlotWork>, // 只含 status != 0 的槽
    pub enemy_total: u32,
    pub total: u32,
    pub frame_cycles: u32,  // FRAME_CYCLES
    pub bogged: bool,       // applied && total > frame_cycles
}
pub struct SlotWork { pub slot: u8, pub enemy_type: u8, pub cost: u32 }
pub fn work_breakdown(mem: &mut Manager) -> WorkBreakdown
```

`account_iteration_work` 改成：

```rust
let b = work_breakdown(mem);
if b.applied && b.bogged { mem.iter_bogged(1); }
```

⇒ 「导出的 total/bogged」与「真正用于 bog 的判定」是**同一份计算**，不是两份并行实现（测试 `accounting_uses_same_breakdown` 盯这一点）。

### 1.2 壳层：`--trace lag`（`crates/game-shell/game-shell-pc/src/{main,script}.rs`）

- `main.rs` 新增 `--trace <kind>` / `--trace-out <file>`：只接受 `lag`；缺任一或类型未知 ⇒ 打印错误并 `exit(2)`（不静默降级——静默会让「以为采到了」变成假证据）。
- `script.rs::run_scripted` 新增 `lag_out: Option<&Path>`：给了才创建文件，每帧 `driver.step()` 之后写一行 `lag_row(frame, &breakdown)`；`lag_row` 是手写 JSON（壳里不引入 serde）。
- 注意：`run_scripted` 只在 `--headless` 径里调用，窗口模式不受影响。

## 2. 同源映射（不新造权重）

| 导出字段 | 来源常量/函数（`crates/legacy-core/src/world/room_draw.rs`） |
|---|---|
| `base` | `BASE_FRAME_CYCLES = 18000` |
| `columns` | `COLUMN_STREAM_CYCLES = 8200`（`mem.frame_streamed` 为真时） |
| `slots[i].cost` | `enemy_frame_cost(type)`（8=300 / 9=800 / 10=600 / 其余 300） |
| `frame_cycles` | `FRAME_CYCLES = 29780` |
| `total` | `base + columns + Σcost`（饱和加） |

导出侧没有任何字面量权重；测试直接拿这些常量断言（`empty_frame_is_base_only` 用 `BASE_FRAME_CYCLES`/`FRAME_CYCLES` 而不是 `18000`/`29780`）。

## 3. 实跑（f1850–1870）

命令：

```bash
./target/debug/game-shell-pc --headless --script /tmp/tas4000.txt --frames 1870 \
  --state-out /tmp/r182/state.csv --trace lag --trace-out /tmp/r182/lag.jsonl
```

三行原文（`sed -n 1859,1862p /tmp/r182/lag.jsonl`）：

```json
{"frame":1859,"applied":true,"base":18000,"columns":0,"slots":[[0,5,300],[1,5,300],[2,5,300],[3,5,300]],"enemy_total":1200,"total":19200,"frame_cycles":29780,"bogged":false}
{"frame":1860,"applied":true,"base":18000,"columns":0,"slots":[[0,5,300],[1,5,300],[2,5,300],[3,5,300]],"enemy_total":1200,"total":19200,"frame_cycles":29780,"bogged":false}
{"frame":1861,"applied":true,"base":18000,"columns":0,"slots":[[0,5,300],[1,5,300],[2,5,300],[3,5,300]],"enemy_total":1200,"total":19200,"frame_cycles":29780,"bogged":false}
```

- 与 `/tmp/r177/rust.state.jsonl` 的活跃槽（`$6AF4` 区四只 type5）**一致**；`total=19200` 与 #179 手算逐值相同。
- 整段 1870 行统计：`applied=false` 37 行（载房窗：f481/483–487 等）；`bogged=true` **0** 行；`total` 分布最大 27400（18000+8200+2×600 或同量级组合）。
- V1 口径：`FRAME_CYCLES=29780`，本段最大 27400 < 29780 ⇒ 与「这批帧不判 lag」自洽（#179 的结论一致）。

## 4. 零副作用（改前/改后对照）

**game-shell-pc（不带 trace）**：同一脚本 300 帧、`--state-out` CSV 内容 sha256：

```
改前  1a1968827ba6408c68c0736fa548d46b60b549a4f436f597d170632379330476  /tmp/r182/before.csv
改后  1a1968827ba6408c68c0736fa548d46b60b549a4f436f597d170632379330476  /tmp/r182/after.csv
```

（改前 = `git stash` 掉本卡三个文件后重建二进制；改后 = 恢复后重建。）

**rust_screenshot（link 了 legacy-core）**：`--schedule shots_rust/_tmp_sweep_795160-1795109358_a0_r00.sched --out DIR`，两目录逐文件 sha256 全等，内容聚合：

```
改前  47af5be813dae2eaffa9ce9238a74a6fddf234e14031a2e8827bb7dbd82133f9
改后  47af5be813dae2eaffa9ce9238a74a6fddf234e14031a2e8827bb7dbd82133f9
```

> 踩坑记录：第一次聚合时把 `sha256sum *` 的输出直接再哈希，路径前缀不同导致两轮「看起来不同」；按内容（只取哈希列）重算才相等。**对照哈希时先确认两边输入文本同形**。

## 5. 门禁

- `cargo test --workspace`：全绿。新增 7 条测试（core 5：`tests_work_breakdown`；shell 2：`tests_lag_trace`）。
- `python3 gates/cli.py check` → `SUMMARY: PASS=24 FAIL=0 SKIP=3 TOLERATED=1`；`CHECK: PASS`（10.83s）。
- 唯一 WARN：`ratchet:rust_test_count 基线 1320 / 现值 1327 —— PENDING`。`data/status/baselines/` 不在本卡 writeScope（#165/#168/#176 同一先例），已在 commit 与本节登记，等 baseline 收口卡一次性上调。
- 无 `std::env` 钩子：开关是命令行参数；`gates/cli.py check` 的 `no-env-hooks` 通过。

## 6. 边界与复跑

- 改动文件：`crates/legacy-core/src/frame/tick.rs`、`crates/game-shell/game-shell-pc/src/script.rs`、`crates/game-shell/game-shell-pc/src/main.rs`、本文件。
- `tools/`、`oracle/`、`rom/`、`data/` 零改动。

```bash
# 1) 单元测试（同源 + 行格式）
cargo test -q -p legacy-core --lib tests_work_breakdown
cargo test -q -p game-shell-pc --lib tests_lag_trace

# 2) 实跑导出（任意脚本；这里用 TAS 前 1870 帧）
cargo build -q -p game-shell-pc
./target/debug/game-shell-pc --headless --script /tmp/tas4000.txt --frames 1870 \
  --state-out /tmp/r182/state.csv --trace lag --trace-out /tmp/r182/lag.jsonl
python3 - <<'PY'
import json, collections
rows=[json.loads(l) for l in open('/tmp/r182/lag.jsonl')]
print('lines',len(rows),'applied_false',sum(1 for r in rows if not r['applied']),
      'bogged',sum(1 for r in rows if r['bogged']),
      'max_total',max(r['total'] for r in rows))
PY

# 3) 零副作用（同一脚本两次跑，sha 应相等）
./target/debug/game-shell-pc --headless --script /tmp/tas4000.txt --frames 300 \
  --state-out /tmp/r182/plain.csv && sha256sum /tmp/r182/plain.csv
```

## 7. 证据指针

| 证据 | 指针 |
|---|---|
| 计费结构/单点实现 | `crates/legacy-core/src/frame/tick.rs`（`WorkBreakdown`、`work_breakdown`、`account_iteration_work`） |
| 常量来源 | `crates/legacy-core/src/world/room_draw.rs:75/79/81/85` |
| 壳层开关 | `crates/game-shell/game-shell-pc/src/main.rs`（`--trace`/`--trace-out` 解析与校验） |
| 行格式 | `crates/game-shell/game-shell-pc/src/script.rs::lag_row` + `tests_lag_trace` |
| 实跑产物 | `/tmp/r182/lag.jsonl`（1870 行）、`/tmp/r182/state.csv` |
| 上游读数 | `/tmp/r177/rust.state.jsonl`（#179 手算 19200 的同一轮） |
