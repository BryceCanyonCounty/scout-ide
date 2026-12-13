# A tag never gets an Azure identity or the updater key.
$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $true
$repo = 'BryceCanyonCounty/scout-ide'
$sha = git rev-parse HEAD
$version = (Get-Content -Raw package.json | ConvertFrom-Json).version
$tag = "v$version"
if ($env:GITHUB_REPOSITORY -cne $repo -or $env:GITHUB_SHA -cne $sha -or
    $version -cnotmatch '^\d+\.\d+\.\d+$' -or $env:GITHUB_REF -cne "refs/tags/$tag") {
    throw 'Tag, commit or repository mismatch.'
}
git merge-base --is-ancestor HEAD origin/main
$deadline = (Get-Date).AddMinutes(125)
do {
    $runs = gh api "repos/$repo/actions/workflows/release.yml/runs?branch=main&event=push&head_sha=$sha" | ConvertFrom-Json
    $run = $runs.workflow_runs | Where-Object {
        $_.head_sha -ceq $sha -and $_.event -ceq 'push' -and $_.head_branch -ceq 'main' -and
        $_.head_repository.full_name -ceq $repo -and $_.path -ceq '.github/workflows/release.yml'
    } | Sort-Object id -Descending | Select-Object -First 1
    if ($run.status -eq 'completed') { break }
    if ((Get-Date) -ge $deadline -or (!$run -and (Get-Date) -gt $deadline.AddMinutes(-120))) {
        throw 'No completed main build. Check the matching push and retry this job.'
    }
    Start-Sleep -Seconds 45
} while ($true)
if ($run.conclusion -ne 'success') { throw 'The main build did not pass.' }
$dir = Join-Path $env:RUNNER_TEMP 'signed-build'
gh run download $run.id --repo $repo --name "Scout-Windows-$sha" --dir $dir
& "$PSScriptRoot/check-publisher.ps1" -ReleaseDir $dir
node scripts/release/check-assets.mjs $dir
if ((gh api "repos/$repo/commits/$tag" --jq .sha) -cne $sha) { throw 'Tag changed during verification.' }
$assets = Get-ChildItem -LiteralPath $dir -File
gh release create $tag --repo $repo --verify-tag --draft --prerelease --title "Scout IDE $version beta" --notes-file "docs/releases/$version.md" $assets.FullName
