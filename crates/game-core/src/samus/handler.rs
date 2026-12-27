//! Samus 状态机脊柱（bank07:CC0D 族；task-25 首件——先立脊柱后填肉范式③）。
//!
//! **asm 内容锚+结构互核注**（施工令②精化版）——
//! refs/m1disasm/SRC/prg7_engine.asm `UpdateSamus: ; 07:CC0D`（`ldx #$00/stx PageIndex`/
//! `inx/stx IsSamus`/`jsr GoSamusHandler`/`dec IsSamus`/`rts`）+ `GoSamusHandler: ;
//! 07:CC1A`（`lda Samus.status/bmi SamusStand`（bit7=站立）/`jsr JumpEngine`（$C27C
//! 表分派）/10 项 `.word` 表）。
//!
//! **结构互核注**：①10 态分发表=GoMainRoutine/title 31 项同构法第三次用（脊柱范式）
//! ②`bmi` 位 7=站立旗（Samus.status 位语义——Object 结构 $0300 面 status 注
//! 「0=object slot not in use」+位 7 站立扩展）③JumpEngine 内联表返回址读栈（`pla`×2）
//! ——栈面一层，域形=match 分派复刻。
//!
//! R-mv 挂点（spec 源=docs/spec/samus-movement.md）：状态转移=规则触发面。
//!
//! 地址面：PageIndex=$4B/IsSamus=$55（constants_ram 内容锚）；Samus.status=$0300
//! （Object 结构首字段——constants_ram `.struct Object` 内容锚）。

use crate::ram_map::SAMUS_STATUS;
use crate::state::Manager; // G11 破环：类型层直取（原经 frame/）

/// Samus 处理态（GoSamusHandler 表序自证——asm `.word` 10 项）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SamusHandler {
    /// $CC36 站立（含位 7 站立旗直入）。
    Stand,
    /// $CCC2 奔跑。
    Run,
    /// $D002 跳跃。
    Jump,
    /// $D0E1 滚动。
    Roll,
    /// $D198 上指。
    PntUp,
    /// $D3A8 门内滚动。
    Door,
    /// $D002 上指跳跃（表第 7 项——与 Jump 同标的 asm 侧）。
    JumpPntUp,
    /// $D41A 死亡。
    Dead,
    /// $D41F 二次死亡。
    Dead2,
    /// $D423 电梯。
    Elevator,
}

impl SamusHandler {
    /// 表序→态（GoSamusHandler `.word` 序自证）。
    pub fn from_index(i: u8) -> Option<Self> {
        Some(match i {
            0 => Self::Stand,
            1 => Self::Run,
            2 => Self::Jump,
            3 => Self::Roll,
            4 => Self::PntUp,
            5 => Self::Door,
            6 => Self::JumpPntUp,
            7 => Self::Dead,
            8 => Self::Dead2,
            9 => Self::Elevator,
            _ => return None,
        })
    }

    /// 态→处理件址（fail-loud 引爆面——各状态处理族随 move 相队列填）。
    pub fn handler_addr(self) -> &'static str {
        match self {
            Self::Stand => "bank07:CC36",
            Self::Run => "bank07:CCC2",
            Self::Jump | Self::JumpPntUp => "bank07:D002",
            Self::Roll => "bank07:D0E1",
            Self::PntUp => "bank07:D198",
            Self::Door => "bank07:D3A8",
            Self::Dead => "bank07:D41A",
            Self::Dead2 => "bank07:D41F",
            Self::Elevator => "bank07:D423",
        }
    }
}

/// UpdateSamus（asm :2705 内容锚）：PageIndex=0/IsSamus=1→处理→IsSamus=0。
pub fn update_samus(mem: &mut Manager) {
    mem.set_page_index(0); // `ldx #$00/stx PageIndex`
    mem.set_is_samus(true); // `inx/stx IsSamus`
    go_samus_handler(mem);
    mem.set_is_samus(false); // `dec IsSamus`
}

/// GoSamusHandler 分发壳（asm :2716 族内容锚）：status 位 7=站立直入；否则表序分派。
pub fn go_samus_handler(mem: &mut Manager) {
    let status = mem.samus().status_raw();
    let handler = if status & 0x80 != 0 {
        SamusHandler::Stand // `bmi SamusStand`
    } else {
        match SamusHandler::from_index(status & 0x0F) {
            Some(h) => h,
            None => crate::unported!("bank07:CC1A-index"), // 表外索引（0x0A-0x0F）
        }
    };
    // 【r26 接线】dispatch→处理器族（9 件已在——旧恒爆桩清）
    match handler {
        SamusHandler::Stand => samus_stand(mem),
        SamusHandler::Run => samus_run(mem),
        SamusHandler::Jump => samus_jump(mem),
        SamusHandler::JumpPntUp => samus_jump(mem), // asm 表 6=SamusJump 同件（上指跳！）
        SamusHandler::Roll => samus_roll(mem),
        SamusHandler::PntUp => samus_pnt_up(mem),
        SamusHandler::Door => samus_door(mem),
        SamusHandler::Dead => samus_dead(mem),
        SamusHandler::Dead2 => samus_dead2(mem),
        SamusHandler::Elevator => samus_elevator(mem),
    }
}

/// SamusRun 处理件（**字节自证**——10 态肉批2；asm :CCC2）：
/// 跳跃动画状态机（`ldy SamusJumpDsplcmnt/bit Samus.speedY($308)`）：
/// 下落（bit7=0）：位移<$18→unspin（anim=$0C）；上升（bit7=1）：位移≥$18→salto（$0E，
/// 若现 anim≠$20 JumpFire）→≥$20 时 UP 按→JumpPntUp（$35）+A 未按→StopVertMovement。
/// 字节自证（CCC2 区逐字）：anim 常量 $0C=Jump/$20=JumpFire/$0E=Salto/$35=JumpPntUp。
/// 尾段（CD02+run 动画/movement）+StopVertMovement（D147）=桩（随队列填）。

/// ObjAnim_SamusRun/SamusJump（ObjectAnimIndexTbl $8572 基——common_sprite_data
/// 表址实证（A 级）：Run=$8572→**0x00**/Front=$8576→0x04/Stand=$8579→0x07/Jump=$857E→
/// **0x0C**/Salto=$8580→0x0E/JumpPntUp=$85A7→0x35/**RunPntUp=$85A9→0x37**）。
const OBJ_ANIM_SAMUS_RUN: u8 = 0x00;
const OBJ_ANIM_SAMUS_FRONT: u8 = 0x04;
const OBJ_ANIM_SAMUS_STAND: u8 = 0x07;
const OBJ_ANIM_SAMUS_JUMP: u8 = 0x0C;
const OBJ_ANIM_SAMUS_SALTO: u8 = 0x0E;
const OBJ_ANIM_SAMUS_RUN_JUMP: u8 = 0x13;
const OBJ_ANIM_SAMUS_ROLL: u8 = 0x16;
const OBJ_ANIM_SAMUS_JUMP_PNT_UP: u8 = 0x35;
const OBJ_ANIM_SAMUS_PNT_UP: u8 = 0x27;
const OBJ_ANIM_SAMUS_RUN_PNT_UP: u8 = 0x37;

/// SetSamusRunAccel（**asm 内容锚** `: 07:CCB7`——r26）：SamusAccelX←RunAccelerationTbl[x]
/// （右=$30/左=$D0——$CCC0）。
/// `RunAccelerationTbl ; 07:CCC0`（`prg7_engine.asm:2851`）= `.byte $30 / $D0`，按 `SamusDir`
/// 索引（0=右 1=左）。ROM `bank7:CCC0` 实测 `30 D0`。旧形把两值写死成 `if x==0 {0x30} else {0xD0}`，
/// 与表等价但**没有表可核**——复核 097733e1 的 P3③ 要求断言取自表，故按 asm 落表。
const RUN_ACCELERATION_TBL: [u8; 2] = [0x30, 0xD0];

fn set_samus_run_accel(mem: &mut Manager, x: u8) {
    let v = RUN_ACCELERATION_TBL[x as usize & 1];
    mem.samus().set_accel_x(v as i8);
}

/// SamusRun_CheckHorzMovementMidair（**asm 内容锚** `: 07:CF88`——r26 全件）：
/// Joy1(RIGHT|LEFT)⇒BitScan→SetSamusRunAccel→（上行/空翻返）→SamusDir+SetSamusAnim
/// （Table06=Jump 动画族）；无键⇒中立跳族（上行/落地/非中立跳返→StopHorzMovement）。
fn samus_run_check_horz_movement_midair(mem: &mut Manager) {
    use button::*;
    let joy = mem.joy1_status();
    let input = joy & (RIGHT | LEFT);
    if input != 0 {
        let x = bit_scan(input);
        set_samus_run_accel(mem, x);
        let ay = mem.samus().accel_y() as u8;
        if ay & 0x80 != 0 {
            return;
        }
        if mem.samus().anim_reset_index() == OBJ_ANIM_SAMUS_SALTO {
            return;
        }
        mem.set_samus_dir(x); // stx SamusDir
                              // 【卡 E D1（animi-divergence-collide-f800.md §11）】asm CF88 pressed 尾
                              // （prg7_engine.asm:3404-3409）：`stx SamusDir / lda Table06+1,x / jmp SetSamusAnim`
                              // ——Table06（:3566-3568）=**0x0C×3**（ObjAnim_SamusJump 三连）⇒ **SetSamusAnim
                              // 全形**（CF6B：reset←A/index←A/delay←0）**每下落帧**（emu probe_mem 写点实录
                              // cardi-f798probe.probe.jsonl caller=CD16 逐帧($0305←0C,$0306←0C,$0304←0)）。
                              // goal-轮77 曾误把 samL04 reset-only 形搬进本件（samL04 真身=samus_run 空中径
                              // :244-247 另折）——全形 delay←0 才使同帧 CD6D 走表 wrap 到 JUMP 稳态（卡 A 靶）。
        mem.samus().set_anim_reset_index(OBJ_ANIM_SAMUS_JUMP);
        mem.samus().set_anim_index(OBJ_ANIM_SAMUS_JUMP);
        mem.samus().set_anim_delay(0);
        return;
    }
    let ay = mem.samus().accel_y() as u8;
    if ay & 0x80 != 0 || ay == 0 {
        return;
    }
    if mem.samus().anim_reset_index() != OBJ_ANIM_SAMUS_JUMP {
        return;
    }
    // StopHorzMovement（$CFB7）
    mem.samus().set_accel_x(0);
    mem.samus().set_speed_x(0);
    mem.samus().set_speed_sub_pixel_x(0);
}

/// LCF2E（**asm 内容锚** `: 07:CF2E`——r26）：Samus.isHit 判（固实实体接触）→贴墙反应。
fn solid_entity_response(mem: &mut Manager) {
    // 【goal-r13】SamusIsHit=$030A（constants_ram:228）——旧形误读 $0308（=speedY_I）。
    let ishit = mem.samus().is_hit(); // typed 访问器
    if (ishit >> 1) & 0x02 == 0 {
        return; // 未触固实实体——RTS_X014
    }
    // 贴墙反应（asm CF2E）：触左（bit0=0）且 accelX>=0⇒StopHorzMovement；触右且 accelX<0⇒同。
    let accel_x = mem.samus().accel_x() as u8;
    let touched_right = ishit & 0x01 != 0;
    if touched_right {
        if accel_x & 0x80 == 0 {
            return; // 触右且加速右——RTS_X014
        }
    } else {
        if accel_x & 0x80 != 0 {
            return; // 触左且加速左——RTS_X014
        }
    }
    // StopHorzMovement（CF55 族）：清水平动量
    mem.samus().set_accel_x(0);
    mem.samus().set_speed_x(0);
    mem.samus().set_speed_sub_pixel_x(0);
}

/// SamusRun（**asm 内容锚** `SamusRun: ; 07:CCC2`）——**地面/空中双径**
/// （`lda SamusAccelY/beq samL07`）：
/// · 空中径（samL01-06）：跳/落动画切（Jump/Salto/JumpPntUp）+samL04 run→jump 动画切
///   （**仅空中**）→三件（CF88/D09C/CF2E）→animDelay←2。
/// · 地面径（samL07-12）：SetSamusRunAccel+**SamusRun_SetAnim（CDBF——run 动画置位）**
///   +走 SFX 节拍+LCF2E+JUMP 起跳（LCD40）/FIRE（CDD7）/无键停跑（CF55）/转身（CC98）
///   →animDelay←3。
/// 【贴图根修】（2026-10-26 渲染目检：金腿跑动 run 动画/我方错播 jump）——旧形无条件跑
/// 空中径（samL04 run→jump 切）致地面跑动贴图错。asm 表址定谳（common_sprite_data）。
pub fn samus_run(mem: &mut Manager) {
    use button::*;
    let accel_y = mem.samus().accel_y() as u8;
    if accel_y != 0 {
        // ==== 空中径（samL01-06）====
        let disp = mem.samus().jump_displacement();
        let speed_y_i = mem.samus().speed_y() as u8;
        if speed_y_i & 0x80 == 0 {
            // 下落：位移<$18→unspin（Jump 动画）
            if disp < 0x18 {
                mem.samus().set_anim_reset_index(OBJ_ANIM_SAMUS_JUMP);
            }
        } else {
            // 上升：≥$18→salto（若现≠JumpFire）
            if disp >= 0x18 {
                if mem.samus().anim_reset_index() != 0x20 {
                    mem.samus().set_anim_reset_index(OBJ_ANIM_SAMUS_SALTO);
                }
                if disp >= 0x20 {
                    if mem.joy1_status() & UP != 0 {
                        mem.samus().set_anim_reset_index(OBJ_ANIM_SAMUS_JUMP_PNT_UP);
                    }
                    if mem.joy1_status() & A == 0 {
                        super::physics::stop_vert_movement(mem); // D147（已全折）
                    }
                }
            }
        }
        // samL04（CD02）：run 动画⇒jump 动画切（**仅空中径**——地面径不过此件！）
        if mem.samus().anim_reset_index() == OBJ_ANIM_SAMUS_RUN {
            mem.samus().set_anim_reset_index(OBJ_ANIM_SAMUS_JUMP);
        }
        // samL05（CD0E）：熔岩跳判
        if mem.in_lava() != 0 && mem.joy1_change() & 0x80 != 0 {
            // LCD40（:3110（audit（D002 族）））：SetSamusJump+SamusHorzSpeedMax←$12
            // +SetSamusData_3FrameAnimDelay（熔岩跳（三件全在（2026-10-28 端口）））
            set_samus_jump(mem);
            mem.samus().set_horz_speed_max(0x12);
            mem.samus().set_anim_delay(3);
        }
        // samL06（CD16）：三件+animDelay 初值 A=2（`lda #$02/bne SetSamusData`——
        // UpdateObjAnim 经 A 取初值（DC8F `sta animDelay`）！禁事后覆写 $304（掐死递减）。
        samus_run_check_horz_movement_midair(mem); // CF88
        samus_jump_check_fire(mem); // D09C
        solid_entity_response(mem); // CF2E
        mem.regs.a = 2;
        super::physics::set_samus_data(mem); // CD6D（物理链会师）
        return;
    }
    // ==== 地面径（samL07-12）====
    if !mem.samus().on_elevator() {
        set_samus_run_accel(mem, mem.samus_dir()); // CCB7
    }
    // samL08：SamusRun_SetAnim（CDBF——run 动画置位；aim 变⇒尾跳 3 帧延迟径）
    if samus_run_set_anim(mem) {
        mem.regs.a = 3;
        super::physics::set_samus_data(mem);
        return;
    }
    // 走 SFX 节拍（CD2B——WalkSoundDelay dec→归零重载 9+SFX_SamusWalk）。
    // 【占位臂记账】SFX 件（B 声音包随件）：计数面保留在真址 `$53`。
    walk_sound_tick(mem);
    // samL09：LCF2E（固实实体反应）
    solid_entity_response(mem);
    // JUMP 判（CD39：`lda Joy1Change/bpl samL10`）⇒LCD40 起跳
    if mem.joy1_change() & 0x80 != 0 {
        set_samus_jump(mem); // CFC3（动画+位移/速面）
        mem.samus().set_horz_speed_max(0x12);
        mem.regs.a = 3;
        super::physics::set_samus_data(mem);
        return;
    }
    // FIRE 判（CD4B：`ora Joy1Retrig/asl/bpl`——bit6（B 键族））⇒SamusRun_Fire（CDD7）
    // 【打不死根修（2026-11-01 自跑实证 sc-shoot-kill：全程 $03D0=0——弹从未生成！）】
    // 旧形=占位臂记账（不发射）⇒跑动开火死。正解=FireSamusProjectile（D1EE）+RunFire 动画。
    if (mem.joy1_change() | mem.joy1_retrig()) & 0x40 != 0 {
        fire_samus_projectile(mem); // D1EE（SamusRun_Fire :3055-3057 `jsr FireSamusProjectile`）
                                    // RunFire 动画（:3058-3063）：¬UP⇒animIndex←RunFire(0x22（$8594-$8572）)
        if mem.joy1_status() & UP == 0 {
            mem.samus().set_anim_index(0x22);
        }
    }
    // samL11：无方向键⇒SetSamusStand（CF55——停跑站姿；无脚步件 CF5D 折叠（SFX 随件））
    let input = mem.joy1_status() & (RIGHT | LEFT);
    if input == 0 {
        set_samus_stand_no_footstep(mem);
        mem.regs.a = 3;
        super::physics::set_samus_data(mem);
        return;
    }
    // samL12：BitScan→方向判⇒转身（SetSamusRun——CC98）
    let x = bit_scan(input);
    if x != mem.samus_dir() {
        mem.set_samus_dir(x);
        set_samus_run(mem); // CC98（转身：Front 动画过渡+Run 动画+加速）
    }
    mem.regs.a = 3;
    super::physics::set_samus_data(mem); // CD6D（A=3——CD6B 尾）
}

/// SamusRun_SetAnim（**asm 内容锚** `SamusRun_SetAnim: ; 07:CDBF`）：
/// X=(Joy1Status&UP)>>3⇒anim=RunAnimationTbl[X]（Run=0x00/RunPntUp=0x37）≠animResetIndex
/// ⇒SetSamusAnim+**尾跳** SetSamusData_3FrameAnimDelay（pla/pla——跳过 samus_run 余段）。
/// 返回 true=尾跳（调用方即收链）。
/// `WalkSoundDelay`（`constants_ram.asm:568` `db ;$53`）——走路音效节拍计数器。
///
/// 地址面说明：`$53` 在 `$0000-$007F` 的 Unmodeled 区（`data/status/nes_map.json` 的
/// undeclared 段），没有 typed 域可挂；`ram_map.rs` 也无法新增常量（该文件的
/// `undeclared.refs` 按行号定位，插行会让 `nes-map` 门禁误报）。故地址收敛在本文件单点，
/// 只经下面两个 helper 访问，不散落裸字面量。
#[cfg(test)]
const WALK_SOUND_DELAY: u16 = 0x0053;

/// `07:CD2B`（`samL08` 尾件）：`dec WalkSoundDelay`（`CD2E` `C6 53 D0 07`）；
/// 归零帧重载 9（`A9 09`）并 `jsr SFX_SamusWalk`（`CD36` `20 96 CB`）。
///
/// #165：`SFX_SamusWalk`（`07:CB96` `A9 08 D0 06`）只置 `SFXNoiseInitFlags($0680)` bit3，
/// 不直接写 APU——真正发声由**下一帧 NMI** 的 SoundEngine 派发
/// `SamusWalkSFXInit($B598)`（`$400C-$400F ← 16 7F 0B 18`，软件时长 3 帧），
/// 保留 1 帧调度相位（`SoundEngine` 在 NMI、`samL08` 在主循环）。
///
/// 记账锚随之更正为 `$CB96`（原 `$CBAC` 是 `SFX_SamusJump`，`A9 02 D0 12`）。
fn walk_sound_tick(mem: &mut Manager) {
    /// `sfxNoise_SamusWalk = %00001000`（`constants.asm:149`；`07:CB96 lda #$08`）。
    const SFX_NOISE_SAMUS_WALK: u8 = 0x08;
    let wd = mem.walk_sound_delay();
    if wd.wrapping_sub(1) == 0 {
        mem.set_walk_sound_delay(0x09);
        // `jsr SFX_SamusWalk`（07:CD36）→ `07:CB96`：置 noise-init 旗 bit3。
        crate::sound::hook::set_sfx_noise_init(mem, SFX_NOISE_SAMUS_WALK);
        crate::frame::DIVERGENCES.with(|d| d.borrow_mut().push(0xCB96));
    } else {
        mem.set_walk_sound_delay(wd.wrapping_sub(1));
    }
}

