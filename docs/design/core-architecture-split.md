# 核心架构拆分方案：分层、NES 概念剥离、模块化与硬编码清理

> 任务：#465（`tsk_01M9CMB3B9W4TWESPJ5BPC`）。只读审计；`crates/` 零改动。
> 统计树：`82e35373`（`git rev-parse --short HEAD`）。
> 可复跑：`python3 analysis/arch-audit/scan_arch.py`（本卡新增，只读；输出 JSON 到 stdout）。
> 既有事实源：[`nes-hardware-inventory.md`](nes-hardware-inventory.md)（#417，含概念级正则与泄漏 L1–L4）；
> 本文的 NES 概念计数是**在 `82e35373` 上重跑 `analysis/verify/417/inventory.py` 的结果**，不是旧文档里 `f0abed64` 的数字。
> 口径：词面命中是**上界**（计入字符串/行尾注释）；裸地址与结构计数给的是门禁账/精确 grep，二者不混用。

## 0. 结论速览

1. 目标分层七层中，**contract/domain/game/present-nes/platform/shell 有落点但边界错位**；`subsystem` 与中性 `present` **没有独立落点**，都塞在 `legacy-core` 里。
2. 本仓的 NES 概念不是“泄漏几处”：`legacy-core/src/present_nes/` **8 文件 / 2,425 行**整块在逻辑 crate 内，另有 `crates/game-render-nes/`（4 文件 / 343 行）重复实现同一批 OAM/PPU/VRAM 类型。
3. 三个必须现在拍板的归属：**RAM 归 game 的 CPU 影子 + present-nes 的硬件态；帧归 game；渲染描述归 present、字节归 present-nes**。子系统只能碰 typed 视图/事件，不能碰 `Memory`/`write_io`/`render::oam`。
4. 模块化取“**先模块目录、后 crate**”：`legacy-core` 有 17 模块 / 144 文件 / 62,380 行，且 **13 个模块**在一个循环 SCC 里；直接拆 crate 会把这些交叉引用搬进 crate 图，`dependency-direction` 先红。门槛=该模块对 `crate::` 的反向引用降到 0。
5. 硬编码可机械量化：裸字节面 **1055 处/34 文件**（账本）、生产裸地址 **469 处/22 文件**（棘轮）、数字字面量 **10,079** 处（上界）、声明式地址/序号名 **95** 个候选、core 生产面**按十进制帧号特判 0 处**（另有 3 文件/4 处测试夹具、1 处壳脚本）。

---

## 1. 核心架构：目标分层与本仓映射

### 1.1 目标层定义（按 `nes-hardware-inventory.md` §3 的矩阵）

| 层 | 只允许知道 | 禁止知道 |
|---|---|---|
| contract | 有 ROM/RAM 出处的常量、纯函数、数据布局 | 帧、实体、渲染实现 |
| domain | 纯语义类型/接口（相机、调色板选择、输入、帧钟） | PPU/OAM/VRAM 地址与锁存 |
| subsystem | 自己的状态机 + 输入/输出事件 | 其他子系统内部状态、`Memory` 全量 |
| game | 帧调度、子系统编排、确定性时钟 | 硬件寄存器字节、平台 I/O |
| present | “要画什么”的中性描述（车道/槽序/精灵） | 页、扫描线、PPU 概念 |
| present-nes | PPU/OAM/VRAM/CHR 的 NES 实现与字节映射 | 业务规则（为什么画） |
| platform | 平台 trait + 合成器/输入/时钟实现缝 | 游戏状态机 |
| shell | 窗口、事件泵、资产装载、把 present 映射到 platform | 业务逻辑 |

### 1.2 本仓现状映射（9 crate，实测 `cargo metadata --no-deps`）

