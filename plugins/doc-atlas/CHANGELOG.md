# DocAtlas 0.8.0-beta.1 (candidate)

- Local SQLite operational metrics, context reduction estimates, CLI stats/gain and selected Codex JSONL analysis.
- User-local CLI installation and PATH integration on Windows; stable registration path, POSIX PATH guidance.
- Full setup offers only necessary, separately approved CLI/PATH/MCP changes after a read-only preflight; customized registrations remain untouched.
- Resumable agent benchmarks; setup and MCP token targets still under validation.

- `setup-status` somente leitura no CLI e MCP permite encerrar reexecuções sem alterações.
- Guia v6 mais direto, recuperação conjunta de código e documentos e sinalização de evidência parcial.
- Snapshot e registros incrementais do índice de símbolos, com SHA-256 e compactação limitada.
- Diário transacional incremental, sem File.Replace; escrita verificada por bloqueio exclusivo e recuperação por sequência/hash.
- Preflight econômico: resumo de validação, inspeção de relatórios paginada e extração de tabelas Markdown somente leitura, sem migrador nativo.
- Busca de símbolos com seletor arquivo#nome, alternativas compactas, qualificação de namespaces C# e processamento em lotes.

# DocAtlas 0.7.0

- Adoção com diagnóstico inicial, plano, preparação isolada, validação por etapas e reversão; integração independente do protocolo (guia v5).
- Acervo in-place explícito, sem mover ou reescrever originais históricos.
- Diagnósticos estruturados e comparação de relatórios completos pelo CLI `validate --baseline`.
- Aplicador opcional PowerShell para planos Markdown já preparados, com hashes, backups, diário, recuperação e idempotência. Não é um migrador; o núcleo Rust continua somente leitura.

- Descoberta de símbolos por índice lexical incremental e análise sintática seletiva, com reuso de AST e escopos de código opcionais. A busca continua limitada e sintática, não semântica.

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
