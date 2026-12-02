# #313 6000 帧窗口扩展复测（TAS round 34）

结论：**零分歧不是 2400 窗口假象**——同一输入、同一判等口径下把窗口推到 6000 帧，
仍然 `diverge 0 / compared 5967 / first_divergence null`，且两遍复跑逐字节确定。

## 1. 口径与结果

| 项 | 值 |
|---|---|
| 命令 | `python3 tools/tas_replay_diff.py replay --inputlog movies/lordtom-metroid-100p.inputlog --frames 6000 --out analysis/verify/313/a --allow-rust-missing` |
| 比较帧 | **5967 / 6000**（rust 缺 33 帧：`2,4,5,6,10,11,12,20,21,22,23,24,25,26,482,483,671,672,673,947,948,1579,1580,1755,1756,4019,4020,4021,4180,4181,4182,4183,4184`，与 boot 缺帧同源） |
| 首分歧 | **无**（`first_divergence: null`，`diverge_frames: 0`） |
| 2400–6000 区间 | 比较 3593 帧，**全部 equal** |
| 确定性 | 第二遍同命令（`…/b`）：`report.json` sha `70af978a…61`、`rust.state.jsonl` sha `62174d30…63`，两遍**完全相同** |

样例（`analysis/verify/313/sample20.json`，2400–4800 含变化面）：20 帧两侧 sha 全等，
例 f2934/f3114/f3474/f3834/f4374。

## 2. 必须写明的两条口径（复核预核要求）

1. **6000 帧窗口的 emu 腿 = Mesen，不是 FCEUX**（与 #311 同口径；`analysis/verify/313/a/emu-traces/` 由 Mesen 场景产生）。
   **FCEUX dump 只有 2400 帧，未扩**。扩到 6000 的代价：重跑 2.77 MB 影片 + dump 12.3 MB
   （FCEUX 帧 dump 按 2048 B/帧，6000 帧≈12.3 MB；影片仍是同一 `movies/lordtom-metroid-100p.inputlog`，耗时按 FCEUX `-playmovie` 实测约 1.5–2× Mesen 同窗口）。
   因此本卡结论的覆盖面是 **Mesen 窗口**；FCEUX 侧仍只覆盖前 2400 帧。
2. **oracle 口径 6000 帧：否证（缺什么 + 代价）**。`--lag-oracle tools/lag_oracle/lag-frames-full.json`
   被工具硬拒：sidecar `lag_frames`（110 帧）与编译进二进制的窗口表不一致，rust 腿 `rc=2`；
   我另做 `analysis/verify/313/lag-frames-6000.json`（过滤 ≤6000，24 帧）仍因「文件表 vs 二进制窗口表」
   不一致被拒。要跑通需**重新生成 lag 表并 cargo 重建二进制**（`tools/lag_oracle_table.py` +
   重编译），`tools/` 与 `crates/` 都不在本卡写面 ⇒ 按卡面第 2 条按否证交，不硬撑。
   主口径（不带 lag 表）与 #311 完全一致，本卡的零分歧结论不依赖 oracle 口径。

## 3. 局限（如实写）

- **静态尾**：最近一次状态变化在 **f3978**；f3979–6000（2014 帧）两侧 sha 相同——输入流尾部无输入、
  进入静态面。这段全 equal 不能当作「玩法面覆盖」，只是「没有新分歧」的直接证据；真正的玩法面
  覆盖到 f3978 为止（仍比 2400 多 1578 帧）。
- 缺帧 33 帧退出比较（rust 未 tick 的 boot 帧），与 #311 同；缺帧帧不计入分母，结论是
  「比较面上 0 分歧」，不是「6000 帧全等」。

## 4. 回归

- `card_e_animi_anchor` PASS（f360 Timer3=0x2C，本卡 `crates/` 零改动）。
- L4 171/1（唯一 diff 仍 `case-mechanism-input-conflict` f674）。
- `gates/cli.py check` PASS24/0/3/1。

## 5. 复现

```bash
bash analysis/verify/313/repro.sh   # rc=0：两遍 6000 帧 + sha 断言 + 2400–6000 all-equal 计数
```

产物 sha256：

- `analysis/verify/313/a/report.json` — `70af978a7bd5ec2e163a53da88a879afaab14992d0de754ab9e9728073f6be61`（b 同）
- `analysis/verify/313/a/rust.state.jsonl` — `62174d309f19855b87fe7dcdb8b1e6f336279a29a827c5c690f54cd5b7d6b663`（b 同）
- `analysis/verify/313/a/emu-traces/tas-lordtom-metroid-100p-6000.frames.jsonl` — `4d2e3a087a55e4041ab99c5638e3e25f8145d925ad71b5d8032863416778d409`
- `analysis/verify/313/repro.sh` — 见仓内

## 6. 边界

`crates/` 零改动；只新增 `docs/findings/tas-round34.md` 与 `analysis/verify/313/`。
