# 规格：标题域临时/VRAM 写串面（`$00-$03` + `$07A0-$07EF`）

> 范围：RAM 层退役第 3 批（`title`）。本批只处理 **VRAM 写串面**（标题域的生产端）及其临时寄存器；
> 触碰到但属于别面/别批的对象列在「不处理」表。
> 状态：**本批关闭（面 A：VRAM 写串面）**——S1（契约）与 S2（实现）各过独立复核（`v-s1-title2` / `v-s2-title`）；
> S4 读数与覆盖边界见 §6/§7；未处理面见 §4「不处理」表。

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

测试边界按 `tools/raw_surface.py` 的「首个 `#[cfg(test)]\nmod `」切分（intro 切 119、bridge 切 493、state 切 48），
但该切分会把**测试模块之后**的生产代码并入「测试尾」。手工复核后的真实生产面：

| 文件 | 生产 raw | 位置 |
|---|---|---|
| `title/intro.rs` | **31** | 1-118（21 处）+ 261-330 `write_ppu_byte_to_buffer`/`end_vram_struct`/`write_vram_string`（10 处） |
| `title/bridge.rs` | **17**（1-492，raw_surface 棘轮口径） | 1-492；**另 659-833 生产代码 32 处（目标族 0，属别面/别批）**，不在棘轮口径内 |
| `title/state.rs` | **1** | `:270-278 apply_title_step`（通用事件落地器，写任意 `addr`） |
| 合计 | **49** | |

本批迁移范围 = **面 A 的 34 处**：intro.rs 31 + bridge.rs 288/289/303。其余 15 处按 §4 归属别面/别批。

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
| 203,205,210,213 | `$699A+i`(PasswordChar)/`$69B2`(NARPASSWORD)/`$6988+i`(PasswordByte) | R/W | 密码链 | `password_char`（`:123`）/`password_set_byte`（`:118`）/`nar_password_flag`（`:818`，只读）——不处理（属密码面） |
| 218,219 | `$684 SFXMultiInit` | R+W | `\|0x01` 回写 | `or_sfx_multi_init(bit)`（`:659`）——可迁 |
| 240 | `$0200+i` | W | `RemoveIntroSprites` 填 `$F4` | `set_oam_byte`（`:822`）——可迁但属 OAM 页面，本批不计 |

## 三、面 A 契约：VRAM 写串面

**ROM 依据**（`refs/m1disasm/SRC/`）：
- `prg0_title.asm:1434-1472` `StarPaletteSwitch`（00:8AC7）：`sta Temp00_PaletteDestination`、`sta Temp02_PaletteSource`、`inc IntroStarOffset`。
- `prg7_engine.asm:933-960` `WritePPUByte`（07:C36B）、`:963-1050` `PrepPPUPaletteString`（07:C37E）、`:998` `lda (Temp02_PaletteSource),y`。
- `constants_ram.asm`：`447-451`（Temp00-03）、`520`（FrameCount）、`759`（IntroStarOffset）、`1190`（VRAMStructBufferIndex）、`1204`（VRAMStructBuffer `$07A1-$07EF`）。

**字段语义**（不新建结构体，沿用 `Manager` 上的 typed 真相面）：

| 地址 | 语义名 | 访问器（现状 / 本批新增） |
|---|---|---|
| `$00/$01` | `ptr00`（Temp00/01：PPU 目标或行计数，NMI 可覆写不恢复） | `set_ptr00_lo_hi` 已有；**新增** `ptr00_lo()/ptr00_hi()` 与 `set_ptr00_hi(v)`（`DisplayInputCharacters` 只 `inc $01`） |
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
| `$699A+/$69B2/$684` | `bridge.rs:203-219` | 密码面 / 声 init 旗，各自已有 typed 面，按面归属单列 |
| `title/mod.rs` 事件向量写 `$0000/$0001/$07A0/$07A1/$0780/$0781` | `clear_all_seg1_events:739-742`、`enter_password_body:1605-1671` | 事件是数据（`(addr,val)` 向量），落地在 `title/state.rs:270-278 apply_title_step`（`:273` `write_ram(addr,v)`）。迁它=事件机制 typed 化，属独立工卡；本批范围**不覆盖**这些生产端，故不宣称「面 A 全量清零」 |

## 五、已知缺口（不是本批引入，迁移不改变它）

