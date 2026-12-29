# L4 参考图代际核查与 FCEUX 重录规格（#340）

> 【2026-12-08 退役】Mesen2 已退役：它不是真值（无法跑到 TAS 结局）；对拍/判等一律用 FCEUX 2.2.3（Windows/Wine）。本文 Mesen 相关描述只作历史证据，保留原文。（本文：L4 FCEUX 重录）

> 状态：规格（只改本文档；`crates/`、`shots/`、`data/status/` 零改动）。
> 结论口径：**当前 172 格参考图全部是 Mesen 代**，不是混合代际；FCEUX 重录尚未发生。

## §0 结论

| 问题 | 结论 | 等级 |
|---|---|---|
| 172 格参考图来自哪个模拟器 | **172/172 = Mesen**；0 格 FCEUX，0 格未知 | A |
| 依据 | 每个 case 的 `shots/<case>.l4prov.json` 都是 `schema=2`，含 `mesen_sha256=ae43f1438282aaaff90a009aa8ada648bc5d631b070656285d7de9cbff513b41`；该值与 `tools/mesen2/Mesen` 实算相同 | A |
| 172 个图像文件是否与矩阵 sha 一致 | 172/172 一致，0 不匹配 | A |
| 当前 L4 能否重新生成 `shots/` | **不能**：`scenario_run.py run` 默认已切 FCEUX，非 `--emu mesen` 直接报错；`l4_diff_run` 仍调用它，但复用命中时不再生成 | A |
| 当前矩阵为什么是 91/81 | 不是基线语义；采集时工作树含 `M crates/legacy-core/src/enemy/slot_cycle.rs` 等改动，矩阵 `dirty` 已记录；历史基线是 166/6 | A |
| 重录范围 | 21 case/172 格全部用 FCEUX 重录；帧<467 的 16 格是对照，帧≥467 的 156 格是高敏感面 | A/B |

**判定**：把参考图从 Mesen 代切到 FCEUX 代，必须一次性重录 172 格并走语义重基，不能用“旧图 + 部分新图”的混合代；旧 Mesen 图只作为对照与回滚存档，不覆盖、不原地改写。

## §1 核查方法（可复跑）

### 1.1 输入与范围

- 矩阵：`shots_rust/matrix.json`，`at=2026-12-03T06:36:58Z`，`head=898ad010238f588f9afbd6cff38eab415ac8d151`，21 case/172 cell。
- 基线：`data/status/l4_ratchet_baseline.json`，166 match/6 diff。
- 参考图：`shots/<case>_f<NNNNN>_<tag>.png`，每 case 一份 `shots/<case>.l4prov.json`。
- 当前 Mesen 二进制：`tools/mesen2/Mesen`，sha256 `ae43f1438282aaaff90a009aa8ada648bc5d631b070656285d7de9cbff513b41`。

### 1.2 逐格判据

一格判为 Mesen 需要同时满足：

1. 矩阵 row 里有该格的 `frame/tag` 与 `artifacts` sha；
2. `shots/<文件>` 实算 sha 等于矩阵 artifacts sha；
3. 该 case 的 `shots/<case>.l4prov.json` 有 `schema=2`、`side=emu`；
4. `l4prov.json` 的 `mesen_sha256` 等于当前 `tools/mesen2/Mesen` 实算 sha；
5. `shots/` 下不存在任何 FCEUX 存证文件或 `oracle=fceux` 字段。

判定流程是**逐格**：172 格每格都走第 1–2 步；第 3–5 步是 case 级存证，逐格继承。`l4prov.json` 是 case 级文件，不是每格单独一份——因此“每格一份模拟器名”的更强证据不存在；但 172 格共享的 `mesen_sha256` 与当前 Mesen 二进制一致，足以判代（A）。

### 1.3 统计

- 代际：Mesen **172**；FCEUX **0**；unknown **0**。
- sha 一致性：172/172；`l4prov` schema：172/172 为 `schema=2`；`mesen_sha256` 不匹配：0。
- 当前矩阵 91 match/81 diff 与基线 166/6 的差来自工作树在途修改，不是参考图换代；这一点必须和“代际”分开写。
- 矩阵 `cells[].provenance.emu`：**172/172 格 = `reused`**，fresh 0；即当前 L4 的每一格都是复用旧图，没有一格是本轮新生成。这正是“当前 L4 不能重新生成 shots”的机械佐证（矩阵 `provenance` 字段，非推断）。

### 1.4 复跑

审计脚本是一次性只读脚本，逻辑可复现：

```bash
cd /home/peng/workspace/metroid-decomp
python3 - <<'PY'
import json,hashlib
from pathlib import Path
root=Path('.')
m=json.load(open('shots_rust/matrix.json'))
cur=hashlib.sha256(Path('tools/mesen2/Mesen').read_bytes()).hexdigest()
n=mesen=fceux=0
for r in m['rows']:
    prov=json.load(open(Path('shots')/(r['case']+'.l4prov.json')))
    for c in r['cells']:
        n+=1
        ref='shots/'+c['file']
        p=Path(ref)
        ok=p.exists() and hashlib.sha256(p.read_bytes()).hexdigest()==r['artifacts'][ref]
        if prov.get('schema')==2 and prov.get('mesen_sha256')==cur and ok: mesen+=1
        elif 'fceux' in json.dumps(prov).lower(): fceux+=1
print({'cells':n,'mesen':mesen,'fceux':fceux,'unknown':n-mesen-fceux})
PY
```

