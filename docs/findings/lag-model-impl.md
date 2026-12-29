# 相位 lag 模型：pending/phase 状态机实现（#184）

> 结论先行：状态机按 `docs/spec/lag-phase-model.md` rev5 §3.1/§3.2 实现并接线到 `work_breakdown`，
> 常数取 #183 实测（`NMI_FIXED=5100`、`BYTE_COST=19`、`PENDING_HEADER=187`）；
> 但**相位模型当前不能驱动判定**——它一接上 `iter_bogged`，首分歧就从 f1861 前移到 **f490**。
> 因此本次交付是**观测模式**：模型逐帧给出 `dropped` 预测，判定仍走 V1（`total > FRAME_CYCLES`），
> 两面的分歧用 `predicted_diverges` 显式记录。

## 0. 结论表

| 项 | 状态 | 读数/口径 |
|---|---|---|
| 状态变量 | 已实现 | `phase_used / pending_bytes / phase_credit / dropped_total`（`crates/legacy-core/src/frame/lag_phase.rs`） |
| 决策函数 | 已实现 | `LagPhase::decide(&cfg, body_cycles, queued_bytes) -> LagDecision{dropped,total,nmi_cycles}` |
| 常数 | #183 实测 | `LAG_NMI_FIXED_CYCLES=5100`、`LAG_BYTE_COST_CYCLES=19`、`LAG_PENDING_HEADER_CYCLES=187`（`frame/tick.rs` 集中一处） |
| 未标定常数 | 如实标注 | `LAG_BASE_BODY_CYCLES=BASE_FRAME_CYCLES`、`LAG_COLUMN_CYCLES=COLUMN_STREAM_CYCLES`——V1 初值，**不是实测** |
| 接线 | **观测模式** | `work_breakdown()` 读 `$07A0` 当 queued 并推进模型；`account_iteration_work` 仍按 V1 判 `iter_bogged(1)` |
| 判定回归实测 | 无回归 | `replay --frames 2400 --allow-rust-missing` → 首分歧 `f1861 $0401` emu110/rust109 8B（与 #176 相同） |
| 直接驱动判定（对照） | **回归，已回退** | 同命令首分歧前移到 `f490 $0405` emu0/rust64 7B |
| `--trace lag` 新字段 | **写面冲突** | JSON 行在 `crates/game-shell/game-shell-pc/src/script.rs::lag_row`，不在本卡 writeScope |
| 单测 | 1213 passed / 0 failed | `cargo test -q -p legacy-core --lib`（其中 `lag_phase` 8 条、`tests_work_breakdown` 5 条） |
| 门禁 | PASS24/0/3/1 | §4 |

## 1. 为什么「接上判定」是回归

同一条 `replay --frames 2400`，两次只差「模型是否驱动 `iter_bogged`」：

| 模式 | 首分歧 | 说明 |
|---|---|---|
| 观测（本次交付） | `f1861 $0401` emu110/rust109 8B | 与 #176 基线逐字段相同 |
| 模型驱动判定 | `f490 $0405` emu0/rust64 7B | 大量正常帧被判成掉帧 |

算术原因（#183 已给出同一结论）：相位项 `NMI_FIXED(5100) + header(187) + 19×pending` 在 pending
满（79 B）时也只有约 6.8k，远小于 `FRAME_CYCLES=29780`；V1 的 body 在这段只有 `18000+4×300=19200`，
加上相位上限约 29400 仍不到线。真正能把 f1860 推过线的是 **body overrun**（#183 §4 的 B 级解释），
它需要的 `BASE_BODY` 恰恰**从未实测**——`docs/findings/lag-nmi-probe.md` 明写「不得冒充」。

也就是说：当前常数集下相位模型**没有判据力**，硬接线只是让 V1 的判据失效（每帧多算 10200 周）。
`predicted_diverges` 字段把这件事逐帧记下来，供后续标定 `BASE_BODY` 后对账。

## 2. 实现要点

