# 残留项的定性收口：L968B 表长与 `$0500` 地址链

> 来源：`docs/design/residual-gap-closeout-plan.md` §1/§2；登记处
> `docs/findings/sound-five-issues.md` 更正块 #8。本文只裁两件事：**哪些「残留」其实不是缺口**。

## 摘要

| 项 | 结论 | 关键证据 |
|---|---|---|
| `L968B`「只切 16 项，应扩到 128」 | **不是缺口**：ROM 表就是 16 B，`type≥16` 读到相邻表是原版行为 | m1disasm 标签 `L968B:`（`prg1_brinstar.asm:281`）/ `EnemyForceSpeedTowardsSamusDelayTbl:`（`:300`）；资产包 `count:16` 与 ROM 209 段全等 |
| `$0500`「波束与 `TileBlasts` 重叠」 | **不是缺口**：符号基址 `$0500` + `y=$D0/$E0/$F0` ⇒ 有效地址 `$05D0-$05F2`，不重叠 | `07:D1F7 ldy #$D0` + `07:D35B sta $0502,y`；`Objects` 基址 `$0300` |

两项在方案阶段都被判成「需要改生产代码」，复核后**撤回**。下面记可复算路径，避免同一误判再次发生。

## 1 `L968B` 表长 16 B，表尾读是原版行为

**证据 A（标签边界）**：`refs/m1disasm/SRC/prg1_brinstar.asm:281` 的 `L968B:`（`bank01:968B`）与
`:300` 的 `EnemyForceSpeedTowardsSamusDelayTbl:`（`bank01:969B`）相邻（seed 无这对标签；
`BrEnemyForceAttribs`/`BrEnemyForceSpeedDelay` 是资产包键，见 `crates/game-data/src/pack.rs:80`）；
资产包 `crates/game-data/src/extract.rs:571` 的 `count: 16` 与 ROM `bank01:968B..$969A` 逐字节一致
（`asset-pack` 门 209 段全等）。

**证据 A（索引宽度）**：`ReadTableAt968B ; 07:F74B` 用 `type` 全 8 位索引（`ldy EnsExtra.0.type,x` 经 `$6B02` 中转 → `lda L968B,y` @`07:F74E`），
而 `GetEnemyType ; 07:EB28` 写 `EnsExtra.type = etype & $3F` ⇒ `type` 可达 63。
`$968B + 16..79` 正好落在紧随其后的 `EnemyForceSpeedDelay`（64 B，`$969B..$96DA`）里。

⇒ 原版对 `type≥16` 的敌人**本来就读到速度表的字节**。Rust 侧的
`crates/legacy-core/src/enemy/framework.rs::force_attribs_byte` 复刻了这一读法，
用例 `force_attribs_overread_follows_rom_adjacent_table`（`tests_enemy_react_sfx`）锁住它。

**已撤回的提案**：曾计划把资产包 `count` 改成 128 并重签。若这么做，`type≥16` 的敌人会读到
「假的力表字节」而不是速度表，等于**引入原版没有的行为**（违反 D4 保真纪律）。

## 2 `$0500` 的地址链：基址 + Y 偏移 = `$05D0+`

`constants_ram.asm:988-995` 的注释说 wave beam 额外 RAM 在 `$05D0-$05FF`（3 × 16 B），
而三个符号声明写成 `WeaponWaveInstrID = $0500` / `…Timer = $0501` / `WeaponWaveDir = $0502`。
两者不矛盾，因为访问一律带 `,y`：

1. `constants_ram.asm:877`：`SamusProjectiles instanceof Object 3 startfrom 0`；`Objects .instanceof Object $10 stopfrom $10`
   起于 **`$0300`**（16 槽 × 16 B = `$0300-$03FF`）；`startfrom 0` 的编号 3 是 Object 序号，落在 D–F 三槽之首
   ⇒ **`$03D0-$03FF`**（枚举注释亦写「slot D to F is for samus weapon projectiles」）。
2. `SearchOpenSamusProjectileslot ; 07:D1F7`：`ldy #SamusProjectiles.0 - Objects`（`prg7_engine.asm:3818`）
   ⇒ `y = $03D0 - $0300 = $D0`；`Yplus16`（`:3824`）把 y 推到 `$E0/$F0`。
3. 三处写点（`CheckHorizontalWaveBulletFire ; 07:D359`，m1 `prg7_engine.asm`）：
   `sta WeaponWaveDir,y`（`07:D35B`，m1 `:4053`）、`sta WeaponWaveInstrTimer,y`（m1 `:4059`）、
   `sta WeaponWaveInstrID,y`（`07:D37A`，m1 `:4067`）⇒ `$0502+$D0=$05D2` / `$05D1` / `$05D0`。
   > 【2026-12-14 更正】本文此前记载「另有裸 `sta $0502`（`07:D348`，无索引）」不成立：`07:D347 = D0 0F`
   > 是 `BNE +$0F`，`$D348` 落在其操作数内；全 ROM 搜 `8D 02 05`（绝对写 `$0502`）0 命中，
   > 唯一的 `STA $502,Y` 就在 `07:D35B`。该假指针已撤回（commit `94cdb6a4` 的 message 内同款表述一并作废）。

⇒ wave 面有效地址 `$05D0-$05F2`；`TileBlasts` 占 `$0500-$05CF`
（`constants_ram.asm:984-986`，13 槽 × 16 B）⇒ **不重叠**。

`crates/legacy-core/src/memmap/wave_beam_face.rs` 因此设 `BASE = 0x05D0`、`SLOT_LEN = 16`、`SLOTS = 3`；
`crates/legacy-core/src/world/tile_blast.rs` 的 `TILE_BLASTS = 0x0500` 同样正确。两 face 各自成立。

### 被推翻的假设（留档，防止复发）

「`07:D35B = 99 02 05` 即写 `$0502`」——漏看了 `y`。`sta abs,Y` 的操作数是基址，实际地址=基址+Y；
把 Y 当 0 就会误判成与 `TileBlasts` 重叠。同类推导必须确认 Y 的来源（本例来自
`SearchOpenSamusProjectileslot` 的返回），不能只看操作数字节。

## 3 剩余影响

- `crates/legacy-core/src/frame/memory.rs` 的 `weapon_wave_dir/set_weapon_wave_dir/set_weapon_wave_instr`
  仍按 `$0500 + y` 形态（与 ROM 符号声明同形，`y` 由调用方给）；当前 **0 个读者**，不改签名。
  将来端口 `UpdateWaveBullet ; 07:D52C` 时按 `$05D0 + slot*16 + off` 用 `wave_beam_face` 的访问器。
- 本条无生产代码改动；`cargo test -p legacy-core --lib` 全绿即可（既有 1278 例）。
