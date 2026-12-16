# 表现层契约测试台规格（阶段 0）

> 状态：待用户评审（2026-12-16）。
> 上位：[现代化等价重写宪章](../design/modern-rewrite-charter.md) §2（表现层等价口径）、§4（阶段 0）。
> 配套：[现代化等价重写开发规划（阶段 0–4）](../design/modern-rewrite-development-plan.md)。

## 1. 目的与边界

本规格定义阶段 0 交付的**表现层契约测试台**：把玩家可观察的行为固化为可运行的契约，以 FCEUX 原版为基准，对实现（阶段 0 中是旧 `game-core`，阶段 1 起是新内核）做逐场景比较，输出可复核的对齐 / 分歧 / 未覆盖 / 错误报告。

等价判据沿用既有裁定（[acceptance-paradigm.md](acceptance-paradigm.md)、宪章 §2）：

- **T1 整片通关不变量**（最高验收）：TAS 整片走到结局，事件计数一致，用户看录屏确认无异常；
- **T2 事件轴分段全等**（本测试台的主判据）：已登记场景内，事件序列与语义检查点全等；只允许 manifest 中已登记、可复算、有界的相位偏移；
- **T3 帧轴逐帧对照**：仅作定位首分歧的调试仪器，不作硬判定；
- 画面：保真呈现后端在检查点的像素对比属诊断，验收以人看整片录像为准；既有 L4 像素对拍继续作 smoke；
- 声音：事件级触发时序 + 人听；APU 寄存器逐帧 diff 与旧 `*.apu.hex` 仅作调试记录，不判输出波形。

本规格规定：

- 规范观测流 schema v1（`presentation-contract-v1`）；
- 观测字段 / 事件的登记格式与 oracle 取证映射表；
- 场景清单、容差 manifest；
- oracle 适配器与实现侧观测导出的接口边界；
- 比较器、报告格式、退出码与确定性校验；
- 阶段 0 的交付物与验收判据。

不在本规格范围：

- 新内核（`game-sim`、`game-present` 等）的内部设计，阶段 1 另出规格；
- 改写现有 oracle 采集 / 回放工具的判定行为（只复用与包装；若需修正，单独提交并复核）；
- APU 波形判等、内存字节级逐帧判等（只作诊断仪器）；
- 把契约测试台注册为阻断门禁（阶段 2 全绿后再单独立门禁提交）。

## 2. 术语

| 术语 | 含义 |
|---|---|
| 契约测试台 | `tools/contract/` 下的规范观测流采集、比较与报告工具，以及配套的 `data/contract/` 清单 |
| 场景（scenario） | 一段逐帧确定的输入 + 声明要观测的字段/事件/检查点/容差，记录在 `data/contract/scenarios.json` |
| 规范观测流 | 符合本规格 schema v1 的 JSONL 文件：1 条 header + 每帧 1 条 frame 记录 |
| oracle 适配器 | 驱动 FCEUX 原版做输入回放 → 原始采集 → 按映射表转成规范观测流 |
| 实现适配器 | 以显式启动参数让被测实现经 `game-shell-pc` 导出同 schema 的规范观测流 |
| 观测映射表 | `data/contract/observation_map.json`：观测字段/事件 ↔ oracle 取证来源（地址与解码规则）+ 证据锚 |
| 检查点 | 场景声明做语义状态比较的本地帧号列表；事件序列时刻比较 |
| 未覆盖（not_covered） | 场景声明了要观测的字段/事件，但某一侧在检查点无法产出（缺映射、缺字段），不得静默当作通过 |
| 容差 manifest | `data/contract/tolerances.json`：已登记、可复算、有界的相位偏移规则 |
| 本地帧 | 场景内 1 基帧号；第 1 帧 = 场景第一帧输入采样并完成一次 tick 之后 |

## 3. 总体结构与数据流

