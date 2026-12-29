# span 帧补世界更新：#242 规格实现与伪证收尾（#243）

日期：2026-11-30。任务：`tsk_01M8NSP9JRHE9AVKHEW9GN`（#243）。
规格：`docs/spec/f482-span-fix-plan.md`（#242，已落库）。
结论：**按规格实现后 P1/P3/P4 全被伪证**（首分歧从 f1904 前移到 f484 12B、600 帧从 0 变 117 帧差）；按规格 §5「任一否证成立即回滚」已把 `crates/` 全部回滚，本文只记录证据与根因。**未提交任何代码改动。**

## 1. 实现（—已回滚）

按规格 §3.2：

- `crates/legacy-core/src/frame/tick.rs` 新增 `pub fn world_update_only(mem)` → `crate::world::update::update_world(mem)`（只跑 `UpdateWorld`07:CB29 及其子件，不跑 RandomNumbers/CheckBankSwitch/UpdateTimer/GoMainRoutine/FrameCount/NMI）。
- `crates/legacy-core/src/frame/engine.rs` span 分支（原 232-235 行）改为：`if is_gameplay { world_update_only } ; iter_span_left -= 1`；`is_gameplay = $001D==0 && $001E==3 && frame_index>21`（规格 §3.1）。

红测（engine tests）：`gameplay_span_tick_runs_world_update`
- 改前（去掉 `world_update_only` 调用）：`panicked at ...engine.rs: 游戏内 span 帧应执行一次 UpdateAllEnemies（07:F345）；实测 f345=0` → **红**。
- 改后：`test frame::engine::tests::gameplay_span_tick_runs_world_update ... ok` → **绿**。

## 2. 观测：计数对、页面错

`--trace rom` 2400 帧（同一脚本、与 #242 同源）：

| 帧 | f345 | f351 | f3aa | f37f |
|---|---|---|---|---|
| f480（改后） | 1 | 6 | 6 | 2 |
| f481（改后） | 1 | 6 | 6 | 2 |
| **f482（改后）** | **1** | **6** | **6** | **2** |
| **f483（改后）** | **1** | **6** | **6** | **2** |
| f484（改后） | 1 | 6 | 6 | 2 |

改前 f482/f483 全 0（`/tmp/p243/rom.jsonl`，上一轮基线）。⇒ **P2 通过**（计数与 emu f482/f483 的 `1/6/6/2` 一致）。

但标准双腿随即变差：

| 跑 | 比较帧 | 首分歧 |
|---|---|---|
| 改前（HEAD） | 584 | **无（0/584 差）**（`/tmp/r243base`） |
| 改后 600 帧 | 584 | **f484 `$0405` offset5 emu0/rust64，12B，分歧 117/584**（`/tmp/r243b`） |
| 改后 2400 帧 | 2368 | f484 `$0405` 12B，分歧 1757/2368（`/tmp/r243a`） |

⇒ **P1 否**（首分歧不是 f1904、而是前移到 f484）、**P3 否**（f484 页面 12B）、**P4 否**（600 帧不再 0）。

## 3. 根因（B 级，代码+实测）

`$0405` 是槽0 `data05` 的 bit6，写源 `crates/legacy-core/src/enemy/slot_cycle.rs:144-176`：

```rust
let parity = ((x >> 4) ^ mem.read_ram(crate::ram_map::FRAME_COUNT)) & 1;
let nd = (d & 0xBF) | (parity << 6);
```

bit6 是 **FrameCount 奇偶**的 30fps 动画标。emu 在 f482/f483 也跑 `F3AA`（计数 6），但槽位 bit6 与 f481 同相（f481/f482/f483 页面逐字节 0 差）⇒ emu 在这两帧读到的 FC **未变**；而 Rust 的 FC 在 f481 迭代尾已 `+1`（`crates/legacy-core/src/frame/tick.rs:330-343` 的 `else if ... write_ram(FRAME_COUNT, +1)`），于是补跑世界更新时 bit6 提前一帧翻转，f484 页面错 12B。

这暴露的是「迭代声明门队列后 FC 何时增」的时序，不是「补不补世界更新」：补更新本身（计数 6/6）是对的，错在 span 帧读到的 FC 相位。

### 3.1 附带实验（已回滚）：把 FC 增量推迟到 span 尾

改 `tick.rs` 的 FC 分支为「任何门队列非空 ⇒ `iter_span_fc=true`（推迟到 `settle_iteration` 增）」，期望 f482/f483 读到未增 FC、f484 读到 +1：

- 600 帧实测：首分歧 **f467 `$0405` 8B**（emu64/rust0），117→132 帧差 ⇒ 更差。
- 原因（推断，C 级）：不同 span 的迭代完成点与 FC 自增点在 emu 里并不统一（f466 窗口与 f482 窗口相反），「一律推迟」会打穿 f466 附近既有对齐。已 `git checkout` 回滚。

