# R7 / WP-M · 验收冲刺：34 条 🟢 逐条走查成 ✅ + 🟡 可验项补齐

> 线程 R7（#31）。时间：2026-12-27 07:53–08:35（Asia/Shanghai，本机本地时间）。
> 项目根：`D:\Programming\Code\SkyUltra`。非 git 仓库：无分支 / commit / PR，改动即工作区文件。
> 环境：Windows 11 10.0.26300；物理 3840×2160 @150%（逻辑 2560×1440，`AppliedDPI=144`）；Interception v1.0.1 已装（`sc query keyboard/mouse` = RUNNING，本轮未动驱动）；未 UAC、未装/卸驱动、未重启。

---

## 1. 改了什么

| 文件 | 改动 |
|---|---|
| `skyultra/src/winbridge/ffi.rs` | 新增 `gdi32::GetDeviceCaps` 声明；新增常量 `SM_CXSCREEN=0` / `SM_CYSCREEN=1` / `DESKTOPHORZRES=118` / `DESKTOPVERTRES=117`（O-10 用）。 |
| `skyultra/src/winbridge/ui.rs` | **O-10 修复**：`panel_anchor()` 把 `Shell_NotifyIconGetRect` 返回的**物理像素**图标矩形中心经 `physical_to_logical()`（`GetSystemMetrics(SM_CXSCREEN/CYSCREEN)` ÷ `GetDeviceCaps(DESKTOPHORZRES/VERTRES)`，四舍五入）换算为 DPI-unaware 进程的逻辑坐标后再交给 `anchored_frame`；新增纯函数 `scale_physical_point` + 单测 `anchor_tests::tray_anchor_physical_to_logical_at_150_percent`。 |
| `skyultra/src/tester/ffi.rs` | 新增常量 `SM_CXSCREEN` / `SM_CYSCREEN` / `DESKTOPHORZRES` / `DESKTOPVERTRES`（O-11 用；`GetDC/ReleaseDC/GetDeviceCaps/GetSystemMetrics` 原本已有）。 |
| `skyultra/src/tester/capture.rs` | **O-11 修复**：`WH_MOUSE_LL` 回调里的 `info.pt` 是物理像素而 Tester 窗口是 DPI-unaware，`ScreenToClient` 按逻辑坐标 → 先 `physical_to_logical()`（`hook_scale()` OnceLock 缓存比例）再入队；`HookEvent.x/y` 自此为逻辑屏幕坐标。新增单测 `hook_point_physical_to_logical_at_150_percent`。 |
| `skyultra/src/texts.rt` | **O-12 修复**：`SLOT_ROW3_ACTION_RESTART` 文案「重启 Windows / Restart Windows」→「重启 / Restart」（72×28 px 按钮装不下原文，原被截成「重启 Window…」；副标题仍为「已安装 · 请重启 Windows 激活驱动」）。 |
| `skyultra/verify/wpM_*`（新，48 个） | 本轮全部证据：截图 28 张（`wpM_01..28_*.png`）、日志/探针/夹具输出（`wpM_A3_disclaimer_quit.log`、`wpM_r7_session.log`（本轮 app 日志整段 1213 行）、`wpM_tester_events_session.log`、`wpM_tester_five_classes.log`、`wpM_A36_*`、`wpM_A41_observer_vhid_reset.txt`、`wpM_A42_harness.txt`、`wpM_A44_*`、`wpM_A28/A33_inspect_windows*.json`、`wpM_A53_*`、`wpM_A60_uuid_fresh_install.txt`、`wpM_final_control_pipe_46.txt` 等）。 |
| `docs/plan/acceptance-status.md` | 头部加 R7 更新行；46 行逐条改判/补 R7 证据（34 🟢 + 8 🟡 + 4 ❓ 相关行）；汇总表与机械统计按状态列重算（✅50 · 🟢0 · 🟡7 · ❓3 · ⚪0 · ⛔3 = 63）；已知问题表新增 O-10 / O-11 / O-12（均已修）。 |
| `docs/plan/round2/wpM-acceptance-pass-report.md`（本文件，新） | 本报告。 |

**未改**：`docs/spec`、`docs/plan/round1`、`skyultra/scripts/*.ps1`、`skyultra/src/**/*.rt` 除 `texts.rt` 一行、`skyultra/src/winbridge/{vhid,hooks,relay,mirror,pipe,panel,lib}.rs`、`skyultra/src/tester/{window,layout,synth,...}.rs`、`skyultra/dist/driver/*`、`skyultra/build.sh` / `tools/*`。

---

## 2. 改判汇总

机械统计（脚本按状态列重数）：**✅ 50 · 🟢 0 · 🟡 7 · ❓ 3 · ⚪ 0 · ⛔ 3 = 63**（原 14·34·8·4·0·3）。

