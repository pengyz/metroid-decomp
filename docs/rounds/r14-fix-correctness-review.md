# R14 对抗复核：`595d106f`（#579 位互换 / #550 roster / 复核 errata）

- 日期：2026-12-14
- 复核对象：`595d106f`——相对 `4a768421` 的 10 文件改动。（复核时的初版提交已被 Amend 重写为 `595d106f`；
  旧 hash `26c08795` 仍能以 `git cat-file -t 26c08795` 打开（dangling），但不在 master 线上，勿作依据。）
- 更正落点：`595d106f`（R13 §7 重写 + 各文档更正）+ `c2884d2d`（本文件 + hash 替换）+ `4326d03d`（旧 hash 标注）。
- 复核方式：**两名独立 verifier 子代理**（证伪立场，非实施方），只读复核；证据各自从 ROM 字节 /
  `reference/seed/metroid.asm` / 仓库现状重导，不采信 commit message 自述。
- 结论：**代码部分 partial、文档部分 fail**。R13 §7 的处置表有三处失实（含一处引用不存在的提交），
  已在本轮全部更正；代码侧的两处 reviewer 发现（文档算术残留、注释误导）同轮修掉。

## 1. 裁决摘要

| 复核员 | 范围 | 结论 | 主要发现 |
|---|---|---|---|
| v-r14-core | 代码（C1–C5） | **partial** | C1/C2/C4 pass；C3 文档算术残留（3+2=5≠6、删 3 写成删 2）；C5 注释「同下标」误导、commit message 的「敌命中」属第三方命名未自证 |
| v-r14-docs | 文档（D1–D5） | **fail** | D4 致命：R13 §7 以**不存在的提交** `09b4e85e` 当证据；sound 文档 TL;DR/§2 表未行内更正；§7 把 C 级假设升级为「已证」 |

## 2. 代码复核（v-r14-core）

| 项 | verdict | 独立重导的证据 |
|---|---|---|
| C1 位值 | **pass** | ROM 直读 off=16+7*0x4000+(a-0xC000)：`07:CBB0=A9 04`、`07:CBB4=A9 10`、`07:CBC6=A9 01`；`07:D387=4C C6 CB`、`07:D3A5=4C B4 CB`；`CBE8 ORA $680,X` 且 X=1 ⇒ `$0681`。新测试把位改回旧值必红。 |
| C2 RAM 域 | **pass（更正，非等价）** | `raw.rs:24/68` → `ram[a&0x7FF]`；`raw.rs:108/121` → `wram[(addr-0x6000)&0x1FFF]`。旧 release 下 `0x05D2` 落 `wram[0x5D2]` = CPU `$65D2`（`RoomRAMB $6400-$67FF`），与 `$05D2` 是两个数组（`state.rs:105-108`）；debug 下 usize 减法下溢 panic 属实。玩家不可观测（无 `weapon_wave_dir()` 读者），但旧码污染 RoomRAMB。 |
| C3 电梯 roster | **partial** | 字节 `$D8F6=A9 01`、`$D8FA=20 3F C4`、`$D903=20 47 C4`、`$D906=20 B0 C8`、`$D909=20 BB C8`；核内确 2 处。**但** `elevator-y-2px.md` 仍写「删 2 处 / 3+2=5 门」而 `13f6f8b9` 父版断言 `bank_only+3` ⇒「删 3 处 / 3+3=6 门」，算术自相矛盾；`len==bank_only` 能抓「+1 门」但不建模 2 vs 3。 |
| C4 回归 | **pass** | `cargo test -p legacy-core --lib`：1262 passed / 0 failed；`gates/cli.py check` PASS=25 FAIL=0 SKIP=3 TOLERATED=1；全仓 `or_sfx_sq1_init(` 9 处逐条对位无 0x04 残留。 |
| C5 反向找茬 | **partial** | `memory.rs` 初版「同下标」字面真但易误读（同下标≠同存储）；「敌命中」取自 refs `constants.asm:159` 的 `sfxSQ1_EnemyHit`，未自证；commit message 写 PASS=24 而实测 25（初版 commit 的那次 check 确有 staged-surface FAIL，属过程数）；`$D8F5` 起点为 `BCC` 操作数。 |

## 3. 文档复核（v-r14-docs）

