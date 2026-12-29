# f467 `$0405` 组首写者定位（#404）

> 目标：把 #402 留下的“数值等于 F3AA 输出，但没有写入点证据”闭环。
> 结论：**首写者 = `07:F3AA`（Rust `slot_cycle.rs:38` 调用、`:175` 写），不是装载/Resting/绘制路径。**
> 五字节之所以是槽 0/2/4/5，来自 F3AA 的 `(x>>4)^FC` 在 **FC=195（奇）** 下的 bit6 结果；
> FCEUX 同事件在 **fc=468、FC=184（偶）** 执行同一 F3AA，得到互补槽组。首写者闭环，差因仍是首次 F3AA 的帧/FC。

## 0. 结论摘要

| 字段 | Rust f467 首写者 | 写值 | FCEUX 首次写 | 判读 |
|---|---|---|---|---|
| `$0405` slot0 | `F3AA`（`slot_cycle.rs:38→:175`） | `40` | fc468 `0405←00` | 同式，FC 奇偶相反 |
| `$0415` slot1 | `F3AA` | `00` | fc468 `0415←40` | 同式，FC 奇偶相反（非本帧差异字节） |
| `$0425` slot2 | 同上 | `40` | fc468 `0425←00` | 同上 |
| `$0435` slot3 | `F3AA` | `00` | fc468 `0435←40` | 同式，FC 奇偶相反（非本帧差异字节） |
| `$0445` slot4 | `F3AA`→`40`；随后 `framework.rs:840` 可见旗→`42` | `42` | fc468 `0445←00→18→1A` | F3AA 首写；可见位后置 |
| `$0455` slot5 | `F3AA`→`00`；`framework.rs:137` 清 bit5→`18`；`:840` 可见旗→`1A` | `1A` | fc468 `0455←40→42` | F3AA 首写；两条后续写 |
| `$0459` slot5 delay | `framework.rs:36 try_becoming_active` 的 `dec delay` | `00` | fc468 `0449←01→00` | 首次 F3AA/激活帧不同 |

`$0415/$0435`（槽1/3）在同一 Rust 帧由 F3AA 写 `00`；它们不是 f467 的差异字节（旧值也是0），但在 fc 变体里成为差异组。
**互补槽组的来源**：F3AA 的 bit6=`((x>>4)^FC)&1`，FC 奇→偶翻面，槽0/1、2/3、4/5 全部对调。

## 1. 证据与复现

### 1.1 Rust 侧（临时树，仓库零改动）

- 树：`/tmp/g402`（HEAD 的 worktree）。
- 插桩（只读分析，未提交）：
  - `crates/legacy-core/src/enemy/slot_cycle.rs:38` 调用前后；`:175` 写 `mem.write_ram(0x0400+x+5, nd)` 前打印
    `[F3AA] fc x slot d nd`。
  - `crates/legacy-core/src/enemy/state.rs:354`（`EnsFace::set_data05`）、`:498`（`Enemy::set_data05`）、
    `:517`（`set_delay`）加 `#[track_caller]`，打印 caller。
  - `crates/legacy-core/src/world/room_draw.rs::load_enemy` 入口打印 `[LOAD]`。
- 运行：

```bash
cd /tmp/g402
CARGO_TARGET_DIR=/tmp/t402target cargo build -q -p game-oracle --bin rust_screenshot
/tmp/t402target/debug/rust_screenshot \
  --schedule /tmp/r401b/scenario-rust.sched \
  --out /tmp/t404shots --state-out /tmp/t404state.jsonl \
  2>/tmp/t404.log >/dev/null
```

- 关键原始行（实际日志已落盘：`analysis/verify/404/rust_t404.log`，sha256 `a8ee9c7b2471f9bed35dc270921307c1757e020ef1494e808dbcc761fba15c55`：
  该文件由 `/tmp/t402f3aa.log`（F3AA 写前）、`/tmp/t402caller.log`（typed 调用者）、`/tmp/t402delay.log`（delay 写）
  按段拼接；插桩 patch 为 `analysis/verify/404/instrument.patch`，sha256 `5b0ac0a1fa08dbd24844dc2207c74b6901c95d1f43256cb5308c0824ea6bcd92`；
  FCEUX 原始写日志为 `analysis/verify/404/fceux_writes.tsv`，sha256 `d3109d7522b7d20b59b429617dac8129d74f7821407176e7aef2ab2286d3975f`）。
  复跑：`cd /tmp/g402 && CARGO_TARGET_DIR=/tmp/t402target cargo build -q -p game-oracle --bin rust_screenshot && /tmp/t402target/debug/rust_screenshot --schedule /tmp/r401b/scenario-rust.sched --out /tmp/t404shots --state-out /tmp/t404state.jsonl 2>/tmp/t404.log`。

- 关键原始行（`/tmp/t404.log`，盘上副本见上）：

```
[F3AA] fc=195 x=50 slot=5 d=00 nd=00
[F3AA] fc=195 x=40 slot=4 d=00 nd=40
[F3AA] fc=195 x=30 slot=3 d=00 nd=00
[F3AA] fc=195 x=20 slot=2 d=00 nd=40
[F3AA] fc=195 x=10 slot=1 d=00 nd=00
[F3AA] fc=195 x=00 slot=0 d=00 nd=40
[D05E] fc=195 slot=5 val=18 caller=enemy/framework.rs:137:31
[D05E] fc=195 slot=5 val=1A caller=enemy/framework.rs:840:31
[D05F] fc=195 slot=5 val=1A caller=present_nes/enemy_sprite.rs:130:21
[D05E] fc=195 slot=4 val=42 caller=enemy/framework.rs:840:31
[D05F] fc=195 slot=4 val=42 caller=present_nes/enemy_sprite.rs:130:21
[DELAY] fc=195 slot=5 val=00 caller=enemy/framework.rs:36:27
```

