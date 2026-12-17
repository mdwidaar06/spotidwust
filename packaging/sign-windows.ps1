# Signs one file for the Windows installer build (cargo-packager calls this for
# the app .exe and for the installer). With no certificate configured it does
# nothing and succeeds, so unsigned builds still work.
#
# Option A, Azure Trusted Signing (cheapest for individuals): set the secrets
#   AZURE_CLIENT_ID, AZURE_CLIENT_SECRET, AZURE_TENANT_ID,
#   AZURE_TRUSTED_SIGNING_ENDPOINT, AZURE_TRUSTED_SIGNING_ACCOUNT,
#   AZURE_TRUSTED_SIGNING_PROFILE
# Option B, a code-signing certificate (.pfx): set the secrets
#   WINDOWS_CERTIFICATE (the .pfx, base64) and WINDOWS_CERTIFICATE_PASSWORD
param([Parameter(Mandatory = $true)][string]$File)
$ErrorActionPreference = 'Stop'

if ($env:AZURE_CLIENT_ID -and $env:AZURE_TRUSTED_SIGNING_ACCOUNT) {
    trusted-signing-cli -e $env:AZURE_TRUSTED_SIGNING_ENDPOINT -a $env:AZURE_TRUSTED_SIGNING_ACCOUNT -c $env:AZURE_TRUSTED_SIGNING_PROFILE -d Spotidwid $File
    exit $LASTEXITCODE
}

if ($env:WINDOWS_CERTIFICATE) {
    $pfx = Join-Path ($env:RUNNER_TEMP ?? $env:TEMP) 'spotidwid-signing.pfx'
    if (-not (Test-Path $pfx)) {
        [IO.File]::WriteAllBytes($pfx, [Convert]::FromBase64String($env:WINDOWS_CERTIFICATE))
    }
    $signtool = Get-ChildItem "${env:ProgramFiles(x86)}\Windows Kits\10\bin\*\x64\signtool.exe" |
        Sort-Object FullName -Descending | Select-Object -First 1
    if (-not $signtool) { throw 'signtool.exe not found' }
    & $signtool.FullName sign /fd sha256 /f $pfx /p $env:WINDOWS_CERTIFICATE_PASSWORD `
        /tr http://timestamp.digicert.com /td sha256 /d Spotidwid $File
    exit $LASTEXITCODE
}

Write-Host "No signing certificate configured: leaving $File unsigned."
exit 0
