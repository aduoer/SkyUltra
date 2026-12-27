# WP-F · SkyUltraTester 独立 exe（Rust）交付报告

> 线程：R2 · WP-F（Tester 独立 exe）
> 日期：2026-12-27。非 git 仓库，无分支 / commit / PR。
> 产出：`skyultra/dist/SkyUltraTester.exe`（513.5 KB，GUI 子系统 Win32 原生 exe，无 .NET、无第三方 crate）+ `wb_tester_start` / `wb_tester_stop` 真实实现（winbridge.dll）。

---

## 1. 做了什么

### 1.1 新增 `skyultra/src/tester/`（独立 exe，完整自有目录）

| 文件 | 行数 | 职责（一句） |
|---|---|---|
| `main.rs` | 704 | CLI 解析（`--lang zh\|en\|auto`、`--parent-pid`、`--control-pipe`、`--log-path`、`--self-test`、`--smoke-test`、`--out`、`--help`）、子命令/自测入口、单实例互斥 `Local\SkyUltraTesterSingleInstance`、启动窗口。 |
| `window.rs` | 1268 | 主窗口 `SkyUltraTesterWindow`（`SW_SHOWNOACTIVATE` 显示，不抢焦点）；`WM_CREATE` 设置 `SetWindowDisplayAffinity(WDA_EXCLUDEFROMCAPTURE)`、按语言设标题（防截屏开/关 → `sharingType=none/readOnly`）、挂 Raw Input、挂低层钩子；1s 定时器做父进程存活守卫；自绘控件与面板事件分发；`--smoke-test` 走同一窗口过程但读完状态即退。 |
| `capture.rs` | — | Raw Input（`WM_INPUT` 读 `hDevice`、`RAWINPUT` 设备来源显示）+ 低层鼠标/键盘钩子（`LLMHF_INJECTED` / `LLKHF_INJECTED` 标记显示）。 |
| `classifier.rs` | — | 判定分类：`INJECTED` → 🚨 合成/告警，非 injected → ✅ 硬件/放行；设备区分、会话统计、事件行格式化。 |
| `i18n.rs` | — | 中/英双语文案（窗口标题、标签、分类结论、提示、日志行、自测/冒烟用文本）。 |
| `models.rs` | — | 数据模型（事件行、设备项、计数、界面状态快照；纯逻辑、可单测）。 |
| `layout.rs` | — | 自绘布局（矩形、控件命中区、动态列表滚动/省略、DPI 缩放）。 |
| `paint.rs` | — | GDI 双缓冲自绘（文字换行/省略、行着色、按钮/复选框/链接/滚动条、缩放预览）。 |
| `ffi.rs` | 981 | 本 exe 直接 Win32 FFI 声明（user32 / kernel32 / gdi32 / gdiplus / `#[link(name = "advapi32")]` 注册表库，无三方 crate；`link` 名仅出现字面量，不含外部依赖）。 |
| `json.rs` | — | 极简 JSON 序列化/转义（控制管道消息与冒烟输出）。 |
| `logger.rs` | — | 文件日志（默认 `%LOCALAPPDATA%\Skypro\logs\tester_events.log`（常量 `LOG_FILE_NAME`，logger.rs:15），可 `--log-path`/env 覆盖）、syslog 行格式。 |
| `pipe_client.rs` | — | 控制管道发现（CLI → 环境变量 `SKYPRO_CONTROL_PIPE` → 注册表 HKCU）与懒连接、命令发送超时。 |
| `synth.rs` | — | 合成点击线程（SendInput 等价物，仅在用户点按钮时触发；不自动发）。 |
| `screenshot.rs` | — | 截屏线程（延迟绑定窗口，仅用户点击触发）。 |
| `guard.rs` | — | 父进程存活探测（`OpenProcess`+`GetExitCodeProcess`/`WaitForSingleObject(0)`，单测含已退出子进程）。 |
| `build.sh` | 39 | 自有构建脚本：`./build.sh`（编译 `../../dist/SkyUltraTester.exe` + `patch_gui.py` 切 GUI 子系统）、`./build.sh test`（`rustc --test`）、`./build.sh check`。 |

