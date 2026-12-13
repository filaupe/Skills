[CmdletBinding()]
param([string]$TestBase)
$ErrorActionPreference='Stop'
[Console]::OutputEncoding=[Text.UTF8Encoding]::new($false)
Set-Location -LiteralPath (Split-Path $PSScriptRoot -Parent)
$repo=(Get-Location).Path
$helper=Join-Path $repo 'plugins/doc-atlas/scripts/apply-doc-plan.ps1'
$bin=Join-Path $repo 'target/debug/docatlas.exe'
if(!(Test-Path -LiteralPath $bin)){throw 'Test binary missing'}
$base=if($TestBase){[IO.Path]::GetFullPath($TestBase)}else{Join-Path $env:TEMP ('docatlas-transaction-test-'+[guid]::NewGuid().ToString('N'))};if(Test-Path -LiteralPath $base){throw 'TestBase already exists'}
[IO.Directory]::CreateDirectory($base)|Out-Null
$utf8=[Text.UTF8Encoding]::new($false)
function Put($r,$p,$v){$f=Join-Path $r $p;[IO.Directory]::CreateDirectory((Split-Path $f -Parent))|Out-Null;[IO.File]::WriteAllText($f,$v,$utf8)}
function Hash($r,$p){$f=Join-Path $r $p;if(Test-Path -LiteralPath $f -PathType Leaf){return (Get-FileHash -LiteralPath $f).Hash.ToLowerInvariant()};return $null}
function Snapshot($r){$m=[ordered]@{};Get-ChildItem -LiteralPath $r -Recurse -File -Force|Sort-Object FullName|ForEach-Object{$m[$_.FullName.Substring($r.Length+1)]=(Get-FileHash -LiteralPath $_.FullName).Hash};return $m|ConvertTo-Json -Compress}
function MakePlan($root,$stage,$mode,$paths,$name){$p=Join-Path $base ($name+'.json');$j=[ordered]@{plan_schema=1;mode=$mode;index='docs/README.md';scopes=@('docs');files=@($paths|ForEach-Object{[ordered]@{path=$_;before=$(if(Test-Path -LiteralPath (Join-Path $root $_) -PathType Leaf){Hash $root $_}else{$null});after=(Hash $stage $_)}})};[IO.File]::WriteAllText($p,($j|ConvertTo-Json -Depth 8),$utf8);return $p}
function Hub($schema,$add){$h=@('---',('documentation_schema: '+$schema),'---','','# Documentation','','<!-- doc-atlas:index -->','| Assunto | Quando consultar | Documento / seção |','| --- | --- | --- |','| Current | Contract | [Current](current.md) |');if($add){$h+='| Other | Other contract | [Other](area/new.md) |'};$h+='<!-- /doc-atlas:index -->';return ($h -join [char]10)+[char]10}
$adoption=[IO.File]::ReadAllText((Join-Path $repo 'plugins/doc-atlas/references/adoption.md'))
$protocol=[regex]::Match($adoption,'(?s)<!-- doc-atlas:agents -->.*?<!-- /doc-atlas:agents -->').Value
if(!$protocol){throw 'Missing reference guide'}
$guide='# Existing rules'+[char]10+$protocol
function Fixture($name){$root=Join-Path $base ($name+'-root');$stage=Join-Path $base ($name+'-stage');foreach($r in @($root,$stage)){Put $r 'docs/current.md' "# Current$([char]10)$([char]10)CURRENT-731.$([char]10)";Put $r 'docs/README.md' (Hub 1 $false);Put $r 'README.md' "# Project$([char]10)[Docs](docs/README.md)$([char]10)";Put $r 'AGENTS.md' '# Existing rules';Put $r 'src/Service.cs' 'public class Service {}'};[pscustomobject]@{root=$root;stage=$stage;journal=(Join-Path $base ($name+'-journal'))}}
# A successful migration and exact re-execution.
$f=Fixture 'apply';Put $f.stage 'docs/README.md' (Hub 2 $true);Put $f.stage 'docs/area/new.md' '# Other';Put $f.stage 'AGENTS.md' $guide
$plan=MakePlan $f.root $f.stage 'migration' @('docs/README.md','docs/area/new.md','AGENTS.md') 'apply'
& $helper -ProjectRoot $f.root -StagedRoot $f.stage -Plan $plan -JournalDir $f.journal -Binary $bin
$after=Snapshot $f.root
& $helper -ProjectRoot $f.root -StagedRoot $f.stage -Plan $plan -JournalDir (Join-Path $base 'repeat-journal') -Binary $bin
if((Snapshot $f.root) -cne $after){throw 'Idempotence failed'}
'APPLY_REPEAT_PASS'
# Invalid shadow workspace must not modify original.
$f=Fixture 'invalid';Put $f.stage 'docs/README.md' (Hub 2 $true);$plan=MakePlan $f.root $f.stage 'migration' @('docs/README.md') 'invalid';$before=Snapshot $f.root;$refused=$false;try{& $helper -ProjectRoot $f.root -StagedRoot $f.stage -Plan $plan -JournalDir $f.journal -Binary $bin}catch{$refused=$true;'INVALID_REJECTED '+$_.Exception.Message};if(!$refused -or (Snapshot $f.root) -cne $before){throw 'Invalid staging was applied'}
# A real-root validation failure after application must roll back all changes.
$f=Fixture 'rollback';Put $f.root 'docs/unplanned.md' '# Unplanned';Put $f.stage 'docs/README.md' (Hub 2 $true);Put $f.stage 'docs/area/new.md' '# Other';Put $f.stage 'AGENTS.md' $guide;$plan=MakePlan $f.root $f.stage 'migration' @('docs/README.md','docs/area/new.md','AGENTS.md') 'rollback';$before=Snapshot $f.root;$refused=$false;try{& $helper -ProjectRoot $f.root -StagedRoot $f.stage -Plan $plan -JournalDir $f.journal -Binary $bin}catch{$refused=$true;'ROLLBACK_RESULT '+$_.Exception.Message};if(!$refused -or (Snapshot $f.root) -cne $before){throw 'Rollback did not preserve original'};if((Get-Content -LiteralPath (Join-Path $f.journal 'events.jsonl') -Encoding UTF8|Select-Object -Last 1|ConvertFrom-Json).kind -ne 'rolled-back'){throw 'Journal missing rollback status'}
'ROLLBACK_PASS'
# Separate integration is allowed while schema remains unvalidated.
$f=Fixture 'integration';Put $f.stage 'AGENTS.md' $guide;$plan=MakePlan $f.root $f.stage 'integration' @('AGENTS.md') 'integration';$old=Hash $f.root 'docs/README.md'
& $helper -ProjectRoot $f.root -StagedRoot $f.stage -Plan $plan -JournalDir $f.journal -Binary $bin
if((Hash $f.root 'docs/README.md') -ne $old){throw 'Integration modified schema'}
'INTEGRATION_PASS'

