//! 世界推进分派：`UpdateWorld` 的逐件调用序 + 各对象更新薄壳（Uw*）+ 门过渡滚屏。
//!
//! 【2026-11-17 改名】原 `world/scroll.rs`。文件名曾承诺"滚动"，但它装的是
//! **世界推进的分派表**；相机滚动状态与行为归 `world/camera/`。
//! 判据：谁能写 `SCROLL_*`/`MAP_POS_*`——只有相机。

//!
//! 由 `frame/mainloop.rs` 原样搬出（纯搬移）。asm 根：`ScrollDoor ; 07:E1F1`、
//! `UpdateWorld` 分派、`Uw*` 各对象更新件。

use crate::frame::tick::*;
use crate::frame::Manager;
use crate::ram_map;

/// ScrollDoor（**asm 内容锚** `ScrollDoor: ; 07:E1F1`，`refs/m1disasm/SRC/prg7_engine.asm:7006`）：
///
/// DoorEntryStatus($56)：0=非门出 / 1=右滚 / 2=左滚（横） / 3=下滚 / 4=上滚（竖）。
/// 逐像素滚由 `world::camera::scroll` 执行；滚到底是什么状态由 **ScrollX/ScrollY 归 0** 判定
/// （asm `LE204: ldx ScrollX / bne Exit15`、`LE21B: ldx ScrollY / bne Exit15`）。
///
/// 【2026-11-17 修】旧形把"进度"记在 `$0026`/`$0025` 上并自增——而 `$0025` 是
/// **MMC1CTRL_ZP（MMC1 移位寄存器口）**，`$0026` 亦非滚屏计数器。那段代码既没滚屏、
/// 又往 mapper 控制口写值，是"看起来在滚门、实际在改 bank 寄存器"的典型。
pub fn scroll_door(mem: &mut Manager) {
    use crate::world::camera::scroll::{scroll_down, scroll_left, scroll_right, scroll_up};
    let d = mem.read_ram(ram_map::DOOR_ENTRY_STATUS);
    if d == 0 {
        return;
    }
    match d {
        // DoorEntryStatus=1：`jsr ScrollRight` → `jmp LE204`
        1 => {
            scroll_right(mem);
            if mem.camera().scroll_x() == 0 {
                do_one_door_scroll(mem, 5); // `ldx #$05`（出门）
            }
        }
        // DoorEntryStatus=2：`jsr ScrollLeft` → fallthrough 到 LE204 同一判据
        2 => {
            scroll_left(mem);
            if mem.camera().scroll_x() == 0 {
                do_one_door_scroll(mem, 5);
            }
        }
        3 => {
            scroll_down(mem);
            vertical_room_centered(mem);
        }
        4 => {
            scroll_up(mem);
            vertical_room_centered(mem);
        }
        _ => {} // 5+：出门序（SamusEnterDoor 面）
    }
}

/// `VerticalRoomCentered ; 07:E21B`：竖滚居中后清门名表数据，X=1（右手门）/2（左手门）。
fn vertical_room_centered(mem: &mut Manager) {
    if mem.camera().scroll_y() != 0 {
        return; // `bne Exit15`
    }
    mem.write_ram(ram_map::SCROLL_BLOCK_NT3, 0); // `stx ScrollBlockOnNameTable3`
    mem.write_ram(ram_map::SCROLL_BLOCK_NT0, 0); // `stx ScrollBlockOnNameTable0`
    let x = if mem.samus().x() & 0x80 != 0 { 1 } else { 2 }; // `lda Samus.x / bmi` 后 `inx`
    toggle_scroll_and_finish(mem, x);
}

