# samus 批（第 5 批）S1 — Samus 域 RAM 面字段契约与访问器面

状态：**S1 契约已过独立复核（pass）→ S2 已实施**（实现提交 `bec65697`、arch-coupling 账本重生成 `b2464988`；读数与偏差见 §7.4）。本文只裁「字段 / 访问器 / 迁移与验收」，不改行为。
范围裁定见 `docs/design/ram-layer-retirement-plan.md` 第 5 批行；结构沿用 `docs/spec/sound-ram-face.md`（第 4 批）。

## 0. 口径修正（先读这条）

lead 下发的盘点描述有三处与本轮实测不符，本文按实测值落笔，并在 §7.1 登记：

| 项 | 下发描述 | 本轮实测（A 级） |
|---|---|---|
| 生产面切分 | handler.rs「行 1-370 共 69」 | handler.rs 首个 `#[cfg(test)]\nmod ` 在 **:675**；`:371` 的 `#[cfg(test)]` 是测试专用 helper `fn walk_sound_delay`（用 `mem.ram()[...]`，**不计**裸调用）。raw_surface 计数的 69 处分布在 **:84-:668**，不是 1-370 |
| 生产面切分 | physics.rs「行 1-154 共 6」 | physics.rs 首个 `#[cfg(test)]\nmod ` 在 **:155**；6 处含 **1 处注释误计**（`:148`），真实 5 处 |
| raw_surface 基线 | 837 → 762 | `data/status/raw_surface.json` 现值 **835**（sound 批 S2 已落地：846→835）；目标 **760**（见 §6.1） |
| 20 源行清单 | 69 处 = 20 行 | 清单漏 `:279`（读 SAMUS_DIR），且完全漏掉 **:379-:668 的 46 处**（射弹对象面 + 装备/加速度/位置）；实际 69 处 = 行 84-367 的 23 处 + 379-668 的 46 处 |

测试面（首个 `#[cfg(test)]\nmod ` 之后）**不在本批范围**：samus 目录 `read_ram(|write_ram(` 出现 **909 处**（对应 **903 行**，计划表的 903 是行数口径）= 生产 75 + 测试 834（handler 358 / physics 432 / state 35 / death 5 / health_change 4）。若再计入 `read_wram(`/`write_wram(` 与 `.ram()[]`/`.wram()[]` 直接索引，则为 **981 处**（生产 77 + 测试 904）；本批只迁前者生产面 **75 处**。

## 1. 范围与口径

- **本批收口对象**：`crates/legacy-core/src/samus/handler.rs` 与 `samus/physics.rs` 的**生产面** `read_ram(`/`write_ram(` 裸调用，共 **75 处**（69 + 6），逐点改为 typed 访问器。
- **生产面定义**：`tools/raw_surface.py` 的切分规则 —— 取文件里第一个 `#[cfg(test)]\nmod ` 行，之前为生产面；**不是**取第一个 `#[cfg(test)]` 属性（handler.rs `:371` 是 `#[cfg(test)]` helper，`:377` 起仍是生产代码）。
- **非目标（明确不迁）**：

| 项 | 理由 |
|---|---|
| 测试面裸调用（handler 358 / physics 432 / state 35 / death 5 / health_change 4，合计 **834 处**，ram-only 口径） | 本批只退生产面；测试面随各模块 S3/S4 单独工卡 |
| 同上，wram-inclusive 口径（加 `read_wram/write_wram` 与 `.ram()[]`/`.wram()[]`）为 **904 处** = 834 ram + 65 wram + 5 直接索引（逐文件：handler 368 / physics 486 / state 35 / death 5 / health_change 5） | 两个口径都列出，避免与上表 899/974 混用 |
| `samus/state.rs`、`samus/death.rs`、`samus/health_change.rs`、`samus/control.rs`、`samus/integrators.rs`、`samus/mod.rs` 生产面 | 实测生产裸调用 **0 处**（state.rs 35 处全在测试面；`Samus::get/set` 走 `self.mem.ram()[...]` 直接索引，不经 `read_ram`） |
| `SamusGear` `$6878`（handler.rs:622 读） | 装备位属 WRAM 装备面，不在 Samus 结构体 23 字节内；已有 `samus_gear()` 可直接复用，见 §4.1 |
| `JOY1_STATUS`/`JOY1_RETRIG` 的 joypad 写入面 | 手柄读入/NMI 面，非本批 |
| `physics.rs:148` 注释行里的 `read_ram(ON_FROZEN_ENEMY)` | **phantom**（注释被 raw_surface 正则命中）：S2 删/改写该注释，见 §6.1 |

## 2. 面与字段表（asm 锚，A 级）

