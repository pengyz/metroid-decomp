# 实体持有自己的内存：目标架构与迁移方案

> 【2026-12-16 更正】架构路线已由 [modern-rewrite-charter.md](modern-rewrite-charter.md) 接替：项目按「现代化等价重写」推进——先建表现层契约测试并对齐基准，再在契约保护下做现代化改造；新实现以语义结构体与系统组织，不保留 NES 内存面/零页/字节布局建模。本文冻结于 `f922c960`（此时工作树无在途未提交改动），已完成批次与证据保留为历史记录，不再新开字节面批次。
> 状态：**supersede** `docs/design/ram-layer-retirement-plan.md`（该文已加日期更正注）。
> 起因：用户裁定——「把 `mem.read_mem` 改成 `mem.ctrl_shadow`，是把通用读写语义替换成了操作语义，但 mem
> 这个实体还在，和我的诉求不对应。我的要求是**不存在全局 mem 对象，每个类有自己的内存，比如 Samus、Enemy，
> 它们不会在内部把内存写入全局**」。
>
> 本版（v3）针对两轮对抗复核（agent-10 11 条、agent-11 7 条阻断）逐条订正。所有数字均为**实测**：
> `python3 tools/nes_map_check.py --list`、`python3 gates/cli.py status`、`python3 tools/raw_surface.py`、
> `grep -c 'mem\.'` 等命令输出，非估算。

## v3.2 更正（2026-12-16，批次 9 取证）

> 【2026-12-16 更正】v3/v3.1 把 `$01D0-$01FF`（48 B）记为「HUD 暂存 → `Hud` 字段」。**这是错的**：
> 该 48 B 是 **6502 硬件栈**（`docs/spec/stack-face-0108.md` §0 段 C：只能 ephemeral；
> `crates/legacy-core/src/memmap/stack_page_face.rs` 裁定：php/pha/jsr/rts 隐式写、Rust 侧不存在此栈、
> 留 `Undeclared` 不声明；`memmap/nesmap.rs:340/353` 同裁定）。`ui/hud.rs` 写的是 `$0200+x`（OAM 影子）、
> 读 `$0106/$0107/$010A/$010B`，与 `$01D0` 无关。因此：
> - 实体归属分母 **350 → 302 B**（World 197 + Elevator 103 + Render 2；Hud 0 B）；
> - `$01D0-$01FF` 48 B 记入 `entity_ownership.json` 的 `excluded`（不进实体，仍是 nes_map 的 Undeclared）；
> - `Hud` 骨架删除 `buffer: [u8; 48]`，`Hud::SPANS = &[]`（见 `crates/legacy-core/src/entity/mod.rs`）；
> - 「350 B 全是活状态」的措辞按此订正：302 B 是实体活状态，48 B 是栈（ephemeral 真相归 oracle）。
>
> 另记待办（未在本批改动）：`Elevator` 的 103 B 是按 `elevator.rs:425`/`update.rs:75` 的粗桶归类；
> asm 逐名为 `$0091=DoorPaletteChangeDir`、`$0092=MetroidOnSamus`、`$0097=CannonIndex`、
> `$0098-$009F=MotherBrainStatus..MotherBrainFlashDelay`、`$00A0-$00AF=SkreeProjectiles 4×4`、
> `$00B0-$00CF=Mellows 4×8`（同址另见 `SpareMemB0/$00B1-$00B6`、`SpareMemB7/B8/BB/BE`、`CrossMsl0to3SlowDelay`、
> `CrossMsl4to7SpawnDelay`、`SecondCrosshairSprites`）与 `$00C0-$00C7=FlashScreen/PaletteDataIndex/
> ScreenFlashPaletteIndex/IntroStarOffset/FadeDataIndex/CrossExplodeLengthIndex/IsUpdatingCrossExplode`、
> `$00C5=SpareMemC5`、`$00C8=SpriteLoadPending`、`$00C9-$00CF=SpareMemC9/CB/CC/CD/CE/CF`、`$00D0-$00D3/$00D7/$00D9=SpareMem*`、`$00D8=IntroMusicRestart`、
> `$00E0-$00E7=APURegisterPtr/SoundRoutineTablePtr/SFXDataPtr/SoundRoutinePtr/GetSoundRoutineDataPtr/
> MusicChannelBase`、`$00E8-$00EF=SpareMemE8/Cntrl0Data/VolumeEnvelopeIndex/VolumeEnvelopePtr/SpareMemEE`、
> `$00F0=ABStatus`、`$00F1=SpareMemF1`、`$00FA=MirrorCntrl`（World 已在用：`ram_map.rs:79`、
> `world/elevator.rs:159-160/347-348`、`world/update.rs:75/83/92-93`）、`$00FB=SpareMemFB`
> （`constants_ram.asm:690-815`；`out/M1_NES_NTSC.sym`）。
> 实现字段前必须先按 asm 逐名重归属到正确实体（World/Enemies/Title/Sound/…），不得把这 101 B 全当 Elevator 字段。
>
> 【2026-12-16 更正 v3.3（批次 10 取证，`docs/spec/entity-ownership-0091-00fb.md` §9 裁定）】v3.2 的 103 B
> 已逐字节盘点并裁定：`$0091-$0092` 与 `$0097-$00FB` **不是 Elevator 字段**——
> World 2 B（$0091 DoorPaletteChangeDir、$00FA MirrorCntrl）+ Samus 1 B（$0092 MetroidOnSamus）+
> Enemies 25 B（$0097 CannonIndex、$0098-$009F MotherBrain、$00A0-$00AF SkreeProjectiles）+
> SharedZp 44 B（$00B0-$00CF 与 Title 的 phase union、$00E0-$00E7/$00EA-$00ED 声音零页）+
> Title 6 B（$00D0-$00D3/$00D7/$00D8）+ Frame 1 B（$00F0 ABStatus）；另 **24 B 零访问 SpareMem 出账**
> （$00D4-$00D6、$00D9-$00DF、$00E8-$00E9、$00EE-$00EF、$00F1-$00F9、$00FB）。实体分母
> **302 → 278 B**（278 实体 + 24 零访问排除 + 48 栈 = 350）。「302 B 全是活状态 / 0 scratch」措辞作废：
> 278 B 中仍有只写位（$D0-$D3/$D7）与瞬时 scratch（$E0-$EF 声音指针，`docs/spec/sound-ram-face.md` §1）；
> `$B0-$DF` union 实际宽 48 B（Mellow 分支 $B0-$CF，Title 分支 $B0-$DF）；`GameState` 无 `sound` 顶层实体，
> 声音零页落 `shared_zp`。两处 Rust 错址（`frame/tick.rs:562` 0x0027→0x00F0、`world/room_load.rs:91`
> 0x002B→0x0091）列为批次 10 前置修复。
>
> 【2026-12-16 更正 v3.5（用户裁定：不建模零页机制，m06733/m06772）】零页是 6502 寻址方式，不是游戏语义；
> 本方案**不对零页机制建模**，并撤销批次 11 首版「按内存布局建实体字段」的做法：
> - **运行期只保留语义状态**：Mellow 4 槽 → `Enemies.mellows: [Mellow; 4]`；Title 的 12 个活跃字段 → `Title`；
>   MotherBrain 状态机 → `Enemies.mother_brain_state`（`$0099`/`$009A` 同址多义按语义分别暴露访问器，
>   跨阶段残值依赖显式记录：`$009A` 进入消融不重置）；例程临时量/指针（声音引擎 `$00E0-$00E7`、`$00EA-$00ED`）
>   改为局部/参数/返回值，不建实体字段；只写不读保留字节（`$00B7/$00CF/$00D0-$00D7/$00D9-$00DF/$00F0`）不入字段。
> - **地址只出现在两处**：`from_nes`/`write_nes` 装载/投影边界，以及证据账本（`entity_ownership.json` / `nes_map.json`）。
>   代码里不出现零页数组、零页寻址、`_zp` 后缀结构、union 视图容器（`SharedZp`/`MellowOrTitleZp`/`SoundZp` 删除）、
>   地址表常量（`::SPANS` 删除）。
> - 归属账本升级 **v4 分类**（`tools/entity_ownership.py --check`）：**258 B 语义实体**（owner 口径 World 199 +
>   Samus 1 + Enemies 53 + Title 12 + Render 2；其中 9 B 是 Enemies/Title phase-shared，唯一字节 258）+ **92 B 排除**
>   （write-only 18、scratch 12、zero-access 14、stack 48）；258 + 92 = 350。
> - `FrameState` 删除 `ab_status`（$00F0 只写非语义）；`RenderState` 的 `$00FE/$00FF` 影子改名
>   `staged_mask`/`staged_ctrl`（语义 = 下一 vblank 提交值）。明细见 `docs/spec/entity-ownership-0091-00fb.md` §10。

