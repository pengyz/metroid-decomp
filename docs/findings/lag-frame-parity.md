# lag 帧对账：emu 停拍 vs Rust `iter_bogged`（全片可扩展表）

- 任务：#180（tsk_01M8FDXSV35HD7WWZRG7DY）
- 基线：HEAD `0ee5c851`（含 #176 `6a089299`；#172 规格已落）
- 结论日期：2026-11-28
- 写面：仅本文件；`crates/`、`tools/` 零改动

## 0. 结论

1. **判据分开写**：emu 的「停拍」有三种形态，不能都叫 lag——
   - **L（lag）**：`$0400-$04FF` 与上一帧逐字节相同，且 `MainRoutine==3`、`Timer1`（或 `MainRoutine/GameMode`）仍在前进；即世界更新这一拍没跑、引擎还在走。
   - **F（整机冻结）**：`$0400-$04FF` 静态，但 `Timer1` 也停在同一值（载房窗/Game Over 等）；这不是「引擎跑、世界掉拍」。
   - **N**：页面有变化。
2. 三个样本段（各 ≥300 帧）里，emu **L 共 5 帧**：`f675`、`f1575`、`f1861`、`f2167`、`f2349`。Rust 侧按 `account_iteration_work` 的计费公式逐帧算，**这三段没有任何一帧能 bog**（最大 work 19,800，加列流 8,200 为 28,000 < 29,780）⇒ **`emu L ∩ Rust iter_bogged = 0`**。注意这条结论的依据是公式与常量，不是「有 state 行」——state 行在该拍主循环之前就已落盘，一条 bogged 帧同样会有行（见 §1.2）。
3. Rust 的非采样帧（state 行缺失）这三段共 **10 帧**，那是 `iter_span_left` 期间的采样静默（`engine.rs:134` 的 `in_span`；这些帧只递减 span 计数、**不执行主循环体**），**不是 `iter_bogged`**；其中 4 帧落在 emu F（`f673/f674/f1572/f1573`）、6 帧落在 emu N（`f672/f1574/f2253/f2254/f2426/f2427`）。所以「Rust 停 ∩ emu 未停」按 bogged 口径是 **0**，按「未采样」口径是 6（B 级，属采样面而非 lag 面，已单列，不计入 lag 差集）。
4. 当前 `account_iteration_work` 在这 5 个 L 帧算出的 work 只有 **18,600–19,800**（全按 type5=Crawler，300/只），即使加上列流 8,200 也只有 26,800–28,000，**仍低于 29,780** ⇒ 周期计费门一次都不会触发。要覆盖 `f1861`，还差 **9,980** 周：等价于把 6 只 type5 的单只成本从 300 提到约 1,963（近 6.5 倍），或补一个约 10K 的全局项。**这不是调一个敌人权重能解释的量级**，更像 base/全局项或 NMI/渲染侧成本缺失（B 级，需 #177 的 NMI cycle 探针升 A）。
5. 给 #179 的指向：先补「NMI 级每帧周期测量」再定标；若只动权重，应优先怀疑 **`BASE_FRAME_CYCLES`/列流项**而不是单个 `enemy_frame_cost(type)`。另外，`in_span` 期间不落 state 行是**采样面**现象，与 lag 无关；不要拿「无行」当 Rust 掉帧证据（本卡已把这条捷径否证）。

## 1. 判据（同文写清）

### 1.1 emu 停拍

数据面：`analysis/traces/case-lag-parity.frames.jsonl`（本卡新探针，watch_range `$0400-$04FF` + `$1D/$1E/$2D/$29`）。

```
L(f) ⇔ E[f]==E[f-1]                      # 256 B 逐字节相同
      ∧ P[f].MainRoutine == 3            # GameEngine（排除标题/密码/Game Over）
      ∧ (P[f].Timer1 != P[f-1].Timer1
         ∨ P[f].MainRoutine != P[f-1].MainRoutine
         ∨ P[f].GameMode != P[f-1].GameMode)
F(f) ⇔ E[f]==E[f-1] ∧ 上述引擎前进条件不成立
N(f) ⇔ E[f]!=E[f-1]
```

`E[f]` 是 emu 的 `w.ens`（`$0400-$04FF`，256 B）；`P[f]` 是同一帧的 zp watch。

### 1.2 Rust 停拍

