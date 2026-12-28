# Reddit · draft（r/programming 或 r/Windows）

## 版本 A：r/Windows（偏工具 / 用户向）

**标题**：`I built a Windows tray tool that turns synthetic clicks (SendInput) into real HID events — SkyUltra, open source (MIT)`

**正文（~350 words）**：

Hi r/Windows,

I've been building **SkyUltra**, an open-source (MIT) Windows tray tool. It sits on low-level input hooks and, when its "kernel virtual HID" switch is on, swallows **system-level synthetic** mouse/keyboard events (the ones sent through `SendInput` / `mouse_event` / `keybd_event`) and re-emits them through the Interception kernel filter driver as a virtual HID device.

Why: these synthetic events carry `LLMHF_INJECTED` / `LLKHF_INJECTED` flags in low-level hooks and Raw Input reports `hDevice = 0`, so programs can tell they're not from a physical device. After the relay, our probe sees `flags = NONE` and a real HID device (`hDevice = 0x1004E`).

What's in it:
- Mouse moves, L/R/M buttons, vertical/horizontal wheel; keyboard via VK → USB HID usage (modifiers, extended keys included). Media/volume keys and IME/Unicode (`VK_PACKET`) pass through untouched.
- Physical input is never swallowed; if the virtual backend isn't ready, everything passes through.
- Watchdog: held virtual mouse buttons auto-release after 1.5 s, keyboard/modifiers after 3.0 s; physical click / Esc resets.
- A named-pipe control API (JSON lines, 7 commands) and a separate tester panel that classifies clicks as "synthetic" vs "hardware".
- It works with anything that drives Windows through OS-level synthetic input: desktop computer-use agents, AutoHotkey (default SendInput mode), pyautogui, PowerShell scripts calling user32. Browser-internal automation (Playwright/CDP) never touches the OS input queue, so SkyUltra doesn't see it and isn't meant for it.

Honest limitations:
- First-time driver install needs admin + a reboot. The one-click installer hasn't been verified end-to-end with a real UAC prompt on a clean machine yet.
- Unsigned binaries (SmartScreen may warn).
- The "anti-capture mirror" part is degraded on Windows — `WDA_EXCLUDEFROMCAPTURE` windows read black in cross-process captures, so it only discovers/counts them.
- No auto-updater. Full acceptance run only on a single 150%-scaled display.
- It's a general-purpose system tool: it doesn't target, inject into, or modify any specific software. Please respect the ToS of whatever you automate.

Fun detail: the main program is written in **Rattle**, Anthropic's experimental language — official Rattle only targets Linux, so it's built with the community Open Rattle fork's Windows target (Rust handles the Win32 bridge and the tester panel). It's also an unofficial Windows re-implementation of the macOS tool Skypro.

Repo: https://github.com/aduoer/SkyUltra · Release: https://github.com/aduoer/SkyUltra/releases/tag/v0.1.0

Happy to answer questions, especially from people doing desktop automation.

---

## 版本 B：r/programming（偏技术 / 语言向）

**标题**：`SkyUltra: a Windows desktop app in Rattle (Anthropic's experimental language) that turns synthetic input into real HID events`

**正文（~400 words）**：

I'd like to share two things in one project:

1. **A Windows app whose main program is written in Rattle.** Official Rattle only targets Linux; this uses the community Open Rattle fork's `x86_64-windows` preview target to build the main exe. The Win32 side (tray, panel, dialogs, low-level hooks, relay, driver runner) and a separate tester panel are Rust, compiled directly with `rustc` — no Cargo, no third-party crates. As far as we know it's the first Rattle desktop app that runs on Windows.

2. **What it does:** low-level hooks (`WH_MOUSE_LL` / `WH_KEYBOARD_LL`) swallow tagged synthetic input and re-emit it through the Interception kernel filter driver as a virtual HID device, so the target sees `flags = NONE` and a real Raw Input device instead of `LLMHF_INJECTED` + `hDevice = 0`. Physical events always pass through; media keys and IME/Unicode (`VK_PACKET`) pass through; a watchdog releases stuck virtual keys (1.5 s mouse / 3.0 s keyboard). There's a JSON-over-named-pipe control API and a tester that classifies events visually.

3. It's an unofficial Windows re-implementation of the macOS tool Skypro (MIT): 63 acceptance items, 51 verified, deviations documented item by item (e.g. `WDA_EXCLUDEFROMCAPTURE` windows can't be captured cross-process on Windows, so the mirror half is degraded to discovery/counting; no auto-updater because Rattle std has no TLS).

Honest gaps: driver install needs admin + reboot and the UAC install path isn't verified end-to-end on a clean machine yet; binaries are unsigned; full acceptance done on a single 150% display; only system-level synthetic input is affected (browser CDP automation never enters the OS input queue). It doesn't target, inject into, or modify any specific software.

Performance notes are in the repo too (R11): making the swallow gate event-driven took its latency from 26 ms (50 ms polling) to 0.2 µs; startup to a responsive control pipe went 98.2 → 20.5 ms; idle relay wakeups 30.2 → 2–2.6/s. Per-event end-to-end latency didn't improve much and the report says so.

Repo: https://github.com/aduoer/SkyUltra (MIT) · Release: https://github.com/aduoer/SkyUltra/releases/tag/v0.1.0

Feedback welcome — especially on the Rattle toolchain and on what desktop automation folks actually need.

---

## 要点 / 标签

- Subreddit 选择：r/Windows 版本偏「工具分享」，r/programming 版本偏「语言 + 技术」。**只挑一个发**，不要 crosspost 到多个子版（Reddit 反刷屏规则）。
- Flair 建议：r/Windows → `Software` / `Discussion`；r/programming → 无 flair 或 `Show and Tell`
- 口径：不写 bypass/detect/anti-cheat；保留 limitation 段；带 MIT 与 release 链接
- 字数：A ≈ 350 词，B ≈ 400 词

## 配图建议

1. `skyultra/verify/panel_ready_zh.png`（面板）
2. `skyultra/verify/wpK_03_tester_real_driver.png` + `skyultra/verify/wpM_19_tester_mode_off_synthetic.png`（开关前后对比；最好 GIF）
3. `skyultra/verify/wpI_02_gate.png`（门槛页，可选）
4. Release：https://github.com/aduoer/SkyUltra/releases/tag/v0.1.0
