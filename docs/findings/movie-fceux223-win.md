# FCEUX 2.2.3 Windows 版重放：环境变量终判（取证记录）

日期：2026-11-29
HEAD：见 §6 门禁读数
写面：本文件（`crates/`、`tools/`、`oracle/` 零改动）

## 0. 结论（先看这里）

**本次未能拿到可运行的 FCEUX 2.2.3 Windows 二进制，因此「Windows 环境变量」仍未闭合。**这是取证阻塞，不是影片问题：

1. 影片文件层可用（A，沿用 #200）：本仓 FM2 sha256
   `471b441cb2368c95cd450f53b5d5d24d061c0ad43465d61bc410a76d4117f7eb`
   与 TASVideos 官方提交包内文件逐字节相同。
2. 官方 2.2.3 Windows 压缩包在本次可访问的公开来源中均返回 404（命令与结果见 §1），
   GitHub `TASEmulators/fceux` 的 `fceux-2.2.3` release **没有上传任何 asset**（§1.2）。
3. 用官方 2.2.3 源码做 MinGW Win32 交叉构建，**没有完成**：338 个源文件中 314 个可编译，
   剩余 24 个卡在 MSVC 专用头/旧版 K&R zlib/TASEdit 宏上（§2，含逐文件清单）。这不是等价于官方二进制，
   即使强行补齐也不能回答「作者所用 Windows 构建是否到结局」。
4. 因此无法做「Windows 2.2.3 vs Linux 自建 2.2.3 vs 2.5.0 vs Mesen」四方对照的 Windows 一列。
   按卡面判据，这属于「仍不到/未能验证 ⇒ 升级 PMO/Human 决策」分支，但**原因是没有可执行候选**，
   不是「Windows 构建重放后仍不到结局」。

**建议（需 Human/PMO 选）**：
- A. 接受「Linux 自建 2.2.3 = 2.2.3 语义」的近似，把「作者 Windows 构建」列为**不可闭合的历史变量**，
  验收范围改为「Linux 2.2.3 + 2.5 双构建对照」；
- B. 由 Human 提供作者同款 Windows 2.2.3 二进制（或允许从私有归档/网盘取得），我再跑一次；
- C. 放弃「用这条影片做环境基线」，改用可在当前环境复现的新影片重录基线。

不建议 D（继续在公开网络找旧 win32 包）：本次已覆盖 SourceForge/GitHub/fceux.com/TASVideos
四个主要来源，均无可下载文件；继续找的时间成本高于收益。

## 1. 公开来源核查（A：命令 + HTTP 结果）

### 1.1 SourceForge

```text
$ curl -L -o fceux-2.2.3-win32.zip \
  'https://sourceforge.net/projects/fceux/files/windows/FCEUX%202.2.3/fceux-2.2.3-win32.zip/download'
curl: (22) The requested URL returned error: 404
```

同目录/根目录下的 10 个候选路径逐条状态（`analysis/fceux223win/sf_status.txt`，
命令：`for f in ...; do curl -L -o /dev/null -w '%{http_code}' "$base/$f/download"; done`）：

```text
404  .../files/windows/fceux-2.2.3-win32.zip/download
404  .../files/fceux-2.2.3-win32.zip/download
404  .../files/windows/FCEUX-2.2.3-win32.zip/download
404  .../files/FCEUX-2.2.3-win32.zip/download
404  .../files/windows/fceux223.zip/download
404  .../files/fceux223.zip/download
404  .../files/windows/fceux-2.2.3.zip/download
404  .../files/fceux-2.2.3.zip/download
404  .../files/windows/fceux-2.2.3-win32.7z/download
404  .../files/fceux-2.2.3-win32.7z/download
```

SourceForge 的目录页/REST/RSS 在本机被反爬页替代（返回 HTML 而非 JSON），无法列出旧文件。

### 1.2 GitHub release

