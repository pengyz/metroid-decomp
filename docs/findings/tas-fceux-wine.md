# FCEUX-wine 接管 oracle：整片到结局、L1 重判与首分歧重定（#442）

> 任务：`#442`。日期：2026-12-08。写面：本文件 + `analysis/verify/443/`；`tools/`/`oracle/` 只读；`crates/` 零改动。
> 基线代码：`c99b29e3`（含 #439）；HEAD `80e363c0`（仅文档差异）。

## §0 结论

1. **FCEUX-wine 能到结局**：同一 `movies/lordtom-metroid-100p.fm2` 跑到 **f122700**，内存证据：`AtEnding($6883)=1` 首现 **f120784**；`EndingType($6872)=5` 首现 **f121988**；`IsCredits($7B)=1` 首现 **f122565**。末帧 f122700 三项仍为 `5/1/1`。
2. **L1 重判 = PASS-ENDING**。旧 `FAIL-UNREACHED` 的说法基于只跑到 **f120540** 的读数；该片在 f120540 时 `EndingType=0/AtEnding=0/IsCredits=0`，但继续跑到 f122700 就出现完整结局/credits。**不是模拟器到不了结局，是旧跑截在结局前。**
3. **首分歧重定**：以 FCEUX-wine 为 emu 腿、当前 HEAD Rust 为对照，帧轴 `$0400-$04FF`：
   - 原始 f1 首分歧 `$0404` 128B（上电未初始化，已知非 ROM 行为）。
   - **跳过 boot 后（`--start 28`）首分歧 f468 `$0405` 8B**（FCEUX 0x00 / Rust 0x40）。
   - 旧 #440 报的整片 f1861 `$0401` 是 **Mesen/旧 emu 腿**读数；在新 FCEUX-wine oracle 下，**f468 就是首个内容分歧**，f1861 不是首分歧。
4. **Mesen2 退出 oracle 角色**：后续整片/L1/L2 判等只用 FCEUX-wine（`/tmp/fceuxwin/fceux.exe`，sha `6d5129bb…`）；Mesen 读数只作历史对照，不再作为真值。
5. **可复现**：FCEUX dump `rams.bin` 122700×2048=251,289,600B，sha `23813570…`；Rust fresh full state 120341 行，sha `225a3342…`；首分歧 JSON 在 `analysis/verify/443/`。

## §1 FCEUX-wine 跑到结局

### 1.1 两条命令（页面 dump 与结局变量分开）

两趟都从 f1 跑到 f122700，均用 `/tmp/fceuxwin/fceux.exe`；第一趟拿逐帧 `$0000-$07FF` 页，第二趟拿 `$6000-$7FFF` 里的结局变量。

```bash
cd /tmp/fceuxwin
# A) 页面 dump + 每帧 8 列 meta
WINEDEBUG=-all OUT='Z:/tmp/f442/rams.bin' \
  wine fceux.exe -nothrottle -pause 0 -readonly 1 \
  -playmovie 'Z:\home\peng\workspace\metroid-decomp\movies\lordtom-metroid-100p.fm2' \
  -lua 'Z:\home\peng\workspace\metroid-decomp\analysis\verify\443\probe442.lua' \
  'Z:\home\peng\workspace\metroid-decomp\rom\Metroid (USA).nes'
# B) 结局变量（$6872/$6883 在 $6000 页，A 的 2KB/帧装不下）
WINEDEBUG=-all \
  wine fceux.exe -nothrottle -pause 0 -readonly 1 \
  -playmovie 'Z:\home\peng\workspace\metroid-decomp\movies\lordtom-metroid-100p.fm2' \
  -lua 'Z:\home\peng\workspace\metroid-decomp\analysis\verify\443\probe442b.lua' \
  'Z:\home\peng\workspace\metroid-decomp\rom\Metroid (USA).nes'
```

