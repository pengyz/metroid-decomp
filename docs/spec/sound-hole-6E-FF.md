# `$068E-$06FF` 声音族尾洞盘点（114 B，不是 118 B）

> 交付：#428。写面只本文件；`analysis/verify/428/` 是只读产物；`crates/` 零改动。
> 结论：在 Metroid (USA, NTSC) 的 ROM 执行与整片 120540 帧录放里，`$068E-$06FF` 是**未使用的零页洞**。没有 ROM 标签、没有生产读写、没有运行期写点。它不属于声音引擎，也不该为了“填满”而拆成 typed 字段。

## 0. 结论与数字

| 项 | 结果 | 级别 |
|---|---|---|
| 范围长度 | `$06FF-$068E+1 = 0x72 = 114 B`（卡面“118 B”多算 4 B） | A（算术 + 地址表） |
| ROM 标签落在本段 | **0**（`.enum $0600` 的最后一个标签 `MusicContFlags=$068D`，随后 `.ende`；下一个 `.enum $0700`） | A |
| ROM 里对本段的直接 `$06xx` 引用 | **0**（`refs/m1disasm/SRC/*.asm` grep） | A |
| Rust 生产代码逐字节访问 | **0 读 / 0 写 / 0 文件** | A（扫描口径见 §1） |
| Rust 里仅有的本段常量 | `spare_face.rs:30/32` 的 `TODO_068E_BASE/LEN`（**声明边界**，无消费者）；`sound_ram_face.rs:29 FACE_END=0x068E`（**排他边界**，不是访问） | A |
| FCEUX 整片 120540 帧 | 58 个字节只在 **f1–f3** 为 `0xFF`（上电未初始化）；其余 56 字节从未非零；**f4–f120540 全段 0** | A |
| Rust 整片 120347 行 state | 本段 **0 个非零 cell** | A |
| 结论 | 本段是**未使用洞**，没有声音/标题/密码语义；保持 `Unmodeled`，不建独立 owner | A（USA/NTSC）/ C（其他变体） |

## 1. 口径与命令

### 1.1 逐字节读写计数（生产 vs 测试、读/写、取地址）

扫描 `crates/**/*.rs`，只认 `0x06xx` 形式的**完整地址字面量**（前后不得再接十六进制位，避免把 `0x6AF4` 误读成 `$06AF`）；`read_ram/write_ram`、`write_io`、`read_wram/write_wram` 的地址参数与 `push((0x06xx,..))` 都计入，常量定义/边界断言/`spare_face` 的 `TODO_068E` 单列。

```sh
python3 analysis/verify/428/hole_scan.py > analysis/verify/428/summary.json
python3 - <<'PY'
import json; o=json.load(open('analysis/verify/428/summary.json'))
print(o['len'], len(o['rust_literals']), len(o['rust_prod_access']))
print(o['fceux']['nonzero_bytes'], o['fceux']['nonzero_cells'], o['fceux']['nonzero_cells_after_f4'])
PY
```

输出：`114 7 2`；`7` 个字面量中 2 个是 `spare_face` 定义、3 个是同一文件的端点断言、1 个 `sound_ram_face FACE_END`、1 个 `extract.rs` 的 bank 测试常量（`0xC6E0` 的尾数，不是零页访问）。**生产逐字节访问 = 0**。

逐字节表在 `analysis/verify/428/bytes.csv`（114 行；每行 `addr,prod_read,prod_write,fceux_nonzero_frames,first,last,account`）。58 行 `power_on_only`，56 行 `never_nonzero`。

### 1.2 ROM 标签

```sh
grep -n '^\.enum \$0600\|^\.ende\|^\.enum \$0700' refs/m1disasm/SRC/constants_ram.asm
# 999: .enum $0600
# 1165: .ende
# 1169: .enum $0700
grep -nE '\$068[E-F]|\$069[0-9A-Fa-f]|\$06[ABCDEF][0-9A-Fa-f]' refs/m1disasm/SRC/*.asm
# （无输出）
```

`.enum $0600` 内最后一个符号 `MusicContFlags=$068D`（`constants_ram.asm:1163`），之后直接 `.ende`。因此 `$068E-$06FF` 在 ROM 侧**没有名字、没有标签、没有指令直接引用**。

### 1.3 运行期证据

- FCEUX 全片 `analysis/verify/315/full/rams120540.bin`（120540×2048，sha `4270e29f4bff8c9d0e82d5fb1cdc50955b680dbefe9b3f9f4d3275b51bba579f`）：本段 58 字节只在 `f1/f2/f3` 是 `0xFF`；`f4` 起全 0；`nonzero_cells_after_f4=0`。
- Rust 全片 `/tmp/r366/rust.state.jsonl`（120347 行，`w.iram` 为 `$0100-$07FF`）：本段 0 非零 cell。
- 因此不是“有人写但没读”：整片都没有任何写点。上电 `0xFF` 是 FCEUX 电源初值面，不是 ROM 写入；Rust 侧同一时段为 0（初始值差已在 #326 记）。

