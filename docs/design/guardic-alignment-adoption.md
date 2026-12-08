# 借鉴 Guardic 分阶段锚点对齐工具：适配清单与三步落地方案

> 状态：方案稿（本卡只写文档，不改两仓代码）。
> 参照仓：`/home/peng/workspace/GuardicGaidenRemake/`，HEAD `58db7675`（2026-12-08 实读）。
> 本仓：`/home/peng/workspace/metroid-decomp/`，本稿基于 HEAD `c9971059`。
> 证据级别：工具行为=实读源码（A 级，附路径:行）；适配判断=设计推断（B 级）；未实跑的验收数字=预测（C 级，落地时必须重测）。

## 0. 结论

1. **平台可比**：Guardic Gaiden 是 FC/NES 游戏（6502、60 Hz），不是 SNES/65816；它的“执行轴对齐”思想可以搬到本仓，但 **RAM 地址、字段名、画面几何不能照抄**。
2. **最该先搬的是 W1 Run Manifest 与执行轴对齐，不是像素判据**：本仓现在只有帧轴（逐帧整页逐字节）和一个很窄的 updates 轴；前者把 lag 当分歧，后者只看输入变化帧，都不回答“这段慢/快了几帧但状态没变”。
3. **三步顺序**：①Run Manifest（把输入、帧号、判据域变成可校验声明）→ ②执行轴对齐（只做 lag 定位，不替代 L1 判等）→ ③稀疏 checkpoint 覆盖图（FCEUX 真值定位器，模型不当判据）。
4. **本仓 L1 的整页逐字节判等不放松**：执行轴只输出“首个状态不匹配/仅 lag/截断/超预算”，最终“是否等价”仍由现有 `$0100-$07FF` 逐字节判据回答。Guardic 的 `area/px/py` 三字段只够做定位器，不够做等价证明。

## 1. Guardic 工具逐个清单

### 1.1 `tools/tas_compare.py`（396 行）

| 项 | 内容 |
|---|---|
| 作用 | 原生状态行 vs 重放 JSONL，按 `--align` 选时间轴，报首个分歧/各字段分歧计数；不打印“通过”结论，只给机器可读行供上层消费（`tools/tas_compare.py:1-36`）。 |
| 输入 | 原生：`N <frame> 51=.. fe=.. 518=.. 530=..`；重放：JSONL `{f,phase,px,py,area,score}`（`:41-62`）。 |
| 映射 | `area↔$0051`、`px↔$0530`、`py↔$0518`；**不映射** `phase`（本仓概念）、`score`（`$04B0` 不是十进制分）、`$00FE`（PPU 掩码未落盘）（`:15-20`）。 |
| 时间轴 | `--align execution`（默认）允许任一侧重复/缺帧吸收 lag；`--align segments` 另按 `(px,py)`/area 分段（`:149-248`）。**`--align frame` 在本 Python 入口已禁用**（地址键按数值归一、frame 分支按 `"51"/"530"/"518"` 取值，恒 zero-field 假绿，直接 rc=2，`:316-330`）；帧级判据走 Rust 版 `crates/verify --bin tas-compare -- --align frame`。 |
| 关键参数 | `--band`（单侧最大跳帧，默认 8）、`--max-lag-fraction`（默认 0.05）、`--require-pose`、`--manifest`、`--json`、`--limit`（`:250-265`）。 |
| 退出码 | 0=identical；3=lag_only；1=divergent 或 lag_over_budget；2=输入/结构错（`:274-328`）。 |
| 假绿防线 | ①截断红线：一侧先耗尽时 `align` 会静默结束（`first_unmatched=None`），工具显式算 `truncated_missing/truncated_extra` 并判 `truncated`，不许读成 identical（`:88-131`）。②lag 预算：lag 帧占比超阈值判 `lag_over_budget`，防“全靠跳帧对齐”。③只比同语义字段，不把“接近”当通过。 |
| 剩余假绿风险 | `band` 过大时可以把真实逻辑差吸收成 lag；三个字段的向量太粗，可能“状态串相同但页面不同”；`execution` 只适合定位，不适合判等价。 |

