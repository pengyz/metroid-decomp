# 100% TAS 影片在 Mesen2 上未到结局的根因定界

> 卡：#158（tsk_01M8EN85Y2GZ83336HKSCC）。写面仅本文件；`crates/`、`tools/`、`oracle/` 零改动。
> 时间基准：Mesen2 trace 的 `f` 是 harness 局部帧号（scenario_run 第 1 帧为 f1）；inputlog 索引指文件内数据行序号（第 1 条数据行 = 影片帧 0）。
> 结论分栏：**已证实（A）** = 有字节/产物/实跑直接支持；**推断（B）** = 代码语境或统计推断；**未定界（C/U）** = 缺外部真值。

## 0 结论

| 问题 | 结论 | 级别 |
|---|---|---|
| 影片本应到结局吗 | 是。TASVideos #2305S（Lord Tom，NES Metroid 100%）明确 120540 帧、33:25.70、帧率 60.0988138974405，片长换算逐秒吻合 | A（外部页面） |
| 本仓重放末帧到结局了吗 | 没有。末帧 `GameMode($1D)=1, MainRoutine($1E)=4`，停在标题/密码轴；与 #156 的 540 帧末段读数一致 | A |
| 根因之一 | oracle 无法驱动端口 2，影片的 11 次 up-A reset（P2=A+UP）全部落空 | A |
| 根因之二 | 输入注入相对 inputlog 有固定 2 帧滞后 | A |
| 早期死亡是根因吗 | 是症状不是根因：重放在 f5266 进入 Game Over，而影片在 f5266 仍在正常游玩（输入是持续的方向/A 组合）。精确首个分歧帧夹在 (f1574, f5266] | 现象 A；区间 B |
| 能定界到精确帧吗 | 不能。缺 FCEUX 9816 的逐帧真值或编码视频对照；本机无可用 FCEUX 回放 | U |
| 单一位移能修复吗 | 不能。输入整体提前/延后 1、2 帧共 4 种变体，首次 PrepareGameOver(Main4) 分别在 f3577/f4957/f5089/f4971，原版 f5266，无一存活 | A |

## 1 影片身份与「本应到结局」的外部锚

`movies/lordtom-metroid-100p.provenance.json`：

| 字段 | 值 |
|---|---|
| source | `movies/lordtom-metroid-100p.fm2` |
| sha256 | `471b441cb2368c95cd450f53b5d5d24d061c0ad43465d61bc410a76d4117f7eb` |
| format / core | `fm2` / `FCEUX 9816` |
| frames / frames_with_input | 120540 / 106361 |
| first_p1_frame / first_p2_frame | 8 / 22449（0 基） |
| reset_frames / reset_count | `[0]` / 1 |
| pal / from_savestate | false / false |

FM2 头（`sed -n '1,20p' movies/lordtom-metroid-100p.fm2`）：`version 3`、`emuVersion 9816`、`rerecordCount 74462`、`romFilename Metroid (U) (PRG0) [!]`、`romChecksum base64:stLZ7Wiz5eDSkFPqUlvTfA==`、`port0 1`、`port1 1`、`port2 0`。

`romChecksum` 解码 = `b2d2d9ed68b3e5e0d29053ea525bd37c`，等于本仓 ROM 去掉 16 B 头的 MD5（整 ROM md5 `d77c8053168da14b360bf5caeccc5964`），逐字节吻合 ⇒ 影片与 ROM 身份对齐。

外部页面（2026-11-27 抓取）：

- URL：<https://tasvideos.org/2305S>
- 时长 33:25.70、120540 帧、帧率 60.0988138974405；`120540 / 60.0988138974405 = 2005.7 s = 33:25.7`。
- 提交说明明确使用 reset（「The two biggest changes are the use of resets」「using resets saved about 5-6 minutes」），与影片里 11 次 P2 A+UP 一致。

> 结论：这不是一段「随便跑跑」的录像，而是 100% 完成、含多次主动 reset 的整片；它必须在 FCEUX 9816 上跑进结局并播完 credits 才算通过。

