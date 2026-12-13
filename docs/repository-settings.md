# GitHub repository settings

This guide records Scout's merge policy and the settings to verify when preparing the public repository.

## Pull requests and releases

| Scope | Policy |
| --- | --- |
| `main` | Merge through a pull request, use squash, and resolve review threads. Maintain a linear history and prevent deletion and force pushes. |
| Required CI | Require GitHub Actions' `Type-check, build and test` job. Branches must be up to date before merging. Keep this required context in sync with the [Windows Checks job](../.github/workflows/ci.yml). |
| Approving reviews | Start with optional reviews while Scout has one maintainer with write access. Once a second reviewer with write access is available, set the minimum to one approval. Dismiss stale approvals after new pushes. |
| `v*` tags | Maintainers can create release tags. Updates and deletion are blocked after creation. For a corrected release, create the next version and tag it. |
| Bypass | The branch and tag rulesets start without bypass actors. |

Repository settings use squash merges with the PR title and body, allow GitHub's update-branch button, and give workflows read-only permissions by default. The release workflow declares the write permission it needs. GitHub Actions cannot approve pull requests. Dependabot alerts are enabled.

## Activate the GitHub rules

GitHub Free for organizations supports branch and tag rulesets on public repositories. GitHub Team and Enterprise Cloud also support them on private repositories. On an eligible repository, open [Settings → Rules → Rulesets](https://github.com/BryceCanyonCounty/scout-ide/settings/rules) and use **Import a ruleset** to import these files. Check that each ruleset is **Active**. [GitHub's ruleset instructions](https://docs.github.com/en/repositories/configuring-branches-and-merges-in-your-repository/managing-rulesets/creating-rulesets-for-a-repository)

- [Protect main](../.github/rulesets/main.json)
- [Protect release tags](../.github/rulesets/release-tags.json)

To use GitHub CLI for the first import, run this from the repository root with repository admin access:

```powershell
$repo = 'BryceCanyonCounty/scout-ide'
gh api --paginate "repos/$repo/rulesets" --jq '.[] | {name,id,enforcement}'
gh api --method POST "repos/$repo/rulesets" --input .github/rulesets/main.json
gh api --method POST "repos/$repo/rulesets" --input .github/rulesets/release-tags.json
gh api "repos/$repo/rules/branches/main" --jq '.[].type'
```

If a ruleset already exists, update it in Settings using the same policy. After activation, verify an ordinary PR to `main` shows the required Windows check and that GitHub blocks merging while the PR is behind `main` or has an unresolved review thread. Confirm that both rulesets have the intended ref targets and bypass settings.

## Before changing visibility

Audit a complete clone with all branch and tag refs. A shallow checkout or a PR check only covers part of the history. Keep the results local.

```powershell
git rev-parse --is-shallow-repository
npm.cmd run audit:tree
npm.cmd run audit:tree -- --history
npm.cmd run test:release
npm.cmd run test:evaluation
npm.cmd audit
npm.cmd run notices -- --check
```

The first audit inspects the Git index. The second checks locally available refs for credentials, machine paths, training sources and private or generated files. Investigate every finding. Check PR heads and descriptions, issues, logs, caches, artifacts, historical binaries and releases separately. Run a dedicated secret scanner with redaction enabled. If a real key appears, revoke or rotate it before any history cleanup. Removing a file in a new commit leaves the original accessible.

Confirm that the material in every public revision can be redistributed, including artwork and external datasets. Keep training code, raw evaluations, participant exports and unencrypted crash symbols private. If private material must stay inaccessible, stop before changing visibility and agree on a clean publication plan with the owner. A new repository requires new signing trust and a review of updater URLs.

## Public launch checks

1. Review repository history, branches, tags, release assets, and Actions logs and artifacts for private material before changing visibility. Removing files from `main` leaves earlier commits in history. [GitHub's visibility change guide](https://docs.github.com/en/repositories/managing-your-repositorys-settings-and-features/managing-repository-settings/setting-repository-visibility)
2. Enable private vulnerability reporting in the repository's security settings. Verify the **Report a vulnerability** entry point and follow [Scout's security policy](../SECURITY.md). [GitHub's private reporting setup](https://docs.github.com/en/code-security/how-tos/report-and-fix-vulnerabilities/configure-vulnerability-reporting/configure-for-a-repository)
3. Enable repository push protection for secret scanning. Review any findings from the public repository scan. [GitHub security and analysis settings](https://docs.github.com/en/repositories/managing-your-repositorys-settings-and-features/enabling-features-for-your-repository/managing-security-and-analysis-settings-for-your-repository)
4. In Actions settings, require maintainer approval for workflows from first-time contributors. Use an ordinary fork PR to confirm the contributor can see the check and that the check runs after approval. [GitHub's fork workflow approval settings](https://docs.github.com/en/repositories/managing-your-repositorys-settings-and-features/enabling-features-for-your-repository/managing-github-actions-settings-for-a-repository)
5. If publishing installers, follow the [Windows release guide](releasing.md) and verify the updater manifest and its signed installer can be downloaded anonymously.