/// `DoOneDoorScroll ; 07:E22C`：DoorDelay←$20，按 `SamusDoorData*8` 的进位与
/// `DoorScrollStatus<3` 决定是否 ToggleScroll，末了写 MirrorCntrl 与 DoorEntryStatus。
fn do_one_door_scroll(mem: &mut Manager, x: u8) {
    mem.write_ram(ram_map::DOOR_DELAY, 0x20); // `lda #$20 / sta DoorDelay`
    let data = mem.read_ram(ram_map::SAMUS_DOOR_DATA);
    let carry = data & 0xE0 != 0; // `jsr Amul8` 的进位 = A*8 溢出（A≥$20）
    if carry {
        mem.write_ram(ram_map::MIRROR_CNTRL, 0x47); // `lda #$47`（横滚镜）
        mem.write_ram(ram_map::DOOR_ENTRY_STATUS, x); // `stx DoorEntryStatus`
        return;
    }
    if mem.read_ram(ram_map::DOOR_SCROLL_STATUS) < 0x03 {
        toggle_scroll_and_finish(mem, x); // `cpy #$03 / bcc LE241`
        return;
    }
    mem.write_ram(ram_map::MIRROR_CNTRL, 0x47);
    mem.write_ram(ram_map::DOOR_ENTRY_STATUS, x);
}

/// `ToggleScroll ; 07:E252`：ScrollDir ^= $03；返回 MirrorCntrl ^ $08，随后
/// `sta MirrorCntrl / stx DoorEntryStatus`。
fn toggle_scroll_and_finish(mem: &mut Manager, x: u8) {
    let dir = mem.scroll_dir() ^ 0x03;
    mem.write_ram(ram_map::SCROLL_DIR, dir);
    let mirror = mem.read_ram(ram_map::MIRROR_CNTRL) ^ 0x08;
    mem.write_ram(ram_map::MIRROR_CNTRL, mirror);
    mem.write_ram(ram_map::DOOR_ENTRY_STATUS, x);
}

/// UpdateWorld（**asm 内容锚** `UpdateWorld: ; 07:CB29`——r26 环壳：19 件渐进端口）。
/// 件序：SpritePagePos←0/UpdateAllEnemies($F345)/UpdateSamusProjectiles($D4BF)/
/// UpdateSamus($CC0D)/AreaRoutine($95C3)/UpdateElevator($D7B3)/UpdateAllStatues($D9D4)/
/// 爆/虫/弹/瓦碰/SamusEnterDoor($8B13)/UpdateAllDoors/TileBlasts/CollisionDetection/
/// DisplayBar($E0C1)/PipeBugHoles/CheckMissileToggle/UpdateAllPowerUps($DB37)/
/// UpdateTourianItems($FDE3)/尾清 sprite RAM（$F4 填）。
pub fn update_world(mem: &mut crate::frame::Manager) {
    // 【#27 v14】SpritePagePos←0 每帧照旧：冻结窗那两拍根本不执行本函数（span 吞迭代），
    // 所以断点游标天然停在窗内值；窗后第一拍从 0 重画全页，与 emu f1100 `$5B=0x58` 一致。
    let was_loading = mem.room_load_phase != 0;
    mem.set_sprite_page_pos(0); // SpritePagePos←0
    mem.in_update_world = true;
    mem.draw_interrupted = false;
    update_all_enemies(mem); // F345（敌环——槽×6+状态 dispatch）
                             // UpdateSamusProjectiles（D4BF——随件）
    update_samus_projectiles(mem); // D4BF（弹件环——3 槽状态机）
    #[allow(unreachable_code)]
    {
        mem.load_started_this_frame = false;
        mem.in_samus_update = true; // 只在这一段允许「载房打断绘制」
        crate::samus::update_samus(mem); // UpdateSamus（CC0D——samus 域件会师）
        mem.in_samus_update = false;
        mem.load_started_this_frame = !was_loading && mem.room_load_phase != 0;
        // 【#27 v14b】若载房请求是**在 Samus 段**抬起的（`in_samus_update` 已在 scroll 里门控），
        // ROM 的 `jsr SetupRoom` 在 `RoomFinished` 之前不返回 ⇒ 本帧 Samus 之后的件序（雕像/门/
        // 区域例程/尾清）都不执行；门链/电梯链抬起的载房照跑（它们本身就靠后续 `uw_*` 推进，
        // v13 在这里一刀切才把 f486 打成 369）。
        let door_start = mem.load_started_this_frame && mem.door_entry_status() != 0;
        if mem.draw_interrupted && !door_start {
            mem.in_update_world = false;
            return;
        }
        // 【#27 v14】载房请求在 Samus 滚动调用里抬起（ROM `Scroll*`→`CheckUpdateNameTable`
        // `07:E54A`→`jsr SetupRoom` `07:EA2B`；`RoomFinished` `07:EA26` 后 rts 回调用点）。
        // **不 return**：v13 在这里截断，把 AreaRoutine/门链/尾清全部跳过，door 560/600
        // 才整屏回归（§9.9 已更正）。ROM 只做两件事不同：①本帧不再有新对象被绘制
        // （写由 `render::oam::obj_draw_frame` 的 `draw_interrupted` 守卫拦）；②尾清不做
        // （`$F4` 填是唯一把剩余槽写白的路径，emu f1097 写计数 30 = 仅 slot0-4 即证）。
        // 其余件序照跑。
        update_world_post_samus(mem);
    }
    // 正常路径必须复位：否则首帧之后该旗恒 true，后续任何帧界门链载房
    // （tick.rs scroll_door→scroll_left/right→check_update_name_table）都会被误判成
    // 「对象环中途打断」，f486 的 369px 回归即由此来（对影 seq5 定位）。
    mem.in_update_world = false;
}


