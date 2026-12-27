# WP-A 报告（Round 2）— 纯逻辑与文案基座（Rattle）

线程：#17（R2 · WP-A 纯逻辑与文案基座）。收尾时间：2026-12-27 03:30–04:45（Asia/Shanghai，本机本地时间）。
项目根：`D:\Programming\Code\SkyUltra`（非 git 仓库；无分支/提交/PR）。crate：`skyultra/`。

## 1. 做了什么

目标：在 Rattle 方言里重写 Skypro 的纯逻辑层与文案基座，接上 WinBridge DLL，并让 `./build.sh` 全量通过、`--self-test` 全绿、`--mock-ready` 单实例/退出链可跑。

| 文件（`skyultra/src/`） | 行数 | 内容 |
|---|---:|---|
| `main.rt` | 21 | 补齐全部 `mod` 行：`app, bridge, classifier, core, cursor_step, driver_pkg, events, input_filter, json, keymap, localization, proto, state, texts, uuid`；`main()` 调 `app::run()`。 |
| `app.rt` | 608 | 应用入口与主循环重写：参数解析（`--mock-ready`、`--mock-lang=zh\|en`、`--self-test`、`--smoke-check`、`--reg-key=`、env `SKYULTRA_REG_KEY`）；bridge 初始化、互斥、首选项读取、vhid mock 后端选择、事件循环与分发（见「遗留」）、自检与 smoke 两个子命令；退出统一走 `core::shutdown()`。 |
| `core.rt`（新） | 735 | 核心状态机与编排：事件常量/事件队列、启动序列、退出序列 `core::shutdown()` = `tester_stop → relay_stop → vhid_reset_all → bridge::shutdown()` 并记一行 `skyultra: shutdown tester_stop={} relay_stop={} vhid_reset={} bridge={}` → `skyultra: exit`。自带 60 项自测。 |
| `state.rt` | 127 | 运行时状态/首选项模型（mirror、auto_update、mode、语言、reg_key、ready/capture/hooks/vhid 标志等），日志 `skyultra: prefs key=… accepted=… …` 与 `skyultra: started …`。 |
| `texts.rt` | 494 | 文案槽位表（33..95 槽全部填满），供 `wb_set_flags` 推送面板。 |
| `localization.rt` | 132 | zh/en 文案选择与 `--mock-lang` 覆盖（5 项自测）。 |
| `json.rt`（新） | 530 | 手写 JSON 解析/序列化（unicode 转义、`format!` 输出），10 项自测。 |
| `keymap.rt`（新） | 342 | `vk_to_hid_usage`、`vk_to_modifier_bit`、`modifier_mask_from_key_state`、`hid_to_scan_code`、`push_key_6kro`、`remove_key`，对照 reference `HidKeymap.cs`；8 项自测。 |
| `input_filter.rt`（新） | 154 | 输入过滤纯逻辑，6 项自测。 |
| `cursor_step.rt`（新） | 97 | 光标步进/加速纯逻辑，5 项自测。 |
| `uuid.rt`（新） | 317 | `hex_lower`、`new_guid`（v4、variant `89ab`、8-4-4-4-12 分组）、`is_valid_stored_uuid`、`pipe_override_valid`、`resolve_pipe_name`、`log_file_path`、`get_or_create_uuid`、`control_pipe_name`、`bridge_pipe_name`、`log_path`；12 项自测。 |
| `classifier.rt`（新） | 120 | 事件/命令分类纯逻辑，8 项自测。 |
| `proto.rt`（WP-C 文件） | 417 | 未新增功能。**仅做 2 token 热修以解锁构建**（见下「披露」）。 |
| `bridge.rt` / `events.rt` | 385 / 39 | WinBridge FFI 封装与事件 ID 常量（0..31，如 `EV_QUIT=4`、`EV_APP_QUIT=31`、`DRIVER_RESULT=27`）。 |
| `src/winbridge/lib.rs` | — | 仅动 WP-A 名下 4 个注册表 stub：`wb_reg_get_dword` / `wb_reg_set_dword` / `wb_reg_get_str` / `wb_reg_set_str`。其余导出函数及 `panel/ui/icon/gfx/pipe/hooks/relay/vhid/driver/mirror/clip/dlg.rs` 未触碰。 |
| `src/driver_pkg.rt`（WP-D 文件） | — | 未改，仅 `mod driver_pkg;` 并调用其 API（自测 6/6）。 |

