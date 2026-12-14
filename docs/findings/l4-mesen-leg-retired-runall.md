# L4 的 Mesen 腿已结构性失效：`l4_diff_run.py run-all` 只能对历史缓存

- 任务：用户 m00167 第 3 项「重跑 L4 run-all」的取证副产物（2026-12-14）。
- 结论级别：**A**（可直接复算：命令 + 日志 + 产物锚字段）。
- 一句话：`tools/l4_diff_run.py run-all` 的 emu 腿在每个用例上都以 `rc≠0` 失败，矩阵读数来自
  **2026-12-08 的 `shots/` 旧缓存**，不是新采的仿真侧证据；现行判定腿已切到 FCEUX（`gates/cli.py l4`）。

## 1. 现象

```bash
python3 tools/l4_diff_run.py run-all          # 2026-12-14, HEAD=599aa973
# → exit 1；shots_rust/matrix.json: cases 21 · cells 172
#   match 148 · diff 2 · blocked 22 · pass 148/172 · verdict not-pass
```

每个用例的 emu 腿都打印同一行错误后退出：

```
场景错误: Mesen2 已退役（#322）：默认仿真腿=FCEUX。对拍请用 tools/fceux_oracle.py capture +
tools/tas_replay_diff.py --emu fceux；确需 Mesen 交叉校验时显式传 --emu mesen（Mesen 无法跑到 TAS 结局）。
```

## 2. 根因（A）

- `tools/l4_diff_run.py:432` 组装 emu 腿命令时**没有**传 `--emu mesen`：
  `cmd = [sys.executable, str(ROOT/"tools"/"scenario_run.py"), "run", str(scen_path), …]`。
- `tools/scenario_run.py:1406-1412`（`cmd == "run"`）**fail-closed**：默认 `--emu=fceux` 即抛上列
  `ScenarioError`，只有显式 `--emu mesen` 才会走退役的历史 Mesen 路径。
- ⇒ 两个文件的契约在 #322 之后不再对齐：`scenario_run.py run` 已变成「仅显式 `--emu mesen` 可用的
  历史复核入口」，而 `l4_diff_run.py` 仍把它当作默认仿真器入口调用。结果**每个用例的 emu 腿都必败**。

## 3. 失败后的回落（A）

失败后 `run-all` 走 `emu_cache_hit`/锚校验回落，因此矩阵仍能出数（这也是现象被掩盖的原因）：

| 用例 | 回落情形 |
|---|---|
| 19 个 | 复用 `shots/` 旧缓存，打印「锚校验通过：三 sha 与当前一致；产物未更新，prov 不重写」 |
| `case-elev-norf-room-load` | **拒复用**：`scenario_sha256` 不符（`9da73def…` vs `dd03c5f7…`）⇒ 全格 blocked（12） |
| `case-elev-norfair-transition` | **拒复用**：`scenario_sha256` 不符（`87f0cbdf…` vs `7edfb184…`）⇒ 全格 blocked（10） |

⇒ 22 个 blocked 格不是「Rust 有问题」，而是**缓存锚失配且 emu 腿无法重采**的记账。同理，148 match /
2 diff 是「新鲜 Rust 截图 vs 2026-12-08 的 emu 截图」，只有 Rust 侧是新的。

## 4. 与现行判定腿的关系

- 判定腿早已切到 FCEUX：`python3 gates/cli.py l4` → **PASS**，`shots_rust/matrix.fceux.json`
  172 格（match 21 / diff 151 / blocked 0）｜见 [l4-gate-leg-switch.md](l4-gate-leg-switch.md)。
- `l4-reference-provenance` 门校验的是矩阵**字段完整性**（cases/cells/prov/png 对账），
  不校验「emu 侧产物是否本次新采」——所以它 PASS 并不能作为「run-all 有效」的证据。

## 5. 处置建议（待用户裁定，本文件只登记现状）

1. **不建议**给 `l4_diff_run.py` 补 `--emu mesen` 让 Mesen 腿真跑：#322 已裁定 Mesen2 不是真值
   （无法跑到 TAS 结局），复活它等于绕过该裁定。
2. 若仍需要「Rust vs 仿真器截图」的逐格对拍，应把该腿改接 FCEUX 产物（`shots_fceux/gen4/`）并重写
   锚字段（emu 侧 `mesen_sha256` → FCEUX 版本 sha），属独立工卡。
3. 最小动作（本次未做）：在 `l4_diff_run.py run-all` 入口对 emu 腿失败做 fail-loud 汇总
   （「emu 腿 21/21 失败 ⇒ 本次矩阵仅为历史缓存对照」），避免读者把 148/2/22 误当新读数。

## 6. 复现

```bash
cd /home/peng/workspace/metroid-decomp
python3 -c "import json;d=json.load(open('shots_rust/matrix.json'));print({k:d[k] for k in ('at','head','cases_total','cells_total','match','diff','blocked','pass','verdict')})"
# 期望 {'at':'2026-12-14T06:21:36Z','head':'599aa973…','cases_total':21,'cells_total':172,
#       'match':148,'diff':2,'blocked':22,'pass':148,'verdict':'not-pass'}
python3 tools/l4_diff_run.py run-all > /tmp/l4_runall.log 2>&1; echo "exit=$?"   # 期望 exit=1
grep -c "Mesen2 已退役" /tmp/l4_runall.log        # 期望 21（每用例一次）
grep -c "产物未更新"     /tmp/l4_runall.log        # 期望 ≥19（缓存复用）
python3 gates/cli.py l4                           # 现行判定腿：期望 PASS，21/151/0
```
