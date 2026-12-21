# movies/ — TAS 测试物料

## 核心测试物料（入库）

`lordtom-metroid-100p.fm2`（连同派生的 `lordtom-metroid-100p.inputlog`、`lordtom-metroid-100p.provenance.json`）
作为核心测试物料随仓库提交，用于 FCEUX 原生回放与 100% 整片输入对拍。

- 作品：NES Metroid "100%" by **Lord Tom**
- 来源：<https://tasvideos.org/2305M>
- 作者注明：全收集（100%），使用 Up+A 重启序列（见原页面作者说明）
- 性质：**tool-assisted speedrun**（TAS）
- 文件：`lordtom-metroid-100p.fm2`（sha256 `471b441cb2368c95cd450f53b5d5d24d061c0ad43465d61bc410a76d4117f7eb`，FCEUX 9816 录制，120540 帧）
- 许可与署名：按 TASVideos 转载条件原样保留影片内容（不修改），显著标注 tool-assisted 并署名作者；本仓库不包含 ROM（`rom/` 为 BYO-ROM）。

该 fm2 已在 FCEUX 2.2.3 原生 `-playmovie` 下实测跑到结局（AtEnding f120784、EndingType f121988、IsCredits f122565，见 `docs/findings/tas-fceux-wine.md`）。

## 不入库

`movies/cases/`、其它探针/派生文件默认被 `.gitignore` 忽略。
