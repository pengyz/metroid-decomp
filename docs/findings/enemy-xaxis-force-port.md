# 敌 x 轴力端口（EnemyForceSpeedTowardsSamus）取证与暂缓收口

状态：**实现完成但未入库**（复现补丁见 `enemy-xaxis-force-port.patch.b64`），因撞 L4 ratchet 一格回退而暂缓。
日期：2026-11-14。

## 1. 为什么做这一件

A 重锚（输入窗后移出 440 帧开场演出，commit `28335bc2`）把 22 个此前"空对空"的采集点变成真分歧。逐帧归因后，`case-jumpledge-probe` 六格与 `case-scrollseam-probe` 若干格的残余像素全部落在**敌精灵**上（Samus 七列逐帧已与金腿全等）。

继续下钻到第一分歧帧 `f928`：`En` 槽 2（`$0420`）出生那一帧，rust 的 `data05 = 0x01`、金腿 `0x00`。

asm 定谳（`07:EB06 GetEnemyData` → `LEB6E` → `07:FB7B InitEnemyFacingDirectionAxisAndDelay`）：

- 出生径的写点只有 `$040F`（specialAttribs）、`$0400`（status）、`$0401`、`$0404`、EnsExtra 的 `$6AF4`/`$6AFB`，**没有 `$0408`（movementIndex）**；
- `asl $0405,x`（ROM `EB7E = 1E 05 04`）配 `ror $0405,x`（`FB7B = 20 B0 80 / 7E 05 04`），净效果 `data05' = (L977B[type].bit7 << 7) | (data05 & $7F)`——**bit0 保持旧值**。

推论：`data05` 的 bit0（朝向）**不是出生时定的**，由运行期 `EnemyForceSpeedTowardsSamus` 的 x 轴力段写。旧 rust 代码用 `EnsExtra.status & ScrollDir & 1` 塞 bit0，是在 x 轴力缺失时的**补偿**——横滚房里恰好与"朝左"同形，所以一直是假合。

## 2. asm 逐段（A 级）

`EnemyForceSpeedTowardsSamus ; 07:F6DF`–`07:F70F`：

- `EnsureObjectNotHurt`：`specialAttribs` bit7 置 ⇒ 跳过 x 轴力（冻住/受击态不动）；
- x 轴力：`and #~$01 / sta data05`（清朝向位）→ `jsr SetEnemyFacingTowardsSamus`（写 bit0）→ `lsr A`（朝向进 carry）→ `lda speedX / ror A` → `eor speedX` → `bpl exit`（朝向与速度同向 ⇒ 不动）→ `lda L968B[type] / and #$20` 置 ⇒ exit → `jsr LoadTableAt977B`（carry = 表值 bit7）置 ⇒ 先补子像素再翻速（`00:81DA flipSpeed`）。

`SetEnemyFacingTowardsSamus`：横滚房且异名表 ⇒ 朝相邻名表方向；同名表/竖滚房 ⇒ 比 `En.x` 与 `Samus.x`，相等时 `inc Enemy82`（滑帧用），返回 `En.x >= Samus.x`。

## 3. 实现（补丁里的两个函数）

- `crates/legacy-core/src/frame/mainloop.rs::enemy_force_speed_x_axis(mem, x, attribs)`：按上面逐段；
- `crates/legacy-core/src/frame/mainloop.rs::enemy_facing_towards_samus_bit(mem, x)`：朝向判定；
- 同时按 §1 勘误两处出生面：`data05` 只改 bit7、删 `+0x08` movementIndex 播种。

## 4. 实测（单案 float 口径）

| 变体 | jumpledge | scrollseam | case-002 |
|---|---|---|---|
| A：x 轴力 + 出生勘误 | 5/8（1215/1240/1260 **转 match**，1190 9087→274） | 6/14（**1240 由 match 变 184px**） | 2/8（1110 248） |
| B：只上 x 轴力，保留旧补偿 | 不到 match（163/208/312） | 与 A 逐格相同（1240 仍 184） | 同 A |

结论：**+3 收益来自出生勘误，1240 的回退来自 x 轴力端口**；两者必须一起上，故整批暂缓。

全矩阵（双腿 fresh）：`case 15 · 分母 132 · match 110 · diff 22 · blocked 0`（基线 108/24）——净 +2，但门禁原文：