## 2 末帧读数（与 #156 一致）

`analysis/tas-100/checkpoints/cp-120540.json` 与 `analysis/traces/probe156.frames.jsonl` 末帧：

| 变量 | 地址 | 值 | 含义 |
|---|---|---|---|
| GameMode | `$001D` | 1 | 标题/密码轴 |
| MainRoutine | `$001E` | 4 | PrepareGameOver |
| IsCredits | `$007B` | 0 | 未进 credits |
| CreditPageNumber | `$0080` | 0 | 未进 credits 分页 |
| EndingType | `$6872` | 0 | 未选结局 |
| AtEnding | `$6883` | 0 | 未进结局段 |
| SamusAge | `$687D` | 169 | 与结局年龄表无关的残留 |

`regs.pc=0xC0D3`（NMI 附近）；Rust 腿 `analysis/tas-100/rust/full.state.jsonl` 末帧同为 `GameMode=1 / Main4`。

⇒ 这条 120540 帧的影片在本仓重放中**没有到结局**，#156 的判定继续成立。

## 3 全片轨迹：从 boot 到末帧

### 3.1 boot → 首次 Game Over（`probe158p2`，boot→22600，watch `$15/$1D/$1E/$2C`）

| 帧 | GameMode | MainRoutine | 事件 |
|---|---|---|---|
| 1 | 1 | 0 | 开机标题 |
| 28 | 0 | 2 | 影片 f8 的 Start 生效，进游戏（SamusInit） |
| 29 | 0 | 8 | SamusIntro |
| 466 | 0 | 3 | GameEngine |
| 686 | 0 | 9 | WaitTimer（迷你 Boss/道具延时） |
| 921 | 0 | 3 | 回 GameEngine |
| 5233 | 0 | 9 | WaitTimer（死亡判定 `SetTimer($04,x=4)` 置入） |
| **5266** | 0 | **4** | PrepareGameOver |
| **5273** | **1** | **4** | 换轴进标题/密码屏 |

f1574（#148 的同一部影片、同一 boot 段）实测 `$1D=0,$1E=3` 且敌槽 0 是 Crawler ⇒ 死亡发生在 **1574–5266** 之间。

### 3.2 标题轴 → 新游戏（同一跑）

- f5266–f22452：`GameMode=1, Main4`（密码屏），静止 17186 帧。
- 影片在 f22449 有 `P1=Start`（0x10）、f22450 有 `P2=0x88`（A+UP）。P2 未被 oracle 注入（见 §4.1），P1 Start 在密码屏被解释为「开新游戏」。
- `probe158reset`（从 cp-020000 续跑，ctwrite `$1D/$1E/$6878/$6879`）：

| 帧 | 写点 pc | 值 | 语义 |
|---|---|---|---|
| 22473 | 8D43 | `$6878←0x10` | 装备只有 morph ball（bit4） |
| 22473 | 8D49 | `$6879←0` | 导弹上限 0 |
| 22478 | C556 | `$1D←0` | 进游戏 |
| 22487 / 22489 | — | `$1E←1/2/8` | AreaInit/MoreInit/SamusIntro |
| 22922 | — | `$1E←3` | GameEngine |

⇒ 不是「密码恢复」，而是**从零开新游戏**：影片想在这一帧用 up-A reset 回密码屏重新输密码，实际被 P1 Start 变成了新档。

### 3.3 checkpoint 轨迹（13 个采样点，wram 基址 0x6000）

