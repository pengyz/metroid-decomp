# M1 族（`$0401` 18/20/21/22）定界与修复规格

状态：规格（crates 零改动）。数据源：`/tmp/r199full`（#209/#257 的 M1 四签名口径）与
`/tmp/r257s`（#257 正式更新轴实跑）。日期：2026-12-01。

## 0. 结论（TL;DR）

1. **四个签名不是四个根因**。`$0401` 18/20/21/22 是同一段连续差异里的四个“签名桶起点”
   （f2142/f2148/f2150/f2170），字节数变化来自同屏槽的可见性/相位变化，不是四条独立写路径。
2. 共同根因是 **Rust 从 f1860 起 `FrameCount` 比 emu 恒多 1**（#261 已把支点钉到 f1860 的
   迭代尾：`inc FrameCount` 被 NMI 切断，Rust 把“体+尾”绑成一拍）。注意症状**不是**
   “每个移动事件都早一拍”：Crawler 门是 6/8 帧量化，FC+1 只在门跨拍时让 Rust 先走一步，
   随后 emu 在下一门拍追上；采样落在两步之间时看到 `$0401` 1px 差，表现为**周期性多走一步**。
3. `$0401` 本身没有缺失写点：ROM 每帧移动写回 `07:FA49 LoadEnemyPositionFromTemp`
   （`prg7_engine.asm:12063-12064`，经 `@applySpeed 07:FA41`），Rust 对应
   `crates/legacy-core/src/enemy/motion.rs:676 enemy_move_one_pixel_right` 等；值差 1 是相位，
   不是 `$0401` 的算法错。
4. **最小变更不在 `enemy/`**：实现 #261 的 `main_loop_body`/`main_loop_tail` 拆分与
   `IterPhase::TailPending`，让“体已提交、尾被 NMI 切断”的拍只跑尾；不要给 `$0401` 加补丁、
   不要按帧号特判、不要改 Crawler 门。
5. 判据：修后四个签名点的 `$0401` 应与 emu 相等；若仍有差异，先用“逐字节 `emu[f]` vs
   `rust[f-1]`”判是否仍是相位，再判内容；f2044 的 12B 是独立内容差候选。

## 1. 数据与口径

- 页面：`$0400-$04FF`（16 槽 ×16B，敌对象池）。emu 取 `w.ens` 512 hex；Rust 取
  `w.iram[0x300:0x500]`。
- 四签名口径（#209/#257）：episode 首帧的首差地址 + 差异字节数。M1 四族为 `$0401` 18/20/21/22，
  视频起点 f2142/f2148/f2150/f2170；更新轴上只有 `$0401` 21 的首个可比差异更新在 f2150，
  其余因无输入变化被跳过。
- 两套产物在这四帧的字节数不同：`/tmp/r199full` 为 18/20/21/22（M1 口径），`/tmp/r257s`
  为 17/21/20/24。原因：r257s 是 #261 前后多次修正后的构建，部分槽的相位/可见性已变；
  **本卡的根因判定用页面相位与 X 事件序，不依赖某一个字节数**。
- 交叉相位：若 `emu[f] == rust[f-1]`（整 256B），则该帧的差是“Rust 领先一帧”的采样相位；
  只有同帧与跨帧都不等，才计内容差。

## 2. 四签名逐一定界（`/tmp/r199full`）

| 帧 | 差异字节数 | emu 页 sha256 前16 | `$0401` emu/rust | 主要差异槽 |
|---|---:|---|---|---|
| 2142 | 18 | 89a0560638cc6f2e | 0x3c/0x3d | 槽0 X/data05、槽1 X/data05、槽2 Y/data05、槽4/5 data05 |
| 2148 | 20 | c35e89db4a4b680b | 0x3c/0x3d | 同上 + 槽4 data0A/45x、槽5 45x |
| 2150 | 21 | 0a5ffbaf726dae57 | 0x3c/0x3d | 同上 + 槽4/5 X |
| 2170 | 22 | d84484f246bc6c02 | 0x3c/0x3d | 槽2/4/5 的 X/data05 + 槽12 hi |

