//! 房间图与房间元数据：内容包对房间集合与连接关系的声明。
//!
//! NES 原版没有「房间→相邻房」的静态表：滚屏时的目标房号由 `WorldMap`
//! 按当前地图格 + 当前区域上下文查回（`GetRoomNum`）。因此 NES 默认内容包
//! 只声明房间节点（与区域内房间表一一对应），**不推断连接边**；连接边由
//! 现代内容包显式声明（`RoomGraph::connect`）。地图格 `map` 为 `None`
//! 表示该房间在地图上没有唯一归属格（NES 的 `WorldMap` 是格数组，不是
//! 房间表）。

use crate::door::{DoorKind, DoorSide};
use crate::ids::RoomKey;
use crate::scroll::ScrollDirection;
use crate::world::MapCell;

/// 房间类型（内容包声明）。
///
/// NES 默认内容包不推断类型（ROM 没有房间类型字段），统一 `Normal`；
/// 现代内容包可标记存档房、地图房、Boss 房等。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum RoomType {
    /// 普通房间（默认）。
    #[default]
    Normal,
    /// 起点房。
    Start,
    /// 电梯房。
    Elevator,
    /// 首领房。
    Boss,
    /// 存档房（现代内容包）。
    Save,
    /// 地图房（现代内容包）。
    Map,
}

/// 背景图层滚动方式（内容包描述；NES 默认内容包不填）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum LayerScroll {
    /// 不滚动。
    #[default]
    Static,
    /// 仅横向随相机滚动。
    Horizontal,
    /// 仅纵向随相机滚动。
    Vertical,
    /// 双向随相机滚动。
    Both,
}

/// 背景图层描述。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RoomLayer {
    /// 内容包定义的图层编号。
    pub id: u16,
    /// 滚动方式。
    pub scroll: LayerScroll,
}

/// 房间背景/图块集描述（可选；NES 默认内容包不填）。
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct RoomBackground {
    /// 内容包定义的图块集索引。
    pub tileset: Option<u16>,
    /// 附加图层（按绘制顺序）。
    pub layers: Vec<RoomLayer>,
}

/// 房间元数据：身份、地图格（可选）、类型、名称与可选背景描述。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RoomMetadata {
    /// 房间身份。
    pub key: RoomKey,
    /// 世界地图格（内容包声明；NES 默认内容包为 `None`）。
    pub map: Option<MapCell>,
    /// 房间类型。
    pub room_type: RoomType,
    /// 房间名（内容包声明；NES 默认内容包为 `None`）。
    pub name: Option<String>,
    /// 背景/图块集描述。
    pub background: Option<RoomBackground>,
}

impl RoomMetadata {
    /// 构造普通房间的最小元数据（`map`/`name`/`background` 为空）。
    #[must_use]
    pub const fn normal(key: RoomKey) -> Self {
        Self {
            key,
            map: None,
            room_type: RoomType::Normal,
            name: None,
            background: None,
        }
    }
}

/// 连接边种类。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum RoomEdgeKind {
    /// 世界图相邻格（无门/电梯的开放过渡）。
    #[default]
    WorldMap,
    /// 门连接（左右侧门）。
    Door,
    /// 电梯连接（跨区域）。
    Elevator,
}

/// 门连接描述：门所在侧与锁型。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct DoorLink {
    /// 门在房间哪一侧。
    pub side: DoorSide,
    /// 门锁型。
    pub kind: DoorKind,
}

/// 房间图中的一条有向连接边：从 `from` 沿 `direction` 到达 `to`。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RoomEdge {
    /// 起点房间。
    pub from: RoomKey,
    /// 终点房间。
    pub to: RoomKey,
    /// 连接方向。
    pub direction: ScrollDirection,
    /// 连接种类。
    pub kind: RoomEdgeKind,
    /// 门连接描述（仅门边有值）。
    pub door: Option<DoorLink>,
}

/// 内容包的房间图：节点（房间元数据）与有向连接边。
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct RoomGraph {
    nodes: Vec<RoomMetadata>,
    edges: Vec<RoomEdge>,
}

impl RoomGraph {
    /// 空图。
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// 插入一个房间节点；重复身份返回 `false` 且不改图。
    pub fn insert_room(&mut self, metadata: RoomMetadata) -> bool {
        if self.nodes.iter().any(|node| node.key == metadata.key) {
            return false;
        }
        self.nodes.push(metadata);
        true
    }

    /// 图是否含某房间节点。
    #[must_use]
    pub fn contains(&self, key: RoomKey) -> bool {
        self.nodes.iter().any(|node| node.key == key)
    }

    /// 全部房间节点（构造后只读）。
    #[must_use]
    pub fn nodes(&self) -> &[RoomMetadata] {
        &self.nodes
    }

    /// 全部连接边（构造后只读）。
    #[must_use]
    pub fn edges(&self) -> &[RoomEdge] {
        &self.edges
    }

    /// 取房间元数据。
    #[must_use]
    pub fn room(&self, key: RoomKey) -> Option<&RoomMetadata> {
        self.nodes.iter().find(|node| node.key == key)
    }

    /// 添加一条世界图相邻连接边（默认种类）；重复/冲突边被忽略并返回 `false`。
    pub fn connect(&mut self, from: RoomKey, to: RoomKey, direction: ScrollDirection) -> bool {
        self.connect_edge(from, to, direction, RoomEdgeKind::WorldMap, None)
    }

