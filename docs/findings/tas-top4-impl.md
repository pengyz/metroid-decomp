# TAS top4 实现交付：`Ens.data05` 不可按位独立修，零行为收口

Status: delivered（crates 零改动）
输入：`docs/spec/tas-top4-fix.md`（#556）、`docs/spec/tas-triage.md`（#543）
本卡：#565 `TAS top4 修复实现（按 #556 规格，先红后绿）`

## 0. 口径

- 差异单元：#543 表第 4 条 = enemy `data05`（`$0405+16i`，12 槽）。
- 数据源：`/tmp/r513off_full`（FCEUX 2.2.3 整片 120540 帧 + Rust 同 run；`$0400` 在 `iram` offset 0x300）。
- 判据：`xor = emu[addr] ^ rust[addr-0x100]`；`xor & 0xBF == 0` 记为「仅 bit6」。
- 复现见 §6；check 目标 PASS25/0/3/1。

## 1. 修前读数（先红，实跑）

全片 data05 差异分类：

| 类 | 差异单元 | 占比 | 非 bit6 帧数 |
|---|---:|---:|---:|
| 仅 bit6（`xor&0xBF==0`） | 34,619 | 3.85% | — |
| 含非 bit6 位 | **864,962** | **96.15%** | 119,309 |
| 合计 | 899,581 | 100% | — |

- 全片首个非 bit6 单元是 **f1 `$0405`**（emu `0xFF` vs Rust `0x00`，上电初值差）；**排除 f1–6 初值段后首个 = f467 `$0445`（emu `0x00` / Rust `0x42`）**，与 #556 §2 一致。
- f467 同帧逐槽（emu/Rust）：`$0405` `00/40`、`$0425` `00/40`、`$0445` `00/42`、`$0455` `00/1A`；f468 的 `$0415/$0435` 两侧均 `0x40`（佐证不是每槽常差）。
- `0x42=bit1+bit6`（绘径可见旗+相位）、`0x1A=bit1+bit3+bit4+bit6`（可见旗+阈值+相位）。

## 2. 前置门（#556 §4）

| 门 | 内容 | 实测 | 结果 |
|---|---|---|---|
| G1 | #552 f467/`$74` 上游 | #559 已证 Rust `$74` 整片恒 0、f467 门/区失步 | **不过** |
| G2 | bit6 相位与 FC/采样点分离 | #475/#532：bit6 差仍随 FC 相位成组出现 | **不过** |
| G3 | 非 bit6 首差 `$0445=0x42` 的写者定位 | 目前只到「绘径可见旗 bit1 残留」候选，未定位具体 ROM 写点 | **未定** |

G1/G2 不过 ⇒ data05 差异不能归因敌人逻辑；G3 未定 ⇒ 不能按位补写者。

## 3. 为什么本卡不写代码

#556 §4 明确：G1/G2/G3 全过之前唯一合法最小变更 = `return`；禁止按帧号/槽号补 `data05`、禁止把 bit6 当世界状态、禁止用 `$030D` 反推。补丁会同时打坏 facing/visible/阈值位（§4 禁项）。

本卡遵守：`crates/` 零改动；无帧号/槽号特判；不改共享判定函数。

## 4. 段级读数（data05 机制本身，修前=修后）

| 窗口 | compared（槽·帧） | 仅 bit6 | 含非 bit6 | 首差 |
|---|---:|---:|---:|---|
| 整片（120540 帧 ×12 槽） | 1,446,480 | 34,619 | 864,962 | f1 `$0405`（初值）；排除初值段后 f467 `$0445` |
| 修后 | 同左（零改动） | 同左 | 同左 | 同左 |

- 与帧轴交叉：本卡无代码改动 ⇒ T3 默认口径与 HEAD 相同；2400 帧复跑（`--start 28 --emu fceux`，/tmp/r561）首分歧 **f484 `$0405` 10B**、diverge 1917/2400（比较 2362），未前移。

## 5. 回归

| 项 | 结果 |
|---|---|
| `gates/cli.py check` | PASS25 / FAIL0 / SKIP3 / TOL1 |
| `gates/cli.py l4` | 172 格 21/151/0（同树产物，未变） |
| morphball 锚 | 无产品代码改动，不涉及 |
| T3 2400 帧 | 首分歧 f484 `$0405` 10B（与 HEAD 相同） |
| crates 改动 | 0 |

## 6. 复现

```bash
cd /home/peng/workspace/metroid-decomp
python3 - <<'PY'
import json
run='/tmp/r513off_full'
emu=open(run+'/emu-traces/run1/rams.bin','rb').read()
tot=pb=nb=0; frames=set(); first=None
for line in open(run+'/rust.state.jsonl'):
    d=json.loads(line); f=d['f']
    ir=bytes.fromhex(d['w']['iram']); e=emu[(f-1)*2048:f*2048]
    for i in range(12):
        a=0x405+16*i; x=e[a]^ir[a-0x100]
        if x==0: continue
        tot+=1
        if x&0xBF==0: pb+=1
        else: nb+=1; frames.add(f)
print('tot',tot,'pure_bit6',pb,'non_bit6',nb,'non_bit6_frames',len(frames))
PY
python3 tools/tas_replay_diff.py replay --inputlog movies/lordtom-metroid-100p.inputlog \
  --frames 2400 --start 28 --emu fceux --out /tmp/r565 --allow-rust-missing
```

## 7. 下一步（建议另卡）

1. 先过 G1（`$74` 区域状态，见 #559/#561 的同一前置）与 G2（bit6 相位与采样分离）。
2. G3：用 FCEUX `registerwrite` 在 f467 打 `$0445/$0455` 写点，定位 bit1 绘径写者；确认「空槽是否保留可见旗」。
3. 通过后按 §4 位→写者逐位修，禁止直接 `set_data05` 或按槽号补值。
