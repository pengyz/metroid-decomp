# 实体内存归属逐字节盘点：`$0091-$0092` 与 `$0097-$00FB`

> 状态：**取证完成；归属已由 lead §9 裁定**；v3.5 建模口径更正（2026-12-16，用户裁定）为**当前有效口径**：不对零页机制建模，运行期只保留语义状态；归属账本 v4（258 B 语义 + 92 B 排除）。见 §10；§0–§9 为 v1–v3 历史盘点（其中 302/288 B 等为当时口径，不作现行依据）；§9.3 的字段名已作废。
> 范围：`$0091-$0092`（2 B）+ `$0097-$00FB`（101 B）= **103 B**。
> 约束：本文初稿只新建本文件；后续 v2 更正、§9 裁定与 §10 口径由 lead 同仓维护（已提交）。
> 目标实体集合：`crates/legacy-core/src/entity/mod.rs:42-61` 的 `GameState` 字段
> `samus / enemies / world / render / oam / apu_log / frame / hud / title`
> 与 8 个既有 typed face（`entity/mod.rs:53-60`：SamusProjectileFace / SoundInitFlags / HealthChange /
> ObjectGlobals / ScrollBlocks / TileBlastFace / RoomSpriteTablesFace / StackPageFace；不含 `PickupQuotaFace`）。

## 0. 结论摘要

1. **工具账面复核一致**：`tools/entity_ownership.py --list` 当前把 `$0091`（2 B）与 `$0097`（101 B）记为
   `undeclared → Elevator`；`--check` 输出 `PASS 实体归属：302 B / 14 段（Elevator 103 B、Render 2 B、
   World 197 B）；排除 48 B`。但该 PASS 只说明工具账本与 `nes_map.json` 自洽，**不说明归属语义正确**。
2. **当前 `Elevator 103 B` 是整段粗桶错误**：这 103 B 在 asm 里没有一组“电梯状态”字段；`Elevator` 结构
   （`entity/mod.rs:137-153`）的 `lo/hi/status_area` 只是把三段地址包成一个不透明缓冲。`nes_map.json`
   给这两段挂的 refs（`world/elevator.rs:425`、`world/update.rs:75`、`world/elevator.rs:159-160`）
   实际指向的是 `DestroyEnemies` 的清理范围、`MirrorCntrl` 写入和门滚动路径，**不是逐字段归属证据**。
3. **未被任何 typed face Owner 覆盖**：`data/status/nes_map.json:84-96` 的 `owner_spans` 与目标区间交集为空；
   相邻的 `$0093-$0096` 由 `PickupQuotaFace` 以 Owner 身份持有（`memmap/pickup_quota_face.rs:157,215`），
   边界恰好停在 `$0097` 前。**没有“某地址其实已被 typed face 覆盖”的情况**（已逐段核对）。
4. **归属主建议（gameplay 零访问 SpareMem 排除口径，v2 更正）**：103 B 分成
   `world 2 B + samus 1 B + enemies 25 B + shared_zp 44 B + title 16 B + frame 1 B + 排除 14 B`。
   其中 **14 B** 在 gameplay 中无任何读写（`SpareMemE8/EE/F1/FB`：`$00E8-$00E9`、`$00EE-$00EF`、
   `$00F1-$00F9`、`$00FB`），建议出账；实体/共享合计 **89 B**。
   `$00D4-$00D6`、`$00D9-$00DF` 共 10 B 虽无具名符号读写，但被 `ClearRAM_33_DF`（`prg7_engine.asm:493-502`，
   `$33-$DF`）、MoreInit 清环（`:1860-1862`，`$7A-$DE`）、DestroyEnemies（`:1952-1955`，`$97-$DE`）
   在运行期写 0，且 Rust 已移植（`title/bridge.rs:663-665`、`world/room_load.rs:23-24`、`world/elevator.rs:419-420`），
   故归 `title`（`$00D0-$00DF` 共 16 B）保真。判据 = gameplay 运行期读写（不含开机 `$0000-$07FF` 全清）。
   若要求保持 `302 B` 分母，则 14 B 挂回（`shared_zp 58 B + title 16 B`），合计仍 103 B。
5. **关键结构事实**：`$B0-$DF` 是一个 48 B 的 `.union`：Mellow 分支只占 `$B0-$CF`（32 B），
   Title 分支占满 `$B0-$DF`（48 B）；`$C0=FlashScreen` 等同址覆盖 `Mellows.2.status` 等，
   不能按“Mellow 4×8”把 `$B0-$CF` 硬拆，更不能把 `$D0-$DF` 误算进 Mellow。
   `$E0-$E1`（APURegisterPtr / SoundRoutineTablePtr）和 `$E2-$E3`（SFXDataPtr / SoundRoutinePtr）
   是同址双义指针，必须一个存储 + 两个具名视图/访问器。
6. **与已知说法的三处不符**（详见 §7）：
   - 计划 §2.4 称“302 B 里 0 字节是 scratch、全是活状态”；实际 **14 B 无任何 gameplay 访问**（另 10 B 被清环写 0），
     且 `$E0-$E5` 声音指针被既有 `docs/spec/sound-ram-face.md` 明确定义为瞬时 scratch（该文不覆盖 `$E6-$E7/$EA-$ED`）。
   - 计划 v3.2 待办把 `$00B0-$00CF` 写成 `Mellows 4×8`；实际 `.union` 到 `$DF`，Title 分支从 `$B0`
     就开始覆盖，`$D0-$DF` 是 Title 分支独有字节。
   - 计划 v3.2 说重归属到 `World/Enemies/Title/Sound/…`，但 `GameState` 没有 `sound` 顶层实体
     （只有 `apu_log`）；声音零页指针的落点必须另定（见 Q3）。

---

## 1. 范围、来源与口径

### 1.1 范围

| 段 | 地址 | 字节数 | 当前工具分类 |
|---|---|---|---:|---|
| A | `$0091-$0092` | 2 | undeclared → Elevator |
| B | `$0097-$00FB` | 101 | undeclared → Elevator |
| 合计 |  | **103** |  |

### 1.2 证据来源

- 地址符号/结构（A 级）：`refs/m1disasm/SRC/constants_ram.asm:1-34`（结构体）、`:690-815`（零页字段）、
  `refs/m1disasm/out/M1_NES_NTSC.sym:8958-9082`。
- 子程序消费点（A 级）：`refs/m1disasm/SRC/` 下 `areas_common.asm`、`prg0_title.asm`、
  `prg3_tourian.asm`、`prg7_engine.asm`、`enemies/metroid.asm`、`enemies/skree.asm`、`sound_engine.asm`。
- Rust 消费点（A 级）：`crates/legacy-core/src/**` 的 `ram_map.rs`、`world/`、`frame/`、`title/`、
  `sound/`、`samus/`、`weapon/`、`enemy/`、`entity/`、`memmap/`。
- 已核对的设计/状态文件：`docs/design/entity-owned-memory-plan.md`（尤其 v3.2）、
  `docs/spec/entity-ownership-and-nesmap.md`、`docs/spec/undeclared-slice1.md`、
  `docs/spec/sound-ram-face.md`、`docs/findings/undeclared-residual-plan.md`、`data/status/nes_map.json`、
  `data/status/entity_ownership.json`、`tools/entity_ownership.py`。
- 表内缩写（全文末尾不再重复）：
  `sym:NNNN` = `refs/m1disasm/out/M1_NES_NTSC.sym:NNNN`；
  `constants_ram.asm:NNN` = `refs/m1disasm/SRC/constants_ram.asm:NNN`；
  `prg0_title.asm` 等 = `refs/m1disasm/SRC/prg0_title.asm` 等；
  `Rust 文件:行` 均省略前缀 `crates/legacy-core/src/`（或在单元格内给全路径）。

### 1.3 口径

- **Owner**：每字节有且只有一个 owner；本批按语义 owner 建议（`samus`/`enemies`/`world`/`title`/
  `shared_zp`/`frame`）。`shared_zp` 是 `GameState` 的既有字段，定义为“跨例程/跨帧共享的 zero-page
  具名字段”（`entity/mod.rs:87-99`）。
- **View**：同一字节的其它解释作为只读/独立具名视图存在，不抢 owner 位；同址多义不拆成互相矛盾的字段。
- **排除**：没有可建模行为、且无其它分支消费的字节，明确标注“不归实体/排除”并给依据。
- **“零访问”判据（v2 更正）**：在 `refs/m1disasm/SRC/**/*.asm` 中 grep 字段名（含 `Symbol+N`/`Symbol,y`/
  `Symbol.0.field,x` 等写法）既无读也无写，**且**不在运行期按索引清环内（`ClearRAM_33_DF` `$33-$DF`、
  MoreInit 清环 `$7A-$DE`、DestroyEnemies `$97-$DE`）；链接器/尺寸符号 `_sizeof_*` 不计为字段访问；
  开机 `$0000-$07FF` 全清覆盖全部 RAM，不作为判据。初稿只做了 grep，漏掉清环（v-b10 B1）。
- **SpareMem 说明**：`SpareMem*` 是 `constants_ram.asm` 中声明的预留 RAM 标签。grep 无引用**且**不在
  清环内的 14 B 不是可建模字段（出账）；有代码只写不读或被清环写 0 的，仍归实体保留字段，
  不与活跃字段混淆。

### 1.4 验证命令与结果（本机实跑）

```text
$ python3 tools/entity_ownership.py --list
| `$0091` | 2 | undeclared | Elevator | crates/legacy-core/src/world/elevator.rs:425 |
| `$0097` | 101 | undeclared | Elevator | crates/legacy-core/src/world/elevator.rs:425（含 MotherBrain status $0098-$009F） |
...
按实体合计：Elevator 103 B、Render 2 B、World 197 B

$ python3 tools/entity_ownership.py --check
PASS 实体归属：302 B / 14 段（Elevator 103 B、Render 2 B、World 197 B）；排除 48 B
```

`tools/entity_ownership.py` 的 `RULES` 当前确有两条粗桶规则：`0x0091 → Elevator`、`0x0097 → Elevator`；
`ALLOWED_ENTITIES` 目前只含 `World / Elevator / Hud / Render`，**没有 `enemies`/`title`/`samus`/
`shared_zp`/`frame`**。下一批若采用本建议，需要同时扩展实体集合、规则与 `nes_map` 的输出（见 Q4/Q5）。

---

## 2. 已证实事实（A 级）

以下均为可从 asm/sym/状态文件直接复核的事实；语义解释标 B 的放在 §3。

### 2.1 `nes_map.json` 与 Owner 覆盖

- `data/status/nes_map.json:656-672`：
  - `start=145`（`$0091`），`len=2`，`kind=undeclared`；
  - `start=151`（`$0097`），`len=101`，`kind=undeclared`。
- `data/status/nes_map.json:84-96` 的 `owner_spans` 含 `{start:122,len:23}`（`$7A-$90`）、
  `{start:147,len:4}`（`$93-$96`）等；**没有与 `$0091-$0092`、`$0097-$00FB` 相交的 Owner span**。
- `PickupQuotaFace`：`crates/legacy-core/src/memmap/pickup_quota_face.rs:157` 断言
  `BASE + FACE_LEN == 0x0097`，`:215` 断言自有地址为 `(0x0093..0x0097)`。
- 结论：目标 103 B 的 `undeclared` 身份成立；**不存在已被其它 typed face Owner 覆盖的目标地址**。

### 2.2 地址面结构

1. **符号连续性与 union**（`constants_ram.asm:691-815`、`sym:8960-9080`）：
   - `$0091 DoorPaletteChangeDir`、`$0092 MetroidOnSamus`、`$0097 CannonIndex`、`$0098 MotherBrainStatus`；
   - `$0099-$009F` 是 MotherBrain 的多义 union（详见 §4.1）；
   - `$00A0-$00AF` 是 `SkreeProjectiles` 4 槽 × 4 B；
   - `$00B0-$00DF` 是一个 `.union`：`Mellows`（4 槽 × 8 B = `$B0-$CF`）为第一分支，
     Title 分支从 `$B0` 起共 48 B（`SpareMemB0` … `IntroMusicRestart` `$D8` … `SpareMemD9 ds7` 到 `$DF`）；
   - `$00E0-$00EF` 是声音零页指针/临时区；`$00F0 ABStatus`、`$00F1-$00F9 SpareMemF1`、
     `$00FA MirrorCntrl`、`$00FB SpareMemFB`。
