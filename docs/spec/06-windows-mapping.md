# 06 · macOS 机制 → Windows 对应机制 技术对照、风险与本机只读现状

> 本文结构：§1–§2 机制映射与风险（设计依据）；§3 本机（Windows 11 10.0.26300.10253）只读检查结果；§4 本机可做的只读验证；§5 风险排序；§6 必须由用户/lead 决定的路线。
> 所有本机检查**只读**：没有安装/卸载、没有构建、没有改动系统设置或注册表。

---

## 1. 机制映射总表

| # | macOS 机制（实现位置） | Windows 对应机制（候选） | PR17 是否采用 | 关键风险 |
|---|---|---|---|---|
| 1 | `CGEventTap`（HID/Session/Annotated 三层，`src/app/sd_event_tap.m`） | `SetWindowsHookExW(WH_MOUSE_LL / WH_KEYBOARD_LL)`（全局低级钩子） | ✅ `InputRelayEngine.cs:181-182` | ① 钩子回调在系统消息链上同步执行，超时会被系统摘钩（`HKEY_CURRENT_USER\Control Panel\Desktop\LowLevelHooksTimeout`，具体默认值未验证）；② 钩子进程崩溃会卡输入端；③ 只对当前桌面会话生效 |
| 2 | 合成来源识别：`f41 = CGEventGetIntegerValueField(41)`（sourceUnixProcessID，`sd_event_tap.m:781`） | `MSLLHOOKSTRUCT.flags & (LLMHF_INJECTED｜LLMHF_LOWER_IL_INJECTED)`、`KBDLLHOOKSTRUCT.flags & (LLKHF_INJECTED｜LLKHF_LOWER_IL_INJECTED)`（`InputRelayEngine.cs:247, 323`） | ✅ | 只是「是否经 `SendInput`/`mouse_event`/`keybd_event`」的一位标志；**不是进程身份**，不像 macOS f41 那样带来源 PID。任何进程都可用 `SendInput` 且标志同样为 1；部分注入方式（如驱动注入、UIA、`AttachThreadInput`+`PostMessage`、某些远程工具）不经过，标志可能不清或完全不经低级钩子（**未逐项验证**） |
| 3 | VHID 设备身份：`f87 = IOHID 设备 registry entry ID`（`sd_vhid_client.m:305-365` 学习） | 无。低级钩子不带设备 ID。替代物是 **Raw Input 的 `WM_INPUT` → `RAWINPUTHEADER.hDevice`**（`TesterForm.cs:182-219`），仅在接收消息的窗口上可得；`hDevice == NULL` 常表示不可见/伪造 | 🟡 仅 Tester 自己用 | 应用用 Raw Input 才看得到 `hDevice`；用 `GetMessage`/`RegisterHotKey` 的应用看不到。合成事件的 `hDevice` 是什么值需实机确认（**未验证**） |
| 4 | `f42 = userData`（`sd_event_tap.m:785`）、`f45 = stateID` | `dwExtraInfo`（`MSLLHOOKSTRUCT.dwExtraInfo / KBDLLHOOKSTRUCT.dwExtraInfo`）可作 f42 等价；f45 无等价 | 🟡 分类器留了 `extraInfo` 参数（`InputEventClassifier.cs:37-41`） | `dwExtraInfo` 发送方可任意设置（`SendInput` 的 `mi.dwExtraInfo`）；跨进程可信度不如 macOS 的 EventSource 字段 |
| 5 | `CGEventPost` 合成注入（`sd_control_socket.m:355-370` → `synth_click`） | `SendInput`（`ControlPipeServer.cs:387-421`） | ✅ | UIPI：非管理员进程不能向更高完整性级别窗口 `SendInput`/`PostMessage` → 提权目标窗口无法被自动化（**需实机验证**）；`SendInput` 的注入标志会被低级钩子看到 → 「未开启 Skypro 时」表现与 macOS 相同（暴露），开启后由虚拟 HID 路径重发 |
| 6 | 合成事件吞掉并改由内核虚拟 HID 重发（`sd_event_tap.m:972-988` + `sd_hid_relay.m` + `SkyProHIDBridge.c`） | 低级钩子返回非 0 值吞掉 → 队列 → 后端 `Interception` 或 `VHF` 重发 | ✅ 框架有；Interception 后端为默认 | ① 被吞事件是「已到系统」，拦截前仍经过 Win32 消息队列之外的一层（低级钩子看到的是已投递到该桌面的输入）；② 虚拟设备产生的事件是否又被自家钩子看到（循环放大）？PR17 用 `IsCachedReady` 与 `IsInjected` 不吞未注入事件规避——但 **Interception 注入的事件带不带 `INJECTED` 标志未验证**（若不带的防循环依赖其他机制）；③ driver 安装需重启 |
| 7 | 内核虚拟 HID：Karabiner DriverKit `v9.0.0` 系统扩展（`docs/KERNEL_VHID.md`） | (a) **Interception** 键盘/鼠标过滤驱动（`keyboard.sys`/`mouse.sys`，`interception.dll`）；(b) **VHF**（`vhf.sys`）KMDF 虚拟 HID 设备（`windows/driver/skypro_vhid.c` 脚手架）；(c) 其它（如 ViGEm 类虚拟 HID，未在 PR17 中使用） | (a) 默认 + (b) 自动优先（若已装） | (a) 是**过滤驱动**而非「HID 设备」：它拦真实设备的流并往上注入。与 macOS「独立虚拟设备 ID」的模型不同：应用 Raw Input 看到的 `hDevice` 可能是真实设备（**未验证**）。且它是全局过滤：**装上后会影响系统里所有键鼠流**（其它软件若同时用 Interception 会互相冲突——已知同类驱动生态有此问题，未在本机验证）。(b) 需要 EV 证书 + 微软硬件中心 Alias/WHQL 签名，仓库里没有 `.cat`，没有 WDK 无法编成 |
| 8 | 窗口防截屏：`sharingType = none` → `CGWindowListCopyWindowInfo` 看不到内容 → SkyLight `SLSCaptureWindowsContentsToRectWithOptions` 抓帧（`sd_skylight.m`、`sd_mirror.m:482-726`） | `SetWindowDisplayAffinity(WDA_EXCLUDEFROMCAPTURE=0x11)` 是 Windows 的等价「防截屏」标记，但它**同时禁止跨进程抓帧**：`PrintWindow`、`WM_PRINT`、`BitBlt(GetWindowDC)`、`DwmRegisterThumbnail`、WGC（Windows Graphics Capture）都被 DWM/win32kfull 屏蔽 | ❌：PR17 只能发现+计数，`PrintWindow` 读回全黑（`ICaptureSource.cs:58-64`；`WinCompat.cs:101-110` 注释） | **硬边界**：不注入目标进程、不写内核驱动（且驱动要签名）、不关 DWM，没有任何受支持方式从另一进程读取 WDA 排除窗口的像素。另外 Windows Graphics Capture 的「AllowIsBorderRequired / 窗口排除」语义同样尊重 WDA。macOS 的 SkyLight 是私有 API + 有屏录权限即可抓 `sharingType=none`，Windows 没有等价口子 |
| 9 | 镜像窗：borderless `NSWindow`，`NSWindowBelow`，`NSWindowSharingReadOnly`，`ignoresMouseEvents`（`sd_mirror.m:186-222, 338-343`） | WinForms 分层透明窗 `WS_EX_LAYERED｜WS_EX_TRANSPARENT｜WS_EX_NOACTIVATE｜WS_EX_TOOLWINDOW`，`ShowWithoutActivation`（`BehindWindowMirrorManager.cs:402-416`）；Z 序置底靠 `SetWindowPos(hwnd, HWND_BELOW?…)`（未逐行确认） | 🟡 窗口做了，但无帧可画 | 镜像窗本身可被截屏（`WDA_NONE`）；Windows 没有「窗口下方层」的独立 z-level（只有 HWND 级 Z 序），多窗口叠放时需动态 `SetWindowPos` 跟随，比 macOS 脆弱 |
| 10 | 窗口发现：`kCGWindowSharingState == 0` + SLS `SLSGetWindowSharingState`（`sd_mirror.m:548-580`） | `EnumWindows` + `GetWindowDisplayAffinity`（`BehindWindowMirrorManager.cs:120-158`） | ✅ | `GetWindowDisplayAffinity` 对同/跨进程都读得到；但无法像 SLS 那样区分「sharingType none 但非 WDA」的窗口——Windows 上「防截屏」只用 WDA 这一个 API，因此**没有** macOS 那种「未设 WDA、但 sharingType none」的中间态可镜像 |
| 11 | 菜单栏图标：`NSStatusItem` + 模板图三态（`SkyProAppDelegate.swift:223-345`） | `NotifyIcon` + 运行时绘制图标（`TrayIconRenderer.cs`） | 🟡 三态纸飞机 | Windows 11 默认把新图标收进溢出面板（需用户手动固定）；任务栏自动隐藏、DPI 缩放会导致 `Cursor.Position` 锚定窗口位置不同（macOS 用 `NSStatusItem.button.window` 精确取图标 frame） |
| 12 | 控制通道：`$TMPDIR/<uuid>.sock` + 0600 + `getpeereid`（`sd_control_socket.m`） | 命名管道 `\\.\pipe\skypro-<uuid>` + SDDL `D:(A;;FA;;;SY)(A;;FA;;;<UserSid>)` + `PIPE_REJECT_REMOTE_CLIENTS` + 记录客户端 PID（`ControlPipeServer.cs`, `NamedPipeHelper.cs`） | ✅ | 命名管道名字可被枚举（UUID 不可猜但可列），不过 DACL 挡住无权客户端；`GetNamedPipeClientProcessId` 只给 PID，不校验 token——同用户进程都能连，与 macOS 一致 |
| 13 | 权限模型：屏幕录制 TCC + 辅助功能 TCC + DriverKit 驱动批准（`docs/KERNEL_VHID.md:19-31`） | 无 TCC 等价：钩子安装不需要权限；屏幕抓取（`Graphics.CopyFromScreen`）不需要权限；驱动安装需要**管理员** + 驱动签名 | 🟡 `Capture API` 改为 OS 版本检查（build ≥ 19041）；`Input Hooks` 改为「钩子是否安装成功」；`VHF/Interception` 驱动 | 「三项准入门槛」的语义在 Windows 上大幅缩水：① `Capture API` 不是用户可操作项（纯版本检查）；② `Input Hooks` 不受安全软件拦截时恒为真；③ 只有驱动安装是真门槛；同时「没有授权就锁死」的安全感在 Windows 上消失（用户可能认为还是 TCC 那种系统级授权） |
| 14 | 输入法事件过滤：按来源进程路径（`sd_input_filter.h`） | 按 `vkCode` 白名单（`VK_PACKET` 0xE7、媒体/音量/亮度键，`InputFilter.cs`），IME 合成字符由 `WM_CHAR`/`VK_PACKET` 走 `SendInput(INPUT_KEYBOARD + KEYEVENTF_UNICODE)` 的路径到达 | 🟡 | 中文/Emoji 走 `VK_PACKET` 直通；但输入法自身的按键（不是 Unicode 注入的）是正常 `VK`，会被当成「合成」上限转发（若它们是注入的则带标志）。行为可能与 macOS 不同（**未实机验证**） |
| 15 | 后台目标键盘直通：`field 40`（target PID）≠ 前台 PID（`sd_event_tap.m:961-969`） | 低级钩子没有目标 PID 字段 | ❌ 未实现 | Windows 上无法在钩子里区分「目标窗口」，若要等价需另外的窗口 API（未实现）。风险是向后台窗口的合成键盘也会被转发（但 SendInput 本身无目标） |
| 16 | 看门狗：中继线程 1.5s/3.0s（`sd_hid_relay.m:713-750`） | Bridge 服务器侧 1.5s/3.0s 定时重置（`VhidBridgeServer.cs:316-345`） | ✅ | 基准不同（macOS：距上次中继；Win：距上次报告）——超长空闲后首次恢复的时机略有差别，且 Windows 端 `_mouseHeld` 只在「被转发的按钮按下」时置 1，若合成点击 Down 后钩子立刻出问题未置位则看门狗不触发（边界） |
| 17 | 物理点击 / Esc 复位（`sd_event_tap.m:836-851`） | LL 钩子里检测「Physical（非 injected）」的按键/ESC → `EnqueueResetAll`（`InputRelayEngine.cs:254-261, 331-334`） | ✅ | 若真实 HID 产生了注入标志（例如某些厂商软件/远程工具模拟键鼠，或通过 Raw Input 转发的工具），则永远不会被当作 physical → 复位不触发；反之合成事件若未带注入标志会被当成 physical → 复位误触发（**未验证**） |
| 18 | Tap 顺序对抗：`CGGetEventTapList` 审计 + 重新 re-seat（`sd_tap_order.h`） | 无直接等价（`WH_*_LL` 钩子按「后安装先调用」链） | ❌ | 其他软件也装 LL 钩子时链顺序由安装时间决定；若它拒绝 `CallNextHookEx` 会吞掉所有输入。这是 Windows 体系结构风险（不一定影响本产品） |
| 19 | f42 隧道（`sd_event_tap.m:875-889`） | 无 | ❌ | Windows 无与「external pt=1/2 监听器」等价的观察面；`dwExtraInfo` 可以原样保留但不需隧道 |
| 20 | 前台 PID 跟踪：`didActivateApplicationNotification` → `gFrontmostPid`（`SkyProAppDelegate.swift:66-73`） | `GetForegroundWindow` + `GetWindowThreadProcessId` / `SetWinEventHook(EVENT_SYSTEM_FOREGROUND)` | ❌（未用） | 仅 macOS 的「后台目标键盘直通」用到；Windows 若要实现需补 |
| 21 | 日志：`~/Library/Logs/<uuid>/<uuid>.log`（0700/0600） | `%LOCALAPPDATA%\Skypro\<LogDirUUID>\<LogFileUUID>.log` | ✅ | Windows 无 `0700/0600` 的 Unix mode；靠 `%LOCALAPPDATA%` 每用户 ACL 隔离（同用户进程可读，等价） |
| 22 | UUID 隔离：`NSUserDefaults` + 安装期 UUID 的 LaunchDaemon/Support 目录（`scripts/install_vhid.sh`） | 注册表 `HKCU\Software\Skypro` + 命名管道名 + 日志 UUID（`UuidStorage.cs`） | 🟡 | Windows 无 LaunchDaemon 体系；Interception 是全局驱动（不用 UUID 目录）；「安装期随机化」的对象只剩管道/日志 |
| 23 | 驱动安装与信任链：离线 `.pkg` + `pkgutil --check-signature` + Team ID（`scripts/install_vhid.sh:148-176`） | PowerShell 下载 zip + `-ExpectedSha256` 校验（`windows/scripts/install_vhid.ps1:64-80`）+ 驱动自身由 Windows 签名验证 | 🟡 PR17 默认空 SHA → 拒绝安装 | 需发布时固化哈希；驱动签名为 Interception 上游负责（PR17 未校验 Interception 驱动的微软签名，只在脚本里校验 zip 哈希） |
| 24 | 更新器：GitHub Release 多线程 + SHA-256 + 自替换重启（`ReleaseUpdater.swift`） | 未移植 | ❌ | Windows 自替换受运行中 exe 文件锁影响（需改名后重启或通过外部 helper）；实现成本不低 |
| 25 | 单实例：AppKit 行为 | `Local\SkyproWindowsInstance` 互斥量 | ✅（Windows 独有） | — |

