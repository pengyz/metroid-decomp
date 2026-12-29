# SFX_SamusWalk 端口规格：`$CB96` / `$CBAC`、`$53` 节拍与最小改动

> 任务 #162。写面仅本文件；`crates/`、`tools/` 零改动。
> 证据分级：A=ROM 字节/反汇编/逐帧实测；B=调用图静态推断；C=未证实假设。
> 所有 `bank:addr` 以本仓 `rom/Metroid (USA).nes` 原字节为准（`refs/m1disasm` 只作源码定位，地址逐条用 ROM 复核）。

## 0. 结论

| # | 结论 | 级 | 证据 |
|---|---|---|---|
| 1 | `$CB96`=`SFX_SamusWalk`：把 `SFXNoiseInitFlags($0680)` 的 bit3（`0x08`）置位后返回，不直接写 APU | A | ROM `07:CB96`=`A9 08 D0 06`；`prg7_engine.asm:2578-2582` |
| 2 | `$CBAC`=`SFX_SamusJump`：置 `SFXSQ1InitFlags($0681)` 的 bit1（`0x02`） | A | ROM `07:CBAC`=`A9 02 D0 12`；`prg7_engine.asm:2588-2592` |
| 3 | 真正发声在 SoundEngine 的 noise-init 第 4 项 `SamusWalkSFXInit($B598)`：写 Noise 通道 `$400C-$400F`，软件时长 **3 帧**；硬件长度索引 3→2 单位（半帧时钟≈1 帧），实际可听≈1 帧 | A | `sound_engine.asm:156,752-763`；ROM `$B21D`=`16 7F 0B 18` |
| 4 | `$53`（WalkSoundDelay）只在 `SamusRun` 的 `samL08` 递减；`SetSamusRun(07:CC98)` 进入/重置时写 9；归零帧写 9 并 `jsr $CB96` | A | ROM `07:CC98/07:CD2E/07:CD36`；`prg7_engine.asm:2818-2935` |
| 5 | 「每 9 帧响一次」**只在连续 `samL08` 帧成立**：9→8…1→9 周期 9；任何 `SetSamusRun` 重置或跳过 `dec` 的帧都会拉长间隔 | A | 逐帧探针 `case-sfxwalk-ef`（1300 帧全采），见 §3.2 |
| 6 | Rust 现状只有占位锚且**锚错**：`handler.rs:347` push `0xCBAC`（跳），无任何 APU 写 | A | `crates/legacy-core/src/samus/handler.rs:338-352` |
| 7 | Rust 声音引擎侧已具备 walk 完整实现（`$B598` 已端口），最小改动只需在归零帧置 `$0680` bit3，不需要重写 SFX | A | `sound/hook.rs:146`、`sound/mod.rs:615`、`sound/sfx.rs:114` |
| 8 | **受伤本身不打断 walk 音效**：受伤只写 `$010F`/`isHit`/生命/击退，不改 `Samus.status`，`samL08` 继续递减；受伤音效走 Multi（SQ1/SQ2），与 walk 的 Noise 不互斥。卡面「受伤不发声」需更正 | A/B | `prg7_engine.asm:3071-3110,10500-10530`；§3.3 |
| 9 | 落地分两步：A=只改锚（账本 total 不变 81832）；B=真发声并删占位 push（该条 207→0、total→81625，必须重生成 `handler_touchlist.json`） | A/B | `data/status/handler_touchlist.json`；§5.4 |

## 1. 两条入口与通道总表

| 入口 | 地址 | 置位 | 通道 | 数据 | 长度 | 守卫 | APU 写 |
|---|---|---|---|---|---|---|---|
| `SFX_SamusWalk` | `07:CB96` | `$0680` bit3=`0x08` | Noise（ct=0） | `$B21D` | 软件 3 帧（可听≈1 帧） | 噪声通道被 Missile/Bomb/SpitFlame 占用时走 `EndNoiseSFX` | `$400C..$400F` |
| `SFX_SamusJump` | `07:CBAC` | `$0681` bit1=`0x02` | SQ1（ct=1） | `$B251` | 软件 12 帧（硬件≈11 帧） | `MusicContFlags==music_Escape(0x04)` 时静默返回 | `$4000..$4003` |

