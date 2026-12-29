# Undeclared 切片二落地：页 1 残余 H+G 198 B 的不透明 Owner 面（#168）

> 卡：#168（`tsk_01M8F3PT5RCJENH9H9ASCC`）。上游规格：`docs/spec/undeclared-slice2.md`（#155，303 行）。
> 写面：`crates/legacy-core/src/memmap/`、`data/status/nes_map.json`、本文件。

## §0 结论

页 1 残余两段按 `spare_face.rs` 的先例登记为**不透明 Owner 面**（语义 C 级，访问 A 级），
字段全部 `_todo_`，不猜语义：

| 段 | 地址 | 长度 | asm 访问 | 面 | 处置 |
|---|---|---:|---|---|---|
| H | `$0100-$0105` | 6 B | 唯一写= `ClearSamusStats ;07:C578` 的 16 B 清零循环；**无读点** | `Page1ResidualFace::_todo_0100` | 本次登记 Owner |
| G | `$0110-$01CF` | 192 B | **0 处显式访问** | `Page1ResidualFace::_todo_0110` | 本次登记 Owner |
| S | `$01D0-$01FF` | 48 B | `php/pha/jsr/rts` 隐式（6502 栈） | 不声明 | 按 #155 §5 / #97 继续留 Undeclared |

账本落点：**Owner 1724→1922（+198）、`owner_spans` 133→135（+2）、Undeclared 351→153（−198）、
Unmodeled 197 不变、face 2272 不变**。

卡面写的「351→105」是「H+G+S 三段 246 B 全落」的口径；S 段按规格暂缓，故本卡实际落点 **153**，
差额 48 B 就是 S（栈）。若切片一（#153 的零页 105 B）随后落地，会再降到 48。

## §1 改前基线（实读）

```console
$ python3 tools/nes_map_check.py --list
[INFO] 比对面 2272 B；Owner 1724 B / View 23 B（only 0）/ Unmodeled 197 B / Undeclared 351 B
[账本] $0091-$0092 (2 B): world/elevator.rs:425, world/update.rs:75, world/elevator.rs:159-160
[账本] $0097-$00FB (101 B): world/elevator.rs:425, world/update.rs:75, world/elevator.rs:159-160
[账本] $00FE-$0105 (8 B): world/room_load.rs:32, render/vram.rs:35, frame/memory.rs:198
[账本] $0110-$01FF (240 B): ui/hud.rs:47, frame/memory.rs:198
```

四态恒等式：1724 + 0(view-only) + 197 + 351 = 2272。

## §2 取证（A 级）

### §2.1 H 的唯一写：ClearSamusStats 清零窗口

```console
$ python3 - <<'PY'
d=open('rom/Metroid (USA).nes','rb').read()
off=16+7*0x4000+(0xC57C-0xC000)
print(d[off:off+3].hex(' '))
PY
99 00 01
```

`99 00 01` = `sta $0100,y`。asm 见 `prg7_engine.asm:1428-1439`（`ldy #$0F / lda #$00 /
@loop 07:C57C sta $0100,y / dey / bpl`）：y 从 `$0F` 递减，覆盖 `$0100-$010F` 16 B。
其中 `$0106-$010F` 已各有归属（Health、`StackPage` 的 `$0108-$010F`），故本面只认领
清零窗口的前 6 B（`$0100-$0105`）。**全 asm 对 `$0100-$0105` 没有其它访问**，不能证明是
6 个字段 ⇒ 语义 C 级。

### §2.2 G 的 0 处显式访问

```console
$ grep -rnE '\$01[1-9A-F][0-9A-F]\b' refs/m1disasm/SRC/*.asm | grep -v '\.word'
（空输出 = 0 命中）
```

只有 `jsr` 隐式压栈能触到页 1，而实测栈最深 `$01D7`（`undeclared-slice2.md` §2.2：10071 份
2272 B dump，最浅非零 `$01D7`，栈深 41 B），到不了 `$01CF` 以下 ⇒ G 无运行时内容。

### §2.3 Rust 侧现状

```console
$ grep -rnE '0x010[0-5]\b' crates/legacy-core/src --include=*.rs
crates/legacy-core/src/title/bridge.rs:680-683（ClearSamusStats 移植的清零循环）
```

G 无任何字面访问（`memmap/stack_page_face.rs` 只在测试里断言「`$0110` 不是本面」）。

