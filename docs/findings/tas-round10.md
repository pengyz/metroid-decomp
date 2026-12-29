# TAS 第六轮整片基线（#170 之后）

> 一张卡一行结论：**整片 120540 帧的可比面是 120330 帧（rust 未 tick 210 帧），
> 首分歧仍是 `f1658 $0426`（emu 0 / rust 17，diff 1 B），与上一轮 `tas-round9.md`
> 记录的同一处一致；L1 = `FAIL-UNREACHED`（如实保留），13 段路径因工具缺参跑不了（给最小修）。**

## 0. 树锚

| 项 | 值 | 取法 |
|---|---|---|
| HEAD | `1d83dc9da1ca0c9efd1964b60def2e228e85f4e9` | `git rev-parse HEAD`（跑前、跑后同值） |
| 工作树 | `?? docs/spec/f1658-fix-plan.md`、`?? docs/spec/crawler-phase-fix-plan.md`（均为他人未跟踪文件） | `git status --porcelain` |
| 影片输入 | `094de4afdc1eff604002bbb144d40f36918833b3c211ed67f0f0b75c231b68b8` | `sha256sum movies/lordtom-metroid-100p.inputlog`（= `tools/tas_authenticity_manifest.json` 的 `input.sha256`） |
| rust 二进制 | `ab7b5fc2f6fdfca3864059bda57d97627e6e4bf6326ee3ca957d1e93fe16dc41` | `cargo build -q -p legacy-core --bin rust_screenshot` 后 `sha256sum target/debug/rust_screenshot` |
| ROM | `e6e6b7014685adae447ebb3833242815747bc1e5df83ade79f693fb67cf565b6` | 同 manifest `rom.sha256`（L0 校验通过） |
| L0 | `[tas] AUTH-OK 身份锚匹配` | replay 内 `--auth-out` 前置 |

产物指纹（本报告所有数字都出自这两份文件）：

| 产物 | sha256 |
|---|---|
| `/tmp/r174/whole/report.json` | `6c2f434f0661eb49a0b87ae01bb6130d9c97693e8f9569d2ead85de86a80d404` |
| `/tmp/r174/whole/report.md` | `495a959648eef9b2873bac132699c9624355910d4cf46090be72c99b76efe239` |
| `/tmp/r174/whole/rust.state.jsonl` | `6e0314ab2040d2479f8dc8ef27f5fc91d2d5023a8cc3e562b7feb203377137b4` |

## 1. 运行命令与退出码

**1.1 卡面要求的 13 段路径——被工具缺陷挡住（EXIT=1）**

```
python3 tools/tas_replay_diff.py replay \
  --inputlog movies/lordtom-metroid-100p.inputlog \
  --segments 10000 --out /tmp/r174/full \
  --allow-rust-missing --timeout 900 --auth-out /tmp/r174/auth
```

- rust 腿完成（67.0s，`/tmp/r174/full/rust/full.state.jsonl`），随后崩在写 coverage：

```
NameError: name 'update_frames' is not defined
  File "tools/tas_replay_diff.py", line 1284, in write_coverage
  File "tools/tas_replay_diff.py", line 1206, in run_segments
```

- 实测 `real 251.16 / EXIT=1`；**段执行本身是成功的**（`/tmp/r174/full/checkpoints/cp-010000.{json,mss}` 已落盘），崩点在报告落盘。
- 根因（A 级，读码）：`write_coverage()`（`tools/tas_replay_diff.py:1257-1259`，可选参只有 `rust_anchor`）在 `:1284` 无条件引用 `update_frames`，而两个调用点（`:1206`、`:1214`）都没传；该变量只在 `run_segments`（`:1098`，`axis == "updates"` 时才赋值）与非分段路径（`:715`）作用域里。引入自 `147f5da5`（#150 B1 `--axis` 兼容模式）。
- 最小修（**本卡未执行**，`tools/` 不在 writeScope `docs/findings/tas-round10.md`）：

