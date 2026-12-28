# skyultra.ps1 — one-line CLI for SkyUltra (R13b / ux-plan §2).
#
# A pure client over the EXISTING 7-command control-pipe protocol
# (docs/spec/03-control-api.md): it adds no protocol surface, so the
# tools/control_pipe_test.py 46-case regression is untouched.
#
# Usage:
#   powershell -ExecutionPolicy Bypass -File tools\skyultra.ps1 on
#   powershell -ExecutionPolicy Bypass -File tools\skyultra.ps1 off
#   powershell -ExecutionPolicy Bypass -File tools\skyultra.ps1 status
#   powershell -ExecutionPolicy Bypass -File tools\skyultra.ps1 mirror on|off|status
#
# Pipe discovery (same order as cmd.rt / control_pipe_test.py):
#   1. $env:SKYULTRA_CONTROL_PIPE
#   2. HKCU\Software\SkyUltra\ControlPipePath
#
# Exit codes:
#   0  success
#   2  SkyUltra not running (or pipe not reachable)
#   3  protocol error (server answered {"ok":false,...}; error text passed through)
#
# No admin needed: the pipe DACL grants the current user (pipe.rs).

[CmdletBinding()]
param(
    [Parameter(Position = 0)]
    [string]$Command = "status",
    [Parameter(Position = 1)]
    [string]$Arg2 = ""
)

$ErrorActionPreference = "Stop"

function Find-PipeName {
    if ($env:SKYULTRA_CONTROL_PIPE) { return $env:SKYULTRA_CONTROL_PIPE }
    $key = "HKCU:\Software\SkyUltra"
    if (Test-Path $key) {
        $v = (Get-ItemProperty -Path $key -Name ControlPipePath -ErrorAction SilentlyContinue).ControlPipePath
        if ($v) { return [string]$v }
    }
    return $null
}

function Send-PipeCommand([string]$json) {
    $pipe = Find-PipeName
    if (-not $pipe) {
        Write-Host "SkyUltra is not running (no SKYULTRA_CONTROL_PIPE and no ControlPipePath in registry)."
        Write-Host "Start SkyUltra.exe first, then retry."
        exit 2
    }
    $name = $pipe -replace '^\\\\\.\\pipe\\', ''
    $client = $null
    try {
        $client = New-Object System.IO.Pipes.NamedPipeClientStream(".", $name, [System.IO.Pipes.PipeDirection]::InOut)
        $client.Connect(2000)
        $writer = New-Object System.IO.StreamWriter($client, (New-Object System.Text.UTF8Encoding($false)))
        $reader = New-Object System.IO.StreamReader($client, (New-Object System.Text.UTF8Encoding($false)))
        $writer.WriteLine($json)   # server strips \r\n (pipe.rs)
        $writer.Flush()
        $line = $reader.ReadLine()
        if (-not $line) {
            Write-Host "SkyUltra pipe closed without a reply."
            exit 2
        }
        return $line
    } catch {
        Write-Host "SkyUltra is not running or the pipe is not ready: $pipe"
        Write-Host "Start SkyUltra.exe first, then retry.  ($($_.Exception.Message))"
        exit 2
    } finally {
        if ($client) { $client.Dispose() }
    }
}

function Handle-Reply([string]$line, [switch]$ShowRaw) {
    $obj = $null
    try { $obj = $line | ConvertFrom-Json } catch { $obj = $null }
    if (-not $obj) {
        Write-Host $line
        exit 3
    }
    if (-not $obj.ok) {
        # Pass the protocol error through verbatim (ux-plan §2.3), then hint.
        Write-Host $line
        if ($obj.error -and $obj.error.StartsWith("prerequisites not ready")) {
            Write-Host "Gate not ready: check panel rows 1/2/3 (Screen Recording, Accessibility, Kernel Virtual HID)."
        }
        exit 3
    }
    Write-Host $line
}

function Show-StatusSummary($obj) {
    $ready = if ($obj.prerequisitesReady) { "yes" } else { "no" }
    $mirror = if ($obj.mirror) { "on" } else { "off" }
    Write-Host ""
    Write-Host ("SkyUltra: pid={0}  gate-ready={1}  mirror={2}  mode={3}  vhidRelay={4}" -f `
        $obj.pid, $ready, $mirror, $obj.mode, $obj.counts.vhidRelay)
}

# ---- subcommand dispatch ----

switch ($Command.ToLowerInvariant()) {
    "on" {
        Handle-Reply (Send-PipeCommand '{"cmd":"mode","mode":"vhid"}')
    }
    "off" {
        Handle-Reply (Send-PipeCommand '{"cmd":"mode","mode":"off"}')
    }
    "status" {
        $line = Send-PipeCommand '{"cmd":"status"}'
        Handle-Reply $line
        try {
            Show-StatusSummary ($line | ConvertFrom-Json)
        } catch { }
    }
    "mirror" {
        switch ($Arg2.ToLowerInvariant()) {
            "on"     { Handle-Reply (Send-PipeCommand '{"cmd":"mirror","enabled":true}') }
            "off"    { Handle-Reply (Send-PipeCommand '{"cmd":"mirror","enabled":false}') }
            "status" { Handle-Reply (Send-PipeCommand '{"cmd":"mirror"}') }
            default {
                Write-Host "usage: skyultra.ps1 mirror on|off|status"
                exit 3
            }
        }
    }
    default {
        Write-Host "usage: skyultra.ps1 on|off|status|mirror on|off|status"
        exit 3
    }
}
exit 0