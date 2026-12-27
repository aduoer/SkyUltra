# Rattle → Windows 工程笔记（SkyUltra 实测版）

> 面向：接手 SkyUltra（Rattle 主程序 `SkyUltra.exe` + Rust 桥 `winbridge.dll`）的后续线程。
> 本文只讲**工程事实**：怎么构建、ABI 长什么样、能抄的写法、踩过的坑。语言语法与白名单请查 `docs/plan/rattle-cheatsheet.md`；模块拆分查 `docs/plan/architecture.md`；差距方案查 `docs/plan/gap-remediation.md`。
>
> **证据标注约定**
> - **【实测 12-26】**＝本文作者在 2026-12-26 当晚（Asia/Shanghai）在本机重跑过，写了命令/输出要点。
> - **【代码】**＝从仓库现有源码读出来的事实（带 `file:line`）。
> - **【仅代码实现，未实测】**＝代码里在、但本次没有跑过对应路径。
> - 引用的日志时间都是本机本地时间（`skyultra.log` 用 `GetLocalTime`，见 `src/winbridge/log.rs:31-38`）。

---

## 0. 一页速查

| 问题 | 结论 | 证据 |
|---|---|---|
| Rattle 能不能把函数导出给 DLL 回调？ | **不能**（Rattle exe 没有 PE 导出表）。DLL→Rattle 一律走**事件队列轮询**（`wb_next_event` 阻塞等 Condvar）；Rattle→DLL 的「回调」是把 `extern "win64" fn` 指针当参数传进 DLL，DLL 直接调（主线程、DLL 自建线程都试过，可用） | §2.1 |
| exe 子系统怎么变 GUI？ | `tools/patch_gui.py` 把 PE32+ 可选头 `+68` 的 Subsystem 从 3 改成 2（就地改 2 字节），`build.sh:71` 在 rattle 构建后调用 | §2.2 |
| `CreateNamedPipeW`/`ConnectNamedPipe` 在哪？ | **白名单里没有、std 里没有、当前 winbridge 里也没有**。要进 `winbridge.dll`（Rust `extern "system"`）或运行时 `LoadLibraryExW`+`GetProcAddress` | §2.3 |
| Rattle↔DLL 字符串怎么传？ | **UTF-8 字节指针 + 字节长度**，不要求 NUL 结尾（`wb_set_text` / `wb_log`）；DLL 只会写回调用方给的缓冲区（`wb_get_log_path`），从不返回 DLL 内内存指针 | §2.4 |
| 构建 | `cd skyultra && ./build.sh`（增量）；`./build.sh clean` 删 `dist/` 后全量 | §1 |
| 现在 `dist/` 是什么状态 | 与源码同步（`./build.sh` 复跑 0.13 s，两步都 `up to date`） | §1.4 |

---

## 1. 构建管线

### 1.1 工具链（`skyultra/toolchain/`）

| 文件 | 说明 |
|---|---|
| `rattle.exe`（52.2 MB）+ `rattle_host.dll`（54.2 MB） | 编译器本体与它的宿主 DLL；两者必须同目录（缺 `rattle_host.dll` 连 `--print target-list` 都起不来，见 cheatsheet §1.1）。`SHA256SUMS` 与之逐字节一致【实测 12-26：`sha256sum` 比对】 |
| `lib/{core,os,access,heap,global,alloc,std}.{rti,rtc,rto}` | 预构建 std 7 个 crate（接口/代码生成接口/目标文件） |
| 与 `rattle-probe/bundle/build/` 的关系 | `rattle.exe`、`rattle_host.dll` 的 sha256 与 `rattle-probe/bundle/build/` 下的文件**完全相同**（`30c86b48…d47bd6` / `a1dfa378…c2288c6`）【实测 12-26】。即 `skyultra/toolchain` 是 bundle 的本地副本 |

### 1.2 `build.sh` 三步（`skyultra/build.sh`，77 行）

前置：`RUSTC=${RUSTC:-$HOME/.cargo/bin/rustc.exe}`（`build.sh:16`；本机 `rustc.exe` 不在 Git Bash PATH），`PYTHON=${PYTHON:-python}`（`:17`）。`set -euo pipefail`，`cd` 到脚本所在目录（`:11-13`）。

**可选 `clean`**（`:19-22`）：`./build.sh clean` → `rm -rf dist/`，只清 `dist/`，不碰 `experiments/`、日志、注册表。

**步骤 1 — WinBridge DLL（Rust cdylib）**（`:35-51`）

```bash
"$RUSTC" --edition 2021 --crate-type cdylib -O --crate-name winbridge \
  "$WINBRIDGE/lib.rs" -o "$DLL"          # DLL = dist/winbridge.dll
rm -f "$DIST/winbridge.dll.exp" "$DIST/winbridge.dll.lib" "$DIST/winbridge.pdb" \
      "$ROOT/winbridge.dll.exp" "$ROOT/winbridge.dll.lib" "$ROOT/winbridge.pdb"
```

- 入口是 `src/winbridge/lib.rs`（`mod ffi; mod gfx; …` 同目录解析），产物 `dist/winbridge.dll`（本次 282,112 B ≈ 275.5 KiB）。
- rustc（MSVC 目标）会在输出旁丢 `.exp/.lib/.pdb`，脚本随后删掉（`dist/` 下与 `skyultra/` 根下都清）。
- 生成的 DLL 导入表含 `VCRUNTIME140.dll`、`api-ms-win-crt-*`（Rust std 运行库）与 `KERNEL32/USER32/GDI32/ADVAPI32/SHELL32`【实测 12-26：解析 import 表】——本机能跑；换机部署时要有 VC 运行库（观察到的依赖，未做无运行库环境的实测）。

