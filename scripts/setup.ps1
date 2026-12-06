# One-command development setup and environment doctor for Windows.
# See docs/DEVELOPMENT.md. Usage:
#   scripts/setup.ps1            install what winget can, then doctor
#   scripts/setup.ps1 -Doctor    check only, exit nonzero on problems
#
# Visual Studio Build Tools (Desktop development with C++) is a
# manual install: its workload selection needs the installer UI, so
# this script reports it instead of pretending to install it. The
# release build additionally needs OpenSSL from vcpkg (see the
# release workflow); the doctor prints that step as a note.
param([switch]$Doctor)

$ErrorActionPreference = "Continue"
$problems = @()

function Ok($what) { Write-Host "  ok        $what" }
function Missing($what, $fix) {
    $script:problems += $what
    Write-Host "  MISSING   $what  (fix: $fix)"
}
function Have($name) { return [bool](Get-Command $name -ErrorAction SilentlyContinue) }

if (-not $Doctor) {
    if (Have "winget") {
        if (-not (Have "cmake")) {
            Write-Host "+ winget install Kitware.CMake"
            winget install --id Kitware.CMake -e --accept-source-agreements --accept-package-agreements
        }
        if (-not (Have "perl")) {
            Write-Host "+ winget install StrawberryPerl.StrawberryPerl"
            winget install --id StrawberryPerl.StrawberryPerl -e --accept-source-agreements --accept-package-agreements
        }
    } else {
        Write-Host "setup: winget not found; install CMake and Strawberry Perl by hand (docs/DEVELOPMENT.md)"
    }
    if (Have "rustup") {
        Write-Host "+ rustup component add rustfmt clippy"
        rustup component add rustfmt clippy
    }
}

Write-Host "whatNext doctor (Windows)"
if ((Have "cargo") -and (Have "rustc")) {
    $version = (rustc --version)
    Ok "rustc $version"
    if ($version -match "rustc (\d+)\.(\d+)") {
        $major = [int]$Matches[1]; $minor = [int]$Matches[2]
        if ($major -lt 1 -or ($major -eq 1 -and $minor -lt 89)) {
            Missing "rustc below the app MSRV 1.89" "rustup update"
        }
    }
    if ((cargo fmt --version 2>$null)) { Ok "rustfmt component" } else { Missing "rustfmt component" "rustup component add rustfmt clippy" }
    if ((cargo clippy --version 2>$null)) { Ok "clippy component" } else { Missing "clippy component" "rustup component add rustfmt clippy" }
} else {
    Missing "rust toolchain (cargo/rustc)" "install rustup from https://rustup.rs"
}
if (Have "cmake") { Ok "command cmake" } else { Missing "command cmake" "winget install Kitware.CMake" }
if (Have "perl") { Ok "command perl" } else { Missing "command perl" "winget install StrawberryPerl.StrawberryPerl" }

$vswhere = "${env:ProgramFiles(x86)}\Microsoft Visual Studio\Installer\vswhere.exe"
$vsFound = $false
if (Test-Path $vswhere) {
    $installs = & $vswhere -products * -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath
    if ($installs) { $vsFound = $true }
}
if ($vsFound) {
    Ok "Visual Studio Build Tools with the C++ workload"
} else {
    Missing "Visual Studio Build Tools (Desktop development with C++)" "install from https://visualstudio.microsoft.com/downloads/ and select the C++ workload"
}

Write-Host ""
if ($problems.Count -gt 0) {
    Write-Host "doctor: $($problems.Count) problem(s) found"
    Write-Host "note: for the release build only, also run: vcpkg install openssl:x64-windows (docs/DEVELOPMENT.md)"
    exit 1
}
Write-Host "doctor: environment is complete"
Write-Host "note: for the release build only, also run: vcpkg install openssl:x64-windows (docs/DEVELOPMENT.md)"
exit 0
