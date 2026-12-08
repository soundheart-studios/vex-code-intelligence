# Install vex on Windows (x64).
#
#   irm https://github.com/soundheart-studios/vex-code-intelligence/releases/latest/download/install.ps1 | iex
#
# Downloads the release archive, checks it against its .sha256, puts vex.exe
# in %LOCALAPPDATA%\Programs\vex and adds that folder to your user PATH. No
# administrator rights needed. Re-run it to upgrade.
#
# Options (set before running, or pass as parameters when saved to a file):
#   $env:VEX_VERSION      a release tag such as v0.1.0 (default: the latest)
#   $env:VEX_INSTALL_DIR  where vex.exe goes

param(
    [string]$Version = $env:VEX_VERSION,
    [string]$InstallDir = $env:VEX_INSTALL_DIR
)

$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
$Repo = 'soundheart-studios/vex-code-intelligence'
$Target = 'x86_64-pc-windows-msvc'

if (-not [Environment]::Is64BitOperatingSystem) {
    throw 'vex needs 64-bit Windows.'
}
if ($env:PROCESSOR_ARCHITECTURE -eq 'ARM64') {
    Write-Host 'Windows on ARM: installing the x64 build, which runs under emulation.'
}
if (-not $InstallDir) {
    $InstallDir = Join-Path $env:LOCALAPPDATA 'Programs\vex'
}
if (-not $Version) {
    $latest = Invoke-RestMethod "https://api.github.com/repos/$Repo/releases/latest" `
        -Headers @{ 'User-Agent' = 'vex-installer' }
    $Version = $latest.tag_name
}
# A bare number (0.1.0) means its tag (v0.1.0).
if ($Version -match '^\d') {
    $Version = "v$Version"
}

$name = "vex-$Version-$Target"
$base = "https://github.com/$Repo/releases/download/$Version"
$tmp = Join-Path ([IO.Path]::GetTempPath()) ("vex-install-" + [Guid]::NewGuid())
New-Item -ItemType Directory -Path $tmp | Out-Null
try {
    $zip = Join-Path $tmp "$name.zip"
    Write-Host "Downloading vex $Version..."
    Invoke-WebRequest "$base/$name.zip" -OutFile $zip -UseBasicParsing
    Invoke-WebRequest "$base/$name.zip.sha256" -OutFile "$zip.sha256" -UseBasicParsing

    $expected = ((Get-Content "$zip.sha256" -Raw).Trim() -split '\s+')[0].ToLower()
    $actual = (Get-FileHash $zip -Algorithm SHA256).Hash.ToLower()
    if ($expected -ne $actual) {
        throw "Checksum mismatch for $name.zip (expected $expected, got $actual)."
    }

    Expand-Archive $zip -DestinationPath $tmp -Force
    New-Item -ItemType Directory -Path $InstallDir -Force | Out-Null
    # A running vex daemon holds vex.exe open; stop it so the copy succeeds.
    $existing = Join-Path $InstallDir 'vex.exe'
    if (Test-Path $existing) {
        & $existing daemon stop 2>$null | Out-Null
    }
    Copy-Item (Join-Path $tmp "$name\*") $InstallDir -Recurse -Force
} finally {
    Remove-Item $tmp -Recurse -Force -ErrorAction SilentlyContinue
}

$userPath = [Environment]::GetEnvironmentVariable('Path', 'User')
$parts = @($userPath -split ';' | Where-Object { $_ })
if ($parts -notcontains $InstallDir) {
    [Environment]::SetEnvironmentVariable('Path', (($parts + $InstallDir) -join ';'), 'User')
    Write-Host "Added $InstallDir to your user PATH (open a new terminal to use it)."
}
$env:Path = "$InstallDir;$env:Path"

# vex.exe links the Microsoft Visual C++ runtime, which most machines have.
$sys = [Environment]::SystemDirectory
if (-not ((Test-Path "$sys\vcruntime140.dll") -and (Test-Path "$sys\msvcp140.dll"))) {
    Write-Warning ('The Microsoft Visual C++ runtime is missing; vex will not start without it. ' +
        'Install it from https://aka.ms/vs/17/release/vc_redist.x64.exe ' +
        '(or: winget install Microsoft.VCRedist.2015+.x64).')
}

& (Join-Path $InstallDir 'vex.exe') --version
Write-Host "vex is installed in $InstallDir."
