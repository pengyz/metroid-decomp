//! Samus 物理域（task-25 次件+task-4 移植半；链规 19 业务结构——积分器/坐标件/R-mv 面）。
//!
//! **asm 内容锚+结构互核注**（施工令②精化版）——
//! · 坐标热件（move 相 17k+ hits）：`Xminus16: ; 07:F1F4`（`txa/sec/sbc #$10/tax`）/
//!   `Xplus4: ; 07:E193`（`inx`×4）——**纯寄存器面**（X±n，零 RAM 写）。
//! · VertAccelerate 头（task-4 E37A 移植半——accel/maxspeed 初始化）：
//!   `VertAccelerate: ; 07:E37A`（`lda SamusAccelY/bne @dontStartFalling`（空中跳过）/
//!   `lda #$18/sta SamusHorzSpeedMax`（**最大跑速 1.5px**）/8 像素对齐检测
//!   （`lda Samus.y/clc/adc Samus.radiusY/and #$07`）/`jsr ObjectCheckMoveDown ($E7AD)`
//!   向下阻挡/`jsr SamusCollisionWithSolidEntities ($D976)`/电梯+冻敌双旗门/
//!   `lda #$1A/sta SamusAccelY`（**R-mv-6 下落发起=重力 $1A**））。
//!
//! **结构互核注**：①8 像素对齐检测=`y+radiusY & 7 == 0` 才查向下阻挡（几何对齐节流
//! ——相位面）②R-mv-6 规则=下落发起条件集（AccelY==0∧无阻挡∧非电梯∧非冻敌→重力置入）
//! ——spec 源 docs/spec/samus-movement.md §2.3 ③双卫件=task-19 考证件（E7AD/D976 同源）。
//!
//! 积分器拼装位：int_x/int_y（integrators.rs 证明级件）随 state 处理族收编到此域。

use crate::state::Manager; // G11 破环：类型层直取（原经 frame/）

/// `SCRN_VY` = 240（一屏高）。asm 宏值见 `constants.asm`（`SCRN_VY = $F0`）。
const SCRN_VY: u8 = 240;
use crate::ram_map::{ON_FROZEN_ENEMY, SAMUS_ACCEL_Y, SAMUS_HI, SAMUS_ON_ELEVATOR, SAMUS_RADIUS_Y, SAMUS_Y};
use crate::samus::state::SamusStatus;

/// Xminus16（asm :10191 内容锚）：X-16（wrap）。
pub fn x_minus_16(x: u8) -> u8 {
    x.wrapping_sub(16)
}

/// Xplus4（asm :6799 内容锚）：X+4（wrap）。
pub fn x_plus_4(x: u8) -> u8 {
    x.wrapping_add(4)
}

/// VertAccelerate 头（task-4 E37A 移植半——accel/maxspeed 初始化）。
/// 入参态：SamusAccelY=0（地面）才走初始化；空中（≠0）直跳 @dontStartFalling。

/// ObjectCheckMoveDown（**asm 内容锚** `ObjectCheckMoveDown: ; 07:E7AD`→`ObjectCheckMoveVertical:
/// 07:E7B5`→`CalculateFirstBGCollisionPoint: ; 07:E90F`（LE95F `y - DistToCenterY`）——r26 同构敌径）：
/// 向下查撞点=**y+radiusY**（asm `lda #$00/sec/sbc radiusY`→DistToCenterY=−radiusY→
/// 查撞点 Y=y−(−radiusY)=y+radiusY（下方））。旧形误用 `y−ry+8`（上方）→地板在下方读到
/// 空瓦→穿地（L4 f820 发散根因）。仅向下查撞用（@loop_down）；上/横各有独立点。
fn object_check_move_vertical(mem: &mut Manager) -> bool {
    let pos = store_object_position_to_temp(mem); // asm `;07:E7B5` 首件 jsr StoreObjectPositionToTemp（后续位置读走 Temp08/09/0B）
    let y = pos.y;
    let ry = mem.samus().radius_y(); // Objects.radiusY（typed 访问器）
    let x = pos.x;
    let hi = pos.hi; // Samus.hi（$30C——Object 结构字节锚 F186 `BD 0C 03`）
    let rx = mem.samus().radius_x();
    let mut check_y = y.wrapping_add(ry); // 向下查撞点=y+radiusY（asm E7AD/E90F）
    if rx == 0 {
        return true; // asm CheckMoveVertical `bne Lx198/sec/rts`（radiusX=0⇒跳过检）
    }
    // 【块对齐闸（2026-11-18）】asm CheckMoveVertical ; 07:E7DE（`lda Temp00_CollisionPointYMod8`
    // `/ bne Lx202`）——原注 "skip collision if object boundary is not at block boundary"：
    // 撞点 Y **不与块边界（8px）对齐 ⇒ 直接 sec/rts（= 无碰撞）**，不进 LE7E6 取瓦环。
    // Temp00 = (PositionY − DistToCenterY) & 7（`CalculateFirstBGCollisionPoint ; 07:E90F`
    // 的 `jsr LE95F / and #$07 / sta Temp00_CollisionPointYMod8`）——`adc #$0F`(+carry=+0x10)
    // 的调整量是 8 的倍数 ⇒ mod8 前后不变，故用未调整 check_y 判定与原版等价。
    // 旧形缺此闸 ⇒ 未对齐帧也取瓦 ⇒ 空中/贴地误判（E37A 调用点本身已有同式对齐门，
    // 内闸与它等价，见 MoveSamusDown ; 07:E4A3 的 `adc radiusY / and #$07 / bne Lx157`）。
    if check_y & 0x07 != 0 {
        return true; // asm Lx202：sec / rts（无碰撞）
    }
    // 【实锤①修（2026-10-29）】asm CheckMoveVertical（$E7BD）=x−radiusX 起
    // **x 全距走环**（左界余块+1（步 8（GetNumBlocksToCheck）））——旧形单点（x 中心）
    // ⇒台缘（心过空/缘叠砖）漏检⇒沉入台面下（用户①嵌砖）。horizontal_span_rows 同构。
    // 【X 左界回绕修（2026-11-14）】asm `CalculateFirstBGCollisionPoint ; 07:E93D` 的
    // `ldx #$00 / lda Temp03_DistToCenterX / bmi / dex` ⇒ txa(=$FF) + carry(x−rx 的借位)
    // `adc #$00 / beq RTS`：**x < radiusX（左界为负）时置位⇒若横滚房则 `inc Temp0B_PositionHi`**
    // ——碰撞点落到相邻名表（RoomRAM 另一页）。旧形不调 hi ⇒ 在 x≈0..7 的左缘读到本页
    // 第 31 列（可能是固实墙）⇒ 空中误判落地（jumpledge f1181 accelY 被清零根因）。
    let mut hi_eff = hi;
    let scroll_dir = mem.scroll_dir();
    // 【Y 段回卷修（2026-11-14）】asm `CalculateFirstBGCollisionPoint ; 07:E90F` 的 Y 段
    // （向下查：Temp02_DistToCenterY = −radiusY = 0xF1，`bpl` 不取 ⇒ 走 `Lx212/LE934`）：
    //   jsr LE95F              ; X = y − Temp02 = y+radiusY（C=1 ⇔ y ≥ 256−radiusY）
    //   bcs Lx212              ; C=1（底部越 256）⇒ 必调整
    //   cpx #$F0 / bcc Lx214   ; 否则边界值 ≥$F0 才调整（C=1 落空到 Lx212）
    //   Lx212: txa / adc #$0F  ; **C 恒为 1**（两条入场径都要求 C=1）⇒ X += 0x10（非 0x0F）
    //   LE934: lda ScrollDir / and #$02 / bne Lx214 / inc Temp0B_PositionHi
    //          ; 竖滚房才换名表页（横滚房"允许回绕"，只改行号）
    // 【+0x10 更正（2026-11-18）】旧形写 +0x0F（漏 ADC 的 carry）⇒ 对齐帧上回卷行错一块：
    // 例 X=0xF8：asm 0x08（行 8）vs 旧形 0x07（行 0）——两者落在**不同** 8px 行。
    if y >= 0u8.wrapping_sub(ry) || check_y >= 0xF0 {
        check_y = check_y.wrapping_add(0x10);
        if scroll_dir & 0x02 == 0 {
            hi_eff ^= 1;
        }
    }
    // 【X 左界回绕修（2026-11-14）】asm `CalculateFirstBGCollisionPoint ; 07:E93D` 的
    // `ldx #$00 / lda Temp03_DistToCenterX / bmi / dex` ⇒ txa(=$FF) + carry(x−rx 的借位)
    // `adc #$00 / beq RTS`：**x < radiusX（左界为负）时置位⇒若横滚房则 `inc Temp0B_PositionHi`**
    // ——碰撞点落到相邻名表（RoomRAM 另一页）。旧形不调 hi ⇒ 在 x≈0..7 的左缘读到本页
    // 第 31 列（可能是固实墙）⇒ 空中误判落地（jumpledge f1181 accelY 被清零根因）。
    if x < rx && scroll_dir & 0x02 != 0 {
        hi_eff ^= 1;
    }
    let (left, n) = vertical_span_cols(x, rx);
    for i in 0..n {
        let col = left.wrapping_add((i as u8).wrapping_mul(8));
        if !collision_point_samus(mem, check_y, col, hi_eff) {
            return false;
        }
    }
    true
}

/// 垂向检 x 全距（asm CheckMoveVertical（GetNumBlocksToCheck 公式（horizontal_span_rows
/// 同构（x/ry 轴对换）））：左界=x−radiusX（余块+1）/diam=2·radiusX 对齐/计块。
pub(crate) fn vertical_span_cols(x: u8, rx: u8) -> (u8, u32) {
    let left = x.wrapping_sub(rx);
    let left_rem = left & 0x07;
    let mut n: u32 = if left_rem != 0 { 1 } else { 0 };
    let right_rem = 0u8.wrapping_sub(left_rem) & 0x07;
    let diameter = (rx as u16) << 1;
    let (span0, borrow) = diameter.overflowing_sub(right_rem as u16);
    let span = if borrow { span0.wrapping_add(8) } else { span0 };
    n += (span >> 3) as u32;
    if span & 0x07 != 0 {
        n += 1;
    }
    (left, n)
}

