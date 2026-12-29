# TAS 第十三轮：f1860 lag 计费标定的前提否证（同帧输入恒定，无解）

> 本文件是 #179 的交付物。结论先行：**f1861 的 emu 停拍是真的**（复核 #177 的 A 级形态证据），但卡面要求「标定权重使 `work@f1860 > 29780` 且 `work@f1859 ≤ 29780`」**在现有 V1 计费公式下算术无解**——f1859 与 f1860 的计费输入逐项相同，任何常数 base / 常数每型权重都会同时改变这两帧。因此本卡按否证交付：卡面第 3、4 条标 **N/A（前提不成立）**，不写代码。

## 0. 结论表

| 项 | 读数/判断 | 口径 |
|---|---|---|
| f1861 emu 停拍 | 成立（#177 A 级：emu f1860 与 f1861 的 `$0400-$04FF` 逐字节 0 差） | 本次未重跑，引 #177 §2 |
| f1850–f1866 活跃槽 | 恒为 `(0,5) (1,5) (2,5) (3,5)`（四只 type5） | `/tmp/r177/rust.state.jsonl`：`$6AF4+k*16`=status≠0、`+14`=type |
| work@f1859 = work@f1860 | **都是 19200**（18000 + 4×300） | 复算 `frame/tick.rs::account_iteration_work` |
| 卡面第 2 条要求 | `work@f1860 > 29780` 且 `work@f1859 ≤ 29780` | 与上一条互斥（见 §3） |
| 卡面第 3、4 条 | N/A：无法构造「旧红新绿」的权重 | 不冒充达成 |
| 卡面第 6 条边界 | `crates/`、`tools/`、`oracle/` 零改动 | 本文件是唯一产物 |

## 1. 现状复现（引 #177，不重复跑）

```
git rev-parse --short HEAD   # 0ee5c851
python3 tools/tas_replay_diff.py replay --inputlog movies/lordtom-metroid-100p.inputlog \
  --frames 2400 --out /tmp/r177 --allow-rust-missing
→ 首分歧 {"frame":1861,"field":"$0401","offset":1,"emu":110,"rust":109,"diff_bytes":8}
```

#177 已用「emu f1860 与 f1861 的 `$0400-$04FF` 逐字节相同」证明这是一次 `UpdateWorld` 停拍（六槽 `data05` bit6 同停不可能由单只敌人慢一帧造成），并排除了 `InitEnemyMotion 07:F81A-F839`（本帧没有 status 1→2 转换）。本卡不重跑：复跑同一命令只会得到同一 report，不改变 §3 的算术结论。

## 2. 计费输入逐帧实测

从同一轮的 rust dump 取每个槽的 `status`（`$6AF4+k*16`）与 `type`（`+14`），按 V1 公式复算（本段无列流送）：

```
帧       活跃槽(槽,type)              work
1850–1866 (0,5) (1,5) (2,5) (3,5)     19200
```

替换成逐帧明细：f1850 到 f1866 这 17 帧，**活跃槽集合、每个槽的类型、状态全部不变**；变化的只有 `Y`/`data05` 的 30 FPS 相位（那是表现，不是计费输入）。

## 3. 为什么无解（算术）

设 type5 权重为 `w5`，base 为 `b`：

```
work(f) = b + 4·w5        （对 f1859 与 f1860 同式、同值）
```

- 要 `work@f1860 > 29780` ⇒ `b + 4·w5 > 29780`；
- 同一式子代到 f1859 ⇒ 同样 `> 29780`，与「`work@f1859 ≤ 29780`」矛盾。

对任意「常数 base + 常数每型权重」都成立。要让 f1860 单独超预算，模型必须引入**只在 f1860 发生的事件项**（音效/NMI 侧 PPU 写/弹丸或爆炸/槽状态迁移等），否则只能加帧号特判——卡面第 6 条与 #177 §6.4 都禁止。

## 4. 为什么「逐项 ROM 开销来源」这条也满足不了

