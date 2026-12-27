# 02 · 用户可见行为逐项规格（macOS 原版 v0.0.7）

> 本文覆盖 `reference/Skypro`（main @`3caad49`）里**所有用户可见行为**：菜单栏图标、面板三态、三门槛、双开关、测试面板、看门狗、镜像窗、本地化、日志与生命周期。
> 每条给出「触发 / 界面与文案（中/英原文）/ 行为 / 来源行号」。Windows 复刻版的验收映射见 `05-acceptance-checklist.md`；PR #17 已有/缺失的差异在每条末尾用 **【PR17 差异】** 标注。

---

## F1. 首次启动的免责声明门（一次性）

- **触发**：`disclaimerAccepted == false`（`SDDisclaimerAcceptedVersion` 未达 `1`）。UI 根视图优先显示免责声明卡（`src/ui/SkyProViews.swift:97-101`）。`isDisclaimerVisible = !disclaimerAccepted || showingDisclaimer`（`src/ui/SkyProViewModel.swift:20-22`）。
- **顶栏**：标题 `Skypro` + `v<版本>`；副标题 `请阅读并确认使用声明 / Review disclaimer to continue`（`SkyProViews.swift:189`）；右侧状态胶囊 `免责声明 / Notice`（非绿，`:175-178`）。
- **卡片内容**（`SkyProViews.swift:201-329`）：
  - 标题 `免责声明 / Disclaimer`（`:208`）。
  - 主句：`本软件不针对任何特定软件或平台，仅在 macOS 系统边界提供更底层的通用画面获取与内核虚拟点击输入能力。 / Skypro does not target any specific third-party software or platform. It only provides lower-level general-purpose screen mirroring and kernel HID input at the macOS boundary.`（`:213-217`）。
  - 三条要点：`中立通用 · 零 Hook`（`:235`）、`合法合规 · 责任自负`（`:242`）、`开源按「现状」提供`（`:249`），详情文案见 `:230-255`。
  - 按钮：`同意并继续 / Agree & Continue`（`:260`）与 `退出 / Quit`（`:275`）。
- **行为**：
  - `同意并继续` → 写 `SDDisclaimerAcceptedVersion = 1`，`showingDisclaimer = false`，写日志 `disclaimer v1 accepted`（`SkyProViewModel.swift:223-231`），随后触发 `requestMissingPermissionsIfNeeded()` 与强制刷新（`SkyProAppDelegate.swift:87-90`）。
  - `退出` → `NSApp.terminate`（`:275` → `vm.quitApp()`）。
  - 已接受后：`⋯` 菜单里 `免责声明 / Disclaimer` 可再次打开（`:944-947`），此时按钮变为 `我知道了 / Close`（`:290`），副标题 `软件免责声明与中立定位 / Software disclaimer`（`:192`），状态胶囊显示就绪状态。`closeDisclaimer` 只允许在已接受且正在展示时关闭（`SkyProViewModel.swift:239-244`）。
- **【PR17 差异】** PR #17 没有免责声明卡、没有一次性门（在 `windows/src/**` 中检索 `disclaimer|Disclaimer` 无命中）。

---

## F2. 状态栏三态小飞机图标

- **形态**：`22×17` 的模板 `NSImage`，以 `NSBezierPath`-风格 CGPath 画的「小飞机 + 飞行员头部 + 围巾」线稿（`SkyProAppDelegate.swift:223-345`）；`isTemplate = true`，随系统深浅色自动反色（`:343`）。
- **三态**（`MenuBarFillState`，`SkyProViewModel.swift:5-9`）：
  - `hollow`（0/2）：只有描边。条件 `!allReady` 或两个开关都关（`SkyProViewModel.swift:642-648`）。
  - `half`（1/2）：前一半水平（垂直中线左半）填充黑色——`ctx.clip` 到中线以左再 `drawSolidFillShapes()`（`SkyProAppDelegate.swift:282-288`）。条件：`allReady` 且仅一个开关开。
  - `full`（2/2）：机身 + 下翼 + 飞行员头全填充（`:289-291`）。
- **Tooltip**（`SkyProAppDelegate.swift:415-421`）：
  - full：`Skypro 全部保护中（左键展开 · 右键菜单） / Skypro Fully Active (Left-click panel · Right-click menu)`
  - half：`Skypro 部分保护中（左键展开 · 右键菜单） / Skypro Partially Active (Left-click panel · Right-click menu)`
  - hollow：`Skypro（左键打开面板 · 右键菜单） / Skypro (Left-click panel · Right-click menu)`
- **刷新**：`syncMenuAndWindow(vm)` 每次快照变化时调用（`:405-437`）；图标只在对象不同时赋值（`:352-360`）。
- **【PR17 差异】** Windows 用 `NotifyIcon` + `TrayIconRenderer.CreatePaperPlaneIcon(activeCount, darkTaskbar)`（`windows/src/Skypro.App/TrayIconRenderer.cs:9-71`）：0 = 描边、1 = 半填充多边形、2 = 实心 + 绿色圆点；图案是「纸飞机」三角而不是小飞机+飞行员。刷新周期 1200ms 轮询（`Program.cs:117-142`）。

---

## F3. 左键 / 右键菜单与总控

