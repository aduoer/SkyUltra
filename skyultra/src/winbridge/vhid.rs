//! Virtual HID backends for the relay (WP-D).
//!
//! Two real kernel backends are supported, selected in this order:
//!   1. Native VHF driver (`\\.\SkyUltraVhid`, IOCTL status/submit/reset)
//!   2. Signed Interception driver (`interception.dll`, v1.0.1)
//! plus a `mock` backend used only when the process is started with
//! `--mock-ready` (offline acceptance / dev runs, no real input is emitted).
//!
//! Also hosts the pure HID wire types, the keymap port from `src/keymap.rt`
//! and the input-filter mirror from `src/input_filter.rt`.
#![allow(dead_code)]

use crate::ffi;
use crate::log;
use std::ffi::c_void;
use std::path::Path;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

// ---------------------------------------------------------------------------
// Contract constants (must match `src/driver_pkg.rt` / ABI docs)
// ---------------------------------------------------------------------------

pub const INTERCEPTION_VERSION: &str = "v1.0.1";

pub const MAX_KEYS: usize = 32;
pub const MAX_KEYBOARD: i32 = 10;
pub const MAX_MOUSE: i32 = 10;
pub const MAX_DEVICE: i32 = MAX_KEYBOARD + MAX_MOUSE;

/// Pointer/mouse button masks in the wire format (`HidProtocol`).
pub const BTN_LEFT: u32 = 0x01;
pub const BTN_RIGHT: u32 = 0x02;
pub const BTN_MIDDLE: u32 = 0x04;

/// Modifier masks (`HidProtocol`).
pub const MOD_LCTRL: u8 = 0x01;
pub const MOD_LSHIFT: u8 = 0x02;
pub const MOD_LALT: u8 = 0x04;
pub const MOD_LGUI: u8 = 0x08;
pub const MOD_RCTRL: u8 = 0x10;
pub const MOD_RSHIFT: u8 = 0x20;
pub const MOD_RALT: u8 = 0x40;
pub const MOD_RGUI: u8 = 0x80;

/// Backend names written to the probe JSON `backend` field.
pub const BACKEND_NATIVE_VHF: &str = "native-vhf";
pub const BACKEND_INTERCEPTION: &str = "interception";
pub const BACKEND_MOCK: &str = "mock";
pub const BACKEND_NONE: &str = "none";

pub const VHF_DEVICE_PATH: &str = r"\\.\SkyUltraVhid";
const SELECT_RETRY_MS: u64 = 2000;
const CACHED_PROBE_MS: u64 = 500;

// ---------------------------------------------------------------------------
// HID wire types
// ---------------------------------------------------------------------------

/// Pointing report: Buttons u32 LE @0, X/Y/VerticalWheel/HorizontalWheel i8.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PointingInput {
    pub buttons: u32,
    pub x: i8,
    pub y: i8,
    pub vertical_wheel: i8,
    pub horizontal_wheel: i8,
}

impl PointingInput {
    pub const WIRE_SIZE: usize = 8;

    pub fn to_wire(&self) -> [u8; Self::WIRE_SIZE] {
        let b = self.buttons.to_le_bytes();
        [b[0], b[1], b[2], b[3], self.x as u8, self.y as u8, self.vertical_wheel as u8, self.horizontal_wheel as u8]
    }
}

/// Keyboard report: ReportId u8 (0 is written as 1), Modifiers u8,
/// Reserved u8, Keys [u16; 32] LE at offset 3 + 2*i (0 = unused).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KeyboardInput {
    pub report_id: u8,
    pub modifiers: u8,
    pub keys: [u16; MAX_KEYS],
}

impl Default for KeyboardInput {
    fn default() -> Self {
        KeyboardInput { report_id: 0, modifiers: 0, keys: [0u16; MAX_KEYS] }
    }
}

impl KeyboardInput {
    pub const WIRE_SIZE: usize = 3 + MAX_KEYS * 2; // 67

    pub fn to_wire(&self) -> [u8; Self::WIRE_SIZE] {
        let mut b = [0u8; Self::WIRE_SIZE];
        b[0] = if self.report_id == 0 { 1 } else { self.report_id };
        b[1] = self.modifiers;
        b[2] = 0;
        for (i, k) in self.keys.iter().enumerate() {
            let le = k.to_le_bytes();
            b[3 + 2 * i] = le[0];
            b[4 + 2 * i] = le[1];
        }
        b
    }

    /// True when any modifier bit or key usage is set.
    pub fn any_key(&self) -> bool {
        self.modifiers != 0 || self.keys.iter().any(|&k| k != 0)
    }

    /// Build a report from a modifier mask and the list of pressed usages.
    pub fn from_pressed(modifiers: u8, pressed: &[u16]) -> Self {
        let mut keys = [0u16; MAX_KEYS];
        for (i, &k) in pressed.iter().filter(|&&k| k != 0).take(MAX_KEYS).enumerate() {
            keys[i] = k;
        }
        KeyboardInput { report_id: 1, modifiers, keys }
    }
}

/// Usages currently set in a `keys[32]` array: non-zero, de-duplicated, order kept.
pub fn collect_keys(keys: &[u16; MAX_KEYS]) -> Vec<u16> {
    let mut out: Vec<u16> = Vec::with_capacity(MAX_KEYS);
    for &k in keys.iter() {
        if k != 0 && !out.contains(&k) {
            out.push(k);
        }
    }
    out
}

// ---------------------------------------------------------------------------
// Keymap port (src/keymap.rt)
// ---------------------------------------------------------------------------

