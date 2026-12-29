# f1575 之后的候选分歧预登记（现成整片 trace 差集）

> 本卡 **不新跑整片**、不改 `tools/`/`crates/`。全部数字来自 2026-11-26 的整片产物
> `analysis/tas-100/`，只做读取、逐字节差集与归并。文中的「候选」是**待定界项**，
> 不是已证明的根因；假设一律标级，C 级不进结论。

## 0. 结论（先看这里）

1. **可用比较面只有 `$0400-$04FF`（256 B），不是卡面要求的 `$0400-$07FF`。**
   emu 帧表的 `w.ens` 字段长度 512 hex = 256 B，正好是 `$0400-$04FF`；`$0500-$07FF`
   在 emu 产物里没有采集。rust `iram` 有 1792 B（`$0100-$07FF`），单侧有、另一侧没有，
   不能逐字节比。见 §1.3。
2. 在这份产物上，`f1575` 之后**第一个差异帧是 f22895**（8 B），不是 f1575 本身：
   产物 HEAD 是 `847fac49`（2026-11-26），早于 #152 的 `$0406` 绘制侧 inc（`28e81144`），
   所以 f1574/f1575 在这份 trace 上仍然全等。
3. 按帧排序的前 10 个差异帧是 **f22895–f22904**，去重后只有 **2 个机制候选**：
   - **C1（f22895）**：槽 0–5 的 `data05` 同时差 `0x40`（bit6）共 5 B，另有槽 4 的
     `X/delay/data0A` 3 B；一句话假设=「敌人更新在 emu 侧有一帧没有执行/被门控，
     bit6 与移动同时停一拍」，**B 级**。
   - **C2（f22896 起）**：槽 4（Crawler，type=5）的 `X` 从 BC 起被 rust 每帧 +1、
     emu 停在 BC，连续多帧；一句话假设=「C1 的同一次停拍导致 Crawler 移动相位差，
     之后逐帧累积」，**B 级**，属 C1 的级联，不是独立根因。
4. 与 #151/#166/#167 对齐：**这 10 帧都不被这三张卡覆盖**（它们分别管 `$0406`、
   `$0410` 载房窗相位、`$5A` 尾游标）。`data05` bit6 的写源在
   `docs/findings/h3-enemy-slot-residual.md` §2 有 A 级公式，但本帧的空槽行为与该公式
   不能完全对上（§3.1），所以只能标「疑似 h3 族、未证实」，**不得直接判为已覆盖**。
5. 排名第一候选（C1）的可证伪判据见 §5：若「一帧未执行」成立，emu 在 f22895 的
   `$2D(FrameCount)` 应与 f22894 相同、f22896 才 +1，且 f22895/f22896 的 `$0400-$04FF`
   应逐字节等于 f22894（除寄存器镜像）；否则假设不成立。

## 1. 数据源与取数方法

### 1.1 文件与 sha256

| 角色 | 路径 | sha256 | 规模 |
|---|---|---|---|
| emu 帧表 | `analysis/tas-100/emu/seg-*.jsonl`（12 个分段，按名字排序后 `cat`） | `0e9f11aa19eaff6e097d20dbb2849763d3e10e3148c6dbc473c07a0766e16494` | 120343 帧（1–120540，缺 197 帧） |
| rust 帧表 | `analysis/tas-100/rust/full.state.jsonl` | `da643def060a2892c22a9f6fd598cc04e12e445270af43414ea2992fc3dc1e32` | 120347 行 |
| 产物索引 | `analysis/tas-100/coverage.json` | `ec324e77139759192be48f1acf02a6cdf5f3b15826f16ad97dcccbf1d3b59c66` | 13 段 |

产物身份（`coverage.json` 的 `env`）：`git_head=847fac49f0f269ee04e5a7e7be0282c08bea4334`、
`at=2026-11-26T02:33:52Z`、`git_dirty_crates=[]`；`input.range="0400-04FF"`、
`input.total_frames=120540`。**这不是当前 HEAD 的产物**，不要拿它判断 f1575。

### 1.2 取数命令

```bash
cd /home/peng/workspace/metroid-decomp
sha256sum analysis/tas-100/rust/full.state.jsonl analysis/tas-100/coverage.json
cat analysis/tas-100/emu/seg-*.jsonl | sha256sum
wc -l analysis/tas-100/rust/full.state.jsonl
```

逐字节差集（只读，不落盘）：

