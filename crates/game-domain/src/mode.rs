//! 顶层游戏模式（阶段 1 需要 Title / Game；Ending 为完整枚举占位）。

/// 语义游戏模式（不映射任何运行时字节）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Mode {
    #[default]
    Title,
    Game,
    Ending,
}
