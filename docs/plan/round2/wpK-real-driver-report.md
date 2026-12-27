# R5 / WP-K · 真实驱动路径端到端 + 剩余验收走查

> 线程 R5（#29）。时间：2026-12-27 07:07–07:40（Asia/Shanghai，本机本地时间）。
> 项目根：`D:\Programming\Code\SkyUltra`。非 git 仓库：无分支 / commit / PR，改动即工作区文件。
> 环境：Windows 11 10.0.26300；本机已装 Interception v1.0.1（`sc query keyboard` / `sc query mouse` = **RUNNING**，早前 #9 装并重启过）；显示 `AppliedDPI=144`（150% 缩放，物理 3840×2160 / 逻辑 2560×1440）。

---

## 1. 改了什么

| 文件 | 改动 |
|---|---|
| `skyultra/tools/extract_interception_dll.py`（新） | 从钉扎 zip（先核 `INTERCEPTION_ZIP_SHA256`）取 `Interception/library/x64/interception.dll` 到 `dist/driver/interception.dll`；解出的 PE 还须 SHA-256 == `AB88164C11B1B48488772D4C3BFAA4509D5B0AE9DBC5A691DC4F96F0260443C8`（`probes/vhid/out/zip-extracted-sha256.txt` 记录的 v1.0.1 x64 dll 值）；目标已存在且同字节则 `up to date` 跳过。 |
| `skyultra/build.sh` | 第 5 步追加调用上面工具（`dist/driver/interception.dll`）；文件头产物注释同步。 |
| `skyultra/tools/verify_dist.py` | 新检查 4b：`dist/driver/interception.dll` 存在且 SHA-256 == zip 里 `library/x64/interception.dll` 的 SHA-256（`zipfile` 现算）；18 → **19 项**。 |
| `skyultra/src/winbridge/vhid.rs` | `VhidManager::select()` 里加一行后端切换时的探针摘要日志（只在 Kind 变化或首探时打，不刷屏）：`vhid: probe backend=<b> version=<v> installed= active= connected= kbdReady= pointingReady= versionMismatch= detail=<p.detail>`。其余逻辑（候选路径、`is_keyboard`/`is_mouse`/`hardware_id` 选号）未改。 |
| `skyultra/README.md` | 构建 5/6 步、`dist/` 清单（+`driver/interception.dll`）、`tools/`（+`extract_interception_dll.py`）、O-1 说明、§8 报告引用同步。 |
| `docs/plan/acceptance-status.md` | 头部加 R5 更新行；逐行改判/补证据（见 §6）；新增阻塞 O-8 / O-9；O-1 加 R5 复核注；汇总统计按状态列机械重算。 |
| `docs/plan/round2/wpK-real-driver-report.md`（本文件，新） | 本报告。 |
| `skyultra/verify/`（新证据） | `wpK_01_unlocked_real_driver.png`、`wpK_02_dashboard_active2_real_driver.png`、`wpK_03_tester_real_driver.png`、`wpK_04_mirror_protected_real_driver.png`、`wpk_real_driver_session.log`（真实模式整段日志）、`wpk_A34_probe_mode_off.txt`、`wpk_A35_probe_vhid_on.txt`（VhidProbe 原始日志）。 |

**未改**：`docs/spec`、`docs/plan/round1`、`skyultra/scripts/*.ps1`、`skyultra/src/**/*.rt`、`skyultra/src/winbridge/*.rs` 除 vhid.rs 那一行日志、`skyultra/src/tester/*`。

---

## 2. 根因：为什么真实运行探测不到驱动

### 2.1 现象（修包前基线，2026-12-27 07:09:41）

驱动服务在跑，但 `SkyUltra.exe`（无 `--mock-ready`、`SKYULTRA_REG_KEY=Software\SkyUltraWpK`）启动日志：

```
[07:09:41.312] input-relay: WH_MOUSE_LL + WH_KEYBOARD_LL installed (async queue cap=256)
[07:09:41.332] vhid: no active kernel virtual HID driver found yet (will stay in Setup Gate)
[07:09:41.350] skyultra: started lang=0 setting=0 system=0 ready=0 capture=1 hooks=1 vhid=0 mock_ready=0 … reg_key=Software\SkyUltraWpK
[07:09:41.369] panel: shown frame=(1986,1000,372,430) ready=false bring=true noactivate=true
```

