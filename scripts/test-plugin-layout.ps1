[CmdletBinding()]
param([string]$PluginRoot=(Join-Path (Split-Path $PSScriptRoot -Parent) 'plugins/doc-atlas'))
$ErrorActionPreference='Stop'
[Console]::OutputEncoding=[Text.UTF8Encoding]::new($false)
$root=(Resolve-Path -LiteralPath $PluginRoot).Path
$names=@('doc-atlas-audit','doc-atlas-maintain','doc-atlas-setup')
$actual=@(Get-ChildItem -LiteralPath (Join-Path $root 'skills') -Directory|Sort-Object Name|Select-Object -ExpandProperty Name)
if(($actual -join ',') -ne ($names -join ',')){throw 'Unexpected skill directories'}
foreach($name in $names){
 $dir=Join-Path $root ('skills/'+$name)
 $body=[IO.File]::ReadAllText((Join-Path $dir 'SKILL.md'))
 if($body -notmatch ('(?m)^name:\s*'+[regex]::Escape($name)+'\s*$')){throw ('Skill name mismatch: '+$name)}
 if($body -notmatch '(?m)^description:\s*\S'){throw ('Missing description: '+$name)}
 $yaml=[IO.File]::ReadAllText((Join-Path $dir 'agents/openai.yaml'))
 if(!$yaml.Contains('$'+$name)){throw ('Incorrect default prompt: '+$name)}
 foreach($m in [regex]::Matches($body,'\]\((\.\./\.\./references/[A-Za-z0-9-]+\.md)\)')){
  if(!(Test-Path -LiteralPath (Join-Path $dir $m.Groups[1].Value) -PathType Leaf)){throw ('Broken skill reference: '+$name)}
 }
 if(Test-Path -LiteralPath (Join-Path $dir 'bin')){throw 'Executables must be shared'}
}
foreach($file in @('plugin.json','.codex-plugin/plugin.json')){
 $j=Get-Content -Raw -Encoding UTF8 -LiteralPath (Join-Path $root $file)|ConvertFrom-Json
 if($j.name -ne 'doc-atlas'){throw 'Plugin name changed'}
 $ui=if($file -eq 'plugin.json'){$j.extensions.'com.openai'.interface}else{$j.interface}
 if(@($ui.defaultPrompt).Count -ne 3){throw 'Expected three default prompts'}
 foreach($name in $names){if(@($ui.defaultPrompt|Where-Object {$_.Contains('$'+$name)}).Count -ne 1){throw ('Missing or duplicated prompt: '+$name)}}
}
foreach($p in (Get-ChildItem -LiteralPath (Join-Path $root 'references') -File -Filter '*.md')){
 $body=[IO.File]::ReadAllText($p.FullName)
 foreach($m in [regex]::Matches($body,'\]\(([A-Za-z0-9-]+\.md)\)')){
  if(!(Test-Path -LiteralPath (Join-Path $p.DirectoryName $m.Groups[1].Value) -PathType Leaf)){throw ('Broken common reference in '+$p.Name)}
 }
}
$bin=Join-Path $root 'bin'
$checksums=@(Get-Content -LiteralPath (Join-Path $bin 'SHA256SUMS'))
$platforms=@('linux-arm64','linux-x64','macos-arm64','macos-x64','windows-arm64','windows-x64')
if($checksums.Count -ne 6){throw 'Expected six checksums'}
foreach($platform in $platforms){
 $exe=if($platform.StartsWith('windows-')){'docatlas.exe'}else{'docatlas'}
 $relative=$platform+'/'+$exe
 $lines=@($checksums|Where-Object {$_ -match ('^[a-fA-F0-9]{64}\s+'+[regex]::Escape($relative)+'$')})
 if($lines.Count -ne 1){throw ('Invalid checksum for '+$relative)}
 $hash=($lines[0] -split '\s+')[0]
 if((Get-FileHash -LiteralPath (Join-Path $bin $relative)).Hash -ine $hash){throw ('Binary checksum failed: '+$relative)}
}
foreach($script in (Get-ChildItem -LiteralPath (Join-Path $root 'scripts') -File)){
 $body=[IO.File]::ReadAllText($script.FullName)
 if($body -match 'skills/doc-atlas/bin'){throw ('Old binary path: '+$script.Name)}
 if($script.Extension -eq '.ps1'){
  $tokens=$null;$errors=$null
  [void][Management.Automation.Language.Parser]::ParseFile($script.FullName,[ref]$tokens,[ref]$errors)
  if($errors.Count){throw ('PowerShell parse error: '+$script.Name)}
 }
}
'PASS: three specialized skills; manifests, shared references, scripts and six executable checksums valid.'
