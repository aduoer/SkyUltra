# PR17 差距项 → Rattle 版补齐方案（gap-remediation）

> 产出：`docs/plan/gap-remediation.md`（只写本文件，不改其它文件）。
> 目标：把 `docs/spec/04` §5 的逐项对照、`docs/spec/05` 的 A1–A63 验收（❌/🟡/缺失部分）与 §7 的 12(+1) 条「必须补齐的差距」，逐条落到 **Rattle 主程序（SkyUltra.exe）+ Rust 桥接 DLL（winbridge.dll）** 的模块、机制、C 接口上，并给出优先级、驱动/管理员依赖、N/A 判定与并行开工拆分。
> 浅读的文档只作索引，不替代原文；本文凡引用行号处均为本次直接读源码核对。

---

## 0. 事实基准（本次读了什么）

| 来源 | 读法 | 用途 |
|---|---|---|
| `docs/spec/04-pr17-windows-port.md` | 全文 | §5 逐项对照、模块清单、未确认项 |
| `docs/spec/05-acceptance-checklist.md` | 全文 | A1–A63 判定与「PR17 现状」、§7 差距列表 |
| `docs/spec/02-features.md` | 全文 | macOS 原版可见行为与逐字中/英文案（F1–F16） |
| `docs/spec/06-windows-mapping.md` | 全文 | 机制映射、风险排序、本机现状、路线选项（Q1–Q4） |
| `docs/spec/03-control-api.md` | 标题 + §9（Windows 对照） | 7 条命令字段差异 |
| `docs/plan/rattle-cheatsheet.md` | 全文（§0–§6） | Rattle 语言/白名单 92 函数/`--image` DLL/回调/线程/缺项 |
| `skyultra/src/{main,app,state,bridge,events,localization,texts}.rt`、`skyultra/src/winbridge/{lib,state}.rs`、`skyultra/build.sh` | 读关键段 | 现有 Rattle 骨架（UI 壳：托盘/面板/语言/日志/单实例，无 CoreEngine） |
| `reference/Skypro-pr17/windows/scripts/install_vhid.ps1`、`uninstall_vhid.ps1` | 全文 | §5 bug 复核 |
| `reference/Skypro-pr17/windows/src/Skypro.App/SkyproPanelForm.cs:500-593`、`Program.cs:190-269` | 读 | `RunElevatedDriverScript`、`ExitApp`/`ToggleTester` |
| `reference/Skypro-pr17/windows/src/Skypro.Core/Vhid/VhidBridgeServer.cs:96-135`、`Common/ForceLockStateMachine.cs:17-60` | 读 | 退出复位、force-lock 状态机（内存态） |
| `reference/Skypro/src/app/sd_state.m`、`SkyProCoreBridge.m`、`sd_control_socket.m` | grep | force-lock 同为内存原子态（不落盘） |
| `reference/Skypro/resources/AppIcon.icns`、`docs/assets/logo.png` | 存在性 | G-39 图标素材 |

本次**没有**重跑 PR17 构建（本机无 .NET SDK），也**没有**在 Windows 上实机运行 PR17 或 Rattle 版；所有 PR17 行为判断来自源码静态阅读，已在表内逐条注明出处。

---

## 1. Rattle 版落位约定（后文表格的「Rattle 版怎么做」列以此为准）

### 1.1 硬约束（来自 `rattle-cheatsheet.md`，决定模块归属）

| 约束 | 后果 |
|---|---|
| 只有 92 个白名单 Win32 函数可 `extern "win64"` 直接调；user32 一个都没有；`CreateNamedPipeW`/`SetWindowsHookExW`/`ShellExecuteExW`/`CreateProcessW`/`SetClipboardData`/`EnumWindows`/`GetWindowDisplayAffinity`/`SetWindowDisplayAffinity`/`SendInput`/`SetCursorPos`/`RegisterRawInputDevices`/`TrackPopupMenuEx`/`SetWinEventHook`/`RtlGetVersion` 均不在名单 | **所有** GUI、钩子、命名管道服务端、提权/子进程、剪贴板、窗口枚举必须放在 Rust `winbridge.dll`（现有 `--image` 通道）或独立 Rust exe |
| `std::process::Command` 返回 `Unsupported`；`CreateProcessW` 不在白名单 | 起 Tester、提权跑安装脚本、重启自身 → 一律由 DLL 做（`ShellExecuteExW` / `CreateProcessW`） |
| 回调交给 Windows 必须是 `extern "win64" fn`，回调里 panic = 进程死（`0xC000001D`，不 unwind、不跑 Drop） | 低级钩子回调这种「系统消息链上同步调用、必须快速返回」的热路径放 DLL（Rust），不放 Rattle；Rattle 的退出复位必须**显式**调用，不能靠析构 |
| `-O3` 不可用（缺 `.rtb`），只能 `--baseline`；`--incremental/--watch/-g` 被拒 | 纯逻辑放 Rattle 没问题；每事件一次跨 C ABI 调用要省着用（计数/快照成批传） |
| 第 2 条：Rattle `std` 无 TLS（只有 Winsock 明文 TCP） | 更新器（HTTPS 下载）必须把网络放 DLL（WinHTTP/WinINet FFI 或 Rust FFI）→ 成本高，G-38 建议先裁 |

### 1.2 模块命名（后文用到的名字；「新增」= 目前 `skyultra/src` 里还没有）

**Rattle exe 侧（`skyultra/src/*.rt`）**
- 现有：`main.rt`、`app.rt`（事件循环/状态机）、`state.rt`（Snapshot）、`bridge.rt`（C ABI 声明与薄封装）、`events.rt`、`localization.rt`（`s(lang, zh, en)`）、`texts.rt`（槽位推送）。
- 新增：`core.rt`（门禁/快照计算/force-lock 状态机/探测节拍）、`json.rt`（SimpleJson 等价）、`proto.rt`（VHID 帧结构常量 76/32、report 布局）、`keymap.rt`（VK→HID usage/修饰位）、`input_filter.rt`（系统键/VK_PACKET 直通）、`cursor_step.rt`（微步/多屏边界）、`cmd.rt`（控制 API 7 命令分发）、`mirror_policy.rt`（排除名单/窗口分类）、`driver_pkg.rt`（驱动包常量/参数构造/结果→Toast 映射）、`uuid.rt`（管道/日志 UUID）、`classifier.rt`（五类判定，单测与 Tester 同源）、`update.rt`（仅若做更新器）。

**Rust `winbridge.dll`（`skyultra/src/winbridge/*.rs`）**
- 现有：`lib.rs`（导出 C ABI）、`ffi.rs`（Win32 FFI）、`gfx.rs`、`icon.rs`（托盘图标）、`log.rs`、`panel.rs`、`state.rs`（`WbState`/槽位/事件/条件变量）、`ui.rs`（UI 线程/消息循环/托盘）。
- 新增：`hooks.rs`（`WH_MOUSE_LL`/`WH_KEYBOARD_LL` + 注入分类 + 抑制判定）、`relay.rs`（中继队列/worker/看门狗/计数）、`vhid.rs`（Interception 后端 + NativeVHF IOCTL 后端 + Mock 后端 + 探测）、`pipe.rs`（控制命名管道服务端，SDDL DACL）、`mirror.rs`（EnumWindows/affinity/排除/镜像窗/清除）、`driver.rs`（`ShellExecuteExW runas` 后台等待 + 结果读回）、`clip.rs`（剪贴板/打开日志文件/重启自身）、`net.rs`（仅更新器）。

**独立 Rust exe**：`skyultra/src/tester/` → `SkyUltraTester.exe`（由 `winbridge.dll` 的 `wb_tester_start` 启动；不放进 Rattle 事件循环）。

### 1.3 WinBridge C ABI 扩展清单（接口冻结的建议内容；WP-0 产出）

| 类别 | 函数 / 事件（建议签名） | 备注 |
|---|---|---|
| 标志位 | `wb_set_flags(u32)`：bit0=vhidSwallow（`ready && vhid_on`，钩子热路径只读原子）、bit1=mirrorOn、bit2=disclaimerVisible、bit3=panelDismissByClickAllowed、bit4=driverBusy、bit5=testerAlive；`wb_set_menu_flags(u32)` + `wb_set_update_ver(ptr,len)` | 避免 `WbState` 反复改布局；钩子回调只读 atomics，不锁 |
| 文本 | `wb_set_text(slot, ptr, len)`（已有）；`NUM_SLOTS` 40 → ~96 | 槽位含免责声明全套、门槛行四态、底栏五态、菜单全部项、Toast、更新 |
| 注册表 | `wb_reg_get_dword(key,name,default)`、`wb_reg_set_dword(key,name,value)`、`wb_reg_get_str`、`wb_reg_set_str` | DLL `ffi.rs` 已有 `reg_get_string/reg_set_string`，照扩展 |
| 系统 | `wb_os_build()`、`wb_restart_self()`、`wb_open_log_file()`、`wb_copy_logs_tail()`（0=ok/1=empty/2=no file）、`wb_system_lang()`（已有） | 图标/版本常量由 `texts.rt` 管 |
| 驱动 | `wb_driver_probe(out: *mut u8)`（或 `wb_vhid_status_json`）、`wb_driver_run(kind, args_ptr, args_len)`；事件 `EV_DRIVER_RESULT{ok, code, stage}` | 后台线程等待，绝不阻塞 UI/Rattle 循环 |
| 钩子/中继 | `wb_hooks_install() -> i32`、`wb_hooks_reinstall() -> i32`、`wb_relay_start()`、`wb_relay_stop()`、`wb_vhid_reset_all()`、`wb_get_counters(out)` | 计数：vhidRelay/vhidMouseMove/unicodePassthrough/physicalFastPath/crossProcWdaBlocked |
| 管道 | `wb_pipe_start(ctrlName, bridgeName)`、`wb_pipe_stop()`；事件 `EV_CMD_REQUEST{clientId}` → Rattle `wb_cmd_take(clientId, buf, cap)` 取行 → `wb_cmd_reply(clientId, ptr, len)` | 服务端 3s 超时在 DLL 做（`CreateWaitableTimerExW` 在白名单） |
| 镜像 | `wb_mirror_set_excludes(ptr,len)`、`wb_mirror_clear()`；`what`: 见 G-19 | Rattle 下发排除名单，DLL 只执行 |
| Tester | `wb_tester_start(pid, pipeName)`、`wb_tester_stop()`；事件 `EV_TESTER_STARTED`、`EV_TESTER_EXITED` | 替代 PR17 的轮询 `_testerProcess` |
| 电源 | `wb_set_input_active(on)`（`SetThreadExecutionState`） | 等价 macOS `InputActivity` |

### 1.4 架构落位一句话

**Rattle = 策略与状态机**（门禁/快照/偏好/免责声明/文案/命令语义/force-lock/驱动结果分支/单测）；**winbridge.dll = Win32 实时面**（UI、钩子、中继、VHID 后端、管道、剪贴板、提权与子进程、镜像发现）；**SkyUltraTester.exe = 独立 Rust 测试窗**。Rattle 现有 `state.rt → WbState → wb_set_state` 与 `wb_next_event` 事件队列就是两者之间的正式界面，按上表扩展即可。

---

## 2. 总表：PR17 标 ❌ / 🟡 / 缺失 的项 + 05 §7 必须补齐的差距

说明：
- 编号 `G-xx` 为本方案工作项编号；「验收」列对应 `05` 的 A 编号；「§7#」对应 `05` §7 的编号。`05` §7 共列 **13 个编号项**：1–12 是必须补齐的实现项，第 13 项是「更新器移植或明确裁掉」的裁决项（裁掉即非必须）。本表 13 项全部覆盖。
- 优先级：**P0** = 阻断「一模一样」验收或触碰安全底线，必须最先做；**P1** = 验收可直接判定、依赖 P0 的可见功能；**P2** = 低风险收尾 / 平台不可行后的降级实现 / 需裁决项。
- 「驱动/管理员」列：`无` = 普通权限即可；`UAC` = 触发管理员提权；`驱动` = 需要已安装内核驱动才可实测；`N/A` = 架构不可行。

