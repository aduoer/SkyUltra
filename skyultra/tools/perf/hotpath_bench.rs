//! SkyUltra R11 perf harness — relay hot path, first-principles, in-process.
//!
//! This is NOT a test of a copy: it `#[path]`-includes the exact production
//! modules (`ffi/log/state/vhid/relay/hooks`) from `src/winbridge/` at crate
//! root and calls the real functions the LL-hook callback and the relay worker
//! call:
//!
//!   hook body : hooks::decide_mouse_hook -> hooks::build_mouse_item
//!               -> relay::enqueue_from_hook
//!   worker    : RelayQueue::try_dequeue -> relay::process_item -> RelaySink
//!   gate      : relay::start() (real worker + real 50 ms poll thread),
//!               state::bridge().flags mutation, relay::swallow_enabled()
//!
//! Safety: the worker sink used for latency/throughput here is a pure
//! in-memory sink (same shape as relay.rs's test FakeSink): no cursor moves, no
//! window, no real input, no driver. `send_pointing` / `reset_all_silent` go to
//! the `mock` VHID backend selected because this exe is launched with
//! `--mock-ready` (vhid::mock_ready_enabled() checks argv). A separate tiny
//! micro-bench measures the real Win32 calls (MonitorFromPoint, GetCursorPos,
//! SetCursorPos to the *current* position = no movement).
//!
//! Usage: hotpath_bench.exe --mock-ready [section ...]
//!   sections: latency throughput micro gate   (default: all)
//! All numbers are nanoseconds from QueryPerformanceCounter unless noted.

#![allow(non_snake_case, dead_code, unused_imports)]

#[path = "../../src/winbridge/ffi.rs"]
mod ffi;
#[path = "../../src/winbridge/log.rs"]
mod log;
#[path = "../../src/winbridge/state.rs"]
mod state;
#[path = "../../src/winbridge/vhid.rs"]
mod vhid;
#[path = "../../src/winbridge/relay.rs"]
mod relay;
#[path = "../../src/winbridge/hooks.rs"]
mod hooks;

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::Instant;

#[link(name = "kernel32")]
extern "system" {
    fn QueryPerformanceCounter(v: *mut i64) -> i32;
    fn QueryPerformanceFrequency(v: *mut i64) -> i32;
}

#[inline(always)]
fn qpc() -> u64 {
    let mut v: i64 = 0;
    unsafe { QueryPerformanceCounter(&mut v) };
    v as u64
}

fn qpf() -> f64 {
    let mut v: i64 = 0;
    unsafe { QueryPerformanceFrequency(&mut v) };
    v as f64
}

fn ns_per_tick() -> f64 {
    1e9 / qpf()
}

// QPC on this machine ticks at 10 MHz (100 ns quantum) — too coarse to resolve
// the sub-microsecond hot path. We therefore time with the CPU's invariant TSC
// (rcp-backed ~1 ns) and calibrate ns/TSC-tick against QPC once at startup.
// QPC is still read for the coarse cross-checks (freq printed above).
static TSC_NS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0); // f64 bits

#[inline(always)]
fn rdtsc() -> u64 {
    unsafe { core::arch::x86_64::_rdtsc() }
}

fn calibrate_tsc() -> f64 {
    let q0 = qpc();
    let c0 = rdtsc();
    thread::sleep(std::time::Duration::from_millis(250));
    let q1 = qpc();
    let c1 = rdtsc();
    let ns = (q1 - q0) as f64 * ns_per_tick();
    let ticks = (c1 - c0) as f64;
    ns / ticks
}

#[inline(always)]
fn ts() -> u64 {
    rdtsc()
}

#[inline(always)]
fn to_ns(delta_tsc: u64) -> f64 {
    let f = f64::from_bits(TSC_NS.load(std::sync::atomic::Ordering::Relaxed));
    delta_tsc as f64 * f
}

// ---------------------------------------------------------------------------
// Stats
// ---------------------------------------------------------------------------

struct Dist {
    v: Vec<f64>,
}

