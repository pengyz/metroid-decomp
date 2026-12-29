# FCEUX 对照重放：首死帧与 lag 集（#198）

> 目标：把 #197 的「100% 影片 FAIL-UNREACHED = 模拟器语义差异（B）」升 A 或否证。
> 结论：**Mesen 的 f5266 早死是非保真的（A）**；FCEUX 2.5.0 同片重放 120 540 帧从未死亡。
> 但 **FCEUX 2.5.0 自身也没有到达结局**，末帧仍在 `GameMode=0/MainRoutine=3`。所以「FAIL-UNREACHED」
> 不能整体归因于 Mesen：影片的录制环境（FCEUX 2.2.3）仍是最后一段未闭合的语义差异。

## §0 结论

| # | 结论 | 级 | 证据 |
|---|---|---|---|
| C1 | 同 ROM、同 FM2，FCEUX 2.5.0 前 120 540 帧**没有出现 `MainRoutine=4`（游戏结束）**；Mesen 在 f5266 死亡 | **A** | `analysis/traces/fceux198-full.tsv` 全表；`MainRoutine` 列无 `04` |
| C2 | FCEUX 的 lag 集与 Mesen 不同：≤5200 帧内 FCEUX 95 帧、Mesen 21 帧；首个 gameplay lag 485 vs 484 | **A** | §3 表；Mesen D 集来自 #192 |
| C3 | 因此 #197 的「Mesen 在 f5266 的早死是模拟器语义差异」由 B 升 **A** | **A** | C1+C2 合取，且影片数据/输入已在 #197 排除 |
| C4 | 但 FCEUX 2.5.0 末帧也未到结局：`GameMode=0 / MainRoutine=3 / EndingType=0 / AtEnding=0` | **A** | 末帧行；§5 |
| C5 | 故「FAIL-UNREACHED」不能被“换 FCEUX 2.5.0”修好；录制端 **FCEUX 2.2.3** 仍是必须的 oracle | **A（版本事实）** | FM2 `emuVersion 9816`；本机只有 2.5.0 |
| C6 | “Mesen 该改哪里”：lag 判定不能再用 V1 的类型权重，需改用实测 body 相位（#192/#195 的 R_MEASURED 口径）；但这只解释 f5266 早死，不保证到结局 | **B** | §6 |

## §1 环境与身份

| 项 | 值 |
|---|---|
| 模拟器 | `/usr/games/fceux`，Debian/Ubuntu 包 `fceux 2.5.0+dfsg1-1` |
| 二进制 sha256 | `667ec775e530e9166627a46423014bebb724fb2eb813c4d00a47cd165020cfa3` |
| git rev（strings） | `6c3a31a4f2c09be297a32f510e74b383f858773b` |
| ROM | `rom/Metroid (USA).nes`，sha256 `e6e6b7014685adae447ebb3833242815747bc1e5df83ade79f693fb67cf565b6` |
| 影片 | `movies/lordtom-metroid-100p.fm2`，sha256 `471b441cb2368c95cd450f53b5d5d24d061c0ad43465d61bc410a76d4117f7eb` |
| FM2 头 | `emuVersion 9816`（FCEUX 2.2.3 内核）、`romChecksum` 解码 = ROM 去头 MD5 `b2d2d9ed68b3e5e0d29053ea525bd37c`，120 540 帧 |
| 运行方式 | `--sound 0 --playmov … --loadlua …`，`QT_QPA_PLATFORM=offscreen`，Lua `emu.speedmode("maximum")` |

**环境 shim（必须披露）**：原二进制在本机启动即崩：

```
*** buffer overflow detected ***: terminated
```

崩点在 `fceuWrapperInit` 的 `__realpath_chk`：`realpath()` 的 FORTIFY 目标缓冲区检查在当前 glibc/编译组合下误报。为取得可运行对照，写了一个**只覆盖该检查**的 preload：

```c
char *__realpath_chk(const char *p, char *resolved, size_t n) { (void)n; return realpath(p, resolved); }
```