约定：`CR` = `refs/m1disasm/SRC/constants_ram.asm` 行号；`SE` = `refs/m1disasm/SRC/prg7_engine.asm` 行号（label 后附 `07:XXXX` bank:addr）。

### 2.1 输入 / 朝向面

| 地址 | asm 符号 | CR 行 | 语义（asm 注释，A 级） | prg7 读点 | prg7 写点 |
|---|---|---|---|---|---|
| `$0014` | `Joy1Status` | :489 | 「all buttons currently being pressed」（位图 bit7=A … bit0=Right，CR:485） | SE 2887 `lda Joy1Status`（samL02 上指跳）、SE 2894 `bit Joy1Status`（A 键）、SE 2949 `lda Joy1Status`（RIGHT\|LEFT）、SE 3039 `lda Joy1Status`（SetAnim）、SE 3393 `lda Joy1Status`（midair 转向）、SE 3809 `lda Joy1Status`（开火） | joypad 读入（非本批） |
| `$0016` | `Joy1Retrig` | :491 | 「buttons that need to retrigger after being held down」 | SE 2944 `ora Joy1Retrig`（开火判定） | joypad 读入（非本批） |
| `$004D` | `SamusDir` | :562 | 「0 = Right, 1 = Left」 | SE 2841 `ldx SamusDir`（SetSamusRun 取加速度表）、SE 2859 `ldx SamusDir`、SE 2957 `cmp SamusDir`（转身判定）、SE 3861/3929 `ldx SamusDir`（弹朝向） | SE 2763 `sta SamusDir`（SamusStand）、SE 2960 `sta SamusDir`（SamusRun 转身）、SE 3409 `stx SamusDir`（midair 转向） |

### 2.2 状态旗面

| 地址 | asm 符号 | CR 行 | 语义（asm 注释，A 级） | prg7 读点 | prg7 写点 |
|---|---|---|---|---|---|
| `$0053` | `WalkSoundDelay` | :568 | **无 asm 注释**（`WalkSoundDelay db ;$53`）——语义由代码推（B 级，见 §7.2） | SE 2925 `dec WalkSoundDelay`（倒计时归零 → `jsr SFX_SamusWalk`） | SE 2826 `sta WalkSoundDelay`（SetSamusRun 初值 `#$09`）、SE 2929 `sta WalkSoundDelay`（归零重载 `#$09`） |
| `$0055` | `IsSamus` | :570 | 「1=Samus object being accessed, 0=not Samus」 | — | SE 2711 `stx IsSamus`（UpdateSamus 进 handler 前置 1）、SE 2714 `dec IsSamus`（返回后置 0） |
| `$0064` | `SamusInLava` | :596 | 「#$01=Samus in lava, #$00=She is not」 | SE 2905 `lda SamusInLava`（samL05 熔岩跳闸）、SE 3493 `lda SamusInLava` | SE 7171 `sty SamusInLava`（IsSamusInLava 写 1/0） |
| `$007D` | `OnFrozenEnemy` | :647 | 「#$01=Samus standing on frozen enemy, #$00=she is not」 | SE 7400 `lda OnFrozenEnemy`（VertAccelerate 双旗门）、SE 7604 `lda OnFrozenEnemy` | SE 5122 `sta OnFrozenEnemy`（SolidEntities 先清 0）、SE 5143 `inc OnFrozenEnemy`（站上冻结敌时置 1） |
| `$0307` | `SamusOnElevator`（=`Samus.data07`，CR:883） | :225 / :883 | 「0=Samus not on elevator, 1=on」 | SE 2919 `lda SamusOnElevator`（samL07 地面径）、SE 7398 `lda SamusOnElevator`（VertAccelerate）、SE 3699 `ora SamusOnElevator` | SE 5121 `sta SamusOnElevator`（SolidEntities 清 0）、SE 5163 `inc SamusOnElevator`（站上电梯置 1） |

### 2.3 位置 / 速度 / 加速度面（Samus 结构体 `$0300-$0316`）

`.struct Object` 定义 **CR:217-240**（**16 B**，`$0300-$030F`；`$0310-$0316` 是紧随其后的独立 `.enum`，CR:893-903）；`.enum $0300`（Objects 16 槽 `$0300-$03FF` + `Samus instanceof Object` 别名）**CR:864-879**；`.enum $0310`（SamusSubPixel…SamusHorzSpeedMax `$0310-$0316`）**CR:893-903**。Rust 侧 `samus/state.rs` 的 `SamusState::TYPED_ADDRS` 覆盖 23 个 typed 字节（`$0300-$0316`），SPANS 23 条 Owner。

