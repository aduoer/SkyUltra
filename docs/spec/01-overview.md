# 01 · Skypro 整体架构、组件与数据流

> 来源基线
> - macOS 原版：`reference/Skypro` 分支 `main`，commit `3caad49`（v0.0.7，`resources/Info.plist:21` 中 `CFBundleShortVersionString = 0.0.7`）。
> - Windows 移植：本地分支 `pr17`，commit `fde71fa`，来自 `git fetch origin pull/17/head:pr17`，对应 GitHub PR #17（`feat(windows): add Windows port with dual-backend VHID, named-pipe RPC, and tester`）。
> - 仓库内 main 共 77 个受版本控制文件（`git ls-files | wc -l` = 77，约 23,466 行），PR #17 的树共 122 个文件。
> - 本文只描述架构与数据流；逐项行为见 `02-features.md`，控制接口见 `03-control-api.md`，Windows 移植见 `04-pr17-windows-port.md`，验收见 `05-acceptance-checklist.md`，平台对照见 `06-windows-mapping.md`。

---

## 1. 产品定位

Skypro 是 macOS（Apple Silicon）菜单栏常驻工具，目标是「防止被 AI Computer Use 点击的软件检测」：把「软件合成」的鼠标/键盘事件在系统最底层（`CGEventTap`）拦下，改由内核虚拟 HID（DriverKit）以真实硬件事件的身份重新发出；同时把「防截屏（`sharingType = none`）」窗口在屏幕底层镜像出来，让截屏/录屏里仍能看到窗口内容。全程不 Hook、不注入目标进程、不关 SIP（`README.md:11`、`README.md:33-46`、`docs/KERNEL_VHID.md:13-16`）。

免责声明定位为「中立通用工具，不针对任何特定软件」（`README.md:56-70`、`src/ui/SkyProViews.swift:208-247`）。

---

## 2. 组件清单

### 2.1 进程 / 产物

| 产物 | 构建位置 | 说明 |
|---|---|---|
| `Skypro.app` | `build.sh:6-13`；`resources/Info.plist:24` 里 `LSUIElement = false`，运行时 `setActivationPolicy(.accessory)`（`src/ui/main.swift:34`） | 主菜单栏 App：SwiftUI 面板 + C/OC 实时引擎 + 内嵌 `SkyproHIDBridge` 二进制 |
| `Skypro.app/Contents/Helpers/SkyproTester.app` | `build.sh:6,79-92`；bundle id `com.skypro.tester`（`tester/resources/Info.plist:8`） | 内置独立测试面板（经控制 Socket 调用主程序能力，免额外授权） |
| `SkyproHIDBridge`（root LaunchDaemon） | `build.sh:71-77`；安装为 `/Library/LaunchDaemons/com.local.<uuid>.plist`（`docs/KERNEL_VHID.md:14`） | 以 root 身份连 Karabiner VirtualHIDDevice 守护进程的 root-only Socket，向 App 暴露 0600 本地二进制 Socket |
| 第三方驱动 `Karabiner-DriverKit-VirtualHIDDevice v9.0.0` | 离线 `.pkg` 随 App 打包，`scripts/install_vhid.sh:27-37` 校验 SHA-256 + 公证 Team ID | Apple 公证的 DriverKit 系统扩展，在 IOHID 层原生产生硬件事件 |
| `SkyproTester`（内置测试） | `tester/src/*` | 独立进程，`SKYPRO_PARENT_PID` 传入父 PID（`SkyProViewModel.swift:1042-1045`） |
| `tests/sd_e2e_test.m` + `tests/run_e2e_suite.py` | `Makefile:47-48` 的 `e2e` 目标 | 端到端测试，通过 `Skypro --e2e-test <targetPid>` 驱动（`src/ui/main.swift:14-26`） |

### 2.2 主程序内部模块

**UI 层（Swift，`src/ui/`）**

