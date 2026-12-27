# R1 现状侦察底账（Bravo）

> 只读侦察，未改任何源码、未构建。所有行号均为本次直接读源码实测（Windows/Git Bash，非 git 仓库）。
> 基准文档：`docs/plan/architecture.md`、`docs/plan/gap-remediation.md`。

---

## 1. `skyultra/src/*.rt` 模块清单（合计 576 行）

| 模块 | 行数 | 职责（一句） | 关键入口 / 锚点 |
|---|---|---|---|
| `main.rt` | 12 | 程序入口与模块声明，仅 `mod` 6 个模块并调 `app::run()`。 | `mod app..texts;` :3-8；`fn main() -> u8` :10-12 |
| `app.rt` | 143 | Rattle 主循环：解析命令行、初始化桥、拉事件并分发（事件→动作/日志）。 | `struct Options` :10-13；`parse_args` :15-29（`--mock-ready`、`--mock-lang=zh\|en`）；`publish` :32-35；`apply_language_choice` :37-48；`pub fn run() -> u8` :50-143；事件循环 :83-138 |
| `bridge.rt` | 126 | `winbridge.dll` C ABI 的 FFI 声明 + 安全包装（`unsafe extern "C"` 16 项）。 | `struct WbState` :6-24（15 字段）；`struct WbEvent{kind,a,b}` :26-32；`unsafe extern "C"` :34-51；包装函数 :53-126 |
| `events.rt` | 21 | 事件号常量（`EV_*` 0..15）。 | `EV_NONE=0` :6 … `EV_OVERFLOW_UNINSTALL=15` :21 |
| `localization.rt` | 45 | 语言设置解析与双语选词。 | `LANG_ZH/EN` :3-4；`SETTING_AUTO/ZH/EN` :6-8；`resolve` :11-21；`s(lang,zh,en)` :24-30；`auto_label` :33-45 |
| `state.rt` | 87 | 纯逻辑快照 `Snapshot`（门禁/开关/计数/语言）→ `WbState` 映射；`ready()` 派生。 | `struct Snapshot` :9-24；`b2i` :26-28；`Snapshot::new` :31-48；`ready` :51-53；`apply_mock_ready` :57-66；`to_wb` :68-86 |
| `texts.rt` | 142 | 文案表：33 个槽位常量 + `push_all` 按语言/状态逐槽 `wb_set_text`。 | `SLOT_TITLE=0` :11 … `SLOT_STATS=32` :43；`APP_VERSION="v0.1.0"` :45；`BACKEND_NAME="Mock"` :46；`push_all` :49-142 |

**`app.rt` 事件分发现状（`run` 循环 :83-138）**：
- `EV_TRAY_LEFT` :89-90；`EV_MENU_OPEN_PANEL` :91-92；`EV_MENU_TOGGLE_ALL` :93-107（未 ready 则弹面板；否则两开关取反）。
- `EV_TIMER_TICK` :108-110 **空分支（只有注释，不刷新门禁/计数）**。
- `EV_PANEL_SHOWN/HIDDEN` :111-114 仅日志；`EV_PANEL_BTN_TEST` :115-118 翻转 `running_test`；`EV_PANEL_BTN_MORE` :119-120 仅日志。
- `EV_OVERFLOW_LANG_AUTO/ZH/EN` :121-126；`EV_OVERFLOW_LOG_FOLDER` :127-129 → `bridge::open_log_folder()`。
- `EV_OVERFLOW_COPY_PIPE` :130-131 仅日志；`EV_OVERFLOW_UNINSTALL` :132-133 仅日志。
- `EV_QUIT` :134-137 日志+退出；退出路径 `bridge::shutdown()` :140。

**未被 `app.rt`/`texts.rt` 调用的桥包装**：`panel_hide` :84、`panel_visible` :88、`tray_active` :92、`log_path` :112-122。

---

## 2. `skyultra/src/winbridge/*.rs` 模块清单（合计 2,143 行）