ROM `WritePPUByte`（07:C36B）满缓冲时落到 `EndVRAMStruct`（07:C376）：把 `$00` 写回**段头**并 `pla/pla`
弹栈**中止整个例程**（丢弃半截段）。Rust `prep_ppu_palette_string`（`title/intro.rs:78-116`）：
头部三字节写入（行 90-93）在 `x>=0x4F` 时执行 `unported!("bank07:C36E-full")`（**panic 而非中止**）；
数据字节写入（行 99-111）**没有** `x>=0x4F` 守卫，`x` 可越界写到 `$07F0+`。
> 【S2 更正】迁移后行为变化：写入改走 `set_page_ram_byte`（`debug_assert!(off < 0x4F)`，`crates/legacy-core/src/frame/memory.rs:966`），
> 于是 debug 构建下该越界路由「静默写 `$07F0+`」变为 **panic**（实测消息「VRAMStructBuffer 偏移越界：79」）。
> 当前游戏流不可达（队列门要求 `index==0`、每 call 6 B），但「迁移前后同一行为」这句话对 debug 溢出路**不成立**，
> 已列为行为差异并留档；若后续要恢复静默语义，应在 `set_page_ram_byte` 之外另设显式钳位，而不是绕回 raw 写。
终止符（行 86-88）写 `0x07A1+x`，正常流里 `x == 已提交段头`，与 ROM `ldx VRAMStructBufferIndex`
等价；偏差只出现在满缓冲路径（头部 panic / 数据越界）。共享件 `write_ppu_byte_to_buffer`
（`:264-277`）实现了 ROM 的「写已提交索引 + 返回 None」语义，但 `prep_ppu_palette_string` 未用它。
⇒ **满缓冲路径未移植**，本批只保证迁移前后同一行为。

## 六、验收判据

1. **主棘轮**：`title/intro.rs` 生产面 `read_ram/write_ram` 31 → **0**（含 261-330 的 `write_vram_string` 族）；
   `title/bridge.rs` 17 → **14**。`data/status/raw_surface.json` 用 `python3 tools/raw_surface.py --write` 下调。
2. **no-raw-addr**：不触及（`no_raw_addr.py` 仍 PASS，title 监控族 0 增量）。
3. **变异红测**（至少各一条）：
   - 终止符写地址 `set_page_ram_byte(x,…)` → `x+1`：intro 现有 `terminator_byte_assertion_standalone` 应红（前提：`write_vram_string` 也纳入本批迁移，见 §2 范围）。
> 【S2 更正】原测在缓冲区该处默认 0 的前提下**未红**（变异不可见），故补两条预填 0xAA 哨兵的测：
> `terminator_lands_exactly_at_x_and_leaves_next_byte`（断言恰写 x、x+1 不动）与
> `prep_ctrl_zero_terminator_writes_current_index_only`（`ctrl==0` 路）。补齐后两条变异均实测红，判据成立。
   - `star_palette_switch` 目标 `$3F19`→`$3F1A`：title 差分/trace 测试应红。
4. **回归**：`cargo test -p legacy-core --lib`、`cargo test --workspace` 全绿；`gates/cli.py check` PASS；
   `gates/cli.py trace`（L1-L3）与 L4 抽样不回退。

## 七、S2 实施与读数

**新增访问器**（`crates/legacy-core/src/frame/memory.rs`，紧邻 `set_page_ram_byte` 之后）：

| 访问器 | 地址 | 用途 |
|---|---|---|
| `ptr00_lo()` / `ptr00_hi()` | `$0000/$0001` | 读 PPU 目标或行计数 |
| `set_ptr00_hi(v)` | `$0001` | `DisplayInputCharacters` 的 `inc $01`（不碰 `$00`） |
| `set_ptr02_lo_hi(lo,hi)` / `ptr02_lo()` / `set_ptr02_lo(v)` | `$0002/$0003` | `Temp02_PaletteSource` 源指针 |
| `intro_star_offset()` / `set_intro_star_offset(v)` | `$00C3` | 星调色板表游标 |

**迁移点**：`title/intro.rs` 生产面 31 处清零（`star_palette_switch` 的 16 帧门/队列门/表游标/两组 temp、
`prep_ppu_palette_string` 的 `$07A1` 写与游标回写、`write_vram_string` 及其共享件
`write_ppu_byte_to_buffer`/`end_vram_struct`）；`title/bridge.rs` 的 `DisplayInputCharacters` 改
`set_ptr00_lo_hi(0,0)` + 每行 `set_ptr00_hi(row+1)`（不再整对重写 `$00`）。

**变异实测**：

| 变异 | 结果 |
|---|---|
| 数据字节写 `x → x+1` | `title::intro::tests::star_palette_produces_two_stream_chunks` 红 |
| 调色板目标 `$3F19 → $3F1A` | 同上红 |
| 终止符写 `x → x+1`（迁移前） | **未红**（缓冲区该处本为 0）⇒ 当时不据此声称覆盖 |
| 终止符写 `x → x+1`（补哨兵测后） | `terminator_lands_exactly_at_x_and_leaves_next_byte` / `prep_ctrl_zero_terminator_writes_current_index_only` **两条均红** |
| `AddYToPtr02` `+5 → +6` | `star_palette_produces_two_stream_chunks` 红（新增 `$02/$03` 断言前**未红**，复核 B 指出） |

**读数**：`title/intro.rs` 生产 `read_ram/write_ram` 31 → **0**；`title/bridge.rs` 17 → **14**；
`data/status/raw_surface.json` 883 → 846（同时回写第 2 批遗留：`pickup/spawn.rs` 37→26、
`world/room_draw.rs` 114→112）。`cargo test -p legacy-core --lib` 1288、`cargo test --workspace` 1492；
`gates/cli.py check` PASS=25/FAIL=0/SKIP=3/TOLERATED=1；`gates/cli.py trace` 不回退。
