# R1 独立评审（Delta · Claude 代班）

- 审计对象：`docs/spec/05-acceptance-checklist.md`、`docs/plan/gap-remediation.md`（下称 **gap**）、`docs/plan/architecture.md`（下称 **arch**）、`skyultra/src/**`（当前代码）
- 方法：只读对照文档表 + 源码行号；所有引用 `file:line`（简写：`gap:N` = gap-remediation.md 行号，`arch:N` = architecture.md 行号，`lib.rs`/`ui.rs`/`panel.rs`/`ffi.rs`/`state.rs` 均为 `skyultra/src/winbridge/` 下，`*.rt` 均为 `skyultra/src/`）。
- A 编号定位：05 中 A1–A5 在 L15–52，A6–A12 在 L54–111，A13–A27 在 L112–246，A28–A33 在 L252–295，A34–A44 在 L301–379，A45–A52 在 L385–440，A53–A59 在 L444–486，A60–A61 在 L490–508，A63 在 L512–520，§7 在 L524–540。

---

## 1. A1–A63 的工作包承接

承接判据：gap:267–276 的 WP 表「对应 G」列 + arch:334–343 WP 内容。总览：

| A 项 | G | WP |
|---|---|---|
| A1 A2 A3 A4 | G-01 G-02（gap:104–105；分组 gap:86 写 A1–A4） | WP-A + WP-B |
| A5 | G-43（已✅） | **无**（仅 G-17 的 `wb_restart_self` 释放互斥量随 WP-B） |
| A6–A9 | G-03；A6 A13 另见 G-39 | WP-B；G-39 同见 WP-H |
| A10 A12 | G-05 G-06 | WP-B |
| A11 | G-04 | WP-B |
| A13 | G-07（行 1 build）、G-39 | WP-A/WP-D（行 1 无主，见下）/WP-B/WP-H |
| A14 A15 | G-07（行 2）**+** G-09（N/A） | WP-A/WP-D + WP-G |
| A16 | G-08 | WP-D |
| A17 A18 | G-10 G-11 G-12 | WP-D |
| **A19 A20 A21** | **G-14** | **无** |
| A22 | G-15 | WP-A/WP-B |
| A23–A25 | G-16 | WP-B |
| A26 | G-17 **+** G-09（N/A） | WP-B + WP-G |
| **A27** | **G-13** | WP-A（只 ①③）；**DLL 侧 ②④ 无主** |
| A28–A32 | G-18 G-20 G-21 | WP-E |
| A33 | G-19 | WP-E |
| A34 A35 A49 | G-22 | WP-D（管道侧见下）/WP-C/WP-F |
| A36 A43 A44 | G-23；A43 另见 G-28 | WP-D/WP-F |
| A37 A38 | G-24 | WP-D/WP-F |
| A39 A40 | G-25 | WP-D/WP-F |
| A41 | G-26 | WP-D/WP-B（重启路径见 gap:120） |
| A42 | G-27 | WP-D |
| A45–A52 | G-34~G-37 | WP-F |
| A53–A59 | G-31 | WP-C/WP-F |
| A60 A61 | G-32 | WP-A/WP-C/WP-F |
| A62 | G-33 | WP-A |
| A63 | G-38（**仅当不裁**） | WP-I（条件）；裁掉侧 WP-G |

### 1.1 明确没有工作包承接（给 A 编号）

1. **A19、A20、A21（G-14，P1）——三行全部无主。**
   - G-14 在 gap:117 定义：`texts.rt` 换回 02 F6 逐字；`WbState` 加 `mirror_sub_state`；`panel.rs` 画 Toggle 开关；`IOHID` 徽标随 `vhid_on` 亮灭；非 ready 置灰；行 1 n 取 `mirror_windows`。
   - 两张 WP 表全部「对应 G」列都没有 G-14：gap:267–276（WP-A 为 G-01/02、G-13、G-15、G-23、G-24、G-32、G-33、G-44；WP-B 为 G-01/02、G-03~06、G-15~17、G-39；WP-E 为 G-18~21），arch:334–343 也没有一行提到面板 Toggle 开关 / `IOHID` 徽标 / `mirror_sub_state`。
   - arch 自己在 §7.2 承认这两项未实现（arch:404「就绪视图两个开关…画了但不可点」、arch:405「面板内开关…只能经托盘菜单」），但没派给任何 WP。
   - 05 中 A19–A21 位于 L177–195（按钮/开关/徽标区段）。

