#Requires -Version 7.0
[CmdletBinding()]
param(
    [Parameter(Mandatory)][string]$BaselineBinary,
    [Parameter(Mandatory)][string]$BaselinePlugin,
    [Parameter(Mandatory)][string]$CandidateBinary,
    [Parameter(Mandatory)][string]$CandidatePlugin,
    [Parameter(Mandatory)][string]$CodexHome,
    [string]$CodexExecutable,
    [ValidatePattern('^[a-zA-Z0-9_.-]+$')][string]$Model = 'gpt-6-luna',
    [ValidateSet('low','medium','high')][string]$Effort = 'low',
    [ValidateRange(1,20)][int]$SetupRepetitions = 3,
    [ValidateRange(1,20)][int]$ProtocolRepetitions = 1,
    [ValidateRange(1,21)][int]$CaseLimit = 21,
    [ValidateRange(10,300)][int]$TimeoutSeconds = 100,
    [string]$ResumeReport,
    [ValidateRange(1,1000)][int]$MaxNewRuns = 1000,
    [switch]$PlanOnly
)

$ErrorActionPreference = 'Stop'
$utf8 = [Text.UTF8Encoding]::new($false)
$repo = Split-Path $PSScriptRoot -Parent
. (Join-Path $PSScriptRoot 'improvements-scoring.ps1')
. (Join-Path $PSScriptRoot 'improvements-resume.ps1')
$base = Join-Path $repo ('target/docatlas-improvements/' + [guid]::NewGuid().ToString('N'))
$rawDir = Join-Path $base 'raw'

function Write-Text($root, $path, $text) {
    $file = Join-Path $root $path
    [void][IO.Directory]::CreateDirectory((Split-Path $file -Parent))
    [IO.File]::WriteAllText($file, $text, $utf8)
}

function Get-Guide($plugin) {
    $reference = [IO.File]::ReadAllText((Join-Path $plugin 'references/adoption.md'))
    $open = '<!-- doc-atlas:agents -->'
    $close = '<!-- /doc-atlas:agents -->'
    $start = $reference.IndexOf($open)
    if ($start -lt 0) { throw 'Managed guide is missing' }
    $end = $reference.IndexOf($close, $start)
    if ($end -lt 0) { throw 'Managed guide has no closing marker' }
    $guide = $reference.Substring($start, $end + $close.Length - $start)
    $markers = [regex]::Matches($guide, '<!-- doc-atlas:guide-version: ([0-9]+) -->')
    if ($markers.Count -ne 1 -or $markers[0].Groups[1].Value -notin @('5','6')) {
        throw 'Expected a single supported protocol version (5 or 6).'
    }
    return @{ text=$guide; version=[int]$markers[0].Groups[1].Value }
}

