# #413 fceux_capture fixture 值解析修复与 gen3 重采

**日期**：2026-12-05
**范围**：`tools/fceux_capture.py` 一行解析 + `shots_fceux/gen3/` 两 case 重采
**边界**：不改 `crates/`、`cases/`、gen1/gen2；只处理 `case-elev-norf-room-load` 与 `case-elev-norfair-transition`。

## 0. 结论

- `tools/fceux_capture.py:122-127` 把 fixture 的 **值** 按“含字母才十六进制、纯数字走十进制”解析；case DSL 与 Rust `.sched` 的 fixture 值统一是十六进制。于是 `74/83/80/23` 被写成 `0x4A/0x53/0x50/0x17`，不是 `0x74/0x83/0x80/0x23`。
- 受影响的是电梯两 case 的 Samus 摆位/状态 fixture（`$032D/$032E/$0323/$030D`），导致 FCEUX 参考里的电梯状态与 Rust 不同；修复后两 case 的 f1300 从 **14062px** 降到 **230px**。
- 修复只改解析一行（`int(str(value), 16)`），不碰生成器其余逻辑；gen3 为新目录，不覆盖 gen1/gen2。

## 1. Bug 复算

`cases/case-elev-norf-room-load.txt` 的 fixture 值：

| 地址 | DSL 值 | 旧解析（十进制） | 正确（十六进制） |
|---|---|---|---|
| `$032D` | `83` | 0x53 (83) | **0x83 (131)** |
| `$032E` | `80` | 0x50 (80) | **0x80 (128)** |
| `$0323` | `23` | 0x17 (23) | **0x23 (35)** |
| `$030D` | `74` | 0x4A (74) | **0x74 (116)** |

同 case 的 `0320 01`、`032F 01` 数值相同、不受影响；带字母的值（如 `032f` 的地址）本来就按十六进制走。也就是说，旧逻辑只错“纯数字值”，恰好覆盖这组摆位值。

修复前 `tools/fceux_capture.py`：

```python
v = int(str(e["value"]), 16) if all(ch in "0123456789abcdefABCDEF" for ch in str(e["value"])) and \
    not str(e["value"]).isdigit() else int(e["value"])
```

修复后：

```python
# case DSL 的 fixture 值统一是十六进制；纯数字（如 74/83/80/23）不能走十进制。
v = int(str(e["value"]), 16)
```

`git diff -- tools/fceux_capture.py` 只有这 2 行替换（1 行逻辑 + 1 行注释）。

## 2. 重采命令

```bash
cd /home/peng/workspace/metroid-decomp
python3 tools/fceux_capture.py capture \
  --case cases/case-elev-norf-room-load.txt \
  --out shots_fceux/gen3/case-elev-norf-room-load \
  --fceux analysis/fceux223-win/fceux.exe
python3 tools/fceux_capture.py capture \
  --case cases/case-elev-norfair-transition.txt \
  --out shots_fceux/gen3/case-elev-norfair-transition \
  --fceux analysis/fceux223-win/fceux.exe
```

两个 capture 各 rc0，共 22 张 PNG。gen3 目录是**扁平**参考面（PNG + `<case>.l4prov.json` + capture.lua + ram.txt + `matrix.json` + `SHA256SUMS`），与 gen1 的消费方式一致。

## 3. gen3 产物

- `shots_fceux/gen3/matrix.json`：`schema=l4-fceux-gen3`、`generation=gen3`；2 case / 22 cells；`match=2`、`diff=20`、`blocked=19`（只有这两个 case 的参考图；其他 case 不在 gen3）。
- 每个 `.l4prov.json` 带 `schema=3`、`side=emu`、`oracle=fceux-2.2.3`、`fceux_sha256=6d5129bb…013d`、`rom_sha256=e6e6b701…b6`、`case`、`scenario_sha256`、`input_schedule_sha256`、`capture_api=gui.savescreenshotas`、`frames`、`artifacts`、`generation=gen3`。
- `shots_fceux/gen3/SHA256SUMS` 29 行（22 PNG + 2 l4prov + 2 lua + 2 ram + matrix）。

`report-only --gate l4-reference-provenance --ref-dir shots_fceux/gen3`：

```text
[REPORT-ONLY PASS] l4-reference-provenance ... cases=2 cells=22 prov=2 png=22
missing_fields=0 sha_mismatch=0 orphan=0 matrix_prov_mismatch=0
```

## 4. f1300 复跑读数

同一 `l4_fceux_judge.judge()`、同一 Rust 截图、只换参考目录：

| 参考 | case | f1300 diff |
|---|---|---|
| gen1（旧参考，错误 fixture） | `case-elev-norf-room-load` | 14062px |
| gen1 | `case-elev-norfair-transition` | 14062px |
| gen3（修复后参考） | `case-elev-norf-room-load` | **230px** |
| gen3 | `case-elev-norfair-transition` | **230px** |

命令：

```bash
python3 tools/l4_fceux_judge.py --ref-dir shots_fceux/gen1 --out /tmp/gen1-f1300.json
python3 tools/l4_fceux_judge.py --ref-dir shots_fceux/gen3 --out /tmp/gen3-f1300.json
```

`/tmp/gen3-f1300.json` 中两格 `diff_pixels=230`，状态 `diff`；`diff_only_clip_band=false`，窗口仍是 224 行共同可见区，`uncompared_rows=16`。

剩余 230px 不归本卡：它是 #410 已定界的“f1207 `$0320` 6/7 一帧相位 + `$030D` 3px 落点”，本卡只负责把参考从 14062 修正到 230；不要再通过改解析/参考图去抹掉这 230。

## 5. 边界与未覆盖

- 只改 `tools/fceux_capture.py` 的两行（解析 + 注释）、新增 `shots_fceux/gen3/`、新增本文档；`crates/`、`cases/`、`tools/` 其他文件零改动。
- gen3 只重采电梯两 case，**不是**全量 172 格新参考；其他 case 仍在 gen1/gen2，判据需要显式 `--ref-dir` 选世代。
- 230px 的进一步下降需要改 `elevator.rs` 的状态推进/落点，不在本卡写面。
- 门禁：`python3 gates/cli.py check` → PASS=25 / FAIL=0 / SKIP=3 / TOLERATED=1。

## 6. 复跑 checklist

1. `git diff -- tools/fceux_capture.py` 只有解析一行 + 注释。
2. 两个 capture 命令 rc0，`ls shots_fceux/gen3/*.png | wc -l` = 22。
3. `python3 gates/cli.py report-only --gate l4-reference-provenance --ref-dir shots_fceux/gen3` → PASS。
4. `python3 tools/l4_fceux_judge.py --ref-dir shots_fceux/gen3 --out /tmp/gen3-f1300.json` → 两 case f1300=230。
5. `python3 gates/cli.py check` → PASS25。
