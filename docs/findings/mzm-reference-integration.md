# MZM（Metroid: Zero Mission）参考项目接入记录

- 日期：2026-12-29
- 性质：接入记录（facts，A 级）；不改任何规则、不改变保真轨。
- 触发：用户 m34027 裁定——旧模块退役（Task 8）完成后，把 `/home/peng/workspace/mzm` 作为 git 子模块加入，并把 GBA ROM 放入该项目（外层目录已存在）。

## 1. 子模块

| 项 | 值 |
|---|---|
| 路径 | `refs/mzm` |
| URL | https://github.com/metroidret/mzm.git |
| 钉死提交 | `900e72e58684add737110a9244e75a71128e6d42`（`Merge pull request #161 from Kekun/clipdata-comment-fix`） |
| 与本地 checkout 关系 | 本地 `/home/peng/workspace/mzm` 同一 HEAD `900e72e5`；子模块克隆后的工作树与本地一致 |
| 定位 | 只作现代化设计参考（D5「第三方只作线索」），不是代码/数据/美术来源；见 `docs/design/modern-architecture-foundation.md` §9 |

`AGENTS.md` §2 的 `refs/` 行已补记 mzm 及其 BYO-ROM 规则。

## 2. ROM 与提取数据（BYO，不入库）

已把本地 mzm checkout 下的 8 个 `.gba` 复制到 `refs/mzm` 对应相对路径；`*.gba` 被 mzm 的 `.gitignore` 忽略，因此不进入本仓或子模块提交：

- `refs/mzm/mzm_eu_baserom.gba`（构建基准 ROM，EU）
- `refs/mzm/mzm_eu.gba`
- `refs/mzm/nes_metroid/nes_metroid_eu.gba`
- `refs/mzm/nes_metroid/payload/payload_eu.gba`
- `refs/mzm/nes_metroid/emulator/emulator_eu.gba`
- `refs/mzm/nes_metroid/emulator/emulator_eu_combined.gba`
- `refs/mzm/nes_metroid/emulator/emulator_eu_part6.gba`
- `refs/mzm/nes_metroid/emulator/emulatorUnused_eu.gba`

另外复制了从 ROM 提取的本地数据（被 mzm `.gitignore` 忽略，仅本地存在）：

- `refs/mzm/include/extracted/`（33M，房间/角色图形与音效提取产物）
- `refs/mzm/sound/direct_sound_samples/`（提取产物，本地忽略）

`refs/mzm/sound/programmable_wave_samples/` 是上游已跟踪目录（如 `wave000_square50.pcm` 由 `git ls-files` 可见），不是仅本地复制且被忽略的提取产物；其中的本地复制文件是否被忽略需单独判断。

用途：本地分析 MZM 资源格式/动画帧/OAM 表；不做任何发布或入库。若需重建提取数据：在 `refs/mzm` 执行 `make REGION=eu extract`（依赖 `mzm_eu_baserom.gba`、python3、agbcc/binutils-arm-none-eabi，见其 README/Makefile:179-186）。

## 3. 验证

- `git submodule status refs/mzm` 指向 `900e72e5`；
- `git -C refs/mzm status --short` 干净（ROM/extracted 全被忽略）；
- 接入提交时（2026-12-29）本仓 `git status --short` 只显示 `.gitmodules`、`refs/mzm`、`AGENTS.md` 相关改动；当前工作树已干净（接入已提交）。