### 2.2 定位

- `vhid.rs::InterceptionNative::candidates()` 的搜索序与 PR17 `InterceptionNative.cs:132-136` 一致：`exe 目录\interception.dll` → `exe 目录\driver\interception.dll` → `%ProgramFiles%\Skypro\driver\interception.dll` → `%SystemRoot%\System32\interception.dll` → 裸 `interception.dll`。
- 但本机 **五处都没有 `interception.dll`**：`dist/` 只有 `driver/Interception.zip`（没解压）；`%ProgramFiles%\Skypro` 不存在（驱动是 #9 直调 `install-interception.exe` 装的，没走 SkyPro 脚本）；`C:\Windows\System32\interception.dll` 不存在。→ `try_load` 全空，`InterceptionFail{installed:false, detail:"interception.dll not found"}` → 选中 `Backend::None` → 日志那一行。
- 即：**探测代码没 bug，是打包缺失**（WP-H 只把 zip 打进 dist，没想到运行时需要解出来的 dll）。

### 2.3 修复后（2026-12-27 07:11:38，同机、真实模式、不带 `--mock-ready`）

```
build: extract_interception_dll: wrote …\skyultra\dist\driver\interception.dll sha256=AB88164C11B1B48488772D4C3BFAA4509D5B0AE9DBC5A691DC4F96F0260443C8
verify_dist: OK (19 checks)

[07:11:38.915] input-relay: WH_MOUSE_LL + WH_KEYBOARD_LL installed (async queue cap=256)
[07:11:38.937] vhid: selected signed Interception backend
[07:11:38.937] vhid: probe backend=interception version=v1.0.1 installed=1 active=1 connected=1 kbdReady=1 pointingReady=1 versionMismatch=0 detail=Interception loaded (D:\Programming\Code\SkyUltra\skyultra\dist\driver\interception.dll), kbd=1, mouse=11
[07:11:38.954] tray: icon state active=1 tip=Skypro 部分保护中（左键展开 · 右键菜单）
[07:11:38.955] skyultra: started lang=0 setting=0 system=0 ready=1 capture=1 hooks=1 vhid=1 mock_ready=0 mock_lang=-1 reg_key=Software\SkyUltraWpK
```

`backend=interception / version=v1.0.1 / installed=1 active=1 connected=1 kbdReady=1 pointingReady=1`，设备号 `kbd=1, mouse=11` 与 #9 探针一致。`kbd=1, mouse=11` 也是 PR17 的顺序探测（`is_keyboard/is_mouse + hardware_id 非空`）的结果。

---

## 3. 真实模式端到端（`--mock-ready` 未使用、`SKYULTRA_FAKE_VHID_FILE` 未用）

### 3.1 测试夹具与安全措施

- 测试键 `HKCU\Software\SkyUltraWpK`（`SKYULTRA_REG_KEY`），**事后已删除**；`SKYULTRA_PANEL_NOACTIVATE=1`；`SKYULTRA_MENU_PROBE_FILE=<temp>\menu.txt`（内容 `3`，托盘右键不弹菜单直接当选择退出；中途改内容做菜单项测试）。
- **输入安全**：真实 `vhid_on` 时 `swallow = ready && vhid_on && vhid_cache_ready` → 注入类事件会被吞并中继。为不干扰本机真实键鼠：开跑前在测试键预置 `InputMode=off`（`load_prefs` 回填 `vhid_on=false`）→ 启动后 `swallow=0`；只在验证双开关时把 VHID 开关点开数秒，随即点回关闭（全程 `swallow` 累计开启 < ~8 s，无一次物理按键/点击）。所有 UI 交互都是 `PostMessage` 到 `SkyUltraPanel`/`SkyUltraBridge` 的探针消息（`tools/slice_probe.ps1`），不是 SendInput。
- 面板在 (1986,1000)…（右下角，屏幕 3840×2160），坐标是面板客户区坐标，与 WP-I 相同。

### 3.2 步骤、日志与结论

