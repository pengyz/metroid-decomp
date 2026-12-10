# span 帧 ROM 实际动作集：f482–f485 cputrace 全序列

> 任务 #486。只读取证：FCEUX-wine 2.2.3 + `memory.registerexec` 现采；`crates/`、
> `tools/` 零改动。本文所有帧号是**文档/TAS 报告的 1-based f**：脚本从 1 开始计帧，
> 回调挂在该帧 `emu.registerafter`。原始 0-based 版是 `/tmp/span_trace.tsv`，本文使用
> 已 +1 归一化的 `/tmp/span_trace_f.tsv`。

## 0. 结论

1. **ROM 的 `UpdateWorld` 不是“每帧各跑一次完整更新”。** f481、f482 都是完整迭代；
   f483 的 `UpdateWorld` 从
   `CB29` 进入，只跑前缀 `UpdateAllEnemies`→`UpdateSamusProjectiles`→`UpdateSamus`，
   随后 CPU 停在 `UpdateSamus` 内跨过整帧 f484；f485 才从 `AreaRoutine ($95C3)`
   继续跑后缀并执行 `C0C5 INCFrameCount`。f484 除 NMI/音效外**没有任何世界动作**。
2. f482 是上一个完整迭代（含全部 19 件与 `C0C5`）。因此 f482–f485 的实际动作集是：
   **完整 → 前缀/半迭代 → 空帧 → 后缀/收口**，不是 #482 表里的“f482/f483 都完整”。
3. #484 在 f482、f483 **各补一次完整 `update_world()`**。f482 是 ROM 本来就有、
   Rust 漏掉的完整更新；f483 的 ROM 只有前缀，补丁多跑了后缀；f484 的 ROM 为空，
   Rust 本来就走完整更新。因此补丁相对修前基线多推了 2px（含 f482 本应补的 1px），
   相对 ROM 则在 f483 多后缀、f484 多整段。它修好 `$0440` 是“slot4 恰好欠 2px、
   补 2px 后归零”的巧合；同一补丁让 `$0450` 从 +2 变 +4、morphball f820 从 43 变 45。
4. 正确动作集不是“在 span 帧补一次世界更新”，而是**一次可恢复的 `UpdateWorld`**：
   f482 完整、f483 只前缀、f484 空、f485 只后缀 + `C0C5`，f486 下一轮完整。
   判据见 §4；实现建议与否证见 §4.2。

### 0.1 对已验收 #482（`docs/findings/tas-round36.md`）的更正

本卡**更正 #482 §1/§3/§4 的模型**，原文保留、不删：

| 位置 | #482 旧结论 | 本卡现采 |
|---|---|---|
| `tas-round36.md:5-6`、`:40-41` | f482/f483 两帧 emu 都“完整跑世界更新”（`F345=1/F351=6/F3AA=6/F37F=2`） | f482 完整；**f483 只前缀**（无 `95C3` 后 8 件、无 `C0C5`）；f484 才是空帧 |
| `tas-round36.md:43-47` | Rust “整帧更新被 span 门吞掉”，f484 起恢复、符合“span 结束后补跑” | Rust 不是吞掉；是**整轮迭代错位**：f482 漏完整、f483 只该前缀、f484 却跑了完整、f485 应只后缀 |
| `tas-round36.md:49-50` | slot4 x 在 f482/f483 停滞“与 0 次更新一致” | f483 的前缀已把 x4 199→200（`$2D` 仍 199）；f484 才停滞 |

因此本文 **supersedes #482 §2–§4 对 f482/f483 的世界更新描述**；#482 的
`rom.jsonl` Rust 计数（f482/f483 全 0、f484 恢复）仍有效，被更正的是 emu 侧
“两帧都完整”的解释与“span 门吞掉整帧”的措辞。`tas-round36.md` 因写面限制未原地加
日期指针，此处给出上表作为可追溯更正。

## 1. 复现与工件

### 1.1 采集脚本

`/tmp/span_trace_f.lua`（不入库，只读；`memory.registerexec` 挂 29 个入口）：

