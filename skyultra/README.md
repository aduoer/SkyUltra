# SkyUltra（Windows 版 Skypro 复刻）

把 macOS 版 Skypro（菜单栏托盘工具 + 虚拟 HID 输入中继 + 控制 socket API）复刻为 Windows 版：

- **`SkyUltra.exe`** — Rattle 写的主程序（逻辑 / 状态机 / 文案 / 事件分发），GUI 子系统、无控制台窗口；
- **`winbridge.dll`** — Rust 写的 Win32 桥接 DLL（托盘、面板、对话框、Toast、钩子 / 中继 / VHID 后端、驱动安装执行器、剪贴板等）；
- **`SkyUltraTester.exe`** — Rust 写的独立测试面板（防截屏窗口、WDA 切换、靶区、事件日志、模拟点击、截屏对比）；
- PowerShell 驱动脚本 + 离线 Interception 包（`dist/scripts/`、`dist/driver/`）。

规格与验收见 `../docs/spec/01`–`06`；现状判定见 `../docs/plan/acceptance-status.md`，已知偏差见 `../docs/plan/deviations.md`。

> 本机环境提示：开发机当前已装有 Interception v1.0.1（`keyboard` / `mouse` 服务 Running，由 `probes/vhid` 探针线程装入）。`install_vhid.ps1` 目前存在已知阻塞缺陷（对未签名的 `interception.dll` 强制要求 Authenticode Valid，见 `../docs/plan/acceptance-status.md` O-1）——**不要**在未确认前点「一键安装」。驱动卸载 / 重装另见各脚本参数。

## 1. 目录

```
skyultra/
  build.sh                 构建 + 打包 + 自检（唯一入口）
  tools/                   构建 / 打包 / 验收辅助脚本（python + powershell）
  scripts/                 驱动安装/卸载 PowerShell 脚本（源）
  src/*.rt                 Rattle 主程序源码（app/core/texts/proto/keymap/…）
  src/winbridge/*.rs       WinBridge DLL 源码（rustc cdylib）
  src/tester/*.rs          SkyUltraTester 源码（rustc exe，自带 build.sh）
  toolchain/               本地 Rattle 工具链（rattle.exe、lib/*.rti）
  dist/                    构建产物（见 §3）
  verify/                  面板截图等验证材料
  experiments/             早期探针（不参与构建）
```

## 2. 构建

环境：Windows 11 + Git Bash；`rustc`（默认 `~/.cargo/bin/rustc.exe`，可用 `RUSTC=` 覆盖）；`python`（默认 `python`，可用 `PYTHON=` 覆盖）；本地工具链 `skyultra/toolchain/rattle.exe`；离线驱动包 `../probes/vhid/dl/Interception.zip`（可用 `DRIVER_ZIP_SRC=` 覆盖）。无需 Cargo / 第三方 crate / .NET。

```bash
cd skyultra
./build.sh            # 增量构建 + 打包 + verify_dist.py（被跳过的步骤会打印 up to date）
./build.sh clean      # 先删 dist/ 再全量构建
```

`build.sh` 顺序：

0. **驱动包卫兵**（`tools/check_driver_pkg.py`）：`src/driver_pkg.rt` 的 `INTERCEPTION_ZIP_SHA256` 必须是 64 位十六进制、不是全 0 占位，且与离线 `Interception.zip` 的 SHA-256 一致；同时全仓 `src/*.rt` 不允许再出现 64 个 0 的占位字面量。不满足直接失败（不产出 `dist/`）。
1. `winbridge.dll`：`rustc --crate-type cdylib -O`（`src/winbridge/lib.rs`，源码更新才重建）。
2. `SkyUltra.exe`：`toolchain/rattle.exe build --unproved --baseline --target x86_64-windows …` 后经 `tools/patch_gui.py` 把子系统 3→2（GUI，不弹控制台）。
3. `SkyUltraTester.exe`：调 `src/tester/build.sh build`（`rustc -O` + `patch_gui.py`）。
4. `dist/scripts/`：从 `scripts/` 全量拷贝（先清空，避免留旧脚本）。
5. `dist/driver/`：拷贝离线 `Interception.zip`；由 `tools/make_driver_manifest.py` 从 `driver_pkg.rt` 生成 `package.json`；由 `tools/extract_interception_dll.py` 从钉扎 zip 里解出 `Interception/library/x64/interception.dll` 放到 `dist/driver/interception.dll`（运行时 VHID 探针按 PR17 搜索序 `exe 目录 → exe 目录\driver → %ProgramFiles%\SkyUltra\driver → System32 → 裸名` 加载它；zip 哈希不符或解出的 dll 哈希 != `AB88164C…443C8` 会失败）。
6. `tools/verify_dist.py`：校验三产物存在、两个 exe 为 PE32+ GUI 子系统、脚本与源一致、`Interception.zip` 与 `package.json` 与钉扎哈希一致、`dist/driver/interception.dll` == zip 内 x64 dll 的 SHA-256，并跑 `SkyUltra.exe --self-test` 与 `SkyUltraTester.exe --self-test`（共 19 项）。

