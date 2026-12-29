# 阶段 2 S6 音频（声音事件层 + 保真 APU 后端）实施计划

**Goal:** 新内核 `--kernel modern` 拥有确定性的声音事件层（音乐/音效语义）与保真 APU 合成后端，
modern 契约支持 `sfx_triggered` 事件，补齐 S6 音频 T2 证据/人听确认/文档收口并过独立出口复核。

**Architecture:** `game-domain` 放纯声音语义类型（无 NES 地址/无 I/O）；`game-rules-nes` 新增 `sound` 模块
（`SoundEngine` 状态机与帧调度，模拟旧 SoundEngine 语义但不依赖 `game-core`），集成到 `Sim::tick` 末尾，
每帧产出 `SoundFrame`（语义 APU 写流 + sfx_used）；`game-platform/src/apu.rs` 完善 2A03 帧序列器与合成；
`game-shell-pc` 把 `SoundFrame` 写入 `AudioSink`/已有 `--audio-dump`，modern 观察器投影 `sfx_triggered`。

**Tech Stack:** Rust workspace（无新第三方依赖）、`game-data` 音频资产、`game-platform::apu`、
`game-shell-pc` 契约工具、FCEUX oracle 差分、pytest 契约清单。

**Spec:** [stage6-slice6-audio.md](../../spec/stage6-slice6-audio.md) · **Acceptance:** [acceptance-paradigm.md](../../spec/acceptance-paradigm.md) · **基线 master:** `6ccb700b`

## File Structure

- `crates/game-domain/src/sound.rs`（或 `audio.rs`）— 语义 ID/请求/写流/帧输出类型；`game-domain/src/lib.rs` 注册。
- `crates/game-rules-nes/src/sound/{mod.rs,state.rs,music.rs,sfx.rs,engine.rs}` — `SoundEngine`、音乐/SFX 状态机、请求处理。
- `crates/game-rules-nes/src/sim.rs` — `sound` 字段、触发调用点、`SoundFrame` 访问器、reset/密码恢复/模式切换。
- `crates/game-platform/src/apu.rs` — 帧序列器/五通道/混音/采样缺口修复与测试。
- `crates/game-shell/game-shell-pc/src/{modern.rs,contract.rs,script.rs,lib.rs}` — `sfx_triggered` 观测、SoundFrame→AudioSink 路由、`--audio-dump`。
- `data/contract/scenarios.json` + `cases/s6-*.txt` + `tools/contract/oracle_adapter.py` — S6 T2 场景与事件支持。
- `docs/findings/stage6-slice6-audio.md` — 证据/缺口/人听/读数；`docs/design/legacy-retirement-ledger.md` §15；`docs/design/modern-rewrite-development-plan.md` §5.1 S6 行；计划/spec 收口。

## 约束（每个 Task 适用）

- 严格 TDD（先失败测试），每 Task 独立分支 `wp6-taskN-*`；完成后 `RUSTFLAGS="-C linker=clang" cargo test`、
  `python3 gates/cli.py check`（PASS=26/FAIL=0/SKIP=3/TOLERATED=1、strict_hits=0、rust_test_count 基线只升并留痕），
  独立 verifier（`claude -p --permission-mode plan`，只读证伪）pass 后提交（commit message 含 Evidence/Confidence）、
  ff-only 合并 master、push、删分支，再开下一 Task。
- `game-rules-nes`/`game-domain` 禁止依赖 `game-core`/`game-platform`；strict 目录禁 NES 地址/标识字面量，
  且禁止标识符含禁词子串（整词/子串匹配、大小写不敏感：`apu`/`pulse`/`triangle`/`noise`/`bank`/`nmi`/`duty_cycle`/`length_counter` 等，
  普通词如 `impulse` 也会命中；十六进制值 ≤0x07FF 同样命中，代码与测试一律用十进制或命名常量）；代码用中性命名（`Lead1/Lead2/Wave/Percussion/Multi`、`ToneWrite`、`lead_*`/`wave_*`/`percussion_*`）。
  不复制旧 `game-core` 代码/RAM 面；数据从 `game-data::assets` 语义访问器读取（Task1 必须新增按 SFX 序号访问器，
  禁止 strict 代码调用带地址参数的 `sfx_record4`）。存量迁移目录（`game-platform/src`/`game-shell`/`game-data/src`）
  的 architecture-boundary legacy 命中基线不得上涨；若无法避免必须停下另开基线 commit 并请用户确认，不得在功能里改基线/白名单。
