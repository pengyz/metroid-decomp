# 落库与证据可复现性审计（done ≠ 落地）

> 审计卡：#411
> 审计时间：2026-12-05
> 审计树：`HEAD=5f081175`（`docs(findings): #408 §1 表内残留『唯一写点』更正...`）
> 结论：**最近 10 张 done 卡中，6 张的最终产物已在 master 祖先链；4 张存在「最终产物只 staged/未提交」或「只改了一部分」的落地缺口。**
> 证据目录规范见 §4；`/tmp` 依赖见 §5。本文件只做审计与规范，不改任何代码/门禁/cases/tools。

## 0. 结论（先看这里）

| 类别 | 卡 | 事实 |
|---|---|---|
| 已落地 | #393 | 代码 commit `fbd03f76` 在 master 祖先链 |
| 已落地 | #395、#397 | 文档 commit `329120a7` 在 master 祖先链 |
| 已落地 | #400 | 文档 commit `542e312d` 在 master 祖先链 |
| 已落地 | #405 | 文档 commit `33578ee6` 在 master 祖先链 |
| 已落地（部分） | #406 | 采集器 commit `fa4554d4` 已入链；**gen2 资产 79 个文件只 staged，未提交** |
| 已落地 | #408 | 文档 commit `a99f540f`/`5f081175` 在 master 祖先链 |
| **未落地** | #402 | `docs/spec/f467-content.md` 在 `542e312d` 有旧版；当前修订仍是 **`M`（工作树修改，未提交）** |
| **未落地** | #404 | `docs/findings/f467-first-writer.md` **staged（`A`）但无任何 commit** |
| **未落地** | #407 | `docs/spec/l4-capture-phase.md` **staged（`A`）但无任何 commit** |
| **未落地（资产）** | #406 | `shots_fceux/gen2/` **79 个文件 staged，未提交**（工具代码已落地） |

> 这里的「未落地」不是指卡没验收，而是指**验收时的最终产物不在 `master` 历史里**——换一个干净 clone 即复现不到，`done` 只存在于看板与当前工作树。

## 1. 最近 10 张 done 卡的逐卡核对（A）

### 1.1 卡的选取

按任务号取最近 10 张 `done` 卡（#409 是 in_progress、#410 是 pending、#411 是本审计卡，不计）：

#393、#395、#397、#400、#402、#404、#405、#406、#407、#408。

### 1.2 核对方法

对每张卡，先找它的最终产物（文档/代码/资产），再用：

```bash
cd /home/peng/workspace/metroid-decomp
git merge-base --is-ancestor <commit> master; echo "ancestor_rc=$?"
git log --oneline --all -N -- <path>
git status --porcelain -- <path>
```

判定：
- `ancestor_rc=0` + 文件在该 commit 中 + 工作树无 `M/A/??` ⇒ **已落地**；
- `ancestor_rc=0` 但工作树有 `M` ⇒ **旧版落地、最终版未落地**；
- 无 commit、仅 `A`/`??` ⇒ **未落地**；
- 代码已落地但资产只 staged ⇒ **部分落地**。

### 1.3 逐卡表

| # | 卡标题 | 最终产物 | commit / 状态 | `merge-base --is-ancestor` 结果 | 判定 |
|---:|---|---|---|---|---|
| 393 | frame boot 寄存器簇 typed 化 | `crates/legacy-core/src/frame/boot.rs`（+57/−26） | `fbd03f76` | `rc=0` | ✅ 落地 |
| 395 | L4 余 7 格定界规格 | `docs/spec/l4-remaining-cells.md` | `329120a7` | `rc=0` | ✅ 落地 |
| 397 | f467 5B 规格 | `docs/spec/f467-fix-plan.md` | `329120a7` | `rc=0` | ✅ 落地 |
| 400 | frame 域内存退役面 | `docs/design/memory-retirement-frame.md` | `542e312d` | `rc=0` | ✅ 落地 |
| 402 | f467 内容根因 | `docs/spec/f467-content.md` | 旧版 `542e312d`；当前 `M` | 旧版 `rc=0`；工作树 `M` | ❌ 最终版未落地 |
| 404 | f467 首写者 | `docs/findings/f467-first-writer.md` | 无 commit；`A`（staged） | 无 commit 可核 | ❌ 未落地 |
| 405 | L4 G2/G1 第一批 | `docs/findings/l4-cells-round2.md` | `33578ee6` | `rc=0` | ✅ 落地 |
| 406 | G5 重录 | `tools/fceux_capture.py` / `shots_fceux/gen2/` / `docs/findings/l4-capture-g5.md` | 工具 `fa4554d4`（`rc=0`）；gen2 + doc 无 commit，`A` | 工具 `rc=0`；资产无 commit | ⚠️ 部分落地 |
| 407 | G2 相位口径 | `docs/spec/l4-capture-phase.md` | 无 commit；`A`（staged） | 无 commit 可核 | ❌ 未落地 |
| 408 | G1 fixture 定界 | `docs/findings/l4-elevator-round1.md` | `a99f540f`、`5f081175` | `rc=0` | ✅ 落地 |

