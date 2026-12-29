# f1574 `$0406` 修复规格：DrawEnemy 的 `place==EnPlace1` 自增

> 卡 #151（tsk_01M8E7RRXWG2MNTT1YZJ53）。**只写本文件**，`crates/` 零改动。
> 上游定界：`docs/findings/tas-divergence-f1575.md`（#148，已验收；下称「#148 文档」）。
> 复跑基座：HEAD `11a9609a`（含 #143 `8ca720e5`）。ROM 身份见 `AGENTS.md` §0。

## 0 结论（可直接照做的最小规格）

1. **插入点**：`crates/legacy-core/src/render/enemy_sprite.rs` 的 `draw_at`（`:60`）。在「帧指针/ctrl 已算出、半径与可见性判定之前」的位置，若 `place_idx == 1`（= `EnPlace1`，即该敌当前帧在爆散），执行
   `Ens.data06 += 1`；若自增后 `== 0x19`，立刻调 `enemy_complete_death(mem, x)` 并**中止本帧绘制**。
2. **必须同时删掉 update 面的自增**：`crates/legacy-core/src/enemy/framework.rs:394 update_enemy_explode` 里的 `:400-406`（`timer>=0x19 ⇒ complete_death`，否则 `set_data06(timer+1)`）。asm 的 `UpdateEnemy_Explode ; 07:F40D` 只有 `jmp ChooseEnemyAIRoutine`，自增**只在绘制面**；两处都留 ⇒ 每帧 +2。
3. **spawn 不补清零**：ROM 的敌人装载路径（`LEB4D ; 07:EB4D`）不写 `$0406`；本跑 f1573→f1574 的残值 `1` 跨 spawn 保留（A 级）。Rust 侧的 spawn（`world/room_draw.rs:828-895`）也不要加 `set_data06(0)`。
4. **`place` 不是 RAM 字段**：它由当前帧数据的**控制字节低 4 位**在绘制期算出（`GetSpriteCntrlData ; 07:DCC3`），`_id_EnPlace1 = 1`（sym）。没有任何代码为「place」单独存字节，因此不需要新增 RAM 映射。
5. **验收预测**：修好后 f1574 应相等，`f1575–f1600` 连续 `equal`；若 f1574 仍差 ⇒ 插入点没命中（见 §5 P2）；若爆散敌死亡帧整体提前/延后 ⇒ 双计或死亡搬错（§5 P3）。

## 1 `place` / `EnPlace1` 语义

### 1.1 定义与取值范围（A 级）

`place` 是**绘制期从帧数据首字节算出的索引**，不落在 RAM 里：

- `DrawEnemy` 以 `animFrame` 查 `EnFramePtrTable1/2`（`bit7` 选表）得到帧指针（`prg7_engine.asm:6104-6131`）；
- `jsr GetSpriteCntrlData`（`:6124`）读帧首字节（控制字节），把**低 4 位**当 placement 表项号：

```
; prg7_engine.asm:5926-5934（GetSpriteCntrlData 尾）
    ;Discard upper nibble so only entry number into PlacePtrTbl remains.
    txa
    and #$0F
    asl ;*2. pointers in PlacePntrTbl are 2 bytes in size.
    tax
    rts
```

- 返回的 `X = (ctrl & $0F) * 2`，调用方直接与 `_id_EnPlace1*2` 比较（`:6134`）。
- `_id_EnPlace1 = 1`：`refs/m1disasm/out/M1_NES_NTSC.sym:14454`（`_id_EnPlace0=0` 在 `:14453`）。
- 每区一张 `EnPlacePtrTable`（Brinstar `01:9F0E`，`brinstar/enemy_sprite_data.asm:373-388`），项 1 是 `EnPlace1_{AREA}`（**注释就叫 "Enemy explode."**）：

```
; brinstar/enemy_sprite_data.asm:396-399
EnPlace1_{AREA}: ; 01:9F30
    .byte $80, $80, $81, $81, $82, $82, $83, $83, $84, $84, $85, $85
    .byte $F4, $F8, $F4, $00, $FC, $F8, $FC, $00, $04, $F8, $04, $00
```

6 个 chunk × 4 B（tile, dy, dx 一类的 placement 三元组），是**爆散碎片**的贴图/位移表，不是普通敌帧。

