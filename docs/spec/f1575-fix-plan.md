# f1575 `$0410` 4B 定界与修复规格

> 结论先行：`$0410` 不是新算法错，而是**载房窗少掉一帧**的相位残差。emu 在 f1575
> 没有执行游戏更新（整片比较面与 f1574 逐字节相同），Rust 仍前进了一帧；4 个差异字节
> 全是同一相位差的副作用。修复点是 `LOAD_SHELL` 载房工作量模型（#164），不是
> `$0410` 的读写逻辑。

## 0. 结论表

| 项 | 结论 | 级别 |
|---|---|---|
| 首分歧 | f1575、`$0410`，emu `0x9B` / rust `0x9A`，`diff_bytes=4` | A（实测报告） |
| `$0410` 语义 | `Ens.1.y`（敌槽 1 的 y 坐标，16B/槽的第 0 字节） | A（`constants_ram.asm:86-87`） |
| 4B 差异性质 | 同一帧相位差：`$0410/$0415/$0445/$0455` 都是 1 帧前后的值 | A（逐字节 + hash） |
| emu 在 f1575 | 未执行更新（整片 `$0100-$07FF` hash 与 f1574 相同） | A |
| Rust 在 f1575 | 执行了更新（state 前进 1px；缺帧只有 1572/1573） | A |
| 根因 | 载房窗丢帧数 2（Rust）vs 3（emu），即 #164 的 5578 缺口 | B（相位证据 + #164 A 级工作量） |
| 修复 | 落 #164 的三块周期修正，使 `dropped` 从 2 变 3 | 规格（待实现卡） |
| 修复后预测 | f1576 起逐字节相等；首分歧后移到下一个载房窗（Rust 下一对缺帧 f1906/1907） | 可证伪 |

## 1. 复现

干净工作树（HEAD `f4cb29fc`，已包含卡面所说 `28e81144` 之后全部提交）：

```bash
git rev-parse HEAD
python3 tools/tas_replay_diff.py replay \
  --inputlog movies/lordtom-metroid-100p.inputlog \
  --frames 2200 --out /tmp/r166 --allow-rust-missing
```

实测输出：

```text
[tas] AUTH-OK 身份锚匹配: .../tools/tas_authenticity_manifest.json
[tas] 报告: /tmp/r166/report.json / /tmp/r166/report.md
[tas] 分歧帧 622/2200（比较 2169 帧）；
首分歧 {'frame': 1575, 'field': '$0410', 'offset': 16, 'emu': 155, 'rust': 154, 'diff_bytes': 4}
```

