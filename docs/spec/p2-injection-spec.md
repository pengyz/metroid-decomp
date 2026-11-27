# P2 注入与首帧 reset 语义规格

> 任务 #160。补 #158（`docs/findings/tas-movie-drift.md`）留下的两个未排除项：
> 「FCEUX 影片的端口 2 输入为什么在 Mesen 腿上消失」与「FM2 首帧 soft reset 在 Mesen 怎么对应」。
> 结论全部来自本机实测或可复现的 ROM/FCEUX 文档，不采信注释里的历史定谳。

## 0. 结论

| # | 结论 | 级别 |
|---|---|---|
| 1 | Mesen2 2.1.1 的 Lua API 可以驱动 NES 端口 2，但必须同时满足：run 级 `Nes.Port2.Type=NesController`，且 `emu.setInput(btn2, 0, 1)`（`port=0`、`subPort=1`）。 | A |
| 2 | `emu.setInput(btn2, 1)` 与 `emu.setInput(btn2, 2)` 都落到端口 1（`Joy1Status` 变化、`Joy2Status` 保持 0），这是 #158「Mesen 无法驱动端口 2」的实际成因：参数写错 + 端口类型没配，不是模拟器缺能力。 | A |
| 3 | 影片的 p2 字节 `0x88` = **A+UP**。ROM 的 `PauseMode` 正是读 `Joy2Status & (A|UP)`；但进入 `PauseMode` 还需要同帧/先前的 P1 START 边沿（`GoMainRoutine` 的 `Joy1Change & START`）。 | A |
| 4 | 实测合成用例：`MainRoutine=3 (GameEngine)` 时同帧 P1 START + P2 A+UP，`MainRoutine` 当帧变 6（`GoPassword`），9 帧后 `GameMode=1` 进入密码屏。 | A |
| 5 | FM2 首行 `|1|...` 的 `1` 是 **Soft Reset（帧起点执行）**；FCEUX 影片从 power-on 开始，除非带 savestate。 | A（FCEUX 官方格式文档） |
| 6 | Mesen 的 `emu.reset()` 只能在回调里调用（顶层调用报 `This function cannot be called outside a callback`）。在第一帧 `inputPolled` 注入 soft reset，f100 时全 RAM 与不注入相差 **10 字节**（`$29`/`$2D-$2F`/`$01FE`/`$0640-$0643`/`$066A`，均为计时器与音乐引擎相位），因此不能把「首帧 reset」当成无操作。 | A |
| 7 | 本仓 oracle 当前按 power-on 启动、不做首帧 soft reset。对这条 FM2 的推荐口径：**保持 power-on，不注入 Lua reset**（见 §5 的取舍与偏差登记），除非以后把 reset 做进仿真器启动参数。 | B（取舍） |

## 1. 旧定谳与更正

`tools/scenario_capture.lua` 旧注释（2026-11-23 定谳）写：

> 实测 `emu.setInput(btn2,1)/ (btn2,2)/ (btn2,1,0)` 三种写法全部落到端口 1……把 settings.json 的 `Nes.Port2.Type` 由 None 改 NesController、`AutoConfigureInput=false` 亦不变（内置文档称第二参为 port，行为不符）。

更正（2026-11-27，本卡实测）：

- 「三种写法全部落端口 1」只覆盖了 `port=1/2`。**没有试过 `port=0, subPort=1`**；这一种才是端口 2。
- 「改 Port2.Type 亦不变」是在 `port` 参数仍写错的前提下测的；两者必须同时满足。
- 因此旧定谳的事实层（旧写法无效）成立，机制层（Mesen 不支持端口 2）**不成立**，本卡按 A 级证据推翻机制层。

## 2. 输入位序（A 级）

### 2.1 FM2 文本列序

FCEUX 官方 `.fm2` 文档（https://fceux.com/web/help/fm2.html，2026-11-27 抓取）：

- 手柄列由 8 个字符组成，约定列序是 `RLDUTSBA`（Right, Left, Down, Up, sTart, Select, B, A）。
- 文本格式下「第 i 列 = bit i」只对 FM2 成立；BK2 的列序由 `Input Log.txt` 声明，不能套用。
- `commands` 字段：`1 = Soft Reset`、`2 = Hard Reset (Power)`、`4/8/16` 为 FDS/VS 专用。

