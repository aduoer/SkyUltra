# SkyUltra 架构与并行拆分

> 产出：`docs/plan/architecture.md`。配套：`docs/plan/rattle-notes.md`（构建/ABI/踩坑，本文引用它不再重复）、`docs/plan/gap-remediation.md`（PR17 差距逐项方案，G-xx / WP-x 编号来自那里）、`docs/plan/rattle-cheatsheet.md`（Rattle 语言与白名单）。
>
> **事实基准（2026-12-26 夜，Asia/Shanghai 读取/实跑）**：逐行读过 `skyultra/build.sh`、`skyultra/src/*.rt`（7 个）、`skyultra/src/winbridge/*.rs`（8 个）、`skyultra/tools/{patch_gui.py,slice_probe.ps1}`、`skyultra/experiments/*`（源码与产物）、`docs/plan/{gap-remediation,rattle-cheatsheet}.md`、`docs/spec/01`、`docs/spec/04`、`docs/spec/06`、`docs/spec/02`/`03`/`05` 的标题结构；实跑了 `./build.sh`、`dist/SkyUltra.exe` 两次（门槛/就绪）、`slice_probe.ps1`、`exp1_gui/exp3_ok/exp4b`、PE 头与导入/导出表解析。没读 `reference/`（PR17 源码本体，引用的 PR17 行号都转引自 `docs/spec/04` 与 `gap-remediation.md`）。
>
> 标注：**【代码】**＝读源码所得（带 `file:line`）；**【实测 12-26】**＝本次跑过；**【建议】**＝本文提出的设计，尚未实现。

---

## 1. 一图看全貌

```
skyultra/
├─ build.sh                 三步构建：rustc→winbridge.dll；rattle→SkyUltra.exe；patch_gui 改 GUI 子系统
├─ toolchain/               rattle.exe + rattle_host.dll + lib/{core,os,access,heap,global,alloc,std}.{rti,rtc,rto}
├─ src/                     ── Rattle 主程序（逻辑/状态/文案）—— 编译成 dist/SkyUltra.exe
│   ├─ main.rt              fn main() → app::run()；mod 声明（扁平 .rt 布局）
│   ├─ app.rt               启动参数、状态机、事件循环（唯一的线程）
│   ├─ state.rt             Snapshot（核心状态快照）→ WbState；ready() 门禁；apply_mock_ready()
│   ├─ bridge.rt            winbridge.dll 的 C ABI 声明（struct WbState/WbEvent + 16 个 wb_*）+ 安全封装
│   ├─ events.rt            EV_* 事件号（与 state.rs 对齐）
│   ├─ texts.rt             33 个文本槽 SLOT_* + push_all()（中英双语文案，PR17 逐字）
│   └─ localization.rt      LANG_*/SETTING_*；resolve() 选择语言；s(lang, zh, en)；auto_label()
├─ src/winbridge/           ── Rust cdylib（Win32 实时面：窗口/托盘/菜单/绘制/日志/注册表）—— dist/winbridge.dll
│   ├─ lib.rs               17 个 #[no_mangle] extern "C" 导出；单实例互斥；UI 线程生命周期
│   ├─ state.rs             Shared{state,texts,events,panel_visible,exiting} + Mutex/Condvar 事件队列
│   ├─ ui.rs                UI 线程：桥窗口/面板窗口/托盘/弹出菜单/定时器/WM_APP_* 消息
│   ├─ panel.rs             面板几何（372×277/359、锚定、命中测试）+ 绘制（Canvas + GDI 文字）
│   ├─ gfx.rs               软件 2D 画布（SDF 圆角矩形/描边/圆/竖直渐变/α 混合），输出 0x00RRGGBB
│   ├─ icon.rs              托盘图标软件光栅化（32×32 纸飞机，三态 active 0/1/2，深浅任务栏描边色）
│   ├─ ffi.rs               Win32 声明与结构体（kernel32/user32/gdi32/{MAIL}/shell32）、wide()、注册表读写
│   └─ log.rs               %LOCALAPPDATA%\Skypro\logs\skyultra.log 追加写
├─ tools/
│   ├─ patch_gui.py         PE32+ Subsystem 3→2（就地）
│   └─ slice_probe.ps1      验证脚本：FindWindow + PostMessage(WM_APP_TRAY/WM_KEYDOWN/WM_ACTIVATE/WM_LBUTTONUP) + PrintWindow 截图
├─ experiments/             Rattle↔DLL 的 ABI 探针（exp1~exp4b）与产物 —— 只增不改的历史区
├─ verify/                  验证截图 panel_gate_zh.png(372×359) panel_ready_zh.png(372×277)
├─ dist/                    产物：SkyUltra.exe + winbridge.dll（必须同目录）
```

运行时（当前竖切片只有 2 条线程 + 1 个系统定时器）：

```
Rattle 主线程（SkyUltra.exe:main）                     winbridge UI 线程 "skyultra-ui"（DLL 内）
  bridge::init() ──wb_init()──────────────►  CreateMutexW(Local\SkyproWindowsInstance) → spawn 线程 → rx.recv() 等就绪
  bridge::system_lang()/lang_setting()      RegisterClassExW(SkyUltraBridge/SkyUltraPanel) → 建两个隐藏窗口 → SetTimer(1200ms)
  Snapshot → texts::push_all + wb_set_state ─► WM_APP_REFRESH → refresh_tray() + InvalidateRect(panel)
  loop { wb_next_event(-1) 阻塞在 Condvar }  ◄─ push_event(EV_*)  ← 托盘回调 / WM_TIMER / 面板点击 / 菜单命令
  on EV_* → 改 Snapshot → publish()（再推一遍）
  EV_QUIT → bridge::shutdown() ─wb_shutdown()─► set_exiting() + WM_APP_QUIT → shutdown_ui()（去托盘/毁窗/PostQuitMessage）
                                              join UI 线程 → CloseHandle(mutex)
```

---

## 2. 现有工程结构与模块职责

### 2.1 Rattle 侧（`skyultra/src/*.rt`，共 586 行）

| 文件 | 行数 | 职责 | 关键点（出处） |
|---|---|---|---|
| `main.rt` | 12 | `fn main() -> u8 { app::run() }`；`mod app; mod bridge; mod events; mod localization; mod state; mod texts;` | 扁平布局：`mod x;` → `src/x.rt`（`main.rt:3-11`） |
| `app.rt` | 143 | 全部逻辑：参数、启动、事件循环、语言切换、退出 | `Options{mock_ready,mock_lang}`（`:7-10`）；`parse_args` 认 `--mock-ready` `--mock-lang=zh` `--mock-lang=en`（`:15-30`）；`publish(snap,sys_lang)`＝`texts::push_all` 再 `bridge::set_state(&snap.to_wb())`（`:32-35`）；`apply_language_choice` 调 `wb_set_lang_setting`、重解析语言、`publish`、写日志（`:37-48`）；`run()` `:50-143`；事件循环 `:83-140`（`EV_QUIT` 在 `:134-137`）；收尾 `bridge::shutdown()` + 日志 `skyultra: exit`（`:139-142`） |
| `state.rt` | 87 | `Snapshot`（14 字段）+ `ready()` + `apply_mock_ready()` + `to_wb()` + `b2i` | 初始 `capture_ok=true, hooks_ok=false, vhid_ok=false, mirror_on=true, vhid_on=true`（`:31-49`）；`ready() = capture_ok && hooks_ok && vhid_ok`（`:51-54`，PR17 `AllPrerequisitesReady`）；`apply_mock_ready()` 塞假数：hooks/vhid=true、protected=3、mirror=2、relay=12、frames=345、wda=2、unicode=12（`:57-66`）；`to_wb()` `:68-85` |
| `bridge.rt` | 126 | DLL 的 ABI 镜像：`WbState`（15×i32）、`WbEvent`（3×i32）、`unsafe extern "C"` 16 个声明、每个一个安全函数 | 声明 `:34-50`；`init/shutdown/next_event/set_state/set_text/panel_toggle/panel_show/panel_hide/panel_visible/tray_active/system_lang/lang_setting/set_lang_setting/open_log_folder/log_path/log_msg` `:52-126`；`log_path()` 用 `wb_get_log_path`+`core::str::from_utf8`（`:108-121`） |
| `events.rt` | 21 | `EV_NONE=0` … `EV_OVERFLOW_UNINSTALL=15` 共 16 个常量 | `:5-20`；必须与 `winbridge/state.rs:12-27` 一致 |
| `texts.rt` | 142 | 33 个槽位常量 `SLOT_*`（0…32）+ `APP_VERSION="v0.1.0"`、`BACKEND_NAME="Mock"` + `push_all()` 把 33 条文案（中/英）推给 DLL | 槽位 `:12-43`；`push_all` `:49-142`；文案照 PR17 `SkyproPanelForm.cs`/`Program.cs`（文件头注释 `:5-6`）；`BACKEND_NAME` 硬编码 `Mock`（`:46`） |
| `localization.rt` | 45 | `LANG_ZH=0/LANG_EN=1`、`SETTING_AUTO=0/ZH=1/EN=2`、`resolve(setting, sys_lang)`、`s(lang, zh, en)`、`auto_label` | `:3-43` |

