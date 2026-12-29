# P3：标题屏 + 开场（SamusIntro）渲染实现方案（对抗复核版 v2）

- 日期：2026-12-25（v2：整合 p3-auditor 二轮复核 must-fix MF1–MF11 / should-fix SF1–SF11；v1 commit `df296dff`）
- 状态：**已实施完成（P3-0…P3-5，2026-12-25）**；用户 m69734「全部接受，继续」批准开工；P3-5 按独立对抗复核 `verifier-p3` 首轮 FAIL 的 B1–B10 意见修订（见 §10 修订记录），待复验
- 关联：`docs/superpowers/plans/2026-12-22-task7-tas-parity-and-pixel-evidence.md`（Task7）、`docs/superpowers/plans/2026-12-24-fidelity-cost-review-and-repair.md`（P3 条目）、`docs/spec/modern-kernel-foundation.md`（阶段 1 范围）、`docs/spec/acceptance-paradigm.md`（验收口径）
- 用户指令：m68930「现在处理游戏开始画面缺 title、游戏完全无法玩的问题，用和 FCEUX 的逐帧对拍来做」；m69279「对抗复核给出实现方案」
- 复核证据：一轮 `/tmp/p3-audit.md`、二轮 `/tmp/p3-audit-r2.md`（MF1–MF11/SF1–SF11 与探针复现命令见该文件 §F；探针 `/tmp/audit_r2/`、`/tmp/audit_r2m/`、`/tmp/audit_r2s/`）

## 0. 结论

> **状态（2026-12-25）：已实施完成**（P3-0 `3b30463d`、P3-1 `7402eb6b`、P3-2/3/4 `72bbbea8`、P3-5 `1460f929` + 复验文本勘误见后续提交；结果与例外见 `docs/findings/title-intro-rendering.md`）。P3-5 独立 verifier 首轮 FAIL（仅文档/记录类 B1–B10）→ 修订；第二轮复验实现/测试/报告/门禁全 PASS，仅剩文档文本勘误（R1–R6）→ 已逐条修正，待终验。

- 目标可落地：标题背景/logo/文字、星、START/CONTINUE 菜单、开场 Samus 闪烁淡入所需资产**已全部在资产包**（`vram_intro`、`palette_stream(0, …)`、`intro_stars_data`/`intro_star_palettes`、`vram_start_continue`、各区域调色板流、`obj_anim_index_tbl`），`game-render-nes` 已有可复用的 tile/sprite/palette 渲染内核；**无门禁硬阻塞**。
- 主要代价：① `game-render` 中立视图 + `game-app` 的 Mode/相位→视图分派；② 标题/菜单/开场/黑屏四类视图与 CHR 集切换（标题需 `TITLE/INTRO_SPRITES/FONT_COMPLETE` 等）；③ 双路线 + 三场景 FCEUX 逐帧基线（索引面 `p`）。
- **不是**「把标题画出来就行」：开场期间必须抑制 HUD/敌/门/电梯/Samus 侧身，Samus 只在奇数 tick 且 `t3<31` 时以正面帧 **7**（`ObjAnim_SamusFront=4` → `obj_anim_index_tbl()[4]=7`）按 4 档调色板淡入；标题调色板 7 次可见步进（f100/116/132/148/164/180/196），星调色板**被每次淡入流写回 base**、只在条目窗口内可见（见 §2.2）；`Game` 进入窗（player 尚为 None；像素帧 = tick+1）＝ 黑屏（TAS f20–28 / 标准 f352–360）→ 半写房间 1 帧（f29 / f361，P3 近似为完整房间，登记冻结）→ 完整房间（f30 / f362）。
- 已知偏离、不在 P3 修：**A10** —— sim `TitleFlow` 在 TAS 路线 START 生效早 5 tick（sim 27@f9、22@f11；FCEUX 27@f14–15、22@f16–18；进入 Game 的 tick 19 两边一致）。本方案把 **TAS 路线的标题/菜单逐帧对拍排除在严格判据外**（仅记录）；标准路线标题/菜单一致（FCEUX tr=27@310–311、22@312 == sim），严格对拍包含。

## 1. 范围

### 1.1 本方案交付

1. 标题屏：`PowerOn/IntroInit/IntroBackground/IntroFadeDelay/IntroFade/TitleReady` 六相位内的画面（boot → 标题背景+星 → 7 步淡入 → TitleReady）。
2. START/CONTINUE 菜单（`StartTransition` 2 tick 黑屏 → `StartMenu` 文字、游标、Palette0C、清星/清背景；游标规则见 §2.3）。
3. 开场 SamusIntro：`mode == Game && elapsed < total`（含完成拍）期间（起始房间背景 + 奇数 tick 正面 Samus + 4 档调色板淡入；无 HUD/敌/门/电梯），以及解锁后首个 gameplay 帧的正确恢复（区域 CHR + Palette01 + 全元素）。
4. 进入窗：`mode == Game && player.is_none()`（TAS tick 19–29 → f20–30；标准 tick 351–361 → f352–362）：`entering_remaining>1` 黑屏、`==1` 半写房间（P3 近似完整房间，登记冻结 1 帧）、`==0` 完整房间背景。
5. 切换点：`game-app` 中立视图、`sim` 只读访问器、`game-render-nes` 解码/投影/索引面/CHR 集、`game-pc` 与 `game-contract --headless` 接线、`reset` 后可重现。
6. FCEUX 逐帧对拍基线（调色板索引面 `p`）+ 工具 `tools/title_probe.py`/`tools/title_intro_diff.py` + findings。
7. 文档口径更正（Task7 方案「标题/Intro 范围外」由本方案覆盖；复核结论中的纠正项）。

### 1.2 不做（显式范围外）

- ending/password 屏/GameOver/credits 渲染：`LoadPasswordScreen/EnterPassword/PasswordDisplay/WaitForSTART/GameOver/Ending` 等相位**当前按 gameplay 投影（旧画面）**，不保证可见性，不作为回归判据；另立任务。
- 标题 `TitleReady` 之后的 `FlashEffect`(5)/`METROIDSparkle`(6)/`CrossHair`(7–9) 等后续例程（FCEUX **f540 起可见**（regs：`tr=5`@f538、`t3=8`、`pdi=1`@f539；f540 首闪帧）；sim 未建模；**严格对拍窗口 ≤ f539**）。
- A1–A6 逻辑差；T1 全片通关（另线）；A10 的 sim 相位修复（只记录、另立任务）。
- 不改门禁阈值/白名单；不在 strict 目录引入 NES 命名或 hex 地址。

## 2. 已核实的事实（FCEUX 逐帧 + ASM + 资产）

> 证据来源：FCEUX 2.2.3 实拍/探针（`/tmp/fceux_titlenone/`、`/tmp/fceux_title/`、`/tmp/fceux_boot/`、`/tmp/fceux_play2/`、`/tmp/fceux_intro/`、`/tmp/fceux_blink/`；`/tmp/title_probe.txt`；`/tmp/audit_r2/`、`/tmp/audit_r2m/`、`/tmp/audit_r2s/`；`/tmp/t7_full_o/oracle.jsonl` 的 `flow.title_routine`）；ASM `prg0_title.asm` / `prg7_engine.asm` / `areas_common.asm`；资产 `assets/metroid.pack` 解包核对。

### 2.1 时间线

无输入路线（与 `sim::{tick_count, title_phase()}` 逐 tick 对齐；tick == 显示帧）：