| 变化 | 条目 |
|---|---|
| 🟢 → ✅（32） | A3 A6 A10 A11 A12 A13 A14 A16 A22 A23 A24 A25 A27 A28 A32 A33 A34 A41 A42 A46 A47 A50 A51 A52 A53 A54 A55 A56 A57 A58 A59 A62 |
| 🟡 → ✅（4） | A35 A36 A44 A49 |
| 🟢 → 🟡（2） | A18（文案与 02:173 不符 + 英文对话框截断 + 真实卸载未跑）、A60（管道/桥 UUID 已验，但日志路径未 UUID 化，D-09） |
| ❓ → 🟡（1） | A48（镜像关分支符合期望；镜像开因 D-01 无可见镜像帧、截图仍隐身而提示称应可见） |
| 仍 🟡 | A17（UAC 不做）、A39（非真鼠标）、A43（多屏缺）、A61（D-09） |
| 仍 ❓ | A30 A31 A40（物理 Esc 无法自动化） |
| ✅ 未改 | 原 14 条（A1 A2 A4 A5 A7 A8 A9 A15 A19 A20 A21 A37 A38 A45）未重验、判定不变 |

---

## 3. 逐条走查（命令 → 结果 → 证据）

> 会话环境：真实 Interception 后端；测试注册表键 `Software\SkyUltraWpM`（`InputMode=off` 预置直到需要 vhid；另用 `SkyUltraWpMGate` / `SkyUltraWpMNA` 两个临时键做门禁/未激活会话；结束全删）。运行环境变量 `SKYULTRA_PANEL_NOACTIVATE=1`、`SKYULTRA_MENU_PROBE_FILE=<tmp>\menu.txt`。面板交互一律 `tools/slice_probe.ps1`（`PostMessage`），合成输入只对自建 topmost 靶窗（键盘/鼠标夹具）或 Tester 自身靶区。

### 3.1 安装/托盘/面板（A3 A6 A10 A11 A12 A13 A14 A16 A22）

| 条 | 操作（命令） | 结果 | 证据 |
|---|---|---|---|
| A3 | 全新键首启 → `slice_probe.ps1 panel-click 263 372`（免责声明卡「退出」） | `panel: disclaimer quit` → `quit requested` → `wb_pipe_stop` → `wb_tester_stop: no tester running` → `vhid-bridge reset before exit`×2 → `panel: hidden reason=quit` → `tray: icon removed` → `wb_shutdown: done` → `skyultra: exit`；`Get-Process SkyUltra*` 空；日志文件保留（195.9 KB） | `verify/wpM_A3_disclaimer_quit.log` |
| A6 | 门禁/无驱动会话 `status`/日志看托盘三态 tip | 门禁 `tray: icon state active=0 tip=Skypro（左键打开面板 · 右键菜单）`；双开 `active=2 tip=…全部保护中…`；单开 `active=1 tip=…部分保护中…`（英文 restart 后 `active=1 tip=Skypro Partially Active (…)`）。16×16 实际像素仍未截（本机托盘由 Atrium dock 承载、图标在溢出区，Shell 返回溢出按钮矩形 2137,2065–2207,2135 物理；位图三态由 WP-B 探针目视） | `verify/wpM_r7_session.log`、`wpM_13…png` |
| A10 | `tray-left` ×3 + 量图标矩形（`Shell_NotifyIconGetRect` 同 API 探针）+ 屏幕截图 | 首测发现 **O-10**：面板 `frame=(1986,1153)` 而图标逻辑中心 (1448,1400) → 偏右 ≈807 px。修后 `frame=(1262,1153,372,277)`，中心 x=1448 = 图标中心；再点 `panel: hidden reason=toggle`、再点重新显示；`wpM_07` 可见面板悬在托盘区上方 | `verify/wpM_07_panel_anchor_tray.png`、`wpM_r7_session.log` |
| A11 | `tray-right`（菜单探针 cmd=0）×3 态；cmd=2 总控 ×2；Tester 运行中/复审免责声明中再探 | flags：门禁 `0x40`、就绪全关 `0x61`、全开 `0x63`（部分开 `0x61`+「全部开启保护」标签）；总控 → `toggle-all mirror=0 vhid=0`，status `mirror:0 mode:"off"`，托盘 `active=0`；再点 → `mirror=1 vhid=1` `mode:"vhid"` `active=2`；Tester 运行中 `0xE1`（`1<<7` TOOLS_BUSY → 工具项置灰）；复审免责声明中 `0x71`（`1<<4` 免责声明禁用位）；探针恒列 14 项（toggle/check_update/open/refresh/copy_logs/open_log_file/disclaimer/uninstall/restart/auto_update/101-103/quit）；文案 `texts.rt::push_menu_items` 对齐 02 F7 | `verify/wpM_r7_session.log`、`src/texts.rt`、`src/core.rt:545-556`、`src/winbridge/state.rs:171-178` |
| A12 | `slice_probe.ps1 esc` ×3、`deactivate`（`WM_ACTIVATE WA_INACTIVE`）×3，每次 `tray-left` 复开；点外：Tester 模拟点击落点在面板外 | 全部 `panel: hidden reason=esc` / `reason=deactivate` 并重新 `panel: shown`；点外 → `panel: hidden reason=click_outside`；期间 `status` 正常（A53 46/46 同会话跑过） | `verify/wpM_r7_session.log` |
| A13 | 无驱动会话（临时 dist 去掉 `driver/interception.dll`）→ `tray-left` → `slice_probe.ps1 shot`；点 (294,90)；管道 `mode vhid` / `mirror true/false` | 门禁卡 372×359：三行标题 + 前两行绿点「已就绪」+ 第 3 行「未检测到驱动 · 可一键安装」+ 蓝钮「一键安装」+ 底部零注入注记 + 底栏「等待授权」+ 胶囊「未就绪」；点开关坐标无事件；`mode vhid` → `prerequisites not ready (Capture API, Input Hooks, and Kernel Virtual HID required)`，`mirror true` 同错，`mirror false` ok | `verify/wpM_25_A13_gate_missing_driver.png`、`wpM_r7_session.log` |
| A14 | 同上截图 + 启动日志 | 第 1 行「屏幕录制 · 已就绪」绿点；`started … capture=1 hooks=1 vhid=0`（`RtlGetVersion` 26300 ≥ MIN_OS_BUILD）；`status.compat:"Windows 11 10.0.26300 (wdaExclude=0x1, crossProcWdaBlocked=1, noHook=1)"`；「重启生效」按 D-03 不出现 | `wpM_25…png`、`wpM_r7_session.log` |
| A16 | 三态实机：真实驱动（就绪，R5）＋ 缺 dll（未装）＋ 桩 `interception.dll`（`create_context→NULL`，已安装未激活）；第四态由 `core` 自测 | ① 就绪：`probe … installed=1 active=1 connected=1 kbdReady=1 pointingReady=1`，status 五字段全 1（R5 `wpK_02`）；② 未装：`probe … installed=0 … detail=interception.dll not found`，`wpM_25`；③ 未激活：`probe backend=none installed=1 active=0 detail=Interception kernel driver not active (install signed driver and reboot)` → 行文案「已安装 · 请重启 Windows 激活驱动」+ 按钮（`wpM_26/28`）；发现并修 **O-12**（按钮截断）；④ 版本不匹配：`ProbeInfo.version_mismatch` 恒 0 造不出，`core` 自测 `vhid_info_from_probe` mismatch 用例 + `texts.rt` push_row3_mismatch 文本覆盖 | `wpM_25/26/28…png`、`wpM_r7_session.log`、`verify/wpM_13…` |
| A22 | 逐态切面板拍 `shot`（镜像/vhid 开关点击 + 门禁会话 + 免责声明首屏/复审） | 双开「运行正常」（`wpM_03`）、仅 HID「仅虚拟 HID」（`wpM_04`）、双关「已暂停」（`wpM_05`）、仅镜像「仅镜像」（`wpM_06`/`wpM_02`）、门禁「等待授权」（`wpM_25`）、免责声明/复审「MIT 开源 · 100% 本地运行」（`wpM_01`/`wpM_27`）；英文态 Running/HID Only（`wpM_09/13`） | `verify/wpM_01..06/09/13/25/27*.png` |