**步骤 2 — Rattle 主程序**（`:53-69`）

```bash
DLL_WIN="$(cd "$DIST" && pwd -W)/winbridge.dll"          # :62 必须是 Windows 路径（C:\…\dist\winbridge.dll）
"$TC/rattle.exe" build --unproved --baseline --target x86_64-windows \
  --library-crates core,os,access,heap,global,alloc,std --crate-name main \
  --output "$EXE" --image "$DLL_WIN" \
  core="$TC/lib/core.rti" os="$TC/lib/os.rti" access="$TC/lib/access.rti" \
  heap="$TC/lib/heap.rti" global="$TC/lib/global.rti" alloc="$TC/lib/alloc.rti" \
  std="$TC/lib/std.rti" \
  "main=$ROOT/src/main.rt,core,os,access,heap,global,alloc,std"
```

- 与 cheatsheet §1.2 的 `b.sh` 相同参数集，差别只有：`--crate-name main`（不是 `app`）、根文件 `src/main.rt`、带 `--image`。
- `--image` 给的是 DLL 的**完整路径**；链进 exe 的导入名只有文件名 `winbridge.dll`（PE 导入表实测），所以运行时 DLL 必须和 exe 同目录（`dist/` 里两者并列）。
- `--image` 指多个？没试过（cheatsheet §5.3 列为未验证）。
- `--unproved --baseline`：没有 `-O3`（缺 `.rtb`）、没有 `--incremental/--watch/-g`（Windows 目标拒绝），见 cheatsheet §1.3。
- 多文件布局：`src/main.rt` 里 `mod app; mod bridge; mod events; mod localization; mod state; mod texts;`（`src/main.rt:3-8`）解析为**同目录扁平文件** `src/app.rt` 等（不是 `app/mod.rt`）；每个 `.rt` 首行都是 `#![dialect(Rust)]`【实测 12-26：`head -1 src/*.rt` 全部命中】。

**步骤 3 — 改 GUI 子系统**（`:70-71`）

```bash
"$PYTHON" -I "$ROOT/tools/patch_gui.py" "$EXE"     # 就地改写 dist/SkyUltra.exe
```

`-I` 隔离模式（不吃 `PYTHONPATH`/用户 site）。详见 §2.2。

**产物**：`dist/SkyUltra.exe`（368,640 B）+ `dist/winbridge.dll`（282,112 B）【实测 12-26 `stat`】。

### 1.3 增量判定（`build.sh:36-59`）

| 目标 | 何时重建 | 代码 |
|---|---|---|
| `dist/winbridge.dll` | 不存在，或 `src/winbridge/**/*.rs` 里有比 DLL 新的文件 | `:38-41` |
| `dist/SkyUltra.exe` | 不存在，或 `need_dll=1`，或 `src` 下（`maxdepth 2`）有比 exe 新的 `*.rt` | `:54-58` |
| `patch_gui.py` | 只在 exe 重建时随步骤 3 一起跑（幂等：再改一次 2→2） | `:70-71` |

边界（读代码可见）：
- 改了 `build.sh`、`tools/patch_gui.py`、`toolchain/**` **不会**触发重建（未在比较名单里）——改这些要手动 `./build.sh clean`。
- `maxdepth 2` 相对 `$ROOT/src`：`src/x.rt`（深 1）、`src/sub/x.rt`（深 2）都盯着；再深（`src/a/b/c.rt`）不盯。
- winbridge 改了会连带重编 exe（`need_dll=1 → need_exe=1`），因为 exe 的导入是按导出表名链接的。
- 正在运行的 exe/dll 无法被覆盖：Windows 锁文件，rattle/rustc 会写失败（cheatsheet §1.3 表末行）。

### 1.4 重建 / 清理命令

```bash
cd /d/Programming/Code/SkyUltra/skyultra
./build.sh            # 增量：本次复跑输出 “winbridge.dll up to date / SkyUltra.exe up to date”，0.13 s【实测 12-26】
./build.sh clean      # 删 dist/ 后全量重建
```

- 清理**不包括**：`%LOCALAPPDATA%\Skypro\logs\skyultra.log`、`experiments/*`、`verify/*.png`。
- 日志位置：`%LOCALAPPDATA%\Skypro\logs\skyultra.log`（`src/winbridge/log.rs:11-31`），每行 `[yyyy-MM-dd HH:mm:ss.fff] 文本`，每条追加打开一次（`:40-47`）。
- `experiments/` 下的实验 exe 用 `experiments/exp_build.sh NAME [额外 rattle 参数]` 单独编（输出写在 `experiments/NAME.exe`）。

---

## 2. 关键技术未知的结论

### 2.1 ① Rattle 能否导出函数给 DLL 回调？实际方案是什么？

**结论：Rattle exe 没有导出表，DLL 不能 `GetProcAddress` 到 Rattle 里的函数。实际方案是「事件队列轮询」+「把 `extern "win64" fn` 指针当参数传给 DLL」。**

证据：

1. `experiments/exp1.rt:10-11` 写了
   `#[unsafe(no_mangle)] pub extern "C" fn rattle_exported(x: u32) -> u32 { … }`——**能编过**（`exp1_gui.exe` 在，且运行打印 `rattle_exported(4) = 13`）【实测 12-26：`./exp1_gui.exe`，输出 `exp_add(40,2) = 42` / `exp_call_cb(rattle_ptr, 5) = 106` / `rattle_exported(4) = 13`，与 `experiments/gui_out.txt` 一致】。