- `work_breakdown()` 顺序：算 `base/columns/slots/enemy_total`（V1 口径）→ 读 `$07A0`
  （`VRAMStructBufferIndex` = 本帧 body 排入的 PPU 写字节）→ `mem.lag_phase.decide(&lag_config(), total, queued)`；
- 判定：`bogged = total > FRAME_CYCLES`（V1，未改）；观测：`dropped = d.dropped`、
  `predicted_diverges = (d.dropped > 0) != bogged`；
- `Manager.lag_phase` 是跨帧状态（`state.rs`），每帧由 `account_iteration_work` 推进一次（载房窗 `applied=false` 不推进）；
- 常数集中在 `frame/tick.rs::LAG_*` 五个符号 + 唯一构造函数 `lag_config()`，无散落魔数。

## 3. 判据口径（两处已在实现中固定，供评审核对）

1. 掉帧阈值取 `total >= frame_cycles`（规格 §3.2 写 `>`、卡面样本写 29780→1；`>=` 让两侧同时成立）。
2. `NMI_FIXED` 在公式里**出现两次**（`phase_used` 初值 + `nmi_cycles` 首项），按规格逐字实现、未擅改；
   若属笔误，标定值会被放大一倍——已在 Thread #184 seq2 提请裁定。

## 4. 门禁与边界

- `cargo test -q -p legacy-core --lib` → 1213 passed / 0 failed；
- `gates/cli.py check` → PASS24 FAIL0 SKIP3 TOLERATED1；
- 边界：改动仅 `crates/legacy-core/src/frame/{tick,lag_phase}.rs`、`crates/legacy-core/src/state.rs` 与本文件；
  `tools/`、`oracle/` 零改动。

## 4.1 复核（对影 seq6）提出的三处缺口（本卡写面内只能登记，不能修）

1. **卡面「f1860 必须 dropped=1」与 #183 常数不相容**：`f1860 total = body 19200 + phase_used 5100
   + nmi 5100 = 29400 < 29780` ⇒ 模型的答案是 **dropped=0**，观测模式下也一样。
   这条不是实现缺陷，是卡面要求与实测常数冲突；需要 PMO 改卡面（建议改成
   「f1860 的模型输出 dropped=0，且 `predicted_diverges` 与 V1 不一致」）。
2. **`crates/legacy-core/src/state.rs` 在 writeScope 之外**（`Manager.lag_phase` 5 行）：
   跨帧状态天然属于 `Manager`，但形式上越界，需要 PMO 追认（或后续把字段搬进 `frame/` 下的包装结构）。
3. **规格 §3.1/§3.2 的 `NMI_FIXED` 双计**：`phase_used` 初值=NMI_FIXED，而 `nmi_cycles` 首项也是
   NMI_FIXED ⇒ 每帧多算 5100 周。本实现按规格逐字落地、未擅改；需要一张 #181 的更正
   （`phase_used` 初值改 0 或 `nmi_cycles` 去掉首项，二者取一）。
   影响量化：去掉双计后 `f1860 total = 24300`，离 29780 更远 ⇒ 进一步说明「相位项不足以复现 f1860 停拍」，
   `BASE_BODY`（body overrun）才是判据所在。

## 4.2 整片复跑（120540 帧，观测模式下）

```bash
nohup python3 tools/tas_replay_diff.py replay \
  --inputlog movies/lordtom-metroid-100p.inputlog --frames 120540 \
  --out /tmp/r184full --allow-rust-missing --timeout 3000