2. **union 的精确宽度**（`constants_ram.asm:739-779`）：
   - `$B0-$CF`：Mellow（32 B）与 Title 分支（全部 32 B 都有 Title 名字，如 `$C0=FlashScreen`）同址；
   - `$D0-$DF`：仅 Title 分支（`SpareMemD0`…`SpareMemD7`、`$D8 IntroMusicRestart`、`SpareMemD9 ds7`），
     **没有 Mellow 别名**；
   - 因而 `.union` 总宽为 **48 B**，不是 32 B。
3. **同址双义指针**（`constants_ram.asm:781-789`、`sym:9066-9069`）：
   - `$E0-$E1`：`APURegisterPtr` 与 `SoundRoutineTablePtr` 同址（两个 `.dw`/`dw`）；
   - `$E2-$E3`：`SFXDataPtr` 与 `SoundRoutinePtr` 同址；
   - 这是同址多义，不是两套独立字节。
4. **零访问字节（A 级，v2 更正）**：判据 = gameplay 运行期读写（含具名引用与按索引清环；不含开机
   `$0000-$07FF` 全清，该清覆盖全部 RAM、不具区分力）。以下 **14 B** 只有 `constants_ram.asm` 声明、
   且不在任何清环/写路径内：
   - `$00E8-$00E9`（`SpareMemE8` dw）
   - `$00EE-$00EF`（`SpareMemEE` dw）
   - `$00F1-$00F9`（`SpareMemF1` ds9）
   - `$00FB`（`SpareMemFB`）
   合计 `2+2+9+1 = 14 B`。
   另 10 B 无具名符号读写但**被 gameplay 清环写 0**：`$00D4-$00D6`（`SpareMemD3` 剩余 3 B）与
   `$00D9-$00DF`（`SpareMemD9 ds7`），被 `ClearRAM_33_DF`（`prg7_engine.asm:493-502`，清 `$33-$DF`）、
   MoreInit 清环（`:1860-1862`，`sta SpareMem7A,x` 清 `$7A-$DE`）、DestroyEnemies（`:1952-1955`，
   `sta CannonIndex,x` 清 `$97-$DE`）写 0；Rust 已移植：`title/bridge.rs:663-665`（`for a in 0x33..=0xDF`）、
   `world/room_load.rs:23-24`、`world/elevator.rs:419-420`。故不属零访问，归 `title`（16 B）。
5. **只写不读的 SpareMem（A 级，供 Q4 参考）**：
   - `prg0_title.asm` 对 `SpareMemB7/B8/BB/C5/C9/CB/CC/CD/CE/CF/D0/D1/D2/D3/D7` 都有 `sty/sta` 写点，
     但除 B7/B8 在“unused routine”中有读（`:536/:538`）外，其余未见读点；
   - 这些不是零访问字节（有写），本批主建议仍给 `title`/`shared_zp` 保留位，未随 14 B 一起出账。

### 2.3 当前 `Elevator 103 B` 租约审计

- `crates/legacy-core/src/entity/mod.rs:137-143`：
  ```rust
  impl Elevator {
      pub const SPANS: &'static [(u16, u16)] = &[(0x0091, 2), (0x0097, 101)];
  }
  ```
- `entity/mod.rs:145-153` 的 `Elevator { lo, hi, status_area: [u8; 101] }` 只是地址缓冲，
  与电梯语义无关。
- `world/elevator.rs:415-426`：
  ```rust
  for a in 0x0097u16..=0x00DE { ... }
  mem.write_ram(crate::ram_map::METROID_ON_SAMUS, 0);
  ```
  这是 `DestroyEnemies` 的清理循环（原版 `07:C8BB` off-by-one 漏 `$DF`），不是 Elevator 状态机字段。
- `world/elevator.rs:159-160/347-348`、`frame/nmi.rs:357`、`world/update.rs:75/83/92-93` 用的是
  `$00FA MirrorCntrl`；`frame/boot.rs:89` 写 `$00FA=0x47`。这些说明当前 103 B 中唯一有“电梯滚动”
  直接语义联系的只有 `$00FA` 的镜位操作，而不是整段。
- `world/update.rs:75` 的 `MIRROR_CNTRL` 写入和 `elevator.rs:159-160` 的镜像翻转都只能证明
  `$00FA` 的世界/渲染用途，不能证明 `$0091-$0092/$0097-$00FB` 全归 Elevator。
- 因此：**旧租约 103/103 B 都与本批建议冲突**；`Elevator::SPANS` 应从 103 B 降为 0 B（若认为
  `$00FA` 的镜位职责归 Elevator，则最多 1 B，但该字节同时被 `world/update.rs`、`frame/nmi.rs`、
  `samus/physics.rs` 读写，不构成 Elevator 专属字段；本批建议归 `world`，见 Q6）。

### 2.4 Rust 现状中的地址错位（A 级，需注意）

1. `$0091 DoorPaletteChangeDir`：
   - 正确使用：`world/room_draw.rs:880` 读 `0x0091`、`:888` 清 `0x0091`；测试 `:1946/1950/1975/1992/1999`；
   - **错位写入**：`world/room_load.rs:91` 写的是 `0x002B`，注释却写 `DoorPaletteChangeDir`
     （`mem.write_ram(0x002B, 0); // DoorPaletteChangeDir`）。
2. `$00F0 ABStatus`：
   - asm 写点在 `prg0_title.asm:185`、`prg7_engine.asm:1836`；两处注释都明确“Never accessed by game”/
     “Appears to never be accessed”；
   - Rust `title/mod.rs:1314` 在事件里写 `(0x00F0, 0x10)`，但 `frame/tick.rs:562` 写的是
     `0x0027`（注释误称 `ABStatus`）。
3. `$0097 CannonIndex`：Rust 当前**没有地址级消费**；`enemy/cannon.rs` 的 `UpdateAllCannons`
   使用局部索引，未见到读/写 `0x0097`。`world/elevator.rs:419` 只把它包含在清理范围内。
4. `$00E0-$E5`：Rust 已有显式访问器（`sound/state.rs:146-166`）和写事件（`sound/mod.rs:137-152`）；
   对应 asm 的双义见 §2.2 第 3 条。`docs/spec/sound-ram-face.md` 已裁定“只做显式命名访问器、
   不并入业务 struct”，本批不推翻该 API 层，只讨论**记账 owner**（见 Q3）。

---

## 3. 归属原则与建议（B/C 级假设）

> 本节是建议/解释，不是 A 级硬事实。每条的 asm/Rust 指针仍指向 §2 或 §4 的证据。

### 3.1 建议原则

1. **按语义/消费点归，不按地址桶归**：`$0091` 归 `world`（门/调色板）、`$0092` 归 `samus`
   （被 Metroid 吸附状态）、`$0098-$009F` 归 `enemies`（MotherBrain 状态机）、`$00FA` 归 `world`
   （镜位控制）。这些判断来自 §4 的 asm 读写点，而不是现有 `elevator.rs` 清理范围。
2. **同址多义不硬拆**：`$0099` 的三义、`$009A` 的二义、`$B0-$CF` 的 Mellow/Title 二分支、
   `$E0-$E3` 的指针双名，都以“一个存储 + 具名视图/访问器”表达；字段建议中使用 phase union 命名。
3. **跨阶段共享区先放 `shared_zp`**：`$B0-$CF` 同时被 Mellow（敌人）与 Title（标题/开场）读写；
   `$E0-$EF` 是声音引擎跨例程的临时指针/索引。它们都不是单一业务实体的持久状态，也不属于
   `apu_log`（后者是 `$4000-$4017` 的 APU 写日志，`entity/mod.rs:101-105`）。在没有 phase discriminant
   和跨实体写规则前，归 `shared_zp` 能保证“每字节一个 owner”，并把视图解释单独声明。
4. **零访问 SpareMem 出账（v2）**：14 B（`$E8-$E9`、`$EE-$EF`、`$F1-$F9`、`$FB`）在 gameplay 中无
   任何读写；主建议将其标为“排除/待处理”，不让它们撑大“实体活状态”分母。10 B 被清环写 0
   （`$D4-$D6`、`$D9-$DF`）不是零访问，归 `title` 保留位（用 asm 原名 `spare_mem_*` 命名）。若项目
   坚持 302 B 分母，则 14 B 挂回 `shared_zp`（见 §5.2）。
5. **不臆造语义名，但如实命名被写字节**：`SpareMem*` 是 asm 原本的预留标签；零访问的 14 B 不产生
   字段名；被清环写的 10 B 归 `title` 保留字段时一律用 asm 原名（`spare_mem_d3: [u8;4]`、
   `spare_mem_d9: [u8;7]`），不得外加“看起来有意义”的语义名。

### 3.2 字段名草案的约定

- 实体字段使用 snake_case；asm 符号名只作为证据，不直接照抄为 Rust 名。
- `$0099` / `$009A` 建议在 `MotherBrain` 子结构内定义两个 phase union 类型，例如
  `MotherBrainPhase99 { QtyHits, DeathStringId, TimeBombCounter }` 与
  `MotherBrainPhase9A { AnimBrainDelay, DeathInstrId }`；**不**同时暴露 `qty_hits`、`death_string_id`、
  `time_bomb_counter` 三个独立 `u8` 字段。
- `$B0-$CF` 若采纳 `shared_zp`：建议 `shared_zp.mellow_or_title` 是 32 B 的 phase union，
  提供 `mellows: [Mellow; 4]` 与 `title: TitleZpView` 两个具名视图；`title` 视图字段名沿用
  `cross_msl_0to3_slow_delay` / `flash_screen` / `intro_star_offset` 等语义名。
- `$E0-$EF` 若采纳 `shared_zp`：建议 `shared_zp.sound_zp` 持有 `e0_e1: u16`、`e2_e3: u16`、
  `e4_e5: u16`、`e6_e7: u16`、`ea: u8`、`eb: u8`、`ec_ed: u16`，并通过访问器名区分同址双义：
  `apu_register_ptr` / `sound_routine_table_ptr`、`sfx_data_ptr` / `sound_routine_ptr`。

---

## 4. 逐字节明细

> 说明：以下表的“asm 符号/证据”列是 A 级事实；“归属建议/字段名草案”列是 B/C 级提案。
> 行内 `sym:NNNN`、`constants_ram.asm:NNN`、`prgX.asm:NNN`、`Rust 文件:NNN` 均为可复核指针。
> `$00B0-$CF` 的 Mellow 字段语义：`status`=活动状态；`y/x/hi`=位置/高字节；
> `attackState`=bit0 水平方向 / bit1 垂直方向；`attackTimer`=攻击计时（到 `$50` 停止）；
> `isHit`=受击；`unused`=未用字节（`constants_ram.asm:25-34`）。

### 4.1 `$0091-$0092` 与 `$0097-$009F`（11 B）