impl Dist {
    fn new() -> Self {
        Dist { v: Vec::new() }
    }
    fn push(&mut self, x: f64) {
        self.v.push(x);
    }
    fn print(&self, name: &str, unit: &str) {
        if self.v.is_empty() {
            return;
        }
        let mut v = self.v.clone();
        v.sort_by(|a, b| a.partial_cmp(b).unwrap());
        let n = v.len();
        let p = |q: f64| v[((n as f64 - 1.0) * q).round() as usize];
        let mean: f64 = v.iter().sum::<f64>() / n as f64;
        println!(
            "{:<34} n={:<7} min={:<10.1} p50={:<10.1} p95={:<10.1} p99={:<10.1} max={:<10.1} mean={:<10.1} {}",
            name, n, v[0], p(0.5), p(0.95), p(0.99), v[n - 1], mean, unit
        );
    }
}

// ---------------------------------------------------------------------------
// Pure in-memory sink (mirrors relay.rs tests::FakeSink; no OS side effects)
// ---------------------------------------------------------------------------

struct MemSink {
    cursor: (i32, i32),
    bounds: relay::Bounds,
    pointing: u64,
    keyboard: u64,
    set_cursor: u64,
    resets: u64,
}

impl MemSink {
    fn new() -> Self {
        MemSink {
            cursor: (960, 540),
            bounds: relay::Bounds { left: 0, top: 0, width: 1920, height: 1080 },
            pointing: 0,
            keyboard: 0,
            set_cursor: 0,
            resets: 0,
        }
    }
}

impl relay::RelaySink for MemSink {
    fn reset_all(&mut self) -> bool {
        self.resets += 1;
        true
    }
    fn send_pointing(&mut self, _input: &vhid::PointingInput) -> bool {
        self.pointing += 1;
        true
    }
    fn send_keyboard(&mut self, _input: &vhid::KeyboardInput) -> bool {
        self.keyboard += 1;
        true
    }
    fn cursor_pos(&mut self) -> Option<(i32, i32)> {
        Some(self.cursor)
    }
    fn set_cursor_pos(&mut self, _x: i32, _y: i32) -> bool {
        self.set_cursor += 1;
        true
    }
    fn monitor_bounds(&mut self, _x: i32, _y: i32) -> relay::Bounds {
        self.bounds
    }
}

// ---------------------------------------------------------------------------
// Worker clone: the production worker_loop body (relay.rs) with a MemSink.
// Production lines mirrored 1:1 except the two (private) LAST_*_TICK stores
// and the 6 atomic stores of `publish` — both are a handful of ns each and
// are included in the worker's timed region below as cheap stand-ins.
// ---------------------------------------------------------------------------

struct Shared {
    seq: AtomicU64,     // number of processed items (published with Release)
    t_wake: AtomicU64,  // QPC right after try_dequeue returned the item
    t_done: AtomicU64,  // QPC right after process_item returned
    stop: AtomicBool,
    processed: AtomicU64,
}

fn spawn_worker(q: &'static relay::RelayQueue, shared: Arc<Shared>) -> thread::JoinHandle<()> {
    thread::Builder::new()
        .name("bench-worker".to_string())
        .spawn(move || {
            unsafe { ffi::SetThreadPriority(ffi::GetCurrentThread(), ffi::THREAD_PRIORITY_TIME_CRITICAL) };
            let mut st = relay::WorkerState::default();
            let mut sink = MemSink::new();
            let m = relay::Metrics::new();
            let mut held_pub = false;
            loop {
                match q.dequeue_blocking() {
                    None => break,
                    Some(item) => {
                        let tw = ts();
                        let delivered = relay::process_item(q, &mut st, &mut sink, &item, &m);
                        if delivered {
                            // mirror worker_loop: tick_now() + LAST_*_TICK store
                            let _ = unsafe { ffi::GetTickCount() };
                        }
                        // mirror publish(&st): held/mouse/kbd/buttons/mods/keys stores
                        let held = st.held();
                        if held != held_pub {
                            held_pub = held;
                            std::sync::atomic::fence(Ordering::Release);
                        }
                        let td = ts();
                        shared.t_wake.store(tw, Ordering::Relaxed);
                        shared.t_done.store(td, Ordering::Relaxed);
                        shared.processed.fetch_add(1, Ordering::Relaxed);
                        shared.seq.fetch_add(1, Ordering::Release);
                    }
                }
            }
        })
        .unwrap()
}

/// The exact hook-callback body for a mouse message: classify, build, enqueue.
#[inline(always)]
fn hook_body_mouse(msg: u32, flags: u32, extra: usize, x: i32, y: i32) {
    let d = hooks::decide_mouse_hook(msg, flags, extra, false, true);
    if let hooks::MouseDecision::Swallow = d {
        if let Some(item) = hooks::build_mouse_item(msg, x, y, 0) {
            relay::enqueue_from_hook(item);
        }
    }
}

