# f22895 `$0441` 定界：C1 是一次整页敌人更新停拍，不是 Crawler 运动相位缺陷

- 任务：#175（tsk_01M8F9KAD23VC670THRA2J）
- 输入：#169 的整片 trace（不重跑），加两份针对性探针
- 结论日期：2026-11-28
- 证据级别：报文、写点、X 暂态 A；「停拍在当前探针是否复现」B（不可判定，见 §4）；「不是 Crawler 门」A

## 0. 结论

1. `$0441` 不是 Crawler 的独立运动 bug。f22895 的 8 B 差里，6 B 是**槽 0–5 的 `data05` 同时没有翻转**，另外 2 B 是槽 4 的 `delay/data0A`；槽 4 的 `X` 在整个窗口内两侧前 5 帧相同。这说明差的是**这一帧敌人 AI 有没有跑**，不是 30 FPS 门或移动步长。
2. 旧 trace 的 f22895 是一次**整页敌人更新停拍**：emu 侧 6 个槽的 `data05` bit6 全部停翻，Rust 侧照常翻转。停拍之后，f22896–f22897 两侧 `data05` 逐帧一致；槽 4 的 `X` 最大落后 2 像素，f22915 归零并保持到 f24000（20 帧暂态）——一次漏更新的级联，不是永久位移。
3. 该停拍**在当前探针上既不能证实也不能证伪（B）**：同一 run 内 emu 在 f22894 已是 Main3/Timer3=0，Rust 在 f22895 才 3/0（方向与旧 trace 相反），且 f22895 两侧 `$0445` 同为 `56`、f22896 同为 `1A`——本探针内没有旧 trace 的停拍形状。但旧 trace 产自 HEAD `847fac49`，与当前探针 `FrameCount` 差 27、`$0445` 低半字节不同、Main3 相位相反，**两者不可互比**；因此只能判「无法判定是否复现」，同相位重采是唯一判据（§5.2）。
4. 因此本卡**不建议改 Crawler 代码，也不建议按「Rust 早一帧」加 tick 补丁**。正确的下一步是用与 Rust 同采样点的新整片 trace 复核；若复核仍出现停拍，则按 §5.3 另开卡定位；本卡不写补丁。

## 1. 复现（不重跑整片）

数据源（#169 冻结产物）：

```bash
sha256sum analysis/tas-100/rust/full.state.jsonl
# da643def060a2892c22a9f6fd598cc04e12e445270af43414ea2992fc3dc1e32
cat analysis/tas-100/emu/seg-*.jsonl | sha256sum
# 0e9f11aa19eaff6e097d20dbb2849763d3e10e3148c6dbc473c07a0766e16494
```

取数脚本（同 #169 §7）：

```bash
python3 - <<'PY'
import json
E={}; R={}
for line in open('analysis/tas-100/emu/seg-020000-030000.jsonl'):
    r=json.loads(line); E[r['f']]=r
for line in open('analysis/tas-100/rust/full.state.jsonl'):
    r=json.loads(line); R[r['f']]=r
for f in range(22890,22907):
    e=bytes.fromhex(E[f]['w']['ens']); r=bytes.fromhex(R[f]['w']['iram'])
    ed=[e[k*16+5] for k in range(6)]
    rd=[r[0x400+k*16+5-0x100] for k in range(6)]
    print(f, hex(e[0x41]), hex(r[0x441-0x100]),
          ' '.join(f'{x:02X}' for x in ed), ' '.join(f'{x:02X}' for x in rd),
          f"{e[0x49]:02X}/{e[0x4A]:02X}", f"{r[0x449-0x100]:02X}/{r[0x44A-0x100]:02X}")
PY
```

实测表（列：帧、emu 槽4 X、rust 槽4 X、emu 六槽 data05、rust 六槽 data05、emu 槽4 delay/data0A、rust 同）：

| 帧 | X4 emu/rust | data05 emu（槽0–5） | data05 rust（槽0–5） | delay/data0A |
|---|---|---|---|---|
| 22890–22894 | BC / BC | 5A 1E 56 00 58 18 | 5A 1E 56 00 58 18 | 01/01 |
| **22895** | BC / BC | **5A 1E 56 00 58 18** | **1A 5E 16 40 1A 5A** | 01/01 vs 00/00 |
| 22896 | BC / BD | 5A 1E 56 00 5A 1A | 5A 1E 56 00 5A 1A | 01/01 vs 00/00 |
| 22897 | BC / BE | 1A 5E 16 40 1A 5A | 1A 5E 16 40 1A 5A | 00/00 |
| 22898 | BD / BF | 5A 1E 56 00 5A 1A | 5A 1E 56 00 5A 1A | 00/00 |
| 22899 | BE / C0 | 1A 5E 16 40 1A 5A | 1A 5E 16 40 1A 5A | 00/00 |
| 22900 | BF / C1 | 5A 1E 56 00 5A 1A | 5A 1E 56 00 5A 1A | 00/00 |
| 22901 | BF / C1 | 1A 5E 16 40 1A 5A | 1A 5E 16 40 1A 5A | 00/00 |
| 22902 | BF / C1 | 5A 1E 56 00 5A 1A | 5A 1E 56 00 5A 1A | 00/00 |
| 22903 | C0 / C2 | 1A 5E 16 40 1A 5A | 1A 5E 16 40 1A 5A | 00/00 |
| 22904 | C1 / C3 | 5A 1E 56 00 5A 1A | 5A 1E 56 00 5A 1A | 00/00 |
| 22905 | C2 / C4 | 1A 5E 16 40 1A 5A | 1A 5E 16 40 1A 5A | 00/00 |
| 22906 | C3 / C5 | 5A 1E 56 00 5A 1A | 5A 1E 56 00 5A 1A | 00/00 |