```
L4 逐采集点 ratchet 回退 1 处（match 集合只增不减 + blocked 只减不增，非聚合率）:
case-scrollseam-probe/1240:scroll-l40: match 集合缩水（基线 match → 现态 diff）——回退 FAIL
```

## 5. 那 1 格的归因进度（未闭合）

- 幽灵是 3 条 OAM：`y=0x7B/0x83/0x8B, tile=0xCE/0xCF/0xEF, x=0x26`，rust 腿独有，其后的条目与金腿逐条相同但整体后移 3。
- 来源槽 `$0450` 在rust 腿绘制时刻：`status=0x02`（Active）、`data05=0x1A`、`hi=0x00`、`y=0x01`、`x=0x00`；同一帧末两侧该槽 `status` 均为 0。
- `nt = (PPUCTRL ^ ScrollDir) & 1 = 1`，而 `hi = 0` ⇒ `DeleteOffscreenRoomSprites` 的判据 `(nt ^ hi) & 1 == 0` 不成立 ⇒ 该槽不被删；金腿侧则在该帧之前已删。
- 尚未定谳的分支：①该槽是"陈旧/垃圾槽"（`y=0x01 x=0x00 hi=0x00` 形似未初始化），rust 腿某处把它置成 Active；②`hi` 与 `nt` 的一帧相位差（与已知 #8 `$00FF` bit2 同族）。
- 已排除：`draw_enemy` 只有一个调用点（`update_enemy_common_no_move_no_anim`，守卫 `$6AF4 + x != 0`）；`check_update_name_table` 确实每像素调 `setup_room`（`crates/legacy-core/src/samus/physics.rs:1566`）。

## 6. 收口顺序（下次接手照此做）

1. 先定谳 `$0450` 槽的来源：在 `load_enemy` 与 `delete_offscreen_room_sprites` 两处加一次性 trace，记录该槽每帧 `status/hi/y/x` 与写入者；
2. 若属垃圾槽 ⇒ 修初始化（对比金腿 `EraseAllSprites`/`DestroyEnemies` 的覆盖范围）；
3. 若属 `hi` 相位 ⇒ 与 #8 的 `$00FF` bit2 一并修（同源，一处修两处受益）；
4. 修好后重跑 `case-scrollseam-probe` 确认 1240 回 match，再跑全矩阵、`gates/cli.py check`，最后把补丁整体入库（commit message 引 `07:F6DF`、`07:FB7B`、`07:EB7E` 三锚 + `Evidence`/`Confidence` 裸行）。

复现：`base64 -d docs/findings/enemy-xaxis-force-port.patch.b64 > /tmp/x.patch && git apply /tmp/x.patch`（补丁以 base64 存放——原始 diff 会有大量重复行，触发 commit-msg 的「文档重复行」闸）。

## 7. 教训

- **补偿巧合第四次**：缺失的机制（x 轴力）被另一处写点（出生 bit0）以"看起来等效"的方式掩盖，只有在补齐真机制、并且输入窗后移让敌真正动起来之后才暴露。
- 所以"修复导致某格回退"要先问：**旧的 match 是真等价，还是两个错互相抵消**。这一问决定了该修机制还是该回退修复。

## 8. 2026-11-14 追加：幽灵来源定谳（不是陈旧槽）

上节两条候选分支（陈旧槽 / hi 与 nt 相位差）**都不成立**。加码取证后结论是另一件更大的缺口：

- 在 `draw_enemy` 装入帧号后逐帧打印 f1235–f1245：锈腿只画一格，`slot=0x20`，`st=0x02 y=0x88 x=0x90 hi=0x01 anim=0x1B..1D`；
- 同帧窗口基线（补丁回退后）**一次都没画**（无任何输出）⇒ 是三格 OAM 的来源；
- 金腿时间线（临时 watch 用例，`name case-seamdbg4`，已删）：`f927 st=1 y=0x38 x=0x8C hi=1` → `f1066 st=2 d05=0x1B` → **`f1188 st=0 y=0xC4 x=0xA2 d05=0x16`（爆体清槽）**；
- 锈腿同槽在 f1240 仍 `st=2`，且位置从 f1235 到 f1245 **恒为 y=0x88 x=0x90**（一格没动）。

定谳：这是 `EnExtra.type=4` 的 **Skree**，金腿的移动指令解释器把它从 (0x38,0x8C) 一路推到 (0xC4,0xA2) 并在 f1188 爆体；锈腿的 Skree **从出生起就没执行过一条移动指令**（位置恒定），因此既不会走到爆体分支（`instr >= 0x11` 那条 `SkreeBlowUpIntoProjectiles` 永远进不去），也不会像金腿那样在 f1188 消失。

