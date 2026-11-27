# SuperMetroidDecomp 验证体系研究（外部仓库，只读）

状态：取证完成（2026-11-27）
范围：`https://github.com/MrJackSpade/SuperMetroidDecomp` 的**验证体系**，回答「它如何证明重实现与原卡带一致」，
并挑出可直接搬到「NES Metroid → Rust」的机制。不评价它的游戏还原度本身。

复现锚点（A 级）：

```text
git clone --depth 1 https://github.com/MrJackSpade/SuperMetroidDecomp analysis/ext/SuperMetroidDecomp
git -C analysis/ext/SuperMetroidDecomp log -1 --format='%H %cs %s'
17630652aeee917f87bf043bd6bdf0bb70ea9b0e 2026-11-26 A suit just collected is not seen on her until the light that puts it on shows it, on its 66th update.
```

`analysis/` 不入库；本文所有结论都指向克隆里的 `文件:行`，不用 README 宣传语代替证据。

---

## 0. 五个问题的短答

| 问题 | 答案 | 关键证据 |
|---|---|---|
| 它是什么 | C#（.NET 10）把 Super Metroid 的原程序翻成可读代码；15 个工程（6 库/1 应用/4 工具/4 验证），自带资源导入；**BYO-ROM**，只支持 J/U NTSC v1.0（SHA-256 `12b77c…ca72`） | `csharp/SuperMetroid.slnx:1-27`、`csharp/ROM-SETUP.md:8-12`、README:32-37 |
| 可玩性怎么验 | 一条「没有参数就跑全套」的验证可执行 + **5 部已提交影片的逐更新回放**（另有桌面宿主回放、渲染/快照审计）；CI **不跑**这些回放，只在发版工作流里跑 ROM-free 导入校验与资源审计 | `csharp/src/SuperMetroid.Verification/Harness/FullRunSuitesVerification.cs:541-545`、`.github/workflows/release.yml:45-47` |
| 是否用 TAS | 用。SMV（Snes9x）+ lsnes movie；Snes9x 1.60 打桩采集「实际消费的输入」 | `csharp/test-support/MovieReplay/ReplayMovie.cs:49-51`、`tools/smv-native-capture/README.md:3-14` |
| 相位怎么对齐 | **以「更新（update）」为单位**，不以视频帧为单位：采集器在控制器读入口/返回打点，转换器把每个更新映射回源视频帧，单控制器掩码表示不了就报错 | `docs/smv-gameplay-parity.md:28-72`、`tools/smv-native-capture/README.md:44-55` |
| 掉帧/卡顿 | **不模拟硬件 lag**，明确消除；被证实的纯硬件停顿按规则折进外层更新（规则逐条记录在 manifest 版本里），比较的是「更新序列 + 实际消费的输入」而非墙钟/像素 | `docs/smv-gameplay-parity.md:1-5,74-121`、`docs/manifesto.md:29` |

一个必须先说的口径差：README 顶层写「fully playable from beginning to end」（README:30、README:105），
而 `csharp/README.md:41-58` 的「continuously playable C# path」只列到「awakened Parlor」，并自述
「This is the current continuous-play boundary, not a claim that later rooms are playable in sequence」。
两者在同一个 HEAD 上不一致（前者是宣传口径，后者是逐段可玩边界）。引用它的「可玩」时必须带文件行号。

---

## 1. 仓库身份与结构

| 项 | 值 | 证据 |
|---|---|---|
| HEAD | `17630652…`，2026-11-26 | 上面 clone 命令的输出 |
| 语言/运行时 | C#，`.NET 10`，警告当错误 | `csharp/README.md:5-6` |
| 工程数 | 15（`SuperMetroid.slnx`）；Android 版另有 `Full.slnx` 16 工程 | `csharp/README.md:8-10`、`csharp/SuperMetroid.slnx:1-27` |
| 验证相关工程 | `SuperMetroid.Verification`、`IntegrationVerification`、`RenderVerification`、`DesktopVerification` | `csharp/SuperMetroid.slnx:17-22` |
| ROM | 用户自备 J/U NTSC v1.0（3 MiB，可带 512 B 头），SHA-256 `12b77c4bc9c1832cee8881244659065ee1d84c70c3d29e6eaf92e6798cc2ca72` | `csharp/ROM-SETUP.md:8-12` |
| 资源 | 首次安装从 ROM 抽 PNG/JSON/WAV（112 个 PCM），仓库不含 ROM 或抽取资源 | `csharp/ROM-SETUP.md:1-12`、README:34-37 |
| 参考 | InsaneFirebat 反汇编（钉 commit）、snesrev 原生 C 重建（钉 commit）、Patrick Johnston bank 参考 | README:120-126 |
| 外部依赖钉法 | 反汇编与 C 重建都写死 commit；本仓库自身不 vendored 参考源码 | README:122-124 |