| 步骤 | 实测（日志 / 探针） |
|---|---|
| 首启（测试键 `InputMode=off`，无 `DisclaimerAcceptedVersion`） | `skyultra: prefs … accepted=0 mirror=1 auto_update=1 mode=0` → `vhid: selected signed Interception backend` → `vhid: probe …(§2.3)` → `skyultra: started … ready=1 capture=1 hooks=1 vhid=1` → `panel: shown frame=(1986,1000,372,430) ready=true … noactivate=true` → `first-run disclaimer auto-show rc=1`；探针 `panel … visible=True size=372x430` |
| 「同意并继续」`panel-click 100 370` | `panel: disclaimer agree` → `skyultra: disclaimer v1 accepted rc=0` → 1.2 s 后 `panel: relayout size=372x277 frame=(1986,1153)`；探针 `size=372x277 visible=True`；注册表 `DisclaimerAcceptedVersion=1`；截图 `verify/wpK_01_unlocked_real_driver.png`（胶囊「已就绪」、双开关、底栏「运行正常」） |
| 控制管道 `status` / `vhid_status` | `prerequisitesReady:1, mirror:1, tapReady:1, tapLevel:"ll-hook-rt", mode:"off"（预置）, vhid:{bridgeOnline:1, karabinerConnected:1, driverActivated:1, driverConnected:1, versionMismatch:0, kbdReady:1, pointingReady:1, backend:"v1.0.1"}` |
| VHID 开关 开 `panel-click 270 150` | `panel: click toggle vhid (270,150)` → `tray: icon state active=2 tip=Skypro 全部保护中（左键展开 · 右键菜单）` → `skyultra: toggle vhid on=1 rc=0`；`InputMode=vhid`；截图 `verify/wpK_02_dashboard_active2_real_driver.png`（双开关「已开启」、胶囊「已就绪」、底栏「运行正常」） |
| 镜像开关 关→开 `panel-click 270 85` ×2 | `skyultra: toggle mirror on=0 rc=0`（`tray: icon state active=1 … 部分保护中`、`mirror: clear requested`）→ `on=1 rc=0`（`active=2 … 全部保护中`） |
| VHID 开关 关 `panel-click 270 150` | `skyultra: toggle vhid on=0 rc=0`；`tray: icon state active=1 … 部分保护中`（`swallow` 随之关） |
| 测试按钮 `panel-click 170 245` | `wb_tester_start: launched pid=46752 parent_pid=44668 pipe=\\.\pipe\skypro-aa12f34e-… cmd="…\dist\SkyUltraTester.exe" --parent-pid 44668 --control-pipe …` → `skyultra: tester started pid=46752`；`Get-Process` 见 `SkyUltraTester` 且 `MainWindowTitle=SkyproTester [… sharingType=none]`；`PrintWindow` 截图**纯白空白**（WDA 0x11，`verify/wpK_03_tester_real_driver.png`）；再点 → `wb_tester: exited pid=46752 exit_code=0` → `wb_tester_stop: stopped pid=46752` → `skyultra: tester exited code=0` |
| 控制管道全量回归（真实后端） | `python -I tools/control_pipe_test.py --reg-key 'Software\SkyUltraWpK'` → **`RESULT: 46 passed, 0 failed`**（status/vhid_status/mode/mirror/inspect_windows/screenshot/synth_click 禁用/并发/协议错误）；期间日志 `skyultra: socket mirror=…`、`cmd client=… cmd=mode/mirror`、`tray: icon state` 同步变化 |
| 镜像识别（真实模式） | 另起一个 WinForms 测试窗（`SkyUltra WpK WDA Probe Window`，420×260，`SetWindowDisplayAffinity(0x11)` 回读 `affinity=0x11`，写在 `%TEMP%` 的探针脚本）并开镜像 → `mirror: tracking hwnd=0x100366 owner=SkyUltra WpK WDA Probe Window affinity=0x11 bounds=851,360 608x379` → `mirror: KernelBlockedBlank …` → `mirror: stats protected=1 mirrored=0 frames=1 blocked=1` → `skyultra: mirror stats protected=1 mirrored=0 frames=1 blocked=1`；`inspect_windows` 里该窗口 `affinity=0x11, protected=1`（7 个窗口，SkyUltra 自身窗口不在列）；截图 `verify/wpK_04_mirror_protected_real_driver.png`；关窗 → `mirror: untracked hwnd=0x100366` → `stats protected=0` |
| 退出链 `tray-right cmd=3` | `tray: menu flags=0x61 (probe)` → `skyultra: quit requested` → `wb_pipe_stop: stopped` → `wb_tester_stop: no tester running` → `vhid-bridge reset before exit`（×2）→ `tray: icon removed` → `ui: shutdown requested` → `ui: message loop ended` → `wb_shutdown: done` → `skyultra: shutdown tester_stop=-1 relay_stop=0 vhid_reset=0 bridge=0` → `skyultra: exit`；探针 `pids=`（无残留） |

