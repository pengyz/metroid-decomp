# 对拍三件只读包装：`parity` 子命令与 JSON 契约落地（#360）

> 实现 `tools/parity.py`（新增），契约来源 `docs/design/parity-pipeline-contract.md`（#356）。
> 只读：不写 `data/status/baselines/`、不写 `data/status/parity_baseline.json`、不改 `gates/`。
> 结论级别：A=本卡实跑读数；B=口径说明。

## 0. 交付物

| 文件 | 作用 |
|---|---|
| `tools/parity.py`（新） | `l4` / `tas` / `audio` / `all` 四个子命令；统一 JSON；rc 0/1/2 |
| `tools/audio_assert.py`（改） | 新增 `--json-out`：每条断言输出 `{id,window,rms,peak,nonzero,pass,failure}` |
| `tools/audio_gate.sh`（改） | 新增 `--json-out FILE`：合并三条断言为一个 `audio_gate` JSON（`pass` 由 rc 与逐条 pass 共同决定） |
| 本文件 | 契约映射、实跑 JSON、已知缺口、复跑命令 |

`crates/`、`gates/`、`data/status/baselines/` 零改动。

## 1. JSON 契约（与 #356 §1.1 对照）

公共外壳：`{"schema":1,"tool":"l4|tas|audio|all","rc":0|1|2, ...}`。

### 1.1 `parity l4`

```json
{
  "schema": 1, "tool": "l4", "rc": 0, "judge": "inner224-palette-remap",
  "summary": {"cells": 172, "match": 22, "diff": 150, "blocked": 0},
  "rows": 21,
  "detail": {"baseline": "absent"}
}
```

- 自校验：`rows[].cells` 计数之和必须等于 `summary.cells`，否则 rc=2（#356 §1.2 第 3 条）。
- 基线存在时：`match >= match_min`、`blocked <= blocked_max`、`cells == 172`，任一不满足 rc=1。

### 1.2 `parity tas --frames 2400 --start 28`

```json
{
  "schema": 1, "tool": "tas", "rc": 0, "start": 28, "frames": 2400,
  "compare": {
    "first_divergence": {"frame": 467, "field": "$0405", "offset": 5,
                          "emu": 0, "rust": 64, "diff_bytes": 5},
    "compared": 2362, "diverge_frames": 1917
  },
  "coverage": {"compared": 2375, "rust_missing": ["…25 项…"]},
  "deterministic": true,
  "detail": {"baseline": "absent"}
}
```

- `start != 28` 直接 rc=2（#356 §1.2 第 4 条）。
- 基线存在时：首分歧帧只许后移、`rust_missing` 必须是基线集合的子集；违反 rc=1。
- **只读 `compare`/`coverage`**；`compare.compared=2362` 与 `coverage.compared=2375`
  的差异原样透传并在本节注明，不在包装层「修正」（#356 §1.2 第 1 条）。

### 1.3 `parity audio`

```json
{
  "schema": 1, "tool": "audio", "rc": 0, "pass": true,
  "asserts": [
    {"id":"region_bgm","window":"520-700","rms":2394.49,"peak":12429,"nonzero":0.9997,"pass":true},
    {"id":"jump_sfx","window":"600-620","rms":876.154,"peak":2609,"nonzero":1.0,"pass":true},
    {"id":"item_bgm_return","window":"820-1000","rms":2413.98,"peak":6953,"nonzero":0.9993,"pass":true}
  ],
  "detail": {"baseline": "absent"}
}
```

- 任何一条断言失败 rc=1；`audio_gate` 未产出 JSON（缺可执行文件/WAV）=rc2。
- 基线存在时断言 id 集合必须与基线完全相等（新增/删除都 rc=1，迫使写阈值理由）。

### 1.4 `parity all`

顺序跑 audio → l4 → tas，返回
`{"schema":1,"tool":"all","rc":max(...),"audio":{…},"l4":{…},"tas":{…}}`。
耗时：audio≈3s、l4≈440s、tas≈2–4min（本卡实测见 §2）。

## 2. 三条真实命令实跑（A 级，本卡）

```bash
python3 tools/parity.py audio --json-out /tmp/p360-audio.json   # rc=0
python3 tools/parity.py l4    --json-out /tmp/p360-l4.json      # rc=0
python3 tools/parity.py tas   --json-out /tmp/p360-tas.json     # rc=0
```

| 件 | 关键读数 | rc |
|---|---|---|
| audio | 3 条断言全 PASS（rms 2394.49 / 876.15 / 2413.98） | 0 |
| l4 | cells=172、match=22、diff=150、blocked=0、judge=`inner224-palette-remap` | 0 |
| tas | 首分歧 f467 `$0405` 5B（emu0/rust64）、compared=2362、diverge=1917、deterministic=true、rust_missing=25 | 0 |

音频逐条值（/tmp/p360-audio.json）：`region_bgm rms=2394.49 peak=12429 nonzero=0.9997`、
`jump_sfx rms=876.154 peak=2609 nonzero=1.000`、`item_bgm_return rms=2413.98 peak=6953 nonzero=0.9993`。

三件当前均为 `"baseline":"absent"`——本卡按卡面硬约束不创建基线文件；判定降级为
「只输出观测值 + rc0」。基线文件由后续接入卡按 #356 §2 创建。

## 3. 已知缺口（如实透传，不在本卡修）

1. TAS `compare.compared`(2362) 与 `coverage.compared`(2375) 不一致；包装层不合并，只透传。
2. TAS `compare.coverage_note` 文案仍写「缺 11 帧」；`coverage.rust_missing` 实际 25 项。
   本卡不用该文案做判定（只用集合子集规则），基线建立时需一并修文案。
3. `parity all` 的 L4/TAS 为慢层，适合里程碑/CI，不适合每次 `check`；
   `check` 默认仍不调用本工具。
4. 音频 JSON 目前只覆盖 `audio_gate.sh` 的三条断言；三区门禁 `audio_gate_regions.sh`
   未加 `--json-out`（#356 §1.1 未要求，后续若要并入基线再加）。

## 4. 复跑

```bash
python3 tools/parity.py audio --json-out /tmp/p360-audio.json
python3 tools/parity.py l4    --json-out /tmp/p360-l4.json
python3 tools/parity.py tas --frames 2400 --start 28 --json-out /tmp/p360-tas.json
python3 gates/cli.py check
```