Rattle 侧**没有**：状态机模块（全在 `app.rt` 的 if-else 链里）、任何 CoreEngine/门禁探测、多线程、`--self-test`。

### 2.2 Rust 桥（`skyultra/src/winbridge/*.rs`，共 2,142 行）

| 文件 | 行数 | 职责 | 关键点（出处） |
|---|---|---|---|
| `lib.rs` | 276 | 导出层 + 进程级生命周期 | `static MUTEX: AtomicIsize`、`UI_THREAD: Mutex<Option<JoinHandle<()>>>`（`:26-27`）；17 个 `#[no_mangle] pub extern "C" fn`（`:34-270`，清单见 §3）；`wb_system_lang` 用 `GetUserDefaultLocaleName` 前缀 `zh` 判定（`:168-179`）；语言设置读写 `HKCU\Software\Skypro\LanguageSetting`（`zh`/`en`/其它=`auto`，`:181-205`）；`wb_open_log_folder` `ShellExecuteW("open", dir)`（`:207-223`） |
| `state.rs` | 182 | 跨线程共享态 + 事件队列 | `NUM_SLOTS=40`（`:9`）；`EV_*`（`:12-27`）；`SLOT_*`（`:30-62`）；`WbState`（`:66-84`，`Default`: mirror_on/vhid_on=1）；`WbEvent`（`:107-113`）；`Shared{state,texts,events,panel_visible,exiting}`（`:115-139`）；`bridge()` = `OnceLock<(Mutex<Shared>, Condvar)>`（`:141-144`）；`push_event`（`:146-153`）；`wait_event(timeout)`：`<0` 永久等、`0` 轮询、`exiting` 时返回 `None`（`:155-174`）；`set_exiting`（`:176-181`） |
| `ui.rs` | 652 | UI 线程与全部窗口交互 | `WM_APP_TRAY=0x8001 … WM_APP_QUIT=0x8006`（`:14-19`）；`TIMER_ID=1, TIMER_MS=1200, TRAY_UID=1`（`:22-24`）；托盘菜单命令 id 1/2/3（`:27-29`）；溢出菜单 101…107（`:32-38`）；全局原子 `HWND_BRIDGE/HWND_PANEL/TRAY_ICON/TRAY_ACTIVE/TRAY_ADDED/PANEL_SHOWN/IN_MENU`（`:42-56`）；`system_taskbar_dark()`（`:67-76`）；`refresh_tray()`（`:81-142`，`active = ready? (mirror_on)+(vhid_on) : 0`，状态未变不重建 HICON）；`show_panel(bring)`（`:180-229`，鼠标所在显示器 + `anchored_frame` + `SetWindowPos(HWND_TOPMOST, SWP_NOACTIVATE)` + `ShowWindow`；`SKYULTRA_PANEL_NOACTIVATE=1` 时不激活）；`hide_panel_logged(reason)`（`:231-247`）；`menu_probe_cmd()`（`:252-256`）；`show_tray_menu`（`:258-304`）；`show_overflow_menu`（`:306-366`）；`shutdown_ui`（`:374-388`）；`bridge_wndproc`（`:390-446`）；`panel_wndproc`（`:448-497`）；`ui_thread`（`:499-580`）；`is_ready/notify_refresh/request_show/hide/toggle/quit/panel_visible/tray_active/panel_rect`（`:583-652`） |
| `panel.rs` | 290 | 面板几何 + 绘制 | `PANEL_W=372, PANEL_H_READY=277, PANEL_H_GATE=359`（`:10-12`）；墨色调色板（`:17-31`）；`panel_height/footer_y`（`:38-44`）；`Hit{None,Test,More}` + `hit_test`（只测底栏：x 14–316=Test、322–358=More、y∈[fy,fy+32)）（`:46-65`）；`anchored_frame`（`:67-99`，任务栏上/左/右/下四分支 + 四边 10px 夹取）；`colorref()`（`:106-109`）；`Layer`（`:115-142`，`font()` `CreateFontW`、`text()` `SelectObject`+`SetTextColor`+`DrawTextW`）；`paint`（`:144-290`：渐变底→卡片/胶囊/圆点/开关/按钮 → `CreateDIBSection` 贴像素 → GDI 文字 → `BitBlt`） |
| `gfx.rs` | 124 | 软件 2D 画布 | `rgb()`、`Canvas{w,h,px}`、`blend`、`fill_rect`、`grad_v`、`sd_round_rect`、`round_rect`、`round_rect_stroke`、`circle`（`:5-124`） |
| `icon.rs` | 187 | 托盘图标 | 32×32 纸飞机多边形 `WING`（`:20`）；描边色按任务栏深浅（`:14-15, 101`）；`active=0` 空心、`1` 上半填 `SKY_BLUE`、`2` 全填+绿点（`:96-111`）；`render_bgra`（预乘 α，`:125-141`）；`make_hicon`（`CreateDIBSection`+1bpp 掩码+`CreateIconIndirect`，`:143-186`） |
| `ffi.rs` | 385 | Win32 FFI 全集 | 类型别名（`:11-27`）；`RECT/POINT/MSG/WNDCLASSEXW/PAINTSTRUCT/MONITORINFO/SYSTEMTIME/ICONINFO/BITMAPINFOHEADER/NOTIFYICONDATAW`（`:29-131`）；常量（`:133-200`）；`#[link(name="kernel32")]`（`:204`，`CreateMutexW/CloseHandle/GetModuleHandleW/GetLocalTime/GetUserDefaultLocaleName/GetModuleFileNameW` 等）、`user32`（`:216`）、`gdi32`（`:262`）、`advapi32`（`:281`，`RegOpenKeyExW/RegCreateKeyExW/RegQueryValueExW/RegSetValueExW/RegCloseKey`）、`shell32`（`:293`，`Shell_NotifyIconW/ShellExecuteW`）；`wide/wide_raw/fill_tip`（`:300-317`）；`reg_get_dword/reg_get_string/reg_set_string`（`:320-384`） |
| `log.rs` | 47 | 日志 | `log_dir()`＝`%LOCALAPPDATA%\Skypro\logs`，无该变量时退回 exe 目录 `logs`（`:11-25`）；`log_line()` 追加写、每行前缀本地时间（`:40-47`） |

### 2.3 工具、实验、验证

| 路径 | 说明 |
|---|---|
| `tools/patch_gui.py`（42 行） | PE32+ `Subsystem` 3→2，就地幂等（§rattle-notes 2.2） |
| `tools/slice_probe.ps1`（200 行） | 验证脚本。动作：`info`（窗口 rect/可见/pid + 枚举 `#32768` 菜单窗）、`tray-left`/`tray-right`（`PostMessage(bridge, WM_APP_TRAY, wp, WM_LBUTTONUP/RBUTTONUP)`）、`cancel-menu`、`esc`（`PostMessage(panel, WM_KEYDOWN, VK_ESCAPE)`）、`deactivate`（`SendMessage(panel, WM_ACTIVATE, 0)`）、`panel-click x y`（`WM_LBUTTONUP` + lParam=x\|y<<16）、`shot <png>`（`PrintWindow(panel, hdc, 2)` 存 PNG）、`menu-pick n` / `menu-click n`（对 `#32768` 弹菜单发方向键/真鼠标）。注：注释里列了 `close` 但 `switch` 里没实现【代码】 |
| `experiments/exp1.rt` + `exp_dll.rs` | 测 DLL 调用 Rattle `extern "win64" fn` 指针、测 `#[unsafe(no_mangle)] pub extern "C" fn` 是否产生导出（结论：不产生） |
| `experiments/exp2.rt`（`Sleep(3000)`）→ `exp2.exe`/`exp2_gui.exe` | 测 patch_gui 前后子系统 3→2 |
| `experiments/exp3.rt`（白名单外函数全声明在 `if false` 里）、`exp3_bad.rt`（调 `CreateNamedPipeW`）、`exp3_ok.rt`（只用白名单函数） | 测白名单边界（前两个被拒，第三个通过） |
| `experiments/exp4.rt`/`exp4b.rt` | UTF-8/UTF-16 字符串与 `#[repr(C)]` 结构体往返；DLL 线程里回调 Rattle 函数 |
| `experiments/{pe_info.py,patch_gui.py,gui_out*.txt}` | PE 头/导出解析（**导出解析有 bug**，见 rattle-notes §4 坑 3）、patch 早期版本、GUI 子系统 exe 的输出存档 |
| `verify/*.png` | 门槛视图 372×359、就绪视图 372×277 截图（§7） |

