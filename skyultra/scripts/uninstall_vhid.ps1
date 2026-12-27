#Requires -RunAsAdministrator
<#
.SYNOPSIS
    Safely uninstalls SkyUltra's Windows kernel virtual HID driver artifacts.
.DESCRIPTION
    Strict "No False Kills" compliance:
      - Stops SkyUltraHIDBridge if running.
      - Reads %ProgramData%\SkyUltra\install-manifest.json.
      - ONLY uninstalls Interception when SkyUltra originally installed it
        (preExistingInterception == false). Never breaks a user's existing driver.
      - Removes only driver artifacts: %ProgramFiles%\SkyUltra\driver, the install
        manifest, and leftover keyboard/mouse services owned by Interception.
      - NEVER touches SkyUltra preference values under HKCU:\Software\SkyUltra
        (LanguageSetting, ControlPipePath, DisclaimerAcceptedVersion, MirrorEnabled,
        InputMode).

    Stage names (must match winbridge/driver.rs UNINSTALL_STAGES):
      unknown, stop-process, read-manifest, uninstall-driver, cleanup-files,
      cleanup-services, done
#>
param(
    [string]$ResultPath = ""
)

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

$script:Stage = 'unknown'
$script:Ok = $false
$script:ExitCode = 1
$script:Message = ''
$script:ResultWritten = $false

function Write-ResultOnce {
    param(
        [bool]$Ok,
        [int]$ExitCode,
        [string]$Message
    )
    if ($script:ResultWritten) { return }
    if ([string]::IsNullOrWhiteSpace($ResultPath)) { return }
    try {
        $dir = Split-Path -Path $ResultPath -Parent
        if ($dir -and -not (Test-Path -LiteralPath $dir)) {
            New-Item -ItemType Directory -Path $dir -Force | Out-Null
        }
        $payload = [ordered]@{
            ok       = $Ok
            stage    = $script:Stage
            exitCode = $ExitCode
            message  = $Message
            ts       = [DateTime]::UtcNow.ToString('o')
        }
        $json = $payload | ConvertTo-Json -Compress
        $tmp = $ResultPath + '.tmp'
        Set-Content -LiteralPath $tmp -Value $json -Encoding UTF8
        Move-Item -LiteralPath $tmp -Destination $ResultPath -Force
        $script:ResultWritten = $true
    } catch {
        Write-Warning ("Failed to write result file: " + $_.Exception.Message)
    }
}

function Remove-InterceptionService {
    param(
        [string]$Name,
        [string]$Pattern
    )
    $svc = Get-Service -Name $Name -ErrorAction SilentlyContinue
    if (-not $svc) { return }
    $key = "HKLM:\SYSTEM\CurrentControlSet\Services\$Name"
    $img = $null
    if (Test-Path -Path $key) {
        $img = Get-ItemPropertyValue -Path $key -Name 'ImagePath' -ErrorAction SilentlyContinue
    }
    if ($img -and ($img -match $Pattern)) {
        & sc.exe delete $Name | Out-Null
        if ($LASTEXITCODE -ne 0) {
            Write-Warning "sc.exe delete $Name exited with code $LASTEXITCODE"
        }
    }
}

$SkyUltraProgramData = Join-Path $env:ProgramData 'SkyUltra'
$ManifestPath = Join-Path $SkyUltraProgramData 'install-manifest.json'
$InstallDir = Join-Path $env:ProgramFiles 'SkyUltra\driver'
# Default to "preserve" when ownership cannot be proven.
$preExisting = $true