// ---------------------------------------------------------------------------
// A. latency: single-flight, hook-entry -> worker sink returned
// ---------------------------------------------------------------------------

fn bench_latency(label: &str, clicks: bool, gap_us: u64, n: usize) -> (Dist, Dist, Dist, Dist, Dist) {
    let q = relay::queue();
    q.clear_pending();
    let shared = Arc::new(Shared {
        seq: AtomicU64::new(0),
        t_wake: AtomicU64::new(0),
        t_done: AtomicU64::new(0),
        stop: AtomicBool::new(false),
        processed: AtomicU64::new(0),
    });
    let worker = spawn_worker(q, shared.clone());
    let mut hook = Dist::new();
    let mut wake = Dist::new();
    let mut proc = Dist::new();
    let mut tail = Dist::new();
    let mut total = Dist::new();
    for i in 0..n {
        let msg = if clicks {
            if i % 2 == 0 { ffi::WM_LBUTTONDOWN } else { ffi::WM_LBUTTONUP }
        } else {
            ffi::WM_MOUSEMOVE
        };
        let x = 100 + (i % 1700) as i32;
        let y = 120 + ((i / 1700) % 900) as i32;
        let t0 = ts();
        hook_body_mouse(msg, ffi::LLMHF_INJECTED, 0, x, y);
        let t1 = ts();
        while shared.seq.load(Ordering::Acquire) != (i as u64 + 1) {
            std::hint::spin_loop();
        }
        let t3 = ts();
        let tw = shared.t_wake.load(Ordering::Relaxed);
        let td = shared.t_done.load(Ordering::Relaxed);
        hook.push((t1 - t0) as f64);
        wake.push((tw.saturating_sub(t1)) as f64);
        proc.push((td.saturating_sub(tw)) as f64);
        tail.push((t3.saturating_sub(td)) as f64);
        total.push((t3 - t0) as f64);
        if gap_us > 0 {
            thread::sleep(std::time::Duration::from_micros(gap_us));
        }
    }
    shared.stop.store(true, Ordering::Release);
    q.close();
    let _ = worker.join();
    q.reset_open();
    q.clear_pending();
    println!("--- latency [{}] single-flight gap={}us n={} (ns)", label, gap_us, n);
    hook.print("hook body (decide+build+enqueue)", "ns");
    wake.print("wake (enqueue ret -> dequeue ret)", "ns");
    proc.print("worker process_item -> sink ret", "ns");
    tail.print("observation tail", "ns");
    total.print("TOTAL hook-entry -> sink-ret", "ns");
    (hook, wake, proc, tail, total)
}

// ---------------------------------------------------------------------------
// B. throughput
// ---------------------------------------------------------------------------

fn bench_worker_batch(n: usize) {
    // Worker-side capacity: process_item in a tight loop, no queue.
    let q = relay::queue();
    q.clear_pending();
    let mut st = relay::WorkerState::default();
    let mut sink = MemSink::new();
    let m = relay::Metrics::new();
    let gen0 = q.current_epoch();
    let mut item = relay::RelayItem::mouse_button(10, 10, vhid::BTN_LEFT, true);
    item.generation = gen0;
    // warmup
    for i in 0..1000 {
        item.down = i % 2 == 0;
        relay::process_item(q, &mut st, &mut sink, &item, &m);
    }
    let t0 = ts();
    for i in 0..n {
        item.down = i % 2 == 0;
        relay::process_item(q, &mut st, &mut sink, &item, &m);
    }
    let t1 = ts();
    let ns = to_ns(t1 - t0);
    println!(
        "--- worker process_item batch n={} total={:.3}ms per-item={:.1}ns rate={:.0} items/s",
        n,
        ns / 1e6,
        ns / n as f64,
        n as f64 / (ns / 1e9)
    );
}

