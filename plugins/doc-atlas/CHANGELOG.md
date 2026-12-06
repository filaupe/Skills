# DocAtlas 0.6.1

- Separa a interface de uso em doc-atlas-setup, doc-atlas-audit e doc-atlas-maintain. Binários e referências compartilhados na raiz do plugin; consultas de rotina seguem o AGENTS.md, sem uma skill de busca.

- Guia de projeto v4: protocolo obrigatório de recuperação em tarefas pertinentes, exceções para tarefas simples e fallback MCP/CLI/índice.
- CLI context, orçamento adaptativo e recuperação seletiva de evidências; vocabulário técnico PT/EN, roteamento conservador e expansão opcional.
- Instaladores opcionais do CLI com verificação de integridade e scripts de distribuição compartilhados.
- Validação da estrutura de três skills; benchmarks sintéticos de cumprimento do protocolo. Resultados variam conforme o agente, cache e complexidade.
- A organização/migração ainda é executada pelo agente. Descoberta de símbolos continua limitada por orçamento; não há garantia de cobertura integral de repositórios grandes.

# DocAtlas 0.6.0

- Adoção e migração como operação principal; guia persistente versionado no AGENTS.md e link no README.
- Schema 2, índices adaptativos, metadados opcionais e manutenção incremental.
- Tantivy/BM25 por seções, cache incremental SHA-256, persistência opcional, relações explícitas e expansão seletiva.
- Tree-sitter, descoberta de símbolos, candidatos a impacto documental.
- MCP project_context com orçamento de saída e operações em lote; compatibilidade com ferramentas anteriores.

Não resolve dependências semânticas nem garante seleção do MCP pelo modelo. Consultas não escrevem no projeto. Sem hooks ou registro global automático. Cache persistente externo ao projeto, opt-in e não criptografado.
