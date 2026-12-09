# L4 R3 三格实现：结论=无可实现（#460，按 #457 规格）

日期：2026-12-09　HEAD：当前主干
判据来源：`docs/spec/l4-r3-fix-plan.md`（#457，draft for verifier）

## §0 结论

`#460` 卡面「R3 三格 409px，做成 diff=0」的前提已被 `#457/#459` 推翻：**三格全部是 R2（1 帧相位/采集相位），R3=0 格，没有可落的 Rust 变更**。
按卡面硬做只能靠改采集相位或按截图硬编码（坐标/字模），那会把相位差固化成逻辑补丁，违反「禁按帧号/奇偶特判」与「零容差」。

## §1 当前读数（gen4，可复跑）

```bash
python3 tools/l4_fceux_judge.py --ref-dir shots_fceux/gen4 --out /tmp/m460.json
# 总：{"cells":172,"match":21,"diff":151,"blocked":0}
```

| 格 | 当前 diff_px | 判定 | 依据 |
|---|---|---|---|
| `case-password-justin` f700 `mid-1` | 71 | R2 相位 | 两侧 `$699A..` 字符逐字节同 `13 1E 1C 1D`（JUST）；参考 cursor(4,1,12) @f700，Rust 在 f701 才同值（spec §2） |
| f1100 `mid-4` | 90 | R2 相位 | 两侧 12 字符全同 `JUSTIN BAILEY`；cursor 列 emu=11@f1100 / Rust=11@f1101（spec §3） |
| f2390 `spawn-t20s` | 248 | R2 相位 | `$030D y=110`/`$030E x=128` 逐帧同值；`$0304`(animDelay) 序列 Rust 整体早 1 帧（spec §4） |

三格合计 **409px**，与卡面一致；但差的是**同一序列错一帧**，不是值不同。

## §2 为什么不实现

- `title/mod.rs` 的 CharSelect/cursor 门控（FC bit3）与 `ui` 的字模/光标逻辑在两侧已逐字节同；
  改成「提前 1 帧」等于给 cursor 加一个 1 帧提前量——这是按帧数的相位补丁，后续 FC 对齐（#456/#458 已证明 boot 需多帧状态机）一变就会再次错位。
- f2390 的 `$0304` 是动画延迟计数（4 帧周期 `1→4→3→2`），Rust f2390 值 = FCEUX f2391 值；改它同样属于相位。

## §3 建议

1. **取消/改写 #460**：本卡按否证收；不要动 `title/`、`ui/`。
2. 另开一张**只改文档**的卡：把 `docs/findings/l4-gen4-classification.md` 的 R3=3/R4=1 更正为 R3=0/R4=0（R2=137），保留 `#457/#459 推翻` 指针，避免后续会话继续误开实现卡。
3. `f467 $0405` 5B / C0C5exec +12 属 boot 多帧结构差，按 #458 建议单独立设计卡，不塞进本卡。

## §4 复算命令

```bash
python3 tools/l4_fceux_judge.py --ref-dir shots_fceux/gen4 --out /tmp/m460.json
python3 - <<'PY'
import json; m=json.load(open('/tmp/m460.json'))
for r in m['rows']:
    if 'password' in r['case']:
        for c in r['cells']:
            if c.get('frame') in (700,1100,2390):
                print(c['frame'], c['diff_pixels'])
PY
```
