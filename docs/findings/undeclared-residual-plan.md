# Undeclared 351 B 残余清单与下一批 typed 切片规划

状态：取证中（#146）
范围：`tools/nes_map_check.py --list` 当前 **Undeclared 351 B** 的逐段清单、归属判定与切片建议。只分析，不写代码。
边界：本文件是唯一写面；`crates/` 零改动。

证据级别：A＝asm 具名 + 至少一个已端口的 Rust 消费点；B＝asm 具名但 Rust 侧无跨帧消费（局部变量替代/逻辑未端口）；C＝纯 spare 或仅初始化写，只能锁地址不锁语义；E＝按既有裁定不进 typed（栈）。

---

## 0. 结论

1. 351 B 由账本 **4 段**组成（`--list` 的 `[账本]` 行），可细分为 12 个语义段。
2. 归属：**A 可直接 typed 37 B / B 需补规格或无消费 60 B / C 纯 spare 14 B / E 栈 240 B**。可归位 Owner 上限 **111 B**（351 − 240）。
3. 建议切 **4 片**（S1–S4）+ 1 条**不做**裁定（S5 = 240 B 栈，保留 Undeclared）：
   - S1：37 B，承宇实现（纯声明层）；
   - S2：49 B（`$0097` + `$00B0-$00DF` 的 **48 B union**），拆骨先补 1 页 union 规格，再承宇实现；
   - S3：19 B，承宇实现（reserved face，含 1 个具名 write-only）；
   - S4：6 B，拆骨先补 1 页裁定（页 1 头部 6 B 是否永久保留），再承宇实现。
4. 与已验收的 #131（23 B）/ #138（48 B）/ #139（52 B）/ #141（4 B）**零重叠**，边界相邻处在 §4 逐段写明。

---

## 1. 账本原样（4 段）

```text
[INFO] 比对面 2272 B；Owner 1724 B / View 23 B（only 0）/ Unmodeled 197 B / Undeclared 351 B
[账本] $0091-$0092 (2 B): world/elevator.rs:425, world/update.rs:75, world/elevator.rs:159-160
[账本] $0097-$00FB (101 B): world/elevator.rs:425, world/update.rs:75, world/elevator.rs:159-160
[账本] $00FE-$0105 (8 B): world/room_load.rs:32, render/vram.rs:35, frame/memory.rs:198
[账本] $0110-$01FF (240 B): ui/hud.rs:47, frame/memory.rs:198
```

> `[账本]` 的 refs 是**粗粒度**（同一段共用几个代表行），不是逐字节读点。逐字节依据见 §2 的 `asm 具名` 与 `读/写点` 两列；refs 行本身只证明「这些字节有代码在按地址访问」。
>
> 原样输出里另有 10 条 `[Unmodeled]` 行（`$0033/$0037-$003A/$0049/$004F-$0052/$00FC-$00FD/$0317-$03CF`），不属于本卡的 351 B Undeclared，故未贴；`Undeclared` 的完整内容就是上面 4 条。

---

## 2. 逐段清单与归属

### 2.1 `$0091-$0092`（2 B）→ **A**

| 起止 | B | asm 名 | 读点 | 写点 | 级 | 类 |
|---|---|---|---|---|---|---|
| `$0091` | 1 | `DoorPaletteChangeDir`（`constants_ram.asm:691`） | `areas_common.asm:1617 lda`（每区 include，地址随 bank）；seed 可解码面只有 RMW `bank07:D4E0 DEC $91` | `bank07:C8A4 STX $91` | A | 直接 typed |
| `$0092` | 1 | `MetroidOnSamus`（`:695`） | `bank07:CD84 LDA $92`、`bank07:D210 LDA $92` | `bank07:C8CC STX $92` | A | 直接 typed |

Rust 消费：`world/room_draw.rs:637/645`（`$0091` 读/清）、`world/elevator.rs:425`（`METROID_ON_SAMUS←0`）、`ram_map.rs:207`。

