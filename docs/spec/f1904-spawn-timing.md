# f1904 槽 4/5 生成事件时序（C5）定位与修复规格

文档状态：**C5 被否证**（2026-11-30）。#223 把 f1904 的 4 B 中槽 4/5 归到「emu 生成、Rust 没生成」，本卡逐跳复核后**推翻该归因**：Rust 与 emu 在 f1904 **同一帧生成了槽 4/5**，Y/X 逐值相同；差异是 `data05` 的 bit6，来自生成之前的两个帧（f1902/f1903）Rust 没有执行世界更新。生成路径本身不是缺陷，**不需要改 `load_enemy` 的触发时序**。

## 0. 结论

1. **C5（生成事件时序不同）不成立。** f1904 的 ctwrite 生成链（`EB2E→EB55→EB5E→EB68→EB74→FB81→FB87→F863→F86F`）在 emu 上写槽 1/4/5；Rust 同帧页面槽 4=`28 9C … 18`、槽 5=`38 AC … 58`，其中**Y/X 与 emu 生成值逐字节相同**（emu 槽4=`28 9C`、槽5=`38 AC`），说明 Rust 也执行了 `LEB4D` 生成，只是 `data05` 不同。
2. **4 B 的差异全部是 `data05` bit6**（`$0435/$0445/$0455`）**加上槽 3 的 X 一步**（`$0431`）。bit6 不是生成初值：emu 在 f1900/1901/1902 的槽4/5 `data05` 依次为 `58/18 → 18/58 → 58/18`，每帧翻转；Rust 的 f1901 也是 `18/58`，但 f1904 仍 `18/58`（生成后保留旧值）。
3. **根因回到 C3（更新时刻）**：Rust 在 f1902/f1903 没有 state 行（载房/滚屏 span），槽4/5 在 f1904 生成后仍保留 f1901 的 bit6，说明这两帧的翻转没有落到槽4/5；但槽0/2 的值在 f1901→f1904 之间确实从 `1A/1E` 变成 `5A/5E`，而中间两帧无观测 ⇒ **“span 帧完全不跑世界更新”只是 B 级、具体翻转帧不可定位**。f1904 生成时 `asl/ror` 只保留旧 bit6，于是把旧值带进新敌。槽3 的 X 差同理：emu 在 f1902（79→78）与 f1904（78→77）各走一步，Rust 两步都没跑。
4. **修复不能改生成触发。** 正确方向是让载房/滚屏窗内的 `UpdateAllEnemies`/`UpdateEnData05Bit6` 与 ROM 同帧推进（或至少把窗内被跳过的更新在窗末按帧补算），不在 `load_enemy` 里补 bit6/X。
5. 本卡同时更正 #223 §0.3/§2.2 的「Rust 仍保留旧占用者」：Rust 已生成，位置相同，只有 bit6/X 差。

## 1. 证据

### 1.1 生成链（emu，A）

`analysis/traces/case-f1904-slots.ctwrite.log`，ctwrite `f=1918`（比较帧 1904，偏移 +14）：

| PC | 写址 | 值 | 槽 | 语义 |
|---|---|---|---|---|
| EB2E | $41F/$44F/$45F | 00 | 1/4/5 | specialAttribs 清 |
| EB55 | $410/$440/$450 | C8/28/38 | 1/4/5 | Y（`(pos&F0)|8`） |
| EB5E | $411/$441/$451 | BC/9C/AC | 1/4/5 | X（`(pos<<4)|C`） |
| EB68 | $414/$444/$454 | 00 | 1/4/5 | isHit 清 |
| EB74 | $415/$445/$455 | 5A/58/18 | 1/4/5 | data05（asl/ror 旧值） |
| FB81 | $415/$445/$455 | 38/B0→58/30→18 | 1/4/5 | 朝向后写 |
| FB87 | $419/$449/$459 | 01 | 1/4/5 | status=Resting |
| F863/F86F | $41D/$44D/$45D | 01/02 | 1/4/5 | prevStatus/health |

