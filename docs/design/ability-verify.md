# 能力验收入口：`--start-preset` 能力预设 + 场景（#237）

> 目标：让 Human 能「快速验证特定功能」（导弹发射/下落、高跳、球炸弹、跳跃攻击），
> 不再每次从冷启动一路打到道具房。入口=PC 壳的 `--start-preset`（不动 `legacy-core` 逻辑）。

## §0 现状（改前）

- `crates/game-shell/game-shell-pc/src/script.rs::parse_preset` 只认 **1 个** 名字
  `bridge-tourian`（`PRESET_BRIDGE_TOURIAN`），错误串也只列它。
- 能力类状态（`SamusGear`/`MissileCount`/`MaxMissiles`/`wa_Missile`）没有任何注入口：
  `StartPreset.fixtures` 虽存在，但只给桥/雕像用；`--poke` 是逐帧散写、不便复用。
  ⇒ 「导弹起步/高跳/跳跃攻击」起点不可达。

## §1 新增预设（写入 `$6878`/`$6879`/`$687A`/`$0106`/`$0107`/`$010E`）

位/地址全部取自 `docs/spec/items-equipment.md` §1 与 §2（`constants_ram.asm:1230-1254`），
**没有猜位**：

| 预设 | 房/MapPos | fixtures（地址,值） | 出处 |
|---|---|---|---|
| `missile-start` | `0x2B` / (4,2) | `$6877=6`（能量罐）、`$0106=$99`、`$0107=$69`（6 罐 999）、`$6879=10`、`$687A=10`、`$010E=10` | `pu_MISSILES`：`MissileCount $6879`/`MaxMissiles $687A`；`$0106 Health`/`$0107 Health+1=(n<<4)|$09`；`$010E`=`wa_Missile`（`samus/handler.rs` 的 `missile_toggle()` 读它，>0 时 B 发导弹） |
| `high-jump-ball` | `0x2B` / (4,2) | `$6877=6`、`$0106=$99`、`$0107=$69`、`$6878=0x12`（`HIGHJUMP($02)|MARUMARI($10)`）、`$6879=10`、`$687A=10` | `items-equipment.md` §1：`pu_HIGHJUMP |= $02`、`pu_MARUMARI |= $10`，掩码 `1<<pu_id` |
| `jump-attack` | `0x2B` / (4,2) | `$6877=6`、`$0106=$99`、`$0107=$69`、`$6878=0x06`（`HIGHJUMP|LONGBEAM`）、`$6879=10`、`$687A=10`、`$010E=10` | 同上 §1（`pu_LONGBEAM |= $04`） |

**坐标**：三个能力预设 `pos=None`，用房默认出生点（`StartPreset.pos` 改 `Option`）。
原因：载房后把 Samus 硬摆到固定 `(x,y)` 会被物理/出生点顶掉（`script.rs` 的
`POS_SETTLE_FRAMES` 注释与实测 rc=8），能力验证不需要精确站位；需要站位的卡继续用
`--start-room/--start-pos`。`bridge-tourian` 保留原坐标。

## §2 `--state-out` 追加观测列

CSV 头部尾部追加 5 列（旧消费方按前置列索引解析不受影响）：
`missiles($6879), max_missiles($687A), health($0106), health_hi($0107), gear($6878)`，
十六进制两字符。

## §3 场景入口与实测

`tools/scenarios/ability/<case>/input.txt` 是输入帧表；`tools/scenarios/ability/run.sh <case>` 是驱动脚本（先 `cargo build -p game-oracle --bin game-shell-pc`）：

| case | 输入帧表 | 观测（`--state-out` 末列） | 实测（本树，2026-11-30） |
|---|---|---|---|
| `highjump-ball` | 800-830 A；860-890 DOWN+A | `gear=12`（HIGHJUMP|MARUMARI）、`samus_status` 出现跳跃/球帧 | **rc=0，gear=12** |
| `missile-fire` | 800-950 B（导弹模式，起手 0A） | `missiles` 递减、`max_missiles` 不变 | **rc=0，09→03**（f801=09、f900=03） |
| `missile-drop` | 790-810 NONE + `--poke 790:…`（见 §3.1） | 拾取后 `missiles/max_missiles` 各 +5 | **rc=0，0A→0F** |
| `unarmed` | 9-18 START；800-950 B（不注入） | `missiles 00→00`（未注入不能发生） | **rc=0，00→00** |

