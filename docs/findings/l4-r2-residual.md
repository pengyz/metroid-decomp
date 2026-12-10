# L4 R2 非 span 129 格逐格定性：相位 / 代际 / 真差与 #488 后预期

Status: findings（只读；`crates/`、`tools/` 零改动）
分母: `analysis/verify/455/cells-classified.csv`（151 diff = R1 14 + R2 133 + R3 3 + R4 1）

## 0. 结论（先看这里）

1. **R2 全集 133 格**；其中 **span 窗内 4 格**（f671/f672/f673/f700，均 `case-mechanism-input-conflict`），
   **非 span 子集 129 格**。129 格逐格结论见 §3。
2. **129 格全部是采集相位类，真差候选 0**：115 格是 `#337` 的 FC 反事实格，
   8 格是 `#348` 启动/输入接受相位，2 格 HUD 动画相位，2 格密码屏绘制相位，
   1 格 `#452` 一帧滞后，1 格 `#407` 参考晚一帧。
3. **代际不是这 129 格的主判据**：R1 代际 14 格不在本分母；129 格里 65 格
   gen4 参考 sha 与 gen1 不同（`ref_changed=1`），但它们在 `#430` 已按相位判据归
   `collection_phase`，本卡没有新增颜色对/几何证据推翻。
4. **#488（WorldIterStage）预期：这 129 格全部不变**。能被 #488 直接改变的是
   被排除的 4 个 span 窗格（f671/f672/f673/f700）；129 格不在 `f671–673` 或
   `f685–700` 的零更新窗内。若 129 格中任何一格在 #488 后归零，说明 #488 还改了
   全局采集相位，按 §5 判否并重开归因，不当作预期内收益。
5. **L4 读数预期**：当前 `21/151/0`。若 4 个 span 格全绿，上限 `25`；
   129 个非 span 格贡献 **0** 个新增 match。经验预期仍是 `21`（至多 22–25 只来自 span）。

## 1. 机械过滤与分母

```bash
python3 - <<'PY'
import csv
rows=[r for r in csv.DictReader(open('analysis/verify/455/cells-classified.csv'))]
r2=[r for r in rows if r['category']=='R2']
span={671,672,673,700}
print(len(r2), len([r for r in r2 if int(r['frame']) in span]), len([r for r in r2 if int(r['frame']) not in span]))
PY
# 133 4 129
```

| 面 | 格数 | 像素差合计 | 说明 |
|---|---:|---:|---|
| R2 全集 | 133 | 1,147,913 | CSV `category=="R2"` |
| span 窗内 | 4 | 93,910 | f671/f672/f673/f700；`case-mechanism-input-conflict` |
| 非 span | 129 | 1,054,003 | 本卡分母 |

span 窗定义来自 `docs/findings/tas-position-recheck.md:20`：`f671–673` 或 `f685–700`；
机械求交后只有 4 个 R2 格（f674/676/678/680 在 671–700 连续区间内但不在两个零更新窗内）。

## 2. span 窗内 4 格（本卡排除，列清）

| case | frame | tag | diff_px | gen4≠gen1 | 判据 |
|---|---:|---|---:|---:|---|
| case-mechanism-input-conflict | 671 | c671 | 23,225 | 1 | `#348` 启动/输入接受相位；零更新窗 |
| case-mechanism-input-conflict | 672 | c672 | 23,333 | 1 | `#348` 启动/输入接受相位；零更新窗 |
| case-mechanism-input-conflict | 673 | c673 | 23,432 | 1 | `#348` 启动/输入接受相位；零更新窗 |
| case-mechanism-input-conflict | 700 | end | 23,920 | 1 | `#348` 启动/输入接受相位；零更新窗 |

## 3. 129 格按子类汇总

| 子类 | 格数 | 像素差合计 | gen4≠gen1 | 判据 |
|---|---:|---:|---:|---|
| `P-FC` | 115 | 850,893 | 58 | FC/采集相位：`#337` 反事实，移动首 GameEngine FC 后该格翻转 |
| `P-BOOT` | 8 | 188,049 | 7 | 启动/输入接受相位：`#348`，参考前 673 帧仍是 title 或 f600 仍在 title |
| `P-HUD` | 2 | 694 | 0 | HUD 动画相位：`#348`，只差 HUD 行 25–39 |
| `P-PWD` | 2 | 4,126 | 0 | 密码屏绘制相位：`#348`，参考密码屏全黑/Rust 已画 UI |
| `P-1F` | 1 | 10,127 | 0 | 一帧滞后：`#452`，Rust f1196 对 gen4 f1197 = 0px |
| `P-LATE` | 1 | 114 | 0 | 参考晚一帧：`#407`，FCEUX `$2D` 奇/偶翻转 |
| **合计** | **129** | **1,054,003** | **65** | — |

