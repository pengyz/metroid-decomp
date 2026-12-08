> 【2026-12-03 #322 基准切换】Human 决定 **Mesen2 退役、主基准=FCEUX**：Mesen 无法通过本 TAS 到结局（§6.3 已记 L1-FAIL-UNREACHED），拿它做「TAS 正确」的判据没有意义。
>
> - 主基准 = **FCEUX 2.2.3（Wine/Windows 版，能跑到结局的腿）**；Mesen 仅保留为显式交叉校验（`tools/fceux_oracle.py mesen-diff`、`scenario_run.py --emu mesen`），不再作为判定腿。
> - 工具默认腿：`tools/tas_replay_diff.py replay` 默认 `--emu fceux`（FCEUX `.fm2` capture → `$0400-$04FF`+`$0014`）；`tools/fceux_oracle.py` 默认 `--start 28`（f1–f27 上电 `$0400` 页 FF/00 是初始化语义，不是行为分歧）；`tools/divergence_report.py` 本来就只认 FCEUX dump。
> - L1 四态判据不变（§3.3 定义），只是**在 FCEUX 腿上计算**：PASS-ENDING=`AtEnding`+`EndingType∈1..5`+`IsCredits`、PASS-RESTART、FAIL-UNREACHED、FAIL-INCONSISTENT；FCEUX dump 若在结局后清零则按 INCONSISTENT 先查写点。
> - lag_oracle / `lag_plans` / Mesen lag 表**不是 FCEUX 真值**（`tools/fceux_oracle.py` 头部同口径），不得用于 FCEUX 判等。

# TAS 回放真实性校验规格（L0/L1/L2）

> 【2026-12-08 退役】Mesen2 已退役：它不是真值（无法跑到 TAS 结局）；对拍/判等一律用 FCEUX 2.2.3（Windows/Wine）。本文 Mesen 相关描述只作历史证据，保留原文。（本文：TAS 真实性规格）

> 状态：#156 交付稿；所有读数按 2026-11-27 的仓库实测，复跑命令见 §8。
> 目的：回答「我们凭什么相信在 Mesen2 上跑的 TAS 是对的」，并给出可执行的三级校验。

## 0. 结论（先给判断）

1. **当前不能凭任何单一数字宣称「TAS 已被忠实重放」**。现有全片产物 `analysis/tas-100/coverage.json` 的 `coverage_pct=100.0` 只表示「120540 帧都被跑过」，不表示「跑的是录像作者那条轨迹」。它自己的 `first_divergence={frame:22895,field:$0405,...}` 已说明从第 22895 帧起 emu 与 rust 分叉。
2. **终局不变量在当前产物上不成立（A 级）**：末检查点 `analysis/tas-100/checkpoints/cp-120540.json` 的 `EndingType($6872)=0`、`IsCredits($7B)=0`、`AtEnding($6883)=0`、`CreditPageNumber($80)=0`。按 `docs/spec/ending-routine.md:16`，`EndingType` 的合法值是 1–5；段 0 会临时写 0/4，但 `ChooseEnding(07:CAF5)` 必定在进 credits 前写入 1–5。`$6872` 不在 `ClearRAM_33_DF`（只清 `$33-$DF`，`07:C1D4`）的范围内，`InitializeGame(00:92D4)` 也不清它。所以末帧 `EndingType=0` **与「本跑进入过结局」不相容**，除非另有代码显式清零（本规格要求实现前补证，见 §3.4）。
3. 因此本规格把「真实性」定义为**可判定的流程证据**，而不是一次跑通：L0（身份锚）→ L1（终局不变量）→ L2（等距抽检）。任一级不过，只能写「未认证」，不能写「TAS 已验证」。
4. L2 的外部对照源在当前环境**拿不到**：FM2 只含输入与 ROM 校验，不含逐帧 RAM/savestate；本机 FCEUX 2.5.0 启动即 abort。规格给出降级路径，并明确降级结果不算外部对照。

## 1. 事实核对（已知 / 未知）

### 1.1 已知（A 级，均可复跑）