逐帧字节表（f2142）：
`$0401 3C/3D`、`$0411 CB/CD`、`$0415 1F/5E`、`$0420 D8/D9`、`$0421 A7/A8`、`$0425 5D/1D`、
`$042A 00/03`、`$0431 59/5A`、`$0435 58/18`、`$0440 30/28`、`$0441 94/9C`、`$0445 5B/13`、
`$0448 07/00`、`$0449 04/01`、`$044B 01/02`、`$044C 02/00`、`$044F 0A/00`、`$0455 17/53`。

要点：同一帧里**所有七个 `$040x` bit6 与 `$0401` X 一起偏移**；四个签名只差“这一个槽/那一个槽
当时可见、data05 是否参与”，不是四条互不相干的 bug。

## 3. ROM 侧语义与写点（A）

- `$0401` = `Ens.0.x`（`refs/m1disasm/SRC/constants_ram.asm:86-87`，Y/X 相邻）。
- 每帧移动写回：`07:FA49 LoadEnemyPositionFromTemp`；调用链
  `UpdateEnemy 07:F351 → JumpEngine 表 → CrawlerAIRoutine → EnemyGetDeltaX/Y → @applySpeed 07:FA41`。
- `data05` bit6：`UpdateEnemy_UpdateEnData05Bit6 07:F3AA`（`prg7_engine.asm:10728-10744`），
  用 `eor FrameCount`；Crawler 是否移动：`ShouldCrawlerMove 07:F852`（`:11689-11701`），
  也用 `FrameCount`。
- `FrameCount` 的增量：`prg7_engine.asm:207`（主循环 `jsr GoMainRoutine` 之后），
  即“这一帧的世界更新读的是上一拍末尾的 FC”。ROM 在 f1864 看到的是 f1863 页，正是因为
  f1863 的 `inc FC` 已提交、f1864 尚未执行世界更新。

## 4. Rust 侧对照（A 事实 / B 归因）

- 同语义写点：`crates/legacy-core/src/enemy/motion.rs:676 enemy_move_one_pixel_right`（及 left/up/down）
  最终 `set_x`；`crates/legacy-core/src/enemy/crawler.rs:29 crawler_move_gate` 用 FC；
  `crates/legacy-core/src/world/room_draw.rs` 的 `update_world` 每迭代一次。
- 差异不是写函数缺失。用 `/tmp/r199full` 直读 `$0401`（`w.ens[1]` 与 `iram[0x301]`）：

| 帧 | emu X | rust X | 备注 |
|---:|---:|---:|---|
| 1858 | 112 | 112 | 同步 |
| 1859 | 111 | 111 | 同步 |
| 1860 | 110 | 110 | 双方本帧各走一步 |
| 1861 | 110 | 109 | **仅 Rust 走** |
| 1862 | 109 | 109 | emu 追上 |
| 1864 | 109 | 108 | 仅 Rust 走 |
| 1865 | 108 | 107 | 双方本帧各走一步 |
| 1870 | 103 | 103 | emu 追上 |
| 1872 | 103 | 102 | 仅 Rust 走 |
| 1873 | 102 | 101 | 双方本帧各走一步 |

  ⇒ **不是“每个事件早一拍”**。Rust 在 1861/1864/1872/1880/1888/1896 等门拍先走一步，
  emu 在随后的门拍（1862/1865/1870/1878/1886/1894）追上；大部分帧两侧同步。采样落在
  “Rust 已走、emu 未走”的窗口内时看到 1px 差（f2142 的 3C/3D 就是这种窗口）。
- 这把症状从“固定一拍领先”改为**周期性多一步**（B 级描述），但根因仍是同一个
  `FrameCount+1`：Crawler 门 `((X>>3)+bit2(X)+FC)>>1&3` 是 6/8 帧量化，FC 奇偶决定门拍；
  FC+1 使 Rust 的门拍系统性提前一次，emu 在下一门拍回到同步。四签名是同一 FC+1 在不同
  槽/不同门拍窗口的截面，不是四条独立原因。
- 根因落点：`crates/legacy-core/src/frame/engine.rs:232-247` 的 span 分支只减计数、整迭代
  仍由 `main_loop_iter` 完成；`crates/legacy-core/src/frame/tick.rs:297 main_loop_iter`
  把 `world_update` 与 `inc FrameCount` 尾绑在同一函数。f1860 的实测是：hf1859 有
  `C0BC/CB29/F345×6`，hf1860 只有 `C113→C0C5`（`case-f1864pc2.cputrace.log`），
  Rust 却在 f1860 同时更新世界并加 FC ⇒ 领先一拍。
