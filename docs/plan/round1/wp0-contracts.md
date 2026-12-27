# WP-0 接口契约冻结（Round 1）

状态：冻结。本文件是 Round 1 全部 WP（A/B/C/D/E/F）之间 ABI 边界的唯一清单。
任何改动都必须同步修改本表与对应的两侧代码（Rattle 侧 `skyultra/src/*.rt`，
Rust 侧 `skyultra/src/winbridge/*.rs`）。两侧镜像无编译期校验，靠 `wb_abi_version()` 自检。

## 1. 文件所有权（WP-0 独占，其他 WP 不得改写，只能追加）

| 文件 | WP-0 所做改动 |
|---|---|
| `skyultra/src/events.rt` | 追加 EV 16..31（i32） |
| `skyultra/src/texts.rt` | 追加 SLOT 33..95（i32）+ 占位文案（归属 WP 替换） |
| `skyultra/src/bridge.rt` | 追加 `WbCounters`、全部新 `wb_*` extern 声明与薄封装 |
| `skyultra/src/winbridge/state.rs` | `NUM_SLOTS=96`；EV/SLOT 镜像；`FLAG_*`/`MENU_FLAG_*`；`WbCounters`；`Shared` 新增 `flags`/`menu_flags`/`update_ver` |
| `skyultra/src/winbridge/lib.rs` | 全部新 `wb_*` 导出（`wb_abi_version`/`wb_state_sizeof`/`wb_release_mutex` 与 flags setter 为真实现，其余为带类型的 stub） |
| `skyultra/src/main.rt` | 未改（当前无新 Rattle 模块） |
| `skyultra/src/winbridge/ffi.rs` | 未改（WP-0 不需要新的 Win32 绑定；后续 WP 如需新 API，只允许在 extern 块**末尾追加**，不得改既有签名） |

后续 WP 需要新的 Rust 模块时：新建 `skyultra/src/winbridge/<name>.rs` 并在 `lib.rs` 加 `mod <name>;` 一行；需要新的 Win32 绑定只允许往 `ffi.rs` 末尾追加。

## 2. ABI 自检

```c
wb_abi_version() == ((sizeof(WbState) << 16) | NUM_SLOTS) == (60 << 16) | 96 == 0x003C0060 (3932256)
wb_state_sizeof() == 60
```

- `WbState` 冻结为 **15 × i32，sizeof = 60**。`skyultra/src/state.rt` 以 15 个字段的字面量构造 `WbState`，不可增删字段。
- 约定：WP-A 在 `app.rt` 启动时调用 `bridge::abi_version()` 一次，不等 3932256 即写日志并退（当前 `app.rt` 尚未接线，归属 WP-A）。
- 新结构体一律 `#[repr(C)]`、全 `i32` 字段、按指针传入/写出；无 `i64`/`f32`/`f64`/按值结构体。

## 3. 事件号（`wb_next_event` 填 `WbEvent { kind: i32, a: i32, b: i32 }`）

`events.rt` EV_* ↔ `state.rs` EV_* 同名同值。

| id | 名称 | a | b | 归属 |
|---|---|---|---|---|
| 0 | `EV_NONE` | – | – | 既有 |
| 1..15 | 既有（TRAY_LEFT … OVERFLOW_UNINSTALL） | – | – | 既有，冻结不动 |
| 16 | `EV_MENU_CHECK_UPDATE` | 0 | 0 | WP-A |
| 17 | `EV_MENU_REFRESH` | 0 | 0 | WP-A/UI |
| 18 | `EV_MENU_COPY_LOGS` | 0 | 0 | WP-B |
| 19 | `EV_MENU_OPEN_LOG_FILE` | 0 | 0 | WP-B |
| 20 | `EV_MENU_RESTART` | 0 | 0 | WP-B |
| 21 | `EV_MENU_DISCLAIMER` | 0 | 0 | WP-A |
| 22 | `EV_GATE_ROW2_ACTION` | 0 | 0 | WP-E |
| 23 | `EV_GATE_ROW3_ACTION` | 0 | 0 | WP-D/A |
| 24 | `EV_SYS_LANG_CHANGED` | `sys_lang` (0=zh,1=en) | 0 | WP-A |
| 25 | `EV_DLG_CONFIRM` | `kind` (0=uninstall) | 0 | WP-A |
| 26 | `EV_DLG_CANCEL` | `kind` (0=uninstall) | 0 | WP-A |
| 27 | `EV_DRIVER_RESULT` | `(stage << 1) \| ok_flag` | `code`（负=HRESULT/错误码，>=0=阶段结果） | WP-D |
| 28 | `EV_CMD_REQUEST` | `client_id` | 0 | WP-C |
| 29 | `EV_TESTER_STARTED` | `pid` | 0 | WP-F |
| 30 | `EV_TESTER_EXITED` | `exit_code` | 0 | WP-F |
| 31 | `EV_APP_QUIT` | 0 | 0 | WP-B（DLL 内部关闭 `WM_APP_QUIT` 时投递） |

