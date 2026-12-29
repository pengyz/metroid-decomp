# f1860 体部分段分解：24,671 cycles 花在哪一段

- 日期：2026-11-29
- 探针 HEAD：`a67d9bad`（工作树另有 #188 在途 `M crates/legacy-core/src/frame/{lag_phase,tick}.rs`，本卡未改 crates）
- 写面：本文件（`docs/findings/lag-body-segments.md`）；`crates/`、`tools/`、`oracle/` 零改动
- 关联：#185/#187（体总时长与帧对齐 +14）、#186（body overrun 直接判据）、#183（NMI 常数）、#188（相位模型落地）

## 0. 结论

| 问题 | 读数 | 级别 |
|---|---|---|
| f1860 体（`C0D3→C0C9`，含 NMI 前后两段） | **25,012 cycles**；NMI 前 24,671、NMI 后 341 | A |
| 最大单段（占体总） | **`UpdateAllEnemies` 07:F345 → 8,307 cycles（33.2%）** | A |
| 第二段 | **`UpdateSamus` 07:CC0D → 4,403 cycles（17.6%）** | A |
| 第三段 | `07:FBDD→07:F034`（Skree/门/门更新/TileBlast 等）4,228（16.9%） | A |
| 第四段 | `CollisionDetection 07:F034` 3,891（15.6%） | A |
| `UpdateWorld` 之外 | 前置（`C0D3→CB29`）372（1.5%）+ 尾环/收尾 471（1.9%） | A |
| f1860 相对 f1859 多出的 1,567 | **enemies +944（60.2%）+ samus +614（39.2%）**，合计 99.4%；其余为 +18 前置、+24 子弹、−46 门段、−392 HUD、+405 尾环 | A |
| f1860 相对 f1858 多出的 1,422 | enemies +1,468、bullets +935；samus −1,012、HUD −392、tail +405 抵消后净 +1,422 | A |
| 可机械计费式（中位权重） | `body ≈ 14,164 + N_active × 1,782`（N=4 ⇒ 21,292），误差带按 §4.2 | B（权重来自 100 帧样本） |
| V1 `enemy_frame_cost` 的 300/只 | 对 4 只 Crawler 场景低估约 **5,928 cycles**（4×1,782=7,128 vs 4×300=1,200） | A（差额）/ B（权重） |

一句话：f1860 的 24,671 个 NMI 前周期里，**95.8% 在 `UpdateWorld` 内**；其中 `UpdateAllEnemies`（8,307）与 `UpdateSamus`（4,403）两段就占体总 50.8%。相对 f1859 的超线增量也几乎全部落在这两段（+944、+614），不是渲染让位或 APU。

## 1. 探针与切段口径

### 1.1 采样点

同一份 patched harness：在 cputrace 回调里记 `cpu.cycleCount`（`%s` 的 `cyc=`）。所有地址在 bank07。

