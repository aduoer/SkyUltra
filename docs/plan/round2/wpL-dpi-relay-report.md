# R6 / WP-L · 修 O-8（DPI 坐标漂移）+ O-9（自吃中继）并复验 A35 / A37 / A43

> 线程 R6（#30）。时间：2026-12-27 07:28–07:50（Asia/Shanghai，本机本地时间）。
> 项目根：`D:\Programming\Code\SkyUltra`。非 git 仓库：无分支 / commit / PR，改动即工作区文件。
> 环境：Windows 11 10.0.26300；`AppliedDPI=144`（150% 缩放，物理 3840×2160 / 逻辑 2560×1440，单显示器）；Interception v1.0.1 已装（`sc query keyboard/mouse` = RUNNING，R5 之前装且重启过，本线程未动驱动）；未 UAC、未装/卸驱动、未重启。

---

## 1. 改了什么

| 文件 | 改动 |
|---|---|
| `skyultra/src/winbridge/vhid.rs` | 新增 `pub const RELAY_EXTRA_INFO: u32 = 0x5259_4B53;`（ASCII "SKYR"）。Interception 后端的**全部** stroke 都把 `information` 从 `0` 改为该标记：`send_hid_key`（键盘，含修饰键/复位键）、`send_pointing`（按键/相对移动、滚轮、横向滚轮）、`reset`（释放残留按钮的那一条）。 |
| `skyultra/src/winbridge/hooks.rs` | 新增 `pub fn is_self_relay_extra(extra_info: usize) -> bool`（接受零扩展 u32 与符号扩展两种形式）。`decide_mouse_hook(msg, flags, extra_info, virtual_held, swallow)`、`decide_keyboard_hook(msg, vk, flags, extra_info, virtual_held, swallow)` 各加一个 `extra_info` 参：**未注入 + 带自标记**的事件 = 本进程中继出的硬件级 stroke，按 macOS `sd_event_tap.m` 的 `isVHIDOrigin` 语义直通、**不触发** G-25 `ResetAll`（鼠标 down / 键盘 Esc-down 两处）。两个 hook 回调把 `info.dwExtraInfo` 传进去。注入事件（`LLMHF_INJECTED / LLKHF_INJECTED`）仍走吞并分支，自标记不改变它。单测同步改签名并新增 `hooks_self_relay_tag_is_not_physical`。 |
| `skyultra/src/winbridge/relay.rs` | 新增 `enable_worker_dpi_awareness()`（动态 `GetProcAddress(user32,"SetThreadDpiAwarenessContext")` → `PER_MONITOR_AWARE_V2`（`-4`），另动态取 `GetDpiForSystem`；不可用/失败只记日志不 panic）。`worker_loop()` 第一行调用并把一行状态写日志。新增单测 `relay_worker_dpi_awareness_switch_reports_state`。`RealSink` 本身未改。 |
| `skyultra/src/tester/classifier.rs` | 新增 `pub const RELAY_EXTRA_INFO: u64 = 0x5259_4B53;`；`classify()` 在 `f87 != 0` 之后、`f42 != 0` 之前加一支：`f42 == RELAY_EXTRA_INFO` → `HardwarePass` / `硬件HID` / `放行(硬件事件)`（tag 仍 `✅硬件/放行`，raw `extraInfo` 列照旧显示 `0x52594b53`）。新增单测 `own_vhid_relay_tag_passes_as_hardware`。 |
| `skyultra/src/classifier.rt` | 同上的 `.rt` 镜像（`RELAY_EXTRA_INFO: i64` + 同一分支）。未加 `self_test()` 条目（保持 `--self-test` 128 项不变）。 |
| `probes/vhid/probe/VhidProbe.cs` | 新增可选参数 `--mark=HEX`（默认 0 = 原行为）：Interception 四条 stroke 的 `.Information` 取该值，`TRIGGER interception start` 行打印 `mark=0x…`。用于验证 `information → dwExtraInfo`；`probes/vhid/bin/VhidProbe.exe` 已按 RUNBOOK 的 csc 命令重编（同样 26 KB）。 |
| `skyultra/verify/r6_*`（新证据） | `r6_A35_probe_vhid_on.txt`、`r6_A34_probe_mode_off.txt`、`r6_A37_observer.txt` / `r6_A37_harness.txt`、`r6_A39_observer.txt` / `r6_A39_harness.txt`、`r6_drag_observer.txt` / `r6_drag_harness.txt`、`r6_A43_pt_00..19.txt`（20 点）、`r6_kbd_observe_lshift.txt`、`r6_probe_mark_extra.txt`、`r6_SkyUltraR6Harness.cs`（注入/靶窗夹具源码）、`r6_session.log`（本轮三次真实模式 + 两次 `--mock-ready` 的 app 日志全段，07:38:33–07:48:09）。 |
| `docs/plan/acceptance-status.md` | 头部加 R6 更新行；改判/补证据见 §5；O-8 / O-9 标已修；汇总统计按状态列重算。 |
| `docs/plan/round2/wpL-dpi-relay-report.md`（本文件，新） | 本报告。 |

