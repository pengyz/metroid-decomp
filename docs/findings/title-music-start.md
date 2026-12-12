# #557 title 音乐启动：无预设路径「boot 段出声」根因定界（否证）

## 结论
卡面第 1 条「无预设 400 帧音频全零/曲头 End」不成立；且 #554 的 init 门控只覆盖 BC77 臂，
f4 那批 `$4000-$400F` 全通道写来自**另一条未定界的链**。本卡按否证交，不硬改。

## 先红读数（HEAD `2a74ccd6`，无预设）
```
cargo run -q -p game-shell-pc --bin game-shell-pc -- --headless --frames 400 --audio-dump /tmp/t557.wav
→ 400 帧；WAV 293,994 采样，非零 275,507，峰值 13,795（不是全零）
cargo run -q -p game-shell-pc --bin game-shell-pc -- --headless --frames 200 --audio-log /tmp/t557.jsonl
→ 首个通道写在 f4（$4000/$4001/$.../$400F）
```

## A 级定界（探针已撤）
- init 臂打印：`f=1 mr=0 gate=true` → f1 被 #554 门控挡住；2–6 帧该臂不再命中。
- 链打印（帧≤6）：每帧 `B289→B28E→B2A7→B2AC→B293→B298→B29D→B2A2→B2B6→B2B1`；
  `0x065D`(MusicLoop)→`B2B6`→`0x0685`(MusicInit)→`B2B1`（`sound/hook.rs:59` 的 LOADER_MAP 映射）。
- 全仓 `initialize_music` 只有 `sound/hook.rs:295`（BC77 臂内）一处调用点。

## 未解
f4 全通道写与「唯一 init 调用点未执行」矛盾；候选：SFX 初始化、提前装载流续写、
`update_all_music_channels` 在 flag 未清时的行为。需下一卡用 `music_ch_state` + 调用点打印定界。

## 证据
- `/tmp/t557.wav`、`/tmp/t557.jsonl`（本地；随本卡 thread 记录）
- HEAD `2a74ccd6`，crates 零改动，`check` PASS25/0/3/1