- 源码/产物：`analysis/traces/probe198fixreal.c`（sha256 `472139be…`）、`/tmp/fixreal.so`（sha256 `6a5441a1…`）；
- **不改 FCEUX 二进制、不改 ROM、不改影片**；shim 只绕过启动期路径缓冲区检查，不触碰 CPU/PPU/APU/输入模拟路径；
- 这是环境限制的工程处置，不是对模拟器语义的修改；仍应在结论里保留“本机 FCEUX 非原样启动”的边界。

## §2 方法

- Lua 脚本 `analysis/traces/probe198fceux.lua`：逐帧写 `f,GameMode,MainRoutine,$2D,$2C,Joy1,Joy2,$7B,$80,$6872,$6883,body`。
- `body` 由 `memory.registerexec(0xC0D3, …)` 置位；`0xC0D3` 是 `GoMainRoutine` 之后的 body 起点（与 Mesen cputrace 的 `C0D3` 同址），**body=0 表示该帧没有执行主循环体**，与 #192 的 lag 判据同口径。
- 两个独立跑：7000 帧试跑 `/tmp/f197.out` 与全片 `/tmp/f198.tsv` 的 f0–6999 逐行 **0 差**；全片再跑 `--newppu 0`（`/tmp/f198old.tsv`）末帧相同。
- 日志写入 `analysis/traces/`（analysis 按 AGENTS 不入库）；全片 120 541 行。

## §3 首死帧与 lag 集

### 3.1 首死

| 模拟器 | 首次 `MainRoutine=4` | 依据 |
|---|---:|---|
| Mesen 2.1.1 | **f5266** | #197/#156，`analysis/tas-100` 与 replay |
| FCEUX 2.5.0 | **无（0…120540）** | 本卡全表，`MainRoutine` 列无 `04` |

FCEUX 在 f5266 的实际值：`GameMode=0 / MainRoutine=3 / $2D=20 / Joy1=0x81`，仍在正常游戏。

### 3.2 lag 集（`body=0 ∧ GameMode=0 ∧ MainRoutine=3`）

| 范围 | FCEUX 2.5.0 | Mesen 2.1.1 | 差 |
|---|---:|---:|---:|
| ≤5200 | **95** | 21（含启动4，gameplay 17） | +74 |
| 首个 gameplay lag | **485** | 484 | +1 帧 |
| 全片 | **3021** | 未采（Mesen 全片 trace 无 body 标志） | — |

FCEUX 前 20 个：`485,486,674,675,676,948,949,1137,1138,1309,1310,1572,1573,1574,1859,1903,1904,2136,2138,2165,2166,2346,2347,2348,…`。

两条口径都要说明：

- 首个 lag 差 1 帧，来自 FCEUX Lua 的第 0 帧在 RAM 初始化前（f0–f8 读到 `0xFF`），不是 ROM 行为差；
- 数量差 74 帧是真实差异：FCEUX 的 body 更频繁越过 VBlank，说明同一段的 CPU/PPU 相对时序已与 Mesen 不同。**“lag 集不同”成立。**

## §4 输入与 P2

- 对齐：`trace f ↔ inputlog 0-based 索引 f-2`（即 1-based 行 f-1），f≥20 的 120 319/120 521 行相等；202 个不等点几乎全落在 lag 窗附近。
- P2：11 次 `0x88`（A+UP）与 Mesen/inputlog **逐次同帧**：22451、45741、64585、68936、77269、78026、91034、91790、97497、100476、105809；**P2 0 错位**。
  - f0–f8 的 `P2=0xFF` 是 Lua 启动前伪值，不计。
- 结论：FCEUX 的输入通道（含 P2）工作正常，首死不可能是“P2 未送达”。

## §5 末帧：FCEUX 也没有到结局

末帧 f120540：

```
GameMode=0  MainRoutine=3  $2D=0xC3  Joy1=0x42  Joy2=0
IsCredits=0  EndingType=0  AtEnding=0
```

`$80` 在正常游戏段会取非零值（例如 f75892 起为 0x5F），说明它不是只在 credits 段使用的计数器，**不能单独用 `$80` 判定结局**；本卡用 `EndingType/AtEnding/IsCredits` 三变量判定。

`--newppu 0` 全片末帧同为 `GM0/Main3/$2D=195/Joy1=0x42`，排除“新旧 PPU 模式”解释。

## §6 判据与结论