### 3.2 底栏按钮 / 语言 / 偏好（A23 A24 A25 A27 A62）

| 条 | 操作 | 结果 | 证据 |
|---|---|---|---|
| A23 | 点「测试」(178,248)；点「⋯」(340,248) | `panel: click test` → `wb_tester_start: launched pid=…` → `skyultra: tester started`，按钮变红「关闭测试」（`wpM_16`）；再点 → `tester exited code=0`；`⋯` → `panel: click more (340,248)` + `panel: overflow menu flags=0x… (probe)` 探针列出 test_panel/copy_logs/refresh/disclaimer/copy_pipe/log_folder/check_update/auto_update/restart/uninstall/quit + lang_auto/zh/en；忙碌态 `0xE1`、复审中 `0x10` 位；文案 `texts.rt::push_menu_items` | `verify/wpM_16_panel_testing_running.png`、`wpM_r7_session.log` |
| A24 | 点「复制运行日志」(277,248) → `Get-Clipboard -Raw` 与日志末 64 KB 比对 | `wb_copy_logs_tail: ok chars=64561 bytes=129124` + `skyultra: copy logs tail rc=0`；剪贴板与按 `clip.rs` 规则算出的期望（末 64 KB、丢首半行、trim）逐字符相等（64561/64561 `equal True`）；Toast 窗口抓图（英文界面「Logs copied to clipboard」） | `verify/wpM_14_toast_logs_copied_zh.png`；比对脚本输出在本报告 §4 |
| A25 | 菜单探针 cmd=8 → `tray-right` → `Get-Process notepad` | `wb_open_log_file: opened C:\Users\<user>\AppData\Local\Skypro\logs\skyultra.log`、`open log file rc=0`；notepad 窗口 `skyultra.log - Notepad`（PID 16500）随后被关闭 | `verify/wpM_r7_session.log` |
| A27 | 菜单探针 103 → English、102 → 中文，`shot`；设 en 后重启；Toast 语言 | `skyultra: language setting=2 lang=1` / `setting=1 lang=0`；`wpM_09`（Window Mirror / Kernel Virtual HID / Ready / Copy Logs / Test / Mirror Only / ON/OFF）与 `wpM_10` 中文；重启 `started lang=1 setting=2`、托盘 tip 英文；AutoCheckUpdates 关的 Toast 为英文「Auto-check updates disabled」（`wpM_11`）；`LanguageSetting=en` 持久化（A62） | `verify/wpM_09/10/11/13*.png`、`wpM_r7_session.log` |
| A62 | 面板关镜像、开 vhid，菜单 103(英语)+12(关自动更新)，退出重启 | 写后注册表 `MirrorEnabled=0 InputMode=vhid AutoCheckUpdates=0 LanguageSetting=en DisclaimerAcceptedVersion=1`；重启 `prefs … accepted=1 mirror=0 auto_update=0 mode=1 lang_setting=2`、`started lang=1 setting=2`、`tray: icon state active=1 tip=Skypro Partially Active (…)`；重启后截图与注册表一致（Window Mirror Paused / Kernel Virtual HID ON / 底栏 HID Only）；全新键默认 `accepted=0 mirror=1 auto_update=1 mode=vhid`；多轮重启一致 | `verify/wpM_12_A62_before…png`、`wpM_13_A62_after…png`、`wpM_r7_session.log` |

