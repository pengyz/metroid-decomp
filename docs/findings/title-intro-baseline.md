# 标题屏 / 开场（SamusIntro）渲染基线（P3-0 冻结）

- 日期：2026-12-25
- 目的：为 P3 标题屏 + 开场渲染（`docs/superpowers/plans/2026-12-25-title-intro-rendering.md`）冻结 FCEUX 2.2.3 逐帧基线：寄存器时间线、调色板索引面 `p`、标题淡入/星表、菜单/黑屏窗、开场 Samus 可见帧。
- 证据级别：**A**（FCEUX 2.2.3 实采 + 探针逐帧采样；坐标/帧号口径在 §1 说明）。
- 复现：`python3 tools/title_probe.py capture --case <title-none|title-start|intro-tas> --out <dir>`（三场景约 6.7s / 14.8s / 9.2s；输出 `<case>.p`、`<case>.regs.txt`、`<case>.meta.json`）；逐帧对拍 `python3 tools/title_intro_diff.py --case <case> --fceux <dir> --modern <dir>`。
- 关键结论（与方案 v2.1 的差异，**以本文件的实测为准**）：
  1. 标题星调色板可见表整体比方案 v2.1 的 `MF6` 表**晚 1 帧**（本探针 `surface_sha256` 实测：35–50 @2、51–66 @3、…、99 @6、115 @7、…、211 @5、227–242 @6、…、307+ @3；`f100,116,…,212` 的淡入流把星调色板写回 base，**f212 星复位同样产生可见变化**）。
  2. 开场 Samus **只在偶数帧可见**（`SamusIntro` 以 `FrameCount` 奇偶决定是否绘制；FCEUX 像素帧 f 对应 tick f−1 的输出）：TAS 路线首 Samus **f168**、P14 **f268**、P15 **f358**、P16 **f428**；**f467 不画**；f468 正面 Samus 无 HUD；**f469 首 HUD**。标准路线：首 **f502**、P14 **f602**、P15 **f692**、P16 **f762**；**f801 不画**；f802 正面 Samus 无 HUD；**f803 首 HUD**。
  3. **帧↔tick 映射**：FCEUX 像素帧 f = tick f−1 的渲染输出（NMI 在帧起始 flush 上一主循环迭代的 OAM/VRAM/调色板缓冲）。证据：`st=21` 写入拍 f167 → 首 Samus 像素 f168；首 GameEngine tick f468 → HUD 首现 f469；`pending` 写入拍 f18/f99/f115/… → 标题/淡入首现 f19/f100/f116/…。
  4. 因此 modern 侧 `--index-face` 落盘帧号、`tick%2` 的 Samus 绘制判据与严格窗的起止均须按「像素帧 = tick+1」校准（P3-3/P3-4 落实；本文件只冻结 FCEUX 侧事实，不在 app 层硬编码偏移）。

## 1. 采集口径

- 三场景：
  - `title-none`（`tools/scenarios/title-none.txt`）：无输入；**539 帧**（2026-12-25 P3-5 由 320 扩采至 539，覆盖 f321..539 星循环；f540 起为 METROID 闪烁特效，范围外；场景无 `snapshot`，模拟器直接开机无 soft reset）。
  - `title-start`（`tools/scenarios/title-start.txt`）：标准（非 TAS）开新游戏路线：`press 310 start`、`press 350 start`；810 帧；无 soft reset。
  - `intro-tas`：TAS 输入切片 `movies/lordtom-metroid-100p.inputlog` 帧 1..470（含 f1 `cmd=01` soft reset；f9/f18 START）；470 帧。
