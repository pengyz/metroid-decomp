# FrameCount 增量时机与 span 帧读序：F3AA bit6 相位规格

> 【2026-11-30 更正】本文件 rev3 的「不改 FC、span 补 UpdateWorld 即可」结论**已被实测否证**。在干净树上按该规格实现后，600 帧首分歧回到 f484 12B（与 #243 相同）；改成「span 排空不提前加 FC」后，12B 的 bit6 消失，但出现槽 4 X 40/41 的 6B 差。**结论改为：单靠一次 `UpdateWorld` 调用＋任何 FC 时点调整都不能闭合；span 的正确语义是「暂停/恢复同一次迭代」，不是「在新帧重跑一次世界更新」。本卡不落任何 crates 改动；#246 应停在设计。**

## 0. 结论

| # | 结论 | 级别 |
|---|---|---|
| 1 | `FrameCount` 地址是 **`$2D`**（`constants_ram.asm:520`）；卡面写的 `$1D` 是 GameMode | A |
| 2 | ROM 增量点：`prg7_engine.asm:207`，`MainLoop` 的 `jsr GoMainRoutine` 之后、`lda #0/sta NMIStatus` 之前 | A |
| 3 | emu f482 的 FC=210；Rust 标准双腿 f481=210、f484=211。f482/f483 六槽 bit6=`[0,1,0,1,0,1]` | A |
| 4 | 甲（span 世界更新用当前 FC，211）→ f484 12B bit6；乙（更新期间 FC−1=210）→ f484 6B 槽4 X 40/41 | A |
| 5 | 单 FC 值无法同时满足：bit6 要 210、Crawler 移动门要 211 ⇒ 不能靠调 FC 时点实现 | A/B |
| 6 | 正确实现是 checkpoint/resume 暂停中的 `GoMainRoutine`，不是每 span 帧调一次 `UpdateWorld` | B（待打点升 A） |

## 1. ROM 证据

```text
MainLoop:            ; 07:C0BC
    jsr GoMainRoutine
    ...
    inc FrameCount   ; prg7_engine.asm:207
    lda #$00
    sta NMIStatus
@waitNMI:
    lda NMIStatus
    beq @waitNMI
    jmp MainLoop
```

`FrameCount=$2D`（`refs/m1disasm/SRC/constants_ram.asm:520`）；`$1D=GameMode`（同文件）。

`UpdateEnemy_UpdateEnData05Bit6 ;07:F3AA`（`prg7_engine.asm:10728-10744`）：`txa / jsr Adiv16 / eor FrameCount / lsr`，即 `bit6=(slot ^ FC)&1`。

`CrawlerAIRoutine_ShouldCrawlerMove ;07:F852`（`prg7_engine.asm:11689-11701`）：`txa / lsr×3 / adc FrameCount / lsr`，返回低 2 位作移动门。⇒ 同一次世界更新里 bit6 与移动门都读 `$2D`，在本模型下应看到同一个 FC。

## 2. 四个实测（同一标准双腿，HEAD 干净树）

| 实验 | 实现 | 600 帧 | 首分歧 |
|---|---|---|---|
| E0 | 基线（无 span 补更新） | 0/600 | 无 |
| E1 | `pending_fc_inc` 在 tick 首兑现（世界更新看到 211），span 补 `world_update_only` | 117/600 | f484 `$0405` 12B，bit6 六槽反相 |
| E2 | 同上，但 gameplay span 排空时不加 FC（世界更新看到 210） | 117/600 | f484 `$0440` 6B，槽4 X emu40/rust41 |
| E3 | 更新期间临时 FC−1 再还原（对影独立实现） | 117/600 | f484 `$0440` 6B，槽4 X 40/41 |

E2/E3 等价：都把 bit6 的 12B 消掉，但都留下同一个槽4 X +1。E1 与 #243 首版形态一致。

## 3. 为什么甲/乙都不闭合