| 文件 | 角色 | 关键点 |
|---|---|---|
| `main.swift` | 进程入口 | `--check-tcc` 子进程探针（:9-13）；`--e2e-test` 入口（:14-26）；SIGTERM/SIGINT 走 `NSApp.terminate`（:28-36）；`setActivationPolicy(.accessory)`（:34） |
| `SkyProAppDelegate.swift` | 状态栏图标、弹出面板、右键菜单、窗口锚定 | `NSStatusItem` + `SkyproPopoverPanel`（:398-430）；图标三态绘制（:223-345）；左键开关面板 / 右键弹菜单（:567-584） |
| `SkyProViewModel.swift` | 状态机与全部动作 | `MenuBarFillState`（:5-9）；轮询快照 `refreshNow`（:188-221）；双开关（:626-648）；提权装/卸驱动（:782-936）；测试面板生命周期（:988-1063） |
| `SkyProViews.swift` | SwiftUI 面板根视图 | 根布局与三段式门禁（:82-133）；免责声明卡（:201-329）；准入卡（:331-376）；解锁面板（:444-474）；底栏与 `⋯` 菜单（:846-996） |
| `Localization.swift` | zh/en/auto 本地化与版本比较 | `L10n`（:16-121）；`AppVersion`（:123-218） |
| `PanelGeometry.swift` | 面板锚定在状态图标下方 | `anchoredFrame`（:12-26）、`fallbackFrame`（:28-30） |
| `PermissionDockHelper.swift` | 「拖拽即授权」引导小窗 | `PermissionDockController.show(for:onGranted:)`（:376），面板 level `.popUpMenu`（:400），跟随系统设置窗口（:592-600） |
| `ReleaseUpdater.swift` | 内置多线程更新器 | 分片下载 + SHA-256 校验 + 替换重启（`src/ui/SkyProViewModel.swift:346-420`、`ReleaseUpdater.swift:675` `installDownloadedZipAndRelaunch`） |
| `InputActivity.swift` | 防止系统空转/低功耗休眠 | `beginActivity(.userInitiatedAllowingIdleSystemSleep + .latencyCritical)`（:13-19） |

**核心引擎（C / Objective-C，`src/app/` + `src/common/`）**

| 文件 | 角色 | 要点 |
|---|---|---|
| `SkyProCoreBridge.m` | Swift ↔ C 引擎薄桥 | `sdCoreBootstrap()`（:20-56）；`sdCorePollSnapshot`（:64-105） |
| `sd_state.h/.m` | 全局原子状态、日志、偏好、RT 提权、force-lock | 原子量清单 `sd_state.h:50-92`；日志 `~/Library/Logs/<uuid>/<uuid>.log`（`sd_state.m:104-135`）；force-lock 状态机（`sd_state.m:196-263`） |
| `sd_control_socket.h/.m` | 控制 Socket 服务端 | UUID 路径（:25-61）；JSON 行分发（:219-373）；`getpeereid` 鉴权（:452-466） |
| `sd_event_tap.h/.m` | 实时 `CGEventTap` 引擎 | 5 个 tap（:27-31）；事件掩码（:99-122）；热路径判定（:780-998） |
| `sd_hid_relay.h/.m` | 异步 HID 中继队列 + 看门狗 | 队列容量 256（:18）；工作线程（:650-753）；看门狗（:713-750） |
| `sd_mirror.h/.m` | 防截屏窗口发现与底层镜像 | `captureThread`（:482-726）；`applyPendingSnapshotOnMain`（:248-368）；排除名单（:370-388） |
| `sd_skylight.h/.m` | SkyLight 私有 API 动态加载 | `dlopen`/`dlsym`（:26-63）；`sdSLSCaptureWindow`（:65-75）；`sdSLSOrderWindow`（:77-82）；`sdSLSGetWindowSharingState`（:84-89） |
| `sd_vhid_client.h/.m` | 双通道客户端 | 中继/状态两个 fd（:21-24）；对端 UID 必须 root（:180-195）；IOKit 学习 VHID 设备 ID（:305-365） |
| `SkyProCoreBridge.h` | Swift 可见 C API 与 `SkyProStatusSnapshot` |
| `src/bridge/SkyProHIDBridge.c` | root 桥守护进程 | 与 Karabiner 长连接+心跳（:310-458）；对外 `SD_BRIDGE_OP_*` 协议（:475-540）；`main`（:769） |
| `sd_vhid_proto.h` | Karabiner v9.0.0 线协议 & Bridge 协议 | `SDKarabinerKbdParams` 24B、`Pointing` 8B、`Keyboard` 67B（:76-85）；`SDBridgeRequest/Reply`（:99-120） |
| `sd_macos_compat.h/.m` | macOS 版本兼容收口 | `slsCaptureOpts` 13/14→`0x4`、15+→`0x5`（`sd_macos_compat.m:45-52`）；Annotated tap 排除 SystemDefined（:54-59） |
| `sd_input_filter.h` | IME 进程路径过滤 | 三个 `Input Methods` 目录前缀（:16-38） |
| `sd_tap_order.h` | Tap 顺序审计与重排限流 | `CGGetEventTapList` 判定（:27-53）；限流 100ms 间隔 / 2s 窗口 8 次 / 2s 退避（:59-62） |
| `sd_hid_keymap.h` | CGKeyCode ↔ USB HID usage / 修饰位 | 供中继线程组装 67B 键盘报告 |
| `sd_cursor_step.h` | 1 像素微步选择 | 多屏/负坐标/边缘也能一发命中目标点（:11-56） |