预期输出：`{'cells': 172, 'mesen': 172, 'fceux': 0, 'unknown': 0}`。

## §2 172 格代际全表

列说明：`基线` = `data/status/l4_ratchet_baseline.json` 的 state（166 match/6 diff）；`diff_px` = 基线 diff_pixels；`ref_sha16` = `shots/` 参考图 sha 前 16 位；`mesen12` = `l4prov.mesen_sha256` 前 12 位。172 行全部是 Mesen 代，没有例外。

| # | case | frame:tag | 基线 | diff_px | ref_sha16 | mesen12 |
|---:|---|---|---|---:|---|---|
|   1 | `case-001-game-start-samus-interaction` | 420:game-in | match | 0 | `8cbf4a35ef742679` | `ae43f1438282` |
|   2 | `case-001-game-start-samus-interaction` | 960:after-right | match | 0 | `c9d48c68dd5a9c43` | `ae43f1438282` |
|   3 | `case-001-game-start-samus-interaction` | 1060:after-left | match | 0 | `5066d34ccb039601` | `ae43f1438282` |
|   4 | `case-001-game-start-samus-interaction` | 1125:jump-shoot | match | 0 | `9e84e3f0e297d4bc` | `ae43f1438282` |
|   5 | `case-001-game-start-samus-interaction` | 1130:after-jump | match | 0 | `856be5a350344b94` | `ae43f1438282` |
|   6 | `case-001-game-start-samus-interaction` | 1135:landing-early | match | 0 | `4388df4a2b373076` | `ae43f1438282` |
|   7 | `case-001-game-start-samus-interaction` | 1145:landing-settled | match | 0 | `ee419a1fd960758c` | `ae43f1438282` |
|   8 | `case-001-game-start-samus-interaction` | 1220:bullet-midflight | match | 0 | `68fc0f32fe593517` | `ae43f1438282` |
|   9 | `case-001-game-start-samus-interaction` | 1225:bullet-mid-2 | match | 0 | `e7207a770984dc44` | `ae43f1438282` |
|  10 | `case-001-game-start-samus-interaction` | 1230:after-shoot | match | 0 | `6fb296b3c25b7ff9` | `ae43f1438282` |
|  11 | `case-001-game-start-samus-interaction` | 1235:bullet-late | match | 0 | `0cb637ddfb2a8064` | `ae43f1438282` |
|  12 | `case-001-game-start-samus-interaction` | 1360:combo-action | match | 0 | `618d42fe6410ee02` | `ae43f1438282` |
|  13 | `case-001-game-start-samus-interaction` | 1610:end | match | 0 | `5ed4060e933f5483` | `ae43f1438282` |
|  14 | `case-002-door-blue-interaction` | 420:game-in | match | 0 | `8cbf4a35ef742679` | `ae43f1438282` |
|  15 | `case-002-door-blue-interaction` | 1080:at-door | match | 0 | `c357aa155f6f389c` | `ae43f1438282` |
|  16 | `case-002-door-blue-interaction` | 1110:bullet-out | match | 0 | `cd09605e13ffd184` | `ae43f1438282` |
|  17 | `case-002-door-blue-interaction` | 1160:door-open | match | 0 | `d7dea0ae7b68586d` | `ae43f1438282` |
|  18 | `case-002-door-blue-interaction` | 1250:door-enter | match | 0 | `cf8b320104fe365c` | `ae43f1438282` |
|  19 | `case-002-door-blue-interaction` | 1310:scrolling | match | 0 | `cf8b320104fe365c` | `ae43f1438282` |
|  20 | `case-002-door-blue-interaction` | 1460:neighbor-room | match | 0 | `f94765f2a4c36326` | `ae43f1438282` |
|  21 | `case-002-door-blue-interaction` | 1610:end | match | 0 | `f94765f2a4c36326` | `ae43f1438282` |
|  22 | `case-collide-probe` | 420:game-in | match | 0 | `8cbf4a35ef742679` | `ae43f1438282` |
|  23 | `case-collide-probe` | 1010:r100 | match | 0 | `188710c197c6b672` | `ae43f1438282` |
|  24 | `case-collide-probe` | 1090:l60 | match | 0 | `79e1eb2af1fd7614` | `ae43f1438282` |
|  25 | `case-collide-probe` | 1170:l140 | match | 0 | `2e5eaaa8ce9fa9bf` | `ae43f1438282` |
|  26 | `case-collide-probe` | 1270:l240 | match | 0 | `aa935885e7de53a7` | `ae43f1438282` |
|  27 | `case-collide-probe` | 1360:l330 | match | 0 | `e02e40589b6c2cc0` | `ae43f1438282` |
|  28 | `case-collide-probe` | 1370:end | match | 0 | `d85814adb08f50a3` | `ae43f1438282` |
|  29 | `case-crawlprobe` | 420:game-in | match | 0 | `8cbf4a35ef742679` | `ae43f1438282` |
|  30 | `case-crawlprobe` | 960:after-right | match | 0 | `c9d48c68dd5a9c43` | `ae43f1438282` |
|  31 | `case-crawlprobe` | 1060:after-left | match | 0 | `5066d34ccb039601` | `ae43f1438282` |
|  32 | `case-crawlprobe` | 1130:after-jump | match | 0 | `70f476092bb39537` | `ae43f1438282` |
|  33 | `case-crawlprobe` | 1230:after-shoot | match | 0 | `6fb296b3c25b7ff9` | `ae43f1438282` |
|  34 | `case-crawlprobe` | 1370:end | match | 0 | `adc049b174ea650f` | `ae43f1438282` |
|  35 | `case-elev-norf-room-load` | 800:intro-end | match | 0 | `6f774514c5456439` | `ae43f1438282` |
|  36 | `case-elev-norf-room-load` | 960:armed | match | 0 | `1e319d1945a667dc` | `ae43f1438282` |
|  37 | `case-elev-norf-room-load` | 1040:idle-check | match | 0 | `ea9f47da9a6c02e9` | `ae43f1438282` |
|  38 | `case-elev-norf-room-load` | 1120:activate | match | 0 | `762d2b162ee81e0a` | `ae43f1438282` |
|  39 | `case-elev-norf-room-load` | 1200:moving | match | 0 | `38f07bda7371dfa2` | `ae43f1438282` |
|  40 | `case-elev-norf-room-load` | 1207:transition-core | match | 0 | `788d6984576bb134` | `ae43f1438282` |
|  41 | `case-elev-norf-room-load` | 1300:fading | match | 0 | `e57778a26612e45b` | `ae43f1438282` |
|  42 | `case-elev-norf-room-load` | 1420:transition | match | 0 | `e57778a26612e45b` | `ae43f1438282` |
|  43 | `case-elev-norf-room-load` | 1560:settle | match | 0 | `13dca7a322ec74bd` | `ae43f1438282` |
|  44 | `case-elev-norf-room-load` | 1600:end | match | 0 | `13dca7a322ec74bd` | `ae43f1438282` |
|  45 | `case-elev-norf-room-load` | 1620:load | match | 0 | `13dca7a322ec74bd` | `ae43f1438282` |
|  46 | `case-elev-norf-room-load` | 1700:done | match | 0 | `13dca7a322ec74bd` | `ae43f1438282` |
|  47 | `case-elev-norfair-transition` | 800:intro-end | match | 0 | `6f774514c5456439` | `ae43f1438282` |
|  48 | `case-elev-norfair-transition` | 960:armed | match | 0 | `1e319d1945a667dc` | `ae43f1438282` |
|  49 | `case-elev-norfair-transition` | 1040:idle-check | match | 0 | `ea9f47da9a6c02e9` | `ae43f1438282` |
|  50 | `case-elev-norfair-transition` | 1120:activate | match | 0 | `762d2b162ee81e0a` | `ae43f1438282` |
|  51 | `case-elev-norfair-transition` | 1200:moving | match | 0 | `38f07bda7371dfa2` | `ae43f1438282` |
|  52 | `case-elev-norfair-transition` | 1207:transition-core | match | 0 | `788d6984576bb134` | `ae43f1438282` |
|  53 | `case-elev-norfair-transition` | 1300:fading | match | 0 | `e57778a26612e45b` | `ae43f1438282` |
|  54 | `case-elev-norfair-transition` | 1420:transition | match | 0 | `e57778a26612e45b` | `ae43f1438282` |
|  55 | `case-elev-norfair-transition` | 1560:settle | match | 0 | `13dca7a322ec74bd` | `ae43f1438282` |
|  56 | `case-elev-norfair-transition` | 1600:end | match | 0 | `13dca7a322ec74bd` | `ae43f1438282` |
|  57 | `case-fcprobe` | 420:game-in | match | 0 | `8cbf4a35ef742679` | `ae43f1438282` |
|  58 | `case-fcprobe` | 460:end | match | 0 | `8cbf4a35ef742679` | `ae43f1438282` |
|  59 | `case-jumpledge-probe` | 420:game-in | match | 0 | `8cbf4a35ef742679` | `ae43f1438282` |
|  60 | `case-jumpledge-probe` | 1010:walk-mid | match | 0 | `188710c197c6b672` | `ae43f1438282` |
|  61 | `case-jumpledge-probe` | 1150:pre-jump | match | 0 | `b86658a71ea436d7` | `ae43f1438282` |
|  62 | `case-jumpledge-probe` | 1165:takeoff | match | 0 | `bb074cb75a3efde5` | `ae43f1438282` |
|  63 | `case-jumpledge-probe` | 1190:rise | match | 0 | `37f36cd3a28ad828` | `ae43f1438282` |
|  64 | `case-jumpledge-probe` | 1215:peak | match | 0 | `5a32df615c100272` | `ae43f1438282` |
|  65 | `case-jumpledge-probe` | 1240:land | match | 0 | `211253931f385a86` | `ae43f1438282` |
|  66 | `case-jumpledge-probe` | 1260:land-settled | match | 0 | `e38f8d09986e6989` | `ae43f1438282` |
|  67 | `case-killenemy-probe` | 420:game-in | match | 0 | `8cbf4a35ef742679` | `ae43f1438282` |
|  68 | `case-killenemy-probe` | 1020:at-enemy | match | 0 | `ef259e322b18525f` | `ae43f1438282` |
|  69 | `case-killenemy-probe` | 1050:hit-1 | match | 0 | `0f4b2426d93b2f36` | `ae43f1438282` |
|  70 | `case-killenemy-probe` | 1080:hit-2 | match | 0 | `9199b09cae2ca181` | `ae43f1438282` |
|  71 | `case-killenemy-probe` | 1110:dying | match | 0 | `930648dae16acc41` | `ae43f1438282` |
|  72 | `case-killenemy-probe` | 1160:dead | match | 0 | `2a2247b1bdf7b96a` | `ae43f1438282` |
|  73 | `case-killenemy-probe` | 1260:after | match | 0 | `39bbd5a606fb9de1` | `ae43f1438282` |
|  74 | `case-leftwalk-probe` | 420:game-in | match | 0 | `8cbf4a35ef742679` | `ae43f1438282` |
|  75 | `case-leftwalk-probe` | 990:left-80 | match | 0 | `38a111f0f4c788f0` | `ae43f1438282` |
|  76 | `case-leftwalk-probe` | 1090:left-180 | match | 0 | `fc50896792ab637a` | `ae43f1438282` |
|  77 | `case-leftwalk-probe` | 1190:left-280 | match | 0 | `911656598a74761e` | `ae43f1438282` |
|  78 | `case-leftwalk-probe` | 1260:left-350 | match | 0 | `7d24b8c76b82da39` | `ae43f1438282` |
|  79 | `case-leftwalk-probe` | 1270:end | match | 0 | `25bdfe1da9aa2de5` | `ae43f1438282` |
|  80 | `case-leftwalk-probe2` | 420:game-in | match | 0 | `8cbf4a35ef742679` | `ae43f1438282` |
|  81 | `case-leftwalk-probe2` | 1090:l180 | match | 0 | `fc50896792ab637a` | `ae43f1438282` |
|  82 | `case-leftwalk-probe2` | 1290:l380 | match | 0 | `995cb78b2ddd25fd` | `ae43f1438282` |
|  83 | `case-leftwalk-probe2` | 1490:l580 | match | 0 | `40549799a2ecb1be` | `ae43f1438282` |
|  84 | `case-leftwalk-probe2` | 1690:l780 | match | 0 | `c505baece60375fd` | `ae43f1438282` |
|  85 | `case-leftwalk-probe2` | 1860:l950 | match | 0 | `1587164295924c52` | `ae43f1438282` |
|  86 | `case-leftwalk-probe2` | 1870:end | match | 0 | `4c84648c057329e3` | `ae43f1438282` |
|  87 | `case-mechanism-door-negative` | 470:approach | match | 0 | `680da3044fb3e370` | `ae43f1438282` |
|  88 | `case-mechanism-door-negative` | 481:door-trigger | match | 0 | `680da3044fb3e370` | `ae43f1438282` |
|  89 | `case-mechanism-door-negative` | 600:end | match | 0 | `5b16c30e1e0d8394` | `ae43f1438282` |
|  90 | `case-mechanism-door-transition` | 470:approach | match | 0 | `73838fc23416642b` | `ae43f1438282` |
|  91 | `case-mechanism-door-transition` | 481:door-trigger | match | 0 | `d67774b21e79e17e` | `ae43f1438282` |
|  92 | `case-mechanism-door-transition` | 486:load-chain | match | 0 | `dd3d0abd89e33386` | `ae43f1438282` |
|  93 | `case-mechanism-door-transition` | 500:transition | match | 0 | `6204d7539fbb7ee6` | `ae43f1438282` |
|  94 | `case-mechanism-door-transition` | 560:in-room | match | 0 | `a6a8d2ee93a83279` | `ae43f1438282` |
|  95 | `case-mechanism-door-transition` | 600:end | match | 0 | `7236c2b74b155e86` | `ae43f1438282` |
|  96 | `case-mechanism-input-conflict` | 661:pre-conflict | match | 0 | `1eb9df4791a6f810` | `ae43f1438282` |
|  97 | `case-mechanism-input-conflict` | 662:first-rl | match | 0 | `b9088d1e237b4c91` | `ae43f1438282` |
|  98 | `case-mechanism-input-conflict` | 670:rl-plus-b | match | 0 | `3d06002f1117aeb9` | `ae43f1438282` |
|  99 | `case-mechanism-input-conflict` | 671:c671 | match | 0 | `62c1f0fcbc131df6` | `ae43f1438282` |
| 100 | `case-mechanism-input-conflict` | 672:c672 | match | 0 | `5380c98a87e1e2e2` | `ae43f1438282` |
| 101 | `case-mechanism-input-conflict` | 673:c673 | diff | 84 | `48bb94b9fc5721f7` | `ae43f1438282` |
| 102 | `case-mechanism-input-conflict` | 674:c674 | diff | 84 | `472b8dd8ce846cb7` | `ae43f1438282` |
| 103 | `case-mechanism-input-conflict` | 676:c676 | diff | 303 | `472b8dd8ce846cb7` | `ae43f1438282` |
| 104 | `case-mechanism-input-conflict` | 678:c678 | match | 0 | `547f23f39303b38c` | `ae43f1438282` |
| 105 | `case-mechanism-input-conflict` | 680:after-conflict | match | 0 | `daab497e1d0d5a78` | `ae43f1438282` |
| 106 | `case-mechanism-input-conflict` | 700:end | match | 0 | `00fdcaabbe1094c8` | `ae43f1438282` |
| 107 | `case-mechanism-morphball` | 476:pre | match | 0 | `2c33c0669badd49e` | `ae43f1438282` |
| 108 | `case-mechanism-morphball` | 570:ball-exit | match | 0 | `38853ab384300e68` | `ae43f1438282` |
| 109 | `case-mechanism-morphball` | 588:tail588 | match | 0 | `bc1f2226d6f94319` | `ae43f1438282` |
| 110 | `case-mechanism-morphball` | 600:end | match | 0 | `662558ea5af5c1c8` | `ae43f1438282` |
| 111 | `case-morphball-probe` | 420:game-in | match | 0 | `8cbf4a35ef742679` | `ae43f1438282` |
| 112 | `case-morphball-probe` | 1588:wall-takeoff | match | 0 | `b121b18d8311d90f` | `ae43f1438282` |
| 113 | `case-morphball-probe` | 1594:wall-rise0a | match | 0 | `085fe39911527d6d` | `ae43f1438282` |
| 114 | `case-morphball-probe` | 1600:wall-rise1 | match | 0 | `a2c96642ebd9f7bd` | `ae43f1438282` |
| 115 | `case-morphball-probe` | 1606:wall-rise1b | match | 0 | `aae61f8b1d074ed2` | `ae43f1438282` |
| 116 | `case-morphball-probe` | 1612:wall-rise2 | match | 0 | `0db2dcb317eaeee4` | `ae43f1438282` |
| 117 | `case-morphball-probe` | 1618:wall-rise2b | match | 0 | `8c1d391397ecede8` | `ae43f1438282` |
| 118 | `case-morphball-probe` | 1624:wall-top | match | 0 | `7b4e47468bdbcf07` | `ae43f1438282` |
| 119 | `case-morphball-probe` | 1630:wall-overa | match | 0 | `4068f21fb9eb78cc` | `ae43f1438282` |
| 120 | `case-morphball-probe` | 1636:wall-over | match | 0 | `0dbca9900e6f889f` | `ae43f1438282` |
| 121 | `case-morphball-probe` | 1642:wall-overb | match | 0 | `1ad4c76e48cd11c9` | `ae43f1438282` |
| 122 | `case-morphball-probe` | 1648:pit-land | match | 0 | `adb095004eb3b0ca` | `ae43f1438282` |
| 123 | `case-morphball-probe` | 1654:pit-landb | match | 0 | `1f37031e23481208` | `ae43f1438282` |
| 124 | `case-morphball-probe` | 1660:wall-jump | match | 0 | `e1087e210e289ad8` | `ae43f1438282` |
| 125 | `case-morphball-probe` | 1760:pit | match | 0 | `4c0f755eaa0bd169` | `ae43f1438282` |
| 126 | `case-morphball-probe` | 1920:pit-fall | match | 0 | `a5bd629943fe278f` | `ae43f1438282` |
| 127 | `case-morphball-probe` | 1980:pit-jump | match | 0 | `e65e90d8bad8db66` | `ae43f1438282` |
| 128 | `case-morphball-probe` | 2020:ball-jump | match | 0 | `8650ea240b0d50e7` | `ae43f1438282` |
| 129 | `case-morphball-probe` | 2080:on-pedestal | match | 0 | `9c829c5a232bd2ca` | `ae43f1438282` |
| 130 | `case-morphball-probe` | 2110:after-pickup | match | 0 | `aea5b82bd7f7c63c` | `ae43f1438282` |
| 131 | `case-morphball-probe` | 2160:end | match | 0 | `9c829c5a232bd2ca` | `ae43f1438282` |
| 132 | `case-morphball-tail-probe` | 476:pre | match | 0 | `2c33c0669badd49e` | `ae43f1438282` |
| 133 | `case-morphball-tail-probe` | 576:tail576 | match | 0 | `cb8fa11b52682625` | `ae43f1438282` |
| 134 | `case-morphball-tail-probe` | 588:tail588 | match | 0 | `bc1f2226d6f94319` | `ae43f1438282` |
| 135 | `case-morphball-tail-probe` | 600:end | match | 0 | `662558ea5af5c1c8` | `ae43f1438282` |
| 136 | `case-password-justin` | 320:title | match | 0 | `8e198f3b73aaabb3` | `ae43f1438282` |
| 137 | `case-password-justin` | 420:menu | match | 0 | `927ef440087955c8` | `ae43f1438282` |
| 138 | `case-password-justin` | 530:pwd-screen | match | 0 | `6a80ab2d4b0295e2` | `ae43f1438282` |
| 139 | `case-password-justin` | 700:mid-1 | diff | 23 | `15e8ce20460a5d57` | `ae43f1438282` |
| 140 | `case-password-justin` | 850:mid-2 | match | 0 | `fc1ceb338e99b7fa` | `ae43f1438282` |
| 141 | `case-password-justin` | 950:mid-3 | match | 0 | `d75a9ab549ebe390` | `ae43f1438282` |
| 142 | `case-password-justin` | 1100:mid-4 | diff | 42 | `0e4b97424fd57d9e` | `ae43f1438282` |
| 143 | `case-password-justin` | 1150:pw-done | match | 0 | `68208de428bb086d` | `ae43f1438282` |
| 144 | `case-password-justin` | 1190:submit | match | 0 | `68208de428bb086d` | `ae43f1438282` |
| 145 | `case-password-justin` | 1191:dark-window | match | 0 | `68208de428bb086d` | `ae43f1438282` |
| 146 | `case-password-justin` | 1197:last-dark | match | 0 | `788d6984576bb134` | `ae43f1438282` |
| 147 | `case-password-justin` | 1300:post-submit | match | 0 | `f269fcbb309846f8` | `ae43f1438282` |
| 148 | `case-password-justin` | 1430:spawn-t4s | match | 0 | `f269fcbb309846f8` | `ae43f1438282` |
| 149 | `case-password-justin` | 2390:spawn-t20s | match | 0 | `e61b95538cae6417` | `ae43f1438282` |
| 150 | `case-scrollseam-probe` | 420:game-in | match | 0 | `8cbf4a35ef742679` | `ae43f1438282` |
| 151 | `case-scrollseam-probe` | 950:scroll-r30 | match | 0 | `0d6d4a5c9296706b` | `ae43f1438282` |
| 152 | `case-scrollseam-probe` | 980:scroll-r60 | match | 0 | `aa64f031362c288c` | `ae43f1438282` |
| 153 | `case-scrollseam-probe` | 1010:scroll-r90 | match | 0 | `188710c197c6b672` | `ae43f1438282` |
| 154 | `case-scrollseam-probe` | 1040:scroll-r120 | match | 0 | `b01a2fd723210145` | `ae43f1438282` |
| 155 | `case-scrollseam-probe` | 1070:scroll-r150 | match | 0 | `641e7a45151a4ed4` | `ae43f1438282` |
| 156 | `case-scrollseam-probe` | 1100:scroll-r180 | diff | 266 | `147d0b3b633fb2e6` | `ae43f1438282` |
| 157 | `case-scrollseam-probe` | 1130:scroll-r210 | match | 0 | `6b076e2e4bf59070` | `ae43f1438282` |
| 158 | `case-scrollseam-probe` | 1160:scroll-r240 | match | 0 | `169e2979428ea24a` | `ae43f1438282` |
| 159 | `case-scrollseam-probe` | 1180:scroll-end | match | 0 | `289add22e04aca1d` | `ae43f1438282` |
| 160 | `case-scrollseam-probe` | 1240:scroll-l40 | match | 0 | `36b55f089e68d13b` | `ae43f1438282` |
| 161 | `case-scrollseam-probe` | 1280:scroll-l80 | match | 0 | `4b4b0726c690eb63` | `ae43f1438282` |
| 162 | `case-scrollseam-probe` | 1320:scroll-l120 | match | 0 | `d520b9ef6f41d320` | `ae43f1438282` |
| 163 | `case-scrollseam-probe` | 1360:end | match | 0 | `fcef922f3bf6f07e` | `ae43f1438282` |
| 164 | `case-shootprobe-probe` | 420:game-in | match | 0 | `8cbf4a35ef742679` | `ae43f1438282` |
| 165 | `case-shootprobe-probe` | 1270:fire-10 | match | 0 | `159879f91f2cfdc9` | `ae43f1438282` |
| 166 | `case-shootprobe-probe` | 1275:fire-15 | match | 0 | `901e7177cccd93ee` | `ae43f1438282` |
| 167 | `case-shootprobe-probe` | 1285:fire-25 | match | 0 | `9aa80ac2e37cb6e5` | `ae43f1438282` |
| 168 | `case-walkfcprobe` | 420:game-in | match | 0 | `8cbf4a35ef742679` | `ae43f1438282` |
| 169 | `case-walkfcprobe` | 1090:l180 | match | 0 | `fc50896792ab637a` | `ae43f1438282` |
| 170 | `case-walkfcprobe` | 1290:l380 | match | 0 | `995cb78b2ddd25fd` | `ae43f1438282` |
| 171 | `case-walkfcprobe` | 1490:l580 | match | 0 | `40549799a2ecb1be` | `ae43f1438282` |
| 172 | `case-walkfcprobe` | 1870:end | match | 0 | `4c84648c057329e3` | `ae43f1438282` |

