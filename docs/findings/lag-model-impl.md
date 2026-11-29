# 相位 lag 模型：pending/phase 状态机实现（#184）

> 结论先行：状态机按 `docs/spec/lag-phase-model.md` rev5 §3.1/§3.2 实现并接线到 `work_breakdown`，
> 常数取 #183 实测（`NMI_FIXED=5100`、`BYTE_COST=19`、`PENDING_HEADER=187`）；
> 但**相位模型当前不能驱动判定**——它一接上 `iter_bogged`，首分歧就从 f1861 前移到 **f490**。
> 因此本次交付是**观测模式**：模型逐帧给出 `dropped` 预测，判定仍走 V1（`total > FRAME_CYCLES`），
> 两面的分歧用 `predicted_diverges` 显式记录。

## 0. 结论表

| 项 | 状态 | 读数/口径 |
|---|---|---|
| 状态变量 | 已实现 | `phase_used / pending_bytes / phase_credit / dropped_total`（`crates/game-core/src/frame/lag_phase.rs`） |
| 决策函数 | 已实现 | `LagPhase::decide(&cfg, body_cycles, queued_bytes) -> LagDecision{dropped,total,nmi_cycles}` |
| 常数 | #183 实测 | `LAG_NMI_FIXED_CYCLES=5100`、`LAG_BYTE_COST_CYCLES=19`、`LAG_PENDING_HEADER_CYCLES=187`（`frame/tick.rs` 集中一处） |
| 未标定常数 | 如实标注 | `LAG_BASE_BODY_CYCLES=BASE_FRAME_CYCLES`、`LAG_COLUMN_CYCLES=COLUMN_STREAM_CYCLES`——V1 初值，**不是实测** |
| 接线 | **观测模式** | `work_breakdown()` 读 `$07A0` 当 queued 并推进模型；`account_iteration_work` 仍按 V1 判 `iter_bogged(1)` |
| 判定回归实测 | 无回归 | `replay --frames 2400 --allow-rust-missing` → 首分歧 `f1861 $0401` emu110/rust109 8B（与 #176 相同） |
| 直接驱动判定（对照） | **回归，已回退** | 同命令首分歧前移到 `f490 $0405` emu0/rust64 7B |
| `--trace lag` 新字段 | **写面冲突** | JSON 行在 `crates/game-shell/game-shell-pc/src/script.rs::lag_row`，不在本卡 writeScope |
| 单测 | 1213 passed / 0 failed | `cargo test -q -p game-core --lib`（其中 `lag_phase` 8 条、`tests_work_breakdown` 5 条） |
| 门禁 | PASS24/0/3/1 | §4 |

## 1. 为什么「接上判定」是回归

同一条 `replay --frames 2400`，两次只差「模型是否驱动 `iter_bogged`」：

| 模式 | 首分歧 | 说明 |
|---|---|---|
| 观测（本次交付） | `f1861 $0401` emu110/rust109 8B | 与 #176 基线逐字段相同 |
| 模型驱动判定 | `f490 $0405` emu0/rust64 7B | 大量正常帧被判成掉帧 |

算术原因（#183 已给出同一结论）：相位项 `NMI_FIXED(5100) + header(187) + 19×pending` 在 pending
满（79 B）时也只有约 6.8k，远小于 `FRAME_CYCLES=29780`；V1 的 body 在这段只有 `18000+4×300=19200`，
加上相位上限约 29400 仍不到线。真正能把 f1860 推过线的是 **body overrun**（#183 §4 的 B 级解释），
它需要的 `BASE_BODY` 恰恰**从未实测**——`docs/findings/lag-nmi-probe.md` 明写「不得冒充」。

也就是说：当前常数集下相位模型**没有判据力**，硬接线只是让 V1 的判据失效（每帧多算 10200 周）。
`predicted_diverges` 字段把这件事逐帧记下来，供后续标定 `BASE_BODY` 后对账。

## 2. 实现要点

- `work_breakdown()` 顺序：算 `base/columns/slots/enemy_total`（V1 口径）→ 读 `$07A0`
  （`VRAMStructBufferIndex` = 本帧 body 排入的 PPU 写字节）→ `mem.lag_phase.decide(&lag_config(), total, queued)`；
- 判定：`bogged = total > FRAME_CYCLES`（V1，未改）；观测：`dropped = d.dropped`、
  `predicted_diverges = (d.dropped > 0) != bogged`；
- `Manager.lag_phase` 是跨帧状态（`state.rs`），每帧由 `account_iteration_work` 推进一次（载房窗 `applied=false` 不推进）；
- 常数集中在 `frame/tick.rs::LAG_*` 五个符号 + 唯一构造函数 `lag_config()`，无散落魔数。

## 3. 判据口径（两处已在实现中固定，供评审核对）

1. 掉帧阈值取 `total >= frame_cycles`（规格 §3.2 写 `>`、卡面样本写 29780→1；`>=` 让两侧同时成立）。
2. `NMI_FIXED` 在公式里**出现两次**（`phase_used` 初值 + `nmi_cycles` 首项），按规格逐字实现、未擅改；
   若属笔误，标定值会被放大一倍——已在 Thread #184 seq2 提请裁定。

## 4. 门禁与边界

- `cargo test -q -p game-core --lib` → 1213 passed / 0 failed；
- `gates/cli.py check` → PASS24 FAIL0 SKIP3 TOLERATED1；
- 边界：改动仅 `crates/game-core/src/frame/{tick,lag_phase}.rs`、`crates/game-core/src/state.rs` 与本文件；
  `tools/`、`oracle/` 零改动。

## 5. 未做与阻塞

- `--trace lag` 的 `dropped/phase_used/pending_bytes/phase_credit/dropped_total`：需要改
  `crates/game-shell/game-shell-pc/src/script.rs`，不在 writeScope；实测该行仍只有 #182 字段（解析 `KeyError: 'dropped'`）。
- 卡面第 4 条 `f1859=0/f1860=1/f1861=0`：模型在观测模式下**预测值**可由 `--trace lag` + `predicted_diverges` 复算，
  但因 `BASE_BODY` 未标定，不宣称驱动判定。
- `BASE_BODY/COLUMN` 标定需要主体 cycle 探针（#183 的写面不含 body），属后续卡。

## 6. 复跑命令

```bash
cargo test -q -p game-core --lib                                     # 1213 passed
cargo build -q -p game-shell-pc
python3 tools/tas_replay_diff.py replay \
  --inputlog movies/lordtom-metroid-100p.inputlog --frames 2400 \
  --out /tmp/r184obs --allow-rust-missing                            # 首分歧 f1861 $0401 8B
python3 gates/cli.py check                                           # PASS24/0/3/1
```

## 7. 证据指针

- 规格：`docs/spec/lag-phase-model.md` §3.1/§3.2/§5/§7
- 常数实测：`docs/findings/lag-nmi-probe.md` §1/§2/§3/§4（`NMI_FIXED=5100`、`BYTE_COST=19`、`PENDING_HEADER=187`、M1 否证）
- 基线：`docs/findings/tas-round11.md`（f1861 `$0401` 8B 的 8 字节表）
- 本卡 commit：`7efbe79f`（状态机+8 测）、本次接线 commit（观测模式+5 测更新）
