# 声音修复第一批：跳跃/普通束旗 + BGM 下游对照（#239）

> 卡：`tsk_01M8NNCEXT500DKYBA0Y3Z`（写面 `crates/legacy-core/src/samus/`、`crates/legacy-core/src/sound/`、本篇）。
> 基线 commit：`df1f3329`（#237 收尾）。主机 `Linux`，debug 构建，Mesen 未参与本节。

## 1. 跳跃音（A 级：ROM 原文 + 红→绿 + APU 写日志）

ROM `bank07:CFC5`（SetSamusJump 共体，尾段 `CFF0`）：

```
bank07:CFF0  20 AC CB      JSR sub_CBAC
bank07:CBAC  A9 02         LDA #2
bank07:CBAC  ...           ldx #1 / ora $0681 / sta $0681   （SetSFXSQ1InitFlag）
```

即起跳帧必须把 `SFXSQ1InitFlags($0681)` 的 bit1 置起；SFX 处理器/数据早已端口
（`crates/legacy-core/src/sound/mod.rs:768 samus_jump_sfx_init`、`crates/legacy-core/src/sound/hook.rs:159`），
缺的只是 `set_samus_jump_anim` 里的触发。

修复（`crates/legacy-core/src/samus/handler.rs::set_samus_jump_anim`，`speedY←$FC` 之后）：

```rust
mem.or_sfx_sq1_init(0x02); // SFX_SamusJump（sfxSQ1_SamusJump）
```

先红后绿（`cargo test -p legacy-core --lib sfx_sq1_init_bit`）：

- 旧码：`jump_sets_sfx_sq1_init_bit1` 失败 `left: 0, right: 2`（`$0681 & 0x02 == 0`）。
- 新码：`test result: ok. 2 passed`。

端到端 APU 日志（`--start-preset bridge-tourian`，脚本 `1-599 NONE / 600-601 A / 602-700 NONE`，
`--audio-log /tmp/sfx239c.jsonl`；Samus 状态 `samus_status: 0→2` 恰在 f600）：

| 帧 | `$4000` | `$4003` | 判读 |
|---|---|---|---|
| f600 | —（音乐通道原值） | 0x09 | 跳跃输入帧 |
| f601 | `0x95` | `0xB9` | `@SamusJump $B251` 数据前两字节写入 ⇒ 起跳音真的送到 APU |
| f613 | `0x10` | 0x09 | 12 帧软件时长结束 ⇒ 关闭 |

`$0681` 本身不进 `--audio-log`（该文件只记 APU `$4000-$4017` 写），旗位的证据由上面的单测承担；
`--state-out` CSV 无 `$0681` 列（`script.rs` 不在本卡写面，未扩列）。

## 2. 普通 power beam 开火音（A 级：ROM 原文 + 红→绿 + APU 写日志）

ROM `bank07:D251-D266`（FireSamusProjectile 装弹/放位后）：

```
D260  BE 00 03   LDX $300,Y     ; Objects.0.status
D263  CA         DEX
D264  D0 03      BNE @exit      ; 仅 status==1（普通束）
D266  20 B4 CB   JSR sub_CBB4   ; = lda #$10 → $0681 |= $10（SFX_BulletFire）
```

波/冰各自在 `CheckHorizontalWaveBulletFire(D359)` / `CheckIceBulletFire(D38E)` 分支置
`SFX_WaveFire(0x04)` / `SFX_BulletFire(0x01)`，普通束分支此前完全没有置位。

修复（`fire_samus_projectile_forwards` / `fire_samus_projectile_upwards` 的 `@exit` 之前）：

```rust
if mem.read_ram(base) == 1 {
    mem.or_sfx_sq1_init(0x10); // SFX_BulletFire（sfxSQ1_BulletFire）
}
```

先红后绿：旧码 `power_beam_fire_sets_sfx_sq1_init_bit4` 失败 `left: 0, right: 16`；新码 2 passed。

端到端 APU 日志（`--start-preset bridge-tourian`，脚本 `1-599 NONE / 600-640 B / 641-700 NONE`）：

| 帧 | 写 | 判读 |
|---|---|---|
| f600 | —（待发） | 按住 B |
| f601 | `$4000=0xD6, $4001=0x82, $4002=0x58, $4003=0xF8` | BulletFire SFX 起音包 |
| f604 | `$4000=0x10` | SFX 关闭，音乐通道恢复 |

## 3. BGM 下游：三分支逐个跑（结论：本树不复现静音）

#238 §1.2 的 emu 真值（`case-sound238`/`case-sound238b`）：f466 `$0685=1`（Brinstar AreaMusicFlag）、
f467 `$0685=0`、`$065E=7`，f481 起 127 笔 APU 写（`$4000=10/$4004=10/$400C=10` 清音 + 音高写）。