| 文件 | 行数 | 职责 | `#[no_mangle]` 导出 |
|---|---|---|---|
| `lib.rs` | 276 | cdylib 入口：导出 17 个 `wb_*` C ABI 函数，单实例互斥量，拉起 `skyultra-ui` 线程。 | **17 个**（见下表） |
| `state.rs` | 182 | 共享状态 `Shared{WbState, texts, events, panel_visible, exiting}` + `Mutex/Condvar`，事件队列与 `wait_event` 阻塞/超时。 | 0 |
| `panel.rs` | 290 | 面板绘制（GDI 软件渲染）：布局常量、`hit_test`（仅底栏 Test/More）、锚定、`paint`。 | 0 |
| `ui.rs` | 652 | UI 线程：注册两个窗口类、隐藏消息窗（托盘/定时器/刷新/控制消息）、面板窗 WndProc、托盘图标与菜单、溢出菜单、`request_*` 跨线程请求。 | 0 |
| `icon.rs` | 187 | 纯 Rust 光栅化托盘图标（三角翼多边形 SDF，3 态：失效/半/激活+绿点），生成 `HICON`。 | 0 |
| `gfx.rs` | 124 | 软件画布 `Canvas` 原语：填充、渐变、圆角矩形、圆、抗锯齿 blit。 | 0 |
| `log.rs` | 47 | 日志目录 `%LOCALAPPDATA%\Skypro\logs`（回退 exe 目录 `\logs`）、时间戳、追加写 `skyultra.log`。 | 0 |
| `ffi.rs` | 385 | Win32 手工 FFI：结构体、常量、`kernel32/user32/gdi32/advapi32(Reg*)/shell32` extern 声明 + 少量包装（`reg_get_dword/string`、`reg_set_string`、`wide`）；已是 `advapi32` 链接名。 | 0 |

### `lib.rs` 现有 17 个 `#[no_mangle] pub extern "C" fn` 导出

| # | 导出 | `#[no_mangle]` 行 / fn 行 | 行为一句话 | Rattle 是否声明 |
|---|---|---|---|---|
| 1 | `wb_init` | :34 / :35-68 | 抢 `Local\SkyproWindowsInstance` 互斥量，起 UI 线程并等就绪；0 成功/1 已有实例/2 失败/3 未就绪 | 是（`bridge.rt:35`） |
| 2 | `wb_shutdown` | :71 / :71-85 | `set_exiting` + `request_quit` + join UI 线程 + 关互斥量 | 是（:36） |
| 3 | `wb_next_event` | :89 / :89-102 | 取下一事件写 `*ev`；1 有/0 无/其他-1 | 是（:37） |
| 4 | `wb_set_state` | :105 / :105-117 | 拷贝 `WbState` 入库并 `WM_APP_REFRESH` 刷新 UI | 是（:38） |
| 5 | `wb_set_text` | :120 / :120-136 | `slot∈[0,NUM_SLOTS)`、`len≤4096` 校验后写槽位并刷新 | 是（:39） |
| 6 | `wb_panel_toggle` | :138 / :138-141 | `ui::request_toggle()` | 是（:40） |
| 7 | `wb_panel_show` | :143 / :143-146 | `ui::request_show(bring!=0)` | 是（:41） |
| 8 | `wb_panel_hide` | :148 / :148-151 | `ui::request_hide()` | 是（:42，未被调用） |
| 9 | `wb_panel_visible` | :153 / :153-156 | 返回 `panel_visible` | 是（:43，未被调用） |
| 10 | `wb_tray_active` | :159 / :159-165 | 255→-1，否则返回托盘激活态 | 是（:44，未被调用） |
| 11 | `wb_system_lang` | :168 / :168-178 | `GetUserDefaultLocaleName` 前两字符 `zh`→0 否则 1 | 是（:45） |
| 12 | `wb_get_lang_setting` | :181 / :181-188 | 读 `HKCU\Software\Skypro\LanguageSetting`：zh→1/en→2/其他 0 | 是（:46） |
| 13 | `wb_set_lang_setting` | :191 / :191-204 | 写 "zh"/"en"/"auto" 回注册表 | 是（:47） |
| 14 | `wb_open_log_folder` | :207 / :207-222 | `create_dir_all` + `ShellExecuteW("open",dir)` | 是（:48） |
| 15 | `wb_get_log_path` | :225 / :225-238 | 复制日志路径 UTF-8 字节，返回长度 | 是（:49，未被调用） |
| 16 | `wb_log` | :241 / :241-249 | 追加日志行 | 是（:50） |
| 17 | `wb_debug_panel_rect` | :252 / :252-269 | 写面板 x,y,w,h 四 i32 并返回 1/0 | **否（`bridge.rt` 无声明）** |