- 坐标：`emu.getscreenpixel(x, y, true)` 的 y 为 240 行 NES 屏幕坐标，**可见 224 行 = y 8..231**（与 256×224 PNG 的 shift=8 对齐；实测与 `title_none_f00040_f040.png` 逐行统计一致）。`p` 为 NES 调色板索引 0..63（黑 = 0x0F）。
- 探针寄存器（`<case>.regs.txt`，12 列）：`tr`=$1F TitleRoutine、`tm`=$1E MainRoutine、`gm`=$1D GameMode、`t3`=$2C Timer3、`td`=$29 TimerDelay、`pdi`=$C1（PaletteDataIndex，写成 `pending+1`）、`pdp`=$1C（PaletteDataPending，0=无）、`iso`=$C3（IntroStarOffset）、`st`=$300（Samus.status）、`x`=$30E、`y`=$30D。
- 确定性：`title-none`/`title-start` 走模拟器直接开机（非 soft reset），f1–18 的 PPU 上电/清屏态与 TAS 路线不同；**f1–18 不参与严格对拍**。该段本身**确定性**（两次独立采集逐字节相同：f1–7 全 `0x00`、f8 混合、f9–18 全 `0x3F`；属上电伪影而非游戏输出；modern 在该段输出黑 `0x0F`，已在 `TitleView.visible=false` 分支覆盖，但不纳入严格比较）。本文件 FCEUX 帧号 = 探针采样帧号（`surface_from = 19` 起，除 `title-start` 从 310 起）。

## 2. 寄存器时间线

### 2.1 无输入标题（`title-none`）

| 量 | 取值 |
|---|---|
| `tr` | 255 f1–7；0 f8–14；1 f15–17；2 f18–19；3 f20–226；4 f227+ |
| `tm` | 0 from f8；`gm`=1 from f7 |
| `pdp` | f18=1（Palette00，f19 生效）；f99=6；f115=7；f131=8；f147=9；f163=10；f179=11；f195=12；f211=12 |
| `pdi` | f20=4；f99=5；f115=6；f131=7；f147=8；f163=9；f179=10；f195=11；f211=12 |
| `t3` | 8 @f20–27；7 @f28–37；6 @f38–47；5 @f48–57；4 @f58–67；3 @f68–77；2 @f78–87；1 @f88–97；0 @f98+（`t3 = 8 − floor((f−18)/10)`） |
| `t3`（TitleReady） | 32 @f227；31 @f228–237；每 10 帧减 1（`t3 = 32 − floor((f−227+1?)/10)` 仅作记录） |
| `iso` | 0 @f1–15；1 @f16；2 @f17；3 @f35；4 @f51；5 @f67；6 @f83；7 @f99；8 @f115；9 @f131；10 @f147；11 @f163；12 @f179；13 @f195；14 @f211；15 @f227；16 @f243；17 @f259；18 @f275；19 @f291；20 @f307 |

### 2.2 标准路线（`title-start`，press 310 / 350）

| 量 | 取值 |
|---|---|
| `tr` | 27 @f310–311（黑）；22 @f312–（菜单） |
| `pdp` | 13 @f312（Palette0C，f313 生效）；1 @f356、f360（Palette00） |
| `gm` | 0 @f351 |
| `tm` | 1 @f355；2 @f360；8 @f362 |
| `t3`/`td` | f362 t3=44 td=8 st=20 x=128 y=176；每 10 帧减 1（`t3 = 44 − floor((f−362+1?)/10)` 见 §2.4 式）；td 起始 8 |
| `st`/`pdp` | f501 t3=30 st=21 pdp=20；f601 st=22 pdp=21；f691 st=23 pdp=22；f761 st=24 pdp=23；f801 t3=0 tm=3 st=255 pdp=2；f802 tm=3 st=255 |
| `tr`→`tm` | f352–361 为进入窗（`gm=0`，`player=None`）：f352–360 黑屏（9 帧）、f361 半写房间；f362 起房间背景（tick 362 就绪；见 §4 更正） |

### 2.3 TAS 路线（`intro-tas`）

