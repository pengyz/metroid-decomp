# TAS top3 实现交付：对象槽 1（`$0410-$041F`）不可独立修，零行为收口

Status: delivered（crates 零改动）
输入：`docs/spec/tas-top3-fix.md`（#555）、`docs/spec/tas-triage.md`（#543）
本卡：#563 `TAS top3 修复实现（按 #555 规格，先红后绿）`

## 0. 口径

- 差异单元：#543 表第 3 条。按 #555 的更正：`$0410-$041F` 是**普通对象槽 1（Ens.1）**，不是 Samus 物理页（Samus 页=`$0300-$0316`）。
- 数据源：`/tmp/r513off_full`（FCEUX 2.2.3 整片 120540 帧 + Rust 同 run；`$0400` 在 `iram` offset 0x300，`$0300` 在 offset 0x200）。
- 复现命令见 §6；`gates/cli.py check` 目标 PASS25/0/3/1。

## 1. 修前读数（先红，实跑）

`$0410-$041F` 整槽 16B（hex）：

| 帧 | emu | Rust | 说明 |
|---:|---|---|---|
| 1 | `00000000ffffffff00000000ffffffff` | `00000000000000000000000000000000` | **上电初值差**（与门槽同类的 FF/00 约定） |
| 468 | `0000000000400000…` | 同 emu | `$0415=0x40` 两侧相同 |
| 1308 | `…40…`（`$0415=0x40`） | 全 0 | **首个行为差**：Rust 该帧丢了 0x40 |
| 1309 | `c88c0000004000000001000200010000` | `c88c0000004000000001000200010000` | 两侧相同（Rust 比 emu 晚一帧写入） |
| 1400 | `$0415=0x40` | `$0415=0x00` | Rust 清掉了 |
| 1500 | `$0415=0x1e` | `0x00` | 对象状态不同步 |
| 1600 | `$0415=0x5e` | `0x00` | 同上 |
| 1757 | `98a30000005c00000000020200010000` | `c88c0000004000000001000200010000`（=emu f1309 的字节） | **Rust 对象落后 448 帧** |

单字段轨迹（`$0415`，emu/Rust）：f1000 `00/00`、f1301 `40/40`、f1307 `40/40`、**f1308 `40/00`**、f1309 `40/40`、f1400 `40/00`、f1500 `1e/00`、f1600 `5e/00`、f1757 `5c/40`。

**对 #555 §1 的两处更正（A 级，本卡实测）**：

- #555 说 f1308 两侧都只含 `$0415=0x40` —— 实际 Rust f1308 整槽全 0（首个行为差在 f1308，不是 f1309）。
- #555 说 f1757 两侧字节相同 —— 实际 emu=`98a3…5c…`、Rust=`c88c…40…`（等于 emu f1309），两侧对象不同、Rust 落后约 448 帧。

## 2. 前置门（#555 §4）

| 门 | 内容 | 实测 | 结果 |
|---|---|---|---|
| G1 | 房间对象→槽 1 分配/初始状态对齐 | f1308 起 `$0415` 相位错、f1757 对象落后 448 帧 | **不过** |
| G2 | #552 top1（f467 门/区/`$74`） | #559 已证 G1 不过（Rust `$74` 恒 0） | **不过** |
| G3 | Samus 页门 | `$030D/$030E` 与槽 1 不同源（f1309 emu 193/144 vs 槽1 200/140） | N/A |

G1 不过 ⇒ 槽 1 差异起点是「房间对象→槽位分配/对象身份」，不是槽 1 物理公式。

## 3. 为什么本卡不写代码

#555 §5 写明当前唯一合法最小变更：

```text
fix_slot1_if_independently_judgeable(mem):
    return   # G1/G2 未过：禁写 $0410-$041F，禁按帧号/房号补槽
```

本卡遵守：`crates/` 零改动；不按 f1308/f1757 特判；不按房号写槽；不用 Samus 页反推槽 1；不重写共享判定函数。

## 4. 段级读数（top3 机制本身）

- 槽 1 差异：f1 初值差（短段）+ f1308 起 `$0415` 相位错 + f1400 后对象身份错位（Rust 落后 448 帧）。
- 与帧轴交叉：本卡无代码改动 ⇒ T3 默认口径与 HEAD 相同。2400 帧复跑（`--start 28 --emu fceux`，/tmp/r561）首分歧 **f484 `$0405` 10B**（emu0x40/rust0x00）、diverge 1917/2400（比较 2362）——未前移。

## 5. 回归

| 项 | 结果 |
|---|---|
| `gates/cli.py check` | PASS25 / FAIL0 / SKIP3 / TOL1 |
| `gates/cli.py l4` | 172 格 21/151/0（未退化） |
| morphball 锚 | 未改产品代码，不涉及 |
| 2400 帧 T3 | f484 `$0405` 10B（与 HEAD 相同） |
| crates 改动 | 0 |

## 6. 复现

```bash
cd /home/peng/workspace/metroid-decomp
python3 - <<'PY'
import json
run='/tmp/r513off_full'
emu=open(run+'/emu-traces/run1/rams.bin','rb').read()
for line in open(run+'/rust.state.jsonl'):
    d=json.loads(line); f=d['f']
    if f not in (1,468,1308,1309,1400,1500,1600,1757): continue
    ir=bytes.fromhex(d['w']['iram']); e=emu[(f-1)*2048:f*2048]
    print(f,'slot1 emu',e[0x410:0x420].hex(),'rust',ir[0x310:0x320].hex())
PY
python3 tools/tas_replay_diff.py replay --inputlog movies/lordtom-metroid-100p.inputlog \
  --frames 2400 --start 28 --emu fceux --out /tmp/r563 --allow-rust-missing
```

## 7. 下一步（建议另卡）

1. 先过 #552/#559 的 `$74` 区域状态门（G2）。
2. 对齐「房间对象→槽 1 分配」：`LoadEnemy 07:EB06 → GetEnemyData 07:EB0C → IsSlotTaken 07:EB7A → GetEnemyType 07:EB28` 与 `room_draw.rs:1072 load_enemy` 的对象身份/初始字节；判据 = 槽 1 首差帧 > f1308 或 none，且 f1757 字节差消失。
3. 槽 1 对齐后再谈槽内物理/动画公式；不得用 `$030D/$030E` 反推槽 1。
