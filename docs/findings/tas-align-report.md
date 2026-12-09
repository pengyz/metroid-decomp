# 对齐工具首次实战：4000 帧与整片的属性级 / lag 级差异报告（#450）

> 任务：`#450`（`tsk_01M9B5QN57WPK9C648Q0ST`）。工具：`#446` 落地的
> `tools/tas_exec_align.py`（执行轴定位器）与 `tools/tas_run_manifest.py`。
> HEAD：`2403d851`；`crates/` 零改动。本报告是 `#449` 之后的读数锚，但
> **`#449` 最终是「否证、代码零改动」**（`docs/findings/tas-round23.md`），
> 所以这不是「FC 修后」的锚，而是**当前 HEAD 的已知差异锚**。

## 0. 结论速览

| 项 | 4000 帧 | 整片上限 120540 |
|---|---|---|
| 比较范围 | `--anchor-first-engine` 后，emu 467–4000 | emu 467–120540 |
| 参与对齐帧 | emu 3534 / rust 3524 | emu 120074 / rust 119896 |
| lag 事件（`lag_events`，emu 侧 skip） | **21** | **357** |
| `lag_fraction` | 0.005942 | 0.002973 |
| lag 分布 | emu 3980–4000（尾部） | emu 120184–120540（尾部） |
| rust 侧 one-side-only | 1268–1278（11 帧） | 1268–1446（179 帧） |
| `truncated_*` | 0 / 0 | 0 / 0 |
| 吸收后首个属性差异 | **emu f483 / rust f484** | **同 f483 / f484** |
| 首差字段 | `x` `sx` `room` | `x` `sx` `room` |
| segment 数 | 142 | **8050** |

- 首个属性差异（两侧状态向量六字段）：

  | 字段 | RAM | emu | rust |
  |---|---|---|---|
  | `x` | `$030E` | `112`（0x70） | `110`（0x6E） |
  | `sx` | `$FC-$FD` | `65280`（0xFF00） | `65024`（0xFE00） |
  | `room` | `$5A` | `23`（0x17） | `240`（0xF0） |

- **lag 与属性差必须分开读**：`lag_events` 只统计 emu 侧被吸收的 skip；
  两侧都有的尾段缺口和 rust 侧 skip 单列在 §2/§3。`truncated=0` **不代表覆盖完整**：
  4000 帧的 emu 尾部 3980–4000 就是 one-side-only，只是因为末帧差 ≤8 未触发 truncated。
- **首个属性差异 f483 晚于内存相位首差 f467 `$0405`**：执行轴刻意不含
  `$0405`/`$2D`，所以 f483 只是「六字段定位器」的首个可见差，不是根因判定；
  `x/sx/room` 是否由 FC 相位差驱动，仍需 L1 + #448 的字段链判，本文不宣称因果。

## 1. 前提、工件与可复现性

### 1.1 代码/二进制

| 项 | 值 |
|---|---|
| HEAD | `2403d851`（`docs(findings): #449 …`），代码面与 `#449` 提交相同、`crates/` 零改动 |
| `target/debug/rust_screenshot` sha256 | `92de5f7e4c34aa322ddea9742880210cc59d87ef595f1ca2582f697e44f1464d` |
| 二进制 mtime | 2026-12-09 00:21:20 +0800 |
| FCEUX 原始 dump | `/tmp/f442/rams.bin`，122700×2048 B，sha256 `2381357057a56194a8c27476797a12516fba14b3c0b5b11aea96f888717b0df1` |
| 整片 Rust state | `/tmp/r450full/rust.state.jsonl`，120347 行，2.4G，sha256 `d3137e41a2074002425669e3ce39ee5fca5ea0ab672e79d3bc20b82a6a67c4a1` |
| 4000 帧 Rust state | `/tmp/r450pre/rust.state.jsonl`，3975 行，sha256 `4edc6b5fbbd2899be9d9b3b93768ef32ca3034f46679b4e03b1105d1fb13fb58` |
| 4000 帧 emu 向量 | `/tmp/r450pre/emu-traces/frames.jsonl`，4000 行，sha256 `bf9587a22dbc065ca0c57f70ec103b8a0aff113c9caa64c772ad331aa83ab211` |

`/tmp` 工件不入库；`analysis/verify/450/` 是可再生产物目录（`analysis/` 被
.gitignore，不得入库——`arch-contract` 红线会拦）。本文只入库本 md；
§7 的 sha256 用于对工作树里的产物逐字节复核。

### 1.2 生成命令