2. **A27（P0，G-13）——只承接 ①③，DLL 侧 ②④ 无主。**
   - G-13（gap:116）四件事：① `texts.rt` 全量文案表 → WP-A（gap:268、arch:335）；② **DLL 禁硬编码可见文字**（清查 `panel.rs`/`ui.rs`/`icon.rs`/`log.rs`）；③ `NUM_SLOTS`→~96 → WP-0（gap:267；arch:149 归 WP-0）；④ **`WM_SETTINGCHANGE` → `EV_SYS_LANG_CHANGED`**。
   - ② 与 ④ 落在 Rust DLL 文件，而按 gap:295 / arch:360 这些文件只归 WP-B；但 WP-B 的 G 列无 G-13、内容也不提语言变化（gap:269、arch:336）。WP-A 是 Rattle `.rt` 侧且 arch:335 明言「其它 WP 不改 `app.rt`」。
   - arch:419 自己把「系统语言变化跟随（`WM_SETTINGCHANGE`）」列为未实现（G-13，F12）。→ A27 的 P0 只被部分承接。

3. **A63（G-38）——无确定承接者。** WP-I「仅当不裁掉时」（gap:276、arch:343）；gap:304 的结论是「建议裁掉」。若裁掉：执行动作（从菜单/文本/文档删更新器，gap:141 的「一并隐藏」）和 05 §7#13（05:524–540）要求的「写明并获得用户确认」没有 WP 负责与。

4. **A14–A15 的 G-07 行 1（`wb_os_build()` / `RtlGetVersion`，DLL 侧）无主（影响 A13）。**
   - G-07（gap:110）：行 1 `capture_ok = build>=19041`，DLL 新 `wb_os_build()` 用 `RtlGetVersion`；行 2 `wb_hooks_reinstall()`；行 3 见 G-08。
   - gap WP-D 只接「G-07（行 2 重装）」（gap:271）；WP-A 的 G 列无 G-07；arch WP-A/WP-B/WP-D（arch:335–338）内容均无 `wb_os_build` / `RtlGetVersion`；`ffi.rs` 的 extern 清单（ffi.rs:206–296）也无 `RtlGetVersion`/`ProcessPrng`。行 1 无人写。

5. **A5（G-43）优先级「—」，无 WP。** 互斥量已实现（lib.rs:36–49）；「`wb_restart_self` 需先释放互斥量」随 G-17→WP-B（gap:120、269）。现状成立，属可接受的无主，但回归无人盯。

### 1.2 相邻非 A 差距的无主项（供参考）

- **G-41（04 §5#27，P2）无 WP**：gap:144 要求 `ui.rs` 处理 `WM_QUERYENDSESSION`/`WM_ENDSESSION` → `Reset` 兜底 + 推 `EV_QUIT`；`SetConsoleCtrlHandler` 仅 `--smoke-check`。无任何 WP 的 G 列或内容提到它；`--smoke-check` 也无主（WP-A 只做 `--self-test`，gap:268、arch:335）。
- **G-44（P1）Rust 侧**：`cargo test`/`rustc --test` 覆盖 `winbridge` 纯函数（gap:147）无 WP 承接（WP-A 只承接 `--self-test`）。
- **G-22 的 `synth_click`（管道侧）**：WP-D 标「G-22（管道侧由 C）」（gap:271），但 WP-C 的 G 列只写 G-31、G-32（gap:270），内容未列 `synth_click`（G-22 定义在 gap:125）。弱承接。
- G-09、G-42 属 N/A，按设计仅由 WP-G 做 §4 登记（gap:274）——不算漏，但 WP-G 的 G 列写「G-18、G-38 等」（gap:274），范围不含 G-09/G-42/G-41，口径含糊。

### 1.3 A 项双映射（P1 与 N/A 并存）

