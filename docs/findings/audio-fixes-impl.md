# #577 声音修复：缩卡两条在 HEAD 已实现（证据链）

结论：缩卡后的两条（跳跃 SFX 旗、首区曲头顺序）**在当前 HEAD 均已实现**，
无需再改代码；本卡按「已实现，无需变更」交付，并给出可复核的文件:行与引入提交。
其余三条（长播杂音、SFX 后恢复、低血量警报）按 PMO 裁定写「证据不足，待 #579 落盘」。

## 1. 跳跃 SFX 旗（ROM `SetSamusJump → SFX_SamusJump → $0681 |= 0x02`）

- HEAD 写点：`crates/legacy-core/src/samus/handler.rs:617`
  `mem.or_sfx_sq1_init(0x02); // SFX_SamusJump（sfxSQ1_SamusJump）`
  注释引 ROM `07:CFF0: jsr sub_CBAC`（= `lda #$02; ldx #1; ora $0681; sta`）。
- 既有断言：同文件 `:2590` 测试断言 `SFX_SQ1_INIT & 0x02 == 0x02`。
- 引入提交：`962eebca feat(samus): 起跳/普通束 SFX 旗 + BGM 下游对照（#239 第一批）`。

## 2. 首区曲头顺序（曲号行，不是 `$BBFA` 字节偏移）

- HEAD 取数：`crates/legacy-core/src/sound/hook.rs:290-293`
  `let off = idx * 13; ... song_headers()[off..off+13]`；
  注释明确「`SongHeaderOffsetTable($BBFA)` 是 `$BD31` blob 内的字节偏移（130=10×13），
  当行下标会读到第 10 行（End 曲头）；正确行号=曲号 idx」。
- 引入提交：`4c7be467 fix(sound): 首区 BGM 曲头按曲号行取数，不再把 $BBFA 字节偏移当行下标（#530）`。

## 3. 为什么不是「再修一遍」

- 两条的 ROM 语义、Rust 写点、测试/取数位置都在 HEAD 存在；再写入只会重复或改坏既有锚。
- 本卡初始前提（`crates/legacy-core/src/audio/` 写面、`$0681 bit0x04` 无写点）经实测均不成立：
  音频在 `sound/`，bit0x04 已在 `samus/handler.rs:419`。

## 4. 未复现三条（证据不足，待 #579）

| 现象 | 现状 |
|---|---|
| 长播杂音 | 需要 #579 的落盘结论与可复听锚点；本卡无改动 |
| SFX 后恢复 | 同上 |
| 低血量警报不复播 | 同上 |

## 5. 边界

- `crates/` 零改动；只新增本文件。
- check：PASS25/0/3/1（仅文档变更）。
