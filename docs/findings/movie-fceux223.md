# FCEUX 2.2.3 内核重放：录制端版本与影片可用性终判（#200）

> 目标：FM2 头 `emuVersion 9816` 对应 FCEUX 2.2.3；用同 ROM、同片重放，判定
> 「100% 影片到不了结局」是否由录制端版本造成，并给影片可用性终判。
>
> 结论先说：**2.2.3 能拿到、影片文件与 TASVideos 官方提交逐字节相同**；
> 但在本机自建的 2.2.3 上，**没有任何一次跑到结局**：`emu.speedmode("maximum")` 下运行会失去确定性（两次跑 f3977 起分叉），改用 `nothrottle` 后两次逐字节相同，且 **f5766 首死、末帧 GM1/Main4**。
> 因此不能判「影片可用」，也不能判「FM2 被转码/损坏」——文件是好的，
> 剩余变量是**回放环境/PPU 配置**，不是影片数据。

## §0 结论

| # | 结论 | 级 | 证据 |
|---|---|---|---|
| C1 | 2.2.3 内核可得：官方 tag 源码自建，版本串 `FCEUX 2.2.3`，二进制 sha `62a237fc…` | **A** | §1 |
| C2 | 本机 FM2 与 TASVideos 官方提交包内 FM2 **sha256 完全相同** | **A** | `471b441c…`，§2 |
| C3 | 2.2.3 的**权威读数**（`speedmode=nothrottle`，两次跑同 sha）**f5766 首死**，末帧 `GM1/Main4/$2D=93`；**无结局变量** | **A** | `f223-nt.tsv`，§3 |
| C4 | `--newppu 0/1` **不是死因**：`maximum` 模式下一次 np0 跑出无死（非确定），np1 与 nothrottle 默认跑同 sha；以 nothrottle 为准 | **A/B** | `f223-np1.tsv` 与 `f223-nt.tsv` sha 相同，§3.3 |
| C5 | 2.2.3 权威跑 ≤5200 lag **90 帧（首484）**、全片181；与2.5.0（95/首485）、Mesen（21）都不同 | **A** | §3 |
| C6 | 影片文件无转码/损坏：header 与 120540 行结构完整、与官方 sha 相同 | **A** | §2 |
| C7 | “到不了结局”不能只归 Mesen；在本机 2.2.3 两种 PPU 配置下也未复现结局，剩余变量为回放环境/构建/PPU 配置 | **B** | §4–§5 |

## §1 FCEUX 2.2.3 来源与构建

| 项 | 值 |
|---|---|
| 源码 | GitHub `TASEmulators/fceux` tag `fceux-2.2.3`，`analysis/fceux223/fceux-2.2.3.tar.gz` |
| 源码 sha256 | `f777980cad3e3ed47781a97faeb44bfc230f5be3916e43276c855ec7eb7253b6` |
| 构建 | SCons 2.5.1（Python 2.7），`RELEASE=1 GTK=0 GTK3=0 OPENGL=0 LUA=1 SYSTEM_LUA=1 SDL2=0 CREATE_AVI=0 LOGO=0` |
| 二进制 | `analysis/fceux223/fceux-fceux-2.2.3/trunk/src/fceux`，sha256 `62a237fcf8ce821b629ea2eb8402eafd614e12573bed87c5793ae83e4d80a3df` |
| 版本串 | 启动打印 `Starting FCEUX 2.2.3...`；`src/version.h:64 FCEU_VERSION_STRING "2.2.3"` |
| 运行库 | SDL 1.2.15；Lua 5.1 系统库；headless `SDL_VIDEODRIVER=dummy` |

**构建补丁（必须披露）**：原 tag 在现代 GCC 上有两处编译错误，只改编译层：

1. `src/cheat.cpp`：`while(fgets(...) > 0)` → `!= NULL`（指针与整数比较）；
2. `fceux-server/server.cpp`：同型比较 + SConstruct 加 `CXXFLAGS=['-std=c++14']`（原代码使用 dynamic exception specification）。

**未改任何 CPU/PPU/APU/输入核心代码**；`cheat.cpp` 是作弊码加载路径，本片不加载 cheat。

## §2 影片身份：与官方逐字节相同

