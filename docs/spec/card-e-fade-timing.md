# card_e/fade 相位：f797 `status` 255 vs1 的根因与可兼得判据

日期：2026-12-07　HEAD：`9b41648e`

## §0 结论

1. **f797 的 255 vs1 是相位差一帧，不是状态机分支错。**
   - HEAD（金值通过）：`$2C(Timer3)=00`，`$0300 status` 在 f796=FF、f797=01、f798=01。
   - #422 exp5（入口整拍跳过 + 首 GE `$2D`=184）：f796=FF、**f797=FF**、f798=01；后续逐帧值相同，只是整条 fade 轨迹晚 1 帧。
   - 两侧都走「FF → 01」同一迁移，没有出现新的中间状态；`$0320`、`$0405`、`$0441` 在 f797–799 三种口径下均为 0。
2. **“等待拍不计数”代理变体保住了 card_e，但没有清掉 f467。**
   - 变体：`main_loop_iter` 的尾段 `INC $2D` 在 `continuation`（WaitNMIPass 续段）拍不执行。
   - 结果：f790–800 与 HEAD 完全一致、`card_e_animi_anchor` PASS；480 帧 parity 仍是 **f467 `$0405` 5B**（453 比较/12 差异帧）。
3. **现有三种帧级机制不能同时满足「清 f467+f469」与「card_e 绿」。** 证据见 §4；要兼得，必须把「首 GE 的 FC 值」与「SamusIntro/fade 的帧相位」解耦，属架构改动，不是本卡可调的参数。
4. **建议保 card_e 金值，不重录。** card_e 的 fade 轨迹是 emu A 级实录（`card_e_animi_anchor.rs` 的 `FADE_GOLDEN` f350–800），exp5 的 255 是人为整拍后移造成的已知副作用；重录会把真实相位错误固化。

## §1 取证方法

三个临时 worktree，均基于 `9b41648e`，`crates/` 不入库：

| 口径 | worktree | 改动 |
|---|---|---|
| HEAD | `/tmp/e425head` | 无 |
| exp5（#422） | `/tmp/e425exp` | 从 `git stash e3b194c1` 取回 `frame/tick.rs`+`state.rs`：`game_enter_grace` 入口整拍 return、首 GE `set_frame_count(184)` |
| 等待拍不计数（代理） | `/tmp/e425wait` | 仅把尾段 `INC $2D` 条件加 `&& !continuation`（wait 续段不计数） |

每个树内：

```bash
cp 'rom/Metroid (USA).nes' rom/
ln -s /home/peng/workspace/metroid-decomp/assets assets
CARGO_TARGET_DIR=/tmp/e425target cargo test -q -p game-oracle --test card_e_animi_anchor
```

测试失败/通过都会先写 `/tmp/dsh_card_e_*/state.jsonl`（786 行，spin 出口采样）。本卡从三份 state 抽 f790–802 的 `$2C/$0300/$0320/$0405/$0441`，存 `analysis/verify/425/phase_frames.json`。

## §2 f790–f800 逐帧（`$2C`, `$0300 status`）

| f | HEAD | exp5 | 等待拍不计数 |
|---|---|---|---|
| 790–795 | `01,18` | `01,18` | `01,18` |
| 796 | `00,FF` | `00,FF` | `00,FF` |
| **797** | **`00,01`** | **`00,FF`** | **`00,01`** |
| 798 | `00,01` | `00,01` | `00,01` |
| 799–800 | `00,01` | `00,01` | `00,01` |

- HEAD 与金值一致（f797=`01`）；exp5 在 f797 仍是 `FF`，到 f798 才 `01` ⇒ **整条 fade 晚 1 帧**。
- 三口径的 `$0320`（iram `0x220`）、`$0405`（iram `0x005`）、`$0441`（iram `0x041`）在 f790–800 全部为 0；card_e 的失败只落在 `$0300`。

## §3 判定：相位，不是语义

**可证伪判据**