- **左键点击状态图标**：开/关锚定面板（`SkyProAppDelegate.swift:567-584`）。面板为无边框 `NSPanel`、`level = .statusBar`、`nonactivatingPanel`、`collectionBehavior = [.canJoinAllSpaces, .fullScreenAuxiliary, .transient]`，宽度固定 `372`（`SkyProWindowMetrics.width`，`SkyProViews.swift:27-30`；面板构造 `:398-430`）。
- **右键点击**：先隐藏面板，刷新快照，弹 `NSMenu`（`:569-573`）。菜单项（`setupStatusItem:372-399`，文案 `syncMenuAndWindow:422-445`）：
  - （有更新时）`发现新版本 v<ver> — 立即下载 / Update Available v<ver> — Download Now`（点击打开面板并开始下载，`:586-589`），带分隔线。
  - 总控项：未就绪 → `保护开关（未就绪） / Protection (Setup Required)`（禁用）；保护中（`allReady && (mirror||vhid)`）→ `全部暂停保护 / Pause All Protection`（勾选）；否则 → `全部开启保护 / Enable All Protection`（`SkyProAppDelegate.swift:430-440`，`SkyProViewModel.swift:642-660`）。
  - `检查更新… / Check for Updates…`
  - 分隔线
  - `退出 Skypro / Quit Skypro`（⌘Q）。
  - 菜单 `autoenablesItems = false`（`:377`），所以禁用态由代码显式设置。
- **总控语义**：`toggleAllProtection` = 同时把镜像与输入设为同一目标值（`setAllProtectionEnabled(!isProtectionActive)`，`SkyProViewModel.swift:650-658`）。
- **Dock 重开**：`applicationShouldHandleReopen` 让 Dock 图标点击等价于点击状态图标（带 0.35s 防抖，`SkyProAppDelegate.swift:110-121`）。
- **点外关闭**：`NSEvent.addGlobalMonitorForEvents(.leftMouseDown/.rightMouseDown)`，当 `allReady && !driverBusy && !installingUpdate && !disclaimerVisible` 且点击落在面板与图标（±4px）之外 → 隐藏（`:166-190`）。
- **Esc 关闭**：`SkyproPopoverPanel.cancelOperation` → `hideAnchoredPanel`（`:5-13`）。
- **主菜单**：⌘W `Hide Panel`、⌘Q `Quit Skypro`（`:197-213`）。
- **【PR17 差异】** Windows 右键菜单只有 3 项：`Open Skypro / 打开面板`、`Enable All / 全部开启` 或 `Pause All / 全部暂停`、`Quit / 退出`（`Program.cs:88-104, 147-157`）。左键单击切换面板（`:106-113`）。无「检查更新」、无「发现新版本」项。

---

## F4. 面板头部：状态胶囊与副标题

- 头部：App 图标 34×34、`Skypro`、`v<appVersion>`（`SkyProViews.swift:136-199`）；有新版本时并排显示更新小胶囊（`:545-600`）。
- 状态胶囊 `StatusPill`（`:42-70`）：
  - 未接受免责声明：`免责声明 / Notice`（琥珀色）。
  - 已接受：`已就绪 / Ready`（绿） 或 `未就绪 / Setup`（琥珀），依据 `vm.allReady`（`:173-183`）。
- 副标题（`:186-198`）：
  - 未接受：`请阅读并确认使用声明 / Review disclaimer to continue`
  - 正在查看免责声明：`软件免责声明与中立定位 / Software disclaimer`
  - 已就绪：`底层镜像 · 内核虚拟 HID / Window Mirror · Kernel HID`
  - 未就绪：`完成授权后自动解锁开关 / Complete setup to unlock`
- **【PR17 差异】** Windows 面板头部：方形蓝底字母 `S` 代替 App 图标、`Skypro` + `v0.1.0`（硬编码，`SkyproPanelForm.cs:19,110-135`）、同样两态副标题 `底层镜像 · 内核虚拟 HID / 完成准入校验后自动解锁开关`、胶囊 `已就绪 / 未就绪`（`:265-273`）。

---

## F5. 三项准入门槛（Setup Gate）——全部通过前不出现双开关

> 严格门禁：`isDisclaimerVisible == false` 且 `!allReady` 时只显示 `setupGateView`（`SkyProViews.swift:97-105, 331-376`）；此时 `setMirrorEnabled` / `setVHIDInputEnabled` 直接 `guard allReady else { return }`（`SkyProViewModel.swift:626-640`）。

### F5.1 屏幕录制（Screen Recording）

- 行：图标 `rectangle.dashed.badge.record`，标题 `屏幕录制 / Screen Recording`（`:334-347`）。
- 未就绪副标题：`点右侧授权，可把图标直接拖进列表 / Click Grant, or drag Skypro in`（`:340`）；按钮 `去授权 / Grant`（`:342`）。
- 已就绪：右侧 `已就绪 / Ready` + 绿色勾（`:410-418`）。
- 点击 `去授权` → `authorizeScreenRecording()`（`SkyProViewModel.swift:689-724`）：
  1. 设 `screenRecAuthPending = true`；
  2. 若尚未授权：先在子进程跑 `Skypro --check-tcc`（`checkFreshScreenRecordingSync:554-570`）——若子进程已有权限，直接提示 `屏幕录制已授权，正在重启生效…` 并自动重启（`:580-597`）；
  3. 否则 `tccutil reset ScreenCapture com.skypro.app`（只当当前 bundle 是 `/Applications/Skypro.app` 或 canonical 路径不存在时，`:673-687`）；
  4. `CGRequestScreenCaptureAccess()`；打开 `x-apple.systempreferences:…?Privacy_ScreenCapture`；
  5. 显示 `PermissionDockController` 引导小窗（`:376`），文案：`拖入上方「屏幕录制」列表并开启 / Drag into the Screen Recording list & enable`（`PermissionDockHelper.swift:22`），拖拽态提示 `按住拖上去 ↑ / Drag up ↑`（`:196`）；小窗带「拖拽即授权」图标芯片；
  6. Toast：`请把 Skypro 拖入上方列表并开启 / Drag Skypro into the list above and enable it`（`SkyProViewModel.swift:721`）；授权完成回调 → `refreshNow` + Toast `屏幕录制权限已就绪 / Screen Recording ready`（`:715-719`）。
