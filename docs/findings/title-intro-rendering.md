# 标题屏 / 开场渲染实施与 FCEUX 逐帧对拍结果（P3-4 / P3-5）

- 日期：2026-12-25（P3-5 按独立对抗复核 `verifier-p3` 的 FAIL 意见修订：B1–B10）
- 方案：`docs/superpowers/plans/2026-12-25-title-intro-rendering.md`（v2.1，`7fcbc465`）
- FCEUX 基线：`docs/findings/title-intro-baseline.md`（P3-0，`3b30463d`；P3-5 将 `title-none` 扩采至 f539）
- 证据级别：**A**（FCEUX 2.2.3 逐帧 `p` 面 vs 现代 `--index-face` 逐帧 `p` 面，256×224 逐像素比较；原始产物 `/tmp/p3_base/`、`/tmp/p3_modern/`、`/tmp/p3_ext2/`，报告存 `docs/findings/title-intro-rendering-reports/`，可由 §2 命令重建）
- 结论：**标题屏/菜单/进入窗/开场 SamusIntro 已按 FCEUX 逐帧渲染**（原「不可玩」的根因已定位并修复：标题与开场渲染缺失、精灵错按 8×16 画、无 8 精灵/扫描线限制、Samus 朝向未镜像、开场动画帧状态错误）。
- 对拍结论（P3-5 重跑，报告见 §3）：`title-none` **521/521 PASS**；`title-start` 严格窗 310..804 **494/495 一致 + f361 已登记例外**（1 帧）；`intro-tas` **450/452 一致 + f19、f29 已登记例外**（2 帧）。
- 严格窗内**仅 3 类已登记差异**，均非本次渲染实现缺陷（§4–§6）：① 半写房间冻结瞬态（f29 / f361，PPU 帧内时序未实现）；② TAS 路线 boot 相位差导致的游标残影（f19，A10 只记录）；③ `title-start` f805+ 的既有 Skree 移动相位差（既有敌人 AI 逻辑差，扩展至 900 帧为 92/601，范围外，§5 披露）。

## 1. 交付内容（分层）

| 层 | 文件 | 内容 |
|---|---|---|
| sim 只读访问器 | `crates/game-rules-nes/src/{flow.rs,sim.rs}` | `menu_age`/`menu_confirmed`/`continue_selected`/`intro_lock_total`/`intro_lock_elapsed`/`intro_timer_delay`/`intro_timer`/`entering_remaining`（不改行为） |
| 中立视图 | `crates/game-render/src/lib.rs` | `ScreenKind{Title,Menu,Intro,Entering,Game}`、`TitleView{visible,fade_step,star_override}`、`MenuView{selection,show_cursor}`、`IntroView{area,layout,samus,samus_palette_stage}`、`EnteringView{layout,room_visible}`、`ScreenView`、`PlayerView.facing`；`SceneProjection::project(&ScreenView)`、`palette_bytes()`；`Renderer::select`/`render_index` |
| 视图规则 | `crates/game-app/src/{view.rs,session.rs}` | `screen_kind`/`screen_view`（**像素帧 f = tick+1**：`frame = tick_count+1`）；标题可见 `frame>=19`、`fade_step` 阈值 `[100,116,132,148,164,180,196]`、`star_override` 按基线表（绝对帧号表，限制见 §9）；菜单 `show_cursor = confirm ? age>=3 : age>=2`；开场 `stage = samus_palette_stage(intro_timer())`、`frame` 偶且 `stage>0` 画正面帧 7 |
| NES 解码/投影 | `crates/game-render-nes/src/{title.rs,scene.rs,present.rs}` | `TitleAssets::load()`（`vram_intro` 只应用 NT0 记录、`vram_start_continue`、`intro_stars_data` 40 星、`intro_star_palettes` 8×10）；`title/menu/intro/entering` 投影与调色板字节（bank0 流 0/5..11/12、bank1 流 0+`18+stage`）；`NesRenderer{rasterize: SurfacePainter, gfx_ids}`（`select` 切 `TITLE_GFX_IDS`/区域 GFX 集；`index_frame` 产出 256×240 索引面）；**8×8 精灵**；**8 精灵/扫描线**；朝向镜像（`obj_cntrl 0x10`，正面帧不镜像） |
| 接线 | `crates/game-pc/src/main.rs` | `--index-face <dir>`/`--index-case <name>`（仅 headless；写 `<case>.p` 256×224（行 8..=231）与 `<case>.meta.json` `surface_from=2`）；`run_window`/`run_headless` 每 tick `renderer.select` |
| 测试 | `crates/game-contract/tests/{title_timeline.rs,scene_projection.rs}`、`crates/game-render-nes/src/present.rs`、`crates/game-rules-nes/src/player.rs` | 三路线时间线；标题/菜单/开场对齐（40 星、8 颗 Samus 精灵、23 颗首 gameplay 精灵、HUD 10）；8 精灵/扫描线丢弃；8×8 精灵；朝向镜像；`running_jump_with_direction_starts_jump_animation_immediately`（ASM `SamusAccelY` 0x18/0x12 为正） |

