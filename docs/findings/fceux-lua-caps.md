# FCEUX 2.2.3 (Wine) Lua 能力审计：#296

> 环境：`fceux223.exe` sha256 `6d5129bbf0e71fed5434…013d`（`analysis/traces/fceux-poc/fceux223.exe`）；
> wine `wine-6.0.3`；`xvfb-run -a`；影片 `movies/lordtom-metroid-100p.fm2`（**注意：该文件 sha256 `e3b0c442…`，即 0 字节空文件**——以下读数都是「从开机跑、无录像输入」；M2REP 影片 `/tmp/mov.fm2` 播放时 FCEUX 停在装载/对话框、脚本不启动，未能取得读数，已列为边界）。
> 脚本 `analysis/traces/fceux-caps/audit.lua`、运行器 `run_audit.sh`、日志 `logs/`。
> 每模式一个独立进程；命令固定为 `-nothrottle -pause 0 -readonly 1 -playmovie <movie> -lua <script> <rom>`（**选项顺序实测敏感**：`-lua` 放在 `-playmovie` 前会导致脚本不启动、rc=124）。

## 1. 能力矩阵（全部实测，不是查文档）

| 机制 | 结论 | 证据（日志/命令） |
|---|---|---|
| 逐帧 state dump（`emu.frameadvance`+`memory.readbyte`） | **有** | `logs/state.log` → `RESULT state=OK frames=40`，f1 `$001D=FF` |
| `memory.readbyterange(addr,len,false)` | **有**，返回 **string**（长度=len） | `probe_readbyterange_savestate.lua` → `rbr ok=true type=string len=8`；返回值是 **string**：遍历必须用 `string.byte(t,i)`（`t[i]` 是 nil，`string.format("%02X",t[i])` 会抛 Lua 错误，无头环境弹模态框没人关 ⇒ 挂死 rc=124）。附录A 已是 `string.byte`，实测 `rc=0`、`RESULT byterange=OK len=8 hex=F30D00005E080000` |
| `savestate.create()` + `savestate.save(obj)`/`load(obj)` | **有**（对象内） | `logs/savestate.log`：`ss.create type=userdata`、`ss.save(obj) ok=true`、`ss.load(obj) ok=true` |
| `savestate.save(1)` / 传文件路径 | **无**（`Invalid savestate.save object`） | 同上日志；文件持久化不可用 |
| `memory.registerwrite(0x0400,0x100,fn)` | **有** | `logs/regwrite.log` → `hits=556 frames=60`（口径：起始 f1、窗口 60 帧、空影片；换成有输入影片/换窗口会变，如提交里 QA 独立跑 512/60，差在起止帧）|
| 首帧后再注册 | **有** | `logs/regwrite_late.log` → `hits=556` |
| 无影片（仅 ROM 启动）注册 | **有** | `regwrite` NOMOVIE=1 → `hits=512` |
| 回调内 `memory.writebyte`（重入） | **有** | `logs/br2_reentrant.log` → `frames=30 hits=556 7ff=1` |
| `memory.registerexec(0xC0BC,fn)` | **有** | `logs/regexec.log` → `hits=34 frames=60`（含首帧后注册 `regexec_late` 34；口径同 regwrite）|
| `registerwrite` + `registerexec` **同时**注册 | **不稳定：两种失败形态** | `logs/combo.log`：①挂起（`rc=124`，两条 `ok=true` 后无返回，本机两次）；②静默中止（`rc=0` 但无 `RESULT`，QA 复跑一次）。两种形态都不能依赖 |
| `memory.registerread` | **无（2.2.3 不存在）** | `logs/regread.log` → `type(memory.registerread)=nil` |
| `gui.savescreenshot()` / `savescreenshotas(path)` | **无产物**（返回 true/路径但不落盘，readonly 0/1 均如此） | `logs/shot.log`、`logs/shot_ro0.log`；`find` 无 PNG |
| `gui.gdscreenshot()` | **有**，返回像素串 | `gdscreen_f1850.bin`：245,771B = **11B 头 + 256×240×4=245,760**；头 `FF FE 01 00 00 F0 01 FF FF FF FF`（`[0:2]=FFFE` magic、`[2:4]`=w=0x0100 BE、`[4:6]`=h=0x00F0 BE、`[6:11]`=5 字节尾 `01 FF FF FF FF`）|
| 画面像素导出可读 | **有**（本卡转 PNG） | `gdscreen_f1850.png`（1,169B、256×240、8 色）由 `gdscreen_f1850.bin` 按「头 11B + 4B/px 取前 3 字节」转出；480×224 分支用合成头验证（见 §3.3）。脚本见附录B |

