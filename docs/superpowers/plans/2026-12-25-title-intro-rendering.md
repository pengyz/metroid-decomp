# P3：标题屏 + 开场（SamusIntro）渲染实现方案（对抗复核版）

- 日期：2026-12-25
- 状态：方案定稿（已整合 p3-auditor 终审 must-fix M1–M10 / should-fix S1–S7；待二轮复核 + 用户确认后实施）
- 关联：`docs/superpowers/plans/2026-12-22-task7-tas-parity-and-pixel-evidence.md`（Task7）、`docs/superpowers/plans/2026-12-24-fidelity-cost-review-and-repair.md`（P3 条目）、`docs/spec/modern-kernel-foundation.md`（阶段 1 范围）、`docs/spec/acceptance-paradigm.md`（验收口径）
- 用户指令：m68930「现在处理游戏开始画面缺 title、游戏完全无法玩的问题，用和 FCEUX 的逐帧对拍来做」；m69279「对抗复核给出实现方案」

## 0. 结论

- 目标可落地：标题背景/logo/文字、星、START/CONTINUE 菜单、开场 Samus 闪烁淡入所需的 ROM 资产**已全部在资产包**（`vram_intro`、`palette_stream(0, …)`、`intro_stars_data`/`intro_star_palettes`、`vram_start_continue`、各区域调色板流），`game-present-nes` 已有可复用的 tile/sprite/palette 渲染内核；**无门禁硬阻塞**（新解码在 `game-present-nes`，`game-present` 只加中立类型，`game-sim` 只加只读访问器）。
- 主要代价：① `game-present` 中立视图 + `game-app` 的 Mode/相位→视图分派；② 标题/菜单/开场三套投影与 CHR 集切换（标题需 `TITLE/INTRO_SPRITES/FONT_COMPLETE` 等）；③ 双对拍基线（标题无输入 / case-001 菜单 / TAS 路线开场）。
- **不是**「把标题画出来就行」：开场期间必须抑制 HUD/敌/门/电梯/Samus 侧身，且 Samus 只在奇数帧、Timer3<31 时以正面站姿按 4 档调色板淡入；标题调色板是 7 次可见步进（f100…f196），星是静态 40 精灵 + 8 组调色板每 16 帧轮换（`DecSpriteYCoord` 是死代码，星不移动）。
- 已知偏离、不在 P3 修：**A10** —— sim 的 `TitleFlow` 在 TAS 路线上 START 生效早 5 tick（sim 27@f9、22@f11；FCEUX 27@f14–15、22@f16–18），本方案把 TAS 路线的标题/菜单逐帧对拍**排除在严格判据外**（仅记录），开场对拍从 `intro_lock` 起（f160+）不受影响。

## 1. 范围

### 1.1 本方案交付

1. 标题屏：`PowerOn/IntroInit/IntroBackground/IntroFadeDelay/IntroFade/TitleReady` 六相位内的画面（黑屏 boot → 标题背景+星 → 7 步淡入 → TitleReady）。
2. START/CONTINUE 菜单（`StartTransition` 2 tick 黑屏 → `StartMenu` 文字、游标、Palette0C、清星/清背景）。
3. 开场 SamusIntro：`mode == Game && intro_lock_remaining > 0` 期间的渲染（起始房间背景 + 奇数帧正面 Samus + 4 档调色板淡入；无 HUD/敌/门/电梯），以及解锁后首个 gameplay 帧的正确恢复（区域 CHR + Palette01 + 全元素）。
4. 切换点：`game-app` 中立视图、`sim` 只读访问器（`intro_lock_remaining()/intro_lock_elapsed()` 或等价）、`game-present-nes` 解码/投影、`game-pc` 与 `game-contract --headless` 两条路径的 renderer/画面集切换、`reset` 后可重现。
5. FCEUX 逐帧对拍基线（调色板索引面）+ 工具 `tools/title_intro_diff.py` + findings。
6. 文档口径更正（Task7 方案「标题/Intro 范围外」改为由本方案覆盖；阻塞结论中的纠正项）。

### 1.2 不做

- ending/password 屏/GameOver/credits 渲染（不在本任务；sim 已有 `flow.mode`/`title_routine` 语义但无画面）。
- 标题 `TitleReady` 之后的 `FlashEffect`(5)/`METROIDSparkle`(6)/`CrossHair`(7–9) 等后续例程（FCEUX 约 f547+ 起；sim 未建模；**严格对拍窗口 ≤ f320**）。
- A1–A6 逻辑差；T1 全片通关（另线）；A10 的 sim 相位修复（只记录）。
- 不改门禁阈值/白名单；不在 strict 目录引入 NES 命名或地址常量。

## 2. 已核实的事实（FCEUX 逐帧 + ASM + 资产）

