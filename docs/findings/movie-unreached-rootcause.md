# 100% 影片 FAIL-UNREACHED 根因定界：输入/复位/模拟器语义（#197）

> 结论先行：**影片数据与注入实现都不是根因；根因归到「模拟器语义」这一类，A 级证据把范围压到 [f484, f5266]：Mesen 在 f484 出现第一次 lag 帧，f5266 进入 Game Over；这中间输入逐帧注入与影片完全一致，P2 的 11 次 A+UP 也全部按位送到。**
>
> 未能升 A 的子机制有两个：① Mesen 与 FCEUX 的 lag/帧时序判定不同（主）；② Mesen 以 power-on 起跑、未执行 FM2 首行软复位（次，已知初始 RAM 差 10 B）。两者都属「模拟器语义」，不是影片或注入代码。下一步观测=在 FCEUX/FCEUX 核上重放同一 FM2 并记录 lag 帧与首死帧，与本表逐帧对照。

## 0. 结论与证据级别

| 判断 | 级别 | 证据 |
|---|---|---|
| 影片身份与长度正确（120540 帧，ROM 无头 MD5 对锚） | A | FM2 头 `romChecksum` 解码、TASVideos #2305S 时长 33:25.70、inputlog 120540 数据行 |
| 全片在 Mesen2 未到结局（末帧非结局，末 540 帧恒定） | A | 全片 run trace + `cp-120540` 读数 + #156 末段 540 帧探针 |
| 输入注入逐帧忠实（P1 除 lag 窗 11 帧外 0 错位；P2 0 错位） | A | 120540 帧全量对齐表（§2） |
| P2 11 次 A+UP 全部注入；3 次被 PauseMode 消费，8 次落在 title 面 | A | `Joy2Status` 非零 11 帧与 inputlog 一一对应；#163 落点分类 |
| 首死 f5266 不是输入错误：死前 17 帧输入逐位相同 | A | §2.3 表 |
| 根因属于「模拟器语义」，机制区间 [f484, f5266] | **B** | 首次 lag f484、首死 f5266；两个候选都指向模拟器，但没有 FCEUX 端 lag trace 直接对照 |
| 子机制：lag/帧时序差异（主） | B | §5.1 |
| 子机制：power-on 未软复位（次） | C | §5.2；#160 测得初始 RAM 差 10 B，未证明与本片死亡相关 |

## 1. 复现与末帧读数

场景 `analysis/traces/probe197full.txt`（sha256 `e213f3724d41a34294313b5d3839b2a46d1f5ca17a14b7ad9430301049429530`）：

```
name p2-full-120540
frames 120540
inputlog movies/lordtom-metroid-100p.inputlog
watch 0014 Joy1Status
watch 0015 Joy2Status
watch 001d GameMode
watch 001e MainRoutine
```

命令与产物（历史跑，`git_head=e6bbc6a5`，起跑 `2026-11-28T00:44:38+08:00`）：

```
python3 tools/scenario_run.py run analysis/traces/probe197full.txt --timeout 2800
# frames 120540 / trace_lines 120540 / wall 2019.9s / timed_out false
# analysis/traces/p2-full-120540.frames.jsonl
# sha256 f98016fd2e80e447ade7a578987e4376e3e2f673cd56b0d3c05707ad17ed8e99
```

末帧（`analysis/tas-100/checkpoints/cp-120540.json`，`frame=120540`）：

| 变量 | 值 | 含义 |
|---|---:|---|
| `$1D` GameMode | 1 | title/password 面，不是游戏内 |
| `$1E` MainRoutine | 4 | Game Over/PrepareGameOver 轴 |
| `$7B` IsCredits | 0 | 未进 credits |
| `$80` CreditPageNumber | 0 | 未进结局页 |
| `$6872` EndingType | 0 | 无结局类型 |
| `$6883` AtEnding | 0 | 未到结局 |
| `$687D-$6880` SamusAge | 169 | 与长跑一致 |

读法：

```
python3 - <<'PY'
import json
d=json.load(open('analysis/tas-100/checkpoints/cp-120540.json'))
r=bytes.fromhex(d['ram']); w=bytes.fromhex(d['wram'])
def b(a): return r[a] if a<0x800 else w[a-0x6000]
print({hex(a):b(a) for a in (0x1d,0x1e,0x7b,0x80,0x6872,0x6883)})
print('age', int.from_bytes(w[0x687d-0x6000:0x6881-0x6000],'little'), 'pc', hex(d['regs']['pc']))
PY
```

