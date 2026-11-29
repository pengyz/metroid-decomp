# 全片 120540 帧 lag 表采集与生成（#206）

> 目标：把 #201/#204 的「5215 帧窗口表」扩到整片 TAS；**只采集与生成，不接线**，
> 默认路径仍关闭（`crates/` 零改动）。
> 规则沿用 #203：按 `hf`（harness inputPolled 帧号）分组，组内
> `pc==$C0D3` 次数 == 0 且 `pc==$C0C9` 次数 > 0 ⇒ lag；`tick = hf + 1`。

## 1. 采集

命令（先落 `/tmp/lag206-full.txt`）：

```text
name lag206-full
frames 120540
inputlog movies/lordtom-metroid-100p.inputlog
cputrace C0D3
cputrace C0C9
ctwindow 0 120540
```

```bash
python3 tools/scenario_run.py run /tmp/lag206-full.txt --timeout 5400
```

| 项 | 值 |
|---|---|
| exit | 0（`DONE: {"frames": 120540, "trace_lines": 120540}`） |
| wall | **2019.8 s**（约 16.75 ms/帧） |
| cputrace 行数 | **240,438**（`wc -l analysis/traces/lag206-full.cputrace.log`，约 2 行/帧） |
| trace sha256 | `2021404837c3bf52036836040ef0a9d5446b8043b910981be4aad9f4d31a4b3d` |
| frames.jsonl | 120,540 行（run.json `trace_lines`） |
| 场景/lua sha | 见 `analysis/traces/lag206-full.run.json`（`scenario_sha256`、`generated_lua_sha256`） |

**采集面修正（本次需要、已入库）**：提交版 `tools/scenario_capture.lua` 的 cputrace 行只写
`f=<Mesen frameCount>`，没有 `hf`；`f` 在 lag 帧上会与 harness 帧漂移（这正是 #203 要 `hf` 的原因）。
本次给 `ctHit` 增写 `hf=%d`（取值=现有 `frame` 计数器，即 inputPolled 帧；`f` 保留不动），
3000 帧探针验证：`hf` 组 2978、lag tick 16（boot 3 / gameplay 13），与 D 集 ≤3000 的 16 帧一致。

## 2. 生成

```bash
python3 tools/lag_oracle_table.py \
  --from-cputrace analysis/traces/lag206-full.cputrace.log \
  --frames 120540 \
  --movie movies/lordtom-metroid-100p.inputlog \
  --out-json tools/lag_oracle/lag-frames-full.json \
  --out-rs /tmp/lag206-full.rs \
  --only all
```

读数：`hf 组: 120329；lag tick: 110（覆盖 1..115153）；boot=3 gameplay=107`；写表 110 帧。
（`hf` 组比 120540 少 211 组 = 这些帧没有 `C0D3/C0C9` 执行回调，与 rust 腿缺 208 帧同量级，不参与判定。）

- 前 20：`3, 7, 14, 28, 484, 675, 949, 1138, 1311, 1575, 1861, 1905, 1929, 2139, 2167, 2349, 4521, 4834, 4841, 5056`
- 末 10：`108423, 108428, 108591, 113299, 113307, 113757, 113953, 114985, 114990, 115153`
- sidecar `data_sha256 = f57f94cf7b6b1215…`（完整值见 json），`trace_sha256` 与采集表一致。

## 3. 与窗口表交叉校验

同一份全片 trace 上取 `tick ≤ 5200` 的 lag 帧（独立复算，不用窗口 trace）：

```text
window = [3, 7, 14, 28, 484, 675, 949, 1138, 1311, 1575, 1861, 1905, 1929, 2139, 2167, 2349, 4521, 4834, 4841, 5056, 5065]
window == D  → True（21 帧逐帧一致）
D ⊂ 全片表   → True
```

即：全片表 110 帧 ⊇ 窗口 21 帧，重叠段逐帧相同；表是窗口表的严格扩展。

## 4. 边界与默认路径

- 只改 `tools/`（`scenario_capture.lua` 的 `hf` 字段、生成器无需改判定）与新增
  `tools/lag_oracle/lag-frames-full.json`；`crates/` 零改动，默认路径仍 `lag_oracle=None`。
- 接线（壳层 `--lag-oracle` 指向全片表、TAS 腿传参）留给后续卡：#204 的开关已经能接纳任意 sidecar，
  只是本卡不切换默认。
- 未做：第二次采集的逐字节确定性复核（41 分钟/次）；已在窗口 trace 上验证过生成器确定性，
  全片 trace 的复采留给需要时再做。