复跑表（原样）：

```bash
cd /home/peng/workspace/metroid-decomp
for h in fbd03f76 329120a7 542e312d 33578ee6 fa4554d4 a99f540f 5f081175; do
  printf '%s ' "$h"
  git merge-base --is-ancestor "$h" master && echo ancestor || echo NOT
done
```

期望输出：全部 `ancestor`。实测 2026-12-05：全部 `ancestor`。

### 1.4 关键判据：staged ≠ landed

`git status --porcelain` 当前只有 `A` 与 `M`，**没有任何 `??`**：

```
 M docs/spec/f467-content.md
A  docs/findings/f467-first-writer.md
A  docs/findings/l4-capture-g5.md
A  docs/spec/l4-capture-phase.md
A  shots_fceux/gen2/...（79 个文件）
```

`A` 是「已进 index、等 commit」；对干净 clone 来说这些文件**不存在**。因此：
- 「卡 done」+「文件存在」+「测试通过」三件事同时成立，仍可能 **clone 后复现不到**；
- 审计判据必须包含 `git merge-base --is-ancestor <commit> master` 与 `git status --porcelain -- <path>` 两项，不能只看文件在不在。

## 2. 工作树未跟踪/未提交产物清单（A）

### 2.1 属于已 done 卡的 staged 产物

| 卡 | 路径 | 数量 | 状态 |
|---|---|---:|---|
| #404 | `docs/findings/f467-first-writer.md` | 1 | `A` staged |
| #406 | `docs/findings/l4-capture-g5.md` | 1 | `A` staged |
| #406 | `shots_fceux/gen2/`（含 matrix/prov/capture lua/ram/35 png） | 79 | `A` staged |
| #407 | `docs/spec/l4-capture-phase.md` | 1 | `A` staged |

复算：

```bash
cd /home/peng/workspace/metroid-decomp
git diff --cached --name-only | grep -E 'f467-first-writer|l4-capture-g5|l4-capture-phase|^shots_fceux/gen2/' | wc -l
# 期望 82（3 单文件 + 79 gen2）
git diff --cached --name-only | grep -c '^shots_fceux/gen2/'
# 期望 79
```

### 2.2 属于已 done 卡的未提交修改

| 卡 | 路径 | 状态 | 说明 |
|---|---|---|---|
| #402 | `docs/spec/f467-content.md` | `M` | 卡内最终修订未提交；HEAD 中只有旧版（`542e312d` 里的内容） |

复算：

```bash
git status --porcelain -- docs/spec/f467-content.md
# 期望 " M docs/spec/f467-content.md"
```

### 2.3 不属于本卡的当前脏项

- 审计时工作树还有他人的 `crates/` 等改动；本表只列「属于已 done 卡」的产物，不把他人脏项算作未落地。
- 本次审计**没有** `git add`/`git commit` 这些产物；落地应由对应卡的 owner 补 commit（或 PMO 统一批量入库），审计卡不改别人交付。

## 3. done≠落地 的跨卡风险

1. **干净 clone 复现失败**：文档/资产不在 `HEAD`，`git clone` 后 `docs/spec/f467-content.md` 是旧版、gen2 资产不存在、#404/#407 文档不存在。
2. **证据链断裂**：后续卡引用 `analysis/verify/404/...` 或 `shots_fceux/gen2/...` 时，干净树上没有这些输入。
3. **看板绿 ≠ 仓库绿**：`team tasks` 显示 done，但 `git log` 无对应 commit；审计/交接会误判。
4. **回滚不可用**：没有 commit 就没有可回退点；只能靠工作树，误删即丢。

## 4. `analysis/verify/<卡号>/` 证据目录规范

### 4.1 目标

每张卡的证据必须满足：**换一台机器，只按该目录的 `README.md` 和 `commands.sh` 就能重跑并逐字节核对。**

### 4.2 必备结构

```text
analysis/verify/<卡号>/
  README.md          # 结论、输入、命令、输出、sha、未覆盖边界
  commands.sh        # 可复跑命令（set -eu，路径相对仓库根）
  inputs/            # 小输入；大文件只放 manifest 指针
  outputs/           # 原始输出（json/tsv/log/png）
  SHA256SUMS         # 对 inputs/ + outputs/ + commands.sh 的 sha256
```

### 4.3 每卡模板