| 目标层 | 现状落点 | 行数/规模 | 判定 |
|---|---|---|---|
| contract | `game-data`（ROM pack）、`game-leaf`（纯数据）、`legacy-core/src/ram_map.rs` | data 25 文件/6,044；leaf 4/579；ram_map 448 | **基本达标**；`ram_map` 在 core 里，被 12+ 模块当全局常量用 |
| domain | `game-platform`（trait 契约）、`legacy-core/src/memmap/*_face.rs`（typed 视图） | platform 3/1,111；memmap 26/8,978 | **错位**：`game-platform` 被 ledger 记成 domain，但实际是“平台壳契约”；真正的域类型在 core 的 memmap 里 |
| subsystem | 无独立 crate；`legacy-core` 的 9 个模块：enemy/world/samus/weapon/sound/title/pickup/ending/ui | 合计 41,117 行 | **完全缺失**：子系统与 game、present 同 crate |
| game | `legacy-core/src/frame`（14 文件/8,684）、`state.rs`（262）、`lib.rs`（30） | 8,976 | **超载**：还持有 present_nes、memmap、所有子系统 |
| present（中性） | `legacy-core/src/render/{snapshot,presenter}.rs`（435 行） | 435 | **半成品**：有 `Snapshot`/`Presenter` trait，但子系统仍直接调 `render::oam::*` |
| present-nes | `legacy-core/src/present_nes/`（8/2,425）+ `game-render-nes/`（4/343） | 2,768 | **重复实现 + 位置错**：两套 OAM/PPU/VRAM；core 内那套被 `render/` 再导出 |
| platform | `game-platform`（trait + 泛型运行环，**无实现**） | 3/1,111 | **达标为契约**；NES 合成器只在 `apu.rs` |
| shell | `crates/game-shell/game-shell-pc`（minifb 窗口、脚本、输入） | 4/2,534 | **达标**；`script.rs` 含按帧号的自动 START 特判 |

### 1.3 三个裁决点（本方案建议，需 Human/PMO 确认）

#### 裁决 A：RAM 归谁？

- **contract**：拥有 `ram_map`（地址→语义名）与纯数据布局；不知道当前值。
- **game**：拥有 `Memory` 的 CPU RAM 页 + PPU 影子（`ppuctrl_zp`/`ppumask_zp`），因为 TAS/L4 的判等面就是这些字节。
- **present-nes**：拥有硬件态（`$2006` 锁存、OAM/VRAM 页、调色板槽），只暴露“提交一帧描述”。
- **subsystem**：只能拿 typed view（`memmap/*_face.rs`）与事件；**禁止 `Memory::read_ram/write_ram/write_io` 裸入口**。
- 现状反例：`state.rs:222-232` 的 `RenderState { chr, nametable, ppuaddr, latch_hi, palette }` 在 game 层直接持有 present-nes 地址空间（#417 L1）。

#### 裁决 B：帧归谁？

- **game** 独占 `FrameCount`、NMI 等待/相位、`iter_gates`；子系统不得自增 FC、不得按绝对帧号分支。
- **present-nes** 只提供“NMI 边沿/寄存器写序”，不知道第几帧。
- 现状：`frame/tick.rs` 与 `frame/engine.rs` 已经有 `FCINC` 标记；#451 实测 core 有 4 个产生点（`engine.rs:223-224`/`:378-379`、`tick.rs:305`/`:339`），boot 首 GE 多计 12 帧。这是 game 层内部问题，**不能下推给子系统**。

#### 裁决 C：渲染归谁？

- **subsystem** 产出中性描述（`SpriteInstance`/`PresentFrame`：层、槽序、tile、x/y、attr 语义）。
- **present** 组合为“这一帧要画什么”，不含页/扫描线。
- **present-nes** 把描述映射为 OAM 4B 条目、扫描线裁剪、CHR/nametable/调色板字节。
- **game** 不持有 OAM 字节、不直接调 `render::oam::*`。
- 现状：`render::oam::*` 在 core 有 **24 处调用 / 11 文件**（不含 present_nes 自身 10 文件/23 处），world/elevator、weapon/projectile、samus、pickup 都直接选 OAM 槽。

---

## 2. NES 概念剥离：逐项归宿与剩余反向依赖

### 2.1 七项概念表（当前树 `82e35373`）

计数来自 `analysis/verify/417/inventory.py` 的重跑（词面+地址面上界）；VRAM 单列用 `rg -i '\bvram\b|vram_'` 精确补。

