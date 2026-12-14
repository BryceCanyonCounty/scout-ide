# Run only in a fresh, disposable Windows environment.
param(
    [Parameter(Mandatory)][ValidateSet('nsis','msi')][string]$Format,
    [switch]$DisposableVM
)
$ErrorActionPreference = 'Stop'
if ($DisposableVM) {
    if ($env:COMPUTERNAME -notlike 'SCOUT-QA-*' -or (Get-CimInstance Win32_ComputerSystem).Model -ne 'Virtual Machine') {
        throw 'Expected a dedicated Scout Hyper-V test guest.'
    }
} elseif ($env:SCOUT_RUNNER_KIND -ne 'github-hosted' -or $env:RUNNER_OS -ne 'Windows') {
    throw 'Expected a disposable Windows runner.'
}
$root = Join-Path $env:RUNNER_TEMP 'candidate'
$folder = Join-Path $env:RUNNER_TEMP 'Scout café test'
$profileDir = "$env:LOCALAPPDATA\scout-ide"
$version = (Get-Content -Raw "$PSScriptRoot/../../package.json" | ConvertFrom-Json).version
$sample = "$PSScriptRoot/../../examples/river-bakery"
$project = Join-Path $env:RUNNER_TEMP 'My bakery'
$entry = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\Scout IDE'
foreach ($item in $folder,$project,$profileDir,$entry,"$env:ProgramFiles\Scout IDE") {
    if (Test-Path -LiteralPath $item) { throw 'Expected a clean machine.' }
}
if (!$DisposableVM) { & "$PSScriptRoot/check-publisher.ps1" -ReleaseDir $root }
function Assert-Trusted($file) {
    $s = Get-AuthenticodeSignature -LiteralPath $file
    if ($s.Status -ne 'Valid' -or !$s.TimeStamperCertificate -or
        $s.SignerCertificate.GetNameInfo('SimpleName',$false) -cne $env:SIGNING_PUBLISHER) {
        throw "Invalid publisher or timestamp on $(Split-Path $file -Leaf): $($s.Status)"
    }
}
function Invoke-Setup($file,$options) {
    $p = Start-Process -FilePath $file -ArgumentList $options -WindowStyle Hidden -Wait -PassThru
    if ($p.ExitCode -ne 0) { throw "Setup exited with $($p.ExitCode)" }
}
Copy-Item -LiteralPath $sample -Destination $project -Recurse -Force
if (!(Test-Path -LiteralPath "$project/.scout/studio.json" -PathType Leaf)) { throw 'Missing bakery design.' }
$manifest = Get-ChildItem $project -Recurse -Filter fxmanifest.lua -File
if (@($manifest).Count -ne 1) { throw 'Missing bakery sample.' }
function Get-ProjectDigest {
    (Get-ChildItem $project -Recurse -File -Force | Sort-Object FullName | Get-FileHash).Hash -join ','
}
$original = Get-ProjectDigest
$msi = "$root\Scout.IDE_${version}_x64_en-US.msi"
$setup = "$root\Scout.IDE_${version}_x64-setup.exe"
Assert-Trusted $msi
Assert-Trusted $setup
$app = "$folder\scout-ide.exe"
$marker = "$profileDir\preservation.txt"
$value = [guid]::NewGuid().ToString()
foreach ($cycle in 1,2) {
    if ($Format -eq 'nsis') {
        Invoke-Setup $setup "/S /D=$folder"
        if ((Get-ItemProperty $entry).DisplayVersion -ne $version) { throw 'Unexpected registered version.' }
    } else {
        Invoke-Setup msiexec.exe "/i `"$msi`" /qn /norestart INSTALLDIR=`"$folder`""
    }
    Assert-Trusted $app
    if (((Get-Item $app).VersionInfo.FileVersion -split '\.' | Select-Object -First 3) -join '.' -ne $version) {
        throw 'Unexpected installed version.'
    }
    # WebView2 starts before the editor is interactive. Wait for this launch's
    # encrypted session write, even on reinstall where the profile already exists.
    $session = "$profileDir\drafts.bin"
    $previous = if (Test-Path $session) { (Get-Item $session).LastWriteTimeUtc } else { [datetime]::MinValue }
    $p = Start-Process -FilePath $app -ArgumentList ('"' + $manifest.DirectoryName + '"') -PassThru
    try {
        for ($i=0; $i -lt 60; $i++) {
            Start-Sleep 1
            $p.Refresh()
            if ($p.HasExited) { throw "Scout exited during launch ($($p.ExitCode))." }
            if ($p.MainWindowHandle -and (Test-Path "$profileDir\memory.db") -and
                (Test-Path $session) -and (Get-Item $session).LastWriteTimeUtc -gt $previous -and
                (Get-CimInstance Win32_Process -Filter "Name='msedgewebview2.exe' AND ParentProcessId=$($p.Id)")) { break }
        }
        if ($i -ge 60 -or !$p.Responding) { throw 'Scout or WebView2 failed to start.' }
        if ($cycle -eq 1) { Set-Content -LiteralPath $marker -Value $value }
        Write-Host "Verified $Format launch $cycle with signed Scout $version and WebView2."
    } finally {
        if (!$p.HasExited) {
            [void]$p.CloseMainWindow()
            if (!$p.WaitForExit(15000)) { $p.Kill(); throw 'Scout did not close cleanly.' }
        }
    }
    if ($Format -eq 'nsis') {
        Invoke-Setup "$folder\uninstall.exe" '/S'
    } else {
        Invoke-Setup msiexec.exe "/x `"$msi`" /qn /norestart"
    }
    if ((Test-Path $app) -or (Test-Path $entry)) { throw 'Uninstall incomplete.' }
    if ((Get-Content $marker) -ne $value -or (Get-ProjectDigest) -ne $original) {
        throw 'Profile marker or bakery changed.'
    }
    Write-Host "Verified $Format removal $cycle and preserved profile marker and project."
}