## 2. 复现命令

```bash
# FCEUX 基线（/tmp/p3_base；title-none 为 539 帧、19..539）
python3 tools/title_probe.py capture --case title-none  --out /tmp/p3_base
python3 tools/title_probe.py capture --case title-start --out /tmp/p3_base
python3 tools/title_probe.py capture --case intro-tas  --out /tmp/p3_base

# 现代侧索引面（face = tick+1）
cargo build --release -p game-pc --locked
# scenario 用例：sched 产物是 <out>/case.sched；TAS 用例：<out>/movie.sched
python3 tools/title_probe.py sched --case title-none  --out /tmp/p3_modern/sched/title-none
python3 tools/title_probe.py sched --case title-start --out /tmp/p3_modern/sched/title-start
python3 tools/title_probe.py sched --case intro-tas  --out /tmp/p3_modern/sched/intro-tas
./target/release/game-pc --headless --tas-sched /tmp/p3_modern/sched/title-none/case.sched \
  --index-face /tmp/p3_modern --index-case title-none
./target/release/game-pc --headless --tas-sched /tmp/p3_modern/sched/title-start/case.sched \
  --index-face /tmp/p3_modern --index-case title-start
./target/release/game-pc --headless --tas-sched /tmp/p3_modern/sched/intro-tas/movie.sched \
  --index-face /tmp/p3_modern --index-case intro-tas

# 逐帧对拍（与 §3 表同窗；--accept-frames 为已登记例外帧，报告仍列出其差异）
python3 tools/title_intro_diff.py --case title-none  --fceux /tmp/p3_base --modern /tmp/p3_modern \
  --from 19  --to 539 --report /tmp/p3_reports/title-none.md  --json /tmp/p3_reports/title-none.json
python3 tools/title_intro_diff.py --case title-start --fceux /tmp/p3_base --modern /tmp/p3_modern \
  --from 310 --to 804 --accept-frames 361 --report /tmp/p3_reports/title-start.md --json /tmp/p3_reports/title-start.json
python3 tools/title_intro_diff.py --case intro-tas  --fceux /tmp/p3_base --modern /tmp/p3_modern \
  --from 19  --to 470 --accept-frames 19,29 --report /tmp/p3_reports/intro-tas.md --json /tmp/p3_reports/intro-tas.json
```

- **严格性**：`title_intro_diff.py` 逐帧比较 FCEUX `.p` 与 modern `.p`（256×224，NES 屏幕行 8..=231）的**调色板项值**（6-bit 颜色值，如 `0x0f`/`0x3c`；比 2-bit 槽位更严，覆盖 nametable/属性/精灵/调色板 RAM 内容），**不比较 RGB**（NES 调色板表→宿主 RGB 映射是独立问题，见 §9）。任一帧 `mismatch>0` 即 FAIL；**不带 `--accept-frames` 时**，f361 与 f19/f29 会使工具判 FAIL（严格面：`title-start` 494/495、`intro-tas` 450/452）——本文件的「通过」= 已登记例外被接受，不隐藏差异。
- **产物**：`/tmp/p3_reports/*.md|json`（P3-5 重跑）与 `docs/findings/title-intro-rendering-reports/*.md`（入库副本：`title-none.md`、`title-start.md`、`title-start-strict.md`、`title-start-805-810.md`、`title-start-extended-300-900.md`、`intro-tas.md`、`intro-tas-strict.md`）。
- **扩展采集（§5 披露用）**：临时把 `title-start` 场景复制为 900 帧（`frames 900`），采 `surface 300..900` 并跑同长度 modern → `title-start-extended-300-900.md`（92/601 差异，见 §5）。