本仓转换器 `tools/movie_import.py:44-65` 的 `BTN_BIT` 与此一致（Right=bit0 … A=bit7），所以 inputlog 的 p2 字节 `0x88` = bit7(A)+bit3(Up)。

### 2.2 ROM 侧位定义

`refs/m1disasm/SRC/hardware.asm:92,96`：

```
BUTTON_UP = %00001000
BUTTON_A  = %10000000
```

⇒ `Joy2Status=0x88` 正是 A+UP。ROM 读取端口 2 的唯一消费点：

`refs/m1disasm/SRC/prg7_engine.asm:2138-2160`（`PauseMode ; 07:C9B1`）：

```
lda Joy2Status
and #BUTTON_A | BUTTON_UP
eor #BUTTON_A | BUTTON_UP
bne @RTS
ldy EndTimer+1
iny
bne @RTS
sta GamePaused
inc MainRoutine          ; → GoPassword
```

`EndTimer` 地址 `$010A`（低）/`$010B`（高），见 `constants_ram.asm:834-835`；`iny` 后为 0 等价 `$010B==0xFF`。

### 2.3 进入 PauseMode 的前提

`GoMainRoutine ; 07:C114`（`prg7_engine.asm:301-340`）在 `GameMode==0` 时检查：

```
lda Joy1Change
and #BUTTON_START
beq @endIf_B
lda MainRoutine
cmp #_id_GameEngine
beq @else_C          ; 正在玩 → MainRoutine=PauseMode
...
lda #_id_PauseMode
sta MainRoutine
```

所以影片在 p2 事件帧同时写 `p1=0x10(Start)`、`p2=0x88(A+UP)` 不是冗余：START 负责切到 `PauseMode`，A+UP 在 `PauseMode` 里再切 `GoPassword`。只喂 P2 不会进密码屏。

### 2.4 影片 11 次 p2 事件的逐位解释

影片里 p2 非零只有 11 帧，全部是同一字节 `0x88`，且同帧 P1 都是 `0x10`（inputlog 记录）：

| 字段 | 值 | 列序/位 | 含义 |
|---|---|---|---|
| port0（P1） | `0x10` | bit4=Start（RLDUTSBA） | 按下 START，`GoMainRoutine` 切到 `PauseMode` |
| port1（P2） | `0x88` | bit7=A、bit3=Up（RLDUTSBA） | 按住 A+UP，`PauseMode` 判定 |
| port2 | `0x00` | — | 无扩展口输入 |

帧号（0-based 索引，inputlog 行号 −1）：22450 / 45740 / 64584 / 68935 / 77268 / 78025 / 91033 / 91789 / 97496 / 100475 / 105808。
这解释了为什么只喂 P2、不喂 P1 START 时不会进密码屏：缺前半步。

### 2.5 判据：A+UP 被消费的完整前提（#163 补，A 级）

「`Joy2Status=0x88`」只是**必要条件**，不能单独用来判「A+UP 生效」。完整链条：

| 步 | 位置 | 条件 | 效果 |
|---|---|---|---|
| 1 | `GoMainRoutine ; 07:C114` | `Joy1Change & START` 且**当帧** `MainRoutine==3 (GameEngine)` | `MainRoutine` → **5 (PauseMode)** |
| 2 | `PauseMode ; 07:C9B1` | **当帧** `MainRoutine==5`，且 `Joy2Status & (A|UP) == (A|UP)`，且 `EndTimer+1($010B)==0xFF` | `inc MainRoutine` → **6 (GoPassword)** |
| 3 | 后续帧 | `MainRoutine==6` 且 `GameMode` 变 1 | 密码屏渲染 |

⇒ 判据两条，缺一不可：

- **注入命中**：`$0015` 在事件帧后 1–2 帧内出现 `0x88`（读取相位，见 §4.1）。
- **被消费**：命中帧**前一帧** `MainRoutine==3`，命中帧 `MainRoutine` 已到 6（或 1–2 帧内变 6），且 +3 帧 `GameMode` 变 1。
- **被丢弃（不是缺陷）**：命中帧 `MainRoutine ∉ {3,6}`（如 4 = PrepareGameOver、1/2/8 = 标题/Intro 流程，或 `GameMode=1` 的 title/password 面）时 A+UP 不产生效果。
- **采样相位（机制层描述，不作判据）**：ROM 内 `PauseMode` 的 `inc` 使 3→5→6 在**同一帧**完成；trace 在「帧执行后」采样，整片 **0 帧**能观察到 `MainRoutine==5`。因此判据必须是「前帧 3 / 命中帧 6」，不能写「命中帧 ==5」——后者会把真实消费误判成未消费（#163 实测 3 次消费全属此形，见 `docs/findings/p2-full-movie.md`）。

