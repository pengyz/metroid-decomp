# boot 相位机 vs emu boot lag：f467 前移归属

状态：2026-11-29；作者：拆骨
写面：本文件。`crates/` 零改动。
任务：#207（`tsk_01M8KPVM488CB6JEWX3R7Z`）。

## 0. 结论

1. **Rust 的 `BootPhase` 相位机在 f1 就结束**：`PreSpin` 只在 tick1 出现
   （`crates/legacy-core/src/frame/engine.rs:157-160`），tick1 内联
   `boot_pre_spin` → `boot_post_spin` → 首迭代，tick 尾 `phase=MainLoop`
   （`engine.rs:187-203`）。从 f2 起所有帧都是 `MainLoop`，没有第二个 boot 相位。
2. **f3/f7/f14 不是 Rust boot 等待帧。** 这三帧 Rust 的 `iter_span_left=0`、
   `title_spin=0`、`title_cursor` 正常推进，`main_loop_iter` 会执行。
   Rust 在 boot/标题段的真实等待是 f2、f5 的 `iter_span_left=1` 与
   f5/f6/f13 的 `title_cursor=0xFF`（采样抑制），以及进游戏后 f21–f27 的
   7 帧 span；**都不在 {3,7,14}**。
3. **“boot 双计”不成立。** 把 emu lag 帧（tick ∈ {3,7,14,28}）与 Rust 已跳
   主循环帧（span>0：{2,5,21,22,23,24,25,26,27}）取交集，交集为 **∅**。
   表在 3/7/14 命中时，Rust 本来没有等待——不是“已有等待再跳”，而是
   **表额外多跳了一次**。三重对照见 §2。
4. **归属：表语义过宽（语义重叠），不是 Rust boot 建模错。** D 集规则
   「`C0D3==0 && C0C9>0`」把两类帧混在一起：
   - 真 lag：本帧没有新的主循环体起点；
   - **body 续帧**：主循环体在上一帧已开始，本帧只执行到 `C0C9` 尾标
     （f3/f7/f14 的 trace 形态：NMI `C0D9` + `C0C9`，无 `C0D3`）。
   emu 的 boot/title 段有 body 续帧；Rust 的对应 tick 却在 `MainLoop` 标题链里
   正常推进 `title_cursor`。oracle 一跳，标题链就少走一拍，相位被推后，
   到 f467 才第一次在 `$0405` 页上可见。
5. **最小修法是改表，不是给 Rust 加 boot 等待。** 生成表只发 gameplay 段
   （tick ≥ 21，排除 3/7/14）并使用应用坐标 `D−1`；#205 实验 D
   （gameplay 18 帧 + apply）实测首分歧 **f1904 `$0431`**，晚于 f1861。
   给 Rust 在 3/7/14 加等待会把标题链再推后，方向相反。
6. **boot 结束帧口径**：`BootPhase` 结束于 **f1**。`GameMode=0` 在无表跑与 emu
   都在 **f21**；f28 是 `MainRoutine=2` 的载房首段，不是 GameMode 分界，也不是
   boot 相位机的一部分。带表不动 GameMode 分界，只把 `MainRoutine` 推后一拍
   （见 §4）。

## 1. Rust boot 相位机（代码级清单）

| 机制 | 位置 | 条件 / 作用 | 本片实际帧 |
|---|---|---|---|
| `PreSpin` | `frame/engine.rs:157-160` | tick 首跑 `boot_pre_spin`，同 tick 转 `AwaitNmi` | f1 |
| `boot_pre_spin` | `frame/boot.rs:48` | 清 RAM/WRAM、zp、换 bank、`boot_post` 前置 | f1 |
| `AwaitNmi` | `frame/engine.rs:187-203` | `$1A != 0` 才进 `boot_post_spin`；然后同 tick 跑首迭代 | 本片 f1 内完成 |
| `boot_post_spin` | `frame/boot.rs:407` | ScreenNmiOff post / CopyMap / InitTitleGFX / NMIOn | f1 |
| 首迭代→span 装配 | `frame/engine.rs:195-204` | 首迭代声明的门队列装入 `iter_span_left` | f1 尾装出 f2 的 span |
| `iter_span_left` | `frame/engine.rs:173`、`:232-241` | `>0` 的 tick 只递减、不跑 `main_loop_iter` | f2、f5、f21–f27 |
| `iter_bogged(2)` | `frame/boot.rs:383`（`init_bank1`） | GFX 装载重活×2，计入首迭代门队列 | 间接造成 f2/f5 的 span |
| `title_continuation` | `frame/memory.rs:193-199` | `title_cursor==0xFF` / cursor 相位匹配 / `title_spin>0` 时抑制采样缝 | f5/f6/f13 |
| `title_spin` 忙等 | `frame/engine.rs:205-230` | 密码解扰等纯 CPU 忙等，拍内 yield 不跑主循环体 | 本片 f1–f30 全 0（未触发） |