### 1.2 `tools/lag_align.py`（157 行）

- `align(nat, mod, band)`：贪心 + 前瞻；match 代价 0、mismatch 1、任一侧单帧跳 1；`band` 限制累计跳帧；返回 `matches/warps/first_unmatched`（`tools/lag_align.py:1-157`）。
- 它**不是**判据：只输出对齐结果；是否判红在 `tas_compare.compare_execution`（`tools/tas_compare.py:88-131`）。
- 假绿风险：`band` 被调大后任意两条序列都能“对上”；因此必须同时看 `lag_fraction`、`first_unmatched`、截断三件事。

### 1.3 `tools/run_manifest.py`（202 行，W1）

| 项 | 内容 |
|---|---|
| 作用 | 一次对拍的**声明**，不判定、不存大件：输入同一性、帧号约定、判据域、模拟器版本、ROM PRG MD5（`tools/run_manifest.py:1-20`）。 |
| 生成 | `make --raw --dump --gold --palette --emulator --emulator-version --native-h --model-h --y-offset --out`；`run_id`=除自身外全部字段的 sha256（`:59-114`）。 |
| 校验 | `check --manifest [--raw --dump --gold --y-offset]`；没有输入哈希就 rc=2；`--allow-unverified` 只查内部自洽并打印“不得写进基线”（`:117-172`）。 |
| 帧号约定 | 常量 `PAIRING = "vector[t] = model f_t vs native f_t"`；注释说明 2026-12-03 后状态 dump 取 tick 前快照，配对改为 f_t↔f_t（`:27-31`）。**pairing 不驱动取帧，只做声明校验。** |
| 退出码 | 0=OK；2=输入缺失/哈希不符/run_id 被手改/pairing 被改写/y_offset 不符/帧数不符（`:117-170`）。 |
| 假绿防线 | `run_id` 内容哈希使人不能手改字段；check 必须有 raw/dump 才验输入同一性；`--allow-unverified` 的读数禁止进基线。 |

### 1.4 `tools/tas_coverage_map.py`（122 行）

- 原生稀疏 `checkpoints.json`（每点 `frame`+`ram`）vs 模型全片 state dump；**checkpoint N = 模型 0-based `f=N-1`**（`tools/tas_coverage_map.py:9-10,44-46`）。
- `MAPPABLE = [("area","area"),("px","px"),("py","py")]`；`UNMAPPED` 12 字段（ppumask、c4b0-b3、vy、vx、feetoff、hearts、k0668、b0700、tilebase）不参与分歧（`:24-30`）。
- 输出每 checkpoint `match/divergent/no_model_frame`、命中计数、原生/模型 area 序列；`verdict="coverage_locator_only"`（`:82-99`）。
- 假绿风险：把 UNMAPPED 当成“相等”；把 `no_model_frame` 当成通过；把定位器的 match 当等价证明。

### 1.5 `tools/admission_calibrate.py`（174 行）

- 固定金面每场景连跑 N≥3；要求 `total` 与逐帧向量 sha256 **每次完全相同**才 `identical=true`，否则 rc=2（`tools/admission_calibrate.py:1-14,122-135`）。
- 产物 `analysis/admission/admission-<date>.json`，`evidence_id` 供 layer-ledger 的 `admission.zero_diff_evidence` 引用（`:156-169`）。
- 它解决“同一判据下读数是否稳定”，不解决“判据面是否选对”；对本仓更适合 L4/固定金面，不应先套到整片 TAS。

### 1.6 辅助件

- `tools/input_edges.py`：输入边沿序列在 −8..8 找唯一位移；0=同源、1=mismatch、2=输入错（`tools/input_edges.py` 全文；W1 的 `edges_sha256` 与它同口径）。
- `tools/state_locate.py`：状态优先定位器，默认 `--require-pose`；0=全等、1=分歧、2=输入错（`tools/state_locate.py` 全文）。

### 1.7 `--align execution` 的 lag 事件到底怎么判

**不是**用 `$1A/$1B` 或「帧号差」判。实现路径是：

