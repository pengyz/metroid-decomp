# OAM 影子页 `$0200-$02FF` 族盘点与 typed 面规格

> 任务 #421（`tsk_01M97MH019M1C1Q628ZEJ7`）。扫描树 `37cb7174`（本卡提交前的生产代码树；后续提交 `023b3bd0` 只改本文档）。
> 只读扫描：`analysis/verify/421/oam_scan.py` → `oam_scan.csv`（analysis 被 gitignore；复跑命令见 §1.3）。
> 结论先行：`$0200-$02FF` 的**存储真源**已 typed（`game-render-nes::OamShadow`），但**生产写面仍以裸地址为主**：20 个裸写调用、16 个 title 写队列、2 个 256B 清页循环；槽 0–63 没有固定身份，是按 `SpritePagePos` 顺序分配的临时槽。

## 0. 结论

- 页格式：64 槽 × 4 B = 256 B，字节序 `{Y, tileID, attributes, X}`；`Y` 是 PPU 的 `Y+1` 形（ROM `WriteSpriteRAM 07:DEE6` 写前 `dec SpriteRAM.0.y,x`，`refs/m1disasm/SRC/prg7_engine.asm:6319-6320`）。
- **存储真源已 typed，生产写面仍以裸地址为主**：`crates/game-render-nes/src/oam_shadow.rs:47` `OamShadow { page: [u8;0x100] }` 是唯一页；`OamEntry`（`:19-44`）是 4 B 槽视图；`memmap/raw.rs:61/100` 把字节读写拦截进 typed 页。但业务仍通过 `write_ram(0x0200+…)` 写页。
- 重扫口径（§1）后的生产面：**20 个裸写调用**（17 个纯写 + 2 个读改写 + 1 个 `frame/memory.rs:797` 适配层；业务 19）、**16 个 title 写队列 `push((0x02xx,..))`**、**2 个整页清循环**（各展开 256 次）、**6 个整页 `oam_shadow()` 视图**、**1 条 OAM DMA**。直接读独立调用 0，HUD 的读改写 2 处（`ui/hud.rs:57/61`）。
- 关键写面不是“4 个零散点”，而是：`present_nes/oam.rs:113-116` **每画一枚精灵写 4 字节**（热路径）、`ui/hud.rs` **12 个 OAM 写/RMW 语句**、`title/mod.rs` 的 16 个写队列 + 2 个 256 字节清页循环。Memory 退役下一步应优先搬 `present_nes/oam.rs` 与 `ui/hud.rs`。
- 测试面另有 **35 个裸读写**（9 写 + 26 读）与 **13 个页视图**；裸地址写法在测试里仍很顺手，迁移后应提供 typed 构造口。
- 槽 0–63 **不是玩家/敌人/武器的固定槽号**：`UpdateWorld 07:CB29` 每帧把 `SpritePagePos($5B)←0`，然后按固定件序顺序分配；件序见 §3。把“槽 0 是 Samus、槽 8 是敌人”之类的固定表写死会与 ROM 冲突。
- typed 面建议：**整页 `OamShadow` 保留（DMA 源不可拆）**；业务加窄口：
  1. `OamShadow::entry(slot)/set_entry(slot, OamEntry)`（已存在）用于 4 B 槽写；
  2. `OamPageWriter` 的 `clear_range/clear_from/write_slot` 用于清页、尾清、title 固定偏移；
  3. `ending_sprites` 的 attr 读改 `oam_shadow_entry(dst/4).attr` 或 `OamShadow::get(dst+2)`。
- DMA 源必须保持连续 256 B：`NMI` 头 `lda #>SpriteRAM / sta OAMDMA`（`07:C0D9` 头；Rust `frame/nmi.rs:24` `write_io(OAMDMA,0x02)`）；任何“按槽结构体数组”重排都会破坏 `$4014` 的一页拷贝语义。

## 1. 盘点口径与计数

### 1.1 扫描范围

