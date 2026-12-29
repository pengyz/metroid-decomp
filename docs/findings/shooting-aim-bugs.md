# 射击瞄准态取证（#193）：空中「下射」与「上射连发回落」两条报障的 ROM 对照

> 结论先行：**两条报障在 ROM 与当前 Rust 里都不成立**——①ROM 根本没有「空中下射」路径
> （空中按住 DOWN + B 是**横向前射**）；②UP 按住时连按 B，aim 态恒为 `sa_PntUp(4)`，
> 每发都是向上弹，**不会回落横向**。因此本卡交付为「取证 + 契约回归测试」，不在保真期引入
> 非 ROM 行为（D4/卡面第⑤条）。

## 1. 观测口径

| 项 | 值 |
|---|---|
| 场景 | `tools/scenarios/shoot-aim-down.txt`（标题→START 进游戏，等开场闪烁后按段输入） |
| 场景 sha256 | `f3c2bfd2e8f995251ce0992fb5748bb431b95995bd6c931e7590e052fcbd671d`（`analysis/traces/shoot-aim-down.run.json`） |
| trace | `analysis/traces/shoot-aim-down.frames.jsonl`（1300 帧，`watch_range 0300-03ff iram`） |
| Rust 对照 | `game-shell-pc --headless --script /tmp/upi-rust.txt --frames 1150 --state-out /tmp/upi-rust.csv`；截图 `/tmp/upi-shots/f01063.png` |
| 地址 | Samus 槽 `$0300`：status=+0、animDelay=+4、animReset=+5、animIndex=+6、speedY=+8、speedX=+9、y=+0D、x=+0E；子弹槽 `$03D0/$03E0/$03F0` 同布局；UP=0x08、DOWN=0x04、B=0x40、A=0x80 |

**开场闪烁期陷阱**：`SamusIntro` 期间 `$0300` 是调色板值（0x14→0x24），输入被吞；本次实测
f420–f795 都处于该相位，f800 起 `status=0`。第一版场景在 f765 起跳被吞，误把「站立 + DOWN+B」
当成空中样本——已把动作窗口整体后移到 f810/f950。

## 2. 报障①「跳跃中按住下 + 射击」：ROM 无下射路径

ROM 证据（`refs/m1disasm/SRC/prg7_engine.asm`）：

- `:3576 SamusJump_CheckFire`：`B` 按下后只分两支——`Samus.animResetIndex == ObjAnim_SamusJumpPntUp(0x35)`
  ⇒ `FireSamusProjectileUpwards`；否则 `FireSamusProjectileForwards`。**没有 Downwards 分支**。
- `:3811 FireSamusProjectile`：`lda Joy1Status / and #BUTTON_UP / beq Forwards / jmp Upwards`——
  只认 UP，不认 DOWN。
- `:3468 SamusJump`：落地/水平检查/开火/岩浆跳全程不读 `Joy1Status & BUTTON_DOWN`。

emu 实测（空中 DOWN 按住 + B）：

| 帧 | Samus status | 子弹 `$03D0` |
|---|---|---|
| f810 | 2（sa_Jump） | 空 |
| f811–f820 | 2（起跳上升，y 176→145） | 空 |
| **f820 按 B（DOWN 按住）** | 2 | f821 status=1、`speedX=+4`、`speedY=0`、y=Samus.y−6 |
| f840 再按 B | 2 | f841 status=1、`speedX=+4`、`speedY=0` |
| f850 落地；f860/880 按 B | 0（Stand） | 仍 `speedX=+4/speedY=0` |

⇒ 「下射不起作用」不是 Rust 缺陷：ROM 的空中开火只有「向上（animReset=0x35）」和「向前」两径。
要让按住 DOWN + B 打出向下弹，属于 Stage B 新行为，需要单独的需求卡。

## 3. 报障②「上+A 后每次射击回落横向」：ROM 与 Rust 都保持上指

ROM 落地时不是回 Stand，而是在 `SetSamusStand` 内再转 PntUp：

```asm
; 07:CF5D SetSamusStand_NoFootstep
jsr NoHorzMoveNoDelay
sty Samus.status          ; 先写 0
lda Joy1Status
and #BUTTON_UP
bne SetSamusPntUp         ; UP 按住 ⇒ 转 sa_PntUp(4)/anim 0x27
```

emu 段B（UP 按住 f950–1300，f950 按 A 起跳，f960/f1000 空中按 B，f1060 落地后按 B）：

