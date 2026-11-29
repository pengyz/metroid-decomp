# lag 相位/累计预算模型规格（替代 V1 权重标定）

- 任务：#181（tsk_01M8JH8D3T3A4K8YMQF26D）
- 上游：#179（V1 权重标定被否证）、#180（`emu L ∩ Rust iter_bogged = 0`、f1861 停拍）
- 写面：仅本文件；`crates/`、`tools/` 零改动
- 状态：机制证据 A 级；常数已由 #183 实测标定（A，见 §7.1 与 `docs/findings/lag-nmi-probe.md`）；f1860 的「队列积压」解释已被否证（见 §5.1 更正）

## 0. 结论

1. **V1 的错不在权重数值，而在判据形状**：`account_iteration_work` 用「本帧 work 是否越过固定阈值」判掉帧。ROM 的实际判据是**每次迭代开始前，VBlank 之后已被用掉多少时间**（NMI 收尾 + 待写 PPU 队列），主循环体只在这段之后才开始。同样的 body 成本，前面 NMI 多花 500 周就会把这一帧推过线。
2. **选定机制 M1（NMI 相位/待写队列耦合）**：NMI 在 `$1A != 0` 时跳过整段 PPU 写（`prg7_engine.asm:250-252`，注释原文 "Skip if the frame couldn't finish in time."）；被跳过的 PPU 数据留在 `VRAMStructBuffer($07A1-$07EF)` / `PPUDataPending($1B)` / `PaletteDataPending($1C)`，下一次 NMI 必须补写。补写的 CPU 时间落在**下一帧的 VBlank 之后、主循环体之前**，于是下一帧可用预算变小。这是「输入相同、f1859 不停而 f1860 停」当前最自洽的解释（M2 是其数值等价形式，M3/M4 尚未排除）。

> 【2026-11-29 #183 实测更正】上段最后的「f1859/f1860」归因被否证：f1859 与 f1860 的 `$1B/$1C/$07A0` 全为 0，f1860 的 NMI 时长 5098 与 clean 基线 5100 相当，没有「补写变长」；`$1A` 在 f1860 末=1 才是下一 NMI 跳过 PPU 段的直接读数。M1 作为「PPU 写延后到下一帧 NMI」的机制仍是 A（f484→485 的 33 字节队列实测），但它**不能解释 f1860 的停拍**；该帧的候选是 body overrun（B，见 §5.1 与 `docs/findings/lag-nmi-probe.md` §5）。
3. **不再使用 per-type 权重**：规格把敌人/列流成本合并成 `body_cycles` 一个量（由 NMI cycle 探针实测），另加 `nmi_fixed + (pending>0?pending_header:0) + pending_bytes*byte_cost` 的相位项。替换的是 `account_iteration_work` 的**阈值判断部分**，不是 `enemy_frame_cost` 的数值。
4. **可证伪（已部分作废）**：§5 的原表按「f1860 由队列积压触发」写；#183 实测否证该前提后，§5.1 的 f1860/f1861 两行不能再用作验收判据（见更正）。L 集五个孤立帧仍可作为**模型输出形态**的检查，但不再是「M1 已解释」的证据。

## 1. 事实基线（A，均已入库）

### 1.1 ROM 主循环

`MainLoop ; 07:C0BC`（`refs/m1disasm/SRC/prg7_engine.asm:199-217`）：

```asm
MainLoop:
    jsr CheckBankSwitch
    jsr UpdateTimer
    jsr GoMainRoutine          ; 世界更新、载房、过门都在这里
    inc FrameCount             ; 07:C0C5；全 ROM 唯一自增点
    lda #$00
    sta NMIStatus              ; 宣告「我要等 NMI」
@loop_waitNMIEnd:
    lda NMIStatus
    bne @exitLoop
    jmp @loop_waitNMIEnd
@exitLoop:
    jsr RandomNumbers
    jmp MainLoop
```

- 每轮迭代跨几个 VBlank = 1 + 迭代内 `WaitNMIPass` 类调用次数（见 `docs/spec/timing-primitives.md` §2.1）。
- `FrameCount` 每轮只 +1；掉帧时外部看到的是「画面冻、`FrameCount` 照走」。

### 1.2 NMI 的让位条件

`NMI ; 07:C0D9`（`prg7_engine.asm:233-281`）：