try {
    if (-not [string]::IsNullOrWhiteSpace($ResultPath)) {
        $resultDir = Split-Path -Path $ResultPath -Parent
        if ($resultDir -and -not (Test-Path -LiteralPath $resultDir)) {
            New-Item -ItemType Directory -Path $resultDir -Force | Out-Null
        }
    }

    $script:Stage = 'stop-process'
    Get-Process -Name 'SkyUltraHIDBridge' -ErrorAction SilentlyContinue |
        Stop-Process -Force -ErrorAction SilentlyContinue

    $script:Stage = 'read-manifest'
    if (Test-Path -LiteralPath $ManifestPath) {
        $manifest = Get-Content -LiteralPath $ManifestPath -Raw | ConvertFrom-Json
        $preProp = $manifest.PSObject.Properties['preExistingInterception']
        if ($preProp) {
            $preExisting = [bool]$preProp.Value
        }
        $dirProp = $manifest.PSObject.Properties['installDir']
        if ($dirProp) {
            $manifestDir = [string]$dirProp.Value
            if (-not [string]::IsNullOrWhiteSpace($manifestDir)) {
                # Never let a manifest point Remove-Item at an arbitrary directory:
                # only accept the canonical driver directory under Program Files.
                $sep = [System.IO.Path]::DirectorySeparatorChar
                $expectedDir = $null
                $candidateDir = $null
                try { $expectedDir = [System.IO.Path]::GetFullPath($InstallDir).TrimEnd($sep) } catch { $expectedDir = $null }
                try { $candidateDir = [System.IO.Path]::GetFullPath($manifestDir).TrimEnd($sep) } catch { $candidateDir = $null }
                if ($candidateDir -and $expectedDir -and ($candidateDir -ieq $expectedDir)) {
                    $InstallDir = $candidateDir
                } else {
                    Write-Warning ("Manifest installDir '" + $manifestDir + "' is not the expected SkyUltra driver directory; ignoring it.")
                }
            }
        }
    } else {
        Write-Host 'Install manifest not found; no driver owned by SkyUltra (preserving any existing driver).'
    }

    $script:Stage = 'uninstall-driver'
    $installer = Join-Path $InstallDir 'install-interception.exe'
    if ($preExisting) {
        Write-Host 'Pre-existing Interception installation detected; preserving driver.'
    } elseif (Test-Path -LiteralPath $installer) {
        Write-Host 'Removing Interception driver installed by SkyUltra...'
        & $installer /uninstall
        # Non-zero is a warning only: leftover files/services are still cleaned below and
        # the caller's fresh driver probe is the final arbiter. (UAC cancel = 1223 never
        # reaches this script; the elevated launcher reports it.)
        if ($LASTEXITCODE -ne 0) {
            Write-Warning "install-interception.exe /uninstall exited with code $LASTEXITCODE"
        }
    } else {
        Write-Host 'install-interception.exe not found in the install directory; skipping driver uninstall.'
    }

    $script:Stage = 'cleanup-files'
    if (Test-Path -LiteralPath $InstallDir) {
        Remove-Item -LiteralPath $InstallDir -Recurse -Force -ErrorAction SilentlyContinue
    }
    if (Test-Path -LiteralPath $ManifestPath) {
        Remove-Item -LiteralPath $ManifestPath -Force -ErrorAction SilentlyContinue
    }

    $script:Stage = 'cleanup-services'
    if (-not $preExisting) {
        Remove-InterceptionService -Name 'keyboard' -Pattern 'keyboard\.sys|interception\.sys'
        Remove-InterceptionService -Name 'mouse' -Pattern 'mouse\.sys|interception\.sys'
    } else {
        Write-Host 'Pre-existing Interception installation detected; preserving keyboard/mouse services.'
    }

    $script:Stage = 'done'
    $script:Ok = $true
    $script:ExitCode = 0
    if ($preExisting) {
        $script:Message = 'Driver uninstall completed (pre-existing driver preserved).'
    } else {
        $script:Message = 'Driver components uninstalled; reboot required if the kernel driver was removed.'
    }
}
catch {
    $script:Ok = $false
    $script:ExitCode = 1
    $script:Message = $_.Exception.Message
    Write-Host ("Uninstall failed at stage '" + $script:Stage + "': " + $script:Message)
}
finally {
    $ok = $script:Ok
    Write-ResultOnce -Ok $ok -ExitCode $script:ExitCode -Message $script:Message
}
exit $script:ExitCode
