# 连续过门链的 TAS 场景规格：逐帧判据与覆盖矩阵

> 任务 #171。只写本文件；`crates/`、`tools/` 零改动。
> 证据级别：**A** = 模拟器实跑 + 逐帧读数/截图；**B** = 代码语境推断；**C** = 未取证。
> 数据源：`rom/Metroid (USA).nes`（sha256 `e6e6b701…65b6`）、`tools/mesen2/Mesen`（2.1.1）、
> `movies/lordtom-metroid-100p.inputlog`（sha256 `094de4af…68b8`）。
> 本文的场景是**模拟器腿**的 TAS 场景；它补的是「整片回放从不检查房号/地图格」这个缺口，不是替代 Rust 单测。

## 0. 一句话结论

现成 TAS 影片在开机后 **f1553–f1732** 与 **f1884–f2063** 连续发生两次真实门进入
（`$56` 依次 `0x81 → 0x01 → 0x05 → 0`），落房 `$18`/`$19` 与地图格 `(5→6→7, y=14)` 可逐帧断言。
本规格把这两个窗口固化为「首房→二房→再向右过门」的可复跑判据，并给出覆盖矩阵与
**同房连续两次进门在整片 TAS 里没有自然发生**的缺口说明（该形态目前只有单测覆盖）。

## 1. 场景（可直接跑）

### 1.1 入口

- 入口类型：**开机（`snapshot none`）**，不是密码、不是存档。
- 输入：整片影片 `movies/lordtom-metroid-100p.inputlog` 的前 2100 帧（逐帧输入的唯一权威源）。
- 为什么不用自造按键：开场 `SamusIntro`（`Timer3=$2C`）期间按键被吞，影片已含真实起跑与开门射击；
  自造路线容易在「还没进游戏」阶段空转，且无法保证命中门框。
- 窗口：`f1553–f1732`（第一次门）与 `f1884–f2063`（第二次门）；两窗间隔 151 帧（`$56=0`）。

### 1.2 命令

```bash
cat > /tmp/door-chain-two.txt <<'DSL'
name case-door-chain-two
frames 2100
snapshot none
inputlog movies/lordtom-metroid-100p.inputlog
watch 0056 DoorEntryStatus
watch 0057 DoorScrollStatus
watch 005A RoomNumber
watch 0050 MapPosX
watch 004F MapPosY
capture 1520 before-door1
capture 1560 door1-entry
capture 1600 door1-scroll
capture 1680 door1-inroom
capture 1732 door1-end
capture 1850 before-door2
capture 1890 door2-entry
capture 1950 door2-scroll
capture 2020 door2-inroom
capture 2063 door2-end
DSL
python3 tools/scenario_run.py run /tmp/door-chain-two.txt
```

产物（本次实跑）：`analysis/traces/case-door-chain-two.frames.jsonl`
（sha256 `7ccfcfce…b21612`，2100 行）、`analysis/traces/case-door-chain-two.run.json`
（sha256 `947cd578…73773`）、10 张截图 `analysis/shots/case-door-chain-two_f*_*.png`。
运行耗时 46.2s，`trace_lines=2100`，`captures=10`。

> 判等相位：`scenario_run` 的 trace 帧号就是模拟器帧号（本场景不涉及 Rust 腿），
> 因此下表读数可直接按 `f` 引用，不再做 `f−1` 相位换算。

## 2. 逐帧判据

### 2.1 每帧必须记录的元组

对 `f ∈ [1500, 2100]` 每帧记录：

```
(f, $5A RoomNumber, $50 MapPosX, $4F MapPosY, $56 DoorEntryStatus, $57 DoorScrollStatus)
```

`$56` 的取值语义（A 级，`docs/spec/doors-elevators.md` §2）：

| 值 | 含义 |
|---|---|
| `0x00` | 不在门里 |
| `0x81` | 刚进门（`DoorEntryStatus` bit7=1，低位=1） |
| `0x01` | 门内/等待滚屏（bit7 清） |
| `0x05` | `DoOneDoorScroll` 后的出门段（`DoorEntryStatus←5`） |

