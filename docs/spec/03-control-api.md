# 03 · 控制 API（UUID 隔离 Unix Socket）逐条规格

> 来源：`docs/CONTROL_API.md`（全文）、`src/app/sd_control_socket.m`（全部 501 行）、`src/ui/SkyProViewModel.swift`（发现路径）、`tests/run_e2e_suite.py:46-63`（发现逻辑）、`tester/src/MainWindowController.swift:1061` 起（Tester 的调用方式）。
> 适用于 macOS 原版 main @`3caad49`。Windows PR #17 的命名管道版本在 §9 给出对照（详见 `04`）。

---

## 1. 传输层与发现

| 项 | 规格 | 来源 |
|---|---|---|
| 传输 | `AF_UNIX`、`SOCK_STREAM` | `sd_control_socket.m:397` |
| 路径（默认） | `$TMPDIR/<uuid>.sock`，`<uuid>` 为小写 UUIDv4，首次启动生成后存 `NSUserDefaults SDControlSocketUUID`（`< 16` 或含 `/` 则重生成） | `:37-53` |
| 路径（兜底） | 若 `$TMPDIR/<uuid>.sock` 长度 ≥ `sizeof(gControlSockPath)`（104）→ `/tmp/.<uuid>.sock` | `:55-58` |
| 路径（覆盖） | 环境变量 `SKYPRO_CONTROL_SOCK=/abs/path`；兼容旧名 `SKYDRIVER_CONTROL_SOCK`（必须以 `/` 开头且长度 < 104） | `:31-35` |
| 权限 | 绑定后立刻 `chmod(path, 0600)`；`accept` 循环前先 `unlink` 旧文件 | `:397, 423` |
| 发现 | 启动线程把路径写入 `NSUserDefaults`（bundle id `com.skypro.app`）键 `SDControlSocketPath`；`defaults read com.skypro.app SDControlSocketPath` 可读 | `:431-437`，`docs/CONTROL_API.md:10-15` |
| 清理 | 退出时 `unlink` 并删除 `SDControlSocketPath` 偏好 | `:64-70` |
| 对端鉴权 | `getpeereid(c,&uid,&gid)`；仅允许 `peerUid == geteuid()` 或 `peerUid == 0`；失败则写日志并 `close` | `:451-467` |
| 连接超时 | `SO_RCVTIMEO` / `SO_SNDTIMEO` 各 3s | `:469-472` |
| 监听队列 | `listen(fd, 8)` | `:425` |
| 并发模型 | 单线程 `accept`；一次连接只读一行、回一行、然后关闭连接 | `:486-489` |
| 读缓冲 | 16384 字节，读到 `\n` 或满即止 | `:474-476`，`sockReadLine:375-392` |

## 2. 消息格式

- 请求：单个 JSON 对象，以 `\n` 结尾（读到换行或缓冲满）；**UTF-8 单行**。
- 响应：单个 JSON 对象，紧凑输出 + `\n`。
- 解析失败或顶层不是对象：`{"ok":false,"error":"invalid json"}`（`:475-478`）。
- 缺 `cmd` 或 `cmd` 不是字符串：`{"ok":false,"error":"missing cmd"}`（`:220-221`）。
- 未知命令：`{"ok":false,"error":"unknown cmd: <cmd>"}`（`:372`）。
- 成功响应必含 `"ok": true`；失败为 `"ok": false, "error": "<文本>"`。

示例（`docs/CONTROL_API.md:34-56`）：

```bash
SOCK="$(defaults read com.skypro.app SDControlSocketPath)"
echo '{"cmd":"status"}'          | nc -U "$SOCK"
echo '{"cmd":"mode","mode":"vhid"}' | nc -U "$SOCK"
echo '{"cmd":"mode","mode":"off"}'  | nc -U "$SOCK"
echo '{"cmd":"mirror","enabled":true}' | nc -U "$SOCK"
echo '{"cmd":"inspect_windows"}' | nc -U "$SOCK"
```

---

## 3. 命令汇总（7 条）

