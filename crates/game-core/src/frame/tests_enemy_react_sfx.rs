//! `EnemyReactToSamusProjectile`（`07:F536`）的**受伤 / 无效 SFX 请求层**回归。
//!
//! 文本锚：`refs/m1disasm/SRC/prg7_engine.asm:11038-11270`（`EnemyReactToSamusProjectile`
//! `07:F536` 起）；位表锚
//! `refs/m1disasm/SRC/constants.asm:150-180`：
//! `sfxSQ1_Metal=$20 / sfxSQ1_EnemyHit=$04`；`sfxTri_MetroidHit=$20 / sfxTri_BigEnemyHit=$04`；
//! `sfxMulti_BossHit=$02`。L968B 档位（`$F589-$F5A9`）：`&$0C == $00/$04 ⇒ EnemyHit`、
//! `== $08 ⇒ BigEnemyHit`、`== $0C ⇒ MetroidHit`。

use crate::enemy::state::EnemyStatus;
use crate::frame::Manager;

const SLOT: u8 = 4;

fn stage(m: &mut Manager, etype: u8, wa: u8, hp: u8, sa: u8) {
    m.enemy(SLOT).set_enemy_type(etype);
    m.enemy(SLOT).set_status(EnemyStatus::Active);
    m.enemy(SLOT).set_is_hit(0x20); // bit5
    m.enemy(SLOT).set_health(hp);
    m.enemy(SLOT).set_weapon_action(wa);
    m.enemy(SLOT).set_special_attribs(sa);
}

fn react(m: &mut Manager) -> (u8, u8, u8) {
    crate::enemy::framework::enemy_react_to_projectile(m, SLOT * 16);
    (
        m.sfx_sq1_init_flags(),
        m.sfx_tri_init_flags(),
        m.sfx_multi_init_flags(),
    )
}

/// L968B&$0C=$00（type 0/1/2）与 $04（area0 type 4=$86）都走 `SFX_EnemyHit`（SQ1 bit2）。
#[test]
fn force_attribs_zero_and_four_map_to_enemy_hit() {
    for ty in [0u8, 4u8] {
        let mut m = Manager::default();
        stage(&mut m, ty, 1, 9, 0);
        let (sq1, tri, _) = react(&mut m);
        assert_eq!(sq1, 0x04, "type {ty}：L968B&$0C ⇒ SQ1 EnemyHit");
        assert_eq!(tri, 0, "type {ty}：不得落三音");
        assert_eq!(m.enemy(SLOT).status_raw(), 6, "status←Hurt");
        assert_eq!(m.enemy(SLOT).health(), 8, "非波束、非 miniboss ⇒ −1");
    }
}

/// L968B&$0C=$08（area0 type 6=$89）⇒ `SFX_BigEnemyHit`（TRI bit2）。
#[test]
fn force_attribs_eight_maps_to_big_enemy_hit() {
    let mut m = Manager::default();
    stage(&mut m, 6, 1, 9, 0);
    let (sq1, tri, _) = react(&mut m);
    assert_eq!(tri, 0x04, "L968B&$0C=$08 ⇒ TRI BigEnemyHit");
    assert_eq!(sq1, 0, "不得落 Sq1");
    assert_eq!(m.enemy(SLOT).health(), 8);
}

/// miniboss（specialAttribs bit6）不经 L968B，直接 `SFX_BossHit`（MULTI bit1）。
#[test]
fn miniboss_hit_requests_boss_hit_audio() {
    let mut m = Manager::default();
    stage(&mut m, 0, 1, 9, 0x40);
    let (sq1, _, multi) = react(&mut m);
    assert_eq!(multi & 0x02, 0x02, "07:CBD6 sfxMulti_BossHit");
    assert_eq!(multi & 0x04, 0, "bit2 是 SamusHit，不得置位");
    assert_eq!(sq1, 0, "miniboss 不走 L968B");
}

/// `type >= 16` 的 `L968B` 表尾读：ROM `$968B+type` 落到 `EnemyForceSpeedDelay`（`$969B`）。
/// area0 type=$18 ⇒ `$96A3 = 0x20`（`& $0C == 0` ⇒ EnemyHit 档）。
#[test]
fn force_attribs_overread_follows_rom_adjacent_table() {
    assert_eq!(
        game_data::assets::enemy_force_speed_delay(0)[8],
        0x20,
        "ROM bank01:$96A3（= $968B+$18）字节，packed 段与 ROM 逐字节一致"
    );
    let mut m = Manager::default();
    stage(&mut m, 0x18, 1, 9, 0);
    let (sq1, tri, _) = react(&mut m);
    assert_eq!(sq1, 0x04, "$968B+$18 = $96A3 = $20 ⇒ EnemyHit");
    assert_eq!(tri, 0, "0x81 & $0C == 0，不落三音");
    assert_eq!(
        m.enemy(SLOT).health(),
        8,
        "相邻表字节不改变扣血路径（非 miniboss / 非 metroid，wa=1）"
    );
}