pub fn vert_accelerate(mem: &mut Manager) {
    if mem.samus().accel_y() != 0 {
        return; // 空中——`bne @dontStartFalling`
    }
    mem.samus().set_horz_speed_max(0x18); // 最大跑速 1.5px（R-mv 跑速面）
                                          // 8 像素对齐检测（几何节流）
                                          // 【goal-r11】asm E37A `jsr ObjectCheckMoveDown/bcc @dontStartFalling`——受阻不设重力。
                                          // 旧形仅 aligned(8px 边界)查撞→非边界帧不查→设重力→弹跳。修=**每像素查撞**。
    if !object_check_move_down(mem) {
        return; // 受阻（地上）——@dontStartFalling 不设重力
    }
    samus_collision_with_solid_entities(mem); // D976（asm :5117——壳已端口）
    if mem.samus().on_elevator() || mem.on_frozen_enemy() != 0 {
        return;
    }
    // 双旗门（D976 内部置位后检查）
    // if mem.samus().on_elevator() != 0 || mem.on_frozen_enemy() != 0 { return; }
    // 【goal-r11】asm E37A：受阻（地上）⇒@dontStartFalling **不设重力**。旧形落地清
    // accelY=0→下帧 accelY==0→再设重力→弹跳（accelY 交替 1A/00）。修=受阻不设重力
    // （object_check_move_down false=固实=受阻⇒return 已有），此处仅"不阻"时设。
    mem.samus().set_accel_y(0x1A); // 落体重力（E37A）
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 【goal-轮8】爬虫探径几何钉（发散窗 f1005 实况复现——x=199/ry=8/rx=8）：
    /// 外角探（下移）在 (199,40) 应**被固实列挡**（span 3 列含固实）⇒不转角。
    #[test]
    fn crawler_probe_blocked_by_solid_column() {
        use super::vertical_span_cols;
        let (left, n) = vertical_span_cols(199, 8);
        assert_eq!(left, 191);
        assert_eq!(n, 3, "span 3 列（191/199/207→col 23/24/25）");
        // 实况瓦：col 23=FF/col 24=FF/col 25=固实（柱）⇒检应 block
        let mut m = Manager::default();
        for a in 0x6000u16..0x6400 {
            m.write_wram(a, 0xFF);
        }
        // col 25 瓦（row 6（y=48））置固实
        let idx = ((48u16 & 0xF8) << 2) | 25;
        m.write_wram(0x6000 + idx, 0x0F);
        m.write_ram(0x030D, 40);
        m.write_ram(0x030E, 199);
        m.write_ram(crate::ram_map::SAMUS_RADIUS_Y, 8);
        m.write_ram(crate::ram_map::SAMUS_RADIUS_X, 8);
        m.write_ram(crate::ram_map::SAMUS_HI, 0);
        // 敌形（EnsExtra 槽 0）走 enemy_check_move_down
        m.write_ram(0x0400, 40);
        m.write_ram(0x0401, 199);
        m.write_wram(0x6AF4 + 1, 8);
        m.write_wram(0x6AF4 + 2, 8);
        m.write_wram(0x6AF4 + 7, 0);
        assert!(!crate::frame::tick::enemy_check_move_down(&mut m, 0), "固实列应挡探径");
    }

    /// 坐标热件（纯寄存器面——wrap 语义）。
    #[test]
    fn coordinate_helpers_wrap() {
        assert_eq!(x_minus_16(0x10), 0x00);
        assert_eq!(x_minus_16(0x05), 0xF5); // wrap
        assert_eq!(x_plus_4(0xFF), 0x03); // wrap
    }

    /// 积分器拼装面（R-mv-2：vert_integrate——RAM 三态往返+位移）。
    #[test]
    fn vert_integrate_ram_roundtrip() {
        let mut m = Manager::default();
        m.write_ram(SAMUS_SPEED_Y_I, 0x02);
        m.write_ram(SAMUS_SPEED_Y_F, 0x80);
        m.write_ram(SAMUS_ACCEL_Y, 0x1A);
        let disp = vert_integrate(&mut m);
        // frac 0x80+0x1A=0x9A（进 0）→ int 保持 0x02；subpix 0+0x9A 无进位（c1=0）
        // → disp=int+c1=2（期望值自算修正——「期望值错非模型错」族）
        assert_eq!(disp, 2);
        assert_eq!(m.read_ram(SAMUS_SPEED_Y_I), 0x02);
        assert_eq!(m.read_ram(SAMUS_SPEED_Y_F), 0x9A);
        assert_eq!(m.regs.a, disp);
    }

    /// D147 双写微件（speedY + SamusSpeedSubPixelY（速 frac $0312）清零——asm D147
    /// `sty Samus.speedY($0308)/sty SamusSpeedSubPixelY($0312)`；**不**清 SamusSubPixelY
    /// （$0310 位移 subpix——旧形误清它→落地下速 frac 残留 0x9C→f820 相位发散）。
    #[test]
    fn stop_vert_movement_clears_two_faces() {
        let mut m = Manager::default();
        m.write_ram(SAMUS_SPEED_Y_I, 0x80);
        m.write_ram(SAMUS_SPEED_Y_F, 0x9C);
        m.write_ram(SAMUS_SUBPIX_Y, 0x55);
        stop_vert_movement(&mut m);
        assert_eq!(m.read_ram(SAMUS_SPEED_Y_I), 0); // speedY int 清
        assert_eq!(m.read_ram(SAMUS_SPEED_Y_F), 0); // 速 frac 清（$0312）
        assert_eq!(m.read_ram(SAMUS_SUBPIX_Y), 0x55); // 位移 subpix 保留（asm 不清）
    }

    /// CD92 镜像位（SamusDir bit0→bit4 OR 入 $6B）。
    #[test]
    fn set_mirror_cntrl_bit_or_face() {
        let mut m = Manager::default();
        m.write_ram(crate::ram_map::SAMUS_DIR, 1);
        m.write_ram(0x006B, 0x03);
        set_mirror_cntrl_bit(&mut m);
        assert_eq!(m.read_ram(0x006B), 0x13); // bit4 置
    }

    /// LavaAndMoveCheck 状态门（Elevator/Dead 面）+E25D 嵌套桩。
    #[test]
    fn lava_check_status_gates() {
        use crate::ram_map::SAMUS_STATUS;
        let mut m = Manager::default();
        m.write_ram(SAMUS_STATUS, 7); // Dead→短路
        lava_and_move_check(&mut m); // 无炸
        m.write_ram(SAMUS_STATUS, 1); // run→全链（r26 移动物理 fallthrough）
        lava_and_move_check(&mut m); // 零爆完成！
    }

    /// CheckHealthStatus 受击面（$70/$72/$77/speedY/AccelY 写面）+无敌倒数。
    #[test]
    fn check_health_status_hit_face() {
        use crate::ram_map::{SAMUS_ACCEL_Y, SAMUS_INVINCIBLE_DELAY, SAMUS_KNOCKBACK_DIR};
        let mut m = Manager::default();
        m.write_ram(0x030A, 0x20); // 受击（hit 标志）
        m.write_ram(crate::ram_map::SAMUS_KNOCKBACK_IS_BOMB, 0);
        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| check_health_status(&mut m)));
        assert!(r.is_ok(), "受击径全通（CE25 记账化（碰撞爆点收口））: {:?}", r.err()); // IsSamusDead/Beep 链=占位臂
        assert_eq!(
            m.read_ram(SAMUS_INVINCIBLE_DELAY),
            0x31,
            "置 $32 同调用 Lx006 递减（asm 形）"
        );
        assert_eq!(m.read_ram(SAMUS_KNOCKBACK_DIR), 0xFF);
        assert_eq!(m.read_ram(SAMUS_SPEED_Y_I), 0xFD);
        assert_eq!(m.read_ram(SAMUS_ACCEL_Y), 0x38);
        // 无敌倒数面（无受击标志）
        let mut m = Manager::default();
        m.write_ram(SAMUS_INVINCIBLE_DELAY, 3);
        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| check_health_status(&mut m)));
        assert!(r.is_ok(), "倒数径全通（CheckHealthBeep 记账化）: {:?}", r.err());
        assert_eq!(m.read_ram(SAMUS_INVINCIBLE_DELAY), 2); // 倒数先行
    }

    /// IsScrewAttackActive 三门面（status==1+gear 位+anim 面）。
    #[test]
    fn is_screw_attack_three_gates() {
        use crate::ram_map::{gear, SAMUS_GEAR, SAMUS_STATUS};
        let mut m = Manager::default();
        assert!(!is_screw_attack_active(&m)); // status=0 门
        m.write_ram(SAMUS_STATUS, 1);
        assert!(!is_screw_attack_active(&m)); // gear 门
        m.write_ram(SAMUS_GEAR, gear::SCREWATTACK);
        assert!(!is_screw_attack_active(&m)); // anim 面（reset=0 非 Salto/Jump）
        m.write_ram(0x0305, 0x0E); // Salto
        assert!(is_screw_attack_active(&m));
        m.write_ram(0x0305, 0x0C); // Jump+上升
        m.write_ram(SAMUS_SPEED_Y_I, 0x80);
        assert!(is_screw_attack_active(&m));
        m.write_ram(SAMUS_SPEED_Y_I, 0x00); // 下降
        assert!(!is_screw_attack_active(&m));
    }

    /// UpdateObjAnim 倒数+表走+回绕（struct 字段面）。
    #[test]
    fn update_obj_anim_walks_table() {
        let mut m = Manager::default();
        // animDelay=1（倒数→0 落入表走）；animIndex=0（SamusRun 首帧）
        m.write_ram(0x0304, 1);
        m.write_ram(0x0306, 0);
        update_obj_anim(&mut m, 0x07);
        assert_eq!(m.read_ram(0x0304), 0x07); // 初值入参
        assert_eq!(m.read_ram(0x0303), 0x03); // 表[0]=SamusRun0
        assert_eq!(m.read_ram(0x0306), 0x01); // 索引推进
                                              // 回绕面：animIndex 指向 FF（表尾界标）→reset 续走
        m.write_ram(0x0304, 1);
        m.write_ram(0x0305, 0); // resetIndex=0
        m.write_ram(0x0306, 0x03); // 表[3]=FF
        update_obj_anim(&mut m, 0x07);
        assert_eq!(m.read_ram(0x0303), 0x03); // 回绕到 reset 后取表[0]
    }

    /// @isSamusOnTop 顶部判定（一像素重合判据+下方排除）。
    #[test]
    fn is_samus_on_top_semantics() {
        assert!(is_samus_on_top(0x00, 0x0F, 0x10)); // dist_y+1==radius_y=顶
        assert!(!is_samus_on_top(0x02, 0x0F, 0x10)); // dist_hi bit2=下方
        assert!(!is_samus_on_top(0x00, 0x08, 0x10)); // 侧面（>1px 重合）
    }

    /// horz_integrate 输出探针（r26 诊断锚：accelX=0x30→speedX 非零！）。
    #[test]
    fn horz_integrate_output_probe() {
        let mut m = Manager::default();
        m.write_ram(crate::ram_map::SAMUS_ACCEL_X, 0x30); // 右加速
        m.samus().set_horz_speed_max(0x18); // max 1.5px
        let d = horz_integrate(&mut m);
        let si = m.read_ram(SAMUS_SPEED_X_I);
        let sf = m.read_ram(SAMUS_SPEED_X_F);
        assert_eq!(sf, 0x30, "speedF=加速入分数");
        let _ = d;
    }

    /// D976 双旗清+冻敌环空径全通（r26——同值写事件清零先行面）。
    #[test]
    fn solid_entities_clears_flags_then_walk() {
        let mut m = Manager::default();
        m.write_ram(SAMUS_ON_ELEVATOR, 1);
        m.write_ram(ON_FROZEN_ENEMY, 1);
        samus_collision_with_solid_entities(&mut m); // 空径环全通（零爆！）
        assert_eq!(m.read_ram(SAMUS_ON_ELEVATOR), 0); // 双旗清先行
        assert_eq!(m.read_ram(ON_FROZEN_ENEMY), 0);
    }

    /// 瓦片分类面（E7AD 族阈值——task-19 定谳）。
    #[test]
    fn tile_class_thresholds() {
        assert_eq!(tile_class(0x4E), TileClass::BlankSolid);
        assert_eq!(tile_class(0x00), TileClass::Solid);
        assert_eq!(tile_class(0x7F), TileClass::Solid);
        assert_eq!(tile_class(0x80), TileClass::Blastable);
        assert_eq!(tile_class(0x9F), TileClass::Blastable);
        assert_eq!(tile_class(0xA0), TileClass::DoorScrollToggle);
        assert_eq!(tile_class(0xA1), TileClass::DoorScrollHoriz);
        assert_eq!(tile_class(0xA2), TileClass::Walkable);
    }

    /// ObjectCheckMoveDown 壳（collision 已端口——r26 成功态）。
    #[test]
    fn object_check_move_down_detonates_at_nested() {
        let mut m = Manager::default();
        let _ = object_check_move_down(&mut m); // 零爆（`object_check_move_vertical` 全径）
    }

    /// ObjectCheckMoveDown 查撞点=**y+radiusY**（下方——asm E7AD `sbc radiusY`→
    /// CheckMoveVertical `y - DistToCenterY = y + radiusY`）。旧形误用 `y-ry+8`（上方）
    /// →地板在下方读到空瓦→穿地。本测钉死：地板瓦在 y+ry 行=阻挡；上方行=可走。
    #[test]
    fn object_check_move_down_checks_below_at_y_plus_radiusy() {
        use crate::ram_map::{SAMUS_HI, SAMUS_RADIUS_Y, SAMUS_Y};
        // 下方查撞点 y+ry=192 行（tile row 192）→ idx=((192&0xF8)<<2)|(128>>3)=768|16=784
        let floor_idx = 0x6000u16 | 784;
        let mut m = Manager::default();
        // 填满可走（≥$80），再在 y+ry=192 行置固实地板（<$80）
        for i in 0..1024u16 {
            m.write_wram(0x6000 | i, 0xFF);
        }
        m.write_wram(floor_idx, 0x5C); // 固实地板（<0x80=阻挡）
        m.write_ram(SAMUS_Y, 177); // y=177 → y+ry=192 → 撞地板行
        m.write_ram(SAMUS_RADIUS_Y, 15);
        m.write_ram(0x030E, 128); // x=128 → 列 16
        m.write_ram(SAMUS_HI, 0);
        // 【证伪更正（2026-10-29）】radiusX 须非 0（asm `bne Lx198/sec/rts`（0⇒跳过检）
        // ——旧形单点径无此门（本测未设 rx 隐 0）——设 rx=8（Y 语义本位不变）。
        m.write_ram(crate::ram_map::SAMUS_RADIUS_X, 8);
        assert!(!object_check_move_down(&mut m), "y=177（y+ry=192 撞地板）应阻挡");
        // y=169 → y+ry=184（184 行=空）→ 可走（未及地板）
        // 【块对齐闸（2026-11-18）】旧用例用 y=176（y+ry=191，&7=7）——asm CheckMoveVertical
        //  ; 07:E7DE 对未对齐撞点**不判碰撞**（Lx202 sec/rts），故"未对齐⇒可走"已不再由
        // 地板行决定；此处改用对齐几何（184）保持"差 8px 未及地板"的原意图。
        m.write_ram(SAMUS_Y, 169);
        assert!(object_check_move_down(&mut m), "y=169（y+ry=184 未及地板）应可走");
    }

    /// 【X 左界回绕修·红测（2026-11-14）】asm `CalculateFirstBGCollisionPoint ; 07:E93D`
    /// 的 `txa(=$FF) + carry(x−rx) / adc #$00 / beq`：x < radiusX ⇒ 碰撞点落**相邻名表**
    /// （横滚房 `inc Temp0B_PositionHi` ⇒ RoomRAM 另一页）。旧形不调 hi ⇒ 在左缘读到本页
    /// 第 31 列（若该列固实则空中误判落地——jumpledge f1181 `accelY` 被清零的根因）。
    #[test]
    fn object_check_move_down_wraps_to_adjacent_nametable_at_left_edge() {
        use crate::ram_map::{SAMUS_HI, SAMUS_RADIUS_X, SAMUS_RADIUS_Y, SAMUS_X, SAMUS_Y};
        let build = |page0_solid: u8, page1_solid: u8| {
            let mut m = Manager::default();
            for i in 0..0x800u16 {
                m.write_wram(0x6000 | i, 0xFF);
            }
            // y=169/ry=15 ⇒ 查撞行 184；x=1/rx=8 ⇒ 左界列 31（0xF9>>3）
            let idx = (((184u16 & 0xF8) << 2) | (0xF9u16 >> 3)) & 0x3FF;
            m.write_wram(0x6000 | idx, page0_solid);
            m.write_wram(0x6000 | 0x0400 | idx, page1_solid);
            m.write_ram(SAMUS_Y, 169);
            m.write_ram(SAMUS_RADIUS_Y, 15);
            m.write_ram(SAMUS_X, 1);
            m.write_ram(SAMUS_RADIUS_X, 8);
            m.write_ram(SAMUS_HI, 0);
            m.set_scroll_dir(3); // 横滚房
            m
        };
        // 本页固实、邻页空 ⇒ 必须**可走**（旧形读本页 ⇒ 误判落地）
        let mut m = build(0x5C, 0xFF);
        assert!(
            object_check_move_down(&mut m),
            "x<radiusX 的左界回绕应读相邻名表（本页固实不该判阻挡）"
        );
        // 邻页固实 ⇒ 必须阻挡
        let mut m = build(0xFF, 0x5C);
        assert!(!object_check_move_down(&mut m), "邻页固实应阻挡");
    }

    /// 【Y 段回卷修·红测（2026-11-14）】asm `CalculateFirstBGCollisionPoint ; 07:E90F`
    /// 向下查（Temp02=−radiusY）：`jsr LE95F` 得 X=y+radiusY 与借位；`bcs Lx212`
    /// （无借位）或 `cpx #$F0 / bcc`（<$F0 直接用）都未命中 ⇒ `txa / adc #$0F`：
    /// **X += 0x10**（`adc #$0F` 且 C 恒为 1——两条入场径都要求 C=1；越 240 行回卷到名表顶部）；
    /// `LE934` 仅竖滚房 `inc Temp0B_PositionHi`。旧形写 +0x0F（漏 carry）⇒ 对齐帧上回卷行差一块。
    #[test]
    fn object_check_move_down_wraps_row_when_bottom_boundary_passes_240() {
        use crate::ram_map::{SAMUS_HI, SAMUS_RADIUS_X, SAMUS_RADIUS_Y, SAMUS_X, SAMUS_Y};
        // y=0xE9 / ry=0x0F ⇒ 边界 y+ry=0xF8（&7=0 ⇒ 过块对齐闸）≥ 0xF0
        // ⇒ asm `txa / adc #$0F`（C=1）＝ 0xF8+0x10＝0x08（行 8）；旧形 +0x0F 落 0x07（行 0）。
        let solid: u8 = 0x5C; // 固实瓦（<0x80 ⇒ 阻挡）
        let empty: u8 = 0xFF; // 空瓦
        let build = |row8: u8, row_f8: u8, row0: u8, scroll_dir: u8| {
            let mut m = Manager::default();
            for i in 0..0x800u16 {
                m.write_wram(0x6000 | i, 0xFF);
            }
            let idx = |row: u16| 0x6000u16 | (((row & 0xF8) << 2) | (0x80u16 >> 3));
            m.write_wram(idx(0x08), row8); // asm 回卷目标行（X=0x08）
            m.write_wram(idx(0xF8), row_f8); // 未回卷的原始边界行
            m.write_wram(idx(0x00), row0); // 旧形 +0x0F 的落点行（X=0x07）——须**不被读**
            m.write_ram(SAMUS_Y, 0xE9);
            m.write_ram(SAMUS_RADIUS_Y, 0x0F);
            m.write_ram(SAMUS_X, 0x80);
            m.write_ram(SAMUS_RADIUS_X, 8);
            m.write_ram(SAMUS_HI, 0);
            m.set_scroll_dir(scroll_dir);
            m
        };
        // 回卷目标行（0x08）固实、其余空 ⇒ 必须阻挡
        let mut m = build(solid, empty, empty, 3);
        assert!(
            !object_check_move_down(&mut m),
            "边界越过 240 行应回卷到行 8 查（那里固实 ⇒ 阻挡）"
        );
        // 原始边界行 0xF8 固实、目标行空 ⇒ 可走（不得读未回卷行）
        let mut m = build(empty, solid, empty, 3);
        assert!(
            object_check_move_down(&mut m),
            "回卷目标行空 ⇒ 可走（旧形会读到 0xF8 行的固实 ⇒ 误阻挡）"
        );
        // 【+0x10 钉死（2026-11-18）】只有行 0 固实（= 旧形 +0x0F 的落点行）⇒ 必须可走
        let mut m = build(empty, empty, solid, 3);
        assert!(
            object_check_move_down(&mut m),
            "0xF8 回卷应落行 8（X+0x10）；行 0 是 +0x0F 的错误落点，不该被读"
        );
        // 竖滚房（ScrollDir&2==0）⇒ 另换名表页 1
        let mut m = build(empty, empty, empty, 0);
        let idx8 = ((0x08u16 & 0xF8) << 2) | (0x80u16 >> 3);
        m.write_wram(0x6000 | 0x400 | idx8, solid);
        assert!(
            !object_check_move_down(&mut m),
            "竖滚房回卷应读邻页（页 1 行 8 固实 ⇒ 阻挡）"
        );
    }

    /// 【goal-r16 碰撞修·红测】水平查撞必须扫 **Y 跨度覆盖的每一行块**
    /// （asm CheckMoveHorizontal E89B：NextPointYOffset=8，自顶界 (y−ry) 起逐 +8 行、
    /// 共 GetNumBlocksToCheck 行——LE7E6 循环逐行查 tile）。旧形只查顶行一点⇒
    /// 顶行可走、下行固实时漏判 ⇒ 角色走进地形。
    #[test]
    fn object_check_move_left_blocked_by_lower_solid_row() {
        use crate::ram_map::{SAMUS_HI, SAMUS_RADIUS_Y, SAMUS_Y};
        let mut m = Manager::default();
        for i in 0..1024u16 {
            m.write_wram(0x6000 | i, 0xFF); // 全可走
        }
        // y=0xB0(176)、ry=0x10 → 顶界=0xA0(160)，跨度 32px ⇒ 块行 160/168/176/184 共 4 行
        // 判点 X=x−(rx+8)。x=0x80(128)、rx=8 ⇒ 判点 X=112(0x70) → 列 14
        // 顶行(160)可走、下行(168)固实 ⇒ 应阻挡（旧形只读顶行 ⇒ 放行=bug）
        let col = 14u16;
        let idx = |yrow: u16| 0x6000u16 | (((yrow & 0xF8) << 2) | col);
        m.write_wram(idx(160), 0xA5); // 顶行可走
        m.write_wram(idx(168), 0x5C); // 下行固实
        m.write_wram(idx(176), 0x5C); // 再下行固实
        m.write_ram(SAMUS_Y, 0xB0);
        m.write_ram(SAMUS_RADIUS_Y, 0x10);
        m.write_ram(0x030E, 0x80);
        m.write_ram(crate::ram_map::SAMUS_RADIUS_X, 8);
        m.write_ram(SAMUS_HI, 0);
        assert!(!object_check_move_left(&mut m), "下行固实应阻挡（多行扫）");
        // 全部行可走 ⇒ 可走
        m.write_wram(idx(168), 0xA5);
        m.write_wram(idx(176), 0xA5);
        m.write_wram(idx(184), 0xA5);
        assert!(object_check_move_left(&mut m), "全部行可走应放行");
    }

    /// 【goal-r17 红测】右向**正常**查撞必须读**当前名表**（asm E946：dist 负 ⇒ X=0，
    /// `txa/adc #$00` 仅当 x≥dist（真出右界）才 ≠0⇒翻表；正常 x<dist ⇒ 不翻）。
    /// 旧形用 borrow 判 ⇒ 右向 dist=$F8 恒借位 ⇒ 每查必翻表 ⇒ 右走全程读错表被卡
    /// （对拍实录：case-001 f950 1253→16367 恶化）。
    #[test]
    fn object_check_move_right_reads_current_nametable() {
        use crate::ram_map::{SAMUS_HI, SAMUS_RADIUS_X, SAMUS_RADIUS_Y, SAMUS_Y};
        let mut m = Manager::default();
        for i in 0..1024u16 {
            m.write_wram(0x6000u16 | i, 0xFF); // 表 0 全可走
        }
        // 表 1（0x6400）全可走——bug 形态下右查翻到它 ⇒ 误判可走放行（红）
        for i in 0..1024u16 {
            m.write_wram(0x6400u16 | i, 0xFF);
        }
        // x=0x50(80)、rx=8 ⇒ 判点 X=88(0x58) 列 11；y=176、ry=8 ⇒ 行 168/176
        let col = 11u16;
        let idx = |page: u16, yrow: u16| 0x6000u16 | (page << 10) | (((yrow & 0xF8) << 2) | col);
        m.write_wram(idx(0, 168), 0x5C); // 表 0 固实 ⇒ 应阻挡
        m.write_wram(idx(0, 176), 0x5C);
        m.write_ram(SAMUS_Y, 176);
        m.write_ram(SAMUS_RADIUS_Y, 8);
        m.write_ram(0x030E, 0x50);
        m.write_ram(SAMUS_RADIUS_X, 8);
        m.write_ram(SAMUS_HI, 0);
        m.set_scroll_dir(0x02);
        assert!(!object_check_move_right(&mut m), "右向应读当前名表（固实⇒阻挡）");
    }

    /// 【goal-r28 红测】碰撞循环门数据副作用（asm IsWalkableTile E7FB——LE7E6 对 Samus
    /// 的写点）：碰可走瓦时写 SamusDoorData($58)——$A0(竖滚门)→1、$A1(横滚门)→2、
    /// 其余可走→0。旧形无写点 ⇒ 门系统无法触发（SamusEnterDoor $8B13 判 $58!=0）。
    #[test]
    fn collision_walkable_tile_writes_door_data() {
        use crate::ram_map::{SAMUS_DOOR_DATA, SAMUS_HI, SAMUS_RADIUS_X, SAMUS_RADIUS_Y, SAMUS_Y};
        // 判点列=17（x=0x80+rx=8 → 0x88）、行 160/168（y=0xB0,ry=0x10 顶界 160）
        let col = 17u16;
        let idx = |yrow: u16| 0x6000u16 | (((yrow & 0xF8) << 2) | col);
        for (tile, want) in [(0xA1u8, 2u8), (0xA0, 1), (0xA5, 0)] {
            let mut m = Manager::default();
            for i in 0..1024u16 {
                m.write_wram(0x6000 | i, 0x5C); // 全固实
            }
            m.write_wram(idx(160), tile); // 顶行=门/可走瓦
            m.write_wram(idx(168), tile);
            m.write_ram(SAMUS_Y, 0xB0);
            m.write_ram(SAMUS_RADIUS_Y, 0x10);
            m.write_ram(0x030E, 0x80);
            m.write_ram(SAMUS_RADIUS_X, 8);
            m.write_ram(SAMUS_HI, 0);
            m.set_scroll_dir(2);
            m.write_ram(SAMUS_DOOR_DATA, 0x77); // 脏底——验证覆写
            let _ = object_check_move_right(&mut m);
            assert_eq!(m.read_ram(SAMUS_DOOR_DATA), want, "tile={tile:#X} → $58={want}");
        }
    }

    /// 【goal-r29 红测】SamusEnterDoor($8B13) 触发+全动作（横滚右门例）：
    /// 触发=DoorEntryStatus($56)==0 且 SamusDoorData($58)!=0；动作=清拾取 Cur、
    /// Random1&0x0F→QtyMax、asl|0x40→EnergyMax、擦对表门块($6C+y←0)、
    /// DoorScrollStatus($57)←X（横滚 X=2−(Samus.x>>7)）、DoorEntryStatus|=$80、
    /// DoorDelay($59)←$12（18 帧）、$58←($58<<4)|Samus.status、Samus.status←sa_Door(5)。
    #[test]
    fn samus_enter_door_horizontal_right() {
        use crate::ram_map::*;
        let mut m = Manager::default();
        m.write_ram(DOOR_ENTRY_STATUS, 0);
        m.write_ram(SAMUS_DOOR_DATA, 2); // $A1 横滚门触碰
        m.set_scroll_dir(3); // 横滚
        m.write_ram(0x030E, 0x30); // Samus.x bit7=0 ⇒ X=2
        m.write_ram(SAMUS_STATUS, 2); // 进门前动作
        m.write_ram(0x002E, 0x5A); // RandomNumber1
        m.write_ram(0x00FF, 0x90); // PPUCTRL（bit0=0 ⇒ 擦 y=1 表）
        m.write_ram(0x006C, 0x55);
        m.write_ram(0x006D, 0x66);
        samus_enter_door(&mut m);
        assert_eq!(m.read_ram(0x0059), 0x12, "DoorDelay←18");
        assert_eq!(m.read_ram(DOOR_ENTRY_STATUS), 0x82, "$56=X|$80（横滚右门 X=2）");
        assert_eq!(m.read_ram(SAMUS_STATUS), 5, "sa_Door");
        assert_eq!(m.read_ram(SAMUS_DOOR_DATA), (2 << 4) | 2, "动作保留高 4 位");
        assert_eq!(m.read_ram(0x0057), 2, "横滚右门 X=2");
        assert_eq!(m.read_ram(0x0093), 0x0A, "MissileQtyMax=Rnd&0x0F");
        assert_eq!(m.read_ram(0x0094), (0x0A << 1) | 0x40, "EnergyQtyMax");
        assert_eq!(m.read_ram(0x0095), 0, "MissileCur 清");
        assert_eq!(m.read_ram(0x0096), 0, "EnergyCur 清");
        assert_eq!(m.read_ram(0x006D), 0, "对表(y=1)门块擦除");
        assert_eq!(m.read_ram(0x006C), 0x55, "同表不动");
    }

    /// 【#102 方向码】`SamusInDoor($8B74)` 的 `ora #$80` 操作数是方向码 X，不是 $56。
    /// 四种方向都必须把 X 带进 $56：横滚右门 X=2⇒$82、横滚左门 X=1⇒$81、
    /// 竖滚默认 X=4⇒$84、竖滚「下行」X=3⇒$83。写成常量 $80 时四种全错，
    /// 门链会静默结束（ScrollDoor 比对 1..4 全不命中）。
    #[test]
    fn samus_enter_door_keeps_direction_code_in_entry_status() {
        use crate::ram_map::SCROLL_DIR;
        // (scroll_dir, scroll_y, ppuctrl, samus_hi, samus_x, want_dir)
        let cases: &[(u8, u8, u8, u8, u8, u8)] = &[
            (3, 0, 0, 0, 0x30, 2), // 横滚、x 高位 0 ⇒ 右门
            (3, 0, 0, 0, 0xB0, 1), // 横滚、x 高位 1 ⇒ 左门
            (0, 0, 0, 0, 0x80, 4), // 竖滚、ScrollY==0 ⇒ 4
            (0, 1, 0, 1, 0x80, 3), // 竖滚、ScrollY!=0 且 (PPUCTRL^hi)&1=1 ⇒ 3
        ];
        let _ = SCROLL_DIR;
        for &(sd, sy, ppu, hi, sx, want) in cases {
            let mut m = Manager::default();
            m.set_door_entry_status(0);
            m.set_samus_door_data(2);
            m.set_scroll_dir(sd);
            m.camera().set_scroll_y(sy);
            m.set_ctrl_shadow(ppu);
            m.samus().set_hi(hi);
            m.samus().set_x(sx);
            m.samus().set_status(crate::samus::state::SamusStatus::Jump);
            samus_enter_door(&mut m);
            assert_eq!(
                m.door_entry_status(),
                want | 0x80,
                "sd={sd} sy={sy} ⇒ $56=方向码|$80（不是常量 $80）"
            );
        }
    }

    /// 【goal-r29 红测】未触发径：DoorEntryStatus!=0 ⇒ 全态不动。
    #[test]
    fn samus_enter_door_not_triggered_when_status_set() {
        use crate::ram_map::*;
        let mut m = Manager::default();
        m.write_ram(DOOR_ENTRY_STATUS, 0x80);
        m.write_ram(SAMUS_DOOR_DATA, 2);
        m.write_ram(SAMUS_STATUS, 2);
        samus_enter_door(&mut m);
        assert_eq!(m.read_ram(0x0059), 0, "DoorDelay 不变");
        assert_eq!(m.read_ram(SAMUS_STATUS), 2, "status 不变");
    }

    /// 【门过渡机制·负对照】`SamusDoorData($58)==0` ⇒ 全态不动。
    ///
    /// asm `SamusEnterDoor ; $8B13`（`areas_common.asm:1317-1325`）：
    /// `lda DoorEntryStatus / bne @RTS` 之后紧跟 `ldy SamusDoorData / beq @RTS`
    /// ——**「站在门格上」本身不足以触发门过渡**，必须由碰撞检测用门数据写 `$58`。
    /// 这条正是 `cases/case-mechanism-door-transition` 的机制级负对照：它证明
    /// 房间写点不是「Samus 在房间里晃」的副产品，而是门事件驱动的（比「零输入不动」
    /// 那种弱对照强——弱对照只证明输入驱动）。
    #[test]
    fn samus_enter_door_not_triggered_without_door_data() {
        use crate::ram_map::*;
        let mut m = Manager::default();
        m.write_ram(DOOR_ENTRY_STATUS, 0); // 门检开着
        m.write_ram(SAMUS_DOOR_DATA, 0); // 但没有门数据（未与门碰撞）
        m.write_ram(SAMUS_STATUS, 2);
        m.write_ram(0x0059, 0x00);
        m.write_ram(0x0057, 0x00);
        samus_enter_door(&mut m);
        assert_eq!(m.read_ram(DOOR_ENTRY_STATUS), 0, "EntryStatus 不得 |= $80");
        assert_eq!(m.read_ram(SAMUS_STATUS), 2, "status 不动");
        assert_eq!(m.read_ram(0x0059), 0, "DoorDelay 不动");
        assert_eq!(m.read_ram(0x0057), 0, "DoorScrollStatus 不动");
        assert_eq!(m.read_ram(SAMUS_DOOR_DATA), 0, "门数据不得被写成 (0<<4)|status");
    }

    /// 【goal-r16 碰撞修·红测】判点 X 环绕（x<DistToCenterX，借位）⇒ asm E946：
    /// `lda PositionX/sec/sbc DistToCenterX` 后 `txa/adc #$00/beq RTS`——环绕时
    /// `inc Temp0B_PositionHi`（横滚）⇒ 查撞点读**另一张名表**。旧形仍读当前表⇒
    /// x=8 时判点绕 0xF8 读错表 ⇒ 误判可走 ⇒ 穿墙（左走到底穿出房间）。
    #[test]
    fn object_check_move_left_wrapped_point_reads_other_nametable() {
        use crate::ram_map::{SAMUS_HI, SAMUS_RADIUS_X, SAMUS_RADIUS_Y, SAMUS_Y};
        let mut m = Manager::default();
        for i in 0..2048u16 {
            m.write_wram(0x6000u16.wrapping_add(i), 0xFF); // 两表全可走
        }
        // x=8、rx=8 ⇒ 判点 X=8−16=0xF8（环绕）⇒ 名表 hi 应翻转
        // 行取顶界对齐（y=176、ry=8 ⇒ top=168，行 168/176 两行）
        // 当前表(hi=0) 0xF8 列(31) 可走；另一表(0x6400) 同列固实 ⇒ 应阻挡
        let col = 31u16;
        let idx = |page: u16, yrow: u16| 0x6000u16 | (page << 10) | (((yrow & 0xF8) << 2) | col);
        m.write_wram(idx(0, 168), 0xA5);
        m.write_wram(idx(0, 176), 0xA5);
        m.write_wram(idx(1, 168), 0x5C); // 另一名表固实
        m.write_wram(idx(1, 176), 0x5C);
        m.write_ram(SAMUS_Y, 176);
        m.write_ram(SAMUS_RADIUS_Y, 8);
        m.write_ram(0x030E, 8);
        m.write_ram(SAMUS_RADIUS_X, 8);
        m.write_ram(SAMUS_HI, 0);
        m.set_scroll_dir(0x02); // 横滚（asm 调整条件）
        assert!(!object_check_move_left(&mut m), "判点环绕应读另一名表（固实⇒阻挡）");
    }

    /// 【goal-r16 碰撞修·红测】右向同径（判点 X=x+rx，逐行扫）。
    #[test]
    fn object_check_move_right_blocked_by_lower_solid_row() {
        use crate::ram_map::{SAMUS_HI, SAMUS_RADIUS_Y, SAMUS_Y};
        let mut m = Manager::default();
        for i in 0..1024u16 {
            m.write_wram(0x6000 | i, 0xFF);
        }
        // x=0x80(128)、rx=8 ⇒ 判点 X=136(0x88) → 列 17
        let col = 17u16;
        let idx = |yrow: u16| 0x6000u16 | (((yrow & 0xF8) << 2) | col);
        m.write_wram(idx(160), 0xA5);
        m.write_wram(idx(168), 0x5C); // 下行固实
        m.write_ram(SAMUS_Y, 0xB0);
        m.write_ram(SAMUS_RADIUS_Y, 0x10);
        m.write_ram(0x030E, 0x80);
        m.write_ram(crate::ram_map::SAMUS_RADIUS_X, 8);
        m.write_ram(SAMUS_HI, 0);
        assert!(!object_check_move_right(&mut m), "右向下行固实应阻挡");
    }

    /// ObjectCheckMoveUp 查撞点=**y−radiusY−8**（上方——asm E7A2 `adc #$08`→
    /// 查撞点 Y=y−(radiusY+8)）。钉死天花板检：固实瓦在 y−ry−8 行=阻挡；下方行=可走。
    #[test]
    fn object_check_move_up_checks_ceiling_at_y_minus_radiusy_minus_8() {
        use crate::ram_map::{SAMUS_HI, SAMUS_RADIUS_Y, SAMUS_Y};
        // 上方查撞点 y−ry−8=80 行（tile row 80，&7=0 过块对齐闸）→ idx=((80)<<2)|(128>>3)=320|16=336
        // 【块对齐闸（2026-11-18）】旧几何 y=100 ⇒ 撞点 77（&7=5）——asm CheckMoveVertical
        //  ; 07:E7DE 对未对齐撞点不判碰撞，故改用对齐几何 80（y=103）保持"查撞点行固实⇒阻挡"原意图。
        let ceil_idx = 0x6000u16 | 336;
        let mut m = Manager::default();
        for i in 0..1024u16 {
            m.write_wram(0x6000 | i, 0xFF);
        }
        m.write_wram(ceil_idx, 0x5C); // 固实天花板（<0x80=阻挡）
        m.write_ram(SAMUS_Y, 103); // y=103 → y−ry−8=80 → 撞天花板行
        m.write_ram(SAMUS_RADIUS_Y, 15);
        m.write_ram(0x030E, 128);
        m.write_ram(SAMUS_HI, 0);
        // 【证伪更正（2026-10-29）】radiusX 须非 0（asm `bne Lx198/sec/rts`（0⇒跳过））
        m.write_ram(crate::ram_map::SAMUS_RADIUS_X, 8);
        assert!(!object_check_move_up(&mut m), "y=103（y−ry−8=80 撞天花板）应阻挡");
        // y=111 → y−ry−8=88（88 行=空）→ 可走（未及天花板；88&7=0 仍起作用）
        m.write_ram(SAMUS_Y, 111);
        assert!(object_check_move_up(&mut m), "y=111（y−ry−8=88 未及天花板）应可走");
    }

    /// VertAccelerate 头：空中跳过+地面 maxspeed 初始化+对齐检测引爆。
    #[test]
    fn vert_accelerate_head_face() {
        let mut m = Manager::default();
        m.write_ram(SAMUS_ACCEL_Y, 5); // 空中
        vert_accelerate(&mut m);
        assert_eq!(m.samus().horz_speed_max(), 0); // 未初始化
        m.write_ram(SAMUS_ACCEL_Y, 0); // 地面
        m.write_ram(SAMUS_Y, 0x40);
        m.write_ram(SAMUS_RADIUS_Y, 0x10); // y+ry=0x50 → &7=0 → 对齐
        vert_accelerate(&mut m); // r26 collision 已端口（零爆！）
        assert_eq!(m.samus().horz_speed_max(), 0x18); // maxspeed 已初始化
    }
    /// 双旗门读点（samus S2）：VertAccelerate 双旗门 `on_elevator() || on_frozen_enemy()`
    /// 放行路径自证——旗清后（D976 无条件清双旗）门不拦截 ⇒ accel_y←0x1A。
    ///
    /// 说明（诚实边界）：现行 port 下 $007D(OnFrozenEnemy) 在门读点前被 D976 清 0、
    /// 冻敌环不重设该旗，故「$007D=1 ⇒ 门拦截」方向**不可达**，本测只覆盖「旗清 ⇒ 门放行」。
    /// on_frozen_enemy 访问器**读地址正确性**（mutation④ 敏感性）由 frame/memory.rs 的
    /// `on_frozen_enemy_reads_007d` 直接读写自证覆盖（不落裸字面写，避免 arch-coupling 新增依赖）。
    #[test]
    fn vert_accelerate_double_flag_gate_passes_when_flags_clear() {
        let mut m = Manager::default();
        m.write_ram(SAMUS_ACCEL_Y, 0); // 地面（accelY==0 才进初始化）
        m.write_ram(SAMUS_Y, 0x40);
        m.write_ram(SAMUS_RADIUS_Y, 0x10); // y+ry=0x50 → &7=0 → 对齐
        vert_accelerate(&mut m); // D976 清双旗后，门读 $007D=0/$0307=0 ⇒ 放行
        assert_eq!(m.samus().accel_y(), 0x1A, "旗清 ⇒ 双旗门放行，置重力 0x1A");
    }
}

