//! 房间静态内容格（语义瓦片与阻挡属性）。

/// 语义瓦片引用（tile 为内容索引，palette 为该格调色板组）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TileRef {
    pub tile: u16,
    pub palette: u8,
}

/// 房间网格中的一格。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RoomCell {
    pub tile: TileRef,
    pub passable: bool,
}

/// 房间静态网格（尺寸由 `columns`/`rows` 决定；NES 默认内容为 32×30）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RoomLayout {
    pub columns: u16,
    pub rows: u16,
    pub cells: Vec<RoomCell>,
    /// 房间基底调色板组（`base_attr`，低 2 位用于背景属性组）。
    pub palette: u8,
}

impl RoomLayout {
    /// 按列/行取格；越界返回 None。
    pub fn cell(&self, column: u16, row: u16) -> Option<&RoomCell> {
        if column >= self.columns || row >= self.rows {
            return None;
        }
        let index = usize::from(row) * usize::from(self.columns) + usize::from(column);
        self.cells.get(index)
    }

    /// 该格是否可通行；越界视为不可通行。
    pub fn is_passable(&self, column: u16, row: u16) -> bool {
        self.cell(column, row).is_some_and(|cell| cell.passable)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn layout(passable: &[(u16, u16)]) -> RoomLayout {
        let columns = 4u16;
        let rows = 2u16;
        let mut cells = Vec::new();
        for row in 0..rows {
            for column in 0..columns {
                let open = passable.contains(&(column, row));
                cells.push(RoomCell {
                    tile: TileRef {
                        tile: if open { 200 } else { 5 },
                        palette: 0,
                    },
                    passable: open,
                });
            }
        }
        RoomLayout {
            columns,
            rows,
            cells,
            palette: 0,
        }
    }

    #[test]
    fn cell_lookup_respects_bounds() {
        let room = layout(&[]);
        assert!(room.cell(0, 0).is_some());
        assert!(room.cell(3, 1).is_some());
        assert!(room.cell(4, 0).is_none());
        assert!(room.cell(0, 2).is_none());
    }

    #[test]
    fn is_passable_reads_cell_and_rejects_out_of_bounds() {
        let room = layout(&[(1, 0)]);
        assert!(room.is_passable(1, 0));
        assert!(!room.is_passable(0, 0));
        assert!(!room.is_passable(99, 99));
    }
}
