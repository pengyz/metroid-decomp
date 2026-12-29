# Windows FCEUX 2.2.3 oracle 基线规格：采样链、结局窗口与对拍接口

> 状态：规格 v1（2026-12-02）。写面仅本文件；`crates/`、`tools/` 零改动。
> 一句话：把「官方 Windows FCEUX 2.2.3 在 Wine 下逐帧跑完 lordtom 100% TAS（120540 帧）+ 结局窗口到 122700 帧」固化成**可复算的 oracle 基线**；逐帧稀疏状态 + 全 2KB RAM 页 + manifest 校验；Rust 侧按同一帧号对拍，结局链进**变量里程碑**、不进逐帧全页/像素判等。

## 0 结论速览

| 项 | 规定 |
|---|---|
| 基线二进制 | Windows FCEUX **2.2.3**（PE32 GUI, UPX），Wine 6.0.3 运行；不是 #202 的 Linux 自建版 |
| 影片 | `movies/lordtom-metroid-100p.fm2`（120540 帧），输入侧 `movies/lordtom-metroid-100p.inputlog` |
| 基线长度 | 逐帧 `f=1..120540`（影片段）；结局窗口追加到 `f=122700`（影片结束后无输入） |
| 逐帧状态 | 12 个地址/字段（§2.1），TSV |
| 判等面全集 | `$0000-$07FF` 全 2KB/帧，raw `pages.raw`；按页差分（§2.2） |
| 结局判决 | `$6872`（EndingType）∈1..5 且 `$007B`（IsCredits）=1 且 `$001F`（TitleRoutine）到结局相；不以 `$FC` 作判据 |
| Rust 接口 | 复用 `rust_screenshot` 的 `state_row`（`w.zp/iram/wram/pw`），地址直取；RAM 同帧比、输入 `oracle[f] ↔ rust[f-1]`（§5） |
| 首版对拍范围 | A：`f=1..2400` 全页；B：`f=119900..122700` 稀疏 + 结局 checkpoint 全页；结局链逐帧全页/像素**不纳入**（§5.3） |

---

## 1 基线身份与可复现

### 1.1 二进制

| 项 | 值 | 证据 |
|---|---|---|
| 包 | `analysis/fceux223-win/fceux-2.2.3-win32.zip`，3,074,595 B，sha256 `4753f1414db330365c232e826f4ba686e6ba6888ec7e1ee6ac6fe7e250688204` | `sha256sum`；`ls -l` |
| 解出可执行 | `fceux.exe`，1,123,328 B，sha256 `6d5129bbf0e71fed54347583c024a04d671ebcbbd8bd52e5ab7b7d74beac013d` | `sha256sum` |
| 文件类型 | `PE32 executable (GUI) Intel 80386, for MS Windows, UPX compressed` | `file analysis/fceux223-win/fceux.exe` |
| 版本串 | 二进制内无 `2.2.3` 字符串；版本只由窗口标题 `FCEUX 2.2.3: Metroid (USA)` 与包名共同确认 | `strings fceux.exe \| grep -E '2\.2\.3\|FCEUX'` 空输出；窗口标题见 #284 |
| 与 Linux 版区别 | Linux 自建版 `analysis/fceux223/fceux-fceux-2.2.3/trunk/bin/fceux`：ELF 64-bit LSB pie x86-64，sha256 `62a237fcf8ce821b629ea2eb8402eafd614e12573bed87c5793ae83e4d80a3df` | `file`；`sha256sum` |

> 包来自第三方镜像 `downloads.retrostic.com` 的 2.2.3 win32 包，与 SourceForge `fceultra` 官方包同版本号，但**非官方渠道**；SourceForge 在本机全 403（#284 已记录）。本规格把它作为「Windows 2.2.3 行为」的 oracle，不把它当官方供应链证据。
> Windows 二进制是 UPX 压缩，`strings` 不可直接当符号表；本规格不依赖其内部字符串。

### 1.2 影片与输入

