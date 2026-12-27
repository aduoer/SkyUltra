# WP-R：GitHub 公开发布报告

> 线程 #34（发布）｜时间：2026-12-27 11:10–11:35（Asia/Shanghai）｜范围：整理 + 公开发布，**未改任何业务源码逻辑**。
> 发布后提交：`d69b6d6`（本报告 + README 的 Releases 小节）、`abe1a42`（LICENSE 改回纯 MIT 文本 + 根 `NOTICE` 说明）。远程树 237 文件 / 11.2 MB（此后只有本报告文字微调）。

## 1. 结果

- 仓库：<https://github.com/aduoer/SkyUltra> — **PUBLIC**，默认分支 `main`
- 账号：GitHub **aduoer**（id 97781138；`gh auth status` 已登录，Git 协议 ssh）→ remote `git@github.com:aduoer/SkyUltra.git`
- 仓库名：**SkyUltra**（发布前 `gh api repos/aduoer/SkyUltra` → 404，未被占用；备用名 `SkyUltra-Windows` 同样空闲，未使用）
- 首个提交：`1e26b49` · “Initial public release: SkyUltra — Windows port of Skypro (Rattle + Rust)” · **235 files, 39,983 insertions** · 11,731,318 B（11.2 MB）
- 后续提交：`d69b6d6`（WP-R 报告 + README Releases 链接）、`abe1a42`（LICENSE 纯 MIT + NOTICE）→ 远程 HEAD `abe1a42`，237 文件
- 提交身份（仓库级 git config）：`aduoer <97781138+aduoer@users.noreply.github.com>`（全局的 A / qq 邮箱未动）
- Release：**v0.1.0**（tag 指向 `1e26b49`）→ <https://github.com/aduoer/SkyUltra/releases/tag/v0.1.0>
  - asset `SkyUltra-v0.1.0-win64.zip`（1,293,164 B；sha256 `12e92245fbf4ee7aab70640c988f00b3d50ad2eca54c5dbc27b04242e12c9cec`）= `skyultra/dist/` 去掉 `.pdb` 的打包

## 2. include 清单（235 文件 / 11.2 MB）

| 路径 | 文件数 | 内容 |
|---|---:|---|
| `README.md` `LICENSE` `.gitignore` | 3 | 本轮新写（根目录） |
| `docs/` | 31 | spec 6 + plan 25（含 round1 / round2 报告） |
| `skyultra/README.md`、`skyultra/build.sh` | 2 | 开发向说明 + 构建入口 |
| `skyultra/src/` | 50 | 18 个 `.rt` + winbridge `.rs` + tester `.rs` + `tester/build.sh` |
| `skyultra/scripts/` | 2 | `install_vhid.ps1` / `uninstall_vhid.ps1` |
| `skyultra/tools/` | 7 | Python / PowerShell 辅助脚本（`__pycache__` 已排除） |
| `skyultra/dist/` | 8 | SkyUltra.exe / winbridge.dll / SkyUltraTester.exe / scripts×2 / driver×3（`.pdb` 已排除） |
| `skyultra/verify/` | 132 | 49 张 png + 83 个 txt/log/json/cs 证据 |

- 最大单文件 2,246.9 KB（`verify/wpM_22/23_A48_*_skypro_shot.png`）；其次 `SkyUltra.exe` 1,188 KB；无单文件 > 100 MB；总量 11.2 MB（< 50 MB）。

## 3. exclude 清单（写进 `.gitignore`，`git check-ignore -v` 8 个目录均命中）

