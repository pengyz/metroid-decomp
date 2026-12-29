# L4 gen4 参考下的 151 个 diff 格四分类

> 任务 `#454`（`tsk_01M9BF1J7XNTES8R18Q6C6`）。写面：本文件 + `analysis/verify/455/`；
> `crates/`、`shots_fceux/`、`shots_rust/` 零改动（只读）。生成日期 2026-12-09，HEAD `12215044`。

## 0. 结论：151 = 14 R1 + 133 R2 + 3 R3 + 1 R4

| 类 | 含义 | 格数 | judge diff px | 占 diff 像素 |
|---|---|---:|---:|---:|
| R1 | R1 代际（参考 LUT / 采集代差） | 14 | 43,864 | 3.64% |
| R2 | R2 相位（同一逻辑早/晚帧） | 133 | 1,147,913 | 95.14% |
| R3 | R3 真逻辑（渲染/数据错） | 3 | 409 | 0.03% |
| R4 | R4 未定（缺证据） | 1 | 14,362 | 1.19% |
| 合计 |  | **151** | **1,206,548** | 100% |

**「像素一致轴还剩多少工作量」**：按格看剩 **4 格**——R3 3 格（全是密码输入/出生状态，同一根因族）+ R4 1 格（morphball f1760）；
按像素看剩 **14,771 px / 1,206,548 px = 1.22%**。
R3 只有 409 px（0.03%）但视觉上是多一个字符/精灵位置，不能因为像素少就忽略。

## 1. 读数与口径

### 1.1 两个 L4 读数已一致

| 来源 | 读数 | 说明 |
|---|---|---|
| `python3 gates/cli.py l4`（#455 落地后，HEAD `12215044`） | **PASS**：172 格，`match 21 / diff 151 / blocked 0`，判定腿=FCEUX-wine/gen4 | 与 `l4_fceux_judge` 同口径；本卡取证期间门禁已由 #455 从 Mesen 切到 FCEUX |
| `tools/l4_fceux_judge.py --ref-dir shots_fceux/gen4` | **21 match / 151 diff / 0 blocked**（172 格） | 独立重判，用于逐格证据；与门禁数字一致 |

#455 已把门禁判定腿切到 FCEUX-wine/gen4（`docs/findings/l4-gate-leg-switch.md`），旧 Mesen ratchet 基线未改、本代际不比 ratchet；本卡不改门禁、不调 ratchet、不加白名单。

### 1.2 输入

- gen4 参考：`shots_fceux/gen4/matrix.json`，172 格、FCEUX-wine 2.2.3，`oracle sha 6d5129bb…013d`。
- 当前重判：`analysis/verify/455/matrix-current.json`，sha256 `d53468bd13d4dce4816b4bd421b3573d35c9908657222655e52d4f309f12e6ab`；`21/151/0`。
- Rust 截图：当前 `shots_rust/`（mtime 02:39，晚于 gen4 matrix 02:08；重判后状态数仍 21/151/0，故不影响格集，只影响逐格 px）。
- 与 #452 对照：gen1 `22/150/0` → gen4 `21/151/0`，唯一翻转 `case-password-justin f1197 last-dark`（match→diff）。
- 150 个旧 diff 格与 #430 的 150 格键集 **100% 重合**，没有第二处键集漂移；151 = 旧 150 + 1。
- gen1↔gen4 同名参考 sha：**72 格变化 / 79 格不变**（`cells.csv` 的 `ref_changed`）。

## 2. 分类规则（只用四类）

| 类 | 判定 | 本卡证据 |
|---|---|---|
| R1 | 参考/采集代差：同场景、差异像素由调色板 LUT 色对或参考重采造成 | 逐格色对 + `ref_changed` + gen4 参考 sha |
| R2 | 同一逻辑的帧相位差：参考某帧在 Rust 邻近帧出现 | #430 已验收相位证据 + 本卡 f−1/f+1 实测 |
| R3 | 参考跨代稳定、邻近帧也不等，且能落 ROM 写点 + Rust 落点 | 见 §5 逐格 |
| R4 | 上述证据不足，写明缺哪条 | 见 §6 |

```sh
cd /home/peng/workspace/metroid-decomp
# 1) 用当前 shots_rust 重判 gen4（不覆盖历史 matrix）
python3 tools/l4_fceux_judge.py --ref-dir shots_fceux/gen4 --out analysis/verify/455/matrix-current.json
# 2) 逐格表 + f-1/f+1 采集
python3 analysis/verify/455/build_cells.py
python3 analysis/verify/455/capture_neighbors.py
python3 analysis/verify/455/adjacent_check.py
# 3) 四分类与汇总
python3 analysis/verify/455/classify.py
```

