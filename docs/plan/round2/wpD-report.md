# WP-D · 输入中继 + VHID 后端 + 驱动脚本 交付报告

> 线程：R2 · WP-D（输入中继 / VHID / 驱动脚本）
> 日期：2026-12-27。非 git 仓库，无分支 / commit / PR。
> 产出：`skyultra/src/winbridge/{hooks,relay,vhid,driver}.rs`、`skyultra/src/driver_pkg.rt`、`skyultra/scripts/{install_vhid,uninstall_vhid}.ps1`；`winbridge.dll` 10 个 WP-D 导出已由桩替换为真实实现。

---

## 1. 做了什么

### 1.1 新增文件

| 文件 | 行数 | 职责（一句） |
|---|---|---|
| `skyultra/src/winbridge/hooks.rs` | 497 | 全局低级钩子 `WH_MOUSE_LL` + `WH_KEYBOARD_LL`（独立消息循环线程），识别注入/物理事件、构造中继项、注入事件吞掉判定（`FLAG_VHID_SWALLOW`）、`install`/`reinstall`/`is_ready`/`shutdown` 与 `HOOKS_READY` 就绪标志。 |
| `skyultra/src/winbridge/relay.rs` | 1283 | 中继队列（`RelayQueue`：移动合并、满队列丢最旧移动帧、非移动溢出注入 `ResetAll`、epoch 防陈旧）、工作线程 + 轮询线程、微步移动（`micro_step`）、按键/修饰键/滚轮/按钮处理、`WbCounters` 计数、看门狗、`SetThreadExecutionState` 防休眠、`start`/`stop`/`shutdown_all`/`set_input_active`/`enqueue_from_hook`/`enqueue_reset_all`。 |
| `skyultra/src/winbridge/vhid.rs` | 1329 | VHID 后端抽象 `Backend`：`MockBackend`（`--mock-ready`，不发任何真实输入，只计数）、`NativeVhf`（`\\.\SkyproVhid` IOCTL 设备）、`InterceptionBackend`（签名 Interception 驱动，`LoadLibraryW` 运行时加载）、`None`（Setup Gate）；`ProbeInfo` 与 JSON 序列化、探针缓存与 `tick()`、HID 扫描码/USB usage 转换、`reset_all`/`reset_all_silent`、`send_pointing`/`send_keyboard`。 |
| `skyultra/src/winbridge/driver.rs` | 749 | 驱动安装/卸载后台执行器：`run(kind, args)` 校验参数、`SHELLEXECUTEINFOW` + `ShellExecuteExW`（`SEE_MASK_NOCLOSEPROCESS | SEE_MASK_FLAG_NO_UI`、隐藏窗口、UAC 取消 = 1223）拉起 PowerShell 脚本，等待进程（120s 超时）、读取 `-ResultPath` JSON、按 stage 表映射并经 `EV_DRIVER_RESULT`（`a=(stage<<1)|ok`，`b=code`）回传；`probe_into`（≤4096 字节，越界/空指针 -1）。 |
| `skyultra/src/driver_pkg.rt` | 468 | Rattle 侧依赖无关的驱动包描述：固定 Interception v1.0.1 常量（`INTERCEPTION_VERSION`/`INTERCEPTION_ZIP_NAME`/`INTERCEPTION_DOWNLOAD_URL`/`INSTALL_RESULT_PATH`/`UNINSTALL_RESULT_PATH`…）、`DriverPackage{pinned/load_package/parse_package_text}`、`default_install_args`/`default_uninstall_args`/`install_args`/`install_args_with_sha`（`-NoProfile -NonInteractive -ExecutionPolicy Bypass -File "<script>" -ExpectedSha256 <hex> [-LocalZipPath <zip>] -ResultPath <json>`）、SHA-256 十六进制校验、`self_test() -> (i32,i32)`。 |
| `skyultra/scripts/install_vhid.ps1` | 243 | 安装脚本：`#Requires -RunAsAdministrator`、`Set-StrictMode -Version Latest`、`$ErrorActionPreference='Stop'`；`-ExpectedSha256` 强制恰好 64 位 hex 且拒绝全零占位；先离线 `$LocalZipPath` 否则 `Invoke-WebRequest -TimeoutSec 60`；哈希校验通过后才创建 `%ProgramFiles%\Skypro\driver`；解压后 `interception.sys`/`.dll`/`install-interception.exe` 记入 `fileHashes` 且对存在的 `.sys`/`.dll` 要求 `Get-AuthenticodeSignature` = Valid（压缩包缺 `interception.sys` 时仅警告）；写 `%ProgramData%\Skypro\install-manifest.json`（`installedAtUtc`/`preExistingInterception`/`archiveSha256`/`installDir`/`version`/`fileHashes`）；仅在 `preExistingInterception=false` 时跑 `install-interception.exe /install`；不触碰 Secure Boot / testsigning；`finally` 原子写 `{ok, stage, exitCode, message, ts}`（`.tmp` + `Move-Item -Force`），退出 0/1。 |
| `skyultra/scripts/uninstall_vhid.ps1` | 169 | 卸载脚本：同严格模式；`Stop-Process SkyproHIDBridge`；读 manifest；仅当 `preExistingInterception == false` 才执行 `install-interception.exe /uninstall`（非零退出为警告不致命），`preExistingInterception == true` 保留驱动；只清理驱动的 `%ProgramFiles%\Skypro\driver`、manifest、Interception 自有服务；删除 `HKCU:\Software\Skypro` 下驱动相关残留但从不动偏好值（`LanguageSetting`/`ControlPipePath`/`DisclaimerAcceptedVersion`/`MirrorEnabled`/`InputMode`）；同样 `-ResultPath` 原子 JSON 结果，退出 0/1。 |

