# 对拍三件接入管线：契约与门禁选择器设计（#356）

> 只做设计，不改 `gates/`。日期 2026-12-03。本文件是 #355 之后「修完再接入」
> 的契约基线：三件工具各自的输入/输出/判定/失败码，以及它们如何映射到
> `gates/cli.py` 与 ratchet 基线。
> 结论级别：A=本次实跑读数；B=建议口径。

> 【2026-12-31 更正：去 NES 保真 + Task 6 门禁退役】本文三件工具（L4/TAS/contract）接入契约属保真期；`l4`/`completeness-ratchet`/`bankvars` 已随 Task 6 退役。

## 0. 三件现状读数（全部本卡实跑，A 级）

### 0.1 L4（FCEUX 判据）

```bash
python3 tools/l4_fceux_judge.py --out /tmp/l4_356.json
```

| 键 | 值 |
|---|---|
| `summary.cells` | 172 |
| `summary.match` | **22** |
| `summary.diff` | **150** |
| `summary.blocked` | 0 |
| `judge` | `inner224-palette-remap` |

口径：FCEUX 256×224 对 Rust 裁行 8..231；调色板最近邻映射；无容差、无白名单外放宽。
参考图 `shots_fceux/gen1/`，manifest `data/status/l4_ref_manifest.fceux_gen1.json`。

### 0.2 TAS 2400（FCEUX 腿）

```bash
python3 tools/tas_replay_diff.py replay \
  --inputlog movies/lordtom-metroid-100p.inputlog --frames 2400 \
  --out /tmp/r356 --allow-rust-missing --start 28
```

| 键 | 值 |
|---|---|
| `compare.first_divergence` | `{frame:467, field:"$0405", offset:5, emu:0, rust:64, diff_bytes:5}` |
| `compare.compared` | 2362 |
| `compare.diverge_frames` | 1917 |
| `coverage.compared` | 2375（与 `compare.compared` **不一致**，见 §1.2） |
| `coverage.rust_missing` | `[2,4,5,6,10,11,12,20–26,482,483,671–673,947,948,1579,1580,1755,1756]`（25 项） |
| `compare.coverage_note` | 文案写「rust 缺 11 帧（前 5: 482/483/671/672/673）」——与 `coverage.rust_missing` 的 25 项不一致（B 级：文案过期） |
| `deterministic` | true |

### 0.3 音频（#352 清单→#353 修复后）

```bash
cargo build -q -p game-oracle --bin game-shell-pc
cargo build -q -p game-contract
OUT_DIR=/tmp/ag356 bash tools/audio_gate.sh --kernel legacy
OUT_DIR=/tmp/ag356-modern bash tools/audio_gate.sh --kernel modern
```

| 断言 | 窗口 | 读数（本次） | rc |
|---|---|---|---|
| `region_bgm` | f520–700 | rms=2394.5 peak=12429 nonzero=1.000 | 0 |
| `jump_sfx` | f600–620 | rms=876.2 peak=2609 nonzero=1.000 | 0 |
| `item_bgm_return` | f820–1000 | rms=2414.0 peak=6953 nonzero=0.999 | 0 |

三区门禁入口 `tools/audio_gate_regions.sh`（Brinstar/Norfair/Kraid），本轮未改。
`#352` 差异清单未交付；本契约把「音频清单条目」定义为 `audio_gate.sh` 的断言 id 集合，
不依赖 #352 的文本。

## 1. 契约表

### 1.1 每件工具的输入/输出/判定/基线/失败码

