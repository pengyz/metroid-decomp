# #354 方案 A + 逐字段锚重录：否证记录（2026-12-03）

> 卡号 #354（`tsk_01M8Y2452XF3GD8B1MVY7V`）· 证据目录 `analysis/verify/354/`
> 依据：#344 补丁 `analysis/verify/344/engine-fc-epoch.patch`、#350
> `docs/spec/enemy-slot-phase-anchor.md`、#347 `docs/findings/tas-round34.md`
> 结论级别：A=逐帧原始值；B=机制归因。

## 0. 结论（先给答案）

1. **方案 A 在当前 HEAD 上不能达成卡面第 2 条**。补丁「首 GE 帧纪元」只在
   `$1E(MainRoutine)==3` 的第一次迭代生效；本 case 首次 MR=3 在 **f796**（不是官方
   卡面设想的 f466），因此 f466/f467/f468 的 `$2D` 依次为 **195/196/197**，
   f468 页 8B 差异仍在。
2. **方案 A 单独落地会把 TAS 首分歧前移并恶化**：FCEUX 腿 2400 帧首分歧从基线
   **f1861 `$0401` 8B（536/2362）** 变为 **f467 `$0415` 5B（1920/2362）**。
   原因是 boot 前导计数被强行改写到 184 后，f467 起敌人槽/状态字段继承的 FC 相位
   整体错位（本卡只改 FC 初值、不改上游装载相位）。
3. **逐字段锚重录同样不成立**：沿用 #350 的逐帧表，四字段首现偏移仍为
   `$0441 +3`、`$0445 +2`、`$0451 +4`、`$0455 +4`，没有任何单一事件锚能让四字段
   同时相等（#347 已给最小结论）。
4. 按卡面第 5 条「否证纪律」交：先对齐「首 GE `$2D`」的代价是 TAS 首分歧前移
   1100+ 帧、L4 需重录金值仍未验证；本卡不落 A、不改两条金值断言，避免把
   实现缺陷伪装成金值变更。

## 1. 方案 A 实测（A 级，逐帧原始值）

补丁应用方式：`analysis/verify/344/engine-fc-epoch.patch` 是**整文件副本**（604 行，
非 diff），覆盖 `crates/legacy-core/src/frame/engine.rs` 后编译。新增
`FIRST_ENGINE_FRAME_COUNT=184`、`first_engine_fc_aligned`、
`align_first_engine_frame_count()`（`MainRoutine==3` 时写 FC=184，仅一次），
两处主循环调用后调用。

h3 调度（`/tmp/h3_354.sched`，与 `tests/h3_enemy_slot_anchor.rs` 同形 800 帧）：

```bash
cargo run -q -p legacy-core --bin rust_screenshot -- \
  --schedule /tmp/h3_354.sched --out /tmp/h3_354 --state-out /tmp/h3_354.state.jsonl
```

| 读数 | 基线（HEAD） | 方案 A | emu/FCEUX 锚 |
|---|---|---|---|
| 首次 `$044D=1`（槽装载） | 359 | 359 | 360 |
| 首次 `$1E=3`（首 GE） | 796 | 796 | 801（#350 §3.2） |
| f466/f467/f468 `$2D` | 195/196/197 | 195/196/197 | 184/185（#350 表） |
| f800 `$0441` | 189（#350 §2） | 190 | 189 |
| f800 `$0445/$0451/$0455` | 0x1A/0x5D/0x5A（#350 §2） | 0x5A/0x5E/0x5A | 0x1A/0x5D/0x5A |

`$0410/$0411` 两侧均为 00/00；f468 页差异（8B：`$0405/$0415/$0425/$0435/$0445/
$0449/$0455/$0459`）不在本补丁覆盖范围——卡面第 2 条字面未达。

TAS 2400（FCEUX 腿，`--start 28`）：

```bash
python3 tools/tas_replay_diff.py replay \
  --inputlog movies/lordtom-metroid-100p.inputlog --frames 2400 \
  --out /tmp/r354 --allow-rust-missing --start 28
```