2. 但解析 PE：`exp1_gui.exe` 的导出目录 `export_rva=0x0, size=0x0`；`dist/SkyUltra.exe` 同样 `export_rva=0x0`（无 `.edata`）【实测 12-26：内联 Python 读数据目录 0】。即 `no_mangle` 只是「名字改了」，没有生成导出项。
3. 现有工程里 DLL→Rattle 的唯一通道是 `wb_next_event(&mut ev, timeout_ms)`（`src/bridge.rt:37`，`src/winbridge/lib.rs:89-102`）读 DLL 内 `VecDeque<WbEvent>` + `Condvar`（`src/winbridge/state.rs:146-174`）；Rattle 主循环阻塞在此（`src/app.rt:84`）。
4. Rattle 代码指针传进 DLL：`experiments/exp1.rt:3-4` 在 `unsafe extern "C"` 里声明 `fn exp_call_cb(cb: extern "win64" fn(u32) -> u32, v: u32) -> u32;`，DLL 侧参数写成 `cb: extern "C" fn(u32) -> u32`（`experiments/exp_dll.rs:3`）——x86-64 上两种约定是同一套调用序列，实测 `exp_call_cb(rattle_ptr, 5) = 106`（= 5+100+1）。
5. 在 **DLL 自建的线程**里回调 Rattle 函数：`experiments/exp4b.rt:4` 声明 `fn exp_call_cb_thread2(cb: extern "win64" fn(u32) -> u32, v: u32) -> u32;`，DLL 里 `std::thread::spawn(move || cb(v)).join().unwrap() + 5`（`experiments/exp_dll.rs:43-45`）→ `./exp4b.exe` 输出 `spawn_thread_sum(100) = 5050` / `cb on dll thread: 112`（= 7+100+5）【实测 12-26】。

限制与未验证：
- 只测了**纯算术函数**（无堆分配、无 `String`/`Vec`）。在 DLL 创建的线程里回调 Rattle 函数用堆/`format!`/panic **【未验证】**；按 cheatsheet §4.4，回调进入时经 `_enter` shim 建 TLS，理论上可用，但没实测。
- 回调里 panic = 直接终止进程（cheatsheet §2.10/§4.4）。
- 把 **`extern "C"` 指针**交给 Windows API（如 `SetWindowsHookExW` 回调）会被链接器拒（cheatsheet §5.3），所以「钩子回调写 Rattle」这条不通；钩子回调必须在 DLL（Rust）。传递方向 Rattle→DLL 参数则 `extern "win64" fn` 可用。
- 结论对设计的含义：主通道就保持「DLL 推事件 / Rattle 阻塞取事件 / Rattle 用 `wb_set_state`+`wb_set_text` 回推」，不要设计「DLL 反向调用 Rattle」。

### 2.2 ② exe 的 PE 子系统是否改成 GUI？怎么改？

**结论：Rattle 永远产出 console 子系统（3）；`tools/patch_gui.py` 把 PE32+ 可选头 `+68` 处的 `Subsystem` 改成 2（IMAGE_SUBSYSTEM_WINDOWS_GUI），其余字节不动，就地写回。**

证据：
- `tools/patch_gui.py:24-37`：`e_lfanew = u32@0x3C`；检查 `PE\0\0`；`opt = e_lfanew + 24`；`magic` 必须 `0x20B`（PE32+）；`old = u16@opt+68`，写 `2` 到 `opt+68`，写回文件（默认原地；第二参数可另存）。
- 旧实验 `experiments/patch_gui.py` 是同一段的最早版本（只改 2 字节）。
- PE 实测【12-26】：
  | 文件 | 子系统 | 备注 |
  |---|---|---|
  | `experiments/exp2.exe`（未经 patch） | 3 | Rattle 原始输出 |
  | `experiments/exp2_gui.exe`（patch 后） | 2 | — |
  | `experiments/exp1_gui.exe` | 2 | `--image` 版本同样可 patch |
  | `experiments/exp3_ok.exe`、`exp4b.exe` | 3 | 没 patch |
  | `dist/SkyUltra.exe` | 2 | 现役 |
- patch 后 stdout 还能用吗？**能，只要被重定向**：`./exp1_gui.exe > 文件` 输出三行与 console 版完全一致【实测 12-26】；历史文件 `experiments/gui_out.txt` 与 `gui_out_ps.txt` 内容也逐字节相同（76 B）。这就是验证时「GUI 子系统 exe 仍可打日志到文件」的依据。没做的是「patch 后双击是否真无黑窗」的肉眼确认（【仅代码实现，未实测】；二级结论由「subsystem=2 + 进程由 `Start-Process` 启动无控制台」旁证）。
- 副作用/注意：patch 不校验校验和（PE CheckSum 字段本来就为 0 或未更新）；不改进程入口点——Rattle 的入口照常调 `main`，GUI 子系统下无人读 stdout 仅表现为输出丢弃（不崩）。`build.sh` 里只对 exe patch，DLL 不需要。

### 2.3 ③ 命名管道 API（`CreateNamedPipeW`/`ConnectNamedPipe` …）在哪？

**结论：三处都没有——92 个白名单里没有、`std::os::windows` 没声明、现有 `winbridge/ffi.rs` 也没声明。要用只有两条路：写进 `winbridge.dll`（Rust `extern "system"`），或 Rattle 运行时 `LoadLibraryExW`+`GetProcAddress`+`transmute` 动态调。**

