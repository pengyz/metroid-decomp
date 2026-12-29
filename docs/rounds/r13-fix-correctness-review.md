# R13 对抗复核 verdict——近期三次代码修复 + #579 声音结论

- 复核员：三名独立 verifier 子代理（证伪立场，均非实施方）：`v-oamy`（#571 竖滚 OAM Y）、`v-elev`（#550 电梯等待折叠）、`v-audio`（#530 曲头 + #579 文档）
- 取证 HEAD：`599aa973`（工作树干净，ROM sha256 `e6e6b7014685adae447ebb3833242815747bc1e5df83ade79f693fb67cf565b6` 已核）
- 日期：2026-12-14
- 口令：本复核只读；除本文与 `docs/findings/sound-five-issues.md` 的更正块外无仓库改动。

## 裁定总表

| 对象 | verdict | 一句话 |
|---|---|---|
| `c0c21731` + `d0870d30`（#571 竖滚 OAM Y + 敌槽 hi 走 EnsFace） | **pass** | ROM 级 A 证据穷举无反例；但**无可观测改善**，且暴露一条既有横径偏差 |
| `13f6f8b9`（#550 电梯换区核等待折叠） | **partial** | Y 2px 症状确已修好；但「三处」是事实错，且 `FrameCount` 自 seam 起**永久 −1** |
| `4c7be467`（#530 BGM 曲头按曲号行取数） | **pass**（注释/测试待小修） | 12/12 曲逐字节等价；注释把 blob 行号当曲号 |
| `docs/findings/sound-five-issues.md`（#579） | **fail** | 宣称的两条「A 级复现」都不成立：#1 被文档自己贴的字节证伪，#5 只是 B 级静态缺失 |

## 1. #571 竖滚 OAM Y（pass）

**ROM 证据链（A）**：`$DFDF` 起 `IsObjectVisible` 实录 `A2 01 A5 0A A8 38 E5 FC 85 10 …`（`$10 = Temp0A − ScrollY`，`SEC/SBC` 无条件算）；`$DFF6 C4 FC`（CPY ScrollY）→ `DFF8 A5 06 / 45 FF / 29 01 / F0 12`（EOR `$FF`、取 bit0 → 名表异同）→ `B0 18 BCS` 不可见 → `$E002 A5 10 / E9 0F SBC #$0F`。**能落到该 SBC 时 carry 必为 0**（`C=0` 由 `DFF6 CPY` 刷新、`BCS` 先短路）⇒ `A − $0F − 1 = A − $10`，即有效 **−16px**。复核员另写字节驱动的 6502 微解释器直接跑 `$DFDF..$E037`：竖径 `Temp10` 穷举 2,097,152 点分歧 0；竖径可见性穷举（radiusX 全 256）67,108,864 点分歧 0。

**hi 字段来源（A）**：`IsObjectVisible`/`DrawEnemy` 判名表读的是**敌池 `EnsExtra.hi`＝`$6AFB,X`**（基址 `$6AF4`+X+7），不是 `$0300+x` 槽。`00x6AFB` 与 `crates/legacy-core/src/enemy/state.rs:148`（`ensx::HI = 7`）、`state.rs:54`（`ens_extra::HI = 7`）同源；`EnsFace::extra(off) = ENS_EXTRA_BASE(0x6AF4) + x + off`（`state.rs:307`），即 `ens_face(x).hi()` ≡ `$6AFB,X`。

**`d0870d30` 的必要性（A）**：`Enemy::new` 在 `state.rs:412` 断言 `slot < SLOT_COUNT(=12)`，而 `DrawEnemy` 的 `x` 是「`Ens` 基址+偏移」（敌池 `0..=0xAF`、爆炸池 `0xC0..=0xD8`，两池靠 `$6AF4+$C0==$6BB4` 接上）。`x=0xC8 ⇒ slot=12`，旧写法 `mem.enemy(x>>4)` 在 release 下也 panic；即便不 panic 也会错指爆炸槽 0。故改走 `ens_face` 是**纯等价重构且修掉断言**，不是语义改动。