- **A14、A15**：G-07（P1，gap:110，要求行 1/行 2 真正实现）与 G-09（gap:112「N/A」）+ gap:187「A14 判 N/A（改为 G-07 行 1 等价流程）；A15 改由 G-07 行 2 满足」——同一项同时被标 N/A 和 P1 必做。
- **A26**：G-09（gap:112「`重启生效` 条件等价为…正常环境永不出现（文档登记 N/A）」；gap:188「`重启生效` 按钮（A26）N/A（登记）」）与 G-17（gap:120「`重启 Skypro` 菜单项仍做」）。05 A26（05:225–230）的通过标准仍写「条件出现时显示 重启生效」。

---

## 2. arch §7 抽查（对照当前代码）

抽查覆盖 §7.1 全部 20 行 + §7.2 的 21 行关键项 + §7.3 的 3 行。结论：**§7 的「已实现/未实现」判定全部为真**；仅发现少量行号偏移与计数漂移（见 2.4）。

### 2.1 §7.1「已实现」（arch:375–396）——抽查 14 行，均为真

| # | arch 行 | 声称 | 代码证据 | 判 |
|---|---|---|---|---|
| 1 | 377 | 单实例互斥量 | lib.rs:36–49：`CreateMutexW`（L36 `Local\SkyproWindowsInstance`）、`ERROR_ALREADY_EXISTS`（L42）、返回 1（L46） | 真 |
| 2 | 378 | 托盘图标 / 三态计算 | ui.rs:81–142（`NIM_ADD` L123）、ui.rs:67–76；icon.rs:143–186 | 真（但三态目前只由 mock 驱动，arch:406 已列） |
| 3 | 379 | 左键托盘切换面板 | ui.rs:392–398、430–438、612–618；app.rt:89–90 `EV_TRAY_LEFT`→`panel_toggle` | 真 |
| 4 | 380 | 面板几何/锚定 | panel.rs:10–12（`PANEL_W 372`/`PANEL_H_READY 277`/`PANEL_H_GATE 359`）、panel.rs:67–99；ui.rs:180–229 | 真 |
| 5 | 381 | 三门槛视图 | panel.rs:144–290；texts.rt:49–92（行 1 L64–93 段：`窗口捕获接口`/`Capture API`） | 真 |
| 6 | 382 | 就绪视图解锁 | panel.rs:178–195、260–277；texts.rt:96–114 | 真 |
| 7 | 383 | 托盘右键菜单 | ui.rs:258–304（`CMD_MENU_TOGGLE`→`EV_MENU_TOGGLE_ALL` L299）；texts.rt:125–132 | 真 |
| 8 | 384 | `EV_MENU_TOGGLE_ALL` | app.rt:93–107；ui.rs:95–104（另见 7.3 的 95–99 偏移） | 真 |
| 9 | 385 | Esc 收起 | ui.rs:459–466（`WM_KEYDOWN`+`VK_ESCAPE`→hide） | 真 |
| 10 | 386 | 失活收起 | ui.rs:467–472（`WM_ACTIVATE`+`WA_INACTIVE`→hide） | 真 |
| 11 | 388 | `⋯` 溢出菜单 | ui.rs:306–366（`CMD_UNINSTALL`→`EV_OVERFLOW_UNINSTALL` L363）、485–489；app.rt:119–133 | 真 |
| 12 | 389 | 语言切换 | lib.rs:168–205（`wb_system_lang` L168–178、`wb_get/set_lang_setting` L181–205，注册表 `Software\Skypro`/`LanguageSetting`）；localization.rt:11–43；app.rt:37–48 | 真 |
| 13 | 393 | 退出链 | app.rt:134–142；lib.rs:71–87（`wb_shutdown` L71–85）；ui.rs:374–388 | 真 |
| 14 | 396 | 调试查询 | lib.rs:153–166（`wb_panel_visible`/`wb_tray_active`）、lib.rs:253–270（`wb_debug_panel_rect`，arch 写 252–270，偏移 1 行） | 真（行号 1 行偏移） |

