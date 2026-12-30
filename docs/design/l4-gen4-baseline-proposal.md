# L4 gen4 ratchet 基线方案（三选一，不改基线）

> 【2026-12-31 更正：Task 6】`l4` 门禁与 `gates/cli.py l4` 子命令已退役（脚本/基线保留为历史证据）；本文档中的 l4 命令与读数为历史方案。

> 任务 `#461`。写面：本文件。**本文只出方案，不改 `data/status/`、不改门禁、不改 crates。**
> 当前状态：L4 判定腿已切 FCEUX-wine/gen4（`#455`），ratchet 基线仍是 Mesen 世代。
> 本文的 A/B/C 均**未执行**；执行需 Human/PMO 拍板，按仓库纪律另卡或本卡获批后做。

## 0. 结论（先给推荐）

**推荐 C：只登记不阻断。** 现在把 gen4 的 `21/151/0` 立成新基线，会把 `145` 个
旧 match 的丢失一次性“合法化”；而这 145 个里 **0 个是当前可判定的真逻辑差**
（14 个 R1 参考代、131 个 R2 相位）。基线一旦这样立，后续无法区分“相位没变”
与“内容又坏了”，等于把判定腿的采集相位冻结成质量基线。

A 不是永远不能做，但必须先满足两个前置：① per-case 相位归一化落地（把 R2 从
137 降下来）；② Rust 截图新鲜度校验（防止只重判旧 `shots_rust` 的假绿）。B 的
卡面理由「等 R3 修完」已过时（R3=0），重述为「等相位归一化再立」。

## 1. 现状实读

### 1.1 两套读数

| 项 | 旧 Mesen 基线 | gen4 FCEUX 当前矩阵 |
|---|---:|---:|
| 文件 | `data/status/l4_ratchet_baseline.json` | `shots_rust/matrix.fceux.json` |
| 格数 | 172 | 172 |
| match | **166** | **21** |
| diff | 6 | 151 |
| blocked | 0 | 0 |
| 历史 | 39 条 anchor（末条 2026-11-21） | 无 ratchet，仅单次矩阵 |

命令与结果：

```bash
python3 - <<'PY'
import json
from collections import Counter
b=json.load(open('data/status/l4_ratchet_baseline.json'))
print(Counter(s['state'] for c in b['cases'].values() for s in c['states'].values()))
PY
# Counter({'match': 166, 'diff': 6})

python3 gates/cli.py l4
# [PASS] L4 FCEUX 判定腿可跑：172 格（match 21 diff 151 blocked 0）
```

注意：该 PASS 只证明「判定腿能跑、blocked=0」，**不比对任何基线**；
`gates/cli.py:1327 gate_l4_fceux()` 的注释与 `#455` 文档都明确写着
「旧 Mesen ratchet 基线未改、本代际不比 ratchet」。

### 1.2 旧 match 集合逐格对账

```text
旧基线 166 match
├─ 21 仍是 match（当前 21 全在旧 match 内）
├─ 145 变成 diff
└─ 0 由 diff 升 match
旧基线 6 diff → 当前仍 6 diff（含 3 个 input-conflict、2 密码、1 scrollseam）
```

命令（读两份 JSON，按 `case + frame:tag` 对齐）：

```bash
python3 - <<'PY'
import json
b=json.load(open('data/status/l4_ratchet_baseline.json'))
m=json.load(open('shots_rust/matrix.fceux.json'))
cur={(r['case'],c['frame'],c['tag']):c['status'] for r in m['rows'] for c in r['cells']}
lost=kept=0
for case,v in b['cases'].items():
    for k,s in v['states'].items():
        key=(case,int(k.split(':')[0]),k.split(':',1)[1])
        if s['state']=='match':
            kept += cur[key]=='match'; lost += cur[key]!='match'
print('kept',kept,'lost',lost)  # kept 21 lost 145
PY
```

因此 `166 → 21` 不是 145 个代码回归，而是一次**跨代不可比**的重基候选。

### 1.3 差异来源逐类解释

**(a) 参考代本身：74/172 格像素变了**

- `shots_fceux/gen1` 与 `shots_fceux/gen4` 同名 172 格中，`ref_sha256` 变 **74**、不变 98。
- 但 74 个变化格里只有 **2 个是 match 格**：
  `case-elev-norf-room-load f1207 transition-core` 与
  `case-elev-norfair-transition f1207 transition-core`；两者在 gen4 仍是 match。
- 其余 72 个变化格本来就是 gen1 的 diff 格。
  ⇒ **参考重采没有直接造成任何 match 丢失**；它消除的是代际不确定性，不是通过率。

**(b) 判定腿与相位：145 个旧 match 现在是 R2/R1，不是 R3**

- `#454` 给 gen4 的 151 diff 分四类；`#457` 把 3 个 R3 改判 R2，`#459` 把
  唯一 R4 改判 R2。当前分类为 **R1 14 + R2 137 + R3 0 + R4 0**。