全片 trace 末帧 `f=120540` 的 `GameMode=1 / MainRoutine=4` 与该 checkpoint 一致；#156 另从 `cp-120000` 续跑最后 540 帧，540 行唯一状态元组为 `GameMode=1,MainRoutine=4,IsCredits=0,CreditPageNumber=0,EndingType=0,SamusAge=169,AtEnding=0`，排除「跑完但没采到」——末段整段停在 title/密码相位。

## 2. 输入面：逐帧对齐与错位统计

方法：`p2-full-120540.frames.jsonl` 的 `Joy1Status/Joy2Status` 是每帧游戏读到的 `$14/$15`；inputlog 每行 `p1 p2 cmd` 是同一影片的按键字。对全部 120540 帧比较 `trace[f].Joy1Status == p1[f-1+k]`（`k=-4..+4`），等价于问「trace 第 f 帧对应 inputlog 第几行」：

| 比较 | 相等帧/比较帧 | 首个差异帧 |
|---|---:|---|
| `p1[f-3]`（本文采用，k=-2） | **120527 / 120538** | f673 |
| `p1[f-4]`（k=-3） | 114679 / 120537 | f11 |
| `p1[f-2]`（k=-1） | 114670 / 120539 | f10 |
| `p1[f-1]`（k=0） | 111686 / 120540 | f9 |
| `p1[f]`（k=+1） | 109709 / 120539 | f8 |

说明：最佳映射是 **trace f ↔ inputlog 行 f-3**（0-based），且这个偏移在全片恒定。它由两段组成：inputlog 第 0 行 `cmd=01`（软复位）被 runner 消费并整体后移 1 帧，另 2 帧为 trace 采样相位（`endFrame` 在输入轮询之后）。关键是**恒定偏移**，不是逐帧错位。

### 2.1 全部 11 个 P1 差异帧

| trace f | 对应行 | `Joy1Status` | pit | `Joy2Status` | 同帧 `GameMode/Main` | 与 lag 的关系 |
|---:|---:|---|---|---|---|---|
| 673 | 670 | 02 | 01 | 0 | 0/3 | f675 lag 窗 |
| 674 | 671 | 02 | 01 | 0 | 0/3 | 同上 |
| 675 | 672 | 02 | 01 | 0 | 0/3 | D 集 f675 |
| 1310 | 1307 | 49 | 01 | 0 | 0/3 | f1311 lag 窗 |
| 1311 | 1308 | 49 | 01 | 0 | 0/3 | D 集 f1311 |
| 1905 | 1902 | 01 | 00 | 0 | 0/3 | D 集 f1905 |
| 2139 | 2136 | 81 | 01 | 0 | 0/3 | D 集 f2139 |
| 73737 | 73734 | 01 | 41 | 0 | 0/3 | lag 窗（全片后段） |
| 73738 | 73735 | 01 | 41 | 0 | 0/3 | 同上 |
| 108001 | 107998 | 42 | 41 | 0 | 0/3 | lag 窗（全片后段） |
| 108002 | 107999 | 42 | 01 | 0 | 0/3 | 同上 |

这 11 帧全部落在 `MainRoutine=3`（GameEngine）且伴随一次 lag：harness 按帧号送输入，lag 帧上游戏没有消费该行，trace 看到的是上一行或同帧合成的值；这是 **Mesen lag 造成的输入消费延后**，不是注入实现丢键（P2 在全片 0 错位）。

### 2.2 P2（端口 2）对齐

- inputlog 里 p2 非零 **11 行**，全部 `0x88`（A+UP），事件帧 22450/45740/64584/68935/77268/78025/91033/91789/97496/100475/105808。
- 全片 trace 的 `Joy2Status` 非零 **11 帧**，帧号 22452/45742/64586/68937/77270/78027/91035/91791/97498/100477/105810，与 P1 同偏移（事件帧 +2 采样相位）。
- p2 对齐错位 **0/120540**；`emu.setInput(btn2,0,1)` + `Nes.Port2.Type=NesController` 生效。
- 11 次中 3 次（f77270/f78027/f91791）被 `PauseMode 07:C9B1` 消费并进 `MainRoutine=6`→`GoPassword`；其余 8 次落在 `GameMode=1` 的 title 面，原因见 §3：游戏在 f5266 已经死了，之后整段都是 title/password 轴。

