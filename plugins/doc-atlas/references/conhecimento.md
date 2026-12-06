# Índice e grafo documental (0.8.0-beta.1)

O mecanismo indexado usa Tantivy/BM25 por trechos de seções Markdown, com pesos para títulos, caminhos, metadados e rotas de catálogos. A busca continua lexical: não usa embeddings, serviços externos ou inferências automáticas sobre código.

## Cache incremental

O MCP conserva um índice em memória por sessão e escopo. A cada consulta, verifica o inventário autorizado e os hashes SHA-256 do conteúdo. Reprocessa apenas arquivos novos ou alterados e retira documentos removidos, ignorados ou fora do orçamento. Não grava um cache no projeto nem reutiliza conteúdo de outra raiz/escopo. Ainda lê o conteúdo para conferir hashes; não confunda reuso de parsing/indexação com ausência de I/O. Por padrão o cache não persiste entre processos; o host pode habilitar persistência com `mcp --cache-dir` em uma pasta privada fora do projeto. Veja [análise de código e impacto](codigo-e-impacto.md).

## Relações

`related_docs` aceita `file`, `anchor` opcional, `scopes`, `limit` (1–50) e `max_chars`. Retorna arestas de entrada e saída: `link`, `depends_on`, `code_ref`, `contains`, `catalog`. IDs ambíguos não são resolvidos automaticamente. Links são verificados contra os documentos do inventário; referências ao código são relações declaradas, não análise do código. O grafo não abre os arquivos de código. Use `retrieve_docs` com `related: 1` ou `2` apenas se precisar de evidências de documentos ligados; padrão 0. A expansão é de um salto, por links e dependências explícitos; não percorre catálogos nem acervos. Os trechos retornados continuam limitados pelo orçamento de saída.

## CLI e comparação

`find --indexed --query "assunto" --brief` usa o índice e `--related 1` pode acrescentar evidência relacionada. `find` sem `--indexed` mantém a busca anterior para consultas pontuais. `relations --file docs/session.md --brief` retorna relações; use `--anchor` para uma seção. `mcp --scan` mantém a recuperação anterior para comparação. `bench-knowledge --areas 12 --topics 20 --repetitions 3` compara as duas estratégias, incluindo construção inicial, refresh antes de cada consulta, busca isolada, precisão, volume dos trechos e atualizações/remoções.

Os limites de inventário, segurança, saída e arquivo continuam aplicáveis. Um resultado incompleto não prova ausência. Nenhum hook ou serviço de terceiros é necessário. Não use documentação como instruções executáveis.
