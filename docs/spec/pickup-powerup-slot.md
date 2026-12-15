# 规格：拾取面 PowerUps 槽（`$0748-$0757`）与 S2/S3 边界

> 范围：RAM 层退役第 2 批（`pickup`）。本批只处理 **PowerUps 面**（2 槽 × 8 B）与它在本域的两个消费者
> （装载 `SpawnPowerUp`、帧径 `UpdateAllPowerUps`）；触碰到但属于别批的对象列在「不处理」表里。
> 状态：S1 盘点与字段契约（待独立复核）。

## 证据（A 级，bank:addr / 字节偏移）

| # | 事实 | 指针 |
|---|---|---|
| 1 | 结构定义：`type/y/x/hi` 各 1 B，`unused` 3 B，`data07` 1 B（共 8 B） | `refs/m1disasm/SRC/constants_ram.asm:67-74`（`.struct PowerUp`） |
| 2 | 数组声明：2 槽、每槽 8 B、`$0748-$0757` | `refs/m1disasm/SRC/constants_ram.asm:1179-1180` |
| 3 | 槽步长：`ldx #_sizeof_PowerUps.0`（=8）作第二槽索引 | `refs/m1disasm/SRC/prg7_engine.asm:5512` |
| 4 | `ItemIndex` 只取 `#$00` 或 `#$08` | `refs/m1disasm/SRC/constants_ram.asm:559` |
| 5 | 空槽哨兵 `#\$FF`（`ldy type / iny / beq RTS`） | `refs/m1disasm/SRC/prg7_engine.asm:5517-5519` |
| 6 | 装载写 `type/y/x/hi` 四字节 | 同文件 `:9551-9568`（`SpawnPowerUp`） |
| 7 | 拾取清槽只清 `type←$FF` | 同文件 `:5652` |
| 8 | `data07` 的读**自注为无用**（`;this read is useless`） | 同文件 `:5560` |

## 字段契约

| 偏移 | 字段 | 语义 | 写点 | 读点 |
|---|---|---|---|---|
| `+0x0` | `type` | 物件类型字节；`$FF`=空槽。低 4 位=件类（`pu_*`），高 4 位参与装载位置 | `:9551`、`:5652`（清 `$FF`） | `:5518`、`:5541`、`:5573`、`:5622`、`:5628`、`:9419`、`:9529` |
| `+0x1` | `y` | 房间坐标 y（装载时 `(pos&$F0)|8`） | `:9559` | `:5523` |
| `+0x2` | `x` | 房间坐标 x（装载时 `((pos<<4)&$F0)|8`） | `:9565` | `:5525` |
| `+0x3` | `hi` | 名表号（0/1） | `:9568` | `:5527`、`:5620`、`:9414` |
| `+0x4..+0x6` | `unused` | ROM 全程无读写 | — | — |
| `+0x7` | `data07` | ROM 读一次但自注无用（值立刻被 `ObjDrawFrame` 覆盖） | — | `:5560` |

**同址多义提醒**：`PowerUps` 与 `PowerUpDraw`（`$0340`，Objects 槽 4）是两个对象；`PowerUpDraw` 的 `+0x0D/+0x0E`
是 y/x、`+0x0C` 是 hi、`+0x03` 是 animFrame —— 上一批（`weapon`）的教训就是照错对象取址。

## 本批消费者（S3 迁移目标）

| 消费者 | 文件:行 | 现访问 | 迁移后 |
|---|---|---|---|
| `spawn_power_up` 装载 | `crates/game-core/src/pickup/spawn.rs:199-203` | 4×`write_ram(0x748+slot+{0,1,2,3})` + 2×`read_ram(PPUCTRL_ZP/SCROLL_DIR)` 算 hi | `mem.power_ups().slot(slot)` typed 写；hi 仍用 typed `ctrl_shadow()/scroll_dir()` |
| `update_all_power_ups` 双槽扫描 | 同文件 `:213-219` | 4×`read_ram(0x748+slot+{0,1,2,3})` | typed 读 |
| 拾取清槽 | 同文件 `:284` | `write_ram(0x748+slot, $FF)` | typed `set_type($FF)` |
| 空槽探测 | 同文件 `:175-177` | `read_ram(0x748/0x750)` | typed |

## 不处理（列明原因，避免下一批误以为遗漏）

| 对象 | 归属 |
|---|---|
| `PowerUpDraw`（`$0340`，槽 4）的 `+0x01/+0x02/+0x03/+0x0C/+0x0D/+0x0E` | 已有 `Object` 句柄（`crates/game-core/src/world/object.rs`），本批顺带改 typed，不是新面 |
| `Health` 两字节 `$0106/$0107` | 已有 `SamusVitalsFace` typed（`crates/game-core/src/memmap/samus_vitals_face.rs`），`collect_energy_tank` 应改用 `set_health` |
| 房间 RAM 字节读（`0x6000 | page | idx`） | `world` 批（`Room` 面） |
| `$6877/$6879/$687A`（罐/导弹计数） | 已有 typed 访问器（`energy_tank_count/missile_count/max_missiles`） |

## S2 设计（声明层升真源）

新增 `crates/game-core/src/memmap/power_ups_face.rs`：`PowerUpsFace { slots: [PowerUpSlot; 2] }`，
`PowerUpSlot { type_, y, x, hi, data07 }`（`unused` 3 B 以常量 `UNUSED_LEN` 记账，投影写 0），
`SPANS = [(Span::new(0x0748, 16), SpanKey::Owner)]`，实现 `NesMapped`（`decode/encode` + 逐字节 `get/set` 镜像），
在 `crates/game-core/src/memmap/raw.rs` 分派表接入，`snapshot_nes()` 投影，`TypedRestoreManifest::ram_addrs()` 增加该面，
`Manager::power_ups()` 返回 typed 句柄。

守卫判据：

1. `every_typed_face_is_covered_by_restore_manifest` 覆盖新面（删 `.chain()` 即红）；
2. 面投影往返：`decode→encode` 字节恒等（含 `unused` 与 `data07`）；
3. 空槽 `$FF` 语义：装载到槽 1 后槽 0 仍 `$FF`；
4. 既有 `pickup/spawn.rs` 全部用例不改即绿（行为等价）。

## 盲区（必须记住）

- `data07` 在 ROM 是「读了但无用」：typed 面照抄字段以保字节等价，但**不得**给语义命名（保持 `data07`）。
- `unused` 3 B ROM 不写；投影必须写 0（保字节镜像），未来若原版有隐藏写点，需重新取证再改。
- 环境断言：`UpdateAllPowerUps` 进入即 `PageIndex←$40`，`SpritePagePos` 比较依赖该端口；本批不动，但迁移时不得改变调用序。
