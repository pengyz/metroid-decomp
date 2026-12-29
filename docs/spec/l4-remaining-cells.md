# L4 余下 7 格真逻辑：逐格定界与实现规格（#395）

Status: draft for verifier（crates 零改动）
Scope: `shots_fceux/gen1/matrix.json` 中被标为 `true-logic` 的 7 格；只写规格，不实现。
Data: `analysis/verify/385/cells_all.csv`（#385 全量150格）、`analysis/verify/l4cells/{cells.csv,summary.json,extract.py}`。
Reference: FCEUX 2.2.3 gen1；Rust 图 `shots_rust/`；比较窗 FCEUX 224 行 vs Rust 240 行中 224 行（`uncompared_rows=16`）。

## §0 结论

7 格不是一个根因，也不是七个独立实现：

| 组 | 格数 | 初判 | 处理顺序 |
|---|---:|---|---|
| G5 morphball 参考输入无效 | 1 | 参考侧（FCEUX capture 用 lowercase `a`） | P0 重录，不计代码 |
| G4 password cursor 闪烁相位 | 1 | 相位（FC bit3） | P1 重分类，不计代码 |
| G3 password 多接受一个字符 | 1 | 真逻辑（输入/游标） | P2 |
| G2 password 出生状态/位置 | 2 | 真逻辑（同根，需 A/B 二选一） | P3（依赖 G3 收口） |
| G1 电梯进 Norfair 的区/房状态 | 2 | 真逻辑（同根） | P4（独立，风险最高） |

因此真正要写代码的只有 **5 格、3 个根因**（G3/G2/G1），不是 7 个独立任务。G2 的2格必须一起验收；G1 的2格必须一起验收。

**A 级事实**（逐格图 + ROM 读点）：见 §2。**B 级待定界**：G2 的「同区不同出生坐标」还是「不同区/不同过渡相位」尚未分开；G1 的「InArea 未更新」还是「房间指针/ScrollDoor 未更新」尚未分开。规格给二选一判据，不预填根因。

## §1 数据与复现

7 格（`analysis/verify/l4cells/cells.csv`，px/diff bbox 取自 #385）：

| case | frame | tag | group | class | diff px | bbox | FCEUX 参考图 |
|---|---:|---|---|---|---:|---|---|
| case-elev-norf-room-load | 1300 | fading | G1 | logic | 14062 | 0,0–255,223 | `shots_fceux/gen1/case-elev-norf-room-load_f01300_fading.png` |
| case-elev-norfair-transition | 1300 | fading | G1 | logic | 14062 | 0,0–255,223 | `...case-elev-norfair-transition_f01300_fading.png` |
| case-password-justin | 700 | mid-1 | G3 | logic | 71 | 32,56–111,151 | `...case-password-justin_f00700_mid-1.png` |
| case-password-justin | 1100 | mid-4 | G4 | phase | 90 | 72,72–199,183 | `...case-password-justin_f01100_mid-4.png` |
| case-password-justin | 1430 | spawn-t4s | G2 | logic | 114 | 121,86–134,117 | `...case-password-justin_f01430_spawn-t4s.png` |
| case-password-justin | 2390 | spawn-t20s | G2 | logic | 248 | 112,119–143,126 | `...case-password-justin_f02390_spawn-t20s.png` |
| case-morphball-probe | 1760 | pit | G5 | reference | 22363 | 0,0–255,223 | `...case-morphball-probe_f01760_pit.png` |

复跑（全量重生成后按 case 取行；单 case 没有独立 CLI）：

```bash
python3 tools/l4_diff_run.py run-all --skip-emu --allow-dirty
python3 tools/l4_fceux_judge.py --ref-dir shots_fceux/gen1 --out shots_rust/fceux_matrix.json
python3 analysis/verify/l4cells/extract.py shots_rust/fceux_matrix.json
```

`extract.py` 只抽这 7 行，打印 status/diff_pixels/clip；判据不用阈值，不用白名单，不改 `l4_fceux_judge.py`。

## §2 逐组事实与复现

### G5 morphball f1760：参考输入无效（P0，非逻辑）

- `shots_fceux/gen1/case-morphball-probe.capture.lua:688` 起写 `sched[1590]={a=true,left=true}`，**小写 `a`**；FCEUX 2.2.3 Lua 的按键表只认大写 `A/B/...`（`analysis/fceux223/fceux-fceux-2.2.3/trunk/src/lua-engine.cpp:222-224` 的 `lua_getfield(L, -1, "A")` 系列；小写字段不命中）。
- 后果：FCEUX 参考在 f1590–1645 **没有按下 A**；Rust 调度按大写 A 执行。f1760 两侧不是同一输入历史：左图 FCEUX 在下方（morphball/低位），右图 Rust 在上方平台站立（`shots_rust/case-morphball-probe_f01760_pit.png`）。
- 结论：**22363 px 不能归 physics**；这是参考生成器 bug（#351 已在另一路复现同一根因）。P0 动作：把小写字段改大写（或统一用 `joypad.set(1,{A=true,...})`）重录这一 case 的参考图，再重判；重录前该 cell 标 `reference-invalid`，不计入真逻辑分母。
- 判据：重录后 `case-morphball-probe` f1760 若仍 diff，按新的同输入图另开卡；若匹配，G5 关闭且不写代码。