新事件号从 **16** 起；32 起未分配。

## 4. 文案槽位（`wb_set_text(slot, ptr, len)`，`NUM_SLOTS = 96`）

`texts.rt` SLOT_*（i32）↔ `state.rs` SLOT_*（usize）同名同值。0..32 为既有槽位（冻结，不动）。33..95 为 WP-0 新冻结槽位；`texts.rt` 现为占位文案，由各归属 WP 替换：

| 槽 | 名称 | 槽 | 名称 | 槽 | 名称 |
|---|---|---|---|---|---|
| 33 | `SLOT_DISCLAIMER_TITLE` | 54 | `SLOT_ROW3_SUB_VERSION_MISMATCH` | 75 | `SLOT_MENU_UPDATE_VER` |
| 34 | `SLOT_DISCLAIMER_SUB` | 55 | `SLOT_ROW3_ACTION_REINSTALL` | 76 | `SLOT_MENU_TOGGLE_DISABLED` |
| 35 | `SLOT_DISCLAIMER_PILL` | 56 | `SLOT_ROW3_SUB_MISSING` | 77 | `SLOT_MENU_TOGGLE_PAUSE` |
| 36 | `SLOT_DISCLAIMER_BODY` | 57 | `SLOT_ROW3_ACTION_INSTALL` | 78 | `SLOT_MENU_TOGGLE_ENABLE` |
| 37 | `SLOT_DISCLAIMER_POINT1_TITLE` | 58 | `SLOT_ROW3_SUB_BUSY` | 79 | `SLOT_MENU_CHECK_UPDATE` |
| 38 | `SLOT_DISCLAIMER_POINT1_DETAIL` | 59 | `SLOT_TRAY_TIP_FULL` | 80 | `SLOT_MENU_REFRESH` |
| 39 | `SLOT_DISCLAIMER_POINT2_TITLE` | 60 | `SLOT_TRAY_TIP_PARTIAL` | 81 | `SLOT_MENU_DISCLAIMER` |
| 40 | `SLOT_DISCLAIMER_POINT2_DETAIL` | 61 | `SLOT_TRAY_TIP_IDLE` | 82 | `SLOT_MENU_AUTO_UPDATE` |
| 41 | `SLOT_DISCLAIMER_POINT3_TITLE` | 62 | `SLOT_FOOTER_STATUS` | 83 | `SLOT_MENU_TEST_PANEL_OPEN` |
| 42 | `SLOT_DISCLAIMER_POINT3_DETAIL` | 63 | `SLOT_FOOTER_AGREE` | 84 | `SLOT_MENU_TEST_PANEL_CLOSE` |
| 43 | `SLOT_DISCLAIMER_AGREE` | 64 | `SLOT_FOOTER_SETUP` | 85 | `SLOT_MENU_COPY_LOGS` |
| 44 | `SLOT_DISCLAIMER_QUIT` | 65 | `SLOT_FOOTER_RUNNING` | 86 | `SLOT_MENU_OPEN_LOG_FILE` |
| 45 | `SLOT_DISCLAIMER_REVIEW_TITLE` | 66 | `SLOT_FOOTER_MIRROR_ONLY` | 87 | `SLOT_MENU_UNINSTALL` |
| 46 | `SLOT_DISCLAIMER_REVIEW_CLOSE` | 67 | `SLOT_FOOTER_HID_ONLY` | 88 | `SLOT_MENU_RESTART` |
| 47 | `SLOT_ROW1_ACTION` | 68 | `SLOT_FOOTER_PAUSED` | **89** | **`SLOT_MENU_EXIT`**（见下） |
| 48 | `SLOT_ROW1_STATUS` | 69 | `SLOT_FOOTER_DISCLAIMER` | 90 | `SLOT_MENU_LANG` |
| 49 | `SLOT_ROW2_STATUS` | 70 | `SLOT_COPY_LOGS` | 91 | `SLOT_DLG_UNINSTALL_TITLE` |
| 50 | `SLOT_ROW3_STATUS` | 71 | `SLOT_TOAST_COPIED` | 92 | `SLOT_DLG_UNINSTALL_BODY` |
| 51 | `SLOT_ROW3_SUB_READY` | 72 | `SLOT_TOAST_LOGS_EMPTY` | 93 | `SLOT_DLG_CONFIRM` |
| 52 | `SLOT_ROW3_SUB_NOT_ACTIVE` | 73 | `SLOT_TOAST_NO_LOGS` | 94 | `SLOT_DLG_CANCEL` |
| 53 | `SLOT_ROW3_ACTION_RESTART` | 74 | `SLOT_TOAST_TEXT` | 95 | `SLOT_ROW2_ACTION_GRANT` |

