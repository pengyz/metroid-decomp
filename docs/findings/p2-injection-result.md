# P2 注入落地：oracle 驱动 NES 端口 2 的前后实证

> 任务 #161，落地已验收规格 [p2-injection-spec.md](../spec/p2-injection-spec.md) §3.4。
> 所有读数来自本机实跑（Mesen2 2.1.1+137ae7ce）；命令与产物路径在每节内给出。

## 0. 结论

| # | 结论 | 级别 |
|---|---|---|
| 1 | 改动后 oracle 能真正驱动端口 2：23000 帧回放里 `Joy2Status($0015)=0x88`（A+UP），与 inputlog 的 p2 列同帧对应；改动前同一场景 **23000 帧恒 0** | A |
| 2 | 两个条件缺一不可：run 级 `Nes.Port2.Type=NesController` + `emu.setInput(btn2, 0, 1)`（port=0/subPort=1）。两次 run 的隔离域 `settings.json` 实读可对照（前 `Port2=None`，后 `Port2=NesController`） | A |
| 3 | 注入机制端到端接通：合成用例在 `MainRoutine=3` 时同帧 P1 START + P2 A+UP，`MainRoutine` 当帧变 6（`GoPassword`），9 帧后 `GameMode=1` 进密码屏 | A |
| 4 | **整片回放在 f22450 附近不会进 `MainRoutine=6`**：该处重放已在 `MainRoutine=4`（标题轴），`PauseMode` 要求 `MainRoutine=3`。这是**负结果**，与规格 §4.1 的实测一致，不是注入失败 | A（负结果，已定界） |

## 1. 改动（两处，均在本卡写面内）

1. `tools/scenario_capture.lua`（2P 分支，:1107-1124）
   - 旧形：不喂端口 2，`joy2~=0` 时只打 `WARN 2P`，用例声明 `require_joy2` 才报错。
   - 新形：每帧 `pcall(emu.setInput, btn2, 0, 1)`（`port=0`、`subPort=1`）；`joy2==0` 时写空表（全松开）。
   - 删除 `warnedJoy2`、`WARN 2P`、`require_joy2` 报错分支与旧「Mesen 腿无法驱动端口 2」定谳注释。
   - 每帧都写（而不是只在 `joy2~=0` 的帧写）：与端口 1 的每帧写入同相位，避免「按住」状态跨帧残留。
2. `tools/scenario_run.py::prepare_run_dirs`（:972-983）
   - 从模板复制 `settings.json` 到 run 隔离域后，把 `Nes.Port2.Type` 置 `NesController`（只改隔离域副本，不动共享模板）。

边界：只改这两个文件；`oracle/` 下模拟器二进制、`crates/`、`rom/` 零改动。

## 2. 前证：改动前端口 2 恒 0（同一场景）

场景 `/tmp/p2pre.txt`：

```
name p2-inject-23000
frames 23000
inputlog movies/lordtom-metroid-100p.inputlog
watch 0015 Joy2Status
watch 0014 Joy1Status
watch 001d GameMode
watch 001e MainRoutine
```

命令与读数：

```
$ python3 tools/scenario_run.py run /tmp/p2pre.txt --timeout 1600
  frames: 23000 trace_lines: 23000 captures: 0 shots: 0 wall: 394.4s
```

- `Joy2Status` 非零帧 = **0 / 23000**（全表扫描）。
- f22450 `j1=0x00 j2=0x00 mode=1 main=4`；f22453 `main=1`；f22461 `mode=0 main=2`。
- 该 run 的隔离域 `settings.json`：`Port1=NesController`、**`Port2=None`**。
- 产物（已被后一次 run 归档）：`analysis/traces/.archive/p2-inject-23000-20261127-234243`；比对副本 `/tmp/p2pre.frames.jsonl`（sha256 `6274dc89b654a860efd62d0d5cb2601e1f3f6619df02adb73ed883e90d101cfe`）。

## 3. 后证：改动后 `Joy2Status=0x88`（同一条命令、同一场景）

```
$ python3 tools/scenario_run.py run /tmp/p2pre.txt --timeout 1600
  frames: 23000 trace_lines: 23000 captures: 0 shots: 0 wall: 394.8s
```

- `Joy2Status` 非零帧 = **1 帧**：f22452 `j1=0x10 j2=0x88 mode=1 main=1`（f22453 起 `j2=0`）。
- 该 run 的隔离域 `settings.json`：`Port1=NesController`、**`Port2=NesController`**（与 §2 的 `None` 直接对照）。
- 产物：`analysis/traces/p2-inject-23000.frames.jsonl`（sha256 `a5542baa60eb3b6d93aba04961f605d6b0aa4d14adedb0945bfe5b686baf3657`）。
- 读取相位：inputlog 记的 p2 事件帧是 22450，ROM 在 **f22452** 才读到 `Joy2Status=0x88`（晚 2 帧）。同源现象见规格 §4.1（从 `cp-020000` 起跑时晚 1 帧）——晚几帧取决于起跑相位，结论一致：读取晚于注入帧，不是丢键。

