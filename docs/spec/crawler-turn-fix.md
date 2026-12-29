# Crawler 转角最小修复规格：Metatile 判定与帧内顺序

> 状态：草案（#575 交付）。
> 结论先说：**当前没有合法的转角分支变更能让槽 4 的 Y 终点从 `0x3F` 到 `0x41`。**
> ROM 三条转角例程的 metatile 判定与 Rust 现实现逐项等价；#574 已用 70 帧实测把
> 「转角分支」压到 **0px**，2px 差来自 `$2D FrameCount`/刷新历史。本文件给出
> 可复核的地址、判定顺序与「不改」的可证伪判据。

## 0. 范围与证据

- 样本：Brinstar `Room17`（`$5A=0x17`），槽 4（`x=0x40`）Crawler，f510–f579。
- ROM 源：`refs/m1disasm/SRC/enemies/crawler.asm`（逐行；以下行号即该文件）、
  `refs/m1disasm/SRC/areas_common.asm`（`$8048` 表与 `EnemyMoveOnePixel*`）、
  `refs/m1disasm/SRC/prg7_engine.asm`（`EnemyCheckMoveDown` 等）。
- Rust 源：`crates/legacy-core/src/enemy/crawler.rs`、`enemy/motion.rs`、`enemy/movement.rs`。
- 复跑：#574 的 `docs/findings/crawler-turn.md` §2 逐帧表；本文件只补 metatile 链的
  指令级地址，不重复那张表。

## 1. ROM 三条转角例程的地址与读的 Metatile 偏移

### 1.1 地址

| 例程 | Brinstar bank1 | 说明 |
|---|---|---|
| `CrawlerAIRoutine` | `01:9A4C` | 主 AI；`@move` 在 :66-68 |
| `CrawlerFlipDirection` | `01:9ABD`（由 :141 分支进入；标签在 :150） | 只 `data05 ^= $01` |
| `CrawlerInsideCornerCheck` | `01:9AA8` | 读上一步移动的 **carry** 与 `$00` |
| `CrawlerOutsideCornerCheck` | `01:9AC6` | 用**下一朝向**再试走一步 |
| `CrawlerOutsideCornerGetNextOrientation` | `01:9ADA` | 返回 `(data0A+1)&3` |
| `JumpByRTSToMovementRoutine` | `01:9AE2` | `Y=(data0A*2+data05.bit0)*2` 查 `$8048` |
| `CrawlerMovementRoutinesTable` | `$8048`（areas_common.asm:98） | 8 个 `-1` 地址 |

Rust 对应：`crawler.rs::crawler_ai`（入口 :41）、`crawler_outside_corner_check`（:157）、
`crawler_reorient_sprite`（:184）；`motion.rs::enemy_move_one_pixel_down`（:580）。

### 1.2 转角本身不直接读 Metatile

`CrawlerInsideCornerCheck` / `OutsideCornerCheck` **不自己写 tile 地址**：它们读的是
`EnemyMoveOnePixel*` 的返回值（进位 / `$00`）。真正的 metatile 读取只在
`EnemyMoveOnePixel*` 里，且只在「边界落在 8px 块界」时才发生：

```text
EnemyMoveOnePixelDown (areas_common.asm:1066 $844B)
  y = Ens.0.y,x
  if ((y + radiusY) & 7) != 0:        ; 不在块界
      carry = 1 (默认不撞)             ; :1070-1076 `sec / bne @endIf_A`
  else:
      carry = EnemyCheckMoveDown(x)    ; :1075
  $00 = 0                             ; :1079-1081 `ldy #0 / sty $00`
  if carry == 0: return carry=0       ; 瓦撞（$00 保持 0）
  $00 = 1                             ; :1084 `inc $00`（移动进行/边界回滚）
  y' = y + 1; Ens.0.y = y'
  if y' == SCRN_VY-1 ($EF): 回滚 + $00=1 + 失败
  if y' + radiusY == $EF:   回滚 + 失败
  jumpDsplcmnt -= 1（data05.bit7 清时）
  return carry=1