| 项 | verdict | 独立重导的证据 |
|---|---|---|
| D1 电梯文档 | **partial** | 字节同上；`bank-switch:62` 的 `1+1+1=3` 仍成立（`ScreenNmiOff($C45D)` 亦经 `$C43D`，`init_bank2 $C583 jsr $C45D`），与「两处 WaitNMIPass_」不矛盾——但 `elevator-y-2px.md` 数量/算术未同步（同上 C3）。 |
| D2 sound 文档 | **partial** | `0x3d9c($BD8C)`=`17 00 f0 02 05 b9 b0 00 b0 76 b0 15 b1`=Intro、`0x3d8f($BD7F)`=`…AC C5 AD F5 AC 8E AE`=End ⇒ f4=Intro 属实；`2401–3300=900` 自洽但正文表 `:128` 仍写 2401–3600；`handler.rs:420/:433` 与 ROM 一致；TL;DR `:42/:46`、`:258` 未行内标注更正 ⇒ 读者层矛盾（AGENTS §3.6 要求原地标注）。 |
| D3 bank 文档 | **partial** | `$C8B0` 体逐字节一致；§4.1 的「未决/只登记互斥/读数待执行」成立；但「与 FC 永久 −1 同向」属结论性表述，且范围起点 `$D8F5`（实为 `$D8F6`）。 |
| D4 R13 §7 | **fail** | `git cat-file -t 09b4e85e` → `Not a valid object name`，`git log --all`/reflog 无此提交 ⇒ 「seam 修正让 FC 可见」无据；「文档更正表」实为 `128affd5` 所加，非本 commit；「#573 已证横房 $FC≡0」与 R13 §5 的 C 级假设矛盾（#573 证的是「本 TAS 自 f484 分叉后从未到达竖滚写点」）；行 1 的 `:315` 实为 `deferred_screen_on`（改动点 `:316`）。 |
| D5 全局 | **pass** | `SUMMARY: PASS=25 FAIL=0 SKIP=3 TOLERATED=1`、`CHECK: PASS`；`docs-links` 997 md / 172 links 全有效（含新链 `../rounds/r13-fix-correctness-review.md`）；layer-ledger/semantic-purity RED 与 check 一致。 |

## 4. 处置（全部落在 `595d106f`）

| 发现 | 处置 |
|---|---|
| A-1 以不存在的 `09b4e85e` 当证据 | **撤回**：R13 §7 改为「未修，仅挂账」并写明 `git cat-file -t` 复现；seam 根因读数并入 bank 文档 §4.1 |
| A-2 电梯文档「删 2 / 5 门」矛盾 | **已改**：统一为「删 3 处 / 3+3=6 门」，与 `13f6f8b9` 父版断言一致；§2 补「不是两处各压 1 门（那样只有 5 门）」 |
| A-3 sound 文档 TL;DR/§2/§7 未更正 | **已改**：TL;DR 三行加行内「【2026-12-14 更正】」；`2401–3600` → `2401–3300`（并注明行计数不可复现、降 B）；§1 标题加历史主张标记；§7 边界行重写 |
| B-1 范围起点 `$D8F5` | **已改**：全部改为 `$D8F6` 并注明 `$D8F5` 是上一行 `BCC` 的操作数 |
| B-2 `§7` 把 C 级假设升为「已证」 | **已改**：降回「本 TAS 内不可达（`$FC` 全程 0）」，明确**不**等于 ROM 语义上恒 0 |
| C 注释「同下标」误导 | **已改**：写清「下标相同但落到另一个数组 `RoomRAMB $6400-$67FF`（CPU `$65D2`）」 |
| C 「敌命中」第三方命名 | **commit message 已注明**「仅为 refs 线索，未自证，故代码只引地址」 |
| C commit 写 PASS=24 | **amend 后写 PASS=25**，并注明初版那次 check 确有 staged-surface FAIL（过程数） |

## 5. 教训（写入本轮纪律）

1. **引用 commit 前必须 `git cat-file -t` 验存**——本次唯一 A 级事故是「按记忆写 hash」。复核文档里的每个
   hash 都要能被 `git show` 直接打开，否则等同伪造证据。
2. **算术一致性单独自查**：`3 门 + 2 处 = 5 门` 却写 `6 门` 这类错误，reviewer 一眼可见、实施方反复漏。
   凡文档里出现「N 处 / M 门 / K 帧」，把等式写出来验一遍。
3. **原地更正要连 TL;DR 一起改**：AGENTS §3.6 要求保留历史主张，但「保留」不等于「正文与新结论并存而不标注」。
4. **commit message 的过程数（PASS=N）** 若与最终提交 tree 不一致，要么 amend、要么在正文标注「初版 N（含 X FAIL）」。
5. 子代理复核有效：两名 verifier 分别抓到了实施方完全漏掉的文档算术错误与不存在的 commit hash。

## 6. 遗留假设（C 级，未变）

- 横滚房恒 `$FC==0`（ROM 语义层）——#573 只在本 TAS 上证明 `$FC` 全程 0。
- `$CBB0` 的语义（第三方称 `sfxSQ1_EnemyHit`）未自证。
- `07:F589–F5AA` SFX 请求分支未移植；seam 的 `FrameCount −1` 根因读数未跑。

## 7. 三轮收尾复核（v-r14c，2026-12-14）

对上一轮更正本身的证伪复核：6 项中 3 ok（R13 §7 hash 全部可寻址、电梯文档算术、memory 注释）、
3 partial（sound 文档残留「A 级」标注、bank 文首结论未标、r14 自身两处表述失实）。全部修于
`dce15e40` + `d7e056a7`：

- sound 文档 `:5`「两条 A 级」与 `:239`「A 级缺口」补行内更正标记；TL;DR #2 级别由 A 降 B。
- r13 §2 的 `$D8F5-D90C` 与 `:315` 改为 `$D8F6-$D90C` / `:316`。
- r14 自述：「旧 hash 不再可寻址」改为「仍可 `git cat-file` 打开但不在 master 线上」；
  「R13 §7 重写」的落点由 `c2884d2d` 改为 `595d106f`。
- bank 文档文首加更正标记；「删 3 多吞一帧」降为「从等待数推出的假设，不是直测」。

