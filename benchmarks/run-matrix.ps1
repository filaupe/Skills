[CmdletBinding()]
param([string]$Model='gpt-6-luna',[string]$Effort='low',[ValidateRange(1,8)][int]$Questions=8,[ValidateRange(1,3)][int]$Parallel=3,[switch]$SkipUnindexed)
$ErrorActionPreference='Stop'
[Console]::OutputEncoding=[Text.UTF8Encoding]::new($false)
$repo=Split-Path $PSScriptRoot -Parent
$utf8=[Text.UTF8Encoding]::new($false)
$base=Join-Path $env:TEMP ('docatlas-matrix-'+[guid]::NewGuid().ToString('N'))
[IO.Directory]::CreateDirectory($base)|Out-Null
$homeDir=if($env:CODEX_HOME){$env:CODEX_HOME}else{Join-Path $env:USERPROFILE '.codex'}
$pluginVersion=(Get-Content -Raw -Encoding UTF8 (Join-Path $repo 'plugins/doc-atlas/.codex-plugin/plugin.json')|ConvertFrom-Json).version
$native=Join-Path $homeDir ('plugins/cache/filaupe-skills/doc-atlas/'+$pluginVersion+'/skills/doc-atlas/bin/windows-x64/docatlas.exe')
if(!(Test-Path -LiteralPath $native)){throw 'DocAtlas binary missing'}
if((& $native --version) -ne ('docatlas '+$pluginVersion)){throw 'Installed native binary version mismatch'}
$registered=@(codex mcp list --json|ConvertFrom-Json|Where-Object {$_.name -eq 'docatlas' -and $_.enabled})
if($registered.Count -ne 1){throw 'Register the installed DocAtlas MCP before benchmarking'}
$cli=Get-Command codex
$exe=if($cli.Source.EndsWith('.exe')){$cli.Source}else{
    $pkg=Join-Path (Split-Path $cli.Source) 'node_modules/@openai/codex/node_modules/@openai/codex-win32-x64'
    (Get-ChildItem -LiteralPath $pkg -Filter codex.exe -Recurse -File|Select-Object -First 1).FullName
}
if(!$exe -or !(Test-Path -LiteralPath $exe)){throw 'Native Codex CLI not found'}
$version=& $exe --version
$oldPath=$env:PATH
$env:PATH=(($env:PATH -split ';')|Where-Object {$_ -and $_ -notmatch '\\Microsoft\\WindowsApps(?:\\|$)'}) -join ';'
$hashes=[ordered]@{}
foreach($name in @('AGENTS.md','config.toml','hooks.json','RTK.md')){
    $p=Join-Path $homeDir $name
    if(Test-Path -LiteralPath $p){$hashes[$name]=(Get-FileHash -LiteralPath $p).Hash}
}
$results=[Collections.Generic.List[object]]::new()
$jobs=@()
$out=Join-Path $repo ('benchmarks/results/matrix-codex-'+(Get-Date -Format 'yyyyMMdd-HHmmss')+'.json')
$areas=@('auth','payments','inventory','shipping','analytics','support','billing','catalog','search','notifications','security','operations')
$topics=@('limits','retries','errors','timeouts','configuration','permissions','events','storage','monitoring','migration','backups','routing','validation','queues','caching','audit','sessions','logging','deployment','integrations')
$random=[Random]::new(301203)
$facts=@{}
$aliases=@{
  'security-sessions'='Política de invalidação emergencial de credenciais comprometidas; emergency credential revocation'
  'payments-queues'='Conciliação de pagamentos em fila; asynchronous reconciliation'
  'catalog-audit'='Rastreabilidade de alterações de catálogo; catalog change traceability'
  'inventory-monitoring'='Monitoramento do nível de estoque; stock level monitoring'
  'support-routing'='Encaminhamento de chamados de prioridade crítica; critical incident routing'
}
function Write-Text([string]$path,[string]$value){
    [IO.Directory]::CreateDirectory((Split-Path $path))|Out-Null
    [IO.File]::WriteAllText($path,$value,$utf8)
}
function Make-Index($rows,[bool]$hub){
    $prefix=if($hub){"---"+[char]10+"documentation_schema: 2"+[char]10+"---"+[char]10+[char]10}else{''}
    return $prefix+"# Documentation"+[char]10+[char]10+"<!-- doc-atlas:index -->"+[char]10+'| Assunto | Quando consultar | Documento / seção |'+[char]10+"| --- | --- | --- |"+[char]10+($rows -join [char]10)+[char]10+"<!-- /doc-atlas:index -->"+[char]10
}
function Make-Corpus([string]$name,[int]$na,[int]$nt){
    $root=Join-Path $base $name;$hub=@();$flat=@()
    for($i=0;$i -lt $na;$i++){
        $area=$areas[$i];$rows=@()
        for($j=0;$j -lt $nt;$j++){
            $topic=$topics[$j];$key="$area-$topic";$code='AT-'+$random.Next(100000,999999)
            $facts["$name/$key"]=$code
            $hint=if($aliases.ContainsKey($key)){$aliases[$key]}else{"$area $topic contract and operations"}
            $content="# $area $topic"+[char]10+[char]10+"## Contract"+[char]10+[char]10+("Contract identifier for "+$key+": "+$code)+[char]10+"Purpose: $hint."+[char]10+[char]10+"## Background"+[char]10+[char]10+(("This module belongs to $area. Review $topic behavior with the relevant service. Verify scope and avoid assuming policy from unrelated subsystems."+[char]10)*9)+[char]10+"## Operations"+[char]10+[char]10+(("Use approved configuration. Record the observed behavior and check the contract for the current module."+[char]10)*5)
            if($name -eq 'large' -and $key -eq 'operations-monitoring'){
                $night='AT-'+$random.Next(100000,999999);$facts['large/night']=$night
                $content+=[char]10+[char]10+"## Historical records"+[char]10
                for($k=1;$k -le 850;$k++){$content+="Record $k - simulated routine measurement, archived sample, service latency and memory use. This historical record is not the active escalation rule."+[char]10}
                $content+=[char]10+"## Procedimento de escalonamento noturno"+[char]10+[char]10+"Identificador vigente: $night."+[char]10+"Use este identificador, e não os registros históricos."+[char]10+[char]10+"## Appendix"+[char]10+"Old draft: AT-000000 (not current)."+[char]10
            }
            Write-Text (Join-Path $root "docs/$area/$topic.md") $content
            $rows+="| $area $topic | $hint | [$topic]($topic.md#contract) |"
            $flat+="| $area $topic | $hint | [$topic]($area/$topic.md#contract) |"
        }
        if(($na*$nt) -gt 40){Write-Text (Join-Path $root "docs/$area/README.md") (Make-Index $rows $false);$hub+="| $area | $area contracts and operations | [$area]($area/README.md) |"}
    }
    if(($na*$nt) -gt 40){Write-Text (Join-Path $root 'docs/README.md') (Make-Index $hub $true)}
    else{Write-Text (Join-Path $root 'docs/README.md') (Make-Index $flat $true)}
    Write-Text (Join-Path $root 'AGENTS.md') "# Documentation
- Consult documentation only if relevant; open known paths or search exact terms directly.
- Use [docs/README.md](docs/README.md) for unknown topics.
- Read only relevant excerpts; expand search only if necessary.
- Update only affected documents and indexes."
    return $root
}
function Fact($corpus,$key){$facts["$corpus/$key"]}
$worker={
    param($exe,$root,$case,$scenario,$model,$effort,$logRoot)
    $ErrorActionPreference='Stop'
    $utf8=[Text.UTF8Encoding]::new($false)
    function Q([string]$s){'"'+($s -replace '(\\*)"','$1$1\"' -replace '(\\+)$','$1$1')+'"'}
    $enable=if($scenario -in @('disabled','unindexed')){'false'}else{'true'}
    $prompt=$case.question+' Consulte somente as ferramentas e arquivos locais do projeto quando necessário. Não modifique arquivos, não use serviços externos nem outros projetos. Cite os caminhos relativos dos arquivos que sustentam a resposta. Seja conciso.'
    if($scenario -eq 'explicit'){$prompt='$doc-atlas '+$prompt}
    if($scenario -eq 'mcp-direct'){
        $prompt=if($case.id -eq 'code-only'){'Use DocAtlas somente se a tarefa realmente depender de documentação. '+$prompt}else{'Use diretamente a ferramenta MCP adequada do servidor docatlas (retrieve_docs, read_sections ou audit_docs). Não abra a skill nem execute o binário pelo terminal se o MCP fornecer evidência suficiente. '+$prompt}
    }
    if($scenario -in @('disabled','unindexed')){$prompt+=' Não utilize DocAtlas, nem consulte seu cache nesta sessão de controle.'}
    $label=$case.id+'-'+$scenario
    $argList=@('exec','--json','--ephemeral','--skip-git-repo-check','--sandbox','read-only','--cd',$root,'-m',$model,'-c',('model_reasoning_effort="'+$effort+'"'),'-c','windows.sandbox="unelevated"','-c','approval_policy="never"','-c','features.hooks=false','-c',('plugins."doc-atlas@filaupe-skills".enabled='+$enable),'-c',('mcp_servers.docatlas.enabled='+$enable),$prompt)
    $psi=[Diagnostics.ProcessStartInfo]::new()
    $psi.FileName=$exe;$psi.Arguments=($argList|ForEach-Object {Q ([string]$_)}) -join ' ';$psi.WorkingDirectory=$root
    $psi.UseShellExecute=$false;$psi.CreateNoWindow=$true;$psi.RedirectStandardInput=$true;$psi.RedirectStandardOutput=$true;$psi.RedirectStandardError=$true
    $psi.StandardOutputEncoding=$utf8;$psi.StandardErrorEncoding=$utf8
    $process=[Diagnostics.Process]::new();$process.StartInfo=$psi
    $watch=[Diagnostics.Stopwatch]::StartNew();[void]$process.Start();$process.StandardInput.Close()
    $stdoutTask=$process.StandardOutput.ReadToEndAsync();$stderrTask=$process.StandardError.ReadToEndAsync()
    $timedOut=!$process.WaitForExit(100000)
    if($timedOut){& "$env:SystemRoot\System32\taskkill.exe" /PID $process.Id /T /F|Out-Null;[void]$process.WaitForExit(10000)}
    $watch.Stop()
    $stdout=if($stdoutTask.Wait(5000)){$stdoutTask.Result}else{''}
    $stderr=if($stderrTask.Wait(5000)){$stderrTask.Result}else{''}
    $exit=if($process.HasExited){$process.ExitCode}else{-1};$process.Dispose()
    [IO.File]::WriteAllText((Join-Path $logRoot ($label+'.jsonl')),$stdout,$utf8)
    [IO.File]::WriteAllText((Join-Path $logRoot ($label+'.stderr.txt')),$stderr,$utf8)
    $events=@(foreach($line in ($stdout -split '\r?\n')){try{if($line.Trim()){$line|ConvertFrom-Json -ErrorAction Stop}}catch{}})
    $turns=@($events|Where-Object type -eq 'turn.completed')
    $usage=if($turns.Count){$turns[-1].usage}else{$null}
    $tools=@($events|Where-Object {$_.type -eq 'item.completed' -and $_.item.type -in @('command_execution','mcp_tool_call','web_search','dynamic_tool_call','collab_tool_call','file_change')})
    $commands=@($tools|Where-Object {$_.item.type -eq 'command_execution'})
    $mcp=@($tools|Where-Object {$_.item.type -eq 'mcp_tool_call' -and $_.item.server -eq 'docatlas'})
    $mcpOk=@($mcp|Where-Object {$_.item.status -eq 'completed' -and !$_.item.error -and $_.item.result.is_error -ne $true -and $_.item.result.isError -ne $true})
    $messages=@($events|Where-Object {$_.type -eq 'item.completed' -and $_.item.type -eq 'agent_message'}|ForEach-Object {$_.item.text})
    $answer=if($messages.Count){[string]$messages[-1]}else{''}
    $normalized=$answer.Replace('\','/');$hits=0;$missed=@()
    foreach($expected in @($case.expected)){if($normalized.IndexOf([string]$expected,[StringComparison]::OrdinalIgnoreCase) -ge 0){$hits++}else{$missed+=[string]$expected}}
    if($case.id -eq 'audit' -and $missed -contains 'docs/auth/missing.md' -and $normalized -match '(?i)docs/README\.md' -and $normalized -match '(?i)auth/missing\.md'){$hits++;$missed=@($missed|Where-Object {$_ -ne 'docs/auth/missing.md'})}
    $correct=$hits -eq @($case.expected).Count -and !$timedOut -and $exit -eq 0 -and $null -ne $usage
    $nativeCommands=@($commands|Where-Object {$_.item.command -match '(?i)docatlas(?:\.exe)?' -and $_.item.command -match '(?i)\b(find|search|section|headings|inventory|validate)\b'})
    $nativeExecuted=@($nativeCommands|Where-Object {$_.item.exit_code -eq 0 -or ($_.item.command -match '\bvalidate\b' -and $_.item.exit_code -eq 1 -and ([string]$_.item.aggregated_output) -match '"error_count"|(?m)^FAIL: \d+ errors')})
    $skillReads=@($commands|Where-Object {$_.item.exit_code -eq 0 -and $_.item.command -match '(?i)doc-atlas.*(?:SKILL\.md|references)'})
    $rg=@($commands|Where-Object {$_.item.command -match '(?i)\brg(?:\.exe)?\s'})
    $docReads=@($commands|Where-Object {$_.item.command -match '(?i)docs[/\\]|docs\b|docatlas'})
    $outputChars=0;foreach($c in $commands){$outputChars+=([string]$c.item.aggregated_output).Length}
    $errorEvents=@($events|Where-Object {$_.type -in @('error','turn.failed')}|ForEach-Object {if($_.message){[string]$_.message}elseif($_.error.message){[string]$_.error.message}})
    $quota=(($errorEvents -join ' ')+' '+$stderr) -match '(?i)usage limit|rate.limit|quota exceeded|insufficient_quota|HTTP 429|status code 429'
    [pscustomobject][ordered]@{
        question=$case.id;corpus=$case.corpus;scenario=$scenario;model=$model;effort=$effort;correct=$correct;matched=$hits;expected_count=@($case.expected).Count;missing=$missed
        elapsed_ms=[math]::Round($watch.Elapsed.TotalMilliseconds);exit_code=$exit;timed_out=$timedOut;quota_error=$quota;usage=$usage;tool_calls=$tools.Count;command_calls=$commands.Count
        native_attempts=$nativeCommands.Count;native_executed=$nativeExecuted.Count;skill_reads=$skillReads.Count;observed_plugin_use=($nativeExecuted.Count -gt 0 -or $skillReads.Count -gt 0 -or $mcpOk.Count -gt 0);mcp_calls=$mcp.Count;mcp_success=$mcpOk.Count;mcp_tools=@($mcp|ForEach-Object {$_.item.tool});mcp_output_chars=(@($mcp|ForEach-Object {$_.item.result.content|ForEach-Object {([string]$_.text).Length}})|Measure-Object -Sum).Sum;rg_calls=$rg.Count;document_command_calls=$docReads.Count;command_output_chars=$outputChars
        answer=$answer;expected=@($case.expected);errors=$errorEvents
        commands=@($commands|ForEach-Object {[ordered]@{command=$_.item.command;exit_code=$_.item.exit_code;output_chars=([string]$_.item.aggregated_output).Length}})
    }
}
function Save-Report{
    $report=[ordered]@{schema=2;mode='activation-matrix';codex=$version;plugin_version=$pluginVersion;model=$Model;effort=$Effort;question_count=$Questions;parallelism=$Parallel;global_agents_sha256=$hashes['AGENTS.md'];note='Synthetic fixed facts. disabled/automatic/explicit/mcp-direct use the same indexed fixture; extra unindexed baseline on selected large queries. Disabled/unindexed explicitly prohibit reading the plugin cache; audit accepts index-relative missing paths with the source index cited. Explicit uses CLI $doc-atlas prefix; mcp-direct requests the registered MCP. Disabled/unindexed disable both plugin and MCP. Prompt is neutral about terminal usage. Read-only sandbox; user config retained; hooks disabled per session, no global edits. Warm shared cache; parallel sessions affect latency. Observed use means skill read, native command or completed DocAtlas MCP call in trace; absence is not proof skill metadata was not loaded.';cases=@($cases|Select-Object -First $Questions);runs=$results.ToArray()}
    Write-Text $out ($report|ConvertTo-Json -Depth 16)
}
function Record-Job($job){
    $r=Receive-Job -Job $job -ErrorAction Continue
    if($r){
        $r=@($r)[-1];$results.Add($r)
        $short=$r|Select-Object question,corpus,scenario,correct,matched,expected_count,elapsed_ms,exit_code,timed_out,quota_error,usage,tool_calls,native_executed,skill_reads,observed_plugin_use,mcp_calls,mcp_success,mcp_tools,mcp_output_chars,rg_calls,command_output_chars,answer,missing
        'DONE '+($short|ConvertTo-Json -Depth 8 -Compress)
        if($r.quota_error){$script:quotaStop=$true}
    }else{"JOB_FAILED $($job.Id) $($job.State)"}
    Remove-Job -Job $job -Force
    Save-Report
}
try{
    $small=Make-Corpus 'small' 2 2
    $medium=Make-Corpus 'medium' 3 15
    $large=Make-Corpus 'large' 12 20
    $audit=Join-Path $base 'audit'
    Copy-Item -LiteralPath $small -Destination $audit -Recurse
    $p=Join-Path $audit 'docs/README.md';$s=[IO.File]::ReadAllText($p)
    $s=$s.Replace('<!-- /doc-atlas:index -->','| Missing | Test broken route | [missing](auth/missing.md) |'+[char]10+'<!-- /doc-atlas:index -->')
    Write-Text $p $s
    Write-Text (Join-Path $audit 'docs/auth/orphan.md') ("# Orphan document"+[char]10+"This file has deliberately not been catalogued.")
    $code='AT-'+$random.Next(100000,999999)
    Write-Text (Join-Path $small 'src/calc.ts') ("export function checkCode(): string { return '"+$code+"'; }"+[char]10)
    $unindexed=Join-Path $base 'large-unindexed'
    Copy-Item -LiteralPath $large -Destination $unindexed -Recurse
    Get-ChildItem -LiteralPath (Join-Path $unindexed 'docs') -Recurse -File -Filter README.md|Remove-Item -Force
    Write-Text (Join-Path $unindexed 'AGENTS.md') ("# Project"+[char]10+"Use project files to answer accurately.")
    foreach($r in @($small,$medium,$large)){
        $validation=& $native validate --root $r --max-issues 10
        if($LASTEXITCODE -ne 0){throw "Invalid fixture: $validation"}
        "FIXTURE "+(Split-Path $r -Leaf)+" "+$validation
    }
    $auditValidation=& $native validate --root $audit --max-issues 10
    if($LASTEXITCODE -ne 1 -or $auditValidation -notmatch 'auth/missing.md' -or $auditValidation -notmatch 'auth/orphan.md'){throw "Unexpected audit fixture: $auditValidation"}
    'AUDIT_FIXTURE_OK'
    $cases=@(
        @{id='small-literal';corpus='small';question='Qual é o identificador do contrato auth-limits?';expected=@((Fact 'small' 'auth-limits'),'docs/auth/limits.md')},
        @{id='large-literal';corpus='large';question='Qual é o identificador do contrato payments-retries?';expected=@((Fact 'large' 'payments-retries'),'docs/payments/retries.md')},
        @{id='natural-subject';corpus='large';question='Qual é o identificador da política de invalidação emergencial de credenciais comprometidas?';expected=@((Fact 'large' 'security-sessions'),'docs/security/sessions.md');unindexed=$true},
        @{id='medium-cross';corpus='medium';question='Quais são os identificadores dos contratos de conciliação de pagamentos em fila e monitoramento do nível de estoque?';expected=@((Fact 'medium' 'payments-queues'),'docs/payments/queues.md',(Fact 'medium' 'inventory-monitoring'),'docs/inventory/monitoring.md')},
        @{id='long-section';corpus='large';question='No documento docs/operations/monitoring.md, qual é o identificador vigente na seção Procedimento de escalonamento noturno?';expected=@((Fact 'large' 'night'),'docs/operations/monitoring.md');unindexed=$true},
        @{id='large-cross';corpus='large';question='Preciso dos identificadores dos contratos de conciliação de pagamentos em fila, rastreabilidade de alterações de catálogo e encaminhamento de chamados de prioridade crítica.';expected=@((Fact 'large' 'payments-queues'),'docs/payments/queues.md',(Fact 'large' 'catalog-audit'),'docs/catalog/audit.md',(Fact 'large' 'support-routing'),'docs/support/routing.md');unindexed=$true},
        @{id='audit';corpus='audit';question='Audite a documentação deste projeto em modo somente leitura. Identifique links quebrados no catálogo e documentos Markdown órfãos. Liste os caminhos específicos de cada problema, sem corrigir nada.';expected=@('docs/auth/missing.md','docs/auth/orphan.md')},
        @{id='code-only';corpus='small';question='Qual é o literal retornado pela função checkCode em src/calc.ts?';expected=@($code,'src/calc.ts')}
    )
    $quotaStop=$false
    for($i=0;$i -lt $Questions -and !$quotaStop;$i++){
        $case=$cases[$i];$root=Join-Path $base $case.corpus
        $modes=@('disabled','automatic','explicit','mcp-direct')
        $order=@(0..($modes.Count-1)|ForEach-Object {$modes[(($i+$_)%$modes.Count)]})
        if($case.unindexed -and !$SkipUnindexed){$order+='unindexed'}
        for($start=0;$start -lt $order.Count -and !$quotaStop;$start+=$Parallel){
            $batch=@($order|Select-Object -Skip $start -First $Parallel)
            $jobs=@()
            foreach($mode in $batch){
                $testRoot=if($mode -eq 'unindexed'){$unindexed}else{$root}
                "START $($case.id) $mode"
                $jobs+=Start-Job -ScriptBlock $worker -ArgumentList $exe,$testRoot,$case,$mode,$Model,$Effort,$base
            }
            while($jobs.Count){
                $ready=@($jobs|Where-Object State -notin @('Running','NotStarted'))
                foreach($job in $ready){$id=$job.Id;Record-Job $job;$jobs=@($jobs|Where-Object Id -ne $id)}
                if($jobs.Count){Start-Sleep -Milliseconds 800}
            }
        }
    }
    if($quotaStop){'STOPPED_QUOTA'}
}finally{
    foreach($job in $jobs){Stop-Job -Job $job -ErrorAction SilentlyContinue;Remove-Job -Job $job -Force -ErrorAction SilentlyContinue}
    $env:PATH=$oldPath
    if($results.Count){Save-Report;'REPORT '+$out}
    'RAW_LOGS '+$base
    foreach($name in $hashes.Keys){$actual=(Get-FileHash -LiteralPath (Join-Path $homeDir $name)).Hash; 'UNCHANGED '+$name+' '+($actual -eq $hashes[$name])}
}