| `cmd` | 参数 | 门槛 | 处理函数位置 |
|---|---|---|---|
| `status` | 无 | 无 | `:223-225` → `sdBuildStatusDict` |
| `inspect_windows` | 无 | 无 | `:226-228` → `sdInspectWindowsDict` |
| `vhid_status` | 无 | 无 | `:229-232` → `sdVHIDProbeStatus()` 再 `sdBuildStatusDict` |
| `mirror` | `enabled`（可选 bool） | 开启需要 `prerequisitesReady && !forceLock` | `:233-253` |
| `mode` | `mode`（字符串） | 设为 vhid 需要 `prerequisitesReady && !forceLock` | `:254-269` |
| `screenshot` | `path`(string, 可选)、`rect`(string, 可选)、`wid`(number, 可选) | 无（需系统 TCC 屏录，见 §4.6） | `:270-337` |
| `synth_click` | `x`(number)、`y`(number) | 无 | `:338-371` |

---

## 4. 逐条规格

### 4.1 `status`

- 请求：`{"cmd":"status"}`。
- 响应字段（`sdBuildStatusDict`，`sd_control_socket.m:159-202`）：

| 字段 | 类型 | 含义 | 来源 |
|---|---|---|---|
| `ok` | `true` | 固定 | :160 |
| `pid` | number | 主进程 PID | :161 |
| `socket` | string | 当前控制 socket 完整路径 | :162 |
| `prerequisitesReady` | 0/1 | 屏录 && 辅助功能 && VHID Ready && 非 force-lock（原子读 `gPrerequisitesReady`） | :163 |
| `mirror` | 0/1 | 防截屏窗口镜像开关 | :164 |
| `mirrorMode` | string | 固定 `"global"` | :165 |
| `mirrorWindows` | number | 当前可见镜像窗数量 | :166 |
| `protectedWindows` | number | 当前被跟踪的保护窗口数量（`sdMirrorTrackedProtectedCount`） | :167 |
| `frames` | number | 累计抓帧成功数 `gCapturedFrames` | :168 |
| `tapReady` | 0/1 | EventTap 是否已装 | :169 |
| `tapLevel` | string | `"vhid-rt"`(level 4) / `"annotated-rt"`(3) / `"session-rt"`(1) / `"none"` | :170 |
| `mode` | string | `"off"` 或 `"vhid"`（`sdInputModeKey`） | :171 |
| `scope` | string | 固定 `"global"` | :172 |
| `counts` | object | 见下 | :173-180 |
| `vhid` | object | 见下 | :181-191 |

`counts` 子对象（`:173-180`）：

| 字段 | 含义 |
|---|---|
| `vhidRelay` | `gMode2ARelayCount`：经 VHID 中继的报告数 |
| `vhidMouseMove` | `gVHIDMouseMoveCount`：VHID 鼠标移动数 |
| `warpFallback` | `gWarpFallbackCount`：光标 warp 兜底次数 |
| `unicodePassthrough` | `gDroppedUnicode`：无法映射 HID usage 而直通的 Unicode 合成事件数 |
| `passthroughNorm` | `gPassthroughNormCount`：归一化直通数 |
| `exitAssertFix` | `gExitFixCount`：出口 tap f45 修正/断言计数 |

`vhid` 子对象（`:181-191`，数据来自 `sdVHIDGetStatusSnapshot` 的 `SDBridgeReply`，见 `sd_vhid_proto.h:103-120`）：

| 字段 | 类型 | 含义 |
|---|---|---|
| `bridgeOnline` | 0/1 | 是否成功探测到 `SkyproHIDBridge` |
| `karabinerConnected` | 0/1 | `reply.connected`：bridge 已连上 Karabiner 守护 |
| `driverActivated` | 0/1 | DriverKit 系统扩展已激活 |
| `driverConnected` | 0/1 | DriverKit 系统扩展已连接 |
| `versionMismatch` | 0/1 | 驱动版本不匹配（要求 v9.0.0） |
| `kbdReady` | 0/1 | 虚拟键盘 ready |
| `pointingReady` | 0/1 | 虚拟鼠标 ready |
| `bridgePid` | number | bridge 进程 PID |
| `reportsSent` | number | bridge 累计成功转发的报告数 |

