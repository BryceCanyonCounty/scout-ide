[CmdletBinding()]
param([string]$ReleaseDir = 'src-tauri/target/release', [long]$SignedAppSize = 0)
# Read-only. Never start an installer on the build machine.
Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'
$root = (Resolve-Path -LiteralPath $ReleaseDir).Path
$version = (Get-Content -Raw -LiteralPath "$PSScriptRoot/../../package.json" | ConvertFrom-Json).version
$nsis = Get-Item -LiteralPath "$root/bundle/nsis/Scout IDE_${version}_x64-setup.exe"
$msi = Get-Item -LiteralPath "$root/bundle/msi/Scout IDE_${version}_x64_en-US.msi"
$app = Get-Item -LiteralPath "$root/scout-ide.exe"
if ($nsis.Length -lt 1MB -or $msi.Length -lt 1MB -or $app.Length -lt 1MB) {
    throw 'Missing Windows binary payload.'
}
if (($app.VersionInfo.FileVersion -split '\.' | Select-Object -First 3) -join '.' -ne $version) {
    throw 'Packaged executable version differs from the beta version.'
}
$installer = New-Object -ComObject WindowsInstaller.Installer
$db = $installer.OpenDatabase($msi.FullName,0)
$props = @{}
$view = $db.OpenView('SELECT `Property`, `Value` FROM `Property`')
$view.Execute()
while ($null -ne ($row = $view.Fetch())) {
    $props[$row.StringData(1)] = $row.StringData(2)
}
$view.Close()
$expected = @{
    ProductName = 'Scout IDE'
    Manufacturer = 'BCC Scripts'
    ProductVersion = $version
    UpgradeCode = '{E04D9955-E4E8-5334-88DA-549457C82737}'
    ALLUSERS = '1'
}
foreach ($key in $expected.Keys) {
    if ($props[$key] -cne $expected[$key]) { throw "Unexpected MSI $key." }
}
$view = $db.OpenView('SELECT `FileName`, `FileSize` FROM `File`')
$view.Execute()
$files = @{}
while ($null -ne ($row = $view.Fetch())) {
    $name = ($row.StringData(1) -split '\|')[-1]
    if ($files.ContainsKey($name)) { throw "Unexpected duplicate MSI payload $name." }
    $files[$name] = $row.IntegerData(2)
}
$view.Close()
$notices = Get-Item -LiteralPath "$PSScriptRoot/../../src-tauri/resources/THIRD-PARTY-NOTICES.txt"
if (!$SignedAppSize) { $SignedAppSize = $app.Length }
if ($files.Count -ne 2 -or $files[$app.Name] -ne $SignedAppSize -or $files[$notices.Name] -ne $notices.Length) {
    throw "Unexpected MSI files or sizes. Found $($files.Keys -join ', ')."
}
$nsi = Get-Content -LiteralPath "$root/nsis/x64/installer.nsi"
foreach ($entry in @(('VERSION "' + $version + '"'), 'BUNDLEID "com.bccscripts.scout-ide"', 'INSTALLMODE "currentUser"', 'MAINBINARYNAME "scout-ide"')) {
    if ($nsi -cnotcontains "!define $entry") { throw "Unexpected NSIS definition for $entry." }
}
$payload = @($nsi | Where-Object { $_ -match '^\s*File\s+' })
if ($payload.Count -ne 2 -or $payload[0].Trim() -cne 'File "${MAINBINARYSRCPATH}"' -or
    $payload[1] -notmatch '^\s*File /a "/oname=resources\\THIRD-PARTY-NOTICES\.txt" "[^"]+\\resources\\THIRD-PARTY-NOTICES\.txt"$') {
    throw 'Only the Scout app and notices are allowed in the NSIS payload.'
}
Write-Output "Checked Scout $version MSI upgrade family, MSI file sizes, NSIS build instructions and per-user install mode."