---

## 3. winbridge.dll 的 C ABI 接口清单

### 3.1 现有导出（17 个，全部 `#[no_mangle] pub extern "C" fn`，`src/winbridge/lib.rs`）

| # | 签名 | 行 | 语义 / 返回值 | 被 exe 导入？ |
|---|---|---|---|---|
| 1 | `wb_init() -> i32` | `:34-69` | `CreateMutexW(Local\SkyproWindowsInstance)`；已存在→1；失败→2；起 UI 线程等就绪；`is_ready()` 为真→0，否则 3 | 是 |
| 2 | `wb_shutdown() -> i32` | `:71-87` | `set_exiting()` → `request_quit()`（SendMessage WM_APP_QUIT）→ join UI 线程 → `CloseHandle(mutex)` → 日志 `wb_shutdown: done` → 0 | 是 |
| 3 | `wb_next_event(ev: *mut WbEvent, timeout_ms: i32) -> i32` | `:89-102` | 空指针→0；`wait_event(timeout)`；1=已填 `*ev`，0=超时/退出 | 是 |
| 4 | `wb_set_state(st: *const WbState) -> i32` | `:105-118` | 拷贝后加锁写入 `Shared.state`，`notify_refresh()`；0 / -1(空指针) | 是 |
| 5 | `wb_set_text(slot: i32, ptr: *const u8, len: usize) -> i32` | `120-136` | UTF-8 非 NUL 结尾；`slot` 越界或 `len>4096`→-1；空指针/0 长→空串；0 | 是 |
| 6 | `wb_panel_toggle() -> i32` | `:138-141` | `request_toggle()`→`SendMessage(WM_APP_TOGGLE)`：显示返回 1、隐藏返回 0 | 是 |
| 7 | `wb_panel_show(bring: i32) -> i32` | `:143-146` | `request_show(bring!=0)`→`SendMessage(WM_APP_SHOW)`：显示成功 1，否则 0 | 是 |
| 8 | `wb_panel_hide() -> i32` | `:148-151` | `request_hide()`→`SendMessage(WM_APP_HIDE)` → 0 | 否（`bridge.rt` 有声明未调用） |
| 9 | `wb_panel_visible() -> i32` | `:153-157` | `PANEL_SHOWN` 原子布尔 | 否 |
| 10 | `wb_tray_active() -> i32` | `:159-166` | `-1` 尚无托盘图标，否则 0..=2（上次绘制的开启数） | 否 |
| 11 | `wb_system_lang() -> i32` | `:168-179` | `GetUserDefaultLocaleName` 头两字母 `zh` → 0，否则 1 | 是 |
| 12 | `wb_get_lang_setting() -> i32` | `:181-189` | 读 `HKCU\Software\Skypro\LanguageSetting`：0 auto / 1 zh / 2 en | 是 |
| 13 | `wb_set_lang_setting(v: i32) -> i32` | `:191-205` | 写 `zh`/`en`/`auto`；0 成功，-1 失败 | 是 |
| 14 | `wb_open_log_folder() -> i32` | `:207-223` | `ShellExecuteW("open", 日志目录)`；`rc>32`→0 否则 -1 | 是 |
| 15 | `wb_get_log_path(ptr: *mut u8, cap: usize) -> i32` | `:225-239` | 把日志文件路径 UTF-8 写进调用方缓冲；返回字节数，-1 空指针或超容量 | 否 |
| 16 | `wb_log(ptr: *const u8, len: usize) -> i32` | `:241-250` | UTF-8 追加一行到共享日志；0 / -1 | 是 |
| 17 | `wb_debug_panel_rect(out: *mut i32) -> i32` | `:252-270` | 面板可见时写 `out[0..4] = (x,y,w,h)` 返回 1；不可见 0 | 否（Rattle 未声明） |

> exe 导入表实际 12 个（上面“被导入=是”的 12 行）【实测 12-26：解析 `dist/SkyUltra.exe` 的 import 表】。未导入的 5 个（#8 #9 #10 #15 #17）是 DLL 里保留的查询/控制入口，留着无成本。
> 非导出但可被其它 Rust 文件用：`ui::is_ready/notify_refresh/request_show/request_hide/request_toggle/request_quit/panel_visible/tray_active/panel_rect`（`ui.rs:583-652`）、`state::{push_event,wait_event,set_exiting,bridge}`。

### 3.2 支撑数据（ABI 契约，两处手工镜像）

| 类型 | 定义 | 镜像 |
|---|---|---|
| `WbState` | `ready, capture_ok, hooks_ok, vhid_ok, mirror_on, vhid_on, protected_windows, mirror_windows, vhid_relay_count, captured_frames, wda_blocked, unicode_passthrough, running_test, lang, lang_setting`（15×`i32`） | `bridge.rt:7-24` ↔ `state.rs:66-84` |
| `WbEvent` | `kind, a, b`（3×`i32`） | `bridge.rt:26-32` ↔ `state.rs:107-113` |
| `EV_*` | 0…15 | `events.rt:5-20` ↔ `state.rs:12-27` |
| `SLOT_*` | 0…32（`NUM_SLOTS=40`，33–39 空着） | `texts.rt:12-43` ↔ `state.rs:30-62` |
| 命令 id | 托盘菜单 1/2/3；溢出菜单 101–107（只在 `ui.rs:27-38` 内部，不进 ABI） | — |
| 环境变量 | `SKYULTRA_PANEL_NOACTIVATE`、`SKYULTRA_MENU_PROBE_FILE` | `ui.rs:172-178, 249-256` |

【建议】加一个 `wb_abi_version() -> i32`（返回 `size_of::<WbState>()`、`NUM_SLOTS` 打包），`app.rt` 启动时调一次，不一致就写日志并拒绝继续——现在全靠人手对齐。

### 3.3 还需扩展的接口（照 `gap-remediation.md` §1.3 + §6 的 WP 归属）

下表在 `gap-remediation.md` §1.3 的基础上加了「归属 WP」与「本次核对后补充」两列；签名沿用 G-xx 原文，未冻结前由 WP-0 收口。

| 类别 | 建议接口 / 事件 | 归属 WP | 备注 |
|---|---|---|---|
| ABI 自检 | `wb_abi_version() -> i32`、`wb_state_sizeof() -> i32` | WP-0 | 【建议】本次加 |
| 标志位 | `wb_set_flags(u32)`（bit0 vhidSwallow、bit1 mirrorOn、bit2 disclaimerVisible、bit3 panelDismissByClickAllowed、bit4 driverBusy、bit5 testerAlive）、`wb_set_menu_flags(u32)`、`wb_set_update_ver(ptr, len)` | WP-0 定签名；WP-B/WP-D 用 | 避免 `WbState` 反复改布局；钩子回调只读原子 |
| 文本 | `wb_set_text(slot, ptr, len)` 复用；`NUM_SLOTS` 40 → ~96 | WP-0 | 新增槽号段见 G-13 |
| 注册表 | `wb_reg_get_dword(key,name,default)`、`wb_reg_set_dword`、`wb_reg_get_str`、`wb_reg_set_str` | WP-0 签名；WP-A 用 | `ffi.rs:320-384` 已有 Rust 内部函数 |
| 系统 | `wb_os_build()`、`wb_restart_self()`、`wb_open_log_file()`、`wb_copy_logs_tail()` | WP-B | `RtlGetVersion`；`CreateProcessW` 前先释放互斥量（G-17） |
| 驱动 | `wb_driver_probe(out: *mut u8)`（或 `wb_vhid_status_json`）、`wb_driver_run(kind, args_ptr, args_len)`；事件 `EV_DRIVER_RESULT{ok, code, stage}` | WP-D | 后台线程等进程，绝不阻塞 UI/Rattle |
| 钩子/中继 | `wb_hooks_install()`、`wb_hooks_reinstall()`、`wb_hooks_ready()`、`wb_relay_start()`、`wb_relay_stop()`、`wb_vhid_reset_all()`、`wb_get_counters(out)` | WP-D | 计数结构体建议 `#[repr(C)]` 全 `i64`/`u32` 另立类型 |
| 管道 | `wb_pipe_start(ctrl_name, bridge_name)`、`wb_pipe_stop()`；事件 `EV_CMD_REQUEST{clientId}`；`wb_cmd_take(client_id, buf, cap)`、`wb_cmd_reply(client_id, ptr, len)` | WP-C | 3 s 超时在 DLL |
| 镜像 | `wb_mirror_set_excludes(ptr, len)`、`wb_mirror_clear()`；发现结果（`protected_windows`/`mirror_windows` 复用 `WbState`） | WP-E | `EnumWindows`/`GetWindowDisplayAffinity` 只能 DLL |
| Tester | `wb_tester_start(pid, pipe_name)`、`wb_tester_stop()`；事件 `EV_TESTER_STARTED`/`EV_TESTER_EXITED` | WP-F（DLL 侧归 WP-B 的 lib.rs 导出位） | 替代轮询 `_testerProcess` |
| 电源 | `wb_set_input_active(on)` | WP-D | `SetThreadExecutionState` |
| 新事件 | `EV_MENU_CHECK_UPDATE`、`EV_MENU_REFRESH`、`EV_MENU_COPY_LOGS`、`EV_MENU_OPEN_LOG_FILE`、`EV_MENU_RESTART`、`EV_MENU_DISCLAIMER`、`EV_GATE_ROW2_ACTION`、`EV_GATE_ROW3_ACTION`、`EV_SYS_LANG_CHANGED`（`WM_SETTINGCHANGE`）、`EV_DLG_CONFIRM`/`EV_DLG_CANCEL`（卸载确认框） | WP-0 定号；WP-A/B/D 用 | 现 1…15 已用，从 16 起新编号；`EV_DRIVER_RESULT`、`EV_CMD_REQUEST`、`EV_TESTER_*` 见上 |