foreach($client in @('codex','claude','antigravity')){
 $name=if($client -eq 'claude'){'CLAUDE.md'}else{'AGENTS.md'}
 foreach($kind in @('negated','incomplete','wrong-link')){
  $id="reject-$client-$kind"
  $f=Fixture $id
  $invalid=switch($kind){
   'negated' {$guide.Replace('call '+[char]96+'project_context','never call '+[char]96+'project_context')}
   'incomplete' {$guide -replace '(?m)^- [*][*]Exceptions:.*$',''}
   'wrong-link' {$guide.Replace('docs/README.md','docs/other.md')}
  }
  if($invalid -ceq $guide){throw "Fixture did not mutate: $id"}
  if($client -eq 'claude'){$invalid=$invalid.Replace('doc-atlas:agents','doc-atlas:claude')}
  Put $f.stage $name $invalid
  $plan=MakePlan $f.root $f.stage 'integration' @($name) $id
  $before=Snapshot $f.root;$refused=$false
  try{& $helper -ProjectRoot $f.root -StagedRoot $f.stage -Plan $plan -JournalDir $f.journal -Binary $bin -Client $client}catch{$refused=$_.Exception.Message -like 'Integration is incomplete*'}
  if(!$refused -or (Snapshot $f.root) -cne $before -or (Test-Path -LiteralPath $f.journal)){throw "Invalid integration accepted: $id"}
 }
}
'NATIVE_PROTOCOL_CHECK_PASS'
# Concurrent modifications invalidate preconditions.
$f=Fixture 'concurrent';Put $f.stage 'docs/README.md' (Hub 2 $false);$plan=MakePlan $f.root $f.stage 'migration' @('docs/README.md') 'concurrent';Put $f.root 'docs/README.md' '# Concurrent edit';$before=Snapshot $f.root;$refused=$false;try{& $helper -ProjectRoot $f.root -StagedRoot $f.stage -Plan $plan -JournalDir $f.journal -Binary $bin}catch{$refused=$true;'CONCURRENT_REJECTED '+$_.Exception.Message};if(!$refused -or (Snapshot $f.root) -cne $before){throw 'Concurrent edit overwritten'}
'ALL_TRANSACTION_SMOKES_PASSED'