**命名偏差：** 规划稿原拟槽 89 名为 `SLOT_MENU_QUIT`，与既有槽 17 `SLOT_MENU_QUIT` 重名。冻结为 **`SLOT_MENU_EXIT`**（Rattle 与 Rust 两侧一致，代码内已注释）。槽 17 保持原义。

## 5. `wb_set_flags(u32)` 位布局（`state::FLAG_*`）

新增的非 ABI 状态（view/tray/driver_busy 等）**不进 `WbState`**，统一走 `wb_set_flags` 位掩码，保持 `WbState` 15 字段不变（偏离 G-01/G-03/G-12 设想里把 view/tray_state/driver_busy 放进 `WbState` 的做法）。

| 位 | 常量 | 含义 |
|---|---|---|
| 0 | `FLAG_VHID_SWALLOW` | ready && vhid_on（hooks 热路径读） |
| 1 | `FLAG_MIRROR_ON` | 镜像开启 |
| 2 | `FLAG_DISCLAIMER_VISIBLE` | 免责声明可显示 |
| 3 | `FLAG_PANEL_DISMISS_CLICK` | 允许点击外部关闭面板 |
| 4 | `FLAG_DRIVER_BUSY` | 驱动操作进行中 |
| 5 | `FLAG_TESTER_ALIVE` | tester 进程存活 |
| 6..7 | `FLAG_TRAY_SHIFT` / `FLAG_TRAY_MASK` | tray_state：0=full 1=partial 2=idle |
| 8..9 | `FLAG_VIEW_SHIFT` / `FLAG_VIEW_MASK` | view：0=`VIEW_DISCLAIMER` 1=`VIEW_GATE` 2=`VIEW_DASHBOARD` |

其余位保留，必须写 0。`wb_set_flags` 返回 0 = ok。

## 6. `wb_set_menu_flags(u32)` 位布局（`state::MENU_FLAG_*`）

| 位 | 常量 | 含义 |
|---|---|---|
| 0 | `MENU_FLAG_TOGGLE_ALL_ENABLED` | “全部开启/关闭”可点 |
| 1 | `MENU_FLAG_TOGGLE_ALL_CHECKED` | 该菜单项打勾 |
| 2 | `MENU_FLAG_CHECK_UPDATE_ENABLED` | “检查更新”可点 |
| 3 | `MENU_FLAG_HAS_UPDATE` | 有可用更新 |
| 4 | `MENU_FLAG_DISCLAIMER_DISABLED` | “免责声明”项禁用 |
| 5 | `MENU_FLAG_UNINSTALL_ENABLED` | “卸载”可点 |
| 6 | `MENU_FLAG_AUTO_UPDATE_CHECKED` | “自动检查更新”打勾 |
| 7 | `MENU_FLAG_TOOLS_BUSY` | 工具类菜单项全部禁用 |

