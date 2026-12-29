# 门径载房窗 3 帧 vs 2 帧：调用次数差与修复规格

> 任务 #167。写面：本文件。`crates/`、`tools/` 零改动。
> 结论先行：**卡面「3 vs 2 由调用次数差 1 造成」不成立**。调用次数确实差 1 次，
> 但它只负责 `$5A` 尾游标晚一步（约 0.8–1.0k clc，<3% 帧），**不足以改变掉帧数**；
> `$2D` 少冻一帧的原因是载房工作量少算 5578 clc（#164），与本卡这次调用无关。
> 修复必须分两步、按序落地，且不能把这次调用计入 5578（会重复计）。

## 0. 结论表

| 问题 | 实测/证据 | 结论 |
|---|---|---|
| emu 窗 3 帧？ | `$2D` f1571–1574 = 9/9/9/9，f1575=A；`$5A` f1572=24、f1573=24、f1574=F1 | 是，冻结 1572/1573/1574 三帧 |
| rust 窗 2 帧？ | rust 状态行缺 f1572、f1573；f1571=9、f1574=A | 是，只吞两拍 |
| 窗内 `SetupRoom` 调用次数 | ROM 1/0/1（窗第 1/2/3 帧），第 3 帧那次走 `AttribTableWrite` | 共 2 次 |
| rust 窗内调用次数 | `setup_room` 1 次；相位 1 不再调用；窗末只 `$5A←$F0`，attrib 0 次 | 共 1 次，**少第 3 帧那次** |
| 少的那次值多少 | `AttribTableWrite` F0→F1 走 `WritePPUAttribTbl`：32 字节循环 | 约 0.8–1.0k clc，**0 clc 计入 5578** |
| 3 vs 2 的真因 | `(28454+55308)/29780=2`；要 3 帧需 work≥60886 | 缺口 5578，归 #164 三块 |
| 修复 | ①落 #164 周期修正（dropped 3）②窗末补 1 次 `attrib_table_write` | 两步缺一不可，见 §4 |

## 1. 复现：两侧 `$2D` 与 `$5A`

### 1.1 命令

```bash
# emu 侧：同一 inputlog 跑到 1600 帧，watch 计时器与房号
cat > /tmp/probe167win.txt <<'DSL'
name probe167win
frames 1600
inputlog movies/lordtom-metroid-100p.inputlog
watch_range 002D-002D Timer1
watch 005A RoomNumber
watch 001D GameMode
watch 001E MainRoutine
DSL
python3 tools/scenario_run.py run /tmp/probe167win.txt

# rust 侧：复用 #166 的逐帧状态（含 zp 256B，$2D=索引 0x2D、$5A=索引 0x5A）
python3 - <<'PY'
import json
r={json.loads(l)['f']:json.loads(l)['w']['zp'] for l in open('/tmp/r166/rust.state.jsonl')}
for f in range(1568,1578):
    z=r.get(f)
    print(f, '-', z[0x2D:0x2E] if z else None, z[0x5A:0x5B] if z else None)
PY
```

> rust 侧状态文件取自 #166 的 `replay --range 0400-04FF --out /tmp/r166`（同 inputlog、
> `--allow-rust-missing`）。若 `/tmp/r166` 被清理，用同命令重跑 2200 帧即可再生成；
> 不要用 `--range` 指 `002D`，工具判等面只允许 `$0100-$07FF`。

### 1.2 读数

| f | emu `$2D` | rust `$2D` | emu `$5A` | rust `$5A` |
|---|---|---|---|---|
| 1568 | 06 | 06 | FF | FF |
| 1569 | 07 | 07 | FF | FF |
| 1570 | 08 | 08 | FF | FF |
| 1571 | 09 | 09 | FF | FF |
| 1572 | **09** | （缺行） | **24** | （缺行） |
| 1573 | **09** | （缺行） | **24** | （缺行） |
| 1574 | **09** | 0A | **F1** | F0 |
| 1575 | 0A | 0B | F1 | F2 |
| 1576 | 0B | 0C | F3 | F4 |
| 1577 | 0C | 0D | FF | FF |

读法：
- emu 在 1572–1574 三帧里 `$2D` 恒 9（`$2D` 只在主循环完成一次迭代时 +1）；
  rust 只有两拍被吞（1572/1573 无状态行），到 1574 已恢复并 +1 成 0A。