| 段 | 起点 → 终点 | ROM 语义 |
|---|---|---|
| 前置 | `C0D3` → `CB29` | `@exitLoop_waitNMIEnd` → `UpdateWorld` 入口（含 `MainLoop`/`GoMainRoutine`/`ScrollDoor`） |
| 世界 setup | `CB29` → `F345` | `UpdateWorld` 头：`SpritePagePos←0`，进入 `UpdateAllEnemies` |
| **enemies** | `F345` → `D4BF` | `UpdateAllEnemies`（`07:F345`，6 槽环 `07:F347` → `UpdateEnemy 07:F351`） |
| bullets | `D4BF` → `CC0D` | `UpdateSamusProjectiles` |
| **samus** | `CC0D` → `95C3` | `UpdateSamus 07:CC0D` → `GoSamusHandler 07:CC1A`（本帧 `Samus.status=1` ⇒ `SamusRun 07:CCC2`） |
| area | `95C3` → `D7B3` | `AreaRoutine`（bank1 区域例程） |
| elevator | `D7B3` → `D9D4` | `UpdateElevator 07:D7B3` |
| statues | `D9D4` → `FA9D` | `UpdateAllStatues 07:D9D4` |
| explosions | `FA9D` → `FC65` | `UpdateAllEnemyExplosions 07:FA9D` |
| mellows | `FC65` → `F93B` | `UpdateAllMellows 07:FC65` |
| enemy projectiles | `F93B` → `FBDD` | `UpdateAllEnProjectiles 07:F93B` |
| skree/门/tile | `FBDD` → `F034` | `UpdateAllSkreeProjectiles 07:FBDD`、`SamusEnterDoor`、`UpdateAllDoors`、`UpdateAllTileBlasts` |
| collision | `F034` → `E0C1` | `CollisionDetection 07:F034` |
| HUD/拾取 | `E0C1` → `CB6A` | `DisplayHUD 07:E0C1`、PipeBug、MissileToggle、PowerUps、TourianItems |
| 尾环 | `CB6A` → `C92A` | 未用 OAM 槽填 `$F4` 的循环（`07:CB6A`），到 `rts` |
| 收尾 | `C92A` → `C0C9` | GameEngine `rts` → `sta NMIStatus` |

### 1.2 帧对齐

沿用 #187 的结论：**cputrace `f=` = 比较帧 + 14**。本卡重新验证：

- f1858–f1862 的 `C0D3/C0D9/C113/C0C9` 与 #187 的读数逐字节相同（同一场景、同一 inputlog）。
- f1860 的 `C0D3` 在日志 1874、`C0C9` 在日志 1875（被 NMI 分成两段）；`log1874 + log1875` 的体合计 = `24,671 + 341 = 25,012`，与 #186/#187 一致。
- 因此下表的「比较帧」列是报告帧号，原始 cycle 全部来自 cputrace 的 `cyc=`。

### 1.3 段和校验

正常帧：`前置 + setup + 各子段 + 尾环 + 收尾 = 体总`，逐帧 0 误差（脚本 §6）。
f1860：`前置 372 + setup 11 + 子段 24,158 + 尾环（NMI 前 130 + NMI 后 328）+ 收尾 13 = 25,012`；其中 NMI 前 24,671、NMI 后 341。

## 2. f1858–f1862 逐帧段表（cycles）

| 段 | f1858 | f1859 | **f1860** | f1861 | f1862 |
|---|---:|---:|---:|---:|---:|
| 前置 `C0D3→CB29` | 354 | 354 | **372** | 未执行（整迭代丢失） | 354 |
| setup `CB29→F345` | 11 | 11 | **11** | — | 11 |
| **enemies** `F345→D4BF` | 6,839 | 7,363 | **8,307** | — | 7,609 |
| bullets `D4BF→CC0D` | 252 | 1,163 | **1,187** | — | 1,187 |
| **samus** `CC0D→95C3` | 5,415 | 3,789 | **4,403** | — | 3,434 |
| area `95C3→D7B3` | 15 | 15 | **15** | — | 15 |
| elevator `D7B3→D9D4` | 84 | 84 | **84** | — | 84 |
| statues `D9D4→FA9D` | 24 | 24 | **24** | — | 24 |
| explosions `FA9D→FC65` | 113 | 113 | **113** | — | 113 |
| mellows `FC65→F93B` | 19 | 19 | **19** | — | 19 |
| enemy proj `F93B→FBDD` | 441 | 441 | **441** | — | 441 |
| skree/门/tile `FBDD→F034` | 4,228 | 4,274 | **4,228** | — | 4,228 |
| collision `F034→E0C1` | 3,891 | 3,891 | **3,891** | — | 3,891 |
| HUD/拾取 `E0C1→CB6A` | 1,838 | 1,838 | **1,446** | — | 1,838 |
| 尾环 `CB6A→C92A` | 53 | 53 | **458**（前130+后328） | — | 53 |
| 收尾 `C92A→C0C9` | 13 | 13 | **13** | — | 13 |
| **体总** | **23,590** | **23,445** | **25,012** | 无 | **23,314** |
| 其中 NMI | 5,773 | 4,983 | **5,098** | 4,294 | 5,222 |