证据：
1. 白名单全表（cheatsheet §6.5，源自 `rattle-probe/docs-ref/repo/…known_imports.rt`）里与管道相关的只有 `CreatePipe`（匿名管道，1 个命中）；`CreateNamedPipeW`、`ConnectNamedPipe`、`DisconnectNamedPipe`、`WaitNamedPipeW`、`PeekNamedPipe`、`SetNamedPipeHandleState`、`CancelIoEx` **均无**。
2. 直接 `extern "win64"` 调用会被链接拒。本次重编负例【实测 12-26，输出到 `mktemp -d`，未改 `experiments/`】：
   - `experiments/exp3_bad.rt`（只调 `CreateNamedPipeW`）→ ``error: the program imports `CreateNamedPipeW` from Windows, which is not in the list of functions that it may import``（exit 1）。
   - `experiments/exp3.rt`（声明了 20 多个管道/注册表/事件函数，只在 `if false { touch(); }` 里调用）→ ``error: the program imports `CancelIoEx` from Windows, which is not in the list…``（exit 1）。**`if false` 不算死代码**——用到的符号照样进导入检查。
   - `experiments/exp3_ok.rt`（只调白名单里的 `CreateFileW` `FlushFileBuffers` `WaitForSingleObject` `CreatePipe` `DuplicateHandle` `LoadLibraryExW` `GetProcAddress`）→ 编过，`./exp3_ok.exe` 打印 `exp3_ok linked`【实测 12-26】。
3. `grep -rn NamedPipe rattle-probe/bundle/reference/lib/std/src/os/windows/` → 0 命中；`grep -n 'NamedPipe\|CreatePipe' skyultra/src/winbridge/ffi.rs` → 0 命中（`ffi.rs` 目前只有 kernel32/user32/gdi32/advapi32/shell32 五个 `#[link]` 块的 Win32 声明：`ffi.rs:204-300`，均不含 `*NamedPipe*`）。
4. `skyultra/src/winbridge/` 里没有 `pipe.rs`（目录只有 `ffi gfx icon lib log panel state ui`）——即这一步还没做，和 `gap-remediation.md` G-31 / WP-C 的「`pipe.rs` 必须 Rust」一致。

所以实现控制管道时：把 `CreateNamedPipeW/ConnectNamedPipe/DisconnectNamedPipe/ReadFile/WriteFile/GetNamedPipeClientProcessId/…` 都加到 `winbridge/ffi.rs` 的 `#[link(name = "kernel32")] extern "system"` 块里，由 `pipe.rs` 导出 `wb_pipe_*`；Rattle 只在 `bridge.rt` 里声明这几个 `wb_*`。备选（不推荐，签名自己负责）：`LoadLibraryExW`+`GetProcAddress`（`experiments/exp3_ok.rt` 已证这两个可用；cheatsheet §4.2 有完整样板）。

### 2.4 ④ Rattle↔DLL ABI 细节

**约定**：`unsafe extern "C"` 声明（`src/bridge.rt:34-50`）↔ Rust `#[no_mangle] pub extern "C" fn`（`src/winbridge/lib.rs:34-270`）。两边在 x86-64 上是同一套 Microsoft x64 调用约定（前 4 个整型/指针参数 `rcx/rdx/r8/r9`，浮点另有寄存器；本工程目前**没有任何浮点参数**，全是 `i32`/`usize`/指针）。

| 维度 | 实际做法 | 出处 |
|---|---|---|
| 字符串（Rattle→DLL） | `ptr: *const u8` + `len: usize`，**UTF-8**，**不要求 NUL 结尾**；DLL 用 `slice::from_raw_parts(ptr,len)` + `from_utf8_lossy` 拷成 `String` 存 Owned | `bridge.rt:49-51, 103-105`；`lib.rs:120-136`（`len > 4096` 或 `slot` 越界返回 -1）；`lib.rs:241-250`（`wb_log`） |
| 字符串（DLL→Rattle） | DLL 只往调用方给的缓冲区写 UTF-8 字节并返回字节数（或 -1），不返回 DLL 内指针 | `wb_get_log_path(ptr, cap)`：`lib.rs:225-239`；Rattle 侧 `log_path()` 用 `core::str::from_utf8(&buf[..n])`：`bridge.rt:108-121` |
| 结构体 | `#[repr(C)]`，全部 `i32` 字段；按指针传（`*const WbState` / `*mut WbEvent`）；Rattle 用 `st as *const WbState`、`&mut ev as *mut WbEvent` 取地址 | `WbState` 15 个 `i32`（`bridge.rt:7-24` ↔ `state.rs:66-84`）；`WbEvent { kind, a, b }`（`bridge.rt:26-32` ↔ `state.rs:107-113`） |
| 布尔 | 不传 bool，统一 `i32`：1/0；Rattle 侧 `state::b2i` 转换 | `state.rt:26-28`；`lib.rs:143-146`（`wb_panel_show(bring: i32)`） |
| 返回值 | `i32` 状态码：0 = 成功（`wb_init` 特例：0 成功 / 1 已有实例 / 2 互斥量或线程失败 / 3 UI 未就绪；`wb_set_text`/`wb_set_state` 返回 0 或 -1；`wb_next_event` 返回 1 = 已填充 / 0 = 超时或退出；`wb_system_lang` 0=中文 1=其它；`wb_get_lang_setting` 0 auto/1 zh/2 en） | `lib.rs:30-33, 89-102, 105-118, 120-136, 168-189` |
| 内存所有权 | DLL 先 `*st` **拷贝**再上锁（注释明确说调用方内存属 Rattle）；Rattle 传的结构体都在栈上，调用返回后即失效，DLL 不留指针 | `lib.rs:105-118`；`bridge.rt:62-64` |
| 宽度 | 指针/句柄在 Rattle 侧一律 `usize`（64 位） | cheatsheet §5.4#17；`ffi.rs:13-27` 的 `isize/usize` |
| UTF-16 | 只在 DLL 内部转换（`ffi::wide()` / `wide_raw()`，`ffi.rs:300-307`）——Win32 `*W` 调用与 `DrawTextW` 用；跨边界永远是 UTF-8 | `ffi.rs:300-317`；`panel.rs:124-135` |
| 布局一致性 | 两边都是手抄；`bridge.rt:5-6` 注释「Layouts must match `src/winbridge/state.rs` exactly」。**没有编译期校验** | 风险：`WbState` 加字段要两边同时改（见 §4 坑 1/建议） |

