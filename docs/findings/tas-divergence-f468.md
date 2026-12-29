# f468 `$0405` 8B 首分歧定界（round 21b）

> 任务：`#441`。基线 HEAD：`1a8730fb`（代码 `c99b29e3`，含 #439）。
> 写面：本文件 + `analysis/verify/442/`；`crates/` 零改动。
> 上游基线：`#440`（`docs/findings/tas-round21.md` 附录 21b）。

## §0 结论

1. **复现**：4000 帧 post-boot（`--start 28`）首分歧 **f468 `$0405` 8B**（FCEUX `0x00` / Rust `0x40`）。
2. **语义**：`$0405-$0455`（步长16）是 6 个 `Ens` 槽的 `data05`；`$0459` 是 `Ens.5.delay`。该 8B 中 4B 是 `data05.bit6` 纯反相（槽0–3），另外 4B 是槽4/5 的 `data05`（低6位+bit6）与 `delay` 互换；**不是单一“bit6 错”**。
3. **写者**：ROM 唯一写点是 `UpdateEnemy_UpdateEnData05Bit6`（`bank07:F3AA`），由 `UpdateEnemy` 在 `bank07:F35F` 对每个未跳过槽调用一次；`$2D` 的唯一架构自增是 `bank07:C0C5`，在 `F345` 之后。Rust 对应 `crates/legacy-core/src/enemy/slot_cycle.rs:172-176`（写 `data05`），`framework.rs:721-746`（Resting/Active 的低位/`delay` 分支）。
4. **根因（A 级数值，B 级归因）**：f468 两边 `data05.bit6` 取反，因为 `bit6=((X>>4)^FC)&1` 而两边 `F345` 读到的 `FC` 奇偶相反：
   - FCEUX f468 帧末 `$2D=0xB9(185)`；`F345` 在本拍 `INC` 之前读 **184（偶）**。
   - Rust f468 帧末 `$2D=0xC4(196)`；`F345` 读 **195（奇）**。
   - 差11是 boot 迭代相位（#439 已把 boot 等待从12降到3，但首 GE 的 FC 仍是 +11）。**不是 F3AA 公式错**；公式与 ROM 逐字节同形。
5. **f468 全部差异只有这8B**；f469/f470 各7B，包含同一 `bit6` 反相 + `$0451` 1px。没有“被后续覆盖”的同帧差。
6. **可证伪预测**：只把首 GE 的 FC 相位对齐到 FCEUX（读184偶）后，**f468 应 0B**；下一处分歧应是 **f469 `$0451` 1B**（X 5C/5D）。若修后 f468 仍非0，或 f469 除 `$0451` 外还有 `$0445/$0455` 等，则“FC 相位是唯一根因”被否证。

## §1 复现命令与工件

```bash
cd /home/peng/workspace/metroid-decomp
python3 tools/tas_replay_diff.py replay \
  --inputlog movies/lordtom-metroid-100p.inputlog \
  --frames 4000 --start 28 \
  --out /tmp/r440/tas4000s28 \
  --allow-rust-missing --lag-oracle /tmp/lag286.json
```

| 工件 | 值 |
|---|---|
| `report.json` | `analysis/verify/441/tas4000s28/report.json`，sha `8546b69c…` |
| emu 页 | `report` 同目录 `emu-traces/frames.jsonl`（FCEUX，`w.ens`=256B） |
| Rust 状态 | 同目录 `rust.state.jsonl`（`w.iram`，`$0400`=下标0x300） |
| f468 首分歧 | `frame=468, field=$0405, offset=5, emu=0, rust=64, diff_bytes=8` |

FCEUX 侧独立 dump（全片）`analysis/verify/315/full/rams120540.bin`（sha `4270e29f…`）：f468 `$2D=0xB9`、`$1E=03`、`$0405=00`；f467 `$2D=0xB8`、`$0405=00`。

## §2 `$0405` 语义与写点

### 2.1 字段

`crates/legacy-core/src/memmap/object_slot_face.rs:88-110` 的 `ens` 偏移（单测钉住）：

| 字段 | 偏移 | 地址（slot0） |
|---|---|---|
| `Ens.0.data05` | +5 | `$0405` |
| `Ens.0.data06` | +6 | `$0406`（一字节三名，**不是 bit6 相位**） |
| `Ens.0.delay` | +9 | `$0409` |
| `Ens.5.data05` | +0x55 | `$0455` |
| `Ens.5.delay` | +0x59 | `$0459` |

`data05` 位义（`object_slot_face.rs:97` 注释）：bit0 朝向、bit1 可见、bit2 上下朝向、bit3 休止可激活、bit4 阈值内、bit5 触发休止、**bit6 每帧翻转（30FPS 分频）**、bit7 与 bit2 组合朝向。

### 2.2 ROM 写者（A）

`refs/m1disasm/SRC/prg7_engine.asm`：

- `UpdateEnemy` `07:F351` 扫描槽 → `07:F35F JSR F3AA`（`:107892`）。
- `UpdateEnemy_UpdateEnData05Bit6` `07:F3AA`（`:107927-107938`）：