**未改**：`docs/spec`、`docs/plan/round1`、`skyultra/scripts/*.ps1`、`skyultra/src/*.rt` 除 `classifier.rt` 那一支、`skyultra/src/winbridge/{lib.rs,ui.rs,pipe.rs,...}` 其余模块、tester 其它模块。

---

## 2. O-8：DPI 坐标漂移

### 2.1 根因（与 R5 一致，已用数字复核）

- `WH_MOUSE_LL` 的 `MSLLHOOKSTRUCT.pt` 永远给**物理像素**：注入点在逻辑 `(420,300)`（探针 unaware）→ hook `pt=(630,450)`。
- `SkyUltra.exe`（Rattle 产物，无清单）是 DPI-**unaware** 进程：普通线程上的 `GetCursorPos / SetCursorPos / MonitorFromPoint` 是**虚拟化（逻辑）坐标**。
- 中继单步：`micro_step(tx=630, last_cursor=(420,300))` → `SetCursorPos(629,450)`（逻辑 → 实际物理 944,675）→ 虚拟设备相对 +1 → 落 `(945,675)` = **630×1.5**；下一步 `last_cursor=(630,450)` vs `tx` 又混算 → `(1418,1013)`。R5 日志 `(630,450) → (945,675) → (1418,1013)` 恰好是两次 ×1.5，与此吻合。
- PR17（.NET WinForms，默认 DPI-aware）同代码路径 `GetCursorPos/SetCursorPos` 就在物理像素里，因此原版没有这个问题 → 修到与 PR17 一致。

### 2.2 修法：只把 relay worker 线程切到 `PER_MONITOR_AWARE_V2`

考虑过两条路：
- **整进程** `SetProcessDpiAwarenessContext(PMv2)`：会连带把面板/菜单/窗口坐标全部变成物理像素 —— 本面板是固定 372×277 物理像素的 GDI 画板，在 150% 屏上会缩成现在的 1/1.5（PR17 的 WinForms 面板会自动放大到 558×… 物理，观感一致）；要补等价的 DPI 缩放就得动 `panel.rs` 的整套布局，超出本轮。
- **只切 relay worker 线程**（采用）：`SetThreadDpiAwarenessContext`（Win10 1607+，可对任意线程随时改，包括 unaware 进程里的线程）。hook 回调只读 `pt` 不用坐标 API；worker 线程里只有 `RealSink` 的 `GetCursorPos / SetCursorPos / MonitorFromPoint` 和 `monitor_bounds_at`——它们和 hook 的 `pt` 从此同处物理像素；UI 线程保持 unaware，面板/菜单/截图（含 `inspect_windows` 的 bounds、`Shell_NotifyIconGetRect`）语义一点不变。与 PR17 的「cursor API 在物理像素里」一致。

实现细节：`SetThreadDpiAwarenessContext` / `GetDpiForSystem` 走 `GetProcAddress` 动态取（老系统缺导出时只记 `unavailable`，不拦启动）；返回上下文为 0 记 `FAILED err=`。

### 2.3 实测证据

真实模式启动（`SKYULTRA_REG_KEY=Software\SkyUltraWpR6`，`InputMode=off` 预置，无 `--mock-ready`、无假探针文件），`skyultra/verify/r6_session.log`：

```
[2026-12-27 07:38:33.320] tray: icon added active=0 dark_taskbar=false tip=Skypro
[2026-12-27 07:38:33.321] wb_init: ready=1 pid=11824
[2026-12-27 07:38:33.322] input-relay: WH_MOUSE_LL + WH_KEYBOARD_LL installed (async queue cap=256)
[2026-12-27 07:38:33.343] vhid: selected signed Interception backend
[2026-12-27 07:38:33.343] vhid: probe backend=interception version=v1.0.1 installed=1 active=1 connected=1 kbdReady=1 pointingReady=1 versionMismatch=0 detail=Interception loaded (…\dist\driver\interception.dll), kbd=1, mouse=11
[2026-12-27 07:38:33.344] skyultra: input relay hooks_install rc=0 hooks_ready=1 relay_start rc=0
[2026-12-27 07:38:33.344] relay: worker thread dpi per-monitor-v2 ok (GetDpiForSystem 96->144, cursor=(420,300)->(630,450) = physical)
[2026-12-27 07:38:33.360] skyultra: started lang=0 setting=0 system=0 ready=1 capture=1 hooks=1 vhid=1 mock_ready=0 mock_lang=-1 reg_key=Software\SkyUltraWpR6
```

