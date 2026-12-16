//! 敌域实体：**持有自己的内存**（NES 字节布局只在装载/投影边界出现）。
//!
//! 方案：`docs/design/entity-owned-memory-plan.md` §2.1.2 / §3.2 批次 1；零页语义状态口径见 §2.3/v3.5。
//!
//! 【真实布局（A 级）】`refs/m1disasm/SRC/constants_ram.asm:963-978` 的 RAM 槽池
//! （`.enum $0400`）与 `:1294-1298` 的 WRAM 槽池（`instanceof EnExtra`）：
//!
//! | 面 | 地址 | 槽 × 长 | 语义 |
//! |---|---|---|---|
//! | RAM | `$0400-$045F` | 6 × 16 B | `Ens` |
//! | RAM | `$0460-$04BF` | 6 × 16 B | `EnProjectiles` |
//! | RAM | `$04C0-$04DF` | 4 × 8 B | `EnExplosions` |
//! | RAM | `$04E0-$04EF` | 1 × 16 B | `EnMotherBrain` |
//! | RAM | `$04F0-$04FF` | 1 × 16 B | `EnMellowHandler` |
//! | WRAM | `$6AF4-$6B53` | 6 × 16 B | `EnsExtra` |
//! | WRAM | `$6B54-$6BB3` | 6 × 16 B | `EnProjectilesExtra` |
//! | WRAM | `$6BB4-$6BD3` | 4 × 8 B | `EnExplosionsExtra` |
//! | WRAM | `$6BD4-$6BE3` | 1 × 16 B | `EnMotherBrainExtra` |
//! | WRAM | `$6BE4-$6BF3` | 1 × 16 B | `EnMellowHandlerExtra` |
//!
//! 地址锚：`refs/m1disasm/out/M1_NES_NTSC.sym`（`EnsExtra.0 = $6AF4` :12485、
//! `EnProjectilesExtra` :12588、`EnExplosionsExtra` :12691、`EnMotherBrainExtra` :12728）。
//! 12 个 `En` 槽（Ens 6 + EnProjectiles 6）的 WRAM 面连续且步长同为 16 B，故可用
//! `$6AF4 + slot*16` 一条式子（slot 0..11）——与 `state.rs` 现行投影一致。
//!
//! 【为什么拆成两个结构体】`Enemy` 同时拥有 RAM 面与 WRAM 面（v3.1 R2 裁定 A），
//! 但两个面的字段集不同（`EnExtra` 有 `type`/`jumpDsplcmnt`，`En` 有 `health`/
//! `weaponAction`）。用 `ram`/`wram` 两个具名子结构显式分开，避免 30 个平铺字段里
//! 分不清哪个字节属于哪一面。

/// 敌槽数（`Ens` 6 + `EnProjectiles` 6 = 12）。
pub const EN_SLOT_COUNT: usize = 12;
/// 爆散槽数（`EnExplosions` 4 = 4）。
pub const EXPLOSION_SLOT_COUNT: usize = 4;

use crate::enemy::prep::ror16;
use crate::enemy::state::EnemyStatus;

// ─────────────────────────────── 字段偏移 ───────────────────────────────

/// RAM 面（`En`）字段偏移——与 `enemy/state.rs` 的 `ens` 常量同值。
mod ens_off {
    pub const Y: usize = 0;
    pub const X: usize = 1;
    pub const SPEED_Y: usize = 2;
    pub const SPEED_X: usize = 3;
    pub const IS_HIT: usize = 4;
    pub const DATA05: usize = 5;
    pub const DATA06: usize = 6;
    pub const SPEED_SUBPIXEL_X: usize = 7;
    pub const MOVEMENT_INDEX: usize = 8;
    pub const DELAY: usize = 9;
    pub const DATA0A: usize = 10;
    pub const HEALTH: usize = 11;
    pub const PREV_STATUS: usize = 12;
    pub const DATA0D: usize = 13;
    pub const WEAPON_ACTION: usize = 14;
    pub const SPECIAL_ATTRIBS: usize = 15;
}

/// WRAM 面（`EnExtra`）字段偏移——与 `enemy/state.rs` 的 `ens_extra` 常量同值。
mod ens_extra_off {
    pub const STATUS: usize = 0;
    pub const RADIUS_Y: usize = 1;
    pub const RADIUS_X: usize = 2;
    pub const ANIM_FRAME: usize = 3;
    pub const ANIM_DELAY: usize = 4;
    pub const RESET_ANIM_INDEX: usize = 5;
    pub const ANIM_INDEX: usize = 6;
    pub const HI: usize = 7;
    pub const SUB_PIXEL_Y: usize = 8;
    pub const SUB_PIXEL_X: usize = 9;
    pub const ACCEL_Y: usize = 10;
    pub const ACCEL_X: usize = 11;
    /// +12 = `spare1C`（`constants_ram.asm:137`，asm 标注 Unused，代码无常量）。
    pub const SPARE1C: usize = 12;
    pub const JUMP_DSPLCMNT: usize = 13;
    pub const TYPE: usize = 14;
    pub const DATA1F: usize = 15;
}

// ─────────────────────────────── RAM 面 ───────────────────────────────

/// 敌槽 RAM 面（`En`，16 B）。
///
/// 字段锚：`refs/m1disasm/SRC/constants_ram.asm:963` 起的 `.enum $0400`；
/// 偏移常量与 `enemy/state.rs` 的 `ens` 模块逐字同值（本模块是实体侧的独立声明，
/// 两边各自锚定 asm 结构，不互相引用以免形成循环）。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct EnemyRam {
    /// +0 房间内 Y（非屏幕坐标）。
    pub y: u8,
    /// +1 房间内 X。
    pub x: u8,
    /// +2 竖速（符号由调用方约定，本层只存字节）。
    pub speed_y: u8,
    /// +3 横速。
    pub speed_x: u8,
    /// +4 被弹命中标记。
    pub is_hit: u8,
    /// +5 asm `data05`（未赋义，原字节往返）。
    pub data05: u8,
    /// +6 **同址三语义**：`chunkyExplosionTimer` / `movementInstrIndex` /
    /// `speedSubPixelY`（`enemy/state.rs:22-26`）。本层不合并命名（一字段三名，
    /// 语义由消费者按语境取用）。
    pub data06: u8,
    /// +7 横速小数。
    pub speed_subpixel_x: u8,
    /// +8 移动指令指针。
    pub movement_index: u8,
    /// +9 延迟计数。
    pub delay: u8,
    /// +10 asm `data0a`（未赋义）。
    pub data0a: u8,
    /// +11 生命值。
    pub health: u8,
    /// +12 上一帧状态。
    pub prev_status: u8,
    /// +13 asm `data0d`（未赋义）。
    pub data0d: u8,
    /// +14 击杀该敌的武器类型（`$040E`）。
    pub weapon_action: u8,
    /// +15 强化/小 boss 标志（bit6/bit7；`$040F`）。
    pub special_attribs: u8,
}