---

## 2. 逐项技术风险解释（对最关键的 5 条展开）

### 2.1 「被检测」这件事在 Windows 上不是同一道题

macOS 的「检测」面是应用进程能读的 `CGEvent` 元数据：`f41`（来源 PID）、`f87`（IOHID 设备 ID）、`f42`（userData）、`f45`（stateID）。Skypro 的做法是：用 CGEventTap 把这些合成事件吞掉，换成由 DriverKit 虚拟设备在内核层产生的事件——后者天然带 `f41 = 0`、`f87 = 虚拟设备 registry ID`、`f45 = 1 (HID)`，看起来和真实硬件一模一样（`tester/src/EventModels.swift:22-26` 的判据：`f41 == 0 && f87 != 0 && f42 == 0`）。

Windows 上应用能看到的等价物只有：
- **`LLMHF_INJECTED / LLKHF_INJECTED`**：只回答问题「这次输入是不是 `SendInput` 家族发的」，不是「谁发的」；且一些注入方法（驱动层注入、UIA `SendInput` 以外的路径、某些硬件宏工具、远程桌面、内核驱动）的结果不一致。
- **Raw Input `hDevice`**：只有用 `RegisterRawInputDevices` 的窗口能拿到；`hDevice == NULL` 通常代表合成/不可见。
- **`dwExtraInfo`**：发送方可任意设置（比如 0 看起来就像硬件），反过来说检测方也无法仅凭它判定合成；但用它做「带标记」识别是可以的。