- 同窗口没有 `[LOAD]` 行；`enemy_check_if_visible_inner`（`enemy/prep.rs:25`）只返回 bool，无写点。

### 1.2 FCEUX 侧（真实影片，2.2.3 Windows/Wine）

- 仓库外脚本 `/tmp/f404/probe.lua`：`memory.registerwrite` 挂 8 个地址，记录 `df/fc/addr/val`，470 帧。
- 命令（在 `analysis/fceux223-win`，需 `lua51.dll` 等同目录）：

```bash
WINEDEBUG=-all wine fceux.exe -nothrottle -pause 0 -readonly 1 \
  -playmovie 'Z:\home\peng\workspace\metroid-decomp\movies\lordtom-metroid-100p.fm2' \
  -lua 'Z:\tmp\f404\probe.lua' \
  'Z:\home\peng\workspace\metroid-decomp\rom\Metroid (USA).nes'
```

- 日志 `/tmp/f404/writes.tsv`：f466 无目标写；f467（`df=467,fc=468`）首次 F345/F3AA 按槽 5→0 写：
  `0455←40→42`、`0445←00→18→1A`、`0449←01→00`、`0435←40`、`0425←00`、`0415←40`、`0405←00`。
- 顺序与 Rust `x=50→00` 相同；差异是 Rust 在 **fc195** 先跑，FCEUX 在 **fc468** 才跑。

## 2. 为什么是槽 0/2/4/5

F3AA 的写值：

```
bit6 = ((x>>4) ^ FC) & 1
Rust fc195（奇）：slot0(0)^1=1、slot1(1)^1=0、slot2=1、slot3=0、slot4=1、slot5(5)^1=0
FCEUX FC184（偶）：slot0=0、slot1=1、slot2=0、slot3=1、slot4=0、slot5=1
```

- Rust f467 可见的槽0/2/4/5 中，0/2/4 bit6=1 → 写 `40`；slot5 bit6=0 → 保留旧低7位后 `00`。
- 随后 `framework.rs:840` 给可见槽置 bit1（slot4 `40|0x02=42`、slot5 `00|0x02|0x18=1A`），
  `framework.rs:137` 先清 slot5 bit5，`present_nes/enemy_sprite.rs:130` 再走 `EnsFace` 重写同值。
- FCEUX 在 FC 偶数下写 slot0/2=00、slot1/3=40；槽4/5 的 `40/42` 与 `00/18/1A` 是可见旗/延迟后续，
  不是另一个首写者。
- 因此“槽 0/2/4/5 成组”不是装载路径的槽选择，而是 F3AA 的槽对奇偶 + 可见性后续。

## 3. 否证与确认

| 候选 | 判据 | 结果 |
|---|---|---|
| `enemy_check_if_visible_inner` | 是否有写调用 | **排除**：`enemy/prep.rs:25` 只读 / 返回 bool，无 `set_data05`/`write_ram` |
| `putm`（`enemy/state.rs:323`） | 是否是首写者 | **排除为首写者**：它是 typed `set_data05` 的底层落点；F3AA 的写直接走 `slot_cycle.rs:175 write_ram(0x0400+x+5)`，不经过 `putm`；本窗口 `[D05E]/[D05F]` 调用者只有 `framework.rs:137/840` 与 `enemy_sprite.rs:130`，均为 F3AA 后的可见位/清位，不是首写 |
| `LoadEnemy`/装载 | f466→f467 是否有 `[LOAD]` | **排除**：该窗口无 LOAD 日志；d05 首写发生在 F3AA |
| Resting/激活路径首写 | `set_data05` 调用者 | **排除为 d05 首写**：`framework.rs:137/840` 只会改 bit5/bit1，不生成 bit6=40 |
| F3AA | 首写值/槽序/调用点 | **确认**：fc195 `slot5→0` 的顺序、`d=00→nd=40/00` 与页面逐字节一致 |
| delay 独立机制 | 首个 delay 写 | **否证为独立根因**：`framework.rs:36` 的 `dec delay` 是 F3AA/激活同帧后续，FCEUX 也只在该批写 |

## 4. 仍未闭环的部分

- F3AA 的“首写者”已闭环，但**首次 F3AA 为什么在 Rust f467、FCEUX f468** 仍属 boot 分派/FC 相位问题（#397/#401 的窗口），不是本卡的写点问题。
- `FC` 在 Rust 首写时=195、FCEUX=184；两者奇偶相反是 5B 互补的直接原因。该差不是新内容缺陷，不能通过改 `$0405`/F3AA 公式修。
- 下一步（不属本卡）应在 boot 分派处同时对齐首次 F345 帧与其读到的 FC，再重测 f467/f468；禁止帧号特判。

## 5. 边界

- 只分析 `$0400-$04FF` 的 5 个首差字段；`$0415/$0435` 只作为槽组对账出现。
- 临时树/插桩不入库；`crates/` 零改动；check PASS25/0/3/1。
- FCEUX `registerwrite` 的 `df` 是 `frameadvance` 计数（f1=1），`fc` 是 `emu.framecount()`；本卡按 df 报帧、fc 仅作对照。
