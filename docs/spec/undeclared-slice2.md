# Undeclared 切片二：页 1 残余 3 段（`$0100-$0105` / `$0110-$01CF` / `$01D0-$01FF`）

> 任务：#155。写面仅本文件；`crates/` 与 `data/status/` 零改动。
> 结论先行，每条数字都带复跑命令；C 级只用于「不透明保留」与「暂缓」，不当语义用。

## §0 结论

| 段 | 地址 | 长度 | 本片处置 | 证据级 | 按位归属 |
|---|---|---:|---|---|---|
| H：页 1 头 | `$0100-$0105` | 6 B | **不透明 Owner 面**（`_todo_0100`，不造语义） | 访问 A / 语义 C | `Page1ResidualFace` |
| G：空档 | `$0110-$01CF` | 192 B | **不透明 Owner 面**（`_todo_0110`） | 访问 A / 语义 C | `Page1ResidualFace` |
| S：6502 栈 | `$01D0-$01FF` | 48 B | **暂缓，继续留 Undeclared** | 语义 A / 落位 E | 不声明 |

- 本片**分析** 3 段共 **246 B**，**迁移** 2 段 **198 B**（H+G），**暂缓** 1 段 48 B（S）。
- 迁移后（只落本片）：Owner `[1500,224]` → `[1698,224]`（总 1724→**1922**）、owner_spans 133→**135**（+2）、Undeclared 351→**153**、Unmodeled 197 不变、face_total 2272。
- 若切片一（#153，105 B）先落地：Owner 总 **2027**、spans **146**、Undeclared **48**（只剩栈）。
- 与卡面「3–5 段」核对：切片一已占 105 B 后，剩余集合**恰好 3 段**（246 B）；不是另有 3–5 段新字节。卡面「typed 落位」在本片只对 H/G 成立，S 按 #86/#97 的 E 级裁定暂缓，理由见 §5。

## §1 现状实读（不沿用卡面数字）

```bash
python3 - <<'PY'
import json
d=json.load(open('data/status/nes_map.json'))
print('face',d['face_total'],'owner',d['owner_bytes'],sum(d['owner_bytes']),
      'spans',len(d['owner_spans']),'view',d['view_bytes'],'view_only',d['view_only_bytes'],
      'unmodeled',d['unmodeled_total'],'undeclared',d['undeclared_total'])
for s in d['undeclared']: print(s['start'],s['len'])
PY
```

实测（2026-11-27，工作树含其它卡未提交文件，但账本未变）：

```text
face 2272 owner [1500, 224] 1724 spans 133 view 23 view_only 0 unmodeled 197 undeclared 351
145 2
151 101
254 8
272 240
```

四段转成地址：`$0091-$0092`(2)、`$0097-$00FB`(101)、`$00FE-$0105`(8)、`$0110-$01FF`(240)。

切片一（#153 规格，尚未落库）覆盖 105 B：`$0091-$0092`、`$0097-$00FB`、`$00FE-$00FF`。扣除后本片可做的剩 **3 段 246 B**：

| 段 | 起止 | 长度 | 当前归属 |
|---|---|---:|---|
| H | `$0100-$0105` | 6 B | `$00FE-$0105` 账本段的后半，Undeclared |
| G | `$0110-$01CF` | 192 B | `$0110-$01FF` 账本段的前半，Undeclared |
| S | `$01D0-$01FF` | 48 B | 同上账本段的后半，Undeclared |

## §2 取证口径

### §2.1 ROM 访问点

段 H/G 的显式访问极少，直接给 **ROM 字节 + asm 行**，不经过 listing 的「源码行↔PC」：

```bash
# H 的唯一写：ClearSamusStats 的清零循环
grep -n -A 10 '^ClearSamusStats' refs/m1disasm/SRC/prg7_engine.asm
python3 - <<'PY'
d=open('rom/Metroid (USA).nes','rb').read()
off=16+7*0x4000+(0xC57C-0xC000)
print(d[off:off+3].hex(' '))   # 期望 99 00 01 = sta $0100,y
PY
```