- **谁写 place**：没有字段可写。`Temp0F_PlaceIndex` 只是绘制期 scratch（`GetSpriteCntrlData` 入口 `ldy #$00 / sty Temp0F_PlaceIndex`），随后被 placement 流循环改写（`:6316-6363` 的绘制环，逐字节 `inc Temp0F_PlaceIndex`）；`EnPlacePtrTable` 是 ROM 只读表。
- **绘制期是否读改**：只读。`place` 的取值在**同一次绘制调用内**由 ctrl 决定；下一帧按新 `animFrame` 重算，不跨帧保存。

### 1.2 状态机：什么时候是 `EnPlace1`

| 步骤 | 数据 | 证据 |
|---|---|---|
| 1 | `animFrame`（`$6AF4+x+3`）≠ `$FF` | `prg7_engine.asm:6065-6068` 空帧直接 `ClearObjectCntrl` |
| 2 | `fi = animFrame&$7F`（`bit7` 选 `EnFramePtrTable2`） | `:6104-6131` |
| 3 | 帧首字节 `ctrl = frame[0]` | `GetSpriteCntrlData` 首条 `lda (Temp00_FramePtr),y`（`:5898`） |
| 4 | `place_idx = ctrl & $0F` | `:5930-5934` |
| 5 | `place_idx == 1` ⇒ 本帧是爆散碎片帧 | `:6134` + `sym:14454` |

本卡观测到的实例（#148 §4）：旧占用者 `type=$00 / animFrame=$37 / status=$01` 的绘制帧就是 `place=1`，于是走进 `$DDEA` 的 `inc`。

> **B 级留白**：`animFrame=$37` 具体落在 Brinstar 哪张帧表的哪一项、该帧首字节原值是多少，本卡没有逐字节 dump（`place=1` 是由执行到 `$DDEA` 反推 + 上面 5 步代码链共同支撑，A 级；表项级映射属 B）。

### 1.3 `$DDEA` 的进入条件与字节（A 级）

ROM 文件偏移核对（iNES 16 B 头 + bank7 起点 `$C000`）：

```bash
python3 - <<'EOF'
d=open('rom/Metroid (USA).nes','rb').read(); base=16+7*0x4000
for a in (0xDDEA,0xDDED): print(hex(a), d[base+a-0xC000: base+a-0xC000+4].hex(' '))
EOF
# 0xddea fe 06 04 bd 06 04      ← FE 06 04 = inc $0406,x；BD 06 04 = lda $0406,x
```

反汇编（`prg7_engine.asm:6134-6156`）：

```
    cpx #_id_EnPlace1*2.b
    bne Lx146
        ; place is EnPlace1
        ; therefore, this enemy is exploding
        ldx PageIndex
        inc Ens.0.chunkyExplosionTimer,x
        lda Ens.0.chunkyExplosionTimer,x
        ...
        and #$03
        ...
        ora ExplodeRotationTbl,x
        sta Temp05_Cntrl
        pla
        cmp #$19
        bne Lx146
            jmp EnemyCompleteDeath
```

- 进入条件严格是 **`ctrl & $0F == 1`**，与 `status`、`type`、可见性都无关。
- 语义定名：**`chunkyExplosionTimer`（爆散碎片的帧计数，0→$19 共 25 次自增后死亡）**。依据：
  - 名字与注释：`prg7_engine.asm:6137-6139`「increment explosion timer」；
  - 读者会把它当**位移初值**用：`ExplodeYDisplace ; 07:DF8F` 的 `adc Ens.0.speedSubPixelY,y`（`:6422`，注释「Increment every frame enemy is exploding. Initial=#$01.」）、`ExplodeXDisplace ; 07:DFB8` 的 `lda Ens.0.speedSubPixelY,y`（`:6463`）；
  - `cmp #$19` 后直接 `EnemyCompleteDeath`，是**正向计数到 25**，不是倒计时。
- 同一字节的另外两个名字（`movementInstrIndex` / `speedSubPixelY`）在本次路径上不参与（jumpDsplcmnt 未清、speed/accel 全 0，见 #148 §3），但它们有独立写点与读者（`areas_common.asm:598/722/731`、`:853-901`），**不要**因为本次用了第一个名字就删掉另两个语义的既有点。

