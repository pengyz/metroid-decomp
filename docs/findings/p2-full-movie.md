# 整片 P2 事件全量：11 次 A+UP 的 frame/MainRoutine 落点分类（#163）

> 结论先行：**整片 11 次 P2 A+UP 里 3 次真的被 `PauseMode` 消费并进了 `GoPassword`（f77268/78025/91789 三处），另外 8 次落在 `GameMode=1` 的 title/password 面（前一帧 `MainRoutine=4`、命中帧 `MainRoutine=1`），A+UP 被丢弃。**
> 这更正了 #161 验收时「本片 11 次都不在可消费点」的推测——那次只覆盖到第 1 次事件（f22450），第 1 次确实丢弃，但不代表全部。

## 0. 结论表

| # | inputlog 事件帧 | trace 命中帧 | 命中帧 `GameMode` / `MainRoutine` | 前一帧 `MainRoutine` | 分类 |
|---|---|---|---|---|---|
| 1 | f22450 | f22452 | 1 / 1 | 4 | A+UP 丢弃（命中帧不在 {3,6}） |
| 2 | f45740 | f45742 | 1 / 1 | 4 | 丢弃 |
| 3 | f64584 | f64586 | 1 / 1 | 4 | 丢弃 |
| 4 | f68935 | f68937 | 1 / 1 | 4 | 丢弃 |
| 5 | **f77268** | **f77270** | **0 / 6** | **3** | **被消费 → GoPassword** |
| 6 | **f78025** | **f78027** | **0 / 6** | **3** | **被消费 → GoPassword** |
| 7 | f91033 | f91035 | 1 / 1 | 4 | 丢弃 |
| 8 | **f91789** | **f91791** | **0 / 6** | **3** | **被消费 → GoPassword** |
| 9 | f97496 | f97498 | 1 / 1 | 4 | 丢弃 |
| 10 | f100475 | f100477 | 1 / 1 | 4 | 丢弃 |
| 11 | f105808 | f105810 | 1 / 1 | 4 | 丢弃 |

「丢弃」= 命中帧 `MainRoutine ∉ {3,6}`，`PauseMode`（`07:C9B1`）根本不在当前例程，A+UP 位虽然出现在 `$0015`，但没有任何代码消费它；「被消费」= 前一帧 `MainRoutine=3`、命中帧已变 6（帧内 3→5→6 一次完成，采样点在帧后），+3 帧 `GameMode` 变 1 即密码屏（`DisplayPassword`）出现。

## 1. 装置与产物

- 场景 `/tmp/p2-full.txt`：

```
name p2-full-120540
frames 120540
inputlog movies/lordtom-metroid-100p.inputlog
watch 0014 Joy1Status
watch 0015 Joy2Status
watch 001d GameMode
watch 001e MainRoutine
```

- 命令：`python3 tools/scenario_run.py run /tmp/p2-full.txt --timeout 2800`
- 起跑 `2026-11-28T00:44:38+08:00`，`git_head=e6bbc6a5`（记于 `/tmp/p2full.start`）
- 收尾：`frames: 120540  trace_lines: 120540  captures: 0  shots: 0  wall: 2019.9s`（≈33.7 min）
- trace：`analysis/traces/p2-full-120540.frames.jsonl`，sha256 `f98016fd2e80e447ade7a578987e4376e3e2f673cd56b0d3c05707ad17ed8e99`
- 运行清单：`analysis/traces/p2-full-120540.run.json`（`frames=120540, trace_lines=120540, wall_s=2019.9, timed_out=false`）
- 整片 `Joy2Status` 非零帧 = **11 帧**，与 inputlog 的 11 条 p2 `0x88` 一一对应；位置全部在「inputlog 事件帧 + 2」：`22452, 45742, 64586, 68937, 77270, 78027, 91035, 91791, 97498, 100477, 105810`。
- 帧号口径：inputlog 是 0-based 行索引；runner 消费首帧复位（`cmd & 0x03`）后整体 +1，Lua 逐帧喂入与 RAM 采样再差 1 帧，故 trace 命中帧 = inputlog 事件帧 + 2。对影在 #161 用「事件帧 + 1」读到 f22451 / main=4，属采样相位差 1 帧，不构成读数冲突。

## 2. 逐帧细节（命中帧 ±）

两个代表窗口（其余同形，原值见 trace）：

