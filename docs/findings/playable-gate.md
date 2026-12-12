# T1 可玩门：一条命令跑结局并判定（#542）

> 判据用 T1 不变量，不做截图肉眼判断：`AtEnding`（`$6883`）!= 0 表示结局场景开始，
> `EndingType`（`$6872`）∈ 1..=5 为合法档位（`refs/m1disasm/SRC/constants_ram.asm:1243` 等）。
> `IsCredits`（`$007B`）作为附加观测，不单独决定 PASS。

## 一条命令

```bash
python3 tools/playable_gate.py --inputlog movies/lordtom-metroid-100p.inputlog
# 负例（人为截断）：
python3 tools/playable_gate.py --inputlog movies/lordtom-metroid-100p.inputlog --frames 600
```

内部：用 `movie_import.read_inputlog` 读 `p1` 键位 → 生成 `rust_screenshot --schedule` 文本
（joy 只写变化帧）→ 跑 `target/release/rust_screenshot --state-out`（2.4 GiB JSONL，`w.wram` 为
`$6000-$7FFF`）→ 逐帧读 `$6883/$6872/$7B` 判 PASS/FAIL/UNREACHED。

## 退出码与输出

| 退出码 | verdict | 条件 |
|---|---|---|
| 0 | PASS | 出现 `AtEnding!=0` 且 `EndingType∈1..=5` |
| 1 | FAIL | 出现 `AtEnding!=0` 但 `EndingType` 不在 1..=5 |
| 2 | UNREACHED | 帧预算内未进结局；超时（rc=124）/崩溃/状态缺 `w.wram` 同归此类，stderr 给 rc 与最后帧 |
| 3 | — | 输入 log 不存在等环境错误 |

stdout 一行 JSON：`{"verdict": ..., "first_ending": {"frame", "at_ending", "ending_type", "is_credits"}, "last_frame", "rc", "frames", "workdir"}`。

## 实跑读数（本机，release）

| 场景 | 命令 | 结果 | 耗时 |
|---|---|---|---:|
| 负例：截断 600 帧 | `--frames 600` | `UNREACHED`，last_frame=600，rc=0 | 0.33s |
| 冷启动整片 120540 帧 | 默认 | `UNREACHED`，last_frame=120540，rc=0 | 67.9s |

**为什么当前整片是 UNREACHED**：与 #472/#539 同因——Rust 在 f467 门/区首分歧后未走到结局
（`$74` 停在 0），所以结局不变量不会出现。这是工具如实报告，不是吞错；一旦通关修复落地，
同命令会给出 PASS 与首证据帧。**PASS/FAIL 分支**由合成状态单测覆盖（`AtEnding=1,EndingType=3`→PASS；
`EndingType=9`→FAIL），不依赖能否真通关。

## 单测

```bash
python3 -m pytest tools/tests/test_playable_gate.py -q   # 6 passed
```

覆盖：PASS/FAIL/UNREACHED、首证据帧、调度表去重与零输入、inputlog 注释行、缺 `wram` 必须报错
（不得静默判 UNREACHED）。

## 边界

- 只新增 `tools/playable_gate.py`、`tools/tests/test_playable_gate.py`、本文件；crates 零改动。
- 超时/崩溃不吞错：退出码 2 + `rc` + `last_frame` + stderr 末三行。
- 不属于本卡：通关修复、T2 事件轴、整片对拍（见 #539）。