## 3. 对拍结果（终轮，P3-5 重跑）

| case | 窗 | 一致 / 总帧 | 已登记例外 | 未登记差异 | 判定 |
|---|---|---|---|---|---|
| `title-none` | 19..539 | **521 / 521** | 0 | 0 | **PASS**（含 7 步淡入、星调色板、f321..539 星循环外推全对） |
| `title-start` | 310..804 | **494 / 495** | 1（f361，13272 px） | 0 | **PASS**（含 1 条登记例外 §4） |
| `title-start`（范围外披露） | 805..810 | 0 / 6 | 0 | 6（103/134/248/268/237/134 px） | 既有 Skree 移动相位差（§5），不计入 P3 严格窗 |
| `title-start`（扩展披露） | 300..900 | 509 / 601 | 0 | 92（f361 + f805..819/821..843/845..867/869..875/877..883/885..900） | 同上，随 Skree 下落扩散（§5），范围外 |
| `intro-tas` | 19..470 | **450 / 452** | 2（f19，48 px；f29，13272 px） | 0 | **PASS**（含 2 条登记例外 §4/§6） |

- 严格窗边界依据：`title-start` 首个未登记失败帧是 f805，故严格窗取到 **804**（f804 为末个一致帧）；`title-none` 首个范围外变化是 f540（METROID 闪烁特效），故取到 **539**。
- `title-none` 覆盖 f321..539 的星循环外推（`star_override` 的 `227..` 分支），f540+ 闪烁特效未覆盖（范围外）。

## 4. 已冻结瞬态：半写房间帧（f29 / f361）

- 现象：FCEUX 在进入黑屏窗最后一帧（TAS f29，标准 f361）显示一个「房间整体下移 10 行」的半写画面（`f29[10:224] == f30[0:214]` 逐像素全等；顶 10 行是房间头部内容，不匹配 f30 任何 10 行窗口）。FCEUX RAM 探针（`/tmp/scroll_probe.py`，f1–40）：`ScrollX=ScrollY=0` 全程、`ScrollDir=2`、`RoomNumber=9@f26–27`→255@f28+、`MainRoutine` 0@f19–22/1@f23–27/2@f28–29/8@f30；PPU 影子 `PPUMASK=6`@f20–27→`30`@f28、`PPUCTRL=0x10`@f20–22→`0x90`@f23+。
- 判定：机制未明（非滚动寄存器），源码层属于「摊平模型」之前的 NES PPU 单帧半写瞬态（nametable 写 / CHR 交换 / 滚动复位之间的 1 帧）。**P3 不实现**：`Entering` 按 `entering_remaining` 分黑/房间两态（`room_visible = remaining <= 1`），f29/f361 按完整房间输出，登记为**冻结瞬态 1 帧/路线**。严格窗内其余帧不因此放宽。
- 差异归类见 §0 结论（严格窗内两类例外 + 范围外一类）：f29/f361 = **未实现 PPU 帧内时序**（非渲染缺陷，冻结）；f19 = **boot 相位**（§6）；f805+ = **既有敌 AI 相位**（§5，范围外）。

## 5. `title-start` f805+：Skree 移动停顿相位差（既有敌人 AI 逻辑差，非 P3）