## §3 落位实现

新文件 `crates/legacy-core/src/memmap/page1_residual_face.rs`（照 `spare_face.rs` 不透明面范式）：

```rust
pub const HEAD_BASE: u16 = 0x0100;
pub const HEAD_LEN: usize = 6;
pub const GAP_BASE: u16 = 0x0110;
pub const GAP_LEN: usize = 0x01D0 - 0x0110; // 192
pub const FACE_LEN: usize = HEAD_LEN + GAP_LEN; // 198

pub struct Page1ResidualFace {
    pub _todo_0100: [u8; HEAD_LEN], // C 级：清零窗口前半段，无独立读写者
    pub _todo_0110: [u8; GAP_LEN],  // C 级：页 1 空档，0 处显式访问
}
```

- 访问器：`contains` / `get_byte` / `set_byte` / `decode` / `encode`；`segment_of` 按两段分派，
  索引用 `addr - BASE`（不合并两段，避免假装连续）。
- `NesMapped::SPANS` 两条 `Owner`：`($0100,6)`、`($0110,192)`；`DISCRIMINATOR=None`。
- `project()` 只写这两段的 198 B，其它字节不动（有单测断言）。
- 注册：`memmap/mod.rs` 加 `pub mod page1_residual_face;`；`memmap/nesmap.rs`
  `entity_spans()` 长度 26→27，加 `("Page1Residual", Page1ResidualFace::SPANS)`；
  Owner 锚点 `(1373 + 23 + 48 + 52 + 4 + 198, 224)` = `(1698, 224)`。
- `stack_page_face.rs` 的模块文档与 `SPANS` 注释同步更新：段 B 的事实结论不变（零访问、
  零命名），只把账面处置从「留 Undeclared」改为「归 `Page1ResidualFace` 的不透明 Owner」，
  并写明 #168 的依据是 #155 复核 + `spare_face` 先例。

## §4 测试（7 条，全部在 `page1_residual_face.rs`）

| 测试 | 断言 |
|---|---|
| `face_geometry_matches_page1_boundaries` | `FACE_LEN==198`；H 止 `$0105`；G 止 `$01CF` |
| `spans_cover_two_segments_without_overlap` | 两条 span 都是 Owner、无重叠、覆盖恰 198 B |
| `byte_accessors_cover_exactly_the_two_segments` | 遍历 `$0000-$07FF`：`contains==get_byte.is_some()`，面内可写可读，面外拒写 |
| `each_segment_has_a_working_read_write_path` | H 首/尾字节、G 首/中/尾字节各写一次并 decode 复原；写 G 不溢出到 `$0106` |
| `neighbours_are_not_claimed` | `$00FF/$0106/$010F/$01D0/$01FF/$0200` 都不被认领 |
| `face_round_trip_is_byte_exact` | 4 个种子下 `decode→encode` 面内逐字节相等、面外不变 |
| `project_writes_only_this_face` | `project()` 只写这 198 B |

```console
$ cargo test -p legacy-core --lib page1_residual
test result: ok. 7 passed; 0 failed; 0 ignored; 0 measured; 1186 filtered out
$ cargo test -p legacy-core --lib memmap
test result: ok. 134 passed; 0 failed; 0 ignored; 0 measured; 1059 filtered out
$ cargo test --workspace
（各 crate 全 ok；`gates/cli.py check` 读到 rust_test_count = 1313）
```

## §5 账本前后（`--list` / `--write` 对照）

改后 `--list`（`--write` 之前）：

```console
[INFO] 比对面 2272 B；Owner 1922 B / View 23 B（only 0）/ Unmodeled 197 B / Undeclared 153 B
[未登记] $00FE-$00FF (2 B)、$01D0-$01FF (48 B)
```

`--write`：

```console
$ python3 tools/nes_map_check.py --write --reason "Undeclared 切片二 H+G（#168）：页 1 残余面 $0100-$0105(6B) + $0110-$01CF(192B) 登记为不透明 Owner（C 级语义，访问 A 级）；$01D0-$01FF 栈按 #155/#97 继续留 Undeclared"
[write] 账本已更新：Undeclared 351 → 153 B / Unmodeled 197 → 197 B
```

改后账本（`data/status/nes_map.json`）：

```console
owner [1698, 224] 合计 1922；owner_spans 135；undeclared 153；unmodeled 197；face 2272
undeclared 条目：$0091(2) $0097(101) $00FE(2) $01D0(48)
```