- TASVideos 提交页：`https://tasvideos.org/2305S`，`Emulator FCEUX 2.2.3`、`Frame Count 120540`、`Framerate 60.0988138974405`。
- 官方下载：`https://tasvideos.org/2305S?handler=Download` → zip sha256 `2db7e26a3b51d6cecf495c6ac9ad07dc4d993e946e098daa2c6dd751848b4bc9`，包内 `lordtom-metroid-100p.fm2`。
- 本仓 `movies/lordtom-metroid-100p.fm2` 与包内文件：

```
471b441cb2368c95cd450f53b5d5d24d061c0ad43465d61bc410a76d4117f7eb  movies/lordtom-metroid-100p.fm2
471b441cb2368c95cd450f53b5d5d24d061c0ad43465d61bc410a76d4117f7eb  /tmp/s2305/lordtom-metroid-100p.fm2
```

- 结构校验：12 行 header + **120540** 行 movie；每行长度 22；命令字 `1` 仅 1 行（首行 reset），其余 `0`；与页面的 frame count 一致。
- ⇒ 没有转码、截断或字段损坏；卡面「若 2.2.3 也到不了就查 FM2 转码/损坏」这一支的检查结果 = **文件本身无罪**。

## §3 重放结果（同 ROM、同 FM2）

ROM：`rom/Metroid (USA).nes`，sha256 `e6e6b701…`，无头 MD5 `b2d2d9ed68b3e5e0d29053ea525bd37c` = FM2 `romChecksum`。

| 运行 | 首死 `MainRoutine=4` | ≤5200 lag | 全片 lag | 末帧 |
|---|---:|---:|---:|---|
| **Mesen 2.1.1**（#197） | **f5266** | 21（含启动4） | 未采 | `GM1/Main4` |
| **FCEUX 2.5.0**（#198） | 无 | 95（首485） | 3021 | `GM0/Main3/$2D=C3` |
| **FCEUX 2.2.3 `speedmode=nothrottle`（权威）** | **f5766** | **90（首484）** | **181** | `GM1/Main4/$2D=93` |
| FCEUX 2.2.3 `maximum` 跑A（非确定） | 无 | 95（首484） | 3021 | `GM0/Main3/$2D=C4` |
| FCEUX 2.2.3 `maximum`+`--newppu 1` | f5766 | 90（首484） | 181 | `GM1/Main4` |

- **权威跑的末帧**（`f223-nt.tsv`，120540行）：`GameMode=01 / MainRoutine=04 / $2D=93 / $2C=00 / Joy1=08 / EndingType=0 / AtEnding=0 / IsCredits=0`。
- **`maximum` 模式不可靠**：同一二进制、同一影片，`maximum` 两次跑在 f3977 起分叉（一次 `body=0`、一次1），随后一次无死/末 GM0/Main3，一次 f5766 死。`nothrottle` 两次跑 sha 完全相同（`0611cfa6…`），故 §3 表以 nothrottle 为权威。
- 2.2.3 `--newppu 1` + `maximum` 的结果与 nothrottle 默认跑同 sha `0611cfa6…` ⇒ `--newppu` 不是关键变量；**`maximum` 下的帧调度才是**。`--newppu 0` + maximum 的“无死”读数不应再引用。
- `--newppu 1` 末帧：`GM01/Main04/$2D=93`，`f5766` 起死；仍 `EndingType/AtEnding/IsCredits=0`。
- 输入对齐（权威跑 `f223-nt.tsv`）：`trace j1[f] == inputlog_p1[f-1]` 相等 **120514/120540 = 99.98%**，不等 26 帧集中在 f1–f8 的 RAM 初始化前 `FF`；偏移 f-2 只有 114678/120539。复算命令见 §6。2.5.0 的最佳偏移是 f-2（#198），两版本相位差 1 帧。
- P2：权威跑在 f22450 读到 `Joy2=0x88`（A+UP），但该跑 f22447–22449 **已是 `GM1/MR4`（Game Over）**，此后 `MR1→0`；`MainRoutine=6` 首现是 f77268。⇒ 权威跑**不能**证明 up-A reset→密码屏路径被执行。`Main6@f22450` 只出现在被判为不可靠的 `maximum` 跑（`f223-full.tsv`），仅作旁证，不作结论。
- **没有一版到结局**：三变量 `EndingType=0 / AtEnding=0 / IsCredits=0` 在全片末尾仍成立；无 `EndingType∈1..5` 行。