/// `health == $FF` 且非 metroid ⇒ `SFX_Metal`（SQ1 bit5），并清 isHit / weaponAction。
#[test]
fn invulnerable_enemy_plays_metal_and_clears_flags() {
    let mut m = Manager::default();
    stage(&mut m, 0, 1, 0xFF, 0);
    let (sq1, tri, _) = react(&mut m);
    assert_eq!(sq1, 0x20, "07:CBB8 sfxSQ1_Metal");
    assert_eq!(tri, 0, "metal 不落三音");
    assert_eq!(m.enemy(SLOT).status_raw(), 2, "status 不变（无效臂只清旗）");
    assert_eq!(m.enemy(SLOT).health(), 0xFF, "hp 不变");
    assert_eq!(m.enemy(SLOT).is_hit() & 0x20, 0, "isHit 清（$F42D 径）");
    assert_eq!(m.enemy(SLOT).weapon_action(), 0, "weaponAction 清");
}

/// 真 metroid（Tourian=area3 的 type 0/1，`L977B[0]=$50` bit4）吃非导弹
/// ⇒ `SFX_MetroidHit`（TRI bit5）且**不清旗标**。
#[test]
fn metroid_ignores_non_missile_and_keeps_flags() {
    let mut m = Manager::default();
    m.set_in_area(0x13); // Tourian（区号 3）
    assert!(
        game_data::assets::enemy_facing(3)[0] & 0x10 != 0,
        "area3 L977B[0] 带 metroid 位（$50）"
    );
    stage(&mut m, 0, 1, 5, 0);
    let (_, tri, _) = react(&mut m);
    assert_eq!(tri, 0x20, "07:CBD2 sfxTri_MetroidHit");
    assert_eq!(m.enemy(SLOT).status_raw(), 2, "@ineffective 不清 status");
    assert_eq!(m.enemy(SLOT).health(), 5, "非导弹 ⇒ 无伤");
    assert_eq!(m.enemy(SLOT).is_hit() & 0x20, 0x20, "@exit 径不清 isHit");
    assert_eq!(m.enemy(SLOT).weapon_action(), 1, "wa 不清");
}

/// 冰冻（IceBeam=3、非 miniboss、非已冻）：prevStatus 存**裸 status**，data0D←$40，hp 不变、isHit 不清。
#[test]
fn ice_beam_freezes_without_touching_health() {
    let mut m = Manager::default();
    stage(&mut m, 4, 3, 5, 0);
    m.enemy(SLOT).set_prev_status(0x7F); // 旧 prevStatus 占位
    let (_, tri, _) = react(&mut m);
    assert_eq!(m.enemy(SLOT).status_raw(), 4, "status←Frozen");
    assert_eq!(m.enemy(SLOT).data0d(), 0x40, "冻计时 $40");
    assert_eq!(m.enemy(SLOT).prev_status(), 2, "prevStatus←裸 status（Active）");
    assert_eq!(m.enemy(SLOT).health(), 5, "冰冻不改 hp");
    assert_eq!(m.enemy(SLOT).is_hit() & 0x20, 0x20, "冰冻臂不清 isHit");
    assert_eq!(tri, 0, "冰冻不落三音");
}

/// 冰冻 metroid（Tourian type 0）：hp←$05 + 清该 slot 的 metroid latch 与 `MetroidOnSamus`。
#[test]
fn ice_beam_on_metroid_resets_health_and_latch() {
    let mut m = Manager::default();
    m.set_in_area(0x13); // Tourian（区号 3）
    stage(&mut m, 0, 3, 5, 0);
    m.set_metroid_latch(4, 0x80);
    m.set_metroid_on_samus(3);
    react(&mut m);
    assert_eq!(m.enemy(SLOT).status_raw(), 4, "status←Frozen");
    assert_eq!(m.enemy(SLOT).health(), 5, "hp←$05（03:95A8 径）");
    assert_eq!(m.metroid_latch(4), 0, "ClearMetroidLatch");
    assert_eq!(m.metroid_on_samus(), 0, "MetroidOnSamus←0");
}

/// miniboss 吃导弹：4 次 dec（两 dec + @damage_2 + @damage_1）⇒ hp 10→6。
#[test]
fn miniboss_missile_damage_is_four() {
    let mut m = Manager::default();
    stage(&mut m, 0, 0x0B, 10, 0x40);
    react(&mut m);
    assert_eq!(m.enemy(SLOT).health(), 6, "miniboss 导弹 −4");
    assert_eq!(m.enemy(SLOT).status_raw(), 6, "status←Hurt");
    assert_eq!(m.enemy(SLOT).special_attribs(), 0x03, "specialAttribs←$03");
}

