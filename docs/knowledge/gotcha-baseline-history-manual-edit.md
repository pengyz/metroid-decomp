---
type: gotcha
title: 手工改 baseline_history.jsonl 会被 rom-integrity 判「基线文件被手工改动」，必须走 baseline update 追加同值更正条目
date: 2026-12-15
status: confirmed
---

## 现象

订正已入账条目的 `reason` 文案时，直接改 `data/status/baselines/baseline_history.jsonl` 的一行
（哪怕只改「4 测」→「5 测」这种字面），下一轮 `gates/cli.py check` 立刻红：

```
[FAIL] rom-integrity  data/status/baselines/baseline_history.jsonl: sha256 不符（锚点 4334860cfdee… 实际 0f944e36a546…）【基线文件被手工改动】
```

更坑的是：`git checkout -- data/status/baselines/baseline_history.jsonl` **不能**恢复它——文件若已被
`git add` 进 index，checkout 只把工作树恢复到 index 版本（仍是改动版），必须
`git restore --source=HEAD --staged --worktree <file>`。

## 为什么

`baseline_history.jsonl` 与 `baseline.json` 都登记在 `data/status/baselines/SHA256SUMS` 锚点里，
`rom-integrity` 门逐文件比 sha256。唯一合法写入口是 `gates/cli.py baseline update`：它追加条目、
回写 `baseline_sha256`、并同步 `SHA256SUMS` 锚点。手工编辑绕过锚点登记，门就把它当篡改。

历史条目的文案订正**不允许原地改**，只能追加一条同值更正条目（仓库已有先例：`rust_test_count`
1491→1491「证据计数更正为 1/4/7/4……以本条为准」），让后一条覆盖前一条的口径，同时保留审计链。

## 何时使用

- 发现已入账 reason 有笔误/计数错（如「4 测」实为 5 测），想改历史行时 ⇒ 停下，改用
  `python3 gates/cli.py baseline update --metric <m> --value <同值> --reason "…（上一条 X 系笔误，以本条为准）…；确认无回退"`，
  并把生成的 `SHA256SUMS` 一起提交。
- 提交被 `rom-integrity` 拦、且改动只碰 `data/status/baselines/*` 时，先查是不是手工编辑过；
  恢复用 `git restore --source=HEAD --staged --worktree`，不要 `git checkout --`。

## 证据指针

- commit `57add397`（`docs(spec): sound S2 复核订正…`）：追加同值更正条目（rust_test_count 1503→1503，
  reason 5 测）并同步 `SHA256SUMS`；提交信息记录了「确认无回退：rust_test_count 仍为 1503」。
- 复现命令：`python3 gates/cli.py baseline update --metric rust_test_count --value 1503 --reason "…"`；
  随后 `python3 gates/cli.py rom` 输出
  `4 个锚点文件 sha256 一致（rom/Metroid (USA).nes=e6e6b7014685adae…；baseline.json 纳入 sha 锚点管理）`。
- 先例条目：`data/status/baselines/baseline_history.jsonl` 中 2026-12-15T01:06:03+00:00 的
  `1491 → 1491`「证据计数更正为 1/4/7/4」。
- 失败原文见本轮 commit 前的 `gates/cli.py check` 输出：`CHECK: FAIL —— rom-integrity`。
