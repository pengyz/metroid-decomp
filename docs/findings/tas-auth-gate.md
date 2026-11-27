# TAS 真实性门禁落地（#157）：manifest 拒跑 + L1 终局四态

> 规格：`docs/spec/tas-replay-authenticity.md`（#156）。本卡只做工具层门禁，不改游戏逻辑。
> 实测时间：2026-11-27 22:2x（UTC+8），HEAD=`06065e39`。

## 0. 结论（先给判断）

1. **L0 身份锚已落成可拒跑的门禁**：manifest 五组字段（movie/input/rom/oracle/run）由仓库实算生成，
   任一不匹配即 **rc=2 拒跑**并打印差异字段；`replay` 入口前置执行。
2. **L1 四态已落成，对现有产物判出 `FAIL-UNREACHED`**（A 级读数）：
   末帧 `EndingType($6872)=0`、`AtEnding($6883)=0`、`IsCredits($7B)=0`，且末段 540 帧
   （f120000..f120539）**无任何** `AtEnding==1` / `IsCredits>=1` 阳性帧。
   ⇒ 这条「100% 通关」影片在我们的 oracle 上**未认证**，不能拿它的后续帧当 Rust 的裁判。
3. **两份报告已落盘且语义可区分**：`auth-emu-only.json`（emu 自身判定 + `may_judge_rust`）与
   `auth-both.json`（`rust_verdict=NOT_JUDGED`，附 §3.5 铁律原文）。emu 没过 L1 时，双侧报告
   **不**对 Rust 下结论。
4. 与 #158（影片漂移定界）互为佐证：本卡的 `FAIL-UNREACHED` 是工具判据输出，不是人工判断。

## 1. 落地物

| 文件 | 作用 |
|---|---|
| `tools/tas_authenticity.py`（新增，~700 行） | L0 生成/校验、L1 四态判定、双报告、`selftest` |
| `tools/tas_authenticity_manifest.json`（新增） | 由仓库实算的身份锚（见 §2.1） |
| `tools/tas_replay_diff.py`（改） | `replay` 入口加 L0 前置；新增 `--manifest/--auth-out/--auth-run/--auth-require-pass` |

回归：`tools/tests/test_tas_auth_replay_require_pass.py`（5 用例，pytest/直接执行均可）
冻结「`--auth-require-pass` 必须把 flag 传给 judge、judge 的 3 必须原样成为退出码、
无 flag 时不传、无 `--auth-run` 不调 judge、judge 异常码 fail-loud」五条契约。

入口命令：

```bash
python3 tools/tas_authenticity.py manifest --out tools/tas_authenticity_manifest.json
python3 tools/tas_authenticity.py verify   --manifest tools/tas_authenticity_manifest.json
python3 tools/tas_authenticity.py judge    --manifest tools/tas_authenticity_manifest.json \
    --run analysis/tas-100 --auth-out analysis/tas-100/auth
python3 tools/tas_authenticity.py selftest
```

退出码：`0` 执行完成 / `1` 参数或文件错 / `2` L0 不匹配拒跑 / `3` `--require-pass` 且 L1 非 PASS。

## 2. L0 实证

### 2.1 manifest 实算值（与规格 §2.1 逐字段一致）

```
movie.sha256          = 471b441cb2368c95cd450f53b5d5d24d061c0ad43465d61bc410a76d4117f7eb
movie.rerecord_count  = 74462        （从 FM2 头实读，不是常量抄写）
input.sha256          = 094de4afdc1eff604002bbb144d40f36918833b3c211ed67f0f0b75c231b68b8
input.file_lines      = 120549       (header_lines=9, data_lines=120540)
rom.sha256            = e6e6b7014685adae447ebb3833242815747bc1e5df83ade79f693fb67cf565b6
rom.headerless_md5    = b2d2d9ed68b3e5e0d29053ea525bd37c
oracle.version_embedded = 2.1.1+137ae7ce3bf3f539d007e2c4ef3cb3b6c97672a1
oracle.binary_sha256  = ae43f1438282aaaff90a009aa8ada648bc5d631b070656285d7de9cbff513b41
oracle.binary_size    = 83367840
run.sample_points     = 50 点等距（1 … 120540，公式 round(1+k*120539/49)）
```