/// 【#500】`UpdateWorld` 在 `UpdateSamus` 之后的件序（载房交出后续跑拍补跑）。
pub fn update_world_post_samus(mem: &mut crate::frame::Manager) {
    crate::world::statue::update_all_statues(mem); // UpdateAllStatues（D9D4 会师）
                                                   // ---- r26 dispatch 壳补齐（复核 C blocker——asm 件序 5-20 逐件！）----
    uw_area_routine(mem); // $95C3（区专径）
    uw_elevator(mem); // $D7B3
    uw_enemy_explosions(mem); // 爆族
    uw_mellows(mem); // 虫族
    uw_en_projectiles(mem); // 敌弹族
    uw_skree_projectiles(mem); // Skree 弹族（dieDelay 生命周期——goal-轮7 件）
    uw_samus_enter_door(mem); // $8B13（过门检！）
    uw_all_doors(mem); // 门链
    uw_tile_blasts(mem); // 瓦片爆/复原
    uw_collision_detection(mem); // 实体碰撞
    uw_display_bar(mem); // $E0C1（HUD 动态面！）
    uw_pipe_bug_holes(mem); // 虫洞族
    uw_check_missile_toggle(mem); // 弹切检
    uw_all_power_ups(mem); // $DB37（吃能力！）
    uw_tourian_items(mem); // $FDE3
                           // 尾清 sprite RAM（$F4 填——asm CB6A 环）
    // 【#27 v14】载房打断拍不尾清：emu f1097 只有 30 次精灵页写（=slot0-4），
    // 若照清会把 slot5..63 写 F4、窗后续写就丢旧字节。
    let mut x = if mem.draw_interrupted {
        0
    } else {
        mem.sprite_page_pos()
    };
    while x != 0 {
        mem.write_ram(0x0200 + x as u16, 0xF4);
        x = x.wrapping_add(4);
    }
    mem.in_update_world = false;
}
/// AreaRoutine（区 bank $95C3——区专径）。
///
/// `AreaRoutine_Tourian ; 03:9B25`（`prg3_tourian.asm:566-575`）件序：
/// `jsr UpdateAllCannons` → `jsr MotherBrainStatusHandler` → `jsr UpdateEndTimer` →
/// `jsr DrawEndTimerEnemy` → `jsr UpdateAllZebetites` → `jmp UpdateAllRinkaSpawners`。
/// 本卡只落 **UpdateAllZebetites**；另外四件仍是缺口（炮台/MB 态/逃逸计时/生成器），
/// 用 `DIVERGENCES` 记账（fail-loud 但不阻断主循环），待 G-3/G-5/G-6 卡接入。
pub(crate) fn uw_area_routine(mem: &mut crate::frame::Manager) {
    // 【区号口径】`InArea & $0F`：0=Brinstar、1=Norfair、**2=Kraid、3=Tourian**、4=Ridley
    // （`BankSwitchPending` 表 `07:CA30` = `02 03 05 04 06` ⇒ idx3→bank3=Tourian）。
    if crate::frame::in_area_raw(mem) & 0x0F != 3 {
        return; // 非 Tourian：其余四区 AreaRoutine 尚无专径（Brinstar 空态已实证）
    }
    // `AreaRoutine_Tourian ; 03:9B25` 件序：UpdateAllCannons → MotherBrainStatusHandler
    // → UpdateEndTimer → DrawEndTimerEnemy → UpdateAllZebetites → UpdateAllRinkaSpawners。
    // 已端口：母脑（G-5）、屏障（G-4）；炮台（G-3）/逃逸计时（G-6）/Rinka 生成器仍记账。
    crate::enemy::cannon::update_all_cannons(mem);
    crate::enemy::mother_brain::status_handler(mem);
    crate::world::end_timer::update_end_timer(mem);
    crate::world::end_timer::draw_end_timer_enemy(mem);
    crate::enemy::zebetite::update_all_zebetites(mem);
    crate::enemy::rinka::update_all_rinka_spawners(mem);
}

