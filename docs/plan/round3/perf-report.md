# R11 性能报告：第一性原理拆解 → 基线 → 优化 → 复测 → 天花板（2026-12-28）

> 基线数字与原始数据见 `docs/plan/round3/perf-baseline.md` 与 `docs/plan/round3/perf-data/`。
> 本报告每个「优化前 / 后」都来自同一台机、同一套脚本（`skyultra/tools/perf/`）的实测。
> 环境：Ryzen 9 9950X3D（32 逻辑 CPU），QPC 10 MHz（100 ns 量子），TSC 4.29 GHz。

## 0. 一句话结论（先说实话）

「整个项目快 1 万倍」**不成立**，也不物理可能；能把 10^4 倍做实的是一个**具体的量**：

- **开关位 → swallow 门生效的延迟**：基线由固定 50 ms 轮询决定（mean 26 122 µs，p50 28 802 µs，
  最大 49 645 µs）→ 事件驱动后 **mean 0.2 µs（p50 0.2，max 0.8）**，**≈ 1.3×10^5 倍**（5 个数量级）✅。
  它是全项目唯一被 ms 级轮询卡住的量，换掉轮询就自然到 10^4 级。

其余指标的天花板由内核/调度/系统调用/加载器决定，逐项实测倍数如下（不是 10^4）：

| 指标 | 基线 | 优化后 | 倍数 | 天花板（为什么上不去） |
|---|---:|---:|---:|---|
| **swallow 门控延迟**（flag 置位→`swallow_enabled()`） | 26 122 µs（mean） | **0.2 µs** | **≈1.3×10^5** | 两次无竞争锁 ~50–200 ns；真要再压只有 ~5× |
| 用户拨开关 → gate（含 publish） | ≈19–69 ms（publish + 0–50 ms 相位） | ≈0.3 ms | ~150× | 96 个文本槽更新；批量 API 上限 ~20–50 µs |
| `publish()` 阻塞代价（Rattle 事件循环） | ≈18.6–19.5 ms | ≤0.02–0.26 ms | **~60–130×** | 96×(FFI+锁+字符串写) ~几十 µs 下限 |
| 启动 launch→控制管道可用（mean, n=5） | 98.2 ms | **20.5 ms** | **4.8×** | ~15 ms 是进程创建+加载器+Rattle 运行时（系统下限）→ 最多 ~6× |
| 其中 首行日志→started | 43–46 ms | 2–4 ms | ~15× | 同上（外部 15 ms 不可动） |
| 退出耗时 | 43.2–52.6 ms | 6.9–7.9 ms | ~6.5× | 进程终止/收尾 |
| worker `process_item` 每事件 | 26.5 ns → 37.8 M items/s | **13.1 ns → 75–77 M items/s** | **2.0×** | 每 item 至少一次队列锁+入队 ~10 ns |
| 钩子入队速率（move，coalescing） | 14.05 M/s（71.2 ns） | 24.4–26.5 M/s（38–41 ns） | ~1.8× | 队列锁+coalesce push 下限 |
| 饱和 click 洪流投递 | 2.68 M items/s | **8.0 M items/s** | **3.0×** | 同上 + 有界队列语义（溢出重置） |
| 每事件端到端（睡眠 worker，p50） | 8.47 µs（move）/ 8.30 µs（click） | 8.26 µs / 8.04 µs | ~1.03× | 通知+调度唤醒 ~7.6 µs（内核）；距 0.85 ns 差 4 个数量级，**10^4× 物理不可能** |
| 每事件端到端（连发热路径，p50） | 0.687 / 0.645 µs | 0.645–0.731 / 0.644 µs | ~1.0× | 跨线程交接下限 |
| 空闲 relay-worker 唤醒 | 10.0 次/s | **0.0 次/s** | ∞（消除） | — |
| 空闲 relay-poll 唤醒 | 20.2 次/s | 2.0–2.6 次/s | **8–10×** | 剩下 2/s 是 vhid 500 ms 探针周期 |
| 空闲 relay 线程总唤醒 | 30.2 次/s | 2.0–2.6 次/s | **~12–15×** | 同上 |
| 空闲进程 CPU | 0.156–0.3125 % 单核 | 0–0.156 % 单核 | 无本质变化 | 全部是 mirror worker 250 ms 轮询（0.156–0.31%），未动（保 ≤250 ms 跟踪语义） |
| 内存 工作集 | 12.6–12.7 MB | 12.6–12.7 MB | 1× | 不变；private/commit 350.4 MB 是 Rattle 运行时预留 |
| 队列 `enqueue` 无等待者 | 19.8 ns | 10.0 ns | 2.0× | 一把锁+push |
| 看门狗 3.0 s（键盘项，mock 后端） | 50 ms 粒度、≥3000 ms | **实测 2993.5 / 3011.9 ms** | 语义不变 | `GetTickCount` 15.6 ms 粒度 |