整段日志存档：`skyultra/verify/wpk_real_driver_session.log`（290 行，07:11:38–07:19:33；两次真实模式会话，第二次从 07:16:48 起把 `mode` 由管道切 `vhid` 做 §4 探针）。

**结论**：真实 Interception 驱动 → `vhid_ok=1` → 三门槛（capture/hooks/vhid）就绪 → 解锁面板 372×277 → 双开关可开（active 1→2→1，写偏好）→ Tester 真启停 → 镜像 worker 真计数 → 控制管道 46/46 → 退出链干净。全链无 `--mock-ready`、无假探针文件。

---

## 4. A34 / A35：运行中的 `SkyUltra.exe` 做「合成输入→中继」对照探针

探针复用 #9 的 `probes/vhid/bin/VhidProbe.exe`（`--mode=sendinput --self --pos=420,300 --delay=1500 --seconds=4`，走 `probe/run-hidden.ps1` 以 `CreateNoWindow` + 重定向跑，**非提权**，与 app 同完整性级别）。探针自建可见靶窗（`VhidProbeHiddenWndClass`），并核对 `WindowFromPoint(420,300) == 自建窗 (isOurs=True)` 后才发 `SendInput`。

### 4.1 A34（app `mode=off`，钩子已装，`swallow=0`）→ `verify/wpk_A34_probe_mode_off.txt`

```
TRIGGER sendinput start: current cursor=(420,300); click will happen at that position
HOOK-MOUSE msg=0x0201(WM_LBUTTONDOWN) flags=0x00000001[LLMHF_INJECTED(0x01)] pt=(630,450) …
RAW-INPUT type=MOUSE hDevice=0x0 flags16=0x0000 buttons=0x00000001 … device="(null hDevice)"
SENDINPUT mouse LEFTDOWN: sent=1 (cbSize=40) lastErr=0
SELF-WND hwnd=0x40356 msg=0x0201 wParam=0x1 …          ← 靶窗直接收到
（up 同样：flags=0x1[LLMHF_INJECTED]、hDevice=0x0、SELF-WND 0x0202）
SENDINPUT key A (vk=0x41 scan=0x1E) DOWN: sent=1 …
RAW-INPUT type=KEYBOARD hDevice=0x0 makeCode=0x1E flags=0x0000 vkey=0x41 message=0x0100 … device="(null hDevice)"
SELF-WND … msg=0x0100 / 0x0101 …
VHIDPROBE end: hookMouseEvents=2 hookKbdEvents=0 rawMouse=2 rawKbd=2
```
判定依据：Injected=0x1、hDevice=0、`status.mode == "off"`。

### 4.2 A35（同一次会话，控制管道 `{"cmd":"mode","mode":"vhid"}` 后，`swallow=1`）→ `verify/wpk_A35_probe_vhid_on.txt`