**相位实测**（临时诊断补丁：在 `engine.rs` tick 首打印 `phase/span/title_spin/
title_cursor/gates/GM/MR`；只加 `eprintln!`，未入库，复现见 §5.3）：

```
f=1 phase=PreSpin span=0 cur=00 gm=00 mr=00
f=2 phase=MainLoop span=1 cur=00 gm=01 mr=00
f=3 phase=MainLoop span=0 cur=00 gm=01 mr=00
f=4 phase=MainLoop span=0 cur=01 gm=01 mr=00
f=5 phase=MainLoop span=1 cur=FF gm=01 mr=00
f=6 phase=MainLoop span=0 cur=FF gm=01 mr=00
f=7 phase=MainLoop span=0 cur=00 gm=01 mr=00
...
f=21 phase=MainLoop span=7 gates=[0,0,1,0,0,1] gm=00 mr=02
f=27 phase=MainLoop span=1 gates=[] gm=00 mr=02
f=28 phase=MainLoop span=0 gm=00 mr=02
f=29 phase=MainLoop span=0 gm=00 mr=08
```

## 2. emu boot 段：lag 帧与 C0D3/C0C9

数据源：`analysis/traces/case-phase195.cputrace.log`（`cputrace C0D3` +
`cputrace C0C9`，sha256 `88263181…`；hf 分组，tick=hf+1）。`C0D3` 是主循环体
起点（`bank07:C0D3`），`C0C9` 是体尾（`bank07:C0C9`，`rts` 前）。

f3/f7/f14 的 hf 组实读（原始行）：

```
hf=2  f=14 ... pc=C0D9   ; NMI 入口
hf=2  f=14 ... pc=C113   ; NMI 尾
hf=2  f=14 ... pc=C0C9   ; 体尾——但本 hf 组没有 C0D3
hf=6  f=18 ... pc=C0D9 / C113 / C0C9   ; 同样无 C0D3
hf=13 f=25 ... pc=C0D9 / C113 / C0C9   ; 同样无 C0D3
```

⇒ 这三帧 emu 仍在执行**上一帧已开始的 body**，只是本帧没有新的 `C0D3` 起点。
这不是“世界没跑”，而是“世界体的尾段在本帧结束”。D 集规则把它记成 lag，
对 Rust 的 tick 模型则不能等价成“跳过整个 `main_loop_iter`”。

## 3. 逐帧对照 f1–f30

列说明：
- `D3/C9`：本 tick（hf=tick−1）cputrace 的 `C0D3`/`C0C9` 次数；
- `emuLag`：是否在 D 集（#203 规则）；
- `Rust`：临时诊断补丁的 `phase/span/cur`；
- `RustSkip`：本 tick `main_loop_iter` 是否被 Rust 自身跳过（span>0）；
- `TableHit`：21 帧表是否命中本 tick。

