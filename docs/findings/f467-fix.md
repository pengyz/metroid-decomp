# #361 f467 修复尝试：SamusInit 前一次性等待（否证）

> 输入规格 `docs/spec/f467-divergence.md` §4；证据 `analysis/verify/361/`（含可复跑补丁）。
> 结论级别：A=实跑读数；B=机制推断。

## 0. 结论

按规格在「首 SamusInit 前多消费一拍等待」实现后：

1. **TAS2400 首分歧从 f467 `$0405` 5B 后移到 f468 `$0405` 8B**（f467 转等）——方向对。
2. **但状态面首 GE 仍是 f467**（`$1E==3` 首次出现在帧末），没有到卡面/规格要求的 f468；
   `$2D` 也没有变成 184（f467=195）。
3. **card E 金值被打穿**：`card_e_animi_anchor` 在 f360 断言 `Timer3`=44（emu 值）实际18，
   测试失败；`check` 变成 PASS22/FAIL2（另含 raw-surface 裸地址 +3）。
4. 因此按卡面第 5 条**否证交**：给出回退清单与补丁，不把测试金值改到本卡里、不越写面。

## 1. 实现（已回滚；补丁 `analysis/verify/361/engine-samus-wait.patch`）

落点 `crates/legacy-core/src/frame/engine.rs`（`MainLoop`/`PostSpin` 非 span 分支、`main_loop_iter` 前）：

```rust
if !self.boot_samus_init_wait_done
    && self.mem.read_ram(crate::ram_map::MAIN_ROUTINE) == 2
    && self.mem.read_ram(crate::ram_map::GAME_MODE) == 0
{
    self.boot_samus_init_wait_done = true;
    self.mem.write_ram(crate::ram_map::NMI_STATUS, 1);
    self.phase = BootPhase::MainLoop;
    return; // 吞掉这一拍，不派发 SamusInit
}
```

- 一次性、状态谓词（`GAME_MODE==0 && MAIN_ROUTINE==2 && 未命中过`），无帧号/奇偶/`$2D` 写入。
- 单测 `frame::engine::tests_boot_samus_init_wait::first_samus_init_is_delayed_one_tick`
  （在补丁内）：构造 `MainLoop` 相位 + `GAME_MODE=0/MR=2`，第 1 tick 不派发 SamusInit、
  第 2 tick 派发（MR→8、`$2C=0x2C`）。
- **改前必红**：把守卫条件临时改为 `if false && …` 后该测试 FAILED（0 passed / 1 failed），
  恢复后 passed。

## 2. 改后四项同跑（A 级）

| 项 | 改前（HEAD） | 改后 | 判定 |
|---|---|---|---|
| TAS2400 首分歧 | f467 `$0405` 5B（emu0/rust64），1917/2362 | **f468 `$0405` 8B**（emu0/rust64），1922/2362 | 帧后移 ✓；字节数变大（同帧规则未触发） |
| TAS6000 首分歧 | f467 5B（#357） | **f468 8B**，5954 比较 / 5514 分歧 | 帧后移 ✓ |
| L4 FCEUX | 22/150/172、blocked0 | **22/150/172、blocked0** | 不变 ✓ |
| 状态面首 `$1E==3` | f467（fc195） | **f467（fc195）** | **未到468 ✗** |
| `card_e_animi_anchor` | PASS | **FAIL**：`card_e_animi_anchor.rs:116` f360 `Timer3` left=18 right=44 | 回退 ✗ |
| `check` | PASS24/0/3/1 | **PASS22/FAIL2**（rust-tests、raw-surface） | 回退 ✗ |

`raw-surface` 的 +3 来自测试里用裸 `0x002C`；即使改用 `ram_map::TIMER3` 也只解决这一项，
`card_e` 仍红。

## 3. 回退清单（按卡面第 5 条）

1. `card_e_animi_anchor` 的 f360 `Timer3` 金值（44）与等待后的实测（0x12=18）不相容：
   该场景的启动输入与 TAS 不同，等待拍会把它推后一帧 ⇒ 必须先重录/改写金值（那属于
   `crates/legacy-core/tests/` 写面，不在本卡）。
2. 状态面首 GE 位（`$1E` 帧末）未到 468：说明「吞一拍」没有把 SamusInit 的**派发**帧
   移到 468（f29 仍派发 SamusIntro），只让 TAS 页差晚了一帧。
3. `raw-surface`：本卡新增裸地址 3 处；若落地需改用 `ram_map` 常量（补丁里仅测试用）。

## 4. 建议（需 PMO 裁）

- **甲**：先开「card E 金值按新相位重录」卡（写面含 `tests/`），再落本补丁 + 把测试裸地址
  换成 `ram_map`；重跑四项看首 GE 是否真到 468。
- **乙**：本卡按否证收口（现状），f467 保持；另开 boot 迭代计数卡（#357 路径）处理计数。
- 不采用：把 `card_e` 金值改动混进本卡（越写面、且会把实现与金值调整混在一个 commit）。

## 5. 复跑

```bash
git apply analysis/verify/361/engine-samus-wait.patch
cargo test -p legacy-core --lib tests_boot_samus_init_wait
cargo test -p legacy-core --test card_e_animi_anchor    # 预期 FAIL: f360 Timer3 18 vs 44
python3 tools/tas_replay_diff.py replay --inputlog movies/lordtom-metroid-100p.inputlog \
  --frames 2400 --out /tmp/r361 --allow-rust-missing --start 28
git checkout -- crates/legacy-core/src/frame/engine.rs    # 回滚
```

证据文件：`analysis/verify/361/{engine-samus-wait.patch,tas2400.report.json,tas6000.report.json,l4.json}`。
