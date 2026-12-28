#requires -Version 5.1
# Copyright (C) 2026 Squid Proxy Lovers
# SPDX-License-Identifier: AGPL-3.0-or-later
# Fetch this bootstrap from an immutable reviewed commit; see README.md.
[CmdletBinding()]
param(
    [ValidateSet('stable', 'nightly')][string]$Channel = 'stable',
    [string]$Version = '',
    [string]$InstallDir = "$env:LOCALAPPDATA\ccp\bin",
    [switch]$Uninstall,
    [switch]$WorkspaceMcp
)

$ErrorActionPreference = 'Stop'
$CcpRepository = 'Squid-Proxy-Lovers/ccp'
$CcpClientAsset = 'ccp-client-windows-x86_64.exe'
$script:CcpUpgrade = $null
$script:CcpRetentionDirectory = $null

function Test-CcpPythonAlias {
    param([string]$Path)
    if (-not $env:LOCALAPPDATA) { return $false }
    $aliases = [IO.Path]::GetFullPath((Join-Path $env:LOCALAPPDATA 'Microsoft\WindowsApps'))
    $prefix = $aliases.TrimEnd([IO.Path]::DirectorySeparatorChar) + [IO.Path]::DirectorySeparatorChar
    return [IO.Path]::GetFullPath($Path).StartsWith($prefix, [StringComparison]::OrdinalIgnoreCase)
}

function Resolve-CcpApplication {
    param([string]$Executable)
    $python = (Split-Path -Leaf $Executable) -imatch '^python(?:[0-9]+(?:\.[0-9]+)*)?(?:\.exe)?$'
    $tool = Get-Command $Executable -CommandType Application -ErrorAction SilentlyContinue |
        Where-Object { -not $python -or -not (Test-CcpPythonAlias $_.Source) } |
        Select-Object -First 1
    if (-not $tool) {
        $message = if ($python) {
            'Install Python 3.10 or newer and add its real interpreter to PATH; Microsoft Store app-execution aliases are not supported.'
        } else { "Required executable '$Executable' was not found on PATH." }
        $failure = [InvalidOperationException]::new($message)
        $failure.Data['CcpPrerequisite'] = $message
        throw $failure
    }
    return $tool.Source
}

function Resolve-CcpPython {
    $python = Resolve-CcpApplication 'python'
    try { Invoke-CcpNative $python @('-I', '-c', 'import sys; sys.exit(sys.version_info < (3, 10))') }
    catch {
        $message = 'Install Python 3.10 or newer with venv support and add its real interpreter to PATH.'
        $failure = [InvalidOperationException]::new($message)
        $failure.Data['CcpPrerequisite'] = $message
        throw $failure
    }
    return $python
}

function Invoke-CcpNative {
    param([string]$Executable, [string[]]$ArgumentList, [switch]$Capture)
    # Resolve first so a missing command cannot reuse a previous exit code.
    $tool = Resolve-CcpApplication $Executable
    # Windows PowerShell can turn native stderr into terminating errors even
    # on success. Suppress tool output (which may contain private details) and
    # use the exit code for success, with a function-local error preference.
    $ErrorActionPreference = 'Continue'
    # Disable PowerShell 7's native-error conversion locally; the explicit
    # exit-code check below always throws on failure, whatever the caller chose.
    $PSNativeCommandUseErrorActionPreference = $false
    $encoding = $null
    try {
        if ($Capture) {
            $encoding = [Console]::OutputEncoding
            [Console]::OutputEncoding = [Text.UTF8Encoding]::new($false)
        }
        $output = @(& $tool @ArgumentList 2>$null)
        $exitCode = $LASTEXITCODE
        if ($exitCode -ne 0) { throw 'A required external command failed.' }
    } finally { if ($null -ne $encoding) { [Console]::OutputEncoding = $encoding } }
    if ($Capture) { return $output -join [Environment]::NewLine }
}