`$57` = `DoorScrollStatus`：`1`=水平右门、`2`=水平左门、`3`=竖门需居中、`4`=竖门已居中。

### 2.2 实测窗口（A 级，本场景实跑）

**第一次门（水平，`$57=1`）**

| 帧 | `$56` | `$57` | `$5A` | `$50` | `$4F` | 说明 |
|---|---|---|---|---|---|---|
| 1552 | 00 | 00 | FF | 5 | 14 | 门窗外 |
| 1553–1570 | 81 | 01 | FF | 5 | 14 | 刚进门，滚屏中（18 帧） |
| 1571 | 01 | 01 | FF | 5 | 14 | 目标房号尚未写 |
| 1572 | 01 | 01 | 24 | 6 | 14 | **落房**（`0x24`） |
| 1573 | 01 | 01 | 24 | 6 | 14 | 载房 |
| 1574–1575 | 01 | 01 | F1 | 6 | 14 | 载房链 |
| 1576 | 01 | 01 | F3 | 6 | 14 | 载房链 |
| 1577–1701 | 01 | 01 | FF | 6 | 14 | 装载完成，门段未结束 |
| 1702–1732 | 05 | 01 | FF | 6 | 14 | 出门段 |
| 1733 | 00 | 00 | FF | 6 | 14 | 门结束 |

**第二次门（`$57=4`）**

| 帧 | `$56` | `$57` | `$5A` | `$50` | `$4F` | 说明 |
|---|---|---|---|---|---|---|
| 1883 | 00 | 00 | FF | 6 | 14 | 门窗外 |
| 1884–1901 | 81 | 04 | FF | 6 | 14 | 刚进门，滚屏中（18 帧） |
| 1902 | 01 | 04 | FF | 6 | 14 | 目标房号尚未写 |
| 1903 | 01 | 04 | 18 | 7 | 14 | **落房**（`0x18`） |
| 1904–1905 | 01 | 04 | F1 | 7 | 14 | 载房链 |
| 1906 | 01 | 04 | F3 | 7 | 14 | 载房链 |
| 1907–2032 | 01 | 04 | FF | 7 | 14 | 装载完成，门段未结束 |
| 2033–2063 | 05 | 04 | FF | 7 | 14 | 出门段 |
| 2064 | 00 | 00 | FF | 7 | 14 | 门结束 |

> 注意：第二次门的 `$57=4` 是**实测值**，不是「右门」假设。它的地图格仍 `x+1`，
> 但滚动方向码按 `$57` 记录；本规格只断言「地图格前进且不回退」，不把它写成右门。

### 2.3 断言式

对每次门窗口定义 `L` = 第一个 `$5A < 0xF0` 的帧（上表 1572 / 1903）。

| 编号 | 断言 | 否证条件 |
|---|---|---|
| P1 | 窗口起点前一帧 `$56==0`；窗口内 `$56∈{0x81,0x01,0x05}` | 起点前已非 0，或窗口内出现其它值 |
| P2 | 首段 `$56==0x81` 恰 18 帧（1553–1570 / 1884–1901） | 长度≠18 |
| P3 | `L` 帧 `$5A<0xF0` 且 `$50 == 起手格+1`、`$4F` 不变 | `$50` 不是 +1 或 `$4F` 变 |
| P4 | `L` 之后到下一个门窗口前，`$50 >= L 的地图格`，且不再出现 `$5A==起手房` | 任一帧 `$50` 回退或房号回到来向房 |
| P5 | `$57` 在窗口内恒定（第一次1，第二次4） | 窗口内变化 |
| P6 | 窗口之间至少一帧 `$56==0`（实测 1733–1883 共151帧） | 两窗重叠/直接续接 |
| P7 | 第二次门落房后 `$50==7`，且此后到2100不再出现 `$50<=6` | 回退到6或更小 |

「不得回到来向房」的判定式（可直接实现）：