| 量 | 取值 |
|---|---|
| `tr` | 255 @f1–3；0 @f4–13；27 @f14–15（黑）；22 @f16–18（菜单） |
| `gm` | 0 from f19（f19–29 进入黑屏窗） |
| `tm` | 1 @f23；2 @f28；8 @f30 |
| `t3`/`td` | f30 t3=44 td=6 st=20 x=128 y=176 |
| `st`/`pdp` | f167 t3=30 st=21 pdp=20；f267 st=22 pdp=21；f357 st=23 pdp=22；f427 st=24 pdp=23；f467 t3=0 tm=3 st=255 pdp=2；f468 tm=3 st=1 x=128；f469 x=127 |

> A10（已知偏离，只记录不修）：sim `TitleFlow` 在 TAS 路线 START 生效比 FCEUX 早 5 tick（sim tr=27@f9–10、22@f11；FCEUX 27@f14–15、22@f16–18），进入 Game 的 tick（f19）一致。TAS 标题/菜单排除在严格判据外。

### 2.4 开场计时（两路线统一）

- `elapsed` 0-based（ready 拍 = 0）：`elapsed = total − 1 − remaining`（或独立计数器）。
- `delay = (ready_tick + 6) % 10`（TAS ready=30 → 6；标准 ready=362 → 8）。
- `t3 = 44 − min(44, floor((elapsed + 9 − delay) / 10))`。
  - TAS（total=438，delay=6）：`(elapsed+3)/10`；elapsed 137 → 30；237 → 20；327 → 11；397 → 4；437 → 0。
  - 标准（total=440，delay=8）：`(elapsed+1)/10`；elapsed 139 → 30；239 → 20；329 → 11；399 → 4；439 → 0。
- `st`/`pdp` 变化拍与 `t3` 表一致；stage 由 `t3` 推导：`t3≥31` 不画；`t3≤4` P16；`≤11` P15；`≤20` P14；否则 P13。

## 3. 标题屏像素面（`title-none`，p 索引面）

### 3.1 变化帧

相邻帧 `surface_sha256` 不同的帧（19..539；P3-5 扩采后全窗）：

```
35, 51, 67, 83, 99, 100, 115, 116, 131, 132, 147, 148, 163, 164, 179, 180,
195, 196, 211, 212, 227, 243, 259, 275, 291, 307,
323, 339, 355, 371, 387, 403, 419, 435, 451, 467, 483, 499, 515, 531
```

（规律：f227 之后每 +16 帧切换一次星调色板条目 `(t-227)/16+6 mod 8`；f323 起继续该周期直到 f531。f540 起为 METROID 闪烁特效，不在严格窗内。）

- 标题首可见帧 = **f19**（f19 = f20 = f34 同哈希）。
- 淡入可见变化（大面积蓝→青，Palette00→流 5..11）：**f100, 116, 132, 148, 164, 180, 196**（7 次；f212 淡入值不变，但 f212 有星复位，见 §3.2）。
- `title-start` 路线在 f309 仍为标题终态；`press 310` 后 f311 黑（标题 → 黑 1 帧过渡）。

### 3.2 星调色板可见表（实测）

星条目（`IntroStarPalette@k`）在标题上的可见区间（`base` = Palette00 自带的精灵 pal2/pal3）：

| 帧区间 | 条目 | 帧区间 | 条目 |
|---|---|---|---|
| 19–34 | base | 148–162 | base |
| 35–50 | @2 | 163 | @2 |
| 51–66 | @3 | 164–178 | base |
| 67–82 | @4 | 179 | @3 |
| 83–98 | @5 | 180–194 | base |
| 99 | @6（1 帧） | 195 | @4 |
| 100–114 | base | 196–210 | base |
| 115 | @7（1 帧） | 211 | @5（1 帧） |
| 116–130 | base | 212–226 | base |
| 131 | @0（1 帧） | 227–242 | @6 |
| 132–146 | base | 243–258 | @7 |
| 147 | @1（1 帧） | 259–274 | @0 |
| | | 275–290 | @1 |
| | | 291–306 | @2 |
| | | 307–320 | @3 |