### 2.1 覆盖索引（05 §7 差距 → G 编号）

| §7# | 差距 | 对应 G |
|---|---|---|
| 1 | 免责声明一次性门（A1–A4） | G-01、G-02 |
| 2 | 托盘三态图标图案与 tooltip（A6–A9） | G-03 |
| 3 | 右键菜单完整项（A11） | G-04、G-05 |
| 4 | 面板文案逐字 + 完整 zh/en（A27） | G-13（连带 G-14/G-15/G-39） |
| 5 | 屏录/辅助功能的 Windows 等价流程（A14–A15） | G-07、G-09 |
| 6 | HID 驱动行子状态与四态文案（A16） | G-08 |
| 7 | 一键安装真正能成功（A17） | G-10（修法见 §5） |
| 8 | 卸载确认框 + 结果回读 + force-lock（A18） | G-11、G-12 |
| 9 | 底栏五态 / 重启生效 / 复制日志 / 打开日志文件 / 更新菜单（A22–A26） | G-15、G-16、G-17 |
| 10 | 镜像「真实可见拷贝」（A28–A32） | G-18、G-20、G-21（N/A 见 §4） |
| 11 | Tester 对齐（A45–A52，含 A34/A35/A49 经管道） | G-22、G-34–G-37 |
| 12 | 退出时硬件复位（A41） | G-26 |
| 13 | 更新器移植或明确裁掉（A63） | G-38 |

### 2.2 总表