| 帧 | Samus status | animReset | 子弹 |
|---|---|---|---|
| f950 | 0 | 0x07 | — |
| f951 | 2（Jump） | 0x0C | — |
| f955 | 6（PntJump） | 0x35 | — |
| f961（f960 按 B） | 6 | 0x35 | `$03D0` status=1、`speedY=0xFC`、`speedX=0` |
| f983（落地帧） | **4（PntUp）** | 0x27 | — |
| f1001（f1000 按 B） | 4 | 0x27 | `$03E0` status=1、`speedY=0xFC` |
| f1061（f1060 按 B，已落地） | 4 | 0x27 | `$03D0` status=1、`speedY=0xFC` |

Rust 同输入（`/tmp/upi-rust.csv`）：f983 `status=6`，f990 起 `status=4` 并保持到 f1150；
f1063 截图 `/tmp/upi-shots/f01063.png` 显示 Samus 举臂向上、子弹在其头顶正上方。
⇒ 「每次射击回落横向」在当前树**不复现**；emu 与 Rust 的 `status` 序列逐帧一致。

**若 Human 在现网仍复现**：需要 build sha + 精确输入时序（哪一帧按 UP/A/B、是否松开 UP）。
没有该复现，无法把「一致」写成「修好」——这正是本卡不伪造成绿测试的原因。

## 4. 回归测试（本次入库，锁 ROM 契约）

`crates/legacy-core/src/samus/handler.rs` 新增 `mod tests_shoot_aim`：

1. `jump_landing_with_up_held_stays_point_up`：UP 按住落地 ⇒ status=4、animReset=0x27
   （覆盖 asm 07:CF5D 的 UP 判；旧「落地一律 Stand」只在 UP 未按时成立，见既有
   `jump_landing_always_ends_standing`）。
2. `point_up_repeated_fire_keeps_point_up_and_fires_upwards`：UP+B 连发三次 ⇒ 每次
   status 恒 4、三个子弹槽依次 `speedY=0xFC/speedX=0`。
3. `air_down_plus_b_fires_forwards_not_downwards`：空中 animReset≠0x35 + DOWN+B ⇒
   子弹 `speedX=+4/speedY=0`（钉住「ROM 无下射」，防止未来有人凭直觉加 Stage B 行为）。

`cargo test -q -p legacy-core --lib samus::handler` = **67 passed / 0 failed**。

## 5. 未覆盖与后续

- 现网复现证据（build sha/录像）缺失：报障②只能交「与 ROM 一致」结论。
- 「空中下射」若确为产品需求 ⇒ 建议开 Stage B 需求卡（会改变与 ROM 的差分一致性，
  需在大门禁里显式标注 BUG/扩展编号）。
- `$0300` 在开场闪烁期是调色板值，任何以后的采样场景都要先等 `status<=9`。

## 7. 报障②的真实根因（2026-11-29 追加）：上射 @exit 写错动画 → 姿态回落横向

前几版只对了 `status`/子弹速度，漏了**动画索引**——这正是「眼睛看到的姿态变了」而状态读数没变的原因：

- ROM `FireSamusProjectileUpwards` 的 `@exit`（`prg7_engine.asm:3952-3962`）：
  按 `SamusAccelY` 是否离地选表 `StandAimUpFireAnimTbl`（$D2E3，表值 `$26` = `ObjAnim_SamusPntUpFire`）
  或 `AimUpFireMidairAnimTbl`（$D2E5，表值 `$34` = `ObjAnim_SamusJumpPntUpFire`），
  再 `jsr LD26B`（`SetSamusNextAnim`）只写 `animIndex`/`animDelay`；若 `Samus.status == $01` 则跳过。
- Rust 旧码 `fire_samus_projectile_upwards` 末尾统一写 `set_anim_index(0x09)`（StandFire，抄的是 Forwards 的 `@exit`）
  ⇒ **每发上射都把 Samus 动画切回横向站立射姿**，下一帧 PntUp handler 才补回 0x27 ⇒ 肉眼看到「射一下弹回横向」。
- 修复（本次）：`status_raw() != 1` 时按 `accel_y() == 0` 选 `0x26`/`0x34`，写 `anim_index`+`anim_delay=0`。
- 验证（先红后绿）：单测 `point_up_repeated_fire_keeps_point_up_and_fires_upwards` 追加断言「连射期间 animIndex 不得回到 StandFire 帧 0x08-0x0A」——
  修复前实测 `ai=0x0A`（StandFire 帧）失败，修复后通过；`cargo test -p legacy-core --lib samus::handler` 67 passed。
- 视觉复核：修复后 Rust `--shot-frames 1088` 截图 Samus 为举臂上指姿态（`/tmp/upi3/f01088.ppm`）；
  emu 同场景 f1063（UP 按住连射后）同样是举臂上指（`shots/shoot-aim-down_f01063_landed-up-shot.png`）。
- 归属：#193 写面内（`crates/legacy-core/src/samus/`），未越界。
