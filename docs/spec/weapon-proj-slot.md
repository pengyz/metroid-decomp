# 弹体槽结构体化：字段契约与迁移步骤

> 状态：**本批关闭**。S1–S3 各自通过独立对抗复核；S4 等价验证经复核判 partial 后按必修项收口（`77f9d57c`）；S5 门禁提交完成（PASS=25 FAIL=0 SKIP=3 TOLERATED=1）。

## S4 等价验证（本批）

| 检查 | 命令 | 读数 |
|---|---|---|
| 单元/集成 | `cargo test -p legacy-core --lib` / `--workspace` | 1282 / 1486 全绿 |
| 弹体路径帧对拍 | `tools/l4_diff_run.py run case-shootprobe-probe` | 一致 4 · 失配 0 |
| 门弹命中路径 | `tools/l4_diff_run.py run case-mechanism-door-transition` | 一致 6 · 失配 0 |
| 世界/房间载入路径 | `tools/l4_diff_run.py run case-leftwalk-probe` | 一致 6 · 失配 0 |
| 段状态 | `gates/cli.py check` | PASS=25 FAIL=0 SKIP=3 TOLERATED=1 |

判据：三条对拍用例在迁移前后逐帧一致（迁移只改「怎么访问字节」，不改访问哪些字节与顺序）；若有不一致则本批退回。

**证据边界（必须如实读）**：这三条 L4 是**「当前 rust 二进制 vs 冻结 emu 参考」**，不是双侧实采。
`tools/l4_diff_run.py` 的 emu 腿自 Mesen 退役（#322）后结构性不可跑（`tools/scenario_run.py:1406-1411` 在 `--emu != mesen` 时 raise，而 `tools/l4_diff_run.py:423` 不传 `--emu`），故 emu 腿三次都走「回落复用既有 `shots/`（锚校验通过：三 sha 与当前一致；产物未更新，prov 不重写）」，复用的是 `git_head=4432b7d5`（2026-12-02）、`mesen_sha256=ae43f143` 的产物；`--fresh-emu` 也不能强制实跑。
因此本批的等价结论是「迁移后 rust 行为未漂离 2026-12-02 的参考」，逻辑上足够支撑「只改访问方式」，但不覆盖「参考本身是否仍对应当前 ROM 语义」。工具层缺陷（腿失败被静默记成「✅ 全部一致」而非 matrix `blocked`）已登记为独立工卡。
**单测覆盖补充**：`weapon/projectile.rs` 的 `update_bullet` y 轴读取原为零覆盖（把 `o.y()` 写成 `o.x()` 时 1282 全绿）；本批补 `tests_bullet_move_axis` 三例（y≠x 的 yes 轴、负 speed_y、越界写回 hi），变异实测三例全红于 `projectile.rs:985/1007/1028`。

## S3 范围与盲区

**已迁移的消费者**（`$03D0-$03FF` 的裸地址算术全部消失）：
- `crates/legacy-core/src/weapon/projectile.rs`：`update_samus_projectiles`、`bullet_explode`、`update_bullet`、`update_bullet_explode`、`uw_collision_detection`、`samus_projectile_hit_door_or_statue`；
- `crates/legacy-core/src/world/room_draw.rs`：载房清屏的弹槽环。

**明确留在 next 的生产者**（发射路径，属 `samus` 批次边界）：`crates/legacy-core/src/samus/handler.rs` 的 `fire_samus_projectile_forwards`（:485）与另一发射入口（:546），仍以 `base = 0x0300 + slot` 写 10 个字段。

**判据盲区（必须记住）**：`tools/no_raw_addr.py` 的 `ADDR_RE` **只认 `0x0300/0x0316` 这类字面量与 `0x0300 + off` 形**，对 `$03D0-$03FF` 字面量失明；`FAMILIES` 里的 `samus-projectile` 项因不可达已删除。故该门的计数不能当作本批判据，本批的实际判据是「本文件内该族的地址算术归零」，由上方清单机械核对。账本已由 `tools/no_raw_addr.py --write` / `tools/raw_surface.py --write` 收紧（no-raw-addr 461→458、raw-surface 1055→883），复核实测「把删掉的裸读加回」现在会在棘轮上体现。首版 `130927a6` 曾被判 fail，错误见末节「被推翻的假设」。
> 上位：[ram-layer-retirement-plan.md](../design/ram-layer-retirement-plan.md) 第 1 批 `weapon` 域。

## 摘要

`SamusProjectiles` 是三个 16 B 的 `Object` 槽（`$03D0/$03E0/$03F0`），字段布局照
`refs/m1disasm/SRC/constants_ram.asm:217-240` 的 `.struct Object`。

关键事实：**该 48 B 区域已有 typed 声明层** —— `crates/legacy-core/src/memmap/samus_projectile_face.rs`
的 `SamusProjectileFace`（`BASE=$03D0`、`SLOT_LEN=16`、`SLOTS=3`、`FIELDS` 表 16 字段逐条带 asm 行号、
`decode/encode` 与 `get_byte/set_byte` 互为镜像），并在 `crates/legacy-core/src/memmap/nesmap.rs:336`
注册为 `SpanKey::Owner`（卡 #138）。

因此本批的真问题不是「再造一个结构体」，而是：**消费者还没走 face，face 也还不是真源**。
S3 起全部围绕这一点，禁止再注册第二个 Owner 或第二份投影。

## 字段表（`Object`，已取证）

证据：`constants_ram.asm:217-240`（声明行逐条）+ `refs/m1disasm/out/M1_NES_NTSC.sym:10483-10518`
（`SamusProjectiles.0/.1/.2`）+ `crates/legacy-core/src/world/object.rs:19-45`（Rust 侧同名常量）。