其它观察：
- Rattle 侧的 `bridge.rt` 声明了 16 个 `wb_*`，但 **exe 导入表只有 12 个**（没被调用的 `wb_panel_hide` `wb_panel_visible` `wb_tray_active` `wb_get_log_path` 不进导入表；`wb_debug_panel_rect` 只在 DLL 导出、Rattle 未声明）【实测 12-26：import 表 12 项】。DLL 导出多出来不碍事。
- 没有 `i64`/`f32`/`f64`/按值传结构体/按值返回结构体的先例；用到要先加实验（`experiments/` 就是干这个的）。
- 没有回调进 Rattle 的注册式 API（见 §2.1）。

---

## 3. 可复制代码范式

### 3.1 Rattle 侧：`unsafe extern "C"` 声明 + 薄封装 + 结构体

摘自 `src/bridge.rt`（原样可抄）：

```rust
#![dialect(Rust)]

#[repr(C)]
#[derive(Clone, Copy)]
pub struct WbEvent { pub kind: i32, pub a: i32, pub b: i32 }

unsafe extern "C" {
    fn wb_next_event(ev: *mut WbEvent, timeout_ms: i32) -> i32;
    fn wb_set_text(slot: i32, ptr: *const u8, len: usize) -> i32;
    fn wb_log(ptr: *const u8, len: usize) -> i32;
}

pub fn next_event(timeout_ms: i32) -> Option<WbEvent> {
    let mut ev = WbEvent { kind: 0, a: 0, b: 0 };
    let got = unsafe { wb_next_event(&mut ev as *mut WbEvent, timeout_ms) };
    if got != 0 { Some(ev) } else { None }
}

pub fn set_text(slot: i32, text: &str) -> i32 {
    unsafe { wb_set_text(slot, text.as_ptr(), text.len()) }   // UTF-8 字节指针 + 字节长度
}
```

要点：块必须写 `unsafe extern "C"`；`&str` 的 `.as_ptr()/.len()` 就是 UTF-8 指针与字节数（`&str` 不加 NUL，DLL 也不要求）；所有 `wb_*` 都套一层安全函数，业务模块不直接写 `unsafe`。

### 3.2 Rust DLL 侧：`#[no_mangle] pub extern "C" fn`

```rust
#[no_mangle]
pub extern "C" fn wb_set_text(slot: i32, ptr: *const u8, len: usize) -> i32 {
    if slot < 0 || slot as usize >= NUM_SLOTS || len > 4096 { return -1; }
    let s = if ptr.is_null() || len == 0 { String::new() } else {
        let bytes = unsafe { std::slice::from_raw_parts(ptr, len) };
        String::from_utf8_lossy(bytes).into_owned()          // 拷一份，调用方指针不跨调用保存
    };
    if let Ok(mut g) = state::bridge().0.lock() { g.texts[slot as usize] = s; }
    ui::notify_refresh();
    0
}
```

要点：
- `#[no_mangle] pub extern "C" fn` 就是导出（`lib.rs` 17 个 `wb_*` 全部这样）；文件名 `lib.rs` 是库入口约定，`--crate-type cdylib`。
- 入参先判空、判越界（`lib.rs:122`、`228`）；锁用 `if let Ok(mut g)`，不 `unwrap`（DLL 里 panic 跨 FFI 是灾难）。
- `#[allow(non_snake_case)]`（`lib.rs:8`）只是为了给 Win32 FFI 名字让路。
- 同文件模块：`mod ffi; mod gfx; mod icon; mod log; mod panel; mod state; mod ui;`（`lib.rs:10-16`）。
- Win32 声明写在 `ffi.rs`，用 `#[link(name = "kernel32")] extern "system" { pub fn CreateMutexW(...) -> HANDLE; }`（`ffi.rs:204-384`）；`lpfnWndProc` 回调类型是 `extern "system" fn(HWND, UINT, WPARAM, LPARAM) -> LRESULT`（`ffi.rs:27`），窗口过程写成 `extern "system" fn bridge_wndproc(...)`（`ui.rs:390`）。

### 3.3 DLL 缺失 / 导出不符的行为

- **链接期**：`--image` 读 DLL 导出表（只读，不执行）。DLL 缺被调用的导出 → 构建失败 ``error: dll2.dll lacks `rattle_tick`…``（cheatsheet §4.3）。只声明不调用的不导入。
- **运行期**：DLL 不在 exe 旁边 → 进程起不来（`0xC0000135`，Git Bash 127），桌面运行会弹系统「找不到 winbridge.dll」对话框（cheatsheet §4.3，探针实测）。所以 `dist/` 必须两个文件一起分发；临时把 exe 单独拷走会“静默起不来”。
- 缺导出（DLL 旧、exe 新）→ `0xC0000139`（cheatsheet 标【文档，未实测】）。

### 3.4 线程

- **Rattle 侧**：`std::thread::spawn` 可用（cheatsheet §3.3 探针：100 次 spawn/join、Condvar ping-pong 均 OK），但现工程**只有一条线程**（main），阻塞在 `wb_next_event(-1)`（`app.rt:83-85`）。
- **DLL 侧 UI 线程**（`lib.rs:50-64` + `ui.rs:499-580`）：
  ```rust
  let (tx, rx) = mpsc::channel::<()>();
  thread::Builder::new().name("skyultra-ui".to_string()).spawn(move || { ui::ui_thread(tx); })?;
  let _ = rx.recv();          // 等 UI 线程建完窗口（ui_thread 里 RegisterClassExW/CreateWindowExW 成功后 rx.send(())）
  ```
  UI 线程里：建类 `SkyUltraBridge` / `SkyUltraPanel` → 隐藏桥窗口 + 面板窗口（`WS_POPUP|WS_EX_TOOLWINDOW|WS_EX_TOPMOST`）→ `SetTimer` → `refresh_tray()` → `GetMessageW` 循环 `TranslateMessage/DispatchMessageW`（`ui.rs:499-580`）。