fn bench_hook_enqueue_rate(n: usize) {
    // Producer-side capacity: hook body calls with the worker draining.
    let q = relay::queue();
    q.clear_pending();
    let shared = Arc::new(Shared {
        seq: AtomicU64::new(0),
        t_wake: AtomicU64::new(0),
        t_done: AtomicU64::new(0),
        stop: AtomicBool::new(false),
        processed: AtomicU64::new(0),
    });
    let worker = spawn_worker(q, shared.clone());
    // warmup
    for i in 0..1000 {
        hook_body_mouse(ffi::WM_MOUSEMOVE, ffi::LLMHF_INJECTED, 0, i as i32 % 1900, 500);
    }
    while shared.processed.load(Ordering::Relaxed) < 1 {
        std::hint::spin_loop();
    }
    let before = shared.processed.load(Ordering::Relaxed);
    let t0 = ts();
    for i in 0..n {
        hook_body_mouse(ffi::WM_MOUSEMOVE, ffi::LLMHF_INJECTED, 0, i as i32 % 1900, 500 + (i as i32 % 7));
    }
    let t1 = ts();
    let ns = to_ns(t1 - t0);
    // let the worker drain what's left (last coalesced move etc.)
    thread::sleep(std::time::Duration::from_millis(30));
    let processed = shared.processed.load(Ordering::Relaxed) - before;
    shared.stop.store(true, Ordering::Release);
    q.close();
    let _ = worker.join();
    q.reset_open();
    q.clear_pending();
    println!(
        "--- hook enqueue (moves, coalescing) n={} enqueue-wall={:.3}ms => {:.0} raw events/s ({:.1} ns/event), worker items processed={}",
        n,
        ns / 1e6,
        n as f64 / (ns / 1e9),
        ns / n as f64,
        processed
    );
}

fn bench_sustained_clicks(seconds: f64) {
    // Saturation: producer floods non-coalescing button items as fast as the
    // bounded queue accepts them. Reports delivered items/s + overflow resets.
    let q = relay::queue();
    q.clear_pending();
    let shared = Arc::new(Shared {
        seq: AtomicU64::new(0),
        t_wake: AtomicU64::new(0),
        t_done: AtomicU64::new(0),
        stop: AtomicBool::new(false),
        processed: AtomicU64::new(0),
    });
    let start = Instant::now();
    let worker = spawn_worker(q, shared.clone());
    let before_reset = q.overflow_reset_count();
    let mut sent: u64 = 0;
    let t0 = ts();
    let deadline_ns = seconds * 1e9;
    while to_ns(ts() - t0) < deadline_ns {
        let msg = if sent % 2 == 0 { ffi::WM_LBUTTONDOWN } else { ffi::WM_LBUTTONUP };
        hook_body_mouse(msg, ffi::LLMHF_INJECTED, 0, 300, 300);
        sent += 1;
    }
    let t1 = ts();
    let wall = to_ns(t1 - t0) / 1e9;
    thread::sleep(std::time::Duration::from_millis(30));
    let processed = shared.processed.load(Ordering::Relaxed);
    shared.stop.store(true, Ordering::Release);
    q.close();
    let _ = worker.join();
    q.reset_open();
    q.clear_pending();
    println!(
        "--- sustained click flood wall={:.3}s attempted={} ({:.0}/s) delivered={} ({:.0}/s) overflow_resets={}",
        wall,
        sent,
        sent as f64 / wall,
        processed,
        processed as f64 / wall,
        q.overflow_reset_count() - before_reset
    );
    let _ = start;
}

// ---------------------------------------------------------------------------
// C. micro: real Win32 / vhid / queue pieces in isolation
// ---------------------------------------------------------------------------