## §3 重录清单与批次

| case | 格数 | 帧范围 | 帧<467 | 帧≥467 | 重录 |
|---|---:|---|---:|---:|---:|
| `case-001-game-start-samus-interaction` | 13 | 420–1610 | 1 | 12 | 13 |
| `case-002-door-blue-interaction` | 8 | 420–1610 | 1 | 7 | 8 |
| `case-collide-probe` | 7 | 420–1370 | 1 | 6 | 7 |
| `case-crawlprobe` | 6 | 420–1370 | 1 | 5 | 6 |
| `case-elev-norf-room-load` | 12 | 800–1700 | 0 | 12 | 12 |
| `case-elev-norfair-transition` | 10 | 800–1600 | 0 | 10 | 10 |
| `case-fcprobe` | 2 | 420–460 | 2 | 0 | 2 |
| `case-jumpledge-probe` | 8 | 420–1260 | 1 | 7 | 8 |
| `case-killenemy-probe` | 7 | 420–1260 | 1 | 6 | 7 |
| `case-leftwalk-probe` | 6 | 420–1270 | 1 | 5 | 6 |
| `case-leftwalk-probe2` | 7 | 420–1870 | 1 | 6 | 7 |
| `case-mechanism-door-negative` | 3 | 470–600 | 0 | 3 | 3 |
| `case-mechanism-door-transition` | 6 | 470–600 | 0 | 6 | 6 |
| `case-mechanism-input-conflict` | 11 | 661–700 | 0 | 11 | 11 |
| `case-mechanism-morphball` | 4 | 476–600 | 0 | 4 | 4 |
| `case-morphball-probe` | 21 | 420–2160 | 1 | 20 | 21 |
| `case-morphball-tail-probe` | 4 | 476–600 | 0 | 4 | 4 |
| `case-password-justin` | 14 | 320–2390 | 2 | 12 | 14 |
| `case-scrollseam-probe` | 14 | 420–1360 | 1 | 13 | 14 |
| `case-shootprobe-probe` | 4 | 420–1285 | 1 | 3 | 4 |
| `case-walkfcprobe` | 5 | 420–1870 | 1 | 4 | 5 |