>
> 【2026-12-16 更正 v3.4（v-b10 复核 B1 后）】v3.3 的「24 B 零访问 SpareMem 出账、分母 278」**是错的**：
> `$00D4-$00D6`、`$00D9-$00DF`（10 B）被 `ClearRAM_33_DF`（`prg7_engine.asm:493-502`，`$33-$DF`）、
> MoreInit 清环（`:1860-1862`，`$7A-$DE`）、DestroyEnemies（`:1952-1955`，`$97-$DE`）在 gameplay 运行期
> 写 0，Rust 已移植（`title/bridge.rs:663-665`、`world/room_load.rs:23-24`、`world/elevator.rs:419-420`）。
> 判据定为 **gameplay 运行期读写（含具名引用与按索引清环；不含开机 `$0000-$07FF` 全清）**：
> - 真正零访问 = **14 B**（`$00E8-$00E9`、`$00EE-$00EF`、`$00F1-$00F9`、`$00FB`）→ 排除；
> - 10 B 清环写入归 `title`（`$00D0-$00D3`、`$00D4-$00D6`、`$00D7`、`$00D8`、`$00D9-$00DF` 共 16 B）；
> - 实体分母 **302 → 288 B**（World 199 + Samus 1 + Enemies 25 + SharedZp 44 + Title 16 + Frame 1 + Render 2）；
>   排除合计 **62 B** = 14 零访问 + 48 栈（288+62=350）。
> 明细与理由见 `docs/spec/entity-ownership-0091-00fb.md` §2.4/§5.1/§9.1/§9.2。

## 摘要

现在全部游戏状态存在一个全局字节容器里，实体只是"往里读写的视图"。本方案把内存所有权交还给实体：
`Samus`、`Enemy` 各自持有类型化字段，方法体内只碰 `self`；NES 字节布局只在**装载**与**投影**两个边界出现，
供 oracle 逐帧对拍。

与旧方案（typed 访问器）的根本区别：**typed 访问器只消灭地址字面量，没消灭全局容器**——那不是目标。

**本版最重要的订正（v2 的错误前提）**：v2 说"350 未建模字节是 zero-page 临时量/栈/OAM 影子，直通即可"。
**这是错的**——那三块早已是 Owner（`zero_page_face` 51 B、Page1Residual、OamShadow），不在 350 里。
按 v3.5 口径，350 B = **258 B 语义实体状态**（World 199 + Samus 1 + Enemies 53 + Title 12 + Render 2，
owner 口径；其中 9 B 是 Enemies/Title phase-shared，唯一字节 258）+ **92 B 排除**
（write-only 18、scratch 12、zero-access 14、stack 48）；**不对零页机制建模**，运行期只留语义状态，
地址只出现在装载/投影边界与证据账本（见文首 v3.5、§2.3、§2.4 与 `docs/spec/entity-ownership-0091-00fb.md` §10）。

---

## 1. 现状：内存归属是倒的

```
现在（全局内存 + 视图）                    目标（实体内存 + 边界投影）

  Manager                                   GameState
   ├─ NesStorage (RAM 0x800 + WRAM 0x2000)   ├─ samus:     Samus   ──┐
   ├─ Samus<'_>  ─┐                          ├─ enemies:   Enemies   │  实体只碰自己的字段
   ├─ Ens/EnsExtra│ 全是"往里读写"的视图       ├─ world:     World   ──┘
   ├─ World       │                          ├─ render:    Render
   ├─ FrameState ─┘                          ├─ oam:       Oam      ($0200-$02FF)
   └─ 全部状态都在一个字节数组里               ├─ apu_log:   ApuLog   (APU 寄存器写日志)
                                              ├─ hud:       Hud      (无 RAM)
                                              ├─ title:     Title    (标题/准星语义状态 12 B)
                                              ├─ frame:     FrameState (帧/迭代语义状态；无零页只写位)
                                              └─ 小面: samus_projectiles / sound_init /
                                                       health_change / object_globals /
                                                       stack_page

                                              边界（不进入游戏运行期）
                                              ① 装载：NesImage → 实体字段
                                              ② 投影：实体字段 → NesImage（只给 oracle）
```