| tick/帧 | `title_routine` | `TitlePhase` | 画面 | 可见调色板流 | 星 override |
|---|---|---|---|---|---|
| 1–7 | 255 | PowerOn | boot（PPU 上电，FCEUX 全屏灰白） | — | — |
| 8–14 | 0 | IntroInit | boot（FCEUX 黑） | — | — |
| 15–17 | 1 | IntroBackground | 黑（屏关；星放置） | 0 | — |
| 18 | 2 | IntroFadeDelay | 黑；`pending=1` 排队 | 0 | — |
| **19** | 2 | IntroFadeDelay | **标题首次可见**（背景+星，Palette00） | 0 | 无（base） |
| 20–99 | 3 | IntroFade | 标题背景；星 34–49 @2、50–65 @3、66–81 @4、82–97 @5、**98 仅 1 帧 @6**、99 base | 0 | 见表 |
| 100–226 | 3 | IntroFade | **f100→流5、f116→6、f132→7、f148→8、f164→9、f180→10、f196→11**；f212 无变化（流写回 base） | 5…11 | 见表 |
| 227+ | 4 | TitleReady | 标题（流11）+星；`iso` 继续每 16 帧 | 11 | f226 起连续 16 帧 |

- **f1–18 boot 不参与严格比较**（PPU 上电态；FCEUX 灰白 f1–7、黑 f8–18；TAS softreset 路线 f1–3 为 255、f4–13 为 0）。
- **标题可见首帧 = f19**（f18 是 `pending` 写入拍，像素下一帧才变）。
- **可见调色板变化帧**：`100, 116, 132, 148, 164, 180, 196`（7 次淡入）；**f212 淡入值不变但星复位产生可见变化**（故也在变化帧里）。全部画面变化帧（P3-0 实测）：`35, 51, 67, 83, 99, 100, 115, 116, 131, 132, 147, 148, 163, 164, 179, 180, 195, 196, 211, 212, 227, 243, 259, 275, 291, 307`。
- **星调色板实际可见表（P3-0 实测，`docs/findings/title-intro-baseline.md` §3.2，以此为准——比 MF6 表整体晚 1 帧）**（`StarPaletteSwitch` 每 16 帧写一次，但**每次调色板流写入（f100–212，含 f212 的流 11 重复写入）把 `$3F19..1F` 重置回 base `0f 17 31 37 0f 32 22 12`**；`iso` 递增帧 16,17,35,51,…,307）：
  - f19–34：base（无条目；不是 @1）
  - 35–50 @2；51–66 @3；67–82 @4；83–98 @5；**99 @6（1 帧）**；100–114 base
  - 115 @7（1 帧）；116–130 base；131 @0（1 帧）；132–146 base；147 @1（1 帧）；148–162 base；163 @2（1 帧）；164–178 base；179 @3（1 帧）；180–194 base；195 @4（1 帧）；196–210 base；211 @5（1 帧）；212–226 base
  - 227–242 @6；243–258 @7；259–274 @0；275–290 @1；291–306 @2；307–320 @3
  - 机制：所有淡入流 idx0..11 的 `bytes[0x18..0x20]` 均为 base；`title_palette(fade_step, star_override)` 以 `star_override: Option<u8>` 表达；P3-0 把完整表写进 findings 并以单测锚 `19/34/35/50/51/66/67/82/83/98/99/100/114/115/116/130/131/132/146/147/148/162/163/164/178/179/180/194/195/196/210/211/212/226/227/242/243/258/259/274/275/290/291/306/307`。
- 标题每帧只显示 NT0（NT 行 1..28 落入 240 行 8..231 可见区；行 0/29 不进比较窗；地面行 23..28 可见）。
- 无输入标题严格对拍窗口：**f19–f539**（f540+ METROID 闪烁特效范围外，见 §1.2/§2.6）。

TAS 路线（`movies/lordtom-metroid-100p.inputlog`，f1 cmd=01 softreset、f9/f18 START）：oracle `flow.title_routine` = 255@f1–3、0@f4–13、27@f14–15（黑）、22@f16–18（菜单）、f19 起 `mode=game`（`title_routine` 仍为 22，sim 一致）。**sim 的 `TitleFlow` 为 27@f9–10、22@f11–18** → 相位差 5 tick（A10，见 §1.2/§8）。TAS 路线标题/菜单不设严格判据；其开场（f19 起黑屏、f30 起背景）严格。

### 2.2 标题屏

- 背景：`vram_intro` 1066B/35 条记录（写 NT0 `$2000-$23FF`）；NT1 记录是镜像（`$2488→$2088` 等），不显示。内容：地面行 23–29、METROID logo（`$2103` 起 6 行×26B + 28B 首行）、`PUSH START BUTTON`（行 17）、`© 1986 NINTENDO`（行 19）、属性表。
- 调色板流：`palette_stream(0, idx)` 每条完整写 `$3F00-$3F1F`（`3f 00 20` + 32B + 00）：`idx 0`=Palette00（黑，logo/文字不可见）；`5..11` 淡入步；`12`=Palette0C（菜单）；`13..` 其余。`fade_step`→流号：`<100→0`、`100–115→5`、`116–131→6`、`132–147→7`、`148–163→8`、`164–179→9`、`180–195→10`、`≥196→11`。
- 星：`intro_stars_data` 160B = 40 星（OAM 槽 24–63；每星 `[Y, tile, attr, X]`；tile `$CC–$FF` 属 `INTRO_SPRITES` GFX；attr `0x22/0x63/0xA2/0xE2` 等 → 精灵 pal 2/3、priority=1）。**星不移动**（`DecSpriteYCoord` 死代码；`SpriteLoadPending` 从不写 1）。颜色由 `intro_star_palettes()` 的 8 组条目经 `StarPaletteSwitch` 写 `$3F19..1B`（pal2 c1–c3）与 `$3F1D..1F`（pal3 c1–c3）；可见时序见 §2.1（**base/条目交替**）。
- **渲染口径（MF7）**：标题/菜单用 `render_scrolled(&scene, 0, 0)`；比较 `Rust 240 行 8..231` 对 `FCEUX 224 行 0..223`（与 `tools/l4_fceux_judge.py:40,82-84` 同口径）。星必须 `tile |= SMALL_SPRITE_FLAG(0x0100)` 走 8×8 小精灵路径（否则按 8×16 且受 offset 平移），`y = OAM_y + 1`（240 绝对行；如首星 OAM `0x73` → 行 0x74 → FCEUX 行 108），8×8 小精灵忽略 offset（`present.rs:504-505`）。标题/开场 BG 偏移 (0,0)。
- CHR 集（标题）：`TITLE 21`、`INTRO_SPRITES 20`、`FONT_COMPLETE 23`、`FONT_HUD 24`、`SOLID_0FC0 25`、`SOLID_1FC0 22`、`SAMUS 0`（`init_title_gfx`）。

### 2.3 START/CONTINUE 菜单

- `StartTransition`(27) 2 tick 黑屏 → `StartMenu`(22)：`ClearAll`（屏关、清 NT 填 `0xFF`、**清全部 64 OAM**→星消失、Scroll=0、PPUCTRL 回 NT0）→ 写 `vram_start_continue`（`START`@`$218C` 行12列12、`CONTINUE`@`$21EC` 行15列12；黑底）→ `pending=Palette0C+1`（流 12）→ 开屏。
- 游标：OAM0，`x=$50`，`y=$60`（START）/`$78`（CONTINUE），`tile=$6E`，`attr=$03`（精灵 pal3）；**规则（MF8）**：`show_cursor = if confirm_tick { age >= 3 } else { age >= 2 }`（`confirm_tick` = 该 tick 在 StartMenu 且 START 沿且 `continue_selected==Start`；CONTINUE 路径写游标不变）。机制是「跳过游标写入 + OAM 缓冲持久」（`ChooseStartContinue` START 且 `StartContinue==0` → `jmp InitializeStats` 跳过写入），**不是**「Finalize 清 `$100`」。
  - 标准路线实测（press 310/350；像素帧 f = tick+1；进入 StartMenu 的 tick 312 记 age=0）：f310 标题；f311–312 黑；**f313–314 文本无游标**（age 0,1）；**f315–351 文本+游标**（age≥2；f350 确认、f351 仍带游标）；**f352–360 黑**；f361 半写房间；f362 起房间（无 Samus）；f502 首 Samus；f801 完成拍不画；f802 正面 Samus 无 HUD；f803 首 HUD。→ `show_cursor = confirm ? age>=3 : age>=2`（confirm=START 沿且选 Start）。
  - TAS 路线（A10，仅记录）：f16–18 菜单；f18 确认；f19 菜单文本无游标（FCEUX）/ sim 因 A10 提前确认而带游标（1 帧例外）；f20–28 黑、f29 半写、f30 房间。TAS 标题/菜单不设严格判据。