| 地址 | asm 字段 | CR 行 | 语义 | prg7 锚点 | Rust 现成 typed 面 |
|---|---|---|---|---|---|
| `$0302` | `Samus.radiusX` | :220 | 半径 X（**垂直检也读它**，asm quirk） | SE 8162 `lda Objects.0.radiusX,x`（ObjectCheckMoveVertical 用 radiusX 做垂直检） | `Samus::radius_x()` `state.rs:477` |
| `$0308` | `Samus.speedY` | :226 | 垂直速度（i8） | SE 2863 `bit Samus.speedY`（空中径判上/下） | `Samus::speed_y()` `state.rs:519` / `set_speed_y` :522 |
| `$0309` | `Samus.speedX` | :227 | 水平速度整数（i8） | — | `Samus::speed_x()` `state.rs:525` / `set_speed_x` :528 |
| `$030C` | `Samus.hi` | :236 | x 第 9 位 / 名表位 | SE 3996 `jsr StoreObjectPositionToTemp`（PlaceBulletAtArmCannon 取 Samus.y/hi） | `Samus::hi()` `state.rs:561` / `set_hi` :564 |
| `$030D` | `Samus.y` | :237 | Samus y 位置 | 同上 SE 3996 | `Samus::y()` `state.rs:567` / `set_y` :570 |
| `$0313` | `SamusSpeedSubPixelX` | :898 | 水平速度小数（u8） | — | `Samus::speed_sub_pixel_x()` `state.rs:675` / `set_` :678 |
| `$0314` | `SamusAccelY` | :899 | 垂直加速度（i8） | SE 7380 `lda SamusAccelY`（VertAccelerate 空中早退）；SE 3446 `lda #$FC/sta Samus.speedY`、SE 3465 `sty SamusAccelY`（SetSamusJump 按装备取 $12/$18）；SE 7404 `lda #$1A/sta SamusAccelY`（落体重力） | `Samus::accel_y()` `state.rs:682` / `set_accel_y` :685 |
| `$0307` | `SamusOnElevator` | :883 | 见 §2.2 | SE 2919/7398 | `Samus::on_elevator()` `state.rs:511` |

### 2.4 射弹对象面（Objects 槽 `$03D0/$03E0/$03F0`）

`.enum $0300` 里 `SamusProjectiles instanceof Object 3 startfrom 0`（CR:877-878）→ 三个 16 B 槽，基址 `0x0300 + slot`，`slot ∈ {0xD0, 0xE0, 0xF0}`（即 Objects 槽 13/14/15）。偏移即 `.struct Object` 字段序（CR:218-239）：`+0 status`、`+1 radiusY`、`+2 radiusX`、`+4 animDelay`、`+5 animResetIndex`、`+6 animIndex`、`+8 speedY`、`+9 speedX`、`+0x0B onScreen`、`+0x0C hi`、`+0x0D y`、`+0x0E x`、`+0x0F data0F`。

| 地址式 | 用途 | prg7 锚点 | Rust 现成 typed 面 |
|---|---|---|---|
| `0x0300 + s`（status） | 搜空槽 / `status += 1` / 判 `== 1` | SE 3851 `jsr SearchOpenSamusProjectileslot`、SE 3870 `lda Objects.0.status,y/asl/ora SamusDir/and #$03`、SE 3879 `jsr PlaceBulletAtArmCannon` | `Object::status/set_status` `world/object.rs:66/:70` |
| `+1/+2`（radiusY/X） | `InitBullet` 半径 | SE 3856 `jsr InitBullet` | `Object::set_radius_y` :86 / `set_radius_x` :94 |
| `+4/+5/+6`（anim*） | 弹形态/动画延迟 | SE 3856 `jsr InitBullet` | `Object::set_anim_delay` :167 / `set_anim_reset_index` :177 / `set_anim_index` :187 |
| `+8/+9`（speedY/X） | 弹速（前射 speedX=±4/0；上射 speedY=$FC） | SE 3862 `lda BulletSpeedXTable,x/sta Objects.0.speedX,y`、SE 3865 `sta Objects.0.speedY,y` | `Object::set_speed_y` :111 / `set_speed_x` :120 |
| `+0x0B`（onScreen） | 置 1 | SE 3867 `sta Objects.0.onScreen,y` | `Object::set_on_screen` :78 |
| `+0x0C/+0x0D/+0x0E`（hi/y/x） | 弹出生点 | SE 3996 `jsr StoreObjectPositionToTemp` + SE 3999 `jsr ApplySpeedToPosition` | `Object::set_hi` :204 / `set_y` :128 / `set_x` :132 |
| `+0x0F`（data0F = dieDelay） | `SamusProjectileDieDelay` = $0C | SE 3859 `lda #$0C/sta SamusProjectileDieDelay,y` | `Object::set_die_delay` :147 |