反例（本仓实测）：整片回放第 1 次命中 f22452 时 `MainRoutine=1`（前帧 4、`GameMode=1`），A+UP 被丢弃、不进 6（`docs/findings/p2-injection-result.md §5`）；合成用例在 `MainRoutine=3` 时同帧 START+A+UP → 下一帧 6（§4）。

## 3. Mesen 侧 API（A 级）

### 3.1 内嵌文档

`strings tools/mesen2/Mesen` 中的 API 定义（原文）：

```
"name": "setInput"
"parameters": [
  {"name":"input","type":"Table",...},
  {"name":"port","type":"Int","description":"Port number"},
  {"name":"subPort","type":"Int","description":"Subport number - this is used for multitap-like adapters.","defaultValue":"0"}
]
```

⇒ 签名 `emu.setInput(input, port, subPort)`，第三个参数是本卡的关键。

### 3.2 隔离域 settings

`tools/scenario_run.py:950-975` 每个 run 从模板复制 `settings.json` 到独立 XDG 域；模板里：

```
Nes.Port1.Type = "NesController"
Nes.Port2.Type = "None"
```

端口 2 默认没接手柄。只改 Lua 参数、不改这一项，端口 2 仍读不到键。

### 3.3 实测矩阵

统一用 300 帧 boot、f100 起注入 A+UP 两帧（`analysis/traces/probe160*.frames.jsonl`）：

| 用例 | Port2.Type | 调用 | f100 `Joy1Status` | f100 `Joy2Status` | 判定 |
|---|---|---|---|---|---|
| `probe160p2e` | NesController | `setInput(btn2,1)` | `0x88` | `0x00` | 落端口 1 |
| `probe160p2f` | NesController | `setInput(btn2,2)` | `0x88` | `0x00` | 落端口 1 |
| `probe160p2g` | NesController | `setInput(btn2,0,1)` | `0x00` | **`0x88`** | ✅ 端口 2 |
| `probe160p2d` | NesController | `setInput(btn2,1)`（换 name） | `0x88`（**推断**，该 trace 只 watch 了 Joy2Status） | `0x00` | 复现（Joy1 列未实测） |
| 旧 `probe160p2` | None | `setInput(btn2,1)` | 0 | 0 | 旧路径 |

> 证据口径：`probe160p2d` 的场景只 watch 了 `Joy2Status`/`GameMode`/`MainRoutine`，没有 watch `Joy1Status`；
> 表中它的 Joy1 值是按 p2e 同型调用推断，不是该 trace 的观测。其余三行的 Joy1/Joy2 都是当帧实录。

`probe160p2e` 同时验证 P1 通道：`emu.setInput({a=true},0)` 在 f112 得到 `Joy1Status=0x80`，说明不是回调没触发。

### 3.4 最小改动（落地规格）

任务卡指出的旧段是 `tools/scenario_capture.lua:1103-1119`（2P 分支 + `pcall(emu.setInput, btn2, 1)`）；实际生成脚本里对应约 `:1109-1126`（含注释），替换区间以该分支为准：

```lua
-- 旧：if joy2 ~= 0 and not warnedJoy2 then log("WARN 2P ...")；不喂
if joy2 ~= 0 then
  local btn2 = {}
  for b, bit in pairs(btnBits) do
    if math.floor(joy2 / bit) % 2 == 1 then btn2[b] = true end
  end
  local ok2, err2 = pcall(emu.setInput, btn2, 0, 1)  -- port=0, subPort=1
  if not ok2 then log("setInput2 FAILED: " .. tostring(err2)) end
end
```

并删除「Mesen 腿无法驱动端口 2」的 warning/`require_joy2` 报错分支。

run 级 settings（`tools/scenario_run.py` 的 `prepare_run_dirs` 复制模板后）：

```python
j = json.load(open(settings, encoding="utf-8-sig"))
j["Nes"]["Port2"]["Type"] = "NesController"
json.dump(j, open(settings, "w", encoding="utf-8"), ensure_ascii=False, indent=2)
```

