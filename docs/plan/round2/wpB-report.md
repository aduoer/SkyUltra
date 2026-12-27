# WP-B 报告（Round 2）— WinBridge UI 层

线程：#23（接手 #18/#21/#22）。时间：2026-12-27 03:10–03:40（Asia/Shanghai，本机本地时间）。
项目根：`D:\Programming\Code\SkyUltra`（非 git 仓库）。

## 0. 接手时现状（#21 留下的）

- `skyultra/src/winbridge/` 下 `clip.rs`、`dlg.rs` 已新建；`panel.rs`、`ui.rs`、`ffi.rs`、`lib.rs` 已扩；
  `icon.rs` 仍是 round-1 的 32×32 纸飞机（+绿点）。
- `lib.rs` 的 4 个 WP-B stub 已接到 `clip::`（`wb_os_build` / `wb_restart_self` / `wb_open_log_file` / `wb_copy_logs_tail`），
  `mod clip; mod dlg;` 已加。
- `ui.rs::shutdown_ui()` 已带 `push_event(EV_QUIT,0,0)` + `set_exiting()`（wp0-contracts §9 的僵尸缺陷已修）。
- `clip::restart_self()` 已是「先 `wb_release_mutex()` 再 `CreateProcessW --restarted`」。
- 接手时 `./build.sh` 通过（dist 时间 03:07），`--mock-ready` 实例能出 372×277 就绪视图。

## 1. 本轮改了什么

| 文件 | 改动 |
|---|---|
| `skyultra/src/winbridge/panel.rs` | ① **视图位解码 bug**：`flags & FLAG_VIEW_MASK` 后没右移 `FLAG_VIEW_SHIFT`，`VIEW_GATE(1)`/`VIEW_DASHBOARD(2)` 永远匹配不到 → 只要 Rattle 用 `wb_set_flags` 就永远显示免责声明。改成 `(flags & FLAG_VIEW_MASK) >> FLAG_VIEW_SHIFT`。② **槽位「非空即状态」启发式失效**（WP-A 的 `texts.rt` 会把 33..95 全部槽无条件填满）：`footer_status()` 改为先按 view/state 推五态槽（Disclaimer→`SLOT_FOOTER_DISCLAIMER`、Gate→`SLOT_FOOTER_SETUP`、Dashboard→RUNNING/MIRROR_ONLY/HID_ONLY/PAUSED），空才退回 `SLOT_FOOTER_STATUS`。③ 第三行子状态改 `row3_sub()` / `row3_action()`：busy 旗标→`SLOT_ROW3_SUB_BUSY`；若变体槽 51..58 中**恰好一个**非空（Rattle 条件驱动）就用它；否则用 legacy 动态槽 `SLOT_ROW3_SUB`(10)/`SLOT_ROW3_ACTION`(11)；再退到 READY/MISSING 静态槽。`hit_test` 与 `gate_row_action` 统一走 `row3_action()`。④ 确认框叠层：文本层在对话框打开时把 `dim_a=0.32` 把底层文字一起变暗，并用 `ExcludeClipRect` 把底层文字裁出对话框卡片，对话框文字再 `SelectClipRgn(0)` + `dim_a=0` 画清晰。 |
| `skyultra/src/winbridge/ui.rs` | ① **G-11 卸载确认框接线**：托盘/溢出菜单的「卸载」项（`CMD_TRAY_UNINSTALL` / `CMD_UNINSTALL`）以前直接 `push_event(EV_OVERFLOW_UNINSTALL)`，现在改为 `open_uninstall_dialog()`：必要时 `show_panel`，`dlg::set_dialog_open(true)` + 重绘；面板上的确认/取消点击再推 `EV_DLG_CONFIRM`/`EV_DLG_CANCEL`（a=0）。② `hide_panel_logged()`：面板隐藏（Esc / 点外 / 失活 / 托盘右键）时若确认框开着，关闭叠层并推 `EV_DLG_CANCEL`（退出/`quit` 路径不推）。③ `kb_hook`：确认框打开时 Esc 不再触发隐藏面板（由面板 `WM_KEYDOWN` 取消对话框）。 |
| `skyultra/src/winbridge/icon.rs` | 托盘图标由 PR17 纸飞机（+绿点）换成 macOS 模板小飞机（F2 / G-03 / `SkyProAppDelegate.swift:223-345` 逐段移植）：22×17 逻辑几何在 32×32 画布光栅化；0=只描边、1=实心形状裁到中线以左（半填）、2=机身+下翼+飞行员头全填；深色任务栏近白描边 / 浅色任务栏深墨色（替代 `isTemplate` 自动反色）；绿点去掉。另保留 `logo_bgra()`（原纸飞机+绿点）给面板头部 34×34 应用图标用（`panel::blit_icon` 改调它，G-39 的 macOS AppIcon 内嵌仍未做）。 |
| `skyultra/src/winbridge/ffi.rs` | 末尾追加 WP-B 块：`ExcludeClipRect`、`SelectClipRgn`（gdi32）。只追加，未改既有行。 |
| `skyultra/verify/panel_gate_zh.png`、`panel_ready_zh.png` | 用最终构建重新截图更新（372×359 / 372×277）。 |

