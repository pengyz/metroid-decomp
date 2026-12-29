# Undeclared 351 B 切片一：字段归属与 typed 落位规格（#153）

> 卡：#153（`tsk_01M8EC25Y2CHHZSNWA0X76`）；上游盘点：`docs/findings/undeclared-residual-plan.md`（#146）。
> 本文件**只写声明层规格**：字节是谁、谁读写、叫什么、落在哪个 typed face；不改任何运行行为。
> 证据级按 `AGENTS.md` §3：A=ROM 具名声明 + 可定位读写点（或既有 Rust 消费点）；B=具名 + ROM 语境，
> 缺运行时消费；C=改名候选/仅有注释，只进 `_todo_`/假设区。

## 0. 结论

本片认领 **105 B**，正好是 #146 计划里的 S1+S2+S3（37+49+19），拆成 **3 个 typed face**：

| 面 | span（闭区间） | 字节 | 覆盖计划段 |
|---|---|---|---|
| `ZeroPageConsumerFace` | `$0091-$0092`、`$0098-$009F`、`$00A0-$00AF`、`$00E0-$00E7`、`$00FA`、`$00FE-$00FF` | 2+8+16+8+1+2 = **37 B** | S1 |
| `ZeroPageUnionFace` | `$0097`、`$00B0-$00DF` | 1+48 = **49 B** | S2 |
| `ZeroPageReservedFace` | `$00E8-$00EF`、`$00F0-$00F9`、`$00FB` | 8+10+1 = **19 B** | S3 |
| **合计** | 11 个 span | **105 B** | S1+S2+S3 |

落位后账本预期（推导见 §1.3）：**Owner 1724→1829、Undeclared 351→246、Unmodeled 197 不变、
View-only 0 不变、face_total 2272 不变**；`owner_spans` 133→144（+11）。

## 1. 选片与账本对齐

### 1.1 为什么是 S1+S2+S3，而不是只交计划里的 S1

#146 的 S1 只有 37 B，低于本卡「单片约 100–150 B、≥100 B」的要求；S2（49 B）与 S3（19 B）与 S1
同在**零页 `$91-$FB` 连续的已消费带**，且三者都只涉及声明层：

- 不需要对页 1 头（S4，6 B）与 6502 栈（S5，240 B）做「能不能 typed」的裁定；
- 不碰 `$93-$96`（已是 `PickupQuota` 的 Owner）与 `$FC-$FD`（已是 `Unmodeled`）；
- 三个面写完后，`$97-$FB` 这一整段 Undeclared 归零，只剩 `$FE-$0105` 的尾巴 `$0100-$0105`（S4）。

S4、S5 明确留在下一片（§9）。

### 1.2 现值（实测，2026-11-27）

```console
$ python3 - <<'PY'
import json
d = json.load(open('data/status/nes_map.json'))
print('owner_bytes      =', d['owner_bytes'], 'sum=', sum(d['owner_bytes']))
print('owner_spans      =', len(d['owner_spans']))
print('view_bytes/only  =', d['view_bytes'], '/', d['view_only_bytes'])
print('unmodeled_total  =', d['unmodeled_total'])
print('undeclared_total =', d['undeclared_total'])
print('face_total       =', d['face_total'])
for u in d['undeclared']:
    print('U %04X len %d' % (u['start'], u['len']))
PY
owner_bytes      = [1500, 224] sum= 1724
owner_spans      = 133
view_bytes/only  = 23 / 0
unmodeled_total  = 197
undeclared_total = 351
face_total       = 2272
U 0091 len 2
U 0097 len 101
U 00FE len 8
U 0110 len 240
```

（`U 0110 len 240` 是栈页空档+真栈：`$0110-$01FF`，240 B，见 `docs/spec/stack-face-0108.md`
的段 B/段 C；与本片相邻的只有 `$00FE-$0105` 的尾巴 `$0100-$0105` 6 B，是 S4。
打印里 `0110` 是十六进制地址。）

四态恒等式按 `nes_map_check.py` 的口径是
`Owner + View(only) + Unmodeled + Undeclared == face_total`：1724+0+197+351=2272。
`view_bytes=23` 是与 Owner 重叠的第二解释字节，不进入这条加法（`view_only_bytes=0`）。

### 1.3 落位后的预期

| 项 | 现值 | 本片 +105 B | 落位后 |
|---|---:|---:|---:|
| `owner_bytes` | 1724（`[1500,224]`） | +105 | **1829**（`[1605,224]`） |
| `owner_spans` | 133 | +11 | **144** |
| `unmodeled_total` | 197 | 0 | **197** |
| `view_only_bytes` | 0 | 0 | **0** |
| `undeclared_total` | 351 | −105 | **246** |
| `face_total` | 2272 | 0 | **2272** |

Undeclared 条目会从 4 条变成 2 条：

- `$00FE-$0105`（8 B）被切掉前 2 B ⇒ 余 `$0100-$0105`（6 B）；
- `$0110-$01FF` 的栈页 240 B（空档 192 B + 真栈 48 B）原样保留；
- `$0091-$0092`、`$0097-$00FB` 两条消失。
校验：6+240=246，1829+197+246=2272。

`data/status/nes_map.json` 由工具重生成，不手改：

```console
$ cargo run -q -p legacy-core --bin nesmap-dump        # 先重算实际 SPANS
$ python3 tools/nes_map_check.py --list              # 看空洞 vs 账本
$ python3 tools/nes_map_check.py --write --reason "Undeclared 切片一（#153）：零页 $91-$FB 消费/union/reserved 三面 105 B"
```

## 2. 取证方法与口径

- **asm 行号**：`refs/m1disasm/SRC/constants_ram.asm` 的声明行 + 各 bank 源文件里的具名访问行。
  m1disasm 只在**标签/例程开头**给 `; NN:XXXX` 注释，不给逐行 PC；所以表中只写「文件:行」，
  **不把标签地址当成该指令的地址**。
- **bank:addr**：由 §11 的 **m1disasm 链接 listing** 给出——用 wla-6502/wlalink 的 `-i` 重汇编得到
  `.lst`（每行自带源行号、bank、PC、机器码、源码），按「助记符 + 符号操作数」扫描。asm 行号负责语义归属。
  **例外（本卡实测，2026-11-27）**：`prg3_tourian.lst` 在 bank3 的代码段存在「源码行 ↔ PC」错位；
  本卡覆盖的 **72 条 bank3 访问指令全部为 +0x44**（如源行 588 `stx CannonIndex` 被标在 `03:9B88`，
  ROM 该处是 `7D FB`；真指令在 `03:9B44`）。错位根因未在本卡深究（不影响修复：PC 以 ROM 字节为准）。
  本表 bank3 的 PC 已按 **−0x44** 校正，并用 ROM 原字节逐条断言
  「`rom[bank3][pc]` 的两字节 == 该行助记符/操作数编码」（72/72 通过，脚本见 §7）。
  **bank0/1/2/4/5/7 抽查的 listing PC 与 ROM 逐字节一致**（`00:8012`=`84 B7`、`01:8CAC`=`85 91`、
  `02:B4CA`=`99 E0`、`07:C8A4`=`86 91`、`07:DDEA`=`FE 06 04`），不校正。
  `reference/seed/metroid.asm` 只是线性投影，部分 bank 未解码，**不作为地址来源**（只用个别已解码指令做旁证）。
- **Rust 现读写**：全仓 grep 真址（`0x00XX` / `ram_map::` 常量）与同名状态机；同一 asm 变量在 Rust
  用**别的地址**做局部替代时，单独标出（`$91`、`$F0` 两处，见 §3）。
- **seed 旁证**：`reference/seed/metroid.asm` 是线性扫描投影，数据区会被误当指令（如 `SAX $91`），
  所以只拿与 asm 具名行**对得上**的指令做旁证，不用它枚举全部读写点。
- 本片不重新裁定 `$93-$96`、`$FC-$FD`、`$0108-$01FF` 的归属；它们各有既有的面/裁定。

## 3. 字段表

> 每行的 asm 行号是**语义归属**；完整访问 PC（bank:addr + listing 源行号）见 §11。
> 因为 m1disasm 不给逐行 PC，§3 只列代表点（同址多义/多副本时挑最相关的一处），**全量以 §11 为准**。

### 3.1 `$0091-$0092`（2 B）

