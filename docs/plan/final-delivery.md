# SkyUltra 最终交付说明（R8 收尾 · 2026-12-27 08:50 Asia/Shanghai）

> 仓库根：`D:\Programming\Code\SkyUltra`；构建目录 `skyultra/`；产物 `skyultra/dist/`。
> 本文是交付入口：产物清单 → 运行方式（含真实驱动 / `--mock-ready` / `--self-test` / 控制管道 / Tester）→ 验收统计 → 已知偏差 → 未验证项。
> 规格：`docs/spec/01`–`06`；验收条目原文：`docs/spec/05-acceptance-checklist.md`；逐条现状：`docs/plan/acceptance-status.md`；偏差登记：`docs/plan/deviations.md`。

---

## 1. 交付产物（`skyultra/dist/`）

由 `cd skyultra && ./build.sh`（或 `./build.sh clean` 全量）生成；`build.sh` 末尾的 `tools/verify_dist.py` 做打包校验（19 checks，含两个 exe 的 `--self-test`）。

| 文件 | 大小（本次构建） | SHA-256（本次构建，重建会变） | 说明 |
|---|---:|---|---|
| `SkyUltra.exe` | 1,216,512 B（≈1.2 MB） | `dc10c5d2c133f4e7…6f19f48` | Rattle 写的**主程序**（逻辑/状态机/文案/事件分发），PE32+ GUI 子系统；运行时需要同目录 `winbridge.dll` |
| `winbridge.dll` | 709,632 B（≈693 KB） | `4b98a01a216576d9…a4f951b19` | Rust 写的 WinBridge 桥接 DLL：托盘 / 面板（含 A18 确认框）/ Toast / 钩子 / 中继 / VHID 后端 / 驱动执行器 / 剪贴板 / 控制管道 |
| `SkyUltraTester.exe` | 526,336 B（≈514 KB） | `e325f9524338833c…a796d761` | Rust 写的**独立测试面板**（SkyproTester 复刻），PE32+ GUI；与主程序同目录时可由主程序「测试」按钮拉起 |
| `SkyUltraTester.pdb` | 1,667,072 B | — | Tester 的调试符号（非运行必需，随构建产生） |
| `scripts/install_vhid.ps1` | 14,320 B | — | 一键安装驱动脚本（`#Requires -RunAsAdministrator`；`-ExpectedSha256` 必填，哈希钉扎；写 `%ProgramData%\Skypro\install-manifest.json`） |
| `scripts/uninstall_vhid.ps1` | 7,322 B | — | 一键卸载驱动脚本（`preExistingInterception=true` 时保留已有驱动；只清驱动组件，不删 `HKCU\Software\Skypro` 偏好） |
| `driver/Interception.zip` | 389,119 B | `AD038963D6413055765128B0B931F6E765147C9916DBA79E65D872B261F9AF10` | 离线 Interception v1.0.1 驱动包（钉扎哈希见 `src/driver_pkg.rt`） |
| `driver/package.json` | 238 B | — | 驱动包清单 `{file, sha256, version, downloadUrl}`（由 `driver_pkg.rt` 常量生成） |
| `driver/interception.dll` | 11,264 B | `ab88164c11b1b484…60443c8` | 从钉扎 zip 解出的 x64 Interception API dll（运行时 VHID 探针经 `exe 目录\driver\` 加载） |

> 整个 `dist/` 目录要一起分发（`SkyUltra.exe` 按 exe 所在目录拼 `scripts/…` 与 `driver/…` 路径）。
> **R13e 重打包（2026-12-29）**：`skyultra/SkyUltra-v0.1.0-win64.zip`（= `dist/` 全部内容去 `.pdb`，1,289,497 B，SHA-256 `1ed0d1a71878afeffbb11edce1e84cc6a662716679d1b5c079da8e827096847a`）。R13 轮后 dist 二进制已变，此包取代 v0.1.0 release 资产（原 sha256 `12e92245…cec`，口径见 round2/wpR 报告 §6 第 15 行）。
> 源码树：`skyultra/src/*.rt`（Rattle 主程序）、`skyultra/src/winbridge/*.rs`（DLL）、`skyultra/src/tester/*.rs`（Tester）、`skyultra/tools/`（构建/验收辅助脚本）、`skyultra/verify/`（截图与测试输出证据）。

---

## 2. 构建

环境：Windows 11 + Git Bash；`rustc`（默认 `~/.cargo/bin/rustc.exe`，可用 `RUSTC=` 覆盖）、`python`（可用 `PYTHON=` 覆盖）、本地 Rattle 工具链 `skyultra/toolchain/rattle.exe`、离线驱动包 `probes/vhid/dl/Interception.zip`（可用 `DRIVER_ZIP_SRC=` 覆盖）。无 Cargo / 无第三方 crate。

```bash
cd skyultra
./build.sh            # 增量构建 + 打包 + verify_dist.py（跳过 up-to-date 步骤）
./build.sh clean      # 删 dist/ 后全量构建
```

顺序：`tools/check_driver_pkg.py` 驱动包卫兵 → `rustc --crate-type cdylib -O` 构建 `winbridge.dll` → `rattle.exe build --unproved --baseline --target x86_64-windows` + `tools/patch_gui.py`（子系统 3→2）→ `src/tester/build.sh build`（`rustc -O` + patch_gui）→ 拷 `scripts/`、`driver/`（zip / `package.json` / `interception.dll`）→ `tools/verify_dist.py`。

**R8 最终验证（本次实跑）**：`./build.sh` → `verify_dist: OK (19 checks)`。

---

## 3. 怎么运行

### 3.1 主程序（`SkyUltra.exe`）

```bash
cd skyultra/dist
./SkyUltra.exe                 # 正常启动（托盘图标；单实例互斥 Local\SkyproWindowsInstance）
./SkyUltra.exe --self-test     # 纯逻辑自检（不碰 DLL/驱动/注册表）；末行 PASS n/n，退出 0
./SkyUltra.exe --smoke-check   # 初始化桥 → 装钩子 → 关输入注入 → 关；打印 pipe=/ready=/hooks=
```

- 首次运行：显示免责声明卡（同意后写 `DisclaimerAcceptedVersion=1`）；三项门槛就绪（OS build 判定 / 低级钩子 / 内核虚拟 HID）后进入解锁面板（双开关 + 底栏 `测试 / 复制运行日志 / ⋯`）。
- 偏好：`HKCU\Software\Skypro`（`DisclaimerAcceptedVersion` / `MirrorEnabled` / `InputMode` / `LanguageSetting` / `ControlPipePath` 等）。
- 日志：`%LOCALAPPDATA%\Skypro\logs\skyultra.log`（每行 `[yyyy-MM-dd HH:mm:ss.fff] 文本`；**固定路径，偏差 D-09 已接受**）。

开发 / 验证用参数与环境变量（只在验证时用，不影响正常启动）：

| 参数 / 环境变量 | 作用 |
|---|---|
| `--mock-ready` | 用 **Mock VHID 后端**并直接置就绪位（不需驱动、不发送真实输入）；用于 UI/面板/单实例/退出链/UAC 之外的流程验证 |
| `--mock-lang=zh` / `--mock-lang=en` | 覆盖界面语言（`auto` 走系统语言 / 偏好） |
| `--reg-key=<子键>` 或 `SKYULTRA_REG_KEY` | 偏好读写改到 `HKCU\<子键>`（默认 `Software\Skypro`），避免测试污染真实偏好 |
| `SKYULTRA_PANEL_NOACTIVATE=1` | 面板显示时不抢前台 / 焦点 |
| `SKYULTRA_MENU_PROBE_FILE=<文件>` | 托盘菜单不弹出，把文件里的整数当所选命令号（1 open / 2 toggle / 3 quit / 10 uninstall / 101–103 语言 …）；用于无人值守验证 |
| `tools/slice_probe.ps1 <action>` | 验证探针（只发窗口消息）：`info` / `tray-left` / `tray-right` / `esc` / `panel-click <x> <y>` / `shot <png>` / `menu-pick <n>` / `close` |

### 3.2 真实驱动模式（Interception v1.0.1）

- 本机已由探针线程装过 Interception v1.0.1（`keyboard` / `mouse` 服务 Running）。干净机器上：`⋯ / 托盘 → 一键安装内核驱动…`（或直接提权跑 `scripts/install_vhid.ps1 -ExpectedSha256 <钉扎hex> [-LocalZipPath <Interception.zip>] [-ResultPath <json>]`）；首次安装后需重启 Windows 才激活（Toast `安装完成，请重启 Windows 以激活驱动`，偏差 D-06）。
- 驱动就绪时启动即 `ready=1 capture=1 hooks=1 vhid=1`（日志 `vhid: selected signed Interception backend` / `vhid: probe backend=interception … kbdReady=1 pointingReady=1`）；不需要 `--mock-ready`。R5/R6/R7 的真实驱动端到端记录：`docs/plan/round2/wpK-real-driver-report.md`、`wpL-dpi-relay-report.md`、`wpM-acceptance-pass-report.md`。
- 一键卸载：`⋯ → 一键卸载内核驱动…` → 确认框（标题/三条要点/末句/`确认卸载`/`取消`，A18）→ 确认后 force-lock + 清镜像 + 提权执行 `uninstall_vhid.ps1`；`preExistingInterception=true` 时保留已装驱动。**R8 只验证了确认框渲染与取消/Esc；真实 UAC 卸载未跑**（见 §6）。

### 3.3 控制管道（Control API，`docs/spec/03` 的 Windows 等价）

- 传输：命名管道 `\\.\pipe\skypro-<ControlPipeUUID>`（字节模式双向；仅当前用户 SDDL + 拒绝远程客户端）；管道名写在 `HKCU\Software\Skypro\ControlPipePath`（也可用环境变量 `SKYPRO_CONTROL_PIPE` 覆盖，须以 `\\.\pipe\` 开头）。桥接管道：`\\.\pipe\skypro-vhid-<BridgePipeUUID>`。UUID 由 `src/uuid.rt` 生成并落 `HKCU\Software\Skypro`。
- 协议：请求 = 单个 UTF-8 JSON 对象 + `\n`；响应 = 单个紧凑 JSON 对象 + `\n`；成功必含 `"ok":true`，失败 `{"ok":false,"error":"<文本>"}`。
- 命令（7 条）：`status`、`inspect_windows`、`vhid_status`、`mirror`（无 `enabled` 只读；`enabled:true|false` 设置）、`mode`（`"off"` / `"vhid"`，另有别名 `on`/`mode2`/`mode2a`；`vhid` 受门槛约束）、`screenshot`（可选 `rect` / `wid` / `path`，路径必须落在 temp 目录内且为 PNG）、`synth_click`（`x`,`y`；Windows 版不发送 SendInput，回 `synthetic input disabled (SendInput not used in this build)`，Tester/主程序本地回退）。
- 例（PowerShell，管道名取注册表 `ControlPipePath`）：
  ```powershell
  $p = (Get-ItemProperty 'HKCU:\Software\Skypro').ControlPipePath
  $c = New-Object System.IO.Pipes.NamedPipeClientStream('.', ($p -replace '^\\\\\.\\pipe\\',''), 'InOut')
  $c.Connect(2000); $w = New-Object IO.StreamWriter($c); $w.AutoFlush = $true; $w.WriteLine('{"cmd":"status"}')
  (New-Object IO.StreamReader($c)).ReadLine()
  ```
- 自测客户端：`python -I tools/control_pipe_test.py --reg-key Software\Skypro`（连接正在运行的主程序；跑 46 项断言：7 条命令 + 非法 JSON/空行/缺 cmd/未知 cmd/并发等）。
  **R8 实跑**：`python -I tools/control_pipe_test.py --reg-key Software\SkyUltraR8A18`（`--mock-ready` 实例）→ **RESULT: 46 passed, 0 failed**（`verify/r8_control_pipe_46.txt`）。

### 3.4 Tester（`SkyUltraTester.exe`）

```bash
cd skyultra/dist
./SkyUltraTester.exe --self-test               # 自测（分类器/标题两态/CLI/管道/语言/设备跟踪等）
./SkyUltraTester.exe --smoke-test --lang zh    # 建窗读状态即退（--lang zh|en|auto）
./SkyUltraTester.exe --lang en                 # 独立启动（无管道时走本地截屏/合成回退）
```

- 参数：`--lang zh|en|auto`、`--parent-pid <pid>`（1s 父进程守护）、`--control-pipe <name>`（由主程序 `wb_tester_start` 注入）、`--log-path <file>`、`--self-test`、`--smoke-test`、`--out <file>`、`--help`。日志写 `%LOCALAPPDATA%\Skypro\tester\`；单实例互斥 `Local\SkyUltraTesterSingleInstance`。
- 由主程序拉起：面板底栏 `测试` 按钮或 `⋯` 菜单（`SkyUltraTester.exe` 与主程序同目录）；窗口带 `WDA_EXCLUDEFROMCAPTURE`（`SetWindowDisplayAffinity(0x11)`，对应 macOS `sharingType=none`），标题两态 `[防截屏开启 · sharingType=none]` / `[允许截屏 · sharingType=readOnly]`。
- 事件日志四类判定（`tester/classifier.rs`）：`✅硬件/放行`、`🚨合成/告警`、`⚠️异常/无f87`、`⚠️带f42标记`、`ℹ️常规事件`、`⚡无事件/AX`；SkyUltra 自己中继的事件带 `dwExtraInfo=0x52594B53`（`SKYR`）按 `HardwarePass` 判。
- **R8 修复**：`tester/capture.rs::record_device` —— Raw Input 的 `hDevice==0`（SendInput 合成输入）不再覆盖「最后已知设备」，避免随后到来的中继事件被误判成 `系统事件(f41=0,f87=0)`；2 个新单测覆盖（Tester 单测 87→89）。

### 3.5 一键验收命令（全部可在本机重跑）

```bash
cd skyultra
./build.sh                                                        # → verify_dist: OK (19 checks)
./dist/SkyUltra.exe --self-test                                   # → PASS 128/128
./dist/SkyUltraTester.exe --self-test                             # → 41 PASS / 0 FAIL
~/.cargo/bin/rustc.exe --edition 2021 --test src/winbridge/lib.rs -o "$TEMP/wb_tests.exe" && "$TEMP/wb_tests.exe"   # → 59 passed
bash src/tester/build.sh test                                     # → 89 passed
# 控制管道 46 项：先起一个实例，再跑客户端
SKYULTRA_REG_KEY='Software\SkyUltraR8' SKYULTRA_PANEL_NOACTIVATE=1 ./dist/SkyUltra.exe --mock-ready &
python -I tools/control_pipe_test.py --reg-key Software\SkyUltraR8      # → RESULT: 46 passed, 0 failed
```

对应 R8 证据：`skyultra/verify/r8_selftest_main.txt`、`r8_selftest_tester.txt`、`r8_winbridge_tests.txt`、`r8_tester_tests.txt`、`r8_control_pipe_46.txt`。

---

## 4. 验收统计（A1–A63，R8 终态）

| 状态 | 条数 | 编号 |
|---|---:|---|
| ✅ 已验通过 | 51 | A1 A2 A3 A4 A5 A6 A7 A8 A9 A10 A11 A12 A13 A14 A15 A16 A19 A20 A21 A22 A23 A24 A25 A27 A28 A32 A33 A34 A35 A36 A37 A38 A41 A42 A44 A45 A46 A47 A49 A50 A51 A52 A53 A54 A55 A56 A57 A58 A59 A60 A62 |
| 🟢 已实现-待验 | 1 | A18 |
| 🟡 部分实现 / 未通过 | 5 | A17 A39 A43 A48 A61 |
| ❓ 未验证（有实现） | 3 | A30 A31 A40 |
| ⚪ 未实现 | 0 | — |
| ⛔ N/A / 偏差 | 3 | A26 A29 A63 |

合计 63；由 `acceptance-status.md` 状态列机械重数一致。R8 改判：**A18 🟡→🟢**（确认框文案按 02:173 补齐 + 340×226 卡片消除英文截断；真实 UAC 卸载未跑）、**A60 🟡→✅**（日志路径 UUID 化按已接受偏差 D-09，可验子集全过）。

文档链接（均相对仓库根）：

- 逐条现状与证据：`docs/plan/acceptance-status.md`
- 已知偏差登记：`docs/plan/deviations.md`
- 验收清单原文：`docs/spec/05-acceptance-checklist.md`
- 规格：`docs/spec/01-overview.md`、`02-features.md`、`03-control-api.md`、`04-pr17-windows-port.md`、`06-windows-mapping.md`
- 工作包报告：`docs/plan/round2/wpA-report.md`、`wpB-report.md`、`wpC-report.md`、`wpD-report.md`、`wpE-report.md`、`wpF-report.md`、`wpG-report.md`、`wpH-report.md`、`wpHG-report.md`、`wpI-integration-report.md`、`wpJ-script-report.md`、`wpK-real-driver-report.md`、`wpL-dpi-relay-report.md`、`wpM-acceptance-pass-report.md`
- 验收证据目录：`skyultra/verify/`（`wpM_*` = R7 走查；`r8_*` = R8 收尾）
- 未对齐缺口与裁决：`docs/plan/gap-remediation.md`

---

## 5. 已知偏差清单（`docs/plan/deviations.md` 摘要）

| 编号 | 偏差 | 影响验收 | 现状 |
|---|---|---|---|
| D-01 | 防截屏窗口「可见镜像」降级：`WDA_EXCLUDEFROMCAPTURE` 跨进程抓帧被 win32k/DWM 清零 → 只做「发现 + 计数 + 透明/清除」（`protectedWindows` 计、`mirrorWindows=0`），镜像窗骨架保留但不创建；不做注入/内核抓帧 | A28（✅ 降级口径）、A29 ⛔、A30/A31 ❓、A48 | 已接受 |
| D-02 | TCC 授权流程 N/A → Windows 等价：行 1 = OS build（`wb_os_build`）、行 2 = 钩子重装 `wb_hooks_reinstall`、行 3 = 驱动四态 | A14（等价流程）、A15 | 已接受 |
| D-03 | `重启生效 / Restart` 按钮 N/A：条件逻辑保留但正常环境永不出现；`重启 Skypro` 菜单项单独保留 | A26 ⛔ | 已接受（不计通过） |
| D-04 | 更新器裁掉（Rattle std 无 TLS；`EV_MENU_CHECK_UPDATE` 只记日志，菜单项恒禁用） | A63 ⛔ | 已接受（不计通过） |
| D-05 | 驱动后端只用 Interception v1.0.1（PR17 默认）+ `--mock-ready` Mock 后端；VHF 脚手架保留但不做 | A16–A18、A34–A44 | 已接受 |
| D-06 | 首次安装驱动需重启才激活：Toast 改 `安装完成，请重启 Windows 以激活驱动` + `已安装 · 请重启 Windows 激活驱动` + `重启` 按钮 | A16 / A17 | 已接受 |
| D-07 | LL 钩子链四类无等价（tap 顺序 / f42 隧道 / f87 设备学习 / 后台目标 PID 直通） | 并入 A34–A44 判据 | 已接受 |
| D-08 | `screenshot` 的 `wid`（按窗口号截图含被遮挡）部分 N/A：`CopyFromScreen` 只能截屏幕区域；WDA 窗口如实失败/黑 | A57 的 wid 子项 | 已接受 |
| D-09 | 日志位置/权限/首行摘要偏差：固定 `%LOCALAPPDATA%\Skypro\logs\skyultra.log`，无 UUID 目录/文件名、无首行摘要；权限继承每用户 ACL | A60（按偏差 ✅）、A61（🟡） | **R8 lead 裁决：已接受偏差**（O-7 关闭） |
| D-10 | 安装期 LaunchDaemon UUID 随机化 N/A：Windows 无 LaunchDaemon；替代 = UUID 生成 + 安装 manifest 的 `preExistingInterception` 等 | 无独立 A 编号 | 已接受 |
| D-11 | 应用头版本号 `v0.1.0`（原版 `v0.0.7`）、面板头占位 logo（macOS AppIcon 未内嵌）、`BACKEND_NAME` 硬编码 `Mock` | A6 / A13 的图头与版本显示 | 待 lead 裁定 |
| T-01 | 托盘 tooltip `Skypro`（非 `Skypro（左键打开面板 · 右键菜单）`） | A6 | 已随 O-5 在 WP-I 修复（三态 tip 实测） |
| T-02 | 驱动安装成功但未激活 Toast 为 Windows 短句（见 D-06） | A16 / A17 | 与 02 F5.3 macOS 逐字有差，随 D-06 |
| T-03 | 保留 macOS 独有的「检查更新」菜单项但恒禁用；无「发现新版本」/下载卡 UI | 同 D-04 | 随 D-04 |

---

## 6. 未验证 / 未做清单（交付时如实标注）

**验收表里仍未通过的 9 条**

| 编号 | 状态 | 未验证内容与原因 |
|---|---|---|
| A17 | 🟡 | 一键安装真实 **UAC** 端到端未跑（脚本静态阻塞 O-1 已解除；需干净环境/VM：本机已装 Interception，`preExisting` 会直接保留） |
| A18 | 🟢 | 确认框文案/卡片截断已修并实机验证（中/英、取消/Esc/空白点击）；**确认后 → force-lock → 提权卸载 → 卸载结果 Toast / 回滚 Toast** 未实跑（R8 约束不做 UAC 装/卸、不重启） |
| A39 | 🟡 | 「物理鼠标」点击复位未用真物理鼠标测；以 `--mark=0` 的非注入 Interception stroke 作等价替身（R6 实测 0.3 ms 复位） |
| A43 | 🟡 | VHID 落点微步：单屏 150% 下 20 点 ≤1 px + 拖拽连续已验；**多显示器 / 负坐标 / 100% 缩放屏**未测 |
| A48 | 🟡 | 镜像开分支受 D-01 限制（无可视镜像帧，Tester 截屏仍不可见），提示语按 macOS 语义保留 |
| A61 | 🟡 | 日志 ACL / 权限 / 内容未逐项验（路径按 D-09 已接受；ACL 继承 `%LOCALAPPDATA%`） |
| A30 | ❓ | 镜像窗不抢焦点/不拦截/不进任务栏：无可见镜像窗（D-01），未实机走查 |
| A31 | ❓ | 拖动目标窗口镜像隐藏/恢复跟随：同上无可见镜像窗；G-20 的 WinEventHook 备用钩子未做 |
| A40 | ❓ | 物理 Esc 按下复位未验（未找到安全的非注入 Esc 造法） |

**已判 ✅ 但带保留的观察（R7 报告 §7 记录）**

- A17/A18/A60/A62 的「首次/全新安装」前提依赖干净环境（本机已装 Interception，O-6）。
- A59：另一 Windows 用户账户连接控制管道未实测（单用户机；SDDL 当前用户 + `PIPE_REJECT_REMOTE_CLIENTS` 在码）。
- A35：以非注入 Interception stroke 等价真人物理点击；Tester 日志中同一击并列显示注入行（🚨）与中继行（✅）（Tester 钩子先于 SkyUltra）。
- A36：「后台目标窗口」无 Windows 等价（SendInput 只送前台）；微软拼音候选选词（IME 合成全流程）未实机。
- A44：VHF 后端未做/未测（Interception 逐键 stroke 模型下 32 键并发已验）。
- A50：「⚠️异常/无 f87」类依赖 Raw Input 到达时序，五类各在实机出现过一次（非稳定可复现）。
- A33：排除类名（explorer 托盘/桌面等）只有单测覆盖；真实窗口按 owner 排除已验。
- A24：`copy_logs_tail` 的空日志/无日志 Toast 分支未造出（日志恒非空）。
- A6/A7–A9：16×16 实际托盘像素未截（托盘由 Atrium dock 承载、图标在溢出区）；状态/tooltip 日志与位图探针已覆盖。
- A18 的第三条要点沿用规格原文 `Karabiner …`（与 02:173 逐字；Windows 实际驱动为 Interception，属「文案照规格」而非驱动名替换）。

**本轮（R8）按约束不做**：不 UAC 安装/卸载驱动、不重启、不改启动项；不向不可控位置 SendInput；不弹窗/不抢焦点（所有验证用 `--mock-ready` + `SKYULTRA_PANEL_NOACTIVATE=1` + 窗口消息探针，未触碰真实键鼠/驱动/游戏前台）。

**未逐条执行 05 的操作步骤**：本表与 `acceptance-status.md` 是「现状判定 + 证据出处」，不是逐条「实际 / 期望 / 通过|失败」验收记录；`docs/spec/` 与 `docs/plan/round1/` 未改动。

---

## 7. R8 收尾改动（2026-12-27 08:50）

| 项 | 改动 | 验证 |
|---|---|---|
| A18 文案 | `skyultra/src/texts.rt::push_dialog` 正文按 02:173 补齐：引导句 + 三条要点 + 空行 + 末句（中英同构，槽 92） | 截图 `verify/r8_A18_uninstall_dialog_zh.png` / `_en.png` |
| A18 截断 | `skyultra/src/winbridge/panel.rs` 确认框 300×150 → 340×226（`DLG_W/DLG_H`、`DLG_TEXT_X/W`、`DLG_BODY_Y/H`、`DLG_BTN_*` 常量；标题/正文宽 304、正文高 132、按钮 146×32，命中区同步） | 中英标题/正文完整无截断；取消 (70,220)/空白 (186,100)/Esc 行为见 `r8_A18_session_zh.log` / `r8_A18_session_en.log` |
| Tester bug | `skyultra/src/tester/capture.rs::record_device`：Raw Input `hDevice==0` 不再覆盖最后已知设备；`handle_raw_input` 改调它；+2 单测 | `bash src/tester/build.sh test` → 89 passed（87→89） |
| A60 判定 | `docs/plan/acceptance-status.md` A60 → ✅（偏差 D-09）；`docs/plan/deviations.md` D-09 → 已接受偏差（lead R8 裁决）；O-7 关闭 | 机械重数 63 条一致：✅51 · 🟢1 · 🟡5 · ❓3 · ⚪0 · ⛔3 |
| 交付说明 | 新增 `docs/plan/final-delivery.md`；`README.md` §3/§8 同步 | — |
