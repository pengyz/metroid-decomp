# frame-inspect：单帧变化地址显微镜（#304）

## 用途

回答「这一拍到底谁动了什么」：给定帧号 N，列出 **Rust / FCEUX 各自相对 N−1 的变化地址**
（按模块分组）、每个地址的 prev/now，以及 **emu vs rust 同帧分歧** 的字节表。
默认只看 `$0400-$04FF`（敌人槽/工程帧页，与 #295/#298 的锚同页），`--window 0000-07FF` 看全 RAM。

## 输入

| 参数 | 说明 |
|---|---|
| `--dump` | FCEUX `rams*.bin`：2048B/帧，第 f 帧在 `(f-1)*2048` |
| `--rust` | `rust.state.jsonl`：`zp` `$00-$FF`、`iram` `$0100-$07FF`（iram 偏移 `addr-0x100`） |
| `--frame N` | 必填，`2..总帧数`（要对比 N−1）；越界返回 2 |
| `--window` | 默认 `0400-04FF`；`0000-07FF` 为全 RAM |
| `--table` | #306 的 `data/status/divergence_fields.json`；缺省读该路径，缺失时 `module=unmapped` |
| `--json` | 键序固定；`changes` 元素键固定为 `addr/prev/now/typed/module/page` |

## 真实跑过的命令与读数

```
python3 tools/frame_inspect.py \
  --dump analysis/traces/fceux-poc/rams2400.bin \
  --rust /tmp/v298/rust.state.jsonl --frame 467
```
```
帧 467（对比 466）
== Rust：5 个地址变化（相对第 N-1 帧）
  unmapped:$0400: 5 个  $0405 $0425 $0445 $0455 $0459
== FCEUX：0 个地址变化（相对第 N-1 帧）
== 同帧分歧（emu vs rust）：5 字节
  $0405 emu=00 rust=40 …  $0425 00/40  $0445 00/42  $0455 00/1A  $0459 01/00
```
与 #295/#298 的 f467 五字节手工表逐地址、逐值一致。

## 分组与字段名

- 表命中：按表里的 `module` 分组，显示 `typed`。
- 表未命中：进 `unmapped:$0400` 这类**按页**的关键字组——不是猜名，只是保留地址结构，`typed` 仍为 `_todo_`。
- 字段表格式以 #306 的最终契约为准；本工具复用 `divergence_report.py` 的 `load_table`，格式说明见 `docs/findings/tool-divergence-report.md`（其中「三种形态兼容」是兼容层，最终 schema 由 #306 定）。

## OAM / PPU

两侧输入都只有 CPU RAM（FCEUX dump 2KB、Rust zp+iram），**没有 OAM/PPU 数据**，所以 JSON 里
`oam`、`ppu` 为 `null` 并在 `notes` 说明；不伪造「本帧 OAM 无变化」。

## 性能与错误

- 2400 帧 dump + 1200 帧 state 单帧查询实测 **0.12 s**（一次性载入，无 O(n²)）。
- 退出码：0 成功；2 缺文件/帧越界/dump 长度非 2048 倍数/rust 坏行；4 字段表非法。
- 缺帧：本工具要求 N 与 N−1 两侧都有 rust 行；缺失时该侧 `available=false`、变化列表为空且不打「无变化」的假结论。

## 测试

`python3 -m pytest tools/tests/test_frame_inspect.py -q` → **5 passed**：
①已知帧 f467 五字节（逐地址逐值）；②零变化帧（两侧 0）；③越界帧/缺文件/坏长度返回 2；
④FCEUX dump + Rust state 两种格式（含大写 hex）解析；⑤JSON 键集合与顺序稳定。

## 边界

- 只比 CPU RAM；PPU/APU/时序/OAM 不在本工具范围（L4/音频另有工具）。
- 与 `divergence-report` 的分工：前者给「首分歧 + 语义表」，本工具给「任意单帧的前后变化 + 同帧分歧」。
