# R13d · AI 工具搭配：选最佳搭档 + 集成示例

> 状态：调研 + 选型完成（2026-12-28）。事实依据：各工具官方仓库/文档（来源见文末），以及本仓库实测（`skyultra/verify/` 的 A34/A35 探针输出、Tester 分类）。
> 结论先行：**推荐 3 个搭档 —— ① Claude computer use（自建/第三方 Windows runner）、② UI-TARS-desktop、③ pyautogui 脚本**。三者共同点：在 Windows 上通过 `SendInput` / `mouse_event` / `keybd_event` 这类**系统级合成输入**操作桌面，正好落在 SkyUltra 低级钩子的接管范围内。

---

## 1. 候选盘点 + 选型

判定口径（只有一条）：**该工具的输入是否走 Windows 系统级合成输入**（会出现在 `WH_MOUSE_LL` / `WH_KEYBOARD_LL` 低级钩子里、带 `INJECTED` 标记）。走 → SkyUltra 有收益；不走 → SkyUltra 看不到（但多数情况下也不需要）。

| 候选 | 发系统级合成输入？ | Windows 上能跑？ | 和 SkyUltra 搭配有收益？ | 坑 / 备注 |
|---|---|---|---|---|
| **Claude computer use**（Anthropic 工具 API） | **看 runner**。官方参考实现跑在 Linux 容器（X11 + VNC，xdotool 发输入）或 macOS（best-practices quickstart），**官方没有 Windows runner**；自己写或第三方 Windows runner 一般用 pyautogui / SendInput → 系统级 | ✅（API 层面；桌面端需自建 runner） | ✅ **有**——前提是用 Windows 本机桌面的 runner | 官方 demo 的 Linux 容器路线（xdotool）**不经过** Windows 钩子，SkyUltra 帮不上；文档站在部分区域不可达（本机实测 `platform.claude.com` 被区域挡）。 |
| **OpenAI computer-use（CUA）** | 分两条路线：官方 sample app 的 **JS/Playwright** 路线走 CDP（浏览器内部输入，非系统级）；**Python/PyAutoGUI** 路线明确「controls your real mouse and keyboard」→ 系统级 | ✅（sample app 两条路线都可跑） | ✅ **有**——但仅限 PyAutoGUI 桌面路线 | Operator / 托管浏览器那条是 CDP，SkyUltra 看不到也不需要；Windows 下 PyAutoGUI 走 SendInput（见其源码）。 |
| **browser-use** | ❌ 纯 CDP：agent 在持久 REPL 里写 Python，通过 Chrome DevTools Protocol 驱动浏览器 | ✅ | ➖ 无（也不需要） | 浏览器引擎内部产生输入，不过系统输入队列；这是正常现象，不是缺陷。 |
| **Skyvern** | ❌ 纯 Playwright/CDP | ✅ | ➖ 无（也不需要） | 同上，纯浏览器工作流。 |
| **UI-TARS-desktop**（字节） | ✅ 桌面 computer operator 走原生输入：仓库 `packages/ui-tars/operators/` 下有 `nut-js`（@nut-tree-fork 系）原生模块，Windows 上最终落到 `SendInput`（以 Tester 实测为准，见 §3） | ✅ 原生支持 Windows/macOS，开箱即用 | ✅ **有** | 「原生 GUI agent 直接操作你的电脑」正是 SkyUltra 的目标场景；中文生态、上手门槛最低。 |
| **Manus / AutoGPT 类云端 agent** | 输入发生在**云端 VM 沙箱**里 | ✅（网页产品） | ➖ 无 | SkyUltra 装在你本机，云端 VM 里的 SendInput 它看不见。除非 agent 落在同一台 Windows 上跑。 |
| **本地 agent（Claude Code + computer use 技能等）** | 取决于技能实现；凡是落到 `SendInput` 的桌面操作都算 | ✅ | ✅ 有（同 pyautogui 逻辑） | 大多数「computer use 技能」底层就是 pyautogui / PowerShell SendInput，归入脚本类。 |
| **pyautogui**（Python 脚本） | ✅ 源码确认：`_pyautogui_win.py` 用 `ctypes.windll.user32` 的 `SendInput` / `mouse_event` / `keybd_event` | ✅ | ✅ **有**——最直接的脚本向搭档 | 注意 `pyautogui.PAUSE`、FAILSAFE（鼠标甩到屏幕角落触发异常）等习惯配置不影响本结论。 |
| **AutoHotkey** | ✅ 默认 Send 模式即 `SendInput`；❌ `SendPlay` / `ControlSend` 不走低级钩子 | ✅ | ✅ 有（限 SendInput 模式） | 官方文档明确三种 Send 模式的行为差异；SkyUltra 只接管走钩子的那条。 |

