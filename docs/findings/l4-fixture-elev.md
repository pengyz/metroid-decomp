# #409 G1 case fixture：电梯激活前置（$0307）修复与逐帧表

日期：2026-12-05　树：master（HEAD 含 `5f081175`）　级别：A（FCEUX 自录 RAM）

## 0. 根因（A 级读数）

- 两个 case 用 fixture 在**当前房（Brinstar 起始房）**合成电梯（`$0320=1/type=1/y=$83/x=$80/anim=$23`），
  并把 Samus 传送到 `y=$74`。但本房地面在 `$81`：重力 60 帧内把 Samus 落到 `$81`（实测 `/tmp` 扫描
  y=74…82 全部落在 `$81`），电梯 `y=$83` 在地面**下方 2px**，几何上永远站不上台面。
- ROM 的 `SamusOnElevator($0307)` 每帧在 `SamusCollisionWithSolidEntities 07:D976` 开头清 0
  （`prg7_engine.asm:5120-5123`），只有与电梯对象 touching+on-top 才置 1（`:5157-5164`）；
  `ElevatorIdle 07:D7D1` 要求 `$0307!=0` 且按住 DOWN 才 `inc status`（`:4823-4839`）。
  因此合成房里 `$0307` 恒 0、`$0320` 恒 1——参考图是 Idle，不是回放/采集错误。

## 1. 修复（只改 case fixture）

在 `cases/case-elev-norf-room-load.txt` 与 `cases/case-elev-norfair-transition.txt` 的
Samus 摆位之后各加三行（**激活窗口逐帧注入**，Idle→ScrollXToCenter 后不再读它）：

```
# 上台前置：SamusOnElevator=1（= 站上电梯台面）。ROM 每帧在 SamusCollisionWithSolidEntities
# 开头清 0、碰撞到电梯才置 1；本 room 为合成几何（电梯 y=$83 低于地面），物理上站不上台面，
# 故按卡面允许的「上台前置」在激活窗内逐帧注入三次（961 起 Idle→ScrollXToCenter 即不再读它）。
fixture 960 0307 01 evolving
fixture 961 0307 01 evolving
fixture 962 0307 01 evolving
```

未改判据/参考图/容差；未动 `crates/`。

## 2. 改后逐帧表（FCEUX 2.2.3，同 case 夹具；A 级）

复跑脚本：`analysis/verify/409/elev-watch-fixture.lua`（watch `$0074/$0320/$0300/$0307/$030D/$030E/$0321`），
原始 RAM：`analysis/verify/409/fceux-elev-fixture.ram.txt`
（sha256：lua `a7a1d04a…b547e03`、ram `f8f7c68e…07b3e9c`）。
命令：`xvfb-run -a wine analysis/traces/fceux-poc/fceux223.exe -nothrottle -pause 0 -lua 'Z:\tmp\elev-watch-fixture.lua' 'Z:\...\rom\Metroid (USA).nes'`。

| frame | `$0320` status | `$0074` InArea | 说明 |
|---|---|---|---|
| 900 | 1 | 00 | fixture 合成电梯（Idle） |
| 960 | 1 | 00 | 注入 `$0307=1`（arm） |
| 961 | **2** | 00 | Idle→ScrollXToCenter |
| 962 | **3** | 00 | →Move |
| 1010 | **4** | 00 | →ScrollY |
| 1011 | **5** | 00 | →Fade(out) |
| 1012 | **6** | 00 | →D8BF |
| 1020 | **7** | **17** | →Fade(in)，**InArea 切 0x11（Norfair）** |
| 1021 | **8** | 17 | →Move |
| 1261 | **9** | 17 | →Stop |
| 1262 | 1 | 17 | 新区域 `LoadElevator` 重生（Idle） |

即 `$0320` 出现 1→2→3→4→5→6→7→8→9 的完整迁移，`$0074` 在 f1020 切到 `0x11`，与 ROM 链一致。

## 3. 已知局限（阻塞端到端复绿）

- 仓库 L4 仿真腿仍是 Mesen 时代入口：`l4_diff_run.py` 调 `scenario_run.py run`，而后者在 #322 后
  对非 `--emu mesen` 直接报「Mesen2 已退役」⇒ 本卡无法用 `--fresh-emu` 重采 `shots/` 参考。
- `shots_fceux/gen1` 的这两个 case 参考图是**旧 fixture（未激活）**；要判定修复后两格，必须用
  `tools/fceux_capture.py capture --case cases/case-elev-norf-room-load.txt --out shots_fceux/<新目录>`
  重采参考（或由 #410 统一做）。本卡未改参考图。
- `l4_diff_run run-all --skip-emu` 会复用旧参考并只重跑 Rust；本卡改动只影响这两个 case，
  其他 19 case 的输入文件未动。

## 4. 复现命令

```
# 1) 逐帧表（本文件 §2）
xvfb-run -a wine analysis/traces/fceux-poc/fceux223.exe -nothrottle -pause 0 \
  -lua 'Z:\tmp\elev-watch-fixture.lua' 'Z:\home\peng\workspace\metroid-decomp\rom\Metroid (USA).nes'
# 2) 重新采集参考（#410 用）
python3 tools/fceux_capture.py capture --case cases/case-elev-norf-room-load.txt --out shots_fceux/gen2
```
