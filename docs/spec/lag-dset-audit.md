# D 集（lag 帧集合）口径审计：trace 能否机械判定与生成规则

状态：2026-11-29；作者：拆骨
写面：本文件 + `tools/lag_oracle_table.py`。`crates/` 零改动。

## 0. 结论

1. **能机械判定。** 在现存 Mesen cputrace 上，规则「**按 `hf` 分组：本帧 `pc=C0D3`
   执行 0 次、`pc=C0C9` 执行 >0 次；tick 帧 = `hf + 1`**」逐帧复现
   `docs/spec/lag-decision-rule.md` 的 21 帧 D 集，21/21 完全相等，无缺无多。
   产物（规则+帧表）JSON 的规范 sha256 为
   `d0ae54664c480eced4a3fb9555ffa4bcee99b03e2e7929a228c7e974d7d635aa`。
2. **卡面的「59 帧」来自 `f` 坐标与少了一个条件。** 现 trace 按 `f`（Mesen frameCount）
   统计，`C0D3==0` 共 **59** 帧；其中 **38 帧 `C0C9` 也为 0**（游戏未启动 / boot 前段 /
   trace 未覆盖），只有 **21 帧 `C0C9>0`**。加回 `C0C9>0` 就剩 21 个事件；再换成
   `hf` 坐标后，这 21 个事件正好一一映射到 D 集。
3. **「C0D3 与 C0C9 帧集合相同」不成立。** 按 `hf` 统计，缺 `C0D3` 的 21 帧与缺
   `C0C9` 的 21 帧**交集为 0**：lag 帧是「没有体起点、但有体终点」，停拍前一帧则是
   「有体起点、但体被 NMI 截断、没有体终点」。两集合数量相同、内容互补，不能拿
   「集合相同」解释为判据不可分。
4. **卡面的「18 缺 / 20 多」可精确复现，但「多 20」是打印截断。**
   `git show 5aa799c2:tools/lag_oracle_table.py`（#201 入库版，只查 `C0D3`）在
   `case-phase195` 上输出 **59 帧**；与 D 集比：缺 **18** 帧、多 **56** 帧。
   脚本 `extra[:20]` 只打印前 20 个，于是输出「多 20」——不是总数。
   缺的 18 帧是 `28,484,675,949,1138,1311,1575,1861,1905,1929,2139,2167,2349,
   4521,4834,4841,5056,5065`；多出来的 56 帧主要是 boot 段（1–42）和每个 lag 帧的
   `f−15` 邻帧（497/498、687/688/689…）。
5. **给 #201 的最小修**：生成器改用 `hf` 分组 + `tick=hf+1`，并保留
   `C0D9>0` 条件；删掉 `f` 帧号与 `align_offset`。改后无需 boot 截断，21 帧全表
   与 D 集逐帧相等。


### 0.6 【2026-11-29 #205】boot/gameplay 拆分与「应用坐标」：两个独立缺陷

为修 #204 的 f467 前移，本卡把 D 集拆成 boot/gameplay，并用临时 worktree 编译
`rust_screenshot` 做判别实验（2400 帧，`--lag-oracle`，同一影片/ROM）：

| 实验 | 表内容 | 应用坐标 | 首分歧 | 判决 |
|---|---|---|---|---|
| A | 全 21 帧 | `tick=hf+1`（D 坐标） | f467 `$0405` 5B | 复现 #204 |
| B | gameplay 18 帧（去 3/7/14） | D 坐标 | f467 `$0405` 5B | 只拆 boot **无效** |
| C | gameplay 17 帧（再去 f28，仅诊断） | D 坐标 | f485 `$0405` 10B | f28 也在 boot 相位机里，但不够 |
| D | **gameplay 18 帧** | **apply = D−1** | **f1904 `$0431` 4B** | 满足卡面「f1861 或更晚」 |
| E | 全 21 帧 | apply = D−1 | f467 `$0405` 5B | boot 3/7/14 仍双计 |

**可证伪链**：若「只拆 boot」足够，B 的首分歧应回到 f1861 或更晚；实测 B 仍
f467，预测不成立（否证）。补 apply 坐标后 D 首分歧 f1904，晚于 f1861，满足
「或后移」分支；E（boot 未拆 + apply）仍 f467，说明两步都不能省。

⇒ 两个独立缺陷，缺一不可：

