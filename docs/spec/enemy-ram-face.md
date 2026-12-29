# 第 6 批：enemy 域 RAM 面退役 — S1 契约草案

> 状态：S1 草案（spec-writer 起草，lead 复核后提交）  
> 日期：2026-12-15  
> 证据纪律：A 级 = 汇编行号 / ROM 字节 / 实测命令输出；B 级 = 可复现静态推理；C 级 = 假设区（§7）。  
> 所有数字均本文作者实测，命令与输出见附录。

---

## §0 口径修正：370 / 378 / 229 / 388 的关系

| 数字 | 来源 | 含义 |
|---|---|---|
| **370** | `grep -rn "read_ram(\|write_ram(" crates/legacy-core/src/enemy/ \| wc -l` | 仅计 **ram**（不含 wram）的**行数**（一行两调用只计 1 行） |
| **378** | 同上 grep 的 **occurrence** 数 | 仅计 ram 的调用次数（生产 157 + 测试 221） |
| **229** | `python3 tools/raw_surface.py --list` 正则 `\b(?:read\|write)_(?:ram\|wram)\s*\(` | **生产面** ram+wram 调用总数（ram 157 + wram 72） |
| **388** | 同上正则，cut 之后 | **测试面** ram+wram 调用总数（ram 221 + wram 167） |
| **760** | `python3 tools/raw_surface.py` 全局 | 全仓生产面总数（enemy 229 + present_nes/enemy_sprite 4 + 其他 527） |

**关键纠正**：计划表 `docs/design/ram-layer-retirement-plan.md` 第 6 批写「370 处」是 **grep 行数**（仅 ram、仅行数），不是生产面。本批实际生产面 = **229**（ram+wram），测试面 = **388**（不在本批范围）。

**边界**：`present_nes/enemy_sprite.rs` 另有 4 处生产裸调用（:54-57，`ram_map::SCROLL_X/SCROLL_Y/SCROLL_DIR/IN_AREA`），属于 present_nes 域，**不在本批 enemy/ 目录内**，记入 §7 后续。

---

## §1 范围裁定

### 1.1 只迁生产面 229 处

测试面 388 处**不在本批范围**。理由：
- 测试面调用在 `#[cfg(test)]\nmod ` 之后，不影响生产行为；
- raw_surface 棘轮只计生产面；
- arch-coupling 棘轮计整文件（含测试面）；本批迁移只影响其中 89 个生产点，163 个测试点不动；
- 测试面迁移属于独立测试重构，与生产面退役无依赖。

### 1.2 逐文件 prod/test 分列

| 文件 | cut（首个 `#[cfg(test)]\nmod ` 行号） | prod | ram | wram | test |
|---|---|---|---|---|---|
| `enemy/prep.rs` | 280 | 57 | 50 | 7 | 0 |
| `enemy/motion.rs` | 365 | 54 | 41 | 13 | 109 |
| `enemy/explosion.rs` | 216 | 23 | 11 | 12 | 5 |
| `enemy/crawler.rs` | 199 | 21 | 17 | 4 | 8 |
| `enemy/framework.rs` | 942 | 19 | 10 | 9 | 75 |
| `enemy/sidehopper.rs` | 153 | 19 | 7 | 12 | 69 |
| `enemy/skree.rs` | 69 | 13 | 8 | 5 | 0 |
| `enemy/state.rs` | 764 | 11 | 6 | 5 | 13 |
| `enemy/waver.rs` | 56 | 5 | 4 | 1 | 20 |
| `enemy/tables.rs` | 0 | 4 | 1 | 3 | 0 |
| `enemy/slot_cycle.rs` | 71 | 3 | 2 | 1 | 16 |
| **合计** | | **229** | **157** | **72** | **388** |

### 1.3 生产面为 0 的文件（23 个）

`enemy/` 目录共 **34** 个 `.rs` 文件，其中 **23 个**生产面为 0（lead 数据说 20，实测 23，差异见 §7）：

`ai_table.rs` / `anim_idx.rs` / `anim_tick.rs` / `cannon.rs` / `common.rs` / `dragon.rs` / `en_projectile.rs` / `kraid.rs` / `metroid.rs` / `mod.rs` / `mother_brain.rs` / `movement.rs` / `multiviola.rs` / `pipe_bug.rs` / `pipe_bug_hole.rs` / `polyp.rs` / `ridley.rs` / `rinka.rs` / `rio.rs` / `slot.rs` / `squeept.rs` / `swooper.rs` / `zebetite.rs`

---

## §2 地址-字段契约

### 2.1 Ens 主面（`$0400 + slot*16 + f`）

**基址**：`ENS_BASE = 0x0400`，`SLOT_STRIDE = 16`，`SLOT_COUNT = 12`。  
**asm 锚**：`refs/m1disasm/SRC/constants_ram.asm:85-124`（`.struct En`），`:972`（`.enum $0400` → `Ens`）。

| 偏移 | asm 符号 | 语义 | 已有 typed 访问器（`mem.enemy(slot)`） | 需新增 |
|---|---|---|---|---|
| 0 | `y` | 敌 Y 位置 | `y()` / `set_y()` | |
| 1 | `x` | 敌 X 位置 | `pos_x()` / `set_pos_x()` | |
| 2 | `speedY` | Y 速度 | `speed_y()` / `set_speed_y()` | |
| 3 | `speedX` | X 速度 | `speed_x()` / `set_speed_x()` | |
| 4 | `isHit` | 碰撞/受击标志 | `is_hit()` / `set_is_hit()` | |
| 5 | `data05` | 朝向/可见/阈值/触发 | `data05()` / `set_data05()` | |
| **6** | **`chunkyExplosionTimer` / `movementInstrIndex` / `speedSubPixelY`** | **一字节三名，分别暴露** | **`data06()` / `set_data06()`**（通用）+ **`movement_index()` / `set_movement_index()`**（$0406 字符串径语义）+ **`speed_subpixel_y()` / `set_speed_subpixel_y()`**（$0406 accel 径语义） | **契约纪律：分别暴露、不合并命名**（见 §2.4） |
| 7 | `speedSubPixelX` | X 速度小数 | `speed_subpixel_x()` / `set_speed_subpixel_x()` | |
| 8 | `movementIndex` | 移动表索引 | `movement_index()` / `set_movement_index()` | |
| 9 | `delay` | 延迟计数 | `delay()` / `set_delay()` | |
| 10 | `data0A` | 方向/朝向 | `data0a()` / `set_data0a()` | |
| 11 | `health` | 生命值 | `health()` / `set_health()` | |
| 12 | `prevStatus` | 受伤前状态 | `prev_status()` / `set_prev_status()` | |
| 13 | `data0D` | 倒数/冻结计时 | `data0d()` / `set_data0d()` | |
| 14 | `weaponAction` | 武器类型 | `weapon_action()` / `set_weapon_action()` | |
| 15 | `specialAttribs` | 特殊属性/miniboss | `special_attribs()` / `set_special_attribs()` | |

### 2.2 EnsExtra 副面（`$6AF4 + slot*16 + f`）

**基址**：`ENS_EXTRA_BASE = 0x6AF4`。  
**asm 锚**：`constants_ram.asm:125-140`（`.struct EnExtra`），`:1294`（`.enum $6AF4` → `EnsExtra`）。

