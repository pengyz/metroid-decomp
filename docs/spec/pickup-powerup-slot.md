# 规格：拾取面 PowerUps 槽（`$0748-$0757`）与 S2/S3 边界

> 范围：RAM 层退役第 2 批（`pickup`）。本批只处理 **PowerUps 面**（2 槽 × 8 B）及其全部直接读写点（`pickup/spawn.rs` 四处、
> `frame/tick.rs` 开机预置、`world/room_draw.rs` ⑫ 清屏段）；触碰到但属于别批的对象列在「不处理」表里。
> 状态：**本批关闭**（S1 契约经 partial→订正→pass；S2 经两轮 partial 后 pass；S3 经 partial→两轮收口后 pass；S4 读数见末节，含 emu 腿复用披露）。

## 证据（A 级，bank:addr / 字节偏移）

| # | 事实 | 指针 |
|---|---|---|
| 1 | 结构定义：`type/y/x/hi` 各 1 B，`unused` 3 B，`data07` 1 B（共 8 B） | `refs/m1disasm/SRC/constants_ram.asm:67-74`（`.struct PowerUp`） |
| 2 | 数组声明：2 槽、每槽 8 B、`$0748-$0757` | `refs/m1disasm/SRC/constants_ram.asm:1179-1180` |
| 3 | 槽步长：`ldx #_sizeof_PowerUps.0`（=8）作第二槽索引 | `refs/m1disasm/SRC/prg7_engine.asm:5512` |
| 4 | `ItemIndex` 只取 `#$00` 或 `#$08` | `refs/m1disasm/SRC/constants_ram.asm:559` |
| 5 | 空槽哨兵 `#\$FF`（`:5518 ldy / :5519 iny / :5520 beq`，文档首版写成 5517-5519 偏一行） | `refs/m1disasm/SRC/prg7_engine.asm:5518-5520` |
| 6 | 装载写 `type/y/x/hi` 四字节 | 同文件 `:9551-9568`（`SpawnPowerUp`） |
| 7 | 拾取清槽只清 `type←$FF` | 同文件 `:5652` |
| 8 | `data07` 的读**自注为无用**（`;this read is useless`） | 同文件 `:5560` |

## 字段契约

| 偏移 | 字段 | 语义 | 写点 | 读点 |
|---|---|---|---|---|
| `+0x0` | `type` | 物件类型字节；`$FF`=空槽。**低 4 位**=件类（`pu_*`，`:5541-5544 and #$0F`）；高 4 位只经 `CreateItemID` 参与 ID（`:5804-5811 asl asl`），**不参与装载位置**（位置来自 `MapPosX/MapPosY`，`:9578-9585`） | 写：`:9551`、`:5652`（清 `$FF`）、`:9419`（`PowerUp_RemoveIfOffScreen` 清 `$FF`） | 读：`:5518`、`:5541`、`:5573`、`:5622`、`:5628`、`:9529`、`:9534`（`cmp PowerUps.1.type`） |
| `+0x1` | `y` | 房间坐标 y（装载时 `(pos&$F0)|8`） | `:9559` | `:5523` |
| `+0x2` | `x` | 房间坐标 x（装载时 `((pos<<4)&$F0)|8`） | `:9565` | `:5525` |
| `+0x3` | `hi` | 名表号（0/1） | `:9568` | `:5527`、`:5620`、`:9414` |
| `+0x4..+0x6` | `unused` | ROM 无直接访问；`Startup 07:C01A`（`prg7_engine.asm:75-99`）把 `$0000-$07FF` 清 0 ⇒ 恒 0 | — | — |
| `+0x7` | `data07` | ROM 读一次但自注无用（值立刻被 `ObjDrawFrame` 覆盖） | — | `:5560` |

**同址多义提醒**：`PowerUps` 与 `PowerUpDraw`（`$0340`，Objects 槽 4）是两个对象；`PowerUpDraw` 的 `+0x0D/+0x0E`
是 y/x、`+0x0C` 是 hi、`+0x03` 是 animFrame —— 上一批（`weapon`）的教训就是照错对象取址。

## 本批消费者（S3 迁移目标）

> 下表「文件:行」除 tick 行外均为**迁移前**（`989b8a83`）行号，便于与提交 diff 对照；迁移后位置见「S3 实施」。