```mermaid
flowchart LR
  SC["data/contract/scenarios.json<br/>场景清单"] --> ORA["oracle 适配器<br/>tools/contract/oracle_adapter.py"]
  SC --> IMP["实现适配器<br/>game-shell-pc 启动参数"]
  SC --> CMP["比较器<br/>tools/contract/compare.py"]
  MAP["data/contract/observation_map.json<br/>观测映射表"] --> ORA
  TOL["data/contract/tolerances.json<br/>容差 manifest"] --> CMP
  ROM["rom/Metroid (USA).nes<br/>FCEUX 2.2.3"] --> ORA
  ORA --> OST["规范观测流（oracle）<br/>analysis/contract/&lt;scenario&gt;/oracle.jsonl"]
  IMP --> IST["规范观测流（impl）<br/>analysis/contract/&lt;scenario&gt;/impl.jsonl"]
  OST --> CMP
  IST --> CMP
  CMP --> REP["报告 JSON + 摘要<br/>analysis/contract/&lt;scenario&gt;/report.json"]
  CMP --> FIND["汇总基线报告<br/>docs/findings/presentation-contract-baseline.md"]
```

### 3.1 组件与文件落点

| 路径 | 职责 | 入库 |
|---|---|---|
| `tools/contract/run.py` | 统一 CLI：清单自检、场景列表、采集 oracle/实现、比较、端到端运行、自测 | 是 |
| `tools/contract/schema.py` | 规范观测流记录模型与 schema / header 校验 | 是 |
| `tools/contract/oracle_adapter.py` | FCEUX 采集包装 + 映射表解码规则/事件检测器实现（地址→语义只存在于此与工具层） | 是 |
| `tools/contract/compare.py` | 事件轴对齐、检查点状态比较、容差规则、首分歧分类、确定性校验 | 是 |
| `tools/contract/report.py` | 报告 JSON 与可读摘要 | 是 |
| `data/contract/observation_map.json` | 观测字段/事件目录与 oracle 取证映射表 | 是 |
| `data/contract/scenarios.json` | 场景清单 | 是 |
| `data/contract/tolerances.json` | 容差 manifest | 是 |
| `docs/findings/presentation-contract-baseline.md` | 阶段 0 基线报告：命令、构建信息、逐场景结果、首分歧分类、缺口清单 | 是 |
| `analysis/contract/` | 原始采集、观测流、报告 JSON、截图等运行产物 | 否（可再生） |
| `crates/game-shell/game-shell-pc` | 实现侧观测导出：显式启动参数，边界适配器，不改生产架构 | 是 |

### 3.2 复用的现有工具

| 现有工具 | 在测试台中的角色 |
|---|---|
| `tools/fceux_oracle.py` | 影片采集 `$0000-$07FF` 逐帧 dump 的采集原语（1 基帧号；默认 `--start 28` 的已知上电偏差只约束其自身报告口径） |
| `tools/scenario_run.py` + `tools/fceux_capture.py` | 场景 DSL 的唯一解析器与 FCEUX 逐帧输入/截图采集（`fceux_capture.py` 复用 `parse_scenario`/`expand_schedule`，不另写第二套解析） |
| `tools/tas_replay_diff.py` | 整片 inputlog 双侧回放报告（T1/T3 诊断仍可用） |
| `tools/sem.py`、`tools/event_axis.py` | 现有列 / 段对照口径的来源；其语义列与段定义可迁入 `observation_map.json`；工具本身保留为诊断仪器 |
| `tools/l4_diff_run.py`、`tools/l4_fceux_judge.py`、`tools/fceux_capture.py` | 保真像素 smoke（既有 L4 门）；检查点截图可作为诊断附件纳入报告 |
| `tools/audio_assert.py` | 音频可听断言（阶段 2 音频切片复用；不在 v1 比较器内） |

测试台只包装这些工具的采集/回放能力，不改它们的既有判定口径；对既有工具的修正（如有）单独提交。

## 4. 规范观测流 schema v1（`presentation-contract-v1`）

### 4.1 基本约定

- 文件为 UTF-8 JSONL（LF 换行），一行一个 JSON object；第 1 行是 header，其后为本地帧 1..N 的 frame 记录，每帧恰好一行、无缺帧、无重复帧。
- 记录中不得出现墙钟时间、随机数、绝对路径、用户名等不确定内容；同一输入、同一构建连续多次运行输出字节相同（见 §7.3 确定性）。
- `frame` 为该帧所有更新完成之后的状态（帧末状态）；`events` 为该帧内产生的事件，按产生顺序排列。
- 观测值只允许 JSON 标量：`bool`、整数、字符串（枚举/标识符）。集合类观测（多个敌人、子弹等）不按实现内部槽位编号暴露；须以语义聚合或事件流表达，无法做到实现无关的登记为缺口（宪章 §2、§3.4）。

