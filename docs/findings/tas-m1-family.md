# M1 族定界：f2142–f2170 四个签名族的同根判定与 lag 关系

日期：2026-11-30　状态：已复现 / 同根判定 B / lag 关系已否证因果
数据源：本卡新跑 6000 帧开/关表各一次（命令见 §1）；不修改 `crates/`。

## 0. 结论

1. **M1 的四个签名不是四条独立缺陷，是同一条级联链在四个时刻的字节数快照。**
   四族首帧（f2142/f2148/f2150/f2170）的首差地址**全部是 `$0401`（槽0 X）**，槽0 的 X 差恒为 `0x3C(emu)/0x3D(rust)`；字节数 13–17（开表）/ 17–24（关表），随级联字段的增减变化，并不是稳定的族身份。#209 全片跑里的 18/20/21/22 是那次运行的快照值，本卡 6000 帧跑已不可复现同样的字节数组合。
2. **M1 不是 emu lag f2139/f2167 造成的。** 开表后 Rust 已精确复现这两次停拍（`rust f2138==f2139`、`f2166==f2167`），但 M1 四帧仍然差；而 `$0401` 的首次分叉在 **f1907**，早于第一次 lag 32 帧。关表时 Rust 不停拍、差异更大，同样不能把 M1 归给 lag。
3. **M1 的根因来自更早的 f1904 表坐标错位（#210）**：开表在 f1904 多跳一帧，使槽0 的世界推进落后一拍（f1907 emu X=78 / rust X=79），此后槽0 X、data05 bit6、槽1 X/计时器级联成 M1 的四个签名。该归因为 **B**：表坐标已由 #210 两跑对照证实，但「修坐标后 M1 全部消失」尚未实跑（需改编译表，超出本卡写面）。
4. **lag 关系的判定方法**：同一 inputlog 的开/关表两跑，在 f2139/f2167 检查 `$0400-$04FF` 的相邻帧相等性；开表 Rust 与 emu 同停、关表 Rust 不停，可把「lag 建模」与「M1 内容差」分离。结果见表 §3。
5. **下一步应开实现卡，不是规格卡**：根因已落到表坐标（#210 的 `--align-offset -2`）与生成器，修复是数据/工具链改动，规格已足够；再开规格卡只会重复 #210。

## 1. 复现

### 1.1 命令

```bash
cd /home/peng/workspace/metroid-decomp
# 关表（默认）
python3 tools/tas_replay_diff.py replay \
  --inputlog movies/lordtom-metroid-100p.inputlog --frames 6000 \
  --out /tmp/r212-off --range 0400-04FF --allow-rust-missing --timeout 900
# 开表（gameplay-only）
python3 tools/tas_replay_diff.py replay \
  --inputlog movies/lordtom-metroid-100p.inputlog --frames 6000 \
  --out /tmp/r212-on --range 0400-04FF --allow-rust-missing --timeout 900 \
  --lag-oracle tools/lag_oracle/lag-frames-full-gameplay.json
```

两跑均 rc=0。

### 1.2 产物与 sha256

| 产物 | sha256 |
|---|---|
| `tools/lag_oracle/lag-frames-full-gameplay.json` | `275c900ddbaef972bbed16dec68f01befe3b14da38ce71bd6c3f0a82a924fc52` |
| `/tmp/r212-on/report.json` | `760fd48d5b81cfac1d6d19b430e7d4f118741215b9350c30414d37020e269e7e` |
| `/tmp/r212-off/report.json` | `7013f2d27842f6541a27795c188ea0f229ebcc70f4aff7c469f49191e058deb4` |
| `/tmp/r212-on/rust.state.jsonl` | `25f2cfdbfed5a55d7e4ed818eb7c904a4bc6d42381f0b1a8caa5c62ffcc8ce58` |
| `/tmp/r212-off/rust.state.jsonl` | `86c9a01615a528f7681a856ea70ebcaa5001f4f3889add06197263382b0cb8c1` |

### 1.3 首分歧与 M1 的关系

- 开表 6000：首分歧 **f1904 `$0431`，4 B（emu 119 / rust 120）**，与 #208/#210 一致；`$0401` 首次分叉在 **f1907（emu 78 / rust 79）**。
- 关表 6000：首分歧 **f1861 `$0401`，8 B（emu 110 / rust 109）**，与 #207/#208 的关表基线一致。
- ⇒ **M1 的 f2142 不是本次运行的首个差异**，它是「`$0401` 已经分叉后，字节数首次达到该族签名的时刻」。把 M1 当作首分歧会误导根因排序。

## 2. 四族的逐帧证据（开表）