```
F3AA  LDA $405,X    ; 旧 data05
F3AD  ASL / F3AE ROL / F3AF TAY
F3B0  TXA
F3B1  JSR sub_C2BF ; X>>4（C2BF 为 4×LSR）
F3B4  EOR $2D      ; FC（本拍 INC 之前）
F3B6  LSR
F3B7  TYA
F3B8  ROR / F3B9 ROR
F3BA  STA $405,X   ; 写回
```

⇒ `data05.bit6 = ((X>>4) ^ FC) & 1`；`$0405/0415/.../0455` 每帧每槽最多写一次。

- `$2D` 自增：`MainLoop` `07:C0C5 INC $2D`（`:100226`）在 `F345`/`F3AA` 之后；故 `F3AA` 读的是**本拍自增前**的 FC。

### 2.3 Rust 写者

- `crates/legacy-core/src/enemy/slot_cycle.rs:172-176`：`let parity=((x>>4)^mem.frame_count())&1; … mem.write_ram(0x0400+x+5, nd)`；`frame_count()` 是 `$2D`。
- `crates/legacy-core/src/enemy/framework.rs:721-746`：`enemy_resting` 用 `data05.bit6` 决定是否清 jump/movement/data0A、ForceSpeed、阈值、动画、`try_becoming_active`；`enemy_active` 用 bit6 决定是否走 bit5→`delay←EnemyInitDelayTbl`/`dec_status`。
⇒ 槽4/5 的 `$0445/$0455`（`1A↔42`）与 `$0449/$0459`（`0↔1`）是**bit6 选不同分支后**的低位/延迟结果，不是第二套公式。

## §3 f468 全部逐字节差

`analysis/verify/442/f468_page_diff.tsv`（脚本 `extract.py`）：

| 字段 | 语义 | FCEUX | Rust |
|---|---|---|---|
| `$0405` | Ens0.data05 | 00 | 40 |
| `$0415` | Ens1.data05 | 40 | 00 |
| `$0425` | Ens2.data05 | 00 | 40 |
| `$0435` | Ens3.data05 | 40 | 00 |
| `$0445` | Ens4.data05 | 1A | 42 |
| `$0449` | Ens4.delay | 00 | 01 |
| `$0455` | Ens5.data05 | 42 | 1A |
| `$0459` | Ens5.delay | 01 | 00 |

f468 `$0400-$04FF` 全页比较：**只有这8B**（其余248B相同）。f469 7B，f470 7B；`$0451` 1px 是另一层（见 §0.6）。

## §4 FC 相位证据

| 帧 | FCEUX 帧末 `$2D` | FCEUX `F345` 读 | Rust 帧末 `$2D` | Rust `F345` 读 | 结果 |
|---|---|---|---|---|---|
| f467 | 0xB8 (184) | —（F345 未跑？） | 0xC3 (195) | 195 | 页相同 |
| f468 | 0xB9 (185) | **184（偶）** | 0xC4 (196) | **195（奇）** | bit6 反相 |
| f469 | 0xBA (186) | 185（奇） | 0xC5 (197) | 196（偶） | 继续反相 |

FCEUX f467 帧末已 MR=3，但首 `F345` 在 f468（`analysis/verify/343/fceux_boot_frames.tsv`：f467 无 GameEngine，f468 首次）；Rust f467 已首次 F345、f468 第二次。`#439` 把 boot 等待从12降到3，但首 GE 相对 FCEUX 仍早，FC 相位差11。

**这不是“写晚一帧”**：两边都在本拍 `F345→F3AA` 写；差在写入时读到的 FC 奇偶。

## §5 可证伪预测与最小验证

建议修复方向（不在本卡改代码）：把首 GameEngine 的 FC 相位对齐（使 f468 的 `F345` 读 184 偶），不改 `F3AA` 公式/槽序/帧号。

预测：

1. 修后 f468 页 **0B**（8B 全部消失）。
2. 下一处分歧 **f469 `$0451` 1B**（FCEUX 5C / Rust 5D）；`$0405/$0415/$0425/$0435/$0445/$0455` 不再差。
3. 若 f468 仍有差，或 f469 除 `$0451` 外还有 `$0445/$0455/$0459`，则“FC 相位是唯一根因”否证，需重新定界槽4/5 低6位。
4. L4 不应变化（172/22/150/0）；TAS 4000 帧首分歧应 ≥f469。

否证判据（命令）：修后跑

```bash
python3 tools/tas_replay_diff.py replay --inputlog movies/lordtom-metroid-100p.inputlog \
  --frames 4000 --start 28 --out /tmp/f468fix --allow-rust-missing --lag-oracle /tmp/lag286.json
```

读 `report.compare.first_divergence`：应为 f469/`$0451`/1B；否则预测失效。

## §6 边界

- 本卡只定界，不改 `crates/`、不改判据、不调阈值。
- 全片首分歧（`#440`）是 f1861 `$0401`；f468 是“4000 帧 post-boot 首分歧”，两者不是同一窗口。
- `$0451` 1px 的根因未在本卡展开（属相机/物理相位层）；本卡只预测它将成为下一处。
- 数据源包含 `/tmp` 长跑工件（4000 帧）；关键页差已抽成 `analysis/verify/442/` 的 TSV/JSON，可脱离 /tmp 复核。
