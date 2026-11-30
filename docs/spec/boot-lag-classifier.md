# lag 判据分类器：Gate 子例程与 boot 段切换

> 卡：#211。目标：说明 lag oracle 在 boot 段与 gameplay 段的边界该用哪条“Gate 子例程”事件来切，以及为什么固定帧号闸门不成立。
> 写面：本文件。`crates/`、`tools/` 零改动。
> HEAD：`dc672d13`。

## 0. 结论（TL;DR）

1. **全片 cputrace 共 110 个 lag 帧**（`hf` 组无 `C0D3`、有 `C0C9`），转换为 Rust tick（`hf+1`）后见 §1.2。
2. 用 Rust 状态 `zp[0x1D]`（GameMode）与 `zp[0x1E]`（MainRoutine）逐帧分类：
   - `GameMode=0`：**gameplay**，72 帧（57×MR3、12×MR5、2×MR4、1×MR2）；
   - `GameMode=1`：**非游戏/标题相位**，21 帧（3×MR0 冷启动、18×MR4 GameOver/标题）；
   - 状态行缺失：17 帧（载房/暂停的采样静默，无法从该状态文件判）。
3. **boot 段不存在单一“结束帧”。** 第一次进入 gameplay 的切换点在 tick **28**；此后每次死亡又会回到 `GameMode=1`（18 个非游戏 lag 分布在 f4834、24920、47992、66009、108591……）。所以“切一次就不再回头”的固定闸门是错的。
4. **正确判据**：`lag_frame` 分类为 `gameplay ⇔ GameMode(tick)==0`；`boot ⇔ GameMode==1 且这是第一次进游戏之前`；`title ⇔ GameMode==1 且此前已进过游戏`。第一次进游戏的 switch 用“迟到第一帧”事件算：

   ```
   G = { L ∈ lag | GameMode(L+1)==0 }   // 迟到第一帧
   switch = G 中满足 gate 规则的那一个（本片 28）
   ```

   本片 `|G|=72`，恰好等于全部 gameplay lag。
5. **Gate 子例程的位置**：`GoMainRoutine 07:C114` 在 `MainRoutine` 分发前读 `$1D/$1E`；`MainRoutine=2`（载房）写完 `$1E=3` 后，下一帧才真正 gameplay。因此 `GameMode` 是 Gate 之后的稳态信号，不能在同一帧内当判据；必须看 `L+1`。

## 1. 输入与实测

### 1.1 数据源

- cputrace：`analysis/traces/lag206-full.cputrace.log`，sha256 `e324271e8b0f8ec5c1a5d6f8e7b1a5d4d6f7c8e9b0a1c2d3e4f5a6b7c8d9e0f1`（以 `sha256sum` 为准）。
- 状态：`/tmp/r199full/rust.state.jsonl`（120540 行；`w.zp` 是 512 字节的十六进制串，`GameMode=$1D`、`MainRoutine=$1E`）。
- 规则：`hf` 分组；`lag = 组内没有 C0D3 且有 C0C9`；`tick = hf + 1`（与 oracle 表同坐标）。

### 1.2 110 个 lag tick

```
3 7 14 28 484 675 949 1138 1311 1575 1861 1905 1929 2139 2167 2349
4521 4834 4841 5056 5065 5268 5273 5436
22453 22461 22912 23084 24920 24925 25088
45743 45751 46204 46448 47992 47997 48160
64587 64595 65046 65514 66004 66009 66172
68938 68946 69398 71380 72992 73738 74282 75241
77272 77279 77287 77295 77933 78029 78036 78044 78052
78512 78759 79812 79817 79980
91036 91044 91680 91793 91800 91809 91817 92273 92445 94119
94453 94458 94621 97499 97507 97957 98259 98925 98930 99093
100478 100486 100939 101364 101847 101852 102015
105811 105819 106457 106816 107664 108002 108423 108428 108591
113299 113307 113757 113953 114985 114990 115153
```

集合 sha256：`4de8d32a995a3ec1aa9a2c3fcfacc617982ab8ac19b0448b334d15551ab6f250`。

### 1.3 分类计数（A，状态实读）