- 机制与实测一致：`StarPaletteSwitch` 每 16 tick 触发（`iso` 递增帧 16,17,35,51,67,…,307），但**每次调色板流写入（f100,116,…,212，含 f212 的流 11 重复写入）把 `$3F19..1F` 写回 base**（`0f 17 31 37 0f 32 22 12`）；故 f19–34 base、f100–114 base、f116–130 base… 等区间为 base，仅在条目窗口内叠加 `@k`。
- `iso` 与可见条目：`iso`=3..20 时可见条目 = `(iso−1) & 7`（在条目窗口内）；`iso≤2`（f16–34）恒 base。
- **与方案 v2.1 `MF6` 表的差异**：MF6 表（f34–49 @2、f50–65 @3、…、f98 @6、f114 @7、…）整体早 1 帧；以本文件实测为准（P3-4 对拍以本表为准）。

### 3.3 关键帧 `p` 面哈希（`surface_sha256`，每帧 64 hex；下表前缀）

- 整文件：`title-none.p` sha256（19..320 旧窗）= `62014f8cd6b5732f04869e45e742d7bf12dca6aaf0e022ede5674b04bfdc9854`；`regs.txt` sha256 = `1553a75877d4390198c612c1db5c75146a8657702c11fd4607fefc864b5d3786`。
  - > 【2026-12-25 更新】`title-none` 扩采至 539 帧（19..539 共 521 帧索引面）：旧窗 19..320 各帧哈希不变；**f321..539 星循环按本表外推全部正确**（`title-intro-rendering.md` §3 对拍 PASS 521/521）。**f540 起**为 METROID 闪烁特效（regs：`tr=5`@f538、`t3=8`、`pdi=1`@f539；f540 首闪帧），不在 P3 范围。
- 帧→哈希前缀：
  - `19/20/34 = cab3ba639119d491`；`35/50 = 32c6333883575312`；`51/66 = 787b50ad45c0bd60`；`67/82 = a96c2120d2fb46b7`；`83/98 = 0667b49ce8479cb1`；`99 = dc5fbcea36bcd020`；`100/114 = 835b4559aaba29b2`；`115 = 03b8e1dadf3b5366`；`116/130 = 575b9918c699bdec`；`131 = c664e067438eefa3`；`132/146 = 35e2402a7ba9801b`；`147 = e825d7ecbc5246ec`；`148/162 = 06b62cfbbea902d0`；`163 = 082d397ae229df79`；`164/178 = 63961cbdb0e3e4e4`；`179 = cb5bd1d27b2467cf`；`180/194 = 3db98635c32a178d`；`195 = 43100a2c78ab7fd6`；`196/210 = 5eea5c466ea424a5`；`211 = 9ae9354354b01c9a`；`212/226 = 5eea5c466ea424a5`；`227/242 = c827ed2c4e75a9c6`；`243/258 = 404e92df644ece01`；`259/274 = 042d4b53ed85e32b`；`275/290 = e4555eef5e37c800`；`291/306 = 65530d5aab21d41c`；`307/320 = f2a5b21424f6b8a7`。

## 4. 菜单与进入黑屏窗

- `title-start`（标准路线）：
  - f310（标题终态 `f2a5b21424f6b8a7`）；f311–312 黑（`fccf5516e813f5a3`；`tr=27` at 310–311）；**f313–314 菜单文本无游标**（`cdc02e7034070b19`；f313 起 Palette0C）；**f315–351 菜单+游标**（`3afb0aeebb28feb2`；确认帧 f350、f351 仍带游标）；**f352–360 黑（9 帧）**（`fccf5516e813f5a3`）；**f361 半写房间**（`cdfcf51bd68e596d`）；**f362–501 房间背景无 Samus**（`15c7c18f37089db8`）；f502 起 P13 Samus（偶数帧；奇数帧仍 `15c7c18f…`）。
  - 菜单 `age`（进入 StartMenu 的 tick 312 记 0，face=tick+1）：f313 age=0 无游标；f314 age=1 无游标；**f315 age=2 起带游标**；f350 age=37 确认（`confirm` 后游标仍显示，f351 age=38 带游标）。规则：`show_cursor = confirm ? age>=3 : age>=2`。
  - > 【2026-12-25 更正】原文把 f313–349 写作无游标、f314–350 带游标、f351–361 黑：实测（`/tmp/p3_base/title-start.p` 逐帧哈希与 p 面直方图）为 **f313–314 无游标、f315–351 带游标、f352–360 黑（9 帧）、f361 半写房间、f362 起完整房间**；f351 是菜单+游标最后一帧。依据：f313=f314 同哈希 `cdc02e70…`；f315=f350=f351 同哈希 `3afb0aee…`（直方图新增 0x15/0x21 各 24px = 游标）；f352–360 同哈希 `fccf55…`（纯黑）。