| 族（#209 首现） | 本跑首帧 | 首差地址 | 字节数（开/关） | 槽0（Y,X,data05）emu → rust | 槽1 X `$0411` emu → rust |
|---|---:|---|---:|---|---|
| #9 | 2142 | `$0401` | 13 / 17 | `78 3C 88` → `78 3D 24` | `CB` → `CC` |
| #5 | 2148 | `$0401` | 15 / 21 | `78 3C 88` → `78 3D 24` | `C7` → `C8` |
| #1 | 2150 | `$0401` | 16 / 20 | `78 3C 88` → `78 3D 24` | `C5` → `C6` |
| #6 | 2170 | `$0401` | 13 / 24 | `78 3C 88` → `78 3D 24` | `B7` → `B8` |

共同点（A）：

- 首差地址全部是 `$0401`（`Ens.0.X`），没有一族首差落在别的地址；
- 槽0 X 差恒为 **1 像素**（emu 0x3C = 60 / rust 0x3D = 61）；
- 槽0 data05 `$0405` 为 `88/24`（bit6 反相），槽1 data05 `$0415` 为 `31/95`（同样反相）；
- 字节数差异来自槽1 X（+1）、槽4/5 的 data05 出现位与 delay/health 级联；开表后部分级联被压掉，字节数从 17 降到 13、21 降到 15 等。

⇒ **四族的「签名」是同一级联链的字节数快照，不是四个不同的首差地址/缺陷。**

## 3. lag 关系：开/关表同一输入对照

### 3.1 emu lag 帧

本 inputlog 在 f2139、f2167 各命中一次 emu lag（表 `lag_frames_d=[2139,2167]`，apply=`[2138,2166]`；`lag_apply_frames` 比 D 早 1）。emu 自身的全页证据：

| 相邻帧 | emu `$0400-$04FF` |
|---|---|
| f2138 → f2139 | 完全相等（停拍） |
| f2166 → f2167 | 完全相等（停拍） |

### 3.2 Rust 开/关表

| 跑法 | f2138 vs f2139 | f2166 vs f2167 | 说明 |
|---|---|---|---|
| 关表 | **不等（Rust 未停）** | **不等（未停）** | 不建模 lag |
| 开表 | **相等（已停）** | 相等/缺行（已停） | 已按表跳过世界更新 |

开表在 f2139/f2167 的差异字节数（12 B / 12 B）仍来自 §2 的既有级联：槽0 X、data05 bit6、槽1 X/data05 等；**M1 四帧在 f2142–2170 的差没有因为这两次停拍被建模而消失**。

### 3.3 因果判定

- `$0401` 首次分叉 f1907 < f2139（早 32 帧）⇒ lag 发生在分叉之后，不能是分叉的原因；
- 开表已让 Rust 在 f2138/f2139、f2166/f2167 与 emu 同停，M1 四帧仍差 ⇒ 停拍建模不能消除 M1；
- 开/关表只改变 M1 的**字节数**（17→13、21→15、20→16、24→13），不改变 M1 的存在与首差地址 ⇒ lag 是级联中的一个额外拍，不是 M1 的根因。

结论：**M1 与 lag 的关系是「同一条更早分叉链的两个表现」，不是 lag 导致 M1。**

## 4. ROM 写点与触发条件

| 字段 | ROM 写点 | 触发条件 |
|---|---|---|
| `$0401`（Ens.0.X） | `LoadEnemyPositionFromTemp 07:FA49` 尾部 `sta Ens.0.x,x`（`prg7_engine.asm:12063-12064`，经 `@applySpeed 07:FA41`） | 槽 active 且本帧移动；每成功移动写一次 |
| `$0405`（Ens.0.data05） | `UpdateEnemy_UpdateEnData05Bit6 07:F3AA`（`prg7_engine.asm:10728-10744`） | 每槽每帧翻转 bit6；可见性门 `07:F37F` |
| `$0411`（Ens.1.X） | 同 `07:FA49`（槽1 基址 `$0410`） | 同上 |
| `$0415`（Ens.1.data05） | 同 `07:F3AA`（槽1 基址 `$0414`） | 同上 |

这四个写点都是**每帧移动/翻转**路径，没有 M1 帧专属的初始化/生成写点；`prg7_engine.asm:8945` / `:12222` 的生成/传送写点在这四帧没有进入（若进入会是整槽换位，而不是 X 差 1）。

## 5. 同根判定与可证伪判据

### 5.1 同根（B）

- 四族首差同址 `$0401`、槽0 X 同差 1、data05 bit6 同反相；唯一更早的 `$0401` 分叉是 f1907，先于四族全部首帧。
- 字节数不稳定（开/关表与 #209 全片跑都不同）⇒ 以字节数分族只是观测快照，不能当独立根因。
- 因此判定：**四族同根，根在更早的槽0 世界推进差一拍。**

### 5.2 根因指向 #210 的表坐标（B）