- `crates/**/*.rs`，排除 `tests/`、`tests.rs`、`test_*.rs`、`#[cfg(test)] mod` 块、整行注释、`const` 定义。
- 直接面：`0x02xx`、`0x0200 + expr`、`0x0200u16 + expr`、`0x0200u16.wrapping_add(expr)`、HUD 局部地址变量 `ti/me`、`for a in 0x0200..0x0300`、`push((0x02xx,..))`。
- 分类：`direct_write`（纯写）、`direct_rmw`（同一语句读改写）、`queued_write`（title 写队列）、`range_clear`（整页清循环，按语句计数并注明展开 256）、`page_view`（`oam_shadow()`）、`dma`（`$4014`）。
- 测试面：同一脚本对 `#[cfg(test)]` 块做互补扫描；不把测试混入生产计数。

### 1.2 计数（统计树 `37cb7174`）

| 面 | 生产 | 测试 | 说明 |
|---|---:|---:|---|
| `direct_write` | 18 | 9 | 含 `frame/memory.rs:797` 适配写 1；业务纯写 17 |
| `direct_rmw` | 2 | 0 | `ui/hud.rs:57/61` 的 `write_ram(ti+2, read_ram(ti+2)+1)` |
| `direct_read`（独立） | 0 | 26 | 测试断言/观察 |
| `queued_write` | 16 | 0 | title/mod.rs 的 `(addr,val)` 队列（含 `$0260/$0270` 星槽） |
| `range_clear` | 2 | 0 | title/mod.rs:743/1590；每条展开 256 次 |
| `page_view` | 6 | 13 | 3 业务 + 3 oracle |
| `dma` | 1 | 1 | `frame/nmi.rs:24`；测试里 1 次 |
| **合计行** | **45** | **49** | 行数，不是执行次数 |

补充：业务裸写调用合计 **19**（18 纯写 + 2 RMW 中的写；再扣掉 1 个适配层，纯业务 19 次写调用）＋`frame/memory.rs:797` 适配 1 次。100% 的 OAM 字节写入最终都由 `raw.rs:100` 落到 `OamShadow`，但调用面仍是裸地址——这就是“存储真源 typed、写面未 typed”。

### 1.3 复跑

```bash
python3 analysis/verify/421/oam_scan.py
# 输出 analysis/verify/421/oam_scan.csv / summary.txt

rg -n '0x0200u16|0x020[0-3]|x_sprite|\bti\b|\bme\b' crates/legacy-core/src --glob '!**/tests.rs'
rg -n 'oam_shadow\(\)|OAMDMA|0x4014' crates/legacy-core/src crates/game-render-nes/src --glob '!**/tests.rs'
```

## 2. 直接面清单（生产代码）

### 2.1 裸写 / 读改写（20 个写调用）与 1 个页读

| # | 文件:行 | 类 | 语义 | 迁移口 |
|---|---|---|---|---|
| 1–4 | `crates/legacy-core/src/present_nes/oam.rs:113-116` | 写×4 | `draw_sprite_stream` 每枚精灵写 y/tile/attr/x（热路径） | `oam_shadow_entry(slot).set` / `write_slot` |
| 5 | `crates/legacy-core/src/ui/hud.rs:20` | 写 | HUD 字模 tile 字节 | `OamPageWriter` |
| 6 | `crates/legacy-core/src/ui/hud.rs:36` | 写 | HUD Y 行 | 同上 |
| 7 | `crates/legacy-core/src/ui/hud.rs:56` | 写 | 导弹/能量 “TI” tile | 同上 |
| 8–9 | `crates/legacy-core/src/ui/hud.rs:57/61` | RMW | “TI/ME” attr 自增 | `entry(slot).attr = …` |
| 10 | `crates/legacy-core/src/ui/hud.rs:60` | 写 | “ME” tile | `OamPageWriter` |
| 11 | `crates/legacy-core/src/ui/hud.rs:75/78` | 写 | 罐子空槽 X 字节 `$FF` | 同上 |
| 12–15 | `crates/legacy-core/src/ui/hud.rs:98-101` | 写×4 | 罐子四元组 | `write_slot` |
| 16 | `crates/legacy-core/src/frame/boot.rs:149` | 写 | C1A3 清页 `$F0` | `clear_range(0,0x100,0xF0)` |
| 17 | `crates/legacy-core/src/world/update.rs:162` | 写 | UpdateWorld 尾清 `$F4` | `clear_from(pos,0xF4)` |
| 18 | `crates/legacy-core/src/title/bridge.rs:241` | 写 | title 星槽清 `$F4` | `clear_range(start,len,0xF4)` |
| 19 | `crates/legacy-core/src/frame/memory.rs:797` | 写 | `OamShadow::set_byte` 适配 | 保留（适配层，不是业务） |
| 20 | `crates/legacy-core/src/title/ending_sprites.rs:67` | 页读 attr | 结局精灵换色读 attr | `entry(dst/4).attr` / `get(dst+2)` |

