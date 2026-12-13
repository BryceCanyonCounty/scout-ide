[CmdletBinding()]
param(
    [string]$ReleaseDir = 'src-tauri/target/release/bundle',
    [string]$Publisher = $env:SIGNING_PUBLISHER,
    [string]$SevenZip = '7z.exe',
    [switch]$PassThru
)
$ErrorActionPreference = 'Stop'
if ([string]::IsNullOrWhiteSpace($Publisher)) { throw 'Specify the verified Windows publisher name.' }
$root = (Resolve-Path -LiteralPath $ReleaseDir).Path
$version = (Get-Content -Raw -LiteralPath "$PSScriptRoot/../../package.json" | ConvertFrom-Json).version
function Confirm-ScoutPublisher([string]$Path) {
    $signature = Get-AuthenticodeSignature -LiteralPath $Path
    if ($signature.Status -ne 'Valid' -or !$signature.TimeStamperCertificate) {
        throw "Missing a trusted, timestamped Windows signature on $(Split-Path $Path -Leaf)."
    }
    $cert = $signature.SignerCertificate
    if ($cert.GetNameInfo([Security.Cryptography.X509Certificates.X509NameType]::SimpleName,$false) -cne $Publisher) {
        throw 'Unexpected Windows publisher.'
    }
    if ($cert.Subject -match '(?:^|,\s*)(?:STREET|PostalCode|E|OID\.2\.5\.4\.(?:9|17))=') {
        throw 'Unexpected street address, postal code or email in signing certificate.'
    }
    Write-Host "Verified trusted publisher and timestamp on $(Split-Path $Path -Leaf)"
}
function Expand-ScoutFile($archive, $type, $member, $destination) {
    & $SevenZip e "-t$type" "-o$destination" -y $archive $member | Out-Null
    if ($LASTEXITCODE -ne 0 -or !(Test-Path -LiteralPath "$destination/$member" -PathType Leaf)) {
        throw "Cannot extract $member from $type."
    }
}
# Tauri restores an unsigned executable after packaging. Inspect both embedded
# binaries independently, without running either installer.
$msi = @(Get-ChildItem -LiteralPath $root -Recurse -File -Filter '*.msi')
$nsis = @(Get-ChildItem -LiteralPath $root -Recurse -File -Filter '*.exe')
if ($msi.Count -ne 1 -or $nsis.Count -ne 1) { throw 'Expected one MSI and one NSIS installer.' }
Confirm-ScoutPublisher $msi[0].FullName
Confirm-ScoutPublisher $nsis[0].FullName
$temp = [IO.Directory]::CreateTempSubdirectory('scout-verify-').FullName
try {
    Expand-ScoutFile $msi[0].FullName Compound app.cab $temp
    Expand-ScoutFile "$temp/app.cab" Cab Path $temp
    Rename-Item -LiteralPath "$temp/Path" -NewName 'msi-app.exe'
    Expand-ScoutFile $nsis[0].FullName Nsis scout-ide.exe $temp
    foreach ($path in "$temp/msi-app.exe", "$temp/scout-ide.exe") {
        Confirm-ScoutPublisher $path
        if ((((Get-Item -LiteralPath $path).VersionInfo.FileVersion -split '\.')[0..2] -join '.') -ne $version) {
            throw 'Unexpected packaged application version.'
        }
    }
    if ($PassThru) { (Get-Item -LiteralPath "$temp/msi-app.exe").Length }
} finally {
    Remove-Item -LiteralPath $temp -Recurse -Force
}
