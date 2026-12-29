# 真实物品拾取路径定界（#253）

> 结论：**当前树没有找到一条从开局（或允许的 `--start-room` 起点）在 Rust 侧实跑到拾取的路径。**
> 最接近可达的是 Brinstar room `0x17`（MapPos y=14,x=2）的 Maru Mari；阻断在“进房后走到物品点”的导航段，不是物品生成代码缺失。本文不把“应该能走到”当结论。

## §0 结论表

| 项 | 值 | 级别 |
|---|---|---|
| 目标物品 | `pu_MARUMARI`，`it_PowerUp, pu_MARUMARI, $96`（`01:A42A`/`01:A42D`） | A（ROM 表） |
| 物品坐标 | y=0x98、x=0x6C（按 #59 的 `$96` 解码） | A |
| 所在房 | Brinstar `0x17`（WorldMap row14 col2=0x17） | A |
| Rust 进房 | `--start-room 0x17 --start-map 14,2 --start-frame 500` → 日志「房号 0x17 已被引擎装载」 | A（运行日志） |
| Rust 实到拾取 | **没有**；所有尝试在到 x=0x6C 前越过开边滚动边界进入 room `0x13` | A（状态 CSV） |
| 最近失败帧 | `--start-room` 起点 + 左走：/tmp/route253g.input f586 被开边滚动切入 room13；/tmp/route253f.input f645 x=0x71 → f647 被开边滚动切入 room13（均在物品点前） | A |
| 缺口 | 进房后从出生点到 (0x98,0x6C) 的可复现输入序列未找到；`--start-pos` 被出生点/物理覆盖（rc=8） | A/B |
| 最近阻断 | room17 对象段**没有 door 记录**（只有 Zoomer）；左边界是开边滚动，x=0x71→0x70 时已切 room13，物品点 x=0x6C 在切换点内 4px，拿不到采样 | A（对象段）/B（因果） |

## §1 ROM 证据

- 表项：`refs/m1disasm/SRC/brinstar/items.asm:141-147`：
  ```
  @y0E:
      .byte $0E
      .word @y12
      @@x02:
          .byte $02, @@x09 - @@x02
          .byte it_PowerUp, pu_MARUMARI, $96
  ```
- 坐标公式（#59）：`y=(pos&0xF0)|8`、`x=(pos<<4)|$0C`；`$96` ⇒ `y=0x98`、`x=0x6C`。
- WorldMap row14（`refs/m1disasm/SRC/prg0_title.asm:5133`）第 2 列=`0x17`，故 MapPos (14,2) 对应 room `0x17`。
- Rust 生成点：`crates/legacy-core/src/world/room_load.rs:319` 调 `crate::pickup::spawn::scan_for_items`；`pickup/spawn.rs:38` 的 `scan_for_items` 读 `game_data::area::items` 烘焙表。代码路径存在，不是“id 未端口”。

## §2 Rust 实跑记录（当前树）

### 2.1 冷启动 + 整片影片输入（前 700 帧）

复现命令（冷启动整片）：

```bash
python3 tools/tas_replay_diff.py replay \
  --inputlog movies/lordtom-metroid-100p.inputlog --frames 700 \
  --out /tmp/r253 --allow-rust-missing
```

结果：`0/700 分歧、首分歧无`。读 `/tmp/r253/rust.state.jsonl`：

| f | GameMode/Main | Map (y,x) | gear | health（`--state-out` 的 health 列，来源 `$0106/$0107`） |
|---|---|---|---|---|
| 500 | 0/3 | 14,2 | 0x00 | 0xFF |
| 675 | 0/3 | 14,1 | 0x00 | 0x00 |
| 686 | 0/9 | 14,1 | 0x10 | 0x00 |

f675 `health=0x00`（`--state-out` health 列；`rust.state.jsonl` 的 iram 同帧也是 `$0106=0`）、f686 的 `gear=0x10` 出现在 `MainRoutine=9`、`health=0` 之后，是死亡/重开链的状态变化，**不能当拾取证据**；f675 的 health=0 说明影片输入在这条路上先死了。

### 2.2 `--start-room 0x17` 进房

输入文件 `/tmp/route253.input`（每行 `起始-结束 KEYS`）：

```
10-10 START
50-50 START
300-700 RIGHT
```

复现命令（房间 17 直入）：

```bash
target/debug/game-shell-pc --headless --script /tmp/route253.input \
  --frames 1400 --start-room 0x17 --start-map 14,2 --start-frame 500 \
  --state-out /tmp/route253.state.jsonl
```

日志末行：`[start] 房号 0x17 已被引擎装载`；状态 CSV f600–f640 的 `room=240`（装载中）、`map=(14,2)`，随后向右滚入 `room=0x0F/0x0A...`。这条输入没有到物品点。

### 2.3 左走到物品点

`/tmp/route253f.input`（f620–640 LEFT、f645 A、f640–660 LEFT）读到：

| f | room | map | samus_xy | 说明 |
|---|---|---|---|---|
| 640 | 240 | 14,2 | 0x078/0x0B1 | 还在 room17 |
| 645 | 240 | 14,2 | 0x071/0x0AF | 起跳 |
| 647 | 6 | 13,2 | 0x070/0x0AF | 越过 x≈0x70 边界后被开边滚动切入 room13（§2.5；对象段无 door 记录） |
| 650 | 241 | 13,2 | 0x06E/0x0AF | room13 装载 |

更早起跳（f620）同样在 f586 已进 room13，说明从默认出生点向左走会在到达 x=0x6C 前先越过开边滚动边界（不是门，§2.5）。**没有拿到 x=0x6C 的采样点**，因此不能证明拾取。

### 2.4 `--start-pos` 直接摆到物品点（失败）

```bash
target/debug/game-shell-pc --headless --script /tmp/route253b.input \
  --frames 900 --start-room 0x17 --start-map 14,2 --start-frame 500 \
  --start-pos-frame 650 --start-pos 0x98,0x6C --state-out /tmp/r253pick.csv
```

日志：`[start] 坐标没有被落成：落笔后 300 帧内被出生点/物理覆盖或载房一直忙（检查 --start-room/--start-map 是否一致、坐标是否在碰撞体内）`。状态 CSV f650–f700 的 `samus_xy=0x091/0x0B1`，`gear=0x03` 不变。⇒ 这条路不能当作“走到拾取”。

## §2.5 最近阻断的 bank:addr

room17 的房数据在 `01:A7F1`（`refs/m1disasm/SRC/brinstar/rooms.asm:445`），对象段：

- `01:A816` = `$FD`（结构段结束、对象段开始）
- `01:A817..01:A819` = `41 05 B4`（Zoomer）
- `01:A81A` = `$FF`（房间结束）

**整个对象段没有 `re_Door` 记录**。因此左边界不是门，而是开边滚动：`/tmp/route253f.input` 实测 f645 `room=240`、`samus_x=0x71`，f647 已 `room=6`、`map=(13,2)`；向左跨过 x≈0x70 就切到 room13。物品点 x=0x6C 在切换点内 4px，现有输入在采到该点前房间已切走。这把“剩余阻断”落到 `01:A816..01:A81A` 的对象段与 x≈0x70 的开边滚动，而不是某个门记录。

> 因果分级：对象段无 door 记录是 A（字节可复现）；「因此物品点不可在 room17 内采到」是 B（需要图格/滚动边界逐帧证明，本卡未做）。

## §3 缺口与后续卡

1. **导航缺口（A）**：room17 进房后，从默认出生点（CSV `0x0B1/0x0B1` 附近）到物品点 `0x098/0x06C` 的可复现输入未找到；左走会在 x≈0x70 被开边滚动切入 room13（f586/f647 两次实测；§2.5 已证对象段无 `re_Door`，不是门），起跳轨迹也未覆盖物品点。
2. **房间/出生点一致性（B）**：`--start-room 0x17 --start-map 14,2` 能装载，但默认出生点在房间右端，物品点在左端；需要房间图格/门位的进一步解析才能给出“该在哪一帧起跳、以什么水平速度进物品盒”的输入。
3. **`--start-pos` 覆盖（A）**：载房后写坐标会被出生点/物理顶掉（rc=8）。若后续卡需要“从物品点起跳”，入口是改 `--start-pos-frame` 与载房完成帧的关系，或加“载房完成后摆位”的入口；本卡不改代码。

## §4 复现命令汇总

见 §2.1–§2.4；状态 CSV 的列：`frame,game_mode,main_routine,room,map_x,map_y,samus_xy,gear,...`。

## §5 证据分级

| 结论 | 级 | 证据 |
|---|---|---|
| Maru Mari 在 room17、坐标 0x98/0x6C | A | `brinstar/items.asm:141-147` + `$96` 解码 |
| Rust 能载入 room17 且跑 `scan_for_items` | A | 启动日志 + `room_load.rs:319` |
| 没有实跑到拾取 | A | §2 三次运行的状态 CSV |
| 导航缺口的根本原因（图格/门位/起跳时机） | B | 现有 CSV 只到房间/坐标层，缺逐帧图格 |