| 偏移 | asm 符号 | 语义 | 已有 typed 访问器 | 需新增 |
|---|---|---|---|---|
| 0 | `status` | 敌状态（0-6） | `status_raw()` / `status()` / `set_status()` | |
| 1 | `radiusY` | 碰撞半径 Y | `radius_y()` | |
| 2 | `radiusX` | 碰撞半径 X | `radius_x()` | |
| 3 | `animFrame` | 动画帧 | `anim_frame()` / `set_anim_frame()` | |
| 4 | `animDelay` | 动画延迟 | `anim_delay()` / `set_anim_delay()` | |
| 5 | `resetAnimIndex` | 回卷目标 | `reset_anim_index()` / `set_reset_anim_index()` | |
| 6 | `animIndex` | 当前动画索引 | `anim_index()` / `set_anim_index()` | |
| 7 | `hi` | 名称表 | `hi()` / `set_hi()` | |
| 8 | `subPixelY` | Y 速度小数 | `subpixel_y()` / `set_subpixel_y()` | |
| 9 | `subPixelX` | X 速度小数 | `subpixel_x()` / `set_subpixel_x()` | |
| 10 | `accelY` | Y 加速度 | `accel_y()` / `set_accel_y()` | |
| 11 | `accelX` | X 加速度 | `accel_x()` / `set_accel_x()` | |
| 13 | `jumpDsplcmnt` | 跳跃位移 | `jump_dsplcmnt()` / `set_jump_dsplcmnt()` | |
| 14 | `type` | 敌类型 | `enemy_type()` / `set_enemy_type()` | |
| 15 | `data1F` | 数据 | `data1f()` / `set_data1f()` | |

### 2.3 其他 zp / RAM 地址

| 地址 | asm 符号 | 语义 | asm 锚 | 已有访问器 | 需新增 |
|---|---|---|---|---|---|
| `$81` | `EnemyStatusPreAI` | AI 前状态 | `constants_ram.asm:655` | `mem.enemy_status_pre_ai()` / `set_enemy_status_pre_ai()`（frame/memory.rs:954/:958） | 无 |
| `$82` | `Enemy82` | 阈值/方向暂存 | `constants_ram.asm:656` | 无 | `enemy82()` / `set_enemy82()` |
| `$00` | 移动失败种类 / Decide 活动动画索引 | 0=瓦撞贴墙/1=边界回滚；Decide 暂存 | `areas_common.asm:1004/:1010`；`sidehopper.asm:16` | 无 | `move_fail_kind()` / `decide_anim_active()` |
| `$01` | Decide 休止动画索引 | Decide 暂存 | `sidehopper.asm:20` | 无 | `decide_anim_resting()` |
| `$85` | `EnemyFlipAfterDisplacementAnimIndex` | 翻转动画索引（右） | `constants_ram.asm:661` | `mem.flip_anim_index(false)` / `set_flip_anim_index(false,v)`（frame/memory.rs:751/:754） | 无 |
| `$86` | `EnemyFlipAfterDisplacementAnimIndex+1` | 翻转动画索引（左） | `constants_ram.asm:662` | 同上（slot 1） | 同上 |
| `$A0-$AF` | `SkreeProjectiles`（4 槽×4B） | Skree 弹丸 | `constants_ram.asm:737` | 无 | `set_skree_projectile()` |
| `$E4` | `isHit` 别名 | 受击标志 | `constants_ram.asm` | `is_hit()` / `set_is_hit()` | |
| `$FF` | `PPUCTRL_ZP` | PPU 控制影子 | `constants_ram.asm:820` | `mem.ctrl_shadow()` / `set_ctrl_shadow(v)`（frame/memory.rs:743/:746） | 无 |
| `$49` | `ScrollDir` | 滚动方向 | `constants_ram.asm:552` | `mem.scroll_dir()`（已有） | |
| `$FC` | `ScrollY` | 滚动 Y | `constants_ram.asm:817` | `mem.scroll_y()`（已有） | |
| `$0108` | `MiniBossKillDelayFlag` | 小 boss 击杀延迟 | `constants_ram.asm:831` | 无 | `set_mini_boss_kill_delay()` |
| `$6879` | `MissileCount` | 导弹数 | `constants_ram.asm:1232` | `mem.missile_count()` / `set_missile_count()` | |
| `$687A` | `MaxMissiles` | 最大导弹数 | `constants_ram.asm:1233` | `mem.max_missiles()` / `set_max_missiles()` | |
| `$687B` | `KraidStatueStatus` | Kraid 状态 | `constants_ram.asm:1234` | `mem.statue_status_word(0)` / `set_statue_status_word(0,v)` | |
| `$687C` | `RidleyStatueStatus` | Ridley 状态 | `constants_ram.asm:1235` | `mem.statue_status_word(1)` / `set_statue_status_word(1,v)` | |
| `$030C` | `SamusHi` | Samus 名称表 | `constants_ram.asm` | `mem.samus().hi()` | |
| `$030D` | `SamusY` | Samus Y | `constants_ram.asm` | `mem.samus().y()` | |
| `$030E` | `SamusX` | Samus X | `constants_ram.asm` | `mem.samus().x()` | |

### 2.4 `$0406` 一字节三名契约

`$0406` 是 `Ens` 偏移 6 的字节，在 asm 中有三个语义名：
- `chunkyExplosionTimer`（prg7_engine.asm:6141 `inc Ens.0.chunkyExplosionTimer,x`）——爆散计时
- `movementInstrIndex`（prg7_engine.asm:10755 `sta Ens.0.movementInstrIndex,x`）——移动指令指针
- `speedSubPixelY`（prg7_engine.asm:11635 `sta Ens.0.speedSubPixelY,x`）——Y 速度小数

**契约纪律**：保持「分别暴露、不合并命名」。
- `movement_index()` / `set_movement_index()` — 字符串径语义（`enemy_delta_for_move` :246、`skree_ai` :25）
- `speed_subpixel_y()` / `set_speed_subpixel_y()` — accel 径语义（`enemy_delta_for_move` :248、`enemy_force_speed_y_axis` :184-185）
- `data06()` / `set_data06()` — 通用语义（爆散计时等）

三者在 `enemy/state.rs` 的 `ens::DATA06_ALIASES` 中登记，**不合并成一个名字**。

---

## §3 逐点清单

按职责子域归并，逐条列「文件:行号 调用 → 目标访问器」。

### 3.1 敌槽准备/初始化（prep.rs 57 处 + slot_cycle.rs 3 处）

**enemy/prep.rs**（cut=280，prod=57 = ram50+wram7）：