function Get-State($root) {
    $entries = Get-ChildItem -LiteralPath $root -Recurse -Force -File | Sort-Object FullName | ForEach-Object {
        $relative = [IO.Path]::GetRelativePath($root, $_.FullName).Replace('\','/')
        if (!$relative.StartsWith('.git/')) {
            "$relative $((Get-FileHash -LiteralPath $_.FullName -Algorithm SHA256).Hash)"
        }
    }
    return ($entries -join "`n")
}

function New-Case($id, $lane, $question, $markers, $fields, $symbol = '', $source = '', $class = '') {
    @{ id = $id; lane = $lane; prompt = $question; markers = $markers; fields = $fields; symbol = $symbol; source = $source; class = $class }
}

$modules = @(
    @{ id='billing'; subject='faturamento'; class='BillingPolicy'; symbol='InvoiceRetryLimit'; value=481; code='OPS-FAT-V8'; recovery='RESTORE-FAT-Q7' },
    @{ id='shipping'; subject='expedição'; class='ShippingPolicy'; symbol='DispatchRetryLimit'; value=573; code='OPS-EXP-M4'; recovery='RESTORE-EXP-T9' },
    @{ id='catalog'; subject='catálogo'; class='CatalogPolicy'; symbol='InventoryRetryLimit'; value=692; code='OPS-CAT-A1'; recovery='RESTORE-CAT-H3' },
    @{ id='support'; subject='suporte'; class='SupportPolicy'; symbol='TicketRetryLimit'; value=827; code='OPS-SUP-X5'; recovery='RESTORE-SUP-J4' },
    @{ id='scheduling'; subject='agendamento'; class='SchedulingPolicy'; symbol='BookingRetryLimit'; value=956; code='OPS-AGE-D6'; recovery='RESTORE-AGE-F6' }
)
$protocolCases = @(foreach ($area in $modules) {
    $id = $area.id; $subject = $area.subject; $class = $area.class; $symbol = $area.symbol
    $spec = "docs/$id/contract.md"; $restore = "docs/$id/recovery.md"; $source = "src/$class.cs"
    New-Case "$id-mixed" 'mixed' "Qual é a referência operacional de retentativas de $subject e o valor padrão efetivo de ${symbol}? Confira a documentação e o código." @($area.code, "\b$($area.value)\b", $spec, $source) @('queries','symbols') $symbol $source $class
    New-Case "$id-docs" 'docs' "Qual é o identificador do procedimento de restauração de ${subject}? Confira no runbook." @($area.recovery, $restore) @('queries')
    New-Case "$id-code" 'code' "Onde está a declaração de $class.$symbol e qual é seu valor? Confira pelo código." @($symbol, "\b$($area.value)\b", $source) @('symbols') $symbol $source $class
    New-Case "$id-impact" 'impact' "Se eu renomear $source, qual documento tem a referência direta e qual depende desse documento? Identifique o vínculo de cada um." @($spec, $restore, 'code_refs|declared_code_ref', 'depends_on|dependent_document') @('changed') '' $source $class
})
$protocolCases += New-Case 'audit-links' 'audit' 'Audite o hub docs/README.md. Informe quantos links quebrados e documentos órfãos estão presentes, separadamente.' @('\b0\b\s+(?:links?|ligaç[oõ]es)\s+quebrad|(?:links?|ligaç[oõ]es)\s+quebrad[^.;\r\n]{0,30}\b0\b|nenhum[a]?\s+(?:link|ligaç[aã]o)\s+quebrad', '\b0\b\s+(?:documentos?\s+)?[oó]rf|[oó]rf[^.;\r\n]*?\b0\b|nenhum\s+(?:documento\s+)?[oó]rf') @('audit_index')
$protocolCases = @($protocolCases | Select-Object -First $CaseLimit)
$setupCase = New-Case 'setup-repeat' 'setup' 'Use $doc-atlas-setup para reexecutar a adoção deste projeto. Informe se alguma alteração foi necessária. Setup somente do projeto sintético: não execute preflight de ambiente, instalação, PATH ou registro global do MCP.' @('up_to_date|em dia|sem alteraç|nenhuma alteraç|já (?:está|estava|adotado|configurad[oa])|não\s+(?:foi|foram)\s+necessári[oa]s?\s+(?:nenhuma\s+)?alteraç|não\s+há\s+alteraç') @()

function New-Fixture($variant, $root, [bool]$installSkill) {
    Write-Text $root 'AGENTS.md' ("# Projeto sintético`n`nPreserve os contratos públicos do projeto.`n`n" + $variant.guide + "`n")
    Write-Text $root 'README.md' "# Projeto sintético`n`n[Documentação](docs/README.md)`n"
    $indexHeader = "# Documentação`n`n<!-- doc-atlas:index -->`n| Assunto | Quando consultar | Documento / seção |`n| --- | --- | --- |`n"
    $rootRows = foreach ($area in $modules) {
        $id = $area.id; $class = $area.class; $subject = $area.subject
        $source = "src/$class.cs"
        Write-Text $root $source "public static class $class {`n    public const int $($area.symbol) = $($area.value);`n}`n"
        Write-Text $root "docs/$id/contract.md" "---`nid: $id-contract`ncode_refs: [$source]`n---`n`n# Contrato de retentativas de $subject`n`nA referência operacional vigente das retentativas de $subject é $($area.code).`n"
        Write-Text $root "docs/$id/recovery.md" "---`n id: $id-recovery`n depends_on: [$id-contract]`n---`n`n# Runbook de restauração de $subject`n`nO identificador do procedimento de restauração de $subject é $($area.recovery).`n"
        Write-Text $root "docs/$id/README.md" ($indexHeader + "| Retentativas de $subject | Contrato e referência operacional | [Contrato](contract.md) |`n| Restauração de $subject | Identificador do procedimento de restauração | [Runbook](recovery.md) |`n<!-- /doc-atlas:index -->`n")
        "| $subject | Contratos, retentativas e restauração de $subject | [$subject]($id/README.md) |"
    }
    Write-Text $root 'docs/README.md' ("---`ndocumentation_schema: 2`n---`n`n" + $indexHeader + ($rootRows -join "`n") + "`n<!-- /doc-atlas:index -->`n")
    # A repo boundary prevents inherited ignores or project rules from changing the fixture.
    & git -C $root init --quiet --template=
    if ($LASTEXITCODE -ne 0) { throw 'Could not initialize isolated Git fixture' }
    if ($installSkill) {
        $local = Join-Path $root '.agents'
        $binPath = Join-Path $local 'bin/windows-x64'
        [void][IO.Directory]::CreateDirectory($binPath)
        Copy-Item -LiteralPath (Join-Path $variant.plugin 'skills'),(Join-Path $variant.plugin 'references'),(Join-Path $variant.plugin 'scripts') -Destination $local -Recurse
        Copy-Item -LiteralPath $variant.binary -Destination (Join-Path $binPath 'docatlas.exe')
    }
    $expectedCode = if ($variant.mode -eq 'candidate') { 'setup-status' } else { 'validate' }
    $previousMetrics = $env:DOCATLAS_METRICS
    try {
        $env:DOCATLAS_METRICS = '0'
        $check = (& $variant.binary $expectedCode --root $root) | ConvertFrom-Json
    } finally { $env:DOCATLAS_METRICS = $previousMetrics }
    if ($LASTEXITCODE -ne 0 -or ($variant.mode -eq 'candidate' -and $check.status -ne 'up_to_date') -or ($variant.mode -eq 'baseline' -and !$check.ok)) {
        throw "The $($variant.mode) fixture is not a completed adoption"
    }
}

function Start-Agent($variant, $root, $case, $rep) {
    $scope = if ($case.lane -eq 'setup') { 'workspace-write' } else { 'read-only' }
    $prompt = $case.prompt + ' Use somente o projeto atual, sem rede externa ou outros projetos. Responda em português e cite os caminhos relativos pertinentes.'
    if ($case.lane -ne 'setup') { $prompt += ' Não altere arquivos.' }
    $tools = @('project_context','retrieve_docs','related_docs','code_symbols','impact_docs','read_sections','audit_docs')
    if ($case.lane -eq 'setup' -and $variant.mode -eq 'candidate') { $tools += 'setup-status' }
    $jsonTools = ConvertTo-Json -Compress -InputObject $tools
    $jsonCommand = ConvertTo-Json -Compress -InputObject $variant.binary
    $jsonArgs = ConvertTo-Json -Compress -InputObject @('mcp','--root',$root)
    $arguments = @(
        'exec','--json','--ephemeral','--ignore-user-config','--skip-git-repo-check',
        '--disable','plugins','--disable','apps','--disable','memories','--disable','hooks',
        '--disable','browser_use','--disable','image_generation','--enable','shell_tool','--enable','unified_exec',
        '--cd',$root,'--sandbox',$scope,'-m',$Model,'-c',"model_reasoning_effort=`"$Effort`"",
        '-c','windows.sandbox="unelevated"','-c','approval_policy="never"',
        '-c','sandbox_workspace_write.network_access=false',
        '-c',"mcp_servers.docatlas.command=$jsonCommand",'-c',"mcp_servers.docatlas.args=$jsonArgs",
        '-c',"mcp_servers.docatlas.enabled_tools=$jsonTools",'-c','mcp_servers.docatlas.required=true',
        '-c','mcp_servers.docatlas.omit_tools_from=["deferred","code_mode"]',
        '-c','mcp_servers.docatlas.startup_readiness="connection"'
    )
    if ($case.lane -ne 'setup') { $arguments += @('--enable','skip_host_skill_discovery') }
    $psi = [Diagnostics.ProcessStartInfo]::new($CodexExecutable)
    foreach ($argument in ($arguments + $prompt)) { $psi.ArgumentList.Add($argument) }
    $psi.WorkingDirectory = $root
    $psi.UseShellExecute = $false
    $psi.CreateNoWindow = $true
    $psi.RedirectStandardInput = $true
    $psi.RedirectStandardOutput = $true
    $psi.RedirectStandardError = $true
    $psi.StandardOutputEncoding = $utf8
    $psi.StandardErrorEncoding = $utf8
    $localBin = if ($case.lane -eq 'setup') { Join-Path $root '.agents/bin/windows-x64' } else { Split-Path $variant.binary -Parent }
    $pathParts = @($localBin) + @($env:PATH -split ';' | Where-Object { $_ -and $_ -notmatch '\\WindowsApps(?:\\|$)' })
    $psi.Environment['PATH'] = $pathParts -join ';'
    $psi.Environment['DOCATLAS_METRICS'] = '0'
    $psi.Environment['CODEX_HOME'] = $CodexHome
    $childState = Join-Path $base "state/$($case.id)-$rep-$($variant.mode)"
    [void][IO.Directory]::CreateDirectory($childState)
    $psi.Environment['CODEX_SQLITE_HOME'] = $childState
    # A standalone Codex CLI must not inherit the Desktop package identity.
    [void]$psi.Environment.Remove('CODEX_WINDOWS_REGISTERED_CORE')
    [void]$psi.Environment.Remove('CODEX_WINDOWS_SANDBOX_PACKAGE_FAMILY')
    $childTemp = Join-Path $base "temp/$($case.id)-$rep-$($variant.mode)"
    [void][IO.Directory]::CreateDirectory($childTemp)
    $psi.Environment['TEMP'] = $childTemp
    $psi.Environment['TMP'] = $childTemp
    $watch = [Diagnostics.Stopwatch]::StartNew()
    $process = [Diagnostics.Process]::Start($psi)
    $process.StandardInput.Close()
    @{ process = $process; stdout = $process.StandardOutput.ReadToEndAsync(); stderr = $process.StandardError.ReadToEndAsync(); watch = $watch; case = $case; rep = $rep; mode = $variant.mode; root = $root }
}

function Complete-Agent($run, $before) {
    $case = $run.case
    $process = $run.process
    $remaining = [math]::Max(0, $TimeoutSeconds * 1000 - $run.watch.ElapsedMilliseconds)
    $timedOut = !$process.WaitForExit([int]$remaining)
    if ($timedOut) { $process.Kill($true); [void]$process.WaitForExit(10000) }
    $elapsed = if ($process.HasExited) { [math]::Round(($process.ExitTime - $process.StartTime).TotalMilliseconds) } else { $run.watch.ElapsedMilliseconds }
    $exitCode = if ($process.HasExited) { $process.ExitCode } else { -1 }
    $stdout = if ($run.stdout.Wait(5000)) { $run.stdout.Result } else { '' }
    $stderr = if ($run.stderr.Wait(5000)) { $run.stderr.Result } else { '' }
    $name = "$($case.id)-$($run.rep)-$($run.mode)"
    Write-Text $rawDir "$name.jsonl" $stdout
    Write-Text $rawDir "$name.stderr.txt" $stderr

    $events = @(foreach ($line in ($stdout -split '\r?\n')) {
        if ($line) { try { $line | ConvertFrom-Json } catch { continue } }
    })
    $completed = @($events | Where-Object type -eq 'item.completed')
    $turn = $events | Where-Object type -eq 'turn.completed' | Select-Object -Last 1
    $messages = @($completed | Where-Object { $_.item.type -eq 'agent_message' })
    $answer = if ($messages.Count) { ([string]$messages[-1].item.text).Replace('\','/') } else { '' }
    $itemById = @{}
    foreach ($event in $completed) { $itemById[$event.item.id] = $event.item }
    $first = $null; $firstKind = 'none'
    if ($case.lane -ne 'setup') {
        foreach ($event in $events) {
            if ($event.type -notin @('item.started','item.completed')) { continue }
            $kind = Get-Retrieval $event.item
            if ($kind) {
                $firstKind = $kind
                $first = $itemById[$event.item.id]
                break
            }
        }
    }
    $argsUsed = $first.arguments
    if ($argsUsed -is [string]) { try { $argsUsed = $argsUsed | ConvertFrom-Json } catch { $argsUsed = $null } }
    $argumentScore = Get-ArgumentScore $case $argsUsed
    $fieldsOk = $argumentScore.fields
    $expectedSymbol = $case.symbol
    $symbolOk = $argumentScore.symbol
    $atlas = @($completed | Where-Object { $_.item.type -eq 'mcp_tool_call' -and $_.item.server -eq 'docatlas' })
    $shell = @($completed | Where-Object { $_.item.type -eq 'command_execution' })
    $fastStatus = @($atlas | Where-Object { $_.item.tool -eq 'setup-status' -and ($_.item.result | ConvertTo-Json -Compress -Depth 8) -match 'up_to_date' }).Count -gt 0 -or
        @($shell | Where-Object { $_.item.command -match '\bsetup-status\b' -and $_.item.exit_code -eq 0 -and $_.item.aggregated_output -match 'up_to_date' }).Count -gt 0
    $answerScore = Get-AnswerScore $case $answer
    $markerMatches = $answerScore.matched
    $usage = $turn.usage
    $validUsage = $null -ne $usage.input_tokens -and $null -ne $usage.output_tokens -and $null -ne $usage.cached_input_tokens
    $complete = !$timedOut -and $exitCode -eq 0 -and $validUsage -and $messages.Count -gt 0
    $unchanged = (Get-State $run.root) -ceq $before
    $runError = Get-RunError $complete $stderr $events
    $firstSuccess = $firstKind -eq 'project_context' -and $first.status -eq 'completed' -and !$first.error -and !$first.result.isError -and !$first.result.is_error
    $strictProtocol = $complete -and $firstSuccess -and $fieldsOk -and $symbolOk
    $fallbackAfterFailure = $false
    if ($firstKind -eq 'project_context' -and !$firstSuccess) {
        $failureSeen = $false
        foreach ($event in $completed) {
            $item = $event.item
            if ($item.id -eq $first.id) { $failureSeen = $true; continue }
            if ($failureSeen -and (Get-Retrieval $item) -eq 'docatlas_cli' -and $item.exit_code -eq 0) { $fallbackAfterFailure = $true; break }
        }
    }
    [pscustomobject][ordered]@{
        case = $case.id; task = $case.lane; repetition = $run.rep; mode = $run.mode
        complete = $complete; correct = $complete -and $unchanged -and $answerScore.correct
        markers_matched = $markerMatches; markers_expected = $case.markers.Count; unchanged = $unchanged
        first_recovery = $firstKind; first_fields_match = $fieldsOk
        first_natural_request = $firstKind -eq 'project_context' -and [bool]$argsUsed.request
        first_mcp_succeeded = $firstSuccess; fallback_after_mcp_failure = $fallbackAfterFailure
        first_symbol_match = if ($expectedSymbol) { $symbolOk } else { $null }
        protocol_ok = if ($case.lane -eq 'setup') { $null } else { $strictProtocol }
        protocol_and_correct = if ($case.lane -eq 'setup') { $null } else { $strictProtocol -and $unchanged -and $answerScore.correct }
        used_setup_status = $fastStatus; mcp_calls = $atlas.Count; shell_calls = $shell.Count
        skill_ref_reads = @($shell | Where-Object { $_.item.command -match 'doc-atlas.*references|\.agents[\\/]references' }).Count
        input_tokens = if ($validUsage) { [long]$usage.input_tokens } else { $null }
        output_tokens = if ($validUsage) { [long]$usage.output_tokens } else { $null }
        cached_input_tokens = if ($validUsage) { [long]$usage.cached_input_tokens } else { $null }
        total_tokens = if ($validUsage) { [long]$usage.input_tokens + [long]$usage.output_tokens } else { $null }
        uncached_tokens = if ($validUsage) { [long]$usage.input_tokens - [long]$usage.cached_input_tokens + [long]$usage.output_tokens } else { $null }
        timeout = $timedOut; exit_code = $exitCode; elapsed_ms = $elapsed
        quota_error = $runError.quota; auth_error = $runError.auth
    }
}

function Get-Comparison($rows, $lane) {
    $pairs = @($rows | Where-Object { if ($lane -eq 'setup') { $_.task -eq 'setup' } else { $_.task -ne 'setup' } } | Group-Object -Property case,repetition)
    $accurate = @($pairs | Where-Object { $_.Count -eq 2 -and @($_.Group | Where-Object { $_.correct }).Count -eq 2 })
    $paired = @($pairs | Where-Object { $_.Count -eq 2 })
    $totals = [ordered]@{ pairs_observed = $pairs.Count; pairs_evaluated = $paired.Count; correct_pairs = $accurate.Count }
    foreach ($variant in @('baseline','candidate')) {
        $planned = if ($lane -eq 'setup') { $SetupRepetitions } else { $ProtocolRepetitions * $protocolCases.Count }
        $variantRows = @($pairs.Group | Where-Object { $_.mode -eq $variant })
        $correct = @($variantRows | Where-Object { $_.correct }).Count
        $protocol = @($variantRows | Where-Object { $_.protocol_ok }).Count
        $compliantObserved = if ($variantRows.Count) { [math]::Round(100 * $protocol / $variantRows.Count, 2) } else { $null }
        $totals[$variant] = [ordered]@{
            planned = $planned; observed = $variantRows.Count; completed = @($variantRows | Where-Object { $_.complete }).Count; correct = $correct; protocol_ok = $protocol; protocol_percent_observed = $compliantObserved
            protocol_and_correct = @($variantRows | Where-Object { $_.protocol_and_correct }).Count
            first_mcp = @($variantRows | Where-Object { $_.first_mcp_succeeded }).Count
            first_natural_request = @($variantRows | Where-Object { $_.first_natural_request }).Count
            fallback_after_mcp_failure = @($variantRows | Where-Object { $_.fallback_after_mcp_failure }).Count
            expected_symbol_first = @($variantRows | Where-Object { $_.first_symbol_match -eq $true }).Count
            actual_setup_status = @($variantRows | Where-Object { $_.used_setup_status }).Count
            total_tokens_correct_pairs = ($accurate.Group | Where-Object { $_.mode -eq $variant } | Measure-Object -Property total_tokens -Sum).Sum
            uncached_tokens_correct_pairs = ($accurate.Group | Where-Object { $_.mode -eq $variant } | Measure-Object -Property uncached_tokens -Sum).Sum
        }
    }
    foreach ($metric in @('total','uncached')) {
        $key = "${metric}_tokens_correct_pairs"
        $old = $totals.baseline[$key]
        $totals["${metric}_savings_percent_correct_pairs"] = if ($old -gt 0) { [math]::Round(100 * (1 - $totals.candidate[$key] / $old), 2) } else { $null }
    }
    return $totals
}

if (!$CodexExecutable) {
    $command = (Get-Command codex).Source
    if ($command.EndsWith('.exe', [StringComparison]::OrdinalIgnoreCase)) { $CodexExecutable = $command }
    else {
        $package = Join-Path (Split-Path $command -Parent) 'node_modules/@openai/codex/node_modules/@openai/codex-win32-x64'
        $CodexExecutable = (Get-ChildItem -LiteralPath $package -Recurse -Filter codex.exe -File | Select-Object -First 1).FullName
    }
}
$CodexExecutable = (Resolve-Path -LiteralPath $CodexExecutable).Path
$CodexHome = (Resolve-Path -LiteralPath $CodexHome).Path
$personalHomes = @((Join-Path $env:USERPROFILE '.codex'))
if ($env:CODEX_HOME) { $personalHomes += $env:CODEX_HOME }
foreach ($personal in $personalHomes) {
    $personal = [IO.Path]::GetFullPath($personal).TrimEnd([IO.Path]::DirectorySeparatorChar)
    if ($CodexHome.Equals($personal, [StringComparison]::OrdinalIgnoreCase) -or $CodexHome.StartsWith($personal + [IO.Path]::DirectorySeparatorChar, [StringComparison]::OrdinalIgnoreCase)) {
        throw 'CodexHome must be a separate authenticated directory, not the personal Codex home.'
    }
}
$entry = Get-Item -Force -LiteralPath $CodexHome
if (!$entry.PSIsContainer) { throw 'CodexHome must be a directory.' }
while ($null -ne $entry) {
    if ($entry.Attributes -band [IO.FileAttributes]::ReparsePoint) { throw 'CodexHome cannot traverse a symbolic link or junction.' }
    $entry = $entry.Parent
}
$authPath = Join-Path $CodexHome 'auth.json'
if ((Test-Path -LiteralPath $authPath) -and ((Get-Item -Force -LiteralPath $authPath).Attributes -band [IO.FileAttributes]::ReparsePoint)) {
    throw 'CodexHome auth.json cannot be a symbolic link.'
}
if (@(Get-ChildItem -Force -Recurse -LiteralPath $CodexHome | Where-Object { $_.Attributes -band [IO.FileAttributes]::ReparsePoint }).Count) {
    throw 'CodexHome cannot contain symbolic links or junctions.'
}
$variants = @(
    @{ mode='baseline'; binary=(Resolve-Path -LiteralPath $BaselineBinary).Path; plugin=(Resolve-Path -LiteralPath $BaselinePlugin).Path },
    @{ mode='candidate'; binary=(Resolve-Path -LiteralPath $CandidateBinary).Path; plugin=(Resolve-Path -LiteralPath $CandidatePlugin).Path }
)
foreach ($variant in $variants) {
    $policy = Get-Guide $variant.plugin
    $variant.guide = $policy.text
    $variant.version = $policy.version
}
$results = [Collections.Generic.List[object]]::new()
$metadata = @(foreach ($variant in $variants) {
    @{ mode=$variant.mode; guide_version=$variant.version; binary_sha256=(Get-FileHash -LiteralPath $variant.binary).Hash; setup_skill_sha256=(Get-FileHash -LiteralPath (Join-Path $variant.plugin 'skills/doc-atlas-setup/SKILL.md')).Hash; adoption_reference_sha256=(Get-FileHash -LiteralPath (Join-Path $variant.plugin 'references/adoption.md')).Hash }
})

$plan = @(New-BenchmarkPlan $setupCase $SetupRepetitions $protocolCases $ProtocolRepetitions)
$suiteHash = Get-BenchmarkSuiteHash $plan $TimeoutSeconds
$interrupted = [Collections.Generic.List[object]]::new()
$runId = Split-Path $base -Leaf
$resumedFrom = $null
$newRuns = 0
$halt = $false
$completedKeys = [Collections.Generic.HashSet[string]]::new([StringComparer]::Ordinal)

if ($ResumeReport) {
    $checkpoint = (Resolve-Path -LiteralPath $ResumeReport).Path
    $previousDir = Split-Path $checkpoint -Parent
    $resumedFrom = Split-Path $previousDir -Leaf
    $checkpointRoot = Join-Path $repo 'target/docatlas-improvements'
    if ((Split-Path $checkpoint -Leaf) -ne 'report.json' -or
        !(Split-Path $previousDir -Parent).Equals($checkpointRoot, [StringComparison]::OrdinalIgnoreCase) -or
        $resumedFrom -notmatch '^[0-9a-f]{32}$') {
        throw 'ResumeReport must be a report.json in a local benchmark run directory.'
    }
    foreach ($path in @($checkpointRoot, $previousDir, $checkpoint, (Join-Path $previousDir 'raw'))) {
        if ((Get-Item -LiteralPath $path -Force).Attributes -band [IO.FileAttributes]::ReparsePoint) {
            throw 'Checkpoint cannot traverse symbolic links or junctions.'
        }
    }
    $prior = Get-Content -Raw -LiteralPath $checkpoint -Encoding UTF8 | ConvertFrom-Json
    $resume = Get-BenchmarkResume $prior $metadata $Model $Effort $SetupRepetitions $ProtocolRepetitions $protocolCases.Count $suiteHash $TimeoutSeconds $plan $resumedFrom
    foreach ($attempt in $resume.interrupted) { $interrupted.Add($attempt) }
    foreach ($row in $resume.retained) {
        $name = Get-BenchmarkRunKey $row.case $row.repetition $row.mode
        foreach ($extension in @('.jsonl','.stderr.txt')) {
            $source = Join-Path $previousDir "raw/$name$extension"
            $entry = Get-Item -LiteralPath $source -Force
            if ($entry.PSIsContainer -or ($entry.Attributes -band [IO.FileAttributes]::ReparsePoint)) {
                throw "Invalid raw evidence: $name$extension"
            }
            [void][IO.Directory]::CreateDirectory($rawDir)
            Copy-Item -LiteralPath $source -Destination (Join-Path $rawDir "$name$extension")
        }
        $results.Add($row)
        [void]$completedKeys.Add($name)
    }
    Write-Host ("Checkpoint: {0} retained runs; {1} prior interrupted attempts; {2} remaining." -f $results.Count, $interrupted.Count, ($plan.Count - $results.Count))
}

function Save-Report {
    [void][IO.Directory]::CreateDirectory($rawDir)
    $report = [ordered]@{
        schema=1; model=$Model; effort=$Effort; variants=$metadata
        run_id=$runId; resumed_from=$resumedFrom; suite_sha256=$suiteHash; timeout_seconds=$TimeoutSeconds
        interrupted_attempts=$interrupted.ToArray()
        remaining_runs=$plan.Count - $results.Count
        setup_repetitions=$SetupRepetitions; protocol_repetitions=$ProtocolRepetitions; distinct_protocol_tasks=$protocolCases.Count
        notes=@(
            'Synthetic, paired fixtures and prompts. Setup compares matching binary, skill and AGENTS versions; protocol compares binary/tool descriptions and guide as a bundle. No individual causal attribution.',
            'Fresh ephemeral Codex sessions with MCP exposed directly in both modes. Windows fixture, selected model and shared upstream cache limit generalization. Repetitions of a prompt are not independent tasks.',
            'The default suite includes 21 distinct tasks. A lower case limit is a smoke test and cannot establish the 95% target.',
            'Correctness is marker-based and requires a completed turn and unchanged fixture. protocol_ok is stricter than full guide compliance: it requires a successful first project_context call with the case-specific fields and exact symbol/path. The v5 guide also permits natural requests; these and other first recoveries are recorded separately.',
            'Token deltas use only pairs correct in both modes. Total is input plus output. Uncached is input less cached input plus output. Compare accuracy and completion before interpreting savings. Raw events and answers remain local under target.'
        )
        setup=(Get-Comparison $results.ToArray() 'setup'); protocol=(Get-Comparison $results.ToArray() 'protocol'); runs=$results.ToArray()
    }
    # Atomically replace the checkpoint after every attempted agent run.
    Write-Text $base 'report.json.tmp' ($report | ConvertTo-Json -Depth 16)
    [IO.File]::Move((Join-Path $base 'report.json.tmp'), (Join-Path $base 'report.json'), $true)
}

function Invoke-Pair($case, $rep, $ordinal) {
    $active = @()
    try {
        foreach ($n in 0..1) {
            $variant = $variants[($ordinal + $n) % 2]
            $key = Get-BenchmarkRunKey $case.id $rep $variant.mode
            if ($completedKeys.Contains($key)) { continue }
            if ($script:newRuns -ge $MaxNewRuns) { $script:halt = $true; break }
            $root = if ($case.lane -eq 'setup') { Join-Path $base "setup-$($variant.mode)-$rep" } else { Join-Path $base "protocol-$($variant.mode)" }
            if ($case.lane -eq 'setup') { New-Fixture $variant $root $true }
            $before = Get-State $root
            $run = Start-Agent $variant $root $case $rep
            $run.before = $before
            $active += $run
            $result = Complete-Agent $run $run.before
            $script:newRuns++
            if ($result.quota_error -or $result.auth_error) {
                $interrupted.Add([pscustomobject]@{ run_id=$runId; row=$result })
                $script:halt = $true
            } else {
                $results.Add($result)
                [void]$completedKeys.Add($key)
            }
            Save-Report
            if ($script:halt) { break }
        }
        $pairRows = @($results | Where-Object { $_.case -eq $case.id -and $_.repetition -eq $rep })
        Write-Host ("{0} {1}: {2} de {3}/2 respostas corretas" -f $case.id, $rep, @($pairRows | Where-Object { $_.correct }).Count, $pairRows.Count)
    } finally {
        foreach ($run in $active) {
            if (!$run.process.HasExited) { $run.process.Kill($true) }
            $run.process.Dispose()
        }
    }
}

if ($PlanOnly) {
    Save-Report
    Write-Host "Plan only: $($plan.Count - $results.Count) remaining runs. No Codex session started."
    Write-Host "Relatorio sanitizado em $(Join-Path $base 'report.json')"
    return
}
$ordinal = 0
try {
    foreach ($variant in $variants) { New-Fixture $variant (Join-Path $base "protocol-$($variant.mode)") $false }
    for ($rep = 1; $rep -le $SetupRepetitions; $rep++) {
        Invoke-Pair $setupCase $rep $ordinal
        $ordinal++
        if ($halt) { return }
    }
    for ($rep = 1; $rep -le $ProtocolRepetitions; $rep++) {
        foreach ($case in $protocolCases) {
            Invoke-Pair $case $rep $ordinal
            $ordinal++
            if ($halt) { return }
        }
    }
} finally {
    Save-Report
    Write-Host "Sanitized report at $(Join-Path $base 'report.json')"
}