`$CB96` 所在分支（`prg7_engine.asm:2578`）：

```
SFX_SamusWalk: ; 07:CB96
    lda #sfxNoise_SamusWalk      ; $08
    bne SetSFXNoiseInitFlag      ; branch always
SetSFXNoiseInitFlag: ; 07:CBA0
    ldx #SFXNoiseInitFlags-SFXNoiseInitFlags   ; 0
SetSoundInitFlag: ; 07:CBE8
    ora $0680,x
    sta $0680,x
    rts
```

ROM 复核：`07:CB96`=`A9 08 D0 06`、`07:CBAC`=`A9 02 D0 12`。

## 2. `$CB96` 之后的执行链（SoundEngine）

### 2.1 初始化旗 → 例程索引

- 初始化旗：`SFXNoiseInitFlags=$0680`、`SFXSQ1InitFlags=$0681`（`constants_ram.asm:1145-1146`）。
- noise-init 分派表（`sound_engine.asm:152-186`）：表内第 4 项（`0x08` 位）→ `SamusWalkSFXInit($B598)`；noise-cont 第 4 项 → `NoiseSFXCont($B58A)`。
- SQ1-init 第 6 项（`0x02` 位）→ `SamusJumpSFXInit($B703)`；SQ1-cont 第 6 项 → `SQ1SFXCont($B6ED)`。
- `SoundEngine($B3B4)` 每次 NMI 调用依次跑 NoiseInit→MultiInit→TriInit→RunMusic；**末尾 `ClearInitFlags($B3D6)` 清 `$0680-$0685`**。因此同一帧多个同族 SFX 请求只会执行最先命中的一位，其余位被清掉（B 级：由装载器“取旗→取首置位→执行”结构推断）。

### 2.2 SFX 数据与 APU 寄存器

数据块（`sound_engine.asm:25-110`，基址 `$B200`）：

| 名称 | 地址 | 4 字节 |
|---|---|---|
| `SFXData@SamusWalk` | `$B21D` | `16 7F 0B 18` |
| `SFXData@SamusJump` | `$B251` | `95 8C 40 B9` |

`InitSFXData($B452)` 按 `ChannelType` 选 `LoadSFXData@Noise`（基址 `$400C`）或 `@SQ1`（基址 `$4000`），随后 `lda (SFXDataPtr),y / sta (APURegisterPtr),y` 连写 4 字节（`sound_engine.asm:470-512`）。落地写序：

| 帧序 | 寄存器 | walk 值 | 含义（NES APU 标准位域） |
|---|---|---|---|
| 1 | `$400C` NOISE_VOL | `$16` | `--LC VVVV`：L=0（长度计数使能，未冻结）、C=1（恒定音量）、音量=6 |
| 2 | `$400D` 未使用 | `$7F` | 写入但不参与发声 |
| 3 | `$400E` NOISE_LO | `$0B` | 噪声模式位7=0、周期索引 11 |
| 4 | `$400F` NOISE_HI | `$18` | 长度索引=`$18>>3`=3（长度表[3]=2 单位），低 3 位忽略 |

jump 对照：`$4000=$95`（duty=2、L=0 长度计数使能、C=1 恒定音量、音量=5）、`$4001=$8C`（sweep 开）、`$4002=$40`、`$4003=$B9`（长度索引=`$B9>>3`=0x17=23，长度表[23]=22 单位）。两条通道的 L 位都是 0：长度计数器在工作，不是“冻结”。

> 长度表是 NES APU 标准 32 项表（index 3→2，index 23→22）；长度计数器由帧序列器半帧时钟驱动（120 Hz），所以 **长度单位不是“帧”**：2 单位≈16.7 ms≈1 NTSC 帧，22 单位≈0.18 s≈11 帧。

walk 在 Noise 上没有 sweep 寄存器；音高只由 `$400E` 的周期索引决定，无软件滑音（本函数不写 `$400E` 第二次）。

### 2.3 时长、停声与守卫

`SamusWalkSFXInit($B598)`（`sound_engine.asm:752-763`）：

```
SamusWalkSFXInit:
    lda SFXNoiseContFlags
    and #sfxNoise_MissileLaunch|sfxNoise_BombExplode|sfxNoise_SpitFlame
    bne EndNoiseSFX@RTS
    lda #$03
    ldy #<SFXData@SamusWalk.b
    bne GotoInitSFXData
```

