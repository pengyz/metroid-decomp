# boot 跨帧状态机 Rust 落地映射与补丁草案

日期：2026-12-08　HEAD：`1c615da5`（#436 文档提交；工作树 crates 无本卡改动）
承接：`docs/spec/boot-iter-state.md`（ROM 等待序列/状态机）、`docs/spec/boot-wait-ownership.md`（#426 所有权）。

## §0 结论

1. boot 五个 InitBank 的等待点在同一位置：`screen_off_wait(mem)` 之后、GFX 装载之前，各有一次
   `mem.iter_wait()`：`frame/boot.rs:292/313/337/352/370`（Bank2/3/4/5/1）。
2. 当前实现把这次等待记成**本 tick 内的 gate**，GFX/NMIOn 继续在同一 tick 跑；
   ROM 的 `ScreenNmiOff 07:C45D` 内含 `WriteAndWait 07:C43D`，必须**等一个 NMI** 才返回。
   因此落地点不是“删掉 iter_wait”，而是：**在 `screen_off_wait` 后 return，下一拍从 resume 点继续 GFX/NMIOn**。
3. 只改 `frame/boot.rs` + 一个 `Manager` 字段即可；不改 ROM 语义、不改 `iter_wait` 的 gate 队列本身，
   也不新增帧号特判。`MoreInit` 的两处等待在 `world/room_load.rs:37/105`，属 #426 的 world→frame 契约，
   不在本补丁草案内（但草案必须与之兼容，见 §3.4）。

## §1 五个站点的现状（逐行）

| 站点 | 文件:行（HEAD `1c615da5`） | 当前调用序 | 等待条件/状态 | 级 |
|---|---|---|---|---|
| InitBank2 Norfair | `crates/legacy-core/src/frame/boot.rs:292`（同段 `:291-294`；`screen_off_wait` 在 `:291`） | `set_game_mode(0)` → `screen_off_wait` → **`iter_wait`** → `init_norfair_gfx` → `iter_bogged(2)` → `nmi_on` | ROM `InitBank2 07:C583`：`GameMode=0`→`ScreenNmiOff`(含 wait)→`InitNorfairGFX`→`NMIOn`；等待=1 NMI | A（asm 1441-1447） |
| InitBank3 Tourian | `:313`（同段 `:312-315`） | 同上，`init_tourian_gfx` + `MetroidData` 14B 拷贝 | `InitBank3 07:C590`，等待=1 NMI | A（asm 1449-1470） |
| InitBank4 Kraid | `:337`（同段 `:336-339`） | 同上，`init_kraid_gfx` | `InitBank4 07:C5B6`，等待=1 NMI | A（asm 1472-1478） |
| InitBank5 Ridley | `:352`（同段 `:351-354`） | 同上，`init_ridley_gfx` | `InitBank5 07:C5C3`，等待=1 NMI | A（asm 1480-1486） |
| InitBank1 Brinstar | `:370`（同段 `:369-372`） | 同上，`load_gfx` 六件 | `InitBank1 07:C552`，等待=1 NMI | A（asm 1404-1437） |

共同现状：`screen_off_wait` 立即写影子/真寄存器；`iter_wait` 只 push 一个“下一拍等待”门；
`init_*_gfx` 与 `iter_bogged(2)`、`nmi_on` 全部在**同一 tick** 执行。
`boot.rs` 由 `check_bank_switch` 的 `match idx` 调用（`frame/boot.rs:267-273`）；一次 boot tick 只进一个 branch。

## §2 每站点的“消费一拍”改写方案（伪代码）

### 2.1 新增状态字段（`state.rs` 的 `Manager`，字段名可按实现者习惯改）

`Manager` 定义在 `crates/legacy-core/src/state.rs:105`（`frame/memory.rs:10-11` 只是 `pub use` + `impl Manager`），
`Default` 是手写实现（`state.rs:210-218`），新增字段必须同时在 `Default` 里补 `boot_bank_resume: None`。

```rust
// state.rs:105 pub struct Manager 内
/// 0=None；1..=5=该 bank 的 ScreenNmiOff 已发出、等下一 NMI 后继续 GFX/NMIOn。
pub boot_bank_resume: Option<u8>,

// state.rs:210 impl Default for Manager 内
boot_bank_resume: None,
```

不新增 `$2D` 写点；不复制 `FrameCount`；不改变 `iter_wait` 的 gate 队列语义（它仍是“下一拍等待”）。

### 2.2 入口分派（`check_bank_switch` 顶部）

```rust
// 先消费上一拍挂起的 bank resume；有 resume 时本拍不得再选新 bank。
if let Some(idx) = mem.boot_bank_resume.take() {
    boot::finish_bank_init(mem, idx);
    return;
}
```

理由：ROM `ScreenNmiOff` 的等待发生在 InitBank 体内，下一拍回到同一个 InitBank 的剩余段；
不是重新走 `BankSwitchPending`，也不是再选一次 bank。