| 现状 | 问题 |
|---|---|
| `Manager` 持有 `NesStorage`（`[u8; 0x800]` RAM + `[u8; 0x2000]` WRAM） | 所有状态在一个字节数组里 |
| `Samus<'a> { mem: &'a mut Manager }` | Samus 不持有任何状态，只是全局内存的借用视图 |
| `mem.enemy82()` / `mem.ctrl_shadow()` 等 typed 访问器 | 地址换成了方法名，**容器没变**；仍是"全局内存换皮" |
| `data/status/nes_map.json`：face 2272 B = Owner 1922 + View 23 + **Unmodeled 197 + Undeclared 153** | **350 字节无 typed 归属**——其中 258 B 是语义实体状态、92 B 出账（write-only 18、scratch 12、zero-access 14、stack 48；见 §2.4 与文首 v3.5） |
| 生产面裸调用 **531 处 / 20 文件**（raw-surface 门禁） | room_draw 112、elevator 93、projectile 63、boot 46、hud 36、room_load 36、nmi 30、spawn 26、oam 17、bridge 14、gfx 10、camera/mod 10、sound/hook 9、update 9、door 7、enemy_sprite 4、vram 4、camera/scroll 2、statue 2、engine 1 |

---

## 2. 目标架构

### 2.1 内存归属（完整字段集——v2 只列 7 个，装不下）

```rust
pub struct GameState {
    pub samus:     Samus,
    pub enemies:   Enemies,          // 见下（12 个双存储面槽 + 4 个爆散 + 2 个 boss 槽）
    pub world:     World,            // 房间 / 滚动 / 地形 / 房间缓冲 / 对象池尾部
    pub render:    Render,           // PPU：CHR 8KB + nametable + palette + scroll + ppuctrl + ppumask + mirror
    pub oam:       Oam,              // $0200-$02FF（256 B 精灵表）
    pub apu_log:   ApuLog,           // APU $4000-$4017 写日志（写序/写次/字节值保真）
    pub frame:     FrameState,       // 帧计数 / 手柄 / 区域 / NMI / 中断相位 / 迭代级状态（iter_gates、work_cycles、lag_phase）
    pub hud:       Hud,              // 不持有 RAM
    pub title:     Title,            // 标题/准星语义状态 12 B（v3.5）+ 控制面状态机（见 2.1.3）
    // 注：v3.5 删除 `elevator: Elevator` 顶层实体——$0091/$0092/$0097-$00FB 已按 spec §9 重归属
    // （World/Enemies/Samus/Title/Render）；零页不建模（§2.3），不再有 shared_zp 顶层实体。
    // 既有 typed face（8 个）逐个给家：
    pub samus_projectiles: [SamusProjectile; 6],  // $03D0-$03FF（48 B）
    pub sound_init: SoundInit,       // $0683/$0684（SoundInitFlags）
    pub health_change: HealthChange, // $006E/$006F
    pub object_globals: ObjectGlobals, // $004B/$005A/$005B
    pub scroll_blocks: ScrollBlocks, // $006C/$006D
    pub tile_blasts: TileBlasts,     // $0500-$05BF
    pub room_sprite_tables: RoomSpriteTables, // $0700-$077F
    pub stack_page: StackPage,       // $0108-$010F
}
```

**2.1.1 `Samus`**（沿用现有 `SamusState` 字段集，`crates/legacy-core/src/samus/state.rs:182-230`，含非 RAM 行为字段）：

```rust
pub struct Samus {
    status: SamusStatus,          // 具名类型（enum）
    speed_y: i8, speed_x: i8,     // $0308/$0309
    accel_y: i8, accel_x: i8,     // $0314/$0315
    pos: Position,                // $030C/$030D/$030E
    anim: Anim,                   // $0303-$0306
    radius: Radius,               // $0301/$0302
    on_elevator: u8,              // $0307
    is_hit: u8, on_screen: u8,    // $030A/$030B（位域保持 u8）
    jump_disp: u8,                // $030F
    sub: SubPixel,                // $0310-$0313
    horz_speed_max: u8,           // $0316
    vitals: SamusVitals,          // $0106/$0107 —— u16 BCD，不是 u8
    load_consumed_frame: bool,    // 非 RAM：行为相位记账
    deferred_horz_px: i16,        // 非 RAM：行为相位记账
}
```

**2.1.2 `Enemies`（v2 漏了 `$04C0-$04FF`，且把 `$0406` 标错）**：

实测布局（`crates/legacy-core/src/memmap/object_slot_face.rs:10-16`）：

| 地址段 | 对象 | 槽数 × 步长 |
|---|---|---|
| `$0400-$045F` | `Ens`（敌本体） | 6 × 16 B |
| `$0460-$04BF` | `EnProjectiles`（敌弹，同 `En` 布局） | 6 × 16 B |
| `$04C0-$04DF` | `EnExplosions`（爆散，只有 8 B） | 4 × 8 B |
| `$04E0-$04EF` | `EnMotherBrain` | 1 × 16 B |
| `$04F0-$04FF` | `EnMellowHandler` | 1 × 16 B |

WRAM 侧扩展（`crates/legacy-core/src/state.rs:102-110`）：`$6AF4 + slot*16`，每槽 16 B。

**WRAM 侧真实表布局（A 级，`refs/m1disasm/out/M1_NES_NTSC.sym` + `constants_ram.asm:1294-1298`）**：

| WRAM 地址段 | 对象 | 槽数 × 步长 | sym 锚 |
|---|---|---|---|
| `$6AF4-$6B53` | `EnsExtra` | 6 × 16 B | sym:12485 `EnsExtra.0` |
| `$6B54-$6BB3` | `EnProjectilesExtra` | 6 × 16 B | sym:12588（**独立 instance**） |
| `$6BB4-$6BD3` | `EnExplosionsExtra` | 4 × 8 B | sym:12691 |
| `$6BD4-$6BE3` | `EnMotherBrainExtra` | 1 × 16 B | sym:12728 |
| `$6BE4-$6BF3` | `EnMellowHandlerExtra` | 1 × 16 B | — |

`EnsExtra` 与 `EnProjectilesExtra` 是**两张独立表**（`instanceof EnExtra 6` 各一次），
但地址连续且步长同为 16 B，故 `$6AF4 + slot*16`（slot 0..11）恰好覆盖两表；
boss 两槽的 WRAM 面是各自独立表（`$6BD4`/`$6BE4`），**不在** 12 槽步长公式内。