三个可核事实：

- f22895 六槽 `data05` 在 emu 侧与 f22894 完全相同（不是个别槽），Rust 侧六个都翻了；
- f22896–f22897 两侧 `data05` 逐帧相同，错位不再扩大；
- 槽 4 X 的差在 f22897 达到 2（BC 对 BE），f22914 回到 1，f22915 归零并保持到 f24000 ⇒ 20 帧暂态，不是永久位移。

## 2. `$0441` 的语义与写点

`$0441 = $0400 + 4*16 + 1 = Ens.4.X`。槽布局（16 B/槽，`refs/m1disasm/SRC/constants_ram.asm:86-121`）：
`Y0 X1 speedY2 speedX3 isHit4 data05:5 data06:6 speedSubPixelX7 movementIndex8 delay9 data0A10 health11 prevStatus12 data0D13 weaponAction14 specialAttribs15`。

ROM 写点：

- `prg7_engine.asm:8945  sta Ens.0.x,x  ; Store enemy x position.`（主路径；各区另有副本 `prg2_norfair.asm:670`、`prg3_tourian.asm:698/1324`、`prg5_ridley.asm:649`，以及 `prg7_engine.asm:12066/:12222`）；
- `data05` 的 bit6 是 `DATA05_FRAME_TOGGLE=0x40`：每次敌人更新翻转一次，用来把 AI 降到 30 FPS（`crates/legacy-core/src/memmap/object_slot_face.rs:116-120`；ROM 侧 `constants_ram.asm` 同注）。⇒ 六个槽一起停翻就是**六次更新一次都没跑**。

Rust 路径：

- `crates/legacy-core/src/enemy/crawler.rs:29` `crawler_move_gate(x,fc)=((x>>3)+((x>>2)&1)+fc)>>1&3`；
- `crawler.rs:120/154` 调 `enemy_move_one_pixel_right`；
- `crates/legacy-core/src/enemy/motion.rs:676` `enemy_move_one_pixel_right(mem,x)` → `enemy_move` → `set_x`（即 `$0441`）。
- 该链在本窗口没有条件分支会让 X 停 10 帧后一次跳 7；Rust 实际就是每帧/每两帧 ±1，与表里一致。

## 3. 为什么不是 Crawler 相位

若根因是 Crawler 的 30 FPS 门，只会影响槽 4 的 X，不会让槽 0–5 的 `data05` 同时停翻；更不会在 f22896 之后让六个槽重新逐帧一致。`data05` 是敌人更新的每帧副作用，六槽同时冻结只有一种解释：**这一帧整页敌人 AI 没有执行**（或执行了但结果被丢弃）。

槽 4 的 X 在 f22895 也停在 BC，说明连它自己的更新也没跑；f22896 起连续两帧 Rust 走了 2 像素（BD→BE），emu 直到 f22898 才从 BC→BD。此后两侧按同一节拍走，暂态差在 f22915 归零并保持到 f24000。这是「漏一帧更新 + 30 FPS 门」的暂态结果，不是 Crawler 的独立相位 bug。

## 4. 当前探针：停拍形状不在，但相位不可互比（B）

探针：`analysis/traces/case-f22895-boot.frames.jsonl`（boot→22920，watch `$29/$2C/$2D/$1D/$1E/$0440/$0441/$0445`）。

| 帧 | emu Main/Timer3 | rust Main/Timer3 | emu/rust `$0445` |
|---|---|---|---|
| 22461 | 2 / 0 | （无状态行） | 56 / — |
| 22462 | 8 / 44 | （无状态行） | 56 / — |
| 22463 | 8 / 44 | 2 / 0 | 56 / 56 |
| 22464 | 8 / 43 | 8 / 44 | 56 / 56 |
| 22894 | **3 / 0** | 8 / 1 | 56 / 56 |
| 22895 | 3 / 0 | **3 / 0** | 56 / 56 |
| 22896 | 3 / 0 | 3 / 0 | **1A / 1A** |

读法：
- 同一 run 内 Rust 的 Main/Timer3 比 emu **晚 1 帧**（emu f22894 到 3/0，Rust f22895 才到），与旧 trace 的「Rust 早一帧」方向相反；
- 但 `$0445` 在 f22895 两侧同为 `56`、f22896 同为 `1A`，即**旧 trace 的六槽停翻在当前 run 不存在**；
- 因此旧 trace 的 8 B 差不能归因于 Main/Timer3 的一帧差，更不能据此写 tick 补丁。