- 示例响应（字段值示意，**非实测输出**）：

```json
{"ok":true,"pid":12345,"socket":"/var/folders/xx/.../T/3f2c...-....sock","prerequisitesReady":1,"mirror":1,"mirrorMode":"global","mirrorWindows":2,"protectedWindows":2,"frames":84,"tapReady":1,"tapLevel":"vhid-rt","mode":"vhid","scope":"global","counts":{"vhidRelay":12,"vhidMouseMove":9,"warpFallback":0,"unicodePassthrough":0,"passthroughNorm":0,"exitAssertFix":0},"vhid":{"bridgeOnline":1,"karabinerConnected":1,"driverActivated":1,"driverConnected":1,"versionMismatch":0,"kbdReady":1,"pointingReady":1,"bridgePid":2345,"reportsSent":12}}
```

- 无错误分支（除 JSON/cmd 通用错误）。

### 4.2 `inspect_windows`

- 请求：`{"cmd":"inspect_windows"}`。
- 响应：`{"ok":true,"windows":[{...}, ...]}`（`sdInspectWindowsDict`，`:143-214`）。
- 筛选规则：
  - 枚举 `CGWindowListCopyWindowInfo(kCGWindowListOptionOnScreenOnly, kCGNullWindowID)`（`:143-144`）。
  - 跳过本进程窗口（`:152`）。
  - `layer ∈ [0, 20)`（`:158-159`）。
  - bounds 尺寸 < 40×40 跳过（`:161-162`）。
  - 最多 30 个（`arr.count < 30`，`:150`）。
- 每项字段：

| 字段 | 类型 | 含义 |
|---|---|---|
| `wid` | number | CGWindowID |
| `pid` | number | owner PID |
| `owner` | string | `kCGWindowOwnerName`（缺省 `"?"`） |
| `layer` | number | window layer |
| `cgSharing` | number | `kCGWindowSharingState`（0=none；缺省 -1） |
| `slsRc` | number | `sdSLSGetWindowSharingState` 的返回码（SkyLight 不可用时 -1） |
| `slsSharing` | number | SLS 共享状态（调用失败为 -99） |
| `protected` | 0/1 | `!sdMirrorIsExcludedOwner(owner) && sdMirrorIsWindowCaptureProtected(wid, cgSharing)`；仅当系统已授予屏录、`cgSharing==0`、且 SLS 状态不为正时才为 1（`sd_mirror.m:389-397`） |

- 示例片段：

```json
{"ok":true,"windows":[{"wid":1234,"pid":5678,"owner":"SomeApp","layer":0,"cgSharing":0,"slsRc":0,"slsSharing":0,"protected":1}]}
```

### 4.3 `vhid_status`

- 请求：`{"cmd":"vhid_status"}`。
- 行为：同步调 `sdVHIDProbeStatus()`（经状态通道对 bridge 发 `SD_BRIDGE_OP_STATUS`，刷新 `gVHIDLastStatus`/`gVHIDBridgeOnline`），然后返回与 `status` **完全相同结构**的响应（`sd_control_socket.m:229-232`）。
- 用途：主 UI 的 `driverActiveTitle` 刷新；Tester/外部脚本主动探测。

### 4.4 `mirror`

- 请求：
  - `{"cmd":"mirror"}`（无 `enabled`）→ 只读当前值；
  - `{"cmd":"mirror","enabled":true|false}` → 设置。
- 响应：
  - 无 `enabled`：`{"ok":true,"mirror":<0|1>,"mirrorWindows":<n>}`（`:234-252`，从状态字典取值）。
  - 带 `enabled`：`{"ok":true,"mirror":<0|1>,"mirrorWindows":<n>}`（`:244-252`）。
