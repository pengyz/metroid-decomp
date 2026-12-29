# RAM 层退役：状态改由 Rust 结构体持有

> 【2026-12-16 更正】架构路线已由 [modern-rewrite-charter.md](modern-rewrite-charter.md) 接替；本文连同其 typed 访问器阶段记录冻结为历史记录，不再执行。
> 状态：已裁定（2026-12-15，用户指令「删掉 ram 层，转换成 rust 结构体」）。
> 上位文档：[modern-architecture-foundation.md](modern-architecture-foundation.md)（§2.2 领域态为唯一真源、§3 八层）。
> 本文定义「怎么退」：目标、判据、逐域顺序、每步验收。
>
> 【2026-12-15 更正】本文的"typed 访问器"路线已被取代——用户裁定「不存在全局 mem 对象，每个类有自己的内存，
> 比如 Samus、Enemy，它们不会在内部把内存写入全局」，把 `mem.read_mem` 改名成 `mem.ctrl_shadow` 只是把通用读写换成操作语义，
> mem 实体还在，不算满足。**上位文档改为 [entity-owned-memory-plan.md](entity-owned-memory-plan.md)**（实体持有自己的字段、
> NES 布局只在装载/投影边界、批次按实体化重排）。本文保留作为历史记录与"typed 访问器"阶段的验收依据，
> 其 §3 逐域顺序不再执行。

## 摘要

`Manager` 目前仍持一块 NES 字节容器 `snapshot_nes()` 之外还有 `storage`（RAM 2KB + WRAM 8KB），
未迁移的子系统直接读写它。本计划把这块存储**彻底删掉**：让状态只以 Rust 结构体存在，
字节镜像降级为「给对拍用的投影」，由 `snapshot_nes()`（后续更名 `project_ram()`）单向生成。

```mermaid
flowchart LR
    subgraph 现状
        A1[子系统] -->|read_ram/write_ram| B1[(NesStorage<br/>RAM 2KB + WRAM 8KB)]
        B1 -->|snapshot_nes| C1[对拍/渲染]
    end
    subgraph 目标
        A2[子系统] -->|字段访问| B2[Rust 结构体<br/>唯一真源]
        B2 -->|project_ram 每帧一次| C2[(RamImage 2KB+8KB)]
        C2 --> D2[对拍/PROJ 校验]
    end
```

收益就是用户要的那条：现代功能只读结构体字段，不再认识任何 `$xxxx` 地址；对拍的字节面仍然存在，
但它是**产物**，不是存储。

## 现状盘点（2026-12-15 实测，可复算）

统计命令：`grep -rn "read_ram(\|write_ram(" crates/legacy-core/src/<域> | wc -l`。

| 域 | 裸 RAM 调用 | 文件数 | 备注 |
|---|---|---|---|
| `samus` | 903 | 5 | 位置/速度/动画/武器切换，动作扩展的主战场 |
| `frame` | 808 | 7 | 引擎胶水（NMI、tick、载房），多为中转而非领域状态 |
| `world` | 725 | 13 | 房间/相机/滚动/地形，地图扩展的主战场 |
| `enemy` | 370 | 22 | 敌槽与 AI，新敌人扩展的主战场（370=grep 行数；实测生产面 **229**，见 `docs/spec/enemy-ram-face.md` §0） |
| `title` | 141 | 3 | 标题/菜单/密码，存档 UI 的主战场 |
| `weapon` | 118 | 2 | 武器表与弹体槽 |
| `sound` | 94 | 3 | 声引擎状态（init 旗已迁移，其余仍是字节面） |
| `pickup` | 63 | 1 | 掉落与道具 |
| `ui` | 30 | 1 | HUD 写 OAM（呈现面，属最后一批） |
| `render` | 0 | 0 | 已全部 typed（`RenderState`） |

合计约 **3,252 处 / 57 文件**。另：`Manager` 已把 7 个域迁为 typed 真相面（`samus.status`、
`health_change`、`sound_init`、`object_globals`、`scroll_blocks`、`oam`、`enemies` 槽），
`storage` 的字段注释已写明「未来被 typed struct 逐域替换的那一层」——本计划就是把它替换完。

## 每域的验收判据（同一把尺子）

一个域算「退役」，必须同时满足：

1. **零裸地址**：该域 `crates/legacy-core/src/<域>/**` 内 `read_ram(`/`write_ram(` 调用数 = 0
   （`project_ram`/`snapshot_nes` 所在文件不计，它是投影，不是消费者）。
