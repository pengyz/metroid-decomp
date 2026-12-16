//! 玩家语义状态值对象。

/// 玩家动作状态（阶段 1 只使用 Standing / Running / Jumping）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PlayerAction {
    #[default]
    Standing,
    Running,
    Jumping,
}

/// 朝向。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Facing {
    #[default]
    Left,
    Right,
}

/// 房间内世界坐标（像素；原点在房间左上角）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Position {
    pub x: i32,
    pub y: i32,
}

/// 生命值（语义能量单位，不是机器字节）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Health {
    pub energy: u16,
}