| 地址 | asm 符号（A 级） | 语义（A/B） | 归属建议 | 字段名草案 | 证据 |
|---|---|---|---|---|---|
| `$0091` | `DoorPaletteChangeDir` | 门滚动开始后，`UpdateDoor_LetSamusIn` 若该方向字节非零且与当前门同墙，则切换调色板并清 0（B） | `world` | `world.door_palette_change_dir: u8` | `sym:8960`; `constants_ram.asm:691`; `areas_common.asm:1617,1622,1633,1635`; `prg7_engine.asm:1925,9732`; Rust `world/room_draw.rs:880,888`，错址 `world/room_load.rs:91` |
| `$0092` | `MetroidOnSamus` | Metroid 完全吸附 Samus 时置非零；影响 Samus 蓝色调色、禁止射击、每帧扣血；`DestroyEnemies` 清 0（B） | `samus` | `samus.metroid_on_samus: u8`（0/非 0） | `sym:8961`; `constants_ram.asm:695`; `enemies/metroid.asm:267,289,292`; `prg7_engine.asm:1964,2983,3847,3908`; `prg3_tourian.asm:2199,2207`; Rust `ram_map.rs:207`; `samus/physics.rs:1064`; `samus/handler.rs:1686`; `frame/memory.rs:989`; `world/elevator.rs:426` |
| `$0097` | `CannonIndex` | `UpdateAllCannons` 遍历时保存当前 Tourian 炮台槽偏移；`DestroyEnemies` 用其作清理循环起址（B） | `enemies`（暂态字段） | `enemies.cannon_index: u8`（若建模；否则 Q5 的 ephemeral） | `sym:8966`; `constants_ram.asm:706`; `prg3_tourian.asm:581,588,729,742`; `prg7_engine.asm:1952,1955`; Rust 仅有 `world/elevator.rs:419` 的清理范围，无地址级消费 |
| `$0098` | `MotherBrainStatus` | MotherBrain 状态机状态（0=不在/初始化…，具体枚举见 `prg3_tourian.asm` 状态分支）（B） | `enemies` | `enemies.mother_brain.status: u8` | `sym:8967`; `constants_ram.asm:708`; `prg3_tourian.asm:670,853,869,953,1092,1174,1201,1218,1263,1273,1305`; Rust `ram_map.rs:425`; `frame/tick.rs:223,237,749`; `frame/memory.rs:678` |
| `$0099` | `MotherBrainQtyHits` / `DeathStringID` / `TimeBombCounter` | **同址三义**：存活时为受击计数（到 `$20` 死）；消融时为 death string 批次 id；已死时为 time bomb 计数（`--$80` 到 `$00`）（A/B） | `enemies` | `enemies.mother_brain.phase99: MotherBrainPhase99`（三选一，不拆三字段） | `sym:8968,8974,8976`; `constants_ram.asm:717,727,731`; `prg3_tourian.asm:1538,1540,1581,1600,2002`（QtyHits）、`:1206,1278,1279,1650`（DeathStringID）、`:1309,1344,1384`（TimeBombCounter）; `prg7_engine.asm:9697`; Rust `ram_map.rs:429`; `frame/memory.rs:685` |
| `$009A` | `AnimBrainDelay` / `DeathInstrID` | **同址二义**：存活时为下一脑动画帧延时；消融时为当前消融指令 id（A/B） | `enemies` | `enemies.mother_brain.phase9a: MotherBrainPhase9A` | `sym:8969,8975`; `constants_ram.asm:719,728`; `prg3_tourian.asm:965,1569,1583`（AnimBrainDelay）、`:1238,1270,1655,1664`（DeathInstrID）; Rust `ram_map.rs:431`; `frame/memory.rs:692` |
| `$009B` | `AnimEyeDelay` | 眼睛开合动画延时（A/B） | `enemies` | `enemies.mother_brain.anim_eye_delay: u8` | `sym:8970`; `constants_ram.asm:720`; `prg3_tourian.asm:966,1590,1592,1602,1603,1627`; Rust `ram_map.rs:433`; `frame/memory.rs:699` |
| `$009C` | `AnimFrameTableID` | 当前 MotherBrain 动画帧表索引（A/B） | `enemies` | `enemies.mother_brain.anim_frame_table_id: u8` | `sym:8971`; `constants_ram.asm:722`; `prg3_tourian.asm:1576,1620`; Rust `ram_map.rs:435`; `frame/memory.rs:706` |
| `$009D` | `MotherBrainHi` | MotherBrain 所在 nametable/房间缓冲高字节（与 `Samus.hi` 同型），不是生命值（B） | `enemies` | `enemies.mother_brain.hi: u8` | `sym:8972`; `constants_ram.asm:723`; `prg3_tourian.asm:862,956,1113,1365,1427,1458,1478,1516,1613,1669,1673`; Rust `ram_map.rs:437`; `frame/memory.rs:713` |
| `$009E` | `MotherBrainIsHit` | 受击闪烁/受击标志（A/B） | `enemies` | `enemies.mother_brain.is_hit: u8` | `sym:8973`; `constants_ram.asm:724`; `prg3_tourian.asm:1151,1530,1854`; Rust `ram_map.rs:439`; `frame/memory.rs:720` |
| `$009F` | `MotherBrainFlashDelay` | 受击闪烁/消融延时（A/B） | `enemies` | `enemies.mother_brain.flash_delay: u8` | `sym:8977`; `constants_ram.asm:733`; `prg3_tourian.asm:1168,1177,1221,1276,1294,1562`; Rust `ram_map.rs:441`; `frame/memory.rs:727` |

### 4.2 `$00A0-$00AF`：`SkreeProjectiles` 4 槽 × 4 B（16 B）

> 4 个槽，每槽 `+0 dieDelay`（存活倒计时）、`+1 y`、`+2 x`、`+3 hi`（高字节/页）。
> 统一证据：`sym:8978-8998`; `constants_ram.asm:737-738`; `prg7_engine.asm:12352,12354,12369,12372,12375,12386,12390,12395,12398,12436`; `enemies/skree.asm:41`; Rust `weapon/projectile.rs:310`; `frame/memory.rs:1033,1074`。

| 地址 | asm 符号（A 级） | 语义 | 归属建议 | 字段名草案 | 证据 |
|---|---|---|---|---|---|
| `$00A0` | `SkreeProjectiles.0.dieDelay` | 0 号槽倒计时 | `enemies` | `enemies.skree_projectiles[0].die_delay` | 见本节统一证据 |
| `$00A1` | `SkreeProjectiles.0.y` | 0 号槽 y | `enemies` | `enemies.skree_projectiles[0].y` | 同上 |
| `$00A2` | `SkreeProjectiles.0.x` | 0 号槽 x | `enemies` | `enemies.skree_projectiles[0].x` | 同上 |
| `$00A3` | `SkreeProjectiles.0.hi` | 0 号槽高字节 | `enemies` | `enemies.skree_projectiles[0].hi` | 同上 |
| `$00A4` | `SkreeProjectiles.1.dieDelay` | 1 号槽倒计时 | `enemies` | `enemies.skree_projectiles[1].die_delay` | 同上 |
| `$00A5` | `SkreeProjectiles.1.y` | 1 号槽 y | `enemies` | `enemies.skree_projectiles[1].y` | 同上 |
| `$00A6` | `SkreeProjectiles.1.x` | 1 号槽 x | `enemies` | `enemies.skree_projectiles[1].x` | 同上 |
| `$00A7` | `SkreeProjectiles.1.hi` | 1 号槽高字节 | `enemies` | `enemies.skree_projectiles[1].hi` | 同上 |
| `$00A8` | `SkreeProjectiles.2.dieDelay` | 2 号槽倒计时 | `enemies` | `enemies.skree_projectiles[2].die_delay` | 同上 |
| `$00A9` | `SkreeProjectiles.2.y` | 2 号槽 y | `enemies` | `enemies.skree_projectiles[2].y` | 同上 |
| `$00AA` | `SkreeProjectiles.2.x` | 2 号槽 x | `enemies` | `enemies.skree_projectiles[2].x` | 同上 |
| `$00AB` | `SkreeProjectiles.2.hi` | 2 号槽高字节 | `enemies` | `enemies.skree_projectiles[2].hi` | 同上 |
| `$00AC` | `SkreeProjectiles.3.dieDelay` | 3 号槽倒计时 | `enemies` | `enemies.skree_projectiles[3].die_delay` | 同上 |
| `$00AD` | `SkreeProjectiles.3.y` | 3 号槽 y | `enemies` | `enemies.skree_projectiles[3].y` | 同上 |
| `$00AE` | `SkreeProjectiles.3.x` | 3 号槽 x | `enemies` | `enemies.skree_projectiles[3].x` | 同上 |
| `$00AF` | `SkreeProjectiles.3.hi` | 3 号槽高字节 | `enemies` | `enemies.skree_projectiles[3].hi` | 同上 |

### 4.3 `$00B0-$00DF`：`Mellows` / `Title` 48 B 的 `.union`（48 B）

> Mellow 分支基础证据 `[M]`：`sym:8999-9035`; `constants_ram.asm:741-742`;
> `prg7_engine.asm:9264,9268,9504,9649,9657,9660,9663,9666,10069,10294,10296`;
> Rust `world/room_draw.rs:637,675,677`（其余 Mellow 逻辑 `world/update.rs:212-213` 为空桩）。
> Title 分支基础证据 `[T]`：`sym:9036-9065`; `constants_ram.asm:744-778`;
> `prg0_title.asm` 对应行；Rust `title/state.rs`、`title/mod.rs`、`title/step_glue.rs`、`ram_map.rs`。
> `[M]` 的字段语义见本节前言；`[T]` 中 `SpareMem*` 为标题例程写/未读或未访问的保留位。