1. **boot 双计**：3/7/14 三帧上 Rust 的 boot 相位机已经在等 NMI，再让 oracle 跳过
   `main_loop_iter` 就多停一次。gameplay 表必须排除它们。boot 边界按真实 trace
   定在 `tick < 21`（`case-lag-parity.frames.jsonl`：f20 GM=1/MR=0，**f21 首次
   GM=0**；f27/f28 MR=2，f29 MR=8）。边界取 21 或 28 对分类等价——三个 boot lag
   都 <21；f28 在实验 C 里只作诊断变量，不是 boot 判据。

**正证表（f3/f7/f14 与 f466–f468）**

| tick | emu GM/MR | emu `$1A/$1B/$07A0` | Rust GM/MR | Rust 行 | 全表命中 | 说明 |
|---|---|---|---|---|---|---|
| 3 | 1/0 | 0/0/0 | 1/0 | 有 | 是 | GM=1 未进游戏；Rust boot 相位，主循环本就不跑 |
| 7 | 1/0 | 0/0/0 | 1/0 | **无**（span/等待） | 是 | 无 state 行即未执行主循环体 |
| 14 | 1/0 | 0/0/0 | 1/0 | 有 | 是 | 同上，GM 仍未进游戏 |
| 466 | 0/3 | 0/0/0 | 0/8 | 有 | 否 | 本就不是表帧；Rust 在载房窗，world 页两侧暂同 |
| 467 | 0/3 | 0/0/0 | 0/8 | 有 | 否 | 本就不是表帧；emu world 正常跑，Rust 已带 3 帧相位差 ⇒ 首次可见 |
| 468 | 0/3 | 0/0/0 | 0/8 | 有 | 否 | 本就不是表帧；差已发生 |

emu 侧取自 `case-lagnmi-probe.frames.jsonl`（`$1A/$1B/$07A0`）与
`case-lag-parity.frames.jsonl`（GM/MR）；Rust 侧取自同一 2400 帧跑
`/tmp/r205full/rust.state.jsonl`（zp 偏移 `$1A/$1B/$1C/$1D/$1E/$2D`）。
f7 在 Rust 腿没有 state 行（`rust_missing` 含 7），而 trace 侧该帧无 C0D3
（表中命中）⇒ 「已有等待 + 表再跳」正是双计的形状。

**f467 不是表帧**：全 21 帧表只有 `[3,7,14,28,484,675,…]`，不含 466/467/468。
真实机制是：表在 **3/7/14** 命中，而 Rust 在这三帧已处于 boot 等待（f7 连 state
行都没有）⇒ 多跳三次、相位差累积，到 f467 才第一次在 `$0405` 页上可见。
因此不是「f467 被表要求丢 world」，而是「f467 暴露了前三次双计的累计相位差」。
2. **应用坐标晚 1**：D 集坐标是 `tick=hf+1`，但 oracle 查表时 `frame_index` 已在
   `tick_frame_with` 开头自增，比较面读到的 Rust 状态是「本 tick 结束后」的行。
   实测 D 坐标表在 f484 不命中、f485 才停，导致与 emu 的 f484 lag 错位。把**查表
   坐标**改成 `D−1`（`apply_tick`）后，D 组才与比较面对齐。
   注意：D 集本身的口径不变（仍然 `hf+1`）；变的是「查表应用」的坐标。生成器用
   `--emit d|apply` 区分两者，JSON 同时保留 `lag_frames_d` / `lag_apply_frames`。

**给 #204 的最小修**：生成器按 `--only gameplay --emit apply` 产出
`lag_frames`（应用坐标，sidecar 与编译表逐字节一致）；或由 #204 在
`engine.rs:141` 的 `is_lag_in(t, self.frame_index)` 改为查 `frame_index + 1` 的
D 坐标。两者只能选一，禁止双端各减一次。默认 `--only all --emit d` 保持旧行为，
不改 #204 既有单测。

## 1. 数据与复现

| 项 | 值 |
|---|---|
| trace | `analysis/traces/case-phase195.cputrace.log`，282 944 行 |
| trace sha256 | `88263181615480d06ef4255edb53d01e400f6c9543118edf7401b38e3973bf17` |
| frames（同跑） | `analysis/traces/case-phase195.frames.jsonl`，5 155 行 |
| frames sha256 | `a8507f41c210f4dd0f9095b713d8e2431c42212740c360b3c046bd26df8284ba` |
| 探针 | `/tmp/scenario_capture190.lua`（cputrace 行含 `hf`/`cyc`）+ `scenario_run.run_scenario` |
| 运行 | frames=5200，wall 97.8 s，headless Mesen2 2.1.1 |
| D 集（spec） | 3, 7, 14, 28, 484, 675, 949, 1138, 1311, 1575, 1861, 1905, 1929, 2139, 2167, 2349, 4521, 4834, 4841, 5056, 5065 |