| 概念 | 当前主要落点 | core 文件/命中 | 是否泄漏 legacy-core | 归宿 | 剩余反向依赖（精确） |
|---|---|---|---|---|---|
| PPU 寄存器/页 | `legacy-core/src/present_nes/ppu.rs`、`frame/memory.rs:17-40`、`frame/nmi.rs:146-147` | 43 / 267 | **是**：write 解码与寄存器对象都在 core | **present-nes** 寄存器对象/锁存；game 只留 CPU 影子 | `write_io(0x2006)` 20 处/6 文件（present_nes 外）；`write_io(0x2007)` 15 处 |
| OAM/扫描线 | `present_nes/oam*.rs`、`game-render-nes/oam_shadow.rs`、`render/oam` 再导出 | 30 / 112 | **是**：两套影子页 + 逻辑侧选槽 | **present-nes** 影子/裁剪；**present** 精灵描述 | `render::oam::*` 24 处/11 文件；core 内 `OamShadow` 类型 2 份 |
| VRAM | `present_nes/vram.rs`、`state.rs:225-231` | 22 / 135（grep） | **是**：`chr`/`nametable`/`ppuaddr` 是 `RenderState` 公有字段 | **present-nes** 数据/上传；contract 只留 tile 偏移纯函数 | 直接字段读写：`state.rs` 8 处；`RenderState` 被 12+ 模块导入 |
| PPU CHR/图案表 | `present_nes/ppu.rs`、`state.rs::chr` | 8 / 23 | **是** | **present-nes** CHR 8KB 数据；**contract** tile 偏移 | `chr` 字段 1 处；`state.rs:225` |
| 调色板 | `present_nes/render.rs`、`world/room_draw.rs:122`、`title/mod.rs:147` | 36 / 229 | **是**：槽/写序与选择混在业务层 | **contract** 表/索引；**domain** 选择；**present-nes** `$3F00` 槽 | `palette` 词面 446 处（含数据表）；消费文件 36 |
| NMI/IRQ | `frame/nmi.rs`（906 行）、`frame/memory.rs` | 26 / 58 | **是**：边沿、等待、渲染驱动同文件 | **present-nes** 信号/边沿；**game** 等待/相位调度 | `frame/nmi.rs` 906 行；NMI 词面 26 文件/58 命中 |
| MMIO/mapper | `frame/boot.rs:27-35`、`memmap/zero_page_face.rs:80`、`present_nes/gfx.rs` | 12 / 41 | **是**：MMC1 串行写在 boot | **platform/present-nes** 银行控制器；**contract** bank 表 | 12 文件，玩法层消费者 0 |

补充：APU 不在七项里，但耦合最大（25 文件/422 命中）。归宿：**subsystem** 只发写事件流，**platform** `apu.rs` 合成器（812 行）+ shell 输出；`sound/hook.rs:308/382` 与 `frame/nmi.rs:248` 仍是 `write_io` 直写，需走 `AudioSink`。

### 2.2 反向依赖汇总（精确 grep，不含注释）

| 检查 | 命令 | 结果 | 含义 |
|---|---|---|---|
| core 导入 present-nes | `rg -n 'crate::present_nes\|present_nes::' crates/legacy-core/src` | **14 处 / 4 文件** | 主要在同名模块内；`render/mod.rs` 3 处是再导出 |
| 逻辑侧直接选 OAM 槽 | `rg -n 'render::oam::' crates/legacy-core/src` | **24 处 / 11 文件** | 10 个逻辑文件 23 处 + present_nes/enemy_sprite 1 处 |
| 逻辑侧写 PPUADDR | `rg -n 'write_io\(0x2006' crates/legacy-core/src \| rg -v present_nes` | **20 处 / 6 文件** | world/room_load 2、camera/scroll 4、title/bridge 4、world/room_draw 2、frame/memory 4、frame/nmi 4（含测试 2） |
| 逻辑侧写 APU | `rg -n 'write_io\((0x40|a, v)' crates/legacy-core/src/sound crates/legacy-core/src/frame/nmi.rs` | **4 处** | sound/hook 2、sound/mod 1、frame/nmi 1 |
| core 内 present-nes 代码量 | `find crates/legacy-core/src/present_nes -name '*.rs' \| xargs wc -l` | **8 文件 / 2,425 行** | 与 `game-render-nes` 4/343 重复 |