/// `SetSamusRun` 的 `lda #$09 / sta WalkSoundDelay`（`prg7_engine.asm:2825-2826`）。
fn set_walk_sound_delay(mem: &mut Manager, v: u8) {
    mem.set_walk_sound_delay(v);
}

/// 供单测读回（生产路径无需读点：原版该字节只自读自写）。
#[cfg(test)]
fn walk_sound_delay(mem: &Manager) -> u8 {
    let addr = WALK_SOUND_DELAY;
    mem.ram()[addr as usize & 0x7FF]
}

fn samus_run_set_anim(mem: &mut Manager) -> bool {
    use button::*;
    let x = if mem.joy1_status() & UP != 0 { 1usize } else { 0 };
    let anim = [OBJ_ANIM_SAMUS_RUN, OBJ_ANIM_SAMUS_RUN_PNT_UP][x];
    if anim == mem.samus().anim_reset_index() {
        return false;
    }
    // SetSamusAnim（CF6B：$0305←A/$0306←A/$0304←0）
    mem.samus().set_anim_reset_index(anim);
    mem.samus().set_anim_index(anim);
    mem.samus().set_anim_delay(0);
    true
}

/// SetSamusJump（**asm 内容锚** `SetSamusJump: ; 07:CFC3`（LCFC5 共体））：
/// $0305←anim/$0306←anim−1/$0304←4/JumpDsplcmnt←0/speedY←$FC（起跳上升速）。
/// （螺旋转件 Lx017 随件——gear 判。）
/// FireSamusProjectile（**asm 内容锚** `FireSamusProjectile: ; 07:D1EE`——goal-r10 端口）：
/// SearchOpenSlot（D1F7）→InitBullet（D2EB）→speedX（BulletSpeedXTable）→speedY=0/onScreen=1。
/// 射弹槽=0xD0/0xE0/0xF0（Objects.status 0x03D0/03E0/03F0）。

/// `CheckMissileLaunchCommon ; 07:D323`：导弹模式下的弹改成导弹（横 `HorizontalMissileAnims[SamusDir]`
/// =0x8D/0x8B、竖 0x8F）、`status←wa_Missile($0B)`、`DieDelay←$FF`、`dec MissileCount`；
/// 减到 0 ⇒ 退普通弹模式（`dec MissileToggle`）+ `SelectSamusPalette`。

/// `CheckHorizontalWaveBulletFire ; 07:D359` / `CheckVerticalWaveBulletFire ; 07:D38A`：
/// 有波束且非导弹模式 ⇒ `WeaponWaveDir←dir(横 SamusDir/竖 $02)`、`InstrTimer←0`、`animDelay←0`、
/// `InstrID←(y<32 ? $0C : 0)`、`status←wa_WaveBeam($02)`、`anim←ObjAnim_WaveBeam($7D)` + `SFX_WaveFire`。
fn apply_wave_beam(mem: &mut Manager, slot: u8, dir: u8) {
    if mem.samus_gear() & 0x40 == 0 || mem.missile_toggle() != 0 {
        return;
    }
    mem.set_weapon_wave_dir(slot, dir);
    let id = if (slot as u16) < 32 { 0x0C } else { 0x00 }; // `tya / jsr Adiv32 / bcs ⇒ 0`
    mem.set_weapon_wave_instr(slot, 0, id);
    {
        let mut o = mem.object(slot >> 4);
        o.set_anim_delay(0);
        o.set_status(0x02); // wa_WaveBeam
        o.set_anim_index(0x7D); // ObjAnim_WaveBeam($85EF-$8572)
        o.set_anim_reset_index(0x7D);
    }
    // ROM `07:D387 jmp loc_CBC6` → `07:CBC6 lda #$01` ⇒ bit0（不是 0x04；0x04 属 `07:CBB0`，与波束无关）。
    mem.or_sfx_sq1_init(0x01); // SFX_WaveFire（sfxSQ1_WaveFire）
}

/// `CheckIceBulletFire ; 07:D38E`：非导弹模式 + 有冰束 ⇒ `status←wa_IceBeam($03)`、
/// `HasBeamSFX|=1`、`SFX_BulletFire`。
fn apply_ice_beam(mem: &mut Manager, slot: u8) {
    if mem.missile_toggle() != 0 || mem.samus_gear() & 0x80 == 0 {
        return;
    }
    mem.object(slot >> 4).set_status(0x03);
    let v = mem.has_beam_sfx() | 0x01;
    mem.set_has_beam_sfx(v);
    // ROM `07:D3A5 jmp sub_CBB4` → `07:CBB4 lda #$10` ⇒ bit4，与普通束同入口。
    mem.or_sfx_sq1_init(0x10); // SFX_BulletFire（sfxSQ1_BulletFire）
}

fn apply_missile_launch(mem: &mut Manager, slot: u8, anim: u8) {
    let count = mem.missile_count().wrapping_sub(1);
    {
        let mut o = mem.object(slot >> 4);
        o.set_anim_index(anim);
        o.set_anim_reset_index(anim);
        o.set_anim_delay(0);
        o.set_status(0x0B); // wa_Missile
        o.set_die_delay(0xFF); // SamusProjectileDieDelay
    }
    crate::sound::hook::set_sfx_noise_init(mem, 0x02); // SFX_MissileLaunch
    mem.set_missile_count(count);
    if count == 0 {
        let t = mem.missile_toggle();
        mem.set_missile_toggle(t.wrapping_sub(1));
        crate::frame::tick::select_samus_palette(mem); // 回普通弹模式并换配色
    }
}

fn fire_samus_projectile(mem: &mut Manager) {
    // FireSamusProjectile（**asm 内容锚** `: 07:D1EE`）：UP（Joy1Status bit3）⇒Upwards/
    // 否则落 FireSamusProjectileForwards。
    //
    // 【2026-11-23 修】这里必须只是**分派器**：asm `FireSamusProjectile ; 07:D1EE`
    // 前两条指令就是 `lda Joy1Status / and #BUTTON_UP / beq FireSamusProjectileForwards`，
    // 而空中开火径 `SamusJump_CheckFire ; 07:D09C` 的 `@notAimingUp` 分支是
    // `jsr FireSamusProjectileForwards`（**直接跳向 Forwards，不经过 UP 判**）。
    // 旧形把 Forwards 的实体写在分派器里、空中径改调分派器 ⇒ 空中按住 UP 射击被
    // 错判成竖射（6725M f1784 弹道分叉：emu 向右飞 / rust 向上飞）。
    if mem.joy1_status() & 0x08 != 0 {
        fire_samus_projectile_upwards(mem);
        return;
    }
    fire_samus_projectile_forwards(mem);
}

/// FireSamusProjectileForwards（**asm 内容锚** `: 07:D210`）：搜空槽→InitBullet→
/// 波/冰→DieDelay $0C→speedX=BulletSpeedXTable[SamusDir]→speedY=0→onScreen=1→
/// 导弹→arm cannon 偏移(BulletForwardsOffsetXTable, Y−$06)→@exit animIndex=StandFire。
fn fire_samus_projectile_forwards(mem: &mut Manager) {
    // SearchOpenSamusProjectileslot（D1F7）：找 status==0 槽
    let mut slot: Option<u8> = None;
    for s in [0xD0u8, 0xE0, 0xF0] {
        if mem.object(s >> 4).status() == 0 {
            slot = Some(s);
            break;
        }
    }
    let Some(slot) = slot else {
        return;
    }; // 无空槽（bne @exit）
       // Object 槽号换算（$D0→13 / $E0→14 / $F0→15），等价旧形 `0x0300 + slot` 基址。
    let obj_slot = slot >> 4;
    // InitBullet（D2EB）：status+=1/radiusY=2/radiusX=2/anim=RegularBullet
    {
        let mut o = mem.object(obj_slot);
        let st = o.status();
        o.set_status(st.wrapping_add(1));
        o.set_radius_y(2); // radiusY
        o.set_radius_x(2); // radiusX
        o.set_anim_reset_index(0x1B); // RegularBullet（$858D-$8572（弹形态 ① 修））
        o.set_anim_index(0x1B); // animIndex
        o.set_anim_delay(0); // animDelay
    }
    // 束形态：波束/冰束先于导弹判定（asm 序 InitBullet→Wave→Ice→…→Missile）
    apply_wave_beam(mem, slot, mem.samus_dir() & 1);
    apply_ice_beam(mem, slot);
    // MissileToggle≠0 ⇒ 本次发射是导弹（`CheckHorizontalMissileLaunch ; 07:D315`）
    if mem.missile_toggle() != 0 {
        let d = mem.samus_dir() & 1;
        apply_missile_launch(mem, slot, if d == 0 { 0x8D } else { 0x8B });
    } else {
        // DieDelay=0x0C
        mem.object(obj_slot).set_die_delay(0x0C);
    }
    // speedX=BulletSpeedXTable[SamusDir]（±4）
    let dir = mem.samus_dir();
    {
        let mut o = mem.object(obj_slot);
        o.set_speed_x(if dir & 1 == 0 { 4i8 } else { 0xFCu8 as i8 }); // speedX
        o.set_speed_y(0); // speedY=0
        o.set_on_screen(1); // onScreen=1
    }
    // PlaceBulletAtArmCannon（**asm 内容锚** `PlaceBulletAtArmCannon: ; 07:D306`）：
    // 子弹置 arm cannon 处=Samus 位置+偏移（ApplySpeedToPosition）。偏移 index=
    // (bullet.status*2|SamusDir)&3→BulletForwardsOffsetXTable[$0C,−$0C,$08,−$08]
    // （wave=±$0C/power-ice-missile=±$08）；Y=−$06（Temp04_SpeedY）。
    // 【goal-r16 修】旧漏此径→子弹滞 (0,0)（emu 置 arm cannon 处移动）。
    let sy = mem.samus().y();
    let sx = mem.samus().x(); // typed 访问器（Object 结构 x）
    let shi = mem.samus().hi();
    let status = mem.object(obj_slot).status(); // 子弹 status（status+=1 后——1=常规光束）
    let idx = (((status << 1) | (dir & 1)) & 3) as usize; // D210 asl/ora SamusDir/and #3
    let offset_x = [0x0Cu8, 0xF4, 0x08, 0xF8][idx]; // BulletForwardsOffsetXTable（有符号）
    {
        let mut o = mem.object(obj_slot);
        o.set_y(sy.wrapping_sub(6)); // bullet.y = Samus.y − 6
        o.set_x(sx.wrapping_add(offset_x)); // bullet.x = Samus.x + offset
        o.set_hi(shi); // bullet.hi = Samus.hi
    }
    // ROM `07:D260-D266`：`ldx Objects.0.status,y / dex / bne @exit / jsr SFX_BulletFire`
    // ⇒ **仅 status==1（普通束）** 置 `$0681|=0x10`；波/冰已改 status=2/3，在各自分支置位。
    if mem.object(obj_slot).status() == 1 {
        mem.or_sfx_sq1_init(0x10); // SFX_BulletFire（sfxSQ1_BulletFire）
    }
    // Forwards @exit（$D269）：animIndex←ObjAnim_SamusStandFire(0x09（$857B-$8572）)
    // （SetSamusNextAnim（Index+delay0）——弹形态 ②（f810/820 射姿残差根因））
    mem.samus().set_anim_index(0x09);
    mem.samus().set_anim_delay(0);
}

/// FireSamusProjectileUpwards（**asm 内容锚** `: 07:D275`（audit §7））：同 Forwards
/// 构（搜槽/InitBullet/DieDelay $0C）但 speedY←$FC/speedX←0/纵臂炮位放
/// （BulletUpwardsOffsetX[Dir]→Temp05；UpwardsOffsetY[status&1]→Temp04）。
fn fire_samus_projectile_upwards(mem: &mut Manager) {
    let mut slot: Option<u8> = None;
    for s in [0xD0u8, 0xE0, 0xF0] {
        if mem.object(s >> 4).status() == 0 {
            slot = Some(s);
            break;
        }
    }
    let Some(slot) = slot else {
        return;
    };
    let obj_slot = slot >> 4;
    {
        let mut o = mem.object(obj_slot);
        let st = o.status();
        o.set_status(st.wrapping_add(1));
        o.set_radius_y(2);
        o.set_radius_x(2);
        o.set_anim_reset_index(0x1B); // RegularBullet（$858D-$8572（弹形态 ① 修））
        o.set_anim_index(0x1B);
        o.set_anim_delay(0);
    }
    apply_wave_beam(mem, slot, 0x02); // 竖发：dir=$02
    apply_ice_beam(mem, slot);
    // MissileToggle≠0 ⇒ 竖发导弹（`CheckVerticalMissileLaunch ; 07:D340`，anim=0x8F）
    if mem.missile_toggle() != 0 {
        apply_missile_launch(mem, slot, 0x8F);
    } else {
        mem.object(obj_slot).set_die_delay(0x0C);
    }
    {
        let mut o = mem.object(obj_slot);
        o.set_speed_y(0xFCu8 as i8); // speedY←$FC（上）
        o.set_speed_x(0); // speedX←0
        o.set_on_screen(1);
    }
    // 纵臂炮位放：`BulletUpwardsOffsetXTable ; 07:D2E7 = [$01, -$01]`（按 SamusDir）、
    // `BulletUpwardsOffsetYTable ; 07:D2E9 = [-$14, -$10]`（按 status&1）——两表都由
    // `PlaceBulletAtArmCannon ; 07:D306` 以 `ApplySpeedToPosition` 加一次。
    // 【r9 修】旧形写 ±$04 / −$08,−$04（把 speedS 当偏移表），竖射出生点因此低 12px、
    // 右 3px：emu f1293 弹 (77,177)=Samus(76,193)+($01,−$10) 命中槽 $0454 isHit=0x20，
    // rust 弹 (80,189) 差 21px 打不到 ⇒ any% 首分歧（0001 frame divergence）。
    let dir = mem.samus_dir() & 1;
    let status = mem.object(obj_slot).status();
    let off_x: u8 = if dir == 0 { 0x01 } else { 0xFF }; // UpwardsOffsetX[Dir] = $01/-$01
    let off_y: u8 = if status & 1 == 0 { 0xEC } else { 0xF0 }; // UpwardsOffsetY[status&1] = -$14/-$10
    let sy = mem.samus().y();
    let sx = mem.samus().x();
    let shi = mem.samus().hi();
    {
        let mut o = mem.object(obj_slot);
        o.set_y(sy.wrapping_add(off_y));
        o.set_x(sx.wrapping_add(off_x));
        o.set_hi(shi);
    }
    // ROM `07:D260-D266` 同款：仅普通束（status==1）置 `$0681|=0x10`。
    if mem.object(obj_slot).status() == 1 {
        mem.or_sfx_sq1_init(0x10); // SFX_BulletFire（sfxSQ1_BulletFire）
    }
    // 上射 @exit（$D2CC-$D2DC）：**不是** Forwards 的 StandFire——按离地与否选表
    // `StandAimUpFireAnimTbl`（$D2E3，值 $26 = ObjAnim_SamusPntUpFire）或
    // `AimUpFireMidairAnimTbl`（$D2E5，值 $34 = ObjAnim_SamusJumpPntUpFire），再 `SetSamusNextAnim`
    // 只写 animIndex/animDelay；若 `Samus.status == $01`（sa_Jump）则跳过（`cmp #$01/beq`）。
    // 旧码统一写 0x09（StandFire）⇒ 每发上射都把姿态打回横向站立，#193 报障②「射一次回落横」根因。
    if mem.samus().status_raw() != 1 {
        let grounded = mem.samus().accel_y() == 0;
        mem.samus().set_anim_index(if grounded { 0x26 } else { 0x34 });
        mem.samus().set_anim_delay(0);
    }
}

fn set_samus_jump(mem: &mut Manager) {
    set_samus_jump_anim(mem, OBJ_ANIM_SAMUS_JUMP);
}

/// `SetSamusJumpPntUp ; 07:CFBE`（`refs/m1disasm/SRC/prg7_engine.asm:3432`）：与
/// `SetSamusJump` 共体（`jmp LCFC5`），**唯一差别是动画常量**
/// `ObjAnim_SamusJumpPntUp = $35`（reset）⇒ `animIndex = $34`（`dey`）。
fn set_samus_jump_pnt_up(mem: &mut Manager) {
    set_samus_jump_anim(mem, OBJ_ANIM_SAMUS_JUMP_PNT_UP);
}

/// `LCFC5 ; 07:CFC5`（两跳共体）：`sty animResetIndex / dey ⇒ animIndex / animDelay←4 /
/// jumpDsplcmnt←0 / speedY←$FC / SFX_SamusJump / accelY←(高跳? $12 : $18)`。
fn set_samus_jump_anim(mem: &mut Manager, anim: u8) {
    // 【goal-轮76 调用频度直证】set_samus_jump 入口插桩（animDelay=4 重写源）。
    mem.samus().set_anim_reset_index(anim);
    mem.samus().set_anim_index(anim.wrapping_sub(1));
    mem.samus().set_anim_delay(4);
    mem.samus().set_jump_displacement(0);
    mem.samus().set_speed_y(0xFCu8 as i8);
    // ROM `07:CFF0: jsr sub_CBAC`（= `lda #$02; ldx #1; ora $0681; sta`）——起跳置
    // `SFXSQ1InitFlags` bit1；SFX 数据/处理器已端口（`sound/mod.rs samus_jump_sfx_init`）。
    mem.or_sfx_sq1_init(0x02); // SFX_SamusJump（sfxSQ1_SamusJump）
                               // 【goal-r10+CFC3 Lx017/18（audit §3）】重力常数：$18=普通/$12=高跳齿轮
                               // （低重力=高跳）——入口一次性。
    let gear = mem.samus_gear();
    mem.samus().set_accel_y(if gear & crate::ram_map::gear::HIGHJUMP != 0 {
        0x12
    } else {
        0x18
    });
}

/// `SetSamusExplode ; 07:CC8B`：**死亡爆炸起手**——`SamusJumpDsplcmnt←$50`（asm 自注
/// "this write doesn't serve any purpose" 但保真）/ `SetSamusAnim(ObjAnim_SamusExplode)`
/// （`$85A4 - $8572 = $32`：reset←$32、index←$32、delay←0）/ `ObjectCounter←0`。
/// 调用方（`SubtractHealth`）已先写 `status←sa_Dead(7)` 与 `SFX_SamusDie`。
pub fn set_samus_explode(mem: &mut Manager) {
    mem.samus().set_jump_displacement(0x50);
    mem.samus().set_anim_reset_index(0x32);
    mem.samus().set_anim_index(0x32);
    mem.samus().set_anim_delay(0);
    mem.set_object_counter(0);
}

/// SetSamusRun（**asm 内容锚** `SetSamusRun: ; 07:CC98`）：WalkSoundDelay←9/转身动画
/// （Stand⇒Run、PntUp⇒RunPntUp、其余（原跑动）⇒Front 过渡）/Run 动画置位+加速。
fn set_samus_run(mem: &mut Manager) {
    // 【goal-轮86 写源直证】0x304 写点插桩（写 3 写源）。
    // 【goal-轮54 asm 合规矩】CC98 逐件对表：WalkSoundDelay=9/animResetIndex 分支
    // （Stand→Run(X=0)/PntUp→RunPntUp(X=1)/否则 Front 转身过渡+Run）/accelX=
    // RunAccelTbl[Dir]（30 右/D0 左）——**三件面全合规** ✓✓（f1200 状态分叉根=调用点
    // （samus_stand 转换条件）面——非本件 ✗）。
    set_walk_sound_delay(mem, 0x09); // $53 WalkSoundDelay
    let cur = mem.samus().anim_reset_index();
    let x = if cur == OBJ_ANIM_SAMUS_STAND {
        0usize
    } else if cur == OBJ_ANIM_SAMUS_PNT_UP {
        1
    } else {
        // 原跑动⇒转身过渡（asm `LCCB3`：`lda #ObjAnim_SamusFront / jsr SetSamusNextAnim`）
        // 【A 级定谳 2026-11-21】asm 的 `inx` 在 `cmp PntUp` **之前**且不回退 ⇒ 落到本支时
        // X **恒为 1**，随后的 `LCCBX: lda RunAnimationTbl,x / sta Samus.animResetIndex`
        // 写的是 `RunAnimationTbl[1]=RunPntUp(0x37)`，**不是 Run(0x00)**；本支只额外把
        // `animIndex` 设成 Front（`SetSamusNextAnim` 子件写 animIndex+animDelay，**不写
        // reset**）。旧形 `x=0` 让 reset 变 0x00 ⇒ emu/rust 在 f1548 起 `$0305` 差 0x37/0x00，
        // 进而 `SetSamusRunAccel` 节奏差 0x30、f1794 dx2、f6263 死亡（证据
        // docs/findings/anyp-first-divergence-f1548.md）。
        mem.samus().set_anim_index(OBJ_ANIM_SAMUS_FRONT);
        mem.samus().set_anim_delay(0); // animDelay←0（CF6E 尾件）
        1
    };
    let anim = [OBJ_ANIM_SAMUS_RUN, OBJ_ANIM_SAMUS_RUN_PNT_UP][x];
    mem.samus().set_anim_reset_index(anim);
    let dir = mem.samus_dir();
    set_samus_run_accel(mem, dir);
}