```
TRIGGER sendinput start: current cursor=(420,300); click will happen at that position
HOOK-MOUSE msg=0x0201(WM_LBUTTONDOWN) flags=0x00000001[LLMHF_INJECTED(0x01)] pt=(630,450) …   ← 注入的 down（被吞）
SENDINPUT mouse LEFTDOWN: sent=1 …
HOOK-MOUSE msg=0x0200(WM_MOUSEMOVE)  flags=0x00000000[NONE] pt=(945,675) …                     ← 中继发出的硬件级事件
HOOK-MOUSE msg=0x0201(WM_LBUTTONDOWN) flags=0x00000000[NONE] pt=(945,675) …
RAW-INPUT type=MOUSE hDevice=0x1004E … buttons=0x00000001 … device="\\?\HID#VID_0B05&PID_1ACE&MI_01#a&24ce9a40&0&0000#{378de44c-…}"
HOOK-MOUSE msg=0x0202(WM_LBUTTONUP)   flags=0x00000000[NONE] pt=(945,675) …                    ← 4.4 ms 后
RAW-INPUT type=MOUSE hDevice=0x1004E … buttons=0x00000002 … device="\\?\HID#VID_0B05&PID_1ACE&MI_01#…"
HOOK-MOUSE msg=0x0202(WM_LBUTTONUP) flags=0x00000001[LLMHF_INJECTED] pt=(945,675) …              ← 注入的 up（被吞，已无状态可发）
HOOK-MOUSE msg=0x0200(WM_MOUSEMOVE) flags=0x00000000[NONE] pt=(1418,1013) …
SENDINPUT key A (vk=0x41 scan=0x1E) DOWN: sent=1 …
RAW-INPUT type=KEYBOARD hDevice=0x10045 makeCode=0x1E flags=0x0000 vkey=0x41 message=0x0100 … device="\\?\HID#VID_0B05&PID_1ACE&MI_00&Col01#…"
SENDINPUT key A (vk=0x41 scan=0x1E) UP: sent=1 …
RAW-INPUT type=KEYBOARD hDevice=0x10045 … message=0x0101 …
VHIDPROBE end: hookMouseEvents=6 hookKbdEvents=4 rawMouse=5 rawKbd=2
```
`status.counts`：`vhidRelay` 0 → **4**（`vhidMouseMove` 0；`physicalFastPath` 0 → 6）；随后 A38/A37 测试累计到 `vhidRelay=8, physicalFastPath=12`。**洗成硬件事件成立**（NONE 标志、`hDevice=0x1004E`/`0x10045` 真实设备名、真实 HID device path、键/鼠都经 `hDevice≠0` 到达）。

### 4.3 两个发现（已登记 O-8 / O-9，未修）→ 所以 A35 仍判 🟡

1. **O-8 中继指针坐标在 150% DPI 屏上漂移。** 注入点击的 hook 坐标是物理像素 `pt=(630,450)`（= 420,300 × 1.5），中继事件却到了 `pt=(945,675)`（再 ×1.5），下一段 `(1418,1013)`（又 ×1.5）→ **探针自建靶窗 0 条 `SELF-WND`（没收到中继点击）**。原因：`SkyUltra.exe` 没有 DPI 感知清单（DPI-unaware），LL hook 给物理坐标而 `relay.rs::RealSink` 的 `GetCursorPos/SetCursorPos` 在 unaware 进程返回/接受虚拟化坐标；`st.last_cursor=(420,300)` 与 `tx=630` 混算，`micro_step` 每段都被放大 1.5 倍（也可能叠了指针加速）。PR17 同代码路径（`GetCursorPos/SetCursorPos`，无 dpi manifest）→ 按「与 PR17 一致」先只登记；修复需 exe DPI 清单或 `PhysicalToLogicalPoint` 换算，影响面板坐标/截图，交 lead 裁定。
2. **O-9 中继出的硬件级事件被本进程 hook 当「物理输入」反弹。** Interception 发出的 stroke 到 LL hook 时 `flags=NONE`、`extra=0`，与物理不可区分 → 中继 `LBUTTONDOWN NONE` 1549.4 ms 命中 `decide_mouse_hook` 的「非注入 button-down + virtual_held → ResetAllAndPassThrough」→ 1553.8 ms 出现 `LBUTTONUP NONE`（G-25 复位），`MOUSE_HELD` 立即清零；下一次注入 up 到达时虚拟状态已无。合成单击仍成对送达（down 已出），**合成拖拽会被截断**；A37 的 1.5 s 鼠标看门狗日志因此也走不到（见 §5）。PR17 的 `OnMouseHook` 同逻辑；要修可给 `InterceptionMouseStroke.Information` / `dwExtraInfo` 打标记并在 hooks 识别，但偏离 PR17 语义 → 交 lead 裁定。
3. 附带：VhidProbe 非提权运行，日志写全（`VHIDPROBE end`）后进程 teardown 退出码 `0xC000041D`（STATUS_FATAL_USER_CALLBACK_EXCEPTION），#9 提权运行同一 exe 退出码 0——探针自身退出瑕疵，不影响已落盘的事件（本报告只引用事件行）。

