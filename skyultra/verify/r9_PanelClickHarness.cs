// r9_PanelClickHarness.cs - R9 verification harness: real left-click on the SkyUltra panel.
// Finds the SkyUltraPanel window of a given pid, moves the real cursor to a
// panel-relative LOGICAL point, checks the cursor is over OUR panel window, then
// injects ONE left button down/up through the Interception driver (hardware-level
// stroke, not SendInput), and reports whether the panel is still visible.
// No keyboard stroke is ever sent.
//
// Build: MSYS_NO_PATHCONV=1 /c/Windows/Microsoft.NET/Framework64/v4.0.30319/csc.exe \
//   -nologo -platform:x64 -optimize+ -out:<tmp>\r9_PanelClickHarness.exe \
//   D:\Programming\Code\SkyUltra\skyultra\verify\r9_PanelClickHarness.cs
using System;
using System.Collections.Generic;
using System.Drawing;
using System.IO;
using System.Runtime.InteropServices;
using System.Text;
using System.Windows.Forms;

static class R9Click
{
    [StructLayout(LayoutKind.Sequential)]
    struct POINT { public int X; public int Y; }

    [StructLayout(LayoutKind.Sequential)]
    struct RECT { public int Left, Top, Right, Bottom; }

    [StructLayout(LayoutKind.Sequential)]
    struct InterceptionMouseStroke
    {
        public ushort State;
        public ushort Flags;
        public short Rolling;
        public int X;
        public int Y;
        public uint Information;
    }

    delegate bool EnumProc(IntPtr h, IntPtr l);

    [UnmanagedFunctionPointer(CallingConvention.Cdecl)] delegate IntPtr CreateContextDelegate();
    [UnmanagedFunctionPointer(CallingConvention.Cdecl)] delegate void DestroyContextDelegate(IntPtr context);
    [UnmanagedFunctionPointer(CallingConvention.Cdecl)] delegate int IsDeviceDelegate(int device);
    [UnmanagedFunctionPointer(CallingConvention.Cdecl)] delegate int SendMouseDelegate(IntPtr context, int device, ref InterceptionMouseStroke stroke, uint nstroke);
    [UnmanagedFunctionPointer(CallingConvention.Cdecl)] delegate uint GetHardwareIdDelegate(IntPtr context, int device, IntPtr buffer, uint bufferSize);

