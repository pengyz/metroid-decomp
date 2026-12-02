# #315 FCEUX 全片 RAM dump 主线化（2400→120540 帧）

结论：FCEUX oracle 侧 dump 从「只能到 2400 帧」扩到**任意帧数、可一次跑完整部影片**；
6000 帧与 2400 基线逐字节一致、两遍确定；全片 120540 帧产出 246,865,920 B（无头、每帧 2048 B）。

## 1. 参数化（`tools/fceux_real_movie.py dump`）

新增子命令（`run` 默认行为不变，`--frames` 仍默认 2400）：

```bash
python3 tools/fceux_real_movie.py dump --frames N --out DIR [--movie PATH] [--lua PATH]
```

- 内部复用既有 `analysis/traces/fceux-real/audit299.lua` 的 `mode=dump`：每帧 `memory.readbyterange(0x000,0x800)`
  写入 `DIR/ramsN.bin`（**无头**，frame n 在 `(n-1)*2048`）；
- 结束自动写 `DIR/ramsN.json`：`frames/bytes/frame_bytes/sha256/wall_s/movie/lua/layout`；
- 大小校验：期望 `N*2048`，不符返回 5（fail-loud）；每次先删旧文件，不追加。

## 2. 6000 帧验证（卡面第 2 条）

| 项 | 值 |
|---|---|
| 文件 | `analysis/verify/315/a/rams6000.bin` = `12,288,000 B` |
| sha256 | `cd131ba196e937f8a0525fc64f4980bf2344e9d0069f59a9112ae9c794993779` |
| 两遍 | A 8.1 s / B 11.8 s，**同一 sha256** |
| 前 2400 帧 | 与 `analysis/traces/fceux-poc/rams2400.bin`（`0cb28d59…f0ed`）**逐字节相同** |
| 默认 2400 | `dump --frames 2400` 重跑 = 同一基线 sha（`0cb28d59…`），证明默认行为没变 |

## 3. 全片 120540 帧（卡面第 3 条）

| 项 | 值 |
|---|---|
| 文件 | `analysis/verify/315/full/rams120540.bin` |
| 大小 | **246,865,920 B**（120540×2048，±0） |
| sha256 | `4270e29f4bff8c9d0e82d5fb1cdc50955b680dbefe9b3f9f4d3275b51bba579f` |
| 耗时/占用 | **166.6 s**，磁盘约 235 MiB |
| 跨产物 | full 的前 6000 帧与 `a/rams6000.bin` 逐字节相同；前 2400 与 `rams2400.bin` 逐字节相同 |

## 4. 抽样（卡面第 4 条）

`analysis/verify/315/sample20.json`（截断到 16 hex 的帧级 sha256）：

| 帧 | sha 前缀 | 帧 | sha 前缀 |
|---|---|---|---|
| 1 | `9230156049936eb0` | 6000 | `23396bfd100e3b76` |
| 2400 | `0bbd12a2c7f5dbc6` | 6001 | `95ba06e06f12df77` |
| 2401 | `879dc715f4193ad7` | 60000 | `819257619fc522fe` |
| 120000 | `addb13f26e75ffed` | 120539 | `c4f083ae24fece30` |
| 120540 | `c1def18af5b37459` | 2 | `9230156049936eb0`（与 f1 同） |

## 5. 复现

```bash
bash analysis/verify/315/repro.sh     # rc=0：两遍 6000 + 与 rams2400 逐字节断言
# 全片（167 s / 247 MB）：
python3 tools/fceux_real_movie.py dump --frames 120540 --out analysis/verify/315/full
```

## 6. 局限与边界

- `analysis/` 不入库，全片 dump 只在仓内可再生目录；复跑成本 ≈167 s / 247 MB。
- 本卡只扩 dump 能力，**不改** Mesen 腿口径与 TAS 判等；`crates/` 零改动。
- 每帧 2048 B 是 `$0000-$07FF`（CPU 地址）快照，不含 PPU/OAM/APU；与本项目 `w.iram/zp/wram` 口径不同，消费方需按 2048 B 整页解析。
