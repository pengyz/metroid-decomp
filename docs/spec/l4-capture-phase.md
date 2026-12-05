# L4 参考相位口径：G2「参考晚 1 帧」的判据与重判流程

> 任务：#407（G2「参考晚 1 帧」的判据与重判流程）
> 结论日期：2026-12-05
> 范围：只写本文件；`tools/`、`crates/`、`shots_fceux/` 零改动。
> 一句话结论：**f1430 这一格被 A 级证据证实参考图晚 1 帧；f2390 不成立，卡面的「同法」前提与实测冲突。**
> 因此**不能**对全部参考图套「全局 −1」；只能按格登记 `reference_phase=-1`，或修采集器后重录新世代。

## 0. 结论与 QA 对账

| QA 条目 | 本文件位置 | 结论 |
|---|---|---|
| asm 锚：`SamusIntro 07:C9D7` 的 `lda FrameCount/lsr/bcc`，FC bit0=1 才画 | §1 | 成立；字节 `A5 2D 4A 90 BE`，行号见 §1（任务写的 `:2225-2231` 比实际窗口后偏 5 行） |
| 已核读数：Rust f1429 对参考 f1430=0px、Rust f1430 对 f1430=114px；f2390 同理 | §2 | f1430 成立；**f2390 为 248px，对 f2389/f2390/f2391 全为 248px，不成立** |
| 独立判据（不止 password 格） | §3 | FCEUX 录制侧 `$2D` 奇偶 + ROM 绘制门：f1430 `$2D=108`（偶）但参考图仍是奇帧的 Samus ⇒ 证明晚 1 帧；f2390 的 `$2D=44`（偶）无同样证据 |
| 重判流程二选一及后果 | §4 | 二选一改为「**按格 phase 标注**（推荐）或**修采集器重录新世代**」；全局 shift+1 被 §2 反证 |
| 边界 | §5 | 只写本文件；未跑全量重判，不声称 153 格会变化多少 |

## 1. asm 锚（A）

`refs/m1disasm/SRC/prg7_engine.asm` 的 `SamusIntro`（`07:C9D7`）：

```asm
    LCA00: ; 07:CA00
    ;Is game currently on an odd frame?-->
    ;If not, branch to exit.
    ;Only display Samus on odd frames [the blink effect].
    lda FrameCount
    lsr
    bcc PauseMode@RTS
```

行号逐行实读：
- `LCA00` 注释：`refs/m1disasm/SRC/prg7_engine.asm:2220`
- `lda FrameCount`：`:2224`
- `lsr`：`:2225`
- `bcc PauseMode@RTS`：`:2226`

ROM 字节（`reference/seed/metroid.asm`，`bank07:CA00`）：

```
bank07:CA00  A5 2D      LDA  $2D
bank07:CA02  4A         LSR  A
bank07:CA03  90 BE      BCC  locret_C9C3
```

语义：`FrameCount($2D)` 的 bit0=0（偶）⇒ `bcc` 直接返回，**不画 Samus**；bit0=1（奇）才继续走 `SetSamusAnim`/写 OAM。逐字节复核命令：

```bash
cd /home/peng/workspace/metroid-decomp
sed -n '101365,101372p' reference/seed/metroid.asm
sed -n '2220,2227p' refs/m1disasm/SRC/prg7_engine.asm
```

> 任务卡的 `prg7_engine.asm:2225-2231` 窗口比实际代码后偏 5 行；本文件以逐行实读为准，不照抄卡面行号。

## 2. G2 两条读数的复算（A）

### 2.1 方法

用 `cases/case-password-justin.txt` 的调度生成 Rust f1429/f1430/f1431、f2389/f2390/f2391 截图，再用与 L4 同一个比较器 `tools/l4_fceux_judge.py::judge()`（256×224 裁行、索引对称 remap、白名单同源），不是手算像素。