```bash
# 4000 帧（FCEUX 腿 + Rust 腿；当前 HEAD）
python3 tools/tas_replay_diff.py replay \
  --inputlog movies/lordtom-metroid-100p.inputlog \
  --frames 4000 --start 28 --out /tmp/r450pre --allow-rust-missing

# 当前 HEAD 的整片 Rust state（沿用 #442 的 full.sched）
target/debug/rust_screenshot --schedule /tmp/f442/full.sched \
  --out /tmp/r450full/shots --state-out /tmp/r450full/rust.state.jsonl
# 输出：状态行 120347 帧；spin 出口采样缝

# 4000 帧执行轴（默认就是 execution 轴；本仓没有 Guardic 的 --align 参数）
python3 tools/tas_exec_align.py \
  --emu-rams /tmp/f442/rams.bin --rust /tmp/r450pre/rust.state.jsonl \
  --frames 4000 --anchor-first-engine --segments \
  --json analysis/verify/450/exec-4000.json

# 整片（必须显式 --frames 120540）
python3 tools/tas_exec_align.py \
  --emu-rams /tmp/f442/rams.bin --rust /tmp/r450full/rust.state.jsonl \
  --frames 120540 --anchor-first-engine --segments \
  --json analysis/verify/450/exec-full-120540.json

# 每段时长 + 段内首差（调用同一个 tools/tas_exec_align.py 的 align/segment_report）
python3 analysis/verify/450/segment-firstdiff.py \
  --rams /tmp/f442/rams.bin --rust /tmp/r450full/rust.state.jsonl \
  --frames 120540 --out analysis/verify/450/full-segments.csv
```

> **整片必须加 `--frames 120540`**。`load_rams` 默认会把 122700 帧全载入；
> `_lcs_pairs` 的 `width=max(band, abs(n-m))+1` 随 |122700−120347| 放大到 2354，
> 本机第一次不加 `--frames` 的整片尝试被 SIGKILL（`rc=137`，未产出 JSON；
> 未取 dmesg，不把原因写成已证实）。加 cap 后 RSS 3.57 GB、19.1 s 跑完。

## 2. 4000 帧：lag 事件与首个属性差异

命令见 §1.2；产物 `analysis/verify/450/exec-4000.json`。

| 字段 | 值 |
|---|---|
| `verdict` | `divergent`（locator） |
| `frames` | emu 3534 / rust 3524 |
| `lag_events` | 21 |
| `lag_frames` | 3980–4000（连续 21 帧，emu 侧） |
| `skipped_rust_frames` | 1268–1278（连续 11 帧） |
| `lag_fraction` | 0.005942 |
| `truncated_missing` / `truncated_extra` | 0 / 0 |
| `first_unmatched` | emu 483 / rust 484；`x,sx,room` |

读法：
- 21 个 lag 事件全部在尾部 3980–4000。`truncated` 没红是因为两侧**末帧**差 ≤8
  （band=8），但尾部这 21 帧确实只有 emu 侧有配对输入——这是 one-side-only，不是等价。
- `skipped_rust_frames=1268–1278` 是反方向（rust 侧多出的帧被跳过）。两侧 skip
  都保留在 JSON 里，不能只看 `lag_events` 一个数。

## 3. 整片 120540：segments

产物：`analysis/verify/450/exec-full-120540.json`（1.2M）与
`analysis/verify/450/full-segments.csv`（8051 行 = 表头 + 8050 段）。

### 3.1 总账

| 项 | 值 |
|---|---|
| `verdict` | `divergent`（locator） |
| 参与帧 | emu 120074 / rust 119896 |
| `lag_events` | 357 |
| `lag_frames` | 120184–120540（连续 357 帧，emu 侧） |
| `skipped_rust_frames` | 1268–1446（连续 179 帧） |
| `lag_fraction` | 0.002973 |
| `truncated_missing` / `truncated_extra` | 0 / 0 |
| `first_unmatched` | emu 483 / rust 484；`x,sx,room`（与 4000 帧相同） |
| segments | 8050 |
| 有首差的段 | 8002 |
| 段内无首差 | 48 |

**one-side-only 缺口单列**：

| 侧 | 帧区间 | 帧数 | 说明 |
|---|---|---|---|
| emu 多出 | 120184–120540 | 357 | 尾部；`truncated` 未触发，但覆盖缺口真实存在 |
| rust 多出 | 1268–1446 | 179 | 中段；被 lag 吸收 |

### 3.2 按 stage

| stage | 段数 | 总帧 | 有首差段 | emu_only | rust_only |
|---|---:|---:|---:|---:|---:|
| `load` | 9 | 9 | 8 | 0 | 0 |
| `spawn` | 4005 | 8470 | 3981 | 24 | 1 |
| `move` | 3983 | 97044 | 3960 | 333 | 178 |
| `not_ready` | 53 | 14551 | 53 | 0 | 0 |