```lua
local out = os.getenv("OUT"); local maxf = tonumber(os.getenv("MAXF") or "501")
local w = io.open(out, "w"); local frame = 1
local function hit(name)
  w:write(string.format("%s\t%d\t%d\t%d\t%d\n", name, frame,
    memory.readbyte(0x2D), memory.readbyte(0x1D), memory.readbyte(0x1E)))
end
local entries = {
  {0xCB29,"CB29_UpdateWorld"}, {0xC0BC,"C0BC_MainLoop"},
  {0xC0C5,"C0C5_IncFC"}, {0xC0D9,"C0D9_NMI"},
  {0xB3B4,"B3B4_SoundEngine"}, {0xF345,"F345_UpdateAllEnemies"},
  {0xF351,"F351_UpdateEnemy"}, {0xF3AA,"F3AA_Data05Bit6"},
  {0xF37F,"F37F_CheckVisible"}, {0xF852,"F852_CrawlerGate"},
  {0xD4BF,"D4BF_UpdateProjectiles"}, {0xCC0D,"CC0D_UpdateSamus"},
  {0x95C3,"95C3_AreaRoutine"}, {0xD7B3,"D7B3_UpdateElevator"},
  {0xD9D4,"D9D4_UpdateAllStatues"}, {0xFA9D,"FA9D_EnemyExplosions"},
  {0xFC65,"FC65_UpdateAllMellows"}, {0xF93B,"F93B_EnProjectiles"},
  {0xFBDD,"FBDD_SkreeProjectiles"}, {0x8B13,"8B13_SamusEnterDoor"},
  {0x8B79,"8B79_UpdateAllDoors"}, {0xFE1B,"FE1B_TileBlasts"},
  {0xF034,"F034_CollisionDetection"}, {0xE0C1,"E0C1_DisplayHUD"},
  {0xFAF2,"FAF2_PipeBugHoles"}, {0xDB17,"DB17_CheckMissileToggle"},
  {0xDB37,"DB37_UpdateAllPowerUps"}, {0xFDE3,"FDE3_UpdateTourianItems"},
}
for _,e in ipairs(entries) do
  pcall(function() memory.registerexec(e[1], function() hit(e[2]) end) end)
end
emu.registerafter(function()
  w:write(string.format("F\t%d\t%d\t%d\t%d\t%d\t%d\t%d\t%d\n", frame,
    memory.readbyte(0x2D), memory.readbyte(0x1D), memory.readbyte(0x1E),
    memory.readbyte(0x0440), memory.readbyte(0x0450),
    memory.readbyte(0x0441), memory.readbyte(0x0451)))
  frame = frame + 1
  if frame >= maxf then w:close(); os.exit(0) end
end)
```

运行：

```sh
OUT='Z:\tmp\span_trace_f.tsv' MAXF=501 xvfb-run -a wine \
  analysis/traces/fceux-poc/fceux223.exe -nothrottle -pause 0 -readonly 1 \
  -playmovie 'Z:\home\peng\workspace\metroid-decomp\movies\lordtom-metroid-100p.fm2' \
  -lua 'Z:\tmp\span_trace_f.lua' \
  'Z:\home\peng\workspace\metroid-decomp\rom\Metroid (USA).nes'
```

- 输出 `/tmp/span_trace_f.tsv`，3530 行，sha256
  `659da52ff81245d4186d271597f42a3d407b9f22ca43107c48ba43d30c07a2a5`。
- 每行：`name<TAB>f<TAB>FC<TAB>GM($1D)<TAB>MR($1E)`；`F` 行另带
  `$0440/$0450/$0441/$0451`（槽4/5 的 y/x）。
- 原 0-based 文件 `/tmp/span_trace.tsv`（sha256
  `…`）只作为“+1 前”的审计工件保留，本文不引用其帧号。

> `analysis/traces/.archive/case-span227rom-20261130-120356/case-span227rom.cputrace.log`
> 当前 **0 行**，#482/#484 引用的 f482/f483 cputrace 已不可复算。本文不复用那份计数。
> 原 trace 为空，**原推导口径不可复算**；本文现采逐帧计数 f482=1/6、f483=1/6，
> 数值与 #482 相同，可独立复核的是数值；#482 的“f482/f483 两帧都完整”解释不成立，
> 因为 f483 的计数只到前缀（无后缀、无 `C0C5`），f484 才是 **0/0**。