**内置测试工具（`tester/`）**

| 文件 | 角色 |
|---|---|
| `tester/src/main.swift` | 独立 App 入口（7 行） |
| `tester/src/MainWindowController.swift` | 测试窗口：默认 `sharingType = .none`（:94,178）、共享切换（:1151-1161）、实测截屏对比（:1163-1248）、模拟软件点击（:1272-1314） |
| `tester/src/EventModels.swift` | 事件分类器：`hardwarePass / syntheticPid / suspiciousNoDevice / suspiciousUserData / neutralInfo`（:22-26），判定逻辑（:95-135） |
| `tester/src/EventLogWriter.swift` | 事件日志落盘（默认 `~/Library/Logs/SkyproTester/tester_events.log`，`tests/run_e2e_suite.py:19`） |
| `tester/src/ProcessResolver.swift` | `proc_pidpath` 取进程名（:11-40）、`f45` stateID 描述（:42-47） |
| `tester/src/ClickTargetView.swift` | 点击靶区 |
| `tester/tests/test_classifier.swift` / `test_log_display.swift` | 分类器/日志窗口离线单测（`Makefile:27-45,50-54`） |

---

## 3. 运行时线程模型

| 线程 | 入口 | QoS / 调度 | 周期 |
|---|---|---|---|
| 主线程 | `NSApplication` 运行循环 | 默认 | — |
| 镜像抓取线程 | `captureThread`（`sd_mirror.m:482`） | `QOS_CLASS_UTILITY`（:486，E-Core） | 自适应：拖拽 20ms / 新窗 25ms / 无保护窗 800ms / 后台 350–800ms / 活跃 33ms（30FPS）/ 短空闲 140ms / 深空闲 330ms（:706-721） |
| HID 中继线程 | `hidRelayThread`（`sd_hid_relay.m:650`） | `QOS_CLASS_USER_INTERACTIVE`（:653，P-Core） | 队列唤醒；有 held 状态时 300ms 定时醒来看门狗（:658-680） |
| VHID 状态线程 | `vhidStatusThread`（`sd_vhid_client.m:367`） | `QOS_CLASS_BACKGROUND`（:369） | 健康 5.0s / 未就绪 1.0s（:397）；每 6 次健康探测（≈30s）刷新 IOKit 设备 ID（:381-386） |
| EventTap 线程 | `sdEventTapStartThread`（`sd_event_tap.m:1438`） | 运行循环 + 事件回调 | 事件驱动；被系统禁用时按 `kCGEventTapDisabledByTimeout/UserInput` 自恢复（:750-763） |
| 控制 Socket 线程 | `controlSocketThread`（`sd_control_socket.m:385`） | 独立 pthread | `accept` 阻塞，每连接处理一次请求后关闭 |
| UI 轮询 Timer | `pollTimer`（`SkyProViewModel.swift:146-186`） | 主线程 | 面板可见+全就绪 1.5s / 面板可见未就绪 0.6s / 面板隐藏 5.0s |

---

## 4. 五条数据流

### 4.1 窗口镜像（防截屏窗口 → 底层镜像窗）

