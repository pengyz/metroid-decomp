# #580 击中敌音效请求链：ROM 链与 Rust 缺口

## 1. ROM 链（A 级）

- 入口例程：`SFX_EnemyHit ; 07:CBB0`（`refs/m1disasm/SRC/prg7_engine.asm:2604-2606`）
  `lda #sfxSQ1_EnemyHit ; bne SetSFXSQ1InitFlag`。
- 位值：`sfxSQ1_EnemyHit = %00000100`（`refs/m1disasm/SRC/constants.asm:159`）
  ⇒ 置 `$0681 |= 0x04`（`SetSFXSQ1InitFlag`: `ora $0681 / sta $0681`）。
- 唯一命中派发点：`07:F589`→`07:F59D/:F5A2/:F5A7`（`prg7_engine.asm:11095-11113`）：
  `ReadTableAt968B and #$0C`：`0x0C`⇒`SFX_MetroidHit`（Tri $20）、`0x04`⇒`SFX_EnemyHit`、
  `0x08`⇒`SFX_BigEnemyHit`（Tri $04）、其余（$00）⇒`SFX_EnemyHit`；
  miniboss（`Temp0A & $40`）先走 `SFX_BossHit`。
- 另一入口：`UpdateMellow_Explode 07:FCBA` → `jmp SFX_EnemyHit`（`:12506`）。

## 2. 先红（命令与读数）

```
grep -rn "or_sfx_sq1_init(0x04)" crates/legacy-core/src
# → 只命中 samus/handler.rs:419（SFX_WaveFire 的 0x04，非 EnemyHit）
grep -rn "F59D\|F5A2\|F589\|968B" crates/legacy-core/src/enemy/*.rs | grep -i hit
# → 无 07:F589–F5AA 的伤害派发实现
```
即：**Rust 没有 `$0681 & 0x04` 的请求写点**，也没有 968B 的 hurt 派发（该段在 `enemy/` 未移植）。

## 3. 结论（缺口不在「补一行写点」）

卡面第 3 条要求「在命中/死亡分支补写点」。但实测 HEAD 上不存在这个分支：
07:F589–F5AA 的 `ReadTableAt968B and #$0C` 派发整段缺席，命中伤害走的是另一条路径
（本卡不改）。在没有命中派发的前提上补 `or_sfx_sq1_init(0x04)`，只会变成
「每帧/每次碰撞都重复请求」或「永不触发」，无法满足第 4 条「命中帧出现且不误触」。

## 4. 建议（供 PMO 裁）

- 甲：先开「07:F589–F5AA hurt 派发移植」卡（写面 `enemy/`），本卡顺延；
- 乙：把本卡改为「在**已有**命中结算点（由该卡指定文件:行）补 `0x04`」，我按它先红后绿。

## 5. 边界

crates 零改动；仅本文件。