- 轮询期间未授权且正在等待：每 4 个 tick 探测一次子进程 TCC，发现已授权就自动重启（`refreshNow:216-219`，`probeFreshScreenRecordingGrant:576-604`，Toast `检测到屏幕录制已授权，正在重启生效…`）。
- 底栏额外出现 `重启生效 / Restart` 按钮（条件 `!isDisclaimerVisible && !allReady && !screenRecordingReady`，`SkyProViews.swift:850-862`）。

### F5.2 辅助功能（Accessibility）

- 行：图标 `hand.raised.fingers.spread.fill`，标题 `辅助功能 / Accessibility`（`:349-361`）。
- 未就绪副标题同 F5.1；按钮 `去授权 / Grant`。
- 点击 → `authorizeAccessibility()`（`SkyProViewModel.swift:726-745`）：`tccutil reset Accessibility`（未授权时），`AXIsProcessTrustedWithOptions(kAXTrustedCheckOptionPrompt: true)`，打开 `…?Privacy_Accessibility`，同样的导航小窗（`拖入上方「辅助功能」列表并开启`）与 Toast；完成回调 Toast `辅助功能权限已就绪 / Accessibility ready`。

### F5.3 内核虚拟 HID 驱动（Kernel Virtual HID）

- 行：图标 `cpu.fill`，标题 `内核虚拟 HID 驱动 / Kernel Virtual HID`（`SkyProViews.swift:364-373`）。
- 子状态 `driverSubStatus`（`SkyProViewModel.swift:769-781`）：
  | 条件 | 文案（中 / 英） |
  |---|---|
  | `vhidReady` | `DriverKit 内核虚拟键鼠已就绪` / `DriverKit virtual HID ready` |
  | bridge 在线 && karabiner connected && 版本不匹配 | `版本不匹配 · 需重新安装 v9.0.0` / `Version mismatch · reinstall v9.0.0` |
  | bridge 在线 && connected && 无版本不匹配 | `已安装 · 请在系统设置允许驱动程序扩展` / `Installed · approve in Driver Extensions` |
  | 其余 | `离线内置驱动 · 免关 SIP 一键安装` / `Bundled offline driver · SIP stays on` |
- 按钮标题 `driverActionTitle`（`:759-768`）：`去授权 / Approve`（已安装已连接未装就绪）、`重装 / Reinstall`（版本不匹配）、`一键安装 / Install`（默认）。
- 点击 → `installOrAuthorizeVHID()`（`:782-864`）：
  - 情况 A：`/Applications/.Karabiner-VirtualHIDDevice-Manager.app/…/Karabiner-VirtualHIDDevice-Manager` 可执行 且 bridge 在线、connected、无版本不匹配 → 只做 `activate`：Toast `正在请求激活 DriverKit 驱动扩展…` → 运行 manager `activate` → 900/700ms 后 `sdCoreProbeVHIDNow()` → 成功 Toast `内核虚拟 HID 驱动已就绪 / Kernel Virtual HID ready`；失败 `openDriverExtensionSettings()`（`x-apple.systempreferences:com.apple.LoginItems-Settings.extension`）并 Toast `请在系统设置 → 登录项与扩展 → 驱动程序扩展中允许 / Approve in System Settings → Login Items & Extensions → Driver Extensions`。
  - 情况 B：执行内置 `install_vhid.sh`（只从 bundle `resourceURL` 解析、拒绝符号链接，`findBundledPrivilegedScript:1078-1098`）参数：版本不匹配时 `--skip-activate --reinstall-driver`，否则 `--skip-activate`；经 `osascript do shell script … with administrator privileges` 弹管理员授权（`runPrivilegedScript:1122-1145`）。Toast `请在系统弹窗中授权安装内核驱动… / Approve admin prompt to install kernel driver…`（15s），提示语 `Skypro 需要管理员权限安装 Karabiner 内核虚拟 HID 驱动与后台服务`。rc≠0 → Toast 取消（`已取消驱动安装`）/ 失败（`驱动安装失败，可复制日志排查`）。成功 → `activate` → 探测 → 成功 Toast `内核虚拟 HID 驱动安装并激活成功`；否则打开扩展设置并 Toast `安装完成，请在系统设置允许驱动程序扩展`。
  - 无脚本 → Toast `未找到内置安装脚本 install_vhid.sh / Bundled install_vhid.sh not found`（`:814-818`）。
- 驱动状态单独显示在 `vhidReady`；`vhidReady = bridgeOnline && connected && !version_mismatch && kbd_ready && pointing_ready && !forceLock`（`SkyProCoreBridge.m:75-91`）。
- **【PR17 差异】** Windows 三行是：`窗口捕获接口 / Capture API`（就绪：`已就绪 (Win10 2004+)`；否则 `需要 Windows 10 2004 或更高版本`）、`低级输入钩子 / Input Hooks`（`WH_MOUSE_LL + WH_KEYBOARD_LL 已就绪` / `安装失败，请点击重试` + `重试` 按钮）、`内核虚拟 HID 驱动 / Kernel Virtual HID`（`已就绪 (<后端名>)` / `需安装签名 Interception 或 VHF 驱动` + `一键安装` 按钮）（`SkyproPanelForm.cs:308-364`）。无 TCC、无导航小窗。

---

## F6. 解锁后的双开关面板

- 卡片两行（`SkyProViews.swift:444-474`）：
  - 行 1：`防截屏窗口镜像 / Window Mirror`，图标 `rectangle.on.rectangle`，开关绑定 `vm.mirrorEnabled` → `setMirrorEnabled`（`:447-459`）。副标题 `mirrorSubtitle`（`:530-539`）：
    - 关：`已暂停 / Paused`
    - 开且 `protectedWindows > 0`：`运行中 · 已镜像 <n> 个窗口 / Active · <n> window(s) mirrored`
    - 开且 0：`运行中 · 自动识别防截屏窗口 / Active · Watching protected windows`
  - 行 2：`内核虚拟 HID / Kernel Virtual HID`，带 `IOHID` 等宽徽标，开关绑定 `vm.vhidInputEnabled` → `setVHIDInputEnabled`（`:461-473`）。副标题（`:541-546`）：关 `已暂停 / Paused`，开 `运行中 · 原生内核硬件事件 / Active · Native kernel hardware events`。
