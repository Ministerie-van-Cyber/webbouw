# Webbouw installer for Windows.
# Run it from the unzipped (or cloned) folder in PowerShell:
#   powershell -ExecutionPolicy Bypass -File .\install.ps1
#   -NoShortcut   don't create Start menu / desktop shortcuts
#   -Uninstall    remove Webbouw and its shortcuts
param([switch]$NoShortcut, [switch]$Uninstall)
$ErrorActionPreference = "Stop"
Set-Location $PSScriptRoot

$cargoBin = Join-Path $env:USERPROFILE ".cargo\bin"
$exe = Join-Path $cargoBin "webbouw.exe"
$startMenu = Join-Path $env:APPDATA "Microsoft\Windows\Start Menu\Programs\Webbouw.lnk"
$desktop = Join-Path ([Environment]::GetFolderPath("Desktop")) "Webbouw.lnk"
$iconDir = Join-Path $env:LOCALAPPDATA "Webbouw"
$icon = Join-Path $iconDir "webbouw.ico"

if ($Uninstall) {
    Write-Host "Removing Webbouw" -ForegroundColor Cyan
    if (Get-Command cargo -ErrorAction SilentlyContinue) { cargo uninstall webbouw 2>$null }
    Remove-Item $startMenu, $desktop, $icon -ErrorAction SilentlyContinue
    Write-Host "Done. Your pages and projects are untouched."
    exit 0
}

Write-Host "Webbouw installer (Windows)" -ForegroundColor Cyan

if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) {
    if (Test-Path (Join-Path $cargoBin "cargo.exe")) {
        $env:Path = "$cargoBin;$env:Path"
    } else {
        Write-Host "Rust is not installed." -ForegroundColor Yellow
        Write-Host "1. Install the 'Desktop development with C++' workload of Visual Studio Build Tools:"
        Write-Host "   https://visualstudio.microsoft.com/visual-cpp-build-tools/"
        Write-Host "2. Install Rust from https://rustup.rs (or: winget install Rustlang.Rustup)"
        Write-Host "3. Open a new PowerShell window and run this script again."
        exit 1
    }
}

Write-Host "Building Webbouw (the first build takes a few minutes)..." -ForegroundColor Cyan
cargo install --path crates/webbouw --locked --force
# Webbouw used to be called WebCraft: remove the old program and shortcuts (settings move over
# automatically on the first start).
cargo uninstall webcraft 2>$null
Remove-Item (Join-Path $env:APPDATA "Microsoft\Windows\Start Menu\Programs\WebCraft.lnk"), (Join-Path ([Environment]::GetFolderPath("Desktop")) "WebCraft.lnk") -ErrorAction SilentlyContinue
if ($LASTEXITCODE -ne 0) { Write-Host "Build failed." -ForegroundColor Red; exit 1 }
Write-Host "Installed: $exe"

if (-not $NoShortcut) {
    New-Item -ItemType Directory -Force -Path $iconDir | Out-Null
    & $exe --write-icon $icon
    $shell = New-Object -ComObject WScript.Shell
    foreach ($path in @($startMenu, $desktop)) {
        $lnk = $shell.CreateShortcut($path)
        $lnk.TargetPath = $exe
        $lnk.WorkingDirectory = $env:USERPROFILE
        $lnk.Description = "Visual HTML & CSS editor"
        if (Test-Path $icon) { $lnk.IconLocation = $icon }
        $lnk.Save()
    }
    Write-Host "Shortcuts: Start menu and desktop" -ForegroundColor Green
}

Write-Host ""
Write-Host "Done! Start Webbouw from the Start menu or the desktop shortcut." -ForegroundColor Green