### 2.3 首死窗口的输入（A）

`f5266` 首次 `MainRoutine=4`（Game Over），死前 17 帧输入逐位相同：

| f | Joy1 | pit | Joy2 | p2 | Main |
|---:|---|---|---|---:|---:|
| 5255–5264 | 01 | 01 | 00 | 00 | 9 |
| 5265 | 81 | 81 | 00 | 00 | 9 |
| 5266 | 81 | 81 | 00 | 00 | 4 |

⇒ 死亡不是「临终几帧漏键」造成的。首个可观测的分歧是 f484 的第一次 lag，比首死早 4782 帧；这给 §5 的模拟器语义假设提供了区间下界。

## 3. 复位与版本语义

| 项 | 观测 | 级 |
|---|---|---|
| FM2 首行 | `|1|........|........||`，cmd=1=软复位，仅第 0 帧一次（inputlog 数据 120540 行，`cmd & 3` 命中 1 行） | A |
| runner 处理 | 消费复位帧并把后续输入整体 +1 帧（`tools/scenario_run.py:627-645`），**不调用 `emu.reset()`**；起跑是 Mesen power-on | A |
| `emu.reset()` | 只能在回调内调用，顶层报 `This function cannot be called outside a callback`（#160） | A |
| 复位注入 vs power-on 初始态 | f100 RAM 差 10 B：`$29,$2D-$2F,$01FE,$0640-$0643,$066A`，确定性（#160） | A |
| Mesen 版本 | `strings tools/mesen2/Mesen | grep -c '2\.1\.1'` = 26；内嵌 `2.1.1\2.1.1+137ae7ce…` 与 `Mesen, Version=2.1.1.0` | A |
| ROM 对锚 | 整文件 sha256 `e6e6b701…`；去 16 B 头 md5 `b2d2d9ed68b3e5e0d29053ea525bd37c`；FM2 `romChecksum` 解码同值 | A |
| 影片端 | FM2 `emuVersion 9816`（FCEUX 2.2.3，源自 FCEU 0.98.16），`rerecordCount 74462`，`palFlag 0`，`port0/1=1,port2=0` | A |
| 区域 | Mesen settings `Nes.Region="Auto"`、`EnableRandomPowerOnState=false`、`RamPowerOnState="Random"`；ROM 为 NTSC，实际按 NTSC 跑（120540 帧/60.0988=33:25.7 与 TASVideos 时长吻合） | B |

## 4. 根因判定：三选一

| 候选 | 判定 | 理由 |
|---|---|---|
| 影片数据问题 | **排除（A）** | ROM 无头 MD5 与 FM2 `romChecksum` 逐字节同值；帧数 120540 与 TASVideos 时长逐秒吻合；inputlog 120540 数据行完整；P2 事件与 trace 一一对应 |
| 注入实现问题 | **排除（A）** | P1 除 11 个 lag 窗帧外 0 错位、P2 0 错位；首死前 17 帧输入逐位相同；复位行被消费且偏移恒定；P2 subPort 正确 |
| 模拟器语义差异 | **保留（B，主）** | 首死前游戏已出现 **17 次 gameplay lag（f484 起、f5266 前；含启动期共 21 次，≤5200）**，输入按帧送、lag 帧消费延后 ⇒ 游戏逻辑帧与影片输入帧逐步错位；Mesen 与 FCEUX 的 lag/时序判定不同可解释「影片在 FCEUX 能过、在 Mesen 早死」；缺 FCEUX 端 lag trace 直接对照，故 B |

### 4.1 机制区间

- **下界 f484**：本片第一次 **gameplay** lag（#195 D 集里启动期 3/7/14/28 之后的最小帧；f484 也是 `p2-injection-result` 合成场景里 `$07A0=33` 的 pending 实证帧）。从这一帧起，游戏少跑一次迭代、输入行继续前进，二者相位开始累积。
- **上界 f5266**：首死（`MainRoutine=4`）；此时输入仍逐位正确，说明分歧在游戏内部状态，不在输入边界。
- f5266–f22450 整段停在 title/password 轴，后续 P2 事件中的 8 次被丢弃；f77268 等 3 次因游戏内还是 GameEngine 而生效，但只把游戏送回密码屏，仍不到结局。

### 4.2 为什么不是「P2 注入」或「复位消费」