```bash
# G 的显式访问：0 处
grep -rnE '\$01[1-9A-F][0-9A-F]\b' refs/m1disasm/SRC/*.asm | grep -v '\.word'
# 输出为空即 0 处；`$01xx` 只在 .word 数据里出现（非 RAM 访问），命令已排除
```

### §2.2 运行时 trace

对 `analysis/traces/*.ram.hex` 逐个按字节检查（dump 为 `$0000-$07FF`，2272 B 格式尾部另附 `$6AF4-$6BD3` 额外面，不影响页 1）：

```bash
python3 - <<'PY'
import glob,collections
rng={'H':(0x100,0x106),'G':(0x110,0x1d0),'S':(0x1d0,0x200)}
tot=collections.Counter(); nz=collections.Counter(); mind=0x200
per=collections.Counter()
for f in glob.glob('analysis/traces/*.ram.hex'):
    s=open(f).read().strip()
    if len(s)<4096: continue
    b=bytes.fromhex(s); L=len(b); tot[L]+=1
    for n,(a,z) in rng.items():
        if any(b[a:z]): nz[(L,n)]+=1
    if L==2272:
        for i in range(0x1d0,0x200):
            if b[i]:
                per[i]+=1; mind=min(mind,i)
print('all',sum(tot.values()),'by len',dict(tot))
print('nonzero',dict(nz))
print('stack min nonzero',hex(mind),'files at min',per[mind],'modern dumps',tot[2272])
PY
```

实测输出：

```text
all 11111 by len {2048: 225, 2176: 882, 2272: 10071}
nonzero {(2048,'H'):4, (2048,'G'):4, (2048,'S'):225,
         (2176,'S'):882, (2272,'S'):10071}
stack min nonzero 0x1d7 files at min 5 modern dumps 10071
```

- **现格式 2272 B**：H/G 各 0/10071 份非零；栈 10071/10071 份非零。
- 旧 2048 B 格式里有 4 份 H/G 非零（`samus-move3_{f00800,f01000,f01150,f01330}.ram.hex`，页 1 出现 135 个 `$20` 填充、`$0106` 为 `$91`，与所有具名访问和其余 dump 冲突）。这 4 份是**旧采集路径产物**，本片不采信；理由：同格式的另外 221 份 H/G 全 0，且 `$20` 连片填充不是字段值。
- 栈：10071 份现代 dump 全部非零，最浅一次只到 `$01D7`（5 份），即栈深 **41 B**（`$01D7-$01FF`）。与 #86 的「41 B」一致，样本从 10 009 涨到 10 071。

### §2.3 Rust 侧引用

```bash
grep -rnE '0x010[0-5]\b' crates/legacy-core/src --include=*.rs
grep -rnE '0x01[D-F][0-9A-Fa-f]' crates/legacy-core/src --include=*.rs
```

- H：唯一真实访问是 `crates/legacy-core/src/title/bridge.rs:680-683` 的 `for a in 0x0100..=0x010F { mem.write_ram(a,0) }`（ClearSamusStats 移植）。其余命中是测试常量/渲染表/加法测试，不是页 1 字段访问。
- G：无任何字面访问；`crates/legacy-core/src/memmap/stack_page_face.rs:183/206` 只在测试里断言边界与「不是 typed 面」。
- S：`crates/legacy-core/src/frame/boot.rs:581` 断言 `read_ram(0x01FF)==0`（启动时栈页不触）；Rust 没有 6502 栈模型。

## §3 逐段字段归属

### §3.1 H：`$0100-$0105`（6 B）

