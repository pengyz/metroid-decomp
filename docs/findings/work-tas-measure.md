# TAS 路径 work 实测（#279）：schedule 直吃 + f1900 真值

> 日期：2026-12-01 ｜ HEAD `17eec5b6` ｜ 证据：`/tmp/w279/*`（可再生，命令在 §2）
> 结论级别：A（本机同一构建、同一调度表、逐拍读取）。

## §1 要回答的问题

#277 的 Phase A 用的是 headless 起始脚本推出来的 `work`（B 级上界），不是 TAS 路径真值。
本卡把 `rust_screenshot --schedule` 的调度表（`.sched`）直接喂给 `game-shell-pc`，在同一路径上
用既有 `--trace lag` 导出逐拍 `base/columns/slots/enemy_total/total/body_model`，测 f1900 真值。

## §2 导出器

- `crates/game-shell/game-shell-pc/src/script.rs::parse_tas_sched`：解析 `name/frames/joy <帧> <hex>`
  （1-based，与 `rust_screenshot --schedule` 同格式），`joy2` 显式忽略（不在 TAS 主路径）；
  未知指令/非法帧号 fail-loud。
- `src/main.rs`：新增 `--headless --tas-sched FILE`；不给 `--frames` 时用调度表头 `frames`；
  与 `--script` 互斥。
- 复用既有 `--trace lag --trace-out`，字段语义未改。

复现命令：

```bash
python3 tools/tas_replay_diff.py replay \
  --inputlog movies/lordtom-metroid-100p.inputlog --frames 1920 \
  --out /tmp/w279 --allow-rust-missing        # 产出 scenario-rust.sched
./target/debug/game-shell-pc --headless --tas-sched /tmp/w279/scenario-rust.sched \
  --frames 1920 --lag-oracle tools/lag_oracle/lag-frames-full-gameplay.json \
  --trace lag --trace-out /tmp/w279/lag.jsonl
```

零副作用对照：把同一 `.sched` 展开成逐帧 `--script` 文本后，两条路的状态 CSV
sha256 相同（`b20c60bd…1ad07a`，`cmp` 相等）；不带新参数时行为不变（未改既有分支）。

## §3 f1900 真值与差值

`/tmp/w279/lag.jsonl` f1900（`applied=true`）：

| 项 | 值 |
|---|---|
| base | 18,000 |
| columns | 0 |
| slots | 4×Crawler（type 5），`enemy_total`=1,200 |
| total | **19,200** |
| body_model（中位公式，仅对照） | 21,292 |
| frame_cycles | 29,780 |

lag 表 f1900 需求 = **29,781**。差值：

```
29,781 − 19,200 = 10,581（35.5%）
```

拆项解释：`total` 是 V1 模型（`base + columns + enemy_total`），
不含 NMI 固定段（#183：≈5,100）与 #190 分段实测的身体额外段。
若改用中位 `body_model`：18,000 + 21,292 = 39,292，反向超 32%——
两种口径都离 29,781 上万周期，不是「补一拍」量级。

## §4 顺带读数（同文件）

- f1888–f1900 恒定 total=19,200；f1901–f1906 处于载房窗 `applied=false`（total=0）；
  f1907 起出现 `columns=8,200`、6 槽、total=28,000（`bogged=true`）。
- 这些读数只描述本调度表，不外推。

## §5 结论（裁决 #275/#277 的「精确到拍」）

**当前计费模型不可行**：TAS 路径 f1900 真值是 19,200，与表需求 29,781 差 10,581，
而且差在 NMI+身体实测常数缺失，不是「一次 update_world 的误差」。
在把 #190 的分段实测常数接进 `total`（需另卡、要 `docs/spec` 与判据变更）之前，
「e+d 各一次」无法被这个模型判定。

下一步二选一（留给 PMO）：

1. 开卡把 `body_pred` 接进判定 `total`（并重定 `FRAME_CYCLES` 判据），再用 TAS 路径复测 f1900；
2. 保持 V1 判定，放弃按拍差判定，改以「首分歧帧是否后移」为唯一判据。

## §6 边界

- 只改 `crates/game-shell/game-shell-pc/src/` 与本文；不改 lag 表/判据/门禁字段语义。
- `--trace lag` 字段与既有消费方未变；`joy2` 仍由原 P2 注入路径消费。
