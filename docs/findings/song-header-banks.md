# 曲头跨 bank 抽取修复（#273）

## 结论

1. 根因（A 级）：`SongHeaders`（`$BD31`）在 7 个 bank 里各有一份，但**只有「该曲执行 bank」的那份带真实乐流指针**；其余副本是 `$0100/$0300/$0500/$0700` 一类的占位。`extract.rs` 原来固定读 `SONG_HEADERS = 0x3D31`（bank0 副本），6 条区域曲因此拿到假指针，播放时四通道 `stream=None`、寄存器停在上一首旧音高（听感「低音长音」）。
2. 修法：按「曲 → 执行 bank」表抽取曲头与流；流与曲头同 bank（`bank_source_offset`）。
3. 验证：新单测在「全 bank0」旧行为下红（`bank0 地址 0100 < $8000`），修复后 12 曲 48 通道基址全部落在执行 bank 的 `$8000-$BFFF` 且流非空；`pack-tool verify` 全段通过；三区音频门禁 3/3 PASS（Kraid 此前因延迟起播为 FAIL，现 PASS）。

## 曲 → 执行 bank（ROM 逐 bank 实测，A 级）

| 曲（`SongHeaderOffsetTable` 序） | 执行 bank | 曲头流指针（ROM 实读） |
|---|---|---|
| 0 Ridley | 4（4/5/6 同） | `b0 22 b0 31 b0 00 00 00`（$B022/$B031/$B000/空） |
| 1 Tourian | 0（各 bank 同） | `03 00 00 59 be 47 be 62 be` |
| 2 ItemRoom | 0（各 bank 同） | `03 00 00 da bd dc bd cd bd` |
| 3 Kraid | 4（4/5/6 同） | `b0 3f b0 41 b0 aa b0 00 00` |
| 4 Norfair | 2 | `b0 26 b0 57 b0 8b b0` |
| 5 Escape | 3 | `b0 4d b0 00 b0 cf b0 5a b1` |
| 6 MthrBrn | 3 | `b1 8c b1 8e b1 61 b1 00` |
| 7 Brinstar | 1 | `b0 57 b0 c1 b0 2b b1` |
| 8 FadeIn | 0（各 bank 同） | `3e be 1d be 36 be 00 00` |
| 9 PowerUp | 0（各 bank 同） | `f7 bd 0d be 08 be 00 00` |
| 10 End | 0（真实；其余 bank 假） | `ac c5 ad f5 ac 8e ae` |
| 11 Intro | 0（真实；其余 bank 假） | `b9 b0 00 b0 76 b0 15 b1` |

代码里的表：`crates/game-data/src/extract.rs` `const SONG_BANKS: [u8; 12] = [4,0,0,4,2,3,3,1,0,0,0,0]`。

## 改动

- `crates/game-data/src/extract.rs`
  - 删掉「历史 quirk：$0100/$0300/… 是音乐 RAM 地址，必须复刻」的注释与 `StreamBases` 段说明；
  - 新增 `SONG_BANKS`、`song_header_index`、`song_header`、`read_until_in_bank`；
  - `extract_song_headers` 按曲逐 bank 拼 12×13B；`extract_music_streams` 用同一 bank 读流。
- `crates/game-data/src/assets.rs`：`sound_tables_match_rom_anchors` 首行锚从 bank0 `0B FF F5 00 00` 改为 Ridley 执行 bank4 `0B FF F0 01 01`（契约随数据源修正，非放宽）。
- 新增单测 `song_stream_bases_resolve_in_each_songs_execution_bank`（需 `--features extract`，因 `extract` 是 pack-tool 专用 feature）。

## 验证记录

```text
# 红（把 SONG_BANKS 临时改成全 0，模拟旧行为）
thread '...song_stream_bases_resolve...' panicked:
  called `Result::unwrap()` on an `Err` value: "bank0 地址 0100 < $8000（切 bank 窗口外）"

# 绿
cargo test -p game-data --lib --features extract → 66 passed
cargo run -q -p pack-tool -- extract --rom 'rom/Metroid (USA).nes' --out assets/metroid.pack
cargo run -q -p pack-tool -- verify  --rom 'rom/Metroid (USA).nes' --pack assets/metroid.pack → 全部段校验通过
bash tools/audio_gate_regions.sh ./target/debug/game-shell-pc /tmp/g273
  PASS brinstar / PASS norfair / PASS kraid （3/3）
python3 gates/cli.py check → PASS24/0/3/1
```

## 边界

- 不改 `sound/`/`apu.rs`、不改 lag 表/判据；`assets/metroid.pack` 由 `pack-tool extract` 重新生成（仓库内该文件不入库，构建期重新生成）。
- TAS 回归以 2400 帧 `replay` 报告为准（见提交说明）。