### 1.2 同帧 RAM

`/tmp/f442/rams.bin`（122700×2048B，sha256
`2381357057a56194a8c27476797a12516fba14b3c0b5b11aea96f888717b0df1`），
第 f 帧取 `(f-1)*2048 + $400 .. +$4FF`：

| f | FC($2D) | GM | MR | y4($0440) | y5($0450) | x4($0441) | x5($0451) |
|---|---|---|---|---|---|---|---|---|
| 481 | 198 | 0 | 3 | 40 | 40 | 198 | 102 |
| 482 | 199 | 0 | 3 | 40 | 40 | **199** | 102 |
| 483 | 199 | 0 | 3 | **41** | 40 | **200** | 102 |
| 484 | 199 | 0 | 3 | 41 | 40 | 200 | 102 |
| 485 | 200 | 0 | 3 | 41 | 40 | 200 | 102 |
| 486 | 201 | 0 | 3 | 41 | 40 | 200 | 103 |

`FC` 在 f482–f484 恒 199，f485 才变 200；槽4 y 在 f483 前缀里 40→41；
槽5 到 f486 仍未动。**不能用“每帧 FC+1”解释这段**。

## 2. 逐帧入口计数（A 级）

计数来自 `/tmp/span_trace_f.tsv` 的精确 `name` 计数。`F` 行不参与。

| 入口 | 地址 | f481 | f482 | f483 | f484 | f485 | f486 |
|---|---|---|---|---|---|---|---|
| C0D9 NMI | `07:C0D9` | 1 | 1 | 1 | 1 | 1 | 1 |
| B3B4 SoundEngine | `$B3B4` | 1 | 1 | 1 | 1 | 1 | 1 |
| C0BC MainLoop | `07:C0BC` | 1 | 1 | 1 | **0** | **0** | 1 |
| CB29 UpdateWorld | `07:CB29` | 1 | 1 | 1 | **0** | **0** | 1 |
| F345 UpdateAllEnemies | `07:F345` | 1 | 1 | 1 | **0** | 0 | 1 |
| F351 UpdateEnemy | `07:F351` | 6 | 6 | 6 | 0 | 0 | 6 |
| F37F CheckVisible | `07:F37F` | 2 | 2 | 2 | 0 | 0 | 2 |
| F3AA data05 bit6 | `07:F3AA` | 6 | 6 | 6 | 0 | 0 | 6 |
| F852 Crawler gate | `07:F852` | 2 | 2 | 2 | 0 | 0 | 2 |
| D4BF UpdateProjectiles | `07:D4BF` | 1 | 1 | 1 | 0 | 0 | 1 |
| CC0D UpdateSamus | `07:CC0D` | 1 | 1 | 1 | 0 | 0 | 1 |
| 95C3 AreaRoutine | `$95C3` | 1 | 1 | **0** | 0 | **1** | 1 |
| D7B3 UpdateElevator | `07:D7B3` | 1 | 1 | 0 | 0 | 1 | 1 |
| D9D4 UpdateAllStatues | `07:D9D4` | 1 | 1 | 0 | 0 | 1 | 1 |
| FA9D EnemyExplosions | `$FA9D` | 1 | 1 | 0 | 0 | 1 | 1 |
| FC65 UpdateAllMellows | `$FC65` | 1 | 1 | 0 | 0 | 1 | 1 |
| F93B EnProjectiles | `$F93B` | 1 | 1 | 0 | 0 | 1 | 1 |
| FBDD SkreeProjectiles | `$FBDD` | 1 | 1 | 0 | 0 | 1 | 1 |
| 8B13 SamusEnterDoor | `$8B13` | 1 | 1 | 0 | 0 | 1 | 1 |
| 8B79 UpdateAllDoors | `$8B79` | 1 | 1 | 0 | 0 | 1 | 1 |
| FE1B TileBlasts | `$FE1B` | 1 | 1 | 0 | 0 | 1 | 1 |
| F034 CollisionDetection | `07:F034` | 1 | 1 | 0 | 0 | 1 | 1 |
| E0C1 DisplayHUD | `07:E0C1` | 1 | 1 | 0 | 0 | 1 | 1 |
| FAF2 PipeBugHoles | `$FAF2` | 1 | 1 | 0 | 0 | 1 | 1 |
| DB17 MissileToggle | `$DB17` | 1 | 1 | 0 | 0 | 1 | 1 |
| DB37 AllPowerUps | `07:DB37` | 1 | 1 | 0 | 0 | 1 | 1 |
| FDE3 TourianItems | `07:FDE3` | 1 | 1 | 0 | 0 | 1 | 1 |
| C0C5 IncFrameCount | `07:C0C5` | 1 | 1 | **0** | 0 | **1** | 1 |

