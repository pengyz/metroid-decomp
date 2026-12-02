# FCEUX oracle 接入主线：工具与基线（#294）

日期 2026-12-02。承接 #293 `docs/design/fceux-oracle-plan.md`（PoC 已验证）与 #284/#287 的 Windows FCEUX 2.2.3 身份。

## 1. 工具

`tools/fceux_oracle.py`（本次新增，纯标准库）：

| 子命令 | 作用 | 默认 |
|---|---|---|
| `capture --out DIR [--frames 2400] [--twice]` | `xvfb-run -a wine fceux.exe -playmovie … -lua …` 跑影片，逐帧写 `$0000-$07FF`（2048B/帧，1 基），另出 `frames.jsonl`（`{"f":N,"w":{"ens":"512 hex"}}`） | 2400 帧 |
| `diff --dump rams.bin --rust state.jsonl [--json F]` | FCEUX 页 vs Rust `w.iram` 的 `$0400-$04FF` 同帧比较 | `--start 28`、`--end 2400` |
| `mesen-diff --dump --mesen` | FCEUX vs Mesen 的 `$0400` 页同帧交叉校验（**不是判等**） | 同上 |
| `--check [--rust F] [--dump F]` | 自检：dump sha 必须 `0cb28d59…`；有 Rust 时首分歧必须 f467 5B | CI 外可跑 |

**索引口径（写死）**：dump 是 1 基帧号，frame f 在 `(f-1)*2048`，`$0400-$04FF` 在帧内 offset `0x400`；拿 `f*2048` 会变成「FCEUX f+1 vs Rust f」（f467 假 8B）。Rust 侧 `w.iram` 的 `[0x300:0x400]` 即 `$0400-$04FF`。

**默认起点 28 的理由**：FCEUX 上电 `$0400` 页是 `0xFF`、Rust 是 `0x00`，f1–f27 的 FF/00 差是初始化语义；`--start 1` 是已知假红。

## 2. 实跑读数（本机，2026-12-02）

```bash
python3 tools/fceux_oracle.py capture --out /tmp/fceux294 --frames 2400 --twice
# [capture] frames=2400 bytes=4915200 sha256=0cb28d59c28feedec59bc674fbc9e428b8bc8096c1b30bffd13b35c9dd95f0ed
# [capture] rerun sha256=0cb28d59c28feedec59bc674fbc9e428b8bc8096c1b30bffd13b35c9dd95f0ed identical=True

python3 tools/fceux_oracle.py diff --dump /tmp/fceux294/run1/rams.bin --rust /tmp/v293r/rust.state.jsonl
# first divergence f467: 5 bytes
#   $0405: fceux=00 rust=40
#   $0425: fceux=00 rust=40
#   $0445: fceux=00 rust=42
#   $0455: fceux=00 rust=1A
#   $0459: fceux=01 rust=00

python3 tools/fceux_oracle.py mesen-diff --dump /tmp/fceux294/run1/rams.bin \
  --mesen analysis/traces/fceux-poc/mesen2400.frames.jsonl
# Mesen cross-check first divergence f467: 5 bytes

python3 tools/fceux_oracle.py --check --rust /tmp/v293r/rust.state.jsonl
# sha match=True；first divergence f467 5B addrs=[$0405,$0425,$0445,$0455,$0459] match=True（rc=0）
```

- 两次独立 `xvfb-run -a wine` dump 逐字节相同（sha `0cb28d59…`），与 #293 一致（A）。
- 当前 HEAD Rust 无 lag 表 2400 帧首分歧 f467 5B，地址集合与卡面判据一致。
- `crates/` 零改动。

## 3. Mesen 降级（本次落实）

- `tools/tas_replay_diff.py --lag-oracle` 的 help 已标 **【辅助、非 FCEUX 真值】**：该表由 Mesen 生成，FCEUX 判等用 `tools/fceux_oracle.py`，不得用该表修正 FCEUX 相位。
- 历史 Mesen 产物（r184full、lag 表、`analysis/traces/fceux-poc/mesen2400.frames.jsonl`）**不删只降级**：f28–f466 可作交叉核对，f467 起不可作判等。
- `lag_plans` / `LAG_PLANS` 的代码语义本轮不改（属 #295+ 实现卡）；本文与工具 help 已明确「新判等不引用」。

## 4. 判等口径（FCEUX 为准）

| 层 | 判据 |
|---|---|
| L0 | ROM/影片/inputlog/exe sha 匹配（capture 前校验；不匹配 fail-loud） |
| L1 | 帧数连续、无早停；Rust 缺帧（span 未 tick）显式不可比 |
| L2 | `$0400-$04FF` 同帧逐字节；首分歧必须报 f/地址/两侧值 |
| L2' | lag 容错对齐只作诊断，不能把「对齐后相等」当 pass |

## 5. 边界与未覆盖

- 只验证 Windows 2.2.3 + Wine（Linux 版 CLI 不同）；dump 只有 CPU RAM（无 PPU/CHR/音频）。
- 只跑 2400 帧；结局窗口仍按 #281/#284 的独立判据。
- `--start 28` 后的 f1–f27 未判等（初始化语义，非行为）。
- 未改 `crates/`；未删除任何旧基线产物。

## 6. Rust 侧 `state.jsonl` 怎么来（自检用）

`diff`/`--check --rust` 需要 Rust 逐帧状态行（`w.iram` 为 `$0100-$07FF` 的 hex）。由现有 replay 宿主生成（会同时产生 Mesen 腿，Mesen 只作交叉证据）：

```bash
python3 tools/tas_replay_diff.py replay --inputlog movies/lordtom-metroid-100p.inputlog \
  --frames 2400 --out /tmp/r294 --allow-rust-missing
# /tmp/r294/rust.state.jsonl 即 diff --rust 的输入
python3 tools/fceux_oracle.py --check --rust /tmp/r294/rust.state.jsonl
```

`--check` 在找不到 dump 时返回 2（SKIP，不算失败）；dump sha 不匹配或首分歧不是 f467 5B 返回 1。