卡面判据：

1. **FCEUX 首死 > f5266 或 lag 集不同 ⇒ 升 A「Mesen 语义差异」，并说明 Mesen 该改哪里。**
   本卡两条都成立（首死不存在、lag 95 vs 21）⇒ #197 的 C2 升 **A**。
2. 一致 ⇒ 回答「FCEUX 也到不了结局」并转向 power-on/复位。
   本卡不属“一致”，但必须补一条：**FCEUX 2.5.0 也到不了结局**。

因此最终表述要分成两层：

- **f5266 早死**：Mesen 语义/时序差异，A。Mesen 侧具体应改的是 lag 判定：`crates/legacy-core/src/frame/tick.rs:730` 的 V1 权重式（`BASE+Σ类型权重`）不能复现 FCEUX 的停拍集；应改用 #192/#195 的实测相位口径（`body > 29,780 − 5,100` 的测量式），并补 NMI/APU 固定成本。
- **FAIL-UNREACHED 整体**：不能只归 Mesen。FCEUX 2.5.0 同样未到结局 ⇒ 影片的录制版本（FCEUX 2.2.3、`emuVersion 9816`）是最后一个未闭合变量；下一步应以 FCEUX 2.2.3 重放取首死/末帧，才能把“影片数据/注入/模拟器语义”三选一闭合。

## §7 边界

- FCEUX 无 cputrace；`body` 用 `memory.registerexec(0xC0D3)` 判“本帧是否进入主循环体”，与 Mesen 的 exec 回调同源，**同样可能在 NMI 切进体内时漏记**；本卡只把它当 lag 集判据，不当精确 body 时长。
- FCEUX 2.5.0 ≠ 影片录制用的 2.2.3；FM2 的 `emuVersion 9816` 是 2.2.x 内核。2.5.0 的 CPU/PPU 时序是否逐周期兼容未验证。
- 本机 FCEUX 依赖 `LD_PRELOAD` shim 才能启动，已在 §1 披露；shim 不进入模拟路径，但“非原样启动”仍是环境边界。
- 首死“无”只对 120 540 帧成立；不排除 120 540 之后死亡。

## §8 复跑

```bash
# 1) 准备（不修改仓库，产物落 analysis/）
cp movies/lordtom-metroid-100p.fm2 /tmp/mov.fm2
cp "rom/Metroid (USA).nes" /tmp/m.nes
cc -shared -fPIC -O2 -o /tmp/fixreal.so analysis/traces/probe198fixreal.c -ldl

# 2) 全片
HOME=/tmp/fch XDG_RUNTIME_DIR=/tmp/fcr QT_QPA_PLATFORM=offscreen \
LD_PRELOAD=/tmp/fixreal.so fceux --sound 0 \
  --playmov /tmp/mov.fm2 --loadlua analysis/traces/probe198fceux.lua /tmp/m.nes

# 3) 判读
python3 - <<'PY'
rows=[l.split('\t') for l in open('analysis/traces/fceux198-full.tsv') if not l.startswith('f\t')]
print('first mr4', next((r[0] for r in rows if int(r[2],16)==4), None))
lag=[r[0] for r in rows if int(r[11])==0 and int(r[1],16)==0 and int(r[2],16)==3 and int(r[0])<=5200]
print('lag<=5200', len(lag), lag[:10])
print('last', rows[-1])
PY
```

复跑检查点：`analysis/traces/fceux198-full.tsv` 行数 120 542（含表头），sha256 `974727b3…`；末行 `120540  00  03  C3  00  42  0  0  0  0  0  1`。

## §9 证据分级

| 结论 | 级 | 理由 |
|---|---|---|
| FCEUX 首死不存在、lag 95 vs 21、末帧未结局 | A | 全表可复算，脚本/日志入 analysis |
| f5266 早死 = Mesen 语义差异 | A | C1+C2，且影片/输入已在 #197 排除 |
| FAIL-UNREACHED 仍需 FCEUX 2.2.3 | A（版本事实） | 影片头 `emuVersion 9816`；本机 2.5.0 |
| Mesen 应改 lag 判定为实测相位 | B | 基于 #192/#195 的本地证据，不是 FCEUX 逐周期对照 |