| 地址 | 长 | asm 名 | ROM 写点 | ROM 读点 | 语义 | 级 | Rust 现读写 |
|---|---:|---|---|---|---|---|---|
| `$0091` | 1 | `DoorPaletteChangeDir`（`constants_ram.asm:691`） | `prg7_engine.asm:1925 stx`；`prg7_engine.asm:9732 sta` | `areas_common.asm:1617 lda`、`:1622 eor`（例程 `UpdateDoor_LetSamusIn ;$8C84`，bank1–5 副本） | 进门时记录「哪一侧墙需要换调色板」；`0`=不换，低 bit 参与同壁判定（`lsr` 后 `bcc`） | A | 真址：`world/room_draw.rs:637` 读、`:645` 清、`:1703` 预置；**另一处用局部替代** `world/room_load.rs:90` 写 `0x002B`（不是 `$91`） |
| `$0092` | 1 | `MetroidOnSamus`（`:695`） | `prg3_tourian.asm:2199/2207 sta`；`prg7_engine.asm:1964 stx`；seed `bank07:C8CC STX $92` | `prg7_engine.asm:2983`、`:3847`、`:3908`；seed `bank07:CD84 LDA $92` | 正在吸 Samus 的 Metroid 计数/标志 | A | `ram_map.rs:207 METROID_ON_SAMUS=0x0092`；写 `world/elevator.rs:427/897`、`samus/handler.rs:1632`；读 `samus/physics.rs:1049`；`frame/memory.rs:812/816` 是访问器 |

> 两处 `$91` 地址不一致（`$91` vs `$2B`）是**既有行为差异**，本卡只声明 `$91`；统一地址会影响行为，另开卡。

### 3.2 `$0098-$009F` MotherBrain 面（8 B，A 级）

`$99/$9A/$99` 是 `.union` 三段（活/消融/已死），字段表按「同址多义」列。ROM 侧除 `prg7` 的读写外，
主体在 `prg3_tourian.asm`（bank3；asm 行见下，指令 PC 见 §11）。

| 地址 | 长 | asm 名（活跃义） | 同址别名 | ROM 写点 | ROM 读点 | 语义 | 级 |
|---|---:|---|---|---|---|---|---|
| `$0098` | 1 | `MotherBrainStatus`（`:708`） | — | `prg3_tourian.asm:869`、`:953`、`:1174`、`:1218`、`:1273`、`:1305`、`:1418`、`:1502`、`:1523`、`:1561`、`:2005`；`prg7_engine.asm:9694` | `prg3_tourian.asm:670`、`:853`、`:1092`、`:1201`、`:1263`、`:1889`；`prg7_engine.asm:2068`、`:3219` | 状态机 `$00` 不在房 … `$0A` 已死（`constants_ram.asm:710-716` 注释） | A |
| `$0099` | 1 | `MotherBrainQtyHits`（`:717`） | 消融 `MotherBrainDeathStringID`（`:727`）；已死 `MotherBrainTimeBombCounter`（`:731`） | 活：`prg3_tourian.asm:1538 inc`、`:2002 sta`；消融：`:1206 sty`、`:1279 inc`；已死：`:1309 sta`、`:1384 inc`、`prg7_engine.asm:9697` | `prg3_tourian.asm:1540`、`:1581 sbc`、`:1600 sbc`；消融读 `:1278`、`:1650`；已死读 `:1344` | 活=被击中次数（`#$20` 死）；消融=消融批次 id；已死=`-$80→0` 的定时炸弹倒计 | A |
| `$009A` | 1 | `MotherBrainAnimBrainDelay`（`:719`） | 消融 `MotherBrainDeathInstrID`（`:728`） | 活：`prg3_tourian.asm:965`、`:1583`；消融：`:1270 sty` | 活：`:1569 dec`；消融：`:1238 inc`、`:1655 adc`、`:1664 dec` | 脑搏动帧延时 / 消融指令 id | A |
| `$009B` | 1 | `MotherBrainAnimEyeDelay`（`:720`） | — | `prg3_tourian.asm:966`、`:1603` | `:1592 lda`、`:1602 eor`；`inc/dec` 同 routine | 眼开合倒计；bit7=眼睛状态（注释「`#%0`=yes, `#%1`=no」） | A |
| `$009C` | 1 | `MotherBrainAnimFrameTableID`（`:722`） | — | `prg3_tourian.asm:1576` | `:1620 ldy` | `MotherBrainAnimFrameTable` 的当前条 | A |
| `$009D` | 1 | `MotherBrainHi`（`:723`） | — | `prg3_tourian.asm:956` | `:862`、`:1113 eor`、`:1365`、`:1427`、`:1458`、`:1478`、`:1516`、`:1613`、`:1673` | 母脑所在名表号 | A |
| `$009E` | 1 | `MotherBrainIsHit`（`:724`） | — | `prg3_tourian.asm:1151`、`:1854` | `:1530 lda` | 本帧是否被导弹打中（`$01` 命中） | A |
| `$009F` | 1 | `MotherBrainFlashDelay`（`:733`） | — | `prg3_tourian.asm:1221`、`:1276`、`:1562`；`prg7_engine.asm` 无 | `prg3_tourian.asm:1177 lda`、`:1168 dec`、`:1294 lsr` | 受击闪烁/消融批次延时的共用倒计 | A |

Rust 现读写（全部真址，`frame/memory.rs` 有访问器）：

- `$98`：`ram_map.rs:425 MOTHER_BRAIN_STATUS`；`frame/memory.rs:574/577`；`frame/tick.rs:223/237/715`。
- `$99`：`ram_map.rs:429 MOTHER_BRAIN_QTY_HITS`；`frame/memory.rs:581/584`；`frame/tick.rs` 的结局判定。
- `$9A-$9F`：`ram_map.rs:431/433/435/437/439/441`；`frame/memory.rs:588-626` 各有 `mb_*`/`set_mb_*`。
- 同址三名在 Rust 只有 `$99` 的注释（`ram_map.rs:427-428`），**没有 death 别名常量**；typed 面应把
  `qty_hits`、`death_string_id`、`time_bomb_counter` 三名字都写进 `SYMBOLS`，结构体字段用 `qty_hits`。

### 3.3 `$00A0-$00AF` SkreeProjectiles（16 B = 4 槽 × 4 B）

`SkreeProjectile{ dieDelay0, y1, x2, hi3 }`（`constants_ram.asm:16-20`）；槽 k 起点 `$00A0+4k`（k=0..3）。

| 地址 | 长 | asm 名 | ROM 写点 | ROM 读点 | 语义 | 级 |
|---|---:|---|---|---|---|---|
| `$00A0-$00A3` | 4 | `SkreeProjectiles.0` | `enemies/skree.asm:41-48`（`ldy #(4-1)*4` 起每轮 −4 ⇒ `y=$0C/$08/$04/$00`；bank1–5 敌人副本）；初始化写 `$0A` | `prg7_engine.asm:12352-12372`、`:12436` | 0 号弹：dieDelay（10 帧）/ y / x / hi | A |
| `$00A4-$00A7` | 4 | `SkreeProjectiles.1` | 同上循环（`y=8`） | 同上 `07:FBEC` 循环 | 1 号弹 | A |
| `$00A8-$00AB` | 4 | `SkreeProjectiles.2` | 同上（`y=4`） | 同上 | 2 号弹 | A |
| `$00AC-$00AF` | 4 | `SkreeProjectiles.3` | 同上（`y=0`） | 同上 | 3 号弹 | A |

Rust 现读写：`enemy/skree.rs:40-44` 生成时写 `0x00A0+yy+{0,1,2,3}`；
`weapon/projectile.rs:303 uw_skree_projectiles` 每帧 `base=0x00A0+yy` 读写 dieDelay/pos/hi
（`:313` 起；速度表 `SPEED[4]` 在 `:310`）。测试里也直接用 `$A0-$AF` 真址（同文件 `:1183-1186`）。

### 3.4 `$00B0-$00DF` `.union`（48 B，两分支同址）

**分支①：Mellows 4×8=32 B（`$B0-$CF`）**，`Mellow{status0,y1,x2,hi3,attackState4,attackTimer5,isHit6,unused7}`
（`constants_ram.asm:25-33`）。槽 k 起点 `$B0+8k`。