- E1：`world_update_only` 运行时 FC 已是 211（tick 首 `pending_fc_inc`），`F3AA` 的 `(slot^FC)&1` 与 emu 的 FC=210 反相，六槽×2 帧=12B。
- E2/E3：FC 被压回 210，bit6 对了；但 `ShouldCrawlerMove` 同样读到 210，移动门与 emu 的 211 不一致，槽4 在 f482–f484 多走一步（X 40→41）。
- E1/E2 都调用了完整的 `UpdateWorld`，其中包含 `UpdateAllEnemies` 的**移动/转向/外角检查**；而 emu 的 span 是同一 `GoMainRoutine` 被 `WaitNMIPass` 暂停后继续，不是「新一帧重新跑整段世界更新」。因此差异不是 FC 单点，而是**入口级重入**。

## 4. 规格（不实现；给 #246 的阻断结论）

**禁止**把以下之一作为修复落地：

1. 在 span 分支调 `world_update_only`（E1 已否证）；
2. 在 span 期间临时改 `FrameCount`（E2/E3 已否证）；
3. 复用整个 `main_loop_iter`（会重复 `GoMainRoutine`/FC）。

**阻塞条件**：`#246` 必须先完成「F345 入口 checkpoint/resume」设计——在 `UpdateWorld` 内部可暂停点保存继续位置（或把 `UpdateAllEnemies` 拆成 F3AA 与移动两个可分别注入 FC 的相位），并证明 bit6 与移动门能同时匹配 emu。

**下一探针（升 A 所需）**：在 `F3AA`、`ShouldCrawlerMove/F852`、`F345`、`F351` 各下 ctwrite/cputrace 打点，逐 hf 记录读到的 `$2D` 与写出的 bit6/X。判据：

- 若同一 hf 内 F3AA 读到 210 而 F852 读到 211 ⇒ ROM 在同一世界更新里 FC 被改写，等价于「更新跨过了 FC 增量点」，checkpoint 模型成立（A）。
- 若两者都读 210/211 且 X 仍不同 ⇒ 差异在移动/外角检查内部状态，需拆 `CrawlerInside/OutsideCornerCheck` 的写点。

## 5. 验收判据（给后续实现卡）

| # | 预测 | 否证判据 |
|---|---|---|
| P1 | 采用 checkpoint/resume 后，f482/f483 六槽 bit6=`[0,1,0,1,0,1]`，计数 `F345=1/F351=6/F3AA=6/F37F=2` | 任一槽反相或计数≠1/6/6/2 |
| P2 | 600 帧 0 分歧 | 出现 12B（FC 相位）或 6B X（移动门） |
| P3 | 2400 帧首分歧仍 f1904 `$0431` 4B | 首分歧前移到 f467/f482 |
| P4 | f481/f484 的 FC 仍 210/211 | FC 变 209/210 或 211/212 |

## 6. 复跑

```bash
# 标准双腿（干净树）
python3 tools/tas_replay_diff.py replay \
  --inputlog movies/lordtom-metroid-100p.inputlog --frames 600 \
  --out /tmp/r245-clean --allow-rust-missing

# emu FC：capture 0x2D
python3 - <<'PY'
import re
h=open('analysis/traces/case-span227rom_f00482_s482.ram.hex').read()
b=bytes.fromhex(re.sub(r'[^0-9a-fA-F]','',h))
print('FC',hex(b[0x2d]))
print('bit6',[(b[0x400+i*16+5]>>6)&1 for i in range(6)])
PY
```

## 7. 边界与分级

- §1/§2/§3 的 FC、E0–E3 结果：A（命令与产物在手）。
- §3 的「更新跨过 FC 增量点」、§4 checkpoint 设计：B（无逐入口 `$2D` 打点）。
- 本卡 `crates/` 零改动；临时实验补丁已回滚（`git diff --stat -- crates/` 空）。
- `gates/cli.py check` 在干净树 PASS=24/0/3/1（复跑见提交证据）。