### 2.3 五个 InitBank 的拆法（统一形）

以 Bank2 为例，其余四支只换 gfx 调用：

```rust
fn init_bank2(mem: &mut Manager) {
    BootRegs::set_game_mode(mem, 0);
    screen_off_wait(mem);          // 寄存器面：$FE/$FF/$2000/$2001
    mem.iter_wait();               // 声明“下一拍属于等待”
    mem.boot_bank_resume = Some(2); // 新：下一拍从这里续
    // 本 tick 到此为止；不得执行 init_norfair_gfx / nmi_on
}

fn finish_bank2(mem: &mut Manager) {
    crate::render::gfx::init_norfair_gfx(mem);
    mem.iter_bogged(2);
    nmi_on(mem);
}
```

`finish_bank_init(mem, idx)` 只做 `match idx {1=>finish_bank1,...}`；`0` 不进 resume（title bank 无此等待）。

### 2.4 resume 语义（必须写进实现）

- **保存的是“哪个 bank + 哪个阶段”，不是帧号**；`boot_bank_resume` 只能是 `1..=5`。
- `request_wait`/`iter_wait` 与 resume 同拍写入；若本拍结束前又被调用，保留最后 bank（同一 bank 不重复）。
- 下一拍 `check_bank_switch` **先**消费 resume，**后**才处理新 `BankSwitchPending`；两者同时存在是状态机错误（debug 断言）。
- `finish_bank*` 内不再 `screen_off_wait`、不再 `iter_wait`；GFX 与 NMIOn 同拍完成，与 ROM `ScreenNmiOff` 返回后的顺序一致。
- `iter_bogged(2)` 保留原位置（GFX 之后），不把它并进等待；它建模 GFX 重活的掉帧窗，ROM 语义不同。

## §3 可直接落地的补丁草案（不 apply）

> 以下为文档内 diff 草案；实现者按当前 HEAD 复核行号后再应用。字段加在 `state.rs:105` 的
> `pub struct Manager`，并在 `state.rs:210` 手写 `impl Default for Manager` 中补 `boot_bank_resume: None`；
> `frame/memory.rs` 只保留 `impl Manager` 方法。

```diff
--- a/crates/legacy-core/src/state.rs
+++ b/crates/legacy-core/src/state.rs
@@
 pub struct Manager {
+    /// boot InitBank 的跨帧续跑点：None=不在续跑；Some(1..=5)=等下一 NMI 后继续该 bank 的 GFX/NMIOn。
+    pub boot_bank_resume: Option<u8>,
@@
 }
@@ impl Default for Manager {
-               render: RenderState::default() }
+               render: RenderState::default(),
+               boot_bank_resume: None }
```

```diff
--- a/crates/legacy-core/src/frame/boot.rs
+++ b/crates/legacy-core/src/frame/boot.rs
@@
 pub fn check_bank_switch(mem: &mut Manager) {
+    if let Some(idx) = mem.boot_bank_resume.take() {
+        finish_bank_init(mem, idx);
+        return;
+    }
     let pending = BootRegs::bank_switch_pending(mem);
@@
 }
+
+fn finish_bank_init(mem: &mut Manager, idx: u8) {
+    match idx {
+        1 => { /* init_bank1 的 GFX 段 + iter_bogged(2) + nmi_on */ }
+        2 => { /* init_norfair_gfx + iter_bogged(2) + nmi_on */ }
+        3 => { /* MetroidData 拷贝 + init_tourian_gfx + iter_bogged(2) + nmi_on */ }
+        4 => { /* init_kraid_gfx + iter_bogged(2) + nmi_on */ }
+        5 => { /* init_ridley_gfx + iter_bogged(2) + nmi_on */ }
+        _ => crate::unported!("bank07:C510-resume"),
+    }
+}
@@ fn init_bank2(mem: &mut Manager) {
     BootRegs::set_game_mode(mem, 0);
     screen_off_wait(mem);
     mem.iter_wait();
-    crate::render::gfx::init_norfair_gfx(mem);
-    mem.iter_bogged(2);
-    nmi_on(mem);
+    mem.boot_bank_resume = Some(2);
 }
+fn finish_bank2(mem: &mut Manager) { /* 见 §2.3 */ }
@@ fn init_bank3 / init_bank4 / init_bank5 / init_bank1 同形
```

实现提示：五个 `init_bank*` 的尾部 GFX 段可先抽成 `finish_bank1..5` 小函数，避免 `match` 内复制；
`finish_bank3` 必须保留 `MetroidData` 14B 拷贝（它在 ROM 中位于 `ScreenNmiOff` 返回后、`InitTourianGFX` 前）。

## §4 可证伪预测

基线来自 `analysis/verify/431/boot_frames.csv`（#431，HEAD `e8d24442`；本卡 HEAD `1c615da5` 的 boot 代码未变）。
“改后”指按 §3 实现并重新插桩同口径。