1. 先把两侧每帧折成**状态键**（原生 `$0051/$0530/$0518`，模型 `area/px/py` 三字段）；
2. 两个状态键相等就消费一对帧；不等时向前看 `1..band` 帧，找「任一侧跳过 k 帧后状态键相等」；
3. 找到就记一条 **warp**（lag 事件）：`side=native_lag|model_lag`、`count=k`、`at=(原生帧号,模型帧号)`；连续同侧者合并成一条 run，`count` 累加（`tools/lag_align.py:70-113`）；
4. `lag_frames = Σ warps[*].count`，`lag_events = len(warps)`，`lag_fraction = lag_frames / max(len(nat),len(rus))`（`tools/tas_compare.py:98-105`）。

所以「lag」是**状态序列对齐时被跳过的帧数**，帧号只作为标签/定位，不参与判等；`$1A/$1B` 一类帧计数器在本工具里没有读。首分歧报 `first_unmatched=(native_frame, model_frame)`：它是**对齐后**仍找不到匹配的那一对（前瞻 `band` 内都失败，`tools/lag_align.py:84-91`），不是原始帧号首次不等。`--align frame` 在本 Python 工具**不可用**（rc=2，已知假绿）；严格同帧号比对在 Rust 版 `crates/verify --bin tas-compare`；`--align execution` 仍是默认。两种口径不能混读。

### 1.8 W1/W2 是两层，不是同一个脚本

| 层 | 归属 | 检查什么（字段级） | 缺失/不符时 |
|---|---|---|---|
| **W1 Run Manifest** | `tools/run_manifest.py` | `inputs.raw_sha256/edges_sha256/state_dump_sha256/native_frames_sha256/frames/nonzero_edges`、`domain.native_h/model_h/y_offset/palette_sha256`、`emulator.name/version/rom_prg_md5`、`pairing`、`run_id` | `check` 缺 `--raw/--dump` ⇒ rc=2；哈希/`run_id`/`pairing`/`y_offset`/帧数不符 ⇒ rc=2；`--allow-unverified` 只查自洽并打印「不得写进基线」（`tools/run_manifest.py:117-172`） |
| **W2 截断/覆盖红线** | 不在 `run_manifest.py`，落在 `tas_compare.py` / `tas_coverage_map.py` | 一侧先耗尽 ⇒ `truncated_missing/truncated_extra`/`truncated`；checkpoint `no_model_frame` 单独列，不并入 match；`coverage_locator_only` 不得读成 equivalent | `tas_compare` 返回 `verdict=truncated`（rc=1）；`tas_coverage_map` 把缺失点列 `no_model_frame`，不填 match（`tools/tas_compare.py:103-110`、`tools/tas_coverage_map.py:82-99`） |

W1 是**入场券**：没有它，输入换了一份也能「对上」；W2 是**红线**：一侧先结束/某 checkpoint 没模型帧时必须判红或单列，不能因为「共同前缀相等」就报 identical。

### 1.9 `unmapped` 为什么不是分歧

`tas_coverage_map.py` 只把 `area/px/py` 三个字段放进 `MAPPABLE`；其余 12 个原生字段进 `UNMAPPED`，原因是**模型侧 JSONL 没有对应字段或没有已证同义的映射**（ppumask、c4b0-b3、vy、vx、feetoff、hearts、k0668、b0700、tilebase）。UNMAPPED 既不算 match 也不算 divergence，它是「这一项本轮没法比」的显式声明。它能保证的只有：**在选中的 checkpoint 上，三个已映射字段相等**；不能保证整页 RAM 相等、不能保证 UNMAPPED 字段相等、不能定位两个 checkpoint 之间的分歧，也不能替代 L1 逐字节判等。所以它的 verdict 固定是 `coverage_locator_only`（`tools/tas_coverage_map.py:9-30,82-99`）。

## 2. 与本仓逐条对照

### 2.1 本仓现有工具

