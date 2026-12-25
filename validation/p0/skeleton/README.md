# P0-05 · 可运行骨架与启动回归

**可运行骨架**：`C:\flight-roguelike\game`（OpenThunder 客户端 P0 探针分支，Cargo 项目，固定上游提交 `bbd1adec...` 与 `Cargo.lock`）。一键试玩：根目录 `试玩P0.cmd`。

## 自动回归结果（开发机，1280×720 窗口，Vulkan，RTX 5090 D）

- 回归命令：`tools/p0/regression.ps1 -Exe game\target\release\openthunder.exe -OutDir validation/p0/skeleton/cold20 -Runs 20 -GameArgs '--p0-probe --p0-exit-after 3' -TimeoutSeconds 15 -BudgetMs 10000`
- 20/20 次运行均得到有效 `CONTROL_ARMED`，全部 ≤10,000ms：**min 990.3ms / P50 1006.0ms / P95 1046.9ms / max 1267.2ms**。
- 口径：进程创建（Win32 `GetProcessTimes`）→ 首个可操控且首场遭遇进行中的帧。该批次为同一会话连续启动（文件缓存热）；Reference-R 的“重启后 3 次验收冷启动 + 清缓存 20 次回归”仍在 P1/P4 正式验收执行。
- 20 次每轮 3 秒自动退出；原始 stdout 与汇总在 `validation/p0/skeleton/cold20/`（`summary.json`）。
- 9 秒 AI 烟测 `validation/p0/skeleton/smoke/`：`CONTROL_ARMED=1001.1ms`，日志出现 5 次 `AI_PLAN`、2 次 `AI_EXECUTE`、`FIRE_BURST`/`BREAK_TURN` 状态切换正常。
- **测试时发现并修复的用户反馈**：默认键位按战雷习惯（最终 W 推杆、S 拉杆、Shift 加速+加力、Ctrl 减速）；鼠瞄改为世界水平轴旋转并关闭默认 snap assist、镜头跟随 8→14；P-40E 启用 1.278× WEP。第三轮参考 AC8 WAR 源码：世界坐标系大圆跟踪 + 目标平面修正、只按 A/D 时 roll-hold 稳机头并补升力。修复后 `cargo test --release --lib --bin openthunder`：**79 passed, 0 failed**（含新增水平鼠标移动不叠加俯仰、W/S/Shift/Ctrl 测试）。

## 一键检查

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File tools\p0\verify_p0.ps1                # 静态证据检查
powershell -NoProfile -ExecutionPolicy Bypass -File tools\p0\verify_p0.ps1 -RunRegression -RegressionRuns 5   # 追加 5 次启动回归
```

`verify_p0.ps1` 检查验收文档、静态基线、路线 A 解码日志中的 15.89s/22.22s 标记、路线 B 的 CONTROL_ARMED 预算、骨架/入口存在，并可选跑回归；任何一项失败返回非零。