fn micro_bench(iters: usize) {
    // (1) monitor_bounds_at: MonitorFromPoint + GetMonitorInfoW (per mouse move
    //     in the production RealSink).
    let mut d = Dist::new();
    for i in 0..iters {
        let x = 100 + (i % 1700) as i32;
        let y = 100 + (i % 900) as i32;
        let t0 = ts();
        let b = relay::monitor_bounds_at(x, y);
        let t1 = ts();
        std::hint::black_box(b);
        d.push(to_ns(t1 - t0));
    }
    d.print("monitor_bounds_at (2 win32 calls)", "ns");

    // (2) GetCursorPos
    let mut d = Dist::new();
    for _ in 0..iters {
        let t0 = ts();
        let mut pt = ffi::POINT::default();
        let ok = unsafe { ffi::GetCursorPos(&mut pt) };
        let t1 = ts();
        std::hint::black_box((ok, pt.x, pt.y));
        d.push(to_ns(t1 - t0));
    }
    d.print("GetCursorPos", "ns");

    // (3) GetCursorPos + SetCursorPos(just-read position): harmless, the cursor
    //     never moves away from where the user has it.
    let mut d = Dist::new();
    for _ in 0..iters {
        let t0 = ts();
        let mut pt = ffi::POINT::default();
        unsafe { ffi::GetCursorPos(&mut pt) };
        let ok = unsafe { ffi::SetCursorPos(pt.x, pt.y) };
        let t1 = ts();
        std::hint::black_box(ok);
        d.push(to_ns(t1 - t0));
    }
    d.print("GetCursorPos+SetCursorPos(same)", "ns");

    // (4) vhid::send_pointing through the real manager mutex to the mock backend
    vhid::tick();
    let mut waited = 0;
    while !vhid::cached_ready() && waited < 1000 {
        thread::sleep(std::time::Duration::from_millis(5));
        vhid::tick();
        waited += 1;
    }
    let p = vhid::PointingInput { buttons: 0, x: 1, y: 0, vertical_wheel: 0, horizontal_wheel: 0 };
    let mut d = Dist::new();
    for _ in 0..iters {
        let t0 = ts();
        let ok = vhid::send_pointing(&p);
        let t1 = ts();
        std::hint::black_box(ok);
        d.push(to_ns(t1 - t0));
    }
    d.print("vhid::send_pointing (mock backend)", "ns");

    // (5) RelayQueue::enqueue with no waiting consumer (lock + push + notify)
    let q = relay::RelayQueue::new(relay::DEFAULT_QUEUE_CAPACITY).unwrap();
    let gen = q.current_epoch();
    let mut item = relay::RelayItem::mouse_button(1, 1, vhid::BTN_LEFT, true);
    item.generation = gen;
    let mut d = Dist::new();
    for i in 0..iters {
        item.down = i % 2 == 0;
        let t0 = ts();
        q.enqueue(item);
        let t1 = ts();
        d.push(to_ns(t1 - t0));
    }
    d.print("RelayQueue::enqueue (no waiter)", "ns");

    // (6) same but with an empty queue each time + a live waiter is covered by
    //     the latency section; here: try_dequeue on an empty queue (timeout 0)
    let q2 = relay::RelayQueue::new(relay::DEFAULT_QUEUE_CAPACITY).unwrap();
    let mut d = Dist::new();
    for _ in 0..iters {
        let t0 = ts();
        let it = q2.try_dequeue(0);
        let t1 = ts();
        std::hint::black_box(it);
        d.push(to_ns(t1 - t0));
    }
    d.print("RelayQueue::try_dequeue empty(0ms)", "ns");
}

// ---------------------------------------------------------------------------
// D. gate: switch-flag -> swallow_enabled(), through the real relay threads
// ---------------------------------------------------------------------------

fn set_bridge_flags(flags: u32) {
    // Mirrors wb_set_flags: store the bitmask under the shared bridge mutex, then
    // apply it to the relay gate (R11: wb_set_flags calls relay::update_swallow()).
    if let Ok(mut g) = state::bridge().0.lock() {
        g.flags = flags;
    }
    relay::update_swallow();
}