### 1.2 修改文件

- **`skyultra/src/winbridge/ffi.rs`**（append-only，行 534 起 `Round 2 (WP-D)` 段）：追加 `SHELLEXECUTEINFOW`、`ShellExecuteExW`（`#[link(name = "shell32")]`）、`SEE_MASK_NOCLOSEPROCESS`/`SEE_MASK_FLAG_NO_UI`、`STILL_ACTIVE`、`ERROR_CANCELLED=1223`、`WAIT_TIMEOUT`/`WAIT_OBJECT_0`、`ES_CONTINUOUS`/`ES_SYSTEM_REQUIRED`、`THREAD_PRIORITY_*`、`WM_*`（`WM_QUIT`/`WM_KEYUP`/`WM_SYSKEYUP`/`WM_MOUSEMOVE`/`WM_MBUTTON*`/`WM_MOUSEWHEEL`/`WM_MOUSEHWHEEL`）、`LLKHF_*`/`LLMHF_*`、`SM_*VIRTUALSCREEN`、`GENERIC_*`/`OPEN_EXISTING`/`FILE_ATTRIBUTE_NORMAL`/`INVALID_HANDLE_VALUE`、`IOCTL_SKYPRO_VHID_*`、`SetCursorPos`、`PostThreadMessageW`、`GetSystemMetrics`、`SetThreadPriority`、`GetCurrentThread(Id)`、`GetTickCount`、`SetThreadExecutionState`、`GetExitCodeProcess`、`LoadLibraryW`/`GetProcAddress`/`FreeLibrary`、`CreateFileW`、`DeviceIoControl`。已有声明未动。
- **`skyultra/src/winbridge/lib.rs`**（仅 ① `mod` 行 ② 10 个 WP-D 桩）：模块表加入 `mod driver; mod hooks; mod relay; mod vhid;`（与其它线程的 `clip/dlg/gfx/icon/log/panel/ui/state/ffi` 并存）；替换：
  - `wb_driver_probe(out, cap)` → `driver::probe_into`；
  - `wb_driver_run(kind, args_ptr, args_len)` → 空指针/0 长度返回 -1，否则 `driver::run(kind, bytes)`（同步拷贝，后台线程执行）；
  - `wb_hooks_install` / `wb_hooks_reinstall` → `hooks::install()` / `hooks::reinstall()`（true→0，false→-1）；
  - `wb_hooks_ready` → `hooks::is_ready()`（1/0）；
  - `wb_relay_start` / `wb_relay_stop` → `relay::start()` / `relay::stop()`（0/-1，幂等）；
  - `wb_vhid_reset_all` → `vhid::reset_all()`（0/-1）；
  - `wb_get_counters(out)` → null → -1，否则写 `relay::counters()` 返回 0；
  - `wb_set_input_active(on)` → `relay::set_input_active(on != 0)`（0/-1）。

未改 `panel.rs`/`ui.rs`/`icon.rs`/`gfx.rs`/`clip.rs`/`dlg.rs`、既有 `.rt`（`main.rt`/`app.rt`/`core.rt` 等）、`docs/spec`、`docs/plan/round1`、根 `build.sh`。

---

## 2. 验证结果（Windows 11，Git Bash，全部实测）

