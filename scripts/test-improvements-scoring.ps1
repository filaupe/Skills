$ErrorActionPreference = 'Stop'
. (Join-Path (Split-Path $PSScriptRoot -Parent) 'benchmarks/improvements-scoring.ps1')

function Assert-True($condition, $message) { if (!$condition) { throw $message } }
$setup = @{lane='setup'; markers=@('up_to_date|em dia|sem alteraç|nenhuma alteraç|não\s+(?:foi|foram)\s+necessári[oa]s?\s+(?:nenhuma\s+)?alteraç|não\s+há\s+alteraç')}
Assert-True (Get-AnswerScore $setup 'Nenhuma alteração foi necessária.').correct 'valid setup answer rejected'
Assert-True (!(Get-AnswerScore $setup 'Não foi possível verificar se alguma alteração foi necessária.').correct) 'uncertain setup answer accepted'
Assert-True (!(Get-AnswerScore $setup 'Não está em dia.').correct) 'negative setup answer accepted'

$audit = @{lane='audit'; fields=@('audit_index'); markers=@('\b0\b\s+(?:links?|ligaç[oõ]es)\s+quebrad|(?:links?|ligaç[oõ]es)\s+quebrad[^.;\r\n]{0,30}\b0\b|nenhum[a]?\s+(?:link|ligaç[aã]o)\s+quebrad', '\b0\b\s+(?:documentos?\s+)?[oó]rf|[oó]rf[^.;\r\n]*?\b0\b|nenhum\s+(?:documento\s+)?[oó]rf')}
Assert-True (Get-AnswerScore $audit '0 links quebrados; 0 documentos órfãos.').correct 'valid audit answer rejected'
Assert-True (!(Get-AnswerScore $audit 'Há 10 links quebrados e 10 documentos órfãos.').correct) 'nonzero audit answer accepted'
Assert-True (!(Get-AnswerScore $audit 'Há 0 links adequados e 10 links quebrados; 0 documentos órfãos.').correct) 'unrelated zero accepted'
Assert-True (!(Get-AnswerScore $audit 'Não consigo confirmar se há 0 links quebrados e 0 documentos órfãos.').correct) 'uncertain audit answer accepted'
Assert-True (Get-ArgumentScore $audit @{audit_index='docs/README.md'}).fields 'correct hub rejected'
Assert-True (!(Get-ArgumentScore $audit @{audit_index='docs/wrong.md'}).fields) 'wrong hub accepted'

$impact = @{lane='impact'; fields=@('changed'); source='src/BillingPolicy.cs'}
Assert-True (Get-ArgumentScore $impact @{changed=@('src/BillingPolicy.cs')}).fields 'correct changed path rejected'
Assert-True (!(Get-ArgumentScore $impact @{changed=@('src/Wrong.cs')}).fields) 'wrong changed path accepted'
Assert-True (!(Get-ArgumentScore $impact @{changed=@('src/BillingPolicy.cs');symbols=@('src/BillingPolicy.cs')}).fields) 'file path in symbols accepted'
$code = @{lane='mixed'; fields=@('queries','symbols'); source='src/BillingPolicy.cs'; class='BillingPolicy'; symbol='InvoiceRetryLimit'}
Assert-True (Get-ArgumentScore $code @{queries=@('billing');symbols=@('BillingPolicy.InvoiceRetryLimit')}).symbol 'correct qualified symbol rejected'
Assert-True (Get-ArgumentScore $code @{queries=@('billing');symbols=@('src/BillingPolicy.cs#InvoiceRetryLimit')}).symbol 'correct file selector rejected'
Assert-True (!(Get-ArgumentScore $code @{queries=@('billing');symbols=@('WrongClass.InvoiceRetryLimit')}).symbol) 'wrong qualified symbol accepted'
$code.markers = @('InvoiceRetryLimit','481','src/BillingPolicy.cs')
Assert-True (Get-AnswerScore $code 'InvoiceRetryLimit = 481 em src/BillingPolicy.cs, linha 2.').correct 'correct declaration line rejected'
Assert-True (!(Get-AnswerScore $code 'InvoiceRetryLimit = 481 em src/BillingPolicy.cs, linha 3.').correct) 'wrong declaration line accepted'
Assert-True (!(Get-Retrieval @{type='command_execution';command='Get-ChildItem Env:PSModulePath'})) 'environment bootstrap counted as retrieval'
Assert-True ((Get-Retrieval @{type='command_execution';command='Get-ChildItem docs/'} ) -eq 'other_local') 'project retrieval ignored'
Assert-True (!(Get-RunError $true 'missing_dependency, then authors' @()).auth) 'successful run misclassified as authentication error'
Assert-True (Get-RunError $false '401 Unauthorized: Missing bearer or basic authentication in header' @()).auth 'authentication failure not detected'
Assert-True (Get-RunError $false 'HTTP 429 quota exceeded' @()).quota 'quota failure not detected'
Write-Output 'Benchmark scoring checks passed'
