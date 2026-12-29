# SFX_SamusWalk 端口结果：`$53` 节拍 + 锚改 `$CB96`（#165）

> 本卡写面：`crates/legacy-core/src/samus/handler.rs`、本文件。`tools/`、`oracle/` 零改动。
> 上游规格：`docs/spec/sfx-walk-port.md`（#162，A 级）；本文件只记**落地结果与实测读数**。

## 0. 结论

| # | 结论 | 级 | 证据 |
|---|---|---|---|
| 1 | `walk_sound_tick` 归零帧现在做三件事：`$53←9`、置 `$0680` bit3、记锚 `$CB96`（原 `$CBAC` 是 `SFX_SamusJump`） | A | 本文件 §1；ROM `07:CD36`=`20 96 CB`、`07:CB96`=`A9 08 D0 06` |
| 2 | 真正发声仍由**下一帧 NMI** 的 SoundEngine 完成（`$B598`→`$400C-$400F=16 7F 0B 18`，软件 3 帧），未在 tick 内直接写 APU | A | §3 端到端测试；`sound_engine.asm:752-763` |
| 3 | 「连续跑动时每 9 帧一次」在单测里钉住（18 帧两次触发）；重置帧拉长周期、`SamusRun_SetAnim` 尾跳冻结 `$53` 的现象**本卡未改**，仍按规格 §3.2 的逐帧证据 | A（单测）/ A（规格探针） | §4 |
| 4 | TAS 4000 帧首分歧**未前移**：改前/改后同一命令均为 `f1575 $0410 4B` | A | §5 |
| 5 | 账本 `handler_touchlist` 的锚址需随本改动重生成（`0xCBAC`→`0xCB96`）；账本属 `data/status/`，PMO 裁定 (b) 由后续卡闭环，本卡如实标注 | A | §6（含 15 条违规原样与闭环命令） |

## 1. 改动

`crates/legacy-core/src/samus/handler.rs` 的 `walk_sound_tick`（`samL08` 尾件，asm `07:CD2B`）：

```diff
     if wd.wrapping_sub(1) == 0 {
         mem.write_ram(addr, 0x09);
-        crate::frame::DIVERGENCES.with(|d| d.borrow_mut().push(0xCBAC));
+        // `jsr SFX_SamusWalk`（07:CD36）→ `07:CB96`：置 noise-init 旗 bit3。
+        crate::sound::hook::set_sfx_noise_init(mem, SFX_NOISE_SAMUS_WALK);
+        crate::frame::DIVERGENCES.with(|d| d.borrow_mut().push(0xCB96));
     } else {
```

- `SFX_NOISE_SAMUS_WALK = 0x08`（`constants.asm:149`；ROM `07:CB96`=`A9 08 D0 06`）。
- 复用既有入口 `sound::hook::set_sfx_noise_init`（`07:CBA0` 的端口），不新增音频引擎架构。
- 调度相位保持 ROM 原序：`$53` 归零在主循环（`samL08`），`$0680` 由**下一帧** NMI 的
  `SoundEngine` 消费（`frame/nmi.rs:247`）——**不在 tick 内写 `$400C-$400F`**。

## 2. 改前必红（先红后绿）

新增 3 条红灯测试（`tests_walk_sound_delay`），在旧代码（`push(0xCBAC)` 且不置旗）上实跑：

```
test ...::walk_sound_tick_records_sfx_samus_walk_anchor_cb96 ... FAILED
  assertion `left == right` failed: 归零帧应记 SFX_SamusWalk 锚 $CB96（07:CD36 jsr $CB96），不是 $CBAC
    left: [52140]      # 0xCBAC
   right: [52118]      # 0xCB96

test ...::walk_sound_tick_zero_frame_requests_noise_walk_sfx ... FAILED
  assertion `left == right` failed: $0680 bit3=sfxNoise_SamusWalk 必须置位（07:CB96 lda #$08）
    left: 0
   right: 8

test ...::walk_sfx_reaches_apu_noise_registers_via_sound_engine ... FAILED
  assertion `left == right` failed: NOISE_VOL：C=1 恒定音量、音量 6
    left: None
   right: Some(22)     # 0x16
```

`test result: FAILED. 6 passed; 3 failed;`（同模块原有 4 条 + 3 条新红灯里的第 2 条… 见下：
改后同命令 **10 passed / 0 failed**）。

改后实测（`cargo test -p legacy-core --lib tests_walk_sound_delay`）：

```
test result: ok. 9 passed; 0 failed; 0 ignored
```

## 3. 绿测清单与 APU 写序对照