| 项 | 值 | 证据 |
|---|---|---|
| 影片 | `movies/lordtom-metroid-100p.fm2`，sha256 `471b441cb2368c95cd450f53b5d5d24d061c0ad43465d61bc410a76d4117f7eb` | `sha256sum` |
| 输入序列 | `movies/lordtom-metroid-100p.inputlog`，sha256 `094de4afdc1eff604002bbb144d40f36918833b3c211ed67f0f0b75c231b68b8` | `sha256sum` |
| 输入行数 | 120540（非 `#`、非空行） | `awk '!/^#/ && NF' ... \| wc -l` |
| 帧数 | 120540（fm2 播完） | FCEUX 末帧 `f=120540`；`f223win.tsv` 120540 数据行 |

输入日志每行格式同 FCEUX movie 8 位按键字：`RLDUTSBA`（R=bit0 … A=bit7）。第 f 帧（1-based）使用 inputlog 第 f 行；FCEUX `joypad.get(1)` 在 `frameadvance` 之后返回的正是该字（§3.3）。

### 1.3 运行环境与命令

- Wine `wine-6.0.3`；`DISPLAY=:0`；Windows FCEUX 2.2.3 的 CLI 是**单横线**（`-playmovie`、`-lua`、`-pause`、`-readonly`、`-nothrottle`），不是 Linux 版的 `--playmov/--loadlua`。
- 必须 `-pause 0`：否则影片已载入但停在标题画面（`$1E=0`、无 gameplay），探针只会采到 title attract。`-stopframe` 与 Lua 长循环同用会让 `emu.frameadvance()` 卡在第一帧，**本基线不用 `-stopframe`**；用 Lua 循环到目标帧后退出（`os.exit(0)`）。
- 速度：Lua 内 `emu.speedmode("nothrottle")`；不设置时约 60 fps，120540 帧要 30+ 分钟。

标准命令（路径按仓库根；`probe-f223win.lua` 是已产出的 v0 探针，只写 9 列；§2.1 的 12 列 v1 格式需实现卡补 `joy1/joy2/structptr`）：

```bash
cd /tmp/fceuxwin
WINEDEBUG=-all wine fceux.exe \
  -nothrottle -pause 0 -readonly 1 \
  -playmovie 'Z:\home\peng\workspace\metroid-decomp\movies\lordtom-metroid-100p.fm2' \
  -lua       'Z:\home\peng\workspace\metroid-decomp\analysis\fceux223-win\probe-f223win.lua' \
  'Z:\home\peng\workspace\metroid-decomp\rom\Metroid (USA).nes'
```

- 探针按 `MAXF`/`OUT` 环境变量决定帧数与输出；单实例运行，结束用 `pkill -x fceux.exe`。
- 运行窗口标题必须出现 `FCEUX 2.2.3: Metroid (USA)`，且第一分钟内 `frames.tsv` 行数持续增长；只有进程存在、文件不增长 ⇒ 仍是暂停/标题态，读数无效（#284 踩坑）。

### 1.4 已产出物证

| 文件 | 行/大小 | sha256 | 用途 |
|---|---|---|---|
| `analysis/fceux223-win/f223win.tsv` | 120540 数据行（含表头 120541） | `0fbf6495a3b536cb887915a2be560625ab2c6bd8ebb7d4cd51fdaf40b223271b` | 全片稀疏状态 |
| `analysis/fceux223-win/f223exact.tsv` | 2801 数据行（含表头 2802），`f=119900..122700` | `acd006d7cc0b3ea70b3ad1410e62a7f6d28f1b03c332b9df7f9ceb7256d10d5e` | 结局窗口逐帧 |
| `analysis/fceux223-win/f223inputpad.tsv` | 120540 数据行（含表头 120541） | `cc91c8502551169226236a9f2d3646e47a5342e9494cf282091b605aec914e61` | 全片输入保真 |
| `analysis/fceux223-win/end122700.png` | 2,878 B | `c4c1a38959e8a79f305cbd2bc71e00d070737a09b43527ddd91534dac3f3ccee` | The End 截图 |
| `analysis/fceux223-win/probe-input.lua` | 723 B | `5d7a903cf5f914369d9f6918d79f0d5d616b22bb7ca057ecfc5b00d71e4e7345` | 输入探针（`joypad.get` 逐帧） |
| `analysis/fceux223-win/probe-f223win.lua` | 724 B | `4ce71df948e3a761fc63052d22504f4a072a2c0e8a9e0f20c8dc3e7b1eb697ad` | 稀疏状态探针（`f223win.tsv` 的来源） |