```bash
python3 - <<'EOF'
import json, glob
emu = {}
for p in sorted(glob.glob('analysis/tas-100/emu/seg-*.jsonl')):
    for line in open(p):
        d = json.loads(line)
        emu[d['f']] = d['w']['ens']          # $0400-$04FF, 512 hex
for line in open('analysis/tas-100/rust/full.state.jsonl'):
    d = json.loads(line)
    f = d['f']
    if f <= 1575:
        continue
    r = d['w']['iram'][0x600:0x800]           # iram 从 $0100 起：$0400 -> 0x600 hex
    e = emu.get(f)
    if e is None or r == e:
        continue
    addrs = [0x400 + i for i in range(256) if r[2*i:2*i+2] != e[2*i:2*i+2]]
    print(f, len(addrs), ' '.join(hex(a) for a in addrs))
    break                                     # 第一帧即可；全量 scan 见 §1.3
EOF
```

### 1.3 比较面边界（与卡面的差异）

- emu 行只有 `Joy1Status` 与 `ens` 两个字段；`ens` 512 hex = **256 B = `$0400-$04FF`**。
  实测：`len(ens)=512`，全部 120343 行一致。
- rust `iram` 3584 hex = **1792 B = `$0100-$07FF`**。所以 `$0500-$07FF` 只有 rust 一侧，
  **无法做「逐字节比较」**。卡面写 `$0400-$07FF`，在本产物上不可执行；本文按
  `$0400-$04FF` 比较，并把其余 768 B 记为「数据源缺口」，不猜、不补跑。
- 相位：本产物在 f1570–1600、f22890–22894 上同帧 (`offset=0`) 逐字节相等；
  f22895 起同帧差异最小（f22895: 0→8、+1→10、−1→8；f22896: 0→3、+1→8、−1→7）。
  故候选表按**同帧相位**给出；±1 对齐只作为否证旁证，不另列候选。

## 2. 按帧排序的前 10 个差异帧

`n` = 该帧 `$0400-$04FF` 内不同的字节数；`地址:emu/rust` 为十六进制。

| # | frame | n | 地址:emu/rust | 连续性 |
|---|---|---|---|---|
| 1 | 22895 | 8 | `405:5A/1A` `415:1E/5E` `425:56/16` `435:00/40` `445:58/1A` `449:01/00` `44A:01/00` `455:18/5A` | 首帧，8 B 同时出 |
| 2 | 22896 | 3 | `441:BC/BD` `449:01/00` `44A:01/00` | 与 #1 连续；`449/44A` 只在此帧残留 |
| 3 | 22897 | 1 | `441:BC/BE` | 连续（此后仅 `$0441`） |
| 4 | 22898 | 1 | `441:BD/BF` | 连续 |
| 5 | 22899 | 1 | `441:BE/C0` | 连续 |
| 6 | 22900 | 1 | `441:BF/C1` | 连续 |
| 7 | 22901 | 1 | `441:BF/C1` | 连续；本帧两腿同值（emu 未走、rust 也未走） |
| 8 | 22902 | 1 | `441:BF/C1` | 连续；同上 |
| 9 | 22903 | 1 | `441:C0/C2` | 连续 |
| 10 | 22904 | 1 | `441:C1/C3` | 连续 |

说明：

- `$0441` = `Ens.4` 的 `X`（`$0400 + 4*16 + 1`）；`$0449`=`delay`、`$044A`=`data0A`。
- `$0405/$0415/$0425/$0435/$0445/$0455` = 槽 0–5 的 `data05`；8 B 中 6 个是这一列
  （`$0449/$044A` 不是）。
- 前 10 帧中 **#3–#10 全是 #2 的同一字节 `$0441` 逐帧漂移**，没有出现新地址；
  因此「10 个候选帧」在去重后只剩 2 个机制（§3）。

## 3. 机制假设与证据级

### 3.1 C1（f22895，8 B）：敌人更新一帧停拍

一句话：**emu 在 f22895 这一拍没有执行（或被门控）敌人更新，导致 6 个槽的 `data05`
bit6 都停在上一帧、槽 4 的移动步与 `delay/data0A` 也停一拍；rust 照常执行。**

证据与推理：

- `data05` bit6 的 ROM 语义是「每帧翻转、给 30FPS 例行程序用」
  （`refs/m1disasm/SRC/constants_ram.asm` 的 data05 注释；Rust 侧掩码
  `crates/legacy-core/src/memmap/object_slot_face.rs:119-120` `DATA05_FRAME_TOGGLE = 0x40`）。
  写点 `UpdateEnemy_UpdateEnData05Bit6`（`$F3AA`）在 UpdateEnemy 头部，状态分发前；
  rust 对应 `crates/legacy-core/src/enemy/slot_cycle.rs:140-169`。
