# P0-03A · 路线 A（战雷离线原客户端运行时）验证记录

**结论：路线 A 在 G3（10 秒内直接开玩）与 G2（零账号/零匹配/零前置）被否决；AI 意图可控性与发行交付也无法在 P0 时限内证明。停止作为主路线继续。**

## 1. 环境与启动方式

- 机器：开发验证机（Ryzen 7 9800X3D / 32GB / RTX 5090 D / NVMe，Windows 11 26300），高于 Reference-R，结果偏宽松。
- 目标：`D:\WarThunderOffline\0.9.5+`，离线客户端版本 2.61.0.11（WOP 0.9.5+，带离线后端 `backend/service.py`、本地账号与大量 GUI/游戏补丁）。
- 正式入口链：`WarThunderOffline.exe` → `Start-Offline.ps1` → `tools/Start-IsolatedProbe.ps1 -Independent` → `bin/NetworkGuard.exe --run client/win64/aces.exe ...`。
- 隔离测试配置：`-DataDir 'D:\WarThunderOffline\0.9.5+\work\fullunlock-test'`（独立 work 档，不是正式 Save）。

## 2. 实测时间线（冷/热未分层，开发机热缓存）

1. **00:13:43.06** 触发管理员启动；**00:13:44.79** 启动脚本开始；NetworkGuard 输出 `Dynamic external-network isolation active for 8 project executables; loopback permitted.`；**00:13:45** `aces.exe` 进程创建（T0）。
2. 启动脚本未提权时 `NetworkGuard` 报 `add temporary sublayer failed: 0x00000005`，无法建立隔离网络；管理员 UAC 同意后才启动成功。
3. 解码后的客户端日志（[elevated-session.decoded.log](./elevated-session.decoded.log)，由 [tools/p0/decode_clog.py](../../../tools/p0/decode_clog.py) 用本机日志语料恢复 XOR 密钥后解出）关键行：

```text
 1.87 [D]  $02 Window has been created on thread=...
13.22 SQRL BQ CLIENT login_state {"auth":true,"login":false,...}
13.26 SQRL WTOFFLINE restored lineup country=country_usa selected=us_m2a4 slots=3
13.26 SQRL send matching request: mproxy.nick_server_request
14.22 SQRL WTOFFLINE requesting initial local hangar scene
15.89 [D]  hangar loaded
22.22 SQRL WTOFFLINE hangar model current=us_m2a4 loaded=us_m2a4 ready=true
```

4. **T0+30.5s**（00:14:15.75）通过桌面权限截图 [wt-hangar-at-30s.jpg](./wt-hangar-at-30s.jpg)：客户端仍在**机库**，选中 M2A4 坦克，模式“陆战·街机娱乐”，右上显示账号 `qwe123456`、商店、战斗通行证；尚未进入任何可操控空战。
5. 因提权后的窗口对 CUA 仅开放截图（输入被 `PERMISSION_DENIED` 拦截），且非管理员直启 `aces.exe` 会卡在加载画面 >114 秒（`Server`/网络请求路径）— 不再投入时间尝试人工飞行；关闭客户端并留存日志。

### 计时结论

| 节点 | 相对 aces 进程创建 | 对 G3 的意义 |
|---|---:|---|
| 窗口创建 | 1.87s | 只是空窗 |
| 进入登录初始化（`login_state`） | 13.22s | 仍不是游戏 |
| 请求初始机库场景 | 14.22s | 仍不是游戏 |
| 机库场景加载（`hangar loaded`） | 15.89s | 仍不是游戏 |
| 机库模型 ready（`ready=true`） | **22.22s** | 已超过 10s，且仅是机库 |
| 首次截图确认仍在机库 | **>30.5s** | 距“可控开战”还隔着切空战、选机/弹链、匹配/排队或试飞入口、加载战斗 |

**G3：FAIL**。仅“到机库可用”就 22.22s；到可操控空战必然 >30.5s。这还是 5090D + NVMe 的开发机，Reference-R 只会更慢。

## 3. 其他硬门槛

| 门槛 | 结果 | 证据 |
|---|---|---|
| G2 零账号/匹配/前置 | **FAIL（当前形态）** | 正常入口是本地登录/注册页（离线项目 README 与 `Start-Offline.ps1` 流程）；本次靠隐藏开发参数 `-offlineDataDir` 绕过登录预载已有档，HUD 仍显示账号 `qwe123456`，且必经坦克机库、模式选择、加入战斗/匹配入口、商店与通行证。日志里仍有 `login_state` 与 `send matching request` 调用。要变成“无账号双击直战”，需要重写其 GUI/后端启动链，并非已有能力。 |
| 零匹配/离线 | 部分（有本地后端与网络隔离） | NetworkGuard 允许 loopback、阻断外网；但本地后端与本地账号/匹配模拟仍是其运行时组成部分，不是单进程自包含。 |
| G1 手感 | 参考上限（未做动态采集） | 原生飞模/画面是 G1 的对标来源；但在 G2/G3 已失败的情况下不继续为路线 A 采集动态数据。 |
| AI 下一步意图 | **未证明/高风险** | 研究笔记：原版 AI 动态选枝与动作实现在 `aces.exe` 内；提取到的 `ailist.blk`/`defaultai.blk` 只是静态行为树配置。当前离线客户端（2.61.0.11 + WOP 补丁）没有向外暴露“下一步动作/计划”，要取得需在私有二进制里继续做运行时插桩/修改。 |
| 发行交付 | **FAIL（项目原则）** | 客户端约 90.9GB，含未授权提取物与大量补丁；项目决策原则要求正式构建使用自研/开放许可/获授权资产。路线 A 只能停留在本机研究，无法成为可发布产品的底座。 |

## 4. 路线 A 的单项优点（记录在案）

- 原生飞模、气动积分、损伤传播与画面就是战雷本体，G1 的参考上限无争议。
- 本机已有离线后端、网络隔离与修改后的客户端，可做单机试验。

## 5. 判定

**路线 A = REJECTED（P0）**。理由按权重：G3 实测 22.22s 才到机库、>30.5s 仍未开战；G2 需要重写登录/机库/匹配等整套外层；AI 计划不可观测；发行不可用。P0 之后不再在原客户端运行时上做主线投入。

## 6. 复现要点

```powershell
# 需要管理员（UAC）：启动隔离客户端到已有 work 档
powershell -NoProfile -ExecutionPolicy Bypass -File 'D:\WarThunderOffline\0.9.5+\tools\Start-IsolatedProbe.ps1' -Independent -DataDir 'D:\WarThunderOffline\0.9.5+\work\fullunlock-test'
# 关闭客户端后，解码对应 .game_logs/<timestamp>__<pid>.clog
& 'C:\Python314\python.exe' -X utf8 'C:\flight-roguelike\tools\p0\decode_clog.py' '<clog路径>' 'D:\WarThunderOffline\0.9.5+\work\logs\live3.log' 'validation/p0/route-a/elevated-session.decoded.log'
```

注：解码脚本用解码日志语料做重复 XOR 密钥恢复，仅用于本项目本机诊断日志；不修改客户端、存档或资源。