---

## 4. Rattle 侧模块接口、数据流、线程模型、日志、错误处理、命名

### 4.1 模块接口（当前）

| 模块 | 对外暴露 | 谁用 |
|---|---|---|
| `app` | `pub fn run() -> u8` | `main` |
| `state` | `Snapshot{…}`、`Snapshot::new/ready/apply_mock_ready/to_wb`、`b2i` | `app`、`texts` |
| `bridge` | `WbState`/`WbEvent` 类型 + `init/shutdown/next_event/set_state/set_text/panel_toggle/panel_show/panel_hide/panel_visible/tray_active/system_lang/lang_setting/set_lang_setting/open_log_folder/log_path/log_msg`（16 个声明各有一个薄封装；其中 `panel_hide`/`panel_visible`/`tray_active`/`log_path` 在 exe 里没被调用，不进导入表） | `app`、`texts` |
| `events` | `EV_*` 16 个常量 | `app` |
| `texts` | `SLOT_*` 33 个常量、`APP_VERSION`、`BACKEND_NAME`、`push_all(&Snapshot, sys_lang)` | `app` |
| `localization` | `LANG_*`、`SETTING_*`、`resolve`、`s`、`auto_label` | `app`、`state`、`texts` |

【建议】后续按 gap-remediation §1.2 的命名新增 Rattle 模块：`core.rt`（门禁/快照/force-lock/探测节拍）、`json.rt`、`proto.rt`、`keymap.rt`、`input_filter.rt`、`cursor_step.rt`、`cmd.rt`、`mirror_policy.rt`、`driver_pkg.rt`、`uuid.rt`、`classifier.rt`、`update.rt`（可选）。它们都应是**纯函数、无 I/O**（`std::fs` 读取 `driver/package.json` 除外），这样 `--self-test` 能直接跑。

### 4.2 数据流（当前竖切片）

```
启动
  app::run()
    parse_args → Options{mock_ready, mock_lang}                      app.rt:15-30, 51
    bridge::init() → 0 才继续；1→日志「another instance…」；其它→日志「bridge init failed rc=…」  app.rt:52-60
    sys_lang = wb_system_lang()                                      app.rt:62
    snap = Snapshot::new(); lang_setting = wb_get_lang_setting()     app.rt:63-64
    lang = localization::resolve(lang_setting, sys_lang)（--mock-lang 覆盖）  app.rt:65-68
    if --mock-ready → snap.apply_mock_ready()                        app.rt:69-71
    publish(snap, sys_lang):
        texts::push_all → 33× wb_set_text(slot, ptr, len)             texts.rt:49-142
        wb_set_state(&snap.to_wb())                                   bridge.rt:62-64
    日志「skyultra: started lang= setting= system= ready= mock_ready= mock_lang=」  app.rt:72-81

事件循环（阻塞，app.rt:83-140）
  wb_next_event(&ev, -1)  ── 返回 None（仅 exiting）→ break
  EV_TRAY_LEFT(1)          → bridge::panel_toggle()               app.rt:89-90   （Rattle 再调 DLL 切面板）
  EV_MENU_OPEN_PANEL(2)    → bridge::panel_show(true)             app.rt:91-92
  EV_MENU_TOGGLE_ALL(3)    → 未就绪：panel_show(true)+日志；就绪：mirror_on=vhid_on=!二者皆开 → publish + 日志   app.rt:93-107
  EV_TIMER_TICK(5)         → 空（留待 CoreEngine 探测）           app.rt:108-111
  EV_PANEL_SHOWN(6)        → 日志「panel shown ready=<a>」        app.rt:111-112
  EV_PANEL_HIDDEN(7)       → 日志                                  app.rt:113-114
  EV_PANEL_BTN_TEST(8)     → running_test = !running_test → publish → 文案「测试/关闭测试」切换   app.rt:115-118
  EV_PANEL_BTN_MORE(9)     → 仅日志「more clicked at (a,b)」（菜单由 DLL 已弹出）  app.rt:119-120
  EV_OVERFLOW_LANG_AUTO/ZH/EN(10/11/12) → apply_language_choice(setting)  app.rt:121-126
  EV_OVERFLOW_LOG_FOLDER(13) → bridge::open_log_folder() + 日志    app.rt:127-129
  EV_OVERFLOW_COPY_PIPE(14)  → 只写日志「not implemented in this slice」  app.rt:130-131
  EV_OVERFLOW_UNINSTALL(15)  → 只写日志「driver flow not implemented…」   app.rt:132-133
  EV_QUIT(4)               → 日志「quit requested」→ break         app.rt:134-137

退出
  bridge::shutdown() → wb_shutdown()（见 §3 #2）→ log_msg("skyultra: exit") → 0   app.rt:140-142
```

「显示面板 / 隐藏面板 / 托盘重绘」这几件事，DLL 内部不经过 Rattle：`show_panel()` 直接 `push_event(EV_PANEL_SHOWN)` 并写日志（`ui.rs:180-229`）。Rattle 的 `EV_PANEL_SHOWN` 处理只是记日志，不回调 DLL（避免再触发一次）。

状态与视图的对应关系（`texts::push_all` 与 `panel::paint` 都只看 `WbState`/`Snapshot` 的 `ready`）：

| `ready` | 面板视图 | 高度 | 托盘 `active` | 文案槽被用到 |
|---|---|---|---|---|
| false | 门槛（3 行：捕获接口/低级输入钩子/内核虚拟 HID 驱动 + 脚注 + 测试/…） | 359 | 0 | SUBTITLE、PILL、ROW1/2/3_{TITLE,SUB,ACTION}、NOTE、TEST_BTN、MORE_BTN、MENU_*、TRAY_TIP、LANG_*、LOG_FOLDER、COPY_PIPE、UNINSTALL、OVERFLOW_QUIT |
| true | 解锁（2 行开关 + 统计行 + 测试/…） | 277 | mirror_on+vhid_on（0..2） | SUBTITLE、PILL、DASH_*、TOGGLE_ON/OFF、STATS、其余同上 |

### 4.3 线程模型

| 线程 / 机制 | 归属 | 现在做什么 | 出处 |
|---|---|---|---|
| Rattle 主线程 | `SkyUltra.exe` | 初始化 + 事件循环（阻塞在 DLL 的 Condvar 上） | `app.rt:50-143`、`state.rs:155-174` |
| DLL UI 线程 `skyultra-ui` | `winbridge.dll` | 建 2 个窗口（隐藏的 `SkyUltraBridge` 负责收消息/托盘回调/定时器；`SkyUltraPanel` 是面板）、托盘图标、菜单、绘制；`GetMessageW` 循环 | `lib.rs:51-63`、`ui.rs:499-580` |
| 系统定时器 | 挂在 `SkyUltraBridge` 上，1200 ms | `WM_TIMER` → `push_event(EV_TIMER_TICK)` | `ui.rs:22-23, 403-408, 566` |
| （无）工作线程 | — | 中继 worker / 报文泵 / 管道都是后续 WP-D/WP-C 的事 | — |