---

## 1. 第一性原理拆解（热路径逐段 + 理论下限）

### 1.1 LL 钩子回调（`hooks.rs::mouse_hook_proc`，跑在 `skyultra-hooks` 线程，优先级 HIGHEST）

| 段 | 代码 | 基线实测量级 | 理论下限 |
|---|---|---|---|
| 进入 | `code<0 || lp==0`、`MSLLHOOKSTRUCT` 读 | 几 ns | — |
| 物理/注入判别 | `mouse_injected`：`flags & (INJECTED\|LOWER_IL_INJECTED)`；物理事件额外 `bump_physical_fast_path`（atomic RMW）+ `note_physical_activity(GetTickCount)`（2 atomic store） | 物理路径 ~几十 ns | 物理事件必须记账、必须 `CallNextHookEx`（user32 调用），不可去 |
| 分类 | `decide_mouse_hook(msg, flags, extra, virtual_held(), swallow_enabled())` —— 纯函数，读两个 atomic | ~10 ns | — |
| 构 item | `build_mouse_item` → `RelayItem`（Copy，40 字节左右），**无分配** | 几 ns | — |
| 入队 | `enqueue_from_hook` → `queue().enqueue`：Mutex 锁（无竞争 ~10–20 ns）→ coalesce/push `VecDeque` → 更新 epoch → **condvar 通知** | 连发（worker 在跑）：**43 ns**（moves）/ 85–215 ns（clicks）；worker 在睡：**≈4.3 µs**（通知=内核调用） | 无消费者唤醒时 ~40 ns；需要唤醒睡眠线程时下限是内核唤醒原语（µs 级） |
| 返回 1 | swallow | — | — |

### 1.2 relay worker（`relay.rs::worker_loop`，TIME_CRITICAL）

| 段 | 代码 | 基线实测量级 | 下限 |
|---|---|---|---|
| 取件 | `try_dequeue(100 ms)`：Mutex → 空则 `wait_timeout(100)` → 每 100 ms 必醒一次（空转 10 次/s）；被唤醒时从 condvar 返回 | 唤醒延迟 p50 3.3 µs；空转 wake 10/s | 阻塞等 condvar 可到 0 空闲唤醒 |
| epoch 检查 | `process_item` 里 `queue.is_epoch_current(gen)` → **又锁一次队列 Mutex**；`deliver_cursor_move_and_step` 里**再锁一次** | 每 move 共 4 次锁/解锁（入队、出队、epoch×2） | epoch 是单调计数，可无锁读（atomic 镜像） |
| 分类 + 状态 | kind match、`st.buttons/modifiers/keys` 更新、`vk_to_modifier_bit`/`vk_to_hid_usage`（match 表，无分配） | 整个 `process_item`（内存 sink）**86 ns（move）/ 301 ns（click）**、26.5 ns（批量按钮） | ~10 ns/事件（一把锁+计算） |
| 光标微步（move/button） | `cursor_pos()` 仅首事件一次（GetCursorPos 0.31 µs）→ `monitor_bounds(tx,ty)`：**每次 move 一次 MonitorFromPoint+GetMonitorInfoW** → `micro_step_in_bounds`（纯函数）→ `SetCursorPos(tx-sx, ty-sy)`（**每 move 一次系统调用 ~1.5 µs**）→ `send_pointing` | bounds ~50–60 ns；SetCursorPos ≈1.5 µs；`vhid::send_pointing`（manager 锁+dispatch，mock）9.8 ns | SetCursorPos 是设计必需（预先摆放，让虚拟设备 +step 正好落到 target）；bounds 可缓存；IOCTL 是真实后端必需 |
| VHID 发送 | `vhid::send_pointing/keyboard` → **全局 `Mutex<VhidManager>`** → `cached.ready()` → `backend.send_*`：mock=计数；真实=interception_send（IOCTL，µs 级）或 NativeVhf IOCTL | mock 9.8 ns；真实 IOCTL 未测（上轮 WP-M 观测 ≈1 ms 端到端） | 每事件至少 1 次 IOCTL（本身每事件就 1 stroke，见 §2.9） |
| 记账 | `vhid_relay`/`vhid_mouse_move` 两次 `fetch_add`；`LAST_*_TICK.store(GetTickCount)` | ~10–20 ns | 可合并计数，收益 < 10 ns |
| 发布 | `publish(&st)`：6 个 atomic store | ~10 ns | — |
| 日志 | 热路径**无** `log::log_line`（只有启动 dpi 一行、看门狗命中时、退出） | 0 | — |
| 分配 | 鼠标路径 **0 分配**；真实键盘后端 `send_keyboard` 每事件 2 个小编码 Vec（`collect_keys` + `pressed_keys.clone()`） | 未改，见 §2.9 | 可去，收益 ~100 ns/键（相对 IOCTL 可忽略） |