| tick | hf | D3 | C9 | emuLag | emu GM/MR | Rust phase | span | cur | RustSkip | TableHit |
|---|---|---|---|---|---|---|---|---|---|---|
| 1 | 0 | 0 | 0 | 0 | 1/0 | PreSpin | 0 | 00 | 0 | 0 |
| 2 | 1 | 1 | 0 | 0 | 1/0 | MainLoop | 1 | 00 | 1 | 0 |
| 3 | 2 | 0 | 1 | **1** | 1/0 | MainLoop | 0 | 00 | 0 | **1** |
| 4 | 3 | 1 | 0 | 0 | 1/0 | MainLoop | 0 | 01 | 0 | 0 |
| 5 | 4 | 0 | 0 | 0 | 1/0 | MainLoop | 1 | FF | 1 | 0 |
| 6 | 5 | 0 | 0 | 0 | 1/0 | MainLoop | 0 | FF | 0 | 0 |
| 7 | 6 | 0 | 1 | **1** | 1/0 | MainLoop | 0 | 00 | 0 | **1** |
| 8 | 7 | 1 | 1 | 0 | 1/0 | MainLoop | 0 | 00 | 0 | 0 |
| 9 | 8 | 1 | 1 | 0 | 1/0 | MainLoop | 0 | 00 | 0 | 0 |
| 10 | 9 | 1 | 1 | 0 | 1/0 | MainLoop | 0 | 00 | 0 | 0 |
| 11 | 10 | 1 | 0 | 0 | 1/0 | MainLoop | 0 | 01 | 0 | 0 |
| 12 | 11 | 0 | 0 | 0 | 1/0 | MainLoop | 0 | 02 | 0 | 0 |
| 13 | 12 | 0 | 0 | 0 | 1/0 | MainLoop | 0 | FF | 0 | 0 |
| 14 | 13 | 0 | 1 | **1** | 1/0 | MainLoop | 0 | 00 | 0 | **1** |
| 15 | 14 | 1 | 1 | 0 | 1/0 | MainLoop | 0 | 00 | 0 | 0 |
| 16 | 15 | 1 | 1 | 0 | 1/0 | MainLoop | 0 | 00 | 0 | 0 |
| 17 | 16 | 1 | 1 | 0 | 1/0 | MainLoop | 0 | 00 | 0 | 0 |
| 18 | 17 | 1 | 1 | 0 | 1/0 | MainLoop | 0 | 00 | 0 | 0 |
| 19 | 18 | 1 | 1 | 0 | 1/0 | MainLoop | 0 | 00 | 0 | 0 |
| 20 | 19 | 1 | 1 | 0 | 1/0 | MainLoop | 0 | 00 | 0 | 0 |
| 21 | 20 | 1 | 0 | 0 | 0/0 | MainLoop | 7 | 00 | 1 | 0 |
| 22 | 21 | 0 | 0 | 0 | 0/1 | MainLoop | 6 | 00 | 1 | 0 |
| 23 | 22 | 0 | 0 | 0 | 0/1 | MainLoop | 5 | 00 | 1 | 0 |
| 24 | 23 | 0 | 0 | 0 | 0/1 | MainLoop | 4 | 00 | 1 | 0 |
| 25 | 24 | 0 | 0 | 0 | 0/1 | MainLoop | 3 | 00 | 1 | 0 |
| 26 | 25 | 0 | 0 | 0 | 0/1 | MainLoop | 2 | 00 | 1 | 0 |
| 27 | 26 | 0 | 0 | 0 | 0/2 | MainLoop | 1 | 00 | 1 | 0 |
| 28 | 27 | 0 | 1 | **1** | 0/2 | MainLoop | 0 | 00 | 0 | **1** |
| 29 | 28 | 1 | 1 | 0 | 0/8 | MainLoop | 0 | 00 | 0 | 0 |
| 30 | 29 | 1 | 1 | 0 | 0/8 | MainLoop | 0 | 00 | 0 | 0 |

**交集**：emuLag ∩ RustSkip = ∅。三个 boot lag 帧（3/7/14）上 Rust 都在
正常执行主循环；表命中只会**新增**一次跳过，不是双计。

## 4. 表命中后的标题链相位偏移（A）

同一临时 worktree，在不带表 / 带 21 帧全表两种情况下跑同一 40 帧调度，
读 `title_cursor`（`cur`）：

| tick | 无表 cur | 带表 cur | 差值 |
|---|---|---|---|
| 3 | 00 | 00 | 同 |
| 4 | 01 | 00 | 表少走一拍 |
| 5 | FF（span1） | 01 | 相位不同 |
| 6 | FF | FF（span1） | 表延后一拍 |
| 7 | 00 | FF | 表仍停在完成哨兵 |
| 8 | 00 | FF | 同上 |
| 9 | 00 | 00 | 合流 |
| 29 | 00，MR=08 | 00，MR=02 | 游戏主循环相位不同 |
| 30 | 00，MR=08 | 00，MR=08 | 合流 |