关键行为：
- 窗口可独立启动（`dist\SkyUltraTester.exe`）；也可被主程序经 `wb_tester_start(pid, pipe)` 拉起。
- 标题遵循 F9：`SkyproTester [防截屏开启 · sharingType=none]`（英文：`SkyproTester [Capture allowed · sharingType=readOnly]` 等），默认开启防截屏，面板内有复选框/按钮可切 `WDA_EXCLUDEFROMCAPTURE` ↔ `WDA_NONE` 并显示 `GetWindowDisplayAffinity` 当前值。
- 父进程守卫：`--parent-pid <n>`（或 env `SKYPRO_PARENT_PID`）存活则继续，否则约 1s 内自关并退出 0。
- 同一个 exe 二次启动被单实例互斥拦截（退出码 2/失败提示，不创建第二窗口）。
- 所有命令行参数、`--control-pipe`（必须 `\\.\pipe\...`）在边界校验；未知参数退出码 2。

### 1.2 修改 `skyultra/src/winbridge/lib.rs`（仅动两个 WP-F 桩）

- 原两处桩（`wb_tester_start`、`wb_tester_stop`）替换为真实实现（约 330 行，新增段起于 :612，`TesterProc` :616、`TESTER` :623、`tester_env_block` :644、`valid_tester_pipe` :687、`wb_tester_start` :701、`wb_tester_stop` :840）。
  - `wb_tester_start(pid: i32, pipe_ptr: *const u8, pipe_len: usize) -> i32`：
    - 校验：`pid < 0` → -1；`pipe_ptr` 空但 `pipe_len>0` 或反之 → -1；`pipe_len==0 && pipe_ptr null` 表示无管道 → 合法；非 UTF-8 / 不满足 `\\.\pipe\` 前缀、长度 ≥256、含 `"` 或控制字符 → -1；已有实例在跑（`TESTER` 槽非空）→ -1。
    - `GetModuleFileNameW(0)` 取宿主 exe 目录，要求同目录存在 `SkyUltraTester.exe`，否则 -1。
    - 命令行：`"<exe>" [--parent-pid N] [--control-pipe <pipe>]`；环境块在宿主环境基础上写 `SKYPRO_CONTROL_PIPE`（若有）与 `SKYPRO_PARENT_PID`（若 pid>0），大小写不敏感排序、双 NUL 结尾、UTF-16。
    - `CreateProcessW(app, cmd_mut, null, null, FALSE, CREATE_NO_WINDOW | CREATE_UNICODE_ENVIRONMENT, env_ptr, null, &si, &mut pi)`；`STARTUPINFOW.dwFlags=STARTF_USESHOWWINDOW`、`wShowWindow=SW_SHOWNOACTIVATE`。失败日志并 -1。
    - 成功：关 `hThread`，记槽 `{hProcess, pid}`，`flags |= FLAG_TESTER_ALIVE`，`ui::notify_refresh()`，日志 `wb_tester_start: launched pid=… parent_pid=… pipe=… cmd=…`，推事件 `EV_TESTER_STARTED`（`a = tester pid`，`b = 0`）。
    - 守护线程：`WaitForSingleObject(hProcess, INFINITE)` → `GetExitCodeProcess` → 清 `FLAG_TESTER_ALIVE`、`ui::notify_refresh()`、推 `EV_TESTER_EXITED`（`a = exit_code`，`b = 0`）、日志、**先清 `TESTER` 槽再 `CloseHandle`**（这样 `wb_tester_stop` 在锁内 `DuplicateHandle` 拿到句柄是安全的）。
  - `wb_tester_stop()`：
    - 槽内有句柄：锁内 `DuplicateHandle(DUPLICATE_SAME_ACCESS)` 取副本 → 解锁 → `FindWindowW("SkyUltraTesterWindow", null)` 发 `WM_CLOSE` → 等 1s；超时则 `TerminateProcess(handle, 1)` 再等 1s；关副本句柄；轮询槽清空（最多 1s，5ms 步长）→ 0；失败 -1。
    - 槽为空：`FindWindowW("SkyUltraTesterWindow", null)` 找独立启动的窗口 → 无则日志 `wb_tester_stop: no tester running` 返 -1；有则 `PostMessageW(WM_CLOSE)` 并轮询窗口消失（最多 1s）→ 0/-1。