卡面第 2 条要求「逐项给出 f1860 各槽的 ROM 开销来源（asm/开销表指针），不是凑数」：

- ROM 里**没有周期开销表**；6502 的周期是行为出来的，asm 指针（`UpdateAllEnemies` 族、`07:DB2F` 等）只能说明哪些路径执行，不能直接给出周期数；
- 现有 `w[8]=300 / w[9]=800 / w[10]=600` 来自 `docs/spec/scroll-work-accounting.md` §4 的 **Kraid 场景实测拟合**，本身不是 ROM 表；type5 从未标定；
- 「不是凑数」的唯一硬口径是 **NMI 级实测周期**（`cyc@NMI入口 → 出口` 差值），这正是 #177 §6.1 写的「需要 cycle 探针，没有这条数据任何权重都是猜」；
- 本卡 writeScope 只有 `crates/legacy-core/src/frame/` 与本文档，不含 `tools/`，所以探针不在本卡能力内。

据此不能把 type5 权重抬到 3000 去凑：那会让整段带 Crawler 的帧全部判 lag（f1850–f1866 全部掉），属规格 §6.2 明令禁止的「用平摊权重凑」。

## 5. 建议的下一步（另卡）

1. **探针卡**（writeScope 含 `tools/`）：Mesen NMI 级 cycle 探针，量 f1855–f1865 每帧实际周期，确认 f1860 超预算的来源是「某事件一次性成本」还是 base 18000 偏低；
2. 若证实是事件项（如 f1860 有额外 PPU/NMI 写或弹丸爆炸）：把该项加成独立变量进计费模型，用实测值填，不用平摊权重；
3. 若证实 base 偏低：整个 V1 模型的拟合点要重标（会动到 `LOAD_BASE_CYCLES` 的兄弟常量，需 PMO 单独立卡）。

## 6. 门禁与边界

- `cargo test -q -p legacy-core`：`passed=1227 failed=0 ignored=1`（本卡未改代码，与 #176 后基线同）。
- `gates/cli.py check`：`SUMMARY: PASS=24 FAIL=0 SKIP=3 TOLERATED=1`。
- 边界：只新增本文件；`crates/`、`tools/`、`oracle/` 零改动。

## 7. 复跑清单

```bash
# 1) 现状首分歧（同 #177）
python3 tools/tas_replay_diff.py replay --inputlog movies/lordtom-metroid-100p.inputlog \
  --frames 2400 --out /tmp/r177 --allow-rust-missing

# 2) 计费输入逐帧（活跃槽/类型/work）
python3 - <<'PY'
import json
cost={8:300,9:800,10:600}
for line in open('/tmp/r177/rust.state.jsonl'):
    r=json.loads(line); f=r['f']
    if not(1850<=f<=1866): continue
    wr=bytes.fromhex(r['w']['wram'])
    st=[wr[0xAF4+k*16] for k in range(12)]
    ty=[wr[0xAF4+k*16+14] for k in range(12)]
    act=[(k,ty[k]) for k in range(12) if st[k]!=0]
    print(f, act, 'work=', 18000+sum(cost.get(t,300) for _,t in act))
PY
```

## 8. 证据指针

| 证据 | 指针 |
|---|---|
| 首分歧与停拍形态 | #177 `docs/spec/f1861-fix-plan.md` §1–§2（HEAD `0ee5c851`，`/tmp/r177`） |
| 计费输入逐帧表 | 本轮 §2（同一 `/tmp/r177/rust.state.jsonl`，字段 `$6AF4` 区） |
| 计费公式 | `crates/legacy-core/src/frame/tick.rs:730-756`、`crates/legacy-core/src/world/room_draw.rs` 的 `BASE_FRAME_CYCLES/COLUMN_STREAM_CYCLES/enemy_frame_cost` |
| 权重来源 | `docs/spec/scroll-work-accounting.md` §4（Kraid 三型实测拟合） |