/// UpdateElevator（`$D7B3`）——电梯十态（`frame::elevator`；槽空 status=0 ⇒ ExitSub 恒空径）。
pub(crate) fn uw_elevator(mem: &mut crate::frame::Manager) {
    crate::world::elevator::update_elevator(mem);
}

/// UpdateAllEnemyExplosions（爆族——槽空⇒跳过）。
pub(crate) fn uw_enemy_explosions(mem: &mut crate::frame::Manager) {
    crate::enemy::framework::update_all_enemy_explosions(mem);
}

/// UpdateAllMellows（虫族）。
pub(crate) fn uw_mellows(_mem: &mut crate::frame::Manager) {}

/// UpdateAllTileBlasts（瓦片爆/复原——空态跳过）。
pub(crate) fn uw_tile_blasts(mem: &mut crate::frame::Manager) {
    crate::world::tile_blast::update_all_tile_blasts(mem);
}

/// UpdateAllEnProjectiles（敌弹族——asm UpdateWorld 07:CB29 环位 :2507；槽空 status=0 ⇒
/// UpdateEnProjectile@RTS 恒空径）。
pub(crate) fn uw_en_projectiles(mem: &mut crate::frame::Manager) {
    crate::enemy::en_projectile::update_all_en_projectiles(mem);
}

/// SamusEnterDoor（$8B13——过门检）：全径实现=physics::samus_enter_door（goal-r29），
/// 并补上 ROM 在同一次调用尾部的「竖滚已居中」续步（`areas_common.asm:1400-1412` L8B6D）。
///
/// ROM 帧内序（A 级）：`SetDoorEntryInfo(X=4)` 写完 `$57/$56/$59/$58/status` 后，
/// 若 `ScrollY==0`（房间已居中），立刻 `jsr VerticalRoomCentered($E21B)` +
/// `txa` 再进 `SamusInDoor`（`ora #$80`）⇒ `$56` 由 `$84` 覆写成 `1|$80`/`2|$80`，
/// 且 `ScrollDir ^= 3`、门名表块清零。Rust 的 `samus_enter_door` 只做了前半，
/// 结果 `$56=$84` 让 `ScrollDoor` 走 `scroll_up`——相机朝错误方向查地图格（#154）。
///
/// 拆分位置只在函数边界：`physics::samus_enter_door` 保持「写方向码」这一原子的原样，
/// 本包装按 ROM 同帧同序补续步，净状态与 ROM 等价（见 `world/tests.rs` 三条 `vertical_door_*`）。
pub(crate) fn uw_samus_enter_door(mem: &mut crate::frame::Manager) {
    let before = mem.door_entry_status();
    crate::samus::physics::samus_enter_door(mem);
    let after = mem.door_entry_status();
    // 只在「本次真的进了门」且「方向码=4（竖滚上/居中）」且「房间已居中」时续步；
    // 已进门（before!=0）或方向码 1..3 都不走 L8B6D。
    if before == 0 && after & 0x80 != 0 && after & 0x7F == 4 && mem.camera().scroll_y() == 0 {
        vertical_room_centered(mem);
        // `VerticalRoomCentered` 尾部写 `$56=x`（1/2），ROM 紧接着 `txa` 进 `SamusInDoor`
        // 再 `ora #$80`，所以最终值要带 bit7；x 的判据与函数内一致（Samus.x bit7）。
        let x = if mem.samus().x() & 0x80 != 0 { 1 } else { 2 };
        mem.set_door_entry_status(x | 0x80);
    }
}

