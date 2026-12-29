# Crawler 移动门规格：同帧 X +1 / +2 的触发条件与最小变更

状态：2026-11-30（#232，rev5：按 ROM 跳表更正 §2.3/§0/§4/§5.1）
范围：把 Crawler（`CrawlerAIRoutine`）从 `UpdateEnemy` 分派到 X/Y 写点的链路逐跳写清，回答「同一帧内 X 何时 +1、何时 +2」，并给最小变更与验证探针。只写本文；`crates/` 零改动。

## 0 结论

1. **一次 `UpdateEnemy`（一次世界更新）内，Crawler 的 X 只可能是 0 或 +1，不可能是 +2。**
   - **0**：`ShouldCrawlerMove` 的 gate==0，或 status/Explode 门提前返回，或主移动被墙/边界拒绝且外角探径也失败。
   - **+1**：主移动成功一次（主轴为 X 时）；或主移动被拒、外角探径成功一次（探径轴为 X 时）。
   - **+2 不存在于单次更新**：按 `CrawlerMovementRoutinesTable`（`01:8048`，8 项），外角探径的 next 朝向总是**换轴**，不可能在主移动之后再写同一 X 轴一次（§2.3）。
2. **捕获帧之间的 X+2 只能来自「该捕获区间内发生了两次世界更新」**，或帧界/捕获相位问题；本卡没有同帧写点 trace 证明单次更新内两次 X 写。f105817 的 +2 观测因此降级为「观测不足」，不再作为规格依据（§4）。
3. **f484 的 10B 不是 +2 规则造成的**：emu f481–f486 的槽4/5 每帧 X 只有 0 或 +1（§3），没有单帧 +2。差异是 f482–f484 三次更新里 emu 只走 1 步、Rust 走 2 步（相位差），f485 又收敛。要把这段落到具体是哪次 `crawler_ai` 的 gate/朝向不同，需要 Rust 侧逐更新入口探针（§5），本卡标观测不足。
4. 最小变更：**不要为 f484 加「每帧 +2」或特判帧号**。保持「一次世界更新最多主移动 1 + 外角探径 1（且两段不同轴）」，先把 Rust 的世界更新次数/gate 输入（`x`、`FrameCount`）对齐；再用 §5 的探针验。

## 1 移动链逐跳（bank1 地址；bank2/4/5 同构，入口不同）

| 步 | 位置 | 作用 |
|---|---|---|
| 分派 | `UpdateEnemy ; 07:F351` | status 0–6 → `JumpEngine`；status 2 → `UpdateEnemy_Active ; 07:F3E6` |
| AI 入口 | `CrawlerAIRoutine_1 ; 01:9A4C`（2:`02:9996`、4:`04:999B`、5:`05:9967`） | `jsr CommonJump_CrawlerAIRoutine_ShouldCrawlerMove` |
| 移动门 | `ShouldCrawlerMove ; 07:F852` | `txa / lsr×3（carry←x bit2）/ adc FrameCount / lsr / and #$03`；结果 0 ⇒ `@exit`（不移动） |
| 状态门 | `crawler.asm:8-22` | `EnemyStatusPreAI==1` ⇒ Resting 出口（bank1/4 anim8；bank2/5 不带 anim）；`==3` ⇒ Explode 出口；现役 `status==3` ⇒ `@exit` |
| 朝向 | `lda Ens.data0A,x / and #$03` | 0 地面，1 下墙，2 天花板，3 上墙 |
| 岩浆折返 | `crawler.asm:26-64` | 朝向==1 且 `y==$E4`（bank1/4）/`$EB`（bank2/5）⇒ `data05 ^=1`、`data0A=3`，跳过主移动，直接外角检 |
| 主移动 | `JumpByRTSToMovementRoutine ; 01:9AE2` → `EnemyMoveOnePixel*` | 索引 `(data0A*2 + direction)`；写点：右 `inc Ens.x,x $8519`（bank1–5）、左 `dec $84DA`、下 `inc Ens.y,x $843C`、上 `dec $8497` |
| 内角检 | `CrawlerInsideCornerCheck ; 01:9AA8` | 主移动失败时：`$00≠0`（离屏/wrap）⇒ `data05 ^=1`；`$00==0`（块界）⇒ `data0A=(data0A−1)&3` + Reorient |
| 外角检 | `CrawlerOutsideCornerCheck ; 01:9AC6` | **恒跑**：`next=(data0A+1)&3`，用 next 再调一次 `JumpByRTSToMovementRoutine`；成功则 `data0A=next` + Reorient。这个探径**会真的移动一像素**，但轴与主移动不同 |
| 动画/收尾 | `@exit` | `UpdateEnemyAnim #3` + `UpdateEnemyCommon_noMoveNoAnim` |