## 3. 生产面盘点（A 级，本次实测）

口径：`python3 tools/raw_surface.py --list` + `data/status/raw_surface.json` + 复刻扫描正则 `\b(?:read|write)_(?:ram|wram)\s*\(` 逐行枚举。

### 3.1 总量与逐文件

| 文件 | 生产裸调用 | 首个 `#[cfg(test)]\nmod ` | 生产面行域 | 全量 grep 处（含测试面） |
|---|---|---|---|---|
| `samus/handler.rs` | **69** | :675 | 1-674（实际裸调用 :84-:668） | 427（生产 69 + 测试 358） |
| `samus/physics.rs` | **6**（含 1 注释 phantom） | :155 | 1-154 | 438（生产 6 + 测试 432） |
| `samus/state.rs` | 0 | :761 | — | 35（全测试面；宽口径另含 1 处 `.ram()[]` 生产点，见 §5） |
| `samus/death.rs` | 0 | :56 | — | 5（全测试面） |
| `samus/health_change.rs` | 0 | :79 | — | 4（全测试面） |
| `samus/control.rs` / `integrators.rs` / `mod.rs` / `tests.rs` | 0 | — | — | 0 |
| **合计（本批生产面）** | **75** | | | 全量 **909 处 / 903 行**（生产 75 + 测试 834） |

`data/status/raw_surface.json` 现值：total **835**，`samus/handler.rs=69`、`samus/physics.rs=6`。门禁 `check` 现值 PASS=25 / FAIL=0 / SKIP=3 / TOLERATED=1；arch-coupling samus 域现值 **513 点**（sym 269 / lit 220 / direct 24）/ 333 指纹，账本 `data/status/arch_coupling_allowlist.json` samus 415 条（lit 135 / sym 258 / direct 22）。

### 3.2 69 处逐点清单（按子域归并，行号为实测）

**A. 位置 / 速度 / 加速度（Samus 结构体，14 处）**
- `handler.rs:188/:213` `write(SAMUS_SPEED_X_I, 0)`、`:189/:214` `write(SAMUS_SPEED_X_F, 0)`（StopHorzMovement 两处）→ `Samus::set_speed_x(0)` / `set_speed_sub_pixel_x(0)`
- `handler.rs:232` `read(SAMUS_SPEED_Y_I)` → `Samus::speed_y()`
- `handler.rs:514` `read(SAMUS_Y)`、`:516` `read(SAMUS_HI)` → `Samus::y()` / `hi()`
- `handler.rs:574` `read(SAMUS_Y)`、`:576` `read(SAMUS_HI)` → `Samus::y()` / `hi()`
- `handler.rs:616` `write(SAMUS_SPEED_Y_I, 0xFC)` → `Samus::set_speed_y(0xFC)`
- `handler.rs:623` `write(SAMUS_ACCEL_Y, …)` → `Samus::set_accel_y(…)`
- `physics.rs:53` `read(SAMUS_RADIUS_X)` → `Samus::radius_x()`
- `physics.rs:131` `read(SAMUS_ACCEL_Y)` → `Samus::accel_y()`
- `physics.rs:152` `write(SAMUS_ACCEL_Y, 0x1A)` → `Samus::set_accel_y(0x1A)`

**B. 朝向 / 输入（15 处）**
- `handler.rs:154/:245/:248/:306/:311/:379/:465` `read(JOY1_STATUS)` → **新增 `joy1_status()`**
- `handler.rs:303` `read(JOY1_RETRIG)` → 复用 `joy1_retrig()`（`frame/memory.rs:1445`，已存在、当前未在此处使用）
- `handler.rs:279` `read(SAMUS_DIR)` → 复用 `samus_dir()`（`frame/memory.rs:789`）
- `handler.rs:320` `read(SAMUS_DIR)`、`:321` `write(SAMUS_DIR, x)` → 读复用 `samus_dir()`，写 **新增 `set_samus_dir()`**
- `handler.rs:505/:570/:668` `read(SAMUS_DIR)` → 复用 `samus_dir()`
- `handler.rs:166` `write(SAMUS_DIR, x)` → **新增 `set_samus_dir()`**

