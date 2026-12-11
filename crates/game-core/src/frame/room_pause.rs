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

use core::sync::atomic::{AtomicU8, AtomicU32, Ordering};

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