两跑的 `GameMode=0` 都发生在 f21（与 emu 的 f21 对齐）；带表的真实差异在
`MainRoutine`：f29 无表 `mr=08`、带表 `mr=02`，f30 才合流。`title_cursor` 在
f4–f8 也被推后一拍。到 f467 的 `$0405` 页才第一次可见。这不是“多等一次
NMI”的 boot 双计，而是“跳过标题链一拍”的语义错位。

## 5. 最小修法与判据

### 5.1 修法（表侧，不改 crates）

1. 生成器只发 **gameplay 段**（`--only gameplay`，`tick ≥ 21`，排除 3/7/14）；
2. 应用坐标用 **`D−1`**（`--emit apply`，`lag_frames` 写应用帧以过 #204 校验）；
3. #204 的壳层在调用表时改用上述产物；`crates/` 的 `lag_decision` 不变。

依据：#205 实验 D（gameplay 18 帧 + apply）首分歧 **f1904 `$0431` 4B**，
晚于 f1861；本次 #207 在 `f0f2fbcc` 临时 worktree 上重跑确认同一读数
（`analysis/traces/case-boot207.gameplay-apply.report.json`，sha256
`b8a83a50…`；首分歧 `{frame:1904, field:"$0431", offset:49, emu:119, rust:120,
diff_bytes:4}`）。实验 B（只去 3/7/14、不 apply）仍 f467；实验 E（全表 + apply）
仍 f467。⇒ 两步必须同时做，且 3/7/14 是“表额外跳过”而非“Rust 已等待”。

### 5.2 禁止项

- 不给 Rust 在 3/7/14 加 `WaitNMIPass`/span（会把标题链再推后，方向相反）；
- 不改 `BootPhase` 的 f1 合并（Step 1 是 boot 行索引修复的有据件）；
- 不按帧号/房号在 Rust 里特判（表侧分类已足够）。

### 5.3 可证伪判据

- 若采用 §5.1，#204 的 2400 帧首分歧应为 **f1904 `$0431`**（#205 已实测）；
  若仍 f467，则表未真正排除 3/7/14 或 apply 未生效；
- 若在 Rust 侧给 3/7/14 加等待，`title_cursor` 会比无表更晚，f467 不会消失，
  且 f21–f30 的 GM/MR 相位应出现新差；
- 若把 f3/f7/f14 从 D 集删除但不改 apply，首分歧仍在 f467（实验 B 已证）；
- 若把 3/7/14 保留但把表坐标改成 f−15（旧口径），`$0405` 差出现帧应偏移，
  不是消失。

### 5.4 复现命令

```sh
# 1) 21 帧 D 集（含 boot 3/7/14/28）
python3 tools/lag_oracle_table.py \
  --from-cputrace analysis/traces/case-phase195.cputrace.log --frames 5215 \
  --movie movies/lordtom-metroid-100p.inputlog \
  --out-json /tmp/lag207-all.json --out-rs /tmp/lag207-all.rs --only all

# 2) gameplay 表 + apply（#205 实验 D）
python3 tools/lag_oracle_table.py \
  --from-cputrace analysis/traces/case-phase195.cputrace.log --frames 5215 \
  --movie movies/lordtom-metroid-100p.inputlog \
  --out-json /tmp/lag207-gameplay.json --out-rs /tmp/lag207-gameplay.rs \
  --only gameplay --emit apply

# 3) 带表跑 2400（在 #205 的 worktree 里换表 + 重编 rust_screenshot）
python3 tools/tas_replay_diff.py replay \
  --inputlog movies/lordtom-metroid-100p.inputlog --frames 2400 \
  --out /tmp/r207 --allow-rust-missing --lag-oracle /tmp/lag207-all.json
```

临时诊断补丁（不入库，只用于本文件 §1/§3/§4 的相位读数）：在
`crates/legacy-core/src/frame/engine.rs` 的
`self.frame_index = self.frame_index.saturating_add(1);` 之后加：

```rust
if self.frame_index <= 35 {
    eprintln!("[boottrace] f={} phase={:?} span={} spin={:02X} cur={:02X} gates={:?} gm={:02X} mr={:02X}",
        self.frame_index, self.phase, self.mem.iter_span_left, self.mem.title_spin,
        self.mem.title_cursor, self.mem.iter_gates,
        self.mem.read_ram(crate::ram_map::GAME_MODE),
        self.mem.read_ram(crate::ram_map::MAIN_ROUTINE));
}
```