### G4 password f1100：cursor 闪烁相位（P1，非逻辑）

- 两图正文完全一致（`JUSTIN BAILEY`），差异 90 px bbox 只覆盖两个 cursor/CharSelect 小方块（8×8 网格），不是文字内容。
- ROM：`DisplayPassword ; 00:9359`；`EnterPassword ; 00:9147` 的 cursor 精灵只在 `lda FrameCount / and #$08 / beq` 后半段绘制（`refs/m1disasm/SRC/prg0_title.asm`（`00:920E–923F`、`00:9297–92B1`））；CharSelect 同理（同段 `:9297`）。
- Rust：`crates/legacy-core/src/title/mod.rs:1686` / `:1722` 同样用 `frame_count & 0x08` 控制 cursor/CharSelect。
- 结论：90 px 是**同一 ROM 门的相位差**（两侧 FC bit3 不同），不是 cursor 逻辑错。处理：重分类为 `phase`，从真逻辑分母移除；若要判 FC 相位，按 `FrameCount=$2D` 对齐后重判，不写 cursor 代码。
- 判据：对齐 FC 后该 cell px=0；或两侧 `$2D&8` 相同仍 diff 才升级为逻辑。

### G3 password f700：多接受一个字符（P2，逻辑）

- 图：FCEUX 显示 `JUST`（4 字符），Rust 显示 `JUSTO` + cursor（5 字符）；71 px 是 1 个字符 tile + cursor 的差别，不是调色板（#362 对 f530/850 的调色板结论不适用于本格）。
- ROM：`EnterPassword ; 00:9147`，A 键边沿进入字符写入（`00:9193` `lda Joy1Change / bmi @endIf_C` → 写 `PasswordChar`/递增 `PasswordCursor`（`00:91BF–91F8`））；一次 A 边沿只写一个字符。
- Rust：`crates/legacy-core/src/title/mod.rs:1585 pub fn enter_password_body(... frame_count, joy, joy_retrig ...)`；字符写入/游标在 `:1686` 之前；`crates/legacy-core/src/title/bridge.rs:201 run_check_password_chain` 与 `:190 check_password_pending` 是提交链，不直接决定普通字符写入。
- B 级待证：Rust 在 f700 前比 FCEUX 多一个 A 边沿（输入调度/接受延迟），或 Rust 把某个按住帧当边沿。规格要求二选一：
  1. 采样点：在 f650–700 每帧记录两侧 `Joy1Change($12)` 与 `PasswordChar[$00..$17]`/`PasswordCursor`；若 Rust 的 A 边沿数比 FCEUX 多 1，修输入边沿/延迟；
  2. 若边沿数相同但字符数不同，修 `enter_password_body` 的写入门。
- 修复验收：f700 px=0、f1100 仍是 G4 phase（不得为了 f700 改 cursor 门）、f530/850 等已验收调色板格不回退。

### G2 password f1430/f2390：出生状态/位置（P3，逻辑；依赖 G3）

- 图：f1430 FCEUX 已有 Samus 站在雕像之间，Rust **没有 Samus**；f2390 两侧同房，FCEUX Samus 在左侧雕像上方，Rust Samus 在中央上方（差异 248 px bbox 112,119–143,126，图见 `shots_rust/case-password-justin_f02390_spawn-t20s.png`）。两格同根，不能分开验收。
- ROM 出生链：`LoadPasswordData ; 00:8D12` 只写 `InArea←PasswordByte08&$3F`、gear/age（`prg0_title.asm` 的 `LoadPasswordData` 段；不直接写 Samus 坐标）；`InitializeGame ; 00:92D4` 随后 `ClearSamusStats→LoadPasswordData→...`，按 `InArea&$0F` 选 `RestartYPosTbl($9325)={64,8C,5C}` / `RestartXPosTbl($9328)={78,78,5C}` 写 `Samus.y=$030D,x=$030E`，再 `MainRoutine←MoreInit`（`prg0_title.asm` 的 `InitializeGame` 段，`00:92D4` 起）。
- Rust：`crates/legacy-core/src/title/bridge.rs:686 load_password_data`；出生位选择 `:698-703`（`InArea&$0F? index1:index0` + `[0x64,0x8C,0x5C]`/`[0x78,0x78,0x5C]`）；`check_password_pending` 链 `:59/:190/:201` 把提交延到下一 tick。
- B 级待证：**同一房不同出生坐标** vs **不同 InArea/过渡相位**。二选一判据（在 f1190 提交后、f1430/f2390 各采一次）：
  1. 读两侧 `InArea($74)`、`Samus.y($030D)`/`Samus.x($030E)`、`MainRoutine($1E)`、`$2D`；若 `InArea` 不同 → 修 `LoadPasswordData` 的 `PB08&$3F` 提取/写入；若 `InArea` 相同而 `y/x` 不同 → 修 `InitializeGame` 的 Restart 表选择或写入；若 `y/x` 相同而 `MR` 不同 → 修提交/MoreInit 相位（`check_password_pending`）。
  2. 截图只作现象证据：f1430 Rust 无 Samus 可能是出生 Y 在屏外（$8C）而下落中，也可能是尚未装载；必须用上面的 RAM 值区分。