## 2. 原「watch 崩溃」的定界

任务背景里记录过 `registerwrite/registerexec` 在 Wine+playmovie 下 page fault（`0x0058ADDA`）。本卡在当前二进制（sha `6d5129bb…`）上用 `-lua` **未复现**；但 `-loadlua` 下稳定复现（见本节末两条）：

- 单 hook、首帧前注册：OK（regwrite 556 / regexec 34 hits）；
- 首帧后注册：OK（同读数）；
- 无影片：OK（regwrite 512 hits）；
- 回调内再写内存：OK；
- **两者同时注册**：不稳定，两种形态——挂起（rc=124，日志停在注册成功后；本机两次）、静默中止（rc=0 但无 RESULT；QA 复跑一次）；
- **`-loadlua` 二次加载**：4/4 次启动即 `page fault on read access to 00000000 at address 0058ADDA`（`state/regwrite/regexec/gdshot` 四种 MODE 全部如此，脚本一行未执行）；同命令换成 `-lua` 即正常。⇒ 任务背景里的 `0x0058ADDA` 崩溃**由 `-loadlua` 选项路径触发，不是 registerwrite/registerexec 本身**（watch 单 hook 在 `-lua` 下可用）。

结论：`registerwrite`/`registerexec` 单用可用；**不要在同一 run 同挂两个 hook**（会挂死或静默中止；这是 Lua hook 组合问题，不是 Wine 崩溃）。`0x0058ADDA` page fault 已用 `-loadlua` 稳定复现（4/4），`-lua` 下未复现。

## 3. 截图链路与像素 diff

### 3.1 两份文件（口径唯一）
- FCEUX：`analysis/traces/fceux-caps/gdscreen_f1850.png`（sha256 `41d6cb90…1167`，256×240、8 色；由 `gdscreen_f1850.bin` sha256 `e9b47f67…f0b8` 转出，头 11B）。
- Rust：`analysis/traces/fceux-caps/rust_f1850.png`（sha256 `b9ff485c…937e`，256×240、11 色；capture 来自 `rust_screenshot --schedule /tmp/rs296.sched --out /tmp/rs296b`，f1850）。
- 比的是**原始 RGB**（PNG 解码为 RGB、忽略 alpha；gd 负载取每 4B 的前 3B），**不调色板**。

### 3.2 唯一读数（按上面两份文件复算）
- 逐像素 RGB 不等：**16,538 / 61,440（26.92%）**。
- 复算脚本（本卡附录B + 下面一行）：`python3 analysis/traces/fceux-caps/gdshot_to_png.py <bin> <png>` 与
  `python3 -c "from PIL import Image as I; a=I.open('analysis/traces/fceux-caps/rust_f1850.png').convert('RGB').tobytes(); b=I.open('analysis/traces/fceux-caps/gdscreen_f1850.png').convert('RGB').tobytes(); print(sum(1 for k in range(61440) if a[3*k:3*k+3]!=b[3*k:3*k+3]))"` → `16538`。
