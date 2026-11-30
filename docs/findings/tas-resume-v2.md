# `--resume` 两腿工件世代配对校验（#231）

## 1. 现状（改前）

`--resume` 只校验 **rust 腿锚**（`_check_resume_anchor`，`tools/tas_replay_diff.py:1110`）：
HEAD、`rust_screenshot` sha、帧数、rust 帧表 sha；任一变化即「段结论失效」。emu 段工件
（`out/emu/seg-<a>-<b>.jsonl`）只被拷贝落盘，段结论里只留 `sha256_agg_emu`（窗口聚合），
**没有文件级指纹，也没有与 rust 腿成对的键**。于是「emu 段换成另一世代、rust 腿未变」时
resume 会静默沿用旧段结论——正是 f22895 那类假分歧的温床。

顺带发现分段路径的既有缺陷：`write_coverage`（:1362）引用未定义的 `update_frames`，
`axis=updates` 的分段跑在写 coverage 时 `NameError`（本次修复）。

## 2. 改动

- 段结论新增 `emu_artifact = {file, sha256, size, mtime, rows}` 与
  `pair_key = sha16(rust_anchor_sha + ":" + emu_sha256)`（`_pair_key`/`_emu_artifact`）；
- 新增 `_check_resume_pairing`：对每个 pass/diverge 段复核
  ① `emu_artifact` 存在（旧格式 coverage 一律拒）；
  ② 文件存在且 sha/size 与记录一致（被换世代 ⇒ 点名该段与两侧指纹）；
  ③ `pair_key` 与「当前 rust 锚 + 磁盘 emu sha」重算一致（两侧不同代 ⇒ 拒）；
  任一不满足 `ReplayError` ⇒ `rc=2`。
- 现有 6 条锚测试不动；新增 3 条（接受匹配世代 / 换世代拒绝并点名 seg / 缺工件拒绝），
  红→绿：改前 3 条 FAILED（函数不存在），改后 `9 passed`。

## 3. 实跑证据（2400 帧窗口，`--segments 1200`）

```text
首次全跑：rust 1.5s；seg0 pass 31.9s；seg1 diverge 31.7s 首分歧 f1861 $0401（8B）
resume：0.505s，seg0/seg1 均「已完成（--resume 跳过）」，rc=0
换世代（改 emu/seg-001200-002400.jsonl 内容）：
  rc=2  FAIL: emu 段工件世代不匹配：seg1 [1200,2400) 记录 sha e5ca1ae9691282a8/655986B，
       磁盘上现在是 b496725a81108b90/655989B
换回：rc=0（两段跳过）
```

coverage 里记录（节选）：`seg0 pair_key fc4f69f9d472dac0`、`seg1 pair_key d3c41921e06052eb`；
两侧指纹 = rust 锚（HEAD+二进制+帧表 sha）+ emu 文件 sha/size/mtime。

## 4. 回归

- `python3 -m pytest tools/tests/test_tas_resume_anchor.py -q` → **9 passed**；
- `python3 gates/cli.py check` → PASS=24 FAIL=0 SKIP=3 TOLERATED=1（16.66s）；
- 2400 帧真实续跑见 §3。

## 5. 未覆盖 / 边界

- `mtime` 只记录不比较：内容 sha 才是判据，mtime 供人工比对；
- 段结论里既有 `sha256_agg_emu`（窗口聚合）未删除，仍作对照，但 resume 以文件 sha 为准；
- rust 腿仍整片不分段（既有已知限制），本卡未动。
