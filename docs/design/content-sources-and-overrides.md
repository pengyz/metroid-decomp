# 内容数据源与覆盖方案（Base / 现代覆盖源 / Resolved ContentPack）

> 2026-12-30 用户 m47913 提出：新增数据格式（转换后的房间数据格式、新增动作帧、存档房等）如何与 NES ROM dump 的内容共存，允许在 NES 数据之外设置额外数据源并覆盖；用户 m47925 要求由我决策并做对抗复核。本方案为最终设计（5 项决策已定），实施落在 Task 4.5/Task 5。

## 1. 决策摘要

| 议题 | 决定 | 说明 |
|---|---|---|
| 数据分层 | **Base ContentPack**（ROM 经 `pack-tool convert` 生成，只读、确定性、不入库）+ **现代覆盖源** `data/content/`（入库、JSON、manifest 有序）+ **Resolved ContentPack**（`pack-tool build` 合并/校验产物，运行时唯一加载） | Base 由 `content-equivalence` 对旧解码证明等价；覆盖源表达现代改动；Resolved 是唯一运行内容 |
| 房间 ID | 沿用 `RoomKey{area: AreaId, index: u8}`：NES 转换房 `index 0..=127`（实际 0..=46）；现代新增/覆盖房 `index 128..=254`；`255` 保留不用 | 复用存档/内容身份不破坏 v3 存档兼容；`base` 转换必须断言 NES 房号 <128 |
| `raw_room_number` | 保持 `u8`：Base 格保留原始房号（含越界值）；现代覆盖格写 `255` 且 `instance.is_some()` | `instance` 存在与否决定该格是否有房间；validate 补规则 |
| 多屏/大房间 | 本轮保持单屏 `32×30`；`width_tiles/height_tiles` 参数化保留；多屏/跨屏定义留待 schema v2 | 大房间由多个相邻单屏实例/房间组合；运行时本轮只接受 `32×30` |
| 源格式 | **JSON**（复用 workspace 已有 `serde`/`serde_json`，不引入 TOML） | `game-core` 内容模型在 `serde` feature 下可序列化；覆盖 ops/合并逻辑归 `pack-tool` |
| 覆盖粒度 | 显式 ops：Room `add/replace/patch/remove`；Cell `set/patch/remove`；Area `patch` | 层有序，后层覆盖前层；同层同目标重复报错；patch/remove 目标不存在报错；build 全有或全无 |
| Base 锁定 | `manifest.json` 记录 `base.schema_version` 与 `base.checksum`；不匹配默认失败，仅 `--allow-base-drift` 可继续并写入构建报告 | 防 ROM 转换器静默漂移导致覆盖错位 |
| RoomGraph | 不直接覆盖；`pack-tool build` 从最终 rooms/cells/specials 重算门/电梯/开放边 | 避免图与内容不一致；覆盖后 validate 必须通过 |
| 资产 | content-addressed（`sha256` + `kind`）；现代资产源 `data/content/assets/`（PNG/JSON，逐项记录来源与许可）；NES 派生资产只出现在构建产物 | `ContentAssets` 在 schema v2 从仅引用扩展为带哈希/大小/种类，帧表从代码硬编码迁入覆盖源 |
| 版权/产物 | `data/content/` 只含人工编写覆盖与现代素材；Base 与 Resolved（含 NES 派生数据）生成到 `target/content/`，不入库；build 报告/基线只存 hash 与计数 | 遵守 ROM 数据不入库红线 |
| 运行时 | Task 5 起只加载 Resolved ContentPack bundle（`content.json` + `assets/`），无 ROM bank 读取、无 Base/覆盖分支 | 单一运行内容路径 |
| 与门禁关系 | `content-equivalence` 只验 Base（ROM→convert vs 旧解码）；覆盖正确性用 build attestation（空覆盖恒等；Resolved−Base 差异 ⊆ 声明目标集合；validate/重算图通过） | 覆盖是显式分歧，不承诺与 NES 等价 |

## 2. 数据流

```
rom/Metroid (USA).nes ──game-data──► pack-tool convert ──► Base ContentPack（只读，target/ 或 assets/，不入库）
                                                            │
data/content/{manifest.json, layers/*.json, assets/*} ──► pack-tool build ──► Resolved ContentPack bundle
                                                            │                      target/content/{content.json, assets/}
                                                            ▼                      （或 build 指定路径）
                                                    BuildReport（命中/未命中、attestation、base 漂移）
运行时（game-app/game-pc）──加载 Resolved ContentPack──► game-core（唯一内容模型/规则）
```