| frame | GameMode | Main | `$6878` gear | `$6879` missiles | SamusAge |
|---|---|---|---|---|---|
| 10000 | 1 | 4 | 0x10 | 0 | 13 |
| 20000 | 1 | 4 | 0x10 | 0 | 13 |
| 30000 | 1 | 4 | 0x10 | 0 | 21 |
| 40000 | 1 | 4 | 0x10 | 0 | 21 |
| 50000 | 1 | 4 | 0x10 | 0 | 27 |
| 60000 | 1 | 4 | 0x10 | 0 | 27 |
| 70000 | 0 | 3 | 0x10 | 0 | 34 |
| 80000 | 0 | 3 | 0x10 | 0 | 73 |
| 90000 | 0 | 3 | 0x10 | 0 | 112 |
| 100000 | 0 | 3 | 0x10 | 0 | 150 |
| 110000 | 1 | 4 | 0x10 | 0 | 164 |
| 120000 | 1 | 4 | 0x10 | 0 | 169 |
| 120540 | 1 | 4 | 0x10 | 0 | 169 |

全片 `$6877`（能量罐）=0、`$687B/$687C`（雕像状态）=0：**从头到尾只有 morph ball，没有导弹、没有能量罐、没有 Boss 击杀**。这不是 100% 路线会出现的状态组合。

### 3.4 影片在「重放停在标题」的那 17186 帧里到底在做什么

`movies/lordtom-metroid-100p.inputlog` 的 p1 列，索引 5267–22449：

| 统计 | 值 |
|---|---|
| 帧数 | 17183 |
| 非零输入帧 | 16547 |
| A（0x80）按下帧 | 1961 |
| B（0x40）按下帧 | 169 |
| Start（0x10）按下帧 | 1（就在 22449） |
| Up（0x08）按下帧 | 199 |
| 不同取值 | 29 |

⇒ 这段在影片里是**持续操作的游戏段**（方向、跳跃、射击齐全），不是停在密码屏能产生的输入形态；而重放在同一段一直停在 `Main4`，这些按键被白白吃掉。这是「重放已经偏离影片」的直接说明（B：输入形态推断；A：帧计数）。

## 4 已钉死的两条机制

### 4.1 oracle 无法驱动端口 2（A）

`tools/scenario_capture.lua:1103-1119`：

```lua
local okIn, errIn = pcall(emu.setInput, btn, 0)
...
-- 【2026-11-23 定谳：Mesen 腿无法驱动端口 2】实测 emu.setInput(btn2,1)/(btn2,2)/
-- (btn2,3) 三式全部无效，只有 controller 0 生效……
```

- 代码内 `setInput` 恒落端口 0，端口 1（P2）的输入被忽略，只在首次打印 `WARN 2P`。
- 实测 `probe158p2`：f22440–22470，影片 p2=0x88，`Joy2Status($0015)` 恒 0。
- 影片 p2 非零帧只有 11 个，全部 `10 88 00`（P1=Start，P2=A+UP）：**22450, 45740, 64584, 68935, 77268, 78025, 91033, 91789, 97496, 100475, 105808**（inputlog 1 基行号）。
- ROM 的 pause 入口 `PauseMode 07:C9B1` 要求 `Joy2Status & (A|UP)` 同时按下且 `EndTimer+1==0`；P2 恒 0 ⇒ 这 11 次 reset 一次都没发生。

⇒ 即使早期不死，影片的 11 次 reset 也全部落空，结局段不可能按影片走完。这是「未到结局」的**充分原因之一**。

### 4.2 输入注入相对 inputlog 有固定 2 帧滞后（A）

`probe158joy`（boot→2000，watch `$0014/$0015`）：对每个采样帧 f，比较 `Joy1Status` 与 inputlog p1 的不同索引偏移：

| 偏移（watch[f] vs p1[f-k]） | k=-3 | k=-2 | k=-1 | k=0 | k=+1 | k=+2 | k=+3 |
|---|---|---|---|---|---|---|---|
| mismatch / 可比帧 | 86/1967 | 80/1967 | 72/1967 | 63/1967 | 44/1967 | **0/1966** | 41/1966 |

⇒ `Joy1Status[f] == inputlog.p1[f-2]` 对全部可比帧成立；输入的生效相对 inputlog 索引晚 2 帧（inputlog 第 9 行 = 索引 8 的 Start，在 watch f10 才出现）。`Joy2Status` 全程 0。