> 证据来源：FCEUX 2.2.3 实拍（`/tmp/fceux_titlenone/`、`/tmp/fceux_title/`、`/tmp/fceux_boot/`、`/tmp/fceux_play2/`、`/tmp/fceux_intro/`、`/tmp/fceux_blink/`；探针 `/tmp/title_probe.txt`、`/tmp/p3probe/{sig,staroff}.txt`、`/tmp/t7_full_o/oracle.jsonl` 的 `flow.title_routine`）；ASM `prg0_title.asm` / `prg7_engine.asm` / `areas_common.asm`；`sim::TitleFlow` 实测（`examples/title_timeline.rs` 已删，结论见 §2.1）。

### 2.1 时间线

无输入路线（与 `sim::{tick_count, title_phase()}` 逐 tick 对齐；tick == 显示帧）：

| tick/帧 | `title_routine` | `TitlePhase` | 画面 | 调色板流 | 星条目 |
|---|---|---|---|---|---|
| 1–7 | 255 | PowerOn | boot（PPU 上电，FCEUX 灰） | — | — |
| 8–14 | 0 | IntroInit | boot（FCEUX 白） | — | — |
| 15–17 | 1 | IntroBackground | 黑（屏关；f16/f17 星已放置、`iso` 1→2） | 0 | f16→@0（f17–34→@1） |
| 18 | 2 | IntroFadeDelay | 黑；`pending=1` 排队 | 0 | @1 |
| **19** | 2 | IntroFadeDelay | **标题首次可见**（背景+星，Palette00；logo/文字黑不可见） | 0 | @1 |
| 20–226 | 3 | IntroFade | 标题背景；**f100→流5、f116→6、f132→7、f148→8、f164→9、f180→10、f196→11**；f212 无变化 | 5…11 | 每 16 帧轮换 |
| 227+ | 4 | TitleReady | 标题（流11）+星；`iso` 继续每 16 帧 | 11 | 见公式 |

- **可见调色板变化帧**：`100, 116, 132, 148, 164, 180, 196`（7 次）；**f212 无可见变化**（f196 与 f211 截图同哈希；`PalSelectTbl` 最后两项同值）。`f18`/`f99`/`f115` 是 `pending` 写入拍，像素在下一帧才变。
- **星条目公式**：`t=16→@0；17..34→@1；t≥35→(2+floor((t-35)/16))%8`。`iso($C3)` 递增帧：16,17,35,51,67,83,99,115,131,147,163,179,195,211,227,243,259,275,291,307,…（每 16 帧）。无输入标题严格对拍窗口：**f19–f320**（≤307），boot f1–f18 与上电状态**不参与严格比较**。
- 标题每帧显示 NT0（偏移 `(0, 8)`，只占 256×224 可见区；NT1 不显示）。

TAS 路线（`movies/lordtom-metroid-100p.inputlog`，f1 cmd=01 softreset、f9/f18 START）：`title_routine` 0@f8–13、27@f14–15（黑）、22@f16–18（菜单）、f19 起 `mode=game`。**sim 的 `TitleFlow` 为 27@f9–10、22@f11–18** → 相位差 5 tick（A10，见 §1.2/§9）。

### 2.2 标题屏

- 背景：`vram_intro` 1066B/35 条记录（写 NT0 `$2000-$23FF`）；NT1 记录是镜像（`$2488→$2088` 等），不显示。内容：地面行 23–29、METROID logo（`$2103` 起 6 行×26B + 28B 首行）、`PUSH START BUTTON`（行 17）、`© 1986 NINTENDO`（行 19）、属性表。
- 调色板：标题流 = `palette_stream(0, idx)`（每条完整写 `$3F00-$3F1F`）：`idx 0`=Palette00（黑，logo/文字不可见）；`5..11` 淡入步；`12`=Palette0C（菜单）；`13..` 其余。`idx` 与可见帧的映射：`<100→0`、`100–115→5`、`116–131→6`、`132–147→7`、`148–163→8`、`164–179→9`、`180–195→10`、`≥196→11`。
- 星：`intro_stars_data` 160B = 40 星（OAM 槽 24–63；每星 `[Y, tile, attr, X]`；tile `$CC–$FF` 来自 `INTRO_SPRITES` GFX；attr `0x22/0x63/0xA2/0xE2` 等 → 精灵 pal 2/3、priority=1、显示 y=OAM+1）。**星不移动**（`DecSpriteYCoord` 死代码：`SpriteLoadPending` 从不写 1）。颜色由 `intro_star_palettes()` 的 8 组条目经 `StarPaletteSwitch` 写 `$3F19..1B`（pal2 c1–c3）与 `$3F1D..1F`（pal3 c1–c3）轮换。
- CHR 集（标题）：`TITLE 21`、`INTRO_SPRITES 20`、`FONT_COMPLETE 23`、`FONT_HUD 24`、`SOLID_0FC0 25`、`SOLID_1FC0 22`、`SAMUS 0`（`init_title_gfx`）。

### 2.3 START/CONTINUE 菜单

