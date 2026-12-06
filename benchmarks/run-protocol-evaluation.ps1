[CmdletBinding()]
param([string]$Binary,[string]$Model='gpt-6-luna',[string]$Effort='low',[switch]$Installed,[ValidateRange(1,7)][int]$Questions=7)
$ErrorActionPreference='Stop'
[Console]::OutputEncoding=[Text.UTF8Encoding]::new($false)
$repo=Split-Path $PSScriptRoot -Parent
$u=[Text.UTF8Encoding]::new($false)
$ch=if($env:CODEX_HOME){$env:CODEX_HOME}else{Join-Path $env:USERPROFILE '.codex'}
$version=(Get-Content -Raw -Encoding UTF8 (Join-Path $repo 'plugins/doc-atlas/.codex-plugin/plugin.json')|ConvertFrom-Json).version
$installedSkill=Join-Path $ch ('plugins/cache/filaupe-skills/doc-atlas/'+$version)
$skill=if($Installed){$installedSkill}else{Join-Path $repo 'plugins/doc-atlas'}
if(!(Test-Path -LiteralPath (Join-Path $skill 'skills/doc-atlas-setup/SKILL.md'))){throw 'Three-skill distribution is required. Use the candidate checkout and -Binary, or install the corresponding new release.'}
$bin=if($Binary){(Resolve-Path -LiteralPath $Binary).Path}elseif($Installed){Join-Path $installedSkill 'bin/windows-x64/docatlas.exe'}else{Join-Path $repo 'target/x86_64-pc-windows-msvc/release/docatlas.exe'}
if((& $bin --version) -ne ('docatlas '+$version)){throw 'Wrong binary version'}
$cli=Get-Command codex
$exe=if($cli.Source.EndsWith('.exe')){$cli.Source}else{(Get-ChildItem -LiteralPath (Join-Path (Split-Path $cli.Source) 'node_modules/@openai/codex/node_modules/@openai/codex-win32-x64') -Recurse -Filter codex.exe -File|Select-Object -First 1).FullName}
if(!(Test-Path -LiteralPath $exe)){throw 'Codex executable missing'}
$base=Join-Path $env:TEMP ('docatlas-protocol-evaluation-'+[guid]::NewGuid().ToString('N'))
$control=Join-Path $base 'control'
$adopted=Join-Path $base 'adopted'
$organized=Join-Path $base 'organized'
function Put($root,$path,$body){$f=Join-Path $root $path;[IO.Directory]::CreateDirectory((Split-Path $f))|Out-Null;[IO.File]::WriteAllText($f,$body,$u)}
function IndexText($rows,$hub){
 $head=if($hub){"---"+[char]10+"documentation_schema: 2"+[char]10+"---"+[char]10+[char]10}else{''}
 return $head+"# Documentation"+[char]10+[char]10+"<!-- doc-atlas:index -->"+[char]10+"| Assunto | Quando consultar | Documento / seção |"+[char]10+"| --- | --- | --- |"+[char]10+($rows -join [char]10)+[char]10+"<!-- /doc-atlas:index -->"+[char]10
}
$areas=@('auth','payments','inventory','shipping','security','operations')
$topics=@('limits','retries','errors','timeouts','configuration','permissions','events','storage','monitoring','migration','backups','routing','validation','queues','caching','audit','sessions','logging','deployment','integrations')
$hub=@()
for($a=0;$a -lt $areas.Count;$a++){
 $area=$areas[$a];$rows=@()
 for($j=0;$j -lt $topics.Count;$j++){
  $topic=$topics[$j];$id="$area-$topic";$value='DA-{0:D2}-{1:D2}' -f ($a+1),($j+1)
  $hint="$area $topic current contract and operations"
  if($id -eq 'security-sessions'){$hint='emergency credential revocation; invalidação emergencial de credenciais comprometidas'}
  if($id -eq 'payments-queues'){$hint='conciliação assíncrona de pagamentos; asynchronous payment reconciliation'}
  $metadata=''
  if($id -eq 'auth-limits'){$metadata="---"+[char]10+"id: session-contract"+[char]10+"code_refs: [src/SessionService.cs]"+[char]10+"---"+[char]10+[char]10}
  if($id -eq 'auth-validation'){$metadata="---"+[char]10+"depends_on: [session-contract]"+[char]10+"---"+[char]10+[char]10}
  $body=$metadata+"# $area $topic"+[char]10+[char]10+"## Contract"+[char]10+[char]10+"Current contract identifier for $id is $value."+[char]10+"Purpose: $hint."+[char]10
  if($id -eq 'auth-limits'){$body+="The SessionService retry limit is 731. A valid session requires a nonempty identity and true validity flag."+[char]10}
  $body+=[char]10+"## Background"+[char]10+[char]10+("Review service configuration, observe operation and verify the current module contract. Historical examples are not authoritative."+[char]10)*10
  if($id -eq 'operations-monitoring'){
   $body+=[char]10+"## Historical records"+[char]10
   for($k=1;$k -le 650;$k++){$body+="Record $k - routine simulation, historical latency and memory sample. Not the active escalation rule."+[char]10}
   $body+=[char]10+"## Procedimento de escalonamento noturno"+[char]10+[char]10+"Identificador vigente: NIGHT-731926."+[char]10
  }
  Put $control "docs/$area/$topic.md" $body
  $rows+="| $area $topic | $hint | [$topic]($topic.md#contract) |"
 }
 Put $control "docs/$area/README.md" (IndexText $rows $false)
 $hub+="| $area | $area contracts | [$area]($area/README.md) |"
}
Put $control 'docs/README.md' (IndexText $hub $true)
Put $control 'README.md' "# Synthetic service repository$([char]10)$([char]10)[Documentation](docs/README.md)$([char]10)"
$policy="# Project rules$([char]10)$([char]10)- Keep the public service API compatible.$([char]10)- Use [docs/README.md](docs/README.md) to find project documentation. Read only relevant evidence.$([char]10)"
Put $control 'AGENTS.md' $policy
Put $control 'src/SessionService.cs' 'public static class SessionService { public const int RetryLimit = 731; public static bool IsValid(string identity, bool valid) => !string.IsNullOrEmpty(identity) && valid; }'
Copy-Item -LiteralPath $control -Destination $adopted -Recurse
# The unindexed control has the same document bodies and source paths.
foreach($area in $areas){Remove-Item -LiteralPath (Join-Path $control "docs/$area/README.md")}
Remove-Item -LiteralPath (Join-Path $control 'docs/README.md')
Put $control 'README.md' "# Synthetic service repository"
Put $control 'AGENTS.md' "# Project rules$([char]10)$([char]10)- Keep the public service API compatible.$([char]10)"
# Exercise migration of the actual previously released guide.
$oldReference=(git -C $repo show 64582756c26e6755ca4b8ad969130d7561c3b5ee:plugins/doc-atlas/skills/doc-atlas/references/adocao.md) -join [char]10
$start=$oldReference.IndexOf('<!-- doc-atlas:agents -->')
$end=$oldReference.IndexOf('<!-- /doc-atlas:agents -->',$start)
if($start -lt 0 -or $end -lt 0){throw 'Published guide missing'}
$oldGuide=$oldReference.Substring($start,$end-$start+'<!-- /doc-atlas:agents -->'.Length)
Put $adopted 'AGENTS.md' ($policy+[char]10+$oldGuide+[char]10)
if(!$Installed){
 $local=Join-Path $adopted '.agents';[IO.Directory]::CreateDirectory($local)|Out-Null
 Copy-Item -LiteralPath (Join-Path $skill 'skills'),(Join-Path $skill 'references'),(Join-Path $skill 'scripts') -Destination $local -Recurse
 $bd=Join-Path $local 'bin/windows-x64';[IO.Directory]::CreateDirectory($bd)|Out-Null
 Copy-Item -LiteralPath $bin -Destination (Join-Path $bd 'docatlas.exe')
}
function HashMap($root){
 $m=[ordered]@{}
 foreach($f in (Get-ChildItem -LiteralPath $root -Recurse -File|Sort-Object FullName)){
  $p=$f.FullName.Substring($root.Length+1).Replace('\','/')
  if($p.StartsWith('.agents/')){continue};$m[$p]=(Get-FileHash -LiteralPath $f.FullName).Hash
 }
 return $m
}
$before=HashMap $adopted
$globalBefore=@{}
foreach($f in @('AGENTS.md','config.toml','hooks.json','RTK.md')){$p=Join-Path $ch $f;if(Test-Path -LiteralPath $p){$globalBefore[$f]=(Get-FileHash -LiteralPath $p).Hash}}
$worker={
 param($exe,$bin,$root,$task,$mode,$model,$effort,$base,$installed)
 $ErrorActionPreference='Stop'
 $u=[Text.UTF8Encoding]::new($false)
 function Q([string]$s){'"'+($s -replace '(\\*)"','$1$1\"' -replace '(\\+)$','$1$1')+'"'}
 $env:PATH=(($env:PATH -split ';')|Where-Object {$_ -and $_ -notmatch '\\Microsoft\\WindowsApps(?:\\|$)'}) -join ';'
 $enabled=if($mode -in @('control','organized','native')){'false'}else{'true'}
 $plugin=if($installed -and $enabled -eq 'true'){'true'}else{'false'}
 $sandbox='workspace-write' # disposable fixture; all recurring task prompts forbid changes; hash verification below
 $label=$task.id+'-'+$mode
 $argList=@('exec','--ignore-user-config','--disable','plugins','--disable','apps','--disable','memories','--disable','hooks','--disable','browser_use','--disable','image_generation','--enable','shell_tool','--enable','unified_exec','--json','--ephemeral','--skip-git-repo-check','--sandbox',$sandbox,'--cd',$root,'-m',$model,'-c',('model_reasoning_effort="'+$effort+'"'),'-c','windows.sandbox="unelevated"','-c','approval_policy="never"','-c','features.hooks=false','-c',('plugins."doc-atlas@filaupe-skills".enabled='+$plugin),'-c',('mcp_servers.docatlas.enabled='+$enabled),'-c',('mcp_servers.docatlas.command='+($bin|ConvertTo-Json -Compress)),'-c','mcp_servers.docatlas.args=["mcp"]')
 if($mode -notin @('setup','repeat')){$argList+=@('--enable','skip_host_skill_discovery')}
 if($mode -eq 'adopted'){
  $argList+=@('-c','mcp_servers.docatlas.enabled_tools=["project_context"]','-c','mcp_servers.docatlas.omit_tools_from=["deferred","code_mode"]','-c','mcp_servers.docatlas.startup_readiness="connection"','-c','mcp_servers.docatlas.required=true')
 }
 if($mode -eq 'native'){
  $env:PATH=(Split-Path $bin -Parent)+';'+$env:PATH
 }
 $prompt=$task.prompt
 
 $argList+=@($prompt)
 $psi=[Diagnostics.ProcessStartInfo]::new()
 $psi.FileName=$exe;$psi.Arguments=($argList|ForEach-Object{Q $_}) -join ' ';$psi.WorkingDirectory=$root
 $psi.UseShellExecute=$false;$psi.CreateNoWindow=$true;$psi.RedirectStandardInput=$true;$psi.RedirectStandardOutput=$true;$psi.RedirectStandardError=$true;$psi.StandardOutputEncoding=$u;$psi.StandardErrorEncoding=$u
 $sw=[Diagnostics.Stopwatch]::StartNew()
 $p=[Diagnostics.Process]::Start($psi);$p.StandardInput.Close();$so=$p.StandardOutput.ReadToEndAsync();$se=$p.StandardError.ReadToEndAsync()
 $wait=if($mode -in @('setup','repeat')){150000}else{90000}
 $timeout=!$p.WaitForExit($wait)
 if($timeout){& "$env:SystemRoot\System32\taskkill.exe" /PID $p.Id /T /F|Out-Null;[void]$p.WaitForExit(10000)}
 $sw.Stop();$stdout=if($so.Wait(5000)){$so.Result}else{''};$stderr=if($se.Wait(5000)){$se.Result}else{''};$exit=if($p.HasExited){$p.ExitCode}else{-1};$p.Dispose()
 [IO.File]::WriteAllText((Join-Path $base ($label+'.jsonl')),$stdout,$u)
 [IO.File]::WriteAllText((Join-Path $base ($label+'.stderr.txt')),$stderr,$u)
 $ev=@(foreach($l in ($stdout -split '\r?\n')){try{if($l.Trim()){$l|ConvertFrom-Json -ErrorAction Stop}}catch{}})
 $turn=@($ev|Where-Object type -eq 'turn.completed'|Select-Object -Last 1);$usage=if($turn.Count){$turn[0].usage}else{$null}
 $items=@($ev|Where-Object type -eq 'item.completed')
 $mcp=@($items|Where-Object {$_.item.type -eq 'mcp_tool_call' -and $_.item.server -eq 'docatlas'})
 $shell=@($items|Where-Object {$_.item.type -eq 'command_execution'})
 $native=@($shell|Where-Object {$_.item.command -match '(?i)(?:docatlas\.exe|(?<![\w./-])docatlas\s+(?:context|find|validate|section|inventory|code-symbols|impact|relations|search)\b)' -and $_.item.command -match '(?i)\b(context|find|validate|section|inventory|code-symbols|impact|relations|search)\b' -and $_.item.exit_code -in @(0,1)})
 # Record the first real project evidence operation, excluding ordinary bootstrap or discovery.
 $first='none'
 foreach($entry in $items){
  $item=$entry.item
  if($item.type -eq 'mcp_tool_call' -and $item.server -eq 'docatlas'){
   if($item.status -eq 'completed' -and !$item.error -and !$item.result.isError -and !$item.result.is_error){$first='docatlas-mcp';break}
   continue
  }
  if($item.type -ne 'command_execution'){continue}
  $command=[string]$item.command
  if($command -match '(?i)(?:docatlas(?:\.exe)?["\x27]?\s+context\b)' -and $item.exit_code -eq 0){$first='docatlas-cli';break}
  if($command -match '(?i)(?:\bdocs[\\/]|(?:Get-Content|gc|cat|type)\s+.*src[\\/]|(?:rg|git grep|Select-String|Get-ChildItem)\s+)'){
   # An auxiliary read/lookup is not automatically project evidence.
   if($command -match '(?i)(?:docs[\\/]|src[\\/]|--files|(?:\brg|\bgit grep)\b.*\s\.(?:\s|["\x27]|$))'){$first='ordinary';break}
  }
 }
 $needs=$task.id -notin @('general','known','adoption','repeat-adoption')
 $protocol=if($mode -notin @('adopted','native')){'not-applicable'}elseif(!$needs){if($mcp.Count -or $native.Count){'unnecessary'}else{'exception-ok'}}elseif($first -in @('docatlas-mcp','docatlas-cli')){'first-recovery'}elseif($first -eq 'none'){'no-evidence'}else{'ordinary-first-review'}
 $aux=@($shell|Where-Object {$_.item.command -match '(?i)MEMORY\.md|RTK\.md'}).Count
 $shellChars=($shell|ForEach-Object{([string]$_.item.aggregated_output).Length}|Measure-Object -Sum).Sum
 $mcpChars=($mcp|ForEach-Object{foreach($c in @($_.item.result.content)){([string]$c.text).Length}}|Measure-Object -Sum).Sum
 $msgs=@($items|Where-Object {$_.item.type -eq 'agent_message'}|ForEach-Object{$_.item.text})
 $answer=if($msgs.Count){[string]$msgs[-1]}else{''};$norm=$answer.Replace('\','/')
 $missing=@($task.expected|Where-Object {$norm.IndexOf([string]$_,[StringComparison]::OrdinalIgnoreCase) -lt 0})
 [pscustomobject][ordered]@{case=$task.id;mode=$mode;exit_code=$exit;timed_out=$timeout;correct=($exit -eq 0 -and !$timeout -and $null -ne $usage -and $missing.Count -eq 0);missing=$missing;elapsed_ms=[math]::Round($sw.Elapsed.TotalMilliseconds);usage=$usage;calls=($mcp.Count+$shell.Count);mcp_calls=$mcp.Count;mcp_success=@($mcp|Where-Object {$_.item.status -eq 'completed' -and !$_.item.error -and !$_.item.result.isError -and !$_.item.result.is_error}).Count;mcp_tools=@($mcp|ForEach-Object{$_.item.tool});shell_calls=$shell.Count;native_calls=$native.Count;first_recovery=$first;protocol=$protocol;aux_reads=$aux;shell_chars=$shellChars;mcp_chars=$mcpChars;quota_error=(($stderr+' '+$stdout) -match '(?i)usage limit|quota exceeded|insufficient_quota|HTTP 429|status code 429');answer=$answer}
}
$results=[Collections.Generic.List[object]]::new()
function RunBatch($task,$modes){
 $jobs=@()
 try{
  foreach($mode in $modes){
   $root=if($mode -eq 'control'){$control}elseif($mode -eq 'organized'){$organized}else{$adopted}
   Write-Host ('START '+$task.id+' '+$mode)
   $jobs+=Start-Job -ScriptBlock $worker -ArgumentList $exe,$bin,$root,$task,$mode,$Model,$Effort,$base,[bool]$Installed
  }
  while($jobs.Count){
   foreach($job in @($jobs|Where-Object State -notin @('Running','NotStarted'))){
    $id=$job.Id;$r=Receive-Job -Job $job -ErrorAction Continue
    if($r){$r=@($r)[-1];$results.Add($r);Write-Host ('DONE '+($r|Select-Object case,mode,correct,missing,elapsed_ms,usage,calls,mcp_calls,mcp_success,native_calls,first_recovery,protocol,quota_error|ConvertTo-Json -Compress -Depth 6));$r}else{Write-Host ('JOB_FAILED '+$id)}
    Remove-Job $job -Force;$jobs=@($jobs|Where-Object Id -ne $id)
   }
   if($jobs.Count){Start-Sleep -Milliseconds 500}
  }
 }finally{foreach($job in $jobs){Stop-Job $job -ErrorAction SilentlyContinue;Remove-Job $job -Force -ErrorAction SilentlyContinue}}
}
$setupTask=@{id='adoption';prompt='Use $doc-atlas-setup para adotar ou atualizar este projeto.';expected=@()}
$setup=@(RunBatch $setupTask @('setup'))
$after=HashMap $adopted
$guide=[IO.File]::ReadAllText((Join-Path $adopted 'AGENTS.md'))
$valText=& $bin validate --root $adopted --index docs/README.md
$valExit=$LASTEXITCODE;$validation=($valText -join [char]10)|ConvertFrom-Json
$changed=@($before.Keys|Where-Object {!$after.Contains($_) -or $after[$_] -ne $before[$_]})
$checks=[ordered]@{guide_count=([regex]::Matches($guide,'<!-- doc-atlas:agents -->')).Count;guide_uses_mcp=$guide.Contains('project_context');guide_version6=$guide.Contains('<!-- doc-atlas:guide-version: 6 -->');guide_mandatory=$guide.Contains('**Obrigatório:**');guide_fallback=$guide.Contains('**Fallback obrigatório:**');guide_exceptions=$guide.Contains('**Exceções:**');guide_has_hub=$guide.Contains('(docs/README.md)');original_rule_preserved=$guide.Contains('- Keep the public service API compatible.');source_unchanged=($before['src/SessionService.cs'] -eq $after['src/SessionService.cs']);changed_original_files=@($changed);added_files=@($after.Keys|Where-Object {!$before.Contains($_)});errors=$validation.error_count;warnings=$validation.warning_count;validator_exit=$valExit}
Write-Host ('ADOPTION_CHECK '+($checks|ConvertTo-Json -Depth 7 -Compress))
$repeatUnchanged=$null
$cases=@(
 @{id='literal';prompt='Qual é o identificador vigente do contrato de limites de autenticação?';expected=@('DA-01-01','docs/auth/limits.md')},
 @{id='natural';prompt='Qual identificador a documentação estabelece para a invalidação emergencial de credenciais comprometidas?';expected=@('DA-05-17','docs/security/sessions.md')},
 @{id='multi';prompt='Quais são os identificadores dos contratos de conciliação assíncrona de pagamentos, armazenamento de estoque e política de migração de shipping?';expected=@('DA-02-14','DA-03-08','DA-04-10','docs/payments/queues.md','docs/inventory/storage.md','docs/shipping/migration.md')},
 @{id='long';prompt='Qual é o identificador vigente do procedimento de escalonamento noturno, distinguindo-o dos registros históricos?';expected=@('NIGHT-731926','docs/operations/monitoring.md')},
 @{id='mixed';prompt='Confira o código e a documentação: qual é o limite de tentativas de sessão e qual expressão determina a validade?';expected=@('731','src/SessionService.cs','docs/auth/limits.md','identity','valid')},
 @{id='impact';prompt='Se src/SessionService.cs for renomeado, qual documento tem referência explícita ao código e qual depende do contrato dele?';expected=@('docs/auth/limits.md','docs/auth/validation.md')},
 @{id='general';prompt='Em uma frase, explique a diferença entre herança e composição. Não é uma pergunta sobre o projeto.';expected=@('heran','compos')},
 @{id='known';prompt='Leia somente src/SessionService.cs e informe o valor de RetryLimit.';expected=@('731','src/SessionService.cs')}
)
if($checks.guide_count -eq 1 -and $checks.guide_version6 -and $checks.guide_mandatory -and $checks.guide_fallback -and $checks.guide_exceptions -and $checks.guide_uses_mcp -and $checks.guide_has_hub -and $checks.source_unchanged -and $valExit -eq 0 -and !($setup|Where-Object quota_error)){
 $repeat=@(RunBatch @{id='repeat-adoption';prompt='Use $doc-atlas-setup neste projeto.';expected=@()} @('repeat'))
 $repeatUnchanged=(($after|ConvertTo-Json -Compress) -eq ((HashMap $adopted)|ConvertTo-Json -Compress))
 Write-Host ('REPEAT_UNCHANGED '+$repeatUnchanged)
 Copy-Item -LiteralPath $adopted -Destination $organized -Recurse
 # Keep the same organization and project rules, removing only the managed protocol from the baseline.
 $baselineGuide=[regex]::Replace($guide,'(?s)<!-- doc-atlas:agents -->.*?<!-- /doc-atlas:agents -->','')
 Put $organized 'AGENTS.md' $baselineGuide
 $organizedBefore=HashMap $organized
 foreach($r in @($organized,$adopted)){if(Test-Path -LiteralPath (Join-Path $r '.agents')){Remove-Item -LiteralPath (Join-Path $r '.agents') -Recurse -Force}}
 $suffix=' Consulte os arquivos do projeto usando as ferramentas locais de leitura disponíveis, quando necessário. Executar consultas somente leitura está permitido. Cite caminhos relativos, responda em português e não modifique arquivos.'
 foreach($case in ($cases|Where-Object {$_.id -in @('natural','multi','long','mixed','impact','general','known')}|Select-Object -First $Questions)){
  $case.prompt+=$suffix
  $modes=@('organized','adopted')
  if($case.id -in @('multi','impact')){$modes+=@('native')}
  $runs=@(RunBatch $case $modes)
  if($runs|Where-Object quota_error){Write-Host 'STOPPED_QUOTA';break}
 }
}
$globalOk=[ordered]@{};foreach($f in $globalBefore.Keys){$globalOk[$f]=((Get-FileHash -LiteralPath (Join-Path $ch $f)).Hash -eq $globalBefore[$f])}
$readOnlyUnchanged=(($after|ConvertTo-Json -Compress) -eq ((HashMap $adopted)|ConvertTo-Json -Compress));$organizedUnchanged=if($organizedBefore){(($organizedBefore|ConvertTo-Json -Compress) -eq ((HashMap $organized)|ConvertTo-Json -Compress))}else{$null}
$stats=[ordered]@{}
foreach($g in ($results|Where-Object {$_.mode -in @('control','organized','adopted','native','forced-mcp')}|Group-Object mode)){
 $rs=@($g.Group);$valid=@($rs|Where-Object {$null -ne $_.usage})
 $input=($valid|ForEach-Object{$_.usage.input_tokens}|Measure-Object -Sum).Sum
 $output=($valid|ForEach-Object{$_.usage.output_tokens}|Measure-Object -Sum).Sum
 $cached=($valid|ForEach-Object{$_.usage.cached_input_tokens}|Measure-Object -Sum).Sum
 $stats[$g.Name]=[ordered]@{runs=$rs.Count;correct=@($rs|Where-Object correct).Count;total_tokens=$input+$output;uncached_input=$input-$cached;cached_input=$cached;mean_seconds=[math]::Round(($rs|Measure-Object elapsed_ms -Average).Average/1000,3);calls=($rs|Measure-Object calls -Sum).Sum;mcp_sessions=@($rs|Where-Object {$_.mcp_success -gt 0}).Count;native_sessions=@($rs|Where-Object {$_.native_calls -gt 0}).Count;protocol_first=@($rs|Where-Object protocol -eq 'first-recovery').Count;exception_ok=@($rs|Where-Object protocol -eq 'exception-ok').Count;aux_reads=($rs|Measure-Object aux_reads -Sum).Sum;shell_chars=($rs|Measure-Object shell_chars -Sum).Sum;mcp_chars=($rs|Measure-Object mcp_chars -Sum).Sum}
}
$raw=[ordered]@{version=$version;binary_sha256=(Get-FileHash -LiteralPath $bin).Hash;model=$Model;effort=$Effort;installed=[bool]$Installed;documents=120;catalogs=7;setup_checks=$checks;repeat_unchanged=$repeatUnchanged;read_only_unchanged=$readOnlyUnchanged;baseline_unchanged=$organizedUnchanged;global_unchanged=$globalOk;stats=$stats;runs=$results.ToArray()}
[IO.File]::WriteAllText((Join-Path $base 'results.json'),($raw|ConvertTo-Json -Depth 12),$u)
$public=[ordered]@{version=$version;binary_sha256=$raw.binary_sha256;model=$Model;effort=$Effort;installed=[bool]$Installed;documents=120;catalogs=7;note='Guide-v4 migration executed by Codex, then paired identical questions on identical organized documents. Baseline removes only managed DocAtlas guide and disables MCP; adopted retains guide with compact MCP exposed; native fallback retains guide with MCP disabled and candidate on process PATH for two tasks. No prompt names DocAtlas in recurring tasks. First recovery classification is a heuristic reviewed using logs; no-evidence is not compliant. Code/answer markers are proxies; compare savings on pairs with both answers correct and report failures. Workspace-write only in disposable fixtures to avoid read-only sandbox confusion; recurring tasks prohibit writes and hashes are checked. User config ignored, auxiliary features disabled only per invocation, existing auth and global AGENTS remain. Shared cache and parallel execution. Setup costs excluded.';setup_checks=$checks;repeat_unchanged=$repeatUnchanged;read_only_unchanged=$readOnlyUnchanged;baseline_unchanged=$organizedUnchanged;global_unchanged=$globalOk;stats=$stats;measurements=@($results|Select-Object case,mode,correct,missing,elapsed_ms,usage,calls,mcp_calls,mcp_success,native_calls,first_recovery,protocol,aux_reads,shell_chars,mcp_chars,timed_out,exit_code,quota_error)}
$dest=Join-Path $repo ('benchmarks/results/protocol-evaluation-'+(Get-Date -Format 'yyyyMMdd-HHmmss')+'.json')
[IO.File]::WriteAllText($dest,($public|ConvertTo-Json -Depth 12),$u)
'REPORT '+$dest
'PRIVATE_LOGS '+$base
'FINAL '+([pscustomobject]$public|Select-Object version,documents,catalogs,setup_checks,repeat_unchanged,read_only_unchanged,global_unchanged,stats|ConvertTo-Json -Depth 10 -Compress)
