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
# git writes harmless warnings (e.g. CRLF notices) to stderr; Windows PowerShell 5.1 would turn
# them into terminating errors under 'Stop'. Native commands are checked via $LASTEXITCODE instead.
$PSNativeCommandUseErrorActionPreference = $false
function Invoke-Git { $ErrorActionPreference = 'Continue'; & git @args 2>&1 | ForEach-Object { "$_" }; if ($LASTEXITCODE -ne 0) { throw "git $args failed" } }
$root = Split-Path -Parent $PSScriptRoot
Set-Location $root

$Version = $Version.TrimStart('v')
if ($Version -notmatch '^\d+\.\d+\.\d+$') { throw "Version must be MAJOR.MINOR.PATCH, got '$Version'" }

$dirty = Invoke-Git status --porcelain
if ($dirty) { throw "Working tree has uncommitted changes. Commit or stash them first.`n$dirty" }

if (git tag --list "v$Version") { throw "Tag v$Version already exists." }

node scripts/bump-version.mjs $Version
if ($LASTEXITCODE -ne 0) { throw 'bump-version failed' }
node scripts/bump-version.mjs --check "v$Version"
if ($LASTEXITCODE -ne 0) { throw 'version check failed' }

Invoke-Git add -A
Invoke-Git commit -m "release: v$Version"
Invoke-Git tag -a "v$Version" -m "Orivon v$Version"
$branch = (Invoke-Git rev-parse --abbrev-ref HEAD | Select-Object -Last 1).Trim()
Invoke-Git push origin $branch
Invoke-Git push origin "v$Version"

Write-Host ""
Write-Host "Tag v$Version pushed. GitHub Actions is now building Windows, macOS and Android." -ForegroundColor Green
Write-Host "Progress: https://github.com/farrietap202/orivon/actions/workflows/release.yml"
Write-Host "When all builds pass it appears at: https://github.com/farrietap202/orivon-releases/releases/tag/v$Version"