---

## 2. 可玩性怎么验

### 2.1 一个验证可执行，无参数跑全套

`SuperMetroid.Verification` 是普通控制台程序（不是 xUnit），无参数即 `RunFullSuite()`；
它有一套注册表，其中 5 条就是整部影片回放：

```text
csharp/src/SuperMetroid.Verification/Harness/FullRunSuitesVerification.cs:541-545
new(nameof(VerifyRidleyFullMovie), …"replay-traces/ridley")
new(nameof(VerifyMotherBrainGlitchMovie), …"replay-traces/mother-brain-glitch")
new(nameof(VerifyLowPercentPlaythroughMovie), …"replay-traces/low-13-percent")
new(nameof(VerifyFullPlaythroughMovie), …"replay-traces/full-100-percent")
new(nameof(VerifyLowcPlaythroughMovie), …"replay-traces/lowc")
```

每个回放也可以单独跑，命令由 `[VerificationCommand]` 注册（`FullMovieReplayVerification.cs:36-108`）：

```text
dotnet run --project csharp/src/SuperMetroid.Verification -c Release -- --full-playthrough-movie csharp/test-fixtures/replay-traces/full-100-percent
dotnet run --project csharp/src/SuperMetroid.Verification -c Release -- --lsmv-playthrough-movie csharp/test-fixtures/replay-traces/low-13-percent
dotnet run --project csharp/src/SuperMetroid.Verification -c Release -- --mother-brain-glitch-movie csharp/test-fixtures/replay-traces/mother-brain-glitch
dotnet run --project csharp/src/SuperMetroid.Verification -c Release -- --lowc-playthrough-movie csharp/test-fixtures/replay-traces/lowc
```

`--trace-from <update>` 是诊断开关：从该更新起逐字段打印 port/native，但**比较与失败判据不变**
（`ConvertedMovieSession.cs:59-65`）。

### 2.2 已提交的紧凑轨迹（不存全量）

全量捕获是「每更新一份 128 KiB WRAM」，会到 GB 级，因此仓库只提交紧凑轨迹，全量用完即删
（`docs/smv-gameplay-parity.md:123-133`）。紧凑轨迹=初始状态全量 + 逐更新 XOR 差分 + 固定比较布局：

- `updates.json.gz`：转换器的更新清单，逐字节保留。
- `initial.wram.gz`：`initialRecord` 的完整 WRAM（唯一一次初始状态导入用）。
- `expected.bin.gz`：按捕获顺序的每条记录，前两个小端 32 位头（源帧、边界 PC）+ 布局内的 WRAM 段，
  与前一条记录 XOR（第一条与零异或），所以未变字节为 0、可压。
- `compact-manifest.json`：格式 `super-metroid-compact-replay-trace-v1`、布局名与哈希、记录数、
  影片 SHA-256、捕获的 `checkpointsSha256`、每个文件的 SHA-256。

实测（本机）：

```text
du -sh csharp/test-fixtures/replay-traces/*
20M  full-100-percent   records 428391
7.2M low-13-percent     records 147799
8.4M lowc               records 184432
380K mother-brain-glitch records 7365
3.1M ridley              records 10759 (layout ridley-showcase)
18M  samus-drunk         records 494818 (未注册进上面 5 条套件)
```

### 2.3 比较面是「单一真源 + 越界即炸」

`ReplayTraceMemoryCatalog` 是「哪些原生 WRAM 字节会读」的唯一真源；读布局外的地址会带地址抛错，
扩比较面必须改 catalog 并重生成轨迹（`csharp/test-support/MovieReplay/ReplayTraceMemoryCatalog.cs:9-19`）：