### 1.4 帧内顺序：自增发生在半径与可见性之前（A 级）

`DrawEnemy` 的指令序（同文件行号）：

| 顺序 | 动作 | 行 |
|---|---|---|
| 1 | `animFrame==$FF` ⇒ 清 ObjCntrl 返回 | `:6065-6068` |
| 2 | 取 y/x/hi、查帧指针 | `:6094-6131` |
| 3 | `GetSpriteCntrlData`（算 ctrl/place） | `:6124` |
| 4 | `place==EnPlace1` ⇒ `inc $0406`（并可能 CompleteDeath） | `:6134-6156` |
| 5 | 写 `radiusY/radiusX` | `:6158-6170` |
| 6 | `jsr IsObjectVisible`（不可见则清 ObjCntrl 返回） | `:6178` |
| 7 | 绘制 placement 流 | `:6186` 起 |

⇒ **自增在可见性判定之前**：屏幕外的爆散敌同样每帧自增并可能死亡。实现时若把自增放在「可见才执行」之后，会得到「离屏爆散多活几帧」的偏差。

`DrawEnemy` 的调用侧：`UpdateEnemyCommon@noMoveNoAnim` 在 `status != 0` 时 `jsr DrawEnemy`（`:10820-10823`），之后才清 `isHit/weaponAction`。⇒ 自增发生在状态机（AI/移动）之后、清标志之前。

## 2 Rust 缺口与插入点

### 2.1 现状（`render/enemy_sprite.rs`，行号为当前 HEAD）

| 行 | 现状 |
|---|---|
| `:47` | `draw_enemy` 入口（取 `View` 后进 `draw_at`） |
| `:60` | `fn draw_at(mem, x, view)` |
| `:66-78` | 先写 `radiusY/radiusX` |
| `:82` | `enemy_check_if_visible_inner`；不可见 ⇒ `set_obj_cntrl(0); return`（`:84-88`） |
| `:88-105` | 再取帧指针、`blob(0)` 得 `ctrl` |
| `:113` | `place_idx = (ctrl & 0x0F)`（**已算好，直接可用**） |
| `:145` | `draw_sprite_stream(...)` |

`enemy_sprite.rs` 全程只读 `data06` 吗？不——它**完全不碰** `data06`；`blob/pblob` 只读 ROM 帧/placement 表。⇒ 缺口就是「`place_idx==1` 时的自增 + 死亡」。

### 2.2 目标顺序与伪代码（照 asm 1.4 重排）

把 `:88-113` 的「帧指针 + ctrl + place_idx」块上移到 `:64` 之后（`frame0==$FF` 早退之后）、半径写入之前；插入：

```rust
// draw_at 内，place_idx 算出后、半径/可见性之前
if place_idx == 1 {
    let t = mem.ens_face(x).data06().wrapping_add(1);
    mem.ens_face(x).set_data06(t);
    if t == 0x19 {
        crate::enemy::framework::enemy_complete_death(mem, x); // jmp EnemyCompleteDeath
        return;                                                  // asm 直接 jmp，不再画本帧
    }
}
```

然后才走现有 `radius`（`:66-78`）→ `visible`（`:82`）→ `draw_sprite_stream`（`:145`）。

- 用 `ens_face(x)` 而不是 `mem.enemy(slot_of(x))`：`ens_face` 的 `main/extra` 是 `base + x`（`enemy/state.rs:307-320`），对敌池 `x = slot*16` 与爆散池 `x = 0xC0 + slot*8`（`enemy/explosion.rs:53-55`）都落到正确的 `$0406+x` / `$6AF4+x`。
- `place_idx` 已是 `(ctrl & 0x0F) as usize`；边界上 `asl` 后 `(ctrl&$0F)*2`，比较对象 `1*2` ⇒ Rust 用 `place_idx == 1` 等价（A 级推导，见 §1.1）。

### 2.3 `framework.rs` 的 update 面必须同步改（否则双计）

`UpdateEnemy_Explode ; 07:F40D` 在 asm 里只有：

```
UpdateEnemy_Explode: ; 07:F40D
    jmp ChooseEnemyAIRoutine
```

**没有** `inc`、**没有** `cmp #$19`。而 Rust `framework.rs:394-407`：

