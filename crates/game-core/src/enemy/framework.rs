//! 敌人框架：七态处理器与 AI 派发（原 `behaviour.rs` 语义分层，纯搬移）。
//!
//! asm 根：`UpdateEnemy_*` 07:F3BE..F57D；`UpdateEnemyCommon` 三入口 07:F410。

use crate::enemy::anim_tick::update_explosion_anim;
use crate::enemy::crawler::crawler_ai;
use crate::enemy::motion::*;
use crate::enemy::prep::*;
use crate::enemy::sidehopper::{ripper_i_ai, ripper_ii_ai, sidehopper_ai};
use crate::enemy::skree::skree_ai;
use crate::enemy::state::{slot_of, EnemyStatus};
use crate::frame::tick::*;
use crate::render::enemy_sprite::{draw_enemy, draw_explosion};

/// `sfxSQ1_OutOfPipe`（`constants.asm:172` 族）——`SFX_OutOfPipe ; 07:CBA4` 的 `lda #$08`。
const SFX_SQ1_OUT_OF_PIPE: u8 = 0x08;

/// UpdateEnemy_Resting_UpdateEnData1F（**asm 内容锚** `: 07:F676`——r26）：
/// L977B 条目×2→再 asl×3→and #$C0→data1F（**bit2-3→bit6-7**）。
pub(crate) fn update_en_data1f(mem: &mut crate::frame::Manager, x: u8) {
    let v = load_table_at_977b(mem, x);
    let v = v.wrapping_shl(3); // asl×3（含载器 ×2=条目×16）
    mem.enemy(slot_of(x)).set_data1f(v & 0xC0); // EnsExtra.data1F
}

/// UpdateEnemy_Resting_TryBecomingActive（**asm 内容锚** `: 07:F7BA`——r26）：
/// dec delay 非零⇒RTS；归零：data05 bit3=0⇒inc 退回；=1⇒(PipeBug type7⇒SFX)+
/// status inc→Active+InitEnActiveAnimIndex。
pub(crate) fn try_becoming_active(mem: &mut crate::frame::Manager, x: u8) {
    // 【goal-r16 修】delay 偏移 +7→+9（ROM F7BA `DE 09 04`=dec $0409——Ens.delay=+9；
    // 旧 +7=movementInstrIndex⇒delay 永不归零⇒敌人恒 Resting 不激活）。data0A(+10)=朝向。
    // 【2026-10-31 原地写修】asm `dec Ens.0.delay`（F7BA `DE 09 04`）=**原地写**：
    // dec 结果先落内存（激活径 delay=0——emu f798 实录 delay=00；旧形激活径不写回⇒
    // delay 恒 1 残留）；bit3=0 径 `inc` 退回=写回原值。
    let d = mem.enemy(slot_of(x)).delay(); // Ens.delay（ROM F7BA 实测 $0409）
    mem.enemy(slot_of(x)).set_delay(d.wrapping_sub(1)); // dec 原地（asm DE 09 04）
    if d.wrapping_sub(1) != 0 {
        return;
    }
    let d5 = mem.enemy(slot_of(x)).data05();
    if d5 & 0x08 == 0 {
        mem.enemy(slot_of(x)).set_delay(d); // inc 退回（asm F7C6 `EE 09 04`——undo）
        return;
    }
    // @becomeActive
    let t = mem.enemy(slot_of(x)).enemy_type();
    if t == 7 {
        // asm `SFX_OutOfPipe ; 07:CBA4`：`lda #sfxSQ1_OutOfPipe($08)`;
        // `ldx #(SFXSQ1InitFlags - SFXNoiseInitFlags = 1)`; `jmp SetSoundInitFlag`
        // ⇒ `ora SFXSQ1InitFlags,x / sta`（`:2664-2667` 逐字）。
        mem.or_sfx_sq1_init(SFX_SQ1_OUT_OF_PIPE);
        // asm 在 `jsr SFX_OutOfPipe` 后 `ldx PageIndex` 复原槽索引（子程序用 X）。
    }
    {
        mem.enemy(slot_of(x)).inc_status(); // status→Active（asm `inc`，非枚举映射）
                                            // 【goal-轮14 激活帧直证】status→Active 写点（首动 1 帧差源）。
        init_en_active_anim_index(mem, x); // F699（Active 动画初始化）
                                           // 【goal-轮28 激活 RNG 播种】（asm :11436-11450 逐字）：movementIndex←
                                           // EnemyMovementChoices[(FC^RNG1)&bitflag +1]——**激活时 RNG 选播**（旧形
                                           // load_enemy 固定表=偏离）。Zoomer（type5）choice=单支（bitflag=0）⇒恒 0 ✓；
                                           // Skree（type4）choice=7 单支 ✓——首房双敌型播种等价（多支敌型随件）。
                                           // 【asm 07:F7E0-07:F84B 逐字，按区表】movementIndex 播种：
                                           //   ldy type ; lda EnemyMovementChoiceOffset,y      ← 每区 16 项偏移表
                                           //   clc adc #<EnemyMovementChoices ; → Temp00          ← 指针 = 表基 + 偏移
                                           //   lda FrameCount ; eor RandomNumber1 ; and (Temp00),y ← 掩码=记录首字节（可能值数-1）
                                           //   tay ; iny ; lda (Temp00),y → movementIndex
                                           // 旧形把「Brinstar 七型」硬编码成 match + 恒 `&0x01` 掩码，等于**替 ROM 猜表**；
                                           // 现改为真读 `area.{x}.en_aux` 的两张按区表。
        let fc = mem.frame_count();
        let rng1 = mem.random1();
        let area = crate::frame::cur_area(mem);
        let ti = (t as usize) & 0x0F;
        let base = game_data::assets::enemy_movement_choice_offset(area)[ti] as usize;
        let tbl = game_data::assets::enemy_movement_choices(area);
        let mask = tbl[base]; // 记录首字节 = 可能值数-1
        let pick = (fc ^ rng1) & mask;
        let slot = base + 1 + pick as usize;
        let mov_idx = match tbl.get(slot) {
            Some(v) => *v,
            None => {
                // 原版此处读表外 ROM（Tourian 的 Rinka 偏移即落在表尾），行为不可从包内复现
                crate::frame::DIVERGENCES.with(|d| d.borrow_mut().push(0x97D1));
                0
            }
        };
        mem.enemy(slot_of(x)).set_movement_index(mov_idx); // Ens.movementIndex（$0408）

        // 【asm 07:F81A-07:F839】`jsr LoadTableAt977B`（= L977B[type]<<1）：bit7 置位
        // ⇒ 该敌型走「加速度+速度+子像素」模型 ⇒ 按 movementIndex 从四张表初始化，
        // 再按朝向翻转符号。四表在 ROM 里连续（accelY/accelX/speedY/speedX 各 20 B），
        // asm 各自 base+y 查表（y 越界即读进下一张表）——故这里用同一 80 B 窗按 base 索引。
        if game_data::assets::enemy_facing(area)[ti] & 0x40 != 0 {
            mem.enemy(slot_of(x)).set_data06(0); // Ens.speedSubPixelY（$0406）
            mem.enemy(slot_of(x)).set_speed_subpixel_x(0); // Ens.speedSubPixelX（$0407）
            let w = game_data::assets::en_accel_speed_window(area);
            let mi = mov_idx as usize;
            let load = |off: usize| -> u8 {
                match w.get(off + mi) {
                    Some(v) => *v,
                    None => {
                        crate::frame::DIVERGENCES.with(|d| d.borrow_mut().push(0x972B));
                        0
                    }
                }
            };
            mem.enemy(slot_of(x)).set_accel_y(load(0) as i8); // EnsExtra.accelY（$6AFE）
            mem.enemy(slot_of(x)).set_accel_x(load(20) as i8); // EnsExtra.accelX（$6AFF）
            mem.enemy(slot_of(x)).set_speed_y(load(40) as i8); // Ens.speedY（$0402）
            mem.enemy(slot_of(x)).set_speed_x(load(60) as i8); // Ens.speedX（$0403）
                                                               // 朝向：data05 bit7=0 ⇒ 水平（bit0=1 表示朝左，需翻 X）；
                                                               //       bit7=1 ⇒ 垂直（bit2=1 表示朝下，需翻 Y）。asm 07:F832。
            let d5b = mem.enemy(slot_of(x)).data05();
            let bank = crate::frame::area_bank(area);
            let no_flip = game_data::assets::rom_table_968b(bank as usize, t) & 0x20 != 0;
            if d5b & 0x80 == 0 {
                if d5b & 0x01 != 0 && !no_flip {
                    // EnemyIfMoveFailedHorizontal_Bounce@flipSpeedAndAccel（$81D1）
                    let a = mem.enemy(slot_of(x)).accel_x();
                    mem.enemy(slot_of(x)).set_accel_x(a.wrapping_neg()); // TwosComplement
                    let sp = mem.enemy(slot_of(x)).speed_x();
                    mem.enemy(slot_of(x)).set_speed_x(sp.wrapping_neg());
                    let sub = mem.enemy(slot_of(x)).speed_subpixel_x();
                    mem.enemy(slot_of(x)).set_speed_subpixel_x(sub.wrapping_neg());
                }
            } else if d5b & 0x04 != 0 && !no_flip {
                // EnemyIfMoveFailedVertical_Bounce@flipSpeedAndAccel（$8206）
                let a = mem.enemy(slot_of(x)).accel_y();
                mem.enemy(slot_of(x)).set_accel_y(a.wrapping_neg());
                let sp = mem.enemy(slot_of(x)).speed_y();
                mem.enemy(slot_of(x)).set_speed_y(sp.wrapping_neg());
                let sub = mem.enemy(slot_of(x)).data06();
                mem.enemy(slot_of(x)).set_data06(sub.wrapping_neg());
            }
        }
        // 【asm 07:F839】`lda #~$20 ; jmp AndEnData05` ⇒ 清 data05 bit5（解除休止标记）。
        let d5c = mem.enemy(slot_of(x)).data05();
        mem.enemy(slot_of(x)).set_data05(d5c & 0xDF);
    }
}

/// InitEnActiveAnimIndex（**asm 内容锚** `: 07:F699`——r26）：ENEMY_ACTIVE_ANIM[y]
/// →resetAnimIndex/animIndex；InitOffset 非零⇒animIndex 递减该值。
pub(crate) fn init_en_active_anim_index(mem: &mut crate::frame::Manager, x: u8) {
    use crate::enemy::anim_idx::AnimIdx;
    let y = enemy_type_times2_plus_facing(mem, x);
    let area = crate::frame::cur_area(mem);
    let idx = AnimIdx::at(area, game_data::assets::enemy_active_anim(area)[y as usize & 0x1F]);
    if idx.off() != mem.enemy(slot_of(x)).reset_anim_index() {
        mem.enemy(slot_of(x)).set_reset_anim_index(idx.off()); // resetAnimIndex
        mem.enemy(slot_of(x)).set_anim_index(idx.off()); // animIndex
        mem.enemy(slot_of(x)).set_anim_delay(0);
        let t = mem.enemy(slot_of(x)).enemy_type() as usize & 0x0F;
        let off = game_data::assets::enemy_active_anim_init_offset(area)[t] & 0x7F;
        // InitOffset 递减只在**本区**内（`AnimIdx` 不换区）
        mem.enemy(slot_of(x)).set_anim_index(idx.back_within_area(off).off());
    }
}

/// `InitEnActiveAnimIndex_NoInitOffset`（**asm 内容锚** `07:FBCA`，multiviola 用）：
/// 与 F699 同径但**不做** InitOffset 递减——resetAnimIndex/animIndex 都直接置
/// `EnemyActiveAnimIndex[y]`，animDelay 清零（`SetEnAnimIndex 07:F690` + `ClearEnAnimDelay`）。
pub(crate) fn init_en_active_anim_index_no_init_offset(mem: &mut crate::frame::Manager, x: u8) {
    use crate::enemy::anim_idx::AnimIdx;
    let y = enemy_type_times2_plus_facing(mem, x);
    let area = crate::frame::cur_area(mem);
    let idx = AnimIdx::at(area, game_data::assets::enemy_active_anim(area)[y as usize & 0x1F]);
    if idx.off() != mem.enemy(slot_of(x)).reset_anim_index() {
        mem.enemy(slot_of(x)).set_reset_anim_index(idx.off());
        mem.enemy(slot_of(x)).set_anim_index(idx.off());
        mem.enemy(slot_of(x)).set_anim_delay(0);
    }
}

/// `LoadTableAt977B ; $80B0` 的 **bit4**（原字节 `0x10`）——该例程返回 `值<<1`，
/// 调用方用 `and #$20` 判 Metroid；`refs/m1disasm/SRC/areas_common.asm:184` 为体。
/// `lda $968B,Y`（Y=`type` 全 8 位）的**表尾读**复刻：L968B 只有 16 项，紧随其后的是
/// `EnemyForceSpeedDelay`（`$969B`，64 项，packed 同序）⇒ `type >= 16` 时原版读到的是
/// 相邻表的 `type-16` 字节，不是 0。`type` 由 `GetEnemyType ; 07:EB28` 写为 `etype & $3F`，
/// 可达 16..63，全落在 `$969B..$96EA` 这段窗口内（64 项够覆盖）。
fn force_attribs_byte(area: u8, etype: u8) -> u8 {
    if let Some(v) = game_data::assets::enemy_force_attribs(area).get(etype as usize) {
        return *v;
    }
    game_data::assets::enemy_force_speed_delay(area)
        .get(etype as usize - 16)
        .copied()
        .unwrap_or(0)
}

fn enemy_is_metroid(mem: &crate::frame::Manager, etype: u8) -> bool {
    game_data::assets::enemy_facing(crate::frame::cur_area(mem))
        .get((etype & 0x3F) as usize)
        .copied()
        .unwrap_or(0)
        & 0x10
        != 0
}