本文件引用的诊断产物已复制到 `analysis/traces/case-boot207.*`（analysis/ 不入库）：
`case-boot207.notab.err` sha `eb572c72…`、`case-boot207.table.err` sha `179c25cc…`、
`case-boot207.sched` sha `5e42f8d8…`、`case-boot207.gameplay-apply.report.json`
sha `b8a83a50…`。

用 `/tmp/r207wt`（HEAD `f0f2fbcc` + 上述 eprintln）编译
`cargo build -p legacy-core --bin rust_screenshot`，以
`--schedule /tmp/boot207.sched` 跑 40 帧；不带/带
`--lag-oracle tools/lag_oracle/lag-frames.json` 各一次。

## 6. 与 #205 已验收口径的冲突及更正

`docs/spec/lag-dset-audit.md`（#205，已 done）§0.1 第 2 条与 §0.6 写：

> 「boot 双计：3/7/14 三帧上 Rust 的 boot 相位机已经在等 NMI，再让 oracle 跳过
> `main_loop_iter` 就多停一次。」
> 「f7 在 Rust 腿没有 state 行（`rust_missing` 含 7）……⇒『已有等待 + 表再跳』
> 正是双计的形状。」

**这两句不成立，本卡 §2/§3 给出反证：**

- f3/f7/f14 的 emu 形态是「`C0D9`+`C0C9`、无 `C0D3`」= body 续帧，不是本帧无 body；
- Rust 在 3/7/14 的 `iter_span_left=0`、`title_spin=0`，`main_loop_iter` 照常执行；
- emu lag `{3,7,14,28}` ∩ Rust 自身跳过 `{2,5,21–27}` = ∅，没有一帧重叠。

**f7 的「无 state 行」是带表跑的观测偏差，不是 boot 等待：**

- 带 21 帧全表跑（`case-boot207.table.state.jsonl`）的 state 行集合是
  `[1,3,4,9,10,14,15,…]`，f7 确实无行；
- 同一调度不带表跑（`case-boot207.notab.state.jsonl`）的集合是
  `[1,3,7,8,9,10,14,15,…]`，**f7 有行**，且 `notab.err` 中 f7 `span=0`；
- ⇒ #205 用「带表跑缺 f7」推断「Rust boot 在 f7 已等待」，把 oracle 造成的
  缺行误当成 boot 状态。正确的直接量是 `span`，不是「有无 state 行」。

**更正建议**：请 PMO 开一张小卡，在 `docs/spec/lag-dset-audit.md` §0.1(2)/§0.6
原地加 `> 【2026-11-29 更正，#207】`，引用本文件 §2/§3 与
`case-boot207.notab.*`/`table.*` 两组产物；#205 的 D/gameplay 帧表本身不变，
只改「boot 双计」的机制解释。

## 7. 边界

- **A 级**：§1 的代码条件与 f1–f30 相位（临时补丁实读）；§2 的 C0D3/C0C9 计数与
  f3/f7/f14 的 hf 组原始行；§3 的 30 帧 D3/C9 与 GM/MR；§5.1 的 #205 实验 D
  首分歧（独立 worktree）。
- **B 级**：把 f3/f7/f14 解释为“emu body 续帧”是基于 `C0D9/C113/C0C9` 行与
  无 `C0D3` 的推断（未逐条反汇编 boot 入口）；“标题链少走一拍”是
  `title_cursor` 轨迹差异，未把 f467 的 8 B 逐字节追到 cursor 的具体转移。
- **C 级**：f28 在表内且 apply 后落到 tick27（Rust span）是否对所有 boot 场景
  都无害，只在本片/本 2400 帧验证，未推广。
- f0 不在 trace（hf 从1起），本表从 tick1 开始；`f0` 不是 Rust tick。
- 本卡只写本文件；`crates/`、`tools/` 零改动。门禁读数见提交证据（HEAD
  `f0f2fbcc`，工作树尚有 #205 已暂存的两个文件与 `tools/scenario_capture.lua`
  的他人修改）。