/// 动画面址（字节自证：$0305=animResetIndex（CF5D/CCC2 同址一致））。
pub const ANIM_RESET_INDEX: u16 = 0x0305;

#[cfg(test)]
mod tests {
    use super::*;

    /// SetSamusRun 的「转身过渡」支：asm `LCCB3` 落穿时 X 恒为 1（`inx` 在
    /// `cmp PntUp` 之前且不回退）⇒ `RunAnimationTbl[1]`=RunPntUp(0x37) 写进
    /// animResetIndex，只有 animIndex 被设成 Front(0x05)。
    /// 旧形给 x=0 ⇒ reset=Run(0x00)，与 emu 在 f1548 起逐帧相差 0x37/0x00。
    #[test]
    fn turnaround_keeps_x_one_and_writes_run_pnt_up_reset() {
        use crate::ram_map::SAMUS_DIR;
        let mut m = Manager::default();
        m.samus().set_anim_reset_index(0x01); // 既非 Stand(0x07) 也非 PntUp(0x27) ⇒ 走本支
        m.write_ram(SAMUS_DIR, 1);
        set_samus_run(&mut m);
        assert_eq!(m.samus().anim_index(), OBJ_ANIM_SAMUS_FRONT, "animIndex←Front");
        assert_eq!(m.samus().anim_delay(), 0, "animDelay←0");
        assert_eq!(
            m.samus().anim_reset_index(),
            OBJ_ANIM_SAMUS_RUN_PNT_UP,
            "reset←RunPntUp(0x37)"
        );
        assert_eq!(m.samus().accel_x() as u8, RUN_ACCELERATION_TBL[1], "accel 取 dir=1");
    }

    /// 10 态表序自证（from_index 全覆盖）+分发引爆面。
    #[test]
    fn samus_handler_dispatch_ten_states() {
        for (i, addr) in [
            (0u8, "bank07:CC36"),
            (1, "bank07:CCC2"),
            (2, "bank07:D002"),
            (3, "bank07:D0E1"),
            (4, "bank07:D198"),
            (5, "bank07:D3A8"),
            (6, "bank07:D002"),
            (7, "bank07:D41A"),
            (8, "bank07:D41F"),
            (9, "bank07:D423"),
        ] {
            assert_eq!(SamusHandler::from_index(i).unwrap().handler_addr(), addr);
        }
        assert!(SamusHandler::from_index(10).is_none());
    }

    /// PlaceBulletAtArmCannon（D306）：子弹置 arm cannon 处（Samus 位置+偏移）。
    /// 常规光束（status=1）右射（dir=0）：bullet.x=Samus.x+8，bullet.y=Samus.y−6，hi=Samus.hi。
    /// 旧漏此径→子弹滞 (0,0)（emu 置 arm cannon 处移动）。
    #[test]
    fn fire_samus_projectile_places_bullet_at_arm_cannon() {
        use crate::ram_map::{SAMUS_DIR, SAMUS_HI, SAMUS_Y};
        let mut m = Manager::default();
        m.write_ram(SAMUS_Y, 100);
        m.write_ram(0x030E, 50); // Samus.x
        m.write_ram(SAMUS_HI, 1);
        m.write_ram(SAMUS_DIR, 0); // 右
        fire_samus_projectile(&mut m);
        let base = 0x03D0u16; // Proj0 槽
        assert_eq!(m.read_ram(base + 0x0D), 100u8.wrapping_sub(6), "bullet.y=Samus.y−6");
        assert_eq!(
            m.read_ram(base + 0x0E),
            50 + 8,
            "bullet.x=Samus.x+8（右，常规光束 status=1→idx2）"
        );
        assert_eq!(m.read_ram(base + 0x0C), 1, "bullet.hi=Samus.hi");
        // 左射（dir=1）：offset=−8
        let mut m = Manager::default();
        m.write_ram(SAMUS_Y, 100);
        m.write_ram(0x030E, 50); // Samus.x
        m.write_ram(SAMUS_DIR, 1); // 左
        fire_samus_projectile(&mut m);
        assert_eq!(
            m.read_ram(base + 0x0E),
            50u8.wrapping_add(0xF8),
            "bullet.x=Samus.x−8（左）"
        );
    }

    /// BitScan 首位扫描（bit 号语义）。
    #[test]
    fn bit_scan_first_set_bit() {
        assert_eq!(bit_scan(0x01), 0);
        assert_eq!(bit_scan(0x02), 1);
        assert_eq!(bit_scan(0x04), 2);
        assert_eq!(bit_scan(0x08), 3);
        assert_eq!(bit_scan(0x00), 8);
    }

    /// SetSamusJump（CFC3）写契约——**dey 过渡帧语义**（animi-divergence-collide-f800 §4）：
    /// `sty animResetIndex/dey/sty animIndex/lda #$04/sta animDelay`——reset←Jump(0x0C)/
    /// **index←Jump-1(0x0B=JumpTransition)**/delay←4。A 级 asm 铁证（prg7:3434-3440）。
    /// 【TDD 卡 A】钉 jump 起手 animIndex=JumpTransition（非 Jump 自身）——collide f800
    /// 收敛偏离（emu 0D/rust 08）域的 set 语义锚（防 animIndex 初值漂移）。
    #[test]
    fn set_samus_jump_writes_jump_transition_index() {
        let mut m = Manager::default();
        set_samus_jump(&mut m);
        assert_eq!(
            m.read_ram(ANIM_RESET_INDEX),
            OBJ_ANIM_SAMUS_JUMP,
            "animResetIndex←Jump(0x0C)"
        );
        assert_eq!(
            m.read_ram(ANIM_RESET_INDEX + 1),
            OBJ_ANIM_SAMUS_JUMP.wrapping_sub(1),
            "animIndex←Jump-1(0x0B=JumpTransition——CFC3 dey 语义)"
        );
        assert_eq!(m.read_ram(ANIM_RESET_INDEX.wrapping_sub(1)), 4, "animDelay←4");
    }

    /// 【卡 E D1（animi-divergence-collide-f800.md §11）】CF88 pressed 尾 asm 逐字
    /// （prg7_engine.asm:3390-3409）：`stx SamusDir / lda Table06+1,x / jmp SetSamusAnim`
    /// ——Table06（:3566-3568）=**0x0C×3**（ObjAnim_SamusJump 三连）⇒ **SetSamusAnim
    /// 全形**（reset←0x0C/index←0x0C/delay←0）**每下落帧**（L/R 按下+非 salto+下落）。
    /// emu probe_mem 写点实录（cardi-f798probe.probe.jsonl，caller=CD16）：每帧
    /// ($0305←0C,$0306←0C,$0304←0) 后随 CD6D 走表同帧 wrap 到 JUMP 稳态。
    /// 旧形（goal-轮77）错把 samL04 的 reset-only 形搬进本件⇒animDelay 相位阻 wrap
    /// （collide f798-802 滞后、f800 animIndex 08/0D 五步差）。
    #[test]
    #[rustfmt::skip]
    fn midair_steering_full_sets_jump_anim() {
        let mut m = Manager::default();
        m.write_ram(crate::ram_map::SAMUS_ACCEL_Y, 0x1A); // 下落（bit7 清）
        m.write_ram(crate::ram_map::JOY1_STATUS, button::LEFT);
        m.write_ram(ANIM_RESET_INDEX, OBJ_ANIM_SAMUS_RUN); // 现 anim=RUN
        m.write_ram(ANIM_RESET_INDEX + 1, 0x08);
        m.write_ram(ANIM_RESET_INDEX.wrapping_sub(1), 4);
        samus_run_check_horz_movement_midair(&mut m);
        assert_eq!(m.read_ram(ANIM_RESET_INDEX), OBJ_ANIM_SAMUS_JUMP, "reset←Jump");
        assert_eq!(m.read_ram(ANIM_RESET_INDEX + 1), OBJ_ANIM_SAMUS_JUMP,
                   "SetSamusAnim 全形 index←0x0C（reset-only 形=红——emu CD16 实录全形）");
        assert_eq!(m.read_ram(ANIM_RESET_INDEX.wrapping_sub(1)), 0,
                   "SetSamusAnim 全形 delay←0（同帧 wrap 到 JUMP 稳态的前提）");
        assert_eq!(m.read_ram(crate::ram_map::SAMUS_DIR), 1, "stx SamusDir（LEFT→bit 号 1）");
    }

    /// 【卡 E D1 守门】上升/空手 不动 anim（asm `bmi RTS`/`beq Lx015` 早退）——
    /// 防全形修过应用（上升帧禁写 anim 三件）。
    #[test]
    fn midair_steering_guards_do_not_touch_anim() {
        // 上升（AccelY bit7 置）
        let mut m = Manager::default();
        m.write_ram(crate::ram_map::SAMUS_ACCEL_Y, 0x9A);
        m.write_ram(crate::ram_map::JOY1_STATUS, button::LEFT);
        m.write_ram(ANIM_RESET_INDEX, OBJ_ANIM_SAMUS_RUN);
        m.write_ram(ANIM_RESET_INDEX + 1, 0x08);
        m.write_ram(ANIM_RESET_INDEX.wrapping_sub(1), 4);
        samus_run_check_horz_movement_midair(&mut m);
        assert_eq!(m.read_ram(ANIM_RESET_INDEX), OBJ_ANIM_SAMUS_RUN, "上升帧禁写 anim");
        assert_eq!(m.read_ram(ANIM_RESET_INDEX.wrapping_sub(1)), 4, "delay 不动");
    }

