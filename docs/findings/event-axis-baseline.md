# 事件轴整片基线（#539）

> 口径：`tools/event_axis.py`（#534/#538），判等单位 = 段（InArea 值）；段内逐帧比 `$0400-$04FF` 256B。
> 吸收集由 `tools/phase_profiles/crawler-phase-v3.json` 驱动（boot_prefix / crawler_move_gate_phase /
> post_crawler_clamp_phase / crawler_vertical_beat_phase），吸收帧从 compared/diverge 扣除并在 `skipped` 显式计数。
> 整片用离线产物，**未重跑 Oracle**。

## 1. 输入与命令

```bash
# 2400 帧：FCEUX rams（离线）+ Rust 状态（#538 同 run）
python3 tools/event_axis.py \
  --emu-rams /tmp/o538b/run1/rams.bin \
  --rust-states /tmp/r538/rust.state.jsonl \
  --start 28 --end 2400 --segments builtin \
  --profile tools/phase_profiles/crawler-phase-v3.json \
  --csv /tmp/ea539-2400.csv --json /tmp/ea539-2400.json

# 整片 120540 帧：离线产物（#519 整片 run）
python3 tools/event_axis.py \
  --emu-rams /tmp/r519_full/emu-traces/run1/rams.bin \
  --rust-states /tmp/r519_full/rust.state.jsonl \
  --start 1 --end 120540 --segments auto \
  --profile tools/phase_profiles/crawler-phase-v3.json \
  --csv /tmp/ea539-full.csv --json /tmp/ea539-full.json
```

输入指纹：FCEUX rams 2400 行行 sha `0cb28d59…`（#538 记录）；整片 `rams.bin` 236 MiB/120540 行、
`rust.state.jsonl` 2.4 GiB，产物与 #519 整片 run 同目录。

## 2. 2400 帧（`--start 28`，1 段）

| 段 | InArea | 窗口 | compared | diverge | 首分歧 | skipped（原因） |
|---|---|---:|---:|---:|---|---|
| S2 | 0x00 | [28,2400] | 2322 | 1877 | f515 `$0440` 1B | 51：no_rust 11、profile:boot_prefix 4、crawler_move_gate_phase 9、post_crawler_clamp_phase 6、crawler_vertical_beat_phase 21 |

profile 命中 40 帧，全部为分歧帧；compared 2322 = 2362（帧轴 compared）− 40。

## 3. 整片 120540 帧（auto 切段 = 10 段）

| 段 | InArea | 窗口 | compared | diverge | 首分歧 | skipped（原因） |
|---|---|---:|---:|---:|---|---|
| S1 | 0xFF | [1,19] | 0 | 0 | — | 19：no_key 12、no_rust 7 |
| S2 | 0x00 | [20,31295] | 31200 | 30759 | f486 `$0440/$0441/$044A` 3B | 76：no_rust 62、profile:boot_prefix 5、crawler_move_gate_phase 9 |
| S3 | 0x11 | [31296,62271] | 0 | 0 | — | 30976：no_key 30951、no_rust 25 |
| S4 | 0x14 | [62272,78016] | 0 | 0 | — | 15745：no_key 15691、no_rust 54 |
| S5 | 0x11 | [78017,91781] | 0 | 0 | — | 13765：no_key 13729、no_rust 36 |
| S6 | 0x10 | [91782,91811] | 0 | 0 | — | 30：no_key 30 |
| S7 | 0x00 | [91812,93786] | 1975 | 1975 | f91812 118B（`$0400` 起） | 0 |
| S8 | 0x12 | [93787,106558] | 0 | 0 | — | 12772：no_key 12739、no_rust 33 |
| S9 | 0x10 | [106559,112655] | 0 | 0 | — | 6097：no_key 6077、no_rust 20 |
| S10 | 0x13 | [112656,120540] | 0 | 0 | — | 7885：no_key 7860、no_rust 25 |

**卡面写「11 段」，实际 emu 侧 InArea 在整片只切出 10 段**（#527 十段骨架是 2400 窗；整片按 `auto`
以 `$74` 变化切换，首段 0xFF 是开机态）。段数差异如实记录，不补造第 11 段。

## 4. 不可比段的根因（A 级读数）

S3–S6、S8–S10 的 `no_key` 不是缺数据，而是 **InArea 两侧不等**：

| 帧 | emu `$74` | Rust `$74` |
|---|---:|---:|
| 31296（S3 起） | 0x11 | 0x00 |
| 40000 | 0x11 | 0x00 |
| 62272（S4 起） | 0x14 | 0x00 |
| 91812（S7 起） | 0x00 | 0x00 |
| 106559（S9 起） | 0x10 | 0x00 |
| 120540（S10 末） | 0x13 | 0x00 |

Rust 侧 `$74` 在 f486 之后恒为 0x00：与帧轴首分歧（f467 门/区切换）同源——区切换未在 Rust 侧完成，
所以「按 InArea 分段」的事件轴只能在两段 area0（S2/S7）内比较。这是本卡最重要的交叉对账结论。

## 5. 与帧轴交叉对账

| 口径 | 窗口/起点 | compared | diverge | 首分歧 |
|---|---|---:|---:|---|
| 帧轴（release 报告 `report.json`） | 2400、`--start 28` | 2362 | 1917 | f484 `$0405` 10B |
| 事件轴（本卡，profile 吸收） | 2400、`--start 28` | 2322 | 1877 | f515 `$0440` 1B |
| 帧轴（`/tmp/r519_full/report.json`） | 120540、`--start 1` | 120278 | 119827 | f1 `$0404` 128B |
| 事件轴（本卡） | 120540、`--start 1` | 33175（S2+S7） | 32734 | f486（S2）/ f91812（S7） |

差异解释：
- 2400 两口径 compared 差 **40 帧**、diverge 差 **40 帧**，正好等于 profile 吸收的 4+9+6+21；首分歧由
  f484（帧轴）右移到 f515（事件轴），因为 f484–f489（clamp 6）与 f491–f511（beat 21）被吸收。
- 整片帧轴首分歧 f1 `$0404` 128B 是开机写面；事件轴在 S1 因 InArea/no_rust 全部跳过，故首个「可比较」
  分歧是 S2 的 f486（3B）——两者不是同一定义域，数字不可直接相减，只能按段对账。
- S7（f91812 起）两侧回到 area0，事件轴重新可比，首分歧 118B，与帧轴整片 119827 个分歧帧中的后半段一致。

## 6. 结论（T1/T2/T3）

- **T1（通关）**：本卡不改通关判据；整片 T1 结论仍引 #472：混沌段不可通关验证，本基线只给对拍读数。
- **T2（事件轴主判据）**：事件轴已能出基线，但目前只有 S2/S7 可比较；其余 7 段因 Rust InArea 停在 0
  而整段不可比。要恢复整片可比较，前置是修区切换（与 #467 门/区首分歧同源），不在本卡边界。
- **T3（帧轴诊断）**：帧轴仍是当前唯一整片可用的诊断口径；事件轴数字与帧轴逐段对齐（2400 差 40 帧 =
  profile 吸收集），没有独立分歧来源。

## 7. 边界与复现

- 只写本文件；未改 `tools/`、`crates/`、`data/`、门禁。
- 产物：`/tmp/ea539-2400.json|.csv|.out`、`/tmp/ea539-full.json|.csv|.out`（不入库，命令见 §1 可复算）。
- `gates/cli.py check`：PASS25/FAIL0/SKIP3/TOL1。