`rom.headerless_md5` 取 **ROM 去掉 16 B 头之后**的 md5，与 FM2 头的 `romChecksum
base64:stLZ7Wiz5eDSkFPqUlvTfA==` 解码值 `b2d2d9ed…` 独立互证（两条路径同值）。

### 2.2 通过 / 拒跑 / 恢复（qaChecklist 第 2、3 条）

```
$ python3 tools/tas_authenticity.py verify --manifest tools/tas_authenticity_manifest.json
AUTH-OK .../tools/tas_authenticity_manifest.json 身份锚全部匹配
  data_lines=120540 header_lines=9 binary_size=83367840
rc=0

# 篡改 oracle.binary_sha256（拷到 /tmp 改，不动仓库文件）
AUTH-REJECT oracle.binary_sha256: expected=0000…0000 actual=ae43f143…3b41
AUTH-REJECT 拒跑（1 项不匹配）: /tmp/manif_tamper.json
rc=2

# 篡改 input.sha256
AUTH-REJECT input.sha256: expected=1111…1111 actual=094de4af…b68b8
AUTH-REJECT 拒跑（1 项不匹配）: /tmp/manif_tamper2.json
rc=2

# 改回原 manifest
AUTH-OK …身份锚全部匹配
rc=0
```

`replay` 入口同样拒跑（不进 emu，不产生半截产物）：

```
$ python3 tools/tas_replay_diff.py replay --inputlog movies/lordtom-metroid-100p.inputlog \
    --frames 10 --out /tmp/r157x --manifest /tmp/manif_tamper.json
[tas] AUTH-REJECT oracle.binary_sha256: expected=0000… actual=ae43…
[tas] FAIL: L0 身份锚不匹配（1 项）⇒ 拒跑: /tmp/manif_tamper.json
rc=2

$ … --manifest /tmp/nonexistent.json
[tas] FAIL: --manifest 不存在: /tmp/nonexistent.json
rc=2
```

**行数口径**（qaChecklist 第 3 条）：校验的是「非 `#` 行数 == `data_lines`」，不是 `wc -l`。
本文件 `wc -l=120549`（9 行 `#` 头 + 120540 数据行），上面 `verify` 通过即证明不误拒；
`input.header_lines`/`data_lines` 任一不符才拒跑。

## 3. L1 判定实证（qaChecklist 第 1、4 条）

```
$ python3 tools/tas_authenticity.py judge --manifest tools/tas_authenticity_manifest.json \
    --run analysis/tas-100 --auth-out analysis/tas-100/auth
L1 FAIL-UNREACHED: 末帧 EndingType==0，末段 540 帧无 AtEnding==1、无 IsCredits>=1 ⇒
  本跑未认证，不得用于「100% 通关」类结论
  末帧读数: GameMode($1D)=1 MainRoutine($1E)=4 IsCredits($7B)=0 CreditPageNumber($80)=0
            EndingType($6872)=0 AtEnding($6883)=0 SamusAge($687D)=169
  末段 540 帧（f120000..f120539）：AtEnding==1 0 帧、IsCredits>=1 0 帧
AUTH-REPORT emu-only: analysis/tas-100/auth/auth-emu-only.json（may_judge_rust=False）
AUTH-REPORT both:     analysis/tas-100/auth/auth-both.json（rust_verdict=NOT_JUDGED）
rc=0
```

读数与规格 §3.3 完全一致（`GameMode=1/MainRoutine=4/EndingType=0/IsCredits=0/AtEnding=0/
CreditPageNumber=0/SamusAge=169`）。数据源：`analysis/tas-100/checkpoints/cp-120540.json`
（末帧 `ram/wram`）+ `analysis/traces/probe156.frames.jsonl`（末段 540 帧逐帧）。

两份报告的分工（可区分「emu 没到结局」与「rust 偏离」）：