```text
$ curl -s 'https://api.github.com/repos/TASEmulators/fceux/releases?per_page=100' | python3 -c ...
fceux-2.2.3 fceux-2.2.3
```

该 release 的 `assets` 为空数组：只有源码 tag，没有 Windows 二进制。

### 1.3 fceux.com

官方下载页当前只列 2.8.0 与 interim 构建：

```text
https://github.com/TASEmulators/fceux/releases/download/v2.8.0/fceux-2.8.0-win32.zip
https://github.com/TASEmulators/fceux/releases/download/interim-build/fceux-win32.zip
```

另试 `https://fceux.com/download/fceux-2.2.3-win32.zip`、`/files/...`、`/web/...` 均 404。

### 1.4 TASVideos

电影页 `https://tasvideos.org/2305S` 与模拟器页 `EmulatorResources/FCEUX` 只链接到
fceux.com 与 LibTAS，不提供 2.2.3 Windows 包；官方提交包内只有影片与说明，不含模拟器。

## 2. MinGW Win32 交叉构建尝试（不作为等价证据）

源码来自 `TASEmulators/fceux` tag `fceux-2.2.3`，tar sha256
`f777980cad3e3ed47781a97faeb44bfc230f5be3916e43276c855ec7eb7253b6`。

- 工具链：`i686-w64-mingw32-g++` 10.3.0（Ubuntu），`scons` 4.0.1。
- 源文件清单取自官方 `vc/vc10_fceux.vcxproj`（338 个 `.c/.cpp`）。
- 编译命令（节选）：`-DWIN32 -D_WIN32 -DPSS_STYLE=2 -D_S9XLUA_H -Ivc -I../src
  -I../src/drivers/win -I../src/drivers/win/directx -I../src/drivers/win/lua/include`。
- 结果（干净目录重跑，`/tmp/fwobj2`）：**338 个源文件，314 个产物，24 个失败**
  （`ls /tmp/fwobj2 | wc -l`=314；`wc -l /tmp/fwfail2.log`=24；两者相加=338）。
  失败集中在：
  1. `src/drivers/win/zlib/*.c`：旧 K&R 原型写法与 MinGW 头冲突（`gzerror(file,errnum)` 等），
     需重写整个 zlib 或换系统 zlib；
  2. `taseditor/*`：中文注释编码与 MSVC 专用宏（`EMUCMD_TASEDITOR_*`、`FP_FASTAPASS`）；
  3. `ram_search.cpp` / `texthook.cpp` / `Win32InputBox.cpp` / 三个 board：MSVC 宽容类型转换与
     `MAKEINTRESOURCE` 指针转 `WORD`。

### 2.1 失败文件清单（24，逐行可复算）

```text
../src/boards/onebus.cpp
../src/boards/fk23c.cpp
../src/boards/mmc3.cpp
../src/drivers/win/ram_search.cpp
../src/drivers/win/taseditor/greenzone.cpp
../src/drivers/win/taseditor/history.cpp
../src/drivers/win/taseditor/selection.cpp
../src/drivers/win/taseditor/taseditor_window.cpp
../src/drivers/win/texthook.cpp
../src/drivers/win/Win32InputBox.cpp
../src/drivers/win/zlib/adler32.c
../src/drivers/win/zlib/compress.c
../src/drivers/win/zlib/crc32.c
../src/drivers/win/zlib/deflate.c
../src/drivers/win/zlib/gzio.c
../src/drivers/win/zlib/infblock.c
../src/drivers/win/zlib/infcodes.c
../src/drivers/win/zlib/inffast.c
../src/drivers/win/zlib/inflate.c
../src/drivers/win/zlib/infutil.c
../src/drivers/win/zlib/inftrees.c
../src/drivers/win/zlib/trees.c
../src/drivers/win/zlib/uncompr.c
../src/drivers/win/zlib/zutil.c
```