| 本仓工具 | 当前能力 | 证据 |
|---|---|---|
| `tools/tas_replay_diff.py` | 帧轴逐帧比 `$0100-$07FF` 整页；`compare()` 产出 `first_divergence{frame,field,offset,emu,rust,diff_bytes}`、`emu_missing/rust_missing`；缺帧默认 fail-loud，`--allow-rust-missing` 才放行并显式列出；`--axis updates` 只比输入变化帧；`--resume` 用 git HEAD+二进制 sha+帧数+帧表 sha 绑两侧世代。 | `tools/tas_replay_diff.py:274-342`、`:1030-1094`、`:1129-1240` |
| `tools/parity.py` | 只读包装：`tas` 强制 `start==28`，帧轴调 `tas_replay_diff replay --allow-rust-missing --start 28`；updates 轴调 `fceux_updates compare`；读 `first_divergence/rust_missing/deterministic`；rc 0/1/2。 | `tools/parity.py:90-153,182-229` |
| `tools/fceux_updates.py` | 从 FCEUX 事件算“一次游戏更新”（`C0C5` 且同帧见 `C0BC`），输出 updates 轴；边界/输入缺帧/未知 caller fail-closed。 | `tools/fceux_updates.py:1-34,306-350` |
| L4 | 固定参考图逐格像素差；参考图有 gen1/gen2/gen3 代际与 provenance。 | `docs/findings/tas-fceux-wine.md`、`data/status/` 与 `tools/l4_fceux_judge.py` |

### 2.2 对照结论

| 能力 | Guardic | 本仓 | 判断 |
|---|---|---|---|
| Run Manifest | `run_manifest.py` 已成型，W1 强制输入同一性 | 无独立 manifest；`--resume` 只绑 Rust 侧世代，未声明输入/帧号/域 | **可搬（需改字段）** |
| 执行轴 lag 对齐 | `tas_compare --align execution` + `lag_align` | 只有帧轴；updates 轴只比输入变化帧 | **可搬（新工具，不替换 L1；只搬 execution 对齐语义，不搬 Python frame 分支——已禁用）** |
| 截断/覆盖红线 | `truncated_missing/extra` + `no_overlap` | `rust_missing` 已显式，但“一侧先耗尽”没有统一 verdict | **需改（补 verdict）** |
| 稀疏 checkpoint 覆盖图 | `tas_coverage_map.py`，FCEUX 真值定位器 | L4 有固定参考图，但没有“稀疏 FCEUX checkpoint vs Rust 同帧”地图 | **可搬（改字段/帧号）** |
| 多次运行稳定性 | `admission_calibrate` | `deterministic` 字段 + 复跑靠人工 | **需改（可选，先 L4）** |
| 负速/相位判据 | 不涉及 Metroid 的 FC/data05 | 已有 `tas-criteria-audit`、`--resume` | **不搬，保留本仓强项** |

### 2.3 平台差异核对

- Guardic：FC/NES，6502，60 Hz；oracle 用 Mesen2（`GuardicGaidenRemake/AGENTS.md:19`）；原生侧 FCEUX 2.6.5 + Lua（`:203-215`）。
- 本仓：NES，6502，60 Hz；oracle 已切 FCEUX-wine 2.2.3（`docs/findings/tas-fceux-wine.md`）。
- **帧语义可比**（同为 60 Hz 一帧一次 NMI），但**配对必须按各自 oracle 写明**：Guardic 的 pairing 是 `model f_t ↔ native f_t`；本仓 FCEUX 腿在 #442 后也为同帧，不能再沿用旧 Mesen 的 `emu[f] == rust[f-1]` 口径（旧口径见 `tas_replay_diff.py:250-340` 的 `joy_equal` 分支）。
- **几何不可照抄**：Guardic 的 `native_h=224/model_h=240/y_offset=8` 是它的采集面；本仓 FCEUX/rust 截图均为 256×240，直接套 `y_offset=8` 会造成假差。

## 3. 三步落地方案

### 第 1 步：Run Manifest（W1）

**改哪个文件（建议新增，不动现有判据）**

- 新增 `tools/tas_run_manifest.py`（或在 `tools/parity.py` 加 `manifest` 子命令；推荐独立文件，避免把判据和声明混在一起）。
- 输出 `analysis/verify/<task>/manifest.json`；不写 baseline、不进 L4。

**字段（NES/Metroid 版）**