未逐条列出的 §7.1 行（387 底栏 Test、390 打开日志目录、391 日志、392 定时器、394 参数解析、395 验证钩子）也读过对应代码：panel.rs:53–64 + ui.rs:473–484 + app.rt:115–118；lib.rs:207–223（`ShellExecuteW`）；log.rs + lib.rs:241–250；ui.rs:403–408（1200ms 推 `EV_TIMER_TICK`）+ app.rt:108–110；app.rt:15–29；ui.rs:172–178/249–256——全部为真。

### 2.2 §7.2「未实现」（arch:402–424）——抽查 15 行，均为真

| arch 行 | 声称 | 代码证据 | 判 |
|---|---|---|---|
| 403 | 三门槛真实探测是假数据，`EV_TIMER_TICK` 空 | state.rt:35–41 默认 `vhid_ok=false` 等、state.rt:52 `capture_ok && hooks_ok && vhid_ok`、state.rt:57–62 `apply_mock_ready` 硬置 true/3/2/12；app.rt:108–110 tick 体为空（注释 `Readiness probes arrive with the CoreEngine slice`） | 真 |
| 404 | 门槛行按钮画了不可点 | panel.rs:53–64 `hit_test` 只返回底栏 `Hit::Test`/`Hit::More`（panel.rs:46–51） | 真 |
| 405 | 面板内无 Toggle 开关 | ui.rs:93–107 只有「全部开启/暂停」；app.rt:98–106 同时翻 `mirror_on`/`vhid_on` | 真 |
| 408 | 图标锚定只用 `GetCursorPos` | ui.rs:191 | 真 |
| 411 | 卸载只写日志 | ui.rs:363 推 `EV_OVERFLOW_UNINSTALL`；app.rt:132–133 只 log `driver flow not implemented in this slice` | 真 |
| 412 | 无 `scripts/`、`driver.rs` | `skyultra/src/winbridge/` 仅 ffi/gfx/icon/lib/log/panel/state/ui.rs（9 个文件）；无 `skyultra/scripts/`；ffi.rs:206–296 无 `ShellExecuteExW` | 真 |
| 413 | 无 `pipe.rs`/`cmd.rt`/`json.rt` | main.rt:3–8 只有 6 个 `mod`（app/bridge/events/localization/state/texts）；winbridge 目录无 pipe.rs；ffi.rs 无 `CreateNamedPipeW` | 真 |
| 414 | 无钩子 | winbridge 无 hooks.rs；ffi.rs 无 `SetWindowsHookExW` | 真 |
| 415 | 后端仍 `Mock` | texts.rt:46 `BACKEND_NAME="Mock"` | 真 |
| 416 | 无镜像实现 | winbridge 无 mirror.rs；ffi.rs 无 `EnumWindows`/`GetWindowDisplayAffinity`；state.rt:35–41 `mirror_windows=0`、57–62 mock 置 2（假数） | 真 |
| 417 | Tester 只翻布尔 | app.rt:115–118 `EV_PANEL_BTN_TEST` 只翻 `running_test` 并改文本；无 `skyultra/src/tester/` | 真 |
| 418–419 | 偏好只有 `LanguageSetting`；无 `WM_SETTINGCHANGE` | lib.rs:181–205（只 `LanguageSetting`）；ui.rs 无 `WM_SETTINGCHANGE`（ffi.rs 无该常量引用） | 真 |
| 421 | 无 `--self-test`/`--smoke-check` | app.rt:15–29 `parse_args` 只认 `--mock-ready`、`--mock-lang=`；app.rt 文件止于 L143，L134–142 直接 `EV_QUIT`→`bridge::shutdown` | 真 |
| 423 | 蓝底 S 图标 + `v0.1.0` | panel.rs:156、238；texts.rt:45 `APP_VERSION="v0.1.0"` | 真 |
| 424 | 无周期性探测/force-lock/`core.rt` | app.rt:108–110 空 tick；无 core.rt | 真 |

### 2.3 §7.3（arch:428–432）——全部为真

- arch:428 引用 `ui.rs:95-99` 与 §7.1 第 384 行的 `ui.rs:95-104` 不一致，实际 active 计算在 ui.rs:95–99、`EV_MENU_TOGGLE_ALL` 的推送延伸到 104——两处都对，只是区间口径不同。
- arch:430 `state.rs:11, 29` 是过期路径注释——已核 state.rs:11、29。
- arch:432 `app.rt` `:132-133` EV_OVERFLOW_UNINSTALL 紧邻 `:134-137` EV_QUIT——已核（L132–133、L134–137）。

