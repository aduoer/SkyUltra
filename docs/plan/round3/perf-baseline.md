# R11 性能基线（只测不优化 · 2026-12-28）

> 范围：`skyultra/`（Rattle 主程序 `SkyUltra.exe` + Rust `winbridge.dll`）。约束：全程 `--mock-ready`
> 纯 relay 路径（mock VHID 后端不发真实输入）；不 UAC、不改驱动、不改系统设置、不弹窗抢焦点。
> 原始数据全部落在 `docs/plan/round3/perf-data/`，本文表格里的每个数字都能从对应文件里抄出来。

## 0. 机器与环境

- Windows 11，AMD Ryzen 9 9950X3D（32 逻辑 CPU），QPC 频率 10.0 MHz（**QPC 量子 = 100 ns**），
  TSC 4.29 GHz（用 QPC 标定，1 TSC tick ≈ 0.233 ns）。
- **QPC 100 ns 的粒度分辨不了亚微秒热路径**（基线里大量 0/100 ns 的台阶）。所以热路径基准用
  `RDTSC`（invariant TSC，校准到 QPC）打点，单位 ns；QPC 仍保留做粗校（freq 打印在输出第一行）。
  任务要求的「QPC 打点」：本机 QPC 最小单位就是 100 ns，µs 级分布用 QPC 也成立；精度不足处
  用 TSC 补，两把尺子在同一份输出里（`qpc freq=10.0 MHz ... tsc calibration`）。
- `rustc 1.99.1`；build：`cd skyultra && ./build.sh`（基线 commit `6e114c2`，dist 未改动）。

## 1. 基准怎么跑（命令）

```bash
cd skyultra
# 1) 进程内热路径（#[path] 直接 include src/winbridge 的 ffi/log/state/vhid/relay/hooks 原文件，
#    调的就是 LL 钩子回调和 relay worker 调的函数；sink 用内存 sink，无光标/无窗口/无驱动）
bash tools/perf/run_hotpath.sh                       # latency throughput micro gate 全跑
bash tools/perf/run_hotpath.sh watchdog              # 看门狗时序（仅键盘项，mock 后端，安全）

# 2) 进程级（真 SkyUltra.exe --mock-ready，独立测试注册表键 Software\SkyUltraR11Perf）
python -I tools/perf/proc_bench.py --only startup --startup-runs 5
python -I tools/perf/proc_bench.py --only idle --idle-seconds 10
python -I tools/perf/pipe_publish_bench.py           # 控制管道 RTT + publish() 阻塞代价

# 3) 回归基线
./build.sh                                           # verify_dist: OK (19 checks)
./dist/SkyUltra.exe --self-test                      # PASS 128/128
./dist/SkyUltraTester.exe --self-test                # 41 PASS / 0 FAIL
~/.cargo/bin/rustc.exe --edition 2021 --test src/winbridge/lib.rs -o "$TEMP/wb_tests.exe" && "$TEMP/wb_tests.exe"   # 62 passed
bash src/tester/build.sh test                        # 89 passed
python -I tools/control_pipe_test.py --reg-key 'Software\SkyUltraR11Perf'   # 46 passed（实例运行中）
```

安全说明：`hotpath_bench.exe` 用 `--mock-ready` 启动 → `vhid::mock_ready_enabled()` 命中 argv，`vhid::tick()`
选 mock 后端。latency/throughput 段的 worker 是生产 `process_item` 的克隆 + 内存 sink（同 relay.rs 测试
`FakeSink` 形状），**没有任何 SetCursorPos / 窗口 / 设备 IOCTL**。micro 段的 `SetCursorPos` 用来回写
「刚读到」的同一坐标（光标不动）；`gate` 段起的是真实 `relay::start()`（真实 worker + 真实 50 ms poll
线程），但从不入队任何 item，生产 `RealSink` 不会执行。进程级脚本启动实例时预置
`DisclaimerAcceptedVersion=1`、`SKYULTRA_PANEL_NOACTIVATE=1`，退出走 `SKYULTRA_MENU_PROBE_FILE=3`
（tray 右键 → 探针菜单 quit），全程不弹面板、不抢焦点。

---

## A. 中继热路径时延（基线）

单飞（single-flight）：主线程按生产钩子回调的调用序列 `decide_mouse_hook → build_mouse_item →
enqueue_from_hook` 入队 1 个 item，等 worker 把 sink 调用做完（`process_item` 返回、`vhid_relay`
计数 +1）再发下一个。分两档：`gap=0`（连发，worker 热/刚好在等）与 `gap=200µs`（sleep 200µs 强迫
worker 睡进 condvar —— 真实 1 kHz 鼠标事件的形态）。单位 ns，n=20000 / 5000。

