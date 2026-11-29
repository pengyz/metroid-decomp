# lag 帧表 oracle 驱动：路线选择与落地设计（#201）

> 状态：设计稿。结论单选 **B（oracle 帧表）**；落地前有一个**数据口径阻塞**（见 §5），
> 需要 PMO 裁定或 #195 作者补脚本，见 thread。

## 0. 问题

`#199` 已证明：运行时只能估「中位体」`body_pred=21,292`，而 f1860 实测体 25,012
（超预算 332），f1859 是 23,445（不超）。两者活跃槽相同、列流相同、`$07A0=0`，
**中位口径在结构上无法区分**（`docs/spec/lag-decision-rule.md:10-21`）。因此
「模型预测体成本 ⇒ 判 dropped」这条路在保真期不可判：运行时 f1860 永远 `dropped=0`，
而 emu 在 f1860 真丢帧 ⇒ 首分歧卡在 f1861（`#199` 全片读数）。

本卡改走证据驱动：把 emu 实测的 lag 帧集合做成**数据资产**，Rust 按表还原停拍。

## 1. 三条路线

| 路线 | 做法 | 代价 | 可证伪点 | 对既有 L1–L4 基线的影响 |
|---|---|---|---|---|
| A 运行时预测体成本 | `body=Σ段中位`，`body+carry>24,680` 判掉帧 | 已实现（#199） | **结构不可判**：f1859/f1860 同活跃槽、同队列，中位式给同一值 | 无（已落地） |
| **B oracle 帧表** | emu 侧实测 lag 帧集合 → 数据资产（json + Rust 常量）→ Rust 按帧跳过 `UpdateWorld` | 需要 Mesen trace 生成器 + 表消费点 + 一次全片回归（~35 min） | 表覆盖是否与 emu D 集逐帧一致；表外帧是否被误判 | 2400/全片首分歧应离开 f1861；L4 采集点若落在表帧上，像素 diff 可能变化（须逐案解释） |
| C 周期精确模拟 | 按 6502 周期逐指令模拟主循环体 | 需仿真整个 CPU 周期级调度（NMI/spin/DPCM 争用），工程量以周计，且会与现有「帧级 tick」架构冲突 | 周期级对齐可完全消解 | 大：game-core 的帧级抽象需要重写 |

**选择 B**。判据：A 已被 #199 证伪（不是「暂时不准」，是「信息不足」）；C 的成本
与保真期目标不匹配（我们只需要「哪帧停」这一层，不需要逐周期账）。B 的代价是
一次性数据资产 + 一次回归，且失败时可证伪（表与 emu D 集不一致立刻暴露）。

## 2. 帧表格式（定死）

`tools/lag_oracle/lag-frames.json`（sidecar，人读/校验用）与
`crates/game-core/src/frame/lag_oracle_table.rs`（Rust 常量，生成）**同源**：

```json
{
  "schema": 1,
  "rule": "frame has zero exec at $C0D3",
  "movie": "movies/lordtom-metroid-100p.inputlog",
  "movie_sha256": "<sha>",
  "trace": "<name>.cputrace.log",
  "trace_sha256": "<sha>",
  "frames": 120540,
  "lag_frames": [3, 7, ...],
  "generator": "tools/lag_oracle_table.py",
  "command": "python3 tools/lag_oracle_table.py --from-cputrace ... --frames ... "
}
```

- 字段：`frame`（表内即元素）、`rule`（判定式）、`trace_sha256`（证据锚）、
  `command`（重生成命令）；表本身不再带 per-frame 类型（当前只有一个类型：
  `UpdateWorld` 跳过）。
- 存放：`tools/`（生成器+sidecar 数据资产）+ `crates/game-core/src/frame/`
  （生成常量）。生成器写两个产物，同一输入必须逐字节相同（json 排序稳定、
  Rust 分行固定 12 个/行）。
- 禁止手写帧号：表只由 `tools/lag_oracle_table.py` 从 trace 产出；Rust 侧只
  `binary_search`。

## 3. 落地（Rust 消费点）