Rattle 侧声明 **16** 个（`bridge.rt:35-50`），DLL 侧导出 **17** 个；`wb_debug_panel_rect`（`lib.rs:252-269`）无 Rattle 包装。未被 exe 调用的 5 个：#8/#9/#10/#15/#17。

---

## 3. WP-0 要冻结的 6 个共享文件现状表

| 文件 | 现状（实测） | 锚点 |
|---|---|---|
| `skyultra/src/events.rt` | `EV_*` 0..**15**（共 16 个，含 `EV_NONE=0`）；最大事件号 15 = `EV_OVERFLOW_UNINSTALL`。扩展清单中的 `EV_MENU_CHECK_UPDATE…EV_TESTER_EXITED` 均不存在。 | `events.rt:6-21` |
| `skyultra/src/texts.rt` | 已用槽位 **0..32**（33 个 `SLOT_*`），`NUM_SLOTS=40`（`state.rs:9`）→ **空闲 33..39 共 7 槽**；槽常量 `:11-43`，`push_all :49-142`。 | `texts.rt:11-43` |
| `skyultra/src/bridge.rt` | `unsafe extern "C"` 内 **16** 条声明（:35-50）+ 16 个包装（:53-126）；`WbState` 15 个 `i32` 字段（:6-24）。无 `wb_set_flags` 等任何扩展接口。 | `bridge.rt:34-51` |
| `skyultra/src/winbridge/state.rs` | `NUM_SLOTS=40`（:9）；`EV_*` 0..15 镜像（:12-27）；`SLOT_*` 0..32 镜像（:30-62）；`WbState` 15 字段（:65-83）：`ready, capture_ok, hooks_ok, vhid_ok, mirror_on, vhid_on, protected_windows, mirror_windows, vhid_relay_count, captured_frames, wda_blocked, unicode_passthrough, running_test, lang, lang_setting`；`Default` :85-105（`mirror_on/vhid_on=1`）。 | `state.rs:9-105` |
| `skyultra/src/winbridge/lib.rs` | **17** 个 `#[no_mangle]` 导出（见 §2 表）；`mod` 8 个：ffi/gfx/icon/log/panel/state/ui（:9-15）。 | `lib.rs:9-15, :34-269` |
| `skyultra/src/main.rt` | **6** 行 `mod`：`app, bridge, events, localization, state, texts`（:3-8）。（注意：`localization` 也在列，共 6 个 `.rt` 模块除 main 自身。） | `main.rt:3-8` |

---

## 4. 对照 gap-remediation §6 的 WP 表：已有什么 / 缺什么

