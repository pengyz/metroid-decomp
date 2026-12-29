# f1574/f1575 `$0406` 首分歧定界：DrawEnemy 的爆散计时自增 + 槽复用不清零

> 卡 #148（tsk_01M8E0RE3PSKT669R10F81）。只写本文件，`crates/` 零改动。
> 复跑基座：HEAD `11a9609a`（含 #143 `8ca720e5`）。本文**更正**我在 thread seq2 的两条说法：
> ①「`$0406` 只能来自 movementInstrIndex 的 `FD` 控制字节」——否证，见 §3；
> ②「5 B 实际 1 B，需相位对齐」——否证，两侧状态本来就同帧，5 B 是 emu 采样缺帧伪差，见 §1/§2。

## 0 结论

**卡面报的 f1575 5 B 里没有 4 B 是「另一侧多走一次更新」造成的，只有 `$0406` 这个字节是真的；它在干净 HEAD 上的首分歧帧是 f1574（1 B，emu `$01` / rust `$00`），不是 f1575。**

- `$0406` = `Ens.0.data06`，asm 在这一个字节上叠了三个名字：`chunkyExplosionTimer` / `movementInstrIndex` / `speedSubPixelY`（`refs/m1disasm/out/M1_NES_NTSC.sym:11118-11120`）。本次分歧走的是**第一个**名字。
- emu 侧 `0→1` 的写点是 **`DrawEnemy` 的爆散分支**：帧数据的 place 指针等于 `EnPlace1` 时执行 `inc Ens.0.chunkyExplosionTimer,x`（`refs/m1disasm/SRC/prg7_engine.asm:6141`，CPU `$DDEA` = `FE 06 04`）。这不是移动引擎、也不是加速径。
- 写发生在一个**正在退场的占用者**身上（type `$00`、status `$01`、animFrame `$37`、`data05=$5A`）；同帧内新 Crawler（type `$05`）复用 slot0，**spawn 不清 `$0406`**，残值 `1` 被新占用者继承（§4 的逐帧表）。
- Rust 侧 `draw_at`（`crates/legacy-core/src/render/enemy_sprite.rs:47-160`）**没有** place==`EnPlace1` 分支，`inc` 这个副作用整体缺失；Rust 的 spawn 同样不清 `$0406`，所以 Rust 停在 `0`（§5）。

## 1 复现锚（干净 HEAD，实测）

```bash
cd /home/peng/workspace/metroid-decomp
git rev-parse HEAD          # 11a9609a80d19d2a6d6c576905f64fd0beea8839
git log --oneline -1 8ca720e5  # 8ca720e5 feat(core): #143 f1551 掉落门链修复…
python3 tools/tas_replay_diff.py replay \
  --inputlog movies/lordtom-metroid-100p.inputlog --frames 4000 \
  --range 0400-04FF --out /tmp/r148m --allow-rust-missing
# [tas] 报告: /tmp/r148m/report.json / /tmp/r148m/report.md
# [tas] 分歧帧 2421/4000（比较 3967 帧）；
#   首分歧 {'frame': 1574, 'field': '$0406', 'offset': 6, 'emu': 1, 'rust': 0, 'diff_bytes': 1}
```

- 不加 `--allow-rust-missing` 会 fail-loud：`rust 腿 33/4000 帧未 tick`，缺帧表含 **1572、1573**（`report.json` 的 `coverage.rust_missing`）。这两帧正是卡面 5 B 读数的来源帧之一。
- 覆盖：`emu_frames=4000`、`rust_frames=3967`、`compared=3967`；f≤1573 的**所有可比帧全等**（1546 帧，无一条 unequal），f>1574 **无一帧相等**（`$0406` 的值一旦置 1 就不再回 0）。
- 交叉验证（承宇/对影独立跑）：`8ca720e5` 上同样得到 **f1574 `$0406` 1 B**；他们另两跑的首分歧右移到 f1575 5 B，成因是 **emu 腿 jsonl 只有 3962 行（4000 帧缺 38 帧）**（f1572–1574 缺采样，比较器按交集静默跳过；我本跑的 `emu_frames=4000`，所以 5 B 不复现）。⇒ 卡面的 f1575/5 B 是采样缺帧伪差，稳健口径是「≥f1574 的 `$0406` 1 B」。