- 环境块构建遵守 Win32 要求（按变量名大写排序；`=C:` 等伪变量保留），`CREATE_UNICODE_ENVIRONMENT` 必须与 UTF-16 环境块成对出现（否则 `CreateProcessW` 报 87 ERROR_INVALID_PARAMETER）。
- 未改 panel/ui/icon/gfx/clip/dlg、hooks/relay/vhid/driver、pipe.rs 或其他 WP 文件；未改根 `build.sh`。

### 1.3 修改 `skyultra/src/winbridge/ffi.rs`（仅末尾追加，append-only）

追加 WP-F 所需绑定（`WM_CLOSE`、`STARTF_USESHOWWINDOW`、`INFINITE`、`FindWindowW`、`TerminateProcess`、`CREATE_NO_WINDOW`、`GetEnvironmentStringsW`/`FreeEnvironmentStringsW`、`DUPLICATE_SAME_ACCESS`、`GetCurrentProcess`、`DuplicateHandle`、`CREATE_UNICODE_ENVIRONMENT`），全部 `#[allow(dead_code)]`；已有声明未动。

---

## 2. 验证结果（全部实测，Windows 11，Git Bash）

| # | 命令 / 步骤 | 结果 |
|---|---|---|
| 1 | `./src/tester/build.sh test` | **85 passed; 0 failed**（`rustc --test`，0.12s）。 |
| 2 | `./src/tester/build.sh` | 生成 `skyultra/dist/SkyUltraTester.exe`（513.5 KB）+ `patch_gui.py` 切 GUI 子系统；成功。 |
| 3 | `dist/SkyUltraTester.exe --self-test` | 41 项 CHECK 全 PASS，退出 0（含标题中/英、`SetWindowDisplayAffinity` 返回 0x11、分类判定、CLI/管道校验、注册表/语言解析）。 |
| 4 | `dist/SkyUltraTester.exe --smoke-test --lang zh` / `--lang en` | 10 项 CHECK 全 PASS，退出 0（约 0.24s，窗口创建后立刻自关，无残留进程）；标题开/关两态 PASS（`SkyproTester [防截屏开启 · sharingType=none]`、`SkyproTester [允许截屏 · sharingType=readOnly]`；en：`SkyproTester [Capture allowed · sharingType=readOnly]`）。 |
| 5 | `--help` / 错误参数 | `--help` 退出 0；未知参数退出 2。 |
| 6 | `--parent-pid 999999` 启动 | 约 1.0s 内自动关闭退出 0；无残留进程。 |
| 7 | 二次启动（单实例） | 第二实例被拦（CHECK `single_instance=FAIL already-running`，退出 1），无第二窗口。 |
| 8 | winbridge DLL 端到端（临时 harness，已删） | `bad_pid=-1 bad_pipe=-1 start=0 window_after_start=true dup_start=-1 stop=0 window_after_stop=false stop_again=-1`；耗时 1.25s。日志：`wb_tester_start: launched pid=43452 parent_pid=28568 pipe=- cmd="...SkyUltraTester.exe" --parent-pid 28568`；`wb_tester: exited pid=43452 exit_code=0`；`wb_tester_stop: stopped pid=43452`；`wb_tester_stop: no tester running`；`wb_tester_start: tester already running`。 |
| 9 | 管道 + 环境注入（临时探针替代 exe，已删） | 子进程 argv = `[<exe>, --parent-pid, 8152, --control-pipe, \\.\pipe\skypro-harness-test]`；env `SKYPRO_CONTROL_PIPE="\\.\pipe\skypro-harness-test"` 覆盖了父进程里的脏值 `stale-value`，`SKYPRO_PARENT_PID="8152"` 覆盖旧值 `1`，无关变量 `SKYPRO_STALE_TEST=stale` 保留。日志 `wb_tester_start: launched pid=9804 parent_pid=8152 pipe=\\.\pipe\skypro-harness-test cmd=…`。 |
| 10 | 根 `skyultra/build.sh`（改 lib.rs/ffi.rs 后） | 退出 0：`build: winbridge.dll up to date` / `build: SkyUltra.exe up to date` / `build: dist/` 列出 `SkyUltra.exe`、`SkyUltraTester.exe`、`winbridge.dll`。此前两次链接器瞬时 `LNK1104: 无法打开文件 winbridge.dll`，隔几秒重试即过（期间 tasklist 无相关进程；疑似杀软/并发占用，非代码问题）。 |
| 11 | `SkyUltra.exe --mock-ready` 启动/退出不受影响 | 启动后日志 `wb_init: ready=1 pid=31144`、`skyultra: started lang=0 setting=0 system=0 ready=1 mock_ready=1 mock_lang=-1`；向 `SkyUltraBridge` 窗口 `PostMessageW(WM_APP_QUIT=0x8006)` 后走正常退出链：`skyultra: quit requested` → `tray: icon removed` → `ui: shutdown requested` → `ui: message loop ended` → `wb_shutdown: done` → `skyultra: exit`；tasklist 无残留。 |
| 12 | 清理后 | `skyultra/src/tester/tmp/` 已删除，`dist/tmp_*.txt` 已删除；验证结束时 `dist/` 为 `SkyUltra.exe`、`SkyUltraTester.exe`、`SkyUltraTester.pdb`、`winbridge.dll`；无残留进程。注：写报告时复查 `dist/` 只见 `SkyUltraTester.exe` / `.pdb` / `winbridge.dll`（`SkyUltra.exe` 被其他线程并发构建/清理移走，非本线程操作）。 |