`crates/legacy-core/src/frame/engine.rs:128-135` 在**该拍主循环之前**调用 `on_spin_exit(&mem)`（`rust_screenshot.rs:631-633` 在此 push state 行）；`main_loop_iter` 在同文件 `:189` 之后才执行，`iter_bogged(1)` 又在 `frame/tick.rs:756` 的 `main_loop_iter` **尾部**执行。⇒ 一帧被判 bogged 的那一拍，state 行**已经先落盘**。缺行对应的是 `in_span`（`engine.rs:134` 不采样；`:191-194` 把门队列长度写进 `iter_span_left`）或 title 续段，不是 bogged。

因此本卡不能用「有行/无行」判 Rust 是否停拍，改用计费公式：

- **精确向（A）**：`work = 18000 + (streamed?8200:0) + Σ cost(type) ≤ 19800+8200 = 28000 < 29780` ⇒ `account_iteration_work` 在这三段一次都不会调 `iter_bogged(1)` ⇒ Rust 侧没有 lag 停拍，`emu L ∩ Rust bogged = 0`。
- **无行（B）**：`f 无 state 行` 只说明该拍落在 `in_span`/title 续段；它既不等于 bogged，也不进入 lag 差集。§4 把它作为独立的一栏列出，用于说明采样面与 lag 面的区别。


`account_iteration_work` 的判定（`frame/tick.rs:730-756`）：

```
work = 18000
     + (frame_streamed ? 8200 : 0)
     + Σ enemy_frame_cost(type)     # room_draw.rs:85-93
work > 29780 ⇒ iter_bogged(1)
```

本卡表的 `work` 是上式去掉 `frame_streamed` 项的下界（state 行不含该标志）；若加上 8,200 仍不过阈值，结论不变。

## 2. 样本与数据源

| 项 | 路径 | sha256 |
|---|---|---|
| emu 探针（L/F 判据） | `analysis/traces/case-lag-parity.frames.jsonl` | `3c448a01b1fcb04b35bbb15072678dd14eef286ce20f8ee67c28228d4e666760` |
| emu 整段（用于 ens 交叉核） | `/tmp/r178/paired/emu-traces/tas-lordtom-metroid-100p-23000.frames.jsonl` | `7f416fde09104b1cb37dbb915935f4d7c17a922a6f82e352acff533ce1bae7f2` |
| Rust 逐帧状态 | `/tmp/r178/paired/rust.state.jsonl` | `1f33a427e929a7948898c406373948deb973b43969685ae121be6b89cfc0bb50` |
| replay 报告 | `/tmp/r178/paired/report.json` | `acc8f71b31486866b0cdce93dbad7e5870d65d0a431bce9124f2cd89e68a5d58` |

交叉核：探针与 replay 两跑的 `$0400-$04FF` 在 f500–f2600 逐字节相同（0 差），所以 ens 判据可互用；引擎 zp 只在探针里有。

三段：

| 段 | 帧区间 | 说明 | 帧数 |
|---|---|---|---|
| A | 500–900 | 首房开门/早期跑动 | 401 |
| B | 1500–1900 | 门径载房 + `f1861` | 401 |
| C | 2150–2550 | 新游戏淡入/早期跑动 | 401 |

## 3. 逐帧表（只列 L/F 或 Rust 无行）

### 3.1 段 A（f500–900）

| f | emu 类 | Rust 有行 | work（下界） | types |
|---|---|---|---|---|
| 672 | N | 否 | 18,600 | 5,5 |
| 673 | F | 否 | 18,600 | 5,5 |
| 674 | F | 否 | 18,600 | 5,5 |
| **675** | **L** | **是** | 18,600 | 5,5 |
| 687–900 | F（Game Over 静态段） | 是 | 18,600 | 5,5 |

### 3.2 段 B（f1500–1900）

| f | emu 类 | Rust 有行 | work（下界） | types |
|---|---|---|---|---|
| 1572 | F（T=9 不动） | 否 | 19,200 | 5,4,5,5 |
| 1573 | F（T=9 不动） | 否 | 19,200 | 5,4,5,5 |
| 1574 | N | 否 | 19,200 | 5,4,5,5 |
| **1575** | **L** | **是** | 19,800 | 5×6 |
| **1861** | **L** | **是** | 19,800 | 5×6 |

### 3.3 段 C（f2150–2550）

