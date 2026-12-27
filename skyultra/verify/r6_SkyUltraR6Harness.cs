// SkyUltraR6Harness.cs - R6 verification harness (A37 watchdog / A39 reset probes).
// Creates a topmost visible 500x320 target window at logical (300,200), moves the
// cursor to its logical centre (500,330), verifies WindowFromPoint == itself, then
// injects a SendInput LEFT BUTTON DOWN only; 2600 ms later it injects LEFTUP.
// Logs its own window messages (WM_LBUTTONDOWN/UP) and actions to a file.
// Build: csc /nologo /platform:x64 /optimize+ /out:SkyUltraR6Harness.exe SkyUltraR6Harness.cs
using System;
using System.Drawing;
using System.IO;
using System.Runtime.InteropServices;
using System.Text;
using System.Windows.Forms;

static class R6Harness
{
    [StructLayout(LayoutKind.Sequential)]
    struct POINT { public int X; public int Y; }

    [StructLayout(LayoutKind.Sequential)]
    struct MOUSEINPUT { public int dx, dy; public uint mouseData, dwFlags, time; public UIntPtr dwExtraInfo; }

    [StructLayout(LayoutKind.Sequential)]
    struct INPUT { public uint type; public MOUSEINPUT mi; }

    [DllImport("user32.dll", SetLastError = true)] static extern bool SetCursorPos(int x, int y);
    [DllImport("user32.dll", SetLastError = true)] static extern bool GetCursorPos(out POINT p);
    [DllImport("user32.dll")] static extern IntPtr WindowFromPoint(POINT p);
    [DllImport("user32.dll", SetLastError = true)] static extern uint SendInput(uint n, INPUT[] inputs, int cb);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetWindowTextW(IntPtr h, StringBuilder sb, int n);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetClassNameW(IntPtr h, StringBuilder sb, int n);

    static bool _logMoves = false;
    static StreamWriter _log;
    static readonly object _lock = new object();
    static readonly DateTime _t0 = DateTime.Now;

    static void L(string s)
    {
        lock (_lock)
        {
            if (_log != null)
            {
                _log.WriteLine("[{0,6:F0}ms] {1}", (DateTime.Now - _t0).TotalMilliseconds, s);
                _log.Flush();
            }
        }
    }

    static string Describe(IntPtr h)
    {
        if (h == IntPtr.Zero) return "hWnd=0x0";
        StringBuilder t = new StringBuilder(256); GetWindowTextW(h, t, 256);
        StringBuilder c = new StringBuilder(256); GetClassNameW(h, c, 256);
        return string.Format("hWnd=0x{0:X} class=\"{1}\" title=\"{2}\"", h.ToInt64(), c, t);
    }

    static uint SendMouseMove(int dx, int dy)
    {
        INPUT inp = new INPUT();
        inp.type = 0;
        inp.mi.dx = dx; inp.mi.dy = dy; inp.mi.mouseData = 0; inp.mi.dwFlags = 0x0001; inp.mi.time = 0;
        inp.mi.dwExtraInfo = UIntPtr.Zero;
        INPUT[] arr = new INPUT[] { inp };
        return SendInput(1, arr, Marshal.SizeOf(typeof(INPUT)));
    }

    static uint SendMouse(uint flags)
    {
        INPUT inp = new INPUT();
        inp.type = 0;
        inp.mi.dx = 0; inp.mi.dy = 0; inp.mi.mouseData = 0; inp.mi.dwFlags = flags; inp.mi.time = 0;
        inp.mi.dwExtraInfo = UIntPtr.Zero;
        INPUT[] arr = new INPUT[] { inp };
        return SendInput(1, arr, Marshal.SizeOf(typeof(INPUT)));
    }

    class Target : Form
    {
        protected override void WndProc(ref Message m)
        {
            if (m.Msg == 0x0201 || m.Msg == 0x0202 || m.Msg == 0x0100 || m.Msg == 0x0101 || (m.Msg == 0x0200 && _logMoves))
            {
                long lp = m.LParam.ToInt64();
                int x = (short)(lp & 0xFFFF);
                int y = (short)((lp >> 16) & 0xFFFF);
                L(string.Format("TARGET-WND hwnd=0x{0:X} msg=0x{1:X4} wParam=0x{2:X} clientXY=({3},{4})",
                    m.HWnd.ToInt64(), m.Msg, m.WParam.ToInt64(), x, y));
            }
            base.WndProc(ref m);
        }
    }

    [STAThread]
    static int Main(string[] args)
    {
        string outPath = args.Length > 0 ? args[0] : "harness.log";
        int holdMs = 2600;
        if (args.Length > 1) int.TryParse(args[1], out holdMs);
        string mode = args.Length > 2 ? args[2] : "hold";
        _logMoves = (mode == "drag");
        _log = new StreamWriter(outPath, false, new UTF8Encoding(false));

        Target f = new Target();
        f.Text = "SkyUltra R6 Mouse Target";
        f.FormBorderStyle = FormBorderStyle.FixedSingle;
        f.TopMost = true;
        f.StartPosition = FormStartPosition.Manual;
        f.Location = new Point(300, 200);
        f.Size = new Size(500, 320);
        f.ShowInTaskbar = false;
        f.BackColor = Color.FromArgb(245, 245, 245);

        System.Windows.Forms.Timer t1 = new System.Windows.Forms.Timer();
        System.Windows.Forms.Timer t2 = new System.Windows.Forms.Timer();

        f.Shown += delegate
        {
            L("TARGET shown hwnd=0x" + f.Handle.ToInt64().ToString("X") + " bounds=" + f.Bounds);
            bool ok = SetCursorPos(500, 330);
            POINT cur; GetCursorPos(out cur);
            POINT pt = new POINT(); pt.X = 500; pt.Y = 330;
            IntPtr under = WindowFromPoint(pt);
            L(string.Format("CURSOR SetCursorPos(500,330)={0} now=({1},{2}) under={3} isOurs={4}",
                ok, cur.X, cur.Y, Describe(under), under == f.Handle));
            L("SENDINPUT mouse LEFTDOWN (only) sent=" + SendMouse(0x0002));
            if (mode == "drag")
            {
                L("DRAG mode: 5 relative moves (+30,+10 logical) every 120 ms while held");
                t1.Interval = 120;
            }
            else
            {
                t1.Interval = holdMs;
            }
            t1.Start();
        };
        int ticks = 0;
        t1.Tick += delegate
        {
            if (mode == "drag" && ticks < 5)
            {
                ticks++;
                L("SENDINPUT mouse MOVE dx=30 dy=10 #" + ticks + " sent=" + SendMouseMove(30, 10));
                return;
            }
            t1.Stop();
            L("SENDINPUT mouse LEFTUP sent=" + SendMouse(0x0004));
            t2.Interval = 500;
            t2.Start();
        };
        t2.Tick += delegate
        {
            t2.Stop();
            L("HARNESS end");
            f.Close();
        };
        Application.Run(f);
        L("HARNESS exit");
        _log.Close();
        return 0;
    }
}