合计 172 格：帧<467 **16** 格，帧≥467 **156** 格。全部 172 格都要有 FCEUX 参考图；不允许只补 diff 格，也不允许把未重录的格继续挂 Mesen 图。

批次：

| 批次 | 范围 | 目的 | 完成条件 |
|---|---|---|---|
| P0 | 基线 6 个 diff 格（input-conflict 673/674/676、password-justin 700/1100、scrollseam 1100） | 先看新代真值会不会把旧 diff 变 match | 每格 FCEUX 图 + 人工复核 + 解释；不得自动转绿 |
| P1 | 帧<467 的 16 格 | 对照面：这些格此前在 FCEUX/Mesen 的 `$0400` 面逐字节相同 | 16/16 逐格新旧图对比 + 差异归因 |
| P2 | 其余 156 格（帧≥467） | 主重录面 | 172/172 两次重录 sha 相同 |

人工确认：所有 diff→match 必须三方并列（旧 Mesen/新 FCEUX/Rust），新 FCEUX 图不得与 Rust 图逐字节相同；所有 match→diff 先判参考代变化还是 Rust 回归；P0 六格逐格解释；另抽 10 格由非实现者复跑。

## §4 FCEUX 参考图生成路径

现有能力：`tools/scenario_run.py:152 parse_scenario` 是唯一 DSL 解析器，`:583 expand_schedule` 是唯一逐帧 joy1 展开；`tools/l4_diff_run.py` 已走这条链。缺口：`tools/scenario_run.py:1406-1410` 的 `run` 对非 `--emu mesen` 直接拒跑；`tools/fceux_oracle.py` 只做 RAM dump，不截图、不消费 case DSL。