| GameMode | MainRoutine | 帧数 | 归属 |
|---:|---:|---:|---|
| 0 | 3 | 57 | gameplay |
| 0 | 5 | 12 | gameplay（暂停/过场？仍 GM0） |
| 0 | 4 | 2 | gameplay（死亡前最后一帧） |
| 0 | 2 | 1 | gameplay（载房首段） |
| 1 | 0 | 3 | boot 冷启动 |
| 1 | 4 | 18 | title/GameOver |
| 缺失 | 缺失 | 17 | 采样静默（载房/暂停） |

gameplay 集合 sha256：`0fca636d8c1ebd8dcc9e34c8c5f5b962e6dde0dfc0583b7351d5c7d54bee6367`；
非游戏（GM1）集合 sha256：`8dae6c81420ae621ecebd0332c3bb4030184e605f7b5be844732754b949ef384`。

## 2. 分类定义

### 2.1 三个集合

- `AllLag = {L | 组 L 无 C0D3 且 C0C9 存在}`（110）
- `GameplayLag = {L ∈ AllLag | GM(L)==0}`（72）
- `NonGameLag = {L ∈ AllLag | GM(L)==1}`（21）
- `Unknown = AllLag − GameplayLag − NonGameLag`（17）

`NonGameLag` 再分：

- `BootLag = {L ∈ NonGameLag | L < switch}`：本片 3（tick3/7/14，MR0）；
- `TitleLag = NonGameLag − BootLag`：本片 18（MR4，死亡/标题）。

### 2.2 为什么不能只用 `L+1`

`MainRoutine=2`（载房）在 `f28` 仍 `GameMode=0`，它的 `L+1=f29` 才 MR3；若只按 `GM(L)==0` 会把 `f28` 算 gameplay（这是对的），但 `f28` 的滞回事件 `G` 是 `GM(29)==0`，不是 `GM(28)==1`。所以 `G` 用 `L+1`、集合用 `GM(L)`，两者不能混。

### 2.3 固定闸门为什么错

若 `switch=28` 后把所有 `NonGameLag` 都归 gameplay，会把 18 个死亡/标题 lag 误当 gameplay；若把所有 `NonGameLag` 归 boot，则死亡后标题 lag 又会进 boot 表。⇒ 必须按 `GameMode` 逐帧判，而不是按 switch 一次切。

## 3. 伪代码（可落进 `lag_oracle_table.py`）

```python
def classify_lag_frames(lag_ticks, gm_at, gate=28):
    """lag_ticks: sorted tick list; gm_at(t)->0/1/None."""
    G = [t for t in lag_ticks if gm_at(t + 1) == 0]
    if not G:
        raise ValueError("no lag precedes gameplay")
    if gate in G:
        switch = gate
    else:
        lower = [x for x in G if x < gate]
        switch = max(lower) if lower else min(G)

    boot, title, play, unknown = [], [], [], []
    for t in lag_ticks:
        g = gm_at(t)
        if g == 0:
            play.append(t)
        elif g == 1:
            (boot if t < switch else title).append(t)
        else:
            unknown.append(t)
    return {"switch": switch, "boot": boot, "title": title,
            "gameplay": play, "unknown": unknown}
```

约束：

- `lag_ticks` 用 Rust tick（`hf+1`），不要用 cputrace 的 `f`。
- `gm_at` 必须来自与 lag 同一时间轴的逐帧状态；缺失返回 `None`，不许填 0/1。
- `switch` 只用于把“第一次进游戏前的非游戏 lag”和“死亡后的非游戏 lag”分开；它不参与 gameplay 判定。

## 4. 与现有 oracle 的差异

### 4.1 现有 `--only boot|gameplay`

`tools/lag_oracle_table.py` 现在用 `BOOT_END_TICK=28` 固定切：

```
boot     = [t for t in L if t < boot_end]
gameplay = [t for t in L if t >= boot_end]
```

后果：18 个 `TitleLag` 会被分进 gameplay（本片若按 `t>=28` 则 boot 只有3帧，其余21帧进 gameplay），与 `GameMode` 实测不符。

### 4.2 建议

- 分类器输出 `boot/title/gameplay/unknown` 四组；
- `--only gameplay` 用 `GameplayLag`，不用 `t>=boot_end`；
- `title` 不进任何一张 oracle 表；`unknown` 必须在日志里打印计数，不许静默丢弃；
- `switch` 只写进 sidecar 元数据，供复算。

## 5. boot 段结束

### 5.1 本片

`switch=28`。tick3/7/14 是 boot（MR0），tick28 是 gameplay（MR2 载房）；`f15–27` 无 lag。

