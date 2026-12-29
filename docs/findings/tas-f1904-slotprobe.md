# f1904 逐槽打点：判死「NMI 切开」与「槽更新时刻不同」

> 卡：#223（tsk_01M8N5KMRR91YZW15MBKCA）
> HEAD：`bfb51b26`（Mesen2 2.1.1，oracle sha `ae43f143…`）
> 写面：本文件。`crates/`、`tools/` 零改动。

## 0. 结论

1. **C2「f1904 帧内被 NMI 切开」判死**。f1904 对 `$0400-$045F` 的写集中在同一段连续执行里：槽 1/4/5 走完整的 `LEB4D` 生成链（`EB2E→EB55→EB5E→EB68→EB74→FB81→FB87→F863→F86F`），槽 3 走常规更新链（`84DD/DE2E/F3BD`）；没有出现「一半槽在前、一半槽在后、中间夹 NMI」的写序。
2. **C3「各槽更新时刻不同」只解释槽 3，不解释 4/5**。槽 3 两侧都进了更新，但 emu 的 X 前进一步（`$0431 77`）、Rust 未走（`78`），且 data05 bit6 相反——是同一槽的更新相位/FC 基准差异，不是生成事件。
3. **槽 4/5 的真因（新候选 C5）**：emu 在 f1904 **从房间对象段生成了槽 4/5（以及槽 1）**；Rust 同帧没有生成，仍保留旧占用者，所以 X/data05 停在旧值。`$0431` 的 4 B 里，`$0441/$0445/$0455` 属于 C5，`$0431` 属于 C3。
4. 因此「#222 的逐槽更新集合差异」要拆成两件事：**生成事件差异（槽4/5）+ 更新相位差异（槽3）**。两者都不是 NMI 切开。
5. 修复规格与判据见 §5；C2 无补丁，C5 改生成触发，C3 需另卡钉 FC/表基准。

## 1. 探针与产物

DSL：`/tmp/probe223.txt`（sha256 `7d5e24b9…`），要点：

```
name case-f1904-slots
frames 1910
inputlog movies/lordtom-metroid-100p.inputlog
sample_point spin-exit
watch_range 0400-045F
watch 002D
cputrace F351
cputrace F37F
cputrace F3A7
cputrace F3AA
ctwindow 1898 1910
ctwrite 0400
...  # 0400-045F 共 96 条
ctwrite 045F
```

运行：`python3 tools/scenario_run.py` 的 `run_scenario('/tmp/probe223.txt')`，并把 `scenario_run.HARNESS` 指向带 `hf/cyc` 的 `/tmp/scenario_capture190.lua`（只给 cputrace 行加 `hf=`、`cyc=`，不改主库）。wall 43.1s，trace 1878 行。

产物：
- `analysis/traces/case-f1904-slots.frames.jsonl`（`f`+`w.ens`）
- `analysis/traces/case-f1904-slots.cputrace.log`（`f/hf/memop/pc/a/x/y/sp`）
- `analysis/traces/case-f1904-slots.ctwrite.log`（179 笔写：`f/addr/val/pc`）
- `analysis/traces/case-f1904-slots.run.json`、`.done`

帧映射沿用 #210/#222：`ctwrite f=1918` ↔ 比较帧 1904（+14；ctwrite 的 `f` 是 `emu.getState().frameCount`，不是 harness 局部帧）。

## 2. f1904 的逐槽写表（A）

`f=1918`、且地址落在 `$0400-$045F` 的全部写：

| 槽 | 偏移 | 写入值 | PC | 路径 |
|---|---|---|---|---|
| 1 | 0 | `C8` | `EB55` | LEB4D 生成：Y |
| 1 | 1 | `BC` | `EB5E` | LEB4D 生成：X |
| 1 | 4 | `00` | `EB68` | LEB4D 生成：isHit |
| 1 | 5 | `1C→38` | `EB74→FB81` | 生成 data05 → 朝向初始化 |
| 1 | 9 | `01` | `FB87` | status=1 |
| 1 | 11/13 | `02/01` | `F86F/F863` | health/prevStatus |
| 1 | 15 | `00` | `EB2E` | specialAttribs |
| 3 | 1 | `78→77` | `84DD` | 移动写回 X（方向左） |
| 3 | 5 | `5A` | `DE2E`+`F3BD` | data05 帧翻转 |
| 4 | 0 | `28` | `EB55` | 生成：Y |
| 4 | 1 | `9C` | `EB5E` | 生成：X |
| 4 | 4 | `00` | `EB68` | 生成：isHit |
| 4 | 5 | `58→B0` | `EB74→FB81` | 生成 data05 → 朝向 |
| 4 | 9 | `01` | `FB87` | status=1 |
| 4 | 11/13 | `02/01` | `F86F/F863` | health/prevStatus |
| 4 | 15 | `00` | `EB2E` | specialAttribs |
| 5 | 0 | `38` | `EB55` | 生成：Y |
| 5 | 1 | `AC` | `EB5E` | 生成：X |
| 5 | 4 | `00` | `EB68` | 生成：isHit |
| 5 | 5 | `18→30` | `EB74→FB81` | 生成 data05 → 朝向 |
| 5 | 9 | `01` | `FB87` | status=1 |
| 5 | 11/13 | `02/01` | `F86F/F863` | health/prevStatus |
| 5 | 15 | `00` | `EB2E` | specialAttribs |

复算命令（ctwrite 日志 → 表）：