| 件 | 输入 | 输出（JSON 键） | 判定谓词 | 基线存放 | 失败 rc |
|---|---|---|---|---|---|
| L4 | `shots_fceux/gen1/*.png`、`data/status/l4_ref_manifest.fceux_gen1.json`、Rust 侧当前构建截图 | `summary{cells,match,diff,blocked}`、`rows[].cells[]{status,diff_pixels,file,frame,window,uncompared_rows}` | `match >= baseline.match` 且 `blocked <= baseline.blocked` 且 `cells` 不变 | 新建 `data/status/parity_baseline.json` 的 `l4` 段（当前 22/0/172） | 1=低于基线或 cells 变化；2=输入缺失 |
| TAS | `movies/*.inputlog`、`movies/*.fm2`、FCEUX 2.2.3、Rust `rust_screenshot` | `compare{first_divergence,compared,diverge_frames}`、`coverage{compared,rust_missing,frame_window}`、`deterministic` | `first_divergence.frame >= baseline.frame`（**不得更早**）；`deterministic==true`；`coverage.rust_missing` 集合 ⊆ 基线集合 | `data/status/parity_baseline.json` 的 `tas2400` 段（当前 f467 `$0405` 5B/1917/2362） | 1=首分歧更早或非确定；2=输入缺失 |
| 音频 | legacy：`target/debug/game-shell-pc`（game-oracle）+ 脚本/预设；modern：`target/debug/game-contract` + 脚本/manifest provisions | 输出 JSON（`--json-out`）与退出码；`audio_assert.py` 逐条输出 `[PASS]/[FAIL]` | 每条断言 PASS（legacy 3 条阈值见脚本内联；modern 5 组/JSON 6 条含 provisions 断言，阈值见 `tools/audio_gate.sh`） | `data/status/parity_baseline.json` 的 `audio` 段（当前 baseline 未建立；legacy 3 条全 PASS / modern 5 组/JSON 6 条全 PASS） | 0=PASS、1=断言失败、2=环境/输入错误 |

### 1.2 已知契约缺口（接入前必须钉死）

1. **TAS `compare` 与 `coverage` 口径不一致**：`compare.compared=2362`、
   `coverage.compared=2375`；`compare.coverage_note` 文案的「缺 11 帧」也过期。
   选择器只能读 `coverage.rust_missing` 全集并要求它 ⊆ 基线集合；`compare.compared`
   仅作诊断打印，不参与判定（B 级建议，需在 #355 实现卡里修一次口径）。
2. **音频没有结构化输出**：接入前给 `audio_assert.py` 加 `--json-out`
   （`{"asserts":[{"id","window","rms","peak","nonzero","pass"}]}`），否则选择器只能
   解析 stdout（脆弱）。本卡不改 `tools/`，只写契约。
3. **L4 的 `rows[].cells[]` 才是逐格真值**；`summary` 只是聚合。选择器应校验
   `summary` 与逐格计数一致（自校验），不一致直接 rc=2。
4. **TAS 起始窗口**：`--start 28` 只裁比较窗口、FCEUX 回放仍跑满 2400 帧；
   基线必须记录 `start=28`，否则首分歧不可比。

### 1.3 与 `gates/cli.py` 的映射

现有子命令（`gates/cli.py` GATES 清单）：`check`、`l4`、`visual`、`trace`、`rom`、
`seed`、`naming`、`all`、`baseline` 等。三件工具**都不在**现有子命令内：

| 件 | 现状 | 建议 |
|---|---|---|
| L4 FCEUX 判据 | 仅有 `l4`（Mesen 矩阵/ratchet），`l4_fceux_judge` 未接 | 新增 `parity-l4` 子命令（慢层，SLOW_GATES 追加），只读 `parity_baseline.json` |
| TAS 2400 | 仅有 `trace`（oracle vs Rust 帧向量），未接 `tas_replay_diff` | 新增 `parity-tas`（慢层，跑 FCEUX 腿；CI 可选 SKIP 打印） |
| 音频 | 无门禁；`audio_gate.sh` 只有退出码 | 新增 `parity-audio`（快层，~3s） |

三者统一挂在 `parity` 父命令下（`gates/cli.py parity --l4/--tas/--audio`），
`check` 默认只跑 `parity-audio`；`parity-l4`/`parity-tas` 属里程碑/CI。

## 2. 选择器规则（写死，禁止「跑绿就更新」）

基线文件：`data/status/parity_baseline.json`（本卡不创建，由接入卡创建）。