```bash
cd /home/peng/workspace/metroid-decomp
# 生成临时 sched：原 capture + 1429/1431/2389/2391
python3 - <<'PY'
import sys, pathlib
sys.path.insert(0, 'tools')
import scenario_run as s, l4_diff_run as L
plan = s.parse_scenario(pathlib.Path('cases/case-password-justin.txt'))
joy1, joy2 = s.expand_pads(plan)
caps = [(int(c['frame']), c['tag']) for c in plan['captures']]
caps += [(f, f'probe{f}') for f in (1429, 1431, 2389, 2391)]
caps.sort()
L.write_schedule(plan['name'], int(plan['frames']), joy1, caps,
                 pathlib.Path('/tmp/g407.sched'), plan.get('snapshot'),
                 plan.get('fixtures'), joy2)
PY
./target/debug/rust_screenshot --schedule /tmp/g407.sched --out /tmp/g407shots
```

比较：

```bash
python3 - <<'PY'
import sys; sys.path.insert(0, 'tools')
from pathlib import Path
import l4_fceux_judge as J
ref = Path('shots_fceux/gen1')
for base, suf in ((1430, 'spawn-t4s'), (2390, 'spawn-t20s')):
    r = ref / f'case-password-justin_f{base:05d}_{suf}.png'
    print('ref', base)
    for f in (base-1, base, base+1):
        tag = 'spawn-t4s' if f == 1430 else ('spawn-t20s' if f == 2390 else f'probe{f}')
        p = Path('/tmp/g407shots') / f'case-password-justin_f{f:05d}_{tag}.png'
        print(f, J.judge(p, r))
PY
```

### 2.2 f1430：成立

| 参考 | Rust 帧 | diff_pixels | 判读 |
|---|---:|---:|---|
| gen1 f1430 | f1429 | **0** | 逐像素相等 |
| gen1 f1430 | f1430 | **114** | 不同（rows 86–117） |
| gen1 f1430 | f1431 | **0** | 闪烁的另一个奇相位，像素也相等 |

解释：`SamusIntro` 的闪烁只隔帧翻转，f1429 与 f1431 都是奇相位，画面相同；因此**只靠像素相等无法区分 f1429 还是 f1431**。真正定位到「前一帧」靠 §3 的 `$2D` 奇偶。

### 2.3 f2390：不成立（卡面前提与实测冲突）

| 参考 | Rust 帧 | diff_pixels | 判读 |
|---|---:|---:|---|
| gen1/gen2 f2390 | f2389 | **248** | 不等 |
| gen1/gen2 f2390 | f2390 | **248** | 不等（rows 119–126） |
| gen1/gen2 f2390 | f2391 | **248** | 不等 |

- gen1 与 gen2 参考图同值 248px，说明这不是「旧世代重录」造成的。
- 差值集中在 rows 119–126，不是整屏相位；f2390 这张参考图**没有**表现出「晚一帧」的可复位关系。
- 结论：卡面「f2390 同法给数」不能写成 0px；只能如实写 **248px/248px/248px**，并把此格标为「另有内容差，不能作为相位证据」。

## 3. 独立判据：FCEUX 录制侧 `$2D` 奇偶 + ROM 绘制门（A）

`shots_fceux/gen1/case-password-justin.ram.txt` 直接记录了 `$2D`：

| 帧 | FCEUX `$2D` | 奇偶 | ROM 门 | 参考图实际 |
|---:|---:|---|---|---|
| f1429 | 107 | 奇 | 画 Samus | — |
| f1430 | 108 | 偶 | **不画** | 仍有 Samus，且与 Rust f1429 逐像素 0px |
| f2390 | 44 | 偶 | **不画** | 有 248px 残差，不能与 f2389 复位 |

**判据**：若参考 f1430 真的是「f1430 帧末」的图像，ROM 的 `lsr/bcc` 会因 `$2D=108` 为偶而跳过绘制，图上不应有 Samus。实际参考图有 Samus 且等于 Rust 的奇帧 f1429 ⇒ 参考帧缓冲来自 **f1429** 的绘制结果，采集晚一帧。这是与像素比较独立的 RAM+ROM 判据，且不依赖 password 文字格。

