<#
.SYNOPSIS
  One-time setup of the GitHub secrets the release workflow needs. Run it yourself:
  it never prints secret values and sends them only to GitHub through the official gh CLI.

.DESCRIPTION
  - Android signing: uses the same keystore that signed the APKs already installed on
    your phone (by default %USERPROFILE%\.android\debug.keystore), so updates keep
    installing over the existing app. Signing with a different key would force an uninstall.
  - RELEASES_TOKEN: a fine-grained personal access token that can publish releases on
    farrietap202/orivon-releases (GITHUB_TOKEN cannot write to another repository).

  Requirements: GitHub CLI (`winget install GitHub.cli`) and `gh auth login` done once.
#>
param(
    [string]$Repo = 'farrietap202/orivon',
    [string]$Keystore = (Join-Path $env:USERPROFILE '.android\debug.keystore'),
    [string]$KeyAlias = 'androiddebugkey'
)
$ErrorActionPreference = 'Stop'

# Works on Windows PowerShell 5.1 and PowerShell 7 (Read-Host -MaskInput is 7-only).
function Read-Secret([string]$Prompt) {
    $secure = Read-Host $Prompt -AsSecureString
    $bstr = [Runtime.InteropServices.Marshal]::SecureStringToBSTR($secure)
    try { [Runtime.InteropServices.Marshal]::PtrToStringBSTR($bstr) } finally { [Runtime.InteropServices.Marshal]::ZeroFreeBSTR($bstr) }
}

if (-not (Get-Command gh -ErrorAction SilentlyContinue)) {
    throw 'GitHub CLI not found. Install it with: winget install GitHub.cli   then run: gh auth login'
}
gh auth status | Out-Null
if ($LASTEXITCODE -ne 0) { throw 'Run "gh auth login" first.' }

if (-not (Test-Path $Keystore)) { throw "Keystore not found: $Keystore" }

Write-Host "Android keystore: $Keystore (alias $KeyAlias)"
if ($Keystore -like '*debug.keystore') {
    # Android SDK debug keystores always use the password "android".
    $storePass = 'android'
    $keyPass = 'android'
} else {
    $storePass = Read-Secret 'Keystore password'
    $keyPass = Read-Secret 'Key password (Enter = same as keystore)'
    if (-not $keyPass) { $keyPass = $storePass }
}

# Values go through --body, never a pipe: Windows PowerShell 5.1 appends CRLF to piped text,
# which corrupts the base64 keystore and the passwords on the Linux runner.
gh secret set ANDROID_KEYSTORE_BASE64 --repo $Repo --body ([Convert]::ToBase64String([IO.File]::ReadAllBytes($Keystore)))
gh secret set ANDROID_KEYSTORE_PASSWORD --repo $Repo --body $storePass
gh secret set ANDROID_KEY_ALIAS --repo $Repo --body $KeyAlias
gh secret set ANDROID_KEY_PASSWORD --repo $Repo --body $keyPass
Write-Host 'Android signing secrets saved.' -ForegroundColor Green

Write-Host ''
Write-Host 'RELEASES_TOKEN lets the workflow publish to farrietap202/orivon-releases.'
Write-Host '  [Enter]  reuse this computer''s GitHub CLI session (simplest)'
Write-Host '  or paste a fine-grained token (Contents: read & write on orivon-releases) for a narrower scope:'
Write-Host '           https://github.com/settings/personal-access-tokens/new'
$token = Read-Secret 'Token (hidden, Enter = use gh session)'
if (-not $token) {
    $token = (gh auth token).Trim()
}
gh secret set RELEASES_TOKEN --repo $Repo --body $token.Trim()
Remove-Variable token -ErrorAction SilentlyContinue
Write-Host 'RELEASES_TOKEN saved. Release setup complete.' -ForegroundColor Green
gh secret list --repo $Repo
