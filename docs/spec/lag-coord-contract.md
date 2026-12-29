# lag 坐标契约：hf / compare / apply 三值换算（#214）

> 状态：**契约提案，待落地**。#213 负责把本契约写进生成器；本卡只定义与验证，不改 `tools/`、`crates/`。
> 数据源：`analysis/traces/lag206-full.cputrace.log`（sha256 `2021404837c3bf…`）、
> `analysis/traces/case-phase195.cputrace.log`（sha256 `8826318161548…`）、
> `movies/lordtom-metroid-100p.inputlog`（sha256 `094de4afdc1e…`）。
> 表：`tools/lag_oracle/lag-frames-full-gameplay.json`（当前工作树 #213 在改，`apply_offset=-2`；已提交版为 `-1`）。

## 0. 结论

坐标不是三个独立偏移量，而是同一条锚链上的三个投影：

| 名字 | 定义 | 公式（当前 harness） | 可否直接从 ROM/trace 观测 |
|---|---|---|---|
| `hf` | `tools/scenario_capture.lua` 的局部帧计数（`frame`，从 0 开始，循环尾自增） | 原始 | 是，cputrace 行自带 |
| `tick` / `lag_frames_d` | D 集坐标（Rust 侧「这一帧该被跳过」的语义帧号） | `tick = hf + 1` | 半可观测：需 `C0D3==0 && C0C9>0` 判据（#203） |
| `compare` | 本 harness 下与 cputrace `hf` 对齐的**比较帧**（`f` 列/回放报告帧号） | `compare = hf − 1` | **需标定**：两条 Rust 腿开/关表对照（A），不能只看页面 |
| `apply` | 写进 Rust oracle 表的帧号（`FrameEngine.frame_index` 命中即跳过主循环体） | `apply = compare = hf − 1 = tick − 2` | 由契约导出，落地后可由首分歧验证 |
| `f` | Mesen `emu.getState().frameCount`（回调时读） | **不参与换算** | 可观测但漂移，见 §2 |

一句话：**判据用 `hf`；D 集用 `tick=hf+1`；引擎表用 `apply=hf−1`；Mesen `f` 只作日志，不能拿来做偏移。**

## 1. 五值在各环节的含义

### 1.1 采集端

`tools/scenario_capture.lua`：

- `frame` 是 harness 局部帧，初始 0（`:71`），每轮末尾 `frame = frame + 1`（`:1012`）；
- cputrace 回调里 `hf=frame`、`f=st.frameCount`（`:386-390`）；
- exec 回调地址是 `InstructionProgress.LastMemOperation`，**不是指令 PC**（`:370-375`）；本契约只用它作「这帧有没有执行到 `C0D3`/`C0C9`」的存在性判据。

因此 `hf` 是稳定锚，`f` 是模拟器侧计数，两者差值会因 lag/暂停/复位变化。

### 1.2 回放/比较端

- inputlog 第 `f` 行 = Rust 帧 `f` 消费的输入（`tools/tas_replay_diff.py:639-643`）；
- emu 的 `Joy1Status[f]` 采的是**应用前**输入，等价 inputlog 第 `f−1` 行（同文件 `:275` 注释）；
- Rust 的 `frame_index` 在 tick 开头 `+1`，随后才查 oracle 表（`crates/legacy-core/src/frame/engine.rs:138-141`）⇒ 表里的 `T` 命中 Rust 帧 `T`。

由此，`apply` 必须与 Rust 帧号/ inputlog 行号同锚；`compare=hf−1` 才使 `apply` 落在正确行。

### 1.3 两个环境的 `f` 偏移不同且会漂移

| 点 | lag206-full `hf` / `f` / `f−hf` | case-phase195 `hf` / `f` / `f−hf` |
|---|---|---|
| boot 首条 | 1 / 13 / **12** | 1 / 8 / **7**（同 hf 还有一条 f=13） |
| 1860 组 | 1860 / 1875 / 15 | 1860 / 1875 / 15 |
| 1904 组 | 1904 / 1919 / 15 | 1904 / 1919 / 15 |
| 1928 组 | 1928 / 1943 / 15 | 1928 / 1943 / 15 |

boot 的 12→15 正对应三次 boot lag（3/7/14）各让 Mesen 多走一帧；到 f22452 之后 `f−hf` 又跳到 25、28…（见日志）。⇒ **任何 `apply = f − 常数` 的写法都会在 lag 后被推翻**。

## 2. 三点验证（1861 / 1905 / 1929）

判据：`hf = tick−1`，组内 `C0D3` 次数 0、`C0C9` 次数 1。两条 trace 在三个点上的结构完全相同：

