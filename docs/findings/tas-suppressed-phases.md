# 对拍报告的加载/掉帧相位吸收清单与时间轴（#464）

> 任务 `#464`（`tsk_01M9CHVY7VG15NFVDR02SX`）。写面：`tools/` + 本文件；`crates/` 零改动。
> 口径来源：#463 `docs/spec/phase-classification.md`（三分表：逻辑 / 加载-掉帧 / 参考代际）。
> 判定标准（Human）：**逻辑相位必须还原；加载/掉帧相位不逐帧还原，改为对拍时间轴对齐，且清单显式列出。**

## 1. 结论先说

- 默认行为不变：`replay` 不传新开关时，首分歧仍是绝对帧号口径，`--frames 480 --start 28` 实测 **f467 `$0405` 5B**（emu 0x00 / rust 0x40）。
- 新增显式开关 `--suppress-boot-phase`（默认关）：把「首个 GameEngine 之前的 boot/FC 边界分歧」按 #463 §2 P1–P3 归为加载-掉帧相位，**移出首分歧判定**，但逐条写进报告 `suppressed_phases`（帧、字段、两侧字节、依据），不静默跳过。
- 吸收窗右端用 `--boot-window-end N` 显式给出；不传时尝试用「首个 `$0451=0x80` 事件锚」自动取，取不到则吸收为空并如实标注（不猜、不静默）。
- 新增报告时间轴口径 `--align {frames,updates,execution}`：只改**报告读数口径**，判等面（40 字节 `$0400-$04FF`）与首分歧判定逻辑不变；`execution` 额外报 `boot_prefix_offset` 平移后的首分歧帧号。

## 2. 实测（2026-12-09，HEAD）

命令：

```bash
# 默认（读数不变）
python3 tools/tas_replay_diff.py replay --inputlog movies/lordtom-metroid-100p.inputlog \
  --frames 480 --emu fceux --start 28 --out /tmp/r464e --allow-rust-missing
# 显式吸收 boot 相位（窗 [1,470]）
python3 tools/tas_replay_diff.py replay --inputlog movies/lordtom-metroid-100p.inputlog \
  --frames 480 --emu fceux --start 28 --out /tmp/r464d --allow-rust-missing \
  --suppress-boot-phase --boot-window-end 470
```

| 口径 | 首分歧 | 分歧帧 | 吸收项 |
|---|---|---|---|
| 默认（frames） | f467 `$0405` 5B（emu 00 / rust 40） | 12/480 | — |
| `--suppress-boot-phase --boot-window-end 470` | **f471 `$0441` 1B**（emu BC / rust BD） | 12/480（含吸收） | f467/f468/f469/f470 逐字段列出 |
| 同命令第二次 | **f471 `$0441` 1B** | 12/480 | `suppressed_phases` 与首分歧逐字节相等（确定性） |

吸收清单示例（f467）：`$0405 00/40`、`$0425 00/40`、`$0445 00/42`、`$0455 00/1A`、`$0459 01/00`；依据写「#463 §2 P1–P3；吸收窗 [1,470]」。这些正是 #463 P1 登记的整组 slot 帧相位差。

## 3. 时间轴口径

- `--align frames`（默认）：绝对帧号，与 `tas_firstdiv_guard`/expectations 登记一致。
- `--align updates`：等价于 `--axis updates`（只比输入变化帧），说明见 #150 设计。
- `--align execution`：仍按逐帧判等，但报告附加「事件轴首分歧」——用首个 `$0451=0x80` 算出的 `boot_prefix_offset` 把帧号平移后再报；锚不可得时如实写 `None`，不虚构偏移。

## 4. 已知边界

1. **本次电影（lordtom 100%）在 480 帧窗口内没有 `$0451=0x80` 事件**：实测 `$0451` 在 f464 起为 `0x5C` 并递增（f467 emu 0x5C / rust 0x5C），与 #463 P1 写的「f468 从 0 变 128」不是同一段电影/窗口的读数。因此自动锚取不到，吸收窗必须显式给 `--boot-window-end`；报告会写 `boot_prefix_offset = None`，不伪造。
2. 吸收窗是**调用方断言**，不是工具自动判定：给大了会把窗内真实逻辑差一并吸收。窗口值应来自 #463 事件锚（首 GE / 首个 `$0451` 写）的实测，并写进报告。默认关，避免误吸收。
3. 只覆盖 `$0400-$04FF` 判等面内的分歧；判等面本身未改（仍 40 字节页面 sha 逐帧比）。
4. `suppressed_phases` 只列**被吸收**的帧；窗口外的分歧仍是首分歧/分歧帧，不被吞。

## 5. 复现与门禁

```bash
python3 -m pytest tools/tests/test_tas_suppressed_phases.py -q     # 5 passed
python3 tools/tas_replay_diff.py replay ... --suppress-boot-phase --boot-window-end 470
python3 gates/cli.py check                                        # PASS25/0/3/1
git diff --stat HEAD -- crates/                                   # 期望空
```
