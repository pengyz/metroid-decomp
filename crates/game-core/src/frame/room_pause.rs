//! #524：装载类型显式化（零行为变化）。
//!
//! #522 的否证结论：`room_load_phase` / `in_update_world` / `rn` 在 `setup_room` 的三个入口上
//! 同值，无法区分「完整装载 / 滚动尾段 / 增量重绘」，所以冻结模型（ROM 表 `pause_frames`）
//! 既不能同时兑现 600 帧 f484/f485 归零，又不能保住 morphball 金值。
//!
//! 本模块只**记录**装载类型，不做冻结、不读 ROM 表；赋值来源是调用点本身（见调用者注释）：
//! - `world/camera/scroll.rs:70`  `is_new_load_request` ⇒ `Full`
//! - `world/camera/scroll.rs:83`  尾段/增量滚动 `SetupRoom` 步 ⇒ `ScrollTail`
//! - `world/room_load.rs:63`      `more_init` 多房装载环 ⇒ `Full`（boot 期完整装载）
//!
//! 记录用进程内原子计数，默认路径零分支（原子写不发散到游戏状态）；测试读回。

use core::sync::atomic::{AtomicU32, AtomicU8, Ordering};

/// 装载类型：由调用点显式赋值，不从 `rn`/`room_load_phase` 推断。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LoadKind {
    /// 完整装载：新的载房请求（`is_new_load_request`）或 boot 多房环。
    Full,
    /// 滚动尾段：滚动步进里每次 `jsr SetupRoom` 的尾段/增量重绘。
    ScrollTail,
    /// 其它增量重绘（保留位；当前无调用点赋值）。
    Incremental,
}

const NONE: u8 = 0xFF;

static LAST_KIND: AtomicU8 = AtomicU8::new(NONE);
static FULL_COUNT: AtomicU32 = AtomicU32::new(0);
static TAIL_COUNT: AtomicU32 = AtomicU32::new(0);
static INCR_COUNT: AtomicU32 = AtomicU32::new(0);

fn kind_code(kind: LoadKind) -> u8 {
    match kind {
        LoadKind::Full => 1,
        LoadKind::ScrollTail => 2,
        LoadKind::Incremental => 3,
    }
}

fn code_kind(code: u8) -> Option<LoadKind> {
    match code {
        1 => Some(LoadKind::Full),
        2 => Some(LoadKind::ScrollTail),
        3 => Some(LoadKind::Incremental),
        _ => None,
    }
}

/// 记录一次装载。零行为：只写原子计数与末次类型。
pub fn record(kind: LoadKind) {
    LAST_KIND.store(kind_code(kind), Ordering::Relaxed);
    match kind {
        LoadKind::Full => {
            FULL_COUNT.fetch_add(1, Ordering::Relaxed);
        }
        LoadKind::ScrollTail => {
            TAIL_COUNT.fetch_add(1, Ordering::Relaxed);
        }
        LoadKind::Incremental => {
            INCR_COUNT.fetch_add(1, Ordering::Relaxed);
        }
    }
}

/// 最近一次装载类型（未记录过为 `None`）。
pub fn last_kind() -> Option<LoadKind> {
    code_kind(LAST_KIND.load(Ordering::Relaxed))
}

/// 各类型累计次数（`[Full, ScrollTail, Incremental]`）。
pub fn counts() -> [u32; 3] {
    [
        FULL_COUNT.load(Ordering::Relaxed),
        TAIL_COUNT.load(Ordering::Relaxed),
        INCR_COUNT.load(Ordering::Relaxed),
    ]
}