```
[E-Core captureThread]                                           sd_mirror.m:482
  CGWindowListCopyWindowInfo(OnScreenOnly|ExcludeDesktopElements)   :510
    ├─ 跳过自身 PID 的窗口（留作 Z 序参照）                          :538-548
    ├─ 仅 kCGWindowSharingState == 0（none）                        :548-551
    ├─ layer ∈ [0,20)，尺寸 ≥ 40×40，alpha ≥ 0.05                    :553-572
    ├─ owner ∉ 排除名单（Dock/控制中心/通知中心/Spotlight/自己/…）     :575，:370-388
    └─ SLSGetWindowSharingState 可得且 > 0 → 跳过                     :578-580
  ↓ 写入 gTrackedProtectedRects（供标题栏/边缘判定）
  ↓ 拖拽/移动检测（80ms 窗口）：moving=true 则不抓帧、镜像窗瞬隐
  ↓ sdSLSCaptureWindow(wid, frame) → SLSCaptureWindowsContentsToRectWithOptions(opts 0x4 或 0x5)
  ↓ dispatch_async(main) applyPendingSnapshotOnMain                  :248
[Main thread]
  为每个目标 wid 建 borderless NSWindow：
    level = 目标 layer；ignoresMouseEvents = YES；sharingType = NSWindowSharingReadOnly
    collectionBehavior 含 Stationary + IgnoresCycle + FullScreenAuxiliary
    contentView.layer.contents = CGImage
    orderWindow:NSWindowBelow relativeTo: targetWid；sdSLSOrderWindow(mirrorWid, -1, targetWid)  :338-343
  目标消失 → 关闭并移除镜像窗                                         :348-364
```

要点：
- 镜像窗本身 `readOnly`（可被截屏）且忽略鼠标：屏幕/录屏里看到的窗口内容来自镜像窗；原窗口因 `sharingType = none` 在截屏里本就透明/不可见。
- 抓帧选项：13/14 = `0x4`，15+ = `0x5`（`sd_macos_compat.m:45-52`，`docs/COMPATIBILITY.md:11-16`）。
- 拖拽抑制：`gActiveChromeDrag` 或最近 80ms 有 chrome 拖拽 → `dragSuppressed`（`:625-627`）；`sdMirrorPointInProtectedChrome` 判标题栏 44px / 边缘 8px（`:399-418`）。
- 排除自身 PID 的窗口，所以 App 自己的面板/测试窗不会被镜像。
- 主线程单飞：`gApplyInFlight` 防止抓帧线程堆积多次应用（`:524-528`）。

### 4.2 事件中继（软件合成事件 → 内核虚拟 HID）

Tap 拓扑（`sd_event_tap.m:27-122`）：

| tap | tapPoint | 插入位置 | 作用 |
|---|---|---|---|
| `gTapHID` | kCGHIDEventTap | 头插 | f42 注入、物理接管复位判定、VHID 事件识别 |
| `gTapSession` | kCGSessionEventTap | — | 吞掉合成事件前补齐 f42 隧道 |
| `gTapSessionTail` | kCGSessionEventTap（尾） | 尾插 | 在外部 pt=1 监听器之后、Annotated 之前把 f42 清 0 |
| `gTapAnnotatedHead` | kCGAnnotatedSessionEventTap（头） | 头插 | 在外部 pt=2 监听器之前补回 f42 |
| `gTapAnnotated` | kCGAnnotatedSessionEventTap（尾） | 尾插 | 终态：剥离 f42、归一化直通 |

回调判定（`tapCallbackInner`，:745 起）：

1. 门槛未就绪 / tap 未就绪 / `mode != vhid` → 原样返回（:770-777）——「宁可不开，绝不错杀」。
2. 读事件字段：`f41`（sourceUnixProcessID）、`f87`（IOHID 设备 ID）、`f42`（userData）、`f45`（stateID）（:781-785）。
3. `f41 == 0`（物理硬件或 VHID 内核事件路径）：热路径直接返回，仅做三件事：
   - 学习物理设备 ID（:711-717）；
   - 给 VHID 事件补 f42 隧道（:790-800、:829-832）；
   - 检测到**非 VHID 来源的物理鼠标按下/抬起或 Esc(53) keyDown** 且虚拟状态 held → `sdRelayEnqueueResetAll()`（:836-851）。`kCGEventMouseMoved` 单独走最短路径（:787-804）。
