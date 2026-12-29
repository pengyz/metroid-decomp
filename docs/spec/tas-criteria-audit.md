# TAS 判据面审计：哪些量该进判等、哪些只是相位

日期：2026-12-07　HEAD：`24f5d68f`　写面：本文件　`crates/` 零改动

> 背景：#433/#431 证明「帧数/迭代数」本身可能带相位差。本卡只审判据层：
> 哪些量应进逻辑判等，哪些只能做相位/索引元数据；不改实现、不调阈值。
> 当前工具：`tools/tas_replay_diff.py`（帧轴/更新过滤轴）、`tools/fceux_compare.py`（raw/anchor/anchor_phase/anchor_phase_lag）、`tools/l4_diff_run.py`（像素）。

## §0 结论

1. **`FrameCount $2D` 不进逻辑判等**。它是迭代序号/相位元数据：boot 段 FCEUX `$2D=FF` 不可读，首 GE Rust 读195/FCEUX读184；同帧比必然产生「帧数差」。它应在**更新轴**当索引，只据此对齐，不参与 `equal`。
2. **`data05.bit6` 不进逻辑判等（但必须单独报）**。它按 ROM `F3AA` 的 `((x>>4)^FrameCount)&1` 生成，是槽号与 FC 的奇偶，不是游戏状态。f467 的 `$0405/$0425/$0445/$0455` 5B 正是它；f468 的 8B 里也有4B。
3. **输入 `$14/Joy1Status` 只在更新轴比**。当前 `tas_replay_diff.compare()` 的 `joy_equal` 是 `emu[f]==rust[f-1]`（Mesen 采样口径），FCEUX 腿是 `emu[f]==rust[f]`；同一影片在 boot/载房拍会出现「输入差一帧」，不是逻辑差。输入应绑定到「该输入驱动的那次更新」，不是帧号。
4. **`$1E/$1F` 等主状态只在事件锚点判等**（SamusInit/首 GameEngine/换房），不能逐帧同号比；`$2D/$1E` 的 boot 相位差会把它们变成假分歧。
5. **判等轴建议**：逻辑面（ens 页、输入效果、房状态）用**更新轴**；帧时间面（NMI、lag、渲染、Timer）用**帧轴**；画面用 L4 像素。两轴不能混在一个 `first_divergence` 里。
6. **像素/OAM/声音不进 TAS RAM 判等**：OAM 是渲染输出（L4），声音 `$0600` 是请求/消费事件（事件锚），栈/临时页是执行噪声。

## §1 量清单（应进 / 不进）

### 1.1 `$0400-$04FF` ens 页（6 槽 ×16B）

字段名按 `crates/legacy-core/src/memmap/object_slot_face.rs:90-110`（`ens`）。

| 偏移 | 字段 | 进逻辑判等？ | 理由 / 轴 |
|---|---|---|---|
| +0 | Y | 是（更新轴） | Samus/敌人/弹位置；帧轴会因一帧滞后假差 |
| +1 | X | 是（更新轴） | 同上 |
| +2 | speedY | 是（更新轴） | 物理状态；同一更新内应等 |
| +3 | speedX | 是（更新轴） | 同上 |
| +4 | isHit | 是 | 受击/控制位；ROM `F351` 可见性门读它 |
| +5 | data05 | **位6 不进**；bit0-5 进 | bit6=槽/FC 奇偶（`07:F3AA`），bit5=可见旗等是逻辑；必须分开报 |
| +6 | data06 | 是（更新轴，整字节） | **无 F3AA 相位**：三位一名（chunkyExplosionTimer/movementInstrIndex/speedSubPixelY），bit6 是计数值；整字节进逻辑判等 |
| +7 | speedSubpixelX | 是（更新轴） | 亚像素累计；同一更新内等 |
| +8 | movementIndex | 是 | 行为索引 |
| +9 | delay | 是（更新轴），帧轴只做趋势 | 逐更新倒计时；同更新数应等，帧轴会整体平移 |
| +A | data0A | 是 | 敌人/物品状态字段 |
| +B | health | 是 | 生命 |
| +C | prevStatus | 是 | 状态迁移依据 |
| +D | data0D | 是 | 掉落/类型等 |
| +E | weaponAction | 是 | 武器/命中控制 |
| +F | specialAttribs | 是 | 特殊属性；ROM 读点多 |

### 1.2 页外量