```bash
#!/usr/bin/env bash
set -eu
cd "$(dirname "$0")/../.."   # 仓库根
CARD=NNN
OUT=analysis/verify/$CARD
mkdir -p "$OUT/outputs"

# 1) 记录树与输入锚
git rev-parse HEAD > "$OUT/outputs/tree.txt"
sha256sum rom/"Metroid (USA).nes" > "$OUT/outputs/rom.sha256"

# 2) 实际命令（原样，不要伪命令）
python3 tools/<tool>.py ... > "$OUT/outputs/result.json"

# 3) 生成清单
( cd "$OUT" && find inputs outputs commands.sh -type f -print0 | sort -z | xargs -0 sha256sum > SHA256SUMS )
```

`README.md` 最小模板：

```markdown
# <卡号> <标题> 证据

## 结论（一行）
## 输入
- 树：<commit>
- ROM sha256：...
- 影片/场景：...
## 命令
见 `commands.sh`；关键命令与预期输出：
## 输出
- `outputs/result.json`（sha256 ...）：关键行 ...
## 未覆盖
- ...
```

### 4.4 落地方式（重要）

`analysis/` 在 `.gitignore:25` 被忽略：

```bash
git check-ignore -v analysis/verify/404/rust_t404.log
# .gitignore:25:analysis/	analysis/verify/404/rust_t404.log
```

因此：
- **默认**：`analysis/verify/<卡号>/` 是本地证据，不入库；
- **要入库**：必须显式 `git add -f analysis/verify/<卡号>/`（只对关键卡），或把 `SHA256SUMS`/manifest 复制进 `docs/`；
- 只写 `README.md` 在 `analysis/` 里而不 `add -f`，等于没落地。

本审计建议：**每张卡至少把 `README.md` + `SHA256SUMS` + 关键 result.json `git add -f` 入库**；大 PNG 可只留 sha。

## 5. `/tmp` 依赖清单（A）

### 5.1 现状

| 卡 | 只在 `/tmp` 的证据 | 当前存在？ | 影响 | 补落库建议 |
|---|---|---|---|---|
| #397 | `/tmp/f397.json`（TAS 首分歧 JSON）、`/tmp/g397`（干净 worktree） | JSON 在；worktree 已删 | 文档引用读数但原始 JSON 不在仓库 | 复制 JSON 到 `analysis/verify/397/outputs/`；worktree 可重建 |
| #400 | `/tmp/g400src`、`/tmp/frame_sites400.csv`、`/tmp/gen400clean.py` | 都在 | 扫描脚本已内嵌 doc §9；CSV 未入库 | 复制 CSV 到 `analysis/verify/400/` |
| #402 | `/tmp/r401b/rust.state.jsonl`、`/tmp/r401c/*`、两个 report | 都在 | f467 内容读数依赖这两个树，doc 只给路径 | 复制 state/report 到 `analysis/verify/402/` |
| #404 | `/tmp/g402`、`/tmp/t404.log`、`/tmp/f404/writes.tsv` | 都在 | 已复制到 `analysis/verify/404/` | 无需补，确认副本 sha |
| #405 | `/tmp/pj.csv`、`/tmp/emud1430.ram.txt`、`/tmp/emuel.ram.txt`、`/tmp/el.lua` | 都在 | G2/G1 逐帧表依赖这些临时表 | 复制到 `analysis/verify/405/` |
| #407 | `/tmp/g407shots`（Rust f1429/1430/1431/2390 图） | 在 | 文档命令可重生成；原始图未留 | 至少复制 f1429/f1430/2390 三张到 `analysis/verify/407/` |
| #393 | `/tmp/g393`（worktree） | 已删 | 代码已入链，证据靠 commit 与测试 | 无需补 |

### 5.2 判定

- 6 张卡有 `/tmp` 证据依赖；其中 #404 已复制、#397/#400/#402/#405/#407 未复制。
- `/tmp` 会在重启/清理后消失；**只在 `/tmp` 的证据 = 不可复现**。
- 本审计不复制大文件（边界只写文档+analysis 索引），只在 §5.1 给补落库建议与目标路径。

## 6. 边界与未覆盖

- 本卡只写 `docs/design/evidence-archive.md` 与 `analysis/verify/README.md` 索引；没有改任何 `crates/`、`cases/`、`tools/`、`.gitignore`。
- 没有替其他 owner 提交 staged 产物；「未落地」是事实记录，不是自动修复。
- 没有验证每个 staged 文件内容是否与卡内最终读数一致（只核路径/状态/sha）；内容正确性由各卡复核负责。
- 没有把 `/tmp` 文件复制进仓库（避免越界写 analysis 大文件）；建议见 §5。
- `git status` 是审计时快照；若之后有人提交，§2 表会变，复跑命令见 §1.2/§2.1。