/// EnemyReactToSamusProjectile（**asm 内容锚** `: 07:F536`）：isHit(+4) bit5=0⇒RTS；
/// 中弹径分两支——`$F54D` 冰冻（IceBeam）与 `$F579` 伤害族（SFX 选择 `$F583`、
/// prevStatus 记账 `$F5BA`、瞬杀 `$F5C4`、扣血 `$F5EF`）。
///
/// 寄存器语义（`refs/m1disasm/SRC/prg7_engine.asm:11033-11210`）：
/// - `Temp0A = specialAttribs`（bit6 = miniboss；本函数**没有** bit7/tough 判据）；`Y` 在
///   `@sfx_common` 的 `jsr LoadTableAt977B` 后被置成 **type**，只有「非 miniboss 且非 metroid」径
///   才在 :11152 用 `ldy Ens.0.weaponAction,x` 覆盖成 weaponAction ⇒ 扣血段 `cpy #wa_WaveBeam`
///   对 miniboss / metroid 比的是 **type**（原版 quirk）。
/// - 全程**不清** `isHit/weaponAction`：清旗在 `UpdateEnemyCommon@clearIsHitFlags ; 07:F42D`，
///   每帧尾件执行（`update_enemy_common_no_move_no_anim`），只有 `@ineffective` 提前清。
pub(crate) fn enemy_react_to_projectile(mem: &mut crate::frame::Manager, x: u8) {
    let px = x as u16;
    if mem.enemy(slot_of(px as u8)).is_hit() & 0x20 == 0 {
        return; // 非被弹⇒RTS
    }
    let sa = mem.enemy(slot_of(px as u8)).special_attribs(); // specialAttribs（Temp0A）
                                                             // bit6（`bit Temp0A`（`07:F580 = 24 0A`）后 `bvc @endIf_A`（`F582 = 50 05`）；
                                                             // :11145-11146 `asl / bmi` 搬的也是这一位）。
                                                             // 注：asm 的 `asl` 作用在 `(status|prevStatus)|Temp0A` 上，这里只看入口 sa——可达状态等价：
                                                             // 冻结要求 `!miniboss`（:11052）且 `FreezeEnemyAndRememberPrevStatus` 存的是**裸 status**
                                                             // （无 bit6），受伤/冻结径把 specialAttribs 只改写成 `$0A`/`$03`，故 bit6 只可能来自入口 sa。
    let miniboss = sa & 0x40 != 0;
    // `ens_extra_type()` 是 `type` 字节全 8 位：L968B/L977B 都以它作索引（`0x3F` 只用于
    // 64 项 L977B 的取表，与 L968B 的取值互不影响）。
    let etype = mem.enemy(slot_of(px as u8)).enemy_type();
    let metroid = enemy_is_metroid(mem, etype);
    let wa = mem.enemy(slot_of(px as u8)).weapon_action(); // weaponAction=+0x0E
    let st = mem.enemy(slot_of(x)).status_raw(); // EnsExtra.status
                                                 // ---- 冰冻臂（$F54D-$F56B）：IceBeam(3)、非 miniboss、非已冻 ----
    if wa == 3 && !miniboss && st != 4 {
        // `jsr FreezeEnemyAndRememberPrevStatus ; 07:F515`：A=status（`cmp #Frozen` 的载入）
        // ⇒ `sta Ens.0.prevStatus,x` —— 存**裸 status**，不带 specialAttribs 高位。
        mem.enemy(slot_of(px as u8)).set_prev_status(st);
        mem.enemy(slot_of(x)).set_status(EnemyStatus::Frozen);
        mem.enemy(slot_of(px as u8)).set_data0d(0x40); // 冻计时 512 帧
        if !metroid {
            return; // 非 metroid ⇒ `beq @RTS`（isHit 不在此清）
        }
        mem.enemy(slot_of(px as u8)).set_health(0x05); // metroid ⇒ HP←$05
                                                       // `jmp GotoClearCurrentMetroidLatchAndMetroidOnSamus ; 03:95A8` →
                                                       // `txa / jsr Adiv16_ / tay / jsr ClearMetroidLatch / sta MetroidOnSamus`
        mem.set_metroid_latch((px >> 4) as u8, 0);
        mem.set_metroid_on_samus(0);
        return;
    }
    // ---- HP==$FF ⇒ @ineffective（$F56C）----
    let hp = mem.enemy(slot_of(px as u8)).health();
    if hp == 0xFF {
        if metroid {
            // `EnemyReactToSamusProjectile_MetroidIneffective ; 07:F530`：
            // `jsr SFX_MetroidHit($CBD2)` + `jmp ExplodeEnemy@exit`（= `ldx PageIndex; rts`）
            mem.or_sfx_tri_init(0x20); // sfxTri_MetroidHit
            return;
        }
        mem.or_sfx_sq1_init(0x20); // `SFX_Metal ; 07:CBB8`（sfxSQ1_Metal）
        mem.enemy(slot_of(px as u8)).set_is_hit(0); // `jmp UpdateEnemyCommon@clearIsHitFlags`
        mem.enemy(slot_of(px as u8)).set_weapon_action(0);
        return;
    }
    // ---- 受伤 SFX 选择（$F583-$F5A7）----
    if miniboss {
        mem.or_sfx_multi_init(0x02); // `SFX_BossHit ; 07:CBD6`（sfxMulti_BossHit）
    } else {
        // `jsr ReadTableAt968B / and #$0C`：L968B = `EnemyForceAttribs`（assets 索引 4，16 项）。
        let attr = force_attribs_byte(crate::frame::cur_area(mem), etype) & 0x0C;
        match attr {
            0x04 => mem.or_sfx_sq1_init(0x04), // @sfx_2 `SFX_EnemyHit ; 07:CBB0`
            0x08 => mem.or_sfx_tri_init(0x04), // @sfx_3 `SFX_BigEnemyHit ; 07:CBCE`
            0x0C => mem.or_sfx_tri_init(0x20), // `SFX_MetroidHit ; 07:CBD2`
            // `beq @sfx_1`：L968B 该位为 0 ⇒ 也是 EnemyHit
            _ => mem.or_sfx_sq1_init(0x04),
        }
    }
    // ---- @sfx_common（$F5AA）：metroid 挡、prevStatus、瞬杀 ----
    if metroid && wa != 0x0B {
        // `bne @ineffective`：metroid 只吃导弹；此处会再播一次 MetroidHit（同 bit 幂等）
        mem.or_sfx_tri_init(0x20);
        return;
    }
    // prevStatus ← (`status==Frozen` ? 旧 prevStatus : status) | specialAttribs（$F5BA-$F5C4）
    let base = if st == 4 {
        mem.enemy(slot_of(px as u8)).prev_status()
    } else {
        st
    };
    mem.enemy(slot_of(px as u8)).set_prev_status(base | sa);
    // 瞬杀（:11144-:11163）：miniboss / metroid 跳过；弹(0x0B)/螺(0x81)⇒爆（**不清 isHit**）
    if !miniboss && !metroid && (wa == 0x0B || wa == 0x81) {
        explode_enemy(mem, x, sa);
        return;
    }
    // ---- status←Hurt + specialAttribs←$0A/$03（$F5DE-$F5EB）----
    mem.enemy(slot_of(x)).set_status(EnemyStatus::Hurt);
    mem.enemy(slot_of(px as u8))
        .set_special_attribs(if miniboss { 0x03 } else { 0x0A });
    // ---- 扣血（$F5EF-$F60C）----
    // `cpy #wa_WaveBeam(2)`：Y = type（miniboss / metroid 径，来自 :11124 的 LoadTableAt977B）
    // 或 weaponAction（:11153 `ldy Ens.0.weaponAction,x`，其余径）
    let y_reg = if miniboss || metroid { etype } else { wa };
    let decs: u8 = if y_reg == 0x02 {
        2 // @damage_2：波束 −2
    } else if miniboss && wa == 0x0B {
        4 // miniboss + 导弹：前两 dec + @damage_2 + @damage_1
    } else {
        1 // @damage_1
    };
    let mut cur = hp;
    for _ in 0..decs {
        cur = cur.wrapping_sub(1); // `dec Ens.0.health,x`
        if cur == 0 {
            mem.enemy(slot_of(px as u8)).set_health(0);
            explode_enemy(mem, x, sa); // `beq ExplodeEnemy`
            return;
        }
    }
    mem.enemy(slot_of(px as u8)).set_health(cur);
}

/// ExplodeEnemy（**asm 内容锚** `: 07:F611`）：status←3+EnemyDeathAnimIndex[type×2+向]
/// →InitEnAnimIndex+chunkyExplosionTimer←A（+06）——EnExplosions 池=小爆效果件
/// （分卡（记账））。
pub(crate) fn explode_enemy(mem: &mut crate::frame::Manager, x: u8, sa_entry: u8) {
    let px = x as u16;
    mem.enemy(slot_of(x)).set_status(EnemyStatus::Explode); // status←Explode
                                                            // `bit Temp0A_EnSpecialAttribs / bvs @endIf_A` + `lda weaponAction / cmp #wa_RegularBeam+1 /
                                                            // bcs @endIf_A`（07:F617-F623）：**非 miniboss 且被普通束击中（weaponAction ≤ wa_RegularBeam=1）
                                                            // ⇒ 跳过 chunky 爆炸动画，直接 EnemyCompleteDeath@SkipChunkyExplosion**（立刻变掉落物）。
                                                            // 旧形无此分支 ⇒ 一律播 0x40 帧爆炸动画，掉落物晚 ~64 帧出现（录像 f2151：emu status=5
                                                            // 画掉落帧、rust status=3 画爆散帧 ⇒ OAM 多/少各 4 枚精灵）。
                                                            // 注意 asm **不 return**：随后仍执行 InitEnAnimIndex + `sta chunkyExplosionTimer`。
                                                            // `bit Temp0A_EnSpecialAttribs`：asm 用的是函数入口保存的 **Temp0A**，不是此刻内存里的
                                                            // `Ens.0.specialAttribs`——扣血到 0 的径在 :11198 已被改写成 $0A/$03，重读会丢 miniboss 位。
    let sa_x = sa_entry;
    let wa_x = mem.enemy(slot_of(px as u8)).weapon_action(); // weaponAction
    if sa_x & 0x40 == 0 && wa_x < 0x02 {
        enemy_complete_death(mem, x);
    }
    let ty = mem.enemy(slot_of(px as u8)).enemy_type() as usize & 0x1F;
    let d05 = mem.enemy(slot_of(px as u8)).data05();
    let facing: usize = if d05 & 0x80 != 0 {
        ((d05 >> 3) & 1) as usize
    } else {
        (d05 & 1) as usize
    };
    let idx = ((ty << 1) | facing) & 0x1F;
    // `EnemyDeathAnimIndex ; 各 bank $960B`（32 B = type×2+朝向）——**按区不同**：
    // bank1 `27 27 29 29…` / bank2 `28 28 28 28…` / bank3 `08 08 08 08…` /
    // bank4 `27 27 29 29…`(尾部与 bank1 不同) / bank5 `23 23 23 23…`。
    // 旧形是单常量取 bank1 ⇒ 其余四区爆体帧全用 Brinstar 的表（bank 维度丢失）。
    let area = crate::frame::cur_area(mem);
    let anim = game_data::assets::enemy_death_anim(area)[idx];
    // `InitEnAnimIndex` 的落点：reset/index 同写、delay 归零——三件是一个动画切换动作。
    let frame = mem.enemy(slot_of(px as u8)).anim_frame();
    mem.enemy(slot_of(px as u8)).set_anim(crate::enemy::state::Anim {
        frame,
        delay: 0,
        reset: anim,
        index: anim,
    });
    // 【07:F68D-07:F698：A 被清零】`jsr InitEnAnimIndex` 的实现是
    // `sta resetAnimIndex / sta animIndex / lda #$00 / sta animDelay / rts`——最后那条
    // `lda #$00` 把 A 清成 0，所以紧接着的 `sta Ens.0.chunkyExplosionTimer,x`
    // 存的是 **0**，不是传进去的 anim 索引（旧形存 anim ⇒ TAS f2151 `$0406`
    // emu 0x00 / rust 0x27 的首分歧）。
    mem.enemy(slot_of(px as u8)).set_data06(0); // chunkyExplosionTimer←A（A 已被 InitEnAnimIndex 清 0）

    // 【步骤 1/3：只做 spawn，update/draw 未接】`ExplodeEnemy` 尾件 07:F62E-07:F673：
    // 在 `EnExplosions` 池（`$04C0`，4 槽 × 8 B，额外面 `$6BB4`）里找第一个 status==0 的槽，
    // `InitEnAnimIndex(AreaExplosionAnimIndex)` + `delay←$0A` + `inc status` +
    // `quantity←0`（miniboss ⇒ 3）+ 位置三字节抄自敌槽。
    // asm：`ldx #EnExplosions.0-Ens / @loop: lda EnsExtra.status,x / beq @exitLoop /
    // adc #_sizeof_EnExplosions.0 / cmp #EnExplosions-Ens+_sizeof` ⇒ 池满则整段跳过。
    let area_now = crate::frame::cur_area(mem);
    for slot in 0..crate::enemy::explosion::SLOT_COUNT {
        if !mem.explosion(slot).is_free() {
            continue;
        }
        let ex_anim = game_data::assets::explosion_anim(area_now);
        let enemy_y = mem.enemy(slot_of(px as u8)).y();
        let enemy_x = mem.enemy(slot_of(px as u8)).pos_x();
        let enemy_hi = mem.enemy(slot_of(px as u8)).hi();
        // 注意：位置三字节抄自**敌槽**，不是爆炸池原值。
        let mut e = mem.explosion(slot);
        e.set_anim(ex_anim);
        e.set_delay(0x0A);
        e.occupy(); // asm `inc status`（池域：0→1＝占用）
        e.set_quantity(if sa_x & 0x40 != 0 { 3 } else { 0 });
        e.set_pos(enemy_y, enemy_x);
        e.set_hi(enemy_hi);
        break;
    }
}

/// 【步骤 2/3：update 接上，绘制待接】`UpdateAllEnemyExplosions ; 07:FA9D`：
/// 4 槽逐个 `stx PageIndex`，status≠0 才 `jsr UpdateEnemyExplosion`。
pub(crate) fn update_all_enemy_explosions(mem: &mut crate::frame::Manager) {
    for slot in 0..crate::enemy::explosion::SLOT_COUNT {
        let x = crate::enemy::explosion::ens_offset(slot);
        mem.set_page_index(x); // PageIndex（asm `stx PageIndex`）
        if mem.explosion(slot).is_free() {
            continue;
        }
        update_enemy_explosion(mem, slot, x);
    }
}