- `StartTransition`(27) 2 tick 黑屏 → `StartMenu`(22)：`ClearAll`（屏关、清 NT 填 `0xFF`、**清全部 64 OAM**→星消失、Scroll=0、PPUCTRL 回 NT0）→ 写 `vram_start_continue`（`START`@`$218C` 行12列12、`CONTINUE`@`$21EC` 行15列12；黑底）→ `pending=Palette0C+1`（流 12）→ 开屏。
- 游标：OAM0，`x=$50`，`y=$60`（START）/`$78`（CONTINUE），`tile=$6E`，`attr=$03`（精灵 pal3）；**菜单 age≥2 才出现**；确认 START 的该帧不画游标（`ChooseStartContinue` 先取 `StartContinue` 再 `Finalize` 清 `$100` 区）。SELECT 切换 `start_continue`（OAM0 y）。
- 菜单已有 `flow.title_phase()/title_routine()/continue_selected()`，无需新 sim 状态；需要 `title_phase` 的 age（进入 `StartMenu` 的 tick 数）或由上一 tick 相位推导（`StartTransition` 的最后一 tick 为 age 0）。

### 2.4 开场 SamusIntro

- 进入：`mode == Game` 且 `intro_lock_remaining > 0`（或等价 `intro_lock_elapsed < intro_lock_total`）。起始房间（area 0 / room 9）+ 区域基础调色板（`palette_stream(1,0)`）+ `Palette13..16` 的 Samus 精灵调色板。
- 锁定内每 tick：`EraseAllSprites`（无 HUD/敌/门/电梯/投射物）；房间背景照常；`Samus status` 初值 `0x14`（`_id_Palette13+1`），`Timer3` 从 44 起每 10 tick 减 1；`Timer3 ≥ 31` **不画 Samus**；`Timer3==30/20/11/4` 时 `status+1` 且 `pending=旧 status` → 下一帧应用调色板 `Palette13/14/15/16`；**仅奇数 tick 画 Samus**（正面站姿 `ANIM_STAND` 对应 `ObjFrame_SamusFront` 帧；`x=128,y=176`）。完成拍（`Timer3=0`，奇 tick）仍按开场画（正面 Samus+房间）；**下一 tick** 才切到 gameplay 全元素 + `Palette01`（`SelectSamusPalette`）。
- 相位规则（与双路线无关的纯函数，`elapsed = intro_lock_total - intro_lock_remaining`，`elapsed` 自 ready 后为 0）：
  - `t3 = 44 - floor((elapsed + 3)/10)`（上下界 0..44）；
  - `t3 ≥ 31` → 不画 Samus；`t3 ≤ 30` → 画（仅奇 tick）；stage：`t3 ≤ 4 → P16`、`≤ 11 → P15`、`≤ 20 → P14`、其余 `P13`（`Palette13..16` = Brinstar 流 19..22，只改 `$3F11..13`：(04,09,07)/(05,09,17)/(06,0A,26)/(16,19,27)）。
  - TAS 路线（ready 30 / 总 438）：elapsed 137/237/327/397 = t3 30/20/11/4；首 Samus tick 167；完成拍 tick 467；引擎 tick 468。
  - 标准路线（case-001 press 310/350）：ready 362 / 总 440；首 Samus ~f497（elapsed 135 → t3 31? 待 P3-0 探针校准：auditor 记 f497，需以 `t3/status` 实测为准；若与 `t3=44-(elapsed+3)/10` 有 ±2 偏差，则以 FCEUX 探针表修正公式，**不要**回退成硬编码帧号）。
- `intro_lock_elapsed()` 需新增 sim 只读访问器（或 `intro_lock_total()` + `intro_lock_remaining()` 推得）。

### 2.5 素材接口（已存在）

- `game_data::assets`：`vram_intro()`、`palette_stream(bank, idx)`、`intro_stars_data()`、`intro_star_palettes()`、`vram_start_continue()`、`gfx_info`/`gfx_block`；标题 GFX id：`21/20/23/24/25/22/0`；`obj_anim_index_tbl()`（`ANIM_STAND=7`→`ObjFrame_SamusFront`）。
- `game-present-nes`：`parse_vram_struct`、`RoomPalette{bank,bytes}`、`apply_palette_stream(&mut [u8;32], bank, index)`、`colors_from_palette_bytes`、`NesRenderer::{new,for_area,with_gfx_ids,render_scrolled}`、`NesSceneProjection`、`present::palette_bank`。
- `game-app`：`view::{scene_view, project_scene}`；`session::SimSession{render, render_with}`；`game-present`：`PageGrid{columns,rows,cells}`、`TileGrid`、`TileRef{tile,palette}`、`Sprite{x,y,tile,palette,flip_horizontal,flip_vertical,priority}`、`Scene{background,sprites,palette_background,palette_sprite,backdrop}`、`SceneView{area,palette_request,scroll_x,scroll_y,display_page,horizontal,smooth,active_page,layout,other_layout,player,enemies,doors,elevator,frame_count,hud_sprites}`、`PlayerView{position_x,position_y,animation_reset_index,animation_frame}`、`SceneProjection`、`Renderer`。