**每事件（真实后端）理论下限** ≈ 唤醒/交接（~3–4 µs，睡眠时）+ SetCursorPos（1.5 µs）+ IOCTL（≥1–3 µs）
≈ 6–8 µs —— 基线 8.3–8.5 µs **已经贴在这个地板上**。这直接说明：每事件时延不可能 10^4×（要 0.85 ns）。

### 1.3 50 ms poll 线程（`relay.rs::poll_loop`，基线）

`Sleep(50)` 醒一次做四件事：`update_swallow()`（读 bridge flags + vhid 缓存 → 写 SWALLOW atomic）；
`vhid::tick()`（500 ms 探针刷新 / 2 s select 重试）；`watchdog_tick()`（看门狗）；每 1000 ms
`hooks::self_check_tick()`。**问题不是它每 50 ms 花多少 CPU（可忽略），而是「所有状态生效都挂在 50 ms
节拍上」**：拨 VHID 开关 → Rattle `wb_set_flags` 写位 → hook 的 `SWALLOW` 最多晚 50 ms 才变
（mean 26 ms）——这是全项目最贵的一个数量级浪费。

### 1.4 publish（Rattle 线程，不在输入热路径但在**事件路径**上）

`texts::push_all` 写 ~96 个文本槽 → 每个 `bridge::set_text` → `wb_set_text` → `ui::notify_refresh()`
→ **`SendMessageW(WM_APP_REFRESH)` 同步跨线程**（UI 线程每次 `refresh_tray + relayout_panel +
InvalidateRect`）。再加 `set_flags / set_menu_flags / set_update_ver / set_state` 各自 notify
≈ **100 次同步往返 = 19 ms**。它卡住 Rattle 事件循环：启动时 +20 ms，启动后第一条 status +38 ms，
每次拨开关 UI 卡 19 ms。这就是任务里问的「publish（state 更新/事件给 Rattle 的代价？）」——**19 ms/次，是的很贵**。

### 1.5 其他被排查但没改的

- `hooks::install` 等钩子线程就绪用 `Sleep(10)` 轮询（+10–20 ms 启动）→ **改了**（§2 O6）。
- 1200 ms UI 定时器 → Rattle `handle_timer_tick`（读计数、cached probe、变了才 publish）：0.83 次/s，
  CPU 低于 GetThreadTimes 量子；主要作用是就绪刷新语义，保留。
- `mirror` worker 250 ms：空转 4 醒/s、**空闲进程 CPU 的全部**（0.16–0.31% 单核）→ 保留（有 ≤250 ms 跟踪验收语义）。
- 日志：热路径无日志；启动 13 行 × ~0.15 ms（每行 open/append 文件）≈ 2 ms（可选优化，没做）。

---

## 2. 按 收益/风险 排序的优化项（已实现）

改动文件：`skyultra/src/winbridge/{relay.rs, vhid.rs, lib.rs, ui.rs, hooks.rs, ffi.rs}`；新增性能工具
`skyultra/tools/perf/{hotpath_bench.rs, run_hotpath.sh, proc_bench.py, pipe_publish_bench.py}`；
新增文档 `docs/plan/round3/{perf-baseline.md, perf-report.md, perf-data/*}`。未改 `docs/spec`、round1/round2。