```diff
-def write_coverage(out: Path, inputlog: Path, frames: int, seg: int, args,
-                   entries: list[dict], ran_to: int, have: int,
-                   rust_anchor: dict | None = None) -> None:
+def write_coverage(out: Path, inputlog: Path, frames: int, seg: int, args,
+                   entries: list[dict], ran_to: int, have: int,
+                   rust_anchor: dict | None = None,
+                   update_frames: set[int] | None = None) -> None:   # #174：沿用 axis=updates 的输入变更帧
@@
-        write_coverage(out, inputlog, frames, seg, args, entries, ran_to, have,
-                       rust_anchor=rust_anchor)
+        write_coverage(out, inputlog, frames, seg, args, entries, ran_to, have,
+                       rust_anchor=rust_anchor, update_frames=update_frames)
```

（两处调用点各一处，另 `:1284` 保持不变即可通过 `axis="frames"` 下的 `None` 分支。）

**1.2 兜底：非分段整片（EXIT=0，本报告主读数来源）**

```
nohup python3 tools/tas_replay_diff.py replay \
  --inputlog movies/lordtom-metroid-100p.inputlog \
  --frames 120540 --out /tmp/r174/whole \
  --allow-rust-missing --timeout 2400 > /tmp/r174/whole.log 2>&1
```

- `real 2091.61s`（34.9 分钟）、`EXIT=0`；日志尾部：

```
[tas] 报告: /tmp/r174/whole/report.json / /tmp/r174/whole/report.md
[tas] 分歧帧 118701/120540（比较 120330 帧）；首分歧 {'frame': 1658, 'field': '$0426', 'offset': 38, 'emu': 0, 'rust': 17, 'diff_bytes': 1}
```

## 2. 整片读数（`report.json` → `coverage` / `compare`）

| 指标 | 读数 | 说明 |
|---|---|---|
| 目标帧数 | 120540 | 影片 `frames` |
| emu 腿帧数 | 120540 | `coverage.emu_frames`；emu 缺帧见 `compare.emu_missing_frames: []`（该字段在 `compare` 层，不在 `coverage`） |
| rust 腿帧数 | 120330 | `coverage.rust_frames` |
| rust 未 tick 帧 | **210** | `coverage.rust_missing`（span/载房窗一跳多帧，记为不可比、不算一致） |
| 可比帧 | 120330 | `compare.compared` |
| 判等覆盖率 | **99.83%** | `120330 / 120540` |
| 分歧帧 | 118701 | `compare.diverge_frames`（首分歧之后持续漂移的帧数，**不是** 118701 个独立缺陷） |
| deterministic | `true` | `report.json.deterministic` |
| 判等面 | `$0400-$04FF`（逐帧 sha256，`tag=ens`） | `input.range` / `input.tag` |
| wall time | 2091.61s real（user 3262.08s） | `/usr/bin/time -p` |

`rust_missing` 的前几帧：`[2, 4, 5, 6, 11, 12, 13, 21, 22, 23, 24, 25, 26, 27, 482, 483, 672, 673, 674, 947, 948, 1136, 1137, 1309, 1310, 1572, 1573, 1574, 1901, 1902, 2253, 2254, 2426, 2427, 4519, 4520, …]`
——载房窗与「一跳多帧」处成对出现。分布（按连续段统计，共 70 段）：**2 帧段 40 个、3 帧段 15 个、5 帧段 7 个、7 帧段 7 个、单发 1 个**（40×2+15×3+7×5+7×7+1=210），与 #164 的 `dropped` 计数同源；本轮未改这部分，只如实记账。

## 3. 首分歧与上一轮对照

