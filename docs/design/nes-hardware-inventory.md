# NES 硬件概念全仓盘点：落点、消费者与归属建议

> 任务：#417（`tsk_01M972BEX9ESN2FRA524WC`）。统计树：`f0abed64`（干净 HEAD）。
> 只读扫描脚本：`analysis/verify/417/inventory.py`；原始命中 `inventory.json` / `inventory.tsv`（`analysis/` 被 gitignore，脚本与产物可本地复跑，本文件内嵌全部结论）。
> 范围：`crates/` 生产代码（`*.rs`）；排除 `target/`、`tests.rs`/`test_*.rs`、所有 `#[cfg(test)]` 块，并以 `//` 开头的整行注释不计。
> 口径见 §1：这是「词面 + 地址面」的机械清单，不是「所有硬件字节都只出现一次」的完备证明。

> 【2026-12-31 更正：去 NES 保真 + Task 6 门禁退役】本文硬件迁移表与 `parity_guard.py` 最小验证列成于保真期；L4/TAS 现仅作历史取证，不作验收门。

## 0. 结论（先看这张表）

| # | 概念 | 命中 | 文件 | 主要落点（文件:行） | 主要消费者（文件:行） | 建议归属 |
|---|---|---|---|---|---|---|
| 1 | PPU 寄存器/页 | 257 | 41 | `frame/nmi.rs:23`、`frame/memory.rs:17`、`present_nes/ppu.rs:18` | `world/room_draw.rs:22`、`title/mod.rs:260`、`enemy/pipe_bug_hole.rs:125` | **present-nes**（game 只留影子） |
| 2 | OAM/扫描线 | 112 | 30 | `game-render-nes/src/oam_shadow.rs:9`、`present_nes/oam_shadow.rs:7` | `world/elevator.rs:110`、`weapon/projectile.rs:281` | **present-nes + present** |
| 3 | CHR/图案表 | 20 | 7 | `present_nes/render.rs:180`、`present_nes/ppu.rs:56` | `state.rs:225`、`title/gfx.rs:63` | **present-nes**（数据）/ contract（tile 偏移） |
| 4 | 调色板 | 223 | 35 | `present_nes/render.rs:194`、`world/room_draw.rs:122` | `title/mod.rs:147`、`enemy/mother_brain.rs:22`、`frame/nmi.rs:46` | **contract 表 + domain 选择 + present-nes 硬件槽** |
| 5 | NMI/IRQ | 56 | 25 | `frame/nmi.rs:56`、`frame/memory.rs:18` | `world/room_load.rs:121`、`title/bridge.rs:1831` | **present-nes 信号 + game 调度** |
| 6 | APU/声道 | 422 | 25 | `sound/mod.rs:37`、`memmap/sound_ram_face.rs:68`、`game-platform/src/apu.rs:249` | `frame/nmi.rs:228`、`sound/hook.rs:308` | **platform（芯片）/ subsystem（事件）** |
| 7 | nametable/attribute | 96 | 22 | `present_nes/render.rs:41`、`present_nes/ppu.rs:67` | `world/camera/scroll.rs:139`、`title/bridge.rs:294`、`world/room_load.rs:78` | **present-nes** |
| 8 | 滚动 | 379 | 39 | `world/camera/scroll.rs:92`、`samus/physics.rs:78` | `enemy/motion.rs:42`、`frame/memory.rs:25`、`ending/credits.rs:35` | **domain（语义）/ present-nes（PPUSCROLL）** |
| 9 | MMIO/mapper | 41 | 12 | `frame/boot.rs:27`、`memmap/zero_page_face.rs:80` | `present_nes/gfx.rs:214`、`game-data/src/extract.rs:258` | **platform/present-nes 银行控制器** |