摘自 `perf-data/baseline_hotpath.txt`：

| 场景 | 阶段 | min | p50 | p95 | p99 | max | mean |
|---|---|---:|---:|---:|---:|---:|---:|
| moves,gap=0 | 钩子体（decide+build+enqueue） | 42 | 43 | 344 | 473 | 23392 | 118 |
| | wake（enqueue 返回 → dequeue 返回） | 0 | 280 | 366 | 581 | 246304 | 308 |
| | worker process_item → sink 返回 | 43 | 86 | 129 | 129 | 10320 | 104 |
| | 观测尾（worker 发布 → 生产者读到） | 86 | 193 | 236 | 279 | 25800 | 206 |
| | **TOTAL 钩子入口 → sink 返回** | 473 | **687** | 946 | 1247 | 263246 | 737 |
| moves,gap=200µs | 钩子体 | 344 | 4386 | 9503 | 12427 | 26660 | 5056 |
| | wake | 1914 | 3354 | 5974 | 10280 | 112144 | 3688 |
| | worker process_item → sink 返回 | 86 | 258 | 1290 | 1591 | 12255 | 417 |
| | **TOTAL** | 5332 | **8471** | 16297 | 23177 | 113004 | 9538 |
| clicks,gap=0 | **TOTAL** | 430 | **645** | 1032 | 1204 | 193801 | 729 |
| clicks,gap=200µs | 钩子体 | 86 | 4257 | 7869 | 9761 | 33712 | 4648 |
| | wake | 1914 | 3290 | 4949 | 7439 | 99524 | 3486 |
| | worker process_item → sink 返回 | 129 | 301 | 989 | 1161 | 3397 | 394 |
| | **TOTAL** | 5117 | **8299** | 13287 | 17544 | 100233 | 8886 |

读法：
- **连发热路径** ≈ 0.69 µs（钩子入口 → worker sink 返回）；其中 process_item 86 ns（2 次队列互斥锁 +
  分类 + 微步计算，sink 是内存的）。
- **隔一段空闲后唤醒** ≈ 8.3–8.5 µs：钩子体 4.3–4.4 µs（worker 在睡时 `enqueue` 里的
  condvar 通知是系统调用）、唤醒调度 3.0–3.4 µs、process_item 0.26–0.30 µs。
- 尾延迟 max 到 100–260 µs 是调度/中断噪声（不是代码路径）。

关于「钩子 → 目标窗口收到消息」端到端：`--mock-ready` 下中继是 swallow 注入事件、mock 后端又不
产出任何输入，目标窗口**收不到消息**，所以这一项在 mock 路径上 **N/A**。真实驱动路径上一轮实机
观测过（`docs/plan/round2/wpM-acceptance-pass-report.md` A35：注入→中继 LeftDown 时延 ≈1 ms 量级），
本轮不注入真实输入，不复测，见 `perf-report.md` 的诚实边界。

## B. 每事件 CPU / 吞吐（基线）

| 指标 | 基线值 | 来源 |
|---|---:|---|
| worker `process_item`（记忆 sink，连续 20 万按钮事件） | **26.5 ns/事件 → 37,768,109 items/s** | baseline_hotpath.txt |
| 钩子入队速率（20 万 move 事件，含 coalescing，worker 并发排空） | **14,052,544 原始事件/s（71.2 ns/事件）**，worker 实收 25,812 item | 同上 |
| 持续饱和 click 洪流 1.0 s（有界队列 256，溢出→重置） | 尝试 14,038,064/s，**投递 2,677,049 items/s**，overflow_resets 44,553 | 同上 |

隔离 micro（基线，ns）：`monitor_bounds_at`（MonitorFromPoint+GetMonitorInfoW）p50 **50–60**；
`GetCursorPos` p50 310–330；`GetCursorPos+SetCursorPos(同点)` p50 **1854–1974**（⇒ SetCursorPos ≈1.5 µs）；
`vhid::send_pointing`(mock 后端、真 manager 锁) p50 9.8–10；`RelayQueue::enqueue`（无等待者）p50 **19.8**；
`RelayQueue::try_dequeue` 空队列 p50 9.8–10。

## C. 空闲开销（基线）

### C.1 源码里的每一条「定时器 / 轮询」