## 4. 决定

- 按规格 §5：**回滚**，不把「计数对了但页面更差」的改动留在树上；`git status` 确认 `crates/` 无改动。
- 规格需要重写的是「span 迭代的 FC 自增时点」：给出每个 span（至少 f466/482/672/1136/…）在 emu 侧 FC 与 `F3AA` 的逐帧相位，及是否按门队列长度分派。当前规格只说了「补哪些入口」。
- 我建议 #242 追加一节「FC 时点表」，或 PMO 裁定 #243 先按「计数证据 + 伪证结论」收口、实现另开卡。

## 5. 复跑命令

- 单测：`cargo test -p legacy-core --lib gameplay_span_tick_runs_world_update`（实现期）。
- 计数：`./target/debug/game-shell-pc --headless --script /tmp/p243.script --frames 2400 --trace rom --trace-out <out.jsonl>`（实现期输出 /tmp/p243/rom-fix.jsonl；改前 /tmp/p243/rom.jsonl）。
- 双腿：`tools/tas_replay_diff.py replay --inputlog movies/lordtom-metroid-100p.inputlog --allow-rust-missing`，`--frames` 取 600 / 2400、`--out` 取 /tmp/r243base（回滚后基线 0/584）、/tmp/r243b、/tmp/r243a。


---

# 附录：#439 后 TAS 重基线（round 21b）

> 任务：`#440`。基线 HEAD：`c99b29e3`（含 `#439` 的 boot 跨帧等待）。`crates/` 零改动。
> 结论日期：2026-12-08。

## §0 结论

1. **4000 帧首分歧**：原始帧轴 f1（上电 128B，已知非 ROM 行为）；跳过 boot 盲区 f1–f16 后 f27 `$0441` 4B（敌人生成相位，`#319/#320` 已登记）；正式 post-boot 窗口（`--start 28`）**f468 `$0405` 8B**。
2. 与 `#431` 的 f467 `$0405` 5B 对照：**帧后移 1（467→468）、字节 5→8**。这是 `#439` 把 boot 初始化拆成跨帧后的直接结果；`#439` 没有消掉后续分歧，只把它推后一拍。
3. **整片 120540 帧（帧轴）**：`first_divergence = f1861 $0401`（emu `0x6E` / rust `0x6D`，**8B**），`compared=120104`，`diverge_frames=118273`，`emu_missing=321`，`rust_missing=115`。与旧 state（`#433` 同 emu 腿）逐字段**完全相同**——`#439` 只改 boot 段，f1861 后的漂移未变。
4. **L1 四态：FAIL-UNREACHED**。emu 末帧 `GameMode=1 / MainRoutine=4 / EndingType=0 / AtEnding=0 / IsCredits=0`，末段 540 帧无任何结局阳性帧；`may_judge_rust=False`，Rust 侧不判。该片 120540 帧本身不包含结局，不能用它做「100% 通关」结论。
5. **L4**：172 格 / match 22 / diff 150 / blocked 0，与 `#429` 基线一致；`#439` 不影响 L4 判据面。

## §1 四组读数（同 HEAD、同输入）

| 组 | 命令 | 比较/分歧 | 首分歧 |
|---|---|---|---|
| 4000 raw | `--frames 4000` | 3967 / 3517 | f1 `$0404` 128B（上电） |
| 4000 skip boot | `--frames 4000 --start 17` | 3958 / 3515 | **f27 `$0441` 4B**（spawn phase） |
| 4000 post-boot | `--frames 4000 --start 28` | 3954 / 3514 | **f468 `$0405` 8B** |
| 整片帧轴 | 见 §3 | 120104 / 118273 | **f1861 `$0401` 8B** |

f468 的 8B（FCEUX→Rust）：

```
0405 00→40   0415 40→00   0425 00→40   0435 40→00
0445 1A→42   0449 00→01   0455 42→1A   0459 01→00
```

这是 `F3AA` 的 `bit6=((X>>4)^FrameCount)&1` 槽对反相 + slot4/5 delay 互换；不是新的算法差，见 `#431/#432`。

## §2 与 #431 的对照

| 项 | #431（HEAD 8e88fa78） | #440（HEAD c99b29e3） | 变化 |
|---|---|---|---|
| 首 boot 后分歧 | f467 `$0405` 5B | **f468 `$0405` 8B** | 后移 1 帧；字节 5→8 |
| f468 内容 | 3B（`$0451/$0455/$0459`） | 8B（上述槽对整组） | 多 5B（bit6 反相组 + delay） |
| 整片首分歧 | 未在本 HEAD 跑 | f1861 `$0401` 8B | 新增基线；旧 state 同值 |

