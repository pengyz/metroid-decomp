# 阶段 0 表现层契约测试台 Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** 建立阶段 0 的表现层契约测试台：可机械校验的契约清单（观察字段/事件/场景/容差）、oracle 侧原始采集与语义转换、旧实现边界观测导出、比较器/报告/CLI/自测，产出真实基线报告与旧架构退役账本，使后续「等价重写内核」可以按契约对齐而不是按内存布局对齐。

**Architecture:** Python 3 标准库工具包 `tools/contract/`（`schema` 校验 → `oracle_adapter` 解码 → `compare` 比较 → `report` 输出 → `run.py` 统一 CLI；`oracle_driver.py` 负责 FCEUX Lua 全量采集）。数据清单在 `data/contract/`，运行产物在 `analysis/contract/`（不入库）。实现侧仅给 `game-shell-pc` 加边界观测模块 `contract.rs` 与三个显式启动参数，不进入 `legacy-core` 生产热路径。原有 `tools/scenario_run.py`、`tools/fceux_capture.py`、`tools/fceux_oracle.py`、`tools/movie_ref/movie_sched.py`、`tools/movie_import.py` 继续复用，不改变其默认判定口径。

**Tech Stack:** Python 3（stdlib only，pytest 用于测试）/ Rust（`game-shell-pc`，无新依赖）/ FCEUX 2.2.3（wine+xvfb，oracle 侧）。

**Spec:** `docs/spec/presentation-contract.md`（v1，2026-12-16 定稿口径）；上位：`docs/design/modern-rewrite-charter.md` 与 `docs/design/modern-rewrite-development-plan.md` WP0.1–WP0.7。

**Global Constraints:**

- 规格 `docs/spec/presentation-contract.md` 是唯一契约：字段/事件 id 与语义、`mapping_version` 计算式、帧号/预热规则、退出码均以它为准，不得在本计划里私自改名或改写语义。
- 每个工作包（WP0.1–WP0.7）完成后，必须派独立 verifier 以证伪立场对该 WP 的改动与证据做对抗复核（AGENTS §5）；**verdict=pass 才算该 WP 完成**，复核结论记录到对应 findings 或任务交接中；不得自己给自己放行。
- 每个任务动手前先运行只读预检 `python3 gates/cli.py status`；修改 `legacy-core` 的任务（Task 7）提交前必须运行 `python3 gates/cli.py trace` 并记录输出（无回退）；Task 12 收尾运行 `python3 gates/cli.py all`（AGENTS §5 强制检查点）。
- 新增生产代码中，地址、位掩码、检测器只允许出现在 `data/contract/observation_map.json` 与 `tools/contract/oracle_adapter.py`；`oracle_driver.py` 只从 `oracle_adapter` 取地址集合（不自写地址表）；测试夹具中的字面地址属于测试数据，不在生产地址隔离检查范围。实现侧（Rust shell 与 `legacy-core`）只产出语义 id/值。边界说明：Task 7 为了让实现侧观测读出语义值，允许在 `legacy-core` 内新增只读语义访问器及其内部使用的 `ram_map` 常量（如 `ENDING_TYPE`）；`game-shell-pc/src/contract.rs` 只调用这些访问器/具名枚举常量，不出现裸地址，也不读取 `observation_map.json`。
- 每个任务先写失败测试，再实现，跑通测试后提交；提交前 `python3 gates/cli.py check` 必须无新增失败与静默跳过（**不要**改门禁阈值/白名单）。
- 本阶段不把契约测试台注册为阻断门禁（规格 §8.3），不改 `gates/`。
- Python 只用标准库；不得新增第三方依赖（pytest 是现成测试依赖，只在 `tools/tests/` 用）。
- Rust 生产逻辑不得用 `std::env::var*` 开关行为（AGENTS §3.8）；观测模式由显式启动参数控制；无参数时程序行为、画面、音频、时序必须与现有版本逐字节/逐状态一致。
- `analysis/`、`shots*` 产物不入库；`data/contract/*.json`、`tools/contract/*.py`、`docs/findings/presentation-contract-baseline.md`、`docs/design/legacy-retirement-ledger.md` 入库。
- 证据纪律（AGENTS §3）：`observation_map.json` 每条 `evidence` 必须是可复核锚并带仓库相对路径（如 `refs/m1disasm/SRC/constants_ram.asm:1223` / `docs/spec/*.md:行` / finding 标题），无证据不得标 `verified`。
- 不做超出 WP0 的实现：新内核、`architecture-boundary` 门禁、现代渲染/音频后端、场景全量 T2 全绿都属于阶段 1–3（规格 §8.3）。

**Review Focus：**

- 规格一致性：每个字段/事件/容差语义是否与 `docs/spec/presentation-contract.md` §4–§7 逐条对应；退出码 0/1/2 与四类结果是否严格按 §7.1。
- 地址隔离：新增生产代码（`tools/contract/*.py` 除测试、`crates/` 生产文件）中，地址、位掩码、检测器只允许出现在 `observation_map.json` 与 `oracle_adapter.py`（`oracle_driver.py` 只从 `oracle_adapter` 取计算出的地址集合）；实现侧 `game-shell-pc/src/contract.rs` 只调用 legacy-core 只读语义访问器/具名枚举常量，不出现裸 NES 地址，也不读取 `observation_map.json`（`legacy-core` 既有 `ram_map` 与 Task 7 允许新增的访问器内部常量不在此限）；测试夹具字面地址不在检查范围。
- 边界纪律：`game-shell-pc` 的观测只走 `legacy-core` 的公开语义访问器，不把 NES 地址/字节布局扩散到生产逻辑；不改 `legacy-core` 行为；缺省路径不建文件、不落盘。
- 测试真实有效：每个断言在变异（改地址/字段值/事件数据/退出码）后必红；测试不得依赖仿真器（除非明确标注手工验收命令）；失败时没有静默跳过。
- 数据真实：基线报告数字来自实际运行命令与真实场景，缺口如实登记（elevator 相位、100% fm2 自检、T1 any% 路径、道具/死亡/Boss 场景缺口），不得写「通过」覆盖缺口。
- 提交粒度：一个任务一个逻辑提交；提交信息含改动、为什么、测试命令；触达 `data/contract/` 的提交附 `Evidence`/`Confidence` 字段。

---

## File Structure

| 文件 | 责任 | 任务 |
|---|---|---|
| `tools/contract/__init__.py` | 包标记；常量 `COMPONENT_VERSION` | Task 1 |
| `tools/contract/schema.py` | 清单加载/校验、`parse_addr`、`canonical_json`、`mapping_version`、流读取/结构校验、`stream_sha256` | Task 1、4、5 |
| `tools/contract/oracle_adapter.py` | 规则注册表、检测器注册表、`RawFrame` 语义解码、原始采集→规范流 | Task 3 |
| `tools/contract/compare.py` | 事件轴/检查点比较、容差、T1、首分歧分类 | Task 4、5 |
| `tools/contract/report.py` | 报告 JSON 组装、摘要文本 | Task 4 |
| `tools/contract/oracle_driver.py` | FCEUX Lua 生成与运行、全量 RAM+WRAM 窗口采集、帧号重编号、输入注入 | Task 6 |
| `tools/contract/run.py` | 统一 CLI（check/list/capture-oracle/capture-impl/compare/run/selftest） | Task 1、4、5、6、8 |
| `tools/contract/inputs.py` | 输入转换辅助（scenario DSL→sched/pokes、inputlog/fm2→sched，记录转换链 sha） | Task 8 |
| `data/contract/observation_map.json` | v1 字段/事件映射（地址、规则、检测器、证据） | Task 2 |
| `data/contract/scenarios.json` | v1 场景清单（含 `input-conflict`） | Task 2、9、10 |
| `data/contract/tolerances.json` | v1 容差清单（默认空） | Task 2 |
| `crates/legacy-core/src/frame/memory.rs` | 新增只读语义访问器（ending/room/used_by_sfx 等） | Task 7 |
| `crates/legacy-core/src/ram_map.rs` | 补 `ENDING_TYPE` 常量（如缺） | Task 7 |
| `crates/game-shell/game-shell-pc/src/contract.rs` | 边界观测模块：场景读取、SHA-256、规范流写入、事件检测 | Task 7 |
| `crates/game-shell/game-shell-pc/src/sha256.rs` | 纯 Rust SHA-256（输入文件哈希，带已知向量测试） | Task 7 |
| `crates/game-shell/game-shell-pc/src/main.rs` | 新增 `--contract-*` 参数解析与模式接入 | Task 7 |
| `crates/game-shell/game-shell-pc/src/script.rs` | `run_scripted` 增加可选帧末观察回调 | Task 7 |
| `tools/tests/test_contract_manifests.py` | 清单校验测试 | Task 1、2、9、10 |
| `tools/tests/test_contract_stream.py` | 流结构校验/规范哈希测试 | Task 4 |
| `tools/tests/test_contract_compare.py` | 比较器/报告/退出码测试 | Task 4 |
| `tools/tests/test_contract_tolerance_t1.py` | lag_window/T1/selftest 向量测试 | Task 5 |
| `tools/tests/test_contract_oracle_adapter.py` | 解码规则/检测器/RawFrame 测试 | Task 3 |
| `tools/tests/test_contract_oracle_driver.py` | Lua 生成/帧号/窗口测试 | Task 6 |
| `tools/tests/test_contract_inputs.py` | 输入转换测试 | Task 8 |
| `tools/tests/test_contract_run.py` | `run` 端到端编排（假适配器）/确定性 | Task 8 |
| `docs/findings/presentation-contract-baseline.md` | 阶段 0 真实基线报告 | Task 10、12 |
| `docs/findings/presentation-contract-phase.md` | 相位实测与 T1 any% 路径记录 | Task 9 |
| `docs/design/legacy-retirement-ledger.md` | 旧架构退役账本 | Task 11 |

---

### Task 1: 契约清单校验基础（schema + `run.py check/list`，WP0.1）

**Files (Task 1):**
- Create: `tools/contract/__init__.py`
- Create: `tools/contract/schema.py`
- Create: `tools/contract/run.py`
- Test: `tools/tests/test_contract_manifests.py`

**Interfaces (Task 1):**
- Consumes: 无（本任务不读真实 `data/contract/`；测试用临时目录）。
- Produces (Task 1):
  - `schema.SCHEMA_VERSION = "presentation-contract-v1"`、`schema.OBSERVATION_MAP_VERSION = "observation-map-v1"`、`schema.SCENARIOS_VERSION = "scenarios-v1"`、`schema.TOLERANCES_VERSION = "tolerances-v1"`
  - `schema.parse_addr(value: object) -> int`（接受 int 0..=0xFFFF 或十六进制字符串 `"0x006E"`，返回 int）
  - `schema.canonical_json(value: object) -> str`
  - `schema.category_of(event_id: str) -> str`
  - `schema.mapping_version(obs_map: dict) -> str`
  - `schema.load_manifests(data_dir: Path) -> tuple[dict, dict, dict]`
  - `schema.validate_observation_map(obs: dict, registered_rules: set[str] | None = None, registered_detectors: set[str] | None = None) -> list[str]`
  - `schema.validate_scenarios(scenarios: dict, obs: dict, tolerances: dict, *, data_dir: Path, repo_root: Path) -> list[str]`
  - `schema.validate_tolerances(tolerances: dict, *, obs: dict, scenarios: dict | None = None) -> list[str]`
  - `schema.validate_manifests(obs: dict, scenarios: dict, tolerances: dict, *, data_dir: Path, repo_root: Path, registered_rules=None, registered_detectors=None) -> list[str]`
  - `run.py check [--data-dir DIR]` → 0/2；`run.py list [--data-dir DIR]` → 0/2

- [x] **Step 1: 写失败测试**（`tools/tests/test_contract_manifests.py`）

```python
from __future__ import annotations
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "tools"))
from contract import schema  # noqa: E402


def toy_map():
    fields = [
        {"id": "flow.mode", "type": "str", "meaning": "模式", "since": "v1",
         "oracle": {"rule": "derived"}, "evidence": ["spec §7.4"], "status": "verified"},
        {"id": "player.health", "type": "int", "meaning": "生命", "since": "v1",
         "oracle": {"rule": "ram_u16le", "addr": "0x0106"}, "evidence": ["refs/m1disasm/SRC/constants_ram.asm:806"], "status": "verified"},
    ]
    events = [
        {"id": "game_mode_changed", "meaning": "模式切换", "data": {"mode": "str"},
         "oracle": {"detector": "detect_mode_change"}, "evidence": ["x"], "status": "verified"},
        {"id": "ending_reached", "meaning": "结局", "data": {"ending_kind": "int"},
         "oracle": {"detector": "detect_ending_reached"}, "evidence": ["x"], "status": "verified"},
        {"id": "room_entered", "meaning": "进房", "data": {"area": "int", "room": "int"},
         "oracle": {"detector": "detect_room_entered"}, "evidence": ["x"], "status": "verified"},
        {"id": "area_changed", "meaning": "区域切换", "data": {"area": "int"},
         "oracle": {"detector": "detect_area_changed"}, "evidence": ["x"], "status": "verified"},
        {"id": "player_jumped", "meaning": "跳跃", "data": {},
         "oracle": {"detector": "detect_player_jumped"}, "evidence": ["x"], "status": "verified"},
        {"id": "enemy_killed", "meaning": "击杀", "data": {"enemy_type": "int"},
         "oracle": {"detector": "detect_enemy_killed"}, "evidence": ["x"], "status": "verified"},
        {"id": "item_collected", "meaning": "拾取", "data": {"total": "int"},
         "oracle": {"detector": "detect_item_collected"}, "evidence": ["x"], "status": "verified"},
        {"id": "sfx_triggered", "meaning": "音效", "data": {"channel": "int"},
         "oracle": {"detector": "detect_sfx_triggered"}, "evidence": ["x"], "status": "verified"},
        {"id": "password_submitted", "meaning": "密码提交", "data": {"accepted": "bool"},
         "oracle": {"detector": "detect_password_submitted"}, "evidence": ["x"], "status": "verified"},
    ]
    obs = {"schema_version": "observation-map-v1", "fields": fields, "events": events}
    obs["mapping_version"] = schema.mapping_version(obs)
    return obs


def toy_tolerances():
    return {"schema_version": "tolerances-v1", "tolerances": []}


def toy_scenarios():
    return {"schema_version": "scenarios-v1", "scenarios": [{
        "id": "boot-title-start", "title": "开机", "purpose": "t", "tier": "T2",
        "input": {"kind": "scenario_case", "file": "cases/case-001-game-start-samus-interaction.txt"},
        "profile": "fidelity", "observe_fields": ["flow.mode", "player.health"],
        "observe_events": ["game_mode_changed"], "checkpoints": [100], "tolerance_ids": [],
        "media": {}, "notes": "t",
    }]}


def test_mapping_version_roundtrip():
    obs = toy_map()
    assert obs["mapping_version"] == schema.mapping_version(obs)
    obs2 = dict(obs)
    obs2.pop("mapping_version")
    assert schema.mapping_version(obs) == schema.mapping_version(obs2)


def test_validate_observation_map_ok_and_unknown_detector():
    obs = toy_map()
    rules = {"derived", "ram_u16le"}
    dets = {e["oracle"]["detector"] for e in obs["events"]}
    assert schema.validate_observation_map(obs, rules, dets) == []
    bad = toy_map()
    bad["events"][0]["oracle"]["detector"] = "detect_missing"
    assert any("detect_missing" in e for e in schema.validate_observation_map(bad, rules, dets))


def test_validate_observation_map_requires_verified_and_evidence():
    obs = toy_map()
    obs["fields"][0]["status"] = "draft"
    errs = schema.validate_observation_map(obs, {"derived"}, {e["oracle"]["detector"] for e in obs["events"]})
    assert any("flow.mode" in e and "verified" in e for e in errs)


def test_t1_scenario_requires_events_and_end_frame():
    obs = toy_map()
    tol = toy_tolerances()
    sc = toy_scenarios()
    s = sc["scenarios"][0]
    s["tier"] = "T1"
    s["observe_events"] = ["ending_reached"]  # 缺 area_changed/item_collected/enemy_killed/room_entered
    s["checkpoints"] = [100]  # 缺 end_frame
    errs = schema.validate_scenarios(sc, obs, tol, data_dir=ROOT / "data" / "contract", repo_root=ROOT)
    assert any("ending_reached" in e or "area_changed" in e for e in errs)


def test_tolerance_scenario_requires_end_frame_checkpoint():
    obs = toy_map()
    tol = {"schema_version": "tolerances-v1", "tolerances": [{
        "id": "w1", "kind": "lag_window", "segment": {"from_frame": 10, "to_frame": 20},
        "events": ["game_mode_changed"], "max_shift_frames": 2,
        "reason": "r", "evidence": "e",
    }]}
    sc = toy_scenarios()
    s = sc["scenarios"][0]
    s["tolerance_ids"] = ["w1"]
    s["checkpoints"] = [100]  # scenario_case 的帧范围省略时按解析器口径 N=1610，end_frame=1610 不在检查点
    errs = schema.validate_scenarios(sc, obs, tol, data_dir=ROOT / "data" / "contract", repo_root=ROOT)
    assert any("end_frame" in e for e in errs)


def test_canonical_json_is_deterministic():
    assert schema.canonical_json({"b": 1, "a": [2, 3]}) == '{"a":[2,3],"b":1}'
```

- [x] **Step 2: 运行测试确认失败**

Run（清单测试，Task 1）: `python3 -m pytest tools/tests/test_contract_manifests.py -v`
Expected: FAIL（`ModuleNotFoundError: No module named 'contract'` 或 `AttributeError: ... mapping_version`）。

- [x] **Step 3: 实现 `tools/contract/__init__.py`、`schema.py`、`run.py`**

