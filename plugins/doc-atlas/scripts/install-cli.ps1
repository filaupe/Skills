# Explicit user-local CLI installation. Never run automatically from setup.
[CmdletBinding()]
param([string]$BinDir=(Join-Path $env:LOCALAPPDATA 'DocAtlas/bin'),[switch]$AddToPath,[switch]$NoPath)
$ErrorActionPreference='Stop'
if($AddToPath -and $NoPath){throw 'Specify only one of -AddToPath or -NoPath'}
$root=Split-Path $PSScriptRoot -Parent
$arch=[Runtime.InteropServices.RuntimeInformation]::OSArchitecture.ToString().ToLowerInvariant()
if($arch -notin @('x64','arm64')){throw 'Unsupported architecture'}
$relative="windows-$arch/docatlas.exe"
$package=Join-Path $root 'bin'
$source=Join-Path $package $relative
$line=@(Get-Content -LiteralPath (Join-Path $package 'SHA256SUMS')|Where-Object {$_ -match ('^[a-fA-F0-9]{64}\s+'+[regex]::Escape($relative)+'$')})
if($line.Count -ne 1){throw 'Packaged checksum missing or ambiguous'}
$expected=($line[0] -split '\s+')[0].ToUpperInvariant()
if(!(Test-Path -LiteralPath $source -PathType Leaf) -or (Get-FileHash -LiteralPath $source).Hash -ne $expected){throw 'Packaged binary integrity check failed'}
if(![IO.Path]::IsPathRooted($BinDir)){throw 'BinDir must be absolute'}
$dir=[IO.Path]::GetFullPath($BinDir)
if($dir -eq [IO.Path]::GetPathRoot($dir)){throw 'Refusing filesystem root'}
function AssertPlain([string]$path){
 if(Test-Path -LiteralPath $path){
  $item=Get-Item -LiteralPath $path -Force
  if($item.Attributes -band [IO.FileAttributes]::ReparsePoint){throw "Reparse point refused: $path"}
 }
}
$parent=$dir
while($parent){AssertPlain $parent;$next=Split-Path $parent -Parent;if(!$next -or $next -eq $parent){break};$parent=$next}
[IO.Directory]::CreateDirectory($dir)|Out-Null
$dest=Join-Path $dir 'docatlas.exe'
$marker=Join-Path $dir '.docatlas-managed.json'
AssertPlain $dest;AssertPlain $marker
if(Test-Path -LiteralPath $dest){
 if(!(Test-Path -LiteralPath $marker -PathType Leaf)){throw 'Refusing to replace an unmanaged docatlas.exe'}
 $owned=Get-Content -LiteralPath $marker -Raw|ConvertFrom-Json
 if($owned.owner -ne 'DocAtlas' -or $owned.sha256 -ne (Get-FileHash -LiteralPath $dest).Hash){throw 'Existing executable is not an intact managed installation'}
}
$stamp=[guid]::NewGuid().ToString('N')
$tmp=Join-Path $dir ('.docatlas-'+$stamp+'.exe')
$tmpMarker=Join-Path $dir ('.docatlas-'+$stamp+'.json')
$backup=Join-Path $dir ('.docatlas-'+$stamp+'.bak')
$markerBackup=Join-Path $dir ('.docatlas-'+$stamp+'.marker.bak')
$completed=$false
try{
 [IO.File]::Copy($source,$tmp,$false)
 if((Get-FileHash -LiteralPath $tmp).Hash -ne $expected){throw 'Copy integrity check failed'}
 $version=& $tmp --version
 $expectedVersion=(Get-Content -LiteralPath (Join-Path $root "plugin.json") -Raw | ConvertFrom-Json).version
 if($version -ne "docatlas $expectedVersion"){throw "Packaged CLI version does not match plugin manifest; build the current release first"}
 if($LASTEXITCODE -ne 0 -or $version -notmatch '^docatlas \d+\.\d+\.\d+'){throw 'Binary version check failed'}
 [IO.File]::WriteAllText($tmpMarker,(@{owner='DocAtlas';sha256=$expected;version=$version}|ConvertTo-Json -Compress),[Text.UTF8Encoding]::new($false))
 if(Test-Path -LiteralPath $dest){[IO.File]::Replace($tmp,$dest,$backup)}
 else{[IO.File]::Move($tmp,$dest)}
 try{
  if(Test-Path -LiteralPath $marker){[IO.File]::Replace($tmpMarker,$marker,$markerBackup)}
  else{[IO.File]::Move($tmpMarker,$marker)}
 }catch{
  if(Test-Path -LiteralPath $backup){[IO.File]::Replace($backup,$dest,$tmp)}
  else{Remove-Item -LiteralPath $dest -Force}
  throw
 }
 if((Get-FileHash -LiteralPath $dest).Hash -ne $expected){throw 'Installed hash mismatch'}
 $completed=$true
}finally{
 foreach($p in @($tmp,$tmpMarker,$backup,$markerBackup)){
  if(Test-Path -LiteralPath $p){
   try{Remove-Item -LiteralPath $p -Force -ErrorAction Stop}
   catch{if($completed -and $p -eq $backup){Write-Warning "Previous executable backup retained: $p"}else{throw}}
  }
 }
}
if(!$NoPath){
 $old=[Environment]::GetEnvironmentVariable('Path','User')
 $present=@($old -split ';'|Where-Object {$_ -and $_.TrimEnd('\','/') -ieq $dir.TrimEnd('\','/')})
 if(!$present.Count){
  $new=if([string]::IsNullOrEmpty($old)){$dir}else{$old.TrimEnd(';')+';'+$dir}
  [Environment]::SetEnvironmentVariable('Path',$new,'User')
 }
 if(!(@($env:Path -split ';'|Where-Object {$_ -and $_.TrimEnd('\','/') -ieq $dir.TrimEnd('\','/')})).Count){$env:Path=$dir+';'+$env:Path}
}
Write-Output "$version available at $dest"
if(!$NoPath){Write-Output 'User PATH updated if needed. Open a new terminal/Codex session.'}
else{Write-Output 'PATH unchanged. Use the absolute executable path.'}