**归属裁定（v3.1，R2）**：`Enemy` 是**单 struct、双存储面**——每个 `Enemy` 槽同时拥有
RAM 面 16 B（`$0400 + i*16`）与 WRAM 面 16 B（`$6AF4 + i*16`），共 32 B。
v3 曾拆成 `ens:[Enemy;6]`（RAM）+ `extra:[EnemyExtra;12]`（WRAM），导致 `$6B02 type_flags`
（offset14，落在 `EnemyExtra` 的 9 B 区间 `$6AFB-$6B03` 内）被两个 struct 同时声明。
**选 (A)：`Enemy` 单 struct 拥有 RAM+WRAM，删 `extra` 数组**，EnsExtra 的 9 B 字段全部并入 `Enemy`。
与现有 `enemy/state.rs` 的 `Enemy = EnsExtra 16 B` 句柄一致，改名成本最低。

```rust
pub struct Enemies {
    slots:      [Enemy; 12],      // 每槽双存储面：RAM $0400+i*16 + WRAM $6AF4+i*16
                                   //   i=0..5 → Ens（$0400-$045F / $6AF4-$6B53）
                                   //   i=6..11 → EnProjectiles（$0460-$04BF / $6B54-$6BB3）
    explosions: [Explosion; 4],    // RAM $04C0+i*8 + WRAM $6BB4+i*8（各 8 B）
    mother_brain: Enemy,            // RAM $04E0 + WRAM $6BD4（各 16 B）
    mellow:      Enemy,             // RAM $04F0 + WRAM $6BE4（各 16 B）
}

/// 敌槽：**两个面各一个具名子结构**（批次 1 落地形态）。
pub struct Enemy {
    pub ram:  EnemyRam,   // $0400+i*16（Ens 16 B）
    pub wram: EnemyWram,  // $6AF4+i*16（EnsExtra 16 B）
}
```

> **落地形态订正（批次 1）**：上面的「平铺 30 字段」草案改成 `ram`/`wram` 两个具名子结构——
> 两个面的字段集不同（`EnExtra` 有 `type`/`jumpDsplcmnt`，`En` 有 `health`/`weaponAction`），
> 平铺后分不清哪个字节属于哪一面。字段清单以 `crates/legacy-core/src/entity/enemy.rs` 为准
> （`EnemyRam` 16 字段 / `EnemyWram` 16 字段，逐字段带 asm 锚）。

**`$0406` 三语义（v2 只处理了 `$6B02`）**：`DATA06` 同时是 `chunkyExplosionTimer` / `movementInstrIndex` /
`speedSubPixelY`（`enemy/state.rs:22-26`）。纪律是**分别暴露、不合并命名**（`frame/memory.rs:1031-1034`）：
实体内保留 `data06: u8` 一个字段，但**读侧按语义分成三个方法**
（`chunky_explosion_timer()` / `movement_instr_index()` / `speed_subpixel_y()`），
方法名带证据指针；**不**把它拆成三个字段（那会假装有三个独立存储）。

**不设 `EnemyType`/`Action` 这类 enum**：type 字节是位域（`&0x0F`、`:337 &0x1F`、`:714 &0x3F`、
`:718` 写 0/$20、`pipe_bug_hole.rs:98` 写 0xFF），enum 表达不了位操作；也没有单一 `action` 字节
（Ens 布局是 MOVEMENT_INDEX=8 / WEAPON_ACTION=14 / DELAY=9）。

**2.1.3 控制面（~20 个 Manager 字段，`state.rs:135-215`）**：

`title_cursor` / `title_spin` / `deferred_screen_on` / `check_password_pending` / `room_load_*` /
`room_draw_*` 等——它们是**状态机状态**，不是地址映射，按域收进 `Title` / `RoomLoadState` /
`RoomDrawState` 子结构，**不再挂在 `Manager` 上**。

**归属订正（v3.1，R5）**：`iter_gates` / `work_cycles` / `lag_phase` 是**帧/迭代级状态**（不是标题态），
归 `FrameState`；`Title` 只收真标题态（`title_cursor`/`title_spin`/`deferred_screen_on`/`check_password_pending`）。

### 2.2 三条规则

1. **实体方法只碰 `self` 的字段**：`impl Enemy { fn move_x(&mut self, dx: i8) { … } }`，
   方法体内不出现 `mem`、不出现 `read_ram`/`write_ram`。
   **注意**：单槽 `Enemy` 写不了别的槽。跨槽写必须在 `Enemies`（数组）层做：
   `impl Enemies { fn step_slot(&mut self, i: usize, …) { self.ens[j].x = … } }`。
2. **跨实体靠显式传参**（Rust 不相交字段借用天然支持）：

```rust
impl Enemies {
    fn step(&mut self, samus: &Samus, world: &mut World, oam: &mut Oam, apu: &mut ApuLog) { … }
}
// 调用侧：state.enemies.step(&state.samus, &mut state.world, &mut state.oam, &mut state.apu_log);
// 各字段是 GameState 的不相交成员 ⇒ 借用检查器放行，不需要全局内存
```

3. **NES 字节布局只活在两个边界**：装载（`NesImage` → 实体字段）与投影（实体字段 → `NesImage`，
   只服务 oracle）。

### 2.3 zero-page 不是要建模的机制：只保留语义状态（v3.5，用户裁定）

NES 原版把 6502 零页 `$0000-$00FF` 当"共享寄存器"。零页只是**寻址方式**，不是游戏语义；
本项目（用户裁定 2026-12-16，m06733/m06772）**不对零页机制建模**：运行期代码不出现零页数组、
零页寻址、`$00xx` 运行期读写路径、`_zp` 后缀结构或 union 视图容器。`zp` 只允许出现在装载/投影边界的
地址注释与证据账本里。

| 零页用法（实测） | 是否建模为状态 | 处理 |
|---|---|---|
| 例程内临时量/指针（声音引擎 `$00E0-$00E7`、`$00EA-$00ED`；`$00/$01` 作 `decide_anim` 即时量） | 否 | 局部变量 / 参数 / 返回值（`enemy/framework.rs:868-895` 已有先例）；账本记 `scratch` |
| 跨例程/跨帧共享的真实状态（`$00/$01` 作 16 位指针：`title/intro.rs:58/61`、`frame/nmi.rs:110`、enemy 三域写） | 是 | 归语义所属实体字段（按调用链取证后落到对应实体）；**不建**一个 `SharedZp` 顶层实体 |
| 多语义同址字节（`$0099` QtyHits/DeathStringID/TimeBombCounter、`$009A` AnimBrainDelay/DeathInstrID） | 是 | 一个字节一份存储；**按语义分别暴露访问器、不合并命名**（`frame/memory.rs:1031-1034` 现行纪律）；跨阶段残值依赖须取证并显式记录（`$009A` 进入消融不重置：`prg3_tourian.asm:1238` `inc MotherBrainDeathInstrID`） |
| phase union（`$00B0-$00DF`：Mellow 4×8 vs Title 状态；`$00B0-$00CF` 两边都活） | 是，按两个实体各自的语义 | Mellow → `Enemies.mellows: [Mellow; 4]`；Title → `Title` 12 个活跃字段；**不建** `MellowOrTitleZp` union 容器；地址映射只在边界与账本（账本这 9 B 记双 owner） |
| 只写不读保留字节（`$00B7/$00CF/$00D0-$00D7/$00D9-$00DF/$00F0`） | 否 | 不入字段；账本记 `write-only`（对拍需要时由边界/清环代码写 0；`$00F0` 由 `frame/tick.rs:562` 的 `area_init` 边界写保留） |
| 无任何访问的保留字节（`$00E8-$00E9/$00EE-$00EF/$00F1-$00F9/$00FB`，14 B） | 否 | 账本记 `zero-access` |
| 6502 硬件栈 `$01D0-$01FF`（48 B） | 否 | 账本记 `stack`（ephemeral，不归实体） |

