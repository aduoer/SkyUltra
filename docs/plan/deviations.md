# SkyUltra 已知偏差登记（Windows 版 vs macOS 原版 / PR17 / 规格）

> 快照时间：2026-12-27 05:30（Asia/Shanghai，本机本地时间）。
> 用途：凡是 macOS 依赖 TCC / DriverKit / SkyLight / CGEventTap / LaunchDaemon 的地方，或按裁决不做 / 换等价流程的地方，都登记在这里，避免验收时被当成「静默通过」或「漏做」。
> 裁决来源：`docs/plan/gap-remediation.md` §4（N/A 与替代）与 §6.3（Q1–Q4 已定决策）；验收清单 `docs/spec/05-acceptance-checklist.md` §8（N/A 必须显式标注）。
> 条目现状见 `docs/plan/acceptance-status.md`。
> **R8（2026-12-27 08:50）**：D-09 由 lead 裁定为**已接受偏差**（不改 `winbridge/log.rs`）；A60 据此判 ✅（偏差 D-09）、acceptance-status O-7 关闭；A61 仍 🟡（日志权限/内容未逐项验）。

## 1. 已定偏差（按裁决）

| 编号 | 偏差 | 原版 / 规格行为 | Windows 版做法 | 依据（裁决） | 受影响验收 | 现状 |
|---|---|---|---|---|---|---|
| D-01 | 镜像「真实可见拷贝」降级 | macOS 用 SkyLight 抓 `sharingType=none` 窗口像素，画进不抢焦点的底层镜像窗（拖动隐藏、80ms 恢复） | 如实降级：只做「发现 + 计数 + 透明/清除」（`protectedWindows` / `mirrorWindows` / `frames` 仅计尝试）；镜像窗骨架留代码默认不创建；副标题走 0 窗口态文案；Tester「实测截屏对比」如实显示；不在验收时算通过。**不做**注入目标进程、**不做**内核抓帧（零注入红线）。原因：`WDA_EXCLUDEFROMCAPTURE` 由 win32kfull/DWM 在所有跨进程路径（`PrintWindow`/`WM_PRINT`/`BitBlt(GetWindowDC)`/`DwmRegisterThumbnail`/WGC）回黑（06 §2.3；PR17 `ICaptureSource.cs:58-64`） | gap §4 / §6.3 Q1（选项 A/D） | A29 判 N/A；A28–A33 只可验计数/清理子集 | 代码现状：`wb_mirror_set_excludes` / `wb_mirror_clear` 仍为桩 -1（WP-E 未交付），连「发现+计数」也没落地 |
| D-02 | TCC 授权流程 N/A | macOS：屏录 / 辅助功能未授权 → `去授权`（`tccutil reset` + 系统设置）、`PermissionDockController` 拖拽小窗、4 tick 探测自动重启、屏录就绪 Toast | Windows 无 TCC：`Graphics`/钩子不需要授权。等价流程（G-07 / G-09）：行 1 = OS build 判定（`wb_os_build` ≥ `MIN_OS_BUILD`；不足时行 1 信息卡）；行 2 = 真正重装低级输入钩子的 `去授权` 按钮（`wb_hooks_reinstall`）；行 3 = 驱动四态（G-08） | gap §4（A14/A15 行）/ G-09 / 06 §1#13、§2.1 | A14（N/A，改等价流程）、A15 | `wb_os_build` 探针实测 26300；行 2 按钮 → `EV_GATE_ROW2_ACTION` → `hooks_reinstall` 已在；**启动未主动 `wb_hooks_install`**（见 acceptance-status O-2） |
| D-03 | `重启生效 / Restart` 按钮 N/A | macOS 在「未授权屏录」时显示 `重启生效`，点击重启后授权生效 | Windows 行 1 失败 = 旧系统，重启不会改变 → 条件逻辑保留但正常环境永不出现；`重启 Skypro` 菜单项（G-17 `wb_restart_self`）单独保留 | gap §4 / G-09 / G-17 | A26 判 N/A | `wb_restart_self` 已接 `clip::restart_self`（先 `wb_release_mutex` 再 `CreateProcessW --restarted`）；未实跑 |
| D-04 | 更新器裁掉 | macOS：自动/手动检查更新、发现新版本弹窗、6 线程分片下载、SHA-256、安装并重启、GitHub 白名单、`自动检查更新` 开关（02 F13） | Windows 版**不含更新器**：`EV_MENU_CHECK_UPDATE` 只记日志 `updater cut in P2`；`compute_menu_flags` 中 check/has_update 位恒 false（相关菜单项禁用）；`AutoCheckUpdates` 偏好仍读写但无效果；无 `net.rs` / `update.rt`（Rattle std 无 TLS，若要做须 WinHTTP + bcrypt 路线） | gap §6.3 Q4（建议裁掉 + 登记偏差）/ G-38 | A63 判 N/A（不计通过） | 如 lead 推翻该裁决，按 G-38 的 WinHTTP 路线另立项 |
| D-05 | 驱动后端只用 Interception（VHF 后备不做） | macOS：DriverKit 系统扩展虚拟 HID（`sdVHIDSend*`） | 先 Interception v1.0.1（PR17 默认，签名内核过滤驱动）+ `--mock-ready` Mock 后端并行开发；`winbridge/vhid.rs` 的 `NativeVhf` 脚手架保留但**不做**（需 EV/WHQL 签名，不做）；驱动探针永远是就绪的唯一判据（脚本报成功但探测不到不算就绪） | gap §6.3 Q2 / 06 §2.4、§5 / G-22 | A16–A18、A34–A44 | `vhid.rs` 有 Mock / Interception / NativeVhf / None 四后端；本机 Interception v1.0.1 已装（环境状态，非代码） |
| D-06 | 首次安装驱动需重启才激活（文案偏差） | macOS：安装完成即可「已激活」；Toast 序列按 02 F5.3 | Windows 不可能在脚本返回时已激活：`code==0` 且探测 `InstalledNotActive` → Toast `安装完成，请重启 Windows 以激活驱动` + 第三行 `已安装 · 请重启 Windows 激活驱动` + `重启` 按钮；安装成功的判据仍取「新鲜探测 `VhidSub == Ready`」 | gap §5.2-B（G-08） | A16 / A17 | `app.rt:307-311` 已按分支实现 Toast；探测四态由 `core.rt::vhid_sub` 计算 |
| D-07 | LL 钩子链四类「无等价」（tap 顺序 / f42 隧道 / f87 设备学习 / 后台目标 PID 直通） | macOS：tap 头插尾插审计、f42 隧道、f87 设备 ID 学习、前台 PID 跟踪后台目标直通（F16） | N/A：`CallNextHookEx` 由系统链决定，无法枚举/重排；无外部可观察者故 f42 隧道不需要（`dwExtraInfo` 原样保留）；LL 钩子无设备 ID（Raw Input `hDevice` 只在 Tester 观测）；LL 钩子无目标 PID，无后台目标直通。替代：钩子被摘后定时 `wb_hooks_ready()` 自检 → 失败则 `wb_hooks_reinstall()`（复用 G-07 行 2） | gap §4 / G-29 | 只影响 F16 类细节，无独立 A 编号（并入 A34–A44 的判据解释） | 钩子在 `hooks.rs`；**自恢复定时自检未接**（`EV_TIMER_TICK` 空分支） |
| D-08 | `screenshot` 的 `wid`（按窗口号截图，含被遮挡）部分 N/A | macOS `screencapture -l<wid>` 有窗口级合成快照 | Windows `CopyFromScreen` 只能截屏幕区域；未设 WDA 的窗口：`GetWindowRect` + 屏幕区域 BitBlt 尽力；WDA 窗口：如实失败/黑并登记；`wid` 字段仍校验为数字（错误原文保留） | gap §4 / G-31 | A57 的 wid 子项 | 控制管道整体未交付（WP-C），`screenshot` 命令尚不可用 |
| D-09 | 日志位置 / 权限 / 首行摘要偏差 | macOS（02 F14 / 01 §5/§7）：日志目录 `0700`、文件 `0600`、UUID 隔离的目录与文件名、首行含版本 + 平台兼容摘要 + 三门禁状态 | 实际实现：`%LOCALAPPDATA%\Skypro\logs\skyultra.log`（`winbridge/log.rs`），每行 `[local-ts] 文本`，追加写；权限继承 `%LOCALAPPDATA%` 每用户 ACL（等价 0700/0600）；无 UUID 目录/文件名、无首行摘要。`uuid.rt` 的 `log_file_path`（UUID 路径）存在但未被 DLL 日志器采用；UUID 值仍生成并写入 `HKCU\Software\Skypro`（本机实有 `LogDirUUID` / `LogFileUUID` / `ControlPipeUUID` / `BridgePipeUUID` / `ControlPipePath`） | gap §4 G-32 的「权限依赖 %LOCALAPPDATA% 每用户 ACL（等价 0700/0600，登记）」；路径形态与首行未对齐；**R8 lead 裁决：接受** | A60（日志 UUID 路径子项 N/A，偏差已接受）、A61 | **已接受偏差（R8 lead 裁决）**：不改 `winbridge/log.rs`，不再派单；acceptance-status **O-7 关闭**；A60 据此判 ✅（可验子集=管道/桥 UUID 随机化已实测），A61 仍 🟡（权限/内容未逐项验） |
| D-10 | 安装期 LaunchDaemon UUID 随机化 N/A | macOS `install_vhid.sh` 安装期随机化 LaunchDaemon UUID 支持目录 / 守护日志 | Windows 无 LaunchDaemon；Interception 是全局服务、无 UUID 安装物。替代 = D-09 的 UUID 生成 + 安装 manifest 的 `preExistingInterception` / `archiveSha256` / `installDir` / `version` / `fileHashes`（卸载归属判断） | gap §4 / G-42 | 无 A 编号 | 脚本已写 manifest（WP-D） |
| D-11 | 应用头版本号 / 应用图标 / 后端名（G-39） | 面板头：macOS AppIcon 34×34、`Skypro`、`v<appVersion>`（原版 `v0.0.7`）；`BACKEND_NAME` 来自驱动探针 | `texts.rt:113` `APP_VERSION = "v0.1.0"`（单一常量，但值不是原版 `v0.0.7`）；`BACKEND_NAME = "Mock"` 硬编码；面板头 34×34 仍是占位 logo（WP-B 报告：`icon.rs` 保留 `logo_bgra()` 给面板头用，macOS AppIcon 内嵌未做）；托盘图标已改模板小飞机三态 | G-39（建议 `v0.0.7` 或发布号，一处修改） | A6 / A13 的图头与版本显示 | **待 lead 裁定**：版本号的发布口径（对齐原版 `v0.0.7` 还是用发布号）与是否内嵌 AppIcon；`texts.rt` / `icon.rs` / `panel.rs` 改动不在 WP-G/H 文件所有权内 |
| D-12 | `--auto` 启动旁路（R13b 新增，opt-in） | 原版 F1：免责声明是一次性门，没有任何启动参数可跳过 | 新增 `SkyUltra.exe --auto`：本次运行内视同「已同意」但**不写** `DisclaimerAcceptedVersion`（保留门的可重放性，下次正常启动仍显示）；门槛就绪即直接进入可用态。不传 `--auto` 时默认行为与原版一字不差 | R13a ux-plan §3.2 方案③；lead 2026-12-28 拍板批准 | 无对应 A 编号（默认模式下 F1 判定不受影响） | `app.rt::parse_args`（`--auto`）+ `run()` 启动段（运行时置位、不持久化）；README「最小用法」已写明用法 |