    /// SamusStand 转移核（ActionTable：右/左→Run(1)、下→Roll(3)、上→PntUp(4)）。
    /// 【变形球移植更新（2026-10-31）】SetSamusRoll（D0B5）真形：无 gr_MARUMARI⇒
    /// Lx030 回 sa_Stand（0）；有⇒球化（status=3）——asm :3590-3612 铁证。
    #[test]
    fn samus_stand_action_table_transitions() {
        use crate::ram_map::{JOY1_STATUS, SAMUS_GEAR, SAMUS_STATUS};
        for (joy, want) in [(0x01u8, 1u8), (0x02, 1), (0x04, 0), (0x08, 4)] {
            let mut m = Manager::default();
            m.write_ram(JOY1_STATUS, joy);
            let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| samus_stand(&mut m)));
            assert!(r.is_ok(), "stand 转移链应全通（r26）: {:?}", r.err()); // SetSamusData 已端口
            assert_eq!(
                m.read_ram(SAMUS_STATUS),
                want,
                "ActionTable[{joy:#x}]（无球 Roll⇒回站）"
            );
        }
        // 有变形球（gr_MARUMARI=%00010000）⇒DOWN 球化（status=3）
        let mut m = Manager::default();
        m.write_ram(JOY1_STATUS, 0x04); // DOWN
        m.write_ram(crate::ram_map::SAMUS_RADIUS_X, 4); // 真实几何（radiusX=0⇒空查撞径
        m.write_ram(crate::ram_map::SAMUS_RADIUS_Y, 8); // 全放行（团族陷阱）——查撞真过）
        m.write_wram(SAMUS_GEAR, 0x10); // gr_MARUMARI（$6878=WRAM！）
        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| samus_stand(&mut m)));
        assert!(r.is_ok(), "球化链应全通: {:?}", r.err());
        assert_eq!(m.read_ram(SAMUS_STATUS), 3, "有球 DOWN⇒Roll");
    }

    /// SamusRun 跳跃动画状态机（字节自证阈值面：$18/$20+anim 常量）。
    #[test]
    fn samus_run_jump_anim_state_machine() {
        use crate::ram_map::{JOY1_STATUS, SAMUS_JUMP_DISP};
        // 下落（speedY_i=0）+位移 0x10 → anim=$0C
        let mut m = Manager::default();
        m.write_ram(crate::ram_map::SAMUS_ACCEL_Y, 1);
        m.write_ram(SAMUS_JUMP_DISP, 0x10);
        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| samus_run(&mut m)));
        assert!(r.is_ok(), "run/jump 链应全通（r26）: {:?}", r.err());
        assert_eq!(m.read_ram(ANIM_RESET_INDEX), 0x0C);
        // 上升（speedY_i=0x80）+位移 0x28+UP → anim=$35
        let mut m = Manager::default();
        m.write_ram(crate::ram_map::SAMUS_ACCEL_Y, 1);
        m.write_ram(crate::samus::physics::SAMUS_SPEED_Y_I, 0x80);
        m.write_ram(SAMUS_JUMP_DISP, 0x28);
        m.write_ram(JOY1_STATUS, 0x88); // UP+A（A 防 StopVertMovement 爆）
        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| samus_run(&mut m)));
        assert!(r.is_ok(), "run 尾段链应全通（r26）: {:?}", r.err());
        assert_eq!(m.read_ram(ANIM_RESET_INDEX), 0x35);
    }

    /// SamusJump 位移门（≥$20+JUMP 松开→StopVertMovement（speedY→0））。
    /// > 【2026-10-28 证伪更正】旧测断 D015 unported 爆——D015 链已全链端口
    /// > （samus-jump-fire-chain.md）——正测义=停升写面+链全通不爆。
    /// 【空中跳根修回归】**空中（非岩浆）按 A 不得重跳**——旧实现读 `$0609`
    /// （MusicTriPeriodHigh，放音乐时恒非 0）⇒ 恒真 ⇒ 无限跳。
    #[test]
    fn lava_jump_gate_reads_samus_in_lava_not_music_period() {
        use crate::ram_map;
        let mut m = Manager::default();
        // 音乐在放（TRI 高字节非 0）+ 空中按 A + 不在岩浆 ⇒ 必须拒绝
        m.write_ram(0x0609, 0x30);
        m.set_joy1_change(0x80);
        m.write_ram(ram_map::SAMUS_IN_LAVA, 0);
        assert!(
            !lava_jump_allowed(&m),
            "空中非岩浆按 A 不得重跳（旧实现读 $0609 会误判为真）"
        );
        // 真在岩浆里 + 按 A ⇒ 允许（原版行为：岩浆中可再跳）
        m.write_ram(ram_map::SAMUS_IN_LAVA, 1);
        assert!(lava_jump_allowed(&m), "岩浆中按 A 应允许重跳");
        // 在岩浆里但没按 A ⇒ 不允许
        m.set_joy1_change(0x00);
        assert!(!lava_jump_allowed(&m));
    }

    #[test]
    fn samus_jump_release_gate() {
        use crate::ram_map::{JOY1_STATUS, SAMUS_JUMP_DISP};
        let mut m = Manager::default();
        m.write_ram(crate::samus::physics::SAMUS_SPEED_Y_I, 0x80); // 上升
        m.write_ram(SAMUS_JUMP_DISP, 0x20); // ≥$20
        m.write_ram(JOY1_STATUS, 0); // JUMP 松开
        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| samus_jump(&mut m)));
        assert!(r.is_ok(), "D015 链已端口（应全通）: {:?}", r.err());
        assert_eq!(
            m.read_ram(crate::samus::physics::SAMUS_SPEED_Y_I),
            0,
            "停升（speedY←0）"
        );
    }

    /// SamusRoll 球形解除径（radiusY+=8 为**瞬态写**（ObjDrawFrame 帧面每帧覆写
    /// $0301（sprite.rs:52——asm 同形））——断言结局量（不爆/解除位移/站姿）。
    #[test]
    fn samus_roll_breakout_writes_radius() {
        use crate::ram_map::{JOY1_CHANGE, JOY1_STATUS, SAMUS_RADIUS_Y, SAMUS_STATUS};
        let mut m = Manager::default();
        m.write_ram(JOY1_CHANGE, 0x08); // UP 开门
        m.write_ram(JOY1_STATUS, 0); // DOWN 未按
        m.write_ram(crate::ram_map::SAMUS_RADIUS_X, 4); // 真实几何（空查撞径团族陷阱防）
        m.write_ram(SAMUS_RADIUS_Y, 0x10);
        m.write_ram(SAMUS_STATUS, 3); // 球态
        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| samus_roll(&mut m)));
        assert!(r.is_ok(), "D0E1 全径已端口（应全通）: {:?}", r.err());
        // 头顶阻挡（默认 RoomRAM=0 固实）⇒落回滚动保持面（status 不动——滚态）
        assert_eq!(m.read_ram(SAMUS_STATUS), 3, "受阻⇒滚态保持");
    }

    /// SamusRoll 站立解除径（头顶可走⇒11px 上移+站姿）。
    #[test]
    fn samus_roll_unroll_stands_when_headroom() {
        use crate::ram_map::{JOY1_CHANGE, JOY1_STATUS, SAMUS_RADIUS_Y, SAMUS_STATUS};
        let mut m = Manager::default();
        // RoomRAM 全可走（0xFF）⇒ObjectCheckMoveUp 过
        for a in 0x6000u16..0x6800 {
            m.write_wram(a, 0xFF);
        }
        m.write_ram(JOY1_CHANGE, 0x08); // UP 开门
        m.write_ram(JOY1_STATUS, 0);
        m.write_ram(crate::ram_map::SAMUS_RADIUS_X, 4); // 真实几何（空查撞径团族陷阱防）
        m.write_ram(SAMUS_RADIUS_Y, 0x10);
        m.write_ram(0x030D, 0x50); // y
        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| samus_roll(&mut m)));
        assert!(r.is_ok(), "解除径应全通: {:?}", r.err());
        assert_eq!(m.read_ram(0x030D), 0x50u8.wrapping_sub(0x0B), "11px 上移");
        assert_eq!(m.read_ram(SAMUS_STATUS), 0, "SetSamusStand（站姿）");
    }

    /// 【6725M f1031 锚测】球态退球（`SamusRoll ; 07:D0E1` → `ObjectCheckMoveUp ; 07:E7A2`
    /// → `CheckMoveVertical ; 07:E7BD`）：撞点 y−radiusY−8 与 8px 块边界**不对齐**时，
    /// asm `lda Temp00_CollisionPointYMod8 / bne Lx202` ⇒ `Lx202: sec / rts`（无碰撞）⇒
    /// **必须退球**（哪怕撞点所在块整行固实）。
    /// 几何取球态实况（radiusY=8/radiusX=4、x=0x06），y 取 0xCB(203) 使撞点=179 非对齐。
    /// **注意**：6725M f1030 实况 y=$C8 ⇒ 撞点 176 **对齐**，故本测是 asm 语义锚，
    /// 不是 f1031 的复现（f1031 真因见 docs/findings/movie-6725m-f1031-unroll.md）。
    #[test]
    fn samus_roll_unrolls_when_check_point_not_block_aligned() {
        use crate::ram_map::{JOY1_CHANGE, JOY1_STATUS, SAMUS_RADIUS_X, SAMUS_RADIUS_Y, SAMUS_STATUS, SAMUS_Y};
        let mut m = Manager::default();
        for a in 0x6000u16..0x6800 {
            m.write_wram(a, 0xFF);
        }
        // 176 行整行固实（含未对齐撞点 179 所在块）——asm 未对齐时根本不取瓦
        for col in 0..32u16 {
            let idx = ((176u16 & 0xF8) << 2) | col;
            m.write_wram(0x6000 | idx, 0x00);
        }
        m.write_ram(JOY1_CHANGE, 0x08); // UP 新按下（asm `and #BUTTON_UP / bne Lx031`）
        m.write_ram(JOY1_STATUS, 0x09); // UP+Right（无 DOWN）
        m.write_ram(SAMUS_RADIUS_X, 4); // 球态 radiusX
        m.write_ram(SAMUS_RADIUS_Y, 0x08); // 球态 radiusY（asm 退球前 adc #$08）
        m.write_ram(SAMUS_STATUS, 3); // 球态
        m.write_ram(SAMUS_Y, 0xCB); // 撞点 = 203−8−8−8 = 179（&7=3）
        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| samus_roll(&mut m)));
        assert!(r.is_ok(), "退球径应全通: {:?}", r.err());
        assert_ne!(m.read_ram(SAMUS_STATUS), 3, "非块对齐 ⇒ 退球成功（离开球态）");
        assert_eq!(m.read_ram(SAMUS_STATUS), 4, "退球尾件 SetSamusData(A=$04) ⇒ sa_PntUp");
        assert_eq!(m.read_ram(SAMUS_Y), 0xCBu8.wrapping_sub(0x0B), "退球上移 11px");
    }

    /// 【6725M f1031 锚测·反面】同一块行、几何改为**块对齐** ⇒ asm 取瓦读到固实 ⇒
    /// `bcc Lx032` 回滚动保持 ⇒ 留在球里（这不是 bug，是 asm 真值）。
    #[test]
    fn samus_roll_stays_ball_when_aligned_and_ceiling_solid() {
        use crate::ram_map::{JOY1_CHANGE, JOY1_STATUS, SAMUS_RADIUS_X, SAMUS_RADIUS_Y, SAMUS_STATUS, SAMUS_Y};
        let mut m = Manager::default();
        for a in 0x6000u16..0x6800 {
            m.write_wram(a, 0xFF);
        }
        for col in 0..32u16 {
            let idx = ((176u16 & 0xF8) << 2) | col;
            m.write_wram(0x6000 | idx, 0x00);
        }
        m.write_ram(JOY1_CHANGE, 0x08);
        m.write_ram(JOY1_STATUS, 0x09);
        m.write_ram(SAMUS_RADIUS_X, 4);
        m.write_ram(SAMUS_RADIUS_Y, 0x08);
        m.write_ram(SAMUS_STATUS, 3);
        m.write_ram(SAMUS_Y, 0xC8); // 撞点 = 200−24 = 176（&7=0 对齐）
        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| samus_roll(&mut m)));
        assert!(r.is_ok(), "滚动保持径应全通: {:?}", r.err());
        assert_eq!(m.read_ram(SAMUS_STATUS), 3, "块对齐且上方固实 ⇒ 留球");
        assert_eq!(m.read_ram(SAMUS_Y), 0xC8, "留球⇒不上移");
    }

    /// 【100% 录像 f3536】PntUp 帧按 A ⇒ `sa_PntJump`，且 asm 尾件 `JumpEngine` 落到
    /// `SetSamusJumpPntUp`（`animReset=0x35/animIndex=0x34/animDelay=4/accelY=$18`）。
    #[test]
    fn pnt_up_jump_press_applies_jump_pnt_up_anim() {
        use crate::ram_map::{JOY1_CHANGE, JOY1_STATUS};
        let mut m = Manager::default();
        m.samus().set_status(crate::samus::state::SamusStatus::PointUp);
        m.write_ram(JOY1_STATUS, 0x08); // UP 保持
        m.write_ram(JOY1_CHANGE, 0x80); // A 本帧按下
        samus_pnt_up(&mut m);
        assert_eq!(m.samus().status_raw(), 6, "sa_PntJump");
        assert_eq!(m.samus().anim_reset_index(), OBJ_ANIM_SAMUS_JUMP_PNT_UP);
        assert_eq!(m.samus().anim_index(), OBJ_ANIM_SAMUS_JUMP_PNT_UP - 1);
        assert_eq!(m.samus().anim_delay(), 4);
        assert_eq!(m.samus().accel_y(), 0x18, "普通重力");
    }

    /// 【100% 录像 f3577】落地（accelY==0）时 `SetSamusPntUp` 的 Z 标志恒 1（asm
    /// `ClearSamusSpeedX` 的 `ldy #$00` 置 Z）⇒ **必然被 `SetSamusStand` 覆盖**。
    #[test]
    fn jump_landing_always_ends_standing() {
        use crate::ram_map::JOY1_STATUS;
        let mut m = Manager::default();
        m.samus().set_status(crate::samus::state::SamusStatus::JumpUp);
        m.write_ram(JOY1_STATUS, 0x01); // 只按右，不按 UP
        m.samus().set_accel_y(0);
        samus_jump(&mut m);
        assert_eq!(m.samus().status_raw(), 0, "落地必回 Stand（原版 quirk）");
        assert_eq!(m.samus().anim_reset_index(), OBJ_ANIM_SAMUS_STAND);
    }

    /// PntUp 松开 + 方向转移：表[2]=sa_Roll，随后尾件 `JumpEngine` 派 `SetSamusRoll`。
    /// 【2026-11-18 更正】旧断言「无球时也停在 3」钉的是**派发缺失**；asm 真值：
    /// `SetSamusRoll ; 07:D0B5` 的 `Lx030`（无 `gr_MARUMARI` 或 `SamusAccelY≠0`）回 `sa_Stand`。
    /// 本 micro 测试里 `SetSamusData` 已跑过移动链（accelY≠0，与 asm `LavaAndMoveCheck`
    /// 同序），故两种能力态都落在 Stand——能钉住的只有「表[2] 确实被派发处理」。
    #[test]
    fn samus_pnt_up_release_and_direction() {
        use crate::ram_map::{JOY1_STATUS, SAMUS_STATUS};
        let mut m = Manager::default();
        m.write_ram(JOY1_STATUS, 0x04); // DOWN（UP 松开）
        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| samus_pnt_up(&mut m)));
        assert!(r.is_ok(), "pnt_up 链应全通（r26）: {:?}", r.err()); // SetSamusData 已端口
        assert_eq!(m.read_ram(SAMUS_STATUS), 0, "表[2]=Roll→SetSamusRoll 的 Lx030 回 Stand");
    }

    /// 【f571 精灵面锚测】PntUp 松开且无方向 ⇒ 尾件 `JumpEngine` 表项 0 = `SetSamusStand`，
    /// 必须把动画重置到站立（`animResetIndex=animIndex=ObjAnim_SamusStand($07)`、
    /// `animDelay=0`）。旧形只写 `status=0` 而**跳过整支派发**，动画停在 PntUp 的
    /// `$27/$28` ⇒ 站立精灵整只画错（6725M 机制场景 f572 起恒定 145 px）。
    #[test]
    fn samus_pnt_up_release_resets_stand_animation() {
        use crate::ram_map::{JOY1_STATUS, SAMUS_STATUS};
        let mut m = Manager::default();
        m.write_ram(SAMUS_STATUS, 4); // sa_PntUp
        m.write_ram(ANIM_RESET_INDEX, OBJ_ANIM_SAMUS_PNT_UP);
        m.write_ram(ANIM_RESET_INDEX + 1, OBJ_ANIM_SAMUS_PNT_UP + 1);
        m.write_ram(ANIM_RESET_INDEX - 1, 0x2B); // animFrame（沿用 f568 实况）
        m.write_ram(JOY1_STATUS, 0); // UP 松开，无其它方向键
        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| samus_pnt_up(&mut m)));
        assert!(r.is_ok(), "pnt_up 链应全通: {:?}", r.err());
        assert_eq!(m.read_ram(SAMUS_STATUS), 0, "松开 UP ⇒ sa_Stand");
        assert_eq!(
            m.read_ram(ANIM_RESET_INDEX),
            OBJ_ANIM_SAMUS_STAND,
            "表项 0 = SetSamusStand ⇒ animResetIndex 重置"
        );
        assert_eq!(
            m.read_ram(ANIM_RESET_INDEX + 1),
            OBJ_ANIM_SAMUS_STAND,
            "SetSamusNextAnim ⇒ animIndex 重置"
        );
        assert_eq!(m.read_ram(ANIM_RESET_INDEX - 1), 0, "SetSamusNextAnim ⇒ animDelay←0");
    }

    /// 表项 3（`SetSamusRoll`）两条分支各钉一条（复核 097733e1 的 P3）。
    /// asm `SetSamusRoll ; 07:D0B5`（`prg7_engine.asm:3591`）：无 `gr_MARUMARI` 或
    /// `SamusAccelY≠0` ⇒ `Lx030`（status←sa_Stand）；否则置球动画并**保持球态**。
    ///
    /// 直接测 Setter 而不是经 `samus_pnt_up` 全链：后者会跑 `set_samus_data` 的物理链
    /// （`lava_and_move_check` 等在单测的零长度房间下强制回 Stand），会把本项语义掩盖掉。
    #[test]
    fn set_samus_roll_keeps_roll_with_morphball_on_ground() {
        use crate::ram_map::{SAMUS_ACCEL_Y, SAMUS_GEAR, SAMUS_STATUS};
        let mut m = Manager::default();
        m.write_wram(SAMUS_GEAR, 0x10); // gr_MARUMARI（`constants.asm:74 gr_MARUMARI = %00010000`）
        m.write_ram(SAMUS_ACCEL_Y, 0); // 地面
        m.write_ram(SAMUS_STATUS, 3);
        set_samus_roll(&mut m);
        assert_eq!(m.read_ram(SAMUS_STATUS), 3, "有球+地面 ⇒ 留在 sa_Roll");
        assert_eq!(
            m.read_ram(ANIM_RESET_INDEX),
            OBJ_ANIM_SAMUS_ROLL,
            "⇒ animResetIndex←$16（asm :3600 sta Samus.animResetIndex）"
        );
        // asm 后半段（`prg7_engine.asm:3600-3606`）三项一并钉住，否则只测了 1/4 个 Setter。
        assert_eq!(
            m.read_ram(ANIM_RESET_INDEX + 1),
            OBJ_ANIM_SAMUS_RUN_JUMP,
            "⇒ animIndex←$13（objanim SamusRunJump）"
        );
        assert_eq!(m.read_ram(0x0686), 1, "⇒ ScrewAttack0686←1");
        assert_eq!(m.samus().accel_x(), 0x30, "⇒ SamusAccelX←RunAccelerationTbl[dir=0]");
        // 左向只做**表级**断言，不改 `$004D SamusDir`：该字节未纳入 typed 面（`TYPED_ADDRS` 自
        // `$0300` 起），在本文件里直接引 `SAMUS_DIR` 会把 `no-raw-addr` 的具名常量面抬到 66→68
        // 而撞棘轮（2026-11-18 实测）。真要在行为面覆盖 `ldx SamusDir`，得先给 Samus 状态加
        // typed 的 dir 访问器（另立任务），不在这条修里顺带做。
        assert_eq!(RUN_ACCELERATION_TBL, [0x30, 0xD0], "bank7:CCC0 = .byte $30/$D0");
    }

    /// 表项 3 的第三条分支：有球但**在空中** ⇒ 同样 `Lx030` 回 Stand
    /// （asm `SetSamusRoll ; 07:D0B5` 的 `lda SamusAccelY / bne Lx030`）。
    /// 复核 097733e1 P3① 点名：原两条测试只覆盖 gear 位，没覆盖 accelY 这一支。
    #[test]
    fn set_samus_roll_in_air_falls_to_stand() {
        use crate::ram_map::{SAMUS_ACCEL_Y, SAMUS_GEAR, SAMUS_STATUS};
        let mut m = Manager::default();
        m.write_wram(SAMUS_GEAR, 0x10); // 有变形球
        m.write_ram(SAMUS_ACCEL_Y, 0x18); // 空中（下坠加速）
        m.write_ram(SAMUS_STATUS, 3);
        set_samus_roll(&mut m);
        assert_eq!(m.read_ram(SAMUS_STATUS), 0, "accelY≠0 ⇒ Lx030 回 sa_Stand");
    }

    /// 表项 3 的另一半：无变形球 ⇒ `Lx030` 回 Stand（旧测原本钉的就是这一支）。
    #[test]
    fn set_samus_roll_without_morphball_falls_to_stand() {
        use crate::ram_map::{SAMUS_ACCEL_Y, SAMUS_GEAR, SAMUS_STATUS};
        let mut m = Manager::default();
        m.write_wram(SAMUS_GEAR, 0);
        m.write_ram(SAMUS_ACCEL_Y, 0);
        m.write_ram(SAMUS_STATUS, 3);
        set_samus_roll(&mut m);
        assert_eq!(m.read_ram(SAMUS_STATUS), 0, "无 gr_MARUMARI ⇒ Lx030 回 sa_Stand");
    }

    /// Dead2 微件（dec animDelay 全可端）。
    #[test]
    fn samus_dead2_decrements_anim_delay() {
        let mut m = Manager::default();
        m.write_ram(0x0304, 5);
        samus_dead2(&mut m);
        assert_eq!(m.read_ram(0x0304), 4);
        m.write_ram(0x0304, 0);
        samus_dead2(&mut m);
        assert_eq!(m.read_ram(0x0304), 0xFF); // dec wrap
    }

    /// Door 状态机（入门相短路 + 延迟倒数 + 移位面）——**原「MoveOutDoor 未端口」桩测
    /// 已随 #6 端口退役**：旧断言 `panic!(bank07:D3AE)` 现在是真行为断言。
    #[test]
    fn samus_door_state_machine_face() {
        use crate::ram_map::{DOOR_DELAY, DOOR_ENTRY_STATUS, SAMUS_X};
        let mut m = Manager::default();
        m.write_ram(SAMUS_X, 0x40);
        m.write_ram(DOOR_ENTRY_STATUS, 2); // 入门相（<$05）→ 只走尾
        samus_door(&mut m);
        assert_eq!(m.read_ram(SAMUS_X), 0x40, "入门相不移位");
        m.write_ram(DOOR_ENTRY_STATUS, 5); // 移动相
        m.write_ram(DOOR_DELAY, 3);
        samus_door(&mut m);
        assert_eq!(m.read_ram(DOOR_DELAY), 2); // 倒数先行
        assert_eq!(m.read_ram(SAMUS_X), 0x41); // MoveOutDoor（D3F7）已端口
    }

    /// run 全径输出探针（r26 诊断锚：Joy1=RIGHT→speedX 非零！）。
    #[test]
    fn run_chain_output_probe() {
        use crate::ram_map::{JOY1_STATUS, SAMUS_STATUS};
        let mut m = Manager::default();
        m.write_ram(SAMUS_STATUS, 1);
        m.write_ram(JOY1_STATUS, 0x01);
        samus_run(&mut m);
        let ax = m.read_ram(crate::ram_map::SAMUS_ACCEL_X);
        let si = m.read_ram(crate::samus::physics::SAMUS_SPEED_X_I);
        let sf = m.read_ram(crate::samus::physics::SAMUS_SPEED_X_F);
        let x = m.read_ram(0x030E);
        assert_eq!(ax, 0x30, "accelX 落");
        assert_eq!(sf, 0x30, "speedF=加速入分数（积分输出落！）");
    }

    /// UpdateSamus 面：PageIndex/IsSamus 落态+**站立径零爆全通**（r26 链贯通！）。
    #[test]
    fn update_samus_spine_face() {
        let mut m = Manager::default();
        m.write_ram(SAMUS_STATUS, 0x80); // 站立旗
        update_samus(&mut m); // 全链（stand→physics→显示会师→蜂鸣）——零爆完成！
        assert_eq!(m.read_ram(crate::ram_map::PAGE_INDEX), 0, "PageIndex 归零");
        assert_eq!(m.read_ram(crate::ram_map::IS_SAMUS), 0, "IsSamus 复位");
    }
}

// ==== 10 态肉·批1（轻仪式——链规 20）====

/// BUTTON 位面（hardware.asm 内容锚：%00000001 RIGHT…%10000000 A）。
pub mod button {
    pub const RIGHT: u8 = 0x01;
    pub const LEFT: u8 = 0x02;
    pub const DOWN: u8 = 0x04;
    pub const UP: u8 = 0x08;
    pub const START: u8 = 0x10;
    pub const SELECT: u8 = 0x20;
    pub const B: u8 = 0x40;
    pub const A: u8 = 0x80;
}

/// ActionTable（asm :2804 内容锚 `ActionTable: ; 07:CC87`——ROM 自证 `01 01 03 04`）：
/// 索引=BitScan 位号（0=右/1=左/2=下/3=上）→ 转移目标态（sa_Run/sa_Run/sa_Roll/
/// sa_PntUp）。
fn action_table() -> &'static [u8] {
    game_data::assets::action_table()
}

/// SetSamusStand_NoFootstep 折叠（**字节自证**——asm :CF5D/`NoHorzMoveNoDelay: ;
/// 07:CF81`；名址映射以 ROM 字节为准：`20 81 cf 8c 00 03 a5 14 29 08 d0 0e a9 07 8d 05 03
/// 8d 06 03 a9 00 8d 04 03 60`——jsr CF81/sty $0300/lda $14/and #$08/bne/lda #$07/
/// sta $0305/sta $0306/lda #$00/sta $0304/rts）。
///
/// **结构互核注**：asm 标签（animResetIndex/animIndex/animDelay）↔字节址（$0305/$0306/
/// $0304）映射=**本码字节自证**（名址一致性随 task-18 残余考证）；CF81=jsr CFB7+sty $0304
/// （Y 写面）；**BUG 注保真**（fire 动画单帧——D4 保留）。
pub fn set_samus_stand_no_footstep(mem: &mut Manager) {
    let y = 0u8; // 链内 Y 终值=0（CF4C `ldy #$00` 先行——字节自证）
                 // CF4C：speedX_i/speedX_f←0（`8c 09 03 8c 13 03`）
    mem.samus().set_speed_x(0);
    mem.samus().set_speed_sub_pixel_x(0);
    // CFB7：accelX←Y（`8c 15 03`）
    mem.samus().set_accel_x(y as i8);
    // CF81：$0304←Y（`8c 04 03`）
    mem.samus().set_anim_delay(y);
    // CF5D：status←Y（`8c 00 03`——stand=0）
    mem.samus().set_status_byte(y);
    if mem.read_ram(crate::ram_map::JOY1_STATUS) & button::UP != 0 {
        // SetSamusPntUp（CF77：`a9 04 8d 00 03 a9 27 20 6b cf`）
        mem.samus().set_status_byte(4);
        mem.samus().set_anim_reset_index(0x27);
        mem.samus().set_anim_index(0x27);
    } else {
        // 站立动画（`a9 07 8d 05 03 8d 06 03`）
        mem.samus().set_anim_reset_index(0x07);
        mem.samus().set_anim_index(0x07);
    }
    mem.samus().set_anim_delay(0); // SetSamusNextAnim 尾（`a9 00 8d 04 03`）
}

/// SetSamusStand（**asm 内容锚** `: 07:CF55`（audit §2 面））：AccelX≠0⇒NoFootstep；
/// 否则 SFX_SamusWalk（落地步声（声面（记账）））→NoFootstep。
pub fn set_samus_stand(mem: &mut Manager) {
    if mem.read_ram(crate::ram_map::SAMUS_ACCEL_X) == 0 {
        // SFX_SamusWalk（声面（最小面（记账）））
    }
    set_samus_stand_no_footstep(mem);
}

/// SetSamusPntUp（**asm 内容锚** `: 07:CF77`）：status←sa_PntUp(4)+
/// anim←ObjAnim_SamusPntUp(0x27)（表算（$8599-$8572））。
pub fn set_samus_pnt_up(mem: &mut Manager) {
    mem.samus().set_status_byte(4);
    mem.write_ram(ANIM_RESET_INDEX, 0x27);
    mem.write_ram(ANIM_RESET_INDEX + 1, 0x27);
    mem.write_ram(ANIM_RESET_INDEX.wrapping_sub(1), 0);
}

/// BitScan（asm 内容锚 `BitScan: ; 07:E1E1`）：A 首个置位 bit 号（8=无置位）。
pub fn bit_scan(mut a: u8) -> u8 {
    for i in 0..8u8 {
        if a & 1 != 0 {
            return i;
        }
        a >>= 1;
    }
    8
}