- 若 `$0300` 状态序列在两侧只差一个固定帧偏移，且 `$2C` 的同一取值（FF、01）也随之平移、`$0320` 无新状态 ⇒ **相位**。
- 若两侧出现不同的状态集合（例如一侧多出 fade 中间态）、`$0320` 分支不同、或 `$2C` 在同一 `$0300` 上取值不同 ⇒ **语义**。

实测：exp5 的 f796–798 序列（FF,FF,01）与 HEAD 的 f795–797（FF,FF,01）逐值相同，`$2C` 同步平移，`$0320` 全 0 ⇒ 判为相位。

## §4 三种口径的能力边界

| 口径 | f467 `$0405` | f469 `$0441` | card_e f797 | 备注 |
|---|---|---|---|---|
| HEAD | 5B（`00/40` 等，slot0/2/4/5） | 0B | PASS（`01`） | 当前基线 |
| 仅翻奇偶（#422 exp1，`n422a`） | 5B、但字段改为 `$0415` | — | PASS | 写点仍早，槽组错 |
| exp5（入口跳过+FC184） | **0B**（f464–468 全等） | **0B**（480 帧全等） | **FAIL（f797=FF）** | 2400 帧首残 f674 4B；Samus/fade 整拍后移 |
| 等待拍不计数（代理） | 5B（与 HEAD 同） | 0B | PASS | `continuation` 拍不 `INC $2D`；未改变首 GE 写点 |

- exp5 之外，能保 card_e 的两个口径都不能清 f467；exp5 能清 f467/f469 的代价是整体移动 SamusIntro/fade 相位。
- 因此**不是“再调一个数”**：要让 f467 页与 f468 页同时对上，需要让首 GE 的 `$2D` 值/写点落在 FCEUX 的偶帧侧，同时 *不* 延后 `SamusIntro` 的 `status`/`$0300` 轨迹。现有序列表里没有这种单点。

## §5 建议（二选一）

**甲（推荐）：保 card_e 金值，f467 记为已知相位差。**
- 不重录 `card_e_animi_anchor`；不采用 exp5（其 255 是副作用，不是新金值）。
- f467 的 5B 继续按已知 TAS 首分歧登记；本轮不为了它改 Samus/fade 相位。

**乙：要清 f467，先做解耦架构，不做帧级参数。**
- 将「首 GE 迭代读取的 FrameCount」从「MainLoop/SamusIntro 的派发相位」拆开（例如 F3AA 侧的 epoch/对齐视图），使写点进 f468 偶帧，而 `SamusIntro` 仍按金值 f797 收尾。
- 该改动会动 `frame/` 状态机或敌人 FC 读取面，必须另卡、另测；本卡不落代码。

**禁止**：以重录 card_e 过关；以帧号特判 F3AA/F345；全局 `$2D` −1/−2（#330 已证 L4 50/172）。

## §6 边界

- 只写本文件 + `analysis/verify/425/`；`crates/` 零改动；未改阈值/白名单/参考图。
- 三口径均为临时 worktree 实验；exp5 补丁取自 `git stash e3b194c1`，不是仓库 HEAD。
- 证据级别：A=`$2C/$0300/$0320` 逐帧 state、card_e 测试 pass/fail、480/2400 parity json；B=“等待拍不计数”作为 exp1 的代理归因。

## §7 复跑

```bash
# HEAD：card_e 绿
cargo test -q -p game-oracle --test card_e_animi_anchor

# HEAD：480 帧首分歧（f467 5B）
python3 tools/parity.py tas --frames 480 --start 28 --json-out /tmp/f425-head.json

# exp5：480 帧 None；card_e 红（f797 status FF）
# 见 /tmp/e425exp（从 git stash e3b194c1 取 tick.rs/state.rs）
```

证据文件：`analysis/verify/425/phase_frames.json`（三口径 f790–802）、`repro.sh`；临时 worktree 与 `/tmp/dsh_card_e_*` 不入库。
