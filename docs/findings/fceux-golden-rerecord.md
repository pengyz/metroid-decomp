# FCEUX 腿上重录两条相位金值（Ens4.x / Timer3）——否证与定界

> 卡 #346。结论：卡面给出的「新相位值 190 / 19」**无法由 FCEUX 腿在同帧采集得到**；FCEUX 实测值与旧金值、新值都不同，且偏离源于帧原点/输入消费相位差，不是单一常数偏移。按否证交。

## 1. 采集方法（可复跑）

FCEUX 2.2.3（`analysis/traces/fceux-poc/fceux223.exe`，sha256 `6d5129bb…013d`），Lua 以「调度帧 f 在 `emu.frameadvance()` 前 `joypad.set`、在推进后读 RAM」采集；脚本 `/tmp/cardE_u.lua`、`/tmp/h3_w.lua`（README 复现）。

- card E：sched 与 `card_e_animi_anchor.rs::collide_sched()` 完全一致（start 310/311、350/351；right 440–540；A+left 560/561；left 562–800）。
- h3：`h3_enemy_slot_anchor.rs::collide_sched()`（同前半，560/561=82，562–800=left）。
- 双跑 sha（逐帧日志）：card E `e7a07921…ce9d`（两次相同）；h3 页面日志 `7d2000e9…58584`（两次相同）⇒ FCEUX 腿确定性 OK。

## 2. 两锚实测（FCEUX，同帧号）

| 锚 | 测试帧 | 旧金值（Mesen） | #344 补丁后 Rust（临时构建实测） | **FCEUX 同帧实测** |
|---|---|---|---|---|
| h3 `Ens4.x`（`$0441`） | f800 | 189 | 190（`left:190 right:189` 已复现） | **188**（f800）；189 首现 f803、190 首现 f804 |
| h3 `Ens4.data05`（`$0445`） | f800 | 0x1A | — | **0x00**（f802 起才 1A/5A 交替） |
| card E `Timer3`（`$2C`） | f350 | 18（0x12） | 18（补丁后 card E 测试仍绿，**未出现 19**） | **20（0x14）**；SamusInit `2C` 在 f362 |

card E 轨迹（FCEUX 同帧，`card_e_fceux_unshifted.log`）：f340–352 恒 `14/00`、f362 `2C/14`、f363 `2C/14`、随后每 10 帧一档（与 Mesen 金值 f360 起、首档 6 帧不同）。h3 逐帧窗 `h3_fceux_window.log`（f796–812）显示 FCEUX 的敌人直到 f802 才出 `data05`，比 mesen 金值所隐含的相位晚约 2 帧。

## 3. 结论

1. **卡面「新值 190/19」= #344 补丁后的 Rust 现值**（h3 已在临时构建复现 `left:190`；card E 的 19 连 Rust 都没复现，测试仍 18 绿），按卡面「不许把 Rust 现值抄成金值」不能采用。
2. FCEUX 同帧实测是 **188 / 20**，既不是旧值（189/18）也不是新值（190/19）。
3. 偏离不是常数偏移：h3 的 `$0441` 在 FCEUX 要到 f804 才到 190（+4 帧），而 `$0445` 到 f802 才出值（+2 帧）；card E 的 SamusInit 在 FCEUX f362（+2 帧）、但 f350 的 Timer3 已是 20（旧值 18 是 boot 前导差的产物）。⇒ **帧原点与输入消费相位在两条腿上不一致，需先定锚点**，否则「重录金值」等于把某种偏移写成基线。

## 4. 否证清单（给 PMO 选路）

- (甲) 测试改为**事件锚对齐**（与 `tools/fceux_compare.py --align anchor` 同口径：以 SamusInit/首 GE 为锚算偏移，再比对应帧）。需在测试里显式记录锚与偏移；本卡写面可做，但要 PMO 明示「金值按锚对齐后的帧比」。
- (乙) 给 `rust_screenshot` 增加 `--frame-origin`/偏移参数，让测试直接跑在 FCEUX 帧纪元；改动落在 `crates/legacy-core/src/bin/`（超出本卡写面）。
- (丙) 只改 h3 一条（190），card E 保持 18——但这与「两条都按 FCEUX 重录」冲突，且 190 仍是 Rust 值，不建议。

## 5. 证据

`analysis/verify/346/`：`card_e_fceux_unshifted.log`、`h3_fceux_unshifted.log`、`h3_fceux_window.log`、双跑副本 `/tmp/cardE_run{1,2}.log`、`/tmp/h3_run{1,2}.log`、`README.md`（命令与 lua）；临时构建 `/tmp/w346b`（#344 engine 变体 + 旧金值，仅用于复现 `left:190`）。