### 2.2 `$0097-$00FB`（101 B）→ 拆成 9 个子段

| 起止 | B | asm 名 | 读点 | 写点 | 级 | 类 |
|---|---|---|---|---|---|---|
| `$0097` | 1 | `CannonIndex`（`:706`） | `prg3_tourian.asm:581 lda`（seed 只有清 0 的 `bank07:C8C2 STA $97`） | 同上 | B | 局部变量替代 |
| `$0098-$009F` | 8 | `MotherBrainStatus`（`:708`）+ `$99-$9F` 8 个 MB 字段 | `bank00:9AC5 CMP $9A`、`bank07:C96E LDA $98` | `bank00:99A0 DEC $99`、`bank00:9D5A ROR $9D` | A | 直接 typed |
| `$00A0-$00AF` | 16 | `SkreeProjectiles`（`SkreeProjectile` 4×4，`:737`） | `bank07:C530 CPY $A0`、`bank07:C72D LDA $A0` | `bank00:956F STX $A6`、`bank01:804F STY $A6` | A | 直接 typed |
| `$00B0-$00DF` | 48 | **同一 `.union`**（`:739` `.union` / `:742` `.nextu` / `:779` `.endu`）：分支①`Mellows` 4×8=`$B0-$CF`（`:741`）；分支② `SpareMemB0 ds7/$B7/$B8 ds3/$BB/CrossMsl0to3SlowDelay/CrossMsl4to7SpawnDelay/$BE/SecondCrosshairSprites/$C0 FlashScreen/$C1 PaletteDataIndex/$C2 ScreenFlashPaletteIndex/$C3 IntroStarOffset/$C4 FadeDataIndex/$C5 CrossExplodeLengthIndex/$C7 IsUpdatingCrossExplode/$C8 SpriteLoadPending/$C9 dw/$CB-$CF/$D0-$D2 SpareMemD0-D2/$D3 ds4/$D7 SpareMemD7/$D8 IntroMusicRestart/$D9 ds7` 从 `$B0` 重排到 `$DF`。`.nextu` 重启基址的旁证：MB union（`:715-732`）三分支首址都是 `$99` | `bank00:810F LDA $C1`（介绍期）、`prg7_engine.asm:9264 eor Mellows.0.hi,x`；union 内 `$D8` 读 `bank00:82DC LDA $D8` | `bank00:8010 STY $BB`、`$D8` 写 `bank00:808C STA $D8`；seed 对 `$DE` 有 `bank01:8BDB D5 DE CMP $DE,X`（§5 C2） | B | union 两分支，需规格 |
| `$00E0-$00E7` | 8 | `APURegisterPtr/SoundRoutineTablePtr`、`SFXDataPtr/SoundRoutinePtr`、`GetSoundRoutineDataPtr`、`MusicChannelBase`（`:781-794`） | `bank06:8918 CPY $E4`、`bank07:EA21 CPY $E2` | `bank00:8573 ROL $E0`、`bank00:902C ROL $E5` | A | 直接 typed |
| `$00E8-$00EF` | 8 | `SpareMemE8 dw`、`Cntrl0Data`、`VolumeEnvelopeIndex`、`VolumeEnvelopePtr`、`SpareMemEE dw`（`:796-805`） | `bank07:EDEC LDX $EE` | `bank00:9573 STX $EE`、`bank01:871A INC $EC` | B | 声音暂存位（Rust 用局部变量） |
| `$00F0-$00F9` | 10 | `ABStatus`（`:807`，asm 注 Never used）+ `SpareMemF1 ds9`（`:809`） | `bank06:8248 LDA $F7`（清 0 环） | `bank00:80D2 STA $F0`、`bank00:9565 STA $F2` | B/C | F0 具名 write-only；F1-F9 spare |
| `$00FA` | 1 | `MirrorCntrl`（`:811`） | `bank07:C457 LDA $FA`、`bank07:C4D9 LDA $FA` | `bank07:C097 STA $FA`、`bank07:C908 STY $FA` | A | 直接 typed |
| `$00FB` | 1 | `SpareMemFB`（`:815`） | 无 | 无 | C | 纯 spare |

