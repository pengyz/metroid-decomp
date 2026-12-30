//! 领域身份：区域、房间与实体。
//!
//! 三个类型都是「不透明编号 + 语义视图」，不允许在领域层用编号直接做算术
//! （例如 `area + 1` 这种跨区域跳转是内容包的事，不是领域规则）。

/// 区域编号。原版有若干区域，编号只是内容包里的键；领域层不解释其含义。
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct AreaId(u8);

impl AreaId {
    /// 由内容包/投影侧给出的原始编号构造。
    #[must_use]
    pub const fn from_raw(raw: u8) -> Self {
        Self(raw)
    }

    /// 原始编号（仅用于投影与内容包对齐，不参与领域规则）。
    #[must_use]
    pub const fn raw(self) -> u8 {
        self.0
    }

    /// 起始区域（本作开局所在区域的约定）。
    #[must_use]
    pub const fn start() -> Self {
        Self(0)
    }
}

/// 房间身份 = 区域 + 区域内的房间序号。
///
/// 房间序号在同一区域内唯一；跨区域比较只在内容包里成立。
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct RoomKey {
    /// 所属区域。
    pub area: AreaId,
    /// 区域内房间序号。
    pub index: u8,
}

impl RoomKey {
    /// 构造房间身份。
    #[must_use]
    pub const fn new(area: AreaId, index: u8) -> Self {
        Self { area, index }
    }

    /// 起始房间（起始区域的序号 0）。
    #[must_use]
    pub const fn start() -> Self {
        Self::new(AreaId::start(), 0)
    }
}

/// 实体编号：内容包给每个实体的稳定身份。
///
/// 「实体」包括敌人、掉落物、可交互物件与道具台；领域层不区分其运行时表现。
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct EntityId(u32);

impl EntityId {
    /// 由内容包给出的稳定编号构造。
    #[must_use]
    pub const fn from_raw(raw: u32) -> Self {
        Self(raw)
    }

    /// 原始编号（仅用于内容包与存档对齐）。
    #[must_use]
    pub const fn raw(self) -> u32 {
        self.0
    }
}

#[cfg(test)]
mod tests {
    use super::{AreaId, EntityId, RoomKey};

    #[test]
    fn room_key_is_ordered_by_area_then_index() {
        let a = RoomKey::new(AreaId::from_raw(1), 9);
        let b = RoomKey::new(AreaId::from_raw(2), 0);
        assert!(a < b, "跨区域时区域优先于房间序号");
    }

    #[test]
    fn start_room_is_area_zero_room_zero() {
        assert_eq!(RoomKey::start(), RoomKey::new(AreaId::start(), 0));
    }

    #[test]
    fn entity_id_round_trips_raw() {
        let id = EntityId::from_raw(0x1_0002);
        assert_eq!(id.raw(), 0x1_0002);
    }
}