旧 trace 与当前探针不可直接互比（A）：

- f22890 的 `FrameCount`：boot 探针 43，Rust 旧整片 70，差 27；
- 同帧 `$0445` 低位：boot 探针 `86/26`，旧 trace `88/58`；
- 从 `cp-020000` 续跑的 `case-f22895-timer.frames.jsonl` 在 22894 是 Main8/T3=1、22895 才 Main3/T3=0，相对 boot 探针整体晚 1–2 帧。

⇒ 旧 trace 与当前探针不共享相位。本卡只能判定「当前探针内没有该停拍形状」，**不能判定「不复现」**；在 §5.2 三条复验成立前，既不能把它判成 Rust bug，也不能宣布旧 trace 作废。把它当 Rust bug 直接修，会引入原版没有的行为。

## 5. 修复规格：本卡不修 Crawler

### 5.1 结论

- 现有证据不足以指派任何 `crates/` 改动。旧 trace 的停拍既可能是生成运行的前导/采样相位，也可能来自旧 HEAD（`847fac49`）与当前 HEAD 之间的启动差异；当前同 run 对照无此差。
- 因此本卡**不提出一行式补丁**，只给复验门槛和禁止项，避免把原版没有的「补一帧」引入。

### 5.2 复验门槛（三条同时成立才允许另开实现卡）

1. 用当前 HEAD 重采一份整片 emu trace，并与同一次运行的 Rust state 逐帧配对；manifest 记录同一个采样点。
2. 新 trace 中 f22895（或对应淡入结束帧）六槽 `data05` bit6 仍出现「emu 全体停翻、Rust 翻转」。
3. 新 trace 的 `$0445` 在停拍帧与前一帧逐字节相同，且停拍后 X 出现可重复的暂态偏移（旧 trace 最大 2 像素、f22915 归零）。

### 5.3 重新定界方向（不是本次改动）

若三条成立，应先查「`data05` bit6 的翻转是谁写的」：候选是敌人更新主循环与 NMI 侧绘制/动画路径，而不是 Crawler 的 30 FPS 门。落点搜索建议：

- `rg -n "0x40|0x0445|data05" crates/legacy-core/src/enemy crates/legacy-core/src/frame`；
- 对 `crawl`/`draw_enemy` 的调用次数做逐帧探针（按 #166 的 cputrace 方法），确认停拍帧是否根本没有调用更新入口。

在完成上述定界前，禁止：

- 不给 `crawler_ai` 加帧号/房号/`FrameCount` 特判；
- 不改 `crawler_move_gate`；
- 不在 spawn/激活路径清 `$0446/$0447`；
- 不按「让 f22895 对上」插一帧延迟；
- 不改 `LOAD_BASE_CYCLES` 或 `iter_bogged` 上限。

### 5.4 预测与否证

- 重采当前 HEAD：预期 f22895 附近六槽 `data05` 两侧逐帧一致，X4 暂态差在 f22915 前归零。若成立，本卡结论落定（旧 trace 作废）；若仍停拍，按 §5.3 另开卡。
- 卡面第 5 条（修复后 f22895–f22904 全等）：本卡无补丁 ⇒ **N/A**。若将来按「停拍」修复，预测为 f22895–f22904 全等、X4 不再出现暂态；下一处首分歧按 #169 §3.3 为 f22912/13 的 `$0425`（槽2 data05）与槽2 生成/Skree。
- 若重采仍出现停拍，按 5.3 另开卡；本卡不实施。
- 若有人按「补一帧」改代码，f22894 之前会出现新差或整片分歧帧数上升，即为反例，必须回退。

## 6. 与其它卡的关系

- #169 的 C1/C2 是**候选**，本卡把它降级为「整页更新停拍 + 采样未对齐」，C2（X 逐帧落后）是级联，不是新缺口；
- #151 管 `$0406`、#166 管 `$0410`、#167 管 `$5A`、#172 管 `$0426`；本卡不重复；
- #164 的载房周期账是本卡 5.2 的前置。

## 7. 边界

- 旧 trace 的 emu 侧只有 `w.ens`（`$0400-$04FF`），没有 `$1D/$1E/$2D/$29`，所以「旧运行的 Main/Timer3」不可直接读；本卡用新 boot 探针补，但两者不可互比（见 §4）。
- `analysis/tas-100` 产自 HEAD `847fac49`（2026-11-26），早于 #152/#170；当前 HEAD 首分歧是 f1658，f22895 在修复链落地前不可观测。
- 本卡未实现任何 `crates/` 改动；5.2 是条件性规格，不是已实施修复。

## 8. 复跑命令

```bash
# 旧 trace 复算（§1）
python3 tools/tas_replay_diff.py replay --inputlog movies/lordtom-metroid-100p.inputlog \
  --frames 2200 --out /tmp/r175 --allow-rust-missing
# 当前首分歧应是 f1658 $0426，不是 f22895

# boot 探针（§4）
python3 tools/scenario_run.py run /tmp/probe175boot.txt

# 切片自检
python3 - <<'PY'
print(22895-22890+1, 22906-22890+1)
PY
```