### 选型结论：为什么是这 3 个

1. **Claude computer use** —— 生态故事最顺：SkyUltra 主程序用的 Rattle 是 Anthropic 的实验语言，computer use 也是 Anthropic 的 agent 工具；「Anthropic 的语言写的小工具，给 Anthropic 的 agent 当输入层」一句话讲得通。且它是当下桌面 agent 的事实标准接口，受众最大。**代价要如实说**：官方没有 Windows runner，搭配方式是「自建 / 第三方 Windows runner + SkyUltra」，集成示例见 §3.1。
2. **UI-TARS-desktop** —— 开箱即用的原生 Windows GUI agent，用户量在中文圈最大，装完就能演示「agent 点击被目标程序认成硬件事件」。输入路径（nut-js → SendInput）落在接管范围内，验证成本最低。
3. **pyautogui** —— 最朴素的脚本向搭档，也是很多 agent runner（含上面 Claude 的自建 runner）的实际底层。它同时是「自己写代码」一类用户的最小入口：一行 `pyautogui.click()` 就能眼见为实。

**明确排除**：browser-use / Skyvern（纯 CDP，无收益也无需）；Manus 类云端 agent（输入不在本机）。这些写进 README 的表格里当「不需要」行，避免用户误装。

---

## 2. 通用前置：搭一次，处处受益

三个搭档共用同一套前置流程（对应 README「最小用法」）：

1. 安装 Interception 驱动：`SkyUltra.exe` 面板 `⋯ → 一键安装内核驱动…`（需管理员，**首次装完重启 Windows**；离线包在 `skyultra/dist/driver/`）。
2. 运行 `SkyUltra.exe`，同意免责声明。
3. 打开面板第二行开关 **「内核虚拟 HID 输入」**（三项门槛就绪后才允许打开：OS build / 行级钩子 / 驱动四态 Ready）。R13a 已规划 CLI 一键入口 `skyultra/tools/skyultra.ps1`（纯客户端包装现有控制管道，协议零改动，见 [ux-plan.md](ux-plan.md) §2；截至本文档提交尚未实装）——落地后一键开关首选它，目前以面板开关 / 控制管道为准。
4. 之后照常跑 agent / 脚本，SkyUltra 自动接管带 `INJECTED` 标记的系统级合成输入，改由虚拟 HID 重发。

用控制管道开开关（Python，管道路径从注册表读，请求/响应都是单行 JSON）：

```python
import json, winreg

def skyultra(cmd: dict) -> dict:
    with winreg.OpenKey(winreg.HKEY_CURRENT_USER, r"Software\SkyUltra") as k:
        pipe = winreg.QueryValueEx(k, "ControlPipePath")[0]   # \\.\pipe\skyultra-<uuid>
    with open(pipe, "r+w") as p:                              # Windows 命名管道可直接 open
        p.write(json.dumps(cmd) + "\n"); p.flush()
        return json.loads(p.readline())

print(skyultra({"cmd": "mode", "mode": "vhid"}))    # 开虚拟 HID 接管
print(skyultra({"cmd": "vhid_status"}))             # 看中继计数 / 后端状态
# 用完：skyultra({"cmd": "mode", "mode": "off"})
```

