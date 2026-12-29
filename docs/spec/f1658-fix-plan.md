# f1658 `$0426` 定界与修复规格（#170 后暴露）

> 状态：规格（不改代码）。基线 HEAD `66772849`（含 #170 `163019a0`）。
> 结论先行：`$0426` 是 **Ens.2.data06（三名同址：movementInstrIndex / speedSubPixelY / chunkyExplosionTimer）**。
> emu 在 f1658 由 Resting 初始化 `07:F3C9` 写 0；Rust 的 `enemy_resting` 把这次清零**写错到 `$0407`**，
> 于是旧值 `0x11` 一直留着。修复=把 `framework.rs:721` 的 `set_speed_subpixel_x(0)` 换成 `set_data06(0)`。

---

## 0. 一句话结论

| 项 | 结论 | 级别 |
|---|---|---|
| 首分歧 | f1658 `$0426`（offset 38）emu `0x00` / rust `0x11`，1 B | A（实跑） |
| 字段 | `$0400 + 2*16 + 6` = Ens.2 的 **data06**；不是 data0D/animFrame | A（布局 + 取值） |
| emu 清零点 | `07:F3C9`（`UpdateEnemy_Resting` 内 `sta Ens.0.movementInstrIndex,x`），触发条件 data05 bit6=0 | A（replay emu frames：f1657=0x11、f1658=0；ctwrite 佐证 pc=F3CC 为写后 PC、val=00） |
| Rust 缺失点 | `crates/legacy-core/src/enemy/framework.rs:721` 调 `set_speed_subpixel_x(0)`（写 `$0407`），而注释写的是 movementInstrIndex | A（源码） |
| `0x11` 来源 | 不是 spawn 写入，也不是本帧初始化；是同一槽 2 在 f1287–f1353 由 movement 串推进到的旧索引，Resting 未清而残留 | A（emu 逐帧 + Rust 同值） |
| 修复 | 一行：`set_data06(0)`，删掉错误的 `$0407` 清零 | 本文规格 |
| 预测 | 修后 f1658–f1860 全等，首分歧后移到 **f1861 `$0401`（8 B，整页敌人相位差）** | A（HEAD+patch 临时 worktree 实跑） |

---

## 1. 复现（干净 HEAD）

```bash
python3 tools/tas_replay_diff.py replay \
  --inputlog movies/lordtom-metroid-100p.inputlog \
  --frames 2200 --out /tmp/r172 --allow-rust-missing
```

输出（原样）：

```
[tas] 分歧帧 541/2200（比较 2170 帧）；首分歧 {'frame': 1658, 'field': '$0426', 'offset': 38, 'emu': 0, 'rust': 17, 'diff_bytes': 1}
```

f1657 两侧相等；f1658 起每帧都带这 1 B；`analysis/traces` 侧另有 `$0406`（Ens.0）等后续差，但首分歧是 `$0426`。

两侧原始字节（`$0400-$042F`，f1657/f1658/f1659）：

```
emu  f1657  58AC0000005801000001020402010080 98A20000001C00000000020200010000 D89C0000005611000701000202010000
rust f1657  58AC0000005801000001020402010080 98A20000001C00000000020200010000 D89C0000005611000701000202010000
emu  f1658  58AC0000005801000001020402010080 98A20000001C00000000020200010000 D89C0000001E00000000000202010000
rust f1658  58AC0000005801000001020402010080 98A20000001C00000000020200010000 D89C0000001E11000000000202010000
emu  f1659  58AC0000005801000001020402010080 98A20000001C00000000020200010000 D89C0000005E00000000000202010000
rust f1659  58AC0000005801000001020402010080 98A20000001C00000000020200010000 D89C0000005E11000000000202010000
```

每行 48 B = 槽 0/1/2 各 16 B；差异只在槽 2 的 data06（0x11 未清）。