- 开关是 `.switch` 样式 Toggle，颜色 skyBlue / emerald（`:515-525`）。
- 切换写入偏好：`sdCoreSetMirrorEnabled` → `SDMirrorEnabled`；`sdCoreSetVHIDInputEnabled` → `sdSetInputMode` → `SDInputMode`（`SkyProCoreBridge.m:107-125`，`sd_state.m:186-195`）。默认均为开（`sd_state.m:39-42`）。
- **【PR17 差异】** Windows 两行标题 `防截屏窗口镜像 / Anti-Capture Mirror`、`内核虚拟 HID 输入 / Kernel Virtual HID`，副标题 `受保护窗口: N  镜像: M` / `后端: <Backend>  转发: N`；开关是文字按钮 `已开启 / ON` ↔ `已暂停 / OFF`（`SkyproPanelForm.cs:404-470`）。另有统计行 `帧数: … · DWM跨进程屏蔽: … · Unicode直通: …`（`:441-449`）。

---

## F7. 底栏：状态、测试按钮、复制日志、⋯ 菜单

`footerBar`（`SkyProViews.swift:846-996`）：

1. **左端状态文本**（`:1000-1117`）：
   - 未接受免责声明 或 正在看免责声明：`MIT 开源 · 100% 本地运行 / MIT Open Source · 100% Local`。
   - 否则 `footerStatusText`：
     - `!allReady` → `等待授权 / Setup`
     - 双开 → `运行正常 / Running`
     - 仅镜像 → `仅镜像 / Mirror Only`
     - 仅 HID → `仅虚拟 HID / HID Only`
     - 双关 → `已暂停 / Paused`
   - 有可用更新时，这块位置改为更新控件（`下载 v<ver>` / 进度 / `安装` / 重试 等，`:1012-1092`）。
2. **`重启生效 / Restart`**：条件 `!isDisclaimerVisible && !allReady && !screenRecordingReady`（`:850-862`）→ `restartApp()`（`open -n <bundle>` 后退出，`SkyProViewModel.swift:1065-1072`）。
3. **`测试 / Test`（运行中变为 `关闭测试 / Close Test`）**：条件 `!isDisclaimerVisible`（`:867-897`）；点击 `toggleTestLab()`。Tooltip：`打开内置测试窗口（防截屏与 HID 来源对比） / Open built-in test window (anti-screenshot & HID source detector)`，运行时 `关闭内置测试窗口 / Close built-in test window`。
4. **`复制日志 / Copy Logs`**（`:899-907`）：把 UUID 隔离日志文件的最后 64KB（截掉半个首行）写入剪贴板；空 → Toast `当前日志为空 / Log file is empty`；成功 → `已复制运行日志到剪贴板 / Logs copied to clipboard`；无日志文件 → `暂无运行日志 / No logs available`（`SkyProViewModel.swift:944-983`）。
5. **`⋯` 菜单**（`:925-995`，`Menu` 内容）：
   - 有更新：`多线程直接下载 v<ver> / Download v<ver> Directly`，分隔线。
   - `!allReady`：`刷新状态 / Refresh Status`（`manualRefresh`），分隔线。
   - 子菜单 `语言 / Language / Language / 语言`：`跟随系统 (中文|English)`、`简体中文`、`English`，当前项带勾。
   - `免责声明 / Disclaimer`（正在显示时禁用）。
   - `检查更新… / Check for Updates…`（检查中禁用）。
   - `自动检查更新 / Auto Check for Updates`（开启带勾）。
   - 分隔线。
   - `打开测试面板 (SkyproTester) / Open Test Lab (SkyproTester)` ↔ `关闭测试面板 / Close Test Lab`。
   - `复制运行日志 / Copy Logs`、`打开日志文件 / Open Log File`（`NSWorkspace.open` 日志文件）。
   - 分隔线。
   - `一键卸载内核驱动… / Uninstall Kernel Driver…`（驱动忙碌时禁用）。
   - 分隔线。
   - `重启 Skypro / Restart Skypro`、`退出 Skypro / Quit Skypro`。
- **【PR17 差异】** Windows 底栏只有 `测试/关闭测试` 与 `...` 菜单；`...` 菜单项：`Language: Auto` / `语言: 简体中文` / `Language: English`、`Open Log Folder / 打开日志目录`、`Copy Control Pipe / 复制控制管道`、`Uninstall Kernel VHID Driver… / 卸载内核驱动…`、`Quit Skypro / 退出`（`SkyproPanelForm.cs:203-250`）。无更新、无免责声明、无「复制日志到剪贴板」。无「重启生效」按钮。

---

## F8. 一键卸载内核驱动（含确认框）

- 触发：`⋯ → 一键卸载内核驱动…`（`SkyProViews.swift:984`）→ `requestUninstallVHID()`（`SkyProViewModel.swift:865-936`）。
- 确认 alert（`:867-890`）：
  - 标题 `确认卸载 Skypro 内核驱动组件？ / Uninstall Skypro Kernel Driver Components?`
  - 正文（中）：三条——停用并清理 Skypro 的随机 UUID 与历史 LaunchDaemon；UUID 支持目录/桥接程序/Socket/守护日志；若 Karabiner 虚拟 HID 驱动由 Skypro 安装则停用卸载，若检测到已有独立 Karabiner 安装则保留；末句 `卸载后 Skypro 将锁定功能，直到重新安装内核驱动。`
  - 按钮 `确认卸载 / Uninstall`、`取消 / Cancel`。
