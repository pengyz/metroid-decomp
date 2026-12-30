# 残留缺口收口方案（2026-12-14）

> 【2026-12-31 更正：Task 6】`gates/cli.py l4` 门禁/子命令已随去保真退役；本文档的 l4 步骤为历史计划。

> 范围：`docs/rounds/r15-sfx-request-review.md` §4 与 `docs/findings/sound-five-issues.md` 更正块
> 登记的五项残留。目标=逐项给出可证伪的收口判据，全部闭合后跑门禁并派对抗复核。
> 纪律：每项先取证再动手（AGENTS.md §4 三问）；判据一律引用可复现命令或 ROM 字节。

## 摘要

| # | 残留项 | 现在的性质 | 收口动作 | 判据 |
|---|---|---|---|---|
| 1 | `L968B` 只切 16 项 | **不是缺口**：ROM 表就是 16 字节，表尾读是原版行为 | 把「扩表」提案撤回，写进 findings | ROM `$968B..$969A` 16 字节 + 现有用例 `force_attribs_overread_follows_rom_adjacent_table` 绿 |
| 2 | `$0500` 双语义 | **不是缺口**：符号基址是 `$0500`，但 `y=$D0/$E0/$F0` ⇒ 有效地址 `$05D0-$05F2`，与 `TileBlasts`（`$0500-$05CF`）不重叠 | 用一条 findings 记「基址+Y 偏移」的地址链，两个 face 边界不变 | `07:D1F7 ldy #$D0`（`SamusProjectiles` 槽）+ `07:D35B sta $0502,y` ⇒ `$05D2`；`xxd` 复算 |
| 3 | FC 会计模型（seam 内 +6） | 真缺口；**成因未定**。可复算的只有：emu 冻 f1188–f1205（18 帧）；Rust 在 f1189–f1201 间净增 1（dense tick-end：f1189=154、f1190=153 回滚、f1191–f1196=154、f1197=155、f1198–f1201=155；seam 采样在 f1198 首见 155），+6 = Rust 晚 2 帧进停顿（emu 末次自增 f1187 → Rust 末次主循环体自增 f1189）+ 早 4 帧恢复（f1202 vs f1206） | 本方案只定判据与已否决/不可采信项，门化属独立工卡 | 判据写死：`$2D` 差不再增长（`case-fcprobe`）、矩阵不回退 |
| 4 | `layer-ledger` RED（4 项） | 账本指向三份不存在的 proof 文档 + 未登记 `game-render-nes` | 补三份层准入文档 + 登记 present-nes | `evaluate_layer_ledger` 问题数 0 |
| 5 | `semantic-purity` RED（9 项） | 五个文件 NES 词超出基线（only-shrink） | 把超量文件的词频压回基线以下 | `evaluate_semantic_purity` 问题数 0 |

## 1 `L968B` 表长（撤回「扩表」提案）

现状证据：`refs/m1disasm/SRC/prg1_brinstar.asm:281` 的 `L968B:` 标签在 `bank01:968B`，
同文件 `:300 EnemyForceSpeedTowardsSamusDelayTbl:` 起 `bank01:969B` ⇒ 表长 16 字节；资产包
`crates/game-data/src/extract.rs:571` 的 `count: 16` 与 ROM 逐字节一致（`asset-pack` 门 209 段全等）。

ROM 侧 `ReadTableAt968B` 的索引是 `type` 全 8 位（`ReadTableAt968B ; 07:F74B`，其 `07:F74E lda $968B,Y`），
`type` 可达 63（`GetEnemyType` 写 `etype & $3F`），因此 `type ≥ 16` 时**必然**读到
`EnemyForceSpeedDelay` 的前若干字节——这是原版行为，不是移植缺口。

收口：删除「扩表到 128」的提案（曾写在 `docs/spec/f1551-fix-plan.md:146`，已于
`f1293451` 就地更正）；在 `docs/findings/sound-five-issues.md` 把该项从「缺口」改为
「已复刻的原版行为」。验收：`cargo test -p legacy-core --lib tests_enemy_react_sfx` 全绿。