### 3.1 逐格表（129 行，按 case/frame 排序）

| # | case | frame | tag | diff_px | 子类 | gen4≠gen1 | 依据 |
|---:|---|---:|---|---:|---|---:|---|
| 1 | case-001-game-start-samus-interaction | 960 | after-right | 12,613 | `P-FC` | 0 | #337: FC-phase-sensitive cell (newly_diff=True); moving first-gameengine FC flips this cell |
| 2 | case-001-game-start-samus-interaction | 1060 | after-left | 15,332 | `P-FC` | 0 | #337: FC-phase-sensitive cell (newly_diff=True); moving first-gameengine FC flips this cell |
| 3 | case-001-game-start-samus-interaction | 1125 | jump-shoot | 12,948 | `P-FC` | 1 | #337: FC-phase-sensitive cell (newly_diff=True); moving first-gameengine FC flips this cell |
| 4 | case-001-game-start-samus-interaction | 1130 | after-jump | 12,951 | `P-FC` | 1 | #337: FC-phase-sensitive cell (newly_diff=True); moving first-gameengine FC flips this cell |
| 5 | case-001-game-start-samus-interaction | 1135 | landing-early | 12,941 | `P-FC` | 1 | #337: FC-phase-sensitive cell (newly_diff=True); moving first-gameengine FC flips this cell |
| 6 | case-001-game-start-samus-interaction | 1145 | landing-settled | 12,965 | `P-FC` | 1 | #337: FC-phase-sensitive cell (newly_diff=True); moving first-gameengine FC flips this cell |
| 7 | case-001-game-start-samus-interaction | 1220 | bullet-midflight | 13,029 | `P-FC` | 1 | #337: FC-phase-sensitive cell (newly_diff=True); moving first-gameengine FC flips this cell |
| 8 | case-001-game-start-samus-interaction | 1225 | bullet-mid-2 | 13,000 | `P-FC` | 0 | #337: FC-phase-sensitive cell (newly_diff=True); moving first-gameengine FC flips this cell |
| 9 | case-001-game-start-samus-interaction | 1230 | after-shoot | 13,005 | `P-FC` | 0 | #337: FC-phase-sensitive cell (newly_diff=True); moving first-gameengine FC flips this cell |
| 10 | case-001-game-start-samus-interaction | 1235 | bullet-late | 13,024 | `P-FC` | 0 | #337: FC-phase-sensitive cell (newly_diff=True); moving first-gameengine FC flips this cell |
| 11 | case-001-game-start-samus-interaction | 1360 | combo-action | 17,466 | `P-FC` | 1 | #337: FC-phase-sensitive cell (newly_diff=True); moving first-gameengine FC flips this cell |
| 12 | case-001-game-start-samus-interaction | 1610 | end | 17,636 | `P-FC` | 1 | #337: FC-phase-sensitive cell (newly_diff=True); moving first-gameengine FC flips this cell |
| 13 | case-002-door-blue-interaction | 1080 | at-door | 7,513 | `P-FC` | 0 | #337: FC-phase-sensitive cell (newly_diff=True); moving first-gameengine FC flips this cell |
| 14 | case-002-door-blue-interaction | 1110 | bullet-out | 2,495 | `P-FC` | 1 | #337: FC-phase-sensitive cell (newly_diff=True); moving first-gameengine FC flips this cell |
| 15 | case-002-door-blue-interaction | 1160 | door-open | 2,667 | `P-FC` | 0 | #337: FC-phase-sensitive cell (newly_diff=True); moving first-gameengine FC flips this cell |
| 16 | case-002-door-blue-interaction | 1250 | door-enter | 2,243 | `P-FC` | 0 | #337: FC-phase-sensitive cell (newly_diff=True); moving first-gameengine FC flips this cell |
| 17 | case-002-door-blue-interaction | 1310 | scrolling | 2,243 | `P-FC` | 0 | #337: FC-phase-sensitive cell (newly_diff=True); moving first-gameengine FC flips this cell |
| 18 | case-002-door-blue-interaction | 1460 | neighbor-room | 2,266 | `P-FC` | 0 | #337: FC-phase-sensitive cell (newly_diff=True); moving first-gameengine FC flips this cell |
| 19 | case-002-door-blue-interaction | 1610 | end | 2,266 | `P-FC` | 0 | #337: FC-phase-sensitive cell (newly_diff=True); moving first-gameengine FC flips this cell |
| 20 | case-collide-probe | 1010 | r100 | 9,984 | `P-FC` | 0 | #337: FC-phase-sensitive cell (newly_diff=True); moving first-gameengine FC flips this cell |
| 21 | case-collide-probe | 1090 | l60 | 11,442 | `P-FC` | 1 | #337: FC-phase-sensitive cell (newly_diff=True); moving first-gameengine FC flips this cell |
| 22 | case-collide-probe | 1170 | l140 | 3,631 | `P-FC` | 0 | #337: FC-phase-sensitive cell (newly_diff=True); moving first-gameengine FC flips this cell |
| 23 | case-collide-probe | 1270 | l240 | 3,567 | `P-FC` | 0 | #337: FC-phase-sensitive cell (newly_diff=True); moving first-gameengine FC flips this cell |
| 24 | case-collide-probe | 1360 | l330 | 3,573 | `P-FC` | 0 | #337: FC-phase-sensitive cell (newly_diff=True); moving first-gameengine FC flips this cell |
| 25 | case-collide-probe | 1370 | end | 3,631 | `P-FC` | 0 | #337: FC-phase-sensitive cell (newly_diff=True); moving first-gameengine FC flips this cell |
| 26 | case-crawlprobe | 960 | after-right | 12,613 | `P-FC` | 0 | #337: FC-phase-sensitive cell (newly_diff=True); moving first-gameengine FC flips this cell |
| 27 | case-crawlprobe | 1060 | after-left | 15,332 | `P-FC` | 0 | #337: FC-phase-sensitive cell (newly_diff=True); moving first-gameengine FC flips this cell |
| 28 | case-crawlprobe | 1130 | after-jump | 12,912 | `P-FC` | 1 | #337: FC-phase-sensitive cell (newly_diff=True); moving first-gameengine FC flips this cell |
| 29 | case-crawlprobe | 1230 | after-shoot | 13,005 | `P-FC` | 0 | #337: FC-phase-sensitive cell (newly_diff=True); moving first-gameengine FC flips this cell |
| 30 | case-crawlprobe | 1370 | end | 17,351 | `P-FC` | 1 | #337: FC-phase-sensitive cell (newly_diff=True); moving first-gameengine FC flips this cell |
| 31 | case-elev-norf-room-load | 800 | intro-end | 4,263 | `P-FC` | 0 | #337: FC-phase-sensitive cell (newly_diff=True); moving first-gameengine FC flips this cell |
| 32 | case-elev-norf-room-load | 960 | armed | 4,315 | `P-FC` | 1 | #337: FC-phase-sensitive cell (newly_diff=True); moving first-gameengine FC flips this cell |
| 33 | case-elev-norf-room-load | 1040 | idle-check | 4,165 | `P-FC` | 1 | #337: FC-phase-sensitive cell (newly_diff=True); moving first-gameengine FC flips this cell |
| 34 | case-elev-norf-room-load | 1120 | activate | 3,888 | `P-FC` | 1 | #337: FC-phase-sensitive cell (newly_diff=True); moving first-gameengine FC flips this cell |
| 35 | case-elev-norf-room-load | 1200 | moving | 3,891 | `P-FC` | 0 | #337: FC-phase-sensitive cell (newly_diff=True); moving first-gameengine FC flips this cell |
| 36 | case-elev-norf-room-load | 1420 | transition | 754 | `P-FC` | 1 | #337: FC-phase-sensitive cell (newly_diff=True); moving first-gameengine FC flips this cell |
| 37 | case-elev-norf-room-load | 1560 | settle | 518 | `P-FC` | 1 | #337: FC-phase-sensitive cell (newly_diff=True); moving first-gameengine FC flips this cell |
| 38 | case-elev-norf-room-load | 1600 | end | 518 | `P-FC` | 1 | #337: FC-phase-sensitive cell (newly_diff=True); moving first-gameengine FC flips this cell |
| 39 | case-elev-norf-room-load | 1620 | load | 518 | `P-FC` | 1 | #337: FC-phase-sensitive cell (newly_diff=True); moving first-gameengine FC flips this cell |
| 40 | case-elev-norf-room-load | 1700 | done | 518 | `P-FC` | 1 | #337: FC-phase-sensitive cell (newly_diff=True); moving first-gameengine FC flips this cell |
| 41 | case-elev-norfair-transition | 800 | intro-end | 4,263 | `P-FC` | 0 | #337: FC-phase-sensitive cell (newly_diff=True); moving first-gameengine FC flips this cell |
| 42 | case-elev-norfair-transition | 960 | armed | 4,315 | `P-FC` | 1 | #337: FC-phase-sensitive cell (newly_diff=True); moving first-gameengine FC flips this cell |
| 43 | case-elev-norfair-transition | 1040 | idle-check | 4,165 | `P-FC` | 1 | #337: FC-phase-sensitive cell (newly_diff=True); moving first-gameengine FC flips this cell |
| 44 | case-elev-norfair-transition | 1120 | activate | 3,888 | `P-FC` | 1 | #337: FC-phase-sensitive cell (newly_diff=True); moving first-gameengine FC flips this cell |
| 45 | case-elev-norfair-transition | 1200 | moving | 3,891 | `P-FC` | 0 | #337: FC-phase-sensitive cell (newly_diff=True); moving first-gameengine FC flips this cell |
| 46 | case-elev-norfair-transition | 1420 | transition | 754 | `P-FC` | 1 | #337: FC-phase-sensitive cell (newly_diff=True); moving first-gameengine FC flips this cell |
| 47 | case-elev-norfair-transition | 1560 | settle | 518 | `P-FC` | 1 | #337: FC-phase-sensitive cell (newly_diff=True); moving first-gameengine FC flips this cell |
| 48 | case-elev-norfair-transition | 1600 | end | 518 | `P-FC` | 1 | #337: FC-phase-sensitive cell (newly_diff=True); moving first-gameengine FC flips this cell |
| 49 | case-jumpledge-probe | 1010 | walk-mid | 9,984 | `P-FC` | 0 | #337: FC-phase-sensitive cell (newly_diff=True); moving first-gameengine FC flips this cell |
| 50 | case-jumpledge-probe | 1150 | pre-jump | 7,479 | `P-FC` | 0 | #337: FC-phase-sensitive cell (newly_diff=True); moving first-gameengine FC flips this cell |
| 51 | case-jumpledge-probe | 1165 | takeoff | 7,545 | `P-FC` | 1 | #337: FC-phase-sensitive cell (newly_diff=True); moving first-gameengine FC flips this cell |
| 52 | case-jumpledge-probe | 1190 | rise | 7,629 | `P-FC` | 1 | #337: FC-phase-sensitive cell (newly_diff=True); moving first-gameengine FC flips this cell |
| 53 | case-jumpledge-probe | 1215 | peak | 7,042 | `P-FC` | 1 | #337: FC-phase-sensitive cell (newly_diff=True); moving first-gameengine FC flips this cell |
| 54 | case-jumpledge-probe | 1240 | land | 7,502 | `P-FC` | 1 | #337: FC-phase-sensitive cell (newly_diff=True); moving first-gameengine FC flips this cell |
| 55 | case-jumpledge-probe | 1260 | land-settled | 2,454 | `P-FC` | 1 | #337: FC-phase-sensitive cell (newly_diff=True); moving first-gameengine FC flips this cell |
| 56 | case-killenemy-probe | 1020 | at-enemy | 9,899 | `P-FC` | 0 | #337: FC-phase-sensitive cell (newly_diff=True); moving first-gameengine FC flips this cell |
| 57 | case-killenemy-probe | 1050 | hit-1 | 3,076 | `P-FC` | 1 | #337: FC-phase-sensitive cell (newly_diff=True); moving first-gameengine FC flips this cell |
| 58 | case-killenemy-probe | 1080 | hit-2 | 3,052 | `P-FC` | 1 | #337: FC-phase-sensitive cell (newly_diff=True); moving first-gameengine FC flips this cell |
| 59 | case-killenemy-probe | 1110 | dying | 3,052 | `P-FC` | 1 | #337: FC-phase-sensitive cell (newly_diff=True); moving first-gameengine FC flips this cell |
| 60 | case-killenemy-probe | 1160 | dead | 2,982 | `P-FC` | 0 | #337: FC-phase-sensitive cell (newly_diff=True); moving first-gameengine FC flips this cell |
| 61 | case-killenemy-probe | 1260 | after | 3,013 | `P-FC` | 0 | #337: FC-phase-sensitive cell (newly_diff=True); moving first-gameengine FC flips this cell |
| 62 | case-leftwalk-probe | 990 | left-80 | 15,863 | `P-FC` | 0 | #337: FC-phase-sensitive cell (newly_diff=True); moving first-gameengine FC flips this cell |
| 63 | case-leftwalk-probe | 1190 | left-280 | 4,748 | `P-FC` | 0 | #337: FC-phase-sensitive cell (newly_diff=True); moving first-gameengine FC flips this cell |
| 64 | case-leftwalk-probe | 1260 | left-350 | 4,746 | `P-FC` | 0 | #337: FC-phase-sensitive cell (newly_diff=True); moving first-gameengine FC flips this cell |
| 65 | case-leftwalk-probe | 1270 | end | 4,746 | `P-FC` | 0 | #337: FC-phase-sensitive cell (newly_diff=True); moving first-gameengine FC flips this cell |
| 66 | case-leftwalk-probe2 | 1690 | l780 | 4,748 | `P-FC` | 0 | #337: FC-phase-sensitive cell (newly_diff=True); moving first-gameengine FC flips this cell |
| 67 | case-leftwalk-probe2 | 1860 | l950 | 4,748 | `P-FC` | 0 | #337: FC-phase-sensitive cell (newly_diff=True); moving first-gameengine FC flips this cell |
| 68 | case-leftwalk-probe2 | 1870 | end | 4,746 | `P-FC` | 0 | #337: FC-phase-sensitive cell (newly_diff=True); moving first-gameengine FC flips this cell |
| 69 | case-mechanism-door-transition | 470 | approach | 21,575 | `P-FC` | 0 | #337: FC-phase-sensitive cell (newly_diff=True); moving first-gameengine FC flips this cell |
| 70 | case-mechanism-door-transition | 481 | door-trigger | 21,604 | `P-FC` | 0 | #337: FC-phase-sensitive cell (newly_diff=True); moving first-gameengine FC flips this cell |
| 71 | case-mechanism-door-transition | 486 | load-chain | 21,688 | `P-FC` | 0 | #337: FC-phase-sensitive cell (newly_diff=True); moving first-gameengine FC flips this cell |
| 72 | case-mechanism-door-transition | 500 | transition | 22,411 | `P-FC` | 0 | #337: FC-phase-sensitive cell (newly_diff=True); moving first-gameengine FC flips this cell |
| 73 | case-mechanism-door-transition | 560 | in-room | 22,740 | `P-FC` | 0 | #337: FC-phase-sensitive cell (newly_diff=True); moving first-gameengine FC flips this cell |
| 74 | case-mechanism-door-transition | 600 | end | 24,144 | `P-BOOT` | 0 | #348: ref gen1 is still title at f600 while Rust is gameplay; boot/input phase |
| 75 | case-mechanism-input-conflict | 661 | pre-conflict | 23,249 | `P-BOOT` | 1 | #348: ref gen1 first 673 frames are title, Rust accepted START early; input schedule START at f8/f17; boot/inp |
| 76 | case-mechanism-input-conflict | 662 | first-rl | 23,197 | `P-BOOT` | 1 | #348: ref gen1 first 673 frames are title, Rust accepted START early; input schedule START at f8/f17; boot/inp |
| 77 | case-mechanism-input-conflict | 670 | rl-plus-b | 23,222 | `P-BOOT` | 1 | #348: ref gen1 first 673 frames are title, Rust accepted START early; input schedule START at f8/f17; boot/inp |
| 78 | case-mechanism-input-conflict | 674 | c674 | 23,427 | `P-BOOT` | 1 | #348: ref gen1 first 673 frames are title, Rust accepted START early; input schedule START at f8/f17; boot/inp |
| 79 | case-mechanism-input-conflict | 676 | c676 | 23,423 | `P-BOOT` | 1 | #348: ref gen1 first 673 frames are title, Rust accepted START early; input schedule START at f8/f17; boot/inp |
| 80 | case-mechanism-input-conflict | 678 | c678 | 23,593 | `P-BOOT` | 1 | #348: ref gen1 first 673 frames are title, Rust accepted START early; input schedule START at f8/f17; boot/inp |
| 81 | case-mechanism-input-conflict | 680 | after-conflict | 23,794 | `P-BOOT` | 1 | #348: ref gen1 first 673 frames are title, Rust accepted START early; input schedule START at f8/f17; boot/inp |
| 82 | case-mechanism-morphball | 476 | pre | 347 | `P-HUD` | 0 | #348: only HUD rows 25-39 differ; animation/HUD phase |
| 83 | case-mechanism-morphball | 570 | ball-exit | 4,138 | `P-FC` | 1 | #337: FC-phase-sensitive cell (newly_diff=True); moving first-gameengine FC flips this cell |
| 84 | case-mechanism-morphball | 588 | tail588 | 3,912 | `P-FC` | 1 | #337: FC-phase-sensitive cell (newly_diff=True); moving first-gameengine FC flips this cell |
| 85 | case-mechanism-morphball | 600 | end | 3,917 | `P-FC` | 1 | #337: FC-phase-sensitive cell (newly_diff=True); moving first-gameengine FC flips this cell |
| 86 | case-morphball-probe | 1588 | wall-takeoff | 4,748 | `P-FC` | 0 | #337: FC-phase-sensitive cell (newly_diff=True); moving first-gameengine FC flips this cell |
| 87 | case-morphball-probe | 1594 | wall-rise0a | 5,014 | `P-FC` | 1 | #337: FC-phase-sensitive cell (newly_diff=True); moving first-gameengine FC flips this cell |
| 88 | case-morphball-probe | 1600 | wall-rise1 | 4,999 | `P-FC` | 1 | #337: FC-phase-sensitive cell (newly_diff=True); moving first-gameengine FC flips this cell |
| 89 | case-morphball-probe | 1606 | wall-rise1b | 4,992 | `P-FC` | 1 | #337: FC-phase-sensitive cell (newly_diff=True); moving first-gameengine FC flips this cell |
| 90 | case-morphball-probe | 1612 | wall-rise2 | 4,956 | `P-FC` | 1 | #337: FC-phase-sensitive cell (newly_diff=True); moving first-gameengine FC flips this cell |
| 91 | case-morphball-probe | 1618 | wall-rise2b | 4,929 | `P-FC` | 1 | #337: FC-phase-sensitive cell (newly_diff=True); moving first-gameengine FC flips this cell |
| 92 | case-morphball-probe | 1624 | wall-top | 14,364 | `P-FC` | 1 | #337: FC-phase-sensitive cell (newly_diff=True); moving first-gameengine FC flips this cell |
| 93 | case-morphball-probe | 1630 | wall-overa | 14,366 | `P-FC` | 1 | #337: FC-phase-sensitive cell (newly_diff=True); moving first-gameengine FC flips this cell |
| 94 | case-morphball-probe | 1636 | wall-over | 15,966 | `P-FC` | 1 | #337: FC-phase-sensitive cell (newly_diff=True); moving first-gameengine FC flips this cell |
| 95 | case-morphball-probe | 1642 | wall-overb | 5,036 | `P-FC` | 1 | #337: FC-phase-sensitive cell (newly_diff=True); moving first-gameengine FC flips this cell |
| 96 | case-morphball-probe | 1648 | pit-land | 4,765 | `P-FC` | 1 | #337: FC-phase-sensitive cell (newly_diff=True); moving first-gameengine FC flips this cell |
| 97 | case-morphball-probe | 1654 | pit-landb | 4,764 | `P-FC` | 1 | #337: FC-phase-sensitive cell (newly_diff=True); moving first-gameengine FC flips this cell |
| 98 | case-morphball-probe | 1660 | wall-jump | 4,764 | `P-FC` | 1 | #337: FC-phase-sensitive cell (newly_diff=True); moving first-gameengine FC flips this cell |
| 99 | case-morphball-probe | 1920 | pit-fall | 4,767 | `P-FC` | 1 | #337: FC-phase-sensitive cell (newly_diff=True); moving first-gameengine FC flips this cell |
| 100 | case-morphball-probe | 1980 | pit-jump | 5,054 | `P-FC` | 1 | #337: FC-phase-sensitive cell (newly_diff=True); moving first-gameengine FC flips this cell |
| 101 | case-morphball-probe | 2020 | ball-jump | 13,501 | `P-FC` | 1 | #337: FC-phase-sensitive cell (newly_diff=True); moving first-gameengine FC flips this cell |
| 102 | case-morphball-probe | 2080 | on-pedestal | 4,256 | `P-FC` | 1 | #337: FC-phase-sensitive cell (newly_diff=True); moving first-gameengine FC flips this cell |
| 103 | case-morphball-probe | 2110 | after-pickup | 4,256 | `P-FC` | 1 | #337: FC-phase-sensitive cell (newly_diff=True); moving first-gameengine FC flips this cell |
| 104 | case-morphball-probe | 2160 | end | 4,256 | `P-FC` | 1 | #337: FC-phase-sensitive cell (newly_diff=True); moving first-gameengine FC flips this cell |
| 105 | case-morphball-tail-probe | 476 | pre | 347 | `P-HUD` | 0 | #348: only HUD rows 25-39 differ; animation/HUD phase |
| 106 | case-morphball-tail-probe | 576 | tail576 | 3,917 | `P-FC` | 1 | #337: FC-phase-sensitive cell (newly_diff=True); moving first-gameengine FC flips this cell |
| 107 | case-morphball-tail-probe | 588 | tail588 | 3,912 | `P-FC` | 1 | #337: FC-phase-sensitive cell (newly_diff=True); moving first-gameengine FC flips this cell |
| 108 | case-morphball-tail-probe | 600 | end | 3,917 | `P-FC` | 1 | #337: FC-phase-sensitive cell (newly_diff=True); moving first-gameengine FC flips this cell |
| 109 | case-password-justin | 1190 | submit | 2,063 | `P-PWD` | 0 | #348: ref gen1 password screen is blank (0 non-black px), Rust already draws UI; capture/draw phase |
| 110 | case-password-justin | 1191 | dark-window | 2,063 | `P-PWD` | 0 | #348: ref gen1 password screen is blank (0 non-black px), Rust already draws UI; capture/draw phase |
| 111 | case-password-justin | 1197 | last-dark | 10,127 | `P-1F` | 0 | #452 唯一翻转格；相邻帧实测 Rust f1196 对 gen4 f1197 = 0px（Rust 晚1帧） |
| 112 | case-password-justin | 1430 | spawn-t4s | 114 | `P-LATE` | 0 | #407: FCEUX $2D f1429=107(odd)/f1430=108(even), ref gen1 f1430==Rust f1429 0px, ref f1431=0px (blink) => refer |
| 113 | case-scrollseam-probe | 950 | scroll-r30 | 12,371 | `P-FC` | 0 | #337: FC-phase-sensitive cell (newly_diff=True); moving first-gameengine FC flips this cell |
| 114 | case-scrollseam-probe | 980 | scroll-r60 | 12,507 | `P-FC` | 0 | #337: FC-phase-sensitive cell (newly_diff=True); moving first-gameengine FC flips this cell |
| 115 | case-scrollseam-probe | 1010 | scroll-r90 | 9,984 | `P-FC` | 0 | #337: FC-phase-sensitive cell (newly_diff=True); moving first-gameengine FC flips this cell |
| 116 | case-scrollseam-probe | 1040 | scroll-r120 | 9,135 | `P-FC` | 0 | #337: FC-phase-sensitive cell (newly_diff=True); moving first-gameengine FC flips this cell |
| 117 | case-scrollseam-probe | 1070 | scroll-r150 | 7,511 | `P-FC` | 0 | #337: FC-phase-sensitive cell (newly_diff=True); moving first-gameengine FC flips this cell |
| 118 | case-scrollseam-probe | 1100 | scroll-r180 | 7,604 | `P-FC` | 0 | #337: FC-phase-sensitive cell (newly_diff=True); moving first-gameengine FC flips this cell |
| 119 | case-scrollseam-probe | 1130 | scroll-r210 | 7,467 | `P-FC` | 0 | #337: FC-phase-sensitive cell (newly_diff=True); moving first-gameengine FC flips this cell |
| 120 | case-scrollseam-probe | 1160 | scroll-r240 | 7,480 | `P-FC` | 0 | #337: FC-phase-sensitive cell (newly_diff=True); moving first-gameengine FC flips this cell |
| 121 | case-scrollseam-probe | 1180 | scroll-end | 7,524 | `P-FC` | 0 | #337: FC-phase-sensitive cell (newly_diff=True); moving first-gameengine FC flips this cell |
| 122 | case-scrollseam-probe | 1240 | scroll-l40 | 7,276 | `P-FC` | 0 | #337: FC-phase-sensitive cell (newly_diff=True); moving first-gameengine FC flips this cell |
| 123 | case-scrollseam-probe | 1280 | scroll-l80 | 7,287 | `P-FC` | 0 | #337: FC-phase-sensitive cell (newly_diff=True); moving first-gameengine FC flips this cell |
| 124 | case-scrollseam-probe | 1320 | scroll-l120 | 7,292 | `P-FC` | 0 | #337: FC-phase-sensitive cell (newly_diff=True); moving first-gameengine FC flips this cell |
| 125 | case-scrollseam-probe | 1360 | end | 8,380 | `P-FC` | 0 | #337: FC-phase-sensitive cell (newly_diff=True); moving first-gameengine FC flips this cell |
| 126 | case-shootprobe-probe | 1270 | fire-10 | 3,479 | `P-FC` | 1 | #337: FC-phase-sensitive cell (newly_diff=True); moving first-gameengine FC flips this cell |
| 127 | case-shootprobe-probe | 1275 | fire-15 | 3,517 | `P-FC` | 0 | #337: FC-phase-sensitive cell (newly_diff=True); moving first-gameengine FC flips this cell |
| 128 | case-shootprobe-probe | 1285 | fire-25 | 3,491 | `P-FC` | 0 | #337: FC-phase-sensitive cell (newly_diff=True); moving first-gameengine FC flips this cell |
| 129 | case-walkfcprobe | 1870 | end | 4,746 | `P-FC` | 0 | #337: FC-phase-sensitive cell (newly_diff=True); moving first-gameengine FC flips this cell |

