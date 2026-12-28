# R13a · UX 方案：交互深度审计 + 一键入口 + 首次使用路径

> 状态：方案（只读调研，未改代码）。日期：2026-12-28。
> 目标：在**性能、逻辑、整体功能不变**的前提下优化 UI / 交互 / 使用路径，交互不要太深。
> 依据：`README.md`（f9c481b 版）、`docs/plan/acceptance-status.md`、`docs/spec/02-features.md`（F1–F16）、`docs/spec/03-control-api.md`、`skyultra/src/*.rt` 与 `skyultra/src/winbridge/*.rs` 实际代码。
> 实施约束：不得破坏 `tools/control_pipe_test.py` 的 46 项回归；不得触碰 R11 性能路径（swallow 门控 0.2 µs、`relay::update_swallow` / condvar 事件驱动）；能对齐原版 F1–F16 的文案与结构尽量 1:1，偏离项单独标注。

---

## 0. 现状关键事实（调研结论，先读这个）

写方案前核实过的、直接影响设计的事实：

1. **双开关默认全开**：`app.rt::load_prefs` 中 `MirrorEnabled` 缺省 1、`InputMode` 缺省 `vhid`（`snap.vhid_on` 随之为 true）。也就是说**门槛一旦就绪，两个开关已经是开着的，用户不需要再点任何开关**。首次使用的真实摩擦全部集中在「装驱动 + 重启」上，不在面板开关上。
2. **开关反馈已是即时的**：面板点开关 → `handle_toggle_vhid` / `handle_toggle_mirror`（`app.rt:452/466` 起）→ `persist_vhid_mode` → `publish` → `wb_set_flags`（`winbridge/lib.rs:301`）→ **同一调用栈内** `relay::update_swallow()`（R11 事件驱动，0.2 µs 生效）+ `ui::notify_refresh()` → 面板重绘 / 托盘三态刷新。不存在「等 1.2 s tick 才反映」的问题；1.2 s `TIMER_MS`（`winbridge/ui.rs:26`）只负责门槛自动解锁与计数刷新（A19）。
3. **一键入口的原料已齐**：控制管道 7 命令（`cmd.rt::dispatch_cmd`，`cmd.rt:433`）、管道名在 `HKCU\Software\SkyUltra\ControlPipePath`（`app.rt:855` 起写入，退出时 `cmd::clear_control_pipe_path` 清除）、环境变量 `SKYULTRA_CONTROL_PIPE` 可覆盖（`uuid.rt::resolve_pipe_name`）。**协议层不需要任何新命令**即可实现 CLI 一键开关。
4. **「复制控制管道」菜单项目前是空操作**：`app.rt:627` 的 `EV_OVERFLOW_COPY_PIPE` 分支只写一行日志，不复制、无 Toast。菜单项存在但点了没反应（`ui.rs:946` 构建菜单项、`ui.rs:985` 派发）。这是本次审计发现的**最实在的一个 UX 缺陷**。
5. **首启路径已自动化一半**：正常启动即 `hooks_install` + `relay_start`（`app.rt:821-828`，WP-I 修的 O-2①）；未接受免责声明时自动弹面板显示免责声明卡（`app.rt:846-849`）。首启后的手动步骤只剩：点「同意并继续」→（干净机器）点「一键安装」→ UAC → 重启。
6. **平台硬边界（不可压缩）**：驱动安装要 UAC（管理员）；首次装完要重启 Windows 才激活（D-06）；exe 未签名 SmartScreen 可能拦一次；DPI / 多屏问题已在 R6/R7 修掉（O-8/O-10/O-11），不再是卡点。
7. **控制 API 错误串是纯英文且写死**（`cmd.rt:47` `PREREQ_ERR = "prerequisites not ready (Capture API, Input Hooks, and Kernel Virtual HID required)"` 等），不随界面语言变化——与原版 macOS 行为一致（1:1），CLI 侧应做人类可读映射而不是改协议。

---

## 1. 交互深度审计

深度 = 从「下载 zip」到「可用」需要用户主动做的操作次数（系统弹窗单独标注）。

### 路径 A：首次安装（干净机器，未装过 Interception）