> 上表 9 行求和：1+8+16+48+8+8+10+1+1 = **101 B**，与账本 `$0097-$00FB` 对账一致；机械复核见 §6.2。

### 2.3 `$00FE-$0105`（8 B）→ 除页 1 头部 6 B 外 **A**

| 起止 | B | asm 名 | 读点 | 写点 | 级 | 类 |
|---|---|---|---|---|---|---|
| `$00FE` | 1 | `PPUMASK_ZP`（`:819`） | `bank07:C439 LDA $FE` | `bank07:C093 STA $FE` | A | 直接 typed |
| `$00FF` | 1 | `PPUCTRL_ZP`（`:820`） | `bank00:8016 LDA $FF`、`bank00:80EA LDA $FF` | `bank00:801A STA $FF`、`bank00:80EE STA $FF` | A | 直接 typed |
| `$0100-$0105` | 6 | 无名（`$0106/$0107=Health` 之前的页 1 头部） | 无具名读 | `prg7_engine.asm:1434 sta $0100,y`（`ClearSamusStats` 的 `ldy #$0F` 环覆盖 `$0100-$010F`）；seed 未解码该址 | B | 需裁定（§5 C3） |

### 2.4 `$0110-$01FF`（240 B）→ **E（不 typed）**

| 起止 | B | 依据 | 类 |
|---|---|---|---|
| `$0110-$01FF` | 240 | `crates/legacy-core/src/memmap/stack_page_face.rs:153-155`：`SPANS` **只声明** `(0x0108, 8) → Owner` 一条（测试 `:172` 断言 `SPANS.len()==1`）。`$0110-$01CF` 192 B 零写空档与 `$01D0-$01FF` 48 B 栈只在模块文档（`:34-46`）里记为**有意不声明**，并没有登记到任何 `entity_spans`；因此这 240 B 在账本上仍是 `Undeclared`。`nesmap.rs:313-316/340` 的注释同样写「故意留 Undeclared」。栈深观测 41 B（最低非零 `$01D7`） | E |

结论：这 240 B 不是"漏声明"，是"不能声明"。改 `View` 也不合适——栈内容是执行期瞬时值，没有语义 floor；若未来要账本上可见，只能标 `Ephemeral`（需先改判据，另卡）。

---

## 3. 归属计数

| 类 | 判定标准 | 字节 | 段 |
|---|---|---|---|
| A 可直接 typed | asm 具名 + 至少一个**已端口**消费点，且不在双分支 union 内 | **37** | `$91-$92`(2)、`$98-$9F`(8)、`$A0-$AF`(16)、`$E0-$E7`(8)、`$FA`(1)、`$FE-$FF`(2) |
| B 需补规格/无消费 | asm 具名，但 Rust 用局部变量、逻辑未端口，或落在双分支 union 内 | **60** | `$97`(1)、`$B0-$DF`(48)、`$EA-$ED`(4)、`$F0`(1)、`$0100-$0105`(6) |
| C 纯 spare | 无名或仅初始化写，只锁地址 | **14** | `$E8-$E9`(2)、`$EE-$EF`(2)、`$F1-$F9`(9)、`$FB`(1) |
| E 栈 | 既有裁定不进 typed | **240** | `$0110-$01FF` |
| 合计 | | **351** | |

> B 的 60 B 里 48 B 是 `$B0-$DF` 双分支 union（含 32 B 的 `Mellows` 与 16 B 的标题分支尾部，`$D8 IntroMusicRestart` 也在第二分支内）、6 B 是页 1 头部；这两块不是"不能 typed"，而是"typed 前要先写清 union 两分支的同址映射 / 页 1 头部的用途"。
>
> 卡面要求的第三类「数据表/常量（不进 RAM 面）」在本 351 B 内计数为 **0**：这段全是 RAM 格（零页 + 页 1），没有混入 ROM 常量表；ROM 表在 #93/D 面另账。

