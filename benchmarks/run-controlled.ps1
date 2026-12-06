param(
    [string]$Model = 'gpt-6-luna',
    [ValidateSet('low','medium','high','xhigh')][string]$Effort = 'low',
    [ValidateRange(1,3)][int]$Questions = 3,
    [Parameter(Mandatory)][string]$Fixture
)
$ErrorActionPreference='Stop'
$repo=Split-Path $PSScriptRoot -Parent
$originalPath=$env:PATH
$env:PATH=(($env:PATH -split ';')|Where-Object {$_ -and $_ -notmatch '\\Microsoft\\WindowsApps(?:\\|$)'}) -join ';'
$utf8=[Text.UTF8Encoding]::new($false)
$base=Join-Path $env:TEMP ('docatlas-controlled-'+[guid]::NewGuid().ToString('N'))
[IO.Directory]::CreateDirectory($base)|Out-Null
$codexHome=if($env:CODEX_HOME){$env:CODEX_HOME}else{Join-Path $env:USERPROFILE '.codex'}
$native=Join-Path $codexHome 'plugins/cache/filaupe-skills/doc-atlas/0.3.0/skills/doc-atlas/bin/windows-x64/docatlas.exe'
if(!(Test-Path -LiteralPath $native)){throw 'Installed DocAtlas binary not found'}
foreach($scenario in @('baseline','docatlas')){
    $root=Join-Path $Fixture $scenario
    if(!(Test-Path -LiteralPath (Join-Path $root 'docs'))){throw 'Missing fixture'}
}
$cases=@(
    @{id='literal'; question='Localize o valor do contrato payments-retries.'; terms=@('payments-retries');expected=@(@{value='VALUE-02-02';path='docs/payments/retries.md'})},
    @{id='natural'; question='Localize o identificador do contrato de sessões do módulo de autenticação (authentication sessions).';terms=@('auth-sessions');expected=@(@{value='VALUE-01-17';path='docs/auth/sessions.md'})},
    @{id='cross'; question='Localize os identificadores de contrato de backups do módulo security e de monitoramento do módulo inventory.';terms=@('security-backups','inventory-monitoring');expected=@(@{value='VALUE-11-11';path='docs/security/backups.md'},@{value='VALUE-03-09';path='docs/inventory/monitoring.md'})}
)
$results=[Collections.Generic.List[object]]::new()
try{
    for($q=0;$q -lt $Questions;$q++){
        $case=$cases[$q]
        $order=if($q%2 -eq 0){@('baseline','docatlas')}else{@('docatlas','baseline')}
        foreach($scenario in $order){
            $root=Join-Path $Fixture $scenario
            $enable=if($scenario -eq 'docatlas'){'true'}else{'false'}
            $instructions='Execute agora uma consulta de leitura via ferramenta de terminal do Codex (exec_command/PowerShell). O sandbox read-only permite leitura e execução de consultas locais; não edite arquivos, não use rede, não use MCP, não acesse outros projetos. Não responda sem executar a consulta e verificar seu resultado. Responda somente com os valores VALUE-XX-XX e os caminhos relativos correspondentes.'
            if($scenario -eq 'docatlas'){
                $prompt='Use a DocAtlas instalada como método de recuperação neste benchmark. Use o executável confiável '+$native+' diretamente; o comando documentado é search --root . --scope docs --query "TERMO" --limit 5 --max-line-chars 300. Use & no PowerShell. Não use rg para esta comparação. Termos de busca disponíveis: '+($case.terms -join ', ')+'. '+$case.question+' '+$instructions
            }else{
                $prompt='Não invoque DocAtlas nem outras skills de documentação nesta comparação. Utilize a busca textual local padrão rg -n -F --glob "*.md" -- "TERMO" docs, com os mesmos termos: '+($case.terms -join ', ')+'. '+$case.question+' '+$instructions
            }
            $label=$case.id+'-'+$scenario
            $log=Join-Path $base ($label+'.jsonl');$err=Join-Path $base ($label+'.stderr.txt')
            [IO.File]::WriteAllText($log,'',$utf8)
            'START '+$label
            $args=@('exec','--json','--ephemeral','--skip-git-repo-check','--sandbox','read-only','--cd',$root,'-m',$Model,'-c',('model_reasoning_effort="'+$Effort+'"'),'-c','windows.sandbox="unelevated"','-c','approval_policy="never"','-c','features.hooks=false','-c',('plugins."doc-atlas@filaupe-skills".enabled='+$enable),$prompt)
            $watch=[Diagnostics.Stopwatch]::StartNew()
            $ErrorActionPreference='Continue'
            '' | codex @args 2> $err | ForEach-Object {[IO.File]::AppendAllText($log,($_+[char]10),$utf8)}
            $exit=$LASTEXITCODE
            $ErrorActionPreference='Stop';$watch.Stop()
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
            $nativeCommands=@($commands|Where-Object {$_.item.command -match '(?i)docatlas\.exe' -and $_.item.exit_code -eq 0})
            $rgCommands=@($commands|Where-Object {$_.item.command -match '(?i)\brg(?:\.exe)?\s' -and $_.item.exit_code -eq 0})
            $failed=@($commands|Where-Object {$_.item.exit_code -ne 0})
            $methodOk=if($scenario -eq 'docatlas'){$nativeCommands.Count -gt 0}else{$rgCommands.Count -gt 0 -and $nativeCommands.Count -eq 0}
            $result=[ordered]@{
                question=$case.id;scenario=$scenario;model=$Model;effort=$Effort;correct=$correct;method_ok=$methodOk;exit_code=$exit;elapsed_ms=[math]::Round($watch.Elapsed.TotalMilliseconds);usage=$usage;
                tool_calls=$tools.Count;command_calls=$commands.Count;native_successful_commands=$nativeCommands.Count;rg_successful_commands=$rgCommands.Count;failed_commands=$failed.Count;answer=$answer;
                commands=@($commands|ForEach-Object {[ordered]@{command=$_.item.command;exit_code=$_.item.exit_code;output_chars=([string]$_.item.aggregated_output).Length;failure=if($_.item.exit_code -ne 0){$o=[string]$_.item.aggregated_output;$o.Substring(0,[Math]::Min(500,$o.Length))}else{$null}}});
                errors=@($events|Where-Object {$_.type -in @('error','turn.failed')}|ForEach-Object {if($_.message){[string]$_.message}elseif($_.error.message){[string]$_.error.message}})
            }
            $results.Add([pscustomobject]$result)
            $result|ConvertTo-Json -Depth 10 -Compress|Write-Output
            [IO.File]::WriteAllText((Join-Path $base 'summary.json'),($results.ToArray()|ConvertTo-Json -Depth 12),$utf8)
            if($exit -ne 0 -or !$usage -or !$methodOk){throw "Method unavailable or run failed: $label; stopping to avoid unnecessary quota consumption."}
        }
    }
}finally{
    $env:PATH=$originalPath
    if($results.Count){
        $dest=Join-Path $repo ('benchmarks/results/controlled-codex-'+(Get-Date -Format 'yyyyMMdd-HHmmss')+'.json')
        $report=[ordered]@{schema=1;mode='controlled-live-codex';corpus_documents=240;questions=$Questions;model=$Model;effort=$Effort;note='Explicit local terminal commands, baseline rg on unindexed corpus vs installed DocAtlas native search on indexed corpus. Same terms/answers, user config retained, hooks disabled, read-only sandbox; alternate order. Not autonomous plugin activation.';runs=$results.ToArray()}
        [IO.File]::WriteAllText($dest,($report|ConvertTo-Json -Depth 12),$utf8)
        'SAVED '+$dest
    }
    'LOGS '+$base
}