> 本规格的**格式要求**包含 `pages.raw`（全 2KB/帧）与 `manifest.json`；当前交付只产出了上表的稀疏/输入物证，`pages.raw` 由实现卡按 §2.2 生成。不得把「未生成」写成「已生成」。

---

## 2 基线格式

### 2.1 `frames.tsv`：逐帧稀疏状态（每帧一行）

制表符分隔，首行表头。所有值大写十六进制、不带 `0x`；`f` 十进制。

| 列 | RAM 地址 | 符号（证据） | 宽度 | 说明 |
|---|---|---|---|---|
| `f` | — | 帧号 | 十进制 | 从 1 开始，= `emu.framecount()` |
| `joy1` | `$0014`（`Joy1Status`） | `crates/legacy-core/src/memmap/...` 输入面 | 2 hex | 影片实际施加到该帧的输入；**必须取 `joypad.get(1)` 转字节**，不得取 `$0014` 锁存值（§3.3） |
| `joy2` | `$0015`（`Joy2Status`） | 同上 | 2 hex | 本片恒 `00`；缺列视为无效基线 |
| `gm` | `$001D` | `GameMode`（`zero_page_face.rs:73`） | 2 hex | 0=gameplay，1=非游戏 |
| `mr` | `$001E` | `MainRoutine`（`:74`） | 2 hex | 2=载房，3=游戏，7=结局 |
| `t1f` | `$001F` | `TitleRoutine`（`:75`） | 2 hex | 结局相 `1D` |
| `iscred` | `$007B` | `IsCredits`（`enemy_ai_zero_page_face.rs:43`） | 2 hex | 1=credits |
| `creditpage` | `$0080` | `CreditPageNumber`（`:48`） | 2 hex | credits 页号 |
| `scrollY` | `$00FC` | `ScrollY` | 2 hex | 纵向滚动；**不作结局判据**（#284：末帧不是到达值） |
| `structptr` | `$003D-$003E` | `AreaPointers_RAM.StructPtrTable`（`zero_page_extra_face.rs:57`，u16 LE） | 4 hex | 低字节在 `$003D`，高字节在 `$003E` |
| `endtype` | `$6872` | `EndingType`（`ending-routine.md`） | 2 hex | 1..5 |
| `atend` | `$6883` | `AtEnding` | 2 hex | 1=结局已置位 |

> `$0014` 的单独内存值在「该帧游戏未读控制器」时会保持上一帧旧值（120540 帧整片同帧比有 214 帧不一致，绝大多数是释放边沿保持一拍），**不能**单独用它证明无丢输入；输入保真用 `joypad.get(1)`（§3.3），`frames.tsv` 的 `joy1` 也取该值。

### 2.2 `pages.raw`：判等面全集（全 2KB/帧）

- 长度必须恰为 `N * 2048`，第 f 帧（1-based）对应偏移 `(f-1)*2048`，字节顺序为 `$0000,$0001,...,$00FF,$0100,...,$07FF`。
- 覆盖范围：`$0000-$07FF` 全部 2KB（零页 + 栈 + `$0200-$02FF` OAM shadow + `$0300-$03FF` 对象池 + `$0400-$04FF` 敌页 + `$0500-$05FF` + `$0600-$06FF` + `$0700-$07FF`）。
- **不含** `$6000-$7FFF`（MMC1 PRG RAM）与 CHR/PPU 寄存器；原因：本基线判据是 CPU 侧游戏态，PRG RAM 在本片未被游戏逻辑使用（后续若发现使用，另立 v2 扩面）。
- 差分粒度：按页（每 256B）比，报告 page0..page7 的首个差异字节与偏移；不做整块 sha 作为唯一判据（要能定位）。
- 生成方式：Lua 每帧把 2048 个 `memory.readbyte` 写入二进制文件；`io.open("...","wb")`，每 1000 帧 `flush()`。写盘量约 247 MB/120540 帧，属可接受的分析工作区产物（`analysis/` 不入库）。