### 2.4 计数/行号漂移（不影响判定）

- Rattle `.rt` 合计 576 行 vs arch 称 586。
- Rust 合计 2143 行 vs arch 称 2,142。
- `ui.rs` 652 行 vs gap §7.10（gap:321）称 608 行；`panel.rs` 290 行、`icon.rs` 187 行与 gap:321 一致。gap:321 自己也注明「未逐行核对」。

---

## 3. gap §6 与 arch §6.2 两张工作包表的矛盾

1. **共享契约文件的数量与清单不一致**
   - gap:293：**4 个**共享文件 `bridge.rt` / `state.rs` / `texts.rt` / `events.rt`，且「只由 WP-0 的同一人改，其它 WP 通过新增文件 + 追加行提交」。
   - arch:321–326 表 + arch:334「上表 **6 个**共享文件」+ arch:348「独占 6 个共享文件」：在 4 个之外还加了 `winbridge/lib.rs`（导出函数登记处）与 `main.rt`（`mod` 行）。
   - 可行做法也不一致：arch:325–326 说各 WP 自己在 `lib.rs`/`main.rt` 加 `mod` 行，即「多人改这两个文件」；gap:293 的独占规则不覆盖这两文件，但 arch:315 原则「共享契约文件由 WP-0 独占」又与 arch:325–326 自相矛盾。