- 十个概念都至少有一个**跨模块消费者**；没有「消费者为 0」的整概念。最接近单层自用的是 MMIO/mapper：12 个文件全部在 `frame/boot.rs`、`memmap`、`game-data`、`present_nes/gfx`，没有玩法子系统消费者。
- 耦合最大的四个：**PPU 寄存器（41 文件/257 命中）→ 滚动（39/379）→ 调色板（35/223）→ OAM（30/112）**；APU 命中最多（422）但集中在 `sound/` 与 `memmap/sound_ram_face.rs`，跨层文件少。
- 当前最明显的层错位：`state.rs` 的 `RenderState`（CHR/nametable/PPUADDR）在 game 层；`world/*`、`title/*`、`sound/*` 直接写 `$2006/$2007/$2000/$2001/$4011`。

## 1. 方法与口径

### 1.1 扫描

- 脚本：`analysis/verify/417/inventory.py`。
- 每个概念一个「词面 + 地址面」正则，按行命中；命中数计行，不按符号去重。
- 排除：`target/`、`tests.rs`/`test_*.rs`/`tests/`、每个 `#[cfg(test)]` 项整块、整行 `//`/`///` 注释。
- 不剥行尾注释与字符串：例如 `"PPUCTRL"` 字符串仍会命中；这是**上界**，不是纯代码读数。
- 统计树固定为 `f0abed64`；当前工作树若有他人改动，不复用其计数。

复跑：

```bash
python3 analysis/verify/417/inventory.py
# 输出 analysis/verify/417/inventory.json / inventory.tsv
```

### 1.2 概念正则（可复核）

| 概念 | 正则要点 |
|---|---|
| PPU | `PPUCTRL/PPUMASK/PPUSTATUS/OAMADDR/OAMDMA/PPUSCROLL/PPUADDR/PPUDATA`、`0x2000-0x2007` |
| OAM/扫描线 | `OAM/OamShadow/OamEntry/oam_/scanline` |
| CHR | `CHR/chr/chr_/pattern table/PatternTable` |
| 调色板 | `palette`、`0x3Fxx` |
| NMI/IRQ | `NMI/nmi/IRQ/irq/0x2000/0x2001` |
| APU | `APU/apu/0x4000-0x4017/4015/4017/Pulse/Triangle/Noise/DMC` |
| nametable | `nametable/NameTable/attribute/AttributeTable/0x2006/0x2007/0x23C0` |
| 滚动 | `scroll`（大小写不敏感） |
| MMIO/mapper | `mapper/MMC1/MMIO/0x8000` |

### 1.3 限制

- 正则会把注释/字符串/数据表里的概念词计入；它适合排优先级，不替代逐函数调用图。
- 「消费者」定义为**该概念命中所在文件**，不是严格数据流；本文件对每个概念给出 3–5 个代表消费者，全部命中文件见 `inventory.json`。
- 同一行可能同时命中多个概念（如 `0x2006` 同时算 PPU/nametable），各表独立计数，**不可相加当唯一站点数**。

## 2. 逐概念：落点、消费者、放错会怎样

### 2.1 PPU 寄存器/页（257 命中 / 41 文件）

**落点**（主要写/建模面）：
- `crates/legacy-core/src/present_nes/ppu.rs:18` `write_ppuaddr`、`:60` `0x2000..=0x2FFF` 映射
- `crates/legacy-core/src/present_nes/render.rs:38` `clear_name_table(..., ppuctrl)`
- `crates/legacy-core/src/frame/memory.rs:17-27` `write_io` 解 `$2000/$2001/$2005/$2006/$2007`
- `crates/legacy-core/src/frame/nmi.rs:23-24` OAMADDR/OAMDMA
- `crates/legacy-core/src/frame/boot.rs:33-35` PPU_SCROLL/PPU_CTRL

**消费者**（按层）：
- subsystem：`world/room_draw.rs:22`（`get_name_table_at_scroll_dir(ppuctrl, scroll_dir)`）、`world/room_load.rs:78`（写 `$2006`）
- subsystem：`title/mod.rs:260`（`ppuctrl` 字段）、`title/bridge.rs:80`
- domain：`enemy/pipe_bug_hole.rs:125`（`mem.ppuctrl_zp()` / `:128` 异或 bit0）
- game：`frame/memory.rs:18`（NMI enable 位）