因此「macOS 的 f41/f87/f42/f45 四元组 → Windows 的 injected/hDevice/extraInfo」是**语义近似而非等价**，用 Windows 复刻版的验收要改用等价判据（见 `05` A34-A35、A50）。最大的不确定点：
- Interception 驱动重新注入的键鼠事件，在低级钩子/`GetAsyncKeyState` 眼里是否仍然带 `INJECTED`？（若是，则「自我检测」在开/关 Skypro 时没有区别 → 复刻目标直接不成立。）这需要装机实测。**未验证**。
- 真实物理设备 + 虚拟设备在同一时刻存在时，某些程序用「同时有第二套设备出现」来做指纹（USB 枚举）；Windows 的 Interception 后端**不新增设备**（它过滤既有设备栈），这反而少了这个风险——但也就没有「真实硬件 ID」的 f87 等价物。

### 2.2 低级钩子的代价

- 低级钩子是**全局、同步**的：每个系统鼠标/键盘消息都要先经过钩子回调。`InputRelayEngine.cs:243-286` 的「物理快路径」只有 `CallNextHookEx`，理论上很薄，但：系统对回调时长有上限（超时会被系统静默摘钩，具体阈值未验证；注册表有 `LowLevelHooksTimeout`），以及杀软/EDR 会把全局 LL 钩子当成可疑行为（PR17 文档自称「全程无 Hook、零进程注入」，这在 macOS 的语境里指「不 Hook 目标应用」；在 Windows 上「全局低级钩子」按安全行业的说法**就是一种 Hook**，文案可能需要改口）。
- 要覆盖 `Ctrl+Alt+Del` 这样的 Secure Attention Sequence 是不可能的（任何用户态钩子都收不到）。`Win+L`、部分 Win 组合键也可能被系统先走。macOS 的 CGEventTap 也会被 TCC 授权范围限制，但 Windows 的 UIPI 边界是另一套：**非提权程序无法向提权窗口投递 `SendInput`**；`InputRelayEngine` 发的是虚拟 HID，虚拟设备输入不受 UIPI 限制（由设备栈分发），所以「用 Skypro 后能操作提权窗口」可能成立，但**未验证**。