/// SamusStand 处理件（**asm 内容锚+结构互核注**——10 态肉批1）：
/// `SamusStand: ; 07:CC36`——输入面（Joy1Status mask SELECT|START）→[BUG 注保真：
/// fire 动画单帧 bug（D4 保留）]→方向面（DOWN|LEFT|RIGHT 或 Joy1Change UP）→
/// BitScan→**ActionTable 转移核**（R-mv-1 状态转移面）→FIRE（Joy1Change|Retrig）
/// →JUMP（sa_Jump）→SetSamusData（CD6D）。
/// 嵌套件桩：SetSamusStand_NoFootstep（CF5D）/FireSamusProjectile（D1EE）/
/// SetSamusData（CD6D）——随队列填。
pub fn samus_stand(mem: &mut Manager) {
    // 【goal-轮55 asm 合规矩】CC36 全径对表：Joy1Status&~(SEL|START)⇒空⇒跳 CF5D/
    // 输入面（DOWN|LEFT|RIGHT 或 Joy1Change UP）/BitScan→cmp BUTTONBIT_DOWN（≥⇒不改
    // Dir）/ActionTable[向]→status 写→JumpEngine 分派（Run/Jump/Roll/PntUp）/Fire
    // （Joy1Change|Retrig）/Jump（Joy1Change bit7）——**全件面合规** ✓✓（f1200 根
    // 非本件——输入相位/BitScan 面余）。
    // 【goal-轮67 转换相位定谳】morphball f1128-1200：金 Stand(anim7)→Run(anim0) /
    // 我**反向**（Run→Stand）——status/anim 转换相位倒置（记账）。
    // 【goal-轮68 C215 合规矩】ReadJoyPads 全径对表：strobe+8 位读/旧态→$00/新态→
    // Joy1Status/eor $00（change）/B 掩/**and Joy1Status→Joy1Change**（新按下位）/
    // Retrig 同——**全件面语义** ✓（转换触发相位根=采样帧相位——:268 调用点 vs 我方
    // read_joy1 调用序——下轮 asm 对表）。
    // 【goal-轮70 采样时点合规矩】NMI 末 ReadJoyPads（:268——**逻辑前** ✓）——我方
    // nmi.rs:54 read_joy_pads 同构 ✓✓（采样时点合规——转换触发根非时点 ✗）。
    // 【goal-轮71 CC36 写序合规矩】:2764-2769 写序：ActionTable[向]→**status 写**
    // （:2769）→SetSamusData(4)（:2788-2790 anim）→JumpEngine 分派（:2796——SetSamusRun
    // 等）——**写序合规** ✓✓（我方 825-827 同构——转换倒置根非写序 ✗）。
    // 【goal-轮72 ActionTable 合规矩】CC87 表体=[Run,Run,Roll,PntUp]（bit0/1→Run/
    // bit2→Roll/bit3→PntUp）+BitScan（E1E1——首置位号）——ACTION_TABLE=[1,1,3,4] ✓✓
    // **全合规**（821 行 ACTION_TABLE[bit] 同构——转换倒置根非表值 ✗）。
    // 【goal-轮73 UP 回落径合规矩】:2752-2755：无 DOWN/LEFT/RIGHT 时 Joy1Change UP
    // 回退→BitScan→ActionTable[3]=PntUp——**回落径合规** ✓✓（808-822 同构）。
    crate::frame::DIVERGENCES.with(|d| d.borrow_mut().push(0x0CC36));
    use button::*;
    let joy = mem.read_ram(crate::ram_map::JOY1_STATUS);
    if joy & !(SELECT | START) != 0 {
        set_samus_stand_no_footstep(mem); // CF5D（BUG 注保真面——已端口）
    }
    let mut input = joy & (DOWN | LEFT | RIGHT);
    if input == 0 {
        if mem.joy1_change() & UP != 0 {
            input = UP; // 上帧 UP 按下（Joy1Change 面）
        }
    }
    if input != 0 {
        let bit = bit_scan(input);
        if bit < 4 {
            if bit < 2 {
                mem.write_ram(crate::ram_map::SAMUS_DIR, bit); // 1=left, 0=right
            }
            // 转移核：ActionTable[bit] → status（R-mv-1）
            mem.write_ram(crate::ram_map::SAMUS_STATUS, action_table()[bit as usize]);
        }
    }
    // FIRE（Joy1Change|Joy1Retrig 高位）→ FireSamusProjectile
    let fire = mem.joy1_change() | mem.read_ram(crate::title::state::JOY1_RETRIG);
    if fire & B != 0 {
        fire_samus_projectile(mem); // D1EE（射弹——goal-r10 端口） // FireSamusProjectile
    }
    // JUMP（Joy1Change bit7）→ sa_Jump
    if mem.joy1_change() & A != 0 {
        mem.samus().set_status_byte(2); // sa_Jump
    }
    // 【goal-r16 修】asm SamusStand(CC36)→LCC6E `lda #$04/jsr SetSamusData`——A=4（站立动画
    // delay）。旧形漏设 regs.a⇒update_obj_anim 的 `sta animDelay←A` 重置为垃圾⇒动画错乱/过快。
    mem.regs.a = 4;
    super::physics::set_samus_data(mem); // CD6D（A=4——LCC6E）
                                         // 【实锤②修（2026-10-28）】asm LCC77+（JumpEngine 5 入口派发（status<sa_Door(5)）：
                                         // 表=[ExitSub, SetSamusRun($CC98), **SetSamusJump($CFC3)**, SetSamusRoll($D0B5),
                                         // SetSamusPntUp($CF77)]——JUMP⇒status2 后派发 SetSamusJump（入口件（speedY←$FC/
                                         // JumpDisp/anim））——旧形漏派发⇒**静止跳无冲量**（用户实测②（移动跳经 LCD40 直调
                                         // 故活））。门态（sa_Door+）⇒RTS（cmp bcs 形）。
    let st = mem.samus().status_raw();
    if st < 5 {
        match st {
            0 => {}                     // ExitSub（站立保持）
            1 => set_samus_run(mem),    // CC98（本域件）
            2 => set_samus_jump(mem),   // CFC3（入口件（实锤②根因面））
            3 => set_samus_roll(mem),   // D0B5（变形球根件——gr_MARUMARI 持有判）
            4 => set_samus_pnt_up(mem), // CF77
            _ => {}
        }
    }
}

// ==== 10 态肉·批3（SamusJump/SamusRoll——同形轻仪式）====

/// SamusJump 处理件（asm 内容锚 `SamusJump: ; 07:D002`——跳跃物理+输入面）：
/// 位移/速向门（JumpDsplcmnt≥$20+JUMP 松开→StopVertMovement）→水平检（嵌套件）→
/// UP→JumpPntUp 动画+sa_PntJump(6) 状态→Fire 检→岩浆跳（SetSamusJump+3 帧延迟）→
/// 触地检（AccelY）。嵌套件桩：SamusJump_CheckHorzMovement/LCF2E/
/// SamusJump_CheckFire/SetSamusJump/SetSamusData_3FrameAnimDelay。
pub fn samus_jump(mem: &mut Manager) {
    // **高跳语义**（asm Lx017-Lx018：`ldy #$18/lda SamusGear/and #gr_HIGHJUMP/beq/ldy #$12`
    // →`sty SamusAccelY`——**重力常数**：$18=普通/$12=高跳（低重力=高跳！decomp 疑②证实）。
    // 【根因 ① 修（2026-10-28）】asm D002 handler **不写重力**（Lx017/18=SetSamusJump
    // 入口件一次性（CFC3））——旧 r26 误并入 handler⇒每帧覆写 AccelY⇒`AccelY==0`
    // 落地判永假⇒姿态永滞跳/指（f820 实锤）——已移出（入口件=set_samus_jump）。
    use button::*;
    let disp = mem.read_ram(crate::ram_map::SAMUS_JUMP_DISP);
    let speed_y_i = mem.read_ram(crate::samus::physics::SAMUS_SPEED_Y_I);
    if speed_y_i & 0x80 != 0 && disp >= 0x20 {
        if mem.read_ram(crate::ram_map::JOY1_STATUS) & A == 0 {
            super::physics::stop_vert_movement(mem); // D147（已全折）（松开起跳）
        }
    }
    // 【重复调用修 2026-11-13】此处原有一次 `samus_jump_check_horz_movement`，
    // 而 `samus_jump_tail` 首行也调它 ⇒ 每帧跑两次。asm `SamusJump` 只在 Lx019
    // （D015）调一次（prg7_engine.asm:3481），故删此处，保留 tail 内那份。
    samus_jump_tail(mem); // D015 链（audit §4（2026-10-28 全链通读端口））
}

/// SamusJump_CheckHorzMovement（**asm 内容锚** `: 07:D055`（audit §5））：
/// X∈{1,0,-1}（RIGHT/LEFT）/Y 转向旗/同向⇒Dir 不动/转向⇒SetSamusAnim(animReset 重启
/// （表族全匀）+animDelay←8+Dir←Y/**Samus.speedX($309)←X（向位）**。
pub fn samus_jump_check_horz_movement(mem: &mut Manager) {
    use button::*;
    let joy = mem.read_ram(crate::ram_map::JOY1_STATUS);
    let mut x: u8 = 1; // ldx #$01
    let mut y: u8 = 0; // ldy #$00
    if joy & RIGHT != 0 {
        // bcs Lx024（X=1）
    } else {
        x = x.wrapping_sub(1); // X=0
        if joy & LEFT == 0 {
            // bcc Lx027（无向（X=0））
            mem.samus().set_speed_x(x as i8);
            // 【goal-轮35 "3" 写者标记】handler 935。
            return;
        }
        x = x.wrapping_sub(1); // X=-1
        y = 1;
    }
    // Lx024：同向⇒不动；转向⇒anim 重启+Dir←Y
    if y != mem.read_ram(crate::ram_map::SAMUS_DIR) {
        // 表族全匀（Table04/06 全同值）⇒A 恒=animResetIndex（重启动画（audit §5））
        let a = mem.read_ram(ANIM_RESET_INDEX);
        mem.write_ram(ANIM_RESET_INDEX, a);
        mem.write_ram(ANIM_RESET_INDEX + 1, a);
        mem.write_ram(ANIM_RESET_INDEX.wrapping_sub(1), 0); // SetSamusAnim（delay←0）
        mem.write_ram(ANIM_RESET_INDEX.wrapping_sub(1), 8); // animDelay←8（Lx026）
        mem.write_ram(crate::ram_map::SAMUS_DIR, y);
    }
    mem.samus().set_speed_x(x as i8); // speedX←X（向位）
}

/// SamusJump_CheckFire（**asm 内容锚** `: 07:D09C`（audit §6））：B（Joy1Change|Retrig
/// bit6）⇒animReset==JumpPntUp(0x35)⇒Upwards/否则 Forwards+JumpFire 动画。
pub fn samus_jump_check_fire(mem: &mut Manager) {
    use button::*;
    let fire = mem.joy1_change() | mem.read_ram(crate::title::state::JOY1_RETRIG);
    if fire & B == 0 {
        return;
    }
    if mem.read_ram(ANIM_RESET_INDEX) == OBJ_ANIM_SAMUS_JUMP_PNT_UP {
        fire_samus_projectile_upwards(mem);
    } else {
        // asm `@notAimingUp: jsr FireSamusProjectileForwards`（$D0AD）——**不经 UP 判**，
        // 所以空中按住 UP 也是横射（见 fire_samus_projectile 的 2026-11-23 修注）。
        fire_samus_projectile_forwards(mem); // exit 写 StandFire(0x09)
                                             // SetSamusAnim(JumpFire)（audit §6（全形（Reset+Index 双写 0x20（$8592-$8572）））
        mem.write_ram(ANIM_RESET_INDEX, 0x20);
        mem.write_ram(ANIM_RESET_INDEX + 1, 0x20);
        mem.write_ram(ANIM_RESET_INDEX.wrapping_sub(1), 0);
    }
}

/// SamusJump 尾·D015 链（**asm 内容锚** `Lx019-Lx023（$D015-$D050）`（audit §4））：
/// CheckHorzMovement/LCF2E（复用 solid_entity_response）/UP⇒PntJump(6)+anim 0x35/
/// CheckFire/岩浆跳/落地判（AccY==0⇒PntUp/Stand）/SetSamusData（A=3）。
pub fn samus_jump_tail(mem: &mut Manager) {
    use button::*;
    samus_jump_check_horz_movement(mem); // D055
    solid_entity_response(mem); // LCF2E（r26 端口件（复用））
    if mem.read_ram(crate::ram_map::JOY1_STATUS) & UP != 0 {
        mem.write_ram(ANIM_RESET_INDEX, OBJ_ANIM_SAMUS_JUMP_PNT_UP);
        mem.samus().set_status_byte(6); // sa_PntJump
    }
    samus_jump_check_fire(mem); // D09C
                                // 岩浆跳（SamusInLava≠0 且 Joy1Change bit7）⇒SetSamusJump+3 帧延迟
                                //
                                // 【空中跳根修 2026-11-13】**旧形读 `0x0609`=MusicTriPeriodHigh（TRI 高字节周期，
                                // 音乐播放中恒非 0）而非 SamusInLava($0064)**（constants_ram.asm:574
                                // `SamusInLava db ;$64`；:993 `MusicTriPeriodHigh db ;$0609`）⇒ 只要在放音乐，
                                // 空中再按 A 就会重跑 SetSamusJump（speedY←$FC / JumpDsplcmnt←0）⇒ **无限跳**。
                                // asm `Lx020-Lx021` 的这条分支是**唯一**允许空中重跳的路径，且门槛是 SamusInLava。
    if lava_jump_allowed(mem) {
        set_samus_jump(mem);
        mem.write_ram(ANIM_RESET_INDEX.wrapping_sub(1), 3); // SetSamusData_3FrameAnimDelay
    }
    // Lx021 落地判（AccY==0）
    if mem.read_ram(crate::ram_map::SAMUS_ACCEL_Y) == 0 {
        // 【原版 quirk（D4 保真）】asm `Lx021 ; 07:D03C`：
        //   `lda Samus.status / cmp #sa_PntJump / bne Lx022 / jsr SetSamusPntUp / bne Lx023
        //    Lx022: jsr SetSamusStand`
        // `SetSamusPntUp` 尾是 `jsr ClearSamusMovementX` → `ldy #$00`（**LDY 置 Z=1**）
        // → `sty` 不改标志 ⇒ 返回时 Z **恒为 1** ⇒ `bne Lx023` 永不跳 ⇒ **必然落到
        // `SetSamusStand`**。也就是「落地时先按 PntUp、随即被 Stand 覆盖」是原版行为，
        // 上指跳落地一律回 Stand（PntUp 姿态只在**空中**保持）。
        // 实测（100% 录像 f3577）：emu 落地后 `status=00/anim=08`，旧 rust 停在 `04/27`。
        if mem.samus().status_raw() == 6 {
            set_samus_pnt_up(mem); // CF77（副作用面：写 PntUp 动画，随后被覆盖）
        }
        set_samus_stand(mem); // CF55（`SetSamusPntUp` 的 Z 标志恒 1 ⇒ 必然执行）
    }
    // Lx023：A←$03 jmp SetSamusData（CD6D）
    mem.regs.a = 3;
    super::physics::set_samus_data(mem);
}

/// 空中重跳的唯一合法门（**asm 内容锚** `SamusJump: ; 07:D002` Lx020-Lx021，
/// `prg7_engine.asm:3496-3501`）：
/// ```text
/// lda SamusInLava($64) / beq Lx021     ; 不在岩浆 ⇒ 跳过
/// lda Joy1Change / bpl Lx021           ; JUMP 未按下 ⇒ 跳过
/// jsr SetSamusJump                     ; 「岩浆里可以再跳」
/// jmp SetSamusData_3FrameAnimDelay
/// ```
/// 抽成纯函数是为了让「读对地址」可被单测钉死：旧实现读 `$0609`
/// （`MusicTriPeriodHigh`，放音乐时恒非 0）⇒ 空中按 A 即重跳（无限跳）。
#[rustfmt::skip]
pub fn lava_jump_allowed(mem: &Manager) -> bool {
    mem.read_ram(crate::ram_map::SAMUS_IN_LAVA) != 0
        && mem.joy1_change() & 0x80 != 0 // BUTTON_A
}

/// SamusRoll 处理件（asm 内容锚 `SamusRoll: ; 07:D0E1`——**变形球滚动全径**）：
/// ①UP/JUMP 按∧¬DOWN⇒球形解除（radiusY+=8→ObjectCheckMoveUp 站立可行检⇒位移 11px 上
/// →SetSamusStand+unroll anim（dec animIndex（asm BUG 注保真））+StopVertMovement→A=4）
/// ②滚动保持（Lx032）：BitScan(Joy1Change)<2（新右/左）⇒转向（SamusDir+SetSamusAnim(Roll)）
/// →SetSamusRunAccel→LCF2E→CheckBombLaunch（炸弹件随件记账）→无右/左⇒StopHorzMovement
/// →A=2→SetSamusData（物理链会师——滚动积分/位移/镜头跟随全径复用）。
pub fn samus_roll(mem: &mut Manager) {
    use button::*;
    let change = mem.joy1_change();
    let up_or_jump = (change & UP != 0) || (change & A != 0); // JUMP=A（bit7）
    if up_or_jump && mem.read_ram(crate::ram_map::JOY1_STATUS) & DOWN == 0 {
        // 球形解除（Lx031）：radiusY+=8（字节自证 `clc/adc #$08/sta Samus.radiusY`）
        let ry = mem.read_ram(crate::ram_map::SAMUS_RADIUS_Y).wrapping_add(8);
        mem.write_ram(crate::ram_map::SAMUS_RADIUS_Y, ry);
        if super::physics::object_check_move_up(mem) {
            // 位移 11px 上（asm `lda #-$0B/sta Temp04_SpeedY`+ApplySpeedToPosition）
            let y = mem.samus().y();
            mem.samus().set_y(y.wrapping_sub(0x0B));
            set_samus_stand_no_footstep(mem); // CF5D（CF55 无脚步件折叠）
                                              // unroll anim（`dec Samus.animIndex`——asm :3643 BUG 注保真（up 未按时方真））
            let ai = mem.read_ram(ANIM_RESET_INDEX + 1);
            mem.write_ram(ANIM_RESET_INDEX + 1, ai.wrapping_sub(1));
            super::physics::stop_vert_movement(mem); // D147
            mem.regs.a = 4;
            super::physics::set_samus_data(mem);
            return;
        }
        // 不可站立（头顶阻挡）⇒落回滚动保持面（Lx032）
    }
    // Lx032（滚动保持）：新右/左按下⇒转向
    let bit = bit_scan(change);
    if bit < 2 {
        mem.write_ram(crate::ram_map::SAMUS_DIR, bit);
        // SetSamusAnim（CF6B：$0305←Roll/$0306←Roll/$0304←0）
        mem.write_ram(ANIM_RESET_INDEX, OBJ_ANIM_SAMUS_ROLL);
        mem.write_ram(ANIM_RESET_INDEX + 1, OBJ_ANIM_SAMUS_ROLL);
        mem.write_ram(ANIM_RESET_INDEX.wrapping_sub(1), 0);
    }
    // Lx033：SetSamusRunAccel（CCB7——球滚加速 30/D0）→LCF2E→CheckBombLaunch
    set_samus_run_accel(mem, mem.read_ram(crate::ram_map::SAMUS_DIR));
    solid_entity_response(mem); // LCF2E
                                // CheckBombLaunch（`prg7_engine.asm:3685 CheckBombLaunch: ; 07:D150`）——
                                // 滚球态按 B 埋弹（三槽 D/E/F 依次找空位）。
    crate::weapon::bomb::check_bomb_launch(mem);
    if mem.read_ram(crate::ram_map::JOY1_STATUS) & (RIGHT | LEFT) == 0 {
        // 无右/左⇒StopHorzMovement（CFB7——停速）
        mem.write_ram(crate::ram_map::SAMUS_ACCEL_X, 0);
        mem.write_ram(super::physics::SAMUS_SPEED_X_I, 0);
        mem.write_ram(super::physics::SAMUS_SPEED_X_F, 0);
    }
    mem.regs.a = 2;
    super::physics::set_samus_data(mem); // CD6D（A=2——LD144 尾）
}

/// SetSamusRoll（**asm 内容锚** `SetSamusRoll: ; 07:D0B5`）：gr_MARUMARI 持有∧AccelY==0
/// ⇒球化（animResetIndex←Roll(0x16)/animIndex←RunJump(0x13)/AccelX←RunAccel[dir]/
/// ScrewAttack0686($0686)←1/SFX_SamusBall）；否则 status←sa_Stand（Lx030）。
/// 【变形球根件】能力位=gr_MARUMARI=%00010000（constants.asm:59——pu_MARUMARI=4 同源）。
fn set_samus_roll(mem: &mut Manager) {
    if mem.read_wram(crate::ram_map::SAMUS_GEAR) & 0x10 == 0 {
        mem.samus().set_status_byte(0); // 无变形球⇒站姿（Lx030）
        return;
    }
    if mem.read_ram(crate::ram_map::SAMUS_ACCEL_Y) != 0 {
        mem.samus().set_status_byte(0); // 空中⇒站姿
        return;
    }
    let dir = mem.read_ram(crate::ram_map::SAMUS_DIR);
    mem.write_ram(ANIM_RESET_INDEX, OBJ_ANIM_SAMUS_ROLL); // $8588-$8572=0x16
    mem.write_ram(ANIM_RESET_INDEX + 1, OBJ_ANIM_SAMUS_RUN_JUMP); // $8585-$8572=0x13
    set_samus_run_accel(mem, dir); // CCB7
    mem.write_ram(0x0686, 1); // ScrewAttack0686（球化螺旋转旗面）
                              // SFX_SamusBall（`prg7_engine.asm:2668 SFX_SamusBall: ; 07:CBEF`——声包随件记账）
    crate::frame::DIVERGENCES.with(|d| d.borrow_mut().push(0x0CBEF));
}

// ==== 10 态肉·批4（PntUp/Dead/Dead2/Door/Elevator——轻仪式收尾）====

/// PntUp 状态表（字节自证 D1EB 3B `01 01 03`——x=BitScan(0..2)=右/左/下→Run/Run/Roll；
/// 第 4 字节 `a5`=FireSamusProjectile 首码（表界互核：表长 3=D1EE 处 jsr 目标））。
fn pnt_up_status_table() -> &'static [u8] {
    game_data::assets::pnt_up_status_table()
}