跨线程规则（必须守）：
- 不许在持 `bridge()` 互斥量时调 `ui::request_*`（会 `SendMessage` 到 UI 线程，而 UI 线程读状态要同一把锁）——`ui.rs:4-6` 注释写明；调用方（`lib.rs`）都遵循。
- 面板/托盘菜单/窗口句柄只在 UI 线程建、用、毁（`ui.rs:3`）。
- Rattle 侧要新开线程用 `std::thread::spawn`（可用，rattle-notes §3.4）；主线程返回即进程终止、不等其它线程（cheatsheet §3.3）——所以清理必须显式做。

### 4.4 日志

- 单一日志文件 `%LOCALAPPDATA%\Skypro\logs\skyultra.log`（`log.rs:11-31`），每行 `[yyyy-MM-dd HH:mm:ss.fff] <msg>`，本地时间、追加、无轮转（`log.rs:40-47`）。Rattle 和 DLL 写同一个文件（Rattle 经 `wb_log`→`log::log_line`）。
- 前缀约定：Rattle 侧 `skyultra: …`；DLL 侧 `tray:`、`panel:`、`ui:`、`wb_init:`、`wb_shutdown:`、`wb_set_lang_setting:`、`wb_open_log_folder:`。
- 关键行（验证时按这些断言）：`wb_init: ready=1 pid=…`、`skyultra: started lang= setting= system= ready= mock_ready= mock_lang=`、`another instance holds Local\SkyproWindowsInstance; exiting`、`tray: icon added active= dark_taskbar= tip=`、`panel: shown frame=(x,y,w,h) ready= bring= noactivate=`、`panel: hidden reason=<quit|esc|deactivate|toggle|request>`、`skyultra: quit requested`、`tray: icon removed`、`ui: shutdown requested`、`ui: message loop ended`、`wb_shutdown: done`、`skyultra: exit`。
- 与 PR17 的差距（G-32）：PR17 是 `%LOCALAPPDATA%\Skypro\<LogDirUUID>\<LogFileUUID>.log`、行首带 `pid=`；现在是固定路径、无 UUID、无 pid（pid 只出现在 `wb_init` 那一行）——待 WP-A/WP-C 对齐。

### 4.5 错误处理

- **C ABI 一律 `i32` 返回码**，负值=错误，0=成功（`wb_next_event` 用 1/0 表示有无）。Rattle 每个调用点看返回值：`wb_init` 非 0 → 写日志后 `return 0`（不弹窗、不重试，`app.rt:53-60`）；`wb_set_lang_setting` 的 rc 写进日志（`app.rt:39-47`）。
- **Rust 侧不用 `unwrap`**：锁失败走 `if let Ok(mut g)`/`unwrap_or_default()`（`ui.rs:58-61`、`lib.rs:113`、`lib.rs:128`）；DLL 里 panic 跨 FFI 是未定义行为，现有代码没有可 panic 路径（`from_utf8_lossy`、`saturating` 风格）。
- **Rattle 侧 panic = 进程 `0xC000001D` 直接死、不跑析构**（cheatsheet §2.10）→ 收尾必须显式（`bridge::shutdown()`）；`main` 返回 `u8` 0（`app.rt:143`）。
- **退出路径的已知缺口**：外部只发 `WM_APP_QUIT` 时 UI 线程退出而 Rattle 仍阻塞 → 僵尸进程（rattle-notes §4 坑 1）。【建议】`ui::shutdown_ui()` 里补 `state::push_event(EV_QUIT)`（或 `set_exiting()`），让任何来源的退出都能唤醒 `wb_next_event`。
- 没有 UI 错误提示（Toast/对话框）——G-16/G-17 的 Toast 体系待 WP-B。

### 4.6 命名规范（现状）

| 类别 | 约定 | 例 |
|---|---|---|
| Rattle 文件 | 小写下划线，`mod x;` → `src/x.rt`（扁平） | `localization.rt` |
| Rust 文件 | 同上，mod 名 = 文件名 | `ui.rs` |
| FFI 导出 | `wb_` + 蛇形；参数只用 C 类型；结构体 `Wb` 前缀 | `wb_set_text`、`WbState`、`WbEvent` |
| 事件 | `EV_` + 大写下划线 | `EV_MENU_TOGGLE_ALL` |
| 文本槽 | `SLOT_` + 大写下划线 | `SLOT_DASH_VHID_SUB` |
| Rattle 常量 | 全大写 | `LANG_ZH`、`APP_VERSION` |
| Rust 内部 Win32 常量/类型 | 保留 Win32 原样（`#[allow(non_snake_case, non_camel_case_types)]`） | `WNDCLASSEXW`、`WS_EX_TOPMOST` |
| 日志前缀 | 模块名 + `:` | `panel: hidden reason=esc` |
| 环境变量 | `SKYULTRA_` | `SKYULTRA_PANEL_NOACTIVATE` |

---

## 5. 对照 macOS 原版 / PR17 的模块映射

图例：✅ 已有等价物；🟡 部分/形式不同；❌ 还没有（本竖切片外）。

### 5.1 macOS 原版（`docs/spec/01` §2.2）→ PR17（`docs/spec/04` §2）→ SkyUltra 现状

| macOS 原版 | PR17（C#） | SkyUltra 现状 | 状态 |
|---|---|---|---|
| `main.swift`（入口、`--e2e-test`、信号） | `Skypro.App/Program.cs` | `src/main.rt` + `app.rt::parse_args`（`--mock-ready`/`--mock-lang`） | 🟡 |
| `SkyProAppDelegate.swift`（状态栏图标、左键/右键） | `Program.cs`（NotifyIcon、单实例、左键切换、右键 3 项）+ `TrayIconRenderer.cs` | `winbridge/ui.rs`（托盘/菜单/左键）+ `icon.rs`（图标） | 🟡 图标是 PR17 的纸飞机+绿点，不是 macOS 小飞机三态 |
| `SkyProViewModel.swift`（状态机、动作、驱动装卸、Tester 生命周期） | `CoreEngine.cs` + `SkyproPanelForm.cs` 事件处理 | `app.rt`（事件分发 + 少量状态） | 🟡 无门禁探测/force-lock/驱动/Tester |
| `SkyProViews.swift`（面板布局与文案） | `SkyproPanelForm.cs` | `texts.rt`（文案）+ `winbridge/panel.rs`（布局/绘制） | 🟡 只有门槛与解锁两视图；无免责声明/底栏五态/Toast |
| `Localization.swift` | `Common/Localization.cs` | `src/localization.rt` + `texts.rt` | ✅ 三档 + 注册表持久 + 双语 33 槽 |
| `PanelGeometry.swift` | `Common/PanelGeometry.cs` | `panel.rs::anchored_frame` | ✅（PR17 同款：锚点取鼠标而非图标） |
| `PermissionDockHelper.swift` | —（N/A，TCC 无等价） | — | N/A（gap-remediation G-09） |
| `ReleaseUpdater.swift` | —（未移植） | — | ❌（G-38，建议裁掉） |
| `InputActivity.swift` | — | — | ❌（G-30） |
| `SkyProCoreBridge.m` | `CoreEngine.cs` 的 `PollSnapshot`/`ProbeVhidNow` | 无（`state.rt` 是静态快照） | ❌ |
| `sd_state.h/.m`（原子状态、日志、偏好、force-lock） | `UuidStorage.cs` + `ForceLockStateMachine.cs` + `CoreEngine.cs` 日志 | `winbridge/log.rs` + `ffi.rs::reg_*` + `state.rs` | 🟡 日志/注册表基座已有；无 force-lock、无偏好项（只有语言） |
| `sd_control_socket` | `Control/ControlPipeServer.cs` + `NamedPipeHelper.cs` + `SimpleJson.cs` | 无 | ❌（G-31；`EV_OVERFLOW_COPY_PIPE` 只写日志） |
| `sd_event_tap` | `Input/InputRelayEngine.cs` + `RelayQueue.cs` + `InputFilter.cs` | 无 | ❌（G-23~G-25） |
| `sd_hid_relay` | 同上 worker + `VhidBridgeServer.cs` 看门狗 | 无 | ❌（G-24） |
| `sd_mirror` + `sd_skylight` | `Mirror/BehindWindowMirrorManager.cs` + `ICaptureSource.cs` | 无 | ❌（G-18~G-21，降级方案） |
| `sd_vhid_client` / `SkyProHIDBridge.c` | `Vhid/VhidBridgeServer.cs`/`VhidBridgeClient.cs`/`InterceptionBackend.cs`/`NativeVhfBackend.cs` | 无（`BACKEND_NAME="Mock"`） | ❌（G-10~G-12、G-22） |
| `sd_vhid_proto.h` | `Common/HidProtocol.cs` | 无 | ❌（`proto.rt`） |
| `sd_hid_keymap.h` | `Common/HidKeymap.cs` | 无 | ❌（`keymap.rt`） |
| `sd_input_filter.h` | `Common/InputFilter.cs` | 无 | ❌（G-23） |
| `sd_cursor_step.h` | `Common/CursorStep.cs` | 无 | ❌（G-28） |
| `sd_tap_order.h` | —（N/A） | — | N/A（G-29） |
| `sd_macos_compat` | `Common/WinCompat.cs` | 无 | ❌（`wb_os_build`） |
| `tester/src/*` | `Skypro.Tester/*` | 无 | ❌（G-34~G-37，独立 Rust exe） |
| `tests/*` | `tests/TestRunner.cs` | 无 | ❌（G-44，`--self-test`） |

