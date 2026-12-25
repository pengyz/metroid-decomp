# title intro diff — intro-tas

| 项 | 值 |
|---|---|
| fceux | `/tmp/p3_base/intro-tas.p` |
| modern | `/tmp/p3_modern/intro-tas.p` |
| frames | 452（ok=450 accepted=2 diff=0 missing=0） |
| accept-frames | 19,29 |

## 判定：PASS（450 帧一致 + 2 帧已登记例外 f19, f29；例外差异见下表，不隐藏）

| 帧 | 状态 | 差异像素 | 首个差异 (x,y) | fceux p | modern p |
|---|---|---|---|---|---|
| 19 | accepted | 48 | (80,89) | 0f | 21 |
| 29 | accepted | 13272 | (4,0) | 0f | 1c |