槽 2（`$0420-$042F`）逐字段：`Y=d8 X=9c speedY=00 speedX=00 isHit=00 data05=1e data06=00/11 speedSubPixelX=00 movementIndex=00 delay=00 data0A=02 health=02 prevStatus=01 data0D=00 weaponAction=00 specialAttribs=00`。

---

## 2. `$0426` 的语义与邻域

### 2.1 槽布局（A）

`Ens` 每槽 16 B，槽 k 基址 `$0400 + 16k`；槽内偏移（`refs/m1disasm/SRC/constants_ram.asm:86-121`；
Rust `crates/legacy-core/src/memmap/object_slot_face.rs:99-126`）：

| off | 字段 | 说明 |
|---:|---|---|
| 0 | Y | 坐标 |
| 1 | X | 坐标 |
| 2 | speedY | 有符号 |
| 3 | speedX | 有符号 |
| 4 | isHit | bit5=武器命中 |
| 5 | data05 | bit6=30FPS 帧翻转；bit5=休止标记；bit7=朝向轴；bit0/bit2=朝向 |
| **6** | **data06** | **本卡目标**：三名同址（见 2.2） |
| 7 | speedSubPixelX | 子像素 X |
| 8 | movementIndex | 运动指令串选择索引 |
| 9 | delay | 休止倒计时 |
| 10 | data0A | 派生/中间量 |
| 11 | health | 敌人血量 |
| 12 | prevStatus | 上一状态 |
| 13 | data0D | 掉落/特殊 |
| 14 | weaponAction | 武器反应 |
| 15 | specialAttribs | 调色板/优先级 |

`$0426` = 槽 2 + 偏移 6 ⇒ **Ens.2.data06**。

### 2.2 一字节三名（A，符号同址）

`refs/m1disasm/out/M1_NES_NTSC.sym:11118-11120` 三个标号同址 `$0406`：

- `chunkyExplosionTimer` — 爆散碎片计时（status=3 绘制面使用，见 #151/#152）；
- `movementInstrIndex` — movement 指令串下标（status=1/2 运动面使用）；
- `speedSubPixelY` — 加速度模型的 Y 子像素（加速类敌人使用）。

同一物理字节按 **当前 status/敌人类型** 解释；本帧槽 2 为 status=1/2 的 Crawler，因此是 **movementInstrIndex 语义**。

### 2.3 槽 2 身份（A，probe 采集）

`analysis/traces/case-f1658b_f01658_t1658.ram.hex`（`$6AF4` 起 EnsExtra）：

```
EnsExtra.2: status=1 animFrame=0x39 jump=00 type=5(area0 Crawler) data1F=00
ens.2     : d8 9c 00 00 00 1e 00 00 00 00 02 02 01 00 00 00
```

f1658 同帧 status 从 1 变 2（激活）；data05 bit6 从 1 变 0（30FPS 翻转），正是 Resting 初始化的执行帧。

---

## 3. emu 侧：0x11 从哪来、何时被清

### 3.1 全帧扫描：槽 2 的 `$0426` 变化只有 9 次（A）

对 `emu-traces/tas-lordtom-metroid-100p-2200.frames.jsonl` 逐帧读 `ens[0x26]`：

| 帧 | 旧→新 | 同帧 data05 | 解释 |
|---:|---|---|---|
| 1287 | 0→2 | 0x1B | movement 串推进（+2/步） |
| 1289 | 2→4 | 0x1B | 同上 |
| 1291 | 4→6 | 0x1B | 同上 |
| 1293 | 6→8 | 0x1B | 同上 |
| 1295 | 8→10 | 0x1B | 同上 |
| 1297 | 10→12 | 0x1A | 同上 |
| 1351 | 12→15 | 0x1E | 同上 |
| 1353 | 15→17 | 0x1E | 同上 |
| **1658** | **17→0** | 0x1E | **Resting 初始化清零** |

⇒ `0x11` 是 movement 串在下半段推进出的旧索引，**没有 spawn/装载清零**；它在 status=2 的整段都保留。

