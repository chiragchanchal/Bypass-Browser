<#
.SYNOPSIS
    Signs BypassBrowser.exe with an Authenticode Code Signing Certificate.
    Author: Chirag Chanchal (chiragchanchal2345@gmail.com)

.DESCRIPTION
    Unsigned Windows executables trigger Microsoft Defender SmartScreen
    ("Windows protected your PC" -> "More info -> Run anyway") when downloaded
    from the internet. Signing with a publicly trusted Authenticode certificate
    (from DigiCert, Sectigo, Azure Trusted Signing, or SignPath Foundation's free
    open-source program) eliminates SmartScreen warnings for all users.

.EXAMPLE
    .\scripts\sign_windows.ps1 -ExePath "target\release\BypassBrowser.exe" -PfxPath "cert.pfx" -PfxPassword "secret"
#>
param(
    [Parameter(Mandatory=$true)]
    [string]$ExePath,
    [Parameter(Mandatory=$true)]
    [string]$PfxPath,
    [string]$PfxPassword = "",
    [string]$TimestampServer = "http://timestamp.digicert.com"
)

$signtool = Get-ChildItem "${env:ProgramFiles(x86)}\Windows Kits\10\bin" -Recurse -Filter "signtool.exe" -ErrorAction SilentlyContinue |
    Where-Object { $_.FullName -match "\\x64\\" } |
    Sort-Object FullName -Descending |
    Select-Object -First 1 -ExpandProperty FullName

if (-not $signtool) {
    Write-Error "Windows SDK signtool.exe not found. Install Windows 10/11 SDK."
    exit 1
}

$args = @("sign", "/fd", "SHA256", "/tr", $TimestampServer, "/td", "SHA256", "/f", $PfxPath)
if ($PfxPassword -ne "") {
    $args += @("/p", $PfxPassword)
}
$args += $ExePath

& $signtool @args
if ($LASTEXITCODE -eq 0) {
    Write-Output "Signed successfully: $ExePath"
} else {
    exit $LASTEXITCODE
}