- `frame/lag_oracle_table.rs`：`LAG_FRAMES: &[u32]` + `is_lag(frame)`（生成）。
- `frame/engine.rs`：`FrameEngine` 增加 `frame_index: u32`（每 tick +1），在 NMI 之前
  若 `is_lag(frame_index)` ⇒ 把 `NMI_STATUS` 置 1（等价于上一个 tick 末尾的
  bogged 门：NMI 内块跳过、主循环体照跑），tick 尾 `settle_iteration` 清 0。
- 模型判定（#199）保留为观测面，但**不再驱动** `iter_bogged`——否则表帧会与模型
  帧叠加成双跳。`account_iteration_work` 的 `bogged` 保留在 `work_breakdown`
  里做对账（`dropped` 仍是模型读数）。
- 禁止：房间/帧号特判（除表查询外）、env 钩子、`FRAME_CYCLES`/阈值调整。

## 4. 回归

- 2400 帧：改前 `#199` 读数（首分歧 f1861 `$0401` 8B、分歧 536→364） vs 改后。
- 全片 120540：改前 `#199`（首分歧 f1861、分歧 118,328、比较 120,160）vs 改后。
- 表帧的 `dropped` 与 emu D 集一致（至少 f1860/f1861 两帧）。
- L4：既有 `cases21/cells172/match171/diff1` 不新增（若表帧落在采集点，逐案解释）。

## 5. 阻塞：lag 帧的 mec 规则没有可复现脚本

现状证据（本轮实读，命令见下）：

1. `docs/spec/lag-decision-rule.md:96-107` 定义 `D = 本帧无 C0D3、有 C0C9`（21 帧）。
2. 对 `analysis/traces/case-phase195.cputrace.log` 实测：
   - `pc=C0D3` 行 5,156 → 覆盖 5,156 个不同 `f`；
   - `pc=C0C9` 行 5,156 → **两者帧集合相同**；
   - 按「帧内无 C0D3」算 lag = 59 帧（含 1–12 的 boot 帧、14/16/17/18…），
     与 D 集（21 帧）交集只有 3 帧（f28/484/1575 之外全不重合：D 缺 18 帧、
     多 20 帧）。
   命令：
   ```
   python3 tools/lag_oracle_table.py --from-cputrace analysis/traces/case-phase195.cputrace.log \
       --frames 5215 --movie movies/lordtom-metroid-100p.inputlog \
       --out-json /tmp/lagtest.json --out-rs /tmp/lagtest.rs \
       --expect-d 3,7,14,28,484,675,949,1138,1311,1575,1861,1905,1929,2139,2167,2349,4521,4834,4841,5056,5065
   # → lag 帧:59；D 集校验: 缺 18，多 20，exit 4
   ```
3. 结论：`D` 不是「C0D3 是否执行」的逐帧布尔，而是 #195 用**体窗口时间戳分段**
   （`comp`/`hf+1` 归组）推出来的；那个分段脚本没有入库（`analysis/` 不入库），
   现存 trace 无法单独复现 D。

**需要裁定**（三选一，任一都可在本卡内落地）：
- (a) 由 #195 作者补提交分段脚本（`tools/lag_frames_from_phase.py` 之类），本卡只
  调用它生成表；
- (b) 放宽口径：oracle 表直接采用 FCEUX 的逐帧 `body` 旗（`analysis/traces/fceux198-full.tsv`
  已存在，`fceux198-full.tsv:12` 列 0/1；生成器按 `body==0` 出表），并在 findings 说明
  FCEUX2.2.3 在 f5766 后与 Mesen 分叉、表只在可对齐段权威；
- (c) 接受「#195 §5 的 D 集 21 帧」作为人工审计输入的 oracle 种子（带 trace sha 与
  来源指针），生成器只做校验不做推导；后续全片表另开卡补。

在裁定前不动 Rust 消费点（避免表源口径改一次、Rust 再改一次）。

## 6. 与既有基线的关系

- `#199` 的判定面（24,680 规则）保留；本卡只把「哪帧真的掉」切成表驱动，规则层
  不再负责逐帧判定。
- `#190` 分段常数、`#192` 段表、`#195` 规格都仍是表生成的**证据来源**，不修改。
- `#181`（规格 NMI 双计）与本卡无关。