### 4.2 header 记录

```json
{"kind":"header","schema_version":"presentation-contract-v1","scenario":"case-001-start","profile":"fidelity","emitter":{"kind":"oracle","tool":"fceux-2.2.3","build":"fceux-2.2.3"},"input":{"source":"scenario_case","file":"cases/case-001-game-start-samus-interaction.txt","sha256":"...","start_frame":1,"end_frame":120},"frames":120,"mapping_version":"observation-map-v1"}
```

| 字段 | 要求 |
|---|---|
| `kind` | 固定 `"header"` |
| `schema_version` | 固定 `"presentation-contract-v1"`；两侧必须一致 |
| `scenario` | 场景 id，必须存在于 `scenarios.json`；两侧必须一致 |
| `profile` | v1 只允许 `"fidelity"`；两侧必须一致 |
| `emitter` | `{"kind":"oracle"\|"impl","tool":字符串,"build":字符串}`；oracle 的 `tool` 记录实际仿真器版本（如 `fceux-2.2.3`），`build` 记采集脚本/ROM 版本标签；impl 的 `tool` 为 `game-shell-pc`，`build` 由启动参数传入（验收运行传 `git rev-parse HEAD`） |
| `input` | `source`（`movie_slice` 或 `scenario_case`）、`file`（仓库相对路径）、`sha256`（输入文件字节哈希）、`start_frame`/`end_frame`（输入侧 1 基帧范围） |
| `frames` | 本流包含的本地帧数；两侧必须一致且等于 `end_frame - start_frame + 1` |
| `mapping_version` | oracle 侧必须记录（`observation_map.json` 的版本）；与仓库当前映射表版本不一致时报错 |

### 4.3 frame 记录

```json
{"kind":"frame","frame":1,"state":{"flow.mode":"title","player.health":99,"player.position_x":0},"events":[{"type":"game_mode_changed","data":{"mode":"title"}}]}
```

| 字段 | 要求 |
|---|---|
| `kind` | 固定 `"frame"` |
| `frame` | 本地帧号，1..N 连续递增；与两侧必须一致 |
| `state` | 观测字段 id → 标量值；必须包含场景 `observe_fields` 声明的字段（在检查点帧上），可含额外字段（未被声明则不比较） |
| `events` | 事件对象数组 `{"type":<事件 id>,"data":{...}}`；事件的 `data` 字段与类型由观测映射表的事件条目声明 |

比较器只比较场景声明的观测项：`observe_fields` 中的字段在 `checkpoints` 帧比较；`observe_events` 中的事件类型按次序比较（未声明的事件/字段即使出现在流中也被忽略，避免要求两侧产出全量事件）。

### 4.4 观测目录与映射表（`data/contract/observation_map.json`）

映射表是观测字段/事件的唯一目录；结构如下（示例）：

```json
{
  "schema_version": "observation-map-v1",
  "fields": [
    {
      "id": "player.health",
      "type": "int",
      "meaning": "玩家当前能量",
      "since": "v1",
      "oracle": {"rule": "ram_u8", "addr": "0x006E"},
      "evidence": ["docs/spec/...", "refs/m1disasm/SRC/constants_ram.asm:..."],
      "status": "verified"
    }
  ],
  "events": [
    {
      "id": "room_entered",
      "meaning": "进入一个房间",
      "data": {"area": "int", "room": "int"},
      "oracle": {"detector": "detect_room_change"},
      "evidence": ["..."],
      "status": "verified"
    }
  ]
}
```

规则：

- 只有 `status: "verified"` 的条目可被场景引用；每条的 `evidence` 必须给出可复核的证据锚（spec / finding / 汇编或字节偏移 / trace id），沿用 AGENTS.md §3 证据纪律。
- `oracle.rule` 支持的基本形式：`ram_u8`（无符号字节）、`ram_i8`（有符号字节）、`ram_u16le`（小端 u16）、`ram_bool`（0/非 0）、`ram_bits`（位掩码 + 移位）、`derived`（由 `oracle_adapter.py` 按 `id` 注册的派生规则计算）。`oracle.detector` 引用 `oracle_adapter.py` 按名称注册的事件检测器。
- 地址、位掩码、检测器只出现在本文件与 `oracle_adapter.py` 中；实现侧只按字段/事件 id 产出相同语义，不读取、不依赖这些地址。
- 映射表中的每个 `rule`/`detector` 名称必须在 `oracle_adapter.py` 的注册表中存在；未注册即清单自检失败。
- 观测字段/事件的新增、改名、类型变化、语义变化必须提升 `schema_version`（或映射表版本）并复核；不得在原地改义。
- 派生扩展无法可靠映射到 oracle 的项列作缺口，不得编造规则或默认值。