## 3. R1 代际 14 格

12 格是 #430 已验收的调色板代差（参考 FCEUX builtin LUT vs Rust canonical 64 色），本卡复核 gen4 后仍成立；
另 2 格是 #452 gen4 重采改变了参考的电梯 f1300：旧 #430 判 logic，但 gen4 参考与 Rust 现在**同房、HUD 都 EN:22**，230px 全部是调色板色对 ⇒ 按本卡口径改判 R1（推翻旧结论，旧文档保留）。

| case | frame | tag | diff px | gen4 ref sha | gen1 ref sha | 判据 |
|---|---:|---|---:|---|---|---|
| case-elev-norf-room-load | 1300 | `fading` | 230 | `0bd5b3cb50155f60` | `8e98e1fbda27c53e` | gen4 重采参考变了；同房/HUD EN:22，230px 调色板 |
| case-elev-norfair-transition | 1300 | `fading` | 230 | `0bd5b3cb50155f60` | `8e98e1fbda27c53e` | gen4 重采参考变了；同房/HUD EN:22，230px 调色板 |
| case-leftwalk-probe | 1090 | `left-180` | 4746 | `c8950fa7a14e5ae5` | `c8950fa7a14e5ae5` | 纯调色板 LUT 色对 |
| case-leftwalk-probe2 | 1090 | `l180` | 4746 | `c8950fa7a14e5ae5` | `c8950fa7a14e5ae5` | 纯调色板 LUT 色对 |
| case-leftwalk-probe2 | 1290 | `l380` | 4748 | `e71e9963510e0d86` | `e71e9963510e0d86` | 纯调色板 LUT 色对 |
| case-leftwalk-probe2 | 1490 | `l580` | 4746 | `c34175b998eace67` | `c34175b998eace67` | 纯调色板 LUT 色对 |
| case-mechanism-door-negative | 470 | `approach` | 26 | `60616ba5de71651b` | `60616ba5de71651b` | 纯调色板 LUT 色对 |
| case-mechanism-door-negative | 481 | `door-trigger` | 26 | `60616ba5de71651b` | `60616ba5de71651b` | 纯调色板 LUT 色对 |
| case-mechanism-door-negative | 600 | `end` | 10054 | `eef69ca1f4710a91` | `eef69ca1f4710a91` | 纯调色板 LUT 色对 |
| case-password-justin | 530 | `pwd-screen` | 36 | `c3b2ceae4e2ba248` | `c3b2ceae4e2ba248` | 纯调色板 LUT 色对 |
| case-password-justin | 850 | `mid-2` | 36 | `a70bb9b7841ee679` | `a70bb9b7841ee679` | 纯调色板 LUT 色对 |
| case-walkfcprobe | 1090 | `l180` | 4746 | `c8950fa7a14e5ae5` | `c8950fa7a14e5ae5` | 纯调色板 LUT 色对 |
| case-walkfcprobe | 1290 | `l380` | 4748 | `e71e9963510e0d86` | `e71e9963510e0d86` | 纯调色板 LUT 色对 |
| case-walkfcprobe | 1490 | `l580` | 4746 | `c34175b998eace67` | `c34175b998eace67` | 纯调色板 LUT 色对 |

R1 不是「参考错了」：它是两套调色板/参考重采的确定性差异；不修 Rust 逻辑也会剩这些像素。

## 4. R2 相位 133 格

主体沿用 #430 已验收的逐格相位证据（每行 `evidence` 字段在 `cells-classified.csv`）；
本卡新增 `case-password-justin f1197 last-dark`：参考全黑，Rust 是下一帧的房间；实测 **Rust f1196 对 gen4 f1197 = 0 px**（Rust 晚 1 帧），故 R2。
同段 `f1191 dark-window` 也实测 **Rust f1192 对 gen4 f1191 = 0 px**，进一步证明该暗窗是相位而非缺渲染。