FCEUX Lua `gui.savescreenshotas(path)` 存在于 `analysis/fceux223/fceux-fceux-2.2.3/trunk/src/lua-engine.cpp:3596-3615`；落盘 `SaveSnapshot` 在 `trunk/src/video.cpp:666` 起，输出 PNG（本规格按 256×240 RGB 读取）。实际截图时序本卡未实跑，属 Phase0。FCEUX 2.2.3 二进制 sha256 `6d5129bbf0e71fed54347583c024a04d671ebcbbd8bd52e5ab7b7d74beac013d`。

后续卡新增 `tools/fceux_capture.py`（本卡不写代码）：

```text
fceux_capture.py capture --case cases/<name>.txt --out shots_fceux/gen1   [--rom rom/Metroid (USA).nes] [--fceux analysis/fceux223-win/fceux.exe] [--double-run]
```

实现约束：①复用 `parse_scenario`/`expand_schedule`，不写第二套解析；②每帧 `emu.frameadvance()` 前 `joypad.set(1, buttons)`，FCEUX 在帧开始采样输入（#297）；③`capture` 帧调用 `gui.savescreenshotas`，文件名沿用 `f<NNNNN>_<tag>.png` 但根目录为 `shots_fceux/gen1/`；④`fixture <frame> <addr> <value> [invariant|evolving]` 必须在该帧、按与 Rust `schedule` 相同的写入时机逐条应用（示例 `case-elev-norf-room-load` 有 frame 900/920/1500 三组），不得只在开机写一次；寄存器名 `a/x/y/p` 与 `invariant/evolving` 都要支持；`snapshot none` 一律上电，不加载旧 Mesen 存档；⑤每 case 写 `schema=3` 的 l4prov：`oracle=fceux-2.2.3`、`fceux_sha256`、`rom_sha256`、`scenario_sha256`、`input_schedule_sha256`、`capture_api=gui.savescreenshotas`、`frame_origin=frame-start`、逐格 png sha；⑥`--double-run` 两遍 PNG 不相等即 exit2。