- 菜单 age 由 sim 只读访问器提供（§3.2 `menu_age()`/`menu_confirmed()`）；`StartTransition`/boot 期间 `TitleView.visible=false`（黑屏）。

### 2.4 开场 SamusIntro + 进入黑屏窗

- 进入窗：`mode == Game && player.is_none()`（TAS tick 19–29 / 标准 tick 351–361，对应像素帧 f20–30 / f352–362）→ 按 `entering_remaining` 分三子态：`>1` **黑屏**（f20–28 / f352–360，9 帧）；`==1` **半写房间**（f29 / f361，实测为房间整体下移 10 行，机制未明 → P3 近似为完整房间并登记冻结 1 帧）；`==0` **完整房间**（f30 / f362，与开场背景同图）。`scene_view` 对 `player=None` 会按 scroll 画房间 → 需新分支。
- 开场判据（MF4）：`mode == Game && player.is_some() && elapsed < total`（**含完成拍**，`elapsed = total-1-remaining` 0-based；完成拍 remaining=1→0 但该拍仍是 SamusIntro：只画房间背景 + 奇数 tick 正面 Samus，无 HUD）。`f467`/`f801` 完成拍 → Intro；`f468`/`f802` → Game。
- 开场渲染：起始房间（area 0 / room 9）+ 区域基础调色板（`palette_stream(1,0)`）；`Samus.status` 初值 `0x14`（`_id_Palette13+1`）；`Timer3` 从 44 起，每 10 tick 减 1（相位带 `TimerDelay`）；`t3 ≥ 31` **不画 Samus**；`t3==30/20/11/4` 时 `status+1` 且 `pending=旧 status` → 下一帧应用 `Palette13/14/15/16`（Brinstar 流 19..22，只改 `$3F11..13`=(04,09,07)/(05,09,17)/(06,0A,26)/(16,19,27)，**只写 `bytes[17..20]`**）；**仅奇数 tick 画 Samus**（正面帧 `animation_frame = 7`：`ObjAnim_SamusFront=4` 经 `obj_anim_index_tbl()[4]=7`；`x=128,y=176`；`obj_anim_index_tbl()[7]=8` 是 `ANIM_STAND` 侧面站姿，不是正面帧——MF11 误记，已更正）。完成拍 `Timer3=0` 仍按开场画（正面 Samus+房间）；下一 tick 才切 gameplay 全元素 + `Palette01`。
- **t3 公式（MF2/MF3，双路线统一）**：`elapsed` 0-based（ready 拍=0；`elapsed = total - 1 - remaining` 或独立计数器）；`delay = (ready_tick + 6) % 10`（TAS ready=30→delay 6；标准 ready=362→delay 8）；`t3 = 44 - min(44, floor((elapsed + 9 - delay) / 10))`。
  - TAS（ready 30 / total 438 / delay 6）：`(elapsed+3)/10`；elapsed 6→t3 44、7→43；elapsed 137→30；237→20；327→11；397→4；437→0。
  - 标准（ready 362 / total 440 / delay 8）：`(elapsed+1)/10`；elapsed 138→31；139→30（f501）；239→20（f601）；329→11（f691）；399→4（f761）；439→0（f801）。
  - **必须由 sim 暴露 `intro_timer_delay()` 或直接 `intro_timer()`（=t3）与 `intro_lock_total()/intro_lock_elapsed()`**（P3-1 必做；只读派生、不改 tick 逻辑）。

| 路线 | ready | 锁 | game tick（黑屏） | 首 Samus 可见 | P13 可见 | P14 可见 | P15 可见 | P16 可见 | 完成拍（不画 Samus） | 首正面 Samus 无 HUD 帧 | 首 HUD 帧 |
|---|---|---|---|---|---|---|---|---|---|---|---|
| TAS f9/f18 | 30 | 438 | 19（f20–28 黑、f29 半写、f30 房） | **168** | 168–266 | 268–356 | 358–426 | 428–466 | **467** | **468** | **469** |
| 标准 310/350 | 362 | 440 | 351（f352–360 黑、f361 半写、f362 房） | **502** | 502–600 | 602–690 | 692–760 | 762–800 | **801** | **802** | **803** |

- **可见性口径（P3-0 实测，重要）**：开场 Samus **只在偶数像素帧可见**（FCEUX 像素帧 f = tick f−1 的输出；`SamusIntro` 以 `FrameCount` 奇偶决定绘制 = tick 奇才画 → 像素帧 f 偶）。`st/pdp` 写入拍（TAS 167/267/357/427/467、标准 501/601/691/761/801）本身不是像素帧；**完成拍（467/801）tick 为偶 → 不画 Samus**；下一 tick（468/802，GameEngine 首 tick）画正面 Samus 但尚无 HUD；再下一帧（469/803）才出现 HUD（`DisplayHUD` 在首个 GameEngine tick 执行）。
- **帧↔tick 映射**：FCEUX 像素帧 f = tick f−1 的渲染输出（NMI flush 上一迭代缓冲）；modern `--index-face` 落盘帧号与严格窗在 P3-3/P3-4 按此校准（不在 app 层硬编码）。本表「可见帧」均为 **FCEUX 像素帧号**（= tick+1）；tick 号见表首「game tick」列与 §2.1/§2.3。
- stage 由 `t3` 推导：`t3 ≥ 31` 不画；`t3 ≤ 4 → P16`、`≤ 11 → P15`、`≤ 20 → P14`、其余 `P13`（`stage 1..4`）。

### 2.5 素材接口（已存在）

- `game_data::assets`：`vram_intro()`、`palette_stream(bank, idx)`、`intro_stars_data()`、`intro_star_palettes()`、`vram_start_continue()`、`gfx_info`/`gfx_block`、`obj_anim_index_tbl()`；标题 GFX id：`21/20/23/24/25/22/0`。
- `game-render-nes`：`parse_vram_struct`、`RoomPalette{bank,bytes}`、`apply_palette_stream(&mut [u8;32], bank, index)`、`colors_from_palette_bytes`、`NesRenderer::{new,for_area,with_gfx_ids,render_scrolled}`、`NesSceneProjection`、`present::palette_bank`、`SMALL_SPRITE_FLAG`。
- `game-app`：`view::{scene_view, project_scene}`；`session::SimSession{render, render_with}`；`game-render`：`PageGrid`、`TileGrid`、`TileRef`、`Sprite{x,y,tile,palette,flip_horizontal,flip_vertical,priority}`、`Scene{background,sprites,palette_background,palette_sprite,backdrop}`、`SceneView`、`PlayerView`、`SceneProjection`、`Renderer`。

### 2.6 已纠正的错误口径（禁止再引用）

