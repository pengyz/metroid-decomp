//! 电梯实体碰撞几何（玩家物理与电梯状态机共享）。
//!
//! 独立于 `elevator` 与 `player` 两个模块，避免二者互相依赖；原路径仍由
//! `elevator` 模块重导出。

/// 电梯半高（碰撞站顶判定；`ObjFrame_Elevator` 帧数据半径字节 `$04`，见
/// `refs/m1disasm/SRC/common_sprite_data.asm:1070`，不是渲染精灵高度的一半）。
pub const ELEVATOR_HALF_HEIGHT: u8 = 4;
/// 电梯半宽（碰撞站顶判定；`ObjFrame_Elevator` 帧数据半径字节 `$10`）。
pub const ELEVATOR_HALF_WIDTH: u8 = 16;

/// 电梯实体碰撞面（玩家物理视角）：旧 `SamusCollisionWithSolidEntities 07:D976`
/// 电梯段用的最小几何投影（中心坐标；半径固定 `ObjFrame_Elevator` 半径字节 4/16）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ElevatorSolid {
    /// 电梯中心 x。
    pub position_x: u8,
    /// 电梯中心 y。
    pub position_y: u8,
}