- **首个差异帧 f805**（状态 tick 804）：Skree 槽 4（x≈188）FCEUX `x=190` vs modern `189`；前一状态 tick 803 两侧一致（189）。首差像素与差异量：f805 (188,25) 103 px、f806 (188,25) 134 px、f807 (93,25) 248 px、f808 (93,25) 268 px、f809 (94,25) 237 px、f810 (95,25) 134 px；随 Skree 下落扩散。
- **实测（FCEUX state@f vs modern state@tick，同帧号对齐；`/tmp/p3_verify/fc_start.txt`、`/tmp/p3_verify/probe_out.txt`、`/tmp/p3_verify/oam_start.jsonl`）**：
  - 激活同拍：槽 4 `st=2` @tick 802；槽 5 `st=2` @tick 803（两侧一致）。
  - 步速相同（移动时 1 px/tick）；槽 4 的动画字段 `ad`/`af` 两侧逐帧一致；**槽 5 的 `ad`/`af` 亦错相**（FCEUX `ad5=8` @f802/f803 vs modern `ad5=3`；`af5=89` FCEUX 起于 f811、modern 起于 tick 806；`af5=94` FCEUX 起于 f819、modern 起于 tick 817）→ 同属既有敌 AI 差异，一并留 A2。
  - 差异 = **Skree 移动指令串的停顿窗口相位错位**（周期约 8 tick，错约 4 tick）：
    - 槽 4 FCEUX x：803=189 → 807=193（移动）、**停 808–809**（193）、移动 810–815（194→199）、**停 816–817**（199）、818（→200）、**停 819+**；
    - 槽 4 modern x：803=189（移动）、**停 804–805**（189）、移动 806–811（190→195）、**停 812–813**（195）、移动 814–818（196→200）、**停 819+**；
    - 槽 5 同构错相：FCEUX 移动 804–805（92→94）、**停 806–807**、移动 808–813（→100）、**停 814–815**、移动 816–819（→104）、**停 820+**；modern 移动 804–805（92→94）、移动 806–809（→98）、**停 810–811**、移动 812–817（→104）、**停 818+**。
- **排除的假设**：`enemy_frame_count`（modern tick 800=5、tick 810=15）与 FCEUX `FrameCount`（f801=2、f811=12）相位差 3，但 **Skree 移动不读 `frame_count`**（仅 `ai.rs:261` 动画相位、`boss.rs:144/257`、`common.rs:675/801/833`）→ 不是半速/`FrameCount` 奇偶问题，也不是激活时序问题。
- **归属**：Skree 移动由 `crates/game-rules-nes/src/enemies/{ai.rs,movement.rs}` 的移动指令串驱动（`skree()` L180–205：`pre_ai_status` 1→`no_move(8)`、3→`no_move_no_anim()`，其余按 `movement_instruction()`；`>=17` 递减 `jump_displacement`→0 时 `status=0` 并生成 4 弹；15/16 → `jump_displacement=58`）。停顿窗口的相位错位发生在既有敌人移动指令时序中，根因未定位；与 Task1 已登记的 `enemy.slots` f1570–2345 / f2803–122700 残差同族（`docs/findings/tas-validation.md` A2：离屏敌人门控/激活）。**不是**标题/开场渲染引入的差异（`title-none` 全 PASS；`intro-tas` 窗内未进入 Skree 移动相位，f469–470 的静止 Skree 精灵与 FCEUX 一致）。
- **未修复**，留给敌人 AI 对拍任务（A2）。严格窗因此取 `title-start` **310..804**（含标题/菜单/黑屏窗/进入/开场 P13–P16/首 HUD 全部帧）。

## 6. TAS 路线 f19 菜单游标（A10，仅记录）

- 差异：`intro-tas` f19，48 px（游标 8×8 at x=80,y=89）；现代 f19 哈希 `3afb0aea…`（菜单+游标，`menu_age=7`），FCEUX f19 哈希 `cdc02e70…`（确认拍，无游标）。
- **原因（实测更正）**：是 **boot 相位差 5 tick** 造成的菜单停留帧数不同：sim `tr=27@f9–10`、`tr=22@f11`；FCEUX `tr=27@f14–15`、`tr=22@f16–18`；sim 菜单帧 f12–19（8 帧），FCEUX f17–19（3 帧）。现代 f12 哈希 `cdc02e70…` = FCEUX 菜单文本帧 → **菜单渲染本身一致**，48 px 差异仅为游标。
- 规则正确性：标准路线 `show_cursor` 完全对齐（f313–314 无游标、f315 起有游标、f350/f351 带游标，见 `title_timeline.rs`）。A10 已裁定 TAS 路线菜单帧不纳入严格判据（boot 相位差属既有问题，不属 P3），保留记录，不追修。