| 地址 | 长 | asm 名 | ROM 写点（asm 行） | ROM 读点（asm 行） | 语义 | 级 |
|---|---:|---|---|---|---|---|
| `$B0+8k` | 1 | `Mellows.k.status` | `prg7_engine.asm:9268`、`:9666`、`:12505`、`:12567`、`:12597`、`:12678` | `:9649`、`:10069`、`:12484` | 槽状态（0=空） | A |
| `$B1+8k` | 1 | `Mellows.k.y` | `:9657`、`:12659` | `:10294` | y | A |
| `$B2+8k` | 1 | `Mellows.k.x` | `:9660`、`:12662` | `:10296` | x | A |
| `$B3+8k` | 1 | `Mellows.k.hi` | `:9663`、`:12666` | `:10298` | 名表号 | A |
| `$B4+8k` | 1 | `Mellows.k.attackState` | `:12522`、`:12553`、`:12595` | `:12512`、`:12528`、`:12551` | bit0=x 向（0 右/1 左），bit1=y 向（0 下/1 上） | A（注释） |
| `$B5+8k` | 1 | `Mellows.k.attackTimer` | `:12546 inc`、`:12574` | `:12539`、`:12563` | 攻击倒计到 `$50` 后停 | A |
| `$B6+8k` | 1 | `Mellows.k.isHit` | `:10557`、`:12472` | `:10553`、`:12470`、`:12672` | 受击标志（通用敌方命中面） | A |
| `$B7+8k` | 1 | `Mellows.k.unused` | 无具名写 | 无具名读 | asm 自述 `unused` | C |

（`k=0..3`。`$B7+8k` 与分支②的 `SpareMemB7`、`SpareMemB8` 等**同字节**，见分支②。）

Rust 现读写：只有离屏删除路径用真址——`world/room_draw.rs:434` 读 `MELLOWS+xo+3`（hi）、
`:436` 写 `status=0`（`MELLOWS=0x00B0`，`:395`）。`UpdateAllMellows`/`UpdateMellow` 的 AI **未端口**，
所以 `attackState/attackTimer/isHit` 在 Rust 无消费点。

**分支②：标题例程的 48 B 面（`$B0-$DF`）**，全部在 `prg0_title.asm`（bank0）；指令 PC 见 §11。

| 地址 | 长 | asm 名 | ROM 读写（asm 行；指令地址见 §11） | 语义（asm 注释/使用） | 级 |
|---|---:|---|---|---|---|
| `$B0-$B6` | 7 | `SpareMemB0`（`:744 ds7`） | 无具名访问 | 纯备用 | C |
| `$B7` | 1 | `SpareMemB7`（`:745`） | 写 `:40`、`:120`、`:569`；读 `:536` | 注释「title 例程写、被未使用例程读」 | B |
| `$B8-$BA` | 3 | `SpareMemB8`（`:746 ds3`） | 写 `$B8`：`:41`、`:121`、`:570`；读 `$B8`：`:538` | 同上（只用到首字节） | B |
| `$BB` | 1 | `SpareMemBB`（`:747`） | 写 `:39`、`:419`、`:555` | 注释「title 写、从不读」 | C |
| `$BC` | 1 | `CrossMsl0to3SlowDelay`（`:749`） | 写 `:320`；读/dec `:1082`/`:1085` | 8 帧延迟到后准星 0-3 加速 | A |
| `$BD` | 1 | `CrossMsl4to7SpawnDelay`（`:751`） | 写 `:972`；读/dec `:1122`/`:1125` | 32 帧延迟到后第二组准星出现 | A |
| `$BE` | 1 | `SpareMemBE`（`:753`） | 无具名访问 | 纯备用 | C |
| `$BF` | 1 | `SecondCrosshairSprites`（`:754`） | 写 `:323`、`:356 inc`；读 `:353 cmp` | `$01`=第二组准星激活 | A |
| `$C0` | 1 | `FlashScreen`（`:756`） | 写 `:360`/`:377`/`:1396` | 准星段闪白标志 | A |
| `$C1` | 1 | `PaletteDataIndex`（`:757`） | 写 `:122`、`:221`、`:234`、`:571` | 调色板数据索引 | A |
| `$C2` | 1 | `ScreenFlashPaletteIndex`（`:758`） | 写 `:123`、`:572`、`:1395`、`:1402 inc` | 闪屏用的调色板索引 | A |
| `$C3` | 1 | `IntroStarOffset`（`:759`） | 写 `:124`、`:573`、`:1463 inc` | `IntroStarPntr` 表偏移（星闪） | A |
| `$C4` | 1 | `FadeDataIndex`（`:760`） | 写 `:125`、`:466`、`:485`、`:512`、`:574`、`:1521 inc` | 淡入淡出调色板索引 | A |
| `$C5` | 1 | `SpareMemC5`（`:762`） | 写 `:198` | 注释「title 写、从不读」 | C |
| `$C6` | 1 | `CrossExplodeLengthIndex`（`:763`） | 写 `:363`、`:382`、`:1206 inc` | `$00-$04` 准星爆炸长度索引 | A |
| `$C7` | 1 | `IsUpdatingCrossExplode`（`:764`） | 写 `:358`、`:375`、`:1175` | `$01`=正在画准星爆 | A |
| `$C8` | 1 | `SpriteLoadPending`（`:765`） | 写 `:3464`、`:3480` | 精灵 RAM 装载完清 0 | A |
| `$C9-$CA` | 2 | `SpareMemC9`（`:766 dw`） | 写 `:95`、`:117`、`:448`、`:468` | 注释「title 写、从不读」；dw | C |
| `$CB` | 1 | `SpareMemCB`（`:767`） | 写 `:94`、`:116`、`:449` | 同上 | C |
| `$CC` | 1 | `SpareMemCC`（`:768`） | 写 `:107`、`:583` | 同上 | C |
| `$CD` | 1 | `SpareMemCD`（`:769`） | 写 `:113`、`:575` | 同上 | C |
| `$CE` | 1 | `SpareMemCE`（`:770`） | 写 `:109`、`:581` | 同上 | C |
| `$CF` | 1 | `SpareMemCF`（`:771`） | 写 `:106`、`:584` | 同上 | C |
| `$D0` | 1 | `SpareMemD0`（`:772`） | 写 `:112` | 同上 | C |
| `$D1` | 1 | `SpareMemD1`（`:773`） | 写 `:38`、`:110` | 同上 | C |
| `$D2` | 1 | `SpareMemD2`（`:774`） | 写 `:542`、`:554` | 同上 | C |
| `$D3-$D6` | 4 | `SpareMemD3`（`:775 ds4`） | 写 `$D3`：`:114` | 同上（只用到首字节） | C |
| `$D7` | 1 | `SpareMemD7`（`:776`） | 写 `:207`、`:579` | 同上 | C |
| `$D8` | 1 | `IntroMusicRestart`（`:777`） | 写 `:119`、`:595`；读 `:588`；dec `:601` | 标题例程跑两遍后重启 intro 音乐 | A |
| `$D9-$DF` | 7 | `SpareMemD9`（`:778 ds7`） | 无具名访问 | 纯备用 | C |

Rust 现读写（分支②）：**标题状态机确实写真址**，但字段名分散在三个文件：

- 地址常量：`title/state.rs:78-120`（`PALETTE_INDEX=$C1`、`FLASH_INDEX=$C2`、`INTRO_STAR_OFFSET=$C3`、
  `FADE_INDEX=$C4`、`CROSS_SLOW_DELAY=$BC`、`SECOND_CROSS=$BF`、`CROSS_EXPLODE_INDEX=$C6`、
  `IS_UPDATING_CROSS=$C7`、`SPRITE_LOAD_PENDING=$C8`、`SPARE_B7/B8/BB/C5/CC/D0/D1/D2/D3/D7`、
  `INTRO_MUSIC_RESTART=$D8`）。
- 写事件：`title/state.rs:136-160` 把语义标签映射到地址（`TIMER3/SPARE_C9/...`）；
  `title/mod.rs:1325` 写 `$C5`、`:1327` 写 `$D7`、`:748/:756` 写/清 `$C8`、`:877` 写 `$C3`、
  `:1748` 清 `$B7/$B8/$BB/$D1` 等；`step_glue.rs:318/353` 读 `FLASH_SCREEN=$C0`。
- **没有** Rust 真址读写：`$B0-$B6`（纯 spare）、`$BE`、`$D9-$DF`；`$D0`/`$D3` 只有写事件（语义未定，仍按 spare 记 C）。