pub fn vk_to_hid_usage(vk: u32, extended: bool) -> u16 {
    match vk {
        0x41..=0x5A => (vk - 0x41) as u16 + 0x04, // A-Z
        0x31..=0x39 => (vk - 0x31) as u16 + 0x1E, // 1-9
        0x30 => 0x27,
        0x70..=0x7B => (vk - 0x70) as u16 + 0x3A, // F1-F12
        0x7C..=0x87 => (vk - 0x7C) as u16 + 0x68, // F13-F24
        0x61..=0x69 => (vk - 0x61) as u16 + 0x59, // numpad 1-9
        0x0D => if extended { 0x58 } else { 0x28 },
        0x1B => 0x29,
        0x08 => 0x2A,
        0x09 => 0x2B,
        0x20 => 0x2C,
        0xBD => 0x2D,
        0xBB => 0x2E,
        0xDB => 0x2F,
        0xDD => 0x30,
        0xDC => 0x31,
        0xBA => 0x33,
        0xDE => 0x34,
        0xC0 => 0x35,
        0xBC => 0x36,
        0xBE => 0x37,
        0xBF => 0x38,
        0x14 => 0x39,
        0x2C => 0x46,
        0x91 => 0x47,
        0x13 => 0x48,
        0x2D => 0x49,
        0x24 => 0x4A,
        0x21 => 0x4B,
        0x2E => 0x4C,
        0x23 => 0x4D,
        0x22 => 0x4E,
        0x27 => 0x4F,
        0x25 => 0x50,
        0x28 => 0x51,
        0x26 => 0x52,
        0x90 => 0x53,
        0x6F => 0x54,
        0x6A => 0x55,
        0x6D => 0x56,
        0x6B => 0x57,
        0x60 => 0x62,
        0x6E => 0x63,
        0xA2 => 0xE0,
        0x11 => if extended { 0xE4 } else { 0xE0 },
        0xA0 => 0xE1,
        0x10 => if extended { 0xE5 } else { 0xE1 },
        0xA4 => 0xE2,
        0x12 => if extended { 0xE6 } else { 0xE2 },
        0x5B => 0xE3,
        0xA3 => 0xE4,
        0xA1 => 0xE5,
        0xA5 => 0xE6,
        0x5C => 0xE7,
        _ => 0,
    }
}

pub fn vk_to_modifier_bit(vk: u32) -> u8 {
    match vk {
        0xA2 | 0x11 => MOD_LCTRL,
        0xA0 | 0x10 => MOD_LSHIFT,
        0xA4 | 0x12 => MOD_LALT,
        0x5B => MOD_LGUI,
        0xA3 => MOD_RCTRL,
        0xA1 => MOD_RSHIFT,
        0xA5 => MOD_RALT,
        0x5C => MOD_RGUI,
        _ => 0,
    }
}

const LETTER_SCAN_CODES: [u16; 26] = [
    0x1E, 0x30, 0x2E, 0x20, 0x12, 0x21, 0x22, 0x23, 0x17, 0x24, 0x25, 0x26, 0x32, 0x31, 0x18,
    0x19, 0x10, 0x13, 0x1F, 0x14, 0x16, 0x2F, 0x11, 0x2D, 0x15, 0x2C,
];
const FKEY_SCAN_CODES: [u16; 12] =
    [0x3B, 0x3C, 0x3D, 0x3E, 0x3F, 0x40, 0x41, 0x42, 0x43, 0x44, 0x57, 0x58];

/// HID usage -> (PS/2 set-1 scan code, extended). `(0, false)` = no mapping.
pub fn hid_to_scan_code(usage: u16) -> (u16, bool) {
    match usage {
        0x04..=0x1D => (LETTER_SCAN_CODES[(usage - 0x04) as usize], false),
        0x1E..=0x27 => (usage - 0x1E + 0x02, false),
        0x3A..=0x45 => (FKEY_SCAN_CODES[(usage - 0x3A) as usize], false),
        0x28 => (0x1C, false),
        0x29 => (0x01, false),
        0x2A => (0x0E, false),
        0x2B => (0x0F, false),
        0x2C => (0x39, false),
        0x2D => (0x0C, false),
        0x2E => (0x0D, false),
        0x2F => (0x1A, false),
        0x30 => (0x1B, false),
        0x31 => (0x2B, false),
        0x33 => (0x27, false),
        0x34 => (0x28, false),
        0x35 => (0x29, false),
        0x36 => (0x33, false),
        0x37 => (0x34, false),
        0x38 => (0x35, false),
        0x39 => (0x3A, false),
        0x49 => (0x52, true),
        0x4A => (0x47, true),
        0x4B => (0x49, true),
        0x4C => (0x53, true),
        0x4D => (0x4F, true),
        0x4E => (0x51, true),
        0x4F => (0x4D, true),
        0x50 => (0x4B, true),
        0x51 => (0x50, true),
        0x52 => (0x48, true),
        0x53 => (0x45, false),
        0x54 => (0x35, true),
        0x55 => (0x37, false),
        0x56 => (0x4A, false),
        0x57 => (0x4E, false),
        0x58 => (0x1C, true),
        0x59 => (0x4F, false),
        0x5A => (0x50, false),
        0x5B => (0x51, false),
        0x5C => (0x4B, false),
        0x5D => (0x4C, false),
        0x5E => (0x4D, false),
        0x5F => (0x47, false),
        0x60 => (0x48, false),
        0x61 => (0x49, false),
        0x62 => (0x52, false),
        0x63 => (0x53, false),
        0xE0 => (0x1D, false),
        0xE1 => (0x2A, false),
        0xE2 => (0x38, false),
        0xE3 => (0x5B, true),
        0xE4 => (0x1D, true),
        0xE5 => (0x36, false),
        0xE6 => (0x38, true),
        0xE7 => (0x5C, true),
        _ => (0, false),
    }
}

// ---------------------------------------------------------------------------
// Input filter mirror (src/input_filter.rt; wb_config_filters is not in the ABI)
// ---------------------------------------------------------------------------

pub fn is_passthrough_vk(vk: u32) -> bool {
    vk == 0x5F || vk == 0xAD || vk == 0xAE || vk == 0xAF || (0xB0..=0xB7).contains(&vk) || vk == 0xE7
}

const IME_PROCESS_NAMES: [&str; 10] = [
    "chsime.exe", "chtiming.exe", "chtime.exe", "imjpuex.exe", "imkrtip.exe",
    "textinputhost.exe", "ctfmon.exe", "tabtip.exe", "chsime.exe", "chtime.exe",
];

pub fn is_input_method_process_path(path: &str) -> bool {
    let lower = path.to_ascii_lowercase().replace('/', "\\");
    if lower.contains("\\..\\") || lower.ends_with("\\..") {
        return false;
    }
    const DIRS: [&str; 4] = [
        "\\windows\\system32\\", "\\windows\\syswow64\\", "\\windows\\systemapps\\",
        "\\windows\\immersivecontrolpanel\\",
    ];
    if !DIRS.iter().any(|d| lower.contains(d)) {
        return false;
    }
    let name = lower.rsplit('\\').next().unwrap_or("");
    IME_PROCESS_NAMES.contains(&name)
}

// ---------------------------------------------------------------------------
// Probe info + JSON
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProbeInfo {
    pub backend: &'static str,
    pub installed: bool,
    pub active: bool,
    pub connected: bool,
    pub kbd_ready: bool,
    pub pointing_ready: bool,
    pub version_mismatch: bool,
    pub version: String,
    pub detail: String,
}

impl ProbeInfo {
    pub fn none(detail: &str) -> Self {
        ProbeInfo {
            backend: BACKEND_NONE,
            installed: false,
            active: false,
            connected: false,
            kbd_ready: false,
            pointing_ready: false,
            version_mismatch: false,
            version: INTERCEPTION_VERSION.to_string(),
            detail: detail.to_string(),
        }
    }