```csharp
/// A read outside its layout fails loudly in NativeCheckpointMemory; widening a layout
/// changes its hash and requires recompacting the committed traces from their full captures.
```

`movie-desync` 布局覆盖：NMI 计数/RNG/音频队列/房间/相机/游戏态/门调度/装备/血量/pose/动画/
Samus 坐标与速度/弹槽/每敌槽前 $1E 字节/Ridley 尾/…（同文件 `:139-178`）。
`ridley-showcase` 更宽（含 OAM 与绘制 oracle 用的字，`:180+`）。

### 2.4 桌面宿主也回放（不是只有无头）

`--desktop-movie <glitch|13|100|lowc|ridley>` 把同一 `ConvertedMovieSession` 塞进真实宿主：
隐藏窗口、Direct3D 11 后端、WinForms 定时器推进；声明 `unpaced`，一个 timer tick 连跑该更新的所有
帧、只呈现最后一帧。首个分歧/渲染故障即非零退出（`docs/smv-gameplay-parity.md:180-192`；
入口 `csharp/src/SuperMetroid.DesktopVerification/Replay/DesktopMovieReplay.cs:15`）。

### 2.5 CI 与钩子：只挡「无 ROM 也能跑」的部分

仓库只有一个工作流（发版用），没有 PR/推送测试工作流：

```text
.github/workflows/release.yml:45   dotnet run … IntegrationVerification -- --asset-import      # ROM-free 导入校验
.github/workflows/release.yml:47   dotnet build … ResourceAudit -p:RunEnemyVisualProgramAudit=true
```

`.githooks/pre-push` 只做「提交信息里不许出现 AI 厂商署名」的检查，不跑测试；
`.githooks/commit-msg` 同性质。结论：**逐更新回放是本地/人工门禁，不是 CI 门禁**——
因为它需要私有 ROM 与影片，仓库不能公开跑。

### 2.6 其它验证面（与回放并行，不互相替代）

- `IntegrationVerification --asset-import`：ROM-free 的导入校验（`csharp/README.md:14-18`）。
- `ResourceAudit`：编译期资源引用 vs provider 定义，缺定义或覆盖未解析即失败；**不打开 ROM/存档/帧**
  （`csharp/README.md:24-30`）。
- `DesktopVerification` 的 smoke 审计：`--frame-timing-audit`、`--state-audit`、`--input-batch-audit`、
  `--audio-input-replay-audit` 等（`csharp/README.md:96-110`）。
- 渲染/快照：`RenderVerification`、`--snapshot-import-audit`（需要为诊断单独采全量捕获）。

---

## 3. TAS 使用与相位对齐

### 3.1 影片格式与来源

- SMV：Snes9x（`ReplayMovie.cs:49` 用魔数 `"SMV\x1a"` 判定）。
- lsnes movie：13% 那条（`ReplayMovie.cs:49-51`，`lsmv_movie.py` 解析，`tools/lsmv-native-capture/lsmv_movie.py`）。
- 影片注册表（`ReplayMovieFixture.cs:16-42`）给出 5 条的路径；100% 片是 `Super Metroid 100%.smv`，
  Mother Brain 片从 snapshot 起（`ReplaySnapshot.cs`）。

### 3.2 采集器：在「控制器真被读」的边界打点，而不是按视频帧切

`tools/smv-native-capture` 是 Windows 控制台，插桩 Snes9x 1.60（钉 commit
`913b75d07c6e8d54e966e2c4a79d7c55428007df`），不改影片/ROM（README:3-14）。它按下列指令边界记录
事件（`tools/smv-native-capture/README.md:44-52`）：

```text
$80:9459  accepted-NMI controller-read entry  ← 先把「上一个完成更新」落盘，再换 held/new 输入字
$80:9496  controller-read return              ← 记录本帧实际消费的 held/new 输入
$82:8948  main-loop entry (HDMA/RNG 之前)
$82:897A  completed outer update before its NMI wait
$80:8338  explicit NMI wait entry（协程分类）
$85:8080  MessageBox_Routine entry（盒子自己轮询的第一帧）
$85:80BA  MessageBox_Routine common return  ← 之后可能还有同一 dispatch 的 SRAM 写
```

