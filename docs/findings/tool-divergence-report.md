# divergence-report：首分歧 + 逐字节差异 + 字段语义（#303）

## 用途

把「首分歧 + 该帧全部差异字节 + 每字节的 typed 名/模块/owner + 前 10 帧趋势」
固化成一个命令，替代手工 grep `rust.state.jsonl` / `rams.bin` 再对照台账。

## 输入

| 参数 | 格式 |
|---|---|
| `--dump` | FCEUX `rams*.bin`：每帧 2048 字节（CPU RAM `$0000-$07FF`），第 1 帧在 offset 0，第 f 帧在 `(f-1)*2048` |
| `--rust` | `rust.state.jsonl`：`{"f":N,"w":{"zp":256B hex,"iram":1792B hex,...}}`；`$0000-$00FF` 取 zp，`$0100-$07FF` 取 iram |
| `--table` | 字段表；缺省读 `data/status/divergence_fields.json`（#306）。不存在时打 warn、全部字段 `_todo_`，**不猜名** |
| `--start` | 默认 **28**：f1–f27 是上电初始化差异（首帧 RAM 清空/BIOS 时长），不是玩法分歧 |
| `--frames` / `--window` / `--require-all` / `--dump-sha` / `--rust-sha` / `--json` | 见 `--help` |

## 真实跑过的命令与读数

输入是仓库里的 FCEUX 基线 dump 与 #298 的 Rust state（`/tmp/v298`，由
`tools/tas_replay_diff.py replay --inputlog movies/lordtom-metroid-100p.inputlog --frames 1200` 生成）：

```
python3 tools/divergence_report.py \
  --dump analysis/traces/fceux-poc/rams2400.bin \
  --rust /tmp/v298/rust.state.jsonl
```
```
窗口 $0400-$04FF  比较 2371 帧  缺 2 帧
首分歧：f467  5 字节
  addr  emu  rust  typed                      module             owner
 $0405   00    40  _todo_                     _todo_             _todo_
 $0425   00    40  _todo_                     _todo_             _todo_
 $0445   00    42  _todo_                     _todo_             _todo_
 $0455   00    1A  _todo_                     _todo_             _todo_
 $0459   01    00  _todo_                     _todo_             _todo_
[warn] 有字段未映射（_todo_）：等 #306 的 data/status/divergence_fields.json 落库后用 --table 指过去
前 10 帧趋势（帧:差异字节数）：2391:53  2392:53 … 2400:52
```
与 #298 手工口径逐字一致：f467、5 字节 `$0405/$0425/$0445/$0455/$0459`。

## 字段表格式（#306）

支持三种形态（键可写 `0405`/`$0405`，大小写不敏感）：

```json
{"fields": {"0405": {"typed": "enemy_slot0.data05", "module": "enemy",
                     "owner": "洞渊", "ref": "docs/findings/tas-round23.md §2"}}}
```
或顶层 `{"0405": {...}}`，或列表 `[{"addr":"0405","typed":"…", …}]`。
缺 `typed/module/owner` 的条目按 `_todo_` 显示；`ref` 缺省空串。表非法（非 JSON、
条目缺 `addr`、addr 非十六进制）→ 退出码 4。

## 退出码与静默失败

| 码 | 含义 |
|---|---|
| 0 | 成功；有差异、无差异都是 0（差异在输出里） |
| 2 | 输入/规格错误：缺 dump/rust、dump 长度非 2048 倍数、帧越界、sha 不符、rust 坏行、`--require-all` 而缺帧 |
| 3 | Rust 侧无可比帧 |
| 4 | 字段表非法 |
| 5 | argparse 参数错误 |

缺帧策略：默认跳过并在 `frames_missing` 列出（TAS 有 span 帧本来就没有 rust 行），
`--require-all` 时任何一个缺帧即退出 2。**「读不到」不会当「无差异」**：无可比帧 → 3。

## 测试

`python3 -m pytest tools/tests/test_divergence_report.py -q` → 5 passed：
①已知锚 f467 五字节逐字一致；②字段表映射 + 未映射 `_todo_`；③全等输入 0 差异；
④错误路径（坏长度/缺文件/帧越界/坏 sha/缺帧+require-all/无交集）；⑤JSON 键集合与顺序稳定。

## 边界

- 只比 CPU RAM；PPU/APU/时序不在本工具范围（L4/音频另有工具）。
- 默认窗口 `$0400-$04FF`（敌人槽/工程帧页）；全 RAM 用 `--window 0000-07FF`。
- 字段语义以 #306 表为准；在表落库前，本工具只能给 `_todo_`，不会从历史文档里猜名字。
