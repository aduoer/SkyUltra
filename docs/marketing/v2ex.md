# V2EX · 分享创造 · 草稿

**节点**：分享创造（备选：程序员、Windows）
**标题**：把 SendInput 合成点击变成「真实硬件事件」——Windows 上的内核虚拟 HID 中继 SkyUltra

---

## 正文

做 AI computer-use / 自动化脚本的朋友应该都遇到过：程序里 `SendInput` 一点，目标程序那边立刻知道这是合成输入 —— 低级钩子的 `LLMHF_INJECTED` / `LLKHF_INJECTED` 标记在，Raw Input 里 `hDevice` 是 0。很多桌面程序（安全软件、游戏、部分客户端）第一件事就是查这个。

所以我做了 SkyUltra：一个 Windows 上的小托盘工具，用低级钩子把**系统级合成的**键鼠事件拦下来，经 Interception 内核过滤驱动，从一台虚拟 HID 设备重新发出。目标程序看到的是不带 `INJECTED` 标记的事件，Raw Input 里是一台真实的 HID 设备。物理键鼠永远直通，不拦；虚拟 HID 没就绪就一律放行原事件。

实测（仓库验收 A34 / A35 / A36）：同一个 `SendInput` 左键 —— 开关关：`flags=0x01 [LLMHF_INJECTED]`、`hDevice=0`；开关开：`flags=NONE`、`hDevice=0x1004E`。键盘同样能中继（A → 真设备名到达，修饰键位正确）。

几个细节：
- 只对**走系统级合成输入**的工具有效（AHK 默认 SendInput 模式、pyautogui、PowerShell 调 user32、桌面型 computer-use agent 等）。浏览器引擎内部输入（Playwright / CDP 那一类）不经过系统输入队列，看不到也不需要。
- 有安全阀：虚拟按键卡住时鼠标 1.5 s / 键盘 3.0 s 自动释放；物理点击 / Esc 复位。
- 带一个命名管道控制 API（JSON 行协议，7 条命令，开关虚拟 HID 可用 `{"cmd":"mode","mode":"vhid"}`）和一个独立 Tester 面板，同一击在开关前后的分类是「🚨合成/告警」→「✅硬件/放行」，自己就能验。
- 主程序是用 Rattle 写的（对，就是 Anthropic 那个实验语言；官方只支持 Linux，我用社区 Open Rattle 的 Windows 目标编的），Win32 桥接和 Tester 是 Rust，虚拟 HID 走 Interception。

**如实说限制**：第一次装驱动要管理员 + 重启 Windows；一键安装还没在干净机器上端到端验过（脚本的静态必败点修了）；exe 没做代码签名，SmartScreen 可能提示；「防截屏窗口镜像」这一半降级了（Windows 上跨进程抓 WDA 窗口永远回黑，只做发现+计数，没有镜像帧）；没有自动更新器；完整验收只在单屏 150% 缩放下做过。

定位上是通用系统工具，不针对、不注入、不修改任何特定软件，用之前请自己确认符合所用软件条款和当地法规。

仓库：https://github.com/aduoer/SkyUltra （MIT，Windows 版 Skypro 复刻，非官方）
Release：https://github.com/aduoer/SkyUltra/releases/tag/v0.1.0

想听的反馈：这个方向有没有人真心需要？下一步该补多屏验证还是把一键安装的干净机验证走完？

---

## 要点 / 标签

- 标签：Windows、虚拟 HID、自动化、computer use、Rattle、开源、Interception、SendInput
- 一句话卖点：*合成点击 → 真实硬件输入（无 INJECTED 标记，Raw Input 里是真 HID 设备）*
- 合规措辞：只说「让合成输入以硬件事件到达」，不写「过检测 / 反作弊」；保留「不针对任何特定软件」声明。

## 配图建议

1. 首图：`skyultra/verify/panel_ready_zh.png`（解锁后的双开关面板，第二行「内核虚拟 HID 输入」）
2. 次图：`skyultra/verify/wpM_19_tester_mode_off_synthetic.png`（开关关：🚨合成/告警）+ `skyultra/verify/wpK_03_tester_real_driver.png`（Tester 真实驱动）；最好补一张开关前后对比 GIF
3. 证据图（可选）：`skyultra/verify/r6_A35_probe_vhid_on.txt` 里的两行 `flags=0x00000000[NONE]` / `RAW-INPUT type=MOUSE hDevice=0x1004E`