- 校验与错误：
  - `enabled` 非 `NSNumber` → `{"ok":false,"error":"invalid enabled (expected boolean)"}`（`:235-238`）。注意：实现是 `isKindOfClass NSNumber` + `boolValue`，所以数字 `0/1` 也会被接受（**宽松类型**）；要严格布尔请客户端自行保证。
  - 开启时若 `sdForceLockIsActive() || !gPrerequisitesReady` → `{"ok":false,"error":"prerequisites not ready (Screen Recording, Accessibility, and Kernel Virtual HID required)"}`（`:240-242`）。
  - **关闭永远允许**（即使未就绪）——保证用户随时能停。
- 副作用：写偏好 `SDMirrorEnabled`，写日志 `socket: mirror=%d`；关 → 主线程 `sdMirrorClearAllOnMain()`；开 → `sdMirrorWakeCaptureThread()`（`:245-251`）。

```bash
echo '{"cmd":"mirror","enabled":true}'  | nc -U "$SOCK"   # {"ok":true,"mirror":1,"mirrorWindows":0}
echo '{"cmd":"mirror","enabled":false}' | nc -U "$SOCK"   # {"ok":true,"mirror":0,"mirrorWindows":0}
```

### 4.5 `mode`

- 请求：`{"cmd":"mode","mode":"<m>"}`。
- 取值（`:254-268`）：
  - `"off"` → `sdSetInputMode(SDInputModeOff)`，**不检查门槛**；
  - `"vhid"`、`"on"`、`"mode2"`、`"mode2a"`（历史兼容别名）→ 检查 `sdForceLockIsActive() || !gPrerequisitesReady`，通过则 `sdSetInputMode(SDInputModeKarabinerVHID)`；
  - 其它 → 错误。
- 响应：`{"ok":true,"mode":"off"}` 或 `{"ok":true,"mode":"vhid"}`（回读原子 `gInputMode`，`:268`）。
- 错误：
  - `mode` 缺失/非字符串 → `{"ok":false,"error":"missing mode (off|vhid)"}`（`:255-256`）。
  - 未就绪 → `{"ok":false,"error":"prerequisites not ready (Screen Recording, Accessibility, and Kernel Virtual HID required)"}`（`:260-263`）。
  - 非法值 → `{"ok":false,"error":"invalid mode (use off|vhid)"}`（`:265-266`）。
- 副作用：`sdSetInputMode`（`sd_event_tap.m:488` 起）负责装/卸 tap、写 `SDInputMode` 偏好、日志等。

### 4.6 `screenshot`

- 请求字段：

| 字段 | 类型 | 必填 | 说明 |
|---|---|---|---|
| `path` | string | 否 | 省略或空串 → 在 `$TMPDIR` 生成 `shot-<6 字节随机 hex>.png`（`:284-288`） |
| `rect` | string `"x,y,w,h"` | 否 | 给了就用 `screencapture -x -R <rect> <path>`（`:124-136, 332-335`） |
| `wid` | number | 否 | 无 `rect` 时用 `screencapture -x -l <wid> <path>`；`wid=0` 省略则为全屏 `screencapture -x <path>`（`:76-95, 336`） |

- 校验顺序与错误（按代码顺序）：

| 条件 | 错误字符串 |
|---|---|
| `path` 存在但非字符串 | `invalid path (expected string)`（`:272-273`） |
| `rect` 存在但非字符串 | `invalid rect (expected string)`（`:275-276`） |
| `wid` 存在但非 number | `invalid wid (expected number)`（`:278-279`） |
| `path` 含 `..` 或规范化后以 `/` 结尾 | `path must be a file under /tmp/ or user temp dir`（`:288-290`） |
| 文件名空 / `.` / `..` | `invalid screenshot filename`（`:292-296`） |
| `realpath(parentDir)` 失败（不存在） | `screenshot parent directory does not exist`（`:298-301`） |
| `realpath(parent)` 不在 `/private/tmp/` 且不在 `realpath($TMPDIR)/` 前缀下（带 `/` 边界） | `path must resolve under /tmp/ or user temp dir`（`:302-317`） |
| 目标已存在且 `lstat` 是符号链接 | `refusing to overwrite symlink`（`:318-322`） |
| `rect` 格式非法（见下） | `invalid rect format (expected x,y,w,h)`（`:326-329`） |
| `screencapture` 非 0 退出 | `screencapture rc=<code>`（`:337`） |