    /// Rust-side readiness (Rattle additionally ANDs `bridgeOnline && !forceLocked`).
    pub fn ready(&self) -> bool {
        self.installed && self.active && self.connected && self.kbd_ready && self.pointing_ready
            && !self.version_mismatch
    }

    pub fn to_json(&self) -> String {
        format!(
            "{{\"installed\":{},\"active\":{},\"version\":\"{}\",\"connected\":{},\"kbdReady\":{},\"pointingReady\":{},\"backend\":\"{}\",\"versionMismatch\":{},\"detail\":\"{}\"}}",
            self.installed, self.active, json_escape(&self.version), self.connected, self.kbd_ready,
            self.pointing_ready, json_escape(self.backend), self.version_mismatch,
            json_escape(&self.detail)
        )
    }
}

fn json_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 8);
    for ch in s.chars().take(256) {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out
}

// ---------------------------------------------------------------------------
// Mock backend (`--mock-ready`)
// ---------------------------------------------------------------------------

pub fn mock_ready_enabled() -> bool {
    static MOCK: OnceLock<bool> = OnceLock::new();
    *MOCK.get_or_init(|| std::env::args().any(|a| a == "--mock-ready"))
}

#[derive(Default)]
pub struct MockBackend {
    pub sends: u64,
}

impl MockBackend {
    fn probe(&self) -> ProbeInfo {
        ProbeInfo {
            backend: BACKEND_MOCK,
            installed: true,
            active: true,
            connected: true,
            kbd_ready: true,
            pointing_ready: true,
            version_mismatch: false,
            version: INTERCEPTION_VERSION.to_string(),
            detail: "mock backend (--mock-ready); no real input is emitted".to_string(),
        }
    }
}

// ---------------------------------------------------------------------------
// Native VHF backend (\\.\SkyUltraVhid)
// ---------------------------------------------------------------------------

pub struct NativeVhf {
    handle: ffi::HANDLE,
}

impl NativeVhf {
    fn open() -> Option<Self> {
        let path = ffi::wide(VHF_DEVICE_PATH);
        let h = unsafe {
            ffi::CreateFileW(
                path.as_ptr(),
                ffi::GENERIC_READ | ffi::GENERIC_WRITE,
                0,
                std::ptr::null_mut(),
                ffi::OPEN_EXISTING,
                ffi::FILE_ATTRIBUTE_NORMAL,
                0,
            )
        };
        if h == ffi::INVALID_HANDLE_VALUE || h == 0 {
            None
        } else {
            Some(NativeVhf { handle: h })
        }
    }

    fn probe(&self) -> ProbeInfo {
        let mut buf = [0u8; 8];
        let mut returned: ffi::DWORD = 0;
        let ok = unsafe {
            ffi::DeviceIoControl(
                self.handle,
                ffi::IOCTL_SKYULTRA_VHID_STATUS,
                std::ptr::null(),
                0,
                buf.as_mut_ptr() as *mut c_void,
                buf.len() as ffi::DWORD,
                &mut returned,
                std::ptr::null_mut(),
            )
        };
        let (connected, activated, kbd, pointing, detail) = if ok == 0 || returned < 4 {
            (false, false, false, false, "IOCTL_SKYULTRA_VHID_STATUS failed")
        } else {
            (buf[1] != 0, buf[0] != 0, buf[2] != 0, buf[3] != 0, "native VHF device opened")
        };
        ProbeInfo {
            backend: BACKEND_NATIVE_VHF,
            installed: true,
            active: activated,
            connected,
            kbd_ready: kbd,
            pointing_ready: pointing,
            version_mismatch: false,
            version: INTERCEPTION_VERSION.to_string(),
            detail: detail.to_string(),
        }
    }

    fn ioctl(&self, code: ffi::DWORD, data: &[u8]) -> bool {
        let mut returned: ffi::DWORD = 0;
        let input = if data.is_empty() { std::ptr::null() } else { data.as_ptr() as *const c_void };
        let ok = unsafe {
            ffi::DeviceIoControl(
                self.handle, code, input, data.len() as ffi::DWORD,
                std::ptr::null_mut(), 0, &mut returned, std::ptr::null_mut(),
            )
        };
        ok != 0
    }

    fn send_pointing(&self, input: &PointingInput) -> bool {
        self.ioctl(ffi::IOCTL_SKYULTRA_VHID_SUBMIT_POINTING, &input.to_wire())
    }

    fn send_keyboard(&self, input: &KeyboardInput) -> bool {
        self.ioctl(ffi::IOCTL_SKYULTRA_VHID_SUBMIT_KEYBOARD, &input.to_wire())
    }

    fn reset(&self) -> bool {
        self.ioctl(ffi::IOCTL_SKYULTRA_VHID_RESET, &[])
    }

    fn dispose(&mut self) {
        let _ = self.reset();
        unsafe { ffi::CloseHandle(self.handle) };
        self.handle = ffi::INVALID_HANDLE_VALUE;
    }
}

// ---------------------------------------------------------------------------
// Interception backend (interception.dll, v1.0.1)
// ---------------------------------------------------------------------------

#[repr(C)]
struct InterceptionKeyStroke {
    code: u16,
    state: u16,
    information: u32,
}

#[repr(C)]
struct InterceptionMouseStroke {
    state: u16,
    flags: u16,
    rolling: i16,
    x: i32,
    y: i32,
    information: u32,
}

const KEY_DOWN: u16 = 0x00;
const KEY_UP: u16 = 0x01;
const KEY_E0: u16 = 0x02;

/// O-9 self-relay tag. Written to every Interception stroke's `information`
/// field (mouse + keyboard, including reset strokes), which the Interception
/// driver copies into the input's ExtraInformation and the LL hook reports as
/// `MSLLHOOKSTRUCT.dwExtraInfo` / `KBDLLHOOKSTRUCT.dwExtraInfo` (verified on
/// v1.0.1: flags=NONE, extra=0x52594b53). `hooks.rs` uses it to tell this
/// process's own relayed hardware-level events apart from real physical input —
/// the Windows stand-in for the macOS tap's learned VHID device-ID check
/// (`sd_event_tap.m`: `isVHIDOrigin` never triggers ResetAll). ASCII "SKYR".
pub const RELAY_EXTRA_INFO: u32 = 0x5259_4B53;