---

## 5. A37 / A38 看门狗（真实 `mode=vhid`）

- **A38 键盘修饰键 3.0 s（✅）**：PS `keybd_event(VK_LSHIFT=0xA0, scan 0x2A, down)` 只发 down → 被吞并中继成虚拟修饰键 `mod=0x2`；3.02 s 后日志 `[07:18:41.136] watchdog: auto-releasing stuck virtual keyboard mod=0x2 after 3.0s idle`（down 发出于 07:18:38.115）；随后发 up 收尾。`LSHIFT` 未卡死。
- **A37 鼠标 1.5 s（🟡）**：先建 topmost 靶窗 `SkyUltra WpK Mouse Target`（600×400 @ 300,200），PS 核对 `WindowFromPoint(420,300)` 的顶层标题 == 该靶窗才 `mouse_event(LEFTDOWN)` 只发 down；2.6 s 后 `mouse_event(LEFTUP)`。期间日志**没有** `watchdog: auto-releasing … mouse …` —— 因为中继出的硬件级 down 立刻触发上面的 ResetAll（O-9），虚拟左键没有悬挂（被提前释放），不是看门狗路径。字面 1.5 s 看门狗日志在该后端下到不了（需 O-9 修掉或 VHF 后端）。

---

## 6. 验收走查（`docs/plan/acceptance-status.md` 已按此改判）

机械统计：✅ 13 · 🟢 34 · 🟡 9 · ❓ 4 · ⚪ 0 · ⛔ 3 = 63（已用脚本按状态列重数并与汇总表核对）。

| 编号 | 变化 | 依据（本轮） |
|---|---|---|
| A1 A2 A19 A20 A21 A45 A41 A46 A53 A23 | 只补真实驱动证据（判定不变） | §3 表；`wpK_01/02/03`；`control_pipe_test 46/46` |
| A16 | 补注（仍 🟢） | 「就绪」实测（§2.3）；「未装」基线（§2.1）；「已安装未激活」「版本不匹配」造不出 → 未验 |
| A17 | 补注（仍 🟡） | 当前脚本 dll/exe 用 `Confirm-RecordableSignature` → O-1 静态必败点已不在；真实 UAC 安装按约束未跑 |
| A28 | ⚪ → 🟢 | §3 镜像识别：tracking/KernelBlockedBlank/`protected=1`/untracked |
| A30 A31 | ⚪ → ❓ | 降级模式无可见镜像窗（`mirrored=0`），只代码在 |
| A32 | ⚪ → 🟢 | 面板/管道关镜像 → `mirror: clear requested`；WP-E harness 0.25 s 归 0；`untracked → protected=0` |
| A33 | ⚪ → 🟢 | `inspect_windows` 无自身窗；Tester 运行期无 protected≥1 行；WP-E 排除表实时生效 |
| A34 | 🟡 → 🟢 | §4.1（`LLMHF_INJECTED` + `hDevice=0` + 靶窗收到；`mode=off`）；Tester 自己的 UI 标签未目视 |
| A35 | 仍 🟡 | §4.2 洗成硬件事件成立 + `vhidRelay` 增量；但 §4.3 ① 靶区没落中 ② ResetAll 反弹 ③ Tester 标签/时延未测 |
| A36 | ❓ → 🟡 | 字母 A / LSHIFT 经中继到达真设备 `hDevice=0x10045` / 修饰位 `0x2`；组合键/IME/Unicode/媒体键未测 |
| A37 | ❓ → 🟡 | §5：无悬挂（由 ResetAll 提前释放），1.5 s 看门狗日志走不到 |
| A38 | ❓ → ✅ | §5：`watchdog: … keyboard mod=0x2 after 3.0s idle` |
| A39 | ❓ → 🟡 | 非注入 button-down + virtual_held → ResetAll 实际触发（中继输出的 down 触发，4.4 ms）；真实物理点击对照未做 |
| A43 | ❓ → 🟡 | §4.3 O-8 漂移实据；20 点/多屏未做 |
| A44 | ❓ → 🟡 | 修饰位 `0x2` 实测；32 键并发/多修饰/扩展键未测 |
| O-1 | 补 R5 复核 | 见上；脚本非本轮改 |
| O-8 O-9 | 新增 | §4.3 |

