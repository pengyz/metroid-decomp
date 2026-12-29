# f482/f483 整帧更新与 f481 相位：证据复核与最小修复规格

> 结论先行：**f481 前 bit6 相位校正是伪差，不得实现。** 标准双腿（`tas_replay_diff.py`）在 f466–f484 页面逐字节 0 差、600 帧 0 分歧；#241 的「Rust 相位反」来自辅助跑（`game-shell-pc --script`）与 emu 帧号整体差 1，不是引擎状态。  
> 游戏内 span 帧**不跑世界更新**是真实保真缺口（emu f482/f483 照常执行 `UpdateAllEnemies`），但它在本窗口不造成页面差；补更新是可选保真修复，不是首分歧修复。

## 0. 三个问题分开回答

| 问题 | 结论 | 级别 |
|---|---|---|
| f481 前 bit6 相位偏 | #241 辅助跑相位伪差，标准双腿 0 差 | A |
| f482/f483 Rust 整帧不跑更新 | 真（span 分支只减计数），emu 照常跑 | A |
| 该缺口是否造成 f484 10B | 否；标准双腿 f484 页面 0B | A |

## 1. 独立复核（标准双腿）

命令：

```bash
python3 tools/tas_replay_diff.py replay \
  --inputlog movies/lordtom-metroid-100p.inputlog \
  --frames 600 --out /tmp/r242 --allow-rust-missing
```

实跑结果：`分歧帧 0/600（比较 584 帧）；首分歧 无`。逐帧页面（emu `w.ens` vs Rust `w.iram[0x300:0x400]`）：

| 帧 | 页面差 | 槽4/5（data05,x）emu | Rust |
|---|---|---|---|
| 466 | 0B | (00,BC)/(00,92) | 同 |
| 481 | 0B | (5A,C5)/(1A,66) | 同 |
| 484 | 0B | (1A,C6)/(5A,67) | 同 |

注：表中 `(data05,X)` 为槽4/5；数值取自 `/tmp/r242` 原文件，见 §6。

### 1.1 #241 表为什么错

#241 的 Rust 列来自 `target/debug/game-shell-pc --trace rom --script ...` 辅助跑，不是 `rust_screenshot --schedule` 标准腿。比对签名：

- 辅助跑 f466 槽4/5=`(66,BC)/(26,92)`，与 emu **f467**（`66,BC`/`26,92`）相同；
- 辅助跑 f484 槽4/5=`(5A,C7)/(1A,68)`，与 emu **f485** 相同。

⇒ 辅助跑的状态整体**领先标准腿/emu 1 帧**；拿它逐帧对 emu，自然得到“f481 相位反、f484 10B”。

### 1.2 辅助跑为何差 1 帧（待 #243 注意）

`game-shell-pc --script` 的帧计数与 `rust_screenshot --schedule` 的 tick 编号起点不同（脚本第 1 行在 tick 1 生效，但 trace 的 `f` 在 tick 末递增）。**修复实现不要用辅助跑做对齐基准**；一律用 `tas_replay_diff.py` 的两腿。

## 2. ROM 事实：emu 在 f482/f483 确实跑更新

来自 `analysis/traces/case-span227rom.cputrace.log`（f=hf+15）：

| 帧 | CB29 | F345 | F351 | F37F | F3AA |
|---|---|---|---|---|---|
| f480 | 1 | 1 | 6 | 2 | 6 |
| f481 | 1 | 1 | 6 | 2 | 6 |
| **f482** | 1 | **1** | 6 | 2 | 6 |
| **f483** | 1 | **1** | 6 | 2 | 6 |
| f484 | 1 | 1 | 6 | 2 | 6 |

Rust `--trace rom` 在 f482/f483 无 state 行（span 分支只 `iter_span_left -= 1`），但 f484 页面已与 emu 相同：本窗口内两只 Crawler 的门/移动结果为「位置不变」，bit6 两次翻转奇偶抵消。

## 3. 最小修复规格（仅世界更新，不跑主循环）

### 3.1 判别游戏内 span 与 boot span

```rust
fn is_gameplay(mem: &Memory) -> bool {
    mem.read(0x001D) == 0x00   // GameMode = 0
        && mem.read(0x001E) == 0x03 // MainRoutine = GameEngine
}
```

- boot span（f2/f5/f21–f27）：`MainRoutine` 为 1/2/8，不补；
- R-load span（672–674 等）：`MainRoutine` 通常为 3，但与载房同帧；**本规格要求不在此帧叠加 `SetupRoom`**，只做世界更新。
- 禁止仅凭 `MainRoutine==3` 就补 boot：boot 早期 `MainRoutine` 可能为 3 的瞬态；必须同时 `GameMode==0` 且已过首次 GameEngine（可用 `frame_index > BOOT_END_TICK(21)` 作为保守下界，并在测试钉住）。

