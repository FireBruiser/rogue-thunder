# P0 验证证据目录

本目录保存 P0-01～P0-05 原始证据、汇总与复现命令；**不写入游戏存档，不包含需要隐藏的原始提取物**（原始提取物在 `artifacts/local-only/`，被 `.gitignore` 忽略）。

- 锁定的验收口径：[docs/验收口径.md](../../docs/验收口径.md)
- 底座选型决策：[docs/底座选型决策.md](../../docs/底座选型决策.md)
- P0 验证总览：[docs/P0验证报告.md](../../docs/P0验证报告.md)
- P-40E 静态权威基线 v0 与差距：[baseline/README.md](./baseline/README.md)
- 路线 A（原客户端）记录：[route-a/README.md](./route-a/README.md)
- 路线 B（OpenThunder 分支）记录：[route-b/README.md](./route-b/README.md)
- 骨架/启动回归：[skeleton/README.md](./skeleton/README.md)（`runs/` 为自动回归原始 stdout 与 `summary.json`）
- 汇总：[summary.json](./summary.json)

## 复现入口

```powershell
# 1) 一键检查 P0 交付物与已记录证据
powershell -NoProfile -ExecutionPolicy Bypass -File 'C:\flight-roguelike\tools\p0\verify_p0.ps1'
# 2) 再跑一次启动回归（启动 5 次 P0 探针，要求全部 CONTROL_ARMED ≤10s）
powershell -NoProfile -ExecutionPolicy Bypass -File 'C:\flight-roguelike\tools\p0\verify_p0.ps1' -RunRegression -RegressionRuns 5
```

## 证据类型说明

- `*.stdout.log` / `*.stderr.log`：OpenThunder 探针原始输出（UTF-8）；`[P0]` 行带真实 `GetProcessTimes` 毫秒时间戳。
- `*.webp` / `*.jpg`：CUA 窗口截图（输入前后、战雷机库 30.5s 时）。
- `elevated-session.decoded.log`：本机诊断 CLOG 解码文本，用于计时与流程证据，不随产品发行。
