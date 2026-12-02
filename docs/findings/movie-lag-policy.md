# Mesen2 lag 重放策略开关与整片结局重放（#282）

> 2026-12-02。卡：`tsk_01M8TBWX215968CW5X8M98`。写面：`tools/`、本文件。
> 关联：#174（整片 TAS 基线）、#190（lag 体常数）、#279（TAS work 实测）。

## 0. 问题

整片 TAS 重放（`movies/lordtom-metroid-100p.inputlog`，120540 帧）在 Mesen2 里
能否跑到结局？现有时序模型里 lag 帧是「硬件不推进、输入不消费」的帧；重放器按
影片帧 1:1 喂输入、不做 lag 合成。若真实硬件在该录像里有 lag 帧，重放就会错位，
结局可能到不了。本卡给 Mesen2 侧一个可切换的 lag 策略，回答「none/movie/fixed
三种口径下结局是否可达」。

## 1. 策略语义

| 策略 | 语义 | 与旧行为 |
|---|---|---|
| `movie`（默认） | 影片帧 1:1 注入；不合成 lag（当前 inputlog 无 lag 标记） | 逐字节同旧路径 |
| `none` | 同 `movie`：忽略影片 lag 标记（当前 inputlog 也没有） | 同上 |
| `fixed:N` | 每 N+1 个仿真帧重复上一帧输入一次（合成 lag） | 新行为，仅实验 |

实现：`tools/scenario_run.py` 解析 `lag_policy` 场景指令与 `--lag-policy` CLI；
`PLAN.lag_policy/lag_every` 下发；`tools/scenario_capture.lua` 的 `movieIndexOf()`
在 `fixed:N` 时把仿真帧映射回影片帧（lag 帧重复上帧输入），
`emuFrames=frames+floor(frames/(N+1))`，DONE 判 `emuFrames`，末帧采集同步映射。
`tools/tas_replay_diff.py --lag-policy` 透传 emu 腿。

## 2. 默认路径不回归

`replay --frames 2400`（不带 `--lag-policy`）首分歧 **f1861 `$0401` 8B**、
536/2368，与 #174 基线一致（`/tmp/p282default/report.json`）。

## 3. 整片 movie 重放

`scenario_run.py run /tmp/sc282full-movie.txt`：120541 帧跑完（约 34 分钟），
末帧快照 `analysis/traces/sc282-movie-full_f120541_end.{ram,ppu,apu}.hex` 采集齐。
末帧 RAM 页（按字节解 hex）：`GameMode($1D)=1`、`MainRoutine($1E)=4`、
`$1F=0x1A`；整片 trace 里 `$6872/$6883/$0080` 三列 120541 帧全 0。

## 4. 输入相位正确性

`tools/movie_import.py::read_inputlog` 以行号=帧、列 `p1 p2 cmd`。实测对齐：
**trace 帧 f 读的是 inputlog 第 f-2 个数据行**（按 1-based 行号；等价于复核里
「第 f-3 个」的 0-based 说法），首批 START 从数据行 9 出现在 trace f11。
120539 个可比帧里只有 **11 帧**不等：

| f | inputlog p1 | trace Joy1Status |
|---|---|---|
| 673/674/675 | `0x01` | `0x02` |
| 1310/1311 | `0x01` | `0x49` |
| 1905 | `0x00` | `0x01` |
| 2139 | `0x01` | `0x81` |
| 73737/73738 | `0x41` | `0x01` |
| 108001 | `0x41` | `0x42` |
| 108002 | `0x01` | `0x42` |

性质：这些帧的 trace 值是「上一帧/下一帧的输入组合」（如 `0x49=0x41|0x08`），
更像 **NMI 采 `$14` 的时刻与 inputlog 写入时刻的 latch 差（B 级）**；没有证据
表明 inputlog 位序有误，本报告不主张 R/L 位序差。

## 5. 结局判据与正控

机械判据（`docs/spec/tas-replay-authenticity.md:9`，A 级规格）：`ChooseEnding(07:CAF5)`
进 credits 前必写 `EndingType($6872)=1..5`；`AtEnding($6883)` 只在结局电梯
`07:D8BF` 的 `$8F` 分支 `AtEnding++`。

本跑：整片 trace 三列 `6872/6883/0080` 全 0；末帧 RAM 页 `$1D=1/$1E=4`。

**正控**：`sc282-movie-wram.frames.jsonl`（另一次重放，f1756 被杀）里
`SamusAge($687D)` 从 0 涨到 **4**（非零）⇒ `watch` 的 MEMTYPE=8 能读到 WRAM，
所以整片三列全 0 不是「读不到」；但整片那条 watch 没带正控。
⇒ 结论降为：「本次整片重放**没有观测到结局**（B 级；A 级需整片 watch 同时带
`SamusAge` 正控再跑一遍 34 分钟）」。

## 6. 三策略差异

- `none` vs `movie`：**逐字节等价**。同 2400 帧两策略各跑一次，emu trace
  `*.frames.jsonl` sha256 均 `64a72b0c…30`（1,326,301 B，2400 行）——当前 inputlog
  无 lag 标记，两策略走同一 `movieIndexOf`。
- `fixed:20` 窗口：**未测**。三次尝试均 rc=124（Mesen 跑到 2400 帧、未到
  `emuFrames=2400+floor(2400/21)=2514` 即被外层超时杀掉；期间 CPU 被整片占满）。
  复跑：`python3 tools/tas_replay_diff.py replay --inputlog movies/lordtom-metroid-100p.inputlog --frames 2400 --out /tmp/p282fix20 --allow-rust-missing --lag-policy fixed:20`

## 7. 结论

1. 整片录像在 `movie`/`none` 口径下能稳定重放到最后一帧（120541），**没有观测到
   结局**；这与「按影片 1:1 喂输入、不合成 lag」一致——录像含真实 lag 时重放器
   没有额外帧补偿。
2. 默认路径零副作用；`none`≡`movie` 有字节级证明。
3. 要回答「加上 lag 后能否到结局」，需要 `fixed:N` 或真实 lag 标记的全片重放；
   本次受串行锁与 34 分钟/条时间盒限制未做（建议另卡，并在 watch 里带
   `SamusAge` 正控）。

## 8. 边界与未覆盖

- 三策略整片只能串行（全局场景锁），一条约 34 分钟；`fixed:N` 整片未跑。
- 未加 savestate 能力，无法只重跑末段。
- 末帧 PPU 重建尝试失败（CHR base/palette 口径不对，出重复 tile），不作画面证据。