    [DllImport("user32.dll")] static extern bool EnumWindows(EnumProc cb, IntPtr l);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetClassNameW(IntPtr h, StringBuilder sb, int n);
    [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
    [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h);
    [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr h, out RECT r);
    [DllImport("user32.dll")] static extern bool SetCursorPos(int x, int y);
    [DllImport("user32.dll")] static extern bool GetCursorPos(out POINT p);
    [DllImport("user32.dll")] static extern bool GetPhysicalCursorPos(out POINT p);
    [DllImport("user32.dll")] static extern IntPtr WindowFromPoint(POINT p);
    [DllImport("user32.dll")] static extern int GetSystemMetrics(int idx);
    [DllImport("kernel32.dll", CharSet = CharSet.Unicode)] static extern IntPtr LoadLibraryW(string path);
    [DllImport("kernel32.dll")] static extern IntPtr GetProcAddress(IntPtr mod, string name);
    [DllImport("kernel32.dll")] static extern bool FreeLibrary(IntPtr mod);

    static StreamWriter _log;
    static readonly DateTime _t0 = DateTime.Now;
    static readonly object _lock = new object();

    static void L(string s)
    {
        lock (_lock)
        {
            if (_log != null)
            {
                _log.WriteLine("[{0,5:F0}ms] {1}", (DateTime.Now - _t0).TotalMilliseconds, s);
                _log.Flush();
            }
            Console.WriteLine(s);
        }
    }

    static IntPtr FindPanel(uint wantPid)
    {
        IntPtr found = IntPtr.Zero;
        EnumWindows(delegate(IntPtr h, IntPtr l)
        {
            uint pid;
            GetWindowThreadProcessId(h, out pid);
            if (pid != wantPid) return true;
            StringBuilder sb = new StringBuilder(64);
            GetClassNameW(h, sb, 64);
            if (sb.ToString() == "SkyUltraPanel") { found = h; return false; }
            return true;
        }, IntPtr.Zero);
        return found;
    }

    static string GetHwid(GetHardwareIdDelegate fn, IntPtr ctx, int device)
    {
        const int byteLen = 1024;
        IntPtr buf = Marshal.AllocHGlobal(byteLen);
        try
        {
            uint written = fn(ctx, device, buf, (uint)byteLen);
            if (written == 0) return "";
            int chars = (int)(Math.Min(written, (uint)byteLen) / 2u);
            string s = Marshal.PtrToStringUni(buf, chars);
            int nul = s.IndexOf('\0');
            return nul >= 0 ? s.Substring(0, nul) : s;
        }
        finally { Marshal.FreeHGlobal(buf); }
    }

    /// Own topmost helper window for the safe outside-click test: click lands on OUR
    /// window (never on another program), and the panel hook must treat it as outside.
    class Decoy : Form
    {
        public int GotDown, GotUp;
        protected override void OnMouseDown(MouseEventArgs e) { GotDown++; }
        protected override void OnMouseUp(MouseEventArgs e) { GotUp++; }
    }

    [STAThread]
    static int Main(string[] args)
    {
        uint pid = 0;
        int dx = 0, dy = 0;
        string outPath = "", dllPath = "";
        bool dry = false, ownOut = false;
        for (int i = 0; i < args.Length; i++)
        {
            if (args[i] == "--pid" && i + 1 < args.Length) pid = uint.Parse(args[++i]);
            else if (args[i] == "--dx" && i + 1 < args.Length) dx = int.Parse(args[++i]);
            else if (args[i] == "--dy" && i + 1 < args.Length) dy = int.Parse(args[++i]);
            else if (args[i] == "--out" && i + 1 < args.Length) outPath = args[++i];
            else if (args[i] == "--dll" && i + 1 < args.Length) dllPath = args[++i];
            else if (args[i] == "--dry") dry = true;
            else if (args[i] == "--ownout") ownOut = true;
        }
        if (outPath.Length > 0) _log = new StreamWriter(outPath, false, new UTF8Encoding(false));
        try
        {
            L(string.Format("R9CLICK start pid={0} rel=({1},{2}) dry={3}", pid, dx, dy, dry));
            int sx = GetSystemMetrics(0), sy = GetSystemMetrics(1);
            L(string.Format("HARNESS sm_cxscreen={0} sm_cyscreen={1} (2560 => dpi-unaware virtualized logical)", sx, sy));

            IntPtr panel = FindPanel(pid);
            if (panel == IntPtr.Zero) { L("ABORT: panel window not found for pid"); return 2; }
            RECT r;
            if (!GetWindowRect(panel, out r)) { L("ABORT: GetWindowRect failed"); return 2; }
            int w = r.Right - r.Left, h = r.Bottom - r.Top;
            bool vis = IsWindowVisible(panel);
            L(string.Format("PANEL hwnd=0x{0:X} visible={1} rect_logical=({2},{3},{4},{5}) size={6}x{7}",
                panel.ToInt64(), vis, r.Left, r.Top, r.Right, r.Bottom, w, h));
            if (!vis) { L("ABORT: panel not visible"); return 2; }

            int tx, ty;
            IntPtr decoyHwnd = IntPtr.Zero;
            Decoy decoy = null;
            if (ownOut)
            {
                // Outside-click test: click lands on OUR own topmost window at logical
                // (300,300)-(480,420), never on another program's window.
                decoy = new Decoy();
                decoy.FormBorderStyle = FormBorderStyle.None;
                decoy.StartPosition = FormStartPosition.Manual;
                decoy.TopMost = true;
                decoy.ShowInTaskbar = false;
                decoy.Location = new Point(300, 300);
                decoy.Size = new Size(180, 120);
                decoy.Show();
                Application.DoEvents();
                decoyHwnd = decoy.Handle;
                tx = 300 + 90; ty = 300 + 60;
                L(string.Format("DECOY own topmost window hwnd=0x{0:X} logical=(300,300)-(480,420) target logical=({1},{2})",
                    decoyHwnd.ToInt64(), tx, ty));
            }
            else
            {
                if (dx < 0 || dx >= w || dy < 0 || dy >= h) { L("ABORT: rel point outside panel rect"); return 2; }
                tx = r.Left + dx; ty = r.Top + dy;
                L(string.Format("TARGET rel=({0},{1}) logical=({2},{3})", dx, dy, tx, ty));
            }
            if (!dry)
            {
                if (!SetCursorPos(tx, ty)) { L("ABORT: SetCursorPos failed err=" + Marshal.GetLastWin32Error()); return 2; }
                System.Threading.Thread.Sleep(120);
            }
            POINT cur, phys;
            GetCursorPos(out cur);
            GetPhysicalCursorPos(out phys);
            L(string.Format("CURSOR logical=({0},{1}) physical=({2},{3})", cur.X, cur.Y, phys.X, phys.Y));

            POINT pLog; pLog.X = tx; pLog.Y = ty;
            IntPtr wfpLog = WindowFromPoint(pLog);
            POINT pPhys; pPhys.X = phys.X; pPhys.Y = phys.Y;
            IntPtr wfpPhys = WindowFromPoint(pPhys);
            bool onLog = wfpLog == panel;
            bool onPhys = wfpPhys == panel;
            L(string.Format("WFP logical_pt->0x{0:X} match_panel={1}; physical_pt->0x{2:X} match_panel={3}",
                wfpLog.ToInt64(), onLog, wfpPhys.ToInt64(), onPhys));
            if (ownOut)
            {
                bool decoyHit = wfpLog == decoyHwnd || wfpPhys == decoyHwnd;
                L(string.Format("WFP decoy_match={0} (logical={1} physical={2})", decoyHit, wfpLog == decoyHwnd, wfpPhys == decoyHwnd));
                if (!decoyHit || onLog || onPhys) { L("ABORT: cursor is not over our own decoy window"); return 3; }
            }
            else if (!onLog && !onPhys) { L("ABORT: cursor is NOT over our panel window; not injecting"); return 3; }
            if (dry) { L("DRY end (no click injected)"); return 0; }

            if (dllPath.Length == 0 || !File.Exists(dllPath)) { L("ABORT: interception dll missing: " + dllPath); return 2; }
            IntPtr mod = LoadLibraryW(dllPath);
            if (mod == IntPtr.Zero) { L("ABORT: LoadLibraryW failed err=" + Marshal.GetLastWin32Error()); return 2; }
            IntPtr ctx = IntPtr.Zero;
            DestroyContextDelegate destroy = null;
            try
            {
                IntPtr pCreate = GetProcAddress(mod, "interception_create_context");
                IntPtr pDestroy = GetProcAddress(mod, "interception_destroy_context");
                IntPtr pIsKbd = GetProcAddress(mod, "interception_is_keyboard");
                IntPtr pIsMouse = GetProcAddress(mod, "interception_is_mouse");
                IntPtr pSend = GetProcAddress(mod, "interception_send");
                IntPtr pHwId = GetProcAddress(mod, "interception_get_hardware_id");
                if (pCreate == IntPtr.Zero || pDestroy == IntPtr.Zero || pIsKbd == IntPtr.Zero ||
                    pIsMouse == IntPtr.Zero || pSend == IntPtr.Zero || pHwId == IntPtr.Zero)
                { L("ABORT: interception exports missing"); return 2; }
                CreateContextDelegate create = (CreateContextDelegate)Marshal.GetDelegateForFunctionPointer(pCreate, typeof(CreateContextDelegate));
                destroy = (DestroyContextDelegate)Marshal.GetDelegateForFunctionPointer(pDestroy, typeof(DestroyContextDelegate));
                IsDeviceDelegate isKbd = (IsDeviceDelegate)Marshal.GetDelegateForFunctionPointer(pIsKbd, typeof(IsDeviceDelegate));
                IsDeviceDelegate isMouse = (IsDeviceDelegate)Marshal.GetDelegateForFunctionPointer(pIsMouse, typeof(IsDeviceDelegate));
                SendMouseDelegate sendMouse = (SendMouseDelegate)Marshal.GetDelegateForFunctionPointer(pSend, typeof(SendMouseDelegate));
                GetHardwareIdDelegate getHwid = (GetHardwareIdDelegate)Marshal.GetDelegateForFunctionPointer(pHwId, typeof(GetHardwareIdDelegate));
                ctx = create();
                if (ctx == IntPtr.Zero || ctx == new IntPtr(-1)) { L("ABORT: interception_create_context invalid"); return 2; }
                int mouseDev = 0;
                for (int d = 1; d <= 20; d++)
                {
                    string hw = GetHwid(getHwid, ctx, d);
                    if (isMouse(d) != 0 && hw.Length > 0 && mouseDev == 0) mouseDev = d;
                }
                if (mouseDev == 0) { L("ABORT: no mouse device found"); return 2; }
                L("INTERCEPTION ctx ok mouseDev=" + mouseDev + " (left button only, NO keyboard stroke)");
                InterceptionMouseStroke down = new InterceptionMouseStroke();
                down.State = 0x0001; down.Flags = 0; down.Rolling = 0; down.X = 0; down.Y = 0; down.Information = 0;
                int r1 = sendMouse(ctx, mouseDev, ref down, 1);
                L("SEND left DOWN ret=" + r1);
                System.Threading.Thread.Sleep(70);
                InterceptionMouseStroke up = new InterceptionMouseStroke();
                up.State = 0x0002; up.Flags = 0; up.Rolling = 0; up.X = 0; up.Y = 0; up.Information = 0;
                int r2 = sendMouse(ctx, mouseDev, ref up, 1);
                L("SEND left UP ret=" + r2);
            }
            finally
            {
                if (destroy != null && ctx != IntPtr.Zero) destroy(ctx);
                FreeLibrary(mod);
            }
            if (decoy != null)
            {
                DateTime end = DateTime.Now.AddMilliseconds(400);
                while (DateTime.Now < end) { Application.DoEvents(); System.Threading.Thread.Sleep(15); }
                L(string.Format("DECOY own window mouse down={0} up={1}", decoy.GotDown, decoy.GotUp));
                decoy.Close();
            }
            else
            {
                System.Threading.Thread.Sleep(250);
            }
            RECT r2r;
            GetWindowRect(panel, out r2r);
            L(string.Format("AFTER click visible={0} rect_logical=({1},{2},{3},{4}) size={5}x{6}",
                IsWindowVisible(panel), r2r.Left, r2r.Top, r2r.Right, r2r.Bottom,
                r2r.Right - r2r.Left, r2r.Bottom - r2r.Top));
            return 0;
        }
        finally
        {
            if (_log != null) _log.Close();
        }
    }
}