## 2 「更新相位差 1」的来源：输入标签错位，不是多/少一次更新

裁定要求给证据，不猜。用 `/tmp/r148m/report.json` 的逐帧表直接统计（同一份报告，无额外采集）：

| 对齐方式 | 状态面 `sha256` 相等 | 输入面 `joy` 相等 |
|---|---|---|
| 同帧 `emu[f]` vs `rust[f]` | **1546 / 3967**（全部 ≤1573，>1574 为 0） | 3801 / 3967 |
| `emu[f]` vs `rust[f-1]` | 683 / 3953 | **3951 / 3953** |
| `emu[f]` vs `rust[f+1]` | 683 / 3953 | 3695 / 3953 |

- **状态面没有相位差**：同帧相等恰好覆盖到 f1573 的全部可比帧，偏移 ±1 只剩 683 帧偶然相等。⇒ 不存在「emu 比 rust 多走一个更新」；f1574 两侧是**同一个更新号**，只是这一个字节不同。
- **输入面确有 1 帧错位**：`emu` 在帧 f 记下的按键等于 rust 在 f−1 应用的按键（3951/3953 = 99.95%）。这是 `$0014` 的**标签相位**（注入/采样相位，见 `docs/findings/tas-injection-phase.md`），与状态推进次数无关；本卡不把它当作首分歧。
- f1575/5 B 的另外 4 个字节（`$0410/$0415/$0445/$0455`）在相位对齐后消失，真正原因是 emu 腿那三帧**没有采样**（缺帧表 1572/1573 已列出；emu 缺帧时比较器取交集），不是 rust 状态不同。

## 3 `$0406` 的语义：一字节三名，本次是 chunkyExplosionTimer

`EnsExtra` 结构（`refs/m1disasm/SRC/constants_ram.asm:124-146`）与 `Ens`（同文件 `:85-121`）逐字段对齐：

```
status0 radiusY1 radiusX2 animFrame3 animDelay4 resetAnimIndex5 animIndex6
hi7 subPixelY8 subPixelX9 accelY10 accelX11 spare1C12 jumpDsplcmnt13 type14 data1F15
```

`$0406` 是 `Ens.0` 的第 6 字节 = `data06`；三个符号同址（`M1_NES_NTSC.sym:11118-11120`）：

- `chunkyExplosionTimer`：爆散动画计时（`DrawEnemy` 里自增，`>= $19` 结束）；
- `movementInstrIndex`：移动指令串下标（`EnemyGetDeltaY` 一族写）；
- `speedSubPixelY`：加速径的亚像素 Y 余量。

**否证「movementInstrIndex 径」**（更正 seq2 的假设）：

- 槽0 在分歧帧 `jumpDsplcmnt=$20` 一直没被清（`Refs`：§4 表 last 列 `$20`）；movement 串的 `$FD` 控制字节分支会**同时**清 `jumpDsplcmnt`（`areas_common.asm:683` 附近 `inc movementInstrIndex` + 清 jump）。
- 槽0 的 `speedY=speedX=0`、`accelY=accelX=0`（`$0402/$0403`、`$040A/$040B` 全零），排除加速径写 `speedSubPixelY`。
- 唯一被实测抓到的写是一条 `inc $0406,x`（§4），其 PC 在 `DrawEnemy` 的爆散分支，不在 `EnemyGetDeltaY`。

### 3.1 读点：同名同址在读者侧也成立

`$0406` 不只有写点，三条读径各自把这个字节当不同的计量用（全部 `prg7_engine.asm` / `areas_common.asm` 原文）：

| 读点 | 指令 | 用途 |
|---|---|---|
| `prg7_engine.asm:6142` | `lda Ens.0.chunkyExplosionTimer,x` 后 `cmp #$19` | DrawEnemy 判爆散是否结束（`>=25` 帧） |
| `prg7_engine.asm:6422` | `adc Ens.0.speedSubPixelY,y` | `ExplodeYDisplace`：把该字节当**每帧 Y 位移增量**，注释「Initial=#$01」 |
| `prg7_engine.asm:6463` | `lda Ens.0.speedSubPixelY,y` 后 `asl` | `ExplodeXDisplace`：每帧 X 位移 2 px |
| `areas_common.asm:598/722/731` | `ldy Ens.0.movementInstrIndex,x` | 移动指令串取指（`:640` 注释说明用 `velocityString[index]`） |