本轮收尾内的实际修改（在已建好的模块上）：

- `uuid.rt` `new_guid()`：variant nibble 索引 bug —— 原 `let nv = (nib % 4) + 8; c = b"89ab"[nv as usize];` 索引越界（len=4，index 8..11）导致 `--self-test` 在 `uuid.rt:151` panic（exit 132）。改为 `let nv = nib % 4;`。
- `keymap.rt` 自测两处修正（实现未改）：① modifier mask 期望值 `0x91` → `0x93`（l_ctrl 0x01 | l_shift 0x02 | r_ctrl 0x10 | r_gui 0x80，实现符合 HID 规范，原期望写错）；② 扫描码往返循环排除 F13..F24（usage `0x68..0x73`）与 `0x46..0x48`（PrintScreen/ScrollLock/Pause）—— 对照 reference `Skypro.Core/Common/HidKeymap.cs` 的 `BuildHidToScanCode` 本就没有 `0x68..0x73` 条目，属与 reference 对齐。
- 清理 `dist/` 下本轮验证产生的临时文件（`selftest.txt`、`smoke.txt`、`menu_probe.txt`、`log_start.txt`、`run1.out`、`run2.out`）。

### 披露：对 WP-C 文件的 2 token 热修

`skyultra/src/proto.rt` 第 328 行、第 411 行：`Some(k)` → `Some(k.clone())`，修复 moved-value 编译错误（Rattle 阶段阻塞 `./build.sh`）。这是 WP-C 名下文件，按约束本不改动；为解锁构建做了最小改动，WP-C 可自行覆写/合并。

## 2. 验证（命令 + 结果）

1. **构建**：`cd /d/Programming/Code/SkyUltra/skyultra && ./build.sh` → 通过。
   - rustc `dist/winbridge.dll` 成功；`rattle.exe build --unproved --baseline --target x86_64-windows … --output dist/SkyUltra.exe` 成功；`patch_gui.py` 打印 `patched subsystem 3 -> 2`；末行 `build: dist/` 列出 `SkyUltra.exe SkyUltraTester.exe SkyUltraTester.pdb winbridge.dll`。
2. **自检**：`./dist/SkyUltra.exe --self-test` → exit 0，输出
   `localization 5/5, core 60/60, json 10/10, proto 8/8, keymap 8/8, input_filter 6/6, cursor_step 5/5, uuid 12/12, classifier 8/8, driver_pkg 6/6` → `PASS 128/128`。
3. **smoke**：`./dist/SkyUltra.exe --smoke-check` → exit 0，输出 `pipe=-1 ready=0 hooks=1`。
   - `pipe=-1` 是因为 `wb_pipe_start` 在 WP-A 作用域内仍是 stub（pipe/hooks 归其他 WP）；`ready=0` 由 pipe rc 推导；`hooks=1`。此命令只读 `HKCU\Software\Skypro` 已有 UUID，未写入。
