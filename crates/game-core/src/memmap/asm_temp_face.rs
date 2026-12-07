//! `$00-$0F` asm 调用点临时量的 typed 视图（#432）。
//!
//! 【结论先行（`docs/spec/asm-temp-face.md`，#419）】这 16 字节是 6502 调用点临时区，
//! **不是**一组有稳定语义的持久字段：`$00/$01` 会被 NMI 覆盖且不恢复（`constants_ram.asm:246-248`）、
//! `$02/$03` 在 ScrollDir 与 PositionX 间同址复用、`$04-$08/$0A-$0B/$0E-$0F` 多义或无消费者。
//! 因此本模块**不建 16 字段 struct**，只给唯一 A 级单义地址对做 typed 入口：
//! `$0C/$0D = JumpEngineRoutinePtr`（`constants_ram.asm:477-478`；`JumpEngine 07:C27C` 写、
//! `jmp (JumpEngineRoutinePtr)` 读：`prg7_engine.asm:698-713`）。
//!
//! 【归属】零页字节的布局声明仍归 [`crate::memmap::zero_page_face::ZeroPageFace`]
//! （其 `jump_engine_routine_ptr: u16` 字段已覆盖 `$0C/$0D`）；本模块只提供 Manager 上的
//! typed 读写入口，避免业务层再写 `$0C/$0D` 裸地址。字节真源仍是 `storage`。
//!
//! 【生命周期】一次 `JumpEngine` 调用；不得跨 NMI/跨帧保存。

//! 【实现位置】Manager typed 入口放在 `memmap::raw` 的 `impl Manager` 块内（该文件是
//! 裸面本体、已在 raw-surface 豁免清单中），本模块只放常量/契约与单测。
//! **这是刻意选择、不是遗漏**：raw.rs 是 `read_ram/write_ram` 的唯一实现且 EXEMPT，
//! 把 typed 入口放这里不会新增「接入裸面」的文件；下一次维护不要把它搬回本文件。

/// `JumpEngineRoutinePtr` 低字节地址（`constants_ram.asm:477`）。
pub const JUMP_ENGINE_ROUTINE_PTR_LO: u16 = 0x000C;
/// `JumpEngineRoutinePtr` 高字节地址（`:478`）。
pub const JUMP_ENGINE_ROUTINE_PTR_HI: u16 = 0x000D;
/// 指针覆盖的字节数。
pub const JUMP_ENGINE_ROUTINE_PTR_LEN: u16 = 2;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::Manager;

    #[test]
    fn jump_engine_ptr_roundtrips_little_endian() {
        let mut mem = Manager::default();
        mem.set_jump_engine_routine_ptr(0x8071);
        assert_eq!(mem.read_ram(JUMP_ENGINE_ROUTINE_PTR_LO), 0x71);
        assert_eq!(mem.read_ram(JUMP_ENGINE_ROUTINE_PTR_HI), 0x80);
        assert_eq!(mem.jump_engine_routine_ptr(), 0x8071);
    }

    #[test]
    fn jump_engine_ptr_zero_and_wrap_boundaries() {
        let mut mem = Manager::default();
        assert_eq!(mem.jump_engine_routine_ptr(), 0x0000, "零页初值必须可读为 0");
        mem.set_jump_engine_routine_ptr(0xFFFF);
        assert_eq!(mem.jump_engine_routine_ptr(), 0xFFFF, "16 位回绕上界必须原样往返");
        mem.set_jump_engine_routine_ptr(0x0000);
        assert_eq!(mem.jump_engine_routine_ptr(), 0x0000);
    }

    #[test]
    fn jump_engine_ptr_does_not_touch_neighbour_bytes() {
        let mut mem = Manager::default();
        mem.write_ram(0x000B, 0xA5);
        mem.write_ram(0x000E, 0x5A);
        mem.set_jump_engine_routine_ptr(0x1234);
        assert_eq!(mem.read_ram(0x000B), 0xA5, "$0B 不得被指针写波及");
        assert_eq!(mem.read_ram(0x000E), 0x5A, "$0E 不得被指针写波及");
    }
}