2. **结构体是真相面**：该域状态由结构体字段持有，字段名是语义（`energy`、`missiles`、`facing`），
   不是地址（`$0106`）或序号（`field_07`）。
3. **投影等价**：`project_ram()` 产出的字节面与迁移前逐帧逐字节相同（sem 对拍 / 单元快照）。
4. **回归不变**：`cargo test --workspace` 全绿、`gates/cli.py check` PASS、L4 抽样不回退。
5. **门禁收紧**：该域迁完后，`no-raw-addr` 的可下调账本 `--write` 掉对应条目（只减不增）。

## 迁移顺序（按「现代化需要 × 风险」排）

| 批次 | 域 | 为什么这个顺序 | 主要风险 |
|---|---|---|---|
| 1 | `weapon` | 118 处、2 文件，结构清晰（武器表 + 弹体槽），且新动作/新光束立刻要用 | 弹体槽与 `EnemyProjectile` 共址，要确认槽归属 |
| 2 | `pickup` | 63 处、1 文件，掉落物与「道具台」是新内容扩展的最小闭环 | **本批关闭**（PowerUps 面；S1–S3 各过独立复核；S4 见 `docs/spec/pickup-powerup-slot.md`）|
| 3 | `title` | 141 处、3 文件，存档 UI 要读写它 | **本批关闭（面 A：VRAM 写串面）**；S1/S2 各过独立复核，S4 见 `docs/spec/title-temp-vram-face.md`；密码校验跨帧忙等其余面留别批 |
| 4 | `sound` | 94 处（实测 130 处 raw 面 + 46 处 arch-coupling），音源格式替换的前提 | **本批关闭**（`$0600-$068D` 声音面 + zp `$E0-$E5` 指针具名化；S1/S2 各过独立复核；S4/S5 见 `docs/spec/sound-ram-face.md`；`apu_log` 未迁，符合计划约束） |
| 5 | `samus` | 903 处（实测生产面 **75 处**：handler 69 + physics 6；测试面 834 处留别批），新动作（下蹲射击/蓄力/新变身）的主战场 | **本批关闭**（生产面全迁；S1/S2 各过独立复核；S4/S5 见 `docs/spec/samus-ram-face.md` §7.4；登记缺口：OnFrozenEnemy 置 1 写点未移植，冻敌挡重力分支为死代码） |
| 6 | `enemy` | 370 处（实测生产面 **229** = 195 业务 + 34 边界件），新敌人扩展 | **本批关闭**（生产面 195 处迁 typed + 34 处边界件 EXEMPT；S1/S2 各过独立复核；读数见 `docs/spec/enemy-ram-face.md` §7.5；登记缺口：`enemy_type() & 0x0F` 与 asm 全字节索引不符，预存偏差，见 §7.2.4） |
| 7 | `world` | 725 处，地图/房间扩展 | 与渲染与载房窗耦合最深，放最后 |
| 8 | `ui` | 30 处，但全是写 OAM 的呈现代码 | 属呈现层，应随 P1a（`render::oam` 下沉）一起走，不是纯结构体化 |
| 9 | `frame` | 808 处，多数是胶水与中转 | 迁移后期只剩「帧/迭代」语义，届时按 §3 的 game 层收口 |

## 反模式（明令禁止）

- **不许保留「双份真相」**：迁移某域时，要么结构体是真相、字节面由投影生成，要么暂不迁；
  不允许「结构体写一份、RAM 再写一份」并长期共存。
- **不许为了少改调用点而让结构体暴露地址**：如 `struct Weapon { slots: [u8; 0x20] }` 这种
  「结构体只是数组换了名字」不算迁移，`no-raw-addr` 账本不认。
- **不许在对拍路径上按需重算**：`project_ram()` 每帧一次、确定性，禁止在读取端做惰性投影。
- **不许改验收判据**：字节面等价是硬判据；不许以「语义等价」替代逐字节等价。

## 与其它文档的关系

| 文档 | 关系 |
|---|---|
| [modern-architecture-foundation.md](modern-architecture-foundation.md) | 上位设计：为什么需要领域态、八层分层、P0–P7 顺序 |
| [core-module-boundaries.md](core-module-boundaries.md) | `legacy-core` 准入：映射层（`memmap`）地址只此一层，本计划让映射层只服务投影 |
| [data-driven-architecture.md](data-driven-architecture.md) | 数据表仍在 `game-data`；本计划只动「状态」，不动「数据」 |
| [fc-memory-projection-architecture.md](fc-memory-projection-architecture.md) | 投影面方法论的同源实践 |