/// `UpdateEnemyExplosion ; 07:FAB4`：`dec delay`；归零 ⇒ `delay←$0C`、`dec quantity`，
/// 负或零 ⇒ `RemoveEnemy`（07:FA18 把 status 清 0）；`delay==9` 时按 quantity 查
/// `@explosionMovementTable ; 07:FAEA`（(dy,dx)：单爆 (0,0) / 三连末 ($0C,$1C) /
/// 次 ($10,$F0) / 首 ($F0,$08)）位移；尾件 `lda #$80 / sta ObjectCntrl / lda #$03 /
/// jmp AnimDrawEnemy`（`AnimDrawEnemy ; 07:F97E` = `jsr UpdateEnemyAnim` + `jmp DrawEnemy`）。
fn update_enemy_explosion(mem: &mut crate::frame::Manager, slot: u8, x: u8) {
    let d = mem.explosion(slot).delay().wrapping_sub(1);
    mem.explosion(slot).set_delay(d);
    if d == 0 {
        mem.explosion(slot).set_delay(0x0C); // 3 视频帧 × 4 动画帧
        let q = mem.explosion(slot).quantity().wrapping_sub(1);
        mem.explosion(slot).set_quantity(q);
        // `bmi @removeExplosion / bne @dontRemoveExplosion` ⇒ 负或零都移除
        if q == 0 || q & 0x80 != 0 {
            mem.explosion(slot).free(); // RemoveEnemy
        }
    }
    if mem.explosion(slot).delay() == 0x09 {
        // @applySpeed（跳过瓦判）：直接给 y/x 速度
        const TBL: [(u8, u8); 4] = [(0x00, 0x00), (0x0C, 0x1C), (0x10, 0xF0), (0xF0, 0x08)];
        let q = (mem.explosion(slot).quantity() as usize).min(3);
        let (dy, dx) = TBL[q];
        apply_explosion_speed(mem, slot, dy, dx);
    }
    // 尾件（07:FAE1）：`lda #$80 / sta ObjectCntrl / lda #$03 / jmp AnimDrawEnemy`
    // `AnimDrawEnemy ; 07:F97E` = `jsr UpdateEnemyAnim` + `jmp DrawEnemy`；
    // `DrawEnemy ; 07:DD8B` 先比 `animFrame == _id_FrameNone($FF)` ⇒ 空帧转 ClearObjectCntrl。
    mem.set_obj_cntrl(0x80); // ObjectCntrl（覆盖形：非 MSB 位作调色板/优先级）
    update_explosion_anim(mem, slot, 0x03);
    draw_explosion(mem, slot);
}

/// `@applySpeed`（`ApplySpeedToPosition ; 07:FD8F` 的敌侧入口）。失败（carry clear）
/// ⇒ 调用方 `RemoveEnemy`。
fn apply_explosion_speed(mem: &mut crate::frame::Manager, slot: u8, dy: u8, dx: u8) {
    let horizontal_scroll = mem.scroll_dir() & 0x02 != 0; // ScrollDir
    let mut hi = mem.explosion(slot).hi();
    let mut y = mem.explosion(slot).y();
    let mut pos_x = mem.explosion(slot).x();
    let mut fail = false;
    if dy != 0 {
        if dy & 0x80 == 0 {
            let (n, c) = y.overflowing_add(dy);
            if c || n >= 0xF0 {
                if horizontal_scroll {
                    fail = true;
                } else {
                    hi = hi.wrapping_add(1);
                }
                y = n.wrapping_add(0x10);
            } else {
                y = n;
            }
        } else {
            let (n, c) = y.overflowing_add(dy);
            if !c {
                if horizontal_scroll {
                    fail = true;
                } else {
                    hi = hi.wrapping_add(1);
                }
                y = n.wrapping_sub(0x10);
            } else {
                y = n;
            }
        }
    }
    if !fail && dx != 0 {
        let (n, c) = pos_x.overflowing_add(dx);
        if c != (dx & 0x80 == 0) {
            // 正速进位 / 负速借位 ⇒ 越界
            if !horizontal_scroll {
                fail = true;
            } else {
                hi = hi.wrapping_add(1);
            }
        }
        pos_x = n;
    }
    if fail {
        mem.explosion(slot).free(); // RemoveEnemy
        return;
    }
    mem.explosion(slot).set_pos(y, pos_x);
    mem.explosion(slot).set_hi(hi & 0x01);
}

/// UpdateEnemy_Explode（**asm 内容锚** `: 07:F40D` → `ChooseEnemyAIRoutine` 的
/// 爆散臂：noMoveNoAnim 显示（内部会调 `DrawEnemy`）+ `chunkyExplosionTimer`（+06））。
///
/// 【#152 A 级删改】asm 07:F40D 壳**本身不碰 `$0406`**：计时 `inc $0406,x` 与
/// `cmp #$19 → EnemyCompleteDeath` 全部在 `DrawEnemy ; 07:DD8B` 的 place==EnPlace1
/// 支内（:6134-:6156）。旧 Rust 形在 update 壳里自增——而 `no_move_no_anim` 内部
/// 已经会 `draw_enemy`（本函数上方 `:840`）⇒ 旧形每帧 **+2**，且死亡判定提前，
/// 正是 f1574 `$0406` emu=1 / rust=0 的根因。此段已整体删除，计时只剩绘制面一处。
pub(crate) fn update_enemy_explode(mem: &mut crate::frame::Manager, x: u8) {
    update_enemy_anim(mem, x, 3);
    update_enemy_common_no_move_no_anim(mem, x);
}

/// UpdateEnemy_Frozen（$F54D）：data0D 计时（×8（asm「frozen timer (* 8)」））⇒回 Active。
pub(crate) fn update_enemy_frozen(mem: &mut crate::frame::Manager, x: u8) {
    let px = x as u16;
    update_enemy_common_no_move_no_anim(mem, x);
    let d = mem.enemy(slot_of(px as u8)).data0d();
    if d > 0 {
        mem.enemy(slot_of(px as u8)).set_data0d(d - 1);
    } else {
        mem.enemy(slot_of(x)).set_status(EnemyStatus::Active); // 回 Active
    }
}

/// UpdateEnemy_Hurt（**asm 内容锚** `: 07:F4EE`——goal-轮31 全谱）：`dec specialAttribs
/// /bne @exit`（**dec 环绕**——归零帧才恢复）→prevStatus(+0x0C)：高 2 位回
/// specialAttribs+低 6 位回 status（**prevStatus&$3F**——旧形硬编码 2=偏离）→Metroid
/// 冻结保持（L977B bit5）→@exit 调色（$80|PRIORITY→setHurtPalette）。
pub(crate) fn update_enemy_hurt(mem: &mut crate::frame::Manager, x: u8) {
    // `UpdateEnemy_Hurt ; 07:F4EE` 的**顺序**：先递减 hitstun（并可能恢复 status），
    // 再 `$6B←$80|$00|PRIORITY`（**受伤敌恒用调色板 0**，`@exit ; 07:F510`），
    // 最后 `jmp UpdateEnemyCommon@setHurtPalette`（只画、不动不推帧）。
    // 旧形把「画」放在递减之前 ⇒ ①hitstun 结束那一帧仍按受伤态画（晚一帧恢复）
    // ②从不写 $6B ⇒ 受伤敌的调色板取自帧记录（录像 f2137 实证 attr=A2 vs A0）。
    let px = x as u16;
    let d = mem.enemy(slot_of(px as u8)).special_attribs(); // specialAttribs=+0x0F（hitstun 延）
    let nd = d.wrapping_sub(1); // dec 环绕（asm DE 0F 04）
    mem.enemy(slot_of(px as u8)).set_special_attribs(nd);
    if nd == 0 {
        // hitstun over：prevStatus(+0x0C) 高 2 位→specialAttribs/低 6 位→status
        let prev = mem.enemy(slot_of(px as u8)).prev_status(); // prevStatus
        mem.enemy(slot_of(px as u8)).set_special_attribs(prev & 0xC0); // 高 2 位回
        mem.enemy(slot_of(x)).set_status(EnemyStatus::from_byte(prev & 0x3F)); // status←prevStatus&$3F（asm :10810-10812）
                                                                               // `jsr LoadTableAt977B / and #$20`（该例程返回 `val<<1` ⇒ 实为原字节 bit4）：
                                                                               // 置位=Metroid 被导弹打中时仍保持冻结（`FreezeEnemyAndRememberPrevStatus`）。
        let t = (mem.enemy(slot_of(px as u8)).enemy_type() & 0x0F) as usize;
        let flags = game_data::assets::enemy_facing(crate::frame::cur_area(mem))
            .get(t)
            .copied()
            .unwrap_or(0);
        if flags & 0x10 != 0 {
            let s = mem.enemy(slot_of(px as u8)).status_raw();
            mem.enemy(slot_of(px as u8)).set_prev_status(s); // prevStatus←status
            mem.enemy(slot_of(x)).set_status(EnemyStatus::Frozen); // status←enemyStatus_Frozen
        }
    }
    // @exit：受伤敌调色板覆盖（$80|$00|PRIORITY）——置 MSB 后 @noMoveNoAnim 的
    // tough 判据（`lda ObjectCntrl / bmi`）自然跳过，等价于 asm 直跳 @setHurtPalette。
    mem.set_obj_cntrl(0x80 | 0x20);
    update_enemy_common_no_move_no_anim(mem, x);
}

/// UpdateEnemy_Pickup（**asm 内容锚** `: 07:F483`）：碰触（isHit&$24）⇒RemoveEnemy+
/// 回血/弹（+30/+20/+小（animFrame 0x80=弹药））；data0D 计时（*4）⇒到期移除。
pub(crate) fn update_enemy_pickup(mem: &mut crate::frame::Manager, x: u8) {
    let px = x as u16;
    // 碰触判**先于**显面（静态面尾清 isHit（+4←0）——序正（asm F483 先判后显））
    let hit = mem.enemy(slot_of(px as u8)).is_hit();
    if hit & 0x24 != 0 {
        // 碰触 ⇒ RemoveEnemy **先**释槽，再从 EnsExtra 读 animFrame/type（asm 序）。
        let frame = mem.enemy(slot_of(px as u8)).anim_frame();
        let etype = mem.enemy(slot_of(px as u8)).enemy_type();
        mem.enemy(slot_of(x)).set_status(EnemyStatus::NoEnemy);

        // `cpy #_id_EnFrame_MissilePickup / beq @pickupMissile`（asm `07:F497`）
        if frame == 0x80 {
            // `07:F4B7`：+2；metroid 掉落（type!=0）⇒ +$1E；再按 MaxMissiles 封顶。
            let add = if etype != 0 { 0x1E } else { 0x02 };
            let m = mem.missile_count();
            let (sum, carry) = m.overflowing_add(add);
            let max = mem.max_missiles();
            let v = if carry || sum >= max { max } else { sum };
            mem.set_missile_count(v);
            // asm `@pickupMissile: … jmp SFX_MissilePickup ;$F4B7` →
            // `SFX_MissilePickup ;$CBC0 lda #sfxSQ1_MissilePickup(=$80)` +
            // `SetSFXSQ1InitFlag`（`ora SFXSQ1InitFlags($0681) / sta`）。
            mem.or_sfx_sq1_init(0x80);
            return;
        }

        // 血量支（`07:F49D-07:F4B4`）：HealthChange 三档
        //   metroid 掉落（type!=0）⇒ $0300；小能量（animFrame==$81）⇒ $0050；
        //   其余（大能量 $89）⇒ $0200。再 `jsr AddHealth ; $CEF9`。
        //   帧 id（Tourian `EnFramePtrTable1` 表序）：`$80=MissilePickup`、
        //   `$81=SmallEnergyPickup`、`$89=BigEnergyPickup`——旧码把 `$89` 当小能量是错标。
        // 数值按 asm 的 (低字节, 高字节) 摆法写，避免与"裸地址"判据混淆：
        // metroid=($00,$03)、小能量=($50,$00)、大能量=($00,$02)。
        let hc: u16 = if etype != 0 {
            3u16 << 8
        } else if frame == 0x81 {
            0x0050
        } else {
            2u16 << 8
        };
        mem.set_health_change(hc);
        crate::samus::health_change::add_health(mem);
        // asm `jmp SFX_EnergyPickup ;$F4AC` → `$CBBC`→`$0681 |= $40`。
        mem.or_sfx_sq1_init(0x40);
        return;
    }
    // `@pickupWasNotTouched ; 07:F4D4`：`lda FrameCount / and #$03 / bne @endIf_D` ⇒
    // **每 4 帧**才递减 data0D；`dec data0D / bne @endIf_D` ⇒ 减后为 0 才 RemoveEnemy。
    if mem.frame_count() & 0x03 == 0 {
        let d = mem.enemy(slot_of(px as u8)).data0d().wrapping_sub(1);
        mem.enemy(slot_of(px as u8)).set_data0d(d);
        if d == 0 {
            mem.enemy(slot_of(x)).set_status(EnemyStatus::NoEnemy); // RemoveEnemy（到期）
        }
    }
    // 闪色（`07:F4E2`）：`lda FrameCount / and #$02 / lsr / ora #$80|OAMDATA_PRIORITY /
    // sta ObjectCntrl` ⇒ 覆盖态在 0x80（调色板 0）与 0xA1（调色板 1）间每 2 帧交替。
    let fc = mem.frame_count();
    mem.set_obj_cntrl(((fc & 0x02) >> 1) | 0x80 | 0x20);
    update_enemy_common_no_move_no_anim(mem, x);
}

/// `LDD75 ; 07:DD75` + `LDD5B ; 07:DD5B`——小 Boss 击杀后的雕像闪烁与弹药奖励。
///
/// asm 原文（`prg7_engine.asm:10990-11020` 区段）：
/// ```text
/// LDD75:
///     jsr PowerUpMusic
///     lda InArea
///     and #$0F
///     sta MiniBossKillDelayFlag
///     lsr
///     tay
///     sta KraidStatueStatus-1,y
///     lda #75
///     jsr AddToMaxMissiles
///     bne LDD5B
/// ```
/// 写入的是 **1（Kraid）/ 2（Ridley）**，是「闪烁选择子」而不是「已击败位」：无符号判
/// `beq/bmi` 只区分 0 与 bit7，1/2 都落「闪烁」；bit7 要等石像被击中抬到位，由
/// `UpdateStatue_Raise ; 07:DA3D` 的 `ora #$80 / sta KraidStatueStatus-…` 置。
/// `MiniBossKillDelayFlag=$0108`、`KraidStatueStatus-1=$687A`（`constants_ram.asm:830/1234`）。
/// 以本文件局部常量承接地址（与 `world/statue.rs` 同形——B0 判据只认「字面量/sym 直进访问器」）。
#[cfg(test)]
const MINI_BOSS_KILL_DELAY: u16 = 0x0108;
#[cfg(test)]
const STATUE_STATUS_BASE: u16 = 0x687A;

