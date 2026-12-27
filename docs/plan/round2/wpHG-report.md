# Round 3 · WP-H（打包）+ WP-G（文档/偏差/验收状态）合并报告

线程：#26（R3 · WP-H 打包 + WP-G 文档/偏差/验收状态）。时间：2026-12-27 05:13–05:35（Asia/Shanghai，本机本地时间）。
项目：`D:\Programming\Code\SkyUltra`（非 git 仓库；无分支 / commit / PR）。详版见 `docs/plan/round2/wpH-report.md`、`docs/plan/round2/wpG-report.md`。

## 改了什么

| 文件 | 说明 |
|---|---|
| `skyultra/src/driver_pkg.rt` | 只改常量 + 注释：`INTERCEPTION_ZIP_SHA256` 占位全 0 → 真实值 `AD038963D6413055765128B0B931F6E765147C9916DBA79E65D872B261F9AF10`（`sha256sum probes/vhid/dl/Interception.zip`；与 `probes/vhid/out/STATUS.md` 记录的哈希一致） |
| `skyultra/build.sh` | 加：驱动包占位/哈希卫兵（`check_driver_pkg.py`，失败即退出 1）、`SkyUltraTester.exe` 增量构建（调 `src/tester/build.sh build`）、`dist/scripts/` 同步、`dist/driver/Interception.zip` + `dist/driver/package.json`、末尾 `verify_dist.py` 验收 + 分目录列清单 |
| `skyultra/tools/check_driver_pkg.py`（新） | 钉扎哈希格式/非全 0 + 全仓 `.rt` 占位字面量扫描 + 离线 zip 一致校验 + 四常量非空 |
| `skyultra/tools/make_driver_manifest.py`（新） | 从 `driver_pkg.rt` 生成 `{file, sha256, version, downloadUrl}` |
| `skyultra/tools/verify_dist.py`（新） | 18 项验收检查（三产物 / PE32+ GUI 子系统 / 脚本一致 / zip+manifest 与钉扎一致 / 两个 exe `--self-test`） |
| `docs/plan/acceptance-status.md`（新） | A1–A63 逐条现状判定 + 证据出处 + 机械统计 + 阻塞 O-1…O-7 |
| `docs/plan/deviations.md`（新） | 偏差 D-01…D-11 + 文字偏差 T-01…T-03 + 阻塞摘要 + 裁决出处 |
| `skyultra/README.md`（新） | 构建 / 运行 / `--mock-ready` / `--self-test` / Tester / 脚本与 `tools/` 用途、dist 清单（中文） |
| `docs/plan/round2/wpH-report.md` / `wpG-report.md` / `wpHG-report.md`（新） | 报告 |

未动：`src/*.rt` 除 `driver_pkg.rt` 那一常量外任何内容、`winbridge/*.rs`、`tester/*.rs`、`tester/build.sh`、`scripts/*.ps1`、`docs/spec`、`docs/plan/round1`、已有 Round 2 报告。

## 跑了什么、结果

| 命令 | 结果 |
|---|---|
| `sha256sum probes/vhid/dl/Interception.zip` | `ad038963d6413055765128b0b931f6e765147c9916dba79e65d872b261f9af10`（380 KB） |
| `python -I tools/check_driver_pkg.py --rt src/driver_pkg.rt --zip ../probes/vhid/dl/Interception.zip --src-dir src` | exit 0 `OK pinned=AD03…F9AF10 zip=AD03…F9AF10` |
| 守卫负向夹具（临时目录，已删：全 0 占位 / 错哈希 / 缺 zip） | 均 exit 1 并给出对应 FAIL 信息 |
| `cd skyultra && ./build.sh`（增量） | exit 0；`verify_dist: OK (18 checks)` |
| `./build.sh clean`（干净全量，Tester 重建；rustc 13 warnings 0 error） | exit 0；同 18 项 OK；`src/tester/tmp` 不残留 |
| `./build.sh` 再跑（幂等） | 三步 `up to date`；18 项 OK |
| `./dist/SkyUltra.exe --self-test` | exit 0，`PASS 128/128`（`driver_pkg 6/6`） |
| `./dist/SkyUltraTester.exe --self-test` | exit 0，41 行 CHECK 全 PASS / 0 FAIL |
| `--mock-ready` 实测（`SKYULTRA_PANEL_NOACTIVATE=1 SKYULTRA_REG_KEY='Software\SkyproWpH'`） | 第一实例 PID 2684：bridge 136×39 / panel 372×359；第二实例 exit 0（互斥日志）；`tray-left` → panel visible 372×430；`esc` → `panel: hidden reason=esc`；日志含 `mock_ready=1`；测试注册表键无写入 |
| `SKYULTRA_MENU_PROBE_FILE`(内容 `3`) + `tray-right` | 优雅退出链日志完整（`quit requested → … → wb_shutdown: done → skyultra: exit`），`pids=` 空、无残留进程 |
| `Get-AuthenticodeSignature`（zip 内 dll / installer） | 两者 **NotSigned** → 阻塞缺陷 O-1（见下） |
| 环境只读核对 | `keyboard`/`mouse` Running（Interception 已装）；`%ProgramFiles%\Skypro`、`%ProgramData%\Skypro` 不存在；`HKCU\Software\Skypro` 有 5 个 UUID/管道值 |