```asm
    lda #>SpriteRAM
    sta OAMDMA                 ; OAM DMA，固定 ~513 周
    lda NMIStatus
    bne @endIf_A               ; $1A != 0 ⇒ 整段 PPU 写全部跳过
        jsr NMIScreenWrite
        jsr CheckPaletteWrite
        jsr CheckVRAMStructBufferWrite
        jsr WritePPUCtrl
        jsr WriteScroll
        jsr ReadJoyPads
@endIf_A:
    jsr SoundEngine
    jsr UpdateAge
    ldy #$01
    sty NMIStatus              ; $1A ← 1，告诉主循环「NMI 已结束」
```

ROM 在该段前的注释直接写明：主循环"is possible that the main loop routine will not be waiting as it is bogged down with excess calculations. This causes the game to slow down."（`prg7_engine.asm:227-231`）——这是 M1 的 A 级文字证据。

### 1.3 待写队列（相位项的物理来源）

| 符号 | 地址 | 语义 |
|---|---|---|
| `PPUDataPending` | `$1B` | 1 = 有 VRAM 数据待写（`constants_ram.asm:497`） |
| `PaletteDataPending` | `$1C` | 待写调色板号 +1（`:498`） |
| `VRAMStructBufferIndex` | `$07A0` | 待写字节数，上限 `$4F`（`:1190`） |
| `VRAMStructBuffer` | `$07A1-$07EF` | 待写 PPU 数据（`:1204`） |

`CheckVRAMStructBufferWrite ; 07:C2CA`（`prg7_engine.asm:790-808`）：`PPUDataPending==0` 直接 RTS；否则 `VRAMStructWrite` 把整段写完，然后清 index/buffer/pending。`CheckPaletteWrite ; 07:C1E0` 同构。

⇒ 一帧被跳过时，队列**不清**；下一帧 NMI 必须把上一帧的量一起写完。补写耗费的 CPU 周落在下一帧的 VBlank 内，直接吃掉下一帧主循环开始的相位。

### 1.4 观测到的 L 集与计费下界（#180，A）

- emu L（世界页全等 + 引擎前进）5 帧：`f675 / f1575 / f1861 / f2167 / f2349`，三段各 401 帧内均孤立。
- Rust V1 在这 5 帧的 `work` 只有 `18,600–19,800`；加列流 `8,200` 仍 `≤28,000 < 29,780` ⇒ V1 一次都不掉。
- f1859 与 f1860 的敌人类型/数量/列流标志逐项相同（`docs/findings/lag-frame-parity.md` §3）。
- f1861 的 8 B 差是六槽 `data05` bit6 同时停翻 + 槽4 运动量，属「整个 `UpdateWorld` 这一拍没跑」，不是单个敌人逻辑。

## 2. 候选机制与取舍

| # | 机制 | 可观测判据 | 观测方法 | 取舍 |
|---|---|---|---|---|
| M1 | **NMI 相位/待写队列耦合**：上一帧被跳过的 PPU 写让下一帧 NMI 变长，压缩 body 预算 | 每个 L 帧前一帧的 `$1B/$1C/$7A0` 非零或增长；L 帧 NMI 内 `$1A` 跳过量 | `watch $1B $1C $7A0 $1A` + cputrace NMI 入口/出口 | **选定**：当前最能解释「输入相同、结果不同」，且 ROM 有 A 级让位条件与队列地址 |
| M2 | **跨帧累计预算**：把每帧剩余/超支按帧累加，总量跨阈值才掉 | 掉帧间隔与累计量线性；连续两帧只在 carry ≥1 帧时掉 | 由 `FrameCount` 与 L 集反推 carry | 作为 M1 的数值等价形式保留（§4 的 `phase_credit`），不单独作为机制 |
| M3 | **渲染超 VBlank 让位**（PPU 渲染拖住 CPU） | 掉帧与精灵/背景密度相关，且与 `$1A` 无关 | 改 OAM 数量/背景复杂度对照 | 暂不选：NES CPU/PPU 并行，除 DMA 外无「渲染偷 CPU」通路；需要实测否定 |
| M4 | **APU/音乐负载** | 掉帧与音乐轨/音效数相关 | 关音源对照 | 暂不选：`SoundEngine` 在 NMI 内固定调用，波形长度不随世界输入变；若 M1 标定后残差仍大再验 |

