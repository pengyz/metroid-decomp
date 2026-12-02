# replay-locate：首分歧二分定位 + 确定性断言（#305）

## 用途

在给定帧窗口里回答两件事，并把它固化成一条命令：

- `last_equal` / `first_diverge`：`last_equal` 是**首个分叉之前**最后一个逐字节全等帧，
  `first_diverge` 是窗口内**最早**出现分歧的帧（线性扫描真值，不是二分近似）；
- 确定性断言：同输入两跑必须同结果；不一致直接退出码 5 并给差异摘要（不静默取一次）。

## 输入 / 输出

| 参数 | 说明 |
|---|---|
| `--dump` | FCEUX `rams*.bin`（2048B/帧，第 f 帧在 `(f-1)*2048`） |
| `--rust` | `rust.state.jsonl`（zp `$00-$FF`、iram `$0100-$07FF`） |
| `--lo/--hi` | 帧窗口默认 `2..dump 总帧`；`--hi` 可省 |
| `--window` | 比较页，默认 `0400-04FF` |
| `--twice` | 同输入读两次并比对（含文件 sha） |
| `--dump-b/--rust-b` | 第二份输入；与第一跑比对，用于「伪造抖动」场景 |
| `--bench` | 额外跑朴素实现（每帧重载文件）并打印 wall 对比 |
| `--json` | 键序固定；含 `last_equal/first_diverge/monotonic/prefix_violations/first_diverge_bytes/deterministic` |

缺 rust 行的帧记为 `skipped`（TAS 的 span 帧本来没有行），不参与「分歧」也不参与「全等」的结论。
**非单调**（首个分叉之后仍有全等帧，真实数据 f467 之后 f472/f480 就全等）时：`monotonic=false`、
`status="non_monotonic"`、`holes_after_first` 列出这些帧；`first_diverge` 仍是线性扫描得到的**真实最早分叉**
（不是二分数、不会晚于窗口起点）。`method` 恒为 `linear_scan`——窗口一般 <3000 帧，0.4s 级，不值得为二分牺牲正确性。

## 真实锚（仓库内命令）

```
python3 tools/replay_locate.py --dump analysis/traces/fceux-poc/rams2400.bin \
  --rust /tmp/v298/rust.state.jsonl --lo 28 --hi 1200 --twice
→ last_equal=466  first_diverge=467  monotonic=True
  f467 分歧 5 字节：$0405 00/40、$0425 00/40、$0445 00/42、$0455 00/1A、$0459 01/00
  确定性：两跑一致
```
与 #295/#298/#304 的 f467 五字节手工表一致。

## 加速（不是只给结论）

同一份 2400 帧 dump：

```
python3 tools/replay_locate.py --dump … --rust … --lo 28 --hi 2400 --bench
→ 加速：索引版 0.4058s（全窗口 28..2400，可比 2368 帧） vs 朴素 0.6769s（仅 13 帧，每帧重读整份 dump + rust 状态）
```
索引版一次性载入 dump 与 rust 行，之后每帧只做内存比较（~0.00017s/帧）；朴素每帧重读
5MB dump + 50MB jsonl（~0.052s/帧，约为索引版的 **300×**）。朴素全窗口按此推算约 2 分钟。

## 真实数据上的非单调（复核发现，已修）

`--lo 28 --hi 1200`：`last_equal=466`、`first_diverge=467`、`monotonic=False`、`holes_after_first=[472,480]`。
`--lo 468 --hi 1200`：`first_diverge=468`（旧二分版会错报 473——它只在「前缀全等」时成立，遇到空洞会把
首个 True 搜到右边；现在一律线性扫描，`status` 明示非单调）。

## 确定性断言

- `--twice`：同一路径读两次，比 `last_equal/first_diverge/monotonic` 与两文件 sha；不一致 → 5。
- `--dump-b/--rust-b`：换一份输入跑第二遍；用于测试/排查「两次回放状态不同」。
- 测试里用一份「f300 多一个字节」的假抖动输入，验证工具给 5 并打印两跑读数，而不是静默取一次。

## 测试

`python3 -m pytest tools/tests/test_replay_locate.py -q` → **7 passed**：
①已知锚 466/467（含 5 字节）；②全等区间（first=None、last_equal=hi）；③全分叉（first=lo、last=None）；
④越界窗口（hi>总帧 / lo>hi / lo<1）返回 2；⑤两跑不一致（`--rust-b` 假抖动）返回 5 且 stderr 有差异摘要；
⑥非单调（先分叉、再全等、再分叉）：first=最早分叉、`status=non_monotonic`、holes 计数正确；
⑦从已分叉帧起扫（lo=468）：first=468（不允许晚于 lo）。

## 退出码

| 码 | 含义 |
|---|---|
| 0 | 成功（有/无分歧都是 0） |
| 2 | 缺文件、dump 长度非 2048 倍数、窗口越界、rust 坏行 |
| 3 | 窗口内没有可比帧 |
| 5 | 确定性断言失败（两跑不一致） |

## 边界

- `holes_after_first` 依赖 rust 侧输入的代际：#301 对齐修后（`/tmp/r301b`）f467 之后的零差帧是 `[472,480,490,498,506,514]` 共 6 个，对齐修前（`/tmp/v298`）是 `[472,480]` 共 2 个；复现请用同一份 `state`，否则计数会变。
- `--lo 468` 这类「窗口第一帧就分叉」时 `last_equal=null`（窗口内没有它之前的全等帧），JSON 保留 null 而不是 0。
- 只比 CPU RAM；不做 savestate 续跑（当前 `tas_replay_diff` 产物足够；要续跑需先补 savestate 路径）。
- 二分假设「前缀全等」；遇到非单调会用 `monotonic=false` 明示并给回验证据，不回退成假结论。
- 复用 `divergence_report.py` 的 RAM 解码/窗口/表加载；与 #303/#304 同一 `$0400` 页窗口口径。
