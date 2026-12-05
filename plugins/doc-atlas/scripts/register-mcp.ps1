# Explicit, user-invoked registration. The MCP uses the Codex session cwd.
$ErrorActionPreference='Stop'
$pluginRoot=Split-Path $PSScriptRoot -Parent
$arch=[System.Runtime.InteropServices.RuntimeInformation]::OSArchitecture.ToString().ToLowerInvariant()
if($arch -notin @('x64','arm64')){throw "Unsupported architecture: $arch"}
$bin=Join-Path $pluginRoot ("skills/doc-atlas/bin/windows-"+$arch+"/docatlas.exe")
if(!(Test-Path -LiteralPath $bin -PathType Leaf)){throw 'Packaged binary missing'}
$bin=(Resolve-Path -LiteralPath $bin).ProviderPath
& $bin --version
if($LASTEXITCODE -ne 0){throw 'Binary failed version check'}
codex mcp add docatlas -- $bin mcp
if($LASTEXITCODE -ne 0){throw 'Codex MCP registration failed'}
Write-Host 'DocAtlas MCP registered. Start a new Codex session in a project.'
