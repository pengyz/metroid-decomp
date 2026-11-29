# 当前 HEAD 整片复跑：M2/M3 是否仍在 + 族分布（#221）

> 目的：回答「118k 差异帧是旧 HEAD 的产物；当前 HEAD（含 gameplay 全片 lag 表）的
> 差异族还剩哪些，M2/M3 是否仍在」。本卡只做一次完整复跑 + 标注，不改引擎。

## 1. 复跑配置（唯一工作目录、开表）

- HEAD：`c79e97c0`（`git rev-parse --short HEAD`）。
- 开表：`--lag-oracle tools/lag_oracle/lag-frames-full-gameplay.json`（sidecar 107 帧，gameplay+apply）。
- 输出目录：`/tmp/r221full`（整片产物；`report.json`/`report.md`/`rust.state.jsonl`/`emu-traces/`）。
- 工作目录说明：`tools/tas_replay_diff.py` 的 Mesen staging 目录**硬编码**为
  `analysis/.tas-m1-runs/<movie>-<frames>`（无 CLI 参数可改，见 `tools/tas_replay_diff.py:782-788`）。
  为满足「唯一工作目录」：跑前 `pgrep -af tas_replay_diff` 确认没有同名整片 run 在跑（本卡跑时**唯一**），
  最终产物落到 `/tmp/r221full`；Mesen 段结束后工具把
  `analysis/.tas-m1-runs/tas-lordtom-metroid-100p-120540/emu-traces/*.jsonl` 复制到 `/tmp/r221full/emu-traces/`（实测已就位，标注器直接读该路径）。

```bash
python3 tools/tas_replay_diff.py replay \
  --inputlog movies/lordtom-metroid-100p.inputlog \
  --frames 120540 --out /tmp/r221full --allow-rust-missing --timeout 3000 \
  --lag-oracle tools/lag_oracle/lag-frames-full-gameplay.json
```

- 起跑 `02:55:25` → `report.json` 落盘 `03:30:03`，wall **≈ 2,078 s（34m38s）**，exit 0。

## 2. 结果（必须落 report.json，已核）

| 指标 | 值 |
|---|---|
| 首分歧 | **f1904 `$0431` offset 49，emu `0x77`(119) / rust `0x78`(120)，4 字节** |
| diverge_frames | **118,457 / 120,540**（比较 120,330 帧；rust 缺 210 帧，前 5：`[2,4,5,6,11]`） |
| deterministic | `true` |
| report.json sha256 | `eeda4e2219ace0d7138aabfb65073d0f365ffebba6b3be256686278138454026` |
| rust.state.jsonl sha256 | `1ddeb40252a841584e7aa9e67c7667b6910c63579cf69d00eef5e5f046526868` |
| L1 `gates/cli.py trace` | **TOLERATED**（既有账 `l3-samus-move3-oracle-determinism` 1 失败×1 登记，26 用例 1 失败 2 容忍，本次未新增） |

对照 #208（同一 binary/同一表、同一 movie 的整片）：首分歧同为 f1904 `$0431` 4 B、diverge 118,457、
report/rust sha 也相同 ⇒ **当前 HEAD 的整片结果与 #208 逐比特一致**（HEAD 之后只加了本卡工具，未动引擎）。

## 3. 族分布（`tools/tas_cluster_label.py`，同一份产物）

```
diverge_frames=118457 episodes=59 families=29
F1 27287 0x401 20 eps=6 M1   F2 27151 0x400 23 eps=3 M4
F3 18020 0x400 17 eps=2 M4   F4  8931 0x401 15 eps=7 M4
F5  8718 0x400 21 eps=4 M4   F6  5552 0x400 14 eps=2 M4
F7  3314 0x400 22 eps=2 M4   F8  3060 0x401 12 eps=3 M4
F9  2795 0x400 28 eps=4 M4   F10 2089 0x400 30 eps=2 M4
top10 frames=106917 (90.26%)
blocks: M1=29457(24.87%)  M2=0(0.00%)  M3=634(0.54%)  M4=88366(74.60%)
```

首分歧所在的族：`$0431` 4 B，261 帧，起点 f1904（M4）。

> 口径说明：JSONL 的 `block` 字段按**族**判定（与本节统计同口径）；逐帧仍给当帧自己的 `addr/nbytes`。
> 本节初稿曾附「逐帧 block 按帧签名」的文件，与族统计出现 M2=852 vs 0 的不一致（29 B 出现在以 28 B/30 B 开头的族内部），
> 已在 #221 内把标注器 1 行改成族判定并重算，两处口径现在一致。

## 4. 回答：M2/M3 是否仍在

| 块 | #209（旧 HEAD，118,328 帧） | 本卡（当前 HEAD，118,457 帧） | 结论 |
|---|---|---|---|
| **M2**（`$0400` 29 B，死亡/标题页翻转） | 17,465 帧（14.76%，1 个 episode f4988–22452） | **0 帧** | **已不存在** |
| **M3**（`$0400` 26 B，密码后重建） | 21,820 帧（18.44%，4 个 episode） | **634 帧（0.54%）**，2 个 episode：起点 f83,551 与 f101,600 | **仍在，但缩到原来 2.9%** |
| M1（`$0401` 18/20/21/22 B） | 41,325（34.92%） | 29,457（24.87%）：20 B 27,287（6 eps）、18 B 1,975（1 ep）、21 B 195（1 ep）；**22 B 族（旧 F6 5,634 帧）已消失** | 仍在，结构变了 |
| M4（其余） | 37,718（31.88%） | 88,366（74.60%） | 占比上升（M2/M3 消失后差异集中到房间/滚屏族） |
| family / episode | 42 / 232 | **29 / 59** | 明显收敛 |

- 差异帧总数基本不变（118,328 → 118,457，+129 = 首分歧从 f1861 后移到 f1904 带来的相位重排）。
- **M2 消失、M3 基本消失、M1 的 22 B 族消失**，三者都与「旧 HEAD 的 f1861 8 B 族 + 后续标题/重建相位差」同源的变化相符；
  这是 B 级归因（族数/签名对比），不是逐帧根因证明。
- 剩余主力变成 `$0400` 23 B（27,151）、`$0400` 17 B（18,020）、`$0401` 15 B（8,931）等中后期房间族 ⇒
  下一批修复优先级应从「M1/M3 共享根因」转向「M4 按房间/签名单族拆」（#209 §5 的 P3/P4）。

## 5. 边界

- 只比较 `$0400-$04FF`；`rust_missing` 帧不比较。
- 族号按本轮帧数重排（跨轮比较用 `(首差, 字节数, 块)`，不是编号）。
- 本卡不改引擎、不改表；`report.md`/`report.json` 在 `/tmp/r221full`（可再生）。