### 2.3 镜像在 Windows 上无法等价（最大风险）

- Windows 的防截屏 API 是 `SetWindowDisplayAffinity(WDA_EXCLUDEFROMCAPTURE = 0x11)`，它对**本进程之外**的所有截屏路径（BitBlt from screen DC 也会不包含该窗口；PrintWindow 返回黑；WGC 会把它排除；DWM thumbnail 会空）都做了内核级屏蔽。
- 所以「把一个 WDA 窗口镜像到屏幕另一处、让截图工具能看到」在 Windows 只有三种可能：
  1. **从目标进程内抓**（注入/合作）→ 违反「零注入、不改目标应用」红线 ❌；
  2. **内核驱动绕过**（改 DWM/写驱动）→ 需要签名驱动，且属于绕过系统安全边界，与产品定位冲突 ❌；
  3. **放弃真实镜像**：只发现+提示，或把镜像目标限制为「未设 WDA 的窗口」（那不是防截屏窗口，没意义）。
- PR17 的做法是承认这一点（`docs/COMPATIBILITY.md`@pr17 的 Windows 段、`WinCompat.cs:101-110`、`ICaptureSource.cs:58-64`）。
- 现实影响：在 Windows 上「打开 Skypro 镜像 → 截图里看见 WDA 窗口」的**验收项（A29）无法通过**，除非接受上面 1/2 之一或接受「Windows 版该功能降级」。这是一个用户决策（见 §8）。

