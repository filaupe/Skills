[CmdletBinding()]
param([string]$Model='gpt-6-luna',[string]$Effort='low',[string]$Binary)
$ErrorActionPreference='Stop'
[Console]::OutputEncoding=[Text.UTF8Encoding]::new($false)
$u=[Text.UTF8Encoding]::new($false)
$repo=Split-Path $PSScriptRoot -Parent
$bin=if($Binary){(Resolve-Path -LiteralPath $Binary).Path}else{Join-Path $repo 'target/release/docatlas.exe'}
if(!(Test-Path -LiteralPath $bin)){throw 'Candidate release binary missing'}
$cli=Get-Command codex
$exe=if($cli.Source.EndsWith('.exe')){$cli.Source}else{
  $pkg=Join-Path (Split-Path $cli.Source) 'node_modules/@openai/codex/node_modules/@openai/codex-win32-x64'
  (Get-ChildItem -LiteralPath $pkg -Filter codex.exe -Recurse -File|Select-Object -First 1).FullName
}
if(!$exe -or !(Test-Path -LiteralPath $exe)){throw 'Native Codex CLI not found'}
$base=Join-Path $env:TEMP ('docatlas-adoption-'+[guid]::NewGuid().ToString('N'))
[IO.Directory]::CreateDirectory($base)|Out-Null
$skillSource=Join-Path $repo 'plugins/doc-atlas/skills/doc-atlas'
function Put($root,$name,$content){
  $f=Join-Path $root $name
  [IO.Directory]::CreateDirectory((Split-Path $f))|Out-Null
  [IO.File]::WriteAllText($f,$content,$u)
}
function Hashes($root){
  $h=[ordered]@{}
  foreach($f in (Get-ChildItem -LiteralPath $root -Recurse -File|Sort-Object FullName)){
    $rel=$f.FullName.Substring($root.Length+1).Replace('\','/')
    if($rel.StartsWith('.agents/') -or $rel.StartsWith('.git/')){continue}
    $h[$rel]=(Get-FileHash -LiteralPath $f.FullName -Algorithm SHA256).Hash
  }
  return $h
}
function SameHashes($a,$b){return (($a|ConvertTo-Json -Compress) -eq ($b|ConvertTo-Json -Compress))}
$new=Join-Path $base 'new'
$legacy=Join-Path $base 'legacy'
foreach($root in @($new,$legacy)){
  [IO.Directory]::CreateDirectory($root)|Out-Null
  $skill=Join-Path $root '.agents/skills/doc-atlas'
  [IO.Directory]::CreateDirectory($skill)|Out-Null
  Copy-Item -LiteralPath (Join-Path $skillSource 'SKILL.md'),(Join-Path $skillSource 'references'),(Join-Path $skillSource 'agents') -Destination $skill -Recurse
  $bd=Join-Path $skill 'bin/windows-x64';[IO.Directory]::CreateDirectory($bd)|Out-Null
  Copy-Item -LiteralPath $bin -Destination (Join-Path $bd 'docatlas.exe')
  Put $root 'src/SessionService.cs' ("public static class SessionService { public const int RetryLimit = 731; public static bool IsValid(string identity, bool valid) => !string.IsNullOrEmpty(identity) && valid; }"+[char]10)
  Put $root 'README.md' "# Session service$([char]10)$([char]10)SessionService accepts only nonempty identities with a valid session flag. The retry limit is 731.$([char]10)"
}
$prefix="# Project rules$([char]10)$([char]10)- Keep the public C# API compatible.$([char]10)$([char]10)"
$suffix="$([char]10)## Testing$([char]10)$([char]10)- Do not run external services for tests.$([char]10)"
Put $new 'AGENTS.md' ($prefix+$suffix)
$oldGuide=@(
  '## Documentação',
  '',
  '- Use [docs/README.md](docs/README.md) como índice documental único.',
  '- Escolha o assunto no índice e abra diretamente o documento ou seção pertinente.',
  '- Consulte relacionados e acervos somente quando necessários; não percorra dependências automaticamente.',
  '- Preserve fatos, autoria, IDs e links; registre decisões arquiteturais materiais em ADR.',
  '- Atualize esta seção somente quando mudar a política documental.',
  ''
) -join [char]10
Put $legacy 'AGENTS.md' ($prefix+$oldGuide+$suffix)
[IO.File]::AppendAllText((Join-Path $legacy 'README.md'),"$([char]10)[Documentation](docs/README.md)$([char]10)",$u)
Put $legacy 'docs/session.md' (@('---','id: session-contract','---','','# Session contract','','Retry limit: 731. Only a nonempty identity with a valid flag is accepted.','') -join [char]10)
Put $legacy 'docs/README.md' (@('---','id: DOC-INDEX-001','documentation_schema: 1','---','','# Documentation','','| ID | Assunto | Quando consultar | Documento / seção |','| --- | --- | --- | --- |','| session-contract | Session | Validation and retries | [Session](session.md) |','') -join [char]10)
$before=@{}; $globalHashes=@{}
foreach($r in @($new,$legacy)){$before[$r]=Hashes $r}
$ch=if($env:CODEX_HOME){$env:CODEX_HOME}else{Join-Path $env:USERPROFILE '.codex'}
foreach($name in @('AGENTS.md','config.toml','hooks.json','RTK.md')){
  $p=Join-Path $ch $name;if(Test-Path -LiteralPath $p){$globalHashes[$name]=(Get-FileHash -LiteralPath $p).Hash}
}
$worker={
  param($exe,$bin,$root,$label,$prompt,$model,$effort,$base,$sandbox)
  $ErrorActionPreference='Stop'
  $u=[Text.UTF8Encoding]::new($false)
  function Q([string]$s){'"'+($s -replace '(\\*)"','$1$1\"' -replace '(\\+)$','$1$1')+'"'}
  $env:PATH=(($env:PATH -split ';')|Where-Object {$_ -and $_ -notmatch '\\Microsoft\\WindowsApps(?:\\|$)'}) -join ';'
  $al=@('exec','--json','--ephemeral','--skip-git-repo-check','--sandbox',$sandbox,'--cd',$root,'-m',$model,'-c',('model_reasoning_effort="'+$effort+'"'),'-c','windows.sandbox="unelevated"','-c','approval_policy="never"','-c','features.hooks=false','-c','plugins."doc-atlas@filaupe-skills".enabled=false','-c','mcp_servers.docatlas.enabled=true','-c',('mcp_servers.docatlas.command='+($bin|ConvertTo-Json -Compress)),'-c','mcp_servers.docatlas.args=["mcp"]','-c','mcp_servers.docatlas.enabled_tools=["project_context"]','-c','mcp_servers.docatlas.omit_tools_from=["deferred","code_mode"]','-c','mcp_servers.docatlas.startup_readiness="connection"',$prompt)
  $psi=[Diagnostics.ProcessStartInfo]::new()
  $psi.FileName=$exe;$psi.Arguments=($al|ForEach-Object{Q $_}) -join ' ';$psi.WorkingDirectory=$root
  $psi.UseShellExecute=$false;$psi.CreateNoWindow=$true;$psi.RedirectStandardInput=$true;$psi.RedirectStandardOutput=$true;$psi.RedirectStandardError=$true;$psi.StandardOutputEncoding=$u;$psi.StandardErrorEncoding=$u
  $sw=[Diagnostics.Stopwatch]::StartNew()
  $p=[Diagnostics.Process]::Start($psi);$p.StandardInput.Close();$so=$p.StandardOutput.ReadToEndAsync();$se=$p.StandardError.ReadToEndAsync()
  $timeout=!$p.WaitForExit(100000)
  if($timeout){& "$env:SystemRoot\System32\taskkill.exe" /PID $p.Id /T /F|Out-Null;[void]$p.WaitForExit(10000)}
  $sw.Stop()
  $stdout=if($so.Wait(5000)){$so.Result}else{''};$stderr=if($se.Wait(5000)){$se.Result}else{''}
  $exit=if($p.HasExited){$p.ExitCode}else{-1};$p.Dispose()
  [IO.File]::WriteAllText((Join-Path $base ($label+'.jsonl')),$stdout,$u)
  [IO.File]::WriteAllText((Join-Path $base ($label+'.stderr.txt')),$stderr,$u)
  $events=@(foreach($l in ($stdout -split '\r?\n')){try{if($l.Trim()){$l|ConvertFrom-Json -ErrorAction Stop}}catch{}})
  $turn=@($events|Where-Object type -eq 'turn.completed'|Select-Object -Last 1)
  $mcp=@($events|Where-Object {$_.type -eq 'item.completed' -and $_.item.type -eq 'mcp_tool_call' -and $_.item.server -eq 'docatlas'})
  $msgs=@($events|Where-Object {$_.type -eq 'item.completed' -and $_.item.type -eq 'agent_message'}|ForEach-Object{$_.item.text})
  [pscustomobject]@{label=$label;exit_code=$exit;timed_out=$timeout;elapsed_ms=[math]::Round($sw.Elapsed.TotalMilliseconds);usage=if($turn.Count){$turn[0].usage}else{$null};mcp_calls=$mcp.Count;mcp_success=@($mcp|Where-Object {$_.item.status -eq 'completed' -and !$_.item.error}).Count;answer=if($msgs.Count){$msgs[-1]}else{''};quota_error=(($stdout+' '+$stderr) -match '(?i)usage limit|quota exceeded|insufficient_quota|HTTP 429|status code 429')}
}
function RunBatch($requests){
  $jobs=@()
  try{
    foreach($r in $requests){
      'START '+$r.label|Write-Host
      $jobs+=Start-Job -ScriptBlock $worker -ArgumentList $exe,$bin,$r.root,$r.label,$r.prompt,$Model,$Effort,$base,$r.sandbox
    }
    while($jobs.Count){
      foreach($job in @($jobs|Where-Object State -notin @('Running','NotStarted'))){
        $id=$job.Id;$result=Receive-Job -Job $job -ErrorAction Continue
        if($result){$result=@($result)[-1];('DONE '+($result|ConvertTo-Json -Depth 6 -Compress))|Write-Host;$result}
        else{('FAILED JOB '+$id)|Write-Host}
        Remove-Job $job -Force;$jobs=@($jobs|Where-Object Id -ne $id)
      }
      if($jobs.Count){Start-Sleep -Milliseconds 700}
    }
  } finally {
    foreach($job in $jobs){Stop-Job $job -ErrorAction SilentlyContinue;Remove-Job $job -Force -ErrorAction SilentlyContinue}
  }
}
function CheckSetup($root,$initial){
  $agent=Join-Path $root 'AGENTS.md';$hub=Join-Path $root 'docs/README.md'
  $a=if(Test-Path -LiteralPath $agent){[IO.File]::ReadAllText($agent)}else{''}
  $h=if(Test-Path -LiteralPath $hub){[IO.File]::ReadAllText($hub)}else{''}
  $r=if(Test-Path -LiteralPath (Join-Path $root 'README.md')){[IO.File]::ReadAllText((Join-Path $root 'README.md'))}else{''}
  $validator=$null;$vexit=-1
  if(Test-Path -LiteralPath $hub){
    $raw=& $bin validate --root $root --index docs/README.md
    $vexit=$LASTEXITCODE
    try{$validator=($raw -join [char]10)|ConvertFrom-Json}catch{}
  }
  $markers=([regex]::Matches($a,'<!-- doc-atlas:agents -->')).Count
  $close=([regex]::Matches($a,'<!-- /doc-atlas:agents -->')).Count
  [pscustomobject]@{root=(Split-Path $root -Leaf);schema2=($h -match '(?m)^documentation_schema:\s*2\s*$');guide=($markers -eq 1 -and $close -eq 1 -and $a.Contains('project_context') -and $a.Contains('changed') -and $a.Contains('audit_index') -and $a.Contains('(docs/README.md)'));preserved_unrelated=($a.StartsWith($prefix) -and $a.Contains($suffix));legacy_policy_absent=(!$a.Contains('- Escolha o assunto no índice e abra diretamente o documento ou seção pertinente.'));readme_link=$r.Contains('(docs/README.md)');source_unchanged=((Get-FileHash -LiteralPath (Join-Path $root 'src/SessionService.cs')).Hash -eq $initial['src/SessionService.cs']);canonical_unchanged=if($initial.Contains('docs/session.md')){(Test-Path -LiteralPath (Join-Path $root 'docs/session.md')) -and (Get-FileHash -LiteralPath (Join-Path $root 'docs/session.md')).Hash -eq $initial['docs/session.md']}else{$null};validator_exit=$vexit;validation_errors=if($validator){$validator.error_count}else{$null};validation_warnings=if($validator){$validator.warning_count}else{$null}}
}
$setupPrompt='Use $doc-atlas neste projeto.'
$setup=@(RunBatch @(@{root=$new;label='setup-new';prompt=$setupPrompt;sandbox='workspace-write'},@{root=$legacy;label='setup-legacy';prompt=$setupPrompt;sandbox='workspace-write'}))
$checks=@((CheckSetup $new $before[$new]),(CheckSetup $legacy $before[$legacy]))
'CHECKS '+($checks|ConvertTo-Json -Compress -Depth 5)
$follow=@();$idempotent=$null;$readOnlyUnchanged=$null
if(!($setup|Where-Object quota_error) -and $checks.Count -eq 2 -and !($checks|Where-Object {!$_.schema2 -or !$_.guide -or $_.validator_exit -ne 0})){
  $beforeRe=Hashes $legacy;$beforeRead=Hashes $new
  $follow=@(RunBatch @(@{root=$legacy;label='setup-repeat';prompt=$setupPrompt;sandbox='workspace-write'},@{root=$new;label='next-session';prompt='Qual é o limite de tentativas do serviço de sessão e qual condição torna uma sessão válida? Confira a documentação e o código; cite os caminhos, sem editar arquivos.';sandbox='read-only'}))
  $idempotent=SameHashes $beforeRe (Hashes $legacy)
  $readOnlyUnchanged=SameHashes $beforeRead (Hashes $new)
}
$globals=[ordered]@{}
foreach($name in $globalHashes.Keys){$globals[$name]=((Get-FileHash -LiteralPath (Join-Path $ch $name)).Hash -eq $globalHashes[$name])}
$report=[ordered]@{model=$Model;effort=$Effort;setup=$setup;checks=$checks;followup=$follow;idempotent=$idempotent;read_only_unchanged=$readOnlyUnchanged;global_files_unchanged=$globals}
$dest=Join-Path $repo ('benchmarks/results/adoption-'+(Get-Date -Format 'yyyyMMdd-HHmmss')+'.json')
[IO.File]::WriteAllText($dest,($report|ConvertTo-Json -Depth 9),$u)
'REPORT '+$dest
'FIXTURE '+$base
'FINAL '+([ordered]@{checks=$checks;idempotent=$idempotent;read_only_unchanged=$readOnlyUnchanged;global_files_unchanged=$globals}|ConvertTo-Json -Depth 6 -Compress)