| 轮次 | 首分歧 | emu / rust | diff_bytes | 产物 / 出处 |
|---|---|---|---|---|
| 第五轮（#164 后） | `f1575 $0410` | 155 / 154 | 4 | `tas-round8.md`（该轮产物已轮换，报告内未留 sha） |
| 第六轮（#170 修复后） | `f1575 → f1658 $0426` | 首分歧后移 | — | `tas-round9.md` §3（未留 sha） |
| **本轮（#170 之后整片）** | **`f1658 $0426`** | **0 / 17** | **1** | `/tmp/r174/whole/report.json`，sha256 `6c2f434f0661eb49a0b87ae01bb6130d9c97693e8f9569d2ead85de86a80d404` |

- 与 `tas-round9.md` 的同址读数（同帧、同字段、diff 1 B）**完全一致** ⇒ 本轮整片没有引入新分歧，`#170` 的 `$0410` 修复在 120540 帧尺度上仍然成立。
- `f1658 $0426` 的归属仍按 `tas-round9.md` §4：`InitEnemyMotion` 的 `speedSubPixelY` 清零只在某些朝向置 0，Rust 的 `enemy/facing` 支未复现该条件；属既有残差（下一张卡的输入）。
- `diverge_frames = 118701 / compared 120330` 说明**首分歧之后整体仍在漂移**（`$0400-$04FF` 面），这与前几轮一致：一旦 `$0426` 分叉，`ens` 面的其它字节随 AI/物理推进继续分化。它不能当作「118701 个缺陷」，只能当作「分歧之后不可再用于逐帧判等」的记账。

## 4. L1 / L2 结论（按 `docs/spec/tas-replay-authenticity.md` 四态）

> **取证来源先说明**：下面这份 L1 判定来自 **`#169` 那轮的 `analysis/tas-100` 尾段产物**（同一 inputlog `094de4af…`、同一 ROM、同一 manifest 锚；本轮 replay 的 L0 另行通过、`deterministic=true`），
> **不是**本轮 `/tmp/r174/whole` 自己判的——非分段跑不落 checkpoint，`judge --run /tmp/r174/whole` 会直接拒判：
> `AUTH-ERROR 缺少 checkpoint: /tmp/r174/whole/checkpoints/cp-120540.json`（已实跑，退出码 **1**）。
> 所以那四行末帧读数属于 `analysis/tas-100`；「本片未认证」的结论仍成立（同一影片、同一输入），但要把它读成「沿用既有判定」，不能读成「本轮产物自判」。

**L1 = `FAIL-UNREACHED`**（判定命令，**读的是 `#169` 的产物目录**）：

```bash
python3 tools/tas_authenticity.py judge --run analysis/tas-100 --auth-out /tmp/r174/auth155
# 本轮产物自判会失败（非分段无 checkpoint，退出码 1）：
#   judge --run /tmp/r174/whole → AUTH-ERROR 缺少 checkpoint cp-120540.json
```

```
L1 FAIL-UNREACHED: 末帧 EndingType==0，末段 540 帧无 AtEnding==1、无 IsCredits>=1 ⇒ 本跑未认证
  末帧读数: GameMode($1D)=1 MainRoutine($1E)=4 IsCredits($7B)=0 CreditPageNumber($80)=0
            EndingType($6872)=0 AtEnding($6883)=0 SamusAge($687D)=169
  末段 540 帧（f120000..f120539）：AtEnding==1 0 帧、IsCredits>=1 0 帧
AUTH-REPORT emu-only: /tmp/r174/auth155/auth-emu-only.json（may_judge_rust=False）
AUTH-REPORT both:     /tmp/r174/auth155/auth-both.json（rust_verdict=NOT_JUDGED）
```

- 口径：判 L1 用的是仓库内既有 `analysis/tas-100` 尾段产物（同一 ROM、同一影片、同一 manifest 锚；L0 在本轮 replay 里另行通过）。`/tmp/r174/whole/` 自己只采 `$0400-$04FF`，**没有**末段 L1 变量、也没有 checkpoint，故本轮无法自判——这是工具链的现状，不是本轮读数缺失。
- **不得**把本轮报告当作「100% 通关对拍」的证据：`FAIL-UNREACHED` 意味着影片在 Mesen2 里根本没走到结局，Rust 侧「一致」最多只能说到 `f1658` 之前。