### 2.6 已纠正的错误口径（早期草案/子代理报告，禁止再引用）

| 错误 | 正确 |
|---|---|
| Samus `status` 0x20..0x24、Palette17/18 淡入 | `0x14..0x18`；`Palette13..16`（`$3F11` 3 字节）；0x18 的 `FF` 表项不触发 |
| 开场首帧 `f31`、Samus 从 f31 起画 | `t3≥31` 不画；TAS 首 Samus f167，标准 f497；f467 仍是 SamusIntro，f468 才是首个 gameplay 帧 |
| 硬编码 `7.3s/f467` | 双路线：TAS ready 30 / 锁 438 / 引擎 468；标准 ready 362 / 锁 440 / 引擎 802；按 `intro_lock_*` 推导 |
| 星上升/移动 | 星静态；`DecSpriteYCoord` 死代码；只有 8 组调色板轮换 |
| 标题淡入 8 次/f212 变化 | 7 次可见变化（100..196）；f212 无变化 |
| 标题首可见 f18 或 f20 | **f19** |
| 菜单保留星/标题背景 | 菜单清全部 OAM 与 NT，黑底两行文字 + 游标 |
| 用 `0x2400/0x3F00` 等 hex 写在 `game-app`/`game-present` | 门禁 FAIL；解码/常量只能在 `game-present-nes` |

## 3. 分层设计

分层原则：`game-sim` 不出现 NES 概念（仅只读访问器）；`game-present` 中立视图/场景类型（无 NES 词、无 hex）；`game-app` 只做「sim 模式/相位 → 视图」的纯分派；全部标题/开场素材解码、调色板流、tile/sprite 装配在 `game-present-nes`；`game-pc` 与 `game-contract` 只负责切换 renderer 与画面集。

### 3.1 `game-present`（中立类型）

- `pub enum ScreenKind { Title, Menu, Intro, Game }`。
- `pub struct TitleView { pub visible: bool, pub fade_step: u8, pub star_phase: u8 }`（`fade_step` 0..7 = 可见流 `{0,5,6,7,8,9,10,11}`；`star_phase` = 星调色板条目 `0..7`；`visible=false` 表示 boot 黑屏）。
- `pub enum MenuSelection { Start, Continue }`；`pub struct MenuView { pub selection: MenuSelection, pub show_cursor: bool }`。
- `pub struct IntroView { pub area: u8, pub scroll_x: u8, pub scroll_y: u8, pub layout: PageGrid, pub display_page: u8, pub horizontal: bool, pub smooth: bool, pub samus: Option<PlayerView>, pub samus_palette_stage: u8 /* 0=base, 1..4=P13..P16 */, pub tick_parity: bool }`。
- `pub enum ScreenView { Game(SceneView), Title(TitleView), Menu(MenuView), Intro(IntroView) }`。
- `SceneProjection::project(&mut self, view: &ScreenView) -> (Scene, i32, i32)`（替换原 `&SceneView` 签名；`game-app` 的 `StubProjection`、`game-contract/tests/scene_projection.rs`、`game-app` 测试同步改）。
- `Renderer`：加 `fn select(&mut self, _kind: ScreenKind) {}`（默认 no-op；`NesRenderer` 实现 `select` 切 CHR 集；`StubRenderer` 无需改）。`render/render_scrolled` 不变（`Scene` 已含背景/精灵/调色板）。
- 约束：本 crate 仍禁 NES 词（`vram/oam/ppu/nmi/bank/...`）与 hex 地址（`0x...`）——只有纯类型；`cargo test -p game-present` 既有测试保持。

### 3.2 `game-sim`（只读访问器，不改行为）

- `pub fn intro_lock_remaining(&self) -> u32`（已有字段 `intro_lock_remaining`，仅加访问器）；新增 `pub fn intro_lock_total(&self) -> u32`（在进入锁定拍存 `INTRO_LOCK_BASE_TICKS + timer_delay` 的快照字段；`reset` 时清 0）——或等价 `intro_lock_elapsed()`。**不改 tick 逻辑**；`cargo test -p game-sim` 不新增行为断言，仅加访问器测试（ready 后 total=438/440、remaining 递减）。
- `title_phase()`/`title_routine()`/`tick_count()`/`mode()`/`continue_selected()` 已存在，直接复用（视图层用 `tick_count` 奇偶 + `intro_lock_*` 算 `stage`；**不**新加 `t3` 到 sim，除非 P3-0 证明标准路线公式与 TAS 不一致且必须由 sim 暴露同源相位——此时只加派生只读访问器，不加状态机）。
- 严格目录（`game-sim/src`）：不得出现 `vram/oam/ppu/0x3F00/0x2400` 等；不做标题渲染相关常量。

### 3.3 `game-app`（view 分派，纯函数）

