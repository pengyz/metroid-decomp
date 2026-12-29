# lag 判据规则与全片验证：从相位计数到 dropped

状态：2026-11-29；作者：拆骨
写面：本文件。`crates/`、`tools/` 零改动。

## 0. 结论

1. **纯相位计数判据（R_COUNT）不可达。** 用 #192 的计数项与 #183/#189 的常数，构造
   `body_hat = 14164 + 1782*n_active + 38*tail_iters`，在 5 200 帧上最大 22 850 周，
   低于 24 680 周的门限，预测 dropped=0；同期 emu 实际丢迭代 21 帧。
   混淆矩阵 TP=0、FP=0、FN=21、TN=5 179。
2. **失败原因是不可识别（non-identifiability），不是常数没有调准。** f1859 与 f1860 的
   纯相位计数向量逐项相同 —— `(F345,F351,F37F,F3AA,F3E6,FDE3,CB6A,CC0D,CC1A,CCC2)
   = (1,6,4,5,3,1,21,1,1,1)` —— 而实测 body 分别是 **23 445** 与 **25 012** 周。
   同一输入、不同输出，任何 `f(counts)` 的确定性规则都不可能把它们分开。
3. **缺的一维是帧内实测相位**：同一调用次数下的敌槽 active 体分支、Samus 分支、
   尾环跨 NMI 的实际周数（#192 §3、§4 已逐项给出）。只补计数项或调阈值只会
   在 f1859/f1860 之间二选一错。
4. 可用于离线验收与门禁对照的判据是 **R_MEASURED**：从 cputrace 的
   `C0D3/C0C9/C0D9/C113` 时间戳算 body、按 carry 递推 dropped。它在本次 5 200 帧上
   命中全部 21 个丢迭代帧（按定义构造，不是独立预测）。
5. 给 Rust 的落点：`crates/legacy-core/src/frame/tick.rs:730 account_iteration_work`
   把 `BASE_FRAME_CYCLES + Σ enemy_frame_cost + column` 替换成
   `phase_body_estimate(...)`；在分支级相位模型落地前，**不要**把 R_COUNT 接进去
   （它会稳定预测 0 次掉帧，等于关掉 #180 之后刚补的 lag 能力）。

## 1. 输入与常数

| 量 | 值 | 来源 |
|---|---|---|
| `FRAME_CYCLES` | 29 780 | `world/room_draw.rs:74-75` |
| `NMI_FIXED` | 5 100（clean 帧中位；4967–5842 尾带） | #183 §2 |
| body 预算 | **24 680** = 29 780 − 5 100 | #183；本文统一用此值（#192 曾用 24 685 的 5 095 近似） |
| `FIXED_SMALL` | 762 | #189 §2 |
| `C_PRE`（C0D3→CB29） | 354 | #192 §3.1（f1858/1859/1862） |
| `C_SETUP`（CB29→F345） | 11 |
| `C_BULLET`（F345→D4BF） | 252 |
| `C_SAMUS`（CC0D→95C3） | 3 620 |
| `C_SKREE_DOOR_TILE` | 4 228 |
| `C_COLLISION` | 3 071 |
| `C_HUD` | 1 866 |
| `C_ENEMY`（每可见 active 槽） | 1 782 | #189 §3；#192 的 3 槽 6 838 |
| `C_TAIL`（每尾环迭代） | 38 | #189 §4；#192 的 802/21 |
| 计数项 | `n_active = F3E6`、`tail_iters = CB6A` | #192 §3.2、§4 |

`14164 = 762 + 354 + 11 + 252 + 3620 + 4228 + 3071 + 1866`。
这些数都按「真实路径」取证（#192 表），不是本文新估。

## 2. 判据定义

### 2.1 R_COUNT（纯计数；不可用，留作否证）

```
n_active    = count(F3E6)          # 可见且 status∈{1,2} 的敌槽 active 体
tail_iters  = count(CB6A)          # SpriteRAM 尾环迭代数，正常 21
body_hat    = 14164 + 1782*n_active + 38*tail_iters
work        = body_hat + carry
dropped     = work > 24680
carry_next  = max(0, work - 24680)
```

f1859/f1860 都是 `n_active=3`、`tail_iters=21`，`body_hat=20308`，余量 4 372；
规则对两帧给同一答案，但真值一帧不丢（f1859 body 23 445）、下一帧丢（f1861）。
这就是 §0.2 的不可识别性。

### 2.2 R_MEASURED（离线验收用）

