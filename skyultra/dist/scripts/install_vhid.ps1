#Requires -RunAsAdministrator
<#
.SYNOPSIS
    Installs the Microsoft-signed Interception kernel filter driver for SkyUltra (Windows).
.DESCRIPTION
    Supply-chain and "No False Kills" guarantees:
      - Requires a pinned 64-hex SHA-256 digest (-ExpectedSha256); rejects empty or
        all-zero placeholder digests before downloading anything.
      - Offline first: uses -LocalZipPath when the file exists, otherwise downloads
        the official release with a 60s timeout.
      - The %ProgramFiles%\SkyUltra\driver directory is only created AFTER the archive
        hash is verified.
      - After extraction, x64\interception.dll and install-interception.exe are hashed
        into the manifest (fileHashes). The official v1.0.1 archive ships both of them
        Authenticode NotSigned, so their signature status is recorded (signatureStatus)
        and only Valid/NotSigned are accepted (HashMismatch etc. still fails); their
        integrity is anchored by the pinned archive SHA-256 verified earlier. Any
        interception.sys inside the archive, and the installed keyboard.sys / mouse.sys /
        interception.sys under System32\drivers, must be Authenticode Valid.
      - Records preExistingInterception in %ProgramData%\SkyUltra\install-manifest.json so
        uninstall never removes a user's standalone installation.
      - Writes {ok, stage, exitCode, message, ts} atomically to -ResultPath and exits 0/1.
      - Never disables Secure Boot or enables testsigning.

    Stage names (must match winbridge/driver.rs INSTALL_STAGES):
      unknown, download, verify-archive, extract, verify-binaries, copy, manifest,
      install-driver, done
