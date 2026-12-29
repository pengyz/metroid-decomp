# 电梯换区相位（#414）：`$0320` 状态 6→7 对齐 FCEUX

> 本卡按 PMO seq9/seq12 收窄：**只做相位**；`$030D` 的稳定 +3 不属本卡验收（另卡）。
> 边界：`crates/legacy-core/src/world/elevator.rs` + 本文件。

## 0. 结论

- `elev_transition`（`world/elevator.rs:272`）把 ROM 的三处 `WaitNMIPass_` 折叠在同一 tick，
  末尾直接 `status+1`（改前 `elevator.rs:326-327`）。FCEUX 实录状态 6 停 8 帧、7 在 f1212；
  Rust 旧版 7 在 **f1209**（早 3 帧）。
- 修复：在三个等待点各落一次 `mem.iter_wait()`（`NMI_STATUS←1` + 等一拍，全仓同族形；
  `frame::boot::init_bank1` 同款）。改后两 case 均 **7@f1212 / 8@f1213**，与 FCEUX 逐帧相等。
- 不改帧号特判、不改 `$030D`、不改 L4 参考。

## 1. ROM 锚（bank:addr）

| 位置（seed） | 指令/调用 | 含义 |
|---|---|---|
| `bank07:D8FA` | `jsr $C43F` | `WaitNMIPass_`（换区核第一处等待） |
| `bank07:D900` | `jsr $D92C` | Elevator 子步（`lda $320 / cmp #6` 分派） |
| `bank07:D903` | `jsr $C447` | `ScreenOn`（内部亦有一次 NMI 等待） |
| `bank07:D906` | `jsr $C8B0` | 调色板落影（`CheckPaletteWrite`） |
| `bank07:D909` | `jsr $C8BB` | `SelectSamusPalette` |
| `bank07:D90C-D92A` | `ldx #$20 / stx $4B`… | 淡入动画/SamusFront/`inc $0300`/`$002A←$40` |

- 相位链：FCEUX `status 5@1203 → 6@1204 → 7@1212 → 8@1213`；
- Rust 改前 `5@1204 → 6@1205 → 7@1209 → 8@1210`；
- Rust 改后 `5@1204 → 6@1205 → 7@1212 → 8@1213`（状态 6 的窗口由 4 帧拉到 8 帧）。

## 2. 复现（命令可原样跑）

```bash
# Rust 腿（逐帧状态行）
python3 - <<'PY'
import sys; from pathlib import Path
sys.path.insert(0,'tools'); import scenario_run as sr, l4_diff_run as l4
name='case-elev-norfair-transition'
plan=sr.parse_scenario(Path(f'cases/{name}.txt')); joy,joy2=sr.expand_pads(plan)
caps=[(int(c['frame']),c['tag']) for c in plan.get('captures',[])]
l4.write_schedule(name,int(plan['frames']),joy,caps,Path(f'/tmp/s414/{name}.sched'),
                  snapshot=plan.get('snapshot'),fixtures=plan.get('fixtures',[]),joy2=joy2)
PY
./target/debug/rust_screenshot --schedule /tmp/s414/case-elev-norfair-transition.sched \
  --state-out /tmp/s414/trans.rust.jsonl --out /tmp/s414/shots

# FCEUX 腿（逐帧 RAM，watch $0320/$030D）
python3 tools/fceux_capture.py capture --case cases/case-elev-norfair-transition.txt --out /tmp/s414/fceux
```

- Rust 读取：`rust.state.jsonl` 的 `w.iram` 按 **`(addr-0x100)` 字节**（hex 串索引 `(addr-0x100)*2`）。
- FCEUX 读取：`*.ram.txt` 行 `f ADDR value`（`watch 0320 ElevStatus` / `watch 030d SamusY`）。

| 帧 | FCEUX `$0320` | Rust 改前 | Rust 改后 |
|---|---|---|---|
| 1203 | 5 | 5 | 5 |
| 1204 | 6 | 5 | 5 |
| 1205 | 6 | 6 | 6 |
| 1209 | 6 | **7** | 6 |
| 1212 | **7** | 8 | **7** |
| 1213 | 8 | 8 | 8 |

两 case 同结果：`case-elev-norf-room-load` 改后也是 7@1212/8@1213（改前 7@1209）。

## 3. 先红后绿（TDD）

`world::elevator::tests::transition_waits_three_nmi_passes`（原 `bank_only` 断言处）：

- 改前（三处 `WaitNMIPass_` 未落）：门数 = `bank_only`（3）⇒ **FAILED**
  （本卡实测：`left: 3, right: 6`）。
- 改后：门数 = `bank_only+3`（6），且 `$0320==7` ⇒ PASS。

```bash
METROID_PACK=$PWD/assets/metroid.pack cargo test -p legacy-core --lib elevator
# 28 passed（含本测试）
```

## 4. 回归

- `python3 gates/cli.py check` → **PASS=25 FAIL=0 SKIP=3 TOLERATED=1**
  （`ratchet:rust_test_count` 现值 1412 vs 基线 1411：WARN/pending 上调，非 FAIL）。
- TAS 2400（FCEUX 主基准，`--start 28`）：首分歧仍 **f467 `$0405` 5B（emu 0/rust 64）**，
  compared 2362、diverge 1917 —— 不劣化。
- 两 case f1300：`$030D` FCEUX 199 / Rust 202（**+3，按裁定不修**，已登记另卡）；
  `$0320` 相位一致。

## 5. 未做/边界

- `$030D` 稳定 +3 未修（PMO seq9 明示另卡）。
- L4 172 格本版豁免（PMO seq9 第 4 条）。
- 证据原件在 `/tmp/s414/`（未入库：本卡 writeScopes 只含本文件与 elevator.rs）。