| # | 步骤 | 深度 | 卡点类型 | 现状出处 |
|---|---|---|---|---|
| 1 | 下载 zip → 解压 | 1 | 无 | README「最小用法」 |
| 2 | 双击 `SkyUltra.exe` | (1) | SmartScreen 可能拦一次（未签名） | README「用之前要知道的几件事」 |
| 3 | 免责声明卡自动弹出 → 点「同意并继续」 | 2 | 无（F1 一次性门，原版 1:1） | `app.rt:846-849` 自动弹 |
| 4 | 门槛页行3 → 点「一键安装」 | 3 | UAC 提权（硬边界） | `EV_GATE_ROW3_ACTION` → `request_driver` |
| 5 | 重启 Windows | (3+) | D-06 硬边界 | 安装成功 Toast「请重启 Windows 以激活驱动」 |
| 6 | 重启后自动运行（若未设自启则需再双击一次） | 4 | 可选优化点 | 见 §3 |
| 7 | 门槛三行自动变绿（1.2 s tick 内），**双开关默认已开** | 5（被动，0 次点击） | 无 | 事实 1、2 |

**结论**：干净机器上用户主动点击只有 3 次（解压后运行、同意、一键安装），其余是 UAC/重启硬边界。已经接近下限。

### 路径 B：已装过驱动 / 二手使用（最常见问题路径）

| # | 步骤 | 深度 | 备注 |
|---|---|---|---|
| 1 | 运行 `SkyUltra.exe` | 1 | |
| 2 | 点「同意并继续」 | 2 | 之后门槛多半已就绪 → 直接进面板，开关已开 |
| 3 | （可选）确认托盘图标变实心 | 被动 | 三态 tooltip 已区分（A6 ✅） |

**这是宣传钩子的主路径，实际 2 步到可用。** README 应把这一点说破（见 §3、§4 U-7）。

### 路径 C：日常开关（老用户）

- 托盘左键 → 面板 → 点第二行开关：2 次点击。
- **托盘右键 → 「全部开启保护 / 全部暂停保护」：1 次点击**（`EV_MENU_TOGGLE_ALL` → `handle_toggle_all`，`app.rt:475`；未就绪时自动打开面板引导，逻辑已 good）。
- 一行命令（本方案新增，见 §2）：0 次点击。

### 路径 D：验证/调试

- 面板底栏「测试」→ 拉起 `SkyUltraTester.exe`（`EV_PANEL_BTN_TEST` → `toggle_tester`，失败有本地化 Toast「启动测试窗口失败」）。2 步，合理。
- `python -I tools/control_pipe_test.py`：开发者路径，不变。

### 平台硬边界清单（不可动，动了就偏 1:1 或平台不允许）

| 边界 | 说明 | 处置 |
|---|---|---|
| UAC | 驱动安装/卸载必须管理员 | 保留；文案已提示 |
| 重启激活（D-06） | Interception 驱动加载模型 | 保留；可做「重启后自动就绪」的引导（§3） |
| SmartScreen | exe 未签名 | 文档说明；签名属发布策略不在本轮 |
| 无 TCC | F15 已 N/A（D-02） | 不动 |
| 免责声明一次性门（F1） | 原版行为 | 保留为主路径；`--auto` 为可选旁路（偏差候选） |

---

## 2. 一键入口（推荐方案：CLI 包装现有控制管道，协议零改动）

### 2.1 设计原则

- **复用现有 7 命令，不加第 8 条**。`mode` / `status` / `vhid_status` 已覆盖「开 / 关 / 查」三个诉求；加命令要动 `cmd.rt::dispatch_cmd` + `control_pipe_test.py` 断言面，收益不成比例。
- CLI 是一个**纯客户端包装脚本**（新增文件，不进 exe/dll），因此 46 项回归**天然不受影响**（回归测的是管道协议，脚本只是协议的另一个客户端）。
- 管道发现走既有约定：`HKCU\Software\SkyUltra\ControlPipePath`，环境变量 `SKYULTRA_CONTROL_PIPE` 优先（与 `uuid.rt::resolve_pipe_name`、`control_pipe_test.py::discover_pipe` 同一优先级）。

### 2.2 交付物：`skyultra/tools/skyultra.ps1`（新增，约 60 行）

```
skyultra.ps1 on        # {"cmd":"mode","mode":"vhid"}
skyultra.ps1 off       # {"cmd":"mode","mode":"off"}
skyultra.ps1 status    # {"cmd":"status"} 人类可读输出 + 原始 JSON
skyultra.ps1 mirror on|off|status
```

实现要点（全部用现成 API，与 README 里已有的 5 行 PowerShell 同构，只是封装 + 容错）：

