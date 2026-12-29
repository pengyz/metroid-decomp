# 残留缺口收口：独立对抗复核记录

> 对象：`docs/design/residual-gap-closeout-plan.md` 的五项残留 + 三份层准入文档 + `semantic-purity` 收敛。
> 复核者：三名以证伪立场工作的独立复核 agent（不复用实施方结论，自行复算）。
> 结论：文档级失实三轮均由复核者挖出并订正；订正本身也再被复核（见「复核后订正」）。

## 摘要

| 复核者 | 对象 | verdict | 抓到的实质问题 |
|---|---|---|---|
| 第一轮 | `55b3b9db` | **partial** | ROM 指针错位（`07:F589` 实为 `07:F74B`）、`07:D1F8`→`D1F7`、不存在的门名 `platform-crate-coupling`、误称 `game-oracle`/`game-tools` 复用 `PcShell`、`case-probe-fc-north38` 从未入库、FC 根因取自被否决补丁的 trace |
| 第二轮 | `94cdb6a4` | **partial** | `residual :23` 仍写 `07:F589`（`07:F74B` 才对）、`:12` 仍写 `D1F8`（`D1F7` 才对）、`:41` m1 行号 `:4061`（`:4053` 才对）；新造假指针「`07:D348` 裸 `sta $0502`」；`cases/` 计数 22（实为 21） |
| 第三轮 | `bfc2d2b4` | **partial** | `1189 vs 1188` 应为 `1189 vs 1187`、`bank-switch §4.2` 窗口尾巴 `1202` 应为 `1205`、`interface-ization` 条件 3 与 `arith.rs` 的 ROM 例程移植仍冲突、`modern-architecture-foundation.md` 三处读数/路径（memmap 8,741→8,978、1450→1466、findings 路径层级） |

## 已证实的终态事实（可复算）

- `EnemyForceAttribs` 表长 **16 B**（`bank01:968B..969A`，统共 16 B），ROM 侧 `ReadTableAt968B`（`07:F74B`，`07:F74E lda $968B,Y`）的索引是全 8 位 ⇒ type≥16 读到相邻 `EnemyForceSpeedDelay`（`bank01:969B`）是原版行为；资产包 `count:16` 与 ROM 逐字节一致（`asset-pack` 209 段全等）。**扩表提案撤回。**
- 波束 SFX 写点 `07:D35B sta $0502,y` 与 `07:D37A sta $0500,y`，`y=$D0/$E0/$F0` ⇒ 有效地址 `$05D0-$05F2`；`TileBlasts` 占 `$0500-$05CF`（13×16 B）⇒ **基址重叠但有效地址不重叠**，两 face 边界不变。
- `layer-ledger` 问题 0（9 crate 全登记，三份层准入文档内容真实：`core-module-boundaries.md` / `architecture-refactor-plan.md` / `interface-ization-plan.md`）。
- `semantic-purity` 问题 0（hits 762→654）；改名只动词面，`cargo test -p legacy-core --lib` 1278 全绿。
- FC 会计：emu 冻结 f1188–f1205（窗口内 f1195 一次 +1）；Rust 末次自增 f1189、恢复 f1202 ⇒ **+6 = 晚 2 帧进停顿 + 早 4 帧恢复**，成因（为什么晚/早）未定界，门化属独立工卡。

## 教训

1. **hash 与行号是文档里最脆弱的断言**：三轮复核全部从指针错位入手。写文档时先 `git cat-file -t` / `sed -n` 实取，不要凭记忆。
2. **自我订正会引入新错**（第二轮那条 `07:D348` 假指针）：订正也要被复核。
3. **「约数」与「现值」要标测量树**：`core-architecture-split.md` 的 144 文件/62,380 行是 `82e35373` 快照，现值 147/63,643 —— 两者并列写，读者才不会混。
4. **口径要写可复算定义**：FC「冻结 18 帧」必须同时写「窗口含端点、内含 1 次自增」，否则下一位读者复算会得到别的数。

## 复核后订正（由复核者挖出，本记录成文后修正）

- `bank-switch-frame-accounting.md` §4.2：删「rust 每帧照常 +1」旧口径——忙等拍不跑主循环体、不自增 FC；
  seam 前基线已是 +14（`+14 是 seam 之前`），seam 内 f1188 为 +15，至 f1205/f1206 达 +20。
- 本节原先声称「到期时点无一遗留可复算错误」不成立：第三轮复核在 `bank-switch` 与该结论行各留一处可复算错误，
  均已按上条与「三轮计数对齐」修正；三轮摘要表不再写总数，直接列各项。
