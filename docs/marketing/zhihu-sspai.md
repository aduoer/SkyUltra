# 知乎 / 少数派 风格长文 · 草稿

**建议标题（知乎）**：AI 帮你点鼠标，为什么程序一眼就看穿？——用虚拟 HID 把合成输入变成硬件输入
**建议标题（少数派）**：SkyUltra：把 Windows 的合成点击「洗」成真实硬件事件
**备选标题**：一个 Windows 小工具，让自动化脚本发的点击被当成真实鼠标
**篇幅**：约 800 字（正文可按平台风格扩到 2000 字，补充 A34/A35 证据截图与构建说明）

---

## 正文

AI 的 computer use 已经能替我们点鼠标、敲键盘了。但一个尴尬的事实是：只要程序愿意，它几乎总能一眼看出这些操作是「合成的」。

在 Windows 上，`SendInput`、`mouse_event`、`keybd_event` 这类系统级模拟输入的路径会在低级钩子里带上 `LLMHF_INJECTED` / `LLKHF_INJECTED` 标记；Raw Input 里对应事件的 `hDevice` 是 0。桌面程序、安全软件、部分客户端查一下这两个字段，就知道「这不是人在操作」。

SkyUltra 想解决的就是这一层。它把自己挂在 `WH_MOUSE_LL` / `WH_KEYBOARD_LL` 低级钩子上，当「虚拟 HID 输入」开关打开时，把**带注入标记的系统级合成键鼠事件**拦下来，交给 Interception 内核过滤驱动，从一台虚拟 HID 设备重新发出。

从目标程序那边看，前后差别是这样的（仓库验收 A34 / A35 / A36，探针实测）：

| | 开关关 | 开关开 |
|---|---|---|
| 低级钩子标记 | `flags=0x01 [LLMHF_INJECTED]` | `flags=NONE`（仅中继事件带自家 `extra=0x52594B53` 标记，用于防自吃） |
| Raw Input `hDevice` | 0 | `0x1004E`（一台真实 HID 设备） |

鼠标的移动、左/右/中键、纵横向滚轮，以及按 `VK → USB HID usage` 映射的键盘（含修饰键、扩展键）都走这条路径。系统媒体键、音量键、IME / Unicode 输入（`VK_PACKET`）原样放行，不拦。**物理键鼠永远直通**，一个物理事件都不会被吞；虚拟 HID 后端没就绪时也一律放行原事件。

安全方面有两个小设计：虚拟按键卡住时看门狗自动释放（鼠标 1.5 s、键盘 3.0 s），物理点击 / Esc 触发复位。还有一个命名管道控制 API（JSON 行协议，7 条命令）和一个独立测试面板 SkyUltraTester —— 同一个靶区，开关关时分类成「🚨合成/告警」，开关开时分类成「✅硬件/放行」，自己就能验证。

**它能和什么一起用**：桌面型 computer-use agent（Claude computer use、OpenAI computer use / Operator 那类、UI-TARS 桌面版等）、AutoHotkey 默认 SendInput、pyautogui / pydirectinput、PowerShell 调 user32 的脚本……只要走的是系统级合成输入，打开开关、照常跑就行。反过来说，纯浏览器内的自动化（Playwright / browser-use，CDP 系）不经过系统输入队列，SkyUltra 看不到，也不需要它。

**为什么还有个语言梗**：主程序是用 Rattle 写的 —— Anthropic 的实验语言，官方只支持 Linux。我们用了社区 Open Rattle 的 `x86_64-windows` 预览目标把它编了出来，Win32 桥接和 Tester 是 Rust，虚拟 HID 靠 Interception。据我们所知，这大概是第一个在 Windows 上真能跑的 Rattle 桌面应用。它同时也是 macOS 工具 Skypro 的 Windows 独立复刻（非官方，63 条验收里 51 条已验证）。

**如实说不足**：第一次安装驱动需要管理员权限并重启 Windows；一键安装还没在干净机器上端到端走通；exe 未做代码签名，SmartScreen 可能提示；「防截屏窗口镜像」在 Windows 上降级（`WDA_EXCLUDEFROMCAPTURE` 窗口无法被跨进程抓帧，只做发现 + 计数）；没有自动更新；只在单屏 150% 缩放下做过完整验收；物理 Esc 复位没有真人按键实测。定位上是通用系统工具，不针对、不注入、不修改任何特定软件，使用时请自行确认符合软件条款与当地法规。

- 仓库：https://github.com/aduoer/SkyUltra （MIT）
- 下载：https://github.com/aduoer/SkyUltra/releases/tag/v0.1.0
- 欢迎 AI agent 开发者、自动化玩家来提实际场景和兼容性问题。

---

## 要点 / 标签

- 话题标签（知乎）：AI Agent、计算机操作、Windows、自动化、开源项目、RPA；少数派：自动化工作流、开源、Windows、开发者工具
- 结构：痛点（合成输入被识别）→ 机制（三级：钩子 / 虚拟 HID / 驱动）→ 实测对照表 → 搭配工具 → Rattle 彩蛋 → 限制清单 → 链接
- 注意：不要写「绕过反作弊 / 过检测」；只描述技术事实（标记、Raw Input 设备）与适用边界；保留免责声明

## 配图建议

1. 头图：`skyultra/verify/panel_ready_zh.png`（双开关面板，第二行是「内核虚拟 HID 输入」）
2. 对照表配图：`skyultra/verify/wpM_19_tester_mode_off_synthetic.png`（🚨合成）vs `skyultra/verify/wpK_03_tester_real_driver.png`（Tester 真实驱动）
3. 机制示意：可自绘一张 3 格图「程序 → SendInput → 低级钩子 → 虚拟 HID → 目标程序」
4. 可选：`skyultra/verify/wpM_01_disclaimer_firstrun.png`（首次运行免责声明卡）说明合规姿态