| 位置（线程） | 周期 | 作用 | 基线 idle 唤醒 |
|---|---|---|---:|
| `relay.rs::poll_loop`（skyultra-relay-poll） | `Sleep(50)` 固定 **20 Hz** | `update_swallow()`（swallow 门）；`vhid::tick()`（500 ms 探针刷新 / 2 s select 重试）；`watchdog_tick()`；每 1000 ms `hooks::self_check_tick()` | **20.2 ctx/s**（测量） |
| `relay.rs::worker_loop`（skyultra-relay-worker） | `try_dequeue(100 ms)` 超时 **10 Hz** | 只为检查 `RELAY_RUNNING` 后重进循环；无事件时纯空转醒来 | **10.0 ctx/s**（测量） |
| `ui.rs` 桥窗口 `SetTimer(TIMER_ID, 1200)` | 1200 ms | 推 `EV_TIMER_TICK` → Rattle `handle_timer_tick` 读 hooks/vhid 缓存/计数器，变了才 publish | ui 线程合计 2.2 ctx/s（含其它消息） |
| `mirror.rs` worker | 250 ms（有镜像 66 ms） | 枚举窗口、跟踪 WDA 窗、PrintWindow 抓帧计数 | **8.9 ctx/s**（=4 次醒×2），**占基线 idle CPU 全部** |
| `dlg.rs` TOAST_TIMER 2600 ms | 一次性 | Toast 自动关闭 | 仅 toast 显示时 |
| `clip.rs` Sleep(15) | 循环 | 剪贴板重试，仅复制操作时 | 0 |
| `hooks.rs` self_check 重装节流 5000 ms | 5 s | 仅 hooks 想要但未就绪时 | 0 |
| `hooks.rs::stop_thread` Sleep(10) 轮询 | 10 ms | 仅 shutdown | 0 |
| `state::wait_event(-1)`（Rattle 主线程） | 阻塞 | 等事件 | 0 |
| `pipe.rs` `ConnectNamedPipe` / 客户端 `ReadFile` | 阻塞 | 控制管道 | 0 |
| 命名管道 `recv_timeout(3000/300)` | 超时 3 s | 仅命令在途时 | 0 |
| `driver.rs` `WaitForSingleObject(process, …)` | 阻塞 | 仅驱动安装时 | 0 |
| `lib.rs` tester watcher `WaitForSingleObject(INFINITE)` | 阻塞 | Tester 子进程守卫 | 0 |
| `vhid::tick`（在 poll 线程里） | 500 ms（ready）/ 2000 ms（未就绪） | `backend.probe()`（真实后端 = IOCTL/is_{kbd,mouse}） | 并入 poll |

### C.2 实测（`perf-data/baseline_proc_idle.txt`，10 s 窗口，`--mock-ready`，默认 mirror ON / vhid ON）

```
memory: working_set=12.7 MB peak_ws=12.7 MB private=350.4 MB commit=350.4 MB page_faults=3501
process CPU: 31.25 ms in 10.00s = 0.3125 % of one core
tid      name                    prio  cpu_ms   cpu_%1core  ctx_sw/s
46432    skyultra-mirror          0    31.250   0.3125       8.9
10072    (unnamed)                0     0.000   0.0000       0.8
9984     skyultra-ui             0     0.000   0.0000       2.2
4668     skyultra-hooks          2     0.000   0.0000       0.0
28504    skyultra-relay-worker    15    0.000   0.0000      10.0
51356    skyultra-relay-poll      0     0.000   0.0000      20.2
```

- 每线程 CPU 用 `GetThreadTimes`，**粒度 15.625 ms**（10 s 窗口里 0 → <0.16%，15.6 ms = 0.16%，31.2 ms = 0.31%）；
  ctx/s 用 `Win32_PerfRawData_PerfProc_Thread` 两次采样差分（约 16 s 窗口）。线程名来自
  `GetThreadDescription`（Rust `thread::Builder::name`），未命名的几条是 Rattle 主线程 / 管道 / 等。
- **空闲时全部可测 CPU 都花在 mirror worker**（0.16%–0.31% 单核，4 次醒/秒 + 每次枚举窗口/PrintWindow 计数）。
  relay 两个线程 CPU 低于 15.6 ms 量子，但 ctx/s 能看见：worker 10/s + poll 20/s = **30 次唤醒/秒**。

## D. 启动时间（基线）