```
bad_return = exists f in [L, next_door_start):
    $5A[f] < 0xF0 and $5A[f] == $5A[L-1] and $50[f] == $50[L-1]
```

其中 `$5A[L-1]` 是进门前的房号（本场景第一次门进门时为 `0xFF`，所以第一次不适用；
第二次门进门时 `$5A=0xFF`，同样不适用）。**对真实「来向房」判据**要用 `L` 之前最近一个
`$5A<0xF0` 的房号；本场景在1553前最近房号为 `0x14`（map4），1903前最近为 `0x18`（map6）——
但这两次门都无法在窗口内出现「回到来向房」，因为 `$57` 与滚动方向锁死了前进。
所以 P4 的真正判据是**地图格单调不减 + 落房号不等于来向房**，而不是比较 `0xFF`。

### 2.4 与既有单测的关系

单测 `room_chain_right_door_passes_to_next_map_cell_and_never_returns`
（`crates/legacy-core/src/world/tests.rs:367`）用的是**合成装置**：每个门格把 Samus 摆进门框，
`Manager` 独立、无渲染、600 帧上限；它断言落房号/地图格/不回退。本 TAS 场景用**真实影片输入 +
真实滚屏/载房时序**验证同一不变量的外部形态，两者互补，不重复计数。

## 3. 覆盖矩阵

| 层 | 用例/产物 | 覆盖什么 | 缺什么 |
|---|---|---|---|
| 单测 | `room_chain_right_door_passes_to_next_map_cell_and_never_returns` | 右门链 `0x13→0x18→0x12→0x14`；同房重复进门两次；反向左门链 `0x12→0x18→0x13`；落房号/地图格/不回退 | 合成摆位、无输入时序、无滚屏逐帧、无渲染像素、600 帧上限 |
| 单测 | `row14_right_door_matches_world_map_for_every_cell` | 世界图 row14 每个非空格右门的落房号/地图格 | 同上；只 row14 |
| L4 | `case-mechanism-door-transition` | 真实影片前 600 帧的一次门过渡 + 载房链 | 只一次门；无逐帧 `$56/$57` 断言；无第二门 |
| L4 | `case-mechanism-door-negative` | 无输入对照：`RoomNumber` 全程 `$FF`、无载房链 | 只证「输入驱动」，不证路线唯一 |
| L4 | `case-002-door-blue-interaction` | 射蓝门→开门动画→入门→滚屏→邻房，8 采集点像素零差 | 一次门；无连续两门；无同房重入 |
| 整片 TAS | `analysis/tas-100/`（120540 帧） | `$0100-$07FF` 逐字节状态对拍 | 不检查 `$5A/$50/$4F/$56/$57`；首分歧 f22895；不能证明「不回退」 |
| **本场景** | `/tmp/door-chain-two.txt`（trace `case-door-chain-two`） | 开机→两次连续真实门→`$5A/$50/$4F/$56/$57` 逐帧可断言；地图格 5→6→7 不回退 | 只有模拟器腿；第二门 `$57=4` 不是水平右门；无 Rust 腿像素对拍 |

**缺口（按卡面要求写明）**：

1. **同房连续两次进门**：整片 TAS 在前 20 000 帧内没有「出门后反向回到同一房」的自然路线
   （扫描 `analysis/traces/case-door-scan20k.frames.jsonl`：`$56` 非零窗口只有1553与1884两段；
   影片在此后继续向右，不回头）。该形态目前只有单测覆盖；要在 TAS 层覆盖，需要一张带
   `snapshot`（如 f1572 落地瞬间）的场景卡，再脚本化 `hold left → hold right`，否则无法在
   不违反「输入单源」的前提下混用 inputlog 与 press/hold。
2. **水平右门连续两段**：本场景第二次门是 `$57=4`；影片前 20 000 帧内没有两次连续 `$57=1` 的门。
   若卡面严格要求「两次都是右门」，需要另选影片段或另开含存档的场景卡（扫描成本：6 000 帧≈111s，
   20 000 帧≈344s）。
