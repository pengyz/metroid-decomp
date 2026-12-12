# 事件轴工具首版：按 InArea 分段的对拍读数（#534）

> 缩卡口径（主理人 #534 thread seq2）：首版只做「按 InArea 分段 + 每段 compared/diverge/首分歧」；相位段/吸收窗跳过规则放第二版另卡。
> 段键与不可比规则来自 #527 `docs/spec/event-segments.md`：段键=`$74 InArea`，判等面仍 `$0400-$04FF`。

## §1 工具与口径

`tools/event_axis.py`：

- `--emu-rams`（必填）：FCEUX 整帧 dump（每帧 2048B，第 f 帧=第 f-1 个 2048B 块），用 `$74` 切段、用 `$0400-$04FF` 作 emu 判等面；
- `--rust-states`（必填）：`rust.state.jsonl`；InArea 取 `w.zp[0x74]`，判等面取 `w.iram` 的 `(addr-0x100)*2` 起 512 位 hex；
- `--emu-frames`（可选）：FCEUX `frames.jsonl`（`w.ens=$0400-$04FF`），用于交叉校验 emu 判等面；不一致计入 `emu_face_mismatch` 并跳过该帧；
- `--segments {auto,builtin}`：`auto` 按 emu rams 的 InArea 变化切；`builtin` 用 #527 §2 的 10 段骨架（S1–S10，含开局 FF 段），并与 rams 端点 InArea 逐个比对，越界/重叠/端点不符即报错退出 2；
- `--start/--end/--json/--csv`。

段表（#527 §2）：S1 FF 1–19、S2 0 20–31295、S3 11 31296–62271、S4 14 62272–78016、S5 11 78017–91781、S6 10 91782–91811、S7 0 91812–93786、S8 12 93787–106558、S9 10 106559–112655、S10 13 112656–120540。

段不可比（缺 emu 帧、缺 rust 帧、缺 InArea 键、面交叉校验不一致）一律进 `skipped` 并给出原因计数，**不静默计 0**；声明段相互重叠时直接报错（单测 `test_overlapping_segments_rejected`）。
首版不做相位段/吸收窗跳过（第二版）。

## §2 验证：600 帧已知差异被正确归段

```bash
python3 tools/event_axis.py \
  --emu-rams /tmp/f442/rams.bin \
  --rust-states /tmp/r532q/rust.state.jsonl \
  --start 28 --end 600 --json /tmp/ev600.json --csv /tmp/ev600.csv
```

读数（stdout 原文）：

```
S1 InArea=0 [28,600] compared=571 diverge=126 first={'f': 467, 'bytes': 5, 'fields': ['$0405', '$0425', '$0445', '$0455', '$0459']} skipped=2 {'no_emu': 0, 'no_rust': 2, 'no_key': 0, 'emu_face_mismatch': 0}
```

- 段：`InArea=0` 单段 `[28,600]`（与 #527 S2 的起点一致，窗口内无换区）；
- 已知差异 **f467 `$0405` 5B** 被正确归到该段，compared/diverge 与 `tas_replay_diff` 同窗口读数一致（571/126）；
- `skipped=2` 是 Rust 侧 600 帧内只有 584 行（drain 延迟 16 帧），原因 `no_rust`，未计 0。

## §3 边界与未覆盖

- 不做相位/吸收窗跳过：第二版按 #527 §5 的不可比窗与 #533 的相位片段口径补；
- 段内不细分（S2a 子窗不在首版）；
- 只读：不写 `crates/`、不改 `tas_replay_diff` 默认行为。
