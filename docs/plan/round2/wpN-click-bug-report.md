# R9 / WP-N · 修用户反馈的真机 bug：「面板一点就关闭」（click_outside 误判）

> 线程 R9（#33）。时间：2026-12-27 09:55–10:15（Asia/Shanghai，本机本地时间）。
> 项目根：`D:\Programming\Code\SkyUltra`。非 git 仓库：无分支 / commit / PR，改动即工作区文件。
> 环境：Windows 11 10.0.26300；150% 缩放（`AppliedDPI=144`，逻辑 2560×1440 / 物理 3840×2160，单显示器）；Interception v1.0.1 驱动 RUNNING（`sc query keyboard/mouse`）；**未 UAC、未改驱动/系统设置、未改 `docs/spec` / `docs/plan/round1`**。

---

## 1. 根因（坐标空间混用：hook 的物理像素 vs 面板的逻辑坐标）

- `SkyUltra.exe`（Rattle 产物，无 DPI 清单）是 DPI-**unaware** 进程：`SetWindowPos / GetWindowRect / MonitorFromPoint` 全部是虚拟化（逻辑）坐标。面板矩形 `PANEL_L/T/R/B` 由 `show_panel` / `relayout_panel_if_shown` 用逻辑坐标写入（用户日志：`panel: shown frame=(1262,1000,372,430)`、`frame=(1305,1153,372,277)`，屏幕逻辑 2560×1440）。
- `WH_MOUSE_LL` 的 `MSLLHOOKSTRUCT.pt` **永远是物理像素**（用户日志同一秒：`relay: … cursor=(915,629)->(1373,943) = physical`，即 ×1.5）。
- 原 `ui.rs::mouse_hook` 拿 `ms.pt` 直接与 `PANEL_*` 比较：在 150% 下，面板内任意点击的物理点都远大于逻辑 `PANEL_R/B`（例：仪表盘 `frame=(1340,1153,1712,1430)`，点「镜像开关」逻辑 (1634,1244) → 物理 (2451,1866)；`2451 >= 1712` → 判 outside）→ `PostMessageW(WM_APP_HIDE, HIDE_CLICK_OUTSIDE)` → 面板在 0.8~5 s 内被自己关掉。用户贴的 09:52:52 / 09:53:00 / … 每一行 `panel: hidden reason=click_outside` 都是这一条。
- 用户日志里 09:53:27 的 `hidden reason=deactivate` 不是本 bug：PR17 原版就是 `Deactivate += delegate { Hide(); }`（`reference/Skypro-pr17/windows/src/Skypro.App/SkyproPanelForm.cs:89`），面板真实失去激活（点别的窗口 / 子窗口抢前台，如「测试」拉起的 Tester 窗口）时隐藏是设计行为。点击面板自身不会产生 `WA_INACTIVE`。

## 2. 改了什么

| 文件 | 改动 |
|---|---|
| `skyultra/src/winbridge/ui.rs` | ① `mouse_hook` 的 inside 判定改走新纯函数 `physical_point_inside_panel(px,py, l,t,r,b, lw,lh,pw,ph)`：用与 O-10 托盘锚点相同的桌面逻辑/物理比例（`desktop_logical_physical()` = `GetSystemMetrics(SM_CXSCREEN/CYSCREEN)` vs `GetDeviceCaps(DESKTOPHORZRES/VERTRES)`，经已有 `scale_physical_point` 换算）把物理 pt 映到逻辑空间再与 `PANEL_*` 比；比例未知/100% 时退化为恒等。② 抽出 `desktop_logical_physical()`，`physical_to_logical` 改为复用它（行为不变）。③ 新增 `CLICK_PX/PY` 原子量；`WM_APP_HIDE(HIDE_CLICK_OUTSIDE)` 在 UI 线程补一行日志 `panel: click_outside pt_physical=(px,py) pt_logical=(lx,ly) rect=(l,t,r,b)`（文件 I/O 不放 hook 回调里）。④ 新增 3 个单测 `click_outside_tests::{dashboard_in_panel_click_at_150_percent_is_inside, disclaimer_and_gate_heights_at_150_percent, identity_at_100_percent_and_unknown_caps}`：覆盖 150% 下 372×277 / 372×430 / 372×359 三种高度、左边界（物理 1957→逻辑 1305 inside / 1956→1304 outside）、确认框确认钮中心、以及 100% 与 caps 不可用时的恒等回退。 |
| `skyultra/verify/r9_PanelClickHarness.cs`（新，测试夹具源码） | 真实左键注入夹具：按 pid 找 `SkyUltraPanel` → `GetWindowRect` 逻辑矩形 → `SetCursorPos(逻辑点)` → `WindowFromPoint` 确认光标确实落在我们的面板窗口上 → 加载 `interception.dll` → 只在鼠标设备上发 LEFT DOWN/UP 两条 stroke（**不碰键盘**）→ 回报点击后 `IsWindowVisible`。`--ownout`：自建 topmost 无边框辅助窗（逻辑 (300,300)–(480,420)）并把点击打在它上面，用于「点面板外」且绝不点到别的程序。 |
| `skyultra/verify/r9_*`（新证据） | `r9_A1..A9_*.txt`（夹具每次点击的完整输出）、`r9_A_session.log`（场景 A 应用日志整段）、`r9_A0?`见下、`r9_C1..C3_*.txt`、`r9_C_session.log`、`r9_control_pipe.txt`、`r9_selftest.txt`、`r9_user_live_excerpt.log`（10:10 用户本人点测试实例的日志摘录）。 |
| `docs/plan/acceptance-status.md` | 头部加 R9 更新行；A12 行补 R9 实测备注；O 表新增 O-13（已修）。状态统计不变（A12 仍 ✅）。 |
| `docs/plan/round2/wpN-click-bug-report.md`（本文件，新） | 本报告。 |

