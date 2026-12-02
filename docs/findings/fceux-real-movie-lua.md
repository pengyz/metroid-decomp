# FCEUX 真实影片 + `-lua`：打通与 rc=124 定界

状态：已打通（可复现）；日期：2026-12-02；任务：#299。
证据级别：读数 A（真实运行、产物 sha、退出码、日志），归因 A（两类 rc=124 均由对照实验复现）。

## 0. 结论

1. **真实 100% 影片 + `-lua` + `watch/exec` 在 Windows FCEUX 2.2.3 + Wine 6.0.3 下可用**，不需要空影片。
2. `rc=124` 有两个独立来源，都不是「Lua 不可用」：
   - **脚本缺 `os.exit(0)`**：脚本跑完停在 Lua 控制台/模态，进程不退出，`timeout` 杀掉 → rc=124（A：同一脚本仅加 `os.exit(0)` 即 rc=0）。
   - **帧数 × 速度超过调用方超时**：全片 120,540 帧实测 133 s（约 906 帧/s）；跑 200,000 帧约 220 s，`timeout 200` 会先杀 → rc=124。
3. 用真实影片重跑 #293 的 2,400 帧 dump，**sha256 与 `rams2400.bin` 完全一致**（`0cb28d59…`）：之前「空影片」的说法只说明 #296 当天 `movies/lordtom-metroid-100p.fm2` 被截成 0 B，不是 oracle 产物来源。
4. #296 里「M2REP 播放时脚本不启动（rc=124）」是**误读**：日志里 `f1/f2/f3` 已打印，脚本在跑，只是跑完不退出（本卡 `speed2.lua` 5 帧即复现）。

## 1. 复现命令

```bash
cd "$(git rev-parse --show-toplevel)"   # 仓库根
ROOT=$PWD; WIN_ROOT="Z:${ROOT//\//\\}"
OUTDIR=/tmp/fceuxreal; mkdir -p "$OUTDIR"

# ① 2,400 帧 + 逐帧 dump（audit299.lua 末尾有 os.exit(0)）
MODE=dump FRAMES=2400 \
  DUMP="Z:${OUTDIR//\//\\}/real2400.bin" OUT="Z:${OUTDIR//\//\\}/real2400.log" \
  WINEDEBUG=-all timeout 120 xvfb-run -a wine analysis/traces/fceux-poc/fceux223.exe \
  -nothrottle -pause 0 -readonly 1 \
  -playmovie "$WIN_ROOT\\movies\\lordtom-metroid-100p.fm2" \
  -lua "$WIN_ROOT\\analysis\\traces\\fceux-real\\audit299.lua" \
  "$WIN_ROOT\\rom\\Metroid (USA).nes"

# ② watch/exec（真影片，600 帧）
MODE=watch FRAMES=600 OUT="Z:${OUTDIR//\//\\}/watch.log" \
  WINEDEBUG=-all timeout 120 xvfb-run -a wine analysis/traces/fceux-poc/fceux223.exe \
  -nothrottle -pause 0 -readonly 1 \
  -playmovie "$WIN_ROOT\\movies\\lordtom-metroid-100p.fm2" \
  -lua "$WIN_ROOT\\analysis\\traces\\fceux-real\\audit299.lua" \
  "$WIN_ROOT\\rom\\Metroid (USA).nes"
```

更省事的入口：`python3 tools/fceux_real_movie.py run --lua <脚本> --frames N --out DIR`
（会先检查脚本里有没有 `os.exit`，并按帧数给足超时）。

## 2. 实测读数（本卡运行）

| 项 | 值 |
|---|---|
| 影片 | `movies/lordtom-metroid-100p.fm2`，2,772,665 B，sha256 `471b441cb2368c95cd450f53b5d5d24d061c0ad43465d61bc410a76d4117f7eb`（与 `movies/lordtom-metroid-100p.provenance.json` 一致） |
| ROM | `rom/Metroid (USA).nes`，sha256 `e6e6b701…65b6`；fm2 的 `romChecksum` base64 解码 = headerless MD5 `b2d2d9ed68b3e5e0d29053ea525bd37c`，与本 ROM 匹配 ⇒ 不会弹「movie/ROM 不匹配」模态 |
| 2,400 帧 dump | rc=0，wall 4 s，`/tmp/fceuxreal/real2400.bin` 4,915,200 B，sha256 `0cb28d59c28feedec59bc674fbc9e428b8bc8096c1b30bffd13b35c9dd95f0ed`（与 #293 `analysis/traces/fceux-poc/rams2400.bin` 相同） |
| 全片 | `FRAMES=120540` rc=0，wall **133 s**，`RESULT state=OK frames=120540`（`logs/full.log`，sha256 `84417b87…`） |
| 300 帧 dump | rc=0，wall ≈2 s（`logs/d300.log`，sha256 `c9e54cd0…`） |
| `registerexec(0xF345)` | 600 帧命中 **131** 次；首次 `exec hit=1 f=468`（`audit299.lua` 的 `MODE=watch`，rc=0、wall ≈2 s，日志 sha256 `56e0ff61…`） |
| `registerwrite(0x0405)` | 600 帧命中 **272** 次；首次 `write hit=1 f=4` |

## 3. rc=124 的二分（逐项对照）

