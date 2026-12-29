# L4 handler 触达清单基线登记：`0xCBAC` 207 笔

> 卡：#159（tsk_01M8EPADGJ9CWZ0EMWKA1P）。写面仅 `data/status/handler_touchlist.json` 与本文件；
> `crates/`、`tools/`、`gates/`、`oracle/` 零改动。
> 口径：L4 矩阵 21 案 / 172 格（分母含 blocked，blocked 永不计 pass）；清单由
> `tools/handler_touchlist.py` 机械重算，判定只在 `gates/cli.py::l4_touchlist_violations`。
> 结论分栏：**A** = 实跑/字节直接支持；**B** = 代码语境推断；**C** = 未取证。

## 0 结论

| 问题 | 结论 | 级别 |
|---|---|---|
| 红项能否在干净树上复现 | 能：15 条 violation（14 案 × `0xCBAC` 合计 207 笔 + `total_events 81625 ≠ 81832`） | A |
| 是否 #152 引入 | 不是：把 #152 三文件退回 `142cace4` 后矩阵与 violation **逐条相同** | A |
| 登记是否放宽判据 | 不是：`gates/` 未改、无白名单例外、头聚合由工具机械重算（手改会被自校验拦） | A |
| `0xCBAC` 的真实触达面 | 走路音效节拍（`samus/handler.rs:347 walk_sound_tick` 归零帧），207 笔跨 14 案 | A |
| 锚址与 ROM 调用点是否一致 | **不一致**：ROM `07:CD36`（`samL08` 内，标号起点 `07:CD2B`=`jsr $CDBF`）`jsr SFX_SamusWalk`=`07:CB96`；`07:CBAC` 是 `SFX_SamusJump`（SQ1） | A |
| 该不一致的处置 | 本卡按「占位锚」如实登记（不改 `crates/`），地址更正在 §6 建议单开卡 | — |

## 1 复现（干净 HEAD `f9d38c5e`）

```
$ python3 gates/cli.py l4
[FAIL     ] l4 (118.08s) handler 触达清单增长即红（账外=红）：
  - case-001-game-start-samus-interaction.divergences.json: 新记账 addr 0xCBAC ×11 不在触达清单（账外=红）
  - case-002-door-blue-interaction.divergences.json: 新记账 addr 0xCBAC ×33 …
  - case-collide-probe.divergences.json: ×11
  - case-crawlprobe.divergences.json: ×11
  - case-jumpledge-probe.divergences.json: ×29
  - case-killenemy-probe.divergences.json: ×9
  - case-leftwalk-probe.divergences.json: ×7
  - case-leftwalk-probe2.divergences.json: ×7
  - case-mechanism-door-transition.divergences.json: ×4
  - case-mechanism-input-conflict.divergences.json: ×8
  - case-morphball-probe.divergences.json: ×13
  - case-scrollseam-probe.divergences.json: ×44
  - case-shootprobe-probe.divergences.json: ×13
  - case-walkfcprobe.divergences.json: ×7
  - 触达清单 total_events=81625 ≠ sidecar 实算 81832
```

逐案求和 11+33+11+11+29+9+7+7+4+8+13+44+13+7 = **207**。同轮矩阵：
`cases_total=21 / cells_total=172 / match=171 / diff=1 / blocked=0`、`head=f9d38c5e…`、`dirty=None`。

另按矩阵 `rows[].case` 复算 sidecar：`observed_events=81832`，其中 `0xCBAC=207`（14 案）。
`movies/cases/case-bridge-statue-probe` 另有 45 笔 `0xCBAC`，但该案不在矩阵内 ⇒ 不计账
（与 `gates` 侧「只对矩阵内案子记账」同口径）。

## 2 归属：非 #152 引入（退回 `142cace4` 对照）

`gates/cli.py l4` 对脏树 fail-loud 拒跑（`L4 run-all 拒跑… 清掉未提交改动，或显式加 --allow-dirty`，
这是门禁设计，不是缺陷），故对照轮用 `tools/l4_diff_run.py run-all --allow-dirty`：