**遗留（B/C）**：
- **横径既有偏差**：ROM 在 `DFE5` 也无条件算 `$10=y−ScrollY` 并用于 OAM Y（`DEE6 ADC $10`），只有竖径再减 0x10；而 `enemy_screen_y` 在 `horizontal` 时直接 `return y`。穷举 262,144 点中 261,120 点与 ROM 不符（仅 `ScrollY==0` 时等价）。旧内联代码与 `crates/legacy-core/src/present_nes/oam.rs:240-320` 同病 ⇒ **本次未引入，也不该塞进这两个 commit**，应单开工卡两侧同步改。可达性取决于 C1。
- C1（未证）：横滚房恒 `ScrollY($FC)==0`。否证命令：取含敌横向房、`--state-out` 抓到 `$FC≠0`。
- **无可观测改善**：findings 自述修复后 TAS 首分歧仍 f484、L4 judge 仍 21/151/0；`camera-scrolly-audit.md`（#573）证竖滚窗（f3001+）Rust 侧从未到达 ⇒ 现有门禁**没有「竖滚 + 敌人在场」用例**，该修复当前不可观测。`shots_rust/*.divergences.json` 只记 gap/unported，不含 OAM 读数，作不了旁证。

## 2. #550 电梯换区核等待折叠（partial）

**事实错（A）**：ROM 换区核 `$D8F6-$D90C` = `… 20 3F C4 | 20 73 CB | 20 2C D9 | 20 47 C4 | 20 B0 C8 | 20 BB C8`，即 `WaitNMIPass_($D8FA)` → `SelectSamusPalette` → `StartMusic` → `ScreenOn($C447，内含 $C43F 等待)` → **`CopyAreaPointers($C8B0)`** → `DestroyEnemies($C8BB)`。`$C8B0` 体 `A2 0D BD 9A 95 95 3B CA 10 F8 60`（14 字节指针表拷贝）。⇒ **核内只有 2 处 `WaitNMIPass_`**；`07:D906` 不是等待。commit message、`crates/legacy-core/src/world/elevator.rs:13`/`:316`/`:489`/`:516`/`:521` 与 `docs/findings/elevator-y-2px.md` 的「三处」均为硬事实错误（任何基于该 roster 的密度推理都建在错符号上）。

**主症已修（A）**：`analysis/sem/case-elev-norfair-transition.rust.jsonl`（Dec-12 20:24）与 emu 帧 trace 对拍，f1190–1260 内 68 帧四路寄存器（`$0320 ElevStatus / $032D ElevY / $0300 SamusStatus / $030D SamusY`）mismatch **0**；逐帧 1205=6/131/112、1209=7/131/112、1211=8/132/113、1212=8/133/114 ⇒ Y 落后 2px 与 3 帧滞后确已消失。

**但「总帧数一致」为假（A）**：`FrameCount`（`.sem` 第 1 列）oracle `1203 A4 / 1204 A5 / 1205 A6 / 1206 A6 / 1207 A6 / 1208 A6 / 1209 A7`（迭代内 3 帧不 inc，第 4 个跨 NMI 落迭代尾并 inc），Rust 腿 `1205 A6 … 1209 A6 … 1210 A7` ⇒ **自 seam 起恒落后 1 帧**，直到 trace 末（393 采样）。用工程自带判据内存内复跑 `tools/sem.py project_row/diff_sem`：**EXIT 1**，`FRAMES_ONLY_ORACLE 17`、`first DIVERGE f7`、`stats {common 1583, matched 1190, diverged 393}`；`PHASE_SENSITIVE` 仅 `nm`（`tools/sem.py:124`）⇒ `fc` 分歧是判据认可的真分歧。

