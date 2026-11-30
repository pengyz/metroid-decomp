# f484 逐帧入口对照：emu 3 次世界更新 vs Rust 2 次翻转

> 任务 #241。只读取证：emu 侧沿用 `analysis/traces/case-span227rom.cputrace.log`（`f=hf+15`）
> 与同 run 的 frames/capture；Rust 侧用 `game-shell-pc --trace rom` 在**同一条 inputlog**
> 生成的脚本上重跑 490 帧。`crates/` 零改动。

> **【2026-11-30 更正，#242】本文的 §0.2/§0.4、§2 读法、§4 B 与 §5 中「f481 前 bit6 相位偏移（B）」已被证伪，主张撤回；原文保留不删。**
> 否证：标准双腿 `python3 tools/tas_replay_diff.py replay --inputlog movies/lordtom-metroid-100p.inputlog --frames 600 --out /tmp/r242 --allow-rust-missing`
> → **0/600 分歧、首分歧无**；同一 run 的 `emu w.ens` vs Rust `iram[0x300:0x400]` 在 f466/f481/f484 均 **0B**。
> 伪差来源：本文的 Rust 列来自 `game-shell-pc --script` 辅助跑，它整体领先标准腿/emu **1 帧**（f466 槽值=emu f467，f484=emu f485）。
> 详细复核与修正后的最小修复规格见 [`docs/spec/f482-span-fix-plan.md`](../spec/f482-span-fix-plan.md)。
> 仍成立：f482/f483 emu 照跑 `F345=1/F351=6/F3AA=6/F37F=2`、Rust span 整帧不跑（A）；该缺口在 f484 已被奇偶抵消，不构成首分歧。

## 0 结论

1. **f482、f483 两帧**：emu 的 `UpdateAllEnemies` 完整跑了（`F345=1, F351=6, F3AA=6, F37F=2`），
   Rust 为 **0/0/0/0**（span 帧跳过整个敌更新）。这是本窗口最明确的一处差。
2. **f481 已经差**：两边的计数相同，但槽 `data05` 的 bit6 相位相反；f482/f483 因为 Rust
   不翻而“碰巧同相”，f484 起又恢复相反。因此「单帧哪个更新少跑」之外，还有一个
   **进入本窗口前就存在的相位偏移**（B，区间 ≤f481）。

   > **【2026-11-30 更正，#242】此条撤回。** 标准双腿 600 帧 0/600 分歧、f466/f481/f484 页面 0B；「相位相反」是辅助跑领先 1 帧的伪差，不是引擎状态。详见文首更正块与 `docs/spec/f482-span-fix-plan.md`。
3. **槽4/5 的 X 在 f481–f486 内每帧只 +0 或 +1**（emu 与 Rust 都是），没有出现单帧 +2。
   所以 **Crawler 移动门不是本窗口差的来源**；X 的差异来自「该帧有没有跑更新」的累计，
   不是门分支少走一步。
4. 因此本窗口没有单一根因：**f482/f483 整帧漏更新（A） + f481 起的 bit6 相位偏移（B）**。
   只补 span 帧更新，f482/f483 的计数会合上，但相位会在全窗口反向（多翻两次），
   首分歧仍不会后移；要同时补 f481 之前的那一次奇偶偏移。

   > **【2026-11-30 更正，#242】「f481 前相位偏移」撤回，不需校正、也不应实现校正。** 真实缺口只剩 f482/f483 整帧不跑世界更新（A）；且该缺口在标准双腿下到 f484 已页面 0B、600 帧无分歧，属保真缺口而非首分歧修复。实现规格见 `docs/spec/f482-span-fix-plan.md` §3。

## 1 取证方法与口径

### 1.1 emu 侧

- cputrace：`analysis/traces/case-span227rom.cputrace.log`，`hf` 为 harness 局部帧，
  `f=hf+15`（#227 已用 22 650/22 652 两行核对）。本窗口 f481–f486 对应 hf466–hf471。
- 计数：按 `memop=` 精确匹配入口地址。该 log **只 trace 了** `CB29/F345/F351/F37F/EA2B/E54A/EAAA`，
  **没有 F3AA**；F3AA 计数取自同一 inputlog、同一 hf 的 `analysis/traces/case-f351-230.cputrace.log`
  （hf466–471 六个 hf 均为 6 次，且该探针的 ctwindow 覆盖这些帧）。