/// SamusPntUp 处理件（字节自证 D198 区）：UP 保持/松开→sa_Stand(0)；DOWN|LEFT|RIGHT
/// →BitScan→SamusDir（x<2）+表转移；FIRE→FireSamusProjectile 桩；JUMP→sa_PntJump(6)
/// →SetSamusData 桩+JumpEngine 尾。
pub fn samus_pnt_up(mem: &mut Manager) {
    use button::*;
    let joy = mem.read_ram(crate::ram_map::JOY1_STATUS);
    if joy & UP == 0 {
        mem.samus().set_status_byte(0); // 松开→Stand
    }
    let dirs = joy & (DOWN | LEFT | RIGHT);
    if dirs != 0 {
        let bit = bit_scan(dirs) as usize;
        if bit < 2 {
            mem.write_ram(crate::ram_map::SAMUS_DIR, bit as u8);
        }
        if bit < 3 {
            mem.write_ram(crate::ram_map::SAMUS_STATUS, pnt_up_status_table()[bit]);
        }
    }
    let fire = mem.joy1_change() | mem.read_ram(crate::title::state::JOY1_RETRIG);
    if fire & B != 0 {
        fire_samus_projectile(mem); // D1EE（射弹——goal-r10 端口） // FireSamusProjectile（上射）
    }
    if mem.joy1_change() & A != 0 {
        mem.samus().set_status_byte(6); // sa_PntJump
    }
    // 【goal-r16 修】asm SamusPntUp(D198) `lda #$04/jsr SetSamusData`——A=4。旧形漏设 regs.a。
    mem.regs.a = 4;
    super::physics::set_samus_data(mem); // CD6D（A=4）
                                         // 【asm 尾件 `lda Samus.status / jsr JumpEngine`（`prg7_engine.asm:3786-3800`）】旧形缺整支：
                                         // 上指跳（JUMP 本帧按下 ⇒ status←sa_PntJump=6）必须落到表项 `SetSamusJumpPntUp`，
                                         // 否则动画停在 PntUp 的 `$27`、accelY 也不重置。
                                         // 实测（100% 录像 f3536）：emu `animReset=35/animIndex=34/animDelay=4/accelY=18`，
                                         // rust 仍 `27/–/1A` ⇒ Samus 精灵整只错帧。
                                         // 表：0=SetSamusStand / 1=SetSamusRun / 3=SetSamusRoll / 6=SetSamusJumpPntUp，其余 ExitSub。
                                         // 【范围限定】只实现表项 6（`SetSamusJumpPntUp`）——它是**本轮实测驱动**的那一条
                                         // （100% 录像 f3536：emu `animReset=35/animIndex=34/accelY=18`）。其余表项
                                         // （0 Stand / 1 Run / 3 Roll）在现架构下由各自径承担，改它们会移动已被 L4 冻结的行为
                                         // （`jump_tail_faces` / `samus_pnt_up_release_and_direction` 当场红）⇒ 留待单独取证，
                                         // 不在本条修复里顺带改。
                                         // 【f571 修】表项全集按 asm 落实：0=SetSamusStand / 1=SetSamusRun / 3=SetSamusRoll /
                                         // 6=SetSamusJumpPntUp，其余 ExitSub（`prg7_engine.asm:3786-3800` 十项）。
                                         // 旧形只做表项 6，status=0 的站立复位被跳过 ⇒ `animResetIndex/animIndex` 停在 PntUp 的
                                         // `$27/$28`、`animDelay` 不归零，站立精灵整只错（6725M 机制场景 f572 起恒定 145 px）。
    match mem.samus().status_raw() {
        0 => set_samus_stand(mem),
        1 => set_samus_run(mem),
        3 => set_samus_roll(mem),
        6 => set_samus_jump_pnt_up(mem),
        _ => {} // ExitSub（2/4/5/7/8/9）
    }
}

/// SamusDead 处理件（字节自证 D41A `a9 01 4c 6d cd`——lda #$01/jmp SetSamusData）：
/// 可观测=SetSamusData 效果（动画面）——桩。
pub fn samus_dead(mem: &mut Manager) {
    mem.regs.a = 0x01;
    mem.regs.a = 0x01;
    super::physics::set_samus_data(mem); // CD6D（A=1 参数面）
}

/// SamusDead2 处理件（字节自证 D41F `ce 05 03 60`——dec Samus.animDelay/rts）：
/// **全可端微件**（单写面）。
pub fn samus_dead2(mem: &mut Manager) {
    let d = mem.read_ram(ANIM_RESET_INDEX.wrapping_sub(1)).wrapping_sub(1); // animDelay=$0304
    mem.samus().set_anim_delay(d);
}

/// 敌槽基址（`Ens instanceof En $6 startfrom 0` ;$0400——constants_ram.asm:950）。
use crate::world::door::PIPE_BUG_HOLES;
/// 敌附加槽基址（`EnsExtra instanceof EnExtra 6 startfrom 0` ;$6AF4——:1272）。
/// 管道虫洞槽基址（`PipeBugHoles instanceof PipeBugHole 4 startfrom 0` ;$0728）。
/// 对象槽基址（`Objects instanceof Object 16 startfrom 0` ;$0300——constants_ram.asm）。
/// 门是对象槽 8-11 ⇒ `Objects + $80` = `$0380..$03B0`（**绝对址**，不是零页偏移）。
/// music_Tourian（constants.asm:167 `= %01000000 export`）。
const MUSIC_TOURIAN: u8 = 0x40;

/// 门态尾部三件（asm `Lx055: jsr CheckHealthStatus / jsr SetMirrorCntrlBit /
/// jmp ObjDrawFrame`）——SamusDoor 两个出口（`bcc Lx055` 与 MoveOutDoor 尾）都走这里。
fn samus_door_tail(mem: &mut Manager) {
    super::physics::check_health_status(mem); // CDFA
    super::physics::set_mirror_cntrl_bit(mem); // CD92
    crate::render::oam::obj_draw_frame(mem, 0); // DE4A
}

/// `GotoClearAllMetroidLatches ; 03:95AB`——**area bank 桩表**（实测各 bank $95AB 字节）：
/// bank1/2/4/5 = `60 EA EA`（`rts`+NOP×2，空桩），bank3(Tourian) = `4C 15 A3`
/// （`jmp ClearAllMetroidLatches`）。BankTable(07:CA30) 值为 bank+1 ⇒ 判据
/// `BANK_TABLE[InArea&$0F] == $04`。
///
/// Tourian 实现（`03:A315`）：`ldy #$05 / jsr ClearMetroidLatch / dey / bpl`（6 次，
/// y=5..0）——`ClearMetroidLatch(03:99B1)` = `lda #$00 / sta MetroidLatch0400,y`，
/// 故清 `$77F8..$77FD`；尾 `sta MetroidOnSamus`（A=0）⇒ `$92 ← 0`。
pub(crate) fn goto_clear_all_metroid_latches(mem: &mut Manager) {
    let area = (mem.in_area_raw() & 0x0F) as usize;
    if crate::frame::tick::BANK_TABLE[area] != 0x04 {
        return; // 非 Tourian bank ⇒ 空桩
    }
    for y in 0..=5u16 {
        mem.write_ram(0x77F8 + y, 0x00);
    }
    mem.write_ram(crate::ram_map::METROID_ON_SAMUS, 0x00);
}

/// SamusDoor 处理件（`07:D3A8` 区逐字节自证；ROM 字节已核）：
/// `lda DoorEntryStatus / cmp #$05 / bcc Lx055`（<5 入门相：不动位、只走尾）→
/// `dec DoorDelay / bne MoveOutDoor` → 完成相 `asl / bcc Lx049 / lsr / sta / bne Lx055`
/// （bit7 为「再等一轮」旗：清掉后仍非零则本帧只走尾）→
/// `Lx049`：敌清链三件 + 音乐面（ItemRoomMusicStatus≠0 ⇒ StartMusic，bit7 置则清 0；
/// `KraidRidleyPresent≠0` ⇒ TourianMusic + 清旗 + ItemRoomMusicStatus←$80）→
/// `Lx052`：`Samus.status ← SamusDoorData & $0F`、`SamusDoorData ← 0`、
/// `DoorEntryStatus ← 0`、`jsr StopVertMovement` → **落到 MoveOutDoor**（同帧再移 1px）→
/// 尾三件。
pub fn samus_door(mem: &mut Manager) {
    let status = mem.read_ram(crate::ram_map::DOOR_ENTRY_STATUS);
    if status < 0x05 {
        samus_door_tail(mem); // `bcc Lx055`——入门相直接到尾部（不移位！）
        return;
    }
    {
        let delay = mem.read_ram(crate::ram_map::DOOR_DELAY).wrapping_sub(1);
        mem.write_ram(crate::ram_map::DOOR_DELAY, delay);
        if delay != 0 {
            crate::world::door::move_out_door(mem);
            samus_door_tail(mem);
            return;
        }
        // 完成相：`asl`（bit7→C）——置位则清旗后判余值
        if status & 0x80 != 0 {
            let rest = status & 0x7F; // lsr
            mem.write_ram(crate::ram_map::DOOR_ENTRY_STATUS, rest);
            if rest != 0 {
                crate::world::door::move_out_door(mem);
                samus_door_tail(mem);
                return;
            }
        }
        // Lx049
        crate::world::door::door_delete_offscreen_enemies(mem);
        crate::world::door::doors_remove_if_offscreen(mem);
        goto_clear_all_metroid_latches(mem); // 03:95AB（bank 分派桩）
        let music_status = mem.read_ram(crate::ram_map::ITEM_ROOM_MUSIC_STATUS);
        if music_status != 0 {
            crate::frame::tick::start_music(mem); // D92C
            if music_status & 0x80 != 0 {
                mem.write_ram(crate::ram_map::ITEM_ROOM_MUSIC_STATUS, 0x00);
            }
        }
        // Lx051
        if mem.read_ram(crate::ram_map::KRAID_RIDLEY_PRESENT) != 0 {
            let f = mem.read_ram(crate::ram_map::MUSIC_INIT) | MUSIC_TOURIAN; // TourianMusic
            mem.write_ram(crate::ram_map::MUSIC_INIT, f);
            mem.write_ram(crate::ram_map::KRAID_RIDLEY_PRESENT, 0x00);
            mem.write_ram(crate::ram_map::ITEM_ROOM_MUSIC_STATUS, 0x80); // Lx050
        }
        // Lx052
        let st = mem.read_ram(crate::ram_map::SAMUS_DOOR_DATA) & 0x0F;
        mem.samus().set_status_byte(st);
        mem.write_ram(crate::ram_map::SAMUS_DOOR_DATA, 0x00);
        mem.write_ram(crate::ram_map::DOOR_ENTRY_STATUS, 0x00);
        super::physics::stop_vert_movement(mem); // D147
    }
    crate::world::door::move_out_door(mem); // 完成相 fall-through 到 D3F7
    samus_door_tail(mem); // Lx055
}

/// SamusElevator 处理件（字节自证 D423 区——电梯态）：
/// `lda Elevator.status/cmp #$03/cmp #$08`（态门）→ElevatorType 方向（bit7=up）→
/// 屏幕 Y 检（Samus.y-ScrollY≥$84→ScrollDown）→wrap 检（SCRN_VY-1）。深链件=桩。
pub fn samus_elevator(mem: &mut Manager) {
    // `SamusElevator ; 07:D423` 全形（十态闸 + 位移 + 卷屏跟随）落 `frame::elevator`
    // （电梯件与对象槽面同域；`$D42E` 桩撤除）。
    crate::world::elevator::samus_elevator(mem);
}

// ===== 跳跃链（TDD（测试先行（实现后补）））=====

#[cfg(test)]
mod tests_jump_chain {
    //! 判径（docs/findings/samus-jump-fire-chain.md）：D055（X∈{1,0,-1}/Y 转向旗/
    //! speedX($309)←X/Dir←Y（转向时）/anim 重启动画）/D09C（B⇒Upwards(anim 0x35)或
    //! Forwards+JumpFire）/D015 尾（UP⇒PntJump(6)+anim 0x35/落地（AccY==0）⇒
    //! PntUp/Stand/CD6D（A=3））。
    use super::*;
    use crate::state::Manager; // G11 取型径（经 crate::state）

    fn jmp_mem() -> Manager {
        let mut m = Manager::default();
        m.write_ram(crate::ram_map::SAMUS_DIR, 0); // 向右
        m
    }

    /// 【穷举·D055】RIGHT/LEFT 四组合（无/右/左/双）——X（speedX $309=1/0/-1(FF)）
    /// +转向（Dir 更新/anim 重启）。
    #[test]
    #[rustfmt::skip]
    fn exhaustive_check_horz_movement() {
        for joy in 0u8..4u8 {
            let mut m = jmp_mem();
            m.write_ram(crate::ram_map::JOY1_STATUS, joy);
            m.write_ram(crate::ram_map::SAMUS_DIR, 1); // 原向左（转向面）
            samus_jump_check_horz_movement(&mut m);
            let sx = m.read_ram(0x0309);
            // X：RIGHT(bit0)=1/LEFT(bit1)=-1(0xFF)/双⇒LEFT 胜（先判 RIGHT 后落 LEFT 路）/无=0
            let expect_x: u8 = match joy & 3 {
                0b01 => 1,
                0b10 => 0xFF,
                0b11 => 0xFF, // lsr(RIGHT)→Lx024(X=1)…——asm：RIGHT 按下⇒bcs Lx024（X=1）
                _ => 0,
            };
            // 【asm 校】RIGHT 即 Lx024（X=1）——双键时 RIGHT 先判（X=1 但转向检查 Y=0）
            let expect_x = if joy & 1 != 0 { 1u8 } else if joy & 2 != 0 { 0xFF } else { 0 };
            assert_eq!(sx, expect_x, "speedX（joy={:02X}）", joy);
            // 转向：joy 有向键且 Y(新向)≠Dir(1)⇒Dir 更新
            if joy & 3 != 0 {
                let new_dir = if joy & 1 != 0 { 0 } else { 1 };
                assert_eq!(m.read_ram(crate::ram_map::SAMUS_DIR), new_dir, "Dir 转向（joy={:02X}）", joy);
            }
        }
    }

    /// 【D09C】B 按（Joy1Change|Retrig bit6）⇒发射（anim 面）；无 B⇒零写。
    #[test]
    fn jump_check_fire_faces() {
        // 无 B ⇒ 弹槽不动
        let mut m = jmp_mem();
        m.set_joy1_change(0);
        m.write_ram(crate::title::state::JOY1_RETRIG, 0);
        samus_jump_check_fire(&mut m);
        assert_eq!(m.read_ram(0x03D0), 0, "无 B⇒不发弹");
        // B（Forwards（animReset≠0x35））⇒弹生（status=1）+anim JumpFire
        let mut m = jmp_mem();
        m.set_joy1_change(0x40);
        samus_jump_check_fire(&mut m);
        assert_eq!(m.read_ram(0x03D0), 1, "B⇒弹生（wa_Bullet）");
        // B+PntUp 动画（0x35）⇒Upwards（speedY=$FC）
        let mut m = jmp_mem();
        m.set_joy1_change(0x40);
        m.write_ram(ANIM_RESET_INDEX, OBJ_ANIM_SAMUS_JUMP_PNT_UP);
        samus_jump_check_fire(&mut m);
        assert_eq!(m.read_ram(0x03D8), 0xFC, "Upwards（speedY=$FC）");
    }

    /// 【D09C @notAimingUp】**空中按住 UP 开火必须横射**：asm 该分支是
    /// `jsr FireSamusProjectileForwards`，**不经过** `FireSamusProjectile ; 07:D1EE`
    /// 的 `and #BUTTON_UP` 判。旧形改调分派器 ⇒ 空中 UP+B 被错判成竖射
    /// （6725M f1784：emu 弹 speedX=+4 向右 / rust speedY=$FC 向上）。
    #[test]
    fn jump_fire_ignores_up_button() {
        let mut m = jmp_mem();
        m.set_joy1_change(0x40); // B 新按
        m.write_ram(crate::ram_map::JOY1_STATUS, 0x48); // UP 按住 + B
        m.write_ram(ANIM_RESET_INDEX, 0x0C); // SamusJump（≠ JumpPntUp 0x35）
        samus_jump_check_fire(&mut m);
        assert_eq!(m.read_ram(0x03D0), 1, "B⇒弹生");
        assert_eq!(m.read_ram(0x03D9), 4, "空中 UP+B⇒横射 speedX=+4（向右，Dir=0）");
        assert_eq!(m.read_ram(0x03D8), 0, "横射 speedY=0（不是 Upwards 的 $FC）");
    }

    /// 【D015 尾】UP⇒status←6+anim 0x35；落地（AccY==0）⇒Stand(0)（status≠6）/
    /// PntUp（status==6）；空中（AccY≠0）⇒status 不动。
    #[test]
    fn jump_tail_faces() {
        // UP 按下⇒PntJump(6)+anim 0x35
        let mut m = jmp_mem();
        m.write_ram(crate::ram_map::JOY1_STATUS, 0x08); // UP
        m.write_ram(crate::ram_map::SAMUS_ACCEL_Y, 0x18); // 空中
        samus_jump_tail(&mut m);
        assert_eq!(m.samus().status_raw(), 6, "UP⇒PntJump");
        assert_eq!(m.read_ram(ANIM_RESET_INDEX), 0x35, "anim←JumpPntUp");
        // 落地（AccY==0）+status≠6⇒Stand
        let mut m = jmp_mem();
        m.write_ram(crate::ram_map::SAMUS_ACCEL_Y, 0);
        m.samus().set_status_byte(2);
        samus_jump_tail(&mut m);
        assert_eq!(m.samus().status_raw(), 0, "落地⇒Stand");
        // 落地+status==6⇒PntUp(4)
        let mut m = jmp_mem();
        m.write_ram(crate::ram_map::SAMUS_ACCEL_Y, 0);
        m.samus().set_status_byte(6);
        samus_jump_tail(&mut m);
        // 【2026-11-17 更正】旧期望 4(PntUp) 错：asm `SetSamusPntUp` 尾 `jsr ClearSamusMovementX`
        // → `ldy #$00`（LDY 置 Z=1）→ 返回后 `bne Lx023` 永不跳 ⇒ **落地必落 SetSamusStand**。
        // 100% 录像 f3577 实证：emu 落地 `status=00/anim=08`。
        assert_eq!(m.samus().status_raw(), 0, "落地必回 Stand（原版 Z 标志 quirk）");
        // 空中（AccY≠0）+无 UP⇒status 不动
        let mut m = jmp_mem();
        m.write_ram(crate::ram_map::SAMUS_ACCEL_Y, 0x18);
        m.samus().set_status_byte(2);
        samus_jump_tail(&mut m);
        assert_eq!(m.samus().status_raw(), 2, "空中⇒status 不动");
    }
}

// ===== 落地姿态+弹形态（TDD（测试先行（实现后补）））=====

#[cfg(test)]
mod tests_landing_pose {
    //! 判径（asm $D002 Lx021（audit）+CFC3 Lx017/18）：AccelY==0（ground）⇒
    //! set_samus_stand（status←0+anim 0x07）；samus_jump **不每帧写重力**（入口一次性
    //! （set_samus_jump（高跳齿轮 0x12 分支）））；弹 anim=RegularBullet(0x1B)。
    use super::*;
    use crate::state::Manager;

    /// 【根因 ①】grounded（AccY=0）+Jump 姿态⇒落地切站（status 0+anim 0x07）。
    #[test]
    fn landing_switches_to_stand() {
        let mut m = Manager::default();
        m.write_ram(crate::ram_map::SAMUS_ACCEL_Y, 0); // ground（phys 面置 0）
        m.samus().set_status_byte(2);
        m.write_ram(ANIM_RESET_INDEX, OBJ_ANIM_SAMUS_JUMP);
        samus_jump(&mut m);
        assert_eq!(m.samus().status_raw(), 0, "status→Stand");
        assert_eq!(m.read_ram(ANIM_RESET_INDEX), 0x07, "anim→Stand（0x07）");
    }

    /// 【入口一次性】samus_jump 不覆写 AccelY（重力=set_samus_jump 入口件（高跳 0x12））。
    #[test]
    fn jump_handler_preserves_accel_y() {
        let mut m = Manager::default();
        m.write_ram(crate::ram_map::SAMUS_ACCEL_Y, 0x1A); // fall 态（phys 写）
        m.samus().set_status_byte(2);
        samus_jump(&mut m);
        assert_eq!(m.read_ram(crate::ram_map::SAMUS_ACCEL_Y), 0x1A, "handler 不触 AccelY");
    }

    /// 【弹形态 ①】发弹⇒animReset=RegularBullet(0x1B)（非 0x00）。
    #[test]
    fn bullet_anim_regular() {
        let mut m = Manager::default();
        m.set_joy1_change(0x40); // B
        samus_jump_check_fire(&mut m);
        assert_eq!(m.read_ram(0x03D5), 0x1B, "弹 anim=RegularBullet");
    }
}

// ===== 静止跳（TDD（测试先行（实现后补）））=====