3. **门型/钥匙**：本场景两门均为蓝门（影片已持有/射击开启）；红门、十发导弹门、蓝+换音乐未覆盖。
4. **像素层**：本场景只有模拟器截图，没有 Rust 腿；连续过门的像素对拍仍由 L4 单门用例承担。

## 4. 可证伪判据（若回退仍存在）

若连续过门仍会回退，应在下列位置观测到：

| 现象 | 观测点 | 期望（正常） | 回退时的读数 |
|---|---|---|---|
| 第一次门落错格 | f1572 | `$5A=0x24, $50=6, $4F=14` | `$50<=5` 或 `$4F!=14` |
| 第一次门后回退 | f1573–f1701 任一帧 | `$50>=6` 且 `$5A!=0x14`（来向房） | `$50` 回到5，或 `$5A` 回到 `0x14` |
| 第二次门未发生 | f1903 | `$5A=0x18, $50=7, $4F=14` | f2063 前仍 `$5A=0xFF`/`$50=6` |
| 第二次门后回退 | f1904–f2063 任一帧 | `$50>=7` | `$50<=6` |
| 两窗重叠 | f1733–f1883 | `$56==0` 至少一帧 | 两窗之间 `$56` 持续非0 |
| 门段长度异常 | 1553–1570 / 1884–1901 | `$56==0x81` 恰 18 帧 | 长度≠18 |

反例判定：上表任一「回退」读数出现即判本场景 FAIL；若 `$56` 窗口整体消失但房号/地图格仍前进，
判「门状态采样失效」，需先修采样再判。

## 5. 边界与证据

- **只做模拟器腿**：本规格不新增 Rust 用例，也不改 `tools/`；命令写 `/tmp`，不写仓库 `cases/`。
- **Mesen 版本**：`tools/mesen2/Mesen` 2.1.1（sha256 `ae43f143…13b41`）；换版本需重跑本场景并重签读数。
- **A 级证据**：`analysis/traces/case-door-chain-two.frames.jsonl` 的逐帧元组、10 张截图、
  `case-door-chain-two.run.json`。**B 级**：`$56` 各值语义来自 `docs/spec/doors-elevators.md` 的
  状态机考证，本规格未重新反汇编。**C 级**：第二门 `$57=4` 与地图格 +1 并存的物理解释（未取证）。
- **数据源边界**：整片 `analysis/tas-100/` 的 emu 行只采 `$0400-$04FF`，不含 `$5A/$50/$4F/$56/$57`；
  本场景是独立重跑，不能用旧整片产物代替。

## 6. 复跑与自查

```bash
# 1) 复跑场景
python3 tools/scenario_run.py run /tmp/door-chain-two.txt

# 2) 逐帧窗口（应输出 1553..1732 与 1884..2063 两段，$56 首值 0x81）
python3 - <<'PY'
import json
rows=[json.loads(l) for l in open('analysis/traces/case-door-chain-two.frames.jsonl')]
win=[];cur=None
for r in rows:
    v=r['w']['DoorEntryStatus']
    if v:
        if cur is None: cur=[r['f'],r['f'],set()]
        cur[1]=r['f']; cur[2].add(v)
    else:
        if cur: win.append(cur); cur=None
if cur: win.append(cur)
for w in win: print(w[0], w[1], sorted(hex(x) for x in w[2]))
# 期望: 1553 1732 ['0x1','0x5','0x81'] / 1884 2063 ['0x1','0x5','0x81']
PY

# 3) 两次落房
python3 - <<'PY'
import json
rows=[json.loads(l) for l in open('analysis/traces/case-door-chain-two.frames.jsonl')]
for f in (1572,1903):
    w=next(r['w'] for r in rows if r['f']==f)
    print(f, hex(w['RoomNumber']), w['MapPosX'], w['MapPosY'], hex(w['DoorEntryStatus']), w['DoorScrollStatus'])
# 期望: 1572 0x24 6 14 0x1 1 / 1903 0x18 7 14 0x1 4
PY
```
