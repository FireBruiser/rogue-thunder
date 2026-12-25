# 本机提取物（local-only）

这里的文件由本机安装的离线客户端读取或导出，**模型、贴图、配置与原始数据版权归各自权利人**，只作本机研究、调试和对照。不要提交到公开仓库、打包进发行版或作为开源资产再分发。项目根目录 `.gitignore` 已忽略整个目录。

## 内容

- `p40e/`：由 `content/base/res/aircrafts/usa_p_40e.grp` 的 `p_40e` 模型导出；含 `.gltf`、`.bin` 与 12 张 PNG。
- `samples/`：通过 `wt-unpack cat` 从 `aces.vromfs.bin` 读出的 UTF-8 文本样本：
  - `p40e_fm.blk`：`gamedata/flightmodels/fm/p-40e.blk`
  - `p40e_fmmeta.blk`：`gamedata/flightmodels/p-40e.blk`
  - `damage_system.blk`：`gamedata/damage_model/damage_system.blk`
  - `ailist.blk`：`gamedata/ai/ailist.blk`
  - `defaultai.blk`：`gamedata/ai/defaultai.blk`
- `indexes/`：`wt-unpack list` 对 `aces.vromfs.bin`、`game.vromfs.bin`、`char.vromfs.bin` 输出的文件清单，可用于核对版本、路径和数量。
- `p0-baseline/`：P0-02 用的 P-40E 权威静态参考提取（`gamedata/flightmodels/performance/p-40e.blk`、`gamedata/flightmodels/p-40e.blk`、`gamedata/weapons/gunbrowning50_early.blk`）。结构化数值在 `validation/p0/baseline/`，本目录只保留原始提取文本。

## 导出样本统计（P-40E）

| 项目 | 数量 |
|---|---|
| 三角面 | 59,006 |
| 材质 | 14 |
| 贴图图像 | 12 |
| 骨架 skin | 1 |
| 动画 | 1 |
| glTF 导出耗时 | 约 7.4 秒 |

上述统计来自对导出 glTF 的 JSON 读取，未做 Blender 实看和视觉质量验收。