---

## 4. 切片建议（4 片 + 1 条不做）

切法约束：每片能独立提交、行为零变化、写面不重叠。**所有片都是声明层**（新建 `memmap/*_face.rs` + 在 `nesmap.rs` 注册 + `data/status/nes_map.json` 重生成），不改 `world/`、`frame/`、`samus/` 的读写路径。

### S1：零页「已消费族」37 B

- 字节：`$0091-$0092`、`$0098-$009F`、`$00A0-$00AF`、`$00E0-$00E7`、`$00FA`、`$00FE-$00FF`。
- Owner 增量：**+37**（Undeclared −37）。
- 写面：新建 `crates/legacy-core/src/memmap/zero_page_consumer_face.rs`；`memmap/mod.rs`；`memmap/nesmap.rs`（`entity_spans()` 增一项）；`data/status/nes_map.json`（`--write`）。
- 建议 assignee：**承宇实现**（规格已在 §2 与 asm 名里，A 级）。
- 风险：低。唯一交叉点是 `$00FE/$00FF` 与 `render/vram.rs` 的 PPU 影子写；声明层不改写路径。

### S2：`$B0-$DF` union 49 B

- 字节：`$0097`（CannonIndex，1 B）+ `$00B0-$00DF`（**同一 union，48 B**）。
- Owner 增量：**+49**。
- 写面：新建 `memmap/zero_page_union_face.rs`；`memmap/mod.rs`；`memmap/nesmap.rs`；`data/status/nes_map.json`。
- 建议 assignee：**拆骨先补规格（1 页：Mellow 4×8 字段 + 标题/介绍期分支 48 B 同址映射）→ 承宇实现**。
- 风险：中高。`$B0-$DF` 是**双分支 union**：分支①`Mellows` 4×8=32 B（`$B0-$CF`，第 2 槽的 `$C8-$CF` 与介绍期变量重叠）；分支②从 `$B0` 起重排 48 B 到 `$DF`（`SpareMemB0..D9`、`CrossMsl*`、`FlashScreen`、`IntroStarOffset`、`FadeDataIndex`、`SpriteLoadPending`、`IntroMusicRestart`…）。typed 面必须两个视图共存、把两份名字都写进 `SYMBOLS`；只建 32 B 的游戏期视图会把分支②的 16 B 尾巴（`$D0-$DF`）留在 face 外，S3 也不知道那段属于同一 union。

### S3：reserved/spare face 19 B

- 字节：`$00E8-$00E9`、`$00EE-$00EF`、`$00F1-$00F9`、`$00FB`（纯 spare 14 B）+ `$00EA-$00ED`（4 B 声音暂存）+ `$00F0`（ABStatus，1 B）= **19 B**。
- Owner 增量：**+19**。
- 写面：新建 `memmap/zero_page_reserved_face.rs`；`memmap/mod.rs`；`memmap/nesmap.rs`；`data/status/nes_map.json`。
- 建议 assignee：**承宇实现**（照 #113 的 `spare_face` 形：字段名 `_todo_<addr>`/`spare_<addr>`，C 级注 asm 原注释）。
- 风险：低。注意 `$EA-$ED` 虽是声音引擎暂存，但 Rust 侧用局部变量实现，本片只锁地址、不接管行为。

### S4：页 1 头部 6 B

- 字节：`$0100-$0105`。
- Owner 增量：**+6**。
- 写面：新建 `memmap/page1_head_face.rs`（或并入 `stack_page_face` 的 `$0108` 前段，但**并入会改已验收面**，建议新面）；`memmap/mod.rs`；`memmap/nesmap.rs`；`data/status/nes_map.json`。
- 建议 assignee：**拆骨先补裁定（1 页）→ 承宇实现**。
- 待裁：这 6 B 在 ROM 里只被 `ClearSamusStats` 的 16 B 清 0 环覆盖，无具名读；是否视作「栈顶保留区」（E，不进 typed）还是「清零保留变量」（C，可锁地址）。两种都能过门禁，需先定口径。