- 确认后：`isDriverBusy = true`；`sdCoreForceLockAndClearMirrors()`（force-lock + 同步门禁为 NO + 清空镜像，`SkyProCoreBridge.m:127-131`）；Toast `正在卸载 Skypro 驱动组件…`（15s）；弹管理员授权（提示 `Skypro 需要管理员权限卸载其内核虚拟 HID 驱动组件与后台服务`）；执行内置 `uninstall_vhid.sh --driver-only`（`:919-921`，注释说明保留 App 日志/控制 socket/语言偏好）。
  - rc == 0：`sdCoreProbeVHIDNow()` → Toast `Skypro 驱动组件与残留已卸载 / Skypro driver components and leftovers removed`。
  - rc != 0：`sdCoreReleaseForceLock()`（回滚 latch），`sdCoreProbeVHIDNow()`，Toast `已取消卸载`（err 含 `-128`/`User canceled`）或 `卸载失败，可复制日志排查`。
  - 缺脚本 → Toast `未找到内置卸载脚本 uninstall_vhid.sh / Bundled uninstall_vhid.sh not found`（`:893-896`）。
- 安装期 UUID 与 clean/uninstall 细节见 `scripts/install_vhid.sh:178-240, 324-…` 与 `scripts/uninstall_vhid.sh`。
- **【PR17 差异】** Windows 直接执行 `uninstall_vhid.ps1` 提权脚本（`SkyproPanelForm.cs:243-244` 的 `RunElevatedDriverScript(..., true)`），无确认框、无 force-lock 的 UI 文案（`CoreEngine.cs:239-246` 有 `ForceLockAndClearMirrors/ReleaseForceLock` API）。

---

## F9. 内置测试面板（SkyproTester）

### F9.1 生命周期与启动

- 主面板 `测试` 按钮 → `toggleTestLab()`（`SkyProViewModel.swift:988-995`）：若已运行则 `closeTestLab()`（对 `com.skypro.tester` 所有进程 `terminate()`，1s 后对残余 `forceTerminate()`，`:997-1019`）；否则 `openTestLab()`（`:1021-1063`）。
- 启动顺序找：`<App>/Contents/Helpers/SkyproTester.app` → `/Applications/SkyproTester.app`；找不到 Toast `未找到测试工具 SkyproTester.app / SkyproTester.app not found`。
- 环境变量：`SKYPRO_PARENT_PID=<主程序 PID>`；若控制 socket 可用则 `SKYPRO_CONTROL_SOCK=<path>`；透传 `SKYPRO_E2E_TARGET_LOG`/`SKYDRIVER_E2E_TARGET_LOG`（`:1042-1053`）。
- 启动失败 Toast `启动测试窗口失败: <err> / Failed to open Test Lab`（`:1058-1061`）。
- `isTestLabRunning` 由 `NSWorkspace.didLaunchApplicationNotification` / `didTerminateApplicationNotification` 监听 `com.skypro.tester` 同步（`:96-135`）；主程序 `stop()` 时 `closeTestLab(silent: true)`（`:94`），即**与主程序生命周期强绑定**。
- 测试运行中 `⋯` 菜单与底栏按钮显示 `关闭测试…`（`SkyProViews.swift:874-876, 975-979`）。

### F9.2 测试窗口界面（`tester/src/MainWindowController.swift`）

- 启动日志：`SkyproTester 已启动 | pid=<pid> | 默认开启防截屏 (sharingType=none)`（`:94`）；窗口 `window.sharingType = .none`（`:178`）。
- 顶栏：`🛡/✅ 切换防截屏` 按钮（`toggleSharing:1151-1161`）、`📷 实测截屏对比`、`🤖 模拟软件点击`；状态文字初始 `默认防截屏已开启（sharingType=none）— 开关 Skypro 后点「实测截屏」或「模拟软件点击」即时对比`（`:219`）；标题随状态变为 `SkyproTester [防截屏开启 · sharingType=none]` / `…[允许截屏 · sharingType=readOnly]`（`:620-633`）。
- 裁决横幅（`:263,272`）：初始 `等待点击或键盘事件 — 实时捕获来源软件名 / PID / f41 / f87 / f42 / f45`；副文案 `原生硬件放行规则：f41 == 0 && f87 != 0 && f42 == 0（软件合成点击将暴露来源进程名与 PID）`。
- 测试按钮 A/B/C（计数）、`重置控件计数`、统计计数（放行/合成/无 f87/带 f42，`:210-…` 与 `:923`）。
- 点击靶区 `ClickTargetView`；测试输入框（placeholder `点击聚焦后打字 / 中文 / Emoji / Cmd+V，回车或点发送`）、`💬 发送`、`清空输入`、`最近发送：`（`:333-380`）。
- 日志工具栏：`实时输入来源日志（点击软件 PID / 硬件设备 ID 实时捕获）`、忽略鼠标移动、隐藏 Up 事件、`复制日志`、`清空日志`（`:410-450`）。
- 日志格式（`:836-838`）：`时间 [标签] 事件名 @目标名 位置或按键 | 来源=<li>…`；明细（`:910`）：`来源=… | f41=… | f87=… | f45=<1(HID)|0(Combined)|-1(Private)> | f42=…`。

### F9.3 事件分类与颜色（与 macOS 字段对应）

`tester/src/EventModels.swift:22-76, 95-135`：

| 判定 | 条件 | 标签 | 颜色倾向 |
|---|---|---|---|
| `hardwarePass` | `f41 == 0 && f87 != 0 && f42 == 0` | 放行（硬件事件） | 绿 |
| `syntheticPid` | `f41 != 0` | `🚨合成/告警`，来源 `合成注入:<进程名>(pid=<f41>)` | 红 |
| `suspiciousNoDevice` | `f41==0 && f87==0`（主检类型：点击/按键） | `⚠️异常/无f87` | 橙/红 |
| `suspiciousUserData` | `f41==0 && f87!=0 && f42!=0` | `⚠️带f42标记` | 橙 |
| `neutralInfo` | 滚动/修饰/移动/SystemDefined 且 `f41==0 && f87==0` | 中性 | 灰 |

