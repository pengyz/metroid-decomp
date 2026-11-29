//! lag 帧表 oracle（#201）——**由 `tools/lag_oracle_table.py` 生成，禁止手改**。
//!
//! 当前为**空表占位**：表源口径（Mesen cputrace 的 lag 规则 vs #195 D 集）还没
//! 裁定（见 `docs/design/lag-oracle-table.md` §5 与 Task #201 thread）。生成器
//! 就绪后本文件会被覆盖，`LAG_FRAMES` 变成实测帧列表、`ACTIVE` 自动转真。
//!
//! 消费点：`frame/engine.rs::FrameEngine::tick_frame_with`——帧号命中本表时把
//! `NMI_STATUS` 置 1（等价于上一拍留下的 bogged 门：该帧 NMI 内块跳过、主循环体
//! 照跑），tick 尾 `settle_iteration` 清 0。模型判定（#199）退成观测面，不再
//! 驱动 `iter_bogged`（避免表帧与模型帧叠加成双跳）。

/// oracle lag 帧（升序）。
pub(crate) const LAG_FRAMES: &[u32] = &[];

/// 表是否已启用（表非空）。空表时保持 #199 模型判定原行为。
pub(crate) const ACTIVE: bool = !LAG_FRAMES.is_empty();

/// 本帧是否 oracle 记录的 lag 帧。
pub(crate) fn is_lag(frame: u32) -> bool {
    is_lag_in(LAG_FRAMES, frame)
}

/// 查表（二分；`table` 必须升序）——测试可注入合成表。
pub(crate) fn is_lag_in(table: &[u32], frame: u32) -> bool {
    table.binary_search(&frame).is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_table_has_no_lag_frames() {
        assert!(!ACTIVE, "空表不能启用 oracle 门（保持 #199 原行为）");
        assert!(!is_lag(1));
        assert!(!is_lag(1860));
    }

    #[test]
    fn lookup_is_exact_frame_match() {
        let table = [3u32, 7, 14, 1860, 1861];
        for f in table {
            assert!(is_lag_in(&table, f), "表内帧 {f} 必须命中");
        }
        for f in [0u32, 1, 2, 4, 1859, 1862, 100_000] {
            assert!(!is_lag_in(&table, f), "表外帧 {f} 不得命中");
        }
    }
}