fn mini_boss_killed(mem: &mut crate::frame::Manager) {
    // `jsr PowerUpMusic`（声包未端口——与 `world/update.rs` 的拾取音乐同口径记账）。
    crate::frame::DIVERGENCES.with(|d| d.borrow_mut().push(0x0CBF9));
    let area = crate::frame::cur_area(mem); // `lda InArea / and #$0F`（InArea 含 $10 位）
    mem.set_mini_boss_kill_delay(area); // MiniBossKillDelayFlag（$0108）← InArea&$0F
    let y = area >> 1; // `lsr / tay`：Kraid→1、Ridley→2
                       // `sta KraidStatueStatus-1,y` ⇒ 基址 $687A(MaxMissiles)+y = 1→$687B、2→$687C。
    mem.set_statue_status_offset(y, y);
    add_to_max_missiles(mem, 75); // `lda #75 / jsr AddToMaxMissiles`（$DD97）
}

/// `AddToMaxMissiles ; 07:DD97`——同时加当前导弹数与上限，各自溢出时钉 `$FF`。
fn add_to_max_missiles(mem: &mut crate::frame::Manager, add: u8) {
    let cur = mem.missile_count(); // MissileCount=$6879
    let (sum, carry) = cur.overflowing_add(add);
    mem.set_missile_count(if carry { 0xFF } else { sum });
    let max = mem.max_missiles(); // MaxMissiles=$687A
    let (sum, carry) = max.overflowing_add(add);
    mem.set_max_missiles(if carry { 0xFF } else { sum });
}

/// EnemyCompleteDeath（**asm 内容锚** `: 07:DCF5`）：小 Boss 击杀支路（`LDD75`）优先，
/// 否则 status←Pickup+data0D←$60+1/16 无掉+PickupTypeTable[rand&7]→animFrame
/// （表 ROM $DE35=80 81 89）+ 掉落资格门链（导弹/能量配额 + 大能量资格，
/// `07:DD2A-07:DD53`）。门失败走 `LDD5B`：非 Tourian=RemoveEnemy 清槽；Tourian=
/// 复位配额后同 r 重试（Stage A 按 C1 截断为重试一次，仍败记账+清槽）。
pub(crate) fn enemy_complete_death(mem: &mut crate::frame::Manager, x: u8) {
    let px = x as u16;
    // `lda Ens.0.prevStatus,x / asl / bmi LDD75`（`07:DCF5`→`07:DD75`）：prevStatus 的
    // **bit6**（`asl` 后变 bit7）＝ `Temp0A_EnSpecialAttribs` 的小 Boss 位——由
    // `EnemyReactToSamusProjectile ; 07:F5BA-07:F5C4` 把 `status|specialAttribs` 存进
    // prevStatus 时带上（Kraid/Ridley 的 etype 高 2 位都是 `$40`）。命中 ⇒ 走
    // 「小 Boss 击杀」支路，**不再转掉落物**（`LDD75` 末尾 `bne LDD5B` 恒真）。
    if mem.enemy(slot_of(x)).prev_status() & 0x40 != 0 {
        use crate::world::tourian_quota::QuotaReset;
        mini_boss_killed(mem);
        // `LDD75` 末尾 `bne LDD5B`（读 `jsr AddToMaxMissiles` 返回的 A）⇒ 正常情况下落 LDD5B：
        // 非 Tourian 走 `jmp RemoveEnemy`，Tourian 复位配额后回到下面的掉落生成。
        // 小 Boss 只出现在 Brinstar/Norfair，Tourian 臂实际不可达，但按 ROM 保留。
        match crate::world::tourian_quota::ldd5b(mem) {
            QuotaReset::Remove => {
                mem.enemy(slot_of(x)).set_status(EnemyStatus::NoEnemy);
                return;
            }
            QuotaReset::Retry => {}
        }
    }
    mem.enemy(slot_of(x)).set_status(EnemyStatus::Pickup); // status←Pickup
    mem.enemy(slot_of(px as u8)).set_data0d(0x60); // data0D←$60（拾取计时）
    let r = mem.random1();
    if r < 0x10 {
        // `1/16` 无掉 ⇒ `bcc LDD5B`（`07:DD28`）。Tourian 支路复位掉落配额后回 `LDD30`
        // 重试生成；非 Tourian 直接 `jmp RemoveEnemy`（`crate::world::tourian_quota`）。
        match crate::world::tourian_quota::ldd5b(mem) {
            crate::world::tourian_quota::QuotaReset::Remove => {
                mem.enemy(slot_of(x)).set_status(EnemyStatus::NoEnemy);
                return;
            }
            // Tourian：配额已复位，继续走 LDD30 生成掉落（`bne` 恒真，无第三出口）。
            crate::world::tourian_quota::QuotaReset::Retry => {}
        }
    }
    // `jsr ReadTableAt968B / sta Temp00`（07:DD11）：L968B[orig_type] 在 type 被覆盖前
    // 读取（type 全 8 位索引，表内按 &0x7F 取），Temp00 供下方大能量资格门
    // `lsr Temp00 / bcs RTS_X137`（07:DD55）取 bit0——**先取后覆**。
    let orig_type = mem.enemy(slot_of(px as u8)).enemy_type();
    let l968b =
        game_data::assets::rom_table_968b(crate::frame::area_bank(crate::frame::cur_area(mem)) as usize, orig_type);
    // `jsr LoadTableAt977B / and #$20 / sta EnsExtra.0.type,x`（07:DD1A-07:DD23）：
    // **把 type 覆盖成 0 / $20**（`LoadTableAt977B` 返回 `val<<1` ⇒ `and #$20` 测的是
    // 原字节 bit4，置位写 $20）。这一步不能省——紧随其后的
    // `jsr GetEnemyTypeTimes2PlusFacingDirection` 用的是**覆盖后的 type**：
    // 录像 f2152 实证 om 掉它会让死亡动画索引从 0x27 变成 0x41（OAM/调色板全错）。
    let t_idx = (mem.enemy(slot_of(px as u8)).enemy_type() & 0x3F) as usize;
    let facing_bit = if t_idx < 64 {
        game_data::assets::enemy_facing(crate::frame::cur_area(mem))[t_idx] & 0x20
    } else {
        0
    };
    mem.enemy(slot_of(px as u8)).set_enemy_type(facing_bit); // type←0 / $20
    let tbl = [0x80u8, 0x81, 0x89, 0x80, 0x81, 0x89, 0x81, 0x89]; // PickupTypeTable（ROM $DE35）
    let frame = tbl[(r & 7) as usize];
    mem.enemy(slot_of(px as u8)).set_anim_frame(frame); // animFrame←掉落型

    // ——掉落资格门链（07:DD2A-07:DD53；`cmp #_id_EnFrame_MissilePickup.b`=$80 分支）——
    // 导弹支（07:DD3A-07:DD4D）：MissilePickupQtyMax==Cur ⇒ LDD5B；MaxMissiles($687A)==0
    //   ⇒ LDD5B；否则 `inc MissilePickupQtyCur`（07:DD4B）后成功。
    // 能量支（07:DD4E-07:DD59）：EnergyPickupQtyMax==Cur ⇒ LDD5B；`inc EnergyPickupQtyCur`
    //   （07:DD4F，**先 inc 后判资格**）；非 0x89 帧直接成功；0x89（大能量）再
    //   `lsr Temp00 / bcs RTS_X137`（07:DD55）——L968B[orig_type] bit0=1 才放行。
    let gates_pass = |mem: &mut crate::frame::Manager| -> bool {
        if frame == 0x80 {
            let max = mem.pickup_missile_qty_max();
            let cur = mem.pickup_missile_qty_cur();
            if max == cur || mem.max_missiles() == 0 {
                return false;
            }
            mem.set_pickup_missile_qty_cur(cur.wrapping_add(1)); // 07:DD4B inc
            true
        } else {
            let max = mem.pickup_energy_qty_max();
            let cur = mem.pickup_energy_qty_cur();
            if max == cur {
                return false;
            }
            mem.set_pickup_energy_qty_cur(cur.wrapping_add(1)); // 07:DD4F inc
            frame != 0x89 || (l968b & 1) != 0 // 07:DD51 cmp #$89 / 07:DD55 lsr Temp00
        }
    };
    if !gates_pass(mem) {
        // `LDD5B`（07:DD5B）：`lda InArea / cmp #$13 / beq Lx140`——非 Tourian
        // `jmp RemoveEnemy`；Tourian 复位配额（$96/$95←0、$93/$94←1）后 `bne LDD30`
        // 恒跳，同 r 重算门链（animFrame 重写同值，无观察差异）。ROM 原形对
        // 「重试仍败」是死循环（Tourian bank3 的 L968B 无任何 bit0=1 ⇒ 大能量资格
        // 恒败），Stage A 按规格 §7 C1 截断：复位后重试一次，仍败记账 LDD5B 入口
        // 0x0DD5B 并 RemoveEnemy，不复刻 hang（docs/spec/f1551-fix-plan.md §7）。
        match crate::world::tourian_quota::ldd5b(mem) {
            crate::world::tourian_quota::QuotaReset::Remove => {
                mem.enemy(slot_of(px as u8)).set_status(EnemyStatus::NoEnemy);
                return;
            }
            crate::world::tourian_quota::QuotaReset::Retry => {
                if !gates_pass(mem) {
                    crate::frame::DIVERGENCES.with(|d| d.borrow_mut().push(0x0DD5B));
                    mem.enemy(slot_of(px as u8)).set_status(EnemyStatus::NoEnemy);
                    return;
                }
            }
        }
    }
}

/// `ChooseEnemyAIRoutine`——**按区 bank** 的 16 项跳表（`prg{1,2,3,4,5}_*.asm` 各一份）。
/// 同一 `type` 号在不同区含义不同（见 `enemy/ai_table.rs` 的对照表）：派发必须按
/// `(area, type)` 查表，不能用全局 `match`。未端口例程与空指针都记账后走占位臂。
pub(crate) fn choose_enemy_ai(mem: &mut crate::frame::Manager, x: u8) {
    use crate::enemy::ai_table::{routine_for, Routine};
    let t = mem.enemy(slot_of(x)).enemy_type(); // type=+14
    let area = crate::frame::cur_area(mem);
    match routine_for(area, t) {
        Routine::Crawler => crawler_ai(mem, x),
        Routine::Skree => skree_ai(mem, x),
        Routine::SidehopperFloor => sidehopper_ai(mem, x, false),
        Routine::SidehopperCeiling => sidehopper_ai(mem, x, true),
        Routine::RipperI => ripper_i_ai(mem, x),
        Routine::RipperII => ripper_ii_ai(mem, x),
        Routine::Waver => crate::enemy::waver::waver_ai(mem, x),
        Routine::Rio => crate::enemy::rio::rio_ai(mem, x),
        Routine::PipeBug => crate::enemy::pipe_bug::pipe_bug_ai(mem, x),
        Routine::Ridley => crate::enemy::ridley::ridley_ai(mem, x),
        Routine::RidleyFireball => crate::enemy::ridley::ridley_fireball_ai(mem, x),
        Routine::Rinka => crate::enemy::rinka::rinka_ai(mem, x),
        Routine::Metroid => crate::enemy::metroid::metroid_ai(mem, x),
        Routine::Squeept => crate::enemy::squeept::squeept_ai(mem, x),
        Routine::Swooper00 => crate::enemy::swooper::swooper_ai_00(mem, x),
        Routine::Swooper01 => crate::enemy::swooper::swooper_ai_01(mem, x),
        Routine::Multiviola => crate::enemy::multiviola::multiviola_ai(mem, x),
        // `DragonAIRoutine`（`02:9AE9`，仅 Norfair）；`PolypAIRoutine`（Norfair `02:9B64` /
        // Ridley `05:9B16`，本卡只接 Norfair 表项）。两者都自吐 EnProjectile。
        Routine::Dragon => crate::enemy::dragon::dragon_ai(mem, x),
        Routine::Polyp => crate::enemy::polyp::polyp_ai(mem, x),
        // `KraidAIRoutine` / `KraidLintAIRoutine` / `KraidNailAIRoutine`
        // （bank4 `04:9AB4/9AE4/9B2C`，`prg4_kraid.asm:757` include）。
        Routine::Kraid => crate::enemy::kraid::kraid_ai(mem, x),
        Routine::KraidLint => crate::enemy::kraid::kraid_lint_ai(mem, x),
        Routine::KraidNail => crate::enemy::kraid::kraid_nail_ai(mem, x),
        // `RemoveEnemy ; 07:FA18`：`lda #enemyStatus_NoEnemy / sta EnsExtra.0.status,x / rts`
        Routine::RemoveEnemy => mem.enemy(slot_of(x)).set_status(EnemyStatus::NoEnemy),
        // `RTS_95CB`：Kraid bank4 的占位项，asm 直接 `rts`——什么都不做。
        Routine::Rts95CB => {}
        // 空指针（Brinstar 0B–0F）与未端口例程：记账 + 占位臂保可玩。
        Routine::Null | Routine::Unported(_) => {
            crate::frame::DIVERGENCES.with(|d| d.borrow_mut().push(0x95E5));
            update_enemy_common_no_move_no_anim(mem, x);
        }
    }
}