impl EnemyRam {
    /// 从 16 字节槽解码。
    pub fn decode(b: &[u8; 16]) -> Self {
        Self {
            y: b[ens_off::Y],
            x: b[ens_off::X],
            speed_y: b[ens_off::SPEED_Y],
            speed_x: b[ens_off::SPEED_X],
            is_hit: b[ens_off::IS_HIT],
            data05: b[ens_off::DATA05],
            data06: b[ens_off::DATA06],
            speed_subpixel_x: b[ens_off::SPEED_SUBPIXEL_X],
            movement_index: b[ens_off::MOVEMENT_INDEX],
            delay: b[ens_off::DELAY],
            data0a: b[ens_off::DATA0A],
            health: b[ens_off::HEALTH],
            prev_status: b[ens_off::PREV_STATUS],
            data0d: b[ens_off::DATA0D],
            weapon_action: b[ens_off::WEAPON_ACTION],
            special_attribs: b[ens_off::SPECIAL_ATTRIBS],
        }
    }

    /// 编码回 16 字节槽。
    pub fn encode(&self, b: &mut [u8; 16]) {
        b[ens_off::Y] = self.y;
        b[ens_off::X] = self.x;
        b[ens_off::SPEED_Y] = self.speed_y;
        b[ens_off::SPEED_X] = self.speed_x;
        b[ens_off::IS_HIT] = self.is_hit;
        b[ens_off::DATA05] = self.data05;
        b[ens_off::DATA06] = self.data06;
        b[ens_off::SPEED_SUBPIXEL_X] = self.speed_subpixel_x;
        b[ens_off::MOVEMENT_INDEX] = self.movement_index;
        b[ens_off::DELAY] = self.delay;
        b[ens_off::DATA0A] = self.data0a;
        b[ens_off::HEALTH] = self.health;
        b[ens_off::PREV_STATUS] = self.prev_status;
        b[ens_off::DATA0D] = self.data0d;
        b[ens_off::WEAPON_ACTION] = self.weapon_action;
        b[ens_off::SPECIAL_ATTRIBS] = self.special_attribs;
    }
}


impl EnemyRam {
    /// 槽内字节读（`off` 0..=15；纯偏移，不含 NES 基址——基址分派在边界层）。
    pub fn get_byte(&self, off: u16) -> Option<u8> {
        Some(match off as usize {
            ens_off::Y => self.y,
            ens_off::X => self.x,
            ens_off::SPEED_Y => self.speed_y,
            ens_off::SPEED_X => self.speed_x,
            ens_off::IS_HIT => self.is_hit,
            ens_off::DATA05 => self.data05,
            ens_off::DATA06 => self.data06,
            ens_off::SPEED_SUBPIXEL_X => self.speed_subpixel_x,
            ens_off::MOVEMENT_INDEX => self.movement_index,
            ens_off::DELAY => self.delay,
            ens_off::DATA0A => self.data0a,
            ens_off::HEALTH => self.health,
            ens_off::PREV_STATUS => self.prev_status,
            ens_off::DATA0D => self.data0d,
            ens_off::WEAPON_ACTION => self.weapon_action,
            ens_off::SPECIAL_ATTRIBS => self.special_attribs,
            _ => return None,
        })
    }

    /// 槽内字节写（`off` 0..=15）；越界返回 false。
    pub fn set_byte(&mut self, off: u16, v: u8) -> bool {
        match off as usize {
            ens_off::Y => self.y = v,
            ens_off::X => self.x = v,
            ens_off::SPEED_Y => self.speed_y = v,
            ens_off::SPEED_X => self.speed_x = v,
            ens_off::IS_HIT => self.is_hit = v,
            ens_off::DATA05 => self.data05 = v,
            ens_off::DATA06 => self.data06 = v,
            ens_off::SPEED_SUBPIXEL_X => self.speed_subpixel_x = v,
            ens_off::MOVEMENT_INDEX => self.movement_index = v,
            ens_off::DELAY => self.delay = v,
            ens_off::DATA0A => self.data0a = v,
            ens_off::HEALTH => self.health = v,
            ens_off::PREV_STATUS => self.prev_status = v,
            ens_off::DATA0D => self.data0d = v,
            ens_off::WEAPON_ACTION => self.weapon_action = v,
            ens_off::SPECIAL_ATTRIBS => self.special_attribs = v,
            _ => return false,
        }
        true
    }
}

// ─────────────────────────────── WRAM 面 ───────────────────────────────

/// 敌槽 WRAM 面（`EnExtra`，16 B）。
///
/// 字段锚：`refs/m1disasm/SRC/constants_ram.asm:125-152` 的 `.struct EnExtra`。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct EnemyWram {
    /// +0 状态（`$00`=空槽 / `$04`=冻结；复用 `enemy::state::EnemyStatus`）。
    pub status: EnemyStatus,
    /// +1 判定盒上半高。
    pub radius_y: u8,
    /// +2 判定盒半宽。
    pub radius_x: u8,
    /// +3 当前动画帧。
    pub anim_frame: u8,
    /// +4 帧内倒计时。
    pub anim_delay: u8,
    /// +5 回卷目标。
    pub reset_anim_index: u8,
    /// +6 当前动画索引。
    pub anim_index: u8,
    /// +7 名称表号（`$00`=NT0 / `$01`=NT3）。
    pub hi: u8,
    /// +8 竖速小数。
    pub sub_pixel_y: u8,
    /// +9 横速小数。
    pub sub_pixel_x: u8,
    /// +10 竖加速。
    pub accel_y: u8,
    /// +11 横加速。
    pub accel_x: u8,
    /// +12 asm `spare1C`（Unused，原字节往返、不赋义）。
    pub spare1c: u8,
    /// +13 跳跃位移（Skree 跳跃倒数）。
    pub jump_dsplcmnt: u8,
    /// +14 敌类型（敌数据表索引）。
    pub enemy_type: u8,
    /// +15 位移/失败行为选择位（见 asm 注释）。
    pub data1f: u8,
}

impl EnemyWram {
    /// 从 16 字节槽解码。
    pub fn decode(b: &[u8; 16]) -> Self {
        Self {
            status: EnemyStatus::from_byte(b[ens_extra_off::STATUS]),
            radius_y: b[ens_extra_off::RADIUS_Y],
            radius_x: b[ens_extra_off::RADIUS_X],
            anim_frame: b[ens_extra_off::ANIM_FRAME],
            anim_delay: b[ens_extra_off::ANIM_DELAY],
            reset_anim_index: b[ens_extra_off::RESET_ANIM_INDEX],
            anim_index: b[ens_extra_off::ANIM_INDEX],
            hi: b[ens_extra_off::HI],
            sub_pixel_y: b[ens_extra_off::SUB_PIXEL_Y],
            sub_pixel_x: b[ens_extra_off::SUB_PIXEL_X],
            accel_y: b[ens_extra_off::ACCEL_Y],
            accel_x: b[ens_extra_off::ACCEL_X],
            spare1c: b[ens_extra_off::SPARE1C],
            jump_dsplcmnt: b[ens_extra_off::JUMP_DSPLCMNT],
            enemy_type: b[ens_extra_off::TYPE],
            data1f: b[ens_extra_off::DATA1F],
        }
    }

