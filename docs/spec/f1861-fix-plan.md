# f1861 首分歧定界：一次世界更新停拍，不是 InitEnemyMotion 的 y 相位

- 任务：#177（tsk_01M8FD3ESAJQ7QHG89YH90）
- 基线：HEAD `0ee5c851`（含 #176 `6a089299`）
- 结论日期：2026-11-28

## 0. 结论

1. **f1861 是 emu 侧一次 `UpdateWorld` 停拍（lag），不是 Crawler/InitEnemyMotion 的相位。** 证据：`analysis/tas-100` 之外的本次 replay 中，emu 的 `$0400-$04FF` 在 f1860 与 f1861 **逐字节完全相同**（0 差）；Rust 在 f1861 照常更新，于是六槽 `data05` 的 bit6 从这一帧起持续反相（至少到后续帧，未声称永久，见 §2 末）。
2. `$0401`=`Ens.0.y` 的 1 像素差是停拍的**级联**：漏掉一次更新后，Y 的 30 FPS 节拍错开，随后靠门控每 2 帧自愈；8 B 差=槽0 的 `Y/data05` + 槽2/3 的 `Y/data05` + 槽4/5 的 `data05`，全部由同一次停拍引起。
3. 卡面写的 `InitEnemyMotion 07:F81A-07:F839` 不是本帧的写点：该段在**敌人由 Resting 变 Active 时**执行（`@becomeActive`）；f1860 时槽0–3 的 EnsExtra.status **已经是 2（Active）**（Rust wram 直接读数；emu 侧由 f1860==f1861 整页静止推得状态未变，见下），本帧没有任何 status 1→2 的转换。`$0401` 的写点分两类：**每帧移动写点** `07:FA49 LoadEnemyPositionFromTemp`（`prg7_engine.asm:12063-12064`，经 `@applySpeed 07:FA41` 的 `StoreEnemyPositionToTemp → ApplySpeedToPosition`）与**生成/传送写点** `07:EB4D LEB4D`（`prg7_engine.asm:8941`）；本帧两条都没走（整页静止），所以差的根因仍不是 F81A。
4. 当前 Rust 已有每帧工作量计费（`frame/tick.rs:730-756 account_iteration_work`，`work>FRAME_CYCLES ⇒ iter_bogged(1)`），但它在 f1860 只算出 `18000 + 4×300 = 19200 < 29780`，预测不掉帧；说明**当前权重表低估了这一帧的真实工作量**。这是「计费标定」问题，不是 Crawler 位移逻辑问题。

## 1. 复现

```bash
git rev-parse --short HEAD   # 0ee5c851
python3 tools/tas_replay_diff.py replay \
  --inputlog movies/lordtom-metroid-100p.inputlog \
  --frames 2400 --out /tmp/r177 --allow-rust-missing
# report: {"frame":1861,"field":"$0401","offset":1,"emu":110,"rust":109,"diff_bytes":8}
```

`coverage.rust_missing` 含 `[1572,1573,1574]` 等；比较帧 2368，首分歧前 1860 帧全等。

## 2. 逐帧值与「整帧停拍」证据

`$0400-$04FF` 逐字节比（脚本：读 emu `frames.jsonl` 的 `w.ens` 与 rust `rust.state.jsonl` 的 `w.iram[$0400-$04FF]`）：

| 帧 | 差异字节数 | 差异（地址 emu/rust） |
|---|---|---|
| 1857–1860 | 0 | — |
| **1861** | 8 | `$0401 6E/6D`、`$0405 1A/5A`、`$0421 65/66`、`$0425 1E/5E`、`$0431 97/96`、`$0435 5A/1A`、`$0445 18/58`、`$0455 58/18` |
| 1862 | 7 | `$0405 5A/1A`、`$0421 66/67`、`$0425 5E/1E`、`$0431 96/95`、`$0435 1A/5A`、`$0445 58/18`、`$0455 18/58` |
| 1863 | 7 | 同形（六槽 data05 反相 + 槽0/2/3 Y 差 1） |

**停拍判据（A）**：emu 自己 f1860 与 f1861 的 `$0400-$04FF` 完全相同（0 B 差）。如果只是某只敌人慢一帧，不可能让 6 个槽的 `data05` 全部停在上一帧；`UpdateAllEnemies` 的循环入口会无条件先执行 `UpdateEnemy_UpdateEnData05Bit6`（`prg7_engine.asm:10728-10744`），每槽每帧翻一次。六槽同停 ⇒ 整个 `UpdateWorld`（`07:CB29`，含 `jsr UpdateAllEnemies`，`prg7_engine.asm:2499`）这一帧没有执行。