/// 瓦片分类（**asm 内容锚+结构互核注**）——E7AD 族分类面（task-19 瓦片分类定谳）：
/// `cmp #$4E`（实心空白）/`CheckBlastTile` carry=0⇔tile<$80=**实心**/`cmp #$A0`（≥$A0=
/// 可走）/$80-$9F=可破族。Samus 特例：$A0=滚动切换门/$A1=水平滚动门→SamusDoorData 面。
///
/// **结构互核注**：三段阈值分层（$4E 特例→<$80 实心→$80-9F 可破→≥$A0 可走）+门双特例
/// ——R-mv 阻挡规则的承载面（spec 面）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TileClass {
    /// $4E 实心空白（子弹撞击面）。
    BlankSolid,
    /// <$80 实心（阻挡）。
    Solid,
    /// $80-$9F 可破（blastable——$98-$9F 除外族随证）。
    Blastable,
    /// $A0 滚动切换门（Samus 特例）。
    DoorScrollToggle,
    /// $A1 水平滚动门（Samus 特例）。
    DoorScrollHoriz,
    /// ≥$A2 可走。
    Walkable,
}

/// 瓦片分类纯函数（E7AD 族阈值面——task-19 考证）。
pub fn tile_class(t: u8) -> TileClass {
    match t {
        0x4E => TileClass::BlankSolid,
        t if t < 0x80 => TileClass::Solid,
        t if t < 0xA0 => TileClass::Blastable,
        0xA0 => TileClass::DoorScrollToggle,
        0xA1 => TileClass::DoorScrollHoriz,
        _ => TileClass::Walkable,
    }
}

/// ObjectCheckMoveDown 壳（asm :8035 内容锚——向下阻挡检测）：
/// `ldx PageIndex/lda #$00/sec/sbc Objects.0.radiusY,x`（半径几何）→ ObjectCheckMoveVertical
/// → CheckMoveVertical（radiusX==0 ⇒ sec 出）→ 瓦片环（MakeRoomRAMPtr/分类面）。
/// 嵌套件桩（随拼装填）：StoreObjectPositionToTemp/GetNumBlocksToCheck/
/// CalculateFirstBGCollisionPoint/MakeRoomRAMPtr。
pub fn object_check_move_down(mem: &mut Manager) -> bool {
    // 壳：A = -radiusY（向下偏移）——几何面
    let _ry = mem.samus().radius_y();
    // ObjectCheckMoveVertical（E7B5——同构敌径 `enemy::motion::collision_point_ok`）
    object_check_move_vertical(mem)
}

/// ObjectCheckMoveUp（**asm 内容锚** `ObjectCheckMoveUp: ; 07:E7A2`→`ObjectCheckMoveVertical:
/// 07:E7B5`——向上阻挡检测（天花板））：`ldx PageIndex/lda Objects.0.radiusY,x/clc/adc #$08`
/// （=radiusY+8）→ ObjectCheckMoveVertical（查撞点 Y=y−(radiusY+8)=y−ry−8——上方）。
/// 与 object_check_move_down（下方 y+ry）相对。【goal-r15 复核 R1 闭合】旧形误删向上查撞
/// →天花板穿透；正解=独立 up 点 y−ry−8（非删除——旧「起跳即落地」病根是共享点落在体内）。
pub fn object_check_move_up(mem: &mut Manager) -> bool {
    let y = mem.samus().y();
    let ry = mem.samus().radius_y();
    let x = mem.samus().x();
    let hi = mem.samus().hi();
    let check_y = y.wrapping_sub(ry).wrapping_sub(8); // 向上查撞点=y−radiusY−8（asm E7A2）
                                                      // 【Y 段回卷修（2026-11-14）】向上查的 Temp02_DistToCenterY = +(radiusY+8)（`:E7A2`
                                                      // `clc/adc #$08`）⇒ 走 `Lx213` 支：`bcs Lx214`（无借位=正常）否则 `txa / sbc #$0F`
                                                      // （带借位 ⇒ X −= 0x10，顶部越界回卷到名表底部）；`LE934` 同判——竖滚房才
                                                      // `inc Temp0B_PositionHi`，横滚房只改行号。
    let rx = mem.read_ram(crate::ram_map::SAMUS_RADIUS_X);
    let dist_up = ry.wrapping_add(8);
    let mut check_y_adj = check_y;
    let mut hi_eff = hi;
    let scroll_dir = mem.scroll_dir();
    if y < dist_up {
        check_y_adj = check_y.wrapping_sub(0x10);
        if scroll_dir & 0x02 == 0 {
            hi_eff ^= 1;
        }
    }
    if x < rx && scroll_dir & 0x02 != 0 {
        hi_eff ^= 1;
    }
    // 【问题 B 修（2026-10-29）】asm CheckMoveVertical（$E7BD）=x−radiusX 起 x 全距
    // 走环（①垂向 family 同式（下行臂已补（goal-r11）））——旧形单点⇒台缘上跳（心空/
    // 侧顶砖）漏检⇒**跳不上去**（用户截图②）。radiusX=0⇒跳过（`bne Lx198/sec/rts`）。
    if rx == 0 {
        return true;
    }
    // 【块对齐闸（2026-11-18）】asm CheckMoveVertical ; 07:E7DE（`lda Temp00_CollisionPointYMod8`
    // `/ bne Lx202`）——原注 "skip collision if object boundary is not at block boundary"：
    // 撞点 Y 不与 8px 块边界对齐 ⇒ `Lx202: sec / rts`（无碰撞），不进取瓦环。
    // Temp00 = (y − DistToCenterY) & 7 = (y − (radiusY+8)) & 7（`CalculateFirstBGCollisionPoint
    // ; 07:E90F` 的 Lx213 支）——−0x10 回卷不改 mod8 ⇒ 用未调整 check_y 等价。
    // 缺此闸的后果（一般形）：未对齐帧仍去取瓦，读到"看似固实"的块 ⇒ 误判顶头。
    // 【6725M f1031 不属此因（2026-11-18 取证）】该帧球态 y=$C8/radiusY=8+8 ⇒ 撞点
    // 200−24=176，176&7=0 **是块对齐的**，闸不改变判定；f1031 退球失败的真因在
    // 上游输入/帧轴相位（见 docs/findings/movie-6725m-f1031-unroll.md）。
    if check_y & 0x07 != 0 {
        return true; // asm Lx202：sec / rts（无碰撞）
    }
    let (left, n) = vertical_span_cols(x, rx);
    for i in 0..n {
        let col = left.wrapping_add((i as u8).wrapping_mul(8));
        if !collision_point_samus(mem, check_y_adj, col, hi_eff) {
            return false;
        }
    }
    true
}

/// SamusCollisionWithSolidEntities（**asm 内容锚+结构互核注**——全仪式关键件②）：
/// refs/m1disasm/SRC/prg7_engine.asm `SamusCollisionWithSolidEntities: ; 07:D976`（注
/// 「Default to Samus not being on an elevator or on a frozen enemy」：双旗清→冻敌环
/// （`ldx #$50`/`EnsExtra.0.status,x` 冻结检→几何碰撞→@isSamusOnTop→`inc OnFrozenEnemy`）
/// →`jsr Xminus16/bpl @loop`（**X-=16 走槽**——热件实证面）→电梯面（`lda Elevator.status/
/// beq`/`jsr LDC82`/`@isSamusOnTop`→`inc SamusOnElevator`））。
///
/// **结构互核注**：①Xminus16 热件的真实走槽用例（17k+ hits 面来源=敌槽遍历）②@isSamusOnTop
/// 顶部判定（Temp10_DistHi bit2=垂直差向+Temp11_DistY 一像素重合判据）③双旗=**同值写
/// 事件**（清零先行——b-f270-a0 教训族复用）。
/// 嵌套件桩（随拼装填）：GetObjectYSlotPosition/GetEnemyXSlotPosition/
/// GetRadiusSumsOfEnXSlotAndObjYSlot/CheckCollisionOfXSlotAndYSlot（F1FA 族）/LDC82。
pub fn samus_collision_with_solid_entities(mem: &mut Manager) {
    // 【goal-轮36 knockback 触发直证】敌撞萨判定。
    // 双旗清（注「Default to … not being on an elevator or on a frozen enemy」）
    mem.samus().set_on_elevator(false);
    mem.write_ram(ON_FROZEN_ENEMY, 0);
    // 冻敌环（D983——r26 空径环端口：仅冻结敌（status==4!）进几何碰撞族）
    let mut x: u8 = 0x50;
    loop {
        let status = mem.read_wram(0x6AF4 + x as u16);
        if status == 4 {
            // 【碰撞爆点收口同族】冻结敌几何族（D983——F1FA 族随拼装）=占位臂记账
            // （冰冻弹命中→站敌顶/电梯旗面深件随件）——碰撞径保持可跑。
            crate::frame::DIVERGENCES.with(|d| d.borrow_mut().push(0x0D983));
        }
        if x == 0 {
            break;
        }
        x -= 0x10;
    }
    // ---- $D9A3 电梯段：`lda Elevator.status / beq @RTS` ⇒ LDC82 ⇒ @isSamusOnTop ----
    // （SamusOnElevator++；双旗已在上方清 0）。
    crate::world::elevator::samus_on_elevator_check(mem);
}

/// @isSamusOnTop 顶部判定（asm :D9BA 内容锚——冻结敌/电梯共用）：
/// `lda Temp10_DistHi/and #$02/bne no`（垂直差向=下方?）→`ldy Temp11_DistY/iny/
/// cpy Temp04_YSlotRadiusY/beq Exit8`（**一像素重合=站在顶**）。
/// 返回 true=站在目标顶部。
/// `@isSamusOnTop ; 07:D9BA` **全形**（含命中旗副作用）：
/// `dist_hi&2≠0`（Samus 在目标上方判负）或 `dist_y+1 != radiusY` ⇒ **不在顶**，
/// 且落 `Samus.isHit = (isHit & $38) | dist_hi | $40`（asm `ora Temp10_DistHi /
/// ora #$40`——冻敌/电梯共用同件）。
pub fn is_samus_on_top_effect(mem: &mut Manager, c: &SlotCollision) -> bool {
    if c.dist_hi & 0x02 == 0 && (c.dist_y as u16 + 1) == c.radius_y as u16 {
        return true; // Z=1（beq Exit8）
    }
    let hit = (mem.read_ram(crate::ram_map::SAMUS_IS_HIT) & 0x38) | c.dist_hi | 0x40;
    mem.write_ram(crate::ram_map::SAMUS_IS_HIT, hit);
    false
}

pub fn is_samus_on_top(dist_hi: u8, dist_y: u8, target_radius_y: u8) -> bool {
    if dist_hi & 0x02 != 0 {
        return false; // 在下方
    }
    (dist_y as u16 + 1) == target_radius_y as u16 // 一像素重合判据
}

// ==== 积分器收编（task-25——int_x/int_y 证明级件拼装；R-mv 规则面）====

/// Samus 速度/亚像素面（IntYState/IntXState 三态——integrators.rs 考证件：
/// $308/$312/$310（Y 速整/速小/亚像素）+ $309/$313/$311（X 面）——`.struct Object`
/// speedI/subPixel/data12/13 字段位；data12/13=速小（积分器考证定谳——社区注
/// 「Object attribute data」=C 级旧猜测更正）。
pub const SAMUS_SPEED_Y_I: u16 = 0x0308;
pub const SAMUS_SPEED_Y_F: u16 = 0x0312;
pub const SAMUS_SUBPIX_Y: u16 = 0x0310;
pub const SAMUS_SPEED_X_I: u16 = 0x0309;
pub const SAMUS_SPEED_X_F: u16 = 0x0313;
pub const SAMUS_SUBPIX_X: u16 = 0x0311;

/// 垂直积分拼装（R-mv-2 速度积分面）：RAM 三态→IntYState→int_y（E3A5 族）→写回。
/// 返回本帧整像素位移（补码）。
pub fn vert_integrate(mem: &mut Manager) -> u8 {
    let mut st = crate::samus::integrators::IntYState {
        speed_i: mem.read_ram(SAMUS_SPEED_Y_I),
        speed_f: mem.read_ram(SAMUS_SPEED_Y_F),
        subpix: mem.read_ram(SAMUS_SUBPIX_Y),
    };
    let accel = mem.read_ram(SAMUS_ACCEL_Y);
    let out = crate::samus::integrators::int_y(&mut st, accel);
    mem.write_ram(SAMUS_SPEED_Y_I, st.speed_i);
    mem.write_ram(SAMUS_SPEED_Y_F, st.speed_f);
    mem.write_ram(SAMUS_SUBPIX_Y, st.subpix);
    mem.regs.a = out.disp;
    mem.regs.x = out.reg_x;
    mem.regs.y = out.reg_y;
    out.disp
}

/// 水平积分拼装（R-mv-3 速度积分面）：RAM 三态→IntXState→int_x（max_src=HorzSpeedMax）。
pub fn horz_integrate(mem: &mut Manager) -> u8 {
    let mut st = crate::samus::integrators::IntXState {
        speed_i: mem.read_ram(SAMUS_SPEED_X_I),
        speed_f: mem.read_ram(SAMUS_SPEED_X_F),
        subpix: mem.read_ram(SAMUS_SUBPIX_X),
    };
    let accel = mem.read_ram(crate::ram_map::SAMUS_ACCEL_X); // 待名址随考证
    let max_src = mem.samus().horz_speed_max();
    let out = crate::samus::integrators::int_x(&mut st, accel, max_src);
    // 【goal-轮31 horz_integrate 直证】speed 积分/钳径（spX 反转源）。
    mem.write_ram(SAMUS_SPEED_X_I, st.speed_i);
    mem.write_ram(SAMUS_SPEED_X_F, st.speed_f);
    mem.write_ram(SAMUS_SUBPIX_X, st.subpix);
    mem.regs.a = out.disp;
    mem.regs.x = out.reg_x;
    out.disp
}

// ==== m2 预拼装·批1（移动深路径嵌套件——D147/CD92 全折+CD6D 壳）====

/// StopVertMovement（**字节自证** D147 `a0 00 8c 08 03 8c 12 03 60`——ldy #$00/
/// sty $0308（Samus.speedY）/sty $0312（SamusSpeedSubPixelY 速 frac）/rts）：**双写微件全端口**。
/// > 【2026-10-27 更正】旧注误记 `8c 10 03`（sty $0310 subpixY）——ROM 实测 `8c 12 03`
/// > （sty $0312 速 frac）；旧形据此误清 $0310→落地下速 frac 残留→相位发散。已正。
pub fn stop_vert_movement(mem: &mut Manager) {
    mem.write_ram(SAMUS_SPEED_Y_I, 0); // Samus.speedY（$0308）
    mem.write_ram(SAMUS_SPEED_Y_F, 0); // SamusSpeedSubPixelY（$0312 速 frac——D147）
}

/// SetMirrorCntrlBit（**字节自证** CD92 `a5 4d 20 ?? ?? 0d 6b 00 8d 6b 00 60`——
/// `lda SamusDir($4D)/jsr Amul16`（bit0→bit4）`/ora ObjectCntrl($6B)/sta $6B/rts`）：
/// 朝向镜像位 OR 入 $6B（bit4 面）。
pub fn set_mirror_cntrl_bit(mem: &mut Manager) {
    let v = (mem.read_ram(crate::ram_map::SAMUS_DIR) & 1) << 4;
    let c = mem.read_ram(0x006B) | v;
    mem.write_ram(0x006B, c);
}

/// SetSamusData 壳（asm 内容锚 `SetSamusData: ; 07:CD6D`——动画/调色/绘制链）：
/// UpdateObjAnim（DC8F）/IsScrewAttackActive（CD9C——攻螺旋转调色：FrameCount 节拍
/// `$80|PRIORITY`→$6B）/CheckHealthStatus（CDFA）/LavaAndMoveCheck（E269）/
/// MetroidOnSamus（$92）蓝化（`$81|PRIORITY`→$6B）/SetMirrorCntrlBit（CD92 已折）/
/// jmp ObjDrawFrame（DE4A）。深链件=桩（m2 后续批）。

/// CheckHealthBeep（**asm 内容锚** `CheckHealthBeep: ; 07:CE66`——r26）：
/// 血量判（Health+1(\$0107)==0⇒蜂鸣径；==1 且 Health(\$0106)<\$70⇒蜂鸣径）→
/// 16 帧节拍（FC&0x0F==0⇒SFX_Beep）→**SFXTriInitFlags(\$0683)|=sfxTri_Beep(\$08)**
/// →SamusIsHit←0。
fn check_health_beep(mem: &mut Manager) {
    let hi = mem.read_ram(0x0107); // Health+1
    let low = mem.read_ram(0x0106); // Health
    let beep = if hi.wrapping_sub(1) == 0xFF {
        true // hi==0（血极低！）
    } else if hi.wrapping_sub(1) == 0 {
        low < 0x70 // hi==1 且低字节 < $70（血 < $170！）
    } else {
        false
    };
    if beep && mem.frame_count() & 0x0F == 0 {
        // SFX_Beep（$CBF3）→SetSFXTriInitFlag：SFXTriInitFlags|=sfxTri_Beep
        let f = mem.read_ram(0x0683) | 0x08;
        mem.write_ram(0x0683, f);
    }
    mem.samus().set_is_hit(0); // 【goal-r12 修】SamusIsHit←0（addr 见 Samus::set_is_hit；constants_ram:228）
                               // 旧形误写 $0308（=SAMUS_SPEED_Y_I 跳跃初速！）→清跳跃初速→跳不起来。
}

