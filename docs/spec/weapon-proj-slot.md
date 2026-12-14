# 弹体槽结构体化：字段契约与迁移步骤

> 状态：S1（盘点与契约）产物。上位：[ram-layer-retirement-plan.md](../design/ram-layer-retirement-plan.md) 第 1 批 `weapon` 域。
> 本文件只记录**已取证**的事实与**未决**项；结构体设计在 S3 落码时定稿。

## 摘要

`weapon` 域的字节面由三部分组成：Samus 弹体槽（`$0300 + $D0/$E0/$F0`，每槽 16 B）、
武器表与弹体指针表（零页 `$5C-$5E`、`$71`）、炸弹半程状态。三者中**弹体槽**是结构体化的
首选目标：它是唯一被现代功能（新光束/新弹道）直接读写的状态。

本文件把弹体槽拆成字段表，标明每个字段的证据级别与未决项；迁移步骤见末节。

## 弹体槽布局（已取证）

```mermaid
flowchart LR
    subgraph 槽基址
      S0["slot $D0<br/>$03D0-$03DF"]
      S1["slot $E0<br/>$03E0-$03EF"]
      S2["slot $F0<br/>$03F0-$03FF"]
    end
```

- 槽基址 = `$0300 + slot`，`slot ∈ {$D0,$E0,$F0}`（三槽）。
  - 证据：`crates/game-core/src/weapon/projectile.rs:89`（`base = 0x0300 + page_index`）、
    `:63-66`（`update_samus_projectiles` 遍历 `[0xD0, 0xE0, 0xF0]` 并 `set_page_index(slot)`）。
  - 交叉：`refs/m1disasm/SRC/constants_ram.asm:877` 的 `SamusProjectiles` 段起 `$03D0`，
    与 `$0300+$D0` 一致。
- 每槽 16 B：`$03D0-$03DF` / `$03E0-$03EF` / `$03F0-$03FF`。
  - 证据：`crates/game-core/src/weapon/projectile.rs:16-40` 的 `y = (xb*8)|$80` 槽偏移与
    `$0300+y` 寻址；`y` 步长 8 用于**对象**数组，弹体槽步长 16（`constants_ram.asm:877`）。

## 字段表

| 偏移 | 语义 | 证据级别 | 证据 |
|---|---|---|---|
| `+0` | 状态（`wa_*`）：`1` 子弹 / `2` 波 / `3` 冰 / `4` 爆炸 / `5,8` 炸弹起爆 / `6,9` 炸弹计时 / `7,10` 炸弹爆 / `11` 导弹 / `0` 空 | A | `projectile.rs:64-83` 的 dispatch 与 asm 锚注释 `DoOneSamusProjectile ; 07:D4CB` |
| `+1` | y 坐标（格/像素口径见下） | B | `projectile.rs:329`（`read_ram(base + 1)`）、移动段写回 |
| `+2` | x 坐标 | B | `projectile.rs:330` |
| `+3` | 高分字节 / 朝向（变量名 `phi`，语义未定名） | B/C | `projectile.rs:331` 读入 `phi`；写点未取证 ⇒ **S2 必须定名** |
| `+4` | 动画帧计数器 | B | `projectile.rs:101`（`write_ram(base + 4, 0)` = 重置） |
| `+5` | 动画 id | A | `projectile.rs:99`（写 `0x1D` 或导弹 `0x91`） |
| `+6` | 动画 id（第二份） | A | 同上 `:100` |
| `+0x0A` | `isHit`（受击标记：`!=0` ⇒ 清并引爆） | A | `projectile.rs:216-221` 注释锚 `ExplodeIfHitSprite ; $D5DA` |
| `+0x0B` | `onScreen`（bit0=在屏；清 ⇒ 删弹） | A | `projectile.rs:208-212` 注释锚 `DeleteIfOffScreen ; $D5FC` |
| `+0x0F` | 存活倒计时（`dieDelay`） | A | `projectile.rs:269-272` 注释与 `dec` 语义 |

未决项只剩 `+3`（`phi`）与 `+7..+9/+0xC..+0xE` 区间（本批未见读写点）；S2 取证后才能进
结构体，在此之前只允许用 `未知字节` 占位并标 `// TODO(S2)`——禁止猜名。

## 槽外状态（同域但不同对象，不在本批）

| 位置 | 语义 | 处理 |
|---|---|---|
| `$0071` `UpdatingSamusProjectile` | 弹更新模式旗（0=非弹径即退） | 保留为 `Manager` 标量字段（无结构体价值） |
| `$005C/$005D` 弹指针表 | 命中门/雕像时的对象指针 | 属「对象数组」域，随 `world` 批迁移 |
| `$0366/$0367` 雕像命中计数 | `KraidStatueIsHit[]` | 小数组，随 `ui`/`world` 批 |
| `$0683` 三元 SFX | 命中音（已 typed：`tri_init_flags`） | 已迁移，本批不动 |

## 迁移步骤（每步独立复核）

| 步 | 动作 | 交付 | 复核者要验的事 |
|---|---|---|---|
| S1 | 盘点与字段契约 | 本文件 | 槽基址/步长/字段偏移是否逐条有证据；级别标注是否诚实（C 级不得写成 A 级） |
| S2 | 未决字段取证（`+3/+0x0A/+0x0B`） | 本文件字段表更新 | 每条新语义是否给出可复算命令（seed 行号/ROM 字节/运行 trace） |
| S3 | 落 `ProjectileSlot` 结构体 + 投影 | 新增 `weapon/state.rs`，`snapshot_nes` 投影 | 结构体字段与字段表一一对应；投影逐字节等价（单测） |
| S4 | 迁移消费者（`projectile.rs` 全部裸地址） | `read_ram/write_ram` 在该文件归零 | 是否还有裸地址；是否有 `struct { raw: [u8; 16] }` 式换名 |
| S5 | 等价验证 | 单测 + sem 对拍抽样 | 三槽状态迁移前后逐帧字节一致；L4 抽样不回退 |
| S6 | 门禁与提交 | 提交 | `check` PASS；`no-raw-addr` 账本下调；基线变更写明无回退 |

## 反模式（本批特别容易犯）

- 把 `+3` 命名为 `facing` 或 `hi` 而不取证——它是 C 级，必须留 `TODO(S2)`。
- 用 `u8` 数组包装成结构体冒充迁移（`struct Slot { bytes: [u8; 16] }`）。
- 迁移 `$0071` 这类**模式旗**时强行造结构体——它没有领域语义。
