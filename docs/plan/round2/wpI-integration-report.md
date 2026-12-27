# WP-I · 集成接线：把模块接成端到端可跑的主流程

> 线程：R4（#27）· WP-I。日期：2026-12-27（Asia/Shanghai）。
> 非 git 仓库：无分支 / commit / PR，改动即工作区文件。
> 范围：`skyultra/src/*.rt`、`skyultra/src/winbridge/*.rs`。未改 `docs/spec`、`docs/plan/round1`、`skyultra/scripts`。

---

## 1. 改了什么

### 1.1 事件号追加（Rattle ↔ Rust 两侧同改）

| id | 名称 | 用途 |
|---|---|---|
| 34 | `EV_PANEL_BTN_MIRROR` | 面板双开关第 1 行（镜像 toggle），`a=x b=y` |
| 35 | `EV_PANEL_BTN_VHID` | 面板双开关第 2 行（VHID toggle），`a=x b=y` |
| 36 | `EV_MENU_AUTO_UPDATE` | 菜单「自动检查更新」开关（写 `AutoCheckUpdates`） |

`skyultra/src/events.rt` 与 `skyultra/src/winbridge/state.rs` 同步追加（wp0-contracts §3「32 起未分配」已被 WP-E 用了 32/33，故顺延 34–36；本文件未改）。ABI 不变（`wb_abi_version` 仍 3932256，`wb_state_sizeof` 仍 60）。

### 1.2 `skyultra/src/winbridge/ui.rs`（WP-B 文件，最小接线）

- `on_panel_hit` 把原 `Test | ToggleMirror | ToggleVhid → EV_PANEL_BTN_TEST` 拆开：`Test → EV_PANEL_BTN_TEST`、`ToggleMirror → EV_PANEL_BTN_MIRROR`、`ToggleVhid → EV_PANEL_BTN_VHID`（O-2 ④）。
- 新增 `relayout_panel_if_shown()`：面板显示期间 view 变化（Gate 359 / Dashboard 277 / Disclaimer 430）时按当前锚点重算 framed 并 `SetWindowPos(…, SWP_NOZORDER|SWP_NOACTIVATE)`，不激活不重显；在 `WM_APP_REFRESH` 中调用。之前面板只在 `show_panel` 时定尺寸，view 在显示期间切换会留着旧高度。
- **修一个三态反相 bug**：`refresh_tray` 的非 legacy 分支把 `FLAG_TRAY_MASK` 里的 tray_state（契约编码 0=full,1=partial,2=idle）直接当成「active 数」喂给 `icon::make_hicon` / tooltip 选择（期望 0=hollow,1=half,2=full），导致「双开→空心+空心 tooltip、双关→全黑+全部保护中」。现翻转为 `2 - state`（legacy 分支本来就传 active 数，未动）。
- `CMD_TRAY_AUTO_UPDATE` / `CMD_OV_AUTO_UPDATE` 改推 `EV_MENU_AUTO_UPDATE`（原来两处都推 `EV_MENU_CHECK_UPDATE`，点了什么也不变）。
- `refresh_tray` 在图标状态变化时记一行 `tray: icon state active=<0|1|2> tip=<文案>`（A6/A7–A9 证据）。
- 菜单探针（仅 `SKYULTRA_MENU_PROBE_FILE` 生效时）额外记 `tray: menu flags=0x… (probe)` / `panel: overflow menu flags=0x… (probe)`，作为 A11 三态可用/勾选位证据。

### 1.3 `skyultra/src/winbridge/panel.rs`

- `menu_flags_eff()`：「显式 menu flags」改由 `!legacy()`（flags != 0）判定，不再用 `menu_flags != 0`。否则 Rattle 显式下发的合法 0 掩码（如 Gate 视图 + 自动检查关闭）会被误当成「老 Rattle 没下发」而走派生逻辑。

### 1.4 `skyultra/src/winbridge/log.rs`

- `log_line` 加进程内 `Mutex`：UI 线程 / Rattle 线程 / relay / mirror / tester 线程同时写 append 模式日志会拼行（实测见过 `[[2026-… 2026-…] ] tray: …skyultra: …` 交叠），加锁后每行完整（A61 证据可读性）。