| 编号 | 验收 / §7 | macOS 原版行为 | PR17 现状（出处） | Rattle 版怎么做（模块/机制/接口） | 优先级 | 驱动/管理员 |
|---|---|---|---|---|---|---|
| **G-01** | A1 A2；§7#1 | 首启只显示免责声明卡：标题 `免责声明/Disclaimer`、副标题 `请阅读并确认使用声明`、琥珀胶囊 `免责声明/Notice`、主句 + 三条要点、按钮 `同意并继续/Agree & Continue` 与 `退出/Quit`；同意 → 写 `SDDisclaimerAcceptedVersion=1` + 日志 `disclaimer v1 accepted`；未同意前不显示门槛/开关（02 F1） | ❌ 无任何 disclaimer 代码（04 §5#1；04 §2 检索 `disclaimer` 无命中） | `state.rt` 增 `disclaimer_accepted: bool` 与 `view: Disclaimer/Gate/Dashboard`；启动读 `wb_reg_get_dword("Software\\Skypro","DisclaimerAcceptedVersion",0)`；`texts.rt` 按 02 F1 逐字推免责声明专用槽（标题/副标题/胶囊/主句/三条要点标题+详情/同意/退出）；`panel.rs` 按 `WbState.view` 切视图（复用现有 panel 绘制引擎）；同意 → `wb_reg_set_dword(...,1)` + `bridge::log_msg("disclaimer v1 accepted")` → 切 Gate 并 `publish`；`退出` → `EV_QUIT`（走 G-26）。App 图标/版本见 G-39 | P0 | 无 |
| **G-02** | A4 | 同意后 `⋯ → 免责声明/Disclaimer` 可复审：按钮变 `我知道了/Close`，副标题 `软件免责声明与中立定位/Software disclaimer`，胶囊显示已就绪状态；显示期间该菜单项禁用；关闭只允许已接受且正在展示时（02 F1） | ❌ 无 | 同 G-01 视图加 `showing_disclaimer: bool`；`menu_flags` 里 bit「disclaimer 禁用」由 Rattle 算；新增 `EV_MENU_DISCLAIMER`（DLL → Rattle）；复审时副标题/按钮槽用 `Close` 变体；`关闭` 不改 `disclaimer_accepted` | P0 | 无 |
| **G-03** | A6–A9；§7#2 | 22×17 模板小飞机（机身+翼+飞行员头+围巾线稿）三态：0/2 全描边；1/2 垂直中线左半填黑；2/2 全填；随深浅任务栏反色；tooltip 三态逐字：`Skypro 全部保护中（左键展开 · 右键菜单）` / `Skypro 部分保护中（…）` / `Skypro（左键打开面板 · 右键菜单）`（02 F2） | 🟡 纸飞机；1 态用多边形填充、2 态加绿点；tooltip 只有 `Skypro`；状态来源 `activeCount`（`TrayIconRenderer.cs:9-71`；`Program.cs:117-142`） | `icon.rs` 重绘小飞机关联三态（几何按 `SkyProAppDelegate.swift:223-345` 的路径重采样，或预渲染 3 态×浅/深任务栏=6 张 32/48px PNG 内嵌）；`WbState` 加 `tray_state`（0/1/2），由 Rattle `core.rt` 计算：`!ready 或 (mirror_on==0 && vhid_on==0)` → 0；`ready` 且仅一开 → 1；双开 → 2；`texts.rt` 按 `tray_state` 推 `SLOT_TRAY_TIP`；DLL 只在状态变化时重建 HICON 并写 `NOTIFYICONDATA.szTip` | P1 | 无 |
| **G-04** | A11；§7#3 | 右键菜单：有更新时首项 `发现新版本 v<ver> — 立即下载`；总控 `保护开关（未就绪）` 禁用 / `全部暂停保护`（勾）/ `全部开启保护`；`检查更新…`；分隔线；`退出 Skypro`；`autoenablesItems=false` 显式控制禁用（02 F3） | 🟡 仅 打开面板 / Enable All ↔ Pause All / 退出 3 项；未就绪不置灰；无检查更新（`Program.cs:88-104,147-157`） | `wb_set_menu_flags(u32)`（toggle_all 可用/勾选、check_update 可用、has_update）+ `SLOT_MENU_UPDATE_VER`；`panel.rs` 用 `TrackPopupMenuEx` 按 flags 置 `MF_GRAYED`/`MF_CHECKED`/`MF_SEPARATOR`；点击回 `EV_MENU_OPEN_PANEL`(已有)/`EV_MENU_TOGGLE_ALL`(已有)/`EV_MENU_CHECK_UPDATE`/`EV_QUIT`(已有)；右键先隐面板（DLL 内做）；文案全走槽 | P1 | 无 |
| **G-05** | A10 A12；§7#3 | 左键切面板；锚定在状态图标下方并夹取屏幕内；再点隐藏；Esc 关闭；`allReady && !driverBusy && !installingUpdate && !disclaimerVisible` 时点面板外关闭（02 F3/F14） | 🟡 左键切换有；锚定按 `Cursor.Position` 而非图标；Esc/点外关闭未见（`Program.cs:159-176`；05 A10） | 锚定：`ui.rs` 调 `Shell_NotifyIconGetRect`（用现有 uID 的 `NOTIFYICONIDENTIFIER`）拿托盘图标 RECT → 交 Rattle `panel_geometry.rt` 夹取（移植 PR17 `PanelGeometry.cs`）；拿不到才退回 `GetCursorPos`；Esc/点外：面板可见期间 DLL 临时挂 `WH_KEYBOARD_LL`（只看 `VK_ESCAPE`）与 `WH_MOUSE_LL`（只看点击是否落在 panel rect 外），**永远 `CallNextHookEx` 不吞**，隐藏即摘钩；能否点外关由 `wb_set_flags` bit3 给（Rattle：`allReady && !driverBusy && !disclaimerVisible && update 未安装中`）；每次派发 `EV_PANEL_HIDDEN`（已有） | P1 | 无 |
| **G-06** | A10（不抢焦点/不进 Alt+Tab） | `NSPanel` nonactivating、`.transient`、`.fullScreenAuxiliary` | 🟡 面板是 WinForms Form，05 未给 PR17 现状 | 保持现有 `panel.rs` 的 `WS_EX_NOACTIVATE + WS_EX_TOOLWINDOW`、`ShowWithoutActivation` 等价；配合 G-05 的钩子实现不激活即可关闭 | P2 | 无 |
| **G-07** | A13–A15；§7#5 | 三行 `屏幕录制/Screen Recording`、`辅助功能/Accessibility`、`内核虚拟 HID 驱动/Kernel Virtual HID`；未就绪副标题 `点右侧授权，可把图标直接拖进列表` + `去授权/Grant`；已就绪绿勾 + `已就绪/Ready`；门槛未全过不出现双开关（02 F5） | 🟡 三行改名为 窗口捕获接口/低级输入钩子/内核虚拟 HID 驱动；行 1 = OS build 检查、无授权流程；行 2 只有 `重试` 刷新快照，不重装钩子（`SkyproPanelForm.cs:308-364,337-340`） | **采用 06 Q3 选项 C**：标题与文案逐字用 macOS 三项（02 F5），语义按 Windows 替代——行 1 `capture_ok = build>=19041`（DLL 新 `wb_os_build()` 用 `RtlGetVersion`）；build 不足：行未就绪、副标题 `需要 Windows 10 2004 或更高版本`、按钮 `去授权` 弹信息卡（Windows 无授权动作，偏差登记）；否则 `已就绪`。行 2 `hooks_ok`：按钮 `去授权/Grant` → `EV_GATE_ROW2_ACTION` → Rattle 调 `wb_hooks_reinstall()` **真正重装**主 loopback 钩子并把结果写回 `WbState.hooks_ok`，失败则行保持未就绪并显示失败说明可再试；`status.tapReady` 同源。行 3 见 G-08。`texts.rt` 给每行 title/sub/action/status 四组槽；`panel.rs` 支持就绪绿勾/按钮/忙碌转圈三形态；`core.rt` 在 `!ready` 时对开关事件直接忽略（`guard`） | P1 | 无 |
| **G-08** | A16；§7#6 | `driverSubStatus` 四态 + `driverActionTitle`：就绪 `DriverKit 内核虚拟键鼠已就绪`/无按钮；已装已连未激活 `已安装 · 请在系统设置允许驱动程序扩展`/`去授权`；版本不匹配 `版本不匹配 · 需重新安装 v9.0.0`/`重装`；未装 `离线内置驱动 · 免关 SIP 一键安装`/`一键安装`（02 F5.3） | 🟡 仅 `已就绪 (<后端名>)` / `需安装签名 Interception 或 VHF 驱动` + `一键安装`（`SkyproPanelForm.cs:350-364`） | `state.rt`/`core.rt` 增 `VhidSub {Ready, InstalledNotActive, VersionMismatch, Missing}`（由 `wb_vhid_status_json` 探得的 `installed/active/version/connected/kbdReady/pointingReady` 推）；`texts.rt` 给 Windows 化四态 + 按钮文案（结构逐字对应，Windows 措辞登记偏差）：就绪 `内核虚拟键鼠已就绪`；已装未激活 `已安装 · 请重启 Windows 激活驱动`/`重启`（或 `去授权` 打开 `services.msc`，由 lead 定稿）；版本不匹配 `版本不匹配 · 需重新安装 v<drv>`/`重装`；未装 `离线内置驱动 · 一键安装`/`一键安装`；另加「安装中/探测中」转圈态。就绪判定 = `bridgeOnline && connected && !versionMismatch && kbdReady && pointingReady && !forceLocked` | P1 | 无（文案）；操作归 G-10/G-11 |
| **G-09** | A14 A15 A26；§7#5 | 屏录/辅助功能 `去授权` → `tccutil reset` + 系统设置 + `PermissionDockController` 拖拽小窗 + Toast 序列 + 每 4 tick 探测自动重启；底栏 `重启生效/Restart`（条件 `!disclaimer && !allReady && !screenRecordingReady`）（02 F5.1/F5.2/F7/F15） | ❌ 无 TCC（Windows 无等价授权，06 §2/§5） | **N/A**：Windows 无 TCC、无 `tccutil`、无导航小窗；替代 = G-07 的行 1/行 2 流程（见 §4）。`重启生效` 条件在 Windows 等价为 `!allReady && !capture_ok`（只有旧系统才会假）→ 重启无用，建议条件逻辑保留但正常环境永不出现（文档登记 N/A）；`重启 Skypro` 菜单项仍做（G-17） | P2 | N/A |
| **G-10** | A17；§7#7 | 点 `一键安装` → Toast `请在系统弹窗中授权安装内核驱动…` → 管理员弹窗（提示语 `Skypro 需要管理员权限安装 … 内核虚拟 HID 驱动与后台服务`）→ 内置 `install_vhid.sh`（版本不匹配时加 `--skip-activate --reinstall-driver`）→ 成功 Toast `内核虚拟 HID 驱动安装并激活成功` → 探测 → 第三行 `已就绪`；只装未激活 → 打开扩展设置 + Toast `安装完成，请在系统设置允许驱动程序扩展`；rc≠0 → `已取消驱动安装` / `驱动安装失败，可复制日志排查`；无脚本 → `未找到内置安装脚本…`（02 F5.3） | 🟡 面板拼 `powershell -ExecutionPolicy Bypass -File "<script>"` 未传 `-ExpectedSha256` → 脚本空哈希直接 throw；`Process.Start` 不取退出码、Toast 只有 `已在管理员终端启动…`；无成功/失败/取消分支（`SkyproPanelForm.cs:531-566,347`；`install_vhid.ps1:16,58-59`〔本地副本行号，04 记为 22-24/70-73〕） | **详见 §5**：`driver_pkg.rt` 内置 `INTERCEPTION_ZIP_SHA256` + 构造完整参数（`-ExpectedSha256 <hex> -LocalZipPath <zip> -ResultPath <json>`）；`bridge::driver_run` → `driver.rs` `ShellExecuteExW(runas, SEE_MASK_NOCLOSEPROCESS)` 后台线程等退出码（1213=UAC 取消）并读结果文件 → `EV_DRIVER_RESULT{ok,code,stage}`；Rattle 按 02 分支出 Toast、`ProbeVhidNow(fresh)`、推四态；脚本同步改（强制 64-hex、结果文件、优先内置 zip、哈希后置建目录） | P0 | UAC + 驱动 + 重启（Interception 首次安装必须重启才 active） |
| **G-11** | A18；§7#8 | `⋯ → 一键卸载内核驱动…` → 确认框（标题 `确认卸载 Skypro 内核驱动组件？`、三条要点、末句 `卸载后 Skypro 将锁定功能，直到重新安装内核驱动。`、按钮 `确认卸载/取消`）→ force-lock + 清镜像 → Toast `正在卸载 Skypro 驱动组件…` → 提权跑 `uninstall_vhid.sh --driver-only` → rc0 探测 + Toast `Skypro 驱动组件与残留已卸载`；取消/失败回滚 force-lock + Toast `已取消卸载` / `卸载失败，可复制日志排查`；无脚本 Toast（02 F8） | 🟡 `RunElevatedDriverScript("uninstall_vhid.ps1", true)` 直接提权，无确认框、无结果回读、无结果 Toast（`SkyproPanelForm.cs:243-244,545-566`）；force-lock 仅内存（`ForceLockStateMachine.cs:17-60`，与 macOS `sd_state.m` 同为内存原子态，重启后驱动已不在 → 自然回门槛，无持久化需求） | `panel.rs` 加确认对话框视图（文案逐字，中/英，按钮 `EV_DLG_CONFIRM`/`EV_DLG_CANCEL`）；Rattle `core.rt` 移植 ForceLock 状态机（NONE/ARMED/OFFLINE，`ObserveVhidReady(ready, fresh)`）；确认 → `ForceLockAndClearMirrors`（`wb_mirror_clear` + flags）+ Toast → `bridge::driver_run(uninstall, args)`；`EV_DRIVER_RESULT`：rc0 → fresh probe + `驱动组件与残留已卸载`；1213 → `ReleaseForceLock` + probe + `已取消卸载`；其他非 0 → `ReleaseForceLock` + probe + `卸载失败，可复制日志排查`；菜单 `卸载` 项由 `driver_busy` 置灰（G-12） | P1 | UAC（卸载脚本） |
| **G-12** | A17/A18（驱动忙） | 驱动安装/卸载期间：菜单 `一键卸载` 禁用、`一键安装` 按钮转圈、门槛区不响应开关（02 F5/F8） | 未见（`SkyproPanelForm.cs` 无 busy 态） | `state.rt` 加 `driver_busy: bool`；`wb_set_flags` bit4 + `menu_flags` 置灰；`panel.rs` 转圈由 `WbState.driver_busy` 画；`EV_DRIVER_RESULT` 清除 | P1 | 无 |
| **G-13** | A27 F12；§7#4 | 所有面板/菜单/Tooltip/Toast 文字走 `l10n.s(zh,en)`；Auto/Zh/En 三档、即时生效、重启保留、`跟随系统 (中文或English)`、当前项带勾、系统语言变化自动跟随（02 F12） | 🟡 `Localization.cs` 有 Auto/Zh/En 并存 `HKCU\Software\Skypro\LanguageSetting`，但面板/托盘大量中英混排硬编码（`Program.cs:90-104`、`SkyproPanelForm.cs:203-250`），Tester 全英文（02 F12 差异） | 以现有 `localization.rt::s(lang, zh, en)` + `texts.rt` 为基座：① 按 02 F1–F11 建全量文案表（免责声明、门槛四态、解锁面板、底栏五态、菜单全项、Toast、Tester），`texts.rt` 按 `view`/子状态挑槽；② DLL 禁硬编码可见文字：清查 `panel.rs`/`ui.rs`/`icon.rs`/`log.rs` 的字符串，全改读槽或把 `lang` 传进 DLL 查同一张 Rust 文案表（Tester 同）；③ `NUM_SLOTS` 扩到 ~96；④ 系统语言变化 `WM_SETTINGCHANGE` → `EV_SYS_LANG_CHANGED` → Rattle 重算 auto 并 `publish` | P0 | 无 |
| **G-14** | A19 A20 A21 | 解锁面板副标题 `底层镜像 · 内核虚拟 HID`；行 1 `防截屏窗口镜像/Window Mirror` 副标题：关 `已暂停` / 开且有镜像 `运行中 · 已镜像 <n> 个窗口` / 开且 0 `运行中 · 自动识别防截屏窗口`；行 2 `内核虚拟 HID/Kernel Virtual HID` + `IOHID` 徽标、副标题：关 `已暂停` / 开 `运行中 · 原生内核硬件事件`；开关是 Toggle 样式（02 F6） | 🟡 标题 `防截屏窗口镜像 / Anti-Capture Mirror`、`内核虚拟 HID 输入 / Kernel Virtual HID`；副标题 `受保护窗口: N 镜像: M` / `后端: <B> 转发: N`；文字按钮 ON/OFF（`SkyproPanelForm.cs:404-470`）；现有 Rattle `texts.rt` 沿用 PR17 文案 | `texts.rt` 换回 02 F6 逐字；`WbState` 加 `mirror_sub_state`（0 暂停/1 有镜像/2 监听中）；`panel.rs` 画 Toggle 开关（开=skyBlue/emerald，禁用态灰）；`IOHID` 徽标随 `vhid_on` 亮灭；非 ready 时开关置灰且 Rattle 忽略事件（G-07 guard）；行 1 的 n 取 `mirror_windows`（G-18 降级后恒 0 → 显示 `自动识别防截屏窗口` 文案） | P1 | 无 |
| **G-15** | A22 | 底栏左端五态：`等待授权/Setup`、`运行正常/Running`、`仅镜像/Mirror Only`、`仅虚拟 HID/HID Only`、`已暂停/Paused`；未接受/正在看免责声明时固定 `MIT 开源 · 100% 本地运行/MIT Open Source · 100% Local`（02 F7） | 🟡 `UpdateFooterLabels` 只做测试按钮文案，无五态（`SkyproPanelForm.cs:501` 起；05 A22） | `core.rt` 算 `footer_state: Agree/Disclaimer/Setup/Running/MirrorOnly/HidOnly/Paused`；`texts.rt` 推 `SLOT_FOOTER_STATUS`；`panel.rs` 底栏左端绘制该槽 | P1 | 无 |
| **G-16** | A23 A24 A25；§7#9 | 底栏 `测试/关闭测试`、`复制日志/Copy Logs`（把 UUID 日志末 64KB 写入剪贴板，截半行；Toast `已复制运行日志到剪贴板` / `当前日志为空` / `暂无运行日志`）；`⋯` 菜单：更新项、`刷新状态`、语言子菜单、`免责声明`、`检查更新…`、`自动检查更新`、`打开测试面板↔关闭测试面板`、`复制运行日志`、`打开日志文件`、`一键卸载内核驱动…`、`重启 Skypro`、`退出 Skypro`；忙碌态禁用（02 F7） | 🟡 底栏仅 测试 与 `...`；菜单只有 语言三项/打开日志目录/复制控制管道/卸载/退出；无复制日志、无打开日志文件（只有目录）（`SkyproPanelForm.cs:203-250`） | DLL `clip.rs`：`wb_copy_logs_tail()`（读当前 UUID 日志末 64KB、UTF-8→UTF-16、`OpenClipboard/EmptyClipboard/SetClipboardData(CF_UNICODETEXT)`，返回 0/1/2）、`wb_open_log_file()`（`ShellExecuteW` 打开日志文件本身；`wb_open_log_folder` 已有）；`panel.rs` 按 `menu_flags` + 新槽补齐菜单项；Rattle：`EV_MENU_REFRESH`→重新探测、`EV_MENU_COPY_LOGS`→`wb_copy_logs_tail`+Toast、`EV_MENU_OPEN_LOG_FILE`、`EV_MENU_RESTART`（G-17）；`SLOT_COPY_LOGS`/`SLOT_TEST_BTN` 已存在/扩展 | P1 | 无 |
| **G-17** | A26（等价物）F14 | `重启 Skypro` → `open -n` 新进程后旧退出；`重启生效` 见 G-09 | ❌ 无重启自身；`ExitApp` 只 `ExitThread`（`Program.cs:244-253`） | `clip.rs` `wb_restart_self()`：先 `wb_release_mutex()`（当前互斥量在 `wb_init` 持有，不释放新实例会以「已有实例」退出），`CreateProcessW` 启动同 exe（带 `--restarted`、继承环境），旧进程走 G-26 复位退出；新实例在 `wb_init` 对 `--restarted` 加重试等待互斥量（≤3s）。`重启生效` UI 按 G-09 结论（N/A 条件） | P2 | 无 |
| **G-18** | A28–A32；§7#10 | 发现 `sharingType=none` 窗口 → SkyLight 抓帧 → 底层镜像窗（不抢焦、忽略鼠标、不进窗口循环）→ 拖动时隐藏、停 80ms 恢复；`status.mirrorWindows/protectedWindows/frames` 同步（02 F11） | 🟡/❌ 发现 + 计数 + 透明上报有；`PrintWindow` 对 WDA 窗口全黑 → `KernelBlockedBlank` 不出帧（`ICaptureSource.cs:58-64`；`WinCompat.cs:101-110`） | **N/A（架构不可行，06 §2.3）**；采用如实降级（06 Q1 选项 A/D）：`mirror.rs` 保留发现/计数 → `WbState.protected_windows`、`mirror_windows` 恒 0、`frames` 仅计尝试；副标题走 02 的 0 窗口态文案（G-14）；镜像窗对象代码保留默认不创建（G-20）；Tester「实测截屏对比」如实展示（G-34）；README/02 登记偏差。**不做**选项 B（镜像非 WDA 窗口）与 C（注入/内核绕过） | P2 | 无 |
| **G-19** | A33 | 排除名单：Skypro、Window Server、Dock/程序坞、ControlCenter/控制中心、NotificationCenter/通知中心、SystemUIServer、loginwindow、Spotlight/聚焦、Screen Sharing/屏幕共享、Wallpaper、UniversalControl、AirPlayUIAgent 不计数不镜像（02 F11） | 🟡 有候选过滤但未逐一核对排除名单（`BehindWindowMirrorManager.cs:120-158`；05 A33） | `mirror.rs`：`EnumWindows` + `GetWindowDisplayAffinity ∈ {0x11, WDA_MONITOR(1)}` → `GetWindowThreadProcessId` 取进程名/类名，排除 `explorer.exe`（`Shell_TrayWnd/Progman/WorkerW`）、`ShellExperienceHost.exe`、`StartMenuExperienceHost.exe`、`SearchHost.exe`、`TextInputHost.exe`、`dwm.exe`、`LockApp.exe`、自身 `SkyUltra.exe`、`SkyUltraTester.exe`；名单由 Rattle `mirror_policy.rt` 经 `wb_mirror_set_excludes` 下发（不进 DLL 硬编码）；`inspect_windows` 的 `protected` 对排除 owner 为 0；单测名单过滤 | P1 | 无 |
| **G-20** | A28 A30 A31 A32（可验证子集） | 镜像窗：位置=目标窗下方、尺寸一致、点击穿透、Alt+Tab/任务栏不出现、拖动隐藏/80ms 恢复、清除（02 F11） | 🟡 窗口做了但无帧；拖拽行为未验证（04 §4.4；05 A31） | 因无帧（G-18），保留 `mirror.rs` 的分层透明窗骨架（`WS_EX_LAYERED + WS_EX_TRANSPARENT + WS_EX_NOACTIVATE + WS_EX_TOOLWINDOW`、`ShowWithoutActivation`）默认不创建；`SetWinEventHook(EVENT_SYSTEM_MOVESIZESTART/END, EVENT_OBJECT_LOCATIONCHANGE)` 写拖拽隐藏逻辑备用；`status.mirrorWindows` 只在真的建了镜像窗时 +1（默认 0）→ A30–A32 判据降为「受保护计数/清理」可验证，像素/跟随项 N/A（登记） | P2 | 无 |
| **G-21** | A32 | 关镜像开关或门槛失效 → 镜像立即清空，`mirrorWindows=0`、`mirror=0`（仅指开关）或 `prerequisitesReady=0`（02 F11） | 🟡 `ClearAllMirrors` 存在、门槛驱动（04 §4.2 `CoreEngine`） | `core.rt` 每次 Snapshot 变化若 `!ready 或 !mirror_on` 调 `bridge::mirror_clear()`（DLL 枚举自身镜像窗类销毁）；保证一个轮询周期内计数归 0 | P1 | 无 |
| **G-22** | A34 A35 A49；§7#11 | `模拟软件点击` 优先经控制 socket `synth_click`（跨进程）；VHID 关 → `🚨合成/告警` 且来源=合成者 PID；开 → `✅硬件/放行`、`counts.vhidRelay` 增（02 F9.5） | 🟡 Tester 进程内直调 `ControlPipeServer.PostSyntheticLeftClick(center)` 不经管道；不覆盖跨进程路径（`TesterForm.cs:72-84`）；`synth_click` 响应仅 `{ok,x,y}`（03 §9） | Tester（G-34 的 Rust exe）读 `SKYPRO_CONTROL_PIPE`（DLL 启动时注入）→ 连管道发 `synth_click`，失败回退自身 `SendInput`；主程序 `cmd.rt` 处理 `synth_click`（补 `pid/mode/prerequisitesReady` 字段）；判定等价：关 = `LLMHF_INJECTED` 且 Raw Input `hDevice==0`；开 = `Injected==0` 且 `hDevice!=0`；**风险 R1**：Interception 注入事件是否仍带 `INJECTED` 未验证（06 §2.1）→ 若带，改走「`dwExtraInfo` 标记 + Tester 识别」或 VHF 路线（§7 未决） | P1 | 无（实测需驱动） |
| **G-23** | A36 A43 A44 | 键盘直通：`VK_PACKET`/媒体/音量/亮度/IME 不吞、无映射直通；`keys[32]`、修饰位；微步 `SetCursorPos(目标-微步)` + 相对报告、多屏负坐标（02 F16） | 🟡 `InputFilter.IsPassthroughSystemKey` + 无映射直通 + `CursorStep` + `MaxKeys`，单测有、未实机（04 §4.2；A36/A43/A44） | 纯函数移植到 Rattle：`proto.rt`、`keymap.rt`、`input_filter.rt`、`cursor_step.rt`（源：PR17 `HidProtocol.cs`/`HidKeymap.cs`/`InputFilter.cs`/`CursorStep.cs`，表与 macOS `sd_hid_keymap.h` 对齐），`--self-test` 用 PR17 17 组测试向量复验；实时转发在 DLL `relay.rs`（钩子回调必须 Rust 侧）：读 atomics 标志判定吞/放，队列 + worker + `SendPointing/SendKeyboard`；过滤表由 Rattle 经 `wb_config_filters` 下发，避免两处维护；worker 里 `SetCursorPos(tx-step, ty-step)`（user32）+ 相对报告 | P1 | 无（实测需驱动） |
| **G-24** | A37 A38 | 看门狗 1.5s/3.0s 按「held 且距上次中继/操作」计时，日志 `watchdog: auto-releasing stuck virtual mouse buttons=0x… after 1.5s idle` / `…keyboard mod=0x… after 3.0s idle`（02 F10） | ✅ 但基准不同：`VhidBridgeServer` 按「距上次鼠标/键盘报告」计时（`VhidBridgeServer.cs:316-345`；`SetWatchdogTimeoutsForTesting:50-54`） | 看门狗挪到 DLL `relay.rs`：`mouse_held` 在转发 Down 置位/Up 清位，`last_mouse_relay_tick` 在转发 Down/滚轮/移动时刷新；超时 → 入队 `ResetAll` + 后端 `Reset()` + 清 held + **逐字**日志行；50ms 轮询或定时器；保留测试注入超时的开关；Rattle 只路由日志/统计 | P1 | 无（Mock 可测） |
| **G-25** | A39 A40 | 物理点击 / 物理 Esc 立即复位虚拟状态（仅当虚拟 held 且来源非虚拟设备） | ✅ LL hook 里 `_virtualHeldFlag != 0` → `EnqueueResetAll`（`InputRelayEngine.cs:254-261,331-334`） | 同逻辑进 `relay.rs`：`!injected` 的按键/按钮 + held → `ResetAll`；Esc=`VK_ESCAPE`；注意物理设备软件模拟带注入标志的误判风险（06 §2.1，未验证）；`--self-test`：mock held + physical down → 立即 Reset | P1 | 无 |
| **G-26** | A41；§7#12 | 退出前 `sdVHIDSendReset`（KBD_RESET+POINTING_RESET），退出后不残留按键，退出后合成输入不再被吞（02 F10） | 🟡/❌：04 §6#4 未确认。**本次核对：`VhidBridgeServer.Stop()` 无条件 `_backend.Reset()`（`VhidBridgeServer.cs:127-129`），`CoreEngine.Stop` 停各子系统（04 §5#17），`ExitApp` 只 `ExitThread` 依赖 `using` 析构（`Program.cs:244-253`）→ 正常路径实际已复位，未实机** | Rattle **显式**收尾（Rattle panic 不跑 Drop）：`EV_QUIT`/`EV_APP_QUIT` → `core::shutdown()`：`wb_relay_stop()`（清队列+held）→ `wb_vhid_reset_all()`（后端 Reset + 日志 `vhid-bridge reset before exit`）→ `wb_shutdown()`；`wb_shutdown` 内再兜底一次 Reset（等价 PR17 `Stop` 兜底），并先停钩子再停桥；`--smoke-check` 只走一遍退出路径 | P0 | 无 |
| **G-27** | A42 F16 | 「宁可不开，绝不错杀」：后端离线时永远放行原事件 | ✅ `!IsCachedReady` → `CallNextHookEx`（`InputRelayEngine.cs:266-271,344-348`） | DLL `hooks.rs` 第一句读原子 `flags_vhid_swallow`（来自 `wb_set_flags` bit0），为 0 立即 `CallNextHookEx`；回调不取锁、不 call 回 Rattle；`--self-test`：`swallow=0` 时事件必放行；`swallow` 只在 `ready && vhid_on && vhid 缓存就绪` 为 1（Rattle 计算） | P0 | 无 |
| **G-28** | A43（实机） | 光标微步闭环：四角/多屏负坐标 ≤1px、拖拽不断点 | 🟡 `CursorStep.ChooseMicroStepInBounds` + `SetCursorPos(tx-step, ty-step)`（`InputRelayEngine.cs:461-490`），单测有未实机 | `cursor_step.rt` 移植 + 单测；DLL `relay.rs` worker 调 `SetCursorPos`（user32，DLL 内直接 FFI）与 `SendPointing`；多屏 `EnumDisplayMonitors`/`GetSystemMetrics(SM_XVIRTUALSCREEN…)`；实机判据要装驱动后跑 20 点采样 | P1 | 无（实测需驱动） |
| **G-29** | 04 §5#19（F16） | tap 顺序审计/头插尾插、f42 隧道、f87 设备 ID 学习、后台目标键盘直通（field40） | ❌ 均无等价：tap 重排（06 #18）、f42 隧道（#19）、前台 PID 跟踪（#20） | **N/A**：LL 钩子链无法枚举/重排（`CallNextHookEx` 由系统链决定）；无外部可观察者故 f42 隧道不需要（`dwExtraInfo` 原样保留）；LL 钩子无设备 ID → 设备学习无等价（Raw Input `hDevice` 只在 Tester）；LL 钩子无目标 PID → 后台目标直通无等价。替代：钩子被摘后自恢复（定时 `wb_hooks_ready()` 自检 → 失败则 `wb_hooks_reinstall()`，复用 G-07）；文档登记（§4） | P2 | N/A |
| **G-30** | 04 §5#20 F14 | `InputActivity`（allReady && vhid 时 `userInitiatedAllowingIdleSystemSleep + latencyCritical`）；性能策略 P-Core RT / E-Core 抓帧 / 热路径无锁 | 🟡 低级钩子有物理快路径；无线程优先级/电源请求（04 §5#20） | `relay.rs` 线程 `SetThreadPriority(TIME_CRITICAL)`（可再 `SetThreadAffinityMask` 避开 E-Core，未验证收益）；`wb_set_input_active(on)` → `SetThreadExecutionState(ES_CONTINUOUS + (on ? ES_SYSTEM_REQUIRED : 0))`；QPC 测延迟 | P2 | 无 |
| **G-31** | A53–A59（03 §9） | 7 条命令：单行 JSON + `\n`；字段/错误原文见 03 §1–§5；服务端 3s 收发超时；`screenshot` 支持 `wid`/`rect`、路径白名单 `/tmp`；`synth_click` 响应 `{ok,pid,mode,prerequisitesReady}`；`inspect_windows` 字段 wid/pid/owner/layer/cgSharing/slsRc/slsSharing/protected；`status` 含 tapLevel 等 | ✅ 同名 7 条，但差异：`screenshot` 忽略 `wid`；路径改 `%TEMP%` 白名单 + 拒 `..`/重解析点；`synth_click` 只 `{ok,x,y}`；`inspect_windows` 改 hwnd/pid/owner/affinity/protected/bounds；无服务端 3s 超时；`status` 增 platform/pipe/compat/vhid.backend（03 §9；`ControlPipeServer.cs:190-245,330-421`） | `pipe.rs`：`CreateNamedPipeW`（不在白名单 → 必须 Rust）+ SDDL DACL `D:(A;;FA;;;SY)(A;;FA;;;<UserSid>)` + `PIPE_REJECT_REMOTE_CLIENTS` + `GetNamedPipeClientProcessId`（照抄 PR17 `NamedPipeHelper.cs`/`ControlPipeServer.cs` 参数）；每连接读一行 → `EV_CMD_REQUEST{clientId}`，Rattle `cmd.rt` 用 `json.rt` 解析/分发 → `wb_cmd_reply`；3s 超时在 DLL；保持 macOS 字段名与错误原文（03），Windows 额外字段保留并登记 03 §9；`synth_click` 补 `pid/mode/prerequisitesReady`；`screenshot` 的 `wid`：未设 WDA 的窗口可 `GetWindowRect`+屏幕 BitBlt 尽力，WDA 窗口如实失败/黑（N/A，见 §4）；`uuid.rt` 生成管道名（G-32） | P1 | 无 |
| **G-32** | A60 A61 | UUID 隔离：socket/日志目录+文件/偏好键随机 UUID；日志目录 0700、文件 0600；首行含版本+平台兼容摘要+三门禁（02 F14；01 §5/§7） | 🟡 管道名、日志路径用 UUID；无安装期随机化（`UuidStorage.cs:8-64`；04 §5#24）；日志 `%LOCALAPPDATA%\Skypro\<uuid>\<uuid>.log` | `uuid.rt`：首启用 `ProcessPrng`（白名单 `bcryptprimitives`）生成 ControlPipeUUID/BridgePipeUUID/LogDirUUID/LogFileUUID 存 `HKCU\Software\Skypro`；`SKYPRO_CONTROL_PIPE`/`SKYPRO_BRIDGE_PIPE` 覆盖保留（须 `\\.\pipe\` 前缀）；日志首行对齐 macOS 格式（版本、`platform=windows`、门禁状态）；权限依赖 `%LOCALAPPDATA%` 每用户 ACL（等价 0700/0600，登记） | P1 | 无 |
| **G-33** | A62 | 偏好持久：镜像默认开、输入默认 vhid、语言 Auto、自动检查更新开（若做） | 有两开关偏好（`UuidStorage.cs:160-215`）；现有 Rattle 只有 `LanguageSetting` | `wb_reg_get/set_dword`：`HKCU\Software\Skypro\{MirrorEnabled, InputMode(off/vhid), LanguageSetting, DisclaimerAcceptedVersion, AutoCheckUpdates}`；默认 mirror=1、mode=vhid、lang=auto；启动读 → Snapshot；改开关即写 | P1 | 无 |
| **G-34** | A45–A52；§7#11 | Tester：独立窗口默认 `sharingType=none`；顶栏 `切换防截屏`/`实测截屏对比`/`模拟软件点击`；裁决横幅；A/B/C 计数靶区；测试输入框+`发送`+`清空输入`；日志列 时间/标签/事件/目标/位置/来源/f41/f87/f45/f42；`忽略鼠标移动`、`隐藏 Up`、`复制日志`、`清空日志`；截屏对比与模拟点击优先经控制 socket，失败回退；日志文件持久化；父进程 1s 守护；主程序退出即关；单实例；中文 UI（02 F9） | 🟡 WinForms 452 行：仅 WDA 复选框 + `Trigger Synthetic Click`（进程内直调）+ `Clear` + 列 Time/Event/Verdict/Injected/hDevice/extraInfo + Raw Input + 父进程；缺 实测截屏、靶区、输入框、日志文件、复制日志、中文、经管道（`TesterForm.cs`；04 §4.6） | **Tester 改为独立 Rust exe** `SkyUltraTester.exe`（`skyultra/src/tester/`，rustc 编译；DLL 用 `CreateProcessW` 启停）：`wb_tester_start(pid, pipeName)`/`wb_tester_stop()` + `EV_TESTER_STARTED/EXITED`（替代轮询）；参数 `--parent-pid <pid>`、`--control-pipe <name>`（并注入 `SKYPRO_CONTROL_PIPE`）；管道客户端共享 Rust 代码发 `screenshot`/`synth_click`，无管道回退 `SendInput`/屏幕抓图；列：Injected（LL flags）/hDevice（Raw Input）/extraInfo（f42 等价）/f45 无等价显示 `-`；日志文件写 `%LOCALAPPDATA%\Skypro\tester\`；UI 文案用 `lang` 本地化表（与主程序同一份常量）；父进程 1s 守护；`ToggleTester` 对 `CloseMainWindow → 等 1s → TerminateProcess` 等价（`Program.cs:205-229` 照抄） | P1 | 无（驱动相关判据需驱动） |
| **G-35** | A46 A47 | Tester 默认 `sharingType=none`，标题/状态文字随切换变化，`GetWindowDisplayAffinity` 验证 | 🟡 WDA 复选框默认勾选（`TesterForm.cs:57-61`）；无 sharingType 文案/ 切换反馈 | Tester（Rust）`SetWindowDisplayAffinity(hwnd, 0x11 / 0)` + 状态文字 `默认防截屏已开启（WDA_EXCLUDEFROMCAPTURE）— 开关 Skypro 后点「实测截屏」或「模拟软件点击」即时对比`（中/英）；`GetWindowDisplayAffinity` 自检 | P1 | 无 |
| **G-36** | A50 | 五类判定：放行（硬件事件）/ `🚨合成/告警` / `⚠️异常/无f87` / `⚠️带f42标记` / 中性；统计计数（总/放行/合成/无f87/带f42）| 🟡 `InputEventClassifier` 86 行五类、统计缺；无中文、无日志文件、无复制日志、无忽略鼠标移动（04 §2；05 A50） | 判据映射（Windows 等价，05 §8）：`synthetic` = Injected≠0；`hardwarePass` = Injected==0 && hDevice≠0 && extraInfo==0；`suspiciousNoDevice` = Injected==0 && hDevice==0；`suspiciousUserData` = Injected==0 && hDevice≠0 && extraInfo≠0；`neutral` = 滚动/修饰/移动 且 Injected==0 && hDevice==0；`classifier.rt` 与 Tester 同源（单测向量抄 PR17 `TestRunner.cs`）；标签/颜色/计数/清空/复制在 Tester | P1 | 无 |
| **G-37** | A51 A52 | 生命周期强绑定 + 独立启动 Tester 也可用（降级可接受） | 🟡 `ExitApp` Kill Tester、轮询 IsTesterRunning；独立启动 ✅（`Program.cs:190-253`） | 同上 G-34：DLL 启停 + 事件同步；主程序退出先 `wb_tester_stop()`；Tester 无管道时全部走回退路径；`running_test` 由 `EV_TESTER_EXITED` 置 0 → `SLOT_TEST_BTN` 刷新 | P1 | 无 |
| **G-38** | A63；§7#13 | 自动/手动检查更新、发现新版本弹窗、6 线程分片下载、SHA-256、安装并重启、GitHub 白名单、loopback 测试、`自动检查更新` 开关（02 F13） | ❌ 未移植（04 §5#21） | **建议先裁掉**（P2）：README/02/05 登记「Windows 版不含更新器」；菜单相关项（检查更新/自动检查更新/发现新版本/下载卡）一并隐藏。若要移植：HTTPS+TLS 不在 Rattle std（Winsock 明文）→ `net.rs` 用 WinHTTP FFI（Rust 直接 extern，无需 crate）+ `bcrypt` SHA-256；状态机 `update.rt`；自替换重启用 `CreateProcessW` 新 exe/`MoveFileExW` 换名（`MoveFileExW` 在 45 项白名单里）；UI 卡按 02 F13；成本中高 | P2（裁决项） | 无 |
| **G-39** | A6 A13 F4 | 面板头：应用图标 34×34、`Skypro`、`v<appVersion>`（原版 v0.0.7）；有新版本时更新小胶囊 | 🟡 蓝底字母 `S` 图标；版本硬编码 `0.1.0`（`SkyproPanelForm.cs:19,110-135`）；现有 Rattle `texts.rt` `APP_VERSION="v0.1.0"`、`BACKEND_NAME="Mock"` | 用 `reference/Skypro/resources/AppIcon.icns` / `docs/assets/logo.png` 提位图内嵌 `winbridge`（`panel.rs` 画 34×34，另作 exe 图标）；`APP_VERSION` 单常量（建议 `v0.0.7` 对齐原版，或发布号，一处修改；同时用于日志首行/更新比较）；`BACKEND_NAME` 由 `wb_vhid_status_json` 给 | P1 | 无 |
| **G-40** | 04 §5#11 | Tester 生命周期由系统通知 + `SKYPRO_PARENT_PID` 跟踪（02 F9.1） | 🟡 进程句柄 + Kill，父进程 1s | 由 G-34/G-37 覆盖（DLL 事件 `EV_TESTER_STARTED/EXITED` 替代轮询；不依赖 BundleID 级进程枚举） | P2 | 无 |
| **G-41** | 04 §5#27 | SIGTERM/SIGINT 优雅退出以清理 VHID 状态/socket（02 F14） | 🟡 控制台 `CancelKeyPress`；GUI 依赖正常退出路径 | GUI 子系统程序无控制台信号：DLL `ui.rs` 处理 `WM_QUERYENDSESSION`/`WM_ENDSESSION` → 先同步 `Reset` 兜底并推 `EV_QUIT`（给 Rattle 有限时限）；`SetConsoleCtrlHandler` 仅控制台模式/`--smoke-check` 用；正常退出仍走 G-26 | P2 | 无 |
| **G-42** | 04 §5#24 | 安装期随机化 LaunchDaemon UUID 支持目录/守护日志（`install_vhid.sh`） | 🟡 Windows 无服务安装，只管道/日志 UUID | **N/A**：Windows 无 LaunchDaemon；Interception 是全局服务、无 UUID 安装物；替代 = G-32 的管道/日志/偏好 UUID + 安装 manifest 的 `preExistingInterception/archiveSha256/installDir`（卸载归属判断） | P2 | N/A |
| **G-43** | A5 / 04 §5#26 | macOS 由 AppKit 自然单实例 | ✅ 互斥量 `Local\SkyproWindowsInstance`；现有 Rattle `wb_init` 已实现 | 保持；`wb_restart_self` 需先释放互斥量（G-17） | — | 无 |
| **G-44** | 04 §5#28 | macOS 32 项 e2e + 单测 | 🟡 17 组托管 + Mock，无真实 e2e（04 §4.7） | `--self-test` 参数进 `app.rt`：跑 `json/proto/keymap/input_filter/cursor_step/force_lock/classifier/relay_queue` 纯函数断言（向量抄 PR17 `TestRunner.cs`）并打印 `PASS n/n`；Rust 侧 `cargo test`/`rustc --test` 覆盖 `winbridge` 纯函数；实机 e2e 依赖驱动（R1） | P1 | 无 |