`schema.py` 至少包含：
- 常量：`SCHEMA_VERSION`、`OBSERVATION_MAP_VERSION`、`SCENARIOS_VERSION`、`TOLERANCES_VERSION`、`FIELD_DOMAINS = ("player","flow","world","enemy","item","audio","system")`、`FIELD_TYPES = ("int","bool","str")`、`FIELD_RULES = ("ram_u8","ram_i8","ram_u16le","ram_bool","ram_bits","derived")`、`EVENT_CATEGORIES`（7 类别按规格 §4.5 的表：流程=`game_mode_changed/ending_reached`；世界=`room_entered/area_changed/door_opened/elevator_used`；玩家动作=`player_jumped/player_shot/player_missile_fired/player_bomb_placed`；战斗=`enemy_hit/enemy_killed/player_damaged/player_died/player_respawned`；道具=`item_spawned/item_collected`；音频=`music_started/sfx_triggered`；流程文本=`password_submitted`）、`EVENT_IDS`（上述并集）、`T1_REQUIRED_EVENTS = ("ending_reached","area_changed","item_collected","enemy_killed","room_entered")`。
- `canonical_json` = `json.dumps(value, ensure_ascii=False, sort_keys=True, separators=(",", ":"))`；`mapping_version` = 去掉根级 `mapping_version` 后对整对象规范序列化取 SHA-256 十六进制。
- `validate_observation_map`：schema_version 正确；`mapping_version` 存在且等于计算值；`fields`/`events` 为非空列表、id 唯一；每个字段 `id.startswith(domain + ".")` 且域在 `FIELD_DOMAINS`；`type` 在 `FIELD_TYPES`；`rule` 在 `FIELD_RULES`；`rule` 非 `derived` 时 `addr` 以 `parse_addr` 解析为 0..=0xFFFF（清单写十六进制字符串 `"0x...."`，也接受 int）；`rule == "ram_bits"` 时 `params` 有 `mask`/`shift`（int）；`status == "verified"` 且 `evidence` 非空字符串列表；每个事件 `oracle.detector` 非空、`data` 字典值类型在 `FIELD_TYPES`、`status/evidence` 同上；每个事件 id 在 `EVENT_IDS`；每个类别至少一条已登记事件；若传入 `registered_rules`/`registered_detectors`，所有规则/检测器名必须在集合中。
- `validate_tolerances`：`schema_version`；每条 `id` kebab-case 唯一；`kind == "lag_window"`；`segment` 有 int `from_frame/to_frame` 且 `1 <= from <= to`；`events` 非空且均在观测 map 的 verified 事件中；`max_shift_frames` 非负 int；`reason`/`evidence` 非空；默认空数组合法。
- `validate_scenarios`（在本任务实现清单级约束；有效帧范围按上面的「有效帧范围」条目）：
  - `schema_version`；id kebab-case 唯一；`tier in ("T1","T2")`；`profile == "fidelity"`；`input.kind in ("scenario_case","movie_slice")`；`file` 字符串存在且 `repo_root / file` 是文件；`observe_fields`/`observe_events` 列表且至少一项非空；每个被引用 id 在 map 中存在且 status verified；`checkpoints` 为升序唯一 int 且落在有效帧范围内；`tolerance_ids` 引用存在；引用容差或 tier T1 时 `checkpoints` 含 `end_frame`（T1 还要求 `end_frame` 存在）；`oracle_alignment` 仅 `scenario_case` 可登记，`pre_roll_frames >= 0`，非零须有非空 `evidence`，`movie_slice` 必须缺省或 0；T1 的 `observe_events` 含 `T1_REQUIRED_EVENTS` 全部五个、`observe_fields` 非空且必须含 `flow.mode`（规格 §7.4；映射表登记了 `flow.ending_kind` 时一并要求）且含至少一个以 `player.`/`flow.` 开头且不是 `flow.mode` 的字段；容差窗口与场景的交叉检查见 Task 5。
  - **有效帧范围**：`scenario_case` 缺省 `start_frame/end_frame` 时调用 `tools/scenario_run.py` 的 `parse_scenario(repo_root / file)["frames"]` 得到 N（start=1,end=N）；显式给出时也必须等于 `(1, N)`，否则报错；`movie_slice` 必须显式给出且 `1 <= start_frame <= end_frame`，有效帧数 = end-start+1。
  - **scenario_case 的 end_frame 口径**：规格允许省略（按 `parse_scenario` 帧数补），本计划的数据清单仍显式填 `start_frame=1, end_frame=N`，以让清单校验、Rust 观测器与 `run.py` 都能独立校验；Task 4 的 header 校验仍按解析器口径核对。
- `run.py`（此任务只实现 `check` 与 `list`）：
  - 解析 `--data-dir` 默认 `data/contract`（相对 `ROOT`）；`check` 载入三个 JSON、从 `oracle_adapter` 导入 `REGISTERED_RULES`/`REGISTERED_DETECTORS`（Task 3 前不存在时，用 `try ImportError` 返回清单错误「缺少 oracle_adapter 注册表」并退出 2；Task 3 完成后正常通过）；打印每条错误到 stderr，通过时打印 `契约清单检查通过：<n> 字段、<n> 事件、<n> 场景、<n> 容差；mapping_version=<hash>`；`list` 打印场景 id/tier/类别（`input.kind`）/title。
  - 用 `sys.path` 把 `tools/` 加入以 `from contract import schema` 导入。

- [x] **Step 4: 运行测试确认通过**

Run（清单测试，Task 1）: `python3 -m pytest tools/tests/test_contract_manifests.py -v`
Expected: 6 passed。
另外确认 CLI 在无数据时清晰报错：`python3 tools/contract/run.py check; echo $?`（应为 2，stderr 指出缺文件）。

- [x] **Step 5: 提交（Task 1）**

```bash
git add tools/contract/__init__.py tools/contract/schema.py tools/contract/run.py tools/tests/test_contract_manifests.py
git commit -m "feat(contract): 阶段 0 契约清单校验基础（schema 与 run.py check/list）"
```

---

### Task 2: 契约清单数据 v1（WP0.1）

**Files (Task 2):**
- Create: `data/contract/observation_map.json`
- Create: `data/contract/scenarios.json`
- Create: `data/contract/tolerances.json`
- Test: `tools/tests/test_contract_manifests.py`（追加对仓库真实数据的校验测试）

**Interfaces (Task 2):**
- Consumes: `schema.mapping_version`、`schema.load_manifests`、`schema.validate_*`（Task 1）。
- Produces: 三个 JSON 文件（`data/contract/`）。

- [x] **Step 1: 写失败测试**

```python
def test_repo_manifests_pass_schema_validation():
    data_dir = ROOT / "data" / "contract"
    obs, sc, tol = schema.load_manifests(data_dir)
    errs = schema.validate_manifests(
        obs, sc, tol, data_dir=data_dir, repo_root=ROOT,
        registered_rules=None, registered_detectors=None)
    assert errs == [], "\n".join(errs)


def test_repo_observation_map_covers_spec_categories_and_has_evidence():
    obs, _, _ = schema.load_manifests(ROOT / "data" / "contract")
    seen = {schema.category_of(e["id"]) for e in obs["events"]}
    assert seen == set(schema.EVENT_CATEGORIES)
    for e in obs["events"]:
        assert e["status"] == "verified" and e["evidence"]
```

（`schema.category_of(event_id)` 在 Task 1 加一个辅助函数；若 Task 1 没加，本任务在 schema.py 加。）

- [x] **Step 2: 运行测试确认失败**（`FileNotFoundError`）

- [x] **Step 3: 写三个清单**

`data/contract/observation_map.json`（`mapping_version` 用 `python3 -c` 算完后写入；**不要**手填假值；所有 `oracle.addr` 按规格 §4.4 示例写十六进制字符串（如 `"0x001F"`，`parse_addr` 也接受 int）；下表 evidence 使用仓库相对路径或 finding/spec 标题）：

| 字段 id | type | oracle | evidence |
|---|---|---|---|
| `flow.mode` | str | `derived` | `docs/spec/core-state-machine.md:22`、`refs/m1disasm/SRC/constants_ram.asm:482` |
| `flow.title_routine` | int | `ram_u8 @ 0x001F` | `refs/m1disasm/SRC/constants_ram.asm:484` |
| `flow.ending_kind` | int | `ram_u8 @ 0x6872` | `refs/m1disasm/SRC/constants_ram.asm:1223` |
| `flow.at_ending` | bool | `ram_bool @ 0x6883` | `refs/m1disasm/SRC/constants_ram.asm:1243` |
| `player.health` | int | `ram_u16le @ 0x0106` | `refs/m1disasm/SRC/constants_ram.asm:806-807`、`crates/legacy-core/src/samus/state.rs:789` |
| `player.position_x` | int | `ram_u8 @ 0x030E` | `refs/m1disasm/SRC/constants_ram.asm:242`、`crates/legacy-core/src/ram_map.rs:163` |
| `player.position_y` | int | `ram_u8 @ 0x030D` | `refs/m1disasm/SRC/constants_ram.asm:241`、`crates/legacy-core/src/ram_map.rs:318` |
| `world.area` | int | `derived` | `refs/m1disasm/SRC/constants_ram.asm:627`（$10 Brinstar/$11 Norfair/$12 Kraid/$13 Tourian/$14 Ridley） |
| `world.room` | int | `ram_u8 @ 0x005A` | `refs/m1disasm/SRC/constants_ram.asm:589`、`docs/design/entity-owned-memory-plan.md:309` |

事件（id 必须取自规格 §4.5 目录，覆盖全部 7 类别；`data` 为字段名→类型）：

| 事件 id | 类别 | data | detector | evidence |
|---|---|---|---|---|
| `game_mode_changed` | 流程 | `{"mode":"str"}` | `detect_mode_change` | `docs/spec/core-state-machine.md:22` |
| `ending_reached` | 流程 | `{"ending_kind":"int"}` | `detect_ending_reached` | `refs/m1disasm/SRC/constants_ram.asm:1223,1243`、`docs/spec/ending-routine.md:12-13` |
| `room_entered` | 世界 | `{"area":"int","room":"int"}` | `detect_room_entered` | `refs/m1disasm/SRC/constants_ram.asm:589,627` |
| `area_changed` | 世界 | `{"area":"int"}` | `detect_area_changed` | `refs/m1disasm/SRC/constants_ram.asm:627`、`docs/spec/presentation-contract.md:194` |
| `player_jumped` | 玩家动作 | `{"player_status":"int"}` | `detect_player_jumped` | `crates/legacy-core/src/samus/state.rs:48-62` |
| `player_shot` | 玩家动作 | `{}` | `detect_player_shot` | `docs/spec/weapon-proj-slot.md`（弹体槽激活） |
| `player_died` | 战斗 | `{}` | `detect_player_died` | `crates/legacy-core/src/samus/state.rs:48-62`（Dead=7/Dead2=8） |
| `enemy_killed` | 战斗 | `{"enemy_type":"int"}` | `detect_enemy_killed` | `refs/m1disasm/SRC/constants_ram.asm:125-152`（EnExtra status/type 偏移） |
| `item_collected` | 道具 | `{"total":"int"}` | `detect_item_collected` | `refs/m1disasm/SRC/constants_ram.asm:1250`、`crates/legacy-core/src/ram_map.rs:153` |
| `sfx_triggered` | 音频 | `{"channel":"int"}` | `detect_sfx_triggered` | `refs/m1disasm/SRC/constants_ram.asm:1076-1080` |
| `password_submitted` | 流程文本 | `{"accepted":"bool"}` | `detect_password_submitted` | `crates/legacy-core/src/title/bridge.rs:200-221`、`docs/spec/core-state-machine.md:181` |

`data/contract/tolerances.json`：`{"schema_version":"tolerances-v1","tolerances":[]}`（空容差即全等）。

`data/contract/scenarios.json`：先登记可执行的基础场景（每条 `start_frame=1, end_frame=N`，N 来自 `scenario_run.parse_scenario`）：
- `boot-title-start`（`cases/case-001-game-start-samus-interaction.txt`，1610）
- `password-justin`（`cases/case-password-justin.txt`，2600）
- `leftwalk`（`cases/case-leftwalk-probe.txt`，1270）
- `jumpledge`（`cases/case-jumpledge-probe.txt`，1460）
- `shootprobe`（`cases/case-shootprobe-probe.txt`，1360）
- `shoot-aim-down`（`tools/scenarios/shoot-aim-down.txt`，1300）
- `door-transition`（`cases/case-mechanism-door-transition.txt`，600）
- `killenemy`（`cases/case-killenemy-probe.txt`，1560）
- `elev-norf-room-load`（`cases/case-elev-norf-room-load.txt`，1800；`notes` 写明「相位对齐待 WP0.3 实测；未对齐前不入 T2 基线」）
- `elev-norfair-transition`（`cases/case-elev-norfair-transition.txt`，1600；同上）
- `input-conflict`（`cases/case-mechanism-input-conflict.txt`，700；`notes` 写明「输入冲突目录边界：用于机制性输入/冲突场景，相位对齐待 WP0.3 实测；未对齐前不入 T2 基线」）
- `t1-any-6725m`（`tier:"T1"`，`kind:"movie_slice"`，`file:"movies/eien86-6725M.inputlog"`，start 1、end 28690；`observe_events` 含 `ending_reached` + 四类（`area_changed/item_collected/enemy_killed/room_entered`）+ 其他；`observe_fields` 必须含 `flow.mode`、`flow.ending_kind`（映射表已登记）、`player.health`/`player.position_x`；`checkpoints` 含 28690）
- 道具/拾取、死亡/重生、Boss/结局 无现成独立场景：**不假装覆盖**，在 `notes`/后续基线报告登记缺口（Task 10 可补 `tools/scenarios/` 新 DSL 场景，补不出就登记缺口）。

各场景 `observe_fields` 先给默认集合 `flow.mode,flow.title_routine,flow.at_ending,player.health,player.position_x,player.position_y,world.area,world.room`（`flow.ending_kind` 可选）；`observe_events` 按场景相关性给初步集合：
- `boot-title-start`：`game_mode_changed,room_entered,player_shot,player_jumped,player_died`（按实际输入）
- `password-justin`：`game_mode_changed,password_submitted,room_entered`
- `leftwalk/jumpledge/shootprobe/shoot-aim-down`：`player_jumped,player_shot,game_mode_changed,room_entered`
- `door-transition`：`room_entered,game_mode_changed`
- `killenemy`：`enemy_killed,player_shot,game_mode_changed`
- 电梯两案：`game_mode_changed,room_entered,area_changed`
- `t1-any-6725m`：全部 11 事件；`observe_fields` 含 `flow.mode`、`flow.ending_kind`、`player.health`、`player.position_x`（T1 规则要求 `flow.mode` 与至少一个其他 `player.`/`flow.` 字段，映射表登记 `flow.ending_kind` 时一并列入）。
**注意**：W2 阶段不一定能验证这些事件真在生产中触发；如果 `run.py` 跑出某事件整场景未出现，比较器按 not_covered 如实报告（阶段 0 不要求全绿），不删事件掩盖。

- [x] **Step 4: 生成 `mapping_version` 并跑测试**

```python
# 一次性命令：写入 mapping_version
python3 - <<'PY'
import sys, hashlib, json
from pathlib import Path
sys.path.insert(0, "tools")
from contract import schema
p = Path("data/contract/observation_map.json")
obs = json.loads(p.read_text(encoding="utf-8"))
obs.pop("mapping_version", None)
obs["mapping_version"] = schema.mapping_version(obs)
p.write_text(json.dumps(obs, ensure_ascii=False, indent=2, sort_keys=True) + "\n", encoding="utf-8")
PY
```

Run: `python3 -m pytest tools/tests/test_contract_manifests.py -v`（此时 `validate_manifests` 不要求 adapter 注册表；`registered_rules=None` 跳过注册检查）。
Run: `python3 -c "import sys; sys.path.insert(0,'tools'); from contract import schema; print(schema.load_manifests(schema.DEFAULT_DATA_DIR)[0]['mapping_version'])"`

- [x] **Step 5: 提交（Task 2）**

```bash
git add data/contract/observation_map.json data/contract/scenarios.json data/contract/tolerances.json tools/contract/schema.py tools/tests/test_contract_manifests.py
git commit -m "feat(contract): 阶段 0 契约清单 v1——观察字段/事件/场景/容差"
```
（提交信息写 Evidence：引用 `constants_ram.asm` 各行与 spec §4–§5；Confidence 85。）

---

### Task 3: oracle 解码适配器注册表（WP0.1/WP0.3）

**Files (Task 3):**
- Create: `tools/contract/oracle_adapter.py`
- Test: `tools/tests/test_contract_oracle_adapter.py`
- Modify: `tools/contract/schema.py`（若 `run.py check` 需读 `REGISTERED_RULES`/`REGISTERED_DETECTORS`）

**Interfaces (Task 3):**
- Consumes: `schema`（`RawFrame` 辅助/常量）。
- Produces (Task 3):
  - `oracle_adapter.REGISTERED_RULES: set[str]`（= `{"ram_u8","ram_i8","ram_u16le","ram_bool","ram_bits","derived"}`）
  - `oracle_adapter.REGISTERED_DETECTORS: set[str]`（本计划的 11 个 detector 名）
  - `oracle_adapter.detector_addresses() -> tuple[int, ...]`（检测器读取的全部 NES 地址；地址表唯一所在处）
  - `oracle_adapter.capture_addresses(obs_map: dict) -> list[int]`（映射表非 derived 字段地址（u16le 含 addr+1）∪ `detector_addresses()`，升序去重）
  - `oracle_adapter.RawFrame`（或从 schema 导入）：`frame:int`、`ram:dict[int,int]`（稀疏：只含采集到的 RAM 地址）、`wram:dict[int,int]`（稀疏：只含采集到的 WRAM 地址）；`read_u8(addr)->int|None`、`read_u16le(addr)->int|None`
  - `oracle_adapter.eval_field(field_spec: dict, raw: RawFrame) -> object`
  - `oracle_adapter.detect_events(obs: dict, raws: list[RawFrame], scenario: dict) -> list[dict]`（每条 `{"frame": local_frame, "events":[{"type":..., "data":...}]}` 按帧）
  - `oracle_adapter.build_stream(obs, scenario, raws, *, mapping_version, emitter, input_sha256, pre_roll_frames: int = 0) -> tuple[dict, list[dict]]`（header + frame records；header 的 `input` 含 `source`，`alignment` 恒写 `{"pre_roll_frames": pre_roll_frames}`）
  - 规则/检测器注册检查：`run.py check` 读取 `REGISTERED_RULES`/`REGISTERED_DETECTORS` 传入 `schema.validate_manifests`。

- [x] **Step 1: 写失败测试**（`tools/tests/test_contract_oracle_adapter.py`）