### 4.5 事件目录 v1（初始集）

事件 id 与数据字段以 `observation_map.json` 的 `events` 条目为准；v1 必须覆盖以下类别，每类至少登记一条可用事件：

| 类别 | 事件示例 | 说明 |
|---|---|---|
| 流程 | `game_mode_changed`、`ending_reached` | 模式切换、到达结局 |
| 世界 | `room_entered`、`door_opened`、`elevator_used` | 房间进入、门、电梯 |
| 玩家动作 | `player_jumped`、`player_shot`、`player_missile_fired`、`player_bomb_placed` | 动作时刻 |
| 战斗 | `enemy_hit`、`enemy_killed`、`player_damaged`、`player_died`、`player_respawned` | 受击、击杀、死亡重生 |
| 道具 | `item_spawned`、`item_collected` | 掉落与拾取 |
| 音频 | `music_started`、`sfx_triggered` | 音乐/音效触发 |
| 流程文本 | `password_submitted` | 密码提交（结果字段） |

事件数据字段须为语义值（布尔/整数/枚举字符串），不得出现 NES 地址或实现内部槽位号。

### 4.6 帧号与已知边界

- `movie_slice` 场景的本地帧 1 = 源 movie 帧 `start_frame`；输入范围为闭区间 `[start_frame, end_frame]`，两侧流都只含该范围内的帧。
- `scenario_case` 场景的本地帧与既有场景 DSL 口径一致：第 N 帧按键在第 N 次输入采样时生效，随后完成一次完整 tick；`tools/scenario_run.py` 的 `parse_scenario`/`expand_schedule` 是唯一解析器。
- FCEUX 上电初始化差（`tools/fceux_oracle.py` 的 `DEFAULT_START=28`，f1–f27 的 `$0400` 页 FF/00 差是初始化语义）不并入场比较；场景起始帧必须显式声明，不得由适配器静默裁掉分歧帧。
- 时间为输入帧序（固定 60Hz tick 语义），不采用墙钟。

## 5. 场景清单与容差 manifest

### 5.1 场景记录（`data/contract/scenarios.json`）

结构：`{"schema_version":"scenarios-v1","scenarios":[...]}`。每个场景：

| 字段 | 要求 |
|---|---|
| `id` | kebab-case 唯一标识 |
| `title` / `purpose` | 一句话说明 |
| `tier` | `"T2"`（默认）或 `"T1"`（整片通关场景） |
| `input` | `{"kind":"movie_slice"\|"scenario_case","file":"...","start_frame":N,"end_frame":M}`；`scenario_case` 的帧范围可省略，由解析器给出的帧数决定 |
| `profile` | 固定 `"fidelity"` |
| `observe_fields` | 观测字段 id 列表；可空 |
| `observe_events` | 事件 id 列表；可空 |
| `checkpoints` | 本地帧号列表（在该帧比较 `observe_fields`）；可空（仅比事件） |
| `tolerance_ids` | 容差 manifest 条目 id 列表；可空（默认全等） |
| `media` | 可选：`{"screenshot_frames":[...]}`，诊断用 |
| `notes` | 输入素材来源、已知缺口说明 |

约束：`observe_fields` 与 `observe_events` 至少一项非空；所有被引用的字段/事件必须在映射表中为 `verified`；`checkpoints` 落在帧范围内；`tolerance_ids` 条目必须存在；输入文件必须存在且哈希可计算。

### 5.2 基线场景覆盖类别

阶段 0 场景清单至少按类别登记以下场景，每类至少一条；现有素材可复用的直接复用，不足的在阶段 0 工作包中补场景 DSL 输入，无法补齐的登记为缺口并在基线报告列明原因：