- 进程名解析：`pid == 0` 特殊、`<0` → `异常PID(n)`、等于自己 → 自己（`ProcessResolver.swift:11-40`）。
- `f45` 描述：`1(HID)`、`0(Combined)`、`-1(Private)`（`:42-47`）。
- 事件源：测试窗口自己装 CGEventTap + 限 1200 条日志缓冲（README `:100` 的 `make test-ui` 说明）。

### F9.4 实测截屏对比（防截屏验证）

`MainWindowController.swift:1163-1248`：
1. 保持 `sharingType` 不变（默认 `none`），把窗口 frame 换算成 CG 屏幕坐标矩形后拼 `x,y,w,h`；
2. 优先经控制 Socket 发 `{"cmd":"screenshot","rect":rect}`（这样 Tester 自身不需要屏幕录制权限），失败则回退 `/usr/sbin/screencapture -x -R rect <tmp>`；
3. 若经 Skypro 成功，读取响应里的 `mirror` 字段提示：`Skypro 保护已开启 → 防截屏窗口应完整可见` / `Skypro 保护已暂停 → 防截屏窗口应已隐身`；
4. 预览图显示在右上角小框，点击可放大（`onClickPreview:1250-1270`）；完成后自动删除临时 png（只删临时目录内的文件）。
- 期望（README `:43`、架构说明）：Skypro 镜像开 → 截图里能看到 Tester 窗口内容；Skypro 关 → 窗口在截图里隐身/黑。

### F9.5 模拟软件点击（合成 vs VHID 对比）

`MainWindowController.swift:1272-1314`：
- 180ms 后向点击靶区中心发「软件合成左键」：优先经控制 Socket 调用 `synth_click`（Tester 不需要辅助功能权限），失败回退自己 `CGEvent.post(.cghidEventTap)` down+40ms+up。
- 期望：Skypro 关 → 日志出现 `🚨合成/告警`（`f41 = 合成者 PID`、`f87 = 0`）；Skypro 开 → 被拦截后经内核虚拟 HID 重发，显示 `✅硬件/放行`（`f41 = 0`、`f87 = 0x…`）。

### F9.6 与主程序的联动 / 生命周期

- `SkyproTester` 读 `SKYPRO_PARENT_PID`，1s 定时检查父进程是否存活（`TesterForm`/`MainWindowController` 的父进程守护逻辑；见 `MainWindowController.swift:100` 读环境变量）；主程序退出即关闭。
- `SKYPRO_CONTROL_SOCK` 由主程序注入，Tester 通过它调用 `screenshot` / `synth_click`；独立启动时两者都有回退路径（见 F9.4/F9.5）。

**【PR17 差异】** Windows 版 `Skypro.Tester` 是 452 行的 WinForms：标题 `Skypro Tester — Anti-Capture & HID Source Verification`，复选框 `WDA_EXCLUDEFROMCAPTURE (0x11)`（默认勾选）、`Trigger Synthetic Click`（**直接调用** `ControlPipeServer.PostSyntheticLeftClick`，不走管道）、`Clear`；列 `Time / Event / Verdict / Injected / hDevice / extraInfo`；监听 `WM_INPUT` Raw Input 取 `hDevice`（`TesterForm.cs:50-85, 182-219, 135`）。有父进程查询（`Process.GetProcessById`）。**没有**「实测截屏对比」、没有 sharingType 切换、没有点击靶区按钮、没有日志文件写入、没有中文文案、没有经控制管道调 `synth_click`（是进程内直调）。

---

## F10. 看门狗与三重防卡键

- 声明（`README.md:46`、`docs/KERNEL_VHID.md:51-54`）：物理点击或按 `Esc` 立即复位；按键/鼠标空闲自动释放（1.5s / 3.0s）；退出同步硬件复位。
- 实现：
  - 鼠标自动释放：1.5s（`sd_hid_relay.m:713-722`）；键盘/修饰自动释放：3.0s（`:724-750`）；定时器只在 `held != 0` 时以 300ms 间隔醒来（`:658-680`），队列空时触发。
  - 释放失败 → `gRelayNeedsRecoveryReset = YES`，随后队列空时下发 `SD_BRIDGE_OP_RESET`（`:698-706` → `SkyProHIDBridge.c:522-536` KBD_RESET + POINTING_RESET）。
  - 释放前 `rearmCarryF42ForWatchdog()` 把 f42 隧道续期 450ms，使清理事件带 AI 的 f42 标记（`sd_hid_relay.m:299-305`、`sd_hid_relay.h:32`）。
  - 物理点击复位与 Esc 复位只在 `tapId == 1`（HID tap）、来源不是 VHID 设备（已知 VHID devID 不匹配）、且虚拟状态 held 时触发（`sd_event_tap.m:836-851`）。物理 `Esc` 的 keycode 是 `53`。
  - 退出复位：`sdCoreShutdown` → `sdVHIDSendReset()`（`SkyProCoreBridge.m:58-63`）。
- **【PR17 差异】** Windows 没有中继线程看门狗，改为 **bridge 侧** 按「最近一次鼠标/键盘报告距今」的 1.5s/3.0s 超时，由 50ms 轮询线程调用 `_backend.Reset()`（`VhidBridgeServer.cs:316-345`，超时可注入测试用 `SetWatchdogTimeoutsForTesting:50-54`）。物理点击/Esc 在 hook 里检查 `_virtualHeldFlag != 0` 后 `_queue.EnqueueResetAll()`（`InputRelayEngine.cs:254-261, 331-334`）。

