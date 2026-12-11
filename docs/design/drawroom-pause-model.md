# DrawRoom `pause_frames(room)` 方案设计与离线验证

> 卡：#518（tsk_01M9HGV4G84QGZCETZZJAM）。**评审前不实现**：本卡只出设计，`crates/`、`tools/` 零改动。
> 上游：#517 `docs/spec/drawroom-cost-table.md`（ROM 算式 + Brinstar 47 房表）、#505/#510（`room_draw_cursor` / `RoomDrawYield` / R1 名表核 / C0BC+C0C5 双键）、#516（`--room-draw-mode off/rom`）。

## 1. 问题与范围（只读）

- 基线（FCEUX 600 帧，`--start 28 --emu fceux`）：比较 571 帧、分歧 126 帧；首分歧 f467 `$0405` 5B（boot 相位，本卡不碰）。
- 装载窗：房间 `0x17` 在 f481–483 冻结（`$2D`=199 连续 3 帧），`pause_frames=L-1=**2**`（#517 §1，A 级实测）。
- Rust `off` 模式逐 tick 推进游标、**不冻结** FrameCount ⇒ f484 差 10B、f485 差 6B（`$0405/$0415/$0425/$0435/$0441/$0445/$0455/$0459` 等，见 `report.md`），之后 1–3B 小差持续。
- 目标不是「修 boot f467」（另卡），而是：**装载窗内按房冻结 FrameCount**，让 f481–485 的成片差异变成「同相位」。

## 2. `pause_frames(room)` 模型

### 2.1 数据来源（唯一，机械生成）

- 单一来源 = #517 的 ROM 算式：

```
work(room) = 1300 + 9262 + 180*obj + 20*Σ(pos>>4) + 30*rows
           + 214*fast + 349*full + 300*enemy
pause(room) = floor((28454 + work) / 29780)
```

- **不手填常数、不按房号打表**；表由 `docs/spec/drawroom-cost-table.md §5.1` 的脚本生成（`--area 0`）。
- 表只回答 Brinstar（area 0）47 房；其它 area 未考证 ⇒ 返回 `Uncovered`。

### 2.2 接口（与 #505 的 `RoomDrawYield` 对接）

```rust
pub enum PauseFrames { Known(u8), Uncovered { area: u8, room: u8 } }

pub trait RoomPauseBudget {
    /// 只回答「完整装载一个房」的暂停帧数；中途 chunk 不调用。
    fn pause_frames(&self, area: u8, room: u8) -> PauseFrames;
}
```

- 消费点：`RoomDrawYield` 判定「本 tick 完成整房装载」（游标排空且 R1/R2 记录已完成）时，向 `iter_wait` 注入 `pause_frames-1` 个额外等待拍（`pause=0` ⇒ 0 拍，`pause=2` ⇒ 2 拍）。
- 与 `rom` 模式互斥：`rom` 在 `CheckUpdateNameTable`（R1）暂停，`pause_frames` 只加到「完成装载」点；两者同开会重复冻结 ⇒ 启动期 fail-loud（`--room-draw-mode rom` + pause budget 非默认时拒绝）。
- 降级：`Uncovered` ⇒ 不猜默认值；TAS 报告标 `uncovered_room`，比较仍按 off 口径继续并计入未覆盖清单；实现侧打印一次 `WARN`。

### 2.3 判定与失败路径

- `pause=0`：不冻结，等同 off（不得为了「对齐」而把 0 当 1）。
- 冻结期间：只 `iter_wait` 式空转（不跑世界、不跑 NMI 音效之外的重活）；`$2D` 不增。
- 同一房跨入口（#517 §4 反例 `0x18` 门径 +1）：首版**不建模门径**，检测到 `$56/$57≠0/0` 且 `pause` 与实测差 1 时不改表，登记为已知偏差。

## 3. 离线可证（用现有 trace 回放，不写实现）

### 3.1 方法

1. 生成一份「同 run」的 600 帧双端 dump（当前 HEAD，off 模式）：

```bash
python3 tools/tas_replay_diff.py replay \
  --inputlog movies/lordtom-metroid-100p.inputlog \
  --frames 600 --start 28 --emu fceux --out /tmp/r518b --allow-rust-missing
```

2. 按 `pause(0x17)=2` 做**时间轴平移**：装载窗从 f481 起冻结 2 拍 ⇒ 比较时 `emu[f]` 对 `rust[f-2]`（`f>=484`），其余帧不动。
3. 比较面：`$0400-$04FF` 256 B（`emu.w.ens` vs `rust.w.iram` 的 `$0400` 段）；Joy1 一并判（本次全部相等，不引入噪声）。

回放脚本（Python，只读 dump）：

```python
import json
emu={o['f']:o['w'] for o in map(json.loads,open('/tmp/r518b/emu-traces/frames.jsonl'))}
rust={o['f']:o['w'] for o in map(json.loads,open('/tmp/r518b/rust.state.jsonl'))}
pe=lambda w: bytes.fromhex(w['ens']); pr=lambda w: bytes.fromhex(w['iram'])[0x300:0x400]
def run(shift_from=None, shift=0):
    rows=[]
    for f in range(28,601):
        rf = f-(shift if shift_from and f>=shift_from else 0)
        if f in emu and rf in rust:
            a,b=pe(emu[f]),pr(rust[rf])
            rows.append((f, sum(1 for x,y in zip(a,b) if x!=y)))
    div=[r for r in rows if r[1]>0]
    return len(rows), len(div), (div[0][0] if div else None), [r for r in div if 480<=r[0]<=500]
print('off      ', run())
print('pause=2  ', run(484,2))
```