- `rect` 合法性（`sdIsValidRectArg`，`:138-148`）：长度 7..64；按 `,` 分恰好 4 段；每段非空且只含字符集 `0-9 . -`。
- 成功响应：`{"ok":true,"path":"<safeTarget>","mirror":<0|1>,"mirrorWindows":<n>}`（`:337` 前一行，`:336-337` 返回 `@{ok,path,mirror,mirrorWindows}`）。
- 说明：`screencapture` 在子进程执行（`NSTask`），权限属于主 App（`Skypro` 进程）的屏幕录制授权；Tester 通过本命令「借」主程序权限。
- 示例：

```bash
echo '{"cmd":"screenshot"}' | nc -U "$SOCK"
# {"ok":true,"path":"/var/folders/.../T/shot-1a2b3c4d5e6f.png","mirror":1,"mirrorWindows":2}
echo '{"cmd":"screenshot","rect":"0,0,800,600"}' | nc -U "$SOCK"
echo '{"cmd":"screenshot","wid":1234}' | nc -U "$SOCK"
echo '{"cmd":"screenshot","path":"/etc/passwd"}' | nc -U "$SOCK"
# {"ok":false,"error":"path must resolve under /tmp/ or user temp dir"}
```

### 4.7 `synth_click`

- 请求：`{"cmd":"synth_click","x":<number>,"y":<number>}`（CG 屏幕坐标，点）。
- 校验：
  - 非 number / 缺 → `{"ok":false,"error":"missing numeric x/y"}`（`:340-342`）。
  - `!isfinite` 或 `|x|>100000` 或 `|y|>100000` → `{"ok":false,"error":"invalid or out-of-range x/y"}`（`:343-347`）。
- 行为：异步（全局 `QOS_CLASS_USER_INTERACTIVE` 队列）发 `CGEventCreateMouseEvent(kCGEventLeftMouseDown, pt)` → `CGEventPost(kCGHIDEventTap)`，`usleep(40000)` 后同点 LeftMouseUp 并 post（`:355-370`）。**立即**返回，不等点击完成。
- 响应：`{"ok":true,"pid":<主程序 pid>,"mode":"off"|"vhid","prerequisitesReady":<0|1>}`（`:364-370`）。
- 典型用途：Tester「模拟软件点击」发出的合成点击，在 Skypro 开（mode=vhid）时会被自己的 tap 拦下并改由 VHID 重发；关（mode=off）时表现为带 `f41=PID` 的合成事件（`tester/src/MainWindowController.swift:1272-1290`）。

```bash
echo '{"cmd":"synth_click","x":640,"y":420}' | nc -U "$SOCK"
# {"ok":true,"pid":12345,"mode":"vhid","prerequisitesReady":1}
```

---

## 5. 通用错误一览

| 场景 | 响应 | 位置 |
|---|---|---|
| 顶层非 JSON 对象 / 解析失败 | `{"ok":false,"error":"invalid json"}` | `:475-478` |
| 缺 `cmd` | `missing cmd` | `:220-221` |
| 未知 `cmd` | `unknown cmd: <cmd>` | `:372` |
| `mirror` 未就绪（打开时） | `prerequisites not ready (Screen Recording, Accessibility, and Kernel Virtual HID required)` | `:240-242` |
| `mode=vhid` 未就绪 | 同上 | `:260-263` |
| 非同一 UID 且非 root 的连接 | 无响应，服务端写日志并关闭连接 | `:451-467` |
| 对端不响应（3s 超时） | 读返回 0/负；无响应、关闭 | `:469-472, 474-489` |

---

## 6. UUID / 路径隔离机制总览

