# SkyUltra

**把 AI / 自动化脚本发出的「合成点击」，变成目标程序眼里的真实硬件输入。**

*English in one line: SkyUltra turns synthetic mouse/keyboard input on Windows (`SendInput` & co.) into hardware-level HID events — no `LLMHF_INJECTED` / `LLKHF_INJECTED` flag, a real HID device in Raw Input — via an Interception kernel driver. The main program is written in Rattle.*

**为什么需要它**：AI computer-use agent、RPA 和自动化脚本在 Windows 上大多靠 `SendInput` / `mouse_event` / `keybd_event` 模拟键鼠。这类事件进系统时自带 `LLMHF_INJECTED` / `LLKHF_INJECTED` 标记，Raw Input 里 `hDevice` 是 0 —— 程序查一下就知道「这是合成的」。SkyUltra 用低级钩子把带标记的合成键鼠事件拦下来，改由内核虚拟 HID（Interception）重新发出：目标程序收到的是**不带标记的硬件事件**，Raw Input 里是一台真实的 HID 设备。物理键鼠永远直通，不被拦截；虚拟 HID 没就绪时也一律放行原事件。

SkyUltra 也是 macOS 工具 [Skypro](https://github.com/tu95/Skypro)（菜单栏托盘工具 + 虚拟 HID 中继 + 控制 API + 测试面板）的 Windows 独立复刻：**主程序用 Rattle 语言写**（Rattle 官方只支持 Linux，本项目用社区 Open Rattle 的 `x86_64-windows` 目标把它编了出来 —— 据我们所知，目前第一个在 Windows 上真能跑的 Rattle 桌面应用），Win32 桥接层 / 测试面板用 **Rust** 写，虚拟 HID 后端走 **Interception** 内核过滤驱动。

> ⚠️ **非官方项目**：独立的社区复刻，与原版作者无关，也未获其背书。原版 Skypro 仅支持 macOS（Apple Silicon）。
> 本项目不针对、不注入、不修改任何特定软件；使用前请确认符合你所使用软件的服务条款与当地法规。

---

## 它做什么（3 条）

1. **合成 → 硬件**：低级钩子（`WH_MOUSE_LL` / `WH_KEYBOARD_LL`）拦下带 `INJECTED` 标记的**系统级**合成输入，经 Interception 虚拟 HID 重发。鼠标：移动、左/右/中键、纵向/横向滚轮；键盘：按 `VK → USB HID usage` 映射（含修饰键、扩展键）。系统媒体键 / 音量键和 IME / Unicode 输入（`VK_PACKET`）原样放行，不拦。
   实测（验收 A34 / A35 / A36）：同一个 `SendInput` 左键 —— 开关关：目标看到 `flags=0x01 [LLMHF_INJECTED]`、Raw Input `hDevice=0`；开关开：目标看到 `flags=NONE`、Raw Input `hDevice=0x1004E`（真实 HID 设备）。
2. **安全阀**：虚拟按键卡住时看门狗自动释放（鼠标 1.5 s、键盘 / 修饰键 3.0 s）；物理点击 / Esc 触发复位；虚拟 HID 后端不在线就放行原事件（宁可不开，绝不错杀）。
3. **可编程 · 可观测**：命名管道**控制 API**（JSON 行协议，7 条命令：`status` / `vhid_status` / `mode` / `mirror` / `inspect_windows` / `screenshot` / `synth_click`），外加独立的测试面板 **SkyUltraTester**（事件分类：🚨合成/告警 vs ✅硬件/放行；防截屏窗口开关、靶区、截屏对比）。

---

## 搭配其他工具（怎么一起用）

一句话：**先开 SkyUltra 的「内核虚拟 HID 输入」开关，再照常跑你的 agent / 脚本**。只认一条界线 —— 输入是不是走 Windows 的**系统级合成输入**（`SendInput` / `mouse_event` / `keybd_event` 这一类，会出现在低级钩子里）。走这条线的会被接管重发；不走的（浏览器引擎内部输入、直接给窗口发消息、硬件外设）SkyUltra 看不到，也不需要它。

**推荐搭档**（选型过程、逐家集成示例与来源见 [ai-tools-pairing.md](docs/plan/round4/ai-tools-pairing.md)）：

| 工具 | 怎么搭 | 收益 |
|---|---|---|
| **Claude computer use**（Anthropic） | 用 Windows 本机桌面的 runner（自建 / 第三方，底层 pyautogui / SendInput）；官方 Linux 容器 demo 那条不算。开开关后照跑 | ✅ 合成点击变硬件事件；Rattle 与 computer use 同属 Anthropic 生态 |
| **UI-TARS-desktop**（字节） | 开箱即用：装好选本地 computer operator（远程 operator 输入不在本机，无效），开开关后照跑 | ✅ 中文圈用户量最大的原生 GUI agent，验证成本最低 |
| **pyautogui 脚本** | 零改动：开开关后照跑，`pyautogui.click()` / `typewrite()` 直接受益 | ✅ 源码确认走 `SendInput` / `mouse_event` / `keybd_event`；也是多数自建 agent runner 的底层 |
| AutoHotkey（默认 `SendInput` 模式）、PowerShell user32 脚本 | 照跑 | ✅；但 `SendPlay` / `ControlSend` / UIAutomation 不过钩子，不受益 |
| browser-use、Skyvern、Playwright / Selenium（CDP 系）、Manus 类云端 agent | 不用搭 | ➖ 输入在浏览器引擎或云端 VM 里产生，不过系统队列 —— 看不到，**也不需要** |
| 自己写代码 | 控制管道 `mode` 命令开关虚拟 HID，`status` / `vhid_status` 看状态 | ✅ 可编程（示例见下） |
| 验证 | `SkyUltraTester.exe` 开靶区 | 同一击：开关关「🚨合成/告警」→ 开「✅硬件/放行」，眼见为实 |

### 最小用法

1. 从 [Releases](https://github.com/aduoer/SkyUltra/releases/tag/v0.1.0) 下载 `SkyUltra-v0.1.0-win64.zip`，解压后运行 `SkyUltra.exe`（首启点一次「同意并继续」）。
2. 装内核驱动：面板 `⋯ → 一键安装内核驱动…`（需管理员，**首次安装后要重启 Windows 一次**）；已经装过 Interception 的机器跳过这步。重启回来即可用——**两个开关默认就是开的**，不需要再点任何开关（装好驱动的机器：运行 → 同意 → 可用，就这两步）。
3. 之后随时一行命令开 / 关（PowerShell，脚本在 `skyultra/tools/skyultra.ps1`，是对控制管道协议的纯客户端封装）：

   ```powershell
   powershell -ExecutionPolicy Bypass -File skyultra\tools\skyultra.ps1 on      # 开（mode vhid）
   powershell -ExecutionPolicy Bypass -File skyultra\tools\skyultra.ps1 off     # 关
   powershell -ExecutionPolicy Bypass -File skyultra\tools\skyultra.ps1 status  # 状态（人话摘要 + 原始 JSON）
   ```

   或者直接托盘右键 →「全部开启保护 / 全部暂停保护」（1 次点击）。退出码：`0` 成功、`2` SkyUltra 未运行、`3` 协议错误（门槛未就绪会提示看面板行 1/2/3）。
4. 照常跑你的 agent / 脚本。

> 可选 `--auto`（偏差 D-12，opt-in）：`SkyUltra.exe --auto` 在本次运行内视免责声明为「已同意」但**不写注册表**（下次正常启动仍会显示一次性门），门槛就绪即直接进入可用态。面向 demo / CI / agent 场景；不传 `--auto` 时行为与原版一字不差。

> 真实一键安装（提权 → 安装 → 重启）尚未在干净机器上端到端走通（验收 A17 🟡，脚本已修掉静态必败点）；如遇问题，可直接用 Interception 官方 `install-interception.exe` 装驱动后再用 SkyUltra。

### 控制管道示例（PowerShell，只读 `status`）

管道名存在 `HKCU\Software\SkyUltra\ControlPipePath`（形如 `\\.\pipe\skyultra-<uuid>`），请求/响应都是单行 JSON：

```powershell
$p = (Get-ItemProperty 'HKCU:\Software\SkyUltra').ControlPipePath
$c = New-Object System.IO.Pipes.NamedPipeClientStream('.', ($p -replace '^\\\\\.\\pipe\\',''), 'InOut')
$c.Connect(2000)
$w = New-Object IO.StreamWriter($c); $w.AutoFlush = $true
$w.WriteLine('{"cmd":"status"}')
(New-Object IO.StreamReader($c)).ReadLine()
```

- 开 / 关虚拟 HID：把上面那行换成 `'{\"cmd\":\"mode\",\"mode\":\"vhid\"}'` / `'{\"cmd\":\"mode\",\"mode\":\"off\"}'`；上面的样板已封装成 `skyultra/tools/skyultra.ps1`（`on` / `off` / `status` / `mirror on|off|status`），日常用脚本即可。
- 自测客户端（46 项断言，需先起一个主程序实例）：`python -I tools/control_pipe_test.py --reg-key Software\SkyUltra`。
- `synth_click` 在这个构建里**不发送**合成输入（回 `synthetic input disabled`）；Tester 的「模拟软件点击」会退回它自己的 `SendInput`。

### 用之前要知道的几件事（如实）

- **防截屏窗口镜像已降级**：`WDA_EXCLUDEFROMCAPTURE` 窗口在 Windows 上对所有跨进程抓帧都回黑，所以只做「发现 + 计数」，**没有可见镜像帧**（偏差 D-01）。宣传点落在「虚拟 HID」这一半，镜像那一半别期待。
- **没有自动更新器**（Rattle std 无 TLS，偏差 D-04）。
- **exe 未做代码签名**，首次运行 SmartScreen 可能提示；驱动安装需要管理员权限，首次装完要重启（D-06）。
- **完整验收只在单屏 150% 缩放下做过**；多显示器 / 负坐标 / 100% 缩放未验（A43 🟡）。物理 Esc 复位只实现了逻辑、没有真人按键实测（A40 ❓）。
- 全量偏差与未验项见 [deviations.md](docs/plan/deviations.md) 与下方「已知偏差与未验项（摘要）」。

---

## 参考来源 / Credits

| 来源 | 链接 | 在本项目中的角色 |
|---|---|---|
| **原版 Skypro**（macOS，MIT） | <https://github.com/tu95/Skypro> | 行为、界面文案、控制 API 的基准（「参考的那个仓库」） |
| **Skypro PR #17**（Windows 移植） | <https://github.com/tu95/Skypro/pull/17> | Windows 侧行为参照：Interception 后端、命名管道 RPC、Tester 面板 |
| **Rattle**（官方） | <https://github.com/anthropics/rattle> | 语言与编译器，官方只支持 Linux |
| **Open Rattle**（社区 fork） | <https://github.com/openrattleorg/rattle> | 用其 `x86_64-windows` 预览目标构建的 Windows 工具链（`rattle.exe` / `rattle_host.dll`）编译主程序 |
| **Interception v1.0.1** | <https://github.com/oblitum/Interception> | 虚拟 HID 后端的内核过滤驱动（离线包，钉扎 SHA-256，随 `skyultra/dist/driver/` 分发） |

本项目是「照规格重写」，不是从原版仓库 fork 出来的；`docs/spec/` 下的规格文档逐项记录了从原版与 PR #17 观察到的行为。

---

## 下载 / Releases

**v0.1.0**：[SkyUltra-v0.1.0-win64.zip](https://github.com/aduoer/SkyUltra/releases/tag/v0.1.0)（即 `skyultra/dist/` 的打包，解压即用；不含 .pdb）

---

## 实测状态（R8 收尾）

验收清单共 63 条（A1–A63），逐条判定：

| 状态 | 条数 |
|---|---:|
| ✅ 已验证通过 | 51 |
| 🟢 已实现 · 待验 | 1 |
| 🟡 部分实现 / 未通过 | 5 |
| ❓ 未验证（有实现） | 3 |
| ⛔ N/A / 已接受偏差 | 3 |

逐条现状与证据出处：[`docs/plan/acceptance-status.md`](docs/plan/acceptance-status.md) · 已接受偏差：[`docs/plan/deviations.md`](docs/plan/deviations.md)

**自检结果（本机实跑）**

- `cd skyultra && ./build.sh` → `verify_dist: OK (19 checks)`
- `dist/SkyUltra.exe --self-test` → `PASS 128/128`
- `dist/SkyUltraTester.exe --self-test` → `41 PASS / 0 FAIL`
- winbridge 单测（rustc `--test`）→ 62 passed（R9 后）；Tester 单测 → 89 passed
- 控制管道自测客户端 → `RESULT: 46 passed, 0 failed`

**性能（R11 实测，同一台机，详见 [perf-report.md](docs/plan/round3/perf-report.md)）**：开关位 → swallow 门控延迟 26 ms（固定 50 ms 轮询）→ **0.2 µs**（≈1.3×10⁵ 倍）；启动到控制管道可用 98.2 → **20.5 ms**；空闲 relay 线程唤醒 30.2 → **2–2.6 次/s**；空闲进程 CPU **0–0.156% 单核**；工作集 12.6 MB。每事件端到端时延没有数量级收益（受 condvar/调度地板限制），报告里如实写了。

---

## 功能清单（对齐原版 `docs/spec/02-features.md` F1–F16）

| 编号 | 功能 | 说明 / Windows 对应 |
|---|---|---|
| F1 | 首次启动免责声明门 | 一次性免责声明卡，同意后写偏好 `DisclaimerAcceptedVersion` |
| F2 | 状态栏三态小飞机图标 | Windows 托盘图标三态（0 空心 / 1 半黑 / 2 全黑） |
| F3 | 左键 / 右键菜单与总控 | 左键开面板、右键菜单（含「全部关闭」） |
| F4 | 面板头部：状态胶囊与副标题 | 状态胶囊 + 副标题（含 0 窗口态文案） |
| F5 | 三项准入门槛 | 行 1 = OS build 判定、行 2 = 钩子重装（`wb_hooks_reinstall`）、行 3 = 驱动四态（取代 macOS 的 TCC 三项，见 D-02） |
| F6 | 解锁后的双开关面板 | 「防截屏窗口镜像」与「虚拟 HID 输入」两个开关 |
| F7 | 底栏：状态、测试按钮、复制日志、⋯ 菜单 | 底栏四件套 |
| F8 | 一键卸载内核驱动（含确认框） | 确认框（中/英，340×226）→ 提权执行 `uninstall_vhid.ps1` |
| F9 | 内置测试面板（SkyproTester） | 独立 `SkyUltraTester.exe`：防截屏切换、靶区、事件分类、截屏对比 |
| F10 | 看门狗与三重防卡键 | 物理点击 / Esc 复位、空闲自动释放、退出复位（受 D-07 限制） |
| F11 | 窗口镜像的可见行为 | **降级**：只做发现 + 计数 + 透明/清除，无可视镜像帧（D-01） |
| F12 | zh / en 本地化 | `--mock-lang=zh|en`，默认跟随系统语言 / 偏好 |
| F13 | 自动更新与内置下载 | **裁掉**（D-04，Rattle std 无 TLS），菜单项保留但恒禁用 |
| F14 | 应用内其它交互 | 面板交互、复制运行日志、Toast 等 |
| F15 | TCC 授权辅助小窗 | **N/A**（Windows 无 TCC），等价流程并入三项门槛（D-02） |
| F16 | 输入行为细则 | 低级钩子中继 + VHID 重发；`CallNextHookEx` 链等无等价的部分见 D-07 |

> 每条验收的判定与证据见 [acceptance-status.md](docs/plan/acceptance-status.md)。

### 界面截图（`skyultra/verify/`）

| 首次运行免责声明 | 三项门槛（未就绪） | 面板（就绪） |
|---|---|---|
| ![disclaimer](skyultra/verify/wpM_01_disclaimer_firstrun.png) | ![gate](skyultra/verify/panel_gate_zh.png) | ![panel](skyultra/verify/panel_ready_zh.png) |

---

## 目录结构

```
SkyUltra/
├── README.md  ·  LICENSE  ·  .gitignore
├── docs/
│   ├── spec/                  规格（从原版 / PR #17 观察整理）
│   │   ├── 01-overview.md     整体架构、组件与数据流
│   │   ├── 02-features.md     用户可见行为逐项规格 F1–F16
│   │   ├── 03-control-api.md  控制 API
│   │   ├── 04-pr17-windows-port.md   PR #17 Windows 移植参考
│   │   ├── 05-acceptance-checklist.md  验收清单 A1–A63
│   │   └── 06-windows-mapping.md  macOS → Windows 平台对照
│   └── plan/                  计划、报告与验收记录
│       ├── final-delivery.md  最终交付说明（入口）
│       ├── acceptance-status.md  63 条逐条现状 + 证据
│       ├── deviations.md      已知偏差 D-01…D-11 / T-01…T-03
│       ├── architecture.md · gap-remediation.md · rattle-notes.md · rattle-cheatsheet.md
│       ├── round1/            第 1 轮侦察 / 契约
│       └── round2/            WP-A…WP-N 工作包报告与本轮发布报告
└── skyultra/
    ├── README.md              开发向说明（构建细节、验证钩子）
    ├── build.sh               一键构建 + 打包 + 自检（唯一入口）
    ├── src/*.rt               主程序（Rattle，18 个 .rt）
    ├── src/winbridge/*.rs     WinBridge 桥接 DLL（Rust：托盘/面板/对话框/Toast/钩子/中继/VHID/管道/剪贴板）
    ├── src/tester/*.rs        SkyUltraTester 测试面板（Rust）
    ├── scripts/               install_vhid.ps1 / uninstall_vhid.ps1
    ├── tools/                 构建与验收辅助脚本（Python / PowerShell）
    ├── dist/                  预构建产物（见下）
    └── verify/                验收截图与测试日志
```

**`skyultra/dist/`（预构建，可直接运行）**：`SkyUltra.exe`（Rattle 主程序，PE32+ GUI）、`winbridge.dll`（Rust 桥接 DLL）、`SkyUltraTester.exe`（测试面板）、`scripts/`（驱动安装 / 卸载脚本）、`driver/`（`Interception.zip` 离线包 + `package.json` 清单 + 解出的 x64 `interception.dll`）。整个 `dist/` 目录要一起分发（`SkyUltra.exe` 按 exe 所在目录拼 `scripts/…` 与 `driver/…` 路径）。

**本仓库不包含**（体积过大 / 第三方 / 含本机信息，已在 `.gitignore` 排除）：

| 目录 | 原因 |
|---|---|
| `reference/` | 上游 Skypro 克隆（含本地 .NET SDK 下载） |
| `rattle-probe/` | Open Rattle 探针包（约 235 MB）与笔记 |
| `probes/` | 解包后的 Interception、驱动探针与带本机路径的日志 |
| `skyultra/toolchain/` | Rattle Windows 工具链（约 136 MB，自行获取，见下） |
| `skyultra/experiments/`、`skyultra/src/tester/tmp/` | 早期实验与单测构建中间品（`.exe/.dll/.pdb`） |
| `.alma-snapshots/` | 本机个人助手的快照数据 |

---

## 如何构建

**环境**：Windows 11 x64 + Git Bash；`rustc`（Rust 1.x，`RUSTC=` 可覆盖，默认 `~/.cargo/bin/rustc.exe`）；`python`（`PYTHON=` 可覆盖）；Rattle 的 Windows 工具链；Interception v1.0.1 离线包。**不需要** Cargo / 第三方 crate / .NET。

### 1. Rattle Windows 工具链（需自行获取）

官方 Rattle（anthropics/rattle）只支持 Linux。本项目用的 `skyultra/toolchain/`（`rattle.exe` 约 52 MB + `rattle_host.dll` 约 54 MB + `lib/*.rti|*.rto|*.rtc`）是用社区 fork **Open Rattle** 的 `x86_64-windows` 预览目标构建的，**未随仓库分发**（约 136 MB）。

获取办法沿 Open Rattle 的 Windows 说明（本仓库 `docs/plan/rattle-cheatsheet.md` 有中文速查）：目前**没有官方预编译包**，需要 Linux x86-64 机器 bootstrap 编译器 → Windows 机器 `bootstrap/image/windows/build.ps1` 生成 `rattle_host.dll` → 回到 Linux 产出 `rattle.exe` 与 `lib/`。把它放到 `skyultra/toolchain/`，使 `build.sh` 能找到 `toolchain/rattle.exe` 与 `toolchain/lib/{core,os,access,heap,global,alloc,std}.rti`。

本机验证过的那一组 SHA-256（`skyultra/toolchain/SHA256SUMS`，工具链目录未入仓，此处仅留哈希备查）：

```
30c86b4886252ded179b918cd01f2f0805b60b97582e3400eb8ada8a11d47bd6  rattle.exe
a1dfa3781789fadc99e714907afde1b717eac516e343cd3eb87841d92c2288c6  rattle_host.dll
```

### 2. Interception 离线包

`skyultra/dist/driver/Interception.zip`（SHA-256 `AD038963D6413055765128B0B931F6E765147C9916DBA79E65D872B261F9AF10`，Interception v1.0.1 官方 release 包）已随仓库提供。`build.sh` 默认从 `../probes/vhid/dl/Interception.zip` 取（该目录未入仓），干净克隆里用环境变量指过去即可：

```bash
cd skyultra
DRIVER_ZIP_SRC="$PWD/dist/driver/Interception.zip" ./build.sh
```

### 3. 构建 + 打包 + 校验

```bash
cd skyultra
./build.sh            # 增量构建 → 打包 dist/ → tools/verify_dist.py（19 项，含两个 exe 的 --self-test）
./build.sh clean      # 先删 dist/ 再全量构建
```

`build.sh` 顺序：驱动包卫兵（`tools/check_driver_pkg.py`，校验钉扎哈希）→ `rustc` 构建 `winbridge.dll` → `rattle.exe build --unproved --baseline --target x86_64-windows` 编译 `SkyUltra.exe`（再 `tools/patch_gui.py` 把子系统 3→2）→ `src/tester/build.sh build` 构建 `SkyUltraTester.exe` → 拷 `scripts/` 与 `driver/` → `verify_dist.py`。

---

## 如何运行

```bash
cd skyultra/dist
./SkyUltra.exe                    # 正常启动（托盘图标；需同目录 winbridge.dll）
./SkyUltra.exe --self-test        # 纯逻辑自检（PASS n/n，退出码 0）
./SkyUltra.exe --mock-ready       # Mock VHID 后端 + 直接置就绪位（不需要驱动，验证用）
./SkyUltraTester.exe --self-test
./SkyUltraTester.exe --smoke-test --lang zh
```

- **真实驱动**：Interception v1.0.1。`⋯ / 托盘 → 一键安装内核驱动…`，或提权跑 `scripts/install_vhid.ps1 -ExpectedSha256 <钉扎hex>`；首次安装后需**重启 Windows** 才激活（偏差 D-06）。
- **控制管道（Control API）**：`\\.\pipe\skyultra-<UUID>`（管道名落在 `HKCU\Software\SkyUltra\ControlPipePath`），命令 `status` / `inspect_windows` / `vhid_status` / `mirror` / `mode` / `screenshot` / `synth_click`（本构建不发送合成输入，见「搭配其他工具」）。自测客户端：`python -I tools/control_pipe_test.py --reg-key Software\SkyUltra`（需先起一个主程序实例）。
- **验证用水钩子**（不影响正常启动）：`--mock-lang=zh|en`、`--reg-key=<子键>` / `SKYULTRA_REG_KEY`、`SKYULTRA_PANEL_NOACTIVATE=1`、`SKYULTRA_MENU_PROBE_FILE=<文件>`、`tools/slice_probe.ps1`。详见 [skyultra/README.md](skyultra/README.md) 与 [docs/plan/final-delivery.md](docs/plan/final-delivery.md) §3。

> 偏好与日志位置：`HKCU\Software\SkyUltra`；日志 `%LOCALAPPDATA%\SkyUltra\logs\skyultra.log`（固定路径，偏差 D-09）。
> 本仓库 `skyultra/README.md`、`docs/plan/` 中提到的 `../probes/`、`rattle-probe/`、`skyultra/toolchain/` 等目录是开发机上的本地目录，**不在**本仓库里。

---

## 验证与验收文档

| 文档 | 内容 |
|---|---|
| [docs/plan/final-delivery.md](docs/plan/final-delivery.md) | 最终交付说明（入口）：产物清单、构建、运行、验收统计、偏差、未验项 |
| [docs/plan/acceptance-status.md](docs/plan/acceptance-status.md) | 63 条验收逐条判定与证据 |
| [docs/plan/deviations.md](docs/plan/deviations.md) | 已知偏差 D-01…D-11 / T-01…T-03 |
| [docs/spec/05-acceptance-checklist.md](docs/spec/05-acceptance-checklist.md) | 验收清单原文 A1–A63 |
| [docs/spec/01-overview.md](docs/spec/01-overview.md) … [06-windows-mapping.md](docs/spec/06-windows-mapping.md) | 规格 / PR #17 参照 / 平台对照 |
| `skyultra/verify/` | 截图与测试输出证据（`wpM_*` = 实机走查；`r8_*` = 收尾） |

> 验证日志里的本机用户名、主机名与无关窗口标题已脱敏（`<user>` / `<HOSTNAME>` / `<redacted>`），其余内容保持原始输出。

---

## 已知偏差与未验项（摘要）

**已接受的偏差**（完整见 [deviations.md](docs/plan/deviations.md)）

- **D-01 防截屏窗口「可见镜像」降级**：`WDA_EXCLUDEFROMCAPTURE` 窗口的像素在所有跨进程抓帧路径都被系统清零 → 只做「发现 + 计数 + 透明/清除」，不做注入、不做内核抓帧。
- **D-02 / D-03 macOS TCC 授权流程、`重启生效` 按钮 N/A** → 换成 Windows 等价流程（OS build 判定 + 钩子重装 + 驱动四态）。
- **D-04 内置更新器裁掉**（Rattle std 无 TLS），菜单项保留但恒禁用。
- **D-05 驱动后端只用 Interception**（VHF 后备不做）。
- **D-06 首次安装驱动需重启 Windows 才激活**。
- **D-07 LL 钩子链四类细节无等价**（tap 顺序 / f42 隧道 / f87 设备学习 / 后台目标 PID 直通）。
- **D-08 `screenshot` 的 `wid` 只能截屏幕区域**（被遮挡 / WDA 窗口如实失败或黑）。
- **D-09 日志固定路径 + 无 UUID 目录 / 无首行摘要**（权限继承 `%LOCALAPPDATA%` 每用户 ACL，已接受）。
- **D-10 安装期 LaunchDaemon UUID 随机化 N/A**（Windows 无对应物）。
- **D-11 面板头版本号 `v0.1.0`（原版 `v0.0.7`）、面板头占位 logo、`BACKEND_NAME` 硬编码。**

**未验证 / 未做**（交付时如实标注）

| 验收 | 状态 | 未验内容与原因 |
|---|---|---|
| A17 一键安装（真 UAC 端到端） | 🟡 | 需干净环境 / VM；本机已装 Interception |
| A18 确认后 → force-lock → 提权卸载 | 🟢 | 确认框已实机验证；真实 UAC 卸载未跑 |
| A39 「物理鼠标」点击复位 | 🟡 | 以非注入的 Interception stroke 作等价替身 |
| A43 多显示器 / 负坐标 / 100% 缩放 | 🟡 | 只在单屏 150% 下验过 |
| A48 镜像开分支 | 🟡 | 受 D-01 限制，无可视镜像帧 |
| A61 日志 ACL / 权限 / 内容 | 🟡 | 未逐项验 |
| A30 / A31 镜像窗不抢焦点 · 拖动隐藏恢复 | ❓ | 无可视镜像窗 |
| A40 物理 Esc 复位 | ❓ | 未找到安全的非注入造法 |

---

## 免责声明

> **本项目不针对任何特定软件或平台，仅提供更底层的通用画面获取与点击输入能力。**（沿用原版 Skypro README 的定位）

1. **中立通用定位**：SkyUltra 是一个通用的 Windows 系统级底层工具，**不针对、不专门适配、不逆向、不 Hook、不注入也不修改任何特定的第三方软件或服务**。
2. **合法合规与责任自负**：本项目仅供个人在自有设备上进行技术研究、无障碍辅助与合法合规的桌面自动化测试使用。使用者应自行遵守所在地法律法规及所使用软件 / 服务的条款；使用本软件产生的任何后果由使用者自行承担。
3. **按「现状」开源**：本软件基于 MIT 协议按「现状（AS IS）」免费开源提供，不对任何特定第三方软件的兼容性或任何特定用途的适用性作明示或暗示的担保。
4. **内核驱动**：虚拟 HID 后端依赖第三方 **Interception** 驱动（其版权、签名与许可归上游所有），安装 / 卸载脚本需要管理员权限并可能要求重启。

---

## 许可证

[MIT](LICENSE)。本复刻参考自 [tu95/Skypro](https://github.com/tu95/Skypro)（MIT，Copyright (c) 2026 tu95），LICENSE 沿用其 MIT 文本并**保留原版权声明**，另附本 Windows 复刻的版权行（Copyright (c) 2026 aduoer）。 归属说明见 [NOTICE](NOTICE)。