## 7. 实现过程中确认的 FCEUX/ASM 事实（根因→修复）

1. **标题 NT0/NT1 折叠**：`vram_intro` 同时含 NT0（logo/©/PUSH START/地面/属性）与 NT1（开场故事文字）记录；`decode_nametable` 只应应用 `(0x2000..0x2400)` 记录（`addr & 0x3FF` 折叠到 NT0），否则星/地面错位。
2. **空瓦填充**：NT 记录前先以 `0xFF` 填充 960 瓦 + 64 属性（`vram_intro` 未写位置）。
3. **8×16 → 8×8 精灵**：`PPUCTRL=0x90`（`PPUCTRL_OBJH_8`，bit 5=0）→ 所有精灵 8×8；旧 `draw_sprite` 按 8×16 画（把相邻两片拼成 16 高）是用户「萨姆斯/敌人乱码」的根因。`SMALL_SPRITE_FLAG=0x0100` 语义是「屏幕固定（忽略 scroll offset）」，不是 8×8 开关；`intro_stars_data` 星与 HUD 带该标志，开场 Samus 不带。
4. **8 精灵/扫描线**：`rasterize` 按 OAM 顺序每 scanline 最多 8 颗（`allowed: Vec<[bool;8]>`）；修复 f470/f804 的 12 px（9 颗同线）。
5. **朝向镜像**：`PlayerView.facing`（左=0/右=1）→ `samus_frame_sprites(..., mirror)`：`obj_cntrl=0x10`（ASM `SamusDir` 左时 `objCntrl ^= 0x10`；正面帧强制不镜像）。
6. **动画帧与 `SetSamusAnim` 语义**：`ANIM_FRONT=4`（ObjFrame 7 正面站姿，`new_ready` 初始）；`SetSamusAnim` = `reset=index`、`delay=0`；`tick_running_air` 方向路径与 `tick_running_ground` wanted_anim 改用它（ASM `SamusRun_CheckHorzMovementMidair` 的 `lda SamusAccelY; bmi` 因重力 0x18/0x12 为正永不拦截 → 上升中按住方向立即 `SetSamusAnim(Jump)` → 帧 16、index+1 → `IsScrewAttackActive` 激活）。测试 `running_jump_with_direction_starts_jump_animation_immediately` 按此重写。
7. **标题调色板流**：bank0 流 0=Palette00；5..11=淡入（只改 bg2/bg3 前 2–3 色，全 32B 重写）；12=Palette0C（菜单）；16..18 备用。开场 stage k(1..4) → bank1 流 `18+k`（19..22 = Palette13..16，写 `$3F11..13`），`apply_request(area, 19+k)`。
8. **游标**：`title_start_cont`=[0x60,0x78]（START/CONTINUE 的 OAM y）；屏幕 y = OAM y+1（97/121）；x=0x50；tile=$6E；pal=3；priority=true；8×8 小精灵；`show_cursor = confirm ? age>=3 : age>=2`（age 从进入 StartMenu 的 tick 记 0；`age>=3` 分支两条路线均未触发，规则来自方案审计，待新路线补测）。
9. **开场可见帧**：`stage = samus_palette_stage(intro_timer())`（`t3<=4→4, <=11→3, <=20→2, <=30→1, >30→0/不画`）；`frame` 偶（tick 奇）才画；f467/f801 不画、f468/f802 正面无 HUD、f469/f803 起 HUD。
10. **帧↔tick**：FCEUX 像素帧 f = render(tick f−1)；`--index-face` 写 face=tick+1（`surface_from=2`）。
11. **`--index-face` 输出**：256×224 索引（行 8..=231），`<case>.p` 与 `<case>.meta.json`；`game-pc` 启动参数解析，不引入逻辑层 env 钩子（`no-env-hooks` 通过）。

