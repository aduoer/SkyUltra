# WP-H 报告（Round 3）— 构建 / 打包

线程：#26（R3 · WP-H 打包 + WP-G 文档/偏差/验收状态）。时间：2026-12-27 05:13–05:35（Asia/Shanghai，本机本地时间）。
项目根：`D:\Programming\Code\SkyUltra`（非 git 仓库；无分支 / commit / PR）。工作目录：`skyultra/`。

## 1. 改了什么（只动本线程所有权内文件）

| 文件 | 改动 |
|---|---|
| `skyultra/src/driver_pkg.rt` | **只改** `INTERCEPTION_ZIP_SHA256` 常量及其上方注释：占位 `000…000` → `AD038963D6413055765128B0B931F6E765147C9916DBA79E65D872B261F9AF10`（64 位大写，`sha256sum probes/vhid/dl/Interception.zip` 实测；与 `probes/vhid/out/STATUS.md` 记录的 zip 哈希一致）。其余行未动。 |
| `skyultra/build.sh` | 重写为「守卫 → DLL → Rattle exe → Tester exe → `dist/scripts` → `dist/driver` → `verify_dist.py` → 列清单」。新增：① 调 `tools/check_driver_pkg.py` 做哈希占位/离线包卫兵（失败即 `exit 1`）；② 调 `src/tester/build.sh build` 增量构建 `SkyUltraTester.exe`（源码更新才重建；顺手 `rmdir src/tester/tmp` 清掉该脚本无条件建的临时目录）；③ `dist/scripts/` 全量同步 `scripts/`；④ `dist/driver/Interception.zip`（来自 `../probes/vhid/dl/Interception.zip`，可用 `DRIVER_ZIP_SRC=` 覆盖）+ `dist/driver/package.json`（`tools/make_driver_manifest.py` 生成）；⑤ 末尾 `tools/verify_dist.py` 验收并分目录列 dist 清单。`export RUSTC PYTHON` 以便子脚本继承。 |
| `skyultra/tools/check_driver_pkg.py` | 新增。解析 `driver_pkg.rt` 的 4 个常量；校验 `INTERCEPTION_ZIP_SHA256` 是 64 位 hex 且非全 0；扫描 `src/*.rt` 是否残留 `"000…0"`（64 个 0）占位字面量；离线 zip 必须存在且 SHA-256 与钉扎一致（不区分大小写）；`INTERCEPTION_ZIP_NAME` / `VERSION` / `DOWNLOAD_URL` 非空。 |
| `skyultra/tools/make_driver_manifest.py` | 新增。由 `driver_pkg.rt` 生成 `dist/driver/package.json`：`{"file","sha256","version","downloadUrl"}`，sha256 大写；拒绝占位哈希。 |
| `skyultra/tools/verify_dist.py` | 新增。验收 dist：三产物非空；`SkyUltra.exe` / `SkyUltraTester.exe` 为 PE32+ 且 Subsystem=2；`dist/scripts/*.ps1` 与 `skyultra/scripts/` 逐字节一致；`dist/driver/Interception.zip` 哈希==钉扎；`dist/driver/package.json` 四字段与常量一致且 name 指向包内 zip；运行两个 exe 的 `--self-test`（`--no-selftest` 可跳过）。18 项检查。 |

未改：`src/*.rt` 其它文件、`src/winbridge/*.rs`、`src/tester/*.rs`、`src/tester/build.sh`、`scripts/*.ps1`、`docs/spec`、`docs/plan/round1`、`docs/plan/round2/wp{A,B,D,F}-report.md`、`.rt` 其它内容。

## 2. 命令 + 结果