- `$5A` 是尾游标：emu 在 1574 已是 F1（装载帧末推进一格），rust 停在 F0；
  此后 rust 每帧推进两格，整体比 emu 早一格（F4 vs F3），到 FF 才重新合流。
- 这两条是**两个独立缺陷**：`$2D` 差来自掉帧数，`$5A` 差来自窗末少一次 attrib 调用。

## 2. 调用次数差：ROM 逐帧调用点与次数

探针（取指级，`cputrace`）。下表所有地址都在 bank07：`SetupRoom 07:EA2B`、
`AttribTableWrite 07:EA13`、`CheckUpdateNameTable 07:E54A`、`DrawRoom 07:EAAA`、
`DeleteOffscreenRoomSprites 07:EC9B`、`ScanForItems 07:ED98`：

```bash
cat > /tmp/probe167ct3.txt <<'DSL'
name probe167ct3
frames 1600
inputlog movies/lordtom-metroid-100p.inputlog
watch_range 002D-002D Timer1
watch 005A RoomNumber
cputrace EA2B      # SetupRoom
cputrace EA13      # AttribTableWrite
cputrace E54A      # CheckUpdateNameTable（每个滚动像素一次）
cputrace EAAA      # DrawRoom（画一个对象后落回自身）
cputrace EC9B      # DeleteOffscreenRoomSprites
cputrace ED98      # ScanForItems
ctwindow 1565 1585
DSL
python3 tools/scenario_run.py run /tmp/probe167ct3.txt

python3 - <<'PY'
import re,collections
rows=collections.defaultdict(collections.Counter)
for line in open('analysis/traces/probe167ct3.cputrace.log'):
    m=re.search(r'f=(\d+) memop=([0-9A-F]{4})',line)
    if m: rows[int(m.group(1))][m.group(2)]+=1
for f in sorted(rows): print(f,dict(rows[f]))
PY
```

实测（本跑日志帧标签=比较帧+14；下表按窗内第 1/2/3 帧归一，不跨源相减）：

| 窗帧 | 比较帧 | 日志 f | `E54A` | `EA2B` | `EA13` | `EAAA` | `EC9B` | `ED98` |
|---|---|---|---|---|---|---|---|---|
| 1 | 1572 | 1586 | 1 | 1 | 0 | 3 | 1 | 1 |
| 2 | 1573 | 1587 | 0 | 0 | 0 | 9 | 0 | 0 |
| 3 | 1574 | 1588 | 1 | 1 | **1** | 5 | 0 | 0 |

解释（A）：
- 窗第 1 帧：`CheckUpdateNameTable → SetupRoom` 完整壳（`DeleteOffscreenRoomSprites`、
  `ScanForItems`、查 RoomPtr、`InitTables`、`DrawRoom`），开始画 3 个对象。
- 窗第 2 帧：**没有新的 `SetupRoom`**——同一个调用还停在 `DrawRoom` 循环里（NMI 打断后恢复），
  本帧又画 9 个对象。所以「每帧都调一次 SetupRoom」是错觉，计数是 1/0/1。
- 窗第 3 帧：先画完剩下 5 个对象（`DrawRoom` 第 17 次落回时读到 `$FF`→`EndOfRoom`），
  同帧后续的滚动调用再进一次 `SetupRoom`，此时 `$5A` 已被 `EndOfRoom` 置 `$F0`，
  于是走 `AttribTableWrite`（`EA13`）一次 → `$F0→$F1`。
- 窗后（日志 1590 起）：每帧 `E54A`×2、`EA2B`×2；`$F1` 帧两次都进 `EA13`（→F3），
  `$F5` 起 `EA13` 不再命中（`RoomFinished`），`$5A` 到 FF。

## 3. Rust 侧调用点与次数