### 2.3 `files.sha256` 与 `manifest.json`

`files.sha256` 是 `sha256sum` 兼容文本（`<sha>  <相对路径>`），至少覆盖 `frames.tsv`、`pages.raw`、影片、inputlog、probe 脚本。

`manifest.json` 字段（键名固定）：

```json
{
  "format": "fceux-2.2.3-win-oracle-v1",
  "created_utc": "2026-12-02T00:00:00Z",
  "emulator": {"name": "FCEUX", "version": "2.2.3", "platform": "win32", "runner": "wine-6.0.3",
               "exe_sha256": "6d5129bb...", "zip_sha256": "4753f141..."},
  "rom": {"path": "rom/Metroid (USA).nes", "sha256": "e6e6b7014685adae447ebb3833242815747bc1e5df83ade79f693fb67cf565b6"},
  "movie": {"path": "movies/lordtom-metroid-100p.fm2", "sha256": "471b441c...", "frames": 120540},
  "inputlog": {"path": "movies/lordtom-metroid-100p.inputlog", "sha256": "094de4af...", "lines": 120540},
  "frames": {"first": 1, "last": 122700, "play_frames": 120540},
  "files": {"frames.tsv": "0fbf...", "pages.raw": "<待生成>", "f223exact.tsv": "acd0..."},
  "probe": {"script": "analysis/fceux223-win/probe-f223win.lua", "sha256": "4ce71df948e3a761fc63052d22504f4a072a2c0e8a9e0f20c8dc3e7b1eb697ad"},
  "notes": "f>120540 为影片结束后无输入续跑，joy1=00"
}
```

## 3 采样链与完整性证明

### 3.1 采样循环

```lua
-- pages.raw 扩展段（伪代码；实现卡生成 probe-pages.lua，本规格未产出该文件）
local fh = io.open("Z:/.../frames.tsv", "w")
fh:write("f\tjoy1\tjoy2\tgm\tmr\tt1f\tiscred\tcreditpage\tscrollY\tstructptr\tendtype\tatend\n")
local pf = io.open("Z:/.../pages.raw", "wb")
local f = 0
pcall(function() emu.speedmode("nothrottle") end)
while f < MAXF do
  emu.frameadvance(); f = f + 1
  -- 先写状态行；同时写 2048 字节页
  -- ... string.format("%d\t%02X...", ...) ...
  for a = 0, 0x7FF do pf:write(string.char(memory.readbyte(a))) end
  if f % 1000 == 0 then fh:flush(); pf:flush() end
end
fh:close(); pf:close(); os.exit(0)
```

- 采样时机：`emu.frameadvance()` **返回之后**；这与 #284 的 `f223win.tsv` 一致。
- 该时机下 `joypad.get(1)` = 本帧施加输入；`$0014` 是游戏最后一次读控制器后的锁存值，不能替代（§3.3）。
- 每帧先写 `frames.tsv` 再写 `pages.raw`，两者行/块数必须相等；不等即 fail-loud。

### 3.2 帧连续性

必须机械检查，不得目测：

```bash
awk -F'\t' 'NR>1{if($1!=NR-1){print "bad_seq",NR,$1; bad=1}} END{print "rows",NR-1; exit bad}' frames.tsv
```

已产出 `f223win.tsv` 的结果：`rows 120540`、`f=1..120540` 连续、`bad_seq=0`（2026-12-02 实跑）。

### 3.3 输入保真（无丢输入）

**证据链**：inputlog 每行是影片在对应帧的按键字；FCEUX 用 `joypad.get(1)` 读当前施加值，与 inputlog 逐行比。

- 前 300 帧：`pad1[f] == inputlog[f-1]`，mismatch=0。
- 全片：`f223inputpad.tsv` 120540 行，`pad1[f] == inputlog[f-1]`，**mismatch=0**；`f=1..120540` 连续（2026-12-02 实跑）：

