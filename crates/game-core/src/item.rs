//! 道具与道具历史的语义类型。

/// 道具种类（与能力/装备/历史记录使用同一稳定语义编号）。
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ItemKind {
    Bombs,
    HighJump,
    LongBeam,
    ScrewAttack,
    MorphBall,
    VariaSuit,
    WaveBeam,
    IceBeam,
    EnergyTank,
    MissileTank,
    MissileDoor,
    MotherBrain,
    Zebetite1,
    Zebetite2,
    Zebetite3,
    Zebetite4,
    Zebetite5,
}

impl ItemKind {
    /// 全部道具种类，按语义编号升序。
    #[must_use]
    pub const fn all() -> [Self; 11] {
        [
            Self::Bombs,
            Self::HighJump,
            Self::LongBeam,
            Self::ScrewAttack,
            Self::MorphBall,
            Self::VariaSuit,
            Self::WaveBeam,
            Self::IceBeam,
            Self::EnergyTank,
            Self::MissileTank,
            Self::MissileDoor,
        ]
    }

    /// 由语义编号构造；未知编号返回 `None`。
    #[must_use]
    pub fn try_from_u8(value: u8) -> Option<Self> {
        match value {
            0 => Some(Self::Bombs),
            1 => Some(Self::HighJump),
            2 => Some(Self::LongBeam),
            3 => Some(Self::ScrewAttack),
            4 => Some(Self::MorphBall),
            5 => Some(Self::VariaSuit),
            6 => Some(Self::WaveBeam),
            7 => Some(Self::IceBeam),
            8 => Some(Self::EnergyTank),
            9 => Some(Self::MissileTank),
            10 => Some(Self::MissileDoor),
            14 => Some(Self::MotherBrain),
            15 => Some(Self::Zebetite1),
            16 => Some(Self::Zebetite2),
            17 => Some(Self::Zebetite3),
            18 => Some(Self::Zebetite4),
            19 => Some(Self::Zebetite5),
            _ => None,
        }
    }

    /// 稳定语义编号。
    #[must_use]
    pub const fn as_u8(self) -> u8 {
        match self {
            Self::Bombs => 0,
            Self::HighJump => 1,
            Self::LongBeam => 2,
            Self::ScrewAttack => 3,
            Self::MorphBall => 4,
            Self::VariaSuit => 5,
            Self::WaveBeam => 6,
            Self::IceBeam => 7,
            Self::EnergyTank => 8,
            Self::MissileTank => 9,
            Self::MissileDoor => 10,
            Self::MotherBrain => 14,
            Self::Zebetite1 => 15,
            Self::Zebetite2 => 16,
            Self::Zebetite3 => 17,
            Self::Zebetite4 => 18,
            Self::Zebetite5 => 19,
        }
    }

    /// 是否属于光束类道具（光束不进入道具历史、不产生拾取历史事件）。
    #[must_use]
    pub const fn is_beam(self) -> bool {
        matches!(self, Self::LongBeam | Self::WaveBeam | Self::IceBeam)
    }
}

/// 一件已获得道具的语义身份：种类 + 图格坐标。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ItemId {
    pub kind: ItemKind,
    pub map_x: u8,
    pub map_y: u8,
}

impl ItemId {
    #[must_use]
    pub const fn new(kind: ItemKind, map_x: u8, map_y: u8) -> Self {
        Self { kind, map_x, map_y }
    }
}

/// 唯一道具历史（追加顺序；不因重复而拒绝追加）。
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ItemHistory {
    entries: Vec<ItemId>,
}

impl ItemHistory {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    #[must_use]
    pub fn contains(&self, id: &ItemId) -> bool {
        self.entries.contains(id)
    }

    /// 追加一件道具，返回追加后的条目总数。
    pub fn push(&mut self, id: ItemId) -> u32 {
        self.entries.push(id);
        u32::try_from(self.entries.len()).unwrap_or(u32::MAX)
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    #[must_use]
    pub fn entries(&self) -> &[ItemId] {
        &self.entries
    }
}

/// 房间内一个可拾取道具槽的语义状态。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PowerUpSlot {
    pub kind: Option<ItemKind>,
    pub y: u8,
    pub x: u8,
    pub name_table: u8,
}

impl PowerUpSlot {
    #[must_use]
    pub const fn empty() -> Self {
        Self {
            kind: None,
            y: 0,
            x: 0,
            name_table: 0,
        }
    }

    /// 清空槽内容；坐标/名表位保留。
    pub fn clear(&mut self) {
        self.kind = None;
    }
}

impl Default for PowerUpSlot {
    fn default() -> Self {
        Self::empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn item_kind_round_trips_all_values_and_rejects_unknown() {
        let all = ItemKind::all();
        assert_eq!(all.len(), 11);
        for (index, kind) in all.into_iter().enumerate() {
            assert_eq!(kind.as_u8(), index as u8);
            assert_eq!(ItemKind::try_from_u8(index as u8), Some(kind));
        }
        assert_eq!(ItemKind::try_from_u8(11), None);
        assert_eq!(ItemKind::try_from_u8(255), None);
    }

    #[test]
    fn special_item_kinds_round_trip() {
        let special = [
            ItemKind::MotherBrain,
            ItemKind::Zebetite1,
            ItemKind::Zebetite2,
            ItemKind::Zebetite3,
            ItemKind::Zebetite4,
            ItemKind::Zebetite5,
        ];
        for kind in special {
            assert_eq!(ItemKind::try_from_u8(kind.as_u8()), Some(kind));
        }
    }

    #[test]
    fn item_kind_marks_only_beam_items() {
        let beams = [ItemKind::LongBeam, ItemKind::WaveBeam, ItemKind::IceBeam];
        for kind in ItemKind::all() {
            assert_eq!(kind.is_beam(), beams.contains(&kind));
        }
    }

    #[test]
    fn history_starts_empty_and_counts_entries() {
        let mut history = ItemHistory::new();
        assert!(history.is_empty());
        assert_eq!(history.len(), 0);
        assert_eq!(history.entries(), &[]);

        let first = ItemId::new(ItemKind::Bombs, 3, 4);
        assert_eq!(history.push(first), 1);
        assert!(history.contains(&first));
        assert!(!history.is_empty());
    }

    #[test]
    fn history_push_always_appends_even_for_duplicates() {
        let mut history = ItemHistory::new();
        let id = ItemId::new(ItemKind::MorphBall, 12, 7);
        assert_eq!(history.push(id), 1);
        assert_eq!(history.push(id), 2);
        assert_eq!(history.len(), 2);
        assert_eq!(history.entries(), &[id, id]);
    }

    #[test]
    fn power_up_slot_empty_and_clear_preserves_position() {
        let mut slot = PowerUpSlot::empty();
        assert_eq!(slot.kind, None);
        assert_eq!((slot.x, slot.y, slot.name_table), (0, 0, 0));

        slot.kind = Some(ItemKind::EnergyTank);
        slot.x = 40;
        slot.y = 24;
        slot.name_table = 1;
        slot.clear();
        assert_eq!(slot.kind, None);
        assert_eq!((slot.x, slot.y, slot.name_table), (40, 24, 1));
    }
}