### 3.2 预测（A/B 混合；脚本可复算）

| 口径 | compared | diverge | 首分歧 | f484/f485 |
|---|---:|---:|---|---|
| off（基线，实测 report） | 571 | 126 | f467 `$0405` 5B | 10B / 6B |
| `pause=2` 平移（预测） | **569** | **128** | f467（不变） | **0B / 0B** |

- **预测的确定收益**：f484（10B）与 f485（6B）成片差异消失（compared 由 571 降为 569：平移后末尾 f599/f600 的 rust 帧落到窗口外，尾部少 2 帧可比，脚本原样可复算）；f482/f483 出现 2–3B 过渡差（冻结的边界拍），f486 起回到 1–3B。
- **预测的确定局限**：
  1. 首分歧仍在 f467（boot 相位），本模型不碰；
  2. 吸收 boot 窗（1–470）后，下一个分歧仍在 f471（`$0441` 1B，装载前），不因 pause 后移到 f515；
  3. 总量不改善（126→128）：装载窗外的 1px/计数器小差占多数，本模型只解决「成片 10B/6B」。
- **预测区间**：`diverge ∈ [126,132]`，`f484/f485` 必须为 0B；若实现后 f484 仍有 ≥5B，说明冻结点选错（应检查游标排空判定，而非调 pause 值）。

> 预测用 dump 是临时工件（`/tmp/r518b`），`analysis/` 不入库；需长期复核时用 3.1 命令重生成（约 1 分钟）。

## 4. 与 `rom` 模式的取舍

| 项 | 保留 | 废弃/降级 | 理由 |
|---|---|---|---|
| `RoomDrawYield` 游标 + R1 名表核（#505） | ✅ | — | 是「中途不重入」的正确契约 |
| `ObjectBudget(9/1)`（#505） | 默认保留 `9` | `1` 降级为测试档 | 1 是「固定单对象」误算，且会二次背负计数偏差 |
| `capture_seam` 契约（#502） | ✅（改后为「440..459 至少一对相邻行不同」） | — | 与 pause 无关 |
| C0BC/C0C5 双键 trace（#510） | ✅ | — | pause 需要按 C0C5 计数验收 |
| `--room-draw-mode off/rom`（#516） | ✅ | — | 对照臂 |
| `pause_frames` 新冻结 | 新增 | — | 本卡设计目标 |

- 防「拍参数再发现不对」：pause 表只从 ROM 算式生成；实现逐房对照 f481–f520 的 C0C5 行数，差 1 帧即报，不靠手填常数。

## 5. 最小实现步骤（评审通过后另开实现卡）

1. 生成表：`python3 tools/…/gen_pause_table.py --area 0`（新增工具）→ 47 行 JSON；**验证**：与 #517 §3 表逐行相等；**回滚**：只新增数据文件。
2. `RoomPauseBudget` 接口 + `Uncovered` 错误（core）；**验证**：单测覆盖 `0x17→2`、未知房→Uncovered；**回滚**：新增文件。
3. 在 `RoomDrawYield` 完成点注入 `iter_wait(pause-1)`；**验证**：600 帧 `--trace rom` f481–f485 的 C0C5 行数；**回滚**：`git revert` 本 commit。
4. TAS 报告加 `pause/room` 标注 + 未覆盖清单；**验证**：`--frames 600` 报告字段、对比 3.2 区间。
5. 门禁与回归：`check` PASS25、2400 帧首分歧不前移、L4 172 格不退化。

**最可能失败的环节**：第 3 步的冻结点。若把冻结加在「游标排空」之前，会把 f484 的 10B 推到 f486；若与 `iter_wait`/span 的既有收口叠加，会打穿 boot 前导（f467 相位）。因此第 3 步先只开 `--room-draw-mode off` + 实验开关跑 600 帧，不进默认路径。

## 6. 未覆盖 / 降级策略（不硬拟合）

- **非 Brinstar**：无表 ⇒ `Uncovered`，TAS 报告列「未覆盖 area/房」，比较按 off 口径继续，不取默认 2。
- **门径反例（`0x18` +1）**：首版不建模；实现时若实测差 1，登记 `known_deviation`，不改表。
- **高值房（`0x24/0x25`）**：ROM-only 外推，不得当基线；`pause>5` 的房首版不启用（避免长冻结打穿输入相位），标未覆盖。
- **结构流上界 vs runtime 差 1824 c**：只在阈值 ±1824 内的 5 个房可能翻 1 帧；这 5 房未实测前一律 `Uncovered`。

## 7. 边界（本卡）

- 只写本文件；`crates/`、`tools/` 零改动。
- 预测只覆盖 `0x17` 装载窗（f481–485）与 600 帧口径；2400/整片将在实现卡验证。
- `check` PASS25/0/3/1（本卡交付时重跑）。