```json
{
  "run_id": "sha256(除自身外全部字段)",
  "created": "2026-12-08T...",
  "inputs": {
    "movie_fm2_sha256": "...",
    "inputlog_sha256": "...",
    "inputlog_frames": 120540,
    "emu_trace_sha256": "...",
    "rust_state_sha256": "...",
    "rust_state_frames": 120540
  },
  "frames": {
    "emu_f_base": 0,
    "rust_f_base": 0,
    "pairing": "emu f_t vs rust f_t (FCEUX-wine)"
  },
  "domain": {"emu_h": 240, "rust_h": 240, "y_offset": 0},
  "emulator": {"name": "fceux-wine", "version": "2.2.3", "rom_prg_md5": "..."}
}
```

**验收命令（工具1）**

```bash
python3 tools/tas_run_manifest.py make \
  --fm2 movies/lordtom-metroid-100p.fm2 \
  --inputlog movies/lordtom-metroid-100p.inputlog \
  --emu analysis/verify/task1/emu/frames.jsonl \
  --rust analysis/verify/<task>/rust.state.jsonl \
  --out analysis/verify/<task>/manifest.json
python3 tools/tas_run_manifest.py check \
  --manifest analysis/verify/<task>/manifest.json \
  --fm2 movies/lordtom-metroid-100p.fm2 \
  --inputlog movies/lordtom-metroid-100p.inputlog \
  --emu analysis/verify/task2/emu/frames.jsonl \
  --rust analysis/verify/<task>/rust.state.jsonl
```

**什么叫假绿（工具1）**

- 没有 `--fm2/--inputlog/--emu/--rust` 就返回 0：错；必须 rc=2（照 Guardic 的 `--allow-unverified` 语义，但本仓默认不提供该开关）。
- 手改 `pairing` 或 `frames` 后 `run_id` 不变：错；必须 rc=2。
- `emu`/`rust` 帧数不同却报 OK：错；必须 rc=2，或显式写 `truncated`。
- 从旧 Mesen 产物生成 manifest 并声明为 FCEUX：错；`emulator.name` 与 `emu_trace_sha256` 必须同源。

**回滚方式（工具1）**

删除新增工具与 manifest 产物即可；它不参与任何门禁，不影响现有 TAS/L1/L4 读数。

### 第 2 步：执行轴对齐（lag 定位）

**改哪个文件**

- 新增 `tools/tas_exec_align.py`，只读现有 `emu/frames.jsonl` 与 `rust.state.jsonl`，不重跑 emulator、不改 `tas_replay_diff.py` 的整页判据。
- 若需把结果接进 `parity.py`，只加一个 `exec` 子命令；`parity.py tas` 的 frames 轴保持原样。

**状态向量（Metroid 版，B 级设计）**

只取“进度语义”字段，避免把敌人动画/相位当 lag：

| 字段 | RAM | 依据 |
|---|---|---|
| 区域 | `$74 InArea` | `docs/spec/zero-page-semantics.md:107` |
| Samus Y/X | `$030D/$030E` | `docs/spec/l4-remaining-cells.md:78-81` |
| 滚动 X | `$FC/$FD` | `docs/spec/tas-criteria-audit.md` |
| MainRoutine | `$1E` | `docs/spec/core-state-machine.md:23` |
| 房间 | `$5A` | `docs/spec/zero-page-semantics.md:92`（`$5B` 是 SpritePagePos 游标，**不进**向量） |

不把 `$2D`、`$0405`、敌人槽 `data05/data06` 放进向量；它们属于逻辑/相位判据，放进来会让“执行轴”退化成第二套整页判据。

**对齐语义**

- 复用 Guardic `lag_align` 的代价模型（match 0、mismatch 1、单侧跳 1），`--band` 默认 8、`--max-lag-fraction` 默认 0.05。
- 输出：`verdict`（identical / lag_only / divergent / truncated / lag_over_budget）、`first_unmatched`（状态向量字段+两侧值）、`lag_events/lag_frames/lag_fraction`、`truncated_missing/truncated_extra`。
- 退出码：0=状态向量全等且无 lag；3=仅 lag；1=对齐后状态分歧或 lag 超预算；2=输入缺帧/格式错/一侧为空。

**验收命令（工具2）**

