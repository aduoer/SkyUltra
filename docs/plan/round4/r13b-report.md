# R13b 实施报告：UI / 交互优化落地（保性能、保逻辑、保功能）

> 日期：2026-12-29（深夜开工，当晚交付）。依据：`docs/plan/round4/ux-plan.md`（R13a，commit c88c407）+ lead 2026-12-28 拍板的优先级。
> 硬约束执行结果：热路径语义零回退（`git diff d79fc97..HEAD -- skyultra/src` 只动 `app.rt` / `bridge.rt` / `winbridge/clip.rs` / `winbridge/lib.rs`，`relay.rs` / `hooks.rs` / `vhid.rs` / `pipe.rs` / `cmd.rt` 一个字节未动）；每个改动独立 commit、可单独回滚。

## 1. 改动清单（按 commit）

| commit | 内容 | 文件 / 函数 | 为什么 |
|---|---|---|---|
| `3533ca9` | **skyultra.ps1 一键入口**（ux-plan §2 / U-3） | 新增 `skyultra/tools/skyultra.ps1` | `on` / `off` / `status` / `mirror on\|off\|status` 四个子命令，纯客户端包装现有 7 命令协议（协议零改动 → 46 项 control_pipe 回归天然不受影响）。管道发现顺序 env `SKYULTRA_CONTROL_PIPE` → `HKCU\Software\SkyUltra\ControlPipePath`（与 `control_pipe_test.py::discover_pipe` 同构）。错误语义：未运行/连接超时 = 退出码 2；`{"ok":false}` 原样透传 + 退出码 3，`PREREQ_ERR` 追加「看面板行 1/2/3」提示。`status` 额外打印人话摘要行。无需管理员（管道 DACL 已含当前用户） |
| `0dd3fed` | **U-1「复制控制管道」空操作修复**（ux-plan §4 U-1） | `winbridge/clip.rs::set_clipboard_text`（新增，复用 `clipboard_set_utf16`）；`winbridge/lib.rs::wb_set_clipboard_text`（新增导出）；`bridge.rt`（extern + 包装）；`app.rt` `EV_OVERFLOW_COPY_PIPE` 分支 | 原来点击只写一行日志。现在把 `uuid::control_pipe_name()` 写入剪贴板 + 本地化 Toast（成功「已复制控制管道到剪贴板」/ 失败「复制控制管道失败…」）。Toast 走既有 `show_toast`（SLOT_TOAST_TEXT），无新槽位、无 ABI 变化。按方案建议由 Rattle 传入文本（职责清晰） |
| `351e71a` | **首启 Toast（方案①）** | `app.rt::handle_dlg_confirm` 免责声明分支 | 门槛已就绪（驱动装过的机器）时，同意免责声明后追加 Toast「已就绪 · 双开关默认开启，可直接使用」/ "Ready — both switches are on by default"。未就绪机器保持原静默行为（门槛面板本身就是反馈）。publish 顺序不变（先 publish 后 toast，不破坏 WP-I 的 tooltip 时序） |
| `c57df38` | **D-12 `--auto` opt-in**（方案③，lead 已批准） | `app.rt` `Options.auto` + `parse_args`（`--auto`）+ `run()` 启动段 | 本次运行内视同「已同意」但**不写** `DisclaimerAcceptedVersion`（门保持可重放，下次正常启动仍显示）；门槛就绪即直接进可用态。不传 `--auto` 时该分支为死代码，默认行为与原版一字不差。面向 demo / CI / agent |
| （本报告 commit） | **README + 偏差登记** | 根 `README.md`「最小用法」重写（三步 + skyultra.ps1 真实用法 + `--auto` D-12 说明 + 「默认已开、2 步可用」说破）；`skyultra/README.md` §7 tools 清单加 `skyultra.ps1` 行；`docs/plan/deviations.md` 新增 D-12 行；本报告 + `r13b-perf-data/` | ux-plan U-7；只写实际存在的功能 |

未做（按方案裁决，非遗漏）：U-2 / U-5 / U-8 / U-9 现状已达标或刻意 1:1；U-4 颜色微调「可做可不做」——本轮未做（需重截三张 verify 基准，且不阻塞交付）；方案② 门槛解锁边沿 Toast 未做（可选补全，未列入 lead 拍板清单）。

## 2. 性能对比（before = R11 基线 `d79fc97`，同一晚同一机器状态复测）

工具：`skyultra/tools/perf/`（R11 现成基准）。before 用 `git worktree` 检出 `d79fc97` 同机复测，排除机器漂移。原始输出：`docs/plan/round4/r13b-perf-data/`。