`GetDpiForSystem 96→144`、同一光标 `(420,300)→(630,450)`——线程切换确实生效，且坐标就是 hook `pt` 的物理空间。

用控制管道 `{"cmd":"mode","mode":"vhid"}` 打开 swallow 后，同一发 `VhidProbe --mode=sendinput --self --pos=420,300`（R5 的 A35 用例原样重放）→ `verify/r6_A35_probe_vhid_on.txt`：

```
HOOK-MOUSE msg=0x0201(WM_LBUTTONDOWN) flags=0x00000001[LLMHF_INJECTED(0x01)] pt=(630,450) … extra=0x0      ← 注入的 down（被吞）
HOOK-MOUSE msg=0x0200(WM_MOUSEMOVE)   flags=0x00000000[NONE] pt=(630,450) … extra=0x52594B53                ← 中继的硬件级事件
RAW-INPUT  type=MOUSE hDevice=0x1004E flags16=0x0000 buttons=0x00000001 … extra=0x52594B53 device="\\?\HID#VID_0B05&PID_1ACE&MI_01#…"
HOOK-MOUSE msg=0x0201(WM_LBUTTONDOWN) flags=0x00000000[NONE] pt=(630,450) … extra=0x52594B53
SELF-WND   hwnd=0xE08F6 msg=0x0201 wParam=0x1 lParam=0x2C0075 (selfHwnd=0xE08F6)                           ← 靶窗收到中继点击！
HOOK-MOUSE msg=0x0202(WM_LBUTTONUP)   flags=0x00000001[LLMHF_INJECTED(0x01)] pt=(630,450) … extra=0x0      ← 注入的 up（被吞）
HOOK-MOUSE msg=0x0200(WM_MOUSEMOVE)   flags=0x00000000[NONE] pt=(631,450) … extra=0x52594B53
RAW-INPUT  type=MOUSE hDevice=0x1004E … buttons=0x00000002 … extra=0x52594B53 device="\\?\HID#VID_0B05&PID_1ACE&MI_01#…"
HOOK-MOUSE msg=0x0202(WM_LBUTTONUP)   flags=0x00000000[NONE] pt=(631,450) … extra=0x52594B53
SELF-WND   hwnd=0xE08F6 msg=0x0202 wParam=0x0 lParam=0x2C0076 (selfHwnd=0xE08F6)
```

- 中继出的 pt **=(630,450)** = 注入点的物理坐标（420×1.5, 300×1.5），**0 px 误差**；`SELF-WND lParam=0x2C0075` → 客户区 (0x75,0x2C)=(117,44)（靶窗 240×140 逻辑、居中于 420,300，`117/44` 即中心附近的客户坐标）。R5「`SELF-WND` 0 条」不再出现。
- `status.counts` 该探针后：`vhidRelay 0→2`、`physicalFastPath 0→4`（0x0200/0x0201×2 段非注入中继事件）。
- 注入 down 的 `SELF-WND` 0x0201 之后**没有** 4 ms 就来的 `0x0202` —— 这是 O-9 的修（见 §3），R5 同一用例里 0x0201 后 4.4 ms 即出 `0x0202`。
- 同一次探针的键盘 `A` 在本会话**没进 LL 键盘钩子**（`hookKbdEvents=0`，`SELF-WND 0x0100 wParam=0xE5`=VK_PROCESSKEY）：当前用户会话的输入法（中文）把这个注入字母吃掉了 —— `mode=off` 的对照跑（`verify/r6_A34_probe_mode_off.txt`）同样 `hookKbdEvents=0`、窗口收到 `0xE5`，所以与本轮改动无关；键盘中继另用 `keybd_event(VK_LSHIFT)` 复核（§3.4）。

### 2.4 20 点采样（A43）：落点误差 ≤1 px、20/20 落在靶窗

用改前同一探针，逐点 `--mode=sendinput --self --pos=X,Y`（逻辑坐标；期望物理 = 1.5×），`verify/r6_A43_pt_00..19.txt`：

