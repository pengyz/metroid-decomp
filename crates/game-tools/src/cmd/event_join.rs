//! event-join：双端事件 join（委托给 `src/eventjoin.rs` 的唯一实现）。
pub fn run(args: Vec<String>) -> i32 {
    crate::eventjoin::cli(args)
}
