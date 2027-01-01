param([Parameter(Mandatory)][string]$Tag, [Parameter(Mandatory)][string]$Repo)
$ErrorActionPreference = 'Stop'
$bundle = 'target/release/bundle'
$out = 'target/release/publish'
if (Test-Path $out) { Remove-Item -Recurse -Force $out }
New-Item -ItemType Directory $out | Out-Null

$version = $Tag.TrimStart('v')
$installer = Get-Item "$bundle/nsis/alsoRE_${version}_x64-setup.exe"
$setup = Get-Item "$bundle/alsoRE-Setup_${version}_x64.exe"
Copy-Item $installer, $setup $out
Copy-Item $setup "$out/alsoRE-Setup.exe"

if (Test-Path "$($installer.FullName).sig") {
    Copy-Item "$($installer.FullName).sig" $out
    @{
        version   = $version
        pub_date  = (Get-Date).ToUniversalTime().ToString('yyyy-MM-ddTHH:mm:ssZ')
        platforms = @{
            'windows-x86_64' = @{
                signature = (Get-Content "$($installer.FullName).sig" -Raw).Trim()
                url       = "https://github.com/$Repo/releases/download/$Tag/$($installer.Name)"
            }
        }
    } | ConvertTo-Json -Depth 4 | Set-Content "$out/latest.json"
}

Get-ChildItem $out -Filter *.exe | ForEach-Object {
    "$((Get-FileHash $_.FullName -Algorithm SHA256).Hash.ToLower())  $($_.Name)"
} | Set-Content "$out/SHA256SUMS.txt"
