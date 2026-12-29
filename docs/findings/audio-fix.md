# 音频修复：#353 拾取 SFX 接线 + BGM 身份复核

> 卡 #353（`tsk_01M8XY2AHYYWX1T2800AK2`）。写面：本文件 + `crates/legacy-core/src/sound/`
> （触发点 `enemy/framework.rs` 已在 thread seq9 报备）。

## 1. 拾取无音：根因与修复（A 级）

ROM `UpdateEnemy_Pickup ;07:F483` 两个分支末尾都跳到 SFX 包装：

- 导弹支 `@pickupMissile ;07:F4B7` → `jmp SFX_MissilePickup ;07:CBC0`
  → `lda #sfxSQ1_MissilePickup(%10000000)` → `SetSFXSQ1InitFlag`
  → `ora SFXSQ1InitFlags($0681) / sta`；
- 能量支 `07:F49D-07:F4B4` → `jmp SFX_EnergyPickup ;07:CBBC`
  → `lda #sfxSQ1_EnergyPickup(%01000000)` → 同上 `$0681`。

Rust `crates/legacy-core/src/enemy/framework.rs::update_enemy_pickup`：
两个分支只加弹/回血后直接 `return`，**从未置 `$0681` 位**；`$B6CD/$B6E7` 的
handler 虽已移植（`sound/hook.rs:152-153`、`sound/mod.rs:643-648`），但没有调用者，
所以拾取永远没有 SFX init。

修复（2 行）：

```rust
// 导弹支
mem.or_sfx_sq1_init(0x80); // $F4B7 jmp SFX_MissilePickup($CBC0) ⇒ $0681 |= $80
// 血支
mem.or_sfx_sq1_init(0x40); // $F49D.. jmp SFX_EnergyPickup($CBBC) ⇒ $0681 |= $40
```

测试 `enemy::framework::tests_pickup_flicker::pickup_touch_sets_sfx_sq1_init_bits`
（先红后绿：把两行注释掉后 FAILED，恢复后 passed）：

```
cargo test -q -p legacy-core --lib pickup_touch_sets_sfx_sq1_init_bits
```

**音频级证据（2026-12-03 补，qa seq10）**：新测试
`sound::sfx_pickup_tests::pickup_flag_reaches_sq1_apu_registers` 走完整派发链——
`$0681` bit7 → `frame/nmi.rs::sound_engine` 的 SQ1 链（`hook.rs:52/60` →
`B293`）→ 断言 `apu_log` 新增 `$4000-$4003` 写；把置位行注释掉后 FAILED、
恢复后 passed。即「拾取→旗→SQ1 APU 写」两段都有先红后绿：

```
cargo test -q -p legacy-core --lib pickup_flag_reaches_sq1_apu_registers
```

## 2. BGM「播错」：没能复现成「换曲」，读数指向同一首 Brinstar

探针（临时，已撤）跑 `--start-preset missile-start --frames 900`：

| 读数 | 结果 |
|---|---|
| 进游戏后 `start_music` | fc=194，`$0685`（进入前）=00 ⇒ 置 Brinstar 旗 |
| `InitializeMusic` | flags=`01`（music_Brinstar）、曲头 `17 00 00 02 01 00 AC C5 AD F5 …` |
| 旋律通道 `$4006/$4007` | 0x052/0x166/0x144… ⇒ **330–350 Hz** |
| Mesen 参考 `analysis/audio/268/brinstar.wav` 5–15 s | 主峰 351 Hz |
| `$4000/$4004` | 恒 0x34（duty0、音量4）；SQ1/TRI 低音 73/110 Hz 同音量 ⇒ 低音压住旋律 |

⇒ 曲目身份（flags=01 Brinstar）与旋律音高（330–350 Hz）都和参考同量级；
**没有观察到换错曲**。听感「乱」更像混音/音量平衡（低音与旋律同 4/15），
不是音序器读错曲流；本卡不改混音参数（会动听感，需单独裁决）。

复现命令：

```bash
game-shell-pc --headless --start-preset missile-start --frames 900 \
  --audio-dump /tmp/bgm353b.wav --audio-log /tmp/bgm353b.jsonl
python3 tools/audio_gate.sh            # 单区/跳/道具门禁（PASS）
bash tools/audio_gate_regions.sh       # 三区身份门禁：brinstar/norfair/kraid 均 PASS
```

三区门禁 2026-12-03 实跑：`PASS brinstar / PASS norfair / PASS kraid`（脚本逐区
`audio_assert`，阈值与 #258 同口径）；它验的是「进区后 BGM 有声且非噪声级静音」，
不验曲目 id 与参考音高序列——那部分需要 #352 的参考帧清单才能逐拍对照。

## 3. 边界与残余

- 未改 `sound/` 曲流/音量/合成器参数；BGM 若仍有「播放错误曲目」的具体场景，
  需要 Human 给区域+时刻（例如「Kraid 进门后」「电梯后」），我再按该点取证。
- 拾取 SFX 的触发点在 `enemy/framework.rs`（2 行）；卡面允许「必要时触发点须在
  thread 说明」，已报备（thread seq9）。