- **旧数字已作废并说明来历**：`17,028` 是「拿 bin 现算、但 PNG 转换用错头长 6B」的口径；`24,776`/`24,495` 是拿错位的 `gdscreen_f1850.png`（用 6B 偏移生成，已被本卡替换）与 Rust 图比。三者不可与本节混用。
- 差异性质：FCEUX 1848/1849/1850 三帧像素完全相同（sha `e9b47f67…`，见 QA 独立复跑），说明该时刻画面静止；与 Rust 差 26.9% 主要是**场景/相位不同**（FCEUX 侧为空影片、从开机跑；Rust 侧是 `inputlog→joy` 重建，且 L4 另有 lag 相位），不是水平滚动。

### 3.3 240×224 分支
- 无头模式只能得到 256×240（`gdscreenshot` 返回的是当前视频表面尺寸；240×224 需 GUI「Video→窗口尺寸」设置，本卡未能在 xvfb+wine 下设定）。
- 转换器对尺寸是**读头驱动**的：合成 240×224 头（`FF FE 00 F0 00 E0` + 5B 尾）跑 `gdshot_to_png.py` → 输出 PNG `240×224`（113,663B，PIL 解码确认）。⇒ 尺寸分支已验证；真实 240×224 表面未取得，如实列为未覆盖。

### 3.4 与 L4 的关系
L4 用 emu 侧 PNG + lag 对齐（`analysis/verify/*/phase-pages.md` 口径）；FCEUX 这条 gdshot 只证明**像素可读、格式可转换**；直接同帧 diff 不能当 L4 判据，需先做相位对齐（本卡未做输入相位对齐，故 26.9% 不是等价性或回归证据）。

## 4. 「详细定位」可依赖的最小工具面

**可用**：
1. 逐帧 `memory.readbyte` / `readbyterange` 做状态 dump（已在 #293/#294 用）；
2. `savestate.create/save(obj)/load(obj)` 做分支点回档（必须同进程内用对象，不能落文件）；
3. 单 hook 的 `registerwrite`（写 watch）或单 hook `registerexec`（PC watch）做**定向**定位；
4. `gui.gdscreenshot()` 取像素做画面证据。

**不可用/不要依赖**：
- `registerread`（2.2.3 无）；
- `gui.savescreenshot*`（返回成功但不落盘）；
- 同一 run 同时挂 write+exec hook（挂起）；
- 依赖文件形式的 savestate。

**替代**：watch 不可用时 = 逐帧内存 diff（`fceux_oracle.py diff`） + PC 级 `registerexec` 单 hook（或 ROM 反汇编静态断点）+ 帧末 dump 交叉。

## 5. 复现命令

```bash
# 能力矩阵逐项（每模式一进程；约十几秒/次，Wine 首次可能 <2 分钟）
bash analysis/traces/fceux-caps/run_audit.sh state 40
bash analysis/traces/fceux-caps/run_audit.sh regwrite 60        # hits=556
bash analysis/traces/fceux-caps/run_audit.sh regwrite 60 1      # 无影片 hits=512
bash analysis/traces/fceux-caps/run_audit.sh regwrite_late 60   # hits=556
bash analysis/traces/fceux-caps/run_audit.sh regexec 60         # hits=34
bash analysis/traces/fceux-caps/run_audit.sh regread 10         # type=nil
bash analysis/traces/fceux-caps/run_audit.sh shot 130           # 返回 true 但无文件
bash analysis/traces/fceux-caps/run_audit.sh gdshot 130         # 245771B；再 python3 gdshot_to_png.py 转 PNG
python3 analysis/traces/fceux-caps/gdshot_to_png.py analysis/traces/fceux-caps/gdscreen_f1850.bin /tmp/f1850.png
# 双 hook 挂起（会卡满 timeout）
timeout 100 xvfb-run -a wine analysis/traces/fceux-poc/fceux223.exe -nothrottle -pause 0 -readonly 1 \
  -playmovie Z:\\…\\movies\\lordtom-metroid-100p.fm2 -lua Z:\\tmp\\combo.lua Z:\\…\\rom\\Metroid\ \(USA\).nes
```