`CrawlerOutsideCornerGetNextOrientation ; 01:9ADA` = `ldy data0A / iny / tya / and #$03`。

## 2 同帧 X +1 / +2 的判定

### 2.1 gate 输入

`gate = ((x>>3) + ((x>>2)&1) + FrameCount) >> 1 & 3`（`07:F852`）。

- `gate==0`：本世界更新不进入 AI 移动，X 不变（动画仍走 `UpdateEnemyAnim #3`）。
- `gate!=0`：进入朝向/主移动/外角检。

`FrameCount` = `$002D`；Rust 对应 `crawler_move_gate(x, mem.read_ram(0x002D))`（`crates/legacy-core/src/enemy/crawler.rs:29`）。

### 2.2 主移动 +1

- 朝向 0/2：主移动写 X（右 `$8519 inc` / 左 `$84DA dec`）。
- 朝向 1/3：主移动写 Y（`$843C inc` / `$8497 dec`），X 不动。
- 主移动失败（碰撞/边界回滚）不写净位移；`$00` 区分块界与离屏。

### 2.3 什么时候 +1、什么时候「看似 +2」

索引 = `(data0A*2 + direction)`；`JumpByRTSToMovementRoutine` 再 `asl` 变字节偏移。ROM 跳表 `01:8048` 实测 8 项：`fd 84 a6 84 4a 84 4a 84 a6 84 fd 84 f4 83 f4 83`（指针 +1 后对齐标签）。展开如下：

| 朝向 | direction | 主移动 idx | 主移动轴 | next | 探径 idx | 探径轴 | 单次更新 X 写 |
|---|---|---|---|---|---|---|---|
| 0 地面 | 0 | 0 `$84FE` | 右 | 1 | 2 `$844B` | **下** | 主 +1；探 0 |
| 0 地面 | 1 | 1 `$84A7` | 左 | 1 | 3 `$844B` | **下** | 主 −1；探 0 |
| 1 下墙 | 0 | 2 `$844B` | 下 | 2 | 4 `$84A7` | 左 | 主 0；探 −1 |
| 1 下墙 | 1 | 3 `$844B` | 下 | 2 | 5 `$84FE` | 右 | 主 0；探 +1 |
| 2 天花板 | 0 | 4 `$84A7` | 左 | 3 | 6 `$83F5` | **上** | 主 −1；探 0 |
| 2 天花板 | 1 | 5 `$84FE` | 右 | 3 | 7 `$83F5` | **上** | 主 +1；探 0 |
| 3 上墙 | 0 | 6 `$83F5` | 上 | 0 | 0 `$84FE` | 右 | 主 0；探 +1 |
| 3 上墙 | 1 | 7 `$83F5` | 上 | 0 | 1 `$84A7` | 左 | 主 0；探 −1 |

**每一行主移动与探径都落在不同轴**，所以一次 `UpdateEnemy` 内 X 最多写一次；不存在「主移动 + 外角探径都写 X」的行。上一版 §2.3 把 idx 4/5 当成右/左、idx 6/7 当成右/左，与 ROM 表相反，已撤。