`README.md:36-39`、`docs/KERNEL_VHID.md:42-49`、`scripts/install_vhid.sh:3-4` 声明「除 `/Applications/Skypro.app` 外零固定路径」；具体：

| 对象 | 命名方式 | 生成时机 | 权限 | 来源 |
|---|---|---|---|---|
| 控制 Socket | `$TMPDIR/<uuid1>.sock`（或 `/tmp/.<uuid1>.sock`） | 首次启动，UUID 持久化在 `SDControlSocketUUID`（重启不变） | 0600 | `sd_control_socket.m:37-58, 423` |
| 应用日志 | `~/Library/Logs/<uuid2>/<uuid2b>.log`（`SDLogDirUUID`、`SDLogFileUUID`） | 首次需要日志时 | 目录 0700 / 文件 0600 | `sd_state.m:104-155` |
| 桥接 Socket | `/Library/Application Support/<uuid3>/b.sock` | 安装脚本每次安装新 UUID | 0600，所有者 = console 用户 | `scripts/install_vhid.sh:140-146`，`SkyProHIDBridge.c:11-14` |
| 端点文件 | `/Library/Application Support/<uuid3>/.<uuid4>` | 同上 | 0600 | `install_vhid.sh:133-138` |
| bridge LaunchDaemon | `/Library/LaunchDaemons/com.local.<uuid5>.plist` | 同上 | root | `install_vhid.sh:115-119` |
| Karabiner 守护 LaunchDaemon | `/Library/LaunchDaemons/com.local.<uuid6>.plist` | 同上 | root | 同上 |
| 支持目录 / 日志目录 | `/Library/Application Support/<uuid>`、`/Library/Logs/<uuid>` | 同上 | root / 0700 | `install_vhid.sh:121-131, 324-...` |
| 桥接日志 | 由 install 脚本传入 `--log <uuid 路径>` | 同上 | 0600 | `SkyProHIDBridge.c:92` |
| 安装清单 | `/Library/Preferences/com.skypro.app.plist`（记录 `SDInstallEndpointFile` 等，供 App 找端点文件） | 安装时 | root 写 | `sd_vhid_client.m:132-134`，`install_vhid.sh:105-113` |

细节：
- `install_vhid.sh:115-146` 用正则校验旧路径必须是 UUID 形态，清理前先验形（防止恶意 plist 指向任意路径）。
- `SkyProHIDBridge.c` 的对端校验：每个 `accept` 先 `getpeereid`，只允许 `--allow-uid`（默认 `/dev/console` 的属主或调用者 euid）的 UID 连接，其它的直接关闭并记录（`SkyProHIDBridge.c:11-16`；实际校验函数在 bridge 的 accept 部分）。
- `sd_vhid_client.m` 连 bridge 时反向校验「服务端对端 UID 必须是 root（uid 0）」，仅当使用 `SKYPRO_VHID_SOCK` 测试覆盖时允许同 UID（`:180-195`）。

---

## 7. 安全属性检查表（实现层面）

1. Socket 文件 0600 + `getpeereid` 双保险（`sd_control_socket.m:423, 452-466`）。✅
2. 仅接受单行 ≤16KB JSON；未知字段忽略；所有类型校验显式进行。✅
3. `screenshot` 路径：`realpath` 父目录 + `/` 边界前缀 + `..` 拒绝 + 符号链接拒绝 + 文件名检查。✅
4. `synth_click`：数值范围限制 `±100000` + 有限性检查。✅
5. 门槛拒绝：`mirror(enabled=true)`、`mode=vhid` 在未就绪/force-lock 下被拒；`off`/`false` 永远允许。✅
6. 没有鉴权令牌/随机数防重放——只靠文件系统权限 + UID；同用户进程可完全控制（**设计如此**，不做越权防护）。⚠️ 评审备注
7. `inspect_windows`、`status` 泄漏的窗口标题？——不带标题，只带 owner 名与数值。✅

---

## 8. 客户端参考实现（Python，行分隔 JSON）

