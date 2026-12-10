# 事件轴对齐方案（#479）：从根上处理 FC 相位差

> 结论：按地址的变化事件序列比较，能让 f484/f491 的**单帧 1B** 落在重复帧上，但**不能把整个 `$0440/$0450` 地址判成相位**：这两个地址的尾段分别出现 64/65 vs 63、98 vs 97 的永久缺口（窗口内不回头）。用“边界块的值必须是另一侧已出现过的重复值”这条可执行规则，9 个差异地址最终是 **4 phase_only / 5 payload_divergent**；`$0441` 的 x=199 缺口、`$0445/$0455` 的长停顿相位都显式留下。

## §0 事件轴的定义

一次**事件** = 某个状态字节从值 A 变为值 B。事件载荷是 `(addr, A, B)`，事件序号是它在该地址的变序中的位置；**帧号只作为事件时间戳，不参与相等判定**。

对 `$0400-$04FF` 每个地址独立做：

1. 按帧号升序扫两侧共有的帧，取该地址的值。
2. 只保留“值发生变化”的帧，得到序列 `[(f0,v0),(f1,v1),...]`；连续重复帧被压掉。
3. 先用 `difflib.SequenceMatcher` 在两侧**值序列**上求非相等 opcode，再把 opcode 分成边界/中段；**不先做朴素前缀/后缀裁剪**（那样会把真实差裁掉）。
4. 判定（可执行，见 §0.2）：
   - 任一非相等 opcode 在两侧都严格位于中间 ⇒ `payload_divergent`；
   - 边界 opcode 还要过“重复值”检查：它插入/删除的值必须**已经在该地址另一侧的序列里出现过**，才算 `phase_only`；否则是新值证据，仍判 `payload_divergent`。这条检查专门防止把“尾部永远少两个值”误判成相位。

这一步把“同一个写入晚/早”与“规则不同”分开：前者只改 `f`，后者改 `(addr,A,B)` 或事件个数。长周期（>窗口）的中间差不会被这条边界规则吞掉，会显式落到 `payload_divergent`，见 §2。

### §0.2 可执行判据（原样复跑）

```python
# /tmp/axis_check2.py；命令行：python3 /tmp/axis_check2.py /tmp/p477
import difflib, json, sys
base = sys.argv[1]
emu, rus = {}, {}
for line in open(base + '/emu-traces/frames.jsonl'):
    d = json.loads(line); emu[d['f']] = bytes.fromhex(d['w']['ens'])
for line in open(base + '/rust.state.jsonl'):
    d = json.loads(line); rus[d['f']] = bytes.fromhex(d['w']['iram'])[0x300:0x400]
frames = [f for f in sorted(set(emu) & set(rus)) if 440 <= f <= 620]
def events(m, a):
    out, last = [], None
    for f in frames:
        v = m[f][a - 0x400]
        if v != last:
            out.append((f, v)); last = v
    return out
def boundary_only(ev, rv, ops):
    for tag, i1, i2, j1, j2 in ops:
        if i1 > 0 and i2 < len(ev) and j1 > 0 and j2 < len(rv):
            return False                      # interior opcode
        if tag == 'insert':   vals = rv[j1:j2]; other = set(ev)
        elif tag == 'delete': vals = ev[i1:i2]; other = set(rv)
        else:                 vals = ev[i1:i2] + rv[j1:j2]; other = set(rv)
        if not set(vals).issubset(other):     # new value => not a duplicate
            return False
    return True
rows = []
for a in range(0x400, 0x500):
    E, R = events(emu, a), events(rus, a)
    ev, rv = [v for _, v in E], [v for _, v in R]
    if ev == rv: continue
    ops = [o for o in difflib.SequenceMatcher(a=ev, b=rv, autojunk=False).get_opcodes()
           if o[0] != 'equal']
    cls = 'phase_only' if boundary_only(ev, rv, ops) else 'payload_divergent'
    rows.append((a, cls, len(E), len(R), ops))
print('diff_addrs=%d phase_only=%d payload=%d' % (
    len(rows), sum(r[1] == 'phase_only' for r in rows),
    sum(r[1] == 'payload_divergent' for r in rows)))
for a, cls, ne, nr, ops in rows:
    print('%04X %-16s emu_n=%d rust_n=%d ops=%s' % (a, cls, ne, nr, ops))
```

## §1 用现有数据验证（f440–f620）

数据：`/tmp/p477`（FCEUX `emu-traces/frames.jsonl` 全帧 + Rust `rust.state.jsonl`；两侧 `$0400-$04FF` 逐字节取）。窗口内 **179 个共有帧**。判据脚本即 §0.2，原样复跑输出：

