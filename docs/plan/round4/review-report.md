# R13c · 独立监督审查报告：R13 的 UX 方案与 UI 改动

> 审查人：R13c（隔离视角监督线程）。日期：2026-12-29 01:30–02:00（Asia/Shanghai）。
> 审查对象：R13a `c88c407`（ux-plan）+ R13b `3533ca9` / `0dd3fed` / `351e71a` / `c57df38` / `1c9f0ad`。
> 基线：`d79fc97`（R11）。方法：不信实施者报告，全部回归在最终 HEAD 上亲自复跑；性能自跑 `run_hotpath.sh` 两次并对照 R11 存档与 R13b 自己的 before/after。

## 0. 一句话结论

**通过，可发布。** R13b 五个 commit 范围克制（388 行，热路径五文件 `relay.rs`/`hooks.rs`/`vhid.rs`/`cmd.rt`/`pipe.rs` 一个字节未动），全部回归在 HEAD 复跑全绿，`--auto` 严格 opt-in、默认 1:1 经 diff+活体双重确认。**打回 1 项**：README 第 73 行 JSON 转义写坏（照抄会失败，见 §2）。

## 1. 结论表

| 审查项 | 判定 | 证据（全部本人实跑于最终 HEAD `1c9f0ad`） |
|---|---|---|
| 1. 性能回退 | ✅（附测量学警示 ⚠️） | `git diff 5f0556a..HEAD` 确认热路径文件零改动；自跑 `tools/perf/run_hotpath.sh` ×2：gate mean 0.4 µs（vs R11 存档 0.2、R13b before 1.1）、batch 14.1/14.3 ns（vs 13.3）、enqueue 83–87 ns（vs 存档 44.9、R13b before 42 / after 68）、flood 4.3–5.6 M/s（vs 7.9 / 6.1 / 6.3）。**同一份代码在不同时段跑出的数字带宽 ≥2×**（R13b 未动代码前的 before 也和 R11 存档差 2×），故判定只看「同机同晚 before/after」：R13b 的 after/before 互有高低、在噪声带内 → 无回退。⚠️ R11 perf-report 的绝对值（0.2 µs、44.9 ns）在当前机器状态下不可复现，后续轮次引用性能数字必须附「同机同晚对照」，不要跨时段比绝对值 |
| 2. 回归真实性 | ✅ | HEAD 复跑：`./build.sh` → `verify_dist: OK (19 checks)`；`SkyUltra.exe --self-test` → `PASS 128/128`；`rustc --test src/winbridge/lib.rs` → `62 passed; 0 failed`；`control_pipe_test.py --reg-key Software\SkyUltraR13cRev2`（独立 reg-key + `--mock-ready`）→ `46 passed, 0 failed`。与 R13b 报告 §3 数字一致 |
| 3. 逻辑/功能不变 | ✅ | 逐 commit diff：`decide_mouse_hook`/`decide_keyboard_hook`/`swallow_enabled`/`cmd.rt` 7 命令语义未动（文件级零改动）；`EV_OVERFLOW_COPY_PIPE` 只加剪贴板+Toast，决策分支不动；新文案全部 `localization::s(lang, zh, en)` 中英成对（与 app.rt:348/388/476 既有模式一致）；`panel.rs`/`ui.rs`/`texts.rt` 未动 → 372 宽系（`PANEL_W=372`）与三态高度天然不变 |
| 4. 交互深度 | ✅ | 见 §3 终评。R13a 无过度设计（U-2/U-5/U-8/U-9 正确判「现状达标不动」，R13b 未重复改动）；「复制控制管道空操作」是真缺陷修复（原 `app.rt:627` 只写一行日志，已核实） |
| 5. 偏差账 | ✅ | D-12（`--auto`）已按 deviations.md §1 表格格式登记（编号/原版行为/Windows 做法/裁决依据/受影响验收/现状六列齐全，注明 lead 拍板与 opt-in）；其余改动（U-1 修复、方案① Toast、ps1 包装）均为修复或纯增量，不产生新偏差——本审查认可该判断 |

## 2. 打回清单（1 项，文案级）

**❌ `README.md:73` 的 JSON 转义被写坏**（`1c9f0ad` 引入）：