**关键裁决**：v3/v3.4 把"有地址就要有字段"当默认是错误方向；判据是**语义是否在运行期成立**。
§2.4 的 350 B 分母仍是完备性账本，但账本是**证据**（哪些地址承载哪个实体的语义/排除类别），不是代码结构。

### 2.4 与 ROM 物理内存的映射（不丢 oracle；**258 B 语义实体 + 92 B 排除**，v3.5）

**接口在 `NesImage` 级，不是 `&[u8; 0x800]`**：Enemy 的 status/type/radius/anim 在 **EnsExtra = WRAM
`$6AF4`**（`crates/legacy-core/src/state.rs:102-110` 投影到 `0x6AF4 + slot*16 + off`），只给 2KB RAM 装不出来。

```rust
// 边界集中在私有模块 entity/projection.rs：
//   - 地址常量（RAM/WRAM 基址、槽长、零页地址）只在这里出现；
//   - 领域类型不提供「任意基址」参数，装载/投影只按固定槽表读写；
//   - entity/mod.rs、entity/enemy.rs、entity/world.rs 只留语义字段与类型方法。
//   Enemies::from_nes(&NesImage) / write_nes(&mut NesImage)
//   World::from_nes(&NesImage)   / write_nes(&mut NesImage)
//   Title::from_nes(&NesImage)   / write_nes(&mut NesImage)
```

**350 B 分解（`python3 tools/entity_ownership.py --check` 实测，v3.5：258 B 语义实体 + 92 B 排除）**：

| 类别 | 地址段 | 字节 | 实际内容 | 语义归属 / 排除 |
|---|---|---|---|---|
| **语义 197 B（Unmodeled）** | `$0317-$03CF` | 185 | **对象池尾部**（门/子弹/道具，`object.rs:11`） | `World` |
| | `$0033/$0037-$0038/$0039-$003A` | 5 | room_ram 相关（`room_ram.rs:162`） | `World` |
| | `$0049` | 1 | `SCROLL_DIR`（`ram_map.rs:75`） | `World` |
| | `$004F-$0052` | 4 | `MAP_POS_Y/X`、`SAMUS_SCR_X/Y`（`ram_map.rs:307/:308/:326/:330`） | `World` |
| | `$00FC/$00FD` | 2 | Camera（`camera/mod.rs:96`） | `World` |
| **语义 61 B（Undeclared）** | `$0091` | 1 | DoorPaletteChangeDir | `World` |
| | `$0092` | 1 | MetroidOnSamus | `Samus` |
| | `$00FA` | 1 | MirrorCntrl | `World` |
| | `$0097-$00AF` | 25 | CannonIndex 1 + MotherBrain 状态机 8 + SkreeProjectiles 16 | `Enemies` |
| | `$00B0-$00CF` | 32 | Mellow 4 槽语义：19 B 独占 + 9 B 与 Title phase-shared + 2 B Title 独占（$BF/$C7）+ 2 B write-only（$B7/$CF） | `Enemies` / `Title`（9 B 共享）；$B7/$CF 排除 |
| | `$00D0-$00DF` | 16 | Title $D8 IntroMusicRestart 1 B + write-only 15 B（$D0-$D7/$D9-$DF） | `Title` 1 B；其余排除 |
| | `$00FE-$00FF` | 2 | PPUMASK/PPUCTRL 下一 vblank 提交值（`room_load.rs:32`、`frame/memory.rs:198`） | `Render`（`staged_mask`/`staged_ctrl`） |
| **排除 92 B** | `$00B7/$00CF/$00D0-$00D7/$00D9-$00DF/$00F0` | 18 | 只写不读保留字节（`constants_ram.asm:811` "Never used" 等） | `write-only` |
| | `$00E0-$00E7` / `$00EA-$00ED` | 12 | 声音引擎例程指针/临时量（`docs/spec/sound-ram-face.md` §1/§2.4） | `scratch`（→ 局部/参数） |
| | `$00E8-$00E9/$00EE-$00EF/$00F1-$00F9/$00FB` | 14 | gameplay 零访问 SpareMem | `zero-access` |
| | `$01D0-$01FF` | 48 | 6502 硬件栈（`stack-face-0108.md` §0 段 C） | `stack` |

**结论（v3.5）**：语义实体 258 B（owner 口径 World 199 + Samus 1 + Enemies 53 + Title 12 + Render 2；
phase-shared 9 B 双计，唯一字节 258）；排除 92 B（write-only 18 + scratch 12 + zero-access 14 + stack 48）；
258 + 92 = 350。**账本不驱动代码结构**：规则字段名与边界见
`docs/spec/entity-ownership-0091-00fb.md` §10。

明细与历史更正（v3.3 278 B / v3.4 288 B 已作废）见
`docs/spec/entity-ownership-0091-00fb.md` §9.2 与 §10。

**恒等判据（v3 重写，分三档）**：

1. **边界恒等**（**需新建测试**）：`to_nes(from_nes(x)) == x`，x = oracle 实测的 `NesImage`
   （RAM 0x800 + WRAM 0x2000）。现状只有 per-face 往返
   （`object_slot_face.rs:680 face_round_trip_is_byte_exact`、`spare_face.rs:219`、
   `enemy_ai_zero_page_face.rs:296`），**没有 GameState 级测试** ⇒ 必须新建。
   v3.5：phase-shared 字节（`$00BC-$00BD/$00C0-$00C4/$00C6/$00C8`）按阶段分别验证——单次投影
   不能同时表达 Enemies 与 Title 两个阶段，需阶段选择器；排除字节（write-only/scratch/zero-access/stack）
   不参与往返。