Rust 侧本轮实测（`crates/game-shell/game-shell-pc`，同一 `PcAudio` + `frame_boundary` 合成径）：

| 分支 | 检查 | 读数 | 判定 |
|---|---|---|---|
| C1 `stream_by_base` 返回 None | `game-data` 既有单测（`crates/game-data/src/sound/mod.rs:67`）；运行时 `stream_bases` 已用于曲头 | 不为 None；`$065E=7` 走 `B2B1` 曲头 | 不成立 |
| C2 PC sink 未消费 | 窗口径 `runtime::run_frame`（`crates/game-platform/src/runtime.rs:18-40`）逐帧 `drain_apu → write_reg → frame_boundary`；`--audio-log` 即该 drain 流 | `--audio-log` 每帧有写；窗口径同一函数 | 不成立 |
| C3 曲头流包为空 | 跑 Tourian 预设 900 帧：f28 起四通道轮转写（`$4000` 52→56 包络、`$4006/$4007` 每 6 帧换音高、`$4002` 每 48 帧换值），f123/f171/f219 有曲段变化 | 流包非空且在推进 | 不成立 |

标题曲（`--script` 300-315 START，600 帧）对照（f451–f500）：

| 帧 | Rust 写（摘） | emu #238 §1.2（f481 起） |
|---|---|---|
| f451 | `$4002=0xC3,$4003=0x0D,$4001=0x7F,$4006=0x5E,$4007=0x08,$4008=0xFF,$400A=0xFC,$400B=0x09,$400C=0x00,$400E=0x01,$400F=0x38,$4000=0xB4,$4004=0xFA` | `$4000=10/$4004=10/$400C=10`（先清）+ `$4002=0xC4,$4003=0x09,$4001=0x7F,$4006=0x75,$4007=0x0C,$400A=0xF9,$400B=0x0A,$400E=0x01,$400F=0x38` |
| f452–f465 | `$4000/$4004` 每帧包络变化（0xB4→0xB5…） | `$4000/$4004` 每帧变值（`34/3D→35/39…`） |

⇒ 本卡无法复现「BGM 静音」：Rust 侧旗→消费→APU 写三段都在跑，写入形状与 emu 同类（差异是脚本相位与曲段，
非静音）。Human 侧仍无声的候选收窄到设备/播放器一层（窗口模式 `aplay` 是否可用会打印
`[audio] 未找到可用播放器…本次静默运行`）；本卡不改合成器/阈值，按卡面不越界。
建议 Human 复测：`game-shell-pc --headless --start-preset bridge-tourian --frames 900 --audio-dump /tmp/bgm.wav`
（能出声即合成/链路 OK，问题在窗口播放器）。

## 4. 顺带发现（未修，出写面，登记为后续卡候选）

`crates/legacy-core/src/frame/memory.rs:748-754` 的 `set_weapon_wave_dir/set_weapon_wave_instr`
把 RAM 面 `$0500+slot` 交给 `write_wram`（WRAM 写）。`slot=0xD0` 时地址 `0x0502+0xD0=0x05D2`
非 WRAM，debug 构建直接 `attempt to subtract with overflow`（我的波束回归子用例触发）；
release 会写进错误存储。ROM 侧是 `$0500,Y` 普通 RAM 面。⇒ 修法应为 typed `write_ram`（或 `$0500` 域句柄），
涉及 `frame/memory.rs`（本卡写面外），建议单开小卡。

## 5. 验跑命令

```
cargo test -p legacy-core --lib sfx_sq1_init_bit     # 2 passed（先红后绿见 §1/§2）
cargo test -p legacy-core --lib                      # 1236 passed
cargo run -q -p game-shell-pc --bin game-shell-pc -- --headless --start-preset bridge-tourian \
  --script /tmp/sfx239c.script --frames 700 --state-out /tmp/sfx239c.csv --audio-log /tmp/sfx239c.jsonl
python3 gates/cli.py check                          # PASS=24 FAIL=0 SKIP=3 TOLERATED=1
```

## 6. 边界与未覆盖

- 只改 `samus/handler.rs`（2 处 SFX 旗），未动合成器、阈值、判定面。
- `$0681` 旗位无 shell 级观测列（`script.rs` 不在写面），以单测承担；APU 日志承担「旗被消费」证据。
- BGM 静音未复现（§3）；若 Human 侧仍无声，需设备/播放器层复测，不在本卡。
- 波束 `set_weapon_wave_dir` 的 WRAM 越界缺陷（§4）未修。