const MOUSE_LEFT_DOWN: u16 = 0x001;
const MOUSE_LEFT_UP: u16 = 0x002;
const MOUSE_RIGHT_DOWN: u16 = 0x004;
const MOUSE_RIGHT_UP: u16 = 0x008;
const MOUSE_MIDDLE_DOWN: u16 = 0x010;
const MOUSE_MIDDLE_UP: u16 = 0x020;
const MOUSE_WHEEL: u16 = 0x400;
const MOUSE_HWHEEL: u16 = 0x800;

const BUTTON_STATE_BITS: [(u32, u16, u16); 3] = [
    (BTN_LEFT, MOUSE_LEFT_DOWN, MOUSE_LEFT_UP),
    (BTN_RIGHT, MOUSE_RIGHT_DOWN, MOUSE_RIGHT_UP),
    (BTN_MIDDLE, MOUSE_MIDDLE_DOWN, MOUSE_MIDDLE_UP),
];

type FnCreateContext = unsafe extern "C" fn() -> *mut c_void;
type FnDestroyContext = unsafe extern "C" fn(ctx: *mut c_void);
type FnIsKeyboard = unsafe extern "C" fn(device: i32) -> i32;
type FnIsMouse = unsafe extern "C" fn(device: i32) -> i32;
type FnSend = unsafe extern "C" fn(ctx: *mut c_void, device: i32, stroke: *const c_void, nstroke: u32) -> i32;
type FnGetHardwareId = unsafe extern "C" fn(ctx: *mut c_void, device: i32, buf: *mut c_void, size: u32) -> u32;

struct InterceptionNative {
    lib: ffi::HINSTANCE,
    loaded_path: String,
    create_context: FnCreateContext,
    destroy_context: FnDestroyContext,
    is_keyboard: FnIsKeyboard,
    is_mouse: FnIsMouse,
    send: FnSend,
    get_hardware_id: FnGetHardwareId,
}

fn module_dir() -> Option<String> {
    let mut buf = vec![0u16; 1024];
    let n = unsafe { ffi::GetModuleFileNameW(0, buf.as_mut_ptr(), buf.len() as ffi::DWORD) };
    if n == 0 || n as usize >= buf.len() {
        return None;
    }
    let s = String::from_utf16_lossy(&buf[..n as usize]);
    Path::new(&s).parent().map(|p| p.to_string_lossy().into_owned())
}

fn load_proc(h: ffi::HINSTANCE, name: &str) -> *const c_void {
    unsafe { ffi::GetProcAddress(h, format!("{}\0", name).as_ptr()) }
}

fn bind_exports(h: ffi::HINSTANCE, loaded_path: &str) -> Option<InterceptionNative> {
    let f_create = load_proc(h, "interception_create_context");
    let f_destroy = load_proc(h, "interception_destroy_context");
    let f_is_kbd = load_proc(h, "interception_is_keyboard");
    let f_is_mouse = load_proc(h, "interception_is_mouse");
    let f_send = load_proc(h, "interception_send");
    let f_hwid = load_proc(h, "interception_get_hardware_id");
    if f_create.is_null() || f_destroy.is_null() || f_is_kbd.is_null() || f_is_mouse.is_null()
        || f_send.is_null() || f_hwid.is_null()
    {
        return None;
    }
    unsafe {
        Some(InterceptionNative {
            lib: h,
            loaded_path: loaded_path.to_string(),
            create_context: std::mem::transmute::<*const c_void, FnCreateContext>(f_create),
            destroy_context: std::mem::transmute::<*const c_void, FnDestroyContext>(f_destroy),
            is_keyboard: std::mem::transmute::<*const c_void, FnIsKeyboard>(f_is_kbd),
            is_mouse: std::mem::transmute::<*const c_void, FnIsMouse>(f_is_mouse),
            send: std::mem::transmute::<*const c_void, FnSend>(f_send),
            get_hardware_id: std::mem::transmute::<*const c_void, FnGetHardwareId>(f_hwid),
        })
    }
}

impl InterceptionNative {
    fn candidates(explicit: Option<&str>) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        if let Some(p) = explicit {
            out.push(p.to_string());
        }
        if let Some(base) = module_dir() {
            out.push(format!("{}\\interception.dll", base));
            out.push(format!("{}\\driver\\interception.dll", base));
        }
        if let Ok(pf) = std::env::var("ProgramFiles") {
            if !pf.is_empty() {
                out.push(format!("{}\\SkyUltra\\driver\\interception.dll", pf));
            }
        }
        if let Ok(sr) = std::env::var("SystemRoot") {
            if !sr.is_empty() {
                out.push(format!("{}\\System32\\interception.dll", sr));
            }
        }
        out.push("interception.dll".to_string());
        out
    }

    fn try_load(explicit: Option<&str>) -> Option<InterceptionNative> {
        for cand in Self::candidates(explicit) {
            if Path::new(&cand).is_absolute() && !Path::new(&cand).exists() {
                continue;
            }
            let w = ffi::wide(&cand);
            let h = unsafe { ffi::LoadLibraryW(w.as_ptr()) };
            if h == 0 {
                continue;
            }
            if let Some(n) = bind_exports(h, &cand) {
                return Some(n);
            }
            unsafe { ffi::FreeLibrary(h) };
        }
        None
    }

    fn hardware_id(&self, ctx: usize, device: i32) -> String {
        let mut buf = [0u16; 256];
        let written = unsafe {
            (self.get_hardware_id)(
                ctx as *mut c_void, device, buf.as_mut_ptr() as *mut c_void,
                (buf.len() * 2) as u32,
            )
        };
        let chars = (written as usize).min(buf.len() * 2) / 2;
        if chars == 0 {
            return String::new();
        }
        let end = buf[..chars].iter().position(|&c| c == 0).unwrap_or(chars);
        String::from_utf16_lossy(&buf[..end])
    }

    fn release(self) {
        unsafe { ffi::FreeLibrary(self.lib) };
    }
}

pub struct InterceptionFail {
    pub installed: bool,
    pub detail: String,
}

pub struct InterceptionBackend {
    native: InterceptionNative,
    ctx: usize, // 0 = no context
    kbd_device: i32,
    mouse_device: i32,
    last_buttons: u32,
    last_modifiers: u8,
    pressed_keys: Vec<u16>,
}