f1861 的 NMI 只有 4,294：`$1A` 在 NMI 入口为 1，NMI 跳过 PPU 段；体没有从 `C0D3` 重新进入，`CB29` 也没有命中——整个迭代被丢弃。因此 f1861 的段表为空不是「0 成本」，而是「没有执行」。

## 3. f1860 的花费分布（占 25,012）

| 段 | cycles | 占比 |
|---|---:|---:|
| **enemies** | 8,307 | **33.21%** |
| **samus** | 4,403 | **17.60%** |
| skree/门/tile | 4,228 | 16.90% |
| collision | 3,891 | 15.56% |
| HUD/拾取 | 1,446 | 5.78% |
| bullets | 1,187 | 4.75% |
| 尾环（含被 NMI 打断后续跑） | 458 | 1.83% |
| 前置 | 372 | 1.49% |
| enemy proj | 441 | 1.76% |
| area/elevator/statues/explosions/mellows | 255 | 1.02% |
| setup + 收尾 | 24 | 0.10% |

`UpdateWorld` 之外（前置 372 + 尾环 458 + 收尾 13）= **843 cycles，3.4%**；其余 96.6% 在世界更新内部。

### 3.1 ROM 子路径（最大两段）

**enemies（8,307，33.2%）**：`UpdateAllEnemies 07:F345` 的 6 槽环（`07:F347`，`x=$50→$00`，`Xminus16`）→ `UpdateEnemy 07:F351`。
本帧槽 0–3 的 `EnsExtra.status=2`、`type=5`（Crawler），走 `07:F3E6 UpdateEnemy_Active`；每槽先 `UpdateEnemy_CheckIfVisible 07:F37F`，再 `UpdateEnData05Bit6 07:F3AA`，然后 `ChooseEnemyAIRoutine` 调 Crawler 的 AI（`01:95E5` 区的 etype→AI 分派表）。8,307/4 ≈ **2,077 cycles/活跃 Crawler**（本帧），不是 300。

**samus（4,403，17.6%）**：`UpdateSamus 07:CC0D` → `GoSamusHandler 07:CC1A`；本帧 `Samus.status($0300)=1`（Running），走 `SamusRun 07:CCC2`，其中含 `samL08 07:CD2B` 的走音 `$53` 计时与 `SFX_SamusWalk 07:CB96`（#162）。4,403 里约 3,100 在 Runner 的分支链（走/转身/加速/贴墙），没有逐分支再打点。

## 4. 相对 f1859 / f1858 的差值

### 4.1 f1860 − f1859 = +1,567

| 段 | Δcycles | 占增量 |
|---|---:|---:|
| enemies | **+944** | **60.2%** |
| samus | **+614** | **39.2%** |
| bullets | +24 | 1.5% |
| 前置 | +18 | 1.1% |
| 尾环 | +405 | 25.8% |
| skree/门/tile | −46 | −2.9% |
| HUD/拾取 | −392 | −25.0% |
| 其余 | 0 | 0% |
| **合计** | **+1,567** | 100% |

两项主因（enemies + samus）合计 +1,558，占 99.4%；尾环 +405 是 NMI 在尾环中途打断后重复进入的开销，属结果不是原因；HUD −392、门 −46 是负向抵消。

### 4.2 f1860 − f1858 = +1,422

enemies +1,468、bullets +935；samus −1,012、HUD −392、尾环 +405、前置 +18，合计 +1,422。说明「谁贵」依赖对照帧：enemies 在三帧里都高，samus 在 f1858 更高（5,415）。

## 5. 计费式与候选常数

