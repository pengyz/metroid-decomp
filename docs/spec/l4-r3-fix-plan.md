# L4 R3 三格修复规格：复核后三格均为 R2 相位，无可写代码（#457）

Status: draft for verifier（crates 零改动）
Scope: `#454` 判为 R3 的三格（`case-password-justin` f700/f1100/f2390）。本卡只写规格，不实现。
结论先说：**三格全部改判 R2（相位/采集相位），R3 真逻辑为 0 格**，因此没有可落地的 Rust 变更。`#454` 的 R3=3 应改为 R3=0、R2=136；本文件是更正依据，不改 `#454` 已验收文档原文。

## §0 结论与改判表

| 格 | `#454` 判 | 本卡复核实测 | 证据 | 处理 |
|---|---|---|---|---|
| f700 `mid-1` | R3 逻辑（“多一个字符+光标”） | **R2 相位**（Rust 的 cursor/行列晚 1 帧） | 两侧 `PasswordChar[$699A..]` 逐字节相同 `13 1E 1C 1D`（JUST）；emu f700 cursor=(row1,col12)，Rust f701 才=(row1,col12) | 不改代码；按相位不计 |
| f1100 `mid-4` | R3 逻辑（“多字符/光标状态”） | **R2 相位**（cursor 列晚 1 帧） | 两侧 12 字符全同 `JUSTIN BAILEY`；emu f1100 cursor col=11，Rust f1101 才 col=11 | 不改代码；按相位不计 |
| f2390 `spawn-t20s` | R3 逻辑（“出生位置不同”） | **R2 相位**（Samus 动画/画帧相位，位置字段相同） | `$030D y=110`/`$030E x=128` 两侧逐帧同值；`$0304`（animDelay）序列 Rust 整体比 FCEUX 早 1 帧，f2390 Rust 值 = emu f2391 值 | 不改代码；按相位不计 |

因此本卡**不提供可实现的 R3 最小变更**：三格都没有“值不同”的逻辑事实，只有“同一序列错一帧”的采集事实。若仍按卡面给代码改动，会把相位差固化成逻辑补丁，违反“禁按帧号/奇偶特判”。

## §1 复现与工件（全部只读）

FCEUX 侧（2.2.3，密码用例的 2600 帧）：

```bash
# 由 analysis/verify/434/probe_pw.lua 派生：小写 {a=true} → 大写 {A=true}
# （FCEUX 2.2.3 只认大写 A/B；旧 probe 的小写 A 会被静默忽略）
cp analysis/verify/434/probe_pw.lua /tmp/probe_pw_A.lua
sed -i 's/{a=true}/{A=true}/g' /tmp/probe_pw_A.lua
# 追加 watch：$0300-$0316、$FC、$0200-$02FF（仅 2388-2392 的 OAM）、$699A-$69B3
xvfb-run -a wine /tmp/fceuxwin/fceux.exe -nothrottle -pause 0 -readonly 1 \
  -lua Z:/tmp/probe_pw_full.lua \
  "Z:/home/peng/workspace/metroid-decomp/rom/Metroid (USA).nes"
# 产物：/tmp/pw430d.ram.txt（2600 帧 × 逐地址 watch）
```

Rust 侧（当前 HEAD，密码用例同调度）：

```bash
target/debug/rust_screenshot --schedule shots_rust/case-password-justin.sched \
  --out /tmp/r457/shots --state-out /tmp/r457/state.jsonl
# /tmp/r457/state.jsonl：2581 帧；iram 覆盖 $0100-$0EFF，wram 覆盖 $6000-$7FFF
```

`$`→存储换算：FCEUX 直接 `memory.readbyte` 绝对地址；Rust 的 `$03xx` 在 `iram[addr-0x100]`、`$69xx` 在 `wram[addr-0x6000]`、`$2D/$FC/$5A` 在 `zp[addr]`。本文所有两侧值都用同一换算，命令见 `analysis/verify/434/probe_pw.lua` 的 watch 列表（`$0320/$0321/$0322/$0303-$0306/$030D/$030E/$699A..$69B3`）。

## §2 f700：`JUSTO` 是 cursor 高亮，不是多接收的字符

两侧 `PasswordChar`（`$699A` 起 26B）在 f695–f702 **逐字节相等**，前四字节 `13 1E 1C 1D`＝`J U S T`。所以 `#454` 看到的 `JUSTO` 里的最后一个 `O` 不是写入的密码字符，而是 **CharSelect/cursor 所在的格子**；`#454` 把“格子高亮”误读成“多一个字符”。

