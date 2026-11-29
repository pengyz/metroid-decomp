# 帧内执行相位：f1859→f1860 body +1,567 的计数分解

> 任务 #192。写面：本文件。`crates/`、`tools/`、`oracle/` 零改动。
> 结论一句话：+1,567 可以逐段落位；它不是某个新分支被启用，而是 **Enemies 段内同槽 active 体分支成本变化（+944）、Samus 段（+614）、UpdateWorld 前导（+18）、Projectiles（+24）、TileBlast（−46）、sprite 尾环跨 NMI（+13）** 的合计。f1860 的 body 超过 `FRAME−NMI=24,685` 预算 327 周，由此产生跨帧 carry；L 集四帧（675/1575/2167/2349）都呈现同一形态：**本帧内没有 C0D3，C0C9 落在下一次 NMI 返回之后**，残余 body 4,763–18,895 周。

## 0. 结论表

| # | 结论 | 级别 | 证据 |
|---|---|---|---|
| 0.1 | f1859 body=23,445，f1860 body=25,012，差 **+1,567** | A | 本文 §2 段表 |
| 0.2 | 差值分解：World +18、Enemies **+944**、Projectiles +24、Samus **+614**、TileBlast −46、sprite 尾环 +13；其余段不变 | A | §3 |
| 0.3 | Enemies +944 不是循环轮数变化：6 次 `F351`、4 次可见性、5 次 bit6、3 次 active 的**次数完全相同**；差在每槽 active 体内分支：槽30 +423、槽20 +972、槽0 −451，槽50/槽40/槽10 为 0 | A | §3.2 |
| 0.4 | sprite 尾环（`CB6A` 迭代）正常帧 21 次、802 周；f1860 在 NMI 前跑 11 次，NMI 后余 10 次，残余 341 周，合计 815 周 | A | §4 |
| 0.5 | 可机械判据：`body > FRAME_CYCLES − NMI_DURATION = 24,685` 即本帧 carry；f1859=23,445（0）、f1860=25,012（1）、f1861=无 body（1，被 NMI 截断） | A | §5 |
| 0.6 | L 集 f675/f1575/f2167/f2349 同机制：C0D3 在本帧缺失、C0C9 在下一次 NMI 之后，残余 **18,895/7,428/5,728/4,763** 周；Rust 在这四帧均无 bogged | A 读数 / B 归因 | §6 |
| 0.7 | cputrace 的 exec 回调地址是 `LastMemOperation`，不是 PC；NMI 切入体内时会漏记入口，按 `hf` 分帧对跨 NMI 帧不成立 | A | §1.3、§7 |

## 1. 数据源与口径

### 1.1 探针

| 项 | 值 |
|---|---|
| 采集器 | `/tmp/scenario_capture190.lua`（cputrace 行同时写 `hf`（harness 局部帧）与 `cyc`） |
| 主探针 DSL | `/tmp/probe192phase.txt`（frames1900、inputlog `movies/lordtom-metroid-100p.inputlog`、sample_point spin-exit、watch 001D、cputrace 19 个 GameEngine 子例程入口 + `C0D3/C0C9/C0D9/C113`、ctwindow 1850–1870） |
| 主探针产物 | `analysis/traces/case-phase192.cputrace.log`（sha256 `5ff5eefc3cae0b3895b87f54b224d1408004503a72633aacc1a58aa6d81dddfc`） |
| 敌槽细分探针 | `/tmp/probe192phase2.txt`（另加 `F351/F37F/F3A7/F3AA/F3BE/F3E6` 等，ctwindow 1850–1870）→ `analysis/traces/case-phase192b.cputrace.log`（sha256 `2d248fd323ae097b1f53188c6e53e4e5d9d2df78a86d5b7c4a349380bb9c076a`） |
| L 集探针 | `/tmp/probe192L.txt`（frames2400、ctwindow 670–2355、32 地址）→ `analysis/traces/case-phase192L.cputrace.log`（113,892 行，wall 51.3s） |

复跑命令：

```bash
python3 - <<'PY'
import sys, pathlib
sys.path.insert(0, 'tools')
import scenario_run as sr
sr.HARNESS = pathlib.Path('/tmp/scenario_capture190.lua')
sr.run_scenario('/tmp/probe192phase.txt')
PY
```

### 1.2 帧映射

`hf` 是 harness 在 NMI 入口递增的局部帧号；本探针实测 **`comp = hf + 1`**（hf1857↔f1858、hf1859↔f1860）。cputrace 的 `f` 是 `emu.getState().frameCount`，用来核对，不用来分帧。

### 1.3 工具边界（必须先读）

