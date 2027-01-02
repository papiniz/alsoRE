param(
    [string]$Thumbprint,
    [string]$TimestampUrl = "http://timestamp.digicert.com"
)

$ErrorActionPreference = "Stop"
Set-Location $PSScriptRoot

cmd.exe /d /c "`"$PSScriptRoot\build.bat`""
if ($LASTEXITCODE -ne 0) { throw "the driver did not build" }

makecab /f alsore_mon.ddf | Out-Null
$cab = Join-Path $PSScriptRoot "submission\alsore_mon.cab"
if (-not (Test-Path $cab)) { throw "makecab produced no cabinet" }

if ($Thumbprint) {
    $vcvars = "C:\Program Files\Microsoft Visual Studio\2022\Community\VC\Auxiliary\Build\vcvars64.bat"
    cmd.exe /d /c "call `"$vcvars`" >nul 2>&1 && signtool sign /v /fd sha256 /sha1 $Thumbprint /tr $TimestampUrl /td sha256 `"$cab`""
    if ($LASTEXITCODE -ne 0) { throw "signtool failed" }
    Write-Host "Signed $cab. Upload it at https://partner.microsoft.com/dashboard/hardware as an attestation signing submission."
} else {
    Write-Host "Built $cab. Sign it with your EV certificate (pass -Thumbprint) before uploading."
}
