# SPDX-License-Identifier: AGPL-3.0-or-later
# Isolated test with a real client and a local download fixture.
param([Parameter(Mandatory)][string]$Client)
$ErrorActionPreference = 'Stop'
$root = Join-Path ([IO.Path]::GetTempPath()) ("ccp test " + [Guid]::NewGuid())
$original = @{}
foreach ($name in 'USERPROFILE', 'PROCESSOR_ARCHITECTURE', 'PROCESSOR_ARCHITEW6432', 'Path') {
    $original[$name] = [Environment]::GetEnvironmentVariable($name)
}
$template = Get-Content -LiteralPath "$PSScriptRoot/../scripts/setup-client.ps1.in" -Raw
$hash = (Get-FileHash -LiteralPath $Client -Algorithm SHA256).Hash.ToLowerInvariant()
$script:requests = @()
$script:corrupt = $false
function Invoke-WebRequest {
    param([switch]$UseBasicParsing, $Uri, $OutFile, $MaximumRedirection, $TimeoutSec)
    $script:requests += $Uri
    if ($script:corrupt) { [IO.File]::WriteAllText($OutFile, 'wrong bytes') }
    else { [IO.File]::Copy($Client, $OutFile) }
}
try {
    $env:USERPROFILE = $root
    $env:PROCESSOR_ARCHITECTURE = 'AMD64'
    $env:PROCESSOR_ARCHITEW6432 = $null
    $dir = Join-Path $root '.local/bin'
    $dest = Join-Path $dir 'ccp-client.exe'
    $setup = [scriptblock]::Create($template.Replace('@RELEASE@','test').Replace('@WINDOWS_X64@',$hash).Replace('@WINDOWS_ARM@',$hash))
    & $setup
    & $setup
    if ($script:requests.Count -ne 1 -or $script:requests[0] -ne 'https://ccp.spl.team/downloads/test/ccp-client-windows-x86_64.exe') {
        throw 'Unexpected x64 download or redundant download.'
    }
    if ((Get-FileHash -LiteralPath $dest).Hash -ne $hash) { throw 'Wrong executable' }
    if ($env:OS -eq 'Windows_NT' -and (Get-Command ccp-client).Source -ne $dest) { throw 'Wrong PATH' }
    [IO.File]::WriteAllText($dest, 'previous')
    $script:corrupt = $true
    try { & $setup; throw 'Corrupt client accepted' }
    catch { if ($_.Exception.Message -notmatch 'checksum mismatch') { throw } }
    if ([IO.File]::ReadAllText($dest) -ne 'previous') { throw 'Lost previous client' }
    $script:corrupt = $false
    $env:PROCESSOR_ARCHITEW6432 = 'ARM64'
    & $setup
    if ($script:requests[-1] -ne 'https://ccp.spl.team/downloads/test/ccp-client-windows-aarch64.exe') { throw 'Wrong ARM64 URL' }
    $backups = @(Get-ChildItem -LiteralPath $dir -Filter '.ccp-backup-*.exe' -Force)
    if ($backups.Count -ne 1 -or [IO.File]::ReadAllText($backups[0].FullName) -ne 'previous') { throw 'Missing backup' }
    if (Get-ChildItem -LiteralPath $dir -Filter '.ccp-install-*' -Force) { throw 'Left a temporary file' }
    $env:PROCESSOR_ARCHITEW6432 = 'unknown'
    try { & $setup; throw 'Unexpected architecture accepted' }
    catch { if ($_.Exception.Message -notmatch 'requires x64') { throw } }
} finally {
    foreach ($name in $original.Keys) { [Environment]::SetEnvironmentVariable($name, $original[$name]) }
    if (Test-Path -LiteralPath $root) { Remove-Item -Recurse -Force -LiteralPath $root }
}
