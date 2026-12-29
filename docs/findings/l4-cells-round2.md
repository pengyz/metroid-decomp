# L4 真逻辑第一批（#405）：G2 为参考相位、G1 为真实提前换区

日期：2026-12-05　树：master　结论级别：A（逐帧状态/截图/asm 对照）

## 0. 结论

- **G2（`case-password-justin` f1430/f2390，114/248px）不是出生链逻辑缺陷**：Rust 与 FCEUX 同帧状态一致，差异来自 **FCEUX 截图落后 1 帧**；Rust 的 `f-1` 截图对参考 `f` 截图 **0px**。
- **G1（`case-elev-norf-room-load`/`case-elev-norfair-transition` f1300，各 14062px）是真实差异**：Rust 在 `f1209` 已把 `InArea` 切到 `$11`（Norfair），FCEUX 到 `f1800` 仍是 `$00`（Brinstar）并进入死亡链（`f1759` mr=9 WaitTimer、`f1791` mr=4 PrepareGameOver）；即 **Rust 提前触发电梯换区**。
- 两格均无法在 #405 写面（`title/`+`world/`）做「安全且可自证」的修复：G2 在参考采集侧（`tools/`+`shots_fceux/`），G1 需要先补齐电梯游标/死亡窗的规格（另卡）。

## 1. G2：参考晚 1 帧（A 级）

- asm：`SamusIntro ; 07:C9D7` 闪现条件 `lda FrameCount / lsr / bcc RTS` ⇒ 仅 `FC bit0=1` 画 Samus（`refs/m1disasm/SRC/prg7_engine.asm:2225-2231`）。
- 逐帧状态（`/tmp/pj.csv` IRAM 口径 `(addr-0x100)*2` 与 FCEUX `/tmp/emud1430.ram.txt`）：
  | frame | emu st/on/FC | rust st/on/FC |
  |---|---|---|
  | 1429 | 0x15 / 1 / 107 | 0x15 / 1 / 129 |
  | 1430 | 0x15 / 1 / 108 | 0x15 / 1 / 130 |
- FCEUX 自录 OAM（`$0200-$020F`）：偶数帧 `y=0x5D`（可见）、奇数帧 `y=0xF0`（隐藏）——与 asm「奇数帧才画」相反 ⇒ 截图存的是**上一帧缓冲**。
- 对齐验证（`tools/l4_fceux_judge.py::judge`，visible-224+palette-remap）：
  | Rust 帧 | 参考 f1430 | 差异 |
  |---|---|---|
  | f1428 | f1430 | 114 px |
  | **f1429** | f1430 | **0 px** |
  | f1430 | f1430 | 114 px |
  | **f1431** | f1430 | **0 px** |
  ⇒ G2 两格应判为「参考采集相位」而非逻辑格；修法在参考采集（shift+1）或判据按 `f-1` 对齐，均不在 #405 写面。

## 2. G1：Rust 提前换区（A 级读数，根因待规格）

- 复现：`rust_screenshot --schedule shots_rust/case-elev-norf-room-load.sched --out /tmp/elr --state-out /tmp/el.csv`；FCEUX 自录 `/tmp/emuel.ram.txt`（watch `$0074/$0748/$001E/$0300`）。
- 时间线：
  - Rust：`f1209 area=0x11`（此后保持）。
  - FCEUX：`f1101..f1800 area=0x00`；`f1671 st=0x07`、`f1759 mr=9`、`f1791 mr=4` ⇒ 在参考输入下电梯没有完成换区，随后进入死亡/等待链。
- 逐帧像素（visible-224 判据）：`f1207` 两端 **0px**；`f1300/f1420` 均 14062px；`f1560..1700` 14k px ⇒ 分歧起于 1207–1300 之间，与状态时间线一致。
- 代码定位（方向，未改）：`crates/legacy-core/src/world/elevator.rs::elev_transition`（f1209 进入的换区体：`is_engine_running(dest|0x10)`→`copy_area_pointers`→…）；`elev_stop/elev_scroll_room` 的游标与 `ELEVATOR+F_STATUS` 相位需按 ROM `07:D8BF/D94E` 重核。未在写面内找到可自证的一行改动，故不在本卡盲改。

## 3. 对卡面的请求

1. G2 两格改判「参考采集相位」，转 `tools/`+`shots_fceux/` 采集卡（shift+1）或改判据按 `f-1`；本卡不再要求 title/bridge 改动。
2. G1 两格单开「电梯换区游标/死亡窗规格」卡：先补 ROM 07:D8BF/D94E 与 `$0320/$032F/$0074` 全字段逐帧表，再定修点；本卡按「真实差异已定界、修复待规格」收。

## 4. 复现命令

```bash
cargo run -q -p game-oracle --bin rust_screenshot -- --schedule shots_rust/case-elev-norf-room-load.sched --out /tmp/elr --state-out /tmp/el.csv
# FCEUX 自录（lua 见 /tmp/el.lua，watch $0074/$0748/$001E/$0300）
xvfb-run -a wine analysis/traces/fceux-poc/fceux223.exe -nothrottle -pause 0 -readonly 1 -lua 'Z:\tmp\el.lua' 'Z:\home\peng\workspace\metroid-decomp\rom\Metroid (USA).nes'
```