| 字段 | emu-only 报告 | 双侧报告 |
|---|---|---|
| `scope` | `emu-only` | `both` |
| `emu.verdict` | `FAIL-UNREACHED` | 同左 |
| `may_judge_rust` | `false` | `false` |
| `rust` | 无 | `{present:true, final:{…}, deviates:true, diff_fields:[SamusAge emu169/rust171]}` |
| `rust_verdict` | 无 | **`NOT_JUDGED`**（铁律 §3.5） |
| `conclusion` | 无 | 「未认证：emu 腿 FAIL-UNREACHED；禁止用后续帧判 Rust」 |

即：双侧报告**保留了** rust 末帧读数（`SamusAge=171`，与规格 §3.3 的 `$AB` 一致），
但因为 emu 腿未认证，`rust_verdict` 明确写 `NOT_JUDGED` —— 不把「Rust 与 Mesen 不同」
当成 Rust 的 bug，也不把「两者相同」当成 TAS 正确。

`--require-pass` 时未认证返回 rc=3（可脚本化拦截）：

```
$ python3 tools/tas_authenticity.py judge … --require-pass
AUTH-FAIL 未认证（verdict=FAIL-UNREACHED）
rc=3
```

`replay` 侧同一承诺（`--auth-require-pass` ⇒ rc=3）也实测过（2026-11-27 复核退回后修）：

```
$ python3 tools/tas_replay_diff.py replay --inputlog movies/lordtom-metroid-100p.inputlog \
    --frames 20 --out /tmp/r157rp2 --allow-rust-missing \
    --auth-out /tmp/r157rp2/auth --auth-run analysis/tas-100 --auth-require-pass
… L1 FAIL-UNREACHED … AUTH-REPORT both: …（rust_verdict=NOT_JUDGED）
[tas] AUTH-FAIL 未认证（verdict=FAIL-UNREACHED）
rc=3

$ …（同命令去掉 --auth-require-pass）
AUTH-REPORT both: /tmp/r157rp3/auth/auth-both.json（rust_verdict=NOT_JUDGED）
[tas] 分歧帧 0/20（比较 13 帧）；首分歧 无
rc=0
```

## 4. 自检（可复跑，冻结判据）

```
$ python3 tools/tas_authenticity.py selftest
ok   PASS-ENDING 判据
ok   PASS-RESTART 判据
ok   FAIL-UNREACHED 判据
ok   FAIL-INCONSISTENT 判据（AtEnding 后 EndingType 归零）
ok   FAIL-INCONSISTENT 判据（有 EndingType 无 IsCredits 阳性）
ok   50 点采样表与规格一致
ok   L0 完好 manifest 通过
ok   L0 篡改 oracle.binary_sha256 被拒
ok   L0 篡改 input.sha256 被拒
ok   L0 改回后恢复通过
ok   行数口径 header/data 分离
SELFTEST PASS（L1 四态 + 采样表 + L0 拒跑/恢复 + 行数口径）
rc=0
```

四态判定互斥且按规格 §3.2 顺序求值（PASS-ENDING → PASS-RESTART → FAIL-INCONSISTENT →
FAIL-UNREACHED）；第五个样例覆盖「末帧 `EndingType∈1..5` 但无 `IsCredits` 阳性」这一
规格未单列的边界，归 `FAIL-INCONSISTENT`（证据互相矛盾，先补 §3.4 写点探针）。

## 5. 与规格的偏差与边界（如实登记）

1. **manifest 默认路径**：规格 §2.2 写 `data/status/tas_authenticity_manifest.json`；本卡
   writeScope 只有 `tools/` + 本 findings，故 manifest 落在 `tools/tas_authenticity_manifest.json`。
   `judge/verify` 的 `--manifest` 可指任意路径；建议 PMO 裁定后再迁到 `data/status/`（迁动需
   改 `MANIFEST_DEFAULT` 一处）。
2. **`replay` 不自动产出 L1 输入**：L1 需要「末段逐帧读数 + 末帧 ram/wram」，现有 replay 的
   trace 只覆盖比较窗口（默认 `0400-04FF`），不采 `$1D/$7B/$6872/$6883`。本卡的做法是
   `judge` 消费已有产物（`analysis/tas-100` + `probe156`）；`replay --auth-run <产物目录>`
   只做转发判定。**未实现**「replay 自己跑末段 watch」，因为那会把模拟器时长翻倍，且
   `scenario_capture.lua` 的 watch 面改属 `oracle/`（本卡零改动）。
