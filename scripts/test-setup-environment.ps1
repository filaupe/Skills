# Isolated Windows setup-environment tests; no real PATH or Codex writes.
[CmdletBinding()]
param([string]$PluginRoot=(Join-Path (Split-Path $PSScriptRoot -Parent) 'plugins/doc-atlas'),[string]$Binary)
$ErrorActionPreference='Stop'
function Assert-True($value,[string]$message) { if (!$value) { throw $message } }
function Assert-Throws([scriptblock]$action,[string]$message) {
    $failed=$false
    try { & $action | Out-Null } catch { $failed=$true }
    Assert-True $failed $message
}
$root=(Resolve-Path -LiteralPath $PluginRoot).Path
$arch=[Runtime.InteropServices.RuntimeInformation]::OSArchitecture.ToString().ToLowerInvariant()
$relative="windows-$arch/docatlas.exe"
if (!$Binary) { $Binary=Join-Path $root "bin/$relative" }
$Binary=(Resolve-Path -LiteralPath $Binary).Path
$base=Join-Path ([IO.Path]::GetTempPath()) ('docatlas-env-test-'+[guid]::NewGuid().ToString('N'))
$oldLocal=$env:LOCALAPPDATA; $oldHome=$env:CODEX_HOME; $oldPath=$env:Path; $oldState=$env:DOCATLAS_TEST_MCP_STATE
$userPath=[Environment]::GetEnvironmentVariable('Path','User')
try {
    $package=Join-Path $base 'package'
    $stub=Join-Path $base 'stub'
    $env:LOCALAPPDATA=Join-Path $base 'local'
    $env:CODEX_HOME=Join-Path $base 'codex'
    $env:DOCATLAS_TEST_MCP_STATE=Join-Path $base 'mcp.json'
    [void][IO.Directory]::CreateDirectory((Join-Path $package "bin/windows-$arch"))
    [void][IO.Directory]::CreateDirectory((Join-Path $package 'scripts'))
    [void][IO.Directory]::CreateDirectory($stub)
    $utf8=[Text.UTF8Encoding]::new($false)
    $binaryVersion=(& $Binary --version) -replace '^docatlas ',''
    [IO.File]::WriteAllText((Join-Path $package 'plugin.json'),(@{version=$binaryVersion}|ConvertTo-Json),$utf8)
    Copy-Item -LiteralPath $Binary -Destination (Join-Path $package "bin/$relative")
    [IO.File]::WriteAllText((Join-Path $package 'bin/SHA256SUMS'),"$((Get-FileHash -LiteralPath $Binary).Hash.ToLowerInvariant())  $relative"+[char]10,$utf8)
    foreach($name in @('setup-environment.ps1','install-cli.ps1')){
        Copy-Item -LiteralPath (Join-Path $root "scripts/$name") -Destination (Join-Path $package 'scripts')
    }
    $fakeCodex=@"
if (`$args[0] -ne 'mcp') { exit 2 }
if (`$args[1] -eq 'get') {
    if (Test-Path -LiteralPath `$env:DOCATLAS_TEST_MCP_STATE) { Get-Content -LiteralPath `$env:DOCATLAS_TEST_MCP_STATE -Raw; exit 0 }
    Write-Output "Error: No MCP server named 'docatlas' found."
    exit 1
}
if (`$args[1] -eq 'add' -and `$args[2] -eq 'docatlas' -and `$args[-1] -eq 'mcp') {
    @{name='docatlas';enabled=`$true;transport=@{type='stdio';command=`$args[-2];args=@('mcp');cwd=`$null;env=`$null;env_vars=@()};enabled_tools=`$null;disabled_tools=`$null;startup_timeout_sec=`$null;tool_timeout_sec=`$null;disabled_reason=`$null} | ConvertTo-Json -Depth 8 | Set-Content -LiteralPath `$env:DOCATLAS_TEST_MCP_STATE -Encoding UTF8
    exit 0
}
exit 2
"@
    [IO.File]::WriteAllText((Join-Path $stub 'codex.ps1'),$fakeCodex,$utf8)
    $actualCli=Join-Path $oldLocal 'DocAtlas/bin'
    $env:Path=$stub+';'+(($oldPath -split ';' | Where-Object { $_ -and $_.TrimEnd('\','/') -ine $actualCli.TrimEnd('\','/') }) -join ';')
    $check=Join-Path $package 'scripts/setup-environment.ps1'
    $dest=Join-Path $env:LOCALAPPDATA 'DocAtlas/bin/docatlas.exe'
    $marker=Join-Path $env:LOCALAPPDATA 'DocAtlas/bin/.docatlas-managed.json'
    function Read-Status { (& $check | ConvertFrom-Json) }
    $s=Read-Status
    Assert-True ($s.package -eq 'verified' -and $s.cli -eq 'missing' -and $s.mcp -eq 'missing') "initial state not detected: $($s|ConvertTo-Json -Compress)"
    Assert-True (($s.actions -join ',') -eq 'install_cli,add_path,register_mcp') "wrong initial plan: $($s.actions)"
    Assert-True (!(Test-Path $dest) -and !(Test-Path $env:DOCATLAS_TEST_MCP_STATE)) 'read-only preflight wrote files'
    Assert-Throws { & $check -Apply } 'apply without approved actions accepted'
    Assert-Throws { & $check -Actions install_cli } 'actions without apply accepted'
    Assert-Throws { & $check -Apply -Actions register_mcp } 'registered before installation'
    Assert-True (!(Test-Path $dest) -and !(Test-Path $env:DOCATLAS_TEST_MCP_STATE)) 'unapproved changes applied'
    $s=& $check -Apply -Actions install_cli,register_mcp | ConvertFrom-Json
    Assert-True ($s.cli -eq 'current' -and $s.mcp -eq 'current') 'approved installation and MCP failed'
    Assert-True (($s.actions -join ',') -eq 'add_path') 'partial approval should leave only PATH pending'
    Assert-True ([Environment]::GetEnvironmentVariable('Path','User') -ceq $userPath) 'unapproved PATH write'
    $project=Join-Path $base 'running-project'
    [void][IO.Directory]::CreateDirectory($project)
    $start=[Diagnostics.ProcessStartInfo]::new()
    $start.FileName=$dest
    $start.ArgumentList.Add('mcp')
    $start.WorkingDirectory=$project
    $start.UseShellExecute=$false
    $start.RedirectStandardInput=$true
    $start.RedirectStandardOutput=$true
    $start.RedirectStandardError=$true
    $start.CreateNoWindow=$true
    $start.WindowStyle=[Diagnostics.ProcessWindowStyle]::Hidden
    $holder=[Diagnostics.Process]::Start($start)
    try {
        Assert-True (!$holder.HasExited) 'test executable exited before upgrade'
        $warnings=@()
        & (Join-Path $package 'scripts/install-cli.ps1') -BinDir (Split-Path $dest -Parent) -NoPath -WarningVariable +warnings | Out-Null
        Assert-True ($warnings.Count -eq 1 -and $warnings[0].Message -match 'backup retained') 'running executable backup was not preserved'
        Assert-True (@(Get-ChildItem -LiteralPath (Split-Path $dest -Parent) -Filter '*.bak' -Force).Count -eq 1) 'locked backup is missing'
    } finally {
        $holder.StandardInput.Close()
        if (!$holder.WaitForExit(5000)) { $holder.Kill(); $holder.WaitForExit() }
        $holder.Dispose()
    }
    $before=(Get-FileHash -LiteralPath $dest).Hash
    $stamp=(Get-Item -LiteralPath $dest).LastWriteTimeUtc
    $s=Read-Status
    Assert-True ($s.cli -eq 'current' -and $s.mcp -eq 'current') 'repeat status not current'
    Assert-Throws { & $check -Apply -Actions install_cli } 'redundant installation accepted'
    Assert-True ((Get-FileHash -LiteralPath $dest).Hash -eq $before -and (Get-Item -LiteralPath $dest).LastWriteTimeUtc -eq $stamp) 'repeat changed CLI'
    $config=Get-Content -LiteralPath $env:DOCATLAS_TEST_MCP_STATE -Raw | ConvertFrom-Json
    $config.transport.command=Join-Path $env:CODEX_HOME "plugins/cache/filaupe-skills/doc-atlas/0.7.0/bin/windows-$arch/docatlas.exe"
    [IO.File]::WriteAllText($env:DOCATLAS_TEST_MCP_STATE,($config|ConvertTo-Json -Depth 8),$utf8)
    $s=Read-Status
    Assert-True ($s.mcp -eq 'legacy_default' -and $s.actions -contains 'register_mcp') ("known legacy default not recognized: " + ($s | ConvertTo-Json -Compress) + " config: " + ($config | ConvertTo-Json -Depth 8 -Compress))
    $config.enabled_tools=@('project_context')
    [IO.File]::WriteAllText($env:DOCATLAS_TEST_MCP_STATE,($config|ConvertTo-Json -Depth 8),$utf8)
    $saved=[IO.File]::ReadAllText($env:DOCATLAS_TEST_MCP_STATE)
    $s=Read-Status
    Assert-True ($s.mcp -eq 'custom_or_disabled' -and $s.actions -notcontains 'register_mcp') 'custom MCP not preserved'
    Assert-Throws { & $check -Apply -Actions register_mcp } 'custom registration replaced'
    Assert-True ([IO.File]::ReadAllText($env:DOCATLAS_TEST_MCP_STATE) -ceq $saved) 'custom config changed'
    $config.enabled_tools=$null
    [IO.File]::WriteAllText($env:DOCATLAS_TEST_MCP_STATE,($config|ConvertTo-Json -Depth 8),$utf8)
    $s=& $check -Apply -Actions register_mcp | ConvertFrom-Json
    Assert-True ($s.mcp -eq 'current') 'approved legacy migration failed'
    $owned=Get-Content -LiteralPath $marker -Raw | ConvertFrom-Json
    $owned.version='docatlas 0.1.0'
    [IO.File]::WriteAllText($marker,($owned|ConvertTo-Json),$utf8)
    $s=Read-Status
    Assert-True ($s.cli -eq 'outdated' -and $s.actions -contains 'install_cli') 'outdated CLI not detected'
    $s=& $check -Apply -Actions install_cli | ConvertFrom-Json
    Assert-True ($s.cli -eq 'current' -and $s.mcp -eq 'current') 'approved upgrade failed'
    # Client discovery is read-only; the fake clients fail if executed.
    foreach ($name in @('claude.ps1','agy.ps1')) { [IO.File]::WriteAllText((Join-Path $stub $name), "throw 'Preflight must not execute client accounts.'", $utf8) }
    $withoutRoot = & $check -Client claude | ConvertFrom-Json
    Assert-True ($withoutRoot.mcp -eq 'project_required' -and $withoutRoot.actions -notcontains 'register_mcp') 'projectless Claude registration was offered'
    Assert-Throws { & $check -Client claude -ProjectRoot '.' } 'relative project root accepted'
    $clientProject = Join-Path $base 'client project'
    [void][IO.Directory]::CreateDirectory($clientProject)
    foreach ($client in @('claude','antigravity')) {
        $configPath = Join-Path $clientProject $(if ($client -eq 'claude') { '.mcp.json' } else { '.agents/mcp_config.json' })
        [void][IO.Directory]::CreateDirectory((Split-Path $configPath -Parent))
        [IO.File]::WriteAllText($configPath, '{"mcpServers":{"other":{"command":"preserve-me"}},"custom":{"keep":true}}', $utf8)
        $configurationBefore = [IO.File]::ReadAllText($configPath)
        $s = & $check -Client $client -ProjectRoot $clientProject | ConvertFrom-Json
        Assert-True ($s.client -eq $client -and $s.client_availability -eq 'available' -and $s.mcp -eq 'missing') 'client preflight failed'
        Assert-True ([IO.File]::ReadAllText($configPath) -ceq $configurationBefore) 'read-only client preflight wrote configuration'
        $s = & $check -Client $client -ProjectRoot $clientProject -Apply -Actions register_mcp | ConvertFrom-Json
        Assert-True ($s.mcp -eq 'current') "project registration failed for $client"
        $configuration = Get-Content -LiteralPath $configPath -Raw | ConvertFrom-Json
        Assert-True ($configuration.mcpServers.other.command -ceq 'preserve-me' -and $configuration.custom.keep) 'unrelated project configuration changed'
        Assert-True (($configuration.mcpServers.docatlas.args -join '|') -ceq ('mcp|--root|'+$clientProject)) 'MCP startup root was not pinned'
        Assert-Throws { & $check -Client $client -ProjectRoot $clientProject -Apply -Actions register_mcp } 'redundant client registration accepted'
        $configuration.mcpServers.docatlas.args = @('mcp','--root',(Join-Path $base 'different'))
        [IO.File]::WriteAllText($configPath, ($configuration | ConvertTo-Json -Depth 20), $utf8)
        $saved = [IO.File]::ReadAllText($configPath)
        $s = & $check -Client $client -ProjectRoot $clientProject | ConvertFrom-Json
        Assert-True ($s.mcp -eq 'custom_or_disabled' -and $s.actions -notcontains 'register_mcp') 'custom client configuration was not protected'
        Assert-Throws { & $check -Client $client -ProjectRoot $clientProject -Apply -Actions register_mcp } 'custom project MCP replaced'
        Assert-True ([IO.File]::ReadAllText($configPath) -ceq $saved) 'custom project MCP changed'
    }
    Assert-True ([Environment]::GetEnvironmentVariable('Path','User') -ceq $userPath) 'client preflight modified User PATH'
    [IO.File]::WriteAllText((Join-Path $stub 'docatlas.cmd'),"@echo off"+[char]10+"exit /b 2",$utf8)
    $s=Read-Status
    Assert-True ($s.path -eq 'shadowed' -and $s.actions -notcontains 'add_path') 'shadowed PATH not detected'
    Remove-Item -LiteralPath (Join-Path $stub 'docatlas.cmd')
    [IO.File]::WriteAllText($marker,'{"owner":"Other","sha256":"invalid"}',$utf8)
    $s=Read-Status
    Assert-True ($s.cli -eq 'unmanaged' -and @($s.actions).Count -eq 0) 'unmanaged executable not protected'
    [IO.File]::WriteAllText((Join-Path $package 'plugin.json'),'{"version":"0.0.1"}',$utf8)
    $s=Read-Status
    Assert-True ($s.package -eq 'version_mismatch' -and @($s.actions).Count -eq 0) 'invalid package was installable'
    Assert-True ([Environment]::GetEnvironmentVariable('Path','User') -ceq $userPath) 'test modified real User PATH'
    Write-Output 'PASS: Windows environment status, explicit approval, partial approval, upgrade, legacy migration, conflict and package checks.'
} finally {
    $env:LOCALAPPDATA=$oldLocal; $env:CODEX_HOME=$oldHome; $env:Path=$oldPath; $env:DOCATLAS_TEST_MCP_STATE=$oldState
    if (Test-Path -LiteralPath $base) {
        $resolved=(Resolve-Path -LiteralPath $base).Path
        $tempRoot=[IO.Path]::GetFullPath([IO.Path]::GetTempPath()).TrimEnd('\','/')
        if (!$resolved.StartsWith($tempRoot+[IO.Path]::DirectorySeparatorChar,[StringComparison]::OrdinalIgnoreCase) -or [IO.Path]::GetFileName($resolved) -notmatch '^docatlas-env-test-[a-f0-9]{32}$') { throw 'Unsafe test cleanup path' }
        Remove-Item -LiteralPath $resolved -Recurse -Force
    }
}