| 变量 | 读数 | 结论 |
|---|---|---|
| Lua 脚本无 `os.exit(0)`（`speed2.lua`，5 帧） | rc=124、wall 40 s（被 `timeout` 杀）、日志无 `RESULT`（`logs/q-5.out` 空） | **模态挂死**：脚本跑完不退出 |
| 同脚本加 `os.exit(0)`（`audit299.lua`，300 帧） | rc=0、wall 2 s、`RESULT dump=OK frames=300` | 根因确认 |
| 帧数 200,000、`timeout 200` | rc=124，日志有 `f1/f2/f3`（脚本在跑） | **超时源**：200k 帧 ≈ 220 s > 200 s |
| 全片 120,540、`timeout 400` | rc=0，133 s | 同一影片可跑完 |
| 影片大小 / 加载耗时（同脚本对照） | `MODE=state FRAMES=300`：0 B 影片 rc=0/wall 2 s；2,772,665 B 影片 rc=0/wall 2 s；两次日志 sha256 均 `ff5284ff…` | 不是 rc=124 来源（两跑均正常退出） |
| fm2 编码兼容 | **未测**：`movies/lordtom-metroid-100p.fm2`、`/tmp/mov.fm2`、`analysis/traces/fceux-real/m2rep-100p.fm2` 三份 `cmp` 相同，无独立样本；只核对了 `romChecksum` 与 ROM MD5 匹配 | 本卡无法判定（不是已证伪项） |
| `-playmovie` 与 `-lua` 顺序 | 沿用 #296 的可用组合（`-lua` 在后）；**本卡未做顺序对照** | 未测 |
| `-pause 0` | 全程使用；缺省 `-pause` 会进暂停，属已知需要显式 0 | 不是本次 rc=124 来源 |
| Z: 映射 | 工作路径 `Z:\home\…`，空格 ROM 路径加引号；`OUT`/`DUMP` 都用 `Z:` | 不是本次来源；用 `tools/fceux_real_movie.py` 统一生成 |


## 3.1 Lua 错误可见性（工具机制）

- FCEUX 的 `print` 与 Lua 错误只进它的 **Lua 窗口**，进程 stdout/stderr 为空。实测最小错误脚本（`memory.readbyterange()` 缺参）→ 无任何 stdout/stderr，进程停在错误模态，只能被超时杀（rc=124）。
- 因此 `tools/fceux_real_movie.py run` 默认给脚本套**哨兵包装器**（`<out>/wrap.lua`）：启动写 `RUNNING`，脚本正常返回写 `OK`；脚本抛错时 FCEUX 弹模态、进程不退出、`OK` 不出现。工具读到「未到 OK 且 rc≠0」即返回 **4** 并打印「Lua 运行期抛错」与日志尾；`lua-status.txt` 保存 `RUNNING/OK/ERROR`。
- **不能用 `xpcall` 包脚本**：`emu.frameadvance()` 会 yield，跨 `pcall` 的 C 边界直接报 `attempt to yield across metamethod/C-call boundary`（实测 audit299 的 watch 分支被 xpcall 包后即此错）。这是 Lua 5.1 的 coroutine/yield 限制（yield 不能跨 C 调用边界），不是 FCEUX 独有。
- 错误文本本身只有 FCEUX 窗口里有：要直接看文字，在桌面环境去掉包装（`--no-wrap`）或把可疑调用拆成最小脚本。
- 静态 lint：`readbyterange` 只给两参会报 `bad argument #1 … (number expected, got no value)`（FCEUX 2.2.3 实测；必须 `(addr,size,unpack)`），`check-lua` 会对此打 WARN。
- 工具返回码：0=成功，1=进程非 0/超时，2=输入或静态检查失败，3=包装器自身 ERROR，4=Lua 运行期抛错（哨兵未到 OK）。

## 4. watch/exec 在真实影片下的用法

- `memory.registerexec(0xF345, cb)`、`memory.registerwrite(0x0405, 0x05, cb)` 均可用；回调里用 `emu.framecount()` 记帧号。
- 首次 `F345` 在 **f=468**（与 #298 的 f467/f468 相位相邻，可直接用于槽扫描起点取证）。
- 计数器只在 `audit299.lua` 的 `watch` 分支产生；不带 `os.exit(0)` 的旧探针（`watch-real.lua`/`dump2400.lua`/`speed.lua`）已删除，其日志来自被超时杀掉的进程（rc=124），不作可用证据。
- 环境噪声：两次 wine 之间若不做 `wineserver -k`，第二次可能卡在启动（实测一次 rc=124、无日志；`-k` 后同命令 rc=0/wall 2 s）。
- 注意：`registerwrite` 的回调参数是 `(addr, size, value)`；本卡只计数，不判断写入值。

## 5. 与 #296 的关系与更正

- #296 的结论「`-lua` 可用、`-loadlua` 四跑四崩」仍成立；本卡没有使用 `-loadlua`。
- 更正一条：#296 里「M2REP 播放时脚本不启动（rc=124）」应读作「脚本启动了但跑完不退出/超出超时」。证据：本卡 `speed2.lua` 5 帧即 rc=124，而日志已打印 `f1..f3`（真实影片时同样打印）。
- #296 的截图/像素 diff 读数来自 0 B 影片，不能当真实影片基线；真实影片的截图取证需要另跑（本卡未做截图，只做 dump 与 watch/exec）。

## 6. 边界与未覆盖

- `movies/` 不入库；影片恢复依赖 provenance 中的 sha256（本卡已验证）。
- 未做 `-loadlua`（#296 已判不可用）；未做真实影片截图 diff。
- 未测其他影片（仅 lordtom 100% 与 M2REP 转换版，二者 sha 相同）。
- `tools/fceux_real_movie.py` 只做启动与超时检查，不解析 dump；dump 比对仍用 `tools/fceux_oracle.py diff --dump ...`。