fn bench_gate(trials: usize) {
    // Production relay: real worker + real 50 ms poll thread. No queue items are
    // ever produced, so the production RealSink never runs (no cursor motion).
    use std::sync::atomic::AtomicU32;
    if !relay::start() {
        println!("--- gate: relay::start failed");
        return;
    }
    // wait until the poll thread selected the mock backend (cached_ready)
    let t = Instant::now();
    while !vhid::cached_ready() && t.elapsed().as_millis() < 3000 {
        thread::sleep(std::time::Duration::from_millis(2));
    }
    if !vhid::cached_ready() {
        println!("--- gate: vhid mock backend not ready; aborting gate bench");
        let _ = relay::stop();
        return;
    }
    println!("--- gate: relay running; vhid backend=mock ready; switch flag -> swallow_enabled() latency (us)");

    // On baseline the flag is only noticed by the 50 ms poll thread. After the
    // optimization the same production hook is invoked through the same path
    // as wb_set_flags (set_bridge_flags below calls the production refresh).
    let mut d = Dist::new();
    // clear first: wait for swallow to go false (baseline <= 50ms)
    set_bridge_flags(0);
    let tclear = Instant::now();
    while relay::swallow_enabled() && tclear.elapsed().as_millis() < 1000 {
        thread::sleep(std::time::Duration::from_micros(200));
    }
    let mut rng: u32 = 0x1234_5678;
    for i in 0..trials {
        // random phase 0..50ms relative to the poll thread's 50 ms sleep
        rng = rng.wrapping_mul(1664525).wrapping_add(1013904223);
        let wait_us = (rng >> 8) % 50000;
        thread::sleep(std::time::Duration::from_micros(wait_us as u64));
        let t0 = ts();
        set_bridge_flags(state::FLAG_VHID_SWALLOW);
        while !relay::swallow_enabled() {
            std::hint::spin_loop();
        }
        let t1 = ts();
        d.push(to_ns(t1 - t0) / 1000.0);
        // clear again (wait until poll thread observes OFF)
        set_bridge_flags(0);
        let t2 = Instant::now();
        while relay::swallow_enabled() && t2.elapsed().as_millis() < 1000 {
            thread::sleep(std::time::Duration::from_micros(200));
        }
        if i == 0 {
            println!("   (first trial warm-up included)");
        }
    }
    d.print("flag ON -> swallow_enabled()", "us");
    let _ = relay::stop();
}

// ---------------------------------------------------------------------------
// E. watchdog timing through the real relay threads (keyboard only; the mock
//    backend emits nothing, no cursor call is involved for keyboard items)
// ---------------------------------------------------------------------------

fn bench_watchdog() {
    if !relay::start() {
        println!("--- watchdog: relay::start failed");
        return;
    }
    let t = Instant::now();
    while !vhid::cached_ready() && t.elapsed().as_millis() < 3000 {
        thread::sleep(std::time::Duration::from_millis(2));
    }
    thread::sleep(std::time::Duration::from_millis(100));
    let t0 = Instant::now();
    relay::enqueue_from_hook(relay::RelayItem::key(0x41, false, true)); // 'A' down, never released
    while !relay::virtual_held() && t0.elapsed().as_millis() < 500 {
        std::hint::spin_loop();
    }
    let held_ms = t0.elapsed().as_secs_f64() * 1000.0;
    // wait for the watchdog (3000 ms keyboard default) to auto-release
    while relay::virtual_held() && t0.elapsed().as_millis() < 8000 {
        thread::sleep(std::time::Duration::from_millis(1));
    }
    let fired_ms = t0.elapsed().as_secs_f64() * 1000.0;
    println!(
        "--- watchdog: key A held={:.1} ms; auto-released at {:.1} ms after enqueue (kbd timeout 3000 ms); held_now={} counters={:?}",
        held_ms,
        fired_ms,
        relay::virtual_held(),
        relay::counters().vhid_relay
    );
    let _ = relay::stop();
}

// ---------------------------------------------------------------------------

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let has = |s: &str| args.iter().any(|a| a == s);
    println!("qpc freq={:.1} MHz  ns/tick={:.4}  mock_ready_arg={}", qpf() / 1e6, ns_per_tick(), has("--mock-ready"));
    if has("--no-pin") == false {
        // Mirror the hook thread's priority for the producer side.
        unsafe { ffi::SetThreadPriority(ffi::GetCurrentThread(), ffi::THREAD_PRIORITY_HIGHEST) };
    }
    let nspt_parent = calibrate_tsc();
    TSC_NS.store(nspt_parent.to_bits(), Ordering::Relaxed);
    println!("tsc calibration: {:.4} ns per tsc tick ({:.2} GHz TSC); QPC quantum = {:.0} ns", nspt_parent, 1.0 / nspt_parent, ns_per_tick());
    let all = !(has("latency") || has("throughput") || has("micro") || has("gate") || has("watchdog"));
    if all || has("latency") {
        bench_latency("moves", false, 0, 20_000);
        bench_latency("moves", false, 200, 5_000);
        bench_latency("clicks", true, 0, 20_000);
        bench_latency("clicks", true, 200, 5_000);
    }
    if all || has("throughput") {
        bench_worker_batch(200_000);
        bench_hook_enqueue_rate(200_000);
        bench_sustained_clicks(1.0);
    }
    if all || has("micro") {
        micro_bench(20_000);
    }
    if all || has("gate") {
        bench_gate(30);
    }
    if has("watchdog") {
        bench_watchdog();
    }
}