```rust
pub(crate) fn update_enemy_explode(mem, x) {
    update_enemy_anim(mem, x, 3);
    update_enemy_common_no_move_no_anim(mem, x);   // ← 这里会 draw_enemy（:837）
    let timer = ...data06();
    if timer >= 0x19 { enemy_complete_death(mem, x); }
    else { ...set_data06(timer + 1); }             // ← 与 draw 面重复
}
```

注意调用顺序：`no_move_no_anim` 内部已经绘制（`framework.rs:825-842`，`status != 0` 时 `draw_enemy`），所以一旦 §2.2 落地，当前 `:400-406` 会变成**同帧第二次自增**。

**规格**：`:394-407` 改为只做 `update_enemy_anim(mem,x,3)` + `update_enemy_common_no_move_no_anim(mem,x)`，删除计时器读写与死亡判定；死亡只在 draw 面（§2.2）。

- 附带影响：`framework.rs:1255 mod tests_chunky_explode_timer`（单测直接驱动 `update_enemy_explode` 期望计时推进）与 `frame/tests.rs:1414-1423` 的注释/断言，都要改成「驱动一次 draw（或经 no_move 路径）后断言 `$0406`」；不得为了过测保留 update 面自增。
- 顺序语义：asm 是「AI/移动（update）→ DrawEnemy（自增+可能死亡）→ 清 isHit/weaponAction」。Rust 改后与 `update_enemy_common_no_move_no_anim` 的现有顺序（draw → 清标志）一致，无需再动。

### 2.4 死亡路径的一个边界（必须写进实现）

`enemy_complete_death(mem, x)`（`framework.rs:567`）通篇用 `slot_of(x)`（`x/16`）定位敌槽，**只对敌池（x<0xC0）成立**。爆散池用 `x=0xC0+slot*8`，若那里也命中 `place==1`，`slot_of` 会算成敌槽 12/13。

本卡实测（`analysis/traces/probe151exp.ctwrite.log`，4000 帧、`ctwrite 04C6`、`ctwindow 1 4000`）：

```
[ctwrite] f=1564 addr=4C6 val=0A pc=F651
[ctwrite] f=1564 addr=4C6 val=0A pc=FAB7
...（`ctdiag` 计 44 笔；日志按设计只实录每址前 12 笔，见下）
```

`$04C6` = 爆散池 slot0 的 +6 字节。**探针计数与落盘行数不一致**：

- `probe151exp.lua.log`：`ctdiag: write 4C6=44 readTotal=0`（计到 44 笔）；
- `probe151exp.ctwrite.log`：**只有 12 行**（`pc=F651` 1 笔、`pc=FAB7` 11 笔，f1564–f1569），其余 32 笔**没有留证**；
- 为什么只有 12 行：`tools/scenario_capture.lua:486` 是 `if _G.CTDIAG.cw[address] <= 12 then  -- 每址首 12 笔实录（判别器只计数）` ⇒ **第 13–44 笔按设计从不落盘**，不是文件写坏。
- 同目录 `probe151exp.lua.log` 尾部还有 `SAMPLE-ERR f=4000: probe151exp.lua:1225: attempt to use a closed file`，那是采集缝的收口竞争，与本探针的 ctwrite 日志无关（不要拿它解释缺失的 32 笔）。

⇒ 只能说「**已落盘的 12 笔里没有一笔来自 `$DDEA`**」；「本跑爆散池从未走 `place==1`」**未证实**（C 级）。§2.4 的 `x<0xC0` 保护因此改为按「不知道会不会命中」处理，而不是「已确认不会命中」。

⇒ 实施建议：先按 asm 通用写法（不特判池），但因「爆散池是否会命中」未证实，**死亡调用加保护**：

```rust
if x < 0xC0 { enemy_complete_death(mem, x); }
// x >= 0xC0：本跑未证实；若未来 TAS 命中，单列后续卡（需先把 complete_death 泛化到爆散池）
```

这条保护是**实现折中**，不是 ROM 语义；写进 commit message 与代码注释，避免后人误以为是原版行为。

## 3 spawn 语义：ROM 不清 `$0406`，Rust 也不许清

### 3.1 ROM 证据