## 2. 文字 / 文案偏差（观察到的）

| 编号 | 位置 | 规格文案 | 现状 | 说明 |
|---|---|---|---|---|
| T-01 | 托盘 tooltip（`ui.rs` 日志 `tray: icon added … tip=Skypro`） | `Skypro（左键打开面板 · 右键菜单）` 或英文对应（A6 / G-03） | `Skypro` | 观察自本次 `--mock-ready` 日志；列为 O-5 待 WP-B 修 |
| T-02 | 驱动安装成功但未激活的 Toast | 02 F5.3 要求「安装完成，请重启…」序列 | `app.rt` 用 `安装完成，请重启 Windows 以激活驱动`（本地化表短句）+ `Installed. Restart Windows to activate the driver` | 逐字一致性未核对（属 D-06 派生的文案差异，需对照 02 F5.3 原文确认） |
| T-03 | macOS 独有的「检查更新」相关菜单项 | 02 F3 的菜单文案 | 保留菜单项但恒禁用（D-04）；无「发现新版本」「下载卡」UI 文案 | 随 D-04 一起生效 |

## 3. 非偏差的已知缺陷 / 阻塞（不是「按裁决不做」，是要修的）

详见 `docs/plan/acceptance-status.md`「已知阻塞 / 接线缺口」O-1…O-7，摘要：