impl InterceptionBackend {
    fn initialize() -> Result<Self, InterceptionFail> {
        let native = match InterceptionNative::try_load(None) {
            Some(n) => n,
            None => {
                return Err(InterceptionFail { installed: false, detail: "interception.dll not found".to_string() })
            }
        };
        let ctx = unsafe { (native.create_context)() };
        if ctx.is_null() {
            native.release();
            return Err(InterceptionFail {
                installed: true,
                detail: "Interception kernel driver not active (install signed driver and reboot)".to_string(),
            });
        }
        let ctx_addr = ctx as usize;
        let mut kbd = 0;
        let mut mouse = 0;
        for d in 1..=MAX_DEVICE {
            if kbd == 0 && unsafe { (native.is_keyboard)(d) } != 0
                && !native.hardware_id(ctx_addr, d).is_empty()
            {
                kbd = d;
            }
            if mouse == 0 && unsafe { (native.is_mouse)(d) } != 0
                && !native.hardware_id(ctx_addr, d).is_empty()
            {
                mouse = d;
            }
            if kbd != 0 && mouse != 0 {
                break;
            }
        }
        if kbd == 0 {
            kbd = 1;
        }
        if mouse == 0 {
            mouse = MAX_KEYBOARD + 1;
        }
        Ok(InterceptionBackend {
            native,
            ctx: ctx_addr,
            kbd_device: kbd,
            mouse_device: mouse,
            last_buttons: 0,
            last_modifiers: 0,
            pressed_keys: Vec::new(),
        })
    }

    fn probe(&self) -> ProbeInfo {
        if self.ctx == 0 {
            return ProbeInfo {
                backend: BACKEND_INTERCEPTION,
                installed: true,
                active: false,
                connected: false,
                kbd_ready: false,
                pointing_ready: false,
                version_mismatch: false,
                version: INTERCEPTION_VERSION.to_string(),
                detail: format!("Interception loaded ({}), driver not active", self.native.loaded_path),
            };
        }
        let kbd_ready = self.kbd_device > 0 && unsafe { (self.native.is_keyboard)(self.kbd_device) } != 0;
        let pointing_ready = self.mouse_device > 0 && unsafe { (self.native.is_mouse)(self.mouse_device) } != 0;
        ProbeInfo {
            backend: BACKEND_INTERCEPTION,
            installed: true,
            active: true,
            connected: true,
            kbd_ready,
            pointing_ready,
            version_mismatch: false,
            version: INTERCEPTION_VERSION.to_string(),
            detail: format!("Interception loaded ({}), kbd={}, mouse={}", self.native.loaded_path, self.kbd_device, self.mouse_device),
        }
    }

    fn send_stroke(&self, device: i32, stroke: *const c_void) -> bool {
        if self.ctx == 0 || device <= 0 {
            return false;
        }
        unsafe { (self.native.send)(self.ctx as *mut c_void, device, stroke, 1) > 0 }
    }

    fn send_mouse(&self, stroke: &InterceptionMouseStroke) -> bool {
        self.send_stroke(self.mouse_device, stroke as *const _ as *const c_void)
    }

    fn send_hid_key(&self, usage: u16, down: bool) -> bool {
        let (code, ext) = hid_to_scan_code(usage);
        if code == 0 {
            return true; // no mapping: no-op
        }
        let mut state = if down { KEY_DOWN } else { KEY_UP };
        if ext {
            state |= KEY_E0;
        }
        let stroke = InterceptionKeyStroke { code, state, information: RELAY_EXTRA_INFO };
        self.send_stroke(self.kbd_device, &stroke as *const _ as *const c_void)
    }

    fn send_pointing(&mut self, input: &PointingInput) -> bool {
        if self.ctx == 0 {
            return false;
        }
        let changed = input.buttons ^ self.last_buttons;
        let mut btn_state: u16 = 0;
        for &(mask, down_bit, up_bit) in BUTTON_STATE_BITS.iter() {
            if changed & mask != 0 {
                btn_state |= if input.buttons & mask != 0 { down_bit } else { up_bit };
            }
        }
        let mut ok = true;
        if btn_state != 0 || input.x != 0 || input.y != 0 {
            let st = InterceptionMouseStroke { state: btn_state, flags: 0, rolling: 0, x: input.x as i32, y: input.y as i32, information: RELAY_EXTRA_INFO };
            ok &= self.send_mouse(&st);
        }
        if input.vertical_wheel != 0 {
            let st = InterceptionMouseStroke { state: MOUSE_WHEEL, flags: 0, rolling: input.vertical_wheel as i16 * 120, x: 0, y: 0, information: RELAY_EXTRA_INFO };
            ok &= self.send_mouse(&st);
        }
        if input.horizontal_wheel != 0 {
            let st = InterceptionMouseStroke { state: MOUSE_HWHEEL, flags: 0, rolling: input.horizontal_wheel as i16 * 120, x: 0, y: 0, information: RELAY_EXTRA_INFO };
            ok &= self.send_mouse(&st);
        }
        if ok {
            self.last_buttons = input.buttons;
        }
        ok
    }

    fn send_keyboard(&mut self, input: &KeyboardInput) -> bool {
        if self.ctx == 0 {
            return false;
        }
        let mod_changed = input.modifiers ^ self.last_modifiers;
        let mut mods_ok = true;
        for bit in 0..8u32 {
            let mask = 1u8 << bit;
            if mod_changed & mask != 0 {
                let down = input.modifiers & mask != 0;
                mods_ok &= self.send_hid_key(0xE0 + bit as u16, down);
            }
        }
        if mods_ok {
            self.last_modifiers = input.modifiers;
        }
        let next = collect_keys(&input.keys);
        let mut keys_ok = true;
        let prev = self.pressed_keys.clone();
        for k in prev {
            if !next.contains(&k) && self.send_hid_key(k, false) {
                self.pressed_keys.retain(|x| *x != k);
            } else if !next.contains(&k) {
                keys_ok = false;
            }
        }
        for k in next {
            if !self.pressed_keys.contains(&k) && self.send_hid_key(k, true) {
                self.pressed_keys.push(k);
            } else if !self.pressed_keys.contains(&k) {
                keys_ok = false;
            }
        }
        mods_ok && keys_ok
    }

    fn reset(&mut self) -> bool {
        if self.ctx == 0 {
            self.last_buttons = 0;
            self.last_modifiers = 0;
            self.pressed_keys.clear();
            return true;
        }
        let mut ok = true;
        if self.last_buttons != 0 && self.mouse_device > 0 {
            let mut st: u16 = 0;
            for &(mask, _down, up_bit) in BUTTON_STATE_BITS.iter() {
                if self.last_buttons & mask != 0 {
                    st |= up_bit;
                }
            }
            let stroke = InterceptionMouseStroke { state: st, flags: 0, rolling: 0, x: 0, y: 0, information: RELAY_EXTRA_INFO };
            ok &= self.send_mouse(&stroke);
            self.last_buttons = 0;
        }
        if self.kbd_device > 0 {
            let keys = std::mem::take(&mut self.pressed_keys);
            for k in keys {
                ok &= self.send_hid_key(k, false);
            }
        }
        if self.last_modifiers != 0 {
            let mods = self.last_modifiers;
            self.last_modifiers = 0;
            for bit in 0..8u32 {
                if mods & (1u8 << bit) != 0 {
                    ok &= self.send_hid_key(0xE0 + bit as u16, false);
                }
            }
        }
        ok
    }

