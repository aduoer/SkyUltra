# WP-J · 修复 O-1（install_vhid.ps1 验签 bug）+ 两脚本静态复核

> 线程：R4 · 修复 install_vhid.ps1 的验签 bug（O-1）与脚本复核
> 日期：2026-12-27。非 git 仓库，无分支 / commit / PR。
> 改动文件（仅这两个）：`skyultra/scripts/install_vhid.ps1`（243 → 316 行）、`skyultra/scripts/uninstall_vhid.ps1`（169 → 183 行）；本报告为新增文档。
> 未动任何其它源码 / 构建产物 / dist / 系统状态。

---

## 1. 根因（已复核）

- 官方 Interception v1.0.1 zip（`sha256 = AD038963D6413055765128B0B931F6E765147C9916DBA79E65D872B261F9AF10`，与本机 `probes/vhid/dl/Interception.zip` 实测一致）内**没有任何 `.sys` 文件**：`probes/vhid/extracted/Interception` 只有 `command line installer/install-interception.exe`、`library/x64|interception.{dll,lib}`、`library/x86/…`、`library/interception.h`、`licenses/*.pdf|txt`、`samples/x86/*.exe|dll`。
- `Get-AuthenticodeSignature` 实测（只读）：包内所有 `.dll`/`.exe`（`library/x64/interception.dll`、`command line installer/install-interception.exe` 等）全部 **NotSigned**；已安装的 `C:\Windows\System32\drivers\keyboard.sys`、`mouse.sys` 为 **Valid**（CN=Francisco Lopes da Silva, C=BR）。
- 旧脚本在 `verify-binaries` 对 `interception.dll` 调 `Assert-ValidSignature` 要求 `Valid` → 必然抛错，这就是 O-1（阻塞 A17）。

## 2. 改了什么

### 2.1 `skyultra/scripts/install_vhid.ps1`

1. **验签规则改为「dll / 安装器记录状态，`.sys` 强制 Valid」**（`:77-103`）：
   - `Get-AuthenticodeStatus`（`:77`）：取 `Get-AuthenticodeSignature … .Status.ToString()`。
   - `Assert-ValidSignature`（`:82`）：语义不变，必须 `Valid`。
   - `Confirm-RecordableSignature`（`:92`）：只接受 `Valid` 或 `NotSigned`（官方 v1.0.1 现状）；其它状态（如 `HashMismatch`——已签名文件被改）仍直接 `throw`。
2. **`verify-binaries` 段**（`:208-241`）：
   - `x64/interception.dll`、`x64/install-interception.exe` 改用 `Confirm-RecordableSignature`；状态写入 `$signatureStatus` 并在日志打印（`NotSigned (recorded; integrity anchored by pinned archive SHA-256 <实际哈希>)`）。
   - 完整性兜底仍是前置的 zip 钉扎哈希（`verify-archive` 段未改；实际哈希写 `archiveSha256`）。`fileHashes`（dll / installer 的 SHA-256）照旧写。
   - 压缩包内若有 `interception.sys` → 仍要求 `Valid`（`Assert-ValidSignature`）。
   - 压缩包内**没有** `interception.sys`（本包就是）→ 保留原 `Write-Warning`（措辞改为指向已安装的 `.sys` 文件）。
   - 新增：检查已安装的 `%SystemRoot%\System32\drivers\{keyboard,mouse,interception}.sys`，**存在即要求 Valid**（本机实测 keyboard/mouse 为 Valid，interception.sys 不存在 → `NotPresent`）；结果记入 `$driverSysStatus`。
3. **manifest**（`:105-113` 新增 `Write-ManifestFile`，`:249-264`）：
   - 新字段 `signatureStatus = { x64/interception.dll: NotSigned, x64/install-interception.exe: NotSigned }`、`driverSysStatus = { keyboard.sys: …, mouse.sys: …, interception.sys: … }`。
   - 原有字段（`installedAtUtc / preExistingInterception / archiveSha256 / installDir / version / fileHashes`）不变；原子写（`.tmp` + `Move-Item -Force`）逻辑抽到 `Write-ManifestFile`，行为不变。
   - 为兼容旧消费方，key 名仍沿用原来的 `x64/interception.dll`、`x64/install-interception.exe`（v1.0.1 包内 installer 实际位于 `command line installer/`；仓库内无代码读取 `fileHashes` 的 key，属历史命名，未改名）。