### 4.3 但单一位移不是全部根因（A，否证）

构造 4 份平移输入（`/tmp/in158shift1.inputlog`、`shift2`：整体提前 1/2 帧；`late1`、`late2`：整体延后 1/2 帧；尾部/头部补 `00 00 00`），各从 boot 跑 8000 帧。下表两种判据都列全，避免把「死亡计时」与「进 Game Over」混在一列：

| 变体 | 输入平移量 | 死亡计时 Main9 首帧（f>1000） | PrepareGameOver Main4 首帧 |
|---|---|---|---|
| 原版 | 0 | 5233 | **5266** |
| shift1 | 提前 1 帧 | 3540 | **3577** |
| shift2 | 提前 2 帧 | 4926 | **4957** |
| late1 | 延后 1 帧 | 5054 | **5089** |
| late2 | 延后 2 帧 | 4938 | **4971** |

口径说明：Main9 在本跑里也会被道具/迷你 Boss 延时占用（原版 f686、shift1 f684、late2 f688 各有一次），所以「死亡计时 Main9」取 `f>1000` 后首次进入 Main9；Main4 是唯一无歧义的死亡终点。五个变体**都进入 Main4**，死亡没有被任何平移避免。

⇒ 死亡帧随平移变化，但**没有任何平移能避免死亡**。输入时序是敏感因素，不是根因本身；根因还在更上游（FCEUX 9816 的滞后帧/CPU-PPU 相位，或影片依赖的输入消费时序）。

## 5 候选排除

| 候选 | 结论 | 证据 |
|---|---|---|
| 影片与 ROM 不匹配 | 排除 | FM2 `romChecksum` 解码 = ROM 无头 MD5 `b2d2d9ed…`，逐字节吻合 |
| 输入位序/镜像错误 | 排除（对 P1） | 转换器 `tools/movie_import.py:48-70`：`BTN_ORDER_TEXT="RLDUTSBA"` 与 `BTN_BIT{Right:0…A:7}` 按位对应；实测 f8 的 `T`（Start）在 f28 正常开局；索引 5260 附近连续 `0x01`（Right）、随后 `0x81`（Right+A），与影片动作一致 |
| 首帧 reset（cmd=01）语义 | 未排除（C） | `provenance.reset_frames=[0]`；本卡无 tools/ 写面，未做「去掉首帧 reset」对照跑；已列入升 A 待办 |
| P2 reset 缺失是早期死亡的原因 | 排除 | 影片所有 P2 事件都在 f22450 之后；0–5266 期间 p2 恒 0，早期死亡与 P2 无关 |
| 单纯整体位移 | 排除 | §4.3 四种平移全部死亡 |
| FCEUX9816 专有行为（滞后帧/时序） | 未排除（U） | 无 FCEUX 逐帧真值；本机 FCEUX 2.5.0 启动 abort，写面也不含 tools/ |

## 6 首个「本应不同」的帧：能定到哪

- **下界**：f1574 在正常游戏内（`$1D=0,$1E=3`，敌槽 0 为 Crawler，与 #148 一致），影片此时也在同一区域 ⇒ 尚未出现可外部判定的差异。
- **上界**：f5266 重放进入 Game Over；影片同一段输入是连续操作（§3.4），100% 影片不可能在此死掉。
- ⇒ 首个分歧帧 ∈ **(1574, 5266]**，级别 B（下界 f1574 来自 #148 的 A 级观测，上界 f5266 来自本卡 A 级观测；夹出区间本身属 B，精确帧不可判定）。
- 要升 A：需要 FCEUX 9816（或等价核）对同一影片重放到 ≥5300 帧的逐帧 `$1D/$1E/$0106/$0014` 真值，或按编码视频做关键帧截图二分。两者都超出本卡写面/环境。

## 7 为什么「到不了结局」是这两条机制叠加