M3/M4 不删除，作为 M1 标定失败后的后备；本卡不把它们写成结论。

## 3. 模型

### 3.1 状态变量

```text
phase_used      : u32   // 本帧 VBlank 之后、主循环体开始前已消耗的 CPU 周（NMI 收尾）
phase_credit    : u32   // 跨帧累计的未付预算（只在掉帧后保留，用于解释连续掉帧）
pending_bytes   : u16   // 上一帧遗留给本帧 NMI 的待写字节（= 上一帧 body 新写 + 未清完的积压，上限 $4F）
dropped_total   : u32   // 累计掉帧数（仅统计，不参与判定）
```

初值：`phase_used = NMI_FIXED`、`phase_credit = 0`、`pending_bytes = 0`。`NMI_FIXED` 是 NMI 固定段（保存寄存器 + OAM DMA + SoundEngine + UpdateAge）的周期，由探针实测。

### 3.2 每帧决策（伪代码）

```text
FRAME_CYCLES = 29780          // 一帧 NTSC CPU 周（保持现有常量）
NMI_FIXED    = 5100           // #183 实测中位；IQR 4967–5121，p90 5180（SoundEngine 尾部）
BYTE_COST    = 19             // VRAMStructWrite 循环体，每 PPU data byte；207/207 次迭代差=19
PENDING_HEADER = 187          // 每次非空 flush 的固定头（queue33→756、queue35→795 扣循环体）

function frame_decision(body_cycles, queued_bytes):
    # 1) NMI 相位：上一帧遗留的待写队列在本帧 VBlank 内补写
    nmi_cycles = NMI_FIXED
                 + (pending_bytes > 0 ? PENDING_HEADER : 0)
                 + pending_bytes * BYTE_COST

    # 2) 本帧总占用（从本帧 VBlank 起算）
    total = phase_used + nmi_cycles + body_cycles + phase_credit

    # 3) 判定：掉帧数 = total / FRAME_CYCLES 的整数商（不额外减 1）
    if total > FRAME_CYCLES:
        k = total / FRAME_CYCLES          # 整数除
        dropped = k                        # 本帧显示冻结 k 个 VBlank（与 §4 单测一致）
        phase_credit = total % FRAME_CYCLES
        # 被跳过的 NMI 不清队列：上一帧的 pending 仍在，本帧 body 的新写也进队列；
        # 超出部分的周数按 BYTE_COST 折算成额外待写量，一并等下一次成功 NMI 补写。
        pending_bytes = min(queued_bytes + pending_bytes
                            + (total - FRAME_CYCLES) / BYTE_COST, 0x4F)
        phase_used = NMI_FIXED
        return dropped
    else:
        dropped = 0
        phase_credit = 0
        # 本帧开头的 NMI 已把上一帧 pending 写掉；本帧 body 期间新排入的写留在
        # 队列里，等下一次 NMI（下一帧开头）补写 ⇒ pending 必须是 queued_bytes。
        pending_bytes = min(queued_bytes, 0x4F)
        phase_used = NMI_FIXED
        return 0
```

关键点：

- **`body_cycles` 是一个总量**，由 `BASE_BODY + Σ world_work + (streamed ? COLUMN : 0)` 组成；`Σ world_work` 仍可用现有 `enemy_frame_cost` 等作为**初值**，但不再靠改单个 type 的权重去凑阈值。
- **`pending_bytes` 每帧末尾由本帧排入的写决定（上限 `$4F`）**：正常帧置为 `queued_bytes`，掉帧帧再叠加上一帧积压与溢出折算；下一帧开头的成功 NMI 消费上一帧的 pending 后，才按本帧新写重新置位。因此只要 body 写过队列，下一帧的 NMI 就会变长；掉帧本身不会自动延续，模型天然给出「孤立 L、不连续掉」的形态（与 #180 的 5 个孤立 L 一致）。
- **`phase_credit` 只在 total 超过一帧时保留余数**；正常帧不累计空闲时间（CPU 在 `@loop_waitNMIEnd` 自旋，空闲不存银行）。
- 禁止任何 `if frame == 1861` / `if room == 0x18` / `if enemy_type == 5` 特判。