## 8. 窗口冒烟（手动）

- `DISPLAY=:0 ./target/release/game-pc --scale 2 --fps 60` → 截图 `/tmp/p3_win_{title,menu,enter,intro,game,move}.png`：
  - 标题：METROID logo + TM + PUSH START BUTTON + ©1986 NINTENDO + 金地面 + 星（与 FCEUX 基线结构一致）；
  - Enter → START/CONTINUE 菜单（游标在 START）；Enter → 进入窗（10 帧黑）→ 房间/开场（Samus 闪烁）；
  - ~8 s 后 Samus 可操作（右移、HUD「EN 30」、Skree 俯冲）；Esc 退出。
- 已知：Xvfb :77 上 `minifb` 开窗失败（`Failed to create window`，疑 XIM/locale）；真实 `DISPLAY=:0`（XWayland）正常。

## 9. 门禁与已知红 / 范围外 / 遗留

- **门禁**（P3-5）：`gates/cli.py check` PASS=26 FAIL=0 SKIP=3 TOLERATED=1（`rust_test_count` 2275，`baseline_history` 已登记；SKIP 为 visual/l4/proof 类需显式参数项，TOLERATED 为既有 trace-diff 已知偏差）。`gates/cli.py l4` PASS（FCEUX 判定腿 gen4：172 格 match 21 / diff 151；腿已切代际，不与旧 Mesen ratchet 比较）。
- **已知红（P3 前既有，不属 P3）**：`gates/cli.py visual` 当前 **FAIL**——两静态面为 stale 产物（`oracle/screens/` 11-02、`shots/` 12-23、`analysis/render-shots/` 10-26，均早于 P3；`git diff --stat 3b30463d~1..72bbbea8` 未触及 `game-core`/`oracle/`/`game-shell`/`shots`）；本轮实测：第一腿 99/100 失败、渲染腿 100 金面帧 45 失败（白名单 0、账内容忍 3、账外 87/144 项未登记）。处理：留待 L4 旧账清理/重采；P3 的渲染验证由逐帧 `p` 面对拍替代（更严）。
- **`star_override` 限制**：实现为绝对帧号表（按标准路线实测），只对「标题自 tick 0 进入、无重入」成立；重入或换路线需改由 `IntroStarOffset`/`PaletteDataPending` 等仿真态推导（当前 Sim 未导出）。已在 `view.rs` 注释标注。
- **`show_cursor` 的 `age>=3` 分支**：两条实测路线均未触发（标准 confirm 时 age=38；TAS 属 A10），无测试覆盖；规则来自方案审计（P13），待新路线补测。
- **非渲染（A1/A2 等）仍待 Task1 后续**：A1 光束破坏 2×2 元瓦（f5693 起）、A2 敌人离屏门控/激活（含 805+ Skree 停顿相位）、A4 s5 早死、A5 手动试玩记录、A6 首死链。
- **`f29/f361` 半写帧**机制未明（若将来要逐帧 100%，需在 PPU 写缓冲层建模）。
- **调色板 RGB 表**与 FCEUX 输出不同（`NES_PALETTE` vs FCEUX RGB）——L4 白名单已有调色板映射豁免；本次逐帧对拍只比 `p` 索引面，不比较 RGB。
- **覆盖范围**：标题/菜单/开场仅覆盖 `title-start` 标准路线与 `intro-tas` TAS 路线；Continue/密码/GameOver/Ending 画面仍不在此次范围（v6 阶段 1 范围外）。`title-none` 覆盖到 f539（f540+ 闪烁特效范围外）。
- **boot f1–18**：FCEUX 为确定性上电态（f1–7 `0x00`、f8 混合、f9–18 `0x3F`，两次采集逐字节相同），modern 输出黑 `0x0F`；不参与严格对拍（非游戏输出）。
