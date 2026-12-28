# SkyUltra 宣传包（R12 · 草稿，待用户拍板）

> 状态：**只备稿，未发布**。所有稿件都是草稿，发布前请用户确认。
> 事实来源：仓库 `README.md`、`docs/plan/final-delivery.md`、`docs/plan/acceptance-status.md`、`docs/plan/deviations.md`、`docs/plan/round3/perf-report.md`。
> 仓库：<https://github.com/aduoer/SkyUltra> · Release：<https://github.com/aduoer/SkyUltra/releases/tag/v0.1.0>

---

## 1. 主宣传点（选定）

### 主推：A —— 实用钩子

**一句话**：AI computer-use 时代来了，可很多程序一眼就能认出「这是合成点击」；SkyUltra 把 Windows 上系统级合成的键鼠事件，变成目标程序眼里的真实硬件输入（无 `LLMHF_INJECTED` / `LLKHF_INJECTED` 标记，Raw Input 里是一台真实 HID 设备）。

**为什么选它**

- **戳中当下最热的场景**：桌面型 computer-use agent、RPA、自动化脚本在 Windows 上基本都靠 `SendInput` / `mouse_event` / `keybd_event` 模拟键鼠 —— 这些输入天生带 `INJECTED` 标记，Raw Input 的 `hDevice` 是 0。
- **可验证、有眼见为实的演示**：同一个 `SendInput` 左键，开关关 → `flags=0x01 [LLMHF_INJECTED]`、`hDevice=0`；开关开 → `flags=NONE`、`hDevice=0x1004E`（验收 A34 / A35 / A36，有 `skyultra/verify/` 探针输出）。Tester 面板直接给出「🚨合成/告警」vs「✅硬件/放行」两种分类。
- **「搭配其他工具」讲得通**：不是另起一套自动化，而是叠在已有工具（agent、AHK、pyautogui、PowerShell 脚本）下面的一层，README 有专门一节。
- **不吹**：只声称这一件事；镜像降级、无更新器、未签名、单屏 150% 验证等限制都写清楚。

**目标读者**

1. AI computer-use / GUI agent 开发者（桌面操作 agent 的落地者）；
2. Windows 自动化 / RPA / 脚本开发者（AHK、pyautogui、PowerShell、按键精灵类工具的用户）；
3. 对「把系统级合成输入变成硬件事件」这套机制好奇的安全 / 逆向 / 系统程序员。

### 备选：B —— 稀有钩子（英文 / HN 帖的第二角度）

**一句话**：用 Anthropic 的实验语言 Rattle 写的、据我们所知第一个在 Windows 上真能跑的桌面应用 —— 官方 Rattle 只支持 Linux，我们靠社区 Open Rattle 的 `x86_64-windows` 预览目标把主程序编了出来（Win32 桥接层 / 测试面板是 Rust，虚拟 HID 走 Interception 内核驱动）。

**为什么是备选**：稀有、适合 HN / 编程语言圈；但受众窄，且容易变成「语言炫技」——所以只在英文长帖（HN / Reddit）里当第二段/副标题用，不做主标题。

### 第三候选：C —— 复刻故事

**一句话**：把 macOS 专属的 Skypro 一比一复刻成 Windows 版（63 条验收 ✅51，偏差逐条登记）。

适合中文社区做副标题 / 补充背景，或者原项目关注者里传播。不适合当主钩子：受众偏小，且「复刻」本身不回答「我用它干嘛」。

---

## 2. README 改版（根 `README.md`）

- 顶部换成「一句话电梯稿 + 为什么需要它」：合成输入带 `INJECTED` 标记 → SkyUltra 用虚拟 HID 重发成硬件事件；保留非官方声明与合规提示；英文一句话同步更新。
- 新增 **「它做什么（3 条）」**：合成→硬件（含 A34/A35/A36 实测数据）；安全阀（看门狗 1.5 s / 3.0 s 自动释放、物理点击复位、后端不在线放行原事件）；可编程 + 可观测（控制管道 7 条命令、Tester）。
- 新增 **「搭配其他工具（怎么一起用）」**：AI computer-use / 桌面 GUI agent、纯浏览器内 agent（CDP 系，直说看不到也不需要）、自动化脚本（AHK / pyautogui / PowerShell / 按键精灵，区分系统级合成输入与其它通道）、控制管道 API、Tester、Interception / Rattle 工具链。
- 新增 **「最小用法」**（4 步）与 **PowerShell 控制管道示例**、**「用之前要知道的几件事（如实）」**（镜像降级 D-01、无更新器 D-04、未签名 + 需重启 D-06、只验过单屏 150%、A40 未真人实测）。
- 修复：状态表里残留的 `\u{1f7e2}` / `\u{1f7e1}` 字面转义 → 🟢 / 🟡；WP-S 改名后 README 里的旧名（管道 `\\.\pipe\skypro-*` → `skyultra-*`、注册表 `HKCU\Software\Skypro` → `SkyUltra`、日志路径 `%LOCALAPPDATA%\SkyUltra\logs\skyultra.log`）；`final-delivery.md) \`3` 断链 → `§3`；单测数 59 → 62（R9 后）；补 R11 性能实测一行。
- 保留：Credits、下载、实测状态、功能清单、截图、目录结构、构建、运行、验证文档、偏差摘要、免责声明、许可证。