| 目录 | 本地大小 | 原因 |
|---|---:|---|
| `reference/` | 778 MB | 上游 Skypro 克隆 + 本地 .NET SDK |
| `rattle-probe/` | 271 MB | Open Rattle 探针包与笔记 |
| `probes/` | 1.6 MB | 解包 Interception、驱动探针、带本机路径的日志 |
| `experiments/`（根） | 221 MB | 早期探针 |
| `.alma-snapshots/` | 644 MB | 本机个人助手快照（绝不发布） |
| `skyultra/toolchain/` | 136 MB | rattle.exe 52 MB + rattle_host.dll 54 MB + lib |
| `skyultra/experiments/` | 2.3 MB | 实验 .exe/.dll/.pdb |
| `skyultra/src/tester/tmp/` | 4.6 MB | tester_tests.exe + .pdb |
| 通配 | — | `*.pdb`（`dist/SkyUltraTester.pdb` 1.6 MB）、`*.exp`、`__pycache__/`、`*.pyc`、`.alma/`、Thumbs.db 等 |

## 4. 脱敏（只改可发布的文本，不动业务源码）

扫描：`grep`（匹配 `Users` + 分隔符 + 单字母本机用户名，含 `/` 与全小写变体，覆盖 `skyultra docs`）→ 36 处 / 11 个文件；另 `docs/spec/06-windows-mapping.md:94` 有 `<主机名>\<用户名>`。

改动的 14 个文件：

- `docs/spec/06-windows-mapping.md`（主机名 + 用户名）
- `docs/plan/acceptance-status.md`、`docs/plan/round2/wpC-report.md`、`docs/plan/round2/wpM-acceptance-pass-report.md`
- `skyultra/verify/r6_session.log`、`r8_A18_session_zh.log`、`r9_control_pipe.txt`、`wpk_real_driver_session.log`、`wpM_r7_session.log`
- `skyultra/verify/r8_control_pipe_46.txt`、`wpM_A53_control_pipe_46.txt`、`wpM_final_control_pipe_46.txt`
- `skyultra/verify/wpM_A28_inspect_windows.json`、`wpM_A33_inspect_windows_with_tester.json`

替换规则：

1. `C:\Users\<用户名>\…`（含 `/` 分隔、全小写、JSON 双反斜杠形式）→ `C:\Users\<user>\…`
2. `<主机名>\<用户名>` → `<HOSTNAME>\<user>`
3. `inspect_windows` 输出里的 `"owner":"…"`（本机桌面窗口标题，含其他 App 与一个聊天窗口标题）→ `"owner":"<redacted>"`：4 个 control-pipe 文本 + 2 个 wpM json（6/7/7 与 6/7/7 处）
4. 3 个非 UTF-8 文件（`r8_control_pipe_46.txt`、`wpM_A53_…`、`wpM_final_…`，ISO-8859 风格、CRLF）用 latin-1 字节保真替换

复查与未发现问题：

- 复查 `grep`：`Users\<用户名>`、`<主机名>`、原窗口标题均 **0 命中**；2 个 json 仍可 `json.load`（7 windows，owner 全 `<redacted>`）
- 邮箱：0；token/key（`ghp_` / `github_pat_` / `sk-` / `AKIA` / `PRIVATE KEY`）：0
- 3 个 dist 二进制 grep `Users\<用户名>` / `<主机名>`：0 命中
- 保留未改：`D:\Programming\Code\SkyUltra`（项目根路径，不具身份性）、`~/.config/alma/scratch`（`rattle-cheatsheet.md`，只有 `~`）、源码里的测试夹具假名（`C:\Users\alice|me|x`、`wpc-..`）、`skyultra/README.md` 的「本机环境提示」段落

## 5. LICENSE / 归属处理

- 根 `LICENSE`（新写）：**纯 MIT 文本**（= `reference/Skypro/LICENSE` 原文），**保留原版权行** `Copyright (c) 2026 tu95 (original Skypro, macOS)`，加本移植版权行 `Copyright (c) 2026 aduoer (Windows port: SkyUltra)`。最初版本在 LICENSE 里夹了一段说明，GitHub 许可证识别因此给 `NOASSERTION` → 改为纯文本，说明移到根 `NOTICE`（独立非官方 Windows 复刻、与原作者无关亦未获背书、参考来源清单），README「许可证」小节指向 NOTICE。复查 `gh api repos/aduoer/SkyUltra --jq .license.spdx_id` → **MIT**。
- 根 `README.md` `参考来源 / Credits` 表写明：原版 tu95/Skypro（MIT）、PR #17、anthropics/rattle、openrattleorg/rattle、oblitum/Interception；并明说「照规格重写、不是 fork」。
- `docs/spec/`、`docs/plan/`、`skyultra/README.md`：原样保留（仅第 4 节脱敏）。
- 第三方 Interception v1.0.1 zip 按官方 release 原样随 dist 分发（哈希钉扎，未改包）。

