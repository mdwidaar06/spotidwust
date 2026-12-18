# Signs one file for the Windows installer build (cargo-packager calls this for
# the app .exe, the uninstaller and the installer). With no certificate
# configured it does nothing and succeeds, so unsigned builds still work.
#
# Option A, Azure Artifact Signing (formerly Trusted Signing): set the secrets
#   AZURE_CLIENT_ID, AZURE_CLIENT_SECRET, AZURE_TENANT_ID,
#   AZURE_TRUSTED_SIGNING_ENDPOINT, AZURE_TRUSTED_SIGNING_ACCOUNT,
#   AZURE_TRUSTED_SIGNING_PROFILE
# Option B, a code-signing certificate (.pfx): set the secrets
#   WINDOWS_CERTIFICATE (the .pfx, base64) and WINDOWS_CERTIFICATE_PASSWORD
# Signing on your own PC with a .pfx: set WINDOWS_CERTIFICATE_FILE to its path
#   (and WINDOWS_CERTIFICATE_PASSWORD if it has one).
param([Parameter(Mandatory = $true)][string]$File)
$ErrorActionPreference = 'Stop'

if ($env:AZURE_CLIENT_ID -and $env:AZURE_TRUSTED_SIGNING_ACCOUNT) {
    trusted-signing-cli -e $env:AZURE_TRUSTED_SIGNING_ENDPOINT -a $env:AZURE_TRUSTED_SIGNING_ACCOUNT -c $env:AZURE_TRUSTED_SIGNING_PROFILE -d Spotidwid $File
    exit $LASTEXITCODE
}

$pfx = $env:WINDOWS_CERTIFICATE_FILE
if (-not $pfx -and $env:WINDOWS_CERTIFICATE) {
    $pfx = Join-Path ($env:RUNNER_TEMP ?? $env:TEMP) 'spotidwid-signing.pfx'
    if (-not (Test-Path $pfx)) {
        [IO.File]::WriteAllBytes($pfx, [Convert]::FromBase64String($env:WINDOWS_CERTIFICATE))
    }
}

if ($pfx) {
    $signtool = Get-ChildItem "${env:ProgramFiles(x86)}\Windows Kits\10\bin\*\x64\signtool.exe" |
        Sort-Object FullName -Descending | Select-Object -First 1
    if (-not $signtool) { throw 'signtool.exe not found (it comes with the Windows SDK)' }
    $sign = @('sign', '/fd', 'sha256', '/f', $pfx)
    if ($env:WINDOWS_CERTIFICATE_PASSWORD) { $sign += @('/p', $env:WINDOWS_CERTIFICATE_PASSWORD) }
    # The timestamp keeps the signature valid after the certificate expires.
    $sign += @('/tr', 'http://timestamp.digicert.com', '/td', 'sha256', '/d', 'Spotidwid', $File)
    & $signtool.FullName @sign
    exit $LASTEXITCODE
}

Write-Host "No signing certificate configured: leaving $File unsigned."
exit 0