### 3.3 与 V1 的替换关系

| V1（`frame/tick.rs:730-756`） | 本规格 |
|---|---|
| `work = 18000 + streamed*8200 + Σ enemy_frame_cost` | `body_cycles = BASE_BODY + streamed*COLUMN + Σ world_work`（BASE_BODY/COLUMN 由实测重标定，不再固定 18000/8200） |
| `if work > FRAME_CYCLES { iter_bogged(1) }` | `total = phase_used + nmi + body + phase_credit`；`dropped = total / FRAME_CYCLES` |
| 无 NMI/队列项 | `nmi = NMI_FIXED + (pending>0?PENDING_HEADER:0) + pending_bytes*BYTE_COST`；pending 由上一帧 body 新写/积压决定，下一帧开头 NMI 消费 |
| 无跨帧状态 | `phase_credit` / `pending_bytes` 两个状态，初值 0 |

替换只发生在 `account_iteration_work` 的调用点与函数体；`enemy_frame_cost` 保留为 `world_work` 的一项初值，不再作为唯一判据。

## 4. 迁移步骤（实现卡执行）

1. ~~先做 §7.1 的 NMI cycle 探针，取得 `NMI_FIXED`、`BYTE_COST`、`BASE_BODY`、`COLUMN` 四个数~~ —— #183 已完成 NMI 三项：`NMI_FIXED=5100`、`BYTE_COST=19`、`PENDING_HEADER=187`（A，见 `docs/findings/lag-nmi-probe.md`）；**`BASE_BODY`/`COLUMN` 仍未实测**，实现卡不得用本次数字冒充。
2. 在 `frame/tick.rs` 增加 `LagPhase` 状态（上面四个字段），把 `account_iteration_work` 的阈值判断替换成 §3.2 的伪代码；`iter_bogged(1)` 改为 `iter_bogged(dropped)`（现有签名支持次数）。
3. 单测：
   - total=29779 → dropped=0、pending=0；
   - total=29781 → dropped=1、pending>0；
   - total=59561 → dropped=2（不得只返回 1）；
   - 连续两帧：第一帧掉、第二帧 total<frame ⇒ pending 清零、第二帧不掉（对应 L 集孤立性）。
4. 用整片 TAS 复跑：`L` 集必须从 5 帧开始对齐；首分歧应从 f1861 后移。若第二帧仍掉，说明 `pending_bytes` 没有在成功 NMI 后清，回退。

## 5. 可证伪预测

### 5.1 f1859 / f1860 / f1861

| 帧 | 模型判定 | 依据 | 否证 |
|---|---|---|---|
| f1859 | dropped=0 | `phase_used+NMI_FIXED+pending_bytes*BYTE_COST+body ≤ 29780`（pending 不足以推过线） | 若 f1859 出现世界页全等 + 引擎前进，即假 |
| f1860 | **M1 原预测失败（队列解释已否证）** | 实测 f1859/f1860 queue=0、`$1B=$1C=0`，f1860 NMI=5098 未变长；`$1A` 在 f1860 末=1 | 原「上一帧队列非零」为假（A）；替代=body overrun（B），`total` 必须靠 `BASE_BODY` 或 M3/M4 越过阈值 |
| f1861 | 恢复 dropped=0 | 成功 NMI 消费上一帧 `pending_bytes`，本帧新写重新置位；`phase_credit` 余数 <29780 | 若 f1862/f1863 继续 L，即假 |

### 5.2 L 集逐帧

> 【2026-11-29 #183 更正】下面这组预测是 M1+队列积压版的原文，保留作历史；#183 已否证 f1860 的队列前提，因此「f1861=1」不再是该模型的可证伪预测，而是仍需 `BASE_BODY`/M3 解释的观测。

模型对 `f675 / f1575 / f1861 / f2167 / f2349` 的预测：**每帧恰好 dropped=1，前后帧 dropped=0**。

否证判据（任一成立即模型假）：

1. 五个 L 帧中任一帧模型给出 dropped=0；
2. 任一段出现连续两帧 L（除非实测 `total ≥ 59560`）；
3. f1859 或 f1860 被模型判掉；
4. 只改敌人类型（数量不变）会让 L 集变化——本模型 `world_work` 允许 type 项，但初值标定后不应由单 type 主导；若必须靠单 type 才能对齐，说明 M1 不是主因。