`28e81144` 之后的净变化：`git log --oneline 28e81144..HEAD` 显示
`f0309cae`(#152 记录 f1574→f1575)、`6c64b3f9`/`06065e39`(#154 竖滚门)、
`82cb87db`/`f9d38c5e`(#157 TAS 真实性)、`64074adc`…`29123f89`(#159 L4)、
`e6bbc6a5`(#161 端口2)、`e36b0eec`/`f4cb29fc`(#163 文档)，没有一条改载房周期常量；
本卡复现仍为 f1575 `$0410`。

`report.json` 的同一段（`compare.first_divergence`）：

```json
{"diff_bytes": 4, "emu": 155, "field": "$0410", "frame": 1575,
 "offset": 16, "rust": 154}
```

## 2. 逐字节：4B 全是相位

同时段比较面 hash（`report.json` → `compare.frames`）：

| 帧 | sha256_emu | sha256_rust | 说明 |
|---|---|---|---|
| 1574 | `1d21f392…` | `1d21f392…` | 相等 |
| 1575 | `1d21f392…` | `e04a8643…` | **emu 与 1574 相同（未更新）**；rust 前进 |
| 1576 | `e04a8643…` | `34be7dd3…` | emu 的 1576 = rust 的 1575 |
| 1577 | `34be7dd3…` | `b1ad4cdf…` | 继续错拍 |
| 1578 | `b1ad4cdf…` | `8954cb7e…` | 继续错拍 |

f1575 逐字节（emu 取 `frames.jsonl` 的 `ens`，rust 取 `state.jsonl` 的 iram
`$0400+`）：

| 地址 | emu | rust | 字段 |
|---|---|---|---|
| `$0410` | `9B` | `9A` | `Ens.1.y` |
| `$0415` | `1E` | `5E` | `Ens.1.data05`（bit6 每帧翻转） |
| `$0445` | `58` | `18` | `Ens.4.data05` |
| `$0455` | `18` | `58` | `Ens.5.data05` |

`$0415` 的 `1E/5E` 是 bit6（30FPS 翻转位）在两帧间的正常值；`$0445/$0455`
同样只差该位。⇒ 4B 无一是字段语义错，全部由「emu 少跑一帧」解释。

复算：

```bash
python3 - <<'PY'
import json
emu={}
for line in open('/tmp/r166/emu-traces/tas-lordtom-metroid-100p-2200.frames.jsonl'):
    line=line.strip()
    if line:
        o=json.loads(line); emu[o['f']]=bytes.fromhex(o['w']['ens'])
rust={}
for line in open('/tmp/r166/rust.state.jsonl'):
    line=line.strip()
    if line:
        o=json.loads(line); rust[o['f']]=bytes.fromhex(o['w']['iram'])[0x300:0x360]
for f in (1574,1575,1576):
    a,b=emu[f],rust[f]
    print(f, [(hex(0x400+i), hex(a[i]), hex(b[i]))
              for i in range(min(len(a),len(b))) if a[i]!=b[i]])
PY
```

输出：1574 `[]`；1575 `[('0x410','0x9b','0x9a'),('0x415','0x1e','0x5e'),
('0x445','0x58','0x18'),('0x455','0x18','0x58')]`；1576 同形（值互换）。

## 3. `$0410` 语义与邻域

`Ens` 槽布局（`refs/m1disasm/SRC/constants_ram.asm:86-121`）：

| 偏移 | 字段 | 偏移 | 字段 |
|---|---|---|---|
| +0 | `y` | +8 | `movementIndex` |
| +1 | `x` | +9 | `delay` |
| +2 | `speedY` | +10 | `data0A` |
| +3 | `speedX` | +11 | `health` |
| +4 | `isHit` | +12 | `prevStatus` |
| +5 | `data05` | +13 | `data0D` |
| +6 | `chunkyExplosionTimer`/`movementInstrIndex`/`speedSubPixelY` | +14 | `weaponAction` |
| +7 | `speedSubPixelX` | +15 | `specialAttribs` |

`$0400` 起 16B=槽 0，`$0410` 起 16B=槽 1。因此：

- `$0410`=`Ens.1.y`，`$0411`=`Ens.1.x`，`$0412/$0413`=`speedY/speedX`，
  `$0414`=`isHit`，`$0415`=`data05`；
- `$0445`=`Ens.4.data05`、`$0455`=`Ens.5.data05`（报告值 `58/18` 是 bit6 翻转）。

写点：y 只由敌移动例程写，每次成功移动 ±1（`areas_common.asm:1034`
`sta Ens.0.y,x`，机器码 `9D 00 04`，listing 行1034 的 PC `$842B`，bank01–05
各一份副本；`:1047 inc`、`:1125 dec` 是同族）；本段槽 1 的
敌人每帧向上走 1px，故正常序列是 `9B→9A→99→98`。emu 在 f1575 停在 `9B`。

读点：`areas_common.asm:992/1012`（移动前判边界）等。

## 4. Rust 对照：不是写点错，是少一帧

Rust 侧写点与 asm 同构（`crates/legacy-core/src/enemy/motion.rs` 的逐像素移动；
`slot_cycle::update_all_enemies` 每 tick 跑一次）。真正的差异是**槽 1 在
f1575 是否被 tick**：

| 帧 | emu 是否更新 | rust 是否更新 | rust 缺帧记录 |
|---|---|---|---|
| 1572 | 否（状态同 1571） | 否 | 缺 |
| 1573 | 否（状态同 1572） | 否 | 缺 |
| 1574 | 是（`9C→9B`） | 是（`9C→9B`） | — |
| 1575 | **否（仍 `9B`）** | **是（`9B→9A`）** | — |
| 1576 | 是（`9B→9A`） | 是（`9A→99`） | — |

⇒ Rust 载房窗只丢了 2 帧（1572/1573），emu 丢了 3 帧（1572/1573/1575）。
这正是 #164 的量：房 `$18` 的载房工作量 Rust 侧算成 `55308`（2 帧），
emu 需要 3 帧（门槛 `60886`）。

载房丢帧公式（`crates/legacy-core/src/world/camera/scroll.rs:77`）：

```rust
let dropped = ((LOAD_BASE_CYCLES + work_cycles) / FRAME_CYCLES).max(1);
mem.iter_bogged(dropped.min(255) as u8);
```

当前房 `$18`：`(28454 + 55308) / 29780 = 2`。要变 3，需
`28454 + work >= 3 * 29780 = 89340`，即 `work >= 60886`。

## 5. 修复规格（最小变更）

### 5.1 不在 `$0410` 加任何特判

禁止在 `enemy/motion.rs`、`room_draw.rs` 的 y 写点加「f1572 窗口」/「房间 $18」
特判；禁止把 `$0410` 加进判等白名单。

### 5.2 改周期模型，不改公式

按 #164 的三块修正（`crates/legacy-core/src/frame/cycles.rs`）：

```text
// 1) P1 ROW 30 → 72（46 行 ×42 = 1932）
pub const LOAD_ROW: u32 = ship(model_draw_struct_row(), residual::ROW); // ROW 残差归零

// 2) 固定壳 1300 → 3122（+1822）
pub const LOAD_SHELL: u32 = 3122;

// 3) C4 未归因 1824（#164 §3，归因前以常量显式登记，不许静默摊进别的项）
//    room_draw.rs 的 DrawObject/DrawStruct 环累加点或 LOAD_SHELL 附项
LOAD_C4_UNMODELED: u32 = 1824;
```

三块全落地后 `work = 55308 + 1932 + 1822 + 1824 = 60886`，
`(28454 + 60886) / 29780 = 3`。

注意 3122 **不是独立标定值**：它=1300+1822，而 1822 是从「差 5578、另两块 1932/1824」
反推的闭环需求。若 C4 的 1824 后续被归到别的项，SHELL 也随之改；不要把 3122 当
新基准写进注释冒充实测。

实现伪代码（`scroll.rs` 不变）：

```rust
// 现状
let dropped = ((LOAD_BASE_CYCLES + work_cycles) / FRAME_CYCLES).max(1);
mem.iter_bogged(dropped.min(255) as u8);

// 修复后（同一行，值由常量变 3）——不改公式、不改判等、不改 BASE
// dropped == 3
```

### 5.3 帧级形状与已知偏差

`iter_bogged(3)` 会在载房起点连续丢 3 帧（1572/1573/1574），而 emu 是
「1572/1573 停 → 1574 跑一帧 → 1575 停」。两种形状的**窗末状态相位相同**
（都少执行 1 帧），但窗内逐帧表会出现 rust 缺帧而不是字节差。

- 推荐先落 5.2（窗末相位对齐，判等面不产生新差异）；
- 若验收要求窗内逐帧也一致，再单独做「2 帧 + 窗末 1 帧」的延迟 bog
  （需要新增 pending-bog 槽，属更大改动，不在本卡最小范围）。

### 5.4 与其它修复的先后

1. `$0406`（#148）已在 HEAD：f1575 槽 0 的 `data06` 两侧都是 `1`，本卡不得回退；
2. 门径窗 3vs2（#132/#164）与本卡是**同一根因**：先落 #164 周期模型，再复跑本卡；
3. 载房 OAM dry（#24）等已落库项不回退。

### 5.5 禁忌项

- 不许改 `LOAD_BASE_CYCLES=28454`（asm 逐条计数，A 级）；
- 不许改判等阈值/比较面/`--allow-rust-missing` 语义把差异藏掉；
- 不许在 `handler`/`motion` 层加「f1575 特例」；
- 不许把 `LOAD_SHELL` 直接写成「经验值 3122」而不登记 1822/1824 的来源（#164）。

## 6. 可证伪预测

按 5.2 落地后：

| 预测 | 判据 |
|---|---|
| P1：f1575 不再出现 `$0410` 4B | `first_divergence` 的 frame ≠1575 或 field ≠`$0410` |
| P2：f1576 两侧 hash 相等（`e04a8643…`） | 若不等 ⇒ 丢帧总数或放置错 |
| P3：首分歧后移到**下一个载房窗**；Rust 下一对缺帧是 f1906/1907，预计首分歧 ≥f1906 | 若 f1577–f1905 又出现差异 ⇒ 另有 bug（不是本卡根因） |
| P4：若 `dropped` 仍是 2，则 f1575 4B 原样复现 | 直接否证 5.2 的算术 |

不能预测「后移到 f1884」这种具体单帧：本卡没有 f1884 的断点证据，只给区间下界。

## 7. 边界与证据分级

- A：f1575 报告值、4B 逐字节、hash 相位、`Ens` 布局、y 写点 asm；
- B：emu「f1575 未执行更新」的机制解释（用整片 hash 相同推得，未插 NMI 计数器）；
- B：根因=载房窗 2vs3（#164 的 work 模型是 A，但 f1572–75 的逐帧 bog 放置未直接观测）；
- C：5.3 的「窗内形状可接受」是工程取舍，不是 ROM 行为等价；
- 本卡只写本文件，`crates/` 零改动；未改任何常量。

## 8. 复跑命令

```bash
# 复现
python3 tools/tas_replay_diff.py replay \
  --inputlog movies/lordtom-metroid-100p.inputlog \
  --frames 2200 --out /tmp/r166 --allow-rust-missing

# 首分歧
python3 -c "import json;print(json.load(open('/tmp/r166/report.json'))['compare']['first_divergence'])"

# 相位 hash（1574–1578）
python3 -c "
import json
fr=json.load(open('/tmp/r166/report.json'))['compare']['frames']
for f in fr:
    if 1574<=f['frame']<=1578: print(f['frame'],f['sha256_emu'][:8],f['sha256_rust'][:8])"

# 载房 work / 门槛
grep -n "LOAD_BASE_CYCLES\|FRAME_CYCLES" crates/legacy-core/src/world/room_draw.rs | head -3
python3 -c "print((28454+55308)//29780, (28454+60886)//29780)"
```

期望：首分歧 `1575/$0410`；hash 表如 §2；`2 3`。