**C. 状态旗（8 处：7 真实调用 + 1 注释 phantom）**
- `handler.rs:84` `write(IS_SAMUS, 1)`、`:86` `write(IS_SAMUS, 0)` → **新增 `set_is_samus(bool)`（setter-only，无生产读点）**
- `handler.rs:259` `read(SAMUS_IN_LAVA)` → **新增 `in_lava()`**
- `handler.rs:278` `read(SAMUS_ON_ELEVATOR)`、`physics.rs:142` `read(SAMUS_ON_ELEVATOR)` → 复用 `Samus::on_elevator()`（`state.rs:511`）
- `physics.rs:143` `read(ON_FROZEN_ENEMY)` → **新增 `on_frozen_enemy()`**
- `handler.rs:622` `read(SAMUS_GEAR)` → 复用 `samus_gear()`（`frame/memory.rs:1434`，已存在）
- `physics.rs:148` 注释 phantom（原 `read_ram(ON_FROZEN_ENEMY)` 注释行）→ 迁移时一并改写为访问器调用形式，不单独计入门禁点

**D. 声音延时（4 处）**
- `handler.rs:353` `read(addr)`、`:355` `write(addr, 0x09)`、`:360` `write(addr, wd-1)`、`:367` `write(addr, v)`（`addr = WALK_SOUND_DELAY = 0x0053`，私有常量在 `:338`）→ **新增 `walk_sound_delay()` / `set_walk_sound_delay(v)`**；`:365 fn set_walk_sound_delay` free fn 收敛为访问器调用（或删，测试 helper `:372` 一并收口）

**E. 射弹对象面（34 处，handler.rs :479-:581）**
- `:479/:540` 搜槽 `read(0x0300 + s)` → `mem.object(slot).status()`
- `:487/:547` `write(base, read(base)+1)` → `obj.set_status(obj.status().wrapping_add(1))`
- `:488/:548` `write(base+1, 2)` → `set_radius_y(2)`；`:489/:549` `write(base+2, 2)` → `set_radius_x(2)`
- `:490/:550` `write(base+5, 0x1B)` → `set_anim_reset_index(0x1B)`；`:491/:551` `write(base+6, 0x1B)` → `set_anim_index(0x1B)`；`:492/:552` `write(base+4, 0)` → `set_anim_delay(0)`
- `:502/:559` `write(base+0x0F, 0x0C)` → `set_die_delay(0x0C)`
- `:506` `write(base+9, ±4)` → `set_speed_x(4 / -4)`；`:507` `write(base+8, 0)` → `set_speed_y(0)`
- `:561` `write(base+8, 0xFC)` → `set_speed_y(0xFC)`；`:562` `write(base+9, 0)` → `set_speed_x(0)`
- `:508/:563` `write(base+0x0B, 1)` → `set_on_screen(1)`
- `:517/:571` `read(base)` → `obj.status()`；`:525/:581` `read(base) == 1` → `obj.status() == 1`
- `:520/:577` `write(base+0x0D, …)` → `set_y(…)`；`:521/:578` `write(base+0x0E, …)` → `set_x(…)`；`:522/:579` `write(base+0x0C, …)` → `set_hi(…)`

### 3.3 已有 typed 面（可直接替换，零新增访问器）

| 现成访问器 | 位置 | 本批消费点 |
|---|---|---|
| `Samus::radius_x()` | `samus/state.rs:477` | physics:53 |
| `Samus::speed_y()` / `set_speed_y()` | `state.rs:519/:522` | handler:232/:616 |
| `Samus::speed_x()` / `set_speed_x()` | `state.rs:525/:528` | handler:188/:213 |
| `Samus::speed_sub_pixel_x()` / `set_()` | `state.rs:675/:678` | handler:189/:214 |
| `Samus::accel_y()` / `set_accel_y()` | `state.rs:682/:685` | handler:623、physics:131/:152 |
| `Samus::on_elevator()` | `state.rs:511` | handler:278、physics:142 |
| `Samus::y()` / `hi()` | `state.rs:567/:561` | handler:514/:516/:574/:576 |
| `Manager::samus_dir()` | `frame/memory.rs:789` | handler:279/:320/:505/:570/:668 |
| `Manager::joy1_retrig()` | `frame/memory.rs:1445` | handler:303 |
| `Manager::samus_gear()` | `frame/memory.rs:1434` | handler:622 |
| `Manager::object(slot)` → `Object::*` | `world/object.rs:54` | handler:479-:581 全部 34 处 |

## 4. 访问器契约

放置位置：**`crates/legacy-core/src/frame/memory.rs` 的 `impl Manager`**。理由（门禁事实，非偏好）：`tools/raw_surface.py` 豁免 `frame/memory.rs`、`memmap/raw.rs`、`memmap/storage.rs`、`memmap/observe/frame_face.rs`、`state.rs`、`world/object.rs` 等；`gates/cli.py` 的 `ARCH_COUPLING_DIRS`（`:2086-2089`）含 `samus`/`world`、**不含 `frame`/`memmap`**。放 `samus/` 或 `world/` 只会把点搬到另一个棘轮下。