| 类别 | 候选现有素材 |
|---|---|
| 开机/标题/开始 | `cases/case-001-game-start-samus-interaction.txt` |
| 密码流程 | `cases/case-password-justin.txt` |
| 移动/跳跃/射击 | `cases/case-leftwalk-probe.txt`、`cases/case-jumpledge-probe.txt`、`cases/case-shootprobe-probe.txt`、`tools/scenarios/shoot-aim-down.txt` |
| 门 / 房间切换 | `cases/case-002-door-blue-interaction.txt`、`cases/case-mechanism-door-transition.txt`、`cases/case-mechanism-door-negative.txt` |
| 电梯 | `cases/case-elev-norf-room-load.txt`、`cases/case-elev-norfair-transition.txt` |
| 战斗 / 敌人 | `cases/case-killenemy-probe.txt`、`cases/case-crawlprobe.txt` |
| 道具 / 拾取 | 复用影片切片或补场景 DSL |
| 死亡 / 重生 | 复用影片切片或补场景 DSL |
| Boss / 结局 | 影片切片或补场景 DSL |
| T1 整片（any%） | `movies/eien86-6725M.inputlog`（28,690 帧） |

100% 整片素材 `movies/lordtom-metroid-100p.fm2` 当前无法整片回放（fm2 自检缺口未补），在场景清单与基线报告中登记为缺口，补齐前不得声明为 T1 场景。旧截断素材 `movies/metroid-anyp-3666.inputlog` 不使用。

### 5.3 容差 manifest（`data/contract/tolerances.json`）

结构：`{"schema_version":"tolerances-v1","tolerances":[...]}`，默认空数组（全等）。v1 只允许一种规则 `lag_window`：

| 字段 | 含义 |
|---|---|
| `id` | kebab-case 唯一标识 |
| `kind` | 固定 `"lag_window"` |
| `segment` | `{"from_frame":N,"to_frame":M}`，本地帧闭区间 |
| `events` | 该窗口内允许发生相位偏移的事件 id 列表 |
| `max_shift_frames` | 非负整数：每对匹配事件的两侧帧号绝对差上限 |
| `reason` / `evidence` | 偏移原因与可复算依据（证据锚） |

判定语义：

- 窗口内、所列事件：按序匹配（同事件 id、数据相等），允许两侧帧号差 ≤ `max_shift_frames`，相对次序必须保持；
- 窗口内未列事件、窗口外全部事件、全部检查点状态：仍须帧号与值全等；
- 检查点帧的状态全等要求使窗口结束后的偏移必须收敛（终点重新相等）；贯穿多段的单向漂移必然在窗口外/检查点上失败；
- 未在 manifest 登记或未被场景引用的容差不得生效；比较器遇到未知 id、越界窗口、无效参数报错（退出码 2）。

## 6. 适配器接口

### 6.1 oracle 适配器

- 输入：场景记录；按 `input.kind` 选择既有 FCEUX 采集路径（`scenario_case` → `scenario_run.py` 解析 + `fceux_capture.py` 采集；`movie_slice` → `fceux_oracle.py` / `tas_replay_diff.py` 的 FCEUX 腿），原始采集保留在 `analysis/contract/<scenario>/raw/`。
- 采集前校验 `rom/Metroid (USA).nes` 的 sha256 与项目锚点一致；不一致报错（退出码 2），不产出观测流。
- 按 `observation_map.json` 的 `oracle` 规则把原始 RAM/trace 转成字段值与事件；地址、掩码、解码、检测器只在此实现；`mapping_version` 写入 header。
- 输出：`analysis/contract/<scenario>/oracle.jsonl`（规范观测流）；可另存原始 dump；失败退出码 2 并在 stderr 说明。
- 复用现有工具的确定性采集约定；同一输入连续多次采集的规范观测流字节相同。

### 6.2 实现适配器（启动参数导出）

- `game-shell-pc` 新增两个显式启动参数：`--contract-observe <scenario-id>` 与 `--contract-out <path>`（另可传 `--contract-build <label>`，验收运行由 runner 传入 `git rev-parse HEAD`）。
- 两个参数必须同时出现；缺一、未知 scenario id、IO 失败均报错退出码 2。参数缺省时程序行为、画面、音频、时序与现有版本一致（无环境变量开关；观测导出不进入生产热路径）。
- 实现按 `scenarios.json` 的场景输入逐帧回放（确定性固定 tick），在边界适配层把语义状态写成规范观测流：`state` 的字段 id 与 `events` 的事件 id/数据字段按映射表对照；阶段 0 被测实现是旧 `game-core` 时，读取旧实现状态的代码只放在 shell 的边界适配模块，不扩散进生产逻辑。
- 输出：`analysis/contract/<scenario>/impl.jsonl`；header 的 `emitter.kind` 为 `"impl"`。阶段 1 起新内核以自身语义模型产出同一 schema，不依赖本规格中的地址。
- 适配器必须 fail-loud：空缺字段不写默认值（由比较器判 `not_covered`）；出错不产出半截“通过”结果。