**结论**：迁移不是“把 65 个调用点改个名字”，而是先把 **2,425 行 present-nes 实现搬出 core**，逻辑侧只保留中性描述；调用点按 24/20/4 三组逐组换，保留旧再导出直到对拍绿。

---

## 3. legacy-core 模块化：17 模块 → 层，拆分顺序与 crate 门槛

### 3.1 模块→层映射（`scan_arch.py`，`82e35373`）

| 模块 | 文件 | 行数 | 目标层 | 拆分备注 |
|---|---:|---:|---|---|
| `enemy` | 34 | 13,960 | subsystem | 最大；先拆纯数据/纯算法（`ai_table`/`state`/`motion`），状态机后置 |
| `memmap` | 26 | 8,978 | **domain/contract** | typed 视图；`raw.rs` 留 contract，`*_face.rs` 去 domain |
| `frame` | 14 | 8,684 | game | 保留；先清 boot/tick 的 FC 相位，不搬 |
| `samus` | 9 | 7,498 | subsystem | `physics.rs` 2,931 行已近文件门（3,000） |
| `world` | 17 | 7,410 | subsystem | 房间装载/滚动/雕像/电梯；`room_draw.rs` 有直接 PPU 写 |
| `title` | 8 | 4,678 | subsystem（菜单/密码/标题） | 与 `game` 的 boot 交界；`bridge.rs` 有 PPU 写 |
| `sound` | 5 | 4,192 | subsystem | APU 写事件流；合成器在 platform |
| `present_nes` | 8 | 2,425 | **present-nes** | **第一批搬出 core** |
| `weapon` | 4 | 1,749 | subsystem | 直接 OAM 槽 |
| `pickup` | 3 | 596 | subsystem | 掉落/生成 |
| `ending` | 5 | 535 | subsystem | 结局选择/Staff |
| `ui` | 3 | 499 | subsystem | HUD/密码 UI |
| `ram_map` | 1 | 448 | **contract** | 地址名表；搬 contract 前先保留 re-export |
| `render` | 4 | 435 | **present** | 目前 3 行再导出 + `presenter/snapshot`；中性描述只留这里 |
| `state` | 1 | 262 | game | `RenderState` 拆出后只剩状态聚合 |
| `lib` | 1 | 30 | game | 入口/再导出 |
| `input` | 1 | 1 | contract/domain | 占位 |

形状：**144 文件 / 62,380 行 / 96 模块边 / 1 个 13 模块循环 SCC**
（`enemy,frame,memmap,pickup,present_nes,render,samus,sound,state,title,ui,weapon,world`）；
文件门 `samus/physics.rs:2931 < 3000`，模块门 `enemy:13960 < 16000`（`core-shape` 实测于统计树 `82e35373`；现值为 147 文件 / 63,643 行 / enemy 14,081）。

### 3.2 拆分顺序（先纯数据/纯算法，再子系统）

1. **P0 present-nes 搬出**：`present_nes/` 8 文件 2,425 行 → `game-render-nes` 的 `render/oam/ppu/vram`；core 的 `render/*` 保留再导出。循环 SCC 先少一个巨型节点。
2. **P1 memmap 分层**：`raw.rs`、零页/内存布局常量 → contract；`*_face.rs` typed 视图 → domain（可先同 crate 子模块，不建 crate）。
3. **P2 叶子子系统**：按行数从小到大 `ui(499) → ending(535) → pickup(596) → weapon(1749) → sound(4192) → title(4678)`；每个先建 `events.rs` 边界，再搬状态机。
4. **P3 重子系统**：`world(7410) → samus(7498) → enemy(13960)`；`enemy` 最后，因为 34 文件且消费者最多。
5. **P4 game 收口**：`frame` 只留 tick/NMI 调度/相位；`state` 只留状态聚合；删除 core 对子系统内部字段的直接访问。
6. **P5 清理与登记**：裸地址棘轮下调、`ram_map` 搬 contract、layer ledger 补 `game-render-nes`/修正 `game-platform` 层名、补 3 个悬空 proof。