Phase0 必过：`case-fcprobe` f420/f460 实跑，确认 256×240、可被 PIL 打开、两遍 sha 相同；用 `case-001` 首格核 `$14` 与 schedule 对齐，相位差先记录；确认截图发生在 PPU 帧完成后，不能是旧帧缓冲。未过 Phase0 不得批量。

截图落盘时序（团队实测，#340 thread seq3，本卡未复跑）：`gui.savescreenshotas("Z:/.../x.png")` 后**至少再 `emu.frameadvance()` 2 帧再 `os.exit`**；调用后立刻 `os.exit(0)` 会丢图。该实测得到 256×240、1284 B 的 PNG（`/tmp/l4shot/b.png`）。批量生成器必须在退出前 flush，否则会整批空图。

## §5 文件落点与旧图留档

| 对象 | 落点 | 规则 |
|---|---|---|
| 新参考图 | `shots_fceux/gen1/` | 只新增；不覆盖 `shots/` |
| 新 provenance | `shots_fceux/gen1/<case>.l4prov.json` | `schema=3`，逐格 png sha |
| 新 manifest | `data/status/l4_ref_manifest.fceux_gen1.json`（后续卡） | 172 格、生成器 sha、双跑 sha、审查结论 |
| 旧 Mesen 图 | `shots/` 原样保留 | 不删不改；重录期间只读 |
| 旧图归档 | `analysis/l4_ref_archive/shots-mesen-gen1.tar.zst`（后续卡） | 归档后算 sha 写进 evidence |
| 旧基线副本 | `analysis/l4_ref_archive/l4_ratchet_baseline.mesen-gen1.json` | 与归档同批生成 |