/// UpdateAllDoors（$8B79——`jsr` 点 prg7_engine.asm:2510，件序在 SamusEnterDoor 与
/// UpdateAllTileBlasts 之间；实件在 `crate::world::room_draw::update_all_doors`）。
/// 2026-11-14 更正：本函数曾是空壳（`{}`），导致门链实现齐备却从未接线——
/// A 方案把输入窗移出开场演出后，`case-002` 立即暴露（emu 门 status 2/anim $31
/// vs rust 永停 status 1 全零）。空壳期所有门单测仍绿，因为没有一条链路走到 `jsr` 点。
pub(crate) fn uw_all_doors(mem: &mut crate::frame::Manager) {
    crate::world::room_draw::update_all_doors(mem);
}

/// UpdateAllPipeBugHoles（虫洞族——空态跳过）。
pub(crate) fn uw_pipe_bug_holes(mem: &mut crate::frame::Manager) {
    crate::enemy::pipe_bug_hole::update_all_pipe_bug_holes(mem);
}

/// CheckMissileToggle（弹切检——A/SELECT 切换面）。
pub(crate) fn uw_check_missile_toggle(_mem: &mut crate::frame::Manager) {}

/// UpdateAllPowerUps（$DB37——吃能力！槽环+埋实心块判+拾取碰撞+授予）。
/// 【能力移植（2026-10-31）】全链端口（pickup::spawn——ScanForItems 上图/DB37 显示/
/// DC7F 触碰/DB2F 授予/EE4A 唯一物史）——sc-item-pickup 流程件。
pub fn uw_all_power_ups(mem: &mut crate::frame::Manager) {
    if let Some(item) = crate::pickup::spawn::update_all_power_ups(mem) {
        // 拾取音乐/延迟（CBF9 PowerUpMusic——请求位 |=$40，声包随件记账）
        crate::frame::DIVERGENCES.with(|d| d.borrow_mut().push(0x0CBF9));
        // `PowerUpMusic ;07:CBF9`: `lda #sfxMulti_PowerUp($40)` → `$0684 |= $40`。
        mem.or_sfx_multi_init(0x40);
        let _ = item;
    }
}

/// UpdateTourianItems（$FDE3——Tourian 专件）。
pub(crate) fn uw_tourian_items(mem: &mut crate::frame::Manager) {
    crate::enemy::zebetite::update_tourian_items(mem);
}

#[cfg(test)]
mod tests_scroll_door {
    use super::*;

    /// `LE204: ldx ScrollX / bne Exit15` —— 归 0 才算滚完，且置 DoorDelay=$20、DoorEntryStatus=5。
    #[test]
    fn horizontal_door_scroll_finishes_at_scroll_x_zero() {
        let mut m = Manager::default();
        m.write_ram(ram_map::DOOR_ENTRY_STATUS, 1);
        m.camera().set_scroll_x(0);
        scroll_door(&mut m);
        assert_eq!(m.read_ram(ram_map::DOOR_ENTRY_STATUS), 5);
        assert_eq!(m.read_ram(ram_map::DOOR_DELAY), 0x20);
    }

    /// 未归 0 时不结束（继续逐像素滚）。
    #[test]
    fn horizontal_door_scroll_continues_when_not_centered() {
        let mut m = Manager::default();
        m.write_ram(ram_map::DOOR_ENTRY_STATUS, 1);
        m.camera().set_scroll_x(0x40);
        scroll_door(&mut m);
        assert_eq!(m.read_ram(ram_map::DOOR_ENTRY_STATUS), 1); // 未结束
    }