| # | 命令 | 结果 |
|---|---|---|
| 1 | `sha256sum probes/vhid/dl/Interception.zip` | `ad038963d6413055765128b0b931f6e765147c9916dba79e65d872b261f9af10`（380 KB，解包可见 `Interception/library/x64/interception.dll`、`command line installer/install-interception.exe` 等；zip 内无 `.sys`） |
| 2 | `python -I tools/check_driver_pkg.py --rt src/driver_pkg.rt --zip ../probes/vhid/dl/Interception.zip --src-dir src` | exit 0：`check_driver_pkg: OK pinned=AD03…F9AF10 zip=AD03…F9AF10 file=…/probes/vhid/dl/Interception.zip` |
| 3 | 守卫负向测试（`%TEMP%\skyultra_wph_guard` 临时副本，测完已删）：全 0 占位 / 错误哈希 / 缺 zip | 全 0：exit 1（3 条 FAIL：占位、占位字面量扫描、与 zip 不符）；错误哈希 `AAAA…`：exit 1（与 zip 不符 + 同目录占位夹具被扫出）；缺 zip：exit 1（`offline driver package missing`） |
| 4 | `cd skyultra && ./build.sh`（增量，改 `driver_pkg.rt` 后） | exit 0：`check_driver_pkg: OK` → `rustc winbridge.dll` → `rattle SkyUltra.exe`（`patched subsystem 3 -> 2`）→ `SkyUltraTester.exe up to date` → `dist/scripts/` → `make_driver_manifest: wrote … sha256=AD03…` → `verify_dist: SkyUltra.exe --self-test rc=0 bytes=196` / `SkyUltraTester.exe --self-test rc=0 bytes=2706` / `verify_dist: OK (18 checks)` |
| 5 | `./build.sh clean`（干净全量，含 Tester 重建：rustc 13 个 warning，无 error） | exit 0；同上步骤全过，`verify_dist: OK (18 checks)`。`src/tester/tmp` 未残留；`dist/` 见 §3 |
| 6 | 再跑 `./build.sh`（幂等） | 三个构建步骤均 `up to date`，守卫 / 打包 / `verify_dist: OK (18 checks)` 仍过 |
| 7 | `./dist/SkyUltra.exe --self-test` | exit 0；`localization 5/5, core 60/60, json 10/10, proto 8/8, keymap 8/8, input_filter 6/6, cursor_step 5/5, uuid 12/12, classifier 8/8, driver_pkg 6/6` → `PASS 128/128`（钉扎真实哈希后 `driver_pkg` 仍 6/6） |
| 8 | `./dist/SkyUltraTester.exe --self-test` | exit 0；41 行 CHECK 全 `=PASS`，0 FAIL（含 WDA 0x11、标题中英两态、分类器、管道/CLI 校验） |
| 9 | `--mock-ready` 实测：`SKYULTRA_PANEL_NOACTIVATE=1 SKYULTRA_REG_KEY='Software\SkyproWpH' ./dist/SkyUltra.exe --mock-ready`（后台）→ `tools/slice_probe.ps1 info` / 第二个实例 / `tray-left` / `esc` | 第一实例 PID 2684；`bridge hwnd=0x5C07E0 136x39` / `panel hwnd=0x1707AC 372x359`；第二实例 `exit=0`（日志 `wb_init: another instance holds Local\SkyproWindowsInstance; exiting`，pids 仍 2684）；`tray-left` → `panel visible=True size=372x430`（全新测试键 `accepted=0` → 免责声明视图）；`esc` → `panel: hidden reason=esc`。日志含 `vhid: selected mock backend (--mock-ready)`、`skyultra: started … ready=1 capture=1 hooks=1 vhid=1 mock_ready=1 … reg_key=Software\SkyproWpH`；`HKCU\Software\SkyproWpH` 事后不存在（无写入）。随后 `taskkill //PID 2684 //F` 清掉实例 |
| 10 | 优雅退出链：`SKYULTRA_MENU_PROBE_FILE=<temp>/…txt`（内容 `3`）+ `tray-right` | `tray: right click` → `tray: menu probe (not shown) items=14 [… 3=quit] cmd=3` → `skyultra: quit requested` → `wb_tester_stop: no tester running` → `vhid-bridge reset before exit`（×2）→ `tray: icon removed` → `ui: shutdown requested` → `ui: message loop ended` → `wb_shutdown: done` → `skyultra: shutdown tester_stop=-1 relay_stop=0 vhid_reset=0 bridge=0` → `skyultra: exit`；`slice_probe info` → `pids=`（无残留）；临时探针文件已删 |
| 11 | `Get-AuthenticodeSignature`（临时解包到 `%TEMP%\skyultra_wph_probe`，已删） | `Interception/library/x64/interception.dll => NotSigned`；`Interception/command line installer/install-interception.exe => NotSigned` → 记录为阻塞缺陷 O-1（见 §4） |
| 12 | 环境状态（只读） | `keyboard => Running`、`mouse => Running`；`C:\ProgramFiles\Skypro` 不存在；`C:\ProgramData\Skypro` 不存在；`HKCU\Software\Skypro` 存在，值 `LogDirUUID, LogFileUUID, ControlPipeUUID, BridgePipeUUID, ControlPipePath` |