#>
param(
    [Parameter(Mandatory = $true)]
    [ValidatePattern('^[0-9A-Fa-f]{64}$')]
    [string]$ExpectedSha256,
    [string]$LocalZipPath = "",
    [string]$ResultPath = "",
    [string]$DownloadUrl = "https://github.com/oblitum/Interception/releases/download/v1.0.1/Interception.zip"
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

function Get-AuthenticodeStatus {
    param([string]$Path)
    return (Get-AuthenticodeSignature -LiteralPath $Path).Status.ToString()
}

function Assert-ValidSignature {
    param([string]$Path)
    $status = Get-AuthenticodeStatus -Path $Path
    if ($status -ne 'Valid') {
        $leaf = Split-Path -Path $Path -Leaf
        throw ("Authenticode signature is not valid for $leaf (Status=" + $status + ").")
    }
    return $status
}

function Confirm-RecordableSignature {
    # Official v1.0.1 interception.dll / install-interception.exe are NotSigned.
    # Accept Valid or NotSigned (recorded by the caller); reject anything else
    # (e.g. HashMismatch means a signed file was tampered with).
    param([string]$Path)
    $status = Get-AuthenticodeStatus -Path $Path
    if (($status -ne 'Valid') -and ($status -ne 'NotSigned')) {
        $leaf = Split-Path -Path $Path -Leaf
        throw ("Unexpected Authenticode signature status for $leaf (Status=" + $status + "); refusing to continue.")
    }
    return $status
}

function Write-ManifestFile {
    param([System.Collections.IDictionary]$Manifest)
    if (-not (Test-Path -LiteralPath $SkyUltraProgramData)) {
        New-Item -ItemType Directory -Path $SkyUltraProgramData -Force | Out-Null
    }
    $manifestTmp = $ManifestPath + '.tmp'
    Set-Content -LiteralPath $manifestTmp -Value ($Manifest | ConvertTo-Json -Depth 4) -Encoding UTF8
    Move-Item -LiteralPath $manifestTmp -Destination $ManifestPath -Force
}

$SkyUltraProgramData = Join-Path $env:ProgramData 'SkyUltra'
$ManifestPath = Join-Path $SkyUltraProgramData 'install-manifest.json'
$InstallDir = Join-Path $env:ProgramFiles 'SkyUltra\driver'
$DriverVersion = 'v1.0.1'

# Detect a pre-existing Interception installation before changing anything.
$preExisting = $false
$kbdSvc = Get-Service -Name 'keyboard' -ErrorAction SilentlyContinue
$mouseSvc = Get-Service -Name 'mouse' -ErrorAction SilentlyContinue
if ($kbdSvc -and $mouseSvc) {
    $kbdImg = Get-ItemPropertyValue -Path 'HKLM:\SYSTEM\CurrentControlSet\Services\keyboard' -Name 'ImagePath' -ErrorAction SilentlyContinue
    $mouseImg = Get-ItemPropertyValue -Path 'HKLM:\SYSTEM\CurrentControlSet\Services\mouse' -Name 'ImagePath' -ErrorAction SilentlyContinue
    if (($kbdImg -match 'keyboard\.sys') -and ($mouseImg -match 'mouse\.sys')) {
        $preExisting = $true
    }
}

$tempZip = ''
$tempExtract = ''
$zipToUse = ''
$actualHash = ''

try {
    # %ProgramData%\SkyUltra may be created early (result/manifest live there).
    if (-not [string]::IsNullOrWhiteSpace($ResultPath)) {
        $resultDir = Split-Path -Path $ResultPath -Parent
        if ($resultDir -and -not (Test-Path -LiteralPath $resultDir)) {
            New-Item -ItemType Directory -Path $resultDir -Force | Out-Null
        }
    }

    # Refuse empty or placeholder digests before any download.
    $expected = $ExpectedSha256.Trim().ToUpperInvariant()
    if ([string]::IsNullOrWhiteSpace($expected)) {
        throw 'Refusing to install unverified archive: an expected SHA-256 is required.'
    }
    if ($expected -match '^0{64}$') {
        throw 'Refusing to install: the all-zero placeholder SHA-256 is not a pinned release digest.'
    }

    # Offline first: use -LocalZipPath when it exists, otherwise download.
    $zipToUse = $LocalZipPath
    if (-not ([string]::IsNullOrWhiteSpace($LocalZipPath)) -and (Test-Path -LiteralPath $LocalZipPath)) {
        Write-Host "Using local driver archive: $LocalZipPath"
    } else {
        if (-not [string]::IsNullOrWhiteSpace($LocalZipPath)) {
            Write-Warning "Local driver archive not found at '$LocalZipPath'; falling back to the official download URL."
        }
        $tempZip = Join-Path $env:TEMP ('interception-' + [Guid]::NewGuid().ToString('N') + '.zip')
        $script:Stage = 'download'
        Write-Host 'Downloading signed Interception release...'
        Invoke-WebRequest -Uri $DownloadUrl -OutFile $tempZip -UseBasicParsing -TimeoutSec 60
        $zipToUse = $tempZip
    }

    $script:Stage = 'verify-archive'
    if ([string]::IsNullOrWhiteSpace($zipToUse) -or -not (Test-Path -LiteralPath $zipToUse)) {
        throw "Driver archive not found: $zipToUse"
    }
    $actualHash = (Get-FileHash -LiteralPath $zipToUse -Algorithm SHA256).Hash.ToUpperInvariant()
    if ($actualHash -ne $expected) {
        throw "SHA-256 verification failed. Expected=$expected Actual=$actualHash."
    }
    Write-Host "SHA-256 verified: $actualHash"

    # Only after the archive hash is verified may %ProgramFiles%\SkyUltra\driver be created.
    $tempExtract = Join-Path $env:TEMP ('skyultra-vhid-' + [Guid]::NewGuid().ToString('N'))
    $script:Stage = 'extract'
    Expand-Archive -LiteralPath $zipToUse -DestinationPath $tempExtract -Force

    $script:Stage = 'verify-binaries'
    $dll = Get-ChildItem -LiteralPath $tempExtract -Recurse -Filter 'interception.dll' |
        Where-Object { $_.FullName -match '\\x64\\' } |
        Select-Object -First 1
    $installer = Get-ChildItem -LiteralPath $tempExtract -Recurse -Filter 'install-interception.exe' |
        Where-Object { $_.FullName -match '\\x64\\' } |
        Select-Object -First 1
    if (-not $installer) {
        $installer = Get-ChildItem -LiteralPath $tempExtract -Recurse -Filter 'install-interception.exe' |
            Select-Object -First 1
    }
    if (-not $dll -or -not $installer) {
        throw 'Archive layout unexpected: missing x64 interception.dll or install-interception.exe.'
    }

    $sysFile = Get-ChildItem -LiteralPath $tempExtract -Recurse -Filter 'interception.sys' |
        Where-Object { $_.FullName -match '\\x64\\' } |
        Select-Object -First 1
    if (-not $sysFile) {
        $sysFile = Get-ChildItem -LiteralPath $tempExtract -Recurse -Filter 'interception.sys' |
            Select-Object -First 1
    }

    # The official v1.0.1 interception.dll and install-interception.exe are NotSigned.
    # Do not require Valid for them: accept Valid/NotSigned, record the status in the
    # manifest, and rely on the pinned archive SHA-256 verified above for integrity.
    $signatureStatus = [ordered]@{
        'x64/interception.dll'         = Confirm-RecordableSignature -Path $dll.FullName
        'x64/install-interception.exe' = Confirm-RecordableSignature -Path $installer.FullName
    }
    foreach ($sigKey in $signatureStatus.Keys) {
        if ($signatureStatus[$sigKey] -eq 'NotSigned') {
            Write-Host ("Signature status for " + $sigKey + ": NotSigned (recorded; integrity anchored by pinned archive SHA-256 " + $actualHash + ").")
        } else {
            Write-Host ("Signature status for " + $sigKey + ": " + $signatureStatus[$sigKey] + ".")
        }
    }

    # Driver .sys files: an interception.sys inside the archive (if any) must be Valid.
    # Installed System32\drivers files (pre-existing Interception) must be Valid too.
    if ($sysFile) {
        $signatureStatus['x64/interception.sys'] = Assert-ValidSignature -Path $sysFile.FullName
    } else {
        Write-Warning 'No interception.sys found in the archive; driver Authenticode check relies on the installed System32\drivers .sys files.'
    }
    $driverSysNames = @('keyboard.sys', 'mouse.sys', 'interception.sys')
    $driverSysStatus = [ordered]@{}
    foreach ($sysName in $driverSysNames) {
        $installedSys = Join-Path $env:SystemRoot (Join-Path 'System32\drivers' $sysName)
        if (Test-Path -LiteralPath $installedSys) {
            $driverSysStatus[$sysName] = Assert-ValidSignature -Path $installedSys
        } else {
            $driverSysStatus[$sysName] = 'NotPresent'
        }
    }

    $fileHashes = [ordered]@{
        'x64/interception.dll'          = (Get-FileHash -LiteralPath $dll.FullName -Algorithm SHA256).Hash.ToUpperInvariant()
        'x64/install-interception.exe'  = (Get-FileHash -LiteralPath $installer.FullName -Algorithm SHA256).Hash.ToUpperInvariant()
    }

    $script:Stage = 'copy'
    if (-not (Test-Path -LiteralPath $InstallDir)) {
        New-Item -ItemType Directory -Path $InstallDir -Force | Out-Null
    }
    Copy-Item -LiteralPath $dll.FullName -Destination (Join-Path $InstallDir 'interception.dll') -Force
    Copy-Item -LiteralPath $installer.FullName -Destination (Join-Path $InstallDir 'install-interception.exe') -Force

    $script:Stage = 'manifest'
    $manifest = [ordered]@{
        installedAtUtc          = [DateTime]::UtcNow.ToString('o')
        preExistingInterception = $preExisting
        archiveSha256           = $actualHash
        installDir              = $InstallDir
        version                 = $DriverVersion
        fileHashes              = $fileHashes
        signatureStatus         = $signatureStatus
        driverSysStatus         = $driverSysStatus
    }
    Write-ManifestFile -Manifest $manifest

    $script:Stage = 'install-driver'
    if ($preExisting) {
        Write-Host 'Detected pre-existing Interception driver; keeping it intact and only copying x64 interception.dll.'
    } else {
        Write-Host 'Installing Interception kernel filter driver via the zip-verified installer...'
        & (Join-Path $InstallDir 'install-interception.exe') /install
        if ($LASTEXITCODE -ne 0) {
            throw "install-interception.exe failed with exit code $LASTEXITCODE."
        }
        # The installer drops keyboard.sys / mouse.sys into System32\drivers. Verify their
        # Authenticode signatures (Valid expected) and record the result in the manifest.
        foreach ($sysName in @('keyboard.sys', 'mouse.sys')) {
            $installedSys = Join-Path $env:SystemRoot (Join-Path 'System32\drivers' $sysName)
            if (Test-Path -LiteralPath $installedSys) {
                $driverSysStatus[$sysName] = Assert-ValidSignature -Path $installedSys
            } else {
                Write-Warning ("Installed driver file " + $sysName + " not found under System32\drivers after install; signature not verified.")
                $driverSysStatus[$sysName] = 'NotPresent'
            }
        }
        $manifest['driverSysStatus'] = $driverSysStatus
        Write-ManifestFile -Manifest $manifest
        Write-Host 'Installation complete. PLEASE REBOOT Windows so the kernel filter driver activates.'
    }

    $script:Stage = 'done'
    $script:Ok = $true
    $script:ExitCode = 0
    if ($preExisting) {
        $script:Message = 'Driver install succeeded (pre-existing driver kept).'
    } else {
        $script:Message = 'Driver install succeeded; reboot required.'
    }
}
catch {
    $script:Ok = $false
    $script:ExitCode = 1
    $script:Message = $_.Exception.Message
    Write-Host ("Install failed at stage '" + $script:Stage + "': " + $script:Message)
}
finally {
    if ($tempZip -and (Test-Path -LiteralPath $tempZip)) {
        Remove-Item -LiteralPath $tempZip -Force -ErrorAction SilentlyContinue
    }
    if ($tempExtract -and (Test-Path -LiteralPath $tempExtract)) {
        Remove-Item -LiteralPath $tempExtract -Recurse -Force -ErrorAction SilentlyContinue
    }
    $ok = $script:Ok
    Write-ResultOnce -Ok $ok -ExitCode $script:ExitCode -Message $script:Message
}
exit $script:ExitCode