| 地址 | Mellow 分支（`[M]`） | Title 分支（`[T]`） | 归属建议 | 字段名草案（Mellow 视图 / Title 视图） | 关键证据 |
|---|---|---|---|---|---|
| `$00B0` | `Mellows.0.status` | `SpareMemB0` | `shared_zp` | `mellows[0].status` / `title_view.spare_b0` | `[M]`; `sym:9036`; `constants_ram.asm:744` |
| `$00B1` | `Mellows.0.y` | `SpareMemB0` | `shared_zp` | `mellows[0].y` / `title_view.spare_b0` | `[M]`; 同上 |
| `$00B2` | `Mellows.0.x` | `SpareMemB0` | `shared_zp` | `mellows[0].x` / `title_view.spare_b0` | `[M]`; 同上 |
| `$00B3` | `Mellows.0.hi` | `SpareMemB0` | `shared_zp` | `mellows[0].hi` / `title_view.spare_b0` | `[M]`; 同上 |
| `$00B4` | `Mellows.0.attackState` | `SpareMemB0` | `shared_zp` | `mellows[0].attack_state` / `title_view.spare_b0` | `[M]`; 同上 |
| `$00B5` | `Mellows.0.attackTimer` | `SpareMemB0` | `shared_zp` | `mellows[0].attack_timer` / `title_view.spare_b0` | `[M]`; 同上 |
| `$00B6` | `Mellows.0.isHit` | `SpareMemB0` | `shared_zp` | `mellows[0].is_hit` / `title_view.spare_b0` | `[M]`; 同上 |
| `$00B7` | `Mellows.0.unused` | `SpareMemB7` | `shared_zp` | `mellows[0].unused` / `title_view.spare_b7` | `[M]`; `sym:9037`; `prg0_title.asm:40,120,536,569` |
| `$00B8` | `Mellows.1.status` | `SpareMemB8` | `shared_zp` | `mellows[1].status` / `title_view.spare_b8` | `[M]`; `sym:9038`; `prg0_title.asm:41,121,538,570` |
| `$00B9` | `Mellows.1.y` | `SpareMemB8` | `shared_zp` | `mellows[1].y` / `title_view.spare_b8` | `[M]`; 同上 |
| `$00BA` | `Mellows.1.x` | `SpareMemB8` | `shared_zp` | `mellows[1].x` / `title_view.spare_b8` | `[M]`; 同上 |
| `$00BB` | `Mellows.1.hi` | `SpareMemBB` | `shared_zp` | `mellows[1].hi` / `title_view.spare_bb` | `[M]`; `sym:9039`; `prg0_title.asm:39,419,555` |
| `$00BC` | `Mellows.1.attackState` | `CrossMsl0to3SlowDelay` | `shared_zp` | `mellows[1].attack_state` / `title_view.cross_msl_0to3_slow_delay` | `[M]`; `sym:9040`; `prg0_title.asm:320,1081,1082,1085,1086`; Rust `title/state.rs:92`; `title/step_glue.rs:348` |
| `$00BD` | `Mellows.1.attackTimer` | `CrossMsl4to7SpawnDelay` | `shared_zp` | `mellows[1].attack_timer` / `title_view.cross_msl_4to7_spawn_delay` | `[M]`; `sym:9041`; `prg0_title.asm:972,1122,1125`; Rust `title/step_glue.rs:349` |
| `$00BE` | `Mellows.1.isHit` | `SpareMemBE` | `shared_zp` | `mellows[1].is_hit` / `title_view.spare_be` | `[M]`; `sym:9042`; `constants_ram.asm:753` |
| `$00BF` | `Mellows.1.unused` | `SecondCrosshairSprites` | `shared_zp` | `mellows[1].unused` / `title_view.second_crosshair_sprites` | `[M]`; `sym:9043`; `prg0_title.asm:321,323,353,356`; Rust `title/state.rs:94` |
| `$00C0` | `Mellows.2.status` | `FlashScreen` | `shared_zp` | `mellows[2].status` / `title_view.flash_screen` | `[M]`; `sym:9044`; `prg0_title.asm:334,360,377,397,1396`; Rust `ram_map.rs:420`; `title/step_glue.rs:318,353` |
| `$00C1` | `Mellows.2.y` | `PaletteDataIndex` | `shared_zp` | `mellows[2].y` / `title_view.palette_data_index` | `[M]`; `sym:9045`; `prg0_title.asm:122,219,221,232,234,240,571,1361,1367`; Rust `title/state.rs:78` |
| `$00C2` | `Mellows.2.x` | `ScreenFlashPaletteIndex` | `shared_zp` | `mellows[2].x` / `title_view.screen_flash_palette_index` | `[M]`; `sym:9046`; `prg0_title.asm:123,572,1389,1395,1402`; Rust `title/state.rs:80` |
| `$00C3` | `Mellows.2.hi` | `IntroStarOffset` | `shared_zp` | `mellows[2].hi` / `title_view.intro_star_offset` | `[M]`; `sym:9047`; `prg0_title.asm:124,573,1452,1463`; Rust `title/state.rs:82`; `title/mod.rs:877`; `frame/nmi.rs:564-566` |
| `$00C4` | `Mellows.2.attackState` | `FadeDataIndex` | `shared_zp` | `mellows[2].attack_state` / `title_view.fade_data_index` | `[M]`; `sym:9048`; `prg0_title.asm:125,310,311,466,480,483,485,507,512,574`; Rust `title/state.rs:84` |
| `$00C5` | `Mellows.2.attackTimer` | `SpareMemC5` | `shared_zp` | `mellows[2].attack_timer` / `title_view.spare_c5` | `[M]`; `sym:9049`; `prg0_title.asm:198`; Rust `title/state.rs:102` |
| `$00C6` | `Mellows.2.isHit` | `CrossExplodeLengthIndex` | `shared_zp` | `mellows[2].is_hit` / `title_view.cross_explode_length_index` | `[M]`; `sym:9050`; `prg0_title.asm:363,382,1167,1206`; Rust `title/state.rs:88` |
| `$00C7` | `Mellows.2.unused` | `IsUpdatingCrossExplode` | `shared_zp` | `mellows[2].unused` / `title_view.is_updating_cross_explode` | `[M]`; `sym:9051`; `prg0_title.asm:358,375,1163,1175`; Rust `title/state.rs:90` |
| `$00C8` | `Mellows.3.status` | `SpriteLoadPending` | `shared_zp` | `mellows[3].status` / `title_view.sprite_load_pending` | `[M]`; `sym:9052`; `prg0_title.asm:3442,3464,3480`; Rust `title/state.rs:86`; `title/mod.rs:748,756,1591,1599` |
| `$00C9` | `Mellows.3.y` | `SpareMemC9` 低字节 | `shared_zp` | `mellows[3].y` / `title_view.spare_c9` | `[M]`; `sym:9053`; `prg0_title.asm:95,117,448,468`; Rust `title/state.rs:18` |
| `$00CA` | `Mellows.3.x` | `SpareMemC9` 高字节（`dw`） | `shared_zp` | `mellows[3].x` / `title_view.spare_c9` | `[M]`; 同上 |
| `$00CB` | `Mellows.3.hi` | `SpareMemCB` | `shared_zp` | `mellows[3].hi` / `title_view.spare_cb` | `[M]`; `sym:9054`; `prg0_title.asm:94,116,449,514`; Rust `title/state.rs:21` |
| `$00CC` | `Mellows.3.attackState` | `SpareMemCC` | `shared_zp` | `mellows[3].attack_state` / `title_view.spare_cc` | `[M]`; `sym:9055`; `prg0_title.asm:107,583` |
| `$00CD` | `Mellows.3.attackTimer` | `SpareMemCD` | `shared_zp` | `mellows[3].attack_timer` / `title_view.spare_cd` | `[M]`; `sym:9056`; `prg0_title.asm:113,575` |
| `$00CE` | `Mellows.3.isHit` | `SpareMemCE` | `shared_zp` | `mellows[3].is_hit` / `title_view.spare_ce` | `[M]`; `sym:9057`; `prg0_title.asm:109,581` |
| `$00CF` | `Mellows.3.unused` | `SpareMemCF` | `shared_zp` | `mellows[3].unused` / `title_view.spare_cf` | `[M]`; `sym:9058`; `prg0_title.asm:106,584` |
| `$00D0` | — | `SpareMemD0` | `title`（只写保留） | — / `title.spare_d0` | `sym:9059`; `constants_ram.asm:772`; `prg0_title.asm:112`; Rust `title/state.rs:112` |
| `$00D1` | — | `SpareMemD1` | `title`（只写保留） | — / `title.spare_d1` | `sym:9060`; `constants_ram.asm:773`; `prg0_title.asm:38,110`; Rust `title/state.rs:114` |
| `$00D2` | — | `SpareMemD2` | `title`（只写保留） | — / `title.spare_d2` | `sym:9061`; `constants_ram.asm:774`; `prg0_title.asm:542,554`; Rust `title/state.rs:116` |
| `$00D3` | — | `SpareMemD3` 首字节 | `title`（只写保留） | — / `title.spare_d3` | `sym:9062`; `constants_ram.asm:775`; `prg0_title.asm:114`; Rust `title/state.rs:118` |
| `$00D4` | — | `SpareMemD3` 第 2 字节 | **排除/待处理**（零访问） | — | `constants_ram.asm:775`（`ds4` 覆盖 `$D3-$D6`；仅 `$D3` 有访问） |
| `$00D5` | — | `SpareMemD3` 第 3 字节 | **排除/待处理**（零访问） | — | 同上 |
| `$00D6` | — | `SpareMemD3` 第 4 字节 | **排除/待处理**（零访问） | — | 同上 |
| `$00D7` | — | `SpareMemD7` | `title`（只写保留） | — / `title.spare_d7` | `sym:9063`; `constants_ram.asm:776`; `prg0_title.asm:207,579`; Rust `title/state.rs:120` |
| `$00D8` | — | `IntroMusicRestart` | `title` | — / `title.intro_music_restart` | `sym:9064`; `constants_ram.asm:777`; `prg0_title.asm:119,588,595,601`; Rust `title/state.rs:68`; `title/step_glue.rs:126` |
| `$00D9` | — | `SpareMemD9` 第 1 字节 | **排除/待处理**（零访问） | — | `sym:9065`; `constants_ram.asm:778`（`ds7` 仅声明，无引用） |
| `$00DA` | — | `SpareMemD9` 第 2 字节 | **排除/待处理**（零访问） | — | 同上 |
| `$00DB` | — | `SpareMemD9` 第 3 字节 | **排除/待处理**（零访问） | — | 同上 |
| `$00DC` | — | `SpareMemD9` 第 4 字节 | **排除/待处理**（零访问） | — | 同上 |
| `$00DD` | — | `SpareMemD9` 第 5 字节 | **排除/待处理**（零访问） | — | 同上 |
| `$00DE` | — | `SpareMemD9` 第 6 字节 | **排除/待处理**（零访问） | — | 同上 |
| `$00DF` | — | `SpareMemD9` 第 7 字节 | **排除/待处理**（零访问） | — | 同上 |

### 4.4 `$00E0-$00FB`：声音零页、杂项与 SpareMem（28 B）

> 指针为 16 位 `.dw`；高字节 `$E1/$E3/$E5/$E7/$ED` 在 `.sym` 中无独立符号，由基址符号的 `dw`/`dw+1` 覆盖。
> 声音双义指针的统一 asm 证据：`constants_ram.asm:781-795`；`sound_engine.asm:315,318,321,324,331,565,567,571,573,574,580,610,611,612,614,615`。

