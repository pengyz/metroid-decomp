# f469 `$0451` 1B 预定位：与 f468 是否独立机制（#448）

> 任务：`#448`，owner 拆骨。写面：本文件；`crates/` 零改动。
> 基线分两层：**#441/#442 基线**（代码 `c99b29e3`，HEAD `1a8730fb`）与**当前 HEAD** `3d511957`。
> 全文只读；不实现 #443 的 FC 修复。

## §0 结论

1. **`$0451` 语义**：`$0400` 起第 5 个 16B 敌槽（slot5）的 `Ens.0.x`——X 坐标。slot5 在 Brinstar 为 `EnsExtra.type=05`、`status=02`，即 **Crawler / Zoomer**（`crates/legacy-core/src/enemy/ai_table.rs` 的 BRINSTAR 表 05 项）。
2. **#441 基线读数**：f468 `$0451` 两侧 **5C/5C**；f469 **5C/5D**（FCEUX/Rust），f470 5D/5E。X 在 f468 已经分岔，数值到 f469 才显形。
3. **判定：不是独立机制。** `$0451` 的 1px 由 Crawler 的**移动节流**产生：`CrawlerAIRoutine` 先调 `CrawlerAIRoutine_ShouldCrawlerMove`（`07:F852`），返回 `(slot>>3 + FrameCount)>>1`，`&3==0` 的帧整帧不移动。slot5 的 `slot>>3=0`，故判据只剩 `(FrameCount>>1)&3`。f468 时：
   - FCEUX `FrameCount=185` ⇒ `(185>>1)&3 = 0` ⇒ **停**；
   - Rust `FrameCount=196` ⇒ `(196>>1)&3 = 2` ⇒ **走**。
   于是 f468→f469 Rust 的 X 加 1、FCEUX 不动；f469 的 `5C/5D` 是 f468 的 FC 相位差**在同一判据上的下游结果**，不是第二套物理/相机机制。
4. **推翻 #441 的预测**：`docs/findings/tas-divergence-f468.md` §0.6/§5 预测“修 f468 后下一处首分歧是 f469 `$0451` 1B”。按本卡判据，FC 对齐到 185 后 f468 两侧都应触发 `&3==0` 停帧，f469 X 应同为 5C，**该 1B 应随 f468 一起消失**；不会成为下一处首分歧。本条按日期推翻，原文保留。
5. **可证伪预测**：只把首 GameEngine 的 FC 相位对齐到 FCEUX（f468 帧末 185、写入时读 184），则 f468 `$0405` 8B 与 f469 `$0451` **都为 0B**；若 f469 仍为 5C/5D，则“同一 FC 门控”被否证。对照判据见 §5。
6. **卡面前提在当前 HEAD 已变**：当前 HEAD `3d511957` 的 2400 帧首分歧是 **f467 `$0405` 5B**（不是 f468 8B），`$0451` 首差在 **f468**（5C/5D），f469 还多出 `$0441` 1B。原因是 #442 基线到当前 HEAD 之间 `crates/legacy-core/src/frame/` 有改动（5 文件，见 §1.3），首 GE 前移一拍；不把这些读数混用。

## §1 复现与工件

### 1.1 #441/#442 基线（用于回答本卡问题）

```bash
# FCEUX-wine 2.2.3 全片 dump（#442）
python3 /tmp/f442/probe442.lua   # 产物 /tmp/f442/rams.bin
# Rust 全片状态（#442）
cargo run -q -p game-oracle --bin rust_screenshot -- --schedule /tmp/f442/full.sched \
  --state-out /tmp/f442/rustfull_lag.state.jsonl
```

| 工件 | 值 |
|---|---|
| `/tmp/f442/rams.bin` | 251289600 B = 122700 帧 × 2048 B；sha256 `2381357057a56194a8c27476797a12516fba14b3c0b5b11aea96f888717b0df1` |
| `rams.bin` 地址口径 | 每帧页 `$0000-$07FF`，地址即字节下标 |
| Rust 状态口径 | `w.zp`=`$0000-$01FF`；`w.iram`=`$0100-$0EFF`，故 **`$0400` = `iram[0x300]`**（#441 已钉）；`w.wram`=`$6000-$9FFF` |
| #441 报告 | `analysis/verify/441/tas4000s28/report.json`，f468 `$0405` 8B |