- `title-none`（无 press）：无菜单；f320 仍标题（`f2a5b21424f6b8a7`）。
- TAS 路线：f16–17 菜单（START/CONTINUE）；f18 确认（无游标）；f19 菜单文本（`cdc02e7034070b19`，无游标）；f20 起黑（`fccf5516e813f5a3`）；f20–28 黑（9 帧）；f29 半写房间（`cdfcf51bd68e596d`）；f30 完整房间（`15c7c18f37089db8`）。**TAS 标题/菜单不设严格判据（A10）**，仅记录；f19 在 FCEUX 无游标而 sim 因 A10 提前进入菜单而带游标（P3-4 记为 1 帧例外）。
- 进入窗（`gm=0` 且 `player=None`；像素帧 = tick+1）：标准 tick 351..361 → f352–362；其中 f352–360 黑（`remaining>1`）、f361 半写（`remaining==1`）、f362 完整房间（`remaining==0`）；TAS tick 19..29 → f20–30：f20–28 黑、f29 半写、f30 完整房间。黑 = 调色板全 0x0F 索引（`fccf5516e813f5a3`）；半写帧 = 房间整体下移 10 行（`f29[10:224]==f30[0:214]`，机制未明，P3 近似为完整房间并登记为冻结瞬态 1 帧/路线）。
  - > 【2026-12-25 更正】原文「标准 f351–361（11 帧）/ TAS f20–29（10 帧）为进入黑屏窗」不准确：f351 是菜单最后一帧；黑屏仅 9 帧（f352–360 / f20–28），f361 / f29 为半写房间帧，f362 / f30 为完整房间背景。
- 菜单画面哈希：`cdc02e7034070b19`（无游标）、`3afb0aeebb28feb2`（带游标，标准）、`fccf5516e813f5a3`（黑）；`title-start` 整文件 `b6d4efb00742e3413c60a3e5ce0535c353436d96cbe1caea2499f90cbc0c445a`、regs `a1d10ee48202ffc0b3f184d7a0fd292956ecc72dc4cc99175b41aa12bed58524`。

## 5. 开场（SamusIntro）像素面

- 起始房间背景（`15c7c18f37089db8`）：TAS f30–166（其余帧全同）；标准 f362–500。
- Samus 正面精灵 bbox：x 120..135，y 152..183（240 行坐标；FCEUX 可见行 144..175）。**仅偶数帧可见**（f 偶 = tick f−1 为奇 `FrameCount` 且 `t3<31`）：
  - TAS：f168–266 = P13（`13a7bc7fafe147c1`）；f268–356 = P14（`efe91bab59a4d698`）；f358–426 = P15（`44af4a441a5b0026`）；f428–466 = P16（`57f0beca4addb364`）；**f467 无 Samus**（`15c7c18f37089db8`，tick 466 偶不画）；f468 = 正面 Samus **无 HUD**（`57f0beca4addb364`，tick 467 奇、完成拍仍 SamusIntro）；**f469 首 HUD**（`4522aab563b82cbf`）。
  - 标准：f502–600 = P13；f602–690 = P14；f692–760 = P15；f762–800 = P16；**f801 无 Samus**；f802 正面 Samus 无 HUD（`57f0beca4addb364`）；**f803 首 HUD**（`682fc9bc2d549e79`）。
  - 奇数帧（f169、f269、…、f467）无 Samus；f168/268/… 间杂偶数帧的 bbox 与颜色已核。
