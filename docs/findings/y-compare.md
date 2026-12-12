# Y 对照工具（#549，2026-12-12）

`tools/y_compare.py`：一条命令输出 Samus 与最多 6 个敌人的 Y（Rust vs emu 并排）
+ 差值列，CSV 与可读表两种。

数据源只用现有产物，不新造采集：

- emu：Mesen 场景 trace `.frames.jsonl`（逐帧 `w` 命名 watch，如 `SamusY`/`ElevY`）；
  缺该 watch ⇒ 该格 `n/a`。
- Rust：`rust_screenshot --state-out` 的 `rust.state.jsonl`；`w.iram` 覆盖 `$0100-$07FF`，
  **索引 = addr - 0x100**（一字节一址，不是 ×2）。Samus Y=`$030D`；敌人 i（0–5）
  Y=`$0400 + 16*i + 0x0D`。

退出码：`0` 全等；`3` 有差异；`2` 输入缺失/参数错。

## 用法

```bash
python3 tools/y_compare.py \
  --emu-frames <cases/*.frames.jsonl> \
  --rust-state <rust.state.jsonl> \
  --start 1200 --end 1220 --enemies 2 --csv /tmp/y.csv
```

## 实跑样例（#546 竖滚窗）

输入：`analysis/traces/.archive/case-elev-norfair-transition-20261212-160005/case-elev-norfair-transition.frames.jsonl`
+ `/tmp/r546/rust.state.jsonl`，窗口 `1200..1220`，`--enemies 2`。

```
Y 对照 [1200..1220] ... 差异格=9 缺字段格=48
frm | Samus(emu/rust/Δ) | Enemy0(emu/rust/Δ) | Enemy1(emu/rust/Δ)
 1200 | 109/109/0 | n/a/0/n/a | n/a/0/n/a
 1205 | 112/112/0 | n/a/0/n/a | n/a/0/n/a
 1206 | 112/n/a/n/a | n/a/n/a/n/a | n/a/n/a/n/a   ← Rust 无该帧状态行
 1212 | 114/112/-2 | n/a/0/n/a | n/a/0/n/a
 1213 | 115/112/-3 | n/a/0/n/a | n/a/0/n/a
 1220 | 122/119/-3 | n/a/0/n/a | n/a/0/n/a
```

- 该 emu trace 未 watch 敌 Y ⇒ Enemy 列显式 `n/a`（不猜、不补 0）。
- `1206–1211` Rust 无状态行（spin 出口采样缝），按 `n/a` 计入缺字段格。
- 首分歧 `f1212`、差值 `-2`，与 `docs/findings/vertical-scroll-y-offset.md` 一致。

## 单测

`tools/tests/test_y_compare.py`（6 条）：全等 0 / 有差异 3 / 输入缺失 2 / 缺 watch 显式 n/a /
iram 索引口径 / `--enemies` 越界 2。