```
diff_addrs=9 phase_only=4 payload=5
0405 phase_only       emu_n=149 rust_n=153 ops=[('insert', 149, 149, 149, 153)]
0415 phase_only       emu_n=150 rust_n=152 ops=[('insert', 150, 150, 150, 152)]
0425 phase_only       emu_n=149 rust_n=153 ops=[('insert', 149, 149, 149, 153)]
0435 phase_only       emu_n=150 rust_n=152 ops=[('insert', 150, 150, 150, 152)]
0440 payload_divergent emu_n=26 rust_n=24 ops=[('delete', 24, 26, 24, 24)]
0441 payload_divergent emu_n=12 rust_n=13 ops=[('insert', 11, 11, 11, 12)]
0445 payload_divergent emu_n=47 rust_n=49 ops=[('insert', 1, 1, 1, 2), ('replace', 46, 47, 47, 49)]
0450 payload_divergent emu_n=58 rust_n=59 ops=[('insert', 58, 58, 58, 59)]
0455 payload_divergent emu_n=113 rust_n=115 ops=[('delete', 1, 2, 1, 1), ('replace', 112, 113, 111, 115)]
```

> 计数器对比：**只用“opcode 是否触边界”会得到 6/3**（把 `$0440/$0450` 判成相位）；加上“边界值必须在他侧已出现”的重复值检查后是 **4/5**。后者才把 `$0440` 尾部 64/65（Rust 最大 63）和 `$0450` 尾部 98（emu 最大 97）留成真差。

解读：

| 分类 | 地址 | 依据 |
|---|---|---|
| 边界相位 | `$0405/$0415/$0425/$0435` | 只有尾部 `insert`，且多出的 0/64 在本侧序列中反复出现 |
| 中段差 | `$0441` | 唯一 opcode 是 `insert` 在 index11（Rust 多 x=199，emu 无 199） |
| 中段差 | `$0445/$0455` | `$0445` opcode 在 index1 与 46–49；`$0455` 在 index1 与 112–115 |
| 尾部真差 | `$0440/$0450` | opcode 只在尾部，但 `$0440` 多出的 64/65 从未在 Rust 序列出现（Rust 停在 63）；`$0450` 多出的 98 从未在 emu 序列出现（emu 停在 97） |

**f471/f484/f491 的结论**：f484/f491 的**单帧 1B** 确实落在重复帧上（如 f490/f498/f506/f514 整页相等），但承载它们的 `$0440/$0450` 地址在尾段还有永久缺口；所以只能用“帧级相位”解释这些单帧，不能把地址级序列判成 `phase_only`。f471 的 data05/`$0440` 也有相位成分，但 `$0441` 的 x=199 缺口让该地址保持 `payload_divergent`。**事件轴解决了“同一写入晚几帧”，但没有解决“尾部永久少几个值”**；后者必须在报告里继续作为 payload 出现。

## §2 事件轴仍不能吸收的反例（最小失败样例：长停顿相位）

取 `$0445`（slot4 data05）在 f510–f600：

| f | emu | rust |
|---|---|---|
| 514 | 1A | 1A |
| 515 | 5A | 5A |
| 516 | 1A | **18** |
| 517 | **58** | 18 |
| 520 | 58 | 18 |
| 540 | 58 | 18 |
| 600 | 58 | 18 |

两侧前面的事件序列相同，f516 之后 emu 到 0x58、Rust 到 0x18。要特别说明：**这不是永久载荷差**——扫描到 f700 可看到两侧在 f677 重新同相（24/88 交替）；它是一段约 160 帧的长停顿相位。事件轴仍会把它报成 `payload_divergent addr=$0445 event_index=46 emu=0x58 rust=0x18 first_frame=517`（index 按 f440–620 扫描窗 0 基），因为变序中段反向。这正是本方案的边界：**边界规则只能吸收短相位，长停顿相位需要升级成“周期同余”判定**，不能宣称事件轴万能。`$0455` 同理（f582 后反向，f677 同相）。

`$0441` 的 x=199 事件是第二个反例：要么是 Rust 在某个未观测帧里跳过了 199（采样缺口），要么是两侧速度/夹紧规则不同。事件轴也不能把它当相位吞掉；必须显式列为 `unobserved_gap` 或 `payload_divergent`，让人决定。

## §3 与工具现状的对比

`tools/tas_replay_diff.py replay --align execution`（#464/#446）现在做的是：

- 判等面仍是**逐帧整页**（`frames` 轴）或输入变更帧（`updates` 轴），`--axis` 只有这两个值；
- `--align execution` 只改**报告口径**：用首个 `$0451=0x80` 的 `boot_prefix_offset` 报“execution_first_divergence”，不把两侧帧映射成事件序列（`tools/tas_replay_diff.py:1243-1249`、`:2012-2015`）；
- `--profile` 吸收的是**帧窗口**，不是事件；所以它对 8 帧拍只能逐段打地鼠。

已有可复用件：`tools/tas_exec_align.py` 的解析/状态向量/退出码/locator-only 契约；`tools/tas_replay_diff.py` 的 FCEUX/Rust 双侧加载与报告 schema。缺的是**按地址事件提取 + 边界裁剪 + 载荷比对**。

### §3.1 与 `tas_exec_align.py` 的逐项对比

