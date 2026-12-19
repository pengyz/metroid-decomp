//! 槽间碰撞几何（`CheckCollisionOfXSlotAndYSlot 07:F1FA` 的语义投影）。
//!
//! 半径与坐标都是语义字节；`scroll_dir` 只用于区分横滚/竖滚房的
//! 有效坐标（竖滚 y 使用 0..239 页空间，横滚 x 使用 0..255 页空间）。

/// 双槽中心距判的结果（`no_overlap` 对应 asm carry）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SlotCollision {
    /// 原版 `no_overlap`：true = 不重叠（asm carry set）。
    pub no_overlap: bool,
    /// 方向位：`4 | (y 差为负 << 1) | (x 差为负)`。
    pub dist_hi: u8,
    pub dist_y: u8,
    pub radius_y: u8,
    pub dist_x: u8,
    pub radius_x: u8,
}

/// 把原始页位转换成 `CheckCollisionOfXSlotAndYSlot` 使用的相对页位。
#[must_use]
pub fn normalized_name_table_page(raw_name_table_page: u8, name_table_control: u8) -> u8 {
    (raw_name_table_page ^ name_table_control) & 1
}

/// 两个槽的位置规范化存储为 `(y, x, name_table_page)`（name_table_page 已与当前名表控制异或）。
///
/// `radius_y_sum` / `radius_x_sum` 都是调用方已求和的半径（8 位回绕）。
#[must_use]
pub fn check_collision_of_slots(
    x_slot: (u8, u8, u8),
    y_slot: (u8, u8, u8),
    radius_y_sum: u8,
    radius_x_sum: u8,
    scroll_dir: u8,
) -> SlotCollision {
    let vertical_room = scroll_dir & 2 == 0;
    let (x_y, x_x, x_hi) = (
        i32::from(x_slot.0),
        i32::from(x_slot.1),
        i32::from(x_slot.2),
    );
    let (y_y, y_x, y_hi) = (
        i32::from(y_slot.0),
        i32::from(y_slot.1),
        i32::from(y_slot.2),
    );

    let dy = if vertical_room {
        (x_hi * 240 + x_y) - (y_hi * 240 + y_y)
    } else {
        x_y - y_y
    };
    if dy.abs() >= 256 {
        return SlotCollision {
            no_overlap: true,
            dist_hi: 2,
            dist_y: 0,
            radius_y: radius_y_sum,
            dist_x: 0,
            radius_x: radius_x_sum,
        };
    }
    let dist_y = dy.unsigned_abs() as u8;
    if dist_y >= radius_y_sum {
        return SlotCollision {
            no_overlap: true,
            dist_hi: 2,
            dist_y,
            radius_y: radius_y_sum,
            dist_x: 0,
            radius_x: radius_x_sum,
        };
    }

    let dx = if vertical_room {
        x_x - y_x
    } else {
        (x_hi * 256 + x_x) - (y_hi * 256 + y_x)
    };
    let mut dist_hi = 4;
    if dy < 0 {
        dist_hi |= 2;
    }
    if dx < 0 {
        dist_hi |= 1;
    }
    if dx.abs() >= 256 {
        return SlotCollision {
            no_overlap: true,
            dist_hi,
            dist_y,
            radius_y: radius_y_sum,
            dist_x: 0,
            radius_x: radius_x_sum,
        };
    }
    let dist_x = dx.unsigned_abs() as u8;
    SlotCollision {
        no_overlap: dist_x >= radius_x_sum,
        dist_hi,
        dist_y,
        radius_y: radius_y_sum,
        dist_x,
        radius_x: radius_x_sum,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn overlap_touches_only_when_both_axes_are_strictly_less_than_radius_sums() {
        let hit = check_collision_of_slots((100, 50, 0), (100, 54, 0), 8, 10, 2);
        assert!(!hit.no_overlap);
        assert_eq!(hit.dist_hi, 4 | 1);
        assert_eq!(hit.dist_x, 4);
        assert_eq!(hit.dist_y, 0);

        let miss = check_collision_of_slots((100, 50, 0), (108, 50, 0), 8, 10, 2);
        assert!(miss.no_overlap);
        assert_eq!(miss.dist_y, 8);

        let miss_x = check_collision_of_slots((100, 50, 0), (100, 60, 0), 8, 10, 2);
        assert!(miss_x.no_overlap);
        assert_eq!(miss_x.dist_x, 10);
    }

    #[test]
    fn vertical_room_wraps_y_by_240_and_horizontal_room_wraps_x_by_256() {
        let vertical = check_collision_of_slots((239, 10, 0), (1, 10, 1), 8, 10, 0);
        assert!(!vertical.no_overlap);
        assert_eq!(vertical.dist_y, 2);

        let horizontal = check_collision_of_slots((100, 254, 0), (100, 2, 1), 8, 10, 2);
        assert!(!horizontal.no_overlap);
        assert_eq!(horizontal.dist_x, 4);
    }
}
