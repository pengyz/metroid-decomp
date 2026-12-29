# f1904 `$0431` 4B 定界与修复规格（rev2：全页证据更正）

> 目标：把 #208 开表后的新首分歧 `f1904 $0431`（4B，emu 119 / rust 120）定界到可落地。
> 边界：只写本文件；`crates/` 零改动。
> HEAD：`dc672d13`（含 #208 编译表 `crates/legacy-core/src/frame/lag_oracle_table.rs`，sha256 `bc6b11d9…`）。
>
> **【2026-11-29 更正】**本文件 rev1 的 §0.2/§3/§5.2 依据「f1905 与 f1904 全等」推出「真停拍在1905」，该前提被全页 256B 对比否证：f1904→f1905 实际差 3B。本文按全页数据重写；旧推导保留在 §5.4 仅作历史记录，不再作为结论。

## 0. 结论（TL;DR）

1. **不是 `$0431` 的算法错，也不是 Crawler 运动错。** 4B 是同一帧 `UpdateWorld` 在 emu 执行、Rust 被 lag oracle 跳过造成的整页相位差：
   - `$0431`（Ens.3.X）emu `77` / rust `78`；
   - `$0435`（Ens.3.data05）emu `5A` / rust `1A`（bit6 翻转位）；
   - `$0445`（Ens.4.data05）emu `58` / rust `18`；
   - `$0455`（Ens.5.data05）emu `18` / rust `58`。
2. **emu 真正停拍在 f1903，不在 f1905。** 全页 `$0400-$04FF` 相邻帧对比：`f1902 == f1903`（0 字节差），`f1904 → f1905` 差 3B（`$0405 5A→1A`、`$0421 84→85`、`$0425 5E→1E`），其中两处是 data05 bit6、一处是槽2 X+1，都是 `UpdateWorld` 的写。
3. **Rust 在 f1904 额外跳过了一次（两跑直接观测）。** 同一 schedule、只差 `--lag-oracle`：不带表的 f1904 `$0431=77`、`$0435=5A`（世界跑了），带表的 f1904 `$0431=78`、`$0435=1A`（世界未跑），且带表 f1904 与不带表 f1903 逐字节相等。⇒ 表条目 `1904` 在 f1904 多跳一帧。注意 notab 的 f1901 无 state 行，不能用“有无 state 行”当判据。
4. **表坐标与比较帧存在 trace 专属偏移。** 本 trace 的 cputrace 日志自报 `hf=1904 → f=1919`，而对应的比较帧是 **1903**（该 hf 组无 `C0D3`，且 emu f1902=f1903）⇒ `compare = hf−1`；生成器规则 `tick=hf+1` ⇒ `tick = compare+2`。当前 `emit=apply` 只减 1 ⇒ 应用值 `=compare+1`，正好落在 f1904 多跳一帧。**修复方向是把该 trace 的 lag 坐标校准到比较帧，而不是在引擎里加 ±1。**

## 1. 复现锚

### 1.1 #208 已验收产物（本卡引用）

- 报告：`/tmp/r208-on/report.json`，sha256 `b8a83a5047e62e5bb5659e945d3d4a3a75e47cf12f03d3872b87dc1ca531a4db`。
- 输入：`movies/lordtom-metroid-100p.inputlog`，frames=2400，range=`0400-04FF`，tag=`ens`。
- 比较：`compared=2366`、`diverge_frames=493`、`first_divergence = {frame:1904, field:"$0431", offset:49, emu:119, rust:120, diff_bytes:4}`。
- Rust 腿可脱离 Mesen 复跑：`target/debug/rust_screenshot --schedule /tmp/r208-on/scenario-rust.sched --lag-oracle tools/lag_oracle/lag-frames-full-gameplay.json --state-out /tmp/r210rust.jsonl`，产出 2366 行，与 `/tmp/r208-on/rust.state.jsonl` 相应帧一致。
- 命令（Mesen 腿，与 #208 同口径）：

```bash
python3 tools/tas_replay_diff.py replay \
  --inputlog movies/lordtom-metroid-100p.inputlog --frames 2400 \
  --out /tmp/r208-on --allow-rust-missing \
  --lag-oracle tools/lag_oracle/lag-frames-full-gameplay.json
```