```python
from __future__ import annotations
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "tools"))
from contract import oracle_adapter as A  # noqa: E402
from contract import schema  # noqa: E402


def raw(frame=1, ram=None, wram=None):
    return A.RawFrame(frame=frame, ram=dict(ram or {}), wram=dict(wram or {}))


def test_ram_rules_decode_signed_and_endian():
    fr = raw(ram={0x10: 0xFF, 0x20: 0x34, 0x21: 0x12})
    assert A.eval_field({"id": "x.a", "type": "int", "oracle": {"rule": "ram_i8", "addr": 0x10}}, fr) == -1
    assert A.eval_field({"id": "x.b", "type": "int", "oracle": {"rule": "ram_u16le", "addr": 0x20}}, fr) == 0x1234
    assert A.eval_field({"id": "x.c", "type": "bool", "oracle": {"rule": "ram_bool", "addr": 0x10}}, fr) is True


def test_derived_mode_and_area():
    assert A.eval_field({"id": "flow.mode", "oracle": {"rule": "derived"}},
                        raw(ram={0x1D: 1, 0x1F: 0x1D})) == "ending"
    assert A.eval_field({"id": "flow.mode", "oracle": {"rule": "derived"}},
                        raw(ram={0x1D: 0, 0x1F: 0x02})) == "game"
    assert A.eval_field({"id": "world.area", "oracle": {"rule": "derived"}},
                        raw(ram={0x74: 0x11})) == 1


def test_detect_mode_change_and_room_entered():
    obs, _, _ = schema.load_manifests(ROOT / "data" / "contract")
    scenario = {"observe_events": ["game_mode_changed", "room_entered"], "observe_fields": []}
    r1 = raw(1, ram={0x1D: 1, 0x5A: 0x00, 0x74: 0x10})
    r2 = raw(2, ram={0x1D: 0, 0x5A: 0x12, 0x74: 0x10})
    out = A.detect_events(obs, [r1, r2], scenario)
    frames = {f["frame"]: f["events"] for f in out}
    assert any(e["type"] == "game_mode_changed" and e["data"] == {"mode": "game"} for e in frames[2])
    assert any(e["type"] == "room_entered" for e in frames[2])


def test_detect_enemy_killed_on_status_explode_transition():
    obs, _, _ = schema.load_manifests(ROOT / "data" / "contract")
    scenario = {"observe_events": ["enemy_killed"], "observe_fields": []}
    r1 = raw(1, wram={0x6AF4: 2, 0x6AF4 + 0x0E: 0x09})
    r2 = raw(2, wram={0x6AF4: 3, 0x6AF4 + 0x0E: 0x09})
    out = A.detect_events(obs, [r1, r2], scenario)
    ev = [e for f in out for e in f["events"] if e["type"] == "enemy_killed"]
    assert ev == [{"type": "enemy_killed", "data": {"enemy_type": 9}}]


def test_event_order_is_fixed_for_same_frame():
    obs, _, _ = schema.load_manifests(ROOT / "data" / "contract")
    events = ["game_mode_changed", "ending_reached", "area_changed", "room_entered",
              "player_jumped", "player_shot", "enemy_killed", "item_collected",
              "sfx_triggered"]
    scenario = {"observe_events": events, "observe_fields": []}
    base_ram = {0x001D: 1, 0x001F: 0x02, 0x005A: 0x10, 0x0074: 0x10,
                0x0300: 0, 0x03D0: 0, 0x03E0: 0, 0x03F0: 0,
                0x0653: 0, 0x0654: 0, 0x0655: 0,
                0x6872: 1, 0x6883: 1, 0x6886: 0}
    base_wram = {}
    for s in range(6):
        base_wram[0x6AF4 + s * 16] = 2
        base_wram[0x6AF4 + s * 16 + 0x0E] = s
    f1 = raw(1, ram=dict(base_ram), wram=dict(base_wram))
    r2 = {**base_ram, 0x001D: 0, 0x001F: 0x02, 0x005A: 0x12, 0x0074: 0x11,
          0x0300: 2, 0x03D0: 1, 0x0653: 1, 0x6883: 0, 0x6886: 2}
    w2 = dict(base_wram); w2[0x6AF4] = 3
    f2 = raw(2, ram=r2, wram=w2)
    r3 = {**r2, 0x001D: 1, 0x001F: 0x1D, 0x6883: 1, 0x6872: 2, 0x0653: 0}
    f3 = raw(3, ram=r3, wram=w2)
    out = A.detect_events(obs, [f1, f2, f3], scenario)
    by_frame = {f["frame"]: [e["type"] for e in f["events"]] for f in out}
    assert by_frame.get(1, []) == []
    assert by_frame[2] == ["game_mode_changed", "area_changed", "room_entered",
                           "player_jumped", "player_shot", "enemy_killed",
                           "item_collected", "sfx_triggered"]
    assert by_frame[3] == ["ending_reached", "game_mode_changed"]


def test_all_manifest_rules_and_detectors_registered():
    obs, sc, tol = schema.load_manifests(ROOT / "data" / "contract")
    errs = schema.validate_manifests(
        obs, sc, tol, data_dir=ROOT / "data" / "contract", repo_root=ROOT,
        registered_rules=A.REGISTERED_RULES, registered_detectors=A.REGISTERED_DETECTORS)
    assert errs == []
```

（`RawFrame` 设计：稀疏 `ram: dict[int,int]` / `wram: dict[int,int]`，只保存采集到的地址；`read_u8(addr)` 返回 `ram.get(addr)`（`addr < 0x2000`）或 `wram.get(addr)`，缺地址返回 `None`（fail-loud：`eval_field`/检测器遇 `None` 抛 `KeyError`，不写默认值）。Task 6 的 `oracle_driver.py` 读同一结构，原始 JSONL 为稀疏地址表。）

- [x] **Step 2: 运行测试确认失败**

- [x] **Step 3: 实现 `oracle_adapter.py`**

必需函数与语义（**地址/常量只在本文件出现**；evidence 与 observation_map 一致）：
- 地址表（唯一允许处）：`DETECTOR_ADDRESSES = (0x001D, 0x001F, 0x005A, 0x0074, 0x0106, 0x0107, 0x0300, 0x030D, 0x030E, 0x0653, 0x0654, 0x0655, 0x03D0, 0x03E0, 0x03F0, 0x6872, 0x6883, 0x6886, *[0x6AF4 + slot * 16 + off for slot in range(6) for off in (0, 0x0E)])`；`detector_addresses()` 返回该 tuple；`capture_addresses(obs_map)` 在映射表全部非 derived 字段地址（`schema.parse_addr(addr)`，`ram_u16le` 含 addr+1）上并该 tuple 后升序去重；不得含未使用的 0x04E0/0x6BD4/0x6BE4 或检测器未读取的密码字节 0x6988-0x6999。
- `RawFrame`：`@dataclass(frozen=True)`，字段 `frame: int`、`ram: dict[int,int]`（稀疏：只含采集到的 RAM 地址）、`wram: dict[int,int]`（稀疏：只含采集到的 WRAM 地址）；`read_u8(addr)`：`addr < 0x2000` 时 `ram.get(addr)`，否则 `wram.get(addr)`，找不到返回 `None`；`read_u16le(addr)` 用两字节（低位在低地址），任一字节缺失返回 `None`。地址不做读写归一（原始采集帧只有实际采到的地址）。
- `_RAM = {"ram_u8","ram_i8","ram_u16le","ram_bool","ram_bits","derived"}`；`eval_field(spec, raw)`：地址先用 `schema.parse_addr(spec["oracle"]["addr"])` 归一（清单里写 `"0x...."` 或 int 均可）；`ram_u8`→int；`ram_i8`→`b if b<128 else b-256`；`ram_u16le`→`lo | hi<<8`；`ram_bool`→`b != 0`；`ram_bits`→`((b & params["mask"]) >> params["shift"])`（掩码先按位与再右移；加测试）；`derived` 按 `spec["id"]` 分派：`flow.mode`（`GameMode $001D`==0→`"game"`；`TitleRoutine $001F`==0x1D→`"ending"`；否则 `"title"`，值域 `game|title|ending`）、`world.area`（`InArea $0074 & 0x0F`：0..4 → 语义区域 0..4，对应 Brinstar/Norfair/Kraid/Tourian/Ridley，文档/映射 meaning 写清）。遇到未注册 derived id 抛 `KeyError`（fail-loud）。
- 检测器（签名 `(prev: RawFrame|None, cur: RawFrame, scenario) -> list[tuple[str, dict]]` 或统一 `(prevs, curs)`；实现自定义但需 `detect_events` 输出按帧；所有事件检测遵守首帧 prev 为空语义）：
  - **prev 为空（首帧）语义（两侧统一）**：`*_changed`/`*_entered`/进入类事件在 prev 不存在时不触发；`detect_ending_reached` 条件在 cur 成立时可触发（不依赖 prev 变化）。
  - `detect_mode_change`：`mode(cur) != mode(prev)` 且 prev 非空 → `{"mode": cur_mode}`。
  - `detect_ending_reached`：`cur` 的 `title_routine == 0x1D` 且 `at_ending != 0` 且 prev 不满足 → `{"ending_kind": cur.ending_kind}`（实测校准：若真实序列在 at_ending/ending_type 上有差异，按 trace 证据调整并记录）。
  - `detect_room_entered`：`room(cur) != room(prev)` 且 `mode(cur)=="game"`，prev 必须非空（首帧不触发；以真实 trace 校准）→ `{"area": cur_area, "room": cur_room}`。
  - `detect_area_changed`：prev 非空且 `area(cur) != area(prev)`（仅按 area 变化；首帧不触发）→ `{"area": cur_area}`。
  - `detect_player_jumped`：`samus_status`（RAM `$0300`）从非 `{2,6}` 进入 `{2,6}` → `{"player_status": cur_status}`。
  - `detect_player_shot`：`$03D0/$03E0/$03F0` 任意槽 status（偏移 0）从 0 → 非 0 → `{}`（同一帧多个槽只发一条）。
  - `detect_player_died`：`$0300` 从非 `{7,8}` 进入 `{7,8}` → `{}`。
  - `detect_enemy_killed`：槽 0..5 `$6AF4 + slot*16 + 0` 从非 3 → 3（`EnemyStatus::Explode`）→ `{"enemy_type": cur[$6AF4+slot*16+0x0E]}`（每槽每条）。
  - `detect_item_collected`：`$6886`（`NumberOfUniqueItems` 字节数，每件 +2）增大 → `{"total": cur // 2}`（使用**语义物品数** = 字节/2；是否 /2 在规格/映射 meaning 写清；WP0.3 用真实 trace 验证）。
  - `detect_sfx_triggered`：`$0653/$0654/$0655` 每通道从 0 → 非 0 分别发一条 `{"channel": 1/2/3}`（1=SQ1,2=SQ2,3=Tri；`$0652` 噪声标注未用可选不加）。
  - `detect_password_submitted`：`TitleRoutine` 从 0x19 离开且 GameMode 变 0 → `{"accepted": True}`；`TitleRoutine` 从 0x19 变 0x18 → `{"accepted": False}`。**WP0.3 用 case-password-justin 真实 trace 验证这个序列；若实际序列不同（例如 valid 路径 TitleRoutine 变化不在同一帧），以 trace 证据修正检测器并更新本计划/映射 evidence。**
- `detect_events(obs, raws, scenario)`：按 `sorted(raws, key=frame)` 逐帧，按 `scenario["observe_events"]` 只检测声明的事件（未声明不输出），输出 `[{"frame": local_frame, "events": [...]}]`（仅当帧有事件时可省略空事件帧；`build_stream` 负责补齐每帧 `events: []`）。**只输出声明事件**，避免未覆盖事件进入比较。同帧事件产生顺序固定为：`ending_reached → game_mode_changed → area_changed → room_entered → player_jumped → player_shot → player_died → enemy_killed → item_collected → sfx_triggered → password_submitted`（Task 7 按完全相同的顺序与事件名）。
- `build_stream(obs, scenario, raws, *, mapping_version, emitter, input_sha256, pre_roll_frames=0)`：产出 header（`kind:"header"`, `schema_version:"presentation-contract-v1"`, `scenario`, `profile:"fidelity"`, `emitter`, `input`（`source`=scenario.input.kind、`file`、`sha256`=input_sha256、`start_frame`/`end_frame` 按 scenario/解析器有效范围）, `frames`, `mapping_version`, `alignment`=`{"pre_roll_frames": pre_roll_frames}`）与每帧记录 `{"kind":"frame","frame":f,"state":{...},"events":[...]}`；`state` 只放场景声明的字段；缺失字段不写（不写默认值）；按帧号升序；同帧 `events` 保持事件产生顺序（检测器固定评估顺序；同类型多条按产生顺序），**不按** `observe_events` 的声明顺序重排。
- 检测器/规则注册字典：
  - `REGISTERED_RULES = set(FIELD_RULES)`
  - `REGISTERED_DETECTORS = {"detect_mode_change", ...}`（全部 11 个）
  - 增加 `compute_mapping_version(obs)` 使用 `schema.mapping_version`。

- [x] **Step 4: 跑测试 + `run.py check`**

Run: `python3 -m pytest tools/tests/test_contract_oracle_adapter.py tools/tests/test_contract_manifests.py -v`
Run: `python3 tools/contract/run.py check` → 0（打印 mapping_version）。
Run: `python3 tools/contract/run.py list` → 列出 11+ 场景。

- [x] **Step 5: 提交（Task 3）**

```bash
git add tools/contract/oracle_adapter.py tools/tests/test_contract_oracle_adapter.py tools/contract/schema.py tools/contract/run.py
git commit -m "feat(contract): oracle 解码适配器注册表与字段/事件语义转换（WP0.3 基础）"
```
- [x] **Step 6: 独立对抗复核（WP0.1 收口）**

派独立 verifier（不得为实施者；独立分支/worktree，只读复核为主）对 Task 1–3 的清单 schema/校验基础、三个清单与 oracle 适配器注册表 以证伪立场复核：逐条核对规格对应章节、复算测试/命令读数、检查关键断言有效性（必要时做变异测试）、确认未改门禁/未放宽阈值/产物不入库。记录 verdict（pass/fail + 阻断清单 + 非阻断建议）到基线报告或交接记录；**fail 必须先修复、追加 commit 再复核，直到 pass 才进入下一任务**。


---

### Task 4: 观测流校验、比较器与报告 CLI（WP0.2）

**Files (Task 4):**
- Modify: `tools/contract/schema.py`（`RawFrame` 若未在 Task 3 共享、`validate_stream`、`stream_sha256`、`read_stream`）
- Create: `tools/contract/compare.py`
- Create: `tools/contract/report.py`
- Modify: `tools/contract/run.py`（加 `compare` 子命令）
- Test: `tools/tests/test_contract_stream.py`
- Test: `tools/tests/test_contract_compare.py`

**Interfaces (Task 4):**
- Consumes: `schema`、`oracle_adapter`。
- Produces (Task 4):
  - `schema.read_stream(path: Path) -> tuple[dict, list[dict]]`（返回 `(header, frame_records)`，解析失败抛 `ContractError` 或返回错误列表；设计成 `read_stream` 抛 `StreamError(msg)`，由 CLI 捕获转退出 2）
  - `schema.validate_stream(header: dict, frames: list[dict], scenario: dict, obs: dict, *, obs_fields: list[str], obs_events: list[str], repo_root: Path = ROOT) -> list[str]`
  - `schema.stream_sha256(header: dict, frames: list[dict]) -> str`（对每个 record 的 `canonical_json(record)` 用 `\n` 连接后 SHA-256；不含尾随换行差异）
  - `compare.compare_streams(oracle_header, oracle_frames, impl_header, impl_frames, scenario, obs, tolerances) -> Outcome`（`Outcome` dataclass 字段 `status` in `pass|fail|error`、`result` in `match|diverge|not_covered|error`、`checks`、`first_divergence`、`not_covered`、`errors`）
  - `compare.exit_code(result: str) -> int`（`match`→0，`diverge`/`not_covered`→1，`error`→2）
  - `report.build_report(...) -> dict`、`report.summary_text(report) -> str`
  - `run.py compare --scenario <id> --oracle <path> --impl <path> [--report <path>] [--data-dir DIR]` → 退 0/1/2，默认写 `analysis/contract/<scenario>/report.json`。

- [x] **Step 1: 写失败测试**（`tools/tests/test_contract_compare.py` 核心用例）

```python
from __future__ import annotations
import hashlib, json, sys
from pathlib import Path
ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "tools"))
from contract import compare, schema  # noqa: E402


def input_sha(scenario):
    return hashlib.sha256((ROOT / scenario["input"]["file"]).read_bytes()).hexdigest()


def header(scenario, **kw):
    base = {
        "kind": "header", "schema_version": "presentation-contract-v1",
        "scenario": scenario["id"], "profile": "fidelity",
        "emitter": {"kind": "oracle", "tool": "fceux-2.2.3", "build": "capture-v1"},
        "input": {"source": scenario["input"]["kind"], "file": scenario["input"]["file"], "sha256": input_sha(scenario),
                  "start_frame": scenario["input"]["start_frame"],
                  "end_frame": scenario["input"]["end_frame"]},
        "frames": scenario["input"]["end_frame"] - scenario["input"]["start_frame"] + 1,
        "alignment": {"pre_roll_frames": 0},
        "mapping_version": "a"*64,
    }
    base.update(kw)
    return base


def frames_for(n, state=None, events=None):
    out = []
    for i in range(1, n + 1):
        out.append({"kind": "frame", "frame": i,
                    "state": dict(state or {}),
                    "events": list((events or {}).get(i, []))})
    return out


def test_compare_match_exit_zero():
    obs, sc, tol = schema.load_manifests(ROOT / "data" / "contract")
    scenario = next(s for s in sc["scenarios"] if s["id"] == "shoot-aim-down")
    # 构造一个场景仅观察 1 字段、1 事件（用玩具场景避免真实场景依赖）
    s = {"id": "t0", "tier": "T2", "observe_fields": ["flow.mode"],
         "observe_events": ["game_mode_changed"], "checkpoints": [2],
         "tolerance_ids": [],
         "input": {"kind": "movie_slice", "file": "movies/eien86-6725M.inputlog", "start_frame": 1, "end_frame": 2}}
    h = header(s, mapping_version=obs["mapping_version"])
    f = frames_for(2, {"flow.mode": "title"}, {2: [{"type": "game_mode_changed", "data": {"mode": "game"}}]})
    out = compare.compare_streams(h, f, h, f, s, obs, tol)
    assert out.result == "match" and out.status == "pass" and compare.exit_code(out.result) == 0


def test_compare_diverge_state_and_event_data():
    obs, sc, tol = schema.load_manifests(ROOT / "data" / "contract")
    s = {"id": "t0", "tier": "T2", "observe_fields": ["flow.mode"],
         "observe_events": ["game_mode_changed"], "checkpoints": [2], "tolerance_ids": [],
         "input": {"file": "movies/eien86-6725M.inputlog", "kind": "movie_slice", "start_frame": 1, "end_frame": 2}}
    h = header(s, mapping_version=obs["mapping_version"])
    ev_o = {1: [{"type": "game_mode_changed", "data": {"mode": "title"}}]}
    ev_i = {1: [{"type": "game_mode_changed", "data": {"mode": "game"}}]}
    out = compare.compare_streams(h, frames_for(2, {"flow.mode": "title"}, ev_o),
                                   h, frames_for(2, {"flow.mode": "title"}, ev_i), s, obs, tol)
    assert out.result == "diverge"
    assert out.first_divergence["category"] == "event_mismatch"


def test_compare_not_covered_when_event_absent_both_sides():
    obs, sc, tol = schema.load_manifests(ROOT / "data" / "contract")
    s = {"id": "t0", "tier": "T2", "observe_fields": ["flow.mode"],
         "observe_events": ["game_mode_changed"], "checkpoints": [2], "tolerance_ids": [],
         "input": {"kind": "movie_slice", "file": "movies/eien86-6725M.inputlog", "end_frame": 2, "start_frame": 1}}
    h = header(s, mapping_version=obs["mapping_version"])
    f = frames_for(2, {"flow.mode": "title"}, {})
    out = compare.compare_streams(h, f, h, f, s, obs, tol)
    assert out.result == "not_covered" and out.status == "fail"
    assert any(n["event"] == "game_mode_changed" for n in out.not_covered)


def test_stream_validation_rejects_bad_frame_count_and_dup():
    obs, sc, tol = schema.load_manifests(ROOT / "data" / "contract")
    s = {"id": "t0", "tier": "T2", "observe_fields": ["flow.mode"], "observe_events": [],
         "checkpoints": [1], "tolerance_ids": [],
         "input": {"kind": "movie_slice", "start_frame": 1, "end_frame": 2, "file": "movies/eien86-6725M.inputlog"}}
    h = header(s, mapping_version=obs["mapping_version"])
    f = frames_for(2, {"flow.mode": "title"})
    f[1]["frame"] = 1  # 重复帧
    errs = schema.validate_stream(h, f, s, obs, obs_fields=["flow.mode"], obs_events=[])
    assert errs


def test_unknown_state_field_and_undeclared_event_are_ignored():
    obs, sc, tol = schema.load_manifests(ROOT / "data" / "contract")
    s = {"id": "t0", "tier": "T2", "observe_fields": ["flow.mode"],
         "observe_events": ["game_mode_changed"], "checkpoints": [2], "tolerance_ids": [],
         "input": {"start_frame": 1, "end_frame": 2, "kind": "movie_slice", "file": "movies/eien86-6725M.inputlog"}}
    h = header(s, mapping_version=obs["mapping_version"])
    f = frames_for(2, {"flow.mode": "title", "player.position_x": 99},
                   {1: [{"type": "sfx_triggered", "data": {"channel": 1}}]})
    assert schema.validate_stream(h, f, s, obs, obs_fields=["flow.mode"],
                                  obs_events=["game_mode_changed"]) == []
    out = compare.compare_streams(h, f, h, f, s, obs, tol)
    assert out.result == "not_covered"  # 只有声明事件缺席；额外字段/未声明事件不参与比较


def test_compare_error_result_for_invalid_header():
    obs, sc, tol = schema.load_manifests(ROOT / "data" / "contract")
    s = {"id": "t0", "tier": "T2", "observe_fields": ["flow.mode"],
         "observe_events": ["game_mode_changed"], "checkpoints": [2], "tolerance_ids": [],
         "input": {"kind": "movie_slice", "file": "movies/eien86-6725M.inputlog",
                   "start_frame": 1, "end_frame": 2}}
    h = header(s, mapping_version=obs["mapping_version"])
    f = frames_for(2, {"flow.mode": "title"})
    bad = dict(h, emitter={"kind": "bogus", "tool": "x", "build": "y"})
    out = compare.compare_streams(bad, f, h, f, s, obs, tol)
    assert out.result == "error" and out.status == "error"
    assert compare.exit_code(out.result) == 2
```