- 调色板：P13 `(04,09,07)`、P14 `(05,09,17)`、P15 `(06,0A,26)`、P16 `(16,19,27)`（仅写 `$3F11..13`，Brinstar 流 19..22）；P13 生效首像素帧 = f168（TAS）/ f502（标准）；P16 生效首像素帧 = f428 / f762。
- `intro-tas` 整文件 `e51dc44acedaa5f36fa69b82055360791c835bd9d02dfcb7311522964e9cfb86`、regs `4f1363e294062bd1be517f880baa5c5a92f13dde0cd1c8a84b88bd77db4af693`。
- 标准路线 f802–f810 的 `st` 实测为 255（TAS f468 `st=1`）；像素面无差异影响（f802 为正面 Samus 帧），仅记录为待核项（可能为 `UpdateSamus` 首帧顺序/输入差异；不属 P3 渲染）。
- 开场阶段 HUD/敌/门/电梯均不出现；f469/f803 起为完整 gameplay 画面。

## 6. 帧↔tick 映射（重要，供 P3-3/P3-4 校准）

- 观测：FCEUX 像素帧 f = **tick f−1** 的渲染输出（NMI 在帧起始 flush 上一迭代的 OAM/VRAM/调色板缓冲）。
  - 证据 A（标题）：`pending=1` 写入拍 f18 → 标题首现 f19；`pending` 写入拍 f99/f115/… → 淡入首现 f100/f116/…。
  - 证据 B（开场）：`st=21`（P13）写入拍 f167 → 首 Samus 像素 f168；首 GameEngine tick f468 → HUD 首现 f469；f467（tick 466 偶）不画 Samus、f468（tick 467 奇）画正面 Samus。
  - 证据 C（标准）：`st=21` 写入拍 f501 → 首 Samus f502；首 GameEngine tick f802 → HUD f803。
- 推论：modern `--index-face` 若在 tick t 渲染后落盘为 t，则与 FCEUX 帧相差 1（现代帧 t ↔ FCEUX 帧 t+1）；严格窗与帧清单按 FCEUX 帧号冻结，modern 侧在 P3-3/P3-4 对齐（可把落盘帧号记作 tick+1，或在 diff 工具加 `--offset`）。
- 本文件所有「首可见/首 HUD」帧号均为 FCEUX 像素帧号（= tick+1）。

## 7. 参考

- 产物：`/tmp/p3_base/{title-none,title-start,intro-tas}.{p,regs.txt,meta.json}`（`surface_sha256` 每帧哈希、整文件 sha、命令）。
- 探针/工具：`tools/title_probe.py`、`tools/title_intro_diff.py`、`tools/scenarios/title-none.txt`、`tools/scenarios/title-start.txt`。
- 相关图像参考（P3 前侦察，非本探针产物）：`/tmp/fceux_titlenone/`、`/tmp/fceux_title/`、`/tmp/fceux_boot/`、`/tmp/fceux_play2/`、`/tmp/fceux_intro/`、`/tmp/fceux_blink/`。
- 方案与复核：`docs/superpowers/plans/2026-12-25-title-intro-rendering.md`、`/tmp/p3-audit-r2.md`（MF6 星表需按本文 §3.2 修正）。
- 仓库侧事实：`crates/game-rules-nes/src/flow.rs`（TitleFlow/TitlePhase）、`crates/game-rules-nes/src/sim.rs`（`INTRO_LOCK_BASE_TICKS` 等）、`crates/game-render-nes/src/{scene.rs,present.rs,vram.rs}`、`crates/game-app/src/{view.rs,session.rs}`、`crates/game-pc/src/main.rs`。