- 不改门禁/阈值/白名单、不改旧 oracle 或既有 31/34 场景预期；不改 `crates/game-core`；不把过程流水账写入 spec/findings。
- 验证日志放 `/tmp/s6_task*.log` 并在计划读数引路径/退出码；不能伪造 pass/隐藏缺口。

---

### Task 1: 声音语义类型与数据访问封装（纯逻辑、TDD）

**Files:** `crates/game-domain/src/sound.rs`（Create）、`crates/game-domain/src/lib.rs`（Modify）、
`crates/game-data/src/assets.rs`（如需补只读访问器）、`crates/game-rules-nes/src/sound/mod.rs`（Create）。

- [x] 写失败单测：`SfxId` 覆盖 31 条 SFX（含 GamePaused/TimeBombTick）、`MusicId` 12 个；`SfxChannel` 5 类
  （`Lead1/Lead2/Wave/Percussion/Multi`）；`ToneWrite` 语义写流枚举与 `SoundFrame` 组合；`game-data` 访问器对 sfx_data/song_headers/song_header_offsets/
  `song_stream`/`volume_envelope`/`music_notes`/`note_length_at` 的锚值断言（如 SFXData 前 14 字节、
  Brinstar/Tourian 头、Offsets 表、包络 1 序列、音符表首项）。
- [x] 实现类型与访问封装；不出现 NES 地址字面量/禁用标识符子串；`sfx_record_by_id` 从 `sfx_data` 的 4B 记录区按序号
  取数（不把绝对地址传入 strict 目录）；`cargo test -p game-domain --lib`、`cargo test -p game-data --lib`。
- [x] 独立 verifier `v-stage6-task1` pass 后提交 `feat(domain): 阶段2 S6 Task1 声音语义类型与数据封装`。
  - 验证（2026-12-21）：`cargo test -p game-domain --lib` 67 passed、`cargo test -p game-data --lib sound_semantic_accessors_match_pack_anchors` 1 passed、`cargo test -p game-rules-nes --lib` 458 passed、`gates check` PASS=26 FAIL=0 SKIP=3 TOLERATED=1（strict_hits=0，rust-tests 基线 2117）；`v-stage6-task1` verdict=pass（非阻断：注释位置已修、补 `song_stream` 锚值断言；`ToneWrite::DirectLoad` 语义/测试归属留 Task2 澄清）。

### Task 2: `SoundEngine` 状态机与十 cycle 帧调度

**Files:** `crates/game-rules-nes/src/sound/{state.rs,music.rs,sfx.rs,engine.rs}`、`crates/game-rules-nes/src/lib.rs`、
`crates/game-rules-nes/src/sound/mod.rs`、`crates/game-rules-nes/Cargo.toml`（仅内部模块）；实施中补 `crates/game-domain/src/sound.rs`（Wave/Percussion Aux 写口）、`crates/game-data/src/assets.rs`（音频语义表访问器）与 `data/status/baselines/*`（测试数基线）。

- [x] 写失败单测（测试名也用 `lead_*`/`wave_*`/`percussion_*`/`frame_cycle_*` 中性命名）覆盖：请求旗 MSB 优先与同通道
  高位优先扫描；十 cycle 顺序（`PercussionInit/Cont`、`MultiInit/Cont`、`Lead1Init/Cont`、`WaveInit/Cont`、
  `MusicLoop/Init/Continue`）+ 第11段 `ContinueMusic` 与尾清 6 init 旗；静音位同帧压过全部；暂停首帧清声且18帧内每4帧
  重放 GamePaused；SFX 优先音乐/占用与恢复（含通道号语义）；SFX 4B 写序（中性通道名 Lead1/Lead2/Wave/Percussion）；
  音乐初始化/音符/包络/Wave linear/循环/曲终；SFX 帧计数归零与 repeat 计数；`SoundFrame` 写流确定性。