口径（`tools/tas_exec_align.py:segment_report`）：`area` 变化 ⇒ `load`；
`MR($1E)!=3` ⇒ `not_ready`；位置（`y/x/sx`）变化 ⇒ `move`；否则 `spawn`。
这是 B 级定位分段，不是原版 ROM 的“房间/场景”枚举。

### 3.3 按 area

| area（`$74`） | 段数 | 总帧 |
|---|---:|---:|
| 0 | 1981 | 32804 |
| 16 | 420 | 6127 |
| 17 | 2666 | 44741 |
| 18 | 505 | 12772 |
| 19 | 1603 | 7885 |
| 20 | 875 | 15745 |

### 3.4 显著段（每段时长与段内首差；全表在 CSV）

| start–end | stage | 帧数 | 段内首差帧 | 首差字段 |
|---|---|---:|---:|---|
| 467–472 | load/spawn/move 交替 | 各 1 | —（前 6 段无差） | — |
| 473–483 | `move` | 11 | 483 | `x,sx,room` |
| 97496–97963 | `not_ready` | 468 | 97496 | `area,y,x,sx,mr` |
| 100475–100942 | `not_ready` | 468 | 100475 | `area,y,x,sx,mr` |
| 105808–106275 | `not_ready` | 468 | 105808 | `area,y,x,mr` |
| 22450–22915 | `not_ready` | 466 | 22450 | `y,x,mr` |
| 45740–46205 | `not_ready` | 466 | 45740 | `area,y,x,sx,mr` |
| 60652–61005 | `move` | 354 | 60652 | `area,y,x,sx,mr` |

- 段内首差定义：对齐后的 pair 里，第一个落在该段 emu 帧区间且六字段不等的 pair。
  CSV 同时给 `emu_frames/rust_frames/emu_only/rust_only`，one-side-only 不等同于首差。
- 前 6 段（467–472）无差，说明执行轴在最初几帧能逐帧重合；首个有差的段从 473 开始，
  首差落在 483。
- 48 个“段内无首差”的段多数是 1 帧 spawn（例如 467–472、120210–120211）；
  这不等于整段等价，只表示该段所有 matched pair 六字段相等。

## 4. manifest 校验实证（真实触发，不是只测顺利路径）

产物：`analysis/verify/450/manifest-4000.json`、`manifest-checks.txt`；
manifest 的 `run_id=7842293396ffb6b3b7d180bdceb70eb9f4a97a689c89850d2ae050cdb9058e8c`。

```bash
# 正常：rc=0
python3 tools/tas_run_manifest.py check \
  --manifest analysis/verify/450/manifest-4000.json \
  --fm2 movies/lordtom-metroid-100p.fm2 \
  --inputlog movies/lordtom-metroid-100p.inputlog \
  --raw /tmp/r450pre/emu-traces/frames.jsonl \
  --dump /tmp/r450pre/rust.state.jsonl
# {"ok": true, "verified": true, "run_id": "7842…8e8c"}  rc=0

# 缺 --raw/--dump：rc=2
python3 tools/tas_run_manifest.py check \
  --manifest analysis/verify/450/manifest-4000.json \
  --fm2 movies/lordtom-metroid-100p.fm2 \
  --inputlog movies/lordtom-metroid-100p.inputlog
# manifest check: 缺 --fm2/--inputlog/--emu(--raw)/--rust(--dump)…  rc=2

# 改 run_id（其余字段不动）：rc=2
python3 tools/tas_run_manifest.py check \
  --manifest analysis/verify/450/manifest-4000-badid.json \
  --fm2 movies/lordtom-metroid-100p.fm2 \
  --inputlog movies/lordtom-metroid-100p.inputlog \
  --raw /tmp/r450pre/emu-traces/frames.jsonl \
  --dump /tmp/r450pre/rust.state.jsonl
# manifest check: FAIL —— run_id 与内容哈希不符…  rc=2
```

## 5. 与 #448 交叉：f469 `$0451`

同一份整片 Rust state 与 `/tmp/f442/rams.bin` 逐帧取值（ram 页 = 2048B；Rust
`iram` 从 `$0100` 起，所以 `$0451` 取 `iram[0x351]`）：