| 错误 | 正确 |
|---|---|
| Samus `status` 0x20..0x24、Palette17/18 | `0x14..0x18`；`Palette13..16`（`$3F11..13`）；0x18 的 `FF` 表项不触发 |
| 开场首帧 f31、Samus 从 f31 起画 | `t3≥31` 不画；TAS 首 Samus f167，标准 f501；f467/f801 仍是 SamusIntro，f468/f802 才是首个 gameplay 帧 |
| 标准首 Samus f497、P14/15/16=599/689/759 | **f501**；601/691/761（f497 来自旧 golden 的 5 帧偏移，被二轮实测推翻） |
| `t3 = 44 - floor((elapsed+3)/10)` 通用、elapsed=total-remaining | 带 `delay`：`44 - min(44, floor((elapsed+9-delay)/10))`；elapsed 0-based = `total-1-remaining`（或独立计数器） |
| `remaining > 0` 判 Intro | `elapsed < total`（含完成拍） |
| 进入期（player=None）画房间背景 | **黑屏** f20–28 / f352–360；半写 1 帧 f29 / f361；完整房间 f30 / f362（进入窗 = tick 19–29 / 351–361，像素帧 = tick+1） |
| 星：f19–33 @1、f100–225 仍叠加条目 | f19–34 base；f99 @6 单帧、f115+ 每 16 帧单帧条目、f100–226 被流重置为 base；f227 起连续 16 帧（§2.1 实测表；MF6 表整体早 1 帧） |
| 首 Samus 可见 167/501、P14 267/601、P15 357/691、P16 427/761、f467/f801 画 Samus | **可见帧 = 偶数像素帧**：168/502、268/602、358/692、428/762；f467/f801 不画；f468/f802 正面 Samus 无 HUD；f469/f803 首 HUD（§2.4；像素帧 f = tick f−1） |
| 星 f212 无变化 | **f212 淡入值不变，但星复位产生可见变化**（f212 在变化帧清单中；§2.1） |
| 标题 `render_scrolled(scene, 0, 8)` | `(0, 0)`；比较 Rust 行 8..231 ↔ FCEUX 行 0..223；星 `tile|=0x0100`、`y=OAM+1` |
| 确认帧不画游标 / Finalize 清 `$100` | `confirm ? age>=3 : age>=2`（age=0 于进入 StartMenu 的 tick）；机制=跳过写+OAM 持久；标准 f350/f351 带游标、TAS f18 无；标准 f313–314 无游标、f315 起有 |
| 菜单无需新 sim 状态 | 需只读 `menu_age()`/`menu_confirmed()` |
| 正面帧 8（MF11 误记） | **7**（`ObjAnim_SamusFront=4` → `obj_anim_index_tbl()[4]=7`；`obj_anim_index_tbl()[7]=8` 是 ANIM_STAND 侧面站姿） |
| 标题首可见 f18/f20 | **f19** |
| 菜单保留星/标题背景 | 清全部 OAM 与 NT，黑底两行文字 + 游标 |
| 星上升/移动 | 星静态；`DecSpriteYCoord` 死代码 |
| 标题淡入 8 次/f212 变化 | 7 次可见（100..196）；f212 无变化 |
| 用 `0x2400/0x3F00` 等 hex 写在 `game-app`/`game-render` | 门禁 FAIL；常量/解码只能在 `game-render-nes` |
| A10 影响标准路线 title-start | 只影响 TAS；标准 310–311/312 与 sim 一致（严格 310..350） |

## 3. 分层设计

分层原则：`game-rules-nes` 不出现 NES 概念（仅只读访问器）；`game-render` 中立视图/场景类型（无 NES 词、无 hex）；`game-app` 只做「sim 模式/相位 → 视图」的纯分派；全部标题/开场素材解码、调色板流、tile/sprite 装配在 `game-render-nes`；`game-pc` 与 `game-contract` 只负责切换 renderer 与画面集。

### 3.1 `game-render`（中立类型）

- `pub enum ScreenKind { Title, Menu, Intro, Entering, Game }`（`Entering` = 黑屏进入窗；`Title` 的 boot 黑屏用 `TitleView.visible=false`）。
- `pub struct TitleView { pub visible: bool, pub fade_step: u8, pub star_override: Option<u8> }`（`fade_step` 0..7 = 可见流 `{0,5,6,7,8,9,10,11}`；`star_override` = 星调色板条目 `0..7` 或 `None`=base；`visible=false` = boot/过渡黑屏）。
- `pub enum MenuSelection { Start, Continue }`；`pub struct MenuView { pub selection: MenuSelection, pub show_cursor: bool }`。
- `pub struct IntroView { pub area: u8, pub scroll_x: u8, pub scroll_y: u8, pub layout: PageGrid, pub display_page: u8, pub horizontal: bool, pub smooth: bool, pub samus: Option<PlayerView>, pub samus_palette_stage: u8 /* 0=base, 1..4=P13..P16 */, pub tick_parity: bool }`。
- `pub struct EnteringView { pub layout: PageGrid, pub room_visible: bool }`（`room_visible = entering_remaining() <= 1`：false=黑；true=完整房间，半写帧近似同完整房间）。
- `pub enum ScreenView { Game(SceneView), Title(TitleView), Menu(MenuView), Intro(IntroView), Entering(EnteringView) }`。
- `SceneProjection::project(&mut self, view: &ScreenView) -> (Scene, i32, i32)`（替换 `&SceneView` 签名；仓库内仅 2 个 impl —— `game-app/src/lib.rs:44` `StubProjection`、`game-render-nes/src/scene.rs:397` `NesSceneProjection`；另 `crates/game-contract/tests/scene_projection.rs:22` 的 project 辅助及 5 处调用（465/501/580/603/623/653/687）需同步；`game-app` 测试同步）。**另加只读 `fn palette_bytes(&self) -> Option<[u8;32]>`**（默认 `None`；`NesSceneProjection` 返回最近一次投影所用的 32 字节调色板——Game 来自 `RoomPalette.bytes()`、Title/Intro 来自 `title_palette/intro_palette`），供 `--index-face` 取 Game 帧调色板（不依赖首房间 P16==Palette01 的巧合）；`RoomPalette::bytes()` 已有。
- `Renderer`：加 `fn select(&mut self, _kind: ScreenKind) {}`（默认 no-op；`NesRenderer` 实现 `select` 切 CHR 集；`StubRenderer` 无需改）。`render/render_scrolled` 不变。
- 约束：本 crate 仍禁 NES 词与 hex 地址——只有纯类型/十进制边界常量。

### 3.2 `game-rules-nes`（只读访问器，不改行为）

- `pub fn intro_lock_remaining(&self) -> u32`（已有字段，仅加访问器）。
- `pub fn intro_lock_total(&self) -> u32`（进入锁定拍存 `INTRO_LOCK_BASE_TICKS + timer_delay` 快照；reset 清 0）。
- `pub fn intro_lock_elapsed(&self) -> u32`（**0-based，ready 拍=0**，每拍 +1；或 `total-1-remaining` 的派生）——单测锚：TAS ready 拍 elapsed==0、f167 elapsed==137；标准 f501 elapsed==139。
- `pub fn intro_timer_delay(&self) -> u8` 或 `pub fn intro_timer(&self) -> u8`（与 `t3` 同源派生，= `44 - min(44, (elapsed + 9 - delay)/10)`；delay = `(ready_tick + 6) % 10`，**在 ready 拍快照**，避免后续 tick 重算）；**P3-1 必做**。
- `pub fn menu_age(&self) -> u32`（进入 `StartMenu` 的 tick 数，0-based；`StartTransition` 期间为 0/未进入）与 `pub fn menu_confirmed(&self) -> bool`（该 tick 在 StartMenu 且 START 沿且选择 Start）——`flow.rs` 进 StartMenu 时 `ticks_left=0`，现有相位/`tick_count` 推不出 age，必须新增；reset 清 0。
- 严格目录（`game-rules-nes/src`）：不得出现 `vram/oam/ppu/nmi/bank/0x…` 等；`intro_timer`/`menu_age` 命名可用。
- `cargo test -p game-rules-nes`：不新增行为断言；只加访问器/派生测试（含 reset 后清零；`intro_timer` 双路线表）。

### 3.3 `game-app`（view 分派，纯函数）

- `pub fn screen_kind(sim: &Sim) -> ScreenKind`：
  - `Mode::Title` → `title_phase()`：`PowerOn/IntroInit/IntroBackground/IntroFadeDelay/IntroFade/TitleReady/StartTransition` → `Title`；`StartMenu` → `Menu`；其余（`LoadPasswordScreen/EnterPassword/PasswordDisplay/WaitForSTART/GameOver/Ending`）→ `Game`（按现状，范围外，见 §1.2）。
  - `Mode::Game`：`player.is_none()` → `Entering`；`intro_lock_elapsed() < intro_lock_total()` → `Intro`；否则 `Game`。
