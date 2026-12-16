# 旧架构退役账本

日期：2026-12-16（阶段 0 / WP0.6）
依据：`docs/design/modern-rewrite-charter.md` §4、`docs/design/modern-rewrite-development-plan.md` §5、`docs/spec/presentation-contract.md` §8。

## 1. 目的与使用方式

本文件不是进行中的任务表，而是**按切片登记的退役单元清单**：阶段 1–4 每完成一个语义切片或进入阶段 4 整体退役时，在此登记“旧模块/文件/符号 → 新内核替代位置 → 删除前置条件”。未填写的“新内核位置”表示阶段 1–2 尚未实现；不得因本表存在而提前删除仍被运行的代码。

## 2. 旧核心冻结基线

- 提交 `f922c960`（2026-12-16）：旧 `game-core` 冻结为**参考实现与交叉对照**。此后不再向旧核心增加新的 NES 字节面批次（`entity-owned-memory-plan` / `ram-layer-retirement` 既有计划冻结为历史，已完成批次保留）。
- 旧核心只做**保真修复**（行为一致性 bug 修复必须带差分证据），不为现代化改造新增容量；阶段 0 为测试台新增的只读观测访问器与 `ENDING_TYPE` 常量（`ece54644`）属观测适配例外，不改变旧核心行为。
- 现有 1564 个 Rust 测试继续作为旧实现的回归网（`f922c960` 时 1553 + 阶段 0 观测测试 11：`ece54644` +7、`0bc53ecb` +4），直到阶段 4 删除。

## 3. 切片映射 S1–S6 ↔ 宪章五切片

| 规划切片 | 宪章阶段 2 切片 | 说明 |
|---|---|---|
| S1 玩家与武器 | 玩家动作与战斗（动作/物理/武器） | 移动、跳跃、碰撞、能量/导弹/炸弹、受击/无敌、武器与投射物 |
| S2 世界与呈现 | 世界与转场 | 房间、滚动、相机、HUD、门、电梯、区域切换、转场 |
| S3 敌人与投射物 | 敌人与投射物 | 敌人 AI、生成器、敌弹、碰撞、已登记敌人全量 |
| S4 道具与进度 | 玩家动作与战斗（道具与进度） | 掉落、拾取、能力道具、进度与门禁条件 |
| S5 流程完备 | 流程与叙事 | 标题、密码、Boss、结局、死亡/重生、模式切换 |
| S6 音频 | 音频 | 声音事件层 + 保真音频后端（APU 语义，含 `BUG-090` 重估） |

## 4. 退役单元表

共享基础设施（`memmap/`、`ram_map.rs`、`frame/` 的 NMI/帧组织、`state.rs` 调度层、`memmap/raw.rs` 地址路由）**不在切片内拆删**，作为阶段 4 整体退役单元。

| 切片 | 旧模块/文件 | 旧符号/入口（代表） | 新内核对应位置 | 删除前置条件 |
|---|---|---|---|---|
| S1 | `crates/game-core/src/samus/{control,handler,physics,integrators,state,health_change,death}.rs` | `Samus` 状态机、`samus` 移动/碰撞/受击方法 | 阶段 1–2 新内核（玩家模拟） | 新内核玩家切片 T2 全绿 + T1 通过；旧实现标注“仅交叉参考” |
| S1 | `crates/game-core/src/weapon/`、`crates/game-core/src/memmap/samus_projectile_face.rs` | 武器/弹体槽契约与更新 | 阶段 1–2 新内核（武器/投射物） | 同上 |
| S2 | `crates/game-core/src/world/`（含 `camera/`、`object_globals.rs`、`room_*`）、`crates/game-core/src/ui/hud.rs` | 房间、滚动、相机、HUD、门、电梯、区域切换 | 阶段 1–2 新内核（世界模拟 + 呈现） | 世界切片 T2 全绿；`present_nes` 兼容层约定确认 |
| S2 | `crates/game-core/src/render/`、`crates/game-core/src/present_nes/`、`crates/game-present-nes/` | 帧呈现、精灵/OAM/VRAM 投影 | 阶段 1 中立呈现层 + 保真后端替代；旧呈现留作交叉对照 | 新后端像素 smoke 通过；兼容层删除条件满足 |
| S3 | `crates/game-core/src/enemy/`（`motion`/`AI`/各敌种/生成器） | `enemy_move`、敌种 AI、生成/槽循环 | 阶段 2 新内核（敌人与投射物） | 敌人切片全量 T2 全绿；bug-ledger 未决项逐条处置 |
| S3 | `crates/game-core/src/enemy/en_projectile.rs`、碰撞/爆炸相关 | 敌弹/爆炸/碰撞 | 阶段 2 新内核 | 同上 |
| S4 | `crates/game-core/src/pickup/`（`powerup.rs`、`spawn.rs`）、`memmap/pickup_quota_face.rs` | 掉落/拾取/能量与能力道具 | 阶段 2 新内核（道具与进度） | 道具切片 T2 全绿 |
| S5 | `crates/game-core/src/title/`（`intro`/`bridge`/`ending_sprites`/`gfx`）、`crates/game-core/src/ending/`、`input/` 的密码输入路径、`crates/game-core/src/ui/password.rs` | 标题、密码、结局、死亡重生流程 | 阶段 2 新内核（流程与叙事） | 流程切片 T2 全绿 + 整片 T1 |
| S6 | `crates/game-core/src/sound/`（`music`/`sfx`/`state`/`hook` 及 `mod.rs` 内联 `pub mod addrs`）、`memmap/sound_ram_face.rs` | 音效/音乐事件、APU 通道状态 | 阶段 2 新内核（音频事件）+ 保真音频后端 | 音频事件 T2 全绿 + 人听确认 |
| S6 | `crates/game-platform/src/apu.rs`（APU 波形合成） | APU 写入语义 | 阶段 2 保真音频后端 | 人听确认与 `BUG-090` 重估 |