## 3. 没验证的内容及原因

- **真机防截屏效果**（用真实截屏/录屏工具确认 tester 窗口不出现在捕获画面里）：未做。仅通过 `GetWindowDisplayAffinity` 返回值（0x11）、标题与 self-test/smoke 校验了 API 生效；没有额外运行 OBS/截图工具做像素级验证。
- **对真实桌面的合成点击**（`SendInput` 路径的真实注入）：按任务约束**未做**（"不要发合成鼠标键盘事件到真实桌面"）；`synth.rs` 只做编译/结构校验与 self-test 中的分类/参数逻辑，未在真实桌面触发。
- **Raw Input `hDevice` 与低层钩子 `LLMHF_INJECTED`/`LLKHF_INJECTED` 的真实设备事件**：未用物理/虚拟 HID 生成真实输入（不允许改驱动/系统设置），分类器的判定逻辑由单测 + self-test 覆盖，窗口的 `WM_INPUT`/钩子注册路径由 smoke 覆盖（注册成功但无真实事件到达）。
- **与 Rattle `*.rt` 的完整联调**（主界面 `ToggleTester` 按钮触发 `wb_tester_start`/`wb_tester_stop`）：未做，因为当前 `skyultra/src/*.rt` 只有 `bridge.rt:366-371` 的包装声明，尚无调用点（属别的 WP 的 UI 集成工作）；DLL 侧已用 harness 验证真实启停 + 窗口出现/消失。
- **视觉/像素级 UI 校验**（自绘布局在真实 DPI/多显示器/中英文换行下的观感）：未做，仅 `--smoke-test` 状态检查与代码级布局单测。
- **Win10 旧版本 / 无 `WDA_EXCLUDEFROMCAPTURE` 的旧系统降级**：未测（当前环境 Win11）。

## 4. 遗留 / 待办

- `wb_tester_start` / `wb_tester_stop` 在 `*.rt` 侧暂无调用者：需要负责 app/panel 集成的线程在 `ToggleTester`（或对应 menu/panel 按钮）里调用 `bridge.rt` 包装（`EV_PANEL_BTN_TEST` 等），并把 `EV_TESTER_STARTED`(a=pid)/`EV_TESTER_EXITED`(a=exit_code) 接入事件循环；DLL 侧接口、事件与 `FLAG_TESTER_ALIVE` 已就绪。
- `wb_tester_start` 要求 `SkyUltraTester.exe` 与宿主 exe 同目录（`dist/` 下即满足）；独立 exe 也可直接双击/命令行启动。
- `wb_tester_stop` 在槽为空时会尝试关闭已存在的 `SkyUltraTesterWindow` 独立实例；若窗口不属于本进程且不响应 `WM_CLOSE`，既无句柄可 `TerminateProcess` 时返回 -1（设计如此）。
- 瞬时 `LNK1104` 链接错误偶发（重试即过），与本次改动无直接关系，留意根 `build.sh` 的并发/占用即可。