pub fn set_samus_data(mem: &mut Manager) {
    // 【goal-轮85 双调直证】set_samus_data 入口插桩（A 值/调用序）。
    update_obj_anim(mem, mem.regs.a); // DC8F（已端口——A=延迟初值面）
    if is_screw_attack_active(mem) {
        // 攻螺旋转调色（asm：`lda FrameCount/lsr/and #$03/ora #$80|PRIORITY/sta $6B`）
        let v = ((mem.frame_count() >> 1) & 0x03) | 0x80;
        mem.write_ram(0x006B, v);
    }
    check_health_status(mem); // CDFA（链三件——已端口）
                              // 【goal-轮109 A 轨迹插桩】set_samus_data 流程 A 逐步打印（污染点 ID）。
                              // 【goal-轮109 污染点修】lava_and_move_check（E269）污染 regs.a（2→255）——asm
                              // AnimDrawObject 的 A=caller 传值 ⇒ A 保存/恢复。
    let a_save = mem.regs.a;
    lava_and_move_check(mem); // E269（链四件——已端口）
    mem.regs.a = a_save;
    // Metroid 蓝化（asm：`lda MetroidOnSamus($92)/beq/lda #$81|PRIORITY/sta $6B`）
    if mem.read_ram(crate::ram_map::METROID_ON_SAMUS) != 0 {
        mem.write_ram(0x006B, 0x81);
    }
    set_mirror_cntrl_bit(mem); // CD92（已折——朝向镜像位）
                               // 【r14 双调根修】asm CD6D 尾=`jmp ObjDrawFrame`（DE4A 纯绘（单走表形））——旧形
                               // 调 DE47 形（anim_draw_object=走表+绘）致同帧 2×DC8F（AD 周期 4→2 别名）。
    crate::render::oam::obj_draw_frame(mem, 0); // ObjDrawFrame（DE4A）
                                                // 链余件（随件）：LavaAndMoveCheck（E269）/MetroidOnSamus($92) 蓝化/
                                                // set_mirror_cntrl_bit（CD92 已折——随接）/ObjDrawFrame（DE4A 显示面）
}

// ==== m2 深链·批2（UpdateObjAnim——CD6D 链首件）====

/// ObjectAnimIndexTbl 烘焙（$8572 起 0x99B——bank1-5 镜面；`03 04 05 ff` 首序列
/// 自证（ObjAnim_SamusRun 3 帧+End）；$FF=_id_FrameEnd 界标）。
const OBJECT_ANIM_INDEX_TBL: &[u8] = &[
    0x03, 0x04, 0x05, 0xFF, 0x07, 0xFF, 0x17, 0x08, 0xFF, 0x22, 0xFF, 0x04, 0x10, 0xFF, 0x17, 0x18, 0x19, 0x1A, 0xFF,
    0x03, 0x17, 0xFF, 0x1E, 0x1D, 0x1C, 0x1B, 0xFF, 0x28, 0xFF, 0x2A, 0xF7, 0xFF, 0x12, 0xFF, 0x0C, 0x0D, 0x0E, 0xFF,
    0x30, 0x2B, 0xFF, 0x31, 0x31, 0x33, 0xF7, 0xFF, 0x33, 0x33, 0x31, 0xFF, 0x35, 0xFF, 0x39, 0x38, 0xFF, 0x40, 0x41,
    0x42, 0xFF, 0x46, 0xFF, 0x47, 0xFF, 0x48, 0xFF, 0x07, 0xF7, 0xF7, 0x07, 0xF7, 0xF7, 0xF7, 0x07, 0xF7, 0xF7, 0xF7,
    0xF7, 0x07, 0xF7, 0xFF, 0x23, 0xF7, 0xF7, 0x23, 0xF7, 0xF7, 0xF7, 0x23, 0xF7, 0xF7, 0xF7, 0xF7, 0x23, 0xF7, 0xFF,
    0x07, 0xF7, 0xF7, 0xF7, 0xF7, 0x07, 0xF7, 0xF7, 0xF7, 0x07, 0xF7, 0xF7, 0x07, 0xF7, 0xFF, 0x23, 0xF7, 0xF7, 0xF7,
    0xF7, 0x23, 0xF7, 0xF7, 0xF7, 0x23, 0xF7, 0xF7, 0x23, 0xF7, 0xFF, 0x4B, 0xFF, 0x4E, 0x4F, 0xFF, 0x3C, 0x4A, 0x49,
    0x4A, 0x4D, 0x4A, 0x4D, 0xF7, 0xFF, 0x26, 0xFF, 0x25, 0xFF, 0x27, 0xFF, 0x67, 0x67, 0x67, 0x68, 0x68, 0x69, 0xF7,
    0xFF,
];

/// UpdateObjAnim（**字节自证+struct 权威**——CD6D 链首件）：
/// `ldx PageIndex/ldy animDelay($0304,x)/beq`→`dec`→`bne RTS`（倒数等待）→
/// `animDelay←A`（初值入参）→`ldy animIndex($0306,x)`→@getAnimFrame：`lda
/// ObjectAnimIndexTbl,y/cmp #$FF/beq @resetAnimIndex`→`animFrame($0303)←/animIndex
/// ←y+1/rts`；@resetAnimIndex=`ldy animResetIndex($0305,x)/jmp @getAnimFrame`（回绕续走）。
///
/// **结构互核注**：FF 回绕环=**挂死风险**（resetIndex 指向 FF 邻域⇒真机同挂——表不变量
/// 依赖）——界护栏 16 次回绕 fail-loud（P1 同族防御；真机语义=表健全态等价）。
/// 字段偏移=struct 权威（constants_ram:217-224：animFrame $0303/animDelay $0304/
/// animResetIndex $0305/animIndex $0306）。
pub fn update_obj_anim(mem: &mut Manager, a_in: u8) {
    // 【goal-轮89 reload 写值直证】update_obj_anim 写点带值。
    // 【实锤③修（2026-10-28）】asm UpdateObjAnim（$DC8F）=`ldx PageIndex`——base=
    // $0300+($4B)（全槽通用）——旧形硬编码 Samus 槽（「他槽随件」）⇒弹径调用时改写
    // Samus 动画字段+**弹槽动画永不推进**（animIndex 冻 0x1B（f810 槽态实锤（贴图错
    // （用户实测③）））。Samus 段 0x4B←0 先行（r25 修（mainloop:209））⇒双径兼容。
    let base = 0x0300u16 + mem.read_ram(0x004B) as u16;
    let delay = mem.read_ram(base + 0x04);
    if delay != 0 {
        let d = delay - 1;
        mem.write_ram(base + 0x04, d);
        if d != 0 {
            return;
        }
    }
    mem.write_ram(base + 0x04, a_in);
    let mut y = mem.read_ram(base + 0x06) as usize;
    for _ in 0..16u32 {
        let frame = *OBJECT_ANIM_INDEX_TBL.get(y).unwrap_or(&0xFF);
        if frame == 0xFF {
            y = mem.read_ram(base + 0x05) as usize; // 回绕续走
            continue;
        }
        mem.write_ram(base + 0x03, frame);
        mem.write_ram(base + 0x06, y.wrapping_add(1) as u8);
        return;
    }
    crate::unported!("bank07:DCB1-wrap"); // FF 回绕超界（表不变量破裂——fail-loud）
}

/// IsScrewAttackActive（**asm 内容锚**——CD6D 链二件）：`sec`（默认 inactive）→
/// `ldy Samus.status/dey/bne RTS`（status==1（run/旋跳））→`lda SamusGear($6878)/and
/// #gr_SCREWATTACK($08)/beq`（无能力→inactive）→`lda Samus.animResetIndex/cmp
/// #ObjAnim_SamusSalto($0E)/beq active`→`cmp #ObjAnim_SamusJump($0C)/sec/bne`→
/// 上升检（speedY）→active。**纯读 carry 出**（无 RAM 写）。
///
/// **结构互核注**：anim 常量互证（Salto=$0E/Jump=$0C——SamusRun 字节面同源）；
/// 能力回环位面（gr_SCREWATTACK=$08——T45-4 考证窗核心常量）。
pub fn is_screw_attack_active(mem: &Manager) -> bool {
    if mem.read_ram(crate::ram_map::SAMUS_STATUS) != 1 {
        return false;
    }
    if mem.read_ram(crate::ram_map::SAMUS_GEAR) & 0x08 == 0 {
        return false;
    }
    let anim = mem.samus_read().anim_reset_index(); // animResetIndex（`&Manager` 只读径）
    if anim == 0x0E {
        return true; // Salto（翻滚）
    }
    if anim != 0x0C {
        return false;
    }
    // 中性跳动画：上升中=active（speedY bit7=up）
    mem.read_ram(SAMUS_SPEED_Y_I) & 0x80 != 0
}

/// CheckHealthStatus（**asm 内容锚**——CD6D 链三件）：受击面（`lda Samus.isHit($030A)/
/// and #$20`（hit 标志）→`SamusInvincibleDelay($70)←$32`（50 帧）/`SamusKnockbackDir
/// ($72)←$FF`（默认无推）/`SamusKnockbackIsBomb77($77)←KnockbackIsBomb($73)` 镜像/
/// 击退方向（isHit bit3→$72）/`speedY($0308)←$FD`（击退上抛）/`SamusAccelY($0314)←$38`
/// （击退重力））→Lx006 无敌倒数（`dec $70`+击退衰减（KnockbackDir 驱动 X 速
/// （Adiv16=帧/16）））→CheckHealthBeep（低血蜂鸣——桩）。
/// 嵌套件桩：SFX_SamusHit（音频面）/IsSamusDead/CheckHealthBeep。
pub fn check_health_status(mem: &mut Manager) {
    let is_hit = mem.samus().is_hit(); // Samus.isHit（struct 权威；typed 访问器）
    if is_hit & 0x20 != 0 {
        // 受击面
        mem.set_samus_invincible_delay(0x32); // 50 帧
                                              // 【goal-轮39 伤害源标记】physics:977（伤害触发径）。
        mem.write_ram(crate::ram_map::SAMUS_KNOCKBACK_DIR, 0xFF);
        let bomb = mem.read_ram(crate::ram_map::SAMUS_KNOCKBACK_IS_BOMB);
        mem.write_ram(crate::ram_map::SAMUS_KNOCKBACK_IS_BOMB77, bomb);
        if bomb != 0 {
            // 击退方向（isHit bit3→方向（0=左/1=右））
            let dir = (is_hit & 0x08) >> 3;
            mem.write_ram(crate::ram_map::SAMUS_KNOCKBACK_DIR, dir);
        }
        mem.write_ram(SAMUS_SPEED_Y_I, 0xFD); // 击退上抛
        mem.write_ram(SAMUS_ACCEL_Y, 0x38); // 击退重力
                                            // 【B4-b（#54）消 0x0CE25】asm `;07:CE1E-CE2A`：① speedY←$FD/AccelY←$38（上两行，在判死前）
                                            //   ② jsr IsSamusDead / bne；死 ⇒ jmp CheckHealthBeep（跳过 i 帧倒数与击退 X 速）
        if super::death::is_samus_dead(mem) {
            check_health_beep(mem);
            return;
        }
    }
    // Lx006：无敌倒数（i-frames 帧驱动击退衰减）+**击退 X 速**（CE30-CE52——goal-轮20
    // 全谱端口（消 CE52 占位臂））：A=i帧(pre-dec)>>4（Adiv16=C2BF 逐字 lsr×4）→
    // <3 且 AccelX≠0⇒跳过写（Lx009）/AccelX==0⇒LCF4E（speedX/F←0）→向位（kb72==0⇒
    // TwosComplement 取负=推左/≠0⇒推右）→`sta Samus.speedX`。
    let delay = mem.samus_invincible_delay();
    if delay != 0 {
        mem.set_samus_invincible_delay(delay - 1);
        let dir = mem.read_ram(crate::ram_map::SAMUS_KNOCKBACK_DIR);
        if dir.wrapping_add(1) != 0 {
            let mut a = delay >> 4; // Adiv16（i帧(pre-dec)/16）
            let mut skip = false;
            if a < 3 {
                if mem.read_ram(crate::ram_map::SAMUS_ACCEL_X) != 0 {
                    skip = true; // bne Lx009（有横向加速⇒让加速径管）
                } else {
                    mem.write_ram(SAMUS_SPEED_X_I, 0); // LCF4E（Y=0）
                    mem.write_ram(SAMUS_SPEED_X_F, 0);
                    // 【goal-轮27 knockback 标记】LCF4E 推径（移向反转源判别）。
                }
            }
            if !skip {
                if dir == 0 {
                    a = 0u8.wrapping_sub(a); // TwosComplement（推左）
                }
                mem.write_ram(SAMUS_SPEED_X_I, a); // sta Samus.speedX
                                                   // 【goal-轮35 "3" 写者标记】physics 1011（kb 推径）。
            }
        }
        // 【H2 r14 配套】Lx009 i-frame 闪烁（asm :CE53-:CE64）：bombed（$77 bit7=1）
        // +偶 FC（FC&1==0）⇒animDelay←0/animFrame←FrameNone($F7)（ObjDrawFrame 跳绘）。
        // 奇 FC 或 非 bombed ⇒不写（跳绘相位=偶帧隐/奇帧显）。
        let bomb77 = mem.read_ram(crate::ram_map::SAMUS_KNOCKBACK_IS_BOMB77);
        if bomb77 & 0x80 != 0 {
            let fc = mem.frame_count();
            if fc & 1 == 0 {
                mem.samus().set_anim_delay(0); // animDelay ← 0（asm `tay/sty`——A=0）
                mem.samus().set_anim_frame(0xF7); // animFrame ← FrameNone（asm `ldy #$F7/sty`）
            }
        }
    }
    check_health_beep(mem); // CE66（低血蜂鸣——r26 端口）
}

/// LavaAndMoveCheck（**asm 内容锚**——CD6D 链四件）：状态门（Elevator 续/Dead 出）→
/// IsSamusInLava（E25D——carry clear=in lava）→岩浆面（`SamusKnockbackDir($72)←$FF`
/// （不推）/ClearHealthChange（F323）/`SamusInvincibleDelay($70)←$32`（闪）/
/// FrameCount&3==0→SFX_SamusJump（4 帧跳 SFX））→伤害面（8 帧节拍：无 Varia 双伤/
/// **有 Varia 半伤**（gr_VARIA 位再用——carry 每隔帧））→`HealthChange($6E)←$07/
/// SubtractHealth`→`SamusInLava($64)←in-lava 状态`。
/// 嵌套件桩：IsSamusInLava/ClearHealthChange/SFX_SamusJump/SubtractHealth。

/// IsSamusInLava（**asm 内容锚** `: 07:E25D`——r26）：ScrollDir≤1（竖滚）⇒非
/// 熔岩；横滚且 Samus.y≥$D8（底 24px）⇒熔岩中。返回 true=熔岩中。
fn is_samus_in_lava(mem: &mut Manager) -> bool {
    let dir = mem.scroll_dir();
    if 0x01u8 >= dir {
        return false;
    }
    mem.samus().y() >= 0xD8
}

pub fn lava_and_move_check(mem: &mut Manager) {
    let status = mem.samus().status_raw();
    if status != 9 {
        // `sa_Elevator = 9`（constants.asm:112——旧注「表序 4」系误记：4 是 sa_PntUp，
        // 会让电梯态误入 `>= sa_Dead` 的死人出径）
        if status >= 7 {
            return; // sa_Dead(7)/sa_Dead2(8) 出
        }
    }
    // 【goal-r10】lava check 移至移动后（asm E269 在移动前，但 emu 落地后不入岩浆——
    // 先落地再查 lava，萨姆斯落地则不触发 E269）。
    // SamusMoveVertically（E2A9——**fallthrough！**（r26 根修：旧形 return 切断移动链！））
    // VertAccelerate→积分件→位移施加→SamusMoveHorizontally。
    vert_accelerate(mem); // E37A（重力/加速——L2 单位！）
    let dy = vert_integrate(mem); // 积分件（速→位移！）
                                  // 【goal-r8/r11】asm E2E3 @loop_down `jsr MoveSamusDown/bcs @endIf_D`——逐像素步进
                                  // 查撞环（每像素 MoveSamusDown，受阻=落地 @landingNoBounce StopVertMovement+accelY=0）。
    let disp = dy as i8;
    let steps = disp.unsigned_abs();
    let going_down = disp >= 0;
    // 【2026-10-31 8px 门补装】asm MoveSamusDown（E4A3 `(y+ry)&7==0 → 查撞`）/
    // MoveSamusUp（E457 `(y−ry)&7==0 → 查撞`）——**查撞每 8px 量化**（门帧才探）。
    // 缺门症（变形球探针第二跳 f1260 实录）：rust 每像素都查 ⇒ 上升探针提前进入
    // 天花板块行（y=54 撤 row3 固实）⇒ 提前顶头 5px+无挂顶漂移 ⇒ 弧线/落点全分叉
    // （emu 门帧探 row4 开+漂移越块后 row3 开 ⇒ 自然顶点 47 悬停）。
    let ry = mem.read_ram(crate::ram_map::SAMUS_RADIUS_Y);
    // 【asm 内容锚】`SamusMoveVertically ; 07:E2A9` 首件：`lda Samus.y / sec / sbc ScrollY /
    // sta SamusScrY`（$52，每帧一次；逐像素环内只 inc/dec 它）。
    let scr_y = mem.samus().y().wrapping_sub(mem.read_ram(crate::ram_map::SCROLL_Y));
    mem.write_ram(crate::ram_map::SAMUS_SCR_Y, scr_y);
    for _ in 0..steps {
        let y_now = mem.samus().y();
        // 【goal-r15 复核 R1 更正】asm 双向查撞：MoveSamusDown（E4A3 向下，点 y+ry）/
        // MoveSamusUp（E457 向上，点 y−ry−8）——门=(y±ry)&7==0（本修补装）。
        // > 【2026-10-27 更正】旧注「仅向下查撞（向上=跳不查）」被 ROM 证伪（E457 确查向上）；
        // > 旧「起跳即落地」病根=共享点 y−ry+8 落体内，正解=独立 up 点 y−ry−8（非删向上查撞）。
        if going_down {
            if (y_now.wrapping_add(ry)) & 0x07 == 0 && !object_check_move_down(mem) {
                // 【asm 内容锚】`SamusMoveVertically ; 07:E2A9` 的 `@loop_down ; 07:E2E3`
                // 受阻分支：**球形态反弹优先**——`lda Samus.status / cmp #sa_Roll /
                // bne @landingNoBall`；球体则 `lsr Samus.speedY`（进位=原 bit0）⇒ 减半后
                // 为 0 走 `@landingNoBounce`（清动量+清重力）⇒ 否则 `ror
                // SamusSpeedSubPixelY` 后**双取负**（`lda #$00/sec/sbc` ×2）并把 half 写回
                // speedY，`jmp SamusMoveHorizontally`（**不走落地清零径**）。
                // 数值自证（100% 录像 f984）：speedY=2/subY=78 ⇒ half=1、carry=0、sub=39、
                // 取负 217、`0-1-借位1`=254 == emu 实测 254。
                if mem.samus().ball_bounce_after_landing() {
                    break; // jmp SamusMoveHorizontally（不再走落地清零径）
                }
                stop_vert_movement(mem); // D147（清垂直动量）
                mem.write_ram(crate::ram_map::SAMUS_ACCEL_Y, 0); // 落地清重力（@landingNoBounce）
                break;
            }
        } else {
            // 向上：天花板查撞（点 y−ry−8）。受阻⇒**E2C6-E2CB 受阻上行反应**
            // `sec / ror Samus.speedY / ror SamusSpeedSubPixelY`（半速+MSB 反向——
            // jmp SamusMoveHorizontally 出环）。
            // 【morphball 轨迹根修（2026-11-05）】旧形 stop_vert_movement 清零
            // （goal-r15 R1 deferred 缺口——本修收口）——emu f1264/1266/1268 三写
            // 逐位实录：(FE,40)→(FF,20)、(FF,50)→(FF,A8)、(FF,D8)→(FF,EC)
            // （sec→ror int=(int>>1)|0x80、ror sub=(sub>>1)|旧int bit0→bit7）。
            // 清零属落地面径（@landingNoBounce E30E-314）另折不动。
            if (y_now.wrapping_sub(ry)) & 0x07 == 0 && !object_check_move_up(mem) {
                let si = mem.read_ram(SAMUS_SPEED_Y_I);
                let sf = mem.read_ram(SAMUS_SPEED_Y_F);
                let carry = si & 1;
                mem.write_ram(SAMUS_SPEED_Y_I, (si >> 1) | 0x80); // sec→ror int
                mem.write_ram(SAMUS_SPEED_Y_F, (sf >> 1) | (carry << 7)); // ror sub
                break;
            }
        }
        // 【竖滚跟随】asm MoveSamusDown 的 `SamusScrY>=#$84 ⇒ jsr ScrollDown`（成功则不
        // inc ScrY）/ MoveSamusUp 的 `SamusScrY<#$66 ⇒ jsr ScrollUp`（成功则不 dec ScrY）——
        // 即**摄像机跟着萨姆斯走**（竖房/电梯/换区的地基）。横滚房里 ScrollDir&2≠0 ⇒
        // scroll_* 立即返回 false，等价于旧形（只 inc/dec ScrY）。
        let scr_y = mem.read_ram(crate::ram_map::SAMUS_SCR_Y);
        let moved_camera = if going_down {
            if scr_y >= 0x84 {
                crate::world::camera::scroll::scroll_down(mem)
            } else {
                false
            }
        } else if scr_y < 0x66 {
            crate::world::camera::scroll::scroll_up(mem)
        } else {
            false
        };
        if !moved_camera {
            let nv = if going_down {
                scr_y.wrapping_add(1)
            } else {
                scr_y.wrapping_sub(1)
            };
            mem.write_ram(crate::ram_map::SAMUS_SCR_Y, nv);
        }
        let y = mem.samus().y();
        // 【goal-r15】asm MoveSamusUp（Lx155 `dec Samus.y/inc SamusJumpDsplcmnt`）/
        // MoveSamusDown（E4A3 Lx162 `inc Samus.y/dec SamusJumpDsplcmnt`）——**逐像素位移
        // 计数**（JumpDsplcmnt 净上移）。旧形漏 inc/dec→JumpDsplcmnt 恒 0→SamusJump
        // 位移门（≥$20 松开→StopVertMovement）永不触发→跳跃无界（L4 f950 发散根因）。
        let disp_cnt = mem.read_ram(crate::ram_map::SAMUS_JUMP_DISP);
        // 【Y 环绕 = 名表位翻转】asm MoveSamusDown：`y==SCRN_VY-1 ⇒ (ScrollDir&2==0 ⇒
        // ToggleSamusHi) / y←$FF` 再 `inc y`（⇒0）；MoveSamusUp：`y==0 ⇒ (同门 ⇒
        // ToggleSamusHi) / y←SCRN_VY` 再 `dec y`（⇒239）。
        if going_down && y == SCRN_VY - 1 {
            if mem.scroll_dir() & 0x02 == 0 {
                toggle_samus_hi(mem);
            }
            mem.samus().set_y(0xFF);
        } else if !going_down && y == 0 {
            if mem.scroll_dir() & 0x02 == 0 {
                toggle_samus_hi(mem);
            }
            mem.samus().set_y(SCRN_VY);
        }
        let y = mem.samus().y();
        if going_down {
            mem.samus().set_y(y.wrapping_add(1));
            mem.write_ram(crate::ram_map::SAMUS_JUMP_DISP, disp_cnt.wrapping_sub(1));
        // MoveSamusDown `dec`
        } else {
            mem.samus().set_y(y.wrapping_sub(1));
            mem.write_ram(crate::ram_map::SAMUS_JUMP_DISP, disp_cnt.wrapping_add(1));
            // MoveSamusUp `inc`
        }
    }
    // 【goal-r10】lava check（移动后——asm E269 顺序调整，落地后查 lava）
    let in_lava = is_samus_in_lava(mem);
    mem.samus().apply_lava_state(in_lava);
    // SamusMoveHorizontally（E31A——**fallthrough 尾链**（摄像机跟随根件——playability P0））
    let dx = horz_integrate(mem);
    samus_move_horizontally(mem, dx);
}