| 消费者 | 文件:行 | 现访问 | 迁移后 |
|---|---|---|---|
| `spawn_power_up` 装载 | `crates/legacy-core/src/pickup/spawn.rs:199-203` | 4×`write_ram(0x748+slot+{0,1,2,3})` + 2×`read_ram(PPUCTRL_ZP/SCROLL_DIR)` 算 hi | `room_sprite_tables.power_up_mut(i).{kind,y,x,hi}`（既有 API）；hi 仍读裸 `read_ram(PPUCTRL_ZP) ^ read_ram(SCROLL_DIR)`（S3 未接 typed，面 `ctrl_shadow()/scroll_dir()` 存在但本处未用） |
| `update_all_power_ups` 双槽扫描 | 同文件 `:213-219` | 4×`read_ram(0x748+slot+{0,1,2,3})` | typed 读 |
| 拾取清槽 | 同文件 `:284` | `write_ram(0x748+slot, $FF)` | typed 字段写 `*p.kind = 0xFF`（既有面为 `pub` 字段；若需要再补 `set_kind`） |
| **首版漏列** `frame/tick.rs:414-418` | `crates/legacy-core/src/frame/tick.rs` | `write_ram(0x0748/0x0750, 0xFF)`——**命名已更正为「Startup 空槽初值」**：S2/S3 复核均未能给出 ROM 直接依据（`$FF` 最可能来自 `DeleteOffscreenRoomSprites 07:EC9B → :9346-9349 → :9419`，在 `world/room_load.rs:318` LoadRoom 序里先于 `ScanForItems`）；现由 `frame/tick.rs::tests_startup_powerup_slots` 覆盖：该测把两槽 `hi` 置 1（≠nt）令 ⑫ 早退，从而端到端观测本臂；变异实测 `$FF`→`$00` → 1287/1 红；ROM 出处**待核**（注释自称「RAM 填充面细节随核」；最可能在 `world/room_load.rs:318` LoadRoom 序里先于 `ScanForItems`） | S3 已改 typed 写 + 新增回归测；ROM 出处待核（同上） |
| **首版漏列** `world/room_draw.rs:749-754`（测试 `:2293-2299`） | `crates/legacy-core/src/world/room_draw.rs` | ⑫ 段 `nt == hi ⇒ kind←$FF`（`:9419` 的移植） | typed 字段写 `*p.kind = 0xFF`（既有面为 `pub` 字段；若需要再补 `set_kind`） |
| 空槽探测 | 同文件 `:175-177` | `read_ram(0x748/0x750)` | typed |

## 不处理（列明原因，避免下一批误以为遗漏）

| 对象 | 归属 |
|---|---|
| `PowerUpDraw`（`$0340`，槽 4）的 `+0x01/+0x02/+0x03/+0x0C/+0x0D/+0x0E` | 已有 `Object` 句柄（`crates/legacy-core/src/world/object.rs`），本批顺带改 typed，不是新面 |
| `Health` 两字节 `$0106/$0107` | 已有 `SamusVitalsFace` typed（`crates/legacy-core/src/memmap/samus_vitals_face.rs`），`collect_energy_tank` 应改用 `set_health` |
| 房间 RAM 字节读（`0x6000 | page | idx`） | `world` 批（`Room` 面） |
| `$6877/$6879/$687A`（罐/导弹计数） | 已有 typed 访问器（`energy_tank_count/missile_count/max_missiles`） |

## S2 设计（声明层升真源）

**不新建面**（首版写错：`$0748-$0757` 已被既有 `crates/legacy-core/src/memmap/room_sprite_table_face.rs` 以 2×8 B `Owner` span 认领，`POWER_UPS_BASE`/`PU_*` 偏移/`PowerUpSlot{kind,y,x,hi,unused[3],data07}` 全在；再立一个同址 face 会撞 `tools/nes_map_check.py:419-437` 的重叠检查与 `make_ledger` 的「既有 Owner span 不得消失」）。

S2 改为**把既有面接入真源链**：

1. `Manager.room_sprites`（`RoomSpriteTablesFace` 的 PowerUps 段）为唯一真相，读写 `kind/y/x/hi/data07`——**不新增 `Manager::power_ups()` 包装**（S3 直接用 `room_sprites.power_up_mut(i)`）；
2. `crates/legacy-core/src/memmap/raw.rs` 的 `read_ram/write_ram` 在 `$0748-$0757` 分派到该句柄（与 SamusProjectileFace 同法）；
3. `snapshot_nes()` 投影该段；`TypedRestoreManifest::ram_addrs()` 增该段；
4. `pickup/powerup.rs` 的同名局部 `PowerUpSlot` 改为引用 memmap 类型（第三种同名类型禁止存在）。

守卫判据（首版三条经复核判定为单向/不足/不可构造，现重写）：