    /// `VerticalRoomCentered`：ScrollY 归 0 后清两个 name-table 区块标记。
    #[test]
    fn vertical_door_centering_clears_nt_block_flags() {
        let mut m = Manager::default();
        m.write_ram(ram_map::DOOR_ENTRY_STATUS, 3);
        m.camera().set_scroll_y(0);
        m.write_ram(ram_map::SCROLL_BLOCK_NT3, 0x33);
        m.write_ram(ram_map::SCROLL_BLOCK_NT0, 0x33);
        // 直接测 `VerticalRoomCentered`（`scroll_door` 会先滚一像素，ScrollY 已非 0）
        vertical_room_centered(&mut m);
        assert_eq!(m.read_ram(ram_map::SCROLL_BLOCK_NT3), 0);
        assert_eq!(m.read_ram(ram_map::SCROLL_BLOCK_NT0), 0);
    }

    /// 回归：旧实现往 `$0025`（MMC1CTRL_ZP，mapper 移位寄存器口）与 `$0026` 写"进度"。
    #[test]
    fn door_scroll_never_touches_mmc1_control_port() {
        let mut m = Manager::default();
        m.write_ram(ram_map::DOOR_ENTRY_STATUS, 1);
        m.camera().set_scroll_x(0);
        let before_25 = m.read_ram(0x0025);
        let before_26 = m.read_ram(0x0026);
        scroll_door(&mut m);
        assert_eq!(m.read_ram(0x0025), before_25);
        assert_eq!(m.read_ram(0x0026), before_26);
    }

    /// DoorEntryStatus=0（不在门里）⇒ 完全 no-op。
    #[test]
    fn no_door_entry_is_noop() {
        let mut m = Manager::default();
        scroll_door(&mut m);
        assert_eq!(m.read_ram(ram_map::DOOR_ENTRY_STATUS), 0);
        assert_eq!(m.read_ram(ram_map::DOOR_DELAY), 0);
    }

    /// `in_update_world` 必须在正常返回后复位：它若复用旧值，帧界门链载房
    /// （`tick.rs` scroll_door → scroll_left/right → check_update_name_table）会被
    /// 误判成「对象环中途打断」（#24 对影 seq5 定位的 f486 回归来源）。
    #[test]
    fn in_update_world_is_cleared_after_normal_return() {
        let mut m = crate::frame::Manager::default();
        m.in_update_world = true; // 模拟上一拍遗留的旧值
        update_world(&mut m);
        assert!(!m.in_update_world, "正常返回后 in_update_world 必须为 false");
    }
}

/// 【#247】可暂停的 UpdateWorld 分段游标（#246 设计 §2 的落地面）。
///
/// 只描述「一个迭代的 UpdateWorld 进到哪个阶段」，不含 FC（FC 仍由 frame 层管）。
/// 分段单位取 asm 件序（`: 07:CB29` 19 件）的自然边界：
/// - `Enemies`：SpritePagePos←0 + UpdateAllEnemies（`07:F345`）——`F3AA` 的 30fps
///   标位翻转在这里读 FC，房载窗口跨帧推进时它必须在 FC 冻结值上完成；
/// - `Projectiles`：UpdateSamusProjectiles（`07:D4BF`）；
/// - `Samus`：UpdateSamus（`07:CC0D`）——载房请求常在此段抬起；
/// - `Remainder`：雕像/区域/电梯/门/碰撞/HUD/尾清余件（`uw_*` 串）。
///
/// 本类型供 `frame/` 侧持有（`Manager.world_ckpt`）；本卡未接线到 tick/engine
/// （接线会改变 f466/f484 的 FC 相位，见 `docs/findings/tas-round23.md`）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum WorldPhase {
    #[default]
    Enemies,
    Projectiles,
    Samus,
    Remainder,
    Done,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct WorldCheckpoint {
    pub phase: WorldPhase,
}

