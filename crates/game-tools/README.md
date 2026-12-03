# game-tools

观察面工具的 Rust 基座：共享 IO（2KB/帧 dump、`state.jsonl`、FCEUX `frames.jsonl` 页、事件 CSV、字段表）
+ 三个子命令。**不启动模拟器**；FCEUX 的 Lua 驱动仍留在 `tools/*.lua`。

## 构建

```bash
cargo build -p game-tools          # 同时产出 4 个 bin：game-tools + 三个子命令
```

`game-tools` 是统一入口：`cargo run -p game-tools -- <子命令> ...` 与三个独立 bin
`slot-timeline` / `event-join` / `frozen-replay` 共用同一份库内实现（进程内分派，不依赖兄弟二进制）。

## 最小用例（仓库内真实产物）

```bash
# 1) 槽级时间线：f440–470 的逐槽字段（dump=整帧 rams*.bin，state=Rust iram）
cargo run -p game-tools -- slot-timeline \
  --dump analysis/verify/318/native2400/rams2400.bin \
  --rust analysis/verify/323/fceux2400/rust.state.jsonl \
  --slots 0-5 --range 440-470

# 2) 事件 join：同一地址 400–500 帧的逐帧对照（有差异时 rc=1）
cargo run -p game-tools -- event-join \
  --fceux-events analysis/verify/333/events.csv \
  --rust-trace  analysis/verify/320/rust-rom-trace.jsonl \
  --from 468 --to 468

# 3) 冻结回放：校验 .sched DSL（name/frames 头 + joy/joy2 行；--frames 必须与头 frames 一致）
cargo run -p game-tools -- frozen-replay \
  --sched analysis/verify/331/fceux2400/scenario-rust.sched --frames 2400
```

## 退出码

| 码 | 含义 |
|---|---|
| 0 | 正常（`event-join` 无差异、`slot-timeline` 找到或未找到都会正常返回） |
| 1 | `event-join` 存在不匹配（缺侧或同帧值不同） |
| 2 | 参数错误或输入不合法（缺参、未知参数、文件读失败、hex 长度/表头不符） |


## 说明

- `event-join` 输入契约：
  - `--fceux-events <csv>`：表头 `frame,kind,pc,addr,value`（`kind: exec|write|read`；FCEUX Lua 的 `memory.registerexecute` 与逐帧写日志可直接落这个格式）；
  - `--rust-trace <jsonl>`：事件行 `{f,kind,pc,addr,value}`，或计数器行 `{f,f345,...}` / `{f,slots:[{data05}]}`（自动派生 `exec@0xF345` 与 `write@0x0405+16*i`）；
  - join 键 `(frame, addr, slot)`，slot 由 `0x0400..=0x045F` 算出；输出两侧 `count/first/last/last_value` 与逐帧差异行，`--csv` 导出。
- `frozen-replay` 解析的是 `tools/scenario_run.py` 的 `.sched` DSL：`name`/`frames` 头、`joy`/`joy2` 行
  （帧号各自严格递增、按键两位十六进制）；`--frames` 与头不一致时 rc=2。执行器仍留后续卡。
- `ratchet:rust_test_count` 会因本 crate 的单测上调；基线按规则单独提交。