机械校验：`1922 + 0 + 197 + 153 = 2272`；`351 − 153 = 198 = 6 + 192`；
`135 − 133 = 2`（H、G 两段各一条 span）。

## §6 门禁

```console
$ python3 gates/cli.py check
SUMMARY: PASS=24 FAIL=0 SKIP=3 TOLERATED=1
CHECK: PASS（15.01s）
```

- `nes-map` PASS（上面的 153/1922 就是它的读数）。
- `no-raw-addr` 未新增豁免：本卡只新增 typed 声明与账本，没有新的裸地址读写。
- `ratchet:rust_test_count` 基线 1300 / 现值 1313 → **PENDING WARN（非红）**。按 #165 的
  PMO 裁定先例（(b)：基线手续留给 `data/status/baselines/` 在写面内的后续卡），本卡
  writeScope 只到 `data/status/nes_map.json`，故不改基线，在此如实标注。
- **L4**：本卡只改 memmap 声明层与账本，不动渲染/行为。干净树（HEAD `9582d117`）上
  `python3 tools/l4_diff_run.py run-all` 实跑（约 6 分钟，exit 0）：

  ```text
  用例 21 · 采集点格 172（分母=用例×采集点总数，含 blocked 0）
  match 171 · diff 1 · blocked 0 ｜ pass 171/172
  矩阵 head=9582d117d1d59890dc8738a47fbb1d1e9b8af4b3 dirty=None at=2026-11-27T18:43:26Z
  唯一 diff：case-mechanism-input-conflict f674 c674 84px/61440（早已定谳为背景面）
  ```

  ⇒ 与卡面的「L4 171/172」一致，未新增 diff 格。
  `gates/cli.py l4` 的 `handler_touchlist` 红项属 #165 的账本闭环（`0xCB96` 需补登记、
  `total_events` 81625≠81832），与本卡无关，已在 #165 findings §6 写明四步闭环。

## §7 风险与遗留（如实）

1. **G 整段登记 Owner 后不可轻易拆分**：`nes_map_check.py --write` 禁止既有 Owner span
   变形/挪位；将来若在 `$0110-$01CF` 内发现真实字段，需要单独的门禁裁定才能切开这条
   span。当前 G 零访问、零命名，短期不会再动。
2. **S（`$01D0-$01FF`）仍留 Undeclared**：Rust 没有 6502 栈模型，声明 Owner 会让
   `project()` 必须给出权威值而做不到；改判 `Unmodeled` 会被棘轮拒绝；`Ephemeral` 不计
   Owner，会破坏四态等式。升级条件写在 `undeclared-slice2.md` §5。
3. **切片一（#153，零页 105 B）未做**：不在本卡写面。它落地后 Undeclared 会 153→48。
4. **H 的 6 B 与 `$0106-$010F` 同属一个清零窗口**，本卡只认领前 6 B 是账面口径，不是
   「6 个字段」的语义声明。

## §8 复跑命令

```bash
cargo test -p legacy-core --lib page1_residual      # 7 passed
cargo test -p legacy-core --lib memmap              # 134 passed
python3 tools/nes_map_check.py --list             # Owner 1922 / Undeclared 153
python3 gates/cli.py check                        # PASS=24 FAIL=0 SKIP=3 TOLERATED=1
python3 -c "d=open('rom/Metroid (USA).nes','rb').read();print(d[16+7*0x4000+0x57C:16+7*0x4000+0x57F].hex(' '))"   # 99 00 01
grep -rnE '\$01[1-9A-F][0-9A-F]\b' refs/m1disasm/SRC/*.asm | grep -v '\.word' || echo 'G: 0 hits'
```

## §9 证据指针

- `docs/spec/undeclared-slice2.md` §0/§4（H+G 落位规格与账本预期）、§5（S 暂缓三理由）。
- `refs/m1disasm/SRC/prg7_engine.asm:1428-1439`（ClearSamusStats 清零循环）。
- ROM `07:C57C` = `99 00 01`（本次实读）。
- `crates/legacy-core/src/memmap/page1_residual_face.rs`（本卡新增）。
- `crates/legacy-core/src/memmap/spare_face.rs`（不透明 Owner 面先例）。
- `crates/legacy-core/src/memmap/stack_page_face.rs:8-27`（段 B 事实结论；本次口径更新）。