| case | 格数 | 帧/tag（diff px） |
|---|---:|---|
| case-001-game-start-samus-interaction | 12 | `after-right`@960(12613), `after-left`@1060(15332), `jump-shoot`@1125(12948), `after-jump`@1130(12951), `landing-early`@1135(12941), `landing-settled`@1145(12965), `bullet-midflight`@1220(13029), `bullet-mid-2`@1225(13000), `after-shoot`@1230(13005), `bullet-late`@1235(13024), `combo-action`@1360(17466), `end`@1610(17636) |
| case-002-door-blue-interaction | 7 | `at-door`@1080(7513), `bullet-out`@1110(2495), `door-open`@1160(2667), `door-enter`@1250(2243), `scrolling`@1310(2243), `neighbor-room`@1460(2266), `end`@1610(2266) |
| case-collide-probe | 6 | `r100`@1010(9984), `l60`@1090(11442), `l140`@1170(3631), `l240`@1270(3567), `l330`@1360(3573), `end`@1370(3631) |
| case-crawlprobe | 5 | `after-right`@960(12613), `after-left`@1060(15332), `after-jump`@1130(12912), `after-shoot`@1230(13005), `end`@1370(17351) |
| case-elev-norf-room-load | 10 | `intro-end`@800(4263), `armed`@960(4315), `idle-check`@1040(4165), `activate`@1120(3888), `moving`@1200(3891), `transition`@1420(754), `settle`@1560(518), `end`@1600(518), `load`@1620(518), `done`@1700(518) |
| case-elev-norfair-transition | 8 | `intro-end`@800(4263), `armed`@960(4315), `idle-check`@1040(4165), `activate`@1120(3888), `moving`@1200(3891), `transition`@1420(754), `settle`@1560(518), `end`@1600(518) |
| case-jumpledge-probe | 7 | `walk-mid`@1010(9984), `pre-jump`@1150(7479), `takeoff`@1165(7545), `rise`@1190(7629), `peak`@1215(7042), `land`@1240(7502), `land-settled`@1260(2454) |
| case-killenemy-probe | 6 | `at-enemy`@1020(9899), `hit-1`@1050(3076), `hit-2`@1080(3052), `dying`@1110(3052), `dead`@1160(2982), `after`@1260(3013) |
| case-leftwalk-probe | 4 | `left-80`@990(15863), `left-280`@1190(4748), `left-350`@1260(4746), `end`@1270(4746) |
| case-leftwalk-probe2 | 3 | `l780`@1690(4748), `l950`@1860(4748), `end`@1870(4746) |
| case-mechanism-door-transition | 6 | `approach`@470(21575), `door-trigger`@481(21604), `load-chain`@486(21688), `transition`@500(22411), `in-room`@560(22740), `end`@600(24144) |
| case-mechanism-input-conflict | 11 | `pre-conflict`@661(23249), `first-rl`@662(23197), `rl-plus-b`@670(23222), `c671`@671(23225), `c672`@672(23333), `c673`@673(23432), `c674`@674(23427), `c676`@676(23423), `c678`@678(23593), `after-conflict`@680(23794), `end`@700(23920) |
| case-mechanism-morphball | 4 | `pre`@476(347), `ball-exit`@570(4138), `tail588`@588(3912), `end`@600(3917) |
| case-morphball-probe | 19 | `wall-takeoff`@1588(4748), `wall-rise0a`@1594(5014), `wall-rise1`@1600(4999), `wall-rise1b`@1606(4992), `wall-rise2`@1612(4956), `wall-rise2b`@1618(4929), `wall-top`@1624(14364), `wall-overa`@1630(14366), `wall-over`@1636(15966), `wall-overb`@1642(5036), `pit-land`@1648(4765), `pit-landb`@1654(4764), `wall-jump`@1660(4764), `pit-fall`@1920(4767), `pit-jump`@1980(5054), `ball-jump`@2020(13501), `on-pedestal`@2080(4256), `after-pickup`@2110(4256), `end`@2160(4256) |
| case-morphball-tail-probe | 4 | `pre`@476(347), `tail576`@576(3917), `tail588`@588(3912), `end`@600(3917) |
| case-password-justin | 4 | `submit`@1190(2063), `dark-window`@1191(2063), `last-dark`@1197(10127), `spawn-t4s`@1430(114) |
| case-scrollseam-probe | 13 | `scroll-r30`@950(12371), `scroll-r60`@980(12507), `scroll-r90`@1010(9984), `scroll-r120`@1040(9135), `scroll-r150`@1070(7511), `scroll-r180`@1100(7604), `scroll-r210`@1130(7467), `scroll-r240`@1160(7480), `scroll-end`@1180(7524), `scroll-l40`@1240(7276), `scroll-l80`@1280(7287), `scroll-l120`@1320(7292), `end`@1360(8380) |
| case-shootprobe-probe | 3 | `fire-10`@1270(3479), `fire-15`@1275(3517), `fire-25`@1285(3491) |
| case-walkfcprobe | 1 | `end`@1870(4746) |