| tick | hf | hf 组 `f` | C0D3(hf−1) | C0D3(hf) | C0D3(hf+1) | C0C9(hf) | `f−hf` |
|---|---|---|---|---|---|---|---|
| 1861 | 1860 | 1875 | 1（hf1859，C0C9=0） | **0** | 1（恢复） | 1 | 15 |
| 1905 | 1904 | 1919 | 0 或无组（hf1903） | **0** | 1（恢复） | 1 | 15 |
| 1929 | 1928 | 1943 | 1（hf1927，C0C9=0） | **0** | 1（恢复） | 1 | 15 |

- `lag206-full` 的 hf1903 组**完全没有 cputrace 行**；`case-phase195` 的 hf1903 只有 `C0D9/C113`、没有 `C0C3/C0C9`。⇒ 规则**不得要求 `hf−1` 组存在**。
- 三个点的 hf 组都只有一条 `C0C9`，`hf+1` 都恢复 `C0D3=1`；这是「body 跨帧完成、下一帧重新起 body」的形态。
### 2.1 三点同构的两跑实测（A，本卡新增）

用 #212 的同 schedule 开/关表两跑（`/tmp/r212-on/rust.state.jsonl`、`/tmp/r212-off/rust.state.jsonl`，sha `25f2cfdb…` / `86c9a016…`，2400 帧）逐帧比 `$0400-$04FF`，定义 **lag 偏移 d(k)** = 满足 `tab[k] == notab[k−d]` 的 d：

| 区间 | d(k) | 说明 |
|---|---|---|
| 1855–1860 | 0 | 表条目 1860 之前，两跑同帧 |
| 1861–1901 | 1 | 条目 1860 生效，**偏移在 1861 增 1** |
| 1902–1903 | 无可比值 | 条目 1904 前后跨双帧边界 |
| 1904 | 1 | 1904 状态仍与 notab1903 同（上一层偏移） |
| 1905–1928 | 2 | 条目 1904 生效，**偏移在 1905 再增 1** |
| 1929 起 | 3 | 条目 1928 生效，**偏移在 1929 再增 1** |

⇒ 三个点的表条目都是 `apply = hf − 1`（1860/1904/1928），而**可观测的停拍/偏移增加点**是 `hf+1`（1861/1905/1929）。这正是 §3 的 `tick=hf+1`；`apply` 与 `tick` 相差 2，不是 0。

**页面相等不是停拍位置**：f1860=f1861、f1902=f1903、f1928=f1929 是状态采样的双帧边界，位置随相位移动；停拍应看「两跑偏移 d(k) 在哪一帧递增」。1905 点的 f1902=f1903 是条目生效前的边界，不是停拍；真正的停拍是 d 在 f1905 从 1 变 2。

因此：**三点同构成立，但同构的是「条目→偏移增加」的关系，不是「页面相等对与 hf 的相对位置」**。`apply=hf−1` 的分级要分开：

- **1861：A**（间接 A——#208 开表首分歧是 f1904，说明 f1861–f1903 全等，含 1861）；
- **1905：A**（#210 同点开关表：tab1904==notab1903，且 emu1904≠tab1904）；
- **1929：B**（未观测：开表首分歧在1904，1929之前已分叉，没有 tab1929 vs emu1929 的锚；d(k) 只说明表又加一次偏移，不能说明与 emu 对齐）。要等首分歧被推到 f1928 之后才能升 A。

§2.1 的 d(k) 是 tab vs notab，只能证明「条目各引入一次偏移」，不能证明「停对了」；真正判据是 tab vs emu 同帧相等。

## 3. 可执行判定

```python
# 输入：trace 解析出的 groups[hf] = {"C0D3": n, "C0C9": m, "f": [...]}
def lag_rows(groups, boot_end_tick):
    out = []
    for hf, g in groups.items():
        if g["C0D3"] != 0:
            continue                      # 本帧 world 起了，不是停拍
        if g["C0C9"] == 0:
            continue                      # 没有 body 收尾：boot/未初始化窗，不是整帧停拍
        if groups.get(hf + 1, {}).get("C0D3", 0) == 0:
            continue                      # 下一帧没有恢复 body：这是跨多帧 span，不是已完成停拍
        if hf + 1 < boot_end_tick:
            continue                      # boot 段不写 apply 表（#205/#207）
        out.append({
            "hf": hf,
            "tick": hf + 1,               # D 集坐标
            "compare": hf - 1,            # 比较帧
            "apply": hf - 1,              # 引擎表坐标 = compare
            "inputlog_row": hf - 1,       # Rust 帧行
        })
    return sorted(out, key=lambda r: r["hf"])
```

