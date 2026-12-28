# 小红书 · 草稿

**标题（≤20 字）**：AI 帮你点鼠标 为什么一眼被看穿
**备选标题**：自动化脚本的点击 怎么变成真鼠标｜Windows 小工具
**配图数**：3–4 张（第 1 张做封面）

---

## 正文

用 AI 或者脚本自动点鼠标的朋友，可能有这种感觉：程序好像「知道」这不是人在点 👀

其实原因很简单：Windows 上模拟键盘鼠标（SendInput 那一类），事件进入系统时会自带一个「我是合成的」标记，系统里查一下就能看到。

然后就有开源作者做了个 Windows 小工具 SkyUltra：把这类合成的键鼠事件拦下来，通过虚拟 HID 设备重新发出去。打开开关以后，目标程序收到的是不带「合成」标记的普通硬件事件，看起来就像真的鼠标键盘发出来的 🖱️

✔️ 支持鼠标移动 / 左右中键 / 滚轮，键盘快捷键
✔️ 物理鼠标键盘永远不拦，正常用
✔️ 按键卡住会自动释放（鼠标 1.5 秒 / 键盘 3 秒）
✔️ 附一个测试面板，开关前后对比直接看出来
✔️ 还能用命令行管道 API 远程开关

⚠️ 先说清楚：
· 只对系统级模拟输入有效；浏览器里的自动化（Playwright 那种）不经过这里
· 装驱动需要管理员权限，第一次要重启 Windows
· 只是一个通用工具，不针对、不修改任何软件，请遵守你所使用软件的规定
· 项目还比较新（Windows 移植版，未签名，只验过单屏 150%）

主程序还是用 Anthropic 的实验语言 Rattle 写的，官方只支持 Linux，作者用社区 Open Rattle 的 Windows 目标编了出来，据说是第一个能在 Windows 上跑的 Rattle 桌面应用 🤓

开源 MIT，仓库和下载在评论区（GitHub：aduoer/SkyUltra）

---

## 要点 / 标签

- 标签：#AI工具 #开源项目 #Windows #自动化 #脚本 #RPA #程序员 #电脑技巧 #AIagent #效率工具
- 正文约 350 字；表情只保留 4–5 个，避免营销号感
- 评论区置顶链接：https://github.com/aduoer/SkyUltra （Release：https://github.com/aduoer/SkyUltra/releases/tag/v0.1.0）
- 口径：不写「过检测」「绕反作弊」「破解」等词；强调「通用工具 + 合规提示 + 已知限制」

## 配图建议（3–4 张，3:4 竖图，封面加字）

1. 封面：`skyultra/verify/panel_ready_zh.png` 放大居中 + 标题大字「AI 帮你点鼠标，为什么一眼被看穿？」
2. `skyultra/verify/wpM_19_tester_mode_off_synthetic.png`（开关关：🚨合成/告警）标注「关：一眼看出合成」
3. `skyultra/verify/wpK_03_tester_real_driver.png`（Tester 真实驱动）标注「开：✅硬件/放行」
4. 可选：`skyultra/verify/wpM_01_disclaimer_firstrun.png` + 文字「通用工具，不针对任何软件」