| 项 | 值 | 来源 |
|---|---|---|
| 影片文件 | `movies/lordtom-metroid-100p.fm2`，`sha256=471b441cb2368c95cd450f53b5d5d24d061c0ad43465d61bc410a76d4117f7eb` | `movies/lordtom-metroid-100p.provenance.json` |
| 录制模拟器 | FCEUX，`emuVersion 9816`，FM2 `version 3`，`rerecordCount 74462` | FM2 头；provenance `core=FCEUX 9816` |
| 影片规模 | `frames=120540`，`frames_with_input=106361`，`first_p1_frame=8`，`first_p2_frame=22449`，`reset_frames=[0]`，`from_savestate=false` | provenance |
| ROM 身份 | FM2 `romChecksum base64:stLZ7Wiz5eDSkFPqUlvTfA==` → `b2d2d9ed68b3e5e0d29053ea525bd37c` = 本仓 ROM 去 16 B 头 MD5 | FM2 头 + `sha256sum`/`md5sum` |
| 本仓 ROM | `sha256 e6e6b701…f565b6`、`md5 d77c8053…c5964`、`sha1 ecf39ec5…f90b`、`headerless_crc32 70080810`、131088 B | `rom/Metroid (USA).nes` |
| 输入文件 | `movies/lordtom-metroid-100p.inputlog`，`sha256=094de4afdc1eff604002bbb144d40f36918833b3c211ed67f0f0b75c231b68b8`；文件 **120549 行 = 9 行 `#` 头 + 120540 数据行**，头部源 sha 与 provenance 一致 | `head -9` + `awk '!/^#/' … \| wc -l` + `sha256sum` |
| oracle 可执行 | `tools/mesen2/Mesen`，83,367,840 B，`sha256=ae43f1438282aaaff90a009aa8ada648bc5d631b070656285d7de9cbff513b41`，`BuildID[sha1]=1b7d630b…17c2`。**该二进制为历史 L2 oracle（Mesen 已退役，2400 帧内与 FCEUX 同帧零分歧但无法跑到结局）；当前判定腿/验收 oracle = FCEUX 2.2.3（`analysis/traces/fceux-poc/fceux223.exe`，sha256 `6d5129bbf0e71fed54347583c024a04d671ebcbbd8bd52e5ab7b7d74beac013d`）** | `sha256sum`、`readelf -n` |
| oracle 版本（内嵌） | 二进制含 `2.1.1\2.1.1+137ae7ce3bf3f539d007e2c4ef3cb3b6c97672a1`（`strings \| grep -c '2\.1\.1'` = 26 命中），另有 .NET 程序集串 `Mesen, Version=2.1.1.0` | `strings tools/mesen2/Mesen \| grep` |
| 全片产物 | `ran_frames=120540`，`coverage_pct=100.0`，`deterministic=true`，`first_divergence={frame:22895,field:$0405,emu:90,rust:26,diff_bytes:8}` | `analysis/tas-100/coverage.json` |
| 机器账本 | `frames_synced=3889`，`first_divergence=3890 (8px)`，`usable_until=3889`，`known_open=[f4018 关屏相位, f4200 起级联, 2P 段仅抽查]` | `data/status/movie_ledger.json` |

### 1.2 未知（必须显式写成未知）

| 项 | 现状 | 为什么重要 |
|---|---|---|
| Mesen 构建谱系 | 内嵌 `2.1.1+137ae7ce…`，但无法确认 commit `137ae7ce` 对应哪个上游 tag/发布日期；`--version` 会起 GUI，不是 CLI | 版本号可锚定；但「同一版本号」不等于「同一构建」，仍必须用二进制 sha |
| 录制端逐帧状态 | FM2 不含；TASVideos 只发布影片/视频，不发布逐帧 savestate | L2 无法与录制核心对 RAM |
| 录制核心的精确行为 | FCEUX 9816 的 reset/开机相位、APU 时序、mapper 复位行为未在本仓建模 | 即使同一 ROM，不同核心也可能从第 1 帧就不同 |
| 本机可用的 FCEUX | 2.5.0 启动 abort（非 9816），且没有无头回放接口 | 不能用作第二核心对照 |
| 影片作者的 savestate | 无（`from_savestate=false`） | 无法从中间点对齐 |

**规则**：任何验收报告必须把上表「未知」项保留为未知；不得用「Mesen2 + 同一 ROM」推导出「行为必然一致」。版本锚 = 内嵌串 + 二进制 sha 双锚，缺一不可。

## 2. L0 版本锚（manifest + 加载拒跑）