| 行号 | 调用 | 目标访问器 |
|---|---|---|
| :34 | `read_ram(0x0400+x+0)` | `mem.enemy(slot).y()` |
| :35 | `read_ram(0x0400+x+1)` | `mem.enemy(slot).pos_x()` |
| :36 | `read_wram(0x6AF4+x+7)` | `mem.enemy(slot).hi()` |
| :37 | `read_wram(0x6AF4+x+2)` | `mem.enemy(slot).radius_x()` |
| :38 | `read_ram(ram_map::SCROLL_Y)` | `mem.scroll_y()` |
| :42 | `read_ram(0x00FF)` | `mem.ctrl_shadow()`（已有） |
| :74 | `read_ram(0x0400+x+5)` + `write_ram(e, …)` | `mem.enemy(slot).data05()` / `set_data05()` |
| :76-77 | `read_ram` / `write_ram` data05 | `data05()` / `set_data05()` |
| :80 | `read_ram(0x0400+x+3)` | `mem.enemy(slot).speed_x()` |
| :92-93 | `read_ram` / `write_ram` speedSubPixelX | `speed_subpixel_x()` / `set_speed_subpixel_x()` |
| :97 | `write_ram(0x0400+x+3, s)` | `set_speed_x(s)` |
| :105 | `read_wram(0x6AF4+x+7)` | `mem.enemy(slot).hi()` |
| :106 | `read_ram(ram_map::SAMUS_HI)` | `mem.samus().hi()` |
| :108 | `read_ram(ram_map::PPUCTRL_ZP)` | `mem.ctrl_shadow()`（已有） |
| :111 | `read_ram(0x0400+x+1)` | `mem.enemy(slot).pos_x()` |
| :112 | `read_ram(ram_map::SAMUS_X)` | `mem.samus().x()` |
| :114 | `read_ram(0x0082)` | `mem.enemy82()`（新增） |
| :115 | `write_ram(0x0082, …)` | `mem.set_enemy82()`（新增） |
| :121 | `write_ram(0x0082, 0)` | `mem.set_enemy82(0)`（新增） |
| :122 | `read_wram(0x6AF4+x+14)` | `mem.enemy(slot).enemy_type()` |
| :124 | `read_wram(0x6AF4+x)` | `mem.enemy(slot).status_raw()` |
| :128 | `read_ram(0x0400+x+13)` | `mem.enemy(slot).data0d()` |
| :130 | `write_ram(0x0400+x+13, d-1)` | `set_data0d(d-1)` |
| :134 | `write_ram(0x0400+x+13, delay)` | `set_data0d(delay)` |
| :141-142 | `read_ram` / `write_ram` data05 | `data05()` / `set_data05(d&!0x04)` |
| :147 | `read_ram(0x0400+x+0)` | `mem.enemy(slot).y()` |
| :152 | `read_ram(0x0082)` / `write_ram(0x0082, …)` | `mem.enemy82()` / `set_enemy82(v+2)`（新增） |
| :155 | `read_ram(0x0400+x+0)` | `mem.enemy(slot).y()` |
| :160 | `read_ram(0x0082)` / `write_ram(0x0082, …)` | `mem.enemy82()` / `set_enemy82(v+2)`（新增） |
| :164 | `write_ram(0x0400+x+5, d\|0x04)` | `set_data05(d\|0x04)` |
| :170 | `read_ram(0x0400+x+5)` | `mem.enemy(slot).data05()` |
| :172 | `read_ram(0x0400+x+2)` | `mem.enemy(slot).speed_y()` |
| :184-185 | `read_ram` / `write_ram` speedSubPixelY | `speed_subpixel_y()` / `set_speed_subpixel_y()` |
| :189 | `write_ram(0x0400+x+2, s)` | `set_speed_y(s)` |
| :200-201 | `read_ram` / `write_ram` data05 | `data05()` / `set_data05(v\|0x18)` |
| :202 | `read_wram(0x6AF4+x+14)` | `mem.enemy(slot).enemy_type()` |
| :207 | `read_ram(0x0400+x+5)` | `mem.enemy(slot).data05()` |
| :210 | `write_ram(0x0400+x+5, d&!0x18)` | `set_data05(d&!0x18)` |
| :216 | `read_ram(0x0400+x+5)` | `mem.enemy(slot).data05()` |
| :219 | `read_ram(ram_map::SAMUS_Y)` + `read_ram(0x0400+x+0)` | `mem.samus().y()` + `mem.enemy(slot).y()` |
| :221 | `read_ram(ram_map::SAMUS_X)` + `read_ram(0x0400+x+1)` | `mem.samus().x()` + `mem.enemy(slot).pos_x()` |
| :225 | `read_ram(ram_map::SAMUS_HI)` | `mem.samus().hi()` |
| :226 | `read_wram(0x6AF4+x+7)` | `mem.enemy(slot).hi()` |
| :235 | `write_ram(0x0400+x+5, d&mask)` | `set_data05(d&mask)` |
| :262 | `read_ram` / `write_ram` data05 | `data05()` / `set_data05()` |

**enemy/slot_cycle.rs**（cut=71，prod=3 = ram2+wram1）：

| 行号 | 调用 | 目标访问器 |
|---|---|---|
| :26 | `read_wram(0x6AF4+x)` | `mem.enemy(slot).status_raw()` |
| :41 | `write_ram(0x0081, status)` | `mem.set_enemy_status_pre_ai(status)`（新增） |
| :64 | `read_ram(0x0400+x+5)` | `mem.enemy(slot).data05()` |

### 3.2 运动/重力（motion.rs 54 处）

**enemy/motion.rs**（cut=365，prod=54 = ram41+wram13）：

| 行号 | 调用 | 目标访问器 |
|---|---|---|
| :22 | `write_ram(en_addr(x,EN_F_DATA05), …\|0x20)` | `data05()` / `set_data05(v\|0x20)` |
| :28 | `write_wram(ens_addr(x,ENS_F_ACCEL_Y), 0)` | `set_accel_y(0)` |
| :34 | `write_wram(ens_addr(x,ENS_F_ACCEL_X), 0)` | `set_accel_x(0)` |
| :114 | `write_wram(ens_addr(x,accel_f), twos(read_wram(a)))` | `accel_y()`/`accel_x()` + `set_accel_y/x(twos)` |
| :127-131 | `read_ram` / `write_ram` speedSubPixel/Y/X | `speed_subpixel_y/x()` / `set_speed_subpixel_y/x()` + `speed_y/x()` / `set_speed_y/x()` |
| :140 | `read_ram(en_addr(x,EN_F_DATA05))` | `mem.enemy(slot).data05()` |
| :152 | `read_wram(ens_addr(x,ENS_F_DATA1F))` | `mem.enemy(slot).data1f()` |
| :160-161 | `read_wram(ENS_F_SPEED_Y)` + `read_ram(EN_SUBPIXEL_Y)` | `speed_y()` + `speed_subpixel_y()` |
| :164-165 | `write_wram(ENS_F_SPEED_Y)` + `write_ram(EN_SUBPIXEL_Y)` | `set_speed_y()` + `set_speed_subpixel_y()` |
| :177-186 | `write_wram` speedY/X + `write_ram` sub | `set_speed_y/x(0)` + `set_speed_subpixel_y/x(0)` |
| :202 | `read_ram(en_addr(x,EN_F_DATA05))` | `mem.enemy(slot).data05()` |
| :206 | `read_wram(ens_addr(x,ENS_F_DATA1F))` | `mem.enemy(slot).data1f()` |
| :216-236 | `read_ram` / `write_ram` speedX/speedSubPixelX | `speed_x()` / `speed_subpixel_x()` + `set_speed_x()` / `set_speed_subpixel_x()` |
| :243 | `read_wram(ens_addr(x,ENS_F_TYPE))` | `mem.enemy(slot).enemy_type()` |
| :244 | `read_ram(en_addr(x,EN_F_DATA05))` | `mem.enemy(slot).data05()` |
| :245 | `read_ram(en_addr(x,EN_MOV_IDX))` | `mem.enemy(slot).movement_index()` |
| :246 | `read_ram(en_addr(x,EN_INSTR))` | `mem.enemy(slot).movement_index()`（$0406 字符串径） |
| :247 | `read_ram(en_addr(x,EN_DELAY))` | `mem.enemy(slot).delay()` |
| :248 | `read_ram(en_addr(x,EN_SUBPIXEL_Y))` | `mem.enemy(slot).speed_subpixel_y()`（$0406 accel 径） |
| :249 | `read_wram(ens_addr(x,ENS_F_SPEED_Y))` | `mem.enemy(slot).speed_y()` |
| :250 | `read_wram(ens_addr(x,ENS_F_ACCEL_Y))` | `mem.enemy(slot).accel_y()` |
| :251 | `read_wram(ens_addr(x,ENS_F_DATA1F))` | `mem.enemy(slot).data1f()` |
| :291 | `write_wram(ens_addr(x,ENS_F_DATA1F), v)` | `set_data1f(v)` |
| :292 | `write_ram(en_addr(x,EN_DELAY), v)` | `set_delay(v)` |
| :299 | `write_ram(en_addr(x,EN_INSTR), …)` | `set_movement_index(…)`（仅非 accel 径） |
| :304 | `read_wram(ens_addr(x,ENS_F_TYPE))` | `mem.enemy(slot).enemy_type()` |
| :310-315 | `read_ram` / `write_ram` data05 | `data05()` / `set_data05()` |
| :316 | `write_wram(ens_addr(x,ENS_F_ACCEL_Y), 0)` | `set_accel_y(0)` |

