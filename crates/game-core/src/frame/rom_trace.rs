//! ROM 执行入口 trace（#233）：逐帧统计 `07:F345`/`F351`/`F3AA`/`F37F` 入口次数，
//! 并快照六个敌槽的 `data05` 与 X 低位/高位，供与 emu `cputrace`（`f=hf+15`）并排。
//!
//! 【开关纪律】只有显式 `--trace rom --trace-out FILE` 才 `enable()`；未启用时所有
//! `note_*` 只做一次 thread-local 布尔判断，不写任何输出、不改任何 RAM ⇒ state/trace
//! 输出逐字节不变（AGENTS §3.8 禁止 env 钩子；本模块由 shell 启动参数驱动）。
//!
//! 【地址口径】槽基址 `Ens.i = $0400 + i*16`（`enemy/state.rs::ens`）：
//! - `data05` = `$0400+i*16+5`（`ens::DATA05`）；
//! - X 低字节 = `$0401`（`ens::X`），X 高位 = `data05 & 0x01`（与 #194 探针同口径，
//!   见 `docs/findings/tas-rom-trace.md` §2）；
//! - `uip` = 本帧进入 `main_loop_iter` 的次数（卡面 UIP 在仓库无既有定义，这里取
//!   "主循环迭代入口" 这个可机械计数的量，findings 里明示该映射）。