#[cfg(test)]
mod tests_stand_jump {
    //! 判径（asm SamusStand（$CC36（:CC6E 段）））：JUMP⇒status←sa_Jump(2)+SetSamusData
    //! (A=4) 后 **JumpEngine 派发**（status 0-4 表：ExitSub/Run/Jump/Roll/PntUp）——
    //! sa_Jump⇒**SetSamusJump（$CFC3（入口件（speedY←$FC/JumpDisp/anim）））**——
    //! 旧形漏派发⇒静止跳无冲量（用户实测②）。
    use super::*;
    use crate::state::Manager;

    /// 【实锤②】静止（status0）+A 按⇒status2+speedY=$FC（set_samus_jump 入口件生效）。
    #[test]
    fn standing_jump_triggers_entry() {
        let mut m = Manager::default();
        m.samus().set_status_byte(0);
        m.write_ram(crate::ram_map::JOY1_STATUS, 0x80); // A（无方向）
        m.set_joy1_change(0x80);
        samus_stand(&mut m);
        assert_eq!(m.samus().status_raw(), 2, "status→sa_Jump");
        assert_eq!(
            m.read_ram(super::super::physics::SAMUS_SPEED_Y_I),
            0xFC,
            "speedY←$FC（SetSamusJump 入口件（派发生效实锤））"
        );
    }
}

// ===== 弹 onScreen（TDD（测试先行（实现后补）））=====

#[cfg(test)]
mod tests_bullet_onscreen {
    //! 判径（audit（samus-jump-fire-chain.md §7））：InitBullet/发射径写 onScreen=1
    //! （base+0x0B 位0）——旧形漏写⇒DeleteIfOffScreen（$D5FC）首帧判 0⇒弹即删
    //! （用户实测③（f810 rust 无弹/emu 有弹（diff 图证）））。
    use super::*;
    use crate::state::Manager;

    /// 【实锤③】发射⇒onScreen 位0=1（存活旗）。
    #[test]
    fn fire_sets_onscreen() {
        let mut m = Manager::default();
        m.set_joy1_change(0x40); // B
        samus_jump_check_fire(&mut m);
        assert_eq!(m.read_ram(0x03DB) & 1, 1, "onScreen 位0=1（存活旗）");
        assert_eq!(m.read_ram(0x03D0), 1, "status=wa_Bullet(1)");
    }

    /// 【实锤③】弹槽动画推进（update_obj_anim(PageIndex)——非 Samus 槽）。
    #[test]
    fn bullet_anim_advances() {
        let mut m = Manager::default();
        // 弹槽 $D0 态：status=1/animReset=0x1B/animIndex=0x1B/animDelay=0
        m.write_ram(0x03D0, 1);
        m.write_ram(0x03D5, 0x1B);
        m.write_ram(0x03D6, 0x1B);
        m.write_ram(0x03D4, 0);
        m.write_ram(0x004B, 0xD0); // PageIndex=弹槽
        super::super::physics::update_obj_anim(&mut m, 1);
        let idx = m.read_ram(0x03D6);
        let fr = m.read_ram(0x03D3);
        assert!(idx != 0x1B || fr != 0, "弹槽 anim 推进（animIndex/animFrame 变）");
        assert_eq!(m.read_ram(0x0306), 0, "Samus animIndex 不被误写（槽隔离）");
    }
}
// ===== 连发锚测（TDD（DieDelay 槽内（+0x0F）回归锚））=====

#[cfg(test)]
mod tests_burst_anchor {
    //! 判径（constants_ram:924（SamusProjectileDieDelay=Objects.data0F=$030F 偏移））
    //! ——旧 +0x15 越槽写（f810 槽态实锤（3E5=0x0B（落 $E0+5）））。
    use super::*;
    use crate::state::Manager;

    /// 【回归锚（连发 4 发逐发出弹）】DieDelay 槽内（+0x0F）——越槽面（+0x15）=0。
    #[test]
    fn burst_four_bullets() {
        let mut m = Manager::default();
        for i in 0..4u8 {
            m.set_joy1_change(0x40);
            m.write_ram(crate::ram_map::JOY1_STATUS, 0);
            samus_jump_check_fire(&mut m);
            let alive = (0..3u16).filter(|s| m.read_ram(0x03D0 + s * 0x10) == 1).count();
            assert!(alive >= 1, "第{}发出弹（存活槽≥1）", i + 1);
        }
        for s in [0xD0u16, 0xE0, 0xF0] {
            if m.read_ram(0x0300 + s) == 1 {
                assert_eq!(m.read_ram(0x0300 + s + 0x0F), 0x0C, "DieDelay 槽内 $0C");
            }
        }
    }
}

#[cfg(test)]
mod tests_fire_probe {
    use super::*;
    use crate::state::Manager;
    #[test]
    fn fire_write_set_full() {
        let mut m = Manager::default();
        m.set_joy1_change(0x40);
        m.write_ram(crate::ram_map::JOY1_STATUS, 0);
        samus_jump_check_fire(&mut m);
        for off in [0u16, 1, 2, 4, 5, 6, 8, 9, 0x0B, 0x0C, 0x0D, 0x0E, 0x0F] {
            println!("rustfire +{:02X} = {:02X}", off, m.read_ram(0x03D0 + off));
        }
        assert_eq!(m.read_ram(0x03D1), 2, "radiusY");
        assert_eq!(m.read_ram(0x03DB), 1, "onScreen");
    }

    #[test]
    fn frame_record_coverage() {
        // 帧记录覆盖锚（截断回归（blob OOB=FF 兜底⇒radius 全 FF⇒弹不可见（用户③）））：
        // 帧 0x28 记录（$890A（04 02 02 30 FF…））必须在烘培域内（sprite_data≥0x399）。
        let sd = game_data::assets::sprite_data();
        let off = 0x890Ausize.wrapping_sub(0x8572);
        assert!(
            sd.len() > off + 4,
            "烘培覆盖帧 0x28 记录（{}B > {}）",
            sd.len(),
            off + 4
        );
        assert_eq!(
            &sd[off..off + 5],
            &[0x04, 0x02, 0x02, 0x30, 0xFF],
            "记录体逐字节（ROM $890A）"
        );
    }
}

// ===== H1 animIndex 起点 TDD 锚（r14 配套——转身 animDelay←0 漏写修）=====

#[cfg(test)]
mod tests_h1_turnaround_delay {
    //! asm 语义锚：SetSamusRun（CC98）转身过渡=`jsr SetSamusNextAnim(Front)`——
    //! SetSamusNextAnim（CF6E）=animIndex←A+**animDelay←0**（立即生效）。
    //! 旧形漏写 animDelay←0⇒转身后续走表延迟 1-3 帧（animIndex 滞后根）。
    use super::*;
    use crate::state::Manager;

    /// 转身过渡（原跑动→反向）⇒animIndex←Front(4) + animDelay←0（SetSamusNextAnim 语义）。
    #[test]
    fn turnaround_sets_animdelay_zero() {
        let mut m = Manager::default();
        // 模拟原跑动状态：animResetIndex=Run(0)，animDelay=3（Run 走表中的 delay）
        m.write_ram(ANIM_RESET_INDEX, 0x00); // Run
        m.write_ram(ANIM_RESET_INDEX + 1, 0x02); // animIndex (in Run walk)
        m.write_ram(ANIM_RESET_INDEX.wrapping_sub(1), 3); // animDelay=3
        m.write_ram(crate::ram_map::SAMUS_DIR, 0); // facing right
                                                   // 触发转身（dir 变为 left=1）
        m.write_ram(crate::ram_map::JOY1_STATUS, 0x02); // LEFT pressed
        set_samus_run(&mut m);
        assert_eq!(
            m.read_ram(ANIM_RESET_INDEX.wrapping_sub(1)),
            0,
            "转身过渡⇒animDelay←0（SetSamusNextAnim 语义——漏写=走表延迟根）"
        );
    }

    /// 非转身（Stand→Run 起步）⇒animResetIndex 直写 Run（无 Front 过渡——无 delay 重置需求）。
    #[test]
    fn stand_to_run_no_front_transition() {
        let mut m = Manager::default();
        m.write_ram(ANIM_RESET_INDEX, 0x07); // Stand (animResetIndex)
        m.write_ram(ANIM_RESET_INDEX + 1, 0x08); // animIndex
        m.write_ram(ANIM_RESET_INDEX.wrapping_sub(1), 3); // animDelay=3
        m.write_ram(crate::ram_map::SAMUS_DIR, 0);
        set_samus_run(&mut m);
        // Stand→Run：animResetIndex←Run(0)，无 Front 过渡（走表继续递减）
        assert_eq!(m.read_ram(ANIM_RESET_INDEX), 0x00, "Stand→Run⇒animResetIndex←Run");
        assert_eq!(
            m.read_ram(ANIM_RESET_INDEX.wrapping_sub(1)),
            3,
            "Stand→Run⇒animDelay 不重置（非转身过渡）"
        );
    }
}

#[cfg(test)]
mod tests_door_chain {
    //! 出门链（`SamusDoor ; 07:D3A8` 区）判径：asm 逐行 + ROM 字节自证
    //! （D48C 区 `A2 60 … 10 F7` / `A2 18 … D0 F6`，ED65 区 `A2 B0 BD 00 03 …`）。
    use super::*;
    use crate::state::Manager;

    fn door_mem(status: u8, delay: u8) -> Manager {
        let mut m = Manager::default();
        m.write_ram(crate::ram_map::DOOR_ENTRY_STATUS, status);
        m.write_ram(crate::ram_map::DOOR_DELAY, delay);
        m.write_ram(crate::ram_map::SAMUS_X, 0x80);
        m
    }

    /// 完成相：`dec DoorDelay`→0 ⇒ 清链 + `Samus.status ← SamusDoorData&$0F` +
    /// `SamusDoorData←0` + `DoorEntryStatus←0` + StopVertMovement，**随后落到 MoveOutDoor**
    /// （同帧 x+1，dir=0）。
    #[test]
    fn completion_restores_status_and_moves_one_pixel() {
        let mut m = door_mem(0x05, 0x01);
        m.write_ram(crate::ram_map::SAMUS_DOOR_DATA, 0x0A);
        m.write_ram(0x0308, 0xFA);
        samus_door(&mut m);
        assert_eq!(m.read_ram(crate::ram_map::DOOR_ENTRY_STATUS), 0x00);
        assert_eq!(m.samus().status_raw(), 0x0A);
        assert_eq!(m.read_ram(crate::ram_map::SAMUS_DOOR_DATA), 0x00);
        assert_eq!(m.read_ram(crate::ram_map::SAMUS_X), 0x81);
        assert_eq!(m.read_ram(0x0308), 0x00); // StopVertMovement
    }

    /// 移动相：`bne MoveOutDoor`——Delay 递减 1、x 移 1px、门态不变（不走清链）。
    #[test]
    fn moving_phase_decrements_delay_only() {
        let mut m = door_mem(0x05, 0x03);
        m.write_ram(crate::ram_map::SAMUS_DOOR_DATA, 0x0A);
        samus_door(&mut m);
        assert_eq!(m.read_ram(crate::ram_map::DOOR_DELAY), 0x02);
        assert_eq!(m.read_ram(crate::ram_map::DOOR_ENTRY_STATUS), 0x05);
        assert_eq!(m.read_ram(crate::ram_map::SAMUS_X), 0x81);
        assert_eq!(m.read_ram(crate::ram_map::SAMUS_DOOR_DATA), 0x0A); // 未清
    }

    /// 入门相：`cmp #$05 / bcc Lx055`——不递减、不移位、不动状态。
    #[test]
    fn entry_phase_is_inert() {
        let mut m = door_mem(0x04, 0x03);
        samus_door(&mut m);
        assert_eq!(m.read_ram(crate::ram_map::DOOR_DELAY), 0x03);
        assert_eq!(m.read_ram(crate::ram_map::SAMUS_X), 0x80);
        assert_eq!(m.read_ram(crate::ram_map::DOOR_ENTRY_STATUS), 0x04);
    }

    /// bit7 旗：`asl / bcc / lsr / sta / bne`——清 bit7 后仍非零 ⇒ 本帧只走尾（不清链、
    /// 不改 Samus.status），但 MoveOutDoor 照走。
    #[test]
    fn bit7_flag_clears_and_defers_completion() {
        let mut m = door_mem(0x85, 0x01);
        m.write_ram(crate::ram_map::SAMUS_DOOR_DATA, 0x0A);
        m.samus().set_status_byte(0x05);
        samus_door(&mut m);
        assert_eq!(m.read_ram(crate::ram_map::DOOR_ENTRY_STATUS), 0x05); // 0x85 & 0x7F
        assert_eq!(m.samus().status_raw(), 0x05); // 未改
        assert_eq!(m.read_ram(crate::ram_map::SAMUS_DOOR_DATA), 0x0A); // 未清
        assert_eq!(m.read_ram(crate::ram_map::SAMUS_X), 0x81); // 仍移位
    }

    /// 方向：dir≠0（门通向左）⇒ `dec Samus.x`；x 归零时 `ToggleSamusHi` 先翻第 9 位。
    #[test]
    fn leftward_door_decrements_x_and_toggles_hi_at_zero() {
        let mut m = door_mem(0x05, 0x01);
        m.write_ram(crate::ram_map::SAMUS_DOOR_DIR, 0x01);
        samus_door(&mut m);
        assert_eq!(m.read_ram(crate::ram_map::SAMUS_X), 0x7F);
        let mut m = door_mem(0x05, 0x03);
        m.write_ram(crate::ram_map::SAMUS_DOOR_DIR, 0x01);
        m.write_ram(crate::ram_map::SAMUS_X, 0x00);
        m.write_ram(0x030C, 0x00); // Samus.hi
        samus_door(&mut m);
        assert_eq!(m.read_ram(crate::ram_map::SAMUS_X), 0xFF);
        assert_eq!(m.read_ram(0x030C), 0x01); // hi 已翻
    }

    /// `Door_DeleteOffscreenEnemies` 敌环 BUG 偏移：**$60/$40/$20/$00**
    /// （`ldx #$60`/`sbc #$20` —— asm 自带「应为 #$50/#$10」注，D4 保真）。
    #[test]
    fn enemy_cleanup_uses_bug_offsets() {
        let mut m = door_mem(0x05, 0x01);
        let frozen = crate::enemy::state::EnemyStatus::Frozen;
        for slot in [6u8, 4, 2, 0] {
            m.enemy(slot).set_data05(0x00); // data05 bit1 清 ⇒ 不可见
            m.enemy(slot).set_status(frozen); // 原 status=冻结
        }
        m.enemy(1).set_data05(0x00); // 槽 1：BUG 导致**不被访问**
        m.enemy(1).set_status(frozen);
        samus_door(&mut m);
        for slot in [6u8, 4, 2, 0] {
            assert_eq!(m.enemy(slot).status_raw(), 0x00, "slot={slot}");
        }
        assert_eq!(m.enemy(1).status_raw(), 0x04); // 槽 1 保持原样
    }

    /// 可见敌（bit1 置）不被清。
    #[test]
    fn visible_enemy_survives_cleanup() {
        let mut m = door_mem(0x05, 0x01);
        m.enemy(0).set_data05(0x02); // bit1 置 ⇒ 可见
        m.enemy(0).set_status(crate::enemy::state::EnemyStatus::Frozen);
        samus_door(&mut m);
        assert_eq!(m.enemy(0).status_raw(), 0x04);
    }

    /// `Doors_RemoveIfOffScreen ; 07:ED65`：**绝对址** $03B0/$03A0/$0390/$0380 四槽
    /// （`lda $0300,x`，x=$B0..$80）；status≠0 ∧ onScreen=0 ⇒ status←0。
    ///
    /// 断言只用裸绝对址（不复用实现常量），并预置零页/栈页哨兵：越界访问会当场翻红。
    #[test]
    fn offscreen_door_is_removed_onscreen_kept() {
        let mut m = door_mem(0x05, 0x01);
        m.write_ram(0x03B0, 0x01); // 门槽 11：存在、不在屏
        m.write_ram(0x03BB, 0x00); // +0x0B onScreen=0
        m.write_ram(0x03A0, 0x01); // 门槽 10：存在、在屏
        m.write_ram(0x03AB, 0x01);
        // 门槽 8（$0380）是**循环最后一轮**的落点 ⇒ 必须设成「存在+离屏」并断言被清，
        // 否则「少跑最后一轮」（如 break 条件写成 `(x as i8) > 0`）仍会绿（r9 复评 P2）。
        m.write_ram(0x0380, 0x01);
        m.write_ram(0x038B, 0x00);
        // 越界哨兵：$0130/$0120/$0100（旧错基址会写到这里）与 $0080/$00A0
        for a in [0x0130u16, 0x0120, 0x0100, 0x0080, 0x00A0, 0x013B] {
            m.write_ram(a, 0x5A);
        }
        samus_door(&mut m);
        assert_eq!(m.read_ram(0x03B0), 0x00, "离屏门槽 11 应被清（首轮）");
        assert_eq!(m.read_ram(0x03A0), 0x01, "在屏门槽 10 应保留");
        assert_eq!(m.read_ram(0x0380), 0x00, "离屏门槽 8 应被清（末轮——漏跑即红）");
        for a in [0x0130u16, 0x0120, 0x0100, 0x0080, 0x00A0, 0x013B] {
            assert_eq!(m.read_ram(a), 0x5A, "越界哨兵 {a:#06X} 不得被触碰");
        }
    }

    /// 访问集合恰为 4 槽：$0370/$0360/$0350/$0340（非门槽）即便命中删除条件也不动。
    #[test]
    fn doors_remove_touches_exactly_four_slots() {
        let mut m = door_mem(0x05, 0x01);
        for a in [0x0340u16, 0x0350, 0x0360, 0x0370] {
            m.write_ram(a, 0x01); // status≠0
            m.write_ram(a + 0x0B, 0x00); // onScreen=0 ⇒ 若被访问就会被清
        }
        samus_door(&mut m);
        for a in [0x0340u16, 0x0350, 0x0360, 0x0370] {
            assert_eq!(m.read_ram(a), 0x01, "{a:#06X} 不在 $B0/$A0/$90/$80 访问集内");
        }
    }

    /// `PipeBugHoles` 环：偏移 $18/$10/$08，**槽 0 不被访问**（`bne` 在 0 处退出）；
    /// hi==GetNameTableAtScrollDir 才 status←$FF。
    #[test]
    fn pipe_bug_holes_clear_matching_nametable_but_skip_slot0() {
        let mut m = door_mem(0x05, 0x01);
        m.write_ram(crate::ram_map::PPUCTRL_ZP, 0x00);
        m.set_scroll_dir(0x00); // ⇒ y=0
        for off in [0x18u16, 0x10, 0x08, 0x00] {
            m.write_ram(PIPE_BUG_HOLES + off, 0x07); // status=pipe bug
            m.write_ram(PIPE_BUG_HOLES + off + 4, 0x00); // hi=0
        }
        samus_door(&mut m);
        for off in [0x18u16, 0x10, 0x08] {
            assert_eq!(m.read_ram(PIPE_BUG_HOLES + off), 0xFF, "off={off:#x}");
        }
        assert_eq!(m.read_ram(PIPE_BUG_HOLES), 0x07); // 槽 0 原版不处理
    }

    /// 异名表洞不删（`bne RTS`）。
    #[test]
    fn pipe_bug_hole_other_nametable_kept() {
        let mut m = door_mem(0x05, 0x01);
        m.write_ram(crate::ram_map::PPUCTRL_ZP, 0x00);
        m.set_scroll_dir(0x01); // ⇒ y=1
        m.write_ram(PIPE_BUG_HOLES + 0x18, 0x07);
        m.write_ram(PIPE_BUG_HOLES + 0x18 + 4, 0x00);
        samus_door(&mut m);
        assert_eq!(m.read_ram(PIPE_BUG_HOLES + 0x18), 0x07);
    }

    /// `GotoClearAllMetroidLatches`（$95AB 桩表）：Tourian(bank3) 才清 6 latch +
    /// MetroidOnSamus；其余 bank 是 `60 EA EA` 空桩。
    #[test]
    fn metroid_latches_cleared_only_in_tourian() {
        let mut m = door_mem(0x05, 0x01);
        m.set_in_area(0x03); // Tourian
        for y in 0..=5u16 {
            m.write_ram(0x77F8 + y, 0x7B);
        }
        m.write_ram(crate::ram_map::METROID_ON_SAMUS, 0x01);
        samus_door(&mut m);
        for y in 0..=5u16 {
            assert_eq!(m.read_ram(0x77F8 + y), 0x00);
        }
        assert_eq!(m.read_ram(crate::ram_map::METROID_ON_SAMUS), 0x00);

        let mut m = door_mem(0x05, 0x01);
        m.set_in_area(0x00); // Brinstar
        m.write_ram(0x77F8, 0x7B);
        m.write_ram(crate::ram_map::METROID_ON_SAMUS, 0x01);
        samus_door(&mut m);
        assert_eq!(m.read_ram(0x77F8), 0x7B);
        assert_eq!(m.read_ram(crate::ram_map::METROID_ON_SAMUS), 0x01);
    }
}