### 1.5 `skyultra/src/winbridge/vhid.rs` + `lib.rs` + `bridge.rt`

- 新导出 `wb_driver_probe_cached(out, cap)`（lib.rs 末尾 append-only）：读 `vhid::cached_probe()` 的 JSON，**不** `force_probe`（那会 dispose 再 reopen 后端）。给 Rattle 定时 tick 用；缓存由 relay poll 线程 `vhid::tick()` 刷新（未就绪时 2 s 重选后端、已就绪时 0.5 s 重探）。
- `vhid::cached_probe()` 新增**验证用钩子**：环境变量 `SKYULTRA_FAKE_VHID_FILE` 指向的文件存在时返回一份 ready 探针（与既有 `SKYULTRA_MENU_PROBE_FILE` 同性质）。**只**影响 `wb_driver_probe_cached` 的返回值；`cached_ready()`（relay 吞事件闸门）与所有输入路径不受影响，不产生任何输入。未设该环境变量时零行为。
- `bridge.rt` 追加 `current_pid()` / `driver_probe_cached()` 两个薄封装（对应 `wb_current_pid` / `wb_driver_probe_cached`；`wb_current_pid` 本来就有导出）。

### 1.6 `skyultra/src/app.rt`（主接线）

| O-2 缺口 | 处理 |
|---|---|
| ① 启动不装钩子 / 不起 relay | `run()` 启动时 `bridge::hooks_install()` → `hooks_ready()` → `refresh_vhid` → `bridge::relay_start()`，日志 `skyultra: input relay hooks_install rc=0 hooks_ready=1 relay_start rc=0`；`--mock-ready` 仍在之后覆盖。`EV_GATE_ROW2_ACTION`（重试）不变。 |
| ② `EV_TIMER_TICK` 空分支 | 新增 `handle_timer_tick`：重读 `hooks_ready()`、`get_counters()`（vhidRelay/unicodePassthrough）、`driver_probe_cached()` → `vhid_info` → `sync_vhid(false)`；只在派生值变化时 `publish`（带动 `EV_VIEW` 变更 → UI relayout）。 |
| ③ 测试按钮不启动 Tester | `EV_PANEL_BTN_TEST → toggle_tester()`：运行中 `tester_stop()`，否则 `tester_start(current_pid(), control_pipe_name())`（`--parent-pid` + `--control-pipe`），rc<0 时 Toast「启动测试窗口失败 / Failed to open Test Lab」；`EV_TESTER_STARTED/EXITED` 既有分支继续改 `running_test` 并 publish。 |
| ④ ToggleMirror / ToggleVhid 合并 | 拆成 `handle_toggle_mirror` / `handle_toggle_vhid`（见 §1.1 / §1.2）：`!ready` 时忽略并记日志（F5 门禁）；镜像写 `MirrorEnabled` dword、关时清 `mirror_windows`（publish 内仍会 `mirror_clear`）；VHID 统一走 `persist_vhid_mode`（`snap.vhid_on` + `snap.input_mode` + 注册表 `InputMode` "vhid"/"off"）。 |
| ⑤ 首启不自动展开 | 启动 `publish` 之后若 `!disclaimer_accepted` → `bridge::panel_show(true)`，日志 `skyultra: first-run disclaimer auto-show rc=1`。 |
| ⑥ `disclaimer_disabled` 硬编码 false | `publish` 里 `disclaimer_disabled = (view == VIEW_DISCLAIMER)`（首启卡或复审卡显示期间），并删掉 `menu == 0 → AUTO_UPDATE_CHECKED` 的兜底（配合 panel.rs 的 `!legacy()`）。（A4） |
| ⑦ 偏好只读不写 | `MirrorEnabled`（镜像开关 / 全部开关）、`InputMode`（VHID 开关 / 全部开关 / 控制管道 `mode`）、`AutoCheckUpdates`（菜单开关 + Toast「已开启/已关闭自动检查更新」）均写入；`load_prefs` 把 `InputMode` 回填到 `vhid_on`（此前 `vhid_on` 与 `input_mode` 是两套互不相干的状态）。 |
| 其它顺带 | `EV_MENU_DISCLAIMER`：未接受时忽略；已接受时置 `showing_disclaimer` 并 `panel_show(true)`（托盘右键会先藏面板，否则点了「免责声明」什么也看不到）。`EV_PANEL_HIDDEN`：若 `showing_disclaimer && accepted` 则清除并 publish（「我知道了」/ Esc / 点外 / 托盘右键关闭复审后不再卡在免责声明视图——此前一旦复审就永远停在免责声明页）。`publish` 调换顺序：先 `texts::push_all` 再 `set_flags`，使 `set_flags` 触发的托盘刷新已拿到新 tooltip。 |