# Simulate an interruption after a durable attempt and write, before "applied".
$f=Fixture 'recovery';Put $f.stage 'AGENTS.md' $guide
$planPath=MakePlan $f.root $f.stage 'integration' @('AGENTS.md') 'recovery'
$plan=Get-Content -LiteralPath $planPath -Raw -Encoding UTF8|ConvertFrom-Json
$before=Snapshot $f.root
[IO.Directory]::CreateDirectory((Join-Path $f.journal 'originals'))|Out-Null
Copy-Item -LiteralPath (Join-Path $f.root 'AGENTS.md') -Destination (Join-Path $f.journal 'originals/AGENTS.md')
$header=[ordered]@{journal_schema=2;root=$f.root;status='prepared';sequence=0;plan=$plan;created_dirs=@();attempted=@();applied=@();conflicts=@()}
Put $f.journal 'journal.json' ($header|ConvertTo-Json -Depth 12)
$headerHash=Hash $f.journal 'journal.json'
$events=@((@{sequence=1;kind='applying';path='';conflicts=@()}|ConvertTo-Json -Compress),(@{sequence=2;kind='attempt';path='AGENTS.md';conflicts=@()}|ConvertTo-Json -Compress))
Put $f.journal 'events.jsonl' (($events -join [char]10)+[char]10)
Copy-Item -LiteralPath (Join-Path $f.stage 'AGENTS.md') -Destination (Join-Path $f.root 'AGENTS.md') -Force
& $helper -ProjectRoot $f.root -JournalDir $f.journal -Recover
if((Snapshot $f.root) -cne $before -or (Hash $f.journal 'journal.json') -cne $headerHash){throw 'Recovery failed or immutable header rewritten'}
'INTERRUPTION_RECOVERY_PASS'
# A torn record must never be interpreted as a valid transaction.
$f=Fixture 'torn';Put $f.stage 'AGENTS.md' $guide
$planPath=MakePlan $f.root $f.stage 'integration' @('AGENTS.md') 'torn'
$plan=Get-Content -LiteralPath $planPath -Raw -Encoding UTF8|ConvertFrom-Json
$header=[ordered]@{journal_schema=2;root=$f.root;status='prepared';sequence=0;plan=$plan;created_dirs=@();attempted=@();applied=@();conflicts=@()}
Put $f.journal 'journal.json' ($header|ConvertTo-Json -Depth 12);Put $f.journal 'events.jsonl' '{"sequence":1'
$before=Snapshot $f.root;$refused=$false
try{& $helper -ProjectRoot $f.root -JournalDir $f.journal -Recover}catch{$refused=$true}
if(!$refused -or (Snapshot $f.root) -cne $before){throw 'Torn journal should fail closed'}
'TORN_JOURNAL_REFUSED'

