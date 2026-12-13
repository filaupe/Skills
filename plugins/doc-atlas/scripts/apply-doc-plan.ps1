# Apply an explicit, agent-prepared Markdown plan. This is not a migrator.
# Optional on Windows; no Git, Rust toolchain, network, or extra runtime needed.
[CmdletBinding(DefaultParameterSetName='Apply')]
param(
 [Parameter(Mandatory)][string]$ProjectRoot,
 [Parameter(Mandatory)][string]$JournalDir,
 [Parameter(Mandatory,ParameterSetName='Apply')][string]$StagedRoot,
 [Parameter(Mandatory,ParameterSetName='Apply')][string]$Plan,
 [Parameter(ParameterSetName='Apply')][string]$Binary,
 [Parameter(ParameterSetName='Apply')][string[]]$LinkRoot=@(),
 [Parameter(ParameterSetName='Apply')][ValidateSet('codex','claude','antigravity')][string]$Client,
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
# In-place writes must not mutate another file through a hard link.
function WritablePath([string]$path){
 $p=PlainPath $path
 if(Test-Path -LiteralPath $p -PathType Leaf){
  if((Get-Item -LiteralPath $p -Force).LinkType -eq 'HardLink'){throw 'Hardlinked file refused'}
 }
 return $p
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
 $p=WritablePath (Join-Path $base (Rel $rel))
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
function PlanClient($p){
 if($p.PSObject.Properties.Name -notcontains 'client'){return 'codex'}
 if($p.client -notin @('codex','claude','antigravity')){throw 'Unsupported plan client'}
 return [string]$p.client
}
function GuideName($p){if((PlanClient $p) -eq 'claude'){return 'CLAUDE.md'};return 'AGENTS.md'}
function GuideMarker($p){if((PlanClient $p) -eq 'claude'){return 'claude'};return 'agents'}
function GuideParts([string]$text,[string]$marker,[bool]$required){
 $open="<!-- doc-atlas:$marker -->";$close="<!-- /doc-atlas:$marker -->"
 $openCount=[regex]::Matches($text,[regex]::Escape($open)).Count
 $closeCount=[regex]::Matches($text,[regex]::Escape($close)).Count
 if(!$openCount -and !$closeCount -and !$required){return [pscustomobject]@{managed=$false;prefix=$text;suffix=''}}
 if($openCount -ne 1 -or $closeCount -ne 1){throw 'Integration guide missing or duplicated'}
 $start=$text.IndexOf($open,[StringComparison]::Ordinal);$end=$text.IndexOf($close,[StringComparison]::Ordinal)
 if($end -le $start){throw 'Malformed managed guide markers'}
 $end+=$close.Length;$block=$text.Substring($start,$end-$start)
 $versions=[regex]::Matches($block,'<!-- doc-atlas:guide-version: ([0-9]+) -->')
 if($versions.Count -gt 1 -or ($versions.Count -eq 1 -and [long]$versions[0].Groups[1].Value -gt 6)){throw 'Conflicting or future managed guide version'}
 if($required -and ($versions.Count -ne 1 -or $versions[0].Groups[1].Value -ne '6')){throw 'Current integration guide required'}
 return [pscustomobject]@{managed=$true;prefix=$text.Substring(0,$start);suffix=$text.Substring($end)}
}
function WithoutKnownLegacyGuide([string]$text){
 # Preserve the published Portuguese policy verbatim for exact migration recognition.
 # Unknown variants remain custom content and are never removed automatically.
 $lines=@('## Documentação','','- Use [docs/README.md](docs/README.md) como índice documental único.','- Escolha o assunto no índice e abra diretamente o documento ou seção pertinente.','- Consulte relacionados e acervos somente quando necessários; não percorra dependências automaticamente.','- Preserve fatos, autoria, IDs e links; registre decisões arquiteturais materiais em ADR.','- Atualize esta seção somente quando mudar a política documental.')
 $pattern='(?m)^'+(($lines|ForEach-Object{[regex]::Escape($_)}) -join '\r?\n')+'(?=\r?$)'
 $matches=[regex]::Matches($text,$pattern)
 if($matches.Count -eq 1){return [regex]::Replace($text,$pattern,'')}
 return $text
}
function CheckGuidePreservation([string]$currentRoot,[string]$nextRoot,$p){
 $name=GuideName $p
 if(!(@($p.files|Where-Object {$_.path -ieq $name})).Count){return}
 $current=ResolveFile $currentRoot $name;$next=ResolveFile $nextRoot $name
 if(!(Test-Path -LiteralPath $current -PathType Leaf)){return}
 # Decode strictly without stripping a UTF-8 BOM so preservation includes it.
 $utf8Strict=[Text.UTF8Encoding]::new($false,$true)
 $before=$utf8Strict.GetString([IO.File]::ReadAllBytes($current))
 $after=$utf8Strict.GetString([IO.File]::ReadAllBytes($next))
 $marker=GuideMarker $p
 $oldParts=GuideParts $before $marker $false
 $newParts=GuideParts $after $marker $true
 if($oldParts.managed){
  if((WithoutKnownLegacyGuide $oldParts.prefix) -cne $newParts.prefix -or (WithoutKnownLegacyGuide $oldParts.suffix) -cne $newParts.suffix){throw 'Custom instructions outside the managed guide must remain byte-identical'}
 }elseif(!($newParts.prefix+$newParts.suffix).Contains((WithoutKnownLegacyGuide $before))){
  throw 'Existing custom instructions must be preserved'
 }
}
function CheckPlan($p){
 if($p.plan_schema -ne 1 -or $p.mode -notin @('migration','integration')){throw 'Unsupported plan schema or mode'}
 $guideName=GuideName $p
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
  $rootFile=$rel -in @($guideName,'README.md')
  if(!$rootFile -and ($rel -notmatch '(?i)\.(md|markdown)$' -or !(@($scopes|Where-Object {$rel.StartsWith($_+'/',[StringComparison]::OrdinalIgnoreCase)})).Count)){throw 'Only scoped Markdown and the selected root guide/README may change'}
  if($p.mode -eq 'integration' -and !$rootFile){throw 'Integration plan can modify only the selected root guide/README'}
  if($f.PSObject.Properties.Name -notcontains 'before' -or ($null -ne $f.before -and !(Hex $f.before)) -or !(Hex $f.after)){throw 'Plan requires before hash/null and after hash'}
 }
}
function Validate([string]$root,$p){
 $guideName=GuideName $p
 if($p.mode -eq 'integration' -or @($p.files | Where-Object { $_.path -ieq $guideName }).Count){
  $raw=& $script:validator guide-status --root $root --index $p.index --client (PlanClient $p)
  if($LASTEXITCODE -ne 0){throw 'Native integration check failed. Use a CLI with guide-status support.'}
  $check=($raw -join [char]10)|ConvertFrom-Json
  if($check.integration_status -ne 'current'){throw "Integration is incomplete: guide=$($check.client_guide_status), README=$($check.readme), status=$($check.integration_status)"}
  if($p.mode -eq 'integration'){return}
 }
 $args=@('validate','--force','--root',$root,'--index',[string]$p.index,'--max-issues','10000')
 foreach($scope in @($p.scopes)){$args+=@('--scope',[string]$scope)}
 foreach($trusted in $LinkRoot){$args+="--link-root=$trusted"}
 $result=& $script:validator @args
 $ec=$LASTEXITCODE
 if($ec -ne 0){throw "Strict validation failed (exit $ec)"}
 $r=($result -join [char]10)|ConvertFrom-Json
 if(!$r.ok -or $r.error_count -ne 0 -or $r.truncated){throw 'Strict validation did not establish conformity'}
}
# Immutable plan and append-only records. Updating the journal requires no rename/delete.
function WriteRecord([string]$path,$value,[IO.FileMode]$mode){
 [void](WritablePath $path)
 $bytes=$u.GetBytes(($value|ConvertTo-Json -Depth 12 -Compress)+[char]10)
 $stream=[IO.File]::Open($path,$mode,[IO.FileAccess]::Write,[IO.FileShare]::Read)
 try{$stream.Write($bytes,0,$bytes.Length);$stream.Flush($true)}finally{$stream.Dispose()}
}
function SaveHeader($state){
 WriteRecord (Join-Path $journal 'journal.json') $state ([IO.FileMode]::CreateNew)
}
function AddEvent($state,[string]$kind,[string]$path='',[string[]]$conflicts=@()){
 $next=[int]$state.sequence+1
 $event=[ordered]@{sequence=$next;kind=$kind;path=$path;conflicts=@($conflicts)}
 WriteRecord (Join-Path $journal 'events.jsonl') $event ([IO.FileMode]::Append)
 $state.sequence=$next
 if($kind -eq 'attempt'){$state.attempted=@($state.attempted)+@($path)}
 elseif($kind -eq 'applied'){$state.applied=@($state.applied)+@($path)}
 else{$state.status=$kind;$state.conflicts=@($conflicts)}
}
function ReadJournal{
 $state=LoadJson (Join-Path $journal 'journal.json')
 if($state.journal_schema -ne 2 -or $state.root -ine $root -or $state.status -ne 'prepared' -or $state.sequence -ne 0 -or @($state.attempted).Count -ne 0 -or @($state.applied).Count -ne 0){throw 'Invalid or older journal; use its original applicator for older journals'}
 CheckPlan $state.plan
 $p=Join-Path $journal 'events.jsonl'
 if(!(Test-Path -LiteralPath $p)){return $state}
 [void](PlainPath $p)
 if(!(Test-Path -LiteralPath $p -PathType Leaf) -or (Get-Item -LiteralPath $p).Length -gt 16MB){throw 'Invalid event log'}
 $raw=[IO.File]::ReadAllText($p,$u)
 if($raw.Length -and !$raw.EndsWith([string][char]10)){throw 'Incomplete journal record; preserve backups for manual review'}
 foreach($line in $raw.Split([char]10)){
  if(!$line){continue}
  try{$e=$line|ConvertFrom-Json}catch{throw 'Invalid journal record; preserve backups for manual review'}
  if($e.sequence -ne ([int]$state.sequence+1)){throw 'Invalid journal sequence'}
  $state.sequence=$e.sequence
  switch($e.kind){
   'applying'{if($state.status -ne 'prepared'){throw 'Invalid journal transition'};$state.status='applying'}
   'attempt'{
    if($state.status -ne 'applying' -or @($state.attempted).Count -ne @($state.applied).Count -or @($state.attempted).Count -ge @($state.plan.files).Count -or $e.path -cne $state.plan.files[@($state.attempted).Count].path){throw 'Invalid attempted path'}
    $state.attempted=@($state.attempted)+@([string]$e.path)
   }
   'applied'{
    if($state.status -ne 'applying' -or @($state.attempted).Count -ne (@($state.applied).Count+1) -or $e.path -cne $state.attempted[-1]){throw 'Invalid applied path'}
    $state.applied=@($state.applied)+@([string]$e.path)
   }
   'completed'{if($state.status -ne 'applying' -or @($state.applied).Count -ne @($state.plan.files).Count){throw 'Invalid completion'};$state.status='completed'}
   'rolled-back'{if($state.status -notin @('prepared','applying','rollback-incomplete')){throw 'Invalid rollback transition'};$state.status='rolled-back'}
   'rollback-incomplete'{if($state.status -notin @('prepared','applying','rollback-incomplete')){throw 'Invalid rollback transition'};$state.status='rollback-incomplete';$state.conflicts=@($e.conflicts)}
   default{throw 'Unknown journal record'}
  }
 }
 return $state
}
function StreamHash([IO.FileStream]$stream){
 $stream.Position=0
 $sha=[Security.Cryptography.SHA256]::Create()
 try{return ([BitConverter]::ToString($sha.ComputeHash($stream))).Replace('-','').ToLowerInvariant()}finally{$sha.Dispose()}
}
# Exclusive checked overwrite, preserving existing file ACLs. This is recoverable
# but not an atomic replacement during machine failure. Unexpected hashes fail closed.
function ApplyFile([string]$source,[string]$dest,[string]$hash,$expected){
 [void](PlainPath $source);[void](WritablePath $dest)
 $dir=Split-Path $dest -Parent
 [IO.Directory]::CreateDirectory($dir)|Out-Null
 $sourceStream=[IO.File]::Open($source,[IO.FileMode]::Open,[IO.FileAccess]::Read,[IO.FileShare]::Read)
 try{
  if($sourceStream.Length -gt 8MB){throw 'Markdown file exceeds size limit'}
  $buffer=New-Object byte[] ([int]$sourceStream.Length)
  $offset=0
  while($offset -lt $buffer.Length){$n=$sourceStream.Read($buffer,$offset,$buffer.Length-$offset);if($n -eq 0){throw 'Short staged read'};$offset+=$n}
  $digest=[Security.Cryptography.SHA256]::Create()
  try{$actual=([BitConverter]::ToString($digest.ComputeHash($buffer))).Replace('-','').ToLowerInvariant()}finally{$digest.Dispose()}
  if(!(Same $actual $hash)){throw 'Staged bytes changed'}
 }finally{$sourceStream.Dispose()}
 $mode=if($null -eq $expected){[IO.FileMode]::CreateNew}else{[IO.FileMode]::Open}
 $stream=[IO.File]::Open($dest,$mode,[IO.FileAccess]::ReadWrite,[IO.FileShare]::None)
 $wrote=$false;$original=$null
 try{
  if($null -ne $expected){
   if(!(Same (StreamHash $stream) $expected)){throw 'Destination changed before exclusive write'}
   if($stream.Length -gt 8MB){throw 'Original file exceeds size limit'}
   $original=New-Object byte[] ([int]$stream.Length)
   $stream.Position=0;$offset=0
   while($offset -lt $original.Length){$n=$stream.Read($original,$offset,$original.Length-$offset);if($n -eq 0){throw 'Short original read'};$offset+=$n}
  }
  $stream.Position=0;$wrote=$true
  $stream.Write($buffer,0,$buffer.Length)
  $stream.SetLength($buffer.Length);$stream.Flush($true)
  if(!(Same (StreamHash $stream) $hash)){throw 'Applied hash mismatch'}
 }catch{
  $cause=$_.Exception.Message
  if($wrote -and $null -ne $original){
   try{$stream.Position=0;$stream.Write($original,0,$original.Length);$stream.SetLength($original.Length);$stream.Flush($true);if(!(Same (StreamHash $stream) $expected)){throw 'Restoration hash mismatch'}}catch{throw 'Write and immediate restoration failed; preserve journal for recovery'}
  }
  throw $cause
 }finally{$stream.Dispose()}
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
    ApplyFile $backup $dest $f.before $f.after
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
 $rollbackStatus=if($conflicts.Count){'rollback-incomplete'}else{'rolled-back'}
 AddEvent $state $rollbackStatus -conflicts @($conflicts.ToArray())
 if($conflicts.Count){throw "Rollback incomplete: $($conflicts.Count) conflict(s); retain journal and resolve manually"}
}
$root=Root $ProjectRoot $true
$journal=Root $JournalDir ([bool]$Recover)
if((IsBelow $journal $root) -or (IsBelow $root $journal)){throw 'Journal must be outside the project'}
if($Recover){
 $lockPath=WritablePath (Join-Path $journal 'transaction.lock')
 $lock=[IO.File]::Open($lockPath,[IO.FileMode]::OpenOrCreate,[IO.FileAccess]::ReadWrite,[IO.FileShare]::None)
 try{
  $state=ReadJournal
  if($state.status -notin @('prepared','applying','rollback-incomplete')){throw 'Journal is not a pending transaction for this project'}
  CheckPlan $state.plan
  Rollback $state
  'RECOVERED: original planned files restored'
 }finally{$lock.Dispose()}
 return
}
$staged=Root $StagedRoot $true
if((IsBelow $staged $root) -or (IsBelow $root $staged) -or (IsBelow $journal $staged) -or (IsBelow $staged $journal)){throw 'Staging, journal and project must be separate'}
if(Test-Path -LiteralPath $journal){throw 'Use a new journal directory or explicit recovery'}
$p=LoadJson $Plan
if($PSBoundParameters.ContainsKey('Client')){
 if($p.PSObject.Properties.Name -contains 'client' -and $p.client -ne $Client){throw 'CLI client conflicts with plan client'}
 $p|Add-Member -NotePropertyName client -NotePropertyValue $Client -Force
}
CheckPlan $p
if(!$Binary){$arch=[Runtime.InteropServices.RuntimeInformation]::OSArchitecture.ToString().ToLowerInvariant();$Binary=Join-Path (Split-Path $PSScriptRoot -Parent) "bin/windows-$arch/docatlas.exe"}
$script:validator=PlainPath $Binary
if(!(Test-Path -LiteralPath $script:validator -PathType Leaf)){throw 'Validator unavailable'}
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
CheckGuidePreservation $root $staged $p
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
$lockPath=WritablePath (Join-Path $journal 'transaction.lock')
$lock=[IO.File]::Open($lockPath,[IO.FileMode]::CreateNew,[IO.FileAccess]::ReadWrite,[IO.FileShare]::None)
try{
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
$state=[pscustomobject]@{journal_schema=2;root=$root;status='prepared';sequence=0;plan=$p;created_dirs=@($dirs);attempted=@();applied=@();conflicts=@()}
SaveHeader $state
try{
 AddEvent $state 'applying'
 # Hub last, so a schema promotion never precedes its destinations.
 $order=@($state.plan.files)
 foreach($f in $order){
  $dest=ResolveFile $root $f.path
  if(!(Same (Sha $dest) $f.before)){throw 'Concurrent change during apply'}
  $source=ResolveFile $staged $f.path
  AddEvent $state 'attempt' ([string]$f.path)
  ApplyFile $source $dest $f.after $f.before
  AddEvent $state 'applied' ([string]$f.path)
 }
 Validate $root $p
 foreach($f in $pending){if(!(Same (Sha (ResolveFile $root $f.path)) $f.after)){throw 'Final file hash mismatch'}}
 AddEvent $state 'completed'
 "APPLIED: $($pending.Count) Markdown file(s); validated $($p.mode)"
}catch{
 $reason=$_.Exception.Message
 Rollback $state
 throw "Transaction rolled back: $reason"
}
}finally{$lock.Dispose()}