其余位保留写 0。`wb_set_menu_flags` 返回 0 = ok。

## 7. `wb_*` 签名表（`lib.rs` 导出 ↔ `bridge.rt` 声明/封装）

字符串 = UTF-8 字节指针 + 长度（非 NUL）；DLL→Rattle 只写调用方缓冲并返回字节数或负错误码。

| 签名 | 返回语义 | 归属 | 现状 |
|---|---|---|---|
| `wb_abi_version() -> i32` | `0x003C0060` | WP-0 | 真实现 |
| `wb_state_sizeof() -> i32` | 60 | WP-0 | 真实现 |
| `wb_set_flags(flags: u32) -> i32` | 0 | WP-0 | 真实现（存 `Shared.flags` + notify） |
| `wb_set_menu_flags(flags: u32) -> i32` | 0 | WP-0 | 真实现（存 `Shared.menu_flags` + notify） |
| `wb_set_update_ver(ptr, len: usize) -> i32` | 0；len>256 → -1 | WP-0 | 真实现 |
| `wb_release_mutex() -> i32` | 0 | WP-B | 真实现（释放单实例互斥量并记日志） |
| `wb_debug_panel_rect(out: *mut i32[4]) -> i32` | 1=已显示 0=未显示 -1=null | – | 真实现（既有调试导出，本轮冻结） |
| `wb_reg_get_dword(key_ptr, key_len, name_ptr, name_len, default_val: u32) -> i32` | 值；缺失返回 `default_val` | WP-A | stub 返回 default |
| `wb_reg_set_dword(key_ptr, key_len, name_ptr, name_len, value: u32) -> i32` | 0 ok / -1 | WP-A | stub -1 |
| `wb_reg_get_str(key_ptr, key_len, name_ptr, name_len, buf: *mut u8, cap: usize) -> i32` | 写入字节数（0=空）；-1 | WP-A | stub 0（buf 空 -1） |
| `wb_reg_set_str(key_ptr, key_len, name_ptr, name_len, val_ptr, val_len) -> i32` | 0 ok / -1 | WP-A | stub -1 |
| `wb_os_build() -> i32` | 构建号（0=失败） | WP-B | stub 0 |
| `wb_restart_self() -> i32` | 0 ok / -1 | WP-B | stub -1 |
| `wb_open_log_file() -> i32` | 0 ok / -1 | WP-B | stub -1 |
| `wb_copy_logs_tail() -> i32` | 0 ok / 1 空 / 2 无文件 | WP-B | stub 2 |
| `wb_driver_probe(out: *mut u8, cap: usize) -> i32` | 写入 JSON 字节数 / -1 | WP-D | stub -1 |
| `wb_driver_run(kind: i32, args_ptr, args_len) -> i32` | 0 已排队 / -1；结果走 `EV_DRIVER_RESULT` | WP-D | stub -1 |
| `wb_hooks_install() -> i32` | 0 ok / -1 | WP-D | stub 0 |
| `wb_hooks_reinstall() -> i32` | 0 ok / -1 | WP-D | stub 0 |
| `wb_hooks_ready() -> i32` | 1 两钩子就绪 / 0 | WP-D | stub 0 |
| `wb_relay_start() -> i32` | 0 ok / -1 | WP-D | stub -1 |
| `wb_relay_stop() -> i32` | 0 ok / -1 | WP-D | stub -1 |
| `wb_vhid_reset_all() -> i32` | 0 ok / -1 | WP-D | stub -1 |
| `wb_get_counters(out: *mut WbCounters) -> i32` | 0 ok / -1 null | WP-D | stub 写零、0 |
| `wb_pipe_start(ctrl_ptr, ctrl_len, bridge_ptr, bridge_len) -> i32` | 0 ok / -1 | WP-C | stub -1 |
| `wb_pipe_stop() -> i32` | 0 ok / -1 | WP-C | stub -1 |
| `wb_cmd_take(client_id: i32, buf: *mut u8, cap: usize) -> i32` | 命令字节数 / -1；事件走 `EV_CMD_REQUEST` | WP-C | stub -1 |
| `wb_cmd_reply(client_id: i32, ptr, len) -> i32` | 0 ok / -1 | WP-C | stub -1 |
| `wb_mirror_set_excludes(ptr, len) -> i32` | 0 ok / -1 | WP-E | stub -1 |
| `wb_mirror_clear() -> i32` | 0 ok / -1 | WP-E | stub -1 |
| `wb_tester_start(pid: i32, pipe_ptr, pipe_len) -> i32` | 0 ok / -1；事件 `EV_TESTER_STARTED/EXITED` | WP-F | stub -1 |
| `wb_tester_stop() -> i32` | 0 ok / -1 | WP-F | stub -1 |
| `wb_set_input_active(on: i32) -> i32` | 0 ok / -1（bool 用 i32 1/0） | WP-D | stub -1 |

