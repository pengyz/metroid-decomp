# 表现层契约测试台规格（阶段 0）

> 状态：待用户评审（2026-12-16）。
> 上位：[现代化等价重写宪章](../design/modern-rewrite-charter.md) §2（表现层等价口径）、§4（阶段 0）。
> 配套：[现代化等价重写开发规划（阶段 0–4）](../design/modern-rewrite-development-plan.md)。

## 1. 目的与边界

本规格定义阶段 0 交付的**表现层契约测试台**：把玩家可观察的行为固化为可运行的契约，以 FCEUX 原版为基准，对实现（阶段 0 中是旧 `game-core`，阶段 1 起是新内核）做逐场景比较，输出可复核的对齐 / 分歧 / 未覆盖 / 错误报告。

等价判据沿用既有裁定（[acceptance-paradigm.md](acceptance-paradigm.md)、宪章 §2）：

- **T1 整片通关不变量**（最高验收，自动比较与人工录像确认并列）：TAS 整片 `run.py` 比较要求两侧均出现 `ending_reached`、声明事件逐类计数相等、`end_frame` 检查点状态全等（详见 §7.4）；缺失结局即 fail，不得记 match。用户看整片录屏确认无异常是人工验收记录，不由 `compare` 的 pass 代替；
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

- 新内核（`game-rules-nes`、`game-render` 等）的内部设计，阶段 1 另出规格；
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
| 实现适配器 | 现代内核经 `game-contract`（legacy 兼容内核经 `game-oracle` 的 `game-shell-pc` 宿主）以显式启动参数导出同 schema 的规范观测流；header 的 `emitter.tool` 兼容标识仍为 `game-shell-pc` |
| 观测映射表 | `data/contract/observation_map.json`：观测字段/事件 ↔ oracle 取证来源（地址与解码规则）+ 证据锚 |
| 检查点 | 场景声明做语义状态比较的本地帧号列表；事件序列时刻比较 |
| 未覆盖（not_covered） | 流结构合法，但场景声明的观测字段在某一侧检查点未出现，或声明的某个事件类型在整个场景中至少一侧完全未出现（含两侧均零次）（缺映射、缺字段、未产出）；两侧均出现但计数/次序/数据不符（含容差窗口内）判 `diverge`；与 `error`（结构不合法/缺帧/格式错）区分，见 §7.1 |
| 容差 manifest | `data/contract/tolerances.json`：已登记、可复算、有界的相位偏移规则 |
| 本地帧 | 场景内 1 基帧号；第 1 帧 = 场景第一帧输入采样并完成一次 tick 之后 |

## 3. 总体结构与数据流