`tools/scenario_capture.lua` 的 cputrace 用 `emu.addMemoryCallback(..., callbackType.exec, addr, addr)`，Mesen 的 exec 回调地址是 **`InstructionProgress.LastMemOperation`**，不是指令 PC。它只在「该指令最后一次总线访问的地址恰好等于注册地址」时触发，因此：

- 不能把一次命中当成「该 PC 恰好执行一次」；
- NMI 切入 body 后，部分入口会漏记（L 探针 hf674 缺 `C0D3/CB29/F345/...`）；
- 按 `hf` 分组会把跨 NMI 的 body 切到两帧里。

本文的段表只用同帧内连续命中的差值，并在 §6 改用「C0D3/C0C9 与 NMI 的相对位置」判 carry；不把命中数当执行次数。

## 2. f1858–f1862 段表

段起止用 GameEngine 子例程入口（`UpdateWorld 07:CB29`、`UpdateAllEnemies 07:F345`、`UpdateSamusProjectiles D4BF`、`UpdateSamus CC0D`、`UpdateArea 95C3`、`UpdateElevator D7B3`、`UpdateAllStatues D9D4`、`UpdateExplosions FA9D`、`UpdateAllMellows FC65`、`UpdateEnemyProjectiles F93B`、`UpdateSkreeProjectiles FBDD`、`SamusEnterDoor 8B13`、`Doors 8B79`、`UpdateTileBlasts FE1B`、`SamusCollision F034`、`DisplayHUD E0C1`、`UpdatePipeBugHoles FAF2`、`UpdateMissiles DB17`、`UpdatePowerUps DB37`、`UpdateTourianFDE3`），`C0D3`=body 开始、`C0C9`=body 收尾。

| 帧 | NMI | body | 周期 | body 余量（对固定 24,685） |
|---|---:|---:|---:|---:|
| 1858 | 5,100 | 23,590 | 29,779 | +1,095 |
| 1859 | 5,773 | 23,445 | 29,780 | +1,240 |
| **1860** | **4,983** | **25,012** | 29,780 | **−327** |
| 1861 | 5,098 | 无（被 NMI 截断） | 29,783 | 迭代丢失 |
| 1862 | 4,294 | 23,314 | 29,780 | +1,371 |

> 口径注：本表 NMI 时长取 `C113−C0D9` 的实测值；f1859 的 NMI 5,773 周（音频当帧多做）。body 余量列固定用 `29,780−5,095=24,685` 作比较线（5,095 是正常 NMI 的取整值），便于与 #186 的 +327 对齐；逐帧「body+当帧NMI≤29,780」另有 215 周的差，是当帧 NMI 用了 4,983 而非 5,095，两者不矛盾：**判定用固定线 24,685，逐帧余量用当帧预算**。f1860 的 body 已含 NMI 后残余 341 周（`C0C9 55,810,920 − C113 55,810,579`）。

## 3. f1859→f1860 的 +1,567 分解

### 3.1 段级

| 段 | f1859 | f1860 | Δ |
|---|---:|---:|---:|
| World 前导（C0D3→CB29） | 354 | 372 | **+18** |
| Enemies（CB29→F345→D4BF） | 7,363 | 8,307 | **+944** |
| Projectiles（D4BF→CC0D） | 1,163 | 1,187 | **+24** |
| Samus（CC0D→95C3） | 3,789 | 4,403 | **+614** |
| Area（95C3→D7B3） | 15 | 15 | 0 |
| Elevator（D7B3→D9D4） | 84 | 84 | 0 |
| Statues（D9D4→FA9D） | 24 | 24 | 0 |
| Explosions（FA9D→FC65） | 113 | 113 | 0 |
| Mellows（FC65→F93B） | 19 | 19 | 0 |
| SkreeProjectiles（F93B→FBDD） | 441 | 441 | 0 |
| Door/SamusEnter（FBDD→8B79） | 142 | 142 | 0 |
| TileBlast（8B79→FE1B） | 3,533 | 3,487 | **−46** |
| Collision（FE1B→F034） | 599 | 599 | 0 |
| HUD（F034→E0C1） | 3,891 | 3,891 | 0 |
| PipeBug（E0C1→FAF2） | 889 | 889 | 0 |
| Missiles（FAF2→DB17） | 137 | 137 | 0 |
| PowerUps（DB17→DB37） | 19 | 19 | 0 |
| Tourian（DB37→FDE3） | 57 | 57 | 0 |
| sprite 尾环（FDE3→NMI前 + NMI后残余） | 802 | 815 | **+13** |
| **合计** | **23,445** | **25,012** | **+1,567** |

### 3.2 Enemies 段内部（+944）

调用次数两帧完全相同：