2. **运行等价**：推进 N 帧后 `to_nes(state)` 与 Mesen2 实测 RAM **逐字节相等**。
   **现状：仓内没有 ram.hex 逐字节比对门**（rust_screenshot 与 scenario_capture.lua 都产出
   ram.hex，但没有工具比对；L4 只比像素）⇒ **必须新建 `tools/ram_hex_diff.py`**，
   否则这不是门禁而是手工比对。
3. **未建模字节**：v2 的"直通"取消；**258 B 语义实体按上表（§2.3/§10）给实体字段**，92 B 出账
   （write-only 18 + scratch 12 + zero-access 14 + stack 48）。

**现有证据工具保留并适配**：

| 工具 | 现状 | 实体化后 |
|---|---|---|
| oracle 逐帧 RAM dump | 比全局 Manager 字节 | 比 `to_nes()` 输出，逐字节不变 |
| `ram.hex` / `ppu.hex` 腿 | `snapshot_nes()` 起底 | 同上；`ppu.hex` 来自 `GameState.render`（**注意名表排布依赖 `rs.mirror`**） |
| L3 `WATCH_FACES` | zp `$0000-$00FF` + iram `$0100-$07FF` + **wram 全 8KB** + pw `$6988-$69B3` | zp/iram/wram 由投影提供；wram 全 8KB 含房间缓冲 $6000-$67FF |
| `--state-out` 结构化快照 | 实体字段 | 不变 |
| 独立 hex 文件 | `.gitattributes` 标 `-diff` | 不变（不作 diff 载体） |

**L3 legacy-core 腿现状**：`gates/cli.py status` 明说 L3 **legacy-core 腿未启用**（S5 生成
`analysis/dump/*.frames.jsonl` 后才自动启用）。所以每批验收**不能**写成"oracle 逐帧对拍"；
本方案的可执行判据是 **新建 ram.hex 逐字节比对门 + GameState 级边界恒等测试 + 运行等价**，
S5 落地后再把逐帧对拍接回来。

---

## 3. 迁移策略

### 3.1 批次顺序（按实体化重排，supersede 旧计划；**v3 修依赖倒置**）

> 本方案取代 `docs/design/ram-layer-retirement-plan.md` 的"typed 访问器"路线。旧文已加日期更正注。

**v3 的关键修正**：v2 的线性顺序假设了不存在的前置——**敌域代码依赖
samus(16)/frame_count(14)/object(7)/room(3)/camera(2)/mb_hi(1)**，而这些在批次 2-5。
批次 1 要么违规传 `&mut Manager`（违反规则 1/3），要么提前造出 `World`/`Samus`/`Oam`/`ApuLog`
类型骨架。⇒ **每批拆成两阶段**：

- **阶段 A（类型骨架先行）**：把该批依赖的**其它实体**的类型定义先立起来（字段 + 装载/投影 +
  空实现），逻辑仍留在原处。骨架允许 `todo!()`/`unported!` fail-loud。
- **阶段 B（逻辑迁移）**：把该批的裸调用迁到实体方法，实体内零 `read_ram`/`write_ram`。

| 批次 | 域 | 依赖（实测） | 理由 |
|---|---|---|---|
| **0** | **归属表 + 类型骨架**（纯文档 + 骨架，零风险） | — | 350 B（v3.5：258 B 语义实体 + 92 B 排除：write-only 18 + scratch 12 + zero-access 14 + stack 48）+ 531 裸调用族的"字节→实体"归属表；同时立 `World`/`Samus`/`Oam`/`ApuLog`/`Render`/`Hud`/`Title`/`FrameState` 的类型骨架（阶段 A；不建零页实体/union 容器）。没有这两件，任何批次的"迁移完成"都不可证 |
| 1 | enemies / explosion | samus(16)/frame(14)/object(7)/room(3)/camera(2)/mb_hi(1) | 依赖骨架在批次 0 已立；本批做阶段 B（195 处已迁，真工作是实体持有 + `$0406` 三语义 + `$00/$01` 具名字段） |
| 2 | world | enemies/samus/frame/render | 269 处（room_draw 112 + elevator 93 + room_load 36 + camera 10 + update 9 + door 7 + statue 2） |
| 3 | title / sound | frame/world | 重开已关闭批次：typed 访问器是过渡态，实体化要在它们之上再做一层 |
| 4 | samus | world/frame | 已关闭批次 5；还登记着 `OnFrozenEnemy` 写点未移植（冻敌挡重力死代码） |
| 5 | frame / render / memmap | 全部 | 77（boot 46 + nmi 30 + engine 1）+ 35（present_nes/oam 17 + gfx 10 + enemy_sprite 4 + vram 4） |

**批次 0 归属表的格式与验收**（v2 没写）：

- **格式**（v4，v3.5）：`data/status/entity_ownership.json`，语义每条 = `{start, len, kind, owners, evidence, refs}`
  （`owners` 是实体集合：`World`/`Samus`/`Enemies`/`Title`/`Render`；phase-shared 字节记两个 owner）；
  排除每条 = `{start, len, kind, class, reason, refs}`，`class ∈ {write-only, scratch, zero-access, stack}`；
- **产出者**：`tools/entity_ownership.py`（读 `nes_map.json`，规则逐条带证据指针；`--check` 机械对账）；
- **验收命令**：`python3 tools/entity_ownership.py --check`（与 `nes_map.json` 对账：350 B 全覆盖、无重叠、
  无遗漏；258 B 语义实体 + 92 B 排除（write-only 18 + scratch 12 + zero-access 14 + stack 48）；
  与 `raw_surface.py --list` 的 531 处对账：每处有 entity 归属）；
- **注意**（v3.5）：账本只证明"字节分母完整、类别有据"，**不驱动代码结构**；代码里不建 `::SPANS` 地址常量、
  不建 `SharedZp`/union 容器，字段是否建看语义是否在运行期成立（见 §2.3）；
- **独立复核**：由 verifier 以证伪立场核对每条 `evidence` 可复现。

### 3.2 每批三件套

| 步骤 | 动作 | 判据 |
|---|---|---|
| 契约 | 盘点该域所有"读/写 RAM 点"→ 归入实体字段 | 清单 = 实际调用点（**命令固定**：`python3 tools/raw_surface.py --list`、`python3 tools/nes_map_check.py --list`、`python3 tools/no_raw_addr.py --list`、`python3 gates/cli.py status`） |
| 实现 | 阶段 A 类型骨架 + 阶段 B 迁移调用点 | 测试全绿；**实体内没有任何 `write_ram`** |
| 等价 | 边界恒等 + 运行等价 | 新建的 ram.hex 逐字节门 + GameState 级 `to_nes(from_nes(x))==x` |

