#requires -Version 5.1
# SPDX-License-Identifier: AGPL-3.0-or-later
# Isolated installer tests: release I/O and tools are mocked; host edits use fixtures.
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
$root = Split-Path -Parent $PSScriptRoot
$tokens = $null
$parseErrors = $null
$ast = [Management.Automation.Language.Parser]::ParseFile(
    (Join-Path $root 'install.ps1'), [ref]$tokens, [ref]$parseErrors)
if ($parseErrors.Count) { throw 'Installer does not parse.' }
# Load definitions only. Production has no switch that bypasses verification.
$functions = $ast.FindAll({ param($node) $node -is [Management.Automation.Language.FunctionDefinitionAst] }, $false)
foreach ($definition in $functions) { . ([scriptblock]::Create($definition.Extent.Text)) }
# Exercise native exit/stderr handling on the current PowerShell engine before
# replacing release tools with mocks. No release code is executed by these tests.
function Test-CcpNativeExit {
    param([string]$Engine, [bool]$NativeErrorPreference)
    $ErrorActionPreference = 'Stop'
    $PSNativeCommandUseErrorActionPreference = $NativeErrorPreference
    Invoke-CcpNative $Engine @('-NoProfile', '-NonInteractive', '-Command', "[Console]::Error.WriteLine('fixture stderr'); exit 0")
    if ($LASTEXITCODE -ne 0) { throw 'Successful native command returned a failure exit code.' }
    $encoding = [Console]::OutputEncoding.CodePage
    $captured = Invoke-CcpNative $Engine @('-NoProfile', '-NonInteractive', '-Command', "[Console]::OutputEncoding = [Text.UTF8Encoding]::new(`$false); [Console]::WriteLine([char]0x00e9)") -Capture
    if ($LASTEXITCODE -ne 0 -or $captured -ne [string][char]0x00e9) { throw 'Native UTF-8 output was not captured correctly.' }
    if ([Console]::OutputEncoding.CodePage -ne $encoding) { throw 'Native capture changed caller output encoding.' }
    $nativeFailed = $false
    try { Invoke-CcpNative $Engine @('-NoProfile', '-NonInteractive', '-Command', 'exit 5') }
    catch {
        $nativeFailed = $true
        if ($_.Exception.Message -ne 'A required external command failed.') {
            throw 'Native failure did not throw the installer error.'
        }
    }
    if (-not $nativeFailed) { throw 'Native failure exit code was ignored.' }
    if ($LASTEXITCODE -ne 5) { throw 'Expected native exit code 5 was not observed.' }
    if ($PSNativeCommandUseErrorActionPreference -ne $NativeErrorPreference -or $ErrorActionPreference -ne 'Stop') {
        throw 'Native command handling changed caller error preferences.'
    }
    $missingFailed = $false
    try { Invoke-CcpNative 'ccp-fixture-missing-command-4ccac7' @() }
    catch { $missingFailed = $true }
    if (-not $missingFailed) { throw 'Missing native verifier was accepted.' }
}
$nativeRunner = ${function:Invoke-CcpNative}
$script:CcpUpgrade = $null
$systemPython = Resolve-CcpApplication 'python'
$engine = (Get-Process -Id $PID).Path
foreach ($nativeErrorPreference in @($false, $true)) { Test-CcpNativeExit $engine $nativeErrorPreference }
$CcpRepository = 'Squid-Proxy-Lovers/ccp'
$CcpClientAsset = 'ccp-client-windows-x86_64.exe'
$testRoot = Join-Path ([IO.Path]::GetTempPath()) "ccp-installer-test-$([Guid]::NewGuid().ToString('N'))"
$profileDirectory = Join-Path $testRoot ('profile with spaces ' + [char]0x00e9)
$InstallDir = Join-Path $profileDirectory 'bin'
$script:NativeCalls = [Collections.Generic.List[object]]::new()
$script:RejectAttestation = $false
$script:RejectCodex = $false
$script:CodexListOverride = $null
$script:RejectPythonVersion = $false
$script:BuildFailure = ''
$script:BuildFailureReached = $false
$script:CodexFailureReached = $false
$script:WorkspaceChecks = 0
$script:BridgeBytes = 'fixture'
$script:DownloadUrls = [Collections.Generic.List[string]]::new()
$savedEnvironment = @{}
foreach ($name in @('OS', 'PROCESSOR_ARCHITECTURE', 'PROCESSOR_ARCHITEW6432', 'USERPROFILE', 'LOCALAPPDATA', 'APPDATA', 'Path')) {
    $savedEnvironment[$name] = [Environment]::GetEnvironmentVariable($name, 'Process')
}

