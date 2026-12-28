//! Input relay engine: hook callbacks -> lock-protected ring queue -> worker
//! thread -> virtual HID backend.
//!
//! Port of `Skypro.Core/Input/InputRelayEngine.cs` (+ `RelayQueue.cs`, `CursorStep.cs`).
//! The hook callbacks (`hooks.rs`) never block: they classify, build a small
//! `RelayItem` and enqueue it (with mouse-move coalescing and overflow guard).
//! The worker owns all mutable virtual-device state (`buttons`, `modifiers`,
//! `keys`) and is the only thread that talks to `vhid`. The poll thread runs
//! every 50 ms: refresh swallow gate, throttled vhid probe, watchdog, hook
//! self-check.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicI64, AtomicU64, Ordering};
use std::sync::{Condvar, Mutex, OnceLock};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use crate::state::{self, WbCounters, FLAG_VHID_SWALLOW};
use crate::vhid::{self, KeyboardInput, PointingInput};
use crate::{ffi, hooks, log};

// ---------------------------------------------------------------------------
// Queue contract
// ---------------------------------------------------------------------------

pub const DEFAULT_QUEUE_CAPACITY: usize = 256;
pub const MIN_QUEUE_CAPACITY: usize = 4;

pub const KIND_MOUSE_MOVE: i32 = 1;
pub const KIND_MOUSE_BUTTON: i32 = 2;
pub const KIND_MOUSE_WHEEL: i32 = 3;
pub const KIND_MOUSE_HWHEEL: i32 = 4;
pub const KIND_KEY_DOWN: i32 = 5;
pub const KIND_KEY_UP: i32 = 6;
pub const KIND_RESET_ALL: i32 = 7;

pub const WORKER_DEQUEUE_TIMEOUT_MS: u32 = 100;
pub const POLL_INTERVAL_MS: u32 = 50;
pub const SELF_CHECK_INTERVAL_MS: u32 = 1000;
pub const DEFAULT_WATCHDOG_MOUSE_MS: u64 = 1500;
pub const DEFAULT_WATCHDOG_KBD_MS: u64 = 3000;

// ---------------------------------------------------------------------------
// Relay item
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RelayItem {
    pub kind: i32,
    pub x: i32,
    pub y: i32,
    pub button_mask: u32,
    pub down: bool,
    pub wheel_delta: i8,
    pub vk: u32,
    pub extended: bool,
    pub generation: i64,
}

impl RelayItem {
    pub fn mouse_move(x: i32, y: i32) -> Self {
        RelayItem { kind: KIND_MOUSE_MOVE, x, y, ..Default::default() }
    }

    pub fn mouse_button(x: i32, y: i32, mask: u32, down: bool) -> Self {
        RelayItem { kind: KIND_MOUSE_BUTTON, x, y, button_mask: mask, down, ..Default::default() }
    }

    pub fn mouse_wheel(x: i32, y: i32, delta: i8, horizontal: bool) -> Self {
        let kind = if horizontal { KIND_MOUSE_HWHEEL } else { KIND_MOUSE_WHEEL };
        RelayItem { kind, x, y, wheel_delta: delta, ..Default::default() }
    }

    pub fn key(vk: u32, extended: bool, down: bool) -> Self {
        RelayItem { kind: if down { KIND_KEY_DOWN } else { KIND_KEY_UP }, vk, extended, ..Default::default() }
    }

    pub fn reset_all() -> Self {
        RelayItem { kind: KIND_RESET_ALL, ..Default::default() }
    }
}

// ---------------------------------------------------------------------------
// Relay queue (RelayQueue.cs)
// ---------------------------------------------------------------------------

struct QueueInner {
    ring: VecDeque<RelayItem>,
    capacity: usize,
    closed: bool,
    epoch: i64,
    coalesced_move_count: u32,
    overflow_reset_count: u32,
}

impl QueueInner {
    /// ResetAll: bump epoch (invalidates in-flight generations), drop pending
    /// items, put a single ResetAll at the head.
    fn enqueue_reset_locked(&mut self) -> i64 {
        self.epoch += 1;
        self.ring.clear();
        let mut item = RelayItem::reset_all();
        item.generation = self.epoch;
        self.ring.push_back(item);
        self.epoch
    }

    fn enqueue_locked(&mut self, mut item: RelayItem) -> i64 {
        // Coalesce mouse moves with the last pending logical item.
        if item.kind == KIND_MOUSE_MOVE {
            if let Some(last) = self.ring.back_mut() {
                if last.kind == KIND_MOUSE_MOVE {
                    last.x = item.x;
                    last.y = item.y;
                    self.coalesced_move_count += 1;
                    return self.epoch;
                }
            }
        }
        if self.ring.len() >= self.capacity {
            // Full: evict the oldest MouseMove (anywhere in the ring).
            let victim = self.ring.iter().position(|it| it.kind == KIND_MOUSE_MOVE);
            match victim {
                Some(idx) => {
                    self.ring.remove(idx);
                }
                None if item.kind == KIND_MOUSE_MOVE => {
                    self.coalesced_move_count += 1;
                    return self.epoch;
                }
                None => {
                    // Non-move under pressure: drop everything, inject a reset,
                    // then append the item behind it.
                    self.overflow_reset_count += 1;
                    self.enqueue_reset_locked();
                }
            }
        }
        item.generation = self.epoch;
        self.ring.push_back(item);
        self.epoch
    }
}

pub struct RelayQueue {
    inner: Mutex<QueueInner>,
    cv: Condvar,
    /// Lock-free mirror of `QueueInner::epoch` (R11): `process_item` and the
    /// cursor-delivery path check the generation once per item without taking
    /// the queue mutex (was two extra lock/unlock pairs per mouse move).
    epoch_atomic: AtomicI64,
    /// True while the consumer is parked in `cv` (R11): producers only pay for
    /// a condvar syscall when someone is actually asleep on it.
    waiting: AtomicBool,
}

impl RelayQueue {
    /// Returns `None` when `capacity < MIN_QUEUE_CAPACITY` (same rejection as RelayQueue.cs).
    pub fn new(capacity: usize) -> Option<RelayQueue> {
        if capacity < MIN_QUEUE_CAPACITY {
            return None;
        }
        Some(Self::build(capacity))
    }