- `probe442.lua`（sha `89c063a0…`）：每帧写 2048B 页到 `rams.bin`，并写 `f/gm/mr/$1F/$7B/$80/ScrollY/$2D` 到 `rams.bin.tsv`。
- `probe442b.lua`（sha `028b57c3…`）：从 f119900 起写 `f/gm/mr/$1F/$7B/$2D/$6872(EndingType)/$6883(AtEnding)/$74(area)/$5A(room)` 到 `rams_meta.tsv`；两趟都在 f122700 后 `os.exit(0)`，命令 rc=0。
- `make_key_events.py` 合并 A 的 `rams.bin.tsv`（1–122700 的 GM/MR/FC）与 B 的 `rams_meta.tsv`（结局变量），生成 `key_events.tsv`。

### 1.2 关键事件帧（`analysis/verify/443/key_events.tsv`）

| f | GameMode | MainRoutine | $1F | $7B | $2D | EndingType | AtEnding |
|---|---|---|---|---|---|---|---|
| 1 | FF | FF | FF | 0 | FF | — | — |
| 23 | 00 | 01 | 16 | 0 | 01 | — | — |
| 30 | 00 | 08 | 16 | 0 | 03 | — | — |
| 467 | 00 | 03 | 16 | 0 | B8 | — | — |
| 468 | 00 | 03 | 16 | 0 | B9 | — | — |
| 120784 | 00 | 07 | 1D | 0 | B8 | 00 | **01** |
| 121988 | 01 | 07 | 1D | 0 | 60 | **05** | 01 |
| 122565 | 01 | 07 | 1D | **01** | A0 | 05 | 01 |
| 122700 | 01 | 07 | 1D | 01 | 27 | 05 | 01 |

结局截图：`analysis/verify/443/end122700.png`，sha `c4c1a389…`。

## §2 L1 四态重判

| 旧读数（#156/#200 线） | 新读数（#442） |
|---|---|
| `FAIL-UNREACHED`：只到 f120540，末帧 EndingType=0/AtEnding=0/IsCredits=0 | **PASS-ENDING**：f120784 AtEnding=1、f121988 EndingType=5、f122565 IsCredits=1、f122700 仍 5/1/1 |

**原地更正（2026-12-08）**：`docs/findings/movie-unreached-rootcause.md`（#197/#198 线）与 `docs/findings/movie-fceux-crosscheck.md` 里的 `FAIL-UNREACHED` 结论，只对 **120540 帧截断窗口**成立；其“FCEUX 也未到结局”的推断不成立于完整到 f122700 的跑。反证是本文件 §1.2 的三个非零结局变量与截图。原文保留不改，本文件作为日期更正记录。

> 说明：任务称 #156/#200，仓内对应证据链是 #197（根因定界）/#198（FCEUX 对照）；两处 `FAIL-UNREACHED` 都基于 120540 截断，不是 Mesen 自身不能到结局。

## §3 首分歧重定（FCEUX-wine vs 当前 Rust）

### 3.1 生成两侧数据

```bash
# FCEUX-wine：见 §1.1；产物 /tmp/f442/rams.bin（122700 帧）
# 当前 Rust：fresh sched + lag oracle（与 tas_replay_diff 同口径）
python3 tools/movie_ref/movie_sched.py \
  --inputlog movies/lordtom-metroid-100p.inputlog --frames 120540 \
  --format sched --name tas-rust-full-f442 --out /tmp/f442/full.sched
./target/debug/rust_screenshot --schedule /tmp/f442/full.sched \
  --lag-oracle /tmp/lag286.json --out /tmp/f442/shotslag \
  --state-out /tmp/f442/rustfull_lag.state.jsonl
# 比较
START=28 RUST=/tmp/f442/rustfull_lag.state.jsonl \
  python3 analysis/verify/443/fceux_rust_full.py
```

### 3.2 读数

| 窗口 | compared | diverge_frames | 首分歧 |
|---|---|---|---|
| 原始 f1 起 | 120341 | 119891 | f1 `$0404` 128B（上电 FF/00） |
| `--start 28` | 120328 | 119888 | **f468 `$0405` 8B**（FCEUX 0x00 / Rust 0x40） |