trace 首行示例（注意 `hf` 与 `f` 不同源）：

```text
[cputrace] hf=1 f=8  cyc=206087 memop=C0D9 val=08 pc=C0D9 ...
[cputrace] hf=2 f=14 cyc=411497 memop=C0C9 val=85 pc=C0C9 ...
[cputrace] hf=3 f=15 cyc=419143 memop=C0D3 val=20 pc=C0D3 ...
```

`f` 是 Mesen 的 `frameCount`（含开机/NMI 计数），`hf` 是 harness 的局部帧；
Rust tick 帧与 `hf` 的关系是 `tick = hf + 1`（§3 给出 21/21 验证）。

## 2. 三个数字口径的对账

### 2.1 59 = 索引范围 1..5215 内「无 C0D3 行」的总数

```text
candidate = { i | i not in hits or hits[i].C0D3 == 0 }   # 59
```

59 里有 **38 个索引连 `C0C9` 行也没有**（trace 只记录这两个地址，没记录就是两个标记
都没命中），它们是 boot 前段、载房/空白帧或 trace 未覆盖，不是「world 被丢」；
其余 **21 个索引有 `C0C9>0`**，才是真正的停拍事件。

### 2.2 21 = 「无 C0D3 且 C0C9>0」的 hf

```text
lag_hf = { hf | count(C0D3@hf)==0 and count(C0C9@hf)>0 }   # 21
```

21 个 hf：
`2, 6, 13, 27, 483, 674, 948, 1137, 1310, 1574, 1860, 1904, 1928, 2138, 2166, 2348, 4520, 4833, 4840, 5055, 5064`
对应 tick=`hf+1` 正好是 §0 的 21 帧 D 集。

### 2.3 缺 C0C9 的 21 帧与缺 C0D3 的 21 帧互补

| 集合 | 数量 | 首几个 hf |
|---|---:|---|
| `count(C0D3)==0` | 21 | 2, 6, 13, 27, 483, 674, 948, … |
| `count(C0C9)==0` | 21 | 1, 3, 10, 20, 481, 671, 946, … |
| 交集 | **0** | — |

解释（A，语义 + trace 位置）：

- `C0D3` 是 `UpdateWorld` 主循环体入口（`07:C0D3`，`sta NMIStatus` 之后）。
- `C0C9` 是体收尾、`jmp` 回等待环前（`07:C0C9`）。
- 停拍帧：NMI 见到 `$1A=1` 跳过 PPU 段，body 没开始 ⇒ 无 `C0D3`；上一帧的体在
  NMI 结束后继续跑完 ⇒ 有 `C0C9`。
- 停拍的前一帧：体开始 `C0D3` 有；体被下一次 NMI 切断，未执行到 `C0C9`。
  ⇒ 两集合恰好互补，这也是 `C0D3/C0C9` 时间戳能判定 carry 的原因。

## 3. 可机械规则（建议写进生成器）

```python
# 输入：cputrace 行，字段 hf=<harness 局部帧>、pc=<LastMemOperation>
# 输出：tick 帧（Rust 索引）的 lag 集
from collections import defaultdict
cnt = defaultdict(lambda: [0, 0])       # hf -> [C0D3 次数, C0C9 次数]
for line in trace:
    hf = int(re.search(r"\bhf=(\d+)", line).group(1))
    pc = re.search(r"\bpc=([0-9A-F]{4})", line).group(1)
    if pc == "C0D3":
        cnt[hf][0] += 1
    elif pc == "C0C9":
        cnt[hf][1] += 1

lag = sorted(hf + 1 for hf, (d3, c9) in cnt.items() if d3 == 0 and c9 > 0)
```

规则性质：

- **不需要** `f`、`align_offset`、`boot_cutoff`；`hf+1` 在 boot 与游玩段一致。
- 判定只依赖同一 hf 内两个地址的出现次数，逐字节由 trace 决定，无时间阈值。
- 对同一 trace 重跑，输出与 JSON sha 稳定（§5）。

## 4. 为什么旧生成器会错

`tools/lag_oracle_table.py` 现状（#201 入库版本）：

1. `parse_cputrace()` 用 `f=` 分组（`F_RE`），而 D 集的坐标是 Rust tick；
2. `lag = f + align_offset`，默认 `-15`；实际非 boot 段是 `f - 14`，boot 段
   偏移还不是 14；