### 3.3 拆 crate 的门槛与取舍

**门槛（硬）**：该模块对 `crate::` 的反向引用 = 0；对外只暴露事件/typed view；`cargo test -p <new>` 可独立跑；`dependency-direction` 无新增反向边。

**取舍：先模块目录，后 crate。**
- 现在直接拆 9 个子系统 crate，会保留 13 模块 SCC 里的交叉引用，等于把循环依赖从目录搬到 crate 图，`dependency-direction` 立即红。
- 首版只做 **同一 `legacy-core` 内的目录+可见性收口**（`pub(crate)` 边界），P2/P3 完成一个就评估一次是否够独立；只有 `enemy`/`world` 这类零反向后再拆 crate。
- 不新增 `domain` crate：`game-leaf` 已是零依赖 leaf，`memmap` 可先做 domain 模块；新增 crate 会多一跳依赖，收益不足。

---

## 4. 硬编码/非语义名/过拟合：机械扫描与最严重实例

### 4.1 四类计数（各自口径，不可相加）

| 类 | 命令 | 命中 | 说明 |
|---|---|---:|---|
| 裸字节面（账） | `python3 -c "import json;d=json.load(open('data/status/raw_surface.json'));print(d['total'],len(d['files']))"` | **1055 处 / 34 文件** | 只减不增棘轮；卡面“974”是旧基线读数，当前账本已到 1055，**不是裸地址** |
| 生产裸地址 | `python3 tools/no_raw_addr.py` | **469 处 / 22 文件** | 另测试面 175；合计 644/23；受监控族 `$0300-$0316/$0400/$6AF4/$04C0/$6BB4` |
| 数字字面量（魔法数字上界） | `python3 analysis/arch-audit/scan_arch.py \| jq '.hardcodes.magic_count'` | **10,079** | 含 const 表/测试夹具；是上界，不是 1 万个坏魔法 |
| 声明式地址/序号名 | 同上 `.hardcodes.names_count` | **95** | 只数声明名（fn/struct/const/let）；含 20 个尾随地址、1 个 `_TODO`、其余中缀地址/序号 |
| 按帧号过拟合（core 生产） | `rg -n -e '\b(f\|frame\|fc)\s*==\s*[0-9]{2,5}\b' crates` | **core 生产 0**；测试 3 文件 / 4 处；壳 1 | 测试=`vertical_visibility_engine.rs:19`、`morphball_traj_anchor.rs:132/:135`、`card_e_animi_anchor.rs:127`；壳=`script.rs:701` 自动 START |

### 4.2 最严重实例（`文件:行`，均实测）