**地址常量**：`IS_SAMUS`/`JOY1_STATUS`/`SAMUS_DIR`/`SAMUS_IN_LAVA`/`ON_FROZEN_ENEMY`/`SAMUS_ON_ELEVATOR`/`SAMUS_RADIUS_X`/`SAMUS_ACCEL_Y`/`SAMUS_Y`/`SAMUS_HI` 等**已在 `ram_map.rs` 具名**（:252/:86/:266/:192/:289/:286/:294/:373/:318/:297），直接引用；`WALK_SOUND_DELAY ($0053)` **无** ram_map 常量，须在 `frame/memory.rs` 内定义局部常量（**不得**往 `ram_map.rs` 中部插行，见 §7.3）。

### 4.1 需新增访问器（S2 最小集）

| 访问器 | 地址 | 方向 | asm 锚 | 生产消费点 |
|---|---|---|---|---|
| `set_is_samus(bool)`（setter-only，**getter 延后**） | `$0055` | W | CR:570 / SE 2711、2714 | handler.rs:84、:86（全仓无 `$0055` 生产读点，加 getter 即死 API） |
| `joy1_status() -> u8` | `$0014` | R | CR:489 / SE 2887、2894、2949、3039、3393、3809 | handler.rs:154、:245、:248、:306、:311、:379、:465 |
| `set_samus_dir(v: u8)` | `$004D` | W | CR:562 / SE 2763、2960、3409 | handler.rs:166、:321 |
| `in_lava() -> u8` | `$0064` | R | CR:596 / SE 2905、3493 | handler.rs:259 |
| `on_frozen_enemy() -> u8` | `$007D` | R | CR:647 / SE 7400、7604 | physics.rs:143 |
| `walk_sound_delay() -> u8` / `set_walk_sound_delay(v)` | `$0053` | R/W | CR:568 / SE 2925、2929 | handler.rs:353、:355、:360、:367（`:365` free fn、`:372` 测试 helper 一并收口） |

`samus_dir()`/`joy1_retrig()`/`samus_gear()`/`samus()`/`object()` 均已存在，**不重复新增**。

### 4.2 射弹对象面

34 处全部改走 `mem.object(slot >> 4)`（`slot ∈ {0xD0,0xE0,0xF0}` → 槽号 13/14/15），**零新增访问器**。`Object` 的 `set_speed_y(0xFC)` 需按 i8 传参（`0xFC as u8 as i8`），`set_status` 收 u8。

## 5. 迁移路线（子域切分）

五个子域**全部可一次迁完**，本批不需要拆后续批：

| 子域 | 点数 | 依赖 | 风险 |
|---|---|---|---|
| A 位置/速度/加速度 | 14 | 全部现成 `Samus` 方法 | 低（i8/u8 类型对齐） |
| B 朝向/输入 | 15 | 现成 `samus_dir()`/`joy1_retrig()` + 新增 `joy1_status()`/`set_samus_dir()` | 低 |
| C 状态旗 | 8（7 真实 + 1 注释 phantom） | 现成 `on_elevator()`/`samus_gear()` + 新增 `set_is_samus`/`in_lava`/`on_frozen_enemy` | 低 |
| D 声音延时 | 4 | 新增 `walk_sound_delay`/`set_walk_sound_delay` | 中（free fn + 私有常量 + 测试 helper 三处收口） |
| E 射弹对象面 | 34 | 全部现成 `mem.object()` | 中（base 偏移→`Object` 字段映射需单测逐字节对齐） |

**必须留到后续批**：测试面 834 处（handler 358 / physics 432 / state 35 / death 5 / health_change 4）；`samus/state.rs` 的 `Samus::get/set` 直接索引面（不经 `read_ram`，但属 `samus` 域 arch-coupling `direct` 24 点）；`physics.rs:148` 注释 phantom 的删除（本批顺手做，不单列工卡）。

## 6. 验收判据

### 6.1 棘轮