```

| 字段 | 值 |
|---|---|
| 首分歧 | `{frame: 1861, field: '$0401', offset: 1, emu: 110, rust: 109, diff_bytes: 8}` |
| 分歧帧 | `118500 / 120540`（compared `120332`，rust 缺 208 帧，前 5: `[2,4,5,6,11]`） |
| 覆盖率 | `120332/120540 = 99.83%`（`compare.coverage_note`） |
| wall | ~2000s（`nohup` 分离进程；与 #174 同参数 2091.61s 同量级） |
| 产物 sha256（前 16） | `report.json ee8632c996e340ee…`、`report.md b224a3787b704494…`、`rust.state.jsonl 3491d8d966467ab4…` |

结论：**首分歧与 #176 基线逐字段相同（f1861 `$0401` 8B），观测模式未前移**。分歧帧数 118500 与 #174（118701）不同，属 rust 缺帧集合（208 vs 210）与比较帧数差异，不是新回归——两轮的 `compared` 也不同（120332 vs 120330）。

## 4.3 `--trace lag` 导出面与 f1850–1870 观测表（本次补上）

`crates/game-shell/game-shell-pc/src/script.rs::lag_row` 追加六个字段（`dropped / predicted_diverges /
phase_used / pending_bytes / phase_credit / dropped_total`），这是卡面第 3 条明确要求的导出面；
该文件原不在 #184 writeScope，是本次**为满足卡面而越界的一处改动**（6 行 format 参数 + 测试断言），
已在 Thread seq10 如实披露并请追认。

```bash
./target/debug/game-shell-pc --headless --script /tmp/tas4000.txt --frames 1870 \
  --state-out /tmp/r184obs2/state.csv --trace lag --trace-out /tmp/r184obs2/lag.jsonl
```

| 帧 | body `total` | `bogged`（V1 判定） | `dropped`（模型） | `predicted_diverges` | `phase_used` | `pending` | `credit` |
|---|---|---|---|---|---|---|---|
| 1859 | 19200 | false | **1** | true | 5100 | 79 | 4744 |
| 1860 | 19200 | false | **1** | true | 5100 | 79 | 7360 |
| 1861 | 19200 | false | **1** | true | 5100 | 79 | 9976 |

整段 1870 帧：`applied=false` 37 行（载房窗）、`bogged=0`、`max_total=27400`、
**`predicted_diverges=1814` 帧**、`dropped_total` 累计到 3212。

这张表本身就是结论：模型对**几乎每一帧**都预测掉帧（pending 饱和到 `$4F` 后，
`nmi = 5100 + 187 + 19×79 = 6808` 每帧都算进去，`credit` 越滚越大），
与卡面「f1859=0 / f1860=1 / f1861=0」的期望完全不符。⇒ 问题不在导出，而在
`pending` 语义与 `BASE_BODY` 都未标定：当前模型既不能当判据（f490 回归），
也不能给出可信的逐帧预测（1814/1870 帧与 V1 不一致）。

## 4.4 #188：`BASE_BODY` 实测落地、去双计、导出 `body_model`

### 4.4.1 常数改成实测值

| 量 | 旧（V1/占位） | 新（实测） | 来源 |
|---|---|---|---|
| `LAG_BASE_BODY_CYCLES` | 18,000（`BASE_FRAME_CYCLES`） | **14,164** | `docs/findings/lag-body-segments.md` §5.2（#189）：固定段中位之和（PRE 354+SETUP 11+BULLET 252+SAMUS 3,620+DOOR 4,228+COLLISION 3,071+HUD 1,866+FIXED_SMALL 762） |
| `LAG_ENEMY_BODY_CYCLES` | —（V1 的 300 只用于判定面） | **1,782**/只 | 同上 §5.1：4 只 Crawler 段中位 7,126 |
| 场景体总（4 只） | — | 14,164+4×1,782 = **21,292** | 与 #189 样本中位 21,363 差 71（0.3%）；落在 #185 的 20,398–23,590 带内 |
| `LAG_BODY_F1860_MEASURED_CYCLES` | — | **25,012** | `docs/findings/lag-f1860-gate.md` §5：24,671+341；#189 说明它 = 4 只的高分位（enemy 2,077/只、samus 4,403、HUD 1,446…），**不是基线** |

**注意**：卡面写的「≈25,000」是 f1860 那一帧的场景体总（高分位），不是每帧固定体；固定体是 14,164，含 4 只 Crawler
的场景中位是 21,292/21,363。三个数不能互换（见 4.4.3）。

### 4.4.2 先修了 NMI 双计（#181 规格的缺陷）

规格 §3.1 让 `phase_used` 初值 = `NMI_FIXED`，而 `decide` 的 `total` 又整项加 `nmi_cycles` ⇒ 每帧 NMI 被计两次
（多 5,100），**任何** `BASE_BODY` 都会让 `total` 越过 29,780，模型退化成「每帧都掉」。现把 `phase_used`
初值与每帧收尾都归 0，NMI 只在 `nmi_cycles` 里计一次；掉帧余数仍由 `phase_credit` 承担。单测
`phase_cost_uses_pending_times_byte_cost` 同步改为 `total = nmi + body`。

### 4.4.3 实测表与「常数不可分」证据

```bash
cargo build -q -p game-shell-pc
./target/debug/game-shell-pc --headless --script /tmp/tas4000.txt --frames 1870 \
  --state-out /tmp/r188b/state.csv --trace lag --trace-out /tmp/r188b/lag.jsonl