### 3.3 爆炸（explosion.rs 23 处 — 边界件）

**enemy/explosion.rs**（cut=216，prod=23 = ram11+wram12）：**全部在 `impl Explosion` 方法体内**，是爆炸池 typed 视图的字节实现。**不迁、声明豁免**（平行 `world/object.rs`、`sound/state.rs`）。

明细：`is_free`:84 / `status`:88 / `occupy`:94 / `free`:99 / `delay`:103 / `set_delay`:107 / `quantity`:111 / `set_quantity`:115 / `data05`:119 / `y`:123 / `x`:127 / `set_pos`:131-132 / `set_y`:136 / `set_x`:140 / `hi`:144 / `set_hi`:148 / `set_anim`:153-155 / `extra_read`:160 / `extra_write`:165 / `anim_index`:212。

### 3.4 具体敌人行为（crawler 21 + sidehopper 19 + waver 5 + skree 13 = 58 处）

**enemy/crawler.rs**（cut=199，prod=21 = ram17+wram4）：

| 行号 | 调用 | 目标访问器 |
|---|---|---|
| :57 | `read_ram(0x0081)` | `mem.enemy_status_pre_ai()` |
| :82 | `read_wram(0x6AF4+x)` | `mem.enemy(slot).status_raw()` |
| :90 | `read_ram(0x0400+x+5)` | `mem.enemy(slot).data05()` |
| :91 | `read_ram(0x0400+x+10)` | `mem.enemy(slot).data0a()` |
| :97 | `read_ram(0x0400+x+0)` | `mem.enemy(slot).y()` |
| :104-105 | `read_ram` / `write_ram` data05 | `data05()` / `set_data05(v^1)` |
| :106 | `write_ram(0x0400+x+10, 3)` | `set_data0a(3)` |
| :129 | `read_ram(0x00)` | `mem.move_fail_kind()`（新增） |
| :131-132 | `read_ram` / `write_ram` data05 | `data05()` / `set_data05(v^1)` |
| :134-135 | `read_ram` / `write_ram` data0a | `data0a()` / `set_data0a((o-1)&3)` |
| :149 | `read_ram(0x0400+x+10)` | `mem.enemy(slot).data0a()` |
| :151 | `read_ram(0x0400+x+5)` | `mem.enemy(slot).data05()` |
| :161 | `write_ram(0x0400+x+10, next_o)` | `set_data0a(next_o)` |
| :182 | `read_ram(0x0400+x+5)` | `mem.enemy(slot).data05()` |
| :184 | `read_ram(0x0400+x+10)` | `mem.enemy(slot).data0a()` |
| :189-191 | `write_wram(0x6AF4+x+5/6/4, v)` | `set_reset_anim_index()` / `set_anim_index()` / `set_anim_delay(0)` |

**enemy/sidehopper.rs**（cut=153，prod=19 = ram7+wram12）：

| 行号 | 调用 | 目标访问器 |
|---|---|---|
| :74 | `read_wram(ENS+x+F_JUMP_DSPL)` | `mem.enemy(slot).jump_dsplcmnt()` |
| :91 | `read_ram(FLIP_ANIM_IDX+(y&1))` | `mem.flip_anim_index(y&1 != 0)`（已有） |
| :92 | `read_wram(sq+F_RESET_ANIM)` | `mem.enemy(slot).reset_anim_index()` |
| :95 | `write_wram(sq+F_ANIM_INDEX, idx-1)` | `set_anim_index(idx-1)` |
| :96 | `write_wram(sq+F_RESET_ANIM, idx)` | `set_reset_anim_index(idx)` |
| :97 | `write_wram(sq+F_ANIM_DELAY, 0)` | `set_anim_delay(0)` |
| :104-105 | `write_ram(FLIP_ANIM_IDX(+1), anim)` | `mem.set_flip_anim_index(false/true, anim)`（已有） |
| :107 | `read_wram(sq+F_STATUS)` | `mem.enemy(slot).status_raw()` |
| :111-112 | `write_ram($00/$01, …)` | `mem.set_decide_anim_active()` / `set_decide_anim_resting()`（新增） |
| :123-128 | `read_wram` / `write_wram` reset/anim/delay | `reset_anim_index()` / `set_reset_anim_index()` / `set_anim_index()` / `set_anim_delay()` |
| :135 | `read_wram(sq+F_STATUS)` | `mem.enemy(slot).status_raw()` |
| :145 | `read_wram(sq+F_STATUS)` | `mem.enemy(slot).status_raw()` |
| :148-149 | `write_ram($00/$01, 3/3)` | `mem.set_decide_anim_active(3)` / `set_decide_anim_resting(3)`（新增） |

**enemy/waver.rs**（cut=56，prod=5 = ram4+wram1）：

| 行号 | 调用 | 目标访问器 |
|---|---|---|
| :44-45 | `write_ram(FLIP_ANIM_IDX(+1), …)` | `mem.set_flip_anim_index(false/true, …)`（已有） |
| :47 | `read_wram(ENS+x+F_STATUS)` | `mem.enemy(slot).status_raw()` |
| :51-52 | `write_ram($00/$01, 6/8)` | `mem.set_decide_anim_active(6)` / `set_decide_anim_resting(8)`（新增） |

**enemy/skree.rs**（cut=69，prod=13 = ram8+wram5）：

| 行号 | 调用 | 目标访问器 |
|---|---|---|
| :13 | `read_ram(0x0081)` | `mem.enemy_status_pre_ai()` |
| :25 | `read_ram(0x0400+x+6)` | `mem.enemy(slot).movement_index()` |
| :28 | `read_wram(0x6AF4+x+13)` | `mem.enemy(slot).jump_dsplcmnt()` |
| :30 | `write_wram(0x6AF4+x+13, nd)` | `set_jump_dsplcmnt(nd)` |
| :32 | `write_wram(0x6AF4+x, 0)` | `set_status(EnemyStatus::NoEnemy)` |
| :35 | `read_ram(0x0400+x+0)` | `mem.enemy(slot).y()` |
| :36 | `read_ram(0x0400+x+1)` | `mem.enemy(slot).pos_x()` |
| :37 | `read_wram(0x6AF4+x+7)` | `mem.enemy(slot).hi()` |
| :40-43 | `write_ram(base+0..3, …)` ×4 | `mem.set_skree_projectile(slot, y, x, hi)`（新增） |
| :56 | `write_wram(0x6AF4+x+13, 0x3A)` | `set_jump_dsplcmnt(0x3A)` |

### 3.5 框架/槽循环/表（framework 19 + tables 4 = 23 处）

**enemy/framework.rs**（cut=942，prod=19 = ram10+wram9）：