```

### 1.3 `EnemyCheckMoveDown` 的 tile 偏移（`prg7_engine.asm:8114 $E77B`）

```text
EnemyCheckMoveDown(x):
  distY = 0 - radiusY            ; A=$00 - radiusY，两位补码
  distX = radiusX
  n     = GetNumBlocksToCheck(radiusX, x) ; $E8CE：左余块 + 跨块数 + 右余块
  (row, hi0) = CalculateFirstBGCollisionPoint(y, distY, hi, ScrollDir)
      # 下查：row = y - distY = y + radiusY
      # row >= $F0 ⇒ row += $10，ScrollDir.bit1==0 时 hi ^= $01
  (col, hi1) = CalculateFirstBGCollisionPointX(x, distX, hi0, ScrollDir)
      # col = x - radiusX；借位且 ScrollDir.bit1!=0 才换 hi
  for i in 0..n:
      tile = ReadRoomRAM(MakeRoomRAMPtr(row, col, hi1))
      # MakeRoomRAMPtr $E96A：$6xxx 指针 = $6000
      #   + ((row & $F8) << 2) + (col >> 3) + (hi & 1)<<2
      if tile 固实（$4E；Brinstar <$80；其余区 <$70；$80-$9F 对非弹）
          return carry=0
      row += 0             ; Temp06_NextPointYOffset=0（垂直查）
      col += 8             ; Temp07_NextPointXOffset=8
      # CalculateNextBGCollisionPoint：col 越过 $FF 且 ScrollDir.bit1==0 ⇒ hi ^=1
  return carry=1
```

关键点：**下查的起点是 `y+radiusY`，不是 `y`；列起点是 `x-radiusX`，跨块才 +8；
读的 page 是 `EnsExtra.hi bit0`（经 `MakeRoomRAMPtr` 变成 room RAM 的 bit2）。**

### 1.4 三条转角的判定顺序（`crawler.asm:4-70`）

```text
CrawlerAIRoutine:
  gate = ShouldCrawlerMove(x)          ; 07:F852；gate==0 ⇒ @exit
  if preAI == Resting  → 出口
  if preAI == Explode  → 出口
  if EnsExtra.status == Explode → @exit
  if data0A&3 == 1 && y == $E4:         ; Brinstar/Kraid；Norfair/Ridley=$EB
      FlipDirection; data0A=3; goto @afterLavaTurnAround
@move:
  ok = JumpByRTSToMovementRoutine()     ; 走一步；同时写 $00（0=瓦撞 1=边界/进行）
  InsideCornerCheck(ok)                 ; 仅 ok==0 时生效； carries
@afterLavaTurnAround:
  OutsideCornerCheck()                  ; 恒跑（包括上一步成功）
  UpdateEnemyAnim(3)
  UpdateEnemyCommon_noMoveNoAnim()
```

`InsideCornerCheck`：

```text
if carry==1: return                    ; 移动成功，不处理
if $00 != 0: data05 ^= 1               ; 边界/wrap：翻水平朝向
else:
    data0A = (data0A - 1) & 3          ; 瓦撞：贴墙内角
    CrawlerReorientSprite()
```

`OutsideCornerCheck`：

```text
next = (data0A + 1) & 3
carry = JumpByRTSToMovementRoutine(next) ; 用 next 朝向真的试走一步
if carry==1:
    data0A = next                      ; 外角：贴下一面墙
    CrawlerReorientSprite()