4. `f41 != 0`（软件合成事件）：
   - 发送进程是输入法（PID 路径含 `/Input Methods/`，`sd_input_filter.h:16-38`；判定 `sd_event_tap.m:314`）→ 原样放行（:936-940）。
   - `kCGEventSystemDefined`（type 14，音量/亮度等）→ 归一化后放行（:942-948）。
   - VHID 后端未就绪 → 不吞不丢，原样放行（:952-958）。
   - 目标 PID 非前台（field 40）的键盘事件 → 归一化放行（:961-969）。
   - 其它 → `buildRelayItemFromCGEvent` 生成 `SDRelayItem`，记录 `f42` 到 `gCarryF42`，入队后返回 `NULL` **吞掉原合成事件**（:972-988）。
   - 纯 Unicode/中文/Emoji（映射不到单个 HID usage）→ 归一化放行并计数 `gDroppedUnicode`（:989-993）。
5. `f42` 隧道：合成事件携带的 `f42` 暂存（`gCarryF42`，TTL 1.5s，`sd_hid_relay.h:31-33`）；在 HID/Session tap 上盖到 VHID 内核事件上，让外部 pt=1/pt=2 监听器仍能看到原 f42；离开出口 tap 时清掉（`sd_event_tap.m:875-889`、`:1082`）。

中继线程 `hidRelayThread`（`sd_hid_relay.m:650-753`）：
- 合并同一 generation 的连续 MouseMove（:686-692）。
- `processRelayItem` 发 `SDBridgeRequest`（POINTING/KEYBOARD）；光标采用「先 `SetCursorPos` 到 目标−微步，再发 1 计数相对报告」闭环（`sd_cursor_step.h`、`sd_hid_relay.m:516 起`）。每 14ms 节流一次滚轮（:640-643）。
- `ResetAll` epoch：每次复位递增 `gRelayEpoch`，旧 generation 队列项全部丢弃（:235 起、:679-682）。

### 4.3 内核虚拟 HID 链路

```
Skypro.app（用户态）
  sd_event_tap.m ─► sd_hid_relay.m ─► sd_vhid_client.m
     （吞合成事件）     （异步队列）      │ 中继/状态两条 UNIX Socket
                                         ▼ /Library/Application Support/<uuid>/b.sock（0600，仅 console 用户）
                                 SkyProHIDBridge（root LaunchDaemon, com.local.<uuid>）
                                         │ SD_UDS 帧，client_protocol_version = 7
                                         ▼ /Library/Application Support/org.pqrs/tmp/rootonly/karabiner_virtual_hid_device_service.sock（root-only 0700）
                                 Karabiner-VirtualHIDDevice-Daemon + DriverKit v9.0.0（Apple 公证）
                                         │ IOHID 内核分发
                                         ▼ 应用看到“真实硬件事件”
```

- 就绪判定：`bridgeOnline && connected && !version_mismatch && kbd_ready && pointing_ready`（`sd_vhid_client.m:212-221`）。
- bridge 启动时向 Karabiner 发 `KBD_INITIALIZE` + `POINTING_INITIALIZE`（`SkyProHIDBridge.c:338-341`）并持续心跳/健康检查（:371、:415-419）。
- 门禁 = 屏录 && 辅助功能 && VHID Ready && 非 force-lock（`SkyProCoreBridge.m:86-91`、`:78-93`）。
- 设备 ID 学习：`sdVHIDRefreshRegistryIDs` 在 `IOServiceMatching("IOHIDEventService")` 中按 `SerialNumber` 含 `VirtualHIDPointing`/`VirtualHIDKeyboard` 收集 registry entry ID（`sd_vhid_client.m:305-365`），用于区分「VHID 自身事件」与「真人物理输入」。

### 4.4 控制 API

`sd_control_socket.m` 在独立线程监听 `$TMPDIR/<uuid>.sock`（0600），路径写入 `NSUserDefaults` 的 `SDControlSocketPath`（:433-437）。单行 JSON 协议，详细契约见 `03-control-api.md`。

### 4.5 看门狗与复位