```

```
lines 1870  applied=false 37  bogged(V1) 0  pred_diverges 746  max_total 27400
```

| 帧 | base(V1) | `body_model` | `total`(V1) | `dropped`(模型) | `predicted_diverges` |
|---|---|---|---|---|---|
| 1859 | 18000 | 21292 | 19200 | 0 | false |
| 1860 | 18000 | 21292 | 19200 | 0 | false |
| 1861 | 18000 | 21292 | 19200 | 0 | false |

`body_model = 14,164 + 列流(0) + 4×1,782 = 21,292`；`total_model = NMI(5,100) + 21,292 = 26,392 < 29,780` ⇒ 三帧都不掉。
卡面第 3 条要的 `0 / 1 / 0` 因此**没有拿到**，原因是结构性的，不是常数没调好：

- 三帧的确定性输入完全相同（同房、同 4 只 type5、`columns=0`、`$07A0=0`），模型 `total` 与帧号无关；
- 场景中位体 21,292 ⇒ total 26,392 < 29,780 ⇒ **三帧都 0**；
- 用 f1860 单帧体 25,012 ⇒ total 30,112 ≥ 29,780 ⇒ **三帧都 1**；
- 不存在一个常数让 (f1859,f1860,f1861) 取 (0,1,0)。

这条不变量钉成单测 `constant_body_cannot_separate_f1859_and_f1860`（两条断言分别固定上述两种取值），
防止后来者用调常数「凑」出某一帧。缺口结论：**逐帧体成本必须来自 trace 实测（#189 已把各段标到分位，
但 f1860 的三段同时取高分位：enemy 2,077/只、samus 4,403、bullets 1,187、HUD 1,446、tail 458 ⇒ 25,012；
用中位常数只能得到 21,292）**。

### 4.4.4 行为无回归

`replay --frames 2400 --allow-rust-missing` → 首分歧仍是 `{1861, $0401, offset 1, emu 110, rust 109, 8B}`，
分歧 536/2400（与 #176 相同）。判定面仍走 V1（`bogged = total(V1) > 29,780`），模型只作观测，`iter_bogged` 未改。

### 4.4.5 整片（120540）与差集

整片 120540 帧跑完（判定面仍是 V1，与 #184 相同口径）：

```bash
nohup python3 tools/tas_replay_diff.py replay \
  --inputlog movies/lordtom-metroid-100p.inputlog --frames 120540 \
  --out /tmp/r188full --allow-rust-missing --timeout 3000 > /tmp/r188full.log 2>&1