> 小计：P0 五项（G-01、G-02、G-10、G-13、G-26、G-27——按行算 6 行，G-02 与 G-01 同组）；其余为 P1/P2。表中没有把 04 §5 标 ✅ 的项（#9、#15、#16、#23、#25）列为差距——#15/#16 的语义调整分别并入 G-24/G-25，#23 的字段差异并入 G-31，#9 并入 G-14，#25 并入 G-13/`docs` 文案。

---

## 3. PR17 已覆盖、直接照抄即可的能力清单（别重复实现）

> 用法：这些能力在 PR17 里已有可运行的实现或完整规格，Rattle 版**不用重新设计**，直接按「落位」搬代码/搬数据。对照 04 §2 模块清单与 §4 实现要点。

| 能力 | PR17 出处 | Rattle 版落位 | 抄什么 / 注意 |
|---|---|---|---|
| 托盘三态 + 深浅任务栏主题判定 | `TrayIconRenderer.cs:9-71`、`Program.cs:118-135` | `icon.rs`（已有）只换绘制 | 抄「按系统主题选深/浅色图标」的判断；状态来源改成 Snapshot（G-03）；绿点去掉 |
| 托盘左键切换 / 右键菜单骨架 / 单实例互斥 / 1200ms 轮询 Timer | `Program.cs:88-176`、`skyultra/src/winbridge/lib.rs`（已有 `wb_init`） | 已有 | 已有；菜单项按 G-04 扩，锚定按 G-05 改 |
| 语言三档 + 注册表持久 + 系统语言探测 | `Localization.cs`、`UuidStorage.cs:160-215`、现有 `localization.rt`/`wb_system_lang`/`wb_get_lang_setting`/`wb_set_lang_setting` | 已有 | 只需把文案表补全（G-13），逻辑不动 |
| 偏好读写（镜像/输入模式） | `UuidStorage.cs:8-30,160-215`、`CoreEngine.cs` | `prefs`（`wb_reg_*` 新增） | 键名照 PR17（`MirrorEnabled`/`InputMode`/`LanguageSetting`）；补 `DisclaimerAcceptedVersion`（G-01） |
| UUID 管道名/日志路径/覆盖变量 | `UuidStorage.cs:32-64`、`NamedPipeHelper.cs` | `uuid.rt` + `pipe.rs` | 抄 `SKYPRO_CONTROL_PIPE`/`SKYPRO_BRIDGE_PIPE` 规则（须 `\\.\pipe\` 前缀）、`%LOCALAPPDATA%\Skypro\<uuid>\<uuid>.log` 布局、日志行格式 `[yyyy-MM-dd HH:mm:ss.fff pid=…]` |
| 控制 API 7 条命令的 JSON 协议与错误原文 | `ControlPipeServer.cs:190-450`、`SimpleJson.cs`、03 §9 | `json.rt` + `cmd.rt` + `pipe.rs` | 抄请求/响应字段名、错误串（`invalid json`/`missing cmd`/`unknown cmd: x`/`invalid mode (use off 或 vhid)` 等，见 03 §5）、路径白名单与重解析点拒绝逻辑（`ControlPipeServer.cs:249-315`）；差异项按 G-31 改 |
| 管道安全（SDDL DACL + `PIPE_REJECT_REMOTE_CLIENTS` + 客户端 PID） | `NamedPipeHelper.cs:11-44`、`ControlPipeServer.cs:27-37,117-119` | `pipe.rs` | 照抄 SDDL 字符串与创建参数；`CreateNamedPipeW` 只能 Rust |
| VHID 帧协议（76B/32B、magic `SDVH`、op、keyboard report 67B、`MaxKeys`） | `HidProtocol.cs`、`tests/TestRunner.cs:109-136` | `proto.rt`（常量/序列化）、`relay.rs`（组帧） | 抄布局与测试向量；`WireSize` 断言必须保持 |
| VK→HID usage/修饰位表、系统键直通表、微步表 | `HidKeymap.cs`、`InputFilter.cs`、`CursorStep.cs`（对应 `sd_hid_keymap.h`/`sd_input_filter.h`/`sd_cursor_step.h`） | `keymap.rt`、`input_filter.rt`、`cursor_step.rt` | 直接搬表 + 搬 PR17 断言（VK_A→0x04、Esc、F1…） |
| Interception 后端（动态加载 `interception.dll`、设备探号、stroke 翻译、修饰位 `0xE0+bit`、`Reset()`） | `InterceptionBackend.cs`、`InterceptionNative.cs`、`VhidBridgeServer.cs:56-77`（先 VHF 后 Interception 的顺序） | `vhid.rs`（Rust） | 抄初始化顺序与 stroke 翻译表；`interception.dll` 搜索路径照 `InterceptionNative.cs:127-136`（exe 目录/`driver/`/`%ProgramFiles%\Skypro\driver`/系统目录）；`is_driver_loaded` 门禁 |
| NativeVHF 后端 IOCTL 契约 | `NativeVhfBackend.cs:11-16`、`driver/skypro_vhid_ioctl.h` | `vhid.rs` | 抄 4 个 `CTL_CODE`（0x00222000/4/8/C）、`\\.\SkyproVhid` 打开与查询；驱动本身未编（`driver/README.md`），本次只用探测文案 |
| VhidBridge 服务端/客户端（帧协议、看门狗、`IsCachedReady` 缓存） | `VhidBridgeServer.cs`、`VhidBridgeClient.cs` | `vhid.rs` + `relay.rs` | 内嵌进程内即可（PR17 默认 `startEmbeddedBridge=true`）；独立 `SkyproHIDBridge.exe` 可后置；看门狗改基准（G-24） |
| ForceLock 状态机 | `ForceLockStateMachine.cs:17-79`（与 macOS `sd_state.m:199-263` 同构） | `core.rt` | 抄 NONE→ARMED→OFFLINE 转移与 `ObserveVhidReady(ready, fresh)`；内存态（无持久化） |
| 门禁快照字段与判定 | `CoreEngine.cs:155-182`、`WinCompat.cs:17,86-94` | `core.rt` + `state.rt` | 抄 `CaptureApiReady`(build≥19041)/`InputHooksReady`/`VhidReady` 五字段/`AllPrerequisitesReady`；门禁不满足时停 relay/mirror/ResetVirtualState |
| 输入中继的框架（LL 钩子安装/原子回滚、injected 标志分类、`IsCachedReady` 直通、RelayQueue 合并/溢出 ResetAll/epoch 丢弃、worker 分支） | `InputRelayEngine.cs`、`RelayQueue.cs` | `hooks.rs` + `relay.rs`（Rust） | 逻辑照搬；测试向量照抄 `TestRunner.cs` 的 `RelayQueue coalescing, overflow ResetAll & epoch abort`；事件分类器 `InputEventClassifier.cs` → `classifier.rt` |
| 窗口发现（`EnumWindows` + `GetWindowDisplayAffinity`），`inspect_windows` 基本结构 | `BehindWindowMirrorManager.cs:120-158`、`CoreEngine.cs:380-410` | `mirror.rs` + `cmd.rt` | 抄枚举与 affinity 判定；排除名单按 G-19 补 |
| Tester 的 Raw Input `hDevice` 采集、WDA 复选框、注入标志分类列、父进程守护 | `TesterForm.cs:57-85,135-221,260-325`、`Skypro.Tester/Program.cs` | `tester/`（Rust exe） | 抄 Raw Input 注册/`WM_INPUT` 解析与 `--parent-pid` 守护；UI 文案/日志列按 G-34/G-36 扩 |
| 本地化探测（`DetectSystemLanguage`）、`PanelGeometry`、`SimpleJson` 边界用例 | `Localization.cs`、`PanelGeometry.cs`、`SimpleJson.cs`、`TestRunner.cs:22-38` | `localization.rt`（已有）、`panel_geometry.rt`、`json.rt` | 测试向量照抄（17 组里 10 组是纯函数，全部可搬进 Rattle `--self-test`） |
| `--smoke-check` 启动自检（打印 `pipe=… ready=… hooks=…` 后退出） | `Program.cs:30-45` | `app.rt` `--smoke-check` | 抄行为；Rattle 版在退出时走一遍 G-26 复位 |
| Windows 兼容矩阵/文档段（`docs/COMPATIBILITY.md` Windows 段） | PR17 新增（04 §1） | `README`/`docs` | 文字素材直接复用；N/A 项按 §4 改写 |

---

## 4. 架构上做不到的差距（N/A）与替代

| N/A 项 | 为什么做不到（架构/平台） | Rattle 版替代 | 受影响的验收 |
|---|---|---|---|
| 跨进程抓 `WDA_EXCLUDEFROMCAPTURE` 窗口像素，画进镜像窗（A29 / A28 帧） | `WDA_EXCLUDEFROMCAPTURE` 由 win32kfull/DWM 在内核侧对**所有跨进程路径**屏蔽：`PrintWindow`(0/1/2/3)、`WM_PRINT`、`BitBlt(GetWindowDC)`、`DwmRegisterThumbnail`、WGC 均回黑/空（06 §2.3；PR17 `docs/COMPATIBILITY.md` Windows 段、`ICaptureSource.cs:58-64`）。合法替代只有：注入目标进程（违反零注入红线）或自写签名内核驱动绕过（违背产品定位 + EV/WHQL 签名） | 如实降级（06 Q1-A/D）：保留发现 + 计数 + 透明/清除（G-18/G-21）；镜像窗骨架留代码不创建（G-20）；副标题用 02 的 0 窗口态文案；Tester「实测截屏对比」如实显示「开/关都不可见」；README/02/05 登记偏差；A29 判 N/A | A28–A32（帧/跟随项 N/A；计数/清理项可验） |
| TCC 授权流程：屏录/辅助功能 `去授权`、`tccutil reset`、`PermissionDockController` 拖拽小窗、4 tick 探测自动重启、屏录就绪 Toast（A14/A15 的授权部分） | Windows 无 TCC；`Graphics.CopyFromScreen` 不需要权限，低级钩子安装不需授权（06 §1#13、§2.1） | G-07：行 1 = OS build 判定（不足时信息卡）；行 2 = 真正重装钩子的 `去授权` 按钮；行 3 = 驱动四态（G-08） | A14 判 N/A（改为 G-07 行 1 等价流程）；A15 改由 G-07 行 2 满足 |
| `重启生效` 按钮（A26） | 只在「未授权屏录」时有意义；Windows 行 1 失败 = 旧系统，重启不改变 | 保留条件逻辑但正常环境不出现；`重启 Skypro` 菜单（G-17）单独做 | A26 判 N/A（登记） |
| tap 顺序审计与重排（`sd_tap_order.h`） | Windows 低级钩子链由系统按安装顺序维护、无法枚举或重排（06 #18） | `hooks.rs` 定时自检 `wb_hooks_ready()`，被摘即 `wb_hooks_reinstall()`（G-07/G-29） | 无直接 A 项（F16 缺陷面） |
| f42 隧道（`rearmCarryF42ForWatchdog` 等） | Windows 没有外部可观察的 equivalent（06 #19）；无需为看门狗续期标记 | `dwExtraInfo` 原样保留（Tester 显示为 extraInfo，判 `suspiciousUserData`） | A50 的 `f42` 列以 extraInfo 等价 |
| f87 设备 ID 学习、后台目标键盘直通（field 40 目标 PID）、前台 PID 跟踪 | LL 钩子结构体无设备 ID、无目标 PID（06 #3/#15/#20）；Raw Input `hDevice` 只在声明 Raw Input 的窗口可见 | 设备维度只在 Tester 用 Raw Input `hDevice`；后台目标不区分（登记为语义偏差）；前台 PID 用 `GetForegroundWindow` 也无处可用 → 不实现 | A35/A36 的 f87 列以 hDevice 等价；后台目标键盘判据登记偏差 |
| 安装期 UUID（LaunchDaemon 支持目录/守护日志） | Windows 无 LaunchDaemon；Interception 是全局服务（06 #22） | 管道名/日志 uuid/偏好键（G-32）+ manifest 记录归属（G-10/G-11） | A60 只验管道/日志/偏好 UUID |
| `screenshot` 的 `wid`（按窗口号截图，含被遮挡） | macOS `screencapture -l<wid>` 有窗口级合成快照；Windows `CopyFromScreen` 只能截屏幕区域，WDA 窗口还被屏蔽（06 §2.3） | 未设 WDA 的窗口：`GetWindowRect` + 屏幕区域 BitBlt 尽力；WDA 窗口：如实失败/黑并登记；`wid` 字段仍校验为数字（错误原文保留） | A57 的 wid 项判 N/A/部分（登记） |
| SIGTERM/SIGINT 优雅退出 | GUI 子系统 Windows 进程无控制台信号 | `WM_QUERYENDSESSION`/`WM_ENDSESSION` + 退出兜底 Reset（G-41）；控制台模式保留 `SetConsoleCtrlHandler` | 无直接 A 项 |
| macOS Dock 重开（`applicationShouldHandleReopen`） | 无 macOS Dock | 二次启动静默退出即可（A5 允许「静默退出（或前置已有窗口）」）；可选：`wb_restart_self` 的同款「置前已有面板」用已有实例的 Named 事件通知（后置） | A5 已 ✅ |
| 更新器的「访达中显示」/ `open -n` 安装语义 | macOS 特有 | 若做更新器：打开下载文件夹 + 新 exe `CreateProcessW`（G-38）；否则随 G-38 裁掉 | A63 随裁决 |
| 语义偏差（非功能缺失，必须登记）：「零 Hook」品牌表述（Windows 实为全局 LL 钩子）；「原生内核硬件事件」文案（Interception 是过滤驱动不是新 HID 设备，06 §2.4）；「离线内置驱动」文案（PR17 实际是下载） | 平台机制差异 | 文案按 02 逐字保留或登记改写；README 增「Windows 平台实现说明」；G-13 文案表登记差异清单 | 文案类 A 项以 02 原文为准，「等价、非原字段」按 05 §8 说明 |

---

## 5. 「一键安装驱动」静态 bug 的 Rattle 版修法

### 5.1 静态复核结果（本次直接读源码；行号均为本地 `reference/Skypro-pr17` 副本实测，与 04 文档所记略有偏移）

1. **调用方没传哈希**：`SkyproPanelForm.cs:553-559` 只拼 `-ExecutionPolicy Bypass -File "<scriptPath>"`，随后 `psi.Verb = "runas"; psi.UseShellExecute = true; Process.Start(psi)`——**没有 `-ExpectedSha256`，也没有 `-LocalZipPath`**。
2. **脚本空哈希直接 throw**：`install_vhid.ps1:16` 的 `[string]$ExpectedSha256 = ""`，`:58-59` `if ([string]::IsNullOrWhiteSpace($ExpectedSha256)) { throw "Refusing to install unverified archive…" }` → 从面板点「一键安装」必然在此失败（`#Requires -RunAsAdministrator` 与下载会先执行，即会先下载再拒绝）。
3. **没有结果回读**：`Process.Start` 返回的进程对象被丢弃；Toast 只有 `已在管理员终端启动 install_vhid.ps1`（`:559`）。UAC 取消（`Process.Start` 抛 `Win32Exception`，`NativeErrorCode=1223`）只走 `catch` 的 `ShowToast(ex.Message)`；成功/失败/需重启全都没有分支，和 02 F5.3 的完整 Toast 序列不符（05 A17）。
4. **「离线内置驱动」没有离线包**：脚本默认（`$LocalZipPath=""`）用 `Invoke-WebRequest` 从 GitHub Release 下载 `Interception.zip`（`:17` DownloadUrl、`:48-51` Invoke-WebRequest）；仓库 `reference/Skypro-pr17/windows/` 下只有 `scripts/`、`driver/`（C 脚手架），**没有** `Interception.zip`。文案与实现不一致。
5. **只校验 zip 哈希，不校验解压后的二进制**：`interception.dll`/`install-interception.exe` 无 Authenticode/文件哈希校验（脚本只做 `Get-FileHash` 对 zip）。
6. **校验前已产生副作用**：`:27-28` 先 `New-Item` 建 `%ProgramData%\Skypro` 与 `%ProgramFiles%\Skypro\driver`，再做哈希检查。
7. **卸载脚本会删掉应用偏好**：`uninstall_vhid.ps1:49-51` `Remove-Item "HKCU:\Software\Skypro" -Recurse -Force` → 连 `LanguageSetting`、`ControlPipePath`（以及 Rattle 版要新增的 `DisclaimerAcceptedVersion`、开关偏好）一起清掉，与 macOS `uninstall_vhid.sh --driver-only`「保留 App 日志/控制 socket/语言偏好」（02 F8）相反，也会破坏 A62。
8. 卸载脚本无 `-ResultPath`/退出码约定（只有 `$LASTEXITCODE` 的 warning），同样无法回读。