### 1.2 当前 HEAD（用于核对卡面前提）

```bash
cd /tmp/w448   # git worktree add --detach /tmp/w448 3d511957
python3 tools/parity.py tas --frames 2400 --start 28 --json-out /tmp/w448/tas2400.json
```

- `/tmp/w448/tas2400.json` sha256 `b9428e3f87472281c9a4097af63e66a17f9f99c8245be0d32a2d0f8a1c52d1b3`，`rc=0`、`deterministic=true`、`compared=2362`、`diverge_frames=1917`。
- 首分歧：`{frame:467, field:"$0405", offset:5, emu:0, rust:64, diff_bytes:5}`。
- 持久化小窗 `/tmp/r448`（600 帧，`report.json` sha256 `c4927d5626f825ed20ee870942f8edf82cf247a3ed7e264ef6f67b0c70e610aa`）用于逐字节抽表。
- `/tmp/w448` 是 HEAD 的干净 wt：`git status` 只有我们为了跑测链接的 `assets/target/tools/mesen2` 与输出，`crates/` 无本地改动。

### 1.3 当前 HEAD 与 #442 基线差

```text
git diff --stat c99b29e3..3d511957 -- crates/
 crates/legacy-core/src/frame/boot.rs   |   4 +-
 crates/legacy-core/src/frame/memory.rs |  20 +++
 crates/legacy-core/src/frame/nmi.rs    | 122 ++++++-------
 crates/legacy-core/src/frame/tests.rs  | 245 ++++++++++++-------------
 crates/legacy-core/src/frame/tick.rs   | 188 +++++++++++----------------
 5 files changed, 308 insertions(+), 271 deletions(-)
```

本卡只记录“首分歧前移一拍”这一观测；具体归因属 frame 重构卡，不在此下结论。

## §2 `$0451` 语义：slot5、Crawler、X

### 2.1 槽号与字段

`crates/legacy-core/src/memmap/object_slot_face.rs:88-110` 的 `En` 偏移：

| 字段 | 偏移 | slot5 地址 |
|---|---|---|
| `Ens.0.y` | +0 | `$0450` |
| `Ens.0.x` | **+1** | **`$0451`** |
| `Ens.0.speedY` | +2 | `$0452` |
| `Ens.0.speedX` | +3 | `$0453` |
| `Ens.0.isHit` | +4 | `$0454` |
| `Ens.0.data05` | +5 | `$0455` |
| `Ens.0.data06` | +6 | `$0456` |
| `Ens.0.speedSubPixelX` | +7 | `$0457` |

`$0451` 就是 `EnemySlot` 的 X 字节，不是 `EnsExtra` 的 status/type。

### 2.2 slot5 是 Crawler

`/tmp/f442` 的 f469 Rust `wram` 实测：

```text
slot5 Ens 16B: 28 5D 00 00 00 5A 00 00 00 00 00 02 00 01 00 00
             y=28  x=5D  speedY=00 speedX=00 isHit=00 data05=5A ... movementIndex=02? data0A=00
slot5 Extra 16B: 02 08 08 58 07 35 36 00 ... 00 05 00
                 status=02 ACTIVE, type=05
```

`crates/legacy-core/src/enemy/ai_table.rs` 的 Brinstar 表：`05 => Crawler`（asm 注释 `05 - Zoomer (crawler)`，`prg1_brinstar.asm:164`）。

### 2.3 `$0450-$0457` 邻域表（#441 基线）

值来自 `/tmp/f442/rams.bin` 与 `/tmp/f442/rustfull_lag.state.jsonl`（`$400`=iram[0x300]）；FCEUX / Rust：