function Confirm-TestCondition {
    param([bool]$Condition, [string]$Message)
    if (-not $Condition) { throw $Message }
}
function Test-CcpBootstrapRef {
    param([string]$Ref, [string]$SourceVersion)
    $stableVersion = $SourceVersion -creplace '-rc\.[0-9]+$', ''
    return ($Ref -cmatch '^[0-9a-f]{40}$' -or
        ($Ref -cmatch '^v[0-9]+\.[0-9]+\.[0-9]+$' -and $Ref -ceq "v$stableVersion"))
}
function Test-CcpApplicationResolution {
    param([string]$Root, [string]$Interpreter)
    $directory = Join-Path $Root 'application-resolution'
    $first = Join-Path $directory 'first interpreter'
    $second = Join-Path $directory 'second interpreter'
    $aliases = Join-Path $directory 'Microsoft\WindowsApps'
    $name = if ([Environment]::OSVersion.Platform -eq [PlatformID]::Win32NT) { 'python.exe' } else { 'python' }
    $otherName = if ($name.EndsWith('.exe')) { 'ccp-fixture-app.exe' } else { 'ccp-fixture-app' }
    New-Item -ItemType Directory -Force -Path $first, $second, $aliases | Out-Null
    $firstPython = Join-Path $first $name
    $secondPython = Join-Path $second $name
    $stub = Join-Path $aliases $name
    [IO.File]::Copy($Interpreter, $firstPython, $false)
    [IO.File]::Copy($Interpreter, $secondPython, $false)
    [IO.File]::Copy($Interpreter, (Join-Path $first $otherName), $false)
    [IO.File]::Copy($Interpreter, (Join-Path $second $otherName), $false)
    # Model the zero-byte Store entry without launching it or requiring symlink privileges.
    [IO.File]::WriteAllText($stub, '')
    if ([Environment]::OSVersion.Platform -ne [PlatformID]::Win32NT) {
        foreach ($file in @($firstPython, $secondPython, $stub, (Join-Path $first $otherName), (Join-Path $second $otherName))) {
            [IO.File]::SetUnixFileMode($file, [IO.UnixFileMode]493)
        }
    }
    $savedPath = $env:PATH
    $savedLocal = $env:LOCALAPPDATA
    try {
        $env:LOCALAPPDATA = $directory
        $env:PATH = @($first, $second, $aliases) -join [IO.Path]::PathSeparator
        Confirm-TestCondition (@(Get-Command python -CommandType Application -All).Count -eq 3) 'PATH fixture did not expose several Python applications.'
        Confirm-TestCondition ((Resolve-CcpApplication python) -eq $firstPython) 'First real Python on PATH was not selected.'
        Confirm-TestCondition (@(Resolve-CcpApplication python).Count -eq 1) 'Python resolution returned several executables.'
        Confirm-TestCondition ((Resolve-CcpApplication ccp-fixture-app) -eq (Join-Path $first $otherName)) 'Other applications did not resolve to the first PATH match.'
        $env:PATH = $aliases
        $message = ''
        try { Resolve-CcpApplication python } catch { $message = $_.Exception.Message }
        Confirm-TestCondition ($message.Contains('Install Python 3.10 or newer')) 'Only a Store alias did not fail with Python installation guidance.'
        $env:PATH = @($aliases, $first, $second) -join [IO.Path]::PathSeparator
        Confirm-TestCondition ((Resolve-CcpApplication python) -eq $firstPython) 'Store alias before a real interpreter was selected.'
        $message = ''
        try { Resolve-CcpApplication ccp-fixture-missing-app } catch { $message = $_.Exception.Message }
        Confirm-TestCondition ($message.Contains('was not found on PATH')) 'Missing application did not fail with clear guidance.'
    } finally {
        $env:PATH = $savedPath
        [Environment]::SetEnvironmentVariable('LOCALAPPDATA', $savedLocal, 'Process')
        Remove-Item -LiteralPath $directory -Recurse -Force
    }
}
function Confirm-TestFailure {
    param([scriptblock]$Action, [string]$Message)
    $failed = $false
    try { & $Action } catch { $failed = $true; $script:LastFailureMessage = $_.Exception.Message }
    Confirm-TestCondition $failed $Message
}
function Get-TestUpgradeSnapshot {
    param([string]$BinDirectory)
    $files = @{}
    $targets = Get-CcpUpgradeTarget $BinDirectory
    foreach ($key in $targets.Keys) { $files[$key] = Get-CcpFileDigest $targets[$key] }
    $state = Get-CcpInstallState $BinDirectory
    $venv = Split-Path -Parent (Split-Path -Parent (Split-Path -Parent $state.mcp_command))
    $tree = @{}
    foreach ($file in Get-ChildItem -LiteralPath $venv -File -Recurse -Force) {
        $tree[$file.FullName] = Get-CcpFileDigest $file.FullName
    }
    $parent = Join-Path $env:USERPROFILE '.ccp-mcp/generations'
    return @{
        files = $files; command = $state.mcp_command; bridge = (Get-CcpFileDigest $state.mcp_command); tree = $tree
        generations = @(Get-ChildItem -LiteralPath $parent -Directory -Force).Count
    }
}
function Confirm-TestUpgradeSnapshot {
    param($Before, [string]$BinDirectory)
    $after = Get-TestUpgradeSnapshot $BinDirectory
    foreach ($key in $Before.files.Keys) {
        Confirm-TestCondition ($after.files[$key] -eq $Before.files[$key]) "Failed upgrade changed previous $key bytes."
    }
    Confirm-TestCondition ($after.tree.Count -eq $Before.tree.Count) 'Failed upgrade changed the previous venv inventory.'
    foreach ($file in $Before.tree.Keys) {
        Confirm-TestCondition ($after.tree[$file] -eq $Before.tree[$file]) 'Failed upgrade changed previous venv bytes.'
    }
    Confirm-TestCondition ($after.command -eq $Before.command -and $after.bridge -eq $Before.bridge) 'Failed upgrade changed the active MCP bridge.'
    Confirm-TestCondition ($after.generations -eq $Before.generations) 'Failed upgrade retained a candidate generation.'
    Confirm-TestCondition (-not (Test-Path -LiteralPath (Join-Path $BinDirectory '.ccp-upgrade.json'))) 'Successful rollback retained its journal.'
    Confirm-TestCondition ((Get-Content -Encoding UTF8 -LiteralPath (Join-Path $env:USERPROFILE '.ccp-mcp/venv/Scripts/ccp-mcp-server.exe') -Raw) -eq 'legacy bridge') 'Upgrade modified the legacy venv.'
}
function Set-TestReleaseClient {
    [CmdletBinding(SupportsShouldProcess)]
    param([string]$Stage, $Manifest, [string]$ManifestPath, [string]$Body)
    if (-not $PSCmdlet.ShouldProcess($Stage, 'Prepare fixture release bytes')) { return }
    $source = Join-Path $Stage $CcpClientAsset
    [IO.File]::WriteAllText($source, $Body)
    $Manifest.artifacts[$CcpClientAsset] = @{size = (Get-Item $source).Length; sha256 = (Get-CcpFileHash -LiteralPath $source)}
    $Manifest | ConvertTo-Json -Depth 10 | Set-Content -LiteralPath $ManifestPath
}
function Get-CcpFileHash {
    param([string]$LiteralPath)
    return (Get-FileHash -LiteralPath $LiteralPath -Algorithm SHA256).Hash.ToLowerInvariant()
}
function Confirm-TestUpgradePair {
    param([string]$Stage, [string]$BinDirectory, [string]$Bridge)
    $hash = Get-CcpFileDigest (Join-Path $Stage $CcpClientAsset)
    Confirm-TestCondition ((Get-CcpFileDigest (Join-Path $BinDirectory 'ccp-client.exe')) -eq $hash) 'Retry did not install the expected client.'
    Confirm-TestCondition ((Get-CcpFileDigest (Join-Path $BinDirectory 'ccp.exe')) -eq $hash) 'Retry left the alias and client inconsistent.'
    $state = Get-CcpInstallState $BinDirectory
    Confirm-TestCondition ((Get-CcpFileDigest $state.mcp_client) -eq $hash) 'MCP did not retain its verified matching client.'
    Confirm-TestCondition ($state.client_sha256 -eq $hash -and $state.alias_sha256 -eq $hash) 'Ownership hashes did not converge.'
    Confirm-TestCondition ((Get-Content -Encoding UTF8 -LiteralPath $state.mcp_command -Raw) -eq $Bridge) 'Retry did not activate the matching MCP bridge.'
    $claude = Get-Content -Encoding UTF8 -LiteralPath (Join-Path $env:USERPROFILE '.claude.json') -Raw | ConvertFrom-Json
    Confirm-TestCondition ($claude.mcpServers.ccp.env.CCP_CLIENT_BIN -eq $state.mcp_client) 'Owned host config did not pin the matching client.'
    Confirm-TestCondition ($claude.mcpServers.ccp.command -eq $state.mcp_command) 'Owned host config did not switch to the matching bridge.'
    Confirm-TestCondition ($claude.other -eq 'keep') 'Upgrade lost unrelated host configuration.'
    $claudeText = Get-Content -Encoding UTF8 -LiteralPath (Join-Path $profileDirectory '.claude.json') -Raw
    $lastSeen = [regex]::Match($claudeText, '"lastSeen"\s*:\s*"([^"]*)"').Groups[1].Value
    Confirm-TestCondition ($lastSeen -ceq '2026-11-12T01:02:03.1200000+02:00') 'An untouched ISO timestamp string was reformatted.'
    $cursor = Get-Content -Encoding UTF8 -LiteralPath (Join-Path $env:USERPROFILE '.cursor/mcp.json') -Raw | ConvertFrom-Json
    Confirm-TestCondition ($cursor.mcpServers.ccp.command -eq $state.mcp_command) 'Owned Cursor config did not switch to the matching bridge.'
    $codex = Get-Content -Encoding UTF8 -LiteralPath (Join-Path $env:USERPROFILE '.codex/config.toml') -Raw
    $command = [regex]::Match($codex, '(?m)^command = (".*")$').Groups[1].Value | ConvertFrom-Json
    Confirm-TestCondition ($command -eq $state.mcp_command) 'Owned Codex config did not switch to the matching bridge.'
    Confirm-TestCondition (-not (Test-Path -LiteralPath (Join-Path $BinDirectory '.ccp-upgrade.json'))) 'Retry did not finish recovery.'
}
function Test-CcpUpgradeRollback {
    param([string]$Stage, [string]$BinDirectory, $Manifest, [string]$ManifestPath)
    $targets = Get-CcpUpgradeTarget $BinDirectory
    # Register a byte-identical verified alias even when the host already has ccp on PATH.
    [IO.File]::Copy($targets.client, $targets.alias, $true)
    $record = Get-CcpInstallState $BinDirectory
    $record.alias_sha256 = Get-CcpFileDigest $targets.alias
    [IO.File]::WriteAllText($targets.install, ($record | ConvertTo-Json))
    $script:SavedUpgradePublisher = ${function:Publish-CcpFile}
    $script:PublishFailureDestination = ''
    $script:PublishFailureFired = $false
    $script:BlockRestore = $false
    $script:UpgradeClientPath = $targets.client
    Set-Item Function:Publish-CcpFile {
        param([string]$Source, [string]$Destination)
        if ($script:BlockRestore -and $Destination -eq $script:UpgradeClientPath -and (Split-Path -Leaf $Source) -eq 'client') {
            throw 'Fixture blocked rollback until retry.'
        }
        if ($Destination -eq $script:PublishFailureDestination -and -not $script:PublishFailureFired) {
            $script:PublishFailureFired = $true
            throw 'Fixture interrupted publication.'
        }
        & $script:SavedUpgradePublisher $Source $Destination
    }
    try {
        $before = Get-TestUpgradeSnapshot $BinDirectory
        Set-TestReleaseClient $Stage $Manifest $ManifestPath 'transactional client'
        $script:BridgeBytes = 'transactional bridge'
        $script:PublishFailureDestination = $targets.alias
        Confirm-TestFailure { Install-CcpWindows stable '' $BinDirectory } 'Second executable publication did not fail.'
        Confirm-TestCondition $script:PublishFailureFired 'Second executable failure injection was not reached.'
        Confirm-TestUpgradeSnapshot $before $BinDirectory
        $script:PublishFailureDestination = ''
        Install-CcpWindows stable '' $BinDirectory
        Confirm-TestUpgradePair $Stage $BinDirectory $script:BridgeBytes
        Confirm-TestCondition ((Get-CcpFileDigest $before.command) -eq $before.bridge) 'Successful upgrade modified the previous venv.'
        # The recorded alias is still ours if a prior attempt changed only the client.
        [IO.File]::WriteAllText($targets.client, 'partial previous client')
        Install-CcpWindows stable '' $BinDirectory
        Confirm-TestUpgradePair $Stage $BinDirectory $script:BridgeBytes
        $before = Get-TestUpgradeSnapshot $BinDirectory
        Set-TestReleaseClient $Stage $Manifest $ManifestPath 'next transactional client'
        $script:BridgeBytes = 'next transactional bridge'
        foreach ($failure in @('venv', 'pip', 'import', 'entrypoint', 'client', 'alias', 'claude', 'codex', 'install')) {
            $script:BuildFailure = if ($failure -in @('venv', 'pip', 'import', 'entrypoint')) { $failure } else { '' }
            $script:RejectCodex = $failure -eq 'codex'
            $script:PublishFailureDestination = if ($failure -in @('client', 'alias', 'claude', 'install')) { $targets[$failure] } else { '' }
            $script:PublishFailureFired = $false
            $script:BuildFailureReached = $false; $script:CodexFailureReached = $false
            try {
                Confirm-TestFailure { Install-CcpWindows stable '' $BinDirectory } "Upgrade unexpectedly passed $failure failure."
                if ($script:BuildFailure) { Confirm-TestCondition $script:BuildFailureReached "Build failure at $failure was not reached." }
                if ($script:RejectCodex) { Confirm-TestCondition $script:CodexFailureReached 'Codex failure was not reached.' }
                if ($script:PublishFailureDestination) { Confirm-TestCondition $script:PublishFailureFired "Publication failure at $failure was not reached." }
                Confirm-TestUpgradeSnapshot $before $BinDirectory
            } finally {
                $script:BuildFailure = ''; $script:RejectCodex = $false; $script:PublishFailureDestination = ''
            }
        }
        Install-CcpWindows stable '' $BinDirectory
        Confirm-TestUpgradePair $Stage $BinDirectory $script:BridgeBytes
        $before = Get-TestUpgradeSnapshot $BinDirectory
        Set-TestReleaseClient $Stage $Manifest $ManifestPath 'recovered client'
        $script:BridgeBytes = 'recovered bridge'
        $script:PublishFailureDestination = $targets.alias; $script:PublishFailureFired = $false; $script:BlockRestore = $true
        Confirm-TestFailure { Install-CcpWindows stable '' $BinDirectory } 'Blocked rollback did not fail closed.'
        Confirm-TestCondition (Test-Path -LiteralPath (Join-Path $BinDirectory '.ccp-upgrade.json')) 'Blocked rollback discarded recovery data.'
        Confirm-TestCondition ($script:LastFailureMessage.Contains('mid-recovery') -and $script:LastFailureMessage.Contains('re-run the same command')) 'Blocked rollback did not explain recovery.'
        $callsBefore = $script:NativeCalls.Count; $downloadsBefore = $script:DownloadUrls.Count
        Confirm-TestFailure { Install-CcpWindows stable '' $BinDirectory } 'Still-blocked recovery did not fail closed.'
        Confirm-TestCondition ($script:NativeCalls.Count -eq $callsBefore -and $script:DownloadUrls.Count -eq $downloadsBefore) 'A retry started tool or network work before recovery completed.'
        Confirm-TestCondition ((Get-CcpFileDigest $before.command) -eq $before.bridge) 'Blocked rollback changed the previous MCP bridge.'
        $script:BlockRestore = $false; $script:PublishFailureDestination = ''
        Install-CcpWindows stable '' $BinDirectory
        Confirm-TestUpgradePair $Stage $BinDirectory $script:BridgeBytes
        Confirm-TestCondition ((Get-TestUpgradeSnapshot $BinDirectory).generations -eq [Math]::Min(2, ($before.generations + 1))) 'Recovery did not remove the failed candidate.'
    } finally {
        $script:BlockRestore = $false; $script:PublishFailureDestination = ''; $script:BuildFailure = ''; $script:RejectCodex = $false
        Set-Item Function:Publish-CcpFile $script:SavedUpgradePublisher
    }
}
function Get-TestPendingUpgrade {
    param([string]$BinDirectory)
    $pointer = Get-Content -Encoding UTF8 -LiteralPath (Join-Path $BinDirectory '.ccp-upgrade.json') -Raw | ConvertFrom-Json
    return (Get-Content -Encoding UTF8 -LiteralPath (Join-Path $pointer.directory 'state.json') -Raw | ConvertFrom-Json)
}
function Test-CcpRestartableRecovery {
    param([string]$Stage, [string]$BinDirectory, $Manifest, [string]$ManifestPath)
    $targets = Get-CcpUpgradeTarget $BinDirectory
    $script:R3Publisher = ${function:Publish-CcpFile}; $script:R3Saver = ${function:Save-CcpUpgradeState}
    $script:R3Remover = ${function:Remove-CcpPrivateStage}; $script:R3Tree = ${function:Remove-CcpTree}
    $script:R3Pointer = ${function:Save-CcpCleanupPointer}; $script:R3Journal = ${function:Remove-CcpUpgradeJournal}
    $script:R3Client = $targets.client; $script:R3Alias = $targets.alias
    $script:R3Block = $false; $script:R3AliasFault = $false; $script:R3AliasFired = $false
    $script:R3Phase = ''; $script:R3Fired = $false; $script:R3Candidate = ''; $script:R3Directory = ''
    $script:R3AliasWrites = 0
    Set-Item Function:Publish-CcpFile {
        param([string]$Source, [string]$Destination)
        if ($Destination -eq $script:R3Alias) { $script:R3AliasWrites++ }
        if ($script:R3Block -and $Destination -eq $script:R3Client -and (Split-Path -Leaf $Source) -eq 'client') { throw 'Blocked restore.' }
        if ($script:R3AliasFault -and $Destination -eq $script:R3Alias -and -not $script:R3AliasFired) {
            $script:R3AliasFired = $true; throw 'Second publish failed.'
        }
        & $script:R3Publisher $Source $Destination
    }
    Set-Item Function:Save-CcpUpgradeState {
        param($State)
        & $script:R3Saver $State
        if ($script:R3Phase -eq 'checkpoint' -and $State.cleanup_ready -and -not $State.committed -and -not $script:R3Fired) {
            $script:R3Fired = $true; throw 'Stopped after durable cleanup checkpoint.'
        }
    }
    Set-Item Function:Save-CcpCleanupPointer {
        param([string]$BinDirectory, [string]$Directory)
        & $script:R3Pointer $BinDirectory $Directory
        if ($script:R3Phase -eq 'pointer' -and -not $script:R3Fired) { $script:R3Fired = $true; throw 'Stopped after cleanup pointer.' }
    }
    Set-Item Function:Remove-CcpTree {
        param([string]$Path)
        if ($script:R3Phase -eq 'partial-stage' -and $Path -eq $script:R3Directory -and -not $script:R3Fired) {
            [IO.File]::Delete((Join-Path $Path 'state.json'))
            $script:R3Fired = $true; throw 'Stopped partway through snapshot deletion.'
        }
        & $script:R3Tree $Path
    }
    Set-Item Function:Remove-CcpPrivateStage {
        param([string]$Path)
        & $script:R3Remover $Path
        if (-not $script:R3Fired -and (($script:R3Phase -eq 'candidate' -and $Path -eq $script:R3Candidate) -or
            ($script:R3Phase -eq 'stage' -and $Path -eq $script:R3Directory))) {
            $script:R3Fired = $true; throw 'Stopped after directory deletion.'
        }
    }
    Set-Item Function:Remove-CcpUpgradeJournal {
        param([string]$BinDirectory)
        & $script:R3Journal $BinDirectory
        if ($script:R3Phase -eq 'journal' -and -not $script:R3Fired) { $script:R3Fired = $true; throw 'Stopped after journal deletion.' }
    }
    try {
        foreach ($phase in @('checkpoint', 'candidate', 'pointer', 'partial-stage', 'stage', 'journal', 'foreign-alias', 'foreign-client')) {
            Set-TestReleaseClient $Stage $Manifest $ManifestPath "cleanup client $phase"
            $script:BridgeBytes = "cleanup bridge $phase"
            $script:R3Block = $true; $script:R3AliasFault = $true; $script:R3AliasFired = $false
            Confirm-TestFailure { Install-CcpWindows stable '' $BinDirectory } 'Recovery setup did not block.'
            Confirm-TestCondition ($script:LastFailureMessage.Contains('mid-recovery')) 'Blocked recovery message was not clear.'
            $pending = Get-TestPendingUpgrade $BinDirectory
            $script:R3Candidate = $pending.candidate; $script:R3Directory = $pending.directory
            Invoke-CcpRetention $BinDirectory
            Confirm-TestCondition (Test-Path -LiteralPath $pending.candidate) 'Retention pruned a rollback generation.'
            $script:R3Block = $false; $script:R3Phase = $phase; $script:R3Fired = $false
            if ($phase -eq 'foreign-alias') {
                [IO.File]::WriteAllText($targets.alias, 'unrelated replacement executable')
                $writes = $script:R3AliasWrites
                $warnings = @(Invoke-CcpRecovery $BinDirectory 3>&1)
                Confirm-TestCondition ((Get-Content -Encoding UTF8 -LiteralPath $targets.alias -Raw) -eq 'unrelated replacement executable') 'Recovery overwrote an unrelated alias.'
                Confirm-TestCondition ($script:R3AliasWrites -eq $writes) 'Recovery attempted to publish over an unrelated alias.'
                Confirm-TestCondition ($null -eq (Get-CcpInstallState $BinDirectory).alias_sha256) 'Recovery retained alias ownership.'
                Confirm-TestCondition (($warnings -join ' ').Contains('unrelated replacement')) 'Recovery did not warn about the replacement alias.'
                Install-CcpWindows stable '' $BinDirectory
                Confirm-TestCondition ($script:R3AliasWrites -eq $writes) 'Retry adopted the unrelated alias.'
                # Even unrecorded bytes identical to the release are not ownership proof.
                [IO.File]::Copy($targets.client, $targets.alias, $true)
                Install-CcpWindows stable '' $BinDirectory
                Confirm-TestCondition ($script:R3AliasWrites -eq $writes -and $null -eq (Get-CcpInstallState $BinDirectory).alias_sha256) 'An unrecorded pre-existing alias was adopted.'
                $record = Get-CcpInstallState $BinDirectory; $record.alias_sha256 = Get-CcpFileDigest $targets.alias
                [IO.File]::WriteAllText($targets.install, ($record | ConvertTo-Json))
            } elseif ($phase -eq 'foreign-client') {
                [IO.File]::WriteAllText($targets.client, 'unrelated client replacement')
                $warnings = @(Confirm-TestFailure { Invoke-CcpRecovery $BinDirectory } 'Unknown client replacement was overwritten.' 3>&1)
                Confirm-TestCondition ((Get-Content -Encoding UTF8 -LiteralPath $targets.client -Raw) -eq 'unrelated client replacement') 'Recovery overwrote unknown destination bytes.'
                Confirm-TestCondition (($warnings -join ' ').Contains('left untouched')) 'Recovery did not warn about unknown destination bytes.'
                # User resolves the external change to known proposed bytes before retry.
                [IO.File]::Copy((Join-Path $Stage $CcpClientAsset), $targets.client, $true)
                Install-CcpWindows stable '' $BinDirectory
                Confirm-TestUpgradePair $Stage $BinDirectory $script:BridgeBytes
            } else {
                Confirm-TestFailure { Invoke-CcpRecovery $BinDirectory } "Cleanup interruption at $phase did not fail."
                Confirm-TestCondition $script:R3Fired "Cleanup interruption at $phase was not reached."
                $script:R3Phase = ''
                Install-CcpWindows stable '' $BinDirectory
                Confirm-TestUpgradePair $Stage $BinDirectory $script:BridgeBytes
                Confirm-TestCondition (-not (Test-Path -LiteralPath $pending.directory)) 'Recovery retained the transaction directory.'
                Confirm-TestCondition (-not (Test-Path -LiteralPath $pending.candidate)) 'Recovery retained the rollback candidate.'
            }
            $script:R3Phase = ''; $script:R3AliasFault = $false
        }
    } finally {
        Set-Item Function:Publish-CcpFile $script:R3Publisher; Set-Item Function:Save-CcpUpgradeState $script:R3Saver
        Set-Item Function:Remove-CcpPrivateStage $script:R3Remover; Set-Item Function:Remove-CcpTree $script:R3Tree
        Set-Item Function:Save-CcpCleanupPointer $script:R3Pointer; Set-Item Function:Remove-CcpUpgradeJournal $script:R3Journal
    }
}
function Test-CcpBoundedRetention {
    param([string]$Stage, [string]$BinDirectory, $Manifest, [string]$ManifestPath)
    $parent = Join-Path $env:USERPROFILE '.ccp-mcp/generations'
    $unknown = New-CcpPrivateStage $parent
    [IO.File]::WriteAllText((Join-Path $unknown 'user.txt'), 'unrecorded user directory')
    $foreignBackup = Join-Path $env:USERPROFILE ('.claude.json.backup.20000101T000000000Z.' + [Guid]::NewGuid().ToString('N'))
    [IO.File]::WriteAllText($foreignBackup, 'unrecorded user backup')
    $outside = Join-Path (Split-Path -Parent $env:USERPROFILE) 'retention-outside'
    New-Item -ItemType Directory -Force -Path $outside | Out-Null
    [IO.File]::WriteAllText((Join-Path $outside 'keep.txt'), 'do not traverse')
    $record = Get-CcpRetention $BinDirectory
    $old = $record.generations | Sort-Object id | Select-Object -First 1
    $type = if ([Environment]::OSVersion.Platform -eq [PlatformID]::Win32NT) { 'Junction' } else { 'SymbolicLink' }
    New-Item -ItemType $type -Path (Join-Path $old.directory 'external-link') -Target $outside | Out-Null
    $script:R3RetentionTree = ${function:Remove-CcpTree}
    $script:R3RetentionOld = $old.directory
    $script:R3RetentionBlocked = $true
    $script:R3RetentionReached = $false
    Set-Item Function:Remove-CcpTree {
        param([string]$Path)
        if ($Path -eq $script:R3RetentionOld -and $script:R3RetentionBlocked) {
            [IO.File]::Delete((Join-Path $Path '.ccp-generation.json'))
            $script:R3RetentionReached = $true
            throw 'Interrupted recorded generation deletion.'
        }
        & $script:R3RetentionTree $Path
    }
    try {
        Set-TestReleaseClient $Stage $Manifest $ManifestPath 'interrupted pruning client'
        $script:BridgeBytes = 'interrupted pruning bridge'
        Install-CcpWindows stable '' $BinDirectory
        Confirm-TestCondition $script:R3RetentionReached 'Generation deletion interruption was not reached.'
        $installed = Get-CcpInstallState $BinDirectory
        Confirm-TestCondition (Test-Path -LiteralPath $installed.mcp_command) 'Retention interruption changed the active generation.'
        $calls = $script:NativeCalls.Count; $downloads = $script:DownloadUrls.Count
        Confirm-TestFailure { Install-CcpWindows stable '' $BinDirectory } 'Blocked retention allowed another upgrade.'
        Confirm-TestCondition ($script:NativeCalls.Count -eq $calls -and $script:DownloadUrls.Count -eq $downloads) 'Pending cleanup did not finish before tool/network work.'
        $script:R3RetentionBlocked = $false
        Install-CcpWindows stable '' $BinDirectory
        Confirm-TestCondition (-not (Test-Path -LiteralPath $old.directory)) 'Partially deleted generation could not be pruned on retry.'
    } finally { Set-Item Function:Remove-CcpTree $script:R3RetentionTree }
    $script:R3BackupRegistrar = ${function:Register-CcpBackup}
    $script:R3Backups = [Collections.Generic.List[object]]::new()
    Set-Item Function:Register-CcpBackup {
        param([string]$Path, [string]$Backup, [string]$Hash)
        $script:R3Backups.Add(@{config = $Path; path = $Backup})
        & $script:R3BackupRegistrar $Path $Backup $Hash
    }
    try {
        for ($iteration = 1; $iteration -le 6; $iteration++) {
            $before = Get-CcpInstallState $BinDirectory
            $previous = Split-Path -Parent (Split-Path -Parent (Split-Path -Parent $before.mcp_command))
            Set-TestReleaseClient $Stage $Manifest $ManifestPath "retained client $iteration"
            $script:BridgeBytes = "retained bridge $iteration"
            Install-CcpWindows stable '' $BinDirectory
            $record = Get-CcpRetention $BinDirectory
            $active = Split-Path -Parent (Split-Path -Parent (Split-Path -Parent (Get-CcpInstallState $BinDirectory).mcp_command))
            Confirm-TestCondition (@($record.generations).Count -eq 2) 'Generation retention did not keep exactly two.'
            Confirm-TestCondition ($record.generations.directory -contains $active -and $record.generations.directory -contains $previous) 'Retention removed active or previous generation.'
            Confirm-TestCondition (@(Get-ChildItem -LiteralPath $parent -Directory -Force).Count -eq 3) 'Recorded generation pruning did not remove old directories.'
            foreach ($key in @('claude', 'cursor', 'codex')) {
                Confirm-TestCondition (@($record.backups | Where-Object config -EQ $key).Count -le 3) 'Configuration backups exceeded their bound.'
            }
            Confirm-TestCondition ((Get-Content -Encoding UTF8 -LiteralPath (Join-Path $unknown 'user.txt') -Raw) -eq 'unrecorded user directory') 'Retention pruned an unrecorded directory.'
            Confirm-TestCondition ((Get-Content -Encoding UTF8 -LiteralPath $foreignBackup -Raw) -eq 'unrecorded user backup') 'Retention pruned an unrecorded backup.'
            Confirm-TestCondition ((Get-Content -Encoding UTF8 -LiteralPath (Join-Path $outside 'keep.txt') -Raw) -eq 'do not traverse') 'Generation pruning followed a nested junction.'
        }
        $script:R3RetentionSaver = ${function:Save-CcpRetention}
        $script:R3BackupDeleteBlocked = $true; $script:R3BackupDeleteReached = $false
        Set-Item Function:Save-CcpRetention {
            param($Record, [string]$BinDirectory)
            $prior = Get-CcpRetention $BinDirectory
            $missing = @($prior.backups | Where-Object { -not (Test-Path -LiteralPath $_.path) })
            if ($script:R3BackupDeleteBlocked -and $missing.Count -and
                @($Record.backups | Where-Object config -EQ 'claude').Count -le 3) {
                $script:R3BackupDeleteReached = $true
                throw 'Interrupted inventory update after backup deletion.'
            }
            & $script:R3RetentionSaver $Record $BinDirectory
        }
        try {
            Set-TestReleaseClient $Stage $Manifest $ManifestPath 'interrupted backup client'
            $script:BridgeBytes = 'interrupted backup bridge'
            Confirm-TestFailure { Install-CcpWindows stable '' $BinDirectory } 'Backup deletion interruption did not fail.'
            Confirm-TestCondition $script:R3BackupDeleteReached 'Backup inventory interruption was not reached.'
            $script:R3BackupDeleteBlocked = $false
            Install-CcpWindows stable '' $BinDirectory
            $record = Get-CcpRetention $BinDirectory
            Confirm-TestCondition (@($record.generations).Count -eq 2) 'Backup recovery changed generation retention.'
        } finally { Set-Item Function:Save-CcpRetention $script:R3RetentionSaver }
        $targets = Get-CcpUpgradeTarget $BinDirectory
        foreach ($key in @('claude', 'codex')) {
            $latest = @($script:R3Backups | Where-Object config -EQ $targets[$key] | Select-Object -Last 3)
            $kept = @($record.backups | Where-Object config -EQ $key)
            Confirm-TestCondition ($kept.Count -eq 3) 'Retention kept fewer than the three recent backups.'
            foreach ($entry in $kept) { Confirm-TestCondition ($latest.path -contains $entry.path) 'Retention did not keep the newest recorded backups.' }
        }
    } finally { Set-Item Function:Register-CcpBackup $script:R3BackupRegistrar }
}
function Initialize-TestUninstall {
    param([string]$Root, [string]$Name)
    $profilePath = Join-Path $Root $Name
    $bin = Join-Path $profilePath 'bin'
    New-Item -ItemType Directory -Force -Path $bin | Out-Null
    $env:USERPROFILE = $profilePath
    $script:CcpRetentionDirectory = $bin
    try {
        $generations = Join-Path $profilePath '.ccp-mcp\generations'
        New-CcpDirectory $generations
        $generation = New-CcpPrivateStage $generations
        Register-CcpGeneration $generation
    } finally { $script:CcpRetentionDirectory = $null }
    $scripts = Join-Path $generation 'venv\Scripts'
    New-Item -ItemType Directory -Force -Path $scripts | Out-Null
    $command = Join-Path $scripts 'ccp-mcp-server.exe'
    $client = Join-Path $generation 'ccp-client.exe'
    [IO.File]::WriteAllText($command, 'bridge')
    [IO.File]::WriteAllText($client, 'client bytes')
    foreach ($name in @('ccp-client.exe', 'ccp.exe')) { [IO.File]::WriteAllText((Join-Path $bin $name), 'client bytes') }
    $hash = Get-CcpFileDigest (Join-Path $bin 'ccp-client.exe')
    $record = @{ format = 1; client_sha256 = $hash; alias_sha256 = $hash; mcp_command = $command; mcp_client = $client }
    [IO.File]::WriteAllText((Join-Path $bin '.ccp-install.json'), ($record | ConvertTo-Json), [Text.UTF8Encoding]::new($false))
    return @{ profile = $profilePath; bin = $bin; command = $command; client = $client; generation = $generation }
}
function Write-TestMcpHost {
    param([string]$Path, [string]$Command, [string]$Client)
    New-Item -ItemType Directory -Force -Path (Split-Path -Parent $Path) | Out-Null
    $config = [ordered]@{ other = 'keep'; mcpServers = [ordered]@{
        ccp = [ordered]@{ command = $Command; env = [ordered]@{ CCP_CLIENT_BIN = $Client } }
        neighbor = [ordered]@{ command = 'other-server' } } }
    [IO.File]::WriteAllText($Path, ($config | ConvertTo-Json -Depth 10), [Text.UTF8Encoding]::new($false))
}
function Invoke-TestUninstall {
    param([string]$Bin, [switch]$ViaDispatch)
    if ($ViaDispatch) { $records = @(Invoke-CcpCommand $true @{ InstallDir = $Bin } 'stable' '' $Bin *>&1) }
    else { $records = @(Uninstall-CcpWindows $Bin *>&1) }
    return (($records | ForEach-Object { "$_" }) -join "`n")
}
function Test-CcpUninstall {
    param([string]$Root)
    $savedProfile = $env:USERPROFILE
    $savedClientHome = $env:CCP_CLIENT_HOME
    try {
        # Full removal through the public dispatch path, data untouched, Codex instruction.
        $f = Initialize-TestUninstall $Root 'uninstall-full'
        $claudePath = Join-Path $f.profile '.claude.json'
        $cursorPath = Join-Path $f.profile '.cursor\mcp.json'
        $codexPath = Join-Path $f.profile '.codex\config.toml'
        Write-TestMcpHost $claudePath $f.command $f.client
        Write-TestMcpHost $cursorPath $f.command $f.client
        New-Item -ItemType Directory -Force -Path (Split-Path -Parent $codexPath) | Out-Null
        $codexText = "# keep`n[mcp_servers.ccp]`ncommand = `"x`"`n"
        [IO.File]::WriteAllText($codexPath, $codexText)
        try {
        $env:CCP_CLIENT_HOME = Join-Path $f.profile '.ccp-client with space'
        $keyPath = Join-Path $env:CCP_CLIENT_HOME 'enrollments\one\client.key'
        New-Item -ItemType Directory -Force -Path (Split-Path -Parent $keyPath) | Out-Null
        [IO.File]::WriteAllText($keyPath, 'private key')
        $pathBefore = $env:Path
        $userPathBefore = if ($savedEnvironment['OS'] -eq 'Windows_NT') { [Environment]::GetEnvironmentVariable('Path', 'User') }
        $text = Invoke-TestUninstall $f.bin -ViaDispatch
        Confirm-TestCondition (Test-Path -LiteralPath $f.bin -PathType Container) 'A pre-existing install directory was deleted.'
        Confirm-TestCondition ((@(Get-ChildItem -LiteralPath $f.bin -Force | ForEach-Object Name) -join ',') -eq '.ccp-upgrade.lock') 'Uninstall left installer files behind or deleted the lock.'
        Confirm-TestCondition ($text.Contains('were kept')) 'The kept install directory was not reported.'
        Confirm-TestCondition ($env:Path -eq $pathBefore) 'Uninstall changed the process PATH.'
        if ($savedEnvironment['OS'] -eq 'Windows_NT') {
            Confirm-TestCondition ([Environment]::GetEnvironmentVariable('Path', 'User') -eq $userPathBefore) 'Uninstall changed the user PATH.'
        }
        Confirm-TestCondition (-not (Test-Path -LiteralPath (Join-Path $f.profile '.ccp-mcp'))) 'Uninstall left the MCP directory.'
        foreach ($path in @($claudePath, $cursorPath)) {
            $after = Get-Content -Encoding UTF8 -LiteralPath $path -Raw | ConvertFrom-Json
            Confirm-TestCondition ($null -eq $after.mcpServers.PSObject.Properties['ccp']) 'The ccp host entry was not removed.'
            Confirm-TestCondition ($after.mcpServers.neighbor.command -eq 'other-server' -and $after.other -eq 'keep') 'Unrelated host settings were lost.'
            Confirm-TestCondition (@(Get-ChildItem -LiteralPath (Split-Path -Parent $path) -Force -Filter ((Split-Path -Leaf $path) + '.backup.*')).Count -eq 1) 'Host config backup was not kept.'
        }
        Confirm-TestCondition (([IO.File]::ReadAllText($codexPath)) -eq $codexText) 'Codex TOML was modified.'
        Confirm-TestCondition ($text.Contains('[mcp_servers.ccp]') -and $text.Contains('by hand')) 'Codex removal instruction was not printed.'
        Confirm-TestCondition (([IO.File]::ReadAllText($keyPath)) -eq 'private key') 'Client state was touched.'
        Confirm-TestCondition ($text.Contains($env:CCP_CLIENT_HOME)) 'Client state location was not printed.'
        $text = Invoke-TestUninstall $f.bin
        Confirm-TestCondition ($text.Contains('Nothing left to remove')) 'A second uninstall did not report nothing left.'
        Confirm-TestCondition (([IO.File]::ReadAllText($keyPath)) -eq 'private key') 'Second uninstall touched client state.'
        } finally { [Environment]::SetEnvironmentVariable('CCP_CLIENT_HOME', $savedClientHome, 'Process') }

        # An unowned ccp.exe or unrecorded MCP directory is kept, and so is the record, so a re-run repeats the warning.
        $f = Initialize-TestUninstall $Root 'uninstall-foreign'
        [IO.File]::WriteAllText((Join-Path $f.bin 'ccp.exe'), 'someone else')
        $stray = New-CcpPrivateStage (Join-Path $f.profile '.ccp-mcp\generations')
        $text = Invoke-TestUninstall $f.bin
        Confirm-TestCondition ((Get-Content -Encoding UTF8 -LiteralPath (Join-Path $f.bin 'ccp.exe') -Raw) -eq 'someone else') 'A foreign ccp.exe was removed.'
        Confirm-TestCondition (-not (Test-Path -LiteralPath (Join-Path $f.bin 'ccp-client.exe'))) 'The owned client was not removed.'
        Confirm-TestCondition ($text.Contains('differs from the file CCP installed')) 'The kept ccp.exe was not reported.'
        Confirm-TestCondition ((Test-Path -LiteralPath $stray) -and -not (Test-Path -LiteralPath $f.generation)) 'Unrecorded MCP directory handling is wrong.'
        Confirm-TestCondition (Test-Path -LiteralPath (Join-Path $f.bin '.ccp-install.json')) 'The record was removed while items were kept.'
        $text = Invoke-TestUninstall $f.bin
        Confirm-TestCondition ($text.Contains('differs from the file CCP installed')) 'A re-run did not repeat the warning.'

        $f = Initialize-TestUninstall $Root 'uninstall-changed'
        [IO.File]::WriteAllText((Join-Path $f.bin 'ccp-client.exe'), 'replaced by the user')
        Invoke-TestUninstall $f.bin | Out-Null
        Confirm-TestCondition ((Get-Content -Encoding UTF8 -LiteralPath (Join-Path $f.bin 'ccp-client.exe') -Raw) -eq 'replaced by the user') 'A changed client was removed.'

        # A generation is removed only when its recorded identity still matches.
        # Remove-Item needs -Force for the hidden fixture markers on Unix.
        $scenarios = [ordered]@{
            'missing marker' = { param($Fixture) Remove-Item -Force -LiteralPath (Join-Path $Fixture.generation '.ccp-generation.json') }
            'changed marker' = { param($Fixture) [IO.File]::WriteAllText((Join-Path $Fixture.generation '.ccp-generation.json'), '{}') }
            'changed creation time' = {
                param($Fixture)
                $record = Get-CcpRetention $Fixture.bin
                $record.generations[0].creation_ticks = $record.generations[0].creation_ticks + 1
                Save-CcpRetention $record $Fixture.bin
            }
        }
        foreach ($name in $scenarios.Keys) {
            $f = Initialize-TestUninstall $Root ('uninstall-identity-' + $name.Replace(' ', '-'))
            & $scenarios[$name] $f
            $text = Invoke-TestUninstall $f.bin
            Confirm-TestCondition ((Test-Path -LiteralPath $f.generation) -and (Test-Path -LiteralPath $f.command)) "A generation with a $name was removed."
            Confirm-TestCondition ($text.Contains("does not match the installer's record")) "A generation with a $name was not reported."
        }

        # Host entries that are not the installer's are kept byte for byte, with a warning.
        $f = Initialize-TestUninstall $Root 'uninstall-hosts'
        $claudePath = Join-Path $f.profile '.claude.json'
        $cursorPath = Join-Path $f.profile '.cursor\mcp.json'
        New-Item -ItemType Directory -Force -Path (Split-Path -Parent $cursorPath) | Out-Null
        [IO.File]::WriteAllText($claudePath, '{"mcpServers":{"ccp":{"command":"custom"}}}')
        Write-TestMcpHost $cursorPath $f.command (Join-Path $f.profile 'other-client.exe')
        $claudeBefore = [Convert]::ToBase64String([IO.File]::ReadAllBytes($claudePath))
        $cursorBefore = [Convert]::ToBase64String([IO.File]::ReadAllBytes($cursorPath))
        $text = Invoke-TestUninstall $f.bin
        Confirm-TestCondition ($claudeBefore -eq [Convert]::ToBase64String([IO.File]::ReadAllBytes($claudePath))) 'A foreign Claude ccp entry was changed.'
        Confirm-TestCondition ($cursorBefore -eq [Convert]::ToBase64String([IO.File]::ReadAllBytes($cursorPath))) 'A Cursor ccp entry with another client was changed.'
        Confirm-TestCondition ($text.Contains('does not match the CCP installation record')) 'Kept host entries were not reported.'
        Confirm-TestCondition (@(Get-ChildItem -LiteralPath $f.profile -Force -Filter '.claude.json.backup.*').Count -eq 0) 'A backup was made for an unchanged config.'

        # A missing or invalid record is fail-closed: nothing at all is removed or created.
        foreach ($case in @('missing', 'malformed', 'bad hash')) {
            $f = Initialize-TestUninstall $Root ('uninstall-record-' + $case.Replace(' ', '-'))
            $recordPath = Join-Path $f.bin '.ccp-install.json'
            if ($case -eq 'missing') { Remove-Item -Force -LiteralPath $recordPath }
            elseif ($case -eq 'malformed') { [IO.File]::WriteAllText($recordPath, '{not json') }
            else { [IO.File]::WriteAllText($recordPath, '{"format":1,"client_sha256":"zz","alias_sha256":null}') }
            Write-TestMcpHost (Join-Path $f.profile '.claude.json') $f.command $f.client
            $before = @(Get-ChildItem -LiteralPath $f.profile -Recurse -Force | ForEach-Object { $_.FullName + '|' + $(if ($_ -is [IO.FileInfo]) { $_.Length } else { 'dir' }) }) -join "`n"
            Confirm-TestFailure { Uninstall-CcpWindows $f.bin } "Uninstall ran with a $case record."
            Confirm-TestCondition ($script:LastFailureMessage.Contains('Nothing was removed')) "A $case record did not explain the refusal."
            $after = @(Get-ChildItem -LiteralPath $f.profile -Recurse -Force | ForEach-Object { $_.FullName + '|' + $(if ($_ -is [IO.FileInfo]) { $_.Length } else { 'dir' }) }) -join "`n"
            Confirm-TestCondition ($before -eq $after) "Uninstall changed files despite a $case record."
        }

        # User data inside a directory that would be removed is never deleted with it.
        foreach ($variable in @('CCP_CLIENT_HOME', 'CCP_SERVER_DATA_DIR', 'CCP_SERVER_HOME')) {
            $f = Initialize-TestUninstall $Root ('uninstall-nested-' + $variable.ToLowerInvariant().Replace('_', '-'))
            $savedValue = [Environment]::GetEnvironmentVariable($variable, 'Process')
            $state = Join-Path $f.generation 'user-state'
            try {
                [Environment]::SetEnvironmentVariable($variable, $state, 'Process')
                New-Item -ItemType Directory -Force -Path $state | Out-Null
                [IO.File]::WriteAllText((Join-Path $state 'client.key'), 'private key')
                $text = Invoke-TestUninstall $f.bin
            } finally { [Environment]::SetEnvironmentVariable($variable, $savedValue, 'Process') }
            Confirm-TestCondition (([IO.File]::ReadAllText((Join-Path $state 'client.key'))) -eq 'private key') "State from $variable was deleted."
            Confirm-TestCondition ($text.Contains('which is CCP data')) "State from $variable was not reported."
            Confirm-TestCondition (Test-Path -LiteralPath (Join-Path $f.bin '.ccp-install.json')) 'The record was removed while a generation was kept.'
        }

        # User data inside a generation is kept even when no environment variable points at it.
        foreach ($place in @('top level', 'inside the venv')) {
            $f = Initialize-TestUninstall $Root ('uninstall-unexpected-' + $place.Replace(' ', '-'))
            $enrollments = if ($place -eq 'top level') { Join-Path $f.generation 'enrollments\one' } else { Join-Path $f.generation 'venv\enrollments\one' }
            New-Item -ItemType Directory -Force -Path $enrollments | Out-Null
            [IO.File]::WriteAllText((Join-Path $enrollments 'client.key'), 'private key')
            $savedValue = [Environment]::GetEnvironmentVariable('CCP_CLIENT_HOME', 'Process')
            try {
                [Environment]::SetEnvironmentVariable('CCP_CLIENT_HOME', $null, 'Process')
                $text = Invoke-TestUninstall $f.bin
            } finally { [Environment]::SetEnvironmentVariable('CCP_CLIENT_HOME', $savedValue, 'Process') }
            Confirm-TestCondition (([IO.File]::ReadAllText((Join-Path $enrollments 'client.key'))) -eq 'private key') "An enrollment $place in a generation was deleted."
            Confirm-TestCondition (Test-Path -LiteralPath $f.command) "A generation holding an enrollment $place was removed."
            Confirm-TestCondition ($text.Contains('which the installer does not create')) "An unexpected entry $place was not reported."
            Confirm-TestCondition (Test-Path -LiteralPath (Join-Path $f.bin '.ccp-install.json')) 'The record was removed while a generation was kept.'
        }

        # A relative data location means PowerShell's location for the client, which can differ from
        # the process directory .NET uses; either reading that reaches a generation keeps it.
        $f = Initialize-TestUninstall $Root 'uninstall-relative'
        $state = Join-Path $f.generation 'venv\Lib\enrollments'
        New-Item -ItemType Directory -Force -Path $state | Out-Null
        [IO.File]::WriteAllText((Join-Path $state 'client.key'), 'private key')
        $relative = Join-Path '.ccp-mcp\generations' ((Split-Path -Leaf $f.generation) + '\venv\Lib\enrollments')
        $savedLocation = (Get-Location).Path
        $savedDirectory = [Environment]::CurrentDirectory
        $savedValue = [Environment]::GetEnvironmentVariable('CCP_CLIENT_HOME', 'Process')
        try {
            [Environment]::CurrentDirectory = $Root
            Set-Location -LiteralPath $f.profile
            [Environment]::SetEnvironmentVariable('CCP_CLIENT_HOME', $relative, 'Process')
            $text = Invoke-TestUninstall $f.bin
            Confirm-TestCondition (([IO.File]::ReadAllText((Join-Path $state 'client.key'))) -eq 'private key') 'A relative data location from the PowerShell location was deleted.'
            Confirm-TestCondition ((Test-Path -LiteralPath $f.command) -and (Test-Path -LiteralPath (Join-Path $f.bin '.ccp-install.json'))) 'A relative data location did not keep the generation and record.'
            Confirm-TestCondition ($text.Contains('which is CCP data')) 'A relative data location was not reported.'
            # With the PowerShell location unknown, every generation is kept.
            Set-Item Function:Get-Location { throw 'Fixture location unavailable.' }
            try { $text = Invoke-TestUninstall $f.bin } finally { Remove-Item Function:Get-Location }
            Confirm-TestCondition ((Test-Path -LiteralPath $f.command) -and $text.Contains('PowerShell location could not be determined')) 'An unknown PowerShell location did not keep the generation.'
        } finally {
            Set-Location -LiteralPath $savedLocation
            [Environment]::CurrentDirectory = $savedDirectory
            [Environment]::SetEnvironmentVariable('CCP_CLIENT_HOME', $savedValue, 'Process')
        }
        Confirm-TestCondition (([IO.File]::ReadAllText((Join-Path $state 'client.key'))) -eq 'private key') 'Restoring locations lost the enrollment.'

        # Names are not enough: an entry of the wrong type is kept for review too.
        $oddities = [ordered]@{
            'directory named like the venv marker' = { param($Generation) Join-Path $Generation 'venv\.gitignore' }
            'directory named like the client' = { param($Generation) Remove-Item -LiteralPath (Join-Path $Generation 'ccp-client.exe'); Join-Path $Generation 'ccp-client.exe' }
            'directory named like the venv config' = { param($Generation) Join-Path $Generation 'venv\pyvenv.cfg' }
        }
        foreach ($name in $oddities.Keys) {
            $f = Initialize-TestUninstall $Root ('uninstall-type-' + $name.Replace(' ', '-'))
            $odd = & $oddities[$name] $f.generation
            New-Item -ItemType Directory -Path $odd | Out-Null
            $kept = Join-Path $odd 'user.txt'
            [IO.File]::WriteAllText($kept, 'keep me')
            $text = Invoke-TestUninstall $f.bin
            Confirm-TestCondition (([IO.File]::ReadAllText($kept)) -eq 'keep me') "An entry of the wrong type was deleted: $name."
            Confirm-TestCondition ($text.Contains('which the installer does not create')) "A wrong-type entry was not reported: $name."
            Confirm-TestCondition (Test-Path -LiteralPath (Join-Path $f.bin '.ccp-install.json')) 'The record was removed while a generation was kept.'
        }
        $f = Initialize-TestUninstall $Root 'uninstall-type-file-named-like-a-directory'
        $odd = Join-Path $f.generation 'venv\Lib'
        [IO.File]::WriteAllText($odd, 'not a directory')
        $text = Invoke-TestUninstall $f.bin
        Confirm-TestCondition ((Test-Path -LiteralPath $odd -PathType Leaf) -and (Test-Path -LiteralPath $f.command)) 'A file named like a directory was removed with its generation.'
        Confirm-TestCondition ($text.Contains('which the installer does not create')) 'A file named like a directory was not reported.'

        # State reached through a junction or symlink is treated as possibly inside a generation.
        $f = Initialize-TestUninstall $Root 'uninstall-linked'
        $state = Join-Path $f.generation 'user-state'
        $link = Join-Path $f.profile 'client-home-link'
        $linkType = if ($savedEnvironment['OS'] -eq 'Windows_NT') { 'Junction' } else { 'SymbolicLink' }
        $savedValue = [Environment]::GetEnvironmentVariable('CCP_CLIENT_HOME', 'Process')
        New-Item -ItemType Directory -Force -Path $state | Out-Null
        [IO.File]::WriteAllText((Join-Path $state 'client.key'), 'private key')
        New-Item -ItemType $linkType -Path $link -Target $state | Out-Null
        try {
            [Environment]::SetEnvironmentVariable('CCP_CLIENT_HOME', $link, 'Process')
            $text = Invoke-TestUninstall $f.bin
        } finally {
            [Environment]::SetEnvironmentVariable('CCP_CLIENT_HOME', $savedValue, 'Process')
            (Get-Item -LiteralPath $link -Force).Delete()
        }
        Confirm-TestCondition (([IO.File]::ReadAllText((Join-Path $state 'client.key'))) -eq 'private key') 'State reached through a link was deleted.'
        Confirm-TestCondition ((Test-Path -LiteralPath $f.generation) -and (Test-Path -LiteralPath $f.command)) 'A generation reached through a link was removed.'
        Confirm-TestCondition ($text.Contains('passes through a junction or symlink')) 'A linked data location was not reported.'
        Confirm-TestCondition (Test-Path -LiteralPath (Join-Path $f.bin '.ccp-install.json')) 'The record was removed while a generation was kept.'

        # A hash-valid record with unusable MCP fields is rejected before any change.
        $mutations = [ordered]@{
            'missing client' = { param($Record) [void]$Record.PSObject.Properties.Remove('mcp_client') }
            'empty client' = { param($Record) $Record.mcp_client = '' }
            'numeric client' = { param($Record) $Record.mcp_client = 5 }
            'array command' = { param($Record) $Record.mcp_command = @($Record.mcp_command) }
            'foreign command' = { param($Record) $Record.mcp_command = Join-Path $env:USERPROFILE 'elsewhere\ccp-mcp-server.exe' }
            'foreign client' = { param($Record) $Record.mcp_client = Join-Path $env:USERPROFILE 'ccp-client.exe' }
            'foreign workspace command' = {
                param($Record)
                $Record | Add-Member -NotePropertyName workspace_command -NotePropertyValue (Join-Path $env:USERPROFILE 'elsewhere\ccp-workspace-mcp.exe')
                $Record | Add-Member -NotePropertyName workspace_config -NotePropertyValue (Join-Path $env:USERPROFILE '.ccp-client\workspace-mcp.json')
            }
            'relative workspace config' = {
                param($Record)
                $Record | Add-Member -NotePropertyName workspace_command -NotePropertyValue (Join-Path (Split-Path -Parent $Record.mcp_command) 'ccp-workspace-mcp.exe')
                $Record | Add-Member -NotePropertyName workspace_config -NotePropertyValue 'workspace-mcp.json'
            }
            'workspace command without config' = {
                param($Record)
                $Record | Add-Member -NotePropertyName workspace_command -NotePropertyValue (Join-Path (Split-Path -Parent $Record.mcp_command) 'ccp-workspace-mcp.exe')
            }
        }
        foreach ($name in $mutations.Keys) {
            $f = Initialize-TestUninstall $Root ('uninstall-mcp-fields-' + $name.Replace(' ', '-'))
            $recordPath = Join-Path $f.bin '.ccp-install.json'
            $record = Get-Content -Encoding UTF8 -LiteralPath $recordPath -Raw | ConvertFrom-Json
            & $mutations[$name] $record
            [IO.File]::WriteAllText($recordPath, ($record | ConvertTo-Json), [Text.UTF8Encoding]::new($false))
            Write-TestMcpHost (Join-Path $f.profile '.claude.json') $f.command $f.client
            $before = @(Get-ChildItem -LiteralPath $f.profile -Recurse -Force | ForEach-Object { $_.FullName + '|' + $(if ($_ -is [IO.FileInfo]) { $_.Length } else { 'dir' }) }) -join "`n"
            Confirm-TestFailure { Uninstall-CcpWindows $f.bin } "Uninstall accepted a record with a $name."
            Confirm-TestCondition ($script:LastFailureMessage.Contains('Nothing was removed')) "A record with a $name did not explain the refusal."
            $after = @(Get-ChildItem -LiteralPath $f.profile -Recurse -Force | ForEach-Object { $_.FullName + '|' + $(if ($_ -is [IO.FileInfo]) { $_.Length } else { 'dir' }) }) -join "`n"
            Confirm-TestCondition ($before -eq $after) "Uninstall changed files for a record with a $name."
        }

        # The record is read again under the lock; one that disappears first removes nothing.
        $f = Initialize-TestUninstall $Root 'uninstall-reread'
        $script:RereadFixture = $f
        $script:RereadCalls = 0
        $script:RealRecordReader = ${function:Read-CcpInstallRecord}
        Set-Item Function:Read-CcpInstallRecord {
            param([string]$BinDirectory)
            $script:RereadCalls++
            if ($script:RereadCalls -eq 2) { Remove-Item -Force -LiteralPath (Join-Path $script:RereadFixture.bin '.ccp-install.json') }
            & $script:RealRecordReader $BinDirectory
        }
        try {
            Confirm-TestFailure { Uninstall-CcpWindows $f.bin } 'Uninstall used a record that vanished under the lock.'
        } finally { Set-Item Function:Read-CcpInstallRecord $script:RealRecordReader }
        Confirm-TestCondition ($script:RereadCalls -eq 2) 'The record was not read again under the lock.'
        Confirm-TestCondition ((Test-Path -LiteralPath (Join-Path $f.bin 'ccp-client.exe')) -and (Test-Path -LiteralPath $f.generation)) 'A vanished record still removed files.'
        Confirm-TestCondition (Test-Path -LiteralPath (Join-Path $f.bin '.ccp-upgrade.lock')) 'The lock file was deleted.'

        # An interrupted deletion is recorded as such, and a retry finishes it.
        $f = Initialize-TestUninstall $Root 'uninstall-partial'
        $script:RealStageRemover = ${function:Remove-CcpPrivateStage}
        # Interrupt only the removal of the MCP generation, after its marker is gone. The
        # installer's own staging directories (for example the retention save) use the real remover.
        Set-Item Function:Remove-CcpPrivateStage {
            param([string]$Path)
            if ((Split-Path -Leaf (Split-Path -Parent $Path)) -ne 'generations') {
                & $script:RealStageRemover $Path
                return
            }
            Remove-Item -Force -LiteralPath (Join-Path $Path '.ccp-generation.json')
            throw 'Fixture interrupted deletion.'
        }
        try {
            Confirm-TestFailure { Uninstall-CcpWindows $f.bin } 'An interrupted deletion was reported as success.'
        } finally { Set-Item Function:Remove-CcpPrivateStage $script:RealStageRemover }
        Confirm-TestCondition ((Test-Path -LiteralPath $f.generation) -and -not (Test-Path -LiteralPath (Join-Path $f.generation '.ccp-generation.json'))) 'The interruption fixture did not leave a partial generation.'
        Confirm-TestCondition (@(Get-ChildItem -LiteralPath $f.bin -Force -Filter '.ccp-stage-*').Count -eq 0) 'The interrupted run leaked a staging directory.'
        Confirm-TestCondition ((Get-CcpRetention $f.bin).generations[0].status -eq 'deleting') 'The deleting status was not saved before removal.'
        Invoke-TestUninstall $f.bin | Out-Null
        Confirm-TestCondition (-not (Test-Path -LiteralPath $f.generation)) 'A retry did not finish the interrupted deletion.'
        Confirm-TestCondition (-not (Test-Path -LiteralPath (Join-Path $f.bin '.ccp-install.json'))) 'A finished retry left the record.'

        # An interrupted upgrade must be recovered by the installer first.
        $f = Initialize-TestUninstall $Root 'uninstall-pending'
        [IO.File]::WriteAllText((Join-Path $f.bin '.ccp-upgrade.json'), '{}')
        Confirm-TestFailure { Uninstall-CcpWindows $f.bin } 'Uninstall ran during a pending upgrade.'
        Confirm-TestCondition ((Test-Path -LiteralPath (Join-Path $f.bin 'ccp-client.exe')) -and (Test-Path -LiteralPath $f.generation)) 'A pending upgrade lost files.'
        Confirm-TestCondition (Test-Path -LiteralPath (Join-Path $f.bin '.ccp-upgrade.lock')) 'A pending upgrade removed the lock.'

        # The lock is never taken from another holder, and it is not left behind.
        $f = Initialize-TestUninstall $Root 'uninstall-locked'
        $lockPath = Join-Path $f.bin '.ccp-upgrade.lock'
        $other = [IO.File]::Open($lockPath, [IO.FileMode]::OpenOrCreate, [IO.FileAccess]::ReadWrite, [IO.FileShare]::None)
        try {
            Confirm-TestFailure { Uninstall-CcpWindows $f.bin } 'Uninstall ran while the installer lock was held.'
        } finally { $other.Dispose() }
        Confirm-TestCondition ((Test-Path -LiteralPath (Join-Path $f.bin 'ccp-client.exe')) -and (Test-Path -LiteralPath $f.generation)) 'A held lock did not stop removal.'
        Invoke-TestUninstall $f.bin | Out-Null
        Confirm-TestCondition (Test-Path -LiteralPath $lockPath) 'The lock file was deleted.'

        # Invalid arguments are rejected before anything changes.
        $f = Initialize-TestUninstall $Root 'uninstall-arguments'
        $driveRoot = [IO.Path]::GetPathRoot($f.profile)
        $rejected = @(
            @{ Name = 'Channel'; Bound = @{ Channel = 'stable' }; Bin = $f.bin },
            @{ Name = 'Version'; Bound = @{ Version = '' }; Bin = $f.bin },
            @{ Name = 'empty InstallDir'; Bound = @{}; Bin = '' },
            @{ Name = 'drive root'; Bound = @{}; Bin = $driveRoot },
            @{ Name = 'profile'; Bound = @{}; Bin = $f.profile }
        )
        foreach ($case in $rejected) {
            Confirm-TestFailure { Invoke-CcpCommand $true $case.Bound 'stable' '' $case.Bin } "Uninstall accepted $($case.Name)."
            Confirm-TestCondition ($script:LastFailureMessage.StartsWith('CCP uninstall failed')) "Dispatch did not report the $($case.Name) failure."
            Confirm-TestCondition ((Test-Path -LiteralPath (Join-Path $f.bin 'ccp-client.exe')) -and (Test-Path -LiteralPath $f.generation)) "Rejecting $($case.Name) removed files."
        }
    } finally {
        $script:CcpRetentionDirectory = $null
        $env:USERPROFILE = $savedProfile
        [Environment]::SetEnvironmentVariable('CCP_CLIENT_HOME', $savedClientHome, 'Process')
    }
}
function Set-TestFileAccess {
    [CmdletBinding(SupportsShouldProcess)]
    param([string]$Path, [bool]$Shared)
    if (-not $PSCmdlet.ShouldProcess($Path, 'Set fixture file access')) { return }
    if ($savedEnvironment['OS'] -ne 'Windows_NT') {
        [IO.File]::SetUnixFileMode($Path, [IO.UnixFileMode]$(if ($Shared) { 420 } else { 384 }))
        return
    }
    $sid = Get-CcpUserSid
    $acl = Get-Acl -LiteralPath $Path
    $acl.SetAccessRuleProtection($true, $false)
    foreach ($rule in @($acl.GetAccessRules($true, $false, [Security.Principal.SecurityIdentifier]))) { [void]$acl.RemoveAccessRuleSpecific($rule) }
    $acl.AddAccessRule([Security.AccessControl.FileSystemAccessRule]::new($sid, 'FullControl', 'Allow'))
    if ($Shared) {
        $acl.AddAccessRule([Security.AccessControl.FileSystemAccessRule]::new(
            [Security.Principal.SecurityIdentifier]::new('S-1-1-0'), 'Read', 'Allow'))
    }
    Set-Acl -LiteralPath $Path -AclObject $acl
}
function Invoke-TestInstall {
    param([string]$Bin, [bool]$Workspace)
    $bound = if ($Workspace) { @{ WorkspaceMcp = [switch]$true } } else { @{} }
    $records = @(Invoke-CcpCommand $false $bound 'stable' '' $Bin *>&1)
    return (($records | ForEach-Object { "$_" }) -join "`n")
}
function Get-TestHostDigest {
    param([string]$BinDirectory)
    $targets = Get-CcpUpgradeTarget $BinDirectory
    return (@('claude', 'cursor', 'codex', 'install') | ForEach-Object { "$_=$(Get-CcpFileDigest $targets[$_])" }) -join ';'
}
# The expected installer-written workspace entries in all three hosts, or none.
function Confirm-TestWorkspaceHost {
    param([string]$ProfilePath, [string]$BinDirectory, [string]$ConfigPath, [string[]]$Present, [string]$Label)
    $state = Get-CcpInstallState $BinDirectory
    $expected = Join-Path (Split-Path -Parent $state.mcp_command) 'ccp-workspace-mcp.exe'
    foreach ($name in @('claude', 'cursor')) {
        $path = if ($name -eq 'claude') { Join-Path $ProfilePath '.claude.json' } else { Join-Path $ProfilePath '.cursor\mcp.json' }
        $config = Get-Content -Encoding UTF8 -LiteralPath $path -Raw | ConvertFrom-Json
        Confirm-TestCondition ($config.mcpServers.ccp.command -eq $state.mcp_command -and $config.mcpServers.ccp.env.CCP_CLIENT_BIN -eq $state.mcp_client) "${Label}: the native $name entry is not current."
        $entry = $config.mcpServers.PSObject.Properties['ccp-workspace']
        if ($Present -notcontains $name) { continue }
        Confirm-TestCondition ([bool]$entry) "${Label}: $name has no ccp-workspace entry."
        Confirm-TestCondition ($entry.Value.command -ceq $expected -and @($entry.Value.env.PSObject.Properties).Count -eq 2 -and
            $entry.Value.env.CCP_WORKSPACE_CONFIG -ceq $ConfigPath -and $entry.Value.env.CCP_CLIENT_BIN -ceq $state.mcp_client) "${Label}: the $name ccp-workspace entry is not exact."
    }
    $codex = Get-Content -Encoding UTF8 -LiteralPath (Join-Path $ProfilePath '.codex\config.toml') -Raw
    Confirm-TestCondition ((Get-TestCodexServer $codex 'ccp').transport.command -eq $state.mcp_command) "${Label}: the native Codex entry is not current."
    if ($Present -contains 'codex') {
        $server = (Get-TestCodexServer $codex 'ccp-workspace').transport
        Confirm-TestCondition ($server.command -ceq $expected -and $server.env.Count -eq 2 -and $server.env.CCP_WORKSPACE_CONFIG -ceq $ConfigPath -and
            $server.env.CCP_CLIENT_BIN -ceq $state.mcp_client) "${Label}: the Codex ccp-workspace entry is not exact."
    } else { Confirm-TestCondition (-not $codex.Contains('ccp-workspace')) "${Label}: Codex has an unexpected ccp-workspace entry." }
    if ($Present.Count) {
        Confirm-TestCondition ($state.workspace_command -ceq $expected -and $state.workspace_config -ceq $ConfigPath) "${Label}: workspace ownership was not recorded for this generation."
        Confirm-TestCondition (Test-Path -LiteralPath $expected -PathType Leaf) "${Label}: the recorded ccp-workspace-mcp is missing."
    } else { Confirm-TestCondition ($null -eq $state.PSObject.Properties['workspace_command']) "${Label}: workspace ownership was recorded without an entry." }
}
function Test-CcpWorkspaceMcp {
    param([string]$Root)
    $saved = @{}
    foreach ($name in @('USERPROFILE', 'LOCALAPPDATA', 'APPDATA', 'HOME', 'CCP_CLIENT_HOME')) { $saved[$name] = [Environment]::GetEnvironmentVariable($name, 'Process') }
    $profilePath = Join-Path $Root ('workspace profile ' + [char]0x00e9)
    $bin = Join-Path $profilePath 'bin'
    # A quote in the client home must reach every host as data, never as syntax.
    $clientHome = Join-Path $profilePath ".ccp-client with 'quote"
    $profileFile = Join-Path $clientHome 'workspace-mcp.json'
    $claudePath = Join-Path $profilePath '.claude.json'
    $cursorPath = Join-Path $profilePath '.cursor\mcp.json'
    $codexPath = Join-Path $profilePath '.codex\config.toml'
    $script:WorkspacePublisher = ${function:Publish-CcpFile}
    try {
        New-Item -ItemType Directory -Force -Path (Join-Path $profilePath '.cursor'), (Join-Path $profilePath '.codex') | Out-Null
        foreach ($name in @('USERPROFILE', 'LOCALAPPDATA', 'APPDATA')) { [Environment]::SetEnvironmentVariable($name, $profilePath, 'Process') }
        [Environment]::SetEnvironmentVariable('HOME', $null, 'Process')
        [Environment]::SetEnvironmentVariable('CCP_CLIENT_HOME', $clientHome, 'Process')
        [IO.File]::WriteAllText($claudePath, '{"other":"keep"}')
        [IO.File]::WriteAllText($codexPath, '# keep')

        # The default is unchanged: no workspace entry, record field, check or profile file.
        $checks = $script:WorkspaceChecks
        $text = Invoke-TestInstall $bin $false
        Confirm-TestWorkspaceHost $profilePath $bin $profileFile @() 'Default install'
        Confirm-TestCondition ($script:WorkspaceChecks -eq $checks -and -not $text.Contains('ccp-workspace') -and -not $text.Contains('workspace-mcp.json')) 'A default install checked or mentioned the workspace bridge.'
        Confirm-TestCondition (-not (Test-Path -LiteralPath $clientHome)) 'A default install created client state.'

        $original = [IO.File]::ReadAllText($codexPath)
        $custom = @'
[mcp_servers . "ccp"]
command = "native"
[mcp_servers . "ccp-workspace"]
command = "custom"
'@
        [IO.File]::WriteAllText($codexPath, $custom)
        $request = @{ requested = $true; previous_command = ''; previous_config = ''; command = 'new'; config = $profileFile }
        Confirm-TestCondition (-not (Set-CcpCodexConfig $codexPath 'new' 'client' '' '' $request)) 'Custom Codex server claimed.'
        Confirm-TestCondition ([IO.File]::ReadAllText($codexPath) -ceq $custom) 'Quoted Codex keys were overwritten.'
        # Out-String in Windows PowerShell wraps long paths at the host width.
        # Inspect the warning records before console formatting.
        $warnings = @(Write-CcpCodexNotice $codexPath $request 'client' 3>&1)
        $notice = ($warnings | ForEach-Object { "$_" }) -join "`n"
        Confirm-TestCondition ($notice.Contains('only if command matches new') -and $notice.Contains($profileFile)) 'Custom Codex entry received an unconditional removal notice.'
        [IO.File]::WriteAllText($codexPath, $original)
        foreach ($badList in @('{}', '[{}]', '[{"name":"ccp"},{"name":"ccp"}]')) {
            $script:CodexListOverride = $badList
            Confirm-TestFailure { Set-CcpCodexConfig $codexPath 'new' 'client' } 'Invalid Codex list accepted.'
            Confirm-TestCondition ([IO.File]::ReadAllText($codexPath) -ceq $original) 'Invalid Codex list changed config.'
        }
        $script:CodexListOverride = $null

        # A relative client home is refused with a warning; the native install still succeeds.
        [Environment]::SetEnvironmentVariable('CCP_CLIENT_HOME', 'relative client home', 'Process')
        $text = Invoke-TestInstall $bin $true
        Confirm-TestCondition ($text.Contains('not a full path')) 'A relative CCP_CLIENT_HOME was not refused.'
        Confirm-TestWorkspaceHost $profilePath $bin $profileFile @() 'Relative client home'
        [Environment]::SetEnvironmentVariable('CCP_CLIENT_HOME', $clientHome, 'Process')

        # An unrelated ccp-workspace entry is kept; the others are added, and the missing
        # profile file is explained, not created.
        $cursor = Get-Content -Encoding UTF8 -LiteralPath $cursorPath -Raw | ConvertFrom-Json
        $cursor.mcpServers | Add-Member -NotePropertyName 'ccp-workspace' -NotePropertyValue ([PSCustomObject]@{ command = 'hand-written' })
        [IO.File]::WriteAllText($cursorPath, ($cursor | ConvertTo-Json -Depth 10))
        $text = Invoke-TestInstall $bin $true
        Confirm-TestWorkspaceHost $profilePath $bin $profileFile @('claude', 'codex') 'Workspace install'
        $cursor = Get-Content -Encoding UTF8 -LiteralPath $cursorPath -Raw | ConvertFrom-Json
        $kept = $cursor.mcpServers.'ccp-workspace'
        Confirm-TestCondition ($kept.command -eq 'hand-written' -and $null -eq $kept.PSObject.Properties['env']) 'A hand-written ccp-workspace entry was changed.'
        Confirm-TestCondition ($text.Contains('Existing ccp-workspace MCP configuration retained')) 'A kept ccp-workspace entry was not reported.'
        Confirm-TestCondition ((Get-Content -Encoding UTF8 -LiteralPath $claudePath -Raw | ConvertFrom-Json).other -eq 'keep') 'Unrelated Claude settings were lost.'
        Confirm-TestCondition ((Get-Content -Encoding UTF8 -LiteralPath $codexPath -Raw).Contains('# keep')) 'Unrelated Codex settings were lost.'
        Confirm-TestCondition (-not (Test-Path -LiteralPath $clientHome)) 'The installer created the profile file or client home.'
        Confirm-TestCondition ($text.Contains($profileFile) -and $text.Contains('does not exist yet') -and $text.Contains('"profiles"')) 'The missing profile file was not explained.'
        Confirm-TestCondition ($text.Contains('Next: run ccp enroll')) 'The final hint did not suggest ccp enroll.'
        $firstGeneration = Split-Path -Parent (Split-Path -Parent (Split-Path -Parent (Get-CcpInstallState $bin).mcp_command))

        # An existing file is only inspected: a broad ACL warns, a private one does not,
        # and its bytes never change. Repeat upgrades without the switch keep entries current.
        New-Item -ItemType Directory -Force -Path $clientHome | Out-Null
        $profileText = '{"format":1,"profiles":{"office":"C:\\profiles\\office"}}'
        [IO.File]::WriteAllText($profileFile, $profileText)
        Set-TestFileAccess $profileFile $true
        $text = Invoke-TestInstall $bin $false
        Confirm-TestCondition ($text.Contains('may be readable or writable by other accounts')) 'A shared profile file was not reported.'
        Confirm-TestWorkspaceHost $profilePath $bin $profileFile @('claude', 'codex') 'First repeat upgrade'
        Set-TestFileAccess $profileFile $false
        $text = Invoke-TestInstall $bin $false
        Confirm-TestCondition (-not $text.Contains('other accounts') -and -not $text.Contains('does not exist yet')) 'A private profile file was reported.'
        Confirm-TestWorkspaceHost $profilePath $bin $profileFile @('claude', 'codex') 'Second repeat upgrade'
        Confirm-TestCondition (-not (Test-Path -LiteralPath $firstGeneration)) 'Retention did not prune the first workspace generation.'
        Confirm-TestCondition ([IO.File]::ReadAllText($profileFile) -ceq $profileText) 'The installer changed workspace-mcp.json.'
        Confirm-TestCondition (@(Get-ChildItem -LiteralPath $clientHome -Force).Count -eq 1) 'The installer wrote beside workspace-mcp.json.'
        $link = Join-Path $profilePath 'linked-workspace-config'
        $linkType = if ($savedEnvironment['OS'] -eq 'Windows_NT') { 'Junction' } else { 'SymbolicLink' }
        New-Item -ItemType $linkType -Path $link -Target $clientHome | Out-Null
        try { $text = (@(Write-CcpWorkspaceConfigNotice $link 3>&1) | ForEach-Object { "$_" }) -join "`n" }
        finally { (Get-Item -LiteralPath $link -Force).Delete() }
        Confirm-TestCondition ($text.Contains('not a regular file')) 'A linked profile file was not reported.'

        # A removed entry is not re-added by a plain upgrade, only by the switch.
        $claude = Get-Content -Encoding UTF8 -LiteralPath $claudePath -Raw | ConvertFrom-Json
        [void]$claude.mcpServers.PSObject.Properties.Remove('ccp-workspace')
        [IO.File]::WriteAllText($claudePath, ($claude | ConvertTo-Json -Depth 10))
        Invoke-TestInstall $bin $false | Out-Null
        Confirm-TestWorkspaceHost $profilePath $bin $profileFile @('codex') 'Upgrade after removal'
        Confirm-TestCondition ($null -eq (Get-Content -Encoding UTF8 -LiteralPath $claudePath -Raw | ConvertFrom-Json).mcpServers.PSObject.Properties['ccp-workspace']) 'A removed ccp-workspace entry was re-added.'
        [Environment]::SetEnvironmentVariable('CCP_CLIENT_HOME', 'relative client home', 'Process')
        $text = Invoke-TestInstall $bin $true
        Confirm-TestCondition ($text.Contains('not a full path')) 'Relative home accepted on a workspace upgrade.'
        Confirm-TestWorkspaceHost $profilePath $bin $profileFile @('codex') 'Relative home after removal'
        Confirm-TestCondition ($null -eq (Get-Content -Encoding UTF8 -LiteralPath $claudePath -Raw | ConvertFrom-Json).mcpServers.PSObject.Properties['ccp-workspace']) 'A relative home restored a deleted workspace entry.'
        [Environment]::SetEnvironmentVariable('CCP_CLIENT_HOME', $clientHome, 'Process')
        Invoke-TestInstall $bin $true | Out-Null
        Confirm-TestWorkspaceHost $profilePath $bin $profileFile @('claude', 'codex') 'Re-added workspace entry'

        # Failed candidates and failed publication restore every host and the record.
        $before = Get-TestHostDigest $bin
        foreach ($failure in @('workspace-import', 'workspace-entrypoint')) {
            $script:BuildFailure = $failure; $script:BuildFailureReached = $false
            try { Confirm-TestFailure { Invoke-TestInstall $bin $true } "A $failure failure was accepted." }
            finally { $script:BuildFailure = '' }
            Confirm-TestCondition ($script:BuildFailureReached -and $script:LastFailureMessage.Contains('ccp-workspace-mcp entry point')) "The $failure failure was not reported."
            Confirm-TestCondition ((Get-TestHostDigest $bin) -eq $before) "A $failure failure changed host configuration."
        }
        $script:WorkspaceInstallRecord = (Get-CcpUpgradeTarget $bin).install
        $script:WorkspacePublishFired = $false
        Set-Item Function:Publish-CcpFile {
            param([string]$Source, [string]$Destination)
            if ($Destination -eq $script:WorkspaceInstallRecord -and -not $script:WorkspacePublishFired) {
                $script:WorkspacePublishFired = $true
                throw 'Fixture interrupted ownership publication.'
            }
            & $script:WorkspacePublisher $Source $Destination
        }
        try { Confirm-TestFailure { Invoke-TestInstall $bin $true } 'An interrupted workspace upgrade was accepted.' }
        finally { Set-Item Function:Publish-CcpFile $script:WorkspacePublisher }
        Confirm-TestCondition $script:WorkspacePublishFired 'The ownership publication failure was not reached.'
        Confirm-TestCondition ((Get-TestHostDigest $bin) -eq $before) 'Rollback did not restore the hosts and the ownership record.'
        Confirm-TestCondition (-not (Test-Path -LiteralPath (Join-Path $bin '.ccp-upgrade.json'))) 'Rollback kept its journal.'
        Confirm-TestWorkspaceHost $profilePath $bin $profileFile @('claude', 'codex') 'Rolled back upgrade'

        # -WorkspaceMcp cannot be combined with -Uninstall, and the refusal changes nothing.
        Confirm-TestFailure { Invoke-CcpCommand $true @{ WorkspaceMcp = [switch]$true } 'stable' '' $bin } 'Uninstall accepted -WorkspaceMcp.'
        Confirm-TestCondition ($script:LastFailureMessage.StartsWith('CCP uninstall failed') -and $script:LastFailureMessage.Contains('-WorkspaceMcp')) 'The -WorkspaceMcp refusal was not explained.'
        Confirm-TestCondition ((Get-TestHostDigest $bin) -eq $before) 'A refused uninstall changed files.'

        # Uninstall removes only the recorded entries and keeps the profile file.
        $codexBefore = [IO.File]::ReadAllText($codexPath)
        $text = Invoke-TestUninstall $bin
        $claude = Get-Content -Encoding UTF8 -LiteralPath $claudePath -Raw | ConvertFrom-Json
        Confirm-TestCondition ($null -eq $claude.mcpServers.PSObject.Properties['ccp'] -and $null -eq $claude.mcpServers.PSObject.Properties['ccp-workspace'] -and $claude.other -eq 'keep') 'Uninstall did not remove exactly the recorded Claude entries.'
        $cursor = Get-Content -Encoding UTF8 -LiteralPath $cursorPath -Raw | ConvertFrom-Json
        Confirm-TestCondition ($null -eq $cursor.mcpServers.PSObject.Properties['ccp'] -and $cursor.mcpServers.'ccp-workspace'.command -eq 'hand-written') 'Uninstall removed a hand-written ccp-workspace entry.'
        Confirm-TestCondition ($text.Contains('the ccp and ccp-workspace entries from') -and $text.Contains('ccp-workspace entry in')) 'Uninstall did not report the workspace entries.'
        Confirm-TestCondition ([IO.File]::ReadAllText($codexPath) -ceq $codexBefore -and $text.Contains('[mcp_servers.ccp-workspace]')) 'Uninstall edited Codex or omitted the ccp-workspace reminder.'
        Confirm-TestCondition ([IO.File]::ReadAllText($profileFile) -ceq $profileText) 'Uninstall changed workspace-mcp.json.'
        Confirm-TestCondition (-not (Test-Path -LiteralPath (Join-Path $bin '.ccp-install.json'))) 'Uninstall kept the ownership record.'
    } finally {
        Set-Item Function:Publish-CcpFile $script:WorkspacePublisher
        $script:BuildFailure = ''
        foreach ($name in $saved.Keys) { [Environment]::SetEnvironmentVariable($name, $saved[$name], 'Process') }
    }
}
function Invoke-CcpNative {
    param([string]$Executable, [string[]]$ArgumentList, [switch]$Capture)
    $script:NativeCalls.Add(@{ Executable = $Executable; Arguments = $ArgumentList })
    if ($script:RejectPythonVersion -and $ArgumentList -contains '-c') { throw 'Fixture unsupported Python version.' }
    if ($Executable -eq 'gh' -and $script:RejectAttestation) { throw 'Fixture attestation failure.' }
    if ($Executable -eq 'codex') {
        if ($script:RejectCodex) { $script:CodexFailureReached = $true; throw 'Fixture interrupted Codex update.' }
        $path = Join-Path $env:CODEX_HOME 'config.toml'
        $text = Get-Content -Encoding UTF8 -LiteralPath $path -Raw
        $text = $text -replace '(?m)^\[mcp_servers\s*\.\s*"([^"]+)"\]', '[mcp_servers.$1]'
        if ($ArgumentList -contains 'list') {
            if (-not $Capture) { throw 'Host list output must be captured.' }
            if ($null -ne $script:CodexListOverride) { return $script:CodexListOverride }
            $servers = @(foreach ($match in [regex]::Matches($text, '(?m)^\[mcp_servers\.([\w-]+)\]')) {
                @{ name = $match.Groups[1].Value }
            })
            return (ConvertTo-Json -InputObject $servers)
        }
        $name = $ArgumentList[2]
        if ($ArgumentList -contains 'get') {
            if (-not $Capture) { throw 'Host query output must be captured.' }
            return (Get-TestCodexServer $text $name | ConvertTo-Json -Depth 5)
        }
        $text = [regex]::Replace($text, '(?ms)^\[mcp_servers\.' + [regex]::Escape($name) + '(?:\.env)?\]\r?\n.*?(?=^\[|\z)', '')
        $command = $ArgumentList[-1] | ConvertTo-Json -Compress
        $lines = @()
        for ($index = 0; $index -lt $ArgumentList.Count - 1; $index++) {
            if ($ArgumentList[$index] -ne '--env') { continue }
            $pair = $ArgumentList[$index + 1]
            $split = $pair.IndexOf('=')
            $lines += $pair.Substring(0, $split) + ' = ' + ($pair.Substring($split + 1) | ConvertTo-Json -Compress)
        }
        [IO.File]::WriteAllText($path, $text + ("`n[mcp_servers.{0}]`ncommand = {1}`n[mcp_servers.{0}.env]`n{2}`n" -f $name, $command, ($lines -join "`n")))
    }
    if ($ArgumentList -contains 'venv') {
        $scripts = Join-Path $ArgumentList[-1] 'Scripts'
        New-Item -ItemType Directory -Force -Path $scripts | Out-Null
        [IO.File]::WriteAllText((Join-Path $scripts 'python.exe'), 'fixture')
        if ($script:BuildFailure -eq 'venv') { $script:BuildFailureReached = $true; throw 'Fixture interrupted venv creation.' }
    }
    if ($ArgumentList -contains 'pip') {
        $command = Join-Path (Split-Path $Executable) 'ccp-mcp-server.exe'
        [IO.File]::WriteAllText($command, $script:BridgeBytes)
        if ($script:BuildFailure -eq 'pip') { $script:BuildFailureReached = $true; [IO.File]::Delete($command); throw 'Fixture interrupted package install.' }
        if ($script:BuildFailure -eq 'entrypoint') { $script:BuildFailureReached = $true; [IO.File]::Delete($command) }
        if ($script:BuildFailure -eq 'workspace-entrypoint') { $script:BuildFailureReached = $true }
        else { [IO.File]::WriteAllText((Join-Path (Split-Path $Executable) 'ccp-workspace-mcp.exe'), 'workspace ' + $script:BridgeBytes) }
    }
    if ($ArgumentList -contains '-c' -and ($ArgumentList -join ' ').Contains('importlib.metadata') -and $script:BuildFailure -eq 'import') {
        $script:BuildFailureReached = $true
        throw 'Fixture package import failed.'
    }
    if ($ArgumentList -contains '-c' -and ($ArgumentList -join ' ').Contains("e.name == 'ccp-workspace-mcp'")) {
        $script:WorkspaceChecks++
        if ($script:BuildFailure -eq 'workspace-import') { $script:BuildFailureReached = $true; throw 'Fixture workspace entry point failed.' }
    }
}
# Read one server table the way `codex mcp get --json` reports it.
function Get-TestCodexServer {
    param([string]$Text, [string]$Name)
    $escaped = [regex]::Escape($Name)
    $command = [regex]::Match($Text, '(?m)^\[mcp_servers\.' + $escaped + '\]\r?\ncommand = ("[^\r\n]*")\r?$').Groups[1].Value | ConvertFrom-Json
    $block = [regex]::Match($Text, '(?ms)^\[mcp_servers\.' + $escaped + '\.env\]\r?\n(.*?)(?=^\[|\z)').Groups[1].Value
    $variables = [ordered]@{}
    foreach ($line in [regex]::Matches($block, '(?m)^([A-Z_]+) = ("[^\r\n]*")\r?$')) {
        $variables[$line.Groups[1].Value] = $line.Groups[2].Value | ConvertFrom-Json
    }
    return @{transport = @{type = 'stdio'; command = $command; args = @(); env = $variables}}
}
function Save-CcpReleaseFile {
    param([string]$Uri, [string]$OutFile)
    $script:DownloadUrls.Add($Uri)
    Copy-Item -LiteralPath (Join-Path $fixture ($Uri.Split('/')[-1])) -Destination $OutFile
}
function Get-CcpReleaseResponse {
    param([string]$Uri)
    if ($Uri.EndsWith('/latest')) {
        return @{ tag_name = $script:LatestStableTag; draft = $false; prerelease = $false }
    }
    return @(
        @{ tag_name = $script:LatestStableTag; draft = $false; prerelease = $false; published_at = '2026-01-04' },
        @{ tag_name = 'nightly-2026-01-02-aaaaaaaaaaaa'; draft = $false; prerelease = $true; published_at = '2026-01-02' },
        @{ tag_name = 'nightly-2026-01-03-aaaaaaaaaaaa'; draft = $true; prerelease = $true; published_at = '2026-01-03' }
    )
}
# The full flow exercises PATH intent without altering the user's registry.
$setUserPath = ${function:Set-CcpUserPath}
function Set-CcpUserPath {
    [CmdletBinding(SupportsShouldProcess)]
    param([string]$BinDirectory)
    if (-not $PSCmdlet.ShouldProcess($BinDirectory, 'Configure CCP')) { return }
    $script:ObservedBinDirectory = $BinDirectory
}