- **软件时长 = 3 帧**：`InitSFXData` 存 `SFXNoiseLength[0]=3`、置 cont 旗、清 frame/var，播放从**下一次 SoundEngine 调用**开始（本帧 NMI 已经跑过 SoundEngine，见 §2.4）。之后两次 NMI 由 `NoiseSFXCont($B58A)` 只做 `IncrementSFXFrame`；第 3 次数到长度 → `EndNoiseSFX`：清 current/cont 旗、`NOISE_VOL←$10`。这一段指 **$0660/$0688 的软件计数**。
- **硬件可听窗 ≠ 3 帧**：`$400F` 把长度计数器装 2 单位，L=0 未冻结；半帧时钟 120 Hz 下 2 单位≈16.7 ms≈**1 个 NTSC 帧**，噪声通道在软件第 3 次写 `$10` 之前就已被长度计数器静音。⇒ 实际可听≈1 帧；软件 `$10` 是写到已静音的通道上。
- jump 对照：`$4003` 装 22 单位≈0.18 s≈**11 帧** < 软件 12 帧，硬件先截断 ⇒ jump 实际可听≈11 帧。两条通道的“软件时长/可听时长”必须分列，不能互相套用。
- **守卫路径不是“静默返回”**：`bne EndNoiseSFX@RTS` 会先清旗并把 `NOISE_VOL` 写 `$10`，即把正在响的噪声 SFX 一并关掉。Rust 当前 `samus_walk_sfx_init` 守卫只返回空事件（`sound/mod.rs:615-621`），**不写 `$400C=$10`、不清旗**，这是端口后仍会留下的行为差（A 级 asm 对 B 级 Rust 现状）。
- 同族守卫值：`sfxNoise_MissileLaunch|BombExplode|SpitFlame`；Rust 注释写作 `0x20|0x10|0x04`，与 `constants.asm` 位值一致。

### 2.4 调度相位

`SoundEngine` 在 NMI 内、游戏主循环之前执行（`prg7_engine.asm:233-247`；Rust `frame/nmi.rs:247`）。`$53` 归零发生在主循环的 `samL08`，所以：

- 帧 f 主循环置 `$0680` bit3；
- 帧 f 的 NMI 已经过去，真正 `$B598` 与 APU 写在**帧 f+1 的 NMI**；
- 声音起始比“听到的步点”晚 1 个更新，但 `$53` 计数本身仍在 f 帧归零。

规格要求实现者保留这个 1 帧调度延迟（不要在 `walk_sound_tick` 内直接写 APU）。

## 3. `$53` 节拍：调用点与逐帧证据

### 3.1 代码路径

```
SetSamusRun: ; 07:CC98
    lda #$09
    sta WalkSoundDelay     ; $53 = 9（进入跑动/转身重置）
    ...
samL08: ; 07:CD2B
    jsr SamusRun_SetAnim   ; 动画改变时 pla/pla + jmp（跳过下面 dec）
    dec WalkSoundDelay     ; 07:CD2E  C6 53
    bne samL09
    lda #$09
    sta WalkSoundDelay
    jsr SFX_SamusWalk      ; 07:CD36  20 96 CB
samL09:
```

ROM：`07:CD2E`=`C6 53 D0 07 A9 09`，`07:CD36`=`20 96 CB`。

要点：

- `$53` 的**唯一递减点**是 `07:CD2E`；唯一写 9 的点是 `SetSamusRun(07:CC98)` 与归零分支。
- `SamusRun_SetAnim` 在动画改变（起跑、转向、上下瞄准切换）时执行 `pla/pla / jmp SetSamusData_3FrameAnimDelay`，**跳过 `dec`**，该帧不消耗节拍。
- 归零分支先写 9 再调用 SFX；同样一帧只发一次。
- `SamusOnElevator` 非零时跳过 `SetSamusRunAccel`，但仍落到 `samL08`，所以电梯上移动也会按 9 帧触发（B 级：由分支结构直接读出）。

### 3.2 逐帧证据（A）