- [x] **Step 2: 运行确认失败（Task 4）**

- [x] **Step 3: 实现（Task 4）**

`schema.py` 追加：
- `read_stream(path)`：逐行 `json.loads`，第一行 `kind == "header"`，后续 `kind == "frame"`；JSON 失败/缺 header/非法行抛 `StreamError(str)`；返回 `(header, frames)`。
- `validate_stream(header, frames, scenario, obs, obs_fields, obs_events, repo_root=ROOT)`：
  - header：`kind == "header"`、`schema_version == SCHEMA_VERSION`、`scenario == scenario["id"]`、`profile == "fidelity"`、`emitter` 为 dict 且 `kind in {"oracle","impl"}`、`tool`/`build` 为非空字符串（oracle 的 `tool` 记仿真器版本如 `fceux-2.2.3`，`build` 记采集脚本/ROM 标签）；`input` 为 dict 且 `source == scenario.input.kind`、`file` 相同、`sha256` 等于仓库输入文件实际 SHA-256（`hashlib.sha256((repo_root / file).read_bytes()).hexdigest()`；文件缺失或哈希不等→error）、`start_frame`/`end_frame` 等于场景有效帧范围（scenario_case 恒为 `1..parse_scenario(repo_root / file)["frames"]`，清单的显式值必须与之相等——Task 1 已校验；movie_slice 取清单声明）；`frames` int 等于帧列表长度且等于有效帧数；`mapping_version == obs["mapping_version"]`；`alignment` 若存在只含 `pre_roll_frames`（非负 int），缺省视为 0，且必须等于场景 `oracle_alignment.pre_roll_frames`（缺省 0）；`movie_slice` 时 `pre_roll_frames` 必须为 0。
  - 帧：每帧 `kind=="frame"`、`frame` 整数序列严格为 1..N（缺帧/重复/乱序/多余→错误）；`state` 为 dict（**允许额外字段**：规格 §4.3 明确未声明字段不比较，不属于结构错误）；`events` 为 list，每项 `type` 为非空 str、`data` dict（**允许未声明事件**：规格 §4.3 明确未声明事件被忽略，比较器只筛 `obs_events` 声明项）。
  - 返回错误字符串列表（空=合法）。
- `stream_sha256`：按上述 canonical 规则。

`compare.py`：
- `compare_streams` 流程：清单/场景合法性（调用 `schema.validate_stream` 两侧；不正确→`error`，`first_divergence={"category":"header_mismatch"/"adapter_error",...}` 视错误来源；`validate_stream` 返回错误用 `error` 结果）；header 双方交叉一致性（`scenario/profile/input`（整 dict）/`frames`/`mapping_version`/`alignment`（缺省按 `{"pre_roll_frames":0}` 归一）相等；不相等→error header_mismatch）；然后：
  - 字段检查：对每个 `checkpoint` 帧及 `scenario.observe_fields`（忽略 state 中的额外字段）：
    - 如果 oracle 或 impl 该帧 `state` 缺该字段 → 记 `not_covered`（字段缺失侧、字段、帧）；不写默认值。
    - 否则值不等 → 记 `diverge`（分类 `state_mismatch`，含期望/实际、帧）。
  - 事件检查（v1 无容差时；Task 5 接入容差）：对 `observe_events` 的**每个事件类型** `t` 分别处理：
    - 展平两侧该类型事件列表 `[(frame, data)]`；若两侧中任一侧整场景该类型总数为 0（含两侧均为 0）→ 记该类型的 `not_covered`（事件类型、缺失侧），不进入 diverge。
    - 否则要求两侧该类型列表长度相等、逐个 frame/data 相等；不等 → `diverge`（`event_mismatch`）。
    - `observe_events` 为空时不做事件检查（不得误记 not_covered），只有字段/检查点检查。
  - `result` 选择：有 error→error；否则有 diverge→diverge；否则有 not_covered→not_covered；否则 match。`status`：`pass` 仅当 result==match，否则 `fail`（error→`error`）。
- `report.build_report(scenario_id, outcome, oracle_header, impl_header, stream_shas, runs, commands)`：包含 §7.2 所有字段：`scenario`、`schema_version`、`status`、`result`、`runs`（每侧运行次数、各次流 sha256、build 标签/oracle 版本）、`checks`（events/checkpoints/tolerances 摘要）、`first_divergence`（None 或 `{frame, category, expected, actual}`）、`not_covered`（列表）、`media`（空/诊断）、`commands`（复现命令列表与输入哈希）。`summary_text` 一行中文摘要 + 首分歧 + not_covered 数量。
- `run.py compare`：按 `--scenario` 加载清单（`--data-dir` 默认仓库 `data/contract`）、读取两侧流（捕获 `StreamError`→退出 2）、调用 compare、写报告（`--report` 默认 `analysis/contract/<id>/report.json`，自动建目录），stdout 打印 summary，退出码 `exit_code(outcome.result)`（error→2）。必须写 CLI 合成测试覆盖退出码 0/1/2（见 Task 5 的 `test_compare_cli_exit_codes_0_1_2`）；不得把 CLI 测试标为可选。

- [x] **Step 4: 跑测试**

Run: `python3 -m pytest tools/tests/test_contract_stream.py tools/tests/test_contract_compare.py tools/tests/test_contract_manifests.py -v`

- [x] **Step 5: 提交（Task 4）**

```bash
git add tools/contract/schema.py tools/contract/compare.py tools/contract/report.py tools/contract/run.py tools/tests/test_contract_stream.py tools/tests/test_contract_compare.py
git commit -m "feat(contract): 规范观测流校验、比较器与报告（WP0.2 核心）"
```

---

### Task 5: 容差窗口、T1 判定与 `selftest`（WP0.2）

**Files (Task 5):**
- Modify: `tools/contract/compare.py`
- Modify: `tools/contract/schema.py`（容差交叉校验：窗口重叠/越界/场景引用）
- Modify: `tools/contract/run.py`（`selftest` 子命令）
- Test: `tools/tests/test_contract_tolerance_t1.py`

**Interfaces (Task 5):**
- Consumes: Task 4 的 `compare_streams` 结构与报告字段。
- Produces (Task 5):
  - 事件比较在 `compare_streams` 内按容差规则执行（见下）
  - `schema.validate_scenario_tolerances(scenario, tolerances, obs) -> list[str]`（被 `validate_scenarios` 调用）
  - `run.py selftest` → 运行 `python3 -m pytest tools/tests/test_contract_*.py -q`，返回 0/2（失败时退出 2，stdout 显示失败摘要）。

- [x] **Step 1: 写失败测试**（覆盖七向量与 T1）

```python
from __future__ import annotations
import hashlib
import subprocess
import sys
from pathlib import Path
ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "tools"))
from contract import compare, schema  # noqa: E402


def base_scenario():
    return {"id": "tol", "tier": "T2", "observe_fields": ["flow.mode"],
            "observe_events": ["game_mode_changed"], "checkpoints": [5, 10], "tolerance_ids": ["w1"],
            "input": {"file": "movies/eien86-6725M.inputlog", "kind": "movie_slice",
                      "start_frame": 1, "end_frame": 10}}


def tol_doc(max_shift=2, to_frame=6):
    return {"schema_version": "tolerances-v1", "tolerances": [{
        "id": "w1", "kind": "lag_window", "segment": {"from_frame": 4, "to_frame": to_frame},
        "events": ["game_mode_changed"], "max_shift_frames": max_shift,
        "reason": "test", "evidence": "test"}]}


def input_sha(scenario):
    return hashlib.sha256(Path(ROOT / scenario["input"]["file"]).read_bytes()).hexdigest()


def mk_header(obs, scenario, n):
    inp = scenario["input"]
    return {"kind": "header", "schema_version": "presentation-contract-v1",
            "scenario": scenario["id"], "profile": "fidelity",
            "emitter": {"kind": "oracle", "tool": "fceux-2.2.3", "build": "capture-v1"},
            "input": {"source": inp["kind"], "file": inp["file"], "sha256": input_sha(scenario),
                      "start_frame": inp["start_frame"], "end_frame": inp["end_frame"]},
            "frames": n, "mapping_version": obs["mapping_version"],
            "alignment": {"pre_roll_frames": 0}}


def mk_stream(obs, scenario, n, ev_oracle, ev_impl, state_o=None, state_i=None):
    h = mk_header(obs, scenario, n)
    def fr(ev, st):
        evs = set(ev)
        return [{"kind": "frame", "frame": f,
                 "state": dict(st if st is not None else {"flow.mode": "title"}),
                 "events": ([{"type": "game_mode_changed", "data": {"mode": "game"}}] if f in evs else [])}
                for f in range(1, n + 1)]
    return h, fr(ev_oracle, state_o), h, fr(ev_impl, state_i)


def test_tolerance_plus_minus_one_passes():
    obs, _, _ = schema.load_manifests(ROOT / "data/contract")
    sc = base_scenario(); tol = tol_doc(2)
    h, fo, _, fi = mk_stream(obs, sc, 10, {5}, {4})
    out = compare.compare_streams(h, fo, h, fi, sc, obs, tol)
    assert out.result == "match", out


def test_tolerance_exceed_max_shift_fails():
    obs, _, _ = schema.load_manifests(ROOT / "data/contract")
    sc = base_scenario(); tol = tol_doc(1, to_frame=8)  # 5 与 7 都在窗口 [4,8] 内
    h, fo, _, fi = mk_stream(obs, sc, 10, {5}, {7})
    out = compare.compare_streams(h, fo, h, fi, sc, obs, tol)
    assert out.result == "diverge"
    assert out.first_divergence["category"] == "phase_tolerance_exceeded"


def test_tolerance_missing_or_extra_event_in_window_fails():
    obs, _, _ = schema.load_manifests(ROOT / "data/contract")
    sc = base_scenario(); tol = tol_doc(2)
    h, fo, _, fi = mk_stream(obs, sc, 10, {5}, {4, 6})
    out = compare.compare_streams(h, fo, h, fi, sc, obs, tol)
    assert out.result == "diverge"
    assert out.first_divergence["category"] == "event_mismatch"


def test_tolerance_order_reversal_fails():
    ok, reason = compare._match_event_pairs(
        [(5, {"mode": "game"}), (6, {"mode": "game"})],
        [(6, {"mode": "game"}), (5, {"mode": "game"})], 2)
    assert not ok and reason in ("order_reversed", "event_mismatch")


def test_tolerance_end_frame_state_mismatch_fails():
    obs, _, _ = schema.load_manifests(ROOT / "data/contract")
    sc = base_scenario(); tol = tol_doc(2)
    h, fo, _, fi = mk_stream(obs, sc, 10, {5}, {4})
    fi[9]["state"]["flow.mode"] = "game"
    out = compare.compare_streams(h, fo, h, fi, sc, obs, tol)
    assert out.result == "diverge"
    assert out.first_divergence["category"] == "state_mismatch"


def test_event_outside_window_not_exempted():
    obs, _, _ = schema.load_manifests(ROOT / "data/contract")
    sc = base_scenario(); tol = tol_doc(2)
    h, fo, _, fi = mk_stream(obs, sc, 10, {8}, {9})
    out = compare.compare_streams(h, fo, h, fi, sc, obs, tol)
    assert out.result == "diverge"


def test_not_covered_is_per_event_type_not_whole_scenario():
    obs, _, _ = schema.load_manifests(ROOT / "data/contract")
    sc = base_scenario()
    sc["observe_events"] = ["game_mode_changed", "room_entered"]
    tol = tol_doc(2)
    h = mk_header(obs, sc, 10)
    def frames(with_room):
        return [{"kind": "frame", "frame": f, "state": {"flow.mode": "title"},
                 "events": ([{"type": "game_mode_changed", "data": {"mode": "game"}}] if f == 5 else [])
                           + ([{"type": "room_entered", "data": {"area": 0, "room": 1}}] if with_room and f == 4 else [])}
                for f in range(1, 11)]
    out = compare.compare_streams(h, frames(True), h, frames(False), sc, obs, tol)
    assert out.result == "not_covered"
    assert any(n["event"] == "room_entered" for n in out.not_covered)


def test_window_only_applies_to_listed_event_types():
    obs, _, _ = schema.load_manifests(ROOT / "data/contract")
    sc = base_scenario()
    sc["observe_events"] = ["game_mode_changed", "room_entered"]
    tol = tol_doc(2)  # 窗口只列 game_mode_changed
    h = mk_header(obs, sc, 10)

    def fr(evs):
        return [{"kind": "frame", "frame": f, "state": {"flow.mode": "title"},
                 "events": [{"type": t, "data": ({"mode": "game"} if t == "game_mode_changed"
                                                  else {"area": 0, "room": 1})}
                            for t, ef in evs if ef == f]}
                for f in range(1, 11)]

    out = compare.compare_streams(h, fr([("game_mode_changed", 5), ("room_entered", 5)]),
                                  h, fr([("game_mode_changed", 5), ("room_entered", 6)]),
                                  sc, obs, tol)
    assert out.result == "diverge"
    assert out.first_divergence["category"] == "event_mismatch"


def test_overlap_or_out_of_range_windows_is_manifest_error():
    obs, _, _ = schema.load_manifests(ROOT / "data/contract")
    sc = base_scenario()
    tol = {"schema_version": "tolerances-v1", "tolerances": [
        {"id": "w1", "kind": "lag_window", "segment": {"from_frame": 4, "to_frame": 6},
         "events": ["game_mode_changed"], "max_shift_frames": 2, "reason": "r", "evidence": "e"},
        {"id": "w2", "kind": "lag_window", "segment": {"from_frame": 6, "to_frame": 8},
         "events": ["game_mode_changed"], "max_shift_frames": 2, "reason": "r", "evidence": "e"}]}
    sc["tolerance_ids"] = ["w1", "w2"]
    assert schema.validate_scenario_tolerances(sc, tol, obs) != []
    tol["tolerances"][1]["segment"] = {"from_frame": 7, "to_frame": 11}
    assert schema.validate_scenario_tolerances(sc, tol, obs) != []


def t1_scenario():
    return {"id": "t1", "tier": "T1",
            "observe_fields": ["flow.mode", "flow.ending_kind", "player.health"],
            "observe_events": ["ending_reached", "area_changed", "item_collected", "enemy_killed", "room_entered"],
            "checkpoints": [10], "tolerance_ids": [],
            "input": {"file": "movies/eien86-6725M.inputlog", "kind": "movie_slice",
                      "start_frame": 1, "end_frame": 10}}


def t1_events():
    return {1: [
        {"type": "ending_reached", "data": {"ending_kind": 0}},
        {"type": "area_changed", "data": {"area": 0}},
        {"type": "item_collected", "data": {"total": 1}},
        {"type": "enemy_killed", "data": {"enemy_type": 9}},
        {"type": "room_entered", "data": {"area": 0, "room": 0}},
    ]}


def t1_stream(obs, sc, events):
    h = mk_header(obs, sc, 10)
    frames = [{"kind": "frame", "frame": f,
               "state": {"flow.mode": "ending", "flow.ending_kind": 0, "player.health": 10},
               "events": events.get(f, [])} for f in range(1, 11)]
    return h, frames


def test_t1_requires_both_ending_and_event_counts():
    obs, _, _ = schema.load_manifests(ROOT / "data/contract")
    sc = t1_scenario()
    ho, fo = t1_stream(obs, sc, t1_events())
    hi, fi = t1_stream(obs, sc, {})
    out = compare.compare_streams(ho, fo, hi, fi, sc, obs, {"schema_version": "tolerances-v1", "tolerances": []})
    assert out.result == "not_covered"


def test_t1_pass_requires_all_declared_fields_equal_at_end_frame():
    obs, _, _ = schema.load_manifests(ROOT / "data/contract")
    sc = t1_scenario()
    ho, fo = t1_stream(obs, sc, t1_events())
    hi, fi = t1_stream(obs, sc, t1_events())
    tol = {"schema_version": "tolerances-v1", "tolerances": []}
    out = compare.compare_streams(ho, fo, hi, fi, sc, obs, tol)
    assert out.result == "match"
    fi[9]["state"]["player.health"] = 9
    out = compare.compare_streams(ho, fo, hi, fi, sc, obs, tol)
    assert out.result == "diverge"
    assert out.first_divergence["category"] == "state_mismatch"


def test_selftest_cli_returns_zero():
    r = subprocess.run([sys.executable, "tools/contract/run.py", "selftest"], cwd=ROOT,
                       capture_output=True, text=True)
    assert r.returncode == 0, r.stdout + r.stderr


def test_compare_cli_exit_codes_0_1_2(tmp_path):
    obs, _, _ = schema.load_manifests(ROOT / "data/contract")
    sc = {"schema_version": "scenarios-v1", "scenarios": [{
        "id": "t-cli", "title": "t", "purpose": "t", "tier": "T2",
        "input": {"kind": "movie_slice", "file": "movies/eien86-6725M.inputlog",
                  "start_frame": 1, "end_frame": 2},
        "profile": "fidelity", "observe_fields": ["flow.mode"], "observe_events": [],
        "checkpoints": [2], "tolerance_ids": [], "media": {}, "notes": "t"}]}
    dd = tmp_path / "data"; dd.mkdir()
    (dd / "observation_map.json").write_text(schema.canonical_json(obs), encoding="utf-8")
    (dd / "scenarios.json").write_text(schema.canonical_json(sc), encoding="utf-8")
    (dd / "tolerances.json").write_text(schema.canonical_json(
        {"schema_version": "tolerances-v1", "tolerances": []}), encoding="utf-8")
    h = mk_header(obs, {"id": "t-cli", "input": sc["scenarios"][0]["input"]}, 2)
    def wr(p, fs):
        p.write_text("\n".join(schema.canonical_json(x) for x in [h, *fs]) + "\n", encoding="utf-8")
    def fr(mode):
        return [{"kind": "frame", "frame": f, "state": {"flow.mode": mode}, "events": []} for f in (1, 2)]
    def run_compare(o, i):
        r = subprocess.run([sys.executable, "tools/contract/run.py", "compare", "--scenario", "t-cli",
                            "--data-dir", str(dd), "--oracle", str(o), "--impl", str(i),
                            "--report", str(tmp_path / "rep.json")],
                           cwd=ROOT, capture_output=True, text=True)
        return r.returncode
    o = tmp_path / "o.jsonl"; i = tmp_path / "i.jsonl"
    wr(o, fr("title")); wr(i, fr("title"))
    assert run_compare(o, i) == 0
    wr(i, fr("game"))
    assert run_compare(o, i) == 1
    i.write_text("not json\n", encoding="utf-8")
    assert run_compare(o, i) == 2
```