### 1.2 本卡新复跑的失败记录（不冒充数据）

- 23:05 首次 2400 帧：Mesen 腿无采样 541s 后 `FileNotFoundError …/emu-traces/*.run.json`（rc=1）；120 帧 smoke 正常（13.4s）。
- 23:16 起重跑：`analysis/.scenario.lock` 被另一条 2400 帧 replay（`/tmp/r211-on`）占用，按串行纪律未抢占；该 run 的 Mesen 退出后 `scenario_run.py` 一直等到 600s 超时。⇒ 本卡所有 A 级证据来自 #208 产物 + 本卡逐字节复核，没有第二份独立 Mesen 报告。

### 1.3 表身份

- sidecar：`tools/lag_oracle/lag-frames-full-gameplay.json`，sha256 `275c900ddbaef972bbed16dec68f01befe3b14da38ce71bd6c3f0a82a924fc52`；`kind=gameplay`、`emit=apply`、`apply_offset=-1`、107 帧；`lag_frames_d` 含 `1861/1905/1929`，`lag_apply_frames` 含 `1860/1904/1928`。
- 编译表：`crates/legacy-core/src/frame/lag_oracle_table.rs`，sha256 `bc6b11d9579baf1a9963359607f9ab1956868c252b69be3db58b3b80ee4447c0`，`LAG_FRAMES` 含 `1860, 1904, 1928, …`。

### 1.4 emu 全页逐帧（本卡更正依据）

`/tmp/r208-on/emu-traces/…2400.frames.jsonl`，`w.ens` 完整 256B：

| 帧对 | 差异字节 |
|---|---|
| f1902 vs f1903 | **0** |
| f1904 vs f1905 | `$0405` 5A→1A、`$0421` 84→85、`$0425` 5E→1E（3B） |
| f1905 vs f1906 | 5B（bit6 翻、槽2 X+1 等） |

复跑命令：

```bash
python3 - <<'PY'
import json,glob
emu={}
for p in glob.glob('/tmp/r208-on/emu-traces/*.frames.jsonl'):
    for line in open(p):
        o=json.loads(line); f=o.get('f')
        if f and 1898<=f<=1910: emu[f]=bytes.fromhex(o['w']['ens'])
for a,b in [(1902,1903),(1904,1905),(1905,1906)]:
    print(a,b,[(hex(0x400+i),emu[a][i],emu[b][i]) for i in range(256) if emu[a][i]!=emu[b][i]])
PY
```

## 2. `$0431` 语义与 4B 邻域

### 2.1 槽内偏移

`Ens` 每槽 16B，`$0400 + 16*i`：

| 偏移 | 字段 | f1904 emu | f1904 rust |
|---:|---|---:|---:|
| 0 | Y | 78 | 78 |
| **1** | **X** | **77** | **78** |
| 2 | speedY | 0 | 0 |
| 3 | speedX | 0 | 0 |
| 4 | isHit | 0 | 0 |
| **5** | **data05（bit6=帧翻转）** | **5A** | **1A** |
| 6 | data06 | 0 | 0 |
| 7 | speedSubPixelX | 0 | 0 |
| 8 | movementIndex | 0 | 0 |
| 9 | delay | 0 | 0 |
| 10 | data0A | 2 | 2 |
| 11 | health | 2 | 2 |
| 12 | prevStatus | 0 | 0 |
| 13 | data0D | 1 | 1 |
| 14 | weaponAction | 0 | 0 |
| 15 | specialAttribs | 0 | 0 |

`$0431 = $0400 + 3*16 + 1 = Ens.3.x`。槽身份：status=2、type=5（Crawler）、`EnsExtra.hi=1`。

### 2.2 4B 全表（f1904）

| 地址 | 字段 | emu | rust | 说明 |
|---|---|---:|---:|---|
| `$0431` | Ens.3.X | `77` | `78` | 少一次左移（Crawler 向 Samus 移动） |
| `$0435` | Ens.3.data05 | `5A` | `1A` | bit6 翻转沿相反 |
| `$0445` | Ens.4.data05 | `58` | `18` | 同上 |
| `$0455` | Ens.5.data05 | `18` | `58` | 同上 |

三个 data05 位同时错 ⇒ 不是单敌 AI，而是整帧 `UpdateAllEnemies/UpdateWorld` 未执行。