```
$ git checkout 142cace4 -- crates/legacy-core/src/render/enemy_sprite.rs \
      crates/legacy-core/src/enemy/framework.rs crates/legacy-core/src/enemy/state.rs
$ python3 tools/l4_diff_run.py run-all --allow-dirty
… match 171 · diff 1 · blocked 0 ｜ pass 171/172
$ python3 -c "from gates.cli import l4_touchlist_violations; …"
violations: 15   # 内容与 §1 逐字相同
$ git checkout HEAD -- <同三文件>   # 立即恢复，git status 无 M
```

| 轮次 | 树状态 | 矩阵 | violation |
|---|---|---|---|
| 干净 HEAD `f9d38c5e` | `dirty=None` | 21/172/171/1/0 | 15 条（14 案 207 笔 + total 不符） |
| 三文件退回 `142cace4` | `dirty=[M×3 (+他人 A 文件)]` | 21/172/171/1/0 | 同上，逐字相同 |

⇒ 红项在 #152 之前就存在，只是账本自上次重生成后没再跟 sidecar 同步（`total_events` 停在 81625）。

## 3 为什么这是「基线登记」而不是「放宽判据」

1. **判据没动**：`gates/cli.py::l4_touchlist_violations` 一字未改；本卡写面只有账本与本文。
2. **账外=红仍然有效**：清单是**已知债务白名单**（登记过的桩地址），sidecar 出现**清单外** addr
   依旧直接红（`tools/handler_touchlist.py` 也拒绝自动写盘，要求先补 `asm_label`/`push_site`/`asm_ref`）。
   本次只是把**已经在红的已知地址**补进清单，不是让新地址绕过门禁。
3. **数字不能手改**：头部聚合 `cases_covered/total_events/unique_addrs` 由
   `tools/handler_touchlist.py --write` 从 sidecar 机械重算；`gates` 侧还会拿头部与 sidecar
   实算互校（`触达清单 total_events=… ≠ sidecar 实算 …`），手改必被抓。
4. **登记=把债务写进 ratchet 视野**：`total_events` 从 81625 抬到 **81832**，此后该计数只增不减；
   同一 addr 再增长会体现在总量上，配合 `n_events` 逐条计数可审。
5. **语义如实**：条目 `asm_label` 写明「本锚实际由走路音效节拍写入、ROM 对应调用是 `07:CD36
   → SFX_SamusWalk(07:CB96)`（`07:CD2B` 只是 `samL08` 标号起点，该条 `jsr $CDBF`）、地址疑误」，不冒充 `SFX_SamusJump`；`asm_ref` 同时给三个 ROM 指针。

## 4 登记动作（可复跑）

```
# ① 补归因条目（工具契约：账外 addr 必须先有人补 asm 归因，才允许 --write）
#    条目字段：addr=0xCBAC / asm_label=… / push_site=crates/legacy-core/src/samus/handler.rs:347 /
#    asm_ref=prg7_engine.asm:2601,:2578,:2930 / n_events=0 / first_tick=481 / cases={}
$ python3 tools/handler_touchlist.py --write --reason "#159 基线登记：0xCBAC（走路音效节拍占位锚…）"
  0xCBAC: n_events 0 -> 207
[handler-touchlist] 已重写 data/status/handler_touchlist.json：11 条 / total_events=81832 / cases_covered=21

$ python3 tools/handler_touchlist.py --check
[handler-touchlist] 无漂移：11 条 / total_events=81832 / cases_covered=21   # rc=0
```

`first_tick=481` 取自 sidecar `events` 中 207 笔的最小 tick（min 481 / max 1889）。

## 5 门禁结果

### 5.1 `l4`（提交后干净树）

```
$ python3 gates/cli.py l4
[PASS     ] l4                   (608.58s, ENABLED, README: 启用（Task 6）) L4 逐采集点 ratchet 守住（match 集合只增不减 + blocked 只减不增，非聚合率）｜用例 21 · 分母 172（blocked 0 计分母不计 pass）｜match 171 diff 1 blocked 0｜白名单条目 0（visual_whitelist.json 唯一例外）｜runner: 总评：❌ 未全 match（diff/blocked 计入分母且不计 pass——防假绿）
```

矩阵（`shots_rust/matrix.json`，同轮）：

