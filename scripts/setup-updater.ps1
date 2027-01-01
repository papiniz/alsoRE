param([Parameter(Mandatory)][ValidatePattern('^[\w.-]+/[\w.-]+$')][string]$Repo)
$ErrorActionPreference = 'Stop'
Set-Location (Split-Path $PSScriptRoot -Parent)

$key = Join-Path $HOME '.tauri\alsore.key'
if (-not (Test-Path $key)) {
    New-Item -ItemType Directory -Force (Split-Path $key) | Out-Null
    Write-Host 'Choose a password for the signing key. Keep the key and password: without them you cannot publish updates.'
    pnpm tauri signer generate -w $key
    if ($LASTEXITCODE -ne 0) { throw 'key generation failed' }
}
$public = (Get-Content "$key.pub" -Raw).Trim()

$confPath = 'src-tauri/tauri.conf.json'
$conf = Get-Content $confPath -Raw
$conf = $conf -replace '"pubkey": "[^"]*"', "`"pubkey`": `"$public`""
$conf = $conf -replace 'github\.com/[\w.-]+/[\w.-]+/releases', "github.com/$Repo/releases"
Set-Content $confPath $conf -NoNewline
$brandPath = 'brand.json'
$brand = (Get-Content $brandPath -Raw) -replace '"repo": "[^"]*"', "`"repo`": `"$Repo`""
Set-Content $brandPath $brand -NoNewline

Write-Host ''
Write-Host "Configured for $Repo. Now add the private key to the repository secrets:"
Write-Host "  Get-Content '$key' -Raw | gh secret set TAURI_SIGNING_PRIVATE_KEY --repo $Repo"
Write-Host "  gh secret set TAURI_SIGNING_PRIVATE_KEY_PASSWORD --repo $Repo"