- 把旧 match 集合与 `analysis/verify/455/cells-classified.csv` 交叉：
  `145 lost = R1 14 + R2 131`；旧 6 个 diff 格也全是 R2/R1。
- 机制差异：旧 Mesen 腿是 256×240、与 Rust 同调色板、按同帧判；gen4 FCEUX 腿是
  256×224（裁 Rust 8..231）+ 调色板最近邻。FCEUX 参考在多个 case 上与 Rust 存在
  1–2 帧输入/采集相位差（`#459` 的 f1760 实测：Samus OAM 逐字节同、`ScrollX` 差 1）。
  像素差中很大一部分是相位与颜色映射，不是对象内容。
- 结论：**旧 166 与 gen4 21 不是同一把尺子**；直接把 21 当“新基线”会把这 137 个
  相位格永久归入“正常 diff”。

## 2. 方案 A：换 gen4 基线（当前 21/151/0 为新基线，之后只准变好）

### 2.1 改哪个文件、怎么留历史

1. **旧基线不覆盖**：
   `cp data/status/l4_ratchet_baseline.json data/status/baselines/l4_ratchet_mesen_v1.json`，
   在新文件头/commit 里记旧 sha256 与 39 条 history 原样保留；`git mv` 也可，但必须
   在 `data/status/baselines/` 可检索到 `mesen-v1`。
2. **新基线单独路径**：`data/status/l4_ratchet_baseline.gen4.json`（新建），
   不直接写回旧的 Mesen 路径。这样回滚只需切路径，不碰旧文件。
3. **门禁消费面**：
   - `gates/cli.py:1327 gate_l4_fceux()` 目前只检查 `summary`，不调
     `load_l4_ratchet_baseline`（`:1057`）。需在该函数内按
     `L4_FCEUX_REF_DIR` 存在时加载 gen4 基线，并把矩阵适配成
     `l4_ratchet_violations`（`:1124`）需要的 `cases → states` 形。
   - `tools/baseline_update.py:50 l4_update()` 目前拒绝 gen4 矩阵：
     它要求 `generated_by == "tools/l4_diff_run.py run-all"`，而
     `matrix.fceux.json` 没有该字段、也没有 `rom_sha256`/`cases_total`。
     需新增 gen4 矩阵适配（或让 `l4_fceux_judge.py` 输出统一的
     `generated_by`/`rom_sha256`/`scenario_sha256`/`cells_total` 字段），
     不能靠伪造 `generated_by` 绕过。
4. **重基命令**（示意，未执行）：

```bash
# 先重采 Rust 截图到当前 HEAD（不是重判旧图）
python3 tools/l4_diff_run.py run-all       # 或等价 Rust 截图重采命令
python3 tools/l4_fceux_judge.py --ref-dir shots_fceux/gen4 --out shots_rust/matrix.fceux.json

# 语义重基：旧 166 → 新 21 必须走 --rebase --evidence，且由 Human/PMO 批准
python3 tools/baseline_update.py l4 \
  --matrix shots_rust/matrix.fceux.json \
  --baseline data/status/l4_ratchet_baseline.gen4.json \
  --rebase --evidence "docs/design/l4-gen4-baseline-proposal.md §2；#455 腿切换 + #454 分类" \
  --reason "gen4 FCEUX 腿替换退役 Mesen；跨代不可比，按当前矩阵真值首锚"
```

### 2.2 如何防「基线即红」

- 首锚必须**同一 HEAD、同一批 `shots_rust`** 生成；锚定后立刻跑
  `python3 gates/cli.py l4`，要求 PASS 且读数为 `21/151/0`（基线与矩阵逐格相等，
  所以第一次不应红）。
- 锚定前加一个**矩阵/截图新鲜度**检查：`shots_rust` 的截图 mtime/HEAD 必须晚于
  Rust 二进制或由 `run-all` 的 manifest 提供 sha；否则只重判旧图，会「基线绿、
  代码坏」。
- gen4 基线只存 states（match/diff/blocked），不把 151 个 diff 的像素数当阈值；
  否则一次渲染器微小变化会红，而内容回归仍是 diff→diff 不红。

### 2.3 影响与回滚

- `check`：无直接影响（`check` 不跑 l4 基线）；若新增 schema 校验，必须仍 PASS25/0/3/1。
- `l4`：由「只可跑」变成「逐格 ratchet」；首次需 PASS，否则说明锚定与门禁适配不一致。
- 回滚：`git revert` 该 commit；`data/status/l4_ratchet_baseline.json`（Mesen）
  从未被覆盖，天然可回；删除 `.gen4.json` 即回到现状态。
- **代价**：145 个旧 match 永久变 diff，基线不再保护它们；diff 像素变坏
  （除变成 blocked）不拦。

## 3. 方案 B：暂不换（重述为「等相位归一化/等 R3 后再立」）

