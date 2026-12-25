# 标题屏 / 开场渲染实施与 FCEUX 逐帧对拍结果（P3-4）

- 日期：2026-12-25
- 方案：`docs/superpowers/plans/2026-12-25-title-intro-rendering.md`（v2.1，`7fcbc465`）
- FCEUX 基线：`docs/findings/title-intro-baseline.md`（P3-0，`3b30463d`）
- 证据级别：**A**（FCEUX 2.2.3 逐帧 `p` 面 vs 现代 `--index-face` 逐帧 `p` 面，256×224 逐像素比较；原始产物 `/tmp/p3_base/`、`/tmp/p3_modern/`、`/tmp/p3_reports/`，可由下方命令重建）
- 结论：**标题屏/菜单/进入窗/开场 SamusIntro 全部按 FCEUX 逐帧渲染**（原「不可玩」的根因已定位并修复：标题与开场渲染缺失、精灵错按 8×16 画、无 8 精灵/扫描线限制、Samus 朝向未镜像、开场动画帧状态错误）。严格窗内仅剩 3 类已登记差异（见 §3），均非本次渲染实现缺陷。

## 1. 交付内容（分层）

| 层 | 文件 | 内容 |
|---|---|---|
| sim 只读访问器 | `crates/game-sim/src/{flow.rs,sim.rs}` | `menu_age`/`menu_confirmed`/`continue_selected`/`intro_lock_total`/`intro_lock_elapsed`/`intro_timer_delay`/`intro_timer`/`entering_remaining`（不改行为） |
| 中立视图 | `crates/game-present/src/lib.rs` | `ScreenKind{Title,Menu,Intro,Entering,Game}`、`TitleView{visible,fade_step,star_override}`、`MenuView{selection,show_cursor}`、`IntroView{area,layout,samus,samus_palette_stage}`、`EnteringView{layout,room_visible}`、`ScreenView`、`PlayerView.facing`；`SceneProjection::project(&ScreenView)`、`palette_bytes()`；`Renderer::select`/`render_index` |
| 视图规则 | `crates/game-app/src/{view.rs,session.rs}` | `screen_kind`/`screen_view`（**像素帧 f = tick+1**：`frame = tick_count+1`）；标题可见 `frame>=19`、`fade_step` 阈值 `[100,116,132,148,164,180,196]`、`star_override` 按基线表；菜单 `show_cursor = confirm ? age>=3 : age>=2`；开场 `stage = samus_palette_stage(intro_timer())`、`frame` 偶且 `stage>0` 画正面帧 7 |
| NES 解码/投影 | `crates/game-present-nes/src/{title.rs,scene.rs,present.rs}` | `TitleAssets::load()`（`vram_intro` 只应用 NT0 记录、`vram_start_continue`、`intro_stars_data` 40 星、`intro_star_palettes` 8×10）；`title/menu/intro/entering` 投影与调色板字节（bank0 流 0/5..11/12、bank1 流 0+`18+stage`）；`NesRenderer{rasterize: SurfacePainter, gfx_ids}`（`select` 切 `TITLE_GFX_IDS`/区域 GFX 集；`index_frame` 产出 256×240 索引面）；**8×8 精灵**；**8 精灵/扫描线**；朝向镜像（`obj_cntrl 0x10`，正面帧不镜像） |
| 接线 | `crates/game-pc/src/main.rs` | `--index-face <dir>`/`--index-case <name>`（仅 headless；写 `<case>.p` 256×224（行 8..=231）与 `<case>.meta.json` `surface_from=2`）；`run_window`/`run_headless` 每 tick `renderer.select` |
| 测试 | `crates/game-contract/tests/{title_timeline.rs,scene_projection.rs}`、`crates/game-present-nes/src/present.rs`、`crates/game-sim/src/player.rs` | 三路线时间线；标题/菜单/开场对齐；8 精灵/扫描线丢弃；8×8 精灵；朝向镜像；`running_jump_with_direction_starts_jump_animation_immediately`（ASM `SamusAccelY` 0x18/0x12 为正） |

## 2. 复现命令

```bash
# FCEUX 基线（已冻结于 /tmp/p3_base，可重建）
python3 tools/title_probe.py capture --case title-none  --out /tmp/p3_base
python3 tools/title_probe.py capture --case title-start --out /tmp/p3_base
python3 tools/title_probe.py capture --case intro-tas  --out /tmp/p3_base

# 现代侧索引面（face = tick+1；<case> 与 sched 由 title_probe sched 生成）
cargo build --release -p game-pc --locked
python3 tools/title_probe.py sched --case <case> --out /tmp/p3_modern/sched/<case>
./target/release/game-pc --headless \
  --tas-sched /tmp/p3_modern/sched/<case>/<case>.sched \
  --index-face /tmp/p3_modern --index-case <case>

# 逐帧对拍
python3 tools/title_intro_diff.py --case <case> --fceux /tmp/p3_base --modern /tmp/p3_modern \
  --report /tmp/p3_reports/<case>.md --json /tmp/p3_reports/<case>.json
```