    /// 添加一条带种类与可选门描述的连接边；两端必须已存在、不得自环、
    /// 同一 `(from, direction)` 只允许一条边（`neighbor` 因而确定），
    /// 重复/冲突边被忽略并返回 `false`。
    /// 电梯边可指向另一区域的房间（该节点不在本区域图中）；其余种类两端必须存在。
    pub fn connect_edge(
        &mut self,
        from: RoomKey,
        to: RoomKey,
        direction: ScrollDirection,
        kind: RoomEdgeKind,
        door: Option<DoorLink>,
    ) -> bool {
        if from == to || !self.contains(from) {
            return false;
        }
        if kind != RoomEdgeKind::Elevator && !self.contains(to) {
            return false;
        }
        if self
            .edges
            .iter()
            .any(|edge| edge.from == from && edge.direction == direction)
        {
            return false;
        }
        self.edges.push(RoomEdge {
            from,
            to,
            direction,
            kind,
            door,
        });
        true
    }

    /// 从某房间出发的全部边。
    pub fn edges_from(&self, key: RoomKey) -> impl Iterator<Item = &RoomEdge> + '_ {
        self.edges.iter().filter(move |edge| edge.from == key)
    }

    /// 沿指定方向从某房间出发的目的地。
    #[must_use]
    pub fn neighbor(&self, key: RoomKey, direction: ScrollDirection) -> Option<RoomKey> {
        self.edges
            .iter()
            .find(|edge| edge.from == key && edge.direction == direction)
            .map(|edge| edge.to)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ids::{AreaId, RoomKey};

    fn key(area: u8, room: u8) -> RoomKey {
        RoomKey::new(AreaId::from_raw(area), room)
    }

    #[test]
    fn insert_room_rejects_duplicate_key() {
        let mut graph = RoomGraph::new();
        assert!(graph.insert_room(RoomMetadata::normal(key(0, 1))));
        assert!(!graph.insert_room(RoomMetadata::normal(key(0, 1))));
        assert_eq!(graph.nodes().len(), 1);
        assert!(graph.contains(key(0, 1)));
        assert_eq!(graph.room(key(0, 1)).map(|m| m.room_type), Some(RoomType::Normal));
        assert!(graph.room(key(0, 2)).is_none());
    }

    #[test]
    fn connect_requires_existing_endpoints_and_is_directed() {
        let mut graph = RoomGraph::new();
        graph.insert_room(RoomMetadata::normal(key(0, 1)));
        graph.insert_room(RoomMetadata::normal(key(0, 2)));
        assert!(!graph.connect(key(0, 1), key(0, 3), ScrollDirection::Right));
        assert!(!graph.connect(key(0, 1), key(0, 1), ScrollDirection::Right));
        assert!(graph.connect(key(0, 1), key(0, 2), ScrollDirection::Right));
        assert!(!graph.connect(key(0, 1), key(0, 2), ScrollDirection::Right));
        assert_eq!(graph.edges().len(), 1);
        assert_eq!(graph.neighbor(key(0, 1), ScrollDirection::Right), Some(key(0, 2)));
        assert_eq!(graph.neighbor(key(0, 2), ScrollDirection::Right), None);
        assert_eq!(graph.edges_from(key(0, 1)).count(), 1);
        assert_eq!(graph.edges_from(key(0, 2)).count(), 0);
    }

    #[test]
    fn connect_rejects_second_edge_for_same_origin_and_direction() {
        let mut graph = RoomGraph::new();
        graph.insert_room(RoomMetadata::normal(key(0, 1)));
        graph.insert_room(RoomMetadata::normal(key(0, 2)));
        graph.insert_room(RoomMetadata::normal(key(0, 3)));
        assert!(graph.connect(key(0, 1), key(0, 2), ScrollDirection::Right));
        assert!(!graph.connect(key(0, 1), key(0, 3), ScrollDirection::Right));
        assert_eq!(graph.neighbor(key(0, 1), ScrollDirection::Right), Some(key(0, 2)));
        assert_eq!(graph.edges().len(), 1);
    }

    #[test]
    fn connect_edge_records_kind_and_door_link() {
        let mut graph = RoomGraph::new();
        graph.insert_room(RoomMetadata::normal(key(0, 1)));
        graph.insert_room(RoomMetadata::normal(key(0, 2)));
        assert!(graph.connect_edge(
            key(0, 1),
            key(0, 2),
            ScrollDirection::Right,
            RoomEdgeKind::Door,
            Some(DoorLink {
                side: DoorSide::Right,
                kind: DoorKind::Missile,
            }),
        ));
        let edge = graph.edges()[0];
        assert_eq!(edge.kind, RoomEdgeKind::Door);
        assert_eq!(
            edge.door,
            Some(DoorLink {
                side: DoorSide::Right,
                kind: DoorKind::Missile,
            })
        );
        // 同一 (from, direction) 的第二种边被拒绝。
        assert!(!graph.connect_edge(
            key(0, 1),
            key(0, 2),
            ScrollDirection::Right,
            RoomEdgeKind::WorldMap,
            None,
        ));
        assert_eq!(graph.edges()[0].kind, RoomEdgeKind::Door);
    }

    #[test]
    fn metadata_keeps_optional_map_name_and_background() {
        let metadata = RoomMetadata {
            key: key(2, 7),
            map: Some(MapCell::new(4, 9)),
            room_type: RoomType::Save,
            name: Some("Save Room".to_owned()),
            background: Some(RoomBackground {
                tileset: Some(3),
                layers: vec![
                    RoomLayer {
                        id: 1,
                        scroll: LayerScroll::Horizontal,
                    },
                    RoomLayer {
                        id: 2,
                        scroll: LayerScroll::Static,
                    },
                ],
            }),
        };
        assert_eq!(metadata.map, Some(MapCell::new(4, 9)));
        assert_eq!(metadata.room_type, RoomType::Save);
        assert_eq!(metadata.name.as_deref(), Some("Save Room"));
        assert_eq!(metadata.background.as_ref().map(|b| b.layers.len()), Some(2));
    }
}