### 钉扎驱动哈希（发布时）

```bash
sha256sum ../probes/vhid/dl/Interception.zip     # 取 64 位小写
# 把 src/driver_pkg.rt 的 INTERCEPTION_ZIP_SHA256 改成 64 位【大写】十六进制
./build.sh                                       # 守卫会核对；不一致则失败
```

当前钉扎值：`AD038963D6413055765128B0B931F6E765147C9916DBA79E65D872B261F9AF10`（Interception v1.0.1 官方 release 包，与 `probes/vhid/out/STATUS.md` 记录一致）。

## 3. `dist/` 产物清单

| 文件 | 大小（本次） | 说明 |
|---|---:|---|
| `SkyUltra.exe` | 1.2 MB | Rattle 主程序，PE32+ GUI 子系统；运行时需要同目录的 `winbridge.dll` |
| `winbridge.dll` | 693 KB | WinBridge 桥接 DLL（Win32 托盘 / 面板 / 钩子 / VHID / 驱动） |
| `SkyUltraTester.exe` | 514 KB | 独立测试面板，PE32+ GUI 子系统；与主程序同目录时可由 `wb_tester_start` 拉起 |
| `SkyUltraTester.pdb` | 1.7 MB | rustc 为 Tester 生成的调试符号（非运行必需，随构建产生） |
| `scripts/install_vhid.ps1` | 14 KB | 驱动安装脚本（需管理员） |
| `scripts/uninstall_vhid.ps1` | 7.2 KB | 驱动卸载脚本（需管理员） |
| `driver/Interception.zip` | 380 KB | 离线驱动包（Interception v1.0.1，SHA-256 见上） |
| `driver/package.json` | 238 B | 驱动包清单：`{ "file", "sha256", "version", "downloadUrl" }`，由 `driver_pkg.rt` 常量生成 |
| `driver/interception.dll` | 11 KB | 从钉扎 zip 解出的 x64 Interception API dll；驱动已装时 VHID 探针经它连到 `keyboard`/`mouse` 过滤驱动（`vhid: probe backend=interception … detail=Interception loaded (…\driver\interception.dll), kbd=1, mouse=11`） |

`SkyUltra.exe` 运行时读取同目录 `scripts/…` 与 `driver/…`（脚本路径、`-LocalZipPath` 由 `driver_pkg.rt` 按 exe 所在目录拼），所以 `dist/` 整个目录要一起拷贝/分发。

## 4. 运行主程序

```bash
cd skyultra/dist
./SkyUltra.exe                 # 正常启动（托盘图标、单实例互斥 Local\SkyUltraWindowsInstance）
./SkyUltra.exe --self-test     # 纯逻辑自检（不碰 DLL/驱动/注册表）；末行 PASS n/n，退出 0
./SkyUltra.exe --smoke-check   # 初始化桥 → 装钩子 → 关闭输入注入（set_input_active(false)）→ 关；打印 pipe=/ready=/hooks=
```

开发 / 验证用参数：

| 参数 / 环境变量 | 作用 |
|---|---|
| `--mock-ready` | 用 **Mock VHID 后端**并直接置就绪位（`hooks_ok`/vhid 就绪 + 假计数）——不发送任何真实输入、不需要驱动；用于 UI / 面板 / 单实例 / 退出链验证 |
| `--mock-lang=zh` / `--mock-lang=en` | 覆盖界面语言（仅开发用；`auto` 走系统语言 / 偏好） |
| `--reg-key=<子键>` 或环境 `SKYULTRA_REG_KEY` | 偏好读写改到 `HKCU\<子键>`（默认 `Software\SkyUltra`），避免测试污染真实偏好 |
| `SKYULTRA_PANEL_NOACTIVATE=1` | 面板显示时不抢前台 / 焦点（验证用） |
| `SKYULTRA_MENU_PROBE_FILE=<文件>` | 托盘右键菜单不出真实菜单，把所选命令号写进文件（内容如 `3` = 退出），用于无人值守退出链验证 |