- [x] 实现 `SoundEngine`（纯逻辑，无 I/O/墙钟/`game-core`），数据经 `game-data`；逐类对照 `audio-engine.md` 语义
  （旧 `game-core/src/sound/*` 只读参考，不复制 RAM 面）；补 `cargo test -p game-rules-nes --lib sound::`。
- [x] 独立 `v-stage6-task2` pass → 提交 `feat(core): 阶段2 S6 Task2 SoundEngine 帧调度与音乐/SFX 状态机`。
  - 验证（2026-12-21）：`cargo test -p game-rules-nes --lib sound::` 44 passed；`cargo test --workspace --locked` 2161 passed/0 failed/1 ignored；`gates/cli.py check` PASS=26 FAIL=0 SKIP=3 TOLERATED=1（strict_hits=0，legacy 2058 未上涨，rust-tests 2161/2161）；`v-stage6-task2d` verdict=pass（b1/b2 首拍 guard 与占用测试闭合；非阻断：补 percussion SFX 结束后音乐恢复端到端断言、`ToneWrite` 含义已核对）。

### Task 3: APU 后端帧序列器与五通道/混音缺口

**Files:** `crates/game-platform/src/apu.rs`（Modify）、`crates/game-platform/src/lib.rs`（如需导出）、
`docs/spec/apu-synth.md`（实施后日期更正，不改历史）。

- [x] 写失败单测（中性命名，避免新增 legacy 命中）：`$4017=$C0` 写立即 Q+H 并复位帧序列器；每帧 3Q+2H；5 步模式无帧内
  +37281 事件；`$4015=$0F` 初值/通道使能；长度计数器每帧两 half 递减（halt/loop 不减）；包络/Wave linear 每帧三次 quarter；
  Lead1/Lead2/Wave/Percussion 输出与混音/44.1k 采样；现有 Lead（pulse）测试不回归。**不增加 `architecture-boundary` 的
  legacy 命中计数**（新标识符/十六进制字面量改用中性名/十进制/已有常量；若必然上涨则停止并请用户另批基线 commit）。
- [x] 实现按 [apu-synth.md](../../spec/apu-synth.md) §5.2 修复；`cargo test -p game-platform apu`。
- [x] 独立 `v-stage6-task3` pass → 提交 `fix(platform): 阶段2 S6 Task3 APU 帧序列器与合成缺口`。
  - 验证（2026-12-21）：`cargo test -p game-platform --lib apu` 19 passed；`cargo test --workspace --locked` 2166 passed/0 failed/1 ignored；`baseline update rust_test_count 2161→2166` 留痕；`gates/cli.py check` PASS=26 FAIL=0 SKIP=3 TOLERATED=1（strict_hits=0，legacy 未上涨，rust-tests 2166/2166）；`v-stage6-task3` verdict=pass（非阻断 N1 `#[cfg(test)]` 访问器、N2 7457/22371 边界断言、N6 spec 日期更新已并入）。HEAD 遗留的 `noise_lfsr` 测试无 `#[test]`/重复属性问题一并修复。


### Task 4: Sim 接入 SoundEngine 与 modern `sfx_triggered`

**Files:** `crates/game-rules-nes/src/sim.rs`、`crates/game-rules-nes/src/sound/*`、
`crates/game-shell/game-shell-pc/src/{main.rs,modern.rs,contract.rs,lib.rs,script.rs}`、
`docs/spec/presentation-contract.md`（新增 §4.4.4 音效事件语义，并同步 §4.5 事件目录引用，不改历史）。

- [x] 先写失败测试：Sim 每帧末尾 tick 一次 SoundEngine、`sound_frame()`/`sfx_used()` 访问器、reset/密码恢复清声音；
  modern observer 在 `sfx_used[0..3]` 0→非0 时输出 `sfx_triggered{channel}`（1..3，与 oracle 同条件/同 EVENT_ORDER）。