### 5.2 修法（三层一起做，缺一不可）

**A. 数据层：哈希内置（单一来源）**
- 新增 `skyultra/src/driver_pkg.rt`：
  - `pub const INTERCEPTION_VERSION: &str = "v1.0.1";`
  - `pub const INTERCEPTION_ZIP_NAME: &str = "Interception.zip";`
  - `pub const INTERCEPTION_ZIP_SHA256: &str = "<64 位大写十六进制，发布时钉死>";`
  - `pub fn install_args(script_path: &str, zip_path: &str, result_path: &str) -> String` —— 唯一构造命令行的地方。
- 发布/构建约束：`skyultra/build.sh`（或 `tools/pack_*`）检查 `INTERCEPTION_ZIP_SHA256` 长度为 64、全十六进制且不等于占位符，否则打包失败（防止再发一个空哈希版本）；同时把 `driver/Interception.zip` 放到 `dist/driver/`（离线包），并在 `dist/driver/package.json` 写 `{file, sha256, version, downloadUrl}` 供发布核对。Rattle 运行时优先读 `driver/package.json`（`std::fs` 可用），缺省用常量。
- 说明：内置哈希为主，`-ExpectedSha256` 传参为审计留痕（日志打印所用哈希，便于排查）。

**B. 调用层（Rattle + DLL）：参数 + 结果通道**
- Rattle `driver_pkg.rt::install_args` 产出（示例，路径按实际拼）：
  `-NoProfile -NonInteractive -ExecutionPolicy Bypass -File "C:\...\scripts\install_vhid.ps1" -ExpectedSha256 <64HEX> -LocalZipPath "C:\...\driver\Interception.zip" -ResultPath "C:\ProgramData\Skypro\install-result.json"`
  （`-LocalZipPath` 存在才带；不存在才让脚本走下载，并同时带 `-ExpectedSha256`。）
