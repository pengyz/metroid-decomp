# FCEUX 2.2.3 采集器输入注入修复（#349，进行中）

本卡目标：修 `tools/fceux_capture.py` 的输入注入，使 `password-justin` / `mechanism-input-conflict` / `elev` 三案在 FCEUX 腿真正到达场景契约状态。#348 已证三族 diff 的参考图是「采集没到位」而不是 Rust 内容错。

## 1. 已确认的根因（A 级，可复现）

FCEUX 2.2.3 的 `joypad.set(port, table)` **只认首字母大写的官方键名**：`A/B/Start/Select/Up/Down/Left/Right`。

复现（同一条脚本，只改键名）：

| 脚本 | `$0320`（密码屏剩余/当前字符面） |
|---|---|
| `s={a=true}` at f616（小写） | 0 |
| `s={A=true}` at f616（大写） | 1 |

各跑两遍结果相同。说明小写键名不报错、但被忽略；`password-justin` 的 24 次按键之所以一个字都没进屏，直接原因就是按键名用了小写。

## 2. 已落地的工具改动

- `BUTTON_ORDER` → `FCEUX_BUTTON_NAME` 映射，生成 Lua 一律用官方大写键名。
- `--shift N`：输入/夹具相对场景帧平移（FCEUX 启动比 Rust 晚 2 帧时用 `-2`），`capture` 帧号保持契约值不动。
- 每 capture 帧 RAM dump（`<case>.ram.txt`），按场景 `watch` 列表输出，供卡面要求的 `InArea/RoomNum/MainRoutine` 断言。

## 3. 未解决（本卡当前卡点，不冒充完成）

修复键名后，完整 `password-justin` 场景（300/400/500 + 24 键）在生成器里跑 1200 帧，`$6988` 仍为 0；但把同样的按键改成手写 `if f==616 then s={A=true} end` 的独立 Lua，`$0320=1` 成立。即：**单键大写注入成立，生成器产出的整表注入不成立**，且 FCEUX 退出码 0、stderr 为空（静默失败）。

下一步二分：把生成脚本裁到 3 条按键、去掉截图与 RAM IO、逐步加回，定位静默失效边界；再重采三案并更新 `shots_fceux/gen1/`、manifest 与 judge。

## 4. 边界

未改 `crates/`；未重采 manifest/judge；本文件只记录已实测事实。