## §4 三方对照与判据

卡面判据：

1. **2.2.3 到结局** ⇒ 录制端版本闭合、影片可用。
   → **不成立**。2.2.3 两种 PPU 配置均未到结局。
2. **2.2.3 也到不了** ⇒ 查 FM2 是否被转码/损坏，给字节级证据。
   → 已查：与官方提交 sha 相同、结构完整 ⇒ **文件未损坏/未转码**。

因此两个分支都不能单独闭环。可判定的结论是：

- **影片数据层：完整、可用（A）**。
- **影片行为层：在本机三个回放环境（Mesen2.1.1、FCEUX2.5.0、自建FCEUX2.2.3×2 PPU配置）都未复现「120540 帧到结局」（A 读数）**。
- **差异层：首死与 lag 集对模拟器/PPU 配置高度敏感（A）；具体哪一项配置等于作者环境未定（B）**。

## §5 边界与下一步

- 本机 2.2.3 是 Linux/SDL1.2 自建，不是作者当年的 Windows 构建；核心源码未改，但 SDL 输入/定时驱动与编译优化可能影响帧边界。`--newppu` 0/1 结果差一个早死（无 vs f5766）说明配置项足以改变结论。
- 因此不能再把「到不了结局」写成 Mesen 独有，也不能判影片损坏。下一步二选一：
  1. 在 Windows FCEUX 2.2.3（作者环境）或 CI 提供的参考二进制上重放，取首死/末帧；
  2. 若无法取得参考二进制，则用本机 2.2.3 的 **savestate 在中途导出**，与 Mesen 同帧状态对比，定位首个分叉，而不是继续比较片尾。
- 本卡未改 `crates/`；`analysis/fceux223/` 为可再生工作区（源码/构建/日志不入库）。

## §6 复跑

输入对齐复算：

```bash
python3 - <<'PY'
import csv
p1=[int(l.split()[0],16) for l in open('movies/lordtom-metroid-100p.inputlog') if l.strip() and not l.startswith('#')]
rows=list(csv.DictReader(open('analysis/fceux223/f223-nt.tsv'),delimiter='\t'))
good=sum(1 for r in rows if 0<=int(r['f'])-2<len(p1) and int(r['j1'],16)==p1[int(r['f'])-2])
print(good, len(rows))  # 期望 120514 120540
PY
```

```bash
cd /home/peng/workspace/metroid-decomp
BIN=analysis/fceux223/fceux-fceux-2.2.3/trunk/src/fceux
SDL_VIDEODRIVER=dummy SDL_AUDIODRIVER=dummy HOME=/tmp/fch223 \
MAXF=120540 OUT=$PWD/analysis/fceux223/f223-check.tsv timeout 200 \
"$BIN" --sound 0 --playmov "$PWD/movies/lordtom-metroid-100p.fm2" \
  --loadlua "$PWD/analysis/fceux223/probe223.lua" "$PWD/rom/Metroid (USA).nes"
sha256sum analysis/fceux223/f223-check.tsv   # 期望 8f934866a50a1c21b3602a331b8b80b4be6fd6681096727533dc0bd944d98075
```

- 期望行数 120541（含表头）；末行 `120540 00 03 C4 00 08 00 0 0 0 0 1`。
- 新 PPU 对照：加 `--newppu 1`，期望末行 `120540 01 04 93 ...`，首死 f5766。

## §7 证据分级

| 结论 | 级 | 依据 |
|---|---|---|
| 2.2.3 可得、版本/二进制身份、FM2 与官方同 sha | A | 可复算命令 + sha |
| 2.2.3 两配置的首死/末帧/lag 读数 | A | 全表120540行，确定性（同二进制两次跑应同 sha） |
| 文件未转码/损坏 | A | 官方下载 sha 相同、120540行结构完整 |
| 结局未复现的原因在回放环境 | B | 三环境读数 + PPU 敏感性；缺作者 Windows 环境对照 |