/// `specialAttribs` bit7（$80）**不是** `EnemyReactToSamusProjectile` 的判据：asm
/// `:11145-11146 asl / bmi` 搬的是 bit6（miniboss），所以带 bit7 的敌人吃导弹照常瞬杀。
#[test]
fn special_attribs_bit7_does_not_skip_missile_instant_kill() {
    let mut m = Manager::default();
    stage(&mut m, 0, 0x0B, 5, 0x80);
    react(&mut m);
    assert_eq!(m.enemy(SLOT).status_raw(), 3, "bit7 不豁免 ⇒ ExplodeEnemy");
    assert_eq!(m.enemy(SLOT).health(), 5, "瞬杀径不扣血（ExplodeEnemy 直接返回）");
}

/// 同上但吃**波束**（wa=2）：不瞬杀，扣 2 血——锁 `y_reg = weaponAction`（bit7 不改变 Y 的来源）。
#[test]
fn special_attribs_bit7_wave_beam_decrements_two() {
    let mut m = Manager::default();
    stage(&mut m, 0, 2, 5, 0x80);
    react(&mut m);
    assert_eq!(m.enemy(SLOT).status_raw(), 6, "波束不瞬杀 ⇒ status←Hurt");
    assert_eq!(m.enemy(SLOT).health(), 3, "wa==2 ⇒ @damage_2（−2）");
}

/// `ExplodeEnemy` 的 `SkipChunkyExplosion` 判据读**入口** `Temp0A` 的快照：miniboss 吃普通束
/// 归零时，本函数已把 `specialAttribs` 改写成 `$03`，若重读内存会误走「掉落物」径（status 5）。
/// 本例用入口 `sa=$40` 锁住这一点。旧实现（重读被改写的 `$03`）下 `SkipChunkyExplosion` 成立、
/// `enemy_complete_death` 见 `prevStatus & $40` 走非 Tourian 的 RemoveEnemy ⇒ status 0，用例红。
#[test]
fn miniboss_beam_kill_uses_entry_special_attribs() {
    let mut m = Manager::default();
    stage(&mut m, 0, 0x01, 1, 0x40);
    m.set_random1(0x20); // ≥$10 ⇒ 若误走掉落物径会置 status 5
    react(&mut m);
    assert_eq!(m.enemy(SLOT).status_raw(), 3, "入口 sa=$40 ⇒ 爆炸动画（不重读改写后的 $03）");
}

/// **miniboss** 吃波束（`wa==2`）：`y_reg = type`（≠2）⇒ 只扣 1，而非波束的 2——
/// 这是 `y_reg` 唯一可观测的分支（真 metroid 的 type 0/1 与 `wa=$0B` 都不等于 2，两种取法同值）。
#[test]
fn miniboss_wave_beam_decrements_by_type() {
    let mut m = Manager::default();
    stage(&mut m, 0, 0x02, 5, 0x40);
    react(&mut m);
    assert_eq!(m.enemy(SLOT).status_raw(), 6, "miniboss 波束 ⇒ status←Hurt");
    assert_eq!(m.enemy(SLOT).health(), 4, "y_reg=type(0) ≠ 2 ⇒ 扣 1（不是 wa=2 的 2）");
}

/// metroid 吃**导弹**（`wa==$0B`）：`$F5AA` 的 `ldy Ens.0.weaponAction` 在 metroid 径被跳过，
/// Y 仍是 `L977B` 取出的 **type**（Tourian type 0 ≠ 2）⇒ 只扣 1 血，不是导弹的 4。
#[test]
fn metroid_missile_decrements_by_type_not_weapon_action() {
    let mut m = Manager::default();
    m.set_in_area(0x13); // Tourian（区号 3；L977B[0]=$50 带 metroid 位）
    stage(&mut m, 0, 0x0B, 5, 0);
    react(&mut m);
    assert_eq!(m.enemy(SLOT).status_raw(), 6, "metroid 吃导弹 ⇒ status←Hurt");
    assert_eq!(m.enemy(SLOT).health(), 4, "y_reg=type(0) ≠ 2 ⇒ 扣 1");
}

/// 普通敌吃导弹 ⇒ `ExplodeEnemy`（命中即爆，不看剩余血）。
#[test]
fn normal_enemy_missile_hit_explodes_immediately() {
    let mut m = Manager::default();
    stage(&mut m, 0, 0x0B, 5, 0);
    react(&mut m);
    assert_eq!(m.enemy(SLOT).status_raw(), 3, "导弹命中⇒爆（status 3）");
}

/// 波束（wa=2）扣 2 血。
#[test]
fn wave_beam_decrements_two() {
    let mut m = Manager::default();
    stage(&mut m, 0, 2, 3, 0);
    react(&mut m);
    assert_eq!(m.enemy(SLOT).health(), 1, "波束 −2");
}
