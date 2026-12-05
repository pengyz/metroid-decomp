# G5 参考输入修正与重录（#406）

> 卡面把 G5 写成「password 格按键名错」，实测**不是 password**：gen1 的 `case-password-justin.capture.lua` 已经是 `A=true`（48 处），gen1↔gen2 的 password 10 帧逐字节 **0px**。
> 真正被小写 `a` 影响的是 `case-morphball-probe`：gen1 lua `a=true` 169 处、`A=true` 0 处；当前采集器重录后 `A=true` 169 处、`a=true` 0 处，f1600 起出现大差。G5 的参考输入修正落在 morphball，不落在 password。

## 1. 采集侧按键名核实（只读）

| 位置 | 事实 |
|---|---|
| `tools/fceux_capture.py:31-42` | `FCEUX_BUTTON_NAME = {"a":"A","b":"B","select":"select","start":"start",...}`；文件注释明确「FCEUX 2.2.3 `joypad.set` 的 A/B 必须大写，小写 `a`/`right` 被静默忽略」 |
| `tools/fceux_capture.py:94` | `body = ",".join(f"{FCEUX_BUTTON_NAME[b]}=true" for b in bn)` ⇒ 生成 `A=true` |
| `tools/scenario_run.py:103` | 场景键码：`start=0x10/select=0x20/b=0x40/a=0x80`，方向未列在 `BUTTONS` 外；采集端按 `BUTTON_ORDER` 拆位 |
| 源码历史 | `fa4554d4 fix(tools): FCEUX 采集按键名改官方大写...`（2026-12-03）已修；当前 HEAD 的采集器不会再生成小写 `a` |

**旧产物为什么还有小写**：`shots_fceux/gen1/case-morphball-probe.capture.lua` 是修复前生成的文件（169 个 `a=true`）；它不是当前 `tools/fceux_capture.py` 的输出。`gen1/case-password-justin.capture.lua` 则已是 48 个 `A=true`，所以 password 侧没有受这次问题影响。

## 2. 重录与命令

新目录（不覆盖旧图）：

```bash
cd /home/peng/workspace/metroid-decomp
python3 tools/fceux_capture.py capture \
  --case cases/case-password-justin.txt \
  --out shots_fceux/gen2/case-password-justin

python3 tools/fceux_capture.py capture \
  --case cases/case-morphball-probe.txt \
  --out shots_fceux/gen2/case-morphball-probe
```

- 两条命令 rc0；产物：password 14 张、morphball 21 张。
- 时间：按 PNG mtime 统计，password **34.45s**（23:54:37.9→23:55:12.4）、morphball **28.96s**（23:56:26.4→23:56:55.4）；含 `xvfb-run`+Wine 启动/逐帧截图，未做 double-run。
- gen2 生成 lua：password `A=true` 48、`a=true` 0；morphball `A=true` 169、`a=true` 0。

## 3. 重录前后像素对照（同帧，256×240，61440px）

| case | 帧 | 文件 | gen1 vs gen2 diff |
|---|---|---|---|
| password | 530 | pwd-screen | **0** |
| password | 700 | mid-1 | **0** |
| password | 850 | mid-2 | **0** |
| password | 950 | mid-3 | **0** |
| password | 1100 | mid-4 | **0** |
| password | 1150 | pw-done | **0** |
| password | 1190 | submit | **0** |
| password | 1300 | post-submit | **0** |
| password | 1430 | spawn-t4s | **0** |
| password | 2390 | spawn-t20s | **0** |
| morphball | 420 | game-in | **0** |
| morphball | 1588 | wall-takeoff | **0** |
| morphball | 1600 | wall-rise1 | **431** |
| morphball | 1648 | pit-land | **12537** |
| morphball | 1760 | pit | **22361** |
| morphball | 1920 | pit-fall | **21939** |
| morphball | 2020 | ball-jump | **22325** |
| morphball | 2160 | end | **22349** |

判读：password 的 10 帧（含卡面点名的 f700/f1100/f1430/f2390）**没有像素变化**，所以卡面「password 格按键名错导致参考输入无效」与 gen1 产物不符；G5 的无效参考是 morphball 的 `a` 被丢。morphball 从 f1600 开始才出现位置/画面差，与 #348/#395 的 G5 结论方向一致。

## 4. 世代 provenance

- 旧图：`shots_fceux/gen1/` 未改动、未覆盖；其 `matrix.json` 与 per-case `.l4prov.json` 保持 schema=3。
- 新图：`shots_fceux/gen2/`，额外写：
  - `shots_fceux/gen2/matrix.json`：`schema=l4-fceux-gen2`、`generation=gen2`，2 case/35 cells；
  - 每 case 的 `.l4prov.json` 加 `"generation":"gen2"`（gate 忽略未知字段，不破坏 schema3）；
  - gen2 根目录有 35 张 PNG 的扁平符号链接与 2 个 `.l4prov.json` 扁平链接，供 provenance gate 的 `ref_dir/file` 判据使用；实际文件仍在 `gen2/<case>/`。
- 可区分判据（实跑）：

```bash
python3 gates/cli.py report-only --gate l4-reference-provenance --ref-dir shots_fceux/gen2
# [REPORT-ONLY PASS] l4-reference-provenance cases=2 cells=35 prov=2 png=35
# missing_fields=0 sha_mismatch=0 orphan=0 matrix_prov_mismatch=0
```

- 与 gen1 的区分是**目录 + matrix 顶层 `generation` + 每 prov `generation`**；gen1 无这两个字段，且路径固定 `gen1/`。旧图不参与新门判定。

## 5. 边界

- 只改/新增：`tools/fceux_capture.py`（本卡实际**未改**：源码在 `fa4554d4` 已修；只读核实并记录）、`shots_fceux/gen2/`、本文件。
- `crates/` 零改动；判据/容差/白名单未改。
- 未把 gen2 并入 `data/status/l4_ref_manifest...` 或 ratchet 基线；gen2 只作为 G5 重录证据，正式基线切换另卡裁定。
- password 0px 不证明 password 参考一定正确，只证明**这次采集器重录与 gen1 逐字节相同**；其它 password 差异（若有）不在本卡。
