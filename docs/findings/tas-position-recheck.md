# 位置差复核：撤回 ScrollX 误算，按 span 门重述终态差与 L4 R2 期望

> 任务 `#485`（`tsk_01M9DQQ5G09B584Y4DZ30Z`）。写面：本文件；`tools/`、`crates/` 零改动。
> 上下游：#481（`$0440/$0450` 终态差）、#482（`rom_trace` 计数/`y_steps`）、#483（ScrollY 定性）、
> #484（span tick 补世界更新的实测否证）、`docs/spec/f482-span-fix-plan.md`。

## 0 结论先行

1. **撤回 #481 §4 的相机耦合算术**：`ScrollY` 是 `$FC`，`ScrollX` 是 `$FD`
   （`refs/m1disasm/SRC/constants_ram.asm:817-818`；`crates/legacy-core/src/ram_map.rs:66,69`）。
   #481 写的 `$0441 - $FD` 减的是 **ScrollX**，不是屏幕 y；那条 y 修正作废。
   本次复核没有重新判定 `$0441`，只撤回那个错误的“扣相机”步骤。
2. **只补 f482/f483 的世界更新不能使位置差归零**，这一点 #484 已经实测：
   `$0440`（slot4 y）在 f517/f583 由差 2 变为**与 emu 相等**，但 `$0450`（slot5 y）
   由差 2/1 **扩大到差 4/4**，并把 morphball 金值锚打红。所以卡面“修 span 后两侧 y 应相等”
   只对 slot4 成立，对 slot5 不成立；正确修法不是补一次 `UpdateWorld`。
3. **L4 R2 不能整体归到 span 门**：`analysis/verify/455/cells-classified.csv`
   当前是 R1 14 / R2 133 / R3 3 / R4 1（151 格）；#454/#457 重分类后的
   14/137/0/0 尚未回写该 CSV。按 CSV 的 R2 133 与 #482 零更新窗
   （f671–673、f685–700）机械求交，只有 **4 格**（f671/672/673/700，均
   `case-mechanism-input-conflict`）。修 span 后 L4 match 的经验预期是
   **21，至多 22–25（+4 上限）**，不是 137 格全部转绿。
4. **默认 TAS 首分歧不会因 span 修复而变早**：默认口径首分歧是 f1 `$0404` 128B（上电初始化）；
   抑制 boot 后按 #482 规格的期望仍是 **f1904 `$0431` 4B 或更晚**，不是 f484。span 修复
   只解决 f482/f483 的计数与 `$0440`，不产生新的首分歧，也不消除 f1904。

## 1 撤回 #481 §4：口径与依据

### 1.1 变量表（A 级）

| 地址 | 符号 | 依据 |
|---|---|---|
| `$00FC` | `ScrollY` | `refs/m1disasm/SRC/constants_ram.asm:817`；`ram_map.rs:66` |
| `$00FD` | `ScrollX` | `refs/m1disasm/SRC/constants_ram.asm:818`；`ram_map.rs:69` |

#483 已用 f400–f1000 逐帧 dump 复核：两侧 `ScrollY` 594/594 帧全为 0，
1–2px 的差全部在 `ScrollX`。因此：

```text
错误（#481 §4）：屏幕 y = $0441 - ScrollY   # 实际减的是 $FD = ScrollX
正确：          屏幕 y 只由世界坐标 + ScrollY($FC) 决定；ScrollX($FD) 只影响 x
```

`$0440/$0450` 是两槽的世界 y，本身已含房间内位置；不能再用任一 Scroll 变量去“扣”。

### 1.2 撤回范围

- 撤回 `$0441 - $FD`、`$0450 - $FD` 两条算术以及“相机耦合”解释。
- 保留 #481 的事实：`$0440/$0450` 在两段稳定窗内确实有终态差；只是原因不是相机。
- 不重开 #481，本卡用新结论覆盖其 §4 的解释。

## 2 #482 的 H2：span tick 吞世界更新

### 2.1 #482 读数（已复核）

`/tmp/r482/rom.jsonl` 的 `f345/f351/f3aa` 计数：