# In-place writes must not change another path via a hard link.
$f=Fixture 'hardlink';Put $f.stage 'AGENTS.md' $guide
$outside=Join-Path $base 'linked-outside.md'
[IO.File]::WriteAllText($outside,'# Rules',$utf8)
Remove-Item -LiteralPath (Join-Path $f.root 'AGENTS.md') -Force
New-Item -ItemType HardLink -Path (Join-Path $f.root 'AGENTS.md') -Target $outside|Out-Null
$plan=MakePlan $f.root $f.stage 'integration' @('AGENTS.md') 'hardlink'
$oldHash=(Get-FileHash -LiteralPath $outside).Hash
$refused=$false
try{& $helper -ProjectRoot $f.root -StagedRoot $f.stage -Plan $plan -JournalDir $f.journal -Binary $bin}catch{$refused=$_.Exception.Message -match 'Hardlinked file refused'}
if(!$refused -or (Get-FileHash -LiteralPath $outside).Hash -ne $oldHash){throw 'Hard link safety failed'}
'HARDLINK_REFUSED'

# Claude integration uses its own guide and preserves all existing instructions.
$f=Fixture 'claude'
$custom="# Claude custom rules`r`nUse the existing formatter.`r`n"
Put $f.root 'CLAUDE.md' $custom
Put $f.stage 'CLAUDE.md' ($custom+($guide.Replace('doc-atlas:agents','doc-atlas:claude')))
$plan=MakePlan $f.root $f.stage 'integration' @('CLAUDE.md') 'claude'
$agentsBefore=Hash $f.root 'AGENTS.md';$hubBefore=Hash $f.root 'docs/README.md'
& $helper -ProjectRoot $f.root -StagedRoot $f.stage -Plan $plan -JournalDir $f.journal -Binary $bin -Client claude
$after=Snapshot $f.root
if((Hash $f.root 'AGENTS.md') -cne $agentsBefore -or (Hash $f.root 'docs/README.md') -cne $hubBefore){throw 'Claude integration changed unrelated instructions or schema'}
if(!([IO.File]::ReadAllText((Join-Path $f.root 'CLAUDE.md'))).StartsWith($custom,[StringComparison]::Ordinal)){throw 'Claude custom instructions were not preserved'}
& $helper -ProjectRoot $f.root -StagedRoot $f.stage -Plan $plan -JournalDir (Join-Path $base 'claude-repeat-journal') -Binary $bin -Client claude
if((Snapshot $f.root) -cne $after){throw 'Claude integration is not idempotent'}
$record=Get-Content -LiteralPath (Join-Path $f.journal 'journal.json') -Raw -Encoding UTF8|ConvertFrom-Json
if($record.plan.client -ne 'claude'){throw 'Journal lost the selected client'}
'CLAUDE_INTEGRATION_PASS'

# A prepared guide must not silently erase custom instructions.
$f=Fixture 'claude-loss';Put $f.root 'CLAUDE.md' $custom
Put $f.stage 'CLAUDE.md' ($guide.Replace('doc-atlas:agents','doc-atlas:claude'))
$plan=MakePlan $f.root $f.stage 'integration' @('CLAUDE.md') 'claude-loss'
$before=Snapshot $f.root;$refused=$false
try{& $helper -ProjectRoot $f.root -StagedRoot $f.stage -Plan $plan -JournalDir $f.journal -Binary $bin -Client claude}catch{$refused=$true}
if(!$refused -or (Snapshot $f.root) -cne $before){throw 'Claude custom instructions were erased'}
'CLAUDE_PRESERVATION_PASS'

# Duplicate managed blocks are rejected before applying.
$f=Fixture 'claude-duplicate';Put $f.root 'CLAUDE.md' $custom
$claudeGuide=$guide.Replace('doc-atlas:agents','doc-atlas:claude')
Put $f.stage 'CLAUDE.md' ($custom+$claudeGuide+[char]10+$claudeGuide)
$plan=MakePlan $f.root $f.stage 'integration' @('CLAUDE.md') 'claude-duplicate'
$before=Snapshot $f.root;$refused=$false
try{& $helper -ProjectRoot $f.root -StagedRoot $f.stage -Plan $plan -JournalDir $f.journal -Binary $bin -Client claude}catch{$refused=$true}
if(!$refused -or (Snapshot $f.root) -cne $before){throw 'Duplicate Claude guide was applied'}
'CLAUDE_DUPLICATE_REFUSED'

