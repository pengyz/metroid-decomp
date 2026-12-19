//! 舞台滚动可见性判定（`IsObjectVisible` / `UpdateEnemy_CheckIfVisible` 语义）。
//!
//! 公式与 `refs/m1disasm/SRC/prg7_engine.asm` 的 `IsObjectVisible 07:DFDF`
//! 对应；保留原版以半径与名表比较的边界、以及竖滚轴用 `radius_x` 的 quirk。

use game_domain::ScrollDirection;

/// `IsObjectVisible 07:DFDF`。
///
/// 以槽坐标 `(x, y)`、`radius_x` 与 `name_table_page` 比较当前卷轴；`scroll_direction`
/// 的 `Left/Right` 走横滚分支，其余走竖滚分支。返回 `true` 表示可见。
#[must_use]
pub fn is_object_visible(
    x: u8,
    y: u8,
    radius_x: u8,
    name_table_page: u8,
    name_table_control: u8,
    scroll_direction: ScrollDirection,
    scroll_x: u8,
    scroll_y: u8,
) -> bool {
    let screen_y = y.wrapping_sub(scroll_y);
    let screen_x = x.wrapping_sub(scroll_x);
    let same_name_table = (name_table_page ^ name_table_control) & 1 == 0;
    if scroll_direction.code() & 2 != 0 {
        let carry = x >= scroll_x;
        if !same_name_table {
            if carry {
                return false;
            }
            return u16::from(radius_x) + u16::from(screen_x) < 256;
        }
        if !carry {
            return false;
        }
        return radius_x < screen_x;
    }
    let carry = y >= scroll_y;
    if !same_name_table {
        if carry {
            return false;
        }
        let screen_y_adjusted = screen_y.wrapping_sub(16);
        return radius_x.wrapping_add(screen_y_adjusted) < 240;
    }
    if !carry {
        return false;
    }
    radius_x < screen_y
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn horizontal_cross_name_table_and_edge_quirk() {
        assert!(!is_object_visible(
            140,
            40,
            2,
            1,
            0,
            ScrollDirection::Right,
            3,
            0
        ));
        assert!(is_object_visible(
            140,
            40,
            2,
            0,
            0,
            ScrollDirection::Right,
            3,
            0
        ));
        assert!(!is_object_visible(
            5,
            40,
            8,
            0,
            0,
            ScrollDirection::Right,
            3,
            0
        ));
        assert!(is_object_visible(
            140,
            40,
            8,
            0,
            0,
            ScrollDirection::Right,
            3,
            0
        ));
        assert!(!is_object_visible(
            140,
            40,
            2,
            1,
            0,
            ScrollDirection::Left,
            3,
            0
        ));
    }

    #[test]
    fn vertical_uses_y_axis_and_radius_x_quirk() {
        assert!(!is_object_visible(
            64,
            1,
            8,
            0,
            0,
            ScrollDirection::Up,
            0,
            0
        ));
        assert!(is_object_visible(
            64,
            16,
            8,
            0,
            0,
            ScrollDirection::Up,
            0,
            0
        ));
        assert!(!is_object_visible(
            64,
            200,
            8,
            1,
            0,
            ScrollDirection::Up,
            0,
            1
        ));
        assert!(is_object_visible(
            64,
            0,
            8,
            1,
            0,
            ScrollDirection::Up,
            0,
            20
        ));
        assert!(!is_object_visible(
            64,
            20,
            8,
            1,
            0,
            ScrollDirection::Down,
            0,
            20
        ));
    }
}