```bash
python3 - <<'PY'
import re
for ln in open('analysis/traces/case-f1904-slots.ctwrite.log'):
    m=re.search(r'f=(\d+) addr=([0-9A-F]{3}) val=([0-9A-F]{2}) pc=([0-9A-F]{4})',ln)
    if not m: continue
    f=int(m.group(1)); a=int(m.group(2),16)
    if f==1918 and 0x400<=a<0x460:
        print((a-0x400)//16,(a-0x400)%16,m.group(3),m.group(4))
PY
```

## 3. 三件事的边界

### 3.1 生成链（槽 1/4/5）

PC 序列 `EB2E→EB55→EB5E→EB68→EB74→FB81→FB87→F863→F86F` 与 ROM：

- `LEB4D ; 07:EB4D`（`prg7_engine.asm:8937-8958`）：Y/X/isHit/data05 初始化；
- `InitEnemyFacing… ; 07:FB81`（`prg7_engine.asm:12250-12270`）：按 Samus 方位改 data05 低半字节；
- `FB87` 写 status=1；`F863/F86F` 写 prevStatus/health；`EB2E` 清 specialAttribs。

这条链是**生成一个先前不存在（或已死可复用）的槽**，不是每帧更新。

### 3.2 槽 3 的更新

槽 3 没有生成链，只有：
- `84DD` 两次写 `$0431`：`78→77`（`sta Ens.0.x,x`，移动写回）；
- `DE2E`、`F3BD` 写 `$0435`=`5A`（data05 bit6 翻转）。

⇒ 槽 3 在 f1904 确实被更新；emu 让它向左移动一步，Rust 没有移动，且 bit6 相反。这与 #222 的 FC 两列（0x50/0x51）观察一致：是**更新相位/基准**差异，不是生成。

### 3.3 Rust 侧

Rust f1904 页（`/tmp/r208-on/rust.state.jsonl`）：

- 槽 3：`Y=0x28 X=0x78 data05=0x1A`
- 槽 4：`Y=0x38 X=0x78 data05=0x18`
- 槽 5：`Y=0x38 X=0xAC data05=0x58`

与 emu f1904（槽3 `78/5A`、槽4 `28/9C/58`、槽5 `38/AC/18`）对照：槽4/5 是旧占用者的 Y/X/data05（没有生成链写入）；槽3 只是没走 X。Rust 本帧没有生成写入（否则槽4/5 会变成 emu 的 `28/9C`、`38/AC`）。

> 说明：Rust 腿没有逐地址写日志；以上由两侧页值 + `load_enemy` 生成后字段值推断（B）。需要 A 级时，在 `world/room_draw.rs::load_enemy` 入口加 gated 日志重跑（属实现卡，不在本卡写面）。

## 4. C2/C3 判定

| 候选 | 判定 | 证据 |
|---|---|---|
| C2 帧内被 NMI 切开 | **判死** | f1904 的生成链/更新链写在同一 hf 组内连续出现，没有「前段写一半→NMI→后段写另一半」的写序；NMI 前后未出现同一槽的半初始化状态 |
| C3 各槽更新时刻不同 | **部分成立（仅槽3）** | 槽3 两侧都走 `84DD/DE2E/F3BD`，但 X 与 bit6 不同；生成链不适用 |
| C5 生成事件时序不同 | **成立（槽4/5）** | emu 在 f1904 对槽4/5 写完整 `LEB4D` 链；Rust 同帧仍是旧占用者 |

## 5. 修复规格

### 5.1 槽 4/5（C5，主）

- 改哪段：`crates/legacy-core/src/world/room_draw.rs` 的对象段消费/生成触发（`load_enemy` 调用点，约 `:722`/`:828-905`），让「滚动进入新列/新房间对象区」的那一帧就生成，而不是下一帧或更晚。
- 帧内先后：生成必须发生在该帧 `UpdateAllEnemies` 之前（ROM 在 `ScrollDoor/CheckUpdateNameTable` 后的 room 段处理中生成；本帧敌更新随后可见）。
- 改后 f1904 应变成：槽4=`28/9C/58`、槽5=`38/AC/18`，与 emu 全页继续逐字节相等。
- 否证：若生成提前后 f1904 仍差槽4/5，或槽4/5 变成新值但 f1905 起出现新的 X/bit6 差，则触发点不是唯一差异。

### 5.2 槽 3（C3，次）

- 不改 Crawler 移动/门；先另卡钉「f1904 的 FC 写时值」与表命中时序。若 FC 基准修好后槽3 X 自然一致，则本项关闭；否则再查 `enemy_move_one_pixel_left` 的调用条件。
- 否证：FC 对齐后槽3 仍差 X，则 C3 不是唯一原因。

## 6. 给 #222 的更正

#222 的「f1904 只有逐槽更新集合差异」应改为：

> f1904 同时含 **槽4/5 的生成事件差异（C5）** 与 **槽3 的更新相位差异（C3）**；NMI 切开（C2）已判死。

## 7. 边界

- ctwrite 的 `pc` 是写回调时的 PC（写后下一条），不是指令地址；本表按 ROM 语义归类。
- ctwrite `f` 与比较帧的 +14 偏移沿用 #210/#222；本卡三个写点（`EB55/EB5E/EB74`）与页面值逐字节对上。
- Rust 侧无逐写日志，C5 归因 B；Mesen 侧 A。
- 未观测：NMI 入口瞬时 `$1A`（本卡不需要，C2 由写序判死）。