```bash
python3 tools/tas_exec_align.py \
  --emu analysis/verify/task3/emu/frames.jsonl \
  --rust analysis/verify/<task>/rust.state.jsonl \
  --band 8 --max-lag-fraction 0.05 \
  --json analysis/verify/<task>/exec.json
```

**什么叫假绿（工具2）**

- 把 `band` 调到能吸收任意差：必须同时打印 `lag_fraction`，超 0.05 判 rc=1。
- 一侧先耗尽仍报 identical：必须 `truncated`。
- 只比 `area` 一个字段：状态向量不全，报 `no_overlap` 或 rc=2，不能报 identical。
- 把执行轴的 identical 当 L1 等价：错；本工具输出 `locator_only=true`，L1 仍看整页逐字节。

**回滚方式（工具2）**

删除 `tas_exec_align.py` 和 `exec.json`；不触碰 `tas_replay_diff.py`、`parity.py` baseline。

### 第 3 步：稀疏 checkpoint 覆盖图

**改哪个文件**

- 新增 `tools/tas_coverage_map.py`（名字可与 Guardic 同名，但字段/帧号按本仓改）。
- 输入：FCEUX 侧 `checkpoints.json`（选点 `frame` + 只读 RAM 快照）与 Rust 全片 `state.jsonl`。
- 选点建议：f1（boot 前）、f28（post-boot 起点）、f468（首个 8B）、f469、f1000、f2000、f4000；加 `docs/findings/tas-fceux-wine.md` 的关键事件帧。

**帧号约定**

FCEUX 与 Rust 同帧（`checkpoint N = model f=N`），不是 Guardic 的 `N = f=N-1`（那是它的采集点在 `frameadvance` 前定谳）。

**字段**

MAPPABLE 先只放 `InArea($74)`、`Samus.y($030D)`、`Samus.x($030E)`、`ScrollX($FC/$FD)`、`MainRoutine($1E)`、`RoomNumber($5A)`；其余列 UNMAPPED，不算分歧。

**验收命令（工具3）**

```bash
python3 tools/tas_coverage_map.py \
  --checkpoints analysis/verify/<task>/fceux_checkpoints.json \
  --model analysis/verify/<task>/rust.state.jsonl \
  --out analysis/verify/<task>/coverage.json
```

**什么叫假绿（工具3）**

- UNMAPPED 字段缺失被当成 match：错；必须单列 `unmapped`。
- `no_model_frame` 被计入 match：错；必须单列并让总命中数可见。
- 把 coverage 的 match 当等价证明：错；输出 `verdict="coverage_locator_only"`，并注明“不是相等判据”。

**回滚方式（工具3）**

删除工具与 `coverage.json`；不进入 baseline、不影响 L1/L4。

## 4. 可证伪预测

| # | 预测 | 否证判据 |
|---|---|---|
| P0 | 三步工具在 `crates/` 零改动时落地后，复跑 #442 的 4000 帧与整片，**首分歧仍为 f468 `$0405` 8B**，整片 `diverge_frames/首分歧` 不变（新工具只读，不改判据） | 首分歧或整片计数变化 ⇒ 新工具误改了输入/判等面，先回滚，不能拿它当 #443 的验收尺 |
| P1 | 对现有 4000 帧产物生成 manifest，`check` rc=0；改 `rust_state_sha256` 一个字符后 rc=2 | 改后仍 rc=0 ⇒ manifest 的 `run_id` 或输入校验是假绿 |
| P2 | 当前 FCEUX-wine/Rust 4000 帧上，执行轴不应报 `identical`；应报 `divergent` 或 `lag_only`，且 `first_unmatched` 的字段属于状态向量 | 报 `identical` 或 `first_unmatched` 指向 `$0405`（未纳入字段）⇒ 对齐实现/字段映射错 |
| P3 | 从 Rust 序列人为删 3 帧，执行轴应报 `verdict=lag_only`、`truncated_missing` 增大；帧轴仍报更早分歧 | 删帧后执行轴报 `identical` 且 `lag_frames=0` ⇒ lag 对齐没生效 |
| P4 | 稀疏 coverage 在 f468 应 match（字段不含 `$0405`），而 L1 仍报 8B；两者并存是预期 | coverage 说 f468 也 8B 或不匹配 ⇒ 字段映射错；coverage 说全 match 且 L1 也 0B ⇒ 选点/输出被误改 |
| P5 | #443 落地后，f468 `$0405` 8B 归零；执行轴不新增 lag 事件，coverage 选点不变 | f468 仍 8B ⇒ #443 未生效；f468=0 但执行轴新增 lag ⇒ 修复引入了时序副作用 |