### 6.3 统一 CLI（`tools/contract/run.py`）

| 命令 | 作用 | 退出码 |
|---|---|---|
| `python3 tools/contract/run.py check` | 校验 `data/contract/*.json`：映射表条目的证据/规则/检测器注册、场景引用与范围、容差合法性（不需要仿真器） | 0 通过 / 2 清单错误 |
| `python3 tools/contract/run.py list` | 列出场景与类别 | 0 |
| `python3 tools/contract/run.py capture-oracle <scenario-id>` | 采集并写 oracle 规范观测流 | 0 / 2 |
| `python3 tools/contract/run.py capture-impl <scenario-id>` | 以启动参数驱动实现导出规范观测流 | 0 / 2 |
| `python3 tools/contract/run.py compare --scenario <id> --oracle <path> --impl <path>` | 比较两条流并写报告 | 0 match / 1 diverge 或 not_covered / 2 error |
| `python3 tools/contract/run.py run <scenario-id\|all> [--runs N]` | 端到端：采集两侧（默认 N=3 次确定性校验）→ 比较 → 报告 | 0 / 1 / 2 |
| `python3 tools/contract/run.py selftest` | 对合成观测流的单元/集成自测（schema、比较、容差、退出码） | 0 / 2 |

采集类命令失败（模拟器启动失败、ROM 校验失败、字段映射缺失、输入错误）一律退出码 2，不写出“通过”。

## 7. 比较器与报告

### 7.1 比较流程

```mermaid
flowchart TB
  A["读入 oracle / impl 规范观测流"] --> B["header 校验：schema_version、scenario、profile、input、frames、mapping_version"]
  B --> C["场景校验：引用字段/事件/容差/检查点合法"]
  C --> D["事件轴比较：按帧展开 observe_events，应用 lag_window 规则"]
  D --> E["检查点状态比较：checkpoints 帧上逐字段全等"]
  E --> F["确定性记录：--runs N 的流 sha 校验（若由 run 驱动）"]
  F --> G["首分歧分类 + 报告 JSON + 摘要"]
```

- 校验不过、流不完整、缺帧、重复帧、JSON 损坏 → `error`（退出码 2），报告中说明原因。
- 比较结果四类：`match`（声明项全部满足）、`diverge`（存在事件/状态不等，或超出容差窗口）、`not_covered`（声明字段在某检查点缺失，附缺失侧/字段/帧）、`error`。
- 总体判定：仅当所有声明比较均 `match` 且无 `not_covered` 时为 `pass`；任何 `diverge`/`not_covered` 时 `fail`（退出码 1）；`error` 时退出码 2。
- 首分歧分类：`event_mismatch`、`state_mismatch`、`missing_field`、`phase_tolerance_exceeded`、`missing_frame`、`header_mismatch`、`adapter_error`。

### 7.2 报告

每个场景输出 JSON 报告（`analysis/contract/<scenario>/report.json`），字段至少包含：

| 字段 | 内容 |
|---|---|
| `scenario` / `schema_version` | 场景 id、契约 schema 版本 |
| `status` | `pass` / `fail` / `error` 及四类细项 |
| `runs` | 每侧运行次数、各次流 sha256、构建标签（impl）、oracle 版本 |
| `checks` | 事件比较、检查点字段比较、容差应用记录（引用的容差 id 与窗口） |
| `first_divergence` | 帧号、类别、期望/实际（事件或字段值） |
| `not_covered` | 缺失侧、字段/事件、帧、原因 |
| `media` | 检查点截图路径与像素差统计（诊断，不参与判定） |
| `commands` | 复现命令与输入哈希 |

可读摘要写 stdout 并汇入基线报告。

### 7.3 确定性

验收运行默认 `--runs 3`：oracle 与实现各连续运行 3 次，规范观测流 sha256 必须逐次相同；不一致按 `error` 处理。报告的 `runs` 记录 3 个 sha 与构建信息。