因此标题里的「同帧 +2」只有两种口径：
- **单次 `UpdateEnemy`**：不可能 +2，最大 +1。
- **捕获帧/比较帧**：若该帧内发生了两次世界更新（例如长帧后连续补迭代），X 可以 +2；这属于更新次数问题，不是 Crawler 移动门分支。

### 2.4 f481–f484 属哪一类

emu 槽4先验：`data0A=0`（地面），单次更新最多 +1。实测也确为 0/+1（§3）。所以 f484 的差不是 +2 分支被 Rust 多跑，而是**同一段 3 次更新里 gate 通过的次数不同**。

## 3 f481–f486 emu 逐帧读数（`case-f351-cap230` 捕获，`$0400` 槽4/5）

| f | 槽4 Y X data05 data0A | 槽5 Y X data05 data0A | 槽4 ΔX | 槽5 ΔX |
|---|---|---|---|---|
| 479 | 28 C5 5A 00 | 28 64 1A 00 | — | — |
| 480 | 28 C5 1A 00 | 28 65 5A 00 | 0 | +1 |
| 481 | 28 C5 5A 00 | 28 66 1A 00 | 0 | +1 |
| 482 | 28 C6 1A 00 | 28 67 5A 00 | +1 | +1 |
| 483 | 28 C6 1A 00 | 28 67 5A 00 | 0 | 0 |
| 484 | 28 C6 1A 00 | 28 67 5A 00 | 0 | 0 |
| 485 | 28 C7 5A 00 | 29 68 1A 01 | +1 | +1 |
| 486 | 29 C8 1A 01 | 2A 68 5A 01 | +1 | 0 |

- 槽4/5 都是地面朝向0。X 变化只有 0/+1，验证 §2.4。
- f481→f484 跨 3 次世界更新（f482/f483/f484），槽4 X 只 +1、bit6 奇数次翻转；Rust 同区间 X +2、bit6 偶数次翻转。⇒ 两边 gate 通过次数不同；f485 两侧都到 C7/68，是相位差不是累计步数差。
- 注意：本捕获是帧界快照，不能把「相邻捕获差」直接当「单次 `UpdateEnemy` 内的写次数」；单次更新 X 写次数需要 §5 的写点探针。

## 4 f105817 的 +2 观测：观测不足，不纳入规格

全片 emu 敌页扫描（`/tmp/r199full/emu-traces/*.frames.jsonl`，逐帧六槽）找到唯一一例单捕获帧 X+2（slot5）：

```
f105816 slot5: a8 5a 00 00 00 18 ... (data0A=02)
f105817 slot5: 28 5c 00 00 00 18 ... (data0A=01, X 5A→5C, +2)
```

该帧结束时 `data0A` 从 2 变为 1（内角转向），而外角探径的 next 应为 3；**按 §2.3 跳表，单次更新不可能产生这一对写**。可能解释只有两类：
- 该捕获间隔内发生了两次世界更新（第一次主移动 +1，第二次再主移动 +1）；
- 或捕获帧界与更新边界错位，X+2 跨了一次帧界。

本卡没有该段的 `ctwrite $0445`（X 写点 `$8519/$84DA`）时间戳，无法区分；**因此标观测不足，不作为「+2 存在」的证据**。要升 A 需要：在 f105810–f105820 对 `$0445/$0444` 做 ctwrite，并同时记 `UpdateEnemy` 的 hf/entry 次数，证明两次 X 写是否在同一 `UpdateEnemy` 内。

## 5 最小变更规格

### 5.1 不改什么

- 不改 `crawler_move_gate` 公式（`07:F852` 已按 ROM 合形）。
- 不加「f484 特判」、不按帧号/房间号加 +1/-1 像素。
- 不把外角探径关掉：它是 ROM 的正常第二段移动，但**按跳表必然换轴**，因此不是 X+2 的来源（上一版此句写反，已撤）。
- 不新增「同帧 X 再走一像素」的分支；任何 X+2 都必须先证明是两次世界更新或捕获边界问题。