4. **`install-driver` 段**（`:266-288`）：
   - 仅在 `preExistingInterception=false` 时跑 `install-interception.exe /install`（同前）。
   - 安装器退出码 0 后：确认 `System32\drivers\keyboard.sys`、`mouse.sys` 已被放下且 `Assert-ValidSignature` = Valid（缺失只 Warning + `NotPresent`，不抛错——最终就绪判据仍是调用方 fresh probe），把结果写回 `driverSysStatus` 并重写 manifest（第二次原子写）。
   - 日志文案由「Installing signed Interception kernel filter driver...」改为「Installing Interception kernel filter driver via the zip-verified installer...」（dll/安装器本身 NotSigned，措辞不再说 signed）。
5. 小修：`-LocalZipPath` 非空但文件不存在时（`:160-162`）先 `Write-Warning` 再回落到下载（原为静默回落）。
6. 顶部 `.DESCRIPTION` 注释（`:13-19`）同步新的验签语义。
7. 未改：stage 名与顺序（`unknown, download, verify-archive, extract, verify-binaries, copy, manifest, install-driver, done`，仍与 `winbridge/driver.rs` 的 `INSTALL_STAGES` 对齐）；`-ExpectedSha256` 参数校验；离线优先/`-TimeoutSec 60`；哈希通过后才建 `%ProgramFiles%\Skypro\driver`；`%ProgramData%\Skypro` 提前建；结果 JSON 原子写与退出码；`preExisting` 检测逻辑。

### 2.2 `skyultra/scripts/uninstall_vhid.ps1`

1. **manifest 的 `installDir` 白名单**（`:110-125`）：不再无条件把 manifest 里的 `installDir` 当 `Remove-Item -Recurse` 的目标，而是 `[IO.Path]::GetFullPath` 归一化后（大小写不敏感、容忍末尾分隔符）仅接受 `%ProgramFiles%\Skypro\driver`；否则 `Write-Warning` 并保留默认目录。防止被改过的 manifest 指向任意目录（`C:\Windows\System32`、`..` 穿越等，已用同一比较逻辑验证拒绝）。
2. `/uninstall` 非零退出码：**行为不变**（只 `Write-Warning`，继续清理），补了注释（`:138-141`）说明兜底是调用方 fresh probe，且 UAC 取消码 1223 不会到达脚本（提权在 `ShellExecuteExW runas` 阶段，由 `winbridge/driver.rs` 处理）。
3. 未改：`Stop-Process SkyproHIDBridge`；`preExistingInterception` 缺省 `$true`（无凭据则保留驱动）；`preExisting=true` 不跑 `/uninstall`、不动 `keyboard/mouse` 服务；`cleanup-files` 只删 `installDir` + manifest；从不触碰 `HKCU:\Software\Skypro`；stage 名与 `UNINSTALL_STAGES` 对齐；`-ResultPath` 原子 JSON 与退出码。

### 2.3 复核过但有意保留 / 未改的项

| 项 | 结论 |
|---|---|
| 压缩包缺 `interception.sys` 时打印警告照旧 | 保留（`install_vhid.ps1:227-228`），并新增了已安装 `.sys` 的 Valid 校验 |
| `install-interception.exe /uninstall` 非零退出只警告 | 保留（`uninstall_vhid.ps1:135-142`） |
| UAC 取消按 1223 处理 | 脚本层无边可改：UAC 在 `driver.rs` 的 `ShellExecuteExW … runas` 阶段，取消时 PowerShell 根本没启动。核对 `skyultra/src/winbridge/driver.rs` 已有 `CODE_CANCELED = ffi::ERROR_CANCELLED (1223)`（`:37`、`:456`，测试 `:608/:703/:741`），未动该文件 |
| `preExisting` 检测（`Get-Service keyboard/mouse` + ImagePath 正则） | 未改；本机实测符合（`keyboard`/`mouse` Running） |
| `Remove-InterceptionService` 正则 `keyboard\.sys\|interception\.sys` / `mouse\.sys\|interception\.sys` | 未改；但注意安装后、重启前 `keyboard`/`mouse` 服务键的 `ImagePath` 为空串（见 `probes/vhid/out/post-install-pre-reboot.txt`），此时 `$img -and …` 会跳过 `sc delete`；重启后 ImagePath 正常，属已知边角，未扩改 |
| manifest key `x64/install-interception.exe` 与实际包路径 `command line installer/install-interception.exe` 不符 | 纯命名历史问题，无消费方；为兼容保留，未改名 |
| `PSScriptAnalyzer` | 本机未安装该模块，未跑静态规则检查；只做了解析器语法检查 + 辅助函数隔离自测（见下） |

## 3. 怎么验的