### 2.1 manifest 字段（JSON，随每次回放落盘）

```json
{
  "schema": "metroid-tas-authenticity-v1",
  "movie": {"path": "movies/lordtom-metroid-100p.fm2", "sha256": "471b441c…", "format": "fm2",
            "recording_core": "FCEUX 9816", "rerecord_count": 74462, "reset_frames": [0],
            "total_frames": 120540, "from_savestate": false},
  "input": {"path": "movies/lordtom-metroid-100p.inputlog", "sha256": "094de4af…",
            "file_lines": 120549, "header_lines": 9, "data_lines": 120540},
  "rom": {"path": "rom/Metroid (USA).nes", "sha256": "e6e6b701…", "headerless_md5": "b2d2d9ed…"},
  "oracle": {"name": "Mesen2", "version_embedded": "2.1.1+137ae7ce3bf3f539d007e2c4ef3cb3b6c97672a1",
             "binary": "tools/mesen2/Mesen",
             "binary_sha256": "ae43f143…", "binary_size": 83367840, "core": "MesenCore"},
  "run": {"frames": 120540, "compare_range": "0400-04FF", "start_preset": null,
          "sample_points": [1,2461,4921,7381,9841,12301,14761,17221,19681,22141,24601,27061,29521,31981,34441,36901,39361,41821,44281,46741,49201,51661,54121,56581,59041,61500,63960,66420,68880,71340,73800,76260,78720,81180,83640,86100,88560,91020,93480,95940,98400,100860,103320,105780,108240,110700,113160,115620,118080,120540]}
}
```

### 2.2 加载时校验（不匹配即拒跑）

| 字段 | 校验 | 不匹配行为 |
|---|---|---|
| `movie.sha256` | 实算等于 manifest | 退出码 2，拒绝回放 |
| `input.sha256` + `data_lines` | sha 实算相等；**非 `#` 行数** == `data_lines`（不要直接比 `wc -l`，文件还含 9 行头） | 退出码 2；`header_lines` 不符也拒跑 |
| `rom.sha256` | 实算相等 | 退出码 2（ROM 身份是硬门禁） |
| `oracle.binary_sha256` | `sha256(tools/mesen2/Mesen)` 相等 | 退出码 2；不允许「版本号相同」放行 |
| `total_frames` | 与 inputlog 行数相等 | 退出码 2 |
| `recording_core` | 仅记录，不参与放行 | 不匹配时打 `AUTH-WARN`，但 L1/L2 仍须跑 |

实现落点（等 claim 后写进正文）：在 `tools/tas_replay_diff.py` 的 replay 入口做 L0 前置检查，沿用现有 `rc=2` 失败语义；manifest 默认路径 `data/status/tas_authenticity_manifest.json`，`--manifest` 可覆盖。

### 2.3 换模拟器版本后必须重跑什么

**原则：oracle 是判定环境的一部分；换二进制 sha 等于换裁判，所有历史数字失效。**

1. 所有 TAS 对拍基线：`data/status/movie_ledger.json` 的 `frames_synced/first_divergence/usable_until`。
2. L4 像素基线：`shots_rust/matrix.json` 与全部参考图（不允许旧图对新核心）。
3. trace/golden：`gates/cli.py trace` 下的逐帧 dump。
4. L1/L2 的全部样本点结果与结论。
5. manifest 里的 `oracle.binary_sha256` 与 `version_embedded` 同步更新，并在 commit message 写明「换裁判」及影响面。

## 3. L1 终局不变量

### 3.1 观察变量（全为 RAM，A 级语义）

| 变量 | 地址 | 合法终局取值 | 来源 |
|---|---|---|---|
| `AtEnding` | `$6883` | 结局期间 `1`；`MoreInit(07:C81D)` 后 `0` | `prg7_engine.asm:4989 inc`；`:1852 stx` |
| `EndingType` | `$6872` | `1..5`（5 最好） | `ChooseEnding 07:CAF5`，`docs/spec/ending-routine.md:16` |
| `IsCredits` | `$7B` | credits 期间 `>=1` | `prg0_title.asm:3775/3942` |
| `CreditPageNumber` | `$80` | `0..6`，随页递增 | `prg0_title.asm:3778/3994/4023` |
| `GameMode` | `$1D` | `0=游戏,1=标题/密码` | `constants_ram.asm:499` |
| `MainRoutine` | `$1E` | `3=引擎运行,4=?,5=暂停` | `constants_ram.asm:500` |
| `SamusAge` | `$687D-$6880` | 游戏中递增 | `constants_ram.asm:1236` |