同期 `$1D/$1E/$2D` 仍前进（GameMode=0、MainRoutine=3、Timer1 在 f1861 从 38 变 39），所以不是整机停机，是**世界更新这一块掉了一拍**——与原版 lag 帧的形态一致（D4 保留项）。可复算产物：`analysis/traces/case-f1861-ctx.frames.jsonl`（`watch 001D/001E/002D`，1870 帧；f1858–1863 的值见 §9 末命令）。

## 3. 语义与写点

- `$0401 = $0400 + 0*16 + 1 = Ens.0.Y`；槽布局见 `constants_ram.asm:86-121`。
- `$0405 = Ens.0.data05`，bit6=`DATA05_FRAME_TOGGLE(0x40)`，由 `UpdateEnemy_UpdateEnData05Bit6 ;07:F3AA`（`prg7_engine.asm:10728-10744`）每帧翻转；翻转源是 `(slot/16) xor FrameCount` 的 bit0。
- `$0401` 的写点分两类：**每帧移动写点** `07:FA49 LoadEnemyPositionFromTemp`（`prg7_engine.asm:12063-12064`，`sta Ens.0.y,x`，经 `@applySpeed 07:FA41` 的 `StoreEnemyPositionToTemp → ApplySpeedToPosition` 每帧速度积分后写回）；**生成/传送写点** `07:EB4D LEB4D`（`prg7_engine.asm:8937-8941`，`pla`/`Amul16` 取位、加像素偏置后 `sta Ens.0.y,x`）。各区副本同样有两类：`areas_common.asm:1034`（生成）/`:1110`（移动）、`prg2_norfair.asm:668`、`prg3_tourian.asm:1319`、`prg5_ridley.asm:647`、`prg7_engine.asm:12220`（PipeBug 生成）。**不是** `InitEnemyMotion 07:F81A-07:F839`——那段只在 `@becomeActive`（`07:F7CA-07:F839`）里写 `speedSubPixelY/$0406`、速度与加速度，不改 Y。本帧两类写点都没走（整页 `$0400-$04FF` 静止）。
- 槽0–3 在 f1860 的 EnsExtra：**Rust wram `$6AF4` 实测** status=2、type=5（Crawler）；**emu 侧无 `$6AF4` 采集**（`w.ens` 只到 `$04FF`），emu 的状态不变由 f1860==f1861 整页静止推得（A 形态、非直接观测）。据此只能判「本帧没有 status 1→2 的转换可观测」，不足以把 Rust 读数当成 emu 读数。⇒ 卡面把本帧归到 `InitEnemyMotion` 不成立。

## 4. 8 B 差如何由 1 处停拍扩散

1. 停拍帧没有翻 `data05` 的 bit6 ⇒ 六槽的 30 FPS 相位整体反相（`$0405/$0425/$0435/$0445/$0455` 全部差 `0x40`）。
2. 槽0/2/3 的移动门用 `FrameCount` 奇偶与 `data05` 组合；相位反相后，下一帧的 Y 步进错开 1 像素（`$0401/$0421/$0431`）。
3. 门控每 2 帧只走 1 像素，错开的相位随后被帧边界吸收；Y 差会周期性回到 0，但 `data05` 的 bit6 反相一直保留到下一次停拍/状态重置。

## 5. Rust 对照与计费缺口

Rust 对应：

- `crates/legacy-core/src/frame/tick.rs:730-756 account_iteration_work`：每帧 `work=BASE_FRAME_CYCLES(18000)+Σ enemy_frame_cost(type)+COLUMN_STREAM_CYCLES(8200 if frame_streamed)`，`work>FRAME_CYCLES(29780)` ⇒ `iter_bogged(1)`；
- `crates/legacy-core/src/world/room_draw.rs:85-93 enemy_frame_cost`：type8=300、9=800、10=600、其余=300；
- f1860 实际：槽0–3 为 type5，`work=18000+4×300=19200`，远低于 29780 ⇒ 模型预测不丢帧，Rust 照常 `UpdateWorld`。

⇒ 不是 Rust 的敌人移动逻辑写错，而是**这一帧的真实工作量没有被计费模型覆盖**。当前权重表来自 Kraid 场景的标定（`docs/spec/scroll-work-accounting*.md`），对 Crawler 密集帧低估。

## 6. 修复规格

### 6.1 先取证，不先改逻辑（本卡不落代码）

需要一条 NMI 级 cycle 探针，给 f1858–f1862 每帧的实际 CPU 周期（`emu.getCpuState().cycleCount` 在 NMI 入口/出口取差，或 Mesen trace 的 cycle 字段）。没有这条数据，任何「把 type5 权重调到多少」都是猜，可能把 f1859/f1860 也判成掉帧。

