# Explicit, user-invoked registration and user-local CLI installation.
[CmdletBinding()]
param([switch]$SkipCliInstall,[switch]$NoPath)
$ErrorActionPreference='Stop'
$pluginRoot=Split-Path $PSScriptRoot -Parent
$arch=[System.Runtime.InteropServices.RuntimeInformation]::OSArchitecture.ToString().ToLowerInvariant()
if($arch -notin @('x64','arm64')){throw "Unsupported architecture: $arch"}
$bin=Join-Path $pluginRoot ("bin/windows-"+$arch+"/docatlas.exe")
if(!(Test-Path -LiteralPath $bin -PathType Leaf)){throw 'Packaged binary missing'}
$bin=(Resolve-Path -LiteralPath $bin).ProviderPath
if(!$SkipCliInstall){
    $install=Join-Path $PSScriptRoot 'install-cli.ps1'
    if($NoPath){ & $install -NoPath }
    else{ & $install -AddToPath }
    $bin=Join-Path $env:LOCALAPPDATA 'DocAtlas/bin/docatlas.exe'
    $bin=(Resolve-Path -LiteralPath $bin).ProviderPath
}
$version=& $bin --version
if($LASTEXITCODE -ne 0){throw 'Binary failed version check'}
$expectedVersion=(Get-Content -LiteralPath (Join-Path $pluginRoot 'plugin.json') -Raw | ConvertFrom-Json).version
if($version -ne "docatlas $expectedVersion"){throw 'Packaged binary version does not match plugin manifest'}
Write-Output $version
codex mcp add docatlas -- $bin mcp
if($LASTEXITCODE -ne 0){throw 'Codex MCP registration failed'}
Write-Host 'DocAtlas MCP registered. Start a new terminal and Codex session in a project.'