### 3.2 落点与顺序

`crates/legacy-core/src/frame/engine.rs:236-247` 当前：

```rust
if in_span {
    self.mem.iter_span_left -= 1;
} else {
    main_loop_iter(&mut self.mem);
    ...
}
```

改为：

```rust
if in_span {
    if is_gameplay(&self.mem) {
        tick::world_update_only(&mut self.mem); // 新函数：只跑 UpdateWorld 及其子更新
    }
    self.mem.iter_span_left -= 1;
} else { ... }
```

`world_update_only` 的实现：复用 `main_loop_iter` 中 `update_world(mem)` 那一段（`tick.rs:297` 起），**不**调用 `check_bank_switch` / `update_timer` / `go_main_routine` / `frame_count` 递增 / NMI 清旗。顺序必须是「先世界更新、后递减 span 计数」，保证最后一帧恢复主循环时不会再补一次。

### 3.3 明确不改

- 不改 `world/room_load.rs` 的 `SetupRoom`/装载时机；R-load 帧的 `EA2B` 与 `F345` 并存问题另开卡。
- 不改 `crawler_move_gate`、`LOAD_BASE`、`FRAME_CYCLES`、判等面。
- 不加帧号/房号特判。
- 不补 boot span（#226 已证盲目补更新会把首分歧前移到 f3/f4）。

## 4. 对 #241 的更正

`docs/findings/f484-trace-diff.md` 中：

- 「f481 前 bit6 相位偏」→ 删除，改「辅助跑相位伪差」；
- 「f482/f483 Rust 整帧漏更新」保留，但改「页面在 f484 已抵消，不构成首分歧」；
- 槽表以标准双腿重算，不再引用辅助跑。

## 5. 可证伪预测

按本规格实现后（f482/f483 补世界更新）：

| 预测 | 观测 | 否证判据 |
|---|---|---|
| P1 | 标准双腿 2400 帧首分歧仍为 f1904 `$0431` 4B | 首分歧前移到 f482/f483 → 补更新引入新差 |
| P2 | f482/f483 的 `F3AA` 计数 6、六槽 bit6 与 emu 同相 | f482/f483 页面出现新差 → 顺序或入口错 |
| P3 | f484 页面仍 0B | f484 出现差 → 多补/少补一次更新 |
| P4 | 600 帧 0 分歧不变 | 任意新分歧 → 实现越界 |

任一否证成立即回滚，不要靠调阈值掩盖。

## 6. 复跑与表格生成

```bash
python3 tools/tas_replay_diff.py replay \
  --inputlog movies/lordtom-metroid-100p.inputlog \
  --frames 600 --out /tmp/r242 --allow-rust-missing
python3 - <<'PY'
import glob,json
ep=glob.glob('/tmp/r242/emu-traces/*.frames.jsonl')[0]
E={json.loads(l)['f']:json.loads(l)['w']['ens'] for l in open(ep)}
R={}
for l in open('/tmp/r242/rust.state.jsonl'):
    d=json.loads(l); b=bytes.fromhex(d['w']['iram'])[0x300:0x400]; R[d['f']]=b.hex()
for f in (466,481,482,483,484):
    if f in E and f in R:
        e=bytes.fromhex(E[f]); r=bytes.fromhex(R[f])
        print(f, sum(a!=b for a,b in zip(e,r)))
PY
```

（若 emu/rust 某帧缺行，打印时明确标 MISSING，不静默跳过。）

## 7. 边界与证据级别

- A：标准双腿 600 帧 0 分歧、f466/481/484 页面 0B；emu f482/f483 `F345=1` 计数；Rust span 分支代码。
- B：辅助跑整体领先 1 帧（由两组槽签名对 emu f+1 匹配推得）；本窗口「位置不变、bit6 奇偶抵消」的解释。
- C：R-load 帧是否也应补世界更新（未在本窗口取证）。
- 本卡只写本文件；`crates/`、`tools/` 零改动。

## 8. 给 #243 的三条可执行答案

1. **补哪些入口**：只补 `UpdateWorld`（其内 `UpdateAllEnemies`），不补 NMI/计时/主循环；f482/f483 目标计数 `F345=1/F351=6/F37F=2/F3AA=6`。
2. **怎么分 boot**：`GameMode==0 && MainRoutine==3` 且 `frame_index>21`；boot span 不补。
3. **f481 校正**：不实现；那是辅助跑相位伪差。落点只在 `frame/engine.rs` 的 span 分支，先补世界更新、再递减 `iter_span_left`。