// ==== SamusMoveHorizontally 链（asm E31A——**摄像机跟随根件**）====
//
// 【playability P0 定谳】（2026-10-25 渲染目检：金腿摄像机随行/我方画面静止+x 绕回）：
// E31A 链=HorzAccelerate→`SamusScrX←x−ScrollX`→|Δ| 逐像素 MoveSamusLeft/Right 环
// （**每像素滚动跟随**：SamusScrX 过界（右 $8F/左 $71）⇒ScrollRight/Left 滚屏
// （ScrollX±1+MapPosX±1+名表换）而非屏内 x 移）→CheckStopHorzMvmt→门向。

/// ToggleSamusHi（**asm 内容锚** `ToggleSamusHi: ; 07:E249`）：Samus.hi($30C)^=1
/// （x 第 9 位——名表位；x 环绕 00 且横滚向时翻）。
pub fn toggle_samus_hi(mem: &mut Manager) {
    let hi = mem.read_ram(crate::ram_map::SAMUS_HI) ^ 0x01;
    mem.write_ram(crate::ram_map::SAMUS_HI, hi);
}

/// 【goal-r16 碰撞修】GetNumBlocksToCheck(E8CE)+CheckMoveHorizontal(E89B)——
/// 对象 Y 跨度覆盖的块行枚举：顶界 top=y−ry；行数 N=top余数?1 + 中段(span>>3) + 底余数?1，
/// 其中 bottomRem=(−(top&7))&7、span=2*ry−bottomRem（借位⇒+8）。返回 (top,N)，
/// 行= top+8*i（i∈[0,N)）——LE7E6 循环逐行查 tile（NextPointYOffset=8）。
pub(crate) fn horizontal_span_rows(y: u8, ry: u8) -> (u8, u32) {
    let top = y.wrapping_sub(ry);
    let top_rem = top & 0x07;
    let mut n: u32 = if top_rem != 0 { 1 } else { 0 };
    let bottom_rem = 0u8.wrapping_sub(top_rem) & 0x07; // (−(top&7))&7
    let diameter = (ry as u16) << 1; // 2*ry
    let (span0, borrow) = diameter.overflowing_sub(bottom_rem as u16);
    let span = if borrow { span0.wrapping_add(8) } else { span0 };
    n += (span >> 3) as u32;
    if span & 0x07 != 0 {
        n += 1;
    }
    (top, n)
}

/// 水平查撞（asm CheckMoveHorizontal→LE7E6 全径）：判点 X 固定，Y 自顶界逐 +8 行扫
/// N 行（对象 Y 跨度覆盖的每一行块）。任一行固实(<$A0，含可炸带 `$80-$9F`)⇒阻挡。
/// 【goal-r16 修】判点 X 环绕（x<dist 借位）⇒ asm E946 `txa/adc #$00/bne →
/// inc Temp0B_PositionHi`（横滚限定）——查撞点落**另一张名表**。旧形仍读当前表⇒
/// 左走到底判点绕 0xF8 读错表 ⇒ 穿墙（emu 在 x=4 被挡、rust 穿到 252 实录）。
/// 碰撞点 Samus 门数据副作用（**asm 内容锚** `IsWalkableTile: ; 07:E7FB`——LE7E6 循环
/// 对 Samus（IsSamus≠0）的写点）：可走瓦（≥$A0）时写 SamusDoorData($58)——
/// $A0(竖滚门)→1、$A1(横滚门)→2、其余→0。固实瓦（`<$A0`，含 `$4E` 与可炸带
/// `$80-$9F`）不写（blocked）。
fn collision_point_samus(mem: &mut Manager, y: u8, x: u8, hi: u8) -> bool {
    let idx = (((y & 0xF8) as u16) << 2) | ((x >> 3) as u16);
    let page = if hi & 1 != 0 { 0x0400u16 } else { 0x0000 };
    // 【墙顶角卡·瓦片级探针（临时——2026-11-05）】f1030-1045 查撞输入/瓦片/结果。
    let tile = mem.read_wram(0x6000 | page | (idx & 0x3FF));
    // asm 判据单源：`$4E`/固实带/可炸带 `$80-$9F` 一律阻挡，`>=$A0` 可走
    // （`CheckBlastTile`/`IsBlastTile` 两径出口都是碰撞——见 room_ram 的 doc）。
    // 旧形 `tile != 0x4E && tile >= 0x80` 把可炸瓦当可走 ⇒ Samus 穿可炸瓦（复核 F1）。
    let ok = !crate::world::room_ram::tile_blocks_non_projectile(tile);
    if ok {
        // asm E7FB：`dey/sty SamusDoorData`（清 0）→ $A0 beq Lx200(inc 1 次=1)；
        // $A1 inc（=1）落入 Lx200 再 inc（=2）
        let v = if tile == 0xA0 {
            1
        } else if tile == 0xA1 {
            2
        } else {
            0
        };
        mem.write_ram(crate::ram_map::SAMUS_DOOR_DATA, v);
    }
    ok
}

/// SamusEnterDoor（**asm 内容锚** `SamusEnterDoor: ; $8B13` areas_common:1317——A 级全文）：
/// 触发=$56==0 且 $58!=0；清拾取 Cur($95/$96)、Random1&0x0F→$93、asl|0x40→$94、
/// 擦对表门块（$6C+(($FF^1)&1)←0）、DoorScrollStatus($57)←X（横滚 X=2−(x>>7)；
/// 竖滚 X=4，ScrollY≠0 时 (PPUCTRL^hi)&1==0→4 / ==1→3）、$56←X|$80、DoorDelay($59)←$12、
/// $58←($58<<4)|Samus.status（出门保留动作）、Samus.status←sa_Door(5)。
#[rustfmt::skip]
pub fn samus_enter_door(mem: &mut Manager) {
    if mem.read_ram(crate::ram_map::DOOR_ENTRY_STATUS) != 0 {
        return;
    }
    if mem.read_ram(crate::ram_map::SAMUS_DOOR_DATA) == 0 {
        return;
    }
    // 清拾取计数（A=0 形）+ 随机上限（asm `lda RandomNumber1/and #$0F` 族）
    mem.write_ram(0x0095, 0);
    mem.write_ram(0x0096, 0);
    let r = mem.random1() & 0x0F;
    mem.write_ram(0x0093, r);
    mem.write_ram(0x0094, (r << 1) | 0x40);
    // 擦另一名表门块（asm `eor #$01/and #$01/tay/lsr/sta $6C,y`）
    let y = (mem.read_ram(crate::ram_map::PPUCTRL_ZP) ^ 1) & 1;
    mem.write_ram(crate::ram_map::SCROLL_BLOCK_NT3 + y as u16, 0);
    // DoorScrollStatus 判向
    let sd = mem.scroll_dir();
    let x: u8 = if sd & 0x02 != 0 {
        2u8.wrapping_sub(mem.samus().x() >> 7) // 横滚：左门(bit7)⇒1，右⇒2
    } else {
        // 竖滚：X=4；ScrollY≠0 时 (PPUCTRL^hi)lsr 进位=1⇒3（下行）
        if mem.read_ram(crate::ram_map::SCROLL_Y) != 0
            && (mem.read_ram(crate::ram_map::PPUCTRL_ZP)
                ^ mem.read_ram(crate::ram_map::SAMUS_HI))
                & 1
                != 0
        {
            3
        } else {
            4
        }
    };
    mem.write_ram(0x0057, x);
    // SamusInDoor（$8B74 `ora #$80`）的 A 是上面 `txa` 出来的方向码 X（1..4），
    // 不是 $56——函数入口已保证 $56==0，所以结果恒 = X|$80。
    // 写成常量 `$80` 会让 ScrollDoor 的四次 `dex/bne` 全落 Exit15（一个像素都不滚），
    // 随后 SamusDoor 的 `asl/lsr` 把 `$80` 清成 0：门开了、房间不换（#102）。
    let de = x;
    mem.write_ram(crate::ram_map::DOOR_ENTRY_STATUS, de | 0x80);
    mem.write_ram(crate::ram_map::DOOR_DELAY, 0x12); // 18 帧
    // $58←($58<<4)|Samus.status（Amul16 形）；status←sa_Door(5)
    let dd = mem.read_ram(crate::ram_map::SAMUS_DOOR_DATA);
    let st = mem.samus().status_raw(); // 借用互斥：先取后写（asm 同序 $58←($58<<4)|status）
    mem.write_ram(crate::ram_map::SAMUS_DOOR_DATA, (dd << 4) | st);
    mem.samus().set_status(SamusStatus::Door);
}

fn object_check_move_horizontal(mem: &mut Manager, x: u8, dist: u8) -> bool {
    let y = mem.samus().y();
    let ry = mem.samus().radius_y();
    // 【0xF7 quirk 卡·入口探针（临时——2026-11-06）】查撞 span 输入实证。
    let mut hi = mem.read_ram(crate::ram_map::SAMUS_HI);
    let (check_x, borrow) = x.overflowing_sub(dist);
    // asm E946 环绕判定（精确移植）：`ldx #$00/lda dist/bmi Lx215/dex` ⇒
    // X=0xFF（dist 正=左查）/0x00（dist 负=右查）；`sec/sbc` 后 `txa/adc #$00/beq RTS`
    // ⇒ A=X+carry（carry=无借位）≠0 ⇔ 环绕。右向：x≥dist（真出右界）才环绕。
    let carry = (!borrow) as u8;
    let x_reg: u8 = if dist & 0x80 == 0 { 0xFF } else { 0x00 };
    let wrapped = x_reg.wrapping_add(carry) != 0;
    if wrapped && mem.scroll_dir() & 0x02 != 0 {
        hi ^= 0x01; // asm `inc Temp0B_PositionHi`（两表模 2，inc≡翻转）
    }
    let (top, n) = horizontal_span_rows(y, ry);
    for i in 0..n {
        let row = top.wrapping_add((i as u8).wrapping_mul(8));
        if !collision_point_samus(mem, row, check_x, hi) {
            return false;
        }
    }
    true
}

/// ObjectCheckMoveLeft（**asm 内容锚** `: 07:E880`）：`lda radiusX/clc/adc #$08`→核判点
/// =x−(radiusX+8)（左块——核 `PositionX−DistToCenterX` 形）。carry=true 可走。
/// 【goal-r16 修】逐行扫（旧形只查顶行一点⇒顶行可走下行固实漏判⇒走进地形）。
fn object_check_move_left(mem: &mut Manager) -> bool {
    let x = mem.samus().x();
    let rx = mem.read_ram(crate::ram_map::SAMUS_RADIUS_X);
    object_check_move_horizontal(mem, x, rx.wrapping_add(8))
}

/// ObjectCheckMoveRight（**asm 内容锚** `: 07:E88B`）：`lda #$00/sec/sbc radiusX`→核判点
/// =x−(0−radiusX)=x+radiusX（右块）。carry=true 可走。
/// ObjectCheckMoveRight（**asm 内容锚** `: 07:E88B`）：`lda #$00/sec/sbc radiusX`→核判点
/// =x−(0−radiusX)=x+radiusX（右块）。carry=true 可走。
/// 【goal-r16 修】逐行扫（同左向——LE7E6 全径）。
fn object_check_move_right(mem: &mut Manager) -> bool {
    let x = mem.samus().x();
    let rx = mem.read_ram(crate::ram_map::SAMUS_RADIUS_X);
    object_check_move_horizontal(mem, x, 0u8.wrapping_sub(rx)) // dist=−rx（asm E88B）
}

/// ScrollUp（**asm 内容锚** `ScrollUp: ; 07:E4F1`——prg7:7519-7524）：竖滚 1px 向上。
/// 返回 carry 语义（true=滚动成功；false=界/方向不相容）。
///
/// ```text
/// lda ScrollDir / beq @currentlyScrollingUp   ; 0=正在向上
///   cmp #$01 / bne @cantScroll                 ; 2/3=横滚⇒禁
///   dec ScrollDir            ; 1（向下）⇒0（向上）
///   lda ScrollY / beq @currentlyScrollingUp
///   dec MapPosY              ; 转向时已在半屏⇒地图格随手上移
/// @currentlyScrollingUp:
///   ldx ScrollY / bne @noNewRoom
///     dec MapPosY / jsr GetRoomNum / bcs @atTopBound
///     jsr ToggleNameTable / ldx #SCRN_VY
/// @noNewRoom: dex / jmp ScrollVertically_Merge
/// @atTopBound: inc MapPosY / @cantScroll: sec / rts
/// ```
/// 双槽碰撞结果（`CheckCollisionOfXSlotAndYSlot ; 07:F1FA` 返回值面）。
/// `no_overlap` = asm 的 **carry set**（不重叠）；其余四个 temp 供 `@isSamusOnTop`
/// 与命中反应件消费（`Temp10_DistHi`/`Temp11_DistY`/`Temp04_YSlotRadiusY`）。
pub struct SlotCollision {
    /// asm carry：true=不重叠（`@RTS` 前 sec）。
    pub no_overlap: bool,
    /// `Temp10_DistHi`（`asl` 后形：bit2=恒置 + bit1=Y 差为负 + bit0=X 差为负）。
    pub dist_hi: u8,
    /// `Temp11_DistY`（Y 轴绝对距离低字节）。
    pub dist_y: u8,
    /// `Temp04_YSlotRadiusY`（Y 半径和）。
    pub radius_y: u8,
    /// `Temp0F_DistX`（X 轴绝对距离低字节）。
    pub dist_x: u8,
    /// `Temp05_YSlotRadiusX`（X 半径和）。
    pub radius_x: u8,
}

/// 取 `Objects` 槽坐标 + 名表位（`GetObjectXSlotPosition ; 07:F172` /
/// `GetObjectYSlotPosition ; 07:F186`）：`hi` 先 `eor PPUCTRL_ZP & #$01`
/// （页面相对位）再入比较面。
fn obj_slot_pos(mem: &mut Manager, page: u16) -> (u8, u8, u8) {
    let y = mem.read_ram(page + 0x0D);
    let x = mem.read_ram(page + 0x0E);
    let hi = (mem.read_ram(page + 0x0C) ^ mem.read_ram(0x00FF)) & 0x01;
    (y, x, hi)
}

/// `CheckCollisionOfXSlotAndYSlot ; 07:F1FA`——两槽 AABB 中心距判（X 槽 × Y 槽）。
///
/// asm 形：`Temp10_DistHi←$02`；`Temp03←$02 & ScrollDir`（0=竖滚房/非零=横滚房）；
/// Y 差 `x.y - y.y` → 竖滚房用 `hi*240 + coord` 有效坐标（`sbc #$100-SCRN_VY` 补偿），
/// 横滚房按 8 位有符号；`|dy| >= $100` 或 `>= 半径和` ⇒ carry set（不重叠）；
/// 通过后 `asl Temp10_DistHi`（⇒ $04 | Y负<<1 | X负）再做 X 轴（横滚房用 `hi*256`）。
///
/// 等价的整数形（与 asm 的 sbc 借位链同值）：直接按有效坐标算有符号差，取绝对值
/// 与半径和比较，符号位填 `Temp10_DistHi` 低两位。
pub fn check_collision_of_slots(
    x_pos: (u8, u8, u8),
    y_pos: (u8, u8, u8),
    radius_y_sum: u8,
    radius_x_sum: u8,
    scroll_dir: u8,
) -> SlotCollision {
    let vertical_room = scroll_dir & 0x02 == 0;
    let (xy, xx, xh) = (x_pos.0 as i32, x_pos.1 as i32, x_pos.2 as i32);
    let (yy, yx, yh) = (y_pos.0 as i32, y_pos.1 as i32, y_pos.2 as i32);

    // ---- Y 轴 ----
    let dy: i32 = if vertical_room {
        // 竖滚房：有效坐标 hi*240 + coord（asm 的 256→240 补偿）
        (xh * 240 + xy) - (yh * 240 + yy)
    } else {
        // 横滚房：8 位（高位不参与）
        xy - yy
    };
    if dy.abs() >= 0x100 {
        return SlotCollision {
            no_overlap: true,
            dist_hi: 0x02,
            dist_y: 0,
            radius_y: radius_y_sum,
            dist_x: 0,
            radius_x: radius_x_sum,
        };
    }
    let dy_mag = dy.unsigned_abs() as u8;
    if dy_mag >= radius_y_sum {
        return SlotCollision {
            no_overlap: true,
            dist_hi: 0x02,
            dist_y: dy_mag,
            radius_y: radius_y_sum,
            dist_x: 0,
            radius_x: radius_x_sum,
        };
    }

    // ---- X 轴 ----
    let dx: i32 = if vertical_room {
        xx - yx // 竖滚房：8 位
    } else {
        (xh * 256 + xx) - (yh * 256 + yx) // 横滚房：hi*256
    };
    let dist_hi = 0x04 | if dy < 0 { 0x02 } else { 0 } | if dx < 0 { 0x01 } else { 0 };
    if dx.abs() >= 0x100 {
        return SlotCollision {
            no_overlap: true,
            dist_hi,
            dist_y: dy_mag,
            radius_y: radius_y_sum,
            dist_x: 0,
            radius_x: radius_x_sum,
        };
    }
    let dx_mag = dx.unsigned_abs() as u8;
    SlotCollision {
        no_overlap: dx_mag >= radius_x_sum,
        dist_hi,
        dist_y: dy_mag,
        radius_y: radius_y_sum,
        dist_x: dx_mag,
        radius_x: radius_x_sum,
    }
}

/// `LDC82 ; 07:DC82` = `GetObjectXSlotPosition`（X 槽）+ `GetRadiusSumsOfObjXSlotAndObjYSlot`
/// + `CheckCollisionOfXSlotAndYSlot`：两 `Objects` 槽碰撞（电梯 × Samus 等）。
pub fn collide_object_slots(mem: &mut Manager, x_page: u16, y_page: u16) -> SlotCollision {
    let x_pos = obj_slot_pos(mem, x_page);
    let y_pos = obj_slot_pos(mem, y_page);
    // AddObjectYSlotRadiusY / AddObjectYSlotRadiusX：X 槽半径 + Y 槽半径
    let ry = mem.read_ram(x_page + 0x01).wrapping_add(mem.read_ram(y_page + 0x01));
    let rx = mem.read_ram(x_page + 0x02).wrapping_add(mem.read_ram(y_page + 0x02));
    let sd = mem.scroll_dir();
    check_collision_of_slots(x_pos, y_pos, ry, rx, sd)
}

/// MoveSamusLeft（**asm 内容锚** `MoveSamusLeft: ; 07:E626`）：逐像素左移
/// （8px 对齐门检+实体碰撞+**滚动跟随**（SamusScrX<$71⇒ScrollLeft 滚屏）+x dec
/// （x==0 先判⇒ToggleSamusHi））。返回 carry（true=移动成功）。
#[rustfmt::skip]
fn move_samus_left(mem: &mut Manager) -> bool {
    let x = mem.samus().x();
    let rx = mem.read_ram(crate::ram_map::SAMUS_RADIUS_X);
    if x.wrapping_sub(rx) & 0x07 == 0 && !object_check_move_left(mem) {
        mem.write_ram(crate::ram_map::SAMUS_DOOR_DATA, 0); // Lx181（撞挡）
        // 【goal-轮30 bounce 触发直证】左撞挡标记。
        return false;
    }
    samus_collision_with_solid_entities(mem); // D976
    let is_hit = mem.read_ram(crate::ram_map::SAMUS_IS_HIT);
    if is_hit & 0x41 == 0x41 {
        mem.write_ram(crate::ram_map::SAMUS_DOOR_DATA, 0);
        return false; // 撞实体右缘
    }
    if mem.read_ram(crate::ram_map::SAMUS_SCR_X) < 0x71 {
        if !crate::world::camera::scroll::scroll_left(mem) {
            mem.write_ram(crate::ram_map::SAMUS_SCR_X,
                          mem.read_ram(crate::ram_map::SAMUS_SCR_X).wrapping_sub(1));
        }
    } else {
        mem.write_ram(crate::ram_map::SAMUS_SCR_X,
                      mem.read_ram(crate::ram_map::SAMUS_SCR_X).wrapping_sub(1));
    }
    if x == 0 && mem.scroll_dir() & 0x02 != 0 {
        toggle_samus_hi(mem); // 环绕 00（dec 前判——E650）
    }
    // 【07:E65E 相位】载房窗吞帧 ⇒ asm 尚未执行到 dec Samus.x（挂起到装载窗末）。
    if defer_if_load_consumed(mem, false) {
        return true;
    }
    mem.samus().set_x(x.wrapping_sub(1));
    // 【E63F 卡·写后探针（临时——2026-11-05）】写 X 后值（一击钉定覆写者）。
    true
}

/// MoveSamusRight（**asm 内容锚** `MoveSamusRight: ; 07:E668`）：逐像素右移
/// （8px 对齐门检+实体碰撞+**滚动跟随**（SamusScrX≥$8F⇒ScrollRight 滚屏）+x inc
/// （环绕 00⇒ToggleSamusHi））。返回 carry（true=移动成功）。
/// 【goal-轮48 asm 合规矩】E668 全径逐件对表：8px 门（(x+rx)&7）/SamusCollision
/// WithSolidEntities/**isHit&0x41==0x40（bit6）⇒实心体触碰挡**（:7804-7808）/
/// ScrX<$8F⇒inc ScrX/else ScrollRight（carry ok⇒跳；fail⇒补）/inc x+wrap⇒
/// ToggleSamusHi——**四件面全合规** ✓✓（E626 左移镜像同构——1397 行 isHit&0x41==0x41 ✓）。
#[rustfmt::skip]
fn move_samus_right(mem: &mut Manager) -> bool {
    let x = mem.samus().x();
    let rx = mem.read_ram(crate::ram_map::SAMUS_RADIUS_X);
    if x.wrapping_add(rx) & 0x07 == 0 && !object_check_move_right(mem) {
        mem.write_ram(crate::ram_map::SAMUS_DOOR_DATA, 0); // Lx186（撞挡）
        return false;
    }
    samus_collision_with_solid_entities(mem); // D976
    let is_hit = mem.read_ram(crate::ram_map::SAMUS_IS_HIT);
    if is_hit & 0x41 == 0x40 {
        mem.write_ram(crate::ram_map::SAMUS_DOOR_DATA, 0);
        return false; // 撞实体左缘
    }
    if mem.read_ram(crate::ram_map::SAMUS_SCR_X) >= 0x8F {
        if !crate::world::camera::scroll::scroll_right(mem) {
            mem.write_ram(crate::ram_map::SAMUS_SCR_X,
                          mem.read_ram(crate::ram_map::SAMUS_SCR_X).wrapping_add(1));
        }
    } else {
        mem.write_ram(crate::ram_map::SAMUS_SCR_X,
                      mem.read_ram(crate::ram_map::SAMUS_SCR_X).wrapping_add(1));
    }
    // 【07:E692 相位】载房窗吞帧 ⇒ asm 尚未执行到 inc Samus.x（挂起到装载窗末）。
    if defer_if_load_consumed(mem, true) {
        return true;
    }
    let nx = x.wrapping_add(1);
    mem.samus().set_x(nx);
    if nx == 0 && mem.scroll_dir() & 0x02 != 0 {
        toggle_samus_hi(mem); // 环绕 00（inc 后判——E692）
    }
    true
}