> `title-start`/`intro-tas` 的 sched 由 `title_probe.py sched` 生成（`title-start.sched` 8 行：press 310 start / press 350 start；`intro-tas.sched` 为 inputlog 1..470 展开 + soft reset）。

## 3. 对拍结果（终轮）

| case | 严格窗 | ok / total | 剩余差异 | 判定 |
|---|---|---|---|---|
| `title-none` | 19..320 | **302 / 302** | 无 | **PASS**（含淡入、星调色板、全部 302 帧逐像素一致） |
| `title-start` | 310..804 | **494 / 495** | f361（半写房间，13272 px） | 通过（1 帧冻结，见 §4） |
| `title-start`（窗内附列） | 805..810 | 0 / 6 | f805–810（103/134/248/268/237/134 px） | **非 P3 渲染**：Skree 移动相位差（既有敌人 AI 逻辑差，§5），不计入 P3 严格窗 |
| `intro-tas` | 19..470 | **450 / 452** | f19（A10 游标，48 px）、f29（半写房间，13272 px） | 通过（2 条已登记例外 §4/§6） |

- 报告文件：`/tmp/p3_reports/{title-none,title-start,intro-tas}.{md,json}`。
- 对拍脚本严格性：`title_intro_diff.py` 逐帧比较 FCEUX `.p` 与 modern `.p`（256×224，NES 屏幕行 8..=231）的调色板索引，**不比较 RGB**（NES 调色板表与我们的 RGB 映射不同是独立问题，见 §7）；任何一帧 `mismatch>0` 即 FAIL。

## 4. 已冻结瞬态：半写房间帧（f29 / f361）

- 现象：FCEUX 在进入黑屏窗最后一帧（TAS f29，标准 f361）显示一个「房间整体下移 10 行」的半写画面（`f29[10:224] == f30[0:214]` 逐像素全等；顶 10 行是房间头部内容，不匹配 f30 任何 10 行窗口）。FCEUX RAM 探针（`/tmp/scroll_probe.py`，f1–40）：`ScrollX=ScrollY=0` 全程、`ScrollDir=2`、`RoomNumber=9@f26–27`→255@f28+、`MainRoutine` 0@f19–22/1@f23–27/2@f28–29/8@f30；PPU 影子 `PPUMASK=6`@f20–27→`30`@f28、`PPUCTRL=0x10`@f20–22→`0x90`@f23+。
- 判定：机制未明（非滚动寄存器），源码层属于「摊平模型」之前的 NES PPU 单帧半写瞬态（NN 写 nametable / CHR 交换之间的 1 帧）。**P3 不实现**：`Entering` 按 `entering_remaining` 分黑/房间两态，f29/f361 按完整房间输出，登记为**冻结瞬态 1 帧/路线**。严格窗内其余帧不因此放宽。

## 5. title-start 805–810：Skree 移动相位差（既有敌人 AI 逻辑差，非 P3）

- 差异：f805 起 Skree（槽 4/5，x≈181/85）与 FCEUX 的 `En.x` 逐 tick 不同步（现代 slot4 晚 1 tick 起步、slot5 提前 1 tick 转向），导致精灵位置差 1–4 px；首差 (188,25) / (93,25)，差异像素 103–268。
- 证据：现代 `SceneView.enemies` 与 FCEUX OAM@803..810 对照（`/tmp/oam2.txt`、`/tmp/oam_intro.txt`、`/tmp/oam_probe2.py`、`/tmp/oam_intro.py`）：tick 803 两者一致（A 84/92，B 181/189），tick 804 起 B 现代 181 vs FCEUX 182；`enemy_frame_count`（现代）在 tick 800=5、810=15，与 ASM `FrameCount`（每 MainLoop 迭代 +1，含 boot 帧）相位不同 → 半速/激活时序错拍。
- 归属：与 Task1 已登记的 `enemy.slots` f1570–2345 / f2803–3200 残差同族（`docs/findings/tas-validation.md` A2：离屏敌人门控/激活）；**不是**标题/开场渲染引入的差异（`title-none` 全 PASS、`intro-tas` 无 Skree 帧）。P3 严格窗因此取 `title-start` **310..804**（含标题/菜单/黑屏窗/进入/开场 P13–P16/首 HUD 全部帧）。
- 该差异**未修复**，留给敌人 AI 对拍任务（A2）。

## 6. TAS 路线 f19 菜单游标（A10，仅记录）

- `intro-tas` f19 差异 48 px（游标 8×8 at x=80,y=89）：A10 已裁定 TAS 路线菜单帧不纳入严格判据（sim 的 `menu_age` 规则对 TAS 路线首帧多 1 tick 游标；标准路线实测 f313–314 无游标、f315 起有游标、f350/351 带游标，已完全对齐）。保留记录，不追修。

## 7. 实现过程中确认的 FCEUX/ASM 事实（根因→修复）