- [x] `Sim` 加 `sound: SoundEngine` 字段与 `sound_frame()`/`take_sound_frame()`/`sfx_used()`（`SQ1/SQ2/TRI` 三槽）；
  tick 接入点与确定性测试；modern `supported_event("sfx_triggered")` + 观测器差分（0→非0 输出 channel 1..3，EVENT_ORDER 不变）；
  平台壳把 `SoundFrame` 的 `ToneWrite` 映射为寄存器写并送 `AudioSink`；**修改 `main.rs` 的 modern `legacy_only` 守卫，
  放开/接通 `--audio-dump` 与 `--audio-log` 到 `modern.rs::run_scripted_modern`**，并加 CLI 测试证明 `--kernel modern --audio-dump`
  与 `--audio-log` 可用、`--audio-log` 写流与 `SoundFrame` 逐条一致。
- [x] `cargo test -p game-rules-nes --lib`、`cargo test -p game-shell-pc`、`cargo build --release -p game-shell-pc`；
  `python3 tools/contract/run.py check`；独立 `v-stage6-task4` pass → 提交 `feat(core,platform): 阶段2 S6 Task4 Sim 音频接线与 sfx_triggered`。
  - 验证（2026-12-21）：`cargo test --workspace --locked` 2171 passed/0 failed/1 ignored（`-p game-rules-nes --lib` 503，game-shell-pc lib 60 + 集成测试 1）；`baseline update rust_test_count` 2166→2170→2171 留痕；`cargo build --release -p game-shell-pc` 成功；`tools/contract/run.py check` 40 字段/15 事件/34 场景/0 容差通过；`gates/cli.py check` PASS=26 FAIL=0 SKIP=3 TOLERATED=1（strict_hits=0、legacy_hits=1935 baseline=684 未涨）；`v-stage6-task4` verdict=pass（非阻断：CLI 集成测试纳入提交、sound.tick 自增后 tick_count 参数留待 Task5/6 确认、reset_sound 重建引擎不发 silence 写流、modern 测试尾格式）。

### Task 5: 游戏玩法 SFX 触发点全量接入

**Files:** `crates/game-rules-nes/src/{player.rs,weapons.rs,enemies/*,pickup.rs,door.rs,elevator.rs,statues.rs,world.rs,sim.rs,tourian.rs}`（按实际需要）、
`crates/game-rules-nes/src/sound/*`、`docs/findings/stage6-slice6-audio.md`（触发映射表）。

- [x] 先写失败语义测试/期望表：玩家跳跃/行走/落地/射击/导弹/炸弹/受击/死亡；敌人/Boss 受击/击杀/弹幕；
  拾取/门/电梯/雕像/EndTimer/Tourian/密码错误；对齐旧 `sound/hook.rs` 与规格 §R6.3 的触发条件（含重复触发守卫）。
- [x] 在各语义事件点调用 SoundEngine 请求（不直接写 APU、不引入游戏逻辑分支以外的副作用）；补确定性/边界测试。
  - 实现（2026-12-21）：`player.rs` walk delay/request 帧序；`sim.rs` 玩家事件/Beep<170/Ice优先/PasswordRejected/静态拾取静默；`enemies/common.rs` hurt 音前置、Metroid 双音效、敌人掉落 Pickup、type7 OutOfPipe；`door.rs` 蓝静默/非蓝门 SamusBall/Metal；`statues.rs`、`tourian.rs`、`weapons.rs`、`dragon.rs` pending SFX。触发映射与缺口见 `docs/findings/stage6-slice6-audio.md`。
  - 验证（2026-12-21，修复第三轮 verifier 阻断后）：`cargo test -p game-rules-nes --lib task5` 26 passed；`cargo test --workspace --locked` 2190 passed/0 failed/1 ignored；`baseline update rust_test_count` 2185→2190 留痕；独立 `v-stage6-task5`（第三轮）blocked：Door 开门/LetSamusIn、Mellow explode、跑跳/UP跳 SamusJump、跑跳带方向落地 SamusWalk、Skree 致死 SamusDie 已修复并补测。