    fn build(capacity: usize) -> RelayQueue {
        RelayQueue {
            inner: Mutex::new(QueueInner {
                ring: VecDeque::with_capacity(capacity),
                capacity,
                closed: false,
                epoch: 0,
                coalesced_move_count: 0,
                overflow_reset_count: 0,
            }),
            cv: Condvar::new(),
            epoch_atomic: AtomicI64::new(0),
            waiting: AtomicBool::new(false),
        }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, QueueInner> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn enqueue(&self, item: RelayItem) -> i64 {
        let mut g = self.lock();
        let epoch = g.enqueue_locked(item);
        self.epoch_atomic.store(epoch, Ordering::Release);
        if self.waiting.load(Ordering::Acquire) {
            self.cv.notify_one();
        }
        epoch
    }

    pub fn enqueue_reset_all(&self) -> i64 {
        let mut g = self.lock();
        let epoch = g.enqueue_reset_locked();
        self.epoch_atomic.store(epoch, Ordering::Release);
        if self.waiting.load(Ordering::Acquire) {
            self.cv.notify_one();
        }
        epoch
    }

    /// Wait up to `timeout_ms` for an item, then pop the head. Never blocks past the timeout.
    pub fn try_dequeue(&self, timeout_ms: u32) -> Option<RelayItem> {
        let mut g = self.lock();
        if g.ring.is_empty() && !g.closed && timeout_ms > 0 {
            self.waiting.store(true, Ordering::Release);
            let (ng, _) = self.cv.wait_timeout(g, Duration::from_millis(timeout_ms as u64)).unwrap_or_else(|e| e.into_inner());
            g = ng;
            self.waiting.store(false, Ordering::Release);
        }
        g.ring.pop_front()
    }

    /// R11 worker path: park on the condvar until an item arrives or the queue
    /// is closed. No polling timeout, so an idle relay worker performs zero
    /// wakeups; `close()`/`enqueue*()` wake it. Returns `None` once closed and
    /// drained (relay stop).
    pub fn dequeue_blocking(&self) -> Option<RelayItem> {
        let mut g = self.lock();
        loop {
            if let Some(it) = g.ring.pop_front() {
                return Some(it);
            }
            if g.closed {
                return None;
            }
            self.waiting.store(true, Ordering::Release);
            g = self.cv.wait(g).unwrap_or_else(|e| e.into_inner());
            self.waiting.store(false, Ordering::Release);
        }
    }

    pub fn close(&self) {
        let mut g = self.lock();
        g.closed = true;
        if self.waiting.load(Ordering::Acquire) {
            self.cv.notify_all();
        }
    }

    pub fn reset_open(&self) {
        let mut g = self.lock();
        g.closed = false;
        g.ring.clear();
    }

    pub fn clear_pending(&self) {
        let mut g = self.lock();
        g.ring.clear();
    }

    pub fn is_epoch_current(&self, generation: i64) -> bool {
        self.epoch_atomic.load(Ordering::Acquire) == generation
    }

    pub fn count(&self) -> usize {
        self.lock().ring.len()
    }

    pub fn current_epoch(&self) -> i64 {
        self.epoch_atomic.load(Ordering::Acquire)
    }

    pub fn coalesced_move_count(&self) -> u32 {
        self.lock().coalesced_move_count
    }

    pub fn overflow_reset_count(&self) -> u32 {
        self.lock().overflow_reset_count
    }
}

static QUEUE: OnceLock<RelayQueue> = OnceLock::new();

pub fn queue() -> &'static RelayQueue {
    QUEUE.get_or_init(|| RelayQueue::build(DEFAULT_QUEUE_CAPACITY))
}

// ---------------------------------------------------------------------------
// Cursor micro-step (CursorStep.cs)
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Bounds {
    pub left: i32,
    pub top: i32,
    pub width: i32,
    pub height: i32,
}

/// Choose the per-event relative HID step so `SetCursorPos(target - step)`
/// followed by the virtual device's own `+step` lands on `target`; picks the
/// first candidate direction that keeps the pre-positioned cursor inside the
/// target's monitor (negative coordinates supported for left/top monitors).
pub fn micro_step_in_bounds(target_x: f64, target_y: f64, cur_x: f64, cur_y: f64, b: Bounds) -> (i8, i8) {
    let mut sx: i8 = 0;
    let mut sy: i8 = 0;
    let dx = target_x - cur_x;
    let dy = target_y - cur_y;
    let dist = (dx * dx + dy * dy).sqrt();
    if dist > 1.5 {
        if dx.abs() >= dy.abs() {
            sx = if dx >= 0.0 { 1 } else { -1 };
        } else {
            sy = if dy >= 0.0 { 1 } else { -1 };
        }
    } else {
        sx = 1;
    }
    let w = b.width as f64;
    let h = b.height as f64;
    if w >= 2.0 && h >= 2.0 {
        let left = b.left as f64;
        let top = b.top as f64;
        let candidates = [(sx, sy), (-sx, -sy), (sy, sx), (-sy, -sx)];
        for (cx, cy) in candidates {
            let nx = target_x - cx as f64;
            let ny = target_y - cy as f64;
            if nx >= left && nx < left + w && ny >= top && ny < top + h {
                sx = cx;
                sy = cy;
                break;
            }
        }
    } else if target_x <= 1.0 && sx > 0 {
        sx = -1;
    }
    (sx, sy)
}

/// Clamp a wheel delta to `[-127, 127]` (ClampSByte; never -128).
pub fn clamp_sbyte(v: i32) -> i8 {
    if v > 127 {
        127
    } else if v < -127 {
        -127
    } else {
        v as i8
    }
}

/// `WM_MOUSEWHEEL`/`WM_MOUSEHWHEEL` high word is a signed pixel delta; notch = delta / 120.
pub fn wheel_delta(mouse_data: u32) -> i8 {
    let raw = ((mouse_data >> 16) & 0xFFFF) as i16 as i32;
    clamp_sbyte(raw / 120)
}

// ---------------------------------------------------------------------------
// Sink abstraction (tests inject a fake; production talks to vhid + user32)
// ---------------------------------------------------------------------------

pub trait RelaySink {
    fn reset_all(&mut self) -> bool;
    fn send_pointing(&mut self, input: &PointingInput) -> bool;
    fn send_keyboard(&mut self, input: &KeyboardInput) -> bool;
    fn cursor_pos(&mut self) -> Option<(i32, i32)>;
    fn set_cursor_pos(&mut self, x: i32, y: i32) -> bool;
    fn monitor_bounds(&mut self, x: i32, y: i32) -> Bounds;
}

struct RealSink {
    /// R11: last monitor bounds used for a cursor move. A point inside that
    /// monitor's rect maps back to the same monitor (`MonitorFromPoint` with
    /// MONITOR_DEFAULTTONEAREST; rects are non-overlapping, right/bottom edges
    /// are exclusive), so the per-event MonitorFromPoint + GetMonitorInfoW
    /// pair is skipped while the cursor stays on the same monitor.
    cached_bounds: Option<Bounds>,
}

// ---------------------------------------------------------------------------
// O-8: relay worker thread DPI awareness
// ---------------------------------------------------------------------------

/// `DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2` is the pseudo handle `-4`.
const DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2: isize = -4;

fn user32_proc(name: &str) -> *const std::ffi::c_void {
    let dll = ffi::wide("user32.dll");
    let h = unsafe { ffi::GetModuleHandleW(dll.as_ptr()) };
    if h == 0 {
        return std::ptr::null();
    }
    let cname = format!("{}\0", name);
    unsafe { ffi::GetProcAddress(h, cname.as_ptr() as *const u8) }
}

fn cursor_snapshot() -> (i32, i32) {
    let mut pt = ffi::POINT::default();
    if unsafe { ffi::GetCursorPos(&mut pt) } != 0 {
        (pt.x, pt.y)
    } else {
        (-1, -1)
    }
}

fn dpi_for_system() -> u32 {
    let p = user32_proc("GetDpiForSystem");
    if p.is_null() {
        return 0;
    }
    let f: unsafe extern "system" fn() -> u32 = unsafe { std::mem::transmute(p) };
    unsafe { f() }
}