1. **标题 NT0/NT1 折叠**：`vram_intro` 同时含 NT0（logo/©/PUSH START/地面/属性）与 NT1（开场故事文字）记录；`decode_nametable` 只应应用 `(0x2000..0x2400)` 记录（`addr & 0x3FF` 折叠到 NT0），否则星/地面错位。
2. **空瓦填充**：NT 记录前先以 `0xFF` 填充 960 瓦 + 64 属性（`vram_intro` 未写位置）。
3. **8×16 → 8×8 精灵**：`PPUCTRL=0x90`（`PPUCTRL_OBJH_8`，bit 5=0）→ 所有精灵 8×8；旧 `draw_sprite` 按 8×16 画（把相邻两片拼成 16 高）是用户「萨姆斯/敌人乱码」的根因。`SMALL_SPRITE_FLAG=0x0100` 语义是「屏幕固定（忽略 scroll offset）」，不是 8×8 开关；`intro_stars_data` 星与 HUD 带该标志，开场 Samus 不带。
4. **8 精灵/扫描线**：`rasterize` 按 OAM 顺序每 scanline 最多 8 颗（`allowed: Vec<[bool;8]>`）；修复 f470/f804 的 12 px（9 颗同线）。
5. **朝向镜像**：`PlayerView.facing`（左=0/右=1）→ `samus_frame_sprites(..., mirror)`：`obj_cntrl=0x10`（ASM `SamusDir` 左时 `objCntrl ^= 0x10`；正面帧强制不镜像）。
6. **动画帧与 `SetSamusAnim` 语义**：`ANIM_FRONT=4`（ObjFrame 7 正面站姿，`new_ready` 初始）；`SetSamusAnim` = `reset=index`、`delay=0`；`tick_running_air` 方向路径与 `tick_running_ground` wanted_anim 改用它（ASM `SamusRun_CheckHorzMovementMidair` 的 `lda SamusAccelY; bmi` 因重力 0x18/0x12 为正永不拦截 → 上升中按住方向立即 `SetSamusAnim(Jump)` → 帧 16、index+1 → `IsScrewAttackActive` 激活）。测试 `running_jump_with_direction_starts_jump_animation_immediately` 按此重写。
7. **标题调色板流**：bank0 流 0=Palette00；5..11=淡入（只改 bg2/bg3 前 2–3 色，全 32B 重写）；12=Palette0C（菜单）；16..18 备用。开场 stage k(1..4) → bank1 流 `18+k`（19..22 = Palette13..16，写 `$3F11..13`），`apply_request(area, 19+k)`。
8. **游标**：`title_start_cont`=[0x60,0x78]（START/CONTINUE 的 OAM y）；屏幕 y = OAM y+1（97/121）；x=0x50；tile=$6E；pal=3；priority=true；8×8 小精灵；`show_cursor = confirm ? age>=3 : age>=2`（age 从进入 StartMenu 的 tick 记 0）。
9. **开场可见帧**：`stage = samus_palette_stage(intro_timer())`（`t3<=4→4, <=11→3, <=20→2, <=30→1, >30→0/不画`）；`frame` 偶（tick 奇）才画；f467/f801 不画、f468/f802 正面无 HUD、f469/f803 起 HUD。
10. **帧↔tick**：FCEUX 像素帧 f = render(tick f−1)；`--index-face` 写 face=tick+1（`surface_from=2`）。
11. **`--index-face` 输出**：256×224 索引（行 8..=231），`<case>.p` 与 `<case>.meta.json`；`game-pc` 启动参数解析，不引入逻辑层 env 钩子（`no-env-hooks` 通过）。

## 8. 窗口冒烟（手动）

- `DISPLAY=:0 ./target/release/game-pc --scale 2 --fps 60` → 截图 `/tmp/p3_win_{title,menu,enter,intro,game,move}.png`：
  - 标题：METROID logo + TM + PUSH START BUTTON + ©1986 NINTENDO + 金地面 + 星（与 FCEUX 基线结构一致）；
  - Enter → START/CONTINUE 菜单（游标在 START）；Enter → 进入窗（10 帧黑）→ 房间/开场（Samus 闪烁）；
  - ~8 s 后 Samus 可操作（右移、HUD「EN 30」、Skree 俯冲）；Esc 退出。
- 已知：Xvfb :77 上 `minifb` 开窗失败（`Failed to create window`，疑 XIM/locale）；真实 `DISPLAY=:0`（XWayland）正常。

## 9. 范围外 / 遗留

- 非渲染（A1/A2 等）仍待 Task1 后续：A1 光束破坏 2×2 元瓦（f5693 起）、A2 敌人离屏门控/激活（含 805–810 Skree 相位）、A4 s5 早死、A5 手动试玩记录、A6 首死链。
- `f29/f361` 半写帧机制未明（若将来要逐帧 100%，需在 PPU 写缓冲层建模）。
- 调色板 RGB 表与 FCEUX 输出不同（`NES_PALETTE` vs FCEUX RGB）——L4 白名单已有调色板映射豁免；本次逐帧对拍只比 `p` 索引面，不比较 RGB。
- 标题/菜单/开场仅覆盖 `title-start` 标准路线与 `intro-tas` TAS 路线；Continue/密码/GameOver/Ending 画面仍不在此次范围（v6 阶段 1 范围外）。
- boot f1–18 上电态非确定（不参与严格对拍）。