# Antigravity continues to use AGENTS.md and the unchanged schema.
$f=Fixture 'antigravity';Put $f.stage 'AGENTS.md' $guide
$plan=MakePlan $f.root $f.stage 'integration' @('AGENTS.md') 'antigravity'
& $helper -ProjectRoot $f.root -StagedRoot $f.stage -Plan $plan -JournalDir $f.journal -Binary $bin -Client antigravity
if(Test-Path -LiteralPath (Join-Path $f.root 'CLAUDE.md')){throw 'Antigravity wrote a Claude guide'}
'ANTIGRAVITY_INTEGRATION_PASS'

# Exact published legacy instructions can be replaced without retaining duplicates.
$f=Fixture 'claude-legacy'
$legacy=@('## Documentação','','- Use [docs/README.md](docs/README.md) como índice documental único.','- Escolha o assunto no índice e abra diretamente o documento ou seção pertinente.','- Consulte relacionados e acervos somente quando necessários; não percorra dependências automaticamente.','- Preserve fatos, autoria, IDs e links; registre decisões arquiteturais materiais em ADR.','- Atualize esta seção somente quando mudar a política documental.') -join [char]10
Put $f.root 'CLAUDE.md' ($custom+$legacy)
Put $f.stage 'CLAUDE.md' ($custom+$claudeGuide)
$plan=MakePlan $f.root $f.stage 'integration' @('CLAUDE.md') 'claude-legacy'
& $helper -ProjectRoot $f.root -StagedRoot $f.stage -Plan $plan -JournalDir $f.journal -Binary $bin -Client claude
if(!([IO.File]::ReadAllText((Join-Path $f.root 'CLAUDE.md'))).StartsWith($custom,[StringComparison]::Ordinal)){throw 'Legacy migration erased custom content'}
'CLAUDE_LEGACY_PASS'

# Updating a managed guide preserves exact surrounding bytes, including its BOM.
$f=Fixture 'claude-update'
$prefix=([string][char]0xfeff)+$custom;$suffix="`r`n# Final custom policy`r`nKeep this suffix.`r`n"
$oldBlock=$claudeGuide.Replace('guide-version: 6','guide-version: 5')
Put $f.root 'CLAUDE.md' ($prefix+$oldBlock+$suffix)
Put $f.stage 'CLAUDE.md' ($prefix+$claudeGuide+$suffix)
$plan=MakePlan $f.root $f.stage 'integration' @('CLAUDE.md') 'claude-update'
& $helper -ProjectRoot $f.root -StagedRoot $f.stage -Plan $plan -JournalDir $f.journal -Binary $bin -Client claude
if((Hash $f.root 'CLAUDE.md') -cne (Hash $f.stage 'CLAUDE.md')){throw 'Managed update changed staged bytes'}
'CLAUDE_MANAGED_UPDATE_PASS'

$f=Fixture 'claude-future'
Put $f.root 'CLAUDE.md' ($custom+$claudeGuide.Replace('guide-version: 6','guide-version: 7'))
Put $f.stage 'CLAUDE.md' ($custom+$claudeGuide)
$plan=MakePlan $f.root $f.stage 'integration' @('CLAUDE.md') 'claude-future'
$before=Snapshot $f.root;$refused=$false
try{& $helper -ProjectRoot $f.root -StagedRoot $f.stage -Plan $plan -JournalDir $f.journal -Binary $bin -Client claude}catch{$refused=$true}
if(!$refused -or (Snapshot $f.root) -cne $before){throw 'Future guide was downgraded'}
'CLAUDE_FUTURE_REFUSED'

'ALL_TRANSACTION_TESTS_PASSED'
