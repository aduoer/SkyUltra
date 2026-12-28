# X / Twitter · draft（英文）

## 单条（≤280 字符，链接按 t.co 23 计）

> Synthetic clicks carry `LLMHF_INJECTED` in low-level hooks and `hDevice=0` in Raw Input — programs can tell.
>
> SkyUltra swallows them and re-emits through a virtual HID: `flags=NONE`, real HID device.
>
> Main program in Rattle, bridge in Rust. MIT.
>
> https://github.com/aduoer/SkyUltra

（267 字符，含 URL 按 t.co 23 计）

备选单条（更口语，257 字符）：

> AI agents click with SendInput — and every Windows program can tell. Built SkyUltra: a tray tool that relays synthetic input through a virtual HID so it arrives as a real hardware event (flags=NONE, real hDevice). Rattle + Rust, MIT. https://github.com/aduoer/SkyUltra

## Thread 草稿（7 条，每条 ≤280 字符）

**1/7**
Desktop computer-use agents, RPA and scripts on Windows all use `SendInput`. Those events arrive with `LLMHF_INJECTED` / `LLKHF_INJECTED` set, and Raw Input says `hDevice=0`. Any program that checks can tell it's not a real mouse. (1/7)

**2/7**
SkyUltra: low-level hooks swallow tagged synthetic mouse/keyboard events and re-emit them via the Interception kernel driver as a virtual HID device. Same SendInput click, before → after:
`flags=0x01 [LLMHF_INJECTED]` / `hDevice=0`
→ `flags=NONE` / `hDevice=0x1004E` (2/7)

**3/7**
Mouse moves, L/R/M buttons, wheel; keyboard via VK→USB HID usage. Media/volume and IME/Unicode (`VK_PACKET`) pass through. Physical input is never swallowed; backend not ready = pass through. Watchdog auto-releases stuck keys (1.5 s mouse / 3.0 s kbd). (3/7)

**4/7**
Plug it under whatever already drives the desktop: computer-use agents, AutoHotkey (SendInput mode), pyautogui, PowerShell scripts. Browser-internal automation (Playwright/CDP, browser-use) never enters the OS input queue — SkyUltra doesn't see it and isn't needed there. (4/7)

**5/7**
The fun bit: the main program is written in Rattle, Anthropic's experimental language. Official Rattle targets Linux only; this builds with the Open Rattle fork's x86_64-windows target. As far as we know, first Rattle desktop app on Windows. Win32 bridge + tester: Rust. (5/7)

**6/7**
Also a JSON-over-named-pipe control API (7 cmds) and a tester panel that shows 🚨 synthetic vs ✅ hardware live.
Honest limits: driver install = admin + reboot, one-click install not yet verified end-to-end on a clean box, unsigned binaries, mirror half degraded, no updater. (6/7)

**7/7**
It doesn't target, inject into, or modify any specific software — general-purpose, respect the ToS of what you automate. MIT.
Repo: https://github.com/aduoer/SkyUltra
Release: https://github.com/aduoer/SkyUltra/releases/tag/v0.1.0
Feedback wanted, especially from desktop-agent builders. (7/7)

---

## 要点 / 标签

- 标签 / hashtag：不要堆；1–2 个即可，如 `#Windows` `#RustLang`（5/7 可加 `#Rattle`）
- 长度：单条 267 字符（备选 257）；thread 每条 ≤280（最长 279）（发布前用编辑器再数一遍，链接按 t.co 固定 23 字符算）
- 口径：不写 bypass / anti-cheat / undetectable；保留 limitation 段与 ToS 提示
- 发 thread 时配图：1/7 可空或机制图，2/7 配开关前后对比（`wpM_19_tester_mode_off_synthetic.png` → `wpK_03_tester_real_driver.png`），5/7 可配 `panel_ready_zh.png`

## 配图建议

1. 主图：`skyultra/verify/panel_ready_zh.png`（双开关面板）
2. 对比图：`skyultra/verify/wpM_19_tester_mode_off_synthetic.png`（开关关，🚨合成/告警）→ `skyultra/verify/wpK_03_tester_real_driver.png`（Tester 真实驱动）
3. 证据：`skyultra/verify/r6_A35_probe_vhid_on.txt` 中 `flags=NONE` / `hDevice=0x1004E` 两行截图
4. Release 链接：https://github.com/aduoer/SkyUltra/releases/tag/v0.1.0