### 3.3 镜像与排除（A28 A32 A33）

| 条 | 操作 | 结果 | 证据 |
|---|---|---|---|
| A28 | 自建 `SkyM WDA Probe Window`（`SetWindowDisplayAffinity(0x11)` 回读 0x11），镜像开 | `mirror: tracking hwnd=0x120035c owner=SkyM WDA Probe Window affinity=0x11 bounds=71,180 578x379` → `mirror: KernelBlockedBlank …` → `mirror: stats protected=1 mirrored=0 frames=…`；`status.protectedWindows:1 mirrorWindows:0`；`inspect_windows` 该窗 `affinity:0x11 protected:1` | `verify/wpM_A28_inspect_windows.json`、`wpM_r7_session.log` |
| A32 | 管道 `mirror:false`（WDA 窗在场）→ 再 `true` | `mirror: clear requested` → 50 ms 内 `mirror: removed mirror for target=0x120035c` → `mirror: stats protected=0 mirrored=0`；再开 → 重新 `tracking`；未就绪会话 `publish` 亦 `mirror: clear requested` | `wpM_r7_session.log` |
| A33 | Tester（`affinity=0x11`）运行中查 `inspect_windows` / `status` / mirror 日志 | Tester 窗 `protected:0`（`SkyUltraTester.exe` 在 `EXCLUDED_PROCS`）；`status.protectedWindows:0`；无 Tester tracking 行；SkyUltra 自身 panel/bridge 不在列表；explorer/Program Manager 0/不在列 | `verify/wpM_A33_inspect_windows_with_tester.json`、`wpM_r7_session.log` |

### 3.4 输入中继（A34 A35 A36 A41 A42 A44 A49）