| 行号 | 调用 | 目标访问器 |
|---|---|---|
| :23 | `write_wram(0x6AF4+x+15, v&0xC0)` | `set_data1f(v&0xC0)` |
| :213 | `read_ram(e4)` | `mem.enemy(slot).is_hit()` |
| :256 | `write_ram(e4, 0)` | `set_is_hit(0)` |
| :434 | `read_ram(0x0049)` | `mem.scroll_dir()` |
| :524 | `write_ram(0x0400+px+0x0F, nd)` | `set_special_attribs(nd)` |
| :528 | `write_ram(0x0400+px+0x0F, prev&0xC0)` | `set_special_attribs(prev&0xC0)` |
| :533 | `read_wram(0x6AF4+px+0x0E)` | `mem.enemy(slot).enemy_type()` |
| :539 | `write_ram(0x0400+px+0x0C, …)` + `read_wram(0x6AF4+px)` | `set_prev_status(status_raw())` |
| :565 | `read_wram(ram_map::MISSILE_COUNT)` | `mem.missile_count()` |
| :569 | `write_wram(ram_map::MISSILE_COUNT, v)` | `mem.set_missile_count(v)` |
| :641 | `write_ram(MINI_BOSS_KILL_DELAY, area)` | `mem.set_mini_boss_kill_delay(area)`（新增） |
| :644 | `write_wram(STATUE_STATUS_BASE+y, y)` | `mem.set_statue_status_word(y-1, y)` |
| :655 | `write_wram(STATUE_STATUS_BASE, v)` | `mem.set_max_missiles(v)` |
| :716 | `write_wram(0x6AF4+px+14, facing_bit)` | `set_enemy_type(facing_bit)` |
| :820 | `write_wram(0x6AF4+x+13, 0)` | `set_jump_dsplcmnt(0)` |
| :822 | `write_ram(0x0400+x+10, 0)` | `set_data0a(0)` |
| :887 | `read_ram(0x0000)` | `mem.decide_anim_active()`（新增） |
| :888 | `read_ram(0x0001)` | `mem.decide_anim_resting()`（新增） |

**enemy/tables.rs**（cut=0，prod=4 = ram1+wram3）：

| 行号 | 调用 | 目标访问器 |
|---|---|---|
| :12 | `read_wram(0x6AF4+x+14)` | `mem.enemy(slot).enemy_type()` |
| :27 | `read_wram(ens_addr(x,ENS_F_TYPE))` | `mem.enemy(slot).enemy_type()` |
| :44 | `read_wram(0x6AF4+x+14)` | `mem.enemy(slot).enemy_type()` |
| :49 | `read_ram(0x0400+x+5)` | `mem.enemy(slot).data05()` |

### 3.6 状态面（state.rs 11 处 — 边界件）

**enemy/state.rs**（cut=764，prod=11 = ram6+wram5）：**全部是 `impl Enemy` / `impl EnsFace` 的字节原语**，是 Ens/EnsExtra 基址（`ENS_BASE=0x0400` / `ENS_EXTRA_BASE=0x6AF4`）的唯一定义处。**不迁、声明豁免**（平行 `world/object.rs`、`sound/state.rs`）。

明细：`:318` `read_wram(self.extra(ensx::ANIM_FRAME))` / `:324` `write_ram(self.main(off))` / `:329` `read_ram(self.main(off))` / `:334` `write_wram(self.extra(off))` / `:339` `read_wram(self.extra(off))` / `:372` `read_ram(self.main(0))` / `:375` `read_ram(self.main(1))` / `:431` `read_ram(0x0400+x+f)` / `:436` `write_ram(0x0400+x+f, v)` / `:441` `read_wram(0x6AF4+x+f)` / `:446` `write_wram(0x6AF4+x+f, v)`。

---

## §4 访问器面：最小新增集与落点策略

### 4.1 需新增的访问器（6 组 9 函数）

| 访问器 | 地址 | 方向 | asm 锚 | 生产消费点 | 落点 |
|---|---|---|---|---|---|
| `enemy82()` / `set_enemy82(v)` | `$82` | 读/写 | `constants_ram.asm:656`；prg7:11328/:11385 | prep.rs:114/:115/:121/:152/:160 | `frame/memory.rs` |
| `move_fail_kind()` | `$00` | 读 | `areas_common.asm:1004/:1010` | crawler.rs:129 | `frame/memory.rs` |
| `decide_anim_active()` / `set_decide_anim_active(v)` | `$00` | 读/写 | `sidehopper.asm:16` | framework.rs:887；sidehopper.rs:111/:148；waver.rs:51 | `frame/memory.rs` |
| `decide_anim_resting()` / `set_decide_anim_resting(v)` | `$01` | 读/写 | `sidehopper.asm:20` | framework.rs:888；sidehopper.rs:112/:149；waver.rs:52 | `frame/memory.rs` |
| `set_skree_projectile(slot, y, x, hi)` | `$A0-$AF` | 写 | `constants_ram.asm:737`；`skree.asm:41-48` | skree.rs:40-43 | `frame/memory.rs` |
| `set_mini_boss_kill_delay(v)` | `$0108` | 写 | `constants_ram.asm:831`；`prg7_engine.asm:6051` | framework.rs:641 | `frame/memory.rs` |

**`enemy82()` 命名注记**：沿用 asm 符号名 `Enemy82`（`constants_ram.asm:656`，`$82`），**语义未证（C 级）**——生产用法见 `prep.rs:114-115`（`inc Enemy82`）与 `:154/:160`（`+2`，bit1 置位）；**不得据此派生其它命名**。

### 4.1b 已有访问器（复用，无需新增）

| 访问器 | 地址 | 方向 | 现有位置 | 本批消费点 |
|---|---|---|---|---|
| `ctrl_shadow()` / `set_ctrl_shadow(v)` | `$FF` | 读/写 | `frame/memory.rs:743/:746` | prep.rs:42/:108 |
| `enemy_status_pre_ai()` / `set_enemy_status_pre_ai(v)` | `$81` | 读/写 | `frame/memory.rs:958/:954` | crawler.rs:57；skree.rs:13；slot_cycle.rs:41 |
| `flip_anim_index(left)` / `set_flip_anim_index(left, v)` | `$85/$86` | 读/写 | `frame/memory.rs:751/:754` | sidehopper.rs:91/:104-105；waver.rs:44-45 |
| `statue_status_word(idx)` / `set_statue_status_word(idx, v)` | `$687B/$687C` | 读/写 | `frame/memory.rs:1170/:1178` | framework.rs:644 |
| `missile_count()` / `set_missile_count(v)` | `$6879` | 读/写 | `frame/memory.rs:865/:868` | framework.rs:565/:569 |
| `max_missiles()` / `set_max_missiles(v)` | `$687A` | 读/写 | `frame/memory.rs:1809/:1816` | framework.rs:655 |
| `scroll_dir()` / `scroll_y()` / `scroll_x()` | `$49/$FC/$FD` | 读 | `frame/memory.rs:1472/:1453/:1470` | framework.rs:434；prep.rs:38 |

### 4.2 落点策略

**规则**：`enemy/` 在 `ARCH_COUPLING_DIRS` 内，新增访问器若放 `enemy/` 会造新 arch-coupling 点（lit/sym/direct 指纹只减不增，账本不能新增条目）。因此：

