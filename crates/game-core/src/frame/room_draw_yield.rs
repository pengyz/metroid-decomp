//! 房间绘制停顿策略端口（#497）：为 #496 的 `DrawRoom` 跨 tick 续跑预留接口。
//!
//! 现状（`CompressedToday`）：房间绘制在**调用拍内跑完**，不停、不跨 tick——
//! `world/room_draw::draw_room` 的压缩实现就是这一口径。本卡只把「是否交出」抽成
//! 端口，不实现 ROM 成本模型、不改默认行为，避免 #496 落地时再动 `FrameEngine` 主干。
//!
//! 端口边界：
//! - 输入 [`RoomDrawCtx`]：绘制上下文的最小集合（剩余结构数 / 进度游标 / 房间尾标记）。
//! - 输出 [`RoomDrawYield`]：`Continue`=本 tick 不交出；`Pause{frames}`=停 `frames` 帧再继续。
//! - 策略对象由 `FrameEngine` 持有（默认 [`CompressedToday`]），`#496` 换实现即可。

/// 房间绘制上下文（最小集合；未列字段一律不进端口）。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RoomDrawCtx {
    /// 本次绘制尚未落地的结构数（`DrawObject` 链剩余；压缩实现下调用方填 0）。
    pub structures_left: u8,
    /// 绘制进度游标（结构流字节偏移；调用方按实际流位填）。
    pub cursor: u8,
    /// 房间尾已到达（`DrawRoom` 0xFF 直终径/`EndOfRoom` 已写）。
    pub room_end_reached: bool,
}

/// 本 tick 的停顿决策。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RoomDrawYield {
    /// 不交出：绘制在调用拍内跑完（现状）。
    Continue,
    /// 交出：停 `frames` 帧后继续（`frames` 为 3..=254 的契约留待 #496 定义，本卡不校验）。
    Pause { frames: u8 },
}

/// 房间绘制暂停口径（#498）：`Rom`=按 ROM 成本模型在安全边界交出；`Off`=现代优化路径
/// （同拍跑完，不算 bug——只是不与 ROM 帧轴对齐）。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RoomDrawPause {
    /// ROM 口径：绘制超过本帧预算时在检查点交出（跨 tick 续跑）。
    #[default]
    Rom,
    /// 关闭暂停：一次性跑完（默认实现之前的 `CompressedToday` 行为）。
    Off,
}

/// ROM 成本口径的停顿策略（#498 起的默认实现）。
///
/// 判定输入是 [`RoomDrawCtx`]：只要还有待绘结构且房间尾未到，就按 `frames=1` 交出；
/// 细节预算（cycles）留给接线方按 `FRAME_CYCLES - work_cycles` 计算后填 `structures_left`。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RomDrawCost {
    /// 暂停口径（`Rom`/`Off`）。
    pub pause: RoomDrawPause,
}

impl RoomDrawYieldPolicy for RomDrawCost {
    fn decide(&self, ctx: RoomDrawCtx) -> RoomDrawYield {
        match self.pause {
            RoomDrawPause::Off => RoomDrawYield::Continue,
            RoomDrawPause::Rom => {
                if ctx.structures_left > 0 && !ctx.room_end_reached {
                    RoomDrawYield::Pause { frames: 1 }
                } else {
                    RoomDrawYield::Continue
                }
            }
        }
    }
}

/// 停顿策略端口。
pub trait RoomDrawYieldPolicy {
    /// 依据绘制上下文决定本 tick 是否交出。
    fn decide(&self, ctx: RoomDrawCtx) -> RoomDrawYield;
}

/// 默认实现：与现状完全一致——同拍跑完、不停。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CompressedToday;

impl RoomDrawYieldPolicy for CompressedToday {
    fn decide(&self, _ctx: RoomDrawCtx) -> RoomDrawYield {
        RoomDrawYield::Continue
    }
}

#[cfg(test)]
mod tests_room_draw_yield {
    use super::{CompressedToday, RoomDrawCtx, RoomDrawYield, RoomDrawYieldPolicy};

    #[test]
    fn compressed_today_never_yields() {
        let p = CompressedToday;
        for ctx in [
            RoomDrawCtx::default(),
            RoomDrawCtx {
                structures_left: 47,
                cursor: 0x80,
                room_end_reached: false,
            },
            RoomDrawCtx {
                structures_left: 0,
                cursor: 0xFF,
                room_end_reached: true,
            },
        ] {
            assert_eq!(p.decide(ctx), RoomDrawYield::Continue, "默认实现必须不交出");
        }
    }

    #[test]
    fn rom_cost_yields_only_with_pending_structures() {
        use super::{RomDrawCost, RoomDrawPause};
        let on = RomDrawCost {
            pause: RoomDrawPause::Rom,
        };
        let off = RomDrawCost {
            pause: RoomDrawPause::Off,
        };
        let pending = RoomDrawCtx {
            structures_left: 3,
            cursor: 1,
            room_end_reached: false,
        };
        let end = RoomDrawCtx {
            structures_left: 3,
            cursor: 1,
            room_end_reached: true,
        };
        let empty = RoomDrawCtx::default();
        assert_eq!(on.decide(pending), RoomDrawYield::Pause { frames: 1 });
        assert_eq!(on.decide(end), RoomDrawYield::Continue);
        assert_eq!(on.decide(empty), RoomDrawYield::Continue);
        assert_eq!(off.decide(pending), RoomDrawYield::Continue);
    }

    #[test]
    fn pause_decision_is_representable() {
        assert_eq!(RoomDrawYield::Pause { frames: 6 }, RoomDrawYield::Pause { frames: 6 });
        assert_ne!(RoomDrawYield::Pause { frames: 6 }, RoomDrawYield::Continue);
    }
}