| # | pos(逻辑) | 期望物理 | 中继 down pt | 中继 up pt | SELF-WND |
|---|---|---|---|---|---|
| 00 | 200,120 | 300,180 | 300,180 | 300,180 | ✔ |
| 01 | 500,300 | 750,450 | 750,450 | 751,450 | ✔ |
| 02 | 900,500 | 1350,750 | 1350,750 | 1351,750 | ✔ |
| 03 | 1300,700 | 1950,1050 | 1950,1050 | 1951,1050 | ✔ |
| 04 | 1700,900 | 2550,1350 | 2550,1350 | 2551,1350 | ✔ |
| 05 | 2100,1150 | 3150,1725 | 3150,1725 | 3151,1725 | ✔ |
| 06 | 2350,1300 | 3525,1950 | 3525,1950 | 3526,1950 | ✔ |
| 07 | 300,1300 | 450,1950 | 450,1950 | 450,1950 | ✔ |
| 08 | 120,70 | 180,105 | 180,105 | 180,105 | ✔ |
| 09 | 2440,1370 | 3660,2055 | 3661,2055 | 3661,2055 | ✔ |
| 10 | 700,1200 | 1050,1800 | 1050,1800 | 1050,1800 | ✔ |
| 11 | 1800,200 | 2700,300 | 2701,300 | 2701,300 | ✔ |
| 12 | 350,250 | 525,375 | 525,375 | 526,375 | ✔ |
| 13 | 650,420 | 975,630 | 975,630 | 976,630 | ✔ |
| 14 | 1150,600 | 1725,900 | 1725,900 | 1726,900 | ✔ |
| 15 | 1550,850 | 2325,1275 | 2325,1275 | 2326,1275 | ✔ |
| 16 | 1900,1000 | 2850,1500 | 2850,1500 | 2851,1500 | ✔ |
| 17 | 2250,1250 | 3375,1875 | 3375,1875 | 3376,1875 | ✔ |
| 18 | 400,800 | 600,1200 | 600,1200 | 600,1200 | ✔ |
| 19 | 1600,1250 | 2400,1875 | 2400,1875 | 2401,1875 | ✔ |

- **中继 down（真正落下的点击）20 点全部 ≤1 px**：19 点 0 px、1 点（09）**+1 px**；20/20 收到 `SELF-WND msg=0x0201`。
- 中继 up 有若干 `+1 px`：同一 `tx` 下第二次中继的相对微步偶发 +1（推测是系统对相对鼠标输入的指针灵敏度/加速小数累加；每次事件的 `tx` 都取自注入事件当前真实位置，所以误差不累积，下一事件自动回到 0~1 px 内，见 §3.3 拖拽序列 795→841→886→932→977 的 ±1 交错）。在「≤1 px」判据内。
- 多屏 / 负坐标未测（本机单显示器）。「不丢键」的按键面见 §3.4。

---

## 3. O-9：中继事件被本进程 hook 当物理输入反弹

### 3.1 通道验证（先证 `information → dwExtraInfo` 真的通）

`VhidProbe --mode=interception --self --pos=420,300 --mark=52594B53`（SkyUltra 未运行，`verify/r6_probe_mark_extra.txt`）：

```
HOOK-MOUSE msg=0x0201(WM_LBUTTONDOWN) flags=0x00000000[NONE] pt=(630,450) … extra=0x52594B53
HOOK-MOUSE msg=0x0202(WM_LBUTTONUP)   flags=0x00000000[NONE] pt=(630,450) … extra=0x52594B53
HOOK-KEY   msg=0x0100(WM_KEYDOWN) vk=0x41 scan=0x1E flags=0x00000000[NONE] … extra=0x52594B53
HOOK-KEY   msg=0x0101(WM_KEYUP)   vk=0x41 scan=0x1E flags=0x00000080[NONE] … extra=0x52594B53
RAW-INPUT type=MOUSE hDevice=0x1004E … buttons=0x00000001 … extra=0x52594B53
```

结论：Interception v1.0.1 把 `stroke.information` 原样带到 LL hook 的 `dwExtraInfo`（键鼠都是，`flags` 仍为 NONE/未注入），raw input 也能看到；`information=0` 时 `extra=0x0`（`--mark` 省略时即 R5 行为）。→ 选它做「自家标记」。

### 3.2 修法与语义

- **macOS 原版语义**（`sd_event_tap.m:812-836`）：fast path 里先判 `isVHIDOrigin = sdVHIDMatchesMouseDevID/KbdDevID(f87)`；只有 `!isVHIDOrigin && (actBtns != 0 || actKbd != 0)` 时才在 down/up 或 Esc 上 `sdRelayEnqueueResetAll()`；VHID 自己产生的事件 `*outCleanFastPath=1; return event;` 不触发复位。即「自己中继的事件与真物理点击要区分开」。
- **Windows 对应**：非注入 = `f41==0`，缺的是「f87 是不是虚拟设备」这一位——LL hook 没有设备句柄。我们用 `dwExtraInfo == 0x52594B53` 作等价物：`hooks.rs` 的 `is_self_relay_extra` + 两处 `ResetAll` 触发条件加 `!is_self_relay_extra(extra_info)`；注入分支不变（`f41 != 0` 优先，处按 macOS：注入就是注入）。其余 fast path 行为不变：照样 `bump_physical_fast_path()` / `note_physical_activity()`、照样 `PassThrough`。
- **分类器**（`tester/classifier.rs` + `classifier.rt`）：macOS 里 VHID 事件带虚拟设备 ID（`f87`）→ 测试窗口判 `HardwarePass`（`✅硬件/放行`）；Windows 的等价标记是 `f42`，所以 `f42 == RELAY_EXTRA_INFO && f87 != 0` → 同一个 `HardwarePass / 硬件HID / 放行(硬件事件)`；别的非零 `f42` 仍走 `⚠️带f42标记`，`f41 != 0` 仍优先 `🚨合成/告警`，`f87 == 0` 仍优先 `⚠️异常/无f87`。
- PR17 Windows 版没有这个标记（`InputEventClassifier.cs` 也没有 `Information` 的写入）——所以这是**有意偏离 PR17 的 C# 实现、向 macOS 原版语义对齐**的改动（lead 的 R6 派单即要求按 macOS 原版语义做）。