1. **Ens/EnsExtra 字段访问器**（`y()`/`data05()` 等）：**放 `enemy/state.rs` 的 `impl Enemy`**（体内调 `self.get/set/getx/setx`，新行不含 `read_ram` 调用表达式 ⇒ 不新增 raw_surface 点也不新增 arch-coupling 点）。
2. **全局/伪寄存器/临时量访问器**（`$81`/`$82`/`$00`/`$01`/`$85`/`$86`/`$FF`/`$A0-$AF`/`$0108`）：**放 `frame/memory.rs`**（不在 `ARCH_COUPLING_DIRS` 且 raw_surface 豁免；samus 批 §4 同款落点）。
3. **爆炸池边界**（explosion.rs 23 处）与**敌槽边界**（state.rs 11 处）：**保持原位、声明豁免**（平行 `sound/state.rs` / `world/object.rs`）。
   - **explosion.rs 豁免论证**：它是爆炸池**行为层唯一实现面**，自带 `expl`/`explx` 偏移模块（`explosion.rs:26/:40`），`impl Explosion` 全部走 `self.addr()`/`self.eaddr()` + `self.mem.read_`/`write_` 字节层，平行 `world/object.rs`（对象池基址/槽步长唯一定义处，EXEMPT 注释明写「等价 enemy/state.rs」）。参数是 `self.addr()`/`self.eaddr()` 变量 ⇒ 生产 arch-coupling 点 0。
   - **与 `memmap/object_slot_face.rs` 的关系（避免误判）**：该文件也有一份 `pub mod expl`（`object_slot_face.rs:132`），但它是**声明/编码层**——其模块头明写「行为零变化：**业务层仍是唯一读写路径**」（`object_slot_face.rs:30`），只做 typed 声明 + `nesmap` 登记 + `decode/encode` 往返互检，业务不经过它读写。因此爆炸池的**读写路径**仍唯一在 `enemy/explosion.rs`，豁免成立；若后续要退役爆炸池字节层，应让 `impl Explosion` 改走 `ObjectSlotFace`，那是独立批次，不在本批。
4. **state.rs 4 处字面量原语**（`:431/:436/:441/:446` 的 `0x0400`/`0x6AF4`）：改写为 `ENS_BASE`/`ENS_EXTRA_BASE` 常量（同址、行为不变）⇒ state 生产 arch 点 4→0，且是账本只减不增。

**否决的替代方案**：
- 把 34 处边界调用改成 `.ram[`/`.wram[` 直读 ⇒ 新增 direct 指纹 ⇒ arch-coupling 门禁必红（账本不能新增条目）⇒ **否决**。
- 搬到 `frame/memory.rs` 兼容辖 ⇒ 层序倒置 + 开「往兼容辖倒裸调用」的先例 ⇒ **不推荐**（写进 §7 备选）。

---

## §5 切分方案

### 5.1 229 处的构成

| 类别 | 数量 | 迁移方式 |
|---|---|---|
| 业务调用点（非边界文件） | **195** | 迁往 `mem.enemy(slot).<访问器>()` 或 `mem.<全局访问器>()` |
| 边界实现件（explosion.rs + state.rs） | **34** | 声明豁免（raw_surface EXEMPT），不迁 |
| **合计** | **229** | |

### 5.2 建议切分：一次迁完（参考 samus 五域一次迁完）

**理由**：
1. 195 处业务调用点分布在 9 个文件，但所有调用都是 Ens/EnsExtra 字段读写或全局暂存读写，**无跨文件依赖**（每个调用点独立）。
2. 新访问器集小（6 组 9 函数），全部放 `frame/memory.rs` 或 `enemy/state.rs`，不造新 arch-coupling 点。
3. 边界件豁免（34 处）是纯声明，不改代码，与业务迁移无依赖。
4. 参考 samus 批：五域一次迁完，arch-coupling 从 513→487（-26），无回退。

**若需拆分**：按 §3 子域顺序（3.1→3.2→3.4→3.5→3.6），每块迁完跑 `cargo test` + `raw_surface` 确认不回退。风险最高的是 3.2（motion.rs 54 处，`$0406` 三语义）和 3.4（sidehopper/waver 的 `$00/$01` 两名分域）。

### 5.3 每块依赖与风险

| 子域 | 依赖 | 风险 | 缓解 |
|---|---|---|---|
| 3.1 敌槽准备 | `frame/memory.rs` 新访问器（`enemy82`）+ 已有访问器（`ctrl_shadow`） | prep.rs test=0，需靠其他文件测试覆盖 | 迁移后跑全量 lib 测试 |
| 3.2 运动/重力 | `enemy/state.rs` 现成访问器 | `$0406` 三语义（movement_index vs speed_subpixel_y） | 逐点核对 asm 语义，不合并命名 |
| 3.3 爆炸 | 无（豁免） | 无 | 纯声明 |
| 3.4 具体敌人 | `frame/memory.rs` 新访问器（`decide_anim_*`/`move_fail_kind`/`skree_projectile`）+ 已有访问器（`flip_anim_index`） | `$00/$01` 两名分域（move_fail_kind vs decide_anim_active） | 分别暴露、不合并 |
| 3.5 框架/表 | `frame/memory.rs` 新访问器（`mini_boss_kill_delay`）+ 已有访问器（`statue_status_word`） | framework.rs :533/:539 一行两调用 | 拆成两行迁移 |
| 3.6 状态面 | 无（豁免） | state.rs 4 处字面量改写 | 同址改写，行为不变 |

---

## §6 验收判据

### 6.1 raw_surface

| 项 | 现值 | 目标 |
|---|---|---|
| 全局总数 | **760** | **531**（760 - 195 业务调用 - 34 边界豁免） |
| enemy 域 | **229** | **0**（195 迁完 + 34 豁免） |
| 文件数 | 31 | 20（enemy 11 文件全部退出账本） |

**EXEMPT 口径说明**：enemy 域 raw_surface=0 是 **EXEMPT 口径**（边界件豁免），非字面 grep 口径。`grep -rn "read_ram(\|write_ram(" crates/legacy-core/src/enemy/` 仍有 **34 处**（爆炸 23 + state 11），与计划表「该域调用数=0」的字面口径差异在此登记。

**命令**：`python3 tools/raw_surface.py` 应输出 `531/531 处 / 20 文件` 或更少。

### 6.2 arch-coupling

| 项 | 现值 | 目标 |
|---|---|---|
| enemy 域总数 | **252**（89 prod + 163 test） | **163**（0 prod + 163 test） |
| enemy prod | **89**（lit 80 + sym 9） | **0** |
| enemy test | **163**（lit 136 + sym 25 + direct 2） | **163**（不变） |

**构成**：89 prod = prep 36 + crawler 21 + framework 13 + skree 9 + state 4 + slot_cycle 3 + tables 3。迁 195 调用点移除 85（89-4 state 边界），state 字面量改写移除 4 ⇒ 0 prod。

**按文件 prod arch-coupling 点表与降幅**：

| 文件 | prod 点 | lit | sym | 迁完降幅 | 备注 |
|---|---|---|---|---|---|
| `prep.rs` | 36 | 29 | 7 | 36 | 全部迁移 |
| `crawler.rs` | 21 | 21 | 0 | 21 | 全部迁移 |
| `framework.rs` | 13 | 11 | 2 | 13 | 全部迁移 |
| `skree.rs` | 9 | 9 | 0 | 9 | 全部迁移 |
| `state.rs` | 4 | 4 | 0 | 4 | 字面量改写（`ENS_BASE`/`ENS_EXTRA_BASE`） |
| `slot_cycle.rs` | 3 | 3 | 0 | 3 | 全部迁移 |
| `tables.rs` | 3 | 3 | 0 | 3 | 全部迁移 |
| `motion.rs` | 0 | 0 | 0 | 0 | 参数是变量，不计数 |
| 其余 3 文件 | 0 | 0 | 0 | 0 | explosion/sidehopper/waver |
| **合计** | **89** | **80** | **9** | **89** | |