/// 推进一个阶段（每次调用只跑当前阶段，随后 `phase` 前进）。返回是否整轮完成。
pub fn update_world_phased(mem: &mut crate::frame::Manager, ckpt: &mut WorldCheckpoint) -> bool {
    match ckpt.phase {
        WorldPhase::Enemies => {
            mem.set_sprite_page_pos(0);
            mem.in_update_world = true;
            mem.draw_interrupted = false;
            update_all_enemies(mem);
            ckpt.phase = WorldPhase::Projectiles;
            false
        }
        WorldPhase::Projectiles => {
            update_samus_projectiles(mem);
            ckpt.phase = WorldPhase::Samus;
            false
        }
        WorldPhase::Samus => {
            crate::samus::update_samus(mem);
            ckpt.phase = WorldPhase::Remainder;
            false
        }
        WorldPhase::Remainder => {
            uw_area_routine(mem);
            uw_elevator(mem);
            uw_enemy_explosions(mem);
            uw_mellows(mem);
            uw_en_projectiles(mem);
            uw_skree_projectiles(mem);
            uw_samus_enter_door(mem);
            uw_all_doors(mem);
            uw_tile_blasts(mem);
            uw_collision_detection(mem);
            uw_display_bar(mem);
            uw_pipe_bug_holes(mem);
            uw_check_missile_toggle(mem);
            uw_all_power_ups(mem);
            uw_tourian_items(mem);
            mem.in_update_world = false;
            ckpt.phase = WorldPhase::Done;
            true
        }
        WorldPhase::Done => true,
    }
}

/// 【#488】可恢复迭代阶段的逐步执行器（按 #486 动作集）。
///
/// 与 `update_world_phased` 的区别：后者以「件序阶段」为单位，每次调用推进一个阶段；
/// 本类型以「一拍」为单位，把 19 件映射到 ROM 的四拍动作集：
/// - `Complete`：完整迭代（f482/f486 形态；= 现有 `update_world`）；
/// - `Prefix`：一拍内跑完 Enemies+Projectiles+Samus，不跑 Remainder（f483 形态）；
/// - `Empty`：一拍什么都不跑（f484 形态，ROM 在 `UpdateSamus` 内跨帧）；
/// - `Suffix`：只跑 Remainder 并在末尾完成迭代（f485 形态）。
///
/// 本卡只落类型与单测，**未接线到 `frame/engine.rs`**：迭代结束点/`FrameCount`
/// 收口在 frame 层 span 路径，接线会移动多组金值，见 `docs/findings/tas-round38.md`。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum WorldIterStage {
    #[default]
    Idle,
    /// 一拍内完整迭代（等价 `update_world`，供阶段机复位/完整拍使用）。
    Complete,
    /// 只跑前缀（Enemies→Projectiles→Samus），不跑 Remainder、不收 `in_update_world`。
    Prefix,
    /// 空拍：ROM 在 `UpdateSamus` 内跨帧，本拍无世界动作。
    Empty,
    /// 只跑 Remainder（`$95C3` 起 8 件 + 尾清），并复位 `in_update_world`。
    Suffix,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct WorldIterStageState {
    pub stage: WorldIterStage,
    ckpt: WorldCheckpoint,
}

impl WorldIterStageState {
    /// 进入前缀拍：从头开始一段新迭代（与 `Complete` 后的下一轮一致）。
    pub fn begin_prefix(&mut self) {
        self.ckpt = WorldCheckpoint::default();
        self.stage = WorldIterStage::Prefix;
    }

    /// 跑当前 stage 的一拍。返回该 stage 是否使一个迭代完成
    /// （`Complete`/`Suffix` 为 true；`Prefix`/`Empty` 为 false）。
    /// `Idle` 不做任何事，返回 false。
    pub fn step(&mut self, mem: &mut crate::frame::Manager) -> bool {
        match self.stage {
            WorldIterStage::Idle => false,
            WorldIterStage::Complete => {
                update_world(mem);
                self.stage = WorldIterStage::Idle;
                true
            }
            WorldIterStage::Prefix => {
                while self.ckpt.phase != WorldPhase::Remainder
                    && self.ckpt.phase != WorldPhase::Done
                {
                    update_world_phased(mem, &mut self.ckpt);
                }
                self.stage = WorldIterStage::Empty;
                false
            }
            WorldIterStage::Empty => {
                // ROM：`UpdateSamus` 跨帧，本拍只有 NMI/音效。
                self.stage = WorldIterStage::Suffix;
                false
            }
            WorldIterStage::Suffix => {
                let done = update_world_phased(mem, &mut self.ckpt);
                self.stage = WorldIterStage::Idle;
                done
            }
        }
    }
}