⇒ 「一字节三名」不是写侧巧合：`chunkyExplosionTimer` 的残值会被爆散位移当初始计数读，`movementInstrIndex` 也有独立读者。

### 3.2 写入帧分布（4000 帧全量，A 级）

`analysis/traces/probe148all.ctwrite.log`：`ctwindow` 放开到 1–4000，`ctdiag` 记 **`write 406=7`**，7 笔全部实录（未触 12 笔上限）：

```bash
# /tmp/probe148all.txt: frames 4000 / inputlog / sample_point spin-exit / ctwrite 0406 / ctwindow 1 4000
python3 tools/scenario_run.py run /tmp/probe148all.txt --timeout 900
# DONE: {"frames":4000,"trace_lines":3961,...,"wall":78.1s}
```

| 日志帧 `f` | 判等帧（`f−15`） | 值 | `pc` | 写点 | 含义 |
|---|---|---|---|---|---|
| 1451 | 1436 | `00` | `F3CC` | `07:F3BE` Resting 壳内 `sta movementInstrIndex`（`prg7_engine.asm:10755`） | data05 bit6 清 ⇒ 归零 |
| 1564 | 1549 | `00` | `F634` | `07:F611` ExplodeEnemy 尾 `sta chunkyExplosionTimer`（`:11226`） | 死亡初始化 = 0 |
| 1588 | 1573 | `00→01` | `DDED` | `07:DDEA` `inc $0406,x`（`:6141`） | **本卡分歧源**（RMW 的 dummy+真写两笔） |
| 1675 | 1660 | `01→02` | `DDED` | 同上 | 第二次自增 |
| 1676 | 1661 | `00` | `F3CC` | Resting 归零 | 该敌转 Active 前清 movementInstrIndex |

- 分布结论：本 4000 帧内只有 **3 类写点**（Resting 清 0、死亡清 0、DrawEnemy 自增），自增只在 f1588/f1675 各一次；因此 f1574 的 `1` 不是每帧累加，而是「一次自增 + 跨 spawn 保留」。
- 「判等帧 = `f−15`」的换算在本 run 只对 f1588 这一笔做过直接截面核对（日志 `f=1588` 的写落在截面 f1573）；其余行按同 run 固定偏移线性换算，**B 级**。写点/值/PC 三列是日志原文，A 级。

### 3.3 与 `$040D` 的关系：不共链

- `$040D` = `Ens.0.data0D`，写点集合与 `$0406` **零交集**：`prg7_engine.asm:5976`（敌转 Pickup，置 `$60*4` 计时）、`:10861/:10874`（Frozen 计时与查表重置）、`:10960`（Hurt 结束重置）、`:11345/:11352`（`EnemyForceSpeedTowardsSamusDelayTbl` 追速延迟）、`:11712`（激活时按同一表初始化）。
- F2CA/DD 门链（`07:DD0D` 起 `Lx135` 的拾取生成流程）不写 `$0406`；DrawEnemy 的 `$DDEA` 与它只是同页相邻代码，执行链不同（一个在 `UpdateEnemy` 的状态机里，一个在 `DrawEnemy` 的绘制尾）。
- f1574 新 Crawler 的 `data0D=1` 来自 `:11712` 的查表初值（type5 ⇒ 表项 `1`；该查表值为 **B 级**，未逐字节核 `EnemyForceSpeedTowardsSamusDelayTbl[5]`），与 `$0406` 的自增无因果关系。

## 4 实测：写点 PC、寄存器、槽状态与逐帧残值

探针场景（`analysis/traces/probe148b.*`，master 上重跑）：