> 不确定处如实标注：上面 `open(pipe)` 的写法与仓库自测客户端 `tools/control_pipe_test.py`（46 项断言）走同一协议，但**逐行 JSON 的一问一答时序**以该脚本为准；若你的管道客户端库不同（如 `pywin32`），以其为准。

**统一验证方法（每个搭档都一样）**：开着 `SkyUltraTester.exe` 开个靶区，让 agent/脚本发一次左键点击——

- 开关**关**：目标事件被分类为「🚨合成/告警」，探针里 `flags=0x01 [LLMHF_INJECTED]`、Raw Input `hDevice=0`；
- 开关**开**：分类为「✅硬件/放行」，`flags=NONE`、`hDevice=0x1004E`（真实 HID 设备）。

这是仓库已实测过的口径（验收 A34 / A35，见 `skyultra/verify/r6_A34_probe_mode_off.txt`、`r6_A35_probe_vhid_on.txt`），不需要重新造轮子。

---

## 3. 每个搭档的集成示例

### 3.1 Claude computer use（自建 Windows runner）

**思路**：API 侧用 Anthropic 的 computer use 工具定义；执行侧在 Windows 桌面跑一个自写的 runner——把模型返回的 `left_click` / `type` 等动作翻译成 `pyautogui` 调用（→ SendInput → 被 SkyUltra 接管）。截图用 `mss`。

```python
# claude_cu_runner.py —— 骨架示意（API 调用细节以官方 quickstart 为准）
import base64, io, mss, pyautogui
import anthropic

pyautogui.FAILSAFE = False          # 免得 agent 点到屏幕角落触发异常
client = anthropic.Anthropic()      # ANTHROPIC_API_KEY

def screenshot_b64():
    shot = mss.mss().grab(mss.mss().monitors[0])
    buf = io.BytesIO(); shot.save(buf, format="PNG")
    return base64.b64encode(buf.getvalue()).decode()

def run_action(a):                  # 模型每次返回一个 computer 动作
    if a["action"] == "screenshot":
        return screenshot_b64()
    x, y = a["coordinate"]
    if a["action"] == "left_click":  pyautogui.click(x, y)
    elif a["action"] == "right_click": pyautogui.right_click(x, y)
    elif a["action"] == "double_click": pyautogui.doubleClick(x, y)
    elif a["action"] == "type":      pyautogui.typewrite(a["text"])
    elif a["action"] == "key":       pyautogui.press(a["text"])
    elif a["action"] == "drag":
        pyautogui.moveTo(*a["start_coordinate"]); pyautogui.dragTo(*a["coordinate"], button="left")
    return None

# 主循环：messages 里带 computer 工具定义（display_width_px/height 与实际截图分辨率一致），
# 收到 tool_use → run_action(...) → 把结果作为 tool_result 发回。
```

- **收益**：目标程序（尤其查 `INJECTED` 标记 / Raw Input 的）看到的是硬件事件。
- **坑（如实）**：① 官方参考实现在 Linux 容器里用 xdotool，那条路线**没有** Windows 钩子可拦，别拿它当搭配对象；② 截图分辨率与坐标空间要一致，且 SkyUltra 的验收只在单屏 150% 缩放下做过（A43 🟡），多屏 / 缩放异常先查这个；③ 文档站部分区域不可达，API 版本以 `docs.claude.com` 为准。
- **验证**：跑 §2 的统一验证——让模型点一下靶区，Tester 里该事件应从「🚨合成」变「✅硬件」。

### 3.2 UI-TARS-desktop（开箱即用）

**思路**：零代码。装好 UI-TARS Desktop，选本地 computer operator，任务里让它操作任意桌面窗口即可；SkyUltra 在旁边静默接管。