**机制（B）**：`crates/legacy-core/src/frame/engine.rs:433-460 end_of_tick_gate` 仅在 `iter_gates.is_empty() && deferred_screen_on && title_entry_mode` 时"末门同拍"结算（注释明写载房/电梯径**保持原语义**，否则该用例 10/10→5/10）；`crates/legacy-core/src/frame/tick.rs:360-366` 的 `iter_span_fc` 只在 `title_chain_iter && !iter_gates.is_empty()` 置位。电梯径末门排空不结算 ⇒ 该迭代的 `inc FrameCount` 顺延一拍且不追回。方向与"误删一帧"相反（Rust 多占一拍），即**状态寄存器变对、帧会计仍差 1**。

**其它（A/B）**：
- 证据集结构性排除 `fc`：commit 只报「四寄存器 × 有采样的 68 帧 0 mismatch」，而 1206/1207/1208 三帧 Rust 无行（span 抑制）恰是争议窗 ⇒「0 mismatch」在这 3 帧是空洞。
- 测试退化为同义反复：`crates/legacy-core/src/world/elevator.rs:495-524 transition_waits_three_nmi_passes` 现断言 `elev_transition` 与 `bank_only` 的 `iter_gates` 增量相等（两者由同一实现算出），且测试名与语义相反，抓不到 seam 的 −1。
- 与 `docs/findings/bank-switch-frame-accounting.md:70` **互斥**：该文记「保留 `init_bank2` 3 门、删电梯 **2 处** ⇒ FC 对齐（仅 1206-1208 窗内 ±1）」；本 commit 删 **3 处** ⇒ FC 永久 −1。至少一份测量已过期或错。
- 同用例仍剩 `sy` 分歧 f1457–f1534（77 帧，oracle 71…AF vs Rust 72…B1），commit 未提及；是否 FC −1 下游未定（C3）。
- 无规则 8 冲突：`git show 13f6f8b9 --stat` 只动 `elevator.rs` + `docs/findings/elevator-y-2px.md`，diff 内 `std::env|env::var|DSH_` 零命中；`gates/cli.py status` → `no-env-hooks PASS`、`SUMMARY PASS=25 FAIL=0 SKIP=3 TOLERATED=1`、`rust-tests PASS 1448`。
- 该用例**不在** `analysis/sem/baseline.json`（14 例）里 ⇒ `fc −1` 不会让任何门禁变红（"绿≠已修"）。

## 3. #530 BGM 曲头（pass）+ #579 文档（fail）

**#530 代码（A）**：`$BBFA` 是 12 项偏移表（每项 `.byte SongHeader − SongHeaders`），表项指向 `SongHeaders`（`$BD31`，12×13B）内的**字节偏移**；最终地址 = `$BD31 + offsets[MusicInitIndex]`，`MusicInitIndex`=`$065E`。ROM 表字节 `41 8F 34 27 1A 0D 00 82 68 75 4E 5B`。修后 `hook.rs:290 off=idx*13`（packed 已按曲号重排）与 ROM 口径 **12/12 曲逐字节一致**；改前 `rows[offsets[idx]]` 仅 idx 3/8/9 三个巧合正确（idx7 Brinstar 会读成 End、idx10 End 读成 MthrBrn、idx11 Intro 读成 Brinstar）。
**缺陷**：`crates/legacy-core/src/sound/hook.rs:288-289` 注释把「`$BD31+offs[7]`」说成「第 7 行」（实为 blob 第 10 行，曲号 7）；新增单测（`crates/legacy-core/src/sound/mod.rs:1338`）走 helper 而生产走内联 `idx*13`，把生产改回旧式测试仍绿；commit message 里改前字节串 `17 00 00 02 01 00 AC 00 C5 AD F5 AC 8E AE` 多一个 `00`（应为 `…AC C5 AD…`）。