### 7.4 T1 整片场景

`tier: "T1"` 的场景按同一比较流程跑完整片：事件轴/检查点（可为稀疏检查点）满足为 `match`；报告附 `ending_reached` 是否出现、`observe_events` 声明事件的总数对照。用户看录屏确认无异常属于人工验收记录，写入基线报告/阶段验收记录，不伪装成自动判定。

## 8. 阶段 0 交付物与验收

### 8.1 交付物

- `docs/spec/presentation-contract.md`（本规格）；
- `data/contract/observation_map.json` v1（已核实条目，含证据锚）；
- `data/contract/scenarios.json` v1（覆盖 §5.2 各类别或登记缺口）；
- `data/contract/tolerances.json` v1（默认空；有容差时逐条有理由与证据）；
- `tools/contract/`（`run.py`、`schema.py`、`oracle_adapter.py`、`compare.py`、`report.py` 与自测）；
- `game-shell-pc` 的启动参数观测导出（边界适配层）；
- `docs/findings/presentation-contract-baseline.md`（基线报告）；
- `docs/design/legacy-retirement-ledger.md`（旧架构退役账本，按宪章 §4 阶段 0 建立：切片映射、退役单元、1553 个既有测试的去向分类、旧核心冻结于 `f922c960`、共享依赖兼容约定）。

### 8.2 验收判据

1. `python3 tools/contract/run.py check` 通过：映射表所有引用条目 `verified` 且有证据锚、规则/检测器在适配器注册；场景引用合法；`tolerances.json` 参数合法。
2. `python3 tools/contract/run.py selftest` 通过：schema 校验、事件/状态比较、`lag_window` 规则、`not_covered`、`error` 与退出码 0/1/2 均有合成用例覆盖。
3. oracle 适配器至少完整跑通一个基线场景：从中断恢复后重跑仍可复现（`analysis/contract/<scenario>/raw/` 保留原始采集），连续 3 次流 sha 一致。
4. 实现侧启动参数导出至少完整跑通一个基线场景，连续 3 次流 sha 一致；参数缺省时既有行为回归通过（含旧测试与门禁）。
5. `compare` 能产出报告并正确给出首分歧分类与未覆盖清单；`run.py run <scenario|all>` 可端到端复现。
6. `docs/findings/presentation-contract-baseline.md` 已写入：逐场景状态、首分歧分类、缺口清单、运行命令、构建/oracle 信息；如实反映现状（阶段 0 不要求对齐全绿），不把缺口写成通过。
7. `docs/design/legacy-retirement-ledger.md` 已建账并复核（切片映射、退役单元、1553 测试分类、冻结与共享依赖兼容）。
8. 以上提交各工作包独立对抗复核 pass；提交前 `python3 gates/cli.py check` 无新增失败与静默跳过。

### 8.3 不属于阶段 0 验收的内容

- 场景全覆盖、T1 整片对齐、全部场景 T2 全绿（阶段 2 出口）；
- 新内核实现与 `architecture-boundary` 门禁（阶段 1）；
- 把契约测试台注册为阻断门禁（阶段 2 全绿后单独立门禁提交）；
- 现代渲染/音频后端与现代化改造（阶段 3）。

## 9. 与现有文档和纪律的关系

| 文档/纪律 | 关系 |
|---|---|
| [modern-rewrite-charter.md](../design/modern-rewrite-charter.md) | 上位宪章：本规格实现其 §2 等价口径与 §4 阶段 0 |
| [acceptance-paradigm.md](acceptance-paradigm.md) | T1 通关 + 视觉无异常、L4 smoke、声音事件级+人听的口径来源 |
| [verification-model.md](../design/verification-model.md) | T1/T2/T3 判据与相位偏移规则（有规则、可复算、有界、终点重新相等、单向漂移判失败） |
| `AGENTS.md` D3/D7、§3 证据纪律 | ROM/FCEUX 为基准；映射表每条结论带 A/B 级证据锚；行为空间无机械分母，场景覆盖声明性登记 |
| `docs/design/legacy-retirement-ledger.md`（阶段 0 交付物） | 阶段 0 建立；退役账本与契约覆盖互相引用 |
| `tools/` 现有工具 | 见 §3.2；本规格只包装复用，不改其判定口径 |
