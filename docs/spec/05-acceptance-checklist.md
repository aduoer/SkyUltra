# 05 · Windows 复刻版验收清单（A1 …）

> 用法：每条按「**怎么操作 / 期望看到什么 / 怎么判定通过**」执行；「来源」指向 macOS 原版实现（`reference/Skypro` main @`3caad49`）；「PR17 现状」标注 PR #17（Windows 现有移植）是 ✅ 已实现 / 🟡 部分 / ❌ 缺失——**“一模一样”的验收目标是全部按「Windows 期望」通过，PR17 的 🟡/❌ 项是需要补齐的差距**。
> 所有 Windows 期望里，凡是 macOS 依赖 TCC / DriverKit / SkyLight / CGEventTap 的地方，都改写成 Windows 等价物（见 `06-windows-mapping.md` 的映射与风险）；产品文案默认**中文/英文双语**、文案应与 macOS 原版逐字一致（本地化表见 `02-features.md`）。
> 前提环境：Windows 11（本机看是 10.0.26300.10253）或 Win10 2004+ 的虚拟机；测试前**不要**先装 Interception 或任何虚拟 HID 驱动（保留“首次”状态）。

---

## 0. 测试前准备（不计入编号）

- P1. 记录初始状态：`sc query keyboard`、`sc query mouse` 均应返回「服务未安装」（1060）；`%ProgramFiles%\Skypro` 不存在；`HKCU\Software\Skypro` 不存在（对应本机 2026-12-26 实测，见 `06` §6）。
- P2. 从未装过 Skypro 的干净用户账户登录。
- P3. 另开一个普通（非管理员）终端用于记录命令输出，管理员提示出现时再 UAC 同意。

---

## A · 安装与启动

### A1 首次启动：免责声明门优先于一切
- **操作**：双击 `Skypro.exe` 启动。
- **期望**：面板（或托盘面板）自动展开且**只**显示免责声明卡：标题 `免责声明 / Disclaimer`；顶栏副标题 `请阅读并确认使用声明 / Review disclaimer to continue`；右侧胶囊 `免责声明 / Notice`（琥珀色）；卡片含 1 句主文案 + 3 条要点 + 按钮 `同意并继续 / Agree & Continue` 与 `退出 / Quit`；不显示授权项、不显示双开关。
- **判定**：三块区域文案逐字一致、无开关可见、弹出面板始终不抢焦点（或至少只出现这一张卡）。
- **来源**：`src/ui/SkyProViews.swift:97-101, 173-192, 201-329`；`src/ui/SkyProViewModel.swift:14-22`。
- **PR17 现状**：❌ 无免责声明门。

### A2 「同意并继续」落盘且进入下一状态
- **操作**：点 `同意并继续 / Agree & Continue`。
- **期望**：免责声明卡消失；若先决条件未齐 → 显示三门槛卡；本地偏好里出现已接受标记（Windows 等价于注册表值 `HKCU\Software\Skypro\DisclaimerAcceptedVersion = 1`；macOS 为 `NSUserDefaults SDDisclaimerAcceptedVersion`）；日志出现 `disclaimer v1 accepted`。
- **判定**：重启程序后不再弹免责声明（直接进门槛卡或解锁面板）。
- **来源**：`SkyProViewModel.swift:223-231`；`SkyProViews.swift:260-270`。
- **PR17 现状**：❌。