**阶段 4 整体退役单元（共享，一次删除）**：`crates/game-core/src/memmap/`（含 `raw.rs`、`storage.rs`、`nesmap.rs`、全部 `*_face.rs`）、`crates/game-core/src/ram_map.rs`、`crates/game-core/src/state.rs`、`crates/game-core/src/frame/`（NMI/帧组织/调度；`runtime` 在 `crates/game-platform/src/runtime.rs`，不属于 game-core `frame/`，待新内核不依赖后一并评估）、`crates/game-core/src/entity/`（`projection.rs`、`enemy.rs`、`world.rs` 及其字节面）、`crates/game-core/src/input/`（旧输入调度）。具体删除清单在阶段 4 前按依赖分析补全。

## 5. 现有测试去向

阶段 0 读数（截至 `05408ffb`）：`cargo test --workspace` = 1564 passed（`f922c960` 时 1553 + 阶段 0 契约访问器/观测测试 11：`ece54644` +7、`0bc53ecb` +4；`71449b3d` 时快照为 1560）。各 crate `#[test]` 计数：game-core 1376、game-data 66、game-domain 16、game-leaf 19、game-oracle 11、game-platform 18、game-present-nes 7、game-shell 31、game-tools 20。分类：

1. **语义测试（迁移为切片语义测试）**：`samus/tests.rs`、`enemy/*` 的行为/AI 测试、`title/bridge.rs` 密码流程测试、`sound/*` 事件测试、`ending/*` 结局测试、`pickup/*` 测试、`world/*` 转场/相机测试、`frame/memory.rs` 中“行为语义”断言。→ 阶段 1–2 迁移为对应切片的契约测试（`data/contract/`）或新内核语义单测。
2. **内存布局耦合测试（随旧核心删除）**：`memmap/*` 地址面/往返测试、`entity`/`projection.rs` 与 `frame/memory.rs` 的 MSS/restore manifest 测试、`frame/{nmi,tick}.rs` 的地址级验证、`enemy/state.rs` 视图测试（`EnemyRam`/`EnemyWram` 字节面）。→ 登记为删除单元，不迁移。
3. **工具/门禁/契约测试台（保留）**：`game-data`（66）、`game-platform`（18）、`game-shell-pc`（31）、`game-tools`（20）、`pack-tool`、`game-domain`（16）的测试；`tools/tests/test_contract_*.py`、`tools/tests/` 其余测试；门禁工具测试保留到阶段 4 门禁切换后按新门禁留存。
4. **旧核与旧宿主整体退役**：`game-leaf`（19 个测试）随旧核心在阶段 4 删除、不迁移；`game-oracle`（11 个测试）为旧差分宿主/适配层，随旧架构退役，新的表现层测试台由 `tools/contract/` 承担；`game-present-nes`（7 个测试）为保真 NES 呈现后端，阶段 1–2 兼容层期间保留，阶段 4 删除旧核心时按新后端替换/迁移。

## 6. 共享依赖与兼容层

- `game-present-nes`、`game-data` 的公共 API 在阶段 1–2 改造期间保持兼容（必要时加兼容层过渡）；公共 API 变更必须让旧核心回归网（1564 测试，阶段 0 读数）保持通过，直到阶段 4 删除旧核心并一并删除兼容层。
- shell（`game-shell-pc`）对旧核心的 bridge 观察代码保留到阶段 4；契约观测参数为阶段 0 的测试适配，不影响缺省行为。

## 7. 与新内核/门禁切换的关系与验收

- 阶段 1–2：按切片实现新内核 → 每个切片完成后更新本账本（旧实现标“仅交叉参考、不再扩展”）；可独立安全删除的单元立即登记；不可独立删除的归入阶段 4 整体退役单元。
- 阶段 4：删除旧 `game-core`、`game-leaf`、`memmap`、`ram_map`、`raw` 路由、NMI 帧组织与整体退役单元；退役 `nes-map`、`no-raw-addr`、`raw-surface`、`semantic-purity` 等字节面门禁与 `tools/entity_ownership.py --check`（不是 `gates/cli.py` 注册门禁），替换为表现层契约门禁 + `architecture-boundary` + 领域单元测试 + ROM/资产门禁；门禁改动单独提交、写证据、不得弱化判据。
- 退出条件与宪章 §4 阶段 4 一致：新内核成为默认路径、旧核心不参与默认运行、契约与 T1 通过、独立复核 pass。

## 8. 未决与风险

- 整片 T1 any%（`eien86-6725M`）当前路径在阶段 0 只实测到“oracle 输入路径可运行但未到结局”（见 `docs/findings/presentation-contract-phase.md` §5），阶段 2 出口需解决或按用户裁定登记。
- `BUG-090` 及旧 `docs/bug-ledger.md` 中“Stage A 保真保留、Stage B 修复”的条目需在 S1–S6 切片实现时逐条登记到新内核与退役账本。
- `game-present-nes`/`game-data` 公共 API 兼容层的具体边界在阶段 1 竖切时确认。
- 测试分类是“按类型归纳”，逐条迁移映射在阶段 1–2 每切片收口时补全到本表。