读法：

- **f481 完整迭代**：`CB29` 前缀 11 件 + 后缀 8 件 + `C0C5`。
- **f482 完整迭代**：同 f481 全部 19 件 + `C0C5`（上一轮）。
- **f483 半迭代**：`CB29` 前缀 `F345/F351/F37F/F3AA/F852/D4BF/CC0D` 全跑，
  但 `95C3` 及其后 0 次、`C0C5` 0 次。CPU 在 `CC0D UpdateSamus` 内越界到下一帧。
- **f484 空帧**：只有 `C0D9 NMI` + `B3B4 SoundEngine`；`C0BC/CB29/F345…` 全 0。
  这不是“span 门吞了世界更新”，是 ROM 自己还没从 f483 的 `UpdateSamus` 返回。
- **f485 半迭代收口**：`CB29` 0 次（不重新进入），从 `95C3` 起跑后缀 8 件并
  `C0C5` 一次；`F345/F351` 均 0。
- **f486 下一轮完整**：与 f481/f482 相同。

### 2.2 Rust span 分支对照

`/tmp/r482/rom.jsonl`（Rust `--trace rom`，同影片/同输入；字段 `f345/f351/f3aa/f37f/uip`）：

| f | ROM（本卡现采） | Rust 基线 | Rust + #484 补丁 |
|---|---|---|---|
| 481 | 完整 | `1/6/6/2`，uip=1 | 同基线 |
| 482 | **完整** | **`0/0/0/0`，uip=0** | `1/6/6/2` |
| 483 | **只前缀**（无后缀/C0C5） | **`0/0/0/0`，uip=0** | `1/6/6/2` |
| 484 | **空帧**（仅 NMI/音效） | **`1/6/6/2`，uip=1** | 同基线 |
| 485 | **只后缀**（F345/F351=0） | `1/6/6/2`，uip=1 | 同基线 |
| 486 | 完整 | `1/6/6/2`，uip=1 | 同基线 |

- Rust 基线的 `uip`（进入 `main_loop_iter` 次数）在 f482/f483 都是 0，说明 span 分支
  根本没进主迭代；f484 才补一次完整迭代。
- #484 补丁把 f482/f483 的 `f345` 从 0 改成 1/6，看似“与 ROM 一致”，但 ROM 在 f483
  只有前缀、f484 没有迭代；补丁在这两帧给的完整迭代与 ROM 的动作集不同。
- `uip` 不是 `CB29`：`uip` 统计主循环入口，f483 的 ROM `CB29=1/C0BC=1`，但 f484
  `C0BC=0`，说明 f483 的主循环体跨帧未返回。

`F` 行同帧值（`/tmp/span_trace_f.tsv`）：

| f | FC | y4 | y5 | x4 | x5 |
|---|---|---|---|---|---|
| 481 | 198 | 40 | 40 | 198 | 102 |
| 482 | 199 | 40 | 40 | 199 | 102 |
| 483 | 199 | 41 | 40 | 200 | 102 |
| 484 | 199 | 41 | 40 | 200 | 102 |
| 485 | 200 | 41 | 40 | 200 | 102 |
| 486 | 201 | 41 | 40 | 200 | 103 |

## 3. 子系统判定：有/无与地址