```
body = (C0C9.cyc - C0D3.cyc) - Σ(NMI durations inside)
# 跨 NMI 的帧：body 用本帧起点到下一 C0D9 的距离 + 下一 NMI 结束到 C0C9 的残余
carry_next = max(0, body + carry - 24680)
dropped_next = carry_next > 0
```

口径细节：
- 每帧 body 起点 `C0D3`（NMI 退出后 `sta NMIStatus`），终点 `C0C9`（`jmp` 回等待环前）。
- 若本帧 `C0D3` 缺失而 `C0C9` 存在，说明上一帧的 body 跨过了本帧边界，
  本帧计为 dropped（迭代未在本帧开始）。
- NMI 时长 = `C113.cyc - C0D9.cyc`；跨 NMI 帧要从体时长里逐段扣除（#186 口径）。

### 2.3 为什么不是「补几个计数项」

#192 已证明敌段同调用次数下槽 30 +423、槽 20 +972、槽 0 −451；尾环同 21 次下
f1860 的 NMI 前/后拆分不同（11+10 次，815 周 vs 正常 802 周）。这些成本由
**槽内分支的取指路径**决定，不进入任何计数器。加 `F37F`/`F3AA` 这类调用门计数也
不够：两帧的可见性门与 active 计数完全一致，差异在 active 体内。

## 3. 5 200 帧验证

数据：

| 产物 | 值 |
|---|---|
| DSL | `/tmp/probe195.txt`，sha256 `beeb280d1fd2405251d7246bdf1d4c6f7f9dbfd6a8e1c1c37a6d453a57768e32` |
| cputrace | `analysis/traces/case-phase195.cputrace.log`，282 944 行，sha256 `88263181615480d06ef4255edb53d01e400f6c9543118edf7401b38e3973bf17` |
| frames | `analysis/traces/case-phase195.frames.jsonl`，5 155 行，sha256 `a8507f41c210f4dd0f9095b713d8e2431c42212740c360b3c046bd26df8284ba` |
| 探针 | `/tmp/scenario_capture190.lua`（cputrace 行含 `hf`/`cyc`）+ `scenario_run.run_scenario` |
| 运行 | frames=5 200，wall 97.8 s，headless Mesen2 2.1.1 |

emu 真值集合 D（本帧无 `C0D3`、有 `C0C9`）共 21 帧：

```
3, 7, 14, 28, 484, 675, 949, 1138, 1311, 1575, 1861, 1905, 1929,
2139, 2167, 2349, 4521, 4834, 4841, 5056, 5065
```

其中 675/1575/1861/2167/2349 正是 #180 的 5 个 L 帧，说明本探针复现了同一批停拍，
不是换了一条运行。

| 判据 | TP | FP | FN | TN | 备注 |
|---|---:|---:|---:|---:|---|
| R_COUNT（阈值 24 680） | 0 | 0 | 21 | 5 179 | 最大 body_hat 22 850（f4866），距门限 1 830 |
| R_MEASURED（carry 递推） | 21 | 0 | 0 | 5 179 | 由同一组时间戳构造，作口径对照 |

R_COUNT 另用阈值 24 685 与 29 780 都试过：前者预测仍 0（hat 最大 22 850），
后者会把整帧周期当门限，预测更少。**调阈值不能产生任何 TP。**

## 4. 21 个 FN 的归因

| 类别 | 帧数 | 证据 |
|---|---:|---|
| 前一帧 body 实测超线（>24 680） | 7 | f1861←25 012、1929←24 714、2139←25 021、4834←25 281、4841←25 054、5056←24 684、5065←25 279 |
| 前一帧自身也 dropped，无可测 body | 14 | f3/7/14/28/484/675/949/1138/1311/1575/1905/2167/2349/4521；前驱帧缺 `C0D3`，body 跨两帧 |
| 规则错因 | 21 | 同计数下 body 差可达 4 614 周（#190 全量 20 398–25 012），余量只有 2 994（f1860）以内 |

f5056 的 24 684 只低于 24 685 一档；按 #183 的 5 100 常数，预算 24 680，它是超线 4 周，
所以仍应在 D 中。本文统一 24 680，避免再用 5 095 近似造成边界歧义。

## 5. 给 Rust 的可执行落位

### 5.1 接线点

`crates/legacy-core/src/frame/tick.rs:730 account_iteration_work` 当前：

```
work = BASE_FRAME_CYCLES(18 000) + Σ enemy_frame_cost[type] + (streamed ? 8 200 : 0)
if work > FRAME_CYCLES { iter_bogged(1) }
```

替换为：

```
body = phase_body_estimate(mem)      // 新的分支级相位模型；当前尚不存在
work = NMI_FIXED(5100) + body
if work > FRAME_CYCLES { iter_bogged(1) }
```