### 6.2 条件性最小改动（另开实现卡，本卡不做）

若实测 f1860 的 work 确实 >29780，且 f1859 不超过，则：

```rust
// world/room_draw.rs enemy_frame_cost —— 用实测值替换占位，不猜
// 例：type5(Crawler) 的每帧实测成本 X；仅在 4 只 Crawler 同屏时 work>29780
5 => CRAWLER_FRAME_COST_X,
```

并加单测：`base + 4*X > FRAME_CYCLES`、`base + 3*X <= FRAME_CYCLES`（保证只有四只同屏的帧才掉）。若实测显示 f1859 也超预算，则需要的是「事件型一次性成本」（如某槽激活/碰撞），不是平摊权重，禁止用平摊权重凑。

### 6.3 与 #175/#176 的关系

- #175（f22895）与本卡同族：都是**整页敌人更新停拍**，不是 Crawler 门；#175 的结论（不改 Crawler、不补一帧）在这里复用。
- #176 已把 `$0406` 清零点修正，使首分歧从 f1658 后移到 f1861；本卡是其后继，不能再加帧号/房号特判。
- 顺序：先落 #176（已落）→ 本卡取证 → 若需改权重，另开实现卡；不得在 #175 的停拍上叠加补丁。

### 6.4 禁忌

- 不改 `crawler_move_gate`、不给 Crawler 加帧号/房号特判；
- 不改判等阈值、不调 `LOAD_BASE_CYCLES`/`FRAME_CYCLES`；
- 不用「固定 offset」「跳到某帧」的方式对齐；
- 不在 spawn/激活路径清 `$0405/$0406`。

## 7. 可证伪

- 若 f1860 实测 work >29780 且 f1859 ≤29780：改权重后 f1861 的 8 B 差应消失，首分歧后移到下一处（按 #169 §3.3，候选为 f22912/13 的 `$0425`；若更早，则以新 report 为准）。
- 若改权重后 f1859 或 f1860 出现新的掉帧（首分歧前移到 ≤1860）：权重过高，回退。
- 若实测 f1860 work ≤29780：停拍不是 CPU 预算导致，本卡的「计费标定」方向否证，应转查 NMI/PPU 侧（另开卡）。

## 8. 边界

- 本卡只写 `docs/spec/f1861-fix-plan.md`；`crates/`、`tools/` 零改动。
- `UpdateWorld` 是否被调用的直接探针尚未做（需要 NMI 级 cputrace/cycle 数据）；「整帧停拍」由「emu f1860 与 f1861 的 `$0400-$04FF` 逐字节相同」推得，属 A 级形态证据，但**没有**直接观测到 `jsr UpdateWorld` 被跳过。
- 旧整片 trace（`analysis/tas-100`）与本卡 HEAD 不同，不能混用。

## 9. 复跑命令

```bash
# 首分歧
python3 tools/tas_replay_diff.py replay --inputlog movies/lordtom-metroid-100p.inputlog \
  --frames 2400 --out /tmp/r177 --allow-rust-missing

# 逐帧字节比较（f1857–f1863）
python3 - <<'PY'
import json
E={}
for line in open('/tmp/r177/emu-traces/tas-lordtom-metroid-100p-2400.frames.jsonl'):
    r=json.loads(line);E[r['f']]=bytes.fromhex(r['w']['ens'])
R={}
for line in open('/tmp/r177/rust.state.jsonl'):
    r=json.loads(line);R.setdefault(r['f'],r)
for f in range(1857,1864):
    e=E[f]; r=bytes.fromhex(R[f]['w']['iram'])[0x300:0x400]
    d=[(i+0x400,e[i],r[i]) for i in range(0x100) if e[i]!=r[i]]
    print(f,len(d),d[:8])
PY

# 停帧判据：emu f1860 与 f1861 应 0 差
```

# 引擎状态旁证（证明不是整机停机）
python3 tools/scenario_run.py run /tmp/probe177ctx.txt   # DSL: frames 1870, watch 001D/001E/002D
python3 - <<'PY'
import json
for line in open('analysis/traces/case-f1861-ctx.frames.jsonl'):
    r=json.loads(line)
    if 1858 <= r['f'] <= 1863:
        print(r['f'], r['watch'])
PY
# 期望：f1860 MainRoutine=3/Timer1=38；f1861 MainRoutine=3/Timer1=39（引擎仍走），
#       而 f1860 与 f1861 的 $0400-$04FF 逐字节相同（世界更新停拍）。