说明：

- 首次运行（该注册表键下 `DisclaimerAcceptedVersion` < 1）视图为免责声明卡；点托盘左键/`slice_probe.ps1 tray-left` 才会展开面板（当前不会自动展开，见 `../docs/plan/acceptance-status.md` A1 / O-2）。要以解锁面板形态看 `--mock-ready`，可先接受免责声明，或在该测试键下写 `DisclaimerAcceptedVersion=1`。
- 日志：`%LOCALAPPDATA%\SkyUltra\logs\skyultra.log`（每行 `[本地时间戳] 文本`）。与 G-32 的偏差见 `../docs/plan/deviations.md` D-09。
- 单实例：第二个 `SkyUltra.exe` 会静默退出（日志 `another instance holds Local\SkyUltraWindowsInstance; exiting`）。
- 主要参数/环境变量读取点：`src/app.rt::parse_args`、`src/winbridge/ui.rs`、`src/winbridge/log.rs`。

示例（Git Bash，不抢焦点跑一遍就绪实例 + 探针）：

```bash
cd skyultra
SKYULTRA_PANEL_NOACTIVATE=1 SKYULTRA_REG_KEY='Software\SkyUltraWpH' ./dist/SkyUltra.exe --mock-ready &
powershell -NoProfile -ExecutionPolicy Bypass -File tools/slice_probe.ps1 info
powershell -NoProfile -ExecutionPolicy Bypass -File tools/slice_probe.ps1 tray-left   # 显示面板
powershell -NoProfile -ExecutionPolicy Bypass -File tools/slice_probe.ps1 esc        # Esc 关闭
```

（退出可用 `SKYULTRA_MENU_PROBE_FILE` + `tray-right`，或 `taskkill //F //IM SkyUltra.exe`。）

## 5. 运行 `SkyUltraTester.exe`

```bash
cd skyultra/dist
./SkyUltraTester.exe --self-test     # 自测（含 WDA 0x11 设置、标题两态、分类器、CLI/管道校验、语言解析等）
./SkyUltraTester.exe --smoke-test --lang zh   # 建窗读状态即退（--lang zh|en|auto）
./SkyUltraTester.exe --lang en       # 独立启动；不依赖主程序（无管道时走本地截屏/合成回退）
```

参数：`--lang zh|en|auto`、`--parent-pid <pid>`（1s 父进程守护）、`--control-pipe <name>`（控制管道名，由 `wb_tester_start` 注入）、`--log-path <file>`、`--self-test`、`--smoke-test`、`--out <file>`、`--help`。日志写 `%LOCALAPPDATA%\SkyUltra\tester\`。单实例互斥 `Local\SkyUltraTesterSingleInstance`。

## 6. 驱动脚本（`scripts/`，需管理员 UAC）

`install_vhid.ps1`（`#Requires -RunAsAdministrator`）：

```powershell
install_vhid.ps1 -ExpectedSha256 <64位hex> [-LocalZipPath <Interception.zip>] [-ResultPath <json>] [-DownloadUrl <url>]
```

- 必填 `-ExpectedSha256`（64 位 hex，拒绝全 0 占位）；`-LocalZipPath` 存在则离线优先，不存在才 `Invoke-WebRequest -TimeoutSec 60`；哈希校验通过后才建 `%ProgramFiles%\SkyUltra\driver`；解压后算 `fileHashes`、校验 Authenticode（官方 v1.0.1 的 `x64\interception.dll` / `install-interception.exe` 为 NotSigned：当前脚本用 `Confirm-RecordableSignature` 接受 Valid/NotSigned 并记入 manifest，只对 `interception.sys` 与 `System32\drivers\*.sys` 要求 Valid —— R5 复核时 `Assert-ValidSignature` 的必败点已不在）；写 `%ProgramData%\SkyUltra\install-manifest.json`（`installedAtUtc/preExistingInterception/archiveSha256/installDir/version/fileHashes`）；仅 `preExistingInterception=false` 时跑 `install-interception.exe /install`；`finally` 原子写 `{ok, stage, exitCode, message, ts}` 到 `-ResultPath`，退出 0/1。不改 Secure Boot / testsigning。
- 首次安装后需重启才激活（Toast：`安装完成，请重启 Windows 以激活驱动`）。
- 主程序调用时由 `src/driver_pkg.rt::default_install_args()` 拼出的命令行：
  `-NoProfile -NonInteractive -ExecutionPolicy Bypass -File "<exe目录>\scripts\install_vhid.ps1" -ExpectedSha256 <钉扎hex> [-LocalZipPath "<exe目录>\driver\Interception.zip"（文件存在才带）] -ResultPath "C:\ProgramData\SkyUltra\install-result.json"`，经 `wb_driver_run(kind, args)` → `ShellExecuteExW(runas)` 提权执行，结果走 `EV_DRIVER_RESULT`。