- [x] 全 workspace 测试与 `gates/cli.py check`；独立 `v-stage6-task5` pass → 提交 `feat(core): 阶段2 S6 Task5 玩法 SFX 触发点`。
  - 复核（2026-12-21）：`v-stage6-task5-r4` verdict=pass（无阻断）；非阻断建议已处理：配对门 pending 断言、Skree 断言文案、SFX_SamusWalk 标签更正；其余列 findings 缺口。

### Task 6: 音乐与流程触发点接入（标题/暂停/区域/物品/结局）

**Files:** `crates/game-rules-nes/src/{flow.rs,ending.rs,sim.rs,pickup.rs,world.rs,tourian.rs,sound/*}`、`docs/findings/stage6-slice6-audio.md`。

- [x] 先写失败测试覆盖：启动/标题/暂停/GameOver/结局音乐切换；区域/电梯 BGM；物品房 BGM/PowerUp BGM（不伪造
  `$0684` 请求语义）；WaitTimer240 后恢复区乐；结局/静音/暂停音效；跨区/密码恢复重开后的音乐状态。
- [x] 按 [bgm-switch-spec.md](../../spec/bgm-switch-spec.md) 与 [audio-engine.md](../../spec/audio-engine.md) §2.4/§4 接入请求；
  补语义测试与不回归（S1–S5 既有行为）。
  - 实现（2026-12-21）：`sim.rs` 增加 `area_music_id`/`start_music`/`update_item_room_music_for_room`/`finish_door_music` 及标题/开场/FadeIn/区乐/物品房/PowerUp/WaitTimer/暂停/死亡/GoPassword/结局/跨区/密码恢复触发；`door.rs::samus_door_handler` 返回完成 bool。触发映射与缺口见 `docs/findings/stage6-slice6-audio.md` §5。
  - 验证（2026-12-21）：`cargo test -p game-rules-nes --lib task6` 33 passed；`cargo test --workspace --locked` 2199 passed/0 failed/1 ignored；`baseline update rust_test_count` 2190→2199；`gates/cli.py check` PASS=26 FAIL=0 SKIP=3 TOLERATED=1（strict_hits=0）。独立复核：`v-stage6-task6` 第1轮 blocked、r2 blocked、r3 blocked（均仅 findings 旧证据/行号），修复后 `v-stage6-task6-r4` **pass（无阻断）**。
- [x] 全 workspace/gates；独立 `v-stage6-task6` pass → 提交 `feat(core): 阶段2 S6 Task6 音乐与流程触发点`。
  - 复核与验证（2026-12-21）：`v-stage6-task6-r4` verdict=pass（无阻断）；`cargo test -p game-rules-nes --lib task6` 33 passed；`cargo test --workspace --locked` 2199 passed/0 failed/1 ignored；baseline rust_test_count 2190→2199；`gates/cli.py check` PASS=26 FAIL=0 SKIP=3 TOLERATED=1（strict_hits=0、legacy_hits=1935 未涨）。显式缺口（IntroMusicRestart 标题循环）已记 findings §5.2。

### Task 7: 契约场景、回归与 T1 音频事件证据

**Files:** `data/contract/scenarios.json`、`cases/s6-*.txt`、`tools/contract/oracle_adapter.py`（如需验证事件）、
`tools/tests/test_contract_manifests.py`、`tools/tests/test_contract_inputs.py`、`docs/findings/stage6-slice6-audio.md`、`docs/spec/stage6-slice6-audio.md`。

- [x] 设计自然输入（无 provisions）短场景 ≥2：`s6-sfx-flow` 显式 `observe_events:["sfx_triggered"]` 覆盖两次独立 0→非0（间隔 80 帧；通道占用期间再次触发未覆盖，登记 route gap）；
  `s6-bgm-flow` 覆盖音乐切换流程（开场→区域/物品 BGM，WaitTimer 结束后以位置冻结/恢复覆盖暂停/恢复），但它只是流程/状态回归场景（契约不宣称观测音乐，不新增
  `music_started`），音乐语义以 SoundEngine 单测/集成 + WAV 人听验证；先跑 FCEUX oracle 确认自然可达与稳定检查点，
  再写 modern 对比；旧 34 场景回归（不改变既有 34 个场景预期），记录新增/既有偏差，不改阈值。
