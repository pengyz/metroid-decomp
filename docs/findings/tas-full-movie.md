# #317 整片对拍：FCEUX 120540 帧 dump vs Rust 全片

结论：**不是零分歧**。整片比较 120,332 帧（rust 缺 208 帧，boot 未 tick），
原始首分歧在 f1（128 B，boot 期 RAM 初值差）；**首次玩法面差异在 f467，5 B**，
且同帧 Mesen 腿与 Rust 完全一致、FCEUX 落后 1 帧 ⇒ 属 **FCEUX/Mesen 模拟器差**，
不是 Rust 新族、不是回归。

## 1. 口径

| 项 | 值 |
|---|---|
| emu 腿 | **FCEUX 2.2.3（wine）全片 dump**（#315 `rams120540.bin`，246,865,920 B，sha `4270e29f…579f`；frame n 在 `(n-1)*2048`，`$0000-$07FF`） |
| Rust 腿 | 当前 HEAD 全片 state（`legacy-core` rust leg，复用 #184 同输入 `scenario-rust.sched`；120,332 行，2.47 GB，77 s） |
| 判等面 | **`$0400-$04FF`**（与 TAS 报告 `range` 口径一致；FCEUX dump 是整页，本报告只判该窗） |
| Rust 缺帧 | 208 帧（`2,4,5,6,12,13,21,22,24…`，boot 未 tick；列出前 20 见 report） |
| 命令 | `python3 tools/fceux_ram_diff.py --fceux analysis/verify/315/full/rams120540.bin --rust analysis/verify/317/rust/rust.state.jsonl --frames 120540 --out analysis/verify/317/a/report.json` |
| 耗时 | Rust 全片 state 77 s；对拍一遍约 4 min（流式读 2.47 GB + 24 万次 seek）；两遍 `report.json` sha **相同** |

## 2. 首分歧

| 项 | f1（boot 期） | f467（首次玩法面） |
|---|---|---|
| 差异字节 | 128 | 5 |
| 地址/字段 | `$0404-$04FF` 的 `Ens.N.*` 共 128 B | `Ens.0.data05`(ObjectSlots；0→64)、`Ens.2.data05`(0→64)、`Ens.4.data05`(0→66)、`Ens.5.data05`(0→26)、`Ens.5.delay`(1→0) |
| 两侧值 | emu=FF / rust=00 | emu=0,0,0,0,1 / rust=64,64,66,26,0 |

前后各 5 帧差异字节数（`$0400-$04FF`）：
`f462:0, f463:0, f464:0, f465:0, f466:0, f467:5, f468:3, f469:2, f470:2, f471:1, f472:0`。

## 3. 归因：FCEUX 与 Mesen 在 SamusInit 相位/槽序上不同（A 级事实 + B 级解释）

同帧对照（`analysis/verify/317/mesen600/emu-traces/…frames.jsonl` 的 `w.ens` vs FCEUX dump）：

| 帧 | Mesen | FCEUX | Rust |
|---|---|---|---|
| f466 | `0x405=0,0x425=0,0x445=0,0x455=0,0x459=1` | 同 Mesen | 同 |
| **f467** | **64/64/66/26/0** | **0/0/0/0/1（落后）** | **64/64/66/26/0（=Mesen）** |
| f468 | 0/0/26/90/0 | 0/0/26/66/1 | — |

**A 级（逐字节可核）**：`Rust == Mesen`（f466/f467 整页逐字节相同）；`FCEUX` 自 f467 起与两者不同。`#311` 的 Mesen 口径 600 帧在本 HEAD 复跑仍 **0/600、首分歧无**（`analysis/verify/317/mesen600/report.json`）。

**B 级（解释，未升 A）**：FCEUX 在 f467 仍是生成前状态（`$0405/0425/0445/0455`=0/0/0/0、`$0459`=1），f468 才出现生成值，但**不是 Mesen f467 的精确平移**：槽位从 Mesen f467 的 0/2 组变成 1/3 组（`$0405/0425`=0/0 vs 64/64，`$0415/0435`=64/64 vs 0/0），且 `$0445/$0455` 的 66/26 与 26/66 交叉 ⇒ 「FCEUX 落后约 1 拍，且槽序不同」；要升 A 需 FCEUX 侧帧内探针，属新卡。

结论：**Rust 行为与 Mesen leg 一致；FCEUX leg 存在模拟器级相位/槽序差异**（不是对 Rust 正确性的独立证明）。f467 的 5 B 差因此是 emu 腿差，不是 Rust 新族；后续 `$0400` 区域差异（>5 B 的帧 119,292；0 B 456 帧；1–2 B 298 帧；3–5 B 286 帧）与 f467 同源（相位/槽序偏差在敌人槽演化上放大）。

## 4. 50 帧抽样

本卡「零分歧」分支不适用（非 None），故不给 50 帧 0B 抽样；改为：
- 首分歧前后 5 帧表（§2）；
- 全片帧差分布（§3 末，按 `$0400-$04FF` 逐帧字节数分桶）；
- 两遍报告 sha 相同：`5df0c18e7973f89324d3fa0baed8cec516bfd3332d42c0361d6a78f039426e66`。

## 5. 复现

```bash
bash analysis/verify/317/repro.sh    # 重新生成 HEAD Rust state（77 s）+ 两遍全片对拍 + sha
```

产物：`analysis/verify/317/{a,b}/report.json`、`rust/rust.state.jsonl`、`mesen600/{report.json,emu-traces/…}`。

## 6. 局限与边界

- 判等面是 `$0400-$04FF`；FCEUX dump 的整页（含栈/其他区）差异更大，含录制点差，不作为判据。
- rust 缺 208 帧（boot），不计入分母；「比较面 120,332 帧」不是「全 120,540 帧全等」。
- 若后续要 FCEUX 与 Rust 逐帧对齐，需要先解决 FCEUX 的 SamusInit 相位（给 FCEUX Lua 侧加帧内相位探针或改用 Mesen 作 emu 腿），属新卡范围。
- `crates/` 零改动；仅新增 `tools/fceux_ram_diff.py` 与本文档。
