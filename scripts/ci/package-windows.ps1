# Windows release packaging: the packaging and signing steps of
# the windows-x86_64 job in .github/workflows/build.yml,
# extracted verbatim into a script so the commands exist in one
# place a maintainer can read and rehearse by eye.
#
# Status: this script is NOT yet called by build.yml. The Linux
# packaging extraction (package-linux.sh) is wired into its
# workflow job; the Windows extraction is not, because no
# Windows runner is available in the local or box workflow to
# prove the moved steps end to end, and an unproven change to
# the release path is worse than a documented mirror. The
# parity checker (scripts/check-ci-parity.sh) reports this as a
# known, intentional gap, and docs/CI-PARITY.md records it.
# When a Windows control run proves this script, the workflow
# steps shrink to two calls:
#   pwsh -File scripts/ci/package-windows.ps1 -Stage Package
#   pwsh -File scripts/ci/package-windows.ps1 -Stage Sign
#
# Usage: pwsh -File scripts/ci/package-windows.ps1 -Stage Package|Sign
# Expects the release binary at target/release/whatNext.exe and
# the Authenticode secrets in the environment (both or neither).

param(
    [Parameter(Mandatory = $true)]
    [ValidateSet("Package", "Sign")]
    [string]$Stage
)

$ErrorActionPreference = "Stop"

if ($Stage -eq "Package") {
    $version = (Select-String -Path Cargo.toml -Pattern '^version = ' | Select-Object -First 1).Line -replace '.*"(.*)".*', '$1'
    New-Item -ItemType Directory -Force dist, setup | Out-Null
    Copy-Item target/release/whatNext.exe dist/whatNext-windows-x86_64.exe
    Copy-Item target/release/whatNext.exe setup/whatNext.exe
    # Ship the dictionary notice and license texts with the
    # binary: next to the raw exe in dist, and staged for the
    # installer (see the .iss [Files] entries).
    New-Item -ItemType Directory -Force dist/dict-licenses, setup/dict-licenses | Out-Null
    foreach ($f in "NOTICE.md", "README-en_US.txt", "LICENSE-id_ID") {
        Copy-Item "crates/app/assets/dicts/$f" "dist/dict-licenses/$f"
        Copy-Item "crates/app/assets/dicts/$f" "setup/dict-licenses/$f"
    }
    Copy-Item packaging/windows/whatNext.ico setup/whatNext.ico
    Copy-Item packaging/windows/whatNext.iss setup/whatNext.iss
    # The installer embeds this exe, so it must be signed before
    # Inno Setup runs. With no Authenticode secrets configured
    # this logs one line and the build continues unsigned; with
    # only one of the two secrets set it fails, because
    # half-configured signing must never degrade silently to
    # unsigned.
    if (-not $env:WINDOWS_CERT_PFX_BASE64 -and -not $env:WINDOWS_CERT_PASSWORD) {
        Write-Host "Authenticode secrets are not configured; the installer will embed an unsigned exe. First launch shows the SmartScreen prompt."
    } elseif (-not $env:WINDOWS_CERT_PFX_BASE64 -or -not $env:WINDOWS_CERT_PASSWORD) {
        Write-Error "signing is half-configured: WINDOWS_CERT_PFX_BASE64 and WINDOWS_CERT_PASSWORD must both be set"
        exit 1
    } else {
        $cert = Join-Path $env:RUNNER_TEMP "authenticode.pfx"
        try {
            [IO.File]::WriteAllBytes($cert, [Convert]::FromBase64String($env:WINDOWS_CERT_PFX_BASE64))
            $signtool = Get-ChildItem "C:\Program Files (x86)\Windows Kits\10\bin\*\x64\signtool.exe" | Sort-Object FullName -Descending | Select-Object -First 1 -ExpandProperty FullName
            if (-not $signtool) { throw "signtool.exe not found on the runner" }
            & $signtool sign /f $cert /p $env:WINDOWS_CERT_PASSWORD /fd SHA256 /tr http://timestamp.digicert.com /td SHA256 setup/whatNext.exe
            if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
            & $signtool verify /pa setup/whatNext.exe
            if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
            Write-Host "signed: setup/whatNext.exe"
        } finally {
            Remove-Item $cert -Force -ErrorAction SilentlyContinue
        }
    }
    $iscc = "C:\Program Files (x86)\Inno Setup 6\ISCC.exe"
    if (-not (Test-Path $iscc)) {
        choco install innosetup -y --no-progress
    }
    & $iscc "/DAppVersion=$version" "/O$PWD\dist" setup/whatNext.iss
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
    Get-ChildItem dist
    exit 0
}

# Stage Sign: signs the shipped exe and the installer. The
# staged exe embedded in the installer was already signed inside
# the Package stage, before Inno Setup ran.
if (-not $env:WINDOWS_CERT_PFX_BASE64 -and -not $env:WINDOWS_CERT_PASSWORD) {
    Write-Host "Authenticode secrets are not configured; shipping unsigned Windows binaries. First launch shows the SmartScreen prompt."
    exit 0
}
if (-not $env:WINDOWS_CERT_PFX_BASE64 -or -not $env:WINDOWS_CERT_PASSWORD) {
    Write-Error "signing is half-configured: WINDOWS_CERT_PFX_BASE64 and WINDOWS_CERT_PASSWORD must both be set"
    exit 1
}
$cert = Join-Path $env:RUNNER_TEMP "authenticode.pfx"
try {
    [IO.File]::WriteAllBytes($cert, [Convert]::FromBase64String($env:WINDOWS_CERT_PFX_BASE64))
    $signtool = Get-ChildItem "C:\Program Files (x86)\Windows Kits\10\bin\*\x64\signtool.exe" | Sort-Object FullName -Descending | Select-Object -First 1 -ExpandProperty FullName
    if (-not $signtool) { throw "signtool.exe not found on the runner" }
    foreach ($file in @("dist/whatNext-windows-x86_64.exe", "dist/whatNext-Setup.exe")) {
        & $signtool sign /f $cert /p $env:WINDOWS_CERT_PASSWORD /fd SHA256 /tr http://timestamp.digicert.com /td SHA256 $file
        if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
        & $signtool verify /pa $file
        if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
    }
    Write-Host "signed: dist/whatNext-windows-x86_64.exe and dist/whatNext-Setup.exe"
} finally {
    Remove-Item $cert -Force -ErrorAction SilentlyContinue
}