| 条 | 操作 | 结果 | 证据 |
|---|---|---|---|
| A34 | Tester 实机，`mode=off`，点「模拟软件点击」(629,64) | Tester 日志/UI 红色 `🚨合成/告警`（MouseMove/LeftDown/LeftUp `@点击靶区 win(460,258) scr(1280,599) | 来源=合成注入:INJECTED | f41=1 f87=0x0 f45=0 f42=0`）、横幅「🚨合成/告警 LeftUp」、统计 总:3 合成:3、pad 红点 #1；`status.mode=="off"`；管道 `synth_click` 先被尝试（回 `synthetic input disabled (SendInput not used in this build)`）后本地回退 | `verify/wpM_19_tester_mode_off_synthetic.png`、`wpM_tester_events_session.log` |
| A35 | 同会话 `mode=vhid` 再点；另 `VhidProbe --mode=interception --mark=0` 的**未打标非注入** stroke 作「物理等价」对照 | 中继出 `✅硬件/放行`（MouseMove/LeftDown `win(461,258) scr(1281,599) | 来源=硬件HID | f41=0 f87=0x1004e f45=1 f42=0x52594b53`）、绿点 #2、`counts.vhidRelay 0→3`；注入→中继 LeftDown 时延 34.965→34.966 ms ≈1 ms；未打标 stroke → `✅硬件/放行 f41=0 f87=0x1004e f42=0`（不误判为合成）；揭示两个坐标/设备跟踪细节（R7 修了 O-11；raw hDevice=0 会清零 last_device 导致中继 up 偶发 f87=0 → 见 §5 遗留） | `wpM_20_tester_mode_vhid_hw_pass.png`、`wpM_tester_five_classes.log` |
| A36 | 键盘夹具（自建 topmost Form 前景）+ 旁观 `VhidProbe --mode=passive` | ① Ctrl+Shift+Alt+C → 目标窗收 VK 0x11/0x10/0x12/0x43 down+up（8 条），旁观 8 条中继 `NONE extra=0x52594B53`；② `KEYEVENTF_UNICODE`「你好😀A」→ 目标窗 WM_CHAR 0x4F60/0x597D/0xD83D/0xDE00/0x41；旁观 10 条注入 VK_PACKET(0xE7)、0 条中继；`counts.unicodePassthrough 0→10`（其它场景不增）；③ VK_VOLUME_MUTE(E0)×2 → 直通未中继未计数；④ 字母/LSHIFT 修饰位见 R5/R6 | `verify/wpM_A36_{target,observer}_{combo,unicode,media}.*` |
| A41 | `mode=vhid` 注入 LSHIFT down（只下不上）→ 0.86 s 内托盘菜单退出 | observer：`HOOK-KEY 0x0100 vk=0xA0 NONE extra=0x52594B53`（RAW hDevice=0x10045）→ 866 ms 后 `HOOK-KEY 0x0101 vk=0xA0 flags=NONE extra=0x52594B53`（RAW keyup）；app 日志 `vhid-bridge reset before exit`×2、无 watchdog 行；退出后无残留进程 | `verify/wpM_A41_observer_vhid_reset.txt`、`wpM_r7_session.log` |
| A42 | 桩 `interception.dll`（`installed=1 active=0`）会话、`InputMode=vhid` 预置 → `status`；对 topmost 自建靶窗 `SendInput` 左键 | `mode:"vhid"` 但 `prerequisitesReady:0`、`vhid{driverActivated:1,driverConnected:0,kbdReady:0,pointingReady:0}`；面板门禁、`mirror: clear requested`；靶窗 42 ms 收 WM_LBUTTONDOWN、2647 ms 收 WM_LBUTTONUP（直通未吞），`counts.vhidRelay` 0 | `verify/wpM_A42_harness.txt`、`wpM_r7_session.log` |
| A44 | 键盘夹具 hold 32 个不同键（0-9 + A-V）down→up | 旁观 32 条中继 KEYDOWN + 32 条 KEYUP（32 个不同 VK、均 `NONE extra=0x52594B53`）、RAW 64 条 `hDevice=0x10045`；目标窗 32 WM_KEYDOWN + 32 WM_KEYUP；`counts.vhidRelay 0→64`；修饰键组合见 A36 | `verify/wpM_A44_observer_many32.txt`、`wpM_A44_target_window_many32.log` |
| A49 | Tester「模拟软件点击」off/vhid 两次对照 | 见 A34/A35：off→🚨合成（f41=1）；vhid→✅硬件/放行（中继）；两次均命中靶区（统计累加、pad 红 #1/绿 #2、pad summary「LeftDown (1,0) | ✅硬件/放行 | 来源=硬件HID」）；先试管道 synth_click（本构建按约束禁用）再本地回退 | `wpM_19/20`、`wpM_tester_events_session.log` |

### 3.5 内置测试面板（A46 A47 A48 A50 A51 A52）

| 条 | 操作 | 结果 | 证据 |
|---|---|---|---|
| A46 | 面板点「测试」启动 Tester；`GetWindowDisplayAffinity`；外部进程 `PrintWindow` | `affinity=0x11`，标题「SkyproTester [防截屏开启 · sharingType=none]」；PrintWindow 936×819 仅 4538 B 空白（同法面板窗正常出图） | `verify/wpM_17_tester_wda_printwindow_blank.png` |
| A47 | PostMessage 点 Tester「切换防截屏」(338,64)，再点回 | `affinity 0x11→0x0`、标题「[允许截屏 · sharingType=readOnly]」、PrintWindow 出完整 UI（936×819，73 KB）；再点回 `0x11` | `verify/wpM_18_tester_capture_allowed.png` |
| A48 | Tester 保持默认防截屏，点「实测截屏对比」(475,64)（镜像开/关各一次） | 镜像开：`screenshot` 经 Skypro 出 936×819 PNG，但图内是该区域背后的背景窗口（Tester 被 WDA 隐藏），提示却称「应完整可见」；镜像关：同样隐身 + 提示「应已隐身」（符合期望）。D-01 导致开分支不成立 → 🟡 | `verify/wpM_22_A48_mirror_on_skypro_shot.png`、`wpM_23_A48_mirror_off_skypro_shot.png` |
| A50 | Tester 五类场景 + 复制/清空/输入变更/发送 | 行字段齐全；五类实机触发：✅硬件、🚨合成、⚠️异常/无f87、⚠️带f42标记（`--mark=1234`）、常规/中性（非主检事件 + AX 行）；统计累加正确；「清空日志」→ 文件 0 B、「清空输入」清空、「复制日志」→ 剪贴板 = UI 日志（与文件末 20 行一致） | `verify/wpM_tester_five_classes.log`、`wpM_tester_events_session.log`、`wpM_19/20/21*.png` |
| A51 | (1) Tester 运行中托盘退出主程序；(2) `Stop-Process` 杀 Tester；(3) 再点「测试」 | (1) `wb_tester: exited pid=4548 exit_code=0` → `wb_tester_stop: stopped` → `shutdown tester_stop=0`，无残留；(2) `exit_code=4294967295` → `skyultra: tester exited code=-1` → 按钮回蓝「测试」；(3) 重新拉起 | `verify/wpM_24_A51_tester_killed_button_reverted.png`、`wpM_r7_session.log` |
| A52 | 直接启动 `dist\SkyUltraTester.exe`（无主程序）→ 点模拟点击/截屏对比 → 关闭 | 窗口出现（affinity 0x11）；模拟点击日志 `pipe not available (error 2)` + 本地 SendInput 回退 + 🚨事件；截屏对比本地回退完成「实测截屏完成 936×819 …」；优雅关闭 | `verify/wpM_tester_events_session.log` 尾 |