输出 `input-events.csv` 保留事件顺序与源视频帧；每条 checkpoint 记录=两个小端 32 位头
（源帧、边界 PC）+ 128 KiB WRAM；末条 PC=0 是影片终态（README:54-62）。
「换输入字之前先落上一条完成更新」这一条是相位关键：输入属于**它被消费的那个更新**，
不是视频刷新帧。

### 3.3 转换器：不删重复帧，只做「源帧→更新」映射

`tools/convert-smv-updates.py` 开头明确「deliberately not a duplicate-frame remover」；
它要求捕获必须观测到钉死版本的 main-loop 与 accepted-NMI 读边界（脚本 `:1-8`）。
`classify_timing()` 把输入间隔分类为 `main-loop` / `door-scroll-continuation` /
`apu-upload-continuation` / `apu-upload-tail-continuation` / `other-continuation`（`:11-30`），
**分类本身从不丢输入**——只有「已被证明是纯硬件停顿且输入中性」的间隔才进 manifest 的折叠表。

关键对齐规则（`docs/smv-gameplay-parity.md:74-121`，每条都有该影片的原生证据、写进 manifest 版本）：

| 规则 | 处理 |
|---|---|
| Boot prelude | 首个 main-loop dispatch 之前的 accepted NMI 折掉；首个保留更新必须从空锁存看到按下沿 |
| 门音乐等待 | 等待期间不消费输入但每个 NMI 都锁存控制器；最后一个读保留为 `hardwareWaitLatch`，在下一更新前应用 |
| APU 上传尾巴 | `SendAPUData` 返回后同 dispatch 的 prologue 可溢进一个 NMI；`$0617` 已清但没有新 dispatch ⇒ 同类上传停顿，折掉 |
| MessageBox start | 盒子在 lag 帧自己轮询 joypad；记录 `$85:8080` 为 `messageBoxStartFrame`，回放从该帧起轮询 |
| MessageBox return | 记录 `$85:80BA`；盒子必须在该帧关；之后 SRAM 写溢出的帧是 dispatch 的硬件 lag，不是盒子帧 |
| Boot clear inside dispatch | `CommonBootSection`（`$80:8482`）清 bank `$7E`（含 held input）；game-over 跳进 boot 时，post-boot dispatch 无自己的 checkpoint |
| Console reset | Snes9x 把 reset 记成控制器字 `$FFFF`；boot 读控制器在清 `$7E` 前，那些读折掉，首个 boot-cleared dispatch 标 `consoleReset`；只有 SRAM 存活 |
| Snapshot start | 影片内嵌快照只导入一次（含 pause/boss/弹/全局时钟），之后只跑转换后的输入 |

转换器契约还要求：保留原 SMV/ROM/模拟器身份；映射每个回放到源帧或帧区间；保留按住与按/放语义；
单掩码表示不了就报错并扩展格式，不许静默丢事件；产出可复现 manifest（输入哈希、源覆盖、更新数、
时序分类、源→更新映射）；遇到不支持的边界**拒绝而不是猜**（`docs/smv-gameplay-parity.md:40-72`）。

### 3.4 回放：一次初始导入，之后只喂输入；逐更新比较

`ConvertedTimelineReplay` 的循环（`csharp/test-support/MovieReplay/ConvertedTimelineReplay.cs:121-149`）：

1. 每更新取 `step = updates[update-1]`，先按 `step.HardwareWaitLatch` 把门音乐等待的最后一次读喂给游戏；
2. 一次性 `NativeSnapshotImport`（snapshot 片）或 `NewGame(...)`（power-on 片）；
3. `yield return` 该更新的输入，宿主 `Game.Step(input)` 跑**一帧**；
4. 更新完成时与该更新之后的原生 checkpoint 比较，首个分歧抛 `InvalidDataException`，报告带
   「更新号 + 源帧号 + 原生/port 游戏态 + 最近 12 条转换输入」（`CompleteUpdate`，`:225-279`）。