| WP | 已有什么（实测） | 缺什么（一句话） |
|---|---|---|
| **WP-0 接口冻结** | 6 个共享文件存在且互相一致（16 导出声明/17 DLL 导出、EV 0..15、SLOT 0..32、WbState 15 字段、`mod` 6 行）。 | 扩展契约全未落：无 `wb_set_flags`/`wb_set_menu_flags`/`wb_set_update_ver`/`wb_reg_*`/`wb_os_build`/`wb_restart_self`/`wb_open_log_file`/`wb_copy_logs_tail`/`wb_driver_*`/`wb_hooks_*`/`wb_relay_*`/`wb_vhid_reset_all`/`wb_get_counters`/`wb_pipe_*`/`wb_cmd_*`/`wb_mirror_*`/`wb_tester_*`/`wb_set_input_active`，`EV_*` 新事件与槽位 40→~96 未扩。 |
| **WP-A 纯逻辑与文案基座** | `state.rt`（Snapshot/ready/mock）、`localization.rt`（语言解析）、`texts.rt`（33 槽双语文案）、`events.rt`。 | `json.rt`/`proto.rt`/`keymap.rt`/`input_filter.rt`/`cursor_step.rt`/`core.rt`/`uuid.rt`/`classifier.rt` 全部不存在；无 `--self-test`；`texts.rt` 仅竖切片文案，距 02 逐字全量差约 60 槽。 |
| **WP-B WinBridge UI 层** | `panel.rs` 绘出三行门禁卡片 + 仪表卡 + 底栏（Test/More）+ pill；`ui.rs` 托盘图标 3 态（`refresh_tray :81-145`，激活数 = ready 时 mirror_on+vhid_on）、托盘 3 项菜单（:258-304）、溢出菜单 7 项（:306-368）、Esc 关（`WM_KEYDOWN VK_ESCAPE :459-466`）、失活关（`WM_ACTIVATE WA_INACTIVE && !IN_MENU :467-472`）、`icon.rs` 生成三角翼图标（激活态带绿点）。 | 无免责声明视图/`disclaimerVisible` 标志；无 `wb_set_menu_flags`；无菜单项 CHECK_UPDATE/REFRESH/COPY_LOGS/OPEN_LOG_FILE/RESTART/DISCLAIMER 及其事件；`panel.rs` 仅底栏有命中区（`hit_test :53-64`），行 2/3 按钮与两个仪表开关不可点（绘制 :161-195 仅描边）；底栏仅 Test/More 两态，无五态；托盘 tooltip 固定取 `SLOT_TRAY_TIP`（`ui.rs:87-94`）；无 `Shell_NotifyIconGetRect` 锚定（按光标 `GetCursorPos :191`）；无剪贴板日志/打开日志文件/重启自身；无 `wb_set_input_active`；无 Toast；面板图标是蓝色 "S" 方块（`panel.rs:156,238`）而非应用图标；无 `WM_SETTINGCHANGE` 跟随。 |
| **WP-C 控制管道** | 无。 | 无 `pipe.rs`、无 `cmd.rt`、无 `EV_CMD_REQUEST`/`wb_cmd_take`/`wb_cmd_reply`、无 7 命令分发与 PowerShell 客户端验证；`app.rt:130-131` 仅日志 "control pipe not implemented"。 |
| **WP-D 输入中继 + VHID + 驱动** | 仅 `state.rt` 的开关/计数占位（`mirror_on/vhid_on` 默认 true，`apply_mock_ready` 填 mock 计数）；`texts.rt` 门禁行 2/3 文案；`ffi.rs` 无任何相关 API。 | 无 `hooks.rs`/`relay.rs`/`vhid.rs`/`driver.rs`/`driver_pkg.rt`；无 `skyultra/scripts/`（PR17 参考脚本在 `reference/Skypro-pr17/windows/dist/scripts/{install,uninstall}_vhid.ps1`）；离线包 `probes/vhid/dl/Interception.zip` 存在但未纳入 dist；无哈希常量、无 `wb_driver_probe/run`、无 `EV_DRIVER_RESULT`；`EV_TIMER_TICK` 空分支（`app.rt:108-110`）意味着没有门禁重探。 |
| **WP-E 镜像（降级）** | `state.rt` 有 `mirror_windows/protected_windows` 计数位与 mock 值；`texts.rt` 仪表卡文案。 | 无 `mirror.rs`、无 `mirror_policy.rt`、无 EnumWindows/排除名单/`inspect_windows`。 |
| **WP-F Tester** | `app.rt:115-118` 收到 `EV_PANEL_BTN_TEST` 仅翻转 `running_test`；`texts.rt` 有 Test 按钮文案。 | 无 `skyultra/src/tester/`、无 `SkyUltraTester.exe`、无 `wb_tester_start/stop`、无 WDA/靶区/输入框/管道客户端/守护；`skyultra/dist/` 只有 `SkyUltra.exe` + `winbridge.dll`。 |
| **WP-G 规格/偏差登记** | `docs/plan/` 有 architecture.md 与 gap-remediation.md（含 §4 N/A 清单与 §6.3 决策）；本文件 `recon.md` 新增现状底账。 | 未回写 `docs/spec/` 的偏差登记与 README 平台说明；文档多处行号/计数与代码不符（见 §5）。 |
| **WP-H 构建/打包** | `skyultra/build.sh`（77 行）、`skyultra/tools/{patch_gui.py,slice_probe.ps1}`、`skyultra/verify/` 两张面板截图、`skyultra/dist/` 已产 2 个二进制。 | 仅 2 产物（缺 Tester exe）；无 `dist/scripts/`、无 `dist/driver/`、无哈希占位校验流程；`skyultra/scripts/` 不存在；无版本号常量源。 |
| **WP-I 更新器** | 无（`texts.rt:45` 仅有 `APP_VERSION="v0.1.0"`）。 | 无 `net.rs`/`update.rt`/WinHTTP/SHA-256/更新 UI；§6.3 倾向裁掉登记偏差。 |