| 量 | 改前 | 改后预测 | 证伪/说明 |
|---|---:|---:|---|
| f1–f16 `extra_incs`（相对 FCEUX） | 9（f2,5,6,8,9,13,14,15,16） | **0** | 若仍有任一帧多 INC，查 resume 是否在同一拍被清或 iter_wait 仍被 gate 消费 |
| f1–f60 `extra_incs`（只改 boot.rs） | 12（额外 f19,20,28） | **3**（f19/20/28 保留） | 本补丁只覆盖 f1–f16 的 boot 九帧；若只改 boot.rs 却报 0，说明 f19/20/28 被别处顺手改了，需查 |
| f1–f60 `extra_incs`（boot + #426 world 段同落） | 12 | **0** | #426 的 MoreInit title 等待同时接上时才是 0；两卡分开验收 |
| 首个 `C0BC` | f14 | **f14（不变）** | 首 C0BC 在 boot prelude 后，不由 InitBank 的 NMI 等待决定；若变，说明 resume 分派把控制流提前了 |
| Rust f1–f16 帧末 `$2D` | 0,1,1,1,2,3,3,4,5,5,5,5,6,7,8,9 | f1=0；f2–f16 应停在 0（无 INC） | 这是本草案的断言，不是与 FCEUX 的逐帧比对：FCEUX f1–f16=`FF` 为上电未初始化，不可读；只要求 f17 起对齐 |
| 首 GE 的 `$2D`（F345 读） | 195 | **184**（#426 预测） | 若仍195，boot 五支之外还有未消费的等待（MoreInit/title NmiYield） |
| 全 boot INC 总数（f1–f60） | 46（FCEUX34+12） | **34** | 与 FCEUX 同；若 34 但分布不同，查 resume 的拍序列 |
| f467 `$0405` 5B | 仍5B | 不承诺归零（#425 已证可能右移） | 若归零是额外收获；不允许为清它改 F3AA/帧号 |

**风险 1：`card_e_animi_anchor`**
#425 实测：把首 GE 从195改184（或把 status 相位整体移）会让 `card_e` 的 f797 `status=255` 变成 1 或反之。
本草案必须与 `crates/game-oracle/tests/card_e_animi_anchor.rs` 的 `FADE_GOLDEN` 同跑；
若 card_e 红，不得改金值，应把 boot resume 与 title SamusIntro 的相位分开处理（另一卡）。

**风险 2：L4 相位**
当前 L4 基线 `shots_fceux/gen1` 172格中 match22/diff150；FC 相位改动会直接影响 #337 的 121 个敏感格。
实现后必须先跑 `python3 tools/parity_guard.py`（目标 TAS f467 `$0405` 5B、L4 172/22/150/0），
并额外跑 `python3 tools/l4_fceux_judge.py --ref-dir shots_fceux/gen1`；不允许为了绿改容差/白名单。
若 L4 掉到 <22，按 #337/#429 的相位分类表解释，不把 L4 失败当 boot 状态机失败。

## §5 与 #426 / #436 的接口

- #436 §4 的 `Open→Waiting→Closing→Closed` 是**一次 MainLoop 迭代**的状态；
  本补丁的 `boot_bank_resume` 是**跨 InitBank 段的续跑点**。两者不是同一状态机：
  - `iter_wait` 仍由 #426 的 `request_wait` 拥有（frame 侧），本补丁只在 boot 段内 `iter_wait` 后 return；
  - 若实现 #426 的 `Open/Closing`，`boot_bank_resume` 的下一拍必须在 `Closed` 后开新迭代之前消费，避免同一 `C0BC` 迭代重入。
- MoreInit 两处 `world/room_load.rs:37/105` 的 `iter_wait` 不在本补丁 diff 内；若要清 f19/20/28，
  必须同时按 `docs/spec/boot-wait-ownership.md` §4.2 把 world 等待挂到 frame 的 open 迭代上。

## §6 边界与复跑

- 本卡只写本文件；`crates/` 零改动。
- 不 apply 任何 diff；不新增/修改测试；不调 L4 容差、不删门禁。
- 复跑（实现后）：
  ```bash
  python3 tools/parity_guard.py                 # TAS f467 $0405 5B / L4 172/22/150/0
  cargo test -q -p legacy-core --lib
  python3 gates/cli.py check                    # 目标 PASS25/0/3/1
  # 逐帧：analysis/verify/431/analyze_boot.py 同口径重跑
  ```
- 证据索引：`analysis/verify/431/boot_frames.csv`、`analysis/verify/431/extra_incs.csv`、
  `analysis/verify/431/summary.json`、`analysis/verify/431/rust_boot470.log`；
  #436 规格 `docs/spec/boot-iter-state.md`；#426 所有权 `docs/spec/boot-wait-ownership.md`。