### 3.2 写点探针（A）

`/tmp/probe172b.txt`：frames 1700、同 inputlog、`ctwrite 0426`、`ctwindow 1500 1660`、capture 1655–1660。探针日志只落一笔写。
产物 `analysis/traces/case-f1658b.ctwrite.log` 只有一行：

```
[ctwrite] f=1672 addr=426 val=00 pc=F3CC
```

ctwrite 的 `f=1672` 与比较帧 1658 相差 +14，来源是脚本用了两个计数器（`tools/scenario_capture.lua`）：`ctwindow` 过滤与 watch/比较帧用场景局部 `frame`（`:483`），而日志里的 `f` 取 `emu.getState().frameCount`（`:488`）；本探针中过滤计数=1658、日志计数=1672，差 14（两个起点不同：场景 `frame` 与模拟器复位起计）。因此 `ctwindow 1500 1660` 命中的是场景帧 1658，日志记成模拟器帧 1672；本卡只用这一差值把日志帧换算回比较帧。**本卡的时刻判据统一用 replay 侧 emu frames**——`w.ens[0x26]` 在 f1657=0x11、f1658=0x00；ctwrite 只取 `addr/val/pc` 作写点佐证。`pc=F3CC` 是写指令执行后的 PC：`sta $0406,x` 的机器码 `9D 06 04` 在 `07:F3C9`，三字节指令之后 PC=0x07:F3CC。

### 3.3 对应 ROM 指令

```
UpdateEnemy_Resting: ; 07:F3BE
    lda Ens.0.data05,x
    asl
    bmi @endIf_A            ; bit6=1 ⇒ 跳过全部初始化（30FPS 半速帧）
        lda #$00
        sta EnsExtra.0.jumpDsplcmnt,x
        sta Ens.0.movementInstrIndex,x   ; <-- 07:F3C9，写 $0406（ctwrite pc=F3CC 为写后 PC）
        sta Ens.0.data0A,x
        ...
```

`sta Ens.0.movementInstrIndex,x` 的机器码在 ROM `07:F3C9` 处为 `9D 06 04`（abs,X）；紧随其后的 `07:F3CC` 是 `9D 0A 04`（写 `$040A`）。ctwrite 记录的是写后 PC，故显示 F3CC。

---

## 4. Rust 侧：为什么是 0x11

### 4.1 缺失点（A）

```rust
// crates/legacy-core/src/enemy/framework.rs:716
pub(crate) fn enemy_resting(mem: &mut Manager, x: u8) {
    let d = mem.enemy(slot_of(x)).data05();
    if d & 0x40 == 0 {
        mem.write_wram(0x6AF4 + x as u16 + 13, 0);          // jumpDsplcmnt←0
        mem.enemy(slot_of(x)).set_speed_subpixel_x(0);      // ← :721 错：写 $0407
        // 注释写的是「movementInstrIndex←0」，实际没有写 $0406
        ...
```

- `set_speed_subpixel_x` 对应字段 `state.rs:29 SPEED_SUBPIXEL_X = 7` ⇒ 写 `$0407`；ROM 这里不写 `$0407`。
- `$0406` 在整个 `enemy_resting` 内无任何写点 ⇒ 旧值 `0x11` 保留。
- `framework.rs:94` 的唯一 `set_data06(0)` 在**激活初始化**且仅 `enemy_facing[type] & 0x40 != 0`（加速类）时执行；Crawler（type5）在 Brinstar 的 facing 位为 0 ⇒ 不走这一支。这正是 #170 findings 里已提到的分支。

### 4.2 0x11 不是 Rust 自己造的

Rust 侧同帧值（`rust.state.jsonl`，iram 偏移 `$0400-$0100=0x300`）：

```
f1353 slot2.data06=17  data05=0x1E
f1657 slot2.data06=17  data05=0x56
f1658 slot2.data06=17  data05=0x1E   ← emu 已清 0
```