**建议（PPU）**：`present-nes` 拥有 `$2000-$2007` 的寄存器对象（读/写锁存、PPUADDR 翻页），game 只持有 CPU 侧影子（`PPUCTRL_ZP/PPUMASK_ZP` 是 RAM 契约，不是硬件端口）。
**放错会怎样（PPU）**：业务模块直接写 `$2006` 会把 VRAM 地址锁存器状态散到多个 tick/模块；任何人插入一次写就会破坏后续 nametable 写序（L4 表现为整屏错位，TAS 表现为首分歧无定位点）。

### 2.2 OAM/扫描线（112 命中 / 30 文件）

**落点（PPU）**：
- `crates/game-render-nes/src/oam_shadow.rs:9` `OAM_BASE=0x0200`、`:19` `OamEntry`
- `crates/legacy-core/src/present_nes/oam_shadow.rs:7` 再导出 + `:11` `NesMapped`
- `crates/legacy-core/src/present_nes/render.rs:245` `oam: &[u8]` → `FrameBuffer`
- `crates/legacy-core/src/state.rs:123` `oam: OamShadow` 字段

**消费者（PPU）**：
- subsystem：`world/elevator.rs:110` `render::oam::obj_draw_frame`、`:251` `anim_draw_object`
- subsystem：`weapon/projectile.rs:281` `anim_draw_object`（子弹绘制）
- game：`frame/memory.rs:405` OAM 页导入
- 工具/对拍：`game-oracle/src/bin/rust_screenshot.rs:467` 导出 OAM
- **扫描线**：`frame/nmi.rs:499` 是唯一 6 次命中（`sprites/scanline` 预算），没有玩法侧消费者。

**建议（OAM）**：`OamShadow`/`OamEntry` 留 `present-nes`；`present` 接「精灵描述」；subsystem 调 `present` 的绘图 API，不直接调 `render::oam::*`。
**放错会怎样（OAM）**：OAM 字节布局（y/tile/attr/x）一旦被玩法代码直接索引，属性位/调色板槽会跨层漂移；扫描线裁剪若写在业务层，8-sprites/scanline 的硬件行为会被误当业务规则改掉。

### 2.3 CHR/图案表（20 命中 / 7 文件）

**落点（OAM）**：
- `crates/legacy-core/src/present_nes/ppu.rs:56-57` `chr[i]=v`
- `crates/legacy-core/src/present_nes/render.rs:180-181` `rs.chr[...]` 解 tile 像素
- `crates/legacy-core/src/state.rs:225` `pub chr: Vec<u8>`（8KB）
- `crates/game-data/src/lib.rs:419` `tile_chr_offset(tile)`

**消费者（OAM）**：
- `title/gfx.rs:63` `rs.chr[i]=gfx[i]`（标题 loading）
- `game-oracle/src/bin/rust_screenshot.rs:496` 导出 CHR
- `frame/memory.rs:236` 是 `#[cfg(test)]` 里的写测试（已排除出生产计数）

**建议（CHR）**：CHR 字节与 tile 解码归 `present-nes`；`tile_chr_offset` 是 contract 的纯函数；game 不应在 `RenderState` 里长期持有 8KB CHR。
**放错会怎样（CHR）**：CHR-RAM 被 game 当普通数组持有后，任何 PPU 写路径（tile 上传、title loading、切换 bank）都绕过同一接口；画面差异会以「某些 tile 只错一帧」出现，很难从业务代码定位。

### 2.4 调色板（223 命中 / 35 文件）

**落点（CHR）**：
- `crates/legacy-core/src/present_nes/render.rs:194` `render_frame_bg(..., bg_palette)`、`:142` `NES_PALETTE`
- `crates/legacy-core/src/world/room_draw.rs:122` `room_palette` 首字节
- `crates/legacy-core/src/memmap/zero_page_extra_face.rs:43` `SPAN_ROOM_PALETTE`、`:77` `ObjectPalette`
- `crates/game-data/src/extract.rs:50` `extract_palette_data`