- `convert`（Task 3 已有 `convert_from_assets()`，新增 CLI 入口与 `--out`）生成 Base；schema 为当前 `CONTENT_SCHEMA_VERSION=1`（Base 不产出覆盖/现代对象）。
- `build --base <base.json> --overlay data/content --out <dir> --report <path>`：读取 Base + 按 manifest 顺序应用覆盖层 + 合并资产 + 重算 `RoomGraph` + 重新 `validate()` + 计算 Resolved checksum + 输出 bundle 与报告。
- 空覆盖（manifest 无 layers）时 Resolved 的规范内容（除来源/报告外）必须与 Base 等价（`Resolved == Base` 不变量，gate/test 断言）。

## 3. 覆盖源目录与格式

```
data/content/
  manifest.json
  layers/
    00-modern-rooms.json
    10-modern-cells.json
    20-modern-areas.json
  assets/
    frames/samus-modern.json      # 现代动作帧表（task 5 接入渲染）
    tiles/<name>.png
    palettes/<name>.json
    LICENSE.md                    # 每个资产的来源/许可逐项登记
```

### 3.1 manifest.json

```json
{
  "schema": 1,
  "base": { "schema_version": 1, "checksum": "<Base ContentPack checksum>" },
  "layers": [
    { "id": "modern-rooms", "path": "layers/00-modern-rooms.json" },
    { "id": "modern-cells", "path": "layers/10-modern-cells.json" }
  ],
  "assets": [
    { "path": "assets/frames/samus-modern.json", "kind": "frame_table", "source": "自制", "license": "项目内" }
  ]
}
```

`base.checksum` 由固定 ROM 内容确定，可入库（hash 不是数据本体）；读者/CI 无 ROM 时只跑 synthetic 测试，不重建 Base。

### 3.2 层文件（ops）

```json
{
  "rooms": [
    { "op": "add", "key": {"area": 0, "index": 128}, "definition": { "key": {"area": 0, "index": 128}, "width_tiles": 32, "height_tiles": 30, "tiles": ["..."], "base_palette": 0, "tileset": null, "room_type": "Save", "music": null, "effect": null, "objects": [] } },
    { "op": "replace", "key": {"area": 0, "index": 9}, "definition": { "...": "完整 RoomDefinition" } },
    { "op": "patch", "key": {"area": 0, "index": 11}, "patch": { "base_palette": 3, "music": 12 } },
    { "op": "remove", "key": {"area": 1, "index": 200} }
  ],
  "cells": [
    { "op": "set", "cell": {"area": 0, "map_x": 3, "map_y": 14}, "raw_room_number": 255, "room": {"area": 0, "index": 128}, "specials": { "special_doors": [], "power_ups": [], "special_spawns": [], "elevators": [], "tourian": [], "palette_change": false } },
    { "op": "patch", "cell": {"area": 0, "map_x": 3, "map_y": 14}, "patch": { "specials": { "palette_change": true } } },
    { "op": "remove", "cell": {"area": 0, "map_x": 3, "map_y": 14} }
  ],
  "areas": [
    { "op": "patch", "area": 0, "patch": { "name": "Brinstar", "music_flag": 1 } }
  ]
}
```

规则：
- 同一层内同一目标（room key / cell 坐标 / area）出现多次操作 → 构建错误；同一操作内 patch 只能含合法字段；未知字段拒绝。
- `patch` 语义：顶层字段出现即整体替换；`specials` 内按子字段出现即整体替换该子列表/布尔（不做隐式深合并）；对象/瓦片列表替换必须给出完整列表。
- `add` 目标已存在 → 错误；`replace`/`patch`/`remove` 目标不存在 → 错误（不做静默 no-op）。
- room index 校验：Base 定义 index 必须 `<=127`；覆盖 `add/replace` 新房间必须 `128..=254`；不能对 128+ 的房间做 `remove` 若仍有 cell 引用（validate 拦住）。
- 覆盖可改任意 Base 房间（index 0..46）的字段（含布局/对象/room_type）；如需新房间用 128+。
- 现代交互对象（存档站/地图站等）：schema v2 计划给 `RoomDefinition` 增加 `modern_objects`（`ModernObject` 枚举：`SaveStation{pixel_x,pixel_y}`/`MapStation{pixel_x,pixel_y}` 等）或等价 `RoomObject` 变体；Base 中为空数组；覆盖源可填。本轮设计只约定扩展点与字段命名方向，实施 Task 4.5 时补 spec/serde/validate，Base v1 字段保持兼容。