---

## 3. 稿件清单

| 文件 | 平台 | 语言 | 标题 / 角度 |
|---|---|---|---|
| [`v2ex.md`](v2ex.md) | V2EX · 分享创造 | 中文 | 把 SendInput 合成点击变成「真实硬件事件」的 Windows 小工具 |
| [`zhihu-sspai.md`](zhihu-sspai.md) | 知乎 / 少数派 | 中文 | 同一条主线，长文解释机制 + 实测 + 限制 |
| [`xiaohongshu.md`](xiaohongshu.md) | 小红书 | 中文 | 轻量化笔记（AI 自动化 / 开发向） |
| [`hacker-news.md`](hacker-news.md) | Hacker News · Show HN | 英文 | A 为主 + B（Rattle on Windows）为副 |
| [`reddit.md`](reddit.md) | Reddit（r/programming 或 r/Windows） | 英文 | 两个版本的标题/正文 |
| [`twitter-x.md`](twitter-x.md) | X / Twitter | 英文 | 单条 + 7 条 thread 草稿 |

配图统一可引用仓库 `skyultra/verify/` 下已有截图（相对仓库路径或 raw 链接）：

- `skyultra/verify/wpM_01_disclaimer_firstrun.png` — 首次运行免责声明卡
- `skyultra/verify/panel_gate_zh.png` / `wpI_02_gate.png` — 三项门槛（未就绪）
- `skyultra/verify/panel_ready_zh.png` / `wpI_03_dashboard.png` / `wpM_10_lang_zh_dashboard.png` — 解锁后双开关面板
- `skyultra/verify/wpK_03_tester_real_driver.png` — Tester 面板（真实驱动）
- `skyultra/verify/wpM_19_tester_mode_off_synthetic.png` — Tester：开关关时的「🚨合成/告警」
- 文字证据（可贴链接）：`skyultra/verify/r6_A35_probe_vhid_on.txt`（开关开后 `flags=NONE` / `hDevice=0x1004E`）、`wpk_A35_probe_vhid_on.txt`、`r9_control_pipe.txt`

> 建议用户自己补一张 10 秒 GIF / 短视频：开关关 → Tester 判「🚨合成/告警」；拨开「内核虚拟 HID 输入」→ 同一击判「✅硬件/放行」。这比任何文字都有说服力。（本轮没拍。）

---

## 4. 渠道可用性（只读检查，未发任何东西）

| 渠道 | 本机状态（只读检查结果） | 结论 |
|---|---|---|
| **GitHub**（仓库 / Release / Issue） | `gh auth status` → 已登录 `aduoer`（token scope 含 `repo` 等）；`gh release list` → `v0.1.0` 已存在 | **可直接发**：更新 README / 发新 Release / 发 Discussions（需另开）都行 |
| **X / Twitter** | 技能依赖 `twitter-cli`；`uv tool list` → `No tools installed`；无 `TWITTER_AUTH_TOKEN` / `TWITTER_CT0` 环境变量；`scripts/twitter status --yaml` 跑了 >60 s 无任何输出（uvx 拉包卡住） | **需用户授权 / 需安装+登录**：装 `twitter-cli`（或 pipx/uv），并在浏览器登录 x.com（或提供 cookie 环境变量） |
| **小红书** | 技能依赖 `xiaohongshu-cli`；未安装；无登录配置；`scripts/xhs status --yaml` 跑了 >70 s 无输出 | **需用户授权 / 需登录**：装 CLI + `xhs login`（浏览器 cookie 或扫码） |
| **Telegram** | `alma settings` API（localhost:23001）顶层没有 `telegram` / `discord` 配置；`alma group list` → `No group chat logs yet.` | **需用户配置 bot token**（本机目前没有 Telegram 通道） |
| **Discord** | 同上，无 Discord 配置 / 无 bot token | **需用户配置 bot token** |
| **V2EX / 知乎 / 少数派 / Hacker News / Reddit** | 本机没有对应 CLI 或凭据 | **只能用户手动发**（贴草稿即可） |

> 未检查：各浏览器里 x.com / 小红书的登录 cookie 是否存在（没有去读浏览器 cookie 库；cli 未安装，status 命令也没跑到认证那一步）。如果用户想用 X / 小红书，先装 cli 再跑一次 `status --yaml` 确认。

---

## 5. 发布前要用户拍板的事

1. 发哪些渠道、什么顺序（建议先 GitHub Release 说明 + V2EX/HN 同一天，再知乎/少数派长文、小红书轻量帖）。
2. 是否补一张开关前后对比的 GIF（放主帖首图）。
3. 发帖账号身份（个人账号 / 项目账号）与是否匿名。