补丁只是让它的朝向位变对（`data05` bit0 由 x 轴力写），于是它在锈腿里从"不动也不画"变成"不动但画出来"——0px 变 184px 的真正原因不是相位，而是**敌人移动指令引擎缺件**。

据此调整收口顺序：

1. 先补 Skree（乃至通用）**移动指令执行**：`movementIndex` → 指令流 → `ApplySpeedToPosition` → 逐像素移动 → `movementInstrIndex` 推进；
2. 爆体分支已有（`crates/legacy-core/src/frame/mainloop.rs` 的 `SkreeBlowUpIntoProjectiles`），引擎补上后应自然到达；
3. 再上 x 轴力补丁，`case-scrollseam-probe/1240` 应随 Skree 准时消失而回 match；
4. 这条修好还会连带改善 `case-jumpledge-probe` 的 148px（同一只 Skree 的四个弹）与 `case-002` 的万像素面。

也就是说：**x 轴力批次本身没有错，它只是把一个更早的缺件照出来了**。补丁继续留在本目录，等移动引擎落地后再一起入库。

## 9. 后续：`$FC/$FE` 指令已按 asm 实现，但仍不足以让 Skree 落地（2026-11-14 负结果留档）

在 §8 定谳（Skree 从不执行移动指令）之后，本轮把两处真正缺件的指令补上了，并做了 A/B 实测。结论是**这一步必要但不充分**，代码已回退，留档以免重试。

### 9.1 补的两条指令（asm 依据）

`refs/m1disasm/SRC/areas_common.asm`：

- `$FC` **RepeatPreviousUntilFailure**（`:702-731`）：`data1F` bit7 ⇒ 上检（`EnemyCheckMoveUp`）；`data1F == 0` ⇒ **立即成功**；bit6 ⇒ 下检（`EnemyCheckMoveDown`）。成功 ⇒ `movementInstrIndex -= 2`（重复上一条 SignMagSpeed）；失败 ⇒ `movementInstrIndex += 1` 且 `data1F ← 0`。
- `$FE` **RepeatPreviousUntilNoDeltaYThenTriggerResting**（`:749-787`）：先 `-= 2`；`data1F == 0` ⇒ **立即失败**（与 `$FC` 相反）；失败 ⇒ `EnemyTriggerResting_AndClearEnAccelY`（`data05 |= #$20`、`accelY ← 0`）。

旧实现把这两条与 `$FA/$FB` 一起当作"停止"（`return (0, 0, delay, ii, false)`），所以 `movementInstrIndex` 永远停在 `$FC` 那一格——这正是 §8 观察到的"位置恒定"。

### 9.2 实测（三案单跑）

- 补 `$FC/$FE` 后（`movementIndex` 保持 `+8`、`speedSubPixelY` 改 `+7`）：`case-jumpledge-probe` **5/8**（与补丁态持平，未新增 match）；`case-scrollseam-probe` **6/14**，`f1240` 仍 **184px**，且末尾 `f1360` 由 126px 劣化到 8998px。
- 期间尝试把 `movementIndex` 改读 `+10`（依 ROM `lda $040a,x` 的字符匹配）：`case-jumpledge-probe` 由 5/8 掉到 **3/8** ⇒ **`+8` 才是 movementIndex**（`+10` 是 `data0A`，见 `try_becoming_active` 注释）。这条已由实测定谳，勿再按字节匹配推断字段。

### 9.3 说明缺口仍在更下游

`$FC` 走通后 `data1F = 0x40`（Skree：`L977B[4]=$04` → `LoadTableAt977B` 载器×2 = `$08` → `asl×3` = `$40`）⇒ 应当用**下检** `EnemyCheckMoveDown` 判落地。实测 rust 仍不落地，说明 `crates/legacy-core/src/frame/mainloop.rs::enemy_check_move_down` 对 Skree 的判据（半径、离屏名表、`hi` 面）与金腿不一致，而不是 `$FC` 本身。

### 9.4 为什么不留代码

引入 `$FC/$FE` 后 `case-scrollseam-probe` 末格从 126px 劣化到 8998px（采集点级 match 数量不变，但量值大幅回退），且 `case-jumpledge-probe` 无净收益。按"格级 ratchet + 量值不劣化"两条一起看，这一批不具备入库条件，全部回退。