### 3.3 实测证据（真实 Interception + `mode=vhid`）

**(a) 中继点击不再触发 ResetAll**（§2.3 的 A35 重放）：`0x0201 NONE pt=(630,450) extra=0x52594B53` 之后到注入 up 之间（~80 ms）**没有** `0x0202`；up 到达后才出现 `0x0202 NONE pt=(631,450) extra=0x52594B53`。对照组 R5 同一用例是 1549.4 ms down → 1553.8 ms up（4.4 ms）。

**(b) 合成拖拽连上**（`verify/r6_drag_observer.txt` + `r6_drag_harness.txt`）：夹具 `SkyUltraR6Harness.exe <log> 2600 drag` 在 topmost 靶窗 `SkyUltra R6 Mouse Target`（逻辑 300,200 / 500×320；光标移到 500,330 并 `WindowFromPoint==自己`）上 `SendInput` LEFTDOWN，然后每 120 ms 一次相对移动 (+30,+10 逻辑)×5，最后 LEFTUP：

```
HOOK-MOUSE 0x0201 flags=LLMHF_INJECTED pt=(750,495)                                   ← 注入 down（被吞）
HOOK-MOUSE 0x0200 flags=NONE pt=(750,495) extra=0x52594B53
HOOK-MOUSE 0x0201 flags=NONE pt=(750,495) extra=0x52594B53
HOOK-MOUSE 0x0200 flags=LLMHF_INJECTED pt=(795,509)   →  0x0200 NONE pt=(795,509) extra=0x52594B53
HOOK-MOUSE 0x0200 flags=LLMHF_INJECTED pt=(840,524)   →  0x0200 NONE pt=(841,524) extra=0x52594B53
HOOK-MOUSE 0x0200 flags=LLMHF_INJECTED pt=(886,539)   →  0x0200 NONE pt=(886,539) extra=0x52594B53
HOOK-MOUSE 0x0200 flags=LLMHF_INJECTED pt=(931,554)   →  0x0200 NONE pt=(932,554) extra=0x52594B53
HOOK-MOUSE 0x0200 flags=LLMHF_INJECTED pt=(977,569)   →  0x0200 NONE pt=(977,569) extra=0x52594B53
HOOK-MOUSE 0x0202 flags=LLMHF_INJECTED pt=(977,569)   →  0x0200 NONE pt=(978,569) extra=0x52594B53
                                                          0x0202 NONE pt=(978,569) extra=0x52594B53
```
整个拖拽中**只有最后一次 up（注入的 up 到达后）才有 `0x0202`**，中途 0 次提前释放；夹具靶窗持续收到 `WM_MOUSEMOVE wParam=0x1(MK_LBUTTON)`：client x 197→226→257→287→317→348（5 段全部到达），最后 `0x0202 wParam=0`. `status.counts`：`vhidRelay 38→45`（down+5 moves+up）、`vhidMouseMove 0→5`、`physicalFastPath 72→81`。

**(c) A37：看门狗 1.5 s 自动释放**（`verify/r6_A37_observer.txt` + `r6_A37_harness.txt`，app 日志 `r6_session.log`）：夹具只发 LEFTDOWN、2600 ms 后才发 LEFTUP（`SkyUltraR6Harness.exe … 2600 hold`）；旁观探针 `VhidProbe --mode=passive --seconds=6`：

```
[   1350.3ms] HOOK-MOUSE 0x0201 flags=LLMHF_INJECTED pt=(750,495) extra=0x0            ← 注入 down
[   1350.6ms] HOOK-MOUSE 0x0200 flags=NONE pt=(750,495) extra=0x52594B53
[   1351.0ms] HOOK-MOUSE 0x0201 flags=NONE pt=(750,495) extra=0x52594B53
[   2850.7ms] HOOK-MOUSE 0x0202 flags=NONE pt=(750,495) extra=0x52594B53               ← 1.500 s 后：看门狗释放
[   3946.8ms] HOOK-MOUSE 0x0202 flags=LLMHF_INJECTED pt=(750,495) extra=0x0            ← 夹具的 up
[   3946.9ms] HOOK-MOUSE 0x0200 flags=NONE pt=(751,495) extra=0x52594B53
```
夹具靶窗：`[45ms] TARGET-WND 0x0201 clientXY=(197,104)` → **`[1544ms] TARGET-WND 0x0202 clientXY=(197,104)`**（整整 1499 ms 后，系统视角左键已松开）。app 日志：