## 6. 边界
- 只覆盖 Windows 版 2.2.3（sha `6d5129bb…`）+ wine 6.0.3；Linux 版 API 面可能不同。
- 影片：`movies/lordtom-metroid-100p.fm2` 是 **0 字节空文件**（sha `e3b0c442…`），读数均为「开机无输入」；M2REP `/tmp/mov.fm2`（sha `471b441c…`）播放时脚本不启动（停在装载/对话框，rc=124），未取得读数。
- `-loadlua` 已测：4/4 启动即 `page fault … 0058ADDA`（`-lua` 正常），见 §2。
- 240×224 真实视频表面未取得（无头无法设 GUI 选项），只验证了转换器尺寸分支（§3.3）。
- `crates/` 零改动。

## 附录A：audit.lua（复制到 analysis/traces/fceux-caps/audit.lua；analysis/ 被 .gitignore 忽略，故内联保可复现）
```lua
-- FCEUX 2.2.3 (Wine) Lua capability audit.
-- One mode per process; results go to $OUT (text) and stdout.
local out = os.getenv("OUT") or "Z:/tmp/fceuxcaps/out.txt"
local mode = os.getenv("MODE") or "state"
local frames = tonumber(os.getenv("FRAMES") or "120")
local fh = io.open(out, "w")
local function log(s) fh:write(s .. "\n"); fh:flush(); print(s) end
log("mode=" .. mode .. " frames=" .. frames)

pcall(function() emu.speedmode("nothrottle") end)

local f = 0
local hits = 0

if mode == "state" then
  while f < frames do
    emu.frameadvance(); f = f + 1
    local b = memory.readbyte(0x1D)
    if f <= 3 then log(string.format("f%d gameMode=%02X", f, b)) end
  end
  log("RESULT state=OK frames=" .. f)

elseif mode == "byterange" then
  while f < frames do emu.frameadvance(); f = f + 1 end
  local ok, t = pcall(function() return memory.readbyterange(0x600, 8, false) end)
  if ok then
    local s = ""
    for i = 1, #t do s = s .. string.format("%02X", string.byte(t, i)) end
    log("RESULT byterange=OK len=" .. #t .. " hex=" .. s)
  else
    log("RESULT byterange=FAIL err=" .. tostring(t))
  end

elseif mode == "savestate" then
  while f < 100 do emu.frameadvance(); f = f + 1 end
  local ok1, sm = pcall(function() return savestate.create() end)
  log("savestate.create ok=" .. tostring(ok1) .. " obj=" .. tostring(sm ~= nil))
  local path = "Z:/tmp/fceuxcaps/audit.fc0"
  local ok2, e2 = pcall(function() savestate.save(path) end)
  log("savestate.save(file) ok=" .. tostring(ok2) .. " err=" .. tostring(e2))
  local ok3, e3 = pcall(function() savestate.load(path) end)
  log("savestate.load(file) ok=" .. tostring(ok3) .. " err=" .. tostring(e3))
  local ok4, e4 = pcall(function() savestate.save(sm) end)
  log("savestate.save(obj) ok=" .. tostring(ok4) .. " err=" .. tostring(e4))
  while f < 120 do emu.frameadvance(); f = f + 1 end
  log("RESULT savestate=OK frames=" .. f)

elseif mode == "regread" then
  log("type(memory.registerread)=" .. type(memory.registerread))
  log("RESULT registerread=" .. (type(memory.registerread) == "function" and "EXISTS" or "ABSENT"))

elseif mode == "regwrite" or mode == "regwrite_late" then
  local cb = function(addr, size, value) hits = hits + 1 end
  if mode == "regwrite" then
    local ok, e = pcall(function() memory.registerwrite(0x0400, 0x100, cb) end)
    log("registerwrite(before first frame) ok=" .. tostring(ok) .. " err=" .. tostring(e))
    fh:flush()
    while f < frames do emu.frameadvance(); f = f + 1 end
  else
    emu.frameadvance(); f = 1
    local ok, e = pcall(function() memory.registerwrite(0x0400, 0x100, cb) end)
    log("registerwrite(after 1st frame) ok=" .. tostring(ok) .. " err=" .. tostring(e))
    fh:flush()
    while f < frames do emu.frameadvance(); f = f + 1 end
  end
  log("RESULT regwrite=" .. mode .. " hits=" .. hits .. " frames=" .. f)

elseif mode == "regexec" or mode == "regexec_late" then
  local cb = function() hits = hits + 1 end
  if mode == "regexec" then
    local ok, e = pcall(function() memory.registerexec(0xC0BC, cb) end)
    log("registerexec(before first frame) ok=" .. tostring(ok) .. " err=" .. tostring(e))
    fh:flush()
    while f < frames do emu.frameadvance(); f = f + 1 end
  else
    emu.frameadvance(); f = 1
    local ok, e = pcall(function() memory.registerexec(0xC0BC, cb) end)
    log("registerexec(after 1st frame) ok=" .. tostring(ok) .. " err=" .. tostring(e))
    fh:flush()
    while f < frames do emu.frameadvance(); f = f + 1 end
  end
  log("RESULT regexec=" .. mode .. " hits=" .. hits .. " frames=" .. f)

elseif mode == "shot" then
  while f < frames do emu.frameadvance(); f = f + 1 end
  local ok, e = pcall(function() return gui.savescreenshot() end)
  log("gui.savescreenshot() ok=" .. tostring(ok) .. " ret=" .. tostring(e))
  local ok2, e2 = pcall(function() return gui.savescreenshotas("Z:/tmp/fceuxcaps/shot.png") end)
  log("gui.savescreenshotas ok=" .. tostring(ok2) .. " ret=" .. tostring(e2))
  log("RESULT shot=OK frames=" .. f)

elseif mode == "gdshot" then
  while f < frames do emu.frameadvance(); f = f + 1 end
  local ok, s = pcall(function() return gui.gdscreenshot() end)
  if ok and type(s) == "string" then
    local sh = io.open("Z:/tmp/fceuxcaps/gdshot.bin", "wb"); sh:write(s); sh:close()
    log("RESULT gdshot=OK bytes=" .. #s .. " dim=" .. (#s == 256*240*3 and "256x240x3" or (#s == 240*256*3 and "240x256x3" or "unknown")))
  else
    log("RESULT gdshot=FAIL err=" .. tostring(s))
  end
end

fh:close()
os.exit(0)
```

