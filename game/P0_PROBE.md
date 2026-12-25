# Flight Roguelike · P0 探针分支说明

本目录是 [OpenThunder](https://github.com/Wynplusplus/openthunder) 在提交 `bbd1adec91bb7886122c92e1a792e3dc01ea94e3` 之上的 P0 验证分支，遵循上游 GPL-3.0-or-later 许可（见 [LICENSE](./LICENSE) 与上游 [README](./README.md)）。P0 阶段只做选型验证，不是可发布游戏。

## 相对上游的 P0 改动

- `src/p0_probe.rs`（新增）：`--p0-probe` 自动生成玩家 + 一架本地 AI 的空中 1v1 遭遇；用 Win32 `GetProcessTimes` 记录从进程创建到可操控的真实毫秒并输出 `[P0]` 事件；HUD 叠加 AI 阶段/当前动作/下一步动作与倒计时；`--p0-exit-after <秒>` 自动退出（0 或未设时不自动退出）。
- `src/flight.rs`：`flight_dynamics` 可同时积分 `PlayerControlled` 与 `AiControlled` 的多架飞机（原先只允许玩家单机）；`Aircraft` 增加 `trigger` 字段。
- `src/combat.rs`：`fire_guns` 支持玩家与 AI 多机开火；AI 通过 `trigger` 发射真实弹丸，命中可作用于玩家或 AI。
- `src/plane_config.rs` / `src/planes.rs`：新增 `P-40E Warhawk` 首版近似映射（来自 WT 2.61.0.11 P-40E 提取参数；质量/阻力/推进为待调首版值，6×.50、1686 发、12.5 发/秒）。
- `src/main.rs` / `src/spawn_menu.rs`：探针模式默认窗口化、隐藏选机菜单。

## 构建与运行

```powershell
cd C:\flight-roguelike\game
$env:CARGO_HTTP_CHECK_REVOKE='false'   # 本机 cargo 走 schannel 时需要；依赖已在缓存时可不设
cargo build --release --bin openthunder
# 一键试玩（无自动退出）：双击根目录 试玩P0.cmd；或手动：
.\target\release\openthunder.exe --p0-probe --p0-exit-after 0
# 自动计时：由 tools/p0/run_probe.ps1 启动并收集 stdout
```

注意：上游 `--bin launcher`（TUI launcher）在 Windows 上因 `libc` Unix 常量编译失败，P0 探针不使用它；若需要可后续替换为 Windows 兼容实现。

## 已知限制（归 P1）

- P-40E 只是近似参数，首版解析极速偏低 8–16%、低空爬升低约 30%；不会宣称手感已经对标战雷。
- 鼠瞄 instructor 的 `aim snap assist` 默认关闭（原型实验开关，非 WT 基准）；P1-02 仍会做鼠标阶跃标定。
- 默认键位按用户战雷设置：W 推杆、S 拉杆，Shift 加速（100% 后加力），Ctrl 减速，A/D 滚转，Q/E 方向舵；方向键为俯仰备用。
- 水平转向 instructor：目标坡度 8×azimuth（上限 80°）、预测坡度提前收副翼；俯仰/偏航改成世界坐标系大圆跟踪（`predicted_nose × target` 再分解到机体轴），加 `plane_correction` 目标平面修正。20° 水平阶跃：<5° 1.12s、<2° 3.94s、偏离目标平面最大 1.53°（旧版 7.59–9.27°）。
- A/D 只接管滚转轴（WT/AC8 WAR 规则）：`roll_hold_controls` 继续用俯仰/偏航稳机头，并按坡度通过升降舵补升力；自动配平坡度补偿放宽到 cos≥0.12、响应 6→14。坡度 >90° 后升力代价仍保留。思路参考 [docs/参考-AC8-WAR飞控.md](../docs/参考-AC8-WAR飞控.md)。
- 俯仰输入轴改为跟随当前瞄准航向的水平右向量（`flat_forward × Vec3::Y`），修复转过 180° 后鼠标上推使瞄准方向下移；回归测试覆盖四个航向。
- 焦点切换识别：`manage_cursor` 只在 `Window.focused && !menu.open` 时隐藏并锁定鼠标；失焦释放鼠标并把操纵面归中，菜单/选机输入忽略失焦按键。
- ESC 菜单：`sync_menu_pause` 在 `GameMenu.open` 时暂停 `Time<Virtual>`，飞行/战斗/计时全部冻结并保留原姿态、速度、位置，关闭菜单自动恢复；菜单文案已同步。
- 跟踪收尾再调：目标坡度 `sign*min(1.4, 12*|azimuth|^0.75)`、`ROLL_GAIN=1.0`、`TRACK_GAIN=9.0`、`PLANE_GAIN=4.0`；20° 阶跃水平到 5°/2°/1° 为 1.02s/1.38s/2.34s，残余 0.000°；垂直 0.50s/1.06s/1.50s，残余 0.221°。
- 相机：`chase_camera` 改为平滑 yaw/pitch 轨道角并用 `R_y(yaw)*R_x(pitch)` 构造姿态，不做方向向量 lerp，扫过顶部/底部不会横跳；新增 `camera_sweeping_across_top_or_bottom_near_vertical_is_monotonic` 测试。
- 收尾再调：目标坡度 `sign*min(1.4, 12*|azimuth|^0.6)`、`ROLL_GAIN=0.9`、`TRACK_GAIN=9.0`、`PLANE_GAIN=4.0`；20° 阶跃水平到 5°/2°/1° 为 1.04s/1.40s/1.82s（2°→1° 收尾 0.42s）、残余 0.000°；当前 84 passed / 2 ignored。
- 失速只有简化线性掉升力；无失速告警/尾旋动力学；无声音；P-40E 外观仍是程序化占位。
- 损伤为 4 部位×100HP×线性衰减，与 WT 子部件 HP/cut/漏液/起火模型差距大。
- P0 探针只有 Play/Quit 菜单与 R 重生；没有结算/波次/奖励/roguelike 主循环。