/// O-8: `MSLLHOOKSTRUCT.pt` from WH_MOUSE_LL is always in physical pixels, but
/// this process is DPI-unaware (the Rattle exe carries no manifest), so
/// `GetCursorPos` / `SetCursorPos` / `MonitorFromPoint` on an ordinary thread
/// speak virtualized (logical) coordinates. Mixing the two drifted every relayed
/// step by the display scale (150% here: 630,450 -> 945,675 -> 1418,1013).
///
/// Switch ONLY the relay worker thread to `PER_MONITOR_AWARE_V2`
/// (`SetThreadDpiAwarenessContext`, Win10 1607+): every cursor / monitor call
/// `RealSink` makes from this thread then uses the same physical-pixel space as
/// the hook. The UI thread keeps the unaware space so the panel, menus and
/// screenshots are untouched. This mirrors PR17, whose .NET WinForms host is
/// DPI-aware and therefore already runs `GetCursorPos`/`SetCursorPos` in physical
/// pixels. Returns a one-line description for the log (also states whether the
/// switch took effect: DPI 96 -> display DPI, cursor logical -> physical).
pub fn enable_worker_dpi_awareness() -> String {
    let dpi_before = dpi_for_system();
    let (cx0, cy0) = cursor_snapshot();
    let p = user32_proc("SetThreadDpiAwarenessContext");
    if p.is_null() {
        return format!(
            "relay: worker thread dpi switch unavailable (no SetThreadDpiAwarenessContext); dpi={} cursor=({},{})",
            dpi_before, cx0, cy0
        );
    }
    let f: unsafe extern "system" fn(isize) -> isize = unsafe { std::mem::transmute(p) };
    let prev = unsafe { f(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
    let dpi_after = dpi_for_system();
    let (cx1, cy1) = cursor_snapshot();
    if prev == 0 {
        format!(
            "relay: worker thread dpi switch FAILED err={} dpi={} cursor=({},{})",
            unsafe { ffi::GetLastError() },
            dpi_before,
            cx0,
            cy0
        )
    } else {
        format!(
            "relay: worker thread dpi per-monitor-v2 ok (GetDpiForSystem {}->{}, cursor=({},{})->({},{}) = physical)",
            dpi_before, dpi_after, cx0, cy0, cx1, cy1
        )
    }
}

pub fn monitor_bounds_at(x: i32, y: i32) -> Bounds {
    let pt = ffi::POINT { x, y };
    let hmon = unsafe { ffi::MonitorFromPoint(pt, ffi::MONITOR_DEFAULTTONEAREST) };
    if hmon != 0 {
        let mut mi: ffi::MONITORINFO = unsafe { std::mem::zeroed() };
        mi.cbSize = std::mem::size_of::<ffi::MONITORINFO>() as ffi::DWORD;
        if unsafe { ffi::GetMonitorInfoW(hmon, &mut mi) } != 0 {
            let w = mi.rcMonitor.right - mi.rcMonitor.left;
            let h = mi.rcMonitor.bottom - mi.rcMonitor.top;
            if w >= 2 && h >= 2 {
                return Bounds { left: mi.rcMonitor.left, top: mi.rcMonitor.top, width: w, height: h };
            }
        }
    }
    let vx = unsafe { ffi::GetSystemMetrics(ffi::SM_XVIRTUALSCREEN) };
    let vy = unsafe { ffi::GetSystemMetrics(ffi::SM_YVIRTUALSCREEN) };
    let vw = unsafe { ffi::GetSystemMetrics(ffi::SM_CXVIRTUALSCREEN) }.max(2);
    let vh = unsafe { ffi::GetSystemMetrics(ffi::SM_CYVIRTUALSCREEN) }.max(2);
    Bounds { left: vx, top: vy, width: vw, height: vh }
}

impl RelaySink for RealSink {
    fn reset_all(&mut self) -> bool {
        vhid::reset_all_silent()
    }

    fn send_pointing(&mut self, input: &PointingInput) -> bool {
        vhid::send_pointing(input)
    }

    fn send_keyboard(&mut self, input: &KeyboardInput) -> bool {
        vhid::send_keyboard(input)
    }

    fn cursor_pos(&mut self) -> Option<(i32, i32)> {
        let mut pt = ffi::POINT::default();
        if unsafe { ffi::GetCursorPos(&mut pt) } != 0 {
            Some((pt.x, pt.y))
        } else {
            None
        }
    }

    fn set_cursor_pos(&mut self, x: i32, y: i32) -> bool {
        (unsafe { ffi::SetCursorPos(x, y) }) != 0
    }

    fn monitor_bounds(&mut self, x: i32, y: i32) -> Bounds {
        if let Some(b) = self.cached_bounds {
            let lx = x as i64 - b.left as i64;
            let ty = y as i64 - b.top as i64;
            if b.width >= 2 && b.height >= 2 && lx >= 0 && lx < b.width as i64 && ty >= 0 && ty < b.height as i64 {
                return b;
            }
        }
        let b = monitor_bounds_at(x, y);
        self.cached_bounds = Some(b);
        b
    }
}

// ---------------------------------------------------------------------------
// Telemetry + shared atomics
// ---------------------------------------------------------------------------

pub struct Metrics {
    pub vhid_relay: AtomicI32,
    pub vhid_mouse_move: AtomicI32,
    pub unicode_passthrough: AtomicI32,
    pub physical_fast_path: AtomicI32,
    pub cross_proc_wda_blocked: AtomicI32,
}

impl Metrics {
    pub const fn new() -> Metrics {
        Metrics {
            vhid_relay: AtomicI32::new(0),
            vhid_mouse_move: AtomicI32::new(0),
            unicode_passthrough: AtomicI32::new(0),
            physical_fast_path: AtomicI32::new(0),
            cross_proc_wda_blocked: AtomicI32::new(0),
        }
    }

    pub fn bump_unicode_passthrough(&self) {
        self.unicode_passthrough.fetch_add(1, Ordering::Relaxed);
    }

    pub fn bump_physical_fast_path(&self) {
        self.physical_fast_path.fetch_add(1, Ordering::Relaxed);
    }

    pub fn bump_cross_proc_wda_blocked(&self) {
        self.cross_proc_wda_blocked.fetch_add(1, Ordering::Relaxed);
    }

    pub fn snapshot(&self) -> WbCounters {
        let l = |c: &AtomicI32| c.load(Ordering::Relaxed);
        WbCounters {
            vhid_relay: l(&self.vhid_relay),
            vhid_mouse_move: l(&self.vhid_mouse_move),
            unicode_passthrough: l(&self.unicode_passthrough),
            physical_fast_path: l(&self.physical_fast_path),
            cross_proc_wda_blocked: l(&self.cross_proc_wda_blocked),
        }
    }
}

static METRICS: Metrics = Metrics::new();

pub fn counters() -> WbCounters {
    METRICS.snapshot()
}

pub fn bump_unicode_passthrough() {
    METRICS.bump_unicode_passthrough();
}

pub fn bump_physical_fast_path() {
    METRICS.bump_physical_fast_path();
}

static RELAY_RUNNING: AtomicBool = AtomicBool::new(false);
static POLL_RUNNING: AtomicBool = AtomicBool::new(false);
static SWALLOW: AtomicBool = AtomicBool::new(false);
static INPUT_ACTIVE: AtomicBool = AtomicBool::new(false);

static VIRTUAL_HELD: AtomicBool = AtomicBool::new(false);
static MOUSE_HELD: AtomicBool = AtomicBool::new(false);
static KBD_HELD: AtomicBool = AtomicBool::new(false);
static HELD_BUTTONS: AtomicI32 = AtomicI32::new(0);
static HELD_MODIFIERS: AtomicI32 = AtomicI32::new(0);
static HELD_KEYS: AtomicI32 = AtomicI32::new(0);
static LAST_MOUSE_TICK: AtomicU64 = AtomicU64::new(0);
static LAST_KBD_TICK: AtomicU64 = AtomicU64::new(0);
static WATCHDOG_MOUSE_MS: AtomicU64 = AtomicU64::new(DEFAULT_WATCHDOG_MOUSE_MS);
static WATCHDOG_KBD_MS: AtomicU64 = AtomicU64::new(DEFAULT_WATCHDOG_KBD_MS);

/// G-24 test hook: override watchdog timeouts (default 1500 ms mouse / 3000 ms keyboard).
pub fn set_watchdog_timeouts_for_testing(mouse_ms: u64, kbd_ms: u64) {
    WATCHDOG_MOUSE_MS.store(mouse_ms, Ordering::Release);
    WATCHDOG_KBD_MS.store(kbd_ms, Ordering::Release);
    poll_notify();
}

pub fn swallow_enabled() -> bool {
    SWALLOW.load(Ordering::Acquire)
}

pub fn virtual_held() -> bool {
    VIRTUAL_HELD.load(Ordering::Acquire)
}

pub fn running() -> bool {
    RELAY_RUNNING.load(Ordering::Acquire)
}

pub fn hooks_last_activity_tick() -> u32 {
    LAST_MOUSE_TICK.load(Ordering::Acquire) as u32
}

pub fn kb_last_activity_tick() -> u32 {
    LAST_KBD_TICK.load(Ordering::Acquire) as u32
}

pub fn note_physical_activity(now_tick: u32) {
    LAST_MOUSE_TICK.store(now_tick as u64, Ordering::Release);
    LAST_KBD_TICK.store(now_tick as u64, Ordering::Release);
}

fn tick_now() -> u32 {
    unsafe { ffi::GetTickCount() }
}

fn clear_held_atomics() {
    VIRTUAL_HELD.store(false, Ordering::Release);
    MOUSE_HELD.store(false, Ordering::Release);
    KBD_HELD.store(false, Ordering::Release);
    HELD_BUTTONS.store(0, Ordering::Release);
    HELD_MODIFIERS.store(0, Ordering::Release);
    HELD_KEYS.store(0, Ordering::Release);
}

fn publish(st: &WorkerState) {
    VIRTUAL_HELD.store(st.held(), Ordering::Release);
    MOUSE_HELD.store(st.buttons != 0, Ordering::Release);
    KBD_HELD.store(st.modifiers != 0 || !st.keys.is_empty(), Ordering::Release);
    HELD_BUTTONS.store(st.buttons as i32, Ordering::Release);
    HELD_MODIFIERS.store(st.modifiers as i32, Ordering::Release);
    HELD_KEYS.store(st.keys.len() as i32, Ordering::Release);
}

// ---------------------------------------------------------------------------
// Worker state + item processing
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Default)]
pub struct WorkerState {
    pub buttons: u32,
    pub modifiers: u8,
    pub keys: Vec<u16>,
    pub last_cursor_x: i32,
    pub last_cursor_y: i32,
    pub has_last_cursor: bool,
}