1. 完成 §2 前置（驱动 + 开关）。
2. 安装并打开 UI-TARS Desktop（Windows 版），配置 UI-TARS / Seed 系列模型（其 quick-start 有本地 operator 与远程 operator 两条路线——**选本地 computer operator**，远程那条输入不在本机，SkyUltra 无效）。
3. 给任务，例如「打开记事本，输入 hello」。
4. 验证：先在 UI-TARS 之外用 §2 的方式让 Tester 分类一次确认 SkyUltra 生效；然后 UI-TARS 的每次点击都走同一通道。

- **收益**：中文圈用户量最大的原生 GUI agent；演示效果直接。
- **坑（如实）**：桌面 operator 的输入最终落到 `SendInput` 是基于其仓库依赖（`packages/ui-tars/operators/` 下的 `nut-js` 原生模块）与 nut-js 的 Windows 实现推断的——**建议首次搭配时先用 Tester 实测确认一次分类**（按 §2 口径，1 分钟的事）；若某动作走了非系统级通道（如直接 PostMessage），SkyUltra 会如实放行、不报错。

### 3.3 pyautogui（脚本向，最小入口）

**思路**：一行代码级搭配。pyautogui 在 Windows 上就是 `SendInput` / `mouse_event` / `keybd_event`（源码 `_pyautogui_win.py` 确认），全部会被接管。

```python
import pyautogui
pyautogui.FAILSAFE = False

pyautogui.click(960, 540)         # SendInput 左键 → SkyUltra 重发为虚拟 HID
pyautogui.typewrite("hello world")
pyautogui.hotkey("ctrl", "s")
```

配合验证脚本（点击后查管道状态，确认中继计数在涨）：

```python
from skyultra_pipe import skyultra   # §2 里的函数
before = skyultra({"cmd": "status"})
pyautogui.click(960, 540)
import time; time.sleep(0.3)
after = skyultra({"cmd": "status"})
print(before, after)                # 看 relay/合成事件计数变化（字段名以 status 实际返回为准）
```

- **收益**：所有现存 pyautogui / pydirectinput 风格脚本**零改动**获得「硬件事件」身份；这也是很多 agent runner 的底层，等于同时覆盖一类自建 agent。
- **坑（如实）**：`pydirectinput` 若配置成走 scancode 之外的通道行为一致；真正不受益的是不经过系统队列的方案（如某些游戏的驱动级读取、硬件外设盒子）。

---

## 4. 检索来源

- Anthropic computer use 参考实现（Linux 容器 X11+VNC / macOS quickstart 说明）：<https://github.com/anthropics/anthropic-quickstarts>（`computer-use-demo/README.md`，经 GitHub API 抓取）；文档：<https://docs.claude.com/en/docs/agents-and-tools/computer-use>
- OpenAI CUA sample app（Playwright 路线 + PyAutoGUI「real mouse and keyboard」路线）：<https://github.com/openai/openai-cua-sample-app>；官方指南：<https://platform.openai.com/docs/guides/tools-computer-use>
- browser-use（CDP REPL，纯浏览器）：<https://github.com/browser-use/browser-use>
- Skyvern（Playwright 兼容 SDK，纯浏览器）：<https://github.com/Skyvern-AI/skyvern>
- UI-TARS-desktop（原生 GUI agent，Windows/macOS；`packages/ui-tars/operators/` 含 `nut-js`）：<https://github.com/bytedance/UI-TARS-desktop>
- pyautogui Windows 实现（`SendInput` / `mouse_event` / `keybd_event`，源码 grep 确认）：<https://github.com/asweigart/pyautogui/blob/master/pyautogui/_pyautogui_win.py>
- AutoHotkey Send / SendPlay / SendEvent 行为差异：<https://www.autohotkey.com/docs/v2/lib/Send.htm>
- Manus（云端 VM 执行）：<https://manus.im/>

> 抓取说明：本机网络下 `platform.claude.com` 返回区域不可用页、`platform.openai.com` 文档 403、`raw.githubusercontent.com` 直连不稳，以上 GitHub 内容均改经 `api.github.com` 抓取确认；「UI-TARS 桌面 operator → SendInput」一环为依赖推断 + 建议实测，未逐行读 nut-js 源码。