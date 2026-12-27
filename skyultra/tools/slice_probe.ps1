param(
    [Parameter(Mandatory = $true)][string]$Action,
    [string]$Arg1 = "",
    [string]$Arg2 = ""
)

# Verification helper for the SkyUltra vertical slice (tray / panel / message loop).
# Sends window messages to dist/SkyUltra.exe and prints what the windows report.
# Usage: powershell -NoProfile -File tools/slice_probe.ps1 <action> [args]
#   info | tray-left | tray-right | cancel-menu | esc | deactivate
#   panel-click <x> <y> | shot <png-path> | menu-pick <item-index> | close

Add-Type -AssemblyName System.Drawing
Add-Type @"
using System;
using System.Runtime.InteropServices;
using System.Text;
public static class W {
    [StructLayout(LayoutKind.Sequential)] public struct RECT { public int Left, Top, Right, Bottom; }
    public delegate bool EnumProc(IntPtr h, IntPtr l);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr FindWindow(string cls, string title);
    [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
    [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
    [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr h, uint msg, IntPtr w, IntPtr l);
    [DllImport("user32.dll")] public static extern IntPtr SendMessage(IntPtr h, uint msg, IntPtr w, IntPtr l);
    [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr h, IntPtr hdc, uint flags);
    [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
    [DllImport("user32.dll")] public static extern bool EnumWindows(EnumProc cb, IntPtr l);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern int GetClassName(IntPtr h, StringBuilder sb, int n);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern int GetWindowText(IntPtr h, StringBuilder sb, int n);
    [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
    [DllImport("user32.dll")] public static extern bool GetCursorPos(out POINT p);
    [DllImport("user32.dll")] public static extern void mouse_event(uint f, uint dx, uint dy, uint d, UIntPtr e);
    [StructLayout(LayoutKind.Sequential)] public struct POINT { public int X, Y; }
}
"@

$WM_APP_TRAY = 0x8001
$WM_LBUTTONUP = 0x0202
$WM_RBUTTONUP = 0x0205
$WM_CANCELMODE = 0x001F
$WM_KEYDOWN = 0x0100
$WM_ACTIVATE = 0x0006
$WM_LBUTTONUP = 0x0202
$VK_ESCAPE = 0x1B
$VK_DOWN = 0x28
$VK_RETURN = 0x0D

function Get-Procs {
    $out = @()
    Get-Process SkyUltra -ErrorAction SilentlyContinue | ForEach-Object { $out += $_.Id }
    return $out
}

$pids = Get-Procs
$bridge = [W]::FindWindow("SkyUltraBridge", [NullString]::Value)
$panel = [W]::FindWindow("SkyUltraPanel", [NullString]::Value)

function Show-Info {
    Write-Output ("pids=" + ($pids -join ","))
    foreach ($pair in @(@("bridge", $bridge), @("panel", $panel))) {
        $name = $pair[0]; $h = $pair[1]
        if ($h -eq [IntPtr]::Zero) { Write-Output ("$name=missing"); continue }
        $r = New-Object W+RECT
        [void][W]::GetWindowRect($h, [ref]$r)
        $vis = [W]::IsWindowVisible($h)
        $wpid = 0
        [void][W]::GetWindowThreadProcessId($h, [ref]$wpid)
        Write-Output ("$name hwnd=0x{0:X} visible={1} rect=({2},{3},{4},{5}) size={6}x{7} pid={8}" -f `
            $h.ToInt64(), $vis, $r.Left, $r.Top, $r.Right, $r.Bottom, ($r.Right - $r.Left), ($r.Bottom - $r.Top), $wpid)
    }
    $menus = @()
    $script:menus = @()
    $cb = [W+EnumProc]{
        param($h, $l)
        $sb = New-Object System.Text.StringBuilder 64
        [void][W]::GetClassName($h, $sb, 64)
        if ($sb.ToString() -eq "#32768") {
            $wpid = 0
            [void][W]::GetWindowThreadProcessId($h, [ref]$wpid)
            if ($pids -contains [int]$wpid) {
                $r = New-Object W+RECT
                [void][W]::GetWindowRect($h, [ref]$r)
                $script:menus += ("0x{0:X}({1},{2},{3},{4})" -f $h.ToInt64(), $r.Left, $r.Top, $r.Right, $r.Bottom)
            }
        }
        return $true
    }
    [void][W]::EnumWindows($cb, [IntPtr]::Zero)
    Write-Output ("menus=" + ($menus -join " "))
}

switch ($Action) {
    "info" { Show-Info }
    "tray-left" {
        [void][W]::PostMessage($bridge, $WM_APP_TRAY, [IntPtr]0, [IntPtr]$WM_LBUTTONUP)
        Start-Sleep -Milliseconds 400
        Show-Info
    }
    "tray-right" {
        [void][W]::PostMessage($bridge, $WM_APP_TRAY, [IntPtr]1, [IntPtr]$WM_RBUTTONUP)
        Start-Sleep -Milliseconds 600
        Show-Info
    }
    "cancel-menu" {
        [void][W]::PostMessage($bridge, $WM_CANCELMODE, [IntPtr]0, [IntPtr]0)
        Start-Sleep -Milliseconds 400
        Show-Info
    }
    "esc" {
        [void][W]::PostMessage($panel, $WM_KEYDOWN, [IntPtr]$VK_ESCAPE, [IntPtr]1)
        Start-Sleep -Milliseconds 400
        Show-Info
    }
    "deactivate" {
        [void][W]::SendMessage($panel, $WM_ACTIVATE, [IntPtr]0, [IntPtr]0)
        Start-Sleep -Milliseconds 400
        Show-Info
    }
    "panel-click" {
        $x = [int]$Arg1; $y = [int]$Arg2
        $lp = [IntPtr](($y -shl 16) -bor ($x -band 0xFFFF))
        [void][W]::PostMessage($panel, $WM_LBUTTONUP, [IntPtr]0, $lp)
        Start-Sleep -Milliseconds 400
        Show-Info
    }
    "shot" {
        if ($panel -eq [IntPtr]::Zero) { Write-Output "panel=missing"; exit 1 }
        $r = New-Object W+RECT
        [void][W]::GetWindowRect($panel, [ref]$r)
        $w = $r.Right - $r.Left; $h = $r.Bottom - $r.Top
        $bmp = New-Object System.Drawing.Bitmap $w, $h
        $g = [System.Drawing.Graphics]::FromImage($bmp)
        $hdc = $g.GetHdc()
        $ok = [W]::PrintWindow($panel, $hdc, 2)
        $g.ReleaseHdc($hdc)
        $g.Dispose()
        $bmp.Save($Arg1, [System.Drawing.Imaging.ImageFormat]::Png)
        $bmp.Dispose()
        Write-Output ("shot={0} size={1}x{2} printwindow={3}" -f $Arg1, $w, $h, $ok)
    }
    "menu-pick" {
        # Post VK_DOWN (index times) + VK_RETURN to the active #32768 popup menu window.
        $idx = [int]$Arg1
        $menuH = [IntPtr]::Zero
        $cb = [W+EnumProc]{
            param($h, $l)
            $sb = New-Object System.Text.StringBuilder 64
            [void][W]::GetClassName($h, $sb, 64)
            if ($sb.ToString() -eq "#32768") {
                $wpid = 0
                [void][W]::GetWindowThreadProcessId($h, [ref]$wpid)
                if ($pids -contains [int]$wpid) { $script:menuH = $h }
            }
            return $true
        }
        [void][W]::EnumWindows($cb, [IntPtr]::Zero)
        if ($menuH -eq [IntPtr]::Zero) { Write-Output "menu=missing"; exit 1 }
        for ($i = 0; $i -lt $idx; $i++) {
            [void][W]::PostMessage($menuH, $WM_KEYDOWN, [IntPtr]$VK_DOWN, [IntPtr]0)
            Start-Sleep -Milliseconds 120
        }
        [void][W]::PostMessage($menuH, $WM_KEYDOWN, [IntPtr]$VK_RETURN, [IntPtr]0)
        Start-Sleep -Milliseconds 500
        Show-Info
    }
    "menu-click" {
        # Click the bottom-anchored item of the active #32768 popup menu with real mouse input.
        $item = [int]$Arg1
        $menuH = [IntPtr]::Zero
        $cb = [W+EnumProc]{
            param($h, $l)
            $sb = New-Object System.Text.StringBuilder 64
            [void][W]::GetClassName($h, $sb, 64)
            if ($sb.ToString() -eq "#32768") {
                $wpid = 0
                [void][W]::GetWindowThreadProcessId($h, [ref]$wpid)
                if ($pids -contains [int]$wpid) {
                    $r = New-Object W+RECT
                    [void][W]::GetWindowRect($h, [ref]$r)
                    $script:menuR = $r
                    $script:menuH = $h
                }
            }
            return $true
        }
        [void][W]::EnumWindows($cb, [IntPtr]::Zero)
        if ($menuH -eq [IntPtr]::Zero) { Write-Output "menu=missing"; exit 1 }
        $y = $menuR.Bottom - 8 - 19 * $item
        $x = $menuR.Left + 30
        [void][W]::SetCursorPos($x, $y)
        Start-Sleep -Milliseconds 150
        [W]::mouse_event(0x0002, 0, 0, 0, [UIntPtr]::Zero) # left down
        Start-Sleep -Milliseconds 80
        [W]::mouse_event(0x0004, 0, 0, 0, [UIntPtr]::Zero) # left up
        Start-Sleep -Milliseconds 500
        Show-Info
    }
    default { Write-Output "unknown action: $Action"; exit 2 }
}