- `pub fn screen_kind(sim: &Sim) -> ScreenKind`：`Mode::Title` → `title_phase()` 映射（`TitleReady/IntroFade/IntroFadeDelay/IntroBackground/IntroInit/PowerOn/StartTransition` → `Title` 或 `Menu`；`StartMenu` → `Menu`）；`Mode::Game && intro_lock_remaining>0` → `Intro`；否则 `Game`。其余模式（`GameOver/Password/Ending` 等）→ `Game`（按现状，不新增画面；记录为范围外，`mode` 未建模画面）。
- `pub fn screen_view(sim: &Sim, smooth: bool) -> ScreenView`：Title → `TitleView`（`visible = tick >= 19`；`fade_step` 由 titre/tick 表；`star_phase`）；Menu → `MenuView`（`selection = continue_selected()`；`show_cursor` 由 menu age）；Intro → `IntroView`（起始房 `scene_view` 的 background 字段 + Samus 正面帧 + stage + `tick_parity`）；Game → `SceneView`（现有 `scene_view`）。
- `project_scene(sim, projection, smooth)`：`projection.project(&screen_view(sim, smooth))`。
- 规则表（纯函数，可用 tick 常量表达；避免 NES 术语与 hex）：
  - `title_visible(tick) = tick >= 19`；
  - `fade_step(tick) = if tick<100 {0} else if tick<116 {1} else if tick<132 {2} else if tick<148 {3} else if tick<164 {4} else if tick<180 {5} else if tick<196 {6} else {7}`；
  - `star_phase(tick) = if tick<16 {0} else if tick<17 {0} else if tick<35 {1} else {((2 + (tick-35)/16) % 8) as u8}`；
  - menu age：进入 `StartMenu` 后 0,1,…（`show_cursor = age >= 2`）；`StartTransition` 2 tick 黑屏（`visible=false`）。
  - intro：`elapsed = total - remaining`；`t3 = 44 - ((elapsed + 3)/10)`（钳 0..44）；`samus = if t3 <= 30 && tick%2==1 { Some(front) } else { None }`；`stage = match t3 { 0..=4 => 4, 5..=11 => 3, 12..=20 => 2, _ => 1 }`（`t3>=31` 不画）。
- 单测（`game-app`）：TAS 路线 tick 1..470 的 `ScreenView` 序列锚点（18/19/99/100/116/132/148/164/180/196/212/227；167/168/267/357/427/467/468）；标准路线（310/311/312/350/351/362/497/801/802，P3-0 后冻结）；boot 黑屏；菜单 `show_cursor` age；`screen_kind` 映射。

### 3.4 `game-present-nes`（解码 + 投影 + CHR 集）

- 新模块 `title.rs`（或并入 `scene.rs`）：预解码
  - `TitleAssets { background: TileGrid, stars: Vec<Sprite>, menu: TileGrid, cursor: Sprite }`；
  - `title_palette(fade_step, star_phase) -> ([bytes;32], [[Rgb;4];4], [[Rgb;4];4], Rgb)`：`bytes = parse(palette_stream(0, stream_index))`（完整 `$3F00-$3F1F`）；再叠加星调色板：`bytes[0x19..0x1C] = intro_star_palettes()[entry*?..]`、`bytes[0x1D..0x20] = …`（entry 布局从 `intro_star_palettes()` 读，测试锚定）；`colors_from_palette_bytes`。
  - `intro_palette(stage) -> …`：base = `palette_stream(1, 0)`；`stage 1..4` 叠加 `Palette13..16`（即 Brinstar 流 19..22）到 `bytes[16..32]` 的 sp0 区（只写 `$3F11..13` = bytes[17..20]）。
  - `TitleMenu`：菜单 `TileGrid`（32×30，`0xFF` 填充 + `vram_start_continue` 的 20 字节写到 `$218C/$21EC`）；游标精灵（`x=0x50`, `y=0x60` 或 `0x78`, tile `0x6E`, palette 3, priority 1）。
  - 房间背景复用 `NesSceneProjection` 的 `background_grid(layout, display_page, scroll, offset)`；开场投影到 `Scene`：background = 起始房（`IntroView.layout`，`scroll_x/y=0`，`display_page`），sprites = `[samus front]`（或空），palette = `intro_palette(stage)`；`samus` 精灵帧用 `PlayerView` 的 `animation_frame`（= `ObjFrame_SamusFront` 帧号，从 `obj_anim_index_tbl`/`ANIM_STAND=7` 得到；**P3-0 核实为 7**）。
  - `apply_palette_stream` 当前是私有 `fn`；`RoomPalette` 增 `pub fn set_title(stream_index)`/`pub fn apply_stream(stream_index)` 或提供 `pub(crate) fn palette_bytes_from_stream(bank, index) -> Option<[u8;32]>` 供 title 模块复用（最小改动；不改现有 `for_area/apply_request` 语义）。