```bash
python3 - <<'PY'
import csv
rows=list(csv.DictReader(open('analysis/fceux223-win/f223inputpad.tsv'),delimiter='\t'))
inp=[int(l.split()[0],16) for l in open('movies/lordtom-metroid-100p.inputlog')
     if l.strip() and not l.startswith('#')]
bad=[r['f'] for r in rows if int(r['pad1'],16)!=inp[int(r['f'])-1]]
print(len(rows),len(inp),len(bad),bad[:5])
PY
# 输出：120540 120540 0 []
```

- 相位：inputlog 第 f 行 → oracle 第 f 帧；Rust `state_row` 的 `w.zp[0x14]` 在 tick f 是第 f 行，因此**输入对拍要 `oracle.joy[f] ↔ rust.zp14[f-1]`**（与 `tas_replay_diff.py` 的 `emu[f] ↔ rust[f-1]` 一致）；RAM 页仍同帧比（§5.2）。
- `$0014` 整片同帧比有 214 帧不一致，但都是「保持上一值」的边沿，不是丢键；**禁止**把 214 当丢输入。`joypad.get` 全片零 mismatch 才是无丢输入证据。

### 3.4 结局窗口连续性

`f223exact.tsv`：`f=119900..122700` 共 2801 行，逐帧连续（已用 Python 检查）。关键跃迁：

| 帧 f | `gm` | `mr` | `t1f` | `$7B` | `endtype` | `atend` | 事件 |
|---|---|---|---|---|---|---|---|
| 120540 | 00 | 03 | 1A | 00 | 00 | 00 | 影片最后一帧；仍在游戏态 |
| 120783 | 00 | 03 | 1A | 00 | 00 | 00 | 结局前最后一帧 |
| 120784 | 00 | **07** | **1D** | 00 | 00 | **01** | 进入结局相、AtEnding 置位 |
| 121988 | 01 | 07 | 1D | 00 | **05** | 01 | EndingType=5（最差档） |
| 122565 | 01 | 07 | 1D | **01** | 05 | 01 | IsCredits=1，开始 credits |
| 122700 | 01 | 07 | 1D | 01 | 05 | 01 | 窗口末帧，The End |

- 整个窗口 `f>120540` 已无影片输入，`joy1=00` 必须显式写入，不得把 inputlog 外推。
- `$1F=1D` 与 `atend=1` 各 1917 帧（120784..122700），`endtype=5` 713 帧（121988..122700），`$7B=1` 136 帧（122565..122700）；这些计数是窗口完整性的旁证，不是判据本身。

## 4 结局窗口与对照面

### 4.1 判决

到结局的判据（沿用 #281，A 级由 #284 复核）：

```
reached_ending := (endtype in 1..5) AND (iscred == 1) AND (t1f == 0x1D)
```

- 三环境（Mesen2.1.1 / FCEUX2.5 / FCEUX2.2.3）在末帧原来都没有 `$1F=1D`；Windows2.2.3 在 f120784 到达 `1D`、f121988 得到 `endtype=5`、f122565 `credits=1`，因此 **Windows2.2.3 到结局**。
- `$FC`（ScrollY）不作为判据：末帧值是残留滚动，不是「到达结局」的门。

### 4.2 对照面包含/不包含结局链

| 段 | 纳入对拍 | 形式 | 理由 |
|---|---|---|---|
| `f=1..120540` gameplay | 是 | 逐帧稀疏 + 全 2KB 页 | 影片有完整输入，能把「输入→状态」逐帧钉死 |
| `f=120784..122700` 结局链 | **只纳入变量里程碑** | `frames.tsv` 逐帧；`pages.raw` 只在 checkpoint 比 | 结局链含 credits 文本/滚动/计时，Rust 侧尚未达到（#281：Rust 未到结局），逐帧全页/像素会把「未实现」误报成「行为差」；先钉变量链，等 Rust 能到结局再扩到全页 |
| 结局像素 | 否 | 只留 `end122700.png` 作 smoke | 字体/滚动相位/文本实现自由度高，Stage A 不作为 gate |