## 附录B：gdshot_to_png.py（与仓库内 analysis/traces/fceux-caps/gdshot_to_png.py 同文）
```python
#!/usr/bin/env python3
import sys, zlib, struct

def main(src, dst):
    d = open(src, 'rb').read()
    assert d[:2] == b'\xff\xfe'
    w = int.from_bytes(d[2:4], 'big'); h = int.from_bytes(d[4:6], 'big')
    pay = d[11:11 + w * h * 4]
    raw = bytearray()
    for y in range(h):
        raw.append(0)
        row = pay[y*w*4:(y+1)*w*4]
        for x in range(w):
            raw += row[x*4:x*4+3]
    def chunk(t, b):
        return struct.pack('>I', len(b)) + t + b + struct.pack('>I', zlib.crc32(t + b) & 0xffffffff)
    png = b'\x89PNG\r\n\x1a\n' + chunk(b'IHDR', struct.pack('>IIBBBBB', w, h, 8, 2, 0, 0, 0)) + chunk(b'IDAT', zlib.compress(bytes(raw), 9)) + chunk(b'IEND', b'')
    open(dst, 'wb').write(png)
    print(f'wrote {dst} {w}x{h} {len(png)}B')

if __name__ == '__main__':
    main(sys.argv[1], sys.argv[2])
```
