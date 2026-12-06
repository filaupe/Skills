# Checkpoint compatibility and run scheduling. Does not start agents or read credentials.
function Get-BenchmarkRunKey($caseId, $rep, $mode) {
    if ($caseId -notmatch '^[a-z0-9-]+$' -or $rep -notmatch '^[1-9][0-9]*$' -or $mode -cnotin @('baseline','candidate')) {
        throw 'Invalid benchmark run identity.'
    }
    return "$caseId-$rep-$mode"
}

function New-BenchmarkPlan($setupCase, $setupRepetitions, $protocolCases, $protocolRepetitions) {
    $ordinal = 0
    foreach ($lane in @('setup','protocol')) {
        $cases = if ($lane -eq 'setup') { @($setupCase) } else { @($protocolCases) }
        $repetitions = if ($lane -eq 'setup') { $setupRepetitions } else { $protocolRepetitions }
        for ($rep=1; $rep -le $repetitions; $rep++) {
            foreach ($case in $cases) {
                foreach ($n in 0..1) {
                    $mode = @('baseline','candidate')[($ordinal + $n) % 2]
                    [pscustomobject]@{ key=(Get-BenchmarkRunKey $case.id $rep $mode); case=$case; repetition=$rep; mode=$mode }
                }
                $ordinal++
            }
        }
    }
}

function Get-BenchmarkSuiteHash($plan, $timeoutSeconds) {
    $definition = [ordered]@{
        timeout_seconds=$timeoutSeconds
        runs=@(foreach ($item in $plan) {
            [ordered]@{
                key=$item.key; lane=$item.case.lane; prompt=$item.case.prompt
                markers=@($item.case.markers); fields=@($item.case.fields)
                symbol=[string]$item.case.symbol; source=[string]$item.case.source; class=[string]$item.case.class
            }
        })
    }
    $json = ConvertTo-Json -InputObject $definition -Depth 8 -Compress
    $bytes = [Text.Encoding]::UTF8.GetBytes($json)
    return [Convert]::ToHexString([Security.Cryptography.SHA256]::HashData($bytes))
}

function Get-BenchmarkResume($prior, $metadata, $model, $effort, $setupRepetitions, $protocolRepetitions, $caseCount, $suiteHash, $timeoutSeconds, $plan, $sourceId) {
    if ($prior.schema -ne 1 -or $prior.model -cne $model -or $prior.effort -cne $effort -or
        $prior.setup_repetitions -ne $setupRepetitions -or $prior.protocol_repetitions -ne $protocolRepetitions -or
        $prior.distinct_protocol_tasks -ne $caseCount) {
        throw 'Checkpoint model, effort, schema or case counts do not match.'
    }
    if ($prior.run_id -and $prior.run_id -cne $sourceId) { throw 'Checkpoint run ID does not match its directory.' }
    if ($prior.suite_sha256) {
        if ($prior.suite_sha256 -cne $suiteHash -or $prior.timeout_seconds -ne $timeoutSeconds) {
            throw 'Checkpoint suite or timeout does not match.'
        }
    } elseif ($timeoutSeconds -ne 100) {
        # Older schema-1 reports did not record the timeout or suite digest.
        throw 'Legacy checkpoints require the original default timeout (100 seconds).'
    } else {
        Write-Warning 'Legacy checkpoint: model, effort, case counts, rows and variant hashes verified; the historical suite digest was not recorded.'
    }
    if (@($prior.variants).Count -ne 2 -or @($metadata).Count -ne 2) {
        throw 'Checkpoint must identify both variants.'
    }
    foreach ($expected in $metadata) {
        $matches = @($prior.variants | Where-Object { $_.mode -ceq $expected.mode })
        if ($matches.Count -ne 1) { throw 'Checkpoint variant is missing or duplicated.' }
        $actual = $matches[0]
        foreach ($field in @('guide_version','binary_sha256','setup_skill_sha256','adoption_reference_sha256')) {
            if ($null -eq $actual.$field -or $actual.$field -cne $expected.$field) {
                throw "Checkpoint variant mismatch: $($expected.mode) $field."
            }
        }
    }
    $allowed = @{}
    foreach ($item in $plan) { $allowed[$item.key] = $item.case.lane }
    $seen = [Collections.Generic.HashSet[string]]::new([StringComparer]::Ordinal)
    $retained = [Collections.Generic.List[object]]::new()
    $interrupted = [Collections.Generic.List[object]]::new()
    foreach ($attempt in $prior.interrupted_attempts) {
        $interrupted.Add($attempt)
    }
    foreach ($row in $prior.runs) {
        $key = Get-BenchmarkRunKey $row.case $row.repetition $row.mode
        if (!$allowed.ContainsKey($key) -or $allowed[$key] -cne $row.task -or !$seen.Add($key)) {
            throw "Checkpoint contains an unexpected or duplicate run: $key."
        }
        foreach ($field in @('complete','correct','quota_error','auth_error')) {
            if ($row.$field -isnot [bool]) { throw "Checkpoint run missing boolean $field : $key." }
        }
        if ($row.quota_error -or $row.auth_error) {
            $interrupted.Add([pscustomobject]@{ run_id=$sourceId; row=$row })
        } else {
            # Keep genuine evaluated failures/timeouts; do not cherry-pick successful rows.
            $retained.Add($row)
        }
    }
    return [pscustomobject]@{ retained=$retained.ToArray(); interrupted=$interrupted.ToArray() }
}