清理：临时目录 `%TEMP%\skyultra_wph_guard`、`%TEMP%\skyultra_wph_probe`、临时探针文件均已删；`dist/` 无临时文件；无残留 `SkyUltra*` 进程。

## 3. `dist/` 产物清单（clean 构建后实测）

```
dist/
  SkyUltra.exe            1.1 MB    sha256 b6366593d19c0d055555f4f03962e4a780f8608b7de351878083c6ac7eb7cc63
  winbridge.dll           511.0 KB  sha256 598317604096dcb3bd87376d8fa0e998814142e1fcf2f1d225d742b430ceb82c
  SkyUltraTester.exe      513.5 KB  sha256 c31b782e76d14eebf59cc987d2d968c825ac7ec686c367c9fba1dcfac55fac9f
  SkyUltraTester.pdb      1.6 MB    （rustc 调试符号，随构建产生）
  scripts/install_vhid.ps1    10.1 KB  sha256 1972110e2d42fe722141a5708cba6602156fe85a57690642ef743979e8c8dbf4
  scripts/uninstall_vhid.ps1   6.1 KB  sha256 9d6b2549da718d515d59d35c396b79d805a8e74c2df5846fad9aa53396a9b652
  driver/Interception.zip      380 KB  sha256 ad038963d6413055765128b0b931f6e765147c9916dba79e65d872b261f9af10
  driver/package.json          238 B   sha256 83faf5dca404cc04a005e38fd0cc9b2d69d332213ae1dfe1bdc94e2b17fe3dc6
```

`dist/driver/package.json` 内容：

```json
{
  "file": "Interception.zip",
  "sha256": "AD038963D6413055765128B0B931F6E765147C9916DBA79E65D872B261F9AF10",
  "version": "v1.0.1",
  "downloadUrl": "https://github.com/oblitum/Interception/releases/download/v1.0.1/Interception.zip"
}
```

（两个 exe 的 sha256 会随源码推进变化；`verify_dist.py` 不比对 exe 哈希，只验存在/子系统/自检。）

## 4. 没验证的 / 遗留

- **A17 驱动安装未端到端跑**（UAC + 真实安装）：有意不跑。且发现静态阻塞 **O-1**：`scripts/install_vhid.ps1` 的 `Assert-ValidSignature` 要求 `interception.dll` 的 `Get-AuthenticodeSignature` = Valid，但官方 v1.0.1 的 `x64\interception.dll` 与 `install-interception.exe` 实测 **NotSigned**（包内也无 `interception.sys`，`.sys` 由 installer 安装且本机已装 `.sys` 签名 Valid）。脚本会在 `verify-binaries` 抛错。该脚本属 WP-D，不在 WP-H 文件所有权内，未改 → 交 lead 派单（可选修法：只对存在的 `interception.sys` 校验签名 / 改为记录签名状态 + 依赖 zip 哈希钉扎）。
- **G-39 版本号 / AppIcon 未动**：`texts.rt` 的 `APP_VERSION` 仍是 `v0.1.0`（原版 `v0.0.7`）、`BACKEND_NAME="Mock"` 硬编码、面板头仍占位 logo；这些属 WP-A / WP-B 文件，不在 WP-G/H 所有权内，登记 `deviations.md` D-11 待 lead 裁定。
- `dist/SkyUltraTester.pdb` 保留在 `dist/`（rustc 默认产物，非运行必需；如需更干净的发行包可后续把 pdb 移出，未做）。
- `--smoke-check` 本轮未重跑（会短暂装真实 LL 钩子；WP-A 报告已跑过，`pipe=-1` 因管道仍是桩）。
- 未改 `src/tester/build.sh` 的 13 个编译 warning（属 WP-F；不影响产物）。
- 构建机依赖 `probes/vhid/dl/Interception.zip` 作为离线包来源；换机器构建需带该文件或设 `DRIVER_ZIP_SRC`。