    fn dispose(&mut self) {
        let _ = self.reset();
        if self.ctx != 0 {
            unsafe { (self.native.destroy_context)(self.ctx as *mut c_void) };
            self.ctx = 0;
        }
        unsafe { ffi::FreeLibrary(self.native.lib) };
    }
}

// ---------------------------------------------------------------------------
// Backend enum + manager
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum BackendKind {
    None,
    Mock,
    NativeVhf,
    Interception,
}

enum Backend {
    None { installed: bool, detail: String },
    Mock(MockBackend),
    NativeVhf(NativeVhf),
    Interception(InterceptionBackend),
}

impl Backend {
    fn kind(&self) -> BackendKind {
        match self {
            Backend::None { .. } => BackendKind::None,
            Backend::Mock(_) => BackendKind::Mock,
            Backend::NativeVhf(_) => BackendKind::NativeVhf,
            Backend::Interception(_) => BackendKind::Interception,
        }
    }

    fn probe(&self) -> ProbeInfo {
        match self {
            Backend::None { installed, detail } => ProbeInfo {
                backend: BACKEND_NONE,
                installed: *installed,
                active: false,
                connected: false,
                kbd_ready: false,
                pointing_ready: false,
                version_mismatch: false,
                version: INTERCEPTION_VERSION.to_string(),
                detail: detail.clone(),
            },
            Backend::Mock(m) => m.probe(),
            Backend::NativeVhf(v) => v.probe(),
            Backend::Interception(i) => i.probe(),
        }
    }

    fn send_pointing(&mut self, input: &PointingInput) -> bool {
        match self {
            Backend::Mock(m) => {
                m.sends += 1;
                true
            }
            Backend::NativeVhf(v) => v.send_pointing(input),
            Backend::Interception(i) => i.send_pointing(input),
            Backend::None { .. } => false,
        }
    }

    fn send_keyboard(&mut self, input: &KeyboardInput) -> bool {
        match self {
            Backend::Mock(m) => {
                m.sends += 1;
                true
            }
            Backend::NativeVhf(v) => v.send_keyboard(input),
            Backend::Interception(i) => i.send_keyboard(input),
            Backend::None { .. } => false,
        }
    }

    fn reset(&mut self) -> bool {
        match self {
            Backend::Mock(_) => true,
            Backend::NativeVhf(v) => v.reset(),
            Backend::Interception(i) => i.reset(),
            Backend::None { .. } => true,
        }
    }

    fn dispose(self) -> bool {
        match self {
            Backend::None { .. } | Backend::Mock(_) => true,
            Backend::NativeVhf(mut v) => {
                v.dispose();
                true
            }
            Backend::Interception(mut i) => {
                i.dispose();
                true
            }
        }
    }
}

pub struct VhidManager {
    backend: Backend,
    cached: ProbeInfo,
    last_select: Option<Instant>,
    last_probe: Option<Instant>,
    selected_once: bool,
}

impl VhidManager {
    fn new() -> Self {
        VhidManager {
            backend: Backend::None { installed: false, detail: "vhid: not probed yet".to_string() },
            cached: ProbeInfo::none("vhid: not probed yet"),
            last_select: None,
            last_probe: None,
            selected_once: false,
        }
    }

    fn select(&mut self) {
        self.last_select = Some(Instant::now());
        let prev = self.backend.kind();
        let old = std::mem::replace(&mut self.backend, Backend::None { installed: false, detail: "vhid: selecting".to_string() });
        old.dispose();
        let (new_backend, log_line): (Backend, Option<&str>) = if mock_ready_enabled() {
            (Backend::Mock(MockBackend::default()), Some("vhid: selected mock backend (--mock-ready)"))
        } else if let Some(v) = NativeVhf::open() {
            (Backend::NativeVhf(v), Some("vhid: selected NativeVhf backend (\\\\.\\SkyUltraVhid)"))
        } else {
            match InterceptionBackend::initialize() {
                Ok(i) => (Backend::Interception(i), Some("vhid: selected signed Interception backend")),
                Err(f) => (
                    Backend::None { installed: f.installed, detail: f.detail },
                    Some("vhid: no active kernel virtual HID driver found yet (will stay in Setup Gate)"),
                ),
            }
        };
        self.backend = new_backend;
        let new_kind = self.backend.kind();
        let changed = !self.selected_once || prev != new_kind;
        if let Some(line) = log_line {
            if changed {
                log::log_line(line);
            }
        }
        self.selected_once = true;
        self.cached = self.backend.probe();
        self.last_probe = Some(Instant::now());
        if changed {
            // One-line probe summary per backend transition (startup / driver appeared
            // or disappeared): backend name, reported version and the probe detail
            // (for Interception the loaded dll path + chosen kbd/mouse devices).
            let p = &self.cached;
            log::log_line(&format!(
                "vhid: probe backend={} version={} installed={} active={} connected={} kbdReady={} pointingReady={} versionMismatch={} detail={}",
                p.backend,
                p.version,
                p.installed as i32,
                p.active as i32,
                p.connected as i32,
                p.kbd_ready as i32,
                p.pointing_ready as i32,
                p.version_mismatch as i32,
                p.detail
            ));
        }
    }

    /// Called by `wb_driver_probe`: dispose the old backend and rebuild from
    /// scratch so an install / uninstall is reflected immediately.
    fn force_probe(&mut self) -> ProbeInfo {
        self.select();
        self.cached.clone()
    }

    /// Milliseconds until the next `tick()` action is due (0 = due now):
    /// cached-probe refresh (`CACHED_PROBE_MS`) while ready, select retry
    /// (`SELECT_RETRY_MS`) while not ready. Lets the relay poll thread sleep
    /// until the real deadline instead of waking every 50 ms.
    fn next_due_ms(&self) -> u64 {
        let (last, period) = if self.cached.ready() {
            (self.last_probe, CACHED_PROBE_MS)
        } else {
            (self.last_select, SELECT_RETRY_MS)
        };
        match last {
            None => 0,
            Some(t) => {
                let e = t.elapsed().as_millis() as u64;
                if e >= period {
                    0
                } else {
                    period - e
                }
            }
        }
    }

    /// Called by the relay poll thread when its deadline says a tick is due.
    fn tick(&mut self) {
        if self.cached.ready() {
            let due = self.last_probe.map_or(true, |t| t.elapsed() >= Duration::from_millis(CACHED_PROBE_MS));
            if due {
                self.cached = self.backend.probe();
                self.last_probe = Some(Instant::now());
            }
            return;
        }
        let due = self.last_select.map_or(true, |t| t.elapsed() >= Duration::from_millis(SELECT_RETRY_MS));
        if due {
            self.select();
        }
    }
}