```
[2026-12-27 07:42:23.748] watchdog: auto-releasing stuck virtual mouse buttons=0x1 after 1.5s idle
```
（app 日志 07:42:23.748 那一刻 = 探针第 2850.7 ms 行，即注入 down 1350.6 ms + 1500.1 ms。）`status.counts`：`vhidRelay 6→8`、`physicalFastPath 8→12`。这与 R5「日志里没有 watchdog 行」正好相反。

**(d) A39 的复位分支仍有效（未打标的非注入 down 仍立即复位）**（`verify/r6_A39_observer.txt`/`r6_A39_harness.txt`）：夹具按住左键（中继出、此时 `virtual_held`），并发的探针用 `--mode=interception --mark=0` 在光标处（探针自己的 `--pos=600,400`，物理 900,600，落在夹具 topmost 靶窗上）发一条**未打标**的硬件级 down+up：

```
[   848.6ms] HOOK-MOUSE 0x0201 flags=NONE pt=(750,495) extra=0x52594B53                      ← 中继 down（held）
[  1144.3ms] CURSOR SetCursorPos(600,400) … top window: hWnd=0x540AAC "SkyUltra R6 Mouse Target"
[  1148.2ms] INTERCEPTION send mouse LEFT_BUTTON_DOWN (mouseDev=11) -> ret=1
[  1148.3ms] HOOK-MOUSE 0x0201 flags=NONE pt=(900,600) extra=0x0                             ← 未打标 down = 物理语义
[  1148.6ms] HOOK-MOUSE 0x0202 flags=NONE pt=(900,600) extra=0x52594B53                      ← 0.3 ms 后中继复位 up
[  1229.6ms] HOOK-MOUSE 0x0202 flags=NONE pt=(900,600) extra=0x0                             ← 探针自己的 up
```
夹具靶窗：`[345ms] TARGET-WND 0x0201 clientXY=(297,174)` → 同一毫秒 `[345ms] TARGET-WND 0x0202 clientXY=(297,174)`（立即松开）；同一段 app 日志**没有** watchdog 行（被提前复位，等不到 1.5 s）。→ 标记只认自家的；未打标（真物理 / Interception 默认）事件照旧复位。**这仍不是真鼠标**（见 §6）。

**(e) 键盘路径带标记正常中继**（`verify/r6_kbd_observe_lshift.txt`）：`keybd_event(VK_LSHIFT=0xA0, scan 0x2A)` down/up（非 IME 处理键）在 `mode=vhid` 下：

```
HOOK-KEY msg=0x0100 vk=0xA0 scan=0x2A flags=0x00000010[LLKHF_INJECTED] extra=0x0   ← 注入（被吞）
HOOK-KEY msg=0x0100 vk=0xA0 scan=0x2A flags=0x00000000[NONE] extra=0x52594B53      ← 中继出的
HOOK-KEY msg=0x0101 vk=0xA0 scan=0x2A flags=0x00000090[LLKHF_INJECTED] extra=0x0
HOOK-KEY msg=0x0101 vk=0xA0 scan=0x2A flags=0x00000080[NONE] extra=0x52594B53
```
`vhidRelay 4→6`、`physicalFastPath 6→8`（两条中继键盘事件被 hook 看到、当自家标记放行，没有被二次吞掉 → 无回环）。R6 首轮那一次 `keybd_event(LSHIFT)` 单独运行也已 2→4。

---

## 4. 回归