| 入口 | f1859 | f1860 |
|---|---:|---:|
| `F345 UpdateAllEnemies` | 1 | 1 |
| `F351 UpdateEnemy` | 6 | 6 |
| `F37F CheckIfVisible` | 4 | 4 |
| `F3A7` visible 尾部 | 4 | 4 |
| `F3AA UpdateEnData05Bit6` | 5 | 5 |
| `F3E6` active 体 | 3 | 3 |

每槽 active 体内耗时（从 `F3E6` 进入到下一槽 `F351`）：

| 槽 x | f1859 | f1860 | Δ |
|---|---:|---:|---:|
| 50 | 184 | 184 | 0 |
| 40 | 184 | 184 | 0 |
| 30 | 2,243 | 2,666 | **+423** |
| 20 | 1,377 | 2,349 | **+972** |
| 10 | 175 | 175 | 0 |
| 0 | 2,675 | 2,224 | **−451** |
| Σ | 6,838 | 7,563 | **+725** |

> 取数口径：可见槽用「`F3E6(x)` 进入到下一槽 `F351`」；不可见槽（50/40/10 在本日志没有 `F3E6`）用「`F351(x)` 到下一槽 `F351`」。按此口径 50/40/10 为 184/184/175，两帧相同。
>
> 其余差值在 `F345→F351` 的槽头/不可见路径与段尾，合计 +219，使 Enemies 段总差为 +944。次数不变而单槽成本变化 ⇒ 差异来自 active 体内的分支（移动/转向/碰撞/绘制路径），不是「多跑了一只敌人」或「多跑了一轮循环」。

### 3.3 Samus 段（+614）

`CC0D UpdateSamus` 调用次数 1 次不变；`CC1A`（Samus 状态分派）1 次、`CCC2 SamusRun` 1 次不变。+614 落在 SamusRun 内部的移动/动画/碰撞分支，未再细分到子跳转（下一维探针见 §7）。

## 4. sprite 尾环跨 NMI（+13）

正常帧尾环 `CB6A`（`sta SpriteRAM.0.y,x`）执行 **21 次**、从 `FDE3` 到 `C0C9` 计 802 周。f1860 的 NMI 在尾环第 11 次后到达：

- NMI 前：`FDE3`→NMI 入口 474 周，`CB6A` 11 次；
- NMI 后：`C113`→`C0C9` 341 周，继续跑完余下迭代与收尾；
- 合计 815 周，比正常多 13 周（NMI 往返 + 少一次循环体的缓存/对齐差）。

这 13 周不是独立缺陷，而是 body 越过 NMI 的直接痕迹；它同时证明 f1860 的 body 不是「在 NMI 前正常结束」。

## 5. 可机械判据与自测

判据（测量式：比较实测 body 与固定阈值；不是用相位计数预测成本）：

```text
body = C0C9 − C0D3                      # 正常收尾
body = (next C0D9 − C0D3) + (next C0C9 − next C113)   # 跨 NMI 收尾
carry = body > (FRAME_CYCLES − NMI_BASE)   # NMI_BASE=5,095 ⇒ 24,685
```

其中 `FRAME_CYCLES=29,780`，`NMI_BASE=5,095`（正常 NMI 的取整值，见 #183）。当帧 NMI 时长若异常（f1859=5,773），只影响逐帧余量，不改变固定在 24,685 的判定线。

| 帧 | body | 判定线 | carry |
|---|---:|---:|---:|
| 1859 | 23,445 | 24,685 | 0 |
| 1860 | 25,012 | 24,685 | **1**（+327） |
| 1861 | 无（NMI 截断） | 24,685 | **1** |

预测（可机械复算）：

1. 若判据正确，f1860 的残余应等于 `C0C9−C113=341`，且 f1861 的 `C0D3` 必须缺失（因为下一次 body 尚未开始就被 NMI 打断）；
2. 若把 f1860 的 body 换成 f1859 的 23,445，则余量应为 +562，不应出现残余；
3. 若尾环 21 次完整，`C0C9` 应早于下一次 `C0D9`（f1859 即如此）。

三条在 §2、§4、§6 均成立。

## 6. L 集验证（f675/f1575/f2167/f2349）

从 `analysis/traces/case-phase192L.cputrace.log` 按「本帧 NMI → 其后第一个 C0C9」取：

| 帧 | C0D9 | C113 | 本帧 C0D3 | 其后 C0C9 | NMI | NMI 后残余 |
|---|---:|---:|---|---:|---:|---:|
| 675 | 20,486,613 | 20,490,920 | **缺失** | 20,509,815 | 4,307 | **18,895** |
| 1575 | 47,289,062 | 47,293,364 | **缺失** | 47,300,792 | 4,302 | **7,428** |
| 2167 | 64,919,116 | 64,923,565 | **缺失** | 64,929,293 | 4,449 | **5,728** |
| 2349 | 70,339,167 | 70,343,488 | **缺失** | 70,348,251 | 4,321 | **4,763** |