**#579 #1 被证伪（A）**：文档 §1 贴的 `FRAME=4` 字节 `17 00 f0 02 05 b9 b0 00 b0 76 b0 15 b1` 恰是 **Intro（`$BD8C`）**，而 `$BD7F`（End）是 `17 00 00 02 01 00 AC C5 AD F5 AC 8E AE`；文档却把前者注成 `SongEndHeader $BD7F`。旧代码在 f4 只会读到 **Brinstar**，End 只出现在旧代码的 f466 ⇒「f4 载 End」既非改前也非改后，两条 header 同以 `17 00` 开头疑似只看首字节。f4=Intro、f28=FadeIn、f466=Brinstar 才是 HEAD 实测。

**#579 其余条目**：#5 应降为 **B**（「伤害反应」已在 `crates/legacy-core/src/enemy/framework.rs:176 enemy_react_to_projectile` 移植、调用点 `:737/:764`；缺的是 `07:F589–F5AA` 的 SFX 请求分支，含 Metal `F56C`/BossHit `F583`/EnemyHit `F59D`/BigEnemyHit `F5A7`/MetroidHit，且 `$0683` 的 tri 请求需新增 `or_sfx_tri_init`——全仓只有 `or_sfx_sq1_init`/`or_sfx_multi_init`）；文档引用的 `enemy/framework.rs:610` 是掉落路径错行。#3 判据恒真（f467–f3600 中 3133/3134 帧本就有 `$4000/$4004` 写，且所谓 noise 帧就是 BGM 自身 noise 通道）。#2 表格算术错（`2401–3600 | 3600 | 900` 实为 2401–3300=3600/900）且行计数不可复现（HEAD 1168/1133 vs 文档 1158/1131）。口径与 AGENTS §3 冲突（A 级定义写成「运行时断点/日志/**全仓 grep**」；grep 缺失属 B）。

**#579 的关键反例（A）**：文档称「生产代码无 `$0681 & $04` 写点」不成立——`crates/legacy-core/src/samus/handler.rs:419`（`apply_wave_beam`）写 `or_sfx_sq1_init(0x04)`，而 ROM `07:CBC6 SFX_WaveFire` 是 `#$01`、`#$04` 是 `sfxSQ1_EnemyHit`；`handler.rs:431`（冰束）写 `#$01`，ROM `07:D38E → SFX_BulletFire=$10`。ROM 字节旁证：`$CBB0=A9 04`、`$CBB4=A9 10`、`$CBC6=A9 01`。⇒ 拿到波束后每次开火都会置「敌命中」位，P5「击中敌时 `$0681&4` 恒 0」不成立；补 SFX 前必须先修 wave/ice 位。

## 4. 后续动作（本复核不代改，逐条挂账）

1. `docs/findings/sound-five-issues.md` 已按 §3 证伪更正文化**原地加更正块**（本次提交），历史主张保留。
2. **#550 回炉**：改 `crates/legacy-core/src/world/elevator.rs` 的「三处/`07:D906`」注释与 `docs/findings/elevator-y-2px.md` 的 roster；另开工卡处理 seam 的 `FrameCount −1`（`engine.rs:433-460` + `tick.rs:360-366`，注意注释记载放开 `title_entry_mode` 会让该用例 10/10→5/10）；`transition_waits_three_nmi_passes` 改成可鉴别断言；`sy` f1457–f1534 定界。
3. **#579 回炉**：先修 `samus/handler.rs:419/:431` 的 wave/ice SFX 位，再补 `F589–F5AA` 请求分支（含 Metal/BossHit 与 `$0683` tri 请求）；文档 #1 删除/重写、#5 降 B、#3 改「判据无效」、#2 修表。
4. **#571 横径偏差**单独开卡（`enemy_sprite.rs` + `present_nes/oam.rs:240-320` 两侧同步），并补一个「竖滚房 + 敌人在场」的 L4/sem 用例——否则该修复永远不可观测。
5. 解决 `docs/findings/bank-switch-frame-accounting.md:70` 与 `13f6f8b9` 的测量互斥。

## 5. 遗留假设（C 级，禁止据此改代码）