1. 管道名：`$env:SKYULTRA_CONTROL_PIPE` → `(Get-ItemProperty HKCU:\Software\SkyUltra).ControlPipePath` → 都没有则报错退出。
2. `NamedPipeClientStream('.', <name去掉\\.\pipe\前缀>, 'InOut')`，`Connect(2000)`。
3. 写一行 JSON + 读一行响应（与 `control_pipe_test.py::exchange` 相同语义：单行 JSON、`\n` 结尾）。
4. 输出：成功打印响应；`status` 额外解析 `prerequisitesReady` / `mode` / `counts.vhidRelay` 做人话摘要。

### 2.3 错误语义（不改协议，脚本侧映射）

| 情况 | 管道返回 | CLI 行为 |
|---|---|---|
| 主程序未运行 | 注册表有陈旧路径但 Connect 超时（退出时 `clear_control_pipe_path` 会清值，但异常退出可能残留） | 明确报错「SkyUltra 未运行或管道未就绪（先运行 SkyUltra.exe）」+ 退出码 2。**不要**回退去读注册表以外的猜测。 |
| 后端门槛未就绪就发 `mode:vhid` / `mirror:true` | `{"ok":false,"error":"prerequisites not ready (Capture API, Input Hooks, and Kernel Virtual HID required)"}`（`cmd.rt:47`） | 原样透传 error 串 + 追加一行提示「三项门槛未就绪：看面板行1/2/3」+ 退出码 3。 |
| 非法参数 | `missing mode (off|vhid)` / `invalid mode (use off|vhid)` / `invalid enabled (expected boolean)` | 原样透传 + 退出码 3。 |
| 成功 | `{"ok":true,...}` | 打印 + 退出码 0。 |

**后端未就绪的语义说明**：`mode:off` 与 `mirror:false` 永远允许（`cmd.rt` 关分支不查门槛，与原版 §4.4「关闭永远允许」一致）；只有「开」会被门槛挡。CLI 不需要也不应该绕过这条——这是有意的安全语义。

### 2.4 写进 README 的「最小用法」改法（文案，实施时改）

```
1. 装 SkyUltra-vX.Y.Z-win64.zip 解压，运行 SkyUltra.exe（首启点一次「同意并继续」）。
2. 装内核驱动：⋯ → 一键安装内核驱动…（管理员；首次装完重启一次 Windows）。装过的机器跳过。
3. 之后随时一行命令开/关（PowerShell）：
   powershell -ExecutionPolicy Bypass -File tools\skyultra.ps1 on
   （或直接托盘右键 →「全部开启保护」；或直接跑 agent——双开关默认就是开的。）
```

### 2.5 回归保障

- `control_pipe_test.py` 46 项断言全部针对 `cmd.rt` 协议本身；本方案不改 `cmd.rt` / `pipe.rs` 一个字节 → 回归零风险。
- 验收动作：新增 `skyultra.ps1` 后手工跑 `on / off / status / 未启动时报错` 四例，把输出贴进 verify/。

---

## 3. 首次使用路径压缩（目标 ≤2 步到可用）

### 3.1 现状盘点

见 §1 路径 A/B。关键洞察（事实 1）：**同意免责声明之后，只要门槛就绪，什么都不用点**——双开关默认全开。所以「压缩路径」的真正对象不是面板，而是：

1. 干净机器的「装驱动 + 重启 + 重启后再找到程序」流程；
2. README 没有把「默认已开、2 步可用」说破，用户被引导去点开关，反而多了一步。

### 3.2 推荐方案（按侵入度排序）

**方案 ①（推荐，纯文档 + 极小代码）：把「默认已开」变成一等公民**

- README「最小用法」重写为 §2.4 的三步版，明确「重启回来即可用，无需再点开关」。
- 首启同意免责声明后（`handle_dlg_confirm`，`app.rt:532-538`），若 `snap.ready()` 已为真（驱动装过的机器），追加一条本地化 Toast：「已就绪 · 内核虚拟 HID 输入默认开启」。**改动点**：`app.rt::handle_dlg_confirm` 的 disclaimer 分支 + `texts.rt` 新增 1 个槽位（中英）。**风险低**：只在首启多一条 Toast，不动门槛/开关逻辑；不影响 128 自测（自测是纯逻辑断言，`self_test_all` 不经过该分支——实施时需 grep 确认无断言依赖）。
- 效果：二手/已装驱动机器 = 运行 → 同意 → 可用，**2 步**，且有明确反馈。

**方案 ②（可选，小代码）：门槛就绪后的「去用」引导**

