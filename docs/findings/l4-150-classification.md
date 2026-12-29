# L4 150 格逐格归因：代际 / 采集相位 / 真逻辑

> 交付：#429。分母是 `shots_fceux/gen1/matrix.json`（FCEUX 2.2.3 gen1 参考，172 cells / 22 match / 150 diff / 0 blocked），对照当前 Rust `shots_rust/` 同帧。
> 逐格表：`analysis/verify/430/cells.csv`（150 行，`cell,verdict,evidence,ref_sha256,rust_sha256,capture_frame,...`）。
> 本文只写该 md；`crates/`、`shots*/` 零改动。

## 0. 结论（150 = 12 + 132 + 5 + 1）

| verdict | 数量 | 含义 |
|---|---:|---|
| `generation`（生成代际差） | **12** | 参考图是 FCEUX 内置调色板/LUT 与 Rust `NES_PALETTE` 的版本差；几何/字符/位置一致，颜色对可逐对还原，不是逻辑错 |
| `collection_phase`（采集相位） | **132** | 参考与 Rust 差 1 帧（FC 奇偶/启动输入/淡入/HUD 帧），像素差可由相位解释 |
| `logic`（真逻辑差） | **5** | 5 格缩到 2 个根因：电梯换区 2、密码输入/出生 3 |
| `undetermined`（未定） | **1** | morphball f1760：旧参考输入 bug 已修但差异未闭合，根因证据不足，按约定不硬归 logic |
| 合计 | **150** | 与矩阵 22+150=172 一致 |

与 #385 的差异（本卡按后续已验收证据重判，不沿用旧标签）：
- #385：phase**131** / palette**12** / true**7**。
- 本卡：phase**132**（+f1430，依据 #407：FCEUX `$2D` f1429=107 奇/f1430=108 偶，参考 gen1 f1430 == Rust f1429 **0px**、f1431 也0px，参考晚 1 帧）；logic**5**（−f1430）；undetermined**1**（−morphball f1760，依据 #406：gen1 小写 `a` 已修为 gen2，但 f1760 仍约22361px，根因未闭合）；palette 12 保持为 `generation`。所以 150 的分解从 `131+12+7` 变为 `132+12+5+1`。

## 1. 生成代际 12 格（参考 PNG sha + 采集帧）

全部 12 格在 `shots_fceux/gen1`，参考 oracle=`fceux-2.2.3`（gen1 的 `l4prov.json`），采集帧=下列 `frame`，参考 PNG 的 sha256 如下（同帧 `shots_rust/` 为当前 HEAD 渲染）：

| case | frame | tag | 参考 PNG sha256 | diff px |
|---|---:|---|---|---:|
| case-leftwalk-probe | 1090 | `left-180` | `c8950fa7a14e5ae5359fac6a83b3fa29a73790ff197ff0d6c8e8f39e2a093ec8` | 4749 |
| case-leftwalk-probe2 | 1090 | `l180` | `c8950fa7a14e5ae5359fac6a83b3fa29a73790ff197ff0d6c8e8f39e2a093ec8` | 4749 |
| case-leftwalk-probe2 | 1290 | `l380` | `e71e9963510e0d866d093f0834c6fdde585776f8cdfff2761064ff785eb11f0a` | 4749 |
| case-leftwalk-probe2 | 1490 | `l580` | `c34175b998eace6794a121437e4cce548d1855d7a15124ce4e7edcb5a6d64a70` | 4749 |
| case-mechanism-door-negative | 470 | `approach` | `60616ba5de71651b9346f7eedbb72d833e79af4aafc31f3c176e4e1024489310` | 26 |
| case-mechanism-door-negative | 481 | `door-trigger` | `60616ba5de71651b9346f7eedbb72d833e79af4aafc31f3c176e4e1024489310` | 26 |
| case-mechanism-door-negative | 600 | `end` | `eef69ca1f4710a9124424a854f42e6fcfe74828d54e7cf2d852d45da9687d7f2` | 10054 |
| case-password-justin | 530 | `pwd-screen` | `c3b2ceae4e2ba24887a19ee8ccb3d2c8dcd1f4b260b5933d3f08f8f01b53b636` | 36 |
| case-password-justin | 850 | `mid-2` | `a70bb9b7841ee679bee7d93c5f9d69f73a8212431928f2b603e711bfd53c8d94` | 36 |
| case-walkfcprobe | 1090 | `l180` | `c8950fa7a14e5ae5359fac6a83b3fa29a73790ff197ff0d6c8e8f39e2a093ec8` | 4749 |
| case-walkfcprobe | 1290 | `l380` | `e71e9963510e0d866d093f0834c6fdde585776f8cdfff2761064ff785eb11f0a` | 4749 |
| case-walkfcprobe | 1490 | `l580` | `c34175b998eace6794a121437e4cce548d1855d7a15124ce4e7edcb5a6d64a70` | 4749 |