### 3.3 资产与动作帧

- 覆盖源可包含现代作者资产（自绘/授权），入库前在 `assets/LICENSE.md` 记录来源/许可；NES 派生素材（图块、调色板、CHR、地图瓦片等）不得进 `data/content/`。
- 资产以内容哈希标识：build 时对每个资产计算 `sha256`、大小、kind，写入 `ContentAssets`（schema v2 由 `AssetRef{id,name,byte_len}` 扩展为含 `sha256/kind/path`）；Resolved bundle 的 `assets/` 目录存放实际字节。
- 动作帧（`modern_frames.rs` 硬编码的 NES tile 组合）在 Task 4.5/Task 5 改为覆盖源中的 frame table（JSON：帧名、tile 来源（Base tileset 或现代 tiles 资产）、调色板、锚点/包围盒、镜像/翻转）；build 时校验引用完整，运行时经 `game-render` 帧表读取；在接入前 `modern_frames.rs` 行为保持不变。
- 基础图块/调色板/CHR 仍来自 Base（NES 派生），Resolved 中合并为带哈希的资产表；现代新图块/调色板/帧覆盖或新增到资产表。

## 4. 合并、校验与 attestation

`pack-tool build` 步骤（任一失败即整次构建失败，不写输出）：
1. 读 Base ContentPack（校验 schema/checksum/validate）与 manifest（`base.checksum` 比对；`--allow-base-drift` 时记录漂移警告到报告）。
2. 校验覆盖源：JSON schema、未知字段、ops 合法性、room index 分区、modern 房间尺寸（本轮必须 `32×30`，`tiles.len()==width_tiles*height_tiles`）、cell 坐标范围与引用房间存在。
3. 按 manifest 层顺序应用 ops；每层结束/最终记录命中目标集合（room/cell/area/asset）。
4. 合并资产（内容哈希、去重、许可字段保留）。
5. 由最终 rooms/grids/CellSpecials 重算 `RoomGraph`：门边目标解析同 `docs/spec/room-content-format.md` §4.3；电梯边同 §4.4（含 legacy_quirk 保留规则）；开放边同 §4.2/静态邻格；重算后重新 `validate()` 并计算 Resolved checksum。
6. 输出 Resolved bundle（`content.json` + `assets/`）与 BuildReport（层/op 命中、未命中=0、跳过数、base 漂移、Resolved checksum、attestation 结果）。

Attestation（测试 + 报告）：
- 空覆盖：`semantic_diff(Base, Resolved) == 0`（忽略 provenance/report 字段）。
- 非空覆盖：Base 与 Resolved 的差异集合必须等于「声明目标集合」下的差异（cell/room/area/asset id），不得出现未声明引用的改动（例如改 cell 后因重算边导致的边变化允许并记录，但需落在受影响边集合的预期内）。
- 覆盖后的 Resolved 必须通过 `validate()`；RoomGraph 与内容一致。

## 5. 与现有方案/门禁的关系

- **Task 3**：`convert_from_assets()` 产出 Base；无需修改等价定义（`content-equivalence` 只对 Base）。
- **Task 4**：`content-equivalence` 比较的是 Base vs 旧解码 D_nes；覆盖源不参与等价比较（覆盖是显式现代改动）。
- **Task 4.5（新增）**：`pack-tool` 覆盖源模型（overlay 加载/合并/attestation/资产表/build/CLI）+ `game-core` 内容模型 serde 与 schema v2 扩展（modern_objects/资产哈希/frame table 字段）+ synthetic fixture 测试；独立 verifier 复核。
- **Task 5**：运行时只加载 Resolved bundle（`game-app`/`game-pc` 增加 `--content` 路径与默认 `target/content/content.json` 或发布路径；`game-core` 房间/门/电梯/物品加载改读 ContentPack；`ModernRules`/`modern_rules`/`--modern-actions`/`player/modern.rs` 开关删除；`modern_frames.rs` 改为 frame table 读取；`SaveSnapshotV4`；v1–v3 迁移）。存档对未知 RoomKey（不在当前内容包）读取时明确报错（不静默回落），v4 schema 加内容 schema/必要校验字段。
- **Task 6**：门禁/文档收尾（新增 build attestation 测试可并入 `content-equivalence` 相关 gate 或独立测试，保持 content-equivalence 仅 Base）。
- **Task 7 现代化地图**：暂缓；实现时使用新的房间语义模型与 RoomGraph，地图数据可作为覆盖源/资产扩展。

## 6. 对抗复核记录