**消费者（CHR）**：
- `title/mod.rs:147` `PALETTE_INDEX`、`title/intro.rs:37` `intro_star_palettes`
- `enemy/mother_brain.rs:22` `FLASH_PALETTE = [8,7]`
- `frame/nmi.rs:46` `check_palette_write`
- `world/elevator.rs:80` `PALETTE_TOGGLE` 等

**建议（palette）**：三拆——`contract` 放 ROM 调色板表/纯索引；`domain` 只回答「用哪个房间/对象调色板号」；`present-nes` 拥有 `$3F00-$3F1F` 硬件调色板 RAM 与 `$3F` 写序。`NES_PALETTE` 的 RGB 表属 present（表现），不是 domain。
**放错会怎样（palette）**：把调色板索引（业务）和硬件槽（`$3F00`）混在一层，会出现「颜色对不上但索引相同」或反过来的假差；#362 已经证实这两类必须分开判。

### 2.5 NMI/IRQ（56 命中 / 25 文件）

**落点（palette）**：
- `crates/legacy-core/src/frame/nmi.rs:56` `update_age`、`:152` `write_io(0x2000)`
- `crates/legacy-core/src/frame/memory.rs:17-18` `0x2000 => nmi_enabled`
- `crates/legacy-core/src/frame/boot.rs:35` `PPU_CTRL=0x2000`

**消费者（palette）**：
- `world/room_load.rs:121` `write_io(0x2001)`（WriteAndWait 的 NMI 落点）
- `title/bridge.rs:1831` `PPUDataPending←1`（等 NMI 刷）
- `frame/engine.rs:234` `BootPhase::AwaitNmi`

**建议（NMI）**：`present-nes` 只提供「NMI 信号/边沿」，`game` 保留 `BootPhase/AwaitNmi` 调度；IRQ（APU/MMC1）归 `platform` 的中断线。
**放错会怎样（NMI）**：NMI 被业务层当成普通函数调用，会丢掉「同 tick 内 NMI 不重入/等待一拍」的语义；TAS 的 boot 相位和 f467 类首分歧都会漂。

### 2.6 APU/声道（422 命中 / 25 文件）

**落点（NMI）**：
- `crates/legacy-core/src/sound/mod.rs:37` `NOISE_INIT`（RAM 旗标名，不是寄存器）
- `crates/legacy-core/src/memmap/sound_ram_face.rs:68` 音乐/SFX RAM 契约
- `crates/game-platform/src/apu.rs:249` `NOISE_PERIODS`、`:258` `Triangle`（**唯一合成器**）
- `crates/legacy-core/src/sound/music.rs:197` `pub apu: Vec<(u16,u8)>`（写事件流）

**消费者（NMI）**：
- `frame/nmi.rs:228` 直接写 `(0x4000,0x10)` 等（PauseSFX 的清音）
- `sound/hook.rs:308` `mem.write_io(a,v)`（APU 写面）
- `game-shell/game-shell-pc/src/lib.rs:76` 持有 `game_platform::apu::Apu`

**建议（APU）**：`platform` 拥有 APU 芯片/声道合成（`game-platform/src/apu.rs` 已是正确位置）；`subsystem`（sound）只产出 `(寄存器, 值, tick)` 事件；game/frame 不得直接写 `$4000-$4017`。
**放错会怎样（APU）**：寄存器写序与帧同步一旦散在 frame/sound 两处，L2 音频对拍无法定位「哪一拍少写/多写」；当前没有逐帧音频 parity，风险会静默积累。

### 2.7 nametable/attribute（96 命中 / 22 文件）

**落点（APU）**：
- `present_nes/render.rs:41` `nametable[off..off+0x400]`、`:179` 取 tile
- `present_nes/ppu.rs:67-68` `nametable[i]=v`
- `state.rs:227` `pub nametable: Vec<u8>`（2KB）

