# Build both installer versions from today's debug binary. This tests installer
# behavior only. The signed upgrade from a real previous build needs a clean VM.
$ErrorActionPreference = 'Stop'
if ($env:RUNNER_ENVIRONMENT -ne 'github-hosted' -or $env:RUNNER_OS -ne 'Windows') {
    throw 'Only run on a disposable GitHub-hosted Windows runner.'
}
$key = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\Scout IDE'
$folder = Join-Path $env:RUNNER_TEMP 'Scout café test'
if ((Test-Path $key) -or (Test-Path $folder)) { throw 'Expected a clean runner.' }
$current = (Get-Content -Raw package.json | ConvertFrom-Json).version
$override = Join-Path $env:RUNNER_TEMP 'previous.json'
'{"version":"0.1.0"}' | Set-Content -LiteralPath $override -Encoding utf8NoBOM
$resource = Join-Path $env:RUNNER_TEMP 'My bakery\fxmanifest.lua'
New-Item -ItemType Directory -Path (Split-Path $resource) | Out-Null
"game 'rdr3'" | Set-Content -LiteralPath $resource
$before = (Get-FileHash -LiteralPath $resource).Hash
function Invoke-ScoutInstaller($file, $options) {
    $result = Start-Process -FilePath $file -ArgumentList $options -WindowStyle Hidden -PassThru -Wait
    if ($result.ExitCode -ne 0) { throw "Installer exited with $($result.ExitCode)" }
    if ((Get-FileHash -LiteralPath $resource).Hash -ne $before) { throw 'User resource changed.' }
}
foreach ($version in @('0.1.0', $current)) {
    $flags = @()
    $mode = '/S'
    if ($version -eq $current) { $mode = '/S /UPDATE' }
    else { $flags = @('--config', $override) }
    & node node_modules/@tauri-apps/cli/tauri.js bundle --ci --debug --no-sign --features custom-protocol --bundles nsis @flags
    if ($LASTEXITCODE) { throw 'NSIS packaging failed.' }
    $setup = Resolve-Path "src-tauri/target/debug/bundle/nsis/Scout IDE_${version}_x64-setup.exe"
    # NSIS requires an unquoted /D as the final argument, even with spaces.
    Invoke-ScoutInstaller $setup.Path "$mode /D=$folder"
    if ((Get-ItemProperty $key).DisplayVersion -ne $version) { throw 'Incorrect registered version.' }
    # The bundler stamps the install format into the packaged executable.
    $installed = Get-Item -LiteralPath "$folder\scout-ide.exe"
    $source = Get-Item -LiteralPath 'src-tauri/target/debug/scout-ide.exe'
    if ($installed.Length -ne $source.Length -or $installed.VersionInfo.FileVersion -ne $source.VersionInfo.FileVersion) {
        throw 'Installed binary differs in size or version.'
    }
    $notice = Get-FileHash -LiteralPath "$folder\resources\THIRD-PARTY-NOTICES.txt"
    if ($notice.Hash -ne (Get-FileHash 'src-tauri/resources/THIRD-PARTY-NOTICES.txt').Hash) {
        throw 'Installed notices differ.'
    }
    Write-Output "Verified installed Scout $version"
}
Invoke-ScoutInstaller "$folder\uninstall.exe" '/S'
if ((Test-Path $key) -or (Test-Path "$folder\scout-ide.exe")) { throw 'Uninstall incomplete.' }
Write-Output 'Uninstalled Scout and verified resource preservation.'