- `emu_frames=122700`（FCEUX dump 完整），`rust_frames=120341`，`rust_missing=199`（整片窗口中 Rust 未 tick 的 boot 帧；`--start28` 窗口为185）。
- `diverge_frames` 是漂移计数，不是缺陷数；首分歧之后的帧几乎全 diverge，不代表 12 万个独立缺陷。
- f468 8B 与 `#441` 定界一致（`$0405/$0415/$0425/$0435` bit6 反相 + `$0445/$0449/$0455/$0459` 槽4/5 分支/delay）。

### 3.3 与 #440 旧读数的关系

| 项 | #440（Mesen/旧 emu） | #442（FCEUX-wine） |
|---|---|---|
| 整片首分歧 | f1861 `$0401` 8B | **f468 `$0405` 8B** |
| 4000 post-boot | f468 `$0405` 8B | **f468 `$0405` 8B** |
| L1 | FAIL-UNREACHED | **PASS-ENDING** |

结论：**4000 帧结论保持；整片首分歧从 f1861 前移到 f468**。原因是 #442 换了 emu 腿：FCEUX-wine 的 boot/帧表与旧 Mesen emu trace 不同；不是 Rust 在 f1861 前发生新回归。`#440` 的 f1861 读数以旧 emu 腿为前提，现降级为历史对照。

## §4 与输入相位/关键事件

- FCEUX `Joy1Status=$14` 在 120540 帧内与 inputlog `line f` 对齐；本卡沿用 `#299` 的 120540 行输入相位结论（不重复采集）。
- 首 GE：FCEUX f468（MR3/FC184 read），Rust f467（FC195 read）；与 `#441` 的 11 帧相位差一致。
- FCEUX 换区/Boss/结局关键帧见 `analysis/verify/443/key_events.tsv`；120784 进结局段、121988 EndingType5、122565 credits。

## §5 证据索引

| 文件 | 说明 / sha256 |
|---|---|
| `/tmp/f442/rams.bin` | 122700×2048，sha `23813570…b0df1`（251,289,600 B；不入库） |
| `analysis/verify/443/rams.bin.tsv` | 122701 行含表头，sha `d7a89db1…6c48`（从 /tmp 复制） |
| `/tmp/f442/rustfull_lag.state.jsonl` | 120341 行，sha `225a3342…37916`（2.4GB；不入库） |
| `analysis/verify/443/probe442.lua` | 页面 dump + meta；sha `89c063a0…` |
| `analysis/verify/443/probe442b.lua` | 结局变量（$6872/$6883）；sha `028b57c3…` |
| `analysis/verify/443/rams_meta.tsv` | 2802 行（表头+2801），sha `c1e796cb…` |
| `analysis/verify/443/make_key_events.py` | sha `3cceb765…` |
| `analysis/verify/443/key_events.tsv` | sha `4bc4203c…` |
| `analysis/verify/443/end122700.png` | sha `c4c1a389…ccee` |
| `analysis/verify/443/full_start1.json` | sha `474b8890…0ba6` |
| `analysis/verify/443/full_start28.json` | sha `bd3677ed…0584` |
| `analysis/verify/443/fceux_rust_full.py` | sha `5100c178…8639` |

## §6 边界

- FCEUX 与 Rust 的逐字节判等面仍只 `$0400-$04FF`；不扩到全 RAM。
- FCEUX-wine 当前只在 `/tmp/fceuxwin`（BYO 二进制）；本卡不把 exe 入库。
- 结局判定用内存变量（AtEnding/EndingType/IsCredits）+ 截图；未把 credits 全页逐帧对齐。
- Rust 片长 120540，FCEUX 跑到 122700；比较窗口取 1–120540，结局段（120541–122700）没有 Rust 对照，不判。
- 本卡不改 `crates/`、不改判据/白名单/阈值；Mesen 只保留历史对照。