**消费者（APU）**：
- `world/camera/scroll.rs:139` `write_io(0x2006)`（滚动时写 VRAM 地址）
- `title/bridge.rs:294` `write_io(0x2006)`（ClearNameTables）
- `world/room_load.rs:78` `write_io(0x2006,0x20/0x00)`
- `world/room_draw.rs:974-975` `write_io(0x2006,...)`
- `weapon/bomb.rs:162` `underflowed_to_attributes`（玩法判断属性表边界——语义层，但要清楚它读的是哪张表）

**建议（nametable）**：nametable/attribute 的**字节与地址映射**归 `present-nes`；`subsystem` 只发「清哪张表/写哪个元 tile/滚几列」的语义请求。
**放错会怎样（nametable）**：多处直接写 `$2006` 会让 PPUADDR 锁存器成为隐式全局状态；一次中断/续跑插入就会错位，L4 表现为整片房间错位但很难归因。

### 2.8 滚动（379 命中 / 39 文件）

**落点/语义**：
- `world/camera/scroll.rs:92` `scroll_dir`、`:98` `SCROLL_Y & 0x07`、`:139` 写 `$2006`
- `samus/physics.rs:78` `scroll_dir`（物理用滚动方向）
- `world/elevator.rs:96` `elev_scroll_x_to_center`
- `frame/memory.rs:25` `0x2005 => write_reg_2005`（PPUSCROLL 双写锁存）

**消费者（nametable）**：
- `enemy/motion.rs:42` `first_bg_point_x(..., scroll_dir)`
- `ending/credits.rs:35` `SCROLL_FINISH`（结局滚动计数，不是硬件）
- `world/update.rs:25` 导入 `scroll_*`

**建议（scroll）**：`domain/subsystem` 拥有 `SCROLL_X/Y/DIR`（相机坐标与方向）；`present-nes` 拥有 `$2005` 双写锁存与 `PPUCTRL` nametable 位。**不要把 `SCROLL_X` 当硬件寄存器**；它是游戏相机状态。
**放错会怎样（scroll）**：语义滚动与硬件滚动混用，会让「相机在业务上正确、画面晚一帧」无法区分；TAS/l4 的相位差会被误判成业务物理差。

### 2.9 MMIO/mapper（41 命中 / 12 文件）

**落点（nametable）**：
- `frame/boot.rs:27` `MMC1_CHR0=0xA000`、`:29` `MMC1_CHR1=0xC000`、`:471` MMC1 移位
- `memmap/zero_page_face.rs:80` `MMC1CTRL_ZP`
- `game-data/src/extract.rs:258` `addr < 0x8000`（PRG bank 地址换算）

**消费者（scroll）**：
- `present_nes/gfx.rs:20/214` 调 `boot::mmc1_serial_write`
- `game-data/src/bin/game-data-inspect.rs:15` 地址换算
- `memmap/raw.rs:33` `0x6000..0x8000` PRG-RAM 面

**建议（MMIO）**：`platform/present-nes` 拥有银行控制器（MMC1 串行写/PRG/CHR 映射）；`contract` 保留 bank 表与地址常量；`frame/boot` 只调用接口。
**放错会怎样（MMIO）**：bank 切换如果留在 boot，任何非 boot 的换 bank 路径都要复制串行写时序；TAS 首分歧会表现为「同一代码不同 bank 取到不同字节」，非常难查。

## 3. 分层归属矩阵（目标层）

