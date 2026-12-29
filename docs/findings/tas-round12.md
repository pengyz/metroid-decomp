# TAS 第十二轮：f22895 `$0441` Crawler 相位卡的前提否证（无补丁）

> 本文件是 #178 的交付物。结论先行：**卡面要求的「落地 #175 的 Crawler 相位修复」没有可落地的补丁**——#175 规格明确不提出补丁；当前 HEAD 的两轮同 run 配对读数里，「emu 六槽停翻」形状都不复现，且 `f22895` 邻域的 `$0441` 两侧逐帧相等。因此本卡按否证交付：卡面第 1、2 条标 **N/A（前提被否证）**，不写代码。

## 0. 结论表

| 项 | 读数 | 判据/口径 |
|---|---|---|
| 卡面前提 | 「按规格加 f22895–f22904 的 `$0441` 断言，旧代码必须红」 | 规格 §5.1/§5.4：**无补丁** ⇒ 不存在旧红新绿的最小变更 |
| 规格裁定 | §0.4/§5.1「不建议改 Crawler 代码，也不建议加 tick 补丁」 | `docs/spec/crawler-phase-fix-plan.md:13`、`:125` |
| 当前 HEAD 首分歧 | `f1861 $0401` offset1 emu110/rust109 **8B** | `/tmp/r178/paired/report.json`，未前移（卡面第 3 条前半满足） |
| f22800–23000 `$0441` | 不同帧 **0** | emu `w.ens[0x41]` vs rust `iram[0x400+2*16+1-0x100]` |
| 「emu 停翻 / rust 翻转」形状 | **0 帧** | 六槽 `data05` bit6 逐帧形状比对 |
| 旧 trace 的 f22895 `$0441` 8B | 不复现（旧 HEAD `847fac49`） | 按规格 §2 作废 |

## 1. 冲突原文（为什么不能写补丁）

- 卡面（#178）：①「改前必红：按规格加 f22895–f22904 的 `$0441` 断言，旧代码必须红」②「实现：只按 `docs/spec/crawler-phase-fix-plan.md` 的最小变更」。
- 规格 `docs/spec/crawler-phase-fix-plan.md`：
  - `:13`（§0.4）「因此本卡**不建议改 Crawler 代码，也不建议按『Rust 早一帧』加 tick 补丁**。正确的下一步是用与 Rust 同采样点的新整片 trace 复核；若复核仍出现停拍，则按 §5.3 另开卡定位；本卡不写补丁。」
  - `:125`（§5.1）「因此本卡**不提出一行式补丁**，只给复验门槛和禁止项，避免把原版没有的『补一帧』引入。」
  - §5.4「卡面第 5 条（修复后 f22895–f22904 全等）：本卡无补丁 ⇒ **N/A**」。
  - §5.3 禁止项：不加帧号/房号特判、不改 `crawler_move_gate`、不插一帧延迟、不改 `LOAD_BASE_CYCLES`。

⇒ 这张卡的两条要求互斥：要「落地修复」，但被引用的规格说「没有修复」。按纪律不做为了交差而写的特判，故按否证交付。

## 2. 两轮同 run 配对读数

两轮都用**同一次 replay 的两腿产物**配对（emu 侧 `w.ens` 是 `$0400-$04FF` 顺序字节；rust 侧 `iram` 从 `$0100` 起，`$0441` 取 `0x400+2*16+1-0x100`）：

| 轮次 | HEAD | 命令 | `report.json` sha256 |
|---|---|---|---|
| #174 整片 | `1d83dc9d` | `replay --frames 120540 --allow-rust-missing` | `6c2f434f…80d404` |
| 本轮 | `0ee5c851`（含 #176 与 baseline 1320） | `replay --frames 23000 --allow-rust-missing` | `acc8f71b…8a5d58` |

本轮命令与读数（原样）：

```
nohup python3 tools/tas_replay_diff.py replay --inputlog movies/lordtom-metroid-100p.inputlog \
  --frames 23000 --out /tmp/r178/paired --allow-rust-missing --timeout 1800
→ [tas] 报告: /tmp/r178/paired/report.json / report.md
→ 分歧帧 21113/23000（比较 22945 帧）；首分歧 {'frame': 1861, 'field': '$0401', 'offset': 1, 'emu': 110, 'rust': 109, 'diff_bytes': 8}
```

（`coverage_note`：「判等覆盖 22945/23000 帧，rust 缺 55 帧（前 5: [2, 4, 5, 6, 11]）；缺帧帧退出比较，首分歧可能右移」。）

窗口统计（`f22800..23000`，两侧都在帧表内的帧才计）：

```
$0441 不同帧数：0
data05 bit6 形状不同：87 帧（首帧 22914）
「emu 六槽停翻、rust 翻转」形状：0 帧
```

逐帧对照（当前 HEAD；emu 六槽 = 槽 0–5 的 `data05`）：