| 地址 | 字段 | f468 | f469 |
|---|---|---|---|
| `$0450` | slot5 Y | 28 / 28 | 28 / 28 |
| **`$0451`** | **slot5 X** | **5C / 5C** | **5C / 5D** |
| `$0452` | slot5 speedY | 00 / 00 | 00 / 00 |
| `$0453` | slot5 speedX | 00 / 00 | 00 / 00 |
| `$0454` | slot5 isHit | 00 / 00 | 00 / 00 |
| `$0455` | slot5 data05 | 42 / 1A | 1A / 5A |
| `$0456` | slot5 data06 | 00 / 00 | 00 / 00 |
| `$0457` | slot5 speedSubPixelX | 00 / 00 | 00 / 00 |

`status=02`、`type=05` 两帧不变。f468 的 `$0455` 反相属 #441 已定界的 `data05.bit6`；f469 的 `$0455` 继续被同一 FC 相位影响，不单独归因。

## §3 写链：位置写点与 FC 门控

### 3.1 位置写点（X 字节）

Crawler 的 AI 只改速度/朝向，位置由通用移动落盘：

```asm
; prg7_engine.asm:12030
EnemyBGCollideOrApplySpeed: ; 07:FA1E
    ...
    lda Ens.0.speedX,x      ; 12051
    sta Temp05_SpeedX
    lda Ens.0.speedY,x
    sta Temp04_SpeedY
@applySpeed:                 ; 07:FA41
    jsr StoreEnemyPositionToTemp
    jsr ApplySpeedToPosition ; 07:FD8F
    bcc RemoveEnemy

LoadEnemyPositionFromTemp:   ; 07:FA49
    lda Temp08_PositionY
    sta Ens.0.y,x            ; 12064
    lda Temp09_PositionX
    sta Ens.0.x,x            ; 07:FA52，X 唯一通用落盘点
```

- 本路径的 X 写点：**`07:FA52`（`sta Ens.0.x,x`）**，只在 `ApplySpeedToPosition` 返回成功时到达；X 速度为 0 时 `ApplySpeedToPosition` 走 `@exit_success` 不改位置。
- **不是** `07:F3AA`。`F3AA` 只写 `$0405/$0415/...` 的 `data05.bit6`，与 `$0451` 是两个写点。

### 3.2 移动节流（真正的上游门）

```asm
; prg7_engine.asm:11689
CrawlerAIRoutine_ShouldCrawlerMove: ; 07:F852
    txa
    lsr
    lsr
    lsr          ; A = slot>>3
    adc FrameCount
    lsr          ; A = (slot>>3 + FC)>>1
    rts
```

```asm
; enemies/crawler.asm:2-6
CrawlerAIRoutine_{AREA}: ; 01:9A4C ...
    jsr CommonJump_CrawlerAIRoutine_ShouldCrawlerMove
    and #$03
    beq @exit    ; bits0-1 == 0 ⇒ 本帧不移动
```

slot5：`slot>>3=0`，所以每 8 帧有 2 帧（`(FC>>1)&3==0`）整帧停。Crawler 另有拐角检查会再次调移动例程（`CrawlerOutsideCornerCheck`），但在本窗口 f466–f470 未触发。

### 3.3 读写次数（静态）

`grep -RIn 'Ens\.0\.x' refs/m1disasm/SRC`：共 35 条代码行 = **读 21 / 写 14**（另有 4 行纯注释不计）。分类脚本按行首 opcode：`lda/ldy/cmp/adc/sbc` 为读，`sta/inc/dec` 为写。14 个写点中与 slot5 本路径直接相关的是 `07:FA52`；其余是 `SpawnEnProjectile`、Metroid/Kraid、Tourian 等专用写点。运行期该槽在移动帧只走一次 `07:FA52`，停帧 0 次；因此“FCEUX 少 1”不是少写一次，而是 f468 这一帧被判停。

## §4 同机制判定

### 4.1 帧对帧证据

| 帧 | FCEUX FC | Rust FC | `(FC>>1)&3==0`（停） | FCEUX X5 | Rust X5 |
|---|---|---|---|---|---|
| f466 | 183 | 194 | 否 / 否 | 5C | 5C |
| f467 | 184 | 195 | **是** / 否 | 5C | 5C |
| f468 | **185** | **196** | **是** / 否 | 5C | 5C |
| f469 | 186 | 197 | 否 / 否 | 5C | **5D** |
| f470 | 187 | 198 | 否 / 否 | 5D | 5E |

