# #334 冻结单步回放：能力否证与时间轴更正

> 结论：卡面第 1 条 `frozen-replay --savestate <file.fcs>` 依赖的「FCEUX Lua 可读写 .fcs 文件」在
> 本仓库使用的 FCEUX 2.2.3（Wine）中**不存在**；卡面第 2 条的「f467→f468 翻转」是**两端对齐口径
> 的产物，不是 FCEUX 自己的行为**。本卡按「做不到→否证」交，不写空壳实现。
>
> 证据根：`analysis/verify/334/`（analysis 按仓库规则不入库）。

## 1. 能力边界表（FCEUX 2.2.3 Lua）

| 能力 | 实测 | 证据 |
|---|---|---|
| `savestate` 表成员 | 仅 `create/load/save/persist/registersave/registerload/loadscriptdata/object`，**无 savefile/loadfile** | `fceux-savestate-api.txt`（8 行枚举） |
| `savestate.save(path)` | `Invalid savestate.save object` | `savestate-save-probe.txt` 第 1 行 `saveok=false err=Invalid savestate.save object` |
| `savestate.savefile(ss,path)` | `attempt to call field 'savefile' (a nil value)` | 同文件第 2 行 |
| `savestate.create()+save(ss)` | 内存态成功（`save=true nil`），但无法落盘 | 同文件第 3 行 |
| `registersave(cb)` 导出 | `savestate.save()` 时回调计数 **n=0**，不触发 | `registersave-probe.txt`（两行 `n=0`） |
| `savestate.persist(ss)` | headless 下挂起不返回：`timeout 45` → rc=124、wall=45.00、`lua-status=RUNNING` | `persist-hang.log` |

结论：.fcs 的生成与装载两条路都不存在。`--playmovie` + Lua `emu.frameadvance` 可以推进帧，
但只能在同一进程内用内存态快照，无法满足「跨进程冻结文件重放」的 CLI 契约。

## 2. 时间轴实测：翻转发生在本 run 的 n=468→n=469，不是 467→468

`fceux-405-probe.log`（movie 从第 0 帧起，Lua 第 n 次 `emu.frameadvance` 即 n）：

| n | FC($2D) | MR($1E) | `$0405` slot0 | bit6 |
|---|---|---|---|---|
| 466 | B7 | 08 | 00 | 0 |
| 467 | B8 | **03** | 00 | 0 |
| 468 | B9 | 03 | 00 | 0 |
| 469 | BA | 03 | **40** | 1 |
| 470 | BB | 03 | 00 | 0 |

对比：Rust 侧 f466 `$0405=00`、f467 `$0405=40`（#327 读数）。两端「8B 差」来自对齐口径
（FCEUX f468 ↔ Rust f467），**FCEUX 自己在 467→468 并未翻转**。因此：

- 卡面第 2 条「f467 冻结后重放 1 帧，`$0405` bit6 应从 1 变 0」与 FCEUX 实测矛盾；
- 正确的断言应是「首个 F345 迭代（本 run n=469）出现 slot0 `data05` bit6=1」，且索引要对齐到
  Rust f467 需用对齐映射，而不是帧号直接相等。

## 3. 两端观测面对照

| 观测面 | 可观察粒度 | 证据 |
|---|---|---|
| emu（Mesen cputrace） | 帧内子步：`pc=C0BC`（MainLoop 尾）、`pc=C114`（GoMainRoutine），hf460–470 每帧各 1 条，共 **22 条** | `analysis/traces/sc334.cputrace.log` |
| Rust `--trace lag`/`--trace rom` | 每帧一行（`frame/applied/base/body_model/...` / uip 计数） | 无帧内子步 |
| Rust `rust.state.jsonl` | 每帧 256B 页快照 | 无子步 |

⇒ 「首个错位子步」只能在 emu 侧指认；Rust 侧只能是推断（不入 A 级结论）。

## 4. 缺口清单与第二版建议

要满足卡面第 1、2、4 条，至少需要：

1. **可用的 .fcs 生成/装载路径**：FCEUX 2.2.3 Lua 无 API；可选
   (a) Mesen `.mst`（但 Mesen 已退役，需 PMO 改基准口径）；
   (b) `xdotool` 驱动 FCEUX GUI 热键存/读态（需写面与权限，且 headless 稳定性未验）；
   (c) 升级到带 `savestate.savefile` 的 FCEUX 版本（改变基准二进制，需证据锚更新）。
2. **版本校验与超时 fail-loud**：`--savestate` 需校验魔数/版本、重放超时返回非零并打印原因。
3. **写面**：以上任一路径都会触及 `tools/`（Lua harness）或新二进制，不在本卡三文件写面内；
   本 findings 落 `docs/findings/` 也是卡面外的披露（PMO seq5 允许按否证交，故补此文档）。
4. **第二版卡建议**：先由 PMO 选 (a)/(b)/(c)，再开「冻结重放实现卡」，并把第 2 条断言改成
   「首 F345 迭代后出现 bit6=1 + 同一快照两次重放逐字节相同」，不要沿用 467→468 翻转。