- 门槛三行变绿时（`handle_timer_tick` 检测 `changed` 且 `snap.ready()` 由 false→true 的边沿），若面板正显示门槛页，Toast「门槛已就绪 · 开关默认开启，可直接使用」。**改动点**：`app.rt::handle_timer_tick`（在现有 `changed` 分支加边沿判断）。**风险低**；注意别在每次 tick 重复弹（用 before/after 边沿）。
- 这是 A19「自动解锁」的体验补全：现在解锁是无声的。

**方案 ③（偏差候选，需 lead 拍板）：`--auto` 启动模式**

- `SkyUltra.exe --auto`：跳过免责声明门（视同已同意但不写 `DisclaimerAcceptedVersion`，或写——二选一，建议**不写**，保持门的可重放性）+ 就绪即确保 vhid 开。适合 demo / CI / agent 场景，也给「装完驱动重启后想零交互」的用户一条路。
- **1:1 影响**：F1 说免责声明是一次性门，`--auto` 是新增旁路，原版无对应 → 记偏差候选（建议编号 D-12，等实施时 lead 确认）。
- **改动点**：`app.rt::parse_args`（加 flag）+ 主流程 `if !snap.disclaimer_accepted` 分支（`app.rt:846`）。**风险低**，纯启动路径。

**不推荐**：把「同意」也自动化（首启直接进面板、免责声明缩成 Toast + ⋯ 菜单可查）——破坏 F1 的仪式感且偏离 1:1 最多，收益只是省一次点击。

### 3.3 对照 F1–F7：哪些能动、哪些不能动

| 项 | 可动性 | 说明 |
|---|---|---|
| F1 免责声明卡内容与按钮 | **不能动**（文案 1:1） | 只能加 `--auto` 旁路（方案③，偏差候选） |
| F2 托盘三态 | 不能动形态 | 可加「就绪边沿 Toast」（方案②），不改图标 |
| F3 右键菜单 | **不能加项**（原版 3 项 + ⋯ 已有 8 项，够多） | 「全部开启保护」已是一键入口，不动 |
| F4 头部胶囊/副标题 | 不能动 | — |
| F5 三门槛 | 不能动结构 | 解锁反馈可加 Toast（方案②） |
| F6 双开关 | **不能动默认值语义**（默认全开已是原版行为：`sd_state.m:39-42` 默认均开） | 方案①只是把既有事实说出来 + 反馈 |
| F7 底栏 | 不能动 | 「复制控制管道」修复见 U-1 |

---

## 4. UI / 交互微优化清单

每项：改动点 → 落点（文件+函数）→ 预估风险 → 是否影响 128 自测 / R11 性能路径。

| # | 项 | 改动点 | 落点 | 风险 | 128自测/性能路径 |
|---|---|---|---|---|---|
| **U-1** | **「复制控制管道」空操作修复**（本轮最实在的缺陷） | 菜单项点击后把 `ControlPipePath` 写入剪贴板 + 成功 Toast | ① `winbridge/clip.rs` 已有私有 `clipboard_set_utf16`（copy_logs_tail 在用），在 `clip.rs` 加 `copy_pipe_path()`（读注册表 ControlPipePath → 写剪贴板 → `dlg_post_toast(0)`），`lib.rs` 加对应 `wb_copy_pipe_path` 导出；② `app.rt:627` `EV_OVERFLOW_COPY_PIPE` 分支改调它 | 低。新增导出照抄 `wb_copy_logs_tail`（`lib.rs:511`）模式；管道名 Rattle 侧本就有（`uuid::control_pipe_name()`），也可由 Rattle 传入避免 DLL 读注册表——二选一，建议 Rattle 传入（职责更清晰） | 不影响（不在 self_test / relay 路径） |
| **U-2** | 开关反馈即时性 | **现状已达标，无需改**：`publish → wb_set_flags → relay::update_swallow + notify_refresh` 同栈完成（事实 2）。可选加固：mirror 关闭后 `mirror_windows` 计数要等镜像 worker 下一 poll（≤250 ms）才归零显示——`handle_toggle_mirror` 已同步置 0（`app.rt:463`），面板立即正确。**结论：不动** | —（验证项：实施后点开关肉眼确认面板即变） | — | — |
| **U-3** | 错误提示可读化（CLI 侧） | `skyultra.ps1` 把 `PREREQ_ERR` 等英文串映射成人话 + 退出码（§2.3） | 新文件 `skyultra/tools/skyultra.ps1` | 无（纯新增） | 不影响 |
| **U-4** | 面板可读性微调 | 仅两处候选：① 门槛行副标题 `INK_SECONDARY` 对比度（`panel.rs` 颜色常量区）；② 统计行小字号（PR17 遗留 `帧数: …` 行）。**建议只做①**，且只调一个颜色常量 | `winbridge/panel.rs` 颜色常量 / `draw_footer_text` 附近 | 低-中：改了颜色要重截三张 verify 截图对比；**不改布局尺寸**（372×277/359/430 与 click_outside 单测硬编码这些 rect，动了尺寸要连带改 `ui.rs` click_outside_tests） | 不影响自测断言（断言不含像素色），影响截图比对基准 |
| **U-5** | 托盘三态反馈 | **现状已达标**：`publish` 先推文案再 `set_flags`，tooltip 与图标同帧更新（WP-I 已修 O-5，A6 ✅）。不加 PR17 的绿点（那是 PR17 差异，原版无 → 加了反而不 1:1） | —（验证项） | — | — |
| **U-6** | 中英语言一致性 | 控制 API 错误串保持英文（1:1，原版即英文）；**UI 内**新增文案（U-1 Toast、方案①② Toast）必须走 `texts.rt` 双语槽位 + `localization::s()`，禁止硬编码单语 | `texts.rt`（新槽位）+ 各 handler | 低。注意槽位编号顺延（现到 90+，`SLOT_MENU_LANG=106` 之后） | 不影响 |
| **U-7** | README「最小用法」重写 | 「默认已开、2 步可用、一行命令」三件事说破 + `skyultra.ps1` 用法 | `README.md`「搭配其他工具 → 最小用法」节 + 「控制管道示例」节 | 无（文档） | 不影响 |
| U-8 | Tester 启动按钮反馈 | 已有失败 Toast；成功路径无 Toast（窗口自己弹出来就是反馈）。**不动** | — | — | — |
| U-9 | 托盘右键菜单加「复制控制管道」 | ⋯ 菜单已有此项，右键菜单（3 项）保持原版精简。**不动** | — | — | — |