2. **`texts.rt` 归属冲突**：gap:293 归 WP-0 独占；arch:324「文案内容本身可由 WP-A 填」+ arch:335 WP-A「`src/texts.rt` 的文案填充」；gap:268 WP-A 也写「`texts.rt` 全量文案表」。同一文件 WP-0（gap）与 WP-A（arch）双主。
3. **`state.rt` 归属缺失/冲突**：arch:335 WP-A 明确扩 `src/state.rt`；gap 的 WP-A 内容（gap:268）不列 `state.rt`，gap:293 的独占表里也只有 `state.rs`（Rust），没有放 Rattle `state.rt`——按 gap 表 `state.rt` 无主，按 arch 表归 WP-A。
4. **`driver_pkg.rt` 三主**：arch:335 WP-A 新增模块列表里含 `driver_pkg.rt`；arch:338 WP-D「Rattle `driver_pkg.rt`（与 WP-A 共写？——建议归 WP-D，WP-A 只定 `--self-test` 钩子）」（arch 自己带问号）；gap:271 WP-D 独占。连锁：gap:275 WP-H 依赖「WP-A `driver_pkg.rt` 常量名」、arch:335「`driver_pkg` 的 `INTERCEPTION_ZIP_SHA256` 实数由 WP-H 填」、arch:342 WP-H 依赖「WP-A `driver_pkg.rt` 常量名」——依赖指向 WP-A，但文件按 gap 归 WP-D。
5. **`mirror_policy.rt` 双主（arch 内部）**：arch:335 WP-A 新增模块含 `mirror_policy.rt`；arch:339 WP-E 又拥有 `src/mirror_policy.rt`。gap:272 只归 WP-E。arch 内部重复分配。
6. **`localization.rt` 在 gap 表缺失**：arch:335 WP-A 负责 `src/localization.rt`；gap:268 WP-A 内容未列。
7. **WP-C ↔ WP-E 循环依赖**：gap:270 WP-C 依赖「`inspect_windows` 依赖 WP-E 发现」；gap:272 WP-E 依赖「`inspect_windows` 经 WP-C」；arch:337/339 同文。互为前置，且 `inspect_windows` 本身在 WP-C 的 7 命令清单里。
8. **WP-B 文件范围不一致**：gap:269 WP-B 只列 `panel.rs`/`ui.rs`/`icon.rs`；arch:336 还含 `gfx.rs` + 新增 `clip.rs`/`dlg.rs` + `ffi.rs` 追加。gap 互斥清单（gap:295）写「`panel.rs`、`ui.rs` 只归 WP-B」缺 `icon.rs`/`gfx.rs`（arch:360 有）。arch 的 WP-B 内容也未列 G-16 `clip.rs` 的 G 号（gap:269 有 G-16）。
9. **`ffi.rs` 无人独占、四线并行追加**：arch:336–339 的 WP-B/C/D/E 全都写「`ffi.rs` 里只追加（新 Win32 声明）」，但 `ffi.rs` 不在 gap:293 的 4 文件独占表也不在 gap:295 的互斥提醒里；多人同时往 L206–296 的 extern 块追加即冲突。
10. **WP-H 依赖差异**：arch:342 加「WP-F 的 Tester 编译行」+「新增 `tools/pack_*`」；gap:275 写 `skyultra/build.sh`、`tools/`，无 WP-F 依赖。arch WP-H `build.sh` 改三产物，gap WP-H 同样，基本同。
11. **WP-G 范围/依赖差异**：arch:341 含 `docs/spec/02/05` + 可选 `skyultra/README.md`，依赖「裁决结论（G-38 更新器、G-18 镜像）」；gap:274 写「§4 的 N/A、文案偏差、05 的 PR17 现状列更新；README 平台说明」，依赖「裁决结论」。arch 多 `spec/02`、点明两个裁决项。
12. **WP-E 人数/优先级描述**：arch:339「1 人（P2，可后置）」；gap:272 无人数、只标「（P2）」，依赖栏「可在 C 传输层成型后开工（P2）」。
13. **WP-0 产出**：arch:328 要求 `wb_abi_version()` 落进 `lib.rs`；gap:267 WP-0 只冻结 `events.rt`/`state.rs` 新事件·槽位·`wb_set_flags`·`wb_*` 签名、`NUM_SLOTS`→96，不提 `wb_abi_version`。
14. **命名**：gap:267「WP-0 接口冻结」vs arch:334「WP-0 契约冻结」——仅叫法。
15. **WP-A 内容差异**：gap:268 WP-A 含 `core.rt`（门禁/快照/force-lock）、G-23/G-24 逻辑、G-32、G-33、G-44、G-01/02 状态机；arch:335 WP-A 列 `driver_pkg.rt`、`mirror_policy.rt`、`localization.rt`、`state.rt`、`texts.rt` 填充、`--self-test`，未列 G 号，未提 `core.rt` 的"force-lock"（只写 `core.rt`）。`--self-test` 入口：arch 写「`app.rt` 的参数分支由 WP-A 加，其它 WP 不改 `app.rt`」，gap:295 写「`app.rt` 是事件分发总入口 → 由 WP-A 负责人做路由壳」——一致。

（一致项：WP-D 实机验收需用户同意 + UAC + 重启（gap:271、289、arch:338、359）；WP-E P2 可后置；WP-I 仅当不裁；WP-F 依赖 WP-C 协议；WP-0 1 人立即。）

---

## 4. 决策表 Q1–Q4 的互相打架

决策表位置：gap:301–306（Q1 L301、Q2 L302、Q3 L303、Q4 L304、权限 L305、N/A L306）；06 §6 问题在 06:150–171。

1. **Q1（镜像）：「选项 A/D」混写 + 与验收/工作包冲突。**
   - gap:301 写「选项 **A/D**：如实降级…」——06 Q1 的 A、D 是互斥选项（A=采用降级方案，D=先保留不定），不能并列选。
   - gap:121 G-18「不做选项 B 与 C」、`mirror_windows` 恒 0、帧 N/A；但 05 A28–A32（05:252–295）仍以镜像窗像素/跟随作为通过条件，G-20（gap:123）把 A30–A32 判据降为「受保护计数/清理」可验证——**验收文档仍是原判据，与决策不一致**（缺口靠 WP-G 事后登记）。
   - **优先级自相矛盾**：WP-E 标 P2/可后置（gap:272、arch:339），但 WP-E 承接的 G-21（A32）是 **P1**（gap:124），G-19（A33）是 P1（gap:122）。P1 项挂在 P2 可后置的 WP 上。