- 修复验收：f1430/f2390 px=0；提交见 §3 判据。

### G1 elevator f1300（room-load + transition）：换区/房状态（P4，逻辑；独立）

- 两格同图同 px（14062），场景名不同但同根：FCEUX 在 **Brinstar 绿房**（双雕像房）且 HUD EN14，Rust 在 **Norfair 红房**且 HUD EN22；两 case 只是采图路径不同，必须一起验收。
- ROM 电梯链：`UpdateElevator ; 07:D7B3` 的 10 项状态机；`SwitchBank ; 07:CA23` 切 `InArea`/bank；`ScrollDoor ; 07:E1F1`→`ScrollLeft/Right`（X==0 时 `MapPosX±1`→`GetRoomNum`→`$5A`）；`GameEngine ; 07:C92B` 只在 `MainRoutine==3` 时跑 `UpdateWorld`。`07:D7B3` 的文件是 `refs/m1disasm/SRC/prg7_engine.asm`（电梯段）。
- Rust：`crates/legacy-core/src/world/elevator.rs:92 update_elevator`（10 状态分派）、`:358 samus_elevator`（滚动阈值）、`:437 samus_on_elevator_check`；`SwitchBank` 等价在 `world/update.rs`/`world/elevator.rs` 中（以实际调用点为准，不在本规格重写）。
- B 级待证：**InArea 已变但房间没换**（房指针/ScrollDoor 未走）还是 **InArea 没变**（电梯状态机没到 SwitchBank）。判据：
  1. 在 f1200–1300 每帧采两侧 `InArea($74)`、`RoomPtr($5A/$5B)`、`MapPosX/Y`、`MainRoutine($1E)`、`$2D`；
  2. 若 FCEUX `InArea` 已=1(Norfair) 而 Rust=0 → 电梯状态机/SwitchBank 触发条件；若两侧 InArea 相同但 room ptr 不同 → `GetRoomNum`/房间表/ScrollDoor 调用序；若 MR 不同 → 过渡相位；
  3. 修复后两格必须同时 px=0，不允许只修一个 case 名。
- 风险：换区会同时改 bank/名表/调色板/房间 RAM，属高耦合；先只读定位，不得用帧号特判/白名单。

## §3 实现顺序与依赖

```text
P0 G5 重录参考（不写代码）
 → P1 G4 重分类 phase（不写代码）
   → P2 G3 字符边沿（1格）
     → P3 G2 出生 InArea/Restart（2格，依赖 G3 的输入收口）
P4 G1 电梯换区（2格，独立；可在 P2 前并行只读，代码必须晚于 P2/P3 的共享链）
```

依赖理由：G3 未收口时 A 边沿数/提交时机不明，直接修 G2 会把输入差误归到出生表；G1 与密码链无共享输出，可并行取证但不要同一 commit。

## §4 放行判据（必须机械可复跑）

逐格判据一律 **像素 0**（`diff_pixels=0`，`diff_only_clip_band=false`），不设阈值、不扩白名单；`uncompared_rows=16` 是几何口径，不是容差。

| 组 | 修复后 | 回归 |
|---|---|---|
| G3 | `case-password-justin f700` px=0 | f530/850/1100 不回退；f1100 仍按 G4 phase |
| G2 | f1430 px=0 且 f2390 px=0（同 commit） | f700 仍0；密码提交后 `InArea/Restart` 与 ROM 表一致 |
| G1 | 两个 elevator case f1300 均0 | L4 总数不降（167→目标169/172）；TAS f467 `$0405` 5B 不变 |
| G5 | 重录后单独判定，不计入代码 | 不修改 Rust 输入调度 |
| G4 | 重分类 phase 后不计入 5；若对齐 FC 后仍 diff→升级 | cursor/CharSelect 代码不得为它放宽 |

每一次实现提交必须附：before/after `parity_guard.py`（TAS f467/$0405/5B、L4 全量矩阵）、目标格 px、回归 case 的 px。G1/G2 必须两格同 commit。

## §5 证据边界

- A 级：7 格 px/bbox/标签（`analysis/verify/385/cells_all.csv` 与 `analysis/verify/l4cells/cells.csv`）；G5 小写 `a` 与 FCEUX Lua 大写字段（源码:行）；G4 cursor 门（ROM:行 + Rust:行）；G3/ G2/G1 的 ROM 调用链（`prg0_title.asm`/`prg7_engine.asm` 行）。
- B 级：G2 的 InArea/Restart/相位三选一、G1 的 InArea/房指针/相位三选一，均未实测两侧 RAM，未定根因；本规格给判据，不写结论。
- 未覆盖：FCEUX gen1 参考没有 RAM dump；G1/G2 的 B 级判据需要新采（在 analysis/verify/l4cells/ 下），不能拿本文件的截图推断。
- 本卡 crates/gates/基线零改动；门禁目标 `gates/cli.py check` PASS25/FAIL0/SKIP3/TOLERATED1。