`shots/`、`shots_rust/` 均在 `.gitignore`；归档必须落 `analysis/l4_ref_archive/` 并保留 sha。旧图不覆盖的原因：它既是当前 L4 参考，也是 Mesen 退役前唯一可复现的历史真值。

## §6 ratchet 规则（防换图即全绿）

1. 先重录后重基：172 格未满、双跑 sha 不相同前不改 `data/status/l4_ratchet_baseline.json`。
2. 矩阵仍按 172 格分母；缺图记 blocked，不删行，blocked 永不计 pass。
3. diff→match 逐格人工确认；新 FCEUX 图与 Rust 图逐字节相同 ⇒ 拒绝（参考被污染）。
4. match→diff 先归因：Rust 未改而参考变 diff ⇒ 判参考代；Rust 在途改动导致 ⇒ 先回退，不得用换图掩盖回归。
5. 语义重基命令（必须 `--rebase` + `--evidence`）：

```bash
python3 tools/baseline_update.py l4 --rebase   --reason "L4 参考图由 Mesen 代切换为 FCEUX 2.2.3 代；172/172 重录完成，逐格人工确认"   --evidence analysis/l4_ref_archive/rerecord-340-review.json
```

6. 重基后当日复跑 `python3 gates/cli.py l4`，必须达到新 172 格分母；任何回退按 §7 回滚。
7. 白名单/阈值不动；只换参考代。