- `bridge::driver_run(DIR_INSTALL, args)` → DLL 新增 `driver.rs`：
  - `ShellExecuteExW`：`lpVerb="runas"`、`lpFile="powershell.exe"`、`lpParameters=args`、`nShow=SW_HIDE`、`fMask=SEE_MASK_NOCLOSEPROCESS | SEE_MASK_FLAG_NO_UI`；
  - 返回失败且 `GetLastError()==1223 (ERROR_CANCELLED)` → 立即 `push_event(EV_DRIVER_RESULT, ok=0, code=1223)`（UAC 取消）；
  - 成功 → 起后台线程 `WaitForSingleObject(hProcess, 120_000)` → `GetExitCodeProcess` → 读 `ResultPath`（若存在，取出 `stage/message`）→ `push_event(EV_DRIVER_RESULT, ok, code, stageIdx)`；
  - 绝不阻塞 UI 线程/Rattle 事件循环；`driver_busy` 由 Rattle 置位（G-12）。
  - 卸载走同一个函数 `driver_run(DIR_UNINSTALL, args)`（参数 `-NoProfile -NonInteractive -ExecutionPolicy Bypass -File "<scripts>\uninstall_vhid.ps1" -ResultPath "C:\ProgramData\Skypro\uninstall-result.json"`）。