3. `boot_cutoff=100` 把 boot 的 4 个真实 lag 帧直接丢掉；
4. 文档字符串写「`f` 与 `tas_replay_diff` 的 rust 腿帧号同锚」，但实测同锚量是
   `hf+1`，不是 `f`。

这四条叠加得到「17 帧全差 1」，看上去像 trace 判据不成立；实际是**坐标口径错**，
不是判据错。

## 5. 可复现产物与稳定 sha

规则输出（规范 JSON，键排序、无空格）：

```json
{"frames":[3,7,14,28,484,675,949,1138,1311,1575,1861,1905,1929,2139,2167,2349,4521,4834,4841,5056,5065],"rule":"hf frame has zero exec at C0D3 and >0 at C0C9; tick_frame=hf+1","trace_sha256":"88263181615480d06ef4255edb53d01e400f6c9543118edf7401b38e3973bf17"}
```

规范串 sha256：**`d0ae54664c480eced4a3fb9555ffa4bcee99b03e2e7929a228c7e974d7d635aa`**。
（若按 pretty JSON 落盘，文件 sha 会不同；比较时统一用 `json.dumps(sort_keys=True,
separators=(',',':'))`。）

自校验命令：

```bash
python3 - <<'PY'
import re, json, hashlib
from collections import defaultdict
p = "analysis/traces/case-phase195.cputrace.log"
cnt = defaultdict(lambda: [0, 0])
for line in open(p, encoding="utf-8", errors="replace"):
    m = re.search(r"\bhf=(\d+)\b", line); q = re.search(r"\bpc=([0-9A-F]{4})\b", line)
    if not (m and q) or q.group(1) not in ("C0D3", "C0C9"):
        continue
    cnt[int(m.group(1))][0 if q.group(1) == "C0D3" else 1] += 1
lag = sorted(h + 1 for h, (d3, c9) in cnt.items() if d3 == 0 and c9 > 0)
doc = {"rule": "hf frame has zero exec at C0D3 and >0 at C0C9; tick_frame=hf+1",
       "trace_sha256": hashlib.sha256(open(p, "rb").read()).hexdigest(),
       "frames": lag}
s = json.dumps(doc, sort_keys=True, separators=(",", ":"))
print(len(lag), lag)
print(hashlib.sha256(s.encode()).hexdigest())
PY
```

期望输出：

```text
21 [3, 7, 14, 28, 484, 675, 949, 1138, 1311, 1575, 1861, 1905, 1929, 2139, 2167, 2349, 4521, 4834, 4841, 5056, 5065]
d0ae54664c480eced4a3fb9555ffa4bcee99b03e2e7929a228c7e974d7d635aa
```

## 6. 对 #201 的落地建议

最小改 `tools/lag_oracle_table.py`（#201 的写面，本卡不改）：

1. `parse_cputrace()` 的键从 `f` 改为 `hf`；`C0D3`/`C0C9` 都按 `hf` 计数；
2. `lag_frames()` 保持 `C0D3==0 and C0C9>0`，返回 `hf+1`；
3. 删除 `align_offset` 与 `boot_cutoff`（或默认 0，并断言 21 帧无 boot 剔除）；
4. 生成器的 `--expect-d` 校验改为按 `hf+1` 比；当前 trace 应 `缺 0 / 多 0`；
5. 帧表 JSON 的 `rule` 字段写成本文的字符串，`trace_sha256` 保留；
6. Rust 侧消费点不变（仍按 tick 帧查表）。

改后 #201 可以一键生成 21 帧 D 表，且与 `docs/spec/lag-decision-rule.md` 的 D 集
逐帧一致；不需要「外部物化 D 表」或 FCEUX body 旗作为替代来源。

### 6.3 生成器实际契约（#205 落地）

```bash
# D 集全表（默认，兼容 #204 现有测试/消费）
python3 tools/lag_oracle_table.py --from-cputrace <trace> --frames 5215 \
  --out-json tools/lag_oracle/lag-frames.json \
  --out-rs crates/legacy-core/src/frame/lag_oracle_table.rs \
  --only all --emit d

# 修 #204 f467：gameplay 表 + 应用坐标
python3 tools/lag_oracle_table.py --from-cputrace <trace> --frames 5215 \
  --out-json tools/lag_oracle/lag-frames.json \
  --out-rs crates/legacy-core/src/frame/lag_oracle_table.rs \
  --only gameplay --emit apply \
  --expect-d "28,484,675,949,1138,1311,1575,1861,1905,1929,2139,2167,2349,4521,4834,4841,5056,5065"
```