复算命令：`wc -l /tmp/fwfail2.log`（24）与 `ls /tmp/fwobj2 | wc -l`（314）。
- 结论：即使继续修，产物是**我交叉编译的 Windows PE**，不是作者用的官方 win32 包；
  用它跑出「到/不到结局」只能把变量从「Windows」缩小到「MinGW 构建」，无法闭合
  「官方 Windows 2.2.3 构建」这一层。按本卡判据不冒充 A 级证据。

## 3. 已有可用的环境对照（沿用 #200，A）

| 环境 | 构建/来源 | 首死 | lag（≤5200） | 末帧 GM/Main | 结局变量 |
|---|---|---|---|---|---|
| Mesen2 2.1.1 | 仓库 oracle | f5266 | 21 | 1/4 | 0/0/0 |
| Linux 自建 FCEUX 2.2.3 | 官方源码，SCons | f5766 | 90（首484） | 1/4 | 0/0/0 |
| Linux 自建 FCEUX 2.5.0 | 发行源码 | 无死 | 95（首485） | 0/3 | 0/0/0 |
| **Windows 2.2.3** | **未取得** | — | — | — | — |

Linux 2.2.3 明细见 `docs/findings/movie-fceux223.md`；2.5 对照见
`docs/findings/movie-fceux-crosscheck.md`。

## 4. 为什么这仍是「环境变量」而不是「影片不可用」

- 文件层：FM2 与官方包逐字节相同（A）。
- 输入层：#200 已证 P2 的 11 次 `10 88 00` 都能被读到、P1 与 inputlog 对齐 99.98%（A）。
- 三个可用环境（Mesen、Linux 2.2.3、Linux 2.5）**都没有到结局**；它们的分歧发生在
  f5266（Mesen 早死）与 f5766（2.2.3 早死），说明模拟器/构建语义确实能改变后续路径。
- 缺的只是「作者所用 Windows 2.2.3」这一列。没有它，不能判定「影片是否有环境无关的问题」，
  也不能判定「Windows 构建是否能到结局」。

## 5. 若 Human 选 B（提供二进制）时的执行清单

```text
# 1) 记录身份
sha256sum fceux.exe
wine --version

# 2) 隔离前缀，避免污染
WINEPREFIX=$PWD/analysis/fceux223win/prefix WINEARCH=win32 wineboot -u

# 3) 带 Lua 重放（脚本沿用 #200 的逐帧记录器，路径按 Windows 版调整）
WINEPREFIX=... wine fceux.exe --loadlua <trace.lua> --playmov \
  "movies/lordtom-metroid-100p.fm2" "rom/Metroid (USA).nes"

# 4) 判据（与 #200 相同）
#    首死（MainRoutine=4 首次）、lag 计数、末帧 GM/Main/$2D/EndingType/AtEnding
```

## 6. 边界与门禁

- 本文件是唯一新增；`crates/`、`tools/`、`oracle/` 零改动。
- 未取得官方 Windows 二进制前，**不写任何「Windows 2.2.3 到/不到结局」的断言**；
  表中该行保持「—」。
- 交叉构建产物只用于证明「可编译性」，不入库、不作为运行证据。
- 门禁（本卡提交时点）：HEAD `5e23af00`（#201 的消费者提交），`python3 gates/cli.py check`
  = **PASS=23 / FAIL=1 / SKIP=3 / TOLERATED=1**；唯一红项 `rust-tests`，失败测试在
  `crates/legacy-core/src/frame/lag_oracle_table.rs` 与 `frame/tick.rs`，工作树中
  `M crates/legacy-core/src/frame/engine.rs`、`M crates/legacy-core/src/frame/lag_oracle_table.rs`
  均属 **#201 在途未提交改动**，不是本卡；本卡未改 `crates/`、`tools/`、`oracle/`。
- 本文件已 `git add`（提交后 `git status` 不再显示 `??`）；下一位复核请以本卡提交的 HEAD 为准，
  不要用在途工作树的门禁读数替换。