**不是逻辑错的证据：**
- leftwalk/walkfc 7 格：同一房间、同一 Samus 坐标；差异的 **4622/4749=97.3%** 是单一颜色对 `(100,176,255) → (146,144,255)`，剩余 ±31px 是同一对的反向计数；几何不变。
- door-negative f470/481：26px 全为 `(192,223,255) → (173,173,173)`；f600：logo 大色块 `(146,144,255) → (136,216,0)` 6002px（+ 188,190,0→207,239,150 2163px）；都是调色板索引映射。
- password f530/850：36px 全为 `(92,228,48) → (0,0,0)`；#362 的 `cells8_palette.csv` 判为 **pure_index**（F42→M63），不是字符内容差。
- 参考侧是 FCEUX **builtin default palette**（`palettes.h`/`palette.cpp`，`fcpalette_count=0`、capture 无 `-palette`）；Rust 是 `render_data.rs` 的 canonical 64 色表。两表在索引 0–63 有 54 项 RGB 不同（#358），这些格就是表差，不是 CPU/PPU/对象逻辑。
- 可复跑：`analysis/verify/430/generation_refs.csv` 12 行含完整 sha、frame、file；`python3 analysis/verify/430/classify.py` 重算。

## 2. 采集相位 132 格

构成：
- **121 格** = `#337 l4_fc_sensitivity.csv` 的 `newly_diff=True`（FC 相位敏感；首 GameEngine FC 改变会翻转的格）。
- **6 格** = 启动/输入接受相位（#348）：`case-mechanism-input-conflict` f662/670/672/674/700（参考仍是 title，Rust 已进 gameplay）+ `case-mechanism-door-transition` f600（同）。
- **2 格** = password f1190/f1191（参考密码屏为空、Rust 已画 UI；#348 的暗窗/绘制相位）。
- **2 格** = morphball f476 + morphball-tail f476（只差 HUD 行 25–39；#348）。
- **1 格** = password f1430（#407：参考晚 1 帧；f1429 奇/f1430 偶，参考 f1430 与 Rust f1429 0px）。
合计 121+6+2+2+1=132。

逐格 `evidence` 都写入 `cells.csv`；相位格不写「真逻辑」，也不把像素差当行为差。

## 3. 真逻辑 5 格（最小集合）

| cell | 现象 | ROM 证据 | Rust 落点 |
|---|---|---|---|
| `case-elev-norf-room-load` f1300 | 参考 Brinstar 双雕像房/HUD EN14，Rust Norfair 房/HUD EN22；同帧 14062px | `07:D7B3 UpdateElevator`（prg7_engine.asm:4806）、`07:CA23 SwitchBank`（:2263） | `crates/legacy-core/src/world/elevator.rs:92 update_elevator`；换区后的房间/电梯状态未对齐 |
| `case-elev-norfair-transition` f1300 | 同上（两个 case 同一帧同图） | 同上 | 同上 |
| `case-password-justin` f700 | 参考 `JUST`（4字符），Rust `JUSTO`+光标；71px 是黑底上的红/绿字符 | `00:9147 EnterPassword`（prg0_title.asm:2421） | `crates/legacy-core/src/title/mod.rs:1585 enter_password_body`；多接受一个字符/光标相位 |
| `case-password-justin` f1100 | 参考 `JUSTIN` 已满，Rust 多字符；90px | 同上 | 同上 |
| `case-password-justin` f2390 | 参考出生房/位置与 Rust 不同；248px（行119–126） | `00:92D4 InitializeGame`（:2704）、`00:8D12 LoadPasswordData`（:1843）、`RestartYPosTbl $9325` | `crates/legacy-core/src/title/bridge.rs:675 initialize_game`、`:736 load_password_data`、`:701 RestartYPosTbl`；出生坐标/房间状态 |