## 6. 已知风险与后备

- **风险 R1（已实测成立，A/B）**：#183 测得 `NMI_FIXED=5100`、`PENDING_HEADER=187`、`BYTE_COST=19`；pending 满 79 字节时相位项约 6.8k，仍远小于 29780。M1 单独不足以把 `total` 推过线，必须依赖可信的 `BASE_BODY`（仍未实测）或 M3/M4。
- **风险 R2（B）**：`VRAMStructBuffer` 上限 `$4F=79` 字节，单次补写成本有上限；连续多帧被跳时才可能积到 79 字节，需用 `$7A0` watch 验证是否真的到上限。
- **后备**：若 R1 成立，按 M3（渲染让位）重测 OAM/背景密度对照；仍不成立则回到 #179 的「补 NMI 级每帧周期测量」，不要回到 per-type 权重。

## 7. 取证与标定命令

### 7.1 NMI cycle 探针（升 A 的唯一路径）

```text
# DSL 草案：watch NMI 入口/出口与队列
frames 1900
inputlog movies/lordtom-metroid-100p.inputlog
watch $1A $1B $1C $07A0 $2D $1D $1E $29
cputrace C0D9 C103 C0BC C0C5
ctwindow 1850 1870
capture 1858 1859 1860 1861 1862
```

判读：

- NMI 入口 `07:C0D9` 到退出（恢复寄存器后的 `rti`）之间的周数 = `NMI_FIXED + (pending>0?PENDING_HEADER:0) + pending_bytes*BYTE_COST`；#183 实测：clean 中位 5100、queue33 flush 756、queue35 flush 795；
- `$07A0` 在 L 前一帧是否非零、L 帧是否被清零，是 M1 的直接判据；
- f1858–f1862 的 `$1A` 在 body 期间是否为 1，决定 NMI 是否整段跳过。

### 7.2 复算 L 集

```bash
python3 - <<'EOF'
import json
rows=[json.loads(l) for l in open('analysis/traces/case-lag-parity.frames.jsonl')]
prev=None; hits=[]
for r in rows:
    w=r['w']; f=r['f']
    if prev is not None and w['ens']==prev['ens'] and w.get('MainRoutine')==3:
        # §1.1 的 L 判据：世界页全等 + MainRoutine==3 + (Timer1 或 MainRoutine 或 GameMode 前进)
        if (w.get('Timer1')!=prev.get('Timer1')
            or w.get('MainRoutine')!=prev.get('MainRoutine')
            or w.get('GameMode')!=prev.get('GameMode')):
            hits.append(f)
    prev=w
print('all', len(hits), hits)
print('win', [x for x in hits if 500<=x<=900 or 1500<=x<=1900 or 2150<=x<=2550])
EOF
# 实跑输出（2026-11-29）：
# all 14 [466, 484, 675, 921, 922, 1138, 1575, 1861, 1929, 1986, 1987, 2139, 2167, 2349]
# win [675, 1575, 1861, 2167, 2349]
```

说明：全片（f1–2600）共 14 个 L 形态；#180 的五个是**三段窗口内**的子集。`f1572` 不在 L 集：它的世界页虽与前帧相同，但 `MainRoutine` 已离开 3/引擎条件不成立，属载房窗边缘（§1.4 口径），脚本按 §1.1 的判据自然排除。

## 8. 边界

- `NMI_FIXED=5100`、`BYTE_COST=19`、`PENDING_HEADER=187` 已由 #183 实测回填（A；`docs/findings/lag-nmi-probe.md`）。`BASE_BODY`/`COLUMN` 仍未实测，实现卡不得填近似值。
- f1860 的「队列积压」解释已被 #183 否证（queue=0、NMI 未变长）；`$1A` 在 f1860 末=1 支持 body overrun（B）。因此本规格的 §5.1 不能作为实现卡的验收判据，需先补 `BASE_BODY` 体部探针或 M3/M4 证据。
- M1 的 ROM 证据（让位条件、队列地址）是 A；「f1861 由队列积压触发」是 B，直到 §7.1 的探针给出 `$07A0` 前后对比。
- 本卡不验证 M3/M4，不写它们的结论；也不改 `oracle/` 采样或 `FRAME_CYCLES`。
