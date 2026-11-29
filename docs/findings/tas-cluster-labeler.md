# TAS 差异族自动标注器（#220）

> 把 #209 的手工分族（`docs/findings/tas-diverge-clusters.md`）工具化成
> `tools/tas_cluster_label.py`，让每轮 TAS 都能自动回答「这轮差异落在哪些族」。
> 判定口径与 #209 完全一致，不新增启发式；本卡不改判定语义。

## 1. 用法与输入

```bash
python3 tools/tas_cluster_label.py \
  --report /tmp/r199full/report.json \
  --emu    /tmp/r199full/emu-traces/tas-lordtom-metroid-100p-120540.frames.jsonl \
  --rust   /tmp/r199full/rust.state.jsonl \
  [--json /tmp/labels.jsonl] [--limit N] [--quiet-samples]
```

- 必填三份输入全部显式给路径，**不写死 `/tmp`**；任何一份 TAS 产物（整片或小窗）都能跑。
- `--json` 输出逐帧标注（JSONL），`--limit` 只处理前 N 个差异帧，`--quiet-samples` 省样例行。
- 工具启动时打印三份输入的 **sha256**，可直接与冻结产物对账。

## 2. 口径（与 #209 §2 相同）

- 差异帧：同帧 `$0400-$04FF` 任一字节不等；只比较两侧都有的帧（`rust_missing` 不计）。
- 首差地址：该帧最小差异偏移（0x400..0x4FF）；差异字节数：该帧不等字节总数。
- episode：连续差异帧的最大段（段间至少一个相等帧）。
- 族：episode **首帧**的签名 `(首差地址, 字节数)`；族按帧数降序编号（同帧数按地址、字节数排序）。
  逐帧标签里的 `family` 取所在 episode 的首帧签名，帧内 `addr/nbytes` 是该帧自己的首差/字节数
  （episode 内部字节数会变化，这正是 #209「签名是快照值」的观测）。
- 机制块（按 #209 §4 的观察规则机械归类，B 级）：
  - 首差 `$0401` **且字节数 ∈ {18,20,21,22}** → `M1`（四族早期槽0 X 漂移；其余 `$0401` 长尾计 M4）
  - 首差 `$0400` 且 26 B → `M3`（密码后重建）
  - 首差 `$0400` 且 29 B → `M2`（死亡/标题页翻转）
  - 其余 → `M4`（中后期房间/滚屏族）

## 3. 冻结产物复算（必须重现 #209 的 42 族 / 前 10 占 90.64%）

输入 sha256（与 #209 §1 表逐项相同）：

| 输入 | sha256 |
|---|---|
| `/tmp/r199full/report.json` | `c71df34acc06272e869c158c8d35cf043fdb95b64f501506fcc47b21a8333825` |
| `/tmp/r199full/emu-traces/tas-lordtom-metroid-100p-120540.frames.jsonl` | `3c108d047f30454fcb696a491538781e58890aef6fe5cf36edcb32ff98b374e9` |
| `/tmp/r199full/rust.state.jsonl` | `b5c5a2338cecf39000d301f5679e2be06e964e7808d2c7d72f9bf352df3b9939` |

输出（`--json /tmp/labels199b.jsonl`，118,328 行）：

```
diverge_frames=118328 episodes=232 families=42
top families (frames, addr, bytes, episodes, block):
  F1     25906  0x401  21  eps=7  M1
  F2     21820  0x400  26  eps=4  M3
  F3     17465  0x400  29  eps=1  M2
  F4     14639  0x400  25  eps=3  M4
  F5      6904  0x401  20  eps=5  M1
  F6      5634  0x401  22  eps=18 M1
  F7      5547  0x400  17  eps=2  M4
  F8      3802  0x400  23  eps=4  M4
  F9      2881  0x401  18  eps=6  M1
  F10     2659  0x400  32  eps=3  M4
top10 frames=107257 (90.64%)
blocks: M1=41325(34.92%)  M2=17465(14.76%)  M3=21820(18.44%)  M4=37718(31.88%)
```

与 #209 的对照：

| 指标 | #209 手算 | 本工具 | |
|---|---|---|---|
| 差异帧 | 118,328 | 118,328 | ✓ |
| episode | 232 | 232 | ✓ |
| 族 | 42 | 42 | ✓ |
| 前 10 族帧数 | 107,257（90.64%） | 107,257（90.64%） | ✓ |
| M1 / M2 / M3 / M4 | 41,325 / 17,465 / 21,820 / 37,718 | 同左 | ✓ |
| 前 10 族的（首差, 字节, episode 数） | §3.2 表 | 逐项相同 | ✓ |

## 4. 独立性：换一份小窗产物也能跑

用另一轮产物（**不重跑整片**）：

```bash
# 2,400 帧的单条实验 run（#218）
python3 tools/tas_cluster_label.py --report /tmp/r218-1903/report.json \
  --emu /tmp/r218-1903/emu-traces/tas-lordtom-metroid-100p-2400.frames.jsonl \
  --rust /tmp/r218-1903/rust.state.jsonl
# 6000 帧的关表 run（#212）
python3 tools/tas_cluster_label.py --report /tmp/r212-off/report.json \
  --emu /tmp/r212-off/emu-traces/tas-lordtom-metroid-100p-6000.frames.jsonl \
  --rust /tmp/r212-off/rust.state.jsonl
```

| 产物 | 差异帧 | episode | 族 | top10 覆盖 | 块 |
|---|---|---|---|---|---|
| `/tmp/r218-1903`（2400 帧） | 493 | 3 | 3 | 100% | M1 53 / M4 440 |
| `/tmp/r212-off`（6000 帧） | 4,124 | 6 | 7 | 100% | M1 2,091 / M4 2,033 |

族编号是**按本轮帧数重排**的（F1 不一定是 #209 的 F1），这是设计：每轮自动回答「这轮落在哪些族」，
跨轮比较用 `(首差地址, 字节数, 块)` 而不是编号。

## 5. 确定性

同一输入连跑两次，逐帧 JSONL **逐字节相同**：

```
sha256(/tmp/labels199b.jsonl) = eccab284d5b6e8761d07eb74ebc879065a18697de0a3a910f550c04cdb33163
sha256(/tmp/labels199c.jsonl) = eccab284d5b6e8761d07eb74ebc879065a18697de0a3a910f550c04cdb33163
```

## 6. 边界（与 #209 相同）

- 只比较 `$0400-$04FF`（敌人表）；`$0500-$07FF` 无 emu 侧数据，未纳入。
- `rust_missing` 帧不比较、不标注。
- 族的机制归属是 B 级机械规则（按首差+字节数），不是根因证明；机制解释仍以各轮 findings 的逐帧值为准。
- 本卡不改 TAS 判定语义、不改表、不新增门。