    /// 编码回 16 字节槽。
    pub fn encode(&self, b: &mut [u8; 16]) {
        b[ens_extra_off::STATUS] = self.status.to_byte();
        b[ens_extra_off::RADIUS_Y] = self.radius_y;
        b[ens_extra_off::RADIUS_X] = self.radius_x;
        b[ens_extra_off::ANIM_FRAME] = self.anim_frame;
        b[ens_extra_off::ANIM_DELAY] = self.anim_delay;
        b[ens_extra_off::RESET_ANIM_INDEX] = self.reset_anim_index;
        b[ens_extra_off::ANIM_INDEX] = self.anim_index;
        b[ens_extra_off::HI] = self.hi;
        b[ens_extra_off::SUB_PIXEL_Y] = self.sub_pixel_y;
        b[ens_extra_off::SUB_PIXEL_X] = self.sub_pixel_x;
        b[ens_extra_off::ACCEL_Y] = self.accel_y;
        b[ens_extra_off::ACCEL_X] = self.accel_x;
        b[ens_extra_off::SPARE1C] = self.spare1c;
        b[ens_extra_off::JUMP_DSPLCMNT] = self.jump_dsplcmnt;
        b[ens_extra_off::TYPE] = self.enemy_type;
        b[ens_extra_off::DATA1F] = self.data1f;
    }
}


impl EnemyWram {
    /// 槽内字节读（`off` 0..=15）。
    pub fn get_byte(&self, off: u16) -> Option<u8> {
        Some(match off as usize {
            ens_extra_off::STATUS => self.status.to_byte(),
            ens_extra_off::RADIUS_Y => self.radius_y,
            ens_extra_off::RADIUS_X => self.radius_x,
            ens_extra_off::ANIM_FRAME => self.anim_frame,
            ens_extra_off::ANIM_DELAY => self.anim_delay,
            ens_extra_off::RESET_ANIM_INDEX => self.reset_anim_index,
            ens_extra_off::ANIM_INDEX => self.anim_index,
            ens_extra_off::HI => self.hi,
            ens_extra_off::SUB_PIXEL_Y => self.sub_pixel_y,
            ens_extra_off::SUB_PIXEL_X => self.sub_pixel_x,
            ens_extra_off::ACCEL_Y => self.accel_y,
            ens_extra_off::ACCEL_X => self.accel_x,
            ens_extra_off::SPARE1C => self.spare1c,
            ens_extra_off::JUMP_DSPLCMNT => self.jump_dsplcmnt,
            ens_extra_off::TYPE => self.enemy_type,
            ens_extra_off::DATA1F => self.data1f,
            _ => return None,
        })
    }

    /// 槽内字节写（`off` 0..=15）；越界返回 false。`+0` 复用既有 `EnemyStatus` 词表。
    pub fn set_byte(&mut self, off: u16, v: u8) -> bool {
        match off as usize {
            ens_extra_off::STATUS => self.status = EnemyStatus::from_byte(v),
            ens_extra_off::RADIUS_Y => self.radius_y = v,
            ens_extra_off::RADIUS_X => self.radius_x = v,
            ens_extra_off::ANIM_FRAME => self.anim_frame = v,
            ens_extra_off::ANIM_DELAY => self.anim_delay = v,
            ens_extra_off::RESET_ANIM_INDEX => self.reset_anim_index = v,
            ens_extra_off::ANIM_INDEX => self.anim_index = v,
            ens_extra_off::HI => self.hi = v,
            ens_extra_off::SUB_PIXEL_Y => self.sub_pixel_y = v,
            ens_extra_off::SUB_PIXEL_X => self.sub_pixel_x = v,
            ens_extra_off::ACCEL_Y => self.accel_y = v,
            ens_extra_off::ACCEL_X => self.accel_x = v,
            ens_extra_off::SPARE1C => self.spare1c = v,
            ens_extra_off::JUMP_DSPLCMNT => self.jump_dsplcmnt = v,
            ens_extra_off::TYPE => self.enemy_type = v,
            ens_extra_off::DATA1F => self.data1f = v,
            _ => return false,
        }
        true
    }
}

// ─────────────────────────────── 敌槽 / 爆散 ───────────────────────────────

/// 单个敌槽：**RAM 面 + WRAM 面**（v3.1 R2 裁定 A，32 B）。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Enemy {
    /// RAM 面 `$0400+i*16`（`En`，16 B）。
    pub ram: EnemyRam,
    /// WRAM 面 `$6AF4+i*16`（`EnExtra`，16 B）。
    pub wram: EnemyWram,
}

impl Enemy {
    /// `EnemyTriggerResting ; $81B8`：data05 bit5 置（A 恒 0）。
    pub fn trigger_resting(&mut self) {
        self.ram.data05 |= 0x20;
    }

    /// `EnemyTriggerResting_AndClearEnAccelY ; $81B1`。
    pub fn trigger_resting_clear_accel_y(&mut self) {
        self.trigger_resting();
        self.wram.accel_y = 0;
    }

    /// `EnemyTriggerResting_AndClearEnAccelX ; $81C0`。
    pub fn trigger_resting_clear_accel_x(&mut self) {
        self.trigger_resting();
        self.wram.accel_x = 0;
    }

    /// `EnemyGetDeltaY_UsingAcceleration ; $833F`（`areas_common.asm`）：把 `accelY`
    /// 积分进 `speedY/speedSubPixelY`、按 ±14 钳位，再把小数累进 `subPixelY`，
    /// 返回本帧 Δy（含进位）。
    pub fn delta_y_using_acceleration(&mut self) -> i8 {
        let accel = self.wram.accel_y as i8;
        let mut sub = self.ram.data06; // $0406 == speedSubPixelY（三名同址）
        let mut sp = self.ram.speed_y;
        if accel >= 0 {
            let t = sub as u16 + accel as u16;
            sub = t as u8;
            sp = sp.wrapping_add((t >> 8) as u8);
        } else {
            // TwosComplement(|accel|)
            let a = (accel as u8).wrapping_neg();
            let t = (sub as i16) - (a as i16);
            sub = t as u8;
            if t < 0 {
                sp = sp.wrapping_sub(1);
            }
        }
        let mut cap: u8 = 0x0E;
        let mut abs = sp;
        if (sp as i8) < 0 {
            abs = (sp as i8).wrapping_neg() as u8;
            cap = 0xF2;
        }
        if abs >= 0x0E {
            sub = 0;
            sp = cap;
        }
        // `subPixelY += speedSubPixelY`（进位链）⇒ Delta = speedY + carry
        let (nsub, carry) = self.wram.sub_pixel_y.overflowing_add(sub);
        self.wram.sub_pixel_y = nsub;
        self.ram.data06 = sub;
        self.ram.speed_y = sp;
        (sp as i8).wrapping_add(carry as i8)
    }