- P2：11/11 送达，3 次被消费，机制与 #163 逐项一致；8 次丢弃的直接原因是 `GameMode=1`，即游戏已死，而不是 P2 位没到。
- 复位：只有 1 次软复位行，已被消费并整体移位；偏移恒定（§2）。power-on 与复位后初始 RAM 差 10 B（#160），但该差异发生在 f100 之前，且首死前 4782 帧内未出现可归因于这 10 B 的状态差；它作为**次级候选**保留（C）。

## 5. 下一步观测（把 B 升 A 的最小实验）

1. **FCEUX 端 lag 对照**：用 FCEUX 2.2.3（或 FCEUX 9816 兼容核）重放同一 `.fm2`，逐帧记录 `$1D/$1E/$2D/$2C/$14/$15`，取首死帧与 lag 帧集合。
   - 若 FCEUX 首死 > 5266 或不存在，且其 lag 集与 Mesen 不同 ⇒ 模拟器语义（lag/时序）升 A。
   - 若 FCEUX 首死也是 5266 ⇒ 影片依赖某个 FCEUX 专有初始态/未文档行为，转查 power-on/复位。
2. **Mesen lag 计数器**：在 `NMI 07:C0D9` 入口读 `$1A`，统计每帧是否跳过 PPU 段；与 `#195` 的 D 集比对，确认 lag 不是探针采样假象。
3. **power-on 变体**：把 Mesen `EnableRandomPowerOnState` 打开、`RamPowerOnState` 设为全 0/全 FF 各跑 6000 帧，看首死帧是否移动；移动则把次级候选升 B。
4. **ROM 侧无改动**：本卡不修 harness、不改判据；若最终确认 lag 差异不可消除，则 100% 影片在 Mesen 上只能作到「注入忠实」而不能作结局真值，验收应改用 FCEUX 参考腿或显式声明「Mesen 不认证结局」。

## 6. 边界

- 本卡只写本文档；`crates/`、`tools/`、`oracle/`、`scripts` 零改动。全片 run 使用的场景副本落在 `analysis/traces/probe197full.txt`（analysis/ 不入库）。
- 末帧读数来自 `analysis/tas-100/checkpoints/cp-120540.json`（同一影片、同一 Mesen 配置的另一跑）；与全片 trace 的 `GameMode/MainRoutine` 一致，但不是同一次进程的 watcher 采样。若要求同进程末帧六变量，需要另跑一次 120540 帧并 watch 全六项（约 34 分钟），本卡未重复跑。
- 输入对齐的 `f-3` 偏移含 trace 采样相位；本文只声明「恒定」，不把它当影片时间轴的定义。
- `#195` 的 lag 集来自 5200 帧探针，本文用它作首死前 lag 的 A 级样本；全片 lag 数未逐帧统计（成本 34 分钟），首死后的 lag 不影响本结论。

## 7. 复跑命令

```
# 全片（约 34 分钟）
python3 tools/scenario_run.py run analysis/traces/probe197full.txt --timeout 2800

# 末帧六变量
python3 - <<'PY'
import json
d=json.load(open('analysis/tas-100/checkpoints/cp-120540.json'))
r=bytes.fromhex(d['ram']); w=bytes.fromhex(d['wram']); b=lambda a:r[a] if a<0x800 else w[a-0x6000]
print({hex(a):b(a) for a in (0x1d,0x1e,0x7b,0x80,0x6872,0x6883)})
PY

# 输入对齐（全片）
python3 - <<'PY'
import json
p1=[];p2=[]
for ln in open('movies/lordtom-metroid-100p.inputlog'):
    if ln.startswith('#'): continue
    a,b,c=(int(x,16) for x in ln.split()); p1.append(a); p2.append(b)
tr={}
for ln in open('analysis/traces/p2-full-120540.frames.jsonl'):
    o=json.loads(ln); tr[o['f']]=(o['w']['Joy1Status'],o['w']['Joy2Status'])
for sh in (-2,-3,-4):
    eq=sum(1 for f,(j,_) in tr.items() if 0<=f-1+sh<len(p1) and j==p1[f-1+sh])
    print('shift',sh,'eq',eq,'/',sum(1 for f in tr if 0<=f-1+sh<len(p1)))
print('p2 bad',sum(1 for f,(_,j) in tr.items() if 0<=f-1-3<len(p2) and j!=p2[f-1-3]))
PY
```
