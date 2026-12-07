# OAM 影子页 `$0200-$02FF` 族盘点与 typed 面规格

> 任务 #421（`tsk_01M97MH019M1C1Q628ZEJ7`）。统计树 `37cb7174`（当前 HEAD，工作树干净）。
> 只读扫描：`analysis/verify/421/oam_scan.py` → `oam_scan.csv`（analysis 被 gitignore；复跑命令见 §1.3）。
> 结论先行：`$0200-$02FF` 已经是 typed 真源（`game-present-nes::OamShadow`）。剩余裸面只有 4 个生产写点和 1 个生产整页读点；槽 0–63 **没有固定身份**，是按 `SpritePagePos` 顺序分配的临时槽。

## 0. 结论

- 页格式：64 槽 × 4 B = 256 B，字节序 `{Y, tileID, attributes, X}`；`Y` 是 PPU 的 `Y+1` 形（ROM `WriteSpriteRAM 07:DEE6` 写前 `dec SpriteRAM.0.y,x`，`refs/m1disasm/SRC/prg7_engine.asm:6319-6320`）。
- 真源：`crates/game-present-nes/src/oam_shadow.rs:47` `OamShadow { page: [u8;0x100] }`；`OamEntry`（`:19-44`）只是 4 B 槽视图，`page()` 仍是 DMA 源。`game-core` 侧 `present_nes/oam_shadow.rs` 只做 `NesMapped` 投影（`$0200-$02FF` 一段 Owner）与 `Manager::oam_shadow()` 取页。
- 生产代码对页内地址的**直接字面量** `read_ram/write_ram` 共 **4 次写 / 0 次读 / 4 文件**（§2）。另有 1 个生产整页读点（`title/ending_sprites.rs:67` 取 attr）和 1 条 DMA 写（`frame/nmi.rs:24`）。
- 测试里还有 **35 次**直接字面量（26 读 + 9 写）；它们不是业务面，但说明裸地址写法仍是最顺手的测试手法。
- 槽 0–63 **不是玩家/敌人/武器的固定槽号**：`UpdateWorld 07:CB29` 每帧把 `SpritePagePos($5B)←0`，然后按固定件序顺序分配；件序见 §3。把“槽 0 是 Samus、槽 8 是敌人”之类的固定表写死会与 ROM 冲突。
- typed 面建议：**整页 `OamShadow` 保留（DMA 源不可拆）**；业务只加两个窄口：
  1. `OamShadow::entry(slot)/set_entry(slot, OamEntry)` 的槽视图（已存在）；
  2. 一个 `OamPageWriter` 的**范围清页/单槽写**口（`clear_range(start,len,fill)`、`write_slot(slot, OamEntry)`），用于替换 §2 的 4 个写点和 title 固定偏移写。
  3. `ending_sprites` 的 attr 读改成 `oam_shadow_entry(dst/4).attr` 或 `OamShadow::get(dst+2)`（如果 `dst` 不保证 4 对齐，用字节 `get`）。
- DMA 源必须保持连续 256 B：`NMI` 头 `lda #>SpriteRAM / sta OAMDMA`（`07:C0D9` 头；Rust `frame/nmi.rs:24` `write_io(OAMDMA,0x02)`）；任何“按槽结构体数组”重排都会破坏 `$4014` 的一页拷贝语义。

## 1. 盘点口径与计数

### 1.1 扫描范围

- `crates/**/*.rs`，排除 `tests/`、`tests.rs`、`test_*.rs`、`#[cfg(test)] mod` 块、整行注释。
- 直接面：`read_ram/write_ram(0x02xx)`、`ram()[0x2xx]` 字面量；`0x0200 + expr` 也计入（它确实是页内写）。
- DMA：`write_io(OAMDMA,0x02)` 与 `0x4014` 常量。
- 页视图：`oam_shadow()` 整页取用；`oam_shadow_entry()`/`OamEntry` 单槽视图。

### 1.2 计数（统计树 `37cb7174`，生产面）

| 面 | 次数 | 文件 |
|---|---:|---|
| 直接写 | 4 | `frame/boot.rs:149`、`world/update.rs:162`、`title/bridge.rs:241`、`frame/memory.rs:797` |
| 直接读 | 0 | — |
| 整页视图 `oam_shadow()` | 6（3 业务 + 3 oracle） | `frame/engine.rs:114`、`title/ending_sprites.rs:67`、`present_nes/oam_shadow.rs:82`（wrapper）、`game-oracle/render-dump.rs:94`、`game-oracle/rust_screenshot.rs:468/665` |
| DMA 写 | 1/frame | `frame/nmi.rs:24` |
| OAM 页 typed 适配 | 2 | `memmap/raw.rs:61/100`（读/写拦截到 `OamShadow`） |

补充：测试面直接字面量 **35 次**（26 读 + 9 写），全仓直接字面量合计 **39 次**（生产 4 + 测试 35）。测试不是本卡迁移目标；迁移后用 typed 测试构造可减少这部分。

### 1.3 复跑

```bash
python3 analysis/verify/421/oam_scan.py
# 输出 analysis/verify/421/oam_scan.csv / summary.txt

rg -n '(read|write)_(ram|wram)\(\s*0x0?02[0-9A-Fa-f]{2}' crates --glob '!**/tests.rs' --glob '!**/test_*'
rg -n 'oam_shadow\(\)|OAMDMA|0x4014' crates/game-core/src crates/game-present-nes/src --glob '!**/tests.rs'
```

## 2. 直接面清单（生产代码）

| # | 文件:行 | 读/写 | 语义 | 迁移口 |
|---|---|---|---|---|
| 1 | `crates/game-core/src/frame/boot.rs:149` | 写 | C1A3 清 OAM 页：`SpriteRAM[x]←$F0`（boot 清页；不是 `$F4` 尾清） | `oam_clear_range(0, 0x100, 0xF0)` |
| 2 | `crates/game-core/src/world/update.rs:162` | 写 | `UpdateWorld` 尾清：从 `SpritePagePos` 起每 4 B 写 `$F4` 到页尾（`07:CB6A`） | `oam_clear_from(pos, 0xF4)` |
| 3 | `crates/game-core/src/title/bridge.rs:241` | 写 | title 星槽清：`$0200+i` 填 `$F4`（`IntroStarSprite` / 星槽范围） | `oam_clear_range(start,len,0xF4)`；title 固定偏移保留在 title 视图 |
| 4 | `crates/game-core/src/frame/memory.rs:797` | 写 | `OamShadow::set_byte` 的字节适配（`write_ram` 进 typed 页的唯一入口） | 保留；它是适配层，不是业务 |
| 5 | `crates/game-core/src/title/ending_sprites.rs:67` | 读 | `mem.oam_shadow()[dst+2]` 读 attr（结局精灵换色） | `oam_shadow_entry(dst/4).attr` 或 `OamShadow::get(dst+2)` |

- 4 个写点都是**页清/范围清**，没有“单槽语义写”；单槽写已经在 `present_nes/oam.rs` 走 `OamShadow`（`anim_draw_object` 等）。
- 1 个读点只读 attr 字节，不依赖整页结构；改成槽视图不改变像素，只改变取数口。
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
// game-present-nes（已是现状）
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
game-core:   OamShadow 适配 (NesMapped, Manager::oam_shadow)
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
- `analysis/verify/421/oam_scan.csv`（19 行：4 直接写 + 2 DMA/常量 + 6 页视图/定义 + 7 typed 探针）
- `analysis/verify/421/summary.txt`
- `/tmp/oam421.log`（临时打点 `[OAM] fc=199 ...`，不入库；仓库零改动）