`dist/` 最终清单：

```
SkyUltra.exe              1.1 MB   b6366593d19c0d055555f4f03962e4a780f8608b7de351878083c6ac7eb7cc63
winbridge.dll             511 KB   598317604096dcb3bd87376d8fa0e998814142e1fcf2f1d225d742b430ceb82c
SkyUltraTester.exe        513.5 KB c31b782e76d14eebf59cc987d2d968c825ac7ec686c367c9fba1dcfac55fac9f
SkyUltraTester.pdb        1.6 MB   （调试符号）
scripts/install_vhid.ps1  10.1 KB
scripts/uninstall_vhid.ps1 6.1 KB
driver/Interception.zip   380 KB   ad038963…f9af10（== 钉扎）
driver/package.json       238 B    {"file":"Interception.zip","sha256":"AD03…","version":"v1.0.1","downloadUrl":"…v1.0.1/Interception.zip"}
```

## 验收状态（A1–A63）

63 条机械统计：✅ 已验通过 1（A5）；🟢 已实现-待验 26；🟡 部分实现/未通过 11（A1 A4 A6 A17 A23 A34 A35 A45 A49 A61 A62）；❓ 未验证（有实现）8（A36–A40 A43 A44 A48）；⚪ 未实现 14（A20 A21 A28 A30–A33 A53–A59）；⛔ N/A·偏差 3（A26 A29 A63）。逐条证据见 `docs/plan/acceptance-status.md`。

## 没验证的 / 交给 lead 的

- **O-1（阻塞 A17，WP-D 的 `scripts/install_vhid.ps1`）**：脚本 `Assert-ValidSignature` 要求 `interception.dll` 签名 Valid，但官方 v1.0.1 的 `x64\interception.dll` 与 `install-interception.exe` 实测 NotSigned（包内无 `.sys`）→ `verify-binaries` 必抛错，一键安装不可能成功。我未改（非本线程文件）。建议：只对存在的 `interception.sys` 校验签名（本机已装 `.sys` 签名 Valid），或改为记录签名状态并依赖 zip 哈希钉扎。
- **O-2 接线缺口（`app.rt` / `ui.rs`，非本线程文件）**：启动未 `wb_hooks_install` / `wb_relay_start`（仅 `--smoke-check` 装钩子）；`EV_TIMER_TICK` 空；`测试` 按钮不调 `tester_start`；`ToggleMirror`/`ToggleVhid` 被并成 `EV_PANEL_BTN_TEST`；首次运行不自动 `wb_panel_show`；`disclaimer_disabled` 硬编码 false；`MirrorEnabled`/`InputMode`/`AutoCheckUpdates` 只读不写。→ A1 A4 A15 A19 A20 A21 A23 A45 A62 卡在这。
- **O-3（WP-C / WP-E 未交付）**：管道 4 导出与镜像 2 导出仍桩 -1 → A9(status) A20 A21 A28 A30–A33 A53–A59 以及 A34/A35/A49 的产品级判定。
- **O-4/O-5/O-7（待裁定/待修）**：`APP_VERSION` 仍 `v0.1.0`（原版 `v0.0.7`）、`BACKEND_NAME="Mock"`、面板头占位 logo（D-11）；托盘 tooltip 仍 `Skypro`（T-01）；日志路径/首行与 G-32 不一致（D-09：`%LOCALAPPDATA%\Skypro\logs\skyultra.log`、无 UUID 目录/首行摘要）。
- **O-6 环境**：本机已装 Interception v1.0.1（`keyboard`/`mouse` Running），05 §0「测试前不要先装驱动」不成立；首次安装类条目（A17/A18/A60/A62 首次态）需干净环境。
- 本轮**没有**跑真实 UAC 安装/卸载、没有做真实合成输入、没有逐条执行 05 §8 走查；`--smoke-check` 未重跑；Tester 的 13 个编译 warning 未处理（WP-F 文件）。