「一帧=一个更新」在 `ConvertedMovieSession.cs:6-11` 写死：headless 与桌面宿主都按这个契约走；
只有 MessageBox 是例外——它在一个 dispatch 内跨该更新的剩余源帧，port 按源帧一帧一帧演
（`ConvertedTimelineReplay.cs:20-23,150-205`），并核对盒子开关帧与原生一致。

**是否逐帧判等**：不是像素/墙钟层面；是「更新序列 + 实际消费的输入 + catalog 里的状态字」逐更新判等，
首个分歧即停。作者明确：通过一部影片不证明所有路径；通过也不要求像素/OAM/音频全等
（`docs/smv-gameplay-parity.md:13-26`）。

---

## 4. 掉帧/卡顿：它不模拟，而是「消除 + 折进更新轴」

### 4.1 政策原文

- 「The project targets functionally exact cartridge gameplay **while eliminating SNES hardware lag**.
  The port's smoothness is a valued improvement.」（`docs/smv-gameplay-parity.md:1-5`）
- 验收判据：「play the entire recording through the port without gameplay desynchronization,
  **excluding hardware lag**」（同文 `:13-22`）。
- 目标（manifesto）：「Functionally exact cartridge gameplay with hardware lag eliminated.」
  （`docs/manifesto.md:29`）；「reproduced exactly: update order, state changes, collision, RNG, input consumption」
  （`docs/manifesto.md:14`）。

### 4.2 它怎么让原 TAS 仍然成立

1. **单位换成更新**：SMV 视频帧数≠游戏更新数；一个原生更新可跨多个视频刷新，协程也会故意等下一个 NMI
   （`docs/smv-gameplay-parity.md:28-38`）。回放按更新而不是视频帧推进。
2. **只折「有证据的纯硬件停顿」**：每次折叠都要求「没有新 dispatch / 不消费输入 / 输入中性」，
   且规则写进 manifest 版本；非中性输入、并发移动 owner、未完成的 terminal upload 一律拒绝归一化
   （`tools/smv-native-capture/README.md:72-84`）。
3. **把 lag 折进时间轴但不改逻辑**：门音乐加载被建模成 `IDoorMusicLoadFrames`/`InstantDoorMusicLoad`：
   原版上传音乐时主循环停住、不消费输入也不跑游戏更新，回放把这段帧作为「影片自己计过的帧」补回，
   游戏侧则「音乐立刻加载」（`docs/compatibility-layer.md:164-165`）。即：逻辑不等硬件，时间轴保留。
4. **MessageBox 在 lag 帧里读输入**：盒子自己轮询 joypad，所以这些帧不是「可丢的重复帧」，
   而是同一 dispatch 的输入消费；回放逐帧演并核对开关帧（`docs/smv-gameplay-parity.md:94-105`）。
5. **不注入后续参考状态修分歧**：契约明文禁止用后续原生状态修复回放（`:40-46` 第 6 条与 `:28-38`）。

### 4.3 代价与前提

- 它敢「消除 lag」是因为 **SNES 的逻辑更新与视频刷新可分离**，且 lag 只表现为「输入不被消费、逻辑不推进」。
- 它仍需**逐更新存原生状态**做判等，否则无法证明「逻辑一致」。
- 它把「硬件相关渲染/CPU 停顿、墙钟时间」排除在判等外（`:28-38`）——所以「逐帧一致」这个词在这里
  指的是**逻辑更新序列与输入消费一致**，不是画面/时序逐拍一致。

---

## 5. 对「NES Metroid → Rust」可借鉴清单

按可搬程度排序。每条给「机制 / 为什么可搬 / 前提与我们现状」。

### B1 以「更新」为判等单位，并保存源帧→更新映射（强烈推荐）

机制：影片帧号只作来源标识；每个更新记录 `sourceFrame` 与边界 PC，回放按更新推进，分歧报告同时给
「更新号 + 源帧号」。证据：`ConvertedTimelineReplay.cs:121-149,225-279`。

为什么可搬：NES 也有「一帧 NMI 内是否跳过逻辑」的问题（我们的 `$1A NMIStatus` 门控，#105 已证）。
按视频帧判等会把「跳过读键的帧」误当分歧；按更新判等才对齐语义。