static MANAGER: OnceLock<Mutex<VhidManager>> = OnceLock::new();

pub fn manager() -> &'static Mutex<VhidManager> {
    MANAGER.get_or_init(|| Mutex::new(VhidManager::new()))
}

/// Fresh probe (UTF-8 JSON source of truth for `wb_driver_probe`).
pub fn fresh_probe() -> ProbeInfo {
    match manager().lock() {
        Ok(mut m) => m.force_probe(),
        Err(_) => ProbeInfo::none("vhid manager lock poisoned"),
    }
}

/// Milliseconds until the next vhid maintenance action (probe refresh / select
/// retry) is due; 0 means "due now" (or the manager lock is poisoned).
pub fn next_due_ms() -> u64 {
    match manager().lock() {
        Ok(m) => m.next_due_ms(),
        // Poisoned manager lock (a thread panicked while holding it): retry on
        // the normal cached-probe cadence instead of returning 0, which would
        // make the deadline-driven poll thread spin.
        Err(_) => CACHED_PROBE_MS,
    }
}

/// Throttled refresh driven by the relay poll thread.
pub fn tick() {
    if let Ok(mut m) = manager().lock() {
        m.tick();
    }
}

pub fn cached_ready() -> bool {
    manager().lock().map(|m| m.cached.ready()).unwrap_or(false)
}

/// Verification-only hook (same spirit as `SKYULTRA_MENU_PROBE_FILE` in ui.rs): when the
/// file named by `SKYULTRA_FAKE_VHID_FILE` exists, `cached_probe()` reports a ready probe
/// so Rattle's timer tick can be observed walking Gate -> Dashboard (and back) without
/// installing a driver. It only changes what `wb_driver_probe_cached` returns: the relay's
/// `cached_ready()` swallow gate and all input paths are untouched, so nothing is emitted.
fn fake_vhid_ready() -> bool {
    match std::env::var("SKYULTRA_FAKE_VHID_FILE") {
        Ok(p) => !p.is_empty() && std::path::Path::new(&p).exists(),
        Err(_) => false,
    }
}

pub fn cached_probe() -> ProbeInfo {
    if fake_vhid_ready() {
        return ProbeInfo {
            backend: BACKEND_MOCK,
            installed: true,
            active: true,
            connected: true,
            kbd_ready: true,
            pointing_ready: true,
            version_mismatch: false,
            version: INTERCEPTION_VERSION.to_string(),
            detail: "verification hook (SKYULTRA_FAKE_VHID_FILE); no real input is emitted"
                .to_string(),
        };
    }
    match manager().lock() {
        Ok(m) => m.cached.clone(),
        Err(_) => ProbeInfo::none("vhid manager lock poisoned"),
    }
}

pub fn send_pointing(input: &PointingInput) -> bool {
    match manager().lock() {
        Ok(mut m) => {
            if !m.cached.ready() {
                return false;
            }
            let r = m.backend.send_pointing(input);
            propagate_result(&mut m, r)
        }
        Err(_) => false,
    }
}

pub fn send_keyboard(input: &KeyboardInput) -> bool {
    match manager().lock() {
        Ok(mut m) => {
            if !m.cached.ready() {
                return false;
            }
            let r = m.backend.send_keyboard(input);
            propagate_result(&mut m, r)
        }
        Err(_) => false,
    }
}

fn propagate_result(m: &mut VhidManager, ok: bool) -> bool {
    if !ok {
        // A failed send means the device went away: refresh the cache next tick.
        m.last_probe = None;
        m.cached.connected = false;
    }
    ok
}

/// Reset backend without writing the exit log line (relay worker / watchdog use).
pub fn reset_all_silent() -> bool {
    match manager().lock() {
        Ok(mut m) => m.backend.reset(),
        Err(_) => false,
    }
}

