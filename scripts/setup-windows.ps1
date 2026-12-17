# Spotidwid: install the build tools and build on Windows.
# Run from the repo folder in PowerShell:
#   powershell -ExecutionPolicy Bypass -File scripts\setup-windows.ps1          # build an installer
#   powershell -ExecutionPolicy Bypass -File scripts\setup-windows.ps1 -Dev     # run with live reload
# Uses winget (built into Windows 10 21H2+ and Windows 11). Safe to run again.
param([switch]$Dev, [switch]$SkipInstall)
$ErrorActionPreference = 'Stop'
Set-Location (Join-Path $PSScriptRoot '..')

function Have($cmd) { [bool](Get-Command $cmd -ErrorAction SilentlyContinue) }
function Refresh-Path {
  $env:Path = [Environment]::GetEnvironmentVariable('Path', 'Machine') + ';' + [Environment]::GetEnvironmentVariable('Path', 'User')
}
function Install($id, $extra) {
  Write-Host "Installing $id ..." -ForegroundColor Cyan
  $wingetArgs = @('install', '--id', $id, '-e', '--accept-source-agreements', '--accept-package-agreements')
  if ($extra) { $wingetArgs += @('--override', $extra) }
  winget @wingetArgs
  Refresh-Path
}

if (-not $SkipInstall) {
  if (-not (Have winget)) { throw 'winget is missing. Install "App Installer" from the Microsoft Store, then run this again.' }
  if (-not (Have git)) { Install 'Git.Git' }
  if (-not (Have node)) { Install 'OpenJS.NodeJS.LTS' }
  if (-not (Have rustup)) { Install 'Rustlang.Rustup' }
  $vswhere = "${env:ProgramFiles(x86)}\Microsoft Visual Studio\Installer\vswhere.exe"
  $hasVc = (Test-Path $vswhere) -and (& $vswhere -products * -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath)
  if (-not $hasVc) {
    Install 'Microsoft.VisualStudio.2022.BuildTools' '--quiet --wait --add Microsoft.VisualStudio.Workload.VCTools --includeRecommended'
  }
}

Refresh-Path
foreach ($cmd in 'node', 'npm', 'cargo', 'rustup') {
  if (-not (Have $cmd)) { throw "$cmd still isn't available. Close PowerShell, open a new one and run this script again." }
}
rustup default stable-msvc | Out-Null

Write-Host 'Installing JavaScript packages ...' -ForegroundColor Cyan
npm ci

if (-not (Test-Path '.env') -and (Test-Path '.env.example')) {
  Write-Host 'Tip: copy .env.example to .env if you want to keep your Client ID there instead of in Settings.' -ForegroundColor DarkGray
}

if ($Dev) {
  npm run tauri dev
} else {
  Write-Host 'Building (the first build takes 5-10 minutes) ...' -ForegroundColor Cyan
  npm run tauri build
  $installer = Get-ChildItem 'src-tauri\target\release\bundle\nsis\*.exe' -ErrorAction SilentlyContinue | Select-Object -First 1
  if ($installer) {
    Write-Host "Done. Installer: $($installer.FullName)" -ForegroundColor Green
    explorer.exe /select,"$($installer.FullName)"
  }
}
