# FCEUX 调色板口径：64 索引 LUT 与 #348 的 8 个差异格（#358）

> 结论先行：**这不是「哪个 LUT 更真」的问题，而是两套都合法的硬件调色板。**
> FCEUX 2.2.3 默认表与 Mesen/canonical 表 64 项中 **54 项不同**；FCEUX 参考图与
> Rust(`NES_PALETTE`) 图的颜色都逐项精确落在各自表上，没有 gamma/滤镜。
> `l4_fceux_judge.py` 已做「按 Rust 颜色集合最近邻 remap」，LUT 本身**不应再造成 diff**；
> #348 剩下的 8 格是 remap 后的**索引/槽位/图形**残差，不是 LUT 值差。

## 0. 证据级别

| 结论 | 级别 | 证据 |
|---|---|---|
| FCEUX 默认 64 项表 | A | `analysis/fceux223/fceux-fceux-2.2.3/trunk/src/palettes/palettes.h:39-104` |
| Mesen/canonical 64 项表 | A（表）/B（逐项渲染） | `crates/game-data/src/render/render_data.rs:7-15`；Mesen 参考 40/64 项实测命中 |
| FCEUX 参考像素逐项命中 FCEUX 表 | A | #345 8 格 + gen1 全参考 33 个唯一颜色全在表内 |
| 8 格不是 LUT 值差 | A（remap 后残差） | `analysis/verify/358/cells8.json` |

## 1. 全 64 索引并排表

- `analysis/verify/358/lut64.csv`：`index,fceux_rgb,mesen_rgb,same`，64 行。
- **相同 10 项**：`13,14,15,29,30,31,46,47,62,63`（都是黑或近黑）。
- **不同 54 项**：最典型
  - F0 `(116,116,116)` vs M0 `(102,102,102)`
  - F17 `(0,112,236)` vs M17 `(21,95,217)`
  - F48 `(252,252,252)` vs M48 `(255,254,255)`
  - F42 `(76,220,72)` vs M42 `(92,228,48)`

FCEUX 表不是简单 RGB565：源码用 `value<<2` 展开（`0x1D<<2=116`）。Mesen/canonical 表是
Rust 渲染实际使用的 64 项常量。

**Mesen 实测覆盖**：`analysis/verify/358/coverage.json` 对 `shots/` 300 张 Mesen 参考
取唯一颜色，40/64 项精确命中 canonical 表；另有 2 个复合色 `(0,55,30)`、`(0,80,45)`
（淡入/混合帧的中间色，不属于 64 项硬件表）。未覆盖的 24 项只能由 canonical 常量给出，
这是本卡的 B 级边界，不冒充逐项实测。

## 2. 8 个 `label=palette` 格：remap 后残余

`analysis/verify/358/cells8.json`；`matrix_diff` 是 #345 矩阵的 diff，`remap_diff` 是
按 judge 的 remap 口径重算后仍不同的像素数。

| case | frame | tag | matrix diff | remap diff | 主要残差（FCEUX RGB/F索引 → Rust RGB/M索引） |
|---|---|---:|---:|---:|---|
| door-negative | 470 | approach | 26 | 26 | `(252,252,252)/F48 → (173,173,173)/M16` ×26 |
| door-negative | 481 | door-trigger | 26 | 26 | 同上 ×26 |
| password-justin | 530 | pwd-screen | 36 | 36 | `(76,220,72)/F42 → (0,0,0)/M63` ×36 |
| password-justin | 700 | mid-1 | 167 | 71 | `black/F63→(181,49,32)/M22`×42；`black→(92,228,48)/M42`×29 |
| password-justin | 850 | mid-2 | 223 | 36 | `green/F42→black/M63`×36 |
| password-justin | 950 | mid-3 | 348 | 0 | —（remap 后已无残差） |
| password-justin | 1100 | mid-4 | 399 | 90 | `black→green/M42`×45；`black→red/M22`×45 |
| password-justin | 1150 | pw-done | 369 | 0 | —（remap 后已无残差） |

注：黑在表中有多个重复索引，上表用 F63/M63 代表；这不影响「不同索引」的判断。

**判读**：
- 残差像素的 FCEUX 颜色全部精确在 FCEUX 表中，Rust 颜色全部精确在 canonical 表中；
  没有一项需要 gamma、滤镜或 alpha 解释。
- 残差是**索引不同**（如 F48 白 vs M16 灰、F42 绿 vs M63 黑），不是同一个索引在两表中值不同。
  若是 LUT 值差，judge 的 remap 后应变成0；现在不为0，说明像素落在不同的调色板槽位，
  或同一槽位上的属性/精灵选择不同。
- 因此 #348 把这 8 格统一叫「调色板口径」只是分类桶；**真正根因应归「调色板索引/槽位」**，
  不是 LUT。password 的 `f950/f1150` remap 后已是0，说明 #345 矩阵的 348/369 含比较口径差。

## 3. 权威口径与 judge 建议

- 没有跨模拟器唯一的「真 RGB」：FCEUX 默认表和 Mesen/canonical 表都是合法 NES 调色板
  （FCEUX 源码默认 vs Mesen 默认），差 54 项是官方表不同，不是 bug。
- 游戏对拍应以**调色板索引**为权威（`$3F00` 的 6 位值），RGB 只是查表结果。若只比 RGB，
  应固定一张 canonical 表并 remap，judge 已这样做。
- **不建议**为了让这 8 格变绿而放宽阈值/白名单：它们是索引/槽位差，放宽会掩盖真的
  调色板错配。预期 match 不变（**当前 22/172**；#348 当时的矩阵是 19/172）；若强行把「所有颜色差」都忽略，
  最多到 30/172（22+8），但那是错误口径，不应采用。
- 最小建议（不改 judge 行为）：在 `l4_fceux_judge.py` 的 JSON 输出里增加每格
  `palette_pairs`（F 索引→M 索引的像素计数），便于把「LUT 差」与「索引差」分开；
  判据本身不改。另一个可选口径是先把两侧都量化到 canonical 索引再比，但这会让
  `$3F00` 选错槽的真 bug 也变绿，风险更大，不推荐。

## 4. 复跑

```bash
cd /home/peng/workspace/metroid-decomp
python3 analysis/verify/358/palette_audit.py
# -> lut64.csv / cells8.json / coverage.json
```

## 5. 边界

- Mesen 全 64 项没有逐项截图，只有 40 项由 `shots/` 唯一颜色命中；其余 24 项是 canonical 常量（B）。
- 8 格的槽位归属（BG 组 vs 精灵组）没有逐像素反查 `$3F00/$3F10`；本卡只判「不是 LUT 值差」。
- 不改 `tools/l4_fceux_judge.py`、不改阈值/白名单；crates/tools 零改动。