影响面：只对声明了 p2 的用例改变输入。当前矩阵（171/1）里 p2 非零的用例只有整片 TAS 回放，`run-all` 的短用例 p2 全 0，不应改变现有 171 个 match；实现后需重跑 `l4_diff_run.py run-all` 确认。

## 4. PauseMode 合成验证（A 级）

用例 `probe160pause4`：boot 带影片 inputlog（f8 START 进游戏），在 **f500-501** 覆盖 P1 START + P2 A+UP。

`analysis/traces/probe160pause4.frames.jsonl` 状态转移：

```
1   (GameMode=1, MainRoutine=0)
28  (0, 2)
29  (0, 8)            ; 影片自己的开场序列
466 (0, 3)            ; MainRoutine=3 GameEngine
501 (0, 6)  j1=0x10 j2=0x88   ; 同帧：START→PauseMode(5)，PauseMode→GoPassword(6)
510 (1, 6)            ; GameMode=1，TitleRoutine=6 密码屏
```

`EndTimer=$010A/$010B=0xFF/0xFF`（f118-132 实测），满足 `$010B==0xFF`。

成对预测（否证判据）：

- 若 P2 注入成功且处于 `MainRoutine==3`，同帧 START+A+UP 后 `MainRoutine` 必须变 6，9 帧左右 `GameMode` 变 1；否则先查 `Joy2Status` 是否当帧为 `0x88`，再查 `MainRoutine` 是否为 3。
- 若只喂 A+UP 不喂 START，`MainRoutine` 保持 3，密码屏不出现（本卡实测路径已含此前提）。

### 4.1 否证侧：正确注入 + 已在标题轴时不进密码屏

同一套正确注入（Port2=NesController、`setInput(btn2,0,1)`）从 `cp-020000` 续跑到 f22450 的实测
（`analysis/traces/probe160reset.frames.jsonl`）：

```
f22450  Joy2Status=0     GameMode=1  MainRoutine=4
f22451  Joy2Status=136   GameMode=1  MainRoutine=4    ; 影片 p2 事件在 22450，ROM 读到晚 1 帧
f22453  Joy2Status=0     GameMode=1  MainRoutine=1
f22461  Joy2Status=0     GameMode=0  MainRoutine=2
f22462  Joy2Status=0     GameMode=0  MainRoutine=8    Timer3=44
```

`CreditPageNumber` 全程 0。原因不是 P2 没喂进去，而是该重放此时已在 `MainRoutine=4`（标题/密码轴），
不是 `PauseMode` 要求的 `MainRoutine=3 (GameEngine)`；`GoMainRoutine` 的 START 分支因此走不到 `PauseMode`。
这个用例同时给出「读取相位 +1 帧」的实测：inputlog 帧 22450 的 p2 字节，ROM 在 f22451 的 `Joy2Status` 才看到。

⇒ 成对预测的完整形式：**P2 注入正确 + 重放已与影片同步到 GameEngine** 才应进密码屏；
只满足前者时表现为「Joy2 命中但 MainRoutine 不切 6」。两种结果都可判定，不再混为「P2 无效」。

## 5. 首帧 reset 语义

### 5.1 FCEUX 侧

- `.fm2` 文档：`commands` 的 bit0 = Soft Reset，且「All movies start from power-on, unless a savestate is present」。
- 本片第一行 `|1|........|........||` ⇒ **power-on 后、第 0 帧开始前执行一次 soft reset**。
- NES soft reset：CPU 从 reset 向量重启，RAM 内容保留（不是 power-on 的冷启动）；游戏初始化代码自行清/设所需变量。
- 对 `$4016` 的影响：soft reset 发生在第 0 帧第一条 CPU 指令之前，不改变该帧手柄锁存/移位的时序；影片第 0 帧记录的是 reset 之后、该帧第一次 `$4016` 读之前的按键状态，因此 reset 与输入注入不冲突（A：FCEUX 文档「valid at the start of the frame」+ 本仓读取时序；B：未在 FCEUX 进程内直测）。

### 5.2 Mesen 侧实测

| 实验 | 做法 | f100 与 power-on 基线 RAM 差异 |
|---|---|---|
| `probe160rst` | 不注入 reset（基线） | 0 |
| `probe160rst2` | 第一帧 `inputPolled` 调 `emu.reset()` | **10 字节** |
| `probe160top` | 顶层调 `emu.reset()` | 0（调用失败：`This function cannot be called outside a callback`） |

