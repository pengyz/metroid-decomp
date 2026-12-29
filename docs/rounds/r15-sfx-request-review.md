# R15 对抗复核：`07:F589–F5AA` 受伤/无效 SFX 请求层（`38a9dd60`）

- 日期：2026-12-14
- 复核对象：`7b15be46`（请求层首版）→ `f1293451`（L968B 表尾读）→ `70db4490`（撤回 bit7/tough 误判）
  → `38a9dd60`（补入口 sa 快照与 metroid `Y=type` 的回归锁）。
- 复核方式：**两名独立 verifier 子代理**（证伪立场、非实施方；只读），证据各自从 ROM 字节 /
  `refs/m1disasm/SRC/*.asm` / 仓库现状重导，不采信 commit message 自述。
- 结论：**行为修复成立**（三处均以 asm + ROM 字节双重自证）；本文件记录复核推翻的假设、
  终态证据与剩余缺口。

## 1. 复核推翻的错误

| 错误假设 | 反证 | 处置 |
|---|---|---|
| `asl / bmi`（`07:F5C9–F5CA`）搬的是 specialAttribs **bit7 / tough**，带 bit7 的敌人可豁免瞬杀 | asm 该 `asl` 作用在 `(status 或 prevStatus) \| Temp0A` 上且 `bmi` 落 `07:F5DE`（`F5CA = 30 12`）；本函数 4 处 `24 0A`（`F549/F580/F5E5/F5F2`）全配 `bvc/bvs` 读 V（bit6），**无 `24 0A`+`bmi` 组合** | `70db4490` 撤回 tough 分支；瞬杀条件回到 `!miniboss && !metroid && wa∈{$0B,$81}` |
| 扣血口的 `Y`（`cpy #wa_WaveBeam`）在 tough 径也来自 weaponAction | asm `:11146 bmi` 让 miniboss 直跳、`:11148–:11150` 让 metroid 也跳过 `:11153 ldy Ens.0.weaponAction,x`；Y 只在普通径=wa，miniboss/metroid 径=**type** | `y_reg = if miniboss \|\| metroid { etype } else { wa }` |
| `ExplodeEnemy` 重新读 `specialAttribs` 亦可 | `07:F611` 起 `… 24 0A 70 0E …` = `bit Temp0A`（入口快照），而本函数已把它改写成 `$0A`/`$03` | `explode_enemy(mem, x, sa_entry)`，生产调用点取入口快照 |
| `L968B` 是 128 项（旧文档） | ROM `$968B..$969A` 恰 16 字节；`crates/game-data/src/extract.rs:571` `count:16` 与 ROM 逐字节一致 | `f1293451` 更正 `docs/spec/f1551-fix-plan.md`、`docs/findings/sound-five-issues.md` |
| metroid 用例可用 area0 的 type 45 | `L977B` 只 64 项，area0[45] 落在 `EnProjectileMovementPtrTable` 窗口（巧合字节）；真 metroid = area3 type 0/1（`L977B[0]=$50`） | 测试改 `m.set_in_area(0x13)` + type 0 |

## 2. 终态证据

| 项 | 独立可复算锚点 |
|---|---|
| 三档 SFX | 全是 `jsr`：`07:F573 jsr $CBB8`(Metal，`20 B8 CB`)、`:F59D/F5A2 jsr $CBB0`(EnemyHit)、`:F5A7 jsr $CBCE`(BigEnemyHit)、`:F598 jsr $CBD2`(MetroidHit，`20 D2 CB`)；`$CBB0=A9 04`、`$CBB8=A9 20`、`$CBCE=A9 04`、`$CBD2=A9 20` |
| miniboss ⇒ BossHit | `07:F580 bit Temp0A`（`24 0A`）→ `:F582 bvc @endIf_A`（`50 05`→`F589`）→ `:F584 jsr $CBD6`（`20 D6 CB`）；`$CBD6=A9 02`。MotherBrain：`03:9FF1 lda $0684` → `:9FF4 ora #sfxMulti_BossHit`（`09 02`） |
| 档位键 | `L968B` 16 B/区（`extract.rs:571`）；`type` 全 8 位索引，`type≥16` 是表尾读落入 `$969B ForceSpeedDelay`（64 项）⇒ `force_attribs_byte` 复刻该窗口 |
| 无效臂 | `:F56C` metroid ⇒ `SFX_MetroidHit($CBD2)` + `ExplodeEnemy@exit`（`$F673 = ldx PageIndex/rts`，不清旗标）；非 metroid ⇒ `SFX_Metal($CBB8)` + `UpdateEnemyCommon@clearIsHitFlags` |
| 冰冻臂 | `:F515 sta prevStatus`（裸 status）→ `$40→data0D` → metroid 补 `health←5` + `GotoClearCurrentMetroidLatchAndMetroidOnSamus`；非 metroid 径不清 isHit |
| 瞬杀 | `:F5D6 cpy #$0B / F5DA cpy #$81`（`constants.asm:127 wa_ScrewAttack=$81`；`07:F2AD a9 81 9d 0e 04`） |
| 回归 | `crates/legacy-core/src/frame/tests_enemy_react_sfx.rs` 16 例（含 miniboss 波束 `y_reg=type` 唯一可观测分支）；`crates/legacy-core/src/samus/handler.rs` 波束 `$CBC6` bit0、冰束 `$CBB4` bit4 |

## 3. 回归与门禁

- `cargo test --workspace`：**1465** 例通过（基线 1465，`baseline_history.jsonl` 留痕 1450→1461→1462→1463→1465）；
  本文件归档后补的 `miniboss_wave_beam_decrements_by_type` 并入基线最新一次记录。
- `gates/cli.py check`：`SUMMARY: PASS=25 FAIL=0 SKIP=3 TOLERATED=1`。
- **像素回归（真正重采，非复用旧截图）**：`tools/l4_diff_run.py run-all` 在 `70db4490` 重采 rust 腿
  ⇒ `match 148 / diff 2 / blocked 22`（`/tmp/l4_runall_r15.log`）；随后 `gates/cli.py l4`（FCEUX 判定腿）
  ⇒ `match 21 / diff 151 / blocked 0`（`shots_rust/matrix.fceux.json`）。两读数与改动前逐格一致，
  ⇒ 本轮行为改动未引入新像素分歧。

## 4. 剩余缺口（登记，不在本卡修）

1. **正向运行时观测量缺失**：`SFX` 位的证据现在是 ROM 静态 + 单测（B 级），尚无「Rust 与 emu 在同帧
   都置 `$0681` 命中位」的逐帧对照。可行法：克隆 `case-shootprobe-probe` 到一个不进矩阵的探针场景，
   watch `$0681/$0683/$0684` 双腿对照；注意不得把新 case 放进 `cases/`（矩阵分母 172 会变）。
2. `L968B` 只切 16 项 ⇒ `type≥16` 的 metroid 命中时多播一次 `EnemyHit`（净位仍含 `MetroidHit`）。
   扩表需改 `crates/game-data/src/extract.rs:571` 的 `count:16` → ROM 128 项并重签资产包，属独立工卡。
3. `$0500` 双语义（`TileBlasts` 与 `weapon_wave_*` 同址，ROM 本就重叠）；`weapon_wave_dir` 目前无读者。
4. FC 会计模型（seam 内 rust 领先 emu +6，见 [bank-switch-frame-accounting.md](../findings/bank-switch-frame-accounting.md) §4.2）。