### 3.5 `$00E0-$00E7` 声音指针族（8 B，A 级）

`.dw` 是「同址别名声明、不推进地址」：`EnemyMovementPtr .dw ;$81` 后紧接 `EnemyStatusPreAI db ;$81`
（`constants_ram.asm:653-655`）可证；所以 `$E0-$E1`、`$E2-$E3` 各只有一份 2 B 存储。

| 地址 | 长 | asm 名 | ROM 写点 | ROM 读点 | 语义 | 级 |
|---|---:|---|---|---|---|---|
| `$E0-$E1` | 2 | `SoundRoutineTablePtr`（`:783`）；同址别名 `APURegisterPtr`（`:781`，`.dw`） | `sound_engine.asm:574 sta ...,y`（`@loop_A`，`;$B4C8`；bank0–5 副本） | `:611`、`:614 lda (...),y`（`;$B4EF`） | 当前音效表基址；`APURegisterPtr` 是同一对字节的 APU 写指针别名 | A |
| `$E2-$E3` | 2 | `SoundRoutinePtr`（`:788`）；同址别名 `SFXDataPtr`（`:786`，`.dw`） | `:612`、`:615`（`;$B4EF`）；`SFXDataPtr` 侧 `:321`、`:324`（`@Common`，`;$B376`） | `:249`、`:279`、`:2113 jmp (...)`；`SFXDataPtr` 读 `:330`（`;$B384`） | 当前 SFX handler 跳转目标 / SFX 数据指针别名 | A |
| `$E4-$E5` | 2 | `GetSoundRoutineDataPtr`（`:791`） | `:565 stx`、`:567 sty`（`GetSoundRoutine`，`;$B4BD`） | `:573`、`:580 lda (...),y` | 取音效数据的工作指针 | A |
| `$E6-$E7` | 2 | `MusicChannelBase`（`:794`） | `:1793`、`:1795`（`UpdateMusicChannel`，`;$BAC2`） | `:1814`（`;$BADC`）、`:1891` | 当前音乐通道数据基址 | A |

Rust 现读写：`sound/mod.rs:20-24` 已有 `addrs::TABLE_PTR=$E0`、`ROUTINE_PTR=$E2`、`DATA_PTR=$E4`；
事件写出 `sound/mod.rs:136-151`（E0-E5）、`:295-298`；`sound/music.rs:736-738` 写 `$E6/$E7`；
`sound/mod.rs:1082-1090` 读写 `$EB-$ED`。**没有 typed face**，本卡只补声明，不改 sound 代码。

### 3.6 `$00E8-$00EF`（8 B）

| 地址 | 长 | asm 名 | ROM 点 | 语义 | 级 | Rust 现读写 |
|---|---:|---|---|---|---|---|
| `$E8-$E9` | 2 | `SpareMemE8`（`:797 dw`） | 全 SRC 仅声明，无引用 | 纯备用 | C | 无真址引用 |
| `$EA` | 1 | `Cntrl0Data`（`:799`） | 写 `sound_engine.asm:1689`（`;$BA41`）、`:1927`（`;$BB59`）、`:1934`、`:1940`；读 `:1704 ora`、`:1960`、`:1964` | 第一声道控制字节暂存 | A | `sound/music.rs:329`、`:566`、`:580`；`sound/hook.rs:432` |
| `$EB` | 1 | `VolumeEnvelopeIndex`（`:800`） | 写 `:1660`（`;$BA41`）；dec `:1672` | 包络表索引 | A | `sound/music.rs:540/574/629`；`sound/mod.rs:1082` |
| `$EC-$ED` | 2 | `VolumeEnvelopePtr`（`:802 dw`） | 写 `:1682`、`:1684`（`;$BA5C`） | 包络数据指针 | A | `sound/music.rs:576-577/629-630`；`sound/mod.rs:1090` |
| `$EE-$EF` | 2 | `SpareMemEE`（`:805 dw`） | 仅声明 | 纯备用 | C | 无真址引用 |

### 3.7 `$00F0-$00F9`（10 B）

| 地址 | 长 | asm 名 | ROM 写点 | ROM 读点 | 语义 | 级 | Rust 现读写 |
|---|---:|---|---|---|---|---|---|
| `$F0` | 1 | `ABStatus`（`:807`） | `prg0_title.asm:185`；`prg7_engine.asm:1836` | 无具名读（asm 注释「Never used」） | AreaInit 时存 A/B 按键状态；确实未被读（B 级=写点+注释） | B | 真址事件写 `title/mod.rs:1314`（`$F0←$10`）；`arith.rs:274` 只是地址算术测试。另有局部替代 `frame/tick.rs:527` 写 `0x0027`（不是 `$F0`） |
| `$F1-$F9` | 9 | `SpareMemF1`（`:809 ds9`） | 仅声明 | 无引用 | 纯备用 | C | 无真址引用 |
| `$FA` | 1 | `MirrorCntrl`（`:811`） | `prg7_engine.asm:169`、`:2003`、`:4869`、`:5112`、`:7065` | `:1156`、`:1285`、`:4867`、`:7091` | bit3=1 横镜像、=0 竖镜像；其余位不关心（注释） | A | `ram_map.rs:79 MIRROR_CNTRL`；写 `world/update.rs:75/83/93`、`world/elevator.rs:160/349/582`；读 `render/mod.rs:19`、`frame/boot.rs:84` |

`$F1-$F9` 与 `$FB` 是两次独立的「无引用」结论：全 SRC 具名扫描 + Rust 全仓真址 grep 均无命中；
`arith.rs` 里的 `$F0` 只出现在地址算术单测，不算消费。

### 3.8 `$00FB`、`$00FE-$00FF`（3 B）

| 地址 | 长 | asm 名 | ROM 写点 | ROM 读点 | 语义 | 级 | Rust 现读写 |
|---|---:|---|---|---|---|---|---|
| `$FB` | 1 | `SpareMemFB`（`:815`） | 仅声明 | 无引用 | 纯备用 | C | 无真址引用 |
| `$FE` | 1 | `PPUMASK_ZP`（`:819`） | `prg7_engine.asm:165`、`:1131` | `:1125`、`:1144`、`:1154`、`:1167`、`:1188` | PPUMASK 影子；NMI 里落 `$2001` | A | `ram_map.rs:10 PPUMASK_ZP`；`render/mod.rs:197`、`title/mod.rs:727/913`、`elevator.rs:476` |
| `$FF` | 1 | `PPUCTRL_ZP`（`:820`） | 见 §3.9 统计（全 prg 最多） | 同上 | PPUCTRL 影子；NMI 里落 `$2000` | A | `ram_map.rs:14 PPUCTRL_ZP`；`frame/nmi.rs` 等 143 处（全仓 grep 计数见 §3.9） |

`$FE/$FF` 的 asm 注释写「PPU control register 1/0」，但 `$FE` 实际落 `$2001`（mask）、`$FF` 落 `$2000`
（ctrl）；typed 字段名保留 asm 原名（`ppumask_zp/ppuctrl_zp`），不按注释改叫 control。

### 3.9 `$FF` 的引用规模（避免「143 处」被当成手抄）

```console
$ grep -rn "PPUCTRL_ZP" crates/legacy-core/src --include='*.rs' | wc -l
143
$ grep -rn "PPUCTRL_ZP" crates/legacy-core/src --include='*.rs' | grep -v '#\[cfg(test)\]' | wc -l
143
```

（第二行不是精确的「非测试」过滤——测试模块与生产代码在同一文件，`--include` 无法按模块切；
这里只声明**全仓总命中 143**，不给「生产 143」的结论。逐条清单可用 `grep -rn` 自行展开。）

## 4. union 双视图的落位方式

`$B0-$DF` 同一 48 B 有两个完全不同的解释：

- **Mellows 视图**：4 槽 × 8 B，只用 `$B0-$CF`；`$D0-$DF` 在分支①**没有声明**（不是 spare，就是没写）。
- **标题视图**：从 `$B0` 顺序排到 `$DF`，含 `SpareMemB0 ds7` 等 28 个名字。

因此 `ZeroPageUnionFace` **不把两套字段同时塞进一个结构体**（Rust 结构体不能同址重叠），推荐：