## 5. R3 真逻辑 3 格（同一根因族：密码输入/出生状态）

| cell | diff px | 现象 | ROM 证据 | Rust 落点 |
|---|---:|---|---|---|
| `case-password-justin` f700 `mid-1` | 71 | 参考 `JUST`，Rust `JUSTO` + 选中光标；多接受一个字符 | `00:9147 EnterPassword`（`prg0_title.asm:2421`） | `crates/legacy-core/src/title/mod.rs:1585 enter_password_body` |
| `case-password-justin` f1100 `mid-4` | 90 | 参考 `JUSTIN` 已满，Rust 多字符/光标状态 | 同上 | 同上 |
| `case-password-justin` f2390 `spawn-t20s` | 248 | 参考 Samus 在左雕像顶，Rust 在房间中央；出生坐标/房间状态不同 | `00:92D4 InitializeGame`、`00:8D12 LoadPasswordData`、`RestartYPosTbl $9325` | `crates/legacy-core/src/title/bridge.rs:674 initialize_game`、`:735 load_password_data` |

复跑（三格都可以用同一命令重出参考 vs Rust 对照图）：
```sh
cp shots_fceux/gen4/case-password-justin_f00700_mid-1.png /tmp/ref700.png
cp shots_rust/case-password-justin_f00700_mid-1.png /tmp/rust700.png
# 同法换 f01100_mid-4 / f02390_spawn-t20s
```
核对点：f700 参考 `JUST`、Rust `JUSTO`+光标；f2390 参考 Samus 在左雕像，Rust 在正中。
这 3 格不是调色板差异：参考 sha 在 gen1/gen4 相同（见 `cells-classified.csv` 的 `gen1_ref_sha`/`gen4_ref_sha`）。

## 6. R4 未定 1 格

`case-morphball-probe` f1760 `pit`，judge diff **14,362 px**。
- 已知：gen1 的 capture 用小写 `a=true`，FCEUX Lua 只认大写（#406），gen2 修正后 f1760 仍约 22,361 px；gen4 重采后 14,362 px。
- 缺的证据：同一帧的 **ScrollX/OAM/物理状态** 对照；当前只能看到像素差，不能判定是相机相位、球物理还是房间内容。
- 因此按卡面落 R4，不硬归 R2/R3；要升级成 R3 需要下一张卡按 gen4 做 f1740–f1780 逐帧 ScrollX/OAM dump。

## 7. 边界

- 只对 **gen4 参考 + 当前 `shots_rust/`** 的 151 个 diff 格负责；不声称 gen1/gen3 的分布相同。
- R1 只覆盖调色板/参考代差，不是「参考错」；不修改参考图、不放宽 judge。
- R2 的逐格证据来自 #430/#337 已验收结论；本卡只重判新增格 f1197 并复核 R1/R3/R4。
- `gates/cli.py l4` 在 #455 落地后 PASS（21/151/0）；本卡不修门禁。
- `crates/` 零改动：`git diff --name-only HEAD -- crates/` 为空。

## 8. 证据索引

| 文件 | 内容 | sha256 |
|---|---|---|
| `analysis/verify/455/matrix-current.json` | gen4 当前重判 | `d53468bd13d4dce4816b4bd421b3573d35c9908657222655e52d4f309f12e6ab` |
| `analysis/verify/455/cells.csv` | 逐格/汇总证据 | `4422c8bb39c60a907c4ac9262c90ffbd787d0102fdff79c2924b3e5bce8cc7a1` |
| `analysis/verify/455/adjacent.csv` | 逐格/汇总证据 | `00ecba0b22959b02a4c5893676265568f9a0ca95b793d62e510e2cf89ceebca3` |
| `analysis/verify/455/cells-classified.csv` | 逐格/汇总证据 | `13991665f7dadd2c1f03994bb0ec653e3e801eaa6a60775ad702d3df0235584c` |
| `analysis/verify/455/summary.json` | 逐格/汇总证据 | `480e161e15cc0a3e7fddea3a8865c216f23abd4a3c3af4c8e0dd38ccac77b513` |

`analysis/` 被 `.gitignore`，故本文件内嵌所有结论与复跑命令；`crates/` 零改动。