- 开表 `lag_apply_frames` 含 `1904`；#210 已用两跑对照证明该条目应在 **1903**（`--align-offset -2`，当前生成器没有该参数）。
- 现表在 f1904 多跳一帧 ⇒ Rust 槽0 的世界推进落后一拍 ⇒ f1907 首次 `$0401` 分叉（emu 78 / rust 79）⇒ 槽1 计时器/位6 级联成 M1。
- 这是 B：表坐标已 A，但「改坐标后 M1 消失」尚未实跑；本卡不修改 `crates/` 的编译表，故不能在本卡内完成该验证。

### 5.3 可证伪判据

- **P1（根因成立）**：按 #210 把 apply 坐标整体 −1（1904→1903、1928→1927、1860→1859；boot 单独校准）后，f1907 的 `$0401` 差应消失，M1 四帧（2142/2148/2150/2170）的首差应后移或消失，下一处分歧应晚于 2170。
- **P2（否证）**：若坐标修正后槽0 X 已相同、M1 四帧仍有任一帧首差在 `$0401`，则 M1 另有独立根因，需改查槽0 移动路径（`07:FA49` 的入口条件）或房间对象初始化。
- **P3（lag 否证）**：若在保持现表的前提下，人为把 f2139/f2167 改成不停拍，M1 的字节数会变化但存在性不变（本卡开/关表已给出该形态）⇒ lag 不是根因。
- 本卡能当场验的部分：开/关表两跑已验 P3 的存在性不变；P1 需要编译表改动，留给实现卡。

## 6. 下一步建议

**开实现卡，不开规格卡。** 理由：

1. 根因已定位到具体数据/坐标（#210 的 apply 坐标 −1，生成器需新增 `--align-offset`），规格已由 #210 给全；
2. 修复是工具链 + 表数据，不是新语义；
3. 验证判据已明确（P1/P2），实现卡可直接按 P1 复跑 6000 帧并检查 M1 首帧是否消失。

建议实现卡写面：`tools/lag_oracle_table.py`（`--align-offset`）、`tools/lag_oracle/lag-frames-full-gameplay.json`（重生成）、`crates/legacy-core/src/frame/lag_oracle_table.rs`（编译表同步）；验收=开表 6000 首分歧后移、M1 四帧首差不再为 `$0401`。

## 7. 边界与分级

- **A**：开/关表首分歧 f1904 `$0431` 4B / f1861 `$0401` 8B；M1 四帧首差 `$0401`、槽0 X 0x3C/0x3D、data05 88/24 与 31/95；emu f2138=f2139、f2166=f2167；开表 Rust 在 f2138/f2139 同停；关表不停；`$0401` 首次分叉 f1907；写点 bank:addr。
- **B**：四族同根、根因指向 #210 表坐标；「修坐标后 M1 消失」尚未实跑。
- **C**：M1 后段复发（f24779/f45742/f66008 等）与本卡 6000 帧窗口无交集，未在本卡重新定界。
- 未改 `crates/`、`tools/`；只新增本文件。

## 8. 复跑脚本（可原样执行）

```bash
# §2 四族逐帧（开表）
python3 - <<'PY'
import json,glob
def le(d):
    m={}
    for p in glob.glob(d+'/emu-traces/*.frames.jsonl'):
        for l in open(p):
            o=json.loads(l); f=o.get('f')
            if f: m[f]=bytes.fromhex(o['w']['ens'])
    return m
def lr(d):
    m={}
    for l in open(d+'/rust.state.jsonl'):
        o=json.loads(l); f=o.get('f')
        if f: m[f]=bytes.fromhex(o['w']['iram'])[0x300:0x500]
    return m
e=le('/tmp/r212-on'); r=lr('/tmp/r212-on')
for f in (2142,2148,2150,2170):
    d=[(0x400+i,e[f][i],r[f][i]) for i in range(256) if e[f][i]!=r[f][i]]
    print(f,len(d),[(hex(a),b,c) for a,b,c in d[:6]])
PY
# 首 $0401 分叉
python3 - <<'PY'
import json,glob
def le(d):
    m={}
    for p in glob.glob(d+'/emu-traces/*.frames.jsonl'):
        for l in open(p):
            o=json.loads(l); f=o.get('f')
            if f: m[f]=bytes.fromhex(o['w']['ens'])
    return m
def lr(d):
    m={}
    for l in open(d+'/rust.state.jsonl'):
        o=json.loads(l); f=o.get('f')
        if f: m[f]=bytes.fromhex(o['w']['iram'])[0x300:0x500]
    return m
for tag in ('off','on'):
    e=le('/tmp/r212-'+tag); r=lr('/tmp/r212-'+tag)
    for f in sorted(set(e)&set(r)):
        if e[f][1]!=r[f][1]:
            print(tag,'first $0401',f,e[f][1],r[f][1]); break
PY
```
