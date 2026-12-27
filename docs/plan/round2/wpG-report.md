# WP-G 报告（Round 3）— 文档 / 偏差 / 验收状态

线程：#26（R3 · WP-H 打包 + WP-G 文档/偏差/验收状态）。时间：2026-12-27 05:13–05:35（Asia/Shanghai）。
非 git 仓库；无分支 / commit / PR。

## 1. 产出文件

| 文件 | 内容 |
|---|---|
| `docs/plan/acceptance-status.md`（新） | A1–A63 逐项现状判定表（6 列：编号 / 验收项 / 判定 / 现状与依据 / 备注缺口），图例 6 档（✅ 已验通过 / 🟢 已实现-待验 / 🟡 部分实现·未通过 / ⚪ 未实现 / ❓ 未验证（有实现）/ ⛔ N/A·偏差）；每条给出代码位置（`skyultra/src/…` 行号）、Round 2 报告或探针出处（`probes/vhid/out/STATUS.md`、`skyultra/verify/*.png`）。含：本机环境对验收的影响、汇总统计（机械统计过）、可实机验证子集读法、已知阻塞 O-1…O-7 表、未做的验证。 |
| `docs/plan/deviations.md`（新） | 已知偏差 D-01…D-11（镜像降级 N/A、TCC 流程 N/A、`重启生效` N/A、更新器裁掉、驱动后端取舍、首装需重启、LL 钩子四类无等价、`screenshot wid` 部分 N/A、日志位置/权限/首行偏差、LaunchDaemon UUID N/A、版本号/AppIcon 待裁定），每条：原版行为 / Windows 做法 / 依据（gap §4、§6.3 Q1–Q4、G 编号）/ 受影响验收 / 现状；另附文字偏差 T-01…T-03、非偏差阻塞 O-1…O-7 摘要、裁决出处速查表。 |
| `skyultra/README.md`（新，中文） | 概述与三个产物；目录；构建环境与 `./build.sh` 六步说明；如何更新钉扎哈希；`dist/` 产物清单表（大小 + 说明）；主程序运行参数（`--self-test`、`--smoke-check`、`--mock-ready`、`--mock-lang`、`--reg-key` 与环境变量 `SKYULTRA_REG_KEY` / `SKYULTRA_PANEL_NOACTIVATE` / `SKYULTRA_MENU_PROBE_FILE`）；`SkyUltraTester.exe` 用法与参数；驱动脚本用途与参数（含 `driver_pkg.rt` 拼出的命令行、`package.json` 回退规则）；`tools/` 清单；已知偏差/现状链接。 |

## 2. 关键判定结论（写文档时核对源码得到的事实）