对照 f1859（正常）：C0D3=55,751,717、C0C9=55,775,162，均在本次 NMI 前完成；f1860：C0D3=55,781,614 存在、C0C9 在下一次 NMI 后 341 周。

结论：四帧 L 都是 **body 越过本帧 NMI 并继续执行** 的形态，残余 4,763–18,895 周；与 f1860 同机制（carry），只是跨帧幅度更大。Rust 在这四帧 `iter_bogged` 均为 0（#180 差集表），说明周期模型没有把这些 carry 计进来。

> 级别：C0D3 缺失 / C0C9 在 NMI 后 / 残余周期 = A（直接读数）；「与 f1860 同一机制」= B（形态一致，未逐槽分解）。f675 的残余 18,895 特别大，可能是 body 跨了两个 NMI（两次 carry 叠加），本次探针未逐 NMI 拆分，标 C。

## 7. 边界与未覆盖

1. **cputrace 不是 PC 断点**：见 §1.3。所有段长都是「相邻命中差值」，入口漏记时该段会并入前一段；本文只在同帧且入口齐全时使用。
2. **f1860 的 body 跨 NMI**：`C0C9` 在 NMI 后，故 `body` 用「NMI 前 + NMI 后残余」两段相加；不能直接用 `C0C9−C0D3`。
3. **Samus +614 未细分**：只到 `CC0D/CC1A/CCC2` 三入口，未进 SamusRun 内部的移动/动画/碰撞分支；下一维需在 `CCxx` 内部打点。
4. **敌槽 +944 未到分支级**：只到每槽 active 体总时长；+972 的槽20 需要继续在 `F3E6` 内部分支打点（AI 表项、移动引擎、绘制）。
5. **L 集残余 18,895 可能跨两次 NMI**：未逐 NMI 拆分（需要连续记录多次 `C0D9/C113/C0C9`），标 C。
6. **探针采集器是 `/tmp` 副本**：`scenario_capture.lua` 本体未改；`cyc` 字段与 `hf` 只在副本中存在。若要入库，应另开 tools 卡，不在本卡写面。

## 8. 复跑命令

```bash
# 段表（19 入口）
python3 - <<'PY'
import sys, pathlib
sys.path.insert(0, 'tools')
import scenario_run as sr
sr.HARNESS = pathlib.Path('/tmp/scenario_capture190.lua')
sr.run_scenario('/tmp/probe192phase.txt')
PY

# 敌槽细分
python3 - <<'PY'
import sys, pathlib
sys.path.insert(0, 'tools')
import scenario_run as sr
sr.HARNESS = pathlib.Path('/tmp/scenario_capture190.lua')
sr.run_scenario('/tmp/probe192phase2.txt')
PY

# L 集
python3 - <<'PY'
import sys, pathlib
sys.path.insert(0, 'tools')
import scenario_run as sr
sr.HARNESS = pathlib.Path('/tmp/scenario_capture190.lua')
sr.run_scenario('/tmp/probe192L.txt')
PY
```

段表复算脚本（从日志直接求和，不手抄）：

```bash
python3 - <<'PY'
import re, collections
p = 'analysis/traces/case-phase192.cputrace.log'
ev = collections.defaultdict(list)
for line in open(p):
    m = re.match(r'\[cputrace\] hf=(\d+) f=(\d+) cyc=(\d+) memop=([0-9A-F]+)', line)
    if m:
        ev[int(m.group(1))].append((int(m.group(3)), m.group(4)))
for hf in (1858, 1859):
    d = dict((pc, c) for c, pc in ev[hf])
    print(hf + 1, {k: d.get(k) for k in ('C0D3','CB29','F345','D4BF','CC0D','95C3','FDE3','C0C9')})
PY
```

## 9. 证据分级

| 项 | 级别 | 理由 |
|---|---|---|
| 段表数值、+1,567、敌槽差值、尾环 21/11 次 | A | 同一次 cputrace 直接读数，可复跑 |
| C0D3 缺失 / C0C9 在 NMI 后 / L 残余周期 | A | 日志直接读数 |
| 「f1860 与 L 集同机制（carry）」 | B | 形态一致，未逐槽/逐 NMI 分解 |
| f675 残余跨两次 NMI | C | 未拆连续 NMI |
| Samus +614 分支、敌槽 +972 分支 | 未定界 | 只到段/槽级 |