```bash
# /tmp/probe148b.txt：frames 1600 / inputlog movies/lordtom-metroid-100p.inputlog /
#   sample_point spin-exit / ctwrite 0406 / ctwindow 1550 1610 / capture 1568..1578
python3 tools/scenario_run.py run /tmp/probe148b.txt --timeout 900
# DONE: {"frames":1600,"trace_lines":1571,"captures":11,"shots":11}
cat analysis/traces/probe148b.ctwrite.log
```

`ctwrite` 日志（整个 1550–1610 窗口内 `$0406` **只有这两笔**，同一个 PC、同一个 X）：

```
[ctwrite] f=1588 local=1573 addr=406 val=00 pc=DDED x=00 st=01 d05=5A af=37 ty=00 hi=01 jump=00
[ctwrite] f=1588 local=1573 addr=406 val=01 pc=DDED x=00 st=01 d05=5A af=37 ty=00 hi=01 jump=00
```

- 两笔 = **一条 6502 RMW 的 dummy write（旧值 `$00`）+ 真写（新值 `$01`）**，不是两次自增。
- `pc=DDED` 是「下一条指令」：ROM 字节 `$DDEA` = `FE 06 04`（`inc $0406,x`）、`$DDED` = `BD 06 04`（`lda $0406,x`）——与 `prg7_engine.asm:6139-6141` 的「place 是 `EnPlace1` ⇒ 该敌在爆散 ⇒ 计时器自增」逐字对应。
- 写时槽状态：`status=$01`、`data05=$5A`、`animFrame=$37`、**`type=$00`**、`hi=$01`、`jumpDsplcmnt=$00`。⇒ 这一次 `inc` 用的帧数据是**旧 type0 占用者的 animFrame `$37`**，不是后来占槽的 Crawler。
- 注意 `jumpDsplcmnt` 是 `$00`，而 f1568–1573 截面里旧占用者是 `$20`、f1574 新 Crawler 又写回 `$20` ⇒ 写发生时槽已处于**复用初始化中途**（部分字段已被改）。这不影响归因：`place` 由 `type+animFrame` 的帧数据决定，写时这两项仍是 `type=$00 / af=$37`。

逐帧截面（`analysis/traces/probe148b_f01568_c1568.ram.hex` … `probe148b_f01578_c1578.ram.hex` 共 11 个逐帧文件，off `0x800` 起为 `$6AF4-$6BD3`）：

| frame | slot0 `$0400-$040F` | EnsExtra.status | animFrame | type | jump |
|---|---|---|---|---|---|
| 1568 | `58 de 00 00 00 5a 00 00 00 00 02 00 02 60 00 0a` | `$00` | `$37` | `$00` | `$20` |
| 1569 | `58 de 00 00 00 1a 00 00 00 00 02 00 02 60 00 0a` | `$00` | `$37` | `$00` | `$20` |
| 1570 | `58 de 00 00 00 5a 00 00 00 00 02 00 02 60 00 0a` | `$00` | `$37` | `$00` | `$20` |
| 1571 | `58 de 00 00 00 1a 00 00 00 00 02 00 02 60 00 0a` | `$00` | `$37` | `$00` | `$20` |
| 1572 | `58 de 00 00 00 1a 00 00 00 00 02 00 02 60 00 0a` | `$00` | `$37` | `$00` | `$20` |
| 1573 | `58 de 00 00 00 1a 00 00 00 00 02 00 02 60 00 0a` | `$00` | `$37` | `$00` | `$20` |
| 1574 | `58 ac 00 00 00 58 01 00 00 01 02 04 02 01 00 80` | `$01` | `$37` | `$05` | `$20` |
| 1575 | `58 ac 00 00 00 58 01 00 00 01 02 04 02 01 00 80` | `$01` | `$37` | `$05` | `$20` |
| 1576 | `58 ac 00 00 00 58 01 00 00 01 02 04 02 01 00 80` | `$01` | `$37` | `$05` | `$20` |
| 1577 | `58 ac 00 00 00 58 01 00 00 01 02 04 02 01 00 80` | `$01` | `$37` | `$05` | `$20` |
| 1578 | `58 ac 00 00 00 58 01 00 00 01 02 04 02 01 00 80` | `$01` | `$37` | `$05` | `$20` |

读法：

