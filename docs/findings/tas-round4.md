# TAS 100% 第四轮：整片 120540 帧对拍与首分歧/丢帧账本复核（#124）

> 卡片：#124。判等面：`$0400-$04FF`（`Ens` 6 槽 × 16 B）。
> 干净树：`/home/peng/workspace/wt-124`，分支 `lane/124`，`HEAD = 911cc6ae`（含 #121 载房尾游标状态机、#123 受伤链规格/单测、#122 f1301 定界文档、#118 载房窗修正）。
> 本文只写读数与结论；`crates/` 零改动，未改任何覆盖率/容差判据。

## 0. 结论（三行）

1. **整片跑通**：120540/120540 帧、13 段、失败段 0（wall 约 37 分钟）。首分歧 **f1301 `$0454`**（`offset=84`，emu `0x00` / rust `0x20`，2 字节）——**没有后移**，与 #122 定界轮的基准逐字节一致。
2. **为什么没后移（A 级）**：#122 是「定界 + 可证伪预测」卡，**没有代码落地**；本轮 `crates/` 与它取证时的行为面相同，所以位置不动是**预期结果**，不是「修复未生效」。要移动它，必须先做 #122 预测的下一步取证（`07:F2CA` 读断点：f1301 是否真的没有命中槽 5）。
3. **丢帧账本**：`≤f1573` 仍是 **27 / 27、逐帧 XOR = 0**；**f1574 门径窗仍是 3 vs 2**（emu 丢 1572/1573/1574，rust 丢 1572/1573）⇒ **#121 未改变这一窗**。本轮找到它未改的原因（见 §4），并把修复建议收窄到一处。

## 1. 环境、命令与产物指纹

| 项 | 值 |
|---|---|
| HEAD | `911cc6ae1f1dc01f072921a3b13248e43b1d2efa`（`env.git_head`，`git_dirty_crates=[]`） |
| rust 二进制 | `rust_screenshot` sha256 `80b3d962271b0a30f1de9f65fd70891108994cc9e8a27ac5bbfa820898d40f51` |
| 命令 | `python3 tools/tas_replay_diff.py replay --inputlog movies/lordtom-metroid-100p.inputlog --segments 10000 --out /tmp/r124/full --allow-rust-missing --timeout 900` |
| 帧数 | 120540（inputlog 全长） |
| 段 | 13 段 × 10000 帧（末段 540） |
| 产物 | `/tmp/r124/full/coverage.json` sha256 `d99de2e39a60f2662e376c159f21689d7c7390ee61cdad7f33e902399995fad8`；`rust/full.state.jsonl` sha256 `a95d9c1fc02b8a086bc826851d549c11d91ce6d4bf500184e9bf7cc11f2cc633`（120284 行） |
| wall | 13 段执行合计 **2159.6 s**（≈36.0 min），含启动/收尾约 37 min；逐段 178.5 s（末段 20.7 s） |
| 退出码 | `0`；日志尾行 `段 13/13 已跑；到帧 120540/120540；失败段 0；分歧段 13；首个真实分歧 f1301 $0454` |

`deterministic = true`、`coverage_pct = 100.0`（覆盖率＝跑到的帧占整片，不代表内容相等）。

## 2. 逐段内容对拍统计

| 段 | 帧区间 | 状态 | 可比帧 | 分歧帧 | 段首分歧 |
|---:|---|---|---:|---:|---:|
| 0 | 0–10000 | diverge | 9932 | 8655 | **1301** |
| 1 | 10000–20000 | diverge | 10001 | 10001 | 10000 |
| 2 | 20000–30000 | diverge | 9964 | 9964 | 20000 |
| 3 | 30000–40000 | diverge | 10001 | 10001 | 30000 |
| 4 | 40000–50000 | diverge | 9965 | 9965 | 40000 |
| 5 | 50000–60000 | diverge | 10001 | 10001 | 50000 |
| 6 | 60000–70000 | diverge | 9955 | 9955 | 60000 |
| 7 | 70000–80000 | diverge | 9953 | 9953 | 70000 |
| 8 | 80000–90000 | diverge | 9985 | 9985 | 80000 |
| 9 | 90000–100000 | diverge | 9955 | 9955 | 90000 |
| 10 | 100000–110000 | diverge | 9923 | 9923 | 100000 |
| 11 | 110000–120000 | diverge | 9964 | 9964 | 110000 |
| 12 | 120000–120540 | diverge | 541 | 541 | 120000 |

内容相等帧合计 **1277 帧**（全在段 0 的 f1–f1300），之后所有可比帧都因 f1301 的状态分歧而不同——这符合「首个内容分歧之后下游全不同」的既有模型，不是新问题。

## 3. 与历史轮次的对照

