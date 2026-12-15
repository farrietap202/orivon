<#
.SYNOPSIS
  Cuts an Orivon release for Windows, macOS and Android at the same time.

.DESCRIPTION
  1. Writes the new version to VERSION and syncs every manifest (scripts/bump-version.mjs).
  2. Commits, tags vX.Y.Z and pushes branch + tag.
  3. The tag push starts .github/workflows/release.yml, which builds all platforms in
     parallel and publishes them together to farrietap202/orivon-releases only if all succeed.

.EXAMPLE
  ./scripts/release.ps1 0.2.3
#>
param(
    [Parameter(Mandatory = $true)][string]$Version
)
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
Set-Location $root

$Version = $Version.TrimStart('v')
if ($Version -notmatch '^\d+\.\d+\.\d+$') { throw "Version must be MAJOR.MINOR.PATCH, got '$Version'" }

$dirty = git status --porcelain
if ($dirty) { throw "Working tree has uncommitted changes. Commit or stash them first.`n$dirty" }

if (git tag --list "v$Version") { throw "Tag v$Version already exists." }

node scripts/bump-version.mjs $Version
if ($LASTEXITCODE -ne 0) { throw 'bump-version failed' }
node scripts/bump-version.mjs --check "v$Version"
if ($LASTEXITCODE -ne 0) { throw 'version check failed' }

git add -A
git commit -m "release: v$Version"
if ($LASTEXITCODE -ne 0) { throw 'git commit failed' }
git tag -a "v$Version" -m "Orivon v$Version"
$branch = git rev-parse --abbrev-ref HEAD
git push origin $branch
git push origin "v$Version"
if ($LASTEXITCODE -ne 0) { throw 'git push failed' }

Write-Host ""
Write-Host "Tag v$Version pushed. GitHub Actions is now building Windows, macOS and Android." -ForegroundColor Green
Write-Host "Progress: https://github.com/farrietap202/orivon/actions/workflows/release.yml"
Write-Host "When all builds pass it appears at: https://github.com/farrietap202/orivon-releases/releases/tag/v$Version"