- [x] **Step 2: 运行确认失败（Task 5）**

- [x] **Step 3: 实现（Task 5）**

容差算法（严格按规格 §5.3）：
1. `schema.validate_scenarios` 对引用容差的场景调用 `validate_scenario_tolerances`：场景 `tolerance_ids` 所有条目存在且 `kind=="lag_window"`；每个容差 `segment.from_frame <= segment.to_frame <= end_frame`，窗口在整个场景帧范围 [1,end_frame] 内；场景内引用的所有容差窗口两两不重叠（按帧区间，任一 overlap → 错误）；引用容差的场景 `checkpoints` 含 `end_frame`，且对每个窗口，存在一个检查点 `cp` 满足 `cp > to_frame` 或 `to_frame == end_frame` 且 `cp == end_frame`（即取窗口后首个检查点）。（`validate_tolerances` 已做基础验证。）
2. `compare.compare_streams` 事件比较（严格按规格 §5.3）：
   - 对 `scenario.observe_events` 中的每个事件类型 `t` 分别比较：取两侧该类型事件列表 `[(frame, data)]`（按帧升序、保留产生顺序）。
     - 若两侧中任一侧整场景该类型总数为 0（含两侧均为 0）→ 记该类型的 `not_covered`，该类型不再做其他比较；仅此情况记 `not_covered`（`observe_events` 为空时不做事件检查）。
     - 否则按下列容差/严格集合规则比较该类型。
     - 仅当容差窗口 `w["events"]` 含 `t` 且 `from <= frame <= to` 时，该事件属于 `w` 的容差集合；其余事件（窗口外事件、以及窗口内但 `w["events"]` 未列出 `t` 的事件）一律进入严格集合。
     - 严格集合：两侧长度必须相等且逐项 `(frame, data)` 相等，否则 diverge（`event_mismatch`）；窗口内未列类型的事件即便偏移也判 `event_mismatch`，不得被窗口吸收。
     - 对每个适用窗口 `w`（按 `from` 升序）：取该类型在窗口内的事件对，调用 `compare._match_event_pairs(o_pairs, i_pairs, max_shift) -> (bool, str|None)`：长度不等→`(False,"event_mismatch")`；逐项 `abs(o.frame - i.frame) > max_shift`→`(False,"phase_tolerance_exceeded")`；两侧帧序反转（`o_frames[k] < o_frames[k+1]` 时 `i_frames[k] > i_frames[k+1]`，逆向同理）→`(False,"order_reversed")`；`o.data != i.data`→`(False,"event_mismatch")`；否则 `(True,None)`。
     - 一个事件只属于其类型命中的窗口；窗口重叠由清单校验禁止。顺序反转用 `_match_event_pairs` 直接单测。
3. T1 额外检查（在 manifest 校验与 compare 中）：`schema.validate_scenarios` 对 `tier=="T1"` 检查 §7.4 字段（已部分 Task 1 实现；补齐事件五类、`checkpoints` 含 `end_frame`、`observe_fields` 规则）。compare 中：若 `tier=="T1"`，通用比较已按 §7.1 给出字段/事件结果；显式检查仅为：两侧 `ending_reached` 均出现（任一侧整场景为 0 → `not_covered`，不得升级为 `diverge`）、`end_frame` 检查点 state 的全部 `observe_fields` 都存在且相等（缺失→`not_covered`，值不等→`diverge`）。事件计数只在两侧该类型整场景均非空时比较（通用规则已保证：任一侧为 0 记 `not_covered`），T1 不另立与 §7.1 冲突的计数规则。
4. `run.py selftest` 子命令：`subprocess.run([sys.executable, "-m", "pytest", *sorted(glob("tools/tests/test_contract_*.py")), "-q"], cwd=ROOT)`；返回 0 当 rc=0 否则 2；stdout 显示摘要。

- [x] **Step 4: 跑测试**

Run: `python3 -m pytest tools/tests/test_contract_tolerance_t1.py -v`
Run: `python3 tools/contract/run.py selftest`（此时所有 `test_contract_*` 测试通过；耗时约几秒）。

- [x] **Step 5: 提交（Task 5）**

```bash
git add tools/contract/compare.py tools/contract/schema.py tools/contract/run.py tools/tests/test_contract_tolerance_t1.py
git commit -m "feat(contract): lag_window 容差、T1 整片判定与 selftest（WP0.2）"
```
- [x] **Step 6: 独立对抗复核（WP0.2 收口）**

派独立 verifier（不得为实施者；独立分支/worktree，只读复核为主）对 Task 4–5 的流校验、比较器、报告 CLI、容差窗口与 T1 判定 以证伪立场复核：逐条核对规格对应章节、复算测试/命令读数、检查关键断言有效性（必要时做变异测试）、确认未改门禁/未放宽阈值/产物不入库。记录 verdict（pass/fail + 阻断清单 + 非阻断建议）到基线报告或交接记录；**fail 必须先修复、追加 commit 再复核，直到 pass 才进入下一任务**。


---

### Task 6: oracle 采集驱动（WP0.3）

**Files (Task 6):**
- Create: `tools/contract/oracle_driver.py`
- Modify: `tools/contract/run.py`（`capture-oracle` 子命令）
- Test: `tools/tests/test_contract_oracle_driver.py`

**Interfaces (Task 6):**
- Consumes: `contract.oracle_adapter`（`RawFrame`、`build_stream`、`REGISTERED_RULES`、`REGISTERED_DETECTORS`、`capture_addresses`）、`tools/scenario_run.py`（`parse_scenario`、`expand_pads`）、`tools/movie_ref/movie_sched.py`（`build_plan`）、`tools/movie_import.py`（`convert`）、`tools/fceux_capture.py`（`_find_fceux`、`_win_path`、`FCEUX_BUTTON_NAME`、`BUTTON_ORDER`、`FCEUX_SHA`）。
- Produces (Task 6):
  - `@dataclass(frozen=True) class CaptureInputs`：`joy: dict[int,int]`（**原始帧号** → pad bits）、`joy2: dict[int,int]`、`fixtures: list[dict]`（`frame` 为原始帧号，`addr`/`value` 为 DSL 十六进制字符串）、`base_raw: int`、`frames: int`（本地帧数 N）、`pre_roll: int`；`total_raw_frames = base_raw + frames`；`local_frame(raw: int) -> int` = `raw - base_raw`
  - `prepare_capture_inputs(scenario: dict, *, repo_root: Path, data_dir: Path) -> CaptureInputs`
  - `build_capture_lua(inputs: CaptureInputs, addresses: list[int], out_jsonl_win_path: str) -> str`
  - `run_fceux_lua(lua_text: str, *, repo_root: Path, fceux_exe: Path | None = None, timeout_s: int = 900) -> None`
  - `read_raw_jsonl(path: Path) -> list[oracle_adapter.RawFrame]`
  - `capture_oracle(scenario_id: str, *, data_dir: Path = schema.DEFAULT_DATA_DIR, repo_root: Path = ROOT, out_dir: Path | None = None, fceux_exe: Path | None = None) -> Path`：写 `analysis/contract/<id>/raw/oracle.raw.jsonl` 与 `oracle.jsonl`，返回 `oracle.jsonl` 路径
  - CLI：`run.py capture-oracle <scenario-id> [--data-dir DIR] [--out DIR] [--raw-only]` → 0/2

- [x] **Step 1: 写失败测试**（`tools/tests/test_contract_oracle_driver.py`）

```python
from __future__ import annotations
import sys, json, hashlib
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "tools"))
from contract import oracle_adapter as A  # noqa: E402
from contract import oracle_driver as D  # noqa: E402
from contract import schema  # noqa: E402


def _scenario(sc_id):
    _, sc, _ = schema.load_manifests(ROOT / "data" / "contract")
    return next(s for s in sc["scenarios"] if s["id"] == sc_id)


def test_capture_addresses_cover_fields_and_detectors():
    obs, _, _ = schema.load_manifests(ROOT / "data" / "contract")
    addrs = A.capture_addresses(obs)
    for a in (0x001D, 0x001F, 0x005A, 0x0074, 0x0106, 0x0107, 0x0300, 0x030D,
              0x030E, 0x0653, 0x0654, 0x0655, 0x03D0, 0x03E0, 0x03F0, 0x6872,
              0x6883, 0x6886, 0x6AF4):
        assert a in addrs
    assert addrs == sorted(set(addrs))


def test_prepare_case_with_pre_roll_shifts_whole_timeline():
    sc = dict(_scenario("boot-title-start"))
    inp0 = D.prepare_capture_inputs(sc, repo_root=ROOT, data_dir=ROOT / "data" / "contract")
    sc2 = dict(sc)
    sc2["oracle_alignment"] = {"pre_roll_frames": 2, "evidence": "test"}
    inp2 = D.prepare_capture_inputs(sc2, repo_root=ROOT, data_dir=ROOT / "data" / "contract")
    assert inp0.base_raw == 0 and inp2.base_raw == 2
    assert inp0.frames == inp2.frames == 1610
    assert inp2.total_raw_frames == 1612
    assert set(inp2.joy) == {f + 2 for f in inp0.joy}
    assert {f["frame"] for f in inp2.fixtures} == {f["frame"] + 2 for f in inp0.fixtures}
    assert inp2.local_frame(3) == 1


def test_prepare_movie_slice_replays_prefix_and_keeps_pre_roll_zero():
    sc = {"id": "m", "tier": "T2", "profile": "fidelity",
          "input": {"kind": "movie_slice", "file": "movies/eien86-6725M.inputlog",
                    "start_frame": 2, "end_frame": 20},
          "observe_fields": ["flow.mode"], "observe_events": ["game_mode_changed"],
          "checkpoints": [20], "tolerance_ids": []}
    inp = D.prepare_capture_inputs(sc, repo_root=ROOT, data_dir=ROOT / "data" / "contract")
    assert inp.base_raw == 1 and inp.frames == 19 and inp.pre_roll == 0
    assert inp.total_raw_frames == 20
    # 前缀 1 也包含在内；整表输入必须过滤到 1..end（不补零、不带 end 之后的按键）
    assert inp.joy and {8, 17} <= set(inp.joy) and max(inp.joy) <= 20
    assert inp.local_frame(2) == 1 and inp.local_frame(20) == 19
    bad = json.loads(json.dumps(sc))
    bad["oracle_alignment"] = {"pre_roll_frames": 1, "evidence": "x"}
    try:
        D.prepare_capture_inputs(bad, repo_root=ROOT, data_dir=ROOT / "data" / "contract")
    except ValueError:
        pass
    else:
        raise AssertionError("movie_slice 非零 pre_roll 必须 fail-loud")


def test_capture_lua_is_sparse_and_emits_local_frames_after_base_raw():
    inp = D.CaptureInputs(joy={3: 0x08}, joy2={}, fixtures=[], base_raw=2, frames=4, pre_roll=2)
    lua = D.build_capture_lua(inp, [0x0010, 0x001D], "Z:\\tmp\\r.jsonl")
    assert "local frames=6" in lua
    assert "press[#press+1]={f=3,b={up=true}}" in lua
    assert "addrs[#addrs+1]=0x0010" in lua and "addrs[#addrs+1]=0x001d" in lua
    assert "if f > 2 and f <= 6 then" in lua
    assert "f=3,b={up=true}" in lua
    assert "f=1,b=" not in lua and "f=2,b=" not in lua
    assert 'string.format(\'"f":%d\', f - 2)' in lua
    # 预热帧 1..2 不应用 fixture/输入：press/fx 只含 raw>=3


def test_read_raw_jsonl_roundtrip(tmp_path):
    p = tmp_path / "r.jsonl"
    p.write_text(json.dumps({"f": 1, "v": {"0010": 16, "0020": 52, "030d": 32}}) + "\n",
                 encoding="utf-8")
    raws = D.read_raw_jsonl(p)
    assert len(raws) == 1 and raws[0].frame == 1
    assert raws[0].read_u8(0x10) == 0x10 and raws[0].read_u8(0x030D) == 0x20
    assert raws[0].wram == {}
```

- [x] **Step 2: 运行确认失败（Task 6）**

Run: `python3 -m pytest tools/tests/test_contract_oracle_driver.py -v`

- [x] **Step 3: 实现 `tools/contract/oracle_driver.py`**

1. 地址集合由 `oracle_adapter.capture_addresses(obs)` 提供（Task 3 已定义 `DETECTOR_ADDRESSES`/`detector_addresses()`/`capture_addresses()`，本文件不得自写字面地址表）。采集地址集 = 该返回值，必须覆盖 §6.1「映射地址全集」（加测试断言每个字段地址都在结果里）。
2. `prepare_capture_inputs`：
   - `scenario_case`：`plan = scenario_run.parse_scenario(repo_root / scenario["input"]["file"])`；`joy, joy2 = scenario_run.expand_pads(plan)`；`P = scenario.get("oracle_alignment", {}).get("pre_roll_frames", 0)`；`N = plan["frames"]`；断言 scenario 的 `start_frame=1,end_frame=N`（缺省按 §4.6 由解析器口径填 1/N）；`base_raw = P`；`joy = {f + P: bits for f, bits in joy.items()}`（`joy2` 同理）；`fixtures = [{**fx, "frame": int(fx["frame"]) + P} for fx in plan.get("fixtures") or []]`，若 fixture frame < 0 或 > N 报错；`pre_roll=P`；`frames=N`。
   - `movie_slice`：`P = ...`，必须 0（非 0 抛 `ValueError`）；`input_file = repo_root / scenario["input"]["file"]`；若 `.fm2`，调用 `tools/movie_import.py convert`（子进程 `python3 tools/movie_import.py convert <in> -o <tmp.inputlog>`，或导入函数，二选一须在代码注释说明）得到临时 `.inputlog`；否则直接使用；`start = int(scenario["input"]["start_frame"])`、`end = int(scenario["input"]["end_frame"])`；`plan = movie_sched.build_plan(inputlog, end, scenario["id"])`；`joy, joy2 = scenario_run.expand_pads(plan)`；**按 `1 <= f <= end` 过滤 `joy`/`joy2`**（整表输入超出 end 的条目必须丢弃，不补零输入）；`base_raw = start - 1`；`frames = end - start + 1`；`fixtures=[]`。**不跳过前缀**（过滤后 `joy` 含源帧 1..end）。
   - 返回 `CaptureInputs`；`total_raw_frames = base_raw + frames`。
3. `build_capture_lua`：用 f-string 拼 Lua（全部用字面数字，便于测试）：
   - `local frames=<total_raw_frames>`
   - `press[#press+1]={f=<raw>,b={...}}`（按 `scenario_run.BUTTON_BITS` + `fceux_capture.BUTTON_ORDER/FCEUX_BUTTON_NAME`，逐帧 if 链，**不要**写表查询式；`joy2` 用 `input.set({2=...})` 或 `joypad.set(2, ...)` 同现有工具口径，2P 若空可省略）
   - `fx[#fx+1]={f=<raw>,a=0x<addr>,v=<int(value,16)>}`（`addr` 用 `int(addr,16)`；保持 DSL 十六进制值口径）
   - `local addrs={}` + `addrs[#addrs+1]=0x%04x`
   - 主循环的观测条件行固定为 `if f > <base_raw> and f <= <total_raw_frames> then`（单行；测试按该精确模板断言）
   - 写原始 JSONL：`io.open(<win_path>,"a")`（FCEUX Lua 支持 `io.open`，见 `fceux_capture.build_lua` 的 `ram_f=io.open(...)`；路径必须经 `fceux_capture._win_path(...)` 转成 FCEUX 可用的 Windows 路径）
   - 主循环 `for f=1,frames do`：fixture 写入 → `joypad.set(1, s or {})` → `emu.frameadvance()` → **仅当 `f > <base_raw> and f <= <total_raw_frames>`**：读 `addrs` 全部地址（一次读入 `t[i]` 再写字符串），写 `{"f": <f-base_raw>, "v": {"<addr hex4>": <dec>, ...}}`（Lua table 无序，生成器必须按**升序的 addrs 列表**迭代写 `v` 的键，保证输出确定性；键 4 位小写 hex；`memory.readbyte(a)` 对 `$0000-$07FF` 与 `$6000-$7FFF` 都有效）。
   - `out:close(); os.exit(0)`。
4. `read_raw_jsonl`：逐行 `json.loads`，字段 `f/v`；`v` 的 key 为 4 位十六进制地址字符串，value 为 int；`addr < 0x2000` 放 `RawFrame.ram[addr]`，否则放 `RawFrame.wram[addr]`；帧按 `f` 升序返回；结构错误抛 `ValueError`。
5. `capture_oracle`：加载清单取 scenario；校验 ROM `repo_root / "rom/Metroid (USA).nes"` SHA-256 == `e6e6b7014685adae447ebb3833242815747bc1e5df83ade79f693fb67cf565b6`（不等报错）；校验 FCEUX exe（`_find_fceux`）SHA-256 == `fceux_capture.FCEUX_SHA`；`inp = prepare_capture_inputs(...)`；`obs` 取 observation_map；`addresses = capture_addresses(obs)`；生成 Lua（`out_jsonl = out_dir/"raw/oracle.raw.jsonl"`，写入前删旧文件）；`run_fceux_lua` 用 `xvfb-run -a wine <exe> -nothrottle -pause 0 -readonly 1 -lua <win lua> <win rom>`（`env WINEDEBUG=-all`；找不到 `xvfb-run`/`wine`/exe 时抛错退出 2）；读 raw → 取全部 raw（本地帧 1..N）→ 计算 input sha256（用 `hashlib.sha256(file_bytes)`；若为 movie_slice 且曾由 fm2 转换，`input.file` 仍按 scenario 声明，需在代码注释记录转换链；本计划 T1 any% 输入为 `.inputlog` 直接文件）、`mapping_version`（`schema.mapping_version(obs)`）、`emitter = {"kind":"oracle","tool":"fceux-2.2.3","build":"capture-v1"}`、`pre_roll_frames`（scenario `oracle_alignment.pre_roll_frames`，缺省 0）、`input_sha256` → `oracle_adapter.build_stream(obs, scenario, raws, mapping_version=..., emitter=..., input_sha256=..., pre_roll_frames=...)` 写 `oracle.jsonl`（规范 JSONL：`schema.canonical_json(header) + "\n"` + 每帧一行）→ 返回路径。
6. `run.py capture-oracle`：解析场景、调用 `capture_oracle`；`--out DIR` 指定输出目录（默认 `analysis/contract/<id>`），在 `DIR/raw/oracle.raw.jsonl` 与 `DIR/oracle.jsonl` 写出；`--raw-only` 时只留 raw.jsonl；打印输出路径与帧数；异常统一 `print(..., stderr); return 2`。Task 8 的 `run` 可复用同一 `capture_oracle(..., out_dir=...)`。

- [x] **Step 4: 测试与真实采集冒烟**

Run: `python3 -m pytest tools/tests/test_contract_oracle_driver.py -v`
Run（真实 FCEUX，需手工验收）：`python3 tools/contract/run.py capture-oracle boot-title-start` → 首行为 header，`frames` 条 frame；`wc -l analysis/contract/boot-title-start/oracle.jsonl` = 1+1610。失败时先查 FCEUX 路径/ROM sha/`xvfb-run`。
Expected: pytest 全绿；真实采集输出文件存在且行数正确。