| 帧 | F345 | F351 | F3AA | 说明 |
|---|---:|---:|---:|---|
| f481 | 1 | 6 | 6 | 正常更新 |
| **f482** | **0** | **0** | **0** | Rust span，整帧不跑 `UpdateAllEnemies` |
| **f483** | **0** | **0** | **0** | 同上 |
| f484 | 1 | 6 | 6 | 恢复 |

同期 emu（`analysis/traces/case-span227rom.cputrace.log`）f482/f483 都是
`F345=1/F351=6/F3AA=6`。这是 #484 的入口证据，不是本次新测。

### 2.2 终态差与更新次数

`/tmp/r482/rust.state.jsonl` 与 FCEUX dump（`$0400` 段）逐帧对齐后：

| 帧 | `$0440` emu/Rust | `$0450` emu/Rust | 备注 |
|---|---|---|---|
| f482 | 40 / 40 | 40 / 40 | 漏跑两拍，y 尚未分叉 |
| f483 | 41 / 40 | 40 / 40 | 同上 |
| f490 | 44 / 44 | 44 / 44 | 两侧重新同值 |
| f517 | 65 / 63 | 63 / 65 | 进入终态差窗口 |
| f583 | 65 / 63 | 97 / 98 | 同上 |

结论：f482/f483 漏的两拍**没有在 f490 前留下 y 差**；f517/f583 的差是后续更新时序累积的，
不能简单写成“漏 2 拍 ⇒ 少走 2px”。这正是 #484 的实测结果与卡面预期不同的原因。

## 3 修 span 后的期望值（用 #484 的实测，不用推断）

#484 在 `frame/engine.rs` span 分支补 `world_update_world()`（读数见
`docs/findings/tas-round37.md:18-26`）：

| 观测 | 改前 | 补 span 后 | emu | 判读 |
|---|---:|---:|---:|---|
| f482/f483 `F345/F351` | 0/0 | **1/6** | 1/6 | 计数对齐 |
| f517 `$0440` | 0x3F | **0x41** | 0x41 | slot4 相等 |
| f583 `$0440` | 0x3F | **0x41** | 0x41 | slot4 相等 |
| f517 `$0450` | 0x41 | **0x43** | 0x3F | 差从 2 扩到 4 |
| f583 `$0450` | 0x62 | **0x65** | 0x61 | 差从 1 扩到 4 |
| morphball 金值锚 f820 敌 B | 43 | **45** | 43 | 打红 |

所以：

- **slot4（`$0440`）期望**：f517 与 f583 两侧都 `0x41`（65）。
  这是 #484 实测，不是推断。
- **slot5（`$0450`）期望**：不是“相等”。补一次 WorldUpdate 把 Rust 推得**更远**
  （f517 0x43 vs 0x3F、f583 0x65 vs 0x61）。它需要的是完整迭代完成语义（含
  `inc FrameCount` 的时序与门队列收口），而不是在迭代中间多补一次 update。
- **判断**：卡面第 2 条“两侧 y 应相等”只对 `$0440` 成立；对 `$0450` 是**否证**。
  谁若在数据里看到两侧 `$0450` 也相等，应检查是否把 `$0440` 与 `$0450` 的行写反，
  或是否引入了别的更新顺序改动。

## 4 L4 R2 格与 span/载房窗

### 4.1 逐格对账

分母必须写清：`analysis/verify/455/cells-classified.csv` 当前是
R1 14 / R2 133 / R3 3 / R4 1（151 格）；#454/#457 的 14/137/0/0 是重分类后的
台账口径，**CSV 工件尚未更新**，所以机械求交用 CSV 的 R2 133。

机械过滤（`category=="R2"` 且帧号在 f671–673 或 f685–700）：

```bash
python3 - <<'EOF'
import csv
rows=list(csv.DictReader(open('analysis/verify/455/cells-classified.csv')))
for r in rows:
    f=int(r['frame'])
    if r['category']=='R2' and (671<=f<=673 or 685<=f<=700):
        print(r['case'], f, r['tag'], r['diff_px'])
EOF
```