- **已验通过（本机实测）**：仅 A5（单实例，本轮与 WP-A/B 均实测）。
- **🟢 已实现-待验 26 条**、**🟡 部分实现 11 条**、**❓ 未验证（有实现）8 条**、**⚪ 未实现 14 条**、**⛔ N/A·偏差 3 条**（A26 / A29 / A63）——合计 63，已用脚本按状态列机械统计核对（63 行无缺号无重复：1 / 26 / 11 / 8 / 14 / 3）。
- **⚪ 未实现的 14 条**主要是 WP-C（控制管道 `wb_pipe_*` / `wb_cmd_*` 仍为桩 -1，`handle_cmd_request` 固定回 `{"ok":true,"ready":false}` → A53–A59）与 WP-E（`wb_mirror_set_excludes` / `wb_mirror_clear` 桩 -1、无 `mirror.rs` → A28、A30–A33），以及面板双开关未接线（A20、A21：`ui.rs:907-910` 把 `ToggleMirror` / `ToggleVhid` 与 `Test` 一起推 `EV_PANEL_BTN_TEST`，`app.rt` 只翻 `running_test` 标志）。
- **新发现的接线缺口（写进 acceptance-status O-2，不属 WP-G/H 文件所有权，未改）**：① `app.rt::run()` 正常启动只调 `wb_hooks_ready()` 不调 `wb_hooks_install()`（只有 `--smoke-check` 调），也没在运行路径调 `wb_relay_start()`；② `EV_TIMER_TICK` 是空分支（无定时刷新）；③ `EV_PANEL_BTN_TEST` 不调 `tester_start`（A45 / A23）；④ 首次运行不自动 `wb_panel_show`（A1：本轮全新测试键下 `tray-left` 才出现 372×430 免责声明视图）；⑤ `compute_menu_flags(..., disclaimer_disabled=false, ...)` 硬编码（A4）；⑥ `MirrorEnabled` / `InputMode` / `AutoCheckUpdates` 只读不写（A62）。
- **新发现的阻塞缺陷 O-1（A17）**：`scripts/install_vhid.ps1` 的 `Assert-ValidSignature` 要求 `interception.dll` Authenticode = Valid，而官方 v1.0.1 包内 `x64\interception.dll` 与 `install-interception.exe` 实测 **NotSigned**（`Get-AuthenticodeSignature` 本机复核；包内无 `.sys`，`.sys` 由 installer 装且本机已装 `.sys` 签名 Valid）。脚本必在 `verify-binaries` 抛错 → 一键安装无法成功。脚本属 WP-D，未改，交 lead。
- **偏差补充**：`APP_VERSION` 仍 `v0.1.0`（原版 `v0.0.7`）、`BACKEND_NAME="Mock"` 硬编码、面板头占位 logo（D-11 待裁定）；日志路径/首行与 G-32 不一致（D-09）；托盘 tooltip 仍为 `Skypro`（T-01）。
- **环境**：本机 Interception v1.0.1 已装（`keyboard`/`mouse` Running，thread #9 探针），05 §0「测试前不要先装驱动」不成立；首次安装类条目需干净环境（O-6）。

## 3. 验证

| # | 命令 / 步骤 | 结果 |
|---|---|---|
| 1 | 机械统计 `acceptance-status.md` A 行（Python 正则 `^\|\s*A(\d+)\s*\|…\|(判定)\|`） | `rows: 63 missing: [] dups: []`；分组：🟡 11（A1 A4 A6 A17 A23 A34 A35 A45 A49 A61 A62）、🟢 26（A2 A3 A7 A8 A9 A10 A11 A12 A13 A14 A15 A16 A18 A19 A22 A24 A25 A27 A41 A42 A46 A47 A50 A51 A52 A60）、✅ 1（A5）、⚪ 14（A20 A21 A28 A30 A31 A32 A33 A53 A54 A55 A56 A57 A58 A59）、⛔ 3（A26 A29 A63）、❓ 8（A36 A37 A38 A39 A40 A43 A44 A48）。汇总表数字已按此更正（初稿 🟢 写成 25、❓ 写成 9，已改） |
| 2 | 文档内文件/行号引用抽查 | `app.rt` 行号（`publish`/`load_prefs`/`handle_driver_result`/`handle_language`/`handle_event`）与当前源码核对；`winbridge/lib.rs:580-618` 桩、`ui.rs:907-910` 开关合并、`core.rt:433-491`、`panel.rs` `hit_test`、`tester/guard.rs` 等均以 grep/sed 实读确认 |
| 3 | 事实核对（只读） | `probes/vhid/out/STATUS.md`（A34/A35 探针级；本机 Interception 已装）；`winbridge/log.rs`（日志路径）；`bridge.rt`（`tester_start` 无调用点）；`Get-AuthenticodeSignature`（O-1）；`Get-Service keyboard/mouse`（Running）；`HKCU\Software\Skypro` 值列表 |
| 4 | 构建相关（同 `wpH-report.md` §2） | `./build.sh` / `./build.sh clean` 均 exit 0，`verify_dist: OK (18 checks)`；`SkyUltra.exe --self-test` PASS 128/128；`SkyUltraTester.exe --self-test` 41 PASS / 0 FAIL |

未做的验证：未逐条执行 05 §8 的验收走查（本表是现状判定 + 出处）；未逐字核对文案与 `docs/spec/02`；未跑真实 UAC 安装/卸载；未做任何真实合成输入。文档内涉及 Round 2 报告的结论均转引自 `docs/plan/round2/wp{A,B,D,F}-report.md` 与 `probes/vhid/out/STATUS.md`，本轮未重做其探针实验（`--mock-ready` 启动/互斥/退出链除外，本轮已实测）。