- **跨线程请求**：Rattle 线程调 `wb_panel_toggle()` 等 → `ui::request_*` 用 `SendMessageW(bridge_hwnd, WM_APP_*, …)` 同步派给 UI 线程（`ui.rs:587-627`）；`wb_set_state/wb_set_text` 用 `SendMessageW(WM_APP_REFRESH)` 让 UI 线程重绘托盘/面板（`ui.rs:587-594`）。
- **死锁规则**（`ui.rs:4-6` 注释）：**持 `bridge()` 互斥量时绝不能调 `request_*`**（UI 线程读状态也要锁同一把）；`lib.rs:110-117` 的 `wb_set_state` 先拷贝再上锁，锁在调 `notify_refresh()` 前已释放（`if let Ok(mut g) = …` 块结束时 drop）。
- **DLL 里起工作线程**的样板：`std::thread::spawn(move || …)`（`experiments/exp_dll.rs:38-45`）；线程 join 用 `JoinHandle::join()`（`lib.rs:74-83` 的 `wb_shutdown` 里 join UI 线程）。

### 3.5 定时器

- DLL：`SetTimer(bridge_hwnd, TIMER_ID=1, TIMER_MS=1200, null())`（`ui.rs:22-23, 566`）→ `bridge_wndproc` 的 `WM_TIMER` 分支把 `EV_TIMER_TICK` 推进事件队列（`ui.rs:403-408`）→ Rattle 每 1.2 s 收到一次 `EV_TIMER_TICK`（`events.rt:8`；`app.rt:108-111` 目前是空分支，留给后续探测节拍）。进程退出时 `KillTimer`（`ui.rs:376`）。
- Rattle 侧**没有**定时器 API：周期性工作挂在 `EV_TIMER_TICK` 上，或自己开线程 `thread::sleep(Duration::from_millis(n))`（`std::time::{Duration, Instant}` 探针可用，cheatsheet §3.2）。
- 现有 `EV_TIMER_TICK` 代价：即使面板隐藏也每 1.2 s 唤醒一次 Rattle 循环——后续做高频探测时注意别在 tick 里做重活。

### 3.6 验证专用开关（生产代码里就有，后续保留或删除由 lead 定）

| 环境变量 | 作用 | 出处 |
|---|---|---|
| `SKYULTRA_PANEL_NOACTIVATE=1` | 显示面板时 `ShowWindow(SW_SHOWNOACTIVATE)`、不 `SetForegroundWindow/SetFocus`（不抢前台焦点，用于别的程序占着前台时做验证） | `ui.rs:172-178, 202-214` |
| `SKYULTRA_MENU_PROBE_FILE=<路径>` | 弹出菜单**不真的弹出**（`TrackPopupMenu` 会激活 owner 抢输入），改读文件里第一个整数当「所选命令 id」（0=关闭）。托盘菜单 id：1 打开面板 / 2 切换全部 / 3 退出（`ui.rs:27-29`）；面板溢出菜单 101–107（`ui.rs:32-38`） | `ui.rs:249-256, 271-284, 320-343` |

---

## 4. 踩坑清单

**本次验证中发现 / 复核过的（有证据）**

1. **只发 `WM_APP_QUIT` 关不掉干净的进程**。用 `PostMessage(bridge_hwnd, 0x8006, …)` 直接发 `WM_APP_QUIT`（`ui.rs:19, 440-441`）→ UI 线程走 `shutdown_ui`：托盘移除、`PostQuitMessage`、消息循环结束（日志 `ui: message loop ended`），但 **Rattle 线程还阻塞在 `wb_next_event(-1)` 上**（`exiting` 只有 `wb_shutdown` 里的 `state::set_exiting()` 才置位，`state.rs:176-181`），于是进程成僵尸：托盘没了、互斥量还占着、再启动任何实例都返回「another instance」。**实证**：2026-12-26 23:21:15 那次（旧进程 pid 83156），日志停在 `ui: message loop ended`，之后没有 `wb_shutdown: done`/`skyultra: exit`，进程直到 23:22 被 `Stop-Process -Force` 才死。**正确关闭路径**：托盘菜单「退出」→ `EV_QUIT`（`ui.rs:300` → `app.rt:134-137` → `break` → `bridge::shutdown()`），日志顺序为 `skyultra: quit requested` → `panel: hidden reason=quit` → `tray: icon removed` → `ui: shutdown requested` → `ui: message loop ended` → `wb_shutdown: done` → `skyultra: exit`。验证脚本里退出用 `SKYULTRA_MENU_PROBE_FILE` 写 `3` + 右键（见 §5.2）。
2. **别在旧进程还在时验证**。旧进程持有 `Local\SkyproWindowsInstance`（`lib.rs:36-45`）与两个窗口类，新实例静默 `exit 0`（日志 `wb_init: another instance holds…`），`slice_probe.ps1` 的 `FindWindow` 会找到**旧进程**的窗口。开跑前先 `Get-Process SkyUltra` 确认为空（本次第一轮就踩了：以为是新 pid 89872 的面板，其实是 83156 的）。
3. **`pe_info.py` 的导出解析是坏的**：`experiments/pe_info.py:27` 用 `'<IIHHIIII'`（8 个值）解 10 个变量 → `ValueError: not enough values to unpack (expected 10, got 8)`；一进到 `export_rva != 0` 的 DLL 就崩（exe 没导出表所以前面都“看起来正常”）。本次列导出名改用内联 Python。该文件在只读区，未改。
4. **`if false` 不是死代码**：`experiments/exp3.rt` 把 20 多个白名单外函数的调用放进 `if false { touch(); }`，照样在链接期报 `not in the list`（本次重编确认，见 §2.3）。要「留声明不触发检查」只能声明不调用（cheatsheet §4.1 也这么写）。
5. **`no_mangle` 不等于导出**：见 §2.1 —— `.rt` 里 `#[unsafe(no_mangle)] pub extern "C" fn` 编写没错，但不产生 PE 导出项；别据此设计 DLL 反调。