    /// `EnemyGetDeltaX_UsingAcceleration ; $8395`（`areas_common.asm`）：与 Y 件同构，
    /// 但用**有符号 16 位对**比较：`speedSubPixelX += accelX`（负加速时高字节符号
    /// 扩展）⇒ 负速取绝对值与 `(0x00,0x0E)` 比 ⇒ 超限钳 `±0x0E`。
    pub fn delta_x_using_acceleration(&mut self) -> i8 {
        let accel = self.wram.accel_x as i8;
        let mut sub = self.ram.speed_subpixel_x;
        // `accel` 按 asm 符号扩成 16 位（`accelX=$FC` ⇒ `$FFFC`），相加溢出丢弃进位。
        let t = (sub as u16).wrapping_add(accel as i8 as i16 as u16);
        sub = t as u8;
        // 高字节按有符号字节解释（asm 负加速径是 `adc #$FF`，即 -1）。
        let mut sp = (self.ram.speed_x as i8 as i16)
            .wrapping_add((t >> 8) as u8 as i8 as i16);
        let abs_int = if sp < 0 { (-sp) as u16 } else { sp as u16 };
        let abs_pair = (abs_int << 8) | sub as u16; // 高=整数绝对值，低=小数
        if abs_pair >= (0x0E << 8) {
            sub = 0;
            sp = if sp < 0 { -0x0E } else { 0x0E };
        }
        let (nsub, carry) = self.wram.sub_pixel_x.overflowing_add(sub);
        self.wram.sub_pixel_x = nsub;
        self.ram.speed_subpixel_x = sub;
        self.ram.speed_x = sp as u8;
        (sp as i8).wrapping_add(carry as i8)
    }

    /// `ApplySpeedToPosition ; 07:FD8F` 的拆分变体：只算 `(ok, ny, nx, hi)`，**不写回**。
    pub fn speed_to_position_parts(&self, dy: i8, dx: i8, scroll_dir: u8) -> (bool, u8, u8, u8) {
        speed_to_position_raw(self.ram.y, self.ram.x, self.wram.hi, dy, dx, scroll_dir)
    }

    /// `ApplySpeedToPosition ; 07:FD8F`：把整段 Δ 一次性加到位（只判屏幕边界回绕）。
    /// 返回 true=成功；失败时位置不写回。
    pub fn apply_speed_to_position(&mut self, dy: i8, dx: i8, scroll_dir: u8) -> bool {
        let (ok, ny, nx, hi) = self.speed_to_position_parts(dy, dx, scroll_dir);
        if ok {
            self.ram.y = ny;
            self.ram.x = nx;
            self.wram.hi = hi;
        }
        ok
    }

    /// `EnemyIfMoveFailedVertical_Bounce($81FC)` / `_Horizontal_Bounce($81C7)` 的实体逻辑。
    /// `l968b` = `L968B[type]`（区域属性表），`l977b` = `L977B[type]`（朝向/加速类表）。
    pub fn bounce_vertical(&mut self, l968b: u8, l977b: u8) {
        self.bounce_axis(true, l968b, l977b);
    }

    /// 水平轴反弹（`EnemyIfMoveFailedHorizontal_Bounce`）。
    pub fn bounce_horizontal(&mut self, l968b: u8, l977b: u8) {
        self.bounce_axis(false, l968b, l977b);
    }

    fn bounce_axis(&mut self, vertical: bool, l968b: u8, l977b: u8) {
        // 1. `LoadBit5ofTableAt968B` 置 ⇒ 该类型不反弹。
        if l968b & 0x20 != 0 {
            return;
        }
        // 2. 翻该轴朝向。
        self.ram.data05 ^= if vertical { 0x04 } else { 0x01 };
        // 3. `@flipSpeedAndAccel`：accel 取负（ENS_F_ACCEL_Y/X 两轴 → 对应 typed 访问器）。
        if vertical {
            self.wram.accel_y = self.wram.accel_y.wrapping_neg();
        } else {
            self.wram.accel_x = self.wram.accel_x.wrapping_neg();
        }
        // 4. `@flipSpeed` 再查一次 bit5（asm 原样，不是笔误）。
        if l968b & 0x20 != 0 {
            return;
        }
        // 5. 加速类先翻子像素；串类只翻速度。
        let uses_accel = l977b & 0x40 != 0;
        if vertical {
            if uses_accel {
                self.ram.data06 = self.ram.data06.wrapping_neg(); // $0406 == speedSubPixelY
            }
            self.ram.speed_y = self.ram.speed_y.wrapping_neg();
        } else {
            if uses_accel {
                self.ram.speed_subpixel_x = self.ram.speed_subpixel_x.wrapping_neg();
            }
            self.ram.speed_x = self.ram.speed_x.wrapping_neg();
        }
    }

    /// `EnemyIfMoveFailedUp $80B8` / `_Down $80FB` 的实体逻辑。
    ///
    /// 注意 asm 的不对称（`$8110` 注释自问「不该与 Up 对称吗」）：`data1F=$40` 时
    /// **Up 是「减半且向上」、Down 是「触发休止后 fallthrough 到 movementStrings」**，
    /// 后者不清 speedY。这里按 ROM 保真（D4）。
    pub fn move_failed_vertical(&mut self, up: bool, l977b: u8, l968b: u8) {
        if self.ram.data05 & 0x80 != 0 {
            self.bounce_vertical(l968b, l977b);
            return;
        }
        if l977b & 0x40 == 0 {
            // movement-string 类：bit1 置才翻竖直朝向。
            if l977b & 0x02 != 0 {
                self.ram.data05 ^= 0x04;
            }
            return;
        }
        let d1f = self.wram.data1f;
        if d1f == 0 {
            self.bounce_vertical(l968b, l977b);
            return;
        }
        if d1f & 0x80 == 0 {
            if up {
                let (hi, lo) = ror16(self.ram.speed_y, self.ram.data06, true);
                self.ram.speed_y = hi;
                self.ram.data06 = lo;
            } else {
                self.trigger_resting_clear_accel_y();
                if l977b & 0x02 != 0 {
                    self.ram.data05 ^= 0x04;
                }
            }
            return;
        }
        if up {
            self.trigger_resting_clear_accel_y();
            self.ram.speed_y = 0;
            self.ram.data06 = 0;
        } else {
            let (hi, lo) = ror16(self.ram.speed_y, self.ram.data06, false);
            self.ram.speed_y = hi;
            self.ram.data06 = lo;
        }
    }