10 字节及符号：

| 地址 | 基线 → reset | 符号/含义 |
|---|---|---|
| `$0029` | `05 → 06` | `TimerDelay`（`UpdateTimer ; 07:C266`，每帧 dec，0 后回 `$09`） |
| `$002D-$002F` | `5F 58 40 → 5E 3F E1` | `Timer1..Timer3` 计数（同 routine，x 索引递减） |
| `$01FE` | `CB → D0` | 栈页残留字节 |
| `$0640-$0643` | `10 10 02 10 → 11 11 03 11` | `MusicSQ1/2/Tri/NoiseInstrDelay`（`constants_ram.asm:1076-1079`） |
| `$066A` | `0E → 0D` | `MusicSQ1VolumeIndex`（`constants_ram.asm:1120`） |

结论：Lua 注入的 reset 发生在第一帧 NMI 内，比 FCEUX 的「帧 0 前」晚一帧，导致计时器/音乐引擎相位整体偏 1 帧。它不是无操作，也不是等价替换。

### 5.3 推荐口径

1. **默认**：oracle 保持 power-on，不注入 Lua reset。理由：FCEUX 的 soft reset 发生在帧 0 前，Lua 无法在那个时点调用；强行注入会引入 1 帧计时器/音乐相位差，比不注入更远离参考。
2. 若将来要让 Mesen 严格复刻「power-on + soft reset」，必须把 reset 做进**仿真器启动参数/宿主**（在加载 ROM 后、第一帧前调用核心 reset），不是 Lua 补丁；这是一个独立工具卡。
3. 在 manifest/结局判据里显式记录 `reset_semantics: "power_on_only"`（当前）与 `movie_reset_frames: [0]`，避免验收方误以为两侧同口径。

## 6. 与 #158 的关系

- #158 的「P2 被忽略」定界仍成立（旧注入确实无效），但根因要改写：**参数与端口类型未配对**，不是 Mesen 缺 API。
- #158 的「影片停在标题轴」不是 P2 单因：正确 P2 只能解决 11 次密码屏切换；首分歧（f5266 Game Over）在此前已发生。P2 修复后仍需先修 f1574 起的输入/逻辑分歧，才谈得上整片到结局。
- 本卡不修改 `tools/`（写面只有本文件）；§3.4 是落地规格，交实现卡执行。

## 7. 复跑命令

```bash
# 1) API 签名（A 级原文）
strings tools/mesen2/Mesen | grep -A8 '"name": "setInput"'

# 2) 端口 2 注入（需要 run 级 settings 改 Port2.Type，见 tools/scenario_run.py:950）
python3 - <<'PY'
# 见 §3.3 用例驱动；scenario 为 300 帧 boot，f100 注入 A+UP 两帧
PY
python3 tools/scenario_run.py run /tmp/probe160p2g.txt

# 3) PauseMode 合成验证
python3 tools/scenario_run.py run /tmp/probe160pause4.txt
python3 - <<'PY'
import json
for l in open('analysis/traces/probe160pause4.frames.jsonl'):
    print(json.loads(l))
PY

# 4) reset 差异
python3 tools/scenario_run.py run /tmp/probe160rst.txt      # 基线
python3 tools/scenario_run.py run /tmp/probe160rst2.txt     # 首帧 inputPolled 注入 reset
python3 - <<'PY'
def load(p): return bytes.fromhex(open(p).read().strip())
a=load('analysis/traces/probe160rst_f00100_a.ram.hex')
b=load('analysis/traces/probe160rst2_f00100_a.ram.hex')
print([(hex(i),a[i],b[i]) for i in range(len(a)) if a[i]!=b[i]])
PY
```

## 8. 边界与未覆盖

- 未在真实 FCEUX 进程里做对照（本机 FCEUX 2.5.0 启动 abort），FCEUX 侧结论来自官方格式文档与 ROM 语义，级别 A（文档）/B（reset 对 RAM 的具体影响只在 Mesen 侧实测）。
- 未做整片重放到结局；P2 修复只是必要条件之一。
- `Nes.Port2.Type` 的模板修改应由 `tools/scenario_run.py` 实现并纳入 run manifest（当前实验是 run 级手改）。
- 未测 fourscore/扩展端口等其它 subPort 组合。