- 槽值：`$0400+16*i+5`（data05）、`+1`（X 低字节）、`data05 & 1`（X 高位），
  来源为同 run 的 `case-span227rom.frames.jsonl`；f482、f483 的 frames 行缺失，
  f482 用同 run 的 `case-span227rom_f00482_s482.ram.hex` 补（该页与 f484 相同，是 data05 每帧翻转的周期现象，不是文件标签错）；**f483 的帧行和同 run capture 都没有，
  本表该格写“缺”**（`case-f351-cap230` 的 f483 是另一 run 的相位，实测 f484 槽值与 span227rom 相反，不混用）。

### 1.2 Rust 侧

- **【2026-11-30 更正，#242】以下 Rust 列是 `game-shell-pc --script` 辅助跑，整体领先标准腿/emu 1 帧；逐帧对 emu 的相位/首差结论作废，仅计数结构可参考。** 标准腿用 `tas_replay_diff.py`（600 帧 0 分歧）。
- 输入脚本：`tools/scenarios/check_door_chain.py:inputlog_to_script` 的同源换算
  （inputlog 第 f 行 = Rust 帧 f+1 消费），生成 1..490 的区间脚本 `/tmp/r241-script.txt`。
- 运行：
  `./target/debug/game-shell-pc --headless --script /tmp/r241-script.txt --frames 490 --trace rom --trace-out /tmp/r241-rom.jsonl`
  → rc=0，490 行 JSONL；字段 `f345/f351/f3aa/f37f/uip/slots[6].{data05,x,x_high}`。
- `uip` 在本仓的定义是「进入 `main_loop_iter` 的次数」（`frame/rom_trace.rs:1-11`），
  本表把它与 emu 的 `CB29`（`UpdateWorld`）并排；两者是相近但不是同一层（见 §4 边界）。

## 2 并排表（f481–f486）

计数（emu：F345/F351/F3AA/F37F/CB29；Rust：f345/f351/f3aa/f37f/uip）：

| f | emu | Rust |
|---|---|---|
| 481 | 1 / 6 / 6* / 2 / 1 | 1 / 6 / 6 / 2 / 1 |
| 482 | 1 / 6 / 6* / 2 / 1 | **0 / 0 / 0 / 0 / 0** |
| 483 | 1 / 6 / 6* / 2 / 1 | **0 / 0 / 0 / 0 / 0** |
| 484 | 1 / 6 / 6* / 2 / 1 | 1 / 6 / 6 / 2 / 1 |
| 485 | 1 / 6 / 6* / 2 / 1 | 1 / 6 / 6 / 2 / 1 |
| 486 | 1 / 6 / 6* / 2 / 1 | 1 / 6 / 6 / 2 / 1 |

`*` = F3AA 来自 `case-f351-230` 的补充计数；span227rom 的 cputrace 未 trace F3AA。

六槽 `(data05, X, x_high)`：

| f | 侧 | 槽0 | 槽1 | 槽2 | 槽3 | 槽4 | 槽5 |
|---|---|---|---|---|---|---|---|
| 481 | emu | (64,0,0) | (0,0,0) | (64,0,0) | (0,0,0) | (90,197,0) | (26,102,0) |
| 481 | Rust | (0,0,0) | (64,0,0) | (0,0,0) | (64,0,0) | (26,198,0) | (90,103,0) |
| 482 | emu | (0,0,0) | (64,0,0) | (0,0,0) | (64,0,0) | (26,198,0) | (90,103,0) |
| 482 | Rust | (0,0,0) | (64,0,0) | (0,0,0) | (64,0,0) | (26,198,0) | (90,103,0) |
| 483 | emu | **缺** | **缺** | **缺** | **缺** | **缺** | **缺** |
| 483 | Rust | (0,0,0) | (64,0,0) | (0,0,0) | (64,0,0) | (26,198,0) | (90,103,0) |
| 484 | emu | (0,0,0) | (64,0,0) | (0,0,0) | (64,0,0) | (26,198,0) | (90,103,0) |
| 484 | Rust | (64,0,0) | (0,0,0) | (64,0,0) | (0,0,0) | (90,199,0) | (26,104,0) |
| 485 | emu | (64,0,0) | (0,0,0) | (64,0,0) | (0,0,0) | (90,199,0) | (26,104,0) |
| 485 | Rust | (0,0,0) | (64,0,0) | (0,0,0) | (64,0,0) | (26,200,0) | (90,104,0) |
| 486 | emu | (0,0,0) | (64,0,0) | (0,0,0) | (64,0,0) | (26,200,0) | (90,104,0) |
| 486 | Rust | (64,0,0) | (0,0,0) | (64,0,0) | (0,0,0) | (90,200,0) | (26,104,0) |