> 行数口径：第3行 `57/61`、第11行 `75/78`、第12–15行 `98-101` 是同一语义的相邻写点，表中合并；脚本 CSV 逐行展开。

### 2.2 title 写队列与整页清（不是 `write_ram`，但仍是 OAM 写）

| 文件:行 | 形状 | 说明 |
|---|---|---|
| `crates/legacy-core/src/title/mod.rs:165` | `sprite_copy.push((0x0260 + y, …))` | 星精灵拷贝到 `$0260-$02FF` |
| `crates/legacy-core/src/title/mod.rs:647-650` | `push((0x0200..0x0203, …))` | 标题波浪首枚精灵四元组 |
| `crates/legacy-core/src/title/mod.rs:693` | `w.push((0x0270 + y, …))` | 结局星槽 `$0270-$030B` 写队列 |
| `crates/legacy-core/src/title/mod.rs:754/1597` | `e.push((0x0260 + i, …))` | 星槽 Y 递减写队列 |
| `crates/legacy-core/src/title/mod.rs:1688-1692` | `push((0x0204..0x0207, …))` | 密码光标 |
| `crates/legacy-core/src/title/mod.rs:1723-1726` | `push((0x0208..0x020B, …))` | 字符选择光标 |
| `crates/legacy-core/src/title/mod.rs:743` | `for a in 0x0200..0x0300` | EraseAllSprites，展开 256 B |
| `crates/legacy-core/src/title/mod.rs:1590` | 同上 | 密码路径 EraseAllSprites，展开 256 B |

这些走 `MenuOutcome.writes` / `Vec<(u16,u8)>` 队列，最终由调用方写 `$0200`；在“Memory 退役”口径里它们是**未 typed 的写请求**，不能因为不出现 `write_ram` 就漏掉。

### 2.3 整页视图与 DMA

| 位点 | 作用 |
|---|---|
| `frame/engine.rs:117` | 渲染消费整页 |
| `title/ending_sprites.rs:67` | 读 attr（见 §2.1 第20行） |
| `present_nes/oam_shadow.rs:82` | wrapper `oam_shadow()` |
| `game-oracle/render-dump.rs:94`、`rust_screenshot.rs:468/665` | oracle 截图/RAM 投影 |
| `frame/nmi.rs:24` | `write_io(OAMDMA,0x02)` 整页→硬件 OAM |

- **没有“单槽语义写已经在 `present_nes/oam.rs` 走 OamShadow”这回事**：`present_nes/oam.rs:113-116` 的调用面就是裸 `write_ram`，只是被 `raw.rs:100` 拦截进 typed 页。存储真源 typed ≠ 写面 typed。
- `frame/memory.rs:797` 是 `write_ram` 的适配层，必须保留；它不是业务直读。

## 3. 槽语义：0–63 不是固定身份

### 3.1 ROM 分配器（A）

`UpdateWorld 07:CB29`（`refs/m1disasm/SRC/prg7_engine.asm:2494-2520`）：

