# Owner-only approval from a checkout of the reviewed tag. No direct writes to main.
[CmdletBinding(SupportsShouldProcess)]
param([Parameter(Mandatory)][string]$Tag, [string]$SevenZip = '7z.exe')
$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $true
$repo = 'BryceCanyonCounty/scout-ide'
$version = (Get-Content -Raw package.json | ConvertFrom-Json).version
if ($version -cnotmatch '^\d+\.\d+\.\d+$' -or $Tag -cne "v$version") { throw 'Tag mismatch.' }
if ((gh api user --jq .login) -cne 'AndrewR3K') { throw 'AndrewR3K required.' }
$head = git rev-parse HEAD
if ((gh api "repos/$repo/commits/$Tag" --jq .sha) -cne $head -or (git status --porcelain --untracked-files=no)) {
    throw 'Use a clean checkout of the reviewed release commit.'
}
$main = gh api "repos/$repo/branches/main" | ConvertFrom-Json
if (!$main.protected -or $main.commit.sha -cne $head -or (gh api "repos/$repo" --jq .visibility) -cne 'public') {
    throw 'Expected the reviewed commit at the tip of public protected main.'
}
$release = gh release view $Tag --repo $repo --json isDraft,isPrerelease,tagName | ConvertFrom-Json
if (!$release.isPrerelease -or $release.tagName -cne $Tag) { throw 'Expected a Scout prerelease.' }
$dir = [IO.Directory]::CreateTempSubdirectory('scout-approval-').FullName
try {
    gh release download $Tag --repo $repo --dir $dir
    node scripts/release/check-assets.mjs $dir
    $publisher = gh variable get SIGNING_PUBLISHER --repo $repo
    # The offline verifier must still extract and rename temporary files in a dry run.
    & {
        $WhatIfPreference = $false
        & "$PSScriptRoot/check-publisher.ps1" -ReleaseDir $dir -Publisher $publisher -SevenZip $SevenZip
    }
    if (!$PSCmdlet.ShouldProcess("$repo $Tag", 'Publish verified prerelease and propose beta channel PR')) { return }
    if ((gh api "repos/$repo/commits/$Tag" --jq .sha) -cne $head -or
        (gh api "repos/$repo/commits/main" --jq .sha) -cne $head) { throw 'Tag or main changed during verification.' }
    if ($release.isDraft) {
        gh release edit $Tag --repo $repo --draft=false --prerelease --latest=false
    }
    node scripts/release/verify.mjs --published
    $manifest = Join-Path $dir 'latest.json'
    $url = "https://github.com/$repo/releases/download/$Tag/latest.json"
    Invoke-WebRequest -Uri $url -OutFile "$dir/public.json"
    if ((Get-FileHash $manifest).Hash -cne (Get-FileHash "$dir/public.json").Hash) { throw 'Published feed differs.' }
    $branch = "release/beta-$version"
    $path = 'channels/beta.json'
    $content = [Convert]::ToBase64String([IO.File]::ReadAllBytes($manifest))
    $body = @{message="Offer Scout $version to beta users"; branch=$branch; content=$content}
    $old = git ls-tree HEAD -- $path
    if ($old) { $body.sha = ($old -split '\s+')[2] }
    $ref = gh api "repos/$repo/git/matching-refs/heads/$branch" | ConvertFrom-Json
    $existing = $ref | Where-Object ref -ceq "refs/heads/$branch"
    if (!$existing) {
        gh api --method POST "repos/$repo/git/refs" -f "ref=refs/heads/$branch" -f "sha=$head" --silent
    }
    if (!$existing -or $existing.object.sha -ceq $head) {
        $body | ConvertTo-Json | gh api --method PUT "repos/$repo/contents/$path" --input - --silent
    }
    $diff = gh api "repos/$repo/compare/main...$branch" | ConvertFrom-Json
    $remote = gh api "repos/$repo/contents/${path}?ref=$branch" --jq .content
    if ($diff.ahead_by -ne 1 -or $diff.behind_by -ne 0 -or $diff.files.Count -ne 1 -or
        $diff.files[0].filename -cne $path -or ($remote -join '') -cne $content) { throw 'Review the channel branch.' }
    $pr = gh pr list --repo $repo --head $branch --base main --json url --jq '.[].url'
    if ($pr) { Write-Output $pr } else {
        gh pr create --repo $repo --head $branch --base main --title "Offer Scout $version to beta users" --body "Verified the signed installers and public manifest for $Tag. Merge to activate the beta update."
    }
} finally {
    Remove-Item -LiteralPath $dir -Recurse -Force -WhatIf:$false
}