自我对抗（反方→化解）：
1. **`RoomKey.index u8` 编号分区够吗？** 127 个现代房/区 ×5 区 = 635 个；validate 检查 Base 索引 ≤127 与覆盖 128..=254；超出时 schema v2 扩 ID（`RoomKey` 变体或 `u16`），不做静默冲突；v3 存档只用 0..46，兼容。
2. **现代格 `raw_room_number=255` 与空/越界混淆？** 以 `instance.is_some()` 为存在判定；validate 规则：`instance.is_none()` 时 raw 可为 255 或越界房号；`instance.is_some()` 时 raw 可为 255（现代格）或 0..=46（Base 格），且 `room=key` 必须存在于 rooms。转换器保持原行为，build 校验。
3. **Base 漂移会静默错位**：manifest 锁定 base checksum；不匹配默认失败，`--allow-base-drift` 才继续并报告+要求重跑 content-equivalence；CI 无 ROM 不重建 Base。
4. **同层冲突/隐式合并**：同层同目标重复直接报错；patch 字段 set 语义（非深合并）；未知字段拒绝；失败不写输出（原子）。
5. **RoomGraph 与覆盖不一致**：graph 不直接覆盖，build 后重算 + validate；attestation 检查差异落在声明目标内。
6. **版权**：覆盖源仅人工数据/素材；Base 与 Resolved 均含 NES 派生数据 → 只生成到 `target/`（不入库）；报告/基线只含 hash/计数/ID。
7. **运行时多路径风险**：运行时只读 Resolved bundle；无 Base/覆盖分支；train/测试用同一加载器；`content-equivalence` 只验 Base 不混淆。
8. **存档兼容**：RoomKey 语义不变；v3 存档读取迁移到 v4；未知/越界 room key 报错而非静默；modern cell 不在旧存档中出现。
9. **多屏限制**：单屏本轮明确写入 validate；大房间语音/视觉会被拆分，但未来 schema v2 `RoomInstance` span/偏移扩展不破坏 v1 定义。
10. **资产/帧表迁移**：`modern_frames.rs` 冻结到 Task 5；frame table JSON 在 Task 4.5 定型，避免此刻改渲染；资产哈希进入 ContentPack v2 与 bundle，`pack-tool verify` 校验。
11. **便携/构建成本**：`serde` derive 走 `game-core` feature，不引入运行时 I/O；JSON 源体量不大；pack-tool 负责合并/哈希/校验。

## 7. 实施步骤（Task 4.5 与 Task 5 拆分）

1. `game-core`：内容类型加 `serde` feature（Serialize/Deserialize）+ schema v2 可选字段（`modern_objects`、资产哈希/kind、frame table）；`ContentAssets` 扩展；validate 补 RoomKey 分区/覆盖约束/资产引用；单测覆盖序列化往返、validate 负例。
2. `pack-tool`：`overlay.rs`（manifest/layers/ops 类型与加载）、`build.rs`（合并/重算图/validate/attestation/报告）、`assets.rs`（哈希/合并/许可）、CLI `convert`/`build`/`verify-content`；单测：空覆盖恒等、add/replace/patch/remove、同层冲突、层序、Base 漂移、无效引用拒绝、确定性 checksum、RoomKey 分区、版权字段（不入产物）。
3. 测试数据：`crates/pack-tool/tests/` 合成 Base fixture（最小 2 区/数房间）与覆盖 fixture；无 ROM 可跑 synthetic。
4. Task 5：运行时切换、Resolved bundle 加载、`--content`、存档 v4、modern actions/ModernRules 清理、`modern_frames` frame table 接入、渲染适配；每切片验证 + 独立 verifier。
5. 文档：更新 `docs/spec/room-content-format.md`（schema v2 字段）、`docs/superpowers/plans/2026-12-30-de-nes-fidelity.md` Task 4.5/Task 5、`docs/design/repo-map.md`（`data/content/` 与 bundle 产物路径）。

## 8. 验收判据（本设计实施后）

- `pack-tool build` 空覆盖产出与 Base 语义等价（synthetic + ROM 可用时实测）。
- 覆盖 ops 全部测试通过（add/replace/patch/remove、冲突/漂移/引用错误、确定性）。
- Resolved bundle `validate()` 通过、RoomGraph 与内容一致、checksum 稳定。
- 运行时只读 Resolved bundle；无 ROM bank 读取路径；存档 v4/v3 迁移测试通过。
- 独立 verifier 对 Task 4.5 与 Task 5 各给 pass；`content-equivalence` 继续只验 Base。