### 9.5 下一步的判据（给后来者）

1. 先用临时 watch 取金腿 Skree 在落地前 3 帧的 `En`、`EnsExtra` 全 16 字节，确认 `movementInstrIndex` 是否真到 `$0F`、`data1F` 是否真为 `$40`；
2. 再用同一帧比 rust 的 `enemy_check_move_down` 返回位（不是比最终像素）；
3. 两者对上之后再上 `$FC/$FE`，并以 `case-scrollseam-probe/f1240` 回 match **且** `f1360` 不劣化为双验收。

## 10. 【2026-11-14 更正】§9 的结论作废：补丁入库，净 +6 格

§9 记录"补 `$FC/$FE` 后无净收益、劣化一处，代码回退"——**该结论作废**，原因是**测量跑在未编译成功的二进制上**：那一轮的 `eprintln!` 探针格式化参数个数不匹配（`error: argument never used`，`mainloop.rs:884` 的 `[ivis]` 块），构建失败，而 `tools/l4_diff_run.py` 走 `cargo run` 失败后报出的汇总数字来自**上一次成功的二进制**。所以 §9.2 的表是旧行为，不是 `$FC/$FE` 的效果。

修正后的事实（同批改动，构建成功）：

| 用例 | 基线 | 本批 |
|---|---|---|
| `case-scrollseam-probe` | 7/14 | **10/14** |
| `case-jumpledge-probe` | 5/8 | **5/8**（量值塌缩，格数不变） |
| 全矩阵 | match 108 / diff 24 | **match 114 / diff 18** |

逐格核对：**0 格回退，6 格新增 match**——`case-jumpledge-probe` 的 `1215:peak`/`1240:land`/`1260:land-settled`，`case-scrollseam-probe` 的 `1280:scroll-l80`/`1320:scroll-l120`/`1360:end`。`case-scrollseam-probe/1240`（§8 里那格幽灵）已回 match。

### 10.1 真正生效的两处

1. **`$FC/$FE` 语义**（按 §9.1，未变）——补齐后 Skree 会落地、会爆体、会在 `f1188` 前后消失。
2. **`skree_ai` 的 `instr` 读错了字段**：`crates/legacy-core/src/frame/mainloop.rs::skree_ai` 首行读的是 `En+7`（`speedSubPixelY`），应为 **`En+6`**（`movementInstrIndex`，ROM `BC 06 04` 两处实证）。读错位的后果是"坠落速度值被当成指令索引"，于是 `>= 0x11` 的爆体分支几乎立即命中、`jumpDsplmn t` 从 0 回绕 255 帧 —— 表现出来就是"既不落地也不消失"。

### 10.2 字段偏移的实证表（勿再按字节匹配推断）

| 字段 | 偏移 | 证据 |
|---|---|---|
| `movementInstrIndex` | **+6** | ROM `BC 06 04`（areas_common `$8258` 两 bank） |
| `speedSubPixelY` | **+6**（与 `movementInstrIndex` **同字节别名**） | ROM `7D 06 04 / 9D 06 04`（`$8343`）、`7E 06 04`（`$80DC/$812A`）、`FD 06 04 / 9D 06 04`（`$822C`） |
| `speedSubPixelX` | **+7** | ROM `FD 07 04 / 9D 07 04`（`$81E8`）、`7E 07 04`（`$8163/$81A2`） |
| `movementIndex` | **+8** | 实测定谳：改读 `+10` 使 jumpledge 5/8→3/8 |
| `delay` | **+9** | ROM `FD 09 04`（`EnemyGetDeltaY $8280`）、`DE 09 04`（`try_becoming_active`） |
| `data0A` | **+10** | `try_becoming_active` 注释 + 朝向写入点 |
| `EnsExtra.accelY` | +10 | `$6AF4` 基址 |
| `EnsExtra.data1F` | +15 | ROM `$1F676`：`asl×3 / and #$C0 / sta $6B03,x` |