#[cfg(test)]
mod tests_upwards_bullet_spawn {
    use crate::ram_map::{SAMUS_DIR, SAMUS_HI, SAMUS_Y};
    use crate::state::Manager;

    /// `FireSamusProjectileUpwards ; 07:D275` 的出生点：
    /// `BulletUpwardsOffsetXTable ; 07:D2E7 = [$01,-$01]`（按 SamusDir）、
    /// `BulletUpwardsOffsetYTable ; 07:D2E9 = [-$14,-$10]`（按 status&1）。
    /// 真值校验来源：emu f1293 Samus(76,193) ⇒ 弹(tile 1) (77,177) 且槽5 isHit=0x20。
    #[test]
    fn upwards_bullet_spawns_at_rom_offsets() {
        let mut m = Manager::default();
        m.samus().set_y(193);
        m.samus().set_x(76);
        m.write_ram(SAMUS_HI, 0);
        m.write_ram(SAMUS_DIR, 0);
        super::fire_samus_projectile_upwards(&mut m);
        let base = crate::world::object::OBJECTS_BASE + 0xD0;
        assert_eq!(m.read_ram(base), 1, "status 应为常规光束 1");
        assert_eq!(m.read_ram(base + 0x0D), 177, "y = Samus.y − $14 (=193−20)");
        assert_eq!(m.read_ram(base + 0x0E), 77, "x = Samus.x + $01");
    }
}

#[cfg(test)]
mod tests_walk_sound_delay {
    use super::*;

    #[test]
    fn walk_sound_tick_decrements_53_and_never_touches_hurt_byte() {
        let mut m = Manager::default();
        m.write_ram(WALK_SOUND_DELAY, 0x09);
        m.samus().set_hurt(0x80);
        walk_sound_tick(&mut m);
        assert_eq!(walk_sound_delay(&m), 0x08);
        assert_eq!(m.samus().hurt(), 0x80, "Hurt010F 是受击记录，不应被走音计时覆盖");
    }

    #[test]
    fn walk_sound_tick_reloads_9_on_zero_frame() {
        let mut m = Manager::default();
        m.write_ram(WALK_SOUND_DELAY, 0x01); // 本帧 dec→0 才触发重载
        m.samus().set_hurt(0xE0);
        walk_sound_tick(&mut m);
        assert_eq!(walk_sound_delay(&m), 0x09, "归零帧重载 9（asm :2929）");
        assert_eq!(m.samus().hurt(), 0xE0);
    }

    #[test]
    fn hurt_write_does_not_disturb_walk_counter() {
        let mut m = Manager::default();
        m.write_ram(WALK_SOUND_DELAY, 0x05);
        m.samus().set_hurt(0x80);
        assert_eq!(walk_sound_delay(&m), 0x05, "$010F 写点不得串到 $53");
    }

    #[test]
    fn set_samus_run_writes_walk_delay_9_not_hurt_byte() {
        let mut m = Manager::default();
        m.samus().set_hurt(0x00);
        set_walk_sound_delay(&mut m, 0x09);
        assert_eq!(walk_sound_delay(&m), 0x09);
        assert_eq!(m.samus().hurt(), 0x00, "SetSamusRun 只写 $53");
    }

    // ===== #165：SFX_SamusWalk 端口（红灯先行，改前必红）=====

    /// `07:CD36`=`20 96 CB`（`jsr SFX_SamusWalk`）；`07:CB96`=`A9 08 D0 06`
    /// （置 `SFXNoiseInitFlags($0680)` bit3）。旧形记的 `$CBAC` 是 `SFX_SamusJump`
    /// （`A9 02 D0 12`）——锚错址。#165 红灯：改前此断言必须失败。
    #[test]
    fn walk_sound_tick_records_sfx_samus_walk_anchor_cb96() {
        let mut m = Manager::default();
        m.write_ram(WALK_SOUND_DELAY, 0x01); // 本帧 dec→0 ⇒ 归零分支
        crate::frame::DIVERGENCES.with(|d| d.borrow_mut().clear());
        walk_sound_tick(&mut m);
        let anchors = crate::frame::DIVERGENCES.with(|d| d.borrow().clone());
        assert_eq!(
            anchors,
            vec![0xCB96],
            "归零帧应记 SFX_SamusWalk 锚 $CB96（07:CD36 jsr $CB96），不是 $CBAC"
        );
    }

    /// 归零帧必须请求 noise 通道的 walk SFX（`$0680` bit3=`0x08`）——直接观察
    /// 下一帧 SoundEngine 的 APU 写，而不是读 `$0680` 裸址（typed 面纪律：
    /// 测试不得新增对 `ram_map` 符号的直接依赖）。改前必红：旧形不置旗，
    /// sound_engine 无 NOISE_VOL 写。
    #[test]
    fn walk_sound_tick_zero_frame_requests_noise_walk_sfx() {
        if !game_data::assets::ensure_ready() {
            return;
        }
        let mut m = Manager::default();
        m.write_ram(WALK_SOUND_DELAY, 0x01);
        walk_sound_tick(&mut m);
        crate::frame::nmi::sound_engine(&mut m);
        let apu = |addr: u16| m.apu_log.iter().rev().find(|(a, _)| *a == addr).map(|(_, v)| *v);
        assert_eq!(
            apu(0x400C),
            Some(0x16),
            "归零帧须让下一帧 NMI 播 walk（NOISE_VOL=0x16）"
        );
    }

    /// 非归零帧只递减、不请求 SFX（asm 只在归零分支 `jsr $CB96`）。
    #[test]
    fn walk_sound_tick_nonzero_frame_stays_silent() {
        if !game_data::assets::ensure_ready() {
            return;
        }
        let mut m = Manager::default();
        m.write_ram(WALK_SOUND_DELAY, 0x09);
        crate::frame::DIVERGENCES.with(|d| d.borrow_mut().clear());
        walk_sound_tick(&mut m);
        assert_eq!(walk_sound_delay(&m), 0x08);
        assert!(
            crate::frame::DIVERGENCES.with(|d| d.borrow().is_empty()),
            "非归零帧不得记锚"
        );
        crate::frame::nmi::sound_engine(&mut m);
        assert!(
            m.apu_log.iter().all(|(a, _)| *a != 0x400C),
            "非归零帧不得触发 noise 通道写（旧形若误置旗会在此爆）"
        );
    }

    /// 连续跑动（每帧都走 `samL08`）：9,8,…,1,9 周期 9 ⇒ 18 帧恰好两次触发，
    /// 与 #162 规格 §3.2 的 946/955… 段一致（`07:CD2E` `C6 53 D0 07`）。
    #[test]
    fn walk_sound_tick_fires_every_nine_frames_when_running() {
        let mut m = Manager::default();
        m.write_ram(WALK_SOUND_DELAY, 0x09);
        crate::frame::DIVERGENCES.with(|d| d.borrow_mut().clear());
        let count = |d: &std::cell::RefCell<Vec<u16>>| d.borrow().len();
        for _ in 0..9 {
            walk_sound_tick(&mut m);
        }
        assert_eq!(walk_sound_delay(&m), 0x09, "第 9 帧归零重载");
        assert_eq!(crate::frame::DIVERGENCES.with(|d| count(d)), 1, "9 帧一次");
        for _ in 0..9 {
            walk_sound_tick(&mut m);
        }
        assert_eq!(crate::frame::DIVERGENCES.with(|d| count(d)), 2, "18 帧两次");
        assert_eq!(walk_sound_delay(&m), 0x09);
    }

    /// 卡面「静止/受伤/死亡不发声」的结构证据：`walk_sound_tick` 只在 `samus_run` 的
    /// `samL08` 末件里调用（asm `07:CD2B` 属 `SamusRun` 段落），stand/jump/dead/door 各
    /// handler 都不经过它。逐 handler 钉住：预置 `$53=5` 后调用，计数器一帧也不减、
    /// 不记 `$CB96` 锚、下一帧 SoundEngine 也不写 noise 通道。
    #[test]
    fn non_run_handlers_never_tick_walk_sound() {
        if !game_data::assets::ensure_ready() {
            return;
        }
        for (name, h) in [
            ("stand", samus_stand as fn(&mut Manager)),
            ("jump", samus_jump),
            ("dead", samus_dead),
            ("door", samus_door),
        ] {
            let mut m = Manager::default();
            m.write_ram(WALK_SOUND_DELAY, 0x05);
            crate::frame::DIVERGENCES.with(|d| d.borrow_mut().clear());
            h(&mut m);
            assert_eq!(walk_sound_delay(&m), 0x05, "{name}: 非跑动 handler 不得递减 $53");
            // 其他 handler 各有自己的占位锚（如 stand 记 0x0CC36），故只断言不记走路锚。
            assert!(
                !crate::frame::DIVERGENCES.with(|d| d.borrow().contains(&0xCB96)),
                "{name}: 非跑动 handler 不得记 SFX_SamusWalk 锚（$CB96）"
            );
            crate::frame::nmi::sound_engine(&mut m);
            assert!(
                m.apu_log.iter().all(|(a, _)| *a != 0x400C),
                "{name}: 非跑动 handler 不得触发 noise 通道"
            );
        }
    }

    /// 端到端：置旗 → 下一帧 SoundEngine 派发 `$B598` → `$400C-$400F = 16 7F 0B 18`
    /// （SFXData@SamusWalk `$B21D`）+ 软件时长 3 帧（`$B598` `lda #$03`）。
    /// 对应 asm `07:CB96` 之后的执行链（sound_engine.asm:752-763）。
    #[test]
    fn walk_sfx_reaches_apu_noise_registers_via_sound_engine() {
        if !game_data::assets::ensure_ready() {
            return; // 资产包缺失：环境问题，不在本测判定范围
        }
        let mut m = Manager::default();
        m.write_ram(WALK_SOUND_DELAY, 0x01);
        walk_sound_tick(&mut m); // 归零帧：置 $0680 bit3
        crate::frame::nmi::sound_engine(&mut m); // 下一帧 NMI 的 SoundEngine
        let apu = |addr: u16| m.apu_log.iter().rev().find(|(a, _)| *a == addr).map(|(_, v)| *v);
        assert_eq!(apu(0x400C), Some(0x16), "NOISE_VOL：C=1 恒定音量、音量 6");
        assert_eq!(apu(0x400D), Some(0x7F), "NOISE 未用寄存器，写入但不发声");
        assert_eq!(apu(0x400E), Some(0x0B), "NOISE 周期索引 11（模式位 0）");
        assert_eq!(apu(0x400F), Some(0x18), "长度索引 $18>>3=3（长度表[3]=2 单位）");
        assert_eq!(m.sfx_length(0), 3, "软件时长 3 帧（$B598 lda #$03）");
        // ClearInitFlags（$B3D6）须清 $0680：再跑一次 SoundEngine 不应重复发声
        // （否则同一旗被重复派发 = 每帧连响）。用 APU 写次数验证，不读裸址。
        let before = m.apu_log.iter().filter(|(a, _)| *a == 0x400C).count();
        crate::frame::nmi::sound_engine(&mut m);
        let after = m.apu_log.iter().filter(|(a, _)| *a == 0x400C).count();
        assert_eq!(before, after, "ClearInitFlags 后不得重复派发 walk");
    }
}

#[cfg(test)]
mod tests_shoot_aim {
    //! 射击瞄准态回归（#193）：ROM 实测（Mesen 场景 `tools/scenarios/shoot-aim-down.txt`，
    //! `analysis/traces/shoot-aim-down.frames.jsonl`）三条契约。
    //!
    //! ① 上指跳**落地**时按住 UP ⇒ `SetSamusStand` 内 `lda Joy1Status/and #UP/bne
    //! SetSamusPntUp`（asm 07:CF5D-07:CF68）⇒ status=`sa_PntUp(4)`/anim=0x27，**不是 Stand**；
    //! emu f983 一帧即 6→4。② 上指态连按射击（UP 不放）⇒ 每次都走上射（`FireSamusProjectile`
    //! 的 `Joy1Status & BUTTON_UP`），status 恒 4；emu f1061/1086/1113 三发 `speedY=$FC`。
    //! ③ **空中按住 DOWN + B 不是下射**：`SamusJump_CheckFire`（07:D09C）只有
    //! `animReset==0x35→Upwards`/否则 `Forwards` 两径 ⇒ emu f821/f841 子弹 `speedX=+4/speedY=0`。
    use super::*;
    use crate::memmap::samus_projectile_face::{SamusProjectileFace, BASE as PROJ_BASE, FACE_LEN, SLOTS};
    use crate::ram_map::{
        JOY1_CHANGE, JOY1_STATUS, SAMUS_ACCEL_Y, SAMUS_DIR, SAMUS_HI, SAMUS_STATUS, SAMUS_X, SAMUS_Y,
    };

    /// 以 typed 弹槽面（`$03D0-$03FF`，48 B）解码三槽；槽内字段见 `SamusProjectileFace::FIELDS`。
    fn projectiles(m: &Manager) -> SamusProjectileFace {
        let mut bytes = [0u8; FACE_LEN as usize];
        for (i, b) in bytes.iter_mut().enumerate() {
            *b = m.read_ram(PROJ_BASE + i as u16);
        }
        SamusProjectileFace::decode(&bytes)
    }

    #[test]
    fn jump_landing_with_up_held_stays_point_up() {
        let mut m = Manager::default();
        m.samus().set_status(crate::samus::state::SamusStatus::JumpUp);
        m.write_ram(JOY1_STATUS, super::button::UP); // UP 一直按住
        m.write_ram(JOY1_CHANGE, 0);
        m.write_ram(SAMUS_ACCEL_Y, 0); // 触地
        samus_jump(&mut m);
        assert_eq!(m.samus().status_raw(), 4, "UP 按住落地⇒sa_PntUp（asm CF5D UP 判）");
        assert_eq!(m.samus().anim_reset_index(), 0x27, "PntUp 动画 reset=0x27");
    }

    #[test]
    fn point_up_repeated_fire_keeps_point_up_and_fires_upwards() {
        let mut m = Manager::default();
        m.samus().set_status(crate::samus::state::SamusStatus::PointUp);
        m.write_ram(SAMUS_DIR, 0);
        m.write_ram(SAMUS_Y, 0xB0);
        m.write_ram(SAMUS_X, 0x80);
        m.write_ram(SAMUS_HI, 0);
        m.write_ram(JOY1_STATUS, super::button::UP | super::button::B);
        m.write_ram(JOY1_CHANGE, super::button::B);
        m.write_ram(crate::title::state::JOY1_RETRIG, super::button::B);
        for i in 0..SLOTS {
            samus_pnt_up(&mut m);
            assert_eq!(m.samus().status_raw(), 4, "第 {i} 次射击后仍须 sa_PntUp（不回落横向）");
            let f = projectiles(&m).slots[i];
            assert_eq!(f[0], 1, "第 {i} 发子弹入槽（status=1）");
            let ai = m.samus().anim_index();
            if i == 0 {
                assert!(
                    ai == 0x26 || ai == 0x27,
                    "上射 @exit 须切 PntUpFire 动画（asm 07:D2E3 表值 $26；帧可推进到 $27），实测 {ai:#04X}"
                );
            }
            assert!(
                !matches!(ai, 0x08..=0x0A),
                "连射期间姿态不得回到 StandFire（0x08-0x0A）——#193 报障②（i={i} ai={ai:#04X}）"
            );
            assert_eq!(f[8], 0xFC, "上射 speedY=$FC");
            assert_eq!(f[9], 0, "上射 speedX=0");
        }
    }

    #[test]
    fn air_down_plus_b_fires_forwards_not_downwards() {
        // ROM 07:D09C 只有 Upwards/Forwards 两径：空中按住 DOWN + B 也是横射（非下射）。
        let mut m = Manager::default();
        m.samus().set_status(crate::samus::state::SamusStatus::Jump);
        m.samus().set_anim_reset_index(0x0C); // ObjAnim_SamusJump（非 0x35）
        m.write_ram(SAMUS_DIR, 0);
        m.write_ram(SAMUS_Y, 0xB0);
        m.write_ram(SAMUS_X, 0x80);
        m.write_ram(SAMUS_HI, 0);
        m.write_ram(JOY1_STATUS, super::button::DOWN | super::button::B);
        m.write_ram(JOY1_CHANGE, super::button::B);
        m.write_ram(crate::title::state::JOY1_RETRIG, super::button::B);
        samus_jump_check_fire(&mut m);
        let slot0 = projectiles(&m).slots[0];
        assert_eq!(slot0[0], 1, "子弹入槽 0（status=1）");
        assert_eq!(slot0[9], 4, "横射 speedX=+4（LEFT 未按）");
        assert_eq!(slot0[8], 0, "speedY=0 ⇒ 不是下射/上射");
    }

    /// #239 红测试①：起跳置 `SFX_SQ1_INIT` bit1（ROM `07:CFF0 jsr SFX_SamusJump` →
    /// `07:CBAC lda #$02` → `ora $0681/sta`）。旧码无此写 ⇒ 位恒 0（先红后绿）。
    #[test]
    fn jump_sets_sfx_sq1_init_bit1() {
        use crate::ram_map::SFX_SQ1_INIT;
        let mut m = Manager::default();
        m.write_ram(SFX_SQ1_INIT, 0);
        set_samus_jump(&mut m);
        assert_eq!(
            m.read_ram(SFX_SQ1_INIT) & 0x02,
            0x02,
            "起跳须置 SFX_SQ1_INIT(0x0681) bit1（SFX_SamusJump）"
        );
    }

    /// #239 红测试②：普通 power beam 开火置 `$0681` bit4（ROM `07:D260-D266`：
    /// `ldx Objects.0.status,y / dex / bne @exit / jsr SFX_BulletFire`；`07:CBB4 lda #$10`）。
    /// 波束位（bit0）与冰束位（bit4）另有 `wave_beam_fire_sets_sfx_sq1_init_bit0` /
    /// `ice_beam_fire_sets_sfx_sq1_init_bit4` 各自锁定。
    #[test]
    fn power_beam_fire_sets_sfx_sq1_init_bit4() {
        use crate::ram_map::SFX_SQ1_INIT;
        let mut m = Manager::default();
        m.write_ram(SFX_SQ1_INIT, 0);
        fire_samus_projectile(&mut m);
        assert_eq!(
            m.read_ram(SFX_SQ1_INIT) & 0x10,
            0x10,
            "普通束开火须置 SFX_SQ1_INIT bit4（SFX_BulletFire）"
        );
        // 本测试只锁普通束位（0x10）；波/冰束位见下方两个专属用例。
    }

    /// #579 回归：波束开火置 `$0681` bit0（ROM `07:D387 jmp loc_CBC6` → `07:CBC6 lda #$01`
    /// → `ldx #1 / bne / ora $680,x`）。旧码误写 0x04（= `07:CBB0` 的位，与波束无关）。
    #[test]
    fn wave_beam_fire_sets_sfx_sq1_init_bit0() {
        use crate::ram_map::SFX_SQ1_INIT;
        let mut m = Manager::default();
        m.set_samus_gear(0x40); // 波束
        m.write_ram(SFX_SQ1_INIT, 0);
        apply_wave_beam(&mut m, 0, 0);
        assert_eq!(
            m.read_ram(SFX_SQ1_INIT) & 0x01,
            0x01,
            "波束开火须置 SFX_SQ1_INIT(0x0681) bit0（SFX_WaveFire，07:CBC6 lda #$01）"
        );
        assert_eq!(
            m.read_ram(SFX_SQ1_INIT) & 0x04,
            0,
            "波束不得置 bit2（0x04 属 07:CBB0，与波束无关）"
        );
    }

    /// #579 回归：冰束开火置 `$0681` bit4（ROM `07:D3A5 jmp sub_CBB4` → `07:CBB4 lda #$10`），
    /// 与普通束同一位。旧码误写 0x01（波束的位）。
    #[test]
    fn ice_beam_fire_sets_sfx_sq1_init_bit4() {
        use crate::ram_map::SFX_SQ1_INIT;
        let mut m = Manager::default();
        m.set_samus_gear(0x80); // 冰束
        m.write_ram(SFX_SQ1_INIT, 0);
        apply_ice_beam(&mut m, 0);
        assert_eq!(
            m.read_ram(SFX_SQ1_INIT) & 0x10,
            0x10,
            "冰束开火须置 SFX_SQ1_INIT(0x0681) bit4（SFX_BulletFire，07:CBB4 lda #$10）"
        );
        assert_eq!(m.read_ram(SFX_SQ1_INIT) & 0x01, 0, "冰束不得置 bit0");
    }
}
