# BGM item2：NMI 首拍音乐 tick guard 实现（#256）

日期：2026-12-01。上游：#255 规格 `docs/spec/nmi-music-firsttick.md`、#252 item2 定层。
写面：`crates/legacy-core/src/sound/`、`docs/findings/bgm-firsttick-fix.md`。

## 1. 改了什么

- `sound/music.rs::update_music_channel` 增加 `guard_mask: u8`：当 `guard_mask & (1<<ch) != 0`
  时**只跳过本通道这一次 `dec $0640-$0642`**（不写 `$0640+ch`），其余（`instr_delay!=0` 判定、
  首音符/长度装载链）照跑。
- `sound/music.rs::update_all_music_channels` 增加同名参数，逐通道把 bit 传给单通道函数。
- `sound/hook.rs` 的 MusicLoop 初始化分支（`InitializeMusic` 后同拍 `UpdateAllMusicChannels`）
  传 **`0x0F`**：SQ1/SQ2/Tri/第 4 通道都跳过 init 拍多出来的那次 dec。
- 普通 `continue_music_face` 路径传 `0`（不变）。

## 2. 改前红 → 改后绿（A 级，IRAM 口径 `(addr-0x100)*2`）

`python3 tools/tas_replay_diff.py replay --inputlog movies/lordtom-metroid-100p.inputlog
--frames 120 --out /tmp/... --allow-rust-missing --range 0600-06ff`

| f | 改前 rust `$0640/41/42/43` | 改后 rust | emu 期望 |
|---|---|---|---|
| 7 | 50/6C/50/6C | **51/6D/51/6D** | 51/6D/51/6D |
| 8 | 4F/6B/4F/6B | **50/6C/50/6C** | 50/6C/50/6C |
| 30 | 2E/04/2E/01 | **2F/05/2F/01** | 2F/05/2F/01 |
| 60 | 10/04/10/01 | **11/05/11/01** | 11/05/11/01 |
| 120 | 04/04/04/01 | **05/05/05/01** | 05/05/05/01 |

旁证 `$066A/$066B`：f7=05/05、f8=06/06、f30=03/01、f60=09/01、f120=09/01，与 emu 同表。
`$0643` 保持 f30+ = 01（未被 guard 污染成 02）。

## 3. 与规格的一处偏差（有实测支撑）

规格 §3.3 写「Noise `$0643` 不设 guard（两侧本就匹配）」；但改前实测 f7 `$0643`=6C 而 emu=6D
（同样差 1），只用 `0x07` 时 f7 得 51/6D/51/**6C**；把第 4 通道纳入（`0x0F`）后
f7=51/6D/51/6D 且 f30 起仍=01/01 ⇒ guard 位只在 init 拍生效，不会把它改成 02。
故按数据取 `0x0F`，并留此记录（规格建议在 #255 下一版同步此条）。

## 4. 回归与出声

- 2400 帧（frames 轴 + `--lag-oracle`）：首分歧仍 **f1904 `$0431` 4B（emu119/rust120）**，
  差异 493/2366，与改前一致（`/tmp/v256reg/report.json`）。
- 场景 BGM 出声（真实产物）：`--headless --script /tmp/s256.script --frames 700
  --audio-dump /tmp/bgm256b.wav`（f300 START 进游戏）→ WAV 逐 100 帧 RMS：
  f300–400 **2384.4**、f400–500 **2418.1**、f500–600 **2422.3**、f600–700 **2430.3**
  （峰值 7809–11864）；`$4000`/`$4004` 写入持续存在 ⇒ 区域 BGM 有声，不是「日志有事件」。
- 单测：`sound::music::init_guard_skips_dec_only_for_masked_channel`（guard 位命中不 dec、
  未被掩码的通道照常 dec、别的通道 bit 不影响本通道），`cargo test -p legacy-core --lib` 全绿。

## 5. 边界

- 只改 `crates/legacy-core/src/sound/{music.rs,hook.rs}` 与本文档；未动 `frame/nmi.rs`
  （spec §3.1 曾提议在 engine 加旗，实测直接在 init 分支传掩码即可，无需跨帧状态，杜绝泄漏）。
- 未动 lag 表常数/判据；无 env 钩子；`check` PASS24/0/3/1。

## 6. 复核补充读数（#256 rev4）

- **物品 BGM 回场不倒退**：Tourian 房（`--start-preset bridge-tourian`，f470 在 Samus 脚下 poke
  `pu_MISSILES` 槽与实心块门 `0x62CD=255`）→ f520 起 `missiles/max_missiles` 00→05（拾取生效），
  WAV 逐段 RMS：f400–470 **2252.0**（区域BGM）→ f470–520 **2603.6**（物品乐）→
  f520–560 **2674.5**、f560–600 **2652.0**（回场）⇒ 拾取后区域 BGM 继续可听、未静音。
  语义侧另有既有单测 `item_music_request_advances_then_returns_to_area_music`（`$068D=0x20`→`0x01`）。
- **#249 延迟不倒退**：窗口模式实跑（`xvfb-run game-shell-pc --frames 500`）打印
  `[audio] 实时播放已启用（paplay, S16_LE/44100/mono）`；同期 `pactl` 读 paplay
  Buffer 37,657µs + Sink 10,686µs ≈ **48.3ms**（与 #249 的 49ms 同档，≤100ms 判据不倒退）。
