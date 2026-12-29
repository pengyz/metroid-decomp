# 能力验收矩阵（pu_* 道具：拾取 → 数值 → HUD → 可用）

> 卡：#251。口径：状态只取「已验证 / 部分 / 未验证」三值；「已验证」= 有可复跑用例且断言落到 ROM 语义；「部分」= 机制存在、有单测但缺端到端或某一段；「未验证」= 只有实现无测试。
> ROM 侧真值：`docs/spec/items-equipment.md` §1（`07:DB2F` UpdateAllPowerUps 族）与 §1.2（`$6877/$6879/$687A` 字段）。

## 一、矩阵

| # | 道具 / 能力（ROM id） | ROM 语义（指针） | Rust 落点 | 用例名 / 命令 | 状态 | 缺口 |
|---|---|---|---|---|---|---|
| 1 | `pu_MISSILES $09` | `$6879/$687A += 5`，各钳 `$FF`（`07:DD97`） | `pickup/spawn.rs:296 add_to_max_missiles` | `cargo test -p legacy-core --test ability_pickup missile_pickup`（3 例：+5/0xFF/零基 5-5） | **已验证** | 真实房间拾取（见 §3） |
| 2 | `pu_ENERGYTANK $08` | `$6877=min(6,n+1)`、`$0107=(n<<4)|9`、`$0106=$99`（`:5674-5691`） | `pickup/spawn.rs:305 collect_energy_tank` | `cargo test -p legacy-core --test ability_pickup energy_tank`（2 例：n+1/第 7 罐钳 6） | **已验证** | HUD「6 罐满血」显示未单测（HUD 已有 2 位口径） |
| 3 | `pu_WAVEBEAM $06` | 清 `$C0` 后 `SamusGear |= $40`；子弹 status=2 穿敌穿透 | `pickup/spawn.rs:261`、`samus/handler.rs apply_wave_beam` | `cargo test -p legacy-core --lib sfx_sq1_init_bit`（间接） | 部分 | **拾取→位无专项断言**；波束弹与敌交互无端到端 |
| 4 | `pu_ICEBEAM $07` | 清 `$C0` 后 `|= $80`；弹 status=3 冻结 | 同上 `apply_ice_beam` | 同上 | 部分 | 同上 |
| 5 | `pu_BOMBS $00` | `|= $01`；滚球态 B 埋弹，引信 `$18`，五相位炸瓦（`07:D150/D65E/D670/D691`） | `weapon/bomb.rs`（5 函数） | `cargo test -p legacy-core --lib bomb::`（11 例，含链路 `chain_launch_countdown_explode_on_one_manager`） | **已验证** | 球态物理（下+跳进滚球后 B）的整机 e2e 未覆盖；链路级单测已串起 launch→init→countdown→explode |
| 6 | `pu_HIGHJUMP $01` | `|= $02`，重力 `$18→$12`（`07:CFC5 族`） | `samus/handler.rs:622`（`if gear & HIGHJUMP != 0 { 0x12 } else { 0x18 }`；语义注释 `:1345`）、`samus/physics.rs` | 无 | **未验证** | 拾取位 + 跳跃高度差均无断言 |
| 7 | `pu_LONGBEAM $02` | `|= $04`，弹 `DieDelay` 跳过（射程窗） | `weapon/projectile.rs` | 无 | **未验证** | 拾取位 + 射程窗（长束 vs 普通）无断言 |
| 8 | `pu_SCREWATTACK $03` | `|= $08`，`IsScrewAttackActive`（`07:CD9C`）旋跳无敌/秒杀 | `samus/physics.rs:1124 is_screw_attack_active` | 无 | **未验证** | 拾取位 + 撞敌秒杀无断言 |
| 9 | `pu_MARUMARI $04` | `|= $10`，`SetSamusRoll` 变球（`07:D0B5`） | `samus/handler.rs:800-812`（`SetSamusRoll` 真形注释 + `gr_MARUMARI` 分支）、`samus_roll` | `cargo test -p legacy-core --test morphball_traj_anchor`（只锚轨迹） | 部分 | **拾取→球形态**无断言；球半径/滚动速度只间接 |
| 10 | `pu_VARIA $05` | `|= $20`，`SubtractHealth` 减半（`07:CEBF`） | `samus/state.rs:1115-1117`（`has_varia = SAMUS_GEAR & 0x20`） | 无 | **未验证** | 拾取位 + 伤害减半无断言 |
| 11 | `pu_MISSILEDOOR $0A` | 非拾取：开门伪类型进历史 | 门/历史链（不在 `pickup/`） | 门卡 #173/#196 场景 | 不适用 | 不属于能力矩阵 |

## 二、本轮新增/守卫证据（改前必红）

新增 4 例：`tests/ability_pickup.rs` 3 例 + `weapon/bomb.rs` 链路 1 例：
- `missile_pickup_from_zero_grants_five_and_five`（零基 0→5/0→5）
- `missile_pickup_already_full_stays_ff`（0xFF 再拾仍 0xFF）
- `energy_tank_seventh_caps_count_but_refills_health`（n=6 不加罐但仍满血）
- `weapon/bomb.rs::chain_launch_countdown_explode_on_one_manager`（B 埋弹→24 奇数帧引信→起爆 0x0A→爆炸相位+1）

守卫红（实现已正确，回退一行即红，测完已恢复）：
1. `spawn.rs::add_to_max_missiles` 注释掉 `mem.set_missile_count(cur);` ⇒
   `missile_pickup_from_zero_grants_five_and_five` FAILED（`assertion left == right failed, left: 0, right: 5`），另 2 例同红。
2. `spawn.rs::collect_energy_tank` 把 `if n < 6` 改 `if n < 7` ⇒
   `energy_tank_seventh_caps_count_but_refills_health` FAILED（`left: 7, right: 6`）。
   恢复后 `cargo test -p legacy-core --test ability_pickup` = 7 passed。

## 三、真实房间拾取：仍为 fixture 注入（显式声明）

- 现状：`#237`/`#251` 的拾取用例都在 `tests/ability_pickup.rs` 用 `room_item()` 直接摆 PowerUps 槽 + 非实心块（`$6000|idx=0xA0`）+ Samus 同点，走 `update_all_power_ups` 真函数。
- **为什么真实房间未达**：仓库没有「房间号 → 图格 block 映像」的现成 API；`--start-room` 必须配正确的 `--start-map`，`--poke` 只能改 RAM 不能把物品摆进真实房。要真房间需先建房间资产解析（另卡）。
- 因此本矩阵所有「拾取」证据是 **fixture 注入**，不是真实房间行走；特此声明，不称已验证。

## 三半、HUD 面（判据位置，未单测）

- 导弹 3 位数字 + `$687A==0` 擦图标两半 tile：`crates/legacy-core/src/ui/hud.rs:63-80`（实现已有；**缺**纯面单测：构造 state → `uw_display_bar` → 读 `$0200` 页 tileID 序列）。
- HP 2 位：`ui/hud.rs`（同上，缺专测）。
- 逃生倒计时 3 位：已有实现，缺专测。
- 结论：HUD 是「实现有、测试缺」，不列为已验证。

## 四、复现命令

```bash
cargo test -p legacy-core --test ability_pickup          # 7 例（矩阵 #1/#2）
cargo test -p legacy-core --lib bomb::                         # 矩阵 #5（11 例，含链路）
cargo test -p legacy-core --test morphball_traj_anchor   # 矩阵 #9
python3 gates/cli.py check                             # PASS24/0/3/1
```