**未改**：`panel.rs`（几何/命中测试/重排）、`relay.rs`、`hooks.rs`、`app.rt`、`core.rt`、`docs/spec`、`docs/plan/round1`、驱动与系统设置。

## 3. 实测证据（真实鼠标：Interception 硬件级左键 stroke，150% 屏）

测试实例与用户实例隔离：`LOCALAPPDATA` 指向临时目录（日志独立）、独立测试注册表键 `Software\SkyUltraWpR9B/C/D`（事后已删除）；`SKYULTRA_PANEL_NOACTIVATE=1`（不抢用户前台）＋ `SKYULTRA_MENU_PROBE_FILE`（菜单不弹）。夹具与 App 日志都证明光标在注入前位于**我们自己的窗口**上（`WindowFromPoint -> 面板 hwnd，match_panel=True`）。

### 3.1 场景 A（`--mock-ready`，全新键 B）：免责声明 372×430 → 解锁 372×277

| # | 动作（面板内相对逻辑坐标） | 夹具输出（`verify/r9_A*`） | 应用日志（`verify/r9_A_session.log`） | 结论 |
|---|---|---|---|---|
| A1 | 免责声明空白处 (186,200) | rc=0，`AFTER click visible=True … 372x430` | 无 `hidden`、无事件 | 面板内点不关 ✅ |
| A2 | 「同意并继续」(105,372) | rc=0，`visible=True` | `panel: disclaimer agree` → `skyultra: disclaimer v1 accepted rc=0` → `panel: relayout size=372x277 frame=(1340,1153)` | 按钮生效、面板不关 ✅ |
| A3 | 仪表盘「防截屏窗口镜像」开关 (294,91) | rc=0，`visible=True … 372x277` | `panel: click toggle mirror (294,91)` → `tray: icon state active=1`、`mirror: clear requested`、`skyultra: toggle mirror on=0 rc=0` | 开关生效（关）、不关面板 ✅ |
| A4 | 同一开关再点一次 | rc=0，`visible=True` | `panel: click toggle mirror (294,91)` → `active=2`、`toggle mirror on=1 rc=0` | 开关生效（开）、不关面板 ✅ |
| A5 | 「复制运行日志」(277,248) | rc=0，`visible=True` | `panel: click copy logs` → `wb_copy_logs_tail: ok chars=2894 bytes=5790` → `rc=0` | 生效 ✅ |
| A6 | 「⋯」(340,248) | rc=0，`visible=True` | `panel: click more (340,248)` → `overflow menu flags=0x63 (probe)` … `items=14` | 生效、不关面板 ✅ |
| A7 | 卸载确认框打开后点框内「取消」(105,221) | rc=0，`visible=True` | `tray: menu probe … cmd=10` → `panel: shown frame=(1340,1153,372,277)` + `panel: uninstall confirm dialog opened` → `panel: dlg cancel` → `skyultra: dialog canceled` | 对话框内点击不算 outside、面板不关 ✅ |
| A8 | 点**我们自己的**外部窗口（`--ownout`，逻辑 (390,360)） | rc=0；`WFP decoy_match=True`、`DECOY own window mouse down=1 up=1`、`AFTER click visible=False` | `panel: click_outside pt_physical=(585,540) pt_logical=(390,360) rect=(1340,1153,1712,1430)` → `panel: hidden reason=click_outside` | 面板外仍正常关闭，且换算正确（585/1.5=390，540/1.5=360）✅ |
| A9 | `tray-left` 重新显示 → `slice_probe esc`（`WM_KEYDOWN VK_ESCAPE`） | — | `panel: shown frame=(1340,1153,372,277)` → `panel: hidden reason=esc` | Esc 仍关闭 ✅ |