- **O-1（阻塞 A17）**：`scripts/install_vhid.ps1` 对 `interception.dll` 强制 Authenticode = Valid，但官方 v1.0.1 包内 `x64\interception.dll` 与 `install-interception.exe` 实测 `NotSigned` → 一键安装必在 `verify-binaries` 阶段抛错。属 WP-D 的脚本文件，WP-H 未改。
- **O-2（接线缺口，`app.rt` / `ui.rs`）**：启动未 `wb_hooks_install` / `wb_relay_start`；`EV_TIMER_TICK` 空；`测试` 按钮不调 `tester_start`；`ToggleMirror`/`ToggleVhid` 被并到 `EV_PANEL_BTN_TEST`；首次运行不自动 `wb_panel_show`；`disclaimer_disabled` 硬编码 false；`MirrorEnabled` / `InputMode` / `AutoCheckUpdates` 无写入。
- **O-3（未交付模块）**：控制管道（WP-C）与镜像（WP-E）均为桩 -1；`handle_cmd_request` 固定回 `{"ok":true,"ready":false}`。
- **O-4~O-7**：见 `acceptance-status.md`。

## 4. 裁决出处速查

| 裁决点（06 §6） | 采用 | 依据 |
|---|---|---|
| Q1 镜像 | 选项 A/D：如实降级（发现+计数+透明，帧 N/A）+ Tester 如实显示 + 文档登记 | 06 §2.3；不违背零注入红线；G-18 |
| Q2 驱动后端 | 先 Interception（PR17 默认）+ Mock 后端并行开发；VHF 脚手架保留作后备（需 EV/WHQL，不做） | 06 §2.4/§5；G-22 风险 R1 实机验证后再定（R1 已由 `probes/vhid/out/STATUS.md` 探针证明：Interception 注入事件在 LL 钩子不带 INJECTED、Raw Input hDevice≠0） |
| Q3 三项门槛 | 选项 C：逐字复刻 macOS 三项名称与文案，Windows 条件替代（行 1 = build 判定，行 2 = 钩子重装，行 3 = 驱动四态） | G-07/G-08 |
| Q4 更新器 | 裁掉（登记偏差） | 06 Q4；Rattle std 无 TLS |
| 安装/卸载权限 | 直接走 UAC 提权 + 需要时重启（用户已授权） | 项目记忆 #4 |
| 平台 N/A 项（§4） | 全部登记为 N/A + 替代，不在验收时算通过，也不静默跳过 | 05 §8 |