结论：`#439` 的 boot 跨帧使 f467 的 5B 消失，但同一槽组在 f468 完整出现（8B）；后续 f469 仍 2B。**不能把“f467 消失”当成首分歧消失**。

## §3 整片 120540 帧（帧轴）

命令（Rust 腿用正确 JSON 输出面；`game-shell-pc --state-out` 是 CSV，不能给 `tas_authenticity`）：

```bash
# 1) 新 Rust 全片 JSON state
./target/debug/rust_screenshot --schedule /tmp/r257s/rust/full.sched \
  --out /tmp/r440/shotsjson --state-out /tmp/r440/rust/fulljson.state.jsonl
# 2) emu/checkpoints 复用旧整片参考（#439 不改 emu；旧 emu trace 与 #433 同源）
mkdir -p /tmp/r440/run2/rust
ln -s /tmp/r257s/{emu,checkpoints,work} /tmp/r440/run2/
ln -s /tmp/r440/rust/fulljson.state.jsonl /tmp/r440/run2/rust/full.state.jsonl
python3 tools/tas_authenticity.py judge --run /tmp/r440/run2 --auth-out /tmp/r440/auth-new
# 3) 帧轴逐帧比较（脚本见 analysis/verify/441/full_diff.py）
python3 analysis/verify/441/full_diff.py
```

读数（`analysis/verify/441/full/full_frame_axis.json`）：

| 字段 | 值 |
|---|---|
| emu_frames | 120219 |
| rust_frames | 120332 |
| emu_missing | 321（前 5: 2,4,5,6,11） |
| rust_missing | 115 |
| compared | 120104 |
| diverge_frames | 118273（漂移计数，不是缺陷数） |
| first_divergence | f1861 `$0401` offset1，emu 0x6E / rust 0x6D，8B |

8B 明细：`$0401` 6E/6D、`$0405` 1A/5A、`$0421` 65/66、`$0425` 1E/5E、`$0431` 97/96、`$0435` 5A/1A、`$0445` 18/58、`$0455` 58/18。

与旧 state（`5ecf32bc…`）用同一脚本对比，f1861/8B/120104/118273 完全相同；新 state（`150f15c9…`，2.4GB）与旧 state 的差异只在 boot 段，f1861 后逐字节相同。

## §4 L1 四态

`analysis/verify/441/full/l1_emu.json` / `l1_both.json`：

- `verdict = FAIL-UNREACHED`；末段 f120000–f120539 中 `AtEnding==1` 0 帧、`IsCredits>=1` 0 帧。
- 末帧：`GameMode=1, MainRoutine=4, IsCredits=0, CreditPageNumber=0, EndingType=0, SamusAge=101, AtEnding=0`。
- `may_judge_rust=False`；Rust 侧 `rust.present=true, deviates=true`（SamusAge 172 vs101），但因 emu 自己没过 L1，**不判 Rust**。
- 与旧完整跑（`/tmp/r257s`，同一 emu 腿/checkpoints）比较：旧也是 `FAIL-UNREACHED`，末帧值相同 ⇒ `#439` 不改变 L1 结论。

## §5 L4 172 格

```bash
python3 tools/parity.py l4 --json-out /tmp/r440/l4.json
```

`cells=172, match=22, diff=150, blocked=0`（`analysis/verify/441/l4/l4.json` sha `f3b1eb52…`）。与 `#429` 的 172/22/150 完全一致；`baseline=absent` 是工具未读 ratchet 文件，不是拒跑。

## §6 证据索引

- `analysis/verify/441/tas4000s17/report.json` — sha `7e0df2b5…`
- `analysis/verify/441/tas4000s28/report.json` — sha `8546b69c…`
- `analysis/verify/441/l4/l4.json` — sha `f3b1eb52…`
- `analysis/verify/441/full/full_frame_axis.json` — sha `d712596e…`
- `analysis/verify/441/full/l1_emu.json` — sha `69d8d983…`
- `analysis/verify/441/full/l1_both.json` — sha `f2187c44…`
- 新 Rust full state：`/tmp/r440/rust/fulljson.state.jsonl`，2,4xx,xxx,xxx B，sha `150f15c9…`（2.4GB，不入库；命令见 §3）
- `analysis/verify/441/full_diff.py`、`README.md`

## §7 边界

- 整片 emu 腿复用 `/tmp/r257s/emu`（与 #433 同源 FCEUX 参考）；`#439` 只改 Rust 腿，故 emu 参考不变。不是在新模拟器上重跑 emu。
- `emu_missing=321`、`rust_missing=115` 是采样缺口，不是缺陷；首分歧按可比帧计，缺口可能右移首分歧（本表已标）。
- L1 是「影片内是否到达结局」；本片 120540 帧不包含结局，FAIL-UNREACHED 不表示 Rust 逻辑错。
- `diverge_frames` 是漂移计数，不用于缺陷数量或族分布；族归因见 #429/#434。