| 机制 | 触发 | 动作 | 来源 |
|---|---|---|---|
| 鼠标看门狗 | `gRelayButtonsMask != 0` 且距上次鼠标中继 > 1.5s（1,500,000µs）且队列空 | 清虚拟按钮并发 POINTING(0)；失败置 `gRelayNeedsRecoveryReset` | `sd_hid_relay.m:713-722` |
| 键盘看门狗 | `gRelayModMask != 0` 或 keys6 非空 且距上次键盘中继 > 3.0s（3,000,000µs）且队列空 | 清修饰/按键，发空键盘报告；失败置 recovery reset | `:724-750` |
| 延迟恢复复位 | `gRelayNeedsRecoveryReset` 且队列空 | 发 `SD_BRIDGE_OP_RESET` | `:698-706` |
| 物理点击复位 | HID tap 检测到非 VHID 来源的物理鼠标按下/抬起，且虚拟状态 held | `sdRelayEnqueueResetAll()` | `sd_event_tap.m:836-846` |
| Esc 复位 | HID tap 检测到非 VHID 来源的物理 Esc(53) keyDown，且 held | `sdRelayEnqueueResetAll()` | `:847-849` |
| 退出复位 | `sdCoreShutdown` | `sdVHIDSendReset()`（KBD_RESET + POINTING_RESET） | `SkyProCoreBridge.m:58-63`、`SkyProHIDBridge.c:522-536` |
| 离线复位 | VHID 后端就绪标志为 0 | `resetHeldVHIDIfOffline`（不吞事件） | `sd_event_tap.m:907-909, 954-956` |
| f42 看门狗补充 | 看门狗自动释放前 | `rearmCarryF42ForWatchdog()`（TTL 450ms） | `sd_hid_relay.m:299-305` |
| Tap 超时禁用 | 系统回调 `kCGEventTapDisabledByTimeout/UserInput` | `handleTapDisabled` 重启用 | `sd_event_tap.m:750-763` |
| 外部 tap 抢序 | 发现更新的外部重叠 tap | 重新 re-seat（头/尾插） | `sd_event_tap.m:132` 起、`sd_tap_order.h` |

---

## 5. 启动 / 关闭时序

```
applicationDidFinishLaunching (SkyProAppDelegate.swift:61)
  sdCoreBootstrap()                                   SkyProCoreBridge.m:20
    SIGPIPE ignore；sdLoadPrefs()
    sdMirrorInitMain()；创建 action 串行队列
    gFrontmostPid = 当前最前台 App
    CGPreflightScreenCaptureAccess / AXIsProcessTrusted
    sdVHIDProbeStatus() → sdVHIDRefreshRegistryIDs() → sdVHIDIsReady()
    sdForceLockObserveVHIDReadyEx → sdSyncPrerequisitesState(全就绪?)
    写启动日志：版本 + 兼容摘要 + 三项状态           sd_macos_compat.m:29
    sdInitSkyLight()
    sdMirrorStartCaptureThread()   ← E-Core
    sdRelayStartThread()           ← P-Core
    sdVHIDStartStatusThread()
    sdEventTapStartThread()
    sdStartControlSocketThread()
  订阅 didActivateApplicationNotification → sdCoreSetFrontmostPid
  若免责声明已接受 → requestMissingPermissionsIfNeeded()
  setupMainAppMenu()（⌘W Hide Panel / ⌘Q Quit）
  setupStatusItem()；viewModel.start()（首轮 refresh + 轮询 Timer + 2.5s 后自动检查更新）
  0.15s / 0.55s 后显示并锚定面板
applicationWillTerminate (SkyProAppDelegate.swift:115)
  stop 轮询 / 移除通知 / 关闭测试面板 / 收尾 InputActivity
  sdCoreShutdown()：清镜像 → sdVHIDSendReset() → sdCleanupControlSocket()（删 socket 与 SDControlSocketPath 偏好）
```

## 6. 门禁状态机