impl WorkerState {
    pub fn held(&self) -> bool {
        self.buttons != 0 || self.modifiers != 0 || !self.keys.is_empty()
    }
}

pub fn clear_worker_state(st: &mut WorkerState) {
    st.buttons = 0;
    st.modifiers = 0;
    st.keys.clear();
}

fn deliver_cursor_move_and_step(
    st: &mut WorkerState,
    tx: i32,
    ty: i32,
    buttons: u32,
    generation: i64,
    queue: &RelayQueue,
    sink: &mut dyn RelaySink,
) {
    if !queue.is_epoch_current(generation) {
        return;
    }
    if !st.has_last_cursor {
        if let Some((cx, cy)) = sink.cursor_pos() {
            st.last_cursor_x = cx;
            st.last_cursor_y = cy;
        }
        st.has_last_cursor = true;
    }
    let bounds = sink.monitor_bounds(tx, ty);
    let (sx, sy) = micro_step_in_bounds(tx as f64, ty as f64, st.last_cursor_x as f64, st.last_cursor_y as f64, bounds);
    sink.set_cursor_pos(tx - sx as i32, ty - sy as i32);
    st.last_cursor_x = tx;
    st.last_cursor_y = ty;
    let p = PointingInput { buttons, x: sx, y: sy, vertical_wheel: 0, horizontal_wheel: 0 };
    let _ = sink.send_pointing(&p);
}

fn deliver_key(st: &mut WorkerState, vk: u32, extended: bool, down: bool, sink: &mut dyn RelaySink, m: &Metrics) -> bool {
    let modbit = vhid::vk_to_modifier_bit(vk);
    let usage = vhid::vk_to_hid_usage(vk, extended);
    if modbit == 0 && usage == 0 {
        return false;
    }
    if modbit != 0 {
        if down {
            st.modifiers |= modbit;
        } else {
            st.modifiers &= !modbit;
        }
    } else if down {
        if !st.keys.contains(&usage) && st.keys.len() < vhid::MAX_KEYS {
            st.keys.push(usage);
        }
    } else {
        st.keys.retain(|k| *k != usage);
    }
    let report = KeyboardInput::from_pressed(st.modifiers, &st.keys);
    if sink.send_keyboard(&report) {
        m.vhid_relay.fetch_add(1, Ordering::Relaxed);
    }
    true
}

/// Process one dequeued item. Returns true when a mouse/keyboard activity was
/// delivered (caller refreshes the watchdog tick).
pub fn process_item(queue: &RelayQueue, st: &mut WorkerState, sink: &mut dyn RelaySink, item: &RelayItem, m: &Metrics) -> bool {
    let gen = item.generation;
    if !queue.is_epoch_current(gen) {
        return false;
    }
    match item.kind {
        KIND_RESET_ALL => {
            clear_worker_state(st);
            sink.reset_all();
            false
        }
        KIND_MOUSE_MOVE => {
            deliver_cursor_move_and_step(st, item.x, item.y, st.buttons, gen, queue, sink);
            m.vhid_mouse_move.fetch_add(1, Ordering::Relaxed);
            m.vhid_relay.fetch_add(1, Ordering::Relaxed);
            true
        }
        KIND_MOUSE_BUTTON => {
            if item.down {
                st.buttons |= item.button_mask;
            } else {
                st.buttons &= !item.button_mask;
            }
            deliver_cursor_move_and_step(st, item.x, item.y, st.buttons, gen, queue, sink);
            m.vhid_relay.fetch_add(1, Ordering::Relaxed);
            true
        }
        KIND_MOUSE_WHEEL | KIND_MOUSE_HWHEEL => {
            let p = PointingInput {
                buttons: st.buttons,
                x: 0,
                y: 0,
                vertical_wheel: if item.kind == KIND_MOUSE_WHEEL { item.wheel_delta } else { 0 },
                horizontal_wheel: if item.kind == KIND_MOUSE_HWHEEL { item.wheel_delta } else { 0 },
            };
            if sink.send_pointing(&p) {
                m.vhid_relay.fetch_add(1, Ordering::Relaxed);
            }
            true
        }
        KIND_KEY_DOWN | KIND_KEY_UP => deliver_key(st, item.vk, item.extended, item.kind == KIND_KEY_DOWN, sink, m),
        _ => false,
    }
}

// ---------------------------------------------------------------------------
// Watchdog (G-24)
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct WatchdogDecision {
    pub mouse: bool,
    pub keyboard: bool,
}

pub fn watchdog_due(now: u32, held: bool, last_tick: u32, timeout_ms: u64) -> bool {
    held && now.wrapping_sub(last_tick) as u64 >= timeout_ms
}

pub fn decide_watchdog(
    now: u32,
    mouse_held: bool,
    last_mouse_tick: u32,
    kbd_held: bool,
    last_kbd_tick: u32,
    mouse_ms: u64,
    kbd_ms: u64,
) -> WatchdogDecision {
    WatchdogDecision {
        mouse: watchdog_due(now, mouse_held, last_mouse_tick, mouse_ms),
        keyboard: watchdog_due(now, kbd_held, last_kbd_tick, kbd_ms),
    }
}