前提/现状：我们 `tools/tas_replay_diff.py` 目前按帧号对齐（emu[f] vs rust[f]），并已发现固定 1 帧滞后
（#105：101/104 mismatch 是 `got[f]==want[f-1]`）。建议给回放产物增加 `update` 映射表，
至少把「NMI 被跳过的帧」标成 `no-input` 而不是普通更新。

### B2 在「控制器读取边界」插桩，采集实际消费的输入（强烈推荐）

机制：入口 `$80:9459`（先落上一条更新，再换输入字）、返回 `$80:9496`（记录实际消费）——不是每个视频帧
采样一次。证据：`tools/smv-native-capture/README.md:44-55`。

为什么可搬：NES 的读键在 NMI 里（`07:C0FC jsr ReadJoyPads`），且 `$1A≠0` 时整段 NMI 跳过（#105）。
只有「读入口/返回」才知道某帧的输入到底被谁消费。

前提/现状：Mesen2 Lua 有 `inputPolled` 与内存读回调（我们 #105 已用 `emu.addMemoryCallback(...,"read",0x4016,0x4017)`），
能采到「每次 `$4016/$4017` 读的 pc 与周期」；缺的是把它固化成「更新清单」。这是可复制的。

### B3 转换清单（manifest）+ 拒绝模糊边界（推荐）

机制：每条输出记输入哈希、源覆盖、更新数、时序分类、源→更新映射；不支持的边界直接失败，不猜
（`docs/smv-gameplay-parity.md:40-72`；`tools/convert-smv-updates.py` 的 `classify_timing`）。

为什么可搬：我们的 `tas_replay_diff.py` 已有「缺 tick 默认 rc=2 fail-loud」的雏形，但没有
「输入哈希 + 源覆盖 + 分类」的可审计清单；加上后，任何一次「为什么这部片子能过」都能复查。

前提/现状：现成输入源是 `movies/*.inputlog` 与 `.fm2`；我们已能解码并逐帧比对（#103 零差）。
建议输出 `manifest.json`：`movieSha256`、`frames`、`updates`、`inputHash`、`classificationCounts`、
`firstDivergence` 字段。

### B4 紧凑轨迹：初始全量 + 逐更新 XOR 差分 + 固定布局哈希（推荐）

机制：`initial.wram.gz` 全量、`expected.bin.gz` XOR 差分、`compact-manifest.json` 带布局名与哈希；
布局外读失败并报地址。证据：`docs/smv-gameplay-parity.md:123-178`、`ReplayTraceMemoryCatalog.cs:9-19`。

为什么可搬：我们 `analysis/traces/*.ram.hex` 是每帧全量文本（单份 2 KiB+，上万份），体积与 I/O 都大；
改成「初始全量 + 只留判等面 XOR 差分」能把轨迹缩到百分之一量级，并顺带把「判等面」变成显式契约
（改面必须改布局哈希、重生成轨迹）。

前提/现状：我们的 `tools/tas_replay_diff.py` 判等面是 `$0400-$04FF` 的 sha256（单段），
可以直接升级成 `layout` 列表 + `expected.bin.gz`。注意我们的主 RAM 是 2 KiB（不是 128 KiB），
XOR 差分收益更明显。

### B5 比较目录单一真源 + 越界读即炸（推荐）

机制：`ReplayTraceMemoryCatalog` 是唯一真源；`NativeCheckpointMemory` 读布局外地址抛错带地址；
扩面必须改 catalog 并重生成 trace（同 B4 证据）。

为什么可搬：我们目前的判等面散在 `tools/tas_replay_diff.py` 与场景 `watch` 列表里；一旦某处读错地址，
容易「读到 0 就当相等」。集中 catalog + fail-loud 能把这类假绿堵死。

前提/现状：我们已有 `data/status/nes_map.json` 与 memmap 面（Owner/Unmodeled/Undeclared），
可把「判等面」挂到同一套地址语义上，而不是另起一套裸地址。

### B6 首个分歧报告带上下文（推荐）

机制：抛错消息含更新/源帧/游戏态/最近 12 条转换输入；桌面回放失败还带房间与活动对象
（`ConvertedTimelineReplay.cs:225-279,290-315`）。

为什么可搬：我们 `tas_replay_diff.py` 已报 `first={f,addr,emu,rust,diff}`，但缺「最近输入序列」与
「当前房间/对象上下文」。加上后，定界卡（如 #140/#142）可以少跑一轮复现。