A3 那一条同时是「修前必现、修后不现」的数值证明：物理点 (2451,1866) 对逻辑 rect (1340..1712, 1153..1430) 直接比较必判 outside（旧逻辑），换算后 round(2451·2560/3840)=1634、round(1866·1440/2160)=1244 → inside（新逻辑）；应用实际收到 `WM_LBUTTONUP` 的客户区坐标正是 (294,91)。

### 3.2 场景 C（门禁 372×359）

临时把 `dist/driver/interception.dll` 移开（探针 DLL 用 `probes/vhid/extracted/.../interception.dll`，不落回 dist；跑完已还原）→ 真实模式、预置 `DisclaimerAcceptedVersion=1` → 日志 `vhid: probe … installed=0 … detail=interception.dll not found`、`skyultra: started … ready=0 capture=1 hooks=1 vhid=0`、`panel: shown frame=(1262,1071,372,359) ready=false`（`verify/r9_C_session.log`）。

| # | 动作 | 结果 |
|---|---|---|
| C1 | 门禁空白处 (186,200) | 夹具 `visible=True … 372x359`；日志无 hidden ✅ |
| C2 | 门禁底栏「复制运行日志」(277,330) | `panel: click copy logs` → `wb_copy_logs_tail: ok chars=2107 bytes=4216` → `rc=0`；`visible=True` ✅ |
| C3 | 点自己外部窗口（`--ownout`） | 点击正常落到我们的辅助窗（`DECOY mouse down=1 up=1`），但日志**无** `click_outside`、面板保持显示。**符合设计**：`core::can_dismiss_click` 要求 `ready && …`，门禁态（ready=0）本来就不允许点外关闭（`DISMISS_CLICK=false`）；修复未改该语义。 |

### 3.3 用户本人的真实点击（非计划，但是最好的一次真机佐证）

场景 A 之前第一次起测试实例（10:10:07，面板 372×430 @ (1262,1000)）时，用户直接在屏幕上的这个面板里点了两下并点了一次外面（`verify/r9_user_live_excerpt.log`）：
```
10:10:10.699 panel: disclaimer agree → 10:10:11.048 skyultra: disclaimer v1 accepted rc=0 → 10:10:12.213 panel: relayout size=372x277 frame=(1262,1153)
10:10:13.815 panel: click test (181,242) → wb_tester_start: launched pid=50752 … tester started
10:10:22.252 panel: click_outside pt_physical=(1439,788) pt_logical=(959,525) rect=(1262,1153,1634,1430) → panel: hidden reason=click_outside
```
即：真人在 150% 屏上点「同意」、点「测试」（按钮命中 (181,242)=测试钮中心）面板都不关且按钮生效；点外面才关，且坐标换算正确。这次测试实例拉起的 `SkyUltraTester.exe`（pid 50752）与测试 `SkyUltra.exe`（pid 50648）均是我方进程，已 `taskkill` 清掉。

## 4. 回归

| 项 | 命令 | 结果 |
|---|---|---|
| 构建 + 打包校验 | `cd skyultra && ./build.sh` | `verify_dist: OK (19 checks)`；`SkyUltra.exe --self-test rc=0`、`SkyUltraTester.exe --self-test rc=0` |
| WinBridge 单测 | `rustc --test --edition 2021 src/winbridge/lib.rs -o <tmp>/winbridge_tests.exe` → 运行 | **62 passed; 0 failed**（原 59 + 新增 3 个 `ui::click_outside_tests::*`） |
| 主程序自测 | `dist/SkyUltra.exe --self-test`（subprocess 捕获） | **PASS 128/128**（`verify/r9_selftest.txt`） |
| Tester 自测 | `dist/SkyUltraTester.exe --self-test` | rc=0，`CHECK` 41 行 41 PASS / 0 FAIL（`verify/r9_selftest.txt`） |
| 控制管道 | `--mock-ready` 实例（键 `Software\SkyUltraWpR9D`）→ `python -I tools/control_pipe_test.py --reg-key …` | **RESULT: 46 passed, 0 failed**（`verify/r9_control_pipe.txt`） |
| `--mock-ready` 主流程 | 场景 A 全流程（tray-left/right、菜单探针、面板点击、Esc、退出链）＋ 场景 C | `skyultra: exit` 干净退出；`tasklist` 无 SkyUltra；测试键已删 |