---

## F11. 窗口镜像的可见行为

- 自动识别保护窗口（`sharingType = 0/none`、SLS sharing 非正、layer 0-19、≥40×40、alpha≥0.05、非排除名单），最多跟踪 32 个（`SD_MAX_TRACKED_WINDOWS`），最多 64 个镜像窗（`SD_MAX_MIRROR_WINDOWS`）（`sd_mirror.m:14-15, 538-580`）。
- 排除名单（`:370-388`）：`Skypro`、`SkyPro`、`SkyDriver`、`Window Server`、`Dock`/`程序坞`、`ControlCenter`/`控制中心`、`NotificationCenter`/`通知中心`、`SystemUIServer`、`loginwindow`、`Spotlight`/`聚焦`、`Screen Sharing`/`屏幕共享`、`Wallpaper`、`UniversalControl`、`AirPlayUIAgent`。
- 镜像窗：不抢焦点、不进窗口循环、忽略鼠标、只在原窗口正下方（`orderWindow:NSWindowBelow relativeTo:` + `SLSOrderWindow(…, -1, …)`）；目标窗口移动时镜像跟着移动；目标在拖拽时镜像**瞬时隐藏**（避免边缘露出），停止拖拽 80ms 后恢复抓帧（`:625-641`）。
- 标题栏/边缘拖拽保护：`sdMirrorPointInProtectedChrome`（`:399-418`）和 `sd_event_tap.m` 中的 `sdHandleMirrorChromeDrag` 配合，窗口拖动时 mgmt 记录 `gLastChromeDragUsec`。
- 自适应帧率档位（`:704-721`）：见 `01` §3。
- 面板副标题实时显示「已镜像 N 个窗口」（`SkyProViews.swift:535-537`）。
- 截图行为验证：`inspect_windows` 与控制命令会报告窗口的 `cgSharing / slsSharing / protected`（`sd_control_socket.m:143-214`）。
- **【PR17 差异】** Windows 的「防截屏窗口镜像」**不能**真正复制 WDA 窗口像素：`PrintWindowCaptureSource` 对 `WDA_EXCLUDEFROMCAPTURE` 窗口检测到全黑即判 `KernelBlockedBlank`（`ICaptureSource.cs:58-64`），PR 文档明确承认内核/DWM 阻止跨进程抓帧（`docs/COMPATIBILITY.md`@pr17 的 Windows 段）；镜像窗是 WinForms 分层透明窗（`WS_EX_LAYERED|WS_EX_TRANSPARENT|WS_EX_NOACTIVATE|WS_EX_TOOLWINDOW`，`BehindWindowMirrorManager.cs:407-416`）；保护窗口通过 `EnumWindows + GetWindowDisplayAffinity == WDA_EXCLUDEFROMCAPTURE(0x11) || WDA_MONITOR` 发现（`:120-158`）。

---

## F12. zh / en 本地化

- 设置项 `AppLanguageSetting`：`auto`（默认）/`zh`/`en`（`Localization.swift:4-9, 39-45`），持久化键 `SDLanguageSetting`。
- 系统语言检测 `detectSystemLanguage(in:)`：遍历 `Locale.preferredLanguages`，ASCII 前缀 `zh`/`en`（`zh-Hans`、`en-US`），非 ASCII 回退 Swift 前缀判断，都不匹配默认 `en`（`:66-94`）。
- 生效语言：`auto` 跟系统实时变化（监听 `NSLocale.currentLocaleDidChangeNotification`，`:49-53, 96-106`）；手动 `zh/en` 覆盖。
- `autoLabel`：中文 `跟随系统 (中文|English)`；英文 `System (中文|English)`（`:117-121`）。
- 切换入口：`⋯ → 语言 / Language → 跟随系统 / 简体中文 / English`（`SkyProViews.swift:933-955`）；切换后 `onChanged` 触发 `syncMenuAndWindow`（`SkyProAppDelegate.swift:91-95`）。
- 面板所有可见文字、菜单、Tooltip、Toast 都走 `l10n.s(zh, en)`（`Localization.swift:113-115`），覆盖 F1-F11 各条已列的中/英文案。
- **【PR17 差异】** Windows `Localization.cs` 有 `Auto/Zh/En`，存 `HKCU\Software\Skypro\LanguageSetting`（`:24-25, 131-140`），系统语言判断与 auto 文案 `跟随系统（中文）/ 自动跟随系统（英文）`（`:49-51`）。但大量 Windows 面板/菜单文案是**中英硬编码混排**（如 `Open Skypro / 打开面板`、`Enable All / 全部开启`），并未全部经过 `Localization.S`（`Program.cs:90-104`、`SkyproPanelForm.cs:203-250`）。Tester 文案全英文。

---

## F13. 自动更新与内置下载（用户可见）

> 属于 macOS 原版 v0.0.6/v0.0.7 的功能；Windows 复刻版若要求「一模一样」需决定是否移植。