| 项 | 内容 |
|---|---|
| 地址/块 | `$0100-$0105`，页 1 头部（`.enum $0106` 之前，`constants_ram.asm:826`） |
| 写点 | `ClearSamusStats ;07:C578`：`ldy #$0F / lda #$00 / @loop 07:C57C sta $0100,y / dey / bpl`，ROM `07:C57C`=`99 00 01`；y 从 `$0F` 递减，覆盖 `$0100-$010F` **16 B**（`prg7_engine.asm:1428-1439`） |
| 读点 | 无。全 asm 对 `$0100-$0105` 的其它命中只有 `prg2_norfair.asm:123 .word $0100`（伤害表立即数）与 `sound_engine.asm` 的 `.word $0100` 数据 |
| 证据级 | 访问 **A**（ROM 字节 + 行号）；字段语义 **C**（`_todo_`，不猜） |
| 相邻 | 前 `$00FE-$00FF` PPUMASK/PPUCTRL（切片一）；后 `$0106-$0107` Health（`SamusVitals`）；`$0108-$010F` 具名 8 B（`StackPage`） |
| 解释 | 它是 ClearSamusStats 清零窗口的**前半段**，没有任何自己的读写者；不能证明是 6 个字段，只能按「不透明保留区」处理 |

### §3.2 G：`$0110-$01CF`（192 B）

| 项 | 内容 |
|---|---|
| 地址/块 | `$0110-$01CF`，页 1 空档（`StackPage` 的段 B） |
| 写点/读点 | **0 处显式访问**（§2.1 命令输出空）；只有 `jsr` 隐式压栈能触到 `$01xx`，而实测栈最深 `$01D7`，到不了 `$01CF` 以下 |
| 证据级 | 访问 **A**（0 处，命令可复跑）；语义 **C**（无任何命名/读写，不能切字段） |
| 相邻 | 前 `$0108-$010F` 具名 8 B；后 `$01D0-$01FF` 栈 |
| 解释 | 与 `SpareFace` 的 `$068E-$06FF`（114 B）同类：边界已知、在 RAM 面内、语义未考；按不透明保留区登记 |

### §3.3 S：`$01D0-$01FF`（48 B，暂缓）

| 项 | 内容 |
|---|---|
| 地址/块 | `$01D0-$01FF`，6502 硬件栈（`Startup 07:C01A` 的 `dex/txs` 置 S=`$FF`） |
| 写点 | 隐式：`php/pha/jsr/rts`。NMI 序言 `NMI ;07:C0D9`=`php / pha / txa / pha / tya / pha`，ROM 字节 `08 48 8a 48 98 48`（`prg7_engine.asm:233-241`） |
| 读点 | `pla/plp/rts` 隐式 |
| 证据级 | 语义 **A**（CPU 栈）；落位 **E**（不 typed，见 §5） |
| 相邻 | 前 G 空档；栈本身每帧内容都变 |
| 实测 | 10071/10071 份现代 dump 非零；最浅 `$01D7`（5 份），栈深 41 B |

## §4 typed 落位规格（H+G）

### §4.1 新模块

目标文件：`crates/legacy-core/src/memmap/page1_residual_face.rs`；注册两处：

| 文件 | 改动 |
|---|---|
| `crates/legacy-core/src/memmap/mod.rs` | 加 `pub mod page1_residual_face;`（现 `stack_page_face` 在 `:43`） |
| `crates/legacy-core/src/memmap/nesmap.rs` | `entity_spans()` 数组加一项 `("Page1Residual", crate::memmap::page1_residual_face::Page1ResidualFace::SPANS)`，返回长度 **26→27**（若切片一已落地，按当时长度再 +1） |

结构（照 `spare_face.rs` 的不透明面范式，两个 span、一个 struct）：

```rust
pub const HEAD_BASE: u16 = 0x0100;
pub const HEAD_LEN: usize = 6;
pub const GAP_BASE: u16 = 0x0110;
pub const GAP_LEN: usize = 192;
pub const FACE_LEN: usize = HEAD_LEN + GAP_LEN; // 198

pub struct Page1ResidualFace {
    pub _todo_0100: [u8; HEAD_LEN],  // C 级：语义未考
    pub _todo_0110: [u8; GAP_LEN],   // C 级：语义未考
}

impl Page1ResidualFace {
    pub fn contains(addr: u16) -> bool;              // H 或 G
    pub fn get_byte(&self, addr: u16) -> Option<u8>; // 越界 None
    pub fn set_byte(&mut self, addr: u16, v: u8) -> bool;
    pub fn decode(bytes: &[u8]) -> Self;
    pub fn encode(&self, out: &mut [u8]);
}

impl NesMapped for Page1ResidualFace {
    const DISCRIMINATOR: Option<u16> = None;
    const SPANS: &'static [(NesSpan, SpanKey)] = &[
        (NesSpan::value(HEAD_BASE, HEAD_LEN as u16), SpanKey::Owner),
        (NesSpan::value(GAP_BASE, GAP_LEN as u16), SpanKey::Owner),
    ];
    fn project(&self, out: &mut NesImage) { self.encode(&mut out.ram) }
}
```