## 5. 不适用/不能照抄

1. **字段不适用**：Guardic 的 `$0051`（area）、`$0530`（px）、`$0518`（py）与 Metroid 的 `$74/$030E/$030D` 不同，不能复制常量。
2. **几何不适用**：`native_h=224/model_h=240/y_offset=8` 是 Guardic 的采集面；本仓 FCEUX/rust 截图同为 240 行，`y_offset` 必须实测后写 0，不能继承。
3. **`phase`/`score` 不适用**：本仓的相位是 `data05.bit6`/FC 奇偶，不是 Guardic 的模型概念；`score` 也不对应本仓任何判等字段。
4. **`admission_calibrate` 不先套 TAS**：它验证“同一固定金面多次跑是否逐帧全等”，适合 L4/固定 golden；TAS 的输入是影片，先做 manifest + 执行轴更划算。
5. **不能把执行轴当 L1**：Guardic 的三字段向量只够定位；本仓 L1 的整页逐字节是更强的判据，保留不动。

## 6. 复现与证据

本稿引用的工具行数/sha256 由以下命令生成（输出在 `analysis/verify/444/tool_survey.tsv`）：

```bash
cd /home/peng/workspace/GuardicGaidenRemake
wc -l tools/tas_compare.py tools/lag_align.py tools/run_manifest.py \
      tools/tas_coverage_map.py tools/admission_calibrate.py \
      tools/input_edges.py tools/state_locate.py
sha256sum tools/tas_compare.py tools/lag_align.py tools/run_manifest.py \
          tools/tas_coverage_map.py tools/admission_calibrate.py

cd /home/peng/workspace/metroid-decomp
wc -l tools/tas_replay_diff.py tools/parity.py tools/fceux_updates.py
sha256sum tools/tas_replay_diff.py tools/parity.py tools/fceux_updates.py
```

关键行号核对：

```bash
sed -n '88,131p;250,265p;274,328p' /home/peng/workspace/GuardicGaidenRemake/tools/tas_compare.py
sed -n '59,172p' /home/peng/workspace/GuardicGaidenRemake/tools/run_manifest.py
sed -n '24,99p' /home/peng/workspace/GuardicGaidenRemake/tools/tas_coverage_map.py
sed -n '122,169p' /home/peng/workspace/GuardicGaidenRemake/tools/admission_calibrate.py
sed -n '274,342p;1030,1094p;1129,1240p' /home/peng/workspace/metroid-decomp/tools/tas_replay_diff.py
sed -n '90,153p' /home/peng/workspace/metroid-decomp/tools/parity.py
```

## 7. 假设区与风险

- **B 级**：第 2 步的状态向量（`$74/$030D/$030E/$FC/$FD/$1E/$5A`）是设计选择，不是“已证明足以定位所有 lag”；落地时必须用已知的 f468 与整片读数验证，若执行轴把真实逻辑差吸收成 lag，需要缩 `band` 或加字段。
- **B 级**：执行轴“只定位不判等”的边界依赖现有 L1 保持整页逐字节；如果有人后续把 L1 也改成向量判等，本方案的等价性论证失效。
- **C 级**：第 3 步的选点 f1/f28/f468/f469/f1000/f2000/f4000 是建议值，尚未在新 FCEUX checkpoint 采集器上实跑；落地前必须先产 `checkpoints.json` 并验证 `no_model_frame=0`。
- **风险**：FCEUX-wine 的 checkpoint 采集需要私有 ROM/影片；若本机无 `/tmp/fceuxwin/fceux.exe`，第 3 步只能延后，不影响第 1、2 步（它们只读已有 JSONL）。
