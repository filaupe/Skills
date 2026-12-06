# Apply an explicit, agent-prepared Markdown plan. This is not a migrator.
# Optional on Windows; no Git, Rust toolchain, network, or extra runtime needed.
[CmdletBinding(DefaultParameterSetName='Apply')]
param(
 [Parameter(Mandatory)][string]$ProjectRoot,
 [Parameter(Mandatory)][string]$JournalDir,
 [Parameter(Mandatory,ParameterSetName='Apply')][string]$StagedRoot,
 [Parameter(Mandatory,ParameterSetName='Apply')][string]$Plan,
 [Parameter(ParameterSetName='Apply')][string]$Binary,
 [Parameter(Mandatory,ParameterSetName='Recover')][switch]$Recover
)
$ErrorActionPreference='Stop'
$u=[Text.UTF8Encoding]::new($false)
function IsBelow([string]$path,[string]$base){
 $sep=[IO.Path]::DirectorySeparatorChar
 $path.Equals($base,[StringComparison]::OrdinalIgnoreCase) -or $path.StartsWith($base.TrimEnd('\','/')+$sep,[StringComparison]::OrdinalIgnoreCase)
}
function PlainPath([string]$path){
 $full=[IO.Path]::GetFullPath($path);$cur=$full
 while($cur){
  if(Test-Path -LiteralPath $cur){
   $item=Get-Item -LiteralPath $cur -Force
   if($item.Attributes -band [IO.FileAttributes]::ReparsePoint){throw 'Symlink/reparse point refused'}
  }
  $parent=Split-Path $cur -Parent
  if(!$parent -or $parent -eq $cur){break}
  $cur=$parent
 }
 return $full
}
function Root([string]$path,[bool]$mustExist){
 if(![IO.Path]::IsPathRooted($path)){throw 'Use absolute root paths'}
 $full=PlainPath $path
 if($full -eq [IO.Path]::GetPathRoot($full)){throw 'Filesystem root refused'}
 if($mustExist -and !(Test-Path -LiteralPath $full -PathType Container)){throw 'Expected existing directory'}
 return $full
}
function Rel([string]$p){
 if(!$p -or $p.Contains('\') -or $p -match '[:*?<>"|\x00-\x1f]' -or $p.StartsWith('/') -or $p.EndsWith('/')){throw 'Expected literal relative path with / separators'}
 foreach($part in $p.Split('/')){
  if(!$part -or $part.StartsWith('.') -or $part.EndsWith('.') -or $part.EndsWith(' ') -or $part -match '^(?i:node_modules|vendor|dist|build|target|coverage|venv|__pycache__|secrets|credentials|CON|PRN|AUX|NUL|COM[1-9]|LPT[1-9])(?:\.|$)'){throw 'Unsafe relative path'}
 }
 return $p
}
function ResolveFile([string]$base,[string]$rel){
 $p=PlainPath (Join-Path $base (Rel $rel))
 if(!(IsBelow $p $base) -or $p -eq $base){throw 'Path escapes authorized root'}
 if(Test-Path -LiteralPath $p -PathType Container){throw 'Expected file, not directory'}
 return $p
}
function Sha([string]$p){
 if(!(Test-Path -LiteralPath $p)){return $null}
 if(!(Test-Path -LiteralPath $p -PathType Leaf)){throw 'Expected plain file'}
 return (Get-FileHash -LiteralPath $p -Algorithm SHA256).Hash.ToLowerInvariant()
}
function Same($a,$b){return ($null -eq $a -and $null -eq $b) -or ($null -ne $a -and $null -ne $b -and [string]$a -ieq [string]$b)}
function Hex($v){return $v -is [string] -and $v -match '^[a-fA-F0-9]{64}$'}
function LoadJson([string]$path){
 $p=PlainPath $path
 if(!(Test-Path -LiteralPath $p -PathType Leaf) -or (Get-Item -LiteralPath $p).Length -gt 16MB){throw 'Missing or oversized JSON plan/journal'}
 return [IO.File]::ReadAllText($p)|ConvertFrom-Json
}
function CheckPlan($p){
 if($p.plan_schema -ne 1 -or $p.mode -notin @('migration','integration')){throw 'Unsupported plan schema or mode'}
 $scopeList=@($p.scopes);if(!$scopeList.Count -or $scopeList.Count -gt 64){throw 'Explicit documentation scopes required'}
 $scopes=@($scopeList|ForEach-Object{Rel ([string]$_)})
 $index=Rel ([string]$p.index)
 if($index -notmatch '(?i)\.(md|markdown)$' -or !(@($scopes|Where-Object {$index.StartsWith($_+'/',[StringComparison]::OrdinalIgnoreCase)})).Count){throw 'Hub must be Markdown inside a scope'}
 $seen=[Collections.Generic.HashSet[string]]::new([StringComparer]::OrdinalIgnoreCase)
 $files=@($p.files)
 if($files.Count -gt 10000){throw 'Plan exceeds file limit'}
 foreach($f in $files){
  $rel=Rel ([string]$f.path)
  if(!$seen.Add($rel)){throw 'Duplicate plan path'}
  $rootFile=$rel -in @('AGENTS.md','README.md')
  if(!$rootFile -and ($rel -notmatch '(?i)\.(md|markdown)$' -or !(@($scopes|Where-Object {$rel.StartsWith($_+'/',[StringComparison]::OrdinalIgnoreCase)})).Count)){throw 'Only scoped Markdown and root AGENTS/README may change'}
  if($p.mode -eq 'integration' -and !$rootFile){throw 'Integration plan can modify only root AGENTS/README'}
  if($f.PSObject.Properties.Name -notcontains 'before' -or ($null -ne $f.before -and !(Hex $f.before)) -or !(Hex $f.after)){throw 'Plan requires before hash/null and after hash'}
 }
}
function Validate([string]$root,$p){
 if($p.mode -eq 'integration'){
  $hub=ResolveFile $root $p.index
  if(!(Test-Path -LiteralPath $hub -PathType Leaf)){throw 'Integration requires an existing hub'}
  $guide=ResolveFile $root 'AGENTS.md'
  if(!(Test-Path -LiteralPath $guide -PathType Leaf)){throw 'Integration must install AGENTS.md'}
  $text=[IO.File]::ReadAllText($guide)
  if(([regex]::Matches($text,'<!-- doc-atlas:agents -->')).Count -ne 1 -or ([regex]::Matches($text,'<!-- /doc-atlas:agents -->')).Count -ne 1 -or !$text.Contains('project_context')){throw 'Integration guide missing or duplicated'}
  return
 }
 $args=@('validate','--root',$root,'--index',[string]$p.index,'--max-issues','10000')
 foreach($scope in @($p.scopes)){$args+=@('--scope',[string]$scope)}
 $result=& $script:validator @args
 $ec=$LASTEXITCODE
 if($ec -ne 0){throw "Strict validation failed (exit $ec)"}
 $r=($result -join [char]10)|ConvertFrom-Json
 if(!$r.ok -or $r.error_count -ne 0 -or $r.truncated){throw 'Strict validation did not establish conformity'}
}
function SaveJournal($state){
 $statePath=Join-Path $journal 'journal.json'
 $tmp=Join-Path $journal 'journal.next'
 [IO.File]::WriteAllText($tmp,($state|ConvertTo-Json -Depth 12),$u)
 if(Test-Path -LiteralPath $statePath){
  $swap=Join-Path $journal ('state-'+[guid]::NewGuid().ToString('N')+'.bak')
  [IO.File]::Replace($tmp,$statePath,$swap)
  Remove-Item -LiteralPath $swap -Force
 }else{[IO.File]::Move($tmp,$statePath)}
}
function AtomicCopy([string]$source,[string]$dest,[string]$hash,$expected){
 $dir=Split-Path $dest -Parent
 [void](PlainPath $dir)
 [IO.Directory]::CreateDirectory($dir)|Out-Null
 $stamp=[guid]::NewGuid().ToString('N')
 $temp=Join-Path $dir ('.docatlas-'+$stamp+'.tmp')
 $swap=Join-Path $dir ('.docatlas-'+$stamp+'.bak')
 try{
  [IO.File]::Copy($source,$temp,$false)
  if(!(Same (Sha $temp) $hash)){throw 'Copy hash mismatch'}
  [void](PlainPath $dest)
  if(!(Same (Sha $dest) $expected)){throw 'Destination changed before atomic replacement'}
  if(Test-Path -LiteralPath $dest){[IO.File]::Replace($temp,$dest,$swap)}
  else{[IO.File]::Move($temp,$dest)}
  if(!(Same (Sha $dest) $hash)){throw 'Applied hash mismatch'}
 }finally{
  # Backup originals are also kept in the durable external journal.
  foreach($p in @($temp,$swap)){if(Test-Path -LiteralPath $p){Remove-Item -LiteralPath $p -Force}}
 }
}
function Rollback($state){
 $conflicts=[Collections.Generic.List[string]]::new()
 $files=@($state.plan.files|Where-Object {$_.path -in @($state.attempted)});[array]::Reverse($files)
 foreach($f in $files){
  try{
   $dest=ResolveFile $root $f.path;$actual=Sha $dest
   if(Same $actual $f.before){continue}
   if(!(Same $actual $f.after)){throw 'File changed outside this transaction'}
   if($null -eq $f.before){Remove-Item -LiteralPath $dest -Force}
   else{
    $backup=ResolveFile (Join-Path $journal 'originals') $f.path
    if(!(Same (Sha $backup) $f.before)){throw 'Backup is missing or altered'}
    AtomicCopy $backup $dest $f.before $f.after
   }
  }catch{$conflicts.Add([string]$f.path)}
 }
 # Only clean directories recorded as absent before the transaction, and
 # only when empty. Never delete a directory recursively during recovery.
 foreach($rel in @($state.created_dirs|Sort-Object Length -Descending)){
  try{
   $relative=Rel $rel
  if(!(@($state.plan.files|Where-Object {$_.path.StartsWith($relative+'/',[StringComparison]::OrdinalIgnoreCase)})).Count){continue}
  $p=PlainPath (Join-Path $root $relative)
   if((IsBelow $p $root) -and $p -ne $root -and (Test-Path -LiteralPath $p -PathType Container) -and !(Get-ChildItem -LiteralPath $p -Force|Select-Object -First 1)){
    [IO.Directory]::Delete($p,$false)
   }
  }catch{}
 }
 $state.status=if($conflicts.Count){'rollback-incomplete'}else{'rolled-back'}
 $state.conflicts=@($conflicts.ToArray());SaveJournal $state
 if($conflicts.Count){throw "Rollback incomplete: $($conflicts.Count) conflict(s); retain journal and resolve manually"}
}
$root=Root $ProjectRoot $true
$journal=Root $JournalDir ([bool]$Recover)
if((IsBelow $journal $root) -or (IsBelow $root $journal)){throw 'Journal must be outside the project'}
if($Recover){
 $state=LoadJson (Join-Path $journal 'journal.json')
 if($state.journal_schema -ne 1 -or $state.root -ine $root -or $state.status -notin @('prepared','applying','rollback-incomplete')){throw 'Journal is not a pending transaction for this project'}
 CheckPlan $state.plan
 Rollback $state
 'RECOVERED: original planned files restored'
 return
}
$staged=Root $StagedRoot $true
if((IsBelow $staged $root) -or (IsBelow $root $staged) -or (IsBelow $journal $staged) -or (IsBelow $staged $journal)){throw 'Staging, journal and project must be separate'}
if(Test-Path -LiteralPath $journal){throw 'Use a new journal directory or explicit recovery'}
$p=LoadJson $Plan
CheckPlan $p
if($p.mode -eq 'migration'){
 if(!$Binary){$arch=[Runtime.InteropServices.RuntimeInformation]::OSArchitecture.ToString().ToLowerInvariant();$Binary=Join-Path (Split-Path $PSScriptRoot -Parent) "bin/windows-$arch/docatlas.exe"}
 $script:validator=PlainPath $Binary
 if(!(Test-Path -LiteralPath $script:validator -PathType Leaf)){throw 'Validator unavailable'}
}
$pending=[Collections.Generic.List[object]]::new();$already=0
foreach($f in @($p.files)){
 $dest=ResolveFile $root $f.path;$source=ResolveFile $staged $f.path
 if(!(Same (Sha $source) $f.after)){throw 'Staged hash does not match plan'}
 $actual=Sha $dest
 if(Same $actual $f.after){if(!(Same $f.before $f.after)){$already++};continue}
 if(!(Same $actual $f.before)){throw 'Concurrent change or wrong baseline; nothing applied'}
 $pending.Add($f)
}
if($already -and $pending.Count){throw 'Mixed before/after state; inspect prior journal instead of applying'}
if(!$pending.Count){Validate $root $p;'NO_CHANGE: already applied or empty plan';return}
Validate $staged $p
# Record all affected paths and missing parent directories before any writes.
$dirs=[Collections.Generic.HashSet[string]]::new([StringComparer]::OrdinalIgnoreCase)
foreach($f in $pending){
 $parent=Split-Path (ResolveFile $root $f.path) -Parent
 while($parent -ne $root -and !(Test-Path -LiteralPath $parent)){
  [void]$dirs.Add($parent.Substring($root.Length+1).Replace('\','/'))
  $parent=Split-Path $parent -Parent
 }
}
[IO.Directory]::CreateDirectory($journal)|Out-Null
$originals=Join-Path $journal 'originals';[IO.Directory]::CreateDirectory($originals)|Out-Null
foreach($f in $pending){
 if($null -eq $f.before){continue}
 $dest=ResolveFile $root $f.path
 if(!(Same (Sha $dest) $f.before)){throw 'Source changed before backup'}
 $backup=ResolveFile $originals $f.path
 [IO.Directory]::CreateDirectory((Split-Path $backup -Parent))|Out-Null
 [IO.File]::Copy($dest,$backup,$false)
 if(!(Same (Sha $backup) $f.before)){throw 'Backup verification failed'}
}
$p.files=@($pending.ToArray()|Sort-Object @{Expression={if($_.path -ieq $p.index){1}else{0}}},path)
$state=[pscustomobject]@{journal_schema=1;root=$root;status='prepared';plan=$p;created_dirs=@($dirs);attempted=@();conflicts=@()}
SaveJournal $state
try{
 $state.status='applying';SaveJournal $state
 # Hub last, so a schema promotion never precedes its destinations.
 $order=@($state.plan.files)
 foreach($f in $order){
  $dest=ResolveFile $root $f.path
  if(!(Same (Sha $dest) $f.before)){throw 'Concurrent change during apply'}
  $source=ResolveFile $staged $f.path
  $state.attempted=@($state.attempted)+@([string]$f.path);SaveJournal $state
  AtomicCopy $source $dest $f.after $f.before
 }
 Validate $root $p
 foreach($f in $pending){if(!(Same (Sha (ResolveFile $root $f.path)) $f.after)){throw 'Final file hash mismatch'}}
 $state.status='completed';SaveJournal $state
 "APPLIED: $($pending.Count) Markdown file(s); validated $($p.mode)"
}catch{
 $reason=$_.Exception.Message
 Rollback $state
 throw "Transaction rolled back: $reason"
}