| 帧 | 侧 | FC `$2D` | `$0405` | `$0441` | `$0451` slot5 x | `$0455` data05 | `$0459` speedSub |
|---:|---|---:|---:|---:|---:|---:|---:|
| 466 | emu | 183 | 0x00 | 0xBC | 0x5C | 0x00 | 0x01 |
| 466 | rust | 195 | 0x00 | 0xBC | 0x5C | 0x00 | 0x01 |
| 467 | emu | 184 | 0x00 | 0xBC | 0x5C | 0x00 | 0x01 |
| 467 | rust | 196 | **0x40** | 0xBC | 0x5C | **0x1A** | **0x00** |
| 468 | emu | 185 | 0x00 | 0xBC | **0x5C** | **0x42** | **0x01** |
| 468 | rust | 197 | 0x00 | 0xBC | **0x5D** | **0x5A** | **0x00** |
| 469 | emu | 186 | 0x40 | 0xBC | **0x5C** | 0x1A | 0x00 |
| 469 | rust | 198 | 0x40 | **0xBD** | **0x5E** | 0x1A | 0x00 |
| 470 | emu | 187 | 0x00 | 0xBD | 0x5D | 0x5A | 0x00 |
| 470 | rust | 199 | 0x00 | **0xBE** | **0x5E** | 0x5A | 0x00 |
| 471 | emu | 188 | 0x40 | **0xBE** | 0x5E | 0x1A | 0x00 |
| 471 | rust | 200 | 0x40 | **0xBF** | 0x5E | 0x1A | 0x00 |

结论（只陈述表内事实）：
- **f469 `$0451` 仍在**：emu 0x5C / rust 0x5E（差 2 字节），不是已消失。
  f468 为 0x5C/0x5D（差1），f470 0x5D/0x5E，f471 两边 0x5E 重合；这是
  「差 1–2 帧的坐标推进相位差」，不是两个独立机制。
- f467 的 `$0405` 仍是 0x00/0x40（#449 的当前首差），与 f469 的 `$0451`
  同处在 FC 相位链上；本次执行轴的首差 f483 在这些字段之后/相交处出现，
  不能把 f469 单独当作根因。
- **`#449` 没有代码落地**（`docs/findings/tas-round23.md`），所以本表是“修前/否证后”
  的实测；若后续真正对齐 FC，需重跑同一命令，预期 f469 的 x 推进重合提前，
  但这是预测，不是本轮结论。

## 6. 结论与假绿防线

1. **lag 账**：整片 357 个 emu-only 帧（尾 120184–120540）+ 179 个 rust-only
   帧（1268–1446），`lag_fraction=0.2973%`；4000 帧对应 21 + 11。
2. **首属性差**：4000 与整片都在 f483，字段 `x/sx/room`；它在内存相位首差
   f467 `$0405` 之后，且执行轴不含 `$0405`，不能据此断言根因。
3. **`truncated=0` 不是完整**：尾部 one-side-only 已经在 §3.1 单列；报告不以
   truncated 绿代替覆盖审计。
4. **locator_only**：`tas_exec_align.py` 的输出不是等价证明；等价仍由
   `tas_replay_diff.py` 的 `$0100-$07FF` 整页逐字节判据回答（本报告没有改它）。
5. **manifest**：缺输入与篡改 `run_id` 都实测 rc=2；只有 `verified=true` 的
   check 才能进基线。
6. **可证伪**：若后续把 `$0451` 直接当独立根因去改，f483 的 `x/sx/room`
   应该不动；若它动了，说明执行轴 pair 映射被我误读，应以本报告 CSV 复算推翻。

## 7. 证据文件与 sha256

| 文件 | 行/大小 | sha256 |
|---|---|---|
| `analysis/verify/450/exec-4000.json` | 24K | `dc5b0362089e8408550fb580ab543b945dfc0e7780f2477ab2dbb2245348b685` |
| `analysis/verify/450/exec-full-120540.json` | 1.2M | `38b4a05513f3817996d010d8d8bea43a64c413e13e8dbd1ab12f7582ebe02558` |
| `analysis/verify/450/full-segments.csv` | 8051 行 / 2.7M | `02256f2fd3d981ee6ef73d224553ecea2f8032712b47c2122d700cac42ad4879` |
| `analysis/verify/450/full-segments-summary.json` | 4K | `6778abdf75f2d56574a0e87d4f65b27dcb1fb8a36da7eff42386be824245887f` |
| `analysis/verify/450/manifest-4000.json` | 4K | `17f4afb4b7de109f4b999b3b1f899053f776588ea388960a34b206922f426962` |
| `analysis/verify/450/manifest-4000-badid.json` | 4K | `0cf6710d69d2669080b332819d36e6df63694f44e279591024a9055b2342827b` |
| `analysis/verify/450/manifest-checks.txt` | 4K | `426b65c954c1b29f9c8235b4aa5b50970c2f469e6262b6cb7823652c8dccf791` |
| `analysis/verify/450/segment-firstdiff.py` | 8K | `de85a9e25a57d2d65092fa00764f32efc9ee3bc324149d16ec34469e850b160c` |

`segment-firstdiff.py` 重跑与入库 CSV 逐字节一致（两次 sha256 都是
`02256f…4879`）；它只读调用 `tools/tas_exec_align.py` 的函数，不改判据。