fn watchdog_tick() {
    let now = tick_now();
    let mouse_ms = WATCHDOG_MOUSE_MS.load(Ordering::Acquire);
    let kbd_ms = WATCHDOG_KBD_MS.load(Ordering::Acquire);
    let d = decide_watchdog(
        now,
        MOUSE_HELD.load(Ordering::Acquire),
        LAST_MOUSE_TICK.load(Ordering::Acquire) as u32,
        KBD_HELD.load(Ordering::Acquire),
        LAST_KBD_TICK.load(Ordering::Acquire) as u32,
        mouse_ms,
        kbd_ms,
    );
    if !d.mouse && !d.keyboard {
        return;
    }
    if d.mouse {
        let buttons = HELD_BUTTONS.load(Ordering::Acquire) as u32;
        log::log_line(&format!(
            "watchdog: auto-releasing stuck virtual mouse buttons=0x{:x} after {:.1}s idle",
            buttons,
            mouse_ms as f64 / 1000.0
        ));
    }
    if d.keyboard {
        let modifiers = HELD_MODIFIERS.load(Ordering::Acquire) as u32;
        log::log_line(&format!(
            "watchdog: auto-releasing stuck virtual keyboard mod=0x{:x} after {:.1}s idle",
            modifiers,
            kbd_ms as f64 / 1000.0
        ));
    }
    clear_held_atomics();
    LAST_MOUSE_TICK.store(now as u64, Ordering::Release);
    LAST_KBD_TICK.store(now as u64, Ordering::Release);
    queue().enqueue_reset_all();
    vhid::reset_all_silent();
}

// ---------------------------------------------------------------------------
// Hook-callable entry points (no blocking; see hooks.rs)
// ---------------------------------------------------------------------------

pub fn enqueue_from_hook(item: RelayItem) -> i64 {
    queue().enqueue(item)
}

pub fn enqueue_reset_all() -> i64 {
    queue().enqueue_reset_all()
}

/// Esc / physical click while a virtual button/key is held, or the self-test
/// mock path: reset at once. When the relay is not running there is no worker
/// to drain the reset, so clear the backend synchronously (G-25).
pub fn reset_virtual_state() {
    let had_state = VIRTUAL_HELD.load(Ordering::Acquire);
    enqueue_reset_all();
    if had_state && !RELAY_RUNNING.load(Ordering::Acquire) {
        vhid::reset_all_silent();
        clear_held_atomics();
    }
}

/// G-30: keep the system awake while input relay is active.
pub fn set_input_active(on: bool) -> bool {
    INPUT_ACTIVE.store(on, Ordering::Release);
    let flags = ffi::ES_CONTINUOUS | if on { ffi::ES_SYSTEM_REQUIRED } else { 0 };
    (unsafe { ffi::SetThreadExecutionState(flags) }) != 0
}

pub fn input_active() -> bool {
    INPUT_ACTIVE.load(Ordering::Acquire)
}

// ---------------------------------------------------------------------------
// Threads: worker + poll
// ---------------------------------------------------------------------------

// R11: event-driven poll thread. The 50 ms polling loop is replaced by a
// deadline scheduler: the poll thread sleeps until the earliest real deadline
// (watchdog due, vhid probe refresh 500 ms / select retry 2 s, hook self-check
// 1 s) and is woken early when something changes (relay stop, watchdog timeout
// override, the worker arming a held button/key). The swallow gate no longer
// waits for a poll tick: `update_swallow()` is called synchronously by
// `wb_set_flags` / `wb_driver_probe` / `start()` as well.
static POLL_WAKE_M: Mutex<()> = Mutex::new(());
static POLL_WAKE_CV: Condvar = Condvar::new();
static POLL_PENDING: AtomicBool = AtomicBool::new(false);

/// Wake the relay poll thread now (recompute deadlines / exit).
pub fn poll_notify() {
    POLL_PENDING.store(true, Ordering::Release);
    {
        let _g = POLL_WAKE_M.lock().unwrap_or_else(|e| e.into_inner());
    }
    POLL_WAKE_CV.notify_all();
}

fn poll_wait(delay_ms: u64) {
    if delay_ms == 0 {
        return;
    }
    let g = POLL_WAKE_M.lock().unwrap_or_else(|e| e.into_inner());
    if POLL_PENDING.swap(false, Ordering::AcqRel) {
        return;
    }
    if !POLL_RUNNING.load(Ordering::Acquire) {
        return;
    }
    let _ = POLL_WAKE_CV.wait_timeout(g, Duration::from_millis(delay_ms)).unwrap_or_else(|e| e.into_inner());
}

/// Milliseconds from `now` to the earliest poll-thread deadline (0 = due now):
/// hook self-check, vhid probe refresh / select retry, watchdog mouse/kbd.
fn poll_delay_ms(now: u32, last_self_check: u32) -> u64 {
    let elapsed_self = now.wrapping_sub(last_self_check) as u64;
    let mut d = (SELF_CHECK_INTERVAL_MS as u64).saturating_sub(elapsed_self);
    let vd = vhid::next_due_ms();
    if vd < d {
        d = vd;
    }
    if MOUSE_HELD.load(Ordering::Acquire) {
        let mouse_ms = WATCHDOG_MOUSE_MS.load(Ordering::Acquire);
        let el = now.wrapping_sub(LAST_MOUSE_TICK.load(Ordering::Acquire) as u32) as u64;
        let rest = if el >= mouse_ms { 0 } else { mouse_ms - el };
        if rest < d {
            d = rest;
        }
    }
    if KBD_HELD.load(Ordering::Acquire) {
        let kbd_ms = WATCHDOG_KBD_MS.load(Ordering::Acquire);
        let el = now.wrapping_sub(LAST_KBD_TICK.load(Ordering::Acquire) as u32) as u64;
        let rest = if el >= kbd_ms { 0 } else { kbd_ms - el };
        if rest < d {
            d = rest;
        }
    }
    d
}

fn boost_priority(priority: i32) {
    unsafe {
        ffi::SetThreadPriority(ffi::GetCurrentThread(), priority);
    }
}

fn worker_loop() {
    log::log_line(&enable_worker_dpi_awareness());
    boost_priority(ffi::THREAD_PRIORITY_TIME_CRITICAL);
    let q = queue();
    let mut sink = RealSink { cached_bounds: None };
    let mut st = WorkerState::default();
    let mut armed = false;
    loop {
        match q.dequeue_blocking() {
            None => {
                if !RELAY_RUNNING.load(Ordering::Acquire) {
                    break;
                }
            }
            Some(item) => {
                let delivered = process_item(q, &mut st, &mut sink, &item, &METRICS);
                if delivered {
                    let now = tick_now() as u64;
                    if item.kind == KIND_KEY_DOWN || item.kind == KIND_KEY_UP {
                        LAST_KBD_TICK.store(now, Ordering::Release);
                    } else {
                        LAST_MOUSE_TICK.store(now, Ordering::Release);
                    }
                }
                publish(&st);
                let held_now = st.held();
                if held_now != armed {
                    armed = held_now;
                    if held_now {
                        // Arm the watchdog deadline in the poll thread immediately.
                        poll_notify();
                    }
                }
            }
        }
    }
    publish(&st);
}

/// Recompute the hook swallow gate (`SWALLOW`) from the current bridge flags,
/// relay running state and cached VHID readiness. Lock-light (two uncontended
/// mutexes) and called synchronously on every relevant change, so a toggle
/// takes effect immediately instead of at the next poll tick.
pub fn update_swallow() {
    let flag_on = {
        let bridge = state::bridge();
        match bridge.0.lock() {
            Ok(g) => (g.flags & FLAG_VHID_SWALLOW) != 0,
            Err(e) => (e.into_inner().flags & FLAG_VHID_SWALLOW) != 0,
        }
    };
    let on = RELAY_RUNNING.load(Ordering::Acquire) && flag_on && vhid::cached_ready();
    SWALLOW.store(on, Ordering::Release);
}