- f1568–1573：slot0 旧占用者 `X=$DE`、`data0D=$60`、`status=0`（槽已释放、字节残留）。
- f1573 内那一次 `inc` 把 `$0406` 从 `0` 推到 `1`；同一帧新 Crawler（`type=$05`、`X=$AC`、`data05=$58`、`data0D=$01`、`health=4`、`specialAttribs=$80`、`animFrame=$37`）占槽。
- f1574 起：新占用者除了 `$0406` 以外的每个字段都是新值，`$0406` 仍是旧占用者留下的 `1` —— **spawn 路径不初始化 `$0406`**。这不是静态推断：如果 spawn 写了 0，它不可能保留 1。

Rust 侧同帧（`/tmp/r148m/rust.state.jsonl`，`iram` 起点 = `$0100`，`$0400` 在 offset `0x300`）：

```
f1574 slot0 = 58 ac 00 00 00 58 00 00 00 01 02 04 02 01 00 80
                          ^^ $0406
```

除 `$0406` 外与 emu f1574 逐字节相同。

## 5 Rust 侧为什么是 0：写点缺失 + spawn 不清零

Rust 的绘制面（`crates/legacy-core/src/render/enemy_sprite.rs`）：

- `draw_enemy`（`:47`）→ `draw_at`（`:59-160`）；`draw_at` 只用 place 字节喂 `draw_sprite_stream`（`:160` 起），**没有 `place == EnPlace1` 分支、也没有 `inc data06`**。
- `AnimDrawEnemy` 的 Rust 对应 `frame` 侧（`framework.rs:309-331`）同样只做 `UpdateEnemyAnim` + draw，不带爆散计时。

Rust 已有的 `$0406` 写点（都不是本帧这条路径）：

- `framework.rs:405`（`update_enemy_explode` 内，函数签名在 `:394`）：**status=3** 时 `data06+1`，且先判 `timer>=0x19 ⇒ enemy_complete_death`，不是无条件 +1（asm 里真正在画面上推进的其实是 DrawEnemy 的自增；Rust 把它放进了 update 面）。
- `framework.rs:262`（`explode_enemy` 内，文档注释起于 `:227`）：死亡时 `set_data06(0)`（`InitEnAnimIndex` 末条 `lda #$00` 的落点）。
- `framework.rs:94`（`try_become_active`）：`enemy_facing[ti] & 0x40 != 0` 的敌转 Active 时清 `data06`/`data07`，对应 `prg7_engine.asm:11628-11636` 的 `lda #$00 / sta speedSubPixelY,x`。**本题 type5 Crawler 的 `L977B[5]=$00`（bit6=0）⇒ 不走加速模型，这一支对它不生效**；本跑它真正的清零发生在下一节表的 f1676（`07:F3CC`，resting 的 movementInstrIndex 清）。
- `motion.rs:752/779`：`EnemyGetDeltaYUsingAcceleration` 径写 `speedSubPixelY`；`motion.rs:311` 只在非加速径写 `movementInstrIndex`。
- `kraid.rs:372`（Kraid 多段身）与 `squeept.rs:80/200/225/239/258/278`：各自例程的局部清/写，均不在通用 spawn 路径。

Rust 的 spawn 面（`crates/legacy-core/src/enemy/prep.rs`、`world/room_load.rs`）grep 无 `data06`/`set_data06` 写入 ⇒ 与 emu 一样不清零；激活面只有加速模型敌会在 `framework.rs:94` 清 0，本题 type5 不适用。但因为**没有 draw 侧的 `inc`**，Rust 的残值进不了 `$0406`，两边在这里分开。

⇒ Rust 缺的是「绘制时的爆散计时自增」这一条副作用，而不是 `$0406` 的字段语义或清零逻辑。修它必须落在 draw 面（place 判定），不能靠给 `update_enemy_explode` 加计数来凑：那条只在 status=3 生效，本帧的旧占用者 status=`$01`。

## 6 可证伪预测