对应 ROM：`LoadEnemy 07:EB06`→`GetEnemyData 07:EB0C`→`LEB4D 07:EB4D`（Y/X/status/isHit/hi）→`LEB6E`（`asl data05`）→`InitEnemyFacingDirectionAxisAndDelay 07:FB7B`（ror+delay）→`InitEnemyForceSpeedTowardsSamusDelayAndHealth`（force/health）。

### 1.2 Rust 同帧页面（A）

`/tmp/r208-on/rust.state.jsonl` f1904（`iram` 起点 `$0100`，`$0400` 偏移 `0x300`）：

| 槽 | Y | X | data05 | status | 对照 emu 生成值 |
|---|---|---|---|---|---|
| 3 | 28 | 78 | 1A | 1 | emu 28/77/5A |
| 4 | 28 | 9C | 18 | 1 | emu 28/9C/58 |
| 5 | 38 | AC | 58 | 1 | emu 38/AC/18 |

槽4/5 的 Y/X 与 emu 完全一致 ⇒ `LEB4D` 执行；差仅 bit6。槽3 Y/status 同，X 差 1、bit6 反。

### 1.3 bit6 的逐帧轨迹（A）

emu `analysis/traces/case-f1904-slots.frames.jsonl` 的 `0400-045f`：

| f | 槽4 data05 | 槽5 data05 | 说明 |
|---|---|---|---|
| 1900 | 58 | 18 | |
| 1901 | 18 | 58 | 翻转 |
| 1902 | 58 | 18 | 再次翻转 |
| 1903 | 58 | 18 | 与 1902 同相（不翻转） |
| 1904 | 58 | 18 | 生成后保留 1902 值 |

Rust：f1901 行 18/58；f1902/f1903 **无 state 行**（span 帧）；f1904 生成后 18/58。⇒ Rust 缺一次翻转（哪一帧不可定位，B）。

同一观测限制也适用于槽0/2：Rust f1901 是 `1A/1E`、f1904 是 `5A/5E`，中间无 state 行 ⇒ 翻转发生在 f1902–f1904 的哪一帧**目前不可定位**（B）。这与“span 帧完全不跑世界更新”并不等价；实现卡必须先用逐帧探针钉住 span 帧是否部分/全部执行 `UpdateAllEnemies`，再决定补算范围。

### 1.4 为什么生成时没“重新算”bit6

ROM `LEB6E` 是 `asl Ens.0.data05,x` 后 `ror`：`data05_new = (data05_old & 0x7E) | (L977B[type].bit7 << 7)`（`asl` 后 bit0=0，`ror` 不回填旧 bit0）（推导见 `prg7_engine.asm:8950-8955`、`:12257-12265`，`LoadTableAt977B :80B0` 的 `asl` 把表 bit7 送进 carry）。旧 bit6 被保留，新表只决定 bit7。因此**生成不能修正旧 bit6**；如果之前两帧没翻转，生成后仍是错值。

### 1.5 槽3 的 X

emu 槽3 X 的两次步进：比较帧1902（ctwrite f=1916：`79→78`）与比较帧1904（ctwrite f=1918：`78→77`）；ctwrite 没有 f=1917 的写。Rust f1901 X=78，f1904 X=78（缺 1902/1904 两步中的第一步）。与 bit6 同因：窗内移动步没跑。

## 2. 正确集合表（f1904 应被更新的槽）