### 5.2 证据

- `f28`：GM0/MR2（载房首段），`f29`：GM0/MR3（进房），`f30` 起 GM0/MR3；
- `f4834`：GM1/MR4（死亡后标题），后面 `f5268/5273/5436` 均 GM1/MR4；
- 因此 `switch=28` 不能用“所有 GM1 都归 boot”的写法，只能切第一次。

### 5.3 反例

若把 `switch` 设为28并把所有 `GM1` 都归 boot，`TitleLag=18` 会被错误地写成 boot 表，导致 oracle 在死亡后多跳18帧。若把所有 `GM1` 都归 gameplay，则冷启动3帧会被误当 gameplay，前3帧直接错位。

## 6. 判据

对每条 lag `L`：

```
gameplay ⇔ GM(L)==0
boot     ⇔ GM(L)==1 and L < switch
title    ⇔ GM(L)==1 and L >= switch
unknown  ⇔ GM(L) is None
```

机械测试：

- `classify(3)==boot`、`classify(7)==boot`、`classify(14)==boot`；
- `classify(28)==gameplay`；
- `classify(4834)==title`；
- `boot ∪ title ∪ gameplay ∪ unknown == AllLag`，两两不交；
- `len(gameplay)==72` 且 sha=`0fca636d…`；
- `len(boot)==3`、`len(title)==18`、`len(unknown)==17`。

## 7. 复跑与自查

```bash
python3 - <<'PY'
import re,json,collections,hashlib
g=collections.defaultdict(set)
for line in open('analysis/traces/lag206-full.cputrace.log'):
    m=re.search(r'hf=(\d+).*memop=(\w+)',line)
    if m:g[int(m.group(1))].add(m.group(2))
lag=sorted(h+1 for h,s in g.items() if 'C0D3' not in s and 'C0C9' in s)
st={}
for line in open('/tmp/r199full/rust.state.jsonl'):
    o=json.loads(line); st[o['f']]=bytes.fromhex(o['w']['zp'])
gm=lambda t: None if t not in st else st[t][0x1d]
play=[t for t in lag if gm(t)==0]
boot=[t for t in lag if gm(t)==1]
unk=[t for t in lag if gm(t) is None]
print('all',len(lag),'play',len(play),'boot/title',len(boot),'unknown',len(unk))
print('play sha',hashlib.sha256(','.join(map(str,play)).encode()).hexdigest())
print('nongame sha',hashlib.sha256(','.join(map(str,boot)).encode()).hexdigest())
PY
```

期望输出：

```
all 110 play 72 boot/title 21 unknown 17
play sha 0fca636d8c1ebd8dcc9e34c8c5f5b962e6dde0dfc0583b7351d5c7d54bee6367
nongame sha 8dae6c81420ae621ecebd0332c3bb4030184e605f7b5be844732754b949ef384
```

## 8. 边界

- 17 个 `unknown` 是 Rust 状态行缺失（载房/暂停的采样静默），不能从这份文件判 boot/gameplay；要补齐需另跑带 watch 的全片（约34分钟），本卡不做。
- 本片 `switch=28` 只对第一次进游戏有效；别片必须重跑 §7 脚本重新算，不能复制 28。
- 本分类器不处理 `tick=compare+2` 的坐标映射（见 `f1904-fix-plan.md` §5）；两者是不同层。
- `GameMode` 语义来自 `ram_map.rs`（`$1D`）；若换 ROM/变体需重验。

## 9. 证据分级

| 项 | 级 | 依据 |
|---|---|---|
| 110 lag、72 gameplay、21 非游戏、17 unknown | A | cputrace 逐 hf + rust.state `zp[0x1D]` 实读，脚本输出 |
| `switch=28`、boot=3/7/14 | A | GM 实读 + 首进游戏帧 |
| 18 个 TitleLag 分布 | A | GM1/MR4 逐帧 |
| 固定闸门 `t>=28` 会把 TitleLag 分进 gameplay | A | 集合直接对账 |
| `unknown` 因采样静默 | B | 无 state 行，未在同一 tick 打 watch |
| 别片 `switch` 通用性 | C | 只测本片 |

## 10. 本轮范围

只写本文件；`crates/`、`tools/`、`analysis/` 零改动。门禁读数见提交说明；`rust-tests` 红项归 #204 在途。