f1287–f1353 的推进与 emu 抽样点一致（说明 movement 串本身没错），错的只是 Resting 不清。

### 4.3 为什么能确定 Rust 走到了 `enemy_resting`

Rust 状态转储不含 `$6AF4`（EnsExtra），无法直接读 status。但**只改这一行的临时 worktree 实验**使 f1658 从差 1 B 变为相等（见 §6），反证该函数在 f1658 被执行且执行了清零分支 ⇒ 归因成立（实验级 A）。

---

## 5. 修复规格（最小变更）

### 5.1 代码改动（一行对一行）

```rust
// crates/legacy-core/src/enemy/framework.rs:721
-        mem.enemy(slot_of(x)).set_speed_subpixel_x(0); // movementInstrIndex←0
+        mem.enemy(slot_of(x)).set_data06(0); // movementInstrIndex←0（asm 07:F3C9 `sta $0406,x`；ctwrite pc=F3CC 为写后 PC）
```

只此一处。`enemy_resting` 其余件序（jumpDsplcmnt、data0A、ForceSpeed、Threshold、InitEnRestingAnimIndex、UpdateEnData1F、TryBecomingActive）不动。

### 5.2 新增单测（建议随实现卡落）

1. `resting_clears_movement_instr_index_not_subpixel_x`
   - 置 `status=Resting`、`data05=0x00`（bit6=0）、`data06=0x11`、`speed_subpixel_x=0x2A`；
   - 调 `enemy_resting`；
   - 断言 `data06==0` 且 `speed_subpixel_x==0x2A`（防止再写错字段）。
2. `resting_bit6_set_clears_neither`
   - 同上但 `data05=0x40`；
   - 断言 `data06==0x11`、`speed_subpixel_x==0x2A`。

### 5.3 与既有修复的先后

| 卡 | 关系 |
|---|---|
| #170（`$0410` 4B） | 必须先落。它改的是载房周期账，本卡在 `66772849`（含 #170）上复现首分歧才轮到 f1658。 |
| #151/#152（`$0406` 爆散计时） | 同字节但不同 status 语义：chunky 只在 status=3 绘制面自增；本卡只在 status=1 `enemy_resting` 清 movementInstrIndex。两者不冲突，**不得**把本卡的清零挪到绘制面或反过来。 |
| #164/#166/#167 | 载房/尾游标族，与本卡无交集。 |
| #169 C1/C2 | 本卡修完后首分歧落到 f1861 的「整页敌人相位差」，与 #169 在 f22895 观察到的 C1 同族（整页 data05 bit6 同时错相），但**不是同一个帧**；本卡不修它，只登记为下一候选。 |

### 5.4 禁忌

- 不改判等阈值、`LOAD_BASE_CYCLES`、`FRAME_CYCLES`、`iter_bogged.max(1)`；
- 不按帧号/房间号/敌人类型特判；
- 不把 `$0407` 的清零「顺手保留」——ROM 此处不写 `$0407`，保留会掩盖另一个字段差；
- 不在 spawn/装载路径加 `$0406` 清零（ROM 不清，残值语义是原版行为，见 #151 §5）；
- 不修改 `$/6AF4` jumpDsplcmnt 或 data0A 的既有写入。

---

## 6. 可证伪预测（已在临时 worktree 实测）

在 HEAD `66772849` 的独立 worktree `/tmp/r172wt` 上只改 §5.1 一行，然后：

```bash
CARGO_TARGET_DIR=/home/peng/workspace/metroid-decomp/target python3 tools/tas_replay_diff.py replay \
  --inputlog movies/lordtom-metroid-100p.inputlog --frames 2200 \
  --out /tmp/r172p --allow-rust-missing
```

结果：

```
首分歧 {'frame': 1861, 'field': '$0401', 'offset': 1, 'emu': 110, 'rust': 109, 'diff_bytes': 8}
比较帧 2170，f<1861 无任何差异
```

f1861 的 8 B：