### 3.3 硬约束（写进每批验收）

1. 实体方法体内**不得出现** `read_ram`/`write_ram`；
2. 实体结构**不持有** `&mut Manager`；
3. `Manager` 只保留调度 + 装载/投影；按地址的读写 API（`ram()`/`ram_mut()`）**最终消失**；
4. 测试读字段（`e.status`），不读地址（`mem.ram()[0x0400+…]`）；
5. 现有 typed 访问器（`ctrl_shadow()`/`enemy82()` 等）**逐域退场**，不保留兼容层；
6. **门禁只重基线，不重定义**（v3 修正；v2 说"五门禁重定义"是范畴错误）：
   - `nes-map`：四态是**地址段级**（门只看 spans，看不见字段/跨实体引用）⇒ **不重定义**，
     只需在实体化后更新 `nes_map.json` 的 span 归属（258 B 语义实体归 Owner；92 B 排除
     （write-only 18 + scratch 12 + zero-access 14 + stack 48）按裁定留 Undeclared）；
   - `bankvars`：管的是 **ROM 按区数据表**（`$95C3-$95E6` 区头、`$960B-$97D5` 敌表区，
     `gates/cli.py:2615-2625`），与 RAM 实体化**无关** ⇒ **不需要任何改动**；
   - `raw-surface` / `no-raw-addr` / `arch-coupling`：都是"字面量/调用计数只减不增"棘轮，
     实体化后自然归零 ⇒ **只需重基线**（`--write` 刷新 `raw_surface.json`、`no_raw_addr.json`、
     `data/status/arch_coupling_allowlist.json`，`gates/cli.py:2084 ARCH_COUPLING_REL`），**不改判据**；
   - 任何基线变更须**单独 commit + 基线影响说明**（AGENTS.md §5）；
7. 不加"同域直改违规"类文本扫描门禁；域隔离由 `pub(crate)`/私有可见性承担。

---

## 4. 对现有资产的影响

| 资产 | 影响 | 处置 |
|---|---|---|
| 最近 6 批的 typed 访问器（weapon/pickup/title/sound/samus/enemy） | **大面积退场** | 过渡态；退场时逐域删除。**语义命名与 asm 证据可复用，验证层要重做**——spec 验收判据（raw_surface 760→531、arch-coupling 252→163）随访问器退场作废，arch-coupling/no-raw-addr 账本指纹键全变需重生成 |
| `NesStorage`（`memmap/storage.rs`） | 从"运行期存储"降为"装载/投影边界" | 逐域退场，最终只剩边界编解码 |
| raw-surface / no-raw-addr / arch-coupling | **重基线**（只降不升） | 单独 commit + 基线影响说明 |
| nes-map | span 归属更新（258 B 语义实体 → Owner；92 B 排除留 Undeclared） | 单独 commit |
| bankvars | **不变**（与 RAM 实体化无关） | — |
| oracle 对拍 | 不变 | 对拍点改接 `to_nes()` 输出 |
| L4 像素 smoke | 不变 | 判据仍是 smoke-only |
| `write_io`（PPU/APU 直写） | **v3 修正口径**（v2 夸大） | 见下 |

**`write_io` 的真实建模范围**（`crates/legacy-core/src/frame/memory.rs:19-48`）：

| 寄存器 | 现状建模 | 实体化后的家 |
|---|---|---|
| `$2000/$2001/$2005/$2006/$2007`（PPU） | → `RenderState` 状态 + latch，**不保序** | `Render` 的端口方法（`write_ppuctrl`/`write_ppumask`/`write_scroll`/`write_addr`/`write_data`） |
| `$4000-$4017`（APU） | → `apu_log.push`，**保写序/写次/字节值** | `ApuLog` 字段 |
| `$2003/$4014`（OAM DMA） | **no-op**（"其余寄存器面 S5 骨架暂不建模"） | 显式 TODO 保留；不假装已建模 |
| `$4016/$4017`（手柄） | **no-op** | 同上 |
| `$8000-$FFFF`（MMC1） | **no-op** | 同上 |

**文档关系**：

- `docs/design/ram-layer-retirement-plan.md` —— 本方案 **supersede** 它（原文加日期更正注）；
- `docs/design/typed-struct-plan.md`（"NES memory 变成投影"，15 个 typed 面是机制）——
  本方案取代其机制，但保留"投影"概念；**本版正式声明**：typed-struct-plan 的 typed 面是
  **装载/投影边界的编解码器**，不是运行期存储；运行期存储归 `GameState` 实体；
- `docs/design/core-module-boundaries.md`（"memmap 地址只此一层"）——
  本方案把 `RAM_BASE/WRAM_BASE/STRIDE` 放进实体模块，属对那条红线的**有意偏离**，
  **在本版登记**：偏离范围 = 实体模块内的 `from_nes`/`write_nes` 边界编解码，
  运行期方法体内仍不得出现地址常量。

---

## 5. 验收标准（可证伪；**v3 改"需新建"**）

1. **实体内无全局写入**：`grep` 各实体域方法体，零 `read_ram`/`write_ram`/`&mut Manager`；
2. **边界恒等**（**需新建测试**）：GameState 级 `to_nes(from_nes(x)) == x`，
   x = oracle 实测 `NesImage`；从现有 `snapshot_nes()` 派生；phase-shared 字节按阶段分别验证（v3.5）；
3. **运行等价**（**需新建门**）：新建 `tools/ram_hex_diff.py`，把 rust 侧 `ram.hex`
   与 emu 侧 `ram.hex` 逐字节比对（现状**没有**此门，L4 只比像素）；
4. **类型化**：实体字段使用具名类型；**位域保持 `u8`**（如 `type_flags`），
   状态用现有 enum（`SamusStatus`/`EnemyStatus`），**不设 `EnemyType`/`Action` 这类 enum**；
5. **跨实体显式**：实体间调用签名能看出数据依赖（`&Samus`、`&mut World`），无隐式全局读写；
6. **门禁不回退**：`gates/cli.py check` 全绿；五个门禁**只重基线**（§3.3 item 6），
   变更有单独 commit + 基线说明；
7. **批次 0 归属表对账**：`python3 tools/entity_ownership.py --check` 全绿（v4：258 B 语义 + 92 B 排除）。

---

## 6. 风险与缓解