```rust
pub struct ZeroPageUnionFace {
    pub cannon_index: u8,          // $97
    pub bd: [u8; 48],              // $B0-$DF 原始字节，encode 时原样写回
}

impl ZeroPageUnionFace {
    pub fn mellows(&self) -> [MellowView; 4] { /* 从 self.bd 偏移 0..32 解 */ }
    pub fn title_spare(&self) -> TitleSpareView { /* 从 self.bd 偏移 0..48 解 */ }
}
```

两张视图都是**只读投影**；要写某个视图字段，先在视图里改，再经 `set_mellow`/`set_title_spare`
写回 `bd`。这样 round-trip 不会因为「两套字段各存一份」而互相覆盖。`SYMBOLS` 同时登记两套名字，
`is_field=false` 的项注明「由另一视图覆盖」。

## 5. 别名表（同一字节多个 asm 名）

| 地址 | 主名（分配存储） | 别名（`.dw`/`.db` 不分配） | 证据 | typed 处理 |
|---|---|---|---|---|
| `$E0-$E1` | `SoundRoutineTablePtr`（`dw`） | `APURegisterPtr`（`.dw`） | `constants_ram.asm:781-784`；`.dw` 语义见 `:653-655`；`sym:9066-9071` 同址 | 字段 `sound_routine_table_ptr: u16`；`SYMBOLS` 两条 |
| `$E2-$E3` | `SoundRoutinePtr`（`dw`） | `SFXDataPtr`（`.dw`） | `:786-789`；同上 | 字段 `sound_routine_ptr: u16`；`SYMBOLS` 两条 |
| `$0099` | `MotherBrainQtyHits` | `MotherBrainDeathStringID` / `MotherBrainTimeBombCounter` | `.union` 三段 `:715-731` | 字段 `qty_hits: u8`；`SYMBOLS` 三条 |
| `$009A` | `MotherBrainAnimBrainDelay` | `MotherBrainDeathInstrID` | `.union` `:719-729` | 字段 `anim_brain_delay`；`SYMBOLS` 两条 |

`Mellows` 与 `SpareMemB*` 的重叠不是「别名」，是 union 的两个**不同视图**，按 §4 处理，不在
`SYMBOLS` 里标 alias（用 `view="mellow"`/`view="title"` 区分）。

## 6. 落位建议

### 6.1 三个 face 文件

| 文件 | 结构体 | spans | 字节 |
|---|---|---|---:|
| `crates/legacy-core/src/memmap/zero_page_consumer_face.rs` | `ZeroPageConsumerFace` | `$91-$92`、`$98-$9F`、`$A0-$AF`、`$E0-$E7`、`$FA`、`$FE-$FF` | 37 |
| `crates/legacy-core/src/memmap/zero_page_union_face.rs` | `ZeroPageUnionFace` | `$97`、`$B0-$DF` | 49 |
| `crates/legacy-core/src/memmap/zero_page_reserved_face.rs` | `ZeroPageReservedFace` | `$E8-$EF`、`$F0-$F9`、`$FB` | 19 |

每个 face 照 `zero_page_extra_face.rs` / `pickup_quota_face.rs` 的既有形态：

- `pub const FACE_LEN: usize`（37/49/19）与逐段 `pub const SPAN_*: u16`；
- `pub const SYMBOLS: [(u16, &str, &str); N]`，第三列写 `constants_ram.asm:行 + 各访问点 asm 行`（指令 PC 见 §11）；
- `#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)] pub struct ...`，多字节小端；
- `decode(&[u8]) -> Self`、`encode(&self, &mut [u8])`（`assert!(len >= 0x800)` 与既有面一致）；
- `pub const SPAN_TABLE: [(u16, u16); N]` 与 `impl NesMapped` 的 `SPANS` 同源；
- 单测四件：①span 合计 = `FACE_LEN` 且两两不重叠；②每个 `SYMBOLS` 地址落在某 span 内；
  ③`decode/encode` 往返隔离（改一个字段不碰其它字节）；④越界/短切片 panic 断言。

### 6.2 字段命名（建议）

`ZeroPageConsumerFace`：

```text
door_palette_change_dir: u8
metroid_on_samus: u8
mb_status: u8
mb_qty_hits: u8              // union: 同址 death_string_id/time_bomb_counter（见 SYMBOLS）
mb_anim_brain_delay: u8
mb_anim_eye_delay: u8
mb_anim_frame_table_id: u8
mb_hi: u8
mb_is_hit: u8
mb_flash_delay: u8
skree_projectiles: [SkreeProjectile; 4]   // {die_delay,y,x,hi}
sound_routine_table_ptr: u16              // 别名 APURegisterPtr
sound_routine_ptr: u16                    // 别名 SFXDataPtr
get_sound_routine_data_ptr: u16
music_channel_base: u16
mirror_cntrl: u8
ppumask_zp: u8
ppuctrl_zp: u8
```

`ZeroPageUnionFace`：`cannon_index: u8`、`bd: [u8;48]`，外加 §4 的 `mellows()`/`title_spare()`
两个只读视图与对应 `set_*`。

`ZeroPageReservedFace`：

```text
spare_e8: u16
cntrl0_data: u8
volume_envelope_index: u8
volume_envelope_ptr: u16
spare_ee: u16
ab_status: u8
spare_f1: [u8; 9]
spare_fb: u8
```

### 6.3 注册与账本

- `memmap/mod.rs` 加三条 `pub mod zero_page_{consumer,union,reserved}_face;`；
- `memmap/nesmap.rs:257 entity_spans()` 返回值长度 **26→29**，数组末尾（`PickupQuota` 之后）加三项：
  `("ZeroPageConsumer", ZeroPageConsumerFace::SPANS)`、`("ZeroPageUnion", ZeroPageUnionFace::SPANS)`、
  `("ZeroPageReserved", ZeroPageReservedFace::SPANS)`；
- `data/status/nes_map.json` 用 §1.3 的 `nes_map_check.py --write` 重生成，不手改；
- `owner_spans` 133→144、`Undeclared` 4 条→2 条、总数 351→246（§1.3）。

### 6.4 与既有 typed 面的边界

| 既有面 | span | 与本片关系 |
|---|---|---|
| `ZeroPageFace` | `$0000-$0032` | 不重叠；`$91` 之前的 `$7A-$90` 也不在本片 |
| `EnemyAiZeroPageFace` | `$007A-$0090` | 紧邻 `$91` 之前，不重叠 |
| `PickupQuotaFace` | `$0093-$0096` | 夹在本片 `$91-$92` 与 `$97` 之间，**不重声明** |
| `ZeroPageExtraFace` | `$0034-$0079` 多段 | 不重叠 |
| `StackPageFace` | `$0108-$010F`、`$01D0-$01FF` | 不重叠；页1栈不在本片 |
| `SamusProjectileFace` | `$03D0-$03FF` | 不重叠 |
| `ObjectSlotFace` | `$0400-$04FF` + `$04E0` MB 槽 | 不重叠：`$4E0-$4EF` 是 MB 的 **En 槽**，不是零页 `$98-$9F` |

`$FC-$FD`（`ScrollY/ScrollX`）是 **Unmodeled**，不是本片的 Undeclared；不动，避免撞 `Unmodeled` 只降不升的棘轮。

## 7. 验收前置与复算命令

1. 本卡只**新增**本文件，`crates/` 零改动（同工作树里另有 4 份他人卡片遗留的未跟踪 md，
   不计入本卡）：

```console
$ git status --short
?? docs/findings/supermetroiddecomp-study.md      # #147
?? docs/findings/tas-divergence-f1575.md          # #148
?? docs/findings/undeclared-residual-plan.md      # #146
?? docs/spec/f1574-fix-plan.md                    # #151
?? docs/spec/undeclared-slice1.md                 # 本卡
$ git diff --stat -- crates/                       # （无输出 = 零改动）
```

2. 门禁：

```console
$ python3 gates/cli.py check
PASS=24 FAIL=0 SKIP=3 TOLERATED=1
```

3. 切片自检（不落位也能跑，验证 105 B、无重叠、账本算术）：

