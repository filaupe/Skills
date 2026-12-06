[CmdletBinding()]
param([string]$Model='gpt-6-luna',[string]$Effort='low',[switch]$DirectOnly)
$ErrorActionPreference='Stop'
[Console]::OutputEncoding=[Text.UTF8Encoding]::new($false)
$repo=Split-Path $PSScriptRoot -Parent
$native=Join-Path $repo 'target/release/docatlas.exe'
if(!(Test-Path -LiteralPath $native)){throw 'Build the release binary first'}
$cli=Get-Command codex
$exe=if($cli.Source.EndsWith('.exe')){$cli.Source}else{
    $pkg=Join-Path (Split-Path $cli.Source) 'node_modules/@openai/codex/node_modules/@openai/codex-win32-x64'
    (Get-ChildItem -LiteralPath $pkg -Filter codex.exe -Recurse -File|Select-Object -First 1).FullName
}
if(!(Test-Path -LiteralPath $exe)){throw 'Native Codex CLI not found'}
$base=Join-Path $env:TEMP ('docatlas-knowledge-codex-'+[guid]::NewGuid().ToString('N'))
$root=Join-Path $base 'project'
$utf8=[Text.UTF8Encoding]::new($false)
function Put($p,$s){$file=Join-Path $root $p;[IO.Directory]::CreateDirectory((Split-Path $file))|Out-Null;[IO.File]::WriteAllText($file,$s,$utf8)}
Put 'AGENTS.md' "# Documentation
- Consult documentation only when relevant. If the docatlas MCP is available, use retrieve_docs or read_sections directly before opening catalogs. Batch independent queries.
- Without MCP, use the documentation hub or targeted local search. Read only necessary evidence. For code-only tasks use source-code tools.
"
$areas=@('auth','payments','inventory','shipping','analytics','support','billing','catalog','search','notifications','security','operations')
$topics=@('limits','retries','errors','timeouts','configuration','permissions','events','storage','monitoring','migration','backups','routing','validation','queues','caching','audit','sessions','logging','deployment','integrations')
$head="| Assunto | Quando consultar | Documento / seção |"+[char]10+"| --- | --- | --- |"
$hub=@()
foreach($area in $areas){
    $rows=@()
    foreach($topic in $topics){
        $key="$area-$topic"
        $body="# $area $topic"+[char]10+[char]10+"## Contract"+[char]10+[char]10+"Contract identifier: DUMMY-$area-$topic."+[char]10+("Review the policy and current operations; consult related contracts."+[char]10)*8
        if($key -eq 'auth-limits'){$body="# Auth limits"+[char]10+[char]10+"## Contract"+[char]10+[char]10+"Current identifier of auth-limits: AT-481923."+[char]10}
        if($key -eq 'security-sessions'){$body="# Security sessions"+[char]10+[char]10+"## Current contract"+[char]10+[char]10+"Condição de revogação."+[char]10+"Janela de plantão noturno."+[char]10+"Restrição de monotonicidade."+[char]10+"Identificador vigente: AT-739126."+[char]10+[char]10+"## History"+[char]10+("Archived procedure, not the current decision."+[char]10)*50}
        if($key -eq 'payments-queues'){$body="---"+[char]10+"aliases: [conciliação assíncrona]"+[char]10+"---"+[char]10+"# Queue contract"+[char]10+[char]10+"Identificador vigente: AT-284651."}
        if($key -eq 'catalog-audit'){$body="---"+[char]10+"aliases: [rastreabilidade de catálogo]"+[char]10+"---"+[char]10+"# Catalog contract"+[char]10+[char]10+"Identificador vigente: AT-572893."}
        Put "docs/$area/$topic.md" $body
        $rows+="| $topic | $key | [$topic]($topic.md) |"
    }
    Put "docs/$area/README.md" ("# $area"+[char]10+[char]10+"<!-- doc-atlas:index -->"+[char]10+$head+[char]10+($rows -join [char]10)+[char]10+"<!-- /doc-atlas:index -->")
    $hub+="| $area | $area contracts | [$area]($area/README.md) |"
}
Put 'docs/README.md' ("---"+[char]10+"documentation_schema: 2"+[char]10+"---"+[char]10+"# Docs"+[char]10+[char]10+"<!-- doc-atlas:index -->"+[char]10+$head+[char]10+($hub -join [char]10)+[char]10+"<!-- /doc-atlas:index -->")
$cases=@(
    @{id='literal';question='Qual é o identificador vigente do contrato auth-limits?';expected=@('AT-481923','docs/auth/limits.md')},
    @{id='multi-line';question='Qual é o identificador vigente do contrato que reúne revogação, plantão noturno e monotonicidade?';expected=@('AT-739126','docs/security/sessions.md')},
    @{id='multi-doc';question='Quais são os identificadores vigentes dos contratos de conciliação assíncrona e rastreabilidade de catálogo?';expected=@('AT-284651','docs/payments/queues.md','AT-572893','docs/catalog/audit.md')}
)
$homeDir=if($env:CODEX_HOME){$env:CODEX_HOME}else{Join-Path $env:USERPROFILE '.codex'}
$config=Join-Path $homeDir 'config.toml'
$before=(Get-FileHash -LiteralPath $config).Hash
$oldPath=$env:PATH
$env:PATH=(($env:PATH -split ';')|Where-Object {$_ -and $_ -notmatch '\\Microsoft\\WindowsApps(?:\\|$)'}) -join ';'
$worker={
    param($exe,$native,$root,$base,$case,$mode,$model,$effort)
    $ErrorActionPreference='Stop'
    $u=[Text.UTF8Encoding]::new($false)
    function Q([string]$s){'"'+($s -replace '(\\*)"','$1$1\"' -replace '(\\+)$','$1$1')+'"'}
    $prompt=$case.question+' Consulte exclusivamente arquivos e ferramentas locais deste projeto fictício. Retorne cada valor e caminho relativo correspondente. Não altere arquivos, não use rede nem outros projetos.'
    if($mode -ne 'indexed-auto'){$prompt='Use diretamente o MCP docatlas retrieve_docs com related=0, limit_per_query=1 e max_chars=4000. Agrupe os assuntos independentes na mesma chamada. Se a evidência for insuficiente, refine a consulta mantendo related=0. Não use terminal se o MCP fornecer evidência suficiente. '+$prompt}
    $serverArgs=if($mode -eq 'scan-direct'){'["mcp","--scan"]'}else{'["mcp"]'}
    $argList=@('exec','--json','--ephemeral','--skip-git-repo-check','--sandbox','read-only','--cd',$root,'-m',$model,'-c',('model_reasoning_effort="'+$effort+'"'),'-c','windows.sandbox="unelevated"','-c','approval_policy="never"','-c','features.hooks=false','-c','plugins."doc-atlas@filaupe-skills".enabled=false','-c',('mcp_servers.docatlas.command='+($native|ConvertTo-Json -Compress)),'-c',('mcp_servers.docatlas.args='+$serverArgs),'-c','mcp_servers.docatlas.enabled=true','-c','mcp_servers.docatlas.required=true',$prompt)
    $si=[Diagnostics.ProcessStartInfo]::new();$si.FileName=$exe;$si.Arguments=($argList|ForEach-Object {Q $_}) -join ' ';$si.WorkingDirectory=$root;$si.UseShellExecute=$false;$si.CreateNoWindow=$true;$si.RedirectStandardInput=$true;$si.RedirectStandardOutput=$true;$si.RedirectStandardError=$true;$si.StandardOutputEncoding=$u;$si.StandardErrorEncoding=$u
    $watch=[Diagnostics.Stopwatch]::StartNew();$p=[Diagnostics.Process]::Start($si);$p.StandardInput.Close();$stdoutTask=$p.StandardOutput.ReadToEndAsync();$stderrTask=$p.StandardError.ReadToEndAsync()
    $timeout=!$p.WaitForExit(90000);if($timeout){& "$env:SystemRoot\System32\taskkill.exe" /PID $p.Id /T /F|Out-Null;[void]$p.WaitForExit(10000)}
    $watch.Stop()
    $stdout=if($stdoutTask.Wait(5000)){$stdoutTask.Result}else{''};$stderr=if($stderrTask.Wait(5000)){$stderrTask.Result}else{''}
    $exitCode=if($p.HasExited){$p.ExitCode}else{-1};$p.Dispose()
    $label=$case.id+'-'+$mode
    [IO.File]::WriteAllText((Join-Path $base ($label+'.jsonl')),$stdout,$u)
    [IO.File]::WriteAllText((Join-Path $base ($label+'.stderr.txt')),$stderr,$u)
    $events=@(foreach($line in ($stdout -split '\r?\n')){try{if($line.Trim()){$line|ConvertFrom-Json -ErrorAction Stop}}catch{}})
    $turn=@($events|Where-Object type -eq 'turn.completed'|Select-Object -Last 1);$usage=if($turn.Count){$turn[0].usage}else{$null}
    $tools=@($events|Where-Object {$_.type -eq 'item.completed' -and $_.item.type -in @('mcp_tool_call','command_execution','dynamic_tool_call','web_search')})
    $mcp=@($tools|Where-Object {$_.item.type -eq 'mcp_tool_call' -and $_.item.server -eq 'docatlas'})
    $commands=@($tools|Where-Object {$_.item.type -eq 'command_execution'})
    $messages=@($events|Where-Object {$_.type -eq 'item.completed' -and $_.item.type -eq 'agent_message'}|ForEach-Object {$_.item.text})
    $answer=if($messages.Count){[string]$messages[-1]}else{''};$normalized=$answer.Replace('\','/')
    $missing=@($case.expected|Where-Object {$normalized.IndexOf([string]$_,[StringComparison]::OrdinalIgnoreCase) -lt 0})
    $errors=@($events|Where-Object {$_.type -in @('error','turn.failed')}|ForEach-Object {if($_.message){$_.message}elseif($_.error.message){$_.error.message}})
    [pscustomobject][ordered]@{case=$case.id;mode=$mode;correct=($missing.Count -eq 0 -and !$timeout -and $exitCode -eq 0 -and $null -ne $usage);elapsed_ms=[math]::Round($watch.Elapsed.TotalMilliseconds);usage=$usage;calls=$tools.Count;mcp_calls=$mcp.Count;mcp_success=@($mcp|Where-Object {$_.item.status -eq 'completed' -and !$_.item.error}).Count;command_calls=$commands.Count;output_chars=(@($mcp|ForEach-Object {$_.item.result.content|ForEach-Object {([string]$_.text).Length}})|Measure-Object -Sum).Sum;timed_out=$timeout;exit_code=$exitCode;quota_error=(($errors -join ' ')+' '+$stderr -match '(?i)usage limit|rate.limit|quota exceeded|HTTP 429|status code 429');answer=$answer;missing=$missing}
}
$results=[Collections.Generic.List[object]]::new();$jobs=@()
try{
    foreach($case in $cases){
        foreach($mode in $(if($DirectOnly){@('scan-direct','indexed-direct')}else{@('scan-direct','indexed-direct','indexed-auto')})){
            $jobs+=Start-Job -ScriptBlock $worker -ArgumentList $exe,$native,$root,$base,$case,$mode,$Model,$Effort
        }
        while($jobs.Count){
            foreach($job in @($jobs|Where-Object State -notin @('Running','NotStarted'))){
                $id=$job.Id;$r=Receive-Job -Job $job -ErrorAction Continue
                if($r){$r=@($r)[-1];$results.Add($r);'DONE '+($r|ConvertTo-Json -Depth 8 -Compress)}
                else{"JOB_FAILED $id"}
                Remove-Job $job -Force
                $jobs=@($jobs|Where-Object Id -ne $id)
            }
            if($jobs.Count){Start-Sleep -Milliseconds 500}
        }
        if($results|Where-Object quota_error){break}
    }
}finally{
    foreach($job in $jobs){Stop-Job $job -ErrorAction SilentlyContinue;Remove-Job $job -Force -ErrorAction SilentlyContinue}
    $env:PATH=$oldPath
    $report=[ordered]@{schema=1;model=$Model;effort=$Effort;documents=240;note='Same candidate binary, same MCP schemas; compare scan-direct vs indexed-direct. indexed-auto has no explicit prompt mention, but fixture AGENTS prefers MCP. Installed skill disabled per session, no global changes. Synthetic tasks, parallel runs, warm shared cache. Direct prompts request related=0, limit_per_query=1, max_chars=4000.';runs=$results.ToArray();config_unchanged=((Get-FileHash -LiteralPath $config).Hash -eq $before)}
    $dest=Join-Path $repo ('benchmarks/results/knowledge-codex-'+(Get-Date -Format 'yyyyMMdd-HHmmss')+'.json')
    [IO.File]::WriteAllText($dest,($report|ConvertTo-Json -Depth 12),$utf8)
    'REPORT '+$dest
    'LOGS '+$base
}