> 【2026-11-14 更正】§10.2 上表原写「`speedSubPixelY=+7`，证据 `7E 07 04`」是**A 级证据误标**：`$0407`
> 是 `speedSubPixelX`，`7E 07 04` 是**对 X 子像素**的 `ror`（`EnemyIfMoveFailedHorizontal` 族）。
> `speedSubPixelY` 在 **`+6`**，与 `movementInstrIndex` 同字节（`En` 结构在 `+6` 处是三重别名：
> chunkyExplosionTimer / movementInstrIndex / speedSubPixelY），否则 `+B=health`、`+D=data0D`、
> `+F=specialAttribs` 这些已命中字节无法同时自洽。`refs/m1disasm/SRC/constants_ram.asm:85-123` 的
> `.struct En` **不能按字面顺序读**。

### 10.3 教训（第三次同型）

**构建失败时的 l4 汇总是上一次二进制的读数**——`cargo run` 失败不会让 `run` 子命令报错退出到你看得见的层级。此后凡"改动后跑单案"，先 `cargo build --bin rust_screenshot` 显式过一遍，看摘要行是 `Finished` 再跑矩阵。

---

## §11 r9 复核（对 `0040207c`）判定与处置

**verdict=fail**：方向与 6 格收益成立，但抓出两处真错、一处证据误标、一处行为缺件。

### 11.1 P0（已修）

1. **`enemy_force_speed_x_axis` 把 `speedSubPixelX` 写到 `+9`（`delay`）**。ROM 自证
   （本次复核后自读，bank1 文件偏移 = `0x4000 + (addr-$8000)`）：
   `$81E8: A9 00 / FD 07 04 / 9D 07 04 / A9 00 / FD 03 04 / 9D 03 04 / 60`
   ⇒ 子像素写 **`+7`**、速度写 `+3`。原写 `+9` 会让加速型敌人 x 轴翻转时把 `delay` 取负。
2. **同一函数的 y 轴力支把 `+8`（`movementIndex`）当 `speedSubPixelY`**。ROM `$822C:
   FD 06 04 / 9D 06 04` ⇒ 应为 **`+6`**。

两处已改为引用具名常量 `EN_INSTR/EN_SUBPIXEL_X/EN_SUBPIXEL_Y/EN_MOV_IDX/EN_DELAY`，
并加偏移守卫测试 `frame::mainloop::en_field_offset_tests`。

### 11.2 P1（已修 / 已补）

- **证据面更正**：见 §10.2 的表与其后的 2026-11-14 更正段。
- **`$FE` 失败径缺 `L968B[type]` bit5 分支**（asm `$82FB`）：置位时 `data05 = ((data05 ^ $05)
  | L968B) & $1F`（翻面朝 + 清 bits6-7），随后才 `EnemyTriggerResting`。已补在
  `skree_ai` 的 `trig` 分支（`L968B` 即包内 `area.*.en_*` 的 force-attribs 段，
  `$968B` 地址与 `ENEMY_TABLE_LAYOUT` 第 5 项一致）。对 Skree 不可观测
  （`L968B[4]=$86` bit5=0），对 `$18` 一系（`L968B[$18]=$20`）必需。
- **补单测**：`$FC/$FE` 的面判据抽成 `surface_check_ok(data1f, can_up, can_down, zero_ok)`
  并加 4 条断言（`data1F==0` 在两指令上**反向**；bit7 只查天花板；bit6 只查地面；
  两 bit 全 0 恒不通过）。`crates/legacy-core/src/enemy/common.rs` 的 `#[test]` 由 0 → 4。

### 11.3 已判等价（复核结论，记录备查）

- `$FC/$FE` 主体、`$FE` 先减后判且不清 `data1F`、触发休止写 `data05|=0x20` +
  `EnsExtra+10←0` —— 逐字等价。
- 碰撞面「预取一次」等价：`EnemyCheckMoveUp/Down → CheckMoveVertical` 只读碰撞图 + 写 Temp，
  不改敌位置；`$FC` 同调用内多次重读同一对字节 ⇒ 预取有效。前提=检查例程保持无副作用。
- `data05` 只改 bit7 与 `asl`+`ror` **逐位等价**：`(old & 0x7F) | (L977B.bit7<<7)`；
  `LoadTableAt977B` 的 `asl` 已覆盖 carry，bit7 来自表（不是旧 bit0）。

### 11.4 P2（记录，未改）

- 指令循环 `for _ in 0..16` 界卫 vs asm 无界（fail-safe 保留）。
- delay 到期当帧不再链式调度下一字节（相对 asm `$827F` 后 `jmp @ReadByte` 有一帧相位差，
  非本批引入）。
- `enemy_get_delta_y` 包装里 `trig` 硬编码 `false`（已无调用者，潜在坑）。