function Confirm-CcpPath {
    param([string]$Path, [switch]$AllowMissing)
    $root = [IO.Path]::GetFullPath($env:USERPROFILE).TrimEnd([IO.Path]::DirectorySeparatorChar, [IO.Path]::AltDirectorySeparatorChar)
    $full = [IO.Path]::GetFullPath($Path)
    $prefix = $root + [IO.Path]::DirectorySeparatorChar
    if ($full -ne $root -and -not $full.StartsWith($prefix, [StringComparison]::OrdinalIgnoreCase)) {
        throw 'Installer paths must stay under the current user profile.'
    }
    $current = $root
    $components = @('') + @($full.Substring($root.Length).Split([char[]]@('/', '\'), [StringSplitOptions]::RemoveEmptyEntries))
    foreach ($component in $components) {
        if ($component) { $current = Join-Path $current $component }
        try { $item = Get-Item -LiteralPath $current -Force -ErrorAction Stop }
        catch [Management.Automation.ItemNotFoundException] {
            if ($AllowMissing) { return }
            throw
        }
        if ($item.Attributes -band [IO.FileAttributes]::ReparsePoint) {
            throw 'Installer paths cannot contain reparse points.'
        }
    }
}

function Get-CcpUserSid {
    $identity = [Security.Principal.WindowsIdentity]::GetCurrent()
    try { return $identity.User } finally { $identity.Dispose() }
}

function Confirm-CcpPrivateStage {
    param([string]$Path)
    Confirm-CcpPath $Path
    if (-not (Test-Path -LiteralPath $Path -PathType Container)) { throw 'Private staging directory is missing.' }
    if ([Environment]::OSVersion.Platform -ne [PlatformID]::Win32NT) {
        # The installer itself is Windows-only; allow isolated host fixtures to
        # exercise the same path checks with an owner-only Unix staging directory.
        if ([IO.File]::GetUnixFileMode($Path) -ne [IO.UnixFileMode]448) { throw 'Staging directory is not private.' }
        return
    }
    $sid = Get-CcpUserSid
    $acl = Get-Acl -LiteralPath $Path
    $rules = @($acl.GetAccessRules($true, $true, [Security.Principal.SecurityIdentifier]))
    if (-not $acl.AreAccessRulesProtected -or $acl.GetOwner([Security.Principal.SecurityIdentifier]).Value -ne $sid.Value -or $rules.Count -ne 1) {
        throw 'Staging ACL must be owned by and limited to the current user.'
    }
    $rule = $rules[0]
    $inherit = [Security.AccessControl.InheritanceFlags]'ContainerInherit, ObjectInherit'
    if ($rule.IdentityReference.Value -ne $sid.Value -or $rule.IsInherited -or
        $rule.AccessControlType -ne [Security.AccessControl.AccessControlType]::Allow -or
        $rule.FileSystemRights -ne [Security.AccessControl.FileSystemRights]::FullControl -or
        $rule.InheritanceFlags -ne $inherit -or $rule.PropagationFlags -ne [Security.AccessControl.PropagationFlags]::None) {
        throw 'Staging ACL must grant only the current user full control.'
    }
}

function New-CcpPrivateStage {
    [CmdletBinding(SupportsShouldProcess)]
    param([string]$Parent)
    if (-not $PSCmdlet.ShouldProcess($Parent, 'Create private CCP staging directory')) { return }
    Confirm-CcpPath $Parent
    $path = Join-Path $Parent ".ccp-stage-$([Guid]::NewGuid().ToString('N'))"
    if ([Environment]::OSVersion.Platform -eq [PlatformID]::Win32NT) {
        $sid = Get-CcpUserSid
        $acl = [Security.AccessControl.DirectorySecurity]::new()
        $acl.SetOwner($sid)
        $acl.SetAccessRuleProtection($true, $false)
        $rule = [Security.AccessControl.FileSystemAccessRule]::new($sid,
            [Security.AccessControl.FileSystemRights]::FullControl,
            [Security.AccessControl.InheritanceFlags]'ContainerInherit, ObjectInherit',
            [Security.AccessControl.PropagationFlags]::None,
            [Security.AccessControl.AccessControlType]::Allow)
        $acl.AddAccessRule($rule)
        $directory = [IO.DirectoryInfo]::new($path)
        if ($PSVersionTable.PSEdition -eq 'Desktop') { $directory.Create($acl) }
        else {
            Add-Type -AssemblyName System.IO.FileSystem.AccessControl
            [IO.FileSystemAclExtensions]::Create($directory, $acl)
        }
    } else {
        [IO.Directory]::CreateDirectory($path, [IO.UnixFileMode]448) | Out-Null
    }
    Confirm-CcpPrivateStage $path
    return $path
}

function Remove-CcpTree {
    [CmdletBinding(SupportsShouldProcess)]
    param([string]$Path)
    if (-not $PSCmdlet.ShouldProcess($Path, 'Delete owned staging tree without following links')) { return }
    foreach ($child in [IO.Directory]::EnumerateFileSystemEntries($Path)) {
        $attributes = [IO.File]::GetAttributes($child)
        if ($attributes -band [IO.FileAttributes]::ReparsePoint) {
            if ($attributes -band [IO.FileAttributes]::Directory) { [IO.Directory]::Delete($child, $false) }
            else { [IO.File]::Delete($child) }
        } elseif ($attributes -band [IO.FileAttributes]::Directory) { Remove-CcpTree $child }
        else {
            [IO.File]::SetAttributes($child, ($attributes -band (-bnot [IO.FileAttributes]::ReadOnly)))
            [IO.File]::Delete($child)
        }
    }
    [IO.Directory]::Delete($Path, $false)
}

function Remove-CcpPrivateStage {
    [CmdletBinding(SupportsShouldProcess)]
    param([string]$Path)
    if (-not $PSCmdlet.ShouldProcess($Path, 'Remove private CCP staging directory')) { return }
    Confirm-CcpPrivateStage $Path
    Remove-CcpTree $Path
}

function New-CcpDirectory {
    [CmdletBinding(SupportsShouldProcess)]
    param([string]$Path)
    if (-not $PSCmdlet.ShouldProcess($Path, 'Create CCP directory')) { return }
    Confirm-CcpPath $Path -AllowMissing
    [IO.Directory]::CreateDirectory($Path) | Out-Null
    Confirm-CcpPath $Path
}

function Get-CcpReleaseResponse {
    param([string]$Uri)
    Invoke-RestMethod -Uri $Uri
}

function Save-CcpReleaseFile {
    param([string]$Uri, [string]$OutFile)
    Invoke-WebRequest -UseBasicParsing -Uri $Uri -OutFile $OutFile
}

function Get-CcpReleaseTag {
    param([string]$ReleaseChannel, [string]$RequestedVersion)
    if ($RequestedVersion) {
        if ($ReleaseChannel -ne 'nightly' -or
            $RequestedVersion -cnotmatch '^nightly-\d{4}-\d{2}-\d{2}-[0-9a-f]{12}$') {
            throw 'Version requires Channel nightly and an exact dated nightly tag.'
        }
        return $RequestedVersion
    }
    $api = "https://api.github.com/repos/$CcpRepository/releases"
    if ($ReleaseChannel -eq 'stable') {
        $release = Get-CcpReleaseResponse -Uri "$api/latest"
        if ($release.draft -or $release.prerelease -or
            $release.tag_name -cnotmatch '^v(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)$') {
            throw 'No valid stable release is available.'
        }
        return $release.tag_name
    }
    for ($page = 1; ; $page++) {
        $releases = @(Get-CcpReleaseResponse -Uri "${api}?per_page=100&page=$page")
        if ($releases.Count -eq 0) { throw 'No published nightly is available.' }
        $candidate = $releases | Where-Object {
            $_.prerelease -and -not $_.draft -and
            $_.tag_name -cmatch '^nightly-\d{4}-\d{2}-\d{2}-[0-9a-f]{12}$'
        } | Sort-Object published_at -Descending | Select-Object -First 1
        if ($candidate) { return $candidate.tag_name }
    }
}

function Get-CcpReleaseFile {
    param([string]$Tag, [string]$Stage)
    Confirm-CcpPrivateStage $Stage
    $base = "https://github.com/$CcpRepository/releases/download/$Tag"
    foreach ($name in @('ccp-release.json', 'ccp-provenance.json', $CcpClientAsset,
            'ccp-mcp.tar.gz', 'build-info.json')) {
        Save-CcpReleaseFile -Uri "$base/$name" -OutFile (Join-Path $Stage $name)
    }
}

function Confirm-CcpRelease {
    param([string]$Stage, [string]$ReleaseChannel, [string]$Tag)
    Confirm-CcpPrivateStage $Stage
    $manifestPath = Join-Path $Stage 'ccp-release.json'
    if ((Get-Item -LiteralPath $manifestPath).Length -gt 65536 -or
        (Get-Item -LiteralPath (Join-Path $Stage 'ccp-provenance.json')).Length -gt 4194304) {
        throw 'Release metadata exceeds the supported size.'
    }
    $manifest = Get-Content -Encoding UTF8 -LiteralPath $manifestPath -Raw | ConvertFrom-Json
    if ($manifest.format -ne 1 -or $manifest.repository -cne $CcpRepository -or
        $manifest.source_sha -cnotmatch '^[0-9a-f]{40}$' -or
        $manifest.package_version -cnotmatch '^[0-9]+\.[0-9]+\.[0-9]+(?:-[0-9A-Za-z.-]+)?$' -or
        $manifest.platforms -cnotcontains 'windows-x86_64') {
        throw 'Unsupported Windows release manifest.'
    }
    $ref = 'refs/heads/main'
    if ($ReleaseChannel -eq 'stable') {
        if ($Tag -cne "v$($manifest.package_version)") { throw 'Stable version mismatch.' }
        $ref = "refs/tags/$Tag"
    } elseif ($Tag -cnotmatch '^nightly-\d{4}-\d{2}-\d{2}-[0-9a-f]{12}$' -or
        -not $Tag.EndsWith('-' + $manifest.source_sha.Substring(0, 12))) {
        throw 'Nightly source mismatch.'
    }
    # Authenticate this exact manifest before trusting its artifact hashes. Match
    # the publisher policy in release_contract.py; there is no checksum fallback.
    Invoke-CcpNative 'gh' @('attestation', 'verify', $manifestPath,
        '--bundle', (Join-Path $Stage 'ccp-provenance.json'), '--hostname', 'github.com',
        '--repo', $CcpRepository, '--cert-identity',
        "https://github.com/$CcpRepository/.github/workflows/ci.yml@$ref",
        '--cert-oidc-issuer', 'https://token.actions.githubusercontent.com',
        '--source-ref', $ref, '--source-digest', $manifest.source_sha,
        '--signer-digest', $manifest.source_sha, '--deny-self-hosted-runners')
    foreach ($name in @($CcpClientAsset, 'ccp-mcp.tar.gz', 'build-info.json')) {
        $record = $manifest.artifacts.PSObject.Properties[$name]
        if (-not $record) { throw 'Required artifact is missing from the release manifest.' }
        $file = Get-Item -LiteralPath (Join-Path $Stage $name)
        $artifact = $record.Value
        if ($artifact.sha256 -cnotmatch '^[0-9a-f]{64}$' -or
            $file.Length -le 0 -or $file.Length -gt 268435456 -or
            $file.Length -ne $artifact.size -or
            (Get-FileHash -LiteralPath $file.FullName -Algorithm SHA256).Hash.ToLowerInvariant() -cne $artifact.sha256) {
            throw 'Release artifact size or SHA-256 mismatch.'
        }
    }
}

function Publish-CcpFile {
    param([string]$Source, [string]$Destination)
    Confirm-CcpPath $Destination -AllowMissing
    Confirm-CcpPath $Source
    if (Test-Path -LiteralPath $Destination -PathType Container) { throw 'Refusing to replace a directory.' }
    $stage = New-CcpPrivateStage (Split-Path -Parent $Destination)
    try {
        $payload = Join-Path $stage 'payload'
        [IO.File]::Copy($Source, $payload, $false)
        # Recheck both names and the staging ACL immediately before publication.
        Confirm-CcpPath $payload
        Confirm-CcpPath $Destination -AllowMissing
        Confirm-CcpPrivateStage $stage
        if ([IO.File]::Exists($Destination)) {
            [IO.File]::Replace($payload, $Destination, [NullString]::Value)
        } else {
            [IO.File]::Move($payload, $Destination)
        }
    } finally { Remove-CcpPrivateStage $stage }
}

function Get-CcpFileDigest {
    param([string]$Path)
    Confirm-CcpPath $Path -AllowMissing
    if (Test-Path -LiteralPath $Path -PathType Container) { throw 'Upgrade destination is a directory.' }
    if (-not (Test-Path -LiteralPath $Path)) { return $null }
    return (Get-FileHash -LiteralPath $Path -Algorithm SHA256).Hash.ToLowerInvariant()
}

function Get-CcpUpgradeTarget {
    param([string]$BinDirectory)
    return @{
        client = (Join-Path $BinDirectory 'ccp-client.exe')
        alias = (Join-Path $BinDirectory 'ccp.exe')
        install = (Join-Path $BinDirectory '.ccp-install.json')
        claude = (Join-Path $env:USERPROFILE '.claude.json')
        cursor = (Join-Path $env:USERPROFILE '.cursor\mcp.json')
        codex = (Join-Path $env:USERPROFILE '.codex\config.toml')
    }
}

function Save-CcpUpgradeState {
    param($State)
    Confirm-CcpPrivateStage $State.directory
    $temporary = Join-Path $State.directory "state-$([Guid]::NewGuid().ToString('N')).json"
    $path = Join-Path $State.directory 'state.json'
    try {
        [IO.File]::WriteAllText($temporary, ($State | ConvertTo-Json -Depth 20 -WarningAction Stop), [Text.UTF8Encoding]::new($false))
        Confirm-CcpPath $path -AllowMissing
        Confirm-CcpPrivateStage $State.directory
        if ([IO.File]::Exists($path)) { [IO.File]::Replace($temporary, $path, [NullString]::Value) }
        else { [IO.File]::Move($temporary, $path) }
    } finally { if ([IO.File]::Exists($temporary)) { [IO.File]::Delete($temporary) } }
}

function Start-CcpUpgrade {
    [CmdletBinding(SupportsShouldProcess)]
    param([string]$BinDirectory, [string]$Candidate)
    if (-not $PSCmdlet.ShouldProcess($BinDirectory, 'Stage recoverable CCP upgrade')) { return }
    $directory = New-CcpPrivateStage $BinDirectory
    $journal = Join-Path $BinDirectory '.ccp-upgrade.json'
    try {
        $files = @()
        $targets = Get-CcpUpgradeTarget $BinDirectory
        foreach ($key in @('client', 'alias', 'install', 'claude', 'cursor', 'codex')) {
            $hash = Get-CcpFileDigest $targets[$key]
            if ($hash) {
                [IO.File]::Copy($targets[$key], (Join-Path $directory $key), $false)
                if ((Get-CcpFileDigest (Join-Path $directory $key)) -ne $hash) { throw 'Upgrade input changed during backup.' }
            }
            $files += [PSCustomObject]@{ key = $key; existed = [bool]$hash; hash = $hash; new_hash = $null }
        }
        $state = [PSCustomObject]@{ format = 2; directory = $directory; candidate = $Candidate; files = $files; touched = @(); committed = $false; cleanup_ready = $false; alias_disowned = $false; alias_record_hash = $null }
        Save-CcpUpgradeState $state
        $pointer = Join-Path $directory 'journal.json'
        [IO.File]::WriteAllText($pointer, (@{format = 2; directory = $directory; cleanup_done = $false} | ConvertTo-Json), [Text.UTF8Encoding]::new($false))
        Confirm-CcpPath $journal -AllowMissing
        [IO.File]::Move($pointer, $journal)
        return $state
    } catch {
        Remove-CcpPrivateStage $directory
        throw
    }
}

function Publish-CcpUpgradeFile {
    param([string]$Source, [string]$Destination)
    if ($script:CcpUpgrade) {
        $targets = Get-CcpUpgradeTarget (Split-Path -Parent $script:CcpUpgrade.directory)
        $key = @($targets.Keys | Where-Object { $targets[$_] -eq $Destination })
        if ($key.Count -ne 1) { throw 'Unrecognized upgrade destination.' }
        $file = $script:CcpUpgrade.files | Where-Object key -EQ $key[0]
        $current = Get-CcpFileDigest $Destination
        if ($current -ne $file.hash -and ($null -eq $file.new_hash -or $current -ne $file.new_hash)) {
            if ($key[0] -eq 'alias') {
                $script:CcpUpgrade.alias_disowned = $true
                Save-CcpUpgradeState $script:CcpUpgrade
                Write-Warning 'An unrelated replacement ccp.exe was retained; CCP alias ownership is dropped.'
            }
            throw 'Upgrade destination changed outside the installer; it was not overwritten.'
        }
        if ($script:CcpUpgrade.touched -notcontains $key[0]) { $script:CcpUpgrade.touched += $key[0] }
        $file.new_hash = Get-CcpFileDigest $Source
        Save-CcpUpgradeState $script:CcpUpgrade
    }
    Publish-CcpFile $Source $Destination
}

function Save-CcpCleanupPointer {
    param([string]$BinDirectory, [string]$Directory)
    Confirm-CcpPrivateStage $Directory
    $source = Join-Path $Directory 'cleanup.json'
    $journal = Join-Path $BinDirectory '.ccp-upgrade.json'
    [IO.File]::WriteAllText($source, (@{format = 2; directory = $Directory; cleanup_done = $true} | ConvertTo-Json), [Text.UTF8Encoding]::new($false))
    Confirm-CcpPath $journal
    [IO.File]::Replace($source, $journal, [NullString]::Value)
}

function Restore-CcpUpgradeFile {
    param($State, $File, [string]$Destination)
    $current = Get-CcpFileDigest $Destination
    if ($File.key -eq 'install' -and $State.alias_record_hash -and $current -eq $State.alias_record_hash) { return }
    if ($current -ne $File.hash -and ($null -eq $File.new_hash -or $current -ne $File.new_hash)) {
        if ($File.key -eq 'alias') {
            $State.alias_disowned = $true
            Save-CcpUpgradeState $State
            Write-Warning 'An unrelated replacement ccp.exe was retained; CCP alias ownership is dropped.'
            return
        }
        Write-Warning 'A recovery destination changed outside the installer and was left untouched; inspect it before retrying.'
        throw 'A recovery destination changed outside the installer; it was left untouched.'
    }
    if ($File.existed) {
        $backup = Join-Path $State.directory $File.key
        if ((Get-CcpFileDigest $backup) -ne $File.hash) { throw 'Upgrade backup changed.' }
        if ($current -ne $File.hash) { Publish-CcpFile $backup $Destination }
    } elseif ($current) { [IO.File]::Delete($Destination) }
}

function Clear-CcpRecoveredAlias {
    param($State, [string]$Destination)
    if (-not $State.alias_disowned) { return }
    $file = $State.files | Where-Object key -EQ 'install'
    if (-not $file.existed) { return }
    $record = Get-Content -Encoding UTF8 -LiteralPath (Join-Path $State.directory 'install') -Raw | ConvertFrom-Json
    $record.alias_sha256 = $null
    $source = Join-Path $State.directory 'disowned-install.json'
    [IO.File]::WriteAllText($source, ($record | ConvertTo-Json -Depth 20), [Text.UTF8Encoding]::new($false))
    $hash = Get-CcpFileDigest $source
    $current = Get-CcpFileDigest $Destination
    if ($current -ne $file.hash -and (-not $file.new_hash -or $current -ne $file.new_hash) -and
        (-not $State.alias_record_hash -or $current -ne $State.alias_record_hash)) { throw 'Installation ownership changed outside recovery.' }
    $State.alias_record_hash = $hash
    Save-CcpUpgradeState $State
    if ($current -ne $hash) { Publish-CcpFile $source $Destination }
}

function Complete-CcpUpgradeCleanup {
    param([string]$BinDirectory, [string]$Directory)
    # This pointer survives removal of state.json, so every deletion is restartable.
    Save-CcpCleanupPointer $BinDirectory $Directory
    Remove-CcpPrivateStage $Directory
    Remove-CcpUpgradeJournal $BinDirectory
}

function Remove-CcpUpgradeJournal {
    [CmdletBinding(SupportsShouldProcess)]
    param([string]$BinDirectory)
    if (-not $PSCmdlet.ShouldProcess($BinDirectory, 'Remove completed upgrade journal')) { return }
    $path = Join-Path $BinDirectory '.ccp-upgrade.json'
    Confirm-CcpPath $path -AllowMissing
    [IO.File]::Delete($path)
}

function Restore-CcpUpgrade {
    param([string]$BinDirectory)
    $journal = Join-Path $BinDirectory '.ccp-upgrade.json'
    Confirm-CcpPath $journal -AllowMissing
    if (-not (Test-Path -LiteralPath $journal)) { return }
    if ((Get-Item -LiteralPath $journal -Force).Length -gt 4096) { throw 'Invalid upgrade journal.' }
    $pointer = Get-Content -Encoding UTF8 -LiteralPath $journal -Raw | ConvertFrom-Json
    $directory = [IO.Path]::GetFullPath($pointer.directory)
    if ($pointer.format -ne 2 -or $pointer.cleanup_done -isnot [bool] -or
        (Split-Path -Parent $directory) -ne $BinDirectory -or
        (Split-Path -Leaf $directory) -cnotmatch '^\.ccp-stage-[0-9a-f]{32}$') { throw 'Invalid upgrade journal directory.' }
    Confirm-CcpPath $directory -AllowMissing
    if ($pointer.cleanup_done) {
        if (Test-Path -LiteralPath $directory) { Remove-CcpPrivateStage $directory }
        Remove-CcpUpgradeJournal $BinDirectory
        return
    }
    Confirm-CcpPrivateStage $directory
    $statePath = Join-Path $directory 'state.json'
    Confirm-CcpPath $statePath
    if ((Get-Item -LiteralPath $statePath -Force).Length -gt 65536) { throw 'Invalid upgrade state.' }
    $state = Get-Content -Encoding UTF8 -LiteralPath $statePath -Raw | ConvertFrom-Json
    $targets = Get-CcpUpgradeTarget $BinDirectory
    $keys = @($state.files | ForEach-Object key)
    if ($state.format -ne 2 -or $state.directory -ne $directory -or
        @($state.files).Count -ne $targets.Count -or @($keys | Select-Object -Unique).Count -ne $targets.Count) { throw 'Invalid upgrade snapshots.' }
    foreach ($file in $state.files) {
        if (-not $targets.ContainsKey($file.key) -or $file.existed -isnot [bool] -or
            ($file.existed -and $file.hash -cnotmatch '^[0-9a-f]{64}$') -or
            (-not $file.existed -and $null -ne $file.hash) -or
            ($null -ne $file.new_hash -and $file.new_hash -cnotmatch '^[0-9a-f]{64}$')) { throw 'Invalid upgrade snapshot.' }
    }
    if ($state.committed -isnot [bool] -or $state.cleanup_ready -isnot [bool] -or $state.alias_disowned -isnot [bool] -or
        ($state.alias_record_hash -and $state.alias_record_hash -cnotmatch '^[0-9a-f]{64}$') -or
        @($state.touched | Where-Object { -not $targets.ContainsKey($_) }).Count) { throw 'Invalid upgrade publication state.' }
    if ($state.candidate) {
        $parent = Join-Path $env:USERPROFILE '.ccp-mcp\generations'
        if ((Split-Path -Parent $state.candidate) -ne $parent -or
            (Split-Path -Leaf $state.candidate) -cnotmatch '^\.ccp-stage-[0-9a-f]{32}$') { throw 'Invalid upgrade candidate directory.' }
        Confirm-CcpPath $state.candidate -AllowMissing
        if (Test-Path -LiteralPath $state.candidate) { Confirm-CcpPrivateStage $state.candidate }
        elseif (-not $state.cleanup_ready -or $state.committed) { throw 'Upgrade candidate disappeared before cleanup.' }
    }
    if (-not $state.cleanup_ready) {
        if (-not $state.committed) {
            $touched = @($state.touched)
            [array]::Reverse($touched)
            foreach ($key in $touched) { Restore-CcpUpgradeFile $state ($state.files | Where-Object key -EQ $key) $targets[$key] }
            Clear-CcpRecoveredAlias $state $targets.install
        }
        $state.cleanup_ready = $true
        Save-CcpUpgradeState $state
    }
    if (-not $state.committed -and $state.candidate -and (Test-Path -LiteralPath $state.candidate)) { Remove-CcpPrivateStage $state.candidate }
    Complete-CcpUpgradeCleanup $BinDirectory $directory
}

function Invoke-CcpRecovery {
    param([string]$BinDirectory)
    try { Restore-CcpUpgrade $BinDirectory }
    catch {
        $failure = [InvalidOperationException]::new('Installation is mid-recovery. Close CCP and MCP processes, then re-run the same command to repair it. Recovery must finish before another upgrade.')
        $failure.Data['CcpPrerequisite'] = $failure.Message
        throw $failure
    }
}

function Get-CcpRetentionRoot {
    $context = Get-Variable CcpRetentionDirectory -Scope Script -ErrorAction SilentlyContinue
    if ($context) { return $context.Value }
}

function Get-CcpRetention {
    param([string]$BinDirectory)
    $path = Join-Path $BinDirectory '.ccp-retention.json'
    Confirm-CcpPath $path -AllowMissing
    if (-not (Test-Path -LiteralPath $path)) { return [PSCustomObject]@{format = 1; next_id = 0; generations = @(); backups = @()} }
    if ((Get-Item -LiteralPath $path -Force).Length -gt 65536) { throw 'Invalid retention record.' }
    $record = Get-Content -Encoding UTF8 -LiteralPath $path -Raw | ConvertFrom-Json
    if ($record.format -ne 1 -or ($record.next_id -isnot [int] -and $record.next_id -isnot [long]) -or $record.next_id -lt 0) { throw 'Invalid retention inventory.' }
    $ids = @()
    foreach ($entry in @($record.generations) + @($record.backups)) {
        if (($entry.id -isnot [int] -and $entry.id -isnot [long]) -or $entry.id -le 0 -or $entry.id -gt $record.next_id) { throw 'Invalid retention sequence.' }
        $ids += $entry.id
    }
    if (@($ids | Select-Object -Unique).Count -ne $ids.Count) { throw 'Duplicate retention ownership entry.' }
    return $record
}

function Save-CcpRetention {
    param($Record, [string]$BinDirectory)
    $directory = New-CcpPrivateStage $BinDirectory
    try {
        $source = Join-Path $directory 'retention.json'
        $destination = Join-Path $BinDirectory '.ccp-retention.json'
        [IO.File]::WriteAllText($source, ($Record | ConvertTo-Json -Depth 20 -WarningAction Stop), [Text.UTF8Encoding]::new($false))
        Confirm-CcpPath $destination -AllowMissing
        if ([IO.File]::Exists($destination)) { [IO.File]::Replace($source, $destination, [NullString]::Value) }
        else { [IO.File]::Move($source, $destination) }
    } finally { Remove-CcpPrivateStage $directory }
}

function Register-CcpGeneration {
    param([string]$Directory)
    $bin = Get-CcpRetentionRoot
    if (-not $bin) { throw 'Generation creation requires an installation context.' }
    Confirm-CcpPrivateStage $Directory
    $marker = Join-Path $Directory '.ccp-generation.json'
    [IO.File]::WriteAllText($marker, (@{format = 1; token = [Guid]::NewGuid().ToString('N'); install_root = $bin} | ConvertTo-Json), [Text.UTF8Encoding]::new($false))
    $record = Get-CcpRetention $bin
    if ($record.next_id -eq [long]::MaxValue) { throw 'Retention sequence is exhausted.' }
    $record.next_id++
    $record.generations += [PSCustomObject]@{
        id = $record.next_id; directory = $Directory; marker_hash = (Get-CcpFileDigest $marker)
        creation_ticks = (Get-Item -LiteralPath $Directory -Force).CreationTimeUtc.Ticks; status = 'candidate'
    }
    Save-CcpRetention $record $bin
}

function Register-CcpBackup {
    param([string]$Path, [string]$Backup, [string]$Hash)
    $bin = Get-CcpRetentionRoot
    if (-not $bin) { return }
    $targets = Get-CcpUpgradeTarget $bin
    $key = @(@('claude', 'cursor', 'codex') | Where-Object { $targets[$_] -eq $Path })
    if ($key.Count -ne 1) { throw 'Unrecognized configuration backup.' }
    $record = Get-CcpRetention $bin
    if ($record.next_id -eq [long]::MaxValue) { throw 'Retention sequence is exhausted.' }
    $record.next_id++
    $record.backups += [PSCustomObject]@{id = $record.next_id; config = $key[0]; path = $Backup; hash = $Hash}
    Save-CcpRetention $record $bin
}

function Remove-CcpRecordedBackup {
    [CmdletBinding(SupportsShouldProcess)]
    param($Record, [string]$BinDirectory)
    if (-not $PSCmdlet.ShouldProcess($BinDirectory, 'Prune recorded configuration backups')) { return }
    $targets = Get-CcpUpgradeTarget $BinDirectory
    $present = @()
    foreach ($entry in $Record.backups) {
        if ($entry.config -notin @('claude', 'cursor', 'codex') -or $entry.hash -cnotmatch '^[0-9a-f]{64}$') { throw 'Invalid recorded backup.' }
        $config = $targets[$entry.config]
        $pattern = '^' + [regex]::Escape((Split-Path -Leaf $config)) + '\.backup\.[0-9]{8}T[0-9]{9}Z\.[0-9a-f]{32}$'
        if ((Split-Path -Parent $entry.path) -ne (Split-Path -Parent $config) -or (Split-Path -Leaf $entry.path) -cnotmatch $pattern) { throw 'Invalid backup ownership path.' }
        $current = Get-CcpFileDigest $entry.path
        if (-not $current) { continue }
        if ($current -ne $entry.hash) { Write-Warning 'A modified backup was retained and is no longer installer-owned.'; continue }
        $present += $entry
    }
    $keep = @()
    foreach ($key in @('claude', 'cursor', 'codex')) {
        $ordered = @($present | Where-Object config -EQ $key | Sort-Object id -Descending)
        $keep += @($ordered | Select-Object -First 3)
        foreach ($entry in @($ordered | Select-Object -Skip 3)) {
            Confirm-CcpPath $entry.path
            if ((Get-CcpFileDigest $entry.path) -ne $entry.hash) { throw 'Backup changed before pruning.' }
            Remove-Item -LiteralPath $entry.path -Force
        }
    }
    $Record.backups = $keep
    Save-CcpRetention $Record $BinDirectory
}

function Remove-CcpRecordedGeneration {
    [CmdletBinding(SupportsShouldProcess)]
    param($Record, [string]$BinDirectory)
    if (-not $PSCmdlet.ShouldProcess($BinDirectory, 'Prune recorded MCP generations')) { return }
    $installed = Get-CcpInstallState $BinDirectory
    $active = if ($installed) { Split-Path -Parent (Split-Path -Parent (Split-Path -Parent $installed.mcp_command)) } else { $null }
    $parent = Join-Path $env:USERPROFILE '.ccp-mcp\generations'
    if (-not $installed -and @($Record.generations | Where-Object status -EQ 'committed').Count) { throw 'Active installation ownership is unavailable; generations were retained.' }
    foreach ($entry in $Record.generations) {
        if ((Split-Path -Parent $entry.directory) -ne $parent -or
            (Split-Path -Leaf $entry.directory) -cnotmatch '^\.ccp-stage-[0-9a-f]{32}$' -or
            $entry.marker_hash -cnotmatch '^[0-9a-f]{64}$' -or $entry.status -notin @('candidate', 'committed', 'deleting')) { throw 'Invalid generation ownership record.' }
        if ($entry.directory -eq $active) { $entry.status = 'committed' }
    }
    $previous = $Record.generations | Where-Object { $_.directory -ne $active -and $_.status -eq 'committed' } | Sort-Object id -Descending | Select-Object -First 1
    $keep = @()
    foreach ($entry in $Record.generations) {
        Confirm-CcpPath $entry.directory -AllowMissing
        if (-not (Test-Path -LiteralPath $entry.directory)) { continue }
        if ($entry.directory -eq $active -or ($previous -and $entry.directory -eq $previous.directory)) { $keep += $entry; continue }
        Confirm-CcpPrivateStage $entry.directory
        $identity = (Get-Item -LiteralPath $entry.directory -Force).CreationTimeUtc.Ticks
        $marker = Join-Path $entry.directory '.ccp-generation.json'
        $markerHash = Get-CcpFileDigest $marker
        if ($identity -ne $entry.creation_ticks -or
            ($markerHash -and $markerHash -ne $entry.marker_hash) -or
            (-not $markerHash -and $entry.status -ne 'deleting')) {
            Write-Warning 'An unrecognized generation directory was retained and is no longer installer-owned.'
            continue
        }
        if ($entry.status -ne 'deleting') {
            $entry.status = 'deleting'
            Save-CcpRetention $Record $BinDirectory
        }
        Remove-CcpPrivateStage $entry.directory
    }
    $Record.generations = $keep
    Save-CcpRetention $Record $BinDirectory
}

function Invoke-CcpRetention {
    param([string]$BinDirectory)
    if (Test-Path -LiteralPath (Join-Path $BinDirectory '.ccp-upgrade.json')) { return }
    if (-not (Test-Path -LiteralPath (Join-Path $BinDirectory '.ccp-retention.json'))) { return }
    try {
        $record = Get-CcpRetention $BinDirectory
        Remove-CcpRecordedBackup $record $BinDirectory
        Remove-CcpRecordedGeneration $record $BinDirectory
    } catch {
        $failure = [InvalidOperationException]::new('Recorded cleanup is pending. Close old MCP processes and re-run the same command before another upgrade.')
        $failure.Data['CcpPrerequisite'] = $failure.Message
        throw $failure
    }
}

function Get-CcpInstallState {
    param([string]$BinDirectory)
    $path = Join-Path $BinDirectory '.ccp-install.json'
    Confirm-CcpPath $path -AllowMissing
    if (-not (Test-Path -LiteralPath $path)) { return $null }
    if ((Get-Item -LiteralPath $path -Force).Length -gt 65536) { throw 'Invalid installation ownership record.' }
    $state = Get-Content -Encoding UTF8 -LiteralPath $path -Raw | ConvertFrom-Json
    if ($state.format -ne 1 -or $state.client_sha256 -cnotmatch '^[0-9a-f]{64}$' -or
        ($null -ne $state.alias_sha256 -and $state.alias_sha256 -cnotmatch '^[0-9a-f]{64}$')) { throw 'Invalid installation ownership record.' }
    Confirm-CcpPath $state.mcp_command
    if ($state.PSObject.Properties['mcp_client']) { Confirm-CcpPath $state.mcp_client }
    Confirm-CcpWorkspaceRecord $state (Split-Path -Parent (Split-Path -Parent (Split-Path -Parent $state.mcp_command)))
    return $state
}

# True for a drive-qualified or UNC path (or a rooted path on a Unix test host).
# Rooted forms such as \dir or C:dir depend on the current drive or directory.
function Test-CcpFullPath {
    param([string]$Path)
    return [bool]($Path -match '^[A-Za-z]:[\\/]' -or $Path -match '^[\\/]{2}' -or
        ([IO.Path]::DirectorySeparatorChar -eq '/' -and $Path.StartsWith('/')))
}

# The workspace ownership fields are optional. When present they must name this
# generation's ccp-workspace-mcp and a full profile-file path, so a record cannot
# point host-config matching or refreshes anywhere else.
function Confirm-CcpWorkspaceRecord {
    param($Record, [string]$Generation)
    $command = $Record.PSObject.Properties['workspace_command']
    $config = $Record.PSObject.Properties['workspace_config']
    $commandValue = if ($command) { $command.Value } else { $null }
    $configValue = if ($config) { $config.Value } else { $null }
    if ($null -eq $commandValue -and $null -eq $configValue) { return }
    if ($commandValue -isnot [string] -or $configValue -isnot [string] -or
        $commandValue -ne (Join-Path $Generation 'venv\Scripts\ccp-workspace-mcp.exe') -or
        -not (Test-CcpFullPath $configValue)) { throw 'Invalid installation ownership record.' }
}

# The installer-owned ccp-workspace entry, or $null when the record has none.
function Get-CcpWorkspaceOwnership {
    param($Record)
    if (-not $Record -or -not $Record.PSObject.Properties['workspace_command'] -or -not $Record.workspace_command) { return $null }
    return [PSCustomObject]@{ command = [string]$Record.workspace_command; config = [string]$Record.workspace_config }
}

# The profile file the workspace bridge reads, or $null when the client home is
# not a full path. The installer never creates or edits this file.
function Get-CcpWorkspaceConfigPath {
    $clientHome = Get-CcpClientHome
    if (-not (Test-CcpFullPath $clientHome)) { return $null }
    return (Join-Path $clientHome 'workspace-mcp.json')
}

# True when only the current user, SYSTEM and Administrators may access the
# file. Deny rules only narrow access, so they are ignored.
function Test-CcpPrivateFile {
    param([string]$Path)
    if ([Environment]::OSVersion.Platform -ne [PlatformID]::Win32NT) {
        # Isolated Unix test hosts: owner-only mode, as the bridge requires there.
        return ([int][IO.File]::GetUnixFileMode($Path) -band 63) -eq 0
    }
    $allowed = @((Get-CcpUserSid).Value, 'S-1-5-18', 'S-1-5-32-544')
    $acl = Get-Acl -LiteralPath $Path
    if ($allowed -notcontains $acl.GetOwner([Security.Principal.SecurityIdentifier]).Value) { return $false }
    foreach ($rule in $acl.GetAccessRules($true, $true, [Security.Principal.SecurityIdentifier])) {
        if ($rule.AccessControlType -eq [Security.AccessControl.AccessControlType]::Allow -and
            $allowed -notcontains $rule.IdentityReference.Value) { return $false }
    }
    return $true
}

# Check the existing profile file without reading or changing it, or explain how
# to create it. An empty profile list is invalid, so nothing is created here.
function Write-CcpWorkspaceConfigNotice {
    param([string]$Path)
    $item = Get-Item -LiteralPath $Path -Force -ErrorAction SilentlyContinue
    if (-not $item) {
        Write-Information -InformationAction Continue @"
The workspace bridge reads $Path, which does not exist yet.
After ccp enroll prints 'Profile: <path>', create it with only the profiles this
host may use (double every backslash), and limit its ACL to your user:
  {
    "format": 1,
    "profiles": {
      "office": "C:\\path\\printed\\by\\ccp-enroll"
    }
  }
Until it lists a profile, MCP hosts report that ccp-workspace failed to start.
"@
        return
    }
    if (($item.Attributes -band [IO.FileAttributes]::ReparsePoint) -or $item.PSIsContainer) {
        Write-Warning "$Path is not a regular file (it is a directory, junction or symlink). The workspace bridge refuses it; replace it with a regular file."
        return
    }
    $restricted = $false
    try { $restricted = Test-CcpPrivateFile $Path } catch { $restricted = $false }
    if (-not $restricted) {
        Write-Warning "$Path may be readable or writable by other accounts. Limit its ACL to your user; SYSTEM and Administrators may keep access."
    }
}

function Install-CcpCommand {
    param([string]$Source, [string]$BinDirectory)
    if (-not $script:CcpUpgrade) { throw 'Executable publication requires an upgrade transaction.' }
    $client = Join-Path $BinDirectory 'ccp-client.exe'
    $alias = Join-Path $BinDirectory 'ccp.exe'
    $aliasHash = Get-CcpFileDigest $alias
    $state = Get-CcpInstallState $BinDirectory
    # Existing files require a recorded ownership hash; names or matching releases are insufficient.
    $owned = $aliasHash -and $state -and $state.alias_sha256 -eq $aliasHash
    $existing = Get-Command ccp -ErrorAction SilentlyContinue | Select-Object -First 1
    $available = -not $aliasHash -and -not $existing
    $directory = New-CcpPrivateStage $BinDirectory
    try {
        $stagedClient = Join-Path $directory 'ccp-client.exe'
        $stagedAlias = Join-Path $directory 'ccp.exe'
        [IO.File]::Copy($Source, $stagedClient, $false)
        [IO.File]::Copy($Source, $stagedAlias, $false)
        Publish-CcpUpgradeFile $stagedClient $client
        if ($owned -or $available) {
            Publish-CcpUpgradeFile $stagedAlias $alias
            Write-Information -InformationAction Continue 'Installed ccp and ccp-client.'
        } else { Write-Warning 'An existing ccp command was retained. Use ccp-client.' }
    } finally { Remove-CcpPrivateStage $directory }
    return [bool]($owned -or $available)
}

function Invoke-CcpUpgrade {
    param([string]$Stage, [string]$BinDirectory, [string]$BootstrapPython, [bool]$WorkspaceRequested = $false)
    $previous = Get-CcpInstallState $BinDirectory
    $oldCommand = if ($previous) { $previous.mcp_command } else { Join-Path $env:USERPROFILE '.ccp-mcp\venv\Scripts\ccp-mcp-server.exe' }
    $oldClient = if ($previous -and $previous.PSObject.Properties['mcp_client']) { $previous.mcp_client } else { Join-Path $BinDirectory 'ccp-client.exe' }
    # A recorded ccp-workspace entry is refreshed into each new generation, like
    # ccp, so it never points at a pruned one. Only -WorkspaceMcp adds a new one.
    $oldWorkspace = Get-CcpWorkspaceOwnership $previous
    $workspaceConfig = $null
    if ($WorkspaceRequested) {
        $workspaceConfig = Get-CcpWorkspaceConfigPath
        if (-not $workspaceConfig) { Write-Warning 'CCP_CLIENT_HOME (or HOME) is not a full path, so ccp-workspace was not added. Set a full path and re-run with -WorkspaceMcp.' }
    }
    $addWorkspace = [bool]$workspaceConfig
    if (-not $workspaceConfig -and $oldWorkspace) { $workspaceConfig = $oldWorkspace.config }
    if ($workspaceConfig) { Write-CcpWorkspaceConfigNotice $workspaceConfig }
    $candidate = Install-CcpMcp $Stage $env:USERPROFILE $BootstrapPython ([bool]$workspaceConfig)
    $workspace = $null
    if ($workspaceConfig) {
        $workspace = [PSCustomObject]@{
            requested = $addWorkspace; command = $candidate.workspace; config = $workspaceConfig
            previous_command = $(if ($oldWorkspace) { $oldWorkspace.command } else { '' })
            previous_config = $(if ($oldWorkspace) { $oldWorkspace.config } else { '' })
        }
    }
    $state = $null
    try {
        $state = Start-CcpUpgrade $BinDirectory $candidate.directory
        $script:CcpUpgrade = $state
        $managedAlias = Install-CcpCommand (Join-Path $Stage $CcpClientAsset) $BinDirectory
        $workspaceOwned = Set-CcpMcpHost $env:USERPROFILE $candidate.command $candidate.client $oldCommand $oldClient $workspace
        $hash = Get-CcpFileDigest (Join-Path $Stage $CcpClientAsset)
        $record = @{ format = 1; client_sha256 = $hash; alias_sha256 = $(if ($managedAlias) { $hash } else { $null }); mcp_command = $candidate.command; mcp_client = $candidate.client }
        # Ownership is recorded only while at least one host entry is the installer's.
        if ($workspaceOwned) {
            $record.workspace_command = $candidate.workspace
            $record.workspace_config = $workspaceConfig
        }
        $recordPath = Join-Path $state.directory 'install.json'
        [IO.File]::WriteAllText($recordPath, ($record | ConvertTo-Json), [Text.UTF8Encoding]::new($false))
        Publish-CcpUpgradeFile $recordPath (Join-Path $BinDirectory '.ccp-install.json')
        $state.committed = $true
        Save-CcpUpgradeState $state
    } catch {
        $script:CcpUpgrade = $null
        try {
            if ($state) { Invoke-CcpRecovery $BinDirectory }
            else { Remove-CcpPrivateStage $candidate.directory }
        } catch {
            $failure = [InvalidOperationException]::new('Installation is mid-recovery. Close CCP and MCP processes, then re-run the same command to repair it. Recovery must finish before another upgrade.')
            $failure.Data['CcpPrerequisite'] = $failure.Message
            throw $failure
        }
        throw
    } finally { $script:CcpUpgrade = $null }
    try { Restore-CcpUpgrade $BinDirectory; Invoke-CcpRetention $BinDirectory }
    catch { Write-Warning 'Upgrade completed; recorded cleanup is pending. Close old MCP processes and re-run the same command before another upgrade.' }
}

function Set-CcpUserPath {
    [CmdletBinding(SupportsShouldProcess)]
    param([string]$BinDirectory)
    if (-not $PSCmdlet.ShouldProcess($BinDirectory, 'Configure CCP')) { return }
    $userPath = [Environment]::GetEnvironmentVariable('Path', 'User')
    if (($userPath -split ';') -notcontains $BinDirectory) {
        $updated = (@($userPath -split ';' | Where-Object { $_ }) + $BinDirectory) -join ';'
        [Environment]::SetEnvironmentVariable('Path', $updated, 'User')
    }
    if (($env:Path -split ';') -notcontains $BinDirectory) {
        $env:Path = "$env:Path;$BinDirectory"
    }
}

function Install-CcpMcp {
    param([string]$Stage, [string]$ProfileDirectory, [string]$BootstrapPython, [bool]$Workspace = $false)
    $parent = Join-Path $ProfileDirectory '.ccp-mcp\generations'
    New-CcpDirectory $parent
    $directory = New-CcpPrivateStage $parent
    try {
        Register-CcpGeneration $directory
        $venv = Join-Path $directory 'venv'
        Invoke-CcpNative $BootstrapPython @('-I', '-m', 'venv', $venv)
        $python = Join-Path $venv 'Scripts\python.exe'
        Confirm-CcpPath $python
        Invoke-CcpNative $python @('-I', '-m', 'pip', 'install', '--quiet', '--upgrade',
            (Join-Path $Stage 'ccp-mcp.tar.gz'))
        $version = (Get-Content -Encoding UTF8 -LiteralPath (Join-Path $Stage 'ccp-release.json') -Raw | ConvertFrom-Json).package_version
        $check = "import importlib.metadata as m, sys; import ccp_mcp_server.server; assert m.version('ccp-mcp-server') == sys.argv[1]; ep = next(e for e in m.distribution('ccp-mcp-server').entry_points if e.group == 'console_scripts' and e.name == 'ccp-mcp-server'); assert ep.value == 'ccp_mcp_server.server:main' and callable(ep.load())"
        Invoke-CcpNative $python @('-I', '-c', $check, $version)
        $command = Join-Path $venv 'Scripts\ccp-mcp-server.exe'
        Confirm-CcpPath $command
        if (-not (Test-Path -LiteralPath $command -PathType Leaf)) { throw 'MCP entry point is missing.' }
        $workspaceCommand = $null
        if ($Workspace) { $workspaceCommand = Confirm-CcpWorkspaceEntryPoint $python $venv }
        $client = Join-Path $directory 'ccp-client.exe'
        [IO.File]::Copy((Join-Path $Stage $CcpClientAsset), $client, $false)
        if ((Get-CcpFileDigest $client) -ne (Get-CcpFileDigest (Join-Path $Stage $CcpClientAsset))) { throw 'Candidate client changed.' }
        Confirm-CcpPrivateStage $directory
        return [PSCustomObject]@{directory = $directory; command = $command; client = $client; workspace = $workspaceCommand}
    } catch { Remove-CcpPrivateStage $directory; throw }
}

# Validate the candidate's workspace console script before any host points at it.
function Confirm-CcpWorkspaceEntryPoint {
    param([string]$Python, [string]$Venv)
    $message = 'The release MCP package has no working ccp-workspace-mcp entry point, so ccp-workspace cannot be registered or kept current. Nothing was changed.'
    $check = "import importlib.metadata as m; ep = next(e for e in m.distribution('ccp-mcp-server').entry_points if e.group == 'console_scripts' and e.name == 'ccp-workspace-mcp'); assert ep.value == 'ccp_mcp_server.workspace:main' and callable(ep.load())"
    try { Invoke-CcpNative $Python @('-I', '-c', $check) }
    catch { throw (Get-CcpPrerequisiteFailure $message) }
    $command = Join-Path $Venv 'Scripts\ccp-workspace-mcp.exe'
    Confirm-CcpPath $command -AllowMissing
    if (-not (Test-Path -LiteralPath $command -PathType Leaf)) { throw (Get-CcpPrerequisiteFailure $message) }
    return $command
}

function Backup-CcpConfig {
    param([string]$Path)
    Confirm-CcpPath $Path -AllowMissing
    if (-not (Test-Path -LiteralPath $Path)) { return }
    $stamp = [DateTime]::UtcNow.ToString('yyyyMMddTHHmmssfffZ')
    $backup = "$Path.backup.$stamp.$([Guid]::NewGuid().ToString('N'))"
    Confirm-CcpPath $backup -AllowMissing
    $hash = Get-CcpFileDigest $Path
    Register-CcpBackup $Path $backup $hash
    [IO.File]::Copy($Path, $backup, $false)
    if ((Get-CcpFileDigest $backup) -ne $hash) { throw 'Configuration changed during backup.' }
    $bin = Get-CcpRetentionRoot
    if ($bin) { Remove-CcpRecordedBackup (Get-CcpRetention $bin) $bin }
}

# True when Codex reports exactly the stdio entry the installer wrote: the
# command, no arguments, and only the given environment variables and values.
function Test-CcpCodexEntry {
    param($Current, [string]$Command, [Collections.IDictionary]$Environment)
    $custom = $Current.PSObject.Properties['enabled'] -and -not $Current.enabled
    foreach ($property in $Current.PSObject.Properties) {
        if ($property.Name -notin @('name', 'enabled', 'transport') -and $null -ne $property.Value) { $custom = $true }
    }
    foreach ($property in $Current.transport.PSObject.Properties) {
        if ($property.Name -notin @('type', 'command', 'args', 'env') -and $null -ne $property.Value -and @($property.Value).Count) { $custom = $true }
    }
    if ($custom -or -not $Command -or $Current.transport.type -ne 'stdio' -or
        $Current.transport.command -ne $Command -or -not $Current.transport.env -or
        @($Current.transport.args).Count -ne 0 -or @($Current.transport.env.PSObject.Properties).Count -ne $Environment.Count) { return $false }
    foreach ($name in $Environment.Keys) {
        if (-not $Current.transport.env.PSObject.Properties[$name] -or $Current.transport.env.$name -ne $Environment[$name]) { return $false }
    }
    return $true
}

# Let Codex resolve quoted keys, whitespace and inline tables. Preserve the
# array even on PowerShell versions that enumerate ConvertFrom-Json output.
function Get-CcpCodexServerMap {
    $json = Invoke-CcpNative 'codex' @('mcp', 'list', '--json') -Capture
    $result = ConvertFrom-Json -InputObject ('{"servers":' + $json + '}')
    if ($result.servers -isnot [array]) { throw 'Invalid Codex server list.' }
    $names = @{}
    foreach ($server in $result.servers) {
        if ($server.name -isnot [string] -or [string]::IsNullOrWhiteSpace($server.name) -or
            $names.ContainsKey($server.name)) { throw 'Invalid or ambiguous Codex server name.' }
        $names[$server.name] = $true
    }
    return $names
}

function Set-CcpCodexConfig {
    [CmdletBinding(SupportsShouldProcess)]
    [OutputType([bool])]
    param([string]$Path, [string]$McpCommand, [string]$Client, [string]$PreviousMcp = '', [string]$PreviousClient = '', $Workspace = $null)
    if (-not $PSCmdlet.ShouldProcess($Path, 'Configure CCP')) { return $false }
    Confirm-CcpPath $Path
    $stage = New-CcpPrivateStage (Split-Path -Parent $Path)
    $savedHome = $env:CODEX_HOME
    try {
        $stagedConfig = Join-Path $stage 'config.toml'
        [IO.File]::Copy($Path, $stagedConfig, $false)
        $env:CODEX_HOME = $stage
        $names = Get-CcpCodexServerMap
        $addNative = $true
        if ($names.ContainsKey('ccp')) {
            $current = Invoke-CcpNative 'codex' @('mcp', 'get', 'ccp', '--json') -Capture | ConvertFrom-Json
            $addNative = Test-CcpCodexEntry $current $PreviousMcp @{ CCP_CLIENT_BIN = $PreviousClient }
            if (-not $addNative) { Write-Warning 'Existing Codex CCP MCP configuration retained; check its paths.' }
        }
        $addWorkspace = $false
        if ($Workspace) {
            if ($names.ContainsKey('ccp-workspace')) {
                $current = Invoke-CcpNative 'codex' @('mcp', 'get', 'ccp-workspace', '--json') -Capture | ConvertFrom-Json
                $addWorkspace = Test-CcpCodexEntry $current $Workspace.previous_command @{
                    CCP_WORKSPACE_CONFIG = $Workspace.previous_config; CCP_CLIENT_BIN = $PreviousClient
                }
                if (-not $addWorkspace -and $Workspace.requested) { Write-Warning 'Existing Codex ccp-workspace MCP configuration retained; check its paths.' }
            } else { $addWorkspace = $Workspace.requested }
        }
        if (-not $addNative -and -not $addWorkspace) { return $false }
        if ($addNative) { Invoke-CcpNative 'codex' @('mcp', 'add', 'ccp', '--env', "CCP_CLIENT_BIN=$Client", '--', $McpCommand) }
        if ($addWorkspace) {
            Invoke-CcpNative 'codex' @('mcp', 'add', 'ccp-workspace', '--env', "CCP_WORKSPACE_CONFIG=$($Workspace.config)",
                '--env', "CCP_CLIENT_BIN=$Client", '--', $Workspace.command)
        }
        Backup-CcpConfig $Path
        Publish-CcpUpgradeFile $stagedConfig $Path
        return $addWorkspace
    } finally {
        [Environment]::SetEnvironmentVariable('CODEX_HOME', $savedHome, 'Process')
        Remove-CcpPrivateStage $stage
    }
}

function ConvertFrom-CcpConfigToken {
    param($Token)
    switch ($Token.get_Type().ToString()) {
        'Object' {
            $properties = [ordered]@{}
            foreach ($property in $Token.Properties()) { $properties.Add($property.Name, (ConvertFrom-CcpConfigToken $property.Value)) }
            return [PSCustomObject]$properties
        }
        'Array' {
            $values = [Collections.Generic.List[object]]::new()
            foreach ($child in $Token.Children()) { $values.Add((ConvertFrom-CcpConfigToken $child)) }
            return ,$values.ToArray()
        }
        default { return $Token.get_Value() }
    }
}

function ConvertFrom-CcpConfigJson {
    param([string]$Json)
    # Windows PowerShell keeps ISO strings; Core introduced timestamp coercion.
    if ($PSVersionTable.PSVersion.Major -lt 6) { return ($Json | ConvertFrom-Json) }
    if ((Get-Command ConvertFrom-Json).Parameters.ContainsKey('DateKind')) {
        return ($Json | ConvertFrom-Json -DateKind String)
    }
    # Older Core versions already bundle Json.NET, but lack -DateKind String.
    $settings = [Newtonsoft.Json.JsonSerializerSettings]::new()
    $settings.DateParseHandling = [Newtonsoft.Json.DateParseHandling]::None
    $settings.MaxDepth = 100
    $token = [Newtonsoft.Json.JsonConvert]::DeserializeObject($Json, $settings)
    return (ConvertFrom-CcpConfigToken $token)
}

# True when a JSON ccp-workspace entry is exactly the one recorded: same
# command, CCP_CLIENT_BIN and CCP_WORKSPACE_CONFIG strings.
function Test-CcpWorkspaceEntry {
    param($Entry, [string]$Command, [string]$Client, [string]$Config)
    if (-not $Command -or -not $Entry -or -not $Entry.PSObject.Properties['command'] -or
        $Entry.command -isnot [string] -or $Entry.command -ne $Command -or
        -not $Entry.PSObject.Properties['env'] -or -not $Entry.env) { return $false }
    $variables = $Entry.env
    foreach ($pair in @(@('CCP_CLIENT_BIN', $Client), @('CCP_WORKSPACE_CONFIG', $Config))) {
        $property = $variables.PSObject.Properties[$pair[0]]
        if (-not $property -or $property.Value -isnot [string] -or $property.Value -ne $pair[1]) { return $false }
    }
    return $true
}

# Refresh the recorded ccp-workspace entry, or add one when requested. Returns
# whether the entry is the installer's afterwards. Any other entry is kept.
function Set-CcpWorkspaceJsonEntry {
    [CmdletBinding(SupportsShouldProcess)]
    [OutputType([bool])]
    param($Servers, $Workspace, [string]$Client, [string]$PreviousClient)
    if (-not $PSCmdlet.ShouldProcess('ccp-workspace', 'Configure CCP')) { return $false }
    $property = $Servers.PSObject.Properties['ccp-workspace']
    if ($property) {
        $current = $property.Value
        if (-not (Test-CcpWorkspaceEntry $current $Workspace.previous_command $PreviousClient $Workspace.previous_config)) {
            if ($Workspace.requested) { Write-Warning 'Existing ccp-workspace MCP configuration retained; check its command, CCP_WORKSPACE_CONFIG and CCP_CLIENT_BIN.' }
            return $false
        }
        $current.command = $Workspace.command
        $current.env.CCP_CLIENT_BIN = $Client
        $current.env.CCP_WORKSPACE_CONFIG = $Workspace.config
        return $true
    }
    if (-not $Workspace.requested) { return $false }
    $Servers | Add-Member -NotePropertyName 'ccp-workspace' -NotePropertyValue ([ordered]@{
        command = $Workspace.command; env = [ordered]@{ CCP_WORKSPACE_CONFIG = $Workspace.config; CCP_CLIENT_BIN = $Client }
    })
    return $true
}

function Set-CcpJsonHost {
    [CmdletBinding(SupportsShouldProcess)]
    [OutputType([bool])]
    param([string]$Path, [string]$McpCommand, [string]$Client, [string]$PreviousMcp = '', [string]$PreviousClient = '', $Workspace = $null)
    if (-not $PSCmdlet.ShouldProcess($Path, 'Configure CCP')) { return $false }
    Confirm-CcpPath $Path -AllowMissing
    $config = [PSCustomObject]@{}
    if (Test-Path -LiteralPath $Path) {
        $config = ConvertFrom-CcpConfigJson (Get-Content -Encoding UTF8 -LiteralPath $Path -Raw)
    }
    if (-not $config.PSObject.Properties['mcpServers']) {
        $config | Add-Member -NotePropertyName mcpServers -NotePropertyValue ([PSCustomObject]@{})
    }
    $changed = $true
    if ($config.mcpServers.PSObject.Properties['ccp']) {
        $current = $config.mcpServers.ccp
        if (-not $PreviousMcp -or $current.command -ne $PreviousMcp -or -not $current.PSObject.Properties['env'] -or
            -not $current.env -or -not $current.env.PSObject.Properties['CCP_CLIENT_BIN'] -or $current.env.CCP_CLIENT_BIN -ne $PreviousClient) {
            Write-Warning 'Existing CCP MCP configuration retained; check its command and CCP_CLIENT_BIN.'
            $changed = $false
        } else {
            $current.command = $McpCommand
            $current.env.CCP_CLIENT_BIN = $Client
        }
    } else {
        $config.mcpServers | Add-Member -NotePropertyName ccp -NotePropertyValue @{
            command = $McpCommand; env = @{ CCP_CLIENT_BIN = $Client }
        }
    }
    $workspaceOwned = $false
    if ($Workspace) { $workspaceOwned = Set-CcpWorkspaceJsonEntry $config.mcpServers $Workspace $Client $PreviousClient }
    if (-not $changed -and -not $workspaceOwned) { return $false }
    $directory = Split-Path -Parent $Path
    New-CcpDirectory $directory
    $stageDirectory = New-CcpPrivateStage $directory
    $stage = Join-Path $stageDirectory 'config.json'
    try {
        $json = $config | ConvertTo-Json -Depth 100 -WarningAction Stop
        [IO.File]::WriteAllText($stage, $json, [Text.UTF8Encoding]::new($false))
        Backup-CcpConfig $Path
        Publish-CcpUpgradeFile $stage $Path
    } finally {
        Remove-CcpPrivateStage $stageDirectory
    }
    return $workspaceOwned
}

# Configure every detected host. Returns whether any host's ccp-workspace entry
# is the installer's afterwards, which decides the recorded workspace ownership.
function Set-CcpMcpHost {
    [CmdletBinding(SupportsShouldProcess)]
    [OutputType([bool])]
    param([string]$ProfileDirectory, [string]$McpCommand, [string]$Client, [string]$PreviousMcp = '', [string]$PreviousClient = '', $Workspace = $null)
    if (-not $PSCmdlet.ShouldProcess($ProfileDirectory, 'Configure CCP')) { return $false }
    $workspaceOwned = $false
    $hosts = @{
        Claude = (Join-Path $ProfileDirectory '.claude.json')
        Cursor = (Join-Path $ProfileDirectory '.cursor\mcp.json')
    }
    foreach ($name in @('Claude', 'Cursor')) {
        $path = $hosts[$name]
        $present = Test-Path -LiteralPath $path
        if ($name -eq 'Cursor') {
            $present = $present -or (Test-Path -LiteralPath (Join-Path $ProfileDirectory '.cursor')) -or
                (Test-Path -LiteralPath "$env:APPDATA\Cursor")
        }
        if (-not $present) { Write-Warning "$name MCP not configured: no host configuration found."; continue }
        try {
            if (Set-CcpJsonHost $path $McpCommand $Client $PreviousMcp $PreviousClient $Workspace) { $workspaceOwned = $true }
            Write-Information -InformationAction Continue "$name MCP configuration checked."
        } catch {
            if ($script:CcpUpgrade) { throw 'MCP host configuration update failed.' }
            Write-Warning "$name MCP not configured: configuration could not be updated."
        }
    }
    $codexConfig = Join-Path $ProfileDirectory '.codex\config.toml'
    Confirm-CcpPath $codexConfig -AllowMissing
    if (-not (Test-Path -LiteralPath $codexConfig)) {
        Write-Warning 'Codex MCP not configured: no host configuration found.'
        return $workspaceOwned
    }
    try {
        # Let the host parse and write TOML; never interpolate Windows paths into it.
        if (Set-CcpCodexConfig $codexConfig $McpCommand $Client $PreviousMcp $PreviousClient $Workspace) { $workspaceOwned = $true }
        Write-Information -InformationAction Continue 'Codex MCP configured.'
    } catch {
        if ($script:CcpUpgrade) { throw 'Codex MCP configuration update failed.' }
        Write-Warning 'Codex MCP not configured: codex mcp add failed or is unavailable.'
    }
    return $workspaceOwned
}

function Get-CcpPrerequisiteFailure {
    param([string]$Message)
    $failure = [InvalidOperationException]::new($Message)
    $failure.Data['CcpPrerequisite'] = $Message
    return $failure
}

function Write-CcpRemoved {
    param([string]$What)
    Write-Information -InformationAction Continue "Removed $What"
    $script:CcpUninstallRemoved++
}

# Keep an item that is not provably the installer's. Its record stays too, so a
# re-run repeats this warning and ownership can still be proven once it is fixed.
function Write-CcpKept {
    param([string]$Message)
    $script:CcpUninstallKept = $true
    Write-Warning $Message
}

# Run one removal step. A failure keeps the item, warns, and marks the run
# incomplete so the exit status is not success; the other steps still run.
function Invoke-CcpUninstallStep {
    param([string]$What, [scriptblock]$Action)
    try { & $Action }
    catch {
        $script:CcpUninstallFailed = $true
        Write-Warning "$What could not be removed and was kept. Check that it is valid and not in use (close CCP and MCP processes), then re-run the same command."
    }
}

function Confirm-CcpUninstallDirectory {
    param([string]$Path)
    if ([string]::IsNullOrWhiteSpace($Path)) {
        throw (Get-CcpPrerequisiteFailure '-InstallDir must not be empty.')
    }
    $separators = [char[]]@('\', '/')
    $full = [IO.Path]::GetFullPath($Path).TrimEnd($separators)
    $root = [IO.Path]::GetPathRoot([IO.Path]::GetFullPath($Path)).TrimEnd($separators)
    $profileRoot = [IO.Path]::GetFullPath($env:USERPROFILE).TrimEnd($separators)
    if (-not $full -or $full -eq $root -or $full -eq $profileRoot) {
        throw (Get-CcpPrerequisiteFailure '-InstallDir must be a directory below your user profile, not a drive root or the profile itself.')
    }
}

function Read-CcpInstallRecord {
    param([string]$BinDirectory)
    $path = Join-Path $BinDirectory '.ccp-install.json'
    Confirm-CcpPath $path -AllowMissing
    if (-not (Test-Path -LiteralPath $path)) { return $null }
    if ((Get-Item -LiteralPath $path -Force).Length -gt 65536) { throw 'Invalid installation ownership record.' }
    $record = Get-Content -Encoding UTF8 -LiteralPath $path -Raw | ConvertFrom-Json
    if ($record.format -ne 1 -or $record.client_sha256 -cnotmatch '^[0-9a-f]{64}$' -or
        ($null -ne $record.alias_sha256 -and $record.alias_sha256 -cnotmatch '^[0-9a-f]{64}$')) { throw 'Invalid installation ownership record.' }
    # The MCP fields must be present strings that match the layout the installer
    # creates, so a record cannot point removal or host-config matching elsewhere.
    foreach ($name in @('mcp_command', 'mcp_client')) {
        if (-not $record.PSObject.Properties[$name] -or $record.$name -isnot [string] -or -not $record.$name) {
            throw 'Invalid installation ownership record.'
        }
    }
    $generation = Split-Path -Parent (Split-Path -Parent (Split-Path -Parent $record.mcp_command))
    if ((Split-Path -Parent $generation) -ne (Join-Path $env:USERPROFILE '.ccp-mcp\generations') -or
        (Split-Path -Leaf $generation) -cnotmatch '^\.ccp-stage-[0-9a-f]{32}$' -or
        $record.mcp_command -ne (Join-Path $generation 'venv\Scripts\ccp-mcp-server.exe') -or
        $record.mcp_client -ne (Join-Path $generation 'ccp-client.exe')) { throw 'Invalid installation ownership record.' }
    Confirm-CcpWorkspaceRecord $record $generation
    return $record
}

# A file is removed only when its SHA-256 equals the hash the installer recorded.
function Remove-CcpOwnedExecutable {
    [CmdletBinding(SupportsShouldProcess)]
    param([string]$Path, [string]$ExpectedHash)
    if (-not $PSCmdlet.ShouldProcess($Path, 'Remove installer-owned executable')) { return }
    Confirm-CcpPath $Path -AllowMissing
    if (-not (Test-Path -LiteralPath $Path)) { return }
    if (Test-Path -LiteralPath $Path -PathType Container) {
        Write-CcpKept "$Path is a directory and was kept."
        return
    }
    if (-not $ExpectedHash) {
        Write-CcpKept "$Path was kept: the installation record does not claim it."
        return
    }
    if ((Get-CcpFileDigest $Path) -ne $ExpectedHash) {
        Write-CcpKept "$Path differs from the file CCP installed and was kept."
        return
    }
    [IO.File]::Delete($Path)
    Write-CcpRemoved $Path
}

# True when a JSON ccp entry is the one this installer wrote: same command and
# CCP_CLIENT_BIN as the install record.
function Test-CcpNativeEntry {
    param($Entry, [string]$McpCommand, [string]$Client)
    $owned = $McpCommand -and $Client -and $Entry -and $Entry.PSObject.Properties['command'] -and $Entry.command -eq $McpCommand
    if ($owned) {
        $owned = $Entry.PSObject.Properties['env'] -and $Entry.env -and
            $Entry.env.PSObject.Properties['CCP_CLIENT_BIN'] -and $Entry.env.CCP_CLIENT_BIN -eq $Client
    }
    return [bool]$owned
}

# Drop mcpServers.ccp, and mcpServers.ccp-workspace when the record owns one,
# from a Claude or Cursor JSON config when each is the entry this installer wrote.
function Remove-CcpJsonHost {
    [CmdletBinding(SupportsShouldProcess)]
    param([string]$Path, [string]$McpCommand, [string]$Client, [string]$WorkspaceCommand = '', [string]$WorkspaceConfig = '')
    if (-not $PSCmdlet.ShouldProcess($Path, 'Remove CCP MCP entry')) { return }
    Confirm-CcpPath $Path -AllowMissing
    if (-not (Test-Path -LiteralPath $Path)) { return }
    $config = ConvertFrom-CcpConfigJson (Get-Content -Encoding UTF8 -LiteralPath $Path -Raw)
    if (-not $config -or -not $config.PSObject.Properties['mcpServers'] -or -not $config.mcpServers) { return }
    $servers = $config.mcpServers
    $removed = @()
    if ($servers.PSObject.Properties['ccp']) {
        if (Test-CcpNativeEntry $servers.ccp $McpCommand $Client) { $removed += 'ccp' }
        else { Write-Warning "The ccp entry in $Path does not match the CCP installation record and was kept." }
    }
    # A ccp-workspace entry the record does not own is the user's and is kept quietly.
    $workspace = $servers.PSObject.Properties['ccp-workspace']
    if ($workspace -and $WorkspaceCommand) {
        if (Test-CcpWorkspaceEntry $workspace.Value $WorkspaceCommand $Client $WorkspaceConfig) { $removed += 'ccp-workspace' }
        else { Write-Warning "The ccp-workspace entry in $Path does not match the CCP installation record and was kept." }
    }
    if (-not $removed.Count) { return }
    foreach ($name in $removed) { [void]$servers.PSObject.Properties.Remove($name) }
    $stageDirectory = New-CcpPrivateStage (Split-Path -Parent $Path)
    try {
        $stage = Join-Path $stageDirectory 'config.json'
        [IO.File]::WriteAllText($stage, ($config | ConvertTo-Json -Depth 100 -WarningAction Stop), [Text.UTF8Encoding]::new($false))
        Backup-CcpConfig $Path
        Publish-CcpFile $stage $Path
    } finally { Remove-CcpPrivateStage $stageDirectory }
    $what = if ($removed.Count -eq 1) { "the $($removed[0]) entry" } else { 'the ccp and ccp-workspace entries' }
    Write-CcpRemoved "$what from $Path (a .backup copy of the original was kept beside it)"
}

# The Codex config is TOML; it is never rewritten here. A ccp-workspace table is
# mentioned only when the record says the installer added one.
function Write-CcpCodexNotice {
    param([string]$Path, $Workspace, [string]$Client)
    Confirm-CcpPath $Path -AllowMissing
    if (-not (Test-Path -LiteralPath $Path -PathType Leaf)) { return }
    $text = Get-Content -Encoding UTF8 -LiteralPath $Path -Raw
    if ($text -match '(?m)^\s*\[mcp_servers\.ccp(?:\]|\.)') {
        Write-Warning "Codex: $Path still has a CCP entry. Remove the [mcp_servers.ccp] table, and the [mcp_servers.ccp.env] table under it, by hand. This installer does not edit TOML."
    }
    if ($Workspace -and $text -match 'ccp-workspace') {
        Write-Warning "Codex: In $Path, remove [mcp_servers.ccp-workspace] and its env table by hand only if command matches $($Workspace.command), CCP_CLIENT_BIN matches $Client and CCP_WORKSPACE_CONFIG matches $($Workspace.config). Keep custom entries. Your workspace-mcp.json is kept."
    }
}

# Full paths a configured data location may mean. The client resolves a relative
# path against PowerShell's filesystem location, while .NET resolves it against
# the process directory, and the two can differ, so both are returned. Returns
# $null when the PowerShell location cannot be determined.
function Get-CcpStateCandidate {
    param([string]$Path)
    $separators = [char[]]@('\', '/')
    if (Test-CcpFullPath $Path) { return @([IO.Path]::GetFullPath($Path)) }
    $location = $null
    try { $location = (Get-Location -PSProvider FileSystem -ErrorAction Stop).ProviderPath }
    catch { $location = $null }
    if (-not $location) { return $null }
    $candidates = @()
    foreach ($base in @($location, [Environment]::CurrentDirectory)) {
        if ($Path -match '^[\\/]') { $joined = [IO.Path]::Combine([IO.Path]::GetPathRoot($base), $Path.TrimStart($separators)) }
        else { $joined = [IO.Path]::Combine($base, $Path) }
        $candidates += [IO.Path]::GetFullPath($joined)
    }
    return @($candidates | Select-Object -Unique)
}

# CCP user data: client state and any server data locations from the environment,
# as every full path each might mean. Unknown is set when one cannot be resolved.
function Get-CcpProtectedState {
    $configured = @(Get-CcpClientHome)
    foreach ($name in @('CCP_SERVER_DATA_DIR', 'CCP_SERVER_HOME')) {
        $value = [Environment]::GetEnvironmentVariable($name, 'Process')
        if ($value) { $configured += $value }
    }
    $paths = @()
    $unknown = $false
    foreach ($path in $configured) {
        $candidates = Get-CcpStateCandidate $path
        if ($null -eq $candidates) { $unknown = $true } else { $paths += $candidates }
    }
    return @{ Paths = $paths; Unknown = $unknown }
}

# Returns the first protected location that equals, lies inside, or contains the directory.
function Find-CcpStateInside {
    param([string]$Directory, [string[]]$Protected)
    $separators = [char[]]@('\', '/')
    $base = [IO.Path]::GetFullPath($Directory).TrimEnd($separators) + [IO.Path]::DirectorySeparatorChar
    foreach ($path in $Protected) {
        $full = $path.TrimEnd($separators) + [IO.Path]::DirectorySeparatorChar
        if ($full.StartsWith($base, [StringComparison]::OrdinalIgnoreCase) -or
            $base.StartsWith($full, [StringComparison]::OrdinalIgnoreCase)) { return $path }
    }
}

# True when any existing component of the path is a junction or symlink. Paths
# below the user profile are walked from the profile folder, as the installer
# does; others from their root. Works on Windows PowerShell 5.1, which cannot
# resolve link targets, by failing closed instead.
function Test-CcpLinkedPath {
    param([string]$Path)
    $separators = [char[]]@('\', '/')
    $full = [IO.Path]::GetFullPath($Path)
    $profileRoot = [IO.Path]::GetFullPath($env:USERPROFILE).TrimEnd($separators)
    $start = [IO.Path]::GetPathRoot($full)
    if ($full.StartsWith($profileRoot + [IO.Path]::DirectorySeparatorChar, [StringComparison]::OrdinalIgnoreCase)) { $start = $profileRoot }
    $current = $start
    foreach ($part in $full.Substring($start.Length).Split($separators, [StringSplitOptions]::RemoveEmptyEntries)) {
        $current = Join-Path $current $part
        $item = Get-Item -LiteralPath $current -Force -ErrorAction SilentlyContinue
        if (-not $item) { return $false }
        if ($item.Attributes -band [IO.FileAttributes]::ReparsePoint) { return $true }
    }
    return $false
}

# Returns the first protected location that passes through a link.
function Find-CcpLinkedState {
    param([string[]]$Protected)
    foreach ($path in $Protected) {
        if (Test-CcpLinkedPath $path) { return $path }
    }
}

# True when an entry has an expected name and the expected type: a real directory
# or a regular file, never a junction, symlink or other reparse point.
function Test-CcpExpectedEntry {
    param($Entry, [string[]]$Directories, [string[]]$Files)
    if ($Entry.Attributes -band [IO.FileAttributes]::ReparsePoint) { return $false }
    $isDirectory = [bool]($Entry.Attributes -band [IO.FileAttributes]::Directory)
    if ($Directories -contains $Entry.Name) { return $isDirectory }
    if ($Files -contains $Entry.Name) { return -not $isDirectory }
    return $false
}

# The first entry of a generation that the installer does not create, or ''
# when it holds only what Install-CcpMcp stages, with the expected types: the
# venv directory, the client copy and the marker file, and inside the venv only
# the standard Windows entries.
function Find-CcpUnexpectedEntry {
    param([string]$Generation)
    foreach ($entry in @(Get-ChildItem -LiteralPath $Generation -Force)) {
        if (-not (Test-CcpExpectedEntry $entry @('venv') @('ccp-client.exe', '.ccp-generation.json'))) { return $entry.FullName }
    }
    $venv = Join-Path $Generation 'venv'
    if (Test-Path -LiteralPath $venv -PathType Container) {
        foreach ($entry in @(Get-ChildItem -LiteralPath $venv -Force)) {
            if (-not (Test-CcpExpectedEntry $entry @('Include', 'Lib', 'Scripts', 'share') @('pyvenv.cfg', '.gitignore'))) { return $entry.FullName }
        }
    }
    return ''
}

# Mirror the installer's own pruning: the directory must be recorded, keep its
# recorded creation time and marker hash, and be a private stage. A missing
# marker is accepted only for a deletion the installer itself had started, and
# 'deleting' is saved before removal so an interrupted deletion can be finished.
function Remove-CcpGenerationDirectory {
    [CmdletBinding(SupportsShouldProcess)]
    param($Entry, $Retention, [string]$BinDirectory)
    $Directory = $Entry.directory
    if (-not $PSCmdlet.ShouldProcess($Directory, 'Remove installer-owned MCP generation')) { return }
    $parent = Join-Path $env:USERPROFILE '.ccp-mcp\generations'
    $full = [IO.Path]::GetFullPath($Directory)
    if ((Split-Path -Parent $full) -ne $parent -or (Split-Path -Leaf $full) -cnotmatch '^\.ccp-stage-[0-9a-f]{32}$') {
        Write-CcpKept "$Directory is not an installer MCP directory and was kept."
        return
    }
    Confirm-CcpPath $full -AllowMissing
    if (-not (Test-Path -LiteralPath $full)) { return }
    $state = Get-CcpProtectedState
    if ($state.Unknown) {
        Write-CcpKept "$Directory was kept because a CCP data location is relative and the PowerShell location could not be determined. Use full paths, then re-run."
        return
    }
    $held = Find-CcpStateInside $full $state.Paths
    if ($held) {
        Write-CcpKept "$Directory was kept because it holds, or sits inside, $held, which is CCP data. Move that data elsewhere, then re-run."
        return
    }
    $linked = Find-CcpLinkedState $state.Paths
    if ($linked) {
        Write-CcpKept "$Directory was kept because the CCP data location $linked passes through a junction or symlink, so it may be inside. Use a plain path, then re-run."
        return
    }
    Confirm-CcpPrivateStage $full
    $hash = Get-CcpFileDigest (Join-Path $full '.ccp-generation.json')
    $deleting = $Entry.status -eq 'deleting'
    if ((Get-Item -LiteralPath $full -Force).CreationTimeUtc.Ticks -ne [long]$Entry.creation_ticks -or
        ($hash -and $hash -ne $Entry.marker_hash) -or (-not $hash -and -not $deleting)) {
        Write-CcpKept "$Directory does not match the installer's record and was kept."
        return
    }
    # Remove an environment only when its contents are what the installer creates;
    # anything else is kept for manual review.
    $unexpected = Find-CcpUnexpectedEntry $full
    if ($unexpected) {
        Write-CcpKept "$Directory was kept because it holds $unexpected, which the installer does not create. Review it, and delete the generation yourself if it is only CCP's."
        return
    }
    if (-not $deleting) {
        $Entry.status = 'deleting'
        Save-CcpRetention $Retention $BinDirectory
    }
    Remove-CcpPrivateStage $full
    Write-CcpRemoved $full
}

function Remove-CcpMcpGeneration {
    [CmdletBinding(SupportsShouldProcess)]
    param([string]$BinDirectory, $Record)
    if (-not $PSCmdlet.ShouldProcess($BinDirectory, 'Remove installer-owned MCP bridge')) { return }
    $retention = $null
    try { $retention = Get-CcpRetention $BinDirectory }
    catch { Write-CcpKept 'The retention record is invalid, so no MCP directory is proven to belong to CCP; they were kept.' }
    if ($retention) {
        $recorded = @($retention.generations | ForEach-Object { [IO.Path]::GetFullPath($_.directory) })
        if ($Record) {
            $active = Split-Path -Parent (Split-Path -Parent (Split-Path -Parent $Record.mcp_command))
            if ($recorded -notcontains [IO.Path]::GetFullPath($active)) {
                Write-CcpKept "The active MCP directory $active is not in the retention record and was kept."
            }
        }
        foreach ($entry in @($retention.generations)) {
            $valid = $entry.marker_hash -cmatch '^[0-9a-f]{64}$' -and $entry.creation_ticks -is [ValueType]
            if (-not $valid) {
                Write-CcpKept "A recorded MCP directory has an invalid record and was kept: $($entry.directory)"
                continue
            }
            Invoke-CcpUninstallStep "MCP directory $($entry.directory)" {
                Remove-CcpGenerationDirectory $entry $retention $BinDirectory
            }
        }
        foreach ($entry in @($retention.backups)) {
            if ($entry.path -and (Test-Path -LiteralPath $entry.path)) {
                Write-Information -InformationAction Continue "Kept configuration backup $($entry.path); delete it yourself when you no longer need it."
            }
        }
    }
    $mcpHome = Join-Path $env:USERPROFILE '.ccp-mcp'
    foreach ($directory in @((Join-Path $mcpHome 'generations'), $mcpHome)) {
        Confirm-CcpPath $directory -AllowMissing
        if ((Test-Path -LiteralPath $directory -PathType Container) -and @(Get-ChildItem -LiteralPath $directory -Force).Count -eq 0) {
            [IO.Directory]::Delete($directory, $false)
        }
    }
    if (Test-Path -LiteralPath $mcpHome) {
        Write-CcpKept "$mcpHome still has files that CCP did not record and was kept."
    }
}

function Get-CcpClientHome {
    if ($env:CCP_CLIENT_HOME) { return $env:CCP_CLIENT_HOME }
    $userHome = if ($env:HOME) { $env:HOME } else { $env:USERPROFILE }
    return (Join-Path $userHome '.ccp-client')
}

function Write-CcpDataNotice {
    $clientHome = Get-CcpClientHome
    $quoted = $clientHome.Replace("'", "''")
    Write-Information -InformationAction Continue @"

Not removed. Your enrollments, certificates, keys and workspaces stay in:
  $clientHome
To delete them yourself:
  Remove-Item -LiteralPath '$quoted' -Recurse -Force
"@
}

# Without a valid ownership record nothing is proven to belong to CCP, so
# nothing is touched. Say what to do by hand if CCP files are still there.
function Write-CcpUnrecordedNotice {
    param([string]$BinDirectory, [bool]$Invalid)
    $mcpHome = Join-Path $env:USERPROFILE '.ccp-mcp'
    $present = @((Join-Path $BinDirectory 'ccp-client.exe'), (Join-Path $BinDirectory 'ccp.exe'), $mcpHome) |
        Where-Object { Test-Path -LiteralPath $_ }
    if (-not $present -and -not $Invalid) {
        Write-Information -InformationAction Continue 'Nothing left to remove.'
        Write-CcpDataNotice
        return
    }
    Write-Warning "No valid installation record was found in $BinDirectory, so nothing was removed. If CCP is installed there, delete ccp-client.exe and ccp.exe from it, remove the directory from your user PATH, check the .ccp-stage-* directories under $mcpHome\generations and delete only the ones CCP created, and remove the ccp entries from .claude.json, .cursor\mcp.json and .codex\config.toml in your profile by hand."
    Write-CcpDataNotice
    throw (Get-CcpPrerequisiteFailure 'Nothing was removed because the installation record is missing or invalid.')
}

function Uninstall-CcpWindows {
    param([string]$BinDirectory)
    if (-not $env:USERPROFILE) { throw (Get-CcpPrerequisiteFailure 'A Windows user profile is required.') }
    Confirm-CcpUninstallDirectory $BinDirectory
    $script:CcpUninstallRemoved = 0
    $script:CcpUninstallFailed = $false
    $script:CcpUninstallKept = $false
    $bin = [IO.Path]::GetFullPath($BinDirectory)
    Confirm-CcpPath $bin -AllowMissing
    $record = $null
    $invalid = $false
    try { $record = Read-CcpInstallRecord $bin }
    catch { $invalid = $true }
    if (-not $record) {
        Write-CcpUnrecordedNotice $bin $invalid
        return
    }
    # The record above only decides whether to proceed. Hold the installer's lock
    # for the whole run and read the record again under it; the lock file itself
    # is never deleted.
    $lockPath = Join-Path $bin '.ccp-upgrade.lock'
    Confirm-CcpPath $lockPath -AllowMissing
    $lock = [IO.File]::Open($lockPath, [IO.FileMode]::OpenOrCreate, [IO.FileAccess]::ReadWrite, [IO.FileShare]::None)
    try {
        $record = $null
        $invalid = $false
        try { $record = Read-CcpInstallRecord $bin }
        catch { $invalid = $true }
        if (-not $record) {
            Write-CcpUnrecordedNotice $bin $invalid
            return
        }
        if (Test-Path -LiteralPath (Join-Path $bin '.ccp-upgrade.json')) {
            throw (Get-CcpPrerequisiteFailure 'An interrupted CCP upgrade is pending. Re-run the install command to finish recovery, then uninstall.')
        }
        $mcpCommand = [string]$record.mcp_command
        $mcpClient = [string]$record.mcp_client
        $workspace = Get-CcpWorkspaceOwnership $record
        $workspaceCommand = if ($workspace) { $workspace.command } else { '' }
        $workspaceConfig = if ($workspace) { $workspace.config } else { '' }
        Invoke-CcpUninstallStep 'The Claude MCP entry' { Remove-CcpJsonHost (Join-Path $env:USERPROFILE '.claude.json') $mcpCommand $mcpClient $workspaceCommand $workspaceConfig }
        Invoke-CcpUninstallStep 'The Cursor MCP entry' { Remove-CcpJsonHost (Join-Path $env:USERPROFILE '.cursor\mcp.json') $mcpCommand $mcpClient $workspaceCommand $workspaceConfig }
        Invoke-CcpUninstallStep 'The Codex notice' { Write-CcpCodexNotice (Join-Path $env:USERPROFILE '.codex\config.toml') $workspace $mcpClient }
        $clientHash = $record.client_sha256
        $aliasHash = if ($record.alias_sha256) { $record.alias_sha256 } else { '' }
        Invoke-CcpUninstallStep 'ccp.exe' { Remove-CcpOwnedExecutable (Join-Path $bin 'ccp.exe') $aliasHash }
        Invoke-CcpUninstallStep 'ccp-client.exe' { Remove-CcpOwnedExecutable (Join-Path $bin 'ccp-client.exe') $clientHash }
        Invoke-CcpUninstallStep 'The MCP bridge' { Remove-CcpMcpGeneration $bin $record }
        if (-not $script:CcpUninstallFailed -and -not $script:CcpUninstallKept) {
            foreach ($name in @('.ccp-retention.json', '.ccp-install.json')) {
                $path = Join-Path $bin $name
                Confirm-CcpPath $path -AllowMissing
                if (Test-Path -LiteralPath $path -PathType Leaf) { [IO.File]::Delete($path); Write-CcpRemoved $path }
            }
        }
    } finally { $lock.Dispose() }
    if ($script:CcpUninstallFailed) { throw (Get-CcpPrerequisiteFailure 'Some items could not be removed; see the warnings above and re-run the same command.') }
    Write-Information -InformationAction Continue 'CCP uninstalled.'
    # The record cannot show whether the installer created this directory or its
    # PATH entry, so both are left for you.
    Write-Warning "$bin and its user PATH entry were kept. Delete the directory if it is empty and unused, and remove it from your user PATH yourself."
    Write-CcpDataNotice
}

# Public entry point for the script's switches; the bootstrap calls it once.
function Invoke-CcpCommand {
    param([bool]$UninstallRequested, [Collections.IDictionary]$Bound, [string]$ReleaseChannel, [string]$RequestedVersion, [string]$BinDirectory)
    try {
        if ($UninstallRequested) {
            if ($Bound.Contains('Channel') -or $Bound.Contains('Version') -or $Bound.Contains('WorkspaceMcp')) {
                throw (Get-CcpPrerequisiteFailure '-Uninstall only accepts -InstallDir; it cannot be combined with -Channel, -Version or -WorkspaceMcp.')
            }
            Uninstall-CcpWindows $BinDirectory
        } else {
            $workspace = $Bound.Contains('WorkspaceMcp') -and [bool]$Bound['WorkspaceMcp']
            Install-CcpWindows $ReleaseChannel $RequestedVersion $BinDirectory $workspace
        }
    } catch {
        $prerequisite = $_.Exception.Data['CcpPrerequisite']
        if ($UninstallRequested) {
            if ($prerequisite) { throw "CCP uninstall failed: $prerequisite" }
            throw 'CCP uninstall failed. Close CCP and MCP processes and re-run the same command. Only files recorded as installed by CCP are removed.'
        }
        if ($prerequisite) { throw "CCP installation failed: $prerequisite" }
        throw 'CCP installation failed. Required tools, verified release assets, and writable user directories are needed. No unverified software was installed.'
    }
}

function Install-CcpWindows {
    param([string]$ReleaseChannel, [string]$RequestedVersion, [string]$BinDirectory, [bool]$WorkspaceRequested = $false)
    if ($env:OS -ne 'Windows_NT' -or
        ($env:PROCESSOR_ARCHITECTURE -ne 'AMD64' -and $env:PROCESSOR_ARCHITEW6432 -ne 'AMD64')) {
        throw 'This installer requires x86_64 Windows.'
    }
    if (-not $env:USERPROFILE -or -not $env:LOCALAPPDATA) { throw 'A Windows user profile is required.' }
    $bin = [IO.Path]::GetFullPath($BinDirectory)
    Confirm-CcpPath $bin -AllowMissing
    $lock = $null
    if (Test-Path -LiteralPath $bin) {
        $lockPath = Join-Path $bin '.ccp-upgrade.lock'
        Confirm-CcpPath $lockPath -AllowMissing
        $lock = [IO.File]::Open($lockPath, [IO.FileMode]::OpenOrCreate, [IO.FileAccess]::ReadWrite, [IO.FileShare]::None)
    }
    try {
        if ($lock) {
            $script:CcpRetentionDirectory = $bin
            Invoke-CcpRecovery $bin
            Invoke-CcpRetention $bin
        }
        Resolve-CcpApplication 'gh' | Out-Null
        $python = Resolve-CcpPython
        $tag = Get-CcpReleaseTag $ReleaseChannel $RequestedVersion
        $stage = New-CcpPrivateStage $env:USERPROFILE
        try {
            Write-Information -InformationAction Continue 'Downloading and verifying the release; no software is installed until verification succeeds.'
            Get-CcpReleaseFile $tag $stage
            Confirm-CcpRelease $stage $ReleaseChannel $tag
            New-CcpDirectory $bin
            if (-not $lock) {
                $lockPath = Join-Path $bin '.ccp-upgrade.lock'
                Confirm-CcpPath $lockPath -AllowMissing
                $lock = [IO.File]::Open($lockPath, [IO.FileMode]::OpenOrCreate, [IO.FileAccess]::ReadWrite, [IO.FileShare]::None)
                $script:CcpRetentionDirectory = $bin
                Invoke-CcpRecovery $bin
                Invoke-CcpRetention $bin
            }
            Set-CcpUserPath $bin
            Write-Information -InformationAction Continue 'Building and validating the matching MCP bridge before replacing any commands.'
            Invoke-CcpUpgrade $stage $bin $python $WorkspaceRequested
            Write-Information -InformationAction Continue "Installed verified Windows client and MCP bridge from $tag."
            Write-Information -InformationAction Continue 'Installation complete. Open a new terminal and restart MCP hosts. Re-run the same command to update.'
            if ($WorkspaceRequested) {
                Write-Information -InformationAction Continue 'Next: run ccp enroll with your enrollment link, then list the printed profile in workspace-mcp.json.'
            }
        } finally {
            Remove-CcpPrivateStage $stage
        }
    } finally {
        $script:CcpRetentionDirectory = $null
        if ($lock) { $lock.Dispose() }
    }
}

Invoke-CcpCommand $Uninstall.IsPresent (@{} + $PSBoundParameters) $Channel $Version $InstallDir
