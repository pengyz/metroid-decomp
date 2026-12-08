# L4 参考代际统一重采（gen4，FCEUX-wine）

> 任务：`#452`（`tsk_01M9BA5VSFX5HPT8SHJD64`）。写面：`cases/`、`tools/`、`shots_fceux/`、
> `analysis/verify/452/`、本文件；`crates/` 零改动。
> 结论：**重新采集确实换了参考代（74/172 格像素变了），但不改变 L4 判定**——150 格 diff 不是参考漂移，
> 而是 Rust 侧与 oracle 的内容差异；`gates/cli.py l4` 在现树仍然 FAIL，且原因是它的 emu 腿仍是
> Mesen（已退役），不是参考图。详见 §4/§5。

## 1. 采集方法（oracle 侧，非 Rust 出图）

- oracle：FCEUX 2.2.3（`6d5129bbf0e71fed54347583c024a04d671ebcbbd8bd52e5ab7b7d74beac013d`），
  Wine 路径 `/tmp/fceuxwin/fceux.exe`；
- 逐 case 全量重采（不挑格），每个 case `--double-run`（两遍逐格 sha 必须相等，否则 exit 2）：

```bash
mkdir -p shots_fceux/gen4
for c in cases/*.txt; do
  python3 tools/fceux_capture.py capture --case "$c" --out shots_fceux/gen4 \
    --fceux /tmp/fceuxwin/fceux.exe --double-run
done

# 重判：显式 --out（不带的话旧版会回写 gen1/matrix.json；已修好默认=<ref-dir>/matrix.json）
python3 tools/l4_fceux_judge.py --ref-dir shots_fceux/gen4 --out shots_fceux/gen4/matrix.json
```

产物：`shots_fceux/gen4/` 下 **172 张 png + 21 份 `*.l4prov.json`**（schema=3，含 oracle/ROM/case/schedule
sha 与逐格 png sha），另 `matrix.json`（重判结果）与 `SHA256SUMS`。采集失败 0。

## 2. 代际差异（gen1 → gen4）

以文件名与 sha 对齐（gen1 与 gen4 都是 172 张）：

| 项 | 值 |
|---|---|
| 同名同 sha | 98 / 172 |
| 同名不同 sha | **74 / 172** |

⇒ 参考代确实换了（不是把旧图换个目录）。

## 3. 重判读数（`tools/l4_fceux_judge.py --ref-dir shots_fceux/gen4`）

matrix 现在是 `schema=l4-fceux-gen4 / generation=gen4`（judge 新增 `--generation`，默认取 ref-dir 目录名）。

| 时点 | cells | match | diff | blocked |
|---|---|---|---|---|
| gen1（旧参考） | 172 | 22 | 150 | 0 |
| gen4 采集时点（01:40:25 的 matrix，当时 `shots_rust/` 仍是更早一版） | 172 | 22 | 150 | 0 |
| **gen4 当前 HEAD 复跑（以本文件提交树为准）** | 172 | **21** | **151** | **0** |

唯一翻转格：`case-password-justin f1197 last-dark`——采集时点 matrix 记 match/0px，当前判定 diff/10127px；
对应 Rust 截图 `shots_rust/case-password-justin_f01197_last-dark.png`
sha256 `b6e06144986924cfbde5331fc965af60587e595540f19cf4221f1515ade44b56`（mtime 01:39:22），
说明采集时 matrix 比该截图更早。**以本树 21/151/0 为准**；两个数都指向同一结论（150+ 格 diff 不是参考漂移）。

## 4. 为什么「换参考」不改变 diff（证据链）

- 74 格参考像素确实变了，但判定用的是**共同可见窗 + 调色板最近邻**（256×224 裁 Rust 行 8..231）；
  参考换代后这些格仍与 Rust 帧不等 ⇒ 差异来自 Rust 侧内容（相位/输入/渲染），不是参考管线。
- 同批 case 的 Rust 截图来自 `shots_rust/`（当前树，上述 sha 可核）；换参考世代只让 1 格翻转（密码屏 last-dark），其余 171 格稳定。
- 结论：**要提升 match，杠杆在 Rust 侧或场景输入，不在参考图**。参考重采的价值是「消除代际不确定性」，
  不是提高通过率。

## 5. `gates/cli.py l4` 的现树读数（卡面第 3 条要求）

```
python3 gates/cli.py l4
[FAIL] l4  L4 逐采集点 ratchet 回退 47 处（match 集合只增不减 + blocked 只减不增）
       用例 21 · 分母 172（blocked 22 计分母不计 pass）｜ match 148 diff 2 blocked 22
```

- 这个 FAIL **不是** gen4 引入的：`gates/l4` 走 `tools/l4_diff_run.py run-all`，其 emu 腿是
  `tools/scenario_run.py`（Mesen，已退役）；现树该腿拿不到基线，`case-elev-norf-room-load/*` 等
  47 格由 match 变 blocked，触发 ratchet 回退。
- 参考代与这条腿无关：`l4_diff_run.py` 不读 `shots_fceux/`。把 emu 腿切成 FCEUX 属于工具改造
  （#450/#451 的范畴），本卡按范围不做、不调 ratchet、不加白名单。

## 6. 回归与边界

- `python3 gates/cli.py check`：**PASS25 / FAIL0 / SKIP3 / TOLERATED1**（tests 1421）。
- `crates/` 零改动；容差、`gates/visual_whitelist.json`、ratchet 基线一律未改。
- 参考来源全为 FCEUX-wine；未使用任何 Rust 自身出图作为参考（逐格 l4prov 可查 oracle=fceux-2.2.3）。

## 7. 建议（交 PMO 裁）

1. 保留 `shots_fceux/gen4/` 作为现世代参考；
2. `gates/cli.py l4` 的判定要生效，必须先有「emu 腿切 FCEUX」的改造卡（#450/#451），否则该门对现树恒 FAIL；
3. 150 格 diff 的下一步应转向逐格归因（相位/hash 或场景输入），而不是继续重采参考。