### 1.7 `skyultra/src/cmd.rt`

- `mode off` / `mode vhid(别名)` 同步 `snap.vhid_on`，与面板 VHID 开关、托盘三态、footer 状态一致（控制管道 `mode` = `InputMode` = 面板第 2 行开关）。`mirror` 命令本来已改 `snap.mirror_on` 并写 `MirrorEnabled`。

---

## 2. 验证（全部本机实测，Windows 11，Git Bash）

### 2.1 构建与自带自测

| # | 命令 | 结果 |
|---|---|---|
| 1 | `cd skyultra && ./build.sh` | 通过：`rustc winbridge.dll` / `rattle SkyUltra.exe` / `verify_dist: OK (18 checks)`（`SkyUltra.exe --self-test rc=0`、`SkyUltraTester.exe --self-test rc=0`） |
| 2 | `./dist/SkyUltra.exe --self-test` | `PASS 128/128` |
| 3 | `./dist/SkyUltraTester.exe --self-test` | rc=0（CHECK 全 PASS） |
| 4 | `rustc --test --edition 2021 src/winbridge/lib.rs` → 运行 | **56 passed; 0 failed**（与 WP-D/E 报告的 56 一致） |
| 5 | `python tools/control_pipe_test.py --reg-key 'Software\SkyproWpCTest'`（`--mock-ready` 实例） | **`RESULT: 46 passed, 0 failed`** |

### 2.2 端到端主流程（真实模式，`--mock-ready` 只用于 R2 与控制管道）

探针：`tools/slice_probe.ps1` + `SKYULTRA_PANEL_NOACTIVATE=1` + `SKYULTRA_REG_KEY=Software\SkyproWpITest` + `SKYULTRA_MENU_PROBE_FILE`（菜单不弹出，取文件里的命令号）+ `SKYULTRA_FAKE_VHID_FILE`（§1.5 验证钩子，证明运行中 ready 翻转）。无 SendInput、无真实点击（`panel-click`/`tray-left`/`tray-right` 都是 `PostMessage` 到自己的窗口）。原始输出存档：`%TEMP%\skyultra_wpi_scratch\flow_run3.txt`（本轮脚本 `flow.py` 也在该目录，不在工作区）。