- `pub fn screen_view(sim: &Sim, smooth: bool) -> ScreenView`：
  - `Title`：`visible = tick >= 18`（face = tick+1；PowerOn/IntroInit/IntroBackground/IntroFadeDelay 与 StartTransition 均黑；face 19 起可见）；`fade_step(tick)`；`star_override(tick)`（§4 表）；`TitleView`。
  - `Menu`：`MenuView{ selection: continue_selected()?Continue:Start, show_cursor }`；`show_cursor = if menu_confirmed() { menu_age() >= 3 } else { menu_age() >= 2 }`（`MenuSelection::Continue` 时按 `age>=2`；确认态只对 Start 生效）。
  - `Intro`：起始房 background（`PageGrid`）+ `samus = if t3 <= 30 && tick%2==1 { Some(front frame 7 at (128,176)) } else { None }`（像素帧 face 偶）；`samus_palette_stage = stage(t3)`（`t3<=4→4, <=11→3, <=20→2, <=30→1, else 0`）；`tick_parity`。
  - `Entering` → `EnteringView{layout, room_visible}`；`Game` → `SceneView`（现有 `scene_view`）。
- 规则表（纯函数；十进制常量；无 NES 术语）：
  - `title_visible(tick) = tick >= 19`（按相位判定更好，见上）；
  - `fade_step(tick) = if tick<100 {0} else if tick<116 {1} else if tick<132 {2} else if tick<148 {3} else if tick<164 {4} else if tick<180 {5} else if tick<196 {6} else {7}`；
  - `star_override(tick)`：按 §2.1 表（区间映射到 `Some(k)`/`None`；`f98`/`f114` 等单帧；f212 后按 16 帧窗口）。
  - 单测（`game-app`）：TAS 路线 tick 1..470 的 `ScreenView` 锚点（18/19/20/29/30/34/50/66/82/98/99/100/114/115/130/131/167/168/196/210/211/226/227/242/243/306/307/357/427/467/468）；标准路线（310/311/312/314/349/350/351/361/362/501/601/691/761/801/802）；boot 黑屏；`show_cursor` age/confirm；`screen_kind` 映射；reset 后回 Title。
- `project_scene(sim, projection, smooth)`：`projection.project(&screen_view(sim, smooth))`。

### 3.4 `game-render-nes`（解码 + 投影 + 索引面 + CHR 集）

- 新模块 `title.rs`（或并入 `scene.rs`）：构造时预解码（**不逐帧重解析 1066B**）：
  - `TitleAssets { background: TileGrid, stars: Vec<Sprite>, menu: TileGrid, cursor: Sprite }`；
  - `title_palette(fade_step, star_override: Option<u8>) -> TitlePalette { bytes: [u8;32], bg, sp, backdrop }`：`bytes = parse(palette_stream(0, stream_index))`（完整 `$3F00-$3F1F`，自身已含 base 的 pal2/3）；**仅当 `star_override = Some(k)` 时**叠加该条目：`bytes[0x19..0x1C] = star_pal2[k]`、`bytes[0x1D..0x20] = star_pal3[k]`（布局以 `intro_star_palettes()` 为准，测试锚定）；`colors_from_palette_bytes`；返回 `bytes` 供索引面。
  - `intro_palette(stage) -> …`：`bytes = parse(palette_stream(1, 0))`；`stage 1..4` 写 `bytes[17..20] = (04,09,07)/(05,09,17)/(06,0A,26)/(16,19,27)`。
  - 菜单 `TileGrid`（32×30，`0xFF` 填充 + `vram_start_continue` 20B 写到 `$218C/$21EC`）；游标精灵（`x=0x50`, `y=0x60`/`0x78`, tile `0x6E`, palette 3, priority 1）。
  - 星精灵：`x=OAM_x, y=OAM_y+1, tile=OAM_tile|SMALL_SPRITE_FLAG, palette=attr&3, priority=1`（240 绝对行）。
  - 开场投影：`Scene{background: 起始房 grid (offset 0,0), sprites: samus front or empty, palette: intro_palette(stage)}`；正面帧 `animation_frame=7`（`samus_frame_sprites(7, 128, 176)`）。
  - 复用：`apply_palette_stream` 当前私有 → 提供 `pub(crate) fn palette_bytes_from_stream(bank, index) -> Option<[u8;32]>` 或 `RoomPalette` 新方法；不改 `for_area/apply_request` 语义。
- **索引面（MF9）**：`NesRenderer::index_frame(&self, scene: &Scene, palette_bytes: &[u8;32]) -> Vec<u8>`（256×240，每像素 NES 颜色索引 0..63；用 `chr` + 32B 调色板 + tile/sprite palette 号在光栅化时产出；与 RGB 渲染同源：单测用索引面 + `colors_from_palette_bytes` 重算 RGB 比对 `render` 输出）。不依赖 `cfg(test)`。`palette_bytes` 来源：Game 帧取 `SimSession::projection().palette_bytes()`（`RoomPalette.bytes()`）；Title/Intro 由 view 经 `title_palette/intro_palette` 推导——`game-pc --index-face` 统一经 `SimSession` 取（`SceneProjection` 传 boxed，需加 `palette_bytes()` 转发）。
- `NesRenderer`：加 `gfx_ids: Vec<u8>` 字段（`present.rs:118` 现仅 `chr`）；`select(&mut self, kind)`：
  - `Title/Menu` → 标题集 `[0,21,20,23,24,25,22]`（SAMUS/TITLE/INTRO_SPRITES/FONT_COMPLETE/FONT_HUD/SOLID_0FC0/SOLID_1FC0）；`gfx_ids` 相同则跳过重建；
  - `Intro/Game` → 区域集（`area_renderer(area)` 的集：`gfx_ids_for_area(area)`）；`gfx_ids` 相同则跳过；回 Title 再重建；`new()`/`for_area()` 兼容（默认 Game）。
  - 性能：仅 `gfx_ids` 变化时重建 CHR（避免每帧重载 23KB）；`game-pc` 每 tick 可调 `select`（廉价比较）。
- `NesSceneProjection::project(&ScreenView)` 分派：Title/Menu → 新投影（offset (0,0)）；Intro → 开场投影（offset (0,0)；scroll 0）；Entering → `room_visible=false` 黑 `Scene`、`true` = 开场背景（`project_intro(layout,None,0)`）；Game → 现有 `project_scene_view`（offset=fine scroll）。
- 单测（`game-render-nes`）：标题背景锚点（`TITLE` 集）；`title_palette` 各 fade_step 与 star_override；`intro_palette` 写 `bytes[17..20]`；菜单网格（`$218C`/`$21EC`、0xFF 填充）；游标 y；星列表 40 项（tile|0x0100、palette、priority、x、y=OAM+1）；`select` 后 CHR 大小；`index_frame` ↔ RGB 同源。

### 3.5 `game-pc` / `game-contract`（接线）

- `game-pc::main.rs::run_window`：每 tick `renderer.select(screen_kind)`（内部幂等）→ `session.render_with(&mut renderer)`；`--scale/--fps/--tas-sched` 不变；reset 后 `screen_kind` 回 Title → `select(Title)`。`area_renderer(area)` 保留供 Game/Intro 使用（或 `select` 内统一）。`--index-face`：每 tick 后 `index_frame(&scene, &palette_bytes)` 落盘；`palette_bytes` 从 `session.projection().palette_bytes()`（或 `SimSession` 新访问器）取，Title/Intro 用 view 推导的字节。
- 索引面输出：`game-pc` 增启动参数 `--index-face <out-dir>`（按启动参数解析，**不使用 env 钩子**；AGENTS 红线）：逐帧落盘 256×240 u8 索引面（或二进制序列）供 `tools/title_intro_diff.py`；headless 也支持。
- `game-contract/src/runner.rs`：仅 `capture-impl`/headless，无像素输出；为一致性可每 tick `renderer.select(...)`（或无操作，视 `SimSession` 封装）；不改变契约输出（比较 t7-5000 impl 前后一致）。
- `game-app/src/session.rs`：`render/render_with` 用 `screen_view`；暴露 `screen_kind()`（或 `game-pc` 调 `game_app::view::screen_kind(session.sim())`）。