| 窗帧 | Rust 动作 | 位置 | 调用次数 |
|---|---|---|---|
| 1 | 探测到新请求 → `setup_room`（一次跑完整壳+全房）→ 开窗 → `iter_bogged(dropped)` | `world/camera/scroll.rs:47-49`、`:77-84` | `setup_room` 1 |
| 2 | 相位 1：`else if mem.room_load_phase != 1` 为假 → 不调用 | `world/camera/scroll.rs:57` | 0 |
| 3 | 帧门 `phase 1→2`：只 `MemRoomNumber($5A)=$F0`，**明确不做 attrib 调用** | `world/room_load.rs:236-243`（注释 `[EXP-119B] …只置 $F0，不做 attrib 调用`） | 0（少的那一次） |
| 4 起 | 相位 2：每个滚动调用 `setup_room` → `attrib_table_write` + tail+1 | `world/camera/scroll.rs:62-66`、`world/room_load.rs:275-280/295-307` | 2/帧 |

所以 `SetupRoom` 计数：ROM **1/0/1**，Rust **1/0/0**；差的一次精确落在**窗第 3 帧的
`AttribTableWrite`（`$F0→$F1`）**，不是掉帧本身。Rust 这段偏差的直接后果就是 §1.2 的
`$5A` 序列（1574 F0 vs F1，此后早一格）。

## 4. 与 #164 账对齐：这次调用不在 5578 里

#164 的缺口分解（`docs/findings/load-shell-1300.md`）：

| 项 | clc | 是否含本卡这次调用 |
|---|---|---|
| ROW 30→72（46 行 ×42） | 1932 | 否（绘制行开销） |
| C4 未归因（上界−实测） | 1824 | 否 |
| `LOAD_SHELL` 少算（1300→3122） | 1822 | 否（壳=删屏外+特项扫描+指针/选RAM；attrib 写点在 `EndOfRoom` 之后，不在壳内） |
| **合计** | **5578** | — |

因此：**本卡这次调用的 5578 贡献 = 0 clc**；它发生在装载完成之后的同一帧，
属于「尾游标第一步」，不属于载房工作量。把它加进 5578 会与 SHELL 重复计。

它的量级（B 级估算）：`AttribTableWrite` → `WritePPUAttribTbl` 写一行的循环是
`lda ($00),y / jsr WritePPUByte / iny / dec $04 / bne` 共 32 次，约 `32×21≈672c`，
加固定段约 150c ⇒ **约 0.8–1.0k clc**，不到一帧（29780）的 3.4%。
即使把它加进 work，`55308+1000=56308` 仍 <60886，`dropped` 还是 2
——**数值上证明它不是掉帧原因**。

## 5. 修复规格（两步，按此顺序）

### 第一步（帧数）：落 #164 三块周期修正

不改本卡的代码，只按 #164 改常量/归因：

```text
LOAD_ROW  30 → model_draw_struct_row()（72）        # +1932
LOAD_SHELL 1300 → 3122                              # +1822（闭环反推值，见 #164）
C4 的 1824 按 #164 §4 落地                           # +1824
=> work=60886, dropped=floor((28454+60886)/29780)=3
```

禁忌：不许改 `LOAD_BASE_CYCLES`（28454）、不许改 `iter_bogged` 的 `.max(1)`、
不许按帧号/房号特判、不许放宽判等阈值。这一步单独落地时，预测 `$2D` 窗变三拍、
`$5A` 仍在窗末停 F0（见 §6 P1）。

### 第二步（尾游标）：窗末补一次 attrib

在 `crates/legacy-core/src/world/room_load.rs` 的 `room_load_gate_step` 相位 1 分支，
把「只置 F0」改成「置 F0 后立刻走一次 `attrib_table_write`」：

```rust
// world/room_load.rs, room_load_gate_step(), match 1 =>
mem.room_load_phase = 2;
mem.room_load_tail = 0;
mem.set_room_number(0xF0);
// ROM：装载完成的同一帧，后续滚动调用会再进 SetupRoom，
// 因 RoomNumber>=F0 而走 AttribTableWrite 一次（$F0→$F1）。
// 现实现只置 F0，导致尾游标晚一格。补这一次、只补一次。
crate::world::room_draw::attrib_table_write(mem);
mem.room_load_tail = mem.room_load_tail.saturating_add(1);
true
```

- **加在哪一帧**：`dropped` 修正后的第一个非 bogus 帧（对应 emu f1575）的帧门。
- **加几次**：1 次，无条件（`$5A` 在窗末必然是 `$F0`；`AttribTableWrite` 的 `$F0` 格
  在 ROM 里就是 `inc→F1`，不是空转格）。