### 3.6 控制 API / UUID（A53–A59 A60）

| 条 | 操作 | 结果 | 证据 |
|---|---|---|---|
| A53 | `python -I tools/control_pipe_test.py --reg-key Software\SkyUltraWpM`（最终构建再跑一次）+ 手动 `status` 对照面板截图 | 两次均 **RESULT: 46 passed, 0 failed**；status 字段齐全（`socket/pipe=\\.\pipe\skypro-<uuid>`、`prerequisitesReady:1`、`mirror:1`、`mirrorWindows:0`、`protectedWindows:0`、`frames`、`tapReady:1`、`tapLevel:"ll-hook-rt"`、`mode:"off"`、`scope:"global"`、`counts{…}`、`vhid{…backend:"v1.0.1"}`、`compat:"Windows 11 10.0.26300…"`）；与同刻面板截图（`wpM_08`：镜像 ON/已暂停、胶囊已就绪、底栏「仅镜像」、统计 0/0/0）一致 | `verify/wpM_A53_control_pipe_46.txt`、`wpM_final_control_pipe_46.txt`、`wpM_A53_status_snapshot.txt`、`wpM_08…png` |
| A54 | 46 项 mode 组 + 门禁态 `mode vhid` | 全 PASS（含 `invalid mode (use off\|vhid)`、`missing mode (off\|vhid)`、别名 on/mode2/mode2a）；门禁态回 `prerequisites not ready (…)`；`mode` 与面板开关同一状态 | 同上、`wpM_r7_session.log` |
| A55 | 46 项 mirror 组 + 门禁态 `mirror true/false` | 全 PASS；门禁 true 拒、false 成功；关镜像 → `mirror: clear requested` | 同上 |
| A56 | 46 项 vhid_status / inspect_windows + 实拍（WDA 窗、Tester 窗） | PASS；`wpM_A28_inspect_windows.json`（7 窗：WDA 窗 affinity 0x11 protected 1，其余 0，自身窗不入列）；`wpM_A33_…json`（Tester 窗 affinity 0x11 protected 0） | 见 §3.3 |
| A57 | 46 项 screenshot 组 + 真实调用 | 全 PASS（PNG 签名、路径校验、`..`/目录外拒绝、零尺寸拒绝）；Tester 实测截屏 → `skyultra: screenshot path=…\shot-….png rect=812,310,936,819 bytes=2300814` | `wpM_A53_control_pipe_46.txt`、`wpM_r7_session.log` |
| A58 | 46 项 synth_click 组 | 全 PASS：合法 → `synthetic input disabled (SendInput not used in this build)`；`missing numeric x/y`；`invalid or out-of-range x/y` | 同上 |
| A59 | 46 项 protocol 组（非法 JSON/空行/非对象/缺 cmd/非字符串 cmd/未知 cmd/并发两客户端）+ 管道启动日志 | 全 PASS；两并发均 ok；`wb_pipe_start: listening … user_sid=S-1-5-21-…-1001`。**另一账户连接未实测**（本机单用户；SDDL 限当前用户 + PIPE_REJECT_REMOTE_CLIENTS 见 `pipe.rs`） | 同上 |
| A60 | 备份/删除 `HKCU\Software\Skypro` 的 4 个 UUID 值 → 全新启动两次读 `status`/注册表 → 恢复原值 | 安装#1：`ControlPipeUUID=f0cb796b-9c20-45a9-97d3-7b8f87dc62d3`、`BridgePipeUUID=41552904-b08e-4064-906c-f6b4a733345f`；安装#2：`6ef0f6d8-9e91-43d4-83eb-59005a517a49` / `e1ccc456-6037-497d-9947-a54b9e9ec0c6` → 两次不同、`status.socket` 与 `ControlPipeUUID` 一致、桥接管道名含 `BridgePipeUUID`；但 `LogDirUUID/LogFileUUID` 未生成（空）、日志仍固定 `%LOCALAPPDATA%\Skypro\logs\skyultra.log`（D-09，O-7）→ 日志路径 UUID 化不成立 → 🟡。测后原值已恢复并核对 | `verify/wpM_A60_uuid_fresh_install.txt` |

### 3.7 A18（🟢 → 🟡）

- 菜单项 10 → `panel: shown` + `panel: uninstall confirm dialog opened`；截图 `verify/wpM_15_A18_uninstall_confirm.png`（372×277，灰色蒙层 + 白卡 300×150 + 取消/红色确认钮）。
- 点「取消」(115,183) → `panel: dlg cancel` + `skyultra: dialog canceled`；Esc 同样取消且面板不关；无 driver-run、无 force-lock。
- 缺口（写在状态表）：① 正文是一段简写，不是 02:173 的「三条要点 + 末句」；② 英文标题被 `DT_END_ELLIPSIS` 截成「Uninstall Skypro Kernel Driver Compone…」，正文 4 行超出 46 px 文本区被硬裁（见截图）；③ 真实卸载/UAC/force-lock 按约束未跑。