5 格只归到 **2 个根因族**：电梯换区状态（2 格同因）、密码字符/出生状态（3 格）。

## 4. 未定 1 格

`case-morphball-probe` f1760，22363px：
- gen1 的 `case-morphball-probe.capture.lua` 有 169 个小写 `a=true`，FCEUX Lua 只认大写，A 输入被丢（#406）。
- gen2 修正后重采，输入确为 `A=true`，但 f1760 与 Rust 的差异仍约22361px（#406），且 #351 的输入修正只闭合了 f1590 起的路线起点，未证明 f1760 房间/相机/物理哪一层。
- 因此按卡面「证据不足标未定」，不把它算进 logic；要归因需要另卡按 gen2 参考做 f1760 的 ScrollX/OAM/物理逐帧对照。

## 5. 方法与复跑

```sh
cd /home/peng/workspace/metroid-decomp
python3 analysis/verify/430/classify.py
# 150 cells; generation12 + collection_phase132 + logic5 + undetermined1
sha256sum analysis/verify/430/cells.csv analysis/verify/430/summary.json
# cells  be9c39c5df090b04006363a420711d7d66f20130070bc34a44b7a560e769d89a
# summary dfdffb48bd3e899f8bd4a931679446209df3501cc4acdd1f831dfdc5cb7375be
gates/cli.py check
```

`classify.py` 的输入：`shots_fceux/gen1/matrix.json`（sha `ef7059dc…1720`）、`analysis/verify/385/cells_all.csv`（150 行的像素/bbox/颜色对）、`analysis/verify/337/l4_fc_sensitivity.csv`（121 个 FC 敏感）、`analysis/verify/362/cells8_palette.csv`（palette 子集）。输出 `cells.csv` 的 `verdict` 只能是 `generation / collection_phase / logic / undetermined`，且 `capture_frame` 与参考矩阵 frame 相同。

## 6. 边界

- 只对 **FCEUX gen1 + 当前 Rust 截图** 的 150 格负责；不声称 gen2/gen3 的差异分布相同。
- 「generation」只覆盖**参考调色板/LUT 代际**，不包含 ROM/游戏逻辑语义；不修改参考图、不重录、不放宽 judge 阈值。
- 「collection_phase」是按已验收卡（#337/#348/#407）的相位结论归并，不重新证明每个像素；证据指针在各行 `evidence`。
- 「undetermined」是显式空位，不是逻辑差；不把未定计入 logic 分母。
- `crates/` 零改动；`shots_fceux/`、`shots_rust/` 只读。

## 7. 证据索引

| 文件 | 内容 | sha256 |
|---|---|---|
| `analysis/verify/430/classify.py` | 150 格判定脚本 | 见执行 |
| `analysis/verify/430/cells.csv` | 150 行 `cell,verdict,evidence,ref_sha256,rust_sha256,capture_frame` | `be9c39c5…d89a` |
| `analysis/verify/430/summary.json` | 各类计数与矩阵 sha | `dfdffb48…75be` |
| `analysis/verify/430/generation_refs.csv` | 12 格参考 PNG sha/采集帧 | 同 cells 子集 |
| `analysis/verify/385/cells_all.csv` | 旧 150 格像素/bbox/颜色对 | #385 证据 |
| `analysis/verify/337/l4_fc_sensitivity.csv` | 121 FC 敏感 | #337 证据 |
| `analysis/verify/362/cells8_palette.csv` | palette 子集 | #362 证据 |