- `NesRenderer`：`select(&mut self, kind)`：`Title/Menu → self.gfx = title_gfx_ids()`（重建 CHR：`SAMUS 0`+`TITLE 21`+`INTRO_SPRITES 20`+`FONT_COMPLETE 23`+`FONT_HUD 24`+`SOLID_0FC0 25`+`SOLID_1FC0 22`）；`Intro/Game → if gfx != area gfx { rebuild }`（开场用区域 CHR）。`for_area/new` 保持兼容（默认 Game）；`new()` 仍是 Brinstar。`NesSceneProjection::project(&ScreenView)` 分派：Title/Menu → 新投影；Intro → 开场投影；Game → 现有 `project_scene_view`。
- 渲染语义注意：标题 `render_scrolled(&scene, 0, 8)`（FCEUX 256×224 对应行 8..231）；星 8×8 精灵（现有 renderer 已支持 8×8 小精灵与 priority）；NT1 不画（仅 NT0 32×30）。
- 单测（`game-present-nes`）：标题背景关键瓦/哈希锚点（`TITLE` 集）；调色板流映射（step 0→0、1→5…7→11）；`intro_palette` sp0 c1..c3；菜单网格（`$218C`/`$21EC`、0xFF 填充）；游标 y；星列表 40 项（tile/palette/priority/x/y）；`select` 后 CHR 大小。

### 3.5 `game-pc` / `game-contract`（接线）

- `game-pc::main.rs::run_window`：每 tick（或 `screen_kind` 变化时）`renderer.select(kind)`；仍 `session.render_with(&mut renderer)`；`--scale/--fps/--tas-sched` 不变；reset 后 `screen_kind` 回 Title → `select(Title)`；`area_renderer(area)` 保留（Game/Intro 用区域集）。
- `game-contract/src/runner.rs`：t1/t7 只 `capture-impl`/headless → 后台渲染无用；为一致性可 `renderer.select(kind)`（或按 `ScreenKind` 建 `NesRenderer`）；**不做像素输出**（`--shot` 路径若有也走 `select`）。
- `game-app/src/session.rs`：若 `SceneProjection` 签名改 `&ScreenView`，`SimSession::render/render_with` 用 `screen_view`；暴露 `screen_kind()` 供 pc 用（或 `game-pc` 直接调 `game_app::view::screen_kind(session.sim())`）。

### 3.6 门禁合规（M7）

- `gates/architecture_boundary.py`：strict 目录 = `game-domain/src`、`game-sim/src`、`game-present/src`、`game-app/src`；`game-present-nes` 豁免；`game-data` 不加代码；`crates/game-app` 只可出现 `tick/title/phase/mode` 等领域词（**不得** `vram/oam/ppu/nmi/bank/0x…`）。命名表/PPU 概念留在 `game-present-nes`；`game-present` 只用 `TileGrid/Sprite/Scene` 等既有中立词。
- `python3 gates/architecture_boundary.py` strict=0 必须保持；`python3 gates/cli.py check` PASS；新增测试数后按流程 `baseline update rust_test_count`。

## 4. FCEUX 逐帧对拍方案

- **比较面**：FCEUX `emu.getscreenpixel(x, y, true)` 返回的**调色板索引 `p`**（0..63），256×224；modern 侧从 `Scene`（调色板索引 `bytes` + tile/sprite 映射）生成同尺寸索引面。避开 RGB 调色板表差异（L4 旧口径），直接对「用了哪个 NES 颜色」。
  - FCEUX 采集：新脚本 `tools/title_probe.py`（或扩展 `fceux_lag_frames.py` 的 probe 模式）输出每帧 `p` 面（`p` 索引）或逐帧 PNG + 索引二进制；输入路径用 `oracle_driver` 的 Lua 模板（支持 `cmd` softreset；`fceux_capture.py` 不处理 cmd，勿用）。
  - modern 侧：`cargo run --example`/测试内直接 `Scene → index 面`（新增 `game-present-nes` 测试辅助或 `tools/title_intro_diff.py --modern` 读 headless 截图？——**无 RGB 的索引面**需经 `NesRenderer` 的调色板索引输出；实现 `present.rs` 的 `render_indices(scene) -> Vec<u8>`（cfg(test)/feature 或公开辅助），由 `game-pc`/测试调用；`tools/title_intro_diff.py` 可调一个 `cargo test -- --nocapture` 或专用 binary）。
- **场景与帧清单**：
  - `title-none`（无输入，frames 320）：严格帧 `19, 20, 40, 98, 100, 115, 116, 131, 132, 147, 148, 163, 164, 179, 180, 195, 196, 211, 212, 227, 243, 259, 275, 291, 307`（+ 逐帧全比对 19..320）。
  - `title-start`（case-001：f310 START、f350 START；frames 370）：严格帧 `310..370`（菜单文字/游标/确认），以及 `354..` 游戏/开场（见下）。
  - `intro-tas`（TAS：f9/f18 START）：严格帧 `160..470`（开场：f167 首 Samus、f168/267/357/427 调色板步、f167/168 奇偶、f467 完成拍、f468 首 gameplay）；FCEUX 采集 122700 的全片 raw 已有，但 `p` 面需对 `frames 480` 子段重采。
  - `intro-std`（case-001）：严格帧 `490..810`（开场 + 恢复）。
