# PowerShell 7 on the Windows account holding the recovery certificate.
param([Parameter(Mandatory)][string]$Archive, [Parameter(Mandatory)][string]$Destination)
$ErrorActionPreference = 'Stop'
$header = [byte[]]::new(396)
$stream = [IO.File]::OpenRead((Resolve-Path -LiteralPath $Archive).Path)
try { $stream.ReadExactly($header, 0, 396) } finally { $stream.Dispose() }
if ([Text.Encoding]::ASCII.GetString($header,0,12) -cne "SCOUT-RSA-1`n") { throw 'Unknown symbol format.' }
$cert = Get-ChildItem Cert:/CurrentUser/My | Where-Object {
    $_.HasPrivateKey -and $_.FriendlyName -eq 'Scout IDE crash symbol recovery' -and
    [Security.Cryptography.X509Certificates.RSACertificateExtensions]::GetRSAPublicKey($_).ExportSubjectPublicKeyInfoPem().Trim() -ceq
        (Get-Content "$PSScriptRoot/symbols-public.txt" -Raw).Replace("`r",'').Trim()
} | Select-Object -First 1
if (!$cert) { throw 'Install the matching Scout IDE crash symbol recovery certificate.' }
$rsa = [Security.Cryptography.X509Certificates.RSACertificateExtensions]::GetRSAPrivateKey($cert)
$previous = $env:SCOUT_SYMBOLS_KEY
try {
    $key = $rsa.Decrypt([byte[]]$header[12..395], [Security.Cryptography.RSAEncryptionPadding]::OaepSHA256)
    $env:SCOUT_SYMBOLS_KEY = [Convert]::ToBase64String($key)
    node "$PSScriptRoot/symbols.mjs" unpack $Archive $Destination
    if ($LASTEXITCODE) { throw 'Symbol verification failed.' }
} finally {
    $env:SCOUT_SYMBOLS_KEY = $previous
    $rsa.Dispose()
}