- [x] **Step 5: 提交（Task 6）**

```bash
git add tools/contract/oracle_driver.py tools/contract/run.py tools/tests/test_contract_oracle_driver.py
git commit -m "feat(contract): oracle 采集驱动——稀疏地址采集、预热/pre-roll 与本地帧重编号（WP0.3）"
```

---

### Task 7: 实现侧边界观测导出（WP0.4）

**Files (Task 7):**
- Modify: `crates/legacy-core/src/ram_map.rs`（补 `ENDING_TYPE`）
- Modify: `crates/legacy-core/src/frame/memory.rs`（只读语义访问器）
- Create: `crates/game-shell/game-shell-pc/src/contract.rs`
- Create: `crates/game-shell/game-shell-pc/src/sha256.rs`
- Modify: `crates/game-shell/game-shell-pc/src/lib.rs`（`pub mod contract; pub mod sha256;`）
- Modify: `crates/game-shell/game-shell-pc/src/main.rs`（`--contract-*` 参数）
- Modify: `crates/game-shell/game-shell-pc/src/script.rs`（`run_scripted` 可观测回调）
- Test: `crates/game-shell/game-shell-pc/src/contract.rs` `#[cfg(test)]` 测试
- Test: `crates/legacy-core/src/frame/memory.rs` 内 `#[cfg(test)]` 测试（访问器）

**Interfaces (Task 7):**
- Consumes: `legacy_core` 现有公开语义 API（`Manager::game_mode()`、`title_routine()`、`in_area_raw()`、`samus()`、`enemy(slot)`、`unique_item_count()`、`frame_count()`、`password_bytes()` 等既有接口）；`GameDriver::step`。
- 地址隔离边界：`game-shell-pc/src/contract.rs` 只调用 `Manager` 语义访问器与 `legacy-core` 具名常量/枚举（`SamusStatus`/`EnemyStatus`/`TITLE_ROUTINE` 等），不写裸 NES 地址、不读 `observation_map.json`；`ENDING_TYPE` 等 RAM 地址常量只存在于 `legacy-core` 内部（`ram_map.rs`/访问器实现）。
- Produces (Task 7):
  - `legacy_core::Manager` 新增只读语义访问器：`ending_kind() -> u8`、`at_ending() -> bool`、`room_number() -> u8`（委托既有 `ObjectGlobals::room_number()`）、`sfx_channel_used(channel: u8) -> u8`、`samus_projectile_status(slot: u8) -> Option<u8>`；`ram_map::ENDING_TYPE: u16`（仅 `legacy-core` 内部使用，供访问器读取）。
  - `game_shell_pc::sha256::sha256_hex(bytes: &[u8]) -> String`（标准 SHA-256；无新依赖）
  - `game_shell_pc::contract`：
    - `parse_json(text: &str) -> Result<JsonValue, String>`（最小 JSON 解析器；`JsonValue::{Null,Bool,Num,Str,Array,Object}`）
    - `load_scenario(scenarios_path: &Path, id: &str) -> Result<ScenarioSpec, String>`（字段 `id/file/kind/start_frame/end_frame/frames/pre_roll_frames/observe_fields/observe_events/build` / `alignment` 来自 `oracle_alignment`；找不到 id/缺必需字段或 JSON 损坏报错；Rust 侧不解析 DSL：`capture-impl`（Task 8）调用前把 scenario_case 按 `scenario_run.parse_scenario` 规范化并传入显式 `start_frame=1/end_frame=N` 的临时清单（`--contract-scenarios`），本模块读取该规范化清单，缺省/非法时报错）
    - `local_frame(spec: &ScenarioSpec, sched_frame: u32) -> Option<u32>`（movie_slice 前缀/越界跳过，scenario_case 越界跳过；供 `observe` 与测试共用）
    - `file_sha256(path: &Path) -> Result<String, String>`
    - `pub struct ContractObserver { scenario: ScenarioSpec, mapping_version: String, build: String, input_sha256: String, out: BufWriter<File>, prev: Option<Snapshot>, ... }`
    - `impl ContractObserver { pub fn create(scenario: ScenarioSpec, mapping_version: String, build: String, input_sha256: String, out_path: &Path) -> io::Result<Self>; pub fn observe(&mut self, mem: &mut Manager, sched_frame: u32) -> io::Result<()>; pub fn finish(self) -> io::Result<()> }`
    - `pub fn parse_contract_args(args: &mut impl Iterator<Item=String>) -> Result<Option<ContractArgs>, String>`（或在 `main.rs` 中解析后构造 `ContractObserver`；必需参数缺失/非 64 hex 返回 `Err` 由 main 打印并退出 2）
  - 启动参数（`main.rs` 手写解析）：
    - `--contract-observe <scenario-id>`（必需启用）
    - `--contract-out <path>`（必需）
    - `--contract-mapping-version <64 位 hex>`（必需；缺失/非法退 2）
    - `--contract-build <label>`（可选，缺省 `unknown`）
    - `--contract-scenarios <path>`（可选，缺省 `data/contract/scenarios.json`，相对当前工作目录）
  - `script.rs`：`pub fn run_scripted(...)` 保持原签名（现有调用者不变），新增 `pub fn run_scripted_observed(..., observer: &mut dyn FnMut(&mut CoreDriver, u32) -> io::Result<()>) -> io::Result<RunReport>`（由 `run_scripted` 以 no-op 回调委托；帧循环在 `driver.step(...)` 与现有 per-frame 逻辑之后调用 `observer(driver, frame)`；`run_scripted` 的行为与产物字节不变）。

- [x] **Step 1: 写失败测试**

`crates/legacy-core/src/frame/memory.rs` 内 `#[cfg(test)]`：
```rust
#[test]
fn contract_read_accessors_reflect_runtime_state() {
    let mut mem = Manager::default();
    // 通过既有的公开/typed setter 构造状态（不直接碰地址表以外的新 API）
    mem.set_game_mode(0);
    mem.samus().set_status_byte(7); // 现有 API：Samus::set_status_byte（samus/state.rs:481）
    assert_eq!(mem.ending_kind(), mem.read_ram(crate::ram_map::ENDING_TYPE));
    assert_eq!(mem.at_ending(), mem.read_ram(crate::ram_map::AT_ENDING) != 0);
    assert_eq!(mem.room_number(), mem.object_globals.room_number());
    assert_eq!(mem.samus_projectile_status(0), Some(0));
    assert_eq!(mem.sfx_channel_used(0), 0);
}
```
（`Samus::status_raw()` 读取、`set_status_byte(7)` 写入；关键是编译期验证新 getter 存在且读值一致。）

`crates/game-shell/game-shell-pc/src/contract.rs`：
```rust
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sha256_matches_standard_vectors() {
        assert_eq!(sha256_hex(b""), "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855");
        assert_eq!(sha256_hex(b"abc"), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
    }

    #[test]
    fn parse_json_reads_manifest_subset() {
        let v = parse_json(r#"{"scenarios":[{"id":"x","input":{"kind":"scenario_case","file":"a","start_frame":1,"end_frame":3}}]}"#).unwrap();
        assert_eq!(v.get("scenarios").unwrap().as_array().unwrap().len(), 1);
    }

    #[test]
    fn event_order_matches_contract() {
        assert_eq!(EVENT_ORDER, [
            "ending_reached", "game_mode_changed", "area_changed", "room_entered",
            "player_jumped", "player_shot", "player_died", "enemy_killed",
            "item_collected", "sfx_triggered", "password_submitted",
        ]);
    }

    #[test]
    fn header_and_frame_lines_are_canonical_and_local_frame() {
        let spec = ScenarioSpec { id: "m".into(), file: "a".into(), kind: "movie_slice".into(),
            start_frame: 2, end_frame: 3, frames: 2, pre_roll_frames: 0, build: "b".into(),
            observe_fields: vec!["flow.mode".into()], observe_events: vec![] };
        assert_eq!(local_frame(&spec, 1), None);
        assert_eq!(local_frame(&spec, 2), Some(1));
        assert_eq!(local_frame(&spec, 3), Some(2));
    }
}
```
（最终字段名可按实现调整，但测试必须断言：非首帧前导不产出、movie_slice 前缀跳过、header 字段齐全、SHA 向量、JSON 解析。）

- [x] **Step 2: 运行确认失败（Task 7）**

`cargo test -p legacy-core --lib contract_read_accessors_reflect_runtime_state`（预期编译失败/测试失败）
`cargo test -p game-shell-pc contract`（预期失败）

- [x] **Step 3: 实现（Task 7）**

`ram_map.rs`：
```rust
/// `EndingType`（`refs/m1disasm/SRC/constants_ram.asm:1223`，`$6872`）。
pub const ENDING_TYPE: u16 = 0x6872;
```
`frame/memory.rs` 的 `impl Manager` 增加（只读语义访问器，不改任何行为）：
```rust
pub fn ending_kind(&self) -> u8 { self.read_ram(crate::ram_map::ENDING_TYPE) }
pub fn at_ending(&self) -> bool { self.read_ram(crate::ram_map::AT_ENDING) != 0 }
pub fn room_number(&self) -> u8 { self.object_globals.room_number() }
pub fn sfx_channel_used(&self, channel: u8) -> u8 {
    let addr = match channel {
        0 => crate::sound::addrs::SQ1_USED_BY_SFX,
        1 => crate::sound::addrs::SQ2_USED_BY_SFX,
        2 => crate::sound::addrs::TRI_USED_BY_SFX,
        _ => panic!("sfx_channel_used: channel 0..=2"),
    };
    self.read_ram(addr)
}
pub fn samus_projectile_status(&self, slot: u8) -> Option<u8> {
    self.samus_projectiles.slots.get(slot).map(|s| s[0])
}
```
（检查 `AT_ENDING` 已存在 `ram_map.rs:144`；检查 `samus_projectiles` 字段可见性与 `slots` 字段；如 `Manager` 在别处 `impl`，新增方法放同一 `impl Manager` 块。）

`sha256.rs`：纯 Rust 标准 SHA-256（`const K: [u32; 64]`、`pub fn sha256_hex(bytes: &[u8]) -> String`，输入按字节流处理，不依赖外部 crate）。

`contract.rs`：
- JSON 解析器：跳过空白；对象/数组/字符串（支持 `\" \\ \/ \b \f \n \r \t \uXXXX`）/数字（i64；浮点不支持，遇 `.` 报错）/`true/false/null`。提供 `as_object/as_array/as_str/as_i64/as_bool/get`。
- `pub(crate) const EVENT_ORDER: [&str; 11] = ["ending_reached", "game_mode_changed", "area_changed", "room_entered", "player_jumped", "player_shot", "player_died", "enemy_killed", "item_collected", "sfx_triggered", "password_submitted"]`；每帧事件按它固定排序（同类型保持产生顺序），与 `oracle_adapter` 的固定顺序逐项相同。
- `ScenarioSpec` 从 `scenarios.json` 的 `scenarios` 数组里按 `id` 查找，读取 `input.kind/file/start_frame/end_frame`（`scenario_case` 以 `capture-impl` 规范化后的清单显式值为准：Task 1 校验接受缺省并按 `parse_scenario` 补 1..N，Task 8 在调用 Rust 前写出显式 1..N 的规范化清单；Rust 侧不解析 DSL，规范化清单缺失/非法时报错）、`observe_fields/observe_events`（`Vec<String>`）、`oracle_alignment.pre_roll_frames`（`u32`，缺省 0）。`mapping_version` 由 CLI 参数给出；`input_sha256` 由 `file_sha256` 计算（文件路径相对当前工作目录，即仓库根；找不到返回 err）。
- Header 写出：
```json
{"kind":"header","schema_version":"presentation-contract-v1","scenario":"<id>","profile":"fidelity",
 "emitter":{"kind":"impl","tool":"game-shell-pc","build":"<build>"},
 "input":{"source":"<scenario_case|movie_slice>","file":"<scenario input file>","sha256":"<64hex>","start_frame":<s>,"end_frame":<e>},
 "frames":<N>,"mapping_version":"<64hex>","alignment":{"pre_roll_frames":P}}
```
  `N = end - start + 1`；`input.source` 取清单 `input.kind`；`alignment` 恒写 `{"pre_roll_frames": P}`（缺省 P=0，与 oracle_adapter.build_stream 及 §4.2 一致）；`build` 缺省 `"unknown"`。JSON 用规范序列化：键按字典序、无多余空白（可直接拼字符串或写最小 serializer；字段值已确定顺序），每行 `\n`。
- `observe(mem: &mut Manager, sched_frame: u32)`：
  - `local_frame = if kind == "movie_slice" { if sched_frame < start || > end { skip } else { sched_frame - start + 1 } } else { sched_frame }`；`scenario_case` 只应收到 1..N（`sched` 为本地帧），若 `sched_frame` 超出 `frames` 则跳过/错误。
  - 计算当前快照（只对 `observe_fields` 需要的值及事件检测需要的量）：
    - `mode`: `mem.game_mode() == 0` → `"game"`；`mem.title_routine() == 0x1D` → `"ending"`；否则 `"title"`（与 oracle_adapter 的 `flow.mode` derived 完全一致）
    - `title_routine`, `ending_kind = mem.ending_kind()`, `at_ending = mem.at_ending()`,
      `health = mem.samus().health()`, `x = mem.samus().x()`, `y = mem.samus().y()`,
      `status_byte = mem.samus().status_raw()`（`samus/state.rs:470`），`area = mem.in_area_raw() & 0x0F`, `room = mem.room_number()`,
      `projectile_status[0..3]` 用 `mem.samus_projectile_status(slot)`（缺省 None→0），
      `enemy_status[0..6]` 用 `mem.enemy(slot as u8).status_raw()`、`enemy_type = mem.enemy(slot as u8).enemy_type()`（槽 0..5），
      `item_total = mem.unique_item_count() / 2`（`unique_item_count()` 是字节计数，每件 +2；`/2` 语义与映射一致），
      `sfx_used[0..3]` 用 `mem.sfx_channel_used(0..=2)`，`password_bytes = mem.password_bytes()`（18 B 数组）。
  - `state` 对象只包含 `observe_fields` 中列出的字段（按 id 取值；未知字段应已在清单校验阶段失败）；键按字典序写出；字段值类型：`flow.mode` 字符串、`flow.title_routine`/`flow.ending_kind`/`player.health`/`player.position_x`/`player.position_y`/`world.area`/`world.room`/`player.status`（如映射有）等整数、`flow.at_ending` bool。
  - `events`：只包含 `observe_events` 声明的事件，按字段/事件目录语义（与 `oracle_adapter` 检测器逐条一致，且**首帧无上一帧时 `*_changed`/进入类事件不触发**，只有 `ending_reached` 这种条件判定可在首帧触发；`prev` 仅由已输出帧更新，前缀/warm-up 帧不更新 `prev`）：
    - `game_mode_changed`：mode 字符串变化 → `{"mode": new_mode}`
    - `room_entered`：room 变化且 `mode == "game"` → `{"area": area, "room": room}`
    - `area_changed`：prev 非空且 area 变化（不要求 mode；与 oracle_adapter.detect_area_changed 完全一致）→ `{"area": area}`
    - `ending_reached`：`cond(cur) = title_routine == 0x1D && at_ending`；`cond(cur) && !cond(prev)`（prev 为 None 时视为 !cond(prev) 为真）→ `{"ending_kind": ending_kind}`
    - `player_jumped`：`status_byte` 由非 {2,6} 进入 {2,6} → `{"player_status": status_byte}`
    - `player_shot`：任意弹槽 status 由 0 → 非 0 → `{}`
    - `player_died`：`status_byte` 由非 {7,8} 进入 {7,8} → `{}`
    - `enemy_killed`：槽 0..5 的 `status_raw` 由 !=3 → ==3 → `{"enemy_type": enemy_type}`
    - `item_collected`：`item_total` 增大 → `{"total": item_total}`
    - `sfx_triggered`：通道 0..2 的 used 由 0 → 非 0 → `{"channel": channel+1}`
    - `password_submitted`：`title_routine` 由 0x19 → 0x18（且 GameMode != 0）→ `{"accepted": false}`；`title_routine` 由 0x19 离开且 `game_mode == 0` → `{"accepted": true}`（与 oracle_adapter 保持完全一致，必要时两边同时修）。
    - 每帧事件数组顺序：各规则独立求值、结果放进每类型列表，再严格按 `EVENT_ORDER` 顺序扁平化输出（`ending_reached → game_mode_changed → area_changed → room_entered → player_jumped → player_shot → player_died → enemy_killed → item_collected → sfx_triggered → password_submitted`；同类型多条按产生顺序），**不按** `observe_events` 声明序重排；上面逐条检测说明的排列不代表输出顺序；无事件输出空数组。
  - 每帧写 `{"kind":"frame","frame":<local>,"state":{...},"events":[...]}`；`local` 从 1 递增；文件 buf flush。
- `main.rs`：在 `--headless` 分支，若 `--contract-observe` 存在：
  - 验证 `--contract-out` 与 64 位十六进制 `--contract-mapping-version`（否则 eprintln + exit 2）；
  - `scenario = contract::load_scenario(scenarios_path_or_default, id)`；`input_sha = contract::file_sha256(&Path::new(&scenario.file))`；
  - 构造 `ContractObserver::create(...)`（若 `--script`/`--tas-sched` 都不给则报错：契约观测模式需要输入调度）；
  - 调用 `script::run_scripted_observed(...)`，在每一帧 `driver.step` 后调用 `observer.observe(&mut driver.engine.mem, frame)`；
  - 结束时 `observer.finish()`；缺省（无 `--contract-observe`）走原 `run_scripted`，行为/输出完全不变；`--script` 与 `--tas-sched` 二选一规则保持不变。
- `script.rs`：抽出 `run_scripted_observed`；注意帧循环顺序——`driver.step(pad.bits, 0)` → `driver.drain_apu()` → 现有 lag/rom 输出 → 写 state/截图 → **末尾调用 `observer(driver, frame)`**（观察帧末状态，与「完成一次完整 tick 后的帧末状态」一致）。`--contract-observe` 下不要求截图采集；`--shot-frames` 仍可并行工作。

- [x] **Step 4: 测试**

Run: `cargo test -p legacy-core --lib contract_read_accessors_reflect_runtime_state`
Run: `cargo test -p game-shell-pc`
Run: `cargo test --workspace`（基线 1553；若新增测试数，按既有做法 `python3 gates/cli.py baseline update --metric rust_test_count --value <新值> --reason "..."` 并在同 commit 留痕；不修改门禁阈值）
Run: `python3 gates/cli.py trace`（改 legacy-core 后必须无回退；记录输出）
Run: `python3 gates/cli.py check`

- [x] **Step 5: 提交（Task 7）**

```bash
git add crates/legacy-core/src/ram_map.rs crates/legacy-core/src/frame/memory.rs \
        crates/game-shell/game-shell-pc/src/contract.rs crates/game-shell/game-shell-pc/src/sha256.rs \
        crates/game-shell/game-shell-pc/src/lib.rs crates/game-shell/game-shell-pc/src/main.rs \
        crates/game-shell/game-shell-pc/src/script.rs data/status/baselines/
git commit -m "feat(shell): 实现侧边界观测导出（WP0.4）——显式契约参数与语义流写入"
```
（commit message 写 Evidence 引用 `docs/spec/presentation-contract.md` §4/§6.2 与旧访问器行号；Confidence 85。）

