#Requires -Version 7.0
$ErrorActionPreference = 'Stop'
. (Join-Path (Split-Path $PSScriptRoot -Parent) 'benchmarks/improvements-resume.ps1')
function Assert-True($condition, $message) { if (!$condition) { throw $message } }
function Assert-Throws([scriptblock]$action, $message) {
    $threw = $false
    try { & $action | Out-Null } catch { $threw = $true }
    Assert-True $threw $message
}
$setup = @{id='setup-repeat';lane='setup';prompt='setup';markers=@('ok');fields=@()}
$cases = @(
    @{id='billing-docs';lane='docs';prompt='billing';markers=@('contract');fields=@('queries')},
    @{id='shipping-code';lane='code';prompt='shipping';markers=@('limit');fields=@('symbols');symbol='Limit';source='src/Policy.cs';class='Policy'}
)
$plan = @(New-BenchmarkPlan $setup 1 $cases 1)
Assert-True ($plan.Count -eq 6) 'wrong plan size'
Assert-True (($plan.key -join ',') -ceq 'setup-repeat-1-baseline,setup-repeat-1-candidate,billing-docs-1-candidate,billing-docs-1-baseline,shipping-code-1-baseline,shipping-code-1-candidate') 'plan order changed'
$hash = Get-BenchmarkSuiteHash $plan 100
Assert-True ($hash -ceq (Get-BenchmarkSuiteHash $plan 100)) 'suite digest is not deterministic'
Assert-True ($hash -cne (Get-BenchmarkSuiteHash $plan 101)) 'timeout does not affect suite digest'
$metadata = @(
    @{mode='baseline';guide_version=5;binary_sha256='old';setup_skill_sha256='skill-old';adoption_reference_sha256='guide-old'},
    @{mode='candidate';guide_version=6;binary_sha256='new';setup_skill_sha256='skill-new';adoption_reference_sha256='guide-new'}
)
function New-Row($entry, $complete, $correct, $quota, $auth) {
    [pscustomobject]@{case=$entry.case.id;task=$entry.case.lane;repetition=$entry.repetition;mode=$entry.mode;complete=$complete;correct=$correct;quota_error=$quota;auth_error=$auth}
}
$source = '00000000000000000000000000000001'
$prior = [pscustomobject]@{
    schema=1; model='gpt-6-luna'; effort='low'; setup_repetitions=1; protocol_repetitions=1; distinct_protocol_tasks=2
    run_id=$source; suite_sha256=$hash; timeout_seconds=100; variants=$metadata
    interrupted_attempts=@([pscustomobject]@{run_id=$source;row=(New-Row $plan[2] $false $false $true $false)})
    runs=@((New-Row $plan[0] $true $true $false $false),(New-Row $plan[1] $true $false $false $false),(New-Row $plan[2] $false $false $true $false))
}
function Resume-Test($report, $expectedModel='gpt-6-luna', $expectedHash=$hash, $timeout=100) {
    Get-BenchmarkResume $report $metadata $expectedModel 'low' 1 1 2 $expectedHash $timeout $plan $source
}
# Round-trip JSON mirrors the actual checkpoint reader, not only in-memory test doubles.
$prior = $prior | ConvertTo-Json -Depth 12 | ConvertFrom-Json
$r = Resume-Test $prior
Assert-True ($r.retained.Count -eq 2) 'completed rows not preserved'
Assert-True (!$r.retained[1].correct) 'evaluated failure was cherry-picked'
Assert-True ($r.interrupted.Count -eq 2) 'interruption history lost'
Assert-True ($r.interrupted[1].row.quota_error) 'quota interruption incorrectly counted as final outcome'
Assert-Throws { Resume-Test $prior 'other-model' } 'model mismatch accepted'
Assert-Throws { Resume-Test $prior 'gpt-6-luna' 'wrong-hash' } 'suite mismatch accepted'
Assert-Throws { Resume-Test $prior 'gpt-6-luna' $hash 101 } 'timeout mismatch accepted'
$clone = $prior | ConvertTo-Json -Depth 12 | ConvertFrom-Json
$clone.variants[1].binary_sha256 = 'wrong'
Assert-Throws { Resume-Test $clone } 'binary mismatch accepted'
$clone = $prior | ConvertTo-Json -Depth 12 | ConvertFrom-Json
$clone.runs += $clone.runs[0]
Assert-Throws { Resume-Test $clone } 'duplicate row accepted'
$clone = $prior | ConvertTo-Json -Depth 12 | ConvertFrom-Json
$clone.runs[0].case = '../outside'
Assert-Throws { Resume-Test $clone } 'unsafe run identity accepted'
Write-Output 'Benchmark resume checks passed'