| 轮次 | 树 | 判等面 | 首分歧 | 说明 |
|---|---|---|---|---|
| 第三轮（`analysis/tas-100`） | 旧 HEAD（`#118/#121/#122` 之前） | `0400-04FF` | **f22895 `$0405`**（emu 90 / rust 26，8 B） | 当时门链与载房窗都还是旧形态 |
| #122 定界轮 | `811bbbca` 前后 | `0400-04FF` | **f1301 `$0454`**（emu 0 / rust 32，2 B） | 该轮把首分歧**提前**并定界为「Rust 多判一次武器命中」 |
| **本轮（#124）** | `911cc6ae` | `0400-04FF` | **f1301 `$0454`**（emu 0 / rust 32，2 B） | 与定界轮逐字节一致 ⇒ **未后移** |

> 与第三轮的 f22895 不可直接比「后移/前移」：两轮的树不同（本轮已含 #118 的载房窗修正与 #121 的尾游标状态机），首分歧从「更晚的位置」变成「更早的位置」是中间修复暴露出来的，不是回归。

## 4. 丢帧账本与 f1574 门径窗（本轮重点）

取数口径与 `docs/findings/fc-drop-accounting.md` §8 完全一致：

- emu 侧：`analysis/traces/fcdoor.frames.jsonl`（1700 帧探针，watch `002d 0056 0058 001e 001a 005a`）相邻帧 `$002D` 相等 ⇒ 该帧没推进迭代；
- rust 侧：本轮 `rust/full.state.jsonl` 缺行 ⇒ 该帧迭代被吞（一行=一次迭代）。

```
emu  drops ≤f1573 = 27   rust drops ≤f1573 = 27   XOR = 0      ← 逐帧集合相同
emu  drops ≤f1700 = 28   rust 窗口起点状态与 emu 逐字节相同（见下表）
f1574 窗口：emu 丢 1572/1573/1574（3 帧） vs rust 丢 1572/1573（2 帧）
```

窗口起点前后逐帧（`$56/$58/$5A/$2D`；`$5A` 是 `RoomNumber`，`$2D` 是 FrameCount。`fcdoor` 探针的 watch 值是十进制，本表已换算成十六进制）：

| 帧 | emu `$56` | emu `$58` | emu `$5A` | emu `$2D` | rust `$56` | rust `$58` | rust `$5A` | rust `$2D` |
|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| 1568 | $81 | $11 | $FF | $06 | $81 | $11 | $FF | $06 |
| 1570 | $81 | $11 | $FF | $08 | $81 | $11 | $FF | $08 |
| 1571 | $01 | $11 | $FF | $09 | $01 | $11 | $FF | $09 |
| 1572 | $01 | $11 | **$18** | $09 | —（吞） | — | — | — |
| 1573 | $01 | $11 | **$18** | $09 | —（吞） | — | — | — |
| 1574 | $01 | $11 | $F1 | $09 | $01 | $11 | $F0 | $0A |
| 1575 | $01 | $11 | $F1 | $0A | $01 | $11 | $F2 | $0B |

读法：**窗口起点（f1571）两侧逐字节相同**，所以这 1 帧差不是「上游内容分歧的下游」，而是**载房窗本身少吞一拍**。emu 在 1572–1574 三帧里完成「门径载房 + 一次额外的 `AttribTableWrite`」，rust 在 1572–1573 两帧就结束（`$5A=0xF0` 在 1574 才出现）。

> 【2026-11-27 更正】本节原把「`phase==2` 分支不推进」写成「注释里的补偿没有实现」。更正：**推进点是 2026-11-27 契约主动搬到每次滚动调用（`check_update_name_table → setup_room → advance_room_load_tail`）**，不是漏实现；`phase==2` 里那段「故在尾段第一拍补推一格」是**过期注释**。窗口仍短一帧的机制因此不在 `gate_step`，见 §8。

### 4.1 为什么 #121 没改变它（A 级代码证据）

`crates/legacy-core/src/world/room_load.rs:234` 的 `room_load_gate_step`：

- `phase == 1` 分支：冻结窗结束 → 置 `phase=2`、`tail=0`、`RoomNumber←0xF0`，返回 `true`；
- `phase == 2` 分支：只有 `room_number()==0xFF` 的收尾判断，其余路径**只返回 `true`**；
- 该文件 **全文没有读 `$0056`（DoorEntryStatus）**——`grep -n "\\b56\\b" crates/legacy-core/src/world/room_load.rs` 无命中。

也就是说，代码注释里写的「门入场时 `room_load_tail==2 && $56 != 0` 多补一格尾段」**只有注释、没有实现**；#121 把 `advance_room_load_tail` 改成「一次调用推一格」（对齐 `AttribTableWrite ; 07:EA13`），但**没有新增门径的那一次补推**，所以门径窗口长度不变。

## 5. 可复跑性（第二次运行）

同一命令、同一树、重新起跑两次（各 2400 帧，覆盖到 f1301）：

```
python3 tools/tas_replay_diff.py replay --inputlog movies/lordtom-metroid-100p.inputlog \
  --frames 2400 --out /tmp/r124/rr1 --allow-rust-missing        # 53.91 s
python3 tools/tas_replay_diff.py replay --inputlog movies/lordtom-metroid-100p.inputlog \
  --frames 2400 --out /tmp/r124/rr2 --allow-rust-missing        # 53.80 s
```

