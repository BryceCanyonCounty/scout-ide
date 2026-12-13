[CmdletBinding()]
param([string]$ReleaseDir = 'src-tauri/target/release', [string]$Publisher = $env:SIGNING_PUBLISHER)
$ErrorActionPreference = 'Stop'
if ([string]::IsNullOrWhiteSpace($Publisher)) { throw 'Specify the verified Windows publisher name.' }
$files = @(
    Get-Item -LiteralPath (Join-Path $ReleaseDir 'scout-ide.exe')
    Get-ChildItem -LiteralPath (Join-Path $ReleaseDir 'bundle/nsis') -Filter '*.exe' -File
    Get-ChildItem -LiteralPath (Join-Path $ReleaseDir 'bundle/msi') -Filter '*.msi' -File
)
if ($files.Count -ne 3 -or $files[1].Extension -ne '.exe' -or $files[2].Extension -ne '.msi') {
    throw 'Expected one app, one NSIS installer and one MSI in a clean build.'
}
foreach ($item in $files) {
    $signature = Get-AuthenticodeSignature -LiteralPath $item.FullName
    if ($signature.Status -ne 'Valid' -or !$signature.TimeStamperCertificate) {
        throw "Missing a trusted, timestamped Windows signature on $($item.Name)."
    }
    $subject = $signature.SignerCertificate.GetNameInfo([Security.Cryptography.X509Certificates.X509NameType]::SimpleName,$false)
    if ($subject -cne $Publisher) { throw "Unexpected Windows publisher for $($item.Name)." }
    Write-Output "Verified $($item.Name) from $subject"
}