use std::cell::RefCell;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SlotTrace {
    pub data05: u8,
    pub x: u8,
    pub x_high: u8,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FrameRomTrace {
    pub f345: u32,
    pub f351: u32,
    pub f3aa: u32,
    pub f37f: u32,
    pub uip: u32,
    pub slots: [SlotTrace; 6],
    /// #482：每槽 `EnemyMoveOnePixelDown` 成功写 y 的次数（只读计数）。
    pub ens_y_steps: [u32; 6],
    /// #510：`07:C0BC`（MainLoop 入口）执行次数。
    pub c0bc: u32,
    /// #510：`07:C0C5`（`INC $2D`，一次迭代收口）执行次数。
    pub c0c5: u32,
    /// #482：每槽末次下移失败种类：0=瓦撞（$00=0），1=离屏回滚（$00=1），0 兼「未失败」。
    pub ens_move_fail: [u8; 6],
}

impl FrameRomTrace {
    /// 一帧一行 JSON（字段顺序固定；供与 emu cputrace 并排比对）。
    pub fn to_json_line(&self, frame: u64) -> String {
        let mut s = format!(
            "{{\"f\":{},\"f345\":{},\"f351\":{},\"f3aa\":{},\"f37f\":{},\"uip\":{},\"c0bc\":{},\"c0c5\":{},\"slots\":[",
            frame, self.f345, self.f351, self.f3aa, self.f37f, self.uip, self.c0bc, self.c0c5
        );
        for (i, sl) in self.slots.iter().enumerate() {
            if i > 0 {
                s.push(',');
            }
            s.push_str(&format!(
                "{{\"data05\":{},\"x\":{},\"x_high\":{}}}",
                sl.data05, sl.x, sl.x_high
            ));
        }
        s.push_str("],\"ens_y_steps\":[");
        for (i, v) in self.ens_y_steps.iter().enumerate() {
            if i > 0 {
                s.push(',');
            }
            s.push_str(&v.to_string());
        }
        s.push_str("],\"ens_move_fail\":[");
        for (i, v) in self.ens_move_fail.iter().enumerate() {
            if i > 0 {
                s.push(',');
            }
            s.push_str(&v.to_string());
        }
        s.push_str("]}");
        s
    }
}

thread_local! {
    static ENABLED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static C: RefCell<FrameRomTrace> = RefCell::new(FrameRomTrace::default());
}

/// 显式开启（shell 的 `--trace rom` 调用一次）。
pub fn enable() {
    ENABLED.with(|e| e.set(true));
}

pub fn is_enabled() -> bool {
    ENABLED.with(|e| e.get())
}

/// 只读快照（快照不重置计数；重置用 [`take`]）。
pub fn snapshot(mem: &mut crate::frame::Manager) -> FrameRomTrace {
    let mut t = C.with(|c| *c.borrow());
    for i in 0..6u8 {
        let mut e = mem.enemy(i); // typed 槽视图（`Ens.i` 基址与字段偏移只活在该面）
        let data05 = e.data05();
        t.slots[i as usize] = SlotTrace {
            data05,
            x: e.pos_x(),
            x_high: data05 & 0x01,
        };
    }
    t
}

/// 取走并清零本帧计数。
pub fn take() -> FrameRomTrace {
    C.with(|c| std::mem::take(&mut *c.borrow_mut()))
}

/// #482：记录一次 `EnemyMoveOnePixelDown` 成功写 y 的步数（按槽）。
pub fn note_ens_y_step(slot: u8) {
    if !is_enabled() || slot >= 6 {
        return;
    }
    C.with(|c| c.borrow_mut().ens_y_steps[slot as usize] += 1);
}

/// #482：记录一次下移失败（0=瓦撞 / 1=离屏回滚——末次覆盖）。
pub fn note_ens_move_fail(slot: u8, kind: u8) {
    if !is_enabled() || slot >= 6 {
        return;
    }
    C.with(|c| c.borrow_mut().ens_move_fail[slot as usize] = kind);
}

pub fn note_f345() {
    if !is_enabled() {
        return;
    }
    C.with(|c| c.borrow_mut().f345 += 1);
}

pub fn note_f351() {
    if !is_enabled() {
        return;
    }
    C.with(|c| c.borrow_mut().f351 += 1);
}

pub fn note_f3aa() {
    if !is_enabled() {
        return;
    }
    C.with(|c| c.borrow_mut().f3aa += 1);
}

pub fn note_f37f() {
    if !is_enabled() {
        return;
    }
    C.with(|c| c.borrow_mut().f37f += 1);
}

/// #510：`07:C0BC` 入口计数（与 `uip` 同点，独立字段便于双键表并排）。
pub fn note_c0bc() {
    C.with(|c| c.borrow_mut().c0bc += 1);
}

/// #510：`07:C0C5`（`INC $2D`）计数；只在迭代收口自增点调用。
pub fn note_c0c5() {
    C.with(|c| c.borrow_mut().c0c5 += 1);
}
pub fn note_uip() {
    if !is_enabled() {
        return;
    }
    C.with(|c| c.borrow_mut().uip += 1);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::frame::Manager;

    #[test]
    fn disabled_trace_counts_nothing_and_enabled_counts_entries() {
        let mut m = Manager::default();
        m.enemy(0).set_data05(0x41);
        // 未启用：计数不动、快照仍是零值
        note_f345();
        note_f351();
        note_f3aa();
        note_f37f();
        note_uip();
        assert_eq!(take(), FrameRomTrace::default());
        enable();
        note_f345();
        note_f351();
        note_f351();
        note_f3aa();
        note_f37f();
        note_uip();
        let x0 = m.enemy(0).pos_x();
        let t = snapshot(&mut m);
        assert_eq!((t.f345, t.f351, t.f3aa, t.f37f, t.uip), (1, 2, 1, 1, 1));
        assert_eq!(
            t.slots[0],
            SlotTrace {
                data05: 0x41,
                x: x0,
                x_high: 1
            }
        );
        assert_eq!(take().f351, 2);
        assert_eq!(take(), FrameRomTrace::default());
    }
}

#[cfg(test)]
mod tests_482 {
    use super::*;

    /// #482：y 步数/失败种类计数只在 enable 后生效，`take` 清零。
    #[test]
    fn ens_move_counters_accumulate_and_reset() {
        enable();
        let _ = take();
        note_ens_y_step(5);
        note_ens_y_step(5);
        note_ens_move_fail(4, 1);
        let t = take();
        assert_eq!(t.ens_y_steps[5], 2);
        assert_eq!(t.ens_move_fail[4], 1);
        assert_eq!(t.ens_y_steps[0], 0);
        let t2 = take();
        assert_eq!(t2.ens_y_steps[5], 0, "take 后清零");
        ENABLED.with(|e| e.set(false));
    }
}