---

### Task 8: 输入转换、`capture-impl` 与 `run.py run`（WP0.4 工具侧）

**Files (Task 8):**
- Create: `tools/contract/inputs.py`
- Modify: `tools/contract/run.py`（`capture-impl`、`run`）
- Test: `tools/tests/test_contract_inputs.py`
- Test: `tools/tests/test_contract_run.py`

**Interfaces (Task 8):**
- Consumes: `schema`、`oracle_driver`（`capture_oracle`）、`tools/scenario_run.py`（`parse_scenario`、`expand_pads`）、`tools/l4_diff_run.py`（`schedule_text`）、`tools/movie_ref/movie_sched.py`（`build_plan`）、`tools/movie_import.py`（`convert`）、`oracle_adapter`。
- Produces (Task 8):
  - `inputs.write_case_sched(scenario: dict, *, repo_root: Path, data_dir: Path, out_dir: Path) -> tuple[Path, list[str], int]`：返回 `(sched_path, pokes, frames)`；`sched_path` 是仅含 `name/frames/joy/joy2` 的 `.sched`（**不写 fixture/capture 行**，因 `parse_tas_sched` 不认）；`pokes` 为 `["<frame>:0x<addr_hex>=<int(value,16)>", ...]`（fixtures 转为 `--poke`，帧号保持 DSL 本地帧号，至少 1）；`frames = plan["frames"]`。
  - `inputs.write_movie_sched(scenario: dict, *, repo_root: Path, data_dir: Path, out_dir: Path) -> tuple[Path, str, int, list[dict]]`：返回 `(sched_path, original_sha256, total_frames, conversions)`；若输入为 `.fm2`，先经 `tools/movie_import.py convert <fm2> -o <tmp.inputlog>`（子进程，检查退出码）再生成；`joy`/`joy2` 过滤为 `1 <= f <= end_frame`（整表输入不截断的条目必须丢弃、不补零）；`.sched` 覆盖源帧 **1..end_frame**（含 1..start_frame-1 前缀），`frames` 字段=总数 `end_frame`；`conversions` 记录工具/命令/输入输出 sha256；`original_sha256` = scenario 输入文件原始 sha256。
  - `inputs.normalize_scenario_for_impl(scenario: dict, *, repo_root: Path, scenarios_path: Path, out_dir: Path) -> Path`：从 `scenarios_path` 读取场景清单（`--scenarios` 指定的清单，默认 `<data-dir>/scenarios.json`），替换同 id 场景为传入的 `scenario`（不存在则追加），目标 `scenario_case` 缺省 `start_frame/end_frame` 按 `parse_scenario` 补 1/`frames`；写最小规范化清单 `{"scenarios":[...]}`（仅含 Rust 侧需要的 `scenarios` 数组）到 `out_dir/scenarios.normalized.json`；返回路径供 `--contract-scenarios`。
  - `run.py capture-impl <scenario-id> [--out PATH] [--data-dir DIR] [--scenarios PATH] [--bin PATH] [--build LABEL]`（`--scenarios` 默认 `<data-dir>/scenarios.json`，场景列表与规范化输入均以该清单为准）：生成输入（scenario_case 用 case sched + pokes；movie_slice 用 movie sched），调用 `game-shell-pc --headless --tas-sched <sched> --poke ... --contract-observe <id> --contract-out <out> --contract-mapping-version <hash> --contract-build <label> [--contract-scenarios <path>]`（`--out` 默认 `analysis/contract/<id>/impl.jsonl`；二进制默认 `target/release/game-shell-pc`，可用 `--bin` 覆盖）；退出码 0 成功，2 失败。
  - `run.py run <scenario-id|all> [--runs N] [--data-dir DIR] [--scenarios PATH] [--out-root DIR] [--skip-oracle] [--skip-impl]`（`--scenarios` 默认 `<data-dir>/scenarios.json`，传给 `run_scenario`）：对每个场景（默认 any-id；`all` 遍历清单）：
    1. `runs = N`（默认 3）同时用于 oracle 与 impl；每次写入 `analysis/contract/<id>/runs/<side>-<k>.jsonl`（或 `raw`），计算 `schema.stream_sha256(header, frames)`；如果 N 次 sha 不完全一致 → 写 error 报告并返回退出码 2。
    2. 最后一次的流用 `compare.compare_streams` 比较，写 `analysis/contract/<id>/report.json`（报告 `runs` 含每侧每次的 `sha256`/`build`/`tool`）。
    3. 汇总打印每个场景 `result` + 首分歧摘要；全部场景按最坏退出码返回（error 2 > diverge/not_covered 1 > match 0）。
    4. `--skip-oracle` 重用已有 `oracle.jsonl`（调试用）；`--skip-impl` 同理；默认不跳过。**缺省不写仓库跟踪文件**（产物均在 `analysis/`）。
  - 可替换采集接口（供测试 monkeypatch）：`capture_oracle_for(scenario: dict, obs: dict, out_dir: Path) -> Path`（默认实现调用 `oracle_driver.capture_oracle`）、`capture_impl_for(scenario: dict, obs: dict, out_dir: Path, *, bin_path: Path, build: str, data_dir: Path, scenarios_path: Path) -> Path`（`scenarios_path` 是**已归一化**的清单路径；本函数不再归一化，只把该路径传 `--contract-scenarios` 调用 `game-shell-pc`）；`run_scenario(scenario: dict, obs: dict, tol: dict, *, runs: int, out_root: Path, skip_oracle: bool = False, skip_impl: bool = False, bin_path: Path | None = None, build: str = "unknown", data_dir: Path | None = None, scenarios_path: Path | None = None) -> tuple[int, dict]`（`data_dir` 缺省 `ROOT/"data"/"contract"`，`scenarios_path` 缺省 `data_dir/"scenarios.json"`；`run_out_dir = out_root / scenario["id"]`，先 `run_out_dir.mkdir(parents=True, exist_ok=True)`；`run_scenario` 在调用可替换的 `capture_impl_for` **之前**调用 `inputs.normalize_scenario_for_impl(scenario, repo_root=ROOT, scenarios_path=scenarios_path, out_dir=run_out_dir)`，把返回的规范化路径作为 `scenarios_path` 传给 `capture_impl_for`）返回 `(exit_code, report)`，由 `run.py run` 调用。

- [x] **Step 1: 写失败测试**（`tools/tests/test_contract_inputs.py`）

```python
from __future__ import annotations
import hashlib, json, sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "tools"))
from contract import inputs  # noqa: E402
from contract import schema  # noqa: E402


def _scenario(sc_id):
    _, sc, _ = schema.load_manifests(ROOT / "data" / "contract")
    return next(s for s in sc["scenarios"] if s["id"] == sc_id)


def test_case_sched_has_no_fixture_lines_and_pokes_are_hex(tmp_path):
    sc = _scenario("elev-norf-room-load")
    sched, pokes, frames = inputs.write_case_sched(sc, repo_root=ROOT,
                                                   data_dir=ROOT / "data" / "contract",
                                                   out_dir=tmp_path)
    text = sched.read_text(encoding="utf-8")
    assert text.startswith("name ") and "\nfixture " not in text and "capture " not in text
    assert f"frames {frames}" in text
    assert len(pokes) >= 1 and pokes[0].split(":")[0].isdigit()
    assert pokes[0].split("=")[0].endswith(":0x0320") and pokes[0].split("=")[1].isdigit()


def test_movie_sched_covers_prefix_to_end_frame(tmp_path):
    sc = {"id": "m", "input": {"kind": "movie_slice",
                               "file": "movies/eien86-6725M.inputlog",
                               "start_frame": 2, "end_frame": 20}}
    sched, sha, total, conv = inputs.write_movie_sched(
        sc, repo_root=ROOT, data_dir=ROOT / "data" / "contract", out_dir=tmp_path)
    text = sched.read_text(encoding="utf-8")
    assert total == 20 and "frames 20" in text
    joy_frames = [int(line.split()[1]) for line in text.splitlines() if line.startswith("joy ")]
    assert joy_frames and max(joy_frames) <= 20  # 不输出 end 之后的按键
    assert sha == hashlib.sha256((ROOT / "movies/eien86-6725M.inputlog").read_bytes()).hexdigest()
    assert conv == []  # inputlog 直接使用，无转换


def test_normalize_scenario_fills_omitted_case_frames(tmp_path):
    obs, sc, tol = schema.load_manifests(ROOT / "data" / "contract")
    target = next(s for s in sc["scenarios"] if s["id"] == "boot-title-start")
    target = {**target, "input": {k: v for k, v in target["input"].items()
                                  if k not in ("start_frame", "end_frame")}}
    path = inputs.normalize_scenario_for_impl(
        target, repo_root=ROOT, scenarios_path=ROOT / "data" / "contract" / "scenarios.json",
        out_dir=tmp_path)
    data = json.loads(path.read_text(encoding="utf-8"))
    got = next(s for s in data["scenarios"] if s["id"] == "boot-title-start")
    assert got["input"]["start_frame"] == 1 and got["input"]["end_frame"] == 1610
```
`tools/tests/test_contract_run.py`：
```python
from __future__ import annotations
import hashlib, json, sys
from pathlib import Path
ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "tools"))
from contract import schema  # noqa: E402


def _input_sha(scenario):
    data = (ROOT / scenario["input"]["file"]).read_bytes()
    return hashlib.sha256(data).hexdigest()


def _write_case_stream(path, scenario, mv, *, kind="impl"):
    import scenario_run
    n = scenario_run.parse_scenario(ROOT / scenario["input"]["file"])["frames"]
    h = {"kind": "header", "schema_version": "presentation-contract-v1",
         "scenario": scenario["id"], "profile": "fidelity",
         "emitter": {"kind": kind, "tool": "game-shell-pc" if kind == "impl" else "fceux-2.2.3",
                     "build": "test"},
         "input": {"source": "scenario_case", "file": scenario["input"]["file"],
                   "sha256": _input_sha(scenario), "start_frame": 1, "end_frame": n},
         "frames": n, "mapping_version": mv, "alignment": {"pre_roll_frames": 0}}
    frames = [{"kind": "frame", "frame": i, "state": {"flow.mode": "game"}, "events": []}
              for i in range(1, n + 1)]
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text("\n".join(schema.canonical_json(x) for x in [h, *frames]) + "\n",
                    encoding="utf-8")


def _write_stream(path, scenario, mv, *, mode="title", kind="impl"):
    path.parent.mkdir(parents=True, exist_ok=True)
    h = {"kind": "header", "schema_version": "presentation-contract-v1",
         "scenario": scenario["id"], "profile": "fidelity",
         "emitter": {"kind": kind,
                     "tool": "game-shell-pc" if kind == "impl" else "fceux-2.2.3",
                     "build": "test"},
         "input": {"source": scenario["input"]["kind"], "file": scenario["input"]["file"],
                   "sha256": _input_sha(scenario),
                   "start_frame": scenario["input"]["start_frame"],
                   "end_frame": scenario["input"]["end_frame"]},
         "frames": 2, "mapping_version": mv,
         "alignment": {"pre_roll_frames": 0}}
    frames = [{"kind": "frame", "frame": i, "state": {"flow.mode": mode}, "events": []}
              for i in (1, 2)]
    path.write_text("\n".join(schema.canonical_json(x) for x in [h, *frames]) + "\n",
                    encoding="utf-8")


def test_run_reports_determinism_failure_when_impl_stream_changes(monkeypatch, tmp_path):
    from contract import run as R, schema
    obs, _, tol = schema.load_manifests(ROOT / "data" / "contract")
    mv = obs["mapping_version"]
    sc = {"id": "t-run", "tier": "T2", "profile": "fidelity",
          "input": {"kind": "movie_slice", "file": "movies/eien86-6725M.inputlog", "start_frame": 1, "end_frame": 2},
          "observe_fields": ["flow.mode"], "observe_events": [],
          "checkpoints": [2], "tolerance_ids": []}

    def fake_oracle(scenario, obs_, out_dir):
        p = Path(out_dir) / "oracle.jsonl"
        _write_stream(p, scenario, mv, kind="oracle")
        return p

    calls = {"impl": 0}

    def fake_impl(scenario, obs_, out_dir, **kw):
        calls["impl"] += 1
        p = Path(out_dir) / "impl.jsonl"
        _write_stream(p, scenario, mv, mode=("game" if calls["impl"] == 2 else "title"))
        return p

    monkeypatch.setattr(R, "capture_oracle_for", fake_oracle)
    monkeypatch.setattr(R, "capture_impl_for", fake_impl)
    rc, rep = R.run_scenario(sc, obs, tol, runs=3, out_root=tmp_path)
    assert rc == 2 and rep["result"] == "error" and len(rep["runs"]["impl"]) == 3


def test_run_accepts_three_equal_runs(monkeypatch, tmp_path):
    from contract import run as R, schema
    obs, _, tol = schema.load_manifests(ROOT / "data" / "contract")
    mv = obs["mapping_version"]
    sc = {"id": "t-run", "tier": "T2", "profile": "fidelity",
          "input": {"kind": "movie_slice", "file": "movies/eien86-6725M.inputlog", "start_frame": 1, "end_frame": 2},
          "observe_fields": ["flow.mode"], "observe_events": [],
          "checkpoints": [2], "tolerance_ids": []}

    def fake_oracle(scenario, obs_, out_dir):
        p = Path(out_dir) / "oracle.jsonl"; _write_stream(p, scenario, mv, kind="oracle"); return p

    def fake_impl(scenario, obs_, out_dir, **kw):
        p = Path(out_dir) / "impl.jsonl"; _write_stream(p, scenario, mv); return p

    monkeypatch.setattr(R, "capture_oracle_for", fake_oracle)
    monkeypatch.setattr(R, "capture_impl_for", fake_impl)
    rc, rep = R.run_scenario(sc, obs, tol, runs=3, out_root=tmp_path)
    assert rc == 0 and rep["result"] == "match" and len(rep["runs"]["oracle"]) == 3


def test_run_scenario_passes_normalized_case_manifest(monkeypatch, tmp_path):
    from contract import run as R, schema
    obs, _, tol = schema.load_manifests(ROOT / "data" / "contract")
    sc = {"id": "t-case", "title": "t", "purpose": "t", "tier": "T2",
          "profile": "fidelity",
          "input": {"kind": "scenario_case", "file": "cases/case-fcprobe.txt"},
          "observe_fields": ["flow.mode"], "observe_events": [],
          "checkpoints": [460], "tolerance_ids": [], "media": {}, "notes": "t"}
    manifest = tmp_path / "scenarios.json"
    manifest.write_text(json.dumps({"scenarios": [sc]}), encoding="utf-8")
    seen = {}

    def fake_impl(scenario, obs_, out_dir, **kw):
        p = Path(kw["scenarios_path"])
        seen["manifest"] = p
        data = json.loads(p.read_text(encoding="utf-8"))
        got = next(s for s in data["scenarios"] if s["id"] == scenario["id"])
        assert got["input"]["start_frame"] == 1 and got["input"]["end_frame"] == 460
        out = Path(out_dir) / "impl.jsonl"
        _write_case_stream(out, got, obs_["mapping_version"], kind="impl")
        return out

    def fake_oracle(scenario, obs_, out_dir):
        out = Path(out_dir) / "oracle.jsonl"
        _write_case_stream(out, scenario, obs_["mapping_version"], kind="oracle")
        return out

    monkeypatch.setattr(R, "capture_oracle_for", fake_oracle)
    monkeypatch.setattr(R, "capture_impl_for", fake_impl)
    rc, rep = R.run_scenario(sc, obs, tol, runs=1, out_root=tmp_path,
                             scenarios_path=manifest)
    assert "manifest" in seen and rc == 0 and rep["result"] == "match"
```
（断言：3 次两侧 sha 一致 → 按 compare 返回 0/1；impl 某次流变化 → rc 2 且报告含 error；报告 runs 含每侧 3 条 sha；`run_scenario` 经 `capture_impl_for` 使用规范化清单。）

- [x] **Step 2: 运行确认失败（Task 8）**

`python3 -m pytest tools/tests/test_contract_inputs.py tools/tests/test_contract_run.py -v`

- [x] **Step 3: 实现（Task 8）**

- `inputs.write_case_sched`：`plan = scenario_run.parse_scenario(...)`；`joy, joy2 = scenario_run.expand_pads(plan)`；`l4_diff_run.schedule_text(name, frames, joy, caps=[], snapshot=None, fixtures=None, joy2=joy2)`（不传 fixtures/caps）；fixtures 的 `frame/addr/value`：`value` 是 DSL 十六进制（`int(str(value),16)`），`addr` 转 `0x` 形式（`int(addr,16)` 再格式化为 `0x%04x` 或 `0x%02x`）；`poke = f"{frame}:0x{addr:04x}={value_int}"`（`game-shell-pc/src/script.rs:41 parse_poke` 已支持 0x/十进制地址与值、帧≥1、addr≤0xFFFF、value≤0xFF，无需改解析器）。
- `inputs.write_movie_sched`：`.fm2` 用子进程调用 `tools/movie_import.py convert <in> -o <tmp.inputlog>`（检查返回码；实际参数见 `tools/movie_import.py` 的 `-o/--out`），得到 `.inputlog`；然后 `plan = movie_sched.build_plan(inputlog, int(end_frame), scenario["id"])`；`joy, joy2 = scenario_run.expand_pads(plan)`；`joy = {f: b for f, b in joy.items() if 1 <= f <= int(end_frame)}`、`joy2` 同；写 `schedule_text(name, end_frame, joy, [], snapshot=None, fixtures=None, joy2=joy2)`；记录转换链。
- `inputs.normalize_scenario_for_impl`：`json.loads(scenarios_path.read_text())` 取场景清单，替换/追加传入的 `scenario`（缺 `start_frame`/`end_frame` 的 `scenario_case` 用 `parse_scenario(repo_root/file)["frames"]` 填 1/N），`out_dir.mkdir(parents=True, exist_ok=True)`，写 `schema.canonical_json({"scenarios": ...})`（最小 schema，仅 `scenarios` 数组）到 `out_dir/scenarios.normalized.json`，返回路径。
- `run.py capture-impl`：`--scenarios` 清单（默认 `<data-dir>/scenarios.json`）按 id 查 scenario；调用 `inputs.normalize_scenario_for_impl(scenario, repo_root=ROOT, scenarios_path=scenarios_path, out_dir=out_dir)` 生成规范化清单 `norm_path` 并把它作为 `scenarios_path` 传给 `capture_impl_for`；`mapping_version = schema.mapping_version(obs)`；`out_dir = analysis/contract/<id>`（`--out` 可覆盖）；按 input.kind 生成 sched/pokes；拼命令行 `[bin, "--headless", "--tas-sched", str(sched), *sum([["--poke", p] for p in pokes], []), "--contract-observe", id, "--contract-out", str(out), "--contract-mapping-version", mv, "--contract-build", build, "--contract-scenarios", norm_path]`；subprocess run（cwd=repo root）；返回 0/2（stderr 原样转出）。
- `run.py run` 从 `--scenarios` 清单（默认 `<data-dir>/scenarios.json`）读取场景列表（`all` 遍历它；单 id 按 id 查），并把 `data_dir`/`scenarios_path` 传给 `run_scenario`。
- `run_scenario`：解析 `data_dir = data_dir or ROOT/"data"/"contract"`、`scenarios_path = scenarios_path or data_dir/"scenarios.json"`；`run_out_dir = out_root / scenario["id"]` 并 `mkdir(parents=True, exist_ok=True)`；生成 `norm = inputs.normalize_scenario_for_impl(scenario, repo_root=ROOT, scenarios_path=scenarios_path, out_dir=run_out_dir)`；每次调用 `capture_impl_for(..., out_dir=run_out_dir, data_dir=data_dir, scenarios_path=norm)`（不再归一化）。
- `capture_impl_for`：直接把传入的 `scenarios_path`（已归一化清单）以 `--contract-scenarios` 传给 shell；生成 sched/pokes 用 `inputs.write_case_sched`/`inputs.write_movie_sched`。
- `run.py run`：实现按上述接口（`--scenarios` 默认 `<data-dir>/scenarios.json`，原样传 `run_scenario`）；确定性：采集函数每次写到临时路径后读流算 sha；若某次采集失败→error 2。报告复用 `report.build_report`，新增 `runs` 记录。
- 任何情况下不得把产物写到 `data/` 或 `docs/`（除 Task 10/11 的报告/发现文档）。