**命令**：`python3 gates/cli.py check` 的 arch-coupling 门应 PASS，且 enemy 域无新增指纹。

### 6.3 变异判据与 S2 实测结果

S2 已逐条构造变异、运行 `cargo test -p legacy-core --lib` 并记录（跑完逐条还原）。实测结果如下：

| # | 变异 | 契约点名的既有测试 | 实测 | 补的可构造测试 |
|---|---|---|---|---|
| 1 | `prep.rs:34` `y()`→`x_pos()` | `enemy_visibility_horz_nametable_and_edge_rules` | **绿**（横房分支不读 y） | `enemy_visibility_vertical_uses_y_axis_and_radius_x_quirk` **红** |
| 2 | `motion.rs:22` `set_data05(d\|0x20)`→`set_data05(d)` | `enemy_move_skips_when_data05_bit6_set` | **绿**（bit6 早退门不经 TriggerResting）；**但既有 `failed_down_with_data1f_40_triggers_resting` 也红** | `trigger_resting_sets_data05_bit5_and_clears_accel_y` **红** |
| 3 | `motion.rs:254` `movement_index()`→`delay()` | `enemy_move_skips_when_not_active` | **绿** | `delta_reads_movement_index_not_delay` **红** |
| 4 | `crawler.rs:82` `status_raw()`→`data05()` | `resting_exit_anim_beat_is_pre_ai_status` | **绿**（Resting 且 data05=0，两侧都 false） | `explode_status_takes_no_move_path` **红** |
| 5 | `framework.rs:533` `enemy_type()&0x0F`→`status_raw()&0x0F` | — | **不可构造**（`t` 恒 0..15） | 无（见 §7.2.4） |
| 6 | `sidehopper.rs:103` `status_raw()`→`data05()` | 点名 4 条 sidehopper 测试 | **全绿**（status=1 时两值都 ≠3） | `explode_status_skips_flip_after_displacement` **红** |
| 7 | `skree.rs:25` `data06()`→`delay()` | `landing_branch_still_runs_enemy_move_and_advances_delay` | **绿**（两分支都调 `update_enemy_common_anim_move`，delay 照样到 1） | `landing_branch_counts_down_jump_dsplcmnt` **红** |

**结论**：7 条中 **6 条在既有测试下不红**，故本批补 7 条可构造面测试（未改任何既有测试断言）；**#2 既有测试已红**（`failed_down_with_data1f_40_triggers_resting` 断言 `data05 & 0x20 == 0x20`，迁移 diff 未触及它），新增测试只是更直接的锁。第 5 条不可构造的根因见 §7.2.4。

### 6.4 lib / workspace / check / trace 读数

| 项 | 现值 | 要求 |
|---|---|---|
| `cargo test -p legacy-core --lib` | **1302 通过** | 全绿，新增测试 ≥ 6 条（覆盖变异判据） |
| `cargo test --workspace` | **1506 通过** | 全绿，`rust_test_count` 基线只升不降 |
| `python3 gates/cli.py check` | **PASS=25 / FAIL=0 / SKIP=3 / TOLERATED=1** | PASS，无新增 FAIL |
| `python3 gates/cli.py trace` | 26 条，1 失败记账容忍 | 不回退 |

### 6.5 L4 smoke 三案

| 案 | 现值（samus §7.4） | 要求 |
|---|---|---|
| `case-shootprobe-probe` | 4/0 | 不劣于迁移前 |
| `case-mechanism-door-transition` | 6/0 | 不劣于迁移前 |
| `case-leftwalk-probe` | 6/0 | 不劣于迁移前 |

---

## §7 风险与假设区

### 7.1 与计划表的偏差

