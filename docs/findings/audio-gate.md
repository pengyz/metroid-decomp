# 音频可听断言门禁（#258）

日期：2026-12-01。目的：把「声音有没有真的出来」变成机械 PASS/FAIL，防止 BGM 再次静音而无人发现。
边界：只新增 `tools/audio_assert.py`、`tools/audio_gate.sh` 与本文档；`crates/` 零改动。

## 1. 工具

```
python3 tools/audio_assert.py --wav FILE --assert "label@lo-hi:rms>=X:nonzero>=Y" [--assert ...]
```

- 读 `game-shell-pc --audio-dump` 产出的 **44.1kHz/16bit/mono** WAV；帧率按 60 ⇒ **735 采样/帧**，区间取 `[lo*735, hi*735)`。
- 每条断言输出 `rms / peak / nonzero（非零采样比例）/ n`，并给 `PASS/FAIL`。
- **退出码固定**：`0` 全部通过；`1` 至少一条断言失败；`2` 输入/规格错误（文件不存在、非 44100/mono/16bit、区间越界、断言格式错）。
- 尾帧容差：`--audio-dump` 的最后一帧可能少几个采样（实测 600 帧少 9 个），缺口 ≤1 帧时按实际采样截断，并在结果里如实打印 `n`。

## 2. 三条断言（本次落地）

| 断言 | 场景（命令见 §3） | 帧区间 | 判据 | 实测 |
|---|---|---|---|---|
| `region_bgm` | 标题 START 进游戏 | 520–700 | `rms>=1000` 且 `nonzero>=0.8` | rms 2409.8 / nonzero 0.872 / peak 11864 |
| `jump_sfx` | 静音区域（missile-start）f600 起跳 | 600–620 | `rms>=100` 且 `nonzero>=0.2` | rms 676.1 / nonzero 0.628 / peak 1820 |
| `item_bgm_return` | 静音区域拾取导弹罐（poke 物品槽） | 820–1000 | `rms>=300` 且 `nonzero>=0.5` | rms 2629.6 / nonzero 1.000 / peak 7283 |

## 3. 一键复跑

```bash
cargo build -p game-shell-pc
tools/audio_gate.sh          # 产物落 analysis/verify/258-gate/，退出码 0=PASS
```

单独跑某条（与脚本内一致）：

```bash
# 区域 BGM
./target/debug/game-shell-pc --headless --script analysis/verify/258-gate/region.script \
  --frames 700 --audio-dump /tmp/region.wav
python3 tools/audio_assert.py --wav /tmp/region.wav \
  --assert "region_bgm@520-700:rms>=1000:nonzero>=0.8"

# 跳跃音效
./target/debug/game-shell-pc --headless --start-preset missile-start \
  --script analysis/verify/258-gate/jump.script --frames 700 --audio-dump /tmp/jump.wav
python3 tools/audio_assert.py --wav /tmp/jump.wav \
  --assert "jump_sfx@600-620:rms>=100:nonzero>=0.2"

# 物品 BGM 回场
./target/debug/game-shell-pc --headless --start-preset missile-start \
  --script analysis/verify/258-gate/pick.script --frames 1000 --audio-dump /tmp/item.wav \
  --poke 790:0x0748=9 --poke 790:0x0749=177 --poke 790:0x074A=106 \
  --poke 790:0x074B=0 --poke 790:0x62CD=255
python3 tools/audio_assert.py --wav /tmp/item.wav \
  --assert "item_bgm_return@820-1000:rms>=300:nonzero>=0.5"
```

## 4. 改前必红（旧构建，A 级）

工作树 `494b4f21`（#252 item1「拾取置 `$0684` bit6」修复之前）单独构建：

```bash
git worktree add -f /tmp/old258 494b4f21
cd /tmp/old258 && CARGO_TARGET_DIR=/tmp/old258-target cargo build -p game-shell-pc
```

同一物品场景用旧二进制跑（其余参数与 §3 完全相同）：

```
[audio-assert] wav=…/item-old.wav 采样=734986（≈999 帧）
[FAIL] item_bgm_return f820-1000 rms=0.0 peak=0 nonzero=0.000 n=132286 rms 0.0 < 300.0 nonzero 0.000 < 0.5
[audio-assert] FAIL（0/1 条通过）      # 退出码 1
```