- [x] 启用 modern `sfx_triggered` 后重采 `t1-any-6725m` oracle/modern（oracle 已有 28690 帧旧/新采集按需重采）；
  记录 `sfx_triggered` 事件计数/首分歧/因果关系，不宣称 T1 到结局（输入本身不到结局）；更新契约测试计数
  **34→34+N（N=新增 S6 场景数）**，并同步 `test_contract_manifests.py`/`test_contract_inputs.py` 与文档。
- [x] `run.py check`、pytest、cargo workspace、gates check/l4/all 如实记录；独立 `v-stage6-task7` pass → 提交
  `test(contract): 阶段2 S6 Task7 音频场景与回归证据`。
  - 验证（2026-12-21）：新增 `cases/s6-sfx-flow.txt`、`cases/s6-bgm-flow.txt`（无 provisions fixture，clone 现有自然路线）与两 T2 scenario（总数 34→36）；`run.py run s6-sfx-flow --kernel modern --skip-oracle` pass、`s6-bgm-flow` pass（2500 帧，WaitTimer 结束后 f2330 暂停/f2390 恢复，f2340/f2380 位置 159 冻结、f2400 位置 172 恢复）；T1 重采记录 oracle 238 vs modern 374 sfx_triggered（修复后 modern 重采）、首分歧 game_mode_changed f18（既有 T1 分歧），见 findings §6；`run.py check` 40 字段/15 事件/36 场景/0 容差通过；`pytest tools/tests/test_contract_{manifests,inputs}.py` 28 passed（全量 tools/tests 有 45 个既有失败：numpy 缺失与旧 sidecar/环境项，非 Task7 引入）；`cargo test --workspace --locked` 2200 passed/0 failed/1 ignored；baseline 2199→2200；`gates/cli.py check` PASS=26 FAIL=0 SKIP=3 TOLERATED=1（strict_hits=0、legacy 1935 未涨）；`gates l4` PASS（judge 需 numpy 环境缺失，FCEUX 判定腿结构记录）；`gates all` selftest 169/173（3 项 numpy 缺失 + 既有 sidecar 触达清单 0xCB96 陈旧；check 26/0）；`v-stage6-task7` r1 blocked（两阻断：致死仍须 T+2 SamusHit、s6-bgm-flow 暂停触发原落在 WaitTimer 冻结期），均已修复重采；`v-stage6-task7-r2` verdict=**pass**（无阻断；非阻断均为如实登记/文案项，见 findings §6.2）。

### Task 8: 离线 WAV 人听确认与 BUG-090 重估

**Files:** `docs/findings/stage6-slice6-audio.md`、`crates/game-shell/game-shell-pc/src/script.rs`（如有缺口）、
`docs/bug-ledger.md`（如需日期更正/状态）。

- [x] 用 **`game-shell-pc --kernel modern --headless ... --audio-dump /tmp/s6_*.wav`** 生成至少 2 段 S6 场景 WAV，
  并用 `--audio-log` 对照 `SoundFrame` 写流一致；记录命令/退出码/帧数/采样率/文件字节。
  - 验证（2026-12-21）：modern boot 缺 `$4015=$0F` 导致初版 WAV 全零，已在 `modern.rs` 帧循环前补 `$4011=0/$4015=$0F` 并把测试扩为 400 帧持续非零样本断言；修复后生成 `s6_sfx_flow`（1100 帧/exit0/1,617,014B/808,485 samples）与 `s6_bgm_flow`（2500 帧/exit0/3,674,976B/1,837,466 samples），RMS 分段非零、无削波（见 findings §7.1）。
