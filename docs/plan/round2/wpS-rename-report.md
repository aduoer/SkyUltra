# WP-S · 全局改名 Skypro → SkyUltra 报告

日期：2026-12-27（Asia/Shanghai）
线程：#35（SkyUltra squad 的 lead 线程）
改名提交：`9387973`（`refactor: rename Skypro -> SkyUltra across UI, registry, pipes, paths and scripts`，已推送 `origin/main`）；本报告单独随后提交。

## 1. 改名映射（本次生效）

| 类别 | 旧 | 新 |
|---|---|---|
| 用户可见文案 | 面板头 `Skypro`、托盘 tooltip `Skypro…`、菜单/弹窗/免责声明/Toast、Tester 窗口标题 `SkyproTester` | `SkyUltra`、`SkyUltraTester` |
| 单实例互斥名 | `Local\SkyproWindowsInstance`（app.rt 日志里的 `Local\SkyproInstance` 一并校正） | `Local\SkyUltraWindowsInstance` |
| 偏好注册表键 | `HKCU\Software\Skypro`（含 LanguageSetting 读写点） | `HKCU\Software\SkyUltra` |
| 日志目录 | `%LOCALAPPDATA%\Skypro\logs\skyultra.log`、`%LOCALAPPDATA%\Skypro\tester\` | `%LOCALAPPDATA%\SkyUltra\logs\skyultra.log`、`%LOCALAPPDATA%\SkyUltra\tester\` |
| 命名管道前缀 | `\\.\pipe\skypro-<uuid>`、`\\.\pipe\skypro-vhid-<uuid>` | `\\.\pipe\skyultra-<uuid>`、`\\.\pipe\skyultra-vhid-<uuid>` |
| 环境变量 | `SKYPRO_CONTROL_PIPE`、`SKYPRO_BRIDGE_PIPE`、`SKYPRO_PARENT_PID`、`SKYPRO_E2E_TARGET_LOG` | `SKYULTRA_CONTROL_PIPE`、`SKYULTRA_BRIDGE_PIPE`、`SKYULTRA_PARENT_PID`、`SKYULTRA_E2E_TARGET_LOG` |
| 脚本/安装路径 | `%ProgramData%\Skypro`、`%ProgramFiles%\Skypro\driver`、`install-manifest.json` / `install-result.json` / `uninstall-result.json` 路径 | `%ProgramData%\SkyUltra`、`%ProgramFiles%\SkyUltra\driver` 及同目录 JSON |
| 脚本内临时目录/进程 | `skypro-vhid-<guid>`、`Stop-Process SkyproHIDBridge`、`$SkyproProgramData` | `skyultra-vhid-<guid>`、`SkyUltraHIDBridge`、`$SkyUltraProgramData` |
| 驱动/内部标识 | `SkyproToast`、VHF 设备 `\\.\SkyproVhid`、`IOCTL_SKYPRO_VHID_*`（常量名，值不变） | `SkyUltraToast`、`\\.\SkyUltraVhid`、`IOCTL_SKYULTRA_VHID_*` |
| Tester 内部名 | `via_skypro` 字段、`Skypro` 合成来源标签、`SKYPRO_*` 环境变量常量、测试夹具里的 `Skypro.exe`/`skypro-…` | `via_skyultra`、`SkyUltra`、`SKYULTRA_*`、`SkyUltra.exe`/`skyultra-…` |
| 工具/文档 | `control_pipe_test.py` 默认 `--reg-key Software\SkyproWpCTest` + 管道前缀校验；`extract_interception_dll.py`、`verify_dist.py` 注释；`skyultra/README.md` 当前键/路径/互斥名说明 | `Software\SkyUltraWpCTest`、`\\.\pipe\skyultra-` 及对应 SkyUltra 说明 |

## 2. 修改文件清单（均为 `skyultra/` 下，除注明外）

- Rattle：`src/app.rt`（文案/互斥日志/管道注释 + **偏好迁移逻辑**）、`src/core.rt`（默认键 + `LEGACY_REG_KEY_DEFAULT`）、`src/texts.rt`（面板头/菜单/免责声明/卸载确认/tooltip 文案）、`src/uuid.rt`（注册表键、环境变量名、管道前缀、日志目录、自测期望）、`src/driver_pkg.rt`（ProgramData 结果 JSON 路径）。
- WinBridge（Rust）：`src/winbridge/lib.rs`（互斥名、语言设置键、tester 环境块变量名）、`ui.rs`（托盘/菜单/面板标题兜底文案）、`log.rs`（日志目录）、`dlg.rs`（Toast 窗口名）、`driver.rs`（driver 结果路径及单测）、`ffi.rs`（IOCTL 常量名）、`vhid.rs`（VHF 设备路径/常量引用/候选 `interception.dll` 路径/自测日志）、`pipe.rs`（管道注释）。
- Tester（Rust）：`src/tester/{main.rs, i18n.rs, logger.rs, models.rs, classifier.rs, pipe_client.rs, screenshot.rs, window.rs}`（标题/文案、注册表子键、环境变量名、日志子目录、`via_skyultra`、夹具与断言）。
- 脚本：`scripts/install_vhid.ps1`、`scripts/uninstall_vhid.ps1`（`$SkyUltraProgramData`、`%ProgramData%\SkyUltra`、`%ProgramFiles%\SkyUltra\driver`、`skyultra-vhid-*`、`SkyUltraHIDBridge`、注释）；`dist/scripts/*` 由 `build.sh` 重新拷贝。
- 工具：`tools/control_pipe_test.py`（环境变量、默认 `--reg-key`、`\\.\pipe\skyultra-` 校验、注释）、`tools/extract_interception_dll.py`（注释）、`tools/verify_dist.py`（注释）。
- 文档：`skyultra/README.md`（默认注册表键、日志/互斥/示例键、安装路径）；新增 `docs/plan/round2/wpS-rename-report.md`（本文件）。
- 构建产物：`dist/SkyUltra.exe`、`dist/SkyUltraTester.exe`、`dist/winbridge.dll`、`dist/scripts/*.ps1` 由 `./build.sh` 重建后一并提交。
- 验证证据：`skyultra/verify/wpS_session.log`、`wpS_control_pipe_46.txt`、`wpS_panel_rename.png`、`wpS_tester_selftest.txt` 新增。

## 3. 明确保留不改的旧名

- `docs/spec/**`：原版 macOS 规格，保持原样。
- `reference/**`、`rattle-probe/**`、`probes/**`：上游克隆/探针证据，未动。
- `skyultra/verify/*` 既有历史日志与报告：作为历史留证不改写（只新增 `wpS_*`）。
- `docs/plan/**` 既有历史报告/架构文档：描述当时状态，未改写（仅新增本报告）。
- 源码注释中指向上游 PR17/macOS 原版源文件的引用：`Skypro.Core.*`、`SkyproPanelForm`、`SkyProAppDelegate.swift`、`reference/Skypro-pr17/...` 等。
- `mirror_policy.rt` 注释里「macOS 原版排除表名（Skypro / SkyPro / SkyDriver）」的映射说明。
- `LICENSE` / `NOTICE` / 根 `README.md` 里的上游 `tu95/Skypro` 归属与来源说明；`.gitignore` 里上游克隆目录注释。
- Tester logger 的第二兜底环境变量 `SKYDRIVER_E2E_TARGET_LOG`（历史别名，非 Skypro 名，行为不变）。
- **旧注册表键 `HKCU\Software\Skypro` 不删除**（只读来做迁移来源，见 §4）。
- 会话中核验：`skyultra/src`、`scripts`、`tools`、`skyultra/README.md` 全量 grep 后仅剩上述上游引用 + 迁移常量/注释（见 §6）。

## 4. 老数据迁移策略（已实现并实测）

在 `src/app.rt::load_prefs()` 前调用 `migrate_legacy_prefs(key)`：

- 仅在 **默认键**（`key == Software\SkyUltra`）时生效；`--reg-key` / `SKYULTRA_REG_KEY` 的测试键完全隔离，不会触发迁移。
- 条件：旧键 `HKCU\Software\Skypro` 的 `DisclaimerAcceptedVersion >= 1`，且新键 `HKCU\Software\SkyUltra` 的 `DisclaimerAcceptedVersion < 1`。
- 一次性复制：`DisclaimerAcceptedVersion`、`MirrorEnabled`、`AutoCheckUpdates`（dword，缺省 1），以及存在时的 `InputMode`、`LanguageSetting`（字符串）。不复制旧管道 UUID/ControlPipePath（新键会生成新 UUID 与新管道名）。
- 旧键保留不删；新键已有 `DisclaimerAcceptedVersion>=1` 时不再迁移（不会覆盖用户改名后的新设置）。
- 实测（本机确实存在旧键，旧键只有 `DisclaimerAcceptedVersion=1` + 4 个 UUID）：
  日志出现 `skyultra: legacy prefs migrated Software\Skypro -> Software\SkyUltra acc=1 rc_acc=0 rc_mirror=0 rc_update=0 rc_mode=-1 rc_lang=-1`，
  随后 `prefs key=Software\SkyUltra accepted=1`，**不会再次弹免责声明**。
- 测试后说明：控制管道全量测试会把默认键的 `MirrorEnabled` / `InputMode` 改成测试终态，已手动把 `HKCU\Software\SkyUltra` 恢复为迁移后的默认值（`MirrorEnabled=1`、`AutoCheckUpdates=1`、删掉 `InputMode`），旧键逐项保持原值。

## 5. 验证记录（实际执行）

| 步骤 | 命令 | 结果 |
|---|---|---|
| 构建 + 打包校验 | `cd skyultra && ./build.sh` | 成功；`verify_dist: OK (19 checks)`；两个 exe self-test rc=0 |
| 主程序自检 | `dist/SkyUltra.exe --self-test` | `PASS 128/128` |
| Tester 自检 | `dist/SkyUltraTester.exe --self-test` | 41 项 CHECK 全 PASS，0 FAIL（含 `title_*` 均为 `SkyUltraTester [...]`） |
| Tester 单测 | `cd skyultra/src/tester && bash build.sh test` | `89 passed; 0 failed` |
| WinBridge 单测 | `rustc --test --edition 2021 src/winbridge/lib.rs` + 运行 | `62 passed; 0 failed` |
| 控制管道 46 例 | `python -I tools/control_pipe_test.py --reg-key 'Software\SkyUltra'` | `RESULT: 46 passed, 0 failed`；status `socket/pipe=\\.\pipe\skyultra-b851b80e-…` |
| 控制管道默认发现 | 实例 `--reg-key='Software\SkyUltraWpCTest'` → `python -I tools/control_pipe_test.py`（无参数，走默认 `--reg-key`） | `pipe = \\.\pipe\skyultra-b851b80e-…`；`RESULT: 46 passed, 0 failed`；退出后测试键已删除 |
| 真实启动（默认键） | `SKYULTRA_PANEL_NOACTIVATE=1 SKYULTRA_MENU_PROBE_FILE=<tmp> dist/SkyUltra.exe --mock-ready` | 日志写入新路径 `%LOCALAPPDATA%\SkyUltra\logs\skyultra.log`；出现迁移日志；`wb_pipe_start ... path=\\.\pipe\skyultra-… bridge=\\.\pipe\skyultra-vhid-…`；`tray: icon state ... tip=SkyUltra 全部保护中（左键展开 · 右键菜单）` |
| 单实例互斥 | 启动运行中实例后再启 `dist/SkyUltra.exe --mock-ready` | 第二实例 rc=0 立即退出；日志 `wb_init: another instance holds Local\SkyUltraWindowsInstance; exiting` 与 `skyultra: another instance holds Local\SkyUltraWindowsInstance; exiting` |
| 面板文案 | `tools/slice_probe.ps1 tray-left` + `shot .../wpS_panel_rename.png` | 截图 372×277，面板头显示 **SkyUltra** `v0.1.0`（证据：`skyultra/verify/wpS_panel_rename.png`） |
| 退出链 | `tools/slice_probe.ps1 tray-right`（probe 内容 3） | 进程消失；日志 `tray: icon removed` → `ui: shutdown requested` → `wb_shutdown: done` → `skyultra: exit` |
| 注册表 | `reg query HKCU\Software\SkyUltra` / `Skypro` | 新键含迁移后的 `DisclaimerAcceptedVersion=1`、`MirrorEnabled=1`、`AutoCheckUpdates=1`、`ControlPipeUUID`、`BridgePipeUUID`、退出后 `ControlPipePath` 已清；旧键完整未动 |
| 脚本解析 | PowerShell Parser `install_vhid.ps1` / `uninstall_vhid.ps1` | 均 `errors=0` |
| Python 语法 | `python -I -m py_compile tools/{control_pipe_test,extract_interception_dll,verify_dist}.py` | 通过 |
| 二进制残留 | 扫描 `dist/SkyUltra.exe`、`SkyUltraTester.exe`、`winbridge.dll` | 仅 `SkyUltra.exe` 内含 1 处 `Software\Skypro`（迁移用旧键常量，预期保留）；Tester/winbridge 0 处 |
| Git | `git push origin main`；`git ls-remote origin refs/heads/main` | `65d26d9..9387973 main -> main`；远端 main = `9387973d714f4f4a7b9238bfccce2251e9479b36` |

## 6. 残留 grep 复查

`grep -rnI -i skypro skyultra/{src,scripts,tools,build.sh,README.md}` 结果只剩：

- 上游源文件引用注释：`classifier.rt`、`cursor_step.rt`、`input_filter.rt`、`json.rt`、`keymap.rt`、`proto.rt`、`uuid.rt` 的 `reference Skypro(.Core)/…`；`winbridge/{hooks,icon,mirror,panel,relay}.rs` 的 `Skypro.Core/…`、`SkyproPanelForm`、`SkyProAppDelegate.swift`；
- `mirror_policy.rt` 注释里的 macOS 原版排除名映射说明；
- `core.rt::LEGACY_REG_KEY_DEFAULT = "Software\\Skypro"` 与 `app.rt` 迁移函数注释（旧键定义，迁移必需）；
- `skyultra/README.md` 第 1/3 行「Windows 版 Skypro 复刻 / macOS 版 Skypro」的上游来源说明。

仓库其他保留旧名区域见 §3（`docs/spec`、`reference`、`probes`、历史 `verify` 日志、历史 `docs/plan` 报告、`LICENSE`/`NOTICE`、根 README、`.gitignore` 注释）。

## 7. 备注 / 偏差

- `\\.\SkyproVhid` → `\\.\SkyUltraVhid`：Native VHF 驱动的设备名同步改了，但该内核驱动本身在本仓库未编译/未随包分发（上游 PR17 `driver/skypro_vhid.c` 不在本仓库），现有行为不变；若未来按上游源码编译该驱动，需要把设备名/INF 同步为 `SkyUltraVhid` 才能被 `native-vhf` 后端识别。`IOCTL_SKYULTRA_VHID_*` 仅改 Rust 常量名，数值未变。
- `uninstall_vhid.ps1` 里 `Stop-Process SkyproHIDBridge` 改为 `SkyUltraHIDBridge`：本 Windows 版没有独立 `SkyproHIDBridge.exe`（桥为进程内嵌），仅保持命名一致。
- 旧注册表键下的旧 UUID 未迁移：首次启动新键时生成新的 Control/Bridge pipe UUID 与日志目录，属预期；旧日志文件留在 `%LOCALAPPDATA%\Skypro\logs\` 未删除。
- 历史 `docs/plan` 报告仍写旧名/旧键名，属当时状态记录，未改写。

## 8. 遗留 / 未验证

- 未在实机重跑需要 UAC 的驱动安装/卸载脚本（本轮只做脚本解析检查 + `verify_dist` 脚本字节一致性校验）；脚本内路径/进程名改动为纯重命名，逻辑未改。
- 未验证真实 `%ProgramFiles%\SkyUltra\driver` 目录写入（本机未执行安装）。
- 未删除旧键 `HKCU\Software\Skypro`（保留给回滚与用户数据；如需清理可后续手工删）。