### 2.4 驱动：Interception 与 VHF 两条路

| | Interception（PR17 默认） | VHF（自研 `skypro_vhid`，PR17 仅脚手架） |
|---|---|---|
| 形态 | 键盘/鼠标**过滤驱动**（`keyboard.sys` + `mouse.sys`） | `vhf.sys`（Microsoft 内置）上的**虚拟 HID 设备** KMDF 驱动 |
| 安装 | `install-interception.exe /install` → **重启** | `pnputil add-driver`/DevCon → 安装 `Root\SkyproVhid` |
| 签名 | 上游发布 WHQL 签名的驱动（PR17 图省事假定微软签名；**脚本未校验**） | 需 EV 代码签名 + 微软硬件中心签名（Attestation 或 WHQL）；仓库缺 `.cat`，未编 |
| 本机状态 | **未安装**（`sc query keyboard/mouse` 1060）；`%ProgramFiles%\Skypro` 不存在 | 未安装；无 `ROOT\SkyproVhid` 设备；`vhf.sys` 只是 Windows 自带的 inbox 文件（`vhf` 服务 Stopped/Manual） |
| HVCI（内存完整性，本机 SecurityServicesRunning=2） | 已签名的 WHQL 驱动能加载（假定） | EV+WHQL 也能；但**测试签名驱动加载不了**（HVCI 拦） |
| 风险 | 全局过滤所有键鼠；其它使用 Interception 的软件（如某些游戏外设工具/自动化软件）会冲突；与 Secure Boot/HVCI 的兼容需实测 | 工期长（EV 证书 + 微软签名流程）；`skypro_vhid.c` 只是参考脚手架（286 行），不是可交付成品 |