1. `ldx #$00 / stx SpritePagePos`（`$5B←0`）；
2. 按固定件序调用：
   `UpdateAllEnemies` → `UpdateSamusProjectiles` → `UpdateSamus` → `AreaRoutine` → `UpdateElevator` → `UpdateAllStatues` → `UpdateAllEnemyExplosions` → `UpdateAllMellows` → `UpdateAllEnProjectiles` → `UpdateAllSkreeProjectiles` → `SamusEnterDoor` → `UpdateAllDoors` → `UpdateAllTileBlasts` → `CollisionDetection` → `DisplayHUD` → `UpdateAllPipeBugHoles` → `CheckMissileToggle` → `UpdateAllPowerUps` → `UpdateTourianItems`；
3. 末尾 `ldx SpritePagePos / lda #$F4 / @loop: sta SpriteRAM.0.y,x / jsr Xplus4 / bne @loop`（`07:CB6A`）把剩余槽的 **Y 字节**填 `$F4`（其余字节不动）。

因此：
- 每个件画多少精灵，决定下一件的起始槽；**同一件在不同帧的槽区间会变**。
- 槽的“用途”是**帧内区间**，不是固定槽号；只有首件从槽 0 开始，后续是游标。
- 尾清只写 Y 字节（每 4 B 的 `+0`），不是整槽清零；`$F4` 是“空槽”哨兵。

### 3.2 实测示例（Rust，`$2D=199` 的 UpdateWorld 片段）

在临时 worktree `/tmp/oam421` 的 `world/update.rs` 每个顶层件后打点 `$5B`（仓库零改动）得到：

| 槽区间（`$5B` 字节/4） | 件 | 槽数 |
|---|---|---:|
| 0–7 | UpdateAllEnemies | 8 |
| 8–15 | UpdateSamus（`sp` 0x20→0x40；弹件本帧 0） | 8 |
| 16–25 | DisplayHUD（0x40→0x68） | 10 |
| 26–63 | 尾清 `$F4`（0x68→0x100） | 38 |

这是**一帧**的分布，不是固定表；换帧/换区/有爆炸时会变。它证明“用途=顺序区间”而不是“槽号=用途”。

### 3.3 固定偏移只在 title/intro 面（A）

title/结局的精灵表用**固定字节偏移**，不是 gameplay 的 `SpritePagePos` 分配：

- `SpriteRAM.4` = `$0210`（WriteIntroSprite / 星火），`title/state.rs:216-238`；
- `SpriteRAM.8` = `$0220`（结局波表），`title/ending_sprites.rs:7-11`；
- `SpriteRAM.12` = `$0230`（结局 Samus），`title/ending_sprites.rs:17-26`；
- `SpriteRAM.24` = `$0260`（星槽起始），`title/state.rs:130`。

这些固定偏移只能由 title 侧的窄视图使用；不要把它们当成 gameplay 的槽 4/8/12/24。

## 4. typed 面建议（可执行）

### 4.1 必须保留页

```rust
// game-render-nes（已是现状）
pub struct OamShadow { page: [u8; 0x100] }
impl OamShadow {
    pub fn page(&self) -> &[u8; 0x100];       // DMA 源
    pub fn entry(&self, slot: usize) -> OamEntry;
    pub fn set_entry(&mut self, slot: usize, e: OamEntry);
    pub fn get(&self, off: usize) -> u8;      // 0xFF 回绕
    pub fn set(&mut self, off: usize, v: u8);
}
```

### 4.2 新增窄口（建议，不在本卡实现）

```rust
impl OamShadow {
    /// 范围清（boot $F0 整页 / title 星槽 $F4 / gameplay 尾清）。
    pub fn clear_range(&mut self, start: usize, len: usize, fill: u8);
    /// 从字节偏移起按 4 B 步进填 Y（UpdateWorld 尾清）。
    pub fn clear_from(&mut self, pos: usize, fill: u8);
    /// 单槽写（业务单枚精灵）。
    pub fn write_slot(&mut self, slot: usize, e: OamEntry);
}
```

- `Manager` 侧只暴露 `oam_shadow()` 与 `oam_shadow_entry()`（现状）；`write_ram(0x0200..)` 继续走 `memmap/raw.rs` 的适配。
- 业务侧不要再新增 `oam_shadow()[...]` 直读；需要 attr 时用 `entry` 或 `get`。
- DSM/DMA 源不允许改成 `Vec<OamEntry>` 或 `[OamEntry;64]`：`$4014` 读的是连续 256 B。