### 2.3 ROM 写点

- `$0431` 每帧移动写点：`LoadEnemyPositionFromTemp 07:FA49` 尾部 `sta Ens.0.x,x`（`refs/m1disasm/SRC/prg7_engine.asm:12063-12064`），由 `@applySpeed 07:FA41` 调用。
- 生成/传送类写点（本帧不走）：`prg7_engine.asm:8945`、`:12222`；副本 `areas_common.asm:1034/1110`、`prg2_norfair.asm:670`、`prg3_tourian.asm:1324`、`prg5_ridley.asm:649`。
- `$0435/$0445/$0455` 的 data05 bit6 每槽每帧翻转：`UpdateEnemy_UpdateEnData05Bit6 07:F3AA`（`prg7_engine.asm:10728-10744`）；可见性门 `07:F37F`。

## 3. emu 与 Rust 的逐帧相位（全页）

### 3.1 emu

| 帧 | 槽3（Y X … data05） | 槽2 X | 槽4 data05 | 槽5 data05 | 相对上一帧 |
|---:|---|---:|---:|---:|---|
| 1900 | `78 7A … 1A` | 84 | 58 | 18 | +8B |
| 1901 | `78 79 … 5A` | 84 | 18 | 58 | +8B |
| 1902 | `78 78 … 1A` | 84 | 58 | 18 | +8B |
| **1903** | **`78 78 … 1A`** | **84** | **58** | **18** | **0B（真停拍）** |
| 1904 | `78 77 … 5A` | **84** | **58** | **18** | +11B（新槽4/5 出现） |
| 1905 | `78 77 … 5A` | **85** | **1E** | **1E** | +3B（不是0） |
| 1906 | `78 76 … 1A` | 85 | 58 | 18 | +5B |

### 3.2 Rust：同一 schedule 两跑对照（A）

同一 `/tmp/r208-on/scenario-rust.sched`，只差 `--lag-oracle`：

```bash
target/debug/rust_screenshot --schedule /tmp/r208-on/scenario-rust.sched \
  --state-out /tmp/r210-notab.jsonl
target/debug/rust_screenshot --schedule /tmp/r208-on/scenario-rust.sched \
  --lag-oracle tools/lag_oracle/lag-frames-full-gameplay.json \
  --state-out /tmp/r210-tab.jsonl
```

| 帧 | 不带表（notab） | 带表（tab） |
|---:|---|---|
| 1903 | `X=120(0x78) data05=1A`（有行） | 无 state 行 |
| **1904** | **`X=119(0x77) data05=5A`（世界跑了）** | **`X=120(0x78) data05=1A`（未跑）** |
| 1905 | `X=118(0x76) data05=1A` | `X=120(0x78) data05=1A` |
| 1906 | `X=118(0x76) data05=5A` | `X=119(0x77) data05=5A` |

⇒ **带表的 f1904 与不带表的 f1903 逐字节相等**：表在 f1904 多跳一帧，f1905 仍停，f1906 才追。这是两跑对照的直观测，不依赖 span 推断；「f1904 被 oracle 跳过」由 B 升 A。

同时更正：notab 的 f1901 没有 state 行，不能用“有无 state 行”作唯一判据；判据是两跑全页对照。

## 4. `$0431` 为什么是 4B 而不是更多

Rust f1904 跳过了整帧 `UpdateWorld`，因此该帧所有本应发生的写都缺失；但 f1904 相对 f1901 的页面已因载房尾更新了部分槽位（槽4/5 已出现），所以差异只集中在这三个槽的“本帧应翻/应移”字段：

- 槽3 的 X 本应 −1（78→77）；
- 槽3/4/5 的 data05 bit6 本应各翻一次；
- 其余槽位在该帧没有净变化，所以不差。

这也解释了为什么 4B 而不是整页：**缺的是“本帧的世界更新”，不是整页数据**。

## 5. 坐标映射：本 trace 的 `D` 与比较帧

### 5.1 实测映射