---

## 4. 关键原始输出摘录

- control_pipe（首轮）：`RESULT: 46 passed, 0 failed`（`verify/wpM_A53_control_pipe_46.txt`）；终态 `mode:"off" mirror:0`。
- 剪贴板 vs 日志尾：log 235592 B → 期望 64561 chars；剪贴板 64561 chars；`equal True`（按 `wb_copy_logs_tail` 的 64 KB 尾窗 + 丢首半行 + trim 复算）。
- A44：`relayed_none_tag 64 (down 32 / up 32)`、`distinct relayed down vks: 32`、`raw keyboard packets 64 with hDevice=0x10045 tag: 64`、目标窗 32 WM_KEYDOWN / 32 WM_KEYUP、`counts.vhidRelay 0→64`。
- A36 unicode：`counts.unicodePassthrough 0→10`；旁观 10 条 `vk=0xE7` 全为 `LLKHF_INJECTED`、0 条 `extra=0x52594B53`。
- A35：Tester 日志注入 LeftDown `08:08:34.965` → 中继 `✅硬件/放行 LeftDown 08:08:34.966`（1 ms）。
- A42：harness `[42ms] TARGET-WND msg=0x0201`、`[2647ms] msg=0x0202`；`vhidRelay 0`。
- A41：observer `[1512.6ms] 0x0100 vk=0xA0 NONE extra=0x52594B53` → `[2378.8ms] 0x0101 vk=0xA0 NONE extra=0x52594B53`；app `08:17:20.185 vhid-bridge reset before exit`×2。

---

## 5. 回归（最终构建，改完 O-10/O-11/O-12 之后）

| 检查 | 结果 |
|---|---|
| `cd skyultra && ./build.sh` | exit 0：`winbridge.dll` / `SkyUltra.exe`（rattle 重建）/ `SkyUltraTester.exe` 重建 → `dist/scripts` → `make_driver_manifest` → `extract_interception_dll: up to date` → `verify_dist: OK (19 checks)` |
| `./dist/SkyUltra.exe --self-test` | **PASS 128/128** |
| `./dist/SkyUltraTester.exe --self-test` | rc=0，41 行 `CHECK …=PASS`，0 FAIL |
| `rustc --edition 2021 --test src/winbridge/lib.rs` → 运行 | **59 passed; 0 failed**（原 58 + `ui.rs::anchor_tests` O-10 单测） |
| `bash src/tester/build.sh test` | **87 passed; 0 failed**（原 86 + `capture.rs::hook_point_physical_to_logical_at_150_percent`） |
| `python -I tools/control_pipe_test.py --reg-key 'Software\SkyUltraWpM'`（最终构建，真实后端） | **RESULT: 46 passed, 0 failed**（`verify/wpM_final_control_pipe_46.txt`） |

（另外 46/46 在 O-10 修改后的第一版构建跑过一次 `wpM_A53_control_pipe_46.txt`。）

---

## 6. 发现的缺陷

| 编号 | 缺陷 | 状态 |
|---|---|---|
| O-10 | 面板托盘锚点 DPI 换算错误（物理 vs 逻辑 → 偏 ≈807 px） | **已修**（`ui.rs::physical_to_logical` + 单测），实测 `frame=(1262,1153)` 居中对齐图标 |
| O-11 | Tester 钩子坐标未做 DPI 换算（win point 记成 (1100,558)，靶区判定/计数/目标名错） | **已修**（`tester/capture.rs::physical_to_logical` + 单测），修后 `@点击靶区 win(460,258)`、pad 标记/统计恢复 |
| O-12 | 未激活态按钮文案「重启 Windows」在 72 px 钮内被截断 | **已修**（`texts.rt` →「重启 / Restart」；副标题保留原文） |

**观察到但未改（小、属 Tester 设备跟踪）**：Tester 的 `capture::handle_raw_input` 把每次 Raw Input 的 `hDevice` 无条件写入 `LAST_*_DEV`；注入输入（`hDevice=0`）与虚拟设备事件交错时会瞬间把设备号清 0，导致个别中继事件被判「系统事件(f41=0,f87=0)」而不是 `✅硬件/放行`（A35 截图里中继 LeftUp 即如此，`wpM_20`）。中继 LeftDown/主判定不受影响；未改（避免在验收冲刺里动分类器输入语义，供 lead 决定是否让 `hDevice==0` 不覆盖上次非零设备）。

**其它观察**：
- 复审免责声明的托盘菜单 flags 为 `0x71`（`0x10` 免责声明禁用位在；与 WP-I 记录的 `0x33` 差异来自当时双开关关着：0x61+0x10=0x71，语义一致）。
- A48 中 Tester 的提示语「Skypro 保护已开启 → 防截屏窗口应完整可见」与实际截图（隐身）在 D-01 下矛盾——提示文本按 macOS 语义写死，无法在 Windows 降级模式成立；本轮只记录。

---

## 7. 没验 / 遗留