两次日志尾行逐字相同：`首分歧 {'frame': 1301, 'field': '$0454', 'offset': 84, 'emu': 0, 'rust': 32, 'diff_bytes': 2}`（各比较 2369 帧、分歧 1092 帧）。

整片复跑另做了 `--resume` 校验（段结论绑定 rust 腿锚后才会跳过）：

```
python3 tools/tas_replay_diff.py replay … --segments 10000 --out /tmp/r124/full --resume
→ seg 0..12 全部「已完成（diverge，--resume 跳过）」；段 13/13；首个真实分歧 f1301 $0454
```

## 6. 下一条建议（只给一条，不扩范围；**机制表述已被 §8 更正，先看 §8 再动手**）

**卡：门径载房窗补一次 `AttribTableWrite`（`world/room_load.rs`）**

- 改动点：`room_load_gate_step` 的 `phase == 2` 分支，在「`tail==2 && DoorEntryStatus($0056)!=0`」时补调一次 `crate::world::room_draw::attrib_table_write(mem)`（即 `advance_room_load_tail` 的一次推进），其余路径不动。
- 验收（三条，全部机械可判）：
  1. `f1574` 窗口长度：rust 变为丢 1572/1573/1574 三帧（与 emu 同集合）；用 `fcdoor.frames.jsonl` 与新跑 rust 腿复算，XOR(≤f1574)=0；
  2. `≤f1573` 的 27/27 XOR=0 **保持**（不得为凑窗口而改动开机段）；
  3. **首分歧仍应是 f1301 `$0454` 2 字节**——若它提前或后移，说明补推影响了内容面，必须停下来重新定界，不能把它当成功。
- 不改任何覆盖率/容差判据；L4 `run-all` 维持 ≥171/172。

## 7. 边界

- 本轮 `crates/` 零改动；只新增本文件。
- 未使用 `--resume` 作为主跑（主跑从零起跑）；`--resume` 仅用于 §5 的第二次校验。
- `f1301` 的内容分歧归属与取证路线引用 #122（`docs/findings/tas-divergence-f1301.md`），本文不重复。

## 8. 【2026-11-27 更正】§4.1 的机制表述与 §6 的取证顺序

对影验收时把 §4.1 的 grep 原样核了一遍，核出的结论与我的措辞有一处实质差别，必须原地更正：

```
$ grep -n '"'"'\b56\b'"'"' crates/legacy-core/src/world/room_load.rs
20: ... 四清（DoorEntryStatus=$56/...）
258/262: 注释里的 $0056（说明文字）
469/471/473: 测试断言里的格式化串
$ grep -rn "attrib_table_write" crates/legacy-core/src/
crates/legacy-core/src/world/room_load.rs:278:    crate::world::room_draw::attrib_table_write(mem);
crates/legacy-core/src/world/room_draw.rs:940: pub fn attrib_table_write(...)
```

`room_load.rs:278` 就是 `advance_room_load_tail` 里的那一次调用，它的调用者是 `setup_room`（`:304`），而 `setup_room` 由 `camera/scroll.rs` 的 `check_update_name_table` 在每次滚动调用里走——**推进点已经存在**，只是不在 `room_load_gate_step`。

同一文件 `:459-473` 的测试 `tail_does_not_step_in_gate_step_even_for_door_scroll` 明确写着：> 【2026-11-27 契约更新：旧「门入场补偿 +1 格」已删除】……新契约把推进点搬到每次滚动调用。

所以：

1. **`phase==2` 分支只 `return true` 是设计，不是缺陷**；它上面那段「故在尾段第一拍补推一格（等价于那次被吞掉的调用）」是**没随契约更新删掉的过期注释**——这才是真正的「只有注释、没有行为」。
2. f1574 窗口 `3 vs 2` 的机制因此改写为：**载房完成那一帧，emu 在该帧内多发生了一次滚动调用（多一步 `AttribTableWrite`），rust 少一次**。要定位它，第一步是**数调用次数**（在该窗口给 `check_update_name_table`/`setup_room` 加只读计数探针，或用 `$0A` 调用链 trace），确认少的那一次落在哪一帧，而不是先改 `gate_step`。
3. §6 的原建议（在 `tail==2 && $0056!=0` 补一次 `AttribTableWrite`）保留为**候选修法之一**，但降级为「在 §8.2 的计数证据出来之后再选」；它现在的理由不再是「注释没实现」，而是「若证实缺的就是一次滚动调用，则补的位置应模拟那次调用，而不是塞在 gate_step 里」。
4. 验证判据不变：窗口 3 帧 / `≤f1573` 27-27 保持 / 首分歧仍须 f1301 `$0454` 2 字节。

> 更正依据：上文两条 grep 与 `:459-473` 的测试注释（同一 HEAD `911cc6ae`）。