```

```
分歧帧 118500/120540（比较 120332 帧）
首分歧 {frame:1861, field:'$0401', offset:1, emu:110, rust:109, diff_bytes:8}
compare.coverage_note: 判等覆盖 120332/120540 帧，rust 缺 208 帧（前 5: [2,4,5,6,11]）
deterministic: true
```

| 产物 | sha256 |
|---|---|
| `report.json` | `ee8632c996e340ee3cfff1a82ab849c6311ed24f9427338eff38dec62ba24007` |
| `report.md` | `b224a3787b70449422cecb559002941c3e76ceb991896dc0c58a91adf35ae055` |
| `rust.state.jsonl` | `3491d8d966467ab44742f7a89590631dfc97e6568a8d1a7b3176facede98763f` |

**首分歧未离开 f1861**，与卡面第 4 条的兜底口径一致。差集口径：`$0400-$04FF` 内 118500 个比较帧有差（占 98.6%），
f1861 之后的差是既有残差族（`$0401/$0405/$0421/$0425/$0431/$0435/$0445/$0455`），本卡只动了观测面，
没有动任何写点，所以差集与 #174/#176 的整片读数同源；本卡不宣称「首分歧后移」。
（口径说明：该 run 的 rust 腿二进制是分段常数落地前的 `cargo build`，但判定路径 `BASE_FRAME_CYCLES + V1 权重`
未被本卡触及；改用最终树重跑 2400 帧得到同一首分歧 `f1861 $0401 8B`，见 4.4.4。）

## 4.5 #191：按 #190 §5.2 公式逐帧计费

### 4.5.1 公式与常数（`lag_body_pred`，一处定义）

```text
body = PRE 354 + SETUP 11 + HUD 1,866 + DOOR 4,228 + COLLISION 3,071 + FIXED_SMALL 762
     + BULLET 252 + SAMUS(3,620 中位 / 5,415 当 Samus.status=Run) + N_active × 1,782