- 不复用 `advance_room_load_tail` 吗？可以复用（它正是 `attrib_table_write + tail+1`），
  但**不要**再额外调 `setup_room`——否则会把 `DeleteOffscreen/ScanForItems` 也重跑一遍。
- 与 f1575 修复的先后：先 #164 周期（否则窗只有两拍，补 attrib 会把 F1 提前一帧），
  再本步。两步都落地后，窗第 3 帧 `$5A=F1` 才与 emu 对齐。

## 6. 可证伪预测

| 级 | 变更 | 预测 | 否证判据 |
|---|---|---|---|
| P0 | 现状 | `$2D` 窗两拍（1572/1573 缺行），1574=0A；`$5A` 1574=F0 | 若实测窗已三拍或 1574=F1，本文读数被推翻 |
| P1 | 只落 #164 周期 | 1572–1574 三拍被吞（Rust 无状态行，等价 emu 的 9/9/9），1575 首行 `$2D`=0A=A；`$5A` 窗末仍 F0，1576 起比 emu 早一格 | 若仍两拍 ⇒ #164 的 5578 归因假；若窗末已 F1 ⇒ 本次调用不是缺失点 |
| P2 | P1 + 窗末补一次 attrib | 窗末 `$5A`=F1（与 emu 1574/1575 序列对齐）；下一帧两次滚动后 F3；1577 两侧 FF；首分歧不得前移到 f1575 之前 | 若 F1 后仍早一格 ⇒ 尾段每帧调用次数也错（另案）；若首分歧前移 ⇒ 补调用改了绘制时序，回退 |

注意 P2 的验收口径：Rust 在 1572–1574 三帧是**无状态行**（bogus 迭代），
不是输出 `$2D=9` 三行；与 emu 的「有行但值停 9」在比较面上等价。
若要求逐行对齐，那是截图腿的采样口径（另一张卡），不在本规格内。

## 7. 边界与未覆盖

- `$2D` 只取低 8 位；窗内不会溢出，但长片比较不要用它做全局帧号（见 findings 注）。
- cputrace 的帧标签与比较帧有固定偏移（本跑 +14），本文只用**同一次运行内的窗内相对
  帧**做调用计数，不把日志帧号直接当比较帧。
- 窗第 3 帧 `$5A` 从 F0→F1 由 `EndOfRoom` 与后续滚动调用的**同帧先后**决定；本文用
  调用计数证明「有一次 EA13」，未插桩到 NMI 边界去量它的精确 clc（B 级估算）。
- `AttribTableWrite` 的 `$F0` 格为什么不是 `ExitSub`：`inc` 后是 `$F1`，`and #$0F=1`，
  表项 1 就是 `WritePPUAttribTbl`；所以这一次不是空转。
- 本文不改 `crates/`；落地卡请另开，写面至少含 `world/room_load.rs`，并按 §6 P2 验收。

## 8. 证据分级

| 结论 | 级 | 依据 |
|---|---|---|
| `$2D` emu 9/9/9/9→A，rust 缺 1572/1573、1574=A | A | `probe167win.frames.jsonl` + `/tmp/r166/rust.state.jsonl` 实读 |
| 窗内 `SetupRoom` 计数 1/0/1、第 3 帧有 `EA13` | A | `probe167ct3.cputrace.log` 逐条 |
| Rust 窗末只置 F0、不做 attrib | A | `world/room_load.rs:236-243` 源码 |
| 本次调用不在 5578、clc≈0.8–1.0k | B | 指令循环 32×21c 手算 + #164 分项表；未做 CPU 周期插桩 |
| 3 vs 2 的帧数由 work 决定 | A | `(28454+55308)/29780=2` 与 #164 实测 |

## 9. 复跑清单

```bash
python3 tools/scenario_run.py run /tmp/probe167win.txt     # $2D/$5A 逐帧
python3 tools/scenario_run.py run /tmp/probe167ct3.txt     # 调用计数
python3 - <<'PY'
print('frames needed for 3:', 3*29780-28454, '(=60886)')
print('current:', 28454+55308, '=>', (28454+55308)//29780)
print('add attrib 1000:', 28454+55308+1000, '=>', (28454+55308+1000)//29780)
PY
```

期望输出：`60886`、`83762 => 2`、`84762 => 2`（最后一行证明补调用本身不足以翻帧）。
