# L4 真逻辑残差修复规格（第一批）

> 2026-12-07 修订：对影复核指出三处必须纠正——(1) 工作树曾改过 `shots_fceux/gen1/case-password-justin.*`，
> 已全部 `git checkout HEAD -- shots_fceux/gen1/` 还原，`git status` 该目录 0 行；(2) f2390 的 gen1 参考
> `$74=0x11`、`$6988=0xA6`，与 Rust 相同，**不是“参考无效”**；(3) `ram.txt` 第三列是十进制，
> f1100=51=0x33、f2390=44=0x2C。以下结论按还原后的 gen1 重算。

## 0. 结论

| # | 格 | 参考帧 | px | 判定 | 本卡是否给代码规格 |
|---|---|---|---|---|---|
| 1 | `case-elev-norf-room-load` | 1300 | 14062（gen1）/**230**（gen3） | 相位/落点（#410/#413） | 否 |
| 2 | `case-elev-norf-room-transition` | 1300 | 14062（gen1）/230（gen3） | 相位/落点（同上） | 否 |
| 3 | `case-password-justin` | 700 | 71 | 候选光标相位（A 级：`$2D` bit3 相反） | 否 |
| 4 | `case-password-justin` | 1100 | 90 | **未定**：`$2D` bit3 两边都 0，但 Rust 有光标框 | 否（需第二证据） |
| 5 | `case-password-justin` | 2390 | 248 | **候选相位/物理（C）**：Samus 区行 119–126，非参考无效 | 否（需 030D/速度证据） |

汇总：**5 格中 0 格可写“最小代码变更”；2 格相位/落点、1 格候选相位、2 格未定。**
不把 `logic 5` 硬凑成 5 条实现卡；若验收要求本批必须有代码卡，则本卡的诚实答案是“证据不足，先补第二证据”。

## 1. 口径

- 参考：`shots_fceux/gen1/`（已还原到 HEAD；`git status --porcelain shots_fceux/gen1` 为空）。
- Rust：`shots_rust/` 当前图；状态从 `/tmp/pw434.state.jsonl`（Rust 全片 state）读取。
- 像素：`l4_fceux_judge` 同口径，裁 224 行后比较。
- `ram.txt` 第三列是**十进制**：`163=0xA3`、`51=0x33`、`44=0x2C`。

## 2. password f700（候选光标相位）

- FCEUX `$2D=163=0xA3`（bit3=0，不画光标）；Rust `$2D=0xB1`（bit3=1，画）。
- 图像：Rust 多光标框 + 当前字符预览；FCEUX 无。
- ROM 门：`EnterPassword 00:920E-923F` 的 `FrameCount & $08`；Rust 同门 `title/mod.rs:1686/1722`。
- 判定：A 级候选相位（FC bit3 不同且图像正好是光标）。**但不是“可写代码修复”**：修 FC 相位属 #344/#430 类，不应在本卡按帧号改 `title/mod.rs`。
- 可证伪：FC 相位对齐后该格应归零；若仍差，再查光标 OAM 写点。

## 3. password f1100（未定）

- FCEUX `$2D=51=0x33`（bit3=0）；Rust `$2D=0x41`（bit3=0）——**两边门都应不画光标**。
- 但图像：FCEUX 无光标框；Rust 有光标框（Y 后空格位置）+ 底部 CharSelect 框。
- 因此不能用 `FrameCount & 8` 解释这一格；`$2D` 之外没有第二证据。判定 **C 未定**，不写代码规格。
- 下一步（另卡）：在 Rust 侧同时记录 `frame_count` 与光标 OAM 写点/写值（`title/mod.rs` ⑦/⑧），确认 Rust 是否在错误 FC 帧写了 0x0204/0x0208；若写点门正确，再查 OAM 页是否被后写覆盖。

## 4. password f2390（候选相位/物理）

- 还原后的 gen1：`$74(InArea)=0x11`、`$6988=0xA6`，与 Rust 相同；`$6878=0x7F`、`$6879=0xFF` 两边也相同。
- 像素：248px，行 119–126，**是 Samus 精灵的纵向位置**。gen1 的 `ram.txt` 不含 `$030D`，本卡不引用临时探针的 199/202；因此“3px”**不作为本卡证据**，只保留“Samus 纵向位置在 f2390 不同”这一 A 级事实。
- 同房间、同装备、同面积；差异落在 Samus 精灵的纵向像素行。判定 **候选相位/物理（C）**：位置差可能来自一帧落地/相位，也可能来自垂直速度差；没有 030D/速度证据前不判 B，更不是参考无效或密码解码错。
- 可证伪（补探针后）：在 FCEUX 同调度探针中记录 f2390 的 `$030D` 与 Samus 垂直速度；若与 Rust 同帧对齐后仍差，再查落地/速度；当前证据不足以指定 Rust 行。

## 5. elevator f1300 ×2（相位/落点，不修）

- gen1 的 14062px 已被 #413 证为 `tools/fceux_capture.py` 的 fixture 十六进制解析错（74 被当十进制）。
- gen3 参考：两 case 均 230px；`$0320` FCEUX=6、Rust=7；`$030D` F=199/R=202（#410）。
- 判定：相位/落点，不是房间加载或电梯状态机错；本卡不修，等 FC/Y 落点修复后复判。
- 可证伪：gen3 下若 `$0320` 与 Y 对齐后仍有 >50px，另卡查 `elevator.rs` 状态机。

## 6. 不修清单与理由

| 格 | 不修理由 |
|---|---|
| f1700/elev 1300×2 | 参考 gen1 输入解析错 + gen3 残余属 #410 相位 |
| f700 | FC 相位；改 FC 属 boot 相位族，不在本卡 |
| f1100 | 未定，缺第二证据 |
| f2390 | Samus 纵向行位置差；缺 030D/速度第二证据 |

## 7. 边界

- 本卡只写本文件；`crates/` 零改动。
- 未把 `shots_fceux/gen1` 的任何修改带入提交；新采证据放 `analysis/verify/434/`，并标明“非 judge 参考”。
- 不按帧号/房间号特判；不因本卡放宽 L4 噪声容差。

## 8. 复跑

```bash
git status --porcelain shots_fceux/gen1      # 必须为空
grep -m1 '^2390 0074' shots_fceux/gen1/case-password-justin.ram.txt   # 2390 0074 17
grep -m1 '^2390 6988' shots_fceux/gen1/case-password-justin.ram.txt   # 2390 6988 166
grep -m1 '^1100 002D' shots_fceux/gen1/case-password-justin.ram.txt   # 1100 002D 51 (0x33)
python3 gates/cli.py check
```