探针：`/tmp/case-sfxwalk-ef.txt`，`sample_point endFrame`（每帧采样），`press 310/350 start`、`hold 910-1300 left`、`watch 0053/001D/001E`；输出 `analysis/traces/case-sfxwalk-ef.frames.jsonl`（1300 行 = 1300 帧）。

| 帧段 | `$53` | 事件 |
|---|---|---|
| 900–910 | 0 | 未进入跑动（Stand 不执行 `samL08`） |
| 911–917 | 9,9,9,9,9,9,9 | 连续 `SetSamusRun` 重置（起跑过渡） |
| 918–925 | 8,7,6,5,4,3,2,1 | 逐帧 `dec` |
| **926** | **9** | 首次归零触发：写 9 + `jsr $CB96` |
| 927–928 | 9,9 | 再次重置（未消耗节拍） |
| 929–936 | 8…1 | 逐帧 `dec` |
| **937** | **9** | 第二次触发（距 926 = **11 帧**，因 927/928 两次重置） |
| 938–945 | 8…1 | 连续跑动 |
| **946** | **9** | 第三次触发（距 937 = **9 帧**） |
| 947–952 | 8,7,6,5,4,3 | 跑动 |
| 953–970 | 3,3,…,3 | **冻结**：`SamusRun_SetAnim` 尾跳/其它 handler，18 帧未执行 `dec` |
| 971–972 | 2,1 | 恢复递减 |
| **973** | **9** | 触发（距 946 = 27 帧，冻结所致） |
| 974–981 / **982** | 8…1 / 9 | 周期 9 |
| 983–990 / **991** | 8…1 / 9 | 周期 9 |
| 992–999 / **1000** | 8…1 / 9 | 周期 9 |

结论（对卡面问题的直接回答）：

1. **稳定连续跑动时，周期 = 9 帧**（9 个计数值：9,8,…,1 后归零帧再写 9；触发间隔 9）。
> 本探针中 927/928 的两次 `$53=9` 重置来自起跑过渡（`SetSamusRun` 连续两帧进入），不是受伤分支；受伤不改 `Samus.status`，见 §3.3。

2. **“每 9 帧”不是墙钟保证**：`SetSamusRun` 重置会把触发推后（示例 926→937 = 11 帧）；`SamusRun_SetAnim` 尾跳或其它状态 handler 会让 `$53` 冻结（示例 953–970 = 3 共 18 帧），触发间隔拉长到 27 帧。
3. 静止时 `SamusStand` 不执行 `samL08`，`$53` 保持最后值，**不会响**；跳跃、滚球、point-up、死亡、过门各自 handler 均不经过 `samL08`（B 级：handler 分派表 + 各例程无 `dec $53`）。

### 3.3 受伤 / 死亡 / 过门 / 静止对照（对卡面「何时不发声」的逐项回答）

| 情形 | 是否执行 `samL08`/递减 `$53` | 是否可能发声 | 依据 |
|---|---|---|---|
| 静止（`SamusStand`） | 否 | 否（但落地瞬间 `SetSamusStand` 会单独 `jsr $CB96`，不经过 `$53`） | `prg7_engine.asm:3359-3366` |
| **受伤** | **是**（只要 status 仍是 Run） | **是**；受伤音效走 Multi 的 SQ1/SQ2，与 Noise 的 walk 可同时响 | `CheckHealthStatus 07:CDFA`（`prg7_engine.asm:3071-3110`）只写 `SamusInvincibleDelay/$010F/isHit/speedY/health`，不改 `Samus.status`；`SamusHurt010F` 无读者在 `samL08` 链 |
| 死亡 | 否 | 否 | 死亡 handler 不经过 `samL08`（B 级：handler 分派表与例程体） |
| 过门 | 否 | 否 | `SamusDoor` handler 不经过 `samL08`（B 级） |
| 跳跃 / 滚球 / point-up | 否 | 否（各自 handler） | `SamusJump/SamusRoll/SamusPntUp` 分支 |
| 电梯上移动 | **是**（`SamusOnElevator` 只跳过加速） | 是 | `prg7_engine.asm:2923-2928` |

结论：卡面把「受伤」列为不发声条件不成立。受伤只改变 `isHit`/`$010F`/击退与生命，`Samus.status` 仍是 Run 时 `$53` 照常递减、walk 照常触发；真正会压掉 walk 的是 §2.3 的 Noise 占用守卫（Missile/Bomb/SpitFlame），不是受伤。