- f468 的状态值仍同为 5C，但两边的**下一帧移动决定**已经不同：FCEUX 停、Rust 走；f469 的 Rust 5D 就是这次“走”的结果。
- 若 FC 对齐（Rust f468=185），f468 也会判停，f469 X 保持 5C；f469 两边 FC=186，都判走，f470 同步到 5D。这不是相关，而是同一表达式的确定性结果。

### 4.2 为什么不是“数据 05 位直接改 X”

`$0455` 在 f468 反相、`$0451` 在 f469 才差 1px，两者不是同一帧同步翻转；`data05.bit6` 由 `07:F3AA` 写，X 由 `07:FA52` 写。它们的共同上游是 `FrameCount`：一个进 `bit6` 公式，一个进 Crawler 节流公式。故结论是“**同一 FC 相位、两个写点**”，不是“同一写点”。

### 4.3 当前 HEAD 的同一现象（前移一拍）

当前 HEAD `3d511957`，600 帧持久化窗口：

| 帧 | diff（FCEUX / Rust，页 `$0400-$04FF`） |
|---|---|
| f466 | 0B |
| f467 | `$0405=00/40`、`$0425=00/40`、`$0445=00/42`、`$0455=00/1A`、`$0459=01/00`（5B） |
| f468 | `$0451=5C/5D`、`$0455=42/5A`、`$0459=01/00`（3B） |
| f469 | `$0441=BC/BD`、`$0451=5C/5E`（2B） |

`$0451` 首差从 #441 基线的 f469 前移到当前 HEAD 的 f468，与首 GE/FC 前移一拍一致；slots4/5 都是 Crawler，f469 两条 X 同时差，符合“同一 FC 门控、两个槽共享公式”。

## §5 可证伪预测与判据

**预测**（只改首 GameEngine FC 相位，使 f468 写入时读 184、帧末 185；不改 `F3AA`/Crawler 公式/帧号）：

1. f468 `$0405` 8B 全消失（#441 预测沿用）。
2. **f469 `$0451` 也消失**（FCEUX 5C / Rust 5C）；f469 页应 0B，不会出现 5C/5D。
3. slots4/5 的 X 在 f468–f469 同步，f470 都为 5D。
4. 若实现只把 `$0405` 写值强行清掉而未对齐 FC，则 f469 仍会差 1px——这是本卡判据的反面。

**判据命令**（实现卡落地后）：

```bash
python3 tools/tas_replay_diff.py replay \
  --inputlog movies/lordtom-metroid-100p.inputlog \
  --frames 2400 --start 28 --out /tmp/f469fix --allow-rust-missing
python3 - <<'PY'
import json
r=json.load(open('/tmp/f469fix/report.json'))
print(r['compare']['first_divergence'])
PY
```

- 预期 `first_divergence` 不再是 f468/f469 的 `$0405`/`$0451`；若仍报 f469 `$0451` 且值 5C/5D，预测否证。
- 本卡不改判据、不调阈值、不写 `crates/`。

## §6 边界与遗留

- 只写本文件；`crates/` 零改动；`check` 见 §7。
- 本卡未解释 `$0441`（slot4 X）在更晚帧的独立残差；它同属 Crawler，但独立于本窗口。
- 当前 HEAD 与 #441 基线的首分歧帧不同，本卡不把两者混为一个读数；修复与验收以哪一层为基线由 PMO/实现卡指定。
- `$0451` 的 1px 不是相机/物理积分误差：`speedX=0`、`speedSubPixelX=0`，位置只在 Crawler 节流窗内步进。
- 数据源含 `/tmp` 工件；§2/§4 表可直接由 §1 命令重放。`/tmp` 清理后需重跑 FCEUX 全片或 600 帧小窗。

## §7 门禁

```text
python3 gates/cli.py check
SUMMARY: PASS=25 FAIL=0 SKIP=3 TOLERATED=1
CHECK: PASS
```

（命令输出以提交时实跑为准；本卡不新增门禁，不放宽阈值。）
