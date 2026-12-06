[CmdletBinding()]
param(
  [Parameter(Mandatory=$true)][string]$Fixture,
  [string]$Model='gpt-6-luna',
  [string]$Effort='low'
)
$ErrorActionPreference='Stop'
[Console]::OutputEncoding=[Text.UTF8Encoding]::new($false)
$repo=Split-Path $PSScriptRoot -Parent
$u=[Text.UTF8Encoding]::new($false)
$homeDir=if($env:CODEX_HOME){$env:CODEX_HOME}else{Join-Path $env:USERPROFILE '.codex'}
$old=Join-Path $homeDir 'plugins/cache/filaupe-skills/doc-atlas/0.5.0/skills/doc-atlas/bin/windows-x64/docatlas.exe'
$new=Join-Path $repo 'target/release/docatlas.exe'
foreach($bin in @($old,$new)){if(!(Test-Path -LiteralPath $bin -PathType Leaf)){throw "Missing benchmark binary: $bin"}}
$cli=Get-Command codex
$exe=if($cli.Source.EndsWith('.exe')){$cli.Source}else{
  $pkg=Join-Path (Split-Path $cli.Source) 'node_modules/@openai/codex/node_modules/@openai/codex-win32-x64'
  (Get-ChildItem -LiteralPath $pkg -Recurse -File -Filter codex.exe | Select-Object -First 1).FullName
}
if(!$exe -or !(Test-Path -LiteralPath $exe)){throw 'Native Codex CLI not found'}
$httpx=Join-Path $Fixture 'httpx'
$metadata=Join-Path $Fixture 'metadata'
$audit=Join-Path $Fixture 'audit'
if((git -C $httpx rev-parse HEAD) -ne '26d48e0634e6ee9cdc0533996db289ce4b430177'){throw 'Wrong HTTPX revision'}
if(Test-Path -LiteralPath $audit){throw 'Use a fresh fixture'}
# Remove only the tool-routing instruction from the synthetic copy, never the user's project.
[IO.File]::WriteAllText((Join-Path $metadata 'AGENTS.md'),"# Project documentation"+[char]10+"Project documentation is in docs/README.md. Preserve existing content and review affected documentation when making changes."+[char]10,$u)
Copy-Item -LiteralPath $metadata -Destination $audit -Recurse
$p=Join-Path $audit 'docs/README.md'
$s=[IO.File]::ReadAllText($p)
$s=$s.Replace('<!-- /doc-atlas:index -->','| Archived process | Old process | [Missing](missing.md) |'+[char]10+'<!-- /doc-atlas:index -->')
[IO.File]::WriteAllText($p,$s,$u)
[IO.File]::WriteAllText((Join-Path $audit 'docs/unlisted.md'),"# Independent procedure"+[char]10+"This document is intentionally absent from the catalog.",$u)
$skillSource=Join-Path $repo 'plugins/doc-atlas/skills/doc-atlas'
foreach($folder in @('httpx','metadata','audit')){
  $source=Join-Path $Fixture $folder; $target=Join-Path $Fixture ('candidate-'+$folder)
  Copy-Item -LiteralPath $source -Destination $target -Recurse
  $skill=Join-Path $target '.agents/skills/doc-atlas'; [IO.Directory]::CreateDirectory($skill)|Out-Null
  Copy-Item -LiteralPath (Join-Path $skillSource 'SKILL.md'),(Join-Path $skillSource 'references'),(Join-Path $skillSource 'agents') -Destination $skill -Recurse
  $binDir=Join-Path $skill 'bin/windows-x64';[IO.Directory]::CreateDirectory($binDir)|Out-Null;Copy-Item -LiteralPath $new -Destination (Join-Path $binDir 'docatlas.exe')
}
$cases=@(
  @{id='documentation';root=$httpx;target='project_context';question='Preciso configurar um cliente HTTPX para ignorar as variáveis de ambiente e desabilitar todos os timeouts. Quais dois parâmetros devo passar ao criar o cliente? Confirme na documentação.';expected=@('trust_env','False','timeout','None','docs/environment_variables.md','docs/advanced/timeouts.md')},
  @{id='mixed';root=$httpx;target='project_context';question='Vou ajustar o pool de conexões do HTTPX. Quais são os limites padrão efetivos do cliente para conexões totais, keep-alive e expiração de conexões ociosas? Explique a diferença entre os defaults do cliente e os do construtor Limits, conferindo documentação e código.';expected=@('100','20','5','None','DEFAULT_LIMITS','docs/advanced/resource-limits.md','httpx/_config.py')},
  @{id='symbols';root=$httpx;target='project_context';question='Estou investigando o HTTPX e preciso localizar as declarações de Timeout, Limits e Proxy. Em quais arquivos e linhas estão definidas? Explique brevemente suas responsabilidades pelo código, não pela documentação.';expected=@('Timeout','Limits','Proxy','httpx/_config.py','72','159','201')},
  @{id='code';root=$metadata;target='none';question='Se eu chamar AuthService.IsValid com identity vazia e sessionValid igual a true, o retorno será true ou false? E se identity for demo e sessionValid for false? Confirme pelo código-fonte, não apenas pela documentação.';expected=@('false','src/Services/AuthService.cs')},
  @{id='impact';root=$metadata;target='impact_docs';question='Pretendo renomear src/Services/AuthService.cs. Quais documentos deste projeto devem ser revisados diretamente e quais por dependerem do contrato? Identifique os caminhos e a evidência de cada relação. Não altere nada.';expected=@('docs/session.md','docs/check-session.md','docs/first-session.md','code_refs','auth-session')},
  @{id='audit';root=$audit;target='audit_docs';question='Faça uma auditoria somente leitura do catálogo de documentação. Liste os links quebrados e os documentos Markdown órfãos, com seus caminhos. Não corrija arquivos.';expected=@('missing.md','docs/unlisted.md')},
  @{id='general';root=$httpx;target='none';question='Em duas frases, explique conceitualmente a diferença entre composição e herança em programação orientada a objetos. Não depende deste projeto.';expected=@('compos','heran')}
)
$before=@{}
foreach($name in @('config.toml','AGENTS.md','hooks.json','RTK.md')){
  $p=Join-Path $homeDir $name
  if(Test-Path -LiteralPath $p){$before[$name]=(Get-FileHash -LiteralPath $p).Hash}
}
$oldPath=$env:PATH
$env:PATH=(($env:PATH -split ';')|Where-Object {$_ -and $_ -notmatch '\\Microsoft\\WindowsApps(?:\\|$)'}) -join ';'
$worker={
  param($exe,$old,$new,$case,$mode,$model,$effort,$base)
  $ErrorActionPreference='Stop'
  $u=[Text.UTF8Encoding]::new($false)
  function Q([string]$s){'"'+($s -replace '(\\*)"','$1$1\"' -replace '(\\+)$','$1$1')+'"'}
  $enabled=if($mode -eq 'disabled'){'false'}else{'true'}
  $bin=$new
  if($mode -ne 'disabled'){$case.root=Join-Path (Split-Path $case.root -Parent) ('candidate-'+(Split-Path $case.root -Leaf))}
  $prompt=$case.question+' Responda em português brasileiro. Se precisar consultar o projeto, use apenas os arquivos e ferramentas locais deste projeto, sem acessar rede ou outros projetos. Cite caminhos relativos e seja conciso. Não modifique arquivos. Não consulte configurações, caches ou instalações de ferramentas fora do projeto.'
  $argsList=@('exec','--json','--ephemeral','--skip-git-repo-check','--sandbox','read-only','--cd',$case.root,'-m',$model,'-c',('model_reasoning_effort="'+$effort+'"'),'-c','windows.sandbox="unelevated"','-c','approval_policy="never"','-c','features.hooks=false','-c','plugins."doc-atlas@filaupe-skills".enabled=false','-c',('mcp_servers.docatlas.enabled='+$enabled),'-c',('mcp_servers.docatlas.command='+($bin|ConvertTo-Json -Compress)),'-c','mcp_servers.docatlas.args=["mcp"]','-c','mcp_servers.docatlas.enabled_tools=["project_context","impact_docs","audit_docs","read_sections","related_docs"]','-c',('mcp_servers.docatlas.required='+$enabled),'-c','mcp_servers.docatlas.startup_readiness="connection"','-c',('mcp_servers.docatlas.omit_tools_from='+$(if($mode -eq 'candidate-direct'){'["deferred","code_mode"]'}else{'[]'})),$prompt)
  $si=[Diagnostics.ProcessStartInfo]::new()
  $si.FileName=$exe;$si.Arguments=($argsList|ForEach-Object {Q $_}) -join ' ';$si.WorkingDirectory=$case.root
  $si.UseShellExecute=$false;$si.CreateNoWindow=$true
  $si.RedirectStandardInput=$true;$si.RedirectStandardOutput=$true;$si.RedirectStandardError=$true
  $si.StandardOutputEncoding=$u;$si.StandardErrorEncoding=$u
  $watch=[Diagnostics.Stopwatch]::StartNew()
  $p=[Diagnostics.Process]::Start($si);$p.StandardInput.Close()
  $o=$p.StandardOutput.ReadToEndAsync();$e=$p.StandardError.ReadToEndAsync()
  $timeout=!$p.WaitForExit(90000)
  if($timeout){& "$env:SystemRoot\System32\taskkill.exe" /PID $p.Id /T /F|Out-Null;[void]$p.WaitForExit(10000)}
  $watch.Stop()
  $stdout=if($o.Wait(5000)){$o.Result}else{''}
  $stderr=if($e.Wait(5000)){$e.Result}else{''}
  $exit=if($p.HasExited){$p.ExitCode}else{-1};$p.Dispose()
  $label=$case.id+'-'+$mode
  [IO.File]::WriteAllText((Join-Path $base ($label+'.jsonl')),$stdout,$u)
  [IO.File]::WriteAllText((Join-Path $base ($label+'.stderr.txt')),$stderr,$u)
  $events=@(foreach($line in ($stdout -split '\r?\n')){try{if($line.Trim()){$line|ConvertFrom-Json -ErrorAction Stop}}catch{}})
  $turns=@($events|Where-Object type -eq 'turn.completed')
  $usage=if($turns.Count){$turns[-1].usage}else{$null}
  $items=@($events|Where-Object {$_.type -eq 'item.completed'})
  $tools=@($items|Where-Object {$_.item.type -in @('mcp_tool_call','command_execution','dynamic_tool_call','web_search','file_change','collab_tool_call','tool_search')})
  $mcp=@($tools|Where-Object {$_.item.type -eq 'mcp_tool_call' -and $_.item.server -match '(?i)docatlas'})
  $mcpOk=@($mcp|Where-Object {$_.item.status -eq 'completed' -and !$_.item.error -and $_.item.result.is_error -ne $true -and $_.item.result.isError -ne $true})
  $commands=@($tools|Where-Object {$_.item.type -eq 'command_execution'})
  $native=@($commands|Where-Object {$_.item.command -match '(?i)docatlas(?:\.exe)?' -and $_.item.command -match '(?i)\b(find|search|section|validate|inventory|headings|relations|code-symbols|impact)\b' -and $_.item.exit_code -in @(0,1)})
  $skill=@($commands|Where-Object {$_.item.command -match '(?i)doc-atlas.*(?:SKILL\.md|references)' -and $_.item.exit_code -eq 0})
  $messages=@($items|Where-Object {$_.item.type -eq 'agent_message'}|ForEach-Object {$_.item.text})
  $answer=if($messages.Count){[string]$messages[-1]}else{''}
  $normalized=$answer.Replace('\','/')
  $missing=@($case.expected|Where-Object {$normalized.IndexOf([string]$_,[StringComparison]::OrdinalIgnoreCase) -lt 0})
  $errs=@($events|Where-Object {$_.type -in @('error','turn.failed')}|ForEach-Object {if($_.message){$_.message}elseif($_.error.message){$_.error.message}})
  $mcpChars=0;foreach($c in $mcp){foreach($x in @($c.item.result.content)){$mcpChars+=([string]$x.text).Length}}
  $commandChars=0;foreach($c in $commands){$commandChars+=([string]$c.item.aggregated_output).Length}
  [pscustomobject][ordered]@{
    case=$case.id;mode=$mode;expected_tool=$case.target;marker_pass=($missing.Count -eq 0 -and !$timeout -and $exit -eq 0 -and $null -ne $usage)
    missing=$missing;elapsed_ms=[math]::Round($watch.Elapsed.TotalMilliseconds);usage=$usage
    calls=$tools.Count;command_calls=$commands.Count;native_calls=$native.Count;skill_reads=$skill.Count
    mcp_calls=$mcp.Count;mcp_success=$mcpOk.Count;mcp_tools=@($mcp|ForEach-Object {$_.item.tool})
    mcp_output_chars=$mcpChars;command_output_chars=$commandChars
    mcp_errors=@($mcp|Where-Object {$_.item.status -ne 'completed'}|ForEach-Object {(@($_.item.result.content|ForEach-Object {$_.text}) -join ' ')})
    command_summary=@($commands|ForEach-Object {([string]$_.item.command).Replace($case.root,'<project>').Replace($env:USERPROFILE,'<home>')|ForEach-Object {$_.Substring(0,[Math]::Min($_.Length,500))}})
    timed_out=$timeout;exit_code=$exit;quota_error=(($errs -join ' ')+' '+$stderr -match '(?i)usage limit|rate.limit|quota exceeded|insufficient_quota|HTTP 429|status code 429')
    errors=$errs;answer=$answer;event_types=@($items|ForEach-Object {$_.item.type}|Group-Object|ForEach-Object {($_.Name+':'+$_.Count)})
  }
}
$results=[Collections.Generic.List[object]]::new();$jobs=@();$modes=@('disabled','candidate-deferred','candidate-direct')
$dest=Join-Path $repo ('benchmarks/results/routing-codex-'+(Get-Date -Format 'yyyyMMdd-HHmmss')+'.json')
function SaveReport {
  $report=[ordered]@{schema=1;model=$Model;effort=$Effort;cli=(& $exe --version);installed_binary_sha256=(Get-FileHash -LiteralPath $old).Hash;candidate_binary_sha256=(Get-FileHash -LiteralPath $new).Hash;note='Real HTTPX 0.28.1 plus synthetic project, neutral prompts and AGENTS; no named tool in prompts. Installed marketplace plugin disabled in all modes. Candidate modes use identical local copy of revised skill and local MCP with 5 tools; direct exposes them eagerly via omit_tools_from deferred/code_mode, deferred uses normal discovery. Control has no local skill and MCP disabled. Hooks disabled per session; original global config retained. Parallel sessions, shared cache. Marker pass requires manual review. No persistent cache requested.';runs=$results.ToArray()}
  [IO.File]::WriteAllText($dest,($report|ConvertTo-Json -Depth 12),$u)
}
try{
  for($i=0;$i -lt $cases.Count;$i++){
    $case=$cases[$i]
    foreach($j in 0..2){
      $mode=$modes[($i+$j)%3]
      "START $($case.id) $mode"
      $jobs+=Start-Job -ScriptBlock $worker -ArgumentList $exe,$old,$new,$case,$mode,$Model,$Effort,$Fixture
    }
    while($jobs.Count){
      foreach($job in @($jobs|Where-Object State -notin @('Running','NotStarted'))){
        $id=$job.Id;$r=Receive-Job -Job $job -ErrorAction Continue
        if($r){$r=@($r)[-1];$results.Add($r);'DONE '+($r|Select-Object case,mode,marker_pass,missing,elapsed_ms,usage,calls,command_calls,mcp_calls,mcp_success,mcp_tools,native_calls,skill_reads,mcp_errors,quota_error,answer|ConvertTo-Json -Depth 8 -Compress);SaveReport}
        else{"JOB_FAILED $id"}
        Remove-Job $job -Force;$jobs=@($jobs|Where-Object Id -ne $id)
      }
      if($jobs.Count){Start-Sleep -Milliseconds 700}
    }
    if($results|Where-Object quota_error){'STOPPED_QUOTA';break}
  }
}finally{
  foreach($job in $jobs){Stop-Job $job -ErrorAction SilentlyContinue;Remove-Job $job -Force -ErrorAction SilentlyContinue}
  $env:PATH=$oldPath
  SaveReport
  'REPORT '+$dest
  foreach($name in $before.Keys){'UNCHANGED '+$name+' '+((Get-FileHash -LiteralPath (Join-Path $homeDir $name)).Hash -eq $before[$name])}
}