- Rattle `app.rt` 的 `EV_DRIVER_RESULT` 分支（按 02 F5.3 / F8）：
  - 安装：`code==1223` → Toast `已取消驱动安装 / Driver installation canceled`，清 busy，状态不变；
  - `code==0` 且 fresh probe 后 `VhidSub==Ready` → Toast `内核虚拟 HID 驱动安装并激活成功 / Kernel Virtual HID installed & activated`；
  - `code==0` 且 `VhidSub==InstalledNotActive` → Toast `安装完成，请重启 Windows 以激活驱动（…）` + 第三行 `已安装 · 请重启 Windows 激活驱动` + 按钮 `重启`（重启电脑/重试探测，按 G-08 定稿）——**登记 Windows 偏差**：Interception 首次安装需重启，Windows 不可能在脚本返回时「已激活」；
  - 其他 → Toast `驱动安装失败，可复制日志排查 / Driver install failed — copy logs for details`（把 `ResultPath` 的 `message/stage` 写主日志）。
  - 卸载：`code==0` → fresh probe + Toast `Skypro 驱动组件与残留已卸载`；`1223` → `ReleaseForceLock` + probe + `已取消卸载`；其他 → `ReleaseForceLock` + probe + `卸载失败，可复制日志排查`。
- `--self-test` 断言：`install_args` 含 `-ExpectedSha256`、哈希 64 位十六进制、含 `-LocalZipPath`（当包存在）与 `-ResultPath`。

**C. 脚本层（Rattle 版自带 `skyultra/scripts/install_vhid.ps1`、`uninstall_vhid.ps1`，从 PR17 复制后改）**
- `install_vhid.ps1`：
  1. 参数改为 `[Parameter(Mandatory=$true)][ValidatePattern('^[0-9A-Fa-f]{64}$')][string]$ExpectedSha256`（或脚本内写 `$PinnedSha256 = '<64HEX>'`，参数缺省取它；两者都非空才允许继续——保留「空值拒绝」语义但不再有默认空串可触发）。
  2. 新增 `[string]$ResultPath = ""`；全程 `try/catch/finally`，在 `finally` 里原子写 JSON `{ok, stage, exitCode, message, ts}`（先写 `.tmp` 再 `Move-Item -Force`），并 `exit 0/1`。
  3. 先判 `$LocalZipPath` 是否存在：存在即用（离线优先）；不存在才下载；`Invoke-WebRequest` 加 `-TimeoutSec 60`。
  4. 哈希校验**之后**再 `New-Item` 建 `%ProgramFiles%\Skypro\driver`（`%ProgramData%\Skypro` 可提前，因为结果文件要落那里）。
  5. 解压后额外校验：对 `x64\interception.dll`、`install-interception.exe` 算 SHA-256 写进 manifest（`fileHashes`），并 `Get-AuthenticodeSignature` 校验 `interception.sys`/`interception.dll` 的签名状态（`Status -eq 'Valid'`，否则 throw）——补上 PR17 缺的供应链校验。
  6. 安装完写 manifest（保留 PR17 的 `installedAtUtc/preExistingInterception/archiveSha256/installDir` + 新增 `version`、`fileHashes`）。
- `uninstall_vhid.ps1`：
  1. **删掉** `Remove-Item "HKCU:\Software\Skypro"`（改为只清驱动物：`%ProgramFiles%\Skypro\driver`、manifest、`keyboard/mouse` 服务；不碰偏好键 `LanguageSetting/ControlPipePath/DisclaimerAcceptedVersion/MirrorEnabled/InputMode`）；
  2. 加 `[string]$ResultPath`、同样的 JSON 结果文件与退出码；
  3. 保留「preExisting 则保留驱动」与「Stop-Process SkyproHIDBridge」逻辑（参数名照旧，`--driver-only` 语义 = 只卸驱动，等价）。
- 两脚本顶部都加 `Set-StrictMode -Version Latest; $ErrorActionPreference = 'Stop'`（已有）。

**兜底**：`wb_driver_probe`/fresh probe 永远是「就绪」的唯一判据——即使脚本报成功，探测不到 `is_driver_loaded`/VHF 状态就不显示就绪（与 PR17 `ProbeVhidNow` 一致）。

---

## 6. 给 lead 的模块拆分建议

### 6.1 工作包（WP）