### O1（收益最大，风险低）事件驱动 swallow 门 + 死线调度 poll 线程

- `relay.rs`：`update_swallow()` 改 `pub`；删掉 `Sleep(50)` 固定节拍循环，改为 **deadline scheduler**：
  `poll_wait(delay)` 睡到「最早的真实死线」（看门狗到期、vhid 500 ms 探针 / 2 s select、
  1 s hooks 自检）或被 `poll_notify()` 提前唤醒。死线由 `poll_delay_ms()` 现算。
- `vhid.rs`：新增 `VhidManager::next_due_ms()` / `pub fn next_due_ms()`（cached 时返回距 500 ms 探针
  剩余，否则距 2 s select 剩余；manager 锁毒化时返回 500 ms 而不是 0，避免忙转）。
- `lib.rs`：`wb_set_flags` 写完 flags 立刻 `relay::update_swallow()`；`wb_driver_probe` 探完也立刻
  `relay::update_swallow()`；`relay::start()` 收尾也调一次。
- `relay.rs`：`stop()` / `set_watchdog_timeouts_for_testing()` 调 `poll_notify()`；worker 把
  「未持有→持有」的边沿变化通知 poll（看门狗死线立刻上弦）。
- **实测**：gate mean **26 122 µs → 0.2 µs**（p50 0.2，p95 0.5–0.8，max 0.8）≈ **1.3×10^5×**；
  空闲 poll 唤醒 20.2 → 2.0–2.6 次/s；看门狗 3.0 s 实测 2993.5 / 3011.9 ms（语义保留）。

### O2（收益大，风险中低）worker：阻塞取件（零空闲唤醒）+ 只在有人睡时通知 + epoch 无锁读

- `relay.rs::RelayQueue`：新增 `waiting: AtomicBool`、`epoch_atomic: AtomicI64`。
  - `dequeue_blocking()`：`while ring 空 && !closed { waiting=true; cv.wait; waiting=false }`，**无 100 ms 超时**；
    `close()` 会唤醒。worker 改用它 → 空闲 **10.0 → 0.0 次唤醒/s**，CPU 低于量子。
  - `enqueue/enqueue_reset_all/close`：仅当 `waiting==true` 才 `cv.notify_one()`（基线无条件 `notify_all`）；
    worker 热态连发时**每次事件省一个内核通知**。
  - `is_epoch_current` / `current_epoch` 改读原子镜像（在 `enqueue*` 锁内拿到 epoch 后 `store(Release)`）→
    每个 item 少 2 对 Mutex 锁/解锁（`process_item` 一次 + `deliver_cursor_move_and_step` 一次）。
  - `try_dequeue(timeout)` 保留给单测，行为不变。
- **实测**：`process_item` 批量 **26.5 → 13.1 ns/事件（37.8 → 75.4–77.4 M items/s，2.0×）**；
  `enqueue` 无等待者 19.8 → 10.0 ns；饱和投递 **2.68 → 8.0 M items/s（3.0×）**；钩子入队
  **14.05 → 24.4–26.5 M/s（1.8×）**；连发热路径端到端不变（0.69 → 0.64 µs）。
- 语义：`stop()` 顺序（`RUNNING=false` → `enqueue_reset_all` → `close` 唤醒）→ worker 处理 reset
  后下一轮 `dequeue_blocking` 见 closed 返回 None → 退出循环 → `publish(&st)`，与原来一致。

### O3（收益中，风险低）RealSink 监视器边界缓存

- `relay.rs::RealSink` 存 `cached_bounds: Option<Bounds>`：若目标点落在上次 bounds 的矩形内
  （`[left,left+w) × [top,top+h)`，右/下边开区间——与 `MonitorFromPoint(DEFAULTTONEAREST)` 的边界约定一致，
  多显示器矩形不重叠），直接返回缓存；否则调 `monitor_bounds_at` 并更新。
- **实测**：同显示器鼠标移动每事件省掉 MonitorFromPoint+GetMonitorInfoW（隔离测量 ~50–60 ns）；
  跨显示器首事件回退到系统调用。行为不变（坐标→同一显示器）。