| 槽 | emu f1904 是否更新 | 证据 | Rust f1904 | 结论 |
|---|---|---|---|---|
| 0 | 否 | f1903/1904 都是 5A；f1905 才写 1A | f1904=5A（与 emu 同值，无差）；首差 f1905（emu 1A/Rust 5A） | Rust 落后一帧（翻转帧不可定位，B） |
| 1 | 是（生成） | EB55/5E/74 | 是 | Y/X 一致，bit6 1/1 |
| 2 | 否 | f1903/1904 都是 5E；f1905 才写 1E | f1904=5E（与 emu 同值，无差）；首差 f1905（emu 1E/Rust 5E） | Rust 落后一帧（翻转帧不可定位，B） |
| 3 | 是（更新） | 84DD/DE2E/F3BD | 否（保留 f1901） | C3 |
| 4 | 是（生成） | EB55/5E/74 | 是（旧 bit6） | C3 |
| 5 | 是（生成） | EB55/5E/74 | 是（旧 bit6） | C3 |

## 3. 修复规格

### 3.1 禁止项

- **禁止改 `load_enemy` 的触发时序**（不得把生成提前/延后，也不得在 `load_enemy` 里补 `data05` bit6/X）。
- 禁止按帧号/房号特判。
- 禁止在载房加 `destroy_enemies`（#217 已判 M3 是继承差）。

### 3.2 正确方向（C3，另开实现卡）

让载房/滚屏 span 窗内的敌人更新与 ROM 同帧发生。当前 Rust 在 `iter_span` 帧只递减计数、不执行主循环体（`frame/engine.rs:239-247`），而 ROM 的 `UpdateAllEnemies` 在窗内仍运行（emu f1902/03 的 bit6 翻转是 A 级）。

实现卡建议：
1. 在 `iter_span` 帧内仍推进 `UpdateAllEnemies` 的“必做子集”（至少 `UpdateEnData05Bit6` 与移动步），或把被跳过的帧记入补算队列，在 span 结束时按帧重放；
2. 帧内顺序：`LoadEnemy` 生成前先补算 f1902/03 的更新，生成后 `data05` 自然继承正确 bit6；
3. 改后预测：f1904 4 B 全消（槽3 X=77、bit6 5A；槽4 bit6=1；槽5 bit6=0），f1905 起 X/bit6 继续一致；首分歧后移到下一个独立事件。

### 3.3 否证判据

- 若只改生成触发，f1904 槽4/5 的 bit6 仍错 ⇒ C5 确实不成立（本卡已实测）。
- 若补算 f1902/03 更新后 f1904 仍差槽4/5 bit6 ⇒ 补算的帧序或 bit6 公式另有错。
- 若 f1904 变好但 f1905 新出差 ⇒ 补算范围过大（把不该跑的帧也跑了）。

## 4. 与 #223/#222 的关系

- #223 §0.3/§2.2 的「Rust 仍保留旧占用者」**更正**为「Rust 同帧生成，位置相同，bit6/X 来自前两帧未更新」。
- #222 的 4 B 仍按槽拆：`$0431`=槽3 X/bit6、`$0435`=槽3 bit6、`$0445`=槽4 bit6、`$0455`=槽5 bit6；但**统一根因是 C3（窗内更新缺失）**，不是 C5。
- #217 的「M3 是继承差」不冲突：本卡不新增 destroy，只要求窗内更新不被跳过。

## 5. 边界

- 生成链 ctwrite 是 A；Rust Y/X 页面是 A；Rust“同帧生成”由 Y/X 与 status 推得（A 形态，无 Rust 逐写日志）。
- “窗内更新应同帧跑”的 ROM 证据是 emu f1900-02 的 bit6 翻转（A）；具体应跑哪些子步（全部 vs 子集）是 B，需实现卡用 NMI/cycle 探针钉。
- 本卡只写本文件；`crates/`、`tools/` 零改动。

## 6. 复跑

```bash
# emu 逐槽写（96 地址）
python3 tools/scenario_run.py run /tmp/probe223.txt
# 页面逐帧
python3 - <<'PY'
import json
for l in open('analysis/traces/case-f1904-slots.frames.jsonl'):
    r=json.loads(l)
    if r['f'] in (1900,1901,1902,1904):
        e=bytes.fromhex(r['w']['0400-045f'])
        print(r['f'], e[0x40:0x42].hex(), e[0x50:0x52].hex())
PY
```
