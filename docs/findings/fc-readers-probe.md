# span 窗口三条读 FC 路径的实测表（F3AA/F852/F345）

> 结论先行：**“bit6 要 FC=210、Crawler 移动门要 211”不成立。** emu 在 f482/f483 的 `$2D` 是 210，`F3AA` 与 `F852` 在同一 hf 内读同一个 `$2D`；两条路径都读到 210。#246 的 6B 槽 4 X 差不是 FC 读数不同，而是“在 span 帧重跑一次完整的 `UpdateWorld`”把移动/转向状态多推进了一步。

## 0. 结论

| # | 结论 | 级别 |
|---|---|---|
| 1 | emu f481=210、f482=210、f483=210、f484=211（`$2D`，watch 实读） | A |
| 2 | f481–f484 每帧 `F345=1/F3AA=6/F852=2/C0C7=1`；三条读 FC 的路径都在同一 hf 内 | A |
| 3 | `F3AA`（`eor FrameCount`）与 `F852`（`adc FrameCount`）读同一 `$2D`；f482/f483 都是 210，不存在“门要 211” | A |
| 4 | bit6 用的是**自增前**的 FC：f481 翻转用 209（帧末采样已是210）、f482/f483 用210、f484 用210（帧尾才变211）；FC=210 时六槽 `[0,1,0,1,0,1]` | A |
| 5 | #245/#246 的 6B X 差来自 span 重入的移动/外角检查状态，不是 FC 差异 | B（需逐写点升 A） |

## 1. 探针

DSL `/tmp/probe248fc.txt`（场景 `case-f248fc`）：

```text
frames 490
inputlog movies/lordtom-metroid-100p.inputlog
watch 002D
watch 001A
cputrace F3AA
cputrace F852
cputrace F345
cputrace C0C9
cputrace C0D3
ctwindow 0 490
ctwrite 002D
capture 481 c481
capture 482 c482
capture 483 c483
capture 484 c484
```

复现命令（合成 hf 打点）：

```bash
python3 tools/scenario_run.py run /tmp/probe248fc.txt --timeout 300
```

产物：`analysis/traces/case-f248fc.{cputrace.log,frames.jsonl,ctwrite.log,run.json}`；4 张 capture。`ctwrite 002D` 受“每地址首 12 笔实录”上限（`tools/scenario_capture.lua:486`），只落盘 f18–f25 的 12 笔，**不能用于 f481 窗口**；f481 的值改用 `watch 002D` 的逐帧帧表（每帧采样）。

## 2. 三条读者逐帧表

`$2D` 列=帧末采样（`watch`）；bit6 列=capture 实读（即该帧翻转时点）；两者不是同一时刻。

| 帧 | `$2D`（帧末） | `C0C7`（lda #0，inc 之后） | `F345` | `F3AA` | `F852` | 六槽 bit6（capture） |
|---|---|---|---|---|---|---|
| f481 | 210 | 1 | 1 | 6 | 2 | `[1,0,1,0,1,0]`（翻转用 FC=209） |
| f482 | 210 | 1 | 1 | 6 | 2 | `[0,1,0,1,0,1]` |
| f483 | 210 | 1 | 1 | 6 | 2 | `[0,1,0,1,0,1]` |
| f484 | 211 | 1 | 1 | 6 | 2 | `[0,1,0,1,0,1]` |

说明：`C0C7` 是 `prg7_engine.asm:208` 的 `lda #$00`（紧随 `inc FrameCount`），用它证明主循环尾确实执行到 FC 增量点。`F3AA/F852/F345` 的计数按 cputrace `f=` 分组。

## 3. 读点

- `UpdateEnemy_UpdateEnData05Bit6 ;07:F3AA`（`prg7_engine.asm:10728-10744`）：`txa / jsr Adiv16 / eor FrameCount / lsr`，读 `$2D` 做 `(slot^FC)&1`。
- `CrawlerAIRoutine_ShouldCrawlerMove ;07:F852`（`:11689-11701`）：`txa / lsr×3 / adc FrameCount / lsr`，读同一 `$2D`。
- `UpdateAllEnemies ;07:F345`：循环入口，本身不读 FC；它调用上面两条（F3AA 在 F37F 可见性门之后）。
- 三条都在同一次 `UpdateAllEnemies` 迭代内；FC 在主循环尾才变，所以同 hf 内不可能一条读210、另一条读211。

## 4. 对 #245/#246 的判定

| 说法 | 判定 | 依据 |
|---|---|---|
| bit6 要 210 | 成立 | FC210 偶数，六槽 `[0,1,0,1,0,1]`；FC211 反相 |
| Crawler 门要 211 | **否证** | `F852` 在 f482/f483 与 `F3AA` 同 hf、同 FC=210 |
| 单一 FC 不可同时满足 | **否证（作为 FC 解释）** | 两者都读 210；6B X 差不是 FC 差 |
| 6B X 来自 span 重入 | 保留为 B | E2（FC210 + 每 span 帧 `UpdateWorld`）仍 X 40/41；emu 同 FC 只 +1 |

因此 #246 的下一步不是再调 FC，而是拆 `CrawlerInside/OutsideCornerCheck` 与 `ShouldCrawlerMove` 的消费状态：在 `C7xx`（Crawler 入口）与 `F3E6`（AI 返回）之间逐写点记录 X/data0A/方向，确认多出来的一步是哪条分支。

## 5. 可证伪预测

| # | 预测 | 否证判据 |
|---|---|---|
| P1 | 若 FC 解释成立，f482/f483 的 `F852` 应读到211 | 实测读210（本文已否证） |
| P2 | 若 6B 来自移动分支，逐写点应只在 f482 或 f483 多一次 X 写 | 两个 span 帧都无 X 写而 f484 仍多 ⇒ 另有状态 |
| P3 | 保留 span 重入、但只跑 F3AA 不跑移动，应无 12B/6B | 仍有差 ⇒ 重入范围判断错 |

## 6. 复跑与自查

```bash
# 帧表/FC 值
python3 - <<'PY'
import json
for l in open('analysis/traces/case-f248fc.frames.jsonl'):
 d=json.loads(l)
 if d['f'] in (481,482,483,484):
  print(d['f'], d['w']['002d'])
PY

# 每帧路径计数
for f in 481 482 483 484; do
  for a in C0C7 F345 F3AA F852; do
    printf 'f%s %s=%s ' "$f" "$a" "$(grep -c " f=$f .*memop=$a " analysis/traces/case-f248fc.cputrace.log)"
  done; echo
done
```

## 7. 边界与分级

- §2 的 FC 值与计数：A（watch/cputrace 产物）。
- `F3AA/F852` 读同一地址、同 hf 同值：A（ROM 指令 + 调用计数）。
- “6B 来自重入后的移动/外角状态”：B；需 §4 的逐写点探针升 A。
- 本卡只读：`crates/`、`tools/` 零改动；不修 #246。

## 8. 证据清单

- `analysis/traces/case-f248fc.cputrace.log`（1458 行）
- `analysis/traces/case-f248fc.frames.jsonl`（490 行）
- `analysis/traces/case-f248fc.ctwrite.log`（12 笔，f18–f25；受上限）
- `analysis/traces/case-f248fc_f0048{1,2,3,4}_c48{1,2,3,4}.ram.hex`