| 地址 | asm 符号（A 级） | 语义（A/B） | 归属建议 | 字段名草案 | 证据 |
|---|---|---|---|---|---|
| `$00E0` | `APURegisterPtr` / `SoundRoutineTablePtr` | 同址双义 16 位指针：APU 寄存器目标地址 / SFX routine 表指针（B） | `shared_zp` | `shared_zp.sound_zp.e0_e1`（视图 `apu_register_ptr` / `sound_routine_table_ptr`） | `sym:9066,9067`; `constants_ram.asm:781,783`; Rust `sound/mod.rs:20`; `sound/state.rs:146-154`; `sound/mod.rs:137-152` |
| `$00E1` | 同上（高字节） | 同上指针高字节 | `shared_zp` | 同上 | `constants_ram.asm:782,784`; Rust `sound/state.rs:148-154` |
| `$00E2` | `SFXDataPtr` / `SoundRoutinePtr` | 同址双义 16 位指针：SFX 数据指针 / 当前 routine 跳转目标（B） | `shared_zp` | `shared_zp.sound_zp.e2_e3`（视图 `sfx_data_ptr` / `sound_routine_ptr`） | `sym:9068,9069`; `constants_ram.asm:786,788`; Rust `sound/mod.rs:22`; `sound/state.rs:158-166`; `sound/mod.rs:137-152` |
| `$00E3` | 同上（高字节） | 同上指针高字节 | `shared_zp` | 同上 | `constants_ram.asm:787,789`; Rust `sound/state.rs:160-166` |
| `$00E4` | `GetSoundRoutineDataPtr` | 16 位数据表指针（B） | `shared_zp` | `shared_zp.sound_zp.e4_e5: get_sound_routine_data_ptr` | `sym:9070`; `constants_ram.asm:791`; `sound_engine.asm:565,567,573,580`; Rust `sound/mod.rs:24,137-138` |
| `$00E5` | `GetSoundRoutineDataPtr` 高字节 | 同上指针高字节 | `shared_zp` | 同上 | `constants_ram.asm:792`; Rust `sound/mod.rs:138` |
| `$00E6` | `MusicChannelBase` | 音乐通道基址 16 位指针（B） | `shared_zp` | `shared_zp.sound_zp.music_channel_base` | `sym:9071`; `constants_ram.asm:794`; `sound_engine.asm:1793,1795,1814,1891`; Rust `sound/music.rs:760` |
| `$00E7` | `MusicChannelBase` 高字节 | 同上指针高字节 | `shared_zp` | 同上 | `constants_ram.asm:795` |
| `$00E8` | `SpareMemE8` 低字节 | 预留字（无访问） | **排除/待处理** | — | `sym:9072`; `constants_ram.asm:797`（仅声明） |
| `$00E9` | `SpareMemE8` 高字节 | 预留字高字节（无访问） | **排除/待处理** | — | 同上（`dw`） |
| `$00EA` | `Cntrl0Data` | 第一声道控制数据临时量（B） | `shared_zp` | `shared_zp.sound_zp.cntrl0_data` | `sym:9073`; `constants_ram.asm:799`; `sound_engine.asm:1687,1689,1701,1704,1927,1934,1940,1955,1959`; Rust `sound/hook.rs:459`; `sound/music.rs:334,588,602` |
| `$00EB` | `VolumeEnvelopeIndex` | 音量包络表索引（B） | `shared_zp` | `shared_zp.sound_zp.volume_envelope_index` | `sym:9074`; `constants_ram.asm:800`; `sound_engine.asm:1660,1668,1672`; Rust `sound/mod.rs:1108`; `sound/music.rs:562,596` |
| `$00EC` | `VolumeEnvelopePtr` 低字节 | 音量包络 16 位指针（B） | `shared_zp` | `shared_zp.sound_zp.volume_envelope_ptr` | `sym:9075`; `constants_ram.asm:802`; `sound_engine.asm:1671,1680-1684`; Rust `sound/mod.rs:1116`; `sound/music.rs:598` |
| `$00ED` | `VolumeEnvelopePtr` 高字节 | 同上指针高字节 | `shared_zp` | 同上 | `constants_ram.asm:803`; Rust `sound/mod.rs:1116` |
| `$00EE` | `SpareMemEE` 低字节 | 预留字（无访问） | **排除/待处理** | — | `sym:9076`; `constants_ram.asm:805`（仅声明） |
| `$00EF` | `SpareMemEE` 高字节 | 预留字高字节（无访问） | **排除/待处理** | — | 同上（`dw`） |
| `$00F0` | `ABStatus` | AreaInit 存入的 A/B 键状态；asm 两处写、注释均称 game 从不读（A/B） | `frame`（只写兼容位，待 Q6） | `frame.ab_status: u8` | `sym:9077`; `constants_ram.asm:807`; `prg0_title.asm:185`; `prg7_engine.asm:1836`；Rust `title/mod.rs:1314` 写事件；**错址** `frame/tick.rs:562` 写 `0x0027` |
| `$00F1` | `SpareMemF1` 首字节 | 预留 `ds9` 区（无访问） | **排除/待处理** | — | `sym:9078`; `constants_ram.asm:809`（仅声明） |
| `$00F2` | `SpareMemF1` 第 2 字节 | 预留区（无访问） | **排除/待处理** | — | `sym:9078`; `constants_ram.asm:809`（`ds9` 覆盖 `$F1-$F9`） |
| `$00F3` | `SpareMemF1` 第 3 字节 | 预留区（无访问） | **排除/待处理** | — | 同上 |
| `$00F4` | `SpareMemF1` 第 4 字节 | 预留区（无访问） | **排除/待处理** | — | 同上 |
| `$00F5` | `SpareMemF1` 第 5 字节 | 预留区（无访问） | **排除/待处理** | — | 同上 |
| `$00F6` | `SpareMemF1` 第 6 字节 | 预留区（无访问） | **排除/待处理** | — | 同上 |
| `$00F7` | `SpareMemF1` 第 7 字节 | 预留区（无访问） | **排除/待处理** | — | 同上 |
| `$00F8` | `SpareMemF1` 第 8 字节 | 预留区（无访问） | **排除/待处理** | — | 同上 |
| `$00F9` | `SpareMemF1` 第 9 字节 | 预留区（无访问） | **排除/待处理** | — | 同上 |
| `$00FA` | `MirrorCntrl` | 镜像控制字节：bit3 置 1=水平镜像（竖滚房），清 0=垂直镜像（横滚房）；asm 全字节读写（B） | `world`（备选 `render`，见 Q6） | `world.mirror_cntrl: u8` | `sym:9079`; `constants_ram.asm:811-813`; `prg7_engine.asm:169,1156,1285,2003,4867,4869,5112,7065,7091`; Rust `ram_map.rs:79`; `frame/memory.rs:1527`; `world/update.rs:75,83,92-93`; `world/elevator.rs:159-160,347-348`; `frame/nmi.rs:357`; `frame/boot.rs:89` |
| `$00FB` | `SpareMemFB` | 预留字节（无访问） | **排除/待处理** | — | `sym:9080`; `constants_ram.asm:815`（仅声明） |

---

## 5. 实体归属汇总与旧 Elevator 租约的冲突

### 5.1 主建议：gameplay 零访问 SpareMem 出账（推荐，v2 更正）

| 归属 | 地址段 | 字节 | 与旧 `Elevator 103 B` 冲突 | 说明 |
|---|---|---|---:|---|
| `world` | `$0091`, `$00FA` | 2 | 是（2 B） | 门/调色板切换方向 + 镜像控制 |
| `samus` | `$0092` | 1 | 是（1 B） | Metroid 吸附状态 |
| `enemies` | `$0097`, `$0098-$009F`, `$00A0-$00AF` | 25 | 是（25 B） | CannonIndex、MotherBrain 状态机、Skree 弹 |
| `shared_zp` | `$00B0-$00CF`, `$00E0-$00E7`, `$00EA-$00ED` | 44 | 是（44 B） | Mellow/Title 32 B phase union；声音零页 12 B |
| `title` | `$00D0-$00DF` | 16 | 是（16 B） | Title 只写保留位（`$D0-$D3/$D7`）与清环写入保留位（`$D4-$D6/$D9-$DF`）+ IntroMusicRestart `$D8` |
| `frame` | `$00F0` | 1 | 是（1 B） | ABStatus 只写兼容位（待 Q6） |
| **排除/待处理** | `$00E8-$00E9`, `$00EE-$00EF`, `$00F1-$00F9`, `$00FB` | **14** | 是（旧租约中的 14 B 也应撤销） | gameplay 无任何读写（含清环） |
| **合计** |  | **103** | **103/103 B 冲突** | 实体/共享 89 B + 排除 14 B |

> 影响：`entity_ownership.json` 的实体分母将从 302 B 变为 **288 B**（302 - 14），排除从 48 B 变为 62 B（14 零访问 + 48 栈）。
> 这需要 lead / 用户确认是否接受分母变化与 `tools/entity_ownership.py` 的 `EXCLUDED_SPANS` 扩展。

### 5.2 备选：保持 302 B 分母（14 B 改挂保留位）

| 归属 | 地址段 | 字节 | 说明 |
|---|---|---|---:|
| `world` | `$0091`, `$00FA` | 2 | 同上 |
| `samus` | `$0092` | 1 | 同上 |
| `enemies` | `$0097`, `$0098-$009F`, `$00A0-$00AF` | 25 | 同上 |
| `shared_zp` | `$00B0-$00CF`, `$00E0-$00E7`, `$00EA-$00ED`, `$00E8-$00E9`, `$00EE-$00EF`, `$00F1-$00F9`, `$00FB` | 58 | 44 B 活跃语义 + 14 B 保留位 |
| `title` | `$00D0-$00D8`, `$00D9-$00DF` | 16 | 6 B 活跃/只写 + 10 B 清环写入保留位（`$D4-$D6`、`$D9-$DF`） |
| `frame` | `$00F0` | 1 | ABStatus |
| **合计** |  | **103** | **302 B 分母保持**；但“全是活状态”措辞仍须修正（14 B 零访问 + 10 B 清环写入） |

### 5.3 旧 Elevator 账面的处置建议

- `crates/legacy-core/src/entity/mod.rs:137-143` 的 `Elevator::SPANS = [(0x0091,2),(0x0097,101)]` 全部撤销；
  `Elevator` 在本范围应 **0 B**。
- `tools/entity_ownership.py` 的两条 RULES（`0x0091`、`0x0097` → Elevator）删除，改为按上表细分；
  `data/status/nes_map.json` 中两段 `undeclared` 的 `refs` 也要同步（当前 refs 不能支持逐字段归属）。
- `world/elevator.rs:415-426` 的 `DestroyEnemies` 清理范围是**行为**，不是所有权证据；未来把清理循环迁到
  `enemies` 域时，不应为了保留清理行为而把 `$0097-$00DE` 继续挂在 Elevator 名下。
- 旧 `entity/mod.rs` 测试（`entity_spans_are_disjoint_and_total_302`，`:166-220`）需要随分母/归属调整；
  本批未改动。

### 5.4 排除字节依据汇总

| 地址 | 字节 | 依据（A 级） |
|---|---:|---|
| `$00E8-$00E9` | 2 | `SpareMemE8 dw` 仅 `constants_ram.asm:797` 声明，无 asm 引用，且不在清环区间（$33-$DF、$7A-$DE、$97-$DE）内 |
| `$00EE-$00EF` | 2 | `SpareMemEE dw` 仅 `constants_ram.asm:805` 声明，无 asm 引用，且不在清环区间内 |
| `$00F1-$00F9` | 9 | `SpareMemF1 ds9` 仅 `constants_ram.asm:809` 声明，无 asm 引用，且不在清环区间内 |
| `$00FB` | 1 | `SpareMemFB` 仅 `constants_ram.asm:815` 声明，无 asm 引用，且不在清环区间内 |
| **合计** | **14** | 以上均无读/无写；Rust 侧也无对应常量/访问器 |

> 更正（v2）：初稿把 `$00D4-$00D6`、`$00D9-$00DF` 共 10 B 也列为零访问，但被 `ClearRAM_33_DF`
> （`prg7_engine.asm:493-502`，清 `$33-$DF`）、MoreInit 清环（`:1860-1862`，清 `$7A-$DE`）、
> DestroyEnemies（`:1952-1955`，清 `$97-$DE`）在运行期写 0，Rust 已移植（`title/bridge.rs:663-665`、
> `world/room_load.rs:23-24`、`world/elevator.rs:419-420`）。故这 10 B 不计零访问、归 `title`（16 B）。

> 注：`$00D0-$00D3`、`$00D7` 是“只写不读”的 SpareMem（`prg0_title.asm` 有 `sty/sta`），
> 本批主建议仍挂 `title` 保留位，以便保留地址覆盖；若用户要把“只写不读”也出账，需另算 5 B（见 Q4）。

---

## 6. 开放问题（待用户/下一批裁定，共 6 条）

**Q1（Mellows / Skree 是否独立实体）**
`$00A0-$00AF SkreeProjectiles` 与 `$00B0-$00CF Mellows` 是并入 `enemies` 的子结构
（建议：`enemies.skree_projectiles` / `enemies.mellows`），还是各自新开顶层实体/字段？
本批倾向“并入 `enemies` 子结构，不新增顶层实体”，因为 `GameState` 目前只有 `enemies` 这一敌域槽，
且 asm 中两者都由敌域更新/绘制路径消费。**但 Mellow 的 32 B 同时被 Title 覆盖，不能只按 Q1 决定其
owner（见 Q2）。**

**Q2（`$00B0-$00CF` 的 `.union` owner）**
Mellow 32 B 与 Title 的 32 B 重叠：两边都是活的写路径（Mellow 见 `prg7_engine.asm`，Title 见 `prg0_title.asm`）。
本批建议：**归 `shared_zp` 的 phase-union（Mellow 视图 + Title 视图共用一个 owner），不归 `enemies`
也不归 `title`**。如果用户坚持单一业务实体，则只能在 `enemies` 与 `title` 中二选一；无论选谁，另一方的
写路径都必须变成“向共享区写”，这会削弱“实体只碰 self”的目标架构。请裁定：
(a) 共享区 owner（推荐），还是 (b) 归 `enemies`/归 `title`（并明确写侧规则）。

**Q3（`$00E0-$00EF` 声音零页归谁）**
本批建议归 `shared_zp.sound_zp`，**不归 `apu_log`**（`apu_log` 记录的是 `$4000-$4017` APU 寄存器写入，
`entity/mod.rs:101-105`）；`$E0-$E5` 的显式访问器与 `docs/spec/sound-ram-face.md` 的“只做访问器、不并入
业务 struct”保持兼容。需要裁定：
(a) 账面上归 `shared_zp`，API 暂时保留现有 `sound/state.rs`/`frame/memory.rs` 访问器；
(b) 新建 `sound` 顶层实体（当前 `GameState` 没有）；或
(c) 归 `frame`（现有 `frame/memory.rs` 是 raw-surface 汇聚点）。
另外，v3.2 文本中的 “Sound/…” 不在当前实体集合里，需要同步更正。