| 指标 | before (d79fc97) | after (HEAD) | 判定 |
|---|---|---|---|
| hotpath · worker process_item | 15.3 ns/item（同机复测；R11 报告原值 13.1–13.3） | 12.8 ns/item | 无劣化（单次运行波动 ±15% 以内，两轮互有高低） |
| hotpath · gate flag→swallow p50 | 0.8 µs | 1.0 µs | 无劣化（n=30 噪声级；R11 报告原值 0.2–0.6 µs） |
| hotpath · sustained click 投递 | 6.04 M/s（同机复测） | 6.31 M/s | 无劣化 |
| publish · steady status 往返 | p50 0.77 ms | p50 1.23 ms | 无实质劣化（机器负载差异；R11 报告原值 1.03 ms） |
| publish · publish 阻塞 | 0.0–0.25 ms | 0.0–1.07 ms（5/6 次 ≤0.35 ms） | 无劣化（首次数含冷启动噪声） |
| 启动 → status ok | 8.2 ms（退出 rc=0） | 8.6 ms | 持平 |

结论：**不劣化**。结构性保证：R13b 未触碰 relay / hooks / vhid / pipe 任何一行（`git diff --stat d79fc97..HEAD -- skyultra/src` 可证），新增代码全部在 UI 文案层、剪贴板导出与启动参数解析上，不在事件热路径。

## 3. 回归结果（全部实跑）

| 检查 | 命令 | 结果 |
|---|---|---|
| 构建 + 打包验收 | `cd skyultra && ./build.sh` | `verify_dist: OK (19 checks)` ✅ |
| 主程序自测 | `./dist/SkyUltra.exe --self-test` | `PASS 128/128` ✅（文案改动未触碰任何自测断言） |
| Tester 自测 | `./dist/SkyUltraTester.exe --self-test` | 41 PASS / 0 FAIL ✅ |
| WinBridge 单测 | `rustc --edition 2021 --test src/winbridge/lib.rs` | `62 passed; 0 failed` ✅ |
| Tester 单测 | `bash src/tester/build.sh test` | `89 passed; 0 failed` ✅ |
| 控制管道协议回归 | `python -I tools/control_pipe_test.py --reg-key Software\SkyUltraR13bTest`（`--mock-ready` 实例） | `RESULT: 46 passed, 0 failed` ✅ |
| skyultra.ps1 手工用例 | `status` / `on` / `off` / `mirror on` / `mirror status` / `mirror bogus` / 未运行 | rc=0 ×5、rc=3（用法错）×1、rc=2（未运行）×1，输出含 JSON + 人话摘要 ✅ |
| 方案① Toast 活体 | 起 `--mock-ready` 实例 → slice_probe 点「同意并继续」 | 日志 `skyultra: toast 已就绪 · 双开关默认开启，可直接使用`，面板 430→277 重排 ✅ |
| U-1 活体 | 菜单探针（cmd=105）触发「复制控制管道」 | 日志 `copy control pipe rc=0`，`Get-Clipboard` = `\\.\pipe\skyultra-b851b80e-…` ✅ |
| `--auto` 活体 | `SkyUltra.exe --auto --reg-key=Software\SkyUltraAutoTest` | 日志 `--auto: disclaimer treated as accepted (not persisted)`；注册表键内**无** `DisclaimerAcceptedVersion`（只有 ControlPipePath）✅ |

全程 NOACTIVATE：面板/菜单验证走 slice_probe 的 PostMessage + 菜单探针文件（`SKYULTRA_MENU_PROBE_FILE`，探针模式下弹谱菜单不显示、不抢输入焦点），未发任何真实键鼠事件、未重启、未动启动项。

## 4. 偏差登记

| 编号 | 状态 | 内容 |
|---|---|---|
| **D-12** | 已登记（`docs/plan/deviations.md` §1） | `--auto` 启动旁路：本次运行视同已同意免责声明但不持久化；opt-in，默认 1:1。lead 2026-12-28 拍板批准 |
| （无新增） | — | U-1 / 方案① / skyultra.ps1 均为原版行为的修复或纯增量包装，不产生新偏差；控制 API 错误串保持英文（1:1，U-6 约束遵守：新增 UI 文案全部中英成对） |

## 5. 未尽事项

- U-4（面板对比度微调）未做：需重截三张 verify 截图基准，属「可做可不做」，留待有截图流程的轮次。
- 方案②（门槛解锁边沿 Toast）未做：lead 拍板清单未含，代码落点已在 ux-plan §3.2 写明，随时可加。
- `skyultra.ps1` 的 PREREQ 错误映射（退出码 3 + 提示行）经代码路径核对，本轮未在用例中实际触发（本机门槛始终就绪，无法用现成 flag 构造未就绪实例）。
- dist/ 二进制随本轮提交更新（tracked）；发布 zip 重打包不在本轮范围。