`phase_body_estimate` 的最小签名（供实现卡）：

```
fn phase_body_estimate(mem: &Memory) -> u32
```

实现必须读：
- 每个敌槽的 `status`、`type`、`EnsExtra.hi` 与 active 体内分支（`F3E6` 之后的分支）；
- Samus 状态分支（`CC0D→95C3` 的实际路径）；
- 尾环实际迭代数（`CB6A` 计数 + 跨 NMI 的残余）。

禁止：
- 用 R_COUNT 的 14 164 + 1 782×n + 38×tail 直接接线（全片预测 0 次掉帧）；
- 按帧号/房号/`FrameCount` 特判；
- 改 `FRAME_CYCLES` 或 `iter_bogged.max(1)` 来凑 21 帧。

### 5.2 验收预测

分支级模型落地后，在同一 5 200 帧探针上应满足：

1. `dropped` 集合 == D（21 帧），TP=21、FP=0；
2. f1859 body 23 445、f1860 body 25 012（允许 ±1 周期取整）；
3. f1861 无 `C0D3`（迭代跨帧）；
4. 若只接线 R_COUNT，测试必须失败于「预测 0 vs 真值 21」，不得放宽。

## 6. 边界

- emu 真值 D 用 cputrace 缺 `C0D3` 判，不是直接读 `$0400-$04FF`；#180 的页静止判据
  在 watch 缺帧时不可用（本探针 45 帧缺失，集中在 lag 附近）。
- body 测量依赖 exec 回调的 `cyc` 与 `LastMemOperation`；NMI 切进体内时入口可能漏记，
  所以用「无 C0D3 有 C0C9」而不是「入口次数」判 dropped。
- R_MEASURED 的 21/21 是口径自洽验证，不是独立预测；真正的预测必须来自 5.1 的实现。
- 本文只写规则与验证，不改 `crates/`；`phase_body_estimate` 的实现另开卡。

## 7. 复跑

```bash
# 1) 解析 5 200 帧，打印 D 集与矩阵
python3 - <<'PY'
import re,collections
ev=[]
for line in open('analysis/traces/case-phase195.cputrace.log'):
    m=re.match(r'\[cputrace\] hf=(\d+) f=(\d+) cyc=(\d+) memop=([0-9A-F]+)',line)
    if m: ev.append((int(m.group(3)),int(m.group(1))+1,m.group(4)))
ev.sort()
by=collections.defaultdict(list)
for c,f,a in ev: by[f].append(a)
D=sorted(f for f in by if 'C0D3' not in by[f] and 'C0C9' in by[f] and f>1)
print('D',len(D),D)
print('count-rule max',max(14164+1782*sum(1 for a in by[f] if a=='F3E6')+38*sum(1 for a in by[f] if a=='CB6A') for f in by))
PY
```

期望输出：`D 21 [...]`，`count-rule max 22850`。

```bash
# 2) 复算 f1859/f1860 的纯计数向量（应完全相同）
grep -E 'memop=(C0D3|C0C9|F345|F351|F37F|F3AA|F3E6|FDE3|CB6A|CC0D|CC1A|CCC2)' \
  analysis/traces/case-phase195.cputrace.log | awk '$2=="hf=1858"||$2=="hf=1859"'
```

期望：hf1858 与 hf1859 的十个计数项逐项相等。

## 8. 证据分级

| 结论 | 级别 | 依据 |
|---|---|---|
| R_COUNT 在 5 200 帧 TP0/FN21 | A | 两个 sha 固定的产物 + 上述复跑 |
| f1859/f1860 计数向量完全相同 | A | cputrace 原始行 |
| f1859/f1860 实测 body 23 445/25 012 | A | #186 时间戳；本探针同帧对齐 |
| 不可识别性（任何计数规则都分不开） | A（数学） | 同输入不同输出 |
| 缺的是帧内分支相位 | B | #192 段表与敌槽差；无分支级 cycle 插桩 |
| R_MEASURED 可命中 21/21 | A（口径自洽） | 由同一组时间戳构造 |
| 接线点与预测 | B | 未实现，属实现卡 |

## 9. 关系

- #183 提供 NMI_FIXED/BYTE_COST；本文只用 NMI_FIXED 作预算扣减。
- #189 提供固定小段与每 active/尾环成本；本文用它构造 R_COUNT 的否证。
- #192 提供 f1859/f1860 的段表与敌槽分支差；本文把它变成 dropped 判定并给矩阵。
- #180 提供 5 个 L 帧；本探针复现同样 5 帧，并扩到 21 帧。