### 5.2 需要改/验的只有「每次世界更新是否执行一次，以及 gate 输入一致」

伪代码（Rust 侧，落地卡用）：

```
on each world_update(frame):
    assert crawler_ai called once per slot (F351 6 slots)
    x, fc = ens.x, FrameCount_before_update
    gate = ((x>>3) + ((x>>2)&1) + fc) >> 1 & 3
    x_writes = 0
    if gate == 0: no move; anim3; return
    main_ok = move_one_pixel(orientation, direction); x_writes += (main_ok && main_axis=="x")
    if !main_ok: inside_corner()
    outside_corner()        # 恒跑，成功时再写一像素，但轴与主移动不同
    x_writes += (probe_ok && probe_axis=="x")
    assert x_writes <= 1   # 单次更新 X 最多一次
    anim3
```

验收探针（Rust 侧）：在 `crawler_ai` 入口与 `enemy_move_one_pixel_*` 写点各打一条 `(frame, slot, x_before, fc, gate, orientation, main_ok, probe_ok, x_after, x_writes)`；与 emu 同帧 `$0405` 写计数/最终 X 对照。关键新增字段是 **`x_writes`：同一 `UpdateEnemy` 内的 X 写次数，必须≤1**。

### 5.3 与 #230 观测缺口的对应

- #230 已证 emu f484 的 F351/F3AA 都是 6 次、没有截断；本卡把「每帧 X 0/+1」钉到地面朝向0的门通过次数。
- 仍缺：Rust f482/f483 无 state 行、无同帧 `crawler_ai` 入口；因此无法判断 Rust 是 **多跑了一次 gate 通过**，还是 **少跑了一次 bit6 翻转但多走一步**。落地卡必须先补 §5.2 探针，再按探针结果改；没有探针前不要加像素补偿。
- 若落地卡实测某次 `UpdateEnemy` 内 `x_writes==2`，才说明 §2.3 跳表之外还有路径，应带着同一帧的 ctwrite 回到本规格重开。

## 6 边界与分级

- A：`crawler.asm` 全文链、`ShouldCrawlerMove 07:F852`、`CrawlerMovementRoutinesTable 01:8048` 8 项与标签映射、写点 `$8519/$84DA/$843C/$8497`、f481–f486 捕获表、f484 页面 10B。
- B：单次更新 X 最大值=1 由 8 项表逐行推出（没有反例写点 trace，但 8 行覆盖全部朝向/方向组合）。
- 观测不足：f482/f483 两侧 state 缺行；Rust 侧无逐更新入口探针；f105817 的单次更新内写次数未取得 ctwrite。
- 证据源：`analysis/traces/case-f351-cap230.*`（本卡捕获）、`analysis/traces/case-span227rom.cputrace.log`、`/tmp/r199full`、`/tmp/r228i`、`refs/m1disasm/SRC/enemies/crawler.asm`、`/tmp/m1lst/SRC/areas_common.lst` 行 3502–3630。

## 7 复跑

```bash
python3 - <<'PY'
import importlib.util
from pathlib import Path
spec=importlib.util.spec_from_file_location('sr','tools/scenario_run.py')
m=importlib.util.module_from_spec(spec); spec.loader.exec_module(m)
m.HARNESS=Path('/tmp/scenario_capture190.lua')
m.run_scenario('/tmp/probe230cap.txt')   # f479–f486 全页捕获
PY
```

ROM 跳表核对：

```bash
python3 - <<'PY'
r=open('rom/Metroid (USA).nes','rb').read()[16+0x4000:]  # bank1 offset 0
print(r[0x0048:0x0058].hex())  # fd84a6844a844a84a684fd84f483f483
PY
```