- 访问器成对：`get_byte`/`set_byte` 按地址分派到两段（`contains` 先判）；段内偏移用 `addr - BASE`。
- 不新增行为调用：生产代码不读写这两个数组；它是 P2 声明层，和 `SpareFace` 一样只做边界登记与调试视图。
- 不做 `#[repr(C)]`：字段是数组，Rust 内存布局与 NES 地址无关；`decode/encode` 是唯一投影口。

### §4.2 锚点测试与账本预期

`crates/legacy-core/src/memmap/nesmap.rs:505` 的 Owner 锚点当前是：

```rust
let anchor = (1373 + 23 + 48 + 52 + 4, 224); // = (1500, 224)
```

本片落地后改为 `(1373 + 23 + 48 + 52 + 4 + 198, 224)` = `(1698, 224)`；若切片一（105 B）先落，则再 +105 → `(1803, 224)`。注释里逐项写出 198 H+G 的来源，不写裸魔数。

账本重生成（**落地卡执行，本卡不跑**）：

```bash
cargo run -q -p legacy-core --bin nesmap-dump > /tmp/nesmap.json
python3 tools/nes_map_check.py --write
python3 tools/nes_map_check.py --list
```

| 状态 | Owner 总量 | owner_spans | Undeclared | Unmodeled | face |
|---|---:|---:|---:|---:|---:|
| 现账本 | 1724 | 133 | 351 | 197 | 2272 |
| 只落本片 | **1922** | **135** | **153** | 197 | 2272 |
| 再落切片一 | **2027** | **146** | **48** | 197 | 2272 |

（校验：1922+153=2075；2027+48=2075；再加 View-only 0 + Unmodeled 197 = 2272。）

## §5 暂缓项：S（`$01D0-$01FF` 48 B）

**暂缓，不 typed。** 理由不是「没时间」，是三条机制约束同时成立：

1. **Owner 会要求 Rust 维护一个它不需要的栈**：Rust 没有 6502 栈；声明 Owner 后 `project()` 必须给出这 48 B 的权威值，而 oracle 每帧内容都随调用深度变（最深 41 B），不可能同源同值。
2. **Unmodeled 被工具禁止增加**：`tools/nes_map_check.py` docstring 明写「Unmodeled 只减不增……`--write` 只允许两者下降，且下降只能来自转成 Owner/View」。把 Undeclared 改判 Unmodeled 会被 `--write` 直接拒绝。
3. **Ephemeral 破坏转换等式**：`Owner/View` 的 +N 必须等于 `Unmodeled/Undeclared` 的 −N；`ephemeral` 不计 Owner，单独声明会造出「Undeclared −48 而 Owner +0」的不等式（`stack_page_face.rs:22-27` 已实测拒绝）。

**升 A/B（重新评估落位）所需证据**：

- 若未来 Rust 显式模拟 6502 栈（为兼容某些读栈代码），则 S 可声明 Owner，并同步 `project()`；
- 或对拍面把 `$01D0-$01FF` 排除（当前比对面 2272 B 含它），则 S 可转为「比对面外」而不必 typed；
- 在此之前，S 继续留 Undeclared，账面写「这 48 B 没有 typed 归属」，与事实一致。

## §6 与既往裁定的关系