3. **`--auth-out` 在无 `--auth-run` 时只落 `auth-l0.json`**，并打 AUTH-WARN 说明 L1 未执行——
   不伪造 L1 结论。
4. **规格 §3.4 的遗留**：若未来出现 `FAIL-INCONSISTENT`，仍需 `ctwrite 6872` 写点探针才能定位
   「谁清零了 EndingType」；本卡只实现判定与分流，不实现探针。
5. **范围外**：`crates/`、`oracle/`、`rom/`、`reference/` 零改动；`tools/tas_replay_diff.py` 只加
   前置检查与报告转发，判等面（`compare`/`compare_window`）未动。

## 6. 证据级别

| 结论 | 级别 | 依据 |
|---|---|---|
| manifest 各身份值与仓库实算一致 | A | 上面 §2.1 的值 + `verify` rc=0 |
| 篡改必拒跑（rc=2） | A | §2.2 的 rc=2 输出，差异字段逐条打印 |
| 末帧未达结局 | A | `cp-120540.json` 实读 + §3 末帧读数 |
| 末段 540 帧无阳性帧 | A | `probe156.frames.jsonl` 540 行逐帧判定 |
| 「本跑未认证」 | A | L1 判据是规格 §3.2 的机械求值，输出 `FAIL-UNREACHED` |
| 影片漂移是首要怀疑 | B | #158 正在定界；本卡只给门禁结论，不重复其定界 |

## 7. 复跑清单

```bash
python3 tools/tas_authenticity.py manifest --out tools/tas_authenticity_manifest.json   # 重生成（oracle 换版后必跑）
python3 tools/tests/test_tas_auth_replay_require_pass.py                              # replay 级 rc=3 契约
python3 tools/tas_authenticity.py selftest
python3 tools/tas_authenticity.py verify --manifest tools/tas_authenticity_manifest.json
python3 tools/tas_authenticity.py judge --manifest tools/tas_authenticity_manifest.json \
    --run analysis/tas-100 --auth-out analysis/tas-100/auth
python3 -c "import json;d=json.load(open('analysis/tas-100/auth/auth-both.json'));\
print(d['emu']['verdict'], d['rust_verdict'], d['may_judge_rust'], d['rust']['diff_fields'])"
wc -l movies/lordtom-metroid-100p.inputlog            # 120549（含 9 行 # 头）
awk '!/^#/' movies/lordtom-metroid-100p.inputlog | wc -l  # 120540 = manifest.input.data_lines
# replay 级拦截（未认证时 rc=3；去掉 flag 则 rc=0 只报告）
python3 tools/tas_replay_diff.py replay --inputlog movies/lordtom-metroid-100p.inputlog \
    --frames 20 --out /tmp/r157rp2 --allow-rust-missing \
    --auth-out /tmp/r157rp2/auth --auth-run analysis/tas-100 --auth-require-pass
```

## 8. 复核退回后的修正（2026-11-27，对影 seq=2）

退回项：`replay --auth-require-pass` 是**死开关**（实测 rc=0 而非 3）。根因两处：

1. `_auth_reports()` 调 judge 时没把 `--require-pass` 传下去 —— judge 对 FAIL-UNREACHED 返回 0，
   于是 `if rc == 3` 永不成立；
2. 即便成立，那里 `raise ReplayError` 会被 `main()` 折成 **rc=2**，与 L0 拒跑同码，承诺的 3 出不来。

修法（`tools/tas_replay_diff.py`）：flag 为真时向 judge argv 追加 `--require-pass`；judge 返回 3 时
`_auth_reports` **返回 3**，`cmd_replay` 在打印报告后原样 `return auth_rc`（不经 ReplayError）。
`tools/tests/test_tas_auth_replay_require_pass.py` 用注入的 `judge_main` 冻结该契约（不依赖模拟器）。
另采纳两条非阻断建议：双侧报告 `conclusion` 增写「rust 末帧亦未到结局（AtEnding=0/EndingType=0），
两侧同相 ≠ 互为证明」；§7 复跑段补 manifest 重生成命令。