- [x] **人耳试听确认音效/音乐发声与卡顿情况；记录客观事实+主观结论（不声称波形等价）**——2026-12-21 用户试听 `/tmp/s6_sfx_flow.wav`、`/tmp/s6_bgm_flow.wav` 后确认“音效和音乐都能听到，没有明显卡顿或爆音”；用户同意提交 Task8。
- [x] 重估 `BUG-090`（按新验收）：关闭/重新归类为已修复（旧 PcAudio v1 桩描述已失效；modern 开机 `$4015` 补齐），保留历史并加日期更正（ledger BUG-090），不顺手改无关 bug。
- [x] 独立 `v-stage6-task8` pass → 提交 `docs(stage2): 阶段2 S6 Task8 离线出声与人听确认`。
  - 验证（2026-12-21）：`v-stage6-task8` 复核 verdict=pass（无阻断）；用户试听确认两段 WAV 音效/音乐可听、无明显卡顿或爆音；modern 开机 `$4015=$0F` 修复、WAV/log 证据与 finding §7/BUG-090 重估一致；workspace 2200 pass、gates check PASS=26 FAIL=0 SKIP=3 TOLERATED=1。

### Task 9: findings、ledger §15、开发计划与计划收口

**Files:** `docs/findings/stage6-slice6-audio.md`、`docs/design/legacy-retirement-ledger.md`、`docs/design/modern-rewrite-development-plan.md`、计划、spec。

- [x] 补齐 findings §（证据索引/命令日志退出码/T2/T1/缺口/人听/BUG-090/遗留），ledger 新增 §15 S6 登记，开发计划 §5.1 新增 S6 行并如实写阶段2整体出口状态，spec 实现后状态/日期更正，计划勾选与读数。
  - 验证（2026-12-21）：findings §8、ledger §15、dev plan §5.1 S6 行、spec 状态更正与计划读数已落盘；`run.py check` 40/15/36/0，契约 pytest 28 passed（py310 venv），workspace 2200 pass，gates check PASS=26 FAIL=0 SKIP=3 TOLERATED=1；阶段2整体出口仍未达成。
- [x] 文档门禁 `gates check`/`run.py check`/`pytest`；独立 `v-stage6-task9` pass → 提交 `docs(stage2): 阶段2 S6 Task9 findings与缺口收口`。
  - 验证（2026-12-21）：`run.py check`=0（40/15/36/0）、`gates check`=0（PASS=26 FAIL=0 SKIP=3 TOLERATED=1）、契约 pytest=28 passed（py310 venv）；`v-stage6-task9` 复核 verdict=pass（首轮路径/退出码两阻断已修复，非阻断项保留记录）；findings §8/ledger §15/dev plan §5.1/spec 状态已收口，阶段2整体出口仍未达成。

### Task 10: S6 出口复核与收口

**Files:** 计划/spec/findings/ledger/dev plan。

- [x] 建 `wp6-task10-exit`，独立出口 verifier `v-stage6-exit`（claude plan 只读证伪，抽检实现/测试/契约/缺口/验收范式）。
  - 验证（2026-12-21）：分支 `wp6-task10-exit` 基于 master `29c4476b`；`v-stage6-exit` 只读复核 verdict=pass（无阻断；Task1–10 逐项、架构红线、文档数字与缺口核查通过，findings §8.5）。复核发现 `s6-sfx-flow` 旧 oracle 流 header input sha 与提交 case 不符（17:19 补注释后未重采），已用当前 case 重采 oracle（3 流 sha 一致 `aaeb2cd1…`），重跑 `s6-sfx-flow`/`s6-bgm-flow` 均 pass/match（25/90 checks）；教训“输入文本变更须重采 oracle”记录于 findings §8.5。
- [x] 按 verdict 修正/复验至 pass；更新状态与出口记录；提交 `docs(stage2): 记录 S6 出口复核 pass 并收口`，ff-only 合并 push；记录阶段2整体出口仍待 T1 到结局+用户看录屏、100% 整片回放处置与默认路径切换。
  - 验证（2026-12-21）：已更新 findings §8.5/§8.3、ledger §15（S6 出口通过）、dev plan 顶部与 §5.1、spec 状态、计划勾选；另提交 APU 陈旧注释更正 `956cc399`；仅文档/注释改动。**阶段 2 整体出口仍未达成**：待 T1 any% 到结局 + 用户看录屏、100% 整片回放处置、默认路径从 legacy 切换并完成阶段 2 出口独立复核；`gates all` EXIT=1（既有 numpy 3 项 + T1⑥ sidecar 陈旧）如实挂账。