| 步骤 | 实测（日志 / 探针 / 注册表） |
|---|---|
| **首启（全新键，无 `DisclaimerAcceptedVersion`）** | `skyultra: prefs … accepted=0 mirror=1 auto_update=1 mode=1` → `input-relay: WH_MOUSE_LL + WH_KEYBOARD_LL installed` → `skyultra: input relay hooks_install rc=0 hooks_ready=1 relay_start rc=0` → `skyultra: started … ready=0 capture=1 hooks=1 vhid=0` → `panel: shown frame=(1986,1000,372,430) ready=false bring=true noactivate=true` → `skyultra: first-run disclaimer auto-show rc=1`。探针：`panel visible=True size=372x430`。截图 `verify/wpI_01_firstrun_disclaimer.png`（免责声明卡：标题/三条要点/「同意并继续」「退出」/底栏 MIT）。 |
| **同意并继续** | `panel-click 100 370` → `panel: disclaimer agree` → `skyultra: disclaimer v1 accepted rc=0` → `panel: relayout size=372x359` → 探针 `size=372x359 visible=True`；`HKCU\Software\SkyproWpITest\DisclaimerAcceptedVersion = 1`。截图 `verify/wpI_02_gate.png`（未就绪胶囊；三行：屏幕录制 **已就绪** / 辅助功能 **已就绪**（本轮启动装钩子后才可能就绪）/ 内核虚拟 HID 驱动「未检测到驱动 · 可一键安装」+「一键安装」按钮；底栏「等待授权 / 测试 / 复制运行日志 / ...」）。 |
| **门禁期控制管道状态** | 同一实例发 `{"cmd":"status"}`（走 `HKCU…\ControlPipePath`）：`ok:true", prerequisitesReady:0, mirror:1, tapReady:1, tapLevel:"ll-hook-rt", mode:"vhid", vhid:{driverActivated:0,kbdReady:0,…}` —— 与 UI 门禁态（未就绪、hooks 就绪、mirror/vhid 偏好为开）一致。 |
| **门禁期托盘菜单** | 探针右键（`SKYULTRA_MENU_PROBE_FILE`=0）：`panel: hidden reason=tray_menu`；`tray: menu flags=0x40 (probe)`（仅 auto-update 勾选；总控/卸载/检查更新置灰）；`items=14 [2=toggle,5=check_update,1=open,6=refresh,7=copy_logs,8=open_log_file,9=disclaimer,10=uninstall,11=restart,12=auto_update,101=lang_auto,102=lang_zh,103=lang_en,3=quit]`。 |
| **门禁 → 解锁面板（运行中翻转，A19）** | 面板在门禁态可见时创建 `SKYULTRA_FAKE_VHID_FILE` → ≤1 tick：`skyultra: tick vhid_ok=1 sub=0 ready=1` → `tray: icon state active=2 tip=Skypro 全部保护中（左键展开 · 右键菜单）` → `panel: relayout size=372x277` → 探针 `size=372x277 visible=True`。截图 `verify/wpI_03_dashboard.png`（已就绪胶囊；双开关「已开启」+ 副标题「运行中 · 自动识别防截屏窗口」「运行中 · 原生内核硬件事件」；统计行；底栏「运行正常 / 测试 / 复制运行日志 / ...」）。 |
| **解锁态托盘菜单** | `tray: menu flags=0x63 (probe)` = toggle 可用+勾选 / 卸载可用 / auto-update 勾选 / 工具不忙；14 项同序。 |
| **镜像开关 关** | `panel-click 270 85` → `panel: click toggle mirror (270,85)` → `tray: icon state active=1 tip=Skypro 部分保护中（左键展开 · 右键菜单）` → `mirror: clear requested` → `skyultra: toggle mirror on=0 rc=0`；`MirrorEnabled = 0`。 |
| **VHID 开关 关** | `panel-click 270 150` → `panel: click toggle vhid (270,150)` → `tray: icon state active=0 tip=Skypro（左键打开面板 · 右键菜单）` → `skyultra: toggle vhid on=0 rc=0`；`InputMode = off`。截图 `verify/wpI_04_dashboard_paused.png`（两行均「已暂停」/开关关；底栏「已暂停」）。 |
| **镜像 开 → VHID 开** | `tray: icon state active=1 tip=…部分保护中`、`skyultra: toggle mirror on=1 rc=0`（`MirrorEnabled=1`）；`tray: icon state active=2 tip=…全部保护中`、`skyultra: toggle vhid on=1 rc=0`（`InputMode=vhid`）。三态 0/1/2 与 tooltip 三态一一对应。 |
| **菜单「自动检查更新」** | 探针右键 cmd=12 → `skyultra: toast 已关闭自动检查更新` → `skyultra: auto check updates on=0 rc=0`；`AutoCheckUpdates = 0`；下一次菜单探针 `menu flags=0x23`（bit6 清除）。 |
| **测试按钮** | `panel-click 170 245` → `wb_tester_start: launched pid=15028 parent_pid=14192 pipe=\\.\pipe\skypro-…` → `skyultra: tester start … rc=0` → `skyultra: tester started pid=15028`；进程表 `SkyUltra:14192,SkyUltraTester:2684`(本轮次 pid)；截图 `verify/wpI_05_testing_running.png`（按钮变红「关闭测试」）。再点一次 → `wb_tester: exited pid=… exit_code=0` → `wb_tester_stop: stopped pid=…` → `skyultra: tester exited code=0`；进程表只剩 `SkyUltra`；截图 `verify/wpI_06_after_tester.png`（按钮回「测试」）。 |
| **复审免责声明** | 探针右键 cmd=9 → `tray: menu flags=0x23` → `skyultra: show disclaimer` → `panel: shown … 372,430` → 探针 `size=372x430`；截图 `verify/wpI_07_review_disclaimer.png`（胶囊「已就绪」、副标题「软件免责声明与中立定位」、单按钮「我知道了」）。 |
| **复审期间菜单置灰** | 再右键探针：`tray: menu flags=0x33 (probe)`（新出现 0x10 = `MENU_FLAG_DISCLAIMER_DISABLED`）；`panel: hidden` → `skyultra: disclaimer review closed`（托盘隐藏面板也结束复审）。`tray-left` → 打开即 372×277 解锁面板（不是免责声明）。 |
| **复审「我知道了」** | 再 cmd=9 打开 → `panel-click 186 370` → `panel: hidden reason=review_close` → `skyultra: disclaimer review closed` → `tray-left` 打开为 372×277；截图 `verify/wpI_08_dashboard_after_review.png`。 |
| **解锁 → 回退门禁** | 删除 flag 文件 → `skyultra: tick vhid_ok=0 sub=3 ready=0` → `panel: relayout size=372x359`；探针 `size=372x359`；截图 `verify/wpI_09_gate_again.png`（回到未就绪门禁卡）。 |
| **退出链** | 探针右键 cmd=3 → `skyultra: quit requested` → `wb_pipe_stop: stopped` → `wb_tester_stop: no tester running` → `vhid-bridge reset before exit` → `tray: icon removed` → `ui: shutdown requested` → `ui: message loop ended` → `wb_shutdown: done` → `skyultra: shutdown tester_stop=-1 relay_stop=0 vhid_reset=0 bridge=0` → `skyultra: exit`；进程表 `(none)`。 |
| **重启（同键 accepted=1，`--mock-ready`）** | 探针 `panel visible=False`（**不**再自动弹免责声明）；`prefs … accepted=1 mirror=1 auto_update=0 mode=1`（上一轮的三个偏好都读回）；`tray: icon state active=2 tip=Skypro 全部保护中（…）`；`tray-left` → `size=372x277`；截图 `verify/wpI_10_mock_dashboard.png`；`WM_APP_QUIT` 退出，进程 `(none)`。 |
| **清理** | `HKCU\Software\SkyproWpITest` / `SkyproWpCTest` / `SkyproWpIProbe` 全部删除（`Test-Path` 均 False），无 `SkyUltra` / `SkyUltraTester` 进程。 |