| 帧 | FCEUX `$0320/$0321/$0322` | Rust `$0320/$0321/$0322` | 说明 |
|---|---|---|---|
| f698 | 4/2/0 | 4/2/0 | 同 |
| f699 | 4/2/0 | 4/2/0 | 同 |
| f700 | **4/1/12** | **4/2/0** | 参考已进位到下一行尾，Rust 仍在上一格 |
| f701 | 4/1/12 | **4/1/12** | Rust 下一帧与参考 f700 完全一致 |

`#454` 的 f700 参考 PNG 对应 FCEUX 状态 f700；Rust PNG 对应 Rust 状态 f700（`shots_rust/case-password-justin_f00700_mid-1.ram.hex` 解析 `$0320/$0321/$0322=4/2/0`，与 state f700 相同）。把 Rust 的 f701 状态与参考 f700 对齐后，cursor 行列、字符、`$0300-$0316`（标题期全 0）全部一致。

判据：两侧密码字符数组相同、只有 cursor 行列差 1 帧 ⇒ **R2**，不是“输入边沿多一次”。旧 `docs/spec/l4-remaining-cells.md` §G3 的“多接受一个字符（B 级待证）”在本次逐字节字符表下被否证；那句话保留原文，本文件作为后续更正指针。

## §3 f1100：同一 cursor 门控，晚 1 帧

两侧 12 个密码字符（`JUSTIN BAILEY`，`$699A-$69A5`）全同；差异只在 `$0322`（cursor 列）：

| 帧 | FCEUX `$0320/$0321/$0322` | Rust `$0320/$0321/$0322` |
|---|---|---|
| f1099 | 12/4/10 | 12/4/10 |
| f1100 | **12/4/11** | **12/4/10** |
| f1101 | 12/4/11 | **12/4/11** |

`$0320=12` 是密码格线性索引（`#454` bbox 72,72–199,183 覆盖当前 CharSelect 与光标小方块），不是字符内容。cursor/CharSelect 的绘制门是 `lda FrameCount / and #$08 / beq`（ROM `prg0_title.asm:920E-923F`、`:9297-92B1`；Rust `title/mod.rs:1686/:1722`），两侧 `$2D` 的 bit3 在错位一帧时必然不同 ⇒ 同一画面的两个相位。旧 `docs/spec/l4-remaining-cells.md` §G4 已判 phase，本卡实测再次支持。

## §4 f2390：Samus 位置字段相同，是动画/画帧相位

### 4.1 位置字段逐帧相同

| 帧 | FCEUX `$030D y` | FCEUX `$030E x` | FCEUX `$FC ScrollY` | Rust `$030D y` | Rust `$030E x` | Rust `$FC` |
|---|---:|---:|---:|---:|---:|---:|
| f2389 | 110 | 128 | 0 | 110 | 128 | 0 |
| f2390 | 110 | 128 | 0 | 110 | 128 | 0 |
| f2391 | 110 | 128 | 0 | 110 | 128 | 0 |

`$030D/$030E`（Samus 房间 y/x）与 `$FC`（ScrollY）在两腿都恒同；`InArea($74)=17`、HUD EN 也同。因此 `#454` 写的“参考 Samus 在左雕像顶、Rust 在房间中央”**不是出生坐标不同**，不能据此判 `InitializeGame`/`RestartYPosTbl`。

### 4.2 动画字段整体错一帧

`$0303-$0306`（对象头：animFrame/animDelay/animResetIndex/animIndex）逐帧表：

| 帧 | FCEUX `$0303/$0304/$0305/$0306` | Rust `$0303/$0304/$0305/$0306` |
|---|---|---|
| f2389 | 7/2/4/5 | 7/1/4/5 |
| f2390 | 7/1/4/5 | 7/4/4/5 |
| f2391 | 7/4/4/5 | 7/3/4/5 |

`$0304` 在 4 帧周期 `1→4→3→2` 上循环；Rust f2390 的 `4` 正是 FCEUX f2391 的 `4`。即 **Rust f2390 的动画相位 = FCEUX f2391**，错 1 帧；`animResetIndex/animIndex`（4/5）完全一致。

### 4.3 OAM 位置不是出生位置