### 2.5 托盘与面板

- macOS 的 `NSStatusItem.button.window` 给出图标的精确屏幕 frame，`PanelGeometry.anchoredFrame` 据此夹取。Windows 的 `NotifyIcon` 拿不到图标的屏幕矩形（PR17 用 `Cursor.Position` 近似，`Program.cs:159-176`），Windows 11 的通知区域可能折叠隐藏图标 → 面板位置/可见性不可控。要等价得自行绘制托盘/任务栏悬浮窗（成本高）或修改 `PanelGeometry` 的入参契约。
- 图标：macOS 是 `isTemplate` 模板图；Windows 图标需按任务栏深/浅色分别绘制（PR17 的 `darkTaskbar` 参数走的是系统主题判断），且没有「左半垂直中线填充」的现成实现（PR17 用多边形填充上半，不是同一形状）。

---

## 3. 本机环境只读检查（2026-12-26）

> 全部只读命令；未提权、未安装、未改任何设置。中文 Windows 输出为 GBK 编码，命令后面的中文错误信息在 Git Bash 里是乱码，按官方英文/含义转写。

| 检查 | 命令 | 结果 |
|---|---|---|
| 当前用户 | `whoami` | `A`（`<HOSTNAME>\A`） |
| 当前进程是否提权 | `powershell … WindowsPrincipal.IsInRole(Administrator)` | `isAdmin=False`（当前非提权） |
| 用户是否管理员组成员 | `net localgroup administrators` | 成员：`A`、`Administrator`、`sshd_server` → **A 属于本地管理员组，可走 UAC 提权** |
| 系统版本 | `[Environment]::OSVersion.VersionString` + `BuildNumber` | `Microsoft Windows NT 10.0.26300.0`，build `26300`（与 PR17 文档自述的实测版本 `10.0.26300` 一致） |
| Interception 服务 | `sc query keyboard` / `sc query mouse` | 两者均 **1060 = 指定的服务未安装** → Interception 未安装 |
| 驱动文件 | `Get-ChildItem …\drivers\keyboard.sys, mouse.sys, skypro_vhid.sys, vhf.sys` | 仅 `vhf.sys`（90,112 字节，2026-10-31）→ 系统自带 inbox VHF；**无** `keyboard.sys`/`mouse.sys`/`skypro_vhid.sys` |
| 相关服务 | `Get-Service -Name keyboard,mouse,SkyproVhid,vhf` | 只有 `vhf`：Stopped / Manual（Windows 自带）；`MsKeyboardFilter`：Stopped/Disabled（Windows 自带） |
| Skypro 残留 | `Test-Path 'C:\Program Files\Skypro' / 'C:\ProgramData\Skypro' / HKCU:\Software\Skypro / HKLM:\SOFTWARE\Skypro` | 全部 `False`；`interception.dll` 不存在 |
| 已安装软件 | 卸载键 `DisplayName -match 'Skypro\|Interception\|Karabiner'` | 无 |
| 是否已有其它虚拟 HID | `Get-PnpDevice -PresentOnly`（共 281 个设备）中 `InstanceId` 以 `ROOT` 开头且 Class ∈ {HIDClass, Mouse, Keyboard} | **无输出（0 个）** → 当前没有根枚举的虚拟 HID/Mouse/Keyboard 设备 |
| HID 设备都是谁 | `Get-PnpDevice -PresentOnly -Class HIDClass` 等 | 均为物理设备：`VID_0B05&PID_1ACE`（ROG OMNI RECEIVER，键盘/鼠标）、`VID_0D8C&PID_0334`（USB 音频设备复合）、`VID_048D&PID_5711`、`VID_1A2C&PID_151C`、`VID_3837&PID_60C4` 等；`ROOT\PAWNIO\0000`（SoftwareDevice，PawnIO——不是 HID）；无任何 `Virtual`/`VHF`/`Skypro`/`Karabiner` 设备 |
| 测试签名状态 | `bcdedit /enum {current}`（cmd/PowerShell 各种引号转义都试过） | 传 `{current}` 时报 `The specified entry type is invalid`；不带参数 `bcdedit /enum` 报「无法打开引导配置数据存储。拒绝访问。」（exit 1）→ **当前非提权无法确认 BCD 的 `testsigning` 状态（未确认）** |
| 启动选项（可读侧证） | 注册表 `HKLM\SYSTEM\CurrentControlSet\Control\SystemStartOptions` | `NOEXECUTE=OPTIN  HYPERVISORLAUNCHTYPE=AUTO  FVEBOOT=2666496  NOVGA`（**没有** `TESTSIGNING` 字样；但 BCD `testsigning` 是否会在该值体现**不确定**，仅作旁证，不能据此断定关闭） |
| HVCI / 内存完整性 | `Get-CimInstance Win32_DeviceGuard -Namespace root\Microsoft\Windows\DeviceGuard` 的 `SecurityServicesRunning` | `2` → 仅 `2` = HVCI（内存完整性）正在运行 |
| Secure Boot | `Confirm-SecureBootUEFI` | 「无法获取正确的权限。访问被拒绝」→ **未确认**（需提权）。OS build 26300 的 Win11 机器一般默认开，但这是推测，不作结论 |
| .NET SDK | `dotnet --list-sdks` | **无输出**（没有 SDK；只有运行时/或无 dotnet）→ PR17 的 `build.ps1` 会走 .NET Framework 4.8 `csc.exe` 回退（该路径存在与否**未验证**；`C:\Windows\Microsoft.NET\Framework64\v4.0.30319\csc.exe` 未检查） |

