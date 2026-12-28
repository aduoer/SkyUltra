# Hacker News · Show HN · draft

## Submission

- **Title**: `Show HN: SkyUltra – turn Windows synthetic input into real HID events` (68 chars)
- **URL**: https://github.com/aduoer/SkyUltra
- **Type**: URL submission (then post the first comment as the author)

### Author first comment (~450 words)

Hi HN — I built SkyUltra, a small Windows tray tool that makes synthetic mouse/keyboard input look like it came from real hardware.

The problem: desktop computer-use agents, RPA, and automation scripts on Windows mostly drive the machine through `SendInput` / `mouse_event` / `keybd_event`. Those events arrive with `LLMHF_INJECTED` / `LLKHF_INJECTED` set in low-level hooks, and Raw Input reports `hDevice = 0`. Any program that checks can tell the input is synthetic.

How it works: SkyUltra installs `WH_MOUSE_LL` / `WH_KEYBOARD_LL` hooks. When the "kernel virtual HID" switch is on, it swallows tagged synthetic events and re-emits them through the Interception kernel filter driver as a virtual HID device. From the target's point of view the event has `flags = NONE` and Raw Input reports a real HID device (`hDevice = 0x1004E` in our probe capture). Physical devices always pass straight through; if the virtual backend isn't ready, everything passes through unchanged. Mouse moves/buttons/wheel and keyboard (VK → USB HID usage) are relayed; media keys and IME/Unicode (`VK_PACKET`) are passed through untouched. There's a watchdog (1.5 s mouse / 3 s keyboard auto-release) and a physical-click/Esc reset.

The second half of "Show HN": the main program is written in Rattle — Anthropic's experimental language. Official Rattle only targets Linux; this was built with the community Open Rattle fork's `x86_64-windows` target. As far as we know it's the first desktop app written in Rattle that actually runs on Windows. The Win32 bridge (tray, panel, hooks, relay, driver runner) and a separate tester panel are Rust; no Cargo dependencies. The app is also an unofficial Windows re-implementation of a macOS tool called Skypro (MIT) — 63 acceptance items tracked, 51 verified.

What's honest about the limits:
- You need the Interception driver installed as admin, and a reboot after first install. The one-click installer hasn't been exercised end-to-end with a real UAC prompt on a clean machine yet.
- Binaries are unsigned (SmartScreen may complain).
- The "anti-capture window mirror" half of the original tool is degraded on Windows — `WDA_EXCLUDEFROMCAPTURE` windows read black in every cross-process capture path, so it only discovers/counts them. No mirror frames.
- No auto-updater (Rattle std has no TLS).
- Only fully verified on a single 150%-scaled display.
- Scope: browser-internal automation (Playwright/CDP, browser-use) never enters the OS input queue, so SkyUltra doesn't see it and isn't needed there. It's not targeting, injecting into, or modifying any specific software — please respect the terms of whatever you automate.

Repo: https://github.com/aduoer/SkyUltra (MIT) · Release v0.1.0: https://github.com/aduoer/SkyUltra/releases/tag/v0.1.0

I'd especially like to hear from people building desktop agents: is this a layer you'd actually use, and what breaks it first?

---

## 要点 / 标签

- HN 标签口径：Show HN、Windows、Rattle、Anthropic、HID、Interception、automation、computer-use、Rust
- 标题长度 68 字符（≤80）；正文约 450 词
- **措辞红线**：不写 "bypass anti-cheat" / "undetectable"；只描述技术事实（INJECTED flag、Raw Input hDevice）与边界；保留 "not targeting any specific software" 段
- 发布后：作者第一条评论自己顶上，给 2–3 条实测数据链接（见下）

## 配图建议

1. `skyultra/verify/panel_ready_zh.png`（双开关面板）
2. `skyultra/verify/wpM_19_tester_mode_off_synthetic.png` → `skyultra/verify/wpK_03_tester_real_driver.png`（开关前后分类对比；最好补一张 GIF）
3. 实测文本：`skyultra/verify/r6_A35_probe_vhid_on.txt`（`flags=NONE` / `hDevice=0x1004E`），可贴 raw GitHub 链接
4. Release 链接：https://github.com/aduoer/SkyUltra/releases/tag/v0.1.0