| 帧 | X4 emu/rust | emu data05 | rust data05 | `$0441` |
|---|---|---|---|---|
| 22890–22894 | BC/BC | 5A 1E 56 1B 56 1E | 58 1D 56 1A 56 1F | EQ |
| **22895** | BC/BC | 5A 1E 56 1B 56 **1A** | 58 1D 56 1A 56 **1F** | EQ |
| 22896 | BC/BC | 1A 5E 16 5B 1A 5A | 18 5D 16 5A 1A 5F | EQ |
| 22897–22906 | BC…C3 两侧同 | 六槽整体翻转 | 六槽整体翻转 | EQ |

读法：
- **两侧在 `f22896` 同步完成六槽 bit6 翻转**；`f22895` 只有槽 5 翻转，两侧一致。
- 低半字节的差（`5A` vs `58`）是 #176 修复点之前的既有残差级联，与 `$0441` 无关（本窗口 `$0441` 为零差）。
- 因此 §5.2 的第 2 条门槛「停拍形状仍在」**不成立**，按 §5.3 不得加 tick 补丁。

## 3. 旧 trace 为什么作废

规格 §2 指出旧 trace（HEAD `847fac49`，`analysis/tas-100/emu/seg-020000-030000.jsonl` + `rust/full.state.jsonl`）在 `f22895` 量到 `$0441` 8B 差，但那是**跨 run 拼配 + 相位错位**的产物：mu 与 rust 不是同一采样点，且 emu 侧当时出现「六槽全体停翻」。用同 run 配对（本轮与 #174）复核后，该形状 0 帧出现 ⇒ 旧 trace 那条读数不能作为缺陷证据，本卡不以它为前提。

## 4. 门禁与边界

- 未改任何 `crates/`、`tools/`、`oracle/` 代码；本卡只新增本文档。
- `cargo test -q -p legacy-core`：`passed=1227 failed=0 ignored=1`（同 #176 后的基线计数）。
- `gates/cli.py check`：`SUMMARY: PASS=24 FAIL=0 SKIP=3 TOLERATED=1`、`CHECK: PASS`（7.96s）；`ratchet:rust_test_count 1320/1320 OK`。
- 规格文件 `docs/spec/crawler-phase-fix-plan.md` 已在 `0586e448` 入库（此前是未跟踪状态），本文件引用的是入库版。

## 5. 复跑清单

```bash
# 1) 两腿配对重采（当前 HEAD；约 8–10 分钟）
python3 tools/tas_replay_diff.py replay --inputlog movies/lordtom-metroid-100p.inputlog \
  --frames 23000 --out /tmp/r178/paired --allow-rust-missing --timeout 1800

# 2) 窗口比对（$0441 与 data05 bit6 形状）
python3 - <<'PY'
import json
E={};R={}
for line in open('/tmp/r178/paired/emu-traces/tas-lordtom-metroid-100p-23000.frames.jsonl'):
    r=json.loads(line); E[r['f']]=bytes.fromhex(r['w']['ens'])
for line in open('/tmp/r178/paired/rust.state.jsonl'):
    r=json.loads(line); R[r['f']]=bytes.fromhex(r['w']['iram'])
d41=[];shape=[];prevE=prevR=None
for f in range(22800,23001):
    e=E.get(f); r=R.get(f)
    if not e or not r: continue
    if e[0x41]!=r[0x441-0x100]: d41.append(f)
    eb=tuple((e[k*16+5]>>6)&1 for k in range(6)); rb=tuple(((r[0x400+k*16+5-0x100])>>6)&1 for k in range(6))
    if prevE is not None and eb==prevE and rb!=prevR: shape.append(f)
    prevE,prevR=eb,rb
print('$0441 diff:',len(d41),d41[:8])
print('stall-shape:',len(shape),shape[:8])
PY
```

## 6. 证据指针

| 证据 | 指针 |
|---|---|
| 本轮配对产物 | `/tmp/r178/paired/{report.json,rust.state.jsonl,emu-traces/tas-lordtom-metroid-100p-23000.frames.jsonl}`（仅可再生区，不入库） |
| 本轮 report sha256 | `acc8f71b31486866b0cdce93dbad7e5870d65d0a431bce9124f2cd89e68a5d58` |
| 本轮 emu trace sha256 | `7f416fde09104b1cb37dbb915935f4d7c17a922a6f82e352acff533ce1bae7f2` |
| 本轮 rust 状态 sha256 | `1f33a427e929a7948898c406373948deb973b43969685ae121be6b89cfc0bb50` |
| #174 整片 report sha256 | `6c2f434f0661eb49a0b87ae01bb6130d9c97693e8f9569d2ead85de86a80d404` |
| 规格（已入库） | `docs/spec/crawler-phase-fix-plan.md`（§0.4 `:13`、§5.1 `:125`、§5.4、§5.3） |