- 装载路径 `LoadEnemy ; 07:EB06` → `LEB4D ; 07:EB4D` 写入的字段只有：`y`（`$0400`）、`x`（`$0401`）、`status`（`$6AF4`）、`isHit`（`$0404`）、`hi`（`$6AF7`），随后 `asl Ens.0.data05,x`（`$0405`）+ `InitEnemyFacingDirectionAxisAndDelay ; 07:FB7B` + `InitEnemyForceSpeedTowardsSamusDelayAndHealth ; 07:F85A`（`prg7_engine.asm:8937-8958`）。
- 全 prg 的 `$0406` 具名写点（`sta/stx/sty/inc/dec/asl/lsr/rol/ror` 全算）共 **16 处**：`prg7_engine.asm:6141/10755/11226/11635`（4 处）+ `areas_common.asm:230/236/290/544/630/651/683/738/749/854/878/893`（12 处，含 `:230/:290` 两条 `ror Ens.0.speedSubPixelY,x` 的 RMW 写）；**没有一处**在装载路径。
- 运行时实证（#148 §4，A 级）：f1573 slot0 `$0406=0`（旧占用者）→ f1574 新 Crawler 除 `$0406` 外每个字段都换成新值、`$0406=1`。若 spawn 清零，这个 1 不可能活下来。

### 3.2 什么时候会清

只有两条既有路径清 `$0406`，都**不在 spawn**：

1. `UpdateEnemy_Resting ; 07:F3BE` 的 init 段（`prg7_engine.asm:10755`，PC 侧实测 `07:F3CC`）：仅当 `data05 & $40 == 0` 时执行；本跑 f1676（判等帧 f1661；`f−15` 换算见 #148 §3.2，B 级）就是它把残值 1 清成 0。
2. `ExplodeEnemy ; 07:F611` 尾 `sta chunkyExplosionTimer`（`:11226`，PC `07:F634`）：`InitEnAnimIndex` 末尾 `lda #$00` ⇒ 存 0。

⇒ **规格**：Rust 的 spawn（`world/room_draw.rs:828-895`，以及 `enemy/prep.rs`）保持现状——不写 `data06`。想「顺手清一下更安全」= 引入原版没有的行为，禁止。

## 4 与 #143 / #150 的关系

- **#143**：已落库 `8ca720e5`（掉落门链 + 配额），本修复不依赖它；f1551 `$040D` 已离开，复现锚是 f1574。
- **#150**（承宇，TAS 基建第一批：B4 紧凑轨迹 + `emu_missing` 记账 + `--axis`）：与本修复**可并行**，因为改的是 `tools/`，不动 `crates/`。但**验收必须用它**：没有 `emu_missing` 记账时，emu 腿丢帧会让首分歧右移成 f1575/5B 伪差（#148 §1）。在 #150 落地前，验收前先手工确认 `coverage.rust_missing` 与 emu 帧数（或直接用本卡 §6 的 `--frames 4000` 命令看 `emu_frames=4000`）。
- 对 #148 §4 逐帧表的影响：修复只改 `$0406` 这一列——f1574 起 rust 也变 1；f1675（判等帧1660）若 Rust 走同一条 draw 路径也应 1→2，f1676/1661 由 Resting 清 0。其余列不动。若修复后其它列也变，说明改到了绘制顺序（半径/可见性），回 §2.2 对照。

## 5 可证伪预测

修好并跑同一条命令（§6）后：

- **P1（主判据）**：`first_divergence` 不再是 f1574 `$0406`；`f1574` equal，且 `f1575–f1600` **连续 equal**（本字节两侧都为 1；期间没有新的 `$0406` 写点，见 #148 §3.2 分布）。
- **P2（否证：插入点没命中）**：若 f1574 仍差且 rust 仍 0 ⇒ `place_idx` 没到 1（ctrl 取错/帧指针错）或自增被 `visible` 早退挡住（顺序错）。用 `ctwrite 0406` + `ctwindow 1570 1590` 抓 rust 侧写（或临时 `--trace sprite`）确认 `$DDEA` 对应点执行。
- **P3（否证：双计）**：若爆散敌的死亡帧整体提前/延后、或 status3 的 `$0406` 每帧 +2 ⇒ §2.3 没删干净（update 面仍在加）。
- **P4（否证：顺序错）**：若**离屏**爆散槽的 `$0406` 与 emu 差 ⇒ 自增被放在可见性之后（asm 在之前，§1.4）。
- **下一处分歧的帧号**：本卡不能点名（修前无法从观测推出），判据是 P1 的窗口；若窗口内出现任意其它地址差异 ⇒ 修点不止这一处，按 #148 §4 的 ctwrite 法逐帧取写点。