**未验证 / 没做的**：A17 真实 UAC 安装（约束：不做 UAC 驱动安装/卸载）、A18 真实卸载、A40 物理 Esc 复位（没找到安全的非注入 Esc 造法）、A42 物理事件矩阵、A60 重复全新安装、A47/A48 外部截屏对比、A49 Tester 的「模拟软件点击」（`synth_click` 本构建禁用）、A25 打开日志文件（会抢焦点）、A10/A11/A12 的三态逐项实点（本轮没重复做）、A22 五态逐词截图、A30/A31 可见镜像、A36 其余键盘项、A43 多屏/20 点、A44 并发 32 键。探针的 `hookKbdEvents` 计数等探针自身细节未再深究。

---

## 7. 回归

| 检查 | 结果 |
|---|---|
| `cd skyultra && ./build.sh` | exit 0：`check_driver_pkg: OK` → `rustc winbridge.dll` → `rattle SkyUltra.exe`（`patched subsystem 3 -> 2`）→ `SkyUltraTester.exe up to date` → `dist/scripts` → `make_driver_manifest … sha256=AD03…` → `extract_interception_dll … sha256=AB88…` → `verify_dist: OK (19 checks)`（含两个 exe `--self-test`） |
| `./dist/SkyUltra.exe --self-test` | `PASS 128/128`（含 `driver_pkg 6/6`） |
| `rustc --test --edition 2021 src/winbridge/lib.rs` → 运行 | **56 passed; 0 failed** |
| `python -I tools/verify_dist.py`（build 内） | 19 项 OK（新增 4b dll 哈希） |
| `python -I tools/control_pipe_test.py --reg-key 'Software\SkyUltraWpK'`（真实后端实例） | `RESULT: 46 passed, 0 failed` |
| 再跑 `./build.sh`（幂等；vhid.rs 改完后） | `winbridge.dll` 重建 → `SkyUltra.exe` 重建 → 其它 up to date / `extract_interception_dll: up to date` / `verify_dist: OK (19 checks)` |

---

## 8. 清理

- `HKCU\Software\SkyUltraWpK` 已删（`Test-Path` → `False`）；`HKCU\Software\Skypro` 未动；`%ProgramFiles%\Skypro` / `%ProgramData%\Skypro` 未创建。
- `%TEMP%\skyultra_wpk`（探针脚本、job 文件、中间日志）已删；证据已拷到 `skyultra/verify/`。
- 进程：`Get-Process SkyUltra,SkyUltraTester,VhidProbe` 空；`*WpK*` / `*WDA Probe*` 窗口 0 个。
- 未做 UAC、未装/卸驱动、未重启。注册表除测试键外无写入（测试键位于 `HKCU\Software\SkyUltraWpK`，原已不存在）。

---

## 9. 交 lead 的

- **已闭环**：真实 Interception 驱动路径端到端（`vhid_ok=1` 起）已实测；打包补上 `dist/driver/interception.dll`（build + verify 守卫）；A16/A19/A20/A21/A23/A28/A32/A33/A34/A38/A41/A45/A46/A53 等补了实机证据。
- **两个新发现（未改，各需一次裁决）**：
  - **O-8**：中继指针在缩放屏（150% DPI）上坐标漂移（hook 物理坐标 vs `GetCursorPos/SetCursorPos` 虚拟化坐标）→ A35「落靶区」不成立、A43 漂移；PR17 同代码。
  - **O-9**：中继出的硬件级事件被自家 hook 认作物理输入 → 非注入 button-down 立即 ResetAll（单击仍送达、拖拽截断、A37 鼠标看门狗日志走不到）；PR17 同语义。
- **待判/待修**：A17 真实 UAC 安装（O-1 静态点已被别的改动修掉，脚本非本轮改）；A18 真实卸载；可见镜像（A30/A31）仍受平台限制；A40/A42/A47–A49/A60 未测。
- 一句话：真实驱动那条路现在是通的、可复现的；剩下的是 150% DPI 坐标（O-8）与自反弹（O-9）两个「与 PR17 同源」的行为问题，要不要修请你定。