### 5.2 PR17 里**只作为门面**、被本工程替换的东西

| PR17 | SkyUltra 对应 | 说明 |
|---|---|---|
| WinForms `NotifyIcon` + `Form` | 原生 Win32 `Shell_NotifyIconW` + 自绘 `WS_POPUP` 窗口 | 全部在 `winbridge/ui.rs`/`panel.rs`，零 .NET 依赖 |
| WinForms/GDI+ 绘制 | `gfx.rs` 软件画布 + GDI 文本 | 布局与调色板照抄 `SkyproPanelForm.cs`（`panel.rs:2` 头注释），截图比对见 `verify/` |
| `Process.Start(powershell …)`（提权装驱动） | 待做：`driver.rs` 用 `ShellExecuteExW(runas)` | G-10 |
| `Skypro.Tester.exe`（WinForms） | 待做：`skyultra/src/tester/`（Rust exe，`rustc` 直接编） | G-34 |
| P/Invoke 的 `Win32Native.cs` | `winbridge/ffi.rs` | 手写 FFI，无 crate 依赖（本机无网络包管理；rustc 直编） |
| `UuidStorage.cs` 的 `HKCU\Software\Skypro` | `ffi.rs::reg_get_string/reg_set_string`（`LanguageSetting` 已在用） | 其余键待加（G-33） |

---

## 6. 并行拆分建议（按 `gap-remediation.md` §6 的 WP 思路，对现有代码定边界）

> 目标：几条线程同时开工、互不踩文件。原则：**共享契约文件由 WP-0 独占**；其它 WP 只「新增自己的文件 + 在自己的文件里追加」，需要改共享文件时走 WP-0 排队（或在共享文件里预留好追加位）。

### 6.1 先冻结的共享文件（WP-0）

| 文件 | 内容 | 为什么独占 |
|---|---|---|
| `skyultra/src/events.rt` | `EV_*` 新编号（16 起） | 所有 WP 都要加事件 |
| `skyultra/src/bridge.rt` | `unsafe extern "C"` 全部新 `wb_*` 声明 + 新 `#[repr(C)]` 类型 | 所有 WP 都要调 DLL |
| `skyultra/src/winbridge/state.rs` | `WbState` 新字段（或改用 `wb_set_flags` 避免改布局）、`EV_*`、`SLOT_*`、`NUM_SLOTS` 扩到 ~96 | 与 `bridge.rt`/`texts.rt` 双向对齐 |
| `skyultra/src/texts.rt` | 新槽位常量（文案内容本身可由 WP-A 填，但**槽号段**先划好：免责声明 33–52、门槛四态/底栏/菜单/Toast 53–96 之类） | 与 `panel.rs`/`ui.rs` 对槽号 |
| `skyultra/src/winbridge/lib.rs` | 导出函数「登记处」：每个 WP 在自己的 `mod` 文件里写 `#[no_mangle] pub extern "C" fn wb_xxx`，`lib.rs` 只加 `mod` 行 | 一个文件多人改必冲突 |
| `skyultra/src/main.rt` | `mod` 行（新增 Rattle 模块） | 同上 |

WP-0 产出：一页「契约清单」（事件号表、槽号表、`wb_*` 签名表、`WbState` 布局）；同时把 `wb_abi_version()`（§3.2）落进 `lib.rs`。

### 6.2 工作包表

| WP | 归属 / 语言 | 拥有（可写）的文件 | 依赖 | 现在能否开工 |
|---|---|---|---|---|
| **WP-0 契约冻结** | Rust + Rattle，1 人，半天 | 上表 6 个共享文件 | 无 | **立即**（不做这个，后面 4 条线会互相冲突） |
| **WP-A 纯逻辑与文案基座** | Rattle，1–2 人 | 新增：`src/json.rt`、`proto.rt`、`keymap.rt`、`input_filter.rt`、`cursor_step.rt`、`core.rt`、`uuid.rt`、`classifier.rt`、`driver_pkg.rt`、`mirror_policy.rt`；`src/state.rt`（扩字段）；`src/localization.rt`；`src/texts.rt` 的**文案填充**（槽号由 WP-0 给）；`--self-test` 入口（`app.rt` 的参数分支由 WP-A 加，其它 WP 不改 `app.rt`） | WP-0（槽号/事件号）；`driver_pkg` 的 `INTERCEPTION_ZIP_SHA256` 实数由 WP-H 填 | **立即**（纯函数模块不依赖槽号，可先写；文案表按现有 0–32 槽先补，WP-0 落定后对齐） |
| **WP-B WinBridge UI 层** | Rust `winbridge`，1–2 人 | `panel.rs`、`ui.rs`、`icon.rs`、`gfx.rs`；新增 `clip.rs`（剪贴板/打开日志文件/重启自身）、`dlg.rs`（确认框/Toast 若做在 DLL）；`ffi.rs` 里只追加（新 Win32 声明） | WP-0（`wb_set_flags`/`menu_flags`/新槽号）；文案槽由 WP-A 给 | **立即**（先做与状态机无关的：免责声明视图、托盘三态+tooltip、菜单 flags、底栏五态、图标锚定 `Shell_NotifyIconGetRect`、Esc/点外；用 `--mock-ready` 验） |
| **WP-C 控制管道** | Rust `pipe.rs` + Rattle `cmd.rt`，1 人 | 新增 `src/winbridge/pipe.rs`（+`ffi.rs` 追加 `CreateNamedPipeW/ConnectNamedPipe/…`）；新增 `src/cmd.rt`（用 `json.rt`） | WP-0（`EV_CMD_REQUEST`、`wb_cmd_*`、`wb_pipe_*`）；WP-A 的 `json.rt`；`inspect_windows` 用 WP-E 的发现结果 | **立即**（先写传输层 + 管道安全参数 + JSON 解析器；PowerShell 客户端可先验 A53–A59 的结构） |
| **WP-D 输入中继 + VHID + 驱动** | Rust `hooks.rs`/`relay.rs`/`vhid.rs`/`driver.rs` + Rattle `driver_pkg.rt` + `scripts/*.ps1`，2 人（关键路径） | 新增 `src/winbridge/{hooks,relay,vhid,driver}.rs`（+`ffi.rs` 追加）；`skyultra/scripts/install_vhid.ps1`、`uninstall_vhid.ps1`（新目录）；Rattle `driver_pkg.rt`（与 WP-A 共写？——建议归 WP-D，WP-A 只定 `--self-test` 钩子） | WP-0（`wb_set_flags`/`wb_hooks_*`/`EV_DRIVER_RESULT`）；纯逻辑表来自 WP-A 的 `proto/keymap/input_filter/cursor_step`；**实机验收要用户同意装 Interception → UAC + 重启** | **立即**（Mock 后端 + 纯逻辑自测；脚本先照 gap-remediation §5 改写、静态审） |
| **WP-E 镜像（降级）** | Rust `mirror.rs` + Rattle `mirror_policy.rt`，1 人（P2，可后置） | 新增 `src/winbridge/mirror.rs`（+`ffi.rs` 追加 `EnumWindows/GetWindowDisplayAffinity/…`）；新增 `src/mirror_policy.rt` | WP-0；`inspect_windows` 经 WP-C；`wb_mirror_set_excludes/clear` | 可等 WP-C 传输层成型；也可先做发现+计数（只读 `WbState.protected_windows`） |
| **WP-F Tester** | Rust 独立 exe `skyultra/src/tester/`，1 人 | 新目录 `skyultra/src/tester/`（`main.rs`+模块，自带 `rustc` 编译行）；不进 `skyultra/src/`，不碰 Rattle | WP-C 的协议（可先按 03 §9 文档写客户端）；文案表来自 WP-A | **立即**（独立 exe + 回退路径先跑） |
| **WP-G 规格/偏差登记** | 文档，0.5 人 | `README.md`、`docs/spec/02/05` 的偏差标注、（可选）`skyultra/README.md` | 裁决结论（G-38 更新器、G-18 镜像） | **立即** |
| **WP-H 构建/打包** | `skyultra/build.sh`、`skyultra/tools/`，0.5 人 | `build.sh`（加 `SkyUltraTester.exe`、`dist/scripts`、`dist/driver`、哈希占位校验）、新增 `tools/pack_*` | WP-A `driver_pkg.rt` 常量名；WP-F 的 Tester 编译行 | **立即**（打包脚本与占位校验可先写） |
| **WP-I 更新器** | Rust `net.rs` + Rattle `update.rt` | 新增 `src/winbridge/net.rs`、`src/update.rt` | 裁决（建议裁掉） | 仅当不裁时 |