未改：`src/*.rt` 全部、`pipe/hooks/relay/vhid/driver/mirror`（尚不存在）、`state.rs`、`docs/spec`、`docs/plan/round1`、`lib.rs`（#21 已接好，本轮未再动）。

## 2. 验证（命令 + 结果）

1. **构建**：`cd skyultra && ./build.sh`
   - WinBridge DLL：`build: rustc winbridge.dll` 成功（每项改动后都跑过；最终 `dist/winbridge.dll` 03:31:13，含全部本轮改动）。
   - Rattle exe：**交回时全量构建卡在 Rattle 步骤，不是 WP-B 的问题**：03:29 起 `src/state.rt:4` 多了 `use crate::core::{…}`、`src/core.rt` 03:24 新增，但 `src/main.rt`（21:24，未变）还没有 `mod core;` → `error: nothing named 'core' is in scope`。我在 `$TEMP/srctest` 里复制了一份 `.rt` 试过：补上 `mod core;` 后接着报 `crate::json` 不在作用域；把所有现有模块都写进 `main.rt` 后，剩下 2 个 `moved-value` 错误在 `proto.rt:409/411`（WP-C 的文件）。所以 `src/*.rt` 现在是 WP-A/WP-C 的在途状态。
   - 影响：**失败的那次 rattle 构建把 `dist/SkyUltra.exe` 清掉了**（现在 dist 只有 `winbridge.dll`、`SkyUltraTester.exe/.pdb`）。第 2 节里所有跑真实 exe 的验证（第 2–6 项）是在 03:26 的最后一次成功构建上做的（当时的 `winbridge.dll` 03:26/`SkyUltra.exe` 03:26）；之后我又改了 `ui.rs::kb_hook`（对话框打开时 Esc 不再隐藏面板）并重建了 DLL（03:31），但 exe 没了、没法再用真实进程复跑；最终 DLL 用进程内探针（`su_view_probe.ps1`，直接 `wb_init`+`wb_set_flags`）验过：372×277 正常、`wb_shutdown` 日志正常。等 `.rt` 修好后再跑一次 `./build.sh`，`--mock-ready`/互斥/退出链应当照第 2–4 项原样通过。
2. **`--mock-ready` 启动 + 单实例互斥**（`SKYULTRA_PANEL_NOACTIVATE=1`、`SKYULTRA_MENU_PROBE_FILE=<temp>/su_probe.txt`）：
   - `slice_probe.ps1 info`：`bridge hwnd=...` / `panel hwnd=...` 正常，pid 唯一。
   - 第二个 `SkyUltra.exe --mock-ready` → `second exit=0`，日志 `wb_init: another instance holds Local\SkyproWindowsInstance; exiting`。
3. **托盘菜单退出链**：探针文件写 `3` + `slice_probe.ps1 tray-right`，日志顺序
   `tray: right click → tray: menu probe (not shown) items=14 […3=quit] cmd=3 → skyultra: quit requested → tray: icon removed → ui: shutdown requested → ui: message loop ended → wb_shutdown: done → skyultra: exit`，进程退出，无僵尸（`tasklist` 无 SkyUltra.exe）。
   - 注：托盘菜单现为 14 项（不是 3 项）——按 G-04/F3 扩到完整菜单；legacy id 1/2/3 保留，探针 cmd=3 仍是退出。