对 f2388–f2392 的 OAM `$0200-$02FF` 逐字节比对：Samus 槽的 `y/tile/attr/x` 位置字节两侧同值（前 8 槽 `[93,9,32,120] [93,9,96,128] [101,25,32,120] [101,26,32,120]…`）；差异集中在少数 attr/tile 槽，属动画帧选择，不是 `$030D/$030E` 的出生写点。`#454` 的 248px bbox（行 119–126）是 Samus 腿/身体画帧差，不是角色整体平移。

### 4.4 逐格写点（仅作重开条件，不是本卡改动）

| 格 | ROM 写点 | Rust 落点（当前 HEAD） | 本卡是否改 |
|---|---|---|---|
| f700 | 字符写入 `00:91BF-91F8`（A 边沿→`PasswordChar`/`PasswordCursor`）；cursor/CharSelect 绘制 `00:9297-92B1`（`FrameCount & $08` 门）；`EnterPassword 00:9147` | `title/mod.rs:1585 enter_password_body`；字符写 `:1673`（`$699A+cursor`）、cursor 进位 `:1675/:1682`；光标绘制 `:1686-1694`；CharSelect `:1722-1727` | **否**（R2） |
| f1100 | 同上（同一 `EnterPassword` 路径，同一 FC bit3 门） | 同上 | **否**（R2） |
| f2390 | 出生写点 `InitializeGame 00:92D4`：`RestartYPosTbl $9325={64,8C,5C}`、`RestartXPosTbl $9328={78,78,5C}`→`$030D/$030E`；`LoadPasswordData 00:8D12` 只写 InArea/gear | `title/bridge.rs:686 load_password_data`；出生表选择 `:698-703`；若真逻辑才查 `:59/:190/:201 check_password_pending` | **否**（位置字段同值，动画相位） |

所以按“卡面要求三格 R3”的字面，最小变更不是改哪一行 Rust，而是**把 `#454` 的分类从 R3 改为 R2**；代码改动为 0 行。这是本卡唯一诚实的“最小变更”。

## §5 为什么 `#454` 会误判

1. `#454` 逐格只比“同名帧”像素，没有先做 f−1/f/f+1 对齐；f1100 的旧规格已写明是 FC bit3 相位，但被重新当 R3。
2. f700 的 `JUSTO` 是 CharSelect 高亮格，不是 `PasswordChar` 内容；`#454` 没读 `$699A` 字符数组。
3. f2390 的位置字段 `$030D/$030E` 在两侧相同，但 `#454` 从截图上下位置推断“出生不同”，没有读 `InitializeGame` 写后的 y/x。

这三条都是“先判相位、再判逻辑”的判据缺失，不是 Rust 实现缺陷。

## §6 可证伪预测与条件触发（不是当前实现）

P1（相位假说）：把比较口径改为“参考 f 对 Rust f+1（f700/f1100）/参考 f 对 Rust f−1（f2390）”，三格像素应全为 0。若不为 0，本改判作废，按下面条件重开。

P2（f700 真逻辑的触发条件）：若出现**同一 cursor 行列下** `PasswordChar` 数组不同（Rust 多 1 个非零字符），才升级为 R3；此时写点只在 `crates/legacy-core/src/title/mod.rs:1585 enter_password_body` 的 A 键分支（`00:91BF-91F8`），不得改光标门。

P3（f1100 真逻辑的触发条件）：若把 `$2D` 对齐到同 bit3 后 cursor 列仍不同，才升级；否则不写代码。

P4（f2390 真逻辑的触发条件）：若 `$030D/$030E` 或 `$FC` 任一不同，或同一 `$0304` 相位下 OAM Samus 位置字节仍不同，才升级；当前三条都不成立。

## §7 边界

- 本卡只新增 `docs/spec/l4-r3-fix-plan.md`；`crates/`、`gates/`、`cases/`、`shots_*` 零改动。
- 本文没有“按帧号/奇偶特判”的补丁；若后续实现卡按 P2–P4 重开，必须附两侧 `$699A` 字符表、`$030D/$030E`、`$0304` 的逐帧表。
- `#454` 的 `docs/findings/l4-gen4-classification.md` 原文不改；本文件是已验收文档的显式更正指针（AGENTS.md §3.6：被推翻的结论保留原文并标注更正）。
- 门禁：`python3 gates/cli.py check` 目标 PASS25/FAIL0/SKIP3/TOLERATED1。