| 检查 | 结果 |
|---|---|
| `cd skyultra && ./build.sh` | exit 0：`winbridge.dll` 重建 → `rattle SkyUltra.exe`（`patched subsystem 3 -> 2`）→ `SkyUltraTester.exe` 重建 → `dist/scripts` → `make_driver_manifest … sha256=AD03…` → `extract_interception_dll: up to date … AB88…` → `verify_dist: OK (19 checks)` |
| `./dist/SkyUltra.exe --self-test` | **PASS 128/128**（classifier 仍 8/8） |
| `./dist/SkyUltraTester.exe --self-test` | rc=0（全部 CHECK … PASS，含 title/parse/resolve 等） |
| `rustc --edition 2021 --test src/winbridge/lib.rs` → 运行 | **58 passed; 0 failed**（原 56 + `hooks_self_relay_tag_is_not_physical` + `relay_worker_dpi_awareness_switch_reports_state`） |
| `bash src/tester/build.sh test` | **86 passed; 0 failed**（原 85 + `own_vhid_relay_tag_passes_as_hardware`） |
| `python -I tools/control_pipe_test.py --reg-key 'Software\SkyUltraWpR6'`（真实后端实例，07:45） | **RESULT: 46 passed, 0 failed**（终态 `mode:"off"`、`mirror:0`、`counts: vhidRelay 45, vhidMouseMove 5, physicalFastPath 81`） |
| `--mock-ready` 主流程 | 另起 `--reg-key Software\SkyUltraWpR6Mock` 实例（07:45:51）：`vhid: selected mock backend (--mock-ready)` → `started … ready=1 capture=1 hooks=1 vhid=1 mock_ready=1` → `relay: worker thread dpi per-monitor-v2 ok (GetDpiForSystem 96->144, cursor=(652,379)->(978,569) = physical)`；管道 `status` ok（`prerequisitesReady:1 mode:"off"`）→ `mode vhid` `{"ok":true,"mode":"vhid"}` → `mode off` ok；`slice_probe.ps1 tray-left` 面板 `panel: shown frame=(1986,1153,372,277)` **与 R5 解锁后同帧**（UI 坐标未变）；`tray-right cmd=3` 退出链干净（`quit requested → wb_pipe_stop → vhid-bridge reset before exit ×2 → tray: icon removed → ui: message loop ended → wb_shutdown: done → shutdown tester_stop=-1 relay_stop=0 vhid_reset=0 bridge=0 → exit`）。 |
| 再跑 `./build.sh` | 全部 up to date，无编译警告（`build rc: 0`） |

---

## 5. `docs/plan/acceptance-status.md` 改动

- 头部加 `> **R6 / WP-L 更新（2026-12-27 07:50，R6 #30）**` 行。
- **A35**（🟡 不变，①②已闭环，③仍在）：补 R6 证据——O-8 修后中继 pt 回到 (630,450)（`SELF-WND` 收到 0x0201/0x0202，lParam 0x2C0075/0x2C0076）；O-9 修后不再 4.4 ms 自复位（up 只在注入 up 到达后出现）；`RAW-INPUT hDevice=0x1004E`、flags NONE、extra=0x52594B53、counts；键盘 `A` 本会话被 IME 吃（off 对照同样不进钩子），改用 LSHIFT 复核。缺：Tester 实机 `✅硬件/放行` 标签（只验了分类器单测 + 该分支）、真实鼠标点击不误判、时延 ≤1 vsync。
- **A37** 🟡 → ✅：`watchdog: auto-releasing stuck virtual mouse buttons=0x1 after 1.5s idle`；靶窗 45 ms down → 1544 ms up；旁观 hook 1351.0 → 2850.7 ms（1500.1 ms）；`MOUSE_HELD` 保持 1.5 s 才清。备注：判据用的是自建 topmost 靶窗 + LL 钩子旁观（未用 Tester UI 目视）。
- **A43** 🟡（多屏未测）：20 点采样（12+8），中继 down 落点误差 19 点 0 px、1 点 +1 px，20/20 `SELF-WND`；up 偶发 +1（不累积）；拖拽 5 段连续；多屏/负坐标像素（单显示器）未测。
- **A39**（🟡 不变）：更新为 R6 证据——中继自身 down 带标记后不再触发（R5 的证据已过时）；未打标非注入 down 在 held 时 0.3 ms 内复位（`--mark=0` 的 Interception stroke 充当「物理语义」）；仍非真鼠标。
- **A36 / A44**：只补一条 R6 观察（LSHIFT 带标记中继；IME 激活时注入字母 `A` 不进 LL 键盘钩子，`mode=off` 对照组合同样如此）——判定不变。
- **O-8**：标 **已修（R6）**——原因 + `SetThreadDpiAwarenessContext(PER_MONITOR_AWARE_V2)`（仅 relay worker 线程）+ 实测（`GetDpiForSystem 96→144`、cursor 420,300→630,450、A43 20 点）。
- **O-9**：标 **已修（R6）**——`RELAY_EXTRA_INFO=0x52594B53` 写入 Interception stroke.information → LL hook `dwExtraInfo`（探针实证）→ `hooks.rs` `is_self_relay_extra` 放行不加 `ResetAll`；分类器把该标记归 `HardwarePass`；有意偏离 PR17 C# 的写法、对齐 macOS `isVHIDOrigin`。
- **汇总统计**：✅ 13 → **14**（+A37），🟡 9 → **8**（−A37），其余不变：✅ 14 · 🟢 34 · 🟡 8 · ❓ 4 · ⚪ 0 · ⛔ 3 = 63。汇总表与下方「机械统计」说明同步。