### 3.4 第二个调用点：`SetSamusStand(07:CF55)`

```
SetSamusStand: ; 07:CF55
    lda SamusAccelX
    bne SetSamusStand_NoFootstep
    jsr SFX_SamusWalk        ; 落地/站立瞬间的同一条 SFX
SetSamusStand_NoFootstep: ; 07:CF5D
    ...
```

- 该调用**不看 `$53`、也不重置 `$53`**；它是落地步声，与跑动节拍独立。
- Rust 现状 `handler.rs:1195-1198` 是空 `if accel==0 {}` 占位，连 `DIVERGENCES` 都不记。
- 端口 walk SFX 时必须同时接这一处，否则“跑动步声有了、落地步声没有”。本卡只给规格与改动点，落地归后续实现卡。

## 4. Rust 现状

### 4.1 `handler.rs` 现状（A）

```rust
// crates/legacy-core/src/samus/handler.rs:338
const WALK_SOUND_DELAY: u16 = 0x0053;

// :340-352
fn walk_sound_tick(mem: &mut Manager) {
    let addr = WALK_SOUND_DELAY;
    let wd = mem.read_ram(addr);
    if wd.wrapping_sub(1) == 0 {
        mem.write_ram(addr, 0x09);
        crate::frame::DIVERGENCES.with(|d| d.borrow_mut().push(0xCBAC)); // ← 锚是 Jump
    } else {
        mem.write_ram(addr, wd.wrapping_sub(1));
    }
}
```

- 调用点：`handler.rs:289`（`samL08` 段 `:280-291`），先 `samus_run_set_anim`，返回 false 才 `walk_sound_tick`；`:289-291` 与 asm 的 `pla/pla` 尾跳一致。
- `set_walk_sound_delay(mem,0x09)` 由 `set_samus_run`（`:613`）调用，对应 `07:CC98`。
- 单测：`tests_walk_sound_delay`（`:2263-2302`）钉了递减、归零重载、不碰 `$010F`；没有断言 `$0680`（因为当前根本没有声音写入）。

### 4.2 声音引擎侧已具备的能力（A）

| 环节 | 位置 | 状态 |
|---|---|---|
| 每帧调 SoundEngine | `frame/nmi.rs:247` | 已接 |
| noise-init 分派 `$0680` | `sound/hook.rs` `LOADER_MAP`（`0xB31B` 链） | 已接 |
| `$B598` 处理函数 | `sound/hook.rs:146` → `sound::samus_walk_sfx_init` | 已实现 |
| 软件 3 帧 / 数据 `$B21D` | `sound/mod.rs:615-622` | 已实现（硬件长度另算，见 §2.3） |
| 写 APU/清表 | `sound/sfx.rs:114 sfx_data_init` | 已实现 |
| noise-cont `$B58A` | `sound/hook.rs:191` | 已接 |
| 置位 API | `sound/hook.rs:25 set_sfx_noise_init(mem, bit)` | 已存在 |

⇒ 缺的只是“归零帧把 bit3 置进 `$0680`”这一行调用。SFX 数据、长度、APU 写序、停声都已由既有实现覆盖，不需要在本卡重写算法。

### 4.3 现状差（按影响排序）

1. **占位锚错**：`0xCBAC` 是 `SFX_SamusJump`；walk 应记 `0xCB96`。
2. **无声音**：归零帧只 push 记账，不置 `$0680` bit3，也没有 APU 写。
3. **落地步声缺失**：`SetSamusStand(07:CF55)` 的 walk 调用是空占位。
4. **守卫路径不完整**：`samus_walk_sfx_init` 守卫应执行 `EndNoiseSFX`（清旗 + `NOISE_VOL=$10`），现在只返回空事件。
5. `zero_page_extra_face.rs:41` 把 `$53` 同时命名为 `SPAN_DOOR_STATUS`，与 `WalkSoundDelay` 冲突；属命名面，不在本卡写面，登记为遗留项。

## 5. 最小改动规格

### 5.1 Step A：只修正记账锚（不改行为）

