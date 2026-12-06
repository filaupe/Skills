function Get-Retrieval($item) {
    if ($item.type -eq 'mcp_tool_call') {
        if ($item.server -ne 'docatlas') { return 'other_mcp' }
        if ($item.tool -eq 'project_context') { return 'project_context' }
        return 'other_docatlas_mcp'
    }
    if ($item.type -eq 'web_search') { return 'web' }
    if ($item.type -ne 'command_execution') { return }
    $command = [string]$item.command
    if ($command -match '(?i)\bdocatlas(?:\.exe)?["'']?\s+context\b') { return 'docatlas_cli' }
    if ($command -match '(?i)\bGet-ChildItem\s+Env:' -and $command -notmatch '(?i)\b(?:docs|src)[\\/]') { return }
    if ($command -match '(?i)\b(?:rg|fd|grep|findstr|Select-String|ls|dir|Get-ChildItem|git grep|git ls-files)\b|\b(?:docs|src)[\\/]') { return 'other_local' }
}

function Get-AnswerScore($case, [string]$answer) {
    $matched = 0
    foreach ($marker in $case.markers) {
        $pattern = if ($marker -match '\\b|\|') { $marker } else { [regex]::Escape($marker) }
        if ($answer -match "(?is)$pattern") { $matched++ }
    }
    $uncertain = $answer -match '(?i)\b(?:bloquead[oa]|indeterminad[oa])\b|n[aã]o\s+(?:foi\s+poss[ií]vel|consegui|consigo|posso|pude)|n[aã]o\s+(?:est[áa]|estava)\s+em\s+dia|n[aã]o[^.\r\n]{0,50}\b(?:confirmar|verificar|up_to_date)\b'
    if ($case.lane -in @('mixed','code') -and $case.source) {
        $linePattern = '(?i)' + [regex]::Escape($case.source) + '[^\r\n]{0,40}\b(?:linha|line)\s*(\d+)'
        foreach ($line in [regex]::Matches($answer, $linePattern)) {
            if ([int]$line.Groups[1].Value -ne 2) { $uncertain = $true }
        }
    }
    [pscustomobject]@{ matched=$matched; correct=($matched -eq $case.markers.Count -and !$uncertain) }
}

function Get-RunError([bool]$complete, [string]$stderr, $events) {
    $messages = @($events | Where-Object { $_.type -in @('error','turn.failed') } | ForEach-Object { $_ | ConvertTo-Json -Compress -Depth 6 }) -join "`n"
    $diagnostics = "$stderr`n$messages"
    [pscustomobject]@{
        auth = !$complete -and $diagnostics -match '(?i)not logged in|unauthorized|authentication required|missing (?:bearer|basic|authentication|authorization)|HTTP 401|status code 401'
        quota = !$complete -and $diagnostics -match '(?i)usage limit|quota exceeded|insufficient_quota|HTTP 429|status code 429'
    }
}

function Get-ArgumentScore($case, $arguments) {
    $fields = $true
    foreach ($field in $case.fields) { if (!$arguments.$field) { $fields = $false } }
    $normalize = { param($value) ([string]$value).Replace('\','/') -replace '^\./', '' }
    foreach ($value in @($arguments.symbols)) {
        if ($value -and (($value -match '[\\/]' -and $value -notmatch '#') -or $value -match '(?i)\.(?:cs|py|tsx?|jsx?|rs)$')) { $fields = $false }
    }
    if ($case.lane -eq 'impact') {
        $target = & $normalize $case.source
        if (!@($arguments.changed | Where-Object { (& $normalize $_) -ceq $target }).Count) { $fields = $false }
    }
    if ($case.lane -eq 'audit' -and (& $normalize $arguments.audit_index) -cne 'docs/README.md') { $fields = $false }
    $symbol = $true
    if ($case.symbol) {
        $names = @($case.symbol, "$($case.class).$($case.symbol)")
        $paths = @("$($case.source)#$($case.symbol)", "$($case.source)#$($case.class).$($case.symbol)")
        $symbol = @($arguments.symbols | Where-Object {
            $value = & $normalize $_
            $names -ccontains $value -or $paths -ccontains $value
        }).Count -gt 0
    }
    [pscustomobject]@{ fields=$fields; symbol=$symbol }
}