新二进制同一命令 **PASS**（rms 2629.6 / nonzero 1.000，退出码 0）⇒ 该断言确实能抓住「请求位未置 → 物品乐不响」的回归，而不是恒真。
`region_bgm`、`jump_sfx` 在这条旧构建上不受影响（它们依赖的音乐/音效代码路径不在 item1 修复范围），红例只取 `item_bgm_return`。

## 5. 与现有回归的关系

- 不接 git hook；后续卡直接跑 `tools/audio_gate.sh` 一行即可（退出码与非零断言可直接判）。
- 产物目录由 `OUT_DIR` 控制（默认 `analysis/verify/258-gate/`，不入库）；断言失败时 stderr 里会有逐条 `rms/nonzero` 差值。
- `gates/cli.py check`：PASS24/0/3/1（本次只动 `tools/` 与本文档，`crates/` 零改动）。

## 6. 三区覆盖（#260）：Brinstar / Norfair / Kraid 进区 BGM 断言

**方法（为什么走物品音乐回归链）**：本树普通载房（`--start-room` 固定房间启动）不会重发区域音乐请求；
按 ROM `InArea` 重读 `AreaMusicFlag($95CD)` 的 `start_music`（`07:D92C`）只在物品音乐结束或电梯时被调。
所以三区统一走「进区 → 拾一件导弹 → 物品乐结束 → `start_music` 按区起点播区域 BGM」这一条可达链，
三区参数除 `--start-*`/房间外完全一致。脚本：`tools/audio_gate_regions.sh`（一行跑三区）。

**产物与读数（当前构建，`check` 前树）**：

| 区 | 启动参数 | WAV | 窗口 | 实测 rms / peak / nonzero | 阈值（实测取整） | 结论 |
|---|---|---|---|---|---|---|
| Brinstar | `--start-preset missile-start --start-area 0` | `analysis/verify/260/brinstar.wav` | f800–900 | 1430.0 / 3999 / 1.000 | rms≥800, nz≥0.5 | PASS |
| Norfair | `--start-room 0x00 --start-area 1 --start-map 19,14` | `analysis/verify/260/norfair.wav` | f800–900 | 712.6 / 1993 / 1.000 | rms≥400, nz≥0.5 | PASS |
| Kraid | `--start-room 0x06 --start-area 2 --start-map 0x1D,0x06` | `analysis/verify/260/kraid.wav` | f800–900 | **0.0 / 0 / 0.000** | rms≥300, nz≥0.5 | **FAIL（窗口内静音）** |

三区共用：`--start-frame 60 --poke 470:0x0748=9 --poke 470:0x0749=177 --poke 470:0x074A=145 --poke 470:0x074B=0 --poke 470:0x62CD=255 --frames 900`（脚本内固化）。

**当前结论（窗口事实）**：Brinstar/Norfair 进区后 BGM 在 f800–900 出声；**Kraid 在同一窗口完全静音（0 采样）**，
所以门禁在本卡窗口下判 FAIL。

**但 Kraid 不是永久静音（A 级，1500+ 帧长采样，`analysis/verify/260/kraid-long.wav`）**：
`kraid1200-1400` 窗口 `rms=306.9 peak=7701 nonzero=0.023`（PASS），APU 日志 f1200–1400 有 406 笔通道写；
即拾取在 f≈519 已发生（`analysis/verify/260/kraid-long.csv`：f519/f879/f1199 `missiles=0x05`、`in_area=2`），
区域曲在物品乐结束后**延迟约 400 帧才起播**，不是「一直不响」。

**归因降级为假设**：先前「断在 `AreaMusicFlag=0x10`→`FindMusicInitIndex`/曲头」只是 B 级候选，
与「延迟起播（相位/队列）」并列，本卡未定界；后续定界卡应先量 `$0685/$065E/$068D` 在 f900–1200 的变化，
再决定修哪一层（本卡只做断言，不改 `crates/`）。

**改前必红（A 级，旧构建 `494b4f21`）**：同一脚本 `tools/audio_gate_regions.sh /tmp/old260-target/debug/game-shell-pc`，
三区全 FAIL（旧构建物品乐不响 ⇒ 回归链根本不起播）。Brinstar 读数 `rms=0.0 peak=0 nonzero=0.000`，退出码 1。
⇒ 三区断言不是恒真，能抓住「物品乐/区域曲整链断」的回归；Kraid 的 FAIL 是当前构建的真实缺口，不是脚本抖动。

**一键复跑**：

```
tools/audio_gate_regions.sh ./target/debug/game-shell-pc analysis/verify/260
# PASS brinstar / PASS norfair / FAIL kraid（退出码 1，打印区名与窗口）
```