`bridge.rt` 薄封装（供 Rattle 模块调用）：`abi_version`、`state_sizeof`、`set_flags`、`set_menu_flags`、`set_update_ver(&str)`、`release_mutex`、`debug_panel_rect() -> Option<[i32;4]>`、`reg_get_dword(&str,&str,u32)->i32`、`reg_set_dword(&str,&str,u32)->i32`、`reg_get_str(&str,&str)->Option<String>`（缓冲 1024）、`reg_set_str`、`os_build`、`restart_self`、`open_log_file`、`copy_logs_tail`、`driver_probe()->Option<String>`（缓冲 4096）、`driver_run(i32,&str)`、`hooks_install`、`hooks_reinstall`、`hooks_ready`、`relay_start`、`relay_stop`、`vhid_reset_all`、`get_counters()->Option<WbCounters>`、`pipe_start(&str,&str)`、`pipe_stop`、`cmd_take(i32)->Option<String>`（缓冲 1024）、`cmd_reply(i32,&str)`、`mirror_set_excludes(&str)`、`mirror_clear`、`tester_start(i32,&str)`、`tester_stop`、`set_input_active(bool)`。

Rattle 侧 `u32` 参数（`set_flags`/`set_menu_flags`/`reg_*_dword`）经本轮构建验证可用；若后续 Rattle 工具链拒绝，两侧同时退回 `i32` 并更新本表。

## 8. 新 `#[repr(C)]` 类型

```c
struct WbCounters { int32 vhid_relay; int32 vhid_mouse_move; int32 unicode_passthrough;
                    int32 physical_fast_path; int32 cross_proc_wda_blocked; }; // sizeof = 20
```

架构文档建议计数器为 i64/u32；为沿用现有全 `i32` 的 `repr(C)` ABI 先例（无 `i64` 跨边界先例），冻结为全 `i32`。Rattle 侧 `bridge.rt` 同名同字段同序。

`WbEvent { kind, a, b }`（12 字节）与 `WbState`（15×i32=60 字节）布局不变。

## 9. 同步与待办

- 手工镜像规则：改 `events.rt` ↔ `state.rs` EV_*、`texts.rt` ↔ `state.rs` SLOT_* 必须同改；`NUM_SLOTS` 改变会使 `wb_abi_version()` 变化。
- **WP-A**：`app.rt` 启动时调 `bridge::abi_version()` 校验 3932256；用 `reg_get_*`/`reg_set_*` 替换内联注册表逻辑；接 `EV_SYS_LANG_CHANGED`、`EV_DLG_CONFIRM/CANCEL`、`EV_MENU_DISCLAIMER`、`EV_MENU_CHECK_UPDATE`、`EV_MENU_REFRESH`。
- **WP-B**：已知僵尸缺陷——`ui.rs::shutdown_ui()`（约 374–388 行）处理 `WM_APP_QUIT` 时未 `state::push_event(EV_QUIT,0,0)` / `set_exiting()`，需在 WP-B 修复；`wb_restart_self` 须先调 `wb_release_mutex()`。
- **WP-C/D/E/F**：按第 7 节签名替换 stub；不得改签名与返回语义。`wb_set_input_active` 用 1/0 的 i32。
- 构建验证：`skyultra/build.sh` 通过；`--mock-ready` 启动、单实例互斥（第二实例 exit=0）、探针文件 `3` + `tray-right` 退出日志顺序与既有一致。