/// Reset every virtual HID device and record the exit-path log line.
pub fn reset_all() -> bool {
    let r = reset_all_silent();
    log::log_line("vhid-bridge reset before exit");
    r
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wire_sizes_match_contract() {
        assert_eq!(std::mem::size_of::<PointingInput>(), PointingInput::WIRE_SIZE);
        assert_eq!(KeyboardInput::WIRE_SIZE, 67);
        assert_eq!(std::mem::size_of::<InterceptionKeyStroke>(), 8);
        assert_eq!(std::mem::size_of::<InterceptionMouseStroke>(), 20);
    }

    #[test]
    fn pointing_wire_layout() {
        let p = PointingInput { buttons: 0x0102_0304, x: -1, y: 1, vertical_wheel: 2, horizontal_wheel: -3 };
        assert_eq!(p.to_wire(), [0x04, 0x03, 0x02, 0x01, 0xFF, 0x01, 0x02, 0xFD]);
    }

    #[test]
    fn keyboard_wire_layout() {
        let mut k = KeyboardInput::default();
        k.modifiers = 0x02;
        k.keys[0] = 0x0004;
        k.keys[1] = 0x1E04;
        let w = k.to_wire();
        assert_eq!(w.len(), 67);
        assert_eq!(w[0], 1); // report id 0 -> 1
        assert_eq!(w[1], 0x02);
        assert_eq!(w[2], 0);
        assert_eq!(&w[3..7], &[0x04, 0x00, 0x04, 0x1E]);
        k.report_id = 5;
        assert_eq!(k.to_wire()[0], 5);
    }

    #[test]
    fn keyboard_any_key_and_collect() {
        let k = KeyboardInput::default();
        assert!(!k.any_key());
        let mut kb = KeyboardInput::default();
        kb.keys[3] = 0x04;
        kb.keys[5] = 0x04;
        kb.keys[6] = 0x05;
        assert!(kb.any_key());
        assert_eq!(collect_keys(&kb.keys), vec![0x04, 0x05]);
        let built = KeyboardInput::from_pressed(0x01, &[0x04, 0x05]);
        assert_eq!(built.report_id, 1);
        assert_eq!(&built.keys[..2], &[0x04, 0x05]);
        assert_eq!(built.keys[2], 0);
    }

    #[test]
    fn vk_to_hid_usage_samples() {
        assert_eq!(vk_to_hid_usage(0x41, false), 0x04);
        assert_eq!(vk_to_hid_usage(0x5A, false), 0x1D);
        assert_eq!(vk_to_hid_usage(0x31, false), 0x1E);
        assert_eq!(vk_to_hid_usage(0x30, false), 0x27);
        assert_eq!(vk_to_hid_usage(0x70, false), 0x3A);
        assert_eq!(vk_to_hid_usage(0x7B, false), 0x45);
        assert_eq!(vk_to_hid_usage(0x0D, false), 0x28);
        assert_eq!(vk_to_hid_usage(0x0D, true), 0x58);
        assert_eq!(vk_to_hid_usage(0x11, false), 0xE0);
        assert_eq!(vk_to_hid_usage(0x11, true), 0xE4);
        assert_eq!(vk_to_hid_usage(0xA0, false), 0xE1);
        assert_eq!(vk_to_hid_usage(0xA5, false), 0xE6);
        assert_eq!(vk_to_hid_usage(0x5C, false), 0xE7);
        assert_eq!(vk_to_hid_usage(0x20, false), 0x2C);
        assert_eq!(vk_to_hid_usage(0xFF, false), 0);
    }

    #[test]
    fn modifier_bits() {
        assert_eq!(vk_to_modifier_bit(0xA2), MOD_LCTRL);
        assert_eq!(vk_to_modifier_bit(0x11), MOD_LCTRL);
        assert_eq!(vk_to_modifier_bit(0x10), MOD_LSHIFT);
        assert_eq!(vk_to_modifier_bit(0x12), MOD_LALT);
        assert_eq!(vk_to_modifier_bit(0x5B), MOD_LGUI);
        assert_eq!(vk_to_modifier_bit(0xA3), MOD_RCTRL);
        assert_eq!(vk_to_modifier_bit(0xA1), MOD_RSHIFT);
        assert_eq!(vk_to_modifier_bit(0xA5), MOD_RALT);
        assert_eq!(vk_to_modifier_bit(0x5C), MOD_RGUI);
        assert_eq!(vk_to_modifier_bit(0x41), 0);
    }

    #[test]
    fn hid_scan_codes() {
        assert_eq!(hid_to_scan_code(0x04), (0x1E, false));
        assert_eq!(hid_to_scan_code(0x1D), (0x2C, false));
        assert_eq!(hid_to_scan_code(0x1E), (0x02, false));
        assert_eq!(hid_to_scan_code(0x27), (0x0B, false));
        assert_eq!(hid_to_scan_code(0x3A), (0x3B, false));
        assert_eq!(hid_to_scan_code(0x45), (0x58, false));
        assert_eq!(hid_to_scan_code(0x28), (0x1C, false));
        assert_eq!(hid_to_scan_code(0x4A), (0x47, true));
        assert_eq!(hid_to_scan_code(0x52), (0x48, true));
        assert_eq!(hid_to_scan_code(0xE0), (0x1D, false));
        assert_eq!(hid_to_scan_code(0xE4), (0x1D, true));
        assert_eq!(hid_to_scan_code(0xE7), (0x5C, true));
        assert_eq!(hid_to_scan_code(0x00), (0, false));
    }

    #[test]
    fn passthrough_keys() {
        assert!(is_passthrough_vk(0x5F));
        assert!(is_passthrough_vk(0xAD));
        assert!(is_passthrough_vk(0xAF));
        assert!(is_passthrough_vk(0xB0));
        assert!(is_passthrough_vk(0xB7));
        assert!(is_passthrough_vk(0xE7));
        assert!(!is_passthrough_vk(0x41));
        assert!(!is_passthrough_vk(0xB8));
    }

    #[test]
    fn input_method_process_paths() {
        assert!(is_input_method_process_path(r"C:\Windows\System32\chsime.exe"));
        assert!(is_input_method_process_path("c:/windows/system32/ctfmon.exe"));
        assert!(is_input_method_process_path(r"C:\Windows\ImmersiveControlPanel\TextInputHost.exe"));
        assert!(!is_input_method_process_path(r"C:\Windows\System32\notepad.exe"));
        assert!(!is_input_method_process_path(r"C:\Windows\System32\..\evil\chsime.exe"));
        assert!(!is_input_method_process_path(r"C:\Users\x\chsime.exe"));
    }

    #[test]
    fn probe_json_shape_and_escape() {
        let p = ProbeInfo {
            backend: BACKEND_INTERCEPTION,
            installed: true,
            active: true,
            connected: true,
            kbd_ready: true,
            pointing_ready: false,
            version_mismatch: false,
            version: INTERCEPTION_VERSION.to_string(),
            detail: "a \"quoted\" \\ path".to_string(),
        };
        let j = p.to_json();
        assert!(j.starts_with("{\"installed\":true,\"active\":true,\"version\":\"v1.0.1\""));
        assert!(j.contains("\"connected\":true,\"kbdReady\":true,\"pointingReady\":false"));
        assert!(j.contains("\"backend\":\"interception\",\"versionMismatch\":false"));
        assert!(j.contains("\"detail\":\"a \\\"quoted\\\" \\\\ path\""));
        assert!(j.len() <= 4096);
        let n = ProbeInfo::none("x");
        assert!(n.to_json().contains("\"backend\":\"none\",\"versionMismatch\":false"));
        assert!(j.len() > 0 && n.to_json().len() < 4096);
    }

    #[test]
    fn readiness_predicate() {
        let ready = ProbeInfo {
            backend: BACKEND_MOCK, installed: true, active: true, connected: true, kbd_ready: true,
            pointing_ready: true, version_mismatch: false, version: INTERCEPTION_VERSION.to_string(),
            detail: String::new(),
        };
        assert!(ready.ready());
        let mut no_point = ready.clone();
        no_point.pointing_ready = false;
        assert!(!no_point.ready());
        let mut no_active = ready.clone();
        no_active.active = false;
        assert!(!no_active.ready());
        let mut mismatch = ready.clone();
        mismatch.version_mismatch = true;
        assert!(!mismatch.ready());
        assert!(!ProbeInfo::none("x").ready());
    }

    #[test]
    fn mock_backend_manager_roundtrip() {
        let mut m = VhidManager::new();
        m.backend = Backend::Mock(MockBackend::default());
        m.cached = m.backend.probe();
        assert!(m.cached.ready());
        assert_eq!(m.cached.backend, BACKEND_MOCK);
        let p = PointingInput { buttons: BTN_LEFT, x: 3, y: -2, vertical_wheel: 1, horizontal_wheel: 0 };
        assert!(m.backend.send_pointing(&p));
        let k = KeyboardInput::from_pressed(MOD_LSHIFT, &[0x04]);
        assert!(m.backend.send_keyboard(&k));
        assert!(m.backend.reset());
        if let Backend::Mock(mb) = &m.backend {
            assert_eq!(mb.sends, 2);
        } else {
            panic!("expected mock backend");
        }
        assert!(m.backend.dispose());
    }
}
