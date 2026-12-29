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
| C 周期精确模拟 | 按 6502 周期逐指令模拟主循环体 | 需仿真整个 CPU 周期级调度（NMI/spin/DPCM 争用），工程量以周计，且会与现有「帧级 tick」架构冲突 | 周期级对齐可完全消解 | 大：legacy-core 的帧级抽象需要重写 |

**选择 B**。判据：A 已被 #199 证伪（不是「暂时不准」，是「信息不足」）；C 的成本
与保真期目标不匹配（我们只需要「哪帧停」这一层，不需要逐周期账）。B 的代价是
一次性数据资产 + 一次回归，且失败时可证伪（表与 emu D 集不一致立刻暴露）。

## 2. 帧表格式（定死）

`tools/lag_oracle/lag-frames.json`（sidecar，人读/校验用）与
`crates/legacy-core/src/frame/lag_oracle_table.rs`（Rust 常量，生成）**同源**：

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
- 存放：`tools/`（生成器+sidecar 数据资产）+ `crates/legacy-core/src/frame/`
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

## 5. 表源口径（#203 hf+1）与 2400 实测

### 5.1 规则：按 `hf` 分组，`C0D3==0 且 C0C9>0` ⇒ tick = `hf+1`

`docs/spec/lag-decision-rule.md:96-107` 的定义是两条件；`docs/spec/lag-dset-audit.md`
（#203）把帧号也定死了：cputrace 行按 **`hf=`（harness 局部帧）** 分组，组内
`pc=C0D3` 次数为 0、`pc=C0C9` 次数 > 0 的 hf 即 lag，输出 **tick = hf + 1**。
同一份 `analysis/traces/case-phase195.cputrace.log` 得 **21 帧**，与 spec D 集逐帧相等：

```text
3, 7, 14, 28, 484, 675, 949, 1138, 1311, 1575, 1861, 1905,
1929, 2139, 2167, 2349, 4521, 4834, 4841, 5056, 5065
```

不使用 `f=`（Mesen frameCount，与 tick 错位一拍以上）、不做 boot 截断、不做经验偏移。

### 5.2 为什么不是 `f=` 也不是「−15」

首版生成器用 `f=` 且只有 C0D3 一条件，得到 59 帧、对 D 集「缺 18 多 20」；补
C0C9 后按 `f=` 仍得 17 帧且**整体是 D 集 −1**（`f` 与 tick 相差一拍以上，随 boot
长度漂移）。`hf+1` 是 trace 生产者（`scenario_capture.lua` 的 harness 帧号）直接给出的
对齐，不需要实测定标——2400 帧对拍里「−15」只是 `f=` 口径下的副产品，已删除。

### 5.3 boot 帧（3/7/14）：表里保留，2400 上暴露双计

D 集包含 boot 帧 3/7/14；生成器**不砍**（卡面与 #203 要求原样 21 帧）。
2400 帧实跑（表启用）读数：

| 表 | 首分歧 | 分歧帧 | 说明 |
|---|---|---|---|
| 全 21 帧（本卡交付） | **f467 `$0405`**（emu64/rust0，5B） | 1925/2376 | boot lag 帧写进表后，Rust boot 相位机已用 spin/等待帧建模 → 叠表双计 |
| 诊断用 17 帧（去掉 boot 3/7/14，不交付） | f1904 `$0431` | 493/2366 | 仅作因果证据：前移由 boot 3 帧造成 |

按 PMO 裁定：**如实报 f467、不修、不静默砍帧**；「表需区分 boot lag 与 gameplay lag
两类语义」交给 #203 修订口径（Rust boot 相位机与表语义冲突，不是表错了）。

### 5.4 生成与校验（D 集 0 缺 0 多）

```
python3 tools/lag_oracle_table.py --from-cputrace analysis/traces/case-phase195.cputrace.log \
  --frames 5215 --movie movies/lordtom-metroid-100p.inputlog \
  --out-json tools/lag_oracle/lag-frames.json \
  --out-rs crates/legacy-core/src/frame/lag_oracle_table.rs \
  --expect-d 3,7,14,28,484,675,949,1138,1311,1575,1861,1905,1929,2139,2167,2349,4521,4834,4841,5056,5065
# → hf 组: 5177；lag tick: 21（覆盖 1..5065）；D 集校验: 缺 0，多 0
```

单测（`crates/legacy-core/src/frame/tick.rs::tests_lag_oracle_table`）：
①表与 D 集逐帧相等；②`is_lag_in` 二分边界（首帧/末帧/越界/空表）；
③`verify_table_text` 对 sha 不符/缺键/帧非法/未排序明确报错。

### 5.5 2400 读数（本卡窗口回归）

- 全 21 帧表启用：首分歧 **f467 `$0405`**，分歧 **1925/2376**（见 §5.3 双计解释）。
- 对照：未启用表（#199）首分歧 f1861 `$0401` 8B、分歧 536/2366。
- 跑法：`python3 tools/tas_replay_diff.py replay --inputlog movies/lordtom-metroid-100p.inputlog --frames 2400 --out /tmp/r201hf --allow-rust-missing`（表启用为临时构建，最终树默认关闭）。
- 全片 120540 与壳层 `--lag-oracle` 接线 → 已拆 #204，不进本卡验收。

### 5.6 表外无门（卡面 R2）

`frame/tick.rs::account_iteration_work` 在 `lag_oracle_table::ACTIVE` 时**不再**
驱动 `iter_bogged`；`bogged/dropped` 只留在 `work_breakdown` 观测面（模型判定退役）。
掉帧门只有一条路径：`frame/engine.rs` 按 `frame_index` 查表 → 跳过该 tick 的
`main_loop_iter`（`UpdateWorld`/`GameEngine` 承载）。无房间/帧号特判、无 env 钩子
（`no-env-hooks` 门已过）。

### 5.7 表按 run 生效（默认关闭）——其他 run 的反证

表是**一次 run 的证据**（帧号 + movie sha + trace sha），不是全局游戏规则。把它默认打开后，
`cargo test --workspace` 的 `card_e_animi_anchor`（另一条 script run）在 f486 差 1
（`$2C` Timer3：32 vs 31 golden）——即不属于该 run 的 lag 门被错加。

因此 `FrameEngine` 默认 `lag_oracle=None`，只由调用方显式 `enable_lag_oracle()`
（`crates/legacy-core/src/frame/engine.rs`）。TAS rust 腿要吃到表，需要 `rust_screenshot`
（`crates/legacy-core/src/bin/rust_screenshot.rs`）暴露一个 `--lag-oracle` 开关并透传；
该文件与本卡 writeScope 外的 `game-shell-pc` 都属另卡范围（见 #201 thread 的 (A)/(B) 裁定）。
本卡交付的默认形态：表+生成器+消费点齐备，`enable_lag_oracle()` 为唯一启用入口，
单测 `oracle_table_gates_only_matching_frame_when_enabled` 证明表内帧命中、表外帧不跳。

## 6. 与既有基线的关系

- `#199` 的判定面（24,680 规则）保留；本卡只把「哪帧真的掉」切成表驱动，规则层
  不再负责逐帧判定。
- `#190` 分段常数、`#192` 段表、`#195` 规格都仍是表生成的**证据来源**，不修改。
- `#181`（规格 NMI 双计）与本卡无关。