2. **Q2（驱动）：「VHF 不做」vs「WP-D 交付 VHF 后端」。**
   - gap:302：「先 Interception + Mock 并行；**VHF 脚手架保留作后备（需 EV/WHQL，不做）**」；gap:271 WP-D 内容却是「Interception + **VHF** + Mock 后端」交付物。
   - G-22 的 R1 兜底（gap:125）写「改走「`dwExtraInfo` 标记 + Tester 识别」**或 VHF 路线**」——VHF 已宣布不做，兜底只剩一半。
   - R1 在 gap:314/294 仍是「未验证」，而 WP-D 定「立即」且是关键路径、A34/A35/A49 判据（LLMHF_INJECTED）依赖 R1 结论；gap:302 自己写「R1 实机验证后再定」——**决策等到验证后定，工作包却已立即开工**。
   - **权限表述打架**：gap:305「用户已把本机权限执行授权给助手；**不由本方案再询问**」vs gap:271「实机验收依赖**用户同意**装 Interception + UAC + 重启」、gap:289「[需用户同意] 装 Interception + UAC + 重启」、arch:338、06 Q2 选项 A「需要用户同意装它」。一边说已授权不询问，一边把「用户同意」列为前置。
3. **Q3（门槛）：与 05 现状、G-09、§4 语义偏差打架。**
   - gap:303「选项 C：逐字复刻 macOS 三项名称与文案，Windows 条件替代」vs 05 A13（05:112–122）「**Windows 等价命名待定**，见 06 §2」——验收文档仍标未定，决定却已选 C（需 WP-G 改 05）。
   - G-09（gap:112、188）把 A14/A15 判 N/A、`重启生效`（A26）N/A，但 G-07（gap:110）以 P1 承接 A13–A15 的行 1/行 2 实现；05 A26（05:225–230）仍要求「重启生效」按钮——**N/A 登记与 G-07/G-17 的 P1 实现双重口径**。
   - Q3 的「逐字复刻 macOS 文案」与 gap:197「语义偏差（必须登记）：『零 Hook』『原生内核硬件事件』『离线内置驱动』…文案按 02 逐字保留**或登记改写**」矛盾：逐字照抄则在 Windows 上事实错误（Interception 是过滤驱动不是新 HID 设备，06 §2.4）。gap:197 两边都留，未定谁优先。
   - Q3 C 的「Windows 条件替代」行 1（build 判定）又依赖 G-07 行 1 的 `wb_os_build()`——而该项无 WP 承接（§1.1-4）。
4. **Q4（更新器）：「建议裁掉」vs 表里仍保留 WP-I、菜单项、阻塞 WP-G、需用户确认。**
   - gap:304「建议裁掉」；但 WP-I 仍列在两张表（gap:276、arch:343，条件开工）。
   - 06 Q4 只有 A（全移植）/ B（标注「Windows 版不含」）两个选项（06:150–171）；gap:304 的「建议裁掉」不在其中，等于自造第三选项，需回写 06。
   - 05 §7#13（05:524–540）要求「若裁掉，应在规格里写明…并获得用户确认」——这是**需要用户拍板的事项**，不是 lead/工作包可自行决定的；WP-G 却定「立即」且依赖「裁决结论」（gap:274、arch:341），裁决未出即被阻塞。
   - **裁掉 Q4 与 Q3/菜单文案打架**：G-04（gap:107）要求 `wb_set_menu_flags`/菜单项文案，G-16（gap:119）列 `检查更新…`/`自动检查更新`（texts.rt:125–132 的托盘菜单/溢出菜单）；A11（05 L54–111 区间）验收 02 F3 菜单项。gap:141 说裁掉时「菜单相关项（检查更新/自动检查更新/发现新版本/下载卡）一并隐藏」——那么 A11 的通过标准（05 的 PR17 现状列）也必须同时改写，目前 05 未改。
   - G-16（gap:119）的菜单清单也含「检查更新…」，与 gap:141 「一并隐藏」需要 WP-B 的条件分支，但 WP-B 内容（gap:269、arch:336）未提。

---

## 5. 最容易返工 / 最晚暴露的 3 件事（按风险排序）

### R-1（最高）WP-D 实机驱动链路：未经证实的 R1 + 缺失哈希 + 决策悬空