- [x] **Step 4: 测试**

`python3 -m pytest tools/tests/test_contract_inputs.py tools/tests/test_contract_run.py -v`
实际端到端（需先完成任务 6 的 oracle 采集与任务 7 的 Rust 观测导出，并完成 Task 8 本步的 `cargo build --release -p game-shell-pc`）：
```
cargo build --release -p game-shell-pc
python3 tools/contract/run.py capture-impl boot-title-start
python3 tools/contract/run.py capture-oracle boot-title-start
python3 tools/contract/run.py compare --scenario boot-title-start --oracle analysis/contract/boot-title-start/oracle.jsonl --impl analysis/contract/boot-title-start/impl.jsonl
python3 tools/contract/run.py run boot-title-start --runs 3
```
记录实际退出码/首分歧（阶段 0 基线允许 diverge/not_covered，不得为通过修改比较器）。

- [x] **Step 5: 提交（Task 8）**

```bash
git add tools/contract/inputs.py tools/contract/run.py tools/tests/test_contract_inputs.py tools/tests/test_contract_run.py
git commit -m "feat(contract): 输入转换与实现侧采集编排（WP0.4）"
```
- [x] **Step 6: 独立对抗复核（WP0.4 收口）**

派独立 verifier（不得为实施者；独立分支/worktree，只读复核为主）对 Task 7–8 的边界观测导出、输入转换与 run 编排 以证伪立场复核：逐条核对规格对应章节、复算测试/命令读数、检查关键断言有效性（必要时做变异测试）、确认未改门禁/未放宽阈值/产物不入库。记录 verdict（pass/fail + 阻断清单 + 非阻断建议）到基线报告或交接记录；**fail 必须先修复、追加 commit 再复核，直到 pass 才进入下一任务**。


---

### Task 9: 相位实测与 T1 any% oracle 输入路径（WP0.3）

**Files (Task 9):**
- Modify: `data/contract/scenarios.json`（登记 `oracle_alignment` 或 `notes` 缺口；T1 any% 映射）
- Create: `docs/findings/presentation-contract-phase.md`（实测记录：4 案 × pre_roll 结果、证据、结论）
- Test: `tools/tests/test_contract_manifests.py`（追加相位登记一致性测试）

**Interfaces (Task 9):**
- Consumes: `oracle_driver.capture_oracle`、`oracle_adapter`、`schema.validate_manifests`。
- Produces: 相位实测结论 + `scenarios.json` 的 `oracle_alignment`/`notes`；`docs/findings/presentation-contract-phase.md`。

- [x] **Step 1: 写失败测试**（`tools/tests/test_contract_manifests.py` 追加）

```python
def test_phase_evidence_and_movie_slice_alignment_rules():
    obs, sc, tol = schema.load_manifests(ROOT / "data" / "contract")
    for s in sc["scenarios"]:
        align = s.get("oracle_alignment")
        if align and align.get("pre_roll_frames", 0) > 0:
            assert s["input"]["kind"] == "scenario_case"
            assert align.get("evidence")
        if s["input"]["kind"] == "movie_slice":
            assert not align or align.get("pre_roll_frames", 0) == 0
```

- [x] **Step 2: 实测 4 案相位**

对场景 `password-justin`、`input-conflict`、`elev-norf-room-load`、`elev-norfair-transition`：
- 临时把场景的 `oracle_alignment.pre_roll_frames` 设 0、1、2、…（以 `DEFAULT_START=28` 历史经验与 `docs/findings/fceux-capture-input-fix.md` 为起点；每次只改一个场景，跑完恢复），用 `run.py capture-oracle <id> --out /tmp/phase/<id>/p<N>` 采集，检查已知锚帧（例如 `password-justin` 的密码提交/进游戏帧、两电梯案已知 `press start 310/350`）在 oracle 流中的本地帧位置是否与 impl 语义对齐。
- 能用非负 `pre_roll_frames` 复现可解释相位差 ⇒ 在 `scenarios.json` 中给该场景写 `oracle_alignment: {"pre_roll_frames": P, "evidence": "docs/findings/presentation-contract-phase.md#..."}`；不能 ⇒ 不加 `oracle_alignment`，`notes` 写明缺口（不进入 T2 基线），记录全部试过的 P 与失败原因。
- 把命令、P、观测到的帧差异、结论写入 `docs/findings/presentation-contract-phase.md`（A/B 级证据，引用 FCEUX trace 帧/字段值）。**不得**引入未登记相位字段或沿用旧 `--shift`。

- [x] **Step 3: T1 any% oracle 输入路径实测**

- Run: `python3 tools/contract/run.py capture-oracle t1-any-6725m`（28,690 帧；首次可能耗时较长，确保超时余量≥900s）。
- 期望产出 `analysis/contract/t1-any-6725m/oracle.jsonl`，header `frames=28690`、`input.file=movies/eien86-6725M.inputlog`、sha 为文件实际 hash；若 oracle 流在结尾报告未达 `ending_reached`，记录实测结果与缺口（不伪造通过）；若运行时 FCEUX Lua 逐帧注入在该长度下不可行（超时/OOM），在 `presentation-contract-phase.md` 记录并登记缺口（验收项 9 允许「登记缺口」路径），不得静默裁剪帧。
- 更新 `docs/findings/presentation-contract-phase.md` 与 `scenarios.json`（如发现锚帧错误，修 `t1-any-6725m` 的 `start/end` 或映射并提交说明）。

- [x] **Step 4: 测试与提交**

Run（清单测试，Task 9）: `python3 -m pytest tools/tests/test_contract_manifests.py -v`
Run: `python3 tools/contract/run.py check`
```bash
git add data/contract/scenarios.json docs/findings/presentation-contract-phase.md tools/tests/test_contract_manifests.py
git commit -m "docs(contract): 相位实测结论与 T1 any% oracle 输入路径（WP0.3）"
```
- [x] **Step 5: 独立对抗复核（WP0.3 收口）**

派独立 verifier（不得为实施者；独立分支/worktree，只读复核为主）对 Task 3/6/9 的 oracle 适配器、采集驱动、相位实测与 T1 any% 输入路径 以证伪立场复核：逐条核对规格对应章节、复算测试/命令读数、检查关键断言有效性（必要时做变异测试）、确认未改门禁/未放宽阈值/产物不入库。记录 verdict（pass/fail + 阻断清单 + 非阻断建议）到基线报告或交接记录；**fail 必须先修复、追加 commit 再复核，直到 pass 才进入下一任务**。

（触及 `data/contract/`：commit message 写 Evidence 引用 `docs/findings/presentation-contract-phase.md` 与 FCEUX 帧证据；Confidence 80。）

---

### Task 10: 场景补齐与基线报告（WP0.5）

**Files (Task 10):**
- Modify: `data/contract/scenarios.json`（补缺口场景或 notes 登记；T1 any% 解释口径）
- Create: `docs/findings/presentation-contract-baseline.md`
- Optional: `tools/scenarios/*.txt`（仅当可构造真实场景并通过 `scenario_run` 解析/实际运行；否则只登记缺口）
- Test: `tools/tests/test_contract_manifests.py`（清单仍通过）

**Interfaces (Task 10):**
- Consumes: `run.py run` 的真实读数与报告。
- Produces: 基线报告（§7.2/§8.2 要求）、缺口清单（道具/拾取、死亡/重生、Boss/结局、elevator 相位、100% fm2 自检、T1 any% 路径）。

- [x] **Step 1: 为缺口类别补场景或用真/假清单测试登记缺口**

对基线类别表中没有独立场景的类别（道具/拾取、死亡/重生、Boss/结局），先搜索现有 TAS/场景能否切出片段：
- 优先从 `movies/eien86-6725M.inputlog` 或 `lordtom-metroid-100p.fm2` 中找已发生该类事件的源帧（用 FCEUX oracle raw 的 `item_collected`/`player_died`/`ending_reached` 检测结果）；若找到，生成 `movie_slice` 场景条目（`start_frame/end_frame` 覆盖该事件）并加入清单。
- 若无法可靠切出，不伪造：在 `scenarios.json` 中不新增该类场景，改为在报告缺口清单记录并写明原因/后续切片计划。
- 新场景必须能通过 `schema.validate_scenarios`；movie_slice 的 `start_frame/end_frame` 必须落在影片帧数内。

- [x] **Step 2: 真实采集 3 次并写基线报告**

- 环境前提：`rom/Metroid (USA).nes` 存在且 sha256 匹配、FCEUX 2.2.3 可执行（sha 见 Task 6）、`wine` 与 `xvfb-run` 可用、`target/release/game-shell-pc` 已构建（`cargo build --release -p game-shell-pc`）；前置缺一不可跑真实采集，失败按 error 登记。
- Run：`python3 tools/contract/run.py run boot-title-start --runs 3`（它同时调用 oracle 与 impl 各 3 次并在 report 记录每次 sha；无需再单独 `capture-oracle`/`capture-impl` 3 次）。再对尽可能多的已就绪场景执行：`password-justin`、`leftwalk`、`jumpledge`、`shootprobe`、`door-transition`、`killenemy`（以及 `input-conflict`/两电梯案若相位实测通过；否则按 `not_covered` 登记）。
- Run：`python3 tools/contract/run.py selftest` 与 `python3 tools/contract/run.py check`，记录输出。
- 写 `docs/findings/presentation-contract-baseline.md`：日期、HEAD、命令、工具版本（FCEUX sha/wine）、逐场景表（tier、观测字段/事件、oracle/impl 帧数、runs sha、result、首分歧分类/帧/期望/实际、缺口）、T1 any% 实测结论、elevator 相位结论引用 `presentation-contract-phase.md`、未覆盖类别缺口、复现命令。报告数字必须来自实际输出（不写「通过」覆盖缺口）。

- [x] **Step 3: 测试与提交**

`python3 -m pytest tools/tests/test_contract_manifests.py -v`
```bash
git add data/contract/scenarios.json docs/findings/presentation-contract-baseline.md tools/tests/test_contract_manifests.py
git commit -m "docs(contract): 阶段 0 基线报告与缺口清单（WP0.5）"
```
- [x] **Step 4: 独立对抗复核（WP0.5 收口）**

派独立 verifier（不得为实施者；独立分支/worktree，只读复核为主）对 Task 10 的基线报告与缺口清单 以证伪立场复核：逐条核对规格对应章节、复算测试/命令读数、检查关键断言有效性（必要时做变异测试）、确认未改门禁/未放宽阈值/产物不入库。记录 verdict（pass/fail + 阻断清单 + 非阻断建议）到基线报告或交接记录；**fail 必须先修复、追加 commit 再复核，直到 pass 才进入下一任务**。

（触达 `data/contract/`：commit message 写 Evidence 引用基线报告与命令；Confidence 85。）

---

### Task 11: 旧架构退役账本（WP0.6）

**Files (Task 11):**
- Create: `docs/design/legacy-retirement-ledger.md`
- Test: 无代码测试；文档自检（章节/引用存在）可用 `python3 gates/cli.py check` 的 docs-links 校验。

**Interfaces (Task 11):**
- Consumes: `docs/design/modern-rewrite-charter.md` §4、`docs/design/modern-rewrite-development-plan.md` §5 S1–S6、`docs/spec/presentation-contract.md` §8、`git log`（旧核心冻结 `f922c960`）。
- Produces: 退役账本。

- [x] **Step 1: 写账本**

章节：
1. 目的与使用方式（不是进行中任务表；按切片登记退役单元）。
2. 旧核心冻结基线：提交 `f922c960` 之后不再向旧 `legacy-core` 增加新的 NES 字节面批次（entity-owned/ram-layer 既有计划已冻结为历史）；旧核心只做保真修复。
3. 切片映射 S1–S6 ↔ 宪章五切片（引 dev plan §5）。
4. 退役单元表：按切片 `S1`（玩家/武器）、`S2`（世界/转场/电梯/门）、`S3`（敌人/投射物/生成）、`S4`（道具/进度/能量）、`S5`（标题/密码/结局/死亡重生）、`S6`（声音/音频事件）登记：旧模块/文件/符号、新内核对应位置（待阶段 1–2 填）、删除前置条件、依赖/共享单元（`memmap`、`storage`、`ram_map`、`raw` 路由、NMI 帧组织、调度层）如何整体退役（阶段 4 一次删除，不逐片拆）。
5. 测试去向：当前 workspace 1553 测试分类——语义测试（迁到新契约为契约测试或语义单测）、内存布局耦合测试（随旧核删除，列为删除单元）、其他工具/门禁测试（保留）；列出已知例子（`memmap`/`entity` 往返测、`frame/memory` 地址路由测等）。
6. 共享依赖与兼容层：`game-render-nes`、`game-data` 的公共 API 兼容层约定；shell 对旧核心的 bridge 观察只到阶段 4。
7. 与新内核/门禁切换的关系与验收（对应宪章 §4 阶段 4；不提前删除仍被阶段 2 依赖的模块）。
8. 未决/风险。

- [x] **Step 2: 校验与提交**

`python3 gates/cli.py check`（docs-links 等通过；不新增门禁）
```bash
git add docs/design/legacy-retirement-ledger.md
git commit -m "docs(design): 旧架构退役账本（WP0.6）"
```
- [x] **Step 3: 独立对抗复核（WP0.6 收口）**

派独立 verifier（不得为实施者；独立分支/worktree，只读复核为主）对 Task 11 的旧架构退役账本 以证伪立场复核：逐条核对规格对应章节、复算测试/命令读数、检查关键断言有效性（必要时做变异测试）、确认未改门禁/未放宽阈值/产物不入库。记录 verdict（pass/fail + 阻断清单 + 非阻断建议）到基线报告或交接记录；**fail 必须先修复、追加 commit 再复核，直到 pass 才进入下一任务**。


---

### Task 12: 阶段 0 出口验收与独立对抗复核（WP0.7）

**Files (Task 12):**
- Modify: `docs/findings/presentation-contract-baseline.md`（写出口验收读数；如无新发现可不改）
- 无代码改动（除缺陷修复 commit）

**Interfaces (Task 12):**
- Consumes: 规格 §8.2 九条验收判据 + `run.py check/selftest/run` + `gates/cli.py check`。
- Produces: 逐条验收记录 + 独立 verifier verdict=pass。

- [x] **Step 1: 逐条核对九条验收（记录命令与结果）**

对 `docs/spec/presentation-contract.md` §8.2 的 1–9 条逐项执行并把命令+输出写入 `docs/findings/presentation-contract-baseline.md` 的验收段（编号严格对应规格）：
1) `python3 tools/contract/run.py check` 退出 0（映射表引用 verified+证据锚、规则/检测器已注册、场景引用合法、tolerances 参数合法）。
2) `python3 tools/contract/run.py selftest` 退出 0（schema、比较器、`lag_window` 七向量、`not_covered`、`error`、退出码 0/1/2 均有合成用例）。
3) oracle 适配器至少一个基线场景：连续 3 次采集/生成流 sha256 一致且重新采集（不依赖缓存）一致、`analysis/contract/<id>/raw/` 保留原始采集；至少一个映射字段地址不在该 case 的 `watch` 列表内也被产出；elevator 相位对齐若成立须 3 次可复现，未对齐按 §5.2 登记缺口并于基线报告列明。
4) 实现侧至少一个基线场景连续 3 次流 sha 一致；参数缺省时旧行为回归通过（`cargo test --workspace` + `gates/cli.py check` 读数）。
5) `compare` 产出报告并正确给出首分歧分类与未覆盖清单；`run.py run <scenario|all>` 端到端可复现。
6) `docs/findings/presentation-contract-baseline.md` 已写入逐场景状态、首分歧分类、缺口清单、T1 自动判据读数（`ending_reached`/关卡·道具·击杀·换房逐类计数/`end_frame` 字段状态）、运行命令、构建/oracle 信息；如实反映现状（阶段 0 不要求全绿），不把缺口写成通过。
7) `docs/design/legacy-retirement-ledger.md` 已建账并复核（切片映射、退役单元、1553 测试分类、冻结与共享依赖兼容）。
8) 以上各工作包均有独立对抗复核 pass，提交前 `python3 gates/cli.py check` 无新增失败或静默跳过（WP0.1–0.6 的复核记录在各任务末尾提交/报告；本 Task 由独立 verifier 以证伪立场逐条复核全部 9 条，见 Step 3）。
9) T1 any% 的 oracle 输入路径已实测走通并产出完整规范观测流（或按 §5.2 由 Task 9 报告并经开单人裁定降级/登记缺口）。
- 用 `git diff --stat` 确认阶段 0 改动范围（只新增/修改计划内文件，不碰 `gates/`、不改门禁阈值）。

- [x] **Step 2: 全量门禁**

Run: `python3 gates/cli.py check`（必须 PASS=25 FAIL=0 SKIP=3 TOLERATED=1，无新增失败；如 rust 测试数变化已更新 baseline 并留痕）
Run: `python3 -m pytest tools/tests/test_contract_*.py -v`
Run: `cargo test --workspace`（记录总数）
Run: `python3 gates/cli.py all`（AGENTS §5 里程碑收尾全量；记录读数，SKIP/TOLERATED 显式列出）

- [x] **Step 3: 派独立 verifier（证伪立场）**

派独立 subagent（不得为实施者；只读或独立 worktree），任务：以证伪立场逐条验证规格 §8.2 九条判据与真实工具输出、检查测试有效性（对关键断言做变异：改比较器分类、容差窗口、header 校验、地址映射、事件检测、T1 判定、`--runs` 确定性；确认必有测试变红）、检查地址隔离（新增生产代码 `tools/contract/*.py` 除测试、`crates/` 生产文件中，除 `observation_map.json`/`oracle_adapter.py` 及 legacy-core 既有 `ram_map`/Task 7 允许新增的访问器内部常量外无裸 NES 地址；`oracle_driver.py` 只从 `oracle_adapter` 取地址集合；测试夹具字面地址不在检查范围；实现侧不读映射）、确认产物不入库/门禁未改。输出 verdict（pass/fail + 阻断清单 + 非阻断建议）。
- 如 fail：逐条修复、重跑测试/门禁、追加 commit（不改已通过的测试来掩盖），再送复核直到 pass；每次复核结果记录到基线报告。

- [x] **Step 4: 汇报**

向用户汇报：阶段 0 完成情况（九条验收逐条）、基线报告与退役账本路径、真实读数组、缺口清单（不隐藏）、后续阶段 1 的入口条件（规格 §8 出口：测试台与清单就绪、旧架构退役账本具备），并请求用户确认是否进入 WP1 计划/执行。