```python
import json, socket
def call(sock_path: str, req: dict) -> dict:
    s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
    s.settimeout(4)
    s.connect(sock_path)
    s.sendall(json.dumps(req).encode() + b"\n")
    buf = b""
    while b"\n" not in buf:
        chunk = s.recv(65536)
        if not chunk:
            break
        buf += chunk
    s.close()
    return json.loads(buf)
```

---

## 9. Windows 命名管道版（PR #17）对照摘要

| 项 | macOS（原版） | Windows（PR #17） |
|---|---|---|
| 传输 | `$TMPDIR/<uuid>.sock`（AF_UNIX） | `\\.\pipe\skypro-<uuid>`（命名管道，字节模式双向） |
| 发现 | `defaults read com.skypro.app SDControlSocketPath` | 注册表 `HKCU\Software\Skypro\ControlPipePath`；环境变量覆盖 `SKYPRO_CONTROL_PIPE`（必须以 `\\.\pipe\` 开头） |
| 覆盖变量 | `SKYPRO_CONTROL_SOCK`（/`SKYDRIVER_CONTROL_SOCK`） | `SKYPRO_CONTROL_PIPE`（`UuidStorage.cs:32-42`） |
| 鉴权 | 0600 + `getpeereid`（同 UID/root） | 内核 SDDL DACL `D:(A;;FA;;;SY)(A;;FA;;;<UserSid>)` + `PIPE_REJECT_REMOTE_CLIENTS` + 客户端 PID 记录（`ControlPipeServer.cs:27-37, 117-119`，`NamedPipeHelper.cs:11-44`） |
| 协议 | 单行 JSON `\n` | 同左（`SimpleJson` 序列化 + 读写一行） |
| 7 条命令 | status / mode / mirror / vhid_status / inspect_windows / screenshot / synth_click | 同名 7 条（`ControlPipeServer.cs:190-245`） |
| `status` 字段 | 见 §4.1 | 基本同名 + `platform:"windows"` + `pipe`（= `socket`） + `compat`；`counts` 子项为 `vhidRelay/vhidMouseMove/unicodePassthrough/physicalFastPath/crossProcWdaBlocked`；`tapLevel` 固定 `"ll-hook-rt"` 或 `"none"`；`vhid.backend` 新增（`CoreEngine.cs:322-377`） |
| `mode` | 别名可接受 `on/mode2/mode2a` | 同（`CoreEngine.cs:280-305`） |
| `mirror`（无 `enabled`） | 返回当前值 | 同样支持无 `enabled` 的只读（`ControlPipeServer.cs:211-228`） |
| `screenshot` | `screencapture`（支持 wid、rect，路径须在 `/tmp` 或 `$TMPDIR`） | `Graphics.CopyFromScreen`（只支持 `rect` 或全虚拟屏；**忽略 `wid`**；路径须在 `%TEMP%` 下，拒绝 `..`/重解析点，`ControlPipeServer.cs:249-376`） |
| `synth_click` | `CGEventPost(kCGHIDEventTap)` down+40ms+up，立即返回 `{ok,pid,mode,prerequisitesReady}` | `SendInput`（绝对移动 + LEFTDOWN + LEFTUP 三个 INPUT 一次性发送，`ControlPipeServer.cs:387-421`）；响应只有 `{ok, x, y}` |
| 就绪文案 | `prerequisites not ready (Screen Recording, Accessibility, and Kernel Virtual HID required)` | `prerequisites not ready (Capture API, Input Hooks, and Kernel Virtual HID required)`（`CoreEngine.cs:252, 296`） |
| 超时 | 服务端 3s 收发超时 | 无服务端显式超时；客户端 `ConnectClient` 有 timeoutMs（`NamedPipeHelper.cs:61`） |
| `inspect_windows` 字段 | wid/pid/owner/layer/cgSharing/slsRc/slsSharing/protected | hwnd(=wid)/pid/owner/affinity/protected/bounds{x,y,w,h}（`CoreEngine.cs:380-410`） |

> 逐项差异与风险见 `04-pr17-windows-port.md` §6、`06-windows-mapping.md` §5。