| 口径 | 基线 | 方案 A |
|---|---|---|
| 首分歧 | f1861 `$0401` 8B（emu110/rust109） | **f467 `$0415` 5B（emu0/rust64）** |
| 分歧帧 | 536/2362 | 1920/2362 |
| rust 缺帧 | 482/483/671–673/947/948/1579/1580/1755/1756 | 同左 |

## 2. 逐字段锚（#350 表复核）

按 `docs/spec/enemy-slot-phase-anchor.md` §3.3：

| 字段 | Rust f800 目标 | FCEUX 首现 | 偏移 |
|---|---|---|---|
| `$0441` | 0xBD | f803 | +3 |
| `$0445` | 0x1A | f802 | +2 |
| `$0451` | 0x5D | f804 | +4 |
| `$0455` | 0x5A | f804 | +4 |

四个偏移互不相同；#347 已用 Δ∈[−5,+5] 逐帧比对证明没有任何单一帧原点能全等。
本卡沿用同一窗口，未发现新锚点能同时满足；「按锚取数」只能改成四条独立断言，
但四条各自 +2/+3/+4/+4 的偏差正说明上游相位未对齐，改断言只是把残差写进金值，
违反卡面第 5 条的否证纪律。

## 3. 为什么不重录金值

- 金值重录的前提是「实现正确、只是采样相位不同」；本案是 boot 计数相位差
  1100+ 帧（f467 vs f800 窗口），且方案 A 让 TAS 首分歧前移，不满足前提。
- 若只换 `FADE_GOLDEN`/`Ens4.x` 金值，`card_e_animi_anchor` 的 f350 窗口与
  `f468` 差异仍红，只是把红点挪到别处（#346 已实测：只换金值 → f350/f357 红）。
- 因此按否证交：先修上游 boot 相位（另开卡），再统一重录；本卡不动测试文件。

## 4. 基线（当前 HEAD，未打补丁）

- `python3 gates/cli.py check`：PASS=24 FAIL=0 SKIP=3 TOLERATED=1。
- `cargo test -p legacy-core --lib`：1243 passed。
- TAS2400（FCEUX 腿，`--start 28`）：首分歧 f1861 `$0401` 8B，536/2362。
- L4（FCEUX 判据，`tools/l4_fceux_judge.py` 最新 #349 矩阵）：match 22/172、
  diff 150/172（沿用 #349 已验收读数；本卡未改 L4 采集）。

## 5. 边界与未覆盖

- 本卡只验证了「方案 A 补丁 + 当前 HEAD」这一组合；未尝试同时改敌人装载相位。
- 未重录任何金值、未改 `h3_enemy_slot_anchor.rs`/`card_e_animi_anchor.rs`。
- 方案 A 补丁已在工作树回滚，`engine.rs` 与 HEAD 一致。
- 未覆盖：若 PMO 先批「上游 boot 相位 + 敌人装载相位」联合改动的卡，可把
  本文件 §1 的表当作改前基线。

## 6. 复跑

```bash
# 方案 A 表（打完补丁再回滚）
cp analysis/verify/344/engine-fc-epoch.patch crates/legacy-core/src/frame/engine.rs
cargo run -q -p legacy-core --bin rust_screenshot -- --schedule /tmp/h3_354.sched --out /tmp/h3_354 --state-out /tmp/h3_354.state.jsonl
python3 analysis/verify/354/parse_h3.py /tmp/h3_354.state.jsonl
python3 tools/tas_replay_diff.py replay --inputlog movies/lordtom-metroid-100p.inputlog --frames 2400 --out /tmp/r354 --allow-rust-missing --start 28
git checkout -- crates/legacy-core/src/frame/engine.rs
```

Evidence: `docs/spec/enemy-slot-phase-anchor.md` §2/§3（FCEUX f780–806 逐帧表、三锚）；
`docs/findings/tas-round34.md`（#347 Δ 扫描）；本文件 §1 两条命令的 report.json/
state.jsonl；`gates/cli.py check` 输出。
Confidence: 92