### S5：`$0110-$01FF` 240 B —— **不做 typed**

- 理由：既有裁定（`stack_page_face` 模块文档 + `nesmap.rs:340`）明确「零写空档 + 真栈，故意留 Undeclared」。栈是执行期瞬时值，typed 化没有语义收益，还会把 240 B 的 `Ephemeral` 判据改动引进来。
- 若 PMO 要账本上不再显示 Undeclared：另行开卡改 `nes_map_check` 增加 `Ephemeral` 类别（判据变更，不属于 typed 切片）。

### 汇总

| 片 | 字节 | Owner 增量 | 写面 | 建议 assignee |
|---|---|---|---|---|
| S1 | 37 | +37 | `zero_page_consumer_face.rs` + 注册 + 账本 | 承宇 |
| S2 | 49 | +49 | `zero_page_union_face.rs` + 注册 + 账本 | 拆骨规格 → 承宇 |
| S3 | 19 | +19 | `zero_page_reserved_face.rs` + 注册 + 账本 | 承宇 |
| S4 | 6 | +6 | `page1_head_face.rs` + 注册 + 账本 | 拆骨裁定 → 承宇 |
| S5 | 240 | 0 | 无（文档裁定） | — |
| 合计 | 351 | **+111** | | |

预期账本终态（若 S1–S4 全落）：Owner `1724+111=1835`、Unmodeled `197`、Undeclared `351-111=240`、View `23`；四项和保持 2295，比对面 2272 不变（口径同 #113/#131）。

---

## 5. 假设区（C 级）

- **C1**：`$D0-$D7` 的 seed 读点（`bank07:CC83 LDA $D0`）实为「清 0 环的间接读/写」还是真实消费，未逐字节核。推翻：在 `bank07:CC60-CC90` 反汇编看该 `LDA $D0` 是否被用作地址低字节。
- **C2**：`$00D9-$00DF` 被 asm 声明为 `SpareMemD9 ds7`，但 seed 有 `bank01:8BDB D5 DE CMP $DE,X`（零页带 X 索引，不是 `C5 DE` 零页直接寻址）。可能是 IDA 把 `$DE` 当零页基底 + X 索引而实际 X 恒 0、也可能是第三方汇编的 spare 声明过期。推翻：核 `bank01:8BDA-BDC` 前后文确认 X 取值（`ldx #$00` 或环计数）——若 X 恒 0，则 `$DE` 是真读，spare 声明需更正；若 X 遍历，则落到 `$DE+X` 的其他 spare 字节。
- **C3**：`$0100-$0105` 是「栈顶保留」还是「清零保留变量」未定（§4 S4 待裁）。
- **C4**：`$F0 ABStatus` 的 `bank07:C703 ASL $F0` 是否真为 `ABStatus` 的 RMW，还是同址被另一符号复用（asm 注 Never used 与 seed 读点冲突）。推翻：核 `prg7_engine.asm:1836` 前后上下文与 `bank07:C700-C710` 字节。
- **C5**：`$D8 IntroMusicRestart` 位于 `$B0-$DF` union 的**第二分支内**（`$B0+0x28`），而它又有标题流程的真实读写（`bank00:808C STA $D8`、`bank00:82DC LDA $D8`）。需确认「介绍期该字节」与「IntroMusicRestart」是否同一物（我倾向前者就是后者）。推翻：在标题流程里同时观察 `$D8` 与 `IntroMusicRestart` 逻辑（两次标题循环后重启音乐）的时序，或将 `bank00:8070-80A0` 与该分支字段表逐字节对读。

---

## 6. 复跑与自检命令

### 6.1 账本原样

