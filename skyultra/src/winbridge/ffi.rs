//! Raw Win32 bindings used by winbridge.dll.
//! Only the functions this slice needs; all in Microsoft's x64 calling convention (`extern "system"`).
#![allow(non_snake_case, non_camel_case_types, dead_code)]

use std::ffi::c_void;

pub type BOOL = i32;
pub type HWND = isize;
pub type HANDLE = isize;
pub type HINSTANCE = isize;
pub type HICON = isize;
pub type HMENU = isize;
pub type HKEY = isize;
pub type HFONT = isize;
pub type HDC = isize;
pub type HBITMAP = isize;
pub type WPARAM = usize;
pub type LPARAM = isize;
pub type LRESULT = isize;
pub type UINT = u32;
pub type DWORD = u32;
pub type WNDPROC = extern "system" fn(HWND, UINT, WPARAM, LPARAM) -> LRESULT;

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct RECT {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct POINT {
    pub x: i32,
    pub y: i32,
}
#[repr(C)]
pub struct MSG {
    pub hwnd: HWND,
    pub message: UINT,
    pub wParam: WPARAM,
    pub lParam: LPARAM,
    pub time: DWORD,
    pub pt: POINT,
}
#[repr(C)]
pub struct WNDCLASSEXW {
    pub cbSize: UINT,
    pub style: UINT,
    pub lpfnWndProc: WNDPROC,
    pub cbClsExtra: i32,
    pub cbWndExtra: i32,
    pub hInstance: HINSTANCE,
    pub hIcon: HICON,
    pub hCursor: isize,
    pub hbrBackground: isize,
    pub lpszMenuName: *const u16,
    pub lpszClassName: *const u16,
    pub hIconSm: HICON,
}
#[repr(C)]
pub struct PAINTSTRUCT {
    pub hdc: HDC,
    pub fErase: BOOL,
    pub rcPaint: RECT,
    pub fRestore: BOOL,
    pub fIncUpdate: BOOL,
    pub rgbReserved: [u8; 32],
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct MONITORINFO {
    pub cbSize: DWORD,
    pub rcMonitor: RECT,
    pub rcWork: RECT,
    pub dwFlags: DWORD,
}
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct SYSTEMTIME {
    pub wYear: u16,
    pub wMonth: u16,
    pub wDayOfWeek: u16,
    pub wDay: u16,
    pub wHour: u16,
    pub wMinute: u16,
    pub wSecond: u16,
    pub wMilliseconds: u16,
}
#[repr(C)]
pub struct ICONINFO {
    pub fIcon: BOOL,
    pub xHotspot: DWORD,
    pub yHotspot: DWORD,
    pub hbmMask: HBITMAP,
    pub hbmColor: HBITMAP,
}
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct BITMAPINFOHEADER {
    pub biSize: DWORD,
    pub biWidth: i32,
    pub biHeight: i32,
    pub biPlanes: u16,
    pub biBitCount: u16,
    pub biCompression: DWORD,
    pub biSizeImage: DWORD,
    pub biXPelsPerMeter: i32,
    pub biYPelsPerMeter: i32,
    pub biClrUsed: DWORD,
    pub biClrImportant: DWORD,
}
#[repr(C)]
pub struct NOTIFYICONDATAW {
    pub cbSize: DWORD,
    pub hWnd: HWND,
    pub uID: UINT,
    pub uFlags: UINT,
    pub uCallbackMessage: UINT,
    pub hIcon: HICON,
    pub szTip: [u16; 128],
    pub dwState: DWORD,
    pub dwStateMask: DWORD,
    pub szInfo: [u16; 256],
    pub uVersion: UINT,
    pub szInfoTitle: [u16; 64],
    pub dwInfoFlags: DWORD,
    pub guidItem: [u8; 16],
    pub hBalloonIcon: HICON,
}

pub const NIM_ADD: DWORD = 0x0;
pub const NIM_MODIFY: DWORD = 0x1;
pub const NIM_DELETE: DWORD = 0x2;
pub const NIF_MESSAGE: UINT = 0x1;
pub const NIF_ICON: UINT = 0x2;
pub const NIF_TIP: UINT = 0x4;

pub const WM_CREATE: UINT = 0x0001;
pub const WM_DESTROY: UINT = 0x0002;
pub const WM_ACTIVATE: UINT = 0x0006;
pub const WM_PAINT: UINT = 0x000F;
pub const WM_ERASEBKGND: UINT = 0x0014;
pub const WM_SHOWWINDOW: UINT = 0x0018;
pub const WM_KEYDOWN: UINT = 0x0100;
pub const WM_TIMER: UINT = 0x0113;
pub const WM_LBUTTONUP: UINT = 0x0202;
pub const WM_RBUTTONUP: UINT = 0x0205;
pub const WM_APP: UINT = 0x8000;

pub const WA_INACTIVE: usize = 0;
pub const VK_ESCAPE: usize = 0x1B;
pub const SW_HIDE: i32 = 0;
pub const SW_SHOWNORMAL: i32 = 1;
pub const SW_SHOWNOACTIVATE: i32 = 4;

pub const WS_POPUP: DWORD = 0x8000_0000;
pub const WS_EX_TOOLWINDOW: DWORD = 0x0000_0080;
pub const WS_EX_TOPMOST: DWORD = 0x0000_0008;

pub const HWND_TOPMOST: HWND = -1;
pub const SWP_NOSIZE: UINT = 0x0001;
pub const SWP_NOMOVE: UINT = 0x0002;
pub const SWP_NOACTIVATE: UINT = 0x0010;
pub const SWP_SHOWWINDOW: UINT = 0x0040;

pub const MF_STRING: UINT = 0x0000;
pub const MF_SEPARATOR: UINT = 0x0800;
pub const TPM_RIGHTBUTTON: UINT = 0x0002;
pub const TPM_RETURNCMD: UINT = 0x0100;

pub const DT_LEFT: UINT = 0x0;
pub const DT_CENTER: UINT = 0x1;
pub const DT_RIGHT: UINT = 0x2;
pub const DT_VCENTER: UINT = 0x4;
pub const DT_WORDBREAK: UINT = 0x10;
pub const DT_SINGLELINE: UINT = 0x20;
pub const DT_CALCRECT: UINT = 0x400;
pub const DT_END_ELLIPSIS: UINT = 0x8000;
pub const DT_NOPREFIX: UINT = 0x0800;
pub const DT_CALCRECT_PLACEHOLDER: UINT = 0;

pub const TRANSPARENT: i32 = 1;
pub const SRCCOPY: DWORD = 0x00CC_0020;
pub const DIB_RGB_COLORS: UINT = 0;
pub const ERROR_ALREADY_EXISTS: DWORD = 183;

pub const MONITOR_DEFAULTTONEAREST: DWORD = 2;
pub const IDC_ARROW: *const u16 = 32512 as *const u16;

pub const FW_NORMAL: i32 = 400;
pub const FW_SEMIBOLD: i32 = 600;
pub const FW_BOLD: i32 = 700;

pub const HKEY_CURRENT_USER: HKEY = 0x8000_0001u32 as i32 as isize;
pub const KEY_READ: DWORD = 0x20019;
pub const KEY_SET_VALUE: DWORD = 0x0002;
pub const REG_OPTION_NON_VOLATILE: u32 = 0;
pub const REG_SZ: u32 = 1;
pub const REG_DWORD: u32 = 4;
pub const ERROR_SUCCESS: i32 = 0;

#[link(name = "kernel32")]
extern "system" {
    pub fn CreateMutexW(lpAttrs: *mut c_void, bInitialOwner: BOOL, lpName: *const u16) -> HANDLE;
    pub fn ReleaseMutex(h: HANDLE) -> BOOL;
    pub fn CreateEventW(lpAttrs: *mut c_void, bManualReset: BOOL, bInitialState: BOOL, lpName: *const u16) -> HANDLE;
    pub fn SetEvent(h: HANDLE) -> BOOL;
    pub fn ResetEvent(h: HANDLE) -> BOOL;
    pub fn CloseHandle(h: HANDLE) -> BOOL;
    pub fn GetLastError() -> DWORD;
    pub fn GetModuleHandleW(name: *const u16) -> HINSTANCE;
    pub fn GetLocalTime(st: *mut SYSTEMTIME);
    pub fn GetUserDefaultLocaleName(name: *mut u16, cch: i32) -> i32;
    pub fn GetModuleFileNameW(h: HANDLE, buf: *mut u16, n: DWORD) -> DWORD;
}

#[link(name = "user32")]
extern "system" {
    pub fn RegisterClassExW(wc: *const WNDCLASSEXW) -> u16;
    pub fn CreateWindowExW(
        ex_style: DWORD, class_name: *const u16, window_name: *const u16, style: DWORD,
        x: i32, y: i32, w: i32, h: i32, parent: HWND, menu: HMENU, inst: HINSTANCE,
        param: *mut c_void,
    ) -> HWND;
    pub fn DestroyWindow(hwnd: HWND) -> BOOL;
    pub fn DefWindowProcW(hwnd: HWND, msg: UINT, wp: WPARAM, lp: LPARAM) -> LRESULT;
    pub fn ShowWindow(hwnd: HWND, cmd: i32) -> BOOL;
    pub fn UpdateWindow(hwnd: HWND) -> BOOL;
    pub fn SetForegroundWindow(hwnd: HWND) -> BOOL;
    pub fn GetForegroundWindow() -> HWND;
    pub fn InvalidateRect(hwnd: HWND, rect: *const RECT, erase: BOOL) -> BOOL;
    pub fn GetMessageW(msg: *mut MSG, hwnd: HWND, min: UINT, max: UINT) -> i32;
    pub fn TranslateMessage(msg: *const MSG) -> BOOL;
    pub fn DispatchMessageW(msg: *const MSG) -> LRESULT;
    pub fn PostMessageW(hwnd: HWND, msg: UINT, wp: WPARAM, lp: LPARAM) -> BOOL;
    pub fn SendMessageW(hwnd: HWND, msg: UINT, wp: WPARAM, lp: LPARAM) -> LRESULT;
    pub fn PostQuitMessage(code: i32);
    pub fn SetTimer(hwnd: HWND, id: usize, elapse: UINT, proc: *const c_void) -> usize;
    pub fn KillTimer(hwnd: HWND, id: usize) -> BOOL;
    pub fn LoadCursorW(inst: HINSTANCE, name: *const u16) -> isize;
    pub fn GetCursorPos(pt: *mut POINT) -> BOOL;
    pub fn MonitorFromPoint(pt: POINT, flags: DWORD) -> isize;
    pub fn GetMonitorInfoW(hmon: isize, mi: *mut MONITORINFO) -> BOOL;
    pub fn SetWindowPos(hwnd: HWND, after: HWND, x: i32, y: i32, cx: i32, cy: i32, flags: UINT) -> BOOL;
    pub fn GetWindowRect(hwnd: HWND, r: *mut RECT) -> BOOL;
    pub fn GetClientRect(hwnd: HWND, r: *mut RECT) -> BOOL;
    pub fn BeginPaint(hwnd: HWND, ps: *mut PAINTSTRUCT) -> HDC;
    pub fn EndPaint(hwnd: HWND, ps: *const PAINTSTRUCT) -> BOOL;
    pub fn DrawTextW(hdc: HDC, text: *const u16, len: i32, rc: *mut RECT, flags: UINT) -> i32;
    pub fn FillRect(hdc: HDC, rc: *const RECT, brush: isize) -> i32;
    pub fn IsWindowVisible(hwnd: HWND) -> BOOL;
    pub fn SetFocus(hwnd: HWND) -> HWND;
    pub fn ReleaseDC(hwnd: HWND, hdc: HDC) -> i32;
    pub fn CreateIconIndirect(pii: *const ICONINFO) -> HICON;
    pub fn DestroyIcon(h: HICON) -> BOOL;
    pub fn CreatePopupMenu() -> HMENU;
    pub fn AppendMenuW(hmenu: HMENU, flags: UINT, id: usize, item: *const u16) -> BOOL;
    pub fn TrackPopupMenu(hmenu: HMENU, flags: UINT, x: i32, y: i32, res: i32, hwnd: HWND, rect: *const RECT) -> BOOL;
    pub fn DestroyMenu(hmenu: HMENU) -> BOOL;
    pub fn IsWindow(hwnd: HWND) -> BOOL;
}

#[link(name = "gdi32")]
extern "system" {
    pub fn CreateCompatibleDC(hdc: HDC) -> HDC;
    pub fn DeleteDC(hdc: HDC) -> BOOL;
    pub fn CreateDIBSection(hdc: HDC, pbmi: *const BITMAPINFOHEADER, usage: UINT, bits: *mut *mut c_void, section: HANDLE, offset: DWORD) -> HBITMAP;
    pub fn SelectObject(hdc: HDC, obj: isize) -> isize;
    pub fn DeleteObject(obj: isize) -> BOOL;
    pub fn BitBlt(dst: HDC, x: i32, y: i32, w: i32, h: i32, src: HDC, x1: i32, y1: i32, rop: DWORD) -> BOOL;
    pub fn CreateFontW(
        height: i32, width: i32, esc: i32, orient: i32, weight: i32, italic: u32, underline: u32,
        strike: u32, charset: u32, out_prec: u32, clip_prec: u32, quality: u32, pitch: u32,
        face: *const u16,
    ) -> HFONT;
    pub fn SetBkMode(hdc: HDC, mode: i32) -> i32;
    pub fn SetTextColor(hdc: HDC, color: DWORD) -> DWORD;
    pub fn CreateBitmap(w: i32, h: i32, planes: u32, bpp: u32, bits: *const c_void) -> HBITMAP;
    pub fn CreateSolidBrush(color: DWORD) -> isize;
    pub fn GetDeviceCaps(hdc: HDC, index: i32) -> i32;
}

#[link(name = "advapi32")]
extern "system" {
    pub fn RegOpenKeyExW(hkey: HKEY, subkey: *const u16, options: u32, sam: DWORD, result: *mut HKEY) -> i32;
    pub fn RegCreateKeyExW(
        hkey: HKEY, subkey: *const u16, reserved: u32, class: *const u16, options: u32, sam: DWORD,
        sa: *const c_void, result: *mut HKEY, disp: *mut u32,
    ) -> i32;
    pub fn RegQueryValueExW(hkey: HKEY, name: *const u16, reserved: *mut u32, typ: *mut u32, data: *mut u8, cb: *mut u32) -> i32;
    pub fn RegSetValueExW(hkey: HKEY, name: *const u16, reserved: u32, typ: u32, data: *const u8, cb: u32) -> i32;
    pub fn RegCloseKey(hkey: HKEY) -> i32;
}

#[link(name = "shell32")]
extern "system" {
    pub fn Shell_NotifyIconW(dwMessage: DWORD, lpData: *const NOTIFYICONDATAW) -> BOOL;
    pub fn ShellExecuteW(hwnd: HWND, op: *const u16, file: *const u16, params: *const u16, dir: *const u16, show: i32) -> isize;
}

/// Rust `String` -> NUL-terminated UTF-16.
pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Rust `String` -> UTF-16 without the terminator (for DrawTextW with explicit length).
pub fn wide_raw(s: &str) -> Vec<u16> {
    s.encode_utf16().collect()
}

/// Fill the fixed `[u16; N]` tip buffer of NOTIFYICONDATAW from a Rust string.
pub fn fill_tip(dst: &mut [u16], s: &str) {
    for v in dst.iter_mut() {
        *v = 0;
    }
    for (i, c) in s.encode_utf16().take(dst.len() - 1).enumerate() {
        dst[i] = c;
    }
}

/// Read a REG_DWORD value under HKCU. `None` when the key/value is missing or another type.
pub fn reg_get_dword(subkey: &str, value: &str) -> Option<u32> {
    unsafe {
        let sk = wide(subkey);
        let nm = wide(value);
        let mut hk: HKEY = 0;
        if RegOpenKeyExW(HKEY_CURRENT_USER, sk.as_ptr(), 0, KEY_READ, &mut hk) != 0 {
            return None;
        }
        let mut typ: u32 = 0;
        let mut data: u32 = 0;
        let mut cb: u32 = 4;
        let rc = RegQueryValueExW(hk, nm.as_ptr(), std::ptr::null_mut(), &mut typ, &mut data as *mut u32 as *mut u8, &mut cb);
        RegCloseKey(hk);
        if rc == 0 && typ == REG_DWORD && cb >= 4 {
            Some(data)
        } else {
            None
        }
    }
}

/// Read a REG_SZ value under HKCU. `None` when missing.
pub fn reg_get_string(subkey: &str, value: &str) -> Option<String> {
    unsafe {
        let sk = wide(subkey);
        let nm = wide(value);
        let mut hk: HKEY = 0;
        if RegOpenKeyExW(HKEY_CURRENT_USER, sk.as_ptr(), 0, KEY_READ, &mut hk) != 0 {
            return None;
        }
        let mut typ: u32 = 0;
        let mut buf = vec![0u16; 256];
        let mut cb: u32 = (buf.len() * 2) as u32;
        let rc = RegQueryValueExW(hk, nm.as_ptr(), std::ptr::null_mut(), &mut typ, buf.as_mut_ptr() as *mut u8, &mut cb);
        RegCloseKey(hk);
        if rc == 0 && typ == REG_SZ {
            let n = (cb as usize / 2).min(buf.len());
            let end = buf[..n].iter().position(|&c| c == 0).unwrap_or(n);
            Some(String::from_utf16_lossy(&buf[..end]))
        } else {
            None
        }
    }
}

/// Write a REG_SZ value under HKCU, creating the key when needed.
pub fn reg_set_string(subkey: &str, value: &str, data: &str) -> bool {
    unsafe {
        let sk = wide(subkey);
        let nm = wide(value);
        let mut hk: HKEY = 0;
        let mut disp: u32 = 0;
        let rc = RegCreateKeyExW(
            HKEY_CURRENT_USER, sk.as_ptr(), 0, std::ptr::null(), REG_OPTION_NON_VOLATILE, KEY_SET_VALUE,
            std::ptr::null(), &mut hk, &mut disp,
        );
        if rc != 0 {
            return false;
        }
        let d = wide(data);
        let cb = (d.len() * 2) as u32;
        let rc2 = RegSetValueExW(hk, nm.as_ptr(), 0, REG_SZ, d.as_ptr() as *const u8, cb);
        RegCloseKey(hk);
        rc2 == 0
    }
}

// ---------------------------------------------------------------------------
// Round 2 (WP-B): process restart, clipboard, low-level hooks, tray rect.
// Appended after the slice's original bindings; nothing above was changed.
// ---------------------------------------------------------------------------

pub type HOOKPROC = extern "system" fn(i32, WPARAM, LPARAM) -> LRESULT;

#[repr(C)]
pub struct STARTUPINFOW {
    pub cb: DWORD,
    pub lpReserved: *mut u16,
    pub lpDesktop: *mut u16,
    pub lpTitle: *mut u16,
    pub dwX: DWORD,
    pub dwY: DWORD,
    pub dwXSize: DWORD,
    pub dwYSize: DWORD,
    pub dwXCountChars: DWORD,
    pub dwYCountChars: DWORD,
    pub dwFillAttribute: DWORD,
    pub dwFlags: DWORD,
    pub wShowWindow: u16,
    pub cbReserved2: u16,
    pub lpReserved2: *mut u8,
    pub hStdInput: HANDLE,
    pub hStdOutput: HANDLE,
    pub hStdError: HANDLE,
}

#[repr(C)]
pub struct PROCESS_INFORMATION {
    pub hProcess: HANDLE,
    pub hThread: HANDLE,
    pub dwProcessId: DWORD,
    pub dwThreadId: DWORD,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct RTL_OSVERSIONINFOW {
    pub dwOSVersionInfoSize: u32,
    pub dwMajorVersion: u32,
    pub dwMinorVersion: u32,
    pub dwBuildNumber: u32,
    pub dwPlatformId: u32,
    pub szCSDVersion: [u16; 128],
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct KBDLLHOOKSTRUCT {
    pub vkCode: u32,
    pub scanCode: u32,
    pub flags: u32,
    pub time: u32,
    pub dwExtraInfo: usize,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct MSLLHOOKSTRUCT {
    pub pt: POINT,
    pub mouseData: u32,
    pub flags: u32,
    pub time: u32,
    pub dwExtraInfo: usize,
}

#[repr(C)]
pub struct NOTIFYICONIDENTIFIER {
    pub cbSize: DWORD,
    pub hWnd: HWND,
    pub uID: UINT,
    pub guidItem: [u8; 16],
}

pub const WS_EX_NOACTIVATE: DWORD = 0x0800_0000;

pub const MF_GRAYED: UINT = 0x0001;
pub const MF_DISABLED: UINT = 0x0002;
pub const MF_CHECKED: UINT = 0x0008;
pub const MF_POPUP: UINT = 0x0010;

pub const WM_SYSKEYDOWN: UINT = 0x0104;
pub const WM_LBUTTONDOWN: UINT = 0x0201;
pub const WM_RBUTTONDOWN: UINT = 0x0204;

pub const WH_KEYBOARD_LL: i32 = 13;
pub const WH_MOUSE_LL: i32 = 14;

pub const CF_UNICODETEXT: UINT = 13;
pub const GMEM_MOVEABLE: UINT = 0x0002;

pub const PROCESS_INFORMATION_CLASS_PLACEHOLDER: i32 = 0;

#[link(name = "kernel32")]
extern "system" {
    pub fn CreateProcessW(
        app_name: *const u16, cmd_line: *mut u16, proc_attrs: *mut c_void, thread_attrs: *mut c_void,
        inherit_handles: BOOL, creation_flags: DWORD, env: *mut c_void, cur_dir: *const u16,
        si: *const STARTUPINFOW, pi: *mut PROCESS_INFORMATION,
    ) -> BOOL;
    pub fn WaitForSingleObject(h: HANDLE, ms: DWORD) -> DWORD;
    pub fn Sleep(ms: DWORD);
    pub fn GlobalAlloc(flags: UINT, bytes: usize) -> HANDLE;
    pub fn GlobalLock(hmem: HANDLE) -> *mut c_void;
    pub fn GlobalUnlock(hmem: HANDLE) -> BOOL;
    pub fn GlobalFree(hmem: HANDLE) -> HANDLE;
}

#[link(name = "ntdll")]
extern "system" {
    pub fn RtlGetVersion(info: *mut RTL_OSVERSIONINFOW) -> i32;
}

#[link(name = "user32")]
extern "system" {
    pub fn SetWindowsHookExW(id_hook: i32, proc: HOOKPROC, hmod: HINSTANCE, thread_id: DWORD) -> isize;
    pub fn UnhookWindowsHookEx(hook: isize) -> BOOL;
    pub fn CallNextHookEx(hook: isize, code: i32, wp: WPARAM, lp: LPARAM) -> LRESULT;
    pub fn OpenClipboard(hwnd: HWND) -> BOOL;
    pub fn EmptyClipboard() -> BOOL;
    pub fn SetClipboardData(format: UINT, mem: HANDLE) -> HANDLE;
    pub fn CloseClipboard() -> BOOL;
}

#[link(name = "shell32")]
extern "system" {
    pub fn Shell_NotifyIconGetRect(id: *const NOTIFYICONIDENTIFIER, rect: *mut RECT) -> i32;
}

#[link(name = "gdi32")]
extern "system" {
    pub fn CreateRoundRectRgn(l: i32, t: i32, r: i32, b: i32, we: i32, he: i32) -> HANDLE;
}

#[link(name = "user32")]
extern "system" {
    pub fn SetWindowRgn(hwnd: HWND, rgn: HANDLE, redraw: BOOL) -> i32;
    pub fn GetWindowLongPtrW(hwnd: HWND, index: i32) -> isize;
    pub fn SetWindowLongPtrW(hwnd: HWND, index: i32, val: isize) -> isize;
}

#[allow(dead_code)]
pub const WM_SETTINGCHANGE: UINT = 0x001A;

// ---------------------------------------------------------------------------
// Round 2 (WP-D): relay / hooks / cursor micro-step / watchdog / power / driver
// ---------------------------------------------------------------------------

#[repr(C)]
#[derive(Clone, Copy)]
pub struct SHELLEXECUTEINFOW {
    pub cbSize: DWORD,
    pub fMask: u32,
    pub hwnd: HWND,
    pub lpVerb: *const u16,
    pub lpFile: *const u16,
    pub lpParameters: *const u16,
    pub lpDirectory: *const u16,
    pub nShow: i32,
    pub hInstApp: HINSTANCE,
    pub lpIDList: *mut c_void,
    pub lpClass: *const u16,
    pub hkeyClass: HKEY,
    pub dwHotKey: u32,
    pub hMonitor: HANDLE,
    pub hProcess: HANDLE,
}

impl Default for SHELLEXECUTEINFOW {
    fn default() -> Self {
        Self {
            cbSize: std::mem::size_of::<SHELLEXECUTEINFOW>() as DWORD,
            fMask: 0,
            hwnd: 0,
            lpVerb: std::ptr::null(),
            lpFile: std::ptr::null(),
            lpParameters: std::ptr::null(),
            lpDirectory: std::ptr::null(),
            nShow: 0,
            hInstApp: 0,
            lpIDList: std::ptr::null_mut(),
            lpClass: std::ptr::null(),
            hkeyClass: 0,
            dwHotKey: 0,
            hMonitor: 0,
            hProcess: 0,
        }
    }
}

#[allow(dead_code)]
pub const SEE_MASK_NOCLOSEPROCESS: u32 = 0x0000_0040;
#[allow(dead_code)]
pub const SEE_MASK_FLAG_NO_UI: u32 = 0x0000_0002;
#[allow(dead_code)]
pub const ERROR_CANCELLED: DWORD = 1223;
#[allow(dead_code)]
pub const STILL_ACTIVE: DWORD = 259;
#[allow(dead_code)]
pub const WAIT_TIMEOUT: DWORD = 258;
#[allow(dead_code)]
pub const WAIT_OBJECT_0: DWORD = 0;

#[allow(dead_code)]
pub const ES_CONTINUOUS: DWORD = 0x8000_0000;
#[allow(dead_code)]
pub const ES_SYSTEM_REQUIRED: DWORD = 0x0000_0001;

#[allow(dead_code)]
pub const THREAD_PRIORITY_TIME_CRITICAL: i32 = 15;
#[allow(dead_code)]
pub const THREAD_PRIORITY_HIGHEST: i32 = 2;
#[allow(dead_code)]
pub const THREAD_PRIORITY_ABOVE_NORMAL: i32 = 1;

#[allow(dead_code)]
pub const WM_QUIT: UINT = 0x0012;
#[allow(dead_code)]
pub const WM_KEYUP: UINT = 0x0101;
#[allow(dead_code)]
pub const WM_SYSKEYUP: UINT = 0x0105;
#[allow(dead_code)]
pub const WM_MOUSEMOVE: UINT = 0x0200;
#[allow(dead_code)]
pub const WM_MBUTTONDOWN: UINT = 0x0207;
#[allow(dead_code)]
pub const WM_MBUTTONUP: UINT = 0x0208;
#[allow(dead_code)]
pub const WM_MOUSEWHEEL: UINT = 0x020A;
#[allow(dead_code)]
pub const WM_MOUSEHWHEEL: UINT = 0x020E;

#[allow(dead_code)]
pub const LLKHF_EXTENDED: u32 = 0x0000_0001;
#[allow(dead_code)]
pub const LLKHF_LOWER_IL_INJECTED: u32 = 0x0000_0002;
#[allow(dead_code)]
pub const LLKHF_INJECTED: u32 = 0x0000_0010;
#[allow(dead_code)]
pub const LLKHF_UP: u32 = 0x0000_0080;
#[allow(dead_code)]
pub const LLMHF_INJECTED: u32 = 0x0000_0001;
#[allow(dead_code)]
pub const LLMHF_LOWER_IL_INJECTED: u32 = 0x0000_0002;

#[allow(dead_code)]
pub const SM_XVIRTUALSCREEN: i32 = 76;
#[allow(dead_code)]
pub const SM_YVIRTUALSCREEN: i32 = 77;
#[allow(dead_code)]
pub const SM_CXVIRTUALSCREEN: i32 = 78;
#[allow(dead_code)]
pub const SM_CYVIRTUALSCREEN: i32 = 79;
#[allow(dead_code)]
pub const SM_CXSCREEN: i32 = 0;
#[allow(dead_code)]
pub const SM_CYSCREEN: i32 = 1;
/// GetDeviceCaps indexes: physical desktop size (DESKTOPHORZRES / DESKTOPVERTRES).
#[allow(dead_code)]
pub const DESKTOPHORZRES: i32 = 118;
#[allow(dead_code)]
pub const DESKTOPVERTRES: i32 = 117;

#[allow(dead_code)]
pub const GENERIC_READ: DWORD = 0x8000_0000;
#[allow(dead_code)]
pub const GENERIC_WRITE: DWORD = 0x4000_0000;
#[allow(dead_code)]
pub const OPEN_EXISTING: DWORD = 3;
#[allow(dead_code)]
pub const FILE_ATTRIBUTE_NORMAL: DWORD = 0x0000_0080;
#[allow(dead_code)]
pub const INVALID_HANDLE_VALUE: HANDLE = -1;

#[allow(dead_code)]
pub const IOCTL_SKYULTRA_VHID_STATUS: DWORD = 0x0022_2000;
#[allow(dead_code)]
pub const IOCTL_SKYULTRA_VHID_SUBMIT_POINTING: DWORD = 0x0022_2004;
#[allow(dead_code)]
pub const IOCTL_SKYULTRA_VHID_SUBMIT_KEYBOARD: DWORD = 0x0022_2008;
#[allow(dead_code)]
pub const IOCTL_SKYULTRA_VHID_RESET: DWORD = 0x0022_200C;

#[link(name = "user32")]
extern "system" {
    pub fn SetCursorPos(x: i32, y: i32) -> BOOL;
    pub fn PostThreadMessageW(thread_id: DWORD, msg: UINT, wp: WPARAM, lp: LPARAM) -> BOOL;
    pub fn GetSystemMetrics(index: i32) -> i32;
}

#[link(name = "kernel32")]
extern "system" {
    pub fn SetThreadPriority(h: HANDLE, priority: i32) -> BOOL;
    pub fn GetCurrentThread() -> HANDLE;
    pub fn GetCurrentThreadId() -> DWORD;
    pub fn GetTickCount() -> DWORD;
    pub fn SetThreadExecutionState(flags: DWORD) -> DWORD;
    pub fn GetExitCodeProcess(h: HANDLE, code: *mut DWORD) -> BOOL;
    pub fn LoadLibraryW(path: *const u16) -> HINSTANCE;
    pub fn GetProcAddress(h: HINSTANCE, name: *const u8) -> *const c_void;
    pub fn FreeLibrary(h: HINSTANCE) -> BOOL;
    pub fn CreateFileW(
        name: *const u16, access: DWORD, share: DWORD, security: *mut c_void,
        disposition: DWORD, flags: DWORD, template: HANDLE,
    ) -> HANDLE;
    pub fn DeviceIoControl(
        h: HANDLE, code: DWORD, in_buf: *const c_void, in_len: DWORD,
        out_buf: *mut c_void, out_len: DWORD, returned: *mut DWORD, overlapped: *mut c_void,
    ) -> BOOL;
}

#[link(name = "shell32")]
extern "system" {
    pub fn ShellExecuteExW(info: *mut SHELLEXECUTEINFOW) -> BOOL;
}

// === WP-F: Tester process launch/stop bindings (append-only at end) ===
#[allow(dead_code)]
pub const WM_CLOSE: UINT = 0x0010;
#[allow(dead_code)]
pub const STARTF_USESHOWWINDOW: DWORD = 0x0000_0001;
#[allow(dead_code)]
pub const INFINITE: DWORD = 0xFFFF_FFFF;

#[link(name = "user32")]
extern "system" {
    pub fn FindWindowW(class_name: *const u16, window_name: *const u16) -> HWND;
}

#[link(name = "kernel32")]
extern "system" {
    pub fn TerminateProcess(h: HANDLE, exit_code: UINT) -> BOOL;
}

// === WP-B: GDI text clipping for the confirm-dialog overlay (append-only at end) ===
#[link(name = "gdi32")]
extern "system" {
    /// Excludes a rectangle from the clipping region (`RGN_DIFF` = 4 on success, 1 = empty).
    pub fn ExcludeClipRect(hdc: HDC, left: i32, top: i32, right: i32, bottom: i32) -> i32;
    /// `hrgn = 0` resets the clipping region to the full client area.
    pub fn SelectClipRgn(hdc: HDC, hrgn: isize) -> i32;
}

#[allow(dead_code)]
pub const CREATE_NO_WINDOW: DWORD = 0x0800_0000;

#[link(name = "kernel32")]
extern "system" {
    pub fn GetEnvironmentStringsW() -> *mut u16;
    pub fn FreeEnvironmentStringsW(block: *mut u16) -> BOOL;
}

#[allow(dead_code)]
pub const DUPLICATE_SAME_ACCESS: DWORD = 0x0000_0002;

#[link(name = "kernel32")]
extern "system" {
    pub fn GetCurrentProcess() -> HANDLE;
    pub fn DuplicateHandle(
        src_process: HANDLE, src_handle: HANDLE, dst_process: HANDLE,
        dst_handle: *mut HANDLE, access: DWORD, inherit: BOOL, options: DWORD,
    ) -> BOOL;
}

#[allow(dead_code)]
pub const CREATE_UNICODE_ENVIRONMENT: DWORD = 0x0000_0400;

// === WP-E: mirror discovery + PrintWindow capture + mirror window (append-only at end) ===

#[link(name = "user32")]
extern "system" {
    pub fn EnumWindows(
        lpEnumFunc: extern "system" fn(HWND, LPARAM) -> BOOL,
        lParam: LPARAM,
    ) -> BOOL;
    pub fn IsIconic(hwnd: HWND) -> BOOL;
    pub fn GetWindowThreadProcessId(hwnd: HWND, pid: *mut DWORD) -> DWORD;
    pub fn GetWindowDisplayAffinity(hwnd: HWND, affinity: *mut DWORD) -> BOOL;
    pub fn SetWindowDisplayAffinity(hwnd: HWND, affinity: DWORD) -> BOOL;
    pub fn GetWindowTextW(hwnd: HWND, buf: *mut u16, max_count: i32) -> i32;
    pub fn GetClassNameW(hwnd: HWND, buf: *mut u16, max_count: i32) -> i32;
    pub fn PrintWindow(hwnd: HWND, hdc: HDC, flags: UINT) -> BOOL;
    pub fn SetLayeredWindowAttributes(hwnd: HWND, key: DWORD, alpha: u8, flags: DWORD) -> BOOL;
    pub fn PeekMessageW(msg: *mut MSG, hwnd: HWND, min: UINT, max: UINT, remove: UINT) -> BOOL;
}

#[link(name = "kernel32")]
extern "system" {
    pub fn OpenProcess(access: DWORD, inherit: BOOL, pid: DWORD) -> HANDLE;
    pub fn QueryFullProcessImageNameW(
        process: HANDLE,
        flags: DWORD,
        exe_name: *mut u16,
        size: *mut DWORD,
    ) -> BOOL;
}

#[link(name = "dwmapi")]
extern "system" {
    pub fn DwmGetWindowAttribute(
        hwnd: HWND,
        attr: DWORD,
        pv: *mut std::ffi::c_void,
        cb: DWORD,
    ) -> i32;
}

// ---------- WP-C: control named pipe, SDDL DACL, owner-drawn screenshot capture ----------

pub const PIPE_ACCESS_DUPLEX: DWORD = 0x0000_0003;
pub const PIPE_TYPE_BYTE: DWORD = 0x0000_0000;
pub const PIPE_READMODE_BYTE: DWORD = 0x0000_0000;
pub const PIPE_WAIT: DWORD = 0x0000_0000;
pub const PIPE_REJECT_REMOTE_CLIENTS: DWORD = 0x0000_0008;
pub const PIPE_UNLIMITED_INSTANCES: DWORD = 255;
pub const ERROR_PIPE_CONNECTED: DWORD = 535;
pub const ERROR_PIPE_BUSY: DWORD = 231;
pub const ERROR_BROKEN_PIPE: DWORD = 109;
pub const ERROR_NO_DATA: DWORD = 232;
pub const ERROR_FILE_NOT_FOUND: DWORD = 2;
pub const TOKEN_QUERY: DWORD = 0x0008;
pub const TOKEN_USER_CLASS: DWORD = 1;
pub const SDDL_REVISION_1: DWORD = 1;
pub const FILE_ATTRIBUTE_DIRECTORY: DWORD = 0x0000_0010;
pub const FILE_ATTRIBUTE_REPARSE_POINT: DWORD = 0x0000_0400;
pub const INVALID_FILE_ATTRIBUTES: DWORD = 0xFFFF_FFFF;
pub const BI_RGB_MODE: DWORD = 0;
pub const FILE_GENERIC_OPEN_RW: DWORD = 0xC000_0000;

#[repr(C)]
pub struct SECURITY_ATTRIBUTES {
    pub nLength: DWORD,
    pub lpSecurityDescriptor: *mut c_void,
    pub bInheritHandle: BOOL,
}

#[repr(C)]
pub struct SID_AND_ATTRIBUTES {
    pub Sid: *mut c_void,
    pub Attributes: DWORD,
}

#[repr(C)]
pub struct TOKEN_USER {
    pub User: SID_AND_ATTRIBUTES,
}

#[link(name = "kernel32")]
extern "system" {
    pub fn CreateNamedPipeW(
        name: *const u16,
        open_mode: DWORD,
        pipe_mode: DWORD,
        max_instances: DWORD,
        out_buf: DWORD,
        in_buf: DWORD,
        timeout: DWORD,
        sa: *mut c_void,
    ) -> HANDLE;
    pub fn ConnectNamedPipe(h: HANDLE, overlapped: *mut c_void) -> BOOL;
    pub fn DisconnectNamedPipe(h: HANDLE) -> BOOL;
    pub fn ReadFile(h: HANDLE, buf: *mut c_void, n: DWORD, read: *mut DWORD, ov: *mut c_void) -> BOOL;
    pub fn WriteFile(h: HANDLE, buf: *const c_void, n: DWORD, written: *mut DWORD, ov: *mut c_void) -> BOOL;
    pub fn FlushFileBuffers(h: HANDLE) -> BOOL;
    pub fn GetNamedPipeClientProcessId(h: HANDLE, pid: *mut u32) -> BOOL;
    pub fn GetCurrentProcessId() -> DWORD;
    pub fn GetTempPathW(n: DWORD, buf: *mut u16) -> DWORD;
    pub fn GetCurrentDirectoryW(n: DWORD, buf: *mut u16) -> DWORD;
    pub fn GetFileAttributesW(path: *const u16) -> DWORD;
    pub fn LocalFree(h: *mut c_void) -> *mut c_void;
}

#[link(name = "user32")]
extern "system" {
    pub fn GetDC(hwnd: HWND) -> HDC;
}

#[link(name = "advapi32")]
extern "system" {
    pub fn RegDeleteValueW(hkey: HKEY, name: *const u16) -> i32;
    pub fn OpenProcessToken(process: HANDLE, access: DWORD, token: *mut HANDLE) -> BOOL;
    pub fn GetTokenInformation(
        token: HANDLE,
        class: DWORD,
        info: *mut c_void,
        len: DWORD,
        ret_len: *mut DWORD,
    ) -> BOOL;
    pub fn ConvertSidToStringSidW(sid: *mut c_void, out: *mut *mut u16) -> BOOL;
    pub fn ConvertStringSecurityDescriptorToSecurityDescriptorW(
        sddl: *const u16,
        revision: DWORD,
        sd: *mut *mut c_void,
        size: *mut DWORD,
    ) -> BOOL;
}