### 3.6 门禁合规（M7）

- `gates/architecture_boundary.py`：strict 目录 = `game-domain/src`、`game-rules-nes/src`、`game-render/src`、`game-app/src`；`game-render-nes` 豁免；`game-data` 不加代码。
- `game-app`/`game-render`/`game-rules-nes` 只有十进制与中立词（不得 `vram/oam/ppu/nmi/bank/0x…`）；`$218C` 等常量与 NES 词只出现于 `game-render-nes`/tools/findings。
- `python3 gates/architecture_boundary.py` strict=0；`gates/cli.py check` PASS；`rust_test_count` 变更按流程 `baseline update`。

## 4. FCEUX 逐帧对拍方案

- **比较面**：FCEUX `emu.getscreenpixel(x, y, true)` 的**调色板索引 `p`**（0..63），256×224；modern 侧 `NesRenderer::index_frame` 得 256×240 → 取**行 8..231** 与 FCEUX 行 0..223 对齐（与 L4 同口径）。避开 RGB 调色板表差异。
- 采集：
  - FCEUX：`tools/title_probe.py`（新；FCEUX Lua：用 `oracle_driver` 模板支持 `cmd` softreset；`fceux_capture.py` 不处理 cmd，勿用）输出每帧 `p` 面（u8 256×224）与寄存器表（`title_routine/timer3/status/pending/iso`）；场景：`title-none`（无输入，**539 帧**，P3-5 扩采覆盖 f321..539 星循环）、`title-start`（标准 press 310/350，810 帧）、`intro-tas`（TAS f9/f18，470 帧）。
  - modern：`cargo run -p game-pc -- --headless --tas-sched <sched> --index-face <out> --frames N`（或 `game-contract` 经同逻辑；`--index-face` 为启动参数）。
- **场景与严格帧清单**（SF4/MF10）：
  - `title-none`：严格窗 **f19–f539**（f540+ 闪烁特效范围外）；帧清单含全部变化帧 `35, 51, 67, 83, 99, 100, 115, 116, 131, 132, 147, 148, 163, 164, 179, 180, 195, 196, 211, 212, 227, 243, 259, 275, 291, 307`、其后星循环变化帧 `323, 339, 355, 371, 387, 403, 419, 435, 451, 467, 483, 499, 515, 531` 及窗口端点 `19, 34, 50, 66, 82, 98, 114, 130, 146, 162, 178, 194, 210, 226, 242, 258, 274, 290, 306, 320, …, 539`（+ 逐帧全比对 19..539）。
  - `title-start`（标准）：严格窗 **f310–f804**（310 标题终态；311–312 黑；313–314 菜单文本无游标；315–351 带游标；352–360 黑 9 帧；361 半写（冻结 1 帧）；362 背景；**f502** P13；f602 P14；f692 P15；f762 P16；f801 不画；f802 正面 Samus 无 HUD；f803 首 HUD；804 首个常规 gameplay 帧）。**f805–810 为已登记的既有敌人 AI 逻辑差（Skree 移动相位，非 P3 渲染，见 `docs/findings/title-intro-rendering.md` §5、`tas-validation.md` A2），不计入 P3 严格窗。**
  - `intro-tas`：严格窗 **f19–f470**（f19 = 菜单帧但游标差属 A10 例外；f20–28 黑；f29 半写（冻结 1 帧）；f30–167 背景无 Samus；**f168** 首 Samus P13；f268 P14；f358 P15；f428 P16；f467 完成拍不画；f468 正面 Samus 无 HUD；f469 首 HUD）。
  - 不严格：boot f1–f18（含 TAS f1–f18）；TAS 路线标题/菜单（A10，仅记录在 findings）。
- **通过判据**：上述严格帧 `p` 面逐像素 100% 相同（星/调色板/tile/精灵位置/8×8/priority）；`tools/title_intro_diff.py` 报告首个差异帧+坐标/期望/实际，失败非零退出；已登记例外须显式 `--accept-frames` 才转 accepted（差异仍列出，不隐藏），否则严格 FAIL。
- **不做**：L4 RGB 白名单调整；不把像素对拍当全流程验收门（P3 专项 smoke；T1 事件轴/结局级硬门另线）。

## 5. 实施步骤（每步独立 commit + 验证）

- **P3-0 基线采集与口径冻结**（已完成：`tools/title_probe.py`、`tools/title_intro_diff.py`、`tools/scenarios/title-{none,start}.txt`、`docs/findings/title-intro-baseline.md`；三场景基线 `/tmp/p3_base`；本文件 §2/§4 已按实测修正）
  - 写 `tools/title_probe.py`（FCEUX Lua：`title-none`/`title-start`/`intro-tas`；输出 `p` 面 + 寄存器表）；`tools/title_intro_diff.py` 骨架。
  - 冻结 5 张表（二轮复核 §4 要求）：① 两路线 `(tick→t3/status/pending/grade/首Samus/完成/引擎)`（已给，探针复跑写入 findings）；② 标题 `(tick→fade 流, star override Option)`（§2.1）；③ 菜单 `(tick→文本/游标)`（标准 312/314/349/350；TAS 16/17/18）；④ 进入黑屏窗边界（TAS 19–29、标准 351–361）；⑤ 星/标题/菜单/开场参考 `p` 面与哈希（含 34,50,66,82,98,114,130,…,307）。
  - 产出 `docs/findings/title-intro-baseline.md`（表+探针命令+参考文件/哈希）；更新 §2「待核」项。
  - 验证：探针可复跑；与 `/tmp/fceux_titlenone`、`/tmp/audit_r2*` 的关键帧哈希一致。
- **P3-1 `game-rules-nes` 访问器 + `game-render` 中立视图 + `game-app` 视图时间线 + `game-render-nes` 标题/菜单/开场解码与投影 + `NesRenderer::select`（已完成，提交见 git log `P3-1`）**
  - sim：`intro_lock_total/intro_lock_elapsed/intro_timer_delay`（或 `intro_timer`）、`menu_age/menu_confirmed`（§3.2）；reset 清零；单测。
  - `game-render`：`ScreenKind`（含 `Entering`）、`TitleView{fade_step,star_override}`、`MenuView`、`IntroView`、`ScreenView`；`SceneProjection`/`Renderer::select` 签名；同步 `StubProjection`、`game-contract/tests/scene_projection.rs` 及 5 处调用、`game-app` 测试。
  - `game-app::view::{screen_kind, screen_view}` + 时间线单测（§3.3）。
  - 验证：`cargo test -p game-app -p game-rules-nes -p game-render` 全绿；`architecture_boundary strict=0`；`gates/cli.py check` PASS；`cargo test -p game-rules-nes` 不改变行为。
- **P3-2 `game-render-nes` 标题/菜单/开场解码与投影 + 索引面（已完成，见提交 P3-2/3）**
  - `title.rs`、`NesSceneProjection::project(&ScreenView)` 分派、`NesRenderer::select`（`gfx_ids` 字段）、`index_frame`（`rasterize` 索引面，8×8 精灵 + 8 精灵/扫描线）、`render_index` 同源测试（8×8、8 精灵丢弃、朝向镜像、标题/菜单/开场投影）。
  - 验证：`cargo test -p game-render-nes`（24 passed）；strict=0；check PASS。
