# C0C5 逐帧执行序列对比工具（tools/fc_series.py）

> 任务 `#462`。把 `#456` 手工在 `/tmp` 做的 C0C5 逐帧对比固化为可复跑工具。
> 边界：只新增 `tools/fc_series.py` 与本文件；`crates/`、门禁、阈值、已有证据文件零改动。

## 0. 一句话

`tools/fc_series.py` 读两路逐帧计数（FCEUX `memory.registerexec(0xC0C5)` TSV，
或 2048B/frame 的 RAM dump；Rust `--state-out` JSONL，或同格式 TSV），
输出逐帧累计/增量、首个差帧、总增量；`--json`/`--out` 供后续卡引用，
差异时退出码 3，相同 0。

## 1. 当前 HEAD 实跑

```bash
python3 tools/fc_series.py \
  --fceux analysis/verify/456/fceux-exec.tsv \
  --rust  analysis/verify/456/rust-exec.tsv \
  --frames 2400 --json --out analysis/verify/462/fc-456.json
# rc=3（有差异）
```

读数（`analysis/verify/462/fc-456.json`）：

| 项 | FCEUX | Rust |
|---|---:|---:|
| f1–f2400 总增量 | **2350** | **2375** |
| f467 累计 | **441** | **453** |
| 首个差帧 | — | **f2**（FCEUX 0 / Rust 1） |
| 比对帧数 | 2400 | 2400 |

只跑到首 GE 读值：

```bash
python3 tools/fc_series.py --fceux analysis/verify/456/fceux-exec.tsv \
  --rust analysis/verify/456/rust-exec.tsv --frames 467 \
  --json --out analysis/verify/462/fc-467.json
# total_increment {fceux:441, rust:453}, first_diff 2
```

> 输入来源：`analysis/verify/456/fceux-exec.tsv`（FCEUX 2.2.3，
> `memory.registerexec(0xC0C5)`，每帧累计执行次数）与
> `analysis/verify/456/rust-exec.tsv`（Rust 干净 worktree，每帧 `C0C5` 增量）。
> 本卡 HEAD `82e35373` 与 `#456` 生成时 `2403d851` 的 `crates/` 逐字节相同
> （`git diff --stat 2403d851..HEAD -- crates/` 为空），所以这是同一套游戏代码的
> 两路真实读数，不是按卡面抄的常数。

## 2. 输入格式与自动识别

### 2.1 FCEUX / Rust 两列 TSV

```text
frame<TAB>count
1	0
2	0
...
```

- **cumulative**：该帧时 C0C5 的累计执行次数（FCEUX TSV 是这种）。
- **delta**：该帧新生次数，通常 0/1（Rust TSV 是这种）。
- 自动规则：若该列**单调不减**且末值≠总和 ⇒ cumulative；否则 delta。
  非单调列（如 `0,1,0,0,1`）不可能是累计值，必为 delta。
  全部 0/1 的列按 delta 读；如需强制，用
  `--fceux-format cumulative|delta` / `--rust-format cumulative|delta`。

### 2.2 FCEUX 原始 RAM dump

```bash
python3 tools/fc_series.py \
  --fceux /tmp/f442/rams.bin --record-size 2048 --fc-offset 0x2D \
  --rust /tmp/r450pre/rust.state.jsonl --frames 2400 \
  --json --out /tmp/fc-rawstate.json
```

- 默认 `.bin` 记录 2048 B；第 i 帧（1-based） = 第 i−1 条记录，FC 字节在
  `--fc-offset`（默认 `0x2D`）。
- 适合从旧 dump 直接取 `$2D`，无需再跑 FCEUX。
- 注意旧 dump 的帧号/条数必须与 `--frames` 自洽；工具对每条记录做边界检查。

### 2.3 Rust `--state-out` JSONL

每行：

```json
{"f":1,"rl":0,"w":{"zp":"<hex>", "iram":"..."}}
```

- 工具只读 `w.zp[$2D]`，把 8 位值按 `(cur-prev)&0xFF` 展开为累计增量。
- **缺帧是真实存在的**：`rust_screenshot --state-out` 只在采样缝写行；
  2400 帧请求在 `/tmp/r450pre/rust.state.jsonl` 只有 2375 行（缺 f2–f24 一类前导帧）。
  工具只比对两边共有的帧，并在 `inputs.rows` 与实际行数如实报告；因此
  这条路径适合**看 raw `$2D`**，不适合当 2400 帧总数判据。本次 raw 路径实测
  `total_increment fceux2350 / rust2364`、`first_diff9`，差异一部分来自缺口，
  不能与 §1 的 441/453 混用。

## 3. 输出

### 3.1 人读表格（默认）

```text
frame  fceux_cum  rust_cum  fceux_delta  rust_delta
    1          0         0            0           0
    2          0         1            0           1
...
```

- `*_cum`：从首帧起的累计增量（TSV cumulative 输入=原始累计；delta 输入=cumsum）。
- `*_delta`：该帧增量。不同帧处可直接看出“多一拍/少一拍”。
- 尾部总增量与首个差帧一行汇总。

### 3.2 JSON（`--json` / `--out FILE`）

两个开关都可单独用；`--out` 只写文件，`--json` 同时写 stdout。

```json
{
  "schema": "fc-series/v1",
  "inputs": {"fceux": {"path": "...", "format": "cumulative", "rows": 2400},
             "rust":  {"path": "...", "format": "delta", "rows": 2400}},
  "frames": {"fceux": {"first": 1, "last": 2400},
             "rust":  {"first": 1, "last": 2400}},
  "total_increment": {"fceux": 2350, "rust": 2375},
  "first_diff": 2,
  "common_frames": 2400,
  "rows": [{"f": 1, "fceux_cum": 0, "rust_cum": 0,
            "fceux_delta": 0, "rust_delta": 0}, ...],
  "verdict": "diff"
}
```

`rows` 是完整的逐帧序列，不是抽样；`--frames N` 截到 N 帧。

## 4. 退出码与判据

| rc | 含义 |
|---:|---|
| 0 | 两路每帧增量相等（总增量也相等） |
| 3 | 有差异（当前：first_diff f2、总增量 2350 vs 2375） |
| 2 | 参数/输入错误（缺列、非递增帧号、文件不是记录整数倍等） |

判据只看 `total_increment`/`first_diff`；工具不判断“差多少算通过”，
也不读任何基线/阈值。

## 5. 边界与未覆盖

- 只做**逐帧序列对比**，不做相位补偿、不挑选对齐帧；它回答“哪一帧多/少”，
  不回答“哪个例程多/少”。
- TSV cumulative 输入假定首帧为基准；若 TSV 从 f2 开始，累计会以 f2 为 0，
  读数差一帧的基准需在调用方换算。
- raw dump 的 `--record-size` 只支持定长记录；变长记录/带文件头的 dump 不适用。
- Rust state 缺帧时只比共有帧（见 §2.3），总数会偏小，不作为 2400 帧判据。
- 未改 `crates/`；未改任何判定阈值/基线。

## 6. 复现与自检

```bash
python3 tools/fc_series.py --help
python3 tools/fc_series.py --fceux analysis/verify/456/fceux-exec.tsv \
  --rust analysis/verify/456/rust-exec.tsv --frames 2400 \
  --json --out analysis/verify/462/fc-456.json
python3 - <<'PY'
import json
r=json.load(open('analysis/verify/462/fc-456.json'))
print(r['total_increment'], r['first_diff'], r['verdict'])
# {'fceux': 2350, 'rust': 2375} 2 diff
PY
```

`python3 gates/cli.py check` → PASS=25 / FAIL=0 / SKIP=3 / TOLERATED=1。