## 2 `$0500` 双语义（基址 + Y 偏移，实测不重叠）

**本项在方案评审时被推翻一次**（原文写「ROM 真重叠」，据 `07:D35B = 99 02 05 sta $0502,y`
直接读成「写 `$0502`」）。正确的地址链是：

1. `constants_ram.asm:877`：`SamusProjectiles instanceof Object 3 startfrom 0`；`Objects .instanceof Object $10 stopfrom $10`
   起于 **`$0300`**，编号 3 落在 D–F 三槽之首 ⇒ **`$03D0-$03FF`**（注释亦写「slot D to F is for samus weapon projectiles」）。
2. `SearchOpenSamusProjectileslot ; 07:D1F7`：`ldy #SamusProjectiles.0 - Objects`（`:3818`）⇒
   **`y = $D0`**，命中后 `Yplus16` 走到 `$E0/$F0`。
3. `sta WeaponWaveDir,y`（`07:D35B`, m1 `:4053`）⇒ `$0502 + $D0 = $05D2`；`WeaponWaveInstrID,y`
   ⇒ `$05D0`；`WeaponWaveInstrTimer,y` ⇒ `$05D1`。三个槽 = `$05D0/$05E0/$05F0` 各占 `+0..+2`。

⇒ 与 `TileBlasts`（`$0500-$05CF`，`constants_ram.asm:984-986`）**不重叠**；
`crates/legacy-core/src/memmap/wave_beam_face.rs` 的 `BASE = 0x05D0` 才是对的，
`crates/legacy-core/src/world/tile_blast.rs` 的 `TILE_BLASTS = 0x0500` 也是对的，两处并存无需改动。

收口：在 `docs/findings/sfx-residual-closures.md` 记这条地址链与「一次误判如何被推翻」；
`crates/legacy-core/src/frame/memory.rs` 的 `weapon_wave_*`（`0x0500 + y`，y 由调用方给）保持现状
（当前 0 个读者），不改签名、不迁 `$05D0` 常量。验收：本条无生产代码改动。

## 3 FC 会计模型（结构性改动，本方案只定判据）

结论先行：+6 = **Rust 晚 2 帧进停顿 + 早 4 帧恢复自增**，不是「Rust 不停自增」。成因（为什么早）
尚未定界；两种试图直接改自增口径的做法都已被否决或不可采信，本轮不动生产代码。

现状（可复算，A 级）：`docs/findings/bank-switch-frame-accounting.md` §4.2 的逐帧直测——
seam 内 emu 的 `FrameCount` 冻结 f1188–f1205（18 帧）；Rust 在 f1189–f1201 间只自增 1 次（seam 采样帧 f1198 首见 155；dense tick-end 相位在 f1197 已至 155），
之后两侧同步 +1；偏移由 +14 长到 +20 并稳定。

已否决的做法（无法复算，不采信）：曾把 `crates/legacy-core/src/frame/tick.rs` 的自增判据由
`title_chain_iter && !iter_gates.is_empty()` 放宽为「所有门队列非空即推迟到 `settle_iteration` 收口」。
当时读到 `case-password-justin` 的 `$2D` 差由 +20 变 +21、且两测红，随后 `git checkout` 回滚——
改动已不存，该 +21 读数**无法复算**，只能作为「不值得沿这条线再试」的弱信号。

不可采信的根因表述（已撤回）：曾据插桩 trace 断言「seam 内每个 tick 都跑完整新迭代、`gates=0`」。
该 trace 是在**上述被否决补丁仍然生效时**取的，补丁本身改变了门队列与 span 的行为，
因此不能描述 HEAD 的形态；同一批数据也显示 HEAD 在 seam 内有 13 帧冻结。撤回。

代码级缺环（`crates/legacy-core/src/frame/tick.rs:360`、`crates/legacy-core/src/frame/engine.rs:425`）：
FC 推迟只在 `title_chain_iter && !iter_gates.is_empty()` 时置 `iter_span_fc`，而 `iter_span_fc`
是唯一 defer inc 源 ⇒ 单纯「门化」后 span 期不长 FC、收口也没有 inc 来源。
因此「门化即可对齐」不成立；先要补齐 producer，或改用别的记账面。

