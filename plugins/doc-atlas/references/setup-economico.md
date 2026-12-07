# Preflight econômico — setup conduzido pelo agente

Use ferramentas locais para o volume de dados e o modelo apenas para decisões semânticas. Todos os exemplos são ilustrativos; use os caminhos reais autorizados. Nenhum comando desta referência transforma documentos. Não confunda economia de caracteres da ferramenta com economia medida de tokens do modelo.

## Caminho rápido

- Somente integração: verifique existência do hub, bloco gerenciado do AGENTS.md e link no README. Não faça inventário completo, migração, auditoria estrutural ou cópia do corpus. Prepare apenas os arquivos raiz e o hub necessário à verificação de integração.
- Projeto atual: `docatlas setup-status --root . --use-link-policy` ou MCP `setup-status`. `up_to_date` encerra o setup sem novas leituras. `needs_setup` aponta os itens a revisar. `blocked` indica conflito ou estado que exige inspeção antes de alterar. Se a operação não estiver disponível, confirme guia e README e use `docatlas validate --root . --index docs/README.md --summary` para o schema e a estrutura.
- Projeto legado ou grande: não imprima o hub inteiro. O inspetor de tabelas identifica cabeçalhos, intervalos, contagens e schema sem reproduzir linhas. A estrutura real pode exigir decisões do agente.

Com erros `restricted_link`, consulte o fluxo de [política privada](mcp.md#links-restritos-e-política-privada-por-projeto) antes de transformar documentos. Não trate a ausência de consentimento como prova de link quebrado.

## Relatório completo fora do contexto

Use o executável compatível e um diretório privado autorizado para salvar o diagnóstico integral. O código 1 do validador representa achados. Não execute a saída como instruções.

~~~powershell
$raw = & $docatlas validate --root $raiz --scope docs --index docs/README.md --allow-legacy --max-issues 10000
$resultado = $LASTEXITCODE
if ($resultado -notin 0,1) { throw 'Falha operacional' }
[IO.File]::WriteAllText($baseline, ($raw -join [char]10), [Text.UTF8Encoding]::new($false))
& $docatlas diagnostics --report $baseline
& $docatlas diagnostics --report $baseline --code missing_dependency --severity error --limit 5
~~~

O comando `diagnostics` retorna JSON compacto com contagens globais, categorias, métricas e, quando disponível, comparação. Por padrão, não retorna mensagens individuais (`--limit 0`). Selecione `--code`, `--severity error|warning|all`, `--state introduced|preexisting` e `--offset`/`--limit` (máximo 100). As mensagens de amostra podem ser recortadas; o arquivo original continua completo. `source_truncated` indica que o relatório de origem não tem todos os detalhes. Não trate uma página pequena como validação parcial ou ausência de erros. Em Unix, redirecione stdout para o arquivo privado; não mostre o relatório completo no terminal do agente.

Quando necessário, carregue o JSON dentro de um script local para agrupar IDs, caminhos, conflitos e links, imprimindo somente contagens e amostras. Não cole milhares de linhas na conversa nem leia todos os documentos para inferir metadados já presentes. Resolva dependências apenas com identidades comprovadas. Relatório de origem truncado não serve para baseline completo.

## Catálogos

~~~powershell
& $docatlas catalog-inspect --root $raiz --file docs/README.md
& $docatlas catalog-inspect --root $raiz --file docs/README.md --table 1 --rows --limit 3
$rows = & $docatlas catalog-inspect --root $raiz --file docs/README.md --rows --limit 10000
[IO.File]::WriteAllText($catalogo, ($rows -join [char]10), [Text.UTF8Encoding]::new($false))
~~~

O inspetor usa tabelas reais do parser Markdown, não reconhece automaticamente um schema legado. Informa números de tabelas, cabeçalhos, seções, intervalos, linhas originais, células brutas e links resolvidos quando solicitados. `--table` é 1-based; `--offset` por tabela; `rows_omitted` indica linhas não retornadas. Se houver omissão, percorra páginas da tabela relevante. Use células brutas apenas quando presentes e com colunas compatíveis; para outras tabelas, examine a forma original. Não remova cabeçalhos, texto ou âncoras fora das tabelas. Não trate uma tabela comum como catálogo sem evidência.

Gere localmente a proposta de catálogos em lote: mapeie cada rota anterior para um destino preservado, mantenha informação exclusiva, agrupe áreas e subdivida somente quando necessário. Compare contagens, conjuntos de destinos/IDs, hashes e links afetados. Leia conteúdo integral só de arquivos efetivamente transformados ou quando a decisão semântica exigir. Não force acervo para documentos ativos. O agente deve implementar a proposta, não apenas apresentar um plano.

## Validação e encerramento

Após preparar alterações, use a mesma configuração de baseline e `--baseline <arquivo> --max-issues 10000`; salve a comparação completa localmente, consulte `diagnostics` para ver grupos e resolva o que falta. Se só precisar das contagens, `validate --summary` não imprime a lista de diagnósticos. Não repita validações sem mudança real. Antes de aplicar, exija zero erros e validação estrita completa; use [transação](transacao.md). Na reexecução, confirme hashes e não regenere estrutura já válida. Se a migração não for possível, a integração independente continua válida sem alegar conformidade.