- 与 #177 的关系：#177 的“f1861 `$0401` 1px 级联”是这里的**同一相位在早期可见点**；
  #259/#261 已把它升级为“整页领先一拍”，M1 只是该相位在 2142+ 的持续表现。
- 与 #186/#261 的关系：#186 证 f1860 没有第二次世界更新；#261 给最小修法（体/尾拆分）。
  本卡不重复那两张的根因，只把 M1 四签名归到同一相位。

## 5. 最小变更规格（伪代码级；实现另卡）

不写在 `enemy/`；在帧循环拆迭代：

```text
enum IterPhase { Body, TailPending { pre_fc: u8, pre_nmi: u8 } }
tick():
  if phase==TailPending:
     main_loop_tail()          // GoMainRoutine 后的 inc FC / NMIStatus 收尾
     phase=Body
     return
  ... NMI ...
  if in_span:
     iter_span_left -= 1
     return
  main_loop_body()             // 世界更新、无 inc FC
  if nmi_status != 0:          // 体已被 NMI 切断
     phase=TailPending{pre_fc, pre_nmi}
     return
  main_loop_tail()
```

禁止：改 `LOAD_BASE_CYCLES/FRAME_CYCLES`；给 `$0401` 写路径加补丁；按帧号/房号/槽号特判；
改 `crawler_move_gate`（落地卡只做拆分）。f1860 的尾挂起拍必须用**体提交前**的 FC/NMIStatus
导出，不能在尾里重新读新值。

## 6. 可证伪判据

- P1：修后 f2142 的 `$0401` emu/rust 相等（不再 3C/3D）；四个签名的 `$0401` 差异全部消失。
  注意：因症状是周期性的，不要求“所有中间帧都相等”，只看门拍窗口与四个签名点。
- P2：若 M1 仍在，对每个差异字节先检 `emu[f] == rust[f-1]`（整页）。若整页相等 ⇒ 仍是相位，
  修法没落到“尾挂起拍”；若整页不等 ⇒ 已进入内容差，按槽定位，不再归 M1。
- P3：f2044 的 12B（`$0401 60/61`、`$0405 24/88` 等）不随相位修消失 ⇒ 独立内容差，另开卡；
  若也消失 ⇒ 先前只是同一漂移的延续。
- 失败形态：修后 f2142 的 `$0401` 变成 3C/3C 但 data05 bit6 仍反相 ⇒ FC 读取位置仍错（尾里
  重新读新 FC，而非导出 pre_fc）；修后 f2143 起又差 ⇒ 尾挂起拍多/少跑一次世界更新。

## 7. 边界与分级

- A：四签名页面值、f2142/2148/2150/2170 差异表、`$0401`/bit6 写点、X 事件序、f1860 的
  cputrace 支点（hf1859 有体、hf1860 仅尾）。
- B：四签名“同一根因”的归并；FC+1 是 M1 的唯一初始原因（M1 后段是否有独立内容差未逐槽打点）。
  “周期性多一步”是症状描述（B），不是“固定一拍领先”；门拍量化链已由 FC 与公式解释。
- C：r199full 与 r257s 的字节数差异是否全部由 #261 前后构建变化解释；未做同构建逐帧对照。
- 不在本卡范围：`$0401` 写路径的像素级时序（需移动门 ctwrite）、M1 后段 4 万更新的逐族复查。

## 8. 证据与复跑

- 四签名：`python3 -` 脚本读 `/tmp/r199full/emu-traces/*.jsonl` 与
  `/tmp/r199full/rust.state.jsonl`，`Rust iram[0x300:0x500]`，输出见 §2。
- X 事件序：同脚本按 `f` 排序列 `X=E[f][1]` 变化；输出见 §4。
- 支点：`analysis/traces/case-f1864pc2.cputrace.log`（hf1859 C0BC/CB29/F345×6；hf1860 仅
  C113→C0C5）；#261 的三帧直采 `analysis/traces/case-f1864cap_f018{59,60,61}_*.ram.hex`。
- 门禁：`python3 gates/cli.py check`（本卡只新增本 md；crates 零改动）。门禁若被他卡压红，
  在本文件末尾注明归属，不改门禁。