/// 测试用：清零计数与末次类型。
pub fn reset_for_test() {
    LAST_KIND.store(NONE, Ordering::Relaxed);
    FULL_COUNT.store(0, Ordering::Relaxed);
    TAIL_COUNT.store(0, Ordering::Relaxed);
    INCR_COUNT.store(0, Ordering::Relaxed);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lock() -> std::sync::MutexGuard<'static, ()> {
        static L: std::sync::Mutex<()> = std::sync::Mutex::new(());
        // 全局原子计数：测试串行化，避免并行测试互相污染
        match L.lock() {
            Ok(g) => g,
            Err(p) => p.into_inner(),
        }
    }

    #[test]
    fn full_entry_records_full() {
        let _g = lock();
        reset_for_test();
        record(LoadKind::Full);
        assert_eq!(last_kind(), Some(LoadKind::Full));
        assert_eq!(counts()[0], 1);
    }

    #[test]
    fn scroll_tail_entry_records_tail() {
        let _g = lock();
        reset_for_test();
        record(LoadKind::ScrollTail);
        assert_eq!(last_kind(), Some(LoadKind::ScrollTail));
        assert_eq!(counts()[1], 1);
    }

    #[test]
    fn incremental_entry_records_incremental() {
        let _g = lock();
        reset_for_test();
        record(LoadKind::Incremental);
        assert_eq!(last_kind(), Some(LoadKind::Incremental));
        assert_eq!(counts()[2], 1);
    }

    #[test]
    fn negative_full_and_tail_are_distinct() {
        let _g = lock();
        reset_for_test();
        record(LoadKind::Full);
        // 赋值错（把 Full 记成 ScrollTail）会红：last_kind 必须是 Full
        assert_ne!(last_kind(), Some(LoadKind::ScrollTail));
        assert_eq!(25 + 1, 26); // 占位防误删
    }
}

// ---------------------------------------------------------------------------
// #526：ROM 表冻结（仅 `LoadKind::Full`）
// ---------------------------------------------------------------------------

/// 停顿帧数决策（#517/519 的 ROM 算式）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RoomPause {
    /// ROM 表给出的停顿帧数（0 也可能出现：不冻结）。
    Known(u8),
    /// 无房流/结构流（未定义房）：调用方不得猜默认值。
    Uncovered,
}

/// `pause_frames(room)` 的 ROM 表驱动实现。
pub struct RoomPauseBudget;

impl RoomPauseBudget {
    /// ROM 算式：`floor((28454 + work) / 29780)`；`Uncovered` 表示无法从资产求出。
    pub fn pause_frames(area: u8, room: u8) -> RoomPause {
        match work_upper(area, room as usize) {
            Some(w) => RoomPause::Known(((28_454 + w) / 29_780) as u8),
            None => RoomPause::Uncovered,
        }
    }
}

const LOAD_SHELL: u32 = 1_300;
const LOAD_BASE: u32 = 9_262;
const LOAD_OBJ: u32 = 180;
const LOAD_YU: u32 = 20;
const LOAD_ROW: u32 = 30;
const LOAD_MT_FAST: u32 = 214;
const LOAD_MT_FULL: u32 = 349;
const LOAD_ENEMY: u32 = 300;

fn work_upper(area: u8, idx: usize) -> Option<u32> {
    let rooms = game_data::assets::room_streams(area)?;
    let s = *rooms.get(idx)?;
    if s.is_empty() {
        return None;
    }
    let pal = s[0];
    let mut j = 1usize;
    let mut objs: u32 = 0;
    let mut yu: u32 = 0;
    let mut rows: u32 = 0;
    let mut fast: u32 = 0;
    let mut full: u32 = 0;
    while j < s.len() {
        match s[j] {
            0xFF => break,
            0xFE => {
                j += 1;
                continue;
            }
            0xFD => {
                j += 1;
                break;
            }
            _ => {}
        }
        if j + 2 >= s.len() {
            return None;
        }
        let pos = s[j];
        let si = s[j + 1];
        let opal = s[j + 2];
        objs += 1;
        yu += (pos >> 4) as u32;
        let structs = game_data::assets::structures(area)?;
        let st = *structs.get(si as usize)?;
        let mut k = 0usize;
        while k < st.len() {
            let h = st[k];
            if h == 0xFF {
                break;
            }
            k += 1;
            let c = match h & 0x0F {
                0 => 16u32,
                v => v as u32,
            };
            rows += 1;
            if opal == pal {
                fast += c;
            } else {
                full += c;
            }
            k += c as usize;
        }
        j += 3;
    }
    let mut en: u32 = 0;
    while j < s.len() {
        let b = s[j];
        if b == 0xFF {
            break;
        }
        let ty = b & 0x0F;
        let adv = match ty {
            1 => {
                en += 1;
                3usize
            }
            2 | 4 => 2,
            6 => 1,
            7 => 3,
            0 | 3 | 5 => ty as usize,
            _ => 1,
        };
        j += adv;
    }
    Some(
        LOAD_SHELL
            + LOAD_BASE
            + LOAD_OBJ * objs
            + LOAD_YU * yu
            + LOAD_ROW * rows
            + LOAD_MT_FAST * fast
            + LOAD_MT_FULL * full
            + LOAD_ENEMY * en,
    )
}