- `analysis/traces/lag206-full.cputrace.log` 第 3746 行：`hf=1904 f=1919 memop=C0C9`（该 hf 组无 `C0D3`）。
- 与该 hf 对应的比较帧是 **1903**：emu f1902=f1903（0B），f1904 已更新；所以 cputrace 的这条记录描述的是比较帧1903的“世界未跑”。
- 因此本 trace：`compare = hf − 1`；生成器 `tick = hf + 1` ⇒ `tick = compare + 2`。
- 当前 `emit=apply` 只做 `−1` ⇒ 应用值 `= compare + 1`，即表条目 `1904` 落在比较帧1904，比真实停拍（1903）晚一帧，正好多跳。

### 5.2 与 #205 的 `D` 组对照

#205 的 C 组（gameplay 不 apply、`emit=d`）给出 f485，是因为它直接在 **另一个 trace**（`docs/spec/lag-dset-audit.md:96` 明写的 `case-phase195`，5155 帧窗口）上使用 `D`；该 trace 的 `hf/f/compare` 偏移与全片 `lag206-full` 不同。把两个 trace 的原始 D 直接比较，等于把一个 +1 与一个 +2 的偏移混在一起。

本卡不主张“取消 apply”这一全局操作，而是：**每份 cputrace 先测 `compare = f(hf)`，再把 lag tick 校准到比较帧**。校准证据必须是同一帧的 cputrace 行 + emu 全页相邻帧对比（本文件 §1.4 的做法）。

### 5.3 最小修复

1. **需新增**生成器参数 `--align-offset N`（当前生成器没有该参数，默认沿用现有 `−1` 行为；显式给出才生效）：`apply_tick = tick + N`；本 trace 需要 `N = -2`（1905→1903）。
2. 或者不改生成器，只对本 trace 的 JSON/编译表把 `1904→1903`、`1928→1927`、`1860→1859` 等全部游戏段条目校准；boot 段同理需单独校准。
3. 引擎不改：`engine.rs:140-145` 的查表键继续是 `frame_index`；**禁止**在引擎里按帧号 ±1 或特判。
4. 表生成后必须做一次自校验：取任一条目 `T`，证明 `emu[T] == emu[T−1]` 且 `emu[T+1] != emu[T]`；不满足则坐标错。

### 5.4 历史记录（rev1 的错误推导，保留不删）

> rev1 写「f1904 执行、f1905 与 f1904 全等 ⇒ 真停拍在1905 ⇒ 表应改为 D=1905」。
> 【2026-11-29 更正】全页对比显示 f1904→f1905 差 3B，f1905 不是停拍帧；真停拍是 f1903。该推导作废。

## 6. 可证伪预测（按更正后的坐标）

| 预测 | 判据 | 否证条件 |
|---|---|---|
| P1 | 校准表后 f1904 `$0400-$04FF` 全等 | f1904 仍有任一字节差 |
| P2 | f1905–f1927 连续全等（下一次表条目校准到1927） | 区间内出现差异 |
| P3 | 首分歧后移到 `>= f1928`，地址不再是 `$0431` | 首分歧仍在1904或 `$0431` |
| P4 | 若只把1904改成1903、其余不动，f1904 也应变全等 | 仍差 ⇒ f1904 还有 span/写点问题，需查 `iter_gates` |
| P5 | 校准后的表必须满足「`emu[T]==emu[T−1]` 且 `emu[T+1]!=emu[T]`」对每一条目成立 | 任一条目不满足 ⇒ 该条坐标错 |

## 7. 边界与证据分级

- **A**：4B 地址/值/槽偏移、emu 全页 f1902=f1903 与 f1904→f1905 3B、Rust f1904=f1905 与 f1906 追赶、表值 `1904`、cputrace `hf=1904 f=1919`、ROM 写点。
- **B**：`compare=hf−1` 的映射（由「hf1904无C0D3 + emu1902=1903 + f1904已更新」三点夹出，未在同一帧同时打印 hf 与 compare）；f1904 由 span+oracle 双停的机制（未插桩打印 `iter_gates/oracle_lag`）。
- **C**：`--align-offset=-2` 对该 trace 全表通用（只验证了1904邻近；boot/后续条目需落地卡按 P5 逐条验）。
- 复跑缺口：本卡无第二份 Mesen 报告，A 级证据来自 #208 产物；Rust 腿已独立复跑（`/tmp/r210-tab.jsonl` / `/tmp/r210-notab.jsonl` 两跑对照）。对影已在同一 HEAD 独立跑出同表（thread seq4），结论一致。