| 风险 | 缓解 |
|---|---|
| **批次间依赖倒置**（enemies↔world↔samus↔frame↔render 互相要类型） | 每批拆阶段 A（类型骨架先行）+ 阶段 B（逻辑迁移）；批次 0 一次立齐所有实体类型骨架 |
| **把零页当机制建模**（v3.5 用户否决；"有地址就要有字段"） | 运行期只保留语义状态；例程临时量→局部/参数/返回值；phase union 按实体分开（Mellow→Enemies、Title 活跃字段→Title）；地址只在边界与账本 |
| **258 B 语义实体**不能"直通" | §2.4/§10 逐段给出语义字段归属；账本 v4（258 B 语义 + 92 B 出账）作为分母 |
| 迁移过程中丢失 oracle 等价性 | 每批"装载→投影→边界恒等→运行等价"闭环先跑通，再迁逻辑 |
| 工作量失控（架构级重写，非几百个调用点） | 分批推进，每批可独立验证与回滚；先小实体后大实体 |
| 与现有 6 批工作冲突 | 明确 typed 访问器是过渡态，退场不保留兼容层；验证层重做成本已计入 |
| 实体字段与 ROM 布局不一致导致隐蔽 bug | 实体字段只经 `from_nes`/`write_nes` 与外界交换，边界集中，便于核对 |
| L3 legacy-core 腿未启用，逐帧对拍跑不了 | 验收改用新建的 ram.hex 逐字节门 + 边界恒等；S5 落地后再接回 |

---

## 7. 三问的推荐（已收敛）

| 问题 | 推荐 | 理由 |
|---|---|---|
| 实体是否允许"自己持有 ROM 布局的字节数组"作为内部存储？ | **不允许**。实体内是类型化字段；**字节缓冲是边界状态**，以具名类型存在（`RoomBuffer` newtype，带具名访问器，不暴露裸 `[u8;N]`） | 房间缓冲 $6000-$67FF 是字节缓冲不是游戏状态，归 `World` 的具名字段；与"实体不碰全局"不冲突 |
| 跨实体读取/写入用传参还是只读视图？ | **显式传参**：`&mut Enemies, &Samus, &mut World, &mut Oam, &mut ApuLog` 等 | Rust 不相交字段借用天然支持；敌域 1078 处 mem 调用含大量跨实体写，必须显式化；**跨槽写在 `Enemies` 层做**（单槽 `Enemy` 写不了别的槽） |
| `Manager` 最终是否彻底消失？ | **保留为调度器**（`Manager { state: GameState }`），但**彻底删掉** `read_ram`/`write_ram`/`ram()` 这类按地址 API | 与 `GameState` 含 `frame` 不重复；地址 API 是全局内存的最后残留；`write_io` 拆成 `Render` 端口方法 + `ApuLog` |

---

## 8. 下一步

1. **批次 0（纯文档 + 骨架，零风险）**：
   - ✅ `data/status/entity_ownership.json` + `tools/entity_ownership.py`（v4：258 B 语义实体 + 92 B 排除
     （write-only 18 + scratch 12 + zero-access 14 + stack 48）；`--check` 做覆盖、排除、实体名、类别不变量对账）；
     **未做**：531 处裸调用的逐条归属表（待批次 1 按域出）；
   - ✅ `crates/legacy-core/src/entity/mod.rs`：`GameState` + `World`/`Enemies`/`Enemy`/`Explosion`/
     `Oam`/`ApuLog`/`FrameState`/`Hud`/`Title` 类型骨架（阶段 A，零逻辑迁移；无零页实体/union 容器）；
     既有 typed face 以字段形式持有（8 个）；
   - ✅ `tools/ram_hex_diff.py`（ram.hex 逐字节比对门）；
   - ✅ 归属分母对账由 `python3 tools/entity_ownership.py --check` 机械执行（v3.5 删除代码内 `::SPANS` 地址常量；
   - ⬜ GameState 级边界恒等测试 `to_nes(from_nes(x)) == x`——**待批次 1**：`from_nes`/`write_nes`
     是批次 1 的产物，骨架阶段无从测起。
2. 批次 1（enemies/explosion）：阶段 B——按 §3.2 三件套推进，先做"实体持有 + 装载/投影"的最小闭环，
   跑通边界恒等与运行等价，再迁逻辑；
3. 每批独立复核（证伪立场）通过后才算完成。

**执行进度（截至 2026-12-16）**：批次 0/1/2/7/8/9/10 已完成（见 git 历史各提交）；
批次 11 按 v3.5 认知重做（零页不是模型）：删 `SharedZp`/`MellowOrTitleZp`/`SoundZp`/`FrameState.ab_status`、
`::SPANS` 常量，`Title` 只留 12 个活跃字段，Mellow 4 槽归 `Enemies.mellows`，MotherBrain 零页状态改为
`Enemies.mother_brain_state` 语义字段（`$0099`/`$009A` 多义访问器），`RenderState` 的影子字段改名
`staged_mask`/`staged_ctrl`；账本升级 v4（258 B 语义 + 92 B 排除）。字段名与边界见
`docs/spec/entity-ownership-0091-00fb.md` §10。

批次 1 阶段 B（第 1 步，2026-12-16）：敌域（RAM `$0400-$04FF`、WRAM `$6AF4-$6BF3`、零页 53 B）
改为 `Manager.enemies: entity::Enemies` 持有；`read_ram/write_ram/read_wram/write_wram` 路由到实体；
`TypedRestoreManifest` 与 `nes-map` 声明对账同步；实体字节访问器 + 路由测试 + `--check` 通过。
未做：敌域逻辑方法迁进实体（`enemy/motion.rs` 等视图方法仍持 `&mut Manager` 读地址）；批次 2 world。

批次 1 阶段 B（第 2 步，2026-12-16）：`enemy/motion.rs` 的叶子单槽例程（`EnemyTriggerResting*`、`EnemyGetDeltaY/X_UsingAcceleration`、`ApplySpeedToPosition*`）逻辑迁入 `entity::Enemy` 方法，旧 `(mem, x)` 函数改为薄委托；`entity::enemy` 新增 8 个实体级单测。字段/方法表见 `docs/spec/entity-ownership-0091-00fb.md` §10.5。

批次 1 阶段 B（第 3 步，2026-12-16）：`enemy_if_move_failed_vertical/horizontal` 与 `enemy_if_move_failed_bounce` 的判定与字段改写逻辑迁入 `entity::Enemy::{move_failed_vertical, move_failed_horizontal, bounce_vertical, bounce_horizontal}`；`enemy/motion.rs` 仅做 `(mem, x)` 签名委托与 `L968B`/`L977B` 区域表取数，作为显式参数传入。`entity::enemy` 新增 6 个实体级单测；`cargo test --workspace` 1553 passed。字段/方法表见 `docs/spec/entity-ownership-0091-00fb.md` §10.6。