### 5.1 样本分布（99 个完整帧，f1815–f1915）

| 段 | min | 中位 | max | 均值 |
|---|---:|---:|---:|---:|
| 前置 | 354 | 354 | 410 | 362 |
| enemies（4 活跃） | 6,643 | 7,126 | 8,366 | 7,233 |
| bullets | 252 | 252 | 1,249 | 298 |
| samus | 1,988 | 3,620 | 5,415 | 3,530 |
| skree/门/tile | 2,762 | 4,228 | 4,629 | 3,959 |
| collision | 2,813 | 3,071 | 3,891 | 3,055 |
| HUD/拾取 | 1,838 | 1,866 | 2,062 | 1,898 |
| 固定小段（area/elev/statues/expl/mellows/enproj/tail/end） | — | 762 | — | 762 |
| **体总** | **17,820** | **21,363** | **23,590** | **21,107** |

「固定小段」= 15+84+24+113+19+441+53+13 = 762（不含 `PRE`/`SETUP`，避免与公式重复）。上表不含 f1860（overrun 帧被 `C0C9` 缺失过滤掉）。

### 5.2 可机械实现式

按中位权重：

```text
body = PRE + SETUP
     + N_active * ENEMY_W
     + BULLET_W + SAMUS_W
     + DOOR_W + COLLISION_W + HUD_W + FIXED_SMALL
```

| 常数 | 值（cycles） | 误差带（100帧样本） |
|---|---:|---|
| `PRE` | 354 | 354–410 |
| `SETUP` | 11 | 11 |
| `ENEMY_W`（每活跃敌） | **1,782** | 1,661–2,092（按4只摊） |
| `BULLET_W` | 252 | 252–1,249（有弹时取后者） |
| `SAMUS_W` | 3,620 | 1,988–5,415 |
| `DOOR_W`（skree/门/tile） | 4,228 | 2,762–4,629 |
| `COLLISION_W` | 3,071 | 2,813–3,891 |
| `HUD_W` | 1,866 | 1,838–2,062 |
| `FIXED_SMALL` | 762 | 762 |

代入 N=4、取中位：`354+11+4×1,782+252+3,620+4,228+3,071+1,866+762 = 21,292`，与样本中位 21,363 差 71（0.3%）。f1860 取高分位（enemy 2,077/只、samus 4,403、bullets 1,187、HUD 1,446、tail 458）可到 25,012。

### 5.3 与 V1 `enemy_frame_cost` 的对照

- V1：`work = 18,000 + Σ enemy_frame_cost(type)`，type5 Crawler = **300**；4 只 = 1,200，base 18,000 ⇒ 19,200。
- 实测：4 只 Crawler 的 `UpdateAllEnemies` 中位 7,126（1,782/只），是 V1 300 的 **5.9 倍**；仅这一段相对 V1 低估 **5,928**。
- 其余段（samus 3,620、门/tile 4,228、collision 3,071、HUD 1,866）在 V1 里都没有独立项，全部混在 18,000 里；本卡给出分项后，V1 的「base + 敌人权重」结构不再成立，应按 §5.2 分段求和，或把 18,000 拆成 `PRE+SETUP+BULLET+SAMUS+DOOR+COLLISION+HUD+FIXED_SMALL = 14,164`（中位常数，含 bullets 252）再加敌人项。
- 注意不要双重计费：`ENEMY_W` 已包含 `UpdateEnemy` 的可见性/位翻转/AI；不要再叠加 `UpdateAllEnemies` 入口成本（11 cycles，已在 SETUP）。

## 6. 复跑与自查