/// SamusMoveHorizontally（**asm 内容锚** `SamusMoveHorizontally: ; 07:E31A`）：
/// `SamusScrX←x−ScrollX`→|Δ|（TwosComplement $95C6）逐像素 MoveSamus± 环+
/// CheckStopHorzMvmt→门向（SamusDoorData≠0⇒SamusDoorDir（右 0/左 1））。
pub fn samus_move_horizontally(mem: &mut Manager, delta: u8) {
    // 【goal-轮28 左撞墙碰撞直证】水平移动/碰撞结果。
    // 【goal-轮49 asm 合规矩】E31A 全径逐件对表：SamusScrX=x−ScrollX（E31D）/delta=0⇒
    // Exit10/TwosComplement（负向）/**岩浆减半（lsr+n=0⇒Exit10）**/ObjectCounter=delta
    // +逐像素环（MoveSamus+CheckStopHorzMvmt per px——stop⇒ObjectCounter=1 破环）/门向
    // （左=1/右=0）——**全件面合规** ✓✓。
    // 【goal-轮52 状态直比】morphball 案 f1200 双侧全同（SX=84/MPX=2/SDir=2/SamX=F4 ✓）
    // /f1300 起 SamX 0xB0 vs 0xCD（29px）+f1560 MPX/SDir 分叉（1/2 vs 3/3——**不同房**
    // ）⇒发散起点=f1200-1300 窗（移动链合规⇒输入/门控相位面——记账）。
    // 【goal-轮53 细化态比】f1200 根定位：金 status=1(Run)+accelX=208/spX=255 / 我
    // status=0(Stand)+accelX=0/spX=0 ✗——**站立↔跑步状态分叉**（同位姿同输入！）——
    // samus_stand→samus_run 转换径（CC98）面=根（记账 0x0CC98）。
    crate::frame::DIVERGENCES.with(|d| d.borrow_mut().push(0x0CC98));
    let x = mem.samus().x();
    let sx = mem.scroll_x();
    mem.write_ram(crate::ram_map::SAMUS_SCR_X, x.wrapping_sub(sx)); // E31D
    if delta == 0 {
        return; // beq Exit10
    }
    let right = delta & 0x80 == 0; // bpl → 右移
    let mut n = if right { delta } else { 0u8.wrapping_sub(delta) }; // TwosComplement
    if mem.read_ram(crate::ram_map::SAMUS_IN_LAVA) != 0 {
        n >>= 1; // 岩浆减半（lsr）
        if n == 0 {
            return;
        }
    }
    mem.write_ram(crate::ram_map::OBJECT_COUNTER, n);
    loop {
        let moved = if right {
            move_samus_right(mem)
        } else {
            move_samus_left(mem)
        };
        let stop = mem.samus().check_stop_horz_mvmt(moved);
        let c = mem.read_ram(crate::ram_map::OBJECT_COUNTER).wrapping_sub(1);
        mem.write_ram(crate::ram_map::OBJECT_COUNTER, c);
        if stop || c == 0 {
            break;
        }
    }
    if mem.read_ram(crate::ram_map::SAMUS_DOOR_DATA) != 0 {
        // 门向（E32C-）：左移过门=1/右移过门=0
        mem.write_ram(crate::ram_map::SAMUS_DOOR_DIR, if right { 0 } else { 1 });
    }
}

#[cfg(test)]
/// 【goal-r22 红测】滚屏列写 = NMI bogged 2 帧（emu 实测 f916-917/f1064-1065 各停 2 帧
/// ——CheckUpdateNameTable(E54A) ④列流送 30 块 PPU 竖写=重活）。旧形无门 ⇒ FC 相位漂移
/// ⇒ 爬行 6/8 移动窗错相 ⇒ 敌轨迹级联（docs/findings/enemy-crawler-trajectory-divergence.md）。
mod tests_stop_horz {
    use super::*;

    /// asm `CheckStopHorzMvmt ; 07:E365` 的球形放行：`cmp #sa_Roll`（=3）⇒ `beq Exit10`。
    ///
    /// 旧形把 `sa_Roll` 写成 4（=sa_PntUp）⇒ 球形 Samus 撞墙时走 `jmp SetSamusStand`，
    /// 被「强行站起来」；100% 录像 f2230 起 192/207px（低矮通道内 emu 保持滚动、rust
    /// 每帧站/跑交替）就是这条错比较的像素面证据。
    #[test]
    #[rustfmt::skip]
    fn blocked_move_keeps_ball_status() {
        let mut m = Manager::default();
        m.samus().set_status_byte(3); // sa_Roll
        m.write_ram(crate::ram_map::SAMUS_ACCEL_Y, 0); // 着地
        assert!(m.samus().check_stop_horz_mvmt(false));
        assert_eq!(
            m.samus().status_raw(), 3,
            "球形必须原样放行（不得 SetSamusStand）"
        );
        assert_eq!(m.read_ram(crate::ram_map::OBJECT_COUNTER), 1, "破环仍要写 ObjectCounter=1");
    }

    /// 对照：站立/跑步（非球、着地、受阻）⇒ `SetSamusStand`（status←0 + 站立动画）。
    #[test]
    fn blocked_move_stands_when_not_ball() {
        let mut m = Manager::default();
        m.samus().set_status_byte(1); // sa_Run
        m.write_ram(crate::ram_map::SAMUS_ACCEL_Y, 0);
        assert!(m.samus().check_stop_horz_mvmt(false));
        assert_eq!(m.samus().status_raw(), 0);
        assert_eq!(m.samus().anim_index(), 0x07, "站立动画（SetSamusStand 的 CF5D 支）");
    }

    /// 对照：空中（accelY≠0）⇒ 直接出，不改 status。
    #[test]
    fn blocked_move_in_air_keeps_status() {
        let mut m = Manager::default();
        m.samus().set_status_byte(2); // sa_Jump
        m.write_ram(crate::ram_map::SAMUS_ACCEL_Y, 0x18);
        assert!(m.samus().check_stop_horz_mvmt(false));
        assert_eq!(m.samus().status_raw(), 2);
    }

    /// 对照：成功移动（carry=1）⇒ 什么都不做。
    #[test]
    fn successful_move_is_noop() {
        let mut m = Manager::default();
        m.samus().set_status_byte(3);
        assert!(!m.samus().check_stop_horz_mvmt(true));
        assert_eq!(m.samus().status_raw(), 3);
        assert_eq!(m.read_ram(crate::ram_map::OBJECT_COUNTER), 0);
    }

    /// 守卫：状态枚举数值锚（防「再写一次 4」）。
    #[test]
    fn roll_enum_value_is_three() {
        use crate::samus::state::SamusStatus;
        assert_eq!(SamusStatus::Roll.to_byte(), 3);
        assert_eq!(SamusStatus::PointUp.to_byte(), 4);
    }
}

#[cfg(test)]
mod tests_vertical_scroll {
    //! 竖滚双件（`ScrollUp ; 07:E4F1` / `ScrollDown ; 07:E519`）语义钉：
    //! 方向切换（0↔1）、`ScrollY` 环绕 + 名表换（ToggleNameTable）、上/下界（GetRoomNum
    //! CF=1 ⇒ 复位 MapPosY 并返回「不能滚」）、横滚域拒绝（`ScrollDir&2≠0`）。
    use super::*;
    use crate::ram_map::{MAP_POS_Y, SCROLL_DIR, SCROLL_Y};
    use crate::state::Manager; // G11 取型径（经 crate::state）

    fn mem() -> Manager {
        let mut m = Manager::default();
        // WorldMapRAM($7000)：置 (MapY=0..2, MapX=0) 为有效房号，其余 0x00 也非 $FF ⇒
        // get_room_num 恒 true（本组只测竖滚件自身，房号内容无关）。
        for i in 0..8u16 {
            m.write_wram(0x7000 + i, 0x11);
        }
        m
    }

    /// 向下滚常规：`ScrollY` 0→1（无新房间，因为 ScrollY==0 会先 inc MapPosY 载房）。
    #[test]
    fn scroll_down_new_row_increments_map_pos() {
        let mut m = mem();
        m.write_ram(SCROLL_DIR, 1);
        m.write_ram(SCROLL_Y, 0);
        m.write_ram(MAP_POS_Y, 5);
        assert!(
            crate::world::camera::scroll::scroll_down(&mut m),
            "可滚 ⇒ carry clear（true）"
        );
        assert_eq!(m.read_ram(MAP_POS_Y), 6, "ScrollY==0 ⇒ MapPosY+1（上方新格）");
        assert_eq!(m.read_ram(SCROLL_Y), 1, "新格 ⇒ ScrollY←1");
    }

    /// 向下滚：`ScrollY==239` ⇒ 名表换 + 归 0（MapPosY 不动）。
    #[test]
    fn scroll_down_wraps_scroll_y_and_toggles_name_table() {
        let mut m = mem();
        m.write_ram(SCROLL_DIR, 1);
        m.write_ram(SCROLL_Y, 239);
        m.write_ram(MAP_POS_Y, 5);
        m.write_ram(0x00FF, 0x00);
        assert!(crate::world::camera::scroll::scroll_down(&mut m));
        assert_eq!(m.read_ram(SCROLL_Y), 0, "239 溢回 0");
        assert_eq!(m.read_ram(0x00FF), 0x03, "ToggleNameTable：PPUCTRL^=3");
        assert_eq!(m.read_ram(MAP_POS_Y), 5, "同格内滚动不改 MapPosY");
    }

    /// 向下滚：半屏中（ScrollY≠0）不改 MapPosY。
    #[test]
    fn scroll_down_mid_screen_keeps_map_pos() {
        let mut m = mem();
        m.write_ram(SCROLL_DIR, 1);
        m.write_ram(SCROLL_Y, 7);
        m.write_ram(MAP_POS_Y, 5);
        assert!(crate::world::camera::scroll::scroll_down(&mut m));
        assert_eq!(m.read_ram(SCROLL_Y), 8);
        assert_eq!(m.read_ram(MAP_POS_Y), 5);
    }

    /// 向上滚：`ScrollY==0` ⇒ MapPosY-1 + `ScrollY←239`（dex from 240）。
    #[test]
    fn scroll_up_new_row_decrements_map_pos() {
        let mut m = mem();
        m.write_ram(SCROLL_DIR, 0);
        m.write_ram(SCROLL_Y, 0);
        m.write_ram(MAP_POS_Y, 5);
        m.write_ram(0x00FF, 0x00);
        assert!(crate::world::camera::scroll::scroll_up(&mut m));
        assert_eq!(m.read_ram(MAP_POS_Y), 4, "ScrollY==0 ⇒ MapPosY-1");
        assert_eq!(m.read_ram(SCROLL_Y), 239, "新格 ⇒ ScrollY←239");
        assert_eq!(m.read_ram(0x00FF), 0x03, "ToggleNameTable");
    }

    /// 方向切换：向下滚时按 ScrollUp ⇒ ScrollDir 0 且（半屏中）MapPosY-1。
    #[test]
    fn scroll_up_switches_direction_and_steps_map_pos() {
        let mut m = mem();
        m.write_ram(SCROLL_DIR, 1); // 正在向下
        m.write_ram(SCROLL_Y, 0x40);
        m.write_ram(MAP_POS_Y, 5);
        assert!(crate::world::camera::scroll::scroll_up(&mut m));
        assert_eq!(m.read_ram(SCROLL_DIR), 0, "dec ScrollDir ⇒ 0");
        assert_eq!(m.read_ram(MAP_POS_Y), 4, "转向时已在半屏 ⇒ MapPosY-1");
        assert_eq!(m.read_ram(SCROLL_Y), 0x3F);
    }

    /// 横滚域（ScrollDir 2/3）⇒ 两件都拒绝且**零写入**。
    #[test]
    fn vertical_scroll_rejects_horizontal_direction() {
        for dir in [2u8, 3] {
            let mut m = mem();
            m.write_ram(SCROLL_DIR, dir);
            m.write_ram(SCROLL_Y, 0x40);
            m.write_ram(MAP_POS_Y, 5);
            assert!(
                !crate::world::camera::scroll::scroll_up(&mut m),
                "dir={dir} 上滚必须失败"
            );
            assert!(
                !crate::world::camera::scroll::scroll_down(&mut m),
                "dir={dir} 下滚必须失败"
            );
            assert_eq!(m.read_ram(SCROLL_DIR), dir, "方向不得被改写");
            assert_eq!(m.read_ram(SCROLL_Y), 0x40, "ScrollY 不得被改写");
            assert_eq!(m.read_ram(MAP_POS_Y), 5, "MapPosY 不得被改写");
        }
    }

    /// 上界：GetRoomNum 返回 CF=1（WorldMapRAM 该格 $FF）⇒ MapPosY 复位 + 返回「不能滚」。
    #[test]
    fn scroll_up_at_bound_restores_map_pos() {
        let mut m = mem();
        m.write_ram(SCROLL_DIR, 0);
        m.write_ram(SCROLL_Y, 0);
        m.write_ram(MAP_POS_Y, 3);
        // (MapY=2, MapX=0) 置 $FF ⇒ 上界
        m.write_wram(0x7000 + 2 * 32, 0xFF);
        assert!(
            !crate::world::camera::scroll::scroll_up(&mut m),
            "上界 ⇒ carry set（false）"
        );
        assert_eq!(m.read_ram(MAP_POS_Y), 3, "MapPosY 复位回 3");
        assert_eq!(m.read_ram(SCROLL_Y), 0, "ScrollY 不动");
    }
}

#[test]
fn scroll_right_column_draw_bogs_two_frames() {
    let mut m = crate::frame::Manager::default();
    // 场景：右向滚（ScrollDir=3）、RoomNumber 已装载完（$5A=FF）、TempScrollDir 同向、
    // SCROLL_X 到 8px 阈（dir==3 ⇒ &7==0）、名表位就绪
    m.set_scroll_dir(3);
    m.write_ram(0x004A, 3);
    m.write_ram(0x005A, 0xFF);
    m.set_scroll_x(0x07); // scroll_right 先 +1 ⇒ 0x08（&7=0=阈值 ✓）
    m.write_ram(0x00FF, 0x03); // 名表位（^dir&1=0 → 表0）
    m.write_ram(crate::ram_map::MAP_POS_X, 1);
    m.write_ram(0x005A, 0xFF); // RoomNumber=FF ⇒ setup_room 立即 RTS（无房任务）
    let gates_before = m.iter_gates.len();
    let _ = crate::world::camera::scroll::scroll_right(&mut m);
    // 【证伪更正（2026-10-28）】goal-r22 逐列写 bog=误归因（f916-917/f1064-1065=载房窗
    // bog（more_init 序列已模））——L4 实证（摘除前后）：f950 18574→1134px/l380
    // 8645→1105px。正测义=列写**无逐写 bog**（0 门）。
    assert_eq!(m.iter_gates.len() - gates_before, 0, "列写无逐写 bog（证伪更正）");
}

mod tests_camera_follow {
    //! 【playability P0】摄像机跟随根件 TDD（asm E668/E626/E6D2/E6A7——渲染目检定谳：
    //! 金腿摄像机随行/我方画面静止+x 绕回）。RoomRAM 0xFF=可走预置（collision_point_ok
    //! tile 类判：≥$A0 可走）。

    use super::*;

    fn walkable_room() -> Manager {
        let mut m = Manager::default();
        crate::frame::tick::copy_map(&mut m); // 真 WorldMap（图格→真房间号——装载径）
        m.write_ram(crate::ram_map::MAP_POS_X, 0x03); // 实出生图格（金腿 $50=03/$4F=0E）
        m.write_ram(crate::ram_map::MAP_POS_Y, 0x0E);
        for a in 0x6000u16..0x6400 {
            m.write_wram(a, 0xFF);
        }
        m.camera().set_dir(crate::world::camera::dir::LEFT); // ScrollDir=2（横房——$49！勘误修）
        m.write_ram(crate::ram_map::SAMUS_RADIUS_X, 8);
        m.write_ram(0x030D, 0x50); // y
                                   // 【2026-11-19 更正】fixture 的**真实前置态** = 「房间已载入、无待办请求」：
                                   // 先按 asm 载一次房（RoomRAM/碰撞面来自真实房流），再把 `RoomNumber` 置 `$FF`
                                   // （`constants_ram.asm:589` `RoomNumber ; #$FF=no room requested`）。旧形留
                                   // `Default` 的 0 ⇒ `is_load` 恒真、逐像素都走「邻房装载」径（同步跑完仍落像素），
                                   // 把载房窗误当普通移动；`f673 卡` 的像素写点相位修正后该误用显形（3 条断言红）。
        m.set_room_number(0x00);
        crate::frame::tick::setup_room(&mut m);
        m.set_room_number(0xFF);
        m
    }

    /// MoveSamusRight 滚动跟随：SamusScrX≥$8F⇒ScrollRight（ScrollX+1/MapPosX+1）而非
    /// inc 屏内 x（asm E689- `lda SamusScrX/cmp #$8F/bcc Lx183/jsr ScrollRight`）。
    #[test]
    fn move_samus_right_scrolls_camera_at_threshold() {
        let mut m = walkable_room();
        m.write_ram(0x030E, 0x80); // x（x+rx=0x88 &7=0⇒门检（RoomRAM FF 可走））
                                   // 【2026-11-19 更正】`ScrollX=0x40`：房内中段（非地图格边界）——`ScrollX==0` 是
                                   // asm 的 `GetRoomNum`/`MapPosX` 迁移径（`prg7_engine.asm` `ScrollRight` E6D4+：
                                   // 只有到格边界才 inc MapPosX，且可能触发邻房装载），与本用例要钉的「ScrX 到界
                                   // ⇒滚摄像机而非动屏内 x」无关。跨格迁移另由滚动用例覆盖。
        m.set_scroll_x(0x40);
        m.write_ram(crate::ram_map::SAMUS_SCR_X, 0x8F); // 右滚界
        assert!(move_samus_right(&mut m));
        assert_eq!(m.scroll_x(), 0x41, "ScrollX+1（摄像机跟随）");
        // asm `ScrollRight ; 07:E6D2` 首件：ScrollDir 由 2（左）翻成 3（右）时
        // `inc MapPosX`（方向翻转即右移一格图坐标）——与 ScrollX 是否为 0 无关。
        assert_eq!(m.read_ram(crate::ram_map::MAP_POS_X), 4, "转向右：inc MapPosX（E6D4+）");
        assert_eq!(m.read_ram(crate::ram_map::SAMUS_SCR_X), 0x8F, "屏内 x 不动（滚动代替）");
        assert_eq!(m.read_ram(0x030E), 0x81, "房间 x+1");
    }

    /// MoveSamusLeft 滚动跟随：SamusScrX<$71⇒ScrollLeft（ScrollX−1/MapPosX−1）。
    #[test]
    fn move_samus_left_scrolls_camera_at_threshold() {
        let mut m = walkable_room();
        m.write_ram(0x030E, 0x80); // x−rx=0x78 &7=0⇒门检
                                   // 【2026-11-19 更正】同上：`ScrollX=0x40` 房内中段，避开 `ScrollX==0` 的
                                   // `GetRoomNum`/`MapPosX` 迁移径（那是邻房装载径，不是本用例的被测面）。
        m.set_scroll_x(0x40);
        m.write_ram(crate::ram_map::SAMUS_SCR_X, 0x70); // 左滚界（<$71）
        assert!(move_samus_left(&mut m));
        assert_eq!(m.scroll_x(), 0x3F, "ScrollX−1（摄像机跟随）");
        assert_eq!(m.read_ram(crate::ram_map::SAMUS_SCR_X), 0x70, "屏内 x 不动（滚动代替）");
        assert_eq!(m.read_ram(0x030E), 0x7F, "房间 x−1");
    }

    /// 【复核 P3-1：补回被挪走的覆盖】`ScrollX` 回绕径（asm `ScrollRight` 的
    /// `inc ScrollX / bne Lx184 / jsr ToggleNameTable`）：`ScrollX=0xFF → 0x00` 时必须
    /// 翻名表位（`$00FF ^= $03`），且仍走 `CheckUpdateNameTable`（列流送）。旧用例把起点
    /// 挪到 `ScrollX=0x40` 后这条径在本文件没有断言了。
    #[test]
    fn scroll_right_wraps_scroll_x_and_toggles_name_table() {
        let mut m = walkable_room();
        m.samus().set_x(0x80);
        m.set_scroll_x(0xFF);
        m.write_ram(crate::ram_map::SAMUS_SCR_X, 0x8F); // 右滚界 ⇒ 走 ScrollRight
        let before = m.read_ram(crate::ram_map::PPUCTRL_ZP);
        assert!(move_samus_right(&mut m));
        assert_eq!(m.scroll_x(), 0x00, "ScrollX 回绕 FF→00");
        assert_eq!(
            m.read_ram(crate::ram_map::PPUCTRL_ZP),
            before ^ 0x03,
            "回绕翻名表位（ToggleNameTable: $00FF ^= $03）"
        );
    }

    /// 界内（ScrX<$8F）：屏内 x+1 不滚（asm `bcc Lx183/inc SamusScrX`）。
    #[test]
    fn move_samus_right_inside_threshold_moves_screen_x() {
        let mut m = walkable_room();
        m.write_ram(0x030E, 0x80);
        m.write_ram(crate::ram_map::SAMUS_SCR_X, 0x8E); // 界内
        assert!(move_samus_right(&mut m));
        assert_eq!(m.scroll_x(), 0, "不滚");
        assert_eq!(m.read_ram(crate::ram_map::SAMUS_SCR_X), 0x8F, "屏内 x+1");
    }

    /// SamusMoveHorizontally：Δ=2 右移=两像素环（x+2/ScrX+2）+SamusScrX 初赋（E31D）。
    #[test]
    fn samus_move_horizontally_two_pixel_loop() {
        let mut m = walkable_room();
        m.write_ram(0x030E, 0x80);
        m.set_scroll_x(0x10);
        samus_move_horizontally(&mut m, 2);
        assert_eq!(m.read_ram(0x030E), 0x82, "x+2（逐像素环）");
        assert_eq!(m.read_ram(crate::ram_map::SAMUS_SCR_X), 0x72, "ScrX=x−ScrollX+2");
    }

    /// SamusMoveHorizontally：Δ=负（补码）左移+x 环绕 00⇒ToggleSamusHi（9 位翻）。
    #[test]
    fn samus_move_horizontally_left_wraps_hi_bit() {
        let mut m = walkable_room();
        m.write_ram(0x030E, 0x00); // x=0（dec 前判——E650）
        m.write_ram(crate::ram_map::SAMUS_SCR_X, 0x90); // 界内（≥$71 不滚）
        samus_move_horizontally(&mut m, 0xFE); // Δ=−2
        assert_eq!(m.read_ram(0x030E), 0xFE, "x−2（环绕）");
        assert_eq!(m.read_ram(crate::ram_map::SAMUS_HI), 1, "ToggleSamusHi（环绕翻名表位）");
    }