---

## 5. 文档与现状不一致清单

1. **architecture.md §2.1** 称 Rattle 侧「共 586 行」→ 实测 7 个 `.rt` 合计 **576** 行（`main 12 + app 143 + bridge 126 + events 21 + localization 45 + state 87 + texts 142`）。
2. **architecture.md §2.2** 称 Rust 桥「共 2,142 行」→ 实测 8 个 `.rs` 合计 **2,143** 行（`lib 276 + state 182 + panel 290 + ui 652 + icon 187 + gfx 124 + log 47 + ffi 385`）。
3. **gap-remediation.md §7 第 10 条** 称 `ui.rs` **608** 行 → 实测 **652** 行；且 architecture.md §2.2 自己写的就是 652，两份文档互相矛盾。
4. **`state.rs:11` 与 `state.rs:29` 注释** 写源文件为 `skyultra/src/main/events.rt` / `skyultra/src/main/texts.rt` → 实际是 `skyultra/src/events.rt` / `skyultra/src/texts.rt`（扁平布局，无 `main/` 子目录）。
5. **导出面“镜像”不完全**：architecture §3.1 记 17 个导出、且提到 5 个未被 exe 使用，但 `bridge.rt:34-51` 只有 **16** 条 extern，**没有** `wb_debug_panel_rect` 的声明/包装（`lib.rs:252-269` 是孤儿导出）。
6. **“无点击外部关闭”**（architecture §7 / gap-remediation 差距项）与代码不符：`ui.rs:467-472` 已有 `WM_ACTIVATE` + `WA_INACTIVE && !IN_MENU` → `hide_panel_logged("deactivate")`，`ui.rs:459-466` 已有 Esc 关闭；但环境变量 `SKYULTRA_PANEL_NOACTIVATE`（`ui.rs:173-178, 207`）下窗口不激活，失活关闭不会触发。准确表述应是「无基于托盘矩形/点外命中测试的关闭；失活关闭已有」。
7. **行号锚点偏移（次要）**：architecture §2.1 称 `texts.rt` 槽常量 `:12-43` → 实测从 `:11` 开始；`localization.rt` 称 `:3-43` → 实测到 `:45`；§3.1 给出的 fn 结束锚点（如 `wb_open_log_folder :207-223`、`wb_get_log_path :225-239`、`wb_log :241-250`、`wb_debug_panel_rect :252-270`）均比实际结束行多 1（实际 222/238/249/269）。
8. **WP-D 脚本落位**：gap-remediation §5 的修法要求重写 `skyultra/scripts/install_vhid.ps1` / `uninstall_vhid.ps1`，但 `skyultra/scripts/` 目录当前**不存在**；现存脚本只在参考副本 `reference/Skypro-pr17/windows/dist/scripts/`（以及 `probes/vhid/probe/` 下的试验脚本）。
9. **`skyultra/build.sh` 行数/内容与文档“构建/打包”描述**：文档 WP-H 列 `skyultra/build.sh` 为入口，但当前只产 `dist/SkyUltra.exe` + `dist/winbridge.dll` 两产物，`SkyUltraTester.exe`、`dist/scripts/`、`dist/driver/` 均无。
10. **文档称 `tools/slice_probe.ps1`**：实际路径是 `skyultra/tools/slice_probe.ps1`（无顶层 `tools/`）；其 `close` 动作按文档注释未实现（待 WP-B/调试工具处理）。
11. **`app.rt` 若干事件为壳**（文档 §7 已承认，但 recon 复核确认）：`EV_TIMER_TICK` 空分支（`app.rt:108-110`）、`EV_PANEL_BTN_MORE` 仅日志（:119-120）、`EV_OVERFLOW_COPY_PIPE` / `EV_OVERFLOW_UNINSTALL` 仅日志（:130-133）——文档若把托盘/溢出菜单列作“已实现”需注明这些仅有 UI 入口无后端。

