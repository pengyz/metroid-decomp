# TAS top2 实现交付：Door slot 8-11 前置门未过，按规格零行为收口

Status: delivered（crates 零改动）
输入：`docs/spec/tas-top2-fix.md`（#553）、`docs/spec/tas-triage.md`（#543）、`docs/findings/diverge-clusters.md`（#535）
本卡：#561 `TAS top2 修复实现：Door slot 8-11 相位（按 #553 规格）`

## 0. 口径

- 差异单元：#543 表的第 2 条 = **Door slot 8-11**（`$0480/$0490/$04A0/$04B0`，每槽 16 B）。
- 数据源：`/tmp/r513off_full`（FCEUX 2.2.3 整片 120540 帧 `emu-traces/run1/rams.bin`，Rust 同 run `rust.state.jsonl`；`$0400` 在 `iram` offset 0x300，`$74` 在 `zp` offset 0x74）。
- 复算命令见 §6；`gates/cli.py check` 目标 PASS25/0/3/1。

## 1. 修前读数（先红，实跑）

| 帧 | emu `$04A5` | Rust `$04A5` | emu `$74` | Rust `$74` |
|---:|---:|---:|---:|---:|
| 1 | `0xFF` | `0x00` | `0xFF` | `0x00` |
| 100 | `0x00` | `0x00` | `0x00` | `0x00` |
| 33690 | `0x00` | `0x00` | `0x11` | `0x00` |
| 33691 | `0x02` | `0x00` | `0x11` | `0x00` |
| 35534 | `0x00` | `0x00` | `0x11` | `0x00` |
| 35535 | `0x02` | `0x00` | `0x11` | `0x00` |
| 120540 | `0x02` | `0x00` | `0x13` | `0x00` |

- 有意义的常驻差异从 **f35535** 起：`$04A5` emu=`0x02`（bit1 免检可见闩）、Rust=`0x00`；emu `$74` 已是 `0x11`–`0x13`（Norfair/Kraid/Tourian），**Rust `$74` 整片恒 0**。
- f1 的 `FF/00` 是上电 RAM 初值约定差（四个门槽 `+4..+7`/`+12..+15`），只覆盖 f1–6、f33691–35534 等短段，解释不了 88088 帧主段。

## 2. 前置门 G1–G3（规格 §3.1）

| 门 | 判据 | 实测 | 结果 |
|---|---|---|---|
| G1 | 同 run 内 Rust 运行径写出 `$74=0x11/0x12/0x13`（emu 首变 ±2 帧） | Rust `$74` 整片 0（f33690/35535/120540 全 0） | **不过** |
| G2 | 过了 G1 后 f35535 `$5A`/`$FD` 两侧同 | 未到（G1 不过） | N/A |
| G3 | 过了 G1 后某门槽 status 非 0 | 未到（G1 不过） | N/A |

G1 不过 ⇒ 规格 §3 结论成立：**Door 槽差异不能归因门逻辑，问题在 `$74` 区域状态没维护导致门记录没被消费**。

## 3. 为什么本卡不写门逻辑补丁

规格 §3.2 写明「当前唯一合法变更：无行为改动，登记前置门」，并禁止：按帧号把 `$04A5` 写成 2、按房号/区域硬编码槽位、在 `load_door` 无条件补 `data05|=2`。
本卡遵守：

- `crates/` **零改动**（`git status` 无 crates 变更）；
- 不引入帧号/房号特判；
- 不重写 `_profile_absorb`/`tas_replay_diff.py` 的共享判定函数。

## 4. 段级读数（top2 机制本身）

- Door slot 差异窗：`$04A5` 从 f33691 起间歇出现、**f35535–120540 常驻 0x02**（emu）vs 0x00（Rust）；其余三槽 `$0484..$04B5` 的 `FF/00` 差集中在 f1–6 与几个短段。
- 与帧轴交叉：本批无代码改动 ⇒ T3 默认口径与 HEAD 相同；2400 帧复跑（`--start 28 --emu fceux`）读数为 首分歧 **f484 `$0405` 10B**（emu0x40/rust0x00）、diverge 1917/2400（比较 2362）——与 #532 基线一致，**未前移**。

## 5. 回归

| 项 | 结果 |
|---|---|
| `gates/cli.py check` | PASS25 / FAIL0 / SKIP3 / TOL1 |
| `gates/cli.py l4` | 172 格 21/151/0（未退化） |
| 2400 帧 T3 | 首分歧 f484 `$0405` 10B（与 HEAD 相同） |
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
    ir=bytes.fromhex(d['w']['iram']); zp=bytes.fromhex(d['w']['zp'])
    if f in (1,100,33690,33691,35534,35535,120540):
        e=emu[(f-1)*2048:f*2048]
        print(f,'emu04a5=%02x rust04a5=%02x emu74=%02x rust74=%02x'%(e[0x4a5],ir[0x3a5],e[0x74],zp[0x74]))
PY
python3 tools/tas_replay_diff.py replay --inputlog movies/lordtom-metroid-100p.inputlog \
  --frames 2400 --start 28 --emu fceux --out /tmp/r561 --allow-rust-missing
```

## 7. 下一步（建议 PMO 开前置卡，不在本卡写面）

1. `$74` 区域状态落地：Rust 运行径在 SwitchBank/Elevator/密码之外补齐 `InArea` 更新（ROM 07:CA23 等），判据 = G1（首变 ±2 帧）。
2. G1 绿后按 §2 用 FCEUX `registerwrite` 在 f33690–f33720 打 `$04A0` 写点，证 `$04A5` 由哪条 ROM 指令写，再决定 `load_door` 的最小变更。
3. 不按 f35535 帧号、不按房号硬编码任何补丁。