| 子系统 | f483（span 第一帧） | f484（空帧） | f485（收口帧） | 地址 |
|---|---|---|---|---|
| 世界更新入口 | **有**（只进一次不返回） | 无 | 无（接续前一轮，不重入） | `07:CB29` |
| 敌 AI/对象移动 | **有**：6 槽 `F351`、`F3AA`×6、`F852`×2 | 无 | 无 | `07:F345/F351/F3AA/F852` |
| 子弹/导弹 | **有** | 无 | 无 | `07:D4BF` |
| Samus 物理/输入 | **有**（在此跨帧阻塞） | 无 | 无 | `07:CC0D` |
| 区域逻辑 | 无 | 无 | **有** | `$95C3` |
| 电梯/雕像/HUD/道具/门 | 无 | 无 | **有**（各 1 次） | `07:D7B3/D9D4/E0C1/DB37/8B13/8B79` |
| 碰撞检测 | 无 | 无 | **有** | `07:F034` |
| FCI（`INCFrameCount`） | **无** | 无 | **有**（199→200） | `07:C0C5` |
| 渲染（HUD/OAM 页清） | 前缀 `SpritePagePos←0`；未 HUD | 无 | **DisplayHUD** + `SpritePagePos` 尾清 `$F4` | `07:E0C1` / `07:CB29` 尾 |
| NMI / OAM DMA / 音效 | **有**（每帧） | **有** | **有** | `07:C0D9` / `$B3B4` |

结论：**ROM 不是“span 帧补世界更新”，而是 `UpdateWorld` 的一次调用跨了 3 个 NMI 帧。**
前缀与后缀之间只有一个真正的空帧（f484）；`SoundEngine` 与 NMI 一直运行。

## 4. #484 为什么“修好 `$0440`、修坏 `$0450`/morphball”

### 4.1 补丁实际做了什么

`docs/findings/tas-round37-experiment.patch` 在 `frame/engine.rs` 的 span 分支：

```diff
 if in_span {
     self.mem.iter_span_left -= 1;
+    if self.mem.main_routine() == 3 {
+        crate::world::update::update_world(&mut self.mem);
+    }
 }
```

这段在 **f482、f483 各调用一次完整 `update_world()`**；而 ROM 的实际动作集是
f482 完整、f483 只前缀、f484 空、f485 只后缀。补丁因此比 ROM 多跑：

1. f483 的后缀（`95C3` 起 8 件 + `C0C5`）——ROM 要到 f485 才做；
2. f484 的整段 19 件——ROM 这帧完全不做。

`update_world()` 每次都会走 `UpdateAllEnemies`→`F351`→`EnemyMove`，对未被
地形/边界挡住的对象最多推进 1px。补丁相对修前基线多两次完整更新入口（f482、f483），
实测在 f517/f583 累计为 +2px；其中 f482 是 ROM 本来就有、Rust 漏掉的，
f484 的整段则是 ROM 完全没有的纯多余。
#484 读数（同输入、同判据）：

| 量 | 修前 | 修后 | 同帧 emu |
|---|---|---|---|
| `$0440` f517/f583 | `0x3F` | `0x41` | `0x41` |
| `$0450` f517/f583 | `0x41/0x62` | `0x43/0x65` | `0x3F/0x61` |
| morphball f820 槽B y | 43 | **45** | 43（金值） |

- slot4（`$0440`）修前比 emu **少 2**，补丁给的 +2 恰好补齐 ⇒ 看起来“修好”。
- slot5（`$0450`）修前比 emu **多 2/1**，同一 +2 让差扩到 **4/4**。
- morphball 槽 B 修前与金值一致（43），补丁 +2 ⇒ 45，金值锚红。

**统一机制**：补丁给所有对象加同一个 +2 位移（一次补漏 + 一次多跑）；结果好坏
完全取决于该对象修前欠/超多少。
这不是“哪个槽特殊”，而是“全局多跑两次更新”。#484 说“与 emu 计数一致”只在
f482 成立；f483 的 ROM 是前缀、f484 是空帧，补丁在这两帧的完整更新与 ROM 不同。

### 4.2 正确动作集（按 f 顺序）