- 证据：R1「INJECTED 未验证」gap:314、关键路径 gap:294、arch:359；`INTERCEPTION_ZIP_SHA256` 具体值未取得（gap:313、293 ②；G-10 P0 gap:113）；wp 优先级：WP-D「立即」+ 2 人关键路径（gap:271）。
- 为什么最晚暴露：只有到实机安装 Interception（需 UAC + 重启）并跑 Tester 的 `synth_click` 判据（A34/A35/A49，gap:125）才能知道判据是否成立；Mock 后端与 `--self-test` 全绿也不能证明。若 R1 不成立，G-22 判据、G-36 的 `classifier`（A50）、G-28 实机（A43）全要改路线，WP-D 的 `relay.rs`/`vhid.rs` 交付物与 Tester 侧判据一起返工。
- 影响面：A17/A18/A34/A35/A37/A38/A41/A43/A44 共 9 项实机验收（gap:289）。

### R-2 决策表 Q1–Q4 未闭环、互相打架，多条「立即」线按未定结论开工

- 证据：§4 全部条目。具体返工触发点：
  - Q2「VHF 不做」vs WP-D 交付 VHF（gap:302 vs 271）→ 若按 WP-D 做了一半再裁，或按决策不做而 Tester 需要，返工 `vhid.rs`/脚本；
  - Q4「裁掉」→ WP-B 要删菜单项（G-04/G-16，gap:107/119），若用户不裁（05 §7#13 需确认）又得加回并做 WP-I；WP-G「立即」被堵在裁决上（gap:274）；
  - Q3 C「逐字复刻」vs 05 A13「待定」+ gap:197 语义偏差 → WP-A 的 `texts.rt` 全量文案表（gap:268，立即）按哪种口径写？改口径=整张文案表返工；
  - Q1 A/D 混写 + P1（G-19/G-21）挂在 P2 可后置的 WP-E 上（gap:272 vs 122/124）→ A33/A32 在最后才做，验收前才发现没排期。
- 这是「决定本身的返工」：不是代码写错，而是口径一变所有下游 WP 的产出作废。应先把 Q1–Q4（尤其 Q4 用户确认、Q2 用户同意）拍死再让 WP-B/E/G/H/I 动工。

### R-3 WP-0 契约冻结的归属冲突 + G-14 三行无主

- 证据：§3 第 1–9 条（4 vs 6 个共享文件；`texts.rt`/`state.rt`/`driver_pkg.rt`/`mirror_policy.rt` 多主；`ffi.rs` 四线并行追加；WP-C↔WP-E 循环依赖；gap:275 依赖指向 WP-A 的 `driver_pkg.rt` 却归 WP-D）+ §1.1-1（G-14=A19/A20/A21 无人承接）。
- 为什么最晚暴露：WP-0 半天、各 WP 立即并行开工（gap:267–276「立即」），文件所有权冲突和 `NUM_SLOTS` 槽号/事件号未冻结会在合并时集中爆发；G-14 无人承接意味着 A19–A21 直到验收清单逐条走查才被发现根本没人画 Toggle 开关 / `IOHID` 徽标 / 补 `mirror_sub_state`（arch:404–405 只承认未实现，没派活）。同理 A27 的 ②④、G-07 行 1 的 `wb_os_build`、G-41 的 `WM_QUERYENDSESSION` 也是同类「漏派」——晚暴露、且 WP-B/WP-D 已经封版后再补。

### 次级（不排前 3，但应登记）

- `Shell_NotifyIconGetRect` 未验证（gap:315）、临时 LL 钩子副作用未验证（gap:316）、`wb_restart_self` 互斥量交接未实机验证（gap:317）——都在 WP-B/WP-D 的「立即」路径上。
- 数字漂移（§2.4）：`ui.rs` 652 vs gap:321 写 608、Rattle 576 vs 586 等——说明文档的行数/引用基于旧快照，后续引用需复核。
- §7 抽查本身没有发现「说已实现其实没有」或「说未实现其实有」的错误（§2 全为真），说明 arch §7 现状描述可信；风险集中在「现状之后的派活与决策」而非现状盘点。