## 6 复跑命令（验收用）

```bash
cd /home/peng/workspace/metroid-decomp

# ① 门禁
python3 gates/cli.py check          # 期望 PASS=24 FAIL=0 SKIP=3 TOLERATED=1

# ② TAS 逐帧对拍（干净 HEAD + 本修复后）
python3 tools/tas_replay_diff.py replay \
  --inputlog movies/lordtom-metroid-100p.inputlog --frames 4000 \
  --range 0400-04FF --out /tmp/r151 --allow-rust-missing
# 期望：first_divergence != {frame:1574, field:$0406}；并核对 coverage.emu_frames=4000

# ③ 写点探针（可选，确认 rust 侧命中了同一位置）
# /tmp/probe151.txt: frames 1600 / inputlog ... / sample_point spin-exit /
#                    ctwrite 0406 / ctwindow 1550 1610
python3 tools/scenario_run.py run /tmp/probe151.txt --timeout 900
cat analysis/traces/probe151.ctwrite.log
```

测试面：`cargo test -p legacy-core` 全绿；若 §2.3 改了 `tests_chunky_explode_timer`，先红后绿（改测试与改实现同一 commit，commit message 写清「自增从 update 面搬到 draw 面」）。

## 7 边界与未覆盖

- **表项级映射（B）**：`animFrame=$37` → Brinstar 帧表第几项、首字节原值，未 dump；只证到「执行到 `$DDEA` 且 place 比较相等」。
- **爆散池 `place==1`（C，未证实）**：`ctdiag` 计 `$04C6` 44 笔写，但日志只落盘 12 笔（f1564–f1569，全是 `F651`/`FAB7`），其余 32 笔按设计（每址前 12 笔上限，`tools/scenario_capture.lua:486`）从未落盘；因此只能说「已落盘的 12 笔无 `$DDEA`」，不能断言本跑爆散池无 `place==1`。§2.4 的 `x<0xC0` 保护按「未证实」处理。
- **同帧绘制/更新的精确指令交错（B）**：只由 asm 顺序与 #148 的逐帧截面确定；没有逐指令时序 trace。
- **帧内第二次 draw**（同槽被多次绘制）本跑未观测到；若出现，`inc` 会按 draw 次数累加（与 asm 一致），不要加「每帧只加一次」的去重。

## 8 证据级别

| 结论 | 级 | 证据 |
|---|---|---|
| `place` 由 ctrl 低 4 位算出、`_id_EnPlace1=1` | A | `prg7_engine.asm:5926-5934/6134`；`M1_NES_NTSC.sym:14454`；`EnPlace1_{AREA}` 注释 "Enemy explode." |
| `$DDEA`=`FE 06 04`（`inc $0406,x`） | A | ROM 字节 dump（§1.3 命令）；`prg7_engine.asm:6141` |
| 自增在可见性判定之前 | A | asm 指令序 `:6134-6156` → `:6178` |
| update 面（F40D）无自增 | A | `prg7_engine.asm:10795-10796` 仅 `jmp ChooseEnemyAIRoutine`；#148 §3.2 的 7 笔写点分布无 update 写 |
| spawn 不清 `$0406` | A | `LEB4D` 写字段清单（`:8937-8958`）+ 全写点表无装载路径 + f1573→f1574 残值保留 |
| 清理只在 Resting init / ExplodeEnemy init | A | `:10755`（PC F3CC）、`:11226`（PC F634）；#148 §3.2 |
| 爆散池已落盘写点无 `place==1` | C（未证实全量） | `probe151exp.ctwrite.log` 12 笔（F651×1/FAB7×11）；`ctdiag` 计 44 笔，其余 32 笔因每址 12 笔实录上限（`tools/scenario_capture.lua:486`）未落盘 |
| 修后 f1575–f1600 连续 equal | 预测 | §5 P1 判据（未执行，不得写成已验证） |