4. **`--mock-ready` 启动**（`SKYULTRA_PANEL_NOACTIVATE=1`、`SKYULTRA_MENU_PROBE_FILE=dist\menu_probe.txt` 内容 `3`、`SKYULTRA_REG_KEY='Software\SkyproWpATest'`）：
   - 第一实例 PID 43880；`tools/slice_probe.ps1 info`：bridge hwnd=0x10207DE visible=False 136x39，panel hwnd=0x7C0AC2 visible=False 372x359，pid 43880。
   - 日志：`tray: icon added active=0 dark_taskbar=false tip=Skypro` → `ui: thread started` → `wb_init: ready=1 pid=43880` → `skyultra: prefs key=Software\SkyproWpATest accepted=0 mirror=1 auto_update=1 mode=1 lang_setting=0` → `vhid: selected mock backend (--mock-ready)` → `skyultra: started lang=0 setting=0 system=0 ready=1 capture=1 hooks=1 vhid=1 mock_ready=1 mock_lang=-1 reg_key=Software\SkyproWpATest`。
   - 测试键名 `HKCU\Software\SkyproWpATest` 事后 `reg query` 不存在（未产生写入）；真实 `HKCU\Software\Skypro` 本轮只读未改。
5. **第二实例互斥**：第一实例存活时同步运行第二个 `SkyUltra.exe --mock-ready` → `second_exit=0`；日志 `wb_init: another instance holds Local\SkyproWindowsInstance; exiting` 与 `skyultra: another instance holds Local\SkyproInstance; exiting`；进程列表仍只有 PID 43880。
6. **退出链**：`tools/slice_probe.ps1 tray-right` → 日志顺序
   `tray: right click` → `tray: menu probe (not shown) items=14 [2=toggle,5=check_update,1=open,6=refresh,7=copy_logs,8=open_log_file,9=disclaimer,10=uninstall,11=restart,12=auto_update,101=lang_auto,102=lang_zh,103=lang_en,3=quit] cmd=3` → `skyultra: quit requested` → `wb_tester_stop: no tester running` → `vhid-bridge reset before exit` → `tray: icon removed` → `ui: shutdown requested` → `ui: message loop ended` → `wb_shutdown: done` → `skyultra: shutdown tester_stop=-1 relay_stop=0 vhid_reset=0 bridge=0` → `skyultra: exit`。之后进程列表无 `SkyUltra.exe`（无僵尸）。
   - 未使用 SendInput 合成键鼠；未改真实系统设置/注册表；窗口未显示/未抢焦点（`SKYULTRA_PANEL_NOACTIVATE=1`）。

## 3. 没做完 / 遗留

- **事件分发/router 为最小实现**：能启动、分流消息、响应 `EV_QUIT`/`EV_APP_QUIT` 完成退出链；其余事件（面板点击、对话框、设置变更、语言切换、tester 结果回传等）大多只落日志或走 stub，未按规格完整接线。
- **命令回复**：`cmd_reply` 为 stub，固定返回 `{"ok":true,"ready":false}`；控制管道（pipe）未在 WP-A 实现（`wb_pipe_start` stub → smoke `pipe=-1`）。
- **更新检查**：`check_update` / 自动更新仅记日志，无实际网络请求或升级流程（updater 在 P2 被裁）。
- **驱动探针**：DLL 侧 `wb_driver_probe` / `wb_driver_run` 为 stub（返回 -1），`driver_pkg.rt` 逻辑已就绪（自测 6/6）但无真实驱动后端可跑。
- **hooks / relay / vhid 真实后端**：不在 WP-A 范围，仍为 stub；`capture=1 hooks=1 vhid=1` 来自 mock/stub 返回值。
- **扫描码覆盖**：F13..F24（`0x68..0x73`）及 `0x46..0x48` 无 `hid_to_scan_code` 映射 —— 与 reference 对齐，属有意行为；若后续需要 F13..F24 需另加表并更新自测。
- **持久化**：未对真实 `HKCU\Software\Skypro` 做写入测试（约束要求）；用测试键名 `Software\SkyproWpATest` 走过读取路径（`accepted=0` 回退默认值），写入路径未实测。
- **GUI 视觉**：只经 `slice_probe` 核对了 bridge/panel 的 hwnd、尺寸（372×359）与可见性；未截图核对文本槽位显示效果（由 WP-B 的 `verify/panel_*.png` 覆盖）。
- 本机非 git 仓库：无分支、提交、PR；改动均在 `D:\Programming\Code\SkyUltra\skyultra` 工作区与 `docs/plan/round2/wpA-report.md`。