4. **就绪视图 372×277**：`tray-left` → `slice_probe.ps1 shot` → `verify/panel_ready_zh.png`。底栏左端「运行中」（修五态前是 WP-A 的占位「状态」）。
5. **门槛视图 372×359**（无 `--mock-ready`）：`verify/panel_gate_zh.png`。三行 = 窗口捕获接口（绿点·已就绪）/ 低级输入钩子（琥珀·安装失败 + 重试）/ 内核虚拟 HID 驱动（琥珀·「需安装签名 Interception 或 VHF 驱动」+ 一键安装）；脚注 + 底栏「等待授权（WP-A 当前文案是『完成设置』）+ 测试 + 复制日志 + …」。
6. **确认框（G-11）**：`panel-click 340 330`（… 按钮）+ 探针 cmd=106 → 日志 `panel: uninstall confirm dialog opened`；截图 372×359 叠层（压暗 + 卡片 + 取消/确认）；`panel-click 115 224`（取消）→ `panel: dlg cancel`；再开后 `esc`（`slice_probe.ps1 esc`）→ 对话框关闭、面板保持打开；`panel-click 257 224`（确认）→ `panel: dlg confirm`。
7. **免责声明视图 / 复审视图 / 驱动忙碌态**（Rattle 侧还没接 `wb_set_flags`，用 scratch 的 DLL 驱动探针 `su_view_probe.ps1` 直接调 `wb_init`/`wb_set_state`/`wb_set_text`/`wb_set_flags`/`wb_panel_show`）：
   - view=Disclaimer + `FLAG_DISCLAIMER_VISIBLE`：372×430，标题「免责声明」、琥珀胶囊、主句 + 三条要点、「同意并继续 / 退出」、底栏「MIT 开源 · 100% 本地运行」。
   - view=Disclaimer 且已接受（复审）：胶囊显示就绪、单按钮「关闭」。
   - view=Gate + `FLAG_DRIVER_BUSY`：第三行按钮换成琥珀转圈、底栏「等待授权」。
   - 顺带用该探针抓到并修了第 1 节的视图位 bug。
8. **Toast**（探针 `wb_toast(0)`，文案槽由探针填）：`SkyUltraToast` 窗口 192×36 深色胶囊白字，2.6s 后自动隐藏。
9. **`wb_os_build`**（同一探针）：返回 `26300`（本机 Windows 11 当前构建号）。
10. **`wb_copy_logs_tail`**（探针）：返回 0；剪贴板（`Get-Clipboard`）拿到 ~22 KB 日志尾部文本，末尾是当次 `wb_init: ready=1 pid=…`。
11. **托盘图标三态/深浅**（`iconprobe` 小 rustc 探针把 `icon::render_bgra(0/1/2, true/false)` 写成 BMP 目视）：空心描边 / 左半填 / 全填 × 深底近白 / 浅底深墨；`logo_bgra` 仍是蓝色方块纸飞机。16px 降采样后三态可分辨。
12. **验收要求的其余项**：Esc 关面板（`slice_probe.ps1 esc` → `panel: hidden reason=esc`）、`WM_ACTIVATE` 失活关面板逻辑未变、`…` 溢出菜单 14 项（lang auto/zh/en、测试面板、复制日志、刷新、免责声明、复制控制管道、日志目录、检查更新、自动检查更新、重启、卸载、退出）探针日志可读。

## 3. 没验证 / 受限项