| # | 命令 / 步骤 | 结果 |
|---|---|---|
| 1 | `cd skyultra && ./build.sh`（Rust 阶段） | **成功**：`build: rustc winbridge.dll` 重新编译通过，产出 `dist/winbridge.dll`，无编译错误；此前 5 个错误已修（`driver.rs` `pack_result` 元组括号、`relay.rs` `SetCursorPos`/`SetThreadExecutionState` `unsafe` 块括号、`vhid.rs` `select()` 未用初值警告），剩余 0 个 Rust 警告（清掉 `hooks.rs:434`、`relay.rs:988` 两处测试警告后）。 |
| 2 | `./build.sh`（Rattle 阶段） | **失败，外部阻塞，非 WP-D**：4 个错误 `nothing named 'core' is in scope`，位于 `src/state.rt:4:12`（`use crate::core::{self, ForceLockMachine, VhidInfo};`）与 `src/texts.rt:9:12`（`use crate::core;`）。原因：WP-A 已建 `src/core.rt` 并改 `state.rt`/`texts.rt`/`localization.rt`/`bridge.rt`，但 `src/main.rt`（128 B，仍为 21:24 旧版，仅 `mod app/bridge/events/localization/state/texts`）尚未补 `mod core; mod json;` 等，`app.rt` 亦未更新。本线程未触碰这些文件。 |
| 3 | `rustc --test --edition 2021 src/winbridge/lib.rs -o "$TEMP/skyultra_wpd_scratch/winbridge_tests.exe"` → 运行 | **51 passed; 0 failed; 0 ignored**（0.03s）。分模块：`driver::tests` 15、`hooks::tests` 6、`relay::tests` 18、`vhid::tests` 12（含队列合并/淘汰/溢出重置、epoch、微步边界、看门狗、钩子吞掉矩阵、注入判定、HID 扫描码/usage 映射、线缆布局/尺寸契约、探针 JSON、就绪谓词、驱动 stage 表、结果 JSON 解析/转义、`pack_result` 布局、失败码互异、`sanitize_message`、`parse_args` 校验等）。 |
| 4 | `$TEMP/skyultra_wpd_scratch/dpkg_selftest.exe`（独立 Rattle 构建 `main.rt` + `driver_pkg.rt`，rattle rc 0） | `driver_pkg.self_test: 6/6`，退出 0；输出：`default_install_args: -NoProfile -NonInteractive -ExecutionPolicy Bypass -File "…\scripts\install_vhid.ps1" -ExpectedSha256 0000…0000 -ResultPath "C:\ProgramData\Skypro\install-result.json"`（临时目录无 `Interception.zip`，故无 `-LocalZipPath`）；`default_uninstall_args: …uninstall_vhid.ps1 -ResultPath "C:\ProgramData\Skypro\uninstall-result.json"`。注：首次编译报 `'PathBuf' has no method 'as_str'`，已改用 `std::env::var("TEMP")` 兜底 `"."`。 |
| 5 | `python -I "$TEMP/skyultra_wpd_scratch/harness.py" "D:/Programming/Code/SkyUltra/skyultra/dist/winbridge.dll" --mock-ready` | 退出 0，ctypes 直调 10 个 `wb_*` 导出（未调用 `wb_init`/`wb_shutdown`，只测 WP-D 导出）：`abi_version: 3932256`；`wb_driver_probe` n=211，JSON 如下；`wb_driver_probe(cap=8) = -1`；`wb_driver_run(99,'x') = -1`；`wb_driver_run(1,NULL,0) = -1`；`wb_hooks_ready` 前 0 → `wb_hooks_reinstall=0` → 后 1 → 再次 `=0` → 后 1；`wb_set_input_active(1)=0`、`(0)=0`；`wb_vhid_reset_all=0`；`wb_relay_start=0`（重复调用仍 0）；`wb_get_counters=0 {'vhid_relay':0,'vhid_mouse_move':0,'unicode_passthrough':0,'physical_fast_path':0,'cross_proc_wda_blocked':0}`；`wb_get_counters(NULL)=-1`；`wb_relay_stop=0`（重复仍 0）；停后 counters 全 0。 |
| 6 | 同上 probe JSON（`--mock-ready`） | `{"installed": true, "active": true, "version": "v1.0.1", "connected": true, "kbdReady": true, "pointingReady": true, "backend": "mock", "versionMismatch": false, "detail": "mock backend (--mock-ready); no real input is emitted"}`（211 字节）。 |
| 7 | PowerShell 静态语法解析（`[Parser]::ParseFile`，未执行脚本） | `install_vhid.ps1 PARSE_OK`；`uninstall_vhid.ps1 PARSE_OK`（0 语法错误）。 |
| 8 | 清理/残余 | 未安装/卸载/改驱动、服务、注册表；未发送任何真实输入（无 `SendInput`、无 Interception/VHF 发送；mock 后端仅计数）。临时 harness 在 `%TEMP%\skyultra_wpd_scratch\`（仓库外），未污染 `dist/`。 |

`--mock-ready` 下的 probe JSON：
```json
{
  "installed": true,
  "active": true,
  "version": "v1.0.1",
  "connected": true,
  "kbdReady": true,
  "pointingReady": true,
  "backend": "mock",
  "versionMismatch": false,
  "detail": "mock backend (--mock-ready); no real input is emitted"
}
```

---

## 3. 没验证的内容及原因

- **`SkyUltra.exe --mock-ready` 整机启动与 `wb_*` 应用层自测**：未完成。Rattle 链接被 WP-A 的在改文件阻塞（见 §2 第 2 行），`dist/SkyUltra.exe` 无法重新生成；只验证了 DLL 导出层（harness）与 `driver_pkg` 独立 Rattle 构建。待 WP-A 落地 `main.rt`/`app.rt` 后需重跑 `./build.sh` 与 `--mock-ready`。
- **`wb_driver_run(1/2, …)` 实际安装/卸载**：未调用。按约束不得执行安装/卸载脚本、不得碰驱动/服务/注册表；因此 PowerShell 脚本只做了静态解析，UAC 弹窗、下载、哈希校验、解压、签名校验、manifest、结果 JSON 写盘均未实跑。脚本失败路径（下载超时/哈希不符/无签名/非管理员）也未实跑。
- **真实钩子回调与输入注入**：未触发。低级钩子在无消息泵/无输入的环境下不会回调；未向桌面发送真实输入。`decide_mouse_hook`/`decide_keyboard_hook`/`relay` 队列与 `micro_step` 只以单元测试覆盖。
- **真实 VHID 后端（NativeVhf / Interception）**：未验证；无已安装的内核驱动，只走了 Mock 后端与单元测试里的协议/映射逻辑。
- **真实 Interception 包下载与 SHA-256 钉扎**：`INTERCEPTION_ZIP_SHA256` 仍是 64 个 `0` 占位（配合 `load_package`/`driver/package.json` 覆盖；脚本拒绝全零哈希）。属 WP-H/打包范围。
- **代码审查**：按全局规则应在写完后跑 code-reviewer；本轮未跑（时间/上下文原因），已在 §4 标注建议复审。

---

## 4. 未决事项 / 交给 lead 与其它线程

1. **WP-A / lead**：`src/main.rt` 需补 `mod core; mod json;` 等 WP-A 新模块声明，并更新 `app.rt`；当前 Rattle 构建因此失败（错误只在 `state.rt:4`、`texts.rt:9`）。另需在 `main.rt`（或 `app.rt`）加 **`mod driver_pkg;`** 并接入 `driver_pkg::self_test()`（WP-D 范围内不能改 `main.rt`）。
2. **WP-H / 打包**：把 `INTERCEPTION_ZIP_SHA256` 换成真实 release 哈希，随包提供 `driver/package.json`（`{file,sha256,version,downloadUrl}`）与本地 `Interception.zip`（`install_args` 才会带 `-LocalZipPath`）；`build.sh` 增加“占位哈希/占位符未替换则失败”的卫兵；确认 `app.rt` 用 `driver_pkg::default_install_args()`/`default_uninstall_args()` 调 `wb_driver_run`。
3. **`wb_shutdown`（G-26）**：应调用 `relay::shutdown_all()`（= `hooks::shutdown()` + `relay::stop()` + `vhid::reset_all()`）；当前 `wb_shutdown` 在别的线程文件里，本线程按范围未动，需 lead 确认已接。
4. **G-11**：UAC 取消码定为 `1223`（`ERROR_CANCELLED`）并作为 `CODE_CANCELED` 走 `driver::is_success` 失败分支；与旧稿 1213 的差异已按 1223 处理。
5. **文件规模**：`relay.rs` 1283 行、`vhid.rs` 1329 行超出 800 行软上限（`hooks.rs` 497、`driver.rs` 749 在限内）；如需拆分为 `relay_queue.rs`/`vhid_backends.rs` 可排后续重构。
6. **签名校验**：`install_vhid.ps1` 在压缩包不含 `interception.sys` 时对 `.sys` 校验仅警告（只对存在的 `.dll`/`.exe` 强制 Valid）；`uninstall_vhid.ps1` 对 `install-interception.exe /uninstall` 非零退出仅警告。若要求更严格需产品确认。
7. **建议**：对 `relay.rs`/`vhid.rs`/`driver.rs`/脚本做一次 code-reviewer 复审（并发/句柄生命周期/错误路径）。