    /// `EnemyIfMoveFailedRight $8134` / `_Left $816E` 的实体逻辑。
    ///
    /// 两侧都是**先查 `L977B` bit6**（加速/串类）：串类翻 `data05` bit0（`L977B` bit0 置才翻）；
    /// 加速类再看 `data05` bit7（竖直朝向）与 `data1F`。
    pub fn move_failed_horizontal(&mut self, right: bool, l977b: u8, l968b: u8) {
        if l977b & 0x40 == 0 {
            if l977b & 0x01 != 0 {
                self.ram.data05 ^= 0x01;
            }
            return;
        }
        if self.ram.data05 & 0x80 == 0 {
            self.bounce_horizontal(l968b, l977b);
            return;
        }
        let d1f = self.wram.data1f;
        if d1f == 0 {
            self.bounce_horizontal(l968b, l977b);
            return;
        }
        if d1f & 0x80 == 0 {
            if right {
                self.trigger_resting_clear_accel_x();
            } else {
                let (hi, lo) = ror16(self.ram.speed_x, self.ram.speed_subpixel_x, true);
                self.ram.speed_x = hi;
                self.ram.speed_subpixel_x = lo;
            }
            return;
        }
        if right {
            let (hi, lo) = ror16(self.ram.speed_x, self.ram.speed_subpixel_x, false);
            self.ram.speed_x = hi;
            self.ram.speed_subpixel_x = lo;
        } else {
            self.trigger_resting_clear_accel_x();
            self.ram.speed_x = 0;
            self.ram.speed_subpixel_x = 0;
        }
    }
}

/// `ApplySpeedToPosition`（`07:FD8F`）的**原始三元组**：对给定 `(y, x, hi)` 按
/// `scroll_dir` 做屏幕边界回绕修正，返回 `(ok, ny, nx, hi)`；纯函数，不读写任何存储。
pub(crate) fn speed_to_position_raw(
    y0: u8,
    x0: u8,
    hi0: u8,
    dy: i8,
    dx: i8,
    scroll_dir: u8,
) -> (bool, u8, u8, u8) {
    let horizontal = scroll_dir & 0x02 != 0;
    let mut hi = hi0;
    let mut ny = y0;
    let mut nx = x0;
    if dy != 0 {
        if dy > 0 {
            let (v, carry) = y0.overflowing_add(dy as u8);
            ny = v;
            if carry || ny >= 0xF0 {
                ny = ny.wrapping_add(0x10);
                if horizontal {
                    return (false, ny, nx, hi);
                }
                hi = hi.wrapping_add(1);
            }
        } else {
            let (v, carry) = y0.overflowing_add(dy as u8);
            ny = v;
            if !carry {
                ny = ny.wrapping_sub(0x10);
                if horizontal {
                    return (false, ny, nx, hi);
                }
                hi = hi.wrapping_add(1);
            }
        }
    }
    if dx != 0 {
        if dx > 0 {
            let (v, carry) = x0.overflowing_add(dx as u8);
            nx = v;
            if carry {
                if !horizontal {
                    return (false, ny, nx, hi);
                }
                hi = hi.wrapping_add(1);
            }
        } else {
            let (v, carry) = x0.overflowing_add(dx as u8);
            nx = v;
            if !carry {
                if !horizontal {
                    return (false, ny, nx, hi);
                }
                hi = hi.wrapping_add(1);
            }
        }
    }
    (true, ny, nx, hi)
}

/// 爆散槽 RAM 面（`EnExplosion`，8 B）。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ExplosionRam {
    /// +0 房间内 Y。
    pub y: u8,
    /// +1 房间内 X。
    pub x: u8,
    /// +2..5 asm `unused ds 3`（原字节往返、不赋义）。
    pub unused: [u8; 3],
    /// +5 bit1 = `IsObjectVisible`。
    pub data05: u8,
    /// +6 当前爆散结束倒计时。
    pub delay: u8,
    /// +7 剩余爆散数。
    pub quantity: u8,
}

impl ExplosionRam {
    /// 从 8 字节槽解码。
    pub fn decode(b: &[u8; 8]) -> Self {
        Self {
            y: b[0],
            x: b[1],
            unused: [b[2], b[3], b[4]],
            data05: b[5],
            delay: b[6],
            quantity: b[7],
        }
    }

    /// 编码回 8 字节槽。
    pub fn encode(&self, b: &mut [u8; 8]) {
        b[0] = self.y;
        b[1] = self.x;
        b[2..5].copy_from_slice(&self.unused);
        b[5] = self.data05;
        b[6] = self.delay;
        b[7] = self.quantity;
    }
}

/// 爆散槽 WRAM 面（`EnExplosionExtra`，8 B——只有前 7 个语义字段 + hi）。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ExplosionWram {
    /// +0 状态。
    pub status: EnemyStatus,
    /// +1 判定盒上半高。
    pub radius_y: u8,
    /// +2 判定盒半宽。
    pub radius_x: u8,
    /// +3 当前动画帧。
    pub anim_frame: u8,
    /// +4 帧内倒计时。
    pub anim_delay: u8,
    /// +5 回卷目标。
    pub reset_anim_index: u8,
    /// +6 当前动画索引。
    pub anim_index: u8,
    /// +7 名称表号。
    pub hi: u8,
}

impl ExplosionWram {
    /// 从 8 字节槽解码。
    pub fn decode(b: &[u8; 8]) -> Self {
        Self {
            status: EnemyStatus::from_byte(b[0]),
            radius_y: b[1],
            radius_x: b[2],
            anim_frame: b[3],
            anim_delay: b[4],
            reset_anim_index: b[5],
            anim_index: b[6],
            hi: b[7],
        }
    }

    /// 编码回 8 字节槽。
    pub fn encode(&self, b: &mut [u8; 8]) {
        b[0] = self.status.to_byte();
        b[1] = self.radius_y;
        b[2] = self.radius_x;
        b[3] = self.anim_frame;
        b[4] = self.anim_delay;
        b[5] = self.reset_anim_index;
        b[6] = self.anim_index;
        b[7] = self.hi;
    }
}

impl ExplosionRam {
    /// 槽内字节读（`off` 0..=7）。
    pub fn get_byte(&self, off: u16) -> Option<u8> {
        Some(match off {
            0 => self.y,
            1 => self.x,
            2 => self.unused[0],
            3 => self.unused[1],
            4 => self.unused[2],
            5 => self.data05,
            6 => self.delay,
            7 => self.quantity,
            _ => return None,
        })
    }

    /// 槽内字节写（`off` 0..=7）；越界返回 false。
    pub fn set_byte(&mut self, off: u16, v: u8) -> bool {
        match off {
            0 => self.y = v,
            1 => self.x = v,
            2 => self.unused[0] = v,
            3 => self.unused[1] = v,
            4 => self.unused[2] = v,
            5 => self.data05 = v,
            6 => self.delay = v,
            7 => self.quantity = v,
            _ => return false,
        }
        true
    }
}

impl ExplosionWram {
    /// 槽内字节读（`off` 0..=7）。
    pub fn get_byte(&self, off: u16) -> Option<u8> {
        Some(match off {
            0 => self.status.to_byte(),
            1 => self.radius_y,
            2 => self.radius_x,
            3 => self.anim_frame,
            4 => self.anim_delay,
            5 => self.reset_anim_index,
            6 => self.anim_index,
            7 => self.hi,
            _ => return None,
        })
    }