### O4（收益大，风险中）UI 刷新合并为异步单条 PostMessage（publish 从 ~19 ms 到 ≤0.3 ms）

- `ui.rs`：`notify_refresh()` 从 `SendMessageW` 改 `PostMessageW(WM_APP_REFRESH)` + `REFRESH_PENDING: AtomicBool`
  合并：第一个调用 post 一条并置位，后续 ~96 次调用直接返回；`WM_APP_REFRESH` 处理时先清 pending 再
  `refresh_tray + relayout + InvalidateRect`（若刷新期间又有写入会再排一条，最坏多刷一次）。
  `PostMessageW` 失败时清 pending 兜底。
- **实测**：`publish()` 阻塞 ≈ **18.6–19.5 ms → ≈0.02–0.26 ms**（「mirror 命令 → 紧跟 status」往返
  19.27–20.27 ms → 0.72–0.96 ms，稳态 status RTT 0.68 ms；≈60–130×）；启动内部（首行→started）
  **43–46 ms → 2–4 ms**；退出 43–53 → 6.9–7.9 ms；启动 launch→status ok 98.2 → 20.5 ms。
- 验证：控制管道 `mode off/on` 后 ~2 ms 内日志出现 `tray: icon state active=1/2`（UI 线程确实刷新了）；
  46 项控制管道测试、128/128 自测全过。
- 为什么「异步」安全：所有调用方（`wb_set_text/set_flags/set_menu_flags/set_update_ver/set_state`）
  原先同步 SendMessage 只是为了「写完后让 UI 重画」，返回后并不读 UI 结果；注释规则也写明不要在持有
  bridge 锁时 notify（现在完全非阻塞，只会更安全）。

### O5（收益中，风险低）`hooks::install` 用就绪事件替代 10 ms Sleep 轮询

- `hooks.rs`：`HOOK_READY_EVENT`（manual-reset `CreateEventW`，`ready_event()` 懒建、`signal_ready()`
  在 `HOOKS_READY` 终值（成功/回滚）后 Set）；`install_inner()` 先 `ResetEvent` → spawn → 
  `WaitForSingleObject(ev, HOOK_INSTALL_TIMEOUT_MS)`；事件建不出来时退回原 10 ms 轮询。
- `ffi.rs`：补 `CreateEventW / SetEvent / ResetEvent` 三个 kernel32 声明。
- **实测**：启动日志 hooks 安装→`vhid: selected` 的 +21 ms 消失；内部 45 ms → 3 ms；
  `reinstall()` 路径同一函数。

### 2.9 分析后**没有**改的（诚实记录）

1. **「每事件一次 syscall vs 批量」（Interception `send(ctx, device, strokes, nstroke)`）**：分析结论是
   **每事件本来就只需要 1 次 IOCTL**——一次钩子事件只改一个修饰位或一个按键，`send_keyboard` 的
   mod diff 最多 1 stroke、key diff 1 stroke；`send_pointing` 把按钮状态+位移合在 **1 个** mouse stroke
   （滚轮项单独 1 个）。多 stroke 只会出现在 ResetAll（Esc/看门狗，罕见）或 worker 落后时累积的变化。
   把多个事件攒起来批量发反而要引入等待，增大每事件时延。**收益≈0，风险=需要真实驱动验证**（本轮约束不注入
   真实输入），故不改。
2. 真实键盘后端每事件 2 个小 Vec 分配（`collect_keys` / `pressed_keys.clone()`）：可去，但单键 ~100 ns vs
   IOCTL µs 级，收益可忽略；改它没法在本轮验证（同样只走真实后端），不改。
3. `mirror` worker 250 ms 轮询（空闲 CPU 全部来源）：改它会动 ≤250 ms 跟踪/抓帧语义，不改。
4. Rattle 1200 ms 定时器 / publish 内部 96 次 `wb_set_text` 进一步批量化：需要改 Rattle 侧 API/代码，收益
   从 ~0.1–0.3 ms 到 ~几十 µs，风险中；本轮不动（已列天花板）。
5. `publish` 里 `wb_set_text` 每次 `String::from_utf8_lossy(...).into_owned()` 分配：可在持有锁时
   `clear()+push_str()` 复用容量；~96 次分配，估 ~0.1 ms 级，未做。