- **boot 不严格**：f1–f18（PPU 上电态）；`title-start` 的 f310–f320 受 A10 影响（sim 标题相位差）→ 记录不严格；`intro` 段从 `intro_lock` 起严格。
- **通过判据**：上述严格帧 **p 面逐像素 100% 相同**（含星/调色板/tile/精灵位置/8×8 尺寸/priority 着色）；逐帧脚本报告首个差异帧+差异像素坐标/期望/实际，失败非零退出。A10 涉及的 TAS 标题帧（f1–f18）只记录在 findings。
- **不做**：L4 RGB 白名单调整；不把像素对拍当全流程验收门（仍是 P3 专项 smoke；T1 事件轴/结局级硬门另线）。

## 5. 实施步骤（每步独立 commit + 验证；顺序按依赖）

- **P3-0 基线采集与口径冻结**（tools + findings 草稿；不动生产代码）
  - 写 `tools/title_probe.py`（FCEUX Lua：无输入 `title-none`、case-001 `title-start`、TAS `intro-tas` 短段；输出每帧 p 面 + `title_routine/timer3/status/pending/iso` 表到 `/tmp/` 与 `docs/findings/` 摘录）。
  - 核实并冻结：标题可见过渡帧（100/116/…/196；212 无变化）；星条目；首 Samus 帧与调色板步（TAS 167/168/267/357/427/467/468；标准 497/…/802 及 `t3` 公式校准）；菜单首可见帧/游标 age/确认帧（case-001）。
  - 产出：`docs/findings/title-intro-baseline.md`（帧表+探针命令+参考文件位置/哈希）；更新本方案 §2 的「待核」项。
  - 验证：探针可复跑；与既有 `/tmp/fceux_titlenone` 图哈希一致（spot-check f40/f300）。
- **P3-1 `game-sim` 访问器 + `game-present` 中立视图 + `game-app` 视图时间线**
  - 加 `Sim::intro_lock_total()/intro_lock_remaining()`（及 reset 清 0）；`game-present` 新类型 + `SceneProjection`/`Renderer::select` 签名；`StubProjection` 同步；`game-app::view::{screen_kind, screen_view}` + 时间线单测（`cargo test -p game-app -p game-sim -p game-present`）。
  - 验证：既有测试全绿（2269+新增）；`architecture_boundary strict=0`；`gates/cli.py check` PASS；无行为改动（t1/t7 impl 不重跑也可，运行 `cargo test -p game-sim` 确认）。
- **P3-2 `game-present-nes` 标题/菜单/开场解码与投影**
  - `title.rs`（assets 预解码、palette 流映射、星、菜单、intro 调色板）、`NesSceneProjection::project(&ScreenView)` 分派、`RoomPalette` 复用/扩展、`NesRenderer::select` CHR 集、`render_indices` 测试辅助。
  - 单测：golden（标题 p 面/关键像素、星列表、菜单网格、intro 调色板、select 后 CHR）。
  - 验证：`cargo test -p game-present-nes`；strict=0；check PASS。
- **P3-3 `game-pc` + `game-contract` 接线**
  - `run_window`/`runner` 调 `select(screen_kind)`；reset 回标题集；`--tas-sched` 窗口可看标题/开场。
  - 验证：窗口手动冒烟（Enter 两次→菜单→游戏：标题/开场画面正常；截图 `/tmp/p3_*.png`）；headless 契约输出不因 renderer 切换而变（对比 t7-5000 impl 无差异或重跑一致）。
- **P3-4 FCEUX 逐帧对拍**
  - `tools/title_intro_diff.py`：读 FCEUX p 面 + modern 索引面，逐帧比对/报告；跑 `title-none`/`title-start`/`intro-tas`/`intro-std`；修差异至全过；保存首轮/终轮报告与图片。
  - 验证：严格帧 100% 相同；报告附在 findings。
- **P3-5 文档/门禁/收尾**
  - `docs/findings/title-intro-rendering.md`（帧表、对拍结果、命令、A10 记录、范围外缺口）；更正 `2026-12-22-task7...` 中「标题/Intro 范围外」口径（加注：P3 方案 `2026-12-25-title-intro-rendering.md` 覆盖）；`2026-12-24-fidelity-cost-review-and-repair.md` P3 进度更新；本方案状态改为已实施。
  - 删除临时脚本（保留 `tools/title_probe.py`/`tools/title_intro_diff.py` 若作为可复跑仪器，需纳入 tools 与文档）；`cargo test --workspace`；`gates/cli.py check`；baseline update（若测试数增）；提交；独立 verifier 复核（对拍证据/门禁/无残留）。

## 6. 风险与回退