fn poll_loop() {
    let mut last_self_check: u32 = tick_now();
    loop {
        if !POLL_RUNNING.load(Ordering::Acquire) {
            break;
        }
        update_swallow();
        vhid::tick();
        update_swallow();
        watchdog_tick();
        let now = tick_now();
        if now.wrapping_sub(last_self_check) >= SELF_CHECK_INTERVAL_MS {
            last_self_check = now;
            hooks::self_check_tick();
        }
        let delay = poll_delay_ms(now, last_self_check);
        poll_wait(delay);
    }
}

struct Handles {
    worker: JoinHandle<()>,
    poll: JoinHandle<()>,
}

static HANDLES: Mutex<Option<Handles>> = Mutex::new(None);

fn handles_lock() -> std::sync::MutexGuard<'static, Option<Handles>> {
    HANDLES.lock().unwrap_or_else(|e| e.into_inner())
}

/// Start the relay worker + poll threads. Idempotent: already running -> true.
/// Hooks are installed separately via `hooks::install` (`wb_hooks_install`).
pub fn start() -> bool {
    let mut h = handles_lock();
    if RELAY_RUNNING.load(Ordering::Acquire) && h.is_some() {
        return true;
    }
    let q = queue();
    q.reset_open();
    queue().clear_pending();
    clear_held_atomics();
    RELAY_RUNNING.store(true, Ordering::Release);
    POLL_RUNNING.store(true, Ordering::Release);
    let worker = match thread::Builder::new().name("skyultra-relay-worker".to_string()).spawn(worker_loop) {
        Ok(t) => t,
        Err(_) => {
            RELAY_RUNNING.store(false, Ordering::Release);
            POLL_RUNNING.store(false, Ordering::Release);
            return false;
        }
    };
    let poll = match thread::Builder::new().name("skyultra-relay-poll".to_string()).spawn(poll_loop) {
        Ok(t) => t,
        Err(_) => {
            POLL_RUNNING.store(false, Ordering::Release);
            RELAY_RUNNING.store(false, Ordering::Release);
            q.close();
            let _ = worker.join();
            return false;
        }
    };
    *h = Some(Handles { worker, poll });
    update_swallow();
    true
}

/// Stop the relay: enqueue ResetAll (worker clears held state + resets backend),
/// close the queue, join both threads, then clear held flags and reset again as
/// the safety net required by G-26.
pub fn stop() -> bool {
    let mut h = handles_lock();
    let was_running = RELAY_RUNNING.swap(false, Ordering::Acquire);
    POLL_RUNNING.store(false, Ordering::Release);
    SWALLOW.store(false, Ordering::Release);
    poll_notify();
    if was_running {
        let q = queue();
        q.enqueue_reset_all();
        q.close();
    }
    if let Some(hd) = h.take() {
        let _ = hd.worker.join();
        let _ = hd.poll.join();
    }
    if was_running {
        queue().clear_pending();
        clear_held_atomics();
        vhid::reset_all_silent();
    }
    true
}