- **#86（`docs/spec/stack-face-0108.md`）的事实结论全部沿用**：页 1 布局、段 B 零访问、段 C 栈、栈深 41 B、`ClearSamusStats` 清 16 B。本片只更新 trace 样本数（10 009→10 071）并补 ROM 字节锚。
- **改变 #97 对段 B 的处置**：`stack_page_face.rs` 当时选择「段 B 不声明、留 Undeclared」，理由是「声明 Unmodeled 会增加计数、棘轮只许下降」。该理由成立，但它只排除了 Unmodeled，没有评估 **Owner 不透明面**；`spare_face.rs`（B1-d，155 B）已确立「边界已知、语义未考 → `_todo_` Owner 面」的先例。本片按同一先例把 G 登记为 Owner，**不改段 B 的任何事实结论，只改账面处置**。
- **风险（如实写）**：`nes_map_check.py --write` 禁止既有 Owner span 变形/挪位；把 G 整段 192 B 登记 Owner 后，将来若在 G 内发现真实字段，需要**拆分既有 Owner span**，这要单独的门禁裁定。本片认为这个风险可接受（G 零访问、零命名，短期不会再动），但落地卡必须在 commit message 里写明这条。
- **段 C 维持 #97 的「不声明」**，本片没有推翻。

## §7 验收与复算

本卡交付（只读文档）：

```bash
wc -l docs/spec/undeclared-slice2.md
python3 gates/cli.py check          # 期望 PASS=24 FAIL=0 SKIP=3 TOLERATED=1
git diff --stat -- crates/ data/status/   # 期望空
git status --porcelain              # 本卡只应有本文件（其它未跟踪 md 属他卡，逐个点名）
```

落地卡应额外跑：

```bash
cargo test -p legacy-core --lib memmap
cargo run -q -p legacy-core --bin nesmap-dump >/dev/null
python3 tools/nes_map_check.py --list   # Undeclared 应只剩 $01D0-$01FF 48 B（切片一已落时）
python3 gates/cli.py check
```

## §8 本片不做

- 不改 `crates/`、`data/status/`（本卡只交规格）。
- 不做切片一（#153）的落地；本片数字给出「只落本片 / 再落切片一」两种预期，落地顺序由落地卡决定。
- 不对 G/H 猜字段语义（`_todo_` 保持到有真实读写证据）。
- 不碰 S（栈）的落位；理由与升级条件见 §5。

## §9 证据分级

| 结论 | 级 | 证据 |
|---|---|---|
| H 唯一写是 ClearSamusStats 的 16 B 清零 | A | `prg7_engine.asm:1428-1439` + ROM `07:C57C`=`99 00 01` |
| H/G 现格式 trace 全 0 | A | §2.2 脚本，2272 B 格式 0/10071 |
| G 显式访问 0 处 | A | §2.1 grep 输出空 |
| 栈深 41 B、10071 份全非零 | A | §2.2 脚本，min `$01D7` |
| H/G 是「不透明保留区」而非具名字段 | C | 无命名/无读点；按 `spare_face` 先例登记 |
| 栈不得 typed | E（裁定） | #86/#97 + `nes_map_check.py` 棘轮/等式 |
| 旧 2048 B dump 的 4 份非零是采集路径伪影 | C | 与 221 份同格式及全部具名访问冲突；不作结论 |

## §10 复跑命令汇总

```bash
# 1) 账本现状
python3 -c "import json;d=json.load(open('data/status/nes_map.json'));print(d['owner_bytes'],len(d['owner_spans']),d['undeclared_total'],d['unmodeled_total'],d['face_total'])"
# 2) H 写点 ROM 字节
python3 -c "d=open('rom/Metroid (USA).nes','rb').read();print(d[16+7*0x4000+0x57C:16+7*0x4000+0x57F].hex(' '))"
# 3) G 显式访问
grep -rnE '\$01[1-9A-F][0-9A-F]\b' refs/m1disasm/SRC/*.asm | grep -v '\.word' || echo 'G: 0 hits'
# 4) trace 统计（§2.2 脚本原样）
# 5) Rust 引用
grep -rnE '0x010[0-5]\b' crates/legacy-core/src --include=*.rs
```