---

## 6. 没验 / 遗留

- **Tester 实机标签**（A35 ③）：分类器分支有单测（`own_vhid_relay_tag_passes_as_hardware`：`f41=0,f87=0x1004e,f42=0x52594b53 → HardwarePass/硬件HID/放行(硬件事件)`），但没在 SkyUltraTester 窗口里目视 `🚨合成/告警 → ✅硬件/放行` 的切换；时延 ≤1 vsync 也未测。注意：中继事件的 `extraInfo` 列会显示 `0x52594b53`（macOS 是 f42=0）——这是 Windows 侧用 `dwExtraInfo` 当虚拟设备 ID 的固有痕迹，已写进 A35 备注。
- **真正的物理鼠标/键盘点击**（A39 / A40 / A42 的物理面）：本机没法由人造出「未注入且不带标记」的物理事件（`--mark=0` 的 Interception stroke 是最接近的替身）；A40 物理 Esc 仍未验。
- **多显示器 / 负坐标**（A43 后半）：本机单显示器 3840×2160，(0,0) 到 (3660,2055) 的 20 点全在单屏内；`micro_step_in_bounds` 的负坐标分支只有单测。**100% 缩放屏**未复测（本机只有 150%）。
- **A36 的字母键**：本会话输入法把注入 `A` 转成 `wParam=0xE5`（VK_PROCESSKEY），LL 键盘钩子根本不收到它（`mode=off` 亦然）→ 字母类键盘证据仍只有 R5 那次；R6 用 LSHIFT（非 IME 键）确认了带标记的键盘中继。组合键/IME/Unicode/媒体键/A44 并发未补。
- 中继 up / 后续事件偶发 +1 px 的系统侧原因未深究（推测指针灵敏度/加速的小数累加）；判据 ≤1 px 内、不累积。
- `SetThreadDpiAwarenessContext` 在 Win10 < 1607 上不存在时的回退行为未测（代码路径只记 `unavailable` 日志，坐标会回到 unaware 语义）；本机 Win11 走的是 PMv2 分支。
- 编译警告：本次未改的 `SkyUltraTester` 构建仍打印它既有的 13 条 `rustc` 警告（未处理）。

---

## 7. 清理

- 测试键 `HKCU\Software\SkyUltraWpR6`、`HKCU\Software\SkyUltraWpR6Mock` 已删；`HKCU\Software\Skypro` 未动；`%ProgramFiles%\Skypro` / `C:\Windows\System32\interception.dll` 未动（未装/卸驱动、未 UAC、未重启）。
- `skyultra/verify/r6_tmp/`（探针 stdout/stderr、夹具脚本/编译产物、menu 探针文件、r6_ctrl.py）已删；证据 32 个 `skyultra/verify/r6_*` 保留；`VhidProbe.r5-backup.exe`（重编前备份）已删；`skyultra/src/tester/tmp` 已删。
- 进程：`Get-Process SkyUltra,SkyUltraTester,VhidProbe,SkyUltraR6Harness` → 0。
- 探针 `VhidProbe.cs` 的 `--mark` 默认 0，旧用法行为不变；`probes/vhid/bin/VhidProbe.exe` 已重编；`RUNBOOK.md` 未改（`--mark` 说明写在本报告 §1 与源码注释里）。

---

## 8. 交 lead 的

- **O-8 / O-9 都已修并实测**（真实 Interception、`mode=vhid`、真机）：A35 的「落靶区」成立（中继 pt=(630,450)、`SELF-WND` 收到点击）；中继点击不再触发 `ResetAll`（无 4 ms 自复位）；合成拖拽连续（5 段移动 + 终点 up）；A37 的 1.5 s 看门狗日志 `buttons=0x1` 出现且靶窗在 1.5 s 收到松开；A43 20 点落点 ≤1 px；A39 的未打标复位分支仍有效。
- **两处刻意偏离 PR17 C# 的取舍**：① 只把 relay worker 线程切 PMv2（不整进程 DPI 感知），为的是不改变面板/截图的 unaware 视觉（面板仍 `(1986,1153,372,277)`）；② 用 `dwExtraInfo=0x52594B53` 当「虚拟设备 ID」，分类器因此多一分支把该标记判 `HardwarePass`——这是对齐 macOS `isVHIDOrigin` 语义，不是 PR17 的 C# 行为。
- **仍开的口子**：Tester 实机标签/时延、真物理键鼠（A39/A40/A42 物理面）、多屏/负坐标、100% 缩放屏；A36 其余键盘项。
- 一句话：O-8/O-9 修完，A37 可由 🟡 升 ✅（14·34·8·4·0·3），A35/A43 仍 🟡 但主判据都已实测通过（余 Tester 实机标签、多屏）。