卡面原文「等 R3 修完再立」已不适用：`#457` 已把 R3 三格改判 R2，当前 R3=0。
若选 B，条件是 **per-case 相位归一化落地**，不是等一张不存在的 R3 实现卡。

### 3.1 后果（两个具体场景）

1. `case-001-game-start-samus-interaction f420` 现在是 match；若后续 Rust 把 HUD 或
   房间渲染改坏（例如 1000px 差），`gates/cli.py l4` 仍 PASS，因为 gen4 路径没有
   基线可对账。
2. `case-morphball-probe f420 game-in` 现在是 match；若被改坏成 diff，
   门禁也只报 `21/151/0`，与现状一模一样（diff 总数不因某格变化而可定位）。
   同理 151 个 diff 中任何一个内容进一步变坏都不拦。

### 3.2 优点与影响

- 优点：不会把 137 个相位差合法化为基线；不会产生「基线绿」的错觉。
- `check`/`l4`：与现在完全一致；无回滚成本。
- 代价：gen4 腿实际上**没有回归防护**，只有 `blocked>0` 的 fail-closed。

## 4. 方案 C：只登记不阻断（保留旧基线，另存 gen4 读数）

### 4.1 落法

- 新文件：`data/status/l4_gen4_observations.json`，**不是** ratchet 基线，schema 示例：

```json
{
  "schema": "l4-gen4-observation/v1",
  "not_a_ratchet": true,
  "head": "<git sha>",
  "matrix_sha256": "<sha>",
  "ref_generation": "gen4",
  "judge": "inner224-palette-remap",
  "summary": {"cells": 172, "match": 21, "diff": 151, "blocked": 0},
  "cases": {"<case>": {"<frame>:<tag>": {"state": "match|diff", "diff_pixels": 0, "ref_sha256": "..."}}}
}
```

- 写入口：新增 `tools/l4_fceux_observe.py --write`（或
  `tools/baseline_update.py l4 --observe-only`），只写这个 observation 文件，
  **绝不写** `data/status/l4_ratchet_baseline.json`。
- 门禁读法：`gates/cli.py:1327 gate_l4_fceux()` 在 PASS 消息里附加
  `observation: since <head> N changed / M match→diff`，**不改变 PASS/FAIL**。
  旧 `gate_l4()`（Mesen 径）保持现状，不加载 gen4 observation。
- 与 ratchet 的关系：observation 是**只读快照**，没有「只升不降」约束；
  它记录当时逐格状态和参考 sha，供后续人工比对/派生新卡；不被
  `l4_ratchet_violations` 消费。
- `check`/`l4` 影响：`check` 无变化；`l4` 仍 PASS（21/151/0），只多一行观测提示；
  旧基线文件与 39 条 history 原样保留。
- 回滚：删除 observation 和工具，revert 门禁一行提示；无阻断面可回。

### 4.2 为什么推荐 C

- 现在有 137 个 diff 已证实是相位/颜色映射，不是内容；A 会把它们变成
  “正常”，B 会让它们与真正的 match 一样无保护。C 保留「当前值 + 分类依据」，
  等相位归一化后可用同一 observation 真值首锚（届时走 A 的流程）。
- C 的成本低：只新增一个文件/工具，不碰 `data/status/` 基线，不需要 Human
  现在就为 145 格跨代重基负责。
- C 可以先回答「还剩多少工作」：`R1 14 / R2 137 / R3 0 / R4 0`。

## 5. 三案对照

| 维度 | A 换基线 | B 暂不换 | C 只登记 |
|---|---|---|---|---|
| `data/status/l4_ratchet_baseline.json` | 不覆盖，新增 gen4 文件 | 不动 | 不动 |
| 旧 166 match 保护 | 145 格转为 diff 基线 | 保留旧数字但跨代无效 | 保留，另存观测 |
| gen4 回归阻断 | match→diff 会拦 | 无 | 无（只提示） |
| 相位 137 格 | 冻结为正常 diff | 不处理 | 记录为 R2 |
| 首次「基线即红」风险 | 高，需新鲜度+适配 | 无 | 无 |
| 回滚 | revert + 切路径 | 无 | 删文件/一行提示 |
| 推荐时点 | 相位归一化 + 新鲜度后 | 相位归一化前 | **现在** |

## 6. 未执行与边界

- 本文**未修改** `data/status/l4_ratchet_baseline.json`、未新增 observation、
  未改 `gates/`/`tools/`/`crates/`；A 的命令只是示意，未执行。
- 本文引用的旧基线/矩阵数字均来自第 1 节的实读命令；74/172 来自
  `shots_fceux/gen1|gen4` 逐格 sha 比对；分类来自 `#454`/`#457`/`#459` 文档。
- `data/status/` 是敏感路径；任何 A 的落地 commit 必须带 `Evidence`/`Confidence`，
  且由 Human/PMO 批准。
