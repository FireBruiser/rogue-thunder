# P0-03B · 路线 B（OpenThunder 分支）验证记录

**结论：路线 B 通过 G2（零账号/零匹配/零前置）与 G3（开发机 1.05–2.03s 进入可控遭遇，≤10s），AI 下一步动作的最小实证成立；G1 手感尚未过闸门，已列出首版 P-40E 差距与 P1 收敛路径。**

## 1. 版本、来源与构建

- 客户端：[OpenThunder](https://github.com/Wynplusplus/openthunder) `main` @ `bbd1adec91bb7886122c92e1a792e3dc01ea94e3`（GPL-3.0-or-later）；本次在 [game/](../../../game) 做 P0 探针修改。
- 服务端：[openthunder_server](https://github.com/Wynplusplus/openthunder_server) @ `646b73f035aaf25b981fcb47e5a9dda2f31714c9`；`cargo test` 2 项通过，`cargo build --release` 成功。**单机 P0 运行不启动/不连接服务端**。
- 构建机：AMD Ryzen 7 9800X3D / 32GB / NVIDIA RTX 5090 D / Windows 11 26300。Vulkan 后端；P0 探针为 1280×720 窗口模式（避免开发调试时抢占全屏）。
- 构建命令：`cargo build --release --bin openthunder`（3 分 36 秒，含 Bevy 0.19.1 依赖；二进制 71.5MB）。`--bin launcher` 在同一 Windows 上因上游 `libc` 的 Unix 常量编译失败，单机探针不使用 TUI launcher。
- 构建日志：[openthunder-build.log](./openthunder-build.log)。

## 2. P0 探针做了什么（代码改动）

- 新增 `src/p0_probe.rs`：`--p0-probe` 跳过机库/选机菜单，直接生成空中 1000m、约 2.0km 迎头的玩家 P-40E 与一架 AI P-40E；通过 Win32 `GetProcessTimes` 读取真实进程创建时间打点；输出 `PROCESS_MAIN / ENCOUNTER_LIVE / FIRST_FRAME / CONTROL_ARMED` 与 `AI_PLAN / AI_EXECUTE / AI_STATE` 时间线；HUD 叠加显示 AI 阶段、当前动作、下一步动作与倒计时；退出码/关闭由 `--p0-exit-after` 控制。
- `src/flight.rs`：`flight_dynamics` 从仅玩家单机扩展为 `PlayerControlled` 或 `AiControlled` 的多机模拟；`Aircraft` 新增 `trigger` 字段。
- `src/combat.rs`：`fire_guns` 支持多机，AI 通过 `trigger` 开火；命中可打到 AI。
- `src/plane_config.rs` / `src/planes.rs`：新增 `P-40E Warhawk`，首版参数来自 P-40E 提取数据近似映射（翼面积 21.93m²、翼展 11.3665m、空重+50%油等估算 3650kg、1150hp、6×.50、总备弹 1686）。
- `src/main.rs` / `src/spawn_menu.rs`：探针模式下窗口化并隐藏选机菜单。
- 自写 AI（P0 灰盒，不是最终 P1-04）：`Approach → AI_PLAN FIRE_BURST(提前 850ms) → Attack → BREAK_TURN(提前 800ms) → Break 2.0s → Extend 1.6s → Reengage → Approach` 循环；参数与阶段都在 `P0Bot` 的真实组件状态里，并驱动真实飞控与机炮，不是仅打印文案。

## 3. G3 实测（开发机）

| 运行 | 类型 | PROCESS_MAIN | ENCOUNTER_LIVE | FIRST_FRAME | **CONTROL_ARMED（T0→可操控）** |
|---|---|---:|---:|---:|---:|
| `run1` | 构建后首次窗口启动 | 316.7 ms | 2016.5 ms | 2025.0 ms | **2027.7 ms** |
| `run2-visual` | 紧接着的第二次启动（热缓存） | 238.0 ms | 1036.2 ms | 1044.4 ms | **1046.2 ms** |

- 两次都远低于 10 秒（约 5–10 倍余量）；首次包含了更多引擎/着色器初始化。
- 原始日志：[run1.stdout.log](./run1.stdout.log)、[run2-visual.stdout.log](./run2-visual.stdout.log)、[summary.json](./summary.json)。
- 回归批次的统计见 `validation/p0/skeleton/`（由 `tools/p0/regression.ps1` 产生）。

## 4. G2 检查

- 探针是单进程运行，**无需账号、登录、服务端、匹配、启动器、机库、大厅、教程或主菜单**；启动后直接进入 1v1 遭遇，Esc 才呼出菜单。
- 开场前 2.0km 内向敌，遭遇已在运行；首次运行也没有条款/教程/键位向导挡路。
- 证伪/边界：`--p0-probe` 是开发期显式参数；未加参数时上游仍显示选机界面、从跑道起飞——这是 P1-01 要替换成默认“双击即战”的部分，属于已明确的工作量，不是平台/账号依赖。

## 5. 输入与 AI 意图实证（CUA 窗口定向输入）

- 在 `run2-visual` 运行时通过 CUA 对窗口发送 `w` 按住 1.2 秒与一次 `Space`：
  - HUD 油门从 **90% → 100%**；
  - 备弹从 **1680 → 1656**（当次构建是修正前的 1680；随后已把总备弹改成权威的 1686 并重建），说明机炮真实发射；
  - 画面上方出现黄色曳光弹；
- 改前/改后截图：[run2-before-input.webp](./run2-before-input.webp)、[run2-visual.webp](./run2-visual.webp)。
- AI 日志摘录（`run1.stdout.log`）：

```text
[P0] AI_PLAN t_ms=5184.3 seq=1 phase=Approach next_action=FIRE_BURST execute_in_ms=850 range_m=1300 off_nose_deg=1.7
[P0] AI_EXECUTE t_ms=6038.9 seq=2 action=FIRE_BURST range_m=1095 off_nose_deg=2.7
[P0] AI_PLAN t_ms=6039.1 seq=2 phase=Attack next_action=BREAK_TURN execute_in_ms=800 range_m=1095 off_nose_deg=2.7
[P0] AI_EXECUTE t_ms=6844.8 seq=3 action=BREAK_TURN range_m=901 off_nose_deg=4.1
[P0] AI_PLAN t_ms=8849.1 ... phase=Break next_action=EXTEND_OUT execute_in_ms=2000 range_m=429 off_nose_deg=35.6
[P0] AI_PLAN t_ms=10457.0 seq=5 phase=Reengage next_action=TURN_TO_TARGET execute_in_ms=1200 range_m=115 off_nose_deg=73.9
[P0] AI_PLAN t_ms=17469.4 seq=7 phase=Approach next_action=FIRE_BURST execute_in_ms=850 range_m=976 off_nose_deg=21.7
[P0] AI_EXECUTE t_ms=18323.9 seq=8 action=FIRE_BURST range_m=973 off_nose_deg=6.9
```

- 结论：`next_action` 是执行前生成的真实状态，`execute_in_ms` 倒计时结束后才触发开火/急转，HUD 同步可见；敌机命中后继续运动，说明是同一架模拟实体。
- 未在 P0 验证：真实改判/取消的触发（代码有 `AI_REPLAN` 路径，这两次运行未命中）、意图过期后的 HUD 隐藏、名牌绑定、AI 的命中率/威胁性——归 P1-04/P1-06。

## 6. G1 差距（首版 P-40E 映射）

静态权威基线与逐项差距见 [validation/p0/baseline/README.md](../baseline/README.md)。摘要：

- 解析计算极速比 WT 性能表低 **8.2–16.1%**；低空爬升低约 **30%**，高空衰减形状相反偏高。
- 鼠瞄/飞控/失速/受损存在已知结构性差距；当前原型仅够验证“手感可对标地迭代”的工程路径，不能宣称已对标。
- P0 判定的不是“G1 已通过”，而是“路线 B 具备在 P1 以可测方式收敛到 G1 的底座条件”。

## 7. 判定

- **G2：PASS（灰盒）**；**G3：PASS（开发机初测，Reference-R 待复测）**；**AI 计划可控：PASS（最小实证）**；**G1：未过，进入 P1-02 主攻**。
- **路线 B 被选为 P1 底座**（见 [docs/底座选型决策.md](../../../docs/底座选型决策.md)）。