```bash
python3 tools/nes_map_check.py --list | sed -n '1,20p'
```

期望首行 `Undeclared 351 B`，并出现 §1 的 4 条 `[账本]` 行。

### 6.2 细分求和（应与 351 对齐）

```bash
python3 - <<'PY'
seg = [('91-92',2),('97',1),('98-9f',8),('a0-af',16),('b0-df',48),
       ('e0-e7',8),('e8-ef',8),('f0-f9',10),('fa',1),('fb',1),
       ('fe-ff',2),('0100-0105',6),('0110-01ff',240)]
print('sum', sum(b for _, b in seg))
A = 2+8+16+8+1+2
B = 1+48+4+1+6
C = 2+2+9+1
E = 240
print('A',A,'B',B,'C',C,'E',E,'total',A+B+C+E)
PY
```

期望 `sum 351`、`A 37 B 60 C 14 E 240 total 351`。

### 6.3 段边界与已验收面不重叠

```bash
python3 - <<'PY'
done = {'#131':(0x7A,0x91),'#139':(0x34,0x7A),'#141':(0x93,0x97),'#138':(0x3D0,0x400)}
new = [('S1',0x91,0x93),('S1b',0x98,0xA0),('S1c',0xA0,0xB0),
       ('S1e',0xE0,0xE8),('S1f',0xFA,0xFB),('S1g',0xFE,0x100),
       ('S2',0x97,0x98),('S2b',0xB0,0xE0),
       ('S3',0xE8,0xF1),('S3d',0xF1,0xFA),('S3e',0xFB,0xFC),
       ('S4',0x100,0x106),('S5',0x110,0x200)]
for n,a,b in new:
    for k,(x,y) in done.items():
        if a < y and x < b: print('OVERLAP',n,k,hex(a),hex(b))
for i,(n,a,b) in enumerate(new):
    for m,c,d in new[i+1:]:
        if a < d and c < b: print('SELF-OVERLAP',n,m,hex(a),hex(b))
print('done checks complete')
PY
```

期望只打印 `done checks complete`（零 OVERLAP）。脚本同时用 `SELF-OVERLAP` 分支检查新切片彼此不重叠（S1/S1b/S1c/S1e/S1f/S1g、S2/S2b、S3/S3d/S3e、S4、S5 两两），输出应同样为零。

### 6.4 逐字节 asm 具名核对

```bash
grep -nE ';\$(91|92|97|98|9F|A0|AF|B0|CF|D8|E0|E7|EA|ED|F0|FA|FB|FE|FF)\b' refs/m1disasm/SRC/constants_ram.asm
grep -nE 'instanceof (SkreeProjectile|Mellow)' refs/m1disasm/SRC/constants_ram.asm
```

期望：第一条 15+ 行（首行 `691:DoorPaletteChangeDir`、末行 `820:PPUCTRL_ZP`）；第二条 3 行（`SkreeProjectiles`/`Mellows`/`RinkaSpawners`）。

---

## 7. 未覆盖 / 下游

- 本文件只做**规划**；S1–S4 的 typed 结构体字段布局、`SYMBOLS` 表、单测都没写（各实现卡负责）。
- `$B0-$DF` union 的第二分支在介绍期有一条**跨分支**的事实：`$D8 IntroMusicRestart` 既在第二分支里，又有标题流程的真实读写（`bank00:808C`/`bank00:82DC`）——规格卡必须决定它是第二分支的具名字段还是独立面，不能两边各声明一次（§5 C5）。
- `View` 面（23 B，only 0）不在本卡范围。
- 240 B 栈若要上账本，需先改 `nes_map_check` 判据（另卡）。
- 未端口逻辑清单（供 backlog 增补）：`UpdateAllMellows`（Mellows 4 槽 AI 未见 Rust 实现）、`UpdateAllCannons` 的 `CannonIndex` 跨帧语义（Rust 已用局部索引替代）。建议 #40 backlog 增补这两条时引用本文件 §2。