- 横滚房恒 `$FC==0`（#571 横径偏差不可达的前提）；否证=横向房抓 `$FC≠0`。
- `$E0`（母脑/DRAW_SLOT）的 `$6AFB+$E0` 在 ROM 无写点，Rust `cannon.rs` 会写它 —— 另一偏差面，未展开。
- pre-fix 的 FC 滞后 = 3 门 + 1 seam ≈ 4 帧（由「删 3 门后剩 −1」反推，无 pre-fix 产物直证）。
- seam 的正确补法未必是放开 `title_entry_mode`（仓库注释记载反例），可能落在 `init_bank2`/`settle_iteration` 的门语义上。
- f4=Intro/f28=FadeIn 是否符合「存档直入」真机 boot 选曲序：仅有 f466=Brinstar 的旁证，未与 Mesen2 trace 对拍。
- `$0683` tri 请求的完整语义（BigEnemyHit `0x04` / MetroidHit `0x20`）未做运行时验证。

## 7. 复核后处置（lead，2026-12-14；R14 二轮复核后更正）

> 【2026-12-14 更正】本表初版有三处失实，由 R14 文档复核（`docs/rounds/r14-fix-correctness-review.md` §D4）证伪，
> 现按仓库实际状态重写。凡「已改」都必须给出**存在的** commit 或本 commit 的 diff。

| 复核项 | 处置 | 证据/commit |
|---|---|---|
| §2 #550「三处」事实错 | **已改**：`crates/legacy-core/src/world/elevator.rs:13/:316/:489/:516/:521` 与 `docs/findings/elevator-y-2px.md` 统一为「两处（`$D8FA` + `ScreenOn` 内 `$C43F`；`$D906` = `CopyAreaPointers($C8B0)`）」；测试更名 `transition_waits_fold_into_bank_gates`；文档内「删 2 处 / 3+2=5 门」算术一并改为「删 3 处 / 3+3=6 门」（与 `13f6f8b9` 父版断言 `bank_only+3` 一致） | `595d106f` |
| §2 #550 `FrameCount` 永久 −1 | **未修，仅挂账**。初版误引不存在的 `09b4e85e`（`git cat-file -t 09b4e85e` → Not a valid object name），该「seam 修正」并不存在；"删 3 vs 删 2" 读数互斥已挂账于 `docs/findings/bank-switch-frame-accounting.md` §4.1，裁决读数待跑 | 撤回原表述 |
| §3 #579 wave/ice 位互换 | **已修**：`samus/handler.rs` 波束 `0x04 → 0x01`（`07:CBC6 lda #$01`）、冰束 `0x01 → 0x10`（`07:CBB4 lda #$10`）；新增 `wave_beam_fire_sets_sfx_sq1_init_bit0` / `ice_beam_fire_sets_sfx_sq1_init_bit4` | `595d106f` |
| §3 #579 文档 #1/#2/#3/#5 | **更正块由 `128affd5` 引入**（非本 commit）；本 commit 只补「第 5 条：位互换已修」与路径笔误；本轮再补 TL;DR 行内更正标记、§2 表算术（2401–3300）、§7 边界行 | `128affd5` + `595d106f` |
| §5.4 #571 横径「单开工卡」 | **撤销该项（限定在本 TAS）**：`docs/findings/camera-scrolly-audit.md`（#573）证明的是「本 TAS 自 f484 分叉后从未到达竖滚写点，`$FC` 全程 0」⇒ 横径差异在本对拍不可观测；**不**等于「ROM 语义上横房恒 `$FC==0`」，该命题仍是 §5 的 C 级假设，不据此下结论 | #573 审计 |
| 本文路径笔误 | §3 原把 `crates/legacy-core/src/samus/handler.rs` 写成 `.../samuss/handler.rs`（重复 s），已改正 | `595d106f` |

未处置（保持开放）：`07:F589–F5AA` SFX 请求分支移植、seam 的 `FrameCount −1` 根因读数。
