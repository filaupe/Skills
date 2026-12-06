# DocAtlas 0.6.0

- Adoção e migração como operação principal; guia persistente versionado no AGENTS.md e link no README.
- Schema 2, índices adaptativos, metadados opcionais e manutenção incremental.
- Tantivy/BM25 por seções, cache incremental SHA-256, persistência opcional, relações explícitas e expansão seletiva.
- Tree-sitter, descoberta de símbolos, candidatos a impacto documental.
- MCP project_context com orçamento de saída e operações em lote; compatibilidade com ferramentas anteriores.

Não resolve dependências semânticas nem garante seleção do MCP pelo modelo. Consultas não escrevem no projeto. Sem hooks ou registro global automático. Cache persistente externo ao projeto, opt-in e não criptografado.