**Q4（零访问 SpareMem 是否出账 + 分母）**（已在 §9 裁定；v2 更正为 14 B / 288 B；初稿正文如下，已被 §9/§9.2 取代）
本批建议排除 24 B（清单见 §5.4），把实体分母从 302 B 降到 278 B；备选是保留 302 B、把 24 B 挂
`title`/`shared_zp` 保留位。是否接受“零访问字节出账，分母下降”？另外，只写不读的
`$D0-$D3/$D7` 以及 Title 分支里其它只写 SpareMem 是否也一并出账（会再减少分母）？
**此决定直接影响 `tools/entity_ownership.py --check` 的期望值。**

**Q5（Tourian Boss 域：`$0097 CannonIndex` 与 MotherBrain `$0098-$009F` 的分组）**
建议：`$0098-$009F` 作为 `enemies.mother_brain` 子结构（不新增 `MotherBrain` 顶层实体）；
`$0097 CannonIndex` 作为 `enemies.cannon_index` 兼容字段，或按“暂态循环索引”出账/ephemeral。
需要裁定：
(a) 现有 `enemies` 子结构（推荐）；(b) 把 MotherBrain 独立成实体并移出 `enemies`；
(c) `$0097` 是否值得持久化（Rust 当前无地址级消费，只有清理范围）。

**Q6（`$00FA MirrorCntrl` 与 `$00F0 ABStatus`）**
建议 `$00FA` 归 `world`（渲染的 `render.mirror` 是派生视图，`frame/memory.rs:1527`），
`$00F0 ABStatus` 归 `frame` 作为只写兼容位。需要裁定：
(a) `$00FA` 归 `world` 还是 `render`（若归 `render`，`world/update.rs`/`world/elevator.rs` 的写入改走
`render` 接口）；
(b) `$00F0` 归 `frame`、归 `title`，还是与 SpareMem 一起排除；
(c) 是否把 `frame/tick.rs:562` 的 `0x0027` 与 `world/room_load.rs:91` 的 `0x002B` 修正列为同批
的前置修复（它们当前写错地址，影响未来的边界恒等/差分验证）。

---

## 7. 与既有说法不符、待校正项

1. **“302 B 全是活状态 / 0 scratch”与证据不符**
   - 本批有 14 B gameplay 零访问（`$E8-$E9`、`$EE-$EF`、`$F1-$F9`、`$FB`），另 10 B（`$D4-$D6`、`$D9-$DF`）被清环写 0；
   - `$E0-$EF` 是声音引擎的指针/索引临时区，`docs/spec/sound-ram-face.md` §1 明确把 `$E0-$E5`
     定义为“瞬时指针 scratch”，且要求不并入业务 struct；
   - `$B0-$CF` 里存在 Mellow `unused` 字节和 Title 只写 SpareMem。
   - 因此计划 §2.4 的“0 字节是 scratch”“全是活状态”必须按实际取证更正；至少要区分
     “活跃语义 / 只写保留 / 零访问保留 / 瞬时 scratch”。
2. **计划 v3.2 的 `$B0-$CF=Mellows 4×8` 漏了 union 宽度**
   - `.union` 是 `$B0-$DF` 共 48 B；`$D0-$DF` 只有 Title 分支（`$D8=IntroMusicRestart` 等），
     没有 Mellow 别名。逐字节表必须把 `$D0-$DF` 单独标成 Title，不能按 Mellow 4×8 处理。
3. **计划 v3.2 的实体落点提到 “Sound”，实体集合无此字段**
   - `GameState` 仅有 `apu_log`（APU 写日志），没有 `sound`；Q3 必须给出落点。
4. **`nes_map.json` 的 refs 与 `tools/entity_ownership.py` 的 Elevator 规则是粗桶**
   - `world/elevator.rs:425`（现文件行号为 `:419-426` 的 `DestroyEnemies`）、`world/update.rs:75`
     （`MirrorCntrl`）、`world/elevator.rs:159-160`（`MirrorCntrl`）都不能支持 103 B 的逐字段归属；
     `--check` 的 PASS 不能作为“归属语义正确”的证明。
5. **Rust 地址错位（需修复，非本任务范围）**
   - `world/room_load.rs:91`：`mem.write_ram(0x002B, 0); // DoorPaletteChangeDir`，而 asm 与
     `world/room_draw.rs:880/888` 支持 `$0091`；
   - `frame/tick.rs:562`：`mem.write_ram(0x0027, ab); // ABStatus（:254 族）`，而 asm 的 ABStatus 是 `$00F0`
     （`constants_ram.asm:807`）。
6. **`MotherBrainHi` 不是生命值**
   - asm 消费点（`prg3_tourian.asm:862,1113,1365,1427,1458,1478,1516,1613,1669,1673`）显示它参与
     nametable/房间缓冲高字节运算；Rust 也有 `ram_map.rs:437 MOTHER_BRAIN_HI`，不能按 HP 字段理解。
7. **`$0097 CannonIndex` 在 Rust 侧尚无地址级消费**
   - 需要避免下一批按“现有 Rust 常量”反向推断 `CannonIndex` 已是 typed 字段；实际上
     `enemy/cannon.rs` 使用局部索引，`$0097` 只出现在 `world/elevator.rs:419` 的清理范围。

---

## 8. 有利性/遗留假设（C 级，不进入结论）

- `$009D MotherBrainHi` 的精确 nametable 语义来自 asm 的数据流推断（B），未做 Mesen2 动态 trace；
  本批只用于归属/命名，不把它写成“已证实为某某房间号”。
- `$00FA MirrorCntrl` 除 bit3 外的其它位（`$47` 写入中的 `$40/$04/$02/$01`）未逐位取证；
  本批保留为 `u8`，不细分位域。
- `$00B0-$CF` 的 “phase union” 设计是 C 级实现建议；在 Mesen2 上确认 Mellow/Title 两分支的
  时间相位（串行、互斥）与是否需要 discriminant，是下一批实现前的前置证据。
- 本文的“零访问”判据 = 全仓 `grep` 符号名（含点号/逗号偏移形式）**加上**排查所有按索引清环
  （`ClearRAM_33_DF` `$33-$DF`、MoreInit `$7A-$DE`、DestroyEnemies `$97-$DE`）；初稿只做了前者，
  v2 已补后者。仍可能存在未显式符号名、非这三处清环的间接索引写；目前未观察到。开机
  `$0000-$07FF` 全清覆盖全部 RAM，不作为判据。
- 未运行差分/视觉门禁（任务为只读取证，未改代码）；`tools/entity_ownership.py --check` 的 PASS
  仅是工具账面复核。

## 9. 裁定（2026-12-16，lead）

> 本节为 lead 对 §6 六个开放问题的裁定，作为批次 10 实现口径。

| 问题 | 裁定 | 理由 |
|---|---|---|
| Q1 Skree/MotherBrain 分组 | 并入 `enemies` 子结构：`enemies.skree_projectiles`（$00A0-$00AF，4×4 B）与 `enemies.mother_brain`（$0098-$009F，8 B）；不新增顶层实体 | 与 `Enemies`（slots/explosions/boss）同域；asm 中由敌域更新/绘制路径消费；新增顶层实体会再拆 GameState 语义边界 |
| Q2 $00B0-$00CF union owner | (a) `shared_zp` phase-union：一个存储 + Mellow 32 B 视图 / Title 32 B 视图两个具名视图；写侧按 phase 写同一存储 | 两边都是活跃写路径（Mellow prg7_engine.asm / Title prg0_title.asm）；二选一会让另一方写共享区，破坏「实体只碰 self」；$00D0-$00DF 无 Mellow 别名，不属 union 争议 |
| Q3 $00E0-$00EF 声音零页 | (a) `shared_zp.sound_zp`（$00E0-$00E7 + $00EA-$00ED 活跃 12 B）；API 暂留 `sound/state.rs`、`frame/memory.rs` 访问器；不新建 `sound` 顶层实体、不归 `apu_log` | `apu_log` 是 $4000-$4017 APU 写日志（不是零页）；`sound-ram-face.md` §1/§2.4 只覆盖 zp `$E0-$E5`（瞬时 scratch、只做访问器），不覆盖 `$E6-$E7/$EA-$ED`；本批 `shared_zp.sound_zp` 是实体账面的存储归属，运行期访问器路径不变（不新建 sound 顶层实体，也不把 $E0-$E5 并入 sound 业务 struct） |
| Q4 gameplay 零访问 SpareMem（v2 更正） | 排除 **14 B**（$00E8-$00E9、$00EE-$00EF、$00F1-$00F9、$00FB）；实体分母 302 → **288 B**；`$00D4-$00D6/$00D9-$00DF` 10 B 被清环写 0，归 `title`（$00D0-$00DF 共 16 B，asm 原名 `spare_mem_*`）；只写不读的 $00D0-$00D3/$00D7 仍归 `title` | 判据 = gameplay 运行期读写（含按索引清环，不含开机全清）；初稿「24 B 无任何读写」错误：`ClearRAM_33_DF`（prg7_engine.asm:493-502）、MoreInit 清环（:1860-1862）、DestroyEnemies（:1952-1955）在运行期写这 10 B，Rust 已移植（title/bridge.rs:663-665、world/room_load.rs:23-24、world/elevator.rs:419-420）。14 B 与清环/具名引用均无交，可出账 |
| Q5 CannonIndex/MotherBrain | (a) `enemies.cannon_index`（$0097）与 `enemies.mother_brain`（$0098-$009F）；不独立成顶层 | 同 Q1 |
| Q6 MirrorCntrl/ABStatus/错址前置 | $00FA → `world`（render.mirror 是派生视图）；$00F0 → `frame`（只写兼容位）；两处 Rust 错址（`frame/tick.rs:562` 0x0027→0x00F0、`world/room_load.rs:91` 0x002B→0x0091）列为同批前置修复（独立 commit + 证据） | 两条错址是移植错误（asm `sta ABStatus`/`stx DoorPaletteChangeDir` 分别见 prg7_engine.asm:1836/:1925），与归属无关，须先修以免边界恒等/差分再受污染 |

### 9.1 裁定后的归属汇总（v2 更正：288 B 实体 + 14 B zero-access 排除 + 48 B 栈排除 = 350 B）

| 实体 | 字节 | 地址 |
|---|---:|---|
| World | 199 | $0091(1) + $00FA(1) + 既有 197 |
| Samus | 1 | $0092 |
| Enemies | 25 | $0097(1) + $0098-$009F(8) + $00A0-$00AF(16) |
| SharedZp | 44 | $00B0-$00CF(32) + $00E0-$00E7(8) + $00EA-$00ED(4) |
| Title | 16 | $00D0-$00DF（只写 $D0-$D3/$D7、清环写入 $D4-$D6/$D9-$DF、$D8 IntroMusicRestart） |
| Frame | 1 | $00F0(1) |
| Render | 2 | 既有 $00FE-$00FF |
| **合计** | **288** | |

排除 62 B = 零访问 14 B + 栈 48 B。

### 9.2 更正（2026-12-16，v-b10 复核 B1 后）

> 【2026-12-16 更正】§9 Q4 初版把 `$00D4-$00D6`、`$00D9-$00DF`（10 B）与 14 B 一并记为「零访问」，
> 分母 278。**这是错的**：这 10 B 被 `ClearRAM_33_DF`（`prg7_engine.asm:493-502`，`$33-$DF`）、
> MoreInit 清环（`:1860-1862`，`$7A-$DE`）、DestroyEnemies（`:1952-1955`，`$97-$DE`）在 gameplay
> 运行期写 0，Rust 已移植（`title/bridge.rs:663-665`、`world/room_load.rs:23-24`、`world/elevator.rs:419-420`）。
> 「零访问」判据定为 **gameplay 运行期读写（含具名引用与按索引清环；不含开机 `$0000-$07FF` 全清）**。
> 因此真正零访问 = 14 B（`$00E8-$00E9`、`$00EE-$00EF`、`$00F1-$00F9`、`$00FB`），实体分母 = **288 B**
> （Title 6→16：$D0-$DF 全归 Title；其余不变），排除 = 14 + 48 = 62 B。

### 9.3 批次 11 首版落地字段名与边界（2026-12-16；**已被 §10 取代，字段名作废**）

