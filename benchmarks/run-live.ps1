param(
    [string]$Model = 'gpt-6-luna',
    [ValidateSet('low','medium','high','xhigh')][string]$Effort = 'low',
    [ValidateRange(1,3)][int]$Questions = 3
)
$ErrorActionPreference = 'Stop'
$repo = Split-Path $PSScriptRoot -Parent
$originalPath = $env:PATH
$env:PATH = (($env:PATH -split ';') | Where-Object { $_ -and $_ -notmatch '\\Microsoft\\WindowsApps(?:\\|$)' }) -join ';'
$utf8 = [Text.UTF8Encoding]::new($false)
$base = Join-Path $env:TEMP ('docatlas-live-' + [guid]::NewGuid().ToString('N'))
[IO.Directory]::CreateDirectory($base) | Out-Null
$resultsDir = Join-Path $repo 'benchmarks/results'
$codexHome = if ($env:CODEX_HOME) { $env:CODEX_HOME } else { Join-Path $env:USERPROFILE '.codex' }
$installed = Join-Path $codexHome 'plugins/cache/filaupe-skills/doc-atlas/0.3.0/skills/doc-atlas/bin/windows-x64/docatlas.exe'
if (!(Test-Path -LiteralPath $installed)) { throw 'Install DocAtlas 0.3.0 first.' }
$areas = @('auth','payments','inventory','shipping','analytics','support','billing','catalog','search','notifications','security','operations')
$topics = @('limits','retries','errors','timeouts','configuration','permissions','events','storage','monitoring','migration','backups','routing','validation','queues','caching','audit','sessions','logging','deployment','integrations')
function Write-Utf8($path,$content) {
    [IO.Directory]::CreateDirectory((Split-Path $path)) | Out-Null
    [IO.File]::WriteAllText($path,$content,$utf8)
}
function New-Index($rows,$schema) {
    $prefix = if ($schema) {"---"+[char]10+"documentation_schema: 2"+[char]10+"---"+[char]10+[char]10} else {''}
    return $prefix + "# Documentation"+[char]10+[char]10+"<!-- doc-atlas:index -->"+[char]10+"| Assunto | Quando consultar | Documento / seção |"+[char]10+"| --- | --- | --- |"+[char]10+($rows -join [char]10)+[char]10+"<!-- /doc-atlas:index -->"+[char]10
}
$cases = @(
    @{id='literal'; question='Qual o valor do contrato payments-retries?'; expected=@(@{value='VALUE-02-02';path='docs/payments/retries.md'})},
    @{id='natural'; question='Qual o valor contratual da política de expiração de sessões de autenticação?'; expected=@(@{value='VALUE-01-17';path='docs/auth/sessions.md'})},
    @{id='cross'; question='Quais os dois valores contratuais referentes a backups de segurança e monitoramento de estoque?'; expected=@(@{value='VALUE-11-11';path='docs/security/backups.md'},@{value='VALUE-03-09';path='docs/inventory/monitoring.md'})}
)
$results = [Collections.Generic.List[object]]::new()
$logPath = Join-Path $base 'summary.json'
try {
    foreach ($scenario in @('baseline','docatlas')) {
        $root=Join-Path $base $scenario
        $hubRows=@()
        for($i=0;$i -lt $areas.Count;$i++){
            $area=$areas[$i]; $rows=@()
            for($j=0;$j -lt $topics.Count;$j++){
                $topic=$topics[$j]; $key="$area-$topic"
                $value='VALUE-{0:D2}-{1:D2}' -f ($i+1),($j+1)
                $content="# $area $topic"+[char]10+[char]10+"## Contract"+[char]10+[char]10+("$key"+": $value")+[char]10+[char]10+"## Background"+[char]10+[char]10+(("This module belongs to $area. Review $topic behavior with the relevant service."+[char]10)*12)+[char]10+"## Operations"+[char]10+[char]10+(("Use approved configuration and verify expected behavior."+[char]10)*8)
                Write-Utf8 (Join-Path $root "docs/$area/$topic.md") $content
                $rows+= "| $area $topic | Find $key contract and operations | [$topic]($topic.md#contract) |"
            }
            if($scenario -eq 'docatlas'){
                Write-Utf8 (Join-Path $root "docs/$area/README.md") (New-Index $rows $false)
                $hubRows+="| $area | $area contracts and operations | [$area]($area/README.md) |"
            }
        }
        if($scenario -eq 'docatlas'){
            Write-Utf8 (Join-Path $root 'docs/README.md') (New-Index $hubRows $true)
            Write-Utf8 (Join-Path $root 'AGENTS.md') "# Documentation
- Consult documentation only when relevant; open known paths or search exact terms directly.
- Use [docs/README.md](docs/README.md) for unknown topics.
- Read only relevant excerpts; expand search only if necessary.
- Update only affected documents and indexes."
        }else{
            Write-Utf8 (Join-Path $root 'AGENTS.md') "# Project
Use the project files to answer accurately."
        }
    }
    $check= & $installed validate --root (Join-Path $base 'docatlas')
    if($LASTEXITCODE -ne 0){throw "Invalid fixture: $check"}
    Write-Output ('FIXTURE_OK '+$check)
    $source=($repo | ConvertTo-Json -Compress)
    for($q=0;$q -lt $Questions;$q++){
        $case=$cases[$q]
        $order=if($q%2 -eq 0){@('baseline','docatlas')}else{@('docatlas','baseline')}
        foreach($scenario in $order){
            $root=Join-Path $base $scenario
            $enable=if($scenario -eq 'docatlas'){'true'}else{'false'}
            $question=$case.question+' Consulte apenas o projeto sintético local. Responda com cada valor VALUE-XX-XX e o caminho relativo correspondente. Não altere arquivos. Não acesse serviços externos.'
            if($scenario -eq 'docatlas'){$question='Use a skill $doc-atlas para a consulta. '+$question}
            $label=$case.id+'-'+$scenario
            $log=Join-Path $base ($label+'.jsonl')
            $err=Join-Path $base ($label+'.stderr.txt')
            Write-Utf8 $log ''
            Write-Output ('START '+$label)
            $args=@('exec','--json','--ephemeral','--ignore-user-config','--skip-git-repo-check','--sandbox','read-only','--cd',$root,'-m',$Model,'-c',('model_reasoning_effort="'+$Effort+'"'),'-c','windows.sandbox="unelevated"','-c','approval_policy="never"','-c','features.hooks=false','-c','marketplaces.filaupe-skills.source_type="local"','-c',('marketplaces.filaupe-skills.source='+$source),'-c',('plugins."doc-atlas@filaupe-skills".enabled='+$enable),$question)
            $watch=[Diagnostics.Stopwatch]::StartNew()
            $ErrorActionPreference='Continue'
            '' | codex @args 2> $err | ForEach-Object {[IO.File]::AppendAllText($log,($_+[char]10),$utf8)}
            $exit=$LASTEXITCODE
            $ErrorActionPreference='Stop'
            $watch.Stop()
            $events=@(foreach($line in (Get-Content -LiteralPath $log -Encoding UTF8)){try{$line|ConvertFrom-Json -ErrorAction Stop}catch{}})
            $turns=@($events|Where-Object type -eq 'turn.completed')
            $usage=if($turns.Count){$turns[-1].usage}else{$null}
            $tools=@($events|Where-Object {$_.type -eq 'item.completed' -and $_.item.type -in @('command_execution','mcp_tool_call','web_search','dynamic_tool_call','collab_tool_call','file_change')})
            $commands=@($tools|Where-Object {$_.item.type -eq 'command_execution'})
            $msgs=@($events|Where-Object {$_.type -eq 'item.completed' -and $_.item.type -eq 'agent_message'}|ForEach-Object {$_.item.text})
            $answer=if($msgs.Count){$msgs[-1]}else{''}
            $normalized=$answer.Replace('\','/')
            $correct=$true
            foreach($expect in $case.expected){if(!$normalized.Contains($expect.value) -or !$normalized.Contains($expect.path)){$correct=$false}}
            $native=@($commands|Where-Object {$_.item.command -match '(?i)docatlas\.exe' -and $_.item.exit_code -eq 0})
            $skillReads=@($commands|Where-Object {$_.item.command -match 'doc-atlas.*(SKILL\.md|references)' -and $_.item.exit_code -eq 0})
            $badCommands=@($commands|Where-Object {$_.item.exit_code -ne 0})
            $result=[ordered]@{
                question=$case.id; scenario=$scenario; model=$Model; effort=$Effort; exit_code=$exit; correct=$correct;
                elapsed_ms=[math]::Round($watch.Elapsed.TotalMilliseconds); usage=$usage;
                tool_calls=$tools.Count; command_calls=$commands.Count; native_successful_commands=$native.Count; skill_reads=$skillReads.Count; failed_commands=$badCommands.Count; answer=$answer;
                commands=@($commands|ForEach-Object {[ordered]@{command=$_.item.command;exit_code=$_.item.exit_code;output_chars=([string]$_.item.aggregated_output).Length;failure=if($_.item.exit_code -ne 0){$o=[string]$_.item.aggregated_output;$o.Substring(0,[Math]::Min(300,$o.Length))}else{$null}}});
                errors=@($events|Where-Object {$_.type -in @('error','turn.failed')}|ForEach-Object {if($_.message){[string]$_.message}elseif($_.error.message){[string]$_.error.message}})
            }
            $results.Add([pscustomobject]$result)
            $result|ConvertTo-Json -Depth 10 -Compress|Write-Output
            Write-Utf8 $logPath (($results.ToArray())|ConvertTo-Json -Depth 10)
            if($exit -ne 0 -or !$usage){throw "Run failed or no usage reported: $label"}
            if($commands.Count -gt 0 -and $badCommands.Count -eq $commands.Count -and !$correct){throw "All commands failed: $label"}
        }
    }
}finally{
    $env:PATH=$originalPath
    if($results.Count){
        $dest=Join-Path $resultsDir ('live-codex-'+(Get-Date -Format 'yyyyMMdd-HHmmss')+'.json')
        $report=[ordered]@{schema=1; mode='live-codex'; corpus_documents=240; questions=$Questions; model=$Model; effort=$Effort; note='Synthetic same facts, different navigation; clean user config, hooks disabled, read-only sandbox, explicit skill in treatment; alternating order; no global changes.'; runs=$results.ToArray()}
        Write-Utf8 $dest ($report|ConvertTo-Json -Depth 12)
        Write-Output ('SAVED '+$dest)
    }
    Write-Output ('LOGS '+$base)
}