验收（后继负责该工卡者必须满足，任一不过即回退）：
1. `cargo test -p legacy-core --lib`：`tests_fc_per_iter` 与新增「门帧不自增」用例全绿。
2. `case-password-justin`：`$2D` 逐帧差在 seam 之后不再增长（+14 → 恒 +14，或按剩余模型解释）。
3. `case-fcprobe`（`cases/` 现存 21 个用例之一；findings 里写的 `case-probe-fc-north38` 从未入库，
   属旧名）逐格 0px。
4. `tools/l4_diff_run.py run` 抽样：`case-001-game-start-samus-interaction`、
   `case-walkfcprobe`、`case-elev-norfair-transition`、`case-password-justin` 的逐格 match 不低于改动前；
   `gates/cli.py l4` 的 FCEUX 判定腿读数不回退。

不动它的理由：成因未定界，前置设计（谁在 seam 内提前恢复自增）还没答案；改自增口径会让 166/172
的像素拟合整体漂移（历史「轮26 FC 前置增量」曾直接击穿 match，见 `crates/legacy-core/src/frame/tick.rs:357`
注释），代价远超收益。判据已写死，后继者按判据分段落地。

## 4 `layer-ledger`

判据（`gates/cli.py` `evaluate_layer_ledger`）：每个 workspace crate 都要登记；
`proof`/`scenario_pool`/`zero_diff_evidence` 必须指向仓内真实路径。当前 4 个问题：
`legacy-core` → `docs/design/core-module-boundaries.md`（不存在）、
`game-shell-pc` → `docs/design/architecture-refactor-plan.md`（不存在）、
`game-leaf` → `docs/design/interface-ization-plan.md`（不存在）、`game-render-nes` 未登记。

方案：写三份**内容真实**的层准入文档（每份：该层职责、准入条件、与相邻层的依赖方向与
证据指针），不写空壳；再给 `game-render-nes` 登记条目（proof=`crates/game-render-nes/src/lib.rs`，
layer=`leaf`，与 `game-leaf` 同层、`min_n=3`）。
验收：`gates/cli.py status` 的 `layer-ledger` 问题数 = 0。

## 5 `semantic-purity`

判据（`gates/lib_semantic.py`）：去注释/字符串后按标识符词边界统计 NES 词，
`only-shrink`（同文件新词/超量即 RED）。当前超量：`frame/memory.rs` nmi 9>5、ppu 15>11、
vram 6>2；`frame/nmi.rs` vram 18>15；`frame/tick.rs` nmi 13>10、ppu 10>6、vram 1>0；
`world/camera/scroll.rs` ppu 4>0；`world/room_draw.rs` nametable 7>6。

方案：**不改公开 API、不加豁免**，只做两种机械收敛：
1. 同一 helper 在多处重复取用时改为单次取值（如 `set_*` 与 `*_zp` 双写法合并）；
2. 局部变量/私有 helper 改名去掉 NES 词（如 `ppumask` 局部副本改 `mask`）；
3. 把 `frame/{memory,nmi}.rs` 里可下沉到 typed face 的直写改为 face 方法（词只出现在 face 文件内）。
验收：`evaluate_semantic_purity` 问题数 = 0 且 `files/hits` 两项不高于基线。

## 顺序与复核

1. 本文档提交（方案留档）。
2. §4（纯文档，零行为风险）→ §1/§2（定性 + 文档）→ §5（词频收敛）→ §3（FC 会计，唯一行为改动）。
3. 每步 `python3 gates/cli.py check`；§3 另跑指定 case 与 `gates/cli.py l4`。
4. 全部闭合后派一名对抗复核员（证伪立场）逐项重导证据；verdict=pass 才算收口。

## 不做的事

- 不扩 `L968B` 资产包（§1 已证不需要）。
- 不把波束 RAM 迁到 `$05D0`（§2 已证与 ROM 操作数不符）。
- 不为 `semantic-purity` 增加豁免文件或抬高基线（only-shrink 纪律）。
- 不复活 Mesen 腿、不重签 `shots_fceux/` 基线。