- **A17 / A18 真实 UAC 安装/卸载、force-lock 持久**：按约束不做 UAC；A18 只验到确认框/取消/Esc；A17 判定不变（🟡）。
- **A39 真物理鼠标、A40 物理 Esc**：本机无法由人造出「真物理」事件；A39 仍以 `--mark=0` 的非注入 Interception stroke 为等价替身（R6/R7 均未重做）；A40 未验（❓）。
- **A43**：多显示器 / 负坐标 / 100% 缩放屏未测（单屏 150%）。
- **A48**：镜像开分支受 D-01 限制（🟡）；A30/A31 仍 ❓。
- **A60**：日志 UUID 化未做（D-09，🟡）；A61 同源（🟡）。
- **A59**：另一用户账户连接未实测（单用户机；SDDL 当前用户 + 拒绝远程客户端在码）。
- **A6/A7–A9**：16×16 实际托盘像素未截（本机托盘由 Atrium dock 承载、图标在溢出区）；状态/tooltip 日志与位图探针已覆盖。
- **A35**：真人物理点击未接入（以非注入 stroke 等价替身）；Tester 日志中同一击仍并列显示原始注入行（🚨）与中继行（✅）（Tester 钩子先于 SkyUltra 运行）。
- **A36**：微软拼音候选选词（IME 合成全流程）未实机；「后台目标窗口」无 Windows 等价（SendInput 只送前台）。
- **A44**：VHF 后端未测（Interception 逐键 stroke 模型下 32 键并发已验）。
- **A50**：⚠️异常/无f87 的实机触发依赖 raw 设备号到达时序（靠 probe 的 KeyDown 撞上）；五类都已实机出现过一次。
- **A13/A16/A18 文案**：Windows 等价改写（非 macOS 逐字）与 02 的对照按既有偏差口径记录，未逐字重核全部中英串。

---

## 8. 环境副作用 / 清理

- **临时注册表键已删**：`HKCU\Software\SkyUltraWpM`、`SkyUltraWpMGate`、`HKCU\Software\SkyUltraWpMNA`；`HKCU\Software\Skypro` 的 4 个 UUID 值在 A60 测试后已**恢复原值**（`aa12f34e-…` / `6d6f1e21-…` / `5fd25599-…` / `0f26f60d-…`），`%ProgramFiles%\Skypro` / 驱动未动（未装/卸驱动、未 UAC、未重启）。
- **临时目录** `%TEMP%\skym_r7`（夹具 `SkyUltraR6Harness.exe`、`SkyMKeyboardHarness.exe`、桩 `interception.dll`、gate/noactive dist 副本、脚本）已删；证据保留在 `skyultra/verify/wpM_*`。
- **进程**：`Get-Process SkyUltra*,SkyUltraTester*,VhidProbe*,SkyM*` 空；notepad 已关。
- **宿主环境副作用（需告知）**：① `VhidProbe --mode=interception` 固定会发一个 `A` 键（down/up）到当前前台窗口——08:10/08:11 两次非注入探针时前台是宿主 Alma 窗口，其后截图发现 Alma 输入框里有一个字符「a」；尝试一次 Backspace 清除未确认生效，之后未再向前台发送键盘输入（请用户自行删掉那个 `a`，未发送任何消息）。② 媒体键直通测试按了两次 `VK_VOLUME_MUTE`（切换两次回到原静音状态）。③ 为看托盘溢出区在 Atrium dock 的 ^ 处做过两次真实点击（打开/关闭了托盘弹层）。
- 宿主 `%TEMP%` 被应用用作截图默认目录时写出的 `shot-7cc268ffdf08.png` / `shot-c1151649639f.png` 已移入 `verify/wpM_22/23` 并删除原件。

---

## 9. 交 lead 的

- **34 条 🟢 全部走查完**：32 → ✅、A18/A60 → 🟡（缺口已写明）；🟡 里 A35 A36 A44 A49 → ✅；A48 → 🟡。新统计 **✅50 · 🟢0 · 🟡7 · ❓3 · ⚪0 · ⛔3 = 63**，`docs/plan/acceptance-status.md` 逐行有 R7 证据。
- **修了 3 个 bug**（都带单测与截图）：O-10 面板托盘锚点 DPI、O-11 Tester 钩子坐标 DPI、O-12 未激活态按钮截断；回归全绿（build 19 checks · self-test 128/128 · tester self-test 41 PASS · rustc 59 · tester 87 · control_pipe 46/46）。
- **留给 lead 的小决定**：① A18 卸载确认框文案/英文截断要不要这轮就按 02:173 补三条要点并放大对话框；② Tester `handle_raw_input` 是否让 `hDevice==0` 不覆盖 last device（见 §6 观察，可把中继 up 从「系统事件」改判回「✅硬件」）；③ A60 的日志 UUID 化是否按 D-09 继续接受。
- **实话**：A60 🟡 是按 05 字面（日志路径含 UUID）判的，与 D-09 的既定裁决可能冲突——若 lead 认为 D-09 已接受该缺口，可把 A60 当 ✅ 处理（管道/桥 UUID 部分已实测通过）。
