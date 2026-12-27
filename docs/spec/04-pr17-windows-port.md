# 04 · PR #17（Windows 移植）实际实现了什么，与 macOS 原版逐项对照

> 来源：
> - `gh pr view 17 --repo tu95/Skypro --json …`（本地以 `gh` 只读查询，2026-12-26）
> - `gh api repos/tu95/Skypro/pulls/17/files --paginate`（逐文件 `status/additions/deletions`）
> - 本地分支 `pr17`（`git fetch origin pull/17/head:pr17`，commit `fde71fa`，未建工作树，未构建）。以下对 Windows 文件的引用均形如 `windows/…`（即在 `pr17` 分支树内的路径）。
> - **未做**：没有在 Windows 上实际编译/运行 PR #17；没有读 `.github/workflows/*` 的 full diff（只知增删行数）；没有计算 merge-base（仓库是 `--depth 1` 浅克隆，与 PR 分支无共同祖先；以 GitHub 的 `mergeable: MERGEABLE` 为准）。这些都标为未确认。

---

## 1. PR 元数据（来自 GitHub API）

| 项 | 值 |
|---|---|
| 编号 / 状态 | #17 / `OPEN`（未合并） |
| 标题 | `feat(windows): add Windows port with dual-backend VHID, named-pipe RPC, and tester` |
| 作者 | `Double668899` |
| 创建 / 更新 | `2026-12-24T08:02:12Z` / 同 |
| base ← head | `main` ← `feat/windows-port`（本地 `pr17` = `fde71fa`） |
| 规模 | 54 个文件，+9637 / −6 行 |
| 可合并性 | GitHub 判定 `MERGEABLE`（尚未算过真实合并后的构建结果） |
| 本地分支父提交 | `git log pr17` 依次为 `fde71fa` → `155208f` → `d0ae81e` → `adfeb97` → `5c6287b`（都早于 main 的 v0.0.7 `3caad49`） |

变更文件构成（`gh api …/files`）：
- **修改 9 个**：`.github/workflows/pull-request.yml`(+16)、`.github/workflows/release.yml`(+60/−3)、`.gitignore`(+6)、`CONTRIBUTING.md`(+1/−1)、`README.en.md`(+17/−1)、`README.md`(+18/−1)、`docs/COMPATIBILITY.md`(+19)、`docs/CONTROL_API.md`(+23)、`docs/KERNEL_VHID.md`(+17)。
- **新增 45 个**：全部在 `windows/` 下（下文 §2）。**`src/`、`tester/`、`Makefile`、`scripts/` 零改动**；`README.md`@pr17 `:137` 自述「完全独立于 macOS 工程（零改动 `src/`、`tester/`、`Makefile`）」。

---

## 2. 模块清单（windows/ 45 个文件 → macOS 对应）