| # | 命令 / 步骤 | 结果 |
|---|---|---|
| 1 | `Get-FileHash probes/vhid/dl/Interception.zip -Algorithm SHA256` | `AD038963D6413055765128B0B931F6E765147C9916DBA79E65D872B261F9AF10`，与钉扎值一致 |
| 2 | `find probes/vhid/extracted/Interception -maxdepth 3 -printf '%y %p\n'` | 22 个文件，无 `.sys`；installer 在 `command line installer/`，dll 在 `library/x64/` |
| 3 | `Get-AuthenticodeSignature` 扫描解包目录全部 dll/exe（只读） | 全部 `NotSigned`（含 `library/x64/interception.dll`、`command line installer/install-interception.exe`） |
| 4 | `Get-AuthenticodeSignature` 查已安装 `.sys`（只读） | `keyboard.sys` = Valid、`mouse.sys` = Valid（CN=Francisco Lopes da Silva, C=BR）；`interception.sys` 不存在 |
| 5 | `[System.Management.Automation.Language.Parser]::ParseFile` 两脚本 | `install_vhid.ps1: PARSE_OK errors=0 tokens=1616`；`uninstall_vhid.ps1: PARSE_OK errors=0 tokens=845` |
| 6 | 用 AST 只抽取 `Get-AuthenticodeStatus`/`Assert-ValidSignature`/`Confirm-RecordableSignature` 三个函数（不执行脚本主体），在 `%TEMP%` 临时脚本里对真实文件调用（已删） | `Confirm(installer)=NotSigned`、`Confirm(dll)=NotSigned`、`Assert-Valid(keyboard.sys)=Valid`、`Assert-Valid(dll)` 如期抛 `Authenticode signature is not valid for interception.dll (Status=NotSigned).`；exit 0 |
| 7 | 复刻 uninstall 的 installDir 比较逻辑测试 5 个候选路径 | `C:\Program Files\Skypro\driver`、带尾 `\`、大小写变体 → accepted=True；`C:\Windows\System32`、`…\driver\..\..\Windows` → accepted=False |
| 8 | 用 AST 只抽取 `Write-ManifestFile`，把 `$SkyproProgramData/$ManifestPath` 指向 `%TEMP%` 下临时目录（非 ProgramData），写入带 `signatureStatus`/`driverSysStatus` 的 manifest 后读回（随后删除） | JSON 含两个新字段，`sig.dll=NotSigned`、`sys.keyboard=Valid`、`.tmp` 无残留；exit 0 |
| 9 | 状态确认 | `C:\ProgramData\Skypro` 不存在、`C:\Program Files\Skypro\driver` 不存在；无 `skyultra_r4*` 临时文件残留；无 `.git`（非仓库） |

改后脚本 sha256（供 WP-H / 索引更新；`wpH-report.md` §3 里旧值 `1972110e…` / `9d6b2549…` 已过期）：
- `skyultra/scripts/install_vhid.ps1` → `345C978253868DD6AC4AA9D29A1370430C22D7A23A3D4EECAD9E983B5A80A5A3`（316 行）
- `skyultra/scripts/uninstall_vhid.ps1` → `CD8B7C86D25F13B7D8EB21D8E99B4115DB9BCB08EDE78F4A5501B59CD4E93485`（183 行）

## 4. 没验证的 / 留给后续

- **没有实际运行 `install_vhid.ps1` / `uninstall_vhid.ps1`**：未提权、未下载、未解压落盘、未写 `%ProgramData%\Skypro`、未调 `install-interception.exe`、未动驱动/服务/注册表（按本轮约束）。所以以下路径仅静态确认、未实跑：`Expand-Archive` 后的 dll/installer/sys 定位、`NotSigned` 记录分支的完整执行、`preExisting=true` 的早退分支、安装后 `keyboard.sys/mouse.sys` 落盘校验、结果 JSON 写出与退出码、UAC 取消链路。
- **A17 仍未端到端跑**（真实 UAC + 安装 + 探测 + 文案），本轮仅解除静态阻塞 O-1；且本机已装 Interception（O-6），首次安装类验收需干净环境；`%ProgramData%\Skypro`、`%ProgramFiles%\Skypro` 本轮均未创建。
- **manifest 二次写入**：fresh 安装路径现在会写两次 manifest（`manifest` 阶段一次、`install-driver` 阶段验完 sys 后重写一次）。两次都是原子写、内容只改 `driverSysStatus`；若在两次之间进程被杀，manifest 已存在且可用。未实跑验证时序。
- **`dist/scripts/` 的副本**：本轮只改 `skyultra/scripts/`，未重跑打包（WP-H 范围）；`wpH-report.md` §3 的脚本大小/哈希待重新打包后更新。
- `docs/plan/acceptance-status.md` 的 O-1 行仍标阻塞（属 WP-G/lead 文档范围，未改）；建议 lead 在实机跑通 A17 后再销项。