1. `every_typed_face_is_covered_by_restore_manifest` 是**手工 faces 列表**（`crates/legacy-core/src/frame/memory.rs:1461-1476`）——只加 `.chain()` 不加列表仍绿 ⇒ 判据改为「删 `.chain()` 与删列表项**各做一次**变异，均须红」；
2. `typed_manifest_exactly_covers_bypass_face_and_carves_out_storage`（`:1487`）会强制 `raw.rs` 分派——接入后须仍绿（这条比 1 更硬，首版没列）；
3. 槽语义用「预占槽 0 为非 `$FF` 值 → 装载只落槽 1」构造（首版「槽 0 仍 `$FF`」不可构造：`spawn.rs:175-181` 必先占槽 0），并断言 `+1/+2/+3` 偏移；`spawn.rs` 现有测试（`:366-406`）无槽 1 装载用例；
4. `unused` 二选一：投影写 0 与「含 `unused` 的 decode→encode 字节恒等」互斥 ⇒ 采用「decode/encode 原字节保真（含 `unused`），并引 `Startup 07:C01A` 清零证据说明常态为 0」；
5. 既有 `pickup/spawn.rs` 全部用例不改即绿（行为等价）。

## 盲区（必须记住）

- `data07` 在 ROM 是「读了但无用」：typed 面照抄字段以保字节等价，但**不得**给语义命名（保持 `data07`）。
- `unused` 3 B ROM 无直接访问，常态 0 来自 `Startup 07:C01A`；投影按原字节保真（不强行写 0）。
- `room_draw.rs` 的清屏函数注释「asm:9064-9180」实为 `9234-9351`（复核顺手记，未改）。
- 环境断言：`UpdateAllPowerUps` 进入即 `PageIndex←$40`，`SpritePagePos` 比较依赖该端口；本批不动，但迁移时不得改变调用序。

## S3 实施（消费者迁移，2026-12-15）

已迁到 `Manager.room_sprites`（`RoomSpriteTablesFace::PowerUps` 段，`power_up(0|1)` / `power_up_mut(0|1)`）：

| 消费者 | 迁移前 | 迁移后 |
|---|---|---|
| `SpawnPowerUp ; 07:EDFE`（槽分配 + 四字节写入） | `read_ram/write_ram $0748+0/8` | `power_up(kind)` 判空 → `power_up_mut(idx)` 写 `kind/y/x/hi` |
| `UpdateAllPowerUps ; 07:DB37`（双槽显示/触碰） | `read_ram $0748+slot(+1..+3)` | `power_up(idx)` 读四字段 |
| 拾取清槽（`:5646-5658` 段） | `write_ram $0748+slot ← $FF` | `power_up_mut(idx).kind = $FF` |
| `Startup` 空槽初值（`crates/legacy-core/src/frame/tick.rs` 0 臂） | `write_ram $0748/$0750 ← $FF` | `power_up_mut(0..2).kind = $FF` |
| `GotoDeleteOffscreenRoomSprites` ⑫（`crates/legacy-core/src/world/room_draw.rs`） | `read/write_ram $0748+xo(+3)` | `power_up_mut(idx)` 读 `hi` / 写 `kind` |

未迁移（列明）：`$0748` 的测试断言仍用裸地址（测试面按门禁口径不计入消费者）；`unused[3]` 仍无访问点（S1 结论不变）。

## S4 等价验证（2026-12-15）

| 判据 | 实测 |
|---|---|
| `cargo test -p legacy-core --lib` | 1287 passed（S3 提交时读数；复核收口后为 1288） |
| `cargo test --workspace` | 1491 passed（S3 提交时读数；复核收口后为 1492） |
| `python3 gates/cli.py check` | PASS=25 FAIL=0 SKIP=3 TOLERATED=1 |
| L4 `case-shootprobe-probe` | 4/4 一致、失配 0 |
| L4 `case-mechanism-door-transition` | 6/6 一致、失配 0 |
| L4 `case-leftwalk-probe` | 6/6 一致、失配 0 |

**L4 口径披露（必须如实读）**：以上三条的 emu 腿**全部失败并回落复用** 2026-12-02 的 Mesen 截图（`[!] 模拟器运行失败——回落复用已有 shots/（锚校验通过：三 sha 与当前一致）`；`shots/*.l4prov.json` 的 `git_head=4432b7d5`）。根因：`tools/scenario_run.py` 在 `--emu != mesen` 时 raise（Mesen2 已退役 #322），`tools/l4_diff_run.py` 调它时不传 `--emu`，`--fresh-emu` 也绕不开回落分支。故本节证明的是「只改访问方式的这批改动未破坏与冻结 emu 参考的一致性」，**不是双侧新采**。接 FCEUX 腿 / 把腿失败记 `blocked` 已登记为独立工卡（`docs/design/ram-layer-retirement-plan.md` 判据工具边界）。

`TOLERATED=1` 是真红：`trace-diff` 账内容忍 `l3-samus-move3-oracle-determinism`（`analysis/traces/samus-move3.frames.jsonl` 0 字节，自 2026-10-26），本批未触碰该基线。