**L2 = `L2-DEGRADED`**：本轮只做 RAM 面逐帧判等（`$0400-$04FF`），没有对门/镜头/渲染做语义层断言；按 #171 的分层口径，L2（场景级不变量）在本片覆盖为 0，**显式降级记账**，不冒充「L2 通过」。

## 5. 缺口与边界（本轮没有解决的）

1. **13 段 fail 计数缺失**（卡面第 2 条的一半）：`--segments` 路径被 §1.1 的 `NameError` 挡住；段执行与 checkpoint 可复现（`cp-010000` 已落盘），只是报告落盘崩溃。修法与复跑命令已在 §1.1 给出，修完可直接 `--resume`。
2. **判等面只有 `$0400-$04FF`**：零页、WRAM、PPU/渲染面均未比；像素级差异不在本卡证据内。
3. **`rust_missing=210` 帧不可比**：这 210 帧不能算「一致」，覆盖率按 99.83% 记，不四舍五入成 100%。
4. **非分段路径不落 `env` 指纹**：`report.json` 只有 `compare/coverage/deterministic/input/shots` 五个键（分段路径才写 `env`），所以 HEAD/二进制锚由 §0 手工记录并附产物 sha256。
5. **未做 L4 / `check` 回归**：本卡只产出 `docs/findings/tas-round10.md`，`crates/`、`tools/` 零改动；`check` 的读数在提交说明里附（无源码变更时应与 HEAD 一致）。
6. **Mesen 单实例**：开工前清掉一个无驱动的孤儿 Mesen（PID 712488，`case-killenemy-probe.lua`，日志已归档），过程已在 Thread 披露。

## 6. 复跑清单

```bash
# 0) 树锚
git rev-parse HEAD && git status --porcelain
sha256sum movies/lordtom-metroid-100p.inputlog target/debug/rust_screenshot

# 1) 整片（本报告主读数，约 35 分钟）
python3 tools/tas_replay_diff.py replay \
  --inputlog movies/lordtom-metroid-100p.inputlog --frames 120540 \
  --out /tmp/r174/whole --allow-rust-missing --timeout 2400

# 2) 首分歧
python3 -c "import json;d=json.load(open('/tmp/r174/whole/report.json'));print(d['compare']['first_divergence'],d['compare']['compared'],d['compare']['diverge_frames'])"

# 3) L1 四态（沿用 #169 的 analysis/tas-100 尾段产物；本轮 /tmp/r174/whole 无 checkpoint，
#    judge --run /tmp/r174/whole 会以 AUTH-ERROR 缺 cp-120540.json 退出 1——已实测）
python3 tools/tas_authenticity.py judge --run analysis/tas-100 --auth-out /tmp/r174/auth155

# 4) 13 段（修 §1.1 的 write_coverage 后）
python3 tools/tas_replay_diff.py replay \
  --inputlog movies/lordtom-metroid-100p.inputlog --segments 10000 \
  --out /tmp/r174/full --allow-rust-missing --timeout 900 --auth-out /tmp/r174/auth
```

## 7. 证据指针

| 证据 | 级别 | 位置 |
|---|---|---|
| 树锚与 L0 通过 | A | §0；`[tas] AUTH-OK` 日志行 |
| 整片读数（120540/120330/99.83%/f1658） | A | `/tmp/r174/whole/report.json`（sha256 §0） |
| 首分歧逐字段 | A | `report.json.compare.first_divergence` = `{frame:1658, field:"$0426", offset:38, emu:0, rust:17, diff_bytes:1}` |
| 13 段崩溃与根因 | A | `tools/tas_replay_diff.py:1284` + traceback（§1.1） |
| L1 四态与末帧读数 | A | `/tmp/r174/auth155/auth-emu-only.json`、`auth-both.json` |
| 上一轮同址对照 | A | `docs/findings/tas-round9.md` §3 |