| f | emu 类 | Rust 有行 | work（下界） | types |
|---|---|---|---|---|
| **2167** | **L** | **是** | 19,500 | 5,5,5,5,4 |
| 2253 | N | 否 | 19,500 | 5,5,5,5,4 |
| 2254 | N | 否 | 19,500 | 5,5,5,5,4 |
| 2347 | F（T=5 不动） | 是 | 19,800 | 5,5,4,5,4,4 |
| **2349** | **L** | **是** | 19,800 | 5,5,4,5,4,4 |
| 2426 | N | 否 | 19,800 | 5,5,4,5,4,4 |
| 2427 | N | 否 | 19,800 | 5,5,4,5,4,4 |

注：Rust 无行的帧**不执行主循环体**（`in_span` 只递减计数），其实际主循环成本为 0；表中仍给「假如执行」的 work（用其前最后一条 state 的 types 计算，B 级），只为说明即使执行也不会过阈值。f687–900 的 F 段是 Game Over 静态，非世界停拍，列出仅为说明「静态≠lag」。

## 4. 差集

| 集合 | 计数 | 帧 |
|---|---|---|
| emu L | 5 | 675, 1575, 1861, 2167, 2349 |
| Rust bogged（按 §1.2 计费公式，含列流上界） | **0** | — |
| **emu L ∩ Rust bogged** | **0** | — |
| `emu L ∩ Rust 未停` | **5** | 同上（Rust 全部照常更新） |
| Rust 未采样（`in_span`/title，非 bogged） | 10 | 672, 673, 674, 1572, 1573, 1574, 2253, 2254, 2426, 2427 |
| Rust 未采样 ∩ emu F | 4 | 673, 674, 1572, 1573 |
| Rust 未采样 ∩ emu N | 6 | 672, 1574, 2253, 2254, 2426, 2427 |
| Rust 未采样 ∩ emu L | **0** | — |

两栏：

- **`emu L ∩ Rust 停` = 5，`Rust 停 ∩ emu 未停` = 0**（lag 面）。三段内 `work` 最大 19,800，加列流 8,200 为 28,000 < 29,780 ⇒ `iter_bogged(1)` 一次都不会执行；5 个 emu L 帧 Rust 都照常更新。
- **采样面单列**：10 个无 state 行的帧是 `in_span` 的采样静默，不是 `iter_bogged`，因此不进 lag 差集；其中 6 帧落在 emu N，只说明「Rust 在 span 内不落 state 行」这一采样事实。

## 5. 归因

### 5.1 emu L 未被模型覆盖（A/B）

- 三段内所有有 state 行的帧，`work` 最大 19,800（f1575/1861/2150 等 6 敌帧）；加上列流 8,200 后 28,000，仍低于 29,780。⇒ **不是「差一点没过阈值」**，而是模型里缺一个数量级约 1 万周的项目。
- 反推：`f1861`（6×type5）要跨阈值需 +9,980 周；若只改 `enemy_frame_cost(5)`，单只需 ≈1,963 周（现 300），是 6.5 倍。`f675`（2×type5）需 +11,180，单只需 ≈5,890，更不合理。⇒ 单改敌人权重不能同时覆盖两帧，**优先怀疑 base/列流/全局项**（B 级）。
- 也可能是「这一拍的工作量来自 NMI/PPU（OAM DMA、名表冲刷）而非世界更新」；当前模型没有这项。需 #177 §6.1 的 NMI 级 cycle 探针区分（A 级待取）。

### 5.2 Rust 无行 ≠ 多出停拍

- 10 个无行帧是 `in_span`（`engine.rs:134` 不采样；`:191-194` 写 `iter_span_left`）造成的采样静默；这些帧**不执行主循环体**（`engine.rs:190-191` 只做 `iter_span_left -= 1`），因此也不落 state 行——不是「照常执行、仅少落一行」。
- 因此本卡没有「Rust 多出 bog」的证据；6 帧落在 emu N 只能说明采样面与页面更新面不同步，不能归因到载房 bog 尾。载房窗的相位问题（#167 尾游标）仍独立存在，但不属于本卡的 lag 差集。

## 6. 给 #179 的指向

1. **先测 NMI 级周期**（#177 §6.1），至少覆盖 `f1858–f1862`、`f2164–f2168`、`f2346–f2350`；没有这项，任何权重调整都是猜。
2. 若实测 `f1861` 的 world 部分确实只有约 19.8K，则 lag 的来源不在 `UpdateWorld` 内，应查 NMI/PPU 侧（OAM DMA/名表冲刷/APU）而不是调 `enemy_frame_cost`。
3. 若实测 world 部分超 29.78K，优先补 **base/列流** 的全局项；单改 type5 权重会同时把只有 2 只 Crawler 的帧判成掉帧（`f675` 反例）。
4. 采样面（`in_span` 静默）与 lag 面分开处理；载房相位另卡（#167 后继），不要混进 #179 的权重标定。