/// UpdateEnemy_Resting（**asm 内容锚** `: 07:F3BE`——r26 壳：30fps 门/件序 fail-loud）。
pub(crate) fn enemy_resting(mem: &mut crate::frame::Manager, x: u8) {
    let d = mem.enemy(slot_of(x)).data05();
    if d & 0x40 == 0 {
        // 30fps 标 clear⇒全件（bit6 set 时跳过=30fps 节拍）
        mem.enemy(slot_of(x)).set_jump_dsplcmnt(0); // jumpDsplcmnt←0
        mem.enemy(slot_of(x)).set_data06(0); // movementInstrIndex←0（07:F3C9 `9D 06 04`；不是 $0407）
        mem.enemy(slot_of(x)).set_data0a(0); // data0A←0
        enemy_force_speed(mem, x); // F6B9（件序首——速向萨姆斯力）
        enemy_distance_threshold(mem, x); // F75B（件序 2——阈距判）
        init_en_resting_anim_index(mem, x); // F682（件序 3）
        update_en_data1f(mem, x); // F676（件序 4）
        let delay = mem.enemy(slot_of(x)).delay();
        if delay != 0 {
            try_becoming_active(mem, x); // F7BA（件序 5——延迟归零⇒激活）
        }
    }
    enemy_react_to_projectile(mem, x);
    choose_enemy_ai(mem, x);
}

/// UpdateEnemy_Active（**asm 内容锚** `: 07:F3E6`→Active_BranchA(F401)→BranchB(F40A)→F40D）。
/// 【goal-r16 复核修正 G2'】F401 三件=ForceSpeed+Threshold+RemoveIfInLava（ROM
/// `20 B9 F6 20 5B F7 20 1E F5`）；AI 分派在 BranchB→F40D（Resting/Active 共用）。
/// 旧形三径皆 `unported!` ⇒ 敌人激活即 panic。
pub(crate) fn enemy_active(mem: &mut crate::frame::Manager, x: u8) {
    let d = mem.enemy(slot_of(x)).data05();
    if d & 0x40 == 0 {
        // bit6 clear ⇒ 走 BranchA/bit5 径（bit6 set⇒30fps 直跳 BranchB）
        if d & 0x20 != 0 {
            // bit5 set⇒delay←EnemyInitDelayTbl[type]；status Active→Resting
            let t = mem.enemy(slot_of(x)).enemy_type(); // EnsExtra.type
            let delay = game_data::assets::enemy_init_delay(crate::frame::cur_area(mem))
                .get(t as usize)
                .copied()
                .unwrap_or(0);
            mem.enemy(slot_of(x)).set_delay(delay); // Ens.delay(+9)
            mem.enemy(slot_of(x)).dec_status(); // Active→Resting（asm `dec`）
                                                // 【goal-轮17 Resting 转换标记】Active→Resting（bit5 静息径）。
        } else {
            // Active_BranchA（F401）：ForceSpeed(F6B9)+Threshold(F75B)+RemoveIfInLava(F51E)
            enemy_force_speed(mem, x);
            enemy_distance_threshold(mem, x);
            enemy_remove_if_in_lava(mem, x);
        }
    }
    // BranchB（F40A→F40D）：enemy_react_to_projectile + choose_enemy_ai（AI 分派）
    enemy_react_to_projectile(mem, x);
    choose_enemy_ai(mem, x);
}

/// RemoveEnemyIfItIsInLava（**asm 内容锚** `: 07:F51E`）：横滚房+敌 y≥$EC（熔岩）⇒清槽。
pub(crate) fn enemy_remove_if_in_lava(mem: &mut crate::frame::Manager, x: u8) {
    let scroll_dir = mem.scroll_dir();
    if scroll_dir < 2 {
        return; // 竖滚房⇒exit（asm cmp #$02/bcc）
    }
    let y = mem.enemy(slot_of(x)).y(); // Ens.y
    if y < 0xEC {
        return; // 熔岩上方⇒exit
    }
    // 熔岩中⇒RemoveEnemy（清槽）
    mem.enemy(slot_of(x)).set_status(EnemyStatus::NoEnemy); // 槽空
}

/// `UpdateEnemyCommon ; 07:F410`（入口 1：anim + move）。
pub(crate) fn update_enemy_common_anim_move(mem: &mut crate::frame::Manager, x: u8, anim: u8) {
    update_enemy_anim(mem, x, anim);
    enemy_move(mem, x);
    update_enemy_common_no_move_no_anim(mem, x);
}

/// `UpdateEnemyCommon_Decide`（prg1_brinstar.asm:863）：按 `EnemyStatusPreAI` 选入口；
/// 活动态 anim 索引取 `$00`、休止态取 `$01`（均由调用者预设）。
pub(crate) fn update_enemy_common_decide(mem: &mut crate::frame::Manager, x: u8) {
    let active = mem.decide_anim_active();
    let resting = mem.decide_anim_resting();
    update_enemy_common_decide_with_beats(mem, x, active, resting);
}

/// Decide 的**节拍直传**变体：asm 调用方（Squeept/Swooper/Multiviola 等）在尾件前
/// `lda #n / sta $00 / sta $01`，Decide 随即原样读回——零页槽是纯中间量，本变体把
/// 两个即时量直接作参数传入（行为等价，避免新增零页裸写）。
pub(crate) fn update_enemy_common_decide_with_beats(mem: &mut crate::frame::Manager, x: u8, active: u8, resting: u8) {
    match mem.enemy_status_pre_ai() {
        1 => update_enemy_common_no_move_anim(mem, x, resting),
        3 => update_enemy_common_no_move_no_anim(mem, x),
        _ => update_enemy_common_anim_move(mem, x, active),
    }
}

/// `@noMove ; 07:F438`（入口 3：anim + 尾件，无移动）。
pub(crate) fn update_enemy_common_no_move_anim(mem: &mut crate::frame::Manager, x: u8, anim: u8) {
    update_enemy_anim(mem, x, anim);
    update_enemy_common_no_move_no_anim(mem, x);
}

/// UpdateEnemyCommon@noMoveNoAnim（**asm 内容锚** `: 07:F416`——r26）：tough 调色→
/// status≠0⇒DrawEnemy→isHit/weaponAction 清。
/// 【2026-10-31 伪 init 摘除】旧形头部多一次 init_en_resting_anim_index（自称"缺面修"
/// ——asm F416 **无此调用**；resting init 属 Resting 壳 F3BE 件序 3，enemy_resting 已
/// 接）。副作用=每帧把 rAI/aI 打回 resting 序列：转角 reorient（CrawlerReorientSprite
/// 同 tick 更早写 3E）被抹（crawlprobe f814 起 anim 恒地板序列 35/36/37 根因）+激活帧
/// resting init 绕过 bit6 30fps 门（f797 rAI=35 vs emu 00——壳本应被门跳过）。
pub(crate) fn update_enemy_common_no_move_no_anim(mem: &mut crate::frame::Manager, x: u8) {
    let special = mem.enemy(slot_of(x)).special_attribs(); // specialAttribs=+15
    if special & 0x80 != 0 {
        let oc = mem.obj_cntrl();
        if oc & 0x80 == 0 {
            mem.set_obj_cntrl(0x80 | 0x03 | 0x20);
        }
    }
    // 【B3 typed 化】asm `lda EnsExtra.status,X / beq @endIf_B`：原始地址不是业务字段入口，
    // 走实体状态访问器（同一字节 $6AF4+x，仅把「+0 = status」的语义收进 typed 面）。
    if mem.enemy(slot_of(x)).status_raw() != 0 {
        // 【goal-轮39 绘径可见旗写件】（asm :6178-6186 逐字：`and #$FD/ora (flag<<1)/sta
        // data05`——**bit1=可见旗**）——绘径写面（flag=可见判定 ✓）。
        let d5 = mem.enemy(slot_of(x)).data05();
        mem.enemy(slot_of(x)).set_data05((d5 & 0xFD) | 0x02); // 绘⇒可见旗置
        draw_enemy(mem, x);
    }
    mem.enemy(slot_of(x)).set_is_hit(0); // Ens.isHit=+4
    mem.enemy(slot_of(x)).set_weapon_action(0); // Ens.weaponAction=+14
}

#[cfg(test)]
mod tests_pipe_bug_out_of_pipe_sfx {
    use super::*;
    use crate::frame::Manager;

    /// asm `@becomeActive ; 07:F7CA`：`cmp #$07 / bne @endIf_A` ⇒ 仅 PipeBug 触发
    /// `SFX_OutOfPipe`（`07:CBA4` `lda #$08` → `SetSoundInitFlag` 的
    /// `ora SFXSQ1InitFlags / sta`，`$0681`）。这里锁死「只有 type7 写、其它一律不写」。
    fn stage_active(m: &mut Manager, slot: u8, ty: u8) {
        m.enemy(slot).set_enemy_type(ty);
        m.enemy(slot).set_delay(0x01); // dec → 0 才走 @becomeActive
        m.enemy(slot).set_data05(0x08); // bit3 ⇒ 不退回
        m.enemy(slot).set_status(EnemyStatus::Resting); // $6AF4+slot*16+1（视图）
    }

    #[test]
    fn pipe_bug_activation_sets_sq1_out_of_pipe_flag() {
        let mut m = Manager::default();
        stage_active(&mut m, 1, 7);
        try_becoming_active(&mut m, 0x10);
        assert_eq!(
            m.read_ram(crate::ram_map::SFX_SQ1_INIT) & SFX_SQ1_OUT_OF_PIPE,
            0x08,
            "asm 07:CBA4 `lda #sfxSQ1_OutOfPipe($08)` 必须或进 SFXSQ1InitFlags($0681)"
        );
    }

    #[test]
    fn non_pipe_bug_activation_leaves_sq1_flag_clear() {
        let mut m = Manager::default();
        stage_active(&mut m, 1, 5); // Zoomer
        try_becoming_active(&mut m, 0x10);
        assert_eq!(m.read_ram(crate::ram_map::SFX_SQ1_INIT), 0x00);
    }
}

mod tests {
    use super::*;
    use crate::frame::Manager;

    /// Resting→Active 的 movementIndex 播种与四表初始化（asm `07:F7E0-07:F839`）。
    ///
    /// 断言的是**从 ROM 表推出来的值**，不是实现的中间量：
    /// `movementIndex = EnemyMovementChoices[ off + 1 + ((FC^RNG1) & mask) ]`，
    /// 且当 `L977B[type] & $40` 置位时，四张表按该索引装载（越界读=同窗下一张表）。
    #[test]
    fn become_active_reads_per_area_movement_choices_and_tables() {
        let mut m = Manager::default();
        m.set_in_area(0x00); // Brinstar
        let x = 0u8;
        let e = 0x0400 + x as u16;
        let q = 0x6AF4 + x as u16;
        // type 0（Sidehopper 地面）：L977B[0]=0x64（bit6 置 ⇒ 走加速模型）
        m.write_wram(q + 14, 0x00);
        // status 语义（asm 07:F351 跳表 0=ExitSub/1=Resting/2=Active/…/>=7 RemoveEnemy）
        m.write_wram(q, 0x01); // status=Resting
        m.write_ram(e + 9, 0x01); // delay=1（dec 后归零）
        m.write_ram(e + 5, 0x08); // data05 bit3=1（允许激活）；bit0=0（朝右）
        m.set_frame_count(0x05);
        m.set_random1(0x00);

        try_becoming_active(&mut m, x);

        // 表推：offset[0]=0x00 ⇒ mask=0x01 ⇒ pick=(5^0)&1=1 ⇒ choices[0+1+1]=0x02
        let mov = m.read_ram(e + 8);
        assert_eq!(mov, 0x02, "movementIndex 应来自按区表（Brinstar Sidehopper 双支）");
        // 四表（Brinstar，index=2，ROM `$972B/$973F/$9753/$9767` 实读）：
        // accelY 0x30 / accelX 0x00 / speedY 0xFE / speedX 0x02
        assert_eq!(m.read_wram(q + 10), 0x30, "accelY");
        assert_eq!(m.read_wram(q + 11), 0x00, "accelX");
        assert_eq!(m.read_ram(e + 2), 0xFE, "speedY");
        assert_eq!(m.read_ram(e + 3), 0x02, "speedX");
        assert_eq!(m.read_ram(e + 6), 0x00, "speedSubPixelY 清 0");
        assert_eq!(m.read_ram(e + 7), 0x00, "speedSubPixelX 清 0");
        assert_eq!(m.read_ram(e + 5) & 0x20, 0x00, "data05 bit5 清（解除休止）");
        assert_eq!(m.read_wram(q) & 0x0F, 0x02, "status Resting(1)→Active(2)");
    }

    /// 朝左（data05 bit0=1）⇒ 水平四量取反（asm `$81D1 @flipSpeedAndAccel`）。
    #[test]
    fn become_active_flips_horizontal_when_facing_left() {
        let mut m = Manager::default();
        m.set_in_area(0x00);
        let x = 0u8;
        let (e, q) = (0x0400u16, 0x6AF4u16);
        m.write_wram(q + 14, 0x00);
        m.write_wram(q, 0x00);
        m.write_ram(e + 9, 0x01);
        m.write_ram(e + 5, 0x09); // bit3=1（可激活）+ bit0=1（朝左）
        m.set_frame_count(0x05);
        m.set_random1(0x00);

        try_becoming_active(&mut m, x);

        assert_eq!(m.read_ram(e + 8), 0x02);
        assert_eq!(m.read_wram(q + 11), 0x00u8.wrapping_sub(0x00), "accelX 取反");
        assert_eq!(m.read_ram(e + 3), 0x00u8.wrapping_sub(0x02), "speedX 取反（0x02→0xFE）");
    }
}

#[cfg(test)]
mod tests_hurt_palette {
    use super::*;
    use crate::frame::Manager;

    /// `UpdateEnemy_Hurt ; 07:F4EE`：受伤敌**恒用调色板 0**（`@exit ; 07:F510`
    /// `$6B←$80|$00|PRIORITY`），且 `$FF` 帧终由 `ClearObjectCntrl` 收尾。
    /// 录像 f2137 实证：旧形从不写 `$6B` ⇒ 受伤爬虫按帧记录调色板 2 画
    /// （attr 0xA2 vs 0xA0，98px）。
    #[test]
    fn hurt_enemy_uses_palette_zero_and_clears_cntrl() {
        let mut m = Manager::default();
        let x = 0x10u16; // 槽 1
        m.write_wram(0x6AF4 + x, 6); // status = Hurt
        m.write_ram(0x0400 + x, 0x40); // y（屏幕内）
        m.write_ram(0x0400 + x + 1, 0x40); // x
        m.write_ram(0x0400 + x + 0x0F, 2); // hitstun
        m.enemy(slot_of(x as u8)).set_anim_frame(0x39); // animFrame（表 1）
        m.write_ram(0x005B, 0);
        super::update_enemy_hurt(&mut m, 0x10);
        assert_eq!(m.read_ram(0x006B), 0, "$FF 帧终清 ObjectCntrl");
        assert_eq!(m.read_ram(0x0400 + x + 0x0F), 1, "hitstun 递减");
        // attr 的低 2 位＝调色板：受伤径为 0x80|0x00|PRIORITY ⇒ 调色板位为 0
        let attr = m.read_ram(0x0202);
        assert_eq!(attr & 0x03, 0, "受伤敌调色板 0（attr={attr:#04X}）");
    }
}