| 概念 | contract | domain | subsystem | game | present | present-nes | platform |
|---|---|---|---|---|---|---|---|
| PPU 寄存器/页 | I/O 地址常量 | — | 只发语义写请求 | 影子态/调度 | — | **寄存器对象/锁存** | — |
| OAM/扫描线 | OAM 页常量 | — | 调绘制 API | — | 精灵描述 | **OamShadow/裁剪** | — |
| CHR/图案表 | tile 偏移纯函数 | — | 发 loading 请求 | — | 解像素 | **CHR 数据/上传** | — |
| 调色板 | ROM 表/索引 | 房间/对象调色板选择 | 发换色请求 | — | RGB 表 | **`$3F00` 槽/写序** | — |
| NMI/IRQ | — | — | — | **等待/相位调度** | — | **信号/边沿** | IRQ 线 |
| APU/声道 | — | — | **写事件流** | — | — | — | **合成器/寄存器** |
| nametable/attribute | — | 属性表语义 | 发清表/写元 tile | — | — | **字节/地址映射** | — |
| 滚动 | — | **相机/方向语义** | 调相机 | 装配 | — | **`$2005` 锁存** | — |
| MMIO/mapper | bank 表 | — | — | boot 调用 | — | 映射接口 | **MMC1 控制器** |

「放错会怎样」的通用判据：
- 硬件**状态机**（PPUADDR 锁存、OAMADDR/DMA、NMI 边沿、MMC1 移位）放业务层 → 不可重入/时序错。
- 硬件**数据布局**（CHR 8KB、nametable 2KB、OAM 256B、palette 32B）放 game → 快照/对拍面膨胀，读写绕过单一入口。
- 硬件**语义**（滚动方向、调色板选择、精灵描述）放 present-nes → 业务规则被硬件实现绑死。

## 4. 硬件泄漏实例（可复现）

### L1 `RenderState` 把 PPU 地址空间带进 game 层

- 证据（L1）：`crates/legacy-core/src/state.rs:225-235`
  - `pub chr: Vec<u8>`（CHR-RAM 8KB）
  - `pub nametable: Vec<u8>`（2KB）
  - `pub ppuaddr: u16` / `latch_hi`（`$2006` 双写状态）
  - 调色板 RAM 字段紧随其后
- 复现（L1）：

```bash
rg -n 'pub (chr|nametable|ppuaddr)|latch_hi' crates/legacy-core/src/state.rs
```

- 泄漏点：game 层的 `RenderState` 直接持有 present-nes 的地址空间；任何消费者（`frame/nmi`、`world/room_draw`、`title/bridge`）都可以绕过 PPU 端口直接改。

### L2 子系统直接写 PPUADDR（`$2006`）

- 证据（L2）：
  - `crates/legacy-core/src/world/camera/scroll.rs:139` `mem.write_io(0x2006, ...)`
  - `crates/legacy-core/src/world/room_load.rs:78-79` `write_io(0x2006,0x20/0x00)`
  - `crates/legacy-core/src/world/room_draw.rs:974-975` `write_io(0x2006,...)`
  - `crates/legacy-core/src/title/bridge.rs:294` `write_io(0x2006,...)`
- 复现（L2）：

```bash
rg -n 'write_io\(0x2006' crates/legacy-core/src
```

- 泄漏点：world/title（subsystem）绕过 present-nes 的 `write_ppuaddr`，把地址锁存器当普通函数；插入 NMI/续跑就改变写序。

### L3 子系统直接写 APU 寄存器

- 证据（L3）：
  - `crates/legacy-core/src/sound/hook.rs:308` `mem.write_io(a, v)`（`apu_events` 落点）
  - `crates/legacy-core/src/frame/nmi.rs:228-229` 直接 `write_io(0x4000/0x4004/0x400C/0x4008/0x4011, ...)`
- 复现（L3）：

```bash
rg -n 'write_io\((0x40|a, v)' crates/legacy-core/src/sound crates/legacy-core/src/frame/nmi.rs
```

- 泄漏点：sound（subsystem）与 frame（game）都能写 APU 寄存器；`game-platform/src/apu.rs` 已是唯一合成器，但写入口不唯一。

### L4 子系统直接调用 OAM 绘制

