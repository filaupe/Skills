# Read-only by default. -Apply must follow explicit user approval of each action.
[CmdletBinding()]
param(
    [switch]$Apply,
    [ValidateSet('install_cli','add_path','register_mcp')][string[]]$Actions = @(),
    [ValidateSet('codex','claude','antigravity')][string]$Client = 'codex',
    [string]$ProjectRoot
)
$ErrorActionPreference = 'Stop'
if ($Apply -ne ($Actions.Count -gt 0)) { throw 'Use -Apply with explicitly approved -Actions, or omit both for read-only status.' }
$pluginRoot = Split-Path $PSScriptRoot -Parent
$arch = [Runtime.InteropServices.RuntimeInformation]::OSArchitecture.ToString().ToLowerInvariant()
$relative = "windows-$arch/docatlas.exe"
$source = Join-Path $pluginRoot "bin/$relative"
$dir = Join-Path $env:LOCALAPPDATA 'DocAtlas/bin'
$dest = Join-Path $dir 'docatlas.exe'
$marker = Join-Path $dir '.docatlas-managed.json'
$expectedVersion = $null
$expectedHash = $null
$explicitClient = $PSBoundParameters.ContainsKey('Client') -or $PSBoundParameters.ContainsKey('ProjectRoot')
$projectRootPath = $null
$projectConfig = $null
function Same-Path([string]$a, [string]$b) {
    if (!$a -or !$b) { return $false }
    try { return [IO.Path]::GetFullPath($a).TrimEnd('\','/') -ieq [IO.Path]::GetFullPath($b).TrimEnd('\','/') }
    catch { return $false }
}
function Plain-Path([string]$path) {
    # Check ancestors as well as the final object, without following reparse points.
    while ($path) {
        try {
            $item = Get-Item -LiteralPath $path -Force -ErrorAction Stop
            if ($item.Attributes -band [IO.FileAttributes]::ReparsePoint) { return $false }
        } catch [System.Management.Automation.ItemNotFoundException] {
            # A missing destination/ancestor is fine.
        } catch { return $false }
        $parent = Split-Path $path -Parent
        if (!$parent -or $parent -eq $path) { break }
        $path = $parent
    }
    return $true
}
if ($ProjectRoot) {
    if (![IO.Path]::IsPathRooted($ProjectRoot) -or $ProjectRoot -match '^[A-Za-z]:[^\\/]' -or !(Plain-Path $ProjectRoot) -or !(Test-Path -LiteralPath $ProjectRoot -PathType Container)) {
        throw 'ProjectRoot must be an existing absolute directory without symbolic links or reparse points.'
    }
    $projectRootPath = (Resolve-Path -LiteralPath $ProjectRoot).Path
    if ($Client -ne 'codex') {
        $projectConfig = Join-Path $projectRootPath $(if ($Client -eq 'claude') { '.mcp.json' } else { '.agents/mcp_config.json' })
    }
}
function Get-ClientCommand {
    $name = if ($Client -eq 'antigravity') { 'agy' } else { $Client }
    $cmd = Get-Command $name -ErrorAction SilentlyContinue | Select-Object -First 1
    if ($cmd -and $cmd.CommandType -in @('Application','ExternalScript')) { return $cmd.Source }
    return $null
}
function Read-ProjectConfiguration {
    if (!$projectConfig -or !(Plain-Path $projectConfig)) { throw 'Unsafe project MCP configuration path.' }
    if (!(Test-Path -LiteralPath $projectConfig)) { return [pscustomobject]@{mcpServers=[pscustomobject]@{}} }
    $item = Get-Item -LiteralPath $projectConfig -Force
    if ($item.PSIsContainer -or $item.Length -gt 1MB) { throw 'Invalid project MCP configuration.' }
    $configuration = Get-Content -LiteralPath $projectConfig -Raw -Encoding UTF8 | ConvertFrom-Json
    if ($configuration -isnot [pscustomobject]) { throw 'Project MCP configuration must be a JSON object.' }
    if (!$configuration.PSObject.Properties['mcpServers']) {
        $configuration | Add-Member -NotePropertyName mcpServers -NotePropertyValue ([pscustomobject]@{})
    }
    if ($configuration.mcpServers -isnot [pscustomobject]) { throw 'mcpServers must be a JSON object.' }
    return $configuration
}
function Get-ProjectMcpState {
    if (!$projectRootPath) { return 'project_required' }
    try {
        $configuration = Read-ProjectConfiguration
        $server = $configuration.mcpServers.PSObject.Properties['docatlas']
        if (!$server) { return 'missing' }
        $m = $server.Value
        $arguments = @($m.args)
        $custom = @($m.PSObject.Properties.Name | Where-Object { $_ -notin @('command','args','type') }).Count -gt 0
        if (!$custom -and (!$m.type -or $m.type -ceq 'stdio') -and (Same-Path $m.command $dest) -and $arguments.Count -eq 3 -and $arguments[0] -ceq 'mcp' -and $arguments[1] -ceq '--root' -and (Same-Path $arguments[2] $projectRootPath)) { return 'current' }
        return 'custom_or_disabled'
    } catch { return 'unknown' }
}
function Register-ProjectMcp {
    if (!$projectRootPath -or !(Plain-Path $projectRootPath)) { throw 'Unsafe project root.' }
    $guardPath = Join-Path $projectRootPath '.docatlas-mcp-setup.lock'
    $guard = [IO.File]::Open($guardPath, [IO.FileMode]::CreateNew, [IO.FileAccess]::Write, [IO.FileShare]::None)
    $temporary = $null
    try {
        if ((Get-ProjectMcpState) -ne 'missing') { throw 'Project MCP configuration changed; preserve it.' }
        $original = if (Test-Path -LiteralPath $projectConfig) { (Get-FileHash -LiteralPath $projectConfig).Hash } else { $null }
        $configuration = Read-ProjectConfiguration
        $afterRead = if (Test-Path -LiteralPath $projectConfig) { (Get-FileHash -LiteralPath $projectConfig).Hash } else { $null }
        if ($original -cne $afterRead) { throw 'Project MCP configuration changed during reading.' }
        $configuration.mcpServers | Add-Member -NotePropertyName docatlas -NotePropertyValue ([pscustomobject]@{command=$dest;args=@('mcp','--root',$projectRootPath)})
        $parent = Split-Path $projectConfig -Parent
        if (!(Plain-Path $parent)) { throw 'Unsafe project MCP directory.' }
        [void][IO.Directory]::CreateDirectory($parent)
        if (!(Plain-Path $parent)) { throw 'Project MCP directory changed.' }
        $temporary = Join-Path $parent ('.docatlas-mcp-'+[guid]::NewGuid().ToString('N')+'.tmp')
        [IO.File]::WriteAllText($temporary, ($configuration | ConvertTo-Json -Depth 100)+[Environment]::NewLine, [Text.UTF8Encoding]::new($false))
        if (!(Plain-Path $projectConfig)) { throw 'Project MCP configuration changed.' }
        if ($original) {
            if (!(Test-Path -LiteralPath $projectConfig -PathType Leaf) -or (Get-FileHash -LiteralPath $projectConfig).Hash -cne $original) { throw 'Project MCP configuration changed.' }
            [IO.File]::Replace($temporary, $projectConfig, [NullString]::Value)
        } else {
            [IO.File]::Move($temporary, $projectConfig)
        }
    } finally {
        if ($temporary -and (Test-Path -LiteralPath $temporary)) { Remove-Item -LiteralPath $temporary -Force }
        $guard.Dispose()
        Remove-Item -LiteralPath $guardPath -Force
    }
}
function Get-PackageState {
    try {
        if ($arch -notin @('x64','arm64')) { return 'unsupported' }
        $script:expectedVersion = (Get-Content -LiteralPath (Join-Path $pluginRoot 'plugin.json') -Raw -Encoding UTF8 | ConvertFrom-Json).version
        if ($expectedVersion -notmatch '^\d+\.\d+\.\d+(?:[-+][A-Za-z0-9.-]+)?$') { return 'invalid' }
        $rows = @(Get-Content -LiteralPath (Join-Path $pluginRoot 'bin/SHA256SUMS') | Where-Object { $_ -match ('^[a-fA-F0-9]{64}\s+' + [regex]::Escape($relative) + '$') })
        if ($rows.Count -ne 1) { return 'invalid' }
        $script:expectedHash = ($rows[0] -split '\s+')[0]
        if (!(Test-Path -LiteralPath $source -PathType Leaf)) { return 'missing' }
        if (!(Plain-Path $source) -or (Get-FileHash -LiteralPath $source).Hash -ine $expectedHash) { return 'invalid' }
        $actual = & $source --version
        if ($LASTEXITCODE -ne 0 -or $actual -cne "docatlas $expectedVersion") { return 'version_mismatch' }
        return 'verified'
    } catch { return 'unavailable' }
}
function Get-CliState {
    try {
        if (!(Plain-Path $dest) -or !(Plain-Path $marker)) { return 'unmanaged' }
        if (!(Test-Path -LiteralPath $dest)) {
            if (Test-Path -LiteralPath $marker) { return 'unmanaged' }
            return 'missing'
        }
        if (!(Test-Path -LiteralPath $dest -PathType Leaf) -or !(Test-Path -LiteralPath $marker -PathType Leaf)) { return 'unmanaged' }
        $owned = Get-Content -LiteralPath $marker -Raw -Encoding UTF8 | ConvertFrom-Json
        $hash = (Get-FileHash -LiteralPath $dest).Hash
        if ($owned.owner -cne 'DocAtlas' -or $owned.sha256 -ine $hash) { return 'unmanaged' }
        if ($hash -ieq $expectedHash -and $owned.version -ceq "docatlas $expectedVersion") { return 'current' }
        return 'outdated'
    } catch { return 'unknown' }
}
function Get-PathState {
    try {
        $resolved = Get-Command docatlas -ErrorAction SilentlyContinue | Select-Object -First 1
        if ($resolved -and !(Same-Path $resolved.Source $dest)) { return 'shadowed' }
        $persisted = @([Environment]::GetEnvironmentVariable('Path','User') -split ';' | Where-Object { Same-Path ([Environment]::ExpandEnvironmentVariables($_)) $dir }).Count -gt 0
        if ($persisted -and $resolved) { return 'current' }
        if ($persisted) { return 'restart_required' }
        return 'missing'
    } catch { return 'unknown' }
}
function Get-Codex {
    $cmd = Get-Command codex -ErrorAction SilentlyContinue | Select-Object -First 1
    if ($cmd -and $cmd.CommandType -in @('Application','ExternalScript')) { return $cmd.Source }
    return $null
}
function Get-McpState {
    if ($Client -ne 'codex') { return Get-ProjectMcpState }
    $codex = Get-Codex
    if (!$codex) { return 'codex_unavailable' }
    try {
        $ErrorActionPreference = 'Continue'
        $raw = @(& $codex mcp get docatlas --json 2>&1)
        $exit = $LASTEXITCODE
        $text = ($raw | ForEach-Object { [string]$_ }) -join [char]10
        if ($exit -ne 0) {
            if ($exit -eq 1 -and $text.Trim() -ceq "Error: No MCP server named 'docatlas' found.") { return 'missing' }
            return 'unknown'
        }
        $m = $text | ConvertFrom-Json -ErrorAction Stop
        if ($m.name -cne 'docatlas' -or $m.enabled -ne $true -or $m.transport.type -cne 'stdio') { return 'custom_or_disabled' }
        $args = @($m.transport.args)
        if ((Same-Path $m.transport.command $dest) -and $args.Count -ge 1 -and $args[0] -ceq 'mcp') {
            if (!$projectRootPath -or ($args.Count -eq 3 -and $args[1] -ceq '--root' -and (Same-Path $args[2] $projectRootPath))) { return 'current' }
        }
        # Migrate only the exact old default registration, never a customized one.
        $codexHome = if ($env:CODEX_HOME) { $env:CODEX_HOME } else { Join-Path $HOME '.codex' }
        $cache = [IO.Path]::GetFullPath((Join-Path $codexHome 'plugins/cache/filaupe-skills/doc-atlas')).TrimEnd('\','/')
        $old = [IO.Path]::GetFullPath([string]$m.transport.command)
        $legacy = $old -imatch ('^' + [regex]::Escape($cache) + '[\\/][0-9]+\.[0-9]+\.[0-9]+(?:[-+][A-Za-z0-9.-]+)?[\\/]bin[\\/]windows-(?:x64|arm64)[\\/]docatlas\.exe$')
        $transportFields = @('type','command','args','env','env_vars','cwd')
        $serverFields = @('name','enabled','disabled_reason','transport','enabled_tools','disabled_tools','startup_timeout_sec','tool_timeout_sec')
        $unknownFields = @($m.PSObject.Properties.Name | Where-Object { $_ -notin $serverFields }) + @($m.transport.PSObject.Properties.Name | Where-Object { $_ -notin $transportFields })
        $custom = $unknownFields.Count -gt 0 -or $m.disabled_reason -or $m.transport.cwd -or
            @($m.transport.env.PSObject.Properties | Where-Object { $_ }).Count -gt 0 -or
            @($m.transport.env_vars | Where-Object { $_ }).Count -gt 0 -or
            $null -ne $m.enabled_tools -or $null -ne $m.disabled_tools -or
            $null -ne $m.startup_timeout_sec -or $null -ne $m.tool_timeout_sec
        if ($legacy -and !$custom -and $args.Count -eq 1 -and $args[0] -ceq 'mcp') { return 'legacy_default' }
        return 'custom_or_disabled'
    } catch { return 'unknown' }
}
function Get-Status {
    $package = Get-PackageState
    $cli = Get-CliState
    $path = Get-PathState
    $mcp = Get-McpState
    $plan = @()
    if ($package -eq 'verified' -and $cli -in @('missing','outdated','current')) {
        if ($cli -in @('missing','outdated')) { $plan += 'install_cli' }
        if ($path -eq 'missing') { $plan += 'add_path' }
        if ($mcp -in @('missing','legacy_default')) { $plan += 'register_mcp' }
    }
    $status = if ($package -ne 'verified' -or $cli -in @('unmanaged','unknown') -or $path -in @('shadowed','unknown') -or $mcp -in @('custom_or_disabled','unknown','codex_unavailable')) { 'attention' }
              elseif ($plan.Count) { 'needs_approval' }
              elseif ($path -eq 'restart_required') { 'restart_required' }
              else { 'ready' }
    $result = [ordered]@{status=$status;package=$package;version=$expectedVersion;cli=$cli;path=$path;mcp=$mcp;actions=@($plan)}
    if ($explicitClient) {
        $result.client = $Client
        $result.client_availability = if (Get-ClientCommand) { 'available' } else { 'unavailable' }
        if ($mcp -eq 'project_required' -or $result.client_availability -eq 'unavailable') { $result.status = 'attention' }
    }
    return [pscustomobject]$result
}
function Add-Path {
    $old = [Environment]::GetEnvironmentVariable('Path','User')
    if (!( @($old -split ';' | Where-Object { Same-Path ([Environment]::ExpandEnvironmentVariables($_)) $dir }).Count )) {
        $new = if ([string]::IsNullOrEmpty($old)) { $dir } else { $old.TrimEnd(';') + ';' + $dir }
        [Environment]::SetEnvironmentVariable('Path',$new,'User')
    }
    if (!( @($env:Path -split ';' | Where-Object { Same-Path $_ $dir }).Count )) { $env:Path = $dir + ';' + $env:Path }
}
$before = Get-Status
if (!$Apply) { $before | ConvertTo-Json -Compress; return }
# Recompute the plan after approval; do not apply stale or unapproved changes.
foreach ($action in $Actions) {
    if ($action -notin $before.actions) { throw "Action no longer applicable or safe: $action; recheck status." }
}
if ($before.package -ne 'verified') { throw 'Package is not verified.' }
if ($before.cli -ne 'current' -and ($Actions -contains 'add_path' -or $Actions -contains 'register_mcp') -and $Actions -notcontains 'install_cli') {
    throw 'Approve install_cli before enabling PATH or MCP for the managed executable.'
}
if ($Actions -contains 'install_cli') {
    & (Join-Path $PSScriptRoot 'install-cli.ps1') -NoPath | Out-Null
}
if ((Get-CliState) -ne 'current') { throw 'Managed CLI was not verified; no PATH/MCP changes made.' }
if ($Actions -contains 'add_path') {
    if ((Get-PathState) -ne 'missing') { throw 'PATH changed since approval; recheck.' }
    Add-Path
}
if ($Actions -contains 'register_mcp') {
    if ((Get-McpState) -notin @('missing','legacy_default')) { throw 'MCP registration changed since approval; preserve it.' }
    if ($Client -eq 'codex') {
        $codex = Get-Codex
        $arguments = @('mcp','add','docatlas','--',$dest,'mcp')
        if ($projectRootPath) { $arguments += @('--root',$projectRootPath) }
        & $codex @arguments | Out-Null
        if ($LASTEXITCODE -ne 0) { throw 'MCP registration failed; CLI remains installed.' }
    } else {
        Register-ProjectMcp
    }
}
Get-Status | ConvertTo-Json -Compress