| 测试 | 钉什么 |
|---|---|
| `walk_sound_tick_records_sfx_samus_walk_anchor_cb96` | 归零帧记锚 `$CB96`（唯一一条，不重复） |
| `walk_sound_tick_zero_frame_requests_noise_walk_sfx` | 归零帧后下一帧 NMI 出现 `$400C←0x16`（通过 APU 写序列证实置旗生效，不读 `$0680` 裸址） |
| `walk_sound_tick_nonzero_frame_stays_silent` | 非归零帧只递减：不记锚、无 `$400C` 写 |
| `walk_sound_tick_fires_every_nine_frames_when_running` | `9,8,…,1,9` 周期 9：18 帧恰好两次触发，末值 `$53=9` |
| `walk_sfx_reaches_apu_noise_registers_via_sound_engine` | 端到端四寄存器值 + 软件时长 3 帧 + ClearInitFlags 不重复派发 |
| `non_run_handlers_never_tick_walk_sound` | 卡面「静止/受伤/死亡不发声」的结构证据：stand/jump/dead/door 四个 handler 逐个数帧，`$53` 一帧也不减、不记 `$CB96`、下一帧 SoundEngine 不写 noise 通道 |

APU 写序对照（`SFXData@SamusWalk = $B21D = 16 7F 0B 18`，`07:CB96` 之后的执行链）：

| 寄存器 | 实测值 | ROM 值 | 含义 |
|---|---|---|---|
| `$400C` NOISE_VOL | `0x16` | `0x16` | `--LC VVVV`：L=0 长度计数使能、C=1 恒定音量、音量 6 |
| `$400D` | `0x7F` | `0x7F` | 写入但不参与发声 |
| `$400E` NOISE_LO | `0x0B` | `0x0B` | 噪声模式位 7=0、周期索引 11 |
| `$400F` NOISE_HI | `0x18` | `0x18` | 长度索引 `$18>>3=3`（长度表[3]=2 单位） |
| `$0660` 软件长度 | `3` | `lda #$03` | 软件 3 帧；硬件长度 2 单位≈1 帧（规格 §2.3），两者不可互套 |

## 4. `$53` 节拍（本卡不改结构，只接 SFX）

- 递减点唯一：`07:CD2E` `dec WalkSoundDelay`；写 9 的点只有 `SetSamusRun(07:CC98)` 与归零分支
  （本仓 `handler.rs` 的 `set_walk_sound_delay` 与 `walk_sound_tick`，未新增写点）。
- 单测覆盖连续跑动：9 帧一次、18 帧两次。
- 规格 §3.2 已用逐帧探针（`case-sfxwalk-ef`，1300 帧）钉住三类偏离：
  `SetSamusRun` 连续重置把间隔拉到 11 帧（926→937）、`SamusRun_SetAnim` 尾跳使 `$53` 冻结 18 帧
  （953–970）、恢复后间隔 27 帧。**本卡不改这些结构**——它们是 ROM 原样行为，不是缺陷。
- 静止/跳跃/滚球/point-up/死亡/过门各 handler 不经过 `samL08`，因此不触发 walk；这是**结构保证**，
  不是本函数里的条件分支。
- **受伤仍会发声**（规格 §3.3 A 级）：受伤只写 `$010F/isHit/速度/生命`，不改 `Samus.status`，`samL08`
  照常递减；卡面原文「受伤不发声」不成立，已在 §7 登记。

## 5. TAS 4000 帧：首分歧未前移

同一命令跑两次（改前用 `git stash` 还原 `handler.rs` 并重建 shell；改后恢复）：

```bash
python3 tools/tas_replay_diff.py replay --inputlog movies/lordtom-metroid-100p.inputlog \
  --frames 4000 --range 0400-04FF --allow-rust-missing --out <dir>
```

| | 改前 | 改后 |
|---|---|---|
| 首分歧 | `{'frame': 1575, 'field': '$0410', 'offset': 16, 'emu': 155, 'rust': 154, 'diff_bytes': 4}` | 同左（逐字段相同） |
| 分歧帧数 | 2410/4000（比较 3957 帧） | 2410/4000（比较 3957 帧） |

⇒ 声面改动（`$0680`/`$0660`/APU 写）不进 `$0400-$04FF` 判等面，首分歧保持 #152 已定界的
`f1575 $0410`（属既有残差，见 `docs/findings/tas-round8.md`）。

## 6. 账本口径（`handler_touchlist`）

- 本卡保留了 `DIVERGENCES.push(0xCB96)`（卡面要求「锚变 `0xCB96`、`total_events` 不变」），
  因此账本条目应是 `0xCB96: n_events=207`、`total_events=81832`，与改前同量、仅地址变化。
- **语义提醒**：该 push 原本表示「该 handler 未端口」。walk SFX 现在已经发声（置旗→SoundEngine
  派发），保留 push 会让账本把它继续算作「未端口」，属失真（规格 §5.4 第 3 行）。若后续要
  如实反映，应删除 push → 该条 `207→0`、`total→81625`，并按
  `l4_diff_run.py run-all` + `handler_touchlist.py --write --reason ...` 重生成账本。
- **本卡的裁定（PMO seq2，自动决策）= (b)**：账本与 `rust_test_count` 基线留给后续卡，本卡提交时
  如实标注。依据：`data/status/handler_touchlist.json`、`data/status/baselines/` 都不在本卡
  writeScopes（`crates/legacy-core/src/samus/`、本文件）。