- **P3-3 `game-pc` + `game-contract` 接线 + `--index-face`（已完成，见提交 P3-2/3）**
  - `run_window`/`run_headless` 每 tick `renderer.select(screen_kind, area)`；`--index-face`/`--index-case` 落盘（启动参数，`surface_from=2`，face=tick+1）。
  - 验证：窗口手动冒烟通过（`/tmp/p3_win_{title,menu,enter,intro,game,move}.png`）；headless 契约输出不变（本次未改 sim 行为，仅加只读访问器/渲染）。
- **P3-4 FCEUX 逐帧对拍（已完成，见 `docs/findings/title-intro-rendering.md` §3）**
  - 终轮（P3-5 重跑）：`title-none` **521/521 PASS**（19..539，覆盖星循环外推）；`title-start` 严格窗 310..804 = **494/495 一致 + f361 已登记例外**（1 帧），805–810 为既有 Skree 逻辑差（扩展 300..900 披露 92/601，范围外）；`intro-tas` **450/452 一致 + f19、f29 已登记例外**（2 帧）。报告见 `docs/findings/title-intro-rendering-reports/`。
  - 根因修复：NT0 折叠/`0xFF` 填充、8×8 精灵、8 精灵/扫描线、朝向镜像、ANIM_FRONT=4 与 `SetSamusAnim` 语义、标题/菜单/开场调色板流、帧↔tick（face=tick+1）。
- **P3-5 文档/门禁/收尾（已完成；按 verifier 首轮 FAIL 意见 B1–B10 修订）**
  - `docs/findings/title-intro-rendering.md`（已写：对拍结果/根因/命令/例外/范围外）；（`2026-12-22-task7...`「标题/Intro 范围外」加注由本方案覆盖；`2026-12-24-fidelity-cost-review-and-repair.md` P3 进度；本方案状态=已实施）。
  - 清理临时文件；`cargo test --workspace`；`gates/cli.py check`；`baseline update`；提交；独立 verifier 复核。

## 6. 风险与回退

- **A10**：TAS 标题/菜单 5 tick 相位差 → 记录、不修、排除严格判据；若用户要求 TAS 标题逐帧一致，另立任务修 `TitleFlow`（探针验证「慢迭代首帧采样、迭代结束消费」假说）。
- **t3 相位**：由 sim 暴露 `intro_timer_delay()`/`intro_timer()`（P3-1 必做），不在 `game-app` 里重算 delay（ready tick 需从 sim 取）；单测锚双路线表。
- **`select` 优先级/开销**：`game-pc` 保留 `area_renderer` 或统一走 `select`，二者只能有一条生效路径（选 `select` 为唯一入口，删除 `area_renderer` 重建逻辑）；仅 `gfx_ids` 变化重建；每帧调用成本=一次 Vec 比较。
- **`reset` 重现**：`intro_lock_total/elapsed/timer_delay/menu_age/menu_confirmed` 清零；`select` 回标题集；单测覆盖。
- **`--tas-sched` 下 `menu_confirmed`**：由 `StartMenu` 相位 + 该 tick 前的 START 沿 + 选择 Start 推导（sim 内部已消费输入）；单测锚标准 f350（confirm）与 TAS f18（age=2 非 confirm）。
- **入口/资产失败**：标题/开场资产缺失或 `select` 失败 → 黑屏/错误返回，不 panic（`Option` 传播；`NesRenderer` 构造失败时回退全黑场景）；`--index-face` 写盘失败报错退出。
- **门禁误报**：`game-app`/`game-render` 无 hex/NES 词；解码常量在 `game-render-nes`。
- **回退**：每步独立 commit；`Renderer::select` 默认 no-op 保证旧路径可用；`SceneProjection` 签名变更一步到位（仅 2 impl + 测试，不做双入口）。
- **性能**：`TitleAssets` 构造期缓存；`select` 幂等；`index_frame` 仅工具路径使用。

## 7. 验收判据（DoD）

- [x] `title-none`（19..539）**521/521 PASS**；`title-start`（310..804）**494/495 一致 + f361 已登记例外**；`intro-tas`（19..470）**450/452 一致 + f19、f29 已登记例外**——`tools/title_intro_diff.py` 报告 `docs/findings/title-intro-rendering-reports/`；title-start 805..810 与扩展 300..900（92/601）为既有 Skree 逻辑差（不计入 P3 窗，见 findings §5）。
- [x] `game-pc` 窗口冒烟通过（`/tmp/p3_win_*.png`）：标题（METROID logo/TM/PUSH START BUTTON/©1986/金地面/星）→Enter→菜单（START/CONTINUE+游标）→Enter→进入窗→开场（房间+偶数帧正面 Samus 闪烁，无 HUD/敌）→解锁后 gameplay 正常（移动/跳跃/HUD/Skree 俯冲）。
- [x] `cargo test --workspace` 全绿（新增单测）；`gates/cli.py check` PASS=26 FAIL=0 SKIP=3 TOLERATED=1（`rust_test_count` 2275 已 `baseline update`，reason 已按 verifier B7 修正）；`architecture_boundary strict=0`；无调试残留/临时 examples。
- [x] `docs/findings/title-intro-rendering.md` + 文档口径更正；独立 verifier 复核（P3-5 首轮执行 → FAIL，仅文档/记录类 B1–B10；已按意见修订，见 §10，待复验）。
- [x] 范围外显式：ending/password/GameOver/credits（按 gameplay 投影）、标题 f547+ 特效、A1–A6、A10 未修。

## 8. 待用户确认 / 遗留（已结）

> 【2026-12-25 结】原 4 项待确认均获用户 m69734「全部接受，继续」确认（A10 只记录；boot f1–18 确定性黑屏不严格对拍；新增只读访问器；顺序 P3-0→P3-5）。

遗留（范围外/另立任务）：
1. A10（TAS 标题/菜单 boot 5 tick 相位差）只记录不修；如需 TAS 标题逐帧一致，另立任务修 `TitleFlow`。
2. 标题 f540+ 闪烁特效（`FlashEffect` 等）未建模、未覆盖。
3. `title-start` f805+ 既有 Skree 停顿相位差（A2 族，扩展 300..900 为 92/601）；`enemy_frame_count`/`FrameCount` 已排除为原因，根因在移动指令串时序，待敌人 AI 任务。
4. f29/f361 半写房间帧机制未明（冻结瞬态 1 帧/路线）；如需逐帧 100%，需 PPU 写缓冲层建模。
5. `star_override` 为绝对帧号表（仅当前路线成立）；`show_cursor` 的 `age>=3` 分支两条路线均未触发（待新路线补测）。
6. `gates/cli.py visual` 为 P3 前既有的已知红（stale 产物 + 账外 87/144），留待 L4 旧账清理/重采。

## 9. 参考
- ASM：`refs/m1disasm/SRC/prg0_title.asm`（TitleRoutinePtrTable、StartContinueScreen15/1B、ChooseStartContinue、METROIDFadeIn、LoadPalData、@PalSelectTbl、StarPaletteSwitch、IntroStarPalettePtrTable、PrepPPUPaletteString、DrawIntroBackground）、`prg7_engine.asm`（SamusIntro、SamusInit、CheckPaletteWrite、SelectSamusPalette、InitTitleGFX、SetSamusAnim/ObjFramePtrTable）、`areas_common.asm`。
- 资产：`crates/game-data/src/assets.rs`；`assets/metroid.pack` 解包（`PalOffs=51/PalData=50/IntroStarPal=68`；`palette_stream(0,idx)` body=`3f 00 20`+32B+00；`intro_star_palettes` 80B；`obj_anim_index_tbl` key 221 → `[3,4,5,255,7,255,23,8,…]`）。
- 工具：`tools/fceux_lag_frames.py`（FCEUX Lua 探针骨架与经验：避免尾部 `end` 前嵌 `function`、用 in-ram 计数器）、`tools/contract/oracle_driver.py`、`tools/l4_fceux_judge.py:40,82-84`。
- 参考帧/探针：`/tmp/fceux_titlenone/`、`/tmp/fceux_title/`、`/tmp/fceux_boot/`、`/tmp/fceux_play2/`、`/tmp/fceux_intro/`、`/tmp/fceux_blink/`；`/tmp/title_probe.txt`；`/tmp/audit_r2/`、`/tmp/audit_r2m/`、`/tmp/audit_r2s/`；`/tmp/t7_full_o/oracle.jsonl`（TAS 路线 `flow.title_routine`）。
- 复核：`/tmp/p3-audit.md`（一轮）、`/tmp/p3-audit-r2.md`（二轮 MF1–MF11/SF1–SF11 + §F 复现命令 + §3 对一轮的自我更正）。
- 方案：`docs/superpowers/plans/2026-12-22-task7-tas-parity-and-pixel-evidence.md`、`2026-12-24-fidelity-cost-review-and-repair.md`。