### A3 「退出」真正退出且无残留
- **操作**：在免责声明卡点 `退出 / Quit`。
- **期望**：进程退出；托盘图标消失；`%LOCALAPPDATA%\Skypro\<uuid>\` 下的日志保留；不弹出任何错误。
- **判定**：任务管理器/`Get-Process Skypro*` 无残留；程序未留下子进程。
- **来源**：`SkyProViews.swift:272-284`；`SkyProViewModel.swift:1074-1076`。
- **PR17 现状**：🟡（有 `Quit / 退出` 菜单；无免责声明卡上的退出按钮）。

### A4 已接受后仍能复审免责声明，且可关闭
- **操作**：`⋯ → 免责声明 / Disclaimer`。
- **期望**：免责声明卡重新出现，按钮变为 `我知道了 / Close`；副标题 `软件免责声明与中立定位 / Software disclaimer`；点 `我知道了` 回到之前的面板状态；免责声明显示期间 `⋯ → 免责声明` 为禁用态。
- **判定**：显示/关闭往返不改变已接受状态（重启后仍不弹）。
- **来源**：`SkyProViewModel.swift:233-244`；`SkyProViews.swift:286-301, 944-947`。
- **PR17 现状**：❌。

### A5 单实例 / 二次启动不产生第二个托盘
- **操作**：启动一次后再次双击 exe。
- **期望**：只存在一个进程、一个托盘图标；第二次启动静默退出（或前置已有窗口）。
- **判定**：`Get-Process Skypro` 计数 = 1。
- **来源**：macOS 用 `NSApplication` 自然单实例（`SkyProAppDelegate.swift:110-121`）。
- **PR17 现状**：✅（`Local\SkyproWindowsInstance` 互斥量，`Program.cs:17-22`）。

### A6 启动后托盘图标出现且为空心态
- **操作**：新装首次启动、同意免责声明后等待 5 秒。
- **期望**：通知区域出现「小飞机」图标；三门槛未齐 → `空心描边` 态；鼠标悬停 tooltip 为 `Skypro（左键打开面板 · 右键菜单）` 或英文对应。
- **判定**：与 A7/A8/A9 对比状态对的图标像素（可由任务栏截图放大比对：0/2 空心、1/2 半黑、2/2 全黑）。
- **来源**：`SkyProAppDelegate.swift:223-345, 352-360, 415-421`；`SkyProViewModel.swift:642-648`。
- **PR17 现状**：🟡（有 0/1/2 三态图标，但图案是纸飞机且 2 态带绿点；tooltip 只有 `Skypro`）。

---

## B · 托盘图标三态与交互

### A7 空心（0/2）：未就绪
- **操作**：三门槛未齐，看图标。
- **期望**：描边空心；tooltip `Skypro（左键打开面板 · 右键菜单） / Skypro (Left-click panel · Right-click menu)`。
- **判定**：与 A1-A6 同步。
- **来源**：`SkyProAppDelegate.swift:415-421`；`SkyProViewModel.swift:642-644`。

### A8 半黑（1/2）：人与/或一个开关开
- **操作**：三门槛全过后面板里只开镜像（HID 关闭）。
- **期望**：图标左半（垂直中线左侧）填充黑色，右半空心；tooltip `Skypro 部分保护中（左键展开 · 右键菜单）`。
- **判定**：与 `开 HID 关镜像` 对比图标一致；与全开对比不同。
- **来源**：`SkyProAppDelegate.swift:282-288, 417`；`SkyProViewModel.swift:642-648`。
- **PR17 现状**：🟡（无 tooltip 分态）。

### A9 全黑（2/2）：双开
- **操作**：两个开关都打开。
- **期望**：机身+翼+飞行员头全填充（模板图随深浅任务栏反色）；tooltip `Skypro 全部保护中（左键展开 · 右键菜单）`。
- **判定**：图标显示为实心；`status` 控制命令返回 `mirror:1, mode:"vhid"`。
- **来源**：`SkyProAppDelegate.swift:289-291, 415`。

### A10 左键点托盘图标开关面板
- **操作**：左键点托盘图标 → 再点一次。
- **期望**：首次展开面板并锚定在图标下方（不超出屏幕边缘）；再次隐藏。面板不抢焦点/不进入 Alt+Tab 窗口循环（或等价的不激活主窗口）。
- **判定**：面板出现位置贴近图标（±10px 边距）、重复点击可切换；Esc 也能关（见 A12）。
- **来源**：`SkyProAppDelegate.swift:567-584`；`PanelGeometry.swift:12-30`。
- **PR17 现状**：🟡（左键切换有，锚定在鼠标位置而非托盘图标，`Program.cs:159-176`）。

### A11 右键菜单在未就绪/就绪/保护中三态的文案与可用性
- **操作**：分别在「未就绪」「就绪且保护中（任一开关开）」「就绪且全关」时右键托盘图标。
- **期望**：
  - 未就绪：菜单项显示 `保护开关（未就绪） / Protection (Setup Required)` 且**禁用**。
  - 就绪且保护中：`全部暂停保护 / Pause All Protection` 且带勾选。
  - 就绪且全关：`全部开启保护 / Enable All Protection` 不带勾选。
  - 菜单始终有 `检查更新…`（若实现更新）与 `退出 Skypro / Quit Skypro`；有可用更新时首项为 `发现新版本 v<ver> — 立即下载`。
- **判定**：三次右键逐项对照；点总控项后两个开关与 `status` 同步翻转。
- **来源**：`SkyProAppDelegate.swift:422-445, 586-600`；`SkyProViewModel.swift:650-658`。
- **PR17 现状**：🟡（只有 `Enable All/全部开启` ↔ `Pause All/全部暂停`，按钮式切换，未在未就绪时置灰；无「检查更新」）。

### A12 面板 Esc 关闭 / 点外关闭
- **操作**：(1) 面板打开时按 Esc；(2) 面板打开且 `allReady`（非驱动忙、非安装更新、非免责声明）时在面板外左键点击。
- **期望**：两种情况都收起面板；正进行驱动安装/更新安装/免责声明展示时，点外不关闭。
- **判定**：重复 3 次一致；轮询下状态不中断（后台仍刷新，`status` 仍正常）。
- **来源**：`SkyProAppDelegate.swift:5-13, 166-190`。

---

## C · 三项准入门槛

### A13 门槛卡：三项都在、文案与控件正确
- **操作**：免责声明同意后，未授权/未装驱动状态下看面板。
- **期望**：仅一张卡三行：
  1. `屏幕录制 / Screen Recording`（Windows 等价命名待定，见 `06` §2；若照搬 macOS 命名则文案为原版「点右侧授权，可把图标直接拖进列表」+ `去授权 / Grant`）
  2. `辅助功能 / Accessibility`（Windows 等价物为「低级输入钩子」的可用性/已安装状态）
  3. `内核虚拟 HID 驱动 / Kernel Virtual HID`（子状态四态之一 + 按钮 `一键安装 / Install` 或 `去授权 / Approve` 或 `重装 / Reinstall`）
  - 未就绪行右侧显示按钮；已就绪行显示绿色勾 + `已就绪 / Ready`；驱动忙碌时显示小转圈。
  - **不显示**两个开关与解锁区的状态副标题。
- **判定**：逐字对照 `02` F5 的文案表；三门槛未全通过时尝试切换开关（若有入口）必须无效。
- **来源**：`SkyProViews.swift:331-441`；`SkyProViewModel.swift:759-781, 626-640`。
- **PR17 现状**：🟡（三行改为 `窗口捕获接口 / 捕获 API`、`低级输入钩子`、`内核虚拟 HID 驱动`；缺「去授权」类流程）。

### A14 屏幕录制（Windows 等价：捕获接口）未就绪 → 授权流程到达已就绪
- **操作**：点 `去授权 / Grant`。
- **期望**：系统权限界面打开（macOS 是？设置面板 + 拖拽引导小窗）；面板出现 Toast `请把 Skypro 拖入上方列表并开启 / Drag Skypro into the list above and enable it`；用户在界面里授权后 ≤4 个轮询周期（0.6s×4 ≈ 2.4s）内出现 Toast `屏幕录制权限已就绪 / Screen Recording ready` 或 `检测到屏幕录制已授权，正在重启生效…` 并自动重启；重启后该行为 `已就绪 / Ready`。
- **判定**：无需手动点 `重启生效`；若未自动重启，底栏出现 `重启生效 / Restart` 且点击后生效。
- **来源**：`SkyProViewModel.swift:689-724, 576-604`；`PermissionDockHelper.swift:22-28, 196, 376-400`；`SkyProViews.swift:850-862`。
- **PR17 现状**：❌（Windows 无 TCC；改为仅判断 OS build ≥ 19041，用户无可操作步骤）。

### A15 辅助功能（Windows 等价：低级输入钩子）未就绪 → 修复流程到达已就绪
- **操作**：在钩子未安装（例如被安全软件拦截）时点该行右侧按钮（macOS=`去授权 / Grant`；PR17 为 `重试 / Retry`）。
- **期望**：若装不上，行保持未就绪并显示失败说明/重试；装上后显示 `已就绪 / Ready`。若是 TCC 型流程，应出现与 A14 相同的 Toast 与导航小窗（`拖入上方「辅助功能」列表并开启`）。
- **判定**：`status` 显示 `tapReady:1`（Windows 为 `tapReady:1, tapLevel:"ll-hook-rt"`）。
- **来源**：`SkyProViewModel.swift:726-745`；`SkyProViews.swift:349-361`。
- **PR17 现状**：🟡（只有 `重试` 按钮刷新快照，不会真正重装钩子——`SkyproPanelForm.cs:337-340`）。

### A16 内核虚拟 HID 驱动行的四种子状态与按钮标题
- **操作**：依次制造四种状态并展开面板看第三行。
- **期望**：
  | 状态 | 子状态文案 | 按钮 |
  |---|---|---|
  | 驱动未装 | `离线内置驱动 · 免关 SIP 一键安装`（Windows 对应应改为等价的「离线内置驱动」文案） | `一键安装 / Install` |
  | 已安装已连接、未激活 | `已安装 · 请在系统设置允许驱动程序扩展` | `去授权 / Approve` |
  | 版本不匹配 | `版本不匹配 · 需重新安装 v9.0.0` | `重装 / Reinstall` |
  | 就绪 | `DriverKit 内核虚拟键鼠已就绪`（Windows 对应「内核虚拟键鼠已就绪」） | 无按钮，`已就绪 / Ready` |
- **判定**：逐字对照 `02` F5.3 表格；就绪判定字段 = 桥在线 && 已连接 && 版本匹配 && 键盘 ready && 指针 ready（`status.vhid` 五字段）。
- **来源**：`SkyProViewModel.swift:759-781`；`SkyCorePollSnapshot:78-93`。
- **PR17 现状**：🟡（只有 `已就绪 (<后端名>)` / `需安装签名 Interception 或 VHF 驱动` + `一键安装`）。

### A17 一键安装驱动：提权 → 安装 → 探测 → 文案
- **操作**：点第三行 `一键安装 / Install`。
- **期望**：
  1. 面板 Toast `请在系统弹窗中授权安装内核驱动… / Approve admin prompt to install kernel driver…`；出现 UAC 提权（提示语 `Skypro 需要管理员权限安装 … 内核虚拟 HID 驱动与后台服务`）；
  2. 取消 UAC → Toast `已取消驱动安装 / Driver installation canceled`，状态不变；
  3. 同意 → 安装脚本运行 → 若成功：Toast `内核虚拟 HID 驱动安装并激活成功 / Kernel Virtual HID installed & activated`，第三行变 `已就绪`；若只装未激活：打开「登录项与扩展/驱动扩展」设置页并 Toast `安装完成，请在系统设置允许驱动程序扩展`；
  4. 失败：Toast `驱动安装失败，可复制日志排查 / Driver install failed — copy logs for details`。
- **判定**：按分支走完，每一步 UI 状态与 Toast 匹配；期间 `一键卸载` 菜单项禁用。
- **来源**：`SkyProViewModel.swift:782-864`；`scripts/install_vhid.sh`。
- **PR17 现状**：🟡（有 `一键安装` → `install_vhid.ps1`，但脚本缺 `-ExpectedSha256` 会直接拒绝，见 `04` §4.3；且没有安装成功后回读/激活流程）。

### A18 一键卸载：确认框 → force-lock → 卸载结果
- **操作**：`⋯ → 一键卸载内核驱动…`。
- **期望**：
  1. 先弹确认框 `确认卸载 Skypro 内核驱动组件？`，正文三条要点+末句 `卸载后 Skypro 将锁定功能，直到重新安装内核驱动。`，按钮 `确认卸载` / `取消`；
  2. 取消 → 无变化；
  3. 确认 → 出现相关提示 Toast（macOS 为 `正在卸载 Skypro 驱动组件…`）、驱动铭牌变 `一键安装`，面板回到门槛卡（功能被锁）；
  4. 卸载流程失败/取消回滚 → 状态恢复，Toast `已取消卸载` 或 `卸载失败，可复制日志排查`。
- **判定**：确认框文案逐字；卸载成功后重启程序仍处于门槛卡（force-lock 持久到“新鲜探测就绪”）。
- **来源**：`SkyProViewModel.swift:865-936`；`sd_state.m:196-263`；`SkyProCoreBridge.m:127-131`。
- **PR17 现状**：🟡（无确认框、无结果回读；有先 `ForceLockAndClearMirrors`，但启动异常时 `ReleaseForceLock`，且没有结果 Toast）。

---

## D · 解锁面板、双开关与底栏

### A19 三门槛全过后自动切换为解锁面板，且不再显示门槛
- **操作**：三项都 `已就绪`。
- **期望**：门槛卡消失，显示两行开关（`防截屏窗口镜像 / Window Mirror` 与 `内核虚拟 HID / Kernel Virtual HID` + `IOHID` 徽标）；顶栏副标题 `底层镜像 · 内核虚拟 HID / Window Mirror · Kernel HID`，胶囊 `已就绪 / Ready`。
- **判定**：无需重启即切换（≤1 个轮询周期）；反之任一门槛失效立即回到门槛卡并清镜像（见 A35）。
- **来源**：`SkyProViews.swift:97-108, 444-474`；`SkyProViewModel.swift:642-648`。

### A20 防截屏窗口镜像开关：开/关与副标题
- **操作**：切换第一行 Toggle 3 次。
- **期望**：关时副标题 `已暂停 / Paused`，开时有镜像 → `运行中 · 已镜像 <n> 个窗口 / Active · <n> window(s) mirrored`，开着但 0 → `运行中 · 自动识别防截屏窗口 / Active · Watching protected windows`；偏好持久化（重启后保留）。
- **判定**：`status` 的 `mirror` 与 `mirrorWindows` 与 UI 同步；重启程序开关值不变。
- **来源**：`SkyProViews.swift:447-459, 530-539`；`SkyProViewModel.swift:626-631`；`sd_state.m:165-195`。
- **PR17 现状**：🟡（开关存在，副标题格式不同：`受保护窗口: N  镜像: M`）。

### A21 内核虚拟 HID 开关：开/关与副标题
- **操作**：切换第二行 Toggle。
- **期望**：关 → `已暂停 / Paused`；开 → `运行中 · 原生内核硬件事件 / Active · Native kernel hardware events`；`IOHID` 徽标随开关亮/灭。
- **判定**：`status.mode` 变为 `"off"` / `"vhid"`；系统内发出的合成鼠标点击在开时被转为 VHID 事件（A33）。
- **来源**：`SkyProViews.swift:461-473, 541-546`；`SkyProViewModel.swift:632-640`。
- **PR17 现状**：✅（标题/副标题不同、开关是文本按钮）。

### A22 底栏状态文本五态
- **操作**：观察底栏左端文本在：未就绪 / 双开 / 仅镜像 / 仅 HID / 双关 五种情况。
- **期望**：依次为 `等待授权 / Setup`、`运行正常 / Running`、`仅镜像 / Mirror Only`、`仅虚拟 HID / HID Only`、`已暂停 / Paused`；免责声明未接受/显示时固定为 `MIT 开源 · 100% 本地运行 / MIT Open Source · 100% Local`。
- **判定**：五种状态逐一出现且互不错位。
- **来源**：`SkyProViews.swift:1000-1117`。
- **PR17 现状**：🟡（`UpdateFooterLabels` 只做测试按钮文案；未见上述五态）。

### A23 `测试 / Test` 按钮与 `⋯` 菜单项齐全
- **操作**：打开 `⋯` 菜单逐项核对。
- **期望**：菜单包含（按条件显示）：`多线程直接下载 v<ver>`（有更新）、`刷新状态`、`语言 / Language` 子菜单、`免责声明`、`检查更新…`、`自动检查更新`、`打开测试面板 (SkyproTester)` ↔ `关闭测试面板`、`复制运行日志`、`打开日志文件`、`一键卸载内核驱动…`、`重启 Skypro`、`退出 Skypro`；底栏有 `测试`（运行时 `关闭测试`）与 `复制日志`（免责声明展示时不显示）。
- **判定**：逐项与 `02` F7 对照；不可用的项在对应忙碌状态下禁用。
- **来源**：`SkyProViews.swift:846-996`。
- **PR17 现状**：🟡（底栏只有测试与 `...`；菜单只有语言三项 + 打开日志目录 + 复制控制管道 + 卸载 + 退出）。

### A24 复制日志到剪贴板
- **操作**：点底栏 `复制日志 / Copy Logs`（或 `⋯ → 复制运行日志`）。
- **期望**：Toast `已复制运行日志到剪贴板 / Logs copied to clipboard`；剪贴板内容 = 日志文件末 64KB（首行被截断则丢弃）。
- **判定**：粘贴到记事本核对末尾内容与日志文件一致；无日志时 Toast `暂无运行日志` 或 `当前日志为空`。
- **来源**：`SkyProViewModel.swift:944-983`。
- **PR17 现状**：❌（改为「打开日志目录」「复制控制管道」）。

### A25 打开日志文件
- **操作**：`⋯ → 打开日志文件 / Open Log File`。
- **期望**：系统默认编辑器打开当前 UUID 日志文件。
- **判定**：打开路径与 `status`/日志一致（Windows 为 `%LOCALAPPDATA%\Skypro\<uuid>\<uuid>.log`）。
- **来源**：`SkyProViewModel.swift:985-989`；`sd_state.m:104-135`。
- **PR17 现状**：🟡（只有打开日志目录）。

### A26 「重启生效 / Restart」按钮只在未授权屏录且未就绪时出现
- **操作**：制造该状态后看底栏，再点它。
- **期望**：按钮出现且点击后程序以新进程重新启动（旧进程退出、托盘图标不重复）。
- **判定：** 进程 PID 变化；窗口状态恢复。
- **来源**：`SkyProViews.swift:850-862`；`SkyProViewModel.swift:1065-1072`。
- **PR17 现状**：❌。

---

## E · 本地化（zh / en / auto）

### A27 三档语言切换与自动跟随
- **操作**：`⋯ → 语言 / Language` 依次选 `跟随系统` / `简体中文` / `English`。
- **期望**：
  - `简体中文` → 整个面板、菜单、Toast 为中文；
  - `English` → 全部英文（文案逐字对应 `02` 各条的斜杠后字串）；
  - `跟随系统` → 随 Windows 显示语言（zh*→中文，其它→英文）；系统语言改变时（若可模拟）自动切换；
  - 菜单里当前项带勾；`跟随系统` 项显示 `跟随系统 (中文|English)` / `System (中文|English)`；
  - 选择后立即生效，不做重启。
- **判定**：三种都切换一次；重启程序保留上次选择。
- **来源**：`Localization.swift:16-121`；`SkyProViews.swift:933-955`。
- **PR17 现状**：🟡（有下拉项；但面板/托盘大量文本是硬编码中英同级，不会随语言切换；子菜单文案也不完整）。

---

## F · 防截屏窗口镜像（用户可见）

### A28 放一个 `WDA_EXCLUDEFROMCAPTURE` 窗口 → 镜像识别
- **操作**：开一个设置了 `SetWindowDisplayAffinity(hwnd, WDA_EXCLUDEFROMCAPTURE)` 的窗口（如用 Tester 或自写程序），保持镜像开关开着。
- **期望**：副标题显示 `运行中 · 已镜像 <n> 个窗口`（n≥1）；`status.protectedWindows ≥ 1`、`mirrorWindows ≥ 1`；镜像窗位于目标窗口正下方且尺寸一致。
- **判定**：`status` 数值与窗口数对得上；镜像窗不拦截鼠标点击（点它背后的目标仍可用）。
- **来源**：`sd_mirror.m:538-580, 248-368`；`SkyProViews.swift:535-537`。
- **PR17 现状**：🟡（`EnumWindows + GetWindowDisplayAffinity` 能发现保护窗口并计数；但抓帧被内核拦截，**不会**给出可见镜像帧——`ICaptureSource.cs:58-64`）。

### A29 用系统截图工具/外部截屏工具截图时，能看到该窗口内容
- **操作**：用系统截屏（`Win+Shift+S`）、`PrintWindow`、OBS 或第三方截图在**镜像开关开**与**关**两种情况下各截一次。
- **期望**：
  - 镜像开：截图里该受保护窗口内容**完整可见**（来自镜像窗，镜像窗本身不是 WDA 排除窗口）；
  - 镜像关：截图里该窗口是黑的/透明的（WDA 生效）。
- **判定**：两张截图对比；同时核对 Tester 的「实测截屏对比」结果与 Subtitles（若实现）。
- **来源**：`README.md:31-33, 43`；`tester/src/MainWindowController.swift:1163-1248`。
- **PR17 现状**：❌（跨进程 `PrintWindow/WM_PRINT/BitBlt/DwmRegisterThumbnail` 全被 Windows 内核清零，PR 文档自认抓不到；因此在 PR17 里镜像开会/关都不会改变截图结果）。
- **★ 这是“一模一样”复刻的最大技术缺口，见 `06` §4/§8 的路线选项。**

### A30 镜像窗不抢焦点、不拦截、不进任务栏/窗口循环
- **操作**：点击镜像窗区域；Alt+Tab 查看窗口列表。
- **期望**：点击穿透到背后窗口；镜像窗不在任务栏、不在 Alt+Tab、不获得焦点。
- **判定**：可交互到目标窗口；任务栏与 Alt+Tab 无多余窗口。
- **来源**：`sd_mirror.m:186-222`（`ignoresMouseEvents=YES`，`NSWindowSharingReadOnly`，`IgnoresCycle`）。
- **PR17 现状**：🟡（`WS_EX_LAYERED|TRANSPARENT|NOACTIVATE|TOOLWINDOW` + `ShowWithoutActivation`，性质等价；但因拿不到帧而基本不出现）。

### A31 拖动目标窗口：镜像瞬间隐藏，停止后恢复跟随
- **操作**：拖动受保护窗口。
- **期望**：拖动过程中镜像窗隐藏（避免露边）；松手 80ms 内镜像重新出现并跟到新位置；窗口移动/缩放时镜像尺寸随动。
- **判定**：拖动时看不到残影或错位镜像；停止后 ≤0.5s 恢复。
- **来源**：`sd_mirror.m:625-641`；`sd_event_tap.m` 的 chrome drag 记录。
- **PR17 现状**：🟡（PR17 镜像基本素不显示帧，拖拽行为未验证）。

### A32 关闭镜像开关/门槛失效 → 镜像立即清除
- **操作**：关闭第一行开关；或让任一门槛失效（如停掉虚拟 HID 驱动）。
- **期望**：所有镜像窗立刻消失，`status.mirrorWindows = 0`、`mirror = 0`（后者仅指开关）或 `prerequisitesReady = 0`；此时截图恢复为原始 WDA 行为。
- **判定**：开关切换后一个轮询周期内清空。
- **来源**：`SkyProCoreBridge.m:89-95, 107-125`；`sd_mirror.m:224-246`。
- **PR17 现状**：🟡（`CoreEngine.ComputeSnapshot` 在 `!allReady` 时停 relay/mirror 门禁；`ClearAllMirrors` 存在）。

### A33 被排除的进程（托盘/桌面/输入法/自身）不产生镜像
- **操作**：让 Dock/任务栏/自己（Skypro 面板、Tester 窗口）等窗口存在。
- **期望**：这些窗口不被镜像、不出现 `protectedWindows` 计数；`inspect_windows` 中 `protected` 字段对排除 owner 为 0。
- **判定**：只看其他应用窗口参与。
- **来源**：`sd_mirror.m:370-388`；`sd_control_socket.m` 的 `inspect_windows` 逻辑（`sdInspectWindowsDict`，`:161` 一处用法在 `inspect` 与 `capture` 各有一份）。
- **PR17 现状**：🟡（`BehindWindowMirrorManager` 有自己的候选过滤，但未逐一核对排除名单）。

---

## G · 输入中继与防检测（核心）

### A34 合成鼠标点击在「清零模式（off）」下暴露来源
- **操作**：用 Tester 的「模拟软件点击」（或自写 `SendInput`/脚本合成点击）点 Tester 的点击靶区，在 VHID 开关**关**时。
- **期望**：Tester 日志出现 `🚨合成/告警` 类判定，来源显示合成进程名/PID（macOS 为 `f41=PID, f87=0`；Windows 为 `Injected / LLMHF_INJECTED` 且 `hDevice=0`）。
- **判定**：告警标签/颜色出现；`status.mode == "off"`。
- **来源**：`tester/src/EventModels.swift:22-26, 95-135`；`tester/src/MainWindowController.swift:1272-1314`。
- **PR17 现状**：🟡（Tester 有 `Trigger Synthetic Click` 与分类器，但走进程内直调 `SendInput`，不覆盖「经控制管道跨进程发起」路径）。

### A35 同一合成点击在 VHID 开关打开时被「洗成」硬件事件
- **操作**：同上，但 VHID 开。
- **期望**：点击仍落在靶区；Tester 日志判定由 `🚨合成/告警` 变为 `✅硬件/放行`（Windows 应为不带注入标志的、由虚拟 HID 设备产生的事件：`Injected=false`、`hDevice≠0` 或等价），且 `status.counts.vhidRelay` 增加。
- **判定**：两次对照（A34 vs A35）标签不同；真实鼠标点击在开关开/关都不会被误判为合成；物理事件快路径计数增加而延迟不劣化（≤1 个 vsync 量级）。
- **来源**：`sd_event_tap.m:933-988`；`sd_hid_relay.m:516-……`。
- **PR17 现状**：🟡（Interception 后端下注入事件由 Interception 驱动以真实设备生成，理论可达成；本机未装驱动，未验证）。

### A36 合成键盘输入（字母、快捷键、中文/Emoji、IME）
- **操作**：Tester 测试输入框里依次输入：英文、`Cmd/Ctrl` 组合键、中文（如用微软拼音注入文本，或粘贴）、Emoji、`Win` 键/系统媒体键。
- **期望**：
  - 英文/组合键在 VHID 开时经虚拟键盘送达，字符正确无丢键；
  - 输入法合成进程产生的事件、纯 Unicode 文本、系统媒体/音量/亮度键、Type-14 等价系统事件**直通不卡**（macOS 用 `SystemDefined`/`VK_PACKET` 等价）；
  - 后台目标窗口的合成键盘事件不被吞（不影响前台）。
- **判定**：逐项输入正确；无卡修饰键；`status.counts.unicodePassthrough` 仅在纯 Unicode 场景增加；音量/亮度键系统响应正常（macOS 对应 `docs/COMPATIBILITY.md:11-16`）。
- **来源**：`sd_event_tap.m:936-958, 961-969, 989-993`；`sd_input_filter.h`；`sd_hid_keymap.h`。
- **PR17 现状**：🟡（`InputFilter.IsPassthroughSystemKey` + `VK_PACKET` 计数；`VkToHidUsage` 无映射则直通；未验证）。

### A37 看门狗：鼠标按住 1.5s 空闲自动释放
- **操作**：制造「虚拟左键按下但未抬起」：例如在「向上按住」状态下让合成 Down 进入而未发出 Up（可用脚本发按下事件后 2 秒内不发抬起，或按住后立即杀掉合成进程）；保持 VHID 开，2 秒后观察。
- **期望**：≤1.5s + 0.3s（唤醒粒度）内虚拟左键自动抬起，不再拖拽/选中；日志见 `watchdog: auto-releasing stuck virtual mouse buttons=0x… after 1.5s idle`。
- **判定**：用 Tester/系统观察鼠标不再处于按下状态（例如拖动中松开）；无残留选中状态。
- **来源**：`sd_hid_relay.m:713-722`。
- **PR17 现状**：✅（bridge 看门狗 1500ms 重置后端并清 held；`VhidBridgeServer.cs:327-345`，但计时基准是「距上次鼠标报告」而非「距上次键/按钮中继」）。

### A38 看门狗：键盘/修饰键按住 3.0s 空闲自动释放
- **操作**：让某个修饰键/普通键的虚拟 Down 未配 Up（脚本发 keydown 不回 keyup）；3 秒后输入文字。
- **期望**：≤3.0s + 0.3s 后虚拟键自动抬起，后续键入不再出现「卡 Shift/Ctrl」；日志 `…keyboard mod=0x… after 3.0s idle`。
- **判定**：3 秒后打字恢复正常大小写/快捷键。
- **来源**：`sd_hid_relay.m:724-750`。
- **PR17 现状**：✅（3000ms，位置同上，但基准为距上次键盘报告）。

### A39 物理点击立即复位
- **操作**：在虚拟键/鼠标按住未抬状态下，用真鼠标在任意处实际点一下。
- **期望**：虚拟按钮/按键立即被复位（不等看门狗）；之后合成事件可正常继续。
- **判定**：按下后 100ms 内状态清空（看 Tester 计数/Tap 日志或后续输入行为）。
- **来源**：`sd_event_tap.m:836-846`。
- **PR17 现状**：✅（`InputRelayEngine.cs:254-261`）。

### A40 物理 Esc 立即复位
- **操作**：虚拟键按住未抬状态下，按一次物理 Esc。
- **期望**：虚拟修饰/按键立即复位。
- **判定**：按后接着打字/快捷键正常；Esc 自身照常生效。
- **来源**：`sd_event_tap.m:847-849`。
- **PR17 现状**：✅（`InputRelayEngine.cs:331-334`）。

### A41 退出程序时同步复位虚拟设备
- **操作**：让虚拟键处于按住状态（半途），然后 `退出 Skypro`。
- **期望**：退出前发送一次复位（KBD_RESET + POINTING_RESET 等价）；系统里没有残留按键状态；退出后尚存的合成输入不会被吞（不装 Virtual HID 时即原样直通）。
- **判定**：退出后立刻打字一切正常；进程退出前有 reset 日志/请求。
- **来源**：`SkyProCoreBridge.m:58-63`；`SkyProHIDBridge.c:522-536`。
- **PR17 现状**：🟡/❌（退出路径未显式 `_backend.Reset()`，见 `04` §6 未确认项）。

### A42 后端离线/未就绪永远不吞事件（「宁可不开，绝不错杀」）
- **操作**：先打开 VHID 开关，然后停掉虚拟 HID 驱动/断开 bridge（或使 `vhidReady=0`），再做鼠标点击和键盘输入。
- **期望**：所有真实输入与合成输入都正常送达（不被吞、不丢、不卡）；`status.vhid.bridgeOnline/karabinerConnected/…` 反映断开；面板退回门槛卡并清镜像。
- **判定**：在断桥状态下鼠标键盘一切正常；`mode` 显示 `vhid` 但事件直通。
- **来源**：`sd_event_tap.m:907-909, 952-958`；README `:42`。
- **PR17 现状**：✅（`InputRelayEngine.cs:266-271, 344-348`：`!IsCachedReady` 时 `CallNextHookEx`）。

### A43 VHID 报告不丢键、不漂移（光标微步与多屏）
- **操作**：合成点击屏幕四角/多显示器负坐标处；合成小幅移动与拖拽。
- **期望**：每次点击都落在目标像素附近（误差 ≤1px）；光标不会越界跳屏；拖拽连续无断点。
- **判定**：脚本循环 20 个采样点，落点误差 ≤1px；跨屏坐标一致。
- **来源**：`sd_cursor_step.h:11-56`；`sd_hid_relay.m:516-…`；`sd_hid_relay.m` 闭环收敛。
- **PR17 现状**：🟡（`CursorStep.ChooseMicroStepInBounds` + `SetCursorPos(tx-step, ty-step)`，单测有；未实机）。

### A44 键盘报告最多 32 键、修饰位正确
- **操作**：按住多个修饰键（Ctrl+Shift+Alt）同时按字符键。
- **期望**：修饰位与字符键都正确传递，无键冲突、无数量溢出。
- **判定**：Tester 日志与目标应用收到的字符一致。
- **来源**：`sd_vhid_proto.h:80-85`（`keys[32]`）；`sd_hid_relay.m` 的 `keys6` 维护。
- **PR17 现状**：✅（`HidProtocol` 键盘 67B、`MaxKeys` 截断；单测 `TestHidProtocol`）。

---

## H · 内置测试面板

### A45 底栏 `测试` 打开内置 SkyproTester；运行中变为 `关闭测试`
- **操作**：点底栏 `测试 / Test`。
- **期望**：打开独立测试窗口（不下载、不额外授权）；按钮文字切为 `关闭测试 / Close Test`（红色样式）；再次点击关闭测试窗口。
- **判定**：同一时间只有一个 Tester 进程；按钮状态随 Tester 存活实时同步（手动从任务管理器结束 Tester 后按钮也恢复为「测试」）。
- **来源**：`SkyProViews.swift:867-897`；`SkyProViewModel.swift:96-135, 988-1063`。

### A46 测试窗口默认开启防截屏（sharingType = none / WDA_EXCLUDEFROMCAPTURE）
- **操作**：打开 Tester。
- **期望**：状态文字 `默认防截屏已开启（sharingType=none）— 开关 Skypro 后点「实测截屏」或「模拟软件点击」即时对比`；标题/徽标显示 `防截屏开启`；`GetWindowDisplayAffinity(TesterHwnd)` 返回 `WDA_EXCLUDEFROMCAPTURE`。
- **判定**：用其它截屏器验证该窗口不可见；切换后可见。
- **来源**：`tester/src/MainWindowController.swift:94, 178, 219, 620-633`。
- **PR17 现状**：🟡（`WDA_EXCLUDEFROMCAPTURE (0x11)` 复选框默认勾选，`TesterForm.cs:57-61`；没有 sharingType 切换的等价按钮，但等价效果是同一个）。

### A47 测试窗口防截屏开关可切换并即时反馈
- **操作**：点防截屏开关。
- **期望**：状态/标题更新为「允许截屏」与 `当前 sharingType = readOnly (允许截屏)`；外部截屏可见/不可见即时变化。
- **判定**：截屏两次对比；`GetWindowDisplayAffinity` 变 `WDA_NONE`。
- **来源**：`MainWindowController.swift:1151-1161, 620-633`。

### A48 「实测截屏对比」在镜像开/关下各测一次
- **操作**：Tester 顶栏 `📷 实测截屏对比`（保持默认防截屏）。
- **期望**：
  - Skypro 镜像开：预览区出现 Tester 窗口完整截图，状态提示 `Skypro 保护已开启 → 防截屏窗口应完整可见`；
  - Skypro 镜像关（或未就绪）：截图里 Tester 窗口隐身，提示 `Skypro 保护已暂停 → 防截屏窗口应已隐身`；
  - 点击预览可放大。
- **判定**：两张预览明显不同（一张有窗口、一张没有/全黑）；Tester 不需要单独的屏幕录制权限也能测。
- **来源**：`MainWindowController.swift:1163-1270`。
- **PR17 现状**：❌（Win 版无此按钮）。

### A49 「模拟软件点击」在 VHID 开关前后的判定对比
- **操作**：点 `🤖 模拟软件点击`，分别在 VHID 关 / 开各一次。
- **期望**：见 A34/A35：关 → `🚨合成/告警` 且能显示来源进程名与 PID；开 → `✅硬件/放行` 且日志有 `f41=0, f87=0x…` 等价字段（Windows：`Injected=false`、`hDevice` 有值）。
- **判定**：两次日志对照；两次点击都确实点在靶区（靶区计数增加）。
- **来源**：`MainWindowController.swift:1272-1314`；`EventModels.swift:95-135`。
- **PR17 现状**：🟡（有 `Trigger Synthetic Click`，但在 Tester 进程内发 `SendInput`，不经控制管道；期望的「跨进程来源 PID」可能无法显示为另一个进程）。

### A50 事件日志字段与分类标签齐全
- **操作**：打开 Tester 后依次做物理点击、物理键盘、合成点击、滚动、拖拽。
- **期望**：日志每行至少含 `时间 / 事件名 / 目标名 / 位置或按键 / 来源 / f41 / f87 / f42 / f45`（Windows 等价：`Injected 标志 / hDevice / extraInfo /（设备/来源）`）；五类判定标签/颜色：`放行(硬件事件)`、`🚨合成/告警`、`⚠️异常/无f87`、`⚠️带f42标记`、中性；`f45` 显示 `1(HID)/0(Combined)/-1(Private)`（Windows 无 f45，允许字段改成等价物并在文档中说明）。
- **判定**：五类场景均能触发对应标签；统计计数（总/放行/合成/无f87/带f42）累加正确；`清空日志` / `清空输入` 生效；`复制日志` 可用。
- **来源**：`MainWindowController.swift:263-450, 836-923, 910-923`；`EventModels.swift`；`ProcessResolver.swift:42-47`。
- **PR17 现状**：🟡（列 `Time/Event/Verdict/Injected/hDevice/extraInfo`、有分类器与 `Clear`；无中文、无日志文件、无 `复制日志`、无 `忽略鼠标移动` 勾选）。

### A51 测试面板生命周期与主程序强绑定
- **操作**：(1) 主程序退出；(2) 主程序开着，从任务管理器结束 Tester；(3) 再次点 `测试`。
- **期望**：主程序退出时 Tester 关闭；手动结束后底栏按钮自动恢复为 `测试`；再次点击能重新拉起 Tester。
- **判定**：三种情况均无需手工清理残留进程/状态。
- **来源**：`SkyProViewModel.swift:96-135, 94, 997-1019`；Tester 自身父进程守护。
- **PR17 现状**：🟡（`ExitApp` 里 Kill Tester；测试按钮文字刷新依赖轮询；无 BundleId 级进程枚举）。

### A52 Tester 独立启动时无需主程序也能用
- **操作**：不经 Skypro 直接双击 Tester。
- **期望**：仍能打开；截屏/合成点击走自身回退路径（`screencapture` / CGEventPost 等价物），提示不报错。
- **判定**：独立运行所有按钮照常工作（能力降级可接受）。
- **来源**：`MainWindowController.swift:1185-1215, 1300-1314`。
- **PR17 现状**：✅（内部直接调用等价函数，无需父进程）。

---

## I · 控制 API（与 03 对照）

> 若照搬 macOS 的 7 条命令语义，用等价通道（`\\.\pipe\...`）逐条验证；参数/响应字段以 03 为准，Windows 差异标在「期望」。

### A53 `status`：返回字段齐全且数值与 UI 一致
- **操作**：`echo '{"cmd":"status"}'` 等价（PowerShell 连命名管道 / `nc` 等价工具）。
- **期望**：含 `ok, pid, socket/pipe, prerequisitesReady, mirror, mirrorMode, mirrorWindows, protectedWindows, frames, tapReady, tapLevel, mode, scope, counts, vhid` 全部字段（Windows 允许 `platform/pipe/compat/vhid.backend` 额外字段，见 03 §9）；`pid` 与进程一致。
- **判定**：与面板状态逐项核对；变化操作后重新查询同步。
- **来源**：`sd_control_socket.m:159-202`。

### A54 `mode`：切换与拒绝
- **操作**：`{"cmd":"mode","mode":"off"}`、`"vhid"`、`"bad"`、缺 `mode`；未就绪时设 `vhid`。
- **期望**：off → `{"ok":true,"mode":"off"}`；vhid（就绪）→ 同 with `vhid`，且 `status.tapReady == 1`、`counts` 递增；bad → `invalid mode (use off|vhid)`；缺 → `missing mode (off|vhid)`；未就绪 → `prerequisites not ready (…)`。
- **来源**：`sd_control_socket.m:254-269`。

### A55 `mirror`：带参设置 / 无参查询 / 拒绝
- **操作**：`{"cmd":"mirror","enabled":true}`、`false`、`{"cmd":"mirror"}`、`{"cmd":"mirror","enabled":"yes"}`、未就绪时 `true`。
- **期望**：设置 → `{ok, mirror, mirrorWindows}`；无参 → 只读返回当前值；非布尔 → `invalid enabled (expected boolean)`；未就绪时 `true` → `prerequisites not ready (…)`；`false` 任何时候都成功。
- **判定**：`status.mirror` 跟随变化；清空镜像时 `mirrorWindows=0`。
- **来源**：`sd_control_socket.m:233-252`。

### A56 `vhid_status` 与 `inspect_windows`
- **操作**：各发一次。
- **期望**：`vhid_status` 返回与 `status` 同构的最新探测结果（会触发一次主动探测）；`inspect_windows` 返回 `{ok:true, windows:[…]}`，≤30 项，含 `wid/pid/owner/layer/cgSharing|affinity/sls*/protected`（Windows 为 `hwnd,pid,owner,affinity,protected,bounds`），`protected` 只对确实受保护窗口为 1、排除名单为 0。
- **来源**：`sd_control_socket.m:226-232, 143-214`。

### A57 `screenshot`
- **操作**：无参、`rect:"x,y,w,h"`、`wid:<n>`、`path` 在临时目录内、`path` 在 `/etc` 或含 `..` 或指向符号链接等。
- **期望**：成功返回 `{ok:true,path,mirror,mirrorWindows}` 且文件生成；非法路径按 03 §4.6 的错误原文拒绝；`rect` 非法格式报 `invalid rect format (expected x,y,w,h)`；`wid` 非数报 `invalid wid (expected number)`；`screencapture` 失败报 `screencapture rc=<n>`（Windows 为等价的 `screenshot failed: …`）。
- **判定**：至少 6 个用例（合法全屏/合法 rect/合法 wid/越界路径/符号链接/坏类型）都返回正确结构与错误。
- **来源**：`sd_control_socket.m:270-337`，`sdIsValidRectArg:138-148`。

### A58 `synth_click`
- **操作**：`{"cmd":"synth_click","x":640,"y":420}`；缺坐标；`x:"a"`；`x:999999`。
- **期望**：成功 → `{ok:true,pid,mode,prerequisitesReady}`（Windows 版字段为 `{ok,x,y}` 需在文档标注差异）并在 `(x,y)` 产生一次真实左键点击（40ms 间隔 down/up）；缺/非数 → `missing numeric x/y`；越界 → `invalid or out-of-range x/y`。
- **判定**：点击确实发生（在靶区计数+1）；错误用例文本一致。
- **来源**：`sd_control_socket.m:338-371`。

### A59 协议健壮性与鉴权
- **操作**：发非 JSON 文本；发 `{}`；发未知 cmd；用另一个用户账户连接。
- **期望**：`invalid json`；`missing cmd`；`unknown cmd: <x>`；另一账户被拒绝（连接失败/被关闭且无响应）。Windows 为 SDDL + `PIPE_REJECT_REMOTE_CLIENTS`。
- **判定**：错误文本逐字；无权账户拿不到响应。
- **来源**：`sd_control_socket.m:451-478, 220-221, 372`。

---

## J · 日志、偏好与隔离

### A60 UUID 隔离路径
- **操作**：全新安装后查看：控制通道名、日志路径、本地偏好键、桥通道名。
- **期望**：控制通道名含随机 UUID（macOS `$TMPDIR/<uuid>.sock`；Windows `\\.\pipe\skypro-<uuid>`）；日志路径含 UUID 目录/文件；均不在固定可指纹路径。
- **判定**：重复全新安装两次，UUID 不同；`status` 返回的路径与偏好/注册表一致。
- **来源**：`sd_control_socket.m:37-58`；`sd_state.m:104-125`；`UuidStorage.cs:8-64`。

### A61 日志权限与内容
- **操作**：检查日志文件/目录权限；读日志确认启动行、事件行、错误行格式。
- **期望**：目录仅属主可读（macOS 0700）；文件仅属主可读写（0600）；Windows 限当前用户+SYSTEM；首行含版本号、平台兼容摘要、三项门禁状态（macOS 形如 `Skypro v0.0.7 launched (pid=…, macOS 15.8.0 (slsCaptureOpts=0x5, sysDefSessionTap=1), screenRec=1, AX=1, vhidReady=1)`）。
- **判定**：内容/权限与 `01` §5/§7 一致。
- **来源**：`sd_state.m:104-155`；`SkyProCoreBridge.m:48-50`；`CoreEngine.cs:101-153`。

### A62 偏好持久化
- **操作**：改两个开关与语言后退出重启。
- **期望**：重启后开关、语言保持上次值；默认值：镜像开、输入 vhid、自动检查更新开（Windows 若无更新器则无此项）。
- **判定**：两次重启状态一致。
- **来源**：`sd_state.m:39-42, 165-195`；`SkyProViewModel.swift:35-42`；`Localization.swift:39-45`。

---

## K · 更新（macOS 独有的可选功能；「一模一样」时可选做或明确不做）

### A63 自动/手动检查更新与内置下载
- **操作**：启动 2.5s 后观察；`⋯ → 检查更新…`；有新版时点顶部更新胶囊 / 底栏更新按钮。
- **期望**：发现新版 → Toast `发现 v<ver>，点此下载` + 胶囊；下载卡显示线程数/进度/速度；完成后 SHA-256 校验通过提示 + `立即安装并重启`/`访达中显示`；失败提示 + `重试下载`/`网页下载`；无更新时 Toast `当前已是最新版本 (v<cur>)`；关闭自动检查 → Toast `已关闭自动检查更新`。
- **判定**：按 `02` F13 的状态图走查；下载 URL 仅允许白名单域名（可能无法用真实发布测试，可用本地 mock 服务在允许 loopback 的测试模式下验证）。
- **来源**：`ReleaseUpdater.swift`、`SkyProViewModel.swift:250-538`、`SkyProViews.swift:545-830`。
- **PR17 现状**：❌（未移植）。
- **备注**：Windows 没有 `/Applications` 与 `open -n` 等价语义；若实现，需要 Windows 的「下载 → 校验 → 解压替换 → 重启」对应物。

---

## 7. PR17 必须补齐的差距（从清单反推）

以下每条在 PR #17 里是 ❌ 或 🟡 且**在「一模一样」目标下不可豁免**，需在复刻版实现：

1. **免责声明一次性门**（A1-A4）——PR17 完全缺失。
2. **托盘三态图标的图案与 tooltip**（A6-A9）——改成小飞机（可分辨率翻倍的 Windows 图标）+ 三态 tooltip。
3. **右键菜单完整项**（A11）——总控、检查更新、退出，未就绪置灰。
4. **面板文案逐字一致 + 完整 zh/en 切换**（A27）——去掉中英同心混排；用本地化表覆盖 PR17 面板/菜单/Tester。
5. **屏幕录制/辅助功能的 Windows 等价流程**（A14-A15）——Windows 没有 TCC，需明确替代：保留「窗口捕获接口」和「低级输入钩子」命名并把「授权」改名为等价动作，或明确文档化「本平台无授权步骤，显示已就绪」并保证通过条件的真实性。
6. **三级 HID 驱动行子状态与四态文案**（A16）。
7. **一键安装真正能成功**（A17）——`install_vhid.ps1` 的 `-ExpectedSha256` 需随发布填入或内置值；安装成功后需要有主动探测 → `已就绪`；失败/取消需要 Toast。
8. **卸载确认框 + 结果回读 + force-lock 持久**（A18）。
9. **底栏五态状态文本、`重启生效`、复制日志到剪贴板、打开日志文件、更新相关菜单**（A22-A26）。
10. **镜像的「真实可见拷贝」**（A28-A32）——PR17 只做到发现与计数；Windows 没有受支持的跨进程方式抓 `WDA_EXCLUDEFROMCAPTURE` 窗口像素（见 `06` §4 风险/选项）。
11. **Tester 对齐**：中文 UI、实测截屏对比入口、经控制管道调用、日志字段（f41/f87/f42/f45 的 Windows 等价物）、日志文件持久化、父进程绑定在同进程退出即刻响应（A45-A52）。
12. **退出时硬件复位**（A41）。
13. **更新器移植或明确裁掉**（A63）——若裁掉，应在规格里写明「Windows 版不含更新器」的偏差并获得用户确认。

---

## 8. 判定总原则

- **逐条打勾**：每条 A 项记录「实际 / 期望 / 通过|失败 / 截图或日志摘录」。
- **文案项**：以 `02-features.md` 的中/英原文为准，任何偏差都记「失败（文案）」。
- **跨平台等价项**（f41→Injected、f87→RawInput hDevice / 虚拟设备存在性、f42→dwExtraInfo、f45→无等价）：在 Windows 版要显示对应物并在同一次判定中说明「等价、非原字段」。
- **不可判定/未验证**：必须显式标注「未验证」，不得算通过（参见 `06` §6 的本机现状限制）。