#[cfg(test)]
mod tests_explode_regular_beam {
    use crate::frame::Manager;

    /// `ExplodeEnemy ; 07:F611`：被**普通束**打死的非 miniboss **立刻变掉落物**
    /// （status←Pickup=5，`EnemyCompleteDeath@SkipChunkyExplosion`），跳过 chunky 爆炸动画。
    /// 录像 f2151 实证：旧形一律 status=3 播 0x40 帧爆炸 ⇒ 掉落晚 ~64 帧、OAM 差 4 枚精灵。
    #[test]
    fn regular_beam_kill_becomes_pickup_immediately() {
        let mut m = Manager::default();
        let x = 0x10u16; // 槽 1
        m.write_ram(0x0400 + x + 0x0E, 0x01); // weaponAction = wa_RegularBeam
        m.write_ram(0x0400 + x + 0x0F, 0x00); // specialAttribs：非 miniboss
        m.set_random1(0x20); // ≥$10 ⇒ 有掉落
                             // 【#143 门链迁移】掉落物现在要过导弹配额门（07:DD3A `Max==Cur`、07:DD41
                             // `MaxMissiles==0`）：摆 Max>Cur 与 $687A>0，保持本测原覆盖点「束杀立刻变掉落物」。
        m.set_pickup_missile_qty_max(1);
        m.set_max_missiles(10); // MaxMissiles（typed 句柄）
        let sa = m.enemy(crate::enemy::state::slot_of(0x10)).special_attribs();
        super::explode_enemy(&mut m, 0x10, sa);
        assert_eq!(m.read_wram(0x6AF4 + x), 5, "status←Pickup（不等爆炸动画）");
        assert_eq!(m.read_ram(0x0400 + x + 0x0D), 0x60, "data0D←$60 拾取计时");
    }

    /// miniboss（specialAttribs bit6）或非普通束（如导弹 0x0B）⇒ **仍走爆炸动画**
    /// （status=3），与 asm 的 `bvs @endIf_A` / `bcs @endIf_A` 一致。
    #[test]
    fn miniboss_or_missile_kill_stays_exploding() {
        let mut m = Manager::default();
        let x = 0x10u16;
        m.write_ram(0x0400 + x + 0x0E, 0x0B); // 导弹
        m.write_ram(0x0400 + x + 0x0F, 0x00);
        let sa = m.enemy(crate::enemy::state::slot_of(0x10)).special_attribs();
        super::explode_enemy(&mut m, 0x10, sa);
        assert_eq!(m.read_wram(0x6AF4 + x), 3, "导弹杀：爆炸动画");
        let mut m2 = Manager::default();
        m2.write_ram(0x0400 + x + 0x0E, 0x01);
        m2.write_ram(0x0400 + x + 0x0F, 0x40); // miniboss
        let sa = m2.enemy(crate::enemy::state::slot_of(0x10)).special_attribs();
        super::explode_enemy(&mut m2, 0x10, sa);
        assert_eq!(m2.read_wram(0x6AF4 + x), 3, "miniboss：爆炸动画");
    }
}

#[cfg(test)]
mod tests_enemy_explosion_pool {
    use crate::frame::Manager;

    fn stage_enemy(m: &mut Manager, x: u16) {
        m.write_ram(0x0400 + x, 0x50); // y
        m.write_ram(0x0400 + x + 1, 0x80); // x
        m.write_wram(0x6AF4 + x + 14, 0); // type
        m.write_ram(0x0400 + x + 0x0E, 0x0B); // weaponAction＝导弹（走爆炸动画）
    }

    /// `ExplodeEnemy` 尾件（07:F62E-F673）：杀敌后在该池里放一个爆炸特效，
    /// 位置三字节抄自敌槽；单爆 quantity=0、miniboss quantity=3。
    #[test]
    #[rustfmt::skip]
    fn explode_enemy_spawns_explosion_slot() {
        let mut m = Manager::default();
        let x = 0x10u16;
        stage_enemy(&mut m, x);
        let sa = m.enemy(crate::enemy::state::slot_of(x as u8)).special_attribs();
        super::explode_enemy(&mut m, x as u8, sa);
        assert_eq!(m.read_wram(0x6AF4 + 0xC0), 1, "池槽 0 status←Active");
        assert_eq!(m.read_ram(0x04C0), 0x50, "y 抄自敌槽");
        assert_eq!(m.read_ram(0x04C1), 0x80, "x 抄自敌槽");
        assert_eq!(m.read_ram(0x04C6), 0x0A, "delay←$0A");
        assert_eq!(m.read_ram(0x04C7), 0x00, "单爆 quantity=0");
        assert_eq!(m.read_wram(0x6AF4 + 0xC6), 0x43, "animIndex＝AreaExplosionAnimIndex（Brinstar $43）");
    }

    /// miniboss（specialAttribs bit6）⇒ quantity=3（三连爆）。
    #[test]
    fn miniboss_spawns_triple_explosion() {
        let mut m = Manager::default();
        let x = 0x10u16;
        stage_enemy(&mut m, x);
        m.write_ram(0x0400 + x + 0x0F, 0x40);
        let sa = m.enemy(crate::enemy::state::slot_of(x as u8)).special_attribs();
        super::explode_enemy(&mut m, x as u8, sa);
        assert_eq!(m.read_ram(0x04C7), 3, "miniboss ⇒ quantity=3");
    }

    /// `UpdateEnemyExplosion ; 07:FAB4`：delay 递减；归零 ⇒ delay←$0C、quantity--；
    /// 单爆（quantity 0→$FF）当拍 `RemoveEnemy`（status 清 0）。池满时 spawn 跳过。
    #[test]
    fn explosion_lifetime_expires_and_frees_slot() {
        let mut m = Manager::default();
        m.write_wram(0x6AF4 + 0xC0, 1); // status=Active
        m.write_ram(0x04C6, 0x02); // delay
        m.write_ram(0x04C0, 0x40);
        m.write_ram(0x04C1, 0x40);
        super::update_all_enemy_explosions(&mut m);
        assert_eq!(m.read_ram(0x04C6), 0x01, "delay 递减");
        assert_eq!(m.read_wram(0x6AF4 + 0xC0), 1, "未到期仍 Active");
        super::update_all_enemy_explosions(&mut m);
        assert_eq!(m.read_ram(0x04C6), 0x0C, "delay 归零后重置 $0C");
        assert_eq!(m.read_wram(0x6AF4 + 0xC0), 0, "单爆 quantity 用尽 ⇒ RemoveEnemy");
    }

    /// 池满（4 槽都占）⇒ spawn 整段跳过，不覆盖任何槽。
    #[test]
    fn spawn_skipped_when_pool_full() {
        let mut m = Manager::default();
        for i in 0..4u16 {
            m.write_wram(0x6AF4 + 0xC0 + i * 8, 1);
        }
        let x = 0x10u16;
        stage_enemy(&mut m, x);
        let sa = m.enemy(crate::enemy::state::slot_of(x as u8)).special_attribs();
        super::explode_enemy(&mut m, x as u8, sa);
        assert_eq!(m.read_ram(0x04C0), 0x00, "槽 0 未被覆盖");
        assert_eq!(m.read_ram(0x04C6), 0x00, "槽 0 delay 未被写");
    }
}

#[cfg(test)]
mod tests_pickup_flicker {
    use super::*;
    use crate::frame::Manager;

    fn stage(m: &mut Manager, fc: u8, die_delay: u8) -> u8 {
        let x: u8 = 0x10;
        m.set_frame_count(fc);
        m.write_wram(0x6AF4 + x as u16, 0x05); // status＝Pickup
        m.write_ram(0x0400 + x as u16, 0x50); // y（屏内）
        m.write_ram(0x0400 + x as u16 + 1, 0x60); // x（屏内）
        m.enemy(slot_of(x as u8)).set_radius_y(0x08); // radiusY
        m.enemy(slot_of(x as u8)).set_radius_x(0x08); // radiusX
        m.write_ram(0x0400 + x as u16 + 0x0D, die_delay);
        x
    }

    /// `@pickupWasNotTouched ; 07:F4D4` 尾：`lda FrameCount / and #$02 / lsr /
    /// ora #$80|OAMDATA_PRIORITY / sta ObjectCntrl` ⇒ 覆盖态在 0x80/0xA1 间每 2 帧交替
    /// （emu f2170 attr=0x21 vs rust 0x20 的成因）。
    #[test]
    fn pickup_flickers_palette_every_two_frames() {
        let mut m = Manager::default();
        let x = stage(&mut m, 0x00, 0x60);
        m.enemy(slot_of(x as u8)).set_anim_frame(0x89); // animFrame＝小能量
        super::update_enemy_pickup(&mut m, x);
        assert_eq!(m.read_ram(0x0202), 0x20, "bit1 清 ⇒ 调色板 0（+PRIORITY）");
        assert_eq!(m.read_ram(0x006B), 0x00, "帧终 ClearObjectCntrl");
        let mut m = Manager::default();
        let x = stage(&mut m, 0x02, 0x60);
        m.enemy(slot_of(x as u8)).set_anim_frame(0x89);
        super::update_enemy_pickup(&mut m, x);
        assert_eq!(m.read_ram(0x0202), 0x21, "bit1 置 ⇒ 调色板 1（$80|$20|1）");
    }

    /// 拾取触碰 → ROM `jmp SFX_MissilePickup ;$F4B7`/`jmp SFX_EnergyPickup ;$F49D`
    /// ⇒ `$0681`（SFXSQ1InitFlags）bit7/bit6。改前两分支直接 return，位从不置。
    #[test]
    fn pickup_touch_sets_sfx_sq1_init_bits() {
        let mut m = Manager::default();
        let x = stage(&mut m, 0x00, 0x60);
        m.enemy(slot_of(x)).set_anim_frame(0x80); // MissilePickup
        m.enemy(slot_of(x)).set_is_hit(0x24);
        super::update_enemy_pickup(&mut m, x);
        assert_eq!(m.sq1_init_flags() & 0x80, 0x80, "导弹拾取须置 $0681 bit7");
        let mut m = Manager::default();
        let x = stage(&mut m, 0x00, 0x60);
        m.enemy(slot_of(x)).set_anim_frame(0x89); // 大能量
        m.enemy(slot_of(x)).set_is_hit(0x24);
        super::update_enemy_pickup(&mut m, x);
        assert_eq!(m.sq1_init_flags() & 0x40, 0x40, "能量拾取须置 $0681 bit6");
    }

    /// `lda FrameCount / and #$03 / bne @endIf_D` ⇒ data0D **每 4 帧**才递减一次。
    #[test]
    fn pickup_die_delay_ticks_every_four_frames() {
        for (fc, want) in [(0u8, 0x5Fu8), (1, 0x60), (2, 0x60), (3, 0x60)] {
            let mut m = Manager::default();
            let x = stage(&mut m, fc, 0x60);
            super::update_enemy_pickup(&mut m, x);
            assert_eq!(m.read_ram(0x0400 + x as u16 + 0x0D), want, "FrameCount={fc}");
        }
    }
}

#[cfg(test)]
mod tests_b3_common_paths {
    //! B3 落地（`docs/spec/enemy-common.md`）：三条路径的字段级单测。
    //! 断言到 `Ens.animFrame/animDelay/animIndex/x/y/isHit/weaponAction` 与 `ObjectCntrl`，
    //! 不测「不 panic」——每例都钉住写入的目标字段与值。
    use super::*;
    use crate::enemy::state::EnemyStatus;
    use crate::frame::Manager;

    /// 建一个「干净槽 1（x=0x10）、Brinstar、位置在屏幕中央」的 Manager。
    fn stage(m: &mut Manager) {
        // 走 typed 面（arch-coupling 只放行 typed 字段/域句柄）。
        m.set_in_area(0x00); // Brinstar
        m.enemy(slot_of(0x10)).set_y(0x40);
        m.enemy(slot_of(0x10)).set_pos_x(0x40);
        m.enemy(slot_of(0x10)).set_enemy_type(2);
    }

    /// ① animation 路径：`animDelay=0` ⇒ 写入入口 A 作为新延时，并取 `animIndex` 指向的帧；
    /// `animDelay>0` ⇒ 只递减、换帧。
    #[test]
    fn animation_path_writes_delay_frame_and_index() {
        let mut m = Manager::default();
        stage(&mut m);
        let table = game_data::assets::enemy_anim_table(0);
        m.enemy(slot_of(0x10)).set_status(EnemyStatus::Active);
        m.enemy(slot_of(0x10)).set_anim_delay(0);
        m.enemy(slot_of(0x10)).set_anim_index(0);

        update_enemy_common_no_move_anim(&mut m, 0x10, 3);

        assert_eq!(m.enemy(slot_of(0x10)).anim_delay(), 3, "animDelay←A（入口节拍）");
        assert_eq!(m.enemy(slot_of(0x10)).anim_frame(), table[0], "animFrame←table[0]");
        assert_eq!(m.enemy(slot_of(0x10)).anim_index(), 1, "animIndex 前进一格");
    }

    /// ①b 延时未到：递减 3→2 且**不换帧**（这条区分「写回 RAM」与「局部递减」）。
    #[test]
    fn animation_path_decrements_delay_without_reloading_frame() {
        let mut m = Manager::default();
        stage(&mut m);
        let table = game_data::assets::enemy_anim_table(0);
        m.enemy(slot_of(0x10)).set_status(EnemyStatus::Active);
        m.enemy(slot_of(0x10)).set_anim_delay(3);
        m.enemy(slot_of(0x10)).set_anim_index(0);
        m.enemy(slot_of(0x10)).set_anim_frame(table[0]);

        update_enemy_common_no_move_anim(&mut m, 0x10, 0);

        assert_eq!(m.enemy(slot_of(0x10)).anim_delay(), 2, "递减写回（DEC abs,X 语义）");
        assert_eq!(m.enemy(slot_of(0x10)).anim_frame(), table[0], "延时未到不换帧");
        assert_eq!(m.enemy(slot_of(0x10)).anim_index(), 0, "animIndex 不动");
    }