> 【2026-12-16 更正】本节是 v3.4 口径下批次 11 的首版落地（按内存布局建 `SharedZp`/`MellowOrTitleZp`/`SoundZp`/
> `MotherBrainZp`、`_zp` 后缀、`::SPANS` 常量）。用户裁定不对零页建模后，代码已按 §10 重做，本节仅留作历史记录。

§9 裁定的 89 B（Samus 1 + Enemies 25 + SharedZp 44 + Title 16 + Frame 1 + Render 2）落成实体字段 + 装载/投影边界：

| 实体 | Rust 字段（asm 名对照） | 边界方法 |
|---|---|---|
| Samus `$0092` | `SamusState::metroid_on_samus: u8`（私有，`metroid_on_samus()` / `set_metroid_on_samus()`） | `entity/mod.rs` 内 `impl SamusState::load_metroid_on_samus` / `write_metroid_on_samus`（`samus/state.rs` 不直接索引 `.ram`，避免 arch-coupling 新增 direct 依赖） |
| Enemies `$0097` | `Enemies::cannon_index: u8`（`CannonIndex`） | `Enemies::from_nes` / `write_nes` |
| Enemies `$0098-$009F` | `Enemies::mother_brain_zp: MotherBrainZp` = `status`(`$98`) / `phase99`(`$99`，同址三义：QtyHits/DeathStringID/TimeBombCounter) / `phase9a`(`$9A`，同址二义：AnimBrainDelay/DeathInstrID) / `anim_eye_delay`(`$9B`) / `anim_frame_table_id`(`$9C`) / `hi`(`$9D`) / `is_hit`(`$9E`) / `flash_delay`(`$9F`) | 同上 |
| Enemies `$00A0-$00AF` | `Enemies::skree_projectiles: [SkreeProjectile; 4]`，每槽 `die_delay/y/x/hi`（4 B） | 同上 |
| SharedZp `$00B0-$00CF` | `SharedZp::mellow_or_title: MellowOrTitleZp`（Title 视图 23 个具名字段：`spare_mem_b0:[u8;7]`、`spare_mem_b7`、`spare_mem_b8:[u8;3]`、`spare_mem_bb`、`cross_msl_0to3_slow_delay`、`cross_msl_4to7_spawn_delay`、`spare_mem_be`、`second_crosshair_sprites`、`flash_screen`、`palette_data_index`、`screen_flash_palette_index`、`intro_star_offset`、`fade_data_index`、`spare_mem_c5`、`cross_explode_length_index`、`is_updating_cross_explode`、`sprite_load_pending`、`spare_mem_c9:u16`(LE，$C9/$CA)、`spare_mem_cb`、`spare_mem_cc`、`spare_mem_cd`、`spare_mem_ce`、`spare_mem_cf`）；Mellow 视图经 `mellows()` / `set_mellows([Mellow;4])` 读写同一份存储（`Mellow` 8 字段 `status/y/x/hi/attack_state/attack_timer/is_hit/unused`） | `SharedZp::from_nes` / `write_nes` + `MellowOrTitleZp::from_nes` / `write_nes` |
| SharedZp `$00E0-$00E7` + `$00EA-$00ED` | `SharedZp::sound_zp: SoundZp` = `apu_register_ptr:u16`（$E0-$E1，同址双义 SoundRoutineTablePtr）/ `sfx_data_ptr:u16`（$E2-$E3，同义 SoundRoutinePtr）/ `sound_routine_data_ptr:u16`（$E4-$E5）/ `music_channel_base:u16`（$E6-$E7）/ `cntrl0_data`（$EA）/ `volume_envelope_index`（$EB）/ `volume_envelope_ptr:u16`（$EC-$ED） | `SharedZp::from_nes` / `write_nes` + `SoundZp::from_nes` / `write_nes` |
| Title `$00D0-$00DF` | `Title::spare_mem_d0` / `d1` / `d2` / `spare_mem_d3:[u8;4]`（$D3-$D6）/ `spare_mem_d7` / `intro_music_restart`（$D8）/ `spare_mem_d9:[u8;7]`（$D9-$DF） | `Title::from_nes` / `write_nes` |
| Frame `$00F0` | `FrameState::ab_status: u8` | `FrameState::from_nes` / `write_nes` |
| Render `$00FE-$00FF` | `RenderState::mask_zp: u8`（asm `PPUMASK_ZP` $00FE）、`RenderState::ctrl_zp: u8`（asm `PPUCTRL_ZP` $00FF） | `RenderState::load_staged_registers` / `write_staged_registers`（只动 2 B；实现于 `entity/projection.rs`）；字段名不带 `ppu` 前缀是为不增长 semantic-purity 的 only-shrink 计数（注释保留 asm 原名） |

边界规则：`entity` 模块是 NES 字节布局的唯一合法处（`from_nes`/`write_nes` 边界）；实体方法只读写自身字段。
新增 6 个往返测试（`cargo test -p legacy-core --lib entity::` 19 个绿）：Title 16 B、SharedZp 44 B（含 Mellow 4 槽视图互逆与 $C9/$CA 小端）、Frame 1 B、Render 2 B、Samus 1 B、Enemies 零页 25 B；
均断言 owned 字节逐字节往返且面外哨兵（零访问 14 B、栈 `$01D0`、相邻实体起点）未被写。

## 10. 建模口径更正：零页不是要建模的机制（v3.5，2026-12-16）

### 10.1 用户裁定与原则

用户（m06733）：「我质疑的是 zp 机制本身，我们必须对 zp 建模吗？它是 nes 硬件机制，我们不希望模拟」。
裁定：**不对零页机制建模**。零页（6502 寻址方式）只是这些变量在 ROM 地址空间里的位置，不是运行期对象；
运行期模型只保留语义状态；地址只出现在装载/投影边界（`from_nes`/`write_nes`）与证据账本
（`data/status/entity_ownership.json` / `nes_map.json`）。

规则：
1. **只留语义状态**：活动变量归语义所属实体；例程临时量/指针 → 局部变量/参数/返回值；
   同址异义按语义分别暴露（有跨阶段残值依赖先取证再显式表达）；只写不读保留字节不入字段。
2. **不建零页机制**：无零页数组、无零页寻址、无 `_zp` 后缀结构、无 union 视图容器、无 `::SPANS` 地址表常量。
3. **账本是证据**：归属表记录每个地址承载的语义实体或排除类别，供完备性对账；账本不驱动代码结构。

### 10.2 归属与排除（账本 v4；`tools/entity_ownership.py --check`）

350 B = **258 B 语义实体** + **92 B 排除**：

| 类 | 字节 | 字节数 | 明细 |
|---|---|---|---|
| 语义 · World | 199 | `$0317-$03CF` 185 对象池尾部；`$0033/$0037-$003A` 5 room_ram；`$0049/$004F-$0052/$00FC-$00FD` 7 camera；`$0091` DoorPaletteChangeDir；`$00FA` MirrorCntrl |
| 语义 · Samus | 1 | `$0092` MetroidOnSamus |
| 语义 · Enemies | 53（owner 口径；唯一字节 44） | `$0097` CannonIndex 1；`$0098-$009F` MotherBrain 状态机 8；`$00A0-$00AF` SkreeProjectiles 16；`$00B0-$00CF` 中 Mellow 独占 19（`$B0-$B6/$B8-$BB/$BE/$C5/$C9-$CE`）+ 与 Title 共享 9（`$BC-$BD/$C0-$C4/$C6/$C8`） |
| 语义 · Title | 12（owner 口径；唯一字节 3） | `$BF` SecondCrosshairSprites、`$C7` IsUpdatingCrossExplode、`$D8` IntroMusicRestart + 与 Enemies 共享 9（`$BC-$BD/$C0-$C4/$C6/$C8`：CrossMsl0to3SlowDelay/CrossMsl4to7SpawnDelay/FlashScreen/PaletteDataIndex/ScreenFlashPaletteIndex/IntroStarOffset/FadeDataIndex/CrossExplodeLengthIndex/SpriteLoadPending） |
| 语义 · Render | 2 | `$00FE` PPUMASK_ZP（下一 vblank 提交值）、`$00FF` PPUCTRL_ZP |
| 排除 · write-only | 18 | `$00B7/$00CF`（Mellow 槽 unused / Title SpareMemB7/CF）、`$00D0-$00D7`、`$00D9-$00DF`、`$00F0` ABStatus（`constants_ram.asm:811` "Never used"） |
| 排除 · scratch | 12 | `$00E0-$00E7` 声音指针、`$00EA-$00ED` 音量包络临时量（`docs/spec/sound-ram-face.md` §1/§2.4） |
| 排除 · zero-access | 14 | `$00E8-$00E9/$00EE-$00EF/$00F1-$00F9/$00FB`（§9 Q4/§9.2） |
| 排除 · stack | 48 | `$01D0-$01FF` 6502 硬件栈（`docs/spec/stack-face-0108.md` §0 段 C） |

（owner 口径合计 199+1+53+12+2=267，phase-shared 9 B 双计 ⇒ 唯一语义字节 258；258+92=350。）

共享 9 B 的 phase 语义：`$BC/$BD/$C0-$C4/$C6/$C8` 既是 Title 的准星/标题动画状态，也是 Mellow 4 槽
（status/y/x/hi/attack_state/attack_timer/is_hit）中的对应字节；两者是不同实体、不同阶段的状态，
边界按阶段分别装载/投影，**不在代码里建 union 容器**（账本记双 owner）。

### 10.3 字段与边界（批次 11 重做）

| 实体 | 运行期字段（语义名） | 边界 |
|---|---|---|
| `Title` | `cross_msl_0to3_slow_delay`($BC)、`cross_msl_4to7_spawn_delay`($BD)、`second_crosshair_sprites`($BF)、`flash_screen`($C0)、`palette_data_index`($C1)、`screen_flash_palette_index`($C2)、`intro_star_offset`($C3)、`fade_data_index`($C4)、`cross_explode_length_index`($C6)、`is_updating_cross_explode`($C7)、`sprite_load_pending`($C8)、`intro_music_restart`($D8)（12 字段） | `Title::from_nes` / `write_nes` 只读写这 12 B |
| `Enemies` | 新增 `mellows: [Mellow; 4]`（每槽 `status/y/x/hi/attack_state/attack_timer/is_hit`；`unused` 不入字段）；`mother_brain_state: MotherBrainState`（`status`$98、`$99` 三义访问器 `qty_hits`/`death_string_id`/`time_bomb_counter`、`$9A` 二义访问器 `brain_delay`/`death_instr_id`、`anim_eye_delay`$9B、`anim_frame_table_id`$9C、`hi`$9D、`is_hit`$9E、`flash_delay`$9F）；`cannon_index`$97；`skree_projectiles: [SkreeProjectile; 4]`$A0-$AF | `Enemies::from_nes` / `write_nes` |
| `Samus` | 保持 `metroid_on_samus`（`$0092`） | `entity/projection.rs` 内 `impl SamusState` 的 `load_metroid_on_samus` / `write_metroid_on_samus` |
| `RenderState` | 保持 `ppumask`/`ppuctrl`；`$00FE/$00FF` 影子改名 `staged_mask`/`staged_ctrl`（语义 = 下一 vblank 提交值） | `RenderState::load_staged_registers` / `write_staged_registers`（实现于 `entity/projection.rs`） |
| `FrameState` | **删除 `ab_status`**（$00F0 只写不读、不是语义状态；写入仍由 `frame/tick.rs` 的 `area_init` 边界写保留） | 无 |
| `SharedZp`/`MellowOrTitleZp`/`SoundZp`/旧 `Mellow` 视图 | **删除**（`Mellow` 类型保留，作为 `Enemies.mellows: [Mellow; 4]` 的元素） | — |
| `::SPANS` 常量 | **删除**（归属分母由 `entity_ownership.py --check` 机械对账） | — |