| 量 | 进逻辑判等？ | 理由 / 轴 |
|---|---|---|
| `$2D FrameCount` | **否** | 迭代/相位元数据；唯一作用是更新索引与 boot/首GE对齐 |
| `$1E MainRoutine` | 只在事件锚点 | 状态机阶段；boot 差一帧会把8/3互换 |
| `$74 InArea` | 只在事件锚点 | 换区/密码后状态；逐帧同号会受 boot/换区相位影响 |
| `$1A NMIStatus` | 否 | NMI 握手位，帧内瞬态；只在等待断言用 |
| `$2C Timer3` | 帧轴/事件锚点，不进逻辑 | 计时器；boot 相位差是其一 |
| `$14 Joy1Status` | 更新轴 | 输入属于更新，不属于帧；FCEUX/Rust 采样点不同 |
| `$030D Samus Y` | 是（更新轴） | 物理位置；帧轴一帧滞后会假差3px |
| `$0320 cursor` | 是（更新轴） | 密码光标位置；渲染闪烁另算 |
| `$0200-$02FF OAM` | 否（L4） | 渲染输出；帧内写序与 DMA 都影响，RAM 比较无意义 |
| `$0600-$06FF sound` | 否（事件锚） | 请求位/消费定时器；不能按帧字节判等 |
| `$0100-$01FF stack` | 否 | 执行临时；栈深只做上界观测 |
| `$0000-$00FF zp` 中 scratch | 否 | `$00-$0F` 临时量（#419）每调用点复用 |
| $2000/$2001/$2005/$2006/$2007 PPU | 否（L4/寄存器事件） | 渲染面按像素；PPU 寄存器按事件锚 |

## §2 判等轴：当前口径 vs 建议口径

| 轴 | 当前 | 建议 | 适用量 | 不适用 |
|---|---|---|---|---|
| 帧轴 `axis=frames` | `emu[f]` vs `rust[f]`（`tas_replay_diff.py:274-350`） | 保留，但只判 NMI/lag/帧时间/画面 | OAM 写次数、NMI/lag、Timer、输入采样点 | ens 逻辑（会差一帧）、boot（FC FF）、声音 |
| 更新过滤轴 `axis=updates` | 只保留 `inputlog` 输入字变化帧，仍同号比（`:287-300`） | 升级为**更新索引**：按 `$2D`/C0BC 更新号配对，不按帧号 | ens 逻辑、输入效果、敌人 AI | 需要帧内相位（渲染/NMI）的量 |
| 事件锚轴（新） | `fceux_compare.py` 的 anchor（首 F345/SamusInit） | 作为更新轴入口对齐，不单独当判等 | boot/换区、主状态 `$1E/$1F` | 连续 gameplay 的逐更新逻辑 |
| L4 像素 | `l4_diff_run.py` 逐格像素 | 保留；不与 RAM 判等混算 | 渲染/调色板/滚动 | 逻辑字段 |

**建议的判等层次**：
- L0 输入：更新轴，输入值绑定 update（不是 frame）；
- L1 逻辑：ens 页排除 `data05` bit6 后按更新号逐字节；`data06` 整字节参与；
- L2 主状态：只在事件锚点比 `$1E/$1F/$5A` 等；
- L3 帧时间：帧轴比 NMI/lag/Timer；
- L4 画面：像素。

## §3 最可能把相位差误判为逻辑差的三个量

### 3.1 `data05 bit6`（ens 页；data06 不在此列）

- 来源：ROM `07:F3AA` `LDA $405,X/ASL/ROL/.../EOR $2D/.../STA $405,X`（`prg7_engine.asm:10729-10744`）；FC 奇偶决定翻转。
- 现象：f467 5B（`$0405/$0425/$0445/$0455`）和 f468 8B 的4B都是它；`bit5=可见` 与 `bit6=奇偶` 在同一字节。
- 最小判据改法：比较前只对 `ens+5`（data05）做 `& 0xBF`（清 bit6），**另开一列** `phase_bit6_diff` 记录被清的量；`ens+6`（data06）**不动**，整字节比较。不修改实现、不放宽整体阈值。
- 风险：bit6 也参与 `F3BE` 的 resting/active 分支；清 bit6 后若行为分叉，会在后续字节/后续 update 出现，不会被永久隐藏。

### 3.2 `FrameCount $2D`