/// G-26 shutdown sequence for `wb_shutdown`: stop the hooks first, then the
/// relay (queue close + held clear), then reset the VHID backend as the final
/// fallback so no virtual button/key is left stuck.
pub fn shutdown_all() {
    hooks::shutdown();
    let _ = stop();
    let _ = vhid::reset_all();
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct FakeSink {
        resets: u32,
        pointing: Vec<PointingInput>,
        keyboard: Vec<KeyboardInput>,
        set_cursor: Vec<(i32, i32)>,
        cursor: (i32, i32),
        bounds: Bounds,
        send_ok: bool,
    }

    impl FakeSink {
        fn new(cursor: (i32, i32), bounds: Bounds) -> Self {
            FakeSink { cursor, bounds, send_ok: true, ..Default::default() }
        }
    }

    impl RelaySink for FakeSink {
        fn reset_all(&mut self) -> bool {
            self.resets += 1;
            true
        }
        fn send_pointing(&mut self, input: &PointingInput) -> bool {
            self.pointing.push(*input);
            self.send_ok
        }
        fn send_keyboard(&mut self, input: &KeyboardInput) -> bool {
            self.keyboard.push(*input);
            self.send_ok
        }
        fn cursor_pos(&mut self) -> Option<(i32, i32)> {
            Some(self.cursor)
        }
        fn set_cursor_pos(&mut self, x: i32, y: i32) -> bool {
            self.set_cursor.push((x, y));
            true
        }
        fn monitor_bounds(&mut self, _x: i32, _y: i32) -> Bounds {
            self.bounds
        }
    }

    fn full_hd() -> Bounds {
        Bounds { left: 0, top: 0, width: 1920, height: 1080 }
    }

    fn pop(q: &RelayQueue) -> RelayItem {
        q.try_dequeue(0).expect("queue item")
    }

    #[test]
    fn relay_queue_rejects_small_capacity() {
        assert!(RelayQueue::new(3).is_none());
        assert!(RelayQueue::new(0).is_none());
        let q = RelayQueue::new(MIN_QUEUE_CAPACITY).expect("min capacity");
        assert_eq!(q.count(), 0);
        assert!(RelayQueue::new(DEFAULT_QUEUE_CAPACITY).is_some());
    }

    #[test]
    fn relay_queue_coalesces_moves() {
        let q = RelayQueue::new(8).unwrap();
        q.enqueue(RelayItem::mouse_move(1, 1));
        q.enqueue(RelayItem::mouse_move(2, 2));
        q.enqueue(RelayItem::mouse_move(3, 3));
        assert_eq!(q.count(), 1);
        assert_eq!(q.coalesced_move_count(), 2);
        let it = pop(&q);
        assert_eq!((it.kind, it.x, it.y), (KIND_MOUSE_MOVE, 3, 3));
        // A non-move between moves stops coalescing with the earlier move? No:
        // move after button coalesces with the button? Only with a MouseMove.
        q.enqueue(RelayItem::mouse_move(4, 4));
        q.enqueue(RelayItem::key(0x41, false, true));
        q.enqueue(RelayItem::mouse_move(5, 5));
        assert_eq!(q.count(), 3);
    }

    #[test]
    fn relay_queue_evicts_oldest_move_when_full() {
        let q = RelayQueue::new(4).unwrap();
        q.enqueue(RelayItem::key(0x41, false, true));
        q.enqueue(RelayItem::mouse_move(1, 1));
        q.enqueue(RelayItem::key(0x42, false, true));
        q.enqueue(RelayItem::key(0x43, false, true));
        assert_eq!(q.count(), 4);
        q.enqueue(RelayItem::key(0x44, false, true));
        assert_eq!(q.count(), 4);
        assert_eq!(q.overflow_reset_count(), 0);
        let kinds: Vec<i32> = (0..4).map(|_| pop(&q).kind).collect();
        assert_eq!(kinds, vec![KIND_KEY_DOWN, KIND_KEY_DOWN, KIND_KEY_DOWN, KIND_KEY_DOWN]);
        let first = { let q2 = RelayQueue::new(4).unwrap(); q2.enqueue(RelayItem::mouse_move(9, 9)); q2.try_dequeue(0).unwrap() };
        assert_eq!(first.x, 9);
    }

    #[test]
    fn relay_queue_overflow_non_move_injects_reset() {
        let q = RelayQueue::new(4).unwrap();
        for i in 0..4 {
            q.enqueue(RelayItem::key(0x41 + i, false, true));
        }
        let epoch = q.enqueue(RelayItem::key(0x45, false, true));
        assert_eq!(q.overflow_reset_count(), 1);
        assert_eq!(q.current_epoch(), epoch);
        assert_eq!(q.count(), 2);
        let first = pop(&q);
        assert_eq!(first.kind, KIND_RESET_ALL);
        assert_eq!(first.generation, epoch);
        let second = pop(&q);
        assert_eq!(second.vk, 0x45);
        assert_eq!(second.generation, epoch);
    }

    #[test]
    fn relay_queue_overflow_drops_new_move() {
        let q = RelayQueue::new(4).unwrap();
        for _ in 0..4 {
            q.enqueue(RelayItem::key(0x41, false, true));
        }
        let before = q.current_epoch();
        q.enqueue(RelayItem::mouse_move(7, 7));
        assert_eq!(q.count(), 4);
        assert_eq!(q.coalesced_move_count(), 1);
        assert_eq!(q.overflow_reset_count(), 0);
        assert_eq!(q.current_epoch(), before);
    }

    #[test]
    fn relay_queue_reset_all_bumps_epoch_and_clears() {
        let q = RelayQueue::new(8).unwrap();
        q.enqueue(RelayItem::mouse_move(1, 1));
        q.enqueue(RelayItem::key(0x41, false, true));
        let old = q.current_epoch();
        let ep = q.enqueue_reset_all();
        assert_eq!(ep, old + 1);
        assert_eq!(q.count(), 1);
        assert!(!q.is_epoch_current(old));
        assert!(q.is_epoch_current(ep));
        let it = pop(&q);
        assert_eq!(it.kind, KIND_RESET_ALL);
        assert_eq!(it.generation, ep);
        // ResetOpen keeps the epoch, reopens, and drops leftovers.
        q.close();
        q.reset_open();
        q.enqueue(RelayItem::mouse_move(2, 2));
        assert!(q.is_epoch_current(ep));
        assert_eq!(q.count(), 1);
        q.clear_pending();
        assert_eq!(q.count(), 0);
    }

    #[test]
    fn relay_queue_close_returns_none_when_drained() {
        let q = RelayQueue::new(4).unwrap();
        q.enqueue(RelayItem::mouse_move(1, 1));
        q.close();
        assert!(q.try_dequeue(50).is_some());
        assert!(q.try_dequeue(50).is_none());
    }

    #[test]
    fn relay_queue_try_dequeue_timeout() {
        let q = RelayQueue::new(4).unwrap();
        let t0 = std::time::Instant::now();
        assert!(q.try_dequeue(30).is_none());
        assert!(t0.elapsed() >= Duration::from_millis(20));
        q.enqueue(RelayItem::mouse_move(1, 1));
        assert!(q.try_dequeue(0).is_some());
    }

    #[test]
    fn relay_clamp_sbyte_and_wheel_delta() {
        assert_eq!(clamp_sbyte(200), 127);
        assert_eq!(clamp_sbyte(-200), -127);
        assert_eq!(clamp_sbyte(-128), -127);
        assert_eq!(clamp_sbyte(42), 42);
        assert_eq!(wheel_delta(120 << 16), 1);
        assert_eq!(wheel_delta(((-120i16 as u16) as u32) << 16), -1);
        assert_eq!(wheel_delta(240 << 16), 2);
        assert_eq!(wheel_delta(((-240i16 as u16) as u32) << 16), -2);
        assert_eq!(wheel_delta(0), 0);
        assert_eq!(wheel_delta((20000i16 as u16 as u32) << 16), 127);
    }

    #[test]
    fn relay_micro_step_basic_and_bounds() {
        let b = full_hd();
        assert_eq!(micro_step_in_bounds(100.0, 100.0, 100.0, 100.0, b), (1, 0));
        assert_eq!(micro_step_in_bounds(110.0, 112.0, 100.0, 100.0, b), (0, 1));
        assert_eq!(micro_step_in_bounds(112.0, 110.0, 100.0, 100.0, b), (1, 0));
        assert_eq!(micro_step_in_bounds(90.0, 100.0, 100.0, 100.0, b), (-1, 0));
        assert_eq!(micro_step_in_bounds(100.0, 90.0, 100.0, 100.0, b), (0, -1));
        // On the left/top edge a +1 step would leave the monitor -> candidate flips.
        assert_eq!(micro_step_in_bounds(0.0, 0.0, 0.0, 0.0, b), (-1, 0));
    }

    #[test]
    fn relay_micro_step_negative_bounds_and_edge() {
        let b = Bounds { left: -1920, top: -300, width: 1920, height: 1080 };
        assert_eq!(micro_step_in_bounds(-1919.0, 100.0, -1920.0, 100.0, b), (1, 0));
        assert_eq!(micro_step_in_bounds(-1921.0, 100.0, -1920.0, 100.0, b), (-1, 0));
        // Degenerate bounds: only the left-edge guard applies.
        let d = Bounds { left: 0, top: 0, width: 1, height: 1 };
        assert_eq!(micro_step_in_bounds(1.0, 1.0, 1.0, 1.0, d), (-1, 0));
        assert_eq!(micro_step_in_bounds(5.0, 1.0, 1.0, 1.0, d), (1, 0));
    }

    #[test]
    fn relay_process_move_and_button() {
        let q = RelayQueue::new(16).unwrap();
        let mut st = WorkerState::default();
        let mut sink = FakeSink::new((100, 100), full_hd());
        let m = Metrics::new();
        let ep = q.enqueue(RelayItem::mouse_move(105, 107));
        let it = pop(&q);
        assert!(process_item(&q, &mut st, &mut sink, &it, &m));
        assert_eq!(sink.set_cursor, vec![(105, 106)]);
        assert_eq!(sink.pointing.len(), 1);
        assert_eq!(sink.pointing[0], PointingInput { buttons: 0, x: 0, y: 1, vertical_wheel: 0, horizontal_wheel: 0 });
        assert_eq!((st.last_cursor_x, st.last_cursor_y), (105, 107));
        assert!(st.has_last_cursor);

        let ep2 = q.enqueue(RelayItem::mouse_button(105, 107, vhid::BTN_LEFT, true));
        assert_eq!(ep2, ep);
        let it = pop(&q);
        assert!(process_item(&q, &mut st, &mut sink, &it, &m));
        assert_eq!(st.buttons, vhid::BTN_LEFT);
        assert_eq!(sink.set_cursor[1], (104, 107));
        assert_eq!(sink.pointing[1], PointingInput { buttons: vhid::BTN_LEFT, x: 1, y: 0, vertical_wheel: 0, horizontal_wheel: 0 });
        assert!(st.held());

        q.enqueue(RelayItem::mouse_button(105, 107, vhid::BTN_LEFT, false));
        let it = pop(&q);
        assert!(process_item(&q, &mut st, &mut sink, &it, &m));
        assert_eq!(st.buttons, 0);
        assert_eq!(sink.pointing[2].buttons, 0);
        assert!(!st.held());
        let c = m.snapshot();
        assert_eq!(c.vhid_relay, 3);
        assert_eq!(c.vhid_mouse_move, 1);
        assert_eq!(c.physical_fast_path, 0);
    }

    #[test]
    fn relay_process_wheel() {
        let q = RelayQueue::new(16).unwrap();
        let mut st = WorkerState::default();
        let mut sink = FakeSink::new((10, 10), full_hd());
        let m = Metrics::new();
        st.buttons = vhid::BTN_RIGHT;
        q.enqueue(RelayItem::mouse_wheel(10, 10, 1, false));
        let it = pop(&q);
        assert!(process_item(&q, &mut st, &mut sink, &it, &m));
        assert_eq!(sink.pointing[0], PointingInput { buttons: vhid::BTN_RIGHT, x: 0, y: 0, vertical_wheel: 1, horizontal_wheel: 0 });
        q.enqueue(RelayItem::mouse_wheel(10, 10, -2, true));
        let it = pop(&q);
        assert!(process_item(&q, &mut st, &mut sink, &it, &m));
        assert_eq!(sink.pointing[1].vertical_wheel, 0);
        assert_eq!(sink.pointing[1].horizontal_wheel, -2);
        assert_eq!(m.snapshot().vhid_relay, 2);
        // Failed send does not count.
        sink.send_ok = false;
        q.enqueue(RelayItem::mouse_wheel(10, 10, 1, false));
        let it = pop(&q);
        process_item(&q, &mut st, &mut sink, &it, &m);
        assert_eq!(m.snapshot().vhid_relay, 2);
    }

    #[test]
    fn relay_process_key_and_modifier() {
        let q = RelayQueue::new(16).unwrap();
        let mut st = WorkerState::default();
        let mut sink = FakeSink::new((0, 0), full_hd());
        let m = Metrics::new();
        q.enqueue(RelayItem::key(0x41, false, true));
        let it = pop(&q);
        assert!(process_item(&q, &mut st, &mut sink, &it, &m));
        assert_eq!(sink.keyboard[0].modifiers, 0);
        assert_eq!(sink.keyboard[0].keys[0], 0x04);
        assert_eq!(sink.keyboard[0].report_id, 1);
        // Shift down sets the modifier bit; key stays pressed; duplicate key down is a no-op.
        q.enqueue(RelayItem::key(0xA0, false, true));
        let it = pop(&q);
        assert!(process_item(&q, &mut st, &mut sink, &it, &m));
        assert_eq!(st.modifiers, vhid::MOD_LSHIFT);
        assert_eq!(sink.keyboard[1].modifiers, vhid::MOD_LSHIFT);
        assert_eq!(sink.keyboard[1].keys[0], 0x04);
        q.enqueue(RelayItem::key(0x41, false, true));
        let it = pop(&q);
        assert!(process_item(&q, &mut st, &mut sink, &it, &m));
        assert_eq!(st.keys, vec![0x04]);
        // Extended Enter maps to 0x58.
        q.enqueue(RelayItem::key(0x0D, true, true));
        let it = pop(&q);
        assert!(process_item(&q, &mut st, &mut sink, &it, &m));
        assert_eq!(&sink.keyboard[3].keys[..2], &[0x04, 0x58]);
        // Releases.
        for (vk, ext) in [(0x41u32, false), (0x0D, true), (0xA0, false)] {
            q.enqueue(RelayItem::key(vk, ext, false));
            let it = pop(&q);
            assert!(process_item(&q, &mut st, &mut sink, &it, &m));
        }
        assert_eq!(st.modifiers, 0);
        assert!(st.keys.is_empty());
        assert!(!st.held());
        // Unmapped VK: no send, returns false.
        let n_before = sink.keyboard.len();
        q.enqueue(RelayItem::key(0xFF, false, true));
        let it = pop(&q);
        assert!(!process_item(&q, &mut st, &mut sink, &it, &m));
        assert_eq!(sink.keyboard.len(), n_before);
        assert_eq!(m.snapshot().vhid_relay, 7);
    }

    #[test]
    fn relay_process_reset_clears_state() {
        let q = RelayQueue::new(16).unwrap();
        let mut st = WorkerState::default();
        let mut sink = FakeSink::new((0, 0), full_hd());
        let m = Metrics::new();
        st.buttons = vhid::BTN_LEFT;
        st.modifiers = vhid::MOD_LALT;
        st.keys.push(0x04);
        let ep = q.enqueue_reset_all();
        let it = pop(&q);
        assert!(!process_item(&q, &mut st, &mut sink, &it, &m));
        assert_eq!(sink.resets, 1);
        assert_eq!(st.buttons, 0);
        assert_eq!(st.modifiers, 0);
        assert!(st.keys.is_empty());
        assert!(!st.held());
        assert_eq!(it.generation, ep);
    }

    #[test]
    fn relay_process_stale_epoch_ignored() {
        let q = RelayQueue::new(16).unwrap();
        let mut st = WorkerState::default();
        let mut sink = FakeSink::new((100, 100), full_hd());
        let m = Metrics::new();
        let old_move = RelayItem { generation: 0, ..RelayItem::mouse_move(105, 107) };
        let ep = q.enqueue_reset_all();
        assert_eq!(ep, 1);
        assert!(!process_item(&q, &mut st, &mut sink, &old_move, &m));
        assert!(sink.pointing.is_empty());
        assert!(sink.set_cursor.is_empty());
        assert_eq!(m.snapshot().vhid_relay, 0);
        let stale_reset = RelayItem { generation: 0, ..RelayItem::reset_all() };
        assert!(!process_item(&q, &mut st, &mut sink, &stale_reset, &m));
        assert_eq!(sink.resets, 0);
    }

    #[test]
    fn relay_watchdog_due_pure() {
        assert!(watchdog_due(1500, true, 0, 1500));
        assert!(!watchdog_due(1499, true, 0, 1500));
        assert!(!watchdog_due(5000, false, 0, 1500));
        // tick wrap-around (u32) still measures elapsed correctly.
        assert!(watchdog_due(0x100, true, 0xFFFF_FF00, 0x200));
        assert!(!watchdog_due(0x100, true, 0xFFFF_FF00, 0x300));
        let d = decide_watchdog(2000, true, 0, true, 0, 1500, 3000);
        assert_eq!(d, WatchdogDecision { mouse: true, keyboard: false });
        let d2 = decide_watchdog(3000, true, 1600, true, 0, 1500, 3000);
        assert_eq!(d2, WatchdogDecision { mouse: false, keyboard: true });
        assert_eq!(decide_watchdog(0, false, 0, false, 0, 1500, 3000), WatchdogDecision::default());
        // Defaults match G-24.
        assert_eq!(DEFAULT_WATCHDOG_MOUSE_MS, 1500);
        assert_eq!(DEFAULT_WATCHDOG_KBD_MS, 3000);
    }

    #[test]
    fn relay_worker_dpi_awareness_switch_reports_state() {
        // O-8: on Win10 1607+ the worker-thread switch must succeed and report the
        // resulting awareness (non-empty, starts with our log prefix).
        let line = enable_worker_dpi_awareness();
        assert!(line.starts_with("relay: worker thread dpi "), "{}", line);
        assert!(!line.contains("FAILED"), "{}", line);
    }

    #[test]
    fn relay_metrics_snapshot() {
        let m = Metrics::new();
        m.vhid_relay.fetch_add(2, Ordering::Relaxed);
        m.vhid_mouse_move.fetch_add(3, Ordering::Relaxed);
        m.bump_unicode_passthrough();
        m.bump_physical_fast_path();
        m.bump_physical_fast_path();
        m.bump_cross_proc_wda_blocked();
        let c = m.snapshot();
        assert_eq!(c.vhid_relay, 2);
        assert_eq!(c.vhid_mouse_move, 3);
        assert_eq!(c.unicode_passthrough, 1);
        assert_eq!(c.physical_fast_path, 2);
        assert_eq!(c.cross_proc_wda_blocked, 1);
    }
}