```
$0401 (Ens.0.X)      emu 0x6E / rust 0x6D
$0405 (Ens.0.data05) emu 0x1A / rust 0x5A
$0421 (Ens.1.X)      emu 0x65 / rust 0x66
$0425 (Ens.1.data05) emu 0x1E / rust 0x5E
$0431 (Ens.2.X)      emu 0x97 / rust 0x96
$0435 (Ens.2.data05) emu 0x5A / rust 0x1A
$0445 (Ens.3.data05) emu 0x18 / rust 0x58
$0455 (Ens.4.data05) emu 0x58 / rust 0x18
```

特征：多个槽的 X 与 data05 bit6 **同时**错一帧相位（0x?A vs 0x?A±0x40），不是单槽字段错 ⇒ 整页敌人更新少/多一拍，属独立旧缺口。

预测判据：
- **成立**：修后 f1658 两侧相等；f1659–f1860 无 `$0406`/`$0426` 差；首分歧恰为 f1861 且差 8 B。
- **否证**：f1658 仍差 ⇒ 清零分支未命中（status 不是 1 或 bit6 仍置位）；f1659 起仍出现 `$0426` ⇒ 还有第二写点；首分歧早于 f1658 ⇒ 改动引入回归；出现 `$0407` 新差 ⇒ 删 `set_speed_subpixel_x(0)` 破坏了别的路径。

---

## 7. 下一候选（不在本卡修）

f1861 `$0401` 8 B 是修完本卡后的新首分歧，机制候选（C 级）：**整页敌人更新相位差**，即某一拍 emu 与 Rust 对 `UpdateAllEnemies` 的执行/跳帧不同步，导致各槽 X 与 data05 bit6 同步错相。与 #169 的 C1（f22895 整页停一拍）同族但不同帧；升 A 需要：对 f1855–f1865 抓 `$2D`/NMI 计数、`UpdateAllEnemies` 入口 cputrace，以及 Rust 侧 tick 是否 `iter_bogged` 的逐帧记录。建议另开卡。

---

## 8. 边界

- 本文只做定界与规格：**未改仓库代码**；§6 的补丁只存在于 `/tmp/r172wt` 临时 worktree，用于验证预测。
- emu 侧 EnsExtra 只在 6 个 capture 帧可读；status=1→2 的精确边界是 A（f1658 采集），其余帧的 status 未逐帧采。
- Rust 状态转储不含 EnsExtra，status 由「只改一行的实验使 f1658 归零」反证（实验级 A）；未直接把 status 打进 dump。
- `0x11` 的 movement 串推进细节（f1287–f1353 九次变化）只证明**值的历史**，不证明每一步的指令内容；后者属 movement 引擎规格，不在本卡范围。

---

## 9. 证据清单

| # | 证据 | 级别 |
|---|---|---|
| 1 | 复现命令与首分歧 JSON（f1658 `$0426` 0/17） | A |
| 2 | `$0400-$042F` 两侧 f1657–f1659 原始字节 | A |
| 3 | `case-f1658b.ctwrite.log`：唯一一笔写 `addr=426 val=00 pc=F3CC`（帧号口径+14，时刻以 replay frames 为准） | A |
| 4 | emu `$0426` 九次变化表（1287…1353…1658） | A |
| 5 | ROM `07:F3BE`/`07:F3C9` 反汇编与机器码 `9D 06 04`（`F3CC` 为下一条 `9D 0A 04`） | A |
| 6 | Rust `framework.rs:716-733`（`:721` 写 `$0407`）与 `state.rs:29` 字段号 | A |
| 7 | Rust `framework.rs:94` 仅加速类清 `$0406`；Crawler facing bit6=0 | A |
| 8 | 临时 worktree 一行补丁后首分歧 f1861 `$0401` 8 B、f<1861 无差 | A（实验） |
| 9 | `case-f1658b_f01658_t1658.ram.hex`：EnsExtra.2 status/type/animFrame | A |