`uninstall_vhid.ps1`：`-ResultPath <json>`（同样原子 JSON 结果）；`preExistingInterception=true` 时保留驱动；只清驱动组件（`%ProgramFiles%\SkyUltra\driver`、manifest、`keyboard`/`mouse` 服务残留），**不删** `HKCU\Software\SkyUltra` 的偏好值（`LanguageSetting` / `ControlPipePath` / `DisclaimerAcceptedVersion` / `MirrorEnabled` / `InputMode`）。

`dist/driver/package.json` 与 `install_args`：运行时 `driver_pkg.rt::load_package()` 优先读 exe 同目录 `driver\package.json`，缺失或 sha256 非法则回退内置常量（永远不是空哈希）。

## 7. `tools/` 清单

| 脚本 | 用途 |
|---|---|
| `patch_gui.py` | 把 PE32+ exe 的子系统 3（console）改为 2（GUI）；幂等；`build.sh` 对两个 exe 都调 |
| `check_driver_pkg.py` | WP-H 驱动包卫兵：钉扎哈希格式/非占位、全仓占位字面量扫描、离线 zip 存在且哈希一致、四个常量非空（`build.sh` 第 0 步） |
| `make_driver_manifest.py` | 由 `driver_pkg.rt` 常量写 `dist/driver/package.json`（拒绝占位哈希） |
| `extract_interception_dll.py` | 从钉扎 zip 里取 `library/x64/interception.dll` 到 `dist/driver/interception.dll`（先核 zip 哈希再核 dll 哈希；已存在同文件则跳过） |
| `verify_dist.py` | 验收 `dist/`：三产物、GUI 子系统、脚本一致、zip/`package.json`/钉扎一致、两个 exe 的 `--self-test`（`--no-selftest` 可跳过自检） |
| `slice_probe.ps1` | 竖向切片验证探针（`info` / `tray-left` / `tray-right` / `esc` / `panel-click <x> <y>` / `shot <png>` / `menu-pick <n>` / `close` / …），只对 `dist/SkyUltra.exe` 的窗口发消息 |
| `skyultra.ps1` | R13b 一键入口 CLI（`on` / `off` / `status` / `mirror on\|off\|status`）：控制管道协议的纯客户端封装，协议零改动；退出码 0 成功 / 2 未运行 / 3 协议错误（R13a ux-plan §2） |

## 8. 已知偏差 / 现状 / 未完成

- 偏差（镜像降级 N/A、TCC 流程 N/A、`重启生效` N/A、更新器裁掉、驱动后端取舍、日志路径等）：`../docs/plan/deviations.md`。
- A1–A63 现状判定与阻塞项（O-1…O-9）：`../docs/plan/acceptance-status.md`。
- 各工作包报告：`../docs/plan/round2/wp{A,B,D,F,G,H}-report.md`、合并报告 `../docs/plan/round2/wpHG-report.md`、真实驱动端到端 `../docs/plan/round2/wpK-real-driver-report.md`、DPI/自吃中继修复 `../docs/plan/round2/wpL-dpi-relay-report.md`。
- 最终交付说明（产物清单 / 运行方式 / 验收统计 / 偏差 / 未验项）：`../docs/plan/final-delivery.md`。
- 各轮验收报告：`../docs/plan/round2/wpI-integration-report.md`（主流程接线）、`../docs/plan/round2/wpM-acceptance-pass-report.md`（R7 全量走查）；R8 收尾证据 `verify/r8_*`（A18 中英确认框截图、控制管道 46/46、自测/单测输出）。
