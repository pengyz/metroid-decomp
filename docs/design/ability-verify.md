# 能力验收入口：`--start-preset` 能力预设 + 场景（#237）

> 目标：让 Human 能「快速验证特定功能」（导弹发射/下落、高跳、球炸弹、跳跃攻击），
> 不再每次从冷启动一路打到道具房。入口=PC 壳的 `--start-preset`（不动 `game-core` 逻辑）。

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

`tools/scenarios/ability/run.sh <case>`（先 `cargo build -p game-shell-pc`）：

| case | 输入帧表 | 观测 | 实测（本树） |
|---|---|---|---|
| `highjump-ball` | 800-830 A；860-890 DOWN+A | `gear=$12`、`samus_status` 出现跳跃/球帧 | **rc=0，gear=12** |
| `missile-fire` | 800-950 B（导弹模式） | `missiles 0A→<0A`、`max` 不变 | **BLOCKED**（见 §4） |
| `missile-drop` | 790-810 A；830-870 B（空中发射） | 跳起后 `missiles` 递减 | **BLOCKED**（见 §4） |
| `unarmed` | 9-18 START；800-950 B（不注入） | `missiles 00→00`（未注入不能发生） | **rc=0，00→00** |

红/绿（改前必红）：`src/script.rs::tests_ability_presets::ability_presets_exist_with_rom_backed_fixtures`
在实现前报 `未知预设 "missile-start"`（FAILED）；实现后 passed。
`unarmed` 是「未注入则不能发生」的反例实测（00→00）。

## §4 已知阻塞（需 game-core 修复卡）

发射导弹首发 panic：

```
thread 'main' panicked at crates/game-core/src/world/object.rs:55:
对象槽号越界：208（应为 0..=15）
  game_core::world::object::object
  game_core::samus::handler::apply_missile_launch
  game_core::samus::handler::fire_samus_projectile_forwards
```

根因：`fire_samus_projectile_forwards` 用 RAM 偏移 `0xD0/0xE0/0xF0` 找空槽（对 `$03D0` 等），
但 `apply_missile_launch(mem, slot, …)` 把该 **偏移** 直接传给 `mem.object(slot)`，而
`Manager::object(idx)` 要的是 **0..=15 的槽索引**（`0xD0>>4=13`）。普通弹分支不用
`mem.object(slot)`，所以此前从未暴露；这是 #165/#237 能力入口第一次真正走到导弹发射链。

⇒ `missile-fire`/`missile-drop` 在修复前预期 `rc=101`；`run.sh` 识别该 panic 并以 exit 3
报 BLOCKED。修复卡建议改动一行：`mem.object(slot >> 4)`（并补「导弹发射扣弹」单测）。

## §5 边界与披露

- 写面内：`crates/game-shell/game-shell-pc/src/script.rs`、`tools/scenarios/ability/`、
  本文件。
- 越界 2 行（已披露）：`src/main.rs` 的 `preset.and_then(|p| p.pos)`（`pos` 改 `Option` 的
  必然适配）与 preset 打印（`pos` 可选后不再解 `.0/.1`）。不改 `game-core`。
- 无 env 钩子；`cargo fmt` 后 `gates/cli.py check` 见交付说明。