| WP | 归属/语言 | 内容（模块） | 对应 G | 依赖 | 可否现在开工 |
|---|---|---|---|---|---|
| **WP-0 接口冻结** | 1 人，Rust+Rattle 契约 | 冻结 `events.rt`、`state.rs` 新事件/槽位/`wb_set_flags`/`wb_*` 签名、`NUM_SLOTS` 扩到 96（只改契约文件） | 全部 | 无 | **立即**（半天；不冻结则 B/C/D/F 互相踩） |
| **WP-A 纯逻辑与文案基座** | Rattle `.rt`（1–2 人） | `json.rt`、`proto.rt`、`keymap.rt`、`input_filter.rt`、`cursor_step.rt`、`core.rt`（门禁/快照/force-lock）、`uuid.rt`、`classifier.rt`、`--self-test`；`texts.rt` 全量文案表（02 逐字） | G-01/02 状态机、G-13、G-15、G-23、G-24 逻辑、G-32、G-33、G-44 | WP-0（槽号） | **立即**（文案表可先用现有槽号，WP-0 落定后对齐） |
| **WP-B WinBridge UI 层** | Rust `winbridge`（1–2 人） | `panel.rs`/`ui.rs`/`icon.rs` 扩：免责声明视图、菜单 flags、底栏五态、托盘三态 + tooltip、图标锚定（`Shell_NotifyIconGetRect`）+ Esc/点外、剪贴板日志、打开日志文件、重启自身、App 图标 | G-01/02（视图）、G-03、G-04、G-05、G-06、G-15、G-16、G-17、G-39 | WP-0；文案槽由 WP-A 给 | **立即**（先做与状态机无关的视图/图标；`--mock-ready` 可验） |
| **WP-C 控制管道** | Rust `pipe.rs` + Rattle `cmd.rt`（1 人） | 命名管道服务端（SDDL/超时/3s）、`EV_CMD_REQUEST`/`wb_cmd_take/reply`、7 命令分发、`screenshot`/`synth_click`/`inspect_windows` 字段对齐 | G-31、G-32（管道名） | WP-0、WP-A `json.rt`；`inspect_windows` 依赖 WP-E 发现 | **立即**（传输层与 JSON 先做；PowerShell 客户端可先验 A53–A59 的结构） |
| **WP-D 输入中继 + VHID + 驱动** | Rust `hooks.rs`/`relay.rs`/`vhid.rs`/`driver.rs` + Rattle `driver_pkg.rt` + `scripts/*.ps1`（2 人，关键路径） | LL 钩子、快路径/队列/worker、看门狗、物理/Esc 复位、退出复位、Interception + VHF + Mock 后端、`wb_driver_probe/run`、§5 脚本修法与哈希 | G-07（行 2 重装）、G-08、G-10、G-11、G-12、G-22（管道侧由 C）、G-23~G-28、G-29/30 | WP-0；纯逻辑表来自 WP-A；**实机验收依赖用户同意装 Interception + UAC + 重启** | **立即**（Mock 后端 + `--self-test` 先打通；驱动安装脚本可先改好、静态审） |
| **WP-E 镜像（降级）** | Rust `mirror.rs` + Rattle `mirror_policy.rt` | EnumWindows/affinity/排除名单/计数/清除/`inspect_windows`、镜像窗骨架 + WinEventHook | G-18、G-19、G-20、G-21 | WP-0；`inspect_windows` 经 WP-C | 可在 C 传输层成型后开工（P2） |
| **WP-F Tester** | Rust 独立 exe `skyultra/src/tester/`（1 人） | 窗口、WDA 切换、靶区、输入框、日志/统计、分类器、截屏对比、管道客户端 + 回退、父进程守护、中/英文案 | G-22（Tester 侧）、G-34~G-37、G-40 | WP-C 的协议（可用桩先开工）；文案表来自 WP-A | **立即**（独立 exe + 回退路径可先跑） |
| **WP-G 规格/偏差登记** | 文档（0.5 人） | 把 §4 的 N/A、文案偏差、05 的 PR17 现状列更新为「Windows 等价/偏差」；README 平台说明 | G-18、G-38 等 | 裁决结论 | **立即** |
| **WP-H 构建/打包** | `skyultra/build.sh`、`tools/` | 三产物（`SkyUltra.exe`、`winbridge.dll`、`SkyUltraTester.exe`）、`dist/scripts/`+`dist/driver/`、哈希占位校验、版本号常量 | §5-A、G-39 | WP-A `driver_pkg.rt` 常量名 | **立即** |
| **WP-I 更新器** | Rust `net.rs` + Rattle `update.rt`（后置） | WinHTTP 下载、SHA-256、安装重启、UI 卡 | G-38 | 裁决 | 仅当不裁掉时 |

### 6.2 依赖关系与并行开工建议

```
                    ┌──────── WP-0 接口冻结（半天）────────┐
                    │                                      │
  WP-A 纯逻辑/文案 ──┤                                      ├── WP-B UI 层
  （立即）          │                                      ├── WP-C 控制管道 ── WP-E 镜像（后段）
                    │                                      ├── WP-F Tester（协议桩先做）
  WP-H 构建/打包 ───┤                                      └── WP-D 中继/VHID（Mock 先做）
  WP-G 偏差登记 ────┘                                             │
                                                                  ▼
                                        [需用户同意] 装 Interception + UAC + 重启 → 实机验收 A17/A18/A34/A35/A37/A38/A41/A43/A44
```

- **现在可并行（互不阻塞）**：WP-A、WP-G、WP-H；WP-B 的免责声明/菜单/底栏/图标/剪贴板（只用现有槽号）；WP-C 的管道传输 + JSON；WP-D 的 Mock 后端 + 钩子骨架 + 脚本改法；WP-F 的独立 exe + 回退路径。共 5–6 条并行线。
- **必须先做的两件事**：① WP-0 契约冻结（否则 `bridge.rt`/`state.rs`/`texts.rt`/`events.rt` 四个共享文件会冲突——建议这 4 个文件只由 WP-0 的同一人改，其它 WP 通过新增文件 + 追加行的方式提交）；② §5 的哈希值与 `dist/driver/Interception.zip` 离线包（否则 G-10 的实机验收跑不起来）。
- **关键路径（决定总工期）**：WP-D 实机部分（装 Interception 需要管理员 + 重启，且必须先确认风险 R1：Interception 注入事件是否带 `INJECTED` 标志——若不成立，A35/A49 的「洗成硬件事件」判据要换路线，见 G-22）。其余 WP 都可在不装驱动的情况下用 `--mock-ready`/Mock 后端完成开发与自测。
- **互斥文件/边界提醒**：`panel.rs`、`ui.rs` 只归 WP-B；`hooks.rs`/`relay.rs`/`vhid.rs`/`driver.rs` 只归 WP-D；`pipe.rs` 只归 WP-C；`mirror.rs` 只归 WP-E；`tester/` 只归 WP-F。Rattle 侧 `app.rt` 是事件分发总入口 → 建议由 WP-A 的负责人做「事件→模块调用」的路由壳，各 WP 只提供 `fn on_xxx(...)` 追加。

### 6.3 本方案已按用户既有授权方式定下的决策（不再向用户列选择题；如需推翻由 lead 改）

| 决策点（06 §6） | 本方案采用 | 依据 |
|---|---|---|
| Q1 镜像 | 选项 A/D：如实降级（发现+计数+透明，帧 N/A）+ Tester 如实显示 + 文档登记 | 06 §2.3；不违背零注入红线；G-18 |
| Q2 驱动后端 | 先 Interception（PR17 默认）+ Mock 后端并行开发；VHF 脚手架保留作后备（需 EV/WHQL，不做） | 06 §2.4/§5；G-22 风险 R1 实机验证后再定 |
| Q3 三项门槛 | 选项 C：逐字复刻 macOS 三项名称与文案，Windows 条件替代（行 1 = build 判定，行 2 = 钩子重装，行 3 = 驱动四态） | G-07/G-08 |
| Q4 更新器 | 建议裁掉（登记偏差）；本机 `skyultra/` Rattle 版若 lead 决定要做则按 G-38 的 WinHTTP 路线 | 06 Q4；Rattle std 无 TLS |
| 安装/卸载权限 | 直接走 UAC 提权 + 需要时重启（用户已把本机权限执行授权给助手；不由本方案再询问） | 项目记忆 #4 |
| 平台 N/A 项（§4） | 全部登记为 N/A + 替代，不在验收时算通过，也不静默跳过 | 05 §8 |

---

## 7. 未确认 / 未验证（不要当成结论）

1. 未构建/未运行 PR17（本机无 .NET SDK，任务也不要求）；`RunElevatedDriverScript` 必失败属**静态确认**（`SkyproPanelForm.cs:553-559` + `install_vhid.ps1:16,58-59`，本地副本行号），未实机点过。
2. `INTERCEPTION_ZIP_SHA256` 的**具体值**本次未取得（未下载 Interception.zip，也不应在本机联网取）；发布时必须由打包流程计算并填入——这是 G-10/WP-H 的**阻塞待办**。
3. Interception 注入事件在低级钩子中是否仍带 `INJECTED` 标志、Raw Input 看到的 `hDevice` 是什么：06 §2.1 已列为未验证，是 G-22/G-36 判据能否成立的前提（风险 R1）。
4. `Shell_NotifyIconGetRect` 对现有 `uID` 方式（非 GUID）托盘图标能否稳定返回 RECT、Windows 11 折叠进溢出面板时的行为：**未验证**；失败回退 `GetCursorPos`。
5. `WH_MOUSE_LL`/`WH_KEYBOARD_LL` 作为「面板可见期间临时钩子」的副作用（与主中继钩子的链顺序、重复安装时系统不重复调用同一钩子过程等）：**未验证**，需实机；若不可行，替代为面板显示时短暂 `SetForegroundWindow` 或依赖 `WM_KILLFOCUS`/`WM_ACTIVATE` 事件（改用可激活面板，登记与「不抢焦点」的偏差）。
6. `wb_restart_self` 的互斥量交接（释放 → `CreateProcessW` → 新实例重试等待）与 `--restarted` 参数：设计未实机验证。
7. Rattle `std::fs` 读 `driver/package.json`、`std::net` 之外的 TLS 缺失是文档/探针结论（rattle-cheatsheet §3.2/§3.4），本方案未在本机重跑；`std::sync::mpsc` 等未验证项不影响本方案。
8. `SetThreadPriority(TIME_CRITICAL)`/`SetThreadExecutionState`/`AvSetMmThreadCharacteristicsW` 的实际效果与 JavaScript 无关，属 06 之外未验证项（G-30）。
9. PR17 的 `TesterForm.cs` 只按 04 §4.6/02 F9 差异描述引用，未逐行读 452 行全文件；表中 Tester 行的 PR17 现状以 04/02 的记载为准。
10. `Skyultra/src/winbridge` 现有代码（`panel.rs` 290 行、`ui.rs` 608 行、`gfx.rs`、`icon.rs` 187 行）本次只读了 `lib.rs`/`state.rs`/`events.rt` 接口面，未逐行核对其内部是否已有可复用的免责声明/剪贴板等半成品；WP-B 开工前应先做一次文件级盘点。
11. 05 中 A12、A47、A53–A59 没有写「PR17 现状」，本表按 04/03 §9 的记述补齐；A22 的 PR17 现状引用 `SkyproPanelForm.cs:501` 起来自 05 原文，未逐行复核 `UpdateFooterLabels` 之外是否还有底栏五态的半成品文案。
12. macOS 原版 `sd_state.m` 的 force-lock 只 grep 过（内存原子态、不落盘），未逐行读 199-263；PR17 `ForceLockStateMachine.cs` 读了 17-60 行。

---

## 附：本文件对 04/05 的两处更正（供 lead 回写规格）

1. `04` §5#17 / §6#4 与 `05` A41 的「退出复位未确认/🟡❌」：经核对 `VhidBridgeServer.Stop()` 在 `VhidBridgeServer.cs:127-129` 无条件 `_backend.Reset()`，且 `CoreEngine.Stop` 会停嵌入式桥（04 §5#17 自述）→ PR17 正常退出路径**实际已复位**；未确认的只是 `ExitApp` 是否必然走到 `using` 析构（`ExitThread` 后 `Application.Run` 返回，`Program.cs` 外层 `using` 是否包住 `CoreEngine` 本次未读 `Program.cs:1-60`）。Rattle 版仍按 G-26 做显式复位。
2. `05` §7 是 13 个编号项（1–12 必补 + 第 13 项「更新器移植或明确裁掉」的裁决项），本文按 13 项全部映射（§2.1 索引）。