## 4. 机制正证：合成 PauseMode 用例

场景 `/tmp/p2-pause.txt`（`frames 700`，`inputlog /tmp/p2-pause.inputlog`）——把影片 inputlog 的 **f500-501** 两帧覆盖成 `10 88 00`（P1 START + P2 A+UP），其余帧原样：

```
$ python3 tools/scenario_run.py run /tmp/p2-pause.txt --timeout 500
  frames: 700 trace_lines: 676 wall: 23.4s
```

状态转移（`analysis/traces/p2-pause-700.frames.jsonl`，sha256 `42c925459b6df232443969289781513b7457bbf3310c9ffc11f2a0b989513f8c`）：

```
f466  main=3 (GameEngine)
f501  j1=0x10 j2=0x88 main=3
f502  main=6            ; GoPassword 当帧生效
f511  mode=1 main=6     ; 密码屏（CreditPageNumber 全程 0）
```

与规格 §4 的 `probe160pause4`（f501→6、f510→密码屏）**差 1 帧**，是同一读取相位差；机制一致：`Joy2Status & (A|UP)` 在 `PauseMode` 里被消费。

## 5. 为什么整片 f22450 不进密码屏（定界，不是失败）

- 23000 帧的 `MainRoutine` 分布：`0:21 1:13 2:4 3:4639 4:17186 5:0 6:0 7:0 8:869` ⇒ 绝大部分时间在 **4（标题/密码轴）**。
- `GoMainRoutine ; 07:C114` 的 START 分支只有 `MainRoutine==3 (GameEngine)` 时才把 `MainRoutine` 置 `PauseMode`；f22452 的 START 发生在 `main=4`，走的是标题轴（`main 4→1`），`PauseMode` 根本没被调用。
- 这与规格 §4.1 的实测逐项一致（`probe160reset`：f22450 `main=4`、f22451 `j2=136`、`main` 不切 6）。
- ⇒ 卡面第 3 条「f22450 附近进 `MainRoutine=6`」在本仓现有 emu 回放里**不成立**，原因不是 P2 注入，而是重放在 f5266（Game Over）之前的早分歧已把画面带到标题轴。替代口径：**注入命中（§3）+ 机制正证（§4）**；整片 11 次事件是否真切屏，要等 f1574/f1884 那一族输入分歧修完再验。

## 6. 回归

- `python3 tools/l4_diff_run.py run-all`（21 案全量，`shots_rust/matrix.json`）：

  ```
  {"cases_total":21,"cells_total":172,"match":171,"diff":1,"blocked":0,
   "head":"becd82be23c8785fdfe3c48ecbce65dd1196faca","dirty":null,
   "at":"2026-11-27T15:30:00Z"}
  ```

  与改动前同形（171 match / 1 diff / 0 blocked）；21 个用例的 p2 列全为 0，端口 2 接手柄不改变任何输入 ⇒ 短用例画面逐点不变。
- `python3 gates/cli.py check` → `SUMMARY: PASS=24 FAIL=0 SKIP=3 TOLERATED=1`、`CHECK: PASS（8.47s）`。

## 6.1 计费说明（为什么这组改动不影响现有矩阵）

`Port2.Type` 从 `None` 改成 `NesController` 只影响「模拟器是否把端口 2 的数据锁存进 `$4017`」；所有短用例的 p2 字节都是 0，`Joy2Status` 仍是 0，因此像素面不变。真正被改变的是带 p2 列的 TAS 回放（本卡 §3 的 23000 帧场景）。

## 7. 未覆盖 / 后续

- 本次只跑到 23000 帧，**只覆盖 11 次 p2 事件里的第 1 次**（22450；其余 45740/64584/68935/77268/78025/91033/91789/97496/100475/105808 在 23000 帧之外）。整片验证需 120540 帧回放（约 34 min/次），属后续卡。
- 首帧 reset 语义未改：仍 `reset_semantics=power_on_only`（规格 §5.3 的取舍，不在本卡范围）。
- 未测 fourscore/扩展 subPort 组合。

## 8. 复跑清单

```bash
# 前/后对照（同一命令；改动前后各跑一次）
python3 tools/scenario_run.py run /tmp/p2pre.txt --timeout 1600

# 机制正证
python3 tools/scenario_run.py run /tmp/p2-pause.txt --timeout 500

# 读数
python3 - <<'PY'
import json
rows=[json.loads(l) for l in open('analysis/traces/p2-inject-23000.frames.jsonl')]
print('Joy2 非零帧', [(r['f'], r['w']['Joy2Status']) for r in rows if r['w']['Joy2Status']])
PY

# 回归
python3 tools/l4_diff_run.py run-all
python3 gates/cli.py check
```