JSON 键：`lag_frames`（本次写入/消费的坐标）、`lag_frames_d`（D 坐标）、
`lag_frames_boot`、`lag_frames_gameplay`、`lag_apply_frames`、`boot_end_tick`、
`emit`、`apply_offset`。`--emit apply` 时 `lag_frames`＝D−1，保证 #204 的
sidecar↔编译表逐字节校验继续成立。`--expect-d` 永远校验 D 坐标（防止应用坐标
混进 D 集验收）。

本卡实测产物：`/tmp/lag205-gameplay-apply.json` 文件 sha256
`1e4772a333e00747a1cc2e6555a0d28a0beadd56c2adec039908f937e6c343b0`；
其中 **`data_sha256` = `487fb05beff297f08a0b7293f3344370febd7f5cb1d6b303a51db9a3ac256895`**；
Rust 表 sha256 `eb4924451509193baed1f504b66cfd3967a40a5c52a77a9d60f66bfafa1e3e04`。

**sha 口径**：JSON 里的 `command` 含 `--out-json/--out-rs` 路径，换输出路径会改变
文件 sha；因此稳定校验用 `data_sha256`（对除 `command` 外的数据字段做
`sort_keys=True,separators=(",",":")` 哈希）。本卡用三个不同 `--out-rs` 重生成，
用三个不同 `--out-rs` 路径重生成，`data_sha256` 三次同为 `487fb05b…`；文件 sha 只在同一命令下稳定。

## 7. 边界与级别

- 本文只审计**这一条 trace** 上的判据可复现性。全片 120 540 帧的 D 集需要同构
  cputrace 才能生成；规则本身与帧数无关。
- `C0D3/C0C9` 的 execut 回调地址是 `InstructionProgress.LastMemOperation`，不是 PC
  断点；本文只用「本帧是否出现这两个地址」这一布尔量，不依赖指令先后。若 NMI 切
  在 `C0D3` 指令执行中导致漏记，可能出现 `C0D3=0` 但实际体已开始；本 trace 的
  21 帧与独立产物（#180 的 5 个 L 帧、#195 的 D 集）逐帧一致，未观察到该伪影。
- 卡面的 18/20 差集未在仓库内复现；本文给出可复现的 17/4（旧生成器）与 59/38
  （缺 `C0C9` 条件）两组口径，并证明正确规则为 21/0。若需要追旧跑，必须提供那次
  运行的 trace sha 与 D 表来源。
- 证据级别：规则输出与 D 集逐帧相等 = A；C0D3/C0C9 语义 = A（ROM 地址与 trace
  首行）；「18/20 来自旧跑」= C（无法定位产物）。

## 8. 证据表

| 结论 | 证据 |
|---|---|
| 59 = 无 C0D3 的 hf | §5 脚本改 `c9>0` 条件即可打印 59；§2.1 列表 |
| 21 = 无 C0D3 且 C0C9>0 | §5 脚本输出 21 帧，与 D 集 `==` |
| 两集合互补 | §2.3 表：交集 0；`noC9` 首帧 1,3,10,20… |
| 卡面 18 缺 / 20 多 | `git show 5aa799c2:tools/lag_oracle_table.py > /tmp/lag201old.py && python3 /tmp/lag201old.py --from-cputrace analysis/traces/case-phase195.cputrace.log --frames 5215 --movie movies/lordtom-metroid-100p.inputlog --out-json /tmp/lago.json --out-rs /tmp/lago.rs --expect-d "3,7,14,28,484,675,949,1138,1311,1575,1861,1905,1929,2139,2167,2349,4521,4834,4841,5056,5065"` → `lag 帧: 59`，`缺 18，多 20（前20）`；实际多 56（脚本只打印前20） |
| 旧生成器当前版（已加 C0C9、仍用 f） | `python3 tools/lag_oracle_table.py --from-cputrace analysis/traces/case-phase195.cputrace.log --frames 5200 --movie movies/lordtom-metroid-100p.inputlog --out-json /tmp/lag203.json --out-rs /tmp/lag203.rs --expect-d "3,7,14,28,484,675,949,1138,1311,1575,1861,1905,1929,2139,2167,2349,4521,4834,4841,5056,5065"` → `lag 帧: 17`，`缺 21 / 多 17`（全是 D−1） |
| tick=hf+1 | 21 个 hf+1 与 D 集逐项相等（§2.2） |