## 7. 边界

- emu L 判据依赖 `MainRoutine==3`，这会漏掉「游戏引擎外（标题/淡入）但世界仍更新」的停拍；三段内未出现该形态。
- Rust 无 state 行只说明该拍在 `in_span`/title 续段，**不能反推 bogged**；`in_span` 的帧不执行主循环体（只 `iter_span_left -= 1`），所以它们也没有主循环成本，不能在 #179 标定里按「照常执行」分摊（state 行在主循环之前落盘；`iter_bogged` 在主循环末尾）。
- `work` 不含 `frame_streamed` 的 8,200（state 行无该标志）；已按「加上仍不过阈值」论证。
- 无行帧的 `work` 用其前最后一条 state 的 types 计算（B 级）；有行帧 1193/1203 为 A 级。
- 探针只跑 f1–2600；f2601 之后未取。全片可扩展：把同样 DSL 的 `frames` 加大即可，判据脚本在 §8。

## 8. 复跑

```bash
# 1) emu 探针（L/F 判据数据；DSL 已存 analysis/traces/probe180win.txt）
python3 tools/scenario_run.py run analysis/traces/probe180win.txt   # frames 2600, watch_range 0400-04FF + 001D/001E/002D/0029

# 2) Rust 逐帧状态（与探针同 HEAD/同 inputlog）
python3 tools/tas_replay_diff.py replay \
  --inputlog movies/lordtom-metroid-100p.inputlog \
  --frames 2600 --out /tmp/r180 --allow-rust-missing

# 3) 分类、work 与差集（本文件表体）
python3 - <<'PY'
import json
P={}
for l in open('analysis/traces/case-lag-parity.frames.jsonl'):
    r=json.loads(l); P[r['f']]=r['w']
E={f:bytes.fromhex(w['ens']) for f,w in P.items()}
rows={}
for l in open('/tmp/r178/paired/rust.state.jsonl'):
    r=json.loads(l); rows[r['f']]=r
COST={8:300,9:800,10:600}
def types(f):
    for g in range(f,-1,-1):
        if g in rows:
            wram=bytes.fromhex(rows[g]['w']['wram']); ts=[]
            for s in range(16):
                o=0xAF4+s*16
                if o+14<len(wram) and wram[o+14]: ts.append(wram[o+14])
            return ts
    return []
def cls(f):
    if E[f]!=E[f-1]: return 'N'
    return 'L' if P[f]['MainRoutine']==3 and (P[f]['Timer1']!=P[f-1]['Timer1'] or P[f]['MainRoutine']!=P[f-1]['MainRoutine']) else 'F'
for lo,hi in [(500,900),(1500,1900),(2150,2550)]:
    for f in range(lo,hi+1):
        c=cls(f); ts=types(f); w=18000+sum(COST.get(t,300) for t in ts)
        bog=w+8200>29780   # 列流按上界计，仍不过阈值
        miss=f not in rows
        if c in 'LF' or miss:
            print(lo,hi,f,c,'rust_none' if miss else 'rust_row','bog' if bog else 'no_bog',w,ts)
PY
```

期望：段 B 出现 `1575 L rust_row no_bog`、`1861 L rust_row no_bog`；段 C 出现 `2167 L rust_row no_bog`、`2349 L rust_row no_bog`；三段内任何帧都不出现 `bog`；`rust_none` 共 10 帧，全部不是 `bog`。

## 9. 证据分级

| 结论 | 级 | 依据 |
|---|---|---|
| 5 个 emu L 帧（Main3 + Timer 前进 + 页静态） | A | 探针逐帧值，§3 表 |
| state 行在主循环前落盘、`iter_bogged` 在主循环尾 | A | `engine.rs:128-135`（on_spin_exit）→ `:189`（main_loop_iter）；`tick.rs:756` |
| 三段内 `work+8200 ≤ 28,000 < 29,780` ⇒ 无 bogged 帧 | A（有行帧 1193）/B（无行帧 10，types 取前一行） | §1.2 公式 + §8 脚本输出 |
| `emu L ∩ Rust bogged = 0` | A | 上面两条 |
| 10 个无行帧是 `in_span` 采样静默，不是 bogged | A（机制）/B（逐帧归属） | `engine.rs:134`、`:191-194` |
| 计费缺口 ≈10K、应优先查 base/全局项 | B | work 算术 + 反推；待 NMI cycle 探针升 A |