    /// 槽内字节写（`off` 0..=7）；越界返回 false。
    pub fn set_byte(&mut self, off: u16, v: u8) -> bool {
        match off {
            0 => self.status = EnemyStatus::from_byte(v),
            1 => self.radius_y = v,
            2 => self.radius_x = v,
            3 => self.anim_frame = v,
            4 => self.anim_delay = v,
            5 => self.reset_anim_index = v,
            6 => self.anim_index = v,
            7 => self.hi = v,
            _ => return false,
        }
        true
    }
}

/// 单个爆散槽：RAM 面 + WRAM 面（各 8 B）。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Explosion {
    /// RAM 面 `$04C0+i*8`。
    pub ram: ExplosionRam,
    /// WRAM 面 `$6BB4+i*8`。
    pub wram: ExplosionWram,
}

// ─────────────────────────────── 敌域零页语义状态 ───────────────────────────────

/// `$0098-$009F`：Mother Brain 状态机（8 B，spec §9 Q5/§10）。
///
/// 与 `Enemies::mother_brain`（RAM `$04E0` + WRAM `$6BD4` 的对象槽）是不同存储。
/// 同址多义按语义分别暴露访问器（§10.3）：`$0099` 一份存储，三义；
/// `$009A` 一份存储，二义——**进入消融阶段不重置**（`prg3_tourian.asm:1238`
/// 直接 `inc MotherBrainDeathInstrID`，沿用存活期 `AnimBrainDelay` 残值），
/// 故存储字段保留连续值。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MotherBrainState {
    /// `MotherBrainStatus`（`$0098`，`constants_ram.asm:708`）。
    pub status: u8,
    /// `$0099` 一份存储：存活期 `MotherBrainQtyHits`（受击次数，`$20` 死）、
    /// 消融期 `DeathStringID`、已死期 `TimeBombCounter`（`constants_ram.asm:717/727/731`）。
    pub qty_hits: u8,
    /// `$009A` 一份存储：存活期 `AnimBrainDelay`、消融期 `DeathInstrID`
    /// （`constants_ram.asm:719/728`）。
    pub brain_delay: u8,
    /// `AnimEyeDelay`（`$009B`，`constants_ram.asm:720`）。
    pub anim_eye_delay: u8,
    /// `AnimFrameTableID`（`$009C`，`constants_ram.asm:722`）。
    pub anim_frame_table_id: u8,
    /// `MotherBrainHi`（`$009D`，`constants_ram.asm:723`）——nametable / 房间缓冲高字节。
    pub hi: u8,
    /// `MotherBrainIsHit`（`$009E`，`constants_ram.asm:724`）。
    pub is_hit: u8,
    /// `MotherBrainFlashDelay`（`$009F`，`constants_ram.asm:733`）。
    pub flash_delay: u8,
}

impl MotherBrainState {
    /// `$0099` 消融期语义（`DeathStringID`，`constants_ram.asm:727`）。
    pub fn death_string_id(&self) -> u8 {
        self.qty_hits
    }

    /// `$0099` 消融期语义写侧（`MotherBrain_Killed` 写 0 重置）。
    pub fn set_death_string_id(&mut self, v: u8) {
        self.qty_hits = v;
    }

    /// `$0099` 已死期语义（`TimeBombCounter`，`constants_ram.asm:731`，从 `-$80` 数到 0）。
    pub fn time_bomb_counter(&self) -> u8 {
        self.qty_hits
    }

    /// `$0099` 已死期语义写侧。
    pub fn set_time_bomb_counter(&mut self, v: u8) {
        self.qty_hits = v;
    }

    /// `$009A` 消融期语义（`DeathInstrID`，`constants_ram.asm:728`）。
    /// 注意：进入消融期时 asm 不重置该字节（`prg3_tourian.asm:1238` 直接 inc），
    /// 初值即存活期 `AnimBrainDelay` 的残值（§10.2 跨阶段残值依赖）。
    pub fn death_instr_id(&self) -> u8 {
        self.brain_delay
    }

    /// `$009A` 消融期语义写侧。
    pub fn set_death_instr_id(&mut self, v: u8) {
        self.brain_delay = v;
    }

    /// 状态机内字节读（`off` 0..=7，对应 `$0098-$009F`）。
    pub fn get_byte(&self, off: u16) -> Option<u8> {
        Some(match off {
            0 => self.status,
            1 => self.qty_hits,
            2 => self.brain_delay,
            3 => self.anim_eye_delay,
            4 => self.anim_frame_table_id,
            5 => self.hi,
            6 => self.is_hit,
            7 => self.flash_delay,
            _ => return None,
        })
    }

    /// 状态机内字节写（`off` 0..=7）；越界返回 false。
    pub fn set_byte(&mut self, off: u16, v: u8) -> bool {
        match off {
            0 => self.status = v,
            1 => self.qty_hits = v,
            2 => self.brain_delay = v,
            3 => self.anim_eye_delay = v,
            4 => self.anim_frame_table_id = v,
            5 => self.hi = v,
            6 => self.is_hit = v,
            7 => self.flash_delay = v,
            _ => return false,
        }
        true
    }
}

/// `$00B0-$00CF` Mellow 4 槽之一（每槽 8 B，`constants_ram.asm:25-34`；
/// `$00B7/$00BF/$00C7/$00CF` 是 asm `unused`，只写不读，不入字段）。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Mellow {
    /// 活动状态。
    pub status: u8,
    pub y: u8,
    pub x: u8,
    /// 高字节 / nametable 页。
    pub hi: u8,
    /// bit0 水平方向 / bit1 垂直方向。
    pub attack_state: u8,
    /// 攻击计时（到 `$50` 停止）。
    pub attack_timer: u8,
    /// 受击标志。
    pub is_hit: u8,
}

/// `SkreeProjectiles.<n>`（4 B/槽，`constants_ram.asm:737-738`；`sym:8978-8998`）。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SkreeProjectile {
    /// 倒计时。
    pub die_delay: u8,
    pub y: u8,
    pub x: u8,
    /// 高字节 / 页。
    pub hi: u8,
}

impl Mellow {
    /// 槽内字节读（`off` 0..=6；`+7` 是 asm `unused`，返回 `None` 不建模）。
    pub fn get_byte(&self, off: u16) -> Option<u8> {
        Some(match off {
            0 => self.status,
            1 => self.y,
            2 => self.x,
            3 => self.hi,
            4 => self.attack_state,
            5 => self.attack_timer,
            6 => self.is_hit,
            _ => return None,
        })
    }

    /// 槽内字节写（`off` 0..=6）；越界或 `+7` 返回 false。
    pub fn set_byte(&mut self, off: u16, v: u8) -> bool {
        match off {
            0 => self.status = v,
            1 => self.y = v,
            2 => self.x = v,
            3 => self.hi = v,
            4 => self.attack_state = v,
            5 => self.attack_timer = v,
            6 => self.is_hit = v,
            _ => return false,
        }
        true
    }
}