```rust
// handler.rs:347
- crate::frame::DIVERGENCES.with(|d| d.borrow_mut().push(0xCBAC));
+ crate::frame::DIVERGENCES.with(|d| d.borrow_mut().push(0xCB96));
```

效果：`handler_touchlist` 的条目地址从 `0xCBAC` 变 `0xCB96`，`n_events=207` 与 `total_events=81832` **不变**；L4 像素矩阵不变。地址键变了，旧条目会被判缺，必须重生成：先 `python3 tools/l4_diff_run.py run-all` 产新 sidecar，再 `python3 tools/handler_touchlist.py --write --reason "#162 StepA 锚 0xCBAC→0xCB96"`（不加 `--reason` 会被拒）。

### 5.2 Step B：真发声（推荐与 Step A 同卡落地）

在归零分支置位，而不是直接写 APU：

```rust
if wd.wrapping_sub(1) == 0 {
    mem.write_ram(addr, 0x09);
    crate::sound::hook::set_sfx_noise_init(mem, 0x08); // sfxNoise_SamusWalk
}
```

- 位值 `0x08` 来自 `constants.asm:149`；建议在 `sound` 模块加具名常量（如 `SFX_NOISE_SAMUS_WALK`），避免裸立即数。
- 不要在 `walk_sound_tick` 里写 `$400C-$400F`：发声由 `frame/nmi.rs:247` 的 SoundEngine 在下一帧完成，保持 1 帧调度相位（§2.4）。
- `samus_walk_sfx_init` 的守卫路径需要补 `EndNoiseSFX` 语义（`clear_current_sound_flags_and_cont_flags` + `NOISE_VOL=$10`）；若不在本卡做，必须在实现卡明确保留这条已知差。

### 5.3 Step C：落地步声（同一条 SFX）

```rust
// handler.rs:1194-1198
pub fn set_samus_stand(mem: &mut Manager) {
    if mem.read_ram(crate::ram_map::SAMUS_ACCEL_X) == 0 {
        crate::sound::hook::set_sfx_noise_init(mem, 0x08);
    }
    set_samus_stand_no_footstep(mem);
}
```

该路径**不得**触碰 `$53`（asm 只 `jsr $CB96`，不重载计时）。

### 5.4 Step D：账本与门禁

| 动作 | `handler_touchlist` | L4 像素 |
|---|---|---|
| A：只改锚 | 条目 `0xCBAC`→`0xCB96`，`n_events=207`，`total=81832` | 不变 |
| A+B/C 但**保留**占位 push | 条目仍 207、total 81832（但 push 已不代表未端口，属账本失真） | 不变 |
| A+B/C 且**删除**占位 push | 该条 0，`total=81625`；必须 `l4_diff_run.py run-all` 后 `handler_touchlist.py --write --reason ...` 重生成 | 不变 |

推荐：删除占位 push 并把基线更新到 81625；如果验收要求“total 不变”，则只能做 Step A，B/C 另开实现卡并同步账本。**卡面“实现后 total 仍 81832”只在 Step A 口径成立**，这一点必须让验收方看到。

## 6. 可证伪预测

| # | 预测 | 否证判据 |
|---|---|---|
| P1 | Step A 后 `handler_touchlist.json` 中 `0xCB96` 的 `n_events=207`、`total_events=81832`；`0xCBAC` 条目消失 | 出现两个地址或 total≠81832 ⇒ 有第二处 push 被漏改/重复计数 |
| P2a（软件层） | Step B 后连续跑动时，每 9 帧出现一次 `$0680` bit3；`$0660` 噪声长度=3，init+2 次 cont 后 `$400C←$10` | 触发帧不置位、长度≠3、cont 次数≠2 ⇒ 接错入口/数据/长度 |
| P2b（APU 可听层） | walk 的 Noise 实际可听窗≈1 帧（长度计数器装 2 单位 @120 Hz）；jump 的 SQ1 可听窗≈11 帧（22 单位先于软件 12 帧截断） | 若音频采集显示 walk 仍响≥2 帧，或把软件 3 帧当可听窗 ⇒ 长度/时钟口径错 |
| P3 | Step B/C 不改变 L4 像素矩阵（没有任何 PPU 写） | 任一 L4 格像素变化 ⇒ 声音路径误写 PPU/时序被打断 |
| P4 | 守卫命中（Missile/Bomb/SpitFlame 噪声在响）时，触发帧**不播放 walk**，且 `$400C` 被写 `$10`、`$0688` 的对应位清零 | 守卫命中却仍听到 walk，或 `$400C` 未关 ⇒ 守卫/EndNoiseSFX 实现错 |
| P5 | `$53` 序列在连续跑动段恒为 `9,8,7,6,5,4,3,2,1,9`（周期 9）；出现重置帧时周期拉长 | 出现 10/8 周期或静止时也递减 ⇒ `dec` 被放到了错误的 handler |
| P6 | 跑动中受敌伤后，`$53` 仍继续递减并在 9 帧边界触发 walk；同一窗口内 Multi 的 SQ1/SQ2 受伤音效也在响 | 受伤后 `$53` 冻结或 walk 不再触发 ⇒ 受伤被错误地当成 handler 切换 |