## 6. 实跑命令与结果

| # | 命令 | 结果 |
|---:|---|---|
| 1 | `gh auth status` | Logged in to github.com account **aduoer** (keyring)，ssh |
| 2 | `gh api repos/aduoer/SkyUltra` | 404 Not Found（名字空闲） |
| 3 | 隐私 grep 扫描 | 见 `4（36 处 / 11 文件 + 主机名 1 处） |
| 4 | python 脱敏（utf-8 两轮 + latin-1 一轮） | 改动 14 文件；复查 0 命中 |
| 5 | `git init -b main` + `git config user.name/email` + `git add -A` | `git status --short` → 235 个 `A` |
| 6 | `git check-ignore -v`（8 个排除目录） | 8 条规则各自命中 `.gitignore` |
| 7 | `git ls-files` 统计 | 235 文件；11,731,318 B；最大 2,246.9 KB |
| 8 | `git ls-files` 审计（pdb/pycache/tmp/toolchain/reference/probes…） | 只有 `dist/` 下 5 个预期 exe/dll/zip |
| 9 | 密钥扫描（`git ls-files -z | xargs -0 grep -lE …`） | 0 |
| 10 | `git commit` | `1e26b49`（235 files, 39983 insertions） |
| 11 | `gh repo create SkyUltra --public --source . --remote origin --push --description …` | https://github.com/aduoer/SkyUltra ；`* [new branch] main` |
| 12 | `gh repo view --json url,visibility,defaultBranchRef` | `visibility: PUBLIC`，`defaultBranchRef.name: main` |
| 13 | `curl -s -o /dev/null -w '%{http_code}' api.github.com/repos/aduoer/SkyUltra`（匿名） | **200**（公开可见） |
| 14 | `gh api repos/aduoer/SkyUltra/contents --jq '.[].name'` | .gitignore / LICENSE / README.md / docs / skyultra |
| 15 | python zipfile 打包 `dist/`（去 .pdb） | 1,293,164 B；sha256 `12e92245…cec` |
| 16 | `gh release create v0.1.0 <zip> --target main …` | https://github.com/aduoer/SkyUltra/releases/tag/v0.1.0 |
| 17 | `gh release view v0.1.0` | draft=false；asset `SkyUltra-v0.1.0-win64.zip` 1,293,164 B |
| 18 | `git ls-remote origin HEAD` / `--tags` | 均为 `1e26b49`（tag `v0.1.0`） |
| 19 | `gh api repos/aduoer/SkyUltra --jq .license.spdx_id` | `MIT`（纯 MIT 文本 + NOTICE 之后） |
| 20 | `git ls-tree -r origin/main`（审计） | 237 文件；无 toolchain/reference/probes/.pdb/__pycache__/tmp；顶层 .gitignore LICENSE NOTICE README.md docs skyultra |

## 7. 未检查 / 遗留

- 未在另一台干净机器 clone 后重跑 `./build.sh`（需自取 Rattle 工具链，并需 `DRIVER_ZIP_SRC=$PWD/dist/driver/Interception.zip`）；README 的获取步骤是照 Open Rattle 文档整理的，本轮未实走 bootstrap。
- 未逐张肉眼看 49 张 verify png 是否有意外入镜（脱敏只覆盖文本）。
- `docs/plan/final-delivery.md` 有一行**原本就存在**的乱码（非本轮引入），未改。
- 仓库 About/description 已通过 `gh repo create --description` 设定；未加 topics、未配 GitHub Actions。
- 若要改仓库名 / 描述 / 可见性：`gh repo edit aduoer/SkyUltra …`。