| Windows 文件（`pr17:windows/…`） | 行数 | macOS 对应物 | 说明 |
|---|---|---|---|
| `Skypro.Windows.sln` | 42 | — | 5 个工程：App/Bridge/Core/Tester/Tests |
| `build.ps1` | 124 | `build.sh` | 有 `dotnet` SDK → `dotnet build`；否则退回 .NET Framework 4.8 `csc.exe` 逐工程编译；产物进 `dist\`；`-Test` 跑 `Skypro.Tests.exe` |
| `scripts/install_vhid.ps1` | 109 | `scripts/install_vhid.sh` | 「安装签名 Interception」：下载/离线 zip → 强制 SHA-256 → 复制 x64 `interception.dll` + `install-interception.exe` 到 `%ProgramFiles%\Skypro\driver` → 写 `%ProgramData%\Skypro\install-manifest.json`（记录 `preExistingInterception`）→ `install-interception.exe /install` → 提示重启 |
| `scripts/uninstall_vhid.ps1` | 54 | `scripts/uninstall_vhid.sh` | 按 manifest 只卸自己装的 |
| `driver/skypro_vhid.c` | 286 | 自研 DriverKit `.dext` 路线（未实现） | KMDF + VHF 参考驱动（脚手架，**未编译**） |
| `driver/skypro_vhid.inf` | 51 | — | `Root\SkyproVhid`，`LowerFilters = vhf`，HIDClass |
| `driver/skypro_vhid_ioctl.h` | 51 | `sd_vhid_proto.h` 的 ABI 对应 | IOCTL `0x00222000/4/8/C`；`SKYPRO_VHID_STATUS` 8B；键盘报告 67B；Pointing 8B |
| `driver/README.md` | 19 | `docs/KERNEL_VHID.md` | 状态说明：默认后端是 Interception；VHF 驱动仅源码脚手架 |
| `src/Skypro.App/Program.cs` | 269 | `src/ui/main.swift` + `SkyProAppDelegate.swift` | WinForms `NotifyIcon` 托盘；单实例互斥 `Local\SkyproWindowsInstance`；`--smoke-check`；左键切面板；右键菜单 3 项；1200ms Timer 刷新 |
| `src/Skypro.App/SkyproPanelForm.cs` | 594 | `SkyProViews.swift` + `SkyProViewModel.swift` 的视图部分 | 372px 面板：门槛卡/解锁卡/底栏/`...` 菜单 |
| `src/Skypro.App/TrayIconRenderer.cs` | 92 | `SkyProAppDelegate.drawPilotPlaneIcon` | 三态纸飞机图标（带深/浅任务栏配色与 activeCount≥2 时绿点） |
| `src/Skypro.Core/CoreEngine.cs` | 400 | `SkyProCoreBridge.m` + `sd_state.m` | 总装：快照、门禁、force-lock、命令 host、状态字典 |
| `src/Skypro.Core/Control/ControlPipeServer.cs` | 462 | `sd_control_socket.m` | 命名管道 JSON 行服务器，7 条命令 |
| `src/Skypro.Core/Input/InputRelayEngine.cs` | 569 | `sd_event_tap.m` + `sd_hid_relay.m` | `WH_MOUSE_LL` + `WH_KEYBOARD_LL`、快路径、Epoch 队列、worker |
| `src/Skypro.Core/Input/InputEventClassifier.cs` | 86 | `tester/src/EventModels.swift`（分类器） | `Injected / SuspiciousNoDevice / SuspiciousExtraInfo / HardwarePass / NeutralInfo` |
| `src/Skypro.Core/Input/RelayQueue.cs` | 239 | `sd_hid_relay.m` 队列部分 | 合并、溢出 ResetAll、epoch 丢弃 |
| `src/Skypro.Core/Mirror/BehindWindowMirrorManager.cs` | 450 | `sd_mirror.m` | `EnumWindows` 发现 WDA 窗口 + 分层透明镜像窗 |
| `src/Skypro.Core/Mirror/ICaptureSource.cs` | 98 | `sd_skylight.m` + `sd_mirror.m` 抓帧 | `PrintWindow` 抓帧；全黑 → `KernelBlockedBlank` |
| `src/Skypro.Core/Vhid/IVhidBackend.cs` | 42 | `SkyProHIDBridge.c`（对 Karabiner 的转发）+ `sd_vhid_client.m` | 后端接口：Probe/Initialize/SendPointing/SendKeyboard/Reset |
| `src/Skypro.Core/Vhid/InterceptionBackend.cs` | 448 | 同上 | **默认后端**：动态加载 `interception.dll`，找键盘/鼠标设备，HID usage ↔ scan code 映射后发 stroke |
| `src/Skypro.Core/Vhid/NativeVhfBackend.cs` | 180 | 同上 | 备用：打开 `\\.\SkyproVhid` 发 IOCTL |
| `src/Skypro.Core/Vhid/VhidBridgeServer.cs` | 354 | `SkyProHIDBridge.c` | 命名管道服务端 + 看门狗 + 帧协议编解码（`VhidBridgeRequest` 76B / `VhidBridgeReply` 32B） |
| `src/Skypro.Core/Vhid/VhidBridgeClient.cs` | 104 | `sd_vhid_client.m` | 客户端（`ProbeStatus`、`SendPointing/Keyboard/ResetAll`、`IsCachedReady`） |
| `src/Skypro.Core/Native/Win32Native.cs` | 634 | System 私有 API 封装 | P/Invoke 定义（USER32/KERNEL32/…） |
| `src/Skypro.Core/Native/InterceptionNative.cs` | 244 | — | `interception.dll` P/Invoke 与常量 |
| `src/Skypro.Core/Common/HidProtocol.cs` | 322 | `sd_vhid_proto.h` | 帧结构与序列化（含 `WireSize`） |
| `src/Skypro.Core/Common/HidKeymap.cs` | 268 | `src/common/sd_hid_keymap.h` | VK → HID usage / 修饰位 |
| `src/Skypro.Core/Common/InputFilter.cs` | 68 | `sd_input_filter.h` | 系统键（媒体/音量/亮度）与 `VK_PACKET` 直通判定 |
| `src/Skypro.Core/Common/CursorStep.cs` | 70 | `sd_cursor_step.h` | 单屏/多屏微步（`ChooseMicroStepInBounds`） |
| `src/Skypro.Core/Common/UuidStorage.cs` | 313 | UUID 隔离（`sd_control_socket.m`+`sd_state.m`+安装脚本） | 控制/桥接管道 UUID、日志 UUID、`HKCU\Software\Skypro` 偏好、SDDL 构造、活动管道路径记录 |
| `src/Skypro.Core/Common/NamedPipeHelper.cs` | 182 | — | `CreateNamedPipe`（SDDL DACL、`PIPE_REJECT_REMOTE_CLIENTS`）、客户端连接、精确读写 |
| `src/Skypro.Core/Common/SimpleJson.cs` | 523 | `NSJSONSerialization` | 手写 JSON 序列化/解析 |
| `src/Skypro.Core/Common/Localization.cs` | 182 | `src/ui/Localization.swift` | `Auto/Zh/En`，读注册表、系统语言探测 |
| `src/Skypro.Core/Common/PanelGeometry.cs` | 73 | `src/ui/PanelGeometry.swift` | 任务栏边缘锚定 |
| `src/Skypro.Core/Common/WinCompat.cs` | 123 | `sd_macos_compat.m` | `RtlGetVersion`；`SupportsExcludeFromCapture = build >= 19041`；「跨进程 WDA 抓帧被内核阻止」常量 true |
| `src/Skypro.Core/Common/ForceLockStateMachine.cs` | 79 | `sd_state.m` 的 force-lock | NONE/ARMED/OFFLINE 状态机 |
| `src/Skypro.Tester/Program.cs`、`TesterForm.cs`、`*.csproj` | 26/452/18 | `tester/src/*` | WinForms 测试窗：`WDA_EXCLUDEFROMCAPTURE` 复选框、合成点击、Raw Input `hDevice`、`LLMHF/LLKHF` 钩子、父进程存活守护 |
| `tests/TestRunner.cs`、`Skypro.Tests.csproj` | 641/18 | `tests/*` + `Makefile test` | 17 组纯/集成测试（见 §5） |

---

## 3. PR #17 的运行时拓扑

```
Skypro.App.exe（WinForms 托盘，单实例）
  ├─ CoreEngine
  │   ├─ VhidBridgeServer（**默认进程内嵌** startEmbeddedBridge=true）
  │   │     └─ IVhidBackend：NativeVhfBackend 先试 → 失败则 InterceptionBackend
  │   ├─ VhidBridgeClient ──(\\.\pipe\skypro-vhid-<uuid>)──► VhidBridgeServer
  │   ├─ InputRelayEngine（WH_MOUSE_LL + WH_KEYBOARD_LL + RelayQueue + worker 线程）
  │   ├─ BehindWindowMirrorManager（PrintWindowCaptureSource）
  │   └─ ControlPipeServer（\\.\pipe\skypro-<uuid>，SDDL：SYSTEM + 当前用户）
  └─ SkyproHIDBridge.exe（独立控制台程序，可带 --pipe 单独运行；CoreEngine 以 startEmbeddedBridge=false 时才会用它）
  └─ SkyproTester.exe（--parent-pid N，独立进程；进程内直接调 ControlPipeServer.PostSyntheticLeftClick）
```

- `CoreEngine` 构造：`new CoreEngine(controlPipe, bridgePipe, backend, startEmbeddedBridge)`；默认 `startEmbeddedBridge = true`，并把 `VhidBridgeServer.CreateDefaultBackend` 注入内嵌桥（`CoreEngine.cs:66-95`）。`SkyproHIDBridge.exe` 的 `Program.cs` 用同一 `CreateDefaultBackend` 起独立服务（`Skypro.Bridge/Program.cs:26-35`）。
- 后端选择顺序：`VhidBridgeServer.CreateDefaultBackend` 先 `NativeVhfBackend.Initialize()`，成功即用；否则 `InterceptionBackend`（`VhidBridgeServer.cs:56-77`）。
- 启动顺序：`embeddedBridge.Start()` → 读偏好（mirror 默认 true、mode 默认 KernelVhid）→ `_inputRelay.Start()` → `_mirrorManager.Start()` → `_controlPipe.Start()` → `ProbeVhidNow()`（`CoreEngine.cs:97-122`）。
- 端口/管道名字：`UuidStorage.DefaultControlPipeName` = `\\.\pipe\skypro-<ControlPipeUUID>`；`DefaultBridgePipeName` = `\\.\pipe\skypro-vhid-<BridgePipeUUID>`；可用 `SKYPRO_CONTROL_PIPE`/`SKYPRO_BRIDGE_PIPE`（见 `UuidStorage.cs:32-55`）
- 日志：`%LOCALAPPDATA%\Skypro\<LogDirUUID>\<LogFileUUID>.log`（`UuidStorage.cs:58-64`）；每行 `[yyyy-MM-dd HH:mm:ss.fff pid=…]`（`CoreEngine.cs:126-153`）。
- 偏好：`HKCU\Software\Skypro`（`LanguageSetting`、`ControlPipePath`、镜像/输入模式等，`UuidStorage.cs:8-30, 160-215`）。

---

## 4. 各子系统实现要点

### 4.1 门禁（3 项）与快照

| 快照字段 | 判定 | 来源 |
|---|---|---|
| `CaptureApiReady` | `WinCompat.SupportsExcludeFromCapture` = OS build ≥ 19041（Win10 2004） | `WinCompat.cs:17, 86-94`；`CoreEngine.cs:171` |
| `InputHooksReady` | `InputRelayEngine.HooksReady`（两个低级钩子都装上） | `CoreEngine.cs:172`；`InputRelayEngine.cs:181-208` |
| `VhidBridgeOnline / VhidKbdReady / VhidPointingReady / VhidReady` | `online && reply.IsFullyReady`（含 `Connected && !VersionMismatch && KbdReady && PointingReady`） | `CoreEngine.cs:164-180` |
| `AllPrerequisitesReady` | `captureOk && hooksOk && vhidReady && !locked` | `CoreEngine.cs:174-178` |
| `ForceLocked` | `ForceLockStateMachine.IsActive` | `CoreEngine.cs:175`；`ForceLockStateMachine.cs` |

- 门禁不满足时：`_inputRelay.PrerequisitesReady = false`、`_mirrorManager.PrerequisitesReady = false`、`_inputRelay.ResetVirtualState(false)`（`CoreEngine.cs:178-182`）。
- 快照来自 `PollSnapshot()`（读缓存）或 `ProbeVhidNow()`（经管道主动 `ProbeStatus`，`CoreEngine.cs:155-168`）。

### 4.2 输入中继（Windows）

- 钩子安装：在专用线程上 `SetWindowsHookExW(WH_MOUSE_LL, …)` 与 `WH_KEYBOARD_LL`（`InputRelayEngine.cs:181-208`）；任一失败原子回滚（`:193-201`）。
- 鼠标回调（`:237-289`）：
  - `injected = (flags & (LLMHF_INJECTED | LLMHF_LOWER_IL_INJECTED)) != 0`（`:247`）。
  - 非 injected → `_physicalFastPathCount++`、更新 `_lastActivityTick`；若为左/右/中键按下且 `_virtualHeldFlag != 0` → `_queue.EnqueueResetAll()`；`CallNextHookEx`（`:249-261`）。
  - injected 且 `Mode==KernelVhid && PrerequisitesReady && _vhidClient.IsCachedReady` → 生成 `RelayItem` 入队并返回 `1`（吞掉）；否则 `CallNextHookEx`（不丢事件，`:266-286`）。
- 键盘回调（`:312-360`）：`LLKHF_INJECTED|LLKHF_LOWER_IL_INJECTED`、`LLKHF_UP`、`LLKHF_EXTENDED`；非 injected 时若 Esc(`VK_ESCAPE` == 0x1B) 且 held → ResetAll；injected 时 `InputFilter.IsPassthroughSystemKey(vk)` 直通（`VK_PACKET` 计入 Unicode 直通）；未就绪直通；**只有当 `VkToModifierBit` 或 `VkToHidUsage` 有映射时才吞**（`:349-357`）。
- worker（`:367-511`）：
  - `ResetAll` → 检查 epoch → `ClearWorkerState()` + `_vhidClient.ResetAll()`（`:382-395`）。
  - 鼠标移动 / 按键：`DeliverCursorMoveAndStep` 先 `SetCursorPos(tx-stepX, ty-stepY)` 再发 `SendPointing{Buttons, X:stepX, Y:stepY}`（`:461-490`）。
  - 滚轮：`SendPointing`，`WheelDelta = (short)(mouseData>>16)/120` 截到 ±127（`:427-458`；`TryBuildMouseRelayItem:308-311`）。
  - 键盘：`DeliverKey` 维护 `_virtualModifiers`、`_virtualKeys`（最多 `MaxKeys`），`SendKeyboard(report)`（`:493-517`）。
  - `UpdateHeldFlag`：`buttons != 0 || modifiers != 0 || keys.Count > 0`（`:530-534`）。
- **没有** f42 隧道 / tap 重排 / 设备 ID 学习（Windows 没有等价字段；改用 Raw Input `hDevice` 只出现在 Tester）。
- 看门狗在桥服务端（`VhidBridgeServer.cs:29-30, 316-345`）：`_mouseHeld != 0 && now - _lastMouseTicks >= 1500` 或 `_kbdHeld != 0 && now - _lastKbdTicks >= 3000` → `_backend.Reset()`、清 held 标志、写日志 `vhid-bridge watchdog auto-reset (mouse=…, kbd=…)`；50ms 轮询。

### 4.3 内核虚拟 HID 后端

- 帧协议（`HidProtocol.cs`；`TestRunner.cs:109-136` 断言）：`VhidBridgeRequest.WireSize = 76`，`VhidBridgeReply.WireSize = 32`；`BridgeMagic` 同 macOS `SD_BRIDGE_MAGIC ('SDVH')`；`BridgeOp` 同 `SD_BRIDGE_OP_*`。
- **Interception 后端**（默认，`InterceptionBackend.cs`）：
  - `NativeInterceptionTransport.TryOpen`：`interception.dll` 缺失 → `"interception.dll not found"`；`is_driver_loaded` 不过 → `"Interception kernel driver not active (install signed driver and reboot)"`（`:31-44`）。
  - 探测 1..`MaxDevice` 的设备，找鼠标/键盘设备号（`:159-183`），日志 `Interception loaded (…), kbd=X, mouse=Y`。
  - `SendPointing`：按钮状态变化发 `MouseLeftButtonDown/Up` 等 stroke；位移发 `MouseMoveRelative`（`Flags = MouseMoveRelative`，`x = input.X, y = input.Y`，`:208-251`）；滚轮 `MouseWheel` / `MouseHWheel`。
  - `SendKeyboard`：把 HID usage 转成 Interception 的 scan code 发 `SendKey`；修饰位为 `0xE0+bit`（`:280-360`）。
- **Native VHF 后端**（备用，`NativeVhfBackend.cs`）：
  - `CreateFileW("\\.\SkyproVhid")`；`IOCTL_SKYPRO_VHID_STATUS = 0x00222000` 等 4 个（`:11-16`）；未安装时 detail `native VHF driver (\\.\SkyproVhid) not installed`。
  - 驱动源码：`driver/skypro_vhid.c`（KMDF，含 VHF 上报），`.inf` 创根枚举设备 `Root\SkyproVhid`，`*.cat` 签名文件不存在于仓库（`.inf` 写 `CatalogFile = skypro_vhid.cat`，**未提供**）。需要 EV 证书 + 微软硬件中心签名（`driver/README.md`）。
- **安装脚本现状（重要）**：`install_vhid.ps1` 的 `-ExpectedSha256` 默认值是空字符串，脚本在空值时直接 `throw "Refusing to install unverified archive…"`（`install_vhid.ps1:22-24, 70-73`）。而面板的 `RunElevatedDriverScript` 只拼 `powershell.exe -ExecutionPolicy Bypass -File "<scriptPath>"`（`SkyproPanelForm.cs:531-566`），**没有传 `-ExpectedSha256`** → 按当前源码，从面板点「一键安装」会在 SHA 校验处失败（静态读代码确认，未实机运行）。

### 4.4 窗口镜像（Windows）

- 发现：`EnumWindows` + `GetWindowDisplayAffinity`；`prot = (affinity == WDA_EXCLUDEFROMCAPTURE || affinity == WDA_MONITOR)`（`BehindWindowMirrorManager.cs:120-158`，`WinCompat.cs` 常量）。
- 抓帧：`PrintWindow(hwnd, hdc, 0)` → 失败再 `PW_RENDERFULLCONTENT`（`ICaptureSource.cs:37-53`）；若目标 affinity ≠ `WDA_NONE` 且 3×3 采样点全黑 → `KernelBlockedBlank = true`、不出帧（`:58-64`）。
- 镜像窗：WinForms `Form`，`CreateParams` 设 `WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW`（`:407-416`），`ShowWithoutActivation = true`（`:402`）。
- 结论：PR 自述「跨进程 `PrintWindow(0/1/2/3)`、`WM_PRINT`、`BitBlt(GetWindowDC)`、`DwmRegisterThumbnail` 都被内核/DWM 清零或屏蔽，仅同进程可读回像素」（`docs/COMPATIBILITY.md`@pr17 Windows 段）→ **Windows 版无法真正实现「把防截屏窗口镜像出来」**，只做到了发现 + 计数 + 透明状态上报。

### 4.5 控制管道（Windows）

- 与 macOS 同名 7 条命令；请求/响应字段差异见 `03-control-api.md` §9。
- 关键差异：
  - `screenshot` 用 `Graphics.CopyFromScreen`（`ControlPipeServer.cs:330-360`），无 `wid` 支持（`wid` 字段会被忽略）；路径白名单是 `%TEMP%`，拒绝 `..`、拒绝重解析点（`:249-315`）；`rect` 需 4 个整数且 `0 < w,h ≤ 16384`（`:423-450`）。
  - `synth_click` 用 `SendInput` 绝对移动 + 左键按下 + 抬起（`:387-421`），同步完成；响应 `{ok, x, y}`（`:393-397`）。
  - `mirror` 无 `enabled` 时也能只读（`:211-228`）；带 `enabled` 时开启需要 `AllPrerequisitesReady`（`CoreEngine.cs:248-256`）。
  - `mode` 接受别名 `vhid|on|mode2|mode2a`，`off` 永远允许（`CoreEngine.cs:280-305`）。

### 4.6 Tester（Windows）

- 启动参数 `--parent-pid N`（`Skypro.Tester/Program.cs:1-26`）；父进程 1s 定时检查存活（`TesterForm.cs:140-145`）。
- 顶部：`WDA_EXCLUDEFROMCAPTURE (0x11)` 复选框（默认勾选；切换时 `SetWindowDisplayAffinity`，`:57-61, 170-180`）、`Trigger Synthetic Click`、`Clear`。
- Raw Input：`RegisterRawInputDevices`（鼠标/键盘 usage page 1）→ `WM_INPUT` → `GetRawInputData` → 记录 `_lastMouseDeviceHandle / _lastKbdDeviceHandle`（`:182-221`）。
- 钩子：自己的 `WH_MOUSE_LL`/`WH_KEYBOARD_LL` 取 `Injected / LOWER_IL_INJECTED / extraInfo`，用 `InputEventClassifier.Classify` 判定并写 ListView（列 `Time/Event/Verdict/Injected/hDevice/extraInfo`，`:260-325`）。
- 与 macOS 的差异：无 `实测截屏对比`；`Trigger Synthetic Click` 直接调用 `ControlPipeServer.PostSyntheticLeftClick(center)`（不经控制管道，`TesterForm.cs:72-84`）→ 对「跨进程由控制管道发起」的路径没有覆盖；无中文 UI；无文件日志（macOS 有 `EventLogWriter` 与 e2e 依赖的 `tester_events.log`）。

### 4.7 自动化测试（`windows/tests/TestRunner.cs`）

17 组（`TestRunner.cs:22-38`）：
`HidProtocol ABI & serialization`、`HidKeymap VK->HID->ScanCode`、`CursorStep micro-step bounds`、`InputFilter system & IME passthrough`、`ForceLockStateMachine transitions`、`InputEventClassifier verdicts`、`Localization prefix detection`、`PanelGeometry taskbar anchoring`、`WinCompat version & policy summary`、`SimpleJson round-trip & edge cases`、`RelayQueue coalescing, overflow ResetAll & epoch abort`、`InterceptionBackend stroke translation & Reset()`、`NativeVhfBackend IOCTL contract vs CTL_CODE`、`ControlPipeServer malformed & negative input matrix`、`VhidBridgeServer <-> VhidBridgeClient + watchdog`、`InputRelayEngine async worker -> VhidBridge -> MockBackend`、`ControlPipeServer E2E & path security`。
- 纯托管测试 + Mock 后端；**不依赖**真实 Interception 驱动、真实钩子注入或真实窗口（`TestAsyncRelayPipelineLive` 用 MockBackend，`TestVhidBridgeLive` 用 150/200ms 缩短的看门狗）。
- 断言示例：`HidProtocol` 线长 76/32、`kbd` reportId=1、`HidKeymap` VK_A→0x04 等（`:102-145`）。

---

## 5. macOS 原版 vs PR #17 逐项对照（差距/差异）

图例：✅ = 等价实现；🟡 = 部分/语义不同；❌ = 缺失。

| # | macOS 原版能力 | PR #17 | 说明 |
|---|---|---|---|
| 1 | 免责声明一次性门（F1） | ❌ | `windows/src/**` 无 disclaimer 相关代码 |
| 2 | 三态菜单栏小飞机（F2） | 🟡 | 有 0/1/2 三态托盘图标，但图案是纸飞机、状态来源是 `activeCount`（`Program.cs:118-135`） |
| 3 | 左键面板 / 右键总控菜单（F3） | 🟡 | 左键切换面板 ✅；右键只有 打开面板/全部开启暂停/退出 3 项；无「检查更新/发现新版本」 |
| 4 | 面板头部胶囊+副标题（F4） | 🟡 | 有；版本号硬编码 `0.1.0`，App 图标是字母 `S` |
| 5 | 门槛：屏幕录制（TCC） | 不适用 | 无对应；改为 `Capture API`（OS build 检查，不可由用户操作） |
| 6 | 门槛：辅助功能（TCC） | 🟡 | 改为 `Input Hooks`（低级钩子是否安装成功），只需点 `重试` 调 `ProbeVhidNow`（`SkyproPanelForm.cs:326-344`） |
| 7 | 门槛：内核虚拟 HID（Karabiner DriverKit） | 🟡 | 改为 Interception 驱动或自研 VHF 驱动；面板只显示后端名与一键安装 |
| 8 | TCC 授权引导小窗（F15） | ❌ | 无 |
| 9 | 双开关（F6） | ✅ | 两个开关在，写入/读取 `CoreEngine`/`UuidStorage` 偏好 |
| 10 | 底栏状态文本四态 | 🟡 | Windows 底栏用 `UpdateFooterLabels`（`SkyproPanelForm.cs:501` 起），未见 `仅镜像/仅虚拟 HID` 等四态文案 |
| 11 | 测试/关闭测试按钮 + 生命周期绑定 | 🟡 | 按钮有；Tester 由 `_testerProcess` 跟踪；`ExitApp` 里直接 `_testerProcess.Kill()`（`Program.cs:244-253`），切换时 `CloseMainWindow → 等 1s → Kill`（`:200-215`）；无 BundleID/系统级进程枚举；Tester 自己有父进程 1s 存活检查 |
| 12 | 复制日志到剪贴板 / 打开日志文件 | ❌ | Windows 只有「打开日志目录」「复制控制管道」 |
| 13 | 一键卸载（确认框 + force-lock 文案 + `--driver-only`） | 🟡 | 有卸载菜单项：`RunElevatedDriverScript("uninstall_vhid.ps1", true)` 先 `_engine.ForceLockAndClearMirrors()` 再提权启动 `powershell -File uninstall_vhid.ps1`（`SkyproPanelForm.cs:243-244, 545-566`）；启动失败则 `ReleaseForceLock`；无确认框、无成功/失败结果回读、无 `--driver-only`（Windows 脚本无此参数） |
| 14 | 内置 multiline 测试面板（F9） | 🟡 | WinForms Tester：WDA 复选框、Raw Input hDevice、注入标志分类；缺实测截屏对比、缺共享态切换、缺点击靶区按钮、缺日志文件、全英文、合成点击不经管道 |
| 15 | 看门狗 1.5s / 3.0s（F10） | ✅（位置不同） | 在 `VhidBridgeServer` 看门狗线程里由「距上次鼠标/键盘报告」计时（`VhidBridgeServer.cs:327-345`），held 标志在转发按键/按钮时置位（`:236-241, 272-277`），超时后 `_backend.Reset()` |
| 16 | 物理点击 / Esc 复位（F10） | ✅ | 在 LL hook 中 `EnqueueResetAll`（`InputRelayEngine.cs:254-261, 331-334`） |
| 17 | 退出时硬件复位 | 🟡 | `ExitApp`（`Program.cs:244-253`）只停 Timer、杀 Tester、隐藏托盘；`Application.Run` 返回后 `using` 触发 `engine.Stop()` → 停 controlPipe/mirror/inputRelay/embeddedBridge（`CoreEngine.cs:124-140`）；**未见**显式调用 `_backend.Reset()`（`InputRelayEngine.Stop`/`VhidBridgeServer.Stop` 是否复位**未确认**） |
| 18 | 窗口镜像（真实抓帧 + 底层镜像窗） | ❌/🟡 | 发现、计数、透明上报有；**抓不到跨进程 WDA 窗口像素** |
| 19 | f42 隧道 / tap 顺序重排 / 设备 ID 学习 | ❌ | 无等价物（技术前提不同） |
| 20 | 实时性能策略（P-Core RT、E-Core 抓帧、热路径无锁） | 🟡 | 低级钩子有「物理事件快路径」；未见线程亲和/优先级设置；钩子本身是系统全局的，性能风险见 06 |
| 21 | 更新检查与内置下载（F13） | ❌ | 未移植 |
| 22 | 本地化 zh/en/auto（F12） | 🟡 | 框架有（注册表持久化）；面板/托盘大量中英混排硬编码 |
| 23 | 控制 API 7 条命令（03） | ✅ | 同名同 JSON 行协议；字段/语义差异见 `03` §9 |
| 24 | UUID 隔离 | 🟡 | 管道名、日志路径用 UUID；但「安装期随机化」的 LaunchDaemon/目录不在 Windows（无服务安装，驱动是 Interception 全局服务） |
| 25 | 摘要文档/兼容矩阵 | ✅ | `docs/COMPATIBILITY.md`@pr17 新增 Windows 兼容段 |
| 26 | 单实例 | ❌ macOS 无 / ✅ Windows 有 | `Local\SkyproWindowsInstance` 互斥量 |
| 27 | SIGTERM/SIGINT 清理 | 🟡 | 控制台 `CancelKeyPress`；GUI 进程依赖正常退出路径 |
| 28 | 自动化测试 | 🟡 | 17 组托管+Mock；无真实端到端（macOS 有 32 项 e2e） |

---

## 6. 未确认 / 仅推断

1. **未实机编译运行 PR #17**：本机无 .NET SDK（`dotnet --list-sdks` 输出为空），且任务要求不构建。
2. `.github/workflows/*.yml` 的改动只从 API 知道行数（+16、+60/−3），未逐行读。
3. 面板「一键安装」在当前源码下会因 `-ExpectedSha256` 为空被脚本拒绝：**静态确认**（`SkyproPanelForm.cs:531-566`、`install_vhid.ps1:22-24, 70-73`），但未实机运行验证；是否 PR 作者在发布时另行补哈希未知。
4. `InputRelayEngine.Stop()` / `VhidBridgeServer.Stop()` 是否在退出时调用后端 `Reset()`：未逐行确认（已确认 `ExitApp` 本身不调 `Reset`）。
5. `VhidBridgeServer` 置位 `_mouseHeld/_kbdHeld` 的转发分支（`:230-292`）只看了 grep 到的置位/清位行，未逐行读整段分支逻辑。
6. 本地 `pr17` 分支是否与当前 main 存在文本冲突：浅克隆无法算 merge-base，GitHub 报 `MERGEABLE`（计算时点 2026-12-24），v0.0.7 之后的 main 提交未再合入测试。