1. **lead 数据「其余 20 个 enemy/*.rs 文件生产面为 0」**：实测 **23 个**（34 - 11 = 23）。差异 3 个文件，可能是 lead 计数时排除了某些文件。

2. **计划表「370 处」**：是 grep 行数（仅 ram、仅行数），不是生产面。实际生产面 = **229**（ram+wram）。

3. **测试面 388**：lead 数据正确（实测 388）。但注意测试面不在本批范围。

### 7.2 语义未完全证的项

1. **`$00` 移动失败种类 vs Decide 活动动画索引**：两个语义共用 `$00`，分别暴露为 `move_fail_kind()` 和 `decide_anim_active()`。asm 证据：`areas_common.asm:1004/:1010`（`sty $00` / `inc $00`）和 `sidehopper.asm:16`（`sta $00`）。两个语义的代码路径不重叠（crawler 用前者，sidehopper/waver 用后者），但同址共用是原版设计，需保持「分别暴露、不合并命名」。

2. **`$0406` 三语义**：`chunkyExplosionTimer` / `movementInstrIndex` / `speedSubPixelY` 三个语义名在 asm 中共用偏移 6。`ens::DATA06_ALIASES` 已登记三名，契约保持分别暴露。

3. **`$82` `Enemy82`**：语义未证，**C 级**（§4.1 已注记）。asm 符号本名 `Enemy82`（`constants_ram.asm:656`）；生产用法 `prep.rs:114-115`（`inc Enemy82`，不影响 carry）与 `:154/:160`（`+2`，bit1 置位）。不得据此派生其它命名。

4. **`enemy/framework.rs:533` 的 `enemy_type() & 0x0F` 掩码——已证实的移植偏差（A 级）**：asm `reference/seed/metroid.asm:11913-11917` 为 `LDY $6B02,X / LDA $977B,Y / ASL A / RTS`（**完整 type 字节索引**，无掩码；调用点 `bank07:DD18` 的 `AND #$20` 测的是 `ASL A` 后的原字节 bit4，与 Rust `flags & 0x10` 等价）。而 Rust 用 `& 0x0F` 把索引压到 0..15。生产里 type ≥16 确实存在（`pipe_bug_hole.rs:98` = 0xFF、`kraid.rs:209` PROJECTILE_TYPE、`ridley.rs:150` TYPE_RIDLEY_FIREBALL），且**五区表首 16 项并非全无 bit4**——Tourian（bank03 off `0xD78B`）idx 0/1 为 `0x50`（有 bit4），Brinstar/Norfair/Kraid/Ridley 首 16 项无。⇒ 该掩码会改变查表项，是**预存偏差**（`ebf90d54:533` 就已如此，`prep.rs:72/:152` 同款），非本批迁移引入。**处置**：登记为独立工卡（修=去掩码对齐 asm，需 TAS 回放差分验证），不在本批修；本批只登记。

### 7.3 写点不在本批的项

1. **`present_nes/enemy_sprite.rs` 4 处**：生产裸调用 `:54-57`（`ram_map::SCROLL_X/SCROLL_Y/SCROLL_DIR/IN_AREA`），属于 present_nes 域，不在本批 enemy/ 范围内。后续批次处理。

2. **`enemy/state.rs` 11 处边界原语**：本批声明豁免（raw_surface EXEMPT），但长期（S3/S4）应迁往 typed struct 字段（SlotState 已覆盖 EnsExtra 前 7 字节）。

3. **`enemy/explosion.rs` 23 处边界原语**：本批声明豁免，长期应迁往 typed struct 字段。

### 7.4 备选方案（不推荐）

**Option B**：把 34 处边界调用搬到 `frame/memory.rs` 兼容辖（`Manager::ens_read/ens_write` 等）。结果：raw_surface 760→531；arch-coupling 252→163；无 gate 变更；enemy/ grep raw = 0。**缺点**：层序倒置（enemy 字节原语放 frame），开「往兼容辖倒裸调用」的先例。

**Option C**：把 state.rs 11 处 raw → direct `.ram[`/`.wram[` 索引（镜像 samus/state.rs）。结果：arch-coupling enemy 252→178（新增 11 direct 指纹，移除 4 lit）。**缺点**：破坏 arch-coupling 棘轮（新 allowlist 条目不可能进），门禁必红。**否决**。

---

### 7.5 S2 实测读数（第 6 批完成态）

| 项 | 读数 |
|---|---|
| `cargo test -p legacy-core --lib` | **1314 passed / 0 failed**（迁移前 1302；+12 新测试） |
| `cargo test --workspace` | **1518 passed / 0 failed**（迁移前 1506） |
| `gates/cli.py check` | **PASS=25 / FAIL=0 / SKIP=3（visual-diff、l4、proof-checks）/ TOLERATED=1（trace-diff：26 条 1 失败 2 容忍，未回退）** |
| `gates/cli.py trace` | 26 条用例，1 失败=已 TOLERATED 的 `l3-samus-move3-oracle-determinism`（oracle 缓存载体缺损，预存） |
| `tools/raw_surface.py` | **531/531 处 / 20 文件**（迁移前 760/31；enemy 域 0；豁免 13 文件） |
| arch-coupling enemy 域 | **163 点**（迁移前 252；全仓 1388→1299 点、982→898 键；`arch_coupling_ledger_deltas`=0，只减不增、无新增指纹） |
| L4 smoke 三案 | `case-shootprobe-probe` **4/0**、`case-mechanism-door-transition` **6/0**、`case-leftwalk-probe` **6/0**（emu 腿回落复用 `shots/` 缓存，三 sha 锚校验通过；Rust 腿为当前 HEAD 新鲜运行） |

**偏差登记**：①契约 §6.3 的 6 条候选判据在既有测试下不红（#2 例外），已补 7 条可构造测试；②判据 #5 不可构造，根因是预存的 `&0x0F` 掩码偏差（§7.2.4），非本批引入；③L4 emu 腿自 #322 起结构性无法实跑，回落合法性由三 sha 锚保证（复核 D10 已核）。

---

## 附录：实测命令与输出

### A.1 raw_surface 全局

```
$ python3 tools/raw_surface.py
[PASS] raw-surface：裸字节面 760/760 处 / 31 文件（新文件不许接入、总量只减不增）
```

### A.2 enemy 域逐文件 prod/test

```
$ python3 - <<'EOF'
import re, pathlib
pat = re.compile(r'\b(?:read|write)_(?:ram|wram)\s*\(')
files = sorted(pathlib.Path('crates/legacy-core/src/enemy').glob('*.rs'))
tot_p = tot_t = 0
for f in files:
    txt = f.read_text()
    idx = txt.find('#[cfg(test)]\nmod ')
    if idx >= 0:
        prod_txt, test_txt = txt[:idx], txt[idx:]
    else:
        prod_txt, test_txt = txt, ''
    p = len(pat.findall(prod_txt))
    t = len(pat.findall(test_txt))
    tot_p += p; tot_t += t
    if p > 0 or t > 0:
        print(f"  {f.name:20s} prod={p:3d} test={t:3d}")
print(f"\nTOTAL prod={tot_p} test={tot_t}")
EOF
  ai_table.rs          prod=  0 test=  6
  crawler.rs           prod= 21 test=  8
  dragon.rs            prod=  0 test=  4
  en_projectile.rs     prod=  0 test=  4
  explosion.rs         prod= 23 test=  5
  framework.rs         prod= 19 test= 75
  kraid.rs             prod=  0 test=  3
  metroid.rs           prod=  0 test=  4
  motion.rs            prod= 54 test=109
  multiviola.rs        prod=  0 test=  4
  polyp.rs             prod=  0 test=  2
  prep.rs              prod= 57 test=  0
  rinka.rs             prod=  0 test=  3
  rio.rs               prod=  0 test= 12
  sidehopper.rs        prod= 19 test= 69
  skree.rs             prod= 13 test=  0
  slot_cycle.rs        prod=  3 test= 16
  squeept.rs           prod=  0 test=  9
  state.rs             prod= 11 test= 13
  swooper.rs           prod=  0 test= 11
  tables.rs            prod=  4 test=  0
  waver.rs             prod=  5 test= 20
  zebetite.rs          prod=  0 test= 11

TOTAL prod=229 test=388
```

### A.3 ram/wram 分列

```
PROD: {'prod_ram': 86, 'prod_wram': 71, 'prod_rwram': 40, 'prod_wwram': 32} total: 229
TEST: {'test_ram': 87, 'test_wram': 134, 'test_rwram': 66, 'test_wwram': 101} total: 388
```

### A.4 gates check

```
$ python3 gates/cli.py check
...
[PASS     ] arch-coupling  ... 基线 982 指纹 / 1388 点（HEAD），账本 982 指纹 / 1388 点，当前扫描 982 指纹 / 1388 点，无新增
...
[PASS     ] raw-surface  ... 裸字节面 760/760 处 / 31 文件（新文件不许接入、总量只减不增）
...
SUMMARY: PASS=25 FAIL=0 SKIP=3 TOLERATED=1
CHECK: PASS
```

### A.5 lib / workspace 测试

```
$ cargo test -p legacy-core --lib
test result: ok. 1302 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out

$ cargo test --workspace
total passed: 1506
```

### A.6 constants_ram.asm 关键锚

```
$ sed -n '85,124p' refs/m1disasm/SRC/constants_ram.asm
.struct En
    y                      db   ; +0
    x                      db   ; +1
    speedY                 db   ; +2
    speedX                 db   ; +3
    isHit                  db   ; +4
    data05                 db   ; +5
    chunkyExplosionTimer   .db  ; +6
    movementInstrIndex     .db  ; +7
    speedSubPixelY         db   ; +8
    speedSubPixelX         db   ; +9
    movementIndex          db   ; +10
    delay                  db   ; +11
    data0A                 db   ; +12
    health                 db   ; +13
    prevStatus             db   ; +14
    data0D                 db   ; +15
    weaponAction           db   ; +16
    specialAttribs         db   ; +17
.endst
```

```
$ sed -n '650,665p' refs/m1disasm/SRC/constants_ram.asm
    EnemyMovementPtr       .dw  ;$81
    EnemyStatusPreAI       db   ;$81     ;set to enemy status before enemy ai routine is run
    Enemy82                db   ;$82
    SpawnEnProjectile_AnimIndex dw ;$83
    SpawnEnProjectile_AnimTableIndex .db ;$85
    EnemyFlipAfterDisplacementAnimIndex dw ;$85
```

### 7.2.5 后续卡（本批未做，已登记）

| 项 | 现状 | 建议做法 | 为什么现在不做 |
|---|---|---|---|
| EXEMPT 盲区：`enemy/state.rs`、`enemy/explosion.rs` 内的新增非字面量 raw 对 raw_surface 与 arch-coupling 均不可见 | 两文件整体 skip（`tools/raw_surface.py:58`），现状 prod 调用数 11 / 23 | 给 EXEMPT 条目加**每文件上限**（`EXEMPT_CAP = {path: max_prod_calls}`），超限即 FAIL，把"整体豁免"变成"带棘轮的豁免" | 属门禁语义变更，须单独 commit + 基线影响说明；本批只登记 |
| `enemy/explosion.rs:211-212` 的 `anim_index()` 直接 `read_wram`，与同文件 `extra_read`/`extra_write` 风格不一致 | 功能等价 | 统一走 `extra_read` | 纯风格，不影响行为 |