```console
$ python3 - <<'PY'
import json
d=json.load(open('data/status/nes_map.json'))
spans=[(0x91,0x92),(0x98,0x9F),(0xA0,0xAF),(0xE0,0xE7),(0xFA,0xFA),(0xFE,0xFF),
       (0x97,0x97),(0xB0,0xDF),(0xE8,0xEF),(0xF0,0xF9),(0xFB,0xFB)]
total=sum(b-a+1 for a,b in spans)
owned=set()
for s in d['owner_spans']: owned.update(range(s['start'],s['start']+s['len']))
ours=set()
for a,b in spans: ours.update(range(a,b+1))
print('spans',len(spans),'bytes',total,'overlap',len(ours&owned))
print('owner',sum(d['owner_bytes'])+total,'undeclared',d['undeclared_total']-total,
      'owner_spans',len(d['owner_spans'])+len(spans))
PY
spans 11 bytes 105 overlap 0
owner 1829 undeclared 246 owner_spans 144
```

4. 落位后（下一张实现卡）的账本复算：

```console
$ cargo run -q -p legacy-core --bin nesmap-dump >/dev/null
$ python3 tools/nes_map_check.py --list
$ python3 tools/nes_map_check.py --write --reason "Undeclared 切片一（#153）：零页 $91-$FB 消费/union/reserved 三面 105 B"
$ python3 -c "import json;d=json.load(open('data/status/nes_map.json'));print(d['owner_bytes'],len(d['owner_spans']),d['unmodeled_total'],d['undeclared_total'],d['face_total'])"
[1605, 224] 144 197 246 2272
```

期望：`owner_bytes` 和 =1829，`owner_spans=144`，`unmodeled_total=197`，`undeclared_total=246`，
`face_total=2272`；`undeclared` 只剩 `$0100-$0105`（6 B）与 `$0110-$01FF` 的 240 B（栈页空档+真栈）。

5. bank3 PC 断言（§11 的 bank3 行逐条对 ROM 原字节，期望 `ok=72 bad=0`）：

```console
$ python3 - <<'PY'
import re
rom=open('rom/Metroid (USA).nes','rb').read(); base=0x10+3*0x4000
op={'sta':0x85,'stx':0x86,'sty':0x84,'lda':0xA5,'ldx':0xA6,'ldy':0xA4,
    'inc':0xE6,'dec':0xC6,'sbc':0xE5,'adc':0x65,'eor':0x45,'lsr':0x46}
L=open('docs/spec/undeclared-slice1.md',encoding='utf-8').read().splitlines()
L=L[max(i for i,l in enumerate(L) if l.startswith('## 11.')):]
ok=bad=0
for ln in L:
    if not ln.startswith('| `$'): continue
    addr=int(ln.split('|')[1].strip().strip('`').lstrip('$'),16)
    for pc,mn,l in re.findall(r'03:([0-9A-F]{4}) ([a-z]+)\(L(\d+)\)',ln):
        off=base+(int(pc,16)-0x8000); exp=bytes([op[mn],addr])
        if rom[off:off+2]==exp: ok+=1
        else: bad+=1; print('BAD',pc,mn,l,rom[off:off+2].hex())
