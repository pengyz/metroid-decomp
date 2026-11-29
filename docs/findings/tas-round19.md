# TAS round19：以 emu 页停拍点为真值重生成 lag 表（#215，rev2 修正读数）

> 卡 #215。结论：**按卡面定义直接取 `$0400-$04FF` 平段帧做表，不优于现状**。
> 2400 帧上 `page[f]==page[f+1]` 有 720 个候选（30%），严格单帧平段 17 个；用 17 点原样
> 做表真实 replay 首分歧 **f923**（早于现状 f1904，且早于卡面下限 f1861）。本轮不替换
> 107 条表，交检测脚本 + 全部反证与可复现配方。
>
> **rev2 修正**：rev1 的 7 组读数是用生成器合成 cputrace 造表得到的（`--emit apply` 又叠了
> 一次偏移 ⇒ 编译进二进制的帧是列表 −1），所以对不上。rev2 改为**直接写 `LAG_FRAMES`**
> 重测，读数与 QA 复跑一致（17 点原样 = f923/1400）。

## 1. 概念分类
- **active lag**（真实掉帧）：体 + carry 超 24,680（`docs/spec/lag-decision-rule.md`）。
- **页面停拍**：`$0400-$04FF` 两帧全等——只说明这一页没有写，不等于世界没跑。
- 本卡要求把「页面停拍点」当**真值**；前 1,200 帧大半是 boot/title（无对象页写）。

## 2. 检测（`tools/detect_emu_stalls.py`）
数据源：`/tmp/r208-on/emu-traces/tas-lordtom-metroid-100p-2400.frames.jsonl`（覆盖 1..2400，
`w.ens`=`$0400-$04FF` 256B hex；全片 120540 无 emu 页 trace，不外推）。

```
$ python3 tools/detect_emu_stalls.py --frames-jsonl /tmp/r208-on/emu-traces
frames 1..2400 (2400)  mode=equal_pair  stops=720
$ python3 tools/detect_emu_stalls.py --frames-jsonl /tmp/r208-on/emu-traces --strict
frames 1..2400 (2400)  mode=strict_flat  stops=17
[27,482,672,686,947,1137,1309,1571,1574,1860,1902,1928,1985,2138,2166,2346,2348]
```

## 3. 重生成实验（真实 replay，`--allow-rust-missing`，2400；rev2 数据）
所有表都**直接改** `crates/game-core/src/frame/lag_oracle_table.rs` 的 `LAG_FRAMES`，
sidecar 的 `lag_frames` 与之一致（否则 `--lag-oracle` 的校验会 exit 2）。

| 表 | 首分歧 | 分歧帧 | 比较帧 |
|---|---|---|---|
| 现有 107 条（对照） | f1904 `$0431` 4B | 493 | 2366 |
| **严格 17 点原样** | **f923 `$0405` 6B** | **1400** | 2375 |
| 17 点 +1 | f467 `$0405` 5B | 1923 | 2375 |
| 17 点去噪声(686/1985) | f1576 `$0410` 4B | 819 | 2366 |
| 17 点去噪声再删 27 | f1576 `$0410` 4B | 819 | 2366 |
| 仅 ≥1571 的严格点 | f1576 `$0410` 4B | 821 | 2368 |
| 现有 −1 全局 | f1860 `$0401` 8B | 494 | 2366 |
| 现有 −2 / −3 / −4 全局 | f482 / f481 / f480 | 1836 / 1909 / 1910 | 2375 |

说明：
- **17 点原样（卡面字面）→ f923**，早于现状且早于 f1861 ⇒ 卡面③未达（不是「更接近」，是更差）。
- **+1 → f467**：f467 起对象页全 0，是 boot 相位机被表帧重复垫帧的特征；这条只对 +1 变体成立，
  rev1 把它写成「17 点原样」的原因是生成器偏移（见文首修正）。
- 全局 −1 → f1860（比现状早 44 帧）；−2 及更负 → 482/481/480。

## 4. 判定与边界
- 卡面②「替换现有 107 条」**未执行**：按 §3，任何一条按字面生成的门都比现状差；替换会使窗口回归变差。
- 卡面③「离开 f1904 且不早于 f1861」**未达**：字面表首分歧 f923。
- 结论收紧为：**按卡面定义直接取平段帧做表不优于现状**。更强断言（「单页停拍不携带 lag 信息」）
  需要整 RAM 证据（现在 emu 只 watch 了 `$0400-$04FF`），本卡不写死。
- 下一步若要真值：①整 RAM 逐帧快照；②`world-active ∧ 无写页` 双条件；③逐点标定门帧 δ
  （全局偏移已被 #213 与本卡 §3 否定）。

## 5. 单命令可复现配方（17 点原样 → f923）
```bash
# 0) 基线
git checkout 4eaf55bb --
# 1) 直接写 17 点到 LAG_FRAMES（不进生成器，避免叠偏移）
python3 - <<'PY'
import re
p='crates/game-core/src/frame/lag_oracle_table.rs'
frames=[27,482,672,686,947,1137,1309,1571,1574,1860,1902,1928,1985,2138,2166,2346,2348]
s=open(p).read()
body='\n'.join('    %d,'%f for f in frames)
s=re.sub(r'(pub\(crate\) const LAG_FRAMES: &\[u32\] = &\[\n)(.*?)(\n\];)', lambda m:m.group(1)+body+m.group(3), s, count=1, flags=re.S)
open(p,'w').write(s)
PY
# 2) sidecar：lag_frames 与上一步同一列表，movie_sha256=输入影片 sha256，trace_sha256=任意 64 hex
python3 - <<'PY'
import json,hashlib
frames=[27,482,672,686,947,1137,1309,1571,1574,1860,1902,1928,1985,2138,2166,2346,2348]
json.dump({"movie":"movies/lordtom-metroid-100p.inputlog",
 "movie_sha256":hashlib.sha256(open('movies/lordtom-metroid-100p.inputlog','rb').read()).hexdigest(),
 "trace_sha256":"0"*64,"lag_frames":frames},open('/tmp/exact17.json','w'),indent=1)
PY
# 3) 构建 + 复跑
cargo build -q -p game-core --bin rust_screenshot
python3 tools/tas_replay_diff.py replay --inputlog movies/lordtom-metroid-100p.inputlog \
  --frames 2400 --out /tmp/r215b-exact17 --lag-oracle /tmp/exact17.json \
  --allow-rust-missing --timeout 900
# 读数：diverge 1400/2400（比较 2375），首分歧
# {"frame":923,"field":"$0405","offset":5,"emu":0,"rust":64,"diff_bytes":6}
# 报告：/tmp/r215b-exact17/report.json（我这边 2026-11-30 02:2x 跑出）
```
另：libr 恢复 `git checkout -- crates/game-core/src/frame/lag_oracle_table.rs` 后
`cargo test -p game-core --lib` = 1230 passed（本卡未改判定语义）。

## 6. 证据清单
- `tools/detect_emu_stalls.py`；复跑命令见 §5；对照产物在 `/tmp/r215b-*`。
- rev1 读数（生成器造表）已作废，用 §3 rev2 表替换。