- `python3 tools/raw_surface.py --write`：total **835 → 760**（handler 69→0、physics 6→0）。若保留 `physics.rs:148` 注释则为 **761**（注释被正则命中）——**必须删/改写该注释**才能到 760，并在 commit 说明。
- `gates/cli.py arch-coupling`：samus 域 **513 → 487**（移除 26 个被计数点：handler lit 2 + sym 22、physics sym 2；`read_ram(addr)`/`read_ram(base)`/本地常量写法本就不在 arch-coupling 计数内，`health_change.rs` direct 2 与 `state.rs` direct 1 非本批）。
- `cargo test -p legacy-core --lib` 全绿；`python3 gates/cli.py check` = PASS=25 / FAIL=0 / SKIP=3 / TOLERATED=1；`trace` 不回退（26 条，1 失败记账容忍）；L4 smoke 三案读数不劣于迁移前。
- `handler.rs:84` 是 `tools/nes_map_check.py` `PIECES`（`:161` 起；该条目在 `:173`）在**genesis 建账时**硬编码的行号指针（日常 `--write` 走 `_inherited_refs` 继承旧账本，当前 `data/status/nes_map.json` 已不含该指针，check 不评估）。仍按「**genesis 重建时该行必须是代码行**」执行：迁移后 `:84` 保留非空代码行（`mem.set_is_samus(true);`），不靠注释占位。

### 6.2 变异判据（逐项必红）

1. `set_is_samus()` 地址 `$0055 → $0054` ⇒ **新增固定地址观察测试**（`set_is_samus(true)` 后断言 `read_ram(0x0055) == 1`）红；现有 `update_samus_spine_face` 只观察 update 后归零，不足以捕获地址漂移；
2. `set_is_samus(true/false)` 写值反转 ⇒ `update_samus_spine_face` 测试红；
3. `joy1_status()` `$0014 → $0015` ⇒ 依赖按钮位的测试（`samus_stand_action_table_transitions` 等）红；
4. `set_samus_dir()` 地址 `$004D → $004E` ⇒ `midair_steering_full_sets_jump_anim`（断言 `read_ram(SAMUS_DIR)==1`）红；「弹朝向测试」用 raw write 设 SAMUS_DIR，捕获不到本变异，不列入判据；
5. `walk_sound_delay` 重载值 `0x09 → 0x08` ⇒ `tests_walk_sound_delay` 红；
6. `on_frozen_enemy()` `$007D → $007C` ⇒ **双旗门读点测试红**——**S2 实施时判定该测不可构造**（见 §7.4 偏差登记）：现行 port 无任何生产点写 `$007D=1`，门读点恒 0；地址漂移改由 `frame/memory.rs::on_frozen_enemy_reads_007d` 直接读写自证覆盖（写 `$007D=1` → `on_frozen_enemy()==1`），变异 ④ 实测该测红；
7. `mem.object(slot >> 4)` 槽号 `>>4 → >>5` ⇒ 弹槽写入测试（`fire_samus_projectile_places_bullet_at_arm_cannon`）红。

## 7. 风险与假设区

### 7.1 与下发盘点的偏差（已按实测修正）

- 生产面切分位置（handler :675 非 :371；physics :155 非 :155 之外的 1790/1855 等后续 cfg）；
- raw_surface 现值 835（非 837）；目标 760（非 762）；
- 69 处 = 行 84-367 的 23 处 + 379-668 的 46 处（非「20 源行」清单）；
- 全量口径：`read_ram(|write_ram(` 出现 **909 处 / 903 行**（非 974）；含 `read_wram(`/`write_wram(` 与 `.ram()[]`/`.wram()[]` 的宽口径为 **981 处**（生产 77 + 测试 904），宽口径生产 77 = 75 raw + `state.rs:438`（`.ram()[]`，生产）+ `handler.rs:374`（`.ram()[]`，`#[cfg(test)]` helper）；本批不迁这 2 处。

### 7.2 假设区（语义未完全证，不进结论）

1. **`WalkSoundDelay`（$0053）无 asm 注释**（CR:568 只有 `WalkSoundDelay db ;$53`）。语义「走路音效倒计时（初值 $09、每帧 dec、归零播 SFX 后重载）」为 **B 级**（SE 2825-2826 / 2925-2930 的代码流推断），不是 asm 注释背书。本批只做「读写地址/数值不变」的等价迁移，行为一致性由 L3/L4 对拍守，不在本文断言。
2. **`SamusInLava`/`OnFrozenEnemy`/`SamusOnElevator` 的写点**（SE 7171 `sty`、SE 5121-5122 `sta`、SE 5143/5163 `inc`）本批不迁，本文只锁读点语义；其「站上/离开」的完整状态机属 `world`/`enemy` 域，跨模块契约不在本批。
3. **`is_samus()` 的读点**：CR:570 注释给语义，SE 2711/2714 给写点，但本批**没有**读点（`UpdateSamus` 写完即 `dec`）。若 S2 只加 setter 会造出死 API——故访问器设计为 `set_is_samus(bool)` 单口，`is_samus()` 仅在测试/调试需要时加，并在 §4.1 标注「当前无生产读点」。**lead 裁定（本批）**：只加 `set_is_samus(bool)` 单口，不加 `is_samus()` getter（避免死 API）；getter 若后续确有读点需求再随读点一起加，届时同步补进 §4.1。
4. **`joy1_status()` 的位定义**取自 CR:485（bit7=A … bit0=Right）与 `hardware.asm:89/92`（BUTTON_RIGHT=%00000001、BUTTON_UP=%00001000），A 级。