`perf-data/baseline_proc_startup.txt`（5 次，`--mock-ready`，独立 reg key，`NOACTIVATE`）；
t = 从 `Popen` 返回前一刻起算的秒表毫秒；log 列用 `skyultra.log` 每行毫秒时间戳差分：

| run | launch→status ok (ms) | launch→ControlPipePath 写入 (ms) | first log→`started` (ms) | first log→pipe listening (ms) | 退出耗时 (ms) |
|---:|---:|---:|---:|---:|---:|
| 1 | 99.6 | 62.7 | 45.0 | 46.0 | 43.2 |
| 2 | 98.2 | 60.2 | 44.0 | 46.0 | 48.7 |
| 3 | 100.2 | 60.9 | 43.0 | 44.0 | 46.7 |
| 4 | 99.4 | 62.2 | 46.0 | 48.0 | 45.9 |
| 5 | 93.7 | 59.1 | 43.0 | 44.0 | 52.6 |

- **launch→控制管道可用（status ok）≈ 93.7–100.2 ms（均 98.2 ms）**；其中进程创建+加载+首行日志前 ≈ 15 ms
  （60 − 45），DLL/Rattle 内部 ≈ 45 ms，之后 registry 轮询 + 首次 status ≈ 38 ms（首次 status 撞上
  启动后的第一次 publish，见 §F）。
- 内部 45 ms 的日志时间线（一次逐毫秒采样）：首行 05.648 → hooks 安装 05.650（+2）→ `vhid: selected mock`
  05.671（**+21**，hooks::install 的 10 ms `Sleep` 轮询）→ relay_start + dpi 日志 05.671 → tray icon state
  05.691（**+20**，publish 的 ~96 次同步 `SendMessage`）→ started 05.692 → pipe 05.694。
- 退出 43–53 ms。

## E. 内存（基线）

| 指标 | 值 | 备注 |
|---|---:|---|
| 工作集 Working Set | **12.6–12.7 MB** | Peak = WS |
| Private / Commit | **350.4 MB** | `Get-Process` 交叉核对一致（PrivateMemorySize64=367,374,336 含共享映射差） |
| 虚拟地址保留 | ≈4.78 GB | Rattle 运行时 heap 保留，观测项 |
| Page faults | ~3,500 | 启动后 |

## F. 开关生效延迟 / publish 代价（基线，额外两项）

| 指标 | 基线 | 来源 |
|---|---:|---|
| `flag FLAG_VHID_SWALLOW 置位` → `swallow_enabled()` 变 true（真实 relay 线程，in-process，n=30，随机相位 0–50 ms） | min 989.6 / **p50 28,801.7** / p95 48,682 / max 49,644.7 / mean **26,122.3 µs** | baseline_hotpath.txt |
| 控制管道一条会触发 `publish()` 的命令后，紧跟的 `status` 往返（= publish 阻塞 Rattle 事件循环） | **19.27–20.27 ms**（稳态 status 往返 0.69–0.76 ms ⇒ publish ≈ 18.6–19.5 ms） | baseline_publish.txt |
| 稳态 `status` 控制管道往返 | 0.67–0.76 ms | baseline_publish.txt |
| 看门狗（基线口径，源码常量） | mouse 1500 ms / kbd 3000 ms，50 ms 轮询粒度 | relay.rs |

publish ≈ 19 ms 的构成：`texts::push_all` 写 ~96 个文本槽，每个 `wb_set_text` 都 `SendMessageW(WM_APP_REFRESH)`
**同步**往返 UI 线程（UI 线程每收到一次就跑 `refresh_tray + relayout + InvalidateRect`），再加
`set_flags/set_menu_flags/set_update_ver/set_state` 各自的 `notify_refresh` ≈ 100 次同步往返。

---

## 原始数据文件（`docs/plan/round3/perf-data/`）

| 文件 | 内容 |
|---|---|
| `baseline_hotpath.txt` | `run_hotpath.sh` 全量：latency / throughput / micro / gate（基线） |
| `baseline_proc_startup.txt` | `proc_bench.py --only startup` 5 次 |
| `baseline_proc_idle.txt` | `proc_bench.py --only idle` 10 s |
| `baseline_publish.txt` | publish 阻塞代价的临时测法原始 stdout（当时脚本未落盘，后补脚本等价） |
| `after_hotpath.txt` / `after_proc_startup.txt` / `after_proc_idle.txt` / `after_publish.txt` / `after_control_pipe_46.txt` | 优化后复测（见 `perf-report.md`） |