try {
    New-Item -ItemType Directory -Force -Path $profileDirectory | Out-Null
    $env:USERPROFILE = $profileDirectory
    $env:LOCALAPPDATA = $profileDirectory
    $env:APPDATA = $profileDirectory
    Test-CcpApplicationResolution $testRoot $systemPython
    $script:RejectPythonVersion = $true
    try {
        $message = ''
        try { Resolve-CcpPython } catch { $message = $_.Exception.Message }
        Confirm-TestCondition ($message.Contains('Install Python 3.10 or newer')) 'Unsupported Python version did not fail with installation guidance.'
    } finally { $script:RejectPythonVersion = $false }
    $fixture = New-CcpPrivateStage $profileDirectory
    $packagedAssets = @($CcpClientAsset, 'ccp-mcp.tar.gz')
    foreach ($platform in @('linux-x86_64', 'linux-aarch64', 'darwin-x86_64', 'darwin-aarch64')) {
        $packagedAssets += @("ccp-client-$platform", "ccp-server-$platform")
    }
    foreach ($name in $packagedAssets) {
        $path = Join-Path $fixture $name
        [IO.File]::WriteAllText($path, "fixture bytes for $name")
    }
    # Use the actual release producer, then retain mutable records for fault cases.
    & $nativeRunner 'python' @((Join-Path $root 'scripts/nightly.py'), 'prepare', '--dist', $fixture, '--sha', ('a' * 40))
    Confirm-TestCondition ($LASTEXITCODE -eq 0) 'Release fixture packaging failed.'
    $manifestPath = Join-Path $fixture 'ccp-release.json'
    $packaged = Get-Content -Encoding UTF8 -LiteralPath $manifestPath -Raw | ConvertFrom-Json
    $manifest = @{
        format = $packaged.format; repository = $packaged.repository; source_sha = $packaged.source_sha
        package_version = $packaged.package_version; platforms = $packaged.platforms
        contracts = $packaged.contracts; artifacts = @{}
    }
    foreach ($property in $packaged.artifacts.PSObject.Properties) {
        $manifest.artifacts[$property.Name] = @{ size = $property.Value.size; sha256 = $property.Value.sha256 }
    }
    Confirm-TestCondition ($manifest.artifacts.Count -eq 11) 'Fixture differs from the release producer inventory.'
    Confirm-TestCondition ($manifest.platforms.Count -eq 5) 'Fixture is missing real release platforms.'
    Confirm-TestCondition (Test-CcpBootstrapRef ('a' * 40) '1.2.3') 'Full commit SHA was rejected.'
    Confirm-TestCondition (Test-CcpBootstrapRef 'v1.2.3' '1.2.3') 'Matching release tag was rejected.'
    Confirm-TestCondition (-not (Test-CcpBootstrapRef 'v1.2.3' '1.2.4')) 'Mismatched release tag was accepted.'
    Confirm-TestCondition (-not (Test-CcpBootstrapRef 'main' '1.2.3')) 'Moving main ref was accepted.'
    Confirm-TestCondition (Test-CcpBootstrapRef 'v0.2.0' '0.2.0') 'Stable source rejected its stable bootstrap pin.'
    Confirm-TestCondition (Test-CcpBootstrapRef 'v0.2.0' '0.2.0-rc.2') 'RC source rejected the stable bootstrap pin.'
    Confirm-TestCondition (Test-CcpBootstrapRef ('a' * 40) '0.2.0-rc.2') 'RC source rejected a full commit pin.'
    Confirm-TestCondition (-not (Test-CcpBootstrapRef 'main' '0.2.0-rc.2')) 'RC source accepted moving main.'
    Confirm-TestCondition (-not (Test-CcpBootstrapRef 'v0.2.0-rc.2' '0.2.0-rc.2')) 'Prerelease bootstrap tag was accepted.'
    Confirm-TestCondition (-not (Test-CcpBootstrapRef 'v0.3.0' '0.2.0-rc.2')) 'RC source accepted a different stable version.'
    Confirm-TestCondition (-not (Test-CcpBootstrapRef 'v0.2.0' '0.2.1-rc.2')) 'RC source accepted a different patch version.'
    Confirm-TestCondition (-not (Test-CcpBootstrapRef 'v0.2.0' '0.2.0-beta.1')) 'An unrelated prerelease suffix was stripped.'
    foreach ($document in @('README.md', 'docs/client.md', 'docs/install.md')) {
        $instructions = Get-Content -Encoding UTF8 -LiteralPath (Join-Path $root $document) -Raw
        $urls = [regex]::Matches($instructions, 'https://raw\.githubusercontent\.com/squid-proxy-lovers/ccp/([^/\s]+)/install\.ps1')
        Confirm-TestCondition ($urls.Count -gt 0) 'Bootstrap instructions are missing a pinned URL.'
        foreach ($url in $urls) {
            Confirm-TestCondition (Test-CcpBootstrapRef $url.Groups[1].Value $packaged.package_version) 'Bootstrap ref must be a full SHA or the stable release tag matching the source version.'
        }
        Confirm-TestCondition (-not $instructions.Contains('/ccp/main/install.ps1')) 'Bootstrap instructions still execute the moving main branch.'
    }
    # The bootstrap checkout may be an RC; the mocked selected release is stable.
    # Keep $packaged.package_version above unchanged for source-version pin checks.
    $manifest.package_version = $packaged.package_version -creplace '-rc\.[0-9]+$', ''
    $stableTag = "v$($manifest.package_version)"
    $script:LatestStableTag = $stableTag
    $manifest | ConvertTo-Json -Depth 10 | Set-Content -LiteralPath $manifestPath
    [IO.File]::WriteAllText((Join-Path $fixture 'ccp-provenance.json'), 'fixture attestation')
    Confirm-TestCondition ((Get-CcpReleaseTag stable '') -eq $stableTag) 'Stable selection failed.'
    try {
        foreach ($invalid in @('v0.2.0-rc.1', 'v0.2.0-beta.1', 'v0.2.0+build', 'v00.2.0', 'v0.02.0', 'v0.2.00')) {
            $script:LatestStableTag = $invalid
            Confirm-TestFailure { Get-CcpReleaseTag stable '' } 'A malformed or prerelease latest tag was accepted as stable.'
        }
    } finally { $script:LatestStableTag = $stableTag }
    Confirm-TestCondition ((Get-CcpReleaseTag nightly '') -eq 'nightly-2026-01-02-aaaaaaaaaaaa') 'Nightly selection included a draft.'
    Confirm-TestFailure { Get-CcpReleaseTag stable 'nightly-2026-01-02-aaaaaaaaaaaa' } 'Stable accepted a nightly pin.'
    Confirm-TestFailure { Get-CcpReleaseTag nightly '../bad' } 'Invalid tag accepted.'
    Confirm-CcpRelease $fixture stable $stableTag
    $arguments = $script:NativeCalls[-1].Arguments
    foreach ($flag in @('--bundle', '--hostname', '--repo', '--cert-identity', '--cert-oidc-issuer',
            '--source-ref', '--source-digest', '--signer-digest', '--deny-self-hosted-runners')) {
        Confirm-TestCondition ($arguments -contains $flag) "Missing publisher policy: $flag"
    }
    Confirm-TestCondition ($arguments -contains "refs/tags/$stableTag") 'Wrong stable provenance ref.'
    Confirm-CcpRelease $fixture nightly 'nightly-2026-01-02-aaaaaaaaaaaa'
    Confirm-TestCondition ($script:NativeCalls[-1].Arguments -contains 'refs/heads/main') 'Wrong nightly provenance ref.'
    Confirm-TestFailure { Confirm-CcpRelease $fixture stable 'v0.1.1' } 'Stable mismatch accepted.'
    Confirm-TestFailure { Confirm-CcpRelease $fixture nightly 'nightly-2026-01-02-bbbbbbbbbbbb' } 'Nightly mismatch accepted.'
    $manifest.repository = 'untrusted/ccp'
    $manifest | ConvertTo-Json -Depth 10 | Set-Content -LiteralPath $manifestPath
    Confirm-TestFailure { Confirm-CcpRelease $fixture stable $stableTag } 'Foreign publisher accepted.'
    $manifest.repository = $CcpRepository
    $manifest | ConvertTo-Json -Depth 10 | Set-Content -LiteralPath $manifestPath
    $script:RejectAttestation = $true
    Confirm-TestFailure { Confirm-CcpRelease $fixture stable $stableTag } 'Attestation failure accepted.'
    $script:RejectAttestation = $false
    foreach ($name in @($CcpClientAsset, 'ccp-mcp.tar.gz', 'build-info.json')) {
        $path = Join-Path $fixture $name
        $original = [IO.File]::ReadAllBytes($path)
        $tampered = $original.Clone()
        $tampered[0] = $tampered[0] -bxor 1
        [IO.File]::WriteAllBytes($path, $tampered)
        Confirm-TestFailure { Confirm-CcpRelease $fixture stable $stableTag } "Tampered $name accepted."
        [IO.File]::WriteAllBytes($path, $original)
    }
    $manifest.artifacts.Remove($CcpClientAsset)
    $manifest | ConvertTo-Json -Depth 10 | Set-Content -LiteralPath $manifestPath
    Confirm-TestFailure { Confirm-CcpRelease $fixture stable $stableTag } 'Missing client manifest entry accepted.'
    $manifest.artifacts[$CcpClientAsset] = @{
        size = (Get-Item (Join-Path $fixture $CcpClientAsset)).Length
        sha256 = (Get-FileHash (Join-Path $fixture $CcpClientAsset)).Hash.ToLowerInvariant()
    }
    $manifest | ConvertTo-Json -Depth 10 | Set-Content -LiteralPath $manifestPath

    $env:OS = 'Windows_NT'
    $env:PROCESSOR_ARCHITECTURE = 'AMD64'
    $env:USERPROFILE = $profileDirectory
    $env:LOCALAPPDATA = $profileDirectory
    $env:APPDATA = $profileDirectory
    $claudeOriginal = '{"other":"keep","lastSeen":"2026-11-12T01:02:03.1200000+02:00","empty":[],"values":[null,false,1]}'
    [IO.File]::WriteAllText((Join-Path $profileDirectory '.claude.json'), $claudeOriginal)
    New-Item -ItemType Directory -Path (Join-Path $profileDirectory '.cursor'), (Join-Path $profileDirectory '.codex') | Out-Null
    [IO.File]::WriteAllText((Join-Path $profileDirectory '.codex/config.toml'), '# keep')
    $legacyScripts = Join-Path $profileDirectory '.ccp-mcp/venv/Scripts'
    New-Item -ItemType Directory -Force -Path $legacyScripts | Out-Null
    [IO.File]::WriteAllText((Join-Path $legacyScripts 'python.exe'), 'legacy interpreter')
    [IO.File]::WriteAllText((Join-Path $legacyScripts 'ccp-mcp-server.exe'), 'legacy bridge')
    $script:LatestStableTag = "$stableTag-rc.1"
    $downloadsBefore = $script:DownloadUrls.Count
    try {
        Confirm-TestFailure { Install-CcpWindows stable '' $InstallDir } 'A mislabeled release candidate was installed as stable.'
        Confirm-TestCondition ($script:LastFailureMessage.Contains('No valid stable release')) 'The mislabeled release was not rejected by stable discovery.'
        Confirm-TestCondition ($script:DownloadUrls.Count -eq $downloadsBefore -and -not (Test-Path -LiteralPath $InstallDir)) 'Rejected stable discovery downloaded or installed files.'
    } finally { $script:LatestStableTag = $stableTag }
    $script:RejectAttestation = $true
    Confirm-TestFailure { Install-CcpWindows stable '' $InstallDir } 'Full flow ignored attestation failure.'
    Confirm-TestCondition (-not (Test-Path -LiteralPath $InstallDir)) 'Failed verification created the install directory.'
    $script:RejectAttestation = $false
    Install-CcpWindows stable '' $InstallDir
    Confirm-TestCondition ($script:ObservedBinDirectory -eq $InstallDir) 'PATH was not configured.'
    Confirm-TestCondition (Test-Path -LiteralPath (Join-Path $InstallDir 'ccp-client.exe')) 'Client was not installed.'
    $claude = Get-Content -Encoding UTF8 -LiteralPath (Join-Path $profileDirectory '.claude.json') -Raw | ConvertFrom-Json
    Confirm-TestCondition ($claude.other -eq 'keep') 'Unrelated host setting was lost.'
    Confirm-TestCondition (@($claude.empty).Count -eq 0 -and $claude.values.Count -eq 3 -and $null -eq $claude.values[0] -and $claude.values[1] -is [bool] -and -not $claude.values[1] -and $claude.values[2] -eq 1) 'Untouched JSON array or primitive values changed.'
    $claudeText = Get-Content -Encoding UTF8 -LiteralPath (Join-Path $profileDirectory '.claude.json') -Raw
    $lastSeen = [regex]::Match($claudeText, '"lastSeen"\s*:\s*"([^"]*)"').Groups[1].Value
    Confirm-TestCondition ($lastSeen -ceq '2026-11-12T01:02:03.1200000+02:00') 'An untouched ISO timestamp string was reformatted.'
    Confirm-TestCondition ($claude.mcpServers.ccp.env.CCP_CLIENT_BIN -eq (Get-CcpInstallState $InstallDir).mcp_client) 'MCP client path was not encoded correctly.'
    Confirm-TestCondition ($script:NativeCalls.Executable -contains 'codex') 'Codex MCP command was not called.'
    $claudeBackup = @(Get-ChildItem -LiteralPath $profileDirectory -Force -Filter '.claude.json.backup.*')
    Confirm-TestCondition ($claudeBackup.Count -eq 1) 'Claude config backup was not written.'
    Confirm-TestCondition (([IO.File]::ReadAllText($claudeBackup[0].FullName)) -eq $claudeOriginal) 'Claude backup differs from the original bytes.'
    $codexDirectory = Join-Path $profileDirectory '.codex'
    $codexPath = Join-Path $codexDirectory 'config.toml'
    $codexBackup = @(Get-ChildItem -LiteralPath $codexDirectory -Filter 'config.toml.backup.*')
    Confirm-TestCondition ($codexBackup.Count -eq 1) 'Codex config backup was not written.'
    Confirm-TestCondition (([IO.File]::ReadAllText($codexBackup[0].FullName)) -eq '# keep') 'Codex backup differs from the original bytes.'
    Confirm-TestCondition ((Get-Content -Encoding UTF8 -LiteralPath $codexPath -Raw).Contains('# keep')) 'Codex lost unrelated configuration.'
    $beforeInterruptedConfig = [IO.File]::ReadAllText($codexPath)
    $script:RejectCodex = $true
    Confirm-TestFailure { Set-CcpCodexConfig $codexPath 'fixture' 'fixture' (Get-CcpInstallState $InstallDir).mcp_command (Get-CcpInstallState $InstallDir).mcp_client } 'Interrupted Codex update was accepted.'
    $script:RejectCodex = $false
    Confirm-TestCondition (([IO.File]::ReadAllText($codexPath)) -eq $beforeInterruptedConfig) 'Interrupted update replaced the existing Codex config.'
    Confirm-TestCondition (@(Get-ChildItem -LiteralPath $codexDirectory -Force -Filter '.ccp-stage-*').Count -eq 0) 'Interrupted update leaked staging files.'
    $pipCalls = @($script:NativeCalls | Where-Object { $_.Arguments -contains 'pip' })
    Confirm-TestCondition ($pipCalls[0].Executable.EndsWith((Join-Path 'Scripts' 'python.exe'))) 'MCP did not use the venv Python.'
    $downloadedClient = Join-Path $fixture $CcpClientAsset
    [IO.File]::WriteAllText($downloadedClient, 'updated verified client')
    $manifest.artifacts[$CcpClientAsset] = @{
        size = (Get-Item $downloadedClient).Length
        sha256 = (Get-FileHash $downloadedClient).Hash.ToLowerInvariant()
    }
    $manifest | ConvertTo-Json -Depth 10 | Set-Content -LiteralPath $manifestPath
    Install-CcpWindows stable '' $InstallDir
    Confirm-TestCondition ((Get-FileHash (Join-Path $InstallDir 'ccp-client.exe')).Hash -eq
        (Get-FileHash $downloadedClient).Hash) 'Re-running did not update the client.'
    $venvCalls = @($script:NativeCalls | Where-Object { $_.Arguments -contains 'venv' })
    Confirm-TestCondition ($venvCalls.Count -eq 2) 'Each successful upgrade must build a separate venv.'
    Test-CcpUpgradeRollback $fixture $InstallDir $manifest $manifestPath
    Test-CcpRestartableRecovery $fixture $InstallDir $manifest $manifestPath
    $aliasPath = Join-Path $InstallDir 'ccp.exe'
    if (Test-Path -LiteralPath $aliasPath) {
        Confirm-TestCondition ((Get-FileHash $aliasPath).Hash -eq (Get-FileHash $downloadedClient).Hash) 'Owned ccp alias was not updated.'
        [IO.File]::WriteAllText($aliasPath, 'unrelated ccp')
        Install-CcpWindows stable '' $InstallDir
        Confirm-TestCondition ((Get-Content -Encoding UTF8 -LiteralPath $aliasPath -Raw) -eq 'unrelated ccp') 'Existing ccp command was overwritten.'
    }
    $cursorPath = Join-Path $profileDirectory '.cursor/mcp.json'
    [IO.File]::WriteAllText($cursorPath, '{"mcpServers":{"ccp":{"command":"custom"}}}')
    Confirm-TestCondition (-not (Set-CcpJsonHost $cursorPath 'new' 'new')) 'A retained host entry reported workspace ownership.'
    $cursor = Get-Content -Encoding UTF8 -LiteralPath $cursorPath -Raw | ConvertFrom-Json
    Confirm-TestCondition ($cursor.mcpServers.ccp.command -eq 'custom') 'Existing CCP host config was overwritten.'
    $outside = Join-Path $testRoot 'outside-profile'
    New-Item -ItemType Directory -Path $outside | Out-Null
    $redirected = Join-Path $profileDirectory 'redirected'
    $linkType = if ($savedEnvironment['OS'] -eq 'Windows_NT') { 'Junction' } else { 'SymbolicLink' }
    New-Item -ItemType $linkType -Path $redirected -Target $outside | Out-Null
    try {
        Confirm-TestFailure { Publish-CcpFile (Join-Path $InstallDir 'ccp-client.exe') (Join-Path $redirected 'client.exe') } 'Linked publication parent was accepted.'
        Confirm-TestFailure { Confirm-CcpPrivateStage $redirected } 'Linked staging directory was accepted.'
        Confirm-TestCondition (-not (Test-Path -LiteralPath (Join-Path $outside 'client.exe'))) 'Linked parent redirected publication outside the user profile.'
    } finally { (Get-Item -LiteralPath $redirected -Force).Delete() }
    $interruptedTarget = Join-Path $InstallDir 'interrupted.exe'
    [IO.File]::WriteAllText($interruptedTarget, 'retain old verified bytes')
    $script:SavedStageCheck = ${function:Confirm-CcpPrivateStage}
    $script:StageChecks = 0
    Set-Item Function:Confirm-CcpPrivateStage {
        param([string]$Path)
        $script:StageChecks++
        if ($script:StageChecks -eq 2) { throw 'Fixture interrupted before final publication.' }
        & $script:SavedStageCheck $Path
    }
    try {
        Confirm-TestFailure { Publish-CcpFile (Join-Path $InstallDir 'ccp-client.exe') $interruptedTarget } 'Interrupted publication was accepted.'
        Confirm-TestCondition ($script:StageChecks -ge 3) 'Final staging recheck or cleanup did not run.'
        Confirm-TestCondition ((Get-Content -Encoding UTF8 -LiteralPath $interruptedTarget -Raw) -eq 'retain old verified bytes') 'Interrupted publication replaced the old client.'
    } finally { Set-Item Function:Confirm-CcpPrivateStage $script:SavedStageCheck }
    if ($savedEnvironment['OS'] -eq 'Windows_NT') {
        $private = New-CcpPrivateStage $profileDirectory
        $originalAcl = Get-Acl -LiteralPath $private
        $expandedAcl = Get-Acl -LiteralPath $private
        $expandedAcl.AddAccessRule([Security.AccessControl.FileSystemAccessRule]::new(
            [Security.Principal.SecurityIdentifier]::new('S-1-1-0'), 'Read', 'Allow'))
        Set-Acl -LiteralPath $private -AclObject $expandedAcl
        Confirm-TestFailure { Confirm-CcpPrivateStage $private } 'Overly broad staging ACL was accepted.'
        Set-Acl -LiteralPath $private -AclObject $originalAcl
        Remove-CcpPrivateStage $private
    }
    Test-CcpBoundedRetention $fixture $InstallDir $manifest $manifestPath
    Test-CcpUninstall $testRoot
    Test-CcpWorkspaceMcp $testRoot
    foreach ($call in $script:NativeCalls) {
        if ($call.Executable -eq $systemPython -or (Split-Path -Leaf $call.Executable) -eq 'python.exe') {
            Confirm-TestCondition ($call.Arguments[0] -ceq '-I') "$($call.Executable) ran without Python isolated mode."
        }
    }
    Confirm-TestCondition ($ast.ParamBlock.Parameters.Name.VariablePath.UserPath -contains 'Uninstall') 'The installer has no -Uninstall switch.'
    Confirm-TestCondition ($ast.ParamBlock.Parameters.Name.VariablePath.UserPath -contains 'WorkspaceMcp') 'The installer has no -WorkspaceMcp switch.'
    $directoryTarget = Join-Path $InstallDir 'directory'
    New-Item -ItemType Directory -Path $directoryTarget | Out-Null
    Confirm-TestFailure { Publish-CcpFile (Join-Path $fixture $CcpClientAsset) $directoryTarget } 'Directory destination accepted.'
    Confirm-TestCondition (@(Get-ChildItem -LiteralPath $InstallDir -Force -Filter '.ccp-stage-*').Count -eq 0) 'Staging files leaked.'
    foreach ($url in $script:DownloadUrls) {
        Confirm-TestCondition ($url.StartsWith("https://github.com/$CcpRepository/releases/download/$stableTag/")) 'Download used an unofficial or moving release URL.'
    }
    if ($savedEnvironment['OS'] -eq 'Windows_NT') {
        $savedPath = [Environment]::GetEnvironmentVariable('Path', 'User')
        try {
            & $setUserPath $InstallDir
            & $setUserPath $InstallDir
            $entries = [Environment]::GetEnvironmentVariable('Path', 'User') -split ';'
            Confirm-TestCondition (@($entries | Where-Object { $_ -eq $InstallDir }).Count -eq 1) 'User PATH update was not idempotent.'
        } finally { [Environment]::SetEnvironmentVariable('Path', $savedPath, 'User') }
    }
} finally {
    foreach ($name in $savedEnvironment.Keys) {
        [Environment]::SetEnvironmentVariable($name, $savedEnvironment[$name], 'Process')
    }
    if (Test-Path -LiteralPath $testRoot) { Remove-Item -LiteralPath $testRoot -Recurse -Force }
}
# Expected native failures leave LASTEXITCODE nonzero. Report success only after
# every assertion and cleanup completed; a terminating failure never reaches here.
Write-Information -InformationAction Continue 'Windows installer fixture regressions passed.'
exit 0