- **因此本卡交付时 `l4` 会在账本上红、`check` 只在 baseline ratchet 上 WARN**——不是代码缺陷：
  - `tools/l4_diff_run.py run-all --allow-dirty`（本卡已跑）：矩阵 `21 / 172 / match 171 / diff 1 / blocked 0`，
    与基线一致。
  - `l4_touchlist_violations(matrix, shots_rust/, data/status/handler_touchlist.json)` → **15 条**：
    14 案各「新记账 addr `0xCB96` ×N 不在触达清单」（11+33+11+11+29+9+7+7+4+8+13+44+13+7=**207**）
    + `total_events 81625 ≠ 81832`。
  - 后续卡按此序列闭环（预计 12 条 / `total_events=81832` / `0xCBAC` 归零并带 `stale_*`）：
    1. 在 `data/status/handler_touchlist.json` 的 `entries` 手补一条归因（工具契约要求人先补）：
       `{"addr":"0xCB96","asm_label":"SFX_SamusWalk（走路步声，ROM 07:CB96= A9 08 D0 06，只置 $0680 bit3；APU 由下一帧 NMI 的 SoundEngine 写 $400C-$400F=16 7F 0B 18）","push_site":"crates/legacy-core/src/samus/handler.rs:358 walk_sound_tick（DIVERGENCES.push(0xCB96)）","asm_ref":"prg7_engine.asm:2930 jsr SFX_SamusWalk → :2578 SFX_SamusWalk: ; 07:CB96；ROM 07:CB96=A9 08 D0 06","n_events":0,"first_tick":481,"cases":{}}`
    2. `python3 tools/handler_touchlist.py --write --reason "#165 走路音效锚 0xCBAC→0xCB96（脚本重算 207 笔）"`；
    3. `python3 gates/cli.py l4` 复跑，期望 `PASS` 且 `l4_touchlist_violations=[]`。
  - 基线：`python3 gates/cli.py baseline update --metric rust_test_count --value 1306 --reason "#165 新增6条净测试（1300→1306），无删测"`。
- 本卡提交时**不手改**任何 `data/status/` 文件。

## 7. 未覆盖 / 已知差（如实登记，不在本卡范围）

1. **落地步声**（规格 §5.3）：`SetSamusStand(07:CF55)` 的 `jsr $CB96` 仍是空占位
   （`handler.rs` 的 `set_samus_stand`），本次只接了跑动节拍；因此「跑动步声有了、落地步声没有」。
2. **守卫路径**（规格 §2.3）：`sound::samus_walk_sfx_init` 命中
   `Missile/Bomb/SpitFlame` 噪声占用时只返回空事件，未执行 `EndNoiseSFX`（清 current/cont 旗 +
   `NOISE_VOL←$10`）。该函数在 `sound/` 下，超出本卡写面。
3. **真实音频波形未验**：判据是 APU 寄存器写序 + SoundEngine 调用次数；未做音频采集/混音核对，
   也未验证硬件长度计数器导致的「可听≈1 帧」。
4. **`$53` 命名冲突**：`zero_page_extra_face.rs` 把 `$53` 同时命名 `SPAN_DOOR_STATUS`，与本文件的
   `WalkSoundDelay` 冲突；属命名面，本卡只登记不改名。
5. **L4 像素矩阵**：本卡只改声面 + 账本锚，理论上不写 PPU；`gates/cli.py check` 已 PASS，
   慢层 `l4` 是否需重跑由账本口径裁定后决定（sidecar 会因锚址变化需要重生成）。

## 8. 复跑清单

```bash
# 1) 红灯（把 handler.rs 的 walk_sound_tick 退回 `push(0xCBAC)` 且去掉 set_sfx_noise_init）
cargo test -p legacy-core --lib tests_walk_sound_delay

# 2) 绿灯
cargo test -p legacy-core --lib tests_walk_sound_delay   # 9 passed
cargo test -p legacy-core                                # 全量

# 3) TAS 首分歧
cargo build -p game-shell-pc
python3 tools/tas_replay_diff.py replay --inputlog movies/lordtom-metroid-100p.inputlog \
  --frames 4000 --range 0400-04FF --allow-rust-missing --out /tmp/r165

# 4) 门禁
python3 gates/cli.py check                              # PASS=24 FAIL=0 SKIP=3 TOLERATED=1
```

## 9. 证据指针

| 证据 | 位置 |
|---|---|
| 入口字节 `$CB96=A9 08 D0 06` / `$CBAC=A9 02 D0 12` / `CD36=20 96 CB` | ROM bank7（`rom/Metroid (USA).nes`） |
| SFX 数据 `$B21D=16 7F 0B 18` | ROM bank0；`sound_engine.asm:25-110` |
| 执行链 `$B598` 守卫/长度 | `refs/m1disasm/SRC/sound_engine.asm:752-763` |
| 实现 | `crates/legacy-core/src/samus/handler.rs`（`walk_sound_tick`） |
| 声音入口复用 | `crates/legacy-core/src/sound/hook.rs:25`（`set_sfx_noise_init`）、`frame/nmi.rs:247` |
| 逐帧节拍探针（规格） | `analysis/traces/case-sfxwalk-ef.frames.jsonl` |
| TAS 前后报告 | `/tmp/r165pre/report.json`、`/tmp/r165/report.json` |