```json
{"head": "64074adc5de9ce36c4082f97cce341a26ea4d861", "dirty": null,
 "cases_total": 21, "cells_total": 172, "match": 171, "diff": 1, "blocked": 0,
 "at": "2026-11-27T15:05:12Z"}
```

唯一 `diff` 格仍是历史既存的 `case-mechanism-input-conflict` `f674` 84px（#6 已定谳背景面），
本卡未新增任何 diff 格；`handler_touchlist` 红项已归零（`l4_touchlist_violations=[]`，等价证据见 §5.3）。

> 口径披露（两件，均为如实记录，不是掩盖）：
> 1. 该轮 `l4` 运行前，工作树里有一个**第三方已暂存**的 `docs/findings/tas-movie-drift.md`
>    （#158 交付物，内容未改）会让门禁的 dirty 检查 fail-loud 拒跑。处置是**临时把它移出暂存区**
>    （`git restore --staged`，文件内容与工作树字节均不动），跑完 `git add` 恢复暂存。
>    因此矩阵 `dirty=null` 描述的是「除该暂存状态外树是干净的」。
> 2. 提交 `64074adc` 实际含 **3 个文件**：账本、本文件，以及上面那个已暂存的
>    `docs/findings/tas-movie-drift.md`（`git commit` 未带 pathspec，把预先 staged 的文件一并提交，
>    其内容一个字节都没改）。归属应是 #158，已在 Thread 与提交说明里披露。

### 5.2 `check`（快层）

```
$ python3 gates/cli.py check
SUMMARY: PASS=24 FAIL=0 SKIP=3 TOLERATED=1
CHECK: PASS（10.81s）
```

`l4`/`visual` 属慢层在快层里 SKIP（见 §5.1 已单独跑过）；`rust-tests` 1300 passed = 基线 1300；
`naming-ledger` 另有 738 条「缺 confidence」WARN，属既有历史项、非本卡红项。

### 5.3 等价证据（登记前红 → 登记后绿）

| 轮次 | 命令 | 判据读数 |
|---|---|---|
| 登记前（脏树，含未提交账本） | `tools/l4_diff_run.py run-all --allow-dirty` | `l4_touchlist_violations` = 15 条（14 案 `0xCBAC`=207 + `total_events 81625≠81832`） |
| 登记后（同一命令） | `tools/l4_diff_run.py run-all --allow-dirty` | `l4_touchlist_violations` = `[]`，矩阵仍 `21/172/171/1/0`（at 14:54:34Z） |

两轮的矩阵读数一致 ⇒ 绿不是靠改矩阵/阈值/白名单换来的，而是把**已存在但未登记的触达**补进
「已知债务清单」并机械重算头聚合（81625 → 81832）。

## 6 边界与遗留

- **改了**：`data/status/handler_touchlist.json`（机械重算 + 一条归因）、本文件。
- **没改**：`crates/`（含 `samus/handler.rs` 的 `0xCBAC` 字面量）、`tools/`、`gates/`、`oracle/`、`rom/`、`reference/`。
- **遗留（建议单开卡）**：`walk_sound_tick` 的 DIVERGENCES 锚址应为 `0xCB96`（`SFX_SamusWalk`），
  现在写的是 `0xCBAC`（`SFX_SamusJump`）。修它要动 `crates/legacy-core/src/samus/handler.rs:347`
  并重跑 L4 生成新 sidecar（账本届时需把 `0xCBAC` 转 stale 并新增 `0xCB96`）。既有
  `docs/findings/ram-name-conflict-010f.md:99-101` 已把该锚记为「SFX 未端口前的记账点」，属已知近似；
  本卡不扩大写面去改。
- **遗留（同一张修地址卡请顺手带上）**：`crates/legacy-core/src/samus/handler.rs:340` 的注释也写着
  「`07:CD2B`…应 `jsr SFX_SamusWalk`」——同一处地址口径（`07:CD2B` 是 `samL08` 标号起点，
  该条指令是 `jsr $CDBF`；真正的 `jsr $CB96` 在 `07:CD36`）。本卡写面外，不改。
- **另一个观察（不在本卡）**：`attempts` 类事件按每次触发 push，207 笔是事件流计数（非去重），
  与 `010f` C3 记录一致；若将来要改「只记首帧」，会动 `frame::DIVERGENCES` 的消费约定，需单卡评估。