1. 若在 Rust `draw_at` 里按 asm 补上「place==EnPlace1 ⇒ `data06 = data06+1`（且同一帧只加一次）」且**不**给 spawn 加清零，则 f1574 应相等，首分歧后移到 f1575 之后；同时 `$0406` 在槽复用后会保留非零（与 emu 一致）。
2. 若改为「spawn 清零 `$0406`」，f1574 也会相等（因为 1 被抹掉），但会在**其它**复用帧制造新反向差异——可用同一 `ctwrite 0406` 探针验证：emu 在槽复用后仍保留旧值，清零版会与 emu 相反。⇒ 清零不是原版行为。
3. 静态可验：全仓 `place == EnPlace1` 的判定在 Rust 侧只应出现在 draw 面；若出现在 update/AI 面，说明实现位置错。
4. **下一处分歧的位置**：本字节在 emu 里写后恒为 1（f1575–f1576 截面均 1），修复后 Rust 也应为 1，因此 **f1574 起至少到下一次该字节被改写之前不应再有分歧**；下一处分歧属于「另一处未建模的写入/另一条数据面差异」，本卡无法在未修复前给出具体帧号。可执行的判据是：修复后重跑同一命令，断言 `f1574` 相等且 `f1575–f1600` 连续 `equal`；若该窗口内仍出现差异（任意地址），说明修点不止这一处，回到本卡 §4 的 ctwrite 方法按帧取写点。

> **风险标注（PMO 2026-11-27 要求）**：本结论给出的修复方向是「在 draw 面补 `place==EnPlace1 ⇒ inc data06`」，那是 `crates/` 改动，**超出本卡写面**（本卡只允许写本文档）；本卡只交定位与预测，不含修复实现。

## 7 边界与未覆盖

- **旧占用者 type `$00` 的 `animFrame=$37` 为什么映射到 `EnPlace1`**：本次只证到「绘制时 place 指针为 `EnPlace1`」这一层（PC + 槽状态 + asm 分支），没有逐字节反查该帧的 place 表项与帧数据。属 B 级补充，不影响 `inc` 归因。
- **帧内时序**：探针同时显示「写时 `type=$00`」与「f1574 截面 `type=$05`」，说明写与新占用者初始化发生在同一帧内；两者的先后只由截面差分确定（f1573 旧、f1574 新），没有抓到逐指令时序。这一点不影响「spawn 不清零」的结论（残值必须跨过 spawn 写入才可能保留）。
- **5 B 的另外 4 个字节**：本卡按 emu 采样缺帧解释（承宇两跑实证 + 本机 report 的缺帧表），没有逐字节定位 `$0410/$0415/$0445/$0455` 的各自来源；若 #149 的采集面改造落地后 emu 不再缺帧，这 4 B 应自然消失，可作为验证点。
- 本卡不改代码：draw 面补 `inc` 是独立实现卡（写面 `crates/legacy-core/src/render/`），需另开卡并跑 L1–L4。

## 8 证据级别

| 结论 | 级 | 证据 |
|---|---|---|
| 干净 HEAD 首分歧 f1574 `$0406` 1 B（emu1/rust0） | A | `/tmp/r148m/report.json`：`first_divergence{frame:1574,field:$0406,emu:1,rust:0,diff_bytes:1}`；`compared=3967` |
| 写点 = `inc $0406,x` @`$DDEA`，x=0，值 0→1 | A | `probe148b.ctwrite.log` 两笔 `val=00/01 pc=DDED x=0`；ROM `$DDEA`=`FE 06 04` |
| 写发生在退场占用者（type0/status1/af$37） | A | 同日志 `st=01 d05=5A af=37 ty=00` |
| spawn 不清 `$0406`，新 Crawler 继承 1 | A | 逐帧表 f1573（旧、`$0406=0`）→ f1574（type5 全新字段、`$0406=1`） |
| Rust 缺 draw 侧自增 | A | `render/enemy_sprite.rs:47-160` 无 place 判定/无 `data06` 写；`grep -n data06 render/ world/` 无命中 |
| 「更新相位差 1」不存在于状态面 | A | 同帧相等 1546/3967 且覆盖全部 ≤1573；±1 仅 683 |
| 输入面 1 帧标签错位 | A | joy `emu[f]==rust[f-1]` 3951/3953 |
| 旧占用者 animFrame$37→place1 的表项定位 | B | 仅由 PC/asm 分支推得，未 dump place 表项 |