```mermaid
flowchart LR
  SC["data/contract/scenarios.json<br/>场景清单"] --> ORA["oracle 适配器<br/>tools/contract/oracle_adapter.py"]
  SC --> IMP["实现适配器<br/>game-contract（modern）/ game-oracle 的 game-shell-pc（legacy）"]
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
| `crates/game-contract` | 现代实现适配器（`game-contract` 二进制）：契约清单唯一实现、`--contract-observe/out/mapping-version/build/scenarios` 观测导出、截图/音频日志；无 legacy `--poke`/`--start-*`，provisions 来自 manifest | 是 |
| `crates/game-oracle`（`game-shell-pc` bin） | legacy 实现适配器：旧核心差分宿主与旧 `--kernel legacy` 参数（迁移期回退，阶段 4 随包删除）；复用 `game-contract::manifest` | 是 |
| `crates/game-shell/game-shell-pc` | 仅平台库（窗口/输入/帧钟/PCM 音频输出）；不承载观测/契约/旧核心 | 是 |

### 3.2 复用的现有工具

| 现有工具 | 在测试台中的角色 |
|---|---|
| `tools/fceux_oracle.py` | 影片采集 `$0000-$07FF` 逐帧 dump 的采集原语（1 基帧号；默认 `--start 28` 的已知上电偏差只约束其自身报告口径） |
| `tools/scenario_run.py` + `tools/fceux_capture.py` | 场景 DSL 的唯一解析器与 FCEUX 逐帧输入/截图采集（`fceux_capture.py` 复用 `parse_scenario`/`expand_schedule`，不另写第二套解析） |
| `tools/tas_replay_diff.py` | 仅对已有 `.fm2` 的整片双侧回放报告（T1/T3 诊断；FCEUX 腿不能直接播 `.inputlog`，见下） |
| `tools/sem.py`、`tools/event_axis.py` | 现有列 / 段对照口径的来源；其语义列与段定义可迁入 `observation_map.json`；工具本身保留为诊断仪器 |
| `tools/l4_diff_run.py`、`tools/l4_fceux_judge.py`、`tools/fceux_capture.py` | 保真像素 smoke（既有 L4 门）；检查点截图可作为诊断附件纳入报告 |
| `tools/audio_assert.py` | 音频可听断言（阶段 2 音频切片复用；不在 v1 比较器内） |

测试台只包装这些工具的采集/回放能力，不改它们的既有判定口径；对既有工具的修正（如有）单独提交。

既有工具的能力边界（WP0.3 必须扩展或另写采集驱动，不得假定现成可用）：

- `tools/fceux_capture.py` 只采集 `plan["watch"]` 列出的地址（无 watch 时兜底 `$001D/$001E/$0074/$005A`），不读 `watch_range`，也不 dump 全 RAM；
- `tools/fceux_oracle.py` 只支持 `-playmovie` 播 `.fm2` 并 dump `$0000-$07FF` 全 RAM；`--start` 只影响 diff 的跳过口径，不做切片采集；
- `tools/tas_replay_diff.py` 的 FCEUX 腿要求 `.fm2`（`--movie` 或与 inputlog 同名），不能直接播 `.inputlog`；
- `tools/scenario_run.py` 的 FCEUX run 腿按 #322 已禁用，不能补位。

## 4. 规范观测流 schema v1（`presentation-contract-v1`）

### 4.1 基本约定

- 文件为 UTF-8 JSONL（LF 换行），一行一个 JSON object；第 1 行是 header，其后为本地帧 1..N 的 frame 记录，每帧恰好一行、无缺帧、无重复帧。
- 记录中不得出现墙钟时间、随机数、绝对路径、用户名等不确定内容；同一输入、同一构建连续多次运行输出字节相同（见 §7.3 确定性）。
- 规范序列化：JSON 对象键按 Unicode 码点字典序排序，分隔符紧凑（`,`、`:`，无空格），每行以 `\n` 结尾（含最后一行），UTF-8 无 BOM、无空行。§4.2/§4.3 的示例仅为可读性，键序不要求与示例一致。
- `frame` 为该帧所有更新完成之后的状态（帧末状态）；`events` 为该帧内产生的事件，按产生顺序排列。
- 观测值只允许 JSON 标量：`bool`、整数、字符串（枚举/标识符）。集合类观测（多个敌人、子弹等）不按实现内部槽位编号暴露；须以语义聚合或事件流表达，无法做到实现无关的登记为缺口（宪章 §2、§3.4）。

### 4.2 header 记录

```json
{"kind":"header","schema_version":"presentation-contract-v1","scenario":"case-001-start","profile":"fidelity","emitter":{"kind":"oracle","tool":"fceux-2.2.3","build":"fceux-2.2.3"},"input":{"source":"scenario_case","file":"cases/case-001-game-start-samus-interaction.txt","sha256":"...","start_frame":1,"end_frame":120},"frames":120,"mapping_version":"9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08"}
```

> 示例中的 `mapping_version` 为示意 SHA-256 值，真实值按 §4.2 计算。

| 字段 | 要求 |
|---|---|
| `kind` | 固定 `"header"` |
| `schema_version` | 固定 `"presentation-contract-v1"`；两侧必须一致 |
| `scenario` | 场景 id，必须存在于 `scenarios.json`；两侧必须一致 |
| `profile` | v1 只允许 `"fidelity"`；两侧必须一致 |
| `emitter` | `{"kind":"oracle"\|"impl","tool":字符串,"build":字符串}`；oracle 的 `tool` 记录实际仿真器版本（如 `fceux-2.2.3`），`build` 记采集脚本/ROM 版本标签；impl 的 `tool` 为 `game-shell-pc`，`build` 由 `--contract-build` 传入（验收运行由 runner 传 `git rev-parse HEAD`；省略记 `unknown`） |
| `input` | `source`（`movie_slice` 或 `scenario_case`）、`file`（仓库相对路径）、`sha256`（输入文件字节哈希）、`start_frame`/`end_frame`（输入侧 1 基帧范围） |
| `frames` | 本流包含的本地帧数；两侧必须一致。`movie_slice` 时等于 `end_frame - start_frame + 1`；`scenario_case` 时等于 DSL `frames` 指令声明的帧数（此时 `input.start_frame=1`、`end_frame=frames`） |
| `mapping_version` | 必填；= `data/contract/observation_map.json` 按 §4.1 规范序列化（去除根字段 `mapping_version` 若有）所得字节的 SHA-256 十六进制；oracle 适配器按此计算写入，实现侧由 `run.py` 经显式启动参数 `--contract-mapping-version <sha256>` 传入并原样照录（实现侧不读取也不校验 `observation_map.json`）；两侧必须一致且等于仓库当前映射表版本（由 `run.py`/比较器校验）；不一致判 `error`（退出码 2） |
| `alignment` | 可选，缺省 `{"pre_roll_frames":0}`；须等于场景 `oracle_alignment` 对应值（无则缺省）；两侧一致。v1 只有 `pre_roll_frames`（仅 `scenario_case` 可非 0；`movie_slice` 必须缺省/0） |

### 4.3 frame 记录

```json
{"kind":"frame","frame":1,"state":{"flow.mode":"title","player.health":99,"player.position_x":0},"events":[{"type":"game_mode_changed","data":{"mode":"title"}}]}
```

| 字段 | 要求 |
|---|---|
| `kind` | 固定 `"frame"` |
| `frame` | 本地帧号，1..N 连续递增；与两侧必须一致 |
| `state` | 观测字段 id → 标量值；应包含场景 `observe_fields` 声明的字段（在检查点帧上）；缺失字段不写默认值，由比较器记 `not_covered`；可含额外字段（未被声明则不比较） |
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
- 观测字段/事件的新增、改名、类型变化、语义变化必须提升 `schema_version` 并复核；不得在原地改义；`mapping_version` 由内容哈希自动变化，任何语义/地址/规则修改都自动反映在 header 中。
- 观测字段 id 采用 `<域>.<名字>` 形式，域段取自固定集合 `player|flow|world|enemy|item|audio|system`；`run.py check` 据此机械校验 T1 的玩家/流程语义字段声明（见 §7.4）：`observe_fields` 除 `flow.mode` 外至少有一个 id 以 `player.` 或 `flow.` 开头，否则清单错误（退出码 2）。
- 派生扩展无法可靠映射到 oracle 的项列作缺口，不得编造规则或默认值。

### 4.4.1 派生多槽字段与采集地址（`since: "s3"`）

- `oracle.rule: "derived"` 的字段可声明 `oracle.addresses`：非空字符串列表，每项为单点 `"0xNNNN"` 或闭区间 `"0xNNNN-0xMMMM"`（`NNNN<=MMMM`），必须按地址升序且段间不重叠；`schema.py` 机械校验，`oracle_adapter.capture_addresses` 将其展开为逐字节采集地址（既有的 8 个派生字段同样声明各自的精确地址，未声明的 derived 清单自检失败）。
- 多槽派生字段编码冻结（`type: "str"`）：槽间用 `|` 连接；槽内按固定字段序输出十进制字节（0..255），逗号 `,` 分隔，不带前导零、`0x` 前缀或符号；**空槽输出其原始残留字节**，不做清零/省略。
  - `enemy.slots`：6 槽，每槽 32 字段 `status,type,x,y,hi,health,data05,data0a,movement_index,union_06,delay,data0d,prev_status,weapon_action,special_attributes,is_hit,anim_frame,anim_index,anim_delay,reset_anim_index,radius_x,radius_y,speed_x,speed_y,speed_subpixel_x,subpixel_y,subpixel_x,accel_y,accel_x,jump_displacement,data1f,spare1c`。
  - `enemy.projectile_slots`：6 槽，复用同一 32 字段顺序与编码。
  - `enemy.explosions`：4 槽，每槽 13 字段 `status,y,x,data05,delay,quantity,radius_y,radius_x,anim_frame,anim_delay,reset_anim_index,anim_index,hi`。
  - `enemy.skree_projectiles`：4 槽，每槽 `die_delay,y,x,hi`。
  - `enemy.mellows`：4 槽，每槽 `status,y,x,hi,attack_state,attack_timer,is_hit`。
  - `enemy.pipe_bug_holes`：4 槽，每槽 `status,enemy_slot,y,x,hi`（空槽 status=255）。
- 采集地址段：`enemy.slots` `0x0400-0x045F` + `0x6AF4-0x6B53`；`enemy.projectile_slots` `0x0460-0x04BF` + `0x6B54-0x6BB3`；`enemy.explosions` `0x04C0-0x04DF` + `0x6BB4-0x6BD3`；`enemy.skree_projectiles` `0x00A0-0x00AF`；`enemy.mellows` `0x00B0-0x00CF`；`enemy.pipe_bug_holes` `0x0728-0x0747`。
- 有符号 8 位语义字段（`speed_x/speed_y/accel_y/accel_x`）以补码字节 0..255 输出；`data05/data1f` 分别为行为位字段与接触响应字节的编码边界。Rust modern observer 与 Python oracle adapter 必须产出逐字符相同的字符串（双端共用固定字面量向量测试）。`enemy_killed` 继续保持既有检测语义（帧边界 status 非 3→3，`enemy_type` 取该帧 type），不因新增字段改变。

### 4.4.2 道具字段编码（`since: "s4"`）

- `player.energy_tanks`（`type: "int"`, `ram_u8`, `$6877`）：能量罐原始计数（0..=6 对应语义值）；modern 取 `Sim::energy_tank_count()`（无玩家为 0）。
- `item.power_up_slots`（`type: "str"`, `derived`, `0x0748-0x0757`）：两槽按槽 0/1 顺序各输出 4 字节 `type,y,x,hi`（地址 `+0..+3`），槽间 `|`、槽内 `,`；空槽 `type=255`，其余字节按实际残留输出（不清零）；modern 以 `PowerUpSlot { kind, y, x, name_table }` 同格式投影（空 kind→255）。
- `item.history`（`type: "str"`, `derived`, `0x6886-0x6986`）：oracle 读 `$6886` 字节计数 N（须为偶数且不超过历史区 256 字节，否则 fail-loud），取 `$6887..$6887+N` 原始字节按每字节两位小写十六进制拼接、无分隔无前缀；N=0 为空串。modern 按 `ItemId` 的 `CreateItemID` 两字节编码（`b0=((map_x&7)<<5)|(map_y&0x1F)`、`b1=((kind<<2)&0xFC)|(map_x>>3)`）逐件输出，与 oracle 同格式。
- `item_collected` 事件在 modern 侧支持（`events_json` 输出 `{"total": 条目数}`）；同帧多次历史追加只发一个最终 `total`（Task 6 聚合）。契约 `EVENT_ORDER`/`LEGACY_EVENT_ORDER` 名称不变。

### 4.4.3 流程与世界进度字段（`since: "s5"`）

- `world.kraid_status` / `world.ridley_status`（`int`, `ram_u8`）：Kraid/Ridley 雕像/击败状态原始字节，modern 取 `Sim::kraid_status()`/`Sim::ridley_status()`（`ProgressState` 投影）。
- `world.bridge_spawned`（`bool`, `ram_bool`）：桥生成标记，modern 取 `Sim::bridge_spawned()`。
- `world.mother_brain_status`（`int`, `ram_u8`）：MotherBrain 状态枚举原生值（0..10），modern 取 `Sim::mother_brain_status()`。
- `world.end_timer`（`int`, `ram_u16le`）：EndTimer 两字节 BCD 原始值，modern 按 `low | high<<8` 输出（`Sim::end_timer()`）；未启动/默认值为高字节 `$FF`、低字节 `0` 的语义投影。
- `flow.title_routine`（`int`）：TitleRoutine 当前值（含 255 未进标题）；`flow.ending_kind`（`int`）：当前 EndingType（未进入/重启后为 0）；`flow.at_ending`（`bool`）：结局场景标记（`AtEnding != 0`）。modern 分别取 `Sim::title_routine()`/`ending_kind()`/`at_ending() != 0`；`ending_reached{ending_kind}` 与 `password_submitted{accepted}` 事件在 modern 按 `EVENT_ORDER`（`ending_reached` 在前、`password_submitted` 在末）输出。现代观测器同时支持既有 `area_changed{area}`/`room_entered{area,room}` 事件：按上一观测帧的 area/room 差分推导（与 legacy `detect_events` 同条件：room 变化且当前 `flow.mode == game` 才发 `room_entered`），确保 `password-justin` 等场景可被 modern 观测；新的 `GameEvent` 仅承载 Sim 内部事件，差分类事件不进入 `GameEvent`。

### 4.4.4 音频事件（`since: "s6"`）

- `sfx_triggered` 事件在 modern 侧支持：`sfx_used[0..3]` 按 `SQ1/SQ2/TRI` 顺序编码占用字节，输出 `{"channel":1..3}`；条件与 legacy detector 相同——上一观测帧该槽为 0 且当前帧非 0，按 `EVENT_ORDER` 排序；同帧多通道按 channel 升序稳定输出。未声明 `observe_events` 时不派生该事件；本切片不新增 `music_started` 契约事件。
- Sim 每帧产生 `SoundFrame { writes: Vec<ToneWrite>, sfx_used: [u8;3], music_started: Option<MusicId> }`（语义写流，不含 NES 地址）；`--audio-dump`/`--audio-log` 将该写流逐条映射到平台寄存器写并调用 `AudioSink::frame_boundary()`；audio-log 为 legacy 相同 JSONL 格式（`frame` + `writes` 的 `[地址字符串, 值]` 列表），`writes` 与 `SoundFrame.writes` 逐条一一对应。音乐切换以达到语义单测/WAV 人听验证为准，不扩充观测量。

### 4.5 事件目录 v1（初始集）

事件 id 与数据字段以 `observation_map.json` 的 `events` 条目为准；v1 必须覆盖以下类别，每类至少登记一条可用事件：

| 类别 | 事件示例 | 说明 |
|---|---|---|
| 流程 | `game_mode_changed`、`ending_reached` | 模式切换、到达结局 |
| 世界 | `room_entered`、`area_changed`、`door_opened`、`elevator_used` | 房间进入、关卡/区域切换、门、电梯 |
| 玩家动作 | `player_jumped`、`player_shot`、`player_missile_fired`、`player_bomb_placed` | 动作时刻 |
| 战斗 | `enemy_hit`、`enemy_killed`、`player_damaged`、`player_died`、`player_respawned` | 受击、击杀、死亡重生 |
| 道具 | `item_spawned`、`item_collected` | 掉落与拾取 |
| 音频 | `music_started`、`sfx_triggered` | 音乐/音效触发 |
| 流程文本 | `password_submitted` | 密码提交（结果字段） |

事件数据字段须为语义值（布尔/整数/枚举字符串），不得出现 NES 地址或实现内部槽位号。
- `sfx_triggered` 的 modern 观测语义（触发条件、排序、逐帧写流）见 §4.4.4。
- `area_changed` 的 data 为 `{"area":"int"}`（语义区域 id，如 Brinstar/Norfair/Kraid/Tourian 对应的语义取值），表示关卡/区域切换（区域语义值变化，含电梯跨区）；`game_mode_changed` 只表示模式切换（标题/游戏/密码/结局等），不得代替关卡切换事件。

### 4.6 帧号与已知边界

- `movie_slice` 场景的本地帧 1 = 源 movie 帧 `start_frame`；输入范围为闭区间 `[start_frame, end_frame]`，两侧流都只含该范围内的帧。
- `scenario_case` 场景的本地帧与既有场景 DSL 口径一致：DSL `frames` 指令给出帧数 N，第 N 帧按键在第 N 次输入采样时生效，随后完成一次完整 tick；`tools/scenario_run.py` 的 `parse_scenario`/`expand_schedule` 是唯一解析器。采样表、预卷与复位命令计数均按该解析器口径，header 的 `frames=N`、`input.start_frame=1`、`end_frame=N`。
- 两侧本地帧语义必须一致：本地帧 f（1..N）= 第 f 次场景输入采样在本地帧 f 生效、随后完成一次完整 tick 的帧末状态（实现侧只按此定义运行，不套用 oracle 的预热/相位参数）。oracle 侧的启动相位差以场景 `oracle_alignment`（§5.1）登记并在 header 照录；默认 `pre_roll_frames=0`；任何非零值必须附证据，且不得用未登记的偏移把分歧吸收为相位。
- 帧号换算（仅 oracle 采集/对齐使用）：`scenario_case` 下，局部帧 f（1..N）对应 oracle 原始采集帧 `raw(f) = pre_roll_frames + f`，场景输入第 s 个采样（DSL 第 s 个采样）在 oracle 原始帧 `raw_input(s) = pre_roll_frames + s` 应用；oracle 原始帧 1..pre_roll_frames 为预热帧，只做模拟器初始化或不在场景帧轴上的全局复位，不应用任何场景输入采样、fixture、hold 或截图。故 `pre_roll_frames` 是唯一的相位参数（`input_shift` 在 v1 不存在）；两侧本地帧 1 都必须是第 1 个场景输入采样生效后完成一次 tick 的帧末状态，`pre_roll_frames` 不得改变该语义。
- `movie_slice` 下，局部帧 f 对应源 movie 帧 `start_frame + f - 1`（`1 ≤ f ≤ end_frame - start_frame + 1`）；oracle 与实现都必须从源 movie 帧 1 起回放（或从经已校验等价的快照恢复）到局部帧 1，源帧 1..start_frame-1 的前缀回放不登记为 `pre_roll_frames`（该场景 `oracle_alignment.pre_roll_frames` 必须为 0/缺省）；场景输入第 s 个采样 = 源帧 `start_frame + s - 1` 的输入，最后一个采样即 `end_frame` 的输入（应用后完成 tick 并记录为该局部帧）；不得应用 `end_frame` 之后的输入或记录其后的帧。
- `scenario_case` 的所有场景帧轴事件（输入采样、`fixture`、`hold`、截图/检查点采集等）统一绑定场景帧号 f；oracle 采集时整体平移 P（局部帧 f 对应 raw(f)=P+f，场景事件在 raw 帧 P+f 应用）；预热帧 1..P 只做模拟器初始化或不在场景帧轴上的全局复位，不执行任何 case 的 `fixture`/`hold`/输入采样/截图。
- FCEUX 已知启动相位（`docs/findings/fceux-capture-input-fix.md` 记录的 `fceux_capture --shift -2`、input-conflict 的 `--shift 20`、elevator 两案多组 shift（0/+20/+30）未通）是历史工具参数，不是已定义的对齐模型。WP0.3 必须对 `case-password-justin`、`case-mechanism-input-conflict`、`case-elev-norf-room-load`、`case-elev-norfair-transition` 逐案实测非负 `pre_roll_frames` 能否复现可解释的启动相位；若不能，不得引入未登记字段或沿用旧 `--shift` 语义，须提交规格修订（新增有界、可复算的相位参数，附证据并经独立复核/用户裁定）后才可使用；在此之前该场景以 `not_covered`/缺口登记，不得进入 T2 基线。
- `movie_slice` 若 FCEUX 影片回放存在启动相位差，由 oracle 驱动从源 movie 帧 1 起完整重放（含前缀）消除；不得跳过前缀或把历史 `DEFAULT_START`/`--start` 偏移当作对齐。若仍有无法由前缀回放消除的固定偏移，登记缺口并走上述规格修订路径，不得静默平移。
- 截图按 `raw(f)`（`movie_slice` 为源帧）对齐；`oracle_alignment.evidence` 须记录实测依据。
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
| `oracle_alignment` | 可选，仅 `scenario_case`：`{"pre_roll_frames":P,"evidence":"..."}`（P≥0；缺省/0 无需 evidence）；oracle 侧启动相位预热帧数登记，非零必须附证据（见 §4.6）；`movie_slice` 不得非零；只影响 oracle 原始采集帧号，不改变本地帧语义与编号 |
| `observe_fields` | 观测字段 id 列表；可空 |
| `observe_events` | 事件 id 列表；可空 |
| `checkpoints` | 本地帧号列表（在该帧比较 `observe_fields`）；可空（仅比事件） |
| `shot_range` | 可选 `[from_frame,to_frame]`（本地帧号闭区间）：逐帧落盘截图（FCEUX PNG + modern `.rgb`，与 `checkpoints` 取并集）；用于逐帧渲染对拍/人看 |
| `frame_compare` | 可选 `{"from_frame":F,"to_frame":T,"shift":S}`（`shift` 缺省 0）：对 `F..=T` 每一帧比较 `observe_fields` 全字段（impl 侧取 `frame+shift`），报告增加 `kind:"frame_fields"` check；差异按连续帧合并 runs 并逐差异帧给 `state_mismatch` divergence。`shift` 仅用于显式登记已知相位差的场景，不默认放宽。可选 `phase_tolerance: {"frames": 0|1, "fields": [...], "reason": "...", "evidence"?: "..."}`（用户 m31185 裁定，仅 ≤1 帧相位，见 §7.1） |
| `tolerance_ids` | 容差 manifest 条目 id 列表；可空（默认全等） |
| `media` | 可选：`{"screenshot_frames":[...]}`，诊断用 |
| `notes` | 输入素材来源、已知缺口说明 |

约束：`observe_fields` 与 `observe_events` 至少一项非空；所有被引用的字段/事件必须在映射表中为 `verified`；`checkpoints` 落在帧范围内；`shot_range` 须为恰两整数 `from_frame<=to_frame` 且落在 `start_frame..=end_frame`；`frame_compare` 的 `from_frame/to_frame` 为闭区间（`from_frame<=to_frame`、落在帧范围内），`shift` 为整数且区间加 shift 后仍在帧范围内；`frame_compare.phase_tolerance` 可选（若出现必须为对象，`null` 拒绝），只允许键 `{frames, fields, reason, evidence}`，`frames` 为 int 且仅 0/1，`fields` 为非空字符串列表且每项 ⊆ 该场景 `observe_fields`，`reason` 非空且匹配证据指针 `known-gap N` / `XX:XXXX` / `fN` 之一（各指针须独立成词：前后不得为字母数字；ASM 地址用大写十六进制、帧号用小写 `f`），`evidence` 若给须非空字符串；`tolerance_ids` 条目必须存在且引用容差的场景 `checkpoints` 含 `end_frame`（见 §5.3）；`oracle_alignment` 仅 `scenario_case` 可登记、`pre_roll_frames` 非零须有证据、`movie_slice` 须缺省或 0；`input` 为 `scenario_case` 时 `start_frame/end_frame` 可省略（按 §4.6 解析器口径填入 header）；输入文件必须存在且哈希可计算。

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

- 电梯族 `case-elev-norf-room-load` / `case-elev-norfair-transition`：在 oracle 预热相位（§4.6）经实测可复现前不纳入 T2 基线，登记为缺口（WP0.3 任务）。
- 100% 整片素材 `movies/lordtom-metroid-100p.fm2`：> 【2026-12-21 更正】FCEUX 原生可回放并实测到结局（`docs/findings/tas-fceux-wine.md`）；`movie_sched` fm2 自检已通过（120,540 帧 P1 零容差）；素材作为核心测试物料入库（`movies/README.md`）。接入 T1 场景仍待新内核整片对拍时进行。旧截断素材 `movies/metroid-anyp-3666.inputlog` 不使用。
- T1 整片 any%（`movies/eien86-6725M.inputlog`）：当前无同名 `.fm2`，不能走 `fceux_oracle.py -playmovie`；WP0.3 必须交付可行 oracle 输入路径（见 §6.1），若两条路径均不可行，须报 lead/用户裁定并把 T1 从阶段 2 硬出口调整，不得静默保留不可执行出口。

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

判定规则（可执行语义，比较器实现必须逐条满足）：

- 窗口 `[from_frame, to_frame]` 含两端；容差只作用于窗口内且只作用于 `events` 列出的声明事件类型；窗口内未列事件、窗口外全部事件仍须帧号与数据全等，不因窗口存在而放宽。
- 每一类被容差覆盖的事件在窗口内按出现次序一对一匹配：该类型的第 k 个 oracle 事件匹配该类型的第 k 个 impl 事件（不跨类型、不跨窗口）；匹配对 `|oracle_frame - impl_frame| <= max_shift_frames`；匹配对的 `data` 必须相等；同一类事件的相对次序必须保持（对任意 k<k'，不得出现匹配对帧序反转）。
- 任一侧该类型事件数不同、某事件缺失、数据不等、次序反转或超出 `max_shift_frames` → `diverge`（首分歧分类 `phase_tolerance_exceeded` 或 `event_mismatch`）；窗口内该类型在任一侧缺失或数量不等也一律 `diverge`，不记 `not_covered`（`not_covered` 仅用于整场景至少一侧完全未出现，见 §7.1）。
- 任何声明 `tolerance_ids` 的场景，`checkpoints` 必须包含 `end_frame`；并且每个容差窗口的 `to_frame` 之后的首个检查点必须存在并做场景声明 `observe_fields` 全部字段的状态比较且全等（`to_frame == end_frame` 时以 `end_frame` 检查点本身为准；`to_frame` 不得超出 `end_frame`）。终态/检查点不等 → `diverge`（`state_mismatch`），不因任何容差豁免；由此「终点整页重新相等、单向漂移必败」成为机械判据。
- 容差只用于事件相位，不能用于检查点状态字段；多个窗口按帧序不重叠（重叠或越界 → 清单错误，退出码 2）；`tolerances.json` 缺失即清单错误（退出码 2），默认空数组等价于无容差。
- `selftest` 必须覆盖测试向量：①窗口内 ±1 帧匹配通过；②单对超 `max_shift_frames` 失败；③窗口内少/多一个事件失败；④次序反转失败；⑤窗口后 `end_frame` 状态不等失败；⑥窗口外事件被豁免偏移时失败；⑦重叠/越界窗口清单错误。

## 6. 适配器接口

### 6.1 oracle 适配器

- 输入来源与采集：`scenario_case` 走 `scenario_run.py` 解析 + FCEUX Lua 采集驱动；`movie_slice` 走 FCEUX 回放驱动（`.fm2` 可用 `fceux_oracle.py -playmovie`，起始切片在驱动内按 §4.6 重编号）；原始采集保留在 `analysis/contract/<scenario>/raw/`。
- 采集驱动必须覆盖映射表声明的全部地址：不得依赖 case 的 `watch` 列表；`watch_range` 与映射中任意地址（含不在 `watch` 的地址）都必须可产出；实现可扩展现有 `tools/fceux_capture.py` 或新增 `tools/contract/oracle_driver.py`，其输出（逐帧 RAM 全量或映射地址全集）满足 schema 生成需要。
- T1 any% oracle 输入路径：`movies/eien86-6725M.inputlog` 无同名 `.fm2`，不得假定 `fceux_oracle.py -playmovie` 可用。WP0.3 必须交付其一并实测出完整 oracle 流：(a) 由 inputlog 生成并逐帧校验 FCEUX 可播 `.fm2`；或 (b) FCEUX Lua 驱动按 inputlog 逐帧注入输入并落逐帧 RAM。两者都不可行时按 §5.2 报告并请用户裁定，不得保留不可执行出口。
- 采集前校验 `rom/Metroid (USA).nes` 的 sha256 与项目锚点一致；不一致报错（退出码 2），不产出观测流。
- 按 `observation_map.json` 的 `oracle` 规则把原始 RAM/trace 转成字段值与事件；地址、掩码、解码、检测器只在此实现；header 写入 `mapping_version`（§4.2 计算式）。
- 输出：`analysis/contract/<scenario>/oracle.jsonl`（规范观测流）；可另存原始 dump；适配器/IO/模拟器失败退出码 2 并在 stderr 说明。采集成功但某字段/事件在该流中未产出（结构合法）→ 由比较器按 §7.1 分类（字段缺失或事件整场景至少一侧完全未出现 → `not_covered`；两侧均有但计数/次序/数据不符 → `diverge`），不是采集错误。
- 复用现有工具的确定性采集约定；同一输入连续多次采集的规范观测流字节相同。

### 6.2 实现适配器（启动参数导出）

- 现代实现适配器为 `game-contract` 二进制（legacy 兼容适配器为 `game-oracle` 构建出的 `game-shell-pc` bin，保留原参数至阶段 4）：`--contract-observe <scenario-id>`、`--contract-out <path>`、`--contract-mapping-version <sha256>`，以及可选 `--contract-build <label>`（省略记 `unknown`，验收运行由 runner 传入 `git rev-parse HEAD`）。header 的 `emitter.tool` 字段保留兼容标识 `game-shell-pc`（字段名/值不变，不随二进制重命名自动改）。
- `--contract-observe`、`--contract-out` 与 `--contract-mapping-version` 必须同时出现；`--contract-mapping-version` 由 `run.py` 按 §4.2 计算后传入，实现原样写入 header、不读取也不校验 `observation_map.json`；缺失、非 64 位十六进制由实现侧报错退出码 2，与仓库当前映射表版本不一致由 `run.py`/比较器校验判 `error`（退出码 2）。缺一、未知 scenario id、采集/导出/IO/参数错误均报错退出码 2；结构合法的流中缺少声明字段/事件由比较器按 §7.1 分类（字段缺失或事件整场景至少一侧完全未出现 → `not_covered`；两侧均有但计数/次序/数据不符 → `diverge`）（退出码 1）。参数缺省时程序行为、画面、音频、时序与现有版本一致（无环境变量开关；观测导出不进入生产热路径）。现代 `game-contract` 不提供 legacy `--poke`/`--start-*`/`--kernel`，初始状态只通过 `scenarios.json` 的 `provisions`（显式 manifest）表达。
- 实现适配器必须支持所有场景类型的输入回放：`scenario_case` 经唯一 DSL 解析器展开；`movie_slice` 与 T1 any% 整片的输入由 `run.py` 统一转换：`.inputlog` 经 `tools/movie_ref/movie_sched.py --format sched` 转成 `.sched`（覆盖源帧 1..end_frame，含 1..start_frame-1 前缀）后传给 shell 的 `--tas-sched`；`.fm2` 输入先经 `tools/movie_import.py convert` 转 `.inputlog` 再转 `.sched`（转换链逐帧保真并在报告中记录每步 sha256、工具与产物 sha256）；shell 也可直接读取 `.inputlog`。实现侧从源帧 1 起回放，到源帧 `start_frame` 才把该帧记为本地帧 1 并开始写 `impl.jsonl`；不得要求人工无记录转换。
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

- **判定分类与退出码**：
  - `error`（退出码 2）：流结构不合法（JSON 解析失败、header 字段缺失/类型错、`frames` 与记录数或 input 范围不符、缺帧、重复帧、多余行、`mapping_version` 不一致）或清单错误（未知场景/容差 id、越界/重叠窗口）或适配器/IO/模拟器失败。
  - `not_covered`（退出码 1）：流结构合法，但场景声明的某字段在一侧检查点未出现（省略），或声明的某个事件类型在整个场景中至少一侧完全未出现（含两侧均零次）；缺失字段不写默认值。
  - `diverge`（退出码 1）：两侧均有值但不等（帧号、状态字段值、事件数据、次序或次数）；容差窗口超限。
  - `match`（退出码 0）：所有声明字段/事件/检查点满足。
- 总体判定：仅当所有声明比较均 `match` 且无 `not_covered` 时为 `pass`（退出码 0）；任一 `diverge` 或 `not_covered` 为 `fail`（退出码 1）；任一 `error` 为 `error`（退出码 2）。`compare` 单场景同此退出码。
- 事件判定：声明的某一事件类型在整场景中至少一侧完全未出现 → `not_covered`；两侧在全场景均有出现，但计数/次序/数据不符或容差窗口内相位超限/窗口内缺失 → `diverge`。
- 逐帧字段比较（`frame_compare`）：对 `from_frame..=to_frame` 每帧比较场景声明的 `observe_fields`（impl 取 `frame+shift`）；任一字段不等即该帧 `state_mismatch`（divergence 带 `frame_compare:true` 与 `impl_frame`），按连续差异帧合并为 `runs`（含 `from_frame/to_frame/fields`，`run_count`）；字段任一帧缺失记 `not_covered`；无差异记 `status:"match"`。检查项为 `{"kind":"frame_fields", ...}`。
- 相位放宽（`phase_tolerance`，用户 m31185 裁定；默认不声明，strict 判定不变）：`frame_compare` 可声明 `{"frames": 0|1, "fields": [...], "reason": "<证据指针>", "evidence"?: "..."}`，字段约束见 §5.1。`functional.fields` 只列声明的 `phase_tolerance.fields`（未声明字段由 `undeclared_offset: 0` 表达）；`reason` 的证据指针须独立成词、区分大小写（`known-gap N` / 大写十六进制 `XX:XXXX` / 小写 `fN`）；`phase_tolerance: null` 拒绝（缺省=未声明）。strict 的 `status/result/first_divergence` 与退出码不变；`frame_fields` check 增加 `"functional": {"status","frames","offset","undeclared_offset":0,"fields":{fid:{"status"}}}`，报告增加 `functional_result`（未声明 `phase_tolerance` 时 `functional_result = strict result`）。functional 判定：**未声明**字段逐帧严格（`impl` 取 `frame+shift`，offset=0）；**声明**字段共用同一全窗统一整数 offset `k ∈ [-frames, +frames]`（跨字段跨帧统一，`o_state[fid][frame] == i_state[fid][frame+shift+k]` 用 `_value_equal`，impl 帧越界按不匹配处理）；缺失字段按 `not_covered`；无任何统一 `k` 可对齐 → `diverge`。`compare.exit_code` 仍以 strict `result` 为准；`run` 与 `compare` CLI 可选 `--functional-exit`（仅 strict `diverge` 且 `functional_result=="match"` 时退出码 0，默认不带参数退出码不变）。
- 首分歧分类：`event_mismatch`、`state_mismatch`、`missing_field`、`missing_event`、`phase_tolerance_exceeded`、`missing_frame`、`header_mismatch`、`adapter_error`。

### 7.2 报告

每个场景输出 JSON 报告（`analysis/contract/<scenario>/report.json`），字段至少包含：

| 字段 | 内容 |
|---|---|
| `scenario` / `schema_version` | 场景 id、契约 schema 版本 |
| `status` | `pass` / `fail` / `error` 及四类细项 |
| `functional_result` | 功能判定（`match`/`diverge`/`not_covered`/`error`）：未声明 `phase_tolerance` 时等于 `result`；声明时按 §7.1 放宽规则重新判定（顶层 `status/result/first_divergence` 仍为 strict） |
| `runs` | 每侧运行次数、各次流 sha256、构建标签（impl）、oracle 版本 |
| `checks` | 事件比较、检查点字段比较、容差应用记录（引用的容差 id 与窗口） |
| `first_divergence` | 帧号、类别、期望/实际（事件或字段值） |
| `not_covered` | 缺失侧、字段/事件、帧、原因 |
| `media` | 检查点/`shot_range` 截图路径（FCEUX PNG + modern `.rgb`）与像素差统计（诊断，不参与判定）；逐帧渲染对拍用 `tools/contract/render_compare.py`（裁切+调色板映射+逐像素 diff，报告型，`--fail-on-diff` 才失败） |
| `commands` | 复现命令与输入哈希 |

可读摘要写 stdout 并汇入基线报告。

### 7.3 确定性

验收运行默认 `--runs 3`：oracle 与实现各连续运行 3 次，规范观测流 sha256 必须逐次相同；不一致按 `error` 处理。报告的 `runs` 记录 3 个 sha 与构建信息。

### 7.4 T1 整片场景

`tier: "T1"` 的场景必须满足：

- `observe_events` 必须声明 `ending_reached`，并且至少各声明一个覆盖宪章 §2 T1 计数四类的事件：关卡（`area_changed`）、道具（`item_collected`）、击杀（`enemy_killed`）、换房（`room_entered`）；`checkpoints` 必须包含 `end_frame`；
- `observe_fields` 必须非空，且 `end_frame` 检查点位于 `checkpoints` 中；`end_frame` 检查点比较的声明字段须包含结局相关语义字段（v1 至少 `flow.mode`；映射表若登记结局类别字段如 `flow.ending_kind` 一并列入）以及至少一个 `flow.mode` 之外、以 `player.` 或 `flow.` 开头的玩家/流程语义字段（`run.py check` 按 §4.4 前缀规则机械校验）；
- 上述声明由 `run.py check` 校验，T1 场景缺声明即清单错误（退出码 2），不得进入 T1 比较；
- 比较器要求：两侧均出现 `ending_reached`（整场景任一侧完全未出现 → `not_covered`；两侧均有但计数/次序/数据不符 → `diverge`）、两侧 `observe_events` 声明的事件逐类计数相等（含上条四类与 `ending_reached`）、`end_frame` 检查点所比较的场景声明 `observe_fields` 全部字段值全等、事件轴按 §7.1 规则匹配；
- 上述任一项不满足即 `fail`，不得将「是否出现结局」仅写入报告；
- `ending_reached` 的 `data` 记录结局类别（如 `ending_kind`）；
- 用户看整片录屏确认无异常是人工验收记录（写入基线报告/阶段验收），不由 `compare` 的 `pass` 代替或反证。

## 8. 阶段 0 交付物与验收

### 8.1 交付物

- `docs/spec/presentation-contract.md`（本规格）；
- `data/contract/observation_map.json` v1（已核实条目，含证据锚）；
- `data/contract/scenarios.json` v1（覆盖 §5.2 各类别或登记缺口）；
- `data/contract/tolerances.json` v1（默认空；有容差时逐条有理由与证据）；
- `tools/contract/`（`run.py`、`schema.py`、`oracle_adapter.py`、`compare.py`、`report.py` 与自测；如新增采集驱动 `oracle_driver.py` 或扩展既有采集工具，在报告中写明）；
- `game-contract`（modern）/ `game-oracle` 的 `game-shell-pc`（legacy）的启动参数观测导出（边界适配层）；
- `docs/findings/presentation-contract-baseline.md`（基线报告）；
- `docs/design/legacy-retirement-ledger.md`（旧架构退役账本，按宪章 §4 阶段 0 建立：切片映射、退役单元、1553 个既有测试的去向分类、旧核心冻结于 `f922c960`、共享依赖兼容约定）。

### 8.2 验收判据

1. `python3 tools/contract/run.py check` 通过：映射表所有引用条目 `verified` 且有证据锚、规则/检测器在适配器注册；场景引用合法；`tolerances.json` 参数合法。
2. `python3 tools/contract/run.py selftest` 通过：schema 校验、事件/状态比较、`lag_window` 规则、`not_covered`、`error` 与退出码 0/1/2 均有合成用例覆盖。
3. oracle 适配器至少完整跑通一个基线场景：连续 3 次采集/生成的规范观测流 sha256 逐次相同，且重新采集（不依赖上次产物缓存、重新走采集路径）结果一致（`analysis/contract/<scenario>/raw/` 保留原始采集）；至少一个映射字段（其地址不在该 case 的 `watch` 列表内）被正确产出；elevator 族相位对齐若成立须连续 3 次可复现，未对齐按 §5.2 登记缺口并在基线报告列明（不阻塞阶段 0 出口）。
4. 实现侧启动参数导出至少完整跑通一个基线场景，连续 3 次流 sha 一致；参数缺省时既有行为回归通过（含旧测试与门禁）。
5. `compare` 能产出报告并正确给出首分歧分类与未覆盖清单；`run.py run <scenario|all>` 可端到端复现。
6. `docs/findings/presentation-contract-baseline.md` 已写入：逐场景状态、首分歧分类、缺口清单、T1 自动判据读数（`ending_reached`/关卡·道具·击杀·换房逐类计数/`end_frame` 字段状态）、运行命令、构建/oracle 信息；如实反映现状（阶段 0 不要求对齐全绿），不把缺口写成通过。
7. `docs/design/legacy-retirement-ledger.md` 已建账并复核（切片映射、退役单元、1553 测试分类、冻结与共享依赖兼容）。
8. 以上提交各工作包独立对抗复核 pass；提交前 `python3 gates/cli.py check` 无新增失败与静默跳过。
9. T1 any% 的 oracle 输入路径已实测走通并产出完整规范观测流（或按 §5.2 报告并经开单人裁定降级/登记缺口）。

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