## 10. P3-5 修订记录（独立 verifier 首轮 FAIL → 修订）

> 独立对抗复核 `verifier-p3`（只读、独立重采 FCEUX 基线并重跑 modern）结论：实现层成立（重采基线与 `/tmp/p3_base` sha256 全同；workspace 2275 passed / 0 failed；无回归、无硬编码、无逻辑层 env 钩子）；**VERDICT FAIL 全部落在文档/记录/流程（B1–B10）**。已按以下修订；报告 `/tmp/p3_verify/verdict.md`。

| # | 意见 | 修订 |
|---|---|---|
| B1 | findings §5 归因错（激活/步速同拍；不是半速） | §5 重写：激活同拍（槽 4 @tick802、槽 5 @tick803）、步速同 1 px/tick、差异=移动指令串**停顿窗口相位错位**（周期 8、错约 4 tick）；`FrameCount` 相位差 3 已排除（Skree 移动不读 `frame_count`）；根因未定位、归 A2 |
| B2 | 805+ 差异范围不止 6 帧 | §3/§5 披露扩展 `300..900`：**92/601 坏帧**（区间 `[361],[805..819],[821..843],[845..867],[869..875],[877..883],[885..900]`）；严格窗 310..804 合法（首个失败帧前）；报告 `title-start-extended-300-900.md` |
| B3 | §6 A10 解释错 | §6 重写：boot 相位差 5 tick（sim tr=27@f9–10 vs FCEUX f14–15；sim 菜单 f12–19 vs FCEUX f17–19）；modern f19=`3afb0aea…`（菜单+游标，`menu_age=7`）vs FCEUX f19=`cdc02e70…`（确认拍无游标）；modern f12=`cdc02e70…` 证明菜单渲染一致 → 48 px 仅游标 |
| B4 | boot f1–18 为确定性，非「非确定」 | findings §9 与 baseline §1 更正：两次采集逐字节同（f1–7 `0x00`、f8 混合、f9–18 `0x3F`，上电伪影非游戏输出；modern 黑 `0x0F`，不严格对拍） |
| B5 | §2 命令/产物错 | §2 重写：`title_probe.py sched --out <dir>` 产物是 `<dir>/case.sched`（scenario）或 `<dir>/movie.sched`（TAS）；不带 `--accept-frames` 时 f361 与 f19/f29 判 FAIL（严格面 494/495、450/452），「通过」= 已登记例外被接受；全部报告按同窗重生成并入库 `docs/findings/title-intro-rendering-reports/` |
| B6 | plan header/DoD/§8 过期 | header 状态=已实施完成；§0 更新提交号；§7 DoD 全部 `[x]` 并更新数字；§8 标「已结」 |
| B7 | `baseline_history` reason 含占位残留、+3 归属错 | `baseline_history.jsonl` 末条 reason 修正（game-app 1 + game-render-nes 2；game-rules-nes 为改名重写、scene_projection 为断言收紧）；`sync-anchors` 重同步 SHA256SUMS |
| B8 | visual FAIL 未登记 | findings §9 登记为**已知红（P3 前既有）**：stale 产物 + 第一腿 99/100、渲染腿 45/100（账内容忍 3、账外 87/144）；`l4` PASS（gen4：172 格 match 21/diff 151）；P3 未触及那些路径 |
| B9 | `title-start.txt` 注释 off-by-one | 注释全量更正（f310 标题、f311–312 黑、f313–314 无游标、f315–351 游标、f352–360 黑、f361 半写、f362–501 房间、f502 首 Samus、f803 首 Game/HUD、f805+ 范围外） |
| B10 | §0 需分类；title-none 321..546 未覆盖 | §0 结论与 §9 分三类（未实现 PPU 帧内时序冻结 / boot 相位 / 既有敌 AI 相位）；**`title-none` 扩采至 f539**（改 `tools/scenarios/title-none.txt`、`tools/title_probe.py` CASES 与 docstring；重采基线与 modern；对拍 **521/521 PASS**，覆盖 f321..539 星循环；f540+ 闪烁特效范围外并注明） |
| 建议 | `show_cursor age>=3` 未覆盖；`star_override` 绝对帧表；`sprites.len()>1` 偏松；各 docstring 旧口径 | `view.rs` 补规则限制注释（`age>=3` 未触发、`star_override` 仅当前路线）；`scene_projection.rs` 收紧为 8 / 23 / 40 精确断言；`title_probe.py`/`title_intro_diff.py` docstring 按新口径更新；`title_intro_diff.py` 新增 `--accept-frames` 与 docstring 重写 |

修订后 `verifier-p3` 第二轮只读复验：**实现/测试/报告/基线/门禁全部独立复核 PASS**；VERDICT 仍 FAIL，仅因 §5 文本勘误（R1–R6，见下），已逐条修正，待终验。

### 10.1 第二轮复验阻断项（R1–R6）修订

| # | 意见 | 修订 |
|---|---|---|
| R1 | §5 槽 4 序列/表述与实测不符（FCEUX 810–815→199、停 816–817、818→200；modern 漏 810–811→195 段） | §5 按实测逐 tick 重写槽 4/槽 5 的移动/停顿序列（FCEUX 槽 4：803=189→807=193、停 808–809、移动 810–815→199、停 816–817、818→200、停 819+；modern：803=189、停 804–805、移动 806–811→195、停 812–813、移动 814–818→200、停 819+） |
| R2 | 「动画 `ad`/`ai` 两侧同步」以偏概全（槽 5 亦错相） | §5 限定为槽 4 `ad`/`af` 同步；补槽 5 错相实测（FCEUX `ad5=8`@802/803 vs modern 3；`af5=89` FCEUX f811 / modern tick 806；`af5=94` FCEUX f819 / modern tick 817）→ 同归 A2 |
| R3 | 「`intro-tas` 无 Skree」不实（f469–470 有 2 只静止 Skree 且一致） | §5 改为「窗内未进入 Skree 移动相位，f469–470 的静止 Skree 精灵与 FCEUX 一致」 |
| R4 | 引用 `enemy.slots` 残差范围错 | §5 改 `f1570–2345 / f2803–122700`（对齐 `tas-validation.md` A2） |
| R5 | 「两类差异」实列三项 | §4 改「差异归类见 §0（严格窗内两类例外 + 范围外一类）」 |
| R6 | plan §2.1 line 66 仍 `f19–f320`；§0 未落 P3-5 提交号 | §2.1 改 `f19–f539`；§0 状态行落 `1460f929` + 复验说明 |
| 建议 | `--accept-frames` 无 WARN；baseline 变化帧清单仅到 307；f809 首差坐标 | `title_intro_diff.py` 对未匹配差异的 `--accept-frames` 帧打 WARN；`title-intro-baseline.md` §3.1 补 f321..539 变化帧（323,339,…,531）；§5 列出 f805–810 各帧首差坐标/差异量；`title-none.txt` 注 scenario-lint WARN 为良性误报 |