- **A10（TAS 标题相位差）**：若用户要求 TAS 标题/菜单也逐帧一致，需另立任务修 `TitleFlow` 的 START 生效相位（探针验证「慢迭代首帧采样、迭代结束消费」假说）；本方案明确不做，且不把该段放入严格判据。
- **标准路线 `t3` 公式**：若 P3-0 证实 438/440 两路线下 `t3( elapsed )` 不一致，优先由 sim 暴露与 `Timer3` 同源的只读派生量（`intro_timer()`），而不回退为硬编码帧号；改动范围限于 sim 只读 + `game-app` 规则。
- **调色板索引面**：`render_indices` 需与 `NesRenderer` 现有 RGB/priority/bg-palette 逻辑严格同源（同一套 `pattern_pixel`/`tile & 0xFF`/8×16 与 8×8 规则）；若索引面与 RGB 渲染不同源会假阳性 → 单测同时断言 RGB 与索引一致（由索引 + `RoomPalette.colors()` 重算 RGB 后比对）。
- **门禁误报**：`game-app` 若出现 `0x218C` 之类的常量即 FAIL → 全部放 `game-present-nes`；`game-sim` 只加访问器。
- **回退**：每步独立 commit；`game-present` 类型变更若导致测试大面积失败，可先保留 `SceneProjection` 旧方法并新增 `project_screen` 默认分派（但不得两套并存超过本任务；P3-5 清理）。`renderer.select` 默认 no-op 保证旧路径可回退。
- **性能**：`TitleAssets` 每帧不重解析（`OnceLock`/构造时缓存）；星列表预构造。

## 7. 验收判据（DoD）

- [ ] `title-none`、`title-start`、`intro-tas`、`intro-std` 严格帧的 p 面 100% 相同（`tools/title_intro_diff.py` rc=0），报告归档。
- [ ] `game-pc` 窗口冒烟：启动→标题（黑→标题+星→淡入）→Enter（2 次）→菜单（START/CONTINUE+游标）→Enter→新游戏→开场 7.3s（房间+奇数帧 Samus 闪烁+调色板淡入，无 HUD/敌）→解锁后 gameplay 正常；用户可看录屏（窗口路径）。
- [ ] `cargo test --workspace` 全绿（含新增单测）；`gates/cli.py check` PASS；`architecture_boundary.py` strict=0；无调试残留/临时 examples（`git status` 仅预期文件）。
- [ ] `docs/findings/title-intro-rendering.md` 记录帧表、对拍结果、A10、范围外缺口；相关文档口径更正；独立 verifier verdict=pass。
- [ ] 范围外项显式记录：ending/password/GameOver/credits、标题 f547+ 特效、A1–A6/A10 未修。

## 8. 待用户确认 / 遗留

1. A10（TAS 标题/菜单相位差 5 tick）是否另立任务修 sim TitleFlow；本方案仅记录。
2. boot f1–f18 用确定性黑屏（不严格对拍）是否接受。
3. 开场 `t3` 公式若在标准路线与 TAS 不一致，是否接受在 sim 增加派生只读访问器（不改逻辑）。
4. 本方案实施顺序：先 P3-0 基线，再 P3-1..P3-5；是否按此顺序直接落地（P3-1 起需用户/复核确认后开工）。

## 9. 参考

- ASM：`refs/m1disasm/SRC/prg0_title.asm`（TitleRoutinePtrTable、StartContinueScreen15/1B、ChooseStartContinue、METROIDFadeIn、LoadPalData、@PalSelectTbl、StarPaletteSwitch、IntroStarPalettePtrTable、PrepPPUPaletteString、DrawIntroBackground）、`prg7_engine.asm`（SamusIntro、SamusInit、CheckPaletteWrite、SelectSamusPalette、InitTitleGFX、CheckStartButton?、SetSamusAnim/ObjFramePtrTable）、`areas_common.asm`（WritePPU*、Finalize/StartContinue 清 `$100`）。
- 资产：`crates/game-data/src/assets.rs`（vram_intro/palette_stream/intro_stars_data/intro_star_palettes/vram_start_continue/obj_anim_index_tbl）；`refs/m1disasm/SRC/data_tables.asm`（PaletteStreams/ObjFramePtrTable/IntroStarPalette/IntroStarPalettePtrTable）。
- 工具：`tools/fceux_lag_frames.py`（FCEUX Lua 探针骨架、`run_fceux_lua` 经验：避免尾部 `end` 前嵌 `function`、用 in-ram 计数器不依赖回调层）、`tools/fceux_capture.py`、`tools/contract/oracle_driver.py`。
- 参考帧：`/tmp/fceux_titlenone/`、`/tmp/fceux_title/`、`/tmp/fceux_boot/`、`/tmp/fceux_play2/`、`/tmp/fceux_intro/`、`/tmp/fceux_blink/`；探针 `/tmp/title_probe.txt`、`/tmp/p3probe/{sig,staroff}.txt`。
- 审计报告：`/tmp/p3-audit.md`（M1–M10/S1–S7 条目与本方案 §2/§3/§4 对照）。
- 方案：`docs/superpowers/plans/2026-12-22-task7-tas-parity-and-pixel-evidence.md`、`2026-12-24-fidelity-cost-review-and-repair.md`。