`$0099`/`$009A` 同址多义：一个字节只有一份真实存储，语义访问器分别暴露、不合并命名；
`$009A` 存在**跨阶段残值依赖**（进入消融期时 asm 不重置，`prg3_tourian.asm:1238` 直接
`inc MotherBrainDeathInstrID`，沿用存活期 `AnimBrainDelay` 留下的值）——建模须保留该字节的延续性，
不能按阶段丢弃；`$0099` 在 `MotherBrain_Killed` 由 `sty MotherBrainDeathStringID` 写 0（进入消融期即重置）。

边界恒等测试：每个实体只断言自身语义字节往返 + 面外哨兵不被写；phase-shared 字节按阶段各自测试；
`GameState` 级一次投影无法同时表达两个阶段（需阶段选择器，接入调用链时再做）。

**边界模块**：全部 NES 地址常量与 `from_nes`/`write_nes` 边界实现集中在私有模块
`crates/legacy-core/src/entity/projection.rs`（`mod projection;`，不对外暴露地址表）；领域模块
`entity/mod.rs`、`entity/enemy.rs`、`entity/world.rs` 不含地址基址常量、不含 `::SPANS` 表、
不含「任意基址」参数——装载/投影只按固定槽表读写。`enemy.rs`/`world.rs` 的纯域类型方法（编解码 16 B 槽、
房间行映射等）与地址无关，保留在域文件。

### 10.4 批次 1 阶段 B 第 1 步：敌域实体持有 + 路由（2026-12-16）

按 `docs/design/entity-owned-memory-plan.md` §3.1 批次 1 阶段 B：先做「实体持有 + 装载/投影」最小闭环。

| 项 | 内容 |
|---|---|
| 运行期真相 | `crates/legacy-core/src/state.rs` 的 `Manager.enemies: crate::entity::Enemies`（原 `[SlotState; 12]`）；`snapshot_nes()` 改 `self.enemies.write_nes(&mut img)` |
| 字节面路由 | `crates/legacy-core/src/memmap/raw.rs`：`read_ram`/`write_ram` 在镜像归一后先查敌域 RAM（`$0400-$04FF`）与零页 53 B（`$0097` CannonIndex、`$0098-$009F` MotherBrainState、`$00A0-$00AF` Skree、`$00B0-$00CE` Mellow 4×7），再走既有 typed 路由；`read_wram`/`write_wram` 先查 `$6AF4-$6BF3` 256 B（替换旧 `split_ens_extra` 7 B/槽路由） |
| 实体字节访问器 | `crates/legacy-core/src/entity/enemy.rs`：`EnemyRam`/`EnemyWram`/`ExplosionRam`/`ExplosionWram`/`MotherBrainState`/`Mellow`/`SkreeProjectile` 各加 `get_byte(off: u16)`/`set_byte(off: u16, v: u8)`（纯槽内偏移，不含 NES 基址；Mellow 每槽 `+7` unused 不入字段，路由返回 `None`/`false` 落字节面） |
| 边界路由函数 | `crates/legacy-core/src/entity/projection.rs`：`read_enemy_ram`/`write_enemy_ram`（`$0400-$04FF`：slots 12×16 → explosions 4×8 → mother_brain → mellow）、`read_enemy_wram`/`write_enemy_wram`（`$6AF4-$6BF3` 同构）、`read_enemy_zero_page`/`write_enemy_zero_page`、`enemy_ram_addrs()`/`enemy_wram_addrs()`/`enemy_zero_page_addrs()`；删除旧 `snapshot_typed_enemy_slots` |
| 回灌清单 | `crates/legacy-core/src/frame/memory.rs`：`TypedRestoreManifest::wram_addrs()` 改为 `entity::enemy_wram_addrs()`（256 B）；`ram_addrs()` 追加 `enemy_ram_addrs()` + `enemy_zero_page_addrs()`；`restore_mss` 用输入 ram/wram 构造 `NesImage` 后 `Enemies::from_nes(&img)` |
| 归属声明对账 | `crates/legacy-core/src/memmap/nesmap.rs` 的 `enemy_owner_bytes_agree_with_restore_manifest` 改为：manifest == 敌域 WRAM 256 B；旧声明 `Enemy::SPANS`（84 B）+ `EnemyExtraFace::SPANS`（140 B）⊆ manifest；差集 = `$6BD4-$6BF3`（32 B，EnMotherBrainExtra/EnMellowHandlerExtra，此前不在 nes-map 比对面 `EXTRA_RANGE`） |
| 测试 | `entity/projection.rs::manager_routing_reaches_entity_fields_for_enemy_domain`（RAM 槽 0 y / 爆散槽 0 y / WRAM 槽 0 status / 零页 CannonIndex/Skree/Mellow 走实体字段且 storage 保持 0；Mellow `+7` 留字节面）；`frame/memory.rs` 的 `explosion_extra_face_stays_outside_typed_manifest` 改写为 `explosion_extra_face_is_entity_owned_and_carves_out_storage`；`every_typed_face_is_covered_by_restore_manifest` 补敌域两 face |

读数：`cargo test -p legacy-core --lib` 1334 passed；`cargo test --workspace` 1538 passed（baseline 1537→1538）；
`python3 gates/cli.py check` PASS=25 FAIL=0 SKIP=3 TOLERATED=1；`tools/entity_ownership.py --check` PASS。

未做（后续）：把敌域逻辑（`enemy/motion.rs` 等 `Enemy<'a>` 视图方法）迁进实体方法、去掉视图的 `&mut Manager`。

### 10.5 批次 1 阶段 B 第 2 步：叶子单槽例程迁入 `entity::Enemy`（2026-12-16）

按 `docs/design/module-refactor-timing.md` §1.3：**叶子单槽例程**（只读写单槽自身字段 + 显式上下文参数）迁入实体方法；**编排/跨槽例程**（`enemy_move`/`enemy_delta_for_move`/`apply_enemy_delta_axis`、各 `Enemy<'a>` 视图与碰撞检查）仍留在 `enemy/motion.rs`，待后续步骤。

| 实体方法（`crates/legacy-core/src/entity/enemy.rs`） | asm 锚 | 旧调用点 |
|---|---|---|
| `Enemy::trigger_resting()` | `EnemyTriggerResting ; $81B8` | `enemy/motion.rs` 的 `enemy_trigger_resting` 委托 |
| `Enemy::trigger_resting_clear_accel_y()` / `_accel_x()` | `$81B1` / `$81C0` | `enemy_trigger_resting_clear_accel_y/x` 委托 |
| `Enemy::delta_y_using_acceleration() -> i8` | `EnemyGetDeltaY_UsingAcceleration ; $833F` | `enemy_get_delta_y_using_acceleration` 委托 |
| `Enemy::delta_x_using_acceleration() -> i8` | `EnemyGetDeltaX_UsingAcceleration ; $8395` | `enemy_get_delta_x_using_acceleration` 委托 |
| `Enemy::speed_to_position_parts(dy, dx, scroll_dir)` | `ApplySpeedToPosition ; 07:FD8F` 拆分变体 | `apply_speed_to_position_parts` 委托 |
| `Enemy::apply_speed_to_position(dy, dx, scroll_dir) -> bool` | `ApplySpeedToPosition ; 07:FD8F` | `apply_speed_to_position` 委托 |
| `speed_to_position_raw(y0, x0, hi0, dy, dx, scroll_dir)`（纯函数） | 同上原始三元组 | `apply_speed_to_position_raw` 委托 |

- 语义不变：旧函数签名 `(mem, x, ...)` 保留，内部 `mem.enemies.slots[slot_of(x) as usize]` 委托；`scroll_dir` 由 `mem.scroll_dir()` 读出后作为显式参数传入实体方法。累加/钳位/进位/回绕逐位对照旧实现。
- 实体方法零 `read_ram`/`write_ram`，零 `&mut Manager`。
- 测试：`entity::enemy::tests` 8 个实体级单测（TriggerResting 位保留与两轴分别清 accel、Y 加速亚像素进位与 ±14 钳位、X 加速负加速符号扩展/进位/±14 钳位、ApplySpeedToPosition 竖滚回绕与横滚失败不写回、横滚 X 回绕）；`enemy::motion` 既有 27 测保持通过；`entity::projection::tests` 新增 `boss_slot_bases_are_pinned_in_both_faces` 钉死 `$04E0`/`$04F0`/`$6BD4`/`$6BE4` 两个首领槽基址（v-b1b-s1 复核非阻断项）。
- 读数：`cargo test -p legacy-core --lib` 1343 passed；`cargo test --workspace` 1547 passed（baseline 1538→1547）；`gates/cli.py check` PASS=25 FAIL=0 SKIP=3 TOLERATED=1。

未做（后续）：`enemy_move`/`enemy_delta_for_move`/`apply_enemy_delta_axis`/`enemy_if_move_failed_*`/`enemy_move_one_pixel_*`/`enemy_check_move_*` 仍用 `Enemy<'a>` 视图与 `&mut Manager`（需先把碰撞/数据表上下文改为显式参数）。

### 10.6 批次 1 阶段 B 第 3 步：移动失败/反弹处理器迁入 `entity::Enemy`（2026-12-16）

`enemy_if_move_failed_bounce` / `enemy_if_move_failed_vertical` / `enemy_if_move_failed_horizontal` 的判定与字段改写逻辑迁入 `entity::Enemy` 方法；`motion.rs` 保留 `(mem, x, ...)` 签名作为薄委托，仅负责槽号与两张区域表（`L968B[type]`=`l968b_of`、`L977B[type]`=`l977b_raw`）的取数，并把它们与 `up`/`right` 作为显式参数传入。

| 实体方法（`crates/legacy-core/src/entity/enemy.rs`） | asm 锚 | 旧调用点 |
|---|---|---|
| `Enemy::move_failed_vertical(up, l977b, l968b)` | `EnemyIfMoveFailedUp $80B8` / `_Down $80FB` | `enemy_if_move_failed_vertical` 委托 |
| `Enemy::move_failed_horizontal(right, l977b, l968b)` | `EnemyIfMoveFailedRight $8134` / `_Left $816E` | `enemy_if_move_failed_horizontal` 委托 |
| `Enemy::bounce_vertical(l968b, l977b)` / `bounce_horizontal(l968b, l977b)` | `EnemyIfMoveFailedVertical_Bounce $81FC` / `_Horizontal_Bounce $81C7` | `enemy_if_move_failed_bounce` 委托 |

- 语义与旧实现逐位一致：`l968b & 0x20` 不反弹（该判定在翻朝向/翻 accel 之后**再查一次**，asm 原样保留）；`data05` bit7（`0x80`）走 bounce 分支；`l977b & 0x40 == 0` 为 movement-string 类（仅 `bit1` 翻 `0x04` / `bit0` 翻 `0x01`）；加速类按 `data1F` 的 `0x80` 分支做 `ror16` 减半（`carry_in` 区分方向）或触发休止（`data05 |= 0x20` 且清对应 accel），`data1F == 0` 也走 bounce；bounce 翻 `data05` 对应位、`accel` 取负、加速类翻子像素（`$0406`=`speedSubPixelY` / `speedSubPixelX`）再翻速度。
- `enemy/motion.rs` 的 `enemy_move`/`enemy_delta_for_move`/`apply_enemy_delta_axis`/`enemy_move_one_pixel_*`/`enemy_check_move_*` 仍依赖 `Enemy<'a>` 视图与 `&mut Manager`（碰撞/数据表上下文待后续步骤显式化）。
- 测试：`entity::enemy::tests` 新增 6 测（竖直/水平 bounce 正负路径与 `l968b` bit5 阻断、串类翻向位、加速类 `data1F` `0x40`/`0x80` 的 rest 与减半、bounce 分支）；`enemy::motion` 既有 27 测全部保持通过。
- 读数：`cargo test -p legacy-core --lib` 1349 passed；`cargo test --workspace` 1553 passed（baseline 1547→1553）；`gates/cli.py check` PASS=25 FAIL=0 SKIP=3 TOLERATED=1；`tools/entity_ownership.py --check` PASS（258 B 语义/30 段 + 排除 92 B）。