1. 早期（≤5266）重放已经和影片分叉，Samus 死亡 → 密码屏；从这一刻起影片后续输入全部打在一个不动的画面上。
2. f22450 影片第 1 次 up-A reset 因 P2 不可驱动而丢失；同一帧的 P1 Start 反而在密码屏开了新档（gear 只有 morph ball），进度归零。
3. 之后 6 次 checkpoint 采样里只在 f70000–100000 出现过一段游戏（GameMode0/Main3），其余全在标题轴；f110000 起又回标题，直到末帧。
4. 因此末帧 `EndingType=0 / AtEnding=0 / IsCredits=0` 是必然结果，不是「差一点」：重放从未接近结局。

## 8 复跑命令

```bash
# 8.1 影片身份
sha256sum movies/lordtom-metroid-100p.fm2
python3 -c "import json;d=json.load(open('movies/lordtom-metroid-100p.provenance.json'));print(d['sha256'],d['frames'],d['core'])"
python3 -c "import base64;print(base64.b64decode('stLZ7Wiz5eDSkFPqUlvTfA==').hex())"   # b2d2d9ed68b3e5e0d29053ea525bd37c

# 8.2 输入行数与 P2 事件
grep -vc '^#' movies/lordtom-metroid-100p.inputlog                     # 120540
awk '/^#/{next}{n++; if($2!="00") print n": "$0}' movies/lordtom-metroid-100p.inputlog   # 11 行

# 8.3 boot→22600 的轨迹（GameMode/Main/Joy2）
python3 tools/scenario_run.py run /tmp/probe158p2.txt
python3 - <<'PY'
import json
rows=[json.loads(l) for l in open('analysis/traces/probe158p2.frames.jsonl')]
last=None
for d in rows:
    k=(d['w']['GameMode'],d['w']['MainRoutine'])
    if k!=last: print(d['f'],k); last=k
PY

# 8.4 输入相位（0 mismatch 的那一行）
python3 tools/scenario_run.py run /tmp/probe158joy.txt
python3 - <<'PY'
import json
rows={json.loads(l)['f']:json.loads(l)['w'] for l in open('analysis/traces/probe158joy.frames.jsonl')}
p1=[int(l.split()[0],16) for l in open('movies/lordtom-metroid-100p.inputlog') if l.strip() and not l.startswith('#')]
for k in range(-3,4):
    bad=tot=0
    for f,w in rows.items():
        i=f-k
        if 0<=i<len(p1):
            tot+=1; bad+=w['Joy1Status']!=p1[i]
    print(k,bad,tot)
PY

# 8.5 checkpoint 轨迹表
python3 - <<'PY'
import json,glob,os
for p in sorted(glob.glob('analysis/tas-100/checkpoints/cp-*.json'),key=lambda x:int(os.path.basename(x)[3:-5])):
    d=json.load(open(p)); ram=bytes.fromhex(d['ram']); w=bytes.fromhex(d['wram'])
    print(os.path.basename(p), ram[0x1d], ram[0x1e], hex(w[0x6878-0x6000]), w[0x6879-0x6000], w[0x687d-0x6000])
PY
```

## 9 证据分级与边界

| 级 | 内容 |
|---|---|
| A | FM2 与 ROM 身份匹配（无头 MD5）；11 次 P2 事件与 `setInput` 端口限制源码；`Joy1Status[f]=p1[f-2]` 0/1966；5 种位移的 Game Over 帧；末帧/13 个 checkpoint 的门轴与 gear 读数；`$1D/$1E/$6878/$6879` 写点 pc |
| B | 首个分歧帧区间 (1574, 5266]；「影片在 5266 后仍正常游玩」由输入形态推断 |
| C/U | 首帧 reset 语义；FCEUX9816 滞后帧/时序是否是早期死亡直接原因；精确首个分歧帧 |

**本片不做**：不修改 `tools/`、`oracle/`、`crates/`；不提出修复方案（修复另开卡）；不把「P2 不可驱动」当成全部根因（它只解释 f22450 之后的崩溃，早期死亡仍未定界）。