读法：f481 两边计数同、bit6 相位反；f482/f483 Rust 0 次更新，emu 每帧 6 次，
所以这两帧两边“碰巧同相”；f484 起两边都继续翻，相位又反，并持续到 f486。

> **【2026-11-30 更正，#242】上表 Rust 列整体错一帧，不能按同一 f 与 emu 对读。** 标准双腿 f481/f484 六槽值与 emu 逐字节相同（0B）。原表保留作历史；正确对照见 `docs/spec/f482-span-fix-plan.md` §1/§6。

## 3 两问

### 3.1 emu 3 次世界更新 vs Rust 2 次翻转，差在哪一帧的哪次迭代？

- f482、f483 是**整帧**：emu `F345=1`（`UpdateAllEnemies` 一次）→ `F351=6`（六槽各一次）
  → `F3AA=6`；Rust 这三个入口都是 0（span 帧直接跳过 `UpdateAllEnemies`）。
- f481、f484、f485、f486 计数相同（都是 6 次 `F3AA`），但 bit6 相位相反，说明差的不是本帧
  「更新次数」，而是**进入窗口时的奇偶相位**：Rust 在 f481 已经比 emu 多翻/少翻一次。
- f482/f483 两边“同相”是假象：emu 翻、Rust 不翻，两个错误相消；f484 起两边都翻，
  相位又回到相反。
- 因此「3 次 vs 2 次」不是同一个单帧的 3 次对 2 次，而是：
  **emu 在 f482/f483 各多一次完整更新（2 帧 × 6 槽 = 12 次槽入口），Rust 为 0；
  窗口起点 f481 另有 1 次相位差（B）。**

### 3.2 槽4/5 X 的 +1/+2 是否由 Crawler 移动门造成？

逐帧 X 差（`ΔX`，同侧相邻帧）：

| f | emu 槽4/槽5 | Rust 槽4/槽5 |
|---|---|---|
| 481→482 | +1 / +1 | 0 / 0 |
| 482→483 | 缺 / 缺 | 0 / 0 |
| 483→484 | 缺 / 缺 | +1 / +1 |
| 484→485 | +1 / +1 | +1 / +1 |
| 485→486 | +1 / 0 | +1 / 0 |

- 两侧单帧 ΔX 都只有 0 或 +1，**没有单帧 +2**；`CrawlerMovementRoutinesTable` 的
  主轴+换轴探径在单次 `UpdateEnemy` 里最多写一次 X（#232 已定界）。
- 所以槽4/5 的 X 差不是 Crawler 门分支少走一步，而是**f482/f483 Rust 没跑更新**，
  以及 f481 起的相位差；一旦某帧不更新，X 就少 +1，累计到后面看像「+2」。
- 结论：Crawler 移动门 **不是**本窗口根因；把它当修复点会改错层。

## 4 根因与区间

- **A（观测直接支持）**：Rust 在 span 帧 f482/f483 整帧跳过 `UpdateAllEnemies`；
  emu 同两帧完整跑 `F345/F351/F3AA/F37F`。这是 f484 页面差（10B）的直接来源。
- **B（区间）**：f481 两边计数相同而 bit6 相位相反 ⇒ 在 f481 之前已发生一次
  「更新奇偶」偏移；本卡不定位到具体帧，区间 ≤f481，需要用同一 `--trace rom`
  向前扫描到两边计数首次相同但 bit6 首次相反的那一帧（升 A 探针：扫 f450–f481，
  找 `f3aa` 计数相等而 `data05` 相位相反的**最早**帧，再查那一帧的 span/lag 写）。