| f | ROM 实际 | Rust 应做 | 不应做 |
|---|---|---|---|
| 482 | 完整 `CB29` 19 件 + `C0C5` | 一次完整 `update_world()` | 跳过 |
| 483 | `CB29`→`F345/F351/F3AA/F37F/F852/D4BF/CC0D`；阻塞 | 前缀，停在 `UpdateSamus` 之后（或之前，见 §4.3） | 后缀、`C0C5`、`DisplayHUD` |
| 484 | 仅 NMI/音效 | 空帧：不跑世界、不推进移动、不 `C0C5` | 任何 `update_world()` |
| 485 | 从 `95C3` 起 8 件 + `C0C5` | 后缀 + `C0C5` | `CB29`、`F345`、再次前缀 |
| 486 | 下一轮完整 | 完整 | 继续后缀 |

实现上需要一个**可恢复的迭代状态机**，不能靠“span 帧再跑一次完整更新”：

```text
WorldIterStage = Idle | PrefixDone
tick:
  if stage == Idle && this iteration starts:
      run prefix through UpdateSamus; stage = PrefixDone   // f483
  else if stage == PrefixDone && frame is the resume frame:
      run suffix from AreaRoutine through TourianItems
      IncFrameCount; stage = Idle                          // f485
  else:
      no world work                                        // f484
```

### 4.3 拆分点与“不在此处补”的边界

- 前缀/后缀分界在 `AreaRoutine ($95C3)` 之前：f483 已进入 `CC0D UpdateSamus` 并在其中
  跨帧；f485 从 `95C3` 开始。是否把 `CC0D` 归前缀，取决于 `UpdateSamus` 内部能否在
  Rust 侧拆分；本文只给 ROM 可观测边界。
- **不建议**在 `frame/engine.rs` 的 span 分支里调用完整 `update_world()`；那是 #484
  已证伪的做法。
- 真正实现需要把 `world::update::update_world` 拆成 `prefix/suffix` 两段，
  并在 `frame/tick.rs`/`engine.rs` 保存 `WorldIterStage`；这不是本卡写面，列入下张实现卡。
- 若暂时不拆 `update_world`，**不要**用“补一次完整更新”近似；会系统性打红
  morphball 金值和 slot5。

## 5. 可证伪预测

按 §4.2 实现后，同影片、同输入、判等面 `$0400-$04FF`：

1. `F345/F351/F3AA/F37F/F852` 计数应为：f482 `1/6/6/2/2`、f483 `1/6/6/2/2`（仅前缀，
   不含后缀）、f484 `0/0/0/0/0`、f485 **全 0**（后缀不含敌更新）、f486 `1/6/6/2/2`。
2. `$0441` 应为 f482 199、f483 200、f484 200、f485 200（f484 不动）；
   `$0440` 应 f482 40、f483 41、f484 41、f485 41；`$0450` 应 f482–f486 恒 40。
3. **f484 的页内新增写应为 0B**（取法：同一 run 的 f484 页与 f483 页逐字节 diff；
   不要用整页 hash 跟参考比，前帧遗留差会被算进来）：ROM 这帧没有任何世界写；
   若实现后 f484 的 `$0400-$04FF` 相对 f483 仍有新差，说明空帧模型没对上，
   先查 NMI/sound 是否改了零页/对象页。
4. f483 差集应收缩到“前缀跑完但 FC 相位不同”的字段；`$0405/0415/0425/0435` 的 bit6
   仍可能因 FC 199 vs Rust 196 而反相——这属 #471/#474 的 FC 相位，不应在本卡修。
5. `$0440/$0450` 终态差（f517/f583）应减小而不是归零；若某一侧反而扩大，
   说明前缀/后缀边界或 FC 时刻错，不能以“计数对上”验收。
6. morphball 金值 f820 槽B 应保持 43；若变 45，说明又多跑了完整更新。

## 6. 边界

- 只覆盖一条影片的 f481–f486；其他 span 窗口是否同样“前缀/空/后缀”需另采，
  不能把本窗口当通用规律。本文只证这一窗口的 ROM 动作集。
- `B3B4 SoundEngine` 与 NMI 的 OAM DMA 未逐指令展开；只证“每帧各 1 次”。
- 本文没有实现修复，也没有改 `crates/`/`tools/`；`check` 目标 PASS25/0/3/1。
- 旧 `case-span227rom.cputrace.log` 为空，#482/#484 的原始 trace 数字不可复算；
  本文是独立重采，若与旧表冲突，以本文 `span_trace_f.tsv` 为准。