## 2. 为什么不是声音族的一段

声音族的 ROM `.enum $0600` 在 `MusicContFlags=$068D` 结束；`$0685 MusicInitFlags` 才是最后一个命名旗标，`$0686 ScrewAttack0686`、`$0687 SpareMem0687`、`$0688-$068D` 是 cont flags。`SoundRamFace` 的 140 B 恰好是 `$0600-$068D`（`sound_ram_face.rs:29 FACE_END=0x068E`），边界正确。

> 代码注释有两处把 `MusicInitFlags` 写成 `$0692`：`crates/legacy-core/src/frame/memory.rs:647`（“`MusicInitFlags`（`$0692`）”）与 `crates/legacy-core/src/enemy/mother_brain.rs:245`。ROM 的唯一标签是 `constants_ram.asm:1151 MusicInitFlags db ;$0685`；`$0692` 在本段内**没有标签、没有写点**。这是注释笔误，不是本段有语义；应由后续代码注释清理卡改，本卡不动 `crates/`。

`$0683/$0684` 之所以有独立 owner，是因为 ROM 有 `SFXTriInitFlags/SFXMultiInitFlags` 标签、位语义和 `SoundInitFlags` typed 面；本段没有标签、没有位语义、没有消费者，**不应复制那种 owner 拆分**。

## 3. typed 段建议

整段只有一个段，不建议逐字节建字段：

| 段 | 地址 | 长度 | 所属域 | 建议字段名 | 读写角色 |
|---|---|---|---|---|---|
| S0 | `$068E-$06FF` | 114 B | `Unmodeled`（非声音） | `unused_068e` / 保持 `TODO_068E` | 无读者、无写者；仅边界占位 |

- 机器可读建议：把 `spare_face::TODO_068E` 的置信度从 C 升为 **A（USA/NTSC 全片零写）**，owner 仍为 `Unmodeled`；不新增 owner crate、不新增 per-byte 字段。
- 如果未来要“Memory 退役”把它标成已覆盖，正确动作是**登记为 unused segment**，不是给它编声音字段名。
- 需要 typed 的边界只在两侧：`SoundRamFace` 的 `FACE_END`（排他）与下一个 `$0700` 面；中间这段保持原样。

## 4. 迁移影响 / 对拍面

- 本段不承载状态，typed 化没有行为可迁移；改动只能是注释/账本置信度。
- 对拍面不受影响：TAS 判等面 `$0400-$04FF`（不含本段）；L4 是截图；声音事件锚也不经过本段。
- 若未来某卡把 `SoundRamFace` 扩到 `$06FF`，会误把本段纳入声音 owner；应以本卡的 114 B 零写证据拒绝。

## 5. 假设与边界

- **C 级（未证实）**：其他 ROM 变体（PAL/FDS/MZM/CNS）是否用这段；本卡只证 USA/NTSC。
- **C 级**：FCEUX 上电 `FF` 的具体填充策略不是 ROM 行为；本文只把它当“非写入”排除。
- 不声称“物理上永远不可能被写”：这里证的是**本 ROM + 本影片 120540 帧的 ROM 执行/录放**没有写点；A 级范围按此限定。
- 不修改 `crates/`；`docs/spec/sound-flag-face.md`（#423）继续只管 `$0600-$068D`。

## 6. 复跑

```sh
cd /home/peng/workspace/metroid-decomp
python3 analysis/verify/428/hole_scan.py > analysis/verify/428/summary.json
sha256sum analysis/verify/428/summary.json analysis/verify/428/bytes.csv
# summary eddc1629e26c0b1a78790b9dc7c7f65bbb0205112aa4de576ccb8edfa3f9744b
# bytes   e81ddb9be145a32f9abd2dc900ee06f52253be684d4ae11eb869bea6ca04f414
gates/cli.py check
```

## 7. 证据索引

| 文件 | 内容 | sha256 |
|---|---|---|
| `analysis/verify/428/hole_scan.py` | 字面量/ROM 标签/FCEUX+Rust 零值扫描 | 见 §6 执行 |
| `analysis/verify/428/summary.json` | 计数与 per-byte 非零帧 | `eddc1629…744b` |
| `analysis/verify/428/bytes.csv` | 114 行逐字节表 | `e81ddb9b…f414` |
| `analysis/verify/315/full/rams120540.bin` | FCEUX 全片 RAM | `4270e29f…579f` |
| `/tmp/r366/rust.state.jsonl` | Rust 全片 state（120347 行） | 本卡只读 |
| `refs/m1disasm/SRC/constants_ram.asm:998-1160` | `.enum $0600` 到 `.ende`（无本段标签） | 只读 |
