//! Direct Win32 (user32 / kernel32 / gdi32 / advapi32 / gdiplus) FFI bindings
//! for SkyUltraTester. No third-party crates; every symbol is declared by hand
//! for the Windows x64 ABI (`extern "system"`).

#![allow(non_snake_case, dead_code, clippy::too_many_arguments)]

use std::ffi::c_void;
use std::ptr;

pub type Handle = isize;
pub type Hwnd = isize;
pub type Hdc = isize;
pub type Hinstance = isize;
pub type WndProc = unsafe extern "system" fn(Hwnd, u32, usize, isize) -> isize;
pub type HookProc = unsafe extern "system" fn(i32, usize, isize) -> isize;

pub const INVALID_HANDLE_VALUE: Handle = -1;
pub const HKEY_CURRENT_USER: Handle = 0x8000_0001u32 as i32 as isize;

// ---------------------------------------------------------------------------
// Structs
// ---------------------------------------------------------------------------

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct POINT {
    pub x: i32,
    pub y: i32,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct RECT {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl RECT {
    pub fn new(l: i32, t: i32, r: i32, b: i32) -> Self {
        Self { left: l, top: t, right: r, bottom: b }
    }
    pub fn width(&self) -> i32 {
        self.right - self.left
    }
    pub fn height(&self) -> i32 {
        self.bottom - self.top
    }
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct MSG {
    pub hwnd: Hwnd,
    pub message: u32,
    pub wParam: usize,
    pub lParam: isize,
    pub time: u32,
    pub pt: POINT,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct WNDCLASSEXW {
    pub cbSize: u32,
    pub style: u32,
    pub lpfnWndProc: usize,
    pub cbClsExtra: i32,
    pub cbWndExtra: i32,
    pub hInstance: Hinstance,
    pub hIcon: Handle,
    pub hCursor: Handle,
    pub hbrBackground: Handle,
    pub lpszMenuName: *const u16,
    pub lpszClassName: *const u16,
    pub hIconSm: Handle,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct PAINTSTRUCT {
    pub hdc: Hdc,
    pub fErase: i32,
    pub rcPaint: RECT,
    pub fRestore: i32,
    pub fIncUpdate: i32,
    pub rgbReserved: [u8; 32],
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
#[derive(Clone, Copy, Default)]
pub struct KBDLLHOOKSTRUCT {
    pub vkCode: u32,
    pub scanCode: u32,
    pub flags: u32,
    pub time: u32,
    pub dwExtraInfo: usize,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct RAWINPUTDEVICE {
    pub usUsagePage: u16,
    pub usUsage: u16,
    pub dwFlags: u32,
    pub hwndTarget: Hwnd,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct RAWINPUTHEADER {
    pub dwType: u32,
    pub dwSize: u32,
    pub hDevice: Handle,
    pub wParam: usize,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct RAWINPUT {
    pub header: RAWINPUTHEADER,
    pub data: [u8; 64],
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct STARTUPINFOW {
    pub cb: u32,
    pub lpReserved: *const u16,
    pub lpDesktop: *const u16,
    pub lpTitle: *const u16,
    pub dwX: u32,
    pub dwY: u32,
    pub dwXSize: u32,
    pub dwYSize: u32,
    pub dwXCountChars: u32,
    pub dwYCountChars: u32,
    pub dwFillAttribute: u32,
    pub dwFlags: u32,
    pub wShowWindow: u16,
    pub cbReserved2: u16,
    pub lpReserved2: *const u8,
    pub hStdInput: Handle,
    pub hStdOutput: Handle,
    pub hStdError: Handle,
}

impl Default for STARTUPINFOW {
    fn default() -> Self {
        Self {
            cb: std::mem::size_of::<STARTUPINFOW>() as u32,
            lpReserved: ptr::null(),
            lpDesktop: ptr::null(),
            lpTitle: ptr::null(),
            dwX: 0,
            dwY: 0,
            dwXSize: 0,
            dwYSize: 0,
            dwXCountChars: 0,
            dwYCountChars: 0,
            dwFillAttribute: 0,
            dwFlags: 0,
            wShowWindow: 0,
            cbReserved2: 0,
            lpReserved2: ptr::null(),
            hStdInput: 0,
            hStdOutput: 0,
            hStdError: 0,
        }
    }
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct PROCESS_INFORMATION {
    pub hProcess: Handle,
    pub hThread: Handle,
    pub dwProcessId: u32,
    pub dwThreadId: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct MOUSEINPUT {
    pub dx: i32,
    pub dy: i32,
    pub mouseData: u32,
    pub dwFlags: u32,
    pub time: u32,
    pub dwExtraInfo: usize,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct KEYBDINPUT {
    pub wVk: u16,
    pub wScan: u16,
    pub dwFlags: u32,
    pub time: u32,
    pub dwExtraInfo: usize,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub union INPUT_UNION {
    pub mi: MOUSEINPUT,
    pub ki: KEYBDINPUT,
    pub _pad: [u64; 4],
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct INPUT {
    pub r#type: u32,
    pub u: INPUT_UNION,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct BITMAPINFOHEADER {
    pub biSize: u32,
    pub biWidth: i32,
    pub biHeight: i32,
    pub biPlanes: u16,
    pub biBitCount: u16,
    pub biCompression: u32,
    pub biSizeImage: u32,
    pub biXPelsPerMeter: i32,
    pub biYPelsPerMeter: i32,
    pub biClrUsed: u32,
    pub biClrImportant: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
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
#[derive(Clone, Copy)]
pub struct GdiplusStartupInput {
    pub GdiplusVersion: u32,
    pub DebugEventCallback: usize,
    pub SuppressBackgroundThread: i32,
    pub SuppressExternalCodecs: i32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct GUID {
    pub data1: u32,
    pub data2: u16,
    pub data3: u16,
    pub data4: [u8; 8],
}

/// PNG encoder CLSID `{557CF406-1A04-11D3-9A73-0000F81EF32E}`.
pub const CLSID_PNG: GUID = GUID {
    data1: 0x557CF406,
    data2: 0x1A04,
    data3: 0x11D3,
    data4: [0x9A, 0x73, 0x00, 0x00, 0xF8, 0x1E, 0xF3, 0x2E],
};

// ---------------------------------------------------------------------------
// Constants
// ---------------------------------------------------------------------------

pub const WS_OVERLAPPED: u32 = 0x0000_0000;
pub const WS_CAPTION: u32 = 0x00C0_0000;
pub const WS_SYSMENU: u32 = 0x0008_0000;
pub const WS_MINIMIZEBOX: u32 = 0x0002_0000;
pub const WS_THICKFRAME: u32 = 0x0004_0000;
pub const WS_VISIBLE: u32 = 0x1000_0000;
pub const WS_CHILD: u32 = 0x4000_0000;
pub const WS_EX_CLIENTEDGE: u32 = 0x0000_0200;
pub const ES_AUTOHSCROLL: u32 = 0x0080;
pub const ES_NOHIDESEL: u32 = 0x0100;

pub const GWLP_WNDPROC: i32 = -4;

pub const SW_SHOWNOACTIVATE: i32 = 4;
pub const SW_SHOWNORMAL: i32 = 1;

pub const WDA_NONE: u32 = 0x0000_0000;
pub const WDA_EXCLUDEFROMCAPTURE: u32 = 0x0000_0011;

pub const RIDEV_INPUTSINK: u32 = 0x0000_0100;
pub const RID_INPUT: u32 = 0x1000_0003;
pub const RIM_TYPEMOUSE: u32 = 0;
pub const RIM_TYPEKEYBOARD: u32 = 1;

pub const WH_KEYBOARD_LL: i32 = 13;
pub const WH_MOUSE_LL: i32 = 14;
pub const HC_ACTION: i32 = 0;

pub const LLMHF_INJECTED: u32 = 0x0000_0001;
pub const LLMHF_LOWER_IL_INJECTED: u32 = 0x0000_0002;
pub const LLKHF_INJECTED: u32 = 0x0000_0010;
pub const LLKHF_LOWER_IL_INJECTED: u32 = 0x0000_0002;

pub const WM_NULL: u32 = 0x0000;
pub const WM_CREATE: u32 = 0x0001;
pub const WM_DESTROY: u32 = 0x0002;
pub const WM_MOVE: u32 = 0x0003;
pub const WM_SIZE: u32 = 0x0005;
pub const WM_ACTIVATE: u32 = 0x0006;
pub const WM_SETFOCUS: u32 = 0x0007;
pub const WM_KILLFOCUS: u32 = 0x0008;
pub const WM_PAINT: u32 = 0x000F;
pub const WM_CLOSE: u32 = 0x0010;
pub const WM_QUIT: u32 = 0x0012;
pub const WM_ERASEBKGND: u32 = 0x0014;
pub const WM_SETCURSOR: u32 = 0x0020;
pub const WM_GETMINMAXINFO: u32 = 0x0024;
pub const WM_DRAWITEM: u32 = 0x002B;
pub const WM_MOUSEMOVE_MSG: u32 = 0x0200;
pub const WM_LBUTTONDOWN: u32 = 0x0201;
pub const WM_LBUTTONUP: u32 = 0x0202;
pub const WM_LBUTTONDBLCLK: u32 = 0x0203;
pub const WM_RBUTTONDOWN: u32 = 0x0204;
pub const WM_MOUSEWHEEL: u32 = 0x020A;
pub const WM_SYSKEYDOWN: u32 = 0x0104;
pub const WM_SYSKEYUP: u32 = 0x0105;
pub const WM_KEYDOWN: u32 = 0x0100;
pub const WM_KEYUP: u32 = 0x0101;
pub const WM_CHAR: u32 = 0x0102;
pub const WM_COMMAND: u32 = 0x0111;
pub const WM_TIMER: u32 = 0x0113;
pub const WM_CTLCOLOREDIT: u32 = 0x0133;
pub const WM_CAPTURECHANGED: u32 = 0x0215;
pub const WM_INPUT: u32 = 0x00FF;
pub const EN_CHANGE: u32 = 0x0300;
pub const EN_SETFOCUS: u32 = 0x0100;
pub const EN_KILLFOCUS: u32 = 0x0200;
pub const EM_SETCUEBANNER: u32 = 0x1501;
pub const EM_SETMARGINS: u32 = 0x00D3;
pub const EC_LEFTMARGIN: u32 = 0x0001;
pub const EC_RIGHTMARGIN: u32 = 0x0002;

pub const WM_APP: u32 = 0x8000;
pub const WM_APP_HOOK: u32 = WM_APP + 1;
pub const WM_APP_SHOT: u32 = WM_APP + 2;
pub const WM_APP_SEND: u32 = WM_APP + 3;
pub const WM_APP_SYNTH: u32 = WM_APP + 4;

pub const DT_TOP: u32 = 0x0000;
pub const DT_LEFT: u32 = 0x0000;
pub const DT_CENTER: u32 = 0x0001;
pub const DT_RIGHT: u32 = 0x0002;
pub const DT_VCENTER: u32 = 0x0004;
pub const DT_SINGLELINE: u32 = 0x0020;
pub const DT_WORDBREAK: u32 = 0x0010;
pub const DT_END_ELLIPSIS: u32 = 0x8000;
pub const DT_NOPREFIX: u32 = 0x0800;

pub const PS_SOLID: i32 = 0;
pub const NULL_BRUSH: i32 = 5;
pub const NULL_PEN: i32 = 8;
pub const WHITE_BRUSH: i32 = 0;
pub const COLOR_WINDOW: i32 = 5;
pub const TRANSPARENT: i32 = 1;
pub const OPAQUE: i32 = 2;

pub const SRCCOPY: u32 = 0x00CC_0020;
pub const CAPTUREBLT: u32 = 0x4000_0000;
pub const HALFTONE: i32 = 4;
pub const R2_COPYPEN: i32 = 13;

pub const IDC_ARROW: usize = 32512;
pub const CS_VREDRAW: u32 = 0x0001;
pub const CS_HREDRAW: u32 = 0x0002;

pub const SM_XVIRTUALSCREEN: i32 = 76;
pub const SM_YVIRTUALSCREEN: i32 = 77;
pub const SM_CXVIRTUALSCREEN: i32 = 78;
pub const SM_CYVIRTUALSCREEN: i32 = 79;
pub const SM_CXSCREEN: i32 = 0;
pub const SM_CYSCREEN: i32 = 1;
/// GetDeviceCaps indexes: physical desktop size.
pub const DESKTOPHORZRES: i32 = 118;
pub const DESKTOPVERTRES: i32 = 117;

pub const MOUSEEVENTF_MOVE: u32 = 0x0001;
pub const MOUSEEVENTF_ABSOLUTE: u32 = 0x8000;
pub const MOUSEEVENTF_LEFTDOWN: u32 = 0x0002;
pub const MOUSEEVENTF_LEFTUP: u32 = 0x0004;
pub const INPUT_MOUSE: u32 = 0;

pub const CF_UNICODETEXT: u32 = 13;
pub const GMEM_MOVEABLE: u32 = 0x0002;

pub const PROCESS_QUERY_LIMITED_INFORMATION: u32 = 0x1000;
pub const SYNCHRONIZE: u32 = 0x0010_0000;
pub const STILL_ACTIVE: u32 = 259;
pub const WAIT_OBJECT_0: u32 = 0;
pub const WAIT_TIMEOUT: u32 = 258;
pub const INFINITE: u32 = 0xFFFF_FFFF;

pub const ERROR_FILE_NOT_FOUND: u32 = 2;
pub const ERROR_ACCESS_DENIED: u32 = 5;
pub const ERROR_INVALID_HANDLE: u32 = 6;
pub const ERROR_ALREADY_EXISTS: u32 = 183;
pub const ERROR_PIPE_BUSY: u32 = 231;

pub const STARTF_USESHOWWINDOW: u32 = 0x0000_0001;
pub const CREATE_NO_WINDOW: u32 = 0x0800_0000;
pub const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
pub const RRF_RT_REG_SZ: u32 = 0x0000_0002;
pub const RRF_RT_REG_EXPAND_SZ: u32 = 0x0000_0004;

pub const SWP_NOSIZE: u32 = 0x0001;
pub const SWP_NOMOVE: u32 = 0x0002;
pub const SWP_NOZORDER: u32 = 0x0004;
pub const SWP_NOACTIVATE: u32 = 0x0010;

pub const WA_INACTIVE: usize = 0;
pub const WM_MOUSEACTIVATE: u32 = 0x0021;
pub const MA_NOACTIVATE: isize = 3;

// ---------------------------------------------------------------------------
// Externs
// ---------------------------------------------------------------------------

#[link(name = "user32")]
unsafe extern "system" {
    pub fn RegisterClassExW(wc: *const WNDCLASSEXW) -> u16;
    pub fn UnregisterClassW(class: *const u16, hinstance: Hinstance) -> i32;
    pub fn CreateWindowExW(
        ex_style: u32,
        class_name: *const u16,
        window_name: *const u16,
        style: u32,
        x: i32,
        y: i32,
        width: i32,
        height: i32,
        parent: Hwnd,
        menu: Handle,
        hinstance: Hinstance,
        param: *const c_void,
    ) -> Hwnd;
    pub fn DefWindowProcW(hwnd: Hwnd, msg: u32, wparam: usize, lparam: isize) -> isize;
    pub fn CallWindowProcW(prev: isize, hwnd: Hwnd, msg: u32, wparam: usize, lparam: isize) -> isize;
    pub fn ShowWindow(hwnd: Hwnd, cmd: i32) -> i32;
    pub fn UpdateWindow(hwnd: Hwnd) -> i32;
    pub fn DestroyWindow(hwnd: Hwnd) -> i32;
    pub fn PostQuitMessage(code: i32);
    pub fn GetMessageW(msg: *mut MSG, hwnd: Hwnd, min: u32, max: u32) -> i32;
    pub fn TranslateMessage(msg: *const MSG) -> i32;
    pub fn DispatchMessageW(msg: *const MSG) -> isize;
    pub fn PostMessageW(hwnd: Hwnd, msg: u32, wparam: usize, lparam: isize) -> i32;
    pub fn SendMessageW(hwnd: Hwnd, msg: u32, wparam: usize, lparam: isize) -> isize;
    pub fn PostThreadMessageW(thread_id: u32, msg: u32, wparam: usize, lparam: isize) -> i32;
    pub fn SetWindowTextW(hwnd: Hwnd, text: *const u16) -> i32;
    pub fn GetWindowTextW(hwnd: Hwnd, buf: *mut u16, max: i32) -> i32;
    pub fn GetWindowTextLengthW(hwnd: Hwnd) -> i32;
    pub fn SetWindowLongPtrW(hwnd: Hwnd, index: i32, value: isize) -> isize;
    pub fn GetWindowLongPtrW(hwnd: Hwnd, index: i32) -> isize;
    pub fn SetTimer(hwnd: Hwnd, id: usize, elapse: u32, func: usize) -> usize;
    pub fn KillTimer(hwnd: Hwnd, id: usize) -> i32;
    pub fn SetWindowDisplayAffinity(hwnd: Hwnd, affinity: u32) -> i32;
    pub fn GetWindowDisplayAffinity(hwnd: Hwnd, affinity: *mut u32) -> i32;
    pub fn RegisterRawInputDevices(devices: *const RAWINPUTDEVICE, count: u32, size: u32) -> i32;
    pub fn GetRawInputData(
        ri: Handle,
        command: u32,
        data: *mut c_void,
        size: *mut u32,
        header_size: u32,
    ) -> u32;
    pub fn SetWindowsHookExW(id_hook: i32, proc_: HookProc, hmod: Hinstance, thread_id: u32) -> Handle;
    pub fn UnhookWindowsHookEx(hook: Handle) -> i32;
    pub fn CallNextHookEx(hook: Handle, code: i32, wparam: usize, lparam: isize) -> isize;
    pub fn GetWindowRect(hwnd: Hwnd, rect: *mut RECT) -> i32;
    pub fn GetClientRect(hwnd: Hwnd, rect: *mut RECT) -> i32;
    pub fn ClientToScreen(hwnd: Hwnd, pt: *mut POINT) -> i32;
    pub fn ScreenToClient(hwnd: Hwnd, pt: *mut POINT) -> i32;
    pub fn GetCursorPos(pt: *mut POINT) -> i32;
    pub fn InvalidateRect(hwnd: Hwnd, rect: *const RECT, erase: i32) -> i32;
    pub fn BeginPaint(hwnd: Hwnd, ps: *mut PAINTSTRUCT) -> Hdc;
    pub fn EndPaint(hwnd: Hwnd, ps: *const PAINTSTRUCT) -> i32;
    pub fn GetDC(hwnd: Hwnd) -> Hdc;
    pub fn ReleaseDC(hwnd: Hwnd, hdc: Hdc) -> i32;
    pub fn DrawTextW(hdc: Hdc, text: *const u16, count: i32, rect: *mut RECT, format: u32) -> i32;
    pub fn FillRect(hdc: Hdc, rect: *const RECT, brush: Handle) -> i32;
    pub fn SetCursor(cursor: Handle) -> Handle;
    pub fn LoadCursorW(hinstance: Hinstance, name: *const u16) -> Handle;
    pub fn SetFocus(hwnd: Hwnd) -> Hwnd;
    pub fn GetFocus() -> Hwnd;
    pub fn IsWindowVisible(hwnd: Hwnd) -> i32;
    pub fn IsWindow(hwnd: Hwnd) -> i32;
    pub fn FindWindowW(class_name: *const u16, title: *const u16) -> Hwnd;
    pub fn GetSystemMetrics(index: i32) -> i32;
    pub fn SendInput(count: u32, inputs: *const INPUT, size: i32) -> u32;
    pub fn OpenClipboard(hwnd: Hwnd) -> i32;
    pub fn EmptyClipboard() -> i32;
    pub fn SetClipboardData(format: u32, mem: Handle) -> Handle;
    pub fn CloseClipboard() -> i32;
    pub fn GetClipboardData(format: u32) -> Handle;
    pub fn IsClipboardFormatAvailable(format: u32) -> i32;
    pub fn AdjustWindowRectEx(rect: *mut RECT, style: u32, menu: i32, ex_style: u32) -> i32;
    pub fn SetWindowPos(hwnd: Hwnd, after: Hwnd, x: i32, y: i32, cx: i32, cy: i32, flags: u32) -> i32;
    pub fn MoveWindow(hwnd: Hwnd, x: i32, y: i32, w: i32, h: i32, repaint: i32) -> i32;
    pub fn GetWindowThreadProcessId(hwnd: Hwnd, pid: *mut u32) -> u32;
    pub fn GetWindowLongW(hwnd: Hwnd, index: i32) -> i32;
    pub fn GetParent(hwnd: Hwnd) -> Hwnd;
    pub fn SetPropW(hwnd: Hwnd, name: *const u16, data: Handle) -> i32;
    pub fn GetPropW(hwnd: Hwnd, name: *const u16) -> Handle;
    pub fn RemovePropW(hwnd: Hwnd, name: *const u16) -> Handle;
    pub fn SetClassLongPtrW(hwnd: Hwnd, index: i32, value: isize) -> isize;
}

#[link(name = "kernel32")]
unsafe extern "system" {
    pub fn GetModuleHandleW(name: *const u16) -> Hinstance;
    pub fn GetModuleFileNameW(hmodule: Hinstance, buf: *mut u16, size: u32) -> u32;
    pub fn CreateProcessW(
        app_name: *const u16,
        cmd_line: *mut u16,
        proc_attr: *const c_void,
        thread_attr: *const c_void,
        inherit: i32,
        flags: u32,
        env: *const c_void,
        cwd: *const u16,
        startup: *const STARTUPINFOW,
        info: *mut PROCESS_INFORMATION,
    ) -> i32;
    pub fn WaitForSingleObject(handle: Handle, ms: u32) -> u32;
    pub fn GetExitCodeProcess(handle: Handle, code: *mut u32) -> i32;
    pub fn TerminateProcess(handle: Handle, code: u32) -> i32;
    pub fn CloseHandle(handle: Handle) -> i32;
    pub fn OpenProcess(access: u32, inherit: i32, pid: u32) -> Handle;
    pub fn CreateMutexW(attrs: *const c_void, initial: i32, name: *const u16) -> Handle;
    pub fn ReleaseMutex(handle: Handle) -> i32;
    pub fn GetLastError() -> u32;
    pub fn CreateFileW(
        file_name: *const u16,
        access: u32,
        share: u32,
        security: *const c_void,
        creation: u32,
        flags: u32,
        template: Handle,
    ) -> Handle;
    pub fn WaitNamedPipeW(name: *const u16, timeout: u32) -> i32;
    pub fn PeekNamedPipe(
        pipe: Handle,
        buffer: *mut c_void,
        size: u32,
        read: *mut u32,
        avail: *mut u32,
        left: *mut u32,
    ) -> i32;
    pub fn ReadFile(handle: Handle, buf: *mut c_void, n: u32, read: *mut u32, overlapped: *mut c_void) -> i32;
    pub fn WriteFile(handle: Handle, buf: *const c_void, n: u32, written: *mut u32, overlapped: *mut c_void) -> i32;
    pub fn GetLocalTime(st: *mut SYSTEMTIME);
    pub fn GetTickCount64() -> u64;
    pub fn GetCurrentProcessId() -> u32;
    pub fn GetCurrentThreadId() -> u32;
    pub fn Sleep(ms: u32);
    pub fn GetTempPathW(size: u32, buf: *mut u16) -> u32;
    pub fn GetEnvironmentVariableW(name: *const u16, buf: *mut u16, size: u32) -> u32;
    pub fn GetUserDefaultLocaleName(buf: *mut u16, size: i32) -> i32;
    pub fn GlobalAlloc(flags: u32, bytes: usize) -> Handle;
    pub fn GlobalLock(mem: Handle) -> *mut c_void;
    pub fn GlobalUnlock(mem: Handle) -> i32;
    pub fn GlobalFree(mem: Handle) -> Handle;
    pub fn LoadLibraryW(name: *const u16) -> Handle;
    pub fn GetProcAddress(module: Handle, name: *const u8) -> usize;
    pub fn FreeLibrary(module: Handle) -> i32;
    pub fn DeleteFileW(name: *const u16) -> i32;
}

#[link(name = "gdi32")]
unsafe extern "system" {
    pub fn CreateSolidBrush(color: u32) -> Handle;
    pub fn CreatePen(style: i32, width: i32, color: u32) -> Handle;
    pub fn CreateFontW(
        height: i32,
        width: i32,
        escapement: i32,
        orientation: i32,
        weight: i32,
        italic: u32,
        underline: u32,
        strike_out: u32,
        charset: u32,
        out_precision: u32,
        clip_precision: u32,
        quality: u32,
        pitch_and_family: u32,
        face: *const u16,
    ) -> Handle;
    pub fn SelectObject(hdc: Hdc, obj: Handle) -> Handle;
    pub fn DeleteObject(obj: Handle) -> i32;
    pub fn DeleteDC(hdc: Hdc) -> i32;
    pub fn GetStockObject(index: i32) -> Handle;
    pub fn SetTextColor(hdc: Hdc, color: u32) -> u32;
    pub fn SetBkColor(hdc: Hdc, color: u32) -> u32;
    pub fn SetBkMode(hdc: Hdc, mode: i32) -> i32;
    pub fn SetDCBrushColor(hdc: Hdc, color: u32) -> u32;
    pub fn SetROP2(hdc: Hdc, mode: i32) -> i32;
    pub fn CreateCompatibleDC(hdc: Hdc) -> Hdc;
    pub fn CreateCompatibleBitmap(hdc: Hdc, w: i32, h: i32) -> Handle;
    pub fn BitBlt(
        dest: Hdc,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        src: Hdc,
        sx: i32,
        sy: i32,
        rop: u32,
    ) -> i32;
    pub fn StretchBlt(
        dest: Hdc,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        src: Hdc,
        sx: i32,
        sy: i32,
        sw: i32,
        sh: i32,
        rop: u32,
    ) -> i32;
    pub fn SetStretchBltMode(hdc: Hdc, mode: i32) -> i32;
    pub fn RoundRect(hdc: Hdc, l: i32, t: i32, r: i32, b: i32, w: i32, h: i32) -> i32;
    pub fn Rectangle(hdc: Hdc, l: i32, t: i32, r: i32, b: i32) -> i32;
    pub fn Ellipse(hdc: Hdc, l: i32, t: i32, r: i32, b: i32) -> i32;
    pub fn MoveToEx(hdc: Hdc, x: i32, y: i32, old: *mut POINT) -> i32;
    pub fn LineTo(hdc: Hdc, x: i32, y: i32) -> i32;
    pub fn GetDeviceCaps(hdc: Hdc, index: i32) -> i32;
}

#[link(name = "advapi32")]
unsafe extern "system" {
    pub fn RegGetValueW(
        key: Handle,
        sub_key: *const u16,
        value: *const u16,
        flags: u32,
        value_type: *mut u32,
        data: *mut c_void,
        data_size: *mut u32,
    ) -> i32;
    pub fn RegCloseKey(key: Handle) -> i32;
}

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

/// NUL-terminated UTF-16 representation of `s` (panics never; invalid
/// surrogates are replaced by U+FFFD by the standard encoder).
pub fn to_wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Convert a NUL-terminated UTF-16 buffer to a String (lossy).
pub fn from_wide(buf: &[u16]) -> String {
    let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..end])
}

/// Read a string value from `HKCU\<subkey>`. Returns `None` on any error.
pub fn reg_read_hkcu_string(subkey: &str, value: &str) -> Option<String> {
    let sub = to_wide(subkey);
    let val = to_wide(value);
    let mut buf = vec![0u16; 1024];
    let mut size: u32 = (buf.len() * 2) as u32;
    let rc = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            sub.as_ptr(),
            val.as_ptr(),
            RRF_RT_REG_SZ | RRF_RT_REG_EXPAND_SZ,
            ptr::null_mut(),
            buf.as_mut_ptr() as *mut c_void,
            &mut size,
        )
    };
    if rc != 0 {
        return None;
    }
    let chars = ((size as usize) / 2).min(buf.len());
    let end = buf[..chars].iter().position(|&c| c == 0).unwrap_or(chars);
    if end == 0 {
        None
    } else {
        Some(String::from_utf16_lossy(&buf[..end]))
    }
}

/// `%LOCALAPPDATA%` (or empty string when unavailable).
pub fn env_var(name: &str) -> Option<String> {
    let wname = to_wide(name);
    let mut buf = vec![0u16; 1024];
    let n = unsafe { GetEnvironmentVariableW(wname.as_ptr(), buf.as_mut_ptr(), buf.len() as u32) };
    if n == 0 || n as usize >= buf.len() {
        None
    } else {
        Some(String::from_utf16_lossy(&buf[..n as usize]))
    }
}

/// Pack an `(r, g, b)` float triple into a Win32 `COLORREF` (0x00BBGGRR).
pub fn rgb_color(rgb: (f32, f32, f32)) -> u32 {
    fn c(v: f32) -> u32 {
        let n = (v.clamp(0.0, 1.0) * 255.0).round() as u32;
        n.min(255)
    }
    let (r, g, b) = rgb;
    (c(b) << 16) | (c(g) << 8) | c(r)
}

// ---------------------------------------------------------------------------
// Clipboard
// ---------------------------------------------------------------------------

/// Copy `text` to the Windows clipboard (CF_UNICODETEXT).
pub fn set_clipboard_text(text: &str) -> Result<(), String> {
    let wide = to_wide(text);
    unsafe {
        if OpenClipboard(0) == 0 {
            return Err(format!("OpenClipboard failed: error {}", GetLastError()));
        }
        let ok = (|| -> Result<(), String> {
            if EmptyClipboard() == 0 {
                return Err(format!("EmptyClipboard failed: error {}", GetLastError()));
            }
            let bytes = wide.len() * 2;
            let mem = GlobalAlloc(GMEM_MOVEABLE, bytes);
            if mem == 0 {
                return Err("GlobalAlloc failed".to_string());
            }
            let dst = GlobalLock(mem) as *mut u16;
            if dst.is_null() {
                GlobalFree(mem);
                return Err("GlobalLock failed".to_string());
            }
            ptr::copy_nonoverlapping(wide.as_ptr(), dst, wide.len());
            GlobalUnlock(mem);
            if SetClipboardData(CF_UNICODETEXT, mem) == 0 {
                let err = GetLastError();
                GlobalFree(mem);
                return Err(format!("SetClipboardData failed: error {}", err));
            }
            Ok(())
        })();
        CloseClipboard();
        ok
    }
}

// ---------------------------------------------------------------------------
// GDI+ (loaded dynamically from gdiplus.dll)
// ---------------------------------------------------------------------------

type FnStartup = unsafe extern "system" fn(*mut usize, *const GdiplusStartupInput, *mut c_void) -> i32;
type FnShutdown = unsafe extern "system" fn(usize);
type FnBitmapFromFile = unsafe extern "system" fn(*const u16, *mut *mut c_void) -> i32;
type FnBitmapFromHbitmap =
    unsafe extern "system" fn(Handle, Handle, *mut *mut c_void) -> i32;
type FnHbitmapFromBitmap =
    unsafe extern "system" fn(*mut c_void, *mut Handle, u32) -> i32;
type FnDisposeImage = unsafe extern "system" fn(*mut c_void) -> i32;
type FnSaveImageToFile =
    unsafe extern "system" fn(*mut c_void, *const u16, *const GUID, *const c_void) -> i32;
type FnGetImageWidth = unsafe extern "system" fn(*mut c_void, *mut u32) -> i32;
type FnGetImageHeight = unsafe extern "system" fn(*mut c_void, *mut u32) -> i32;

struct GdiplusFns {
    startup: FnStartup,
    shutdown: FnShutdown,
    bitmap_from_file: FnBitmapFromFile,
    bitmap_from_hbitmap: FnBitmapFromHbitmap,
    hbitmap_from_bitmap: FnHbitmapFromBitmap,
    dispose_image: FnDisposeImage,
    save_image_to_file: FnSaveImageToFile,
    get_image_width: FnGetImageWidth,
    get_image_height: FnGetImageHeight,
}

struct GdiplusLib {
    module: Handle,
    f: GdiplusFns,
}

impl Drop for GdiplusLib {
    fn drop(&mut self) {
        if self.module != 0 {
            unsafe {
                FreeLibrary(self.module);
            }
        }
    }
}

unsafe fn load_gdiplus() -> Option<GdiplusLib> {
    let module = LoadLibraryW(to_wide("gdiplus.dll").as_ptr());
    if module == 0 {
        return None;
    }
    unsafe fn sym<T: Copy>(module: Handle, name: &[u8]) -> Option<T> {
        let addr = GetProcAddress(module, name.as_ptr());
        if addr == 0 {
            return None;
        }
        Some(std::mem::transmute_copy::<usize, T>(&addr))
    }
    let lib = GdiplusLib {
        module,
        f: GdiplusFns {
            startup: sym(module, b"GdiplusStartup\0")?,
            shutdown: sym(module, b"GdiplusShutdown\0")?,
            bitmap_from_file: sym(module, b"GdipCreateBitmapFromFile\0")?,
            bitmap_from_hbitmap: sym(module, b"GdipCreateBitmapFromHBITMAP\0")?,
            hbitmap_from_bitmap: sym(module, b"GdipCreateHBITMAPFromBitmap\0")?,
            dispose_image: sym(module, b"GdipDisposeImage\0")?,
            save_image_to_file: sym(module, b"GdipSaveImageToFile\0")?,
            get_image_width: sym(module, b"GdipGetImageWidth\0")?,
            get_image_height: sym(module, b"GdipGetImageHeight\0")?,
        },
    };
    Some(lib)
}

fn gdiplus_start(lib: &GdiplusLib) -> Option<usize> {
    let input = GdiplusStartupInput {
        GdiplusVersion: 1,
        DebugEventCallback: 0,
        SuppressBackgroundThread: 0,
        SuppressExternalCodecs: 0,
    };
    let mut token: usize = 0;
    let status = unsafe { (lib.f.startup)(&mut token, &input, ptr::null_mut()) };
    if status == 0 {
        Some(token)
    } else {
        None
    }
}

pub struct LoadedBitmap {
    pub hbitmap: Handle,
    pub width: i32,
    pub height: i32,
}

/// Decode an image file (PNG / JPEG / BMP ...) into a GDI HBITMAP using GDI+.
pub fn gdiplus_load_image_file(path: &str) -> Result<LoadedBitmap, String> {
    let lib = unsafe { load_gdiplus() }.ok_or_else(|| "gdiplus.dll unavailable".to_string())?;
    let token = gdiplus_start(&lib).ok_or_else(|| "GdiplusStartup failed".to_string())?;
    let result = (|| -> Result<LoadedBitmap, String> {
        let wide = to_wide(path);
        let mut image: *mut c_void = ptr::null_mut();
        let rc = unsafe { (lib.f.bitmap_from_file)(wide.as_ptr(), &mut image) };
        if rc != 0 || image.is_null() {
            return Err(format!("GdipCreateBitmapFromFile failed (status {})", rc));
        }
        let mut w: u32 = 0;
        let mut h: u32 = 0;
        unsafe {
            (lib.f.get_image_width)(image, &mut w);
            (lib.f.get_image_height)(image, &mut h);
        }
        let mut hbitmap: Handle = 0;
        let rc2 = unsafe { (lib.f.hbitmap_from_bitmap)(image, &mut hbitmap, 0xFF00_0000) };
        unsafe {
            (lib.f.dispose_image)(image);
        }
        if rc2 != 0 || hbitmap == 0 {
            return Err(format!("GdipCreateHBITMAPFromBitmap failed (status {})", rc2));
        }
        Ok(LoadedBitmap { hbitmap, width: w as i32, height: h as i32 })
    })();
    unsafe {
        (lib.f.shutdown)(token);
    }
    result
}

/// Encode a GDI HBITMAP to a PNG file using GDI+.
pub fn gdiplus_save_hbitmap_png(hbitmap: Handle, path: &str) -> Result<(), String> {
    let lib = unsafe { load_gdiplus() }.ok_or_else(|| "gdiplus.dll unavailable".to_string())?;
    let token = gdiplus_start(&lib).ok_or_else(|| "GdiplusStartup failed".to_string())?;
    let result = (|| -> Result<(), String> {
        let mut image: *mut c_void = ptr::null_mut();
        let rc = unsafe { (lib.f.bitmap_from_hbitmap)(hbitmap, 0, &mut image) };
        if rc != 0 || image.is_null() {
            return Err(format!("GdipCreateBitmapFromHBITMAP failed (status {})", rc));
        }
        let wide = to_wide(path);
        let rc2 = unsafe {
            (lib.f.save_image_to_file)(image, wide.as_ptr(), &CLSID_PNG, ptr::null())
        };
        unsafe {
            (lib.f.dispose_image)(image);
        }
        if rc2 != 0 {
            return Err(format!("GdipSaveImageToFile failed (status {})", rc2));
        }
        Ok(())
    })();
    unsafe {
        (lib.f.shutdown)(token);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn to_wide_is_nul_terminated() {
        let w = to_wide("ab");
        assert_eq!(w, vec![97, 98, 0]);
        assert_eq!(from_wide(&w), "ab");
        assert_eq!(from_wide(&[0x4F60, 0x597D, 0]), "你好");
    }

    #[test]
    fn struct_sizes_match_win64_abi() {
        assert_eq!(std::mem::size_of::<WNDCLASSEXW>(), 80);
        assert_eq!(std::mem::size_of::<MSG>(), 48);
        assert_eq!(std::mem::size_of::<RECT>(), 16);
        assert_eq!(std::mem::size_of::<PAINTSTRUCT>(), 72);
        assert_eq!(std::mem::size_of::<MSLLHOOKSTRUCT>(), 32);
        assert_eq!(std::mem::size_of::<KBDLLHOOKSTRUCT>(), 24);
        assert_eq!(std::mem::size_of::<RAWINPUTDEVICE>(), 16);
        assert_eq!(std::mem::size_of::<RAWINPUTHEADER>(), 24);
        assert_eq!(std::mem::size_of::<STARTUPINFOW>(), 104);
        assert_eq!(std::mem::size_of::<PROCESS_INFORMATION>(), 24);
        assert_eq!(std::mem::size_of::<INPUT>(), 40);
        assert_eq!(std::mem::size_of::<MOUSEINPUT>(), 32);
        assert_eq!(std::mem::size_of::<GdiplusStartupInput>(), 24);
        assert_eq!(std::mem::size_of::<BITMAPINFOHEADER>(), 40);
    }

    #[test]
    fn rgb_color_is_colorref() {
        assert_eq!(rgb_color((1.0, 0.0, 0.0)), 0x0000_00FF);
        assert_eq!(rgb_color((0.0, 1.0, 0.0)), 0x0000_FF00);
        assert_eq!(rgb_color((0.0, 0.0, 1.0)), 0x00FF_0000);
        assert_eq!(rgb_color((0.0, 0.0, 0.0)), 0);
    }

    #[test]
    fn png_clsid_bytes() {
        assert_eq!(CLSID_PNG.data4[0], 0x9A);
        assert_eq!(CLSID_PNG.data4[4], 0xF8);
        assert_eq!(CLSID_PNG.data4[5], 0x1E);
        assert_eq!(CLSID_PNG.data1, 0x557CF406);
    }

    #[test]
    fn gdiplus_library_loads() {
        let lib = unsafe { load_gdiplus() };
        assert!(lib.is_some(), "gdiplus.dll should be available on Windows");
    }
}