### 3.1 结论

- **Interception：未安装**（服务不存在、无文件、无 Skypro 安装痕迹）。
- **管理员权限**：当前会话未提权，但用户 `A` 在 Administrators 组里 → 可以 UAC 提权（装驱动/读 BCD）。
- **测试签名**：**未能确认**（非提权读不到 BCD）；可读的 `SystemStartOptions` 里没有 TESTSIGNING 字样，且 HVCI 正在运行（若开测试签名，HVCI 下多半无法加载测试签名驱动——这一点对两条驱动路线都要求正式签名）。
- **其它虚拟 HID**：**没有**（无 ROOT 枚举的 HID/Mouse/Keyboard；现有 HID 全是物理设备）。
- **Secure Boot**：未确认（权限不足）。
- **.NET SDK**：没有，只有运行时（`dotnet --list-sdks` 为空）。

---

## 4. 本机可直接做的验证（不安装、只读，供后续选型）

1. `bcdedit /enum {current}` 用提权的 PowerShell 再读一次（确认 `testsigning`、`nointegritychecks`）。——只读，但需 UAC。
2. `Confirm-SecureBootUEFI` 提权读。
3. 用非提权进程试 `SendInput` 到一个简单 WinForms 窗口并用 LL 钩子读 `flags / hDevice / dwExtraInfo`，确认「合成 vs 物理」的观察面；不需要装驱动。
4. 建一个设了 `WDA_EXCLUDEFROMCAPTURE` 的测试窗，验证 `PrintWindow(0/1/2/3)`、`BitBlt(GetWindowDC)`、`DwmRegisterThumbnail`、WGC 各自的结果（确认 PR17 文档的“全黑”声明）。

---

## 5. 风险排序（对「一模一样」目标而言）