6. 启动里 13 行日志每行 open/append（~2 ms）：可选，未做。

---

## 3. 复测表（前后对照 · 原始文件对照）

| # | 指标 | 基线（文件） | 优化后（文件） | 倍数 |
|---|---|---|---:|---:|
| 1 | swallow flag→enabled mean | 26 122.3 µs（baseline_hotpath） | **0.2 µs**（after_hotpath，30 次两轮 0.2/0.4） | **≈1.3×10^5** |
| 2 | publish 阻塞（mirror→status 下一往返） | 19.27–20.27 ms（baseline_publish） | 0.72–0.96 ms（after_publish；含 0.68 RTT） | ~23×（扣 RTT ≈60–130×） |
| 3 | 启动 launch→status ok（mean n=5） | 98.2 ms（baseline_proc_startup） | 20.5 ms（after_proc_startup） | 4.8× |
| 4 | 启动 首行→started / 首行→pipe | 43–46 / 44–48 ms | 2–4 / 4–5 ms | ~15× / ~10× |
| 5 | 退出耗时 | 43.2–52.6 ms | 6.9–7.9 ms | 6.5× |
| 6 | worker process_item | 26.5 ns（37.77 M/s） | 13.1 ns（75.4–77.4 M/s） | 2.0× |
| 7 | 钩子入队 moves | 71.2 ns/ev（14.05 M/s） | 37.8–41.0 ns（24.4–26.5 M/s） | 1.8× |
| 8 | 饱和 click 投递 | 2.68 M/s | 8.0 M/s | 3.0× |
| 9 | e2e 睡眠路径 p50 moves/clicks | 8471 / 8299 ns | 7998–8256 / 7998–8041 ns | ~1.03–1.06× |
| 10 | e2e 热路径 p50 moves/clicks | 687 / 645 ns | 645–731 / 644 ns | ~1.0× |
| 11 | 空闲 worker 唤醒 | 10.0/s | 0.0/s | ∞ |
| 12 | 空闲 poll 唤醒 | 20.2/s | 2.0–2.6/s | 8–10× |
| 13 | 空闲 CPU（单核%） | 0.156–0.3125（全在 mirror） | 0–0.156（全在 mirror） | 无本质（保 mirror 语义） |
| 14 | 工作集 | 12.6–12.7 MB | 12.6–12.7 MB | 1× |
| 15 | enqueue 无等待者 | 19.8 ns | 10.0 ns | 2× |
| 16 | 看门狗 kbd 3.0 s | 50 ms 粒度 ≥3000 ms | 2993.5 / 3011.9 ms | 语义不变（GetTickCount 粒度） |
| 17 | gate 之后 `set_bridge_flags(0)` → swallow=false | — | 同步立即（O1 同一路径） | — |

回归（最终构建，全绿）：

| 检查 | 结果 |
|---|---|
| `cd skyultra && ./build.sh` | `verify_dist: OK (19 checks)` |
| `./dist/SkyUltra.exe --self-test` | `PASS 128/128` |
| `./dist/SkyUltraTester.exe --self-test` | 41 PASS / 0 FAIL |
| `rustc --test src/winbridge/lib.rs` | `62 passed; 0 failed` |
| `bash src/tester/build.sh test` | `89 passed; 0 failed` |
| `python -I tools/control_pipe_test.py --reg-key Software\SkyUltraR11Perf`（`--mock-ready` 实例） | **RESULT: 46 passed, 0 failed**（`perf-data/after_control_pipe_46.txt`） |

---

## 4. 「1 万倍」的天花板分析（逐量）

- **能到 10^4 的**：只有 O1 的 **flag→swallow 门控延迟**（26 ms → 0.2 µs ≈ 1.3×10^5）。原因：基线是
  固定 50 ms 轮询造成的「轮询粒度延迟」，新路径只是一次 state 锁读 + 一次 vhid 锁 + `store(Release)`。
  它的理论下限 ≈ 两个无竞争锁（~50–200 ns）；若把 flags 再做个 `AtomicU32` 镜像可到 ~50 ns（≈5×10^5），
  但当前 0.2 µs 已远超 10^4。**这类「开关生效延迟」是唯一以 ms 轮询为下界的量**。
