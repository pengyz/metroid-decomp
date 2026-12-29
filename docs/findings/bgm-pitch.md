# #271 sound 层音高与分轨：定界报告（rev1）

结论先行：
1. **同输入逐帧对比，前 467 帧寄存器面完全一致**（700/1200 帧 `$0600-$0617` 与 `$0630-$0637` 全等），不存在「SQ1/TRI 被派成低音长音」的独立缺陷；#269 的「两端不同音乐」来自**两边输入不同**（Rust 用 START→Brinstar 脚本，emu 用 lordtom gameplay），互相关 0.0027 无意义。
2. 真正的分歧在 **f467 的换曲**：同一 `MusicInitIndex=$07`（Brinstar），emu 的 `$0630-$0637`=`00 b0 57 b0 c1 b0 2b b1`（流基址 $B000/$B057/$B0C1/$B12B），Rust=`00 01 00 03 00 05 00 07`（$0100/$0300/$0500/$0700，不是任何乐流地址）。⇒ Rust 拿到的曲头流指针是**错的副本**，四通道因此 `stream=None`、不推进，寄存器停在上一首的旧音高（73.4/109.9 Hz）。
3. 根因候选（A 级事实 + B 级推论）：A 级=同曲号下 emu 运行时 `$0630-$0637` 确为 `$B000/$B057/$B0C1/$B12B`，而 Rust 为 `$0100/$0300/$0500/$0700`，Rust 的四个基址不可能解析出流；B 级=ROM 里同一 Brinstar 曲头另有字节 `0b ff 00 02 03 00 b0 57 b0 c1 b0 2b b1` 的副本，而资产包中该曲头为 `0b ff 00 02 03 00 01 00 03 00 05 00 07`，故「包取了非执行副本」是当前最合理解释，需 game-data 卡用「哪份副本被执行」做最终确认。`crates/legacy-core/src/sound/` 只是忠实读取包数据，合成器与通道分配本身未发现缺陷。

## 1. 复现命令（真实产物）

```bash
# emu：同一输入 1200 帧，逐帧落 $0600-$06FF
cat > /tmp/sc271b.txt <<'EOF'
name case-audio271
frames 1200
snapshot none
inputlog movies/lordtom-metroid-100p.inputlog
watch_range 0600-06ff music
capture 1190 end
EOF
python3 tools/scenario_run.py run /tmp/sc271b.txt
# → analysis/traces/case-audio271.frames.jsonl（每行 {"f":N,"w":{"music":"...512 hex"}}）

# Rust：同输入 1:1 脚本（inputlog p1 字节 → 键名；位序 R=01 L=02 D=04 U=08 START=10 SELECT=20 B=40 A=80）
python3 - <<'PY'
lines=[l.strip() for l in open('movies/lordtom-metroid-100p.inputlog') if l.strip() and not l.startswith('#')]
names=[('RIGHT',1),('LEFT',2),('DOWN',4),('UP',8),('START',16),('SELECT',32),('B',64),('A',128)]
out=[]
for i,l in enumerate(lines[:1200]):
    v=int(l.split()[0],16); ks=[n for n,b in names if v&b]
    out.append(f"{i+1}-{i+1} {'+'.join(ks) if ks else 'NONE'}")
open('/tmp/lt1200.script','w').write("\n".join(out)+"\n")
PY
# 探针（临时、未提交）：frame/nmi.rs::sound_engine 每帧打印 $0600-$0647
./target/debug/game-shell-pc --headless --frames 1200 --script /tmp/lt1200.script 2>&1 | grep '^PROBE'
```

## 2. 读数

| 项 | emu | Rust | 判 |
|---|---|---|---|
| f1–f466 `$0600-$0617` | 周期字节 | **逐帧全等** | 一致 |
| f5 起 `$0640-$0643` | 53/6f/53/6f | 54/70/54/70 | 已知 init 相位差 1（#256） |
| f467 `$0630-$0637` | `00b057b0c1b02bb1` | `0001000300050007` | **分歧（本卡根因）** |
| f467 `$065E` | 07 | 07 | 同曲号 |
| 全 1200 帧周期/基址相等帧数 | — | 700/1200 | 分歧从 f467 起 |

曲头字节对照（ROM vs 资产包）：

- ROM 执行副本（bank1 侧，`$BD31` 窗口）：`0b ff 00 02 03 00 b0 57 b0 c1 b0 2b b1`
- `assets/metroid.pack` 中该曲头：`0b ff 00 02 03 00 01 00 03 00 05 00 07`

## 3. 为什么 #269 会判成「两端不同音乐」

- Rust 音频：`--script /tmp/s267br.script`（f201 START → Brinstar 房）
- emu 基线：`movies/lordtom-metroid-100p.inputlog`（真实 gameplay，开场在别的房）
- 两边窗口不对应，谱峰 107 Hz vs 697 Hz 自然对不上；且我当时的解码把 emu 的 48000/6ch SDL 原始流当成 44100/mono 读，进一步放大误差。**该结论作废。**

## 4. 修复建议（超本卡写面）

1. `game-data` 的 `extract_song_headers`/资产包应取**执行副本**（bank1 侧）而不是当前那份；改后上述曲头的流基址应为 `$B000/$B057/$B0C1/$B12B`。
2. 加一条资产单测：对 `MusicInitIndex` 0..11，曲头里4个流基址必须能在一张乐流表里解析到非空流（当前 Brinstar 会挂在 $0100）。
3. 改完后用本报告的 1200 帧同输入对比回归：`$0630-$0637` 应在 f467 起与 emu 全等。

## 5. 边界与未做

- 本卡只做定界：`crates/legacy-core/src/sound/` 未改一行（探针已撤），`apu.rs`/lag 表未动。
- 修复在 `crates/game-data/`，需另开卡；三区音频门禁与 `half_clock_fires_at_14913_cycles` 在本卡无改动，故未复跑。
