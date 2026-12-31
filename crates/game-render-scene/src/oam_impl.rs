//! OAM 纯面（#504 批四）：属性字节与位移查表——零 `Manager`/`RenderState` 入参。
//!
//! 迁移依据 `docs/findings/present-nes-batch4.md` §1：本件只保留纯函数/常量；
//! `AnimDrawObject`/`ObjDrawFrame`/`samus_explode_draw` 等逻辑副作用面留在 `legacy-core`。

/// `ExplodeRotationTbl ; 07:DC8B`（ROM 实测 `00 80 C0 40`）——爆炸时每帧旋转精灵。
pub const EXPLODE_ROTATION: [u8; 4] = [0x00, 0x80, 0xC0, 0x40];

/// GetNewControlByte（$DF3B）的取值律：`ObjectCntrl` MSB=1 ⇒ E038 覆盖形，否则原值直用。
pub fn new_ctrl_byte(c: u8, obj_cntrl: u8) -> u8 {
    if obj_cntrl & 0x80 != 0 {
        (c & 0xC0) | (obj_cntrl & 0x7F)
    } else {
        c
    }
}

/// 位移符号形（Y/XDisplacement；翻转=二补-8：`eor #$FF/adc #$F8`，含进位 1）。
pub fn place_disp(b: u8, flip_flags: u8, is_y: bool) -> i8 {
    let mut v = b as i8;
    let flip_bit = if is_y { 0x80 } else { 0x40 };
    if flip_flags & flip_bit != 0 {
        v = (!v).wrapping_add(0xF9u8 as i8) as i8;
    }
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ctrl_msb_override_and_pass_through() {
        assert_eq!(new_ctrl_byte(0xAB, 0x00), 0xAB);
        assert_eq!(new_ctrl_byte(0xAB, 0x80), 0x80);
        assert_eq!(new_ctrl_byte(0xAB, 0xF2), 0xF2);
        assert_eq!(new_ctrl_byte(0xEB, 0xF2), 0xF2);
    }

    #[test]
    fn disp_no_flip_passthrough() {
        assert_eq!(place_disp(0x00, 0x00, true), 0);
        assert_eq!(place_disp(0x05, 0x00, true), 5);
        assert_eq!(place_disp(0x05, 0x40, true), 5); // X 翻转位不影响 Y
        assert_eq!(place_disp(0xFA, 0x00, false), -6);
    }

    #[test]
    fn disp_flip_is_complement_minus_eight() {
        // 0xFF flip ⇒ eor #$FF=0，adc #$F8 + carry=0xF9=-7
        assert_eq!(place_disp(0xFF, 0x80, true), -7);
        assert_eq!(place_disp(0x08, 0x40, false), -16);
        // 翻转位只认 Y=0x80 / X=0x40
        assert_eq!(place_disp(0xFF, 0x80, false), -1);
    }
}