### 2.3 控制管道与状态一致（`--mock-ready`，键 `Software\SkyproWpCTest`）

- `python tools/control_pipe_test.py --reg-key 'Software\SkyproWpCTest'` → `RESULT: 46 passed, 0 failed`（含 `mode off/vhid/别名/非法`、`mirror` 读写/非法、`vhid_status`、`inspect_windows`、`screenshot`、`synth_click` 禁用、并发两客户端、协议错误）。
- 同一次运行里的 Rattle 日志证明管道改的状态进了 UI：`skyultra: socket mirror=1` → `tray: icon state active=1 tip=…部分保护中`；`skyultra: socket mirror=0` → `tray: icon state active=0 tip=…（左键打开面板…）`；`skyultra: cmd … cmd=mode changed=1` 之后 tooltip 变 idle 档。

### 2.4 截图证据（`skyultra/verify/`）

`wpI_01_firstrun_disclaimer.png`(372×430) · `wpI_02_gate.png`(372×359) · `wpI_03_dashboard.png`(372×277) · `wpI_04_dashboard_paused.png` · `wpI_05_testing_running.png`（关闭测试）· `wpI_06_after_tester.png` · `wpI_07_review_disclaimer.png`(372×430) · `wpI_08_dashboard_after_review.png` · `wpI_09_gate_again.png`(372×359) · `wpI_10_mock_dashboard.png`。