- 现象：boot f1–f16 FCEUX `$2D=FF`、Rust 0..9；首 GE FCEUX184/Rust195；同帧比会把整个开局算成逻辑差。
- 最小改法：从 `equal` 移除 `$2D`，只把它当**更新索引**；报告同时给 `fc_emu/fc_rust/update_index` 三列。
- 禁止：为对齐而全局 `set_frame_count(fc-1)`；#337 已证这会打穿 L4 121格。

### 3.3 输入 `$14` / Joy1Status

- 现象：`tas_replay_diff.compare()` 的 `joy_equal` 为 `emu[f]==rust[f-1]`（Mesen 预采样）；FCEUX 腿是 `emu[f]==rust[f]`。boot/载房拍上一帧输入被保持或覆盖，会出现假差。
- 最小改法：输入判等移到更新轴：对每个 update 取「该 update 开始前最后一次写 `$14`」的两侧值；帧轴的 `joy_raw_equal` 只作溯源。
- 禁止：用输入相位差解释 ens 逻辑差（#425 已证 f467 5B 在输入两边同为 `$14=02` 时仍存在）。

## §4 可证伪预测（4000 帧）

当前基线（#431/#366，HEAD 24f5d68f）：

- 帧轴，ens 全页：首分歧 `f467 $0405` 5B；
- 更新轴，仅换同号：首分歧 `f468` 8B（#366 update442）；
- 若只对齐 FC 相位：f467 5B 会变成 f468 8B（#329/#330 已实测，非判据解）。

按本审计建议（更新轴 + 只清 data05 bit6 + 输入绑定 update）重判 4000 帧，可证伪预测：

1. `first_divergence` 不得再落在 f467 的5B；若仍报 f467 5B，说明实现仍在帧轴或没清 bit6。
2. 首分歧应 ≥ f468。f468 的 8B 里 `$0405/$0415/$0425/$0435` 4B 是纯 bit6；清 bit6 后仍剩 `$0445/$0455` 的低位差（1A↔02、02↔1A）+ `$0449/$0459` delay 差，所以 f468 预计仍会报（约6B），只是不再含那4B纯奇偶；若首分歧直接变 None，说明前4000帧只有相位差，需要复核是否 mask 过头。
3. 若清 bit6 后首分歧仍在同一 update 的 **非 bit6 字段**（Y/X/isHit/delay），这是真逻辑差候选，必须保留；不能为了变绿扩大 mask。
4. L4 171/172 不变；任何“判据改绿但 L4 掉格”都判否证。

## §5 最小改法（只判据层，不动实现）

1. `tools/tas_replay_diff.py` 增加 `--criteria tas-criteria.json`：
   - `axis=updates_index`：**以 `07:C0BC` 进入次数为主键**（每进一次 = 一个更新），`$2D` 仅作交叉校验；boot `$2D=FF` 段不能用增量当主键；
   - `phase_mask`：仅 `ens+5 bit6`；`ens+6`（data06）整字节比较，不清任何位；
   - `fc_meta`：`$2D` 只输出不比较；
   - `input_by_update`：输入绑定 update，不绑 frame。
2. `tools/fceux_compare.py` 保留现有四组读数，新增 `criteria` 一组（只用于诊断，不改 raw/anchor 结果）。
3. 报告字段：`update_index / emu_frame / rust_frame / compared_mask / phase_bits_masked / first_divergence`；mask 量单独计数。
4. 不改阈值、不删帧、不把缺帧当相等；空跑仍 fail-loud。

## §6 边界

- 本卡只写本文件；`crates/` 零改动；不改 `tools/` 实现。
- `$0400-$04FF` 字段名按 `object_slot_face.rs` 当前 HEAD；`data06` 是三位一名，整字节进逻辑判等，**不存在 F3AA 相位位**。
- “更新轴”的正式定义需 #366 的 update ledger（`07:C0C5` + 未消费 C0BC）；本卡只给判据建议。

## §7 复跑

```bash
python3 gates/cli.py check     # PASS=25/FAIL=0/SKIP=3/TOLERATED=1
python3 tools/tas_replay_diff.py replay --inputlog movies/lordtom-metroid-100p.inputlog \
  --frames 4000 --emu fceux --allow-rust-missing --out /tmp/criteria4000
python3 tools/fceux_compare.py \
  --emu-frames /tmp/criteria4000/emu-traces/frames.jsonl \
  --rust-states /tmp/criteria4000/rust.state.jsonl --start 28 --end 4000
python3 tools/l4_diff_run.py run-all --allow-dirty
```
