# Builds Tauri's signing command. Never accepts credentials or private key files.
[CmdletBinding()]
param(
    [Parameter(Mandatory)][string]$Directory,
    [string]$Package,
    [switch]$Rehearse
)
$ErrorActionPreference = 'Stop'
$version = '1.0.151'
$sha = '35375A4BC4E1102DA729FC3D8D9925F774C3BAAE6B8B7FF6398D948CA9AB0D8A'
$root = [IO.Path]::GetFullPath($Directory)
if (Test-Path -LiteralPath $root) { throw 'Use a new, empty signing directory.' }
if ($Rehearse) {
    $endpoint = 'https://wus2.codesigning.azure.net'
    $account = 'offline-check'
    $profile = 'offline-check'
} else {
    $endpoint = $env:SIGNING_ENDPOINT
    $account = $env:SIGNING_ACCOUNT
    $profile = $env:SIGNING_PROFILE
    if ($endpoint -notmatch '^https://[a-z0-9-]+\.codesigning\.azure\.net/?$' -or
        $account -notmatch '^[a-zA-Z0-9_-]+$' -or $profile -notmatch '^[a-zA-Z0-9_-]+$' -or
        [string]::IsNullOrWhiteSpace($env:SIGNING_PUBLISHER)) {
        throw 'Set the Microsoft Artifact Signing endpoint, account, profile and publisher as described in docs/releasing.md.'
    }
}
$sdk = Get-ChildItem -Path "${env:ProgramFiles(x86)}/Windows Kits/10/bin/*/x64/signtool.exe" -File |
    Where-Object { [version]$_.Directory.Parent.Name -ge [version]'10.0.22621.0' } |
    Sort-Object { [version]$_.Directory.Parent.Name } -Descending | Select-Object -First 1
if (!$sdk) { throw 'Install a current Windows SDK with the x64 SignTool.' }
New-Item -ItemType Directory -Path $root | Out-Null
if (!$Package) {
    $name = 'microsoft.artifactsigning.client'
    $Package = Join-Path $root 'client.nupkg'
    Invoke-WebRequest -Uri "https://api.nuget.org/v3-flatcontainer/$name/$version/$name.$version.nupkg" -OutFile $Package
}
if ((Get-FileHash -LiteralPath $Package -Algorithm SHA256).Hash -ne $sha) {
    throw 'The Microsoft Artifact Signing client package does not match its pinned checksum.'
}
[IO.Compression.ZipFile]::ExtractToDirectory((Resolve-Path -LiteralPath $Package).Path, $root)
$lib = (Resolve-Path -LiteralPath (Join-Path $root 'bin/x64/Azure.CodeSigning.Dlib.dll')).Path
$metadata = Join-Path $root 'metadata.json'
@{
    Endpoint = $endpoint
    CodeSigningAccountName = $account
    CertificateProfileName = $profile
    ExcludeCredentials = @('EnvironmentCredential','ManagedIdentityCredential','WorkloadIdentityCredential',
        'SharedTokenCacheCredential','VisualStudioCredential','VisualStudioCodeCredential',
        'AzurePowerShellCredential','AzureDeveloperCliCredential','InteractiveBrowserCredential')
} | ConvertTo-Json | Set-Content -LiteralPath $metadata -Encoding utf8NoBOM
$command = @{
    cmd = $sdk.FullName
    args = @('sign','/fd','SHA256','/tr','http://timestamp.acs.microsoft.com','/td','SHA256',
        '/dlib',$lib,'/dmdf',$metadata,'%1')
}
if ($Rehearse) {
    Write-Output 'Checked SDK, client digest, signing library and argument construction. No signing was attempted.'
    return
}
@{ bundle = @{ windows = @{ signCommand = $command } } } | ConvertTo-Json -Depth 6 |
    Set-Content -LiteralPath (Join-Path $root 'sign.json') -Encoding utf8NoBOM