    /// ② velocity 路径：加速类（`L977B` bit6=1）用 `speedX` 直接积分，`enemy_move` 逐像素移动；
    /// 同一帧里 `data05.bit6` 置位则整件跳过。
    #[test]
    fn velocity_path_moves_by_speed_and_skips_on_bit6() {
        let mut m = Manager::default();
        stage(&mut m);
        let facing = game_data::assets::enemy_facing(0);
        let accel_type = (0u8..16)
            .find(|t| facing.get(*t as usize).copied().unwrap_or(0) & 0x40 != 0)
            .expect("Brinstar 应有加速类敌人");
        m.enemy(slot_of(0x10)).set_enemy_type(accel_type);
        m.enemy(slot_of(0x10)).set_status(EnemyStatus::Active);
        m.enemy(slot_of(0x10)).set_data05(0x00);
        m.enemy(slot_of(0x10)).set_speed_x(2); // speedX=2
        m.enemy(slot_of(0x10)).set_speed_subpixel_x(0);

        let x0 = m.enemy(slot_of(0x10)).pos_x();
        enemy_move(&mut m, 0x10);
        assert_eq!(
            m.enemy(slot_of(0x10)).pos_x(),
            x0.wrapping_add(2),
            "速度 2 ⇒ 右移 2 像素"
        );

        // data05.bit6（30FPS 半速帧）⇒ 整件跳过。
        m.enemy(slot_of(0x10)).set_data05(0x40);
        let x1 = m.enemy(slot_of(0x10)).pos_x();
        enemy_move(&mut m, 0x10);
        assert_eq!(m.enemy(slot_of(0x10)).pos_x(), x1, "bit6 置位帧不移动");
    }

    /// ③ noMove/noAnim 路径：不推进动画、不动位置；`status=0` 不绘制但 `isHit/weaponAction`
    /// 仍清零；tough（`specialAttribs.bit7`）在 `ObjectCntrl.bit7=0` 时写 `$A3`。
    #[test]
    fn no_move_no_anim_clears_flags_and_sets_tough_palette() {
        let mut m = Manager::default();
        stage(&mut m);
        m.enemy(slot_of(0x10)).set_status(EnemyStatus::NoEnemy);
        m.enemy(slot_of(0x10)).set_anim_delay(7);
        m.enemy(slot_of(0x10)).set_anim_frame(0x11);
        m.enemy(slot_of(0x10)).set_is_hit(1);
        m.enemy(slot_of(0x10)).set_weapon_action(5);
        m.enemy(slot_of(0x10)).set_special_attribs(0x80);
        m.set_obj_cntrl(0x00);
        let x0 = m.enemy(slot_of(0x10)).pos_x();
        let y0 = m.enemy(slot_of(0x10)).y();

        update_enemy_common_no_move_no_anim(&mut m, 0x10);

        assert_eq!(m.enemy(slot_of(0x10)).anim_delay(), 7, "noAnim 不改动画延时");
        assert_eq!(m.enemy(slot_of(0x10)).anim_frame(), 0x11, "noAnim 不改动画帧");
        assert_eq!(m.enemy(slot_of(0x10)).is_hit(), 0, "isHit 每帧清零");
        assert_eq!(m.enemy(slot_of(0x10)).weapon_action(), 0, "weaponAction 每帧清零");
        assert_eq!(m.enemy(slot_of(0x10)).pos_x(), x0, "不移动 x");
        assert_eq!(m.enemy(slot_of(0x10)).y(), y0, "不移动 y");
        assert_eq!(m.obj_cntrl(), 0x80 | 0x03 | 0x20, "tough ⇒ 调色板 3 + 优先级");
    }

    /// ③b `ObjectCntrl.bit7` 已置 ⇒ 不再重写 tough 调色板（避免每帧覆写）。
    #[test]
    fn tough_palette_not_rewritten_when_bit7_already_set() {
        let mut m = Manager::default();
        stage(&mut m);
        // status=0 ⇒ 不绘制；否则 `draw_enemy` 末件的 ClearObjectCntrl 会把本字段清 0，
        // 读不到「是否重写 tough 调色板」这一步。
        m.enemy(slot_of(0x10)).set_status(EnemyStatus::NoEnemy);
        m.enemy(slot_of(0x10)).set_special_attribs(0x80);
        m.set_obj_cntrl(0x80 | 0x0A);
        update_enemy_common_no_move_no_anim(&mut m, 0x10);
        assert_eq!(m.obj_cntrl(), 0x8A, "bit7 已置 ⇒ 保持调用方调色板");
    }
}

mod tests_chunky_explode_timer {
    use super::*;
    use crate::frame::Manager;

    /// 构置「本帧不绘制」的爆散敌：`animFrame=$FF`（blank 帧 ⇒ `DrawEnemy` 第一步就
    /// `jmp ClearObjectCntrl`），并用 `animDelay≠0` 冻住 `UpdateEnemyAnim` 的走表推进
    /// （否则它会改写 animFrame）。
    fn stage_blank_explode(m: &mut Manager, x: u8) {
        m.enemy(slot_of(x)).set_status(EnemyStatus::Explode);
        m.ens_face(x).set_anim_frame(0xFF);
        m.enemy(slot_of(x)).set_anim_delay(0xFF);
    }

    /// 【#152 契约】`UpdateEnemy_Explode ; 07:F40D` 壳**自身不碰 `$0406`**：计时
    /// `inc` 与 `cmp #$19` 全在 `DrawEnemy ; 07:DD8B` 的 place==EnPlace1 支
    /// （:6134-:6156）。本测让本帧不绘制（blank 帧）⇒ update 跑完 `$0406` 必须原样
    /// 不动。**旧形在这里 +1**，而真实路径里 `no_move_no_anim` 内部还会 draw 一次 ⇒
    /// 旧形实际每帧 +2——这正是 f1574 `$0406` emu=1/rust=0 的根因。
    #[test]
    fn update_shell_does_not_increment_chunky_timer() {
        let mut m = Manager::default();
        let x = 0x40u8;
        stage_blank_explode(&mut m, x);
        m.enemy(slot_of(x)).set_data06(0);
        update_enemy_explode(&mut m, x);
        assert_eq!(
            m.enemy(slot_of(x)).data06(),
            0,
            "update 壳不得自增（旧形 +1，叠加内部 draw ⇒ 每帧 +2）"
        );
    }

    /// 对照：`$19` 的死亡判同样属绘制面，update 壳不得提前触发。
    #[test]
    fn update_shell_does_not_complete_death_at_0x19() {
        let mut m = Manager::default();
        let x = 0x40u8;
        stage_blank_explode(&mut m, x);
        m.enemy(slot_of(x)).set_data06(0x19);
        update_enemy_explode(&mut m, x);
        assert_eq!(
            m.enemy(slot_of(x)).status_raw(),
            3,
            "$19 的 EnemyCompleteDeath 属 DrawEnemy，不在 update 壳"
        );
    }
}

/// 【#152 绘制侧 chunky 计时】asm `DrawEnemy`（07:DD8B）在 place==EnPlace1 支内
/// `inc Ens.0.chunkyExplosionTimer` → 读回 → `cmp #$19` → 相等 `jmp EnemyCompleteDeath`
/// （prg7_engine.asm:6134-6159，**inc 与死亡判都在 radius/IsObjectVisible 之前**）。
/// 旧 Rust 形把这套计时放在 `update_enemy_explode`（07:F40D 壳），本组测试钉住
/// 「计时属绘制面：draw 一次 +1、自增后 ==$19 才死、绘制不清零」。
#[cfg(test)]
mod tests_chunky_draw_inc {
    use super::*;
    use crate::frame::Manager;

    /// 构置一个**可见**的爆散敌人：x=0x40（slot 4）、animFrame=0x37
    /// （Brinstar 资产实测该帧 ctrl=0x21 ⇒ place==1，即 f1574 真实帧形态）。
    /// 可见性按 `IsObjectVisible`（prep.rs，07:DFDF）横房同名表支构置：
    /// SCROLL_DIR&$02=1、SCROLL_X=0、xpos>$radius（默认 0）、hi bit0 与 $00FF bit0 同（均 0）。
    fn staged_explode(m: &mut Manager) {
        let x = 0x40u8;
        m.enemy(slot_of(x)).set_status(EnemyStatus::Explode);
        m.ens_face(x).set_anim_frame(0x37); // place==1 帧（资产实测）
        m.set_scroll_dir(0x02); // 横滚房
        m.set_scroll_x(0x00);
        m.ens_face(x).set_y(0x30); // Ens.y
        m.ens_face(x).set_pos_x(0x50); // Ens.xpos > rx ⇒ 可见
        m.ens_face(x).set_hi(0x00); // hi bit0=0（与 $00FF 同名表）
    }

    #[test]
    fn draw_increments_chunky_timer_each_frame() {
        if !game_data::assets::ensure_ready() {
            return; // 无资产包环境：place 位来自 ROM 帧面，缺包 SKIP
        }
        let mut m = Manager::default();
        staged_explode(&mut m);
        m.enemy(slot_of(0x40)).set_data06(0);
        draw_enemy(&mut m, 0x40);
        assert_eq!(
            m.enemy(slot_of(0x40)).data06(),
            1,
            "place==1 帧 ⇒ draw 一次 +1（07:DDDF inc）"
        );
        draw_enemy(&mut m, 0x40);
        assert_eq!(m.enemy(slot_of(0x40)).data06(), 2, "再 draw 一次再 +1");
    }

    #[test]
    fn draw_reaching_0x19_completes_death() {
        if !game_data::assets::ensure_ready() {
            return;
        }
        let mut m = Manager::default();
        staged_explode(&mut m);
        // inc 后读回 cmp #$19：0x18+1==0x19 ⇒ EnemyCompleteDeath（07:DDF6-07:DDFA）。
        // 后续状态取决于 1/16 掉落判，故只断言「不再是 Explode」，不把 RNG 前提写进测试。
        m.enemy(slot_of(0x40)).set_data06(0x18);
        draw_enemy(&mut m, 0x40);
        assert_ne!(
            m.enemy(slot_of(0x40)).status_raw(),
            3,
            "自增后 $19 ⇒ EnemyCompleteDeath"
        );
    }

    /// `ExplodeEnemy`（07:F611→InitEnAnimIndex 尾 `lda #$00`）只在 spawn 时清零一次；
    /// 绘制面不得清 $0406（否则每帧回 0，永远到不了 $19）。
    #[test]
    fn draw_never_resets_chunky_timer() {
        if !game_data::assets::ensure_ready() {
            return;
        }
        let mut m = Manager::default();
        staged_explode(&mut m);
        m.enemy(slot_of(0x40)).set_data06(7);
        draw_enemy(&mut m, 0x40);
        assert_eq!(m.enemy(slot_of(0x40)).data06(), 8, "draw 只 inc（7→8），不清零");
    }

    /// 端到端：`update_enemy_explode`（07:F40D 壳）一次 ⇒ `$0406` 只 +1。
    /// 旧形壳内 +1 再加 `no_move_no_anim` 内部 draw 的 +1 = **每帧 +2**——本测是
    /// f1574 `$0406` emu=1/rust=0 的直接回归。用 `animDelay≠0` 冻住走表推进，
    /// 保证 draw 读到的是构置的 place==1 帧（0x37）。
    #[test]
    fn update_path_increments_once_per_frame() {
        if !game_data::assets::ensure_ready() {
            return;
        }
        let mut m = Manager::default();
        staged_explode(&mut m);
        m.enemy(slot_of(0x40)).set_anim_delay(0xFF); // 冻住 UpdateEnemyAnim 走表
        m.enemy(slot_of(0x40)).set_data06(0);
        update_enemy_explode(&mut m, 0x40);
        assert_eq!(m.enemy(slot_of(0x40)).data06(), 1, "一帧一次 update ⇒ +1（旧形 +2）");
        update_enemy_explode(&mut m, 0x40);
        assert_eq!(m.enemy(slot_of(0x40)).data06(), 2, "两帧 ⇒ 2");
    }

    /// 【#152 spawn 不清 `$0406`】`LoadEnemy ; 07:EB06` 的 LEB4D 只写
    /// y/x/status/isHit/hi（+data05/delay/data0D/health），全径无 `$0406` 写点——
    /// f1573→f1574 的残值 1 正是跨 spawn 保留的。本测走**公开真实房流**
    /// `draw_room`（含敌装载），先给敌池 12 槽播种 `$0406=0x2A`，装载后必须原样。
    #[test]
    fn room_spawn_does_not_clear_chunky_timer() {
        if !game_data::assets::ensure_ready() {
            return;
        }
        let mut m = Manager::default();
        for slot in 0..12u8 {
            m.ens_face(slot * 16).set_data06(0x2A);
        }
        assert!(
            crate::world::room_draw::draw_room(&mut m, 5),
            "Brinstar 房 5 应能装载（world/tests.rs 同口径）"
        );
        for slot in 0..12u8 {
            assert_eq!(
                m.ens_face(slot * 16).data06(),
                0x2A,
                "spawn 不得清写敌槽 {slot} 的 $0406"
            );
        }
    }

    /// 爆散池槽（x≥0xC0，8 步长）走同一 `draw_at`：规格 §2.4 的折中是**通用写法照常
    /// inc**，只在 `t==$19` 时把死亡调用护栏在 `x<0xC0`——因为 `enemy_complete_death`
    /// 用 `slot_of(x)`（x/16），`slot_of(0xC0)=12` 且 `$0400+$C0` 恰是**敌槽 12** 的
    /// 地址，不护栏就会把敌槽 12 误杀。
    #[test]
    fn explosion_pool_draw_incs_but_does_not_kill_enemy_slot12() {
        if !game_data::assets::ensure_ready() {
            return;
        }
        let mut m = Manager::default();
        m.ens_face(0xC0).set_anim_frame(0x37); // 池 slot0，place==1 形态（同敌池实测帧）
        m.ens_face(0xC0).set_data06(0x18);
        // 若没有 `x<0xC0` 护栏，`enemy_complete_death` 会用 `slot_of(0xC0)=12`
        // 调 `mem.enemy(12)` ⇒ 越界 `debug_assert` panic。所以「不 panic」本身就是断言。
        draw_explosion(&mut m, 0);
        assert_eq!(
            m.ens_face(0xC0).data06(),
            0x19,
            "池同样走通用 inc（$18 → $19），但死亡调用被 x<0xC0 护栏挡住"
        );
    }
}