```
f=22452（第 1 类）
  -1 j1=00 j2=00 gm=1 mr=4
  +0 j1=10 j2=88 gm=1 mr=1   ← P1 START + P2 A+UP 同帧；title/password 面，START 开新局
  +2 j1=00 j2=00 gm=0 mr=1   ← GameMode 回 0（开新局）

f=77270（第 2 类）
  -1 j1=00 j2=00 gm=0 mr=3   ← GameEngine
  +0 j1=10 j2=88 gm=0 mr=6   ← 帧内 GoMainRoutine 置 5 → PauseMode 执行 → inc 到 6
  +3 j1=00 j2=00 gm=1 mr=6   ← GameMode 变 1，进入 DisplayPassword 密码屏
```

## 3. 机制（A 级，ROM）

- `GoMainRoutine ; 07:C114`：`GameMode != 0` 时整帧走 `MainTitleRoutine`（`00:8000`，title/password 面），**不看 `MainRoutine` 的 3/5 切换逻辑**；`GameMode == 0` 且 `Joy1Change & START` 时，`MainRoutine==3`（GameEngine）⇒ 5（PauseMode）、`MainRoutine==5` ⇒ 3，其余值不动。
- `PauseMode ; 07:C9B1`：只在被派发到该例程的帧执行；其内按 `Joy2Status & (A|UP)` 判定，命中则 `inc MainRoutine` → 6。
- `GoPassword ; 07:C9C4`：`TitleRoutine = DisplayPassword`、`BankSwitchPending=1`、静音、关屏（`jmp ScreenOff`）——所以「被消费」的可观测终点是**下一帧起 `GameMode=1` 且 `MainRoutine=6`**，而不是 `MainRoutine=5` 停留。
- 因此分类判据不能只看命中帧 `MainRoutine==5`：**帧后采样**下，被消费表现为「前一帧 3、命中帧 6、+3 帧 `GameMode=1`」；未被消费表现为「命中帧仍是 1/4（title 面）或 3（游戏内但 A+UP 未到 PauseMode 帧）」。

## 4. 预测-实测对照（可证伪）

预测（按 §3 机制，在拿到 trace 之前冻结）：11 次里凡「前 1 帧 `MainRoutine==3` 且命中帧有 `0x10+0x88`」者，命中帧应变 6、+3 帧 `GameMode` 变 1；其余事件命中帧 `MainRoutine` 应停在 1 或 4，且不出现 6。

实测：恰有 3 次满足前件（f77268/78025/91789），三次全部变成 6 并在 +3 帧进 `GameMode=1`；其余 8 次命中帧 `MainRoutine=1`、前帧 4，全程未出现 6。预测与实测逐项一致，无例外。

「本应看到 GoPassword 的帧」= f77270 / f78027 / f91791（密码屏渲染分别在 f77273 / f78030 / f91794 起）。

## 5. 对 #161 两条折扣的更正

1. #161 验收写「checklist②后半『f22450 进 Main6』不成立且本片不可达（要验只能另起合成场景或换真在暂停态的影片）」——**前半成立（第 1 次确实丢弃），后半不成立**：本片另有 3 次落在可消费点并真的进了 `MainRoutine=6`，机制不需要合成场景才能证明（合成场景仍是有价值的等价证据，见 `p2-injection-result.md §4`）。
2. 「11 次只覆盖第 1 次」的折扣由本卡补齐：11 次全量落点见 §0 表，无推断、无外推。

## 6. 口径与边界

- **已证实（A 级）**：11 次命中帧的 `Joy1/Joy2/GameMode/MainRoutine` 取值、3 次进 6 与 +3 帧 `GameMode=1`、整片 `Joy2Status` 非零帧 11 帧与 inputlog 一一对应、耗时 2019.9s。
- **B 级（未逐帧核屏）**：`GameMode=1` 长段（如 f5269–f22451、f24921–f45741 等）的具体画面是 title 还是 `DisplayPassword`，本文只按 `GoPassword` 设置的 `TitleRoutine=DisplayPassword` 与 `GameMode` 语义推断，未做截图级核对。
- **未覆盖**：`MainRoutine` 与 `TitleRoutine` 的分离只按 ROM 注释判读；8 次「丢弃」事件里 P1 START 对 title 面的具体路径（`InitializeAfterReset`→开新局）未逐指令核对。
- 写面：本文件 + `docs/spec/p2-injection-spec.md §2.5`；`crates/`、`tools/`、`oracle/` 零改动。

## 7. 复跑清单

```
python3 tools/scenario_run.py run /tmp/p2-full.txt --timeout 2800
python3 - <<'PY'
import json
rows={}
for l in open('analysis/traces/p2-full-120540.frames.jsonl'):
    o=json.loads(l); rows[o['f']]=o['w']
print([(f,hex(rows[f]['Joy2Status'])) for f in rows if rows[f]['Joy2Status']])
PY
```

预期：`Joy2Status` 非零 11 帧，帧号集合与 §1 逐项相同；`python3 gates/cli.py check` 通过。