| # | 位置 | 类 | 事实 |
|---|---|---|---|
| 1 | `crates/legacy-core/src/state.rs:222-232` | 结构/裸布局 | `RenderState` 公开 `chr: Vec<u8>`、`nametable: Vec<u8>`、`ppuaddr`、`latch_hi`；game 层持有 present-nes 地址空间 |
| 2 | `crates/legacy-core/src/frame/memory.rs:17-40` | PPU 解码 | `write_io` 按 `0x2000/0x2001/0x2005/0x2006/0x2007` 分支并直接改 `self.render` |
| 3 | `crates/legacy-core/src/frame/memory.rs:30` | 裸地址 | `self.ram()[0x00FF] & 0x04`（PPUCTRL 影子直接下标） |
| 4 | `crates/legacy-core/src/world/room_load.rs:78-79` | PPU 写 | `write_io(0x2006, 0x20)` / `write_io(0x2006, 0x00)` 硬编码 `$2000` 地址 |
| 5 | `crates/legacy-core/src/world/camera/scroll.rs:139-140` | PPU 写 | `write_io(0x2006, (addr >> 8) as u8)` / `(... & 0xFF)`；滚动锁存未收口 |
| 6 | `crates/legacy-core/src/title/bridge.rs:293-294` | PPU 写 | 同上，标题/密码屏直接写地址锁存 |
| 7 | `crates/legacy-core/src/world/room_draw.rs:974-975` | PPU 写 | 房间绘制直接写 `$2006` |
| 8 | `crates/legacy-core/src/frame/nmi.rs:146-147` | PPU 写 | NMI 内 `write_io(0x2006, hi/lo)`；时序敏感路径 |
| 9 | `crates/legacy-core/src/sound/hook.rs:308` | APU 写 | `mem.write_io(a, v)` 把 APU 地址透传进逻辑层 |
| 10 | `crates/legacy-core/src/frame/nmi.rs:248` | APU 写 | `write_io(0x4017, 0x40 \| 0x80)` 直接写帧计数器 |
| 11 | `crates/legacy-core/src/world/update.rs:326-327` | 非语义名 | `before_25` / `before_26` 两个变量以地址结尾，读的是 `$0025/$0026` |
| 12 | `crates/legacy-core/src/samus/physics.rs:30` | 非语义名 | `x_minus_16`（纯函数名以魔数命名，不知道边界语义） |
| 13 | `crates/legacy-core/src/memmap/wave_beam_face.rs:60` | `_TODO` | `F_SPARE_TODO`：无语义占位符进入公开面 |
| 14 | `crates/game-shell/game-shell-pc/src/script.rs:701` | 帧号过拟合 | `frame == 9 \|\| frame == 18 \|\| frame % 60 == 0` 自动按 START；应搬成 preset 数据，不散在壳逻辑 |
| 15 | `crates/legacy-core/src/ram_map.rs:138` | 地址名 | `SAMUS_STAT00 = 0x6876`：名字带序号、没有语义；同类 `SAMUS_KNOCKBACK_IS_BOMB77`（`:189`） |

### 4.3 迁移分批（5 行要点）

1. **冻结与扫描**：锁当前 HEAD 与 `parity_guard`/L4 金值；把 `scan_arch.py`、`no_raw_addr --list` 产出附到下一步卡。
2. **present-nes 出 core**：先搬类型与影子页，core 保留再导出；判据=`render::oam`/`present_nes` 外部调用点不变、TAS 首分歧不变。
3. **中性 present 边界**：新增 `SpriteInstance` 事件，按 24 处 OAM 调用逐组替换；判据=L4 像素不变、core 不再 `use crate::render::oam`。
4. **RAM/PPU 边界**：`write_io` 解码搬 present-nes `bus`，逻辑侧改语义请求；判据=`0x2006` 外部写点 20→0、逐帧 RAM dump 字节相同。
5. **子系统目录/crate 与账本**：按 P2/P3 顺序拆模块；判据=`dependency-direction` 0 新增反向边、`core-shape` SCC 缩小、裸地址棘轮只降不升。

---

## 5. 边界与未做

- 本文只做方案与只读统计；**没有改任何 `crates/` 文件**，没有执行迁移。
- NES 概念计数是词面/地址面正则，不等于“所有硬件字节都只出现一次”的完备证明；`present_nes` 的行数/文件数、`render::oam` 调用点是精确计数。
- 帧号过拟合只扫了 core 生产面 `f/frame/fc` 的十进制比较；十六进制 `0x80/0x81/0x89` 是 ROM `EnFrame` id，**不是帧号特判**，未计入。
- 三个层归属裁决（RAM/帧/渲染）是建议，需 Human/PMO 确认后才进入实现卡。

## 6. 复跑

```bash
python3 analysis/arch-audit/scan_arch.py > /tmp/arch-audit.json
python3 -c "import json;d=json.load(open('/tmp/arch-audit.json'));print(d['head'],d['hardcodes']['magic_count'],d['hardcodes']['names_count'],d['hardcodes']['overfit_count'])"
python3 analysis/verify/417/inventory.py
python3 tools/no_raw_addr.py
python3 gates/cli.py report-only --gate core-shape --json
python3 gates/cli.py report-only --gate dependency-direction --json
python3 gates/cli.py check
```