| 能力 | `tas_exec_align.py`（#446） | 本方案 |
|---|---|---|
| 输入 | 状态向量 `area/y/x/sx/mr/room`（6 个数/帧） | 每个地址的变序事件 `(addr,A,B)` |
| 对齐 | `align()` 单序列 cost LCS，`--band` 默认8、`--max-lag-fraction` 0.05 | 每地址独立变序 + 非相等 opcode 边界/中段判别 |
| 锚 | `--anchor-first-engine`（首个 MR==3 两侧各丢前缀） | 全局 boot_prefix + 每地址首值/尾值 |
| 输出 | `first_unmatched`、`lag_events/lag_fraction`、`truncated_*`；`locator_only=true` | `phase_only` / `payload_divergent` / `unobserved_gap` |
| 退出码 | 0 identical / 3 lag_only / 1 divergent|truncated|over_budget / 2 输入错 | 建议同样映射 0/3/1/2（phase_only 记 3） |
| 复用 | 可直接复用 `align()`、`--band` 语义、退出码 | 新增逐地址事件提取、载荷比较、边界判别 |
| 局限 | 只比定位向量，不覆盖 `$0405/$0400-$04FF` 其余地址 | 不覆盖 L0 执行事件；长停顿相位仍会报中段差 |

卡面写法「`tas_exec_align --align execution`」是笔误：`tas_exec_align.py` 没有 `--align` 参数，实际是 `--anchor-first-engine`（见上方 `tools/tas_exec_align.py:274`）。`--align execution` 属于 `tas_replay_diff.py replay`，两者不是同一个工具。

## §4 接口草案

```bash
python3 tools/tas_replay_diff.py replay \
  --inputlog movies/lordtom-metroid-100p.inputlog --frames 2400 --start 1 \
  --axis events --event-range 0400-04FF --event-boundary-trim \
  --allow-rust-missing --out /tmp/events
```

报告新增：

```json
{
  "event_axis": {
    "range": "0400-04FF",
    "events": {"emu": 482, "rust": 499},
    "phase_only": [{"addr": "$0405", "kind": "tail_duplicate", "emu_events": 149, "rust_events": 153}],
    "payload_divergent": [{"addr": "$0445", "event_index": 46, "emu": 88, "rust": 24, "first_frame": 517}],
    "unobserved_gap": [{"addr": "$0441", "value": 199, "present": "rust", "missing": "emu", "gap_frames": [482, 483]}]
  }
}
```

退出码：0=事件序列全等；3=仅 `phase_only`（边界/重复帧）；1=有 `payload_divergent` 或未解释的 `unobserved_gap`；2=输入/格式错。报告必须带 `locator_only` 字段，不能直接进 baseline。

## §5 落地顺序（不改 crates）

1. **只读提取器**：在 `tools/tas_replay_diff.py` 加 `--axis events`，按 §0 构建每地址事件序列，先只输出 `events` 计数与首差；单测用 `/tmp/p477` 固定样例断言 f440–500 的 9 个差异地址分类。判据：`pytest tools/tests -k event_axis` 绿，且现有默认 `--axis frames` 报告字节不变。
2. **边界 opcode + 重复值检查**：实现 §0.2 的判定（不做朴素首尾裁剪）；把 f440–620 的 9 个地址分别归到 `phase_only`/`payload_divergent`/`unobserved_gap`。判据：`--axis events` 在该窗口报 `phase_only` **4** 个（`$0405/$0415/$0425/$0435`）、`payload_divergent` **5** 个（`$0440/$0441/$0445/$0450/$0455`），与 §1 原样输出一致。
3. **长期窗口验证**：整片 120540 帧跑一次 events 轴，列出所有 `payload_divergent`；要求 `$0445` 落在 f517、`$0441` 报 199 缺口。判据：整片报告可生成，不 OOM；帧轴默认读数完全不变。
4. **接入回归**：只在 `parity tas` 的报告侧新增 events 段；baseline 仍用帧轴，events 先观察两轮，不允许它替帧轴判红。判据：`python3 tools/parity.py tas --frames 2400 --start 1` 的默认输出与改动前 sha 相同。

## §6 边界与风险

- 事件轴只能处理“同一地址、同一变序”的相位；地址内的事件载荷不同（§2）和事件个数不同（`$0441`）必须留下，不能为了全绿吞掉。
- Rust state 有缺帧（`rust_missing`）。事件提取必须把这些帧当**观测空洞**，不能把洞两侧的值误当一次事件，也不能把只在空洞内发生的变化算成“只在一侧的事件”。
- 当前窗口 f440–500 小；整片会有大量地址/事件，报告要做上限与摘要，避免 JSON 爆炸。
- 不改变 `tools/tas_replay_diff.py` 的默认帧轴判据，也不改 `crates/`；events 轴先在报告侧观测。
- 本文只写本文件；`tools/`、`crates/` 零改动；`check` PASS25/0/3/1。