### 3.2 判定式（按顺序）

对每次回放，采集**最后 600 帧**的完整 `$0000-$07FF` + `$6000-$7FFF`，再判：

- **L1-PASS-ENDING**：存在帧满足 `AtEnding==1`，且之后存在帧 `EndingType∈1..5` 且 `IsCredits>=1`。这是「真进了结局」的阳性证据。
- **L1-PASS-RESTART**：若影片包含 Restart 段，则末帧必须满足 `GameMode==1` 且 `EndingType∈1..5`（`$6872` 不被 `ClearRAM_33_DF`/`InitializeGame` 清），`SamusAge>0` 可作辅证。
- **L1-FAIL-UNREACHED**：末帧 `EndingType==0` 且全程无 `AtEnding==1`/`IsCredits>=1` 阳性样本 ⇒ 本跑**未认证**，不得用于「100% 通关」类结论。
- **L1-FAIL-INCONSISTENT**：末帧 `EndingType==0` 但某帧出现过 `AtEnding==1` ⇒ 有代码在结局后清零 `$6872`（当前未找到这样的写点），必须先定位写点再谈终局判据。

### 3.3 当前产物的判定结果

- `cp-120540.json`（emu）与 `rust/full.state.jsonl` 末帧：`GameMode=1/MainRoutine=4`、`EndingType=0`、`IsCredits=0`、`AtEnding=0`、`CreditPageNumber=0`；`SamusAge` emu `$A9`、rust `$AB`。
- 为排除「末帧恰好落在相位切换点」的偶然，已从 `cp-120000` 续跑最后 540 帧并逐帧采样（A 级，复跑见 §8.5）：`analysis/traces/probe156.frames.jsonl` 的 540 行**全部**为 `001d=1 / 001e=4 / 007b=0 / 0080=0 / 6872=0 / 687d=169 / 6883=0`，无一行出现 `AtEnding=1`、`EndingType∈1..5` 或 `IsCredits>=1`。
- 结论：**L1-FAIL-UNREACHED（未认证）**。不仅是「末帧为 0」，而是最后 540 帧整段停在标题/密码相位（`GameMode=1`）且无任何结局活动；复跑命令见 §8.3/§8.5。
- 注意：这**不等于**「Rust 有 bug」。emu 腿本身就没有阳性终局证据，首要怀疑是影片没被忠实重放（见 §3.5）。

### 3.4 「谁清零了 EndingType」的补证要求（实现前必须做）

全仓已见 `EndingType` 写点只有两处：段 0 `00:9AD5` 写 `0`/`4`（`prg0_title.asm`，`EndingType←(JustInBailey?4:0)`）与 `ChooseEnding` 写 `1..5`。若 L1-FAIL-INCONSISTENT 出现，必须补：
1. 逐帧 `ctwrite 6872` 探针（现有 `scenario_capture.lua` 的写入探针能力）记录每次写；
2. 若确有第三处写点，登记 bank:addr + 行号后再改判据；
3. 在补证之前，不得把 `EndingType==0` 单独解释成「没到结局」。

### 3.5 「影片漂移」与「Rust 侧 bug」判别表

先跑 **emu-only**（同一 inputlog、同一 ROM、同一 oracle，不接 Rust），再跑双侧：

| emu-only L1 | 双侧首分歧 | 判定 | 处理 |
|---|---|---|---|
| PASS | 无分歧 | 认证通过 | 记录 manifest 与样本 |
| PASS | 有分歧 | Rust bug（oracle 可信） | 按首分歧定界，另开修复卡 |
| FAIL | 任意 | **影片漂移/oracle 不忠实**（不是你 Rust 的错） | 停止把该段当 oracle；缩到 `usable_until` 或换影片/核心 |
| FAIL（INCONSISTENT） | 任意 | 判据本身有未知写点 | 先补 §3.4 探针，不裁 Rust |

这是本规格最重要的分流：**emu 自己都过不了 L1 时，禁止用它的后续帧去判 Rust**。

## 4. L2 等距抽检（50 点）

### 4.1 采样点

