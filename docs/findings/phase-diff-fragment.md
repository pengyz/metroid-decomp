
## 12. 落地实现（2026-12-12，覆盖 §11 的 20% 数值）

§11 的「20% 阈值」未采用：用可复算的事件流等价判据替代（数据上 6 个片段全部 ≤20% 差异字节，但判据不依赖比例）。

- 纯函数：`tools/tas_replay_diff.py::phase_fragment_verdict` + `_phase_fragment_runs`（`joy_emu/joy_rust` 取自逐帧行，不依赖显示字段）。
- 判据：片段 `[a,b]`、`shift=b-a+1`；要求 ①emu 在 `[a,b]` 的 joy 事件值序列 == Rust 在 `[a-shift,b-shift]` 的序列（非空）；②片段之后的下一条 joy 事件两侧相同；③若提供状态事件流，`b` 之后尾部一致。三条全真才吸收。
- 报告：恒带 `phase_fragments` / `missing_frame_fragment` / `phase_fragment_frames`；净首分歧默认跳过已证片段（`--phase-fragment-absorb` 等价行为，无需开关）。
- 2400 帧实测（`--start 28 --emu fceux`）：吸收 6 个片段 `[467,471] [473,479] [481,481] [491,497] [499,505] [507,513]`，首分歧 **f467→f484**（`$0405` 10B，emu 0x40/rust 0x00），比较 2362、分歧帧计数仍 1917（未静默删帧，只改首分歧归属）。
- 单测 `tools/tests/test_phase_fragments.py`：3 passed（移位等价/事件丢失拒绝/离散片段）。