### 6.3 依赖图

```
                ┌──────────── WP-0 契约冻结（半天，独占 6 个共享文件）────────────┐
                │                                                              │
  WP-A 纯逻辑/文案 ──┤                                              ├── WP-B WinBridge UI
  （json/proto/keymap/…）                                            ├── WP-C 管道 ──► WP-E 镜像（后段）
  WP-H 构建/打包 ────┤                                              ├── WP-F Tester（独立 exe）
  WP-G 偏差登记 ─────┘                                              └── WP-D 中继/VHID/驱动（关键路径）
                                                                             │
                                                    [需用户同意] 装 Interception + UAC + 重启 → 实机验收
```

- 可**现在并行**（互不阻塞、文件不重叠）：WP-A、WP-G、WP-H；WP-B 的视图/图标/菜单/剪贴板部分（只用现有 0–32 槽 + `--mock-ready`）；WP-C 的传输层与 JSON；WP-D 的 Mock 后端 + 纯逻辑 + 脚本；WP-F 的独立 exe + 回退路径 ⇒ 5–6 条线。
- 关键路径：WP-D 实机部分（装 Interception 要 UAC + 重启，且风险 R1「Interception 注入事件是否仍带 `INJECTED`」未验证）。
- 互斥文件提醒（与 gap-remediation §6.2 一致，按现有布局更新）：`panel.rs`/`ui.rs`/`icon.rs`/`gfx.rs` 只归 WP-B；`hooks.rs`/`relay.rs`/`vhid.rs`/`driver.rs` 只归 WP-D；`pipe.rs` 只归 WP-C；`mirror.rs` 只归 WP-E；`skyultra/src/tester/` 只归 WP-F；`app.rt` 的事件分发：建议由 WP-A 负责人改成「`match kind { … => xxx::on_ev(&mut ctx, ev) }`」的路由壳，其它 WP 只在自己的模块里提供 `on_ev` / `tick`。

### 6.4 给 lead 的两条流程建议

1. **`ffi.rs` 采用「只追加」约定**：所有 WP 的新 Win32 声明都加在 `#[link(name = …)]` 块内的末尾（kernel32 块末尾、新增块放后），冲突面最小；若工具支持，按 WP 各建 `ffi_<wp>.rs`（如 `ffi_pipe.rs`）并在 `lib.rs` 里 `mod`，物理隔离更彻底——【建议】，需 WP-0 定。
2. **别在依赖 WP-0 的地方硬等**：WP-B/WP-C/WP-D/WP-F 可以先按 gap-remediation §1.3 的签名表「假设已冻结」写自己的 `mod` 文件，等 WP-0 落定后只改 `bridge.rt` 的声明即可（Rattle 侧声明与调用点分离，改名只改 `bridge.rt` 一处）。

---

## 7. 竖切片：已实现 / 未实现清单

> 依据：逐行读 `src/*.rt` + `src/winbridge/*.rs`；实跑记录在 `rattle-notes.md` §5。A 编号指 `docs/spec/05`。

### 7.1 已实现（代码 + 本机验证）

| 能力 | 代码 | 验证证据 |
|---|---|---|
| 单实例互斥 `Local\SkyproWindowsInstance` | `lib.rs:36-49` | 第二次启动 exit 0 + 日志 `another instance holds…`（23:21:30）；历史 21:32:53 同样【实测 12-26】 |
| 启动 → 托盘图标（NIM_ADD，tooltip `Skypro`，随任务栏深浅选描边色） | `ui.rs:81-142, 67-76`；`icon.rs:143-186` | 日志 `tray: icon added active=0 dark_taskbar=false tip=Skypro`【实测】；A6 图标存在 ✅（形状与三态语义见 7.2） |
| 左键托盘 → 显示/隐藏面板 | `ui.rs:392-398, 430-438, 612-618`；`app.rt:89-90` | 日志 `tray: left click` → `panel: shown frame=(…) ready=…`；`slice_probe.ps1 tray-left` 后 `visible=True`【实测】 |
| 面板几何：372×277（就绪）/372×359（门槛）、四向任务栏锚定 + 10px 夹取 | `panel.rs:10-12, 67-99`；`ui.rs:180-229` | 门槛 `size=372x359`、就绪 `size=372x277`、底边 1430 一致【实测】（rattle-notes §5.3 推算） |
| 门槛视图绘制（三行 + 圆点绿/琥珀 + 重试/一键安装按钮 + 脚注 + 测试/…） | `panel.rs:144-290`；`texts.rt:49-92` | `verify/panel_gate_zh.png`（372×359，本次 Read 确认内容与文案） |
| 解锁视图绘制（两行 + 已开启胶囊 + 统计行） | `panel.rs:178-195, 260-277`；`texts.rt:96-114` | `verify/panel_ready_zh.png`（372×277） |
| 托盘右键菜单 3 项（打开面板 / 全部开启↔全部暂停 / 退出），文案走槽 | `ui.rs:258-304`；`texts.rt:125-132` | 仅走到「菜单探针」（未真弹）【实测】；真弹出路径【仅代码实现，未实测】 |
| `EV_MENU_TOGGLE_ALL` 逻辑：未就绪→打开面板；就绪→mirror_on/vhid_on 同时翻转 → 重推文案 + 托盘图标 active 0↔2 | `app.rt:93-107`；`ui.rs:95-104` | 未点过菜单第 2 项【仅代码实现，未实测】；`--mock-ready` 下 `active=0`（日志 `tray: icon added active=0` 是启动时默认 `mirror_on=vhid_on=true` 但 `ready` 在 `wb_init` 后由 Rattle 才 push——**注意**：日志里 `active=0` 是 `refresh_tray()` 在 `wb_set_state` 之前的首次调用） |
| 面板 Esc 隐藏（`WM_KEYDOWN VK_ESCAPE`） | `ui.rs:459-466` | 历史日志 21:50:44 `panel: hidden reason=esc`（`slice_probe.ps1 esc`）；本次未重跑 |
| 面板失活隐藏（`WM_ACTIVATE WA_INACTIVE`，`IN_MENU` 期间除外） | `ui.rs:467-472` | 历史日志 21:34:28 `reason=deactivate`；本次走 NOACTIVATE 未触发 |
| 底栏 `测试` 按钮 → `EV_PANEL_BTN_TEST` → `running_test` 翻转 → 文案 `测试/关闭测试` | `panel.rs:53-64`；`ui.rs:473-484`；`app.rt:115-118` | 【仅代码实现，未实测】 |
| `…` 按钮 → `EV_PANEL_BTN_MORE` → 溢出菜单 7 项（自动/中文/English、复制控制管道、打开日志目录、卸载、退出） | `ui.rs:306-366, 485-489`；`app.rt:119-133` | 仅走到探针（未真弹）【实测】；命令映射【代码】 |
| 语言三档：系统语言探测（`GetUserDefaultLocaleName` 前缀 `zh`）、`resolve`、注册表持久 `HKCU\Software\Skypro\LanguageSetting`、即时重推全部文案 | `lib.rs:168-205`；`localization.rt:11-43`；`app.rt:37-48` | 读/写/初始解析路径跑过（启动日志 `lang=0 setting=0 system=0`）【实测】；菜单切换语言未点过【仅代码实现】 |
| 打开日志目录（`ShellExecuteW("open", dir)`） | `lib.rs:207-223` | 【仅代码实现，未实测】（会弹资源管理器，未点） |
| 共享日志文件 + 时间戳 | `log.rs`；`lib.rs:241-250` | 日志内容逐条核对过【实测】 |
| 1200 ms 定时器 → `EV_TIMER_TICK`（Rattle 侧不处理） | `ui.rs:22-23, 403-408, 566`；`app.rt:108-111` | 未单独观测 tick 日志（无日志点）【仅代码实现，未实测】 |
| 干净退出链（托盘菜单 Quit → `EV_QUIT` → `break` → `wb_shutdown` → join → 释放互斥量） | `app.rt:134-142`；`lib.rs:71-87`；`ui.rs:374-388` | 菜单探针 cmd=3 退出：exit 0 + 日志 7 行全链【实测】 |
| 参数 `--mock-ready` / `--mock-lang=zh\|en` | `app.rt:15-30, 69-71` | `--mock-ready` 跑过（`ready=1 mock_ready=1`）【实测】；`--mock-lang` 【仅代码实现】 |
| 验证钩子 `SKYULTRA_PANEL_NOACTIVATE`、`SKYULTRA_MENU_PROBE_FILE` | `ui.rs:172-178, 249-256` | 两者都实际生效【实测】 |
| 面板 `panel_visible`/`tray_active`/`wb_debug_panel_rect` 查询 | `lib.rs:153-166, 252-270` | 【仅代码实现，未实测】（Rattle 侧未调用） |