print('bank3 assert ok',ok,'bad',bad)
PY
bank3 assert ok 72 bad 0
```

## 8. 本片不做（交下一片）

- **S4 `$0100-$0105`（6 B）**：页 1 头，`$0100-$0105` 在 `constants_ram.asm` 里对应什么、能否 typed，
  本片不裁定；落位后它仍是 Undeclared 的第一条（6 B）。
- **S5 `$0110-$01FF` 栈页 240 B**（段 B 空档 192 B + 段 C 真栈 48 B）：`stack_page_face.rs` 的既有裁定是「段 B 零写空档不声明、段 C 真栈
  ephemeral」，本片不改，继续留在 Undeclared。
- **`$FC-$FD`**：已是 Unmodeled（`ScrollY/ScrollX`），不在本片。
- **行为**：`room_draw`/`room_load`/`sound`/`title`/`weapon` 的读写路径一行不改；`$91` 的 `$91` vs `$2B`
  地址不一致只记录（§3.1），不统一。
- **命名**：`_todo_`/spare 字段不强行起语义名；`SpareMem*` 保留 asm 名（`spare_b7` 等），
  注释里写 asm 原话「written in title, never accessed」。

## 9. 遗留假设（C 级，不得据此改名/改行为）

| id | 假设 | 为什么只是 C | 下一步 |
|---|---|---|---|
| C1 | `SpareMemB7/B8/BB/C5/C9/CB..D9` 的语义可能是标题例程的临时寄存器 | asm 注释只说「写/未使用」，没有消费点 | 若将来端口标题例程，按实际用途再命名 |
| C2 | `ABStatus` 是 AreaInit 时 A/B 按键快照，之后无人读 | 只有写点与「Never used」注释 | 等移植 AreaInit 后按用途确认 |
| C3 | `APURegisterPtr` 与 `SoundRoutineTablePtr` 同址是「同一对字节的两个视角」 | `.dw` 别名语义可证，但两名字是否在不同阶段互斥使用未证 | trace 看同一帧两名字的使用序 |
| C4 | `Mellow.attackState` bit1/bit0 的语义按注释（x/y 向） | 只有 asm 注释与使用方式，无独立单测 | 端口 Mellow AI 时按 trace 校验 |
| C5 | `$B0-$B6`/`$BE`/`$D9-$DF` 可能被未使用例程读过 | 全 SRC 具名扫描无引用；未反编译「未使用例程」全文 | 若要严格，反汇编这些例程再核 |

## 10. 证据清单（复跑指针）

- 账本：`data/status/nes_map.json`（现读数），`tools/nes_map_check.py`（重算/写账本）。
- asm 声明：`refs/m1disasm/SRC/constants_ram.asm:691-820`；结构体 `:16-33`（SkreeProjectile/Mellow）。
- asm 访问：`areas_common.asm:1617/1622/1635`；`prg3_tourian.asm`（§3.2 行号）；
  `prg7_engine.asm`（§3.3/§3.4 行号）；`prg0_title.asm`（§3.4 分支②行号）；`sound_engine.asm`（§3.5/§3.6 行号）。
- seed 旁证：`reference/seed/metroid.asm` 的 `bank07:C8CC STX $92`、`bank07:CD84 LDA $92`、
  `bank07:C8A4 STX $91`（与 asm 具名写点对应）。
- Rust 消费：`world/room_draw.rs:434/436/637/645/1703`、`world/room_load.rs:90`、
  `world/elevator.rs:420/427/897`、`samus/physics.rs:1049`、`frame/memory.rs:574-626/812-816`、
  `weapon/projectile.rs:303-330`、`enemy/skree.rs:40-44`、`sound/mod.rs:20-24/136-151/295-298`、
  `sound/music.rs:329/540/566/574-580/629-630/736-738`、`title/state.rs:78-120/136-160`、
  `title/mod.rs:748/756/877/1314/1325/1327/1748`、`title/step_glue.rs:318/353`、`render/mod.rs:19/197`、
  `frame/nmi.rs`（143 处总计，见 §3.9）。
- 既有 typed 面（边界）：`memmap/zero_page_face.rs`、`zero_page_extra_face.rs`、
  `enemy_ai_zero_page_face.rs`、`pickup_quota_face.rs`、`stack_page_face.rs`、`samus_projectile_face.rs`。

## 11. 附：m1disasm listing 的全量访问 PC（实际地址）

> 生成：`refs/m1disasm/SRC` 复制到 `/tmp`，wla-6502 加 `-i`、wlalink 加 `-i` 重汇编链接，得到含
> 「源文件行号 + bank + PC + 机器码 + 源码」的 `.lst`；下表由脚本扫描 `.lst` 的**助记符+符号操作数**产生，
> 不是从标签注释或手填。每行「全部 PC」列的是该符号在 listing 中的全部访问指令，`写/读` 计数即长度。

> 边界：`sound_engine`/`areas_common` 作为独立对象只列一份副本（bank2/bank1），bank0–5 同址；
> `enemies/skree.asm` 的生成写未进 `.lst`（`.include` 未展开），故 `$A0-$AF` 只含 `prg7` 的更新点，
> 生成点以 §3.3 的 asm 行为证据、PC 标「未映射」。

| 地址 | asm 名 | 写 | 读 | 写 PC（全部） | 读 PC（全部） |
|---|---|---:|---:|---|---|
| `$91` | `DoorPaletteChangeDir` | 3 | 2 | 07:C8A4 stx(L1925)；07:EEFC sta(L9732)；01:8CAC sta(L1635) | 01:8C92 lda(L1617)；01:8C9A eor(L1622) |
| `$92` | `MetroidOnSamus` | 3 | 3 | 07:C8CC stx(L1964)；03:A31D sta(L2199)；03:A328 sta(L2207) | 07:CD84 lda(L2983)；07:D210 lda(L3847)；07:D275 lda(L3908) |
| `$97` | `CannonIndex` | 2 | 3 | 07:C8C2 sta(L1955)；03:9B44 stx(L588) | 03:9B3C lda(L581)；03:9C0C ldx(L729)；03:9C25 ldx(L742) |
| `$98` | `MotherBrainStatus` | 13 | 8 | 07:EEC0 sta(L9694)；03:9CC1 sta(L869)；03:9D23 sta(L953)；03:9E49 sta(L1174)；03:9E75 sta(L1218)；03:9EBE sta(L1273)；03:9EE0 sta(L1305)；03:9F36 inc(L1388)；03:9F50 sta(L1418)；03:9FD3 sta(L1502)；03:9FEA sty(L1523)；03:A016 sty(L1561)；03:A225 sta(L2005) | 07:C96E lda(L2068)；07:CEA6 lda(L3219)；03:9BB0 lda(L670)；03:9CAC lda(L853)；03:9DD4 lda(L1092)；03:9E5F ldy(L1201)；03:9EB5 ldy(L1263)；03:A17A lda(L1889) |
| `$99` | `MotherBrainQtyHits` | 2 | 3 | 03:9FF9 inc(L1538)；03:A221 sta(L2002) | 03:9FFB lda(L1540)；03:A028 sbc(L1581)；03:A038 sbc(L1600) |
| `$99` | `MotherBrainDeathStringID` | 2 | 2 | 03:9E64 sty(L1206)；03:9EC6 inc(L1279) | 03:9EC4 ldy(L1278)；03:A072 ldy(L1650) |
| `$99` | `MotherBrainTimeBombCounter` | 3 | 1 | 07:EEC4 sta(L9697)；03:9EE4 sta(L1309)；03:9F33 inc(L1384) | 03:9F02 lda(L1344) |
| `$9A` | `MotherBrainAnimBrainDelay` | 3 | 0 | 03:9D36 sta(L965)；03:A01B dec(L1569)；03:A02B sta(L1583) | — |
| `$9A` | `MotherBrainDeathInstrID` | 3 | 1 | 03:9E91 inc(L1238)；03:9EBA sty(L1270)；03:A084 dec(L1664) | 03:A07A adc(L1655) |
| `$9B` | `MotherBrainAnimEyeDelay` | 3 | 3 | 03:9D38 sta(L966)；03:A02E dec(L1590)；03:A03E sta(L1603) | 03:A030 lda(L1592)；03:A03C eor(L1602)；03:A05F lda(L1627) |
| `$9C` | `MotherBrainAnimFrameTableID` | 1 | 1 | 03:A023 sta(L1576) | 03:A054 ldy(L1620) |
| `$9D` | `MotherBrainHi` | 1 | 9 | 03:9D28 sta(L956) | 03:9CB8 lda(L862)；03:9DF5 eor(L1113)；03:9F1B lda(L1365)；03:9F5F lda(L1427)；03:9F85 lda(L1458)；03:9FB0 lda(L1478)；03:9FDF lda(L1516)；03:A045 lda(L1613)；03:A08D lda(L1673) |
| `$9E` | `MotherBrainIsHit` | 2 | 1 | 03:9E33 sta(L1151)；03:A15A sta(L1854) | 03:9FED lda(L1530) |
| `$9F` | `MotherBrainFlashDelay` | 5 | 1 | 03:9E43 dec(L1168)；03:9E79 sta(L1221)；03:9EC2 sta(L1276)；03:9ED3 lsr(L1294)；03:A018 sta(L1562) | 03:9E4B lda(L1177) |
| `$A0` | `SkreeProjectiles` | 5 | 5 | 07:FBF0 dec(L12354)；07:FC12 sta(L12386)；07:FC19 sta(L12390)；07:FC22 sta(L12395)；07:FC5A sta(L12436) | 07:FBEC lda(L12352)；07:FBFF lda(L12369)；07:FC03 lda(L12372)；07:FC07 lda(L12375)；07:FC27 lda(L12398) |
| `$B0` | `Mellows` | 19 | 19 | 07:ECCD sta(L9268)；07:EE8F sta(L9657)；07:EE93 sta(L9660)；07:EE98 sta(L9663)；07:EE9C sta(L9666)；07:F2C7 sta(L10557)；07:FC8C sta(L12472)；07:FCBC sta(L12505)；07:FCD3 sta(L12522)；07:FCEB inc(L12546)；07:FCF6 sta(L12553)；07:FD05 sta(L12567)；07:FD0A sta(L12574)；07:FD1E sta(L12595)；07:FD22 sta(L12597)；07:FD6E sta(L12659)；07:FD75 sta(L12662)；07:FD7E sta(L12666)；07:FD8C sta(L12678) | 07:ECC6 eor(L9264)；07:EE86 lda(L9649)；07:F03D lda(L10069)；07:F19A lda(L10294)；07:F19E lda(L10296)；07:F1A2 lda(L10298)；07:F2BF lda(L10553)；07:FC88 lda(L12470)；07:FC98 lda(L12484)；07:FCC4 lda(L12512)；07:FCD7 lda(L12528)；07:FCE3 lda(L12539)；07:FCF2 lda(L12551)；07:FCFD lda(L12563)；07:FD11 sbc(L12580)；07:FD5F lda(L12649)；07:FD63 lda(L12651)；07:FD67 lda(L12653)；07:FD84 lda(L12672) |
| `$B0` | `SpareMemB0` | 0 | 0 | — | — |
| `$B7` | `SpareMemB7` | 3 | 1 | 00:8012 sty(L40)；00:808E sty(L120)；00:82BC sty(L569) | 00:828E lda(L536) |
| `$B8` | `SpareMemB8` | 3 | 1 | 00:8014 sty(L41)；00:8090 sty(L121)；00:82BE sty(L570) | 00:8292 lda(L538) |
| `$BB` | `SpareMemBB` | 3 | 0 | 00:8010 sty(L39)；00:81F0 sta(L419)；00:82A9 sta(L555) | — |
| `$BC` | `CrossMsl0to3SlowDelay` | 2 | 1 | 00:8176 sta(L320)；00:8902 dec(L1085) | 00:88FE lda(L1082) |
| `$BD` | `CrossMsl4to7SpawnDelay` | 2 | 1 | 00:8899 sta(L972)；00:894B dec(L1125) | 00:8947 lda(L1122) |
| `$BE` | `SpareMemBE` | 0 | 0 | — | — |
| `$BF` | `SecondCrosshairSprites` | 2 | 1 | 00:817A sta(L323)；00:81A1 inc(L356) | 00:819D cmp(L353) |
| `$C0` | `FlashScreen` | 3 | 2 | 00:81A5 sta(L360)；00:81BD sta(L377)；00:8AB4 sta(L1396) | 00:8182 lda(L334)；00:81D1 lda(L397) |
| `$C1` | `PaletteDataIndex` | 5 | 3 | 00:8092 sty(L122)；00:8104 sta(L221)；00:8113 sta(L234)；00:82C0 sty(L571)；00:8A97 inc(L1367) | 00:810F lda(L232)；00:811C lda(L240)；00:8A8C ldy(L1361) |
| `$C2` | `ScreenFlashPaletteIndex` | 4 | 1 | 00:8094 sty(L123)；00:82C2 sty(L572)；00:8AB2 sta(L1395)；00:8ABA inc(L1402) | 00:8AA7 ldy(L1389) |
| `$C3` | `IntroStarOffset` | 3 | 1 | 00:8096 sty(L124)；00:82C4 sty(L573)；00:8AEB inc(L1463) | 00:8ADB lda(L1452) |
| `$C4` | `FadeDataIndex` | 6 | 4 | 00:8098 sty(L125)；00:823C sta(L466)；00:8255 sta(L485)；00:8275 sta(L512)；00:82C6 sty(L574)；00:8B6A inc(L1521) | 00:8169 lda(L311)；00:824D lda(L480)；00:826D lda(L507)；00:8B5F ldy(L1514) |
| `$C5` | `SpareMemC5` | 1 | 0 | 00:80E8 sta(L198) | — |
| `$C6` | `CrossExplodeLengthIndex` | 3 | 1 | 00:81A9 sta(L363)；00:81C4 sta(L382)；00:89A7 inc(L1206) | 00:897A ldy(L1167) |
| `$C7` | `IsUpdatingCrossExplode` | 3 | 1 | 00:81A3 sta(L358)；00:81BB sta(L375)；00:8984 sta(L1175) | 00:8976 lda(L1163) |
| `$C8` | `SpriteLoadPending` | 2 | 1 | 00:98AB sta(L3464)；00:98BD sta(L3480) | 00:9890 lda(L3442) |
| `$C9` | `SpareMemC9` | 4 | 0 | 00:806C sta(L95)；00:8088 sty(L117)；00:8227 sta(L448)；00:8240 sta(L468) | — |
| `$CB` | `SpareMemCB` | 4 | 0 | 00:806A sta(L94)；00:8086 sty(L116)；00:8229 sta(L449)；00:8279 sta(L514) | — |
| `$CC` | `SpareMemCC` | 2 | 0 | 00:8075 sty(L107)；00:82D6 sty(L583) | — |
| `$CD` | `SpareMemCD` | 2 | 0 | 00:807F sty(L113)；00:82C8 sty(L575) | — |
| `$CE` | `SpareMemCE` | 2 | 0 | 00:8078 sty(L109)；00:82D3 sty(L581) | — |
| `$CF` | `SpareMemCF` | 2 | 0 | 00:8073 sty(L106)；00:82D8 sty(L584) | — |
| `$D0` | `SpareMemD0` | 1 | 0 | 00:807D sty(L112) | — |
| `$D1` | `SpareMemD1` | 2 | 0 | 00:800E sty(L38)；00:807A sty(L110) | — |
| `$D2` | `SpareMemD2` | 2 | 0 | 00:829A sta(L542)；00:82A7 sta(L554) | — |
| `$D3` | `SpareMemD3` | 1 | 0 | 00:8081 sty(L114) | — |
| `$D7` | `SpareMemD7` | 2 | 0 | 00:80F4 sta(L207)；00:82D0 sty(L579) | — |
| `$D8` | `IntroMusicRestart` | 3 | 1 | 00:808C sta(L119)；00:82E7 sta(L595)；00:82EA dec(L601) | 00:82DC lda(L588) |
| `$D9` | `SpareMemD9` | 0 | 0 | — | — |
| `$E0` | `APURegisterPtr` | 3 | 0 | 02:B376 sta(L315)；02:B37A sta(L318)；02:B386 sta(L331) | — |
| `$E0` | `SoundRoutineTablePtr` | 1 | 2 | 02:B4CA sta(L574) | 02:B4EF lda(L611)；02:B4F4 lda(L614) |
| `$E2` | `SFXDataPtr` | 2 | 1 | 02:B37C sty(L321)；02:B380 sta(L324) | 02:B384 lda(L330) |
| `$E2` | `SoundRoutinePtr` | 2 | 0 | 02:B4F1 sta(L612)；02:B4F6 sta(L615) | — |
| `$E4` | `GetSoundRoutineDataPtr` | 2 | 2 | 02:B4C0 stx(L565)；02:B4C4 sty(L567) | 02:B4C8 lda(L573)；02:B4D3 lda(L580) |
| `$E6` | `MusicChannelBase` | 2 | 2 | 02:BAC8 sta(L1793)；02:BACD sta(L1795) | 02:BAE2 lda(L1814)；02:BB3D lda(L1891) |
| `$E8` | `SpareMemE8` | 0 | 0 | — | — |
| `$EA` | `Cntrl0Data` | 4 | 3 | 02:BA6B sta(L1689)；02:BB61 sta(L1927)；02:BB6A sta(L1934)；02:BB71 sta(L1940) | 02:BA7A ora(L1704)；02:BB8C lda(L1960)；02:BB91 lda(L1964) |
| `$EB` | `VolumeEnvelopeIndex` | 2 | 0 | 02:BA46 sta(L1660)；02:BA54 dec(L1672) | — |
| `$EC` | `VolumeEnvelopePtr` | 2 | 1 | 02:BA5F sta(L1682)；02:BA64 sta(L1684) | 02:BA69 lda(L1688) |
| `$EE` | `SpareMemEE` | 0 | 0 | — | — |
| `$F0` | `ABStatus` | 2 | 0 | 07:C813 sta(L1836)；00:80D2 sta(L185) | — |
| `$F1` | `SpareMemF1` | 0 | 0 | — | — |
| `$FA` | `MirrorCntrl` | 5 | 4 | 07:C097 sta(L169)；07:C908 sty(L2003)；07:D816 sta(L4869)；07:D96E sta(L5112)；07:E244 sta(L7065) | 07:C457 lda(L1156)；07:C4D9 lda(L1285)；07:D812 lda(L4867)；07:E258 lda(L7091) |
| `$FB` | `SpareMemFB` | 0 | 0 | — | — |
| `$FE` | `PPUMASK_ZP` | 2 | 5 | 07:C093 sta(L165)；07:C43D sta(L1131) | 07:C439 lda(L1125)；07:C447 lda(L1144)；07:C452 lda(L1154)；07:C45D lda(L1167)；07:C477 lda(L1188) |
| `$FF` | `PPUCTRL_ZP` | 17 | 34 | 07:C08F sta(L157)；07:C17C sta(L404)；07:C324 sta(L879)；07:C468 sta(L1174)；07:C472 sta(L1185)；07:C484 sta(L1199)；07:C7C8 sta(L1775)；07:C80B sta(L1832)；07:C883 sta(L1905)；07:E9BB sta(L8592)；00:801A sta(L45)；00:80EE sta(L202)；00:80FD sta(L215)；00:8232 sta(L458)；00:82B9 sta(L566)；00:90AC sta(L2327)；00:9C42 sta(L4028) | 07:C178 lda(L402)；07:C319 lda(L873)；07:C44D lda(L1152)；07:C464 lda(L1172)；07:C46E lda(L1182)；07:C47D lda(L1193)；07:C48E lda(L1209)；07:C7C4 lda(L1773)；07:C807 lda(L1830)；07:C87F lda(L1903)；07:C919 lda(L2013)；07:DC3C lda(L5742)；07:DFFA eor(L6528)；07:E01E eor(L6574)；07:E9B7 lda(L8590)；07:EB85 lda(L9005)；07:EC93 lda(L9227)；07:F17F eor(L10276)；07:F193 eor(L10288)；07:F6F1 eor(L11375)；07:F720 eor(L11426)；01:8566 eor(L1296)；01:8B2A lda(L1339)；01:8B41 lda(L1356)；03:9C62 eor(L785)；03:9D88 lda(L1037)；00:8016 lda(L43)；00:80EA lda(L200)；00:80F9 lda(L213)；00:822E lda(L456)；00:82B5 lda(L564)；00:88A0 cmp(L982)；00:90A8 lda(L2325)；00:9C3E lda(L4026) |

> **计数口径**：`写/读` 只计**真正访问该字节**的指令。4 处 `cpx #expr` 是「把符号地址当立即数常量」，
> 不读 RAM，已从读计数剔除、单列如下：`07:C1DB cpx #SoundRoutineTablePtr`(L501)、
> `07:C830 cpx #(SoundRoutineTablePtr-1)-SpareMem7A`(L1860)、
> `07:C8BE cpx #(SoundRoutineTablePtr-1)-CannonIndex`(L1952)；最后一条在 `$97` 与 `$E0` 两行各被引用一次。
> 同理，`$A0`/`$B0` 行的 `(ptr),y` 是间接寻址读/写，计入对应字段。

复跑：

```bash
rm -rf /tmp/m1lst && mkdir -p /tmp/m1lst/out && cp -r refs/m1disasm/SRC /tmp/m1lst/SRC
B=$PWD/tools/wla-dx-src/build/binaries; cd /tmp/m1lst
for b in prg0_title prg1_brinstar prg2_norfair prg3_tourian prg4_kraid prg5_ridley prg6_graphics prg7_engine; do
  $B/wla-6502 -i -h -w -D BUILDTARGET="NES_NTSC" -o out/$b.o -I SRC SRC/$b.asm; done
$B/wlalink -i -C -S SRC/linkfile out/M1_NES_NTSC.nes
grep -n "sta MotherBrainStatus" SRC/prg3_tourian.lst   # L<行号> bank PC 机器码 源码
```