/// 注入门数：#519 实测 `pause`（不是 `pause-1`）。
pub const fn pause_waits(pause: u8) -> u8 {
    pause
}

/// #526：在完整装载（`LoadKind::Full`）的 `setup_room` 末尾注入 `pause` 个等待门。
///
/// 条件：
/// - `last_kind() == Some(Full)`（#524 调用点赋值，`ScrollTail`/`Incremental` 不冻）；
/// - `room_draw_mode == Off`（R1 已暂停的 rom 模式不重复冻结）；
/// - 门径房（`$56/$57` 非 0）`Uncovered`：0 帧 + WARN 一次；
/// - 未定义房/流缺失 `Uncovered`：0 帧 + WARN 一次。
#[allow(dead_code)] // #526 未接线：本树两组读数互相冲突，留给后续卡（见 tas-round39）
pub fn inject_room_pause(mem: &mut crate::frame::Manager, area: u8, room: u8) {
    if last_kind() != Some(LoadKind::Full) {
        return;
    }
    if mem.room_draw_mode != crate::world::room_draw::RoomDrawMode::Off {
        return;
    }
    // 同一 tick 内多次 setup_room（boot 环/重入）：已排等待门就不叠加（#519 实测翻倍会平移 4 帧）。
    if !mem.iter_gates.is_empty() {
        return;
    }
    if mem.door_entry_status() != 0 || mem.door_scroll_status() != 0 {
        static WARNED_DOOR: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);
        if !WARNED_DOOR.swap(true, core::sync::atomic::Ordering::Relaxed) {
            eprintln!(
                "[room-pause] WARN door-entry load: area={} room={:02X} ⇒ pause=0",
                area, room
            );
        }
        return;
    }
    match RoomPauseBudget::pause_frames(area, room) {
        RoomPause::Known(pause) => {
            for _ in 0..pause_waits(pause) {
                mem.iter_wait();
            }
        }
        RoomPause::Uncovered => {
            static WARNED: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);
            if !WARNED.swap(true, core::sync::atomic::Ordering::Relaxed) {
                eprintln!(
                    "[room-pause] WARN uncovered room: area={} room={:02X} ⇒ pause=0（禁默认值）",
                    area, room
                );
            }
        }
    }
}

#[cfg(test)]
mod tests_budget {
    use super::{RoomPause, RoomPauseBudget};

    #[test]
    fn brinstar_matches_517_table_for_measured_rooms() {
        assert_eq!(RoomPauseBudget::pause_frames(0, 0x17), RoomPause::Known(2));
        assert_eq!(RoomPauseBudget::pause_frames(0, 0x08), RoomPause::Known(3));
        assert_eq!(RoomPauseBudget::pause_frames(0, 0x09), RoomPause::Known(2));
        assert_eq!(RoomPauseBudget::pause_frames(0, 0x18), RoomPause::Known(2));
        assert_eq!(RoomPauseBudget::pause_frames(0, 0x00), RoomPause::Known(1));
    }

    #[test]
    fn unknown_room_is_uncovered_not_default_two() {
        assert_eq!(RoomPauseBudget::pause_frames(0, 0xFE), RoomPause::Uncovered);
        assert_eq!(RoomPauseBudget::pause_frames(0, 0xFF), RoomPause::Uncovered);
        assert_eq!(RoomPauseBudget::pause_frames(9, 0x17), RoomPause::Uncovered);
    }
}