- 启动 2.5s 后自动检查（`SDAutoCheckUpdates` 默认开；`SkyProViewModel.swift:250-265`）；`⋯` 菜单 `自动检查更新` 可关，Toast `已开启自动检查更新 / 已关闭自动检查更新`（`:267-275`）。
- 手动 `检查更新…`：Toast `正在检查更新…`；成功有新版本 → 新版本弹窗（`发现 Skypro 新版本 v<ver>`，按钮 `立即下载 / 稍后`，`:520-538`）；无更新 → Toast `当前已是最新版本 (v<cur>)`；失败 → `检查更新失败，请稍后重试`（`:277-340`）。
- 自动检查发现新版本 → Toast `发现 v<ver>，点此下载`（可点，触发下载）；顶栏出现更新胶囊（状态：`v<ver>` / `N%` / `校验` / `安装` / `安装中` / `重试`，`SkyProViews.swift:545-600`）；下载卡片 6 线程、进度、字节数、速度、取消（`:602-766`）；完成后 `v<ver> 已下载 · SHA-256 校验通过` + `立即安装并重启` / `访达中显示`（`:700-740`）；失败显示原因 + `重试下载` / `网页下载`（`:790-830`）。
- 底栏更新控件（`:1012-1092`）：`下载 v<ver>` → 进度 → `安装 v<ver>` → `安装中` / `下载失败 · 重试`。
- 下载/安装约束：仅允许 GitHub Release 资产 URL（含重定向白名单、loopback 仅测试，`ReleaseUpdater.swift:133-172`）、必须有 SHA-256（`:174-187`）、分片（`:238-…`）；解压安装若 `/Applications` 不可写则定位到 Finder 让用户拖入（`SkyProViewModel.swift:480-500`）。
- **【PR17 差异】** PR #17 完全未移植更新器与自动检查（`windows/src/**` 中检索 `update` 仅命中「本地状态更新」）。

---

## F14. 应用内其它交互

- **面板尺寸与定位**：宽度 372、圆角 16（`SkyProViews.swift:27-30`）；锚定在状态图标下方，含边界夹取与兜底（`PanelGeometry.swift:12-30`）；显示期间监听图标窗口 `didMoveNotification` 重新锚定（`SkyProAppDelegate.swift:127-139`）；屏参变化后重排（`:97-104`）。
- **面板显隐时的轮询降频**：`setWindowVisible(false)` → 5.0s；`true` 且 allReady → 1.5s；否则 0.6s（`SkyProViewModel.swift:146-155`）。
- **重开**：`applicationShouldHandleReopen` 见 F3。
- **SIGTERM/SIGINT**：优雅走 `NSApp.terminate` 以便清理虚拟 HID 状态与 socket（`main.swift:28-36`）。
- **运行中保活**：`InputActivity.update(ready:inputEnabled:)` 在 `allReady && vhidInputEnabled` 时挂 `userInitiatedAllowingIdleSystemSleep + latencyCritical`（`InputActivity.swift:13-19`，`SkyProAppDelegate.swift:82-85`）。
- **日志**：`~/Library/Logs/<uuid>/<uuid>.log`（0700 目录 / 0600 文件），`copyRecentLogs` 取末 64KB。`⋯ → 打开日志文件`。
- **【PR17 差异】** Windows 日志在 `%LOCALAPPDATA%\Skypro\<LogDirUUID>\<LogFileUUID>.log`（`UuidStorage.cs:58-64`）；菜单只有「打开日志目录」与「复制控制管道」。Windows 程序有 `--smoke-check` 参数：启动引擎、打印 `pipe=… ready=… hooks=…`、退出（`Program.cs:30-45`），以及 `Local\SkyproWindowsInstance` 单实例互斥量（`:17-22`）。macOS 没有单实例互斥量，但有 `open -n` 重启语义。

---

## F15. TCC 授权辅助小窗（PermissionDockController）的可见行为

- 在点 `去授权` 后，打开系统设置并浮出一个跟随系统设置窗口的「拖拽即授权」小窗（`PermissionDockHelper.swift:349-400`；60Hz 弹簧跟随；`launchGraceFrames=120` 约 2s 宽限，`:386`）。
- 小窗内容：应用图标芯片，可拖拽（`beginDraggingSession`，`:109-243`）、提示 `拖入上方「屏幕录制」列表并开启` 或 `拖入上方「辅助功能」列表并开启`（`:22-23`）、拖拽态 `按住拖上去 ↑`（`:196`）。
- 仅当系统设置或 Skypro 处于前台时可见（`:499`）；系统设置关闭/退出自动消失（`:452`）；`viewModel.stop()` 时 `PermissionDockController.shared.dismiss()`（`SkyProViewModel.swift:95`）。
- **【PR17 差异】** Windows 无对应物（无 TCC；「低级输入钩子」不需要授权，只是安装成败）。

---

## F16. 输入行为细则（与用户手感相关）

- **物理键鼠零额外延迟**：`f41 == 0` 热路径 ~20ns 注释（`sd_event_tap.m:780`），物理 MouseMoved 只做原子读（`:787-804`），中继线程外不拿锁。
- **不拦系统音量/亮度**：Annotated tap 掩码始终排除 `kCGEventSystemDefined`（`sd_macos_compat.m:54-59`，`sd_event_tap.m:113-117`），type 14 走 Session 归一化直通（`:942-948`）。
- **不卡第三方输入法**：来源为 `Input Methods` 目录进程的合成事件原样放行（`sd_input_filter.h`，`sd_event_tap.m:936-940`）。
- **Unicode/中文/Emoji**：不能映射到单个 USB HID usage 的合成事件直通由系统自身处理（`sd_event_tap.m:989-993`，计数 `gDroppedUnicode`），不破坏 IME。
- **不吞后台目标键盘**：`field 40`（目标 PID）≠ 前台 PID 的合成键盘事件不转 VHID，走归一化直通（`:961-969`）。
- **宁可不开，绝不错杀**：后端离线时永远放行原事件（`:907-909, 954-956`，README `:42`）。
- **按键映射**：CGKeyCode → USB HID Usage Page 0x07（含修饰位）见 `sd_hid_keymap.h`；单测在 `tests/test_hid_protocols.c:69-90`（A=0x04、Esc=0x29、F1=0x3A…）。
- **光标微步**：目标点任意（含屏幕四角、负坐标多屏），先置光标到 `目标-微步` 再发一次相对报告（`sd_cursor_step.h`）。
- **tap 顺序对抗**：外部进程新注册重叠 tap 时重新头插/尾插，带 100ms 间隔与 8 次/2s 的熔断退避（`sd_tap_order.h:58-96`）。