## 4. 代际 / 真差 / 最小变更

- **代际 0 格**（本 129 格内无“仅颜色映射差、不是相位”的格）。R1 代际 14 格在
  `cells-classified.csv` 的 `category=="R1"`，不在本卡分母；129 格中 65 格 `ref_changed=1`
  只说明 gen4 参考像素与 gen1 不同，不单独构成代际判决（`#430` 的 12 个生成代际格
  也不是这些帧；`#454` 已逐格重判，未改 R2）。
- **真差候选 0 格**：没有一格的差异可以落到 ROM 写点/Rust 落点并要求改逻辑。
  `#430` 原 5 个 logic 格已被后续证据拆掉：电梯 f1300 2 格改判 R1（同房同 HUD，
  230px 全为调色板色对），password f700/f1100/f2390 3 格改判 R2（字符数组逐字节同、
  参考 cursor 晚 1 帧、出生位置字段逐帧同）。这 5 格不在本 129 格内。
- **最小变更规格：无**。本卡不要求改 `crates/`；若验收要一个“可实施”动作，
  它是 **#488 的 WorldIterStage 接线**，不是本 129 格的逐格修改。
- **需扩采样 0 格**；但 `case-mechanism-input-conflict` f674/676/678/680 4 格与 span 窗
  同场景相邻，若 #488 后 L4 仍差，应优先重采这 4 格（它们目前仍是 `#348` 启动相位，
  证据足以判相位，但不足以证明 #488 后不变）。