- 结局链的 checkpoint 全页（`f=120784,121988,122565,122700`）仍要生成，供将来 Rust 到达结局后直接比；本规格只把它标为 **informational**，不设 fail。
- 不计入对照面的还有：APU 音频、PPU 像素（非结局段也不做整帧像素 diff，像素只做抽样 smoke）。

## 5 Rust 对拍接口

### 5.1 输入

- Rust 侧已有 `crates/legacy-core/src/bin/rust_screenshot.rs:318-330` 的 `state_row()`：每 tick `{"f":N,"rl":...,"w":{"zp":"...","iram":"...","wram":"...","pw":"..."}}`；`watch_snapshot()` 为全量快照。**本规格不改 Rust**。
- `w.zp` = `$0000-$00FF`；`w.iram` = `$0100-$07FF`（512B 十六进制串）；因此 `$0000-$07FF` 可由 `zp` + `iram` 拼接。`$003D-$003E` 从 `zp` 取 `[0x3D:0x3F]`，`$6872/$6883` 从 `wram`（`$6000` 基址换算）。
- 缺帧策略：oracle 有、Rust 无 ⇒ 默认 fail-loud（rc=2）；仅显式 `--allow-rust-missing` 放行，并在报告里记 `missing`，不得静默补零。

### 5.2 对齐规则

| 面 | 对齐 | 说明 |
|---|---|---|
| RAM 页 `$0000-$07FF` | `oracle[f] ↔ rust.page[f]` | 同帧；帧号都从开机第 1 帧计 |
| 输入 `$0014` | `oracle.joy[f] ↔ rust.zp[0x14][f-1]` | 只移输入，不移 RAM；这是 FCEUX「键在帧前施加、状态在帧后采」的既定相位 |
| 稀疏结局字段 | `oracle[f] ↔ rust[f]` | 同上 |

- 若 Rust 腿的帧计数从 0 开始，先统一成 1-based 再比；报告必须写 `frame_base`。
- 首个分歧报告必须带：`f`、面（page0..7/sparse 名）、oracle 值、rust 值、前 16 字节上下文、最近 8 帧输入。

### 5.3 首版范围（建议）

| 范围 | 帧 | 判等面 | 通过条件 |
|---|---|---|---|
| A 冒烟 | `f=1..2400` | 稀疏 12 列 + `$0300-$03FF` + `$0400-$04FF` 全页 | 稀疏零 mismatch；两页零差异；输入 2400 行零 mismatch |
| B 结局窗口 | `f=119900..122700` | 稀疏 12 列逐帧；全页仅 4 个 checkpoint | `t1f/atend/endtype/iscred` 的首次跃迁帧与值全对；checkpoint 全页仅 informational |
| C 全片 | `f=1..120540` | 全页 | Stage 2；Rust 必须先能稳定跑到 120540，否则只做 A+B |

- A 的 2400 帧覆盖开机/标题/首次载房/首段 gameplay（#284 已确认 `$1F` 在 f120784 才到结局，2400 帧内无结局）。
- B 的窗口从 119900 开始，早于 120540 影片末尾，能同时覆盖「影片最后一帧→结局相」的切换。
- 不做整段 `f=1..122700` 全页对拍：结局链 Rust 未实现，会制造大量假差；等实现卡完成后再扩 C。

### 5.4 报告格式

`compare.json` 至少：

```json
{
  "oracle_manifest": "manifest.json",
  "rust_state": "rust.state.jsonl",
  "frame_base": 1,
  "scope": "A|B|C",
  "first_divergence": {"f": 1305, "surface": "ram", "page": 4, "offset": 86,
                       "oracle": "00", "rust": "27", "recent_inputs": ["00","01"]},
  "counts": {"frames_compared": 2400, "sparse_mismatch": 0, "page_mismatch": 0, "missing_rust": 0},
  "milestones": {"t1f_1d": 120784, "endtype_5": 121988, "credits_1": 122565},
  "verdict": "pass|fail|inconclusive",
  "artifacts_sha256": {"frames.tsv": "...", "pages.raw": "...", "rust.state.jsonl": "..."}
}
```

判定：`verdict=pass` 仅当本范围所有 gate 面零差异且无 missing；`inconclusive` 用于 Rust 未跑到窗口末（不得写成 pass）。