- `gPrerequisitesReady`（`sd_state.h:51`）= 屏录 && 辅助功能 && VHID Ready && 非 force-lock（`SkyProCoreBridge.m:86-91`、`sdCorePollSnapshot:78-93`）。
- `sdSyncPrerequisitesState()`（`sd_event_tap.m:360` 起）在状态变化时同步：不满足 → 停 tap、清镜像；满足 → 恢复 tap。`SkyProCoreBridge.m:89-93`：`!allReady && prevReady → sdMirrorClearAllOnMain()`；`allReady && !prevReady → sdMirrorWakeCaptureThread()`。
- force-lock（`sd_state.m:196-263`）：卸载驱动点击时 `ARMED`；观测到 VHID 不可用 → `OFFLINE`；只有**新鲜主动探测**（`fresh=1`，如 `sdCoreProbeVHIDNow`）看到 VHID 就绪才回 `NONE`；卸载取消/失败则显式 `sdForceLockRelease()`（`SkyProViewModel.swift:905-911`）。
- UI：`isDisclaimerVisible = !disclaimerAccepted || showingDisclaimer`（`SkyProViewModel.swift:20-22`）；`isDisclaimerVisible` 时显示免责声明卡，否则 `allReady` 时显示双开关，否则显示三门槛卡（`SkyProViews.swift:97-108`）。

## 7. 持久化与隔离

| 内容 | 位置 | 来源 |
|---|---|---|
| 控制 Socket 路径 | `NSUserDefaults com.skypro.app SDControlSocketPath`（运行期写入、退出清除） | `sd_control_socket.m:433-437, 67` |
| 控制 Socket 随机 UUID | `NSUserDefaults SDControlSocketUUID` | `:40-44` |
| 日志目录/文件 UUID | `SDLogDirUUID` / `SDLogFileUUID` → `~/Library/Logs/<uuid>/<uuid>.log` | `sd_state.m:104-125` |
| 桥接 Socket / 端点文件 | `/Library/Application Support/<uuid>/b.sock` / `.vhid_endpoint` | `docs/KERNEL_VHID.md:42-49`、`sd_vhid_client.m:121-157` |
| LaunchDaemon | `/Library/LaunchDaemons/com.local.<uuid>.plist` | `scripts/install_vhid.sh:115-127` |
| 安装清单 plist | `/Library/Preferences/com.skypro.app.plist`（`SDInstallEndpointFile` 等） | `sd_vhid_client.m:132-134`、`scripts/install_vhid.sh:37` |
| 偏好 | `SDMirrorEnabled`、`SDInputMode`（默认 mirror=1、mode=2 vhid） | `sd_state.m:39-42, 165-195` |
| 语言 | `SDLanguageSetting`（`auto`/`zh`/`en`） | `Localization.swift:18, 39-45` |
| 免责声明 | `SDDisclaimerAcceptedVersion >= 1` | `SkyProViewModel.swift:14-18` |
| 更新 | `SDAutoCheckUpdates`（默认 true） | `:35-42` |

## 8. 构建与测试体系（只读记录，未实际构建）

- `build.sh`：clang `-arch arm64 -O3 -mcpu=apple-m1 -mmacosx-version-min=13.0` 编 C/OC 核心（:35-40），编 bridge（:71-77）与 Tester（:79-92），打包资源与离线 `.pkg`（:94），ad-hoc 或指定身份 codesign（:117-132）。
- `Makefile` 目标：`build`、`test`、`test-ui`、`pointer-check`、`e2e`、`clean`（`Makefile:14-49`）。
- 后文引用的 e2e 套件说明见 `tests/run_e2e_suite.py:1-16`（自称 v3.4，覆盖 4 类注入点、4 种 EventSourceStateID、f42 标签、看门狗、Session 层 f42 隧道等）。

## 9. 与 Windows 版（PR #17）的关系

PR #17 在 `windows/` 下新建独立 C# 工程，**不改 macOS 的 `src/`、`tester/`、`Makefile`**（`README.md`@pr17 `:137`）。设计上逐层对应 macOS 组件，但有三处根本差异（细节见 `04`/`06`）：
1. 门禁三项是「Win10 2004+ 捕获 API」「低级输入钩子」「Interception/VHF 驱动」，不是 TCC 权限（`windows/src/Skypro.Core/CoreEngine.cs:171-190`）。
2. 输入拦截是用户态 `WH_MOUSE_LL`/`WH_KEYBOARD_LL`（`InputRelayEngine.cs:18,181-182`），不是 `CGEventTap`。
3. 「防截屏窗口镜像」在 Windows 上抓不到 `WDA_EXCLUDEFROMCAPTURE` 窗口的像素（`WinCompat.cs:101-110` 注释、`ICaptureSource.cs:58-64` 全黑检测）。
