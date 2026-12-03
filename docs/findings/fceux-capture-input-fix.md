# FCEUX 2.2.3 采集器输入注入修复（#349，进行中）

本卡目标：修 `tools/fceux_capture.py` 的输入注入，使 `password-justin` / `mechanism-input-conflict` / `elev` 三案在 FCEUX 腿真正到达场景契约状态。#348 已证三族 diff 的参考图是「采集没到位」而不是 Rust 内容错。

## 1. 已确认的根因（A 级，可复现）

FCEUX 2.2.3 对这个构建里的 `joypad.set` 键名接受**不一致**（不是统一大小写规则）：

| 键 | 生效写法 | 实测 |
|---|---|---|
| A | `A` | `s={A=true}` → `$0320=1`；`s={a=true}` → 0（各跑两遍） |
| start / select | `start` / `select`（小写） | 小写能到密码屏；改成 `Start`/`Select` 后停在标题屏（`$0320=0`） |
| 方向 | 尚未确认 | `Right` 未报错但未见光标移动；小写 `right` 的脚本在 wine 下静默不出结果 |

因此上一版「全部改大写」只修了 A/B，反而把 start/select 修坏（大写被忽略 → 留在标题屏）。当前映射：`a→A, b→B, start→start, select→select, 方向→首字母大写`，并保留 `--shift` 与 RAM dump。

## 2. 已落地的工具改动

- `BUTTON_ORDER` → `FCEUX_BUTTON_NAME` 映射，生成 Lua 一律用官方大写键名。
- `--shift N`：输入/夹具相对场景帧平移（FCEUX 启动比 Rust 晚 2 帧时用 `-2`），`capture` 帧号保持契约值不动。
- 每 capture 帧 RAM dump（`<case>.ram.txt`），按场景 `watch` 列表输出，供卡面要求的 `InArea/RoomNum/MainRoutine` 断言。

## 3. 未解决（本卡当前卡点，不冒充完成）

改用混合大小写映射（方向键用小写）后：

- `password-justin`（`--shift 0`、双跑一致）：`f1150` 截图显示 **JUSTIN BAILEY**；`f1190/1191` RAM `$69B3=1`、`$0074=0x11`（Norfair）⇒ 卡面第 1 条成立。`$6988` 字节为 0，字符面以屏幕与 `$69B3` 为准。
- `case-mechanism-input-conflict`：需 `--shift 20`（movie 的 START 在 f8/f17，FCEUX 标题屏约 f30 才接受 START），`f662` 截图已进游戏；shift0 时仍在标题屏。
- `case-elev-norf-room-load`：`--shift 0/+20/+30` 三种下 `f1620/1700` 的 `$0074` 仍 0（Brinstar）、`$005A=0`，Samus `$030D=0x81`、电梯 `$032D=0x83`，没有进入电梯换区；即 fixture/hold 与 FCEUX 启动相位仍未对齐，本卡未解决。即：**单键大写注入成立，生成器产出的整表注入不成立**，且 FCEUX 退出码 0、stderr 为空（静默失败）。

下一步二分：把生成脚本裁到 3 条按键、去掉截图与 RAM IO、逐步加回，定位静默失效边界；再重采三案并更新 `shots_fceux/gen1/`、manifest 与 judge。

## 4. 边界

未改 `crates/`；未重采 manifest/judge；本文件只记录已实测事实。

## 5. 复核后的补充证据（#349 rev4）

- **根因落点（文件:行）**：键名映射 `tools/fceux_capture.py:42`；按键表→Lua 的注入 `tools/fceux_capture.py:94`；`--shift` 参数与整表平移 `tools/fceux_capture.py:224`；无 watch 用例的核心地址兜底（`$001D/$001E/$0074/$005A`）与逐帧 RAM dump 在 `build_lua` 内（`tools/fceux_capture.py:110-145`）。
- **input-conflict f600 落盘**：`$001D=0`、`$001E=3`（GameEngine 已在跑，即已离标题屏）、`$0074=0`、`$005A=0xFF`；见 `analysis/verify/349/input-conflict-f600.txt`。
- **password 字符计数**：f1150 屏上为 `JUSTIN BAILEY`（6+1+6=13 字符），图 `analysis/verify/349/password-fceux-f1150.png`；旧 Mesen 基准同帧图 `password-mesen-f1150.png`（仅画面参考，不是 Rust 腿）。
- **矩阵 172→169→172**：`--frames 1200` 时 password 场景只采到 11 张（f1300/1430/2390 超出窗口）⇒ 少 3 格；改 `--frames 2600` 后恢复 14 张、cells 回到 172（match=22 / diff=150 / blocked=0）。
- **elev 未通**：三种 shift 均 `$030D=0x81`、`$032D=0x83`、`$0307=0`，Samus 未站上电梯，换区未发生；见 `analysis/verify/349/elev-shifts.txt`，建议拆子卡。