| 级别 | 风险 | 影响 |
|---|---|---|
| **S（阻断）** | 窗口镜像在 Windows 不能跨进程读 WDA 窗口像素（§2.3） | 验收 A28-A32 / A29 无法以合法方式通过；要么改目标（豁免），要么违背红线（注入/内核绕过）——需用户决策 |
| **S（阻断）** | Interception 注入的事件带不带 `INJECTED` 标志未验证；若是，则「开 Skypro 后检测结果与关时相同」 | 产品核心价值（A34 vs A35 的差异）可能不成立 |
| **A（高）** | 驱动安装链：`install_vhid.ps1` 默认空 `-ExpectedSha256` 直接拒绝安装；安装后需重启；需要管理员；与其它 Interception 用户冲突 | PR17 的「一键安装」当前不可用（静态确认） |
| **A（高）** | 「零 Hook」品牌表述与 Windows 实现（全局低级钩子）不一致 | 文案/定位问题；README 声明需要改 |
| **A（高）** | 三项门槛在 Windows 上语义缩水（没有 TCC 那种系统级授权；Capture API 只是版本检查） | 验收项 A14/A15 的「授权流程」无等价物；需要定义替代或豁免 |
| **B（中）** | 低级钩子回调超时被摘钩、hook 链顺序受其他软件影响、EDR 拦截 | 稳定性；需加入自恢复/日志 |
| **B（中）** | UIPI：非提权进程 `SendInput` 到提权窗口失败 | 测试面板/自动化对提权窗口的行为；虚拟 HID 路径可能绕过（未验证） |
| **B（中）** | 托盘图标被 Windows 11 折叠、面板锚定不准 | 可用性 & A10 的位置断言 |
| **B（中）** | VHF 自研驱动要 EV 证书 + 微软签名，工期长；HVCI 下未签名驱动不能加载 | 选 VHF 路线的总成本 |
| **C（低）** | 命名管道可枚举、同用户可连（与 macOS 同等设计） | 可接受，记录在安全评审 |
| **C（低）** | 更新器未移植、Windows 自替换重启复杂 | 功能范围取舍 |
| **C（低）** | Tester 与主程序绑定方式、父进程检查周期 1s | 验收 A51 的时序容差 |

---

## 6. 需要用户/lead 决定的点（仅列选项，不代替决定）

**问题 Q1：Windows 版「防截屏窗口镜像」要哪一种？**
- 选项 A（推荐）：**如实降级**——保留「发现 WDA 窗口 + 计数 + 打开 WDA 的测试对比入口」，不做真实像素镜像；在文档与 UI 文案明确说明 Windows 平台限制；验收清单 A28-A32 中「截图里可见」项标为 **N/A（平台不可行）**。代价：与 macOS「一模一样」少一项核心功能；好处：不违背零注入红线、不写内核驱动。
- 选项 B：**只镜像「未设 WDA」的窗口**（把这些窗口用 `PrintWindow` 拍下后画在底层镜像窗里）——可在部分场景「看起来像」有镜像，但对「真正防截屏窗口」无效，容易误导用户。
- 选项 C：走**内核/注入**路线绕过 WDA（写驱动或注入目标进程）——直接违反 README 的「零注入、不改目标应用」红线、需要签名驱动、反而更像“外挂/作弊工具”。不推荐。
- 选项 D：**先不定**，仅按 PR17 现状（发现+计数）交付并在规格里标注 N/A。

**问题 Q2：内核虚拟 HID 后端选哪条？**
- 选项 A：**Interception**（PR17 现状）——先接受它的全局过滤驱动；需要用户同意装它（会改系统键鼠栈、需重启），并且要实测 `INJECTED` 标志问题。工期：短。
- 选项 B：**自研 VHF（`skypro_vhid`）**——需要 WDK、EV 证书、微软硬件中心签名；工期长（以周计），且本机没有 .NET SDK/WDK（WDK 未确认）。
- 选项 C：**先做 Mock/软件层验证**（不装驱动，用 MockBackend 把非驱动部分打通，如 PR17 TestRunner 的 17 组），驱动留到后面。

**问题 Q3：三项准入门槛怎么在 Windows 落地？**
- 选项 A：照搬 macOS 文案但把「去授权」改成「README 说明无此步骤、显示已就绪」——可能让用户困惑。
- 选项 B：**改成 Windows 自己的三项**（`窗口捕获接口` / `低级输入钩子` / `内核虚拟 HID 驱动`），文案按 PR17 的中英双语文案补全——与 macOS 不完全一一对应，需在验收清单注明偏差。
- 选项 C：按 macOS 原版逐字复刻三项名字，并在代码里用 Windows 条件替代（「屏幕录制」= Windows 版本检测/用户确认，「辅助功能」= 钩子已装）——最贴「一模一样」的形式，但语义变弱。

**问题 Q4：更新器（macOS F13 / A63）与 `重启生效`/TCC 引导小窗等 macOS 特有 UI 要不要移植？**
- 选项 A：全移植（Windows 自替换重启 + 版本检查）。成本中高。
- 选项 B：明确标注「Windows 版不含」并在规格里列为偏差。