impl SkreeProjectile {
    /// 槽内字节读（`off` 0..=3）。
    pub fn get_byte(&self, off: u16) -> Option<u8> {
        Some(match off {
            0 => self.die_delay,
            1 => self.y,
            2 => self.x,
            3 => self.hi,
            _ => return None,
        })
    }

    /// 槽内字节写（`off` 0..=3）；越界返回 false。
    pub fn set_byte(&mut self, off: u16, v: u8) -> bool {
        match off {
            0 => self.die_delay = v,
            1 => self.y = v,
            2 => self.x = v,
            3 => self.hi = v,
            _ => return false,
        }
        true
    }
}

/// 敌域（`Ens`/`EnProjectiles`/`EnExplosions`/`EnMotherBrain`/`EnMellowHandler` +
/// 零页语义状态：CannonIndex、MotherBrainState、SkreeProjectiles、Mellow 4 槽）。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Enemies {
    /// 12 个 `En` 槽（0..5 = `Ens`，6..11 = `EnProjectiles`）。
    pub slots: [Enemy; EN_SLOT_COUNT],
    /// 4 个爆散槽。
    pub explosions: [Explosion; EXPLOSION_SLOT_COUNT],
    /// Mother Brain 槽（RAM `$04E0` + WRAM `$6BD4`）。
    pub mother_brain: Enemy,
    /// Mellow 处理器槽（RAM `$04F0` + WRAM `$6BE4`）。
    pub mellow: Enemy,
    /// `CannonIndex`（`$0097`，`constants_ram.asm:706`）——Tourian 炮台遍历的当前槽偏移。
    pub cannon_index: u8,
    /// `$0098-$009F` Mother Brain 状态机。
    pub mother_brain_state: MotherBrainState,
    /// `$00A0-$00AF` Skree 投射物 4 槽 × 4 B。
    pub skree_projectiles: [SkreeProjectile; 4],
    /// `$00B0-$00CF` Mellow 4 槽（每槽 8 B，`unused` 字节不入字段）。
    pub mellows: [Mellow; 4],
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trigger_resting_sets_bit5_and_preserves_other_bits() {
        let mut e = Enemy::default();
        e.ram.data05 = 0x41;
        e.trigger_resting();
        assert_eq!(e.ram.data05, 0x61);
    }

    #[test]
    fn trigger_resting_clear_accel_only_clears_the_requested_axis() {
        let mut e = Enemy::default();
        e.wram.accel_y = 0xFC;
        e.wram.accel_x = 0x03;
        e.trigger_resting_clear_accel_y();
        assert_eq!(e.wram.accel_y, 0);
        assert_eq!(e.wram.accel_x, 0x03);
        assert_eq!(e.ram.data05 & 0x20, 0x20);

        let mut e = Enemy::default();
        e.wram.accel_y = 0xFC;
        e.wram.accel_x = 0x03;
        e.trigger_resting_clear_accel_x();
        assert_eq!(e.wram.accel_y, 0xFC);
        assert_eq!(e.wram.accel_x, 0);
    }

    #[test]
    fn delta_y_using_acceleration_accumulates_subpixel_carry() {
        let mut e = Enemy::default();
        e.ram.data06 = 0x80;
        e.wram.sub_pixel_y = 0x90;
        let dy = e.delta_y_using_acceleration();
        assert_eq!(dy, 1);
        assert_eq!(e.ram.speed_y, 0);
        assert_eq!(e.ram.data06, 0x80);
        assert_eq!(e.wram.sub_pixel_y, 0x10);
    }

    #[test]
    fn delta_y_using_acceleration_clamps_to_plus_minus_14() {
        let mut e = Enemy::default();
        e.ram.speed_y = 0x10;
        assert_eq!(e.delta_y_using_acceleration(), 0x0E);
        assert_eq!(e.ram.speed_y, 0x0E);

        let mut e = Enemy::default();
        e.ram.speed_y = 0xF0;
        assert_eq!(e.delta_y_using_acceleration(), -0x0E);
        assert_eq!(e.ram.speed_y, 0xF2);
    }

    #[test]
    fn delta_x_using_acceleration_sign_extends_negative_accel() {
        let mut e = Enemy::default();
        e.ram.speed_subpixel_x = 5;
        e.wram.accel_x = 0xFC; // -4
        let dx = e.delta_x_using_acceleration();
        assert_eq!(dx, 0);
        assert_eq!(e.ram.speed_x, 0);
        assert_eq!(e.ram.speed_subpixel_x, 1);
        assert_eq!(e.wram.sub_pixel_x, 1);
    }

    #[test]
    fn delta_x_using_acceleration_clamps_and_adds_carry() {
        let mut e = Enemy::default();
        e.wram.accel_x = 1;
        e.wram.sub_pixel_x = 0xFF;
        assert_eq!(e.delta_x_using_acceleration(), 1);
        assert_eq!(e.ram.speed_x, 0);
        assert_eq!(e.ram.speed_subpixel_x, 1);
        assert_eq!(e.wram.sub_pixel_x, 0x00);

        let mut e = Enemy::default();
        e.ram.speed_x = 0x20;
        assert_eq!(e.delta_x_using_acceleration(), 0x0E);
        assert_eq!(e.ram.speed_x, 0x0E);
        assert_eq!(e.ram.speed_subpixel_x, 0);

        let mut e = Enemy::default();
        e.ram.speed_x = 0xF0;
        assert_eq!(e.delta_x_using_acceleration(), -0x0E);
        assert_eq!(e.ram.speed_x, 0xF2);
    }

    #[test]
    fn apply_speed_to_position_wraps_vertical_scroll_and_fails_horizontal() {
        let mut e = Enemy::default();
        e.ram.y = 0xE8;
        e.ram.x = 0x10;
        assert!(e.apply_speed_to_position(0x10, 0, 0));
        assert_eq!((e.ram.y, e.ram.x, e.wram.hi), (0x08, 0x10, 1));

        let mut e = Enemy::default();
        e.ram.y = 0xE8;
        e.ram.x = 0x10;
        assert!(!e.apply_speed_to_position(0x10, 0, 0x02));
        assert_eq!((e.ram.y, e.ram.x, e.wram.hi), (0xE8, 0x10, 0));
        assert_eq!(e.speed_to_position_parts(0x10, 0, 0x02), (false, 0x08, 0x10, 0));
    }

    #[test]
    fn bounce_vertical_flips_facing_accel_subpixel_and_speed() {
        let mut e = Enemy::default();
        e.ram.data05 = 0x00;
        e.wram.accel_y = 0xFC; // -4
        e.ram.data06 = 0x10;
        e.ram.speed_y = 0x20;
        e.bounce_vertical(0x00, 0x40);
        assert_eq!(e.ram.data05, 0x04);
        assert_eq!(e.wram.accel_y, 0x04);
        assert_eq!(e.ram.data06, 0xF0);
        assert_eq!(e.ram.speed_y, 0xE0);
    }

    #[test]
    fn bounce_horizontal_string_class_skips_subpixel_and_bit5_blocks_bounce() {
        let mut e = Enemy::default();
        e.ram.data05 = 0x00;
        e.wram.accel_x = 0xFC;
        e.ram.speed_subpixel_x = 0x10;
        e.ram.speed_x = 0x20;
        e.bounce_horizontal(0x00, 0x00);
        assert_eq!(e.ram.data05, 0x01);
        assert_eq!(e.wram.accel_x, 0x04);
        assert_eq!(e.ram.speed_subpixel_x, 0x10);
        assert_eq!(e.ram.speed_x, 0xE0);

        let mut e = Enemy::default();
        e.ram.data05 = 0x00;
        e.wram.accel_y = 0xFC;
        e.ram.speed_y = 0x20;
        e.bounce_vertical(0x20, 0x40);
        assert_eq!(e.ram.data05, 0x00);
        assert_eq!(e.wram.accel_y, 0xFC);
        assert_eq!(e.ram.speed_y, 0x20);
    }

    #[test]
    fn move_failed_vertical_string_class_and_bounce_path() {
        let mut e = Enemy::default();
        e.ram.data05 = 0x00;
        e.move_failed_vertical(true, 0x00, 0x00);
        assert_eq!(e.ram.data05, 0x00);

        let mut e = Enemy::default();
        e.ram.data05 = 0x01;
        e.move_failed_vertical(true, 0x02, 0x00);
        assert_eq!(e.ram.data05, 0x05);

        let mut e = Enemy::default();
        e.ram.data05 = 0x80;
        e.wram.accel_y = 0xFC;
        e.ram.speed_y = 0x20;
        e.move_failed_vertical(true, 0x00, 0x00);
        assert_eq!(e.ram.data05, 0x84);
        assert_eq!(e.wram.accel_y, 0x04);
        assert_eq!(e.ram.speed_y, 0xE0);
        assert_eq!(e.ram.data06, 0x00); // string class：子像素不翻
    }

    #[test]
    fn move_failed_vertical_accel_branches_halve_or_rest() {
        let mut e = Enemy::default();
        e.wram.data1f = 0x40;
        e.ram.speed_y = 0x10;
        e.ram.data06 = 0x40;
        e.move_failed_vertical(true, 0x40, 0x00);
        assert_eq!(e.ram.speed_y, 0x88);
        assert_eq!(e.ram.data06, 0x20);

        let mut e = Enemy::default();
        e.wram.data1f = 0x40;
        e.ram.data05 = 0x00;
        e.wram.accel_y = 0xFC;
        e.move_failed_vertical(false, 0x42, 0x00);
        assert_eq!(e.ram.data05, 0x24);
        assert_eq!(e.wram.accel_y, 0x00);

        let mut e = Enemy::default();
        e.wram.data1f = 0x80;
        e.ram.speed_y = 0x30;
        e.ram.data06 = 0x80;
        e.wram.accel_y = 0x05;
        e.move_failed_vertical(true, 0x40, 0x00);
        assert_eq!(e.ram.data05, 0x20);
        assert_eq!(e.wram.accel_y, 0x00);
        assert_eq!(e.ram.speed_y, 0x00);
        assert_eq!(e.ram.data06, 0x00);

        let mut e = Enemy::default();
        e.wram.data1f = 0x80;
        e.ram.speed_y = 0x10;
        e.ram.data06 = 0x40;
        e.move_failed_vertical(false, 0x40, 0x00);
        assert_eq!(e.ram.speed_y, 0x08);
        assert_eq!(e.ram.data06, 0x20);
        assert_eq!(e.ram.data05, 0x00);
    }

    #[test]
    fn move_failed_horizontal_string_and_bounce_paths() {
        let mut e = Enemy::default();
        e.ram.data05 = 0x00;
        e.move_failed_horizontal(true, 0x01, 0x00);
        assert_eq!(e.ram.data05, 0x01);

        let mut e = Enemy::default();
        e.ram.data05 = 0x00;
        e.wram.accel_x = 0xFC;
        e.ram.speed_subpixel_x = 0x10;
        e.ram.speed_x = 0x20;
        e.move_failed_horizontal(true, 0x40, 0x00);
        assert_eq!(e.ram.data05, 0x01);
        assert_eq!(e.wram.accel_x, 0x04);
        assert_eq!(e.ram.speed_subpixel_x, 0xF0);
        assert_eq!(e.ram.speed_x, 0xE0);
    }

    #[test]
    fn move_failed_horizontal_accel_branches_rest_or_halve() {
        let mut e = Enemy::default();
        e.ram.data05 = 0x80;
        e.wram.data1f = 0x40;
        e.wram.accel_x = 0xFC;
        e.move_failed_horizontal(true, 0x40, 0x00);
        assert_eq!(e.ram.data05, 0xA0);
        assert_eq!(e.wram.accel_x, 0x00);

        let mut e = Enemy::default();
        e.ram.data05 = 0x80;
        e.wram.data1f = 0x40;
        e.ram.speed_x = 0x10;
        e.ram.speed_subpixel_x = 0x40;
        e.move_failed_horizontal(false, 0x40, 0x00);
        assert_eq!(e.ram.speed_x, 0x88);
        assert_eq!(e.ram.speed_subpixel_x, 0x20);

        let mut e = Enemy::default();
        e.ram.data05 = 0x80;
        e.wram.data1f = 0x80;
        e.ram.speed_x = 0x10;
        e.ram.speed_subpixel_x = 0x40;
        e.move_failed_horizontal(true, 0x40, 0x00);
        assert_eq!(e.ram.speed_x, 0x08);
        assert_eq!(e.ram.speed_subpixel_x, 0x20);

        let mut e = Enemy::default();
        e.ram.data05 = 0x80;
        e.wram.data1f = 0x80;
        e.wram.accel_x = 0xFC;
        e.ram.speed_x = 0x10;
        e.ram.speed_subpixel_x = 0x40;
        e.move_failed_horizontal(false, 0x40, 0x00);
        assert_eq!(e.ram.data05, 0xA0);
        assert_eq!(e.wram.accel_x, 0x00);
        assert_eq!(e.ram.speed_x, 0x00);
        assert_eq!(e.ram.speed_subpixel_x, 0x00);
    }

    #[test]
    fn apply_speed_to_position_wraps_horizontal_scroll_x() {
        let mut e = Enemy::default();
        e.ram.y = 0x20;
        e.ram.x = 0xF8;
        assert!(e.apply_speed_to_position(0, 0x10, 0x02));
        assert_eq!((e.ram.y, e.ram.x, e.wram.hi), (0x20, 0x08, 1));

        let mut e = Enemy::default();
        e.ram.y = 0x20;
        e.ram.x = 0xF8;
        assert!(!e.apply_speed_to_position(0, 0x10, 0));
        assert_eq!((e.ram.y, e.ram.x, e.wram.hi), (0x20, 0xF8, 0));
    }
}