同式检查 f2390：`$2D=44` 为偶，本应不画；参考图虽然有 Samus，但与 Rust 的奇帧 f2389 也不相等，故**不能**用同一逻辑断言它晚一帧；它的 248px 残差另行归类。

复跑：

```bash
cd /home/peng/workspace/metroid-decomp
grep -E '^(1429|1430|2390|2391) 002D ' shots_fceux/gen1/case-password-justin.ram.txt
```

## 4. 重判流程（二选一）与后果

### 4.1 方案 A（推荐，最小）：按格标注 `reference_phase=-1`

- 在参考图 provenance/矩阵 cell 上加字段：`"reference_phase": -1`（只对 f1430 这类有 §3 证据的格）。
- 判据：`judge(rust[f + reference_phase], ref[f])`；未标注的格仍 `0`。
- 优点：不改图、不重录、不动 `tools/`；可立刻重判，且不会误伤 f2390。
- 代价：每个 phase 格必须独立取证（`$2D` 奇偶+ROM 门），不能批量套 -1；矩阵必须标相位，旧结果不能与新结果混在一张表。
- 旧图标世代：仍标 `gen1`，新增 `reference_phase` 字段即改变语义，必须生成新的矩阵文件名（如 `matrix.phase-ref-minus1.json`），旧 `matrix.json` 保留只读。

### 4.2 方案 B（长期彻底）：修 FCEUX 采集器并重录新世代

- 修 `gui.savescreenshotas` 的调用点，让截图取**当前帧**而不是上一帧完成的缓冲；重录全部参考图为 `gen3`。
- 优点：参考图自身正确，未来所有比较器不需要相位例外。
- 代价：必须全量重录并重判 172 格；旧 `gen1/gen2` 全部归档只读，不能覆盖；重录后 L4 的 match/diff 计数会变，ratchet 需要新基线。
- 不允许「只重录 password 两格」：参考图世代必须一整套，否则同矩阵混代不可比。

### 4.3 明确不做：全局 shift+1

- 理由：§2.3 的 f2390 在 shift 前后都是 248px；全局 -1 会把它以及其他非相位格错误改判。
- 若有人要改比较器成全局 -1，必须先用 §3 的 `$2D` 奇偶把每一格过一遍；全量过不了的，不得改。

## 5. 边界

- 本文件只给 G2 相位口径和重判流程；**没有**实际改 `l4_fceux_judge`、没有重跑全量 172 格，因此不声称「153 diff 会变成多少」。
- f1430 的 0px/114px、f2390 的 248px 都是当前 HEAD 与 `shots_fceux/gen1` 的实测；若之后重录/换世代，数字会变，必须重取。
- `f1431=0px` 是闪烁同相位，不是「晚两帧」；相位只能由 `$2D` 奇偶定，不由像素 e 相等定。
- 未改任何 `tools/`、`crates/`、`shots_fceux/` 文件。

## 6. 复跑清单

```bash
cd /home/peng/workspace/metroid-decomp
# 1) ROM 锚
sed -n '2220,2227p' refs/m1disasm/SRC/prg7_engine.asm
sed -n '101365,101372p' reference/seed/metroid.asm
# 2) FC 奇偶
grep -E '^(1429|1430|2390|2391) 002D ' shots_fceux/gen1/case-password-justin.ram.txt
# 3) 生成 Rust f±1（sched 片段见 §2.1）
# 4) judge
python3 - <<'PY'
import sys; sys.path.insert(0, 'tools')
from pathlib import Path
import l4_fceux_judge as J
ref = Path('shots_fceux/gen1/case-password-justin_f01430_spawn-t4s.png')
for f in (1429, 1430, 1431):
    tag = 'spawn-t4s' if f == 1430 else f'probe{f}'
    print(f, J.judge(Path(f'/tmp/g407shots/case-password-justin_f{f:05d}_{tag}.png'), ref))
PY
```