### 7.3 门禁约束（S2 必须遵守）

- **不得往 `ram_map.rs` 中部插常量**：`tools/nes_map_check.py` `PIECES`（:164-190）在 genesis 建账时硬编码 `ram_map.rs:26/:34/:70/:73/:102` 与 `samus/handler.rs:84` 等行号指针（日常 `--write` 继承旧账本、当前 check 不评估）；为免将来 genesis 重建失配，`WALK_SOUND_DELAY` 常量落 `frame/memory.rs` 局部常量，不插 `ram_map.rs`。
- **`samus` 在 `ARCH_COUPLING_DIRS` 内**：新访问器不得放 `samus/` 或 `world/`（会造新 arch-coupling 点）；`frame/memory.rs` 与 `memmap/*` 不在扫描目录内。
- **`Samus::get/set` 的回落**（get `state.rs:438` 用 `self.mem.ram()[addr & 0x7FF]`，set `:445` 用 `ram_mut()`）走直接索引，不经 `read_ram`、不进 raw_surface，但属 `samus` 域 `direct` 计数（现值 24 点）——本批不新增该面。

### 7.4 S2 实施读数与偏差（2026-12-15）

**读数**（实现 `bec65697`；账本重生成 `b2464988`）：

- `tools/raw_surface.py --list | grep samus` = **0 行**；`data/status/raw_surface.json` total **835 → 760**（handler 69→0、physics 6→0，含 `:148` 注释 phantom 改写）。
- `cargo test -p legacy-core --lib` = **1302 通过**（较 S1 前 1299 增 3 测）；`cargo test --workspace` = **1506**（基线已按流程 1503→1506 上调并留痕）。
- arch-coupling（`gates/cli.py check` 内 arch-coupling 门；`arch-coupling` 不是独立子命令）：samus 域 **513 → 487**（生产被计数点移除 26 = handler 24 + physics 2）；账本重生成 1893 → 1388 点，门禁 PASS。
- `gates/cli.py check` = **PASS=25 / FAIL=0 / SKIP=3 / TOLERATED=1**；`trace` 26 条 1 失败 2 记账容忍（`samus-move3.frames.jsonl` 0 字节，既有）。
- 四条变异实测（改回后恢复）：①`set_is_samus` 地址漂移红 1；②`joy1_status` 地址漂移红 **9**（含 5 条 world 门链测试）；③`set_samus_dir` 地址漂移红 1；④`on_frozen_enemy` 地址漂移红 1（`on_frozen_enemy_reads_007d`）。
- L4 smoke（emu 腿复用 2026-12-02 缓存）：`case-shootprobe-probe` **4/0**、`case-mechanism-door-transition` **6/0**、`case-leftwalk-probe` **6/0**，三案均 0 缺口阻塞 / 0 错误，与迁移前读数一致。

**偏差登记（S2 实测发现的规格前提错误，已就地改判据）**

1. **双旗门测试不可构造（§6.2 #6）**：S1 假设「写 `$007D=1` 调 `vert_accelerate` 应拦住重力」。实测 `samus_collision_with_solid_entities`（`physics.rs:897`，D976）在门读点之前**无条件清 `$007D=0`**（写点 `:901`），冻敌环（`:905-912`）只推 divergence `0x0D983` 不重设该旗；全仓 `ON_FROZEN_ENEMY` 生产写点仅 D976 一处且只写 0 ⇒ 门读点处恒 0、恒放行，「`$007D=1` 拦截」方向在当前 port 不可达。等效覆盖改为直接访问器地址自证测试（`on_frozen_enemy_reads_007d`），并把该门测改名为 `vert_accelerate_double_flag_gate_passes_when_flags_clear`（覆盖「旗清⇒门放行 `accel_y=0x1A`」读点）。
2. **登记缺口（非本批范围，留后续批次）**：ROM 侧 `OnFrozenEnemy` 的置 1 写点（`prg7_engine.asm:5143 inc OnFrozenEnemy`，D976 `@loop` 内；`SE 7400/7604` 是 `lda OnFrozenEnemy` **读点**）尚未移植，`samus/physics.rs:905-912` 冻敌环目前只推 divergence 占位，导致「冻敌时重力被挡」分支在 Rust 侧是死代码；Stage A 保真要求补齐，建议在 `enemy` 或 `world` 批次单独立卡。