- 首帧 `1`、末帧 `120540`，其余 48 点等距：`f_k = round(1 + k*(120540-1)/49), k=0..49`，去重后固定写入 manifest 的 `run.sample_points`。
- 固定采样表（50 点，直接复制进 manifest；由上面的公式生成，`python3 -c "print([round(1+k*(120540-1)/49) for k in range(50)])"` 可复算）：

```
1,2461,4921,7381,9841,12301,14761,17221,19681,22141,24601,27061,29521,31981,34441,36901,39361,41821,44281,46741,49201,51661,54121,56581,59041,61500,63960,66420,68880,71340,73800,76260,78720,81180,83640,86100,88560,91020,93480,95940,98400,100860,103320,105780,108240,110700,113160,115620,118080,120540
```

- 每点采集：完整 `$0000-$07FF`、`$6000-$7FFF`、`regs`、截图；双侧同一帧号对比。

### 4.2 对照源矩阵（决定性：能不能拿到）

| 对照源 | 可得性 | 能对照什么 | 结论 |
|---|---|---|---|
| 录制核心 FCEUX 9816 的逐帧 RAM | **不可得**（影片不含，TASVideos 不发布） | 理想的外部真值 | L2 主路径不可执行 |
| 作者 savestate | **不可得**（`from_savestate=false`） | 中间点对齐 | 不可执行 |
| 公开发布的视频/encode | 需联网且非逐帧 | 仅画面定性 | 不作为判据 |
| 本机 FCEUX 2.5.0 | 启动 abort | — | 不可执行 |
| 第二核心（BizHawk/Nestopia） | 未安装/未验证 | 跨核心一致性 | 未来可选，需单独 manifest |

### 4.3 降级路径（明确标注「非外部对照」）

当主路径不可得时，L2 降级为三条**内部一致性**检查，且报告必须写「L2-DEGRADED，无外部真值」：

1. **确定性**：同一 manifest 连跑两次，50 点 RAM sha 与截图 sha 全等（`deterministic=true` 只是必要条件）。
   已对末段做过一次实测（A 级）：同一 `cp-120000` + 同一 inputlog 连跑两次（`probe156` / `probe156b`），540 行逐帧轨迹 `sha256` 完全相同（`5a5938c5…b585`），采集点 ram/ppu/apu 逐字节相同；这证明该段 oracle 可复现，但**不**替代 50 点全片确定性。
2. **区间单调性**：在 `usable_until` 之前 50 点全等；跨过首分歧后的点只记录、不判。
3. **不变量抽检**：每个样本点检查与位置无关的量——`Health<=MaxHealth`、`MissileCount<=MaxMissiles`、`GameMode∈{0,1}`、`MainRoutine∈{3,4,5}`、`SamusAge` 单调不减。边界：`SamusAge` 只在**一段连续游戏内**单调，进入结局/重开（`InitializeGame`/`UpdateAge` 重算）会清零或跳变，credits 与重开段必须排除在单调检查之外，否则会误判 FAIL。任一违反即 L2-FAIL，不论像素。

**禁止**：把「Rust 与 Mesen 相同」当成「TAS 正确」——两者共用同一 oracle，只是自洽。

### 4.4 噪声容忍

- RAM 面：零容忍（逐字节），因为本规格只比语义字段；若比全 RAM，需先排除栈页 `$0100-$01FF` 与 OAM 页 `$0200-$02FF`（见 #86/#155：栈为 ephemeral）。
- 画面：按现有 L4 口径（0 像素差），不加白名单。
- 时间轴：以 `f` 为唯一轴；任何「输入错一帧」都算 FAIL，不允许用 `f-1` 对齐掩盖（`tools/tas_replay_diff.py` 的按键面另有 `emu[f]==rust[f-1]` 语义，需在报告里分开写）。

## 5. 与现有工具的衔接

| 工具/产物 | 关系 | 落点 |
|---|---|---|
| `tools/tas_replay_diff.py` | L0 校验前置 + L1 末段采样 + L2 50 点 | 在 replay 入口加 `--manifest`、`--auth-out`；**`--auth-out` 必须落两份**（emu-only 与双侧），否则 §3.5 的 L1-FAIL 定性依据缺失；不改判等面 |
| `analysis/tas-100/coverage.json` | 只作「跑过多少帧」的证据 | 不得再当真实性证据 |
| `data/status/movie_ledger.json` | 记录 `usable_until` 与 known_open | L1/L2 结果写回（另卡，不在本规格实现） |
| `docs/spec/ending-routine.md` | 终局变量语义来源 | 引用不复制 |