前提/现状：Rust 侧 `--trace load` 能打每帧 room/phase/work；把最近 N 帧输入与房间号一起塞进分歧行即可。

### B7 影片/通过状态不写进总文档，写进该影片的 ticket（推荐）

机制：「Whether a given movie currently passes … are facts about a point in time. They belong in the ticket
for that movie and in the verifier's output, not here.」（`docs/smv-gameplay-parity.md:194-196`）

为什么可搬：我们踩过「文档写 171/172、实际矩阵是旧文件」的坑（#93/#113 三次）。把「当前通过数」
留在卡与产物里，文档只写口径与命令，能避免文档腐化。

### B8 把「消除 lag」改成「lag 显式建模」，而不是照搬消除（必须改造后才能搬）

机制：它消除 SNES 硬件 lag，因为 lag 只意味着「输入未被消费、逻辑未推进」；回放用更新轴绕过。

为什么不能直接搬：NES 的 lag 是**逻辑帧真的丢了**（NMI 被跳过 ⇒ 该帧游戏逻辑不跑），
我们的 Rust 必须显式模拟丢帧（现有 `work_cycles`/`iter_bogged` 就是干这个）。
该仓库的「消除 lag」会让 NES 重实现与原版行为不一致，属于 Stage A 禁止的「引入原版没有的行为」。

可搬的是它的**记账方式**：把 lag 帧标成「无输入、无逻辑更新」，在轨迹里保留可审计记录，
而不是从时间轴删掉。

### B9 音效/画面与逻辑判等分离（可搬）

机制：回放判等只看 `movie-desync` catalog；声音确认单独跟踪（`EvidencedSoundAcknowledgements`），
像素/OAM 另有 `ridley-showcase` 与渲染 oracle；通过逻辑回放不要求像素全等
（`docs/smv-gameplay-parity.md:13-26`）。

为什么可搬：我们的 L4 视觉对拍与 TAS 逐帧判等本来是两个面；这条把「哪个面负责证明什么」写清楚，
避免拿像素 diff 当逻辑回归，或反过来。

### B10 桌面宿主回放（可选）

机制：同一回放会话塞进真实宿主，隐藏窗口 + 真实渲染后端 + 定时器，`unpaced` 连跑。
证据：`docs/smv-gameplay-parity.md:180-192`。

为什么可搬：我们已有 `game-shell-pc` 与 `rust_screenshot`；把回放会话接到壳层能覆盖「headless 对、宿主错」
一类问题。前提是壳层要有可注入的 frame driver（我们 #118 的 `--start-*`/script 已接近）。

---

## 6. 不可搬的边界（SNES 专有）

| SNES 特性 | 在本仓库的用法 | 为什么不能直接搬到 NES/Rust |
|---|---|---|
| 128 KiB WRAM + SRAM | 轨迹记录完整 WRAM，比较面用 WRAM 偏移 | NES 主 RAM 2 KiB + 卡带 WRAM；轨迹格式与地址语义都要重定 |
| SPC700/APU、采样音乐 | 从 ROM 抽 112 个 WAV，SPC 模型只做声音确认 | NES APU 是方波/三角/噪声/DMC，寄存器面不同；不能复用其音频判等 |
| DMA/HDMA、逐扫描线效果 | 回放把 HDMA 对象算进 prologue；桌面回放验证呈现 | NES 无 HDMA；用 PPU 写序/扫描线时序替代，语义不可平移 |
| 「一个更新跨多个视频刷新」 | 相位对齐的核心前提 | NES 一帧 NMI 对应一次逻辑更新；lag 表现为 NMI 被跳过，不是「更新跨刷新」 |
| 硬件 lag 可消除 | 政策：消除 lag，按更新判等 | NES 的 lag 是逻辑帧丢失，必须保真模拟；照搬会改变行为（见 B8） |
| Snes9x/bsnes 采集器 | 插桩 C++ 采集 `$80:9459/$80:9496` | NES 需 Mesen2/FCEUX 的读键边界；Mesen2 无法投递 2P（#105 已证），采集面要另建 |
| SMV/lsnes movie | 影片格式与起始状态（snapshot/SRAM） | NES 用 `.fm2`/inputlog；起始状态是 savestate/上电，格式不同 |
| 256×224、Mode7、调色板 256 色 | 渲染 oracle 的像素比较 | NES 256×240、64 色主调色板、PPU 属性表；像素 oracle 需重写 |
| 商业 ROM 分发边界 | BYO-ROM + SHA-256 校验 + 抽取资源 | 与我们 D3（ROM 只读、sha256 门禁）同构，这条**可以**照搬口径（仅限做法） |