---

## 3. 没验证 / 留待后续

- **真实 UAC 一键安装 / 卸载**（A17/A18 的真实脚本路径）：未跑。`scripts/install_vhid.ps1` 的 O-1（`interception.dll` 官方包 `NotSigned`，`verify-binaries` 必抛）不在本 WP 可改范围，仍是 A17 的阻塞缺陷。
- **真实内核 VHID 驱动就绪路径**：本机 `vhid: no active kernel virtual HID driver found yet`，门禁 → 解锁的翻转用 `SKYULTRA_FAKE_VHID_FILE` 验证钩子模拟（只影响 `wb_driver_probe_cached`，不产生输入、不影响 relay 吞事件闸门）；真实驱动下的 relay 转发 / 看门狗（A34–A44）未在真机复核。
- **真实鼠标键盘点击与真实弹出菜单**：全部用 `PostMessage` 探针 + `SKYULTRA_MENU_PROBE_FILE`（菜单不弹出、不抢焦点）；`TrackPopupMenu` 真实弹出路径与 `WM_ACTIVATE` 失活点外关闭未实测。
- **托盘 16×16 实际像素**：只记到状态与 tooltip（`tray: icon state active=0/1/2`），没截托盘区像素；三态位图本身是 WP-B 探针验证过的。
- **A26 / A29 / A63**：维持 N/A（偏差 D-03 / D-01 / D-04）。
- **更新器本体**：仍按 D-04 裁掉；`AutoCheckUpdates` 现在只是可切换并持久化的偏好 + Toast，「检查更新…」保持置灰，没有网络请求。
- **镜像 worker 的可见镜像/抓帧（A28/A30–A33）**：本轮只看到 `mirror: worker started` + `mirror: stats protected=0 mirrored=0 …` + 开关关时 `mirror: clear requested`，未逐条重验（属 WP-E）。
- **P2 范围外（WP-A 遗留）**：`APP_VERSION = v0.1.0`（O-4）、`BACKEND_NAME = Mock` 硬编码、日志路径无 UUID 目录（D-09）：未动。
- **事件号 34–36**：`docs/plan/round1/wp0-contracts.md` 是冻结件未改，仅在本报告登记；后续若要有新事件请从 37 起。

---

## 4. 文档改动

- 新增本报告 `docs/plan/round2/wpI-integration-report.md`。
- 更新 `docs/plan/acceptance-status.md`：头部加 WP-I 更新行；A1 A2 A4 A7 A8 A9 A15 A19 A20 A21 A45 → ✅，A6 A23 A53–A59 A62 → 🟢（各行备注写证据）；O-2 / O-5 关闭，O-3 标注过时（WP-C/WP-E 已落地），第 I 节开头加 WP-I 更新说明；汇总统计按状态列机械重算（✅ 12 / 🟢 30 / 🟡 5 / ❓ 8 / ⚪ 5 / ⛔ 3 = 63）。未在本轮重验的行（A3、A12–A14、A16、A18、A28–A33、A34–A44 等）保持 05:30 快照判定。
- 证据截图 10 张写入 `skyultra/verify/wpI_*.png`。
- 未改 `docs/spec/`、`docs/plan/round1/`、`skyultra/scripts/`。

## 5. 给 lead 的一句话

主流程端到端已跑通并留证：首启自动免责声明 → 同意落盘 → 三门槛卡（启动即装钩子，辅助功能行已就绪）→ 同意后 372×359、tick 驱动 门禁↔解锁 relayout → 双开关各自事件、写偏好、托盘三态与 tooltip 正确（顺带修了 WP-B 的三态反相和复审卡死后不释放的 bug）→ 测试按钮真启停 `SkyUltraTester.exe` → 复审免责声明可开可关且菜单项置灰 → 托盘退出链干净无残留；`build.sh` / 128/128 / tester self-test / rust 56 单测 / `control_pipe_test` 46/46 全过。剩下的是 O-1（脚本签名）与真实驱动/UAC 类实机项。