    /// 【morphball 轨迹根修·顶头反应（morphball-trajectory-root.md §2）】受阻上行=asm
    /// E2C6-E2CB `sec/ror Samus.speedY/ror SamusSpeedSubPixelY`（半速+MSB 反向）——
    /// **非清零**（清零=落地面径 @landingNoBounce E30E-314 另属）。emu f1264/1266/1268
    /// 三写逐位实录：(FE,40)→(FF,20)、(FF,50)→(FF,A8)、(FF,D8)→(FF,EC)。旧形
    /// stop_vert_movement 清零（goal-r15 R1 deferred 缺口——本测收口）⇒morphball
    /// f1264 弧线→f1271 提前落地→f1272 max=$18 提前翻→横漂相位连锁分叉。
    #[test]
    #[rustfmt::skip]
    fn up_block_applies_ror_bounce_not_clear() {
        let mut m = Manager::default(); // 全零房=全固实（上方块必挡）
        m.write_ram(0x030D, 0x48); // y
        m.write_ram(crate::ram_map::SAMUS_RADIUS_Y, 0x10); // (y−ry)&7=0x38&7=0 门帧
        m.write_ram(crate::ram_map::SAMUS_RADIUS_X, 0x08); // rx≠0（rx=0 asm 跳检）
        m.write_ram(SAMUS_SPEED_Y_I, 0xFE);
        m.write_ram(SAMUS_SPEED_Y_F, 0x28); // +重力 0x18 ⇒反应前 (FE,40)（emu f1264 同态）
        m.write_ram(crate::ram_map::SAMUS_ACCEL_Y, 0x18);
        lava_and_move_check(&mut m);
        assert_eq!(m.read_ram(SAMUS_SPEED_Y_I), 0xFF,
                   "ror int：sec→(FE>>1)|0x80=FF（emu f1264 逐位）");
        assert_eq!(m.read_ram(SAMUS_SPEED_Y_F), 0x20,
                   "ror sub：(40>>1)|进位0=20（emu f1264 逐位）");
        assert_eq!(m.read_ram(crate::ram_map::SAMUS_ACCEL_Y), 0x18,
                   "受阻上行不清重力（清零属落地面径 @landingNoBounce）");
    }

    /// 【守门】受阻下行（落地）仍=StopVertMovement+AccelY←0——防 ror 修过应用到落地面径。
    #[test]
    #[rustfmt::skip]
    fn down_block_still_lands_and_clears_gravity() {
        let mut m = Manager::default();
        m.write_ram(0x030D, 0x48);
        m.write_ram(crate::ram_map::SAMUS_RADIUS_Y, 0x10); // (y+ry)&7=0x58&7=0 门帧
        m.write_ram(crate::ram_map::SAMUS_RADIUS_X, 0x08); // rx≠0（rx=0 asm 跳检）
        m.write_ram(SAMUS_SPEED_Y_I, 0x02); // 下行
        m.write_ram(SAMUS_SPEED_Y_F, 0x00);
        m.write_ram(crate::ram_map::SAMUS_ACCEL_Y, 0x1A);
        lava_and_move_check(&mut m);
        assert_eq!(m.read_ram(SAMUS_SPEED_Y_I), 0, "落地=StopVertMovement 清速");
        assert_eq!(m.read_ram(SAMUS_SPEED_Y_F), 0);
        assert_eq!(m.read_ram(crate::ram_map::SAMUS_ACCEL_Y), 0,
                   "落地清重力（@landingNoBounce sty SamusAccelY）");
    }
}

// ===== 1:1 Rust 改写·批产·块 6：physics 面语义命名（去地址名（公式形（零字面特值）））=====
// refs 锚（engine/mod.rs 注内 bank:addr）：$F2D5（:611）/$F332（:630）/$F340（:636）。

/// OR 对写（旧 check_enemy_collision（$F2D5）：$0404[x] |= A ／ $0404[y] |= $10）。
pub fn or_motion_flags_pair(x: u8, y: u8, a_in: u8, v10: u8, v0404_x: u8, v0404_y: u8) -> Vec<(u16, u8)> {
    vec![(0x0404 + x as u16, v0404_x | a_in), (0x0404 + y as u16, v0404_y | v10)]
}

/// 三 asl+尾跳（旧 get_enemy_hit_flags（$F332）：A←$10<<3（三 asl 回绕）→jmp $C2C6（Adiv8））。
pub fn shift3_and_dispatch(v10: u8) -> (u8, u16) {
    ((v10 << 3) as u8, 0xC2C6)
}

/// 低 2 位翻转（旧 check_enemy_collision_ext（$F340）：$10 eor #$03）。
pub fn flip_low2_bits(v10: u8) -> u8 {
    v10 ^ 0x03
}

// ===== 横向列流（TDD（测试先行（实现后补）））=====

#[cfg(test)]
mod tests_column_streaming {
    //! 判径（docs/findings/scroll-column-streaming.md）：end_of_room 补 $4A←ScrollDir
    //! （根因修）；列流（30 行（dst=NT($20/$2C)+idx+row*32））左行实文可检；
    //! 防重判（dir≠$4A⇒跳）。
    use super::*;
    use crate::state::Manager; // G11 取型径（经 crate::state）

    fn walk_mem() -> Manager {
        let mut m = Manager::default();
        m.set_scroll_dir(2); // 左滚
        m.write_ram(0x00FF, 0); // PPUCTRL（GetNT=(0^2)&1=0⇒NT0）
        m.set_scroll_x(0x07); // 左阈（&7==7）
        m.write_ram(0x005A, 0xFF); // RoomNumber=idle（真实左行态（非载房任务））
                                   // RoomRAM 面（NT0 源=$6000+idx+row*32——预置可检图案）
        for row in 0..30u16 {
            m.write_wram(0x6000 + (0x07 >> 3) + row * 32, 0xA0 + row as u8);
        }
        m
    }

    /// 【根因修】end_of_room⇒$4A←ScrollDir+$5A←$F0（asm $EAF4 双写面）。
    #[test]
    fn end_of_room_sets_temp_scroll_dir() {
        let mut m = Manager::default();
        m.set_scroll_dir(2);
        crate::world::room_draw::end_of_room(&mut m);
        assert_eq!(m.read_ram(0x005A), 0xF0, "RoomNumber←$F0");
        assert_eq!(m.read_ram(0x004A), 2, "TempScrollDir←ScrollDir（根因修）");
    }

    /// 【列流实文】左阈（ScrollX&7==7）⇒30 行列写（render.nametable（NT0 列 idx=0）
    /// 实文可检（0xA0+row））；防重判（$4A≠dir⇒跳（列不动））。
    #[test]
    fn left_walk_column_streams() {
        let mut m = walk_mem();
        m.write_ram(0x004A, 2); // TempScrollDir=ScrollDir（防重判过）
        crate::world::camera::scroll::check_update_name_table(&mut m);
        // render 面断言（write_io→RenderState.nametable（列 idx=0（NT0）））
        assert_eq!(m.render.nametable[0], 0xA0, "首行列实文（row0）");
        assert_eq!(m.render.nametable[29 * 32], 0xA0 + 29, "末行列实文（row29）");
        // 防重判：$4A=3（≠dir）⇒跳（列不动）
        let mut m2 = walk_mem();
        m2.write_ram(0x004A, 3);
        crate::world::camera::scroll::check_update_name_table(&mut m2);
        // CIRAM 初值 $FF——跳径不写 ⇒ 保持 FF（旧断言 0 系初值 0 的巧合）
        assert_eq!(m2.render.nametable[0], 0xFF, "防重判跳（列不动）");
    }
}

// ===== 垂向 x 全距检（TDD（台缘嵌砖根因锚））=====

#[cfg(test)]
mod tests_vertical_span {
    //! 判径（asm CheckMoveVertical（$E7BD（LE7E6 全径）））：垂向检=x−radiusX 起
    //! **x 全距走环**（余块+1（步 8））——旧形单点（x 中心）⇒台缘（心过空/缘叠砖）漏检
    //! ⇒沉入台面下（用户①嵌砖）。
    use super::*;
    use crate::state::Manager;

    /// 【实锤①】心在空（y+ry 处 walkable）缘在砖（x+rx 侧 solid）⇒检出碰撞（false）。
    #[test]
    fn edge_overlap_detected() {
        let mut m = Manager::default();
        m.write_ram(0x030D, 0x50); // y
        m.write_ram(0x0301, 8); // radiusY
        m.write_ram(0x030E, 0x3C); // x（心）
        m.write_ram(crate::ram_map::SAMUS_RADIUS_X, 12); // radiusX（缘伸 12px）
        m.write_ram(crate::ram_map::SAMUS_HI, 0);
        // 全域 walkable（$A0）——心/缘皆空
        for i in 0..0x400u16 {
            m.write_wram(0x6000 + i, 0xA0);
        }
        assert!(object_check_move_vertical(&mut m), "全空⇒放行");
        // 0x40 块砖（solid=0x40）——心（0x38 块）仍空（单点旧形漏（走环检出））
        // asm 覆域=左界起 3 块（0x30/0x38/0x40（rx=12（界齐不含次块）））
        let col_tile_x = 0x41u16 >> 3; // 0x40 块=8
        let base = ((0x58u16 & 0xF8) << 2) | col_tile_x;
        m.write_wram(0x6000 + base, 0x40); // 侧砖
        assert!(
            !object_check_move_vertical(&mut m),
            "侧块砖⇒碰撞（单点旧形漏（嵌砖根因））"
        );
    }
}

// ===== 上行 x 全距检（TDD（问题 B（跳不上去根因锚）））=====

#[cfg(test)]
mod tests_up_span {
    //! 判径（asm CheckMoveVertical（$E7BD）x 全距走环（①同族上行臂））：心块空/
    //! 侧顶砖⇒检出（单点旧形漏）。
    use super::*;
    use crate::state::Manager;

    /// 侧列顶砖⇒碰撞（上跳受阻（单点漏（跳不上去根因）））。
    #[test]
    fn up_edge_overlap_detected() {
        let mut m = Manager::default();
        m.write_ram(0x030D, 0x60); // y
        m.write_ram(crate::ram_map::SAMUS_RADIUS_Y, 8);
        m.write_ram(0x030E, 0x3C); // x
        m.write_ram(crate::ram_map::SAMUS_RADIUS_X, 12);
        m.write_ram(crate::ram_map::SAMUS_HI, 0);
        for i in 0..0x400u16 {
            m.write_wram(0x6000 + i, 0xA0);
        }
        assert!(object_check_move_up(&mut m), "全空⇒放行");
        // check_y=0x60-8-8=0x50；侧列砖（0x40 块（col x=0x41））
        let base = ((0x50u16 & 0xF8) << 2) | (0x41u16 >> 3);
        m.write_wram(0x6000 + base, 0x40);
        assert!(!object_check_move_up(&mut m), "侧顶砖⇒碰撞（跳不上去）");
    }
}

// ===== 块对齐闸锚测（TDD（6725M f1031 退球分歧根因锚））=====
#[cfg(test)]
mod tests_block_align_gate {
    //! asm 锚：`CheckMoveVertical ; 07:E7BD` 在取瓦环前有
    //! `lda Temp00_CollisionPointYMod8 / bne Lx202`（原注 "skip collision if object boundary
    //! is not at block boundary"）——**撞点 Y 不与 8px 块边界对齐 ⇒ Lx202: sec/rts = 无碰撞**。
    //! Temp00 由 `CalculateFirstBGCollisionPoint ; 07:E90F` 的 `jsr LE95F / and #$07 /
    //! sta Temp00_CollisionPointYMod8` 给出 = (y − DistToCenterY) & 7。
    //!
    //! 两条锚测复刻 6725M f1030 的球态退球几何（`SamusRoll ; 07:D0E1` → `ObjectCheckMoveUp
    //! ; 07:E7A2` → ObjectCheckMoveVertical ; 07:E7B5）：球 radiusY=8，退球前 `adc #$08`
    //! ⇒ radiusY=16 ⇒ ObjectCheckMoveUp 再 `adc #$08` ⇒ DistToCenterY=24 ⇒ 撞点 y−24。
    //! **注意**（2026-11-18 取证更正）：6725M 实况 f1030 的 y=$C8 ⇒ 撞点 176 **是对齐的**，
    //! 故 f1031 退球失败并非本闸所致；本闸是 asm `07:E7DE` 的独立保真修（未对齐语义）。
    use super::*;
    use crate::ram_map::{SAMUS_HI, SAMUS_RADIUS_X, SAMUS_RADIUS_Y, SAMUS_X, SAMUS_Y, SCROLL_DIR};
    use crate::state::Manager;

    /// 球态几何（radiusY=8+8、radiusX=4）在 y=0xCB 处：撞点 y−24=179（&7=3，非块对齐）
    /// ⇒ 即使 176 行整行为固实瓦，也**必须判"可站"**（asm Lx202 不取瓦）。
    /// 旧形（无此闸）会读到 176 行的固实瓦 ⇒ 误判顶头（与 f1031 无关，见模块头注）。
    fn ball_mem(y: u8) -> Manager {
        let mut m = Manager::default();
        // 176 行（含撞点 179）整行固实——未对齐时不该被读；对齐时必被读到
        for col in 0..32u16 {
            let idx = ((176u16 & 0xF8) << 2) | col;
            m.write_wram(0x6000 | idx, 0x00); // $00 = 地板砖（<0x80 固实）
        }
        m.write_ram(SAMUS_Y, y);
        m.write_ram(SAMUS_RADIUS_Y, 0x10); // 退球时的瞬态 radiusY（球 8 + asm adc #$08）
        m.write_ram(SAMUS_RADIUS_X, 4); // 球态 radiusX
        m.write_ram(SAMUS_X, 0x06); // 6725M f1030 实况 x
        m.write_ram(SAMUS_HI, 0);
        m.write_ram(SCROLL_DIR, 3); // 横滚房
        m
    }

    #[test]
    fn up_check_skipped_when_collision_point_not_block_aligned() {
        // y=0xCB(203) ⇒ 撞点 203−24=179 ⇒ 179&7=3 ⇒ 非块对齐 ⇒ asm 不判碰撞
        let mut m = ball_mem(0xCB);
        assert!(
            object_check_move_up(&mut m),
            "非块对齐撞点（179&7=3）⇒ asm Lx202 sec/rts 无碰撞 ⇒ 必须判可站"
        );
    }

    #[test]
    fn up_check_reports_solid_when_collision_point_block_aligned() {
        // y=0xC8(200) ⇒ 撞点 200−24=176 ⇒ 176&7=0 ⇒ 块对齐 ⇒ 取瓦 ⇒ $00 固实 ⇒ 碰撞
        let mut m = ball_mem(0xC8);
        assert!(
            !object_check_move_up(&mut m),
            "块对齐撞点（176&7=0）且该行固实 ⇒ 必须判碰撞（留球）"
        );
    }

    /// 下行臂同闸：y+ry 非对齐 ⇒ 不判碰撞（asm 同一 LE7DE）。
    #[test]
    fn down_check_skipped_when_collision_point_not_block_aligned() {
        let mut m = Manager::default();
        for i in 0..0x400u16 {
            m.write_wram(0x6000 | i, 0xFF); // 全可走
        }
        // 192 行（对齐撞点行）与 184 行（未对齐撞点 191 所在行）都整行固实
        // ——未对齐时必须**不取瓦**（否则读到 184 行的固实 ⇒ 误判落地）
        for row in [184u16, 192u16] {
            for col in 0..32u16 {
                let idx = ((row & 0xF8) << 2) | col;
                m.write_wram(0x6000 | idx, 0x00);
            }
        }
        m.write_ram(SAMUS_RADIUS_Y, 0x0F);
        m.write_ram(SAMUS_RADIUS_X, 8);
        m.write_ram(SAMUS_X, 0x80);
        m.write_ram(SAMUS_HI, 0);
        m.write_ram(SCROLL_DIR, 3);
        m.write_ram(SAMUS_Y, 177); // y+ry=192 ⇒ 对齐 ⇒ 阻挡
        assert!(!object_check_move_down(&mut m), "对齐撞点（192）撞地板 ⇒ 阻挡");
        m.write_ram(SAMUS_Y, 176); // y+ry=191 ⇒ &7=7 ⇒ 未对齐 ⇒ asm 不判
        assert!(
            object_check_move_down(&mut m),
            "非块对齐撞点（191&7=7）⇒ asm Lx202 无碰撞 ⇒ 必须判可走"
        );
    }
}

// ===== r14 走表单走锚（TDD——双调根修（dossier Q4/复核修订①））=====

#[cfg(test)]
mod tests_r14_single_walk {
    //! asm 语义锚：SetSamusData($CD6D)=**单走表**（首件 jsr DC8F+尾 jmp ObjDrawFrame
    //! （DE4A 纯绘））；AnimDrawObject($DE47)=走表+绘；ObjDrawFrame($DE4A)=纯绘。
    //! 旧形 set_samus_data 尾调 DE47 形+room/blink 显式走表+DE47=同帧 2×DC8F
    //! （AD 周期 4→2 别名（emu 4,3,2,1 vs rust 3,1,3,1 实测））——本组测=单走守恒锚。
    use super::*;
    use crate::state::Manager;

    fn anim_delay(m: &Manager) -> u8 {
        m.read_ram(0x0304)
    }

    /// set_samus_data=单走表：ad 4→3（旧双调形=4→2 ⇒ 本测红）。
    #[test]
    fn set_samus_data_walks_anim_once() {
        let mut m = Manager::default();
        m.regs.a = 4; // A=4（LCC6E stand 路 reload 值）
        m.write_ram(0x0304, 4); // animDelay
        set_samus_data(&mut m);
        assert_eq!(anim_delay(&m), 3, "单走：4→3（双调形=4→2——回退即红）");
    }

    /// obj_draw_frame=纯绘（DE4A 无走表）：ad 恒 4。
    #[test]
    fn obj_draw_frame_does_not_walk() {
        let mut m = Manager::default();
        m.write_ram(0x0304, 4);
        crate::render::oam::obj_draw_frame(&mut m, 0);
        assert_eq!(anim_delay(&m), 4, "DE4A 纯绘不走表");
    }

    /// anim_draw_object=单走表（DE47）：ad 4→3。
    #[test]
    fn anim_draw_object_walks_once() {
        let mut m = Manager::default();
        m.write_ram(0x0304, 4);
        crate::render::oam::anim_draw_object(&mut m, 0, 4);
        assert_eq!(anim_delay(&m), 3, "DE47 单走：4→3（双调形=4→2——回退即红）");
    }
}

// ===== H2 跳绘/闪烁 TDD 锚（r14 配套——i-frame blink + 淡入闪相位）=====

#[cfg(test)]
mod tests_h2_blink {
    //! asm 语义锚：CheckHealthStatus Lx009（:CE53-:CE64）=i-frame 闪烁——
    //! bombed（$77 bit7=1）+偶 FC（FC&1==0）⇒animDelay←0/animFrame←FrameNone($F7)；
    //! 奇 FC 或 非 bombed ⇒不写 $F7（跳绘相位=偶帧隐/奇帧显）。
    //! ObjDrawFrame（:DE4A）：animFrame==$F7⇒jmp ClearObjectCntrl（跳绘）。
    use super::*;
    use crate::state::Manager;

    fn setup_iframe_bomb(m: &mut Manager, fc: u8) {
        m.write_ram(0x002D, fc); // FrameCount
        m.write_ram(crate::ram_map::SAMUS_INVINCIBLE_DELAY, 0x20); // i-frames active
        m.write_ram(crate::ram_map::SAMUS_KNOCKBACK_IS_BOMB77, 0x80); // bombed (bit7=1)
        m.write_ram(crate::ram_map::SAMUS_KNOCKBACK_DIR, 0xFF); // no push
        m.write_ram(0x0303, 0x07); // animFrame (valid frame before blink)
    }

    /// bombed + 偶 FC ⇒ animFrame←$F7 + animDelay←0（i-frame 闪烁——跳绘）。
    #[test]
    fn iframe_blink_even_fc_writes_framenone() {
        let mut m = Manager::default();
        setup_iframe_bomb(&mut m, 0x40); // FC=64 (even)
        check_health_status(&mut m);
        assert_eq!(m.read_ram(0x0303), 0xF7, "偶 FC+bombed⇒animFrame←FrameNone($F7)");
        assert_eq!(m.read_ram(0x0304), 0, "偶 FC+bombed⇒animDelay←0");
    }

    /// bombed + 奇 FC ⇒ animFrame 不写 $F7（跳绘相位——奇帧显）。
    #[test]
    fn iframe_blink_odd_fc_no_framenone() {
        let mut m = Manager::default();
        setup_iframe_bomb(&mut m, 0x41); // FC=65 (odd)
        check_health_status(&mut m);
        assert_ne!(m.read_ram(0x0303), 0xF7, "奇 FC⇒不写 FrameNone（显）");
    }

    /// 非 bombed（$77 bit7=0）⇒ 不闪（无论 FC 奇偶）。
    #[test]
    fn iframe_blink_not_bombed_no_blink() {
        let mut m = Manager::default();
        setup_iframe_bomb(&mut m, 0x40); // even FC
        m.write_ram(crate::ram_map::SAMUS_KNOCKBACK_IS_BOMB77, 0x00); // hurt (not bombed)
        check_health_status(&mut m);
        assert_ne!(m.read_ram(0x0303), 0xF7, "非 bombed⇒不闪");
    }

    /// 无 i-frame（InvDelay=0）⇒ 不闪（闪烁仅在 i-frame 窗内）。
    #[test]
    fn no_iframe_no_blink() {
        let mut m = Manager::default();
        setup_iframe_bomb(&mut m, 0x40);
        m.write_ram(crate::ram_map::SAMUS_INVINCIBLE_DELAY, 0); // no i-frames
        check_health_status(&mut m);
        assert_ne!(m.read_ram(0x0303), 0xF7, "无 i-frame⇒不闪");
    }
}

#[cfg(test)]
mod tests_lava_damage {
    use super::*;
    use crate::ram_map;

    fn mem_in_lava(fc: u8, gear: u8) -> Manager {
        let mut m = Manager::default();
        m.set_frame_count(fc);
        m.write_ram(ram_map::SAMUS_GEAR, gear);
        m.samus().set_status_byte(0); // sa_Stand（非 Dead 门内）
        m.write_ram(0x0106, 0x99); // Health 低字节（BCD）
        m.write_ram(0x0107, 0x02); // Health 高字节（BCD）
        m
    }

    /// asm `$E27C-$E297`：入岩浆的固定副作用（不推/清伤害/闪 50 帧/4 帧跳 SFX）。
    #[test]
    fn entering_lava_sets_fixed_side_effects() {
        let mut m = mem_in_lava(0x00, 0x00);
        m.samus().apply_lava_state(true);
        assert_eq!(m.read_ram(ram_map::SAMUS_KNOCKBACK_DIR), 0xFF, "岩浆=不推");
        assert_eq!(m.read_ram(ram_map::SAMUS_INVINCIBLE_DELAY), 0x32, "闪 50 帧");
        assert_eq!(m.read_ram(ram_map::SAMUS_IN_LAVA), 1, "SamusInLava←1");
        assert_eq!(
            m.read_ram(0x0681) & 0x02,
            0x02,
            "FrameCount&3==0 ⇒ SFXSQ1InitFlags|=$02（SFX_SamusJump）"
        );
    }

    /// asm `$E28D-$E2A4`：无 Varia 在 `(fc>>1)&3==0` 拍必伤 7 点（BCD）。
    #[test]
    fn lava_damage_without_varia_every_qualifying_beat() {
        let mut m = mem_in_lava(0x00, 0x00);
        m.samus().apply_lava_state(true);
        // $0299 - $0007（BCD） = $0292
        assert_eq!(m.read_ram(0x0106), 0x92);
        assert_eq!(m.read_ram(0x0107), 0x02);
    }

