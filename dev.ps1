# Scout IDE — 1-Command Tauri v2 Desktop Launcher (Windows)
# Automatically loads MSVC 2022 BuildTools if link.exe is not already on PATH.
$ErrorActionPreference = "Stop"
Set-Location $PSScriptRoot

if (-not (Get-Command link.exe -ErrorAction SilentlyContinue)) {
    $vcvars = "C:\Program Files (x86)\Microsoft Visual Studio\2022\BuildTools\VC\Auxiliary\Build\vcvars64.bat"
    if (-not (Test-Path $vcvars)) {
        $vcvars = "C:\Program Files\Microsoft Visual Studio\2022\Community\VC\Auxiliary\Build\vcvars64.bat"
    }
    if (Test-Path $vcvars) {
        Write-Host "[Scout IDE] Loading MSVC x64 environment..." -ForegroundColor Yellow
        cmd.exe /c "`"$vcvars`" && npm.cmd run tauri dev"
        exit $LASTEXITCODE
    }
}

npm.cmd run tauri dev