**从代码/文档看得到的工程性坑（历史沉淀）**

6. **注释里的路径过期**：`src/winbridge/state.rs:11` 写「must match `skyultra/src/main/events.rt`」、`:29` 写「`skyultra/src/main/texts.rt`」——实际文件是 `skyultra/src/events.rt`、`skyultra/src/texts.rt`（`src/` 下扁平）。照注释找会扑空。
7. **两边常量各抄一份**：事件号 `EV_*`（`events.rt:5-20` ↔ `state.rs:12-27`）、槽位 `SLOT_*`（`texts.rt:12-43` ↔ `state.rs:30-62`）、`WbState`/`WbEvent` 布局（`bridge.rt:7-32` ↔ `state.rs:66-113`）。没有生成器也没有编译期断言——改一处必须改另一处；建议加一个 `wb_abi_check(size: usize) -> i32` 或至少 `wb_state_sizeof()` 的启动断言（见 architecture.md 建议）。
8. **`--image` 用 Windows 路径**（`build.sh:62` 的 `pwd -W`）；用 `/d/...` 形式能不能过没试，脚本里已经绕开了。
9. **rustc 在 MSVC 目标下会留 `.exp/.lib/.pdb`**：`build.sh:44-45` 显式清理；`experiments/` 目录里就剩着 `exp_dll.dll.exp/.lib/.pdb`（历史实验产物）。
10. **DLL 依赖 `VCRUNTIME140.dll` 与 `api-ms-win-crt-*`**（import 表实测）；exe 依赖 `api-ms-win-core-synch-l1-2-0.dll`（`WaitOnAddress/WakeByAddress*`，Rattle std 的同步原语）——本机 Win11 自带；换机分发时要确认 VC 运行库存在（未实测缺库场景）。
11. **增量只盯 `src`**：改 `tools/patch_gui.py`、`build.sh`、`toolchain/**` 不会触发重建（§1.3）。`./build.sh clean` 后再建。
12. **日志里能看到 `tray: icon added active=0 dark_taskbar=false`**：`system_taskbar_dark()` 读 `HKCU\…\Themes\Personalize\SystemUsesLightTheme`（`ui.rs:67-76`），本机浅色任务栏 → `dark=false`，图标取深色描边。不是坑，验证时别误读成“托盘状态 0 = 未就绪”的意思（两者不同：`active` 是开关数）。
13. **Rattle 侧 panic 直接 `0xC000001D` 终止、不跑析构**（cheatsheet §2.10）——退出复位、关互斥量、关钩子这类清理必须显式调（`app.rt:139-142` 的 `bridge::shutdown()` 就是这个用意）。
14. **Rattle 循环 `wb_next_event(-1)` 的返回语义是「超时或退出都返回 0」**（`state.rs:155-174`：`exiting` 为真时 `None`）。`app.rt:84-87` 遇到 `None` 直接 `break`——只有 `exiting` 被置位才会 `None`；而阻塞态下没人置位就会一直等（见坑 1）。

---

## 5. 竖切片验证记录

> 时间：2026-12-26 23:21–23:22（Asia/Shanghai，本机本地时间）。全程不抢前台焦点：`SKYULTRA_PANEL_NOACTIVATE=1` + `SKYULTRA_MENU_PROBE_FILE`（§3.6），面板仅短暂显示约 1 s 后关闭。未新增/改动任何仓库文件（菜单探针文件写在 `%TEMP%`，用完删除）。

### 5.1 已有产物（#7/#11 留下）

| 产物 | 事实 |
|---|---|
| `skyultra/verify/panel_gate_zh.png` | 372×359，门槛视图，标题 `Skypro`/`v0.1.0`/副标题 `完成准入校验后自动解锁开关`/琥珀胶囊 `未就绪`，三行 `窗口捕获接口（已就绪 Win10 2004+）` `低级输入钩子（安装失败，请点击重试 重试）` `内核虚拟 HID 驱动（需安装签名 Interception 或 VHF 驱动 一键安装）`，底栏 `测试` `...`，脚注「零进程注入 / 无 Hook…WDA_EXCLUDEFROMCAPTURE」【本次 Read 图像确认】 |
| `skyultra/verify/panel_ready_zh.png` | 372×277，解锁视图，`已就绪` 绿胶囊、`底层镜像 · 内核虚拟 HID`、两行 `防截屏窗口镜像（受保护窗口: 3 镜像: 2）`/`内核虚拟 HID 输入（后端: Mock 转发: 12）` + `已开启` 两个开关，统计行 `帧数: 345 · DWM跨进程屏蔽: 2 · Unicode直通: 12`【本次 Read 图像确认】 |
| `%LOCALAPPDATA%\Skypro\logs\skyultra.log` 21:32–21:50 段 | 旧记录：21:32:46 `wb_init: ready=1 pid=78048`、`skyultra: started … ready=0`；21:32:53 二次启动 `another instance holds Local\SkyproWindowsInstance; exiting`；21:34:19 托盘左键 → `panel: shown frame=(1143,1071,372,359) ready=false bring=true`；21:34:28 `panel: hidden reason=deactivate`；21:50:22 `--mock-ready` 启动 ready=1；21:50:31 `frame=(2178,1153,372,277) ready=true … noactivate=true`；21:50:44 `panel: hidden reason=esc`（这两段日志对应上面的两张 PNG：文件时间 21:34:20.0 与 21:50:43.6） |