| 槽内偏移 | 字段 | 弹体上的用途 |
|---|---|---|
| `+0x0` | `status` | 状态机：`0` 空 / `1,11` 子弹壳 / `2,3` 波·冰 / `4` 爆炸 / `5,8` 炸弹布放 / `6,9` 炸弹计时 / `7,10` 炸弹爆 / 其余走 `DIVERGENCES` |
| `+0x1` | `radiusY` | 弹体碰撞半径 |
| `+0x2` | `radiusX` | 弹体碰撞半径 |
| `+0x3` | `animFrame` | 动画帧索引；`0xF7`（`_id_FrameNone`）是「无帧」哨兵 |
| `+0x4` | `animDelay` | 帧间延迟计数（未被 `dec` 时重置） |
| `+0x5` | `animResetIndex` | 动画复位索引（爆炸时写 `0x1D` 或导弹 `0x91`） |
| `+0x6` | `animIndex` | 当前动画表索引（与 `+5` 同写） |
| `+0x7` | `data07` | **同址多义**：门槽是 `DoorType`，弹体径未见语义 |
| `+0x8` | `speedY` | 速度 Y（i8 语义，`MSB`=向上） |
| `+0x9` | `speedX` | 速度 X（i8 语义） |
| `+0xA` | `isHit` | 受击标记（`$04`=被弹击；`!=0` 则清并引爆） |
| `+0xB` | `onScreen` | 上屏标记，`bit0` 清即删弹 |
| `+0xC` | `hi` | 名表号（0=名表 0，1=名表 3） |
| `+0xD` | `y` | 房间坐标（非屏幕坐标） |
| `+0xE` | `x` | 房间坐标 |
| `+0xF` | `data0F` | 弹体上皮：`SamusProjectileDieDelay`（`constants_ram.asm:946`），`dec` 到 0 删弹 |

A 级补充（asm 实体，非代码注释自证）：
`UpdateBullet_ExplodeIfHitSprite ; 07:D5DA`（`prg7_engine.asm:4469`，seed `reference/seed/metroid.asm:103256`
= `BD 0A 03 / F0 1C / A9 00 / 9D 0A 03`）、
`UpdateBullet_DeleteIfOffScreen ; 07:D5FC`（`prg7_engine.asm:4493`，seed `:103277` =
`BD 0B 03 / 4A / B0 F9 / A9 00`）、
状态跳转表 `07:D4CB`（seed `:103031-103045`，11 项 `.word`）。

第三方命名隔离：`DoOneSamusProjectile` 只存在于 m1disasm 投影，seed 里可核的是 `bank07:D4CB`。

## 消费者现状（S4 的范围）

`crates/legacy-core/src/weapon/projectile.rs` 共 **107 处** `read_ram/write_ram`，但同一文件混着
五类对象，S4 只收第一类：

| 对象 | 地址 | 本批是否迁移 |
|---|---|---|
| Samus 弹体槽 | `$0300 + $D0/$E0/$F0` | **是** |
| Skree 弹阵列 | `$00A0` 起（`projectile.rs:313`） | 否（批 6 `enemy`） |
| 门/雕像命中 | `$0307 + y`、`$030A + y`（`:26-47`） | 否（批 7 `world`） |
| PowerUpDraw 对象 | `$0340` 起（`:397`） | 否（批 2 `pickup`） |
| 弹更新模式旗 | `$0071` | 否（保留标量，无结构体价值） |

## 迁移步骤（每步独立复核）

| 步 | 动作 | 交付 | 复核点 |
|---|---|---|---|
| S1 | 盘点与字段契约（本文件） | 本文件 | 字段偏移/证据行号；是否承认既有 `SamusProjectileFace` |
| S2 ✅ 通过复核 | face 升级为真源：`SamusProjectileFace` 从「旁路视图」改为唯一持有者，`snapshot_nes()` 改为向它投影 | `samus_projectile_face.rs` + `state.rs` | 是否只有一个 Owner；`decode/encode` 与 `get_byte/set_byte` 是否仍互为镜像 |
| S3 ✅ | 消费者迁移：六个弹体函数 + 载房清屏环（发射生产者列 samus 批次）：弹体槽那段读写改走 face 字段 | `weapon/projectile.rs` | 弹体槽相关裸地址是否归零（其余四类不动） |
| S4 | 等价验证 | 单测 + sem 抽样 | 三槽逐帧字节一致；`DieDelay`/`speed` 行为不变 |
| S5 | 门禁与提交 | 提交 | `check` PASS；判据用 `raw-surface` 账本或「弹体槽相关裸地址计数脚本」，不用 `no-raw-addr`（它不监控 `$03D0`） |

## 被推翻的假设（首版错误，留档）

首版 `130927a6` 的字段表把 **Skree 弹阵列（`$00A0`）的布局**套到了 Samus 弹槽（`$03D0`）上：
`+1/+2` 写成坐标（实为 `radiusY/radiusX`；坐标在 `+0xD/+0xE`）、`+3` 写成「未定名 hi」（实为
`animFrame` 且有读点）、`+4` 写成「动画帧计数器」（实为 `animDelay`）、并声称 `+8/+9/+0xC..+0xE`
「本批未见读写点」（生产代码 `:120-121`/`:188-190`/`:233` 都在读写）。
根因：把 `projectile.rs:329-331`（`uw_skree_projectiles`，`base = $00A0 + yy`）当成了弹体槽代码。
教训：**同一文件多对象混居时，字段表必须先按对象分组，再逐字段取址**。