- 证据：
  - `crates/legacy-core/src/world/elevator.rs:110` `render::oam::obj_draw_frame`
  - `crates/legacy-core/src/world/elevator.rs:251` `render::oam::anim_draw_object`
  - `crates/legacy-core/src/weapon/projectile.rs:281/296` `anim_draw_object`
- 复现（L4）：

```bash
rg -n 'render::oam::' crates/legacy-core/src
```

- 泄漏点：world/weapon（subsystem）直接操作 OAM 槽，而不是发「这个对象要画在哪」的 present 描述；OAM 槽位/属性布局一旦要改（#379 的 present-nes 迁移），这些调用点全部要改。

## 5. 搬运优先级（前 8）

排序按「跨层文件数 × 命中量 × 对拍面风险」；`parity_guard` 的目标是 TAS f467/`$0405` 5B、L4 172/22/150/0（或后续金值）。

| 序 | 概念 | 耦合 | 搬什么 | 会触发的对拍面 | 最小验证 |
|---|---|---|---|---|---|
| 1 | PPU 寄存器/页 | 41 文件/257 | `$2000-$2007` 寄存器对象；game 只留影子 | L4（整屏）、TAS f467（boot 相位） | `python3 tools/parity_guard.py` |
| 2 | 滚动 | 39/379 | `$2005` 双写锁存 → present-nes；相机语义留 domain | L4 滚动缝、TAS f467/f1904 | `python3 tools/parity_guard.py --skip-tests` + `frame_inspect` |
| 3 | nametable/attribute | 22/96 | `$2006` 写序 → present-nes；world/title 改语义请求 | L4（房间装载）、TAS load 窗 | `python3 tools/parity_guard.py` |
| 4 | OAM/扫描线 | 30/112 | `OamShadow`/扫描线裁剪 → present-nes；world/weapon 改 present 调用 | L4 精灵格、l4 sprite 面 | `python3 tools/parity_guard.py` + `l4` |
| 5 | 调色板 | 35/223 | 硬件 `$3F00` 槽 → present-nes；表/选择分 contract/domain | L4 色对格（#362 的 8 格）、TAS | `python3 tools/parity_guard.py` |
| 6 | NMI/IRQ | 25/56 | NMI 边沿 → present-nes；等待调度留 game | TAS boot/f467、L4 帧相位 | `python3 tools/parity_guard.py` |
| 7 | APU/声道 | 25/422 | 写事件流 → subsystem；寄存器/合成 → platform | 暂无逐帧音频 parity；`audio_gate_regions.sh` | `bash tools/audio_gate_regions.sh` |
| 8 | MMIO/mapper | 12/41 | MMC1 串行/银行映射 → platform/present-nes | TAS boot、bank 切换 | `python3 tools/parity_guard.py` + tests |

说明：
- APU 虽命中最多，但主要在 `sound/`+`memmap/sound_ram_face.rs` 两层，跨玩法层少，故排后；mapper 文件最少但影响 boot，排末位是因为搬动面小、回归窗窄。
- 每项都不是「整块搬」：先建端口/适配层，再按调用点换，保留旧路径直到 parity 绿；禁止一次性移动目录。

## 6. 边界与未做

- 本文件只做**事实清单与归属建议**，不改 `crates/`；不重命名、不删 `RenderState`、不建新 crate。
- 扫描是关键词级，不证明「所有硬件访问都列出」；精确调用图/数据流留给后续逐项卡。
- 没有把「消费者为 0」硬凑出来：十概念都有跨文件命中；`scanline` 只有 NMI 一个消费者，`mapper` 没有玩法层消费者，这两项在 §2 已标成「单层自用」而不是死码。
- 本文件不判断哪些差异是 bug；当前 L4/TAS 金值见 `parity_guard` 与 `shots_fceux/gen1`。

## 7. 复跑

```bash
python3 analysis/verify/417/inventory.py
python3 gates/cli.py check
```

`inventory.py` 输出 `analysis/verify/417/inventory.json`、`inventory.tsv`；`check` 应 PASS=25/FAIL=0/SKIP=3/TOLERATED=1。