### 7.2 未实现 / 只做了壳（按 A 编号与 G 编号）

| 项目 | 现状 | 对应 |
|---|---|---|
| 免责声明一次性门（首启卡、同意落盘、复审） | 完全没有：无 `view` 状态、无槽位、无注册表键 | G-01/G-02，A1–A4 |
| 三项门槛的**真实探测** | 假数据：`capture_ok` 恒 true（无 build 检查）、`hooks_ok=false`、`vhid_ok=false`，只有 `--mock-ready` 能变真；`EV_TIMER_TICK` 空 | G-07/G-08/G-10，A13–A17 |
| 门槛行按钮（重试 / 一键安装）、就绪视图两个开关、底栏 Test 以外的行内控件 | **画了但不可点**：`hit_test` 只覆盖底栏两个按钮（`panel.rs:53-65`）；没有 `EV_GATE_ROW2_ACTION` 之类事件 | G-07/G-14，A15–A17/A19–A21 |
| 面板内开关（mirror/vhid 各自切换） | 只能经托盘菜单「全部开启/全部暂停」一起翻 | G-14，A19–A21 |
| 托盘三态图标语义（0=未就绪/空、1=仅一开、2=双开）与 tooltip 三态文案 | 图标是 PR17 纸飞机（0 空心 / 1 上半填蓝 / 2 实心+绿点）——`active=1` 的填充色与 PR17（用描边色填上半）也不同；tooltip 恒 `Skypro`（`texts.rt:132`） | G-03，A6–A9 |
| 托盘菜单：未就绪置灰 / 勾选 / 检查更新 / 分隔线 | 固定 3 项、无 flags 机制（`ui.rs:258-304`） | G-04，A11 |
| 面板锚定到托盘图标（而非鼠标光标） | `show_panel` 用 `GetCursorPos`（`ui.rs:191`） | G-05，A10 |
| 点面板外关闭（临时 LL 钩子） | 只有 `WM_ACTIVATE WA_INACTIVE` 时隐藏；`SKYULTRA_PANEL_NOACTIVATE` 下不激活→不触发 | G-05，A12 |
| 底栏五态 / 复制日志 / 打开日志文件 / 重启 Skypro / Toast | 无；只有「打开日志目录」 | G-15/G-16/G-17，A22–A26 |
| 卸载确认框 + force-lock + 提权卸载 + 结果回读 | `EV_OVERFLOW_UNINSTALL` 只写日志 | G-11/G-12，A18 |
| 驱动安装（哈希/结果通道/脚本） | 无 `scripts/`、无 `driver.rs` | G-10，A17 |
| 控制管道 7 命令 | 无 `pipe.rs`/`cmd.rt`/`json.rt`；`EV_OVERFLOW_COPY_PIPE` 只写日志 | G-31/G-32，A53–A59 |
| 钩子 / 中继 / 看门狗 / 退出复位 | 无 | G-23~G-28，A34–A44 |
| VHID 后端（Interception/VHF/Mock 探测） | 无；`BACKEND_NAME="Mock"` 是常量 | G-08/G-10，A16–A17 |
| 窗口镜像发现/计数/清除 | 无；`protected_windows` 等字段仅 `--mock-ready` 假值 | G-18~G-21，A28–A32 |
| Tester 进程 + `测试/关闭测试` 真启停 | `running_test` 只翻一个布尔和文案 | G-34~G-37，A45–A52 |
| 偏好持久（mirror/inputMode/disclaimer 等） | 只有 `LanguageSetting` | G-33，A62 |
| 系统语言变化跟随（`WM_SETTINGCHANGE`） | 无 | G-13，F12 |
| UUID 日志路径/管道名 | 固定 `skyultra.log` | G-32，A60–A61 |
| `--self-test` / `--smoke-check` | 无 | G-44 |
| 更新器 | 无 | G-38，A63（建议裁） |
| 应用图标（34×34 位图）/ 版本对齐 v0.0.7 | 蓝底 `S` 字母（`panel.rs:156, 238`）；`APP_VERSION="v0.1.0"` | G-39 |
| `EV_TIMER_TICK` 以外的周期性探测、force-lock 状态机、`core.rt` | 无 | G-01/G-11/G-44 |

### 7.3 本次核对时注意到的小事实（非缺陷，但接手要知道）

- `graphics` 里托盘 `active` 的算法：`if st.ready != 0 { (mirror_on?1:0)+(vhid_on?1:0) } else { 0 }`（`ui.rs:95-99`）→ 就绪且双开=2（实心+绿点）、只开一个=1（上半填蓝）、都关=0（空心）。与 `icon.rs:3-5` 头注释「active 0 空心 / 1 上半填 / 2 实心+绿点」一致。
- `--mock-ready` 启动时首条日志 `tray: icon added active=0`：因为 `refresh_tray()` 在 `ui_thread` 里先于 Rattle 的 `wb_set_state` 跑，此时 `Shared.state` 还是 `Default`（ready=0）。之后 `wb_set_state` → `WM_APP_REFRESH` → `refresh_tray()` 会按 ready=1 重画（`active=2`）；但不再打 `icon added` 那行（那是 NIM_ADD 时才打的）。所以“日志第一行的 active=0”不代表就绪后还是 0。
- `state.rs:11, 29` 两处注释里的路径 `skyultra/src/main/events.rt`/`texts.rt` 已过期（实际 `skyultra/src/…`）。
- `WbState` 的 `ready` 是 Rattle 算好塞进来的（`state.rt:51-54, 68-70`），DLL 不自己判断门禁。
- `app.rt` 里 `EV_OVERFLOW_UNINSTALL` 分支在 `:132-133`、紧挨着 `EV_QUIT`（`:134-137`）之前；顺序不影响逻辑（`kind` 互斥）。

---

## 8. 未确认 / 留给 lead

1. **本轮只写了两份文档**（+ `skyultra/README.md` 可选，见交付说明）；未改任何代码、未动 `reference/` `docs/spec/` `rattle-probe/` `experiments/` `probes/`。`experiments/pe_info.py` 的导出解析 bug 只记录未修（在只读区）。
2. **唯一实测的 GUI 行为**是「无激活显示 + 菜单探针」；`TrackPopupMenu` 真弹出、点击命中测试、失活隐藏、Esc 这些要么是历史日志（21:34/21:50）要么是读代码，本次没有重跑（按要求不长时间开 UI）。
3. `tools/slice_probe.ps1` 里 `close` 动作只写在注释、没实现；这次用「菜单探针 cmd=3」退出。
4. 任务书里说的「`skyultra/README.md` 若你觉得有用」——可写可不写；本次选择**不写**，避免与 WP-G 的文档归属冲突（WP-G 说要写 `README.md` 的平台说明）。
5. **建议但未做**：给 `ui::shutdown_ui()` 补 `push_event(EV_QUIT)`/`set_exiting()` 修「只发 WM_APP_QUIT 变僵尸进程」（rattle-notes §4 坑 1）——需要改代码，超出本轮「只写文档」边界，留给 WP-B/WP-0。
