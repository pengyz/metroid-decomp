# tas-round16：f467 首分歧——「首次 GameEngine/F345 位相」负结果

> 卡 #401：`tsk_01M90MS6SAQSZRDNQDVNGD`。规格 `docs/spec/f467-fix-plan.md`（#397）。
> 结论：**在 `crates/legacy-core/src/frame/` 写面内，把首次 GameEngine/F345 延后一拍
> 不能满足卡面锚**；而且规格 §0 给的本 HEAD 基线（f468=2B、f469=0B）**在当前树上复现不出来**
> （实测 f468=3B、f469=2B）。根因不是单一排程位相，而是 `CheckIfVisible($F37F)` /
> `UpdateEnData05Bit6($F3AA)` 对每槽混合奇偶的可见性计算——它在 `enemy/` 层，不在本卡写面。

## 0. 复现（当前 HEAD）

```bash
python3 tools/tas_replay_diff.py replay \
  --inputlog movies/lordtom-metroid-100p.inputlog \
  --frames 600 --start 28 --out /tmp/r401b --allow-rust-missing
```

| 变体 | 首分歧 | compared | diverge | f466 | f467 | f468 | f469 |
|---|---|---|---|---|---|---|---|
| 基线（未改） | f467 `$0405` 5B（emu 00 / rust 40） | 571 | 126 | 0B | **5B** | 3B | 2B |
| A：入口拍 `iter_wait()` | f468 `$0405` 8B | 570 | 131 | 0B | **0B** | 8B | 7B |
| B：入口拍关 FC 自增 | f467 `$0415` 5B | 571 | 132 | 0B | **5B** | 8B | 8B |

证据：`analysis/verify/401/{baseline-report.json,variant-wait-report.json,variant-fc-report.json}`。

## 1. 为什么「延后一拍」会破坏 f468/f469

变体 A 把入口拍整拍空掉（含前置/世界推进），f467 归零，但下一拍 `UpdateWorld` 里所有
按时间推进的子系统一起晚了 1 拍 ⇒ f468 从 3B 涨到 8B、f469 从 2B 涨到 7B。
这正撞卡面「不许为了 f467 破坏 f468/f469」。

## 2. 为什么「只改 FC 位相」也不行

F3AA（`bank07:F3AA`，seed `reference/seed/metroid.asm:107927`）：
`LDA $405,X; ASL/ROL(carry=bit7); TAY; JSR sub_C2BF; EOR $2D; LSR; TYA; ROR; ROR; STA $405,X`。
结果每槽混合了「旧 data05 的 bit7」与「(sub_C2BF(A,X) xor FrameCount) 的奇偶」。
实测 f467 基线的 5B 分布是 `$0405/$0425/$0445/$0455/$0459`，而**槽1 `$0415` 本来就相等**；
把 FC 奇偶翻一位后 `$0405` 变相等、`$0415` 反而变差 ⇒ 单靠 `$2D` 的位相无法同时对上所有槽，
必须改 `sub_C2BF`/可见性输入（`enemy/slot_cycle.rs` 的 `slots` 面）。

## 3. 规格基线不可达（QA 复核已确认，锚更正建议）

> 【2026-12-04 锚更正建议（对影复核 seq2 确认）】规格 §0 中「f468=2B、f469=0B」应改为
> **当前 HEAD 基线 = f467 5B / f468 3B / f469 2B**；#401 的锚相应改为「首分歧离开 f467」
> 或明确「允许 f468/f469 变化」。这条不在本卡写面（`docs/spec/` 属 #397），需 PMO/规格作者落笔。

规格 §0 写「f468=2B、f469=0B（已脱离 F345 首拍，剩可见性差）」，但当前 HEAD 同命令实测
f468=3B、f469=2B；在改任何代码之前就已经是 3B/2B。⇒ 卡面锚「f468/f469 仍与 §0 一致」
按字面不可满足，需要先统一基线口径（以当前 HEAD 实测为准，或先修可见性再谈 f467）。

## 4. 建议

1. **先做 `enemy/` 可见性面**（新卡，写面含 `crates/legacy-core/src/enemy/`）：
   对齐 `CheckIfVisible($F37F)` 的输入（`$6AF5/$6AF6/$6AFB,X`）与 `sub_C2BF` 的返回，
   以「f467 页 5 字节全零」为目标；这不需要改调度位相。
2. 或者由 PMO 按当前 HEAD 重算锚（f468=3B/f469=2B），本卡只负责「f467 消失」，
   但那就与「不许破坏 f468/f469」的原文冲突，需要明确。

## 5. 边界

- 本卡未改产品代码；两实验均 `git checkout` 回滚，工作树 crates 干净。
- 未改判据、未按帧号特判、未动 `enemy/`。