- 若两腿执行了同一拍，bit6 应在**同一帧**一起翻；f22895 是 6 个槽同时差 `0x40`，
  说明两侧对「这一拍是否执行」判断不同，而不是某个槽的公式单独错。
- **B 级，不升 A**：缺一个直接观测（emu 的 `$2D` 与逐拍执行计数）。产物 emu 行没有
  `$2D`，只有 `ens`；无法在本卡内证明「emu 少执行一拍」。
- 与 h3 的关系：`docs/findings/h3-enemy-slot-residual.md` §2 给出 A 级公式
  `bit6=(slot xor FrameCount) bit0` 与「空槽也写」，但本帧槽 3（空槽）在 emu 是
  `00`、rust 是 `40`；按「空槽也写」两侧都应翻，故该帧不能只用公式/FC 相位解释。
  标 **C1 疑似 h3 族（bit6 相位），未证实**，不并入已覆盖。

### 3.2 C2（f22896 起 `$0441`）：Crawler 移动相位级联

一句话：**槽 4 是 Crawler（`EnsExtra.type=5`，status=2）；C1 的停拍让它的 X 在 emu 停
在 BC，而 rust 继续每帧 +1，之后逐帧累积。**

- 槽身份：读 `analysis/tas-100/rust/full.state.jsonl` 的 `wram`（`$6AF4` 起 16 B/槽），
  f22895 槽 4 为 `02 08 08 58 08 35 36 ... 05 00` ⇒ status2、type5；槽 5 同为 type5。
- `$0440=$28` 是该槽 `Y`，`$0441=$BC` 是 `X`；`$0449/$044A` 是该槽 delay/data0A。
- Crawler 的移动有 30FPS 门：`crates/legacy-core/src/enemy/crawler.rs:29-31`
  `crawler_move_gate=((x>>3)+((x>>2)&1)+FC)>>1&3`，gate==0 才走。
  bit6 停拍与 gate 相位同源时，会出现「emu 这一拍不走、rust 走」的 1 px 差，
  与 h3 §3「±2px X 差=运动相位差（瞬态）」同型。
- **B 级**：`type=5` 与 `status=2` 是实测（A），但「C1→C2 同一根因」是推断；
  没有 emu 侧 `EnsExtra`（type/status）与 `$2D` 的直接对照。
- 与卡面对齐：**不被 #151/#166/#167 覆盖**。#151 管 `$0406`、#166 管 `$0410` 的载房窗
  相位、#167 管 `$5A` 尾游标；本条是 `$0441` 的 Crawler 运动相位，属新缺口候选。

### 3.3 首个 10 帧之外的下一个独立事件（不做候选表，只登记）

继续扫到 f22912/22913 时出现新地址：`$0425`（槽 2 的 `data05`）从 `16/11` 变
`54/11`，同时槽 2 的 `EnsExtra.type` 由 0 变 4（Skree，status1），`$0440`（槽 4 Y）
也开始差 1。它发生在 10 帧窗口之后，未纳入上表；一句话假设=「槽 2 生成 Skree 的
时刻/槽复用顺序与 emu 不同，属生成相位」，**C 级**，需另卡取证。

## 4. 与既有卡的覆盖关系（去重）

| 候选 | 涉及地址 | 既有卡 | 判定 |
|---|---|---|---|
| C1 f22895 | `$0405/$0415/$0425/$0435/$0445/$0455`（data05 bit6） | #151 管 `$0406`；#166 管 `$0410`；#167 管 `$5A` | **不被这三卡覆盖**；疑似 h3 族，未证实 |
| C2 f22896+ | `$0441`（Ens.4 X）、`$0449/$044A` | 同上；h3 §3 有同型「X 差=运动相位」 | **新缺口候选**（需 h3 修复后复测，可能同源消解） |
| f22912/13 | `$0425`、`$0440`、槽 2 type4 | 无 | 新缺口候选（C 级，窗口外） |

去重原则：同一地址、同一连续漂移段只算一个候选；`$0441` 的 #3–#10 不重复计数。
`$0449/$044A` 只在 f22895–22896 差、之后回到相同值，归入 C1 的同一停拍，不单列。

## 5. 可证伪判据（排名第一：C1）

若「emu 在 f22895 少执行一拍敌人更新」成立，应观测到：