## 5. #488 后预期与判据

| 面 | 预期 | 判据 |
|---|---|---|
| 4 个 span 窗格 | 可归零（上限 25）；不是保证 | `gates/cli.py l4` 这 4 格 `diff_px==0` |
| 129 个非 span 格 | **全部不变**（仍 diff） | 129 格的 `(case,frame,tag)` 逐格 diff_px 与当前文件一致 |
| L4 match | 维持 21；至多 25 | `gates/cli.py l4` summary `match/min/diff` |
| TAS 首分歧 | 不是本卡判据 | 仍由 `tools/parity_guard.py` 单独判 |

**可证伪**：
- 若 #488 后任一非 span 格 `diff_px==0`，本卡“129 全不变”预测错；
  说明 #488 改变了全局采集相位，不是只修 span 帧，应按新相位重跑本表。
- 若 4 个 span 格仍非 0，说明 #488 只落了类型未接线，或 span 窗判定错；
  不能宣称 25 上限成立。
- 若 L4 match 低于 21，说明 #488 引入回退，必须回滚，不得用“相位”解释。

## 6. 边界

- 本卡只按 `cells-classified.csv` 的 `evidence` 字段归类；没有重跑 172 格截图，
  也没有逐格重新做像素颜色对分解。像素级重判属 `#454/#455` 的写面。
- 129 格中没有一格的 `evidence` 指向 ROM 写点或 Rust 落点；因此不给最小变更。
- 本卡只写 `docs/findings/l4-r2-residual.md`；`crates/`、`tools/` 零改动。

## 7. 证据级别

- A：`cells-classified.csv` 每行的 `case/frame/tag/diff_px/evidence` 是文件直读；
  133/4/129 由 §1 脚本机械过滤；span 窗定义来自 `tas-position-recheck.md:20`。
- B：子类归并（`P-FC` 等）是把 `evidence` 前缀映射到判据；没有运行时重采。
- C：`#488` 后“129 全不变”是基于“#488 只改 span 帧世界更新”的设计假设；
  若 #488 实际改动更广，本预测不成立（§5 已给判否）。