## 6. 边界（本规格不做）

- 不改 `tools/`、`crates/`、`oracle/`；只写 `docs/spec/tas-replay-authenticity.md`。
- 不实现 FCEUX 9816 回放，不伪造录制端状态。
- 不把「100% 覆盖」改写成「100% 忠实」。
- 不在本卡修任何 Rust 逻辑；发现 Rust 分叉只登记、另开卡。

## 7. 证据级别

| 结论 | 级别 | 依据 |
|---|---|---|
| 影片/ROM/输入/oracle 身份 | A | 实算 sha、FM2 头、文件字节 |
| oracle 版本号 = 2.1.1 | A | 二进制内嵌串 `2.1.1+137ae7ce…`（26 命中）+ 二进制 sha256 双锚 |
| 末帧未达结局（EndingType=0 等） | A | 检查点文件实读 |
| 「本跑未忠实重放」 | B | 末帧状态 + 早分歧 + 账本 usable_until 三者同向；升 A 需逐帧终局探针 |
| L2 主路径不可执行 | A | FM2 无状态；FCEUX 不可用（实测 abort） |
| 50 点等距公式 | A | 算术可复算 |

## 8. 复跑命令

### 8.1 身份

```bash
sha256sum "rom/Metroid (USA).nes" movies/lordtom-metroid-100p.fm2 movies/lordtom-metroid-100p.inputlog tools/mesen2/Mesen
head -9 movies/lordtom-metroid-100p.inputlog            # 9 行 # 头
awk '!/^#/' movies/lordtom-metroid-100p.inputlog | wc -l  # 120540 数据行
wc -l movies/lordtom-metroid-100p.inputlog                # 120549 总行数
head -20 movies/lordtom-metroid-100p.fm2
python3 -c "import base64;print(base64.b64decode('stLZ7Wiz5eDSkFPqUlvTfA==').hex())"
strings tools/mesen2/Mesen | grep -c '2\.1\.1'           # 26
strings tools/mesen2/Mesen | grep -m1 '2\.1\.1'          # 2.1.1\2.1.1+137ae7ce…
```

### 8.2 账本

```bash
python3 -c "import json;d=json.load(open('data/status/movie_ledger.json'));print(json.dumps(d,ensure_ascii=False)[:2000])"
```

### 8.3 末帧状态（本规格核心读数）

```bash
python3 - <<'PY'
import json
d=json.load(open('analysis/tas-100/checkpoints/cp-120540.json'))
ram=bytes.fromhex(d['ram']); wr=bytes.fromhex(d['wram'])
g=lambda a: ram[a] if a<0x800 else wr[a-0x6000]
for name,a in [('GameMode',0x1D),('MainRoutine',0x1E),('AtEnding',0x6883),('EndingType',0x6872),
               ('IsCredits',0x7B),('CreditPageNumber',0x80),('SamusAge',0x687D)]:
    print(name,hex(g(a)))
PY
```

### 8.4 采样点公式

```bash
python3 -c "print([round(1+k*(120540-1)/49) for k in range(50)])"
```

### 8.5 末段 540 帧逐帧探针（L1 核心证据）

```bash
cat > /tmp/probe156.txt <<'EOF'
name probe156
frames 120540
inputlog movies/lordtom-metroid-100p.inputlog
snapshot analysis/tas-100/checkpoints/cp-120000
resume_at 120000
sample_point spin-exit
watch 001d
watch 001e
watch 007b
watch 0080
watch 6872
watch 687d
watch 6883
capture 120540 c120540
EOF
python3 tools/scenario_run.py run /tmp/probe156.txt
python3 - <<'PY'
import json
rows=[json.loads(l) for l in open('analysis/traces/probe156.frames.jsonl')]
print(len(rows), rows[0]['f'], rows[-1]['f'])
print(sorted({tuple(r['w'].items()) for r in rows}))
PY
```

期望：540 行、首 120000、末 120539，唯一状态元组为 §3.3 列出的 `(001d=1,001e=4,007b=0,0080=0,6872=0,687d=169,6883=0)`。