#[cfg(test)]
mod world_ckpt_tests {
    use super::*;

    #[test]
    fn phased_world_runs_enemy_ring_once_and_reaches_done() {
        let mut m = crate::frame::Manager::default();
        let mut ck = WorldCheckpoint::default();
        crate::frame::rom_trace::enable();
        let mut f345 = 0u32;
        let mut f3aa = 0u32;
        let mut phases = 0;
        while !update_world_phased(&mut m, &mut ck) {
            phases += 1;
            assert!(phases < 8, "阶段机不得死循环");
            if ck.phase == WorldPhase::Projectiles {
                // Enemies 阶段已完成：整个敌环结束才进入 Projectiles
                let t = crate::frame::rom_trace::take();
                f345 += t.f345;
                f3aa += t.f3aa;
                assert_eq!(f345, 1, "UpdateAllEnemies 每轮恰一次（F345）");
                assert_eq!(f3aa, 6, "F3AA 每槽一次（6 槽）");
            }
        }
        assert_eq!(ck.phase, WorldPhase::Done);
        assert!(phases >= 3, "真分段（Enemies→Projectiles→Samus→Remainder）");
    }
}

#[cfg(test)]
mod world_iter_stage_tests {
    use super::*;

    #[test]
    fn complete_stage_runs_full_iteration_and_finishes() {
        let mut m = crate::frame::Manager::default();
        let mut st = WorldIterStageState::default();
        st.stage = WorldIterStage::Complete;
        crate::frame::rom_trace::enable();
        let done = st.step(&mut m);
        let t = crate::frame::rom_trace::take();
        assert!(done, "Complete 拍必须完成一个迭代");
        assert_eq!(t.f345, 1, "Complete：F345 一次");
        assert_eq!(t.f351, 6, "Complete：F351 六槽");
        assert_eq!(st.stage, WorldIterStage::Idle);
        assert!(!m.in_update_world, "完整迭代后 in_update_world 复位");
    }

    #[test]
    fn prefix_empty_suffix_matches_486_action_set() {
        let mut m = crate::frame::Manager::default();
        let mut st = WorldIterStageState::default();
        crate::frame::rom_trace::enable();
        st.begin_prefix();
        // f483 形态：前缀（Enemies+Projectiles+Samus），不跑 Remainder
        assert!(!st.step(&mut m));
        let t = crate::frame::rom_trace::take();
        assert_eq!(t.f345, 1, "前缀：F345 一次");
        assert_eq!(t.f351, 6, "前缀：F351 六槽");
        assert!(m.in_update_world, "前缀后迭代未完成：in_update_world 保持置位");
        assert_eq!(st.stage, WorldIterStage::Empty);

        // f484 形态：空拍，无世界动作
        assert!(!st.step(&mut m));
        let t = crate::frame::rom_trace::take();
        assert_eq!((t.f345, t.f351, t.f3aa, t.f37f), (0, 0, 0, 0), "空拍无世界件");

        // f485 形态：后缀（Remainder），并完成迭代
        assert!(st.step(&mut m), "后缀拍完成迭代");
        let t = crate::frame::rom_trace::take();
        assert_eq!((t.f345, t.f351), (0, 0), "后缀拍不重跑前缀");
        assert!(!m.in_update_world, "后缀完成：in_update_world 复位");
        assert_eq!(st.stage, WorldIterStage::Idle);
    }

    #[test]
    fn empty_stage_is_noop() {
        let mut m = crate::frame::Manager::default();
        let mut st = WorldIterStageState::default();
        st.stage = WorldIterStage::Empty;
        crate::frame::rom_trace::enable();
        assert!(!st.step(&mut m));
        let t = crate::frame::rom_trace::take();
        assert_eq!((t.f345, t.f351, t.f3aa, t.f37f), (0, 0, 0, 0));
    }
}