## 7. 复跑命令

```bash
# 1) ROM 字节复核
python3 - <<'PY'
d=open('rom/Metroid (USA).nes','rb').read()[16:]
b7=d[7*0x4000:]
for a in (0xCB96,0xCBAC,0xCD2E,0xCD36):
    print(hex(a), b7[a-0xC000:a-0xC000+6].hex(' '))
print('walk data', d[0xB21D-0x8000:0xB21D-0x8000+4].hex(' '))
PY

# 2) 逐帧节拍探针（每帧采样）
python3 tools/scenario_run.py run /tmp/case-sfxwalk-ef.txt

# 3) 统计触发间隔
python3 - <<'PY'
import json
rows=[json.loads(l) for l in open('analysis/traces/case-sfxwalk-ef.frames.jsonl')]
seq=[(r['f'],r['w']['WalkSoundDelay']) for r in rows]
trig=[f for (pf,pv),(f,v) in zip(seq,seq[1:]) if v==9 and pv==1]
print('triggers',trig,'gaps',[b-a for a,b in zip(trig,trig[1:])])
PY

# 4) 账本与门禁
python3 tools/l4_diff_run.py run-all          # 产新 sidecar
python3 tools/handler_touchlist.py --write --reason "#162 重生成"  # Step A/B 后按实际 push 地址
python3 gates/cli.py check
```

## 8. 边界（本卡不做）

- 不实现 `SFX_SamusJump` 的音乐/SQ1 抢占细节；只把 `$CBAC` 作为“锚错”的对照证据。
- 不实现音乐引擎对 Noise 通道的复用策略；walk 的守卫只覆盖 ROM 的三个噪声 SFX 位。
- 不验证真实音频波形/混音；只以 APU 寄存器写序与 SoundEngine 调用次数为判据。
- 不修改 `crates/`、`tools/`、`oracle/`；落地卡需要另行 claim 并跑 L4/trace 门禁。
- `$53` 与 `SPAN_DOOR_STATUS` 的命名冲突只登记，不在本卡改名。

## 9. 证据清单

| 证据 | 位置/命令 |
|---|---|
| `$CB96`/`$CBAC` 入口字节 | `rom/Metroid (USA).nes` bank7 `0xCB96=A9 08 D0 06`、`0xCBAC=A9 02 D0 12` |
| `$53` 递减/重载/调用 | ROM `0xCD2E=C6 53 D0 07 A9 09`、`0xCD36=20 96 CB` |
| SFX 数据 | ROM bank0 `0xB21D=16 7F 0B 18`、`0xB251=95 8C 40 B9` |
| 分派表 | `refs/m1disasm/SRC/sound_engine.asm:152-186` |
| 守卫/长度 | `refs/m1disasm/SRC/sound_engine.asm:752-763,1005-1035` |
| 逐帧节拍 | `analysis/traces/case-sfxwalk-ef.frames.jsonl`（1300 行，`sample_point endFrame`） |
| Rust 现状 | `crates/legacy-core/src/samus/handler.rs:338-352,1193-1198` |
| Rust 声音实现 | `crates/legacy-core/src/sound/hook.rs:25,146,191`；`sound/mod.rs:615,768`；`sound/sfx.rs:114` |
| 账本现状 | `data/status/handler_touchlist.json`：`0xCBAC` 207、`total_events=81832` |