## 6 边界与未覆盖

1. **版本只靠窗口标题**：Windows exe 无内部版本串（`strings` 空）；若换包，必须重算 exe sha 并重出窗口标题证据。
2. **第三方镜像**：zip 来源非 SourceForge 官方（本机 403）；同版本号不等于官方构建，结论只声称「Windows FCEUX 2.2.3 这一构建的行为」。
3. **`$FC` 不作判据**：已采样，但末帧值不是到达值；不要用它判结局。
4. **结局判定代码未定位**：本规格只固定变量链（`$6872/$7B/$1F`），不声称 `ChooseEnding` 的 Rust 实现已完成；#281 已记录 Rust 未到结局。
5. **`$0014` 锁存**：单看 `$0014` 会误判 214 帧丢键；本规格要求 `joypad.get` 作输入证据，`frames.tsv.joy1` 写 `joypad.get` 值。
6. **Wine 非硬件时序**：Wine 的调度/图形不保证 NES 周期级时序；本规格只用于 CPU 状态逐帧对拍，不用于 lag 周期/PPU 时序结论。
7. **未生成 `pages.raw`**：当前交付只有稀疏/输入物证；实现卡必须按 §2.2 生成并对 `manifest.json` 填真实 sha，不得复用占位。
8. **PRG RAM `$6000-$7FFF` 不在面内**：本片未发现游戏逻辑读写；若后续 trace 发现使用，另立 v2。

## 7 复现与验收命令

```bash
# 1) 包/二进制身份
sha256sum analysis/fceux223-win/fceux-2.2.3-win32.zip analysis/fceux223-win/fceux.exe
file analysis/fceux223-win/fceux.exe

# 2) 全片稀疏基线（已有）
awk -F'\t' 'NR>1{if($1!=NR-1){print "bad_seq",NR,$1; bad=1}} END{print "rows",NR-1; exit bad}' \
  analysis/fceux223-win/f223win.tsv

# 3) 输入保真（已有）：期望 120540 120540 0 []
python3 - <<'PY'
import csv
rows=list(csv.DictReader(open('analysis/fceux223-win/f223inputpad.tsv'),delimiter='\t'))
inp=[int(l.split()[0],16) for l in open('movies/lordtom-metroid-100p.inputlog')
     if l.strip() and not l.startswith('#')]
bad=[r['f'] for r in rows if int(r['pad1'],16)!=inp[int(r['f'])-1]]
print(len(rows),len(inp),len(bad),bad[:5])
PY

# 4) 结局窗口连续性/里程碑
python3 - <<'PY'
import csv
ex=[{k:(int(v,16) if k!='f' else int(v)) for k,v in r.items()}
    for r in csv.DictReader(open('analysis/fceux223-win/f223exact.tsv'),delimiter='\t')]
print(len(ex), ex[0]['f'], ex[-1]['f'], all(ex[i]['f']==ex[i-1]['f']+1 for i in range(1,len(ex))))
for f in (120784,121988,122565,122700):
    r=next(x for x in ex if x['f']==f); print(f,hex(r['t1f']),hex(r['endtype']),hex(r['t1b']),hex(r['atend']))
PY

# 5) 仓库门禁
python3 gates/cli.py check
```

验收映射：

| QA 条目 | 本文件位置 | 状态 |
|---|---|---|
| 逐帧地址含 `$1D/$1E/$1F/$7B/$80/$FC/$6872/$6883/$3D` + 判等面全集 | §2.1/§2.2 | 规格齐全；`pages.raw` 待生成 |
| 120540 输入帧 + 结局到 122700 | §1.4/§3.2/§3.4 | 已产出物证 |
| 文件格式/sha 校验 | §2.3/§1.4 | 规格 + 已有文件 sha |
| 采样链命令/sha/无丢帧丢输入证据 | §1.3/§3.2/§3.3 | 全片输入 mismatch=0 |
| 结局窗口与对照面含/不含理由 | §4.2/§5.3 | 明确 |
| Rust 接口/对齐/首版范围 | §5 | 复用现有接口，不改代码 |