---

## 7. 复跑命令（本机可执行）

```bash
# 克隆与身份
git clone --depth 1 https://github.com/MrJackSpade/SuperMetroidDecomp analysis/ext/SuperMetroidDecomp
git -C analysis/ext/SuperMetroidDecomp log -1 --format='%H %cs'

# 工程数与验证工程
grep -c "Project " analysis/ext/SuperMetroidDecomp/csharp/SuperMetroid.slnx          # 15
ls analysis/ext/SuperMetroidDecomp/csharp/src | grep Verification                    # 4 个验证工程

# 轨迹清单与记录数
python3 - <<'PY'
import json,glob
for p in sorted(glob.glob('analysis/ext/SuperMetroidDecomp/csharp/test-fixtures/replay-traces/*/compact-manifest.json')):
    d=json.load(open(p)); print(p.split('/')[-2], d['recordCount'], d['layout'])
PY

# 核心证据行
sed -n '541,545p' analysis/ext/SuperMetroidDecomp/csharp/src/SuperMetroid.Verification/Harness/FullRunSuitesVerification.cs
sed -n '1,30p'   analysis/ext/SuperMetroidDecomp/docs/smv-gameplay-parity.md
sed -n '44,55p'  analysis/ext/SuperMetroidDecomp/tools/smv-native-capture/README.md
```

注：真正跑回放需要 Windows + .NET 10 + 私有 J/U ROM + 影片，本机（Linux）无法执行 `dotnet` 验证；
本文的所有「它怎么验」结论都来自源码/文档/已提交轨迹的静态读取，不冒充实跑。

---

## 8. 证据级别与未覆盖

- A 级（已核到文件:行）：仓库身份与提交号、工程数、ROM 哈希、5 条回放套件、紧凑轨迹格式与记录数、
  采集器边界地址、转换规则的 manifest 版本、lag 政策原文、CI 只跑两项、catalog 单一真源。
- B 级（代码语境推断）：`--desktop-movie` 的 `unpaced` 行为（读注释与入口，未实跑）；
  MessageBox 在 lag 帧读输入的具体帧号（依赖影片；文档给了机制，未逐片复核）。
- C 级（假设，不进结论）：
  - C1：`samus-drunk` 轨迹（494818 条）可能对应另一条未注册进套件的影片命令；未找到 `--samus-drunk` 注册。
  - C2：README 顶层「fully playable」与 `csharp/README.md` 的「continuation boundary」矛盾，
    可能是发布版与源码分支口径不同；没有 release 对应 commit，无法定谳。
  - C3：`--trace-from` 的比较行为「不变」由代码注释与 `CompleteUpdate` 读法支持，未实跑对照。

未覆盖：没有在本机实跑 `dotnet` 验证套件（Linux 缺 .NET 10/Windows 私有 ROM）；没有对影片做二次解码；
没有评估其渲染 oracle 的像素判据细节（不在本卡「验证体系」主线内）。

---

## 9. 对下一步的落点建议

1. 先做 B1+B3：在 `tools/tas_replay_diff.py` 输出里加 `updates` 映射与 `manifest.json`，
   把 #105 的「固定 1 帧滞后」显式标成 `lag/phase` 而不是普通 diff。
2. 再做 B4+B5：把 `analysis/traces/*.ram.hex` 换成「初始全量 + 判等面 XOR 差分」，判等面集中成
   `tools/` 里的一个布局表，读面外地址直接失败。
3. B6 可以与上面同批落地：分歧行加「最近 12 条输入 + 当前房间/对象」。
4. B8 只借「记账方式」：lag 帧在轨迹里保留为 `no-input/no-update`，不能从时间轴删除。