- 不能把两件事合并成「Crawler 相位」：单帧 ΔX 无 +2，且 f481 计数相同仍差。

> **【2026-11-30 更正，#242】§4 的 B 撤回。** 标准双腿下 f481 页面 0B，不存在「进入窗口前的奇偶偏移」；f482/f483 的 A 成立，但只是保真缺口，不产生首分歧。修正版规格见 `docs/spec/f482-span-fix-plan.md`。

## 5 预测与否证

- **只补 span 帧更新**（f482/f483 让 `UpdateAllEnemies` 跑起来）：
  - 预测 P1：`--trace rom` 在 f482/f483 从 `0/0/0/0` 变为 `1/6/6/2`；
  - 预测 P2：f482/f483 的槽 `data05` 由“碰巧同相”变为“反向”（多翻两次）；
    f484 页面差不一定缩小，首分歧不应晚于 f481。若只做这一步就变绿，说明比较面或
    相位定义有误（否证）。
- **同时修 f481 前的相位**（首个奇偶偏移帧补一次更新）：

  > **【2026-11-30 更正，#242】此预测作废：f481 前相位是伪差，不应修。** 修正后的预测见 `docs/spec/f482-span-fix-plan.md` §5（实现后 2400 帧首分歧仍 f1904 `$0431` 4B）。
  - 预测 P3：f481–f486 六槽 `data05/X` 全等，首分歧移到 ≥f487；
  - 否证：若仍停在 f484，说明还有第三条路径（不是 span、不是相位）；若 f487 起出现
    X 单帧 +2，说明 Crawler 门另有分支，需重开 #232 的结论。

## 6 边界

- f483 的六槽值缺：`case-span227rom` 无帧行、无同 run capture；`case-f351-cap230`
  的 f483/f484 是另一 run 的相位（f484 槽4/5 与 span 相反），不混用。
- emu F3AA 计数取自另一探针 `case-f351-230`（同 inputlog、同 hf，ctwindow 覆盖），
  不是 span227rom 的 cputrace 直接输出；两探针在 F345/F351/F37F 上逐帧一致。
- Rust 的 `uip` 是 `main_loop_iter` 次数，emu 的 `CB29` 是 `UpdateWorld` 入口；
  本表只作量级对照，不作为逐指令等价。
- Rust 运行未带 `--lag-oracle`（本卡只对照 span 帧，不改帧表）；带表后的首分歧不在本表范围。
- 本卡只写本文件；`crates/`、`tools/` 零改动。

## 7 复跑

```sh
# emu 计数（已存在产物）
python3 - <<'PY'
import re,collections
c=collections.defaultdict(collections.Counter)
for line in open('analysis/traces/case-span227rom.cputrace.log'):
    m=re.search(r'hf=(\d+).*memop=([0-9A-F]{4})',line)
    if m:c[int(m.group(1))][m.group(2)]+=1
for f in range(481,487):
    print(f, {a:c[f-15][a] for a in ('F345','F351','F37F','CB29')})
PY

# Rust 计数（重建脚本后重跑）
python3 - <<'PY'
from pathlib import Path
import sys; sys.path[:0]=['tools/movie_ref','tools']
from movie_import import read_inputlog
B=['right','left','down','up','start','select','b','a']
t=read_inputlog(Path('movies/lordtom-metroid-100p.inputlog'))
lines=[]; prev=None; start=None
for f in range(1,491):
    p=t.get(f-1,(0,0,0))[0]; k='+'.join(B[b] for b in range(8) if p>>b&1) or 'NONE'
    if k!=prev:
        if prev is not None: lines.append(f'{start}-{f-1} {prev}')
        start,prev=f,k
lines.append(f'{start}-490 {prev}')
Path('/tmp/r241-script.txt').write_text('\n'.join(lines)+'\n')
PY
./target/debug/game-shell-pc --headless --script /tmp/r241-script.txt --frames 490 \
  --trace rom --trace-out /tmp/r241-rom.jsonl
sed -n '481,486p' /tmp/r241-rom.jsonl
```