---

## 5. 排序（今晚实施依据）

### 今晚必须做（低风险、高感知、零回归风险）

1. **U-3 + §2**：新增 `skyultra/tools/skyultra.ps1`（on/off/status/mirror + 错误映射 + 退出码）。纯新增文件，46 项回归零风险。
2. **U-1**：修「复制控制管道」空操作（`app.rt:627` + clip 通道）。这是审计发现的唯一「点了没反应」的缺陷。
3. **U-7 + §3.2 方案①**：README 最小用法重写 + 同意后「已就绪」Toast（`handle_dlg_confirm` + texts 槽位）。把「2 步可用、默认已开」变成用户看得见的叙事。
4. **验收**：`./build.sh` → 128 自测 + 46 项 control_pipe 回归 + `skyultra.ps1` 手工四例，输出贴 `skyultra/verify/r13a_*`。

### 可做可不做

5. **§3.2 方案②**：门槛解锁边沿 Toast（`handle_timer_tick` 加边沿判断）。体验补全，但不做也不阻塞。
6. **U-4①**：门槛副标题对比度微调 + 重截图。纯视觉，需重截 verify 基准。

### 不做（记录理由）

7. **§3.2 方案③ `--auto`**：偏差候选 D-12，等 lead/用户拍板再实施（涉及 F1 1:1 裁量）。
8. **U-2 / U-5 / U-8 / U-9**：现状已达标或刻意保持 1:1，动了反而引入偏差。
9. 托盘图标加绿点、面板加「一键开始」大按钮：原版无对应物，交互深度已经够浅（右键菜单 1 击 / CLI 0 击），加按钮是加法不是减法。

---

## 6. 实施注意事项（给今晚动手的人）

- `publish` 的调用顺序有讲究：先 `texts::push_all` 再 `set_flags`（WP-I 修的 tooltip 时序），新增 Toast 不要破坏这个顺序。
- 面板高度三态（430/359/277）与 `ui.rs` click_outside 单测、`panel.rs` `anchored_frame` 耦合；**本轮一律不改尺寸**。
- 新文案槽位在 `texts.rt` 末尾顺延，中英成对；`push_menu` / `push_toasts` 模式照抄。
- `skyultra.ps1` 不要 import 任何模块、不要要求管理员（管道 DACL 已按当前用户 SID 授权，`pipe.rs:196` 起）。
- 完成后跑全量：`cd skyultra && ./build.sh`（含 verify_dist 19 项）+ `python -I tools/control_pipe_test.py --reg-key Software\SkyUltra`（需先起主程序实例）。