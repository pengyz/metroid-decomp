# 规格：标题域临时/VRAM 写串面（`$00-$03` + `$07A0-$07EF`）

> 范围：RAM 层退役第 3 批（`title`）。本批只处理 **VRAM 写串面**（标题域的生产端）及其临时寄存器；
> 触碰到但属于别面/别批的对象列在「不处理」表。
> 状态：S1 盘点与字段契约（待独立复核）。

## 一、本批验收判据为什么不是 no-raw-addr

`tools/no_raw_addr.py` 监控的地址族只有 `$0300-$0316`（Samus 22 B）、`$0400`、`$6AF4`、`$04C0`、`$6BB4`。
本批摸的地址（`$00-$03`、`$07A0-$07EF`、`$C3`、`$2D`）**全部不在监控族内**，所以 `data/status/no_raw_addr.json`
不会有可下调条目——**本批不触及该文件**（title 相关的 4 条命中是 `$0300` 端点/测试断言，与本面无关）。

本批的主棘轮是 `data/status/raw_surface.json`（文件级 `read/write_ram/wram` 计数）：

| 文件 | 现值 |
|---|---|
| `title/intro.rs` | 21 |
| `title/bridge.rs` | 17 |

## 二、生产面清单（非测试代码）

测试边界按 `tools/raw_surface.py` 的「首个 `#[cfg(test)]\nmod `」切分：`bridge.rs` 生产 = 1-492、`intro.rs` 生产 = 1-118、
`title/state.rs` 生产 0 处。合计生产裸调用 **38 处**（bridge 17 = 14 `ram` + 3 `wram`；intro 21）；测试面 107 处不动。

### 2.1 `title/intro.rs`（21 处，面 A 全迁）

| 行 | 地址 | R/W | 用途 | 已有 typed 面 |
|---|---|---|---|---|
| 44 | `$2D FrameCount` | R | 16 帧相位门 | `frame_count()`（`frame/memory.rs:899`） |
| 48 | `$07A0 VRAMStructBufferIndex` | R | 队列门 | `page_ram_index()`（`:1354`） |
| 52,56 | `$C3 IntroStarOffset` | R+W | 星调色板表索引 + `inc` | **缺**（新建 getter/setter） |
| 54,55,65,66 | `$02/$03 Temp02_PaletteSource` | R+W | 源指针（lo/hi 与 +5） | **缺**（新建 getter/setter） |
| 59,60,63,64 | `$00/$01` | W | PPU 目标 `$3F19`/`$3F1D` | `set_ptr00_lo_hi`（`:1360`） |
| 81,82 | `$00/$01` | R | 写串头里的 dst lo/hi | **缺 getter** |
| 80,113 | `$07A0` | R+W | 游标读/回写 | `page_ram_index`/`set_page_ram_index`（`:1354`/`:944`） |
| 87,94,102,108 | `$07A1+x` | W | 终止符/头/RLE 值/数据字节 | `set_page_ram_byte(off,v)`（`:965`，`debug_assert off<0x4F`） |

### 2.2 `title/bridge.rs`（17 处，本批只迁 `$00/$01` 三处）

| 行 | 地址 | R/W | 用途 | 已有 typed 面 |
|---|---|---|---|---|
| 288,289,303 | `$00/$01` | W | `DisplayInputCharacters` 行计数（`$00` 清、`$01←row+1`） | 需 `$01` 单写 setter |
| 69 | `$6E00+i` | R(wram) | 星源缓冲 160 B | 无（不处理） |
| 89,90 | `$69/$6A TempX/TempY` | W | JumpEngine 保存 regs.x/y | 无（不处理，见 §4） |
| 100 | `$1F TitleRoutine` | R | 当前相位 | `title_routine()`（`:1281`）——可迁 |
| 108 | `$D1/$BB/$B7/$B8/$FF` | W | 头部事件表 | 无（不处理） |
| 175 | 13 个统计字段 | W | `InitializeStats` 清零 | 部分（不处理） |
| 177 | `$24 BankSwitchPending` | W | ←2 | 自由函数 `set_bank_switch_pending`（`frame/boot.rs:794`）——可迁 |
| 203,205,210,213 | `$6988+/$69B2` | R/W | 密码链 | `password_char`（`:123`）/`password_set_byte`（`:118`）/`nar_password_flag`（`:818`，只读）——不处理（属密码面） |
| 218,219 | `$684 SFXMultiInit` | R+W | `\|0x01` 回写 | `or_sfx_multi_init(bit)`（`:659`）——可迁 |
| 240 | `$0200+i` | W | `RemoveIntroSprites` 填 `$F4` | `set_oam_byte`（`:822`）——可迁但属 OAM 页面，本批不计 |

## 三、面 A 契约：VRAM 写串面