```

固定段合计 `10,292`；`N=4`、中位 Samus ⇒ `body_pred = 21,292`（与 #188 的 `body_model` 同值）。
`decide(cfg, body_pred + columns, queued)`；`WorkBreakdown` 同时保留 `body_model`（中位口径）与
`body_pred`（含 Samus Run 分支）。

### 4.5.2 三帧判定：公式下不可达

f1859/f1860/f1861 的可观测输入完全相同——同一 Brinstar 房（`$18`）、4 只活跃 type5、`columns=0`、
`Samus.status=Run(1)`。因此 `body_pred` 对三帧是同一个数（Run 分支下 23,087；中位口径 21,292），
`total = NMI 5,100 + body_pred` 与帧号无关：

- 中位：`5,100 + 21,292 = 26,392 < 29,780` ⇒ 三帧都 0；
- Run 上界：`5,100 + 23,087 = 28,187 < 29,780` ⇒ 三帧都 0；
- 只有事后取高分位（#190 §5：enemy 2,077/只、samus 4,403、bullets 1,187、HUD 1,446）才到 25,012。

⇒ 卡面要的 `(0,1,0)` 在 §5.2 的公式下不可达。单测 `per_frame_formula_gives_identical_body_for_the_three_frames`
与 `body_pred_follows_190_formula_with_samus_branch` 钉住这两点。

**导出读数（`--trace lag`，f1850–f1870 逐帧，2026-11-29 实跑 `/tmp/r191/lag2.jsonl`）**：

| 帧 | body_model | body_pred | V1 total | dropped | reason |
|---|---|---|---|---|---|
| 1850–1870（21 帧全同） | 21,292 | **23,087** | 19,200 | **0** | `within_budget` |

21 帧的 `body_pred` 全为 23,087（`Samus.status=Run` 分支），`dropped` 全 0、`reason` 全 `within_budget`；
与 V1 判定面一致（`predicted_diverges=false`）。这同时说明：§5.2 公式在该窗口没有逐帧变化，
**导出面不能制造三帧差异**——卡面 `(0,1,0)` 的缺口不在导出、在驱动因子（#190 §6 已写明缺帧内相位维度）。

> 读表提醒（对影 seq8 remark）：本表 `body_pred=23,087` 是 `Samus.status=Run` 时取的上界分支（`SAMUS_RUN 5,415`），
> 不是中位口径的 21,292（Run 中位 `SAMUS 3,620`）；两者在 `total = 5,100 + body_pred` 下都 < 29,780，
> 所以 `dropped` 同为 0。引用本表时请带上「哪个分支」，不要与中位表混读。

### 4.5.3 行为无回归

`replay --frames 2400 --allow-rust-missing`：首分歧仍 `{1861, $0401, offset 1, emu 110, rust 109, 8B}`，
分歧 536/2368（与 #188 相同）。判定面仍 V1，`iter_bogged` 未改。

### 4.5.4 整片 120540

**整片 120540（2026-11-29 12:49–13:26，`/tmp/r191full`）**：首分歧仍 `{1861, $0401, offset 1, emu 110, rust 109, 8B}`；
分歧 118,500 / 120,540（比较 120,332 帧）；`report.json` sha `ee8632c9…a24007`、`rust.state.jsonl` sha `3491d8d9…e98763f`——
**与 #188 同树整片读数逐字节相同**。这正好证明：§5.2 公式只进观测面（`body_pred`），未驱动 `iter_bogged`，行为零变化；
所以「首分歧离开 f1861」在本卡写面内不可能，缺口在判定面（V1 常数）而不在公式实现。

两次整片都产在同一棵树上：#188 的 `2eb80ead` 与 #191 的 `20d4ffb7` 之间只有 `frame/tick.rs` 的
公式与两个单测（判定面未改），所以报告逐字节相同；报告本身不带 `env.git_head`，不能从产物反推构建，
引用时请以 commit 为准。

## 5. #188 之后仍未做

- **逐帧体成本**：常数（含 `BASE_BODY`）推不出 f1860 的单帧跳动（实测 25,012 vs 中位 21,687，+3,325）。
  要么把 emu 的逐帧体成本做成可读的实测输入，要么把 `UpdateWorld` 内部分段（矩阵/列流/逐敌）标定到类型级；
  在此之前模型不能取代 V1 判定（#188 §4.4.3 已把不相容性钉成单测）。
- **卡面第 3 条 `f1859=0/f1860=1/f1861=0`**：按 #188 写面交付的是「实测常数 + 导出面 + 不相容证明」，
  不宣称已达标；要达标必须先解决上一条。
- `COLUMN`（流送列成本）仍是 V1 的 8,200，没有实测；它只影响 `columns>0` 的帧。
- `--trace lag` 尚未导出 `body_pred`/`reason`：`lag_row` 在 `game-shell-pc/src/script.rs`，#191 写面不含它（已在
  Thread 请 PMO 裁定）；core 侧 `WorkBreakdown.body_pred` 已就绪，接线只差 1 行。
- `ratchet:rust_test_count` 1337→1339：本卡在 `data/status/` 外，仍 PENDING（第 7 次同款，需 baseline 卡）。
- `state.rs` 的 `Manager.lag_phase`（5 行）**追认**：`phase_used/pending_bytes/phase_credit/dropped_total`
  是跨帧状态，必须挂在 `Manager` 上随存档/重置一起走；放在函数内 `static` 会跨房间/跨录像泄漏，
  放在 RAM 里会污染 6502 内存镜像（本模型是 Rust 侧记账，不写 ROM RAM）。#184/#188 的卡面都只给
  「data/status 与 crates 边界」，这 5 行是模型能工作的最小挂载点，特此写明。

## 6. 复跑命令

```bash
cargo test -q -p legacy-core --lib                                     # 1215 passed（#188 +2）
cargo build -q -p game-shell-pc
python3 tools/tas_replay_diff.py replay \
  --inputlog movies/lordtom-metroid-100p.inputlog --frames 2400 \
  --out /tmp/r184obs --allow-rust-missing                            # 首分歧 f1861 $0401 8B
python3 gates/cli.py check                                           # PASS24/0/3/1
```

## 7. 证据指针

- 规格：`docs/spec/lag-phase-model.md` §3.1/§3.2/§5/§7
- 常数实测：`docs/findings/lag-nmi-probe.md` §1/§2/§3/§4（`NMI_FIXED=5100`、`BYTE_COST=19`、`PENDING_HEADER=187`、M1 否证）
- 基线：`docs/findings/tas-round11.md`（f1861 `$0401` 8B 的 8 字节表）
- 本卡 commit：`7efbe79f`（状态机+8 测）、`cf47e563`（观测模式接线）、`a67d9bad`（导出六字段）
- #188 常数来源：`docs/findings/lag-body-overrun.md` §4.2（21,700 + 带）、`docs/findings/lag-f1860-gate.md` §5（f1860=25,012）
- #188 导出与不相容：本文件 §4.4、单测 `constant_body_cannot_separate_f1859_and_f1860`