#[cfg(test)]
mod tests_mini_boss_kill {
    use super::*;
    use crate::frame::Manager;

    const IN_AREA_ADDR: u16 = 0x0074; // `InArea`（constants_ram.asm:627）

    fn area(m: &mut Manager, v: u8) {
        m.write_ram(IN_AREA_ADDR, v);
    }

    /// `LDD75 ; 07:DD75`：Kraid（InArea 低半字节=2）死亡 ⇒ `y=1`、
    /// `$687B←1`（闪烁选择子）、`$0108←2`、导弹/上限各 +75；且**不转掉落物**。
    #[test]
    fn kraid_kill_writes_statue_blink_and_missiles() {
        let mut m = Manager::default();
        let x = 0x40u8;
        area(&mut m, 0x02);
        m.enemy(slot_of(x)).set_status(EnemyStatus::Explode);
        m.enemy(slot_of(x)).set_prev_status(0x41); // Resting | bit6（小 Boss 位）
        m.set_missile_count(10);
        m.write_wram(STATUE_STATUS_BASE, 20);
        enemy_complete_death(&mut m, x);
        assert_eq!(m.statue_status_word(0), 1, "Kraid $687B←1（不是 bit7）");
        assert_eq!(m.statue_status_word(1), 0, "Ridley 槽不受影响");
        assert_eq!(m.read_ram(MINI_BOSS_KILL_DELAY), 2, "MiniBossKillDelayFlag←InArea&$0F");
        assert_eq!(m.missile_count(), 85, "10+75");
        assert_eq!(m.read_wram(STATUE_STATUS_BASE), 95, "20+75");
        assert_eq!(
            m.enemy(slot_of(x)).status_raw(),
            EnemyStatus::NoEnemy.to_byte(),
            "LDD5B 非 Tourian ⇒ RemoveEnemy"
        );
    }

    /// `set_statue_status_offset` 保留 asm 的「基址 + y」形式：y=1→$687B、y=2→$687C、
    /// y=0→$687A（MaxMissiles）。旧形 `(y - 1) as u8` 在 y=0 时 debug 下溢 panic，
    /// 本测钉住「不 panic 且写 $687A」的 ROM 语义。
    #[test]
    fn statue_status_offset_keeps_base_plus_y_without_underflow() {
        let mut m = Manager::default();
        m.set_statue_status_offset(1, 0xAA);
        m.set_statue_status_offset(2, 0xBB);
        assert_eq!(m.statue_status_word(0), 0xAA, "y=1 ⇒ $687B");
        assert_eq!(m.statue_status_word(1), 0xBB, "y=2 ⇒ $687C");
        m.set_statue_status_offset(0, 0xCC);
        assert_eq!(m.read_wram(STATUE_STATUS_BASE), 0xCC, "y=0 ⇒ $687A（不夹取）");
    }

    /// Ridley（InArea 低半字节=4）⇒ `y=2`、`$687C←2`。
    #[test]
    fn ridley_kill_writes_own_statue_slot() {
        let mut m = Manager::default();
        let x = 0x40u8;
        area(&mut m, 0x04);
        m.enemy(slot_of(x)).set_status(EnemyStatus::Explode);
        m.enemy(slot_of(x)).set_prev_status(0x42);
        enemy_complete_death(&mut m, x);
        assert_eq!(m.statue_status_word(1), 2, "Ridley $687C←2");
        assert_eq!(m.statue_status_word(0), 0, "Kraid 槽不受影响");
    }

    /// `asl / bmi` 判的是 **bit6**（小 Boss 位）：只带 bit7（$80，未证语义）的普通敌
    /// 死亡时走原掉落径，绝不碰雕像/加成。
    #[test]
    fn bit7_only_non_miniboss_uses_pickup_path() {
        let mut m = Manager::default();
        let x = 0x40u8;
        area(&mut m, 0x02);
        m.enemy(slot_of(x)).set_status(EnemyStatus::Explode);
        m.enemy(slot_of(x)).set_prev_status(0x81); // Resting | bit7（tough）
        m.set_missile_count(10);
        enemy_complete_death(&mut m, x);
        assert_eq!(m.statue_status_word(0), 0, "bit6 未置 ⇒ 不写雕像");
        assert_eq!(m.missile_count(), 10, "不加导弹");
    }
}

#[cfg(test)]
mod tests_drop_gates {
    //! 掉落门链（EnemyCompleteDeath 三门之后的配额门+大能量资格门，07:DD2A-07:DD53）。
    //! L968B 直读证据（bank n 文件偏移 16+n*0x4000+($968B-$8000)）：
    //! bank1（Brinstar，area_bank(0)=1）= `01 01 01 00 86 04 89 80 81 00 00 00 82 00 00 00`；
    //! bank3（Tourian）无任何 bit0=1 项 ⇒ 大能量资格恒败（C1，见 docs/spec/f1551-fix-plan.md §7）。
    //! 全部用 area=0x00（Brinstar）命中 bank1 表。

    use super::*;
    use crate::frame::Manager;

    const PX: u8 = 0x40;

    fn staged(area: u8, rnd: u8) -> Manager {
        let mut m = Manager::default();
        m.set_in_area(area);
        m.set_random1(rnd);
        m.enemy(slot_of(PX)).set_status(EnemyStatus::Explode);
        m.enemy(slot_of(PX)).set_prev_status(0x01); // Resting，无小 Boss 位（bit6）
        m
    }

    /// 配额门·导弹支（07:DD3D `ldy MissilePickupQtyMax / cpy Cur / beq LDD5B`）：
    /// Max==Cur（0==0）⇒ 失败 ⇒ 非 Tourian 清槽，且配额失败**不 inc** Cur。
    #[test]
    fn missile_quota_exhausted_clears_slot() {
        if !game_data::assets::ensure_ready() {
            eprintln!("SKIP：assets/metroid.pack 未就绪（rom_table_968b 需要它）");
            return;
        }
        let mut m = staged(0x00, 0x20); // r&7=0 ⇒ frame 0x80 导弹
        enemy_complete_death(&mut m, PX);
        assert_eq!(
            m.enemy(slot_of(PX)).status_raw(),
            EnemyStatus::NoEnemy.to_byte(),
            "导弹配额门失败 ⇒ RemoveEnemy 清槽（不留 Pickup）"
        );
        assert_eq!(m.pickup_missile_qty_cur(), 0, "配额失败不 inc Cur");
    }

    /// 配额门·能量支（07:DD4E `ldy EnergyPickupQtyMax / cpy Cur / beq LDD5B`）：
    /// Max==Cur（0==0）⇒ 失败 ⇒ 清槽，且配额失败**不 inc** Cur。
    #[test]
    fn energy_quota_exhausted_clears_slot() {
        if !game_data::assets::ensure_ready() {
            eprintln!("SKIP：assets/metroid.pack 未就绪（rom_table_968b 需要它）");
            return;
        }
        let mut m = staged(0x00, 0x21); // r&7=1 ⇒ frame 0x81 小能量
        enemy_complete_death(&mut m, PX);
        assert_eq!(
            m.enemy(slot_of(PX)).status_raw(),
            EnemyStatus::NoEnemy.to_byte(),
            "能量配额门失败 ⇒ RemoveEnemy 清槽"
        );
        assert_eq!(m.pickup_energy_qty_cur(), 0, "配额失败不 inc Cur");
    }

    /// 大能量资格门（07:DD53 `lsr Temp00 / bcs RTS_X137`）：
    /// 过配额（Max=2≠Cur=1）但 `L968B[bank1][3]=00` ⇒ bit0=0 ⇒ 资格不符 ⇒ 清槽。
    /// **inc 在资格检查之前**（07:DD4F `inc EnergyPickupQtyCur`）⇒ 失败时 Cur 已 +1。
    #[test]
    fn big_energy_eligibility_denied_clears_slot() {
        if !game_data::assets::ensure_ready() {
            eprintln!("SKIP：assets/metroid.pack 未就绪（rom_table_968b 需要它）");
            return;
        }
        let mut m = staged(0x00, 0x22); // r&7=2 ⇒ frame 0x89 大能量
        m.set_pickup_energy_qty_max(2); // Max=2 ≠ Cur=1 ⇒ 过配额
        m.set_pickup_energy_qty_cur(1); // 显式置 Cur=1（默认 0；锚定 inc 发生）
        m.enemy(slot_of(PX)).set_enemy_type(3); // bank1[3]=00 ⇒ bit0=0
        enemy_complete_death(&mut m, PX);
        assert_eq!(
            m.enemy(slot_of(PX)).status_raw(),
            EnemyStatus::NoEnemy.to_byte(),
            "大能量资格不符 ⇒ RemoveEnemy 清槽"
        );
        assert_eq!(
            m.pickup_energy_qty_cur(),
            2,
            "inc 先于资格检查（07:DD4F）⇒ 失败时 Cur 已 +1"
        );
    }

    /// 资格放行正例：`L968B[bank1][0]=01` ⇒ bit0=1 ⇒ `bcs RTS_X137` ⇒ 保持 Pickup。
    #[test]
    fn big_energy_eligibility_granted_keeps_pickup() {
        if !game_data::assets::ensure_ready() {
            eprintln!("SKIP：assets/metroid.pack 未就绪（rom_table_968b 需要它）");
            return;
        }
        let mut m = staged(0x00, 0x22); // r&7=2 ⇒ frame 0x89
        m.set_pickup_energy_qty_max(3); // Max=3 ≠ Cur=1 ⇒ 过配额
        m.set_pickup_energy_qty_cur(1); // 显式置 Cur=1（默认 0；锚定 inc=1→2）
        m.enemy(slot_of(PX)).set_enemy_type(0); // bank1[0]=01 ⇒ bit0=1
        enemy_complete_death(&mut m, PX);
        assert_eq!(
            m.enemy(slot_of(PX)).status_raw(),
            EnemyStatus::Pickup.to_byte(),
            "资格放行 ⇒ 保持 Pickup"
        );
        assert_eq!(m.enemy(slot_of(PX)).anim_frame(), 0x89, "大能量帧不变");
        assert_eq!(m.pickup_energy_qty_cur(), 2, "inc Cur=1→2");
    }

    /// 导弹支放行正例：Max=1≠Cur=0 且 MaxMissiles=$687A>0 ⇒ inc Cur 后保持 Pickup。
    ///（07:DD41 `lda MaxMissiles / beq LDD5B`、07:DD4B `inc MissilePickupQtyCur`）
    #[test]
    fn missile_gate_passed_increments_cur() {
        if !game_data::assets::ensure_ready() {
            eprintln!("SKIP：assets/metroid.pack 未就绪（rom_table_968b 需要它）");
            return;
        }
        let mut m = staged(0x00, 0x20); // r&7=0 ⇒ frame 0x80 导弹
        m.set_pickup_missile_qty_max(1); // Cur=0 ⇒ 过配额
        m.set_max_missiles(5); // MaxMissiles=$687A（constants_ram.asm:1234 族）
        enemy_complete_death(&mut m, PX);
        assert_eq!(
            m.enemy(slot_of(PX)).status_raw(),
            EnemyStatus::Pickup.to_byte(),
            "两道导弹判据都过 ⇒ 保持 Pickup"
        );
        assert_eq!(m.pickup_missile_qty_cur(), 1, "inc MissilePickupQtyCur");
    }
}

#[cfg(test)]
mod tests_f1658_resting_clear {
    //! f1658 `$0426`（Ens.2 movementInstrIndex）修复的契约测试（#176）。
    //!
    //! ROM `UpdateEnemy_Resting ; 07:F3BE` 在 data05 bit6=0 时写
    //! `sta Ens.0.movementInstrIndex,x`（机器码 `9D 06 04` @ `07:F3C9`，写 **$0406**），
    //! 不写 `$0407`（`07:F3CC` 是紧随其后的 `sta $040A,x`）。
    //! 旧实现误写成 `set_speed_subpixel_x(0)`（`$0407`）⇒ `$0406` 旧值 0x11 残留到 f1658。
    use super::*;
    use crate::frame::Manager;

    const X: u8 = 0x40; // 槽 4（x 必须是 16 的倍数）

    fn staged(data05: u8) -> Manager {
        let mut m = Manager::default();
        m.set_in_area(0x00);
        let slot = slot_of(X);
        m.enemy(slot).set_status(EnemyStatus::Resting);
        m.enemy(slot).set_data05(data05);
        m.enemy(slot).set_data06(0x11); // 残留的 movementInstrIndex
        m.enemy(slot).set_speed_subpixel_x(0x2A); // 不得被 Resting 清零
        m
    }

    /// bit6=0 ⇒ 清 `$0406`；`$0407` 不是本件序要写的字段。
    #[test]
    fn resting_clears_movement_instr_index_not_subpixel_x() {
        let mut m = staged(0x00);
        enemy_resting(&mut m, X);
        assert_eq!(m.enemy(slot_of(X)).data06(), 0, "07:F3C9 必须清 $0406");
        assert_eq!(
            m.enemy(slot_of(X)).speed_subpixel_x(),
            0x2A,
            "ROM 此件序不写 $0407；旧实现把它清零是错字段"
        );
    }

    /// bit6=1（30fps 半速帧）⇒ 整个初始化跳过，两个字段都不动。
    #[test]
    fn resting_bit6_set_clears_neither() {
        let mut m = staged(0x40);
        enemy_resting(&mut m, X);
        assert_eq!(m.enemy(slot_of(X)).data06(), 0x11, "bit6 set ⇒ 不清 $0406");
        assert_eq!(m.enemy(slot_of(X)).speed_subpixel_x(), 0x2A, "bit6 set ⇒ 不动 $0407");
    }
}