字段落盘建议（与现有 sidecar 兼容）：`lag_frames_d` 存 `tick`、`lag_apply_frames` 存 `apply`、`apply_offset=-2`（相对 tick）；另存 `compare_offset_from_hf=-1` 与 `tick_offset_from_hf=+1`，避免下游自己加常数。

**偏移是累计的**：每个表条目在 `apply+1` 让 Rust 相对 emu 多落后一帧，后一个条目的效果建立在前一个之上（§2.1 的 d=0→1→2→3）。所以不能用「本帧页面是否相等」判单个条目，必须看 d(k) 的阶跃。

### 3.1 反例：出现这些现象就说明契约用错

1. **用了 `f`**：`f−hf` 在 boot=12、lag 后=15、f22452 后=25；拿任一个当常数都会错。
2. **用了 `tick−1` 作 apply**：这就是 #210 的 off-by-one，f1904 会多跳一帧（A）。
3. **要求 `hf−1` 组存在**：hf1903 在 lag206 里完全缺组，规则会漏掉1905。
4. **用页面相等位置反推 compare**：1860 点的页面相等在 f1860=f1861，1904 点在 f1902=f1903，1928 点在 f1928=f1929；但这三点是采样双帧边界，位置随相位移动。判停拍要看两跑偏移 d(k) 的阶跃（§2.1），不要用页面相等对。
5. **把 boot 行灌进 gameplay 表**：boot 3/7/14 在 emu 是 body 续帧，Rust 侧这三帧并不在等 NMI（#207：`RustSkip {2,5,21–27}` 与 `emuLag {3,7,14,28}` 交集空）。灌进去会提前停 Rust。

## 4. boot 与 gameplay 必须分开

判据相同（`C0D3==0 && C0C9>0`），但坐标用途不同：

| 段 | hf 例 | tick | compare | 能否进 apply 表 |
|---|---|---|---|---|
| boot | 2 / 6 / 13 | 3 / 7 / 14 | 1 / 5 / 12 | **不能**（#207：不是 Rust 的跳过帧） |
| gameplay | 1860 / 1904 / 1928 | 1861 / 1905 / 1929 | 1859 / 1903 / 1927 | 可以，按 §3 规则 |

- 当前影片的 boot 边界是 `tick<21`（GameMode 首次为 0 在 f21；#207 §1/§4）。**这是本 trace 的锚，不是跨 trace 常量**：换影片/换起点必须从 `case-*.frames.jsonl` 的 `GameMode` 重新取边界。
- #205 的 boot 分类表可以保留（boot/gameplay 帧集合不同），但 `apply` 只允许 gameplay 段；boot 段即使满足判据也不能写进引擎表。

## 5. 对 #213 的预测与否证

若 #213 按 `apply=hf−1`（`apply_offset=-2`）重生成表，2400 开表预期：

- **P1**：f1904 与 emu 全等（当前表在这一帧多跳；#210 已用两跑证过）。
- **P2**：f1905–f1926 无新分歧；1929 条目应落在 **f1927**（`1929−2`），不是 f1928。
- **P3**：首分歧离开 f1904，后移到 **≥f1928**，且不再是 `$0431`；若 #212 的 M1 四族确由 1904 多跳级联，f2142/f2148/f2150/f2170 的 `$0401`/X 3C vs 3D 应同时消失。
- **否证**：f1904 仍差 ⇒ 表未按新坐标生成/引擎未读；f1905–f1926 出现差异 ⇒ 另有条目错位；首分歧仍 `$0431` ⇒ 除坐标外还有 `$0431` 自身路径；f1927 出现差而 f1928 相等 ⇒ 应用坐标应取 `tick−1` 而非 `tick−2`，契约需原地更正。
- 这三条都与 §2 的锚一致；#213 复跑后本卡的 A/B 标注应随之更新（1905 点已 A，1861/1929 可借 2400 结果升 A）。

## 6. 边界

- 本卡不改 `tools/`、`crates/`；只写本文件。
- `compare=apply=hf−1` 的 A 级证据为 1861（间接，#208）与 1905（#210 两跑）；1929 仍是 B（无 emu 锚，见 §2.1）。
- boot 边界 `tick<21` 只对当前影片成立，跨 trace 必须重取 GameMode。
- 未使用 `f` 做任何换算；§1.3 的漂移表就是反证。
- `lag_frames_full_gameplay.json` 当前工作树被 #213 修改（`apply_offset=-2`），本卡引用其值只作现状，不作为已验收结论。