- 现状：`` `'{\"cmd\":\"mode\",\"mode\":\"vhid\"}'` ``——PowerShell 单引号内 `\"` 是字面反斜杠+引号，照抄发出的 JSON 是 `{\"cmd\":…}`，服务端会回 `invalid json`。
- 改前（`f9c481b` 原文）是对的：`'{"cmd":"mode","mode":"vhid"}'`。
- **应该怎么改**：把第 73 行两处 `\\\"` 还原为裸 `"`（即恢复 `'{"cmd":"mode","mode":"vhid"}'` / `'{"cmd":"mode","mode":"off"}'` 写法），其余不动。一行修复，不需重跑回归（纯文档）。

## 3. 交互路径终评

- **路径 B（装过驱动，宣传主路径）**：运行 → 同意 → 可用 = **2 次主动点击**，且方案① Toast 给出明确「已就绪」反馈。已到合理下限。
- **路径 A（干净机器）**：解压运行 → 同意 → 一键安装 → UAC → 重启 = 3 次点击 + 2 个系统硬边界（UAC、D-06 重启）。剩余步骤全部是平台不可压缩项（R13a §1 硬边界清单核实无误）。
- **日常开关**：CLI 0 击（`skyultra.ps1 on/off`，实测 rc 语义正确：成功 0 / 未运行 2 / 用法错 3）、托盘右键 1 击。
- **还能砍吗**：不值得。唯一剩的候选是「同意也自动化」，R13a 已正确论证其破坏 F1 仪式感、收益只有 1 击。交互深度这条线到此收工。

## 4. 重点核验（lead 指派的三件事）

1. **skyultra.ps1 未碰协议**：`3533ca9` 只新增 1 个 ps1 文件（`git show --stat` 核实），`cmd.rt`/`pipe.rs` 零改动；HEAD 上 46/46 全绿；ps1 活体五例（status/on/off/mirror status/未运行 rc=2）输出与退出码全部符合 §2.3 设计。
2. **U-1 走现成模式**：`wb_set_clipboard_text`（lib.rs）→ `clip::set_clipboard_text` 复用私有 `clipboard_set_utf16`，与 `wb_copy_logs_tail` 同构；无新线程、无新分配常驻（单次 `encode_utf16().collect()`，仅菜单点击时执行，不在热路径）；≤4096 字节护栏；Toast 无 DLL 侧硬编码、由 Rattle 传本地化文案——符合方案建议。
3. **D-12 opt-in**：`Options.auto` 默认 false；`--auto` 分支在 `run()` 中 `opts.auto &&` 短路，不传时是死代码；活体测试（新 reg-key `Software\SkyUltraR13cAuto`）确认注册表只写了 `ControlPipePath`、**无** `DisclaimerAcceptedVersion` → 门可重放，默认 1:1 成立。

## 5. 对 R13a 方案本身的评价

证据密度高（每条事实带文件:行号，抽查 5 条全部属实：`app.rt:627` 空操作、`TIMER_MS=1200`、双开关默认全开 `load_prefs`、`PREREQ_ERR` 英文写死、`dialog_confirm_is_disclaimer` 分支隔离）。「今晚必做/可做/不做」三档划分正确，实施者完全按档执行、无范围蔓延、无对已达标项（U-2/U-5）的重复改动。无过度设计。

## 附：本次审查跑过的命令

```
git log/diff/show（R13a、R13b 全部 commit 逐个 diff 审查）
cd skyultra && ./build.sh                                    → verify_dist: OK (19 checks)
./dist/SkyUltra.exe --self-test                              → PASS 128/128
./dist/SkyUltraTester.exe --self-test                        → rc=0
rustc --test --edition 2021 src/winbridge/lib.rs             → 62 passed; 0 failed
SkyUltra.exe --mock-ready --reg-key=…R13cRev2 + control_pipe_test.py → 46 passed, 0 failed
tools/perf/run_hotpath.sh ×2 + 对照 r13b-perf-data/ 与 round3/perf-data/
skyultra.ps1：status/on/off/mirror status（rc=0）、bogus pipe（rc=2）
--auto 活体：注册表无 DisclaimerAcceptedVersion（Software\SkyUltraR13cAuto，用后已删）
```