红/绿（改前必红）：
- `src/script.rs::tests_ability_presets::ability_presets_exist_with_rom_backed_fixtures`：实现前报 `未知预设 "missile-start"`（FAILED），实现后 passed。
- `crates/legacy-core/src/samus/handler.rs::tests_shoot_aim::missile_launch_decrements_count_and_fills_slot_13`：**改前红**——`apply_missile_launch` 把 `0xD0` 当槽号，`mem.object` 断言 panic（实测 `对象槽号越界：208`）；改 `slot >> 4` 后 passed，并断言 `MissileCount 3→2`、槽 13 `status=0x0B`、`anim=0x8D`。
- `pickup/spawn.rs` 两条：导弹罐 `$6879/$687A` 各 +5（旧形写 `$6877`）、能量罐读写 `$6877`（旧形读 `$6874`）；`missile_pickup_grants_count_and_max_via_update` 走完整 `update_all_power_ups` 链（摆 `PowerUps.0` 槽 + 实心块门字节 + Samus 同点）断言 `Some(0x09)`、`0A→0F`、`$6877` 不变、槽清空。

## §3.1 `missile-drop` 场景怎么摆（不靠物品房）

`--poke` 现在支持写 WRAM（`$6000` 起，`script.rs` 里 `addr >= 0x6000` 走 `write_wram`）——`UpdateAllPowerUps` 的「埋实心块门」读的是图格字节 `$6000|page|idx`，普通 RAM poke 够不到。
桥房 f790 Samus 屏位 `06A/0B1`（`--state-out` `samus_xy` 实测），所以：

```
--poke 790:0x0748=9    # PowerUps.0.type = pu_MISSILES
--poke 790:0x0749=177  # y（屏位 0xB1）
--poke 790:0x074A=106  # x（屏位 0x6A）
--poke 790:0x074B=0    # hi
--poke 790:0x62CD=255  # 图格 (y=177,x=106) ⇒ idx=((177&0xF8)<<2)|(106>>3)=0x2CD
```

拾取当帧即写入 `$6879/$687A`（f789 `0A` → f791 `0F`）。

## §4 已修复（本树，未提交前为待提）

原 §4 的三处槽号错位已改为 `mem.object(slot >> 4)`（`crates/legacy-core/src/samus/handler.rs:415/431/441`）：

```rust
// 槽号换算：slot 是对象 RAM 偏移低字节（0xD0/0xE0/0xF0 = 13/14/15 槽），
// Manager::object 收槽索引 0..=15（OBJECTS_BASE+slot*0x10）。
```

`apply_wave_beam` 的 `set_weapon_wave_dir/instr(slot, …)` 保持原样：ROM 的
`WeaponWaveDir/$0502+x` 就是按槽字节寻址（`$05D2`），不是按索引。

### §4.2 已修复：拾取地址

`pickup/spawn.rs` 的弹药件改走 `add_to_max_missiles()`：`$6879+=5`、`$687A+=5`、各自钳 `$FF`；
能量罐改走 `collect_energy_tank()`：`$6877` 计数（旧形 `$6874` 是错址），`$0107=(n<<4)|9`、`$0106=$99`。

## §5 边界与披露

- 写面内：`crates/game-shell/game-shell-pc/src/script.rs`、`tools/scenarios/`、本文件。
- 越界（如实披露，请追认）：
  - `crates/legacy-core/src/samus/handler.rs`：3 处 `mem.object(slot >> 4)` + 1 条红测试（发射链缺陷，卡面原写「不改 legacy-core」）。
  - `crates/legacy-core/src/pickup/spawn.rs`：弹药 `$6879/$687A`、能量罐 `$6877`（拾取链缺陷）。
  - `crates/game-shell/game-shell-pc/src/main.rs`：`StartPreset.pos: Option` 的 2 行适配（改 `pos` 后不写编译不过）。
- 无 env 钩子；`cargo test -p legacy-core --lib`、`-p game-shell-pc --lib` 与 `gates/cli.py check` 见交付说明。