    /// 有 Varia：仅当 `lsr` 进位为 1（FrameCount 奇数）时才伤 ⇒ 8 帧一次。
    #[test]
    fn lava_damage_with_varia_only_on_carry_beat() {
        // fc=2：量化拍（(2>>1)&3==0）但 carry=0 ⇒ 不伤
        let mut even = mem_in_lava(0x02, 0x20);
        even.samus().apply_lava_state(true);
        assert_eq!(even.read_ram(0x0106), 0x99, "有 Varia + 偶数帧 ⇒ 该拍不伤");
        // fc=3：(3>>1)&3==1 ⇒ 不在伤害拍；用 fc=6 与 fc=7 对照同一量化拍
        let mut odd = mem_in_lava(0x07, 0x20); // (7>>1)&3==3 ⇒ 非伤害拍
        odd.samus().apply_lava_state(true);
        assert_eq!(odd.read_ram(0x0106), 0x99, "非伤害拍不伤");
        // 直接构造 carry=1 且量化拍成立：fc=0b1_0? 需 (fc>>1)&3==0 ⇒ fc∈{0,1}；carry=1 ⇒ fc=1
        let mut carry = mem_in_lava(0x01, 0x20);
        carry.samus().apply_lava_state(true);
        // 有 Varia ⇒ SubtractHealth 半伤（lsr），$07→$03 ⇒ $0299-$0003=$0296
        assert_eq!(carry.read_ram(0x0106), 0x96, "有 Varia + 奇数帧 ⇒ 半伤 3 点");
    }

    /// 非岩浆径：只清 `SamusInLava`，不动伤害/闪烁面（asm `ldy #$00/iny`）。
    #[test]
    fn not_in_lava_only_clears_flag() {
        let mut m = mem_in_lava(0x00, 0x00);
        m.write_ram(ram_map::SAMUS_IN_LAVA, 1);
        m.write_ram(ram_map::HEALTH_CHANGE, 0x22);
        m.samus().apply_lava_state(false);
        assert_eq!(m.read_ram(ram_map::SAMUS_IN_LAVA), 0);
        assert_eq!(m.read_ram(ram_map::HEALTH_CHANGE), 0x22, "非岩浆径不清伤害账");
    }
}

#[cfg(test)]
mod tests_ball_bounce {
    use super::*;
    use crate::ram_map;

    fn mem(speed_y: u8, sub_y: u8, status: u8) -> Manager {
        let mut m = Manager::default();
        m.samus().set_status_byte(status);
        m.write_ram(SAMUS_SPEED_Y_I, speed_y);
        m.write_ram(SAMUS_SPEED_Y_F, sub_y);
        m
    }

    /// asm `$E2E6-$E309`：球体落地 ⇒ 竖速减半后取负、子像素 `ror` 后取负（带借位）。
    /// 数值取自 100% 录像 f984 实测（speedY=2/subY=78 ⇒ 254/217）。
    #[test]
    fn ball_landing_halves_and_negates() {
        let mut m = mem(0x02, 0x4E, 3); // speedY=2, subY=78
        assert!(m.samus().ball_bounce_after_landing(), "球体落地必走反弹径");
        assert_eq!(m.read_ram(SAMUS_SPEED_Y_I), 0xFE, "0-1-借位1=254（emu 实测 254）");
        assert_eq!(m.read_ram(SAMUS_SPEED_Y_F), 0xD9, "0-39=217");
    }

    /// `lsr` 恰为 0（speedY∈{0,1}）⇒ `beq @landingNoBounce`：交给调用方清零。
    #[test]
    fn slow_ball_does_not_bounce() {
        let mut m = mem(0x01, 0x40, 3);
        assert!(!m.samus().ball_bounce_after_landing(), "half==0 ⇒ 落地清零径");
        assert_eq!(m.read_ram(SAMUS_SPEED_Y_I), 0x00, "lsr 仍原址写 0");
    }

    /// 非球形态（站立/跑动）⇒ `bne @landingNoBall`：不走反弹。
    #[test]
    fn standing_landing_does_not_bounce() {
        let mut m = mem(0x02, 0x4E, 0);
        assert!(!m.samus().ball_bounce_after_landing());
        assert_eq!(m.read_ram(SAMUS_SPEED_Y_I), 0x02, "非球体不动竖速");
    }
}

#[cfg(test)]
mod tests_lava_gate {
    use super::*;
    use crate::ram_map;

    /// asm `$E269-$E274`：`sa_Elevator`(9) 跳过死亡门；`sa_Dead`(7)/`sa_Dead2`(8) 直接 rts。
    #[test]
    fn elevator_and_dead_status_gate() {
        // sa_Dead ⇒ lava_and_move_check 立即返回（不动 SamusInLava/伤害）
        let mut dead = Manager::default();
        dead.samus().set_status_byte(7);
        dead.set_scroll_dir(0x02);
        dead.write_ram(0x030D, 0xE0);
        dead.write_ram(ram_map::SAMUS_IN_LAVA, 0x7F);
        lava_and_move_check(&mut dead);
        assert_eq!(dead.read_ram(ram_map::SAMUS_IN_LAVA), 0x7F, "死人不出岩浆账");
        // sa_Elevator(9)：asm 跳过死亡门 ⇒ 继续走（此处置于非岩浆区 ⇒ 清 0）
        let mut elev = Manager::default();
        elev.samus().set_status_byte(9);
        elev.set_scroll_dir(0x02);
        elev.write_ram(0x030D, 0x20);
        elev.write_ram(ram_map::SAMUS_IN_LAVA, 0x7F);
        lava_and_move_check(&mut elev);
        assert_eq!(elev.read_ram(ram_map::SAMUS_IN_LAVA), 0, "电梯态不被当死人挡掉");
    }
}

/// 【f673 载房超帧卡（2026-11-19）】载房窗挂起像素的**兑现点**：迭代门队列排空那一拍
/// （`Engine::end_of_tick_gate` 的 `iter_gates.is_empty()` 分支）落 1 px。
///
/// **证据分级**：①顺序事实（像素写在 `jsr ScrollLeft` 之后）= **A 级**（asm 行 + ROM 字节，
/// 见下）；②「兑现点 = 迭代门队列排空那一拍」= **B 级模型推断**——asm 只给顺序，没给
/// 「窗末是第几拍」；本模型是从既有掉帧模型推出来的：`scroll.rs` 的 `dropped =
/// (LOAD_BASE_CYCLES + work_cycles) / FRAME_CYCLES` 把工作量折成 N 个 `iter_gates`，队列
/// 一拍排 1 项 ⇒ 「吃 N 拍 ⇒ 第 N 拍落 1 px」。**该 `dropped` 公式本次未改**，所以延迟是
/// 从既有模型落出来的，不是为凑 f676 调的（复核 2026-11-19 认可这点，但要求标注分级）。
///
/// asm 依据（A 级）：`MoveSamusLeft ; 07:E626`（`prg7_engine.asm:7864`）`:7884 jsr
/// ScrollLeft` → `CheckUpdateNameTable ; 07:E54A`（`:7702`，**首条指令 `jsr SetupRoom`**）
/// → `SetupRoom/UpdateNameTable` 跑过帧边界；像素写点 `Lx180: ; 07:E65E`（`:7895-7896
/// dec Samus.x`）严格在其后 ⇒ 载房窗吞帧时该写必然落到**装载窗结束那一帧**。逐帧探针
/// 实录：emu f673 进例程但 DECx=0（像素不落地）、f674/f675 纯 lag、f676 DECx=1 落地。
/// Rust 旧形把 `setup_room` 当同步调用、当帧 `set_x(x∓1)`，只用 `iter_bogged` 跳后续
/// 迭代 ⇒ 1 px 提前 3 帧生效。
pub fn apply_deferred_horz_px(mem: &mut Manager) {
    // **不变量**（复核 P2-1 要求）：兑现只许发生在迭代门队列**排空**那一拍。队列非空 =
    // 装载窗还没走完，asm 也还没执行到 `07:E65E`/`07:E692`。
    debug_assert!(
        mem.iter_gates.is_empty(),
        "兑现点必须在迭代门队列排空那一拍（队列非空=装载窗未走完）"
    );
    let d = mem.samus().take_deferred_horz_px();
    if d != 0 {
        let x = mem.samus().x();
        mem.samus().set_x(x.wrapping_add(d as u8));
    }
}

/// 【f673 卡】载房窗吞帧时把像素写挂起（asm 尚未走到 E65E/E692）。返回 `true`=已挂起，
/// 调用方**不得**再执行 `set_x`。`right`：`false`=左移（E65E）、`true`=右移（E692）。
fn defer_if_load_consumed(mem: &mut Manager, right: bool) -> bool {
    if !mem.samus().load_consumed_frame() {
        return false;
    }
    // **不清标位**：asm 的 `MoveSamusLeft/Right` 是**逐像素循环**（`physics.rs` 的
    // `samus_move_horizontally` 对每 1 px 调一次本函数），而装载窗把整个循环一起冻住
    // ⇒ 窗内**每一个**像素都要挂起、窗末一起落，不是一个窗只挂 1 px。
    // 清标位的唯一位置 = 装载窗排空那一拍（`engine.rs::end_of_tick_gate`）。
    // （复核 2026-11-19 P1-A：旧形在第一次就清标 ⇒ `delta>=2` 时第 2..n px 当拍落地。）
    mem.samus().add_deferred_horz_px(if right { 1 } else { -1 });
    true
}

/// 【f673 载房超帧卡 TDD（2026-11-19）】修前必红/修后必绿：
/// `room_load_frame_defers_pixel` 断言载房窗当帧**不落**像素（emu f673 x=0x70）。
#[cfg(test)]
mod tests_room_load_defer {
    use super::*;
    use crate::frame::Manager;

    fn load_frame_manager() -> Manager {
        let mut m = Manager::default();
        // typed 面直设（`no-raw-addr` 门：本文件的具名常量引用只减不增——视图已存在
        // 就不许再走 `ram_map::*` 兼容面）。
        m.camera().set_dir(crate::world::camera::dir::LEFT); // 左滚
        m.camera().set_scroll_x(0x01); // ≠0 ⇒ 不触 GetRoomNum（免房间表依赖）
        m.set_room_number(0x08); // emu f673 实录（邻房装载任务未竟）
        m.samus().set_radius_x(0x04); // (x-rx)&7=4 ⇒ 8px 门不取
        m.samus().set_x(0x70);
        m.samus().set_scr_x(0x70); // ScrX<$71 ⇒ 走 ScrollLeft 径
        m
    }

    #[test]
    fn room_load_frame_defers_pixel() {
        let mut m = load_frame_manager();
        samus_move_horizontally(&mut m, 0xFF); // 左 1 px
        assert_eq!(
            m.samus().x(),
            0x70,
            "载房超帧：07:E65E 的 dec 须推迟到装载窗末（emu f673 x=0x70 DECx=0）"
        );
        assert_eq!(m.samus().deferred_horz_px(), -1, "待兑像素挂起（−1=左移 1 px）");
    }

    /// **累计（可达路径）**（复核 P1-A）：`samus_move_horizontally(delta=-2)` 是逐像素循环
    /// ⇒ 窗内两 px 都要挂起、窗末一起落 2 px。旧形（第一次就清标位）第 2 px 当拍落地。
    #[test]
    fn multi_pixel_move_defers_every_pixel_then_lands_all() {
        let mut m = load_frame_manager();
        samus_move_horizontally(&mut m, 0xFE); // −2 px，同一调用循环两次
        assert_eq!(m.samus().x(), 0x70, "两 px 都没当拍落地");
        assert_eq!(m.samus().deferred_horz_px(), -2, "累计 −2");
        m.iter_gates.clear(); // 装载窗走完（真实场景=门队列一拍排 1 项）
        apply_deferred_horz_px(&mut m);
        assert_eq!(m.samus().x(), 0x6E, "窗末一次落 2 px");
    }

    /// **判别测（对旧形必红）**：`delta=-3` 时三 px 全挂起。复核实测（/tmp 副本回填
    /// `6972bef0` 的旧形）只有 ≥3 px 才红——因为窗内每像素循环仍会走
    /// `check_update_name_table`、`is_load` 为真时会把标位重新置起，旧形在 −2 时恰好「看起来对」。
    /// 这条测把真实阈值钉住，别再写「≥2 就必红」。
    #[test]
    fn three_pixel_move_defers_three_pixels() {
        let mut m = load_frame_manager();
        samus_move_horizontally(&mut m, 0xFD); // −3 px
        assert_eq!(m.samus().x(), 0x70, "三 px 都没当拍落地");
        assert_eq!(m.samus().deferred_horz_px(), -3, "累计 −3");
        m.iter_gates.clear();
        apply_deferred_horz_px(&mut m);
        assert_eq!(m.samus().x(), 0x6D, "窗末一次落 3 px");
    }

    /// **跨拍累计**：装载窗跨多拍（每拍都在窗内）时，每拍写 1 px 也要累计，不许互相覆盖。
    #[test]
    fn defers_across_ticks_accumulate_within_one_window() {
        let mut m = load_frame_manager();
        for _ in 0..2 {
            m.samus().set_load_consumed_frame(true); // 窗仍是开的（真实场景=同一 window）
            samus_move_horizontally(&mut m, 0xFF);
        }
        assert_eq!(m.samus().deferred_horz_px(), -2);
        m.iter_gates.clear();
        apply_deferred_horz_px(&mut m);
        assert_eq!(m.samus().x(), 0x6E);
    }

    /// **不变量守护**（复核 P2-D）：`apply_deferred_horz_px` 的 `debug_assert!` 只在
    /// debug 构建存在 ⇒ 本测也只在 debug 有效（`#[cfg(debug_assertions)]` 标注，避免
    /// `cargo test --release` 假红）。release 下真正的防护是结构约束：`apply` 的唯一
    /// 调用点就在 `engine.rs::end_of_tick_gate` 的 `iter_gates.is_empty()` 分支里。
    #[test]
    #[cfg(debug_assertions)]
    #[should_panic(expected = "门队列排空")]
    fn deferred_pixel_refuses_to_land_inside_iteration_window() {
        let mut m = load_frame_manager();
        samus_move_horizontally(&mut m, 0xFF);
        m.iter_bogged(2); // 仍有 2 拍没走完
        apply_deferred_horz_px(&mut m);
    }

    #[test]
    fn deferred_pixel_lands_at_completion() {
        let mut m = load_frame_manager();
        samus_move_horizontally(&mut m, 0xFF);
        // **「窗内不许提前落」的判别断言**（复核 P3-1）：删掉 defer 的变异会让 x 当拍就变
        // 0x6F，这条断言因此必红；没有它就只剩「窗末 x==0x6F」，无法区分当拍落与窗末落。
        assert_eq!(m.samus().x(), 0x70, "装载窗内不许提前落地");
        m.iter_gates.clear(); // 装载窗走完（真实场景=门队列一拍排 1 项）
        apply_deferred_horz_px(&mut m); // 门队列排空那一拍的兑现点
        assert_eq!(m.samus().x(), 0x6F, "装载窗末落 1 px（emu f676）");
        assert_eq!(m.samus().deferred_horz_px(), 0, "只兑一次（累计清空）");
    }
}

#[cfg(test)]
mod tests_samus_tile_collision {
    use super::*;

    /// 直接落瓦：`collision_point_samus` 的地址式 `idx=((y&0xF8)<<2)|(x>>3)`、
    /// 页选位 `hi&1`（`$6000|$0400`）。
    fn put_tile(m: &mut Manager, y: u8, x: u8, hi: u8, tile: u8) {
        let idx = (((y & 0xF8) as u16) << 2) | ((x >> 3) as u16);
        let page = if hi & 1 != 0 { 0x0400u16 } else { 0x0000 };
        m.write_wram(0x6000 | page | (idx & 0x3FF), tile);
    }

    /// **复核 F1 回归**：Samus 的真实查撞径把可炸瓦 `$80-$9F` 当固实（旧形 `tile >= $80`
    /// 当可走 ⇒ 穿可炸瓦）。asm：`IsBlastTile ; 07:E9BE` 非弹径 `beq @RTS`，CF 仍来自
    /// `cmp #$A0` ⇒ 碰撞。
    #[test]
    fn samus_blocks_blastable_tiles() {
        let mut m = Manager::default();
        for t in [0x80u8, 0x82, 0x9F] {
            put_tile(&mut m, 0x50, 0x40, 0, t);
            assert!(
                !collision_point_samus(&mut m, 0x50, 0x40, 0),
                "${t:02X} 可炸瓦应阻挡 Samus（旧形会放行）"
            );
        }
    }

    /// `>=$A0` 可走，且 `$A0/$A1` 仍写 `SamusDoorData`（asm `IsWalkableTile ; 07:E7FB` 副作用）。
    #[test]
    fn samus_walks_walkable_and_records_door() {
        let mut m = Manager::default();
        put_tile(&mut m, 0x50, 0x40, 0, 0xC0);
        assert!(collision_point_samus(&mut m, 0x50, 0x40, 0));
        assert_eq!(m.read_ram(crate::ram_map::SAMUS_DOOR_DATA), 0, "普通可走瓦清 0");

        put_tile(&mut m, 0x50, 0x40, 0, 0xA0);
        assert!(collision_point_samus(&mut m, 0x50, 0x40, 0));
        assert_eq!(m.read_ram(crate::ram_map::SAMUS_DOOR_DATA), 1, "竖滚门 = 1");

        put_tile(&mut m, 0x50, 0x40, 0, 0xA1);
        assert!(collision_point_samus(&mut m, 0x50, 0x40, 0));
        assert_eq!(m.read_ram(crate::ram_map::SAMUS_DOOR_DATA), 2, "横滚门 = 2");
    }

    /// **消费路径级（复核 N3）**：走 `object_check_move_down` 外壳（Samus 真实下落判），
    /// 在 `y + radiusY` 所在行放可炸瓦 `$82` ⇒ 必须判"受阻"。
    /// 这层外壳能抓到"判据被绕过/被改错"的回归，而直接调 `collision_point_samus` 抓不到。
    #[test]
    fn object_check_move_down_is_blocked_by_blastable_tile() {
        let mut m = Manager::default();
        // 半径面显式给值（默认 Manager 里为 0 ⇒ `radiusX==0` 会让整件直接 sec/rts）。
        m.samus().set_radius_x(0x05);
        m.samus().set_radius_y(0x08);
        let ry = m.samus().radius_y();
        // 判点 = y + radiusY，且**必须 8 像素对齐**（asm `lda Temp00_CollisionPointYMod8 /
        // bne Lx202` ⇒ 未对齐直接 sec/rts=无碰撞）——取满足对齐的 y。
        let mut y = 0x40u8;
        while y.wrapping_add(ry) & 0x07 != 0 {
            y = y.wrapping_add(1);
        }
        m.samus().set_y(y);
        m.samus().set_x(0x40);
        let probe_y = y.wrapping_add(ry);
        // 整行预置可走瓦（未写过的 RoomRAM=0 ⇒ 会被判固实，污染对照）。
        for col in 0..32u16 {
            let idx = (((probe_y & 0xF8) as u16) << 2) | col;
            m.write_wram(0x6000 | (idx & 0x3FF), 0xC0);
        }
        put_tile(&mut m, probe_y, 0x40, 0, 0x82);
        assert!(
            !object_check_move_down(&mut m),
            "$82 可炸瓦应让 Samus 下落判受阻（消费路径级）"
        );
        // 对照：换成可走瓦 `$C0` ⇒ 不阻。
        put_tile(&mut m, probe_y, 0x40, 0, 0xC0);
        assert!(object_check_move_down(&mut m), "$C0 可走瓦不应阻挡");
    }

    /// `$4E` 门/像瓦恒固实（`SamusProjectileHitDoorOrStatue` 非弹径 clc）。
    #[test]
    fn samus_blocks_door_tile() {
        let mut m = Manager::default();
        put_tile(&mut m, 0x50, 0x40, 0, 0x4E);
        assert!(!collision_point_samus(&mut m, 0x50, 0x40, 0));
    }
}

/// 对象位置快照（`StoreObjectPositionToTemp ; 07:E8BE` 的 typed 等价物）。
///
/// asm 原形把当前对象（对象槽 0 = Samus）的 `hi/y/x` 三个字节拷进零页
/// `Temp0B_PositionHi($0B)`/`Temp08_PositionY($08)`/`Temp09_PositionX($09)`，后续件
/// （如 `CalculateFirstBGCollisionPoint ; 07:E90F`）从零页读回。
///
/// **已知差异（spec 里也记）**：Rust 侧不物化这三个零页临时槽——临时槽不在 typed 面，
/// 且本件写点与所有读点之间没有别的件写它们，故以「一次取值快照」代替。读取时点与
/// asm 的 `jsr StoreObjectPositionToTemp` 完全一致（`ObjectCheckMoveVertical ; 07:E7B5`
/// 的首件），因此行为等价而零页字节面不出现这三个中间值。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ObjectPositionTemp {
    /// `Temp0B_PositionHi`（`$0B`）
    pub hi: u8,
    /// `Temp08_PositionY`（`$08`）
    pub y: u8,
    /// `Temp09_PositionX`（`$09`）
    pub x: u8,
}

/// `StoreObjectPositionToTemp ; 07:E8BE`：把对象槽 0（Samus）的位置三字节取成快照。
pub fn store_object_position_to_temp(mem: &mut Manager) -> ObjectPositionTemp {
    ObjectPositionTemp {
        hi: mem.samus().hi(),
        y: mem.samus().y(),
        x: mem.samus().x(),
    }
}

/// 【#104】跳跃高度回归：`SetSamusJump`(07:CFC3) 置 `speedY=$FC`、`SamusJumpDsplcmnt=0`、
/// `SamusAccelY=$18`（高跳 gear `$12`）；上升每帧 `VertAccelerate`(07:E37A) 用该 accel 积分，
/// `MoveSamusUp`(07:E49B) 逐像素 `inc SamusJumpDsplcmnt`。
///
/// **`$20`(32px) 不是顶点**：`SamusJump`(07:D002) 的 `cmp #$20` 只在 **JUMP 未按住** 时
/// 触发 `StopVertMovement`（"短跳"截断）；按住时一直升到速度归零 ⇒ 顶点由积分决定。
/// 用 `integrators::int_y`（证明级，2^32 穷举）逐帧积分得：**按住 81px/35 帧、高跳 108px/46 帧**，
/// 松开在第 9 帧（32px）截断。卡面「ROM ≈32px」是把这个截断阈值当成了顶点。
#[cfg(test)]
mod jump_apex_tests {
    use crate::samus::integrators::{int_y, IntYState};

    fn apex(accel: u8) -> (i32, u32) {
        let mut st = IntYState {
            speed_i: 0xFC,
            speed_f: 0,
            subpix: 0,
        }; // SetSamusJump: speedY=-4
        let mut rise = 0i32;
        for f in 0..200u32 {
            let out = int_y(&mut st, accel);
            let d = out.disp as i8 as i32;
            if d >= 0 {
                return (rise, f + 1);
            }
            rise -= d;
        }
        (rise, 200)
    }

    #[test]
    fn holding_jump_reaches_81px_apex() {
        assert_eq!(apex(0x18), (81, 35), "普跳按住 JUMP：81 px / 35 帧到顶");
    }

    #[test]
    fn high_jump_gear_reaches_108px_apex() {
        assert_eq!(apex(0x12), (108, 46), "高跳 gear（accel=$12）：108 px / 46 帧");
    }

    #[test]
    fn release_threshold_is_32px_not_apex() {
        let mut st = IntYState {
            speed_i: 0xFC,
            speed_f: 0,
            subpix: 0,
        };
        let mut rise = 0i32;
        let mut frames = 0;
        for f in 0..200u32 {
            let out = int_y(&mut st, 0x18);
            let d = out.disp as i8 as i32;
            if d >= 0 {
                break;
            }
            rise -= d;
            frames = f + 1;
            if rise >= 0x20 {
                break; // SamusJump: dsplcmnt >= $20 且 JUMP 未按住 ⇒ StopVertMovement
            }
        }
        assert_eq!(rise, 32, "松开截断点：恰好 32 px");
        assert_eq!(frames, 9, "第 9 帧达到 $20");
    }
}