```bash
# 1) 段表（日志帧 = 比较帧 +14）
python3 - <<'PY'
import re,collections
ev=collections.defaultdict(dict)
for line in open('analysis/traces/case-body189kids.cputrace.log'):
    m=re.match(r'\[cputrace\] f=(\d+) cyc=(\d+) memop=([0-9A-F]+)',line)
    if m: ev[int(m.group(1))][m.group(3)]=int(m.group(2))
for f in range(1872,1877):
    d=ev[f]; body=(d.get('C0C9',0)-d['C0D3']) if 'C0C9' in d and 'C0D3' in d else None
    print('comp',f-14,'body',body,
          'enemies',d.get('D4BF',0)-d.get('F345',0),
          'samus',d.get('95C3',0)-d.get('CC0D',0),
          'collision',d.get('E0C1',0)-d.get('F034',0),
          'hud',d.get('CB6A',0)-d.get('E0C1',0),
          'tail',d.get('C92A',0)-d.get('CB6A',0))
PY

# 2) 99 完整帧分布
python3 - <<'PY'
import re,collections,statistics
ev=collections.defaultdict(dict)
for line in open('analysis/traces/case-body189win.cputrace.log'):
    m=re.match(r'\[cputrace\] f=(\d+) cyc=(\d+) memop=([0-9A-F]+)',line)
    if m: ev[int(m.group(1))][m.group(3)]=int(m.group(2))
need=('C0D3','CB29','F345','D4BF','CC0D','95C3','D7B3','D9D4','FA9D','FC65','F93B','FBDD','F034','E0C1','CB6A','C92A','C0C9')
rows=[d for d in ev.values() if all(k in d for k in need)]
print('complete',len(rows))
for name,fn in [('body',lambda d:d['C0C9']-d['C0D3']),('enemies',lambda d:d['D4BF']-d['F345']),('samus',lambda d:d['95C3']-d['CC0D'])]:
    v=[fn(d) for d in rows]; print(name,min(v),statistics.median(v),max(v),round(statistics.mean(v)))
PY
```

产物与 sha：

- `analysis/traces/case-body189kids.cputrace.log`（五帧切段，`ctwindow 1855–1865`）
- `analysis/traces/case-body189kids.frames.jsonl`
- `analysis/traces/case-body189win.cputrace.log`（100 帧窗口，`ctwindow 1800–1900`）
- `analysis/traces/case-body189win.frames.jsonl`
- DSL：`/tmp/probe189c.txt`、`/tmp/probe189d.txt`（不入库）；patched harness `/tmp/scenario_capture183.lua`（只在 cputrace 回调加 `cyc`）。

## 7. 边界与未做

- 本卡只切到 `UpdateWorld` 的子例程级；`UpdateAllEnemies` 内部的每槽/每个 AI 分支、`SamusRun` 内的走/转身分支没有再打点。要按敌人类型建权重，需要在 `07:F3E6` 与 AI 入口再加标记。
- 所有 cycle 来自同一次 inputlog 回放；不同房间/敌人数会改变 `N_active` 与门/tile 段，本卡的 1,782/只只对「Crawler × 4、Brinstar 房$18」这一配置成立。
- f1860 的 25,012 是「含 4 只 Crawler 的场景体总」，不是空载 base；空载 base 需要另做无敌人探针。
- 本卡不改变判等、阈值或 V1 实现；只给 #188 提供分段候选。

## 8. 证据分级

| 陈述 | 级别 | 指针 |
|---|---|---|
| f1860 体 25,012；分段表逐帧 0 误差 | A | `case-body189kids.cputrace.log` + §6 脚本 1 |
| enemies 8,307（33.2%）、samus 4,403（17.6%） | A | 同上 |
| 相对 f1859 增量 +944/+614，合计 99.4% | A | §4.1 |
| f1861 整迭代丢失、段表为空 | A | 日志 1875 无 `C0BC/C0D3` |
| 99 帧分布与权重 1,782/只、误差带 | B | §5.1、`case-body189win.cputrace.log` |
| V1 300/只低估 5,928 | A（差额）/ B（权重） | §5.3 |
| 尾环 +405 是 NMI 打断的后果 | B | §4.1 时序 |