- **托盘图标的真实托盘观感**：桌面被前台应用盖住，全屏截图抓不到任务栏；只做了位图探针目视，没有截到实际 16×16 托盘渲染。
- **点外关闭 / 失活 / 真实鼠标**：约束不许合成输入，只用消息探针验了 Esc 与对话框点击（`slice_probe panel-click` 是 PostMessage 面板，不算合成输入）。
- **`wb_open_log_file`**：会拉起默认编辑器抢焦点，没实跑（代码路径与既有 `wb_open_log_folder` 同 `ShellExecuteW` 用法）。
- **`wb_restart_self`**：会拉起第二个真进程，没在验收里实跑；代码顺序（先 `wb_release_mutex` 再 `CreateProcessW --restarted`）是 #21 写的，本轮只复核。`wb_init` 对 `--restarted` 的互斥量重试等待（G-17 计划里的 ≤3s）**没有实现**（先释放后起进程，正常时序无竞争；若需要可加）。
- **免责声明门 / 复审 / 门槛 busy 的端到端**：要等 WP-A 在 `app.rt` 调 `wb_set_flags`（View/Tray/DisclaimerVisible/DismissClick/DriverBusy 位）后才能从真实 Rattle 触发；本轮用 DLL 探针验了视图渲染。
- **Rattle 侧新事件消费**：`EV_DLG_CONFIRM/CANCEL`、`EV_MENU_COPY_LOGS`、`EV_MENU_OPEN_LOG_FILE`、`EV_MENU_RESTART`、`EV_MENU_DISCLAIMER`、`EV_MENU_REFRESH`、`EV_GATE_ROW2/3_ACTION` 目前在 `app.rt` 里都还没有分支（WP-A 未落地），所以这些 DLL 出口只验到「事件已推/日志已打」。

## 4. 遗留 / 给 lead 的决定点

0. **构建阻塞（不是 WP-B 的文件，我没动）**：`src/main.rt` 需要挂上 `mod core;`（以及 `mod json;` 等——见第 2 节第 1 条），之后还要修 `proto.rt:409/411` 的 moved-value（WP-C）。修好后重跑 `./build.sh` 即可恢复 `dist/SkyUltra.exe`。
1. **溢出菜单项数**：任务书写「… 溢出菜单 7 项」（PR17 基线），而 G-16 / F7 要求 macOS 完整菜单（更新项、刷新状态、语言子菜单、免责声明、检查更新…、自动检查更新、打开/关闭测试面板、复制运行日志、打开日志文件、一键卸载内核驱动…、重启、退出）。本轮按 G-16 实现（14 项，legacy id 101–107 保留）。若要退回 7 项请说一声（`ui.rs::show_overflow_menu` 一处可裁）。
2. **托盘右键菜单**同理会多出 F3 的项（打开面板、刷新、复制日志、打开日志文件、免责声明、卸载、重启、自动检查更新、语言子菜单、退出），G-04 只列了最小集；本轮的 `menu_flags_eff()` 仍与 G-04 的 8 个位一致（toggle_all 可用/勾选、check_update 可用、has_update、disclaimer_disabled、uninstall_enabled、auto_update_checked、tools_busy）。
3. **文案（WP-A `texts.rt`）与 02 规格的差距**（不是 WP-B 文件，供 WP-A 对齐）：
   - `SLOT_DISCLAIMER_PILL` 现为「首次启动 / First run」，02 F1 要「免责声明 / Notice」；
   - `SLOT_DISCLAIMER_SUB` 现为「使用前请阅读以下说明」，F1 要「请阅读并确认使用声明 / Review disclaimer to continue」；
   - 免责声明主句/三条要点是缩写版，不是 F1 逐字；
   - `SLOT_FOOTER_SETUP` 现为「完成设置」，G-15 要「等待授权 / Setup」；`SLOT_FOOTER_RUNNING` 是「运行中」，G-15 要「运行正常」；
   - 卸载确认框标题/正文是短版（「卸载驱动 / 确认卸载内核虚拟 HID 驱动?」），G-11/F8 要长版（「确认卸载 Skypro 内核驱动组件？」+ 三条要点）。
4. **第三行四子状态**：DLL 侧已支持「变体槽 51..58 恰一个非空 → 用它；否则用 legacy 动态槽 10/11」。因为 `WbState` 没有 driver 子状态字段，WP-A 若要让「版本不匹配/未激活」两态从 Rattle 驱动，要么在 `texts.rt` 里只填对应变体槽，要么走 legacy `SLOT_ROW3_SUB`/`SLOT_ROW3_ACTION` 动态文案。
5. **G-39 应用图标**：头部 34×34 仍是 PR17 纸飞机（`logo_bgra`），未内嵌 macOS `AppIcon.icns`；exe 图标也没设。