（复核为一致、非不一致，但接手需知道：外部发 `WM_APP_QUIT` → `shutdown_ui`（`ui.rs:374-388, 440-443`）未 `push_event(EV_QUIT)`/`set_exiting()`，Rattle 卡在 `state::wait_event(-1)`（`state.rs:155-174`）→ 僵尸进程。`ffi.rs:281-291` 的注册表 DLL 链接已就位（`advapi32`），可直接扩展 `wb_reg_*`。）

---

## 6. 下一轮最值得做的 3–5 件事（按影响排序）

1. **WP-0 契约冻结（半天，最高杠杆）**：一次性扩 `events.rt` + `state.rs` 的 `EV_*`（新增 `EV_MENU_CHECK_UPDATE/REFRESH/COPY_LOGS/OPEN_LOG_FILE/RESTART/DISCLAIMER`、`EV_GATE_ROW2/3_ACTION`、`EV_SYS_LANG_CHANGED`、`EV_DLG_CONFIRM/CANCEL`、`EV_DRIVER_RESULT`、`EV_CMD_REQUEST`、`EV_TESTER_STARTED/EXITED`）、`texts.rt` 槽位 0..~96（`NUM_SLOTS` 40→96）、`bridge.rt` + `state.rs` 的 `WbState`/标志位（`wb_set_flags` bit0..5）与扩展 `wb_*` 签名、`lib.rs` 导出注册约定、`main.rt` 追加 `mod` 行；顺带补上 `wb_debug_panel_rect` 的 `bridge.rt` 声明或明确删去。不做这一步 B/C/D/F 会互相踩。
2. **先修僵尸缺陷 + `EV_TIMER_TICK` 空转**：`ui.rs:374-388` 的 `shutdown_ui()` 里补 `state::set_exiting()` 或 `push_event(EV_QUIT)`（`ui.rs:440-443` 外部 `WM_APP_QUIT` 路径），并把 `app.rt:108-110` 的空 `EV_TIMER_TICK` 分支接上定期刷新（门禁探针/计数）；这是现有功能正确性的两块缺口，改动小、风险低、影响面直接可见。
3. **WP-B UI 层补齐（可并行、`--mock-ready` 可验）**：`panel.rs:53-64` 的 `hit_test` 扩到行 2/3 操作按钮与两仪表开关并补 `EV_GATE_ROW2/3_ACTION` 事件；底栏五态、托盘三态 tooltip、`Shell_NotifyIconGetRect` 锚定、免责声明视图、剪贴板日志/打开日志文件/重启自身、应用图标（`panel.rs:156,238` 的蓝色 "S"）；顺带修 `ui.rs:191` 光标锚定。
4. **WP-D 驱动安装链路（关键路径，mock 先行）**：按 gap-remediation §5 三层一起做——新增 `driver_pkg.rt` 哈希/路径常量、`driver.rs`（`ShellExecuteExW runas` + 后台等待 + 结果回读、`EV_DRIVER_RESULT`）、重写 `skyultra/scripts/{install,uninstall}_vhid.ps1`（补 `-ExpectedSha256`、结果回读、不删 `HKCU:\Software\Skypro`）、把 `probes/vhid/dl/Interception.zip` 纳入 `dist/driver/`；Mock 后端与 `--self-test` 同步起步。实机验收需用户同意 UAC + 重启，不阻塞其余开发。
5. **WP-C 控制管道（`pipe.rs` + `cmd.rt`）骨架**：命名管道服务端（SDDL/3s 超时）+ `EV_CMD_REQUEST`/`wb_cmd_take`/`wb_cmd_reply` + 7 命令分发壳，幂等可先做传输层与 JSON 结构验证（`json.rt` 归 WP-A），是 WP-E/WP-F 的前置。

---

*附：本次未读 `reference/`（C# 原版与 PR17 源码）、`probes/`、`skyultra/experiments/`、`skyultra/tools/` 内脚本内容、`docs/spec/*`；未构建、未运行任何程序。WP-A..I 的“缺什么”以外部分以 §6 表与源码存在性为准。*