输出 4 行：

| case | 帧 | tag | diff px |
|---|---|---|---|
| `case-mechanism-input-conflict` | 671 | `c671` | 23,225 |
| 同上 | 672 | `c672` | 23,333 |
| 同上 | 673 | `c673` | 23,432 |
| 同上 | 700 | `end` | 23,920 |

其余 129 个 R2 格（133−4）的采集帧（f420–f2390 的其它 case）不在这两个零更新窗内；
它们可以继续由普通帧相位解释，不能归到 span 门。同 case 的 f661/662/670/674/676/678/680
是相邻帧但不是零更新窗，不计入；把“同 case 11 diff 格”当 span 候选是错的。

### 4.2 修 span 后的 match 期望与上限

- 当前 gen4：172 格，**match 21 / diff 151**（`gates/cli.py l4`）。
- 即使 4 个 span 窗格全部修绿，上限是 **25**；129 个非 span 的 R2 不会因此改变。
- #484 的补 update 只对齐计数，没有跑 L4；它没有让 `$0450` 变好，也没有证据表明
  这 4 格会全部转绿。**经验预期：match 维持 21，至多 22–25；不应期待 +11，更不能期待 +137。**
- 若修 span 后 L4 match 一次跳 ≥25，按否证处理：说明判定腿/参考或别的相位也被改动了，
  不是 span 修复的功劳。

## 5 可证伪预测

| 预测 | 应观测 | 否证 |
|---|---|---|
| P1 `$0440` | 完整 span 修复后 f517/f583 两侧都 0x41（65） | 任一侧≠0x41 ⇒ 实现/顺序错 |
| P2 `$0450` | 只补 WorldUpdate 时 f517 Rust 0x43（emu 0x3F）、f583 0x65（emu 0x61）；完整迭代修复才可能回到相等 | 若补 WorldUpdate 后两侧全等 ⇒ 改动不止 span，或行写反 |
| P3 L4 | match 保持 21，至多 22–25；上限 25 | 跳到 ≥25 ⇒ span 归因过宽或判定腿变 |
| P4 TAS 默认首分歧 | 默认仍 f1 `$0404` 128B；抑制 boot 后 ≥f1904 `$0431` 4B | 首分歧落到 f484 或更早 ⇒ 补更新引入新差 |
| P5 金值 | morphball f820 敌 B 位形回到 43 才允许合入 | 停在 45/46 ⇒ 修复顺序与 ROM 不同，必须回滚 |

## 6 边界

- 只写本文件；`tools/`、`crates/` 零改动。
- #484 的实验读数来自其运行侧产物；当前工作树可能有该实验的在途副本（`engine.rs` 的 `#484 实验` 注释），那不是本卡改动，也不能当基线。
- L4 的 4 格只做了**帧窗重叠**判定；采集场景与 TAS 输入不完全相同，不能保证
  每一格都在同一世界更新相位。严格归因需要按场景单独取 span 窗。
- `$0441` 的 199/200 采样缺口仍属 #481/#482 的补采样范围，本卡不重复判定。
- 本卡没有重跑 2400 帧；P4 的默认首分歧引用当前 `report.json` 与 #482 规格。

## 7 复跑

```sh
cd /home/peng/workspace/metroid-decomp
# 1) 变量表
grep -n 'ScrollY\|ScrollX' refs/m1disasm/SRC/constants_ram.asm | head
# 2) f482/f483 计数（#482 产物）
python3 - <<'PY'
import json
for l in open('/tmp/r482/rom.jsonl'):
    d=json.loads(l)
    if d['f'] in (481,482,483,484):
        print(d['f'], d['f345'], d['f351'], d['f3aa'])
PY
# 3) #484 的 span 实验读数
sed -n '1,45p' docs/findings/tas-round37.md
# 4) R2 与 span 窗
python3 - <<'PY'
import csv
for r in csv.DictReader(open('analysis/verify/455/cells-classified.csv')):
    if r['case']=='case-mechanism-input-conflict':
        print(r['frame'], r['category'], r['diff_px'])
PY
```