**ROM 依据**（`refs/m1disasm/SRC/`）：
- `prg0_title.asm:1434-1472` `StarPaletteSwitch`（00:8AC7）：`sta Temp00_PaletteDestination`、`sta Temp02_PaletteSource`、`inc IntroStarOffset`。
- `prg7_engine.asm:933-960` `WritePPUByte`（07:C36B）、`:963-1050` `PrepPPUPaletteString`（07:C37E）、`:999` `lda (Temp02_PaletteSource),y`。
- `constants_ram.asm`：`447-451`（Temp00-03）、`520`（FrameCount）、`759`（IntroStarOffset）、`1190`（VRAMStructBufferIndex）、`1204`（VRAMStructBuffer `$07A1-$07EF`）。

**字段语义**（不新建结构体，沿用 `Manager` 上的 typed 真相面）：

| 地址 | 语义名 | 访问器（现状 / 本批新增） |
|---|---|---|
| `$00/$01` | `ptr00`（Temp00/01：PPU 目标或行计数，NMI 可覆写不恢复） | `set_ptr00_lo_hi` 已有；**新增** `ptr00_lo()/ptr00_hi()` |
| `$02/$03` | `ptr02`（Temp02_PaletteSource：源指针） | **新增** `set_ptr02_lo_hi` + `ptr02_lo()`（prep 只读 lo） |
| `$07A0` | VRAM 写串游标 | `page_ram_index`/`set_page_ram_index` 已有 |
| `$07A1-$07EF` | VRAM 写串缓冲（`$4F` 上限） | `page_ram_byte`/`set_page_ram_byte` 已有 |
| `$C3` | 星调色板表游标 | **新增** `intro_star_offset()` / `set_intro_star_offset(v)` |
| `$2D` | 帧计数 | `frame_count()` 已有 |

**禁止伪语义**：`$00-$0F` 是 call-site temps（`memmap/asm_temp_face.rs` 已裁定不做 16 字段结构），访问器只能用
`ptr00/ptr02` 这类临时名，不得写成 `palette_target`。

## 四、不处理（列明原因，避免下一批误以为遗漏）

| 对象 | 位置 | 归属 |
|---|---|---|
| `$0200-$025F` OAM 页 | `bridge.rs:240` | present_nes/OAM 页面（`set_oam_byte` 已有，可顺手但不计入本面契约） |
| `$00D1/$00BB/$00B7/$00B8/$00FF` | `bridge.rs:108` | `title_tick_head` 事件表，非字段面 |
| `$6876-$6883/$69B3` | `bridge.rs:175` | Samus 统计 WRAM 面（`InitializeStats`），属 Samus/stat 域 |
| `$6E00` 星源缓冲 160 B | `bridge.rs:69` | title 专属 WRAM，可单列建面（需覆盖 bridge+boot） |
| `$69/$6A TempX/TempY` | `bridge.rs:89-90` | `zero_page_extra_face.rs` 仅布局声明，缺 Manager 访问器；JumpEngine 保存/恢复属 boot/桥面 |
| `$6988+/$69B2/$684` | `bridge.rs:203-219` | 密码面 / 声 init 旗，各自已有 typed 面，按面归属单列 |

## 五、已知缺口（不是本批引入，迁移不改变它）

ROM `WritePPUByte`（07:C36B）满缓冲时落到 `EndVRAMStruct`（07:C376）：把 `$00` 写回**段头**并 `pla/pla`
弹栈**中止整个例程**（丢弃半截段）。Rust `prep_ppu_palette_string`（`title/intro.rs:78-116`）在 `x>=0x4F`
时执行 `unported!("bank07:C36E-full")`（panic 而非中止），终止符写在当前 `x` 而非段头。⇒ **该路径未移植**，
本批只保证迁移前后同一行为。

## 六、验收判据

1. **主棘轮**：`title/intro.rs` 生产面 `read_ram/write_ram` 21 → **0**（`tools/raw_surface.py --list` 可见）；
   `title/bridge.rs` 17 → **14**（只迁 `$00/$01` 三处时；若同批顺手迁 100/177/218-219 则到 10，按实际提交记）。
2. **no-raw-addr**：不触及（`no_raw_addr.py` 仍 PASS，title 监控族 0 增量）。
3. **变异红测**（至少各一条）：
   - 终止符写地址 `set_page_ram_byte(x,…)` → `x+1`：intro 现有 `terminator_byte_assertion_standalone` 应红。
   - `star_palette_switch` 目标 `$3F19`→`$3F1A`：title 差分/trace 测试应红。
4. **回归**：`cargo test -p game-core --lib`、`cargo test --workspace` 全绿；`gates/cli.py check` PASS；
   `gates/cli.py trace`（L1-L3）与 L4 抽样不回退。
