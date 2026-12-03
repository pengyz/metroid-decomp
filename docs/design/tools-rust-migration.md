# 观察面工具转 Rust：基座与迁移评估

> 范围：#331。只建基座（`crates/game-tools`：共享 IO + 三子命令骨架）并评估迁移顺序，
> **不做全量重写**。现有 `tools/*.py` 行为不变。

## 1. 边界

- **FCEUX 的 Lua 驱动必须留在 Lua**（`tools/audit299.lua`、`accuracycoin/*.lua`、`movie_ref/*.lua`）：
  它跑在 FCEUX 内、与 6502 同拍采集；Rust 只做分析与比对（读 dump / state.jsonl / 事件 CSV）。
- Rust 工具不启动模拟器、不解析电影文件；需要模拟器输出的部分继续由现有 Python 编排。
- 迁移不同时改口径：新工具用旧产物做 golden（逐字节/逐字段等值），退化即视为迁移失败。

## 2. 现有工具逐项处置

| 工具 | 处置 | 理由 |
|---|---|---|
| `tools/divergence_report.py` | 渐进迁移 | 只读 bin，输入 dump/rust 两文件；判定逻辑稳定，最适合做 Rust 首个生产迁移与 golden 基准。 |
| `tools/frame_inspect.py` | 渐进迁移 | 纯分析、字段映射来自 `divergence_fields.json`；与 Rust 侧字段类型天然契合。 |
| `tools/replay_locate.py` | 渐进迁移 | 线性扫描 + 确定性断言，无模拟器依赖；可先迁算法核、保留 CLI 兼容层。 |
| `tools/fceux_compare.py` | 渐进迁移 | 已有四组口径（raw/anchor/phase/lag），Rust 读两侧 jsonl 即可；适合在 `game-tools` 里做参照实现。 |
| `tools/fceux_oracle.py` | 保留 Python | 负责启动 Wine/FCEUX、Lua 注入、dump 产物；进程编排与兼容层属于 Python 的稳定区。 |
| `tools/scenario_run.py` | 保留 Python | Mesen 运行器（已退役为交叉校验），强依赖模拟器目录与 Lua；不值得搬。 |
| `tools/tas_replay_diff.py` | 保留 Python（编排） | 串模拟器双腿、并行、状态落盘、门禁接线；属「编排层」，迁移收益低、回归面大。 |
| `tools/lag_oracle_table.py` | 保留 Python | 生成器与 FCEUX trace 绑定，产出 Rust 表；放在 Rust 会形成自举循环。 |
| `tools/audio_assert.py` / `audio_gate.sh` | 保留 Python/bash | WAV 读与阈值断言简单，且与设备/构建流程耦合。 |
| `crates/game-oracle` 已有二进制 | 不动 | 属运行时对拍宿主，不是观察面工具。 |

## 3. 迁移触发条件（满足其一再迁）

1. **性能**：单次运行 CPU 时间 > 30 s 的分析（如整片 12 万帧逐帧比对）需要压到交互级。
2. **分发**：工具要随游戏一起发布/给无 Python 环境的人用（Rust 单二进制）。
3. **类型安全**：解析面已多次因 hex 长度/索引单位出错（`iram` 索引、帧头偏移）；
   由 Rust 类型承载可把这些错误挡在编译期/单测期。

## 4. 本次基座内容

- `crates/game-tools/src/lib.rs`：`read_frame_dump`（2KB/帧）、`read_state_jsonl`（`w.iram`=1792B `$0100-$07FF`）、
  `read_emu_frames`（`w.ens`=256B `$0400-$04FF`）、`read_event_csv`（表头 `frame,kind,pc,addr,value`）、
  `load_field_names`（`data/status/divergence_fields.json`）；全部 fail-loud。
- 子命令骨架：`slot-timeline`（bit6 首翻）、`event-join`（逐帧 join）、`frozen-replay`（调度表校验，执行器后续接入）。
- 验证：`cargo test -p game-tools` 7 passed；四个 `--help` rc=0；缺参 rc=2；真实产物 smoke 见 thread。