### 4.3 边界草图

```
present-nes: OamShadow (256B page) + OamEntry
legacy-core:   OamShadow 适配 (NesMapped, Manager::oam_shadow)
title:       固定偏移窄视图 (SpriteRAM.4/8/12/24)
gameplay:    只用 SpritePagePos 分配，不按固定槽号
DMA:         只有 frame/nmi write_io(OAMDMA,0x02)
```

## 5. 迁移影响（现有 4+1 点）

| 改动 | 影响面 | 最小验证 |
|---|---|---|
| `world/update.rs:162` 尾清改 `clear_from` | TAS 不比较 OAM；L4 像素可能受影响（尾清 `$F4` 进入渲染） | `parity_guard.py`：TAS f467/$0405/5B、L4 172/22/150/0 |
| `frame/boot.rs:149` 清页改 `clear_range(0,0x100,0xF0)` | boot f1 的 OAM 全 `F0`；L4 boot/标题 | 同上 + `frame/boot.rs` 现有 `c1a3` 测试 |
| `title/bridge.rs:241` 星槽清改 `clear_range` | title 星图；L4 title | L4 对比 `case-title`/`case-intro` |
| `ending_sprites.rs:67` attr 读改 `entry/get` | 结局换色；L4 ending | L4 对比 `ending` case + 单元测试 |
| `memory.rs:797` 保留 | 适配层；不改 | `cargo test` + parity |

**TAS 首分歧口径**：当前 TAS 对比面是 `$0400-$04FF`（OAM `$0200-$02FF` 不在内），所以 OAM typed 化不应改变 TAS 5B；L4 逐像素会受清页/attr 读影响，必须逐格确认。

## 6. 假设与 `_todo_` 清单

| 项 | 现状 | 缺什么 | 升级观测 |
|---|---|---|---|
| gameplay 每个件的槽数 | §3.2 只测一帧 `$2D=199` | 多帧/多区分布 | 在 `/tmp/oam421` 打点跑 100/500/1000 帧，记录每件 `$5B` 区间；对拍 L4 不因区间表变化 |
| title 固定偏移的完整范围 | 只列 `.4/.8/.12/.24` | 星表 `.0-.23` 的边界与重叠 | 读 `IntroStarSprite`/`IntroSprs` 结构（`constants_ram.asm:850/1308`）与 `DisplayIntroStars` 写链 |
| `$F4` 尾清是否清到页尾 | ROM `@loop` 从 `$5B` 到 `$FF`（`bne` 回绕） | 无（A） | 现有 `frame/boot.rs`/`world/update.rs` 测试 |
| 槽属性语义（attr bit） | 硬件 OAM attr：palette/flip/priority（A） | 业务对 attr bit 的使用清单 | `read_io`/render 消费者逐条列；不在本卡范围 |

## 7. 边界

- 本卡只写 `docs/spec/oam-shadow-face.md` 与 `analysis/verify/421/` 只读产物；`crates/` 零改动。
- 不实现 §4.2 窄口；不重排 OAM 页；不改 NMI DMA 时序；不改 TAS 判等面。
- `analysis/` 被 `.gitignore` 忽略；扫描脚本与复跑命令已内嵌本文。

## 8. 复跑与证据

```bash
python3 analysis/verify/421/oam_scan.py
sha256sum analysis/verify/421/oam_scan.csv analysis/verify/421/summary.txt
python3 gates/cli.py check   # 目标 PASS=25/FAIL=0/SKIP=3/TOLERATED=1
```

本卡证据：
- `analysis/verify/421/oam_scan.py`（脚本）
- `analysis/verify/421/oam_scan.csv`（生产 45 行 / 测试 49 行，逐行 scope+kind）
- `analysis/verify/421/summary.txt`
- `/tmp/oam421.log`（临时打点 `[OAM] fc=199 ...`，不入库；仓库零改动）
