# ScrollY 差 1–2px 定性（#483）

> **结论先行：卡面前提不成立。** `$FC` 是 `ScrollY`，`$FD` 是 `ScrollX`；f400–f1000
> 两侧 `ScrollY` **逐帧都为 0**，没有 1–2px 差。卡面引用的 f500 232/230、f517 206/205、
> f583 127/126、f900 252/250 是 **`ScrollX`** 的读数（#481 §4 把它们误标成了 ScrollY）。
> 因此 `$0440/$0450` 的 y 差**不是相机 ScrollY 耦合项**；`#481 §4` 用 `$0441 − $FD`
> 算“屏幕 y”在算术上无效（减的是 ScrollX）。本卡只写本文件，`tools/`、`crates/` 零改动。

## §0 口径与证据（A 级：同一 dump 逐帧）

| 项 | 值 |
|---|---|
| 变量表 | `refs/m1disasm/SRC/constants_ram.asm:817` `ScrollY db ;$FC`；`:818` `ScrollX db ;$FD` |
| Rust 映射 | `crates/legacy-core/src/ram_map.rs:66` `SCROLL_X=0x00FD`、`:69` `SCROLL_Y=0x00FC` |
| emu 侧 | `/tmp/p477/emu-traces/run1/rams.bin`（2400×2048，本 run 同源） |
| Rust 侧 | `/tmp/p477/rust.state.jsonl` 的 `w.zp[0xFC]`（每行 2 hex 字节） |
| 窗口 | f400–f1000，两侧都有状态行的 **594** 帧（Rust 缺 7 帧） |
| **ScrollY 差分布** | **差 0：594/594；差 1：0；差 2：0；其它：0** |
| **ScrollY 最早差帧** | **无**（两侧 f400–f1000 都为 0） |

复算命令（零依赖，只读）：

```bash
python3 - <<'PY'
import json
ram=open('/tmp/p477/emu-traces/run1/rams.bin','rb').read()
r={}
for l in open('/tmp/p477/rust.state.jsonl'):
    d=json.loads(l); r[d['f']]=d['w']['zp']
from collections import Counter
vals=[]
for f in range(400,1001):
    if f not in r: continue
    e=ram[(f-1)*2048+0xFC]; x=int(r[f][0xFC*2:0xFC*2+2],16)
    vals.append((f,e,x,e-x))
print('n=',len(vals),'dist=',Counter(d for _,_,_,d in vals))
print('first_diff=',next(((f,e,x,d) for f,e,x,d in vals if d!=0),None))
PY
# 预期：n=594 dist={0:594} first_diff=None
```

## §1 那 1–2px 到底是什么：ScrollX（`$FD`）

同一批帧，把偏移换成 `$FD`：

| `ScrollX` 差 | 帧数（f400–f1000） |
|---|---|
| 0 | 125 |
| 1 | 93 |
| 2 | 358 |
| 其它（f945/f946 回绕、f948+ 换房） | 18 |
| 最早差 | **f484**（emu 255 / Rust 254） |

因此卡面 f500/f517/f583/f900 的四个数不是 ScrollY，而是 ScrollX：
`(232,230) (206,205) (127,126) (252,250)`。

`ScrollX` 写链：`ScrollLeft 07:E6A7` 的 `dec ScrollX`（`:7971`）与
`ScrollRight 07:E6D2` 的 `inc ScrollX`（`:8001`），由 `ScrollFrame` 类入口每帧调用。
`ScrollY` 写链是另一条：`ScrollVertically_Merge 07:E53F` 的 `stx ScrollY`（`prg7_engine.asm:7691`），
只在纵向滚动/换房时进入；本窗口从不进入。

## §2 判相位还是逻辑

### §2.1 `ScrollY`：无差，不存在要判的相位/逻辑

f400–f1000 是横向房间段（`ScrollY` 恒 0，`ScrollX` 从 0 滚到 255 再回绕）。
`ScrollY` 没有变化，故：

- 不是“同一规则晚/早一帧”（无变化可晚）；
- 不是“速度/边界/相机状态不同”（两侧都为 0）。
- 结论只能是：**无差**。卡面要求的“差 0/1/2 帧数”在此为 `594/0/0`。

### §2.2 `ScrollX`：单帧采样滞后候选，不是本卡结论

`ScrollX` 的 1–2px 形态更像“Rust 采到上一帧值”：f484 起 Rust 序列整体落后 emu 一个滚动事件，
在 `emu` 单帧掉 2px 的帧上就表现为差 2。但本卡不把它升级为结论——`ScrollX` 在 f530 后
出现 Rust 一次 −2 而 emu 连续 −1 的段，必须先排除“滚动步长不同”，再给类别。这里只登记为
**下一张 `ScrollX` 相位卡的候选**，不写进 `ScrollY` 结论。

## §3 与 `$0440/$0450` 终态位置差、L4 R2 137 格的关系

因为 `ScrollY ≡ 0`：

- 屏幕 y = 对象 y（不减任何相机量）；`$0440` 65/63、`$0450` 97/98 的 2/1px 差是
  **对象自身 y 的真差候选**，不是“相机 ScrollY 耦合”。
- `#481 §4` 的“扣掉 ScrollY 后 −141 vs −142、−30 vs −28”应作废：它扣的是 `$FD` ScrollX，
  与 y 无因果关系。
- L4 R2 137 格中：
  - 横向背景/角色 x 的 1–2px 可来自 `ScrollX`（相位候选，本卡未定）；
  - 纵向 y 的差不能归给 ScrollY；若 `$0440/$0450` 同帧可见，则属于对象位置真差候选。
  - 因此“ScrollY 是 L4 R2 137 格的主因之一”不成立；主因需按 x 相位 / y 对象差分开记账。

## §4 可证伪预测

- **P1**：f400–f1000 任意帧 `$FC != 0` 或两侧 `$FC` 不等 ⇒ 本卡“ScrollY 全 0”被否证。
- **P2**：把 `$FD` 误当 ScrollY 的读数若仍出现，说明变量地址映射回退 ⇒ 用 `constants_ram.asm:817-818`
  与 `ram_map.rs:66/69` 复核。
- **P3**：若后续纵向房间（如 Kraid 竖井）里 `$FC` 差 1–2，才需要新卡判相位；本卡的“无差”
  只覆盖 f400–f1000 横向段，不外推到纵向房。

## §5 边界

- 只写 `docs/findings/tas-scrolly-phase.md`；`tools/`、`crates/` 零改动。
- 使用现有 `/tmp/p477` 2400 帧产物与同 run `rams.bin`；未重采、未改代码。
- `ScrollX` 相位只登记为候选，不给类别名/判据，避免把未定项写成结论。
- `#481` 已验收，本卡不改其文件；其 §4 的 ScrollY 命名错误以本文件为准，建议由 PMO 决定是否开更正卡。