# carry==0：移动例程已回滚，不改 data0A
```

## 2. Rust 现实现与 ROM 的差

| 项 | ROM | Rust | 差 |
|---|---|---|---|
| tile 起点 Y | `y+radiusY`（下查） | `first_bg_point_y(pos_y, 0-ry, ...)` = `y+ry` | 无 |
| tile 起点 X | `x-radiusX` | `enemy_check_move_down` → `enemy_check_move_vertical` 的 `distX=rx` | 无 |
| 跨块 +8 | `Temp07=8`，Y 步 0 | `next_point_x(col, 8)`，Y 步 0 | 无 |
| 读 page | `hi bit0`→`MakeRoomRAMPtr` bit2 | `room_ram::Room::addr(y,x,hi&1?4:0)` | 无（同址） |
| 只在 8px 块界查 | `(y+ry)&7==0` | `if y.wrapping_add(ry)&7==0` | 无 |
| 内角成功返回 | `bcs RTS` | `if !ok {}` 外 | 等价（仅调用形态） |
| 内角 `$00` 语义 | 0=瓦撞 / 1=边界 | `enemy_move_one_pixel_*` 失败写 0、边界/进行写 1 | 无 |
| 外角顺序 | 内角之后**恒跑** | `crawler_outside_corner_check` **恒跑** | 无 |
| 下查速度 | `speedY=$00`（Crawler 走一像素例程） | 不走 `ApplySpeedToPosition`；写 `$8483 Y+1` | 无（#574） |

Rust 侧只存在**代码形态差异**：`crawler_ai` 把内角处理内联在 `if !ok` 中，ROM 是
`jsr InsideCornerCheck` 后由 `bcs` 早退；两者在 carry/`$00` 上等价，**不是行为差**。

## 3. 最小变更规格

### 3.1 结论：无合法变更

若只动 `crawler_ai` / `crawler_outside_corner_check` / `crawler_reorient_sprite`：

- 改判定顺序 → 与 ROM 相反，会改变成功/失败径，**禁止**；
- 改 tile 起点/跨度 → #574 已证 70 帧 `data0A`、`data05.bit0` 恒定，转角事件 **0 次**，
  改这些不会减少 2px；
- 在转角内补 `FC` 偏移/帧号判断 → 直接违反「禁帧号特判」。

故 **最小变更 = 不改转角代码**。这不是「暂不修」，而是 ROM 证据表明此分支无差可修。

### 3.2 若必须给伪代码：只允许等价重构

```text
fn crawler_ai(...):
    ...
    let ok = jump_by_rts_to_movement_routine(mem, x, orientation, direction);
    if !ok { inside_corner_check(mem, x); }   // 等价于 ROM 的 bcs RTS
    outside_corner_check(mem, x);              // 恒跑，保持 ROM 顺序
    update_enemy_anim(mem, x, 3);
    update_enemy_common_no_move_no_anim(mem, x);
```

该重构**不改变任何读写**；不得把 `outside_corner_check` 放进 `if !ok`（ROM 成功也跑）。

### 3.3 真正的前置

`crawler_move_gate` 吃 `FrameCount`；Rust 当前 `$2D` 与 emu 差 `0x0B`（#574），
gate 的 6/8 帧相位因此错开。要让槽 4 终点 Y 到 `0x41`，先对齐 `$2D` 的来源/刷新
历史（`frame/tick.rs:365`），再复跑 70 帧。转角分支不是这 2px 的杠杆。

## 4. 可证伪预测

- P1（转角唯一性）：只做 §3.2 的等价重构，f510–f579 槽 4 的 `Y`、`data0A`、
  `data05.bit0`、`$2D` 逐帧不变；槽 5 也不变。若任一字节变，重构不等价。
- P2（终点不可达）：只改转角、不动 `$2D`/gate，槽 4 终点仍是 `0x3F`。**若变成 `0x41`，
  说明还有未记录的 `$2D`/更新时间变化，本文件的「0px」结论被推翻。**
- P3（metatile 归因）：在 f514 同帧读槽 4 的 `(y+ry, x-rx)` 起始 tile 与 8px 跨列 tile；
  若 ROM/Rust 的 tile 读值和 `$00/carry` 不同，则 P2 的「转角无差」需重开；若相同，
  转角分支可关闭。
- P4（gate 对照）：把同一 f510–f579 的 `FrameCount` 序列喂给
  `crawler_move_gate(x=0x40, fc)`，打印 `gate==0` 的帧；与 emu 的停步帧比较。若停步
  帧错位，支持 §3.3，不支持转角修复。

## 5. 未定与边界

- **未定**：f514 那一步前，槽 4 的 `$00/carry` 具体值没有插桩直读；本文件按 #574 的
  逐帧转角事件（0 次）推定「无转角差」。升 A 探针：在 `enemy/motion.rs:580` 入口/出口
  打 `(f, slot, ok, $00, y)`，与 ROM 同帧 `$00` 对照。
- 不在本卡：`FrameCount` 对齐、`CrawlerAIRoutine` gate 公式以外的敌 AI、`$0440`
  的直接改写。
- 写面：本文件；`crates/` 零改动。