## §7 回滚方案

触发：Phase0 失败、双跑 sha 不一致、P0/P1 无法解释的 diff→match、重基后 L4 回退。

1. 停止生成，保留 `shots_fceux/gen1/` 现场不删。
2. `cp analysis/l4_ref_archive/l4_ratchet_baseline.mesen-gen1.json data/status/l4_ratchet_baseline.json`。
3. `shots/` 全程未被覆盖，无需回拷；若误覆盖，从 tar.zst 解回并核旧 sha。
4. 用旧基线复跑 `python3 gates/cli.py l4`，确认回到 166/6 语义；新旧矩阵差异写失败记录。
5. 回滚验证通过后才允许新开卡修生成器；不得边修边改基线。

## §8 边界与未决

- 本卡只写本文档；不生成 FCEUX 图、不改 `shots/`/`data/status/`/`tools/`/`crates/`。
- L4 是 172 格 PNG 像素判据（256×240=61440），不比较 OAM/寄存器；重录正确只覆盖像素面。
- `shots/*.l4prov.json` 是 case 级，不是格级；逐格证据靠图像 sha + case 级模拟器 sha，A 级但粒度有限。
- #341（title NmiYield）未落地前，新代图可能仍带 boot/首 GE 相位差；重录应在 #341 修复后的 HEAD 上做。
- FCEUX 2.2.3 的截图时序、`joypad.set` 与 schedule 帧相位是 Phase0 假设；未过不得声称“可批量重录”。
- FCEUX vs Mesen 颜色/PPU 差异本卡未量化；重录后需一次全量新旧图差异统计。

## §9 证据索引与复跑

| 项 | 值 |
|---|---|
| 矩阵 | `shots_rust/matrix.json`（`at=2026-12-03T06:36:58Z`，head `898ad010…`） |
| 基线 | `data/status/l4_ratchet_baseline.json`（166/6） |
| 逐格审计数据 | `/tmp/l4audit340/cells.json`（可再生；§1.4 命令） |
| 全表 | 本文 §2（172 行，逐格 sha/代际） |
| Mesen sha | `ae43f1438282aaaff90a009aa8ada648bc5d631b070656285d7de9cbff513b41` |
| FCEUX 2.2.3 sha | `6d5129bbf0e71fed54347583c024a04d671ebcbbd8bd52e5ab7b7d74beac013d` |
| 门禁 | `gates/cli.py check` |

```bash
cd /home/peng/workspace/metroid-decomp
python3 - <<'PY'
import json
m=json.load(open('shots_rust/matrix.json'))
cells=[c for r in m['rows'] for c in r['cells']]
print(len(m['rows']), len(cells), sum(1 for c in cells if c['frame']<467), sum(1 for c in cells if c['frame']>=467))
PY
```

预期：`21 172 16 156`。

## §7 FCEUX 腿判据口径（PMO #342 裁定②，正式口径）

- **几何**：FCEUX 2.2.3 截图固定 **256×224**（无 overscan）；Rust/Mesen 为 **256×240**。比较窗取共同可见区：Rust 行 8..231 对 FCEUX 行 0..223（共 224 行）；Rust 行 0..7、232..239 不参与比较，矩阵以 `uncompared_rows=16` 明示。
- **颜色**：调色板做**确定性最近邻映射**（每个 FCEUX 颜色映射到 Rust 同帧调色板中 L2 最近的颜色；同帧 4 色实证 f420 0 px 差）。这是几何/颜色口径，**不是容差，不是白名单**。
- **矩阵双数**：每格给 `status`（可见窗 match/diff）与 `diff_rows`（差异像素行列范围）、`diff_only_clip_band`（差异是否全落在可见窗上下各 8 行、紧邻被裁 16 行的区域）。`diff_only_clip_band=true` 的格仍以 **diff** 计，**不得**改判 match。
- **不变量**：`gates/visual_whitelist.json`、`data/status/l4_ratchet_baseline.json` 与旧 Mesen 矩阵（`shots/matrix.json`）一律不动，仅作历史对照。