### 5.2 本次复跑（干净实例）

前置：`Get-Process SkyUltra` 为 0（先 `Stop-Process -Force` 了坑 1 的僵尸 83156）。

**A. 构建为最新**：`./build.sh` → `build: winbridge.dll up to date` / `build: SkyUltra.exe up to date`，0.13 s。

**B. 就绪视图（`--mock-ready`）**
```
PID=89872
info: bridge hwnd visible=False size=136x39 pid=89872
      panel  hwnd visible=False size=372x359 pid=89872          ← 创建时按门槛高度（ui.rs:552 PANEL_H_GATE）
second instance: exit=0                                          ← 单实例：第二次启动静默退出
tray-left → panel visible=True rect=(1555,1153,1927,1430) size=372x277 pid=89872   ← 就绪后切为 277 高
tray-right（菜单探针 cmd=3）→ first exited=True exitcode=0
```
新日志（节选；`skyultra.log` 里每行前面有 `2026-12-26 ` 的日期前缀，这里只保留了 `[HH:MM:SS.mmm]`）：
```
[23:21:29.042] tray: icon added active=0 dark_taskbar=false tip=Skypro
[23:21:29.043] ui: thread started
[23:21:29.043] wb_init: ready=1 pid=89872
[23:21:29.051] skyultra: started lang=0 setting=0 system=0 ready=1 mock_ready=1 mock_lang=-1
[23:21:30.981] wb_init: another instance holds Local\SkyproWindowsInstance; exiting
[23:21:30.981] skyultra: another instance is already running; exiting
[23:21:32.321] tray: left click
[23:21:32.334] panel: shown frame=(1555,1153,372,277) ready=true bring=true noactivate=true
[23:21:32.334] skyultra: panel shown ready=1
[23:21:33.180] tray: right click
[23:21:33.180] tray: menu probe (not shown) items=3 [1=open,2=toggle,sep,3=quit] cmd=3
[23:21:33.180] skyultra: quit requested
[23:21:33.181] panel: hidden reason=quit
[23:21:33.182] tray: icon removed
[23:21:33.183] ui: shutdown requested
[23:21:33.183] ui: message loop ended
[23:21:33.184] wb_shutdown: done
[23:21:33.184] skyultra: exit
```

**C. 门槛视图（不带 `--mock-ready`）**
```
PID=89376
tray-left → panel visible=True rect=(1679,1071,2051,1430) size=372x359 pid=89376
log: skyultra: started lang=0 setting=0 system=0 ready=0 mock_ready=0 mock_lang=-1
     panel: shown frame=(1679,1071,372,359) ready=false bring=true noactivate=true
tray-right（探针 cmd=3）→ exited=True exitcode=0（日志同上，含 wb_shutdown: done / skyultra: exit）
```

**D. ABI 实验复跑**：`./exp4b.exe` → `spawn_thread_sum(100) = 5050` / `cb on dll thread: 112`；`./exp3_ok.exe` → `exp3_ok linked`；`./exp1_gui.exe > 文件` → 三行输出与 `experiments/gui_out.txt` 一致。

**E. PE 检查**：见 §2.2 表与 §2.4（导出 17 个 `wb_*`（列表见 architecture.md §3）、exe 导入 `winbridge.dll` 12 个符号）。

**F. 复跑负例**：`exp3.rt` / `exp3_bad.rt` 重编到临时目录（见 §2.3）。

**验证后状态**：`Get-Process SkyUltra` = 0（无残留进程）；`%TEMP%` 探针文件已删；`dist/` 未变（仍为 21:48:36 的构建）。

### 5.3 这次验证覆盖到 / 没覆盖到

- 覆盖：启动到托盘（`wb_init ready=1`）、单实例互斥（第二次启动退出 0 + 日志行）、托盘左键显示面板、两种视图高度（372×277 / 372×359）、锚定位置、菜单探针右键→命令 3→退出、干净退出日志链、退出码 0。
- 锚定位置核对：三种高度的底边一致——门槛 `y=1071,h=359` → `y+h=1430`；就绪 `y=1153,h=277` → `1430`；历史记录 `(1143,1071,372,359)` / `(2178,1153,372,277)` 相同。对应 `panel::anchored_frame` 的「任务栏在底部」分支（`panel.rs:82-84`：`y = work.bottom - h - BAR_GAP`）之后又被 `y > work.bottom - h - EDGE_MARGIN(10)` 的夹取（`panel.rs:92-94`）压到 10px 边距 → `work.bottom = 1430 + 10 = 1440`；`x` 随光标（`anchor.x - w/2` 再夹取）在几次运行里是 1143/1381/1385/1555/1679/2178（光标位置不同）。只观察到「任务栏在底部」这一分支；顶/左/右分支【仅代码实现，未实测】。
- 没覆盖（本次刻意不抢焦点、不开界面）：`TrackPopupMenu` 真弹出与选择（只走了探针）、`WM_ACTIVATE` 点外关闭、`ESC` 键（历史上 21:50:44 有 `reason=esc` 记录）、`panel-click` 命中测试、托盘右键菜单第 1/2 项、`--mock-lang=zh/en` 切换、`EV_PANEL_BTN_TEST` 切换文案。
- 「单实例」的证据是**日志行 + 第二次启动进程 exit=0**，不是直接探测互斥量内核对象；窗口尺寸/位置来自 `slice_probe.ps1 info` 的 `GetWindowRect`。