```json
{
  "schema": 1,
  "l4": {"cells": 172, "match_min": 22, "blocked_max": 0},
  "tas2400": {"start": 28, "first_divergence_frame_min": 467,
              "first_divergence_field": "$0405", "rust_missing_max_set": [...]},
  "audio": {"asserts": ["region_bgm@520-700", "jump_sfx@600-620",
                         "item_bgm_return@820-1000"]}
}
```

规则：

1. **L4**：`match >= match_min`、`blocked <= blocked_max`、`cells == 172`。
   任何一项不满足 rc=1；`cells` 变化（增减用例）必须单独改基线并写说明。
2. **TAS2400**：`first_divergence.frame >= first_divergence_frame_min`（**只许后移**）；
   同一帧时 `diff_bytes <=` 基线；`coverage.rust_missing` 必须是基线集合的子集
   （新增缺帧即 rc=1）；`deterministic==true`。`start` 不是 28 时直接 rc=2。
3. **音频**：断言 id 集合必须与基线**完全相等**；新增条目=rc=1（迫使写阈值的理由），
   删除条目=rc=1（回退）。每条 PASS 才算过。
4. **禁止自动更新**：三件工具不得写 `parity_baseline.json`。更新只能由
   `gates/cli.py baseline update`（既有「只升不降 + 强制说明」路径）人工执行，
   并在 commit message 写明「为什么这组数字现在是对的」。
5. **失败面分类**：rc=1 表示「同一口径下的回归」；rc=2 表示「输入不完整/口径漂移」。
   选择器不得把 rc=2 当成 PASS（fail-closed）。

## 3. 接入分期

### 3.1 现在就能接（不依赖 boot 相位卡）

| 项 | 依赖 | 说明 |
|---|---|---|
| `parity-audio`（快层） | 无（#353 已修拾取 SFX，三区/三断言都 PASS） | 先加 `--json-out` 再包门禁；预计 3s |
| `parity-l4` 的「自校验 + 基线读取」 | 无（#342/#349 产物的参考图与 manifest 已在库） | 判据已定：22/172、blocked 0；跑一次约 440s，属慢层 |
| `parity-tas` 的「确定性 + 缺帧子集」 | 无 | 首分歧帧基线取本卡 f467；跑一次约 2–4min |

### 3.2 必须等 boot 相位卡（#355 及其实现在途）收口后才能接

| 项 | 依赖 | 原因 |
|---|---|---|
| TAS 首分歧「不得早于 f467」正式定基线 | #355 的 boot 迭代计数实现 | 当前 f467 是「boot 前导多计 11 次 inc」的产物；实现后首分歧应后移（预计 f1861 或更晚），现在写死会把它锁在错误位置 |
| L4 match 下限从 22 往上抬 | #355 收口后的重录 | 当前 150 格 diff 主要来自 boot 相位；实现后需整体重录 `shots_fceux/gen1` 再定新基线 |
| 音频「BGM 身份」条目 | #352 清单交付 | 当前只有阈值断言，没有「区域曲目身份」断言；清单交付后再加条目，按 §2.3 走基线更新 |

## 4. 结论

三件工具都能在不改 `gates/` 的前提下被一个统一的 `parity` 选择器包住；真正阻塞
「写死 ratchet」的是 boot 相位（#355）与音频清单（#352），不是工具本身。建议接入顺序：
`parity-audio`（现在）→ `parity-tas` 的确定性/缺帧子集（现在，首分歧帧先标「观察值」）
→ boot 相位卡收口后把首分歧帧与 L4 match 正式写进 `parity_baseline.json`。

## 5. 复跑

```bash
python3 tools/l4_fceux_judge.py --out /tmp/l4_356.json
python3 tools/tas_replay_diff.py replay --inputlog movies/lordtom-metroid-100p.inputlog \
  --frames 2400 --out /tmp/r356 --allow-rust-missing --start 28
cargo build -q -p game-oracle --bin game-shell-pc && OUT_DIR=/tmp/ag356 bash tools/audio_gate.sh --kernel legacy
python3 gates/cli.py check
```