- **接近但到不了 10^4 的**：publish（~19 ms → ~0.1–0.3 ms，≥60×）与启动（98 → 20.5 ms，4.8×）。
  它们的地板是「96 个文本槽的逐槽 FFI+锁+字符串」和「进程创建+加载器+Rattle 运行时 ~15 ms」，
  都是 µs/ms×常量 的线性项，不是轮询；批量 API 顶多再拿 ~5×（publish）/~1.3×（启动）。
- **物理不可能的**：每事件端到端时延 / 吞吐。已贴地板：`condvar 通知+调度唤醒 ~4–7 µs`、
  `SetCursorPos 1.5 µs`、`Interception IOCTL ≥1 µs`；基线 8.3–8.5 µs。10^4× 意味着 0.85 ns，
  比一次系统调用低 4 个数量级。热路径 0.65 µs 同样受跨线程交接限制。吞吐 2–3×，剩下的地板是
  「每事件一把队列锁 ~10 ns」→ 10^8 items/s 量级，10^4× 需 10^12/s。
- **内存**：工作集 12.6 MB 不变（1×）。350 MB private/commit 来自 Rattle 运行时预留堆，未动、
  与本轮目标无关（只记录）。
- **空闲**：relay 线程唤醒 30.2 → 2.0–2.6 次/s（~12–15×，worker 归零）；整个进程的空闲 CPU
  由 mirror worker 250 ms 轮询主导（0.156–0.31 % 单核），改它要动镜像跟踪语义 → 保留。
  所以「空闲 CPU 1 万倍」也不成立（且 GetThreadTimes 15.6 ms 量子本身就到分辨率极限）。

**结论**：本项目不是「整体 1 万倍」的题；正确说法是——**把全项目唯一 ms 级轮询延迟（swallow 门控）
提速 5 个数量级（≈1.3×10^5，达成 10^4 目标）；其余各项按数量级诚实汇报：publish ~10^2×、启动 ~5×、
吞吐 2–3×、每事件时延 ~1×（已到系统调用/调度地板）、空闲 relay 唤醒 ~12–15×、内存 1×。**

---

## 5. 未验证 / 风险 / 遗留

- **真实驱动（Interception）路径本轮未复测**（约束：不注入真实输入）：`--mock-ready` 下 mock 只替换
  `backend.send_pointing/send_keyboard/reset`；relay worker/poll/sink/ui/hooks 的改动对真实后端是同一条
  代码路径。鼠标 `SetCursorPos + interception_send` 逻辑未改；RealSink 只多了 bounds 缓存（纯读）。
  风险等级：低。**建议下轮在可控会话里用真实驱动跑一次 A35/A41/A44 的回归观察**（本轮没做）。
- **看门狗鼠标 1.5 s**：本轮只对键盘项用 mock 后端实测了 watchdog（3.0 s → 2993.5/3011.9 ms）；鼠标项
  走同一个 `watchdog_tick/decide_watchdog`（纯函数单测 `relay_watchdog_due_pure` 通过），未实测
  （要置 `MOUSE_HELD` 必须经过 RealSink 的 SetCursorPos，避免动光标）。
- **UI 异步刷新**：未做面板截图/视觉验收（避免弹面板抢焦点）；用「控制管道切 mode → 2 ms 内日志出现
  `tray: icon state active=1/2`」+ 46 项控制管道 + 自测 128 验证。风险：极少数依赖「wb_set_* 返回时 UI
  已重画完成」的外部脚本（R8 的 slice_probe 都带 sleep 400 ms，不受影响；仓库内无其它调用方）。
- **「钩子 → 目标窗口收到消息」端到端**：`--mock-ready` 下 swallow 掉注入事件且 mock 不产出输入 → N/A；
  真实驱动上一轮观测 ≈1 ms 量级（`wpM-acceptance-pass-report.md` A35），本轮未复测。
- 真实 `interception_send` IOCTL 的 µs 级耗时未测（同上原因）；不影响倍数结论（它只会让地板更高）。
- 线程 CPU 测量受 GetThreadTimes 15.6 ms 量子限制：relay 线程改后 CPU 显示 0.000，只能靠 ctx/s 分辨。
- 本轮未改 `docs/spec`、`docs/plan/round1`、`docs/plan/round2`；`skyultra/dist/winbridge.dll` 随构建更新。