1. emu 侧 `$2D(FrameCount)` 在 f22894→f22895 不变，f22896 才 +1（或 f22895 的
   `ens` 除 bit6 外与 f22894 逐字节相同）。
2. f22895 的 emu `$0400-$04FF` 与 f22894 的 emu 值相同（本产物只有 `ens`，这条可用
   现有帧表直接验；`$2D` 需另取 emu dump）。
3. 在 f22896 之后，两侧 bit6 应在同一帧一起翻；若仍交替差，则 C1 不成立，转查
   `UpdateEnData05Bit6` 的调用门（可见性/状态分发）。

**否证**：若 emu `$2D` 在 f22895 已 +1 且 `ens` 不等于 f22894，则「停拍」假设不成立；
此时 C1 降为「data05 位源/可见性门差」，需重开取证，不沿用本文假设。

## 6. 边界与未覆盖

- **数据源边界**：产物 HEAD `847fac49` 早于 #152；f1574/f1575 的 `$0406/$0410` 差异
  在这份 trace 上不存在，本文不能用于验证 #166/#167 的修复效果。要覆盖 f1575，
  必须用当前 HEAD 重跑整片（本卡禁止），或等新整片产物。
- **地址边界**：只比 `$0400-$04FF`；`$0500-$07FF` 因 emu 未采集而无法比。
- **观测边界**：emu 行没有 `$2D`/`EnsExtra`/`$5A`，C1/C2 的「停拍」与「同源」只能到
  B；要升 A 需另采 emu 侧这些字段（新探针，不在本卡）。
- 本卡只新增本文档；`crates/`、`tools/`、`oracle/`、`data/status/` 零改动。

## 7. 复跑与自查

```bash
# 数据身份
sha256sum analysis/tas-100/rust/full.state.jsonl analysis/tas-100/coverage.json
cat analysis/tas-100/emu/seg-*.jsonl | sha256sum

# 前 10 帧（只读）
python3 - <<'EOF'
import json, glob
emu = {}
for p in sorted(glob.glob('analysis/tas-100/emu/seg-*.jsonl')):
    for line in open(p):
        d = json.loads(line); emu[d['f']] = d['w']['ens']
frames = []
for line in open('analysis/tas-100/rust/full.state.jsonl'):
    d = json.loads(line); f = d['f']
    if f <= 1575: continue
    r = d['w']['iram'][0x600:0x800]; e = emu.get(f)
    if e is None or r == e: continue
    addrs = [(0x400+i, e[2*i:2*i+2], r[2*i:2*i+2])
             for i in range(256) if r[2*i:2*i+2] != e[2*i:2*i+2]]
    frames.append((f, addrs))
    if len(frames) == 10: break
for f, addrs in frames:
    print(f, len(addrs), ' '.join(f'{a:03X}:{v}/{w}' for a, v, w in addrs))
EOF
```

预期：前 10 行与 §2 表逐格一致；第 1 行 8 B、第 2 行 3 B、其余 1 B。

## 8. 证据分级

| 结论 | 级 | 依据 |
|---|---|---|
| 产物身份/sha/帧数 | A | §1.1 的 sha256 与 `coverage.json::env` |
| 比较面只有 `$0400-$04FF` | A | `len(ens)=512`，`coverage.input.range="0400-04FF"` |
| 前 10 差异帧表 | A | §7 命令逐字节输出（本卡实跑） |
| C1「停拍」 | B | bit6 同帧全槽差 + 槽 4 移动停；缺 emu `$2D` 直证 |
| C2「C1 级联」 | B | type5/status2 实测；同源为推断 |
| h3 族归属 | C | 公式可解释 bit6，但空槽本帧不吻合；未证实 |

## 9. 来源指针

- `analysis/tas-100/coverage.json`（HEAD、range、first_divergence）
- `analysis/tas-100/emu/seg-*.jsonl`（`w.ens`，$0400-$04FF）
- `analysis/tas-100/rust/full.state.jsonl`（`w.iram`，$0100-$07FF）
- `crates/legacy-core/src/enemy/slot_cycle.rs:140-169`（bit6 写面）
- `crates/legacy-core/src/enemy/crawler.rs:29-31`（30FPS 移动门）
- `crates/legacy-core/src/memmap/object_slot_face.rs:116-120`（DATA05 位掩码）
- `docs/findings/h3-enemy-slot-residual.md` §2/§3（bit6 公式、X 运动相位，A/B 级）
- `docs/spec/f1575-fix-plan.md`（#166：$0410 载房窗相位）
- `docs/spec/door-window-fix-plan.md`（#167：$5A 尾游标）