## 5. 顺带线索：「09:57 键盘没法输入」初步判断

1. **我这边（R9 #33）在 09:56–09:59 没跑过任何进程/探针**：09:55:12 收到任务后到 09:59 只有只读命令（`tasklist`、`ls`、`tail`/`grep`/`Read` 源码）和文件编辑；第一次启动子进程是 10:01:05 的 `./build.sh`（rustc/rattle/patch_gui/verify_dist）。本线程从未注入过键盘；测试夹具只发鼠标左键两条 stroke（代码里没有 InterceptionKeyStroke）。
2. **代码层初步看不像 SkyUltra 挡了物理键盘**：
   - `hooks.rs::decide_keyboard_hook`：**物理键盘事件（`LLKHF_INJECTED` 未置位）一律 `PassThrough`**（只在「虚拟键按住时物理 Esc-down」顺手 enqueue ResetAll 并继续下传）；只有**注入**事件在 `swallow` 门打开时才 `Swallow`。`relay::swallow_enabled` 只影响注入分支 → 退出时即便钩子还在，也不会吞物理键盘。
   - 退出链（`core.rt::shutdown`）：`tester_stop → relay_stop`（先 `SWALLOW=false`→入队 ResetAll→关队列→join worker+poll→清 held→`vhid::reset_all_silent`）→ `vhid_reset_all`（补发已按住的虚拟键/按钮 UP，日志 `vhid-bridge reset before exit`）→ `wb_shutdown`（UI 线程 `remove_hooks` 卸掉面板 Esc/点外钩子、移除托盘、销毁窗口）。用户日志 09:56:29 该链全部 rc=0，`skyultra: exit`。
   - Interception 后端只 `interception_send`（发 stroke），**从未调 `interception_set_filter`/`receive`**，不会拦物理键；`interception_destroy_context` 在 dispose 时调用。
   - 结论：没有找到「物理键盘被吞 / 卡住」的代码路径；也没有发现退出时把按键按下的状态留在虚拟设备上的路径（reset 只发 UP）。更像 IME/前台窗口/别的线程探针或一次瞬时卡顿，建议 lead 对照 09:57 前后其它线程的进程记录。
3. **发现的卫生问题（未改，交 lead 决定）**：`hooks::shutdown()` / `relay::shutdown_all()` 已实现但 `core::shutdown` / `wb_shutdown` 都没调用——退出时 relay 的两个 LL 钩子线程是随进程结束由内核回收的，不是显式卸载（物理事件仍 pass-through，只多一层钩子延迟）。若 Rattle 运行时在 `skyultra: exit` 后还有一段收尾，那段时间钩子仍在挂载。建议后续在 `core::shutdown` 里改为调 `relay::shutdown_all()`（先卸钩子再停 relay），本轮按最小改动未动。

## 6. 未验 / 遗留

- **100% 缩放、多显示器混合 DPI、负坐标**：本机只有单屏 150%，实机点击只测了 150%；100% 恒等与 caps 回退由单测覆盖。换算沿用 O-10 的「桌面整体逻辑/物理比例」假设（DPI-unaware 进程对所有屏按系统 DPI 虚拟化的近似），混合 DPI 多屏未实测。
- **激活态（非 `SKYULTRA_PANEL_NOACTIVATE`）真实点击**：为避免抢用户前台，真实点击都在 `NOACTIVATE=1` 下做；`WM_ACTIVATE`/`SetForegroundWindow` 路径未改，`deactivate` 隐藏与 PR17 一致（`Deactivate += Hide`）。Esc 用 `WM_KEYDOWN VK_ESCAPE` 探针（同 slice_probe），未注入真实键盘 Esc。
- 门禁态点外不关闭是既有设计（`can_dismiss_click` 要求 ready），场景 C 只验证了门禁内点击不误判 outside、按钮生效；门禁态点外关闭未作为期望。
- 测试实例面板曾在用户屏幕上短暂出现（10:10:07–10:10:22 第一次，~15 s；之后两次脚本各 ~10 s），期间用户点了第一次实例的面板（见 §3.3）。所有测试进程、测试注册表键、临时日志目录均已清理；`dist/driver/interception.dll` 已还原（原时间戳 08:42）。
- 一处副作用披露：`winbridge_tests.exe` 的单测 `set_excludes_rejects_non_utf8` 运行时（10:05:38）没有隔离 `LOCALAPPDATA`，往默认用户日志 `%LOCALAPPDATA%\Skypro\logs\skyultra.log` 追加了一行 `mirror: set_excludes rejected non-UTF-8 payload`（只追加、未改已有内容）；三个 App 实例与场景 A/C 的日志都走隔离目录，未写入用户日志。
