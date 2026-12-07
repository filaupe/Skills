# DocAtlas 0.8.0-beta.4

- `gain` e `stats`: cobertura comparavel explicita, compactacao de evidencias selecionadas separada da economia estrita, motivos de limitacao, reuso/restauracao por superficie, itens duplicados e bytes exportados localmente. Historico SQLite anterior permanece legivel.
- `project_context`: deduplicacao de itens identicos no lote, orcamento adaptativo para varios grupos e diagnostico de recuperacao incompleta. Linhas longas sao indexadas integralmente em fragmentos sobrepostos com referencias de linha.
- `validate --report-file` e `catalog-inspect --output-file`: gravam resultados completos em arquivos novos explicitamente selecionados, fora do checkout, e retornam somente resumo ao agente.
- `DOCATLAS_CACHE_DIR` permite que o operador habilite persistencia compartilhada entre CLI e MCP, com isolamento de projeto/escopo, verificacao por hash e fallback seguro. O padrao continua em memoria.
- Nenhuma alteracao de schema documental ou publicacao de dados de projetos reais.

# DocAtlas 0.8.0-beta.3

- CLI `link-policy status/grant/revoke` administra consentimento privado por projeto, com confirmação explícita para mudanças.
- `setup-status --use-link-policy` e `validate --use-link-policy` usam as raízes persistidas pelo operador; a validação padrão permanece estrita.
- Diagnóstico `restricted_link` distingue destinos não verificados por restrição de escopo de links comprovadamente quebrados ou inseguros.
- Setup orienta autorização granular e revalidação sem migração desnecessária; o MCP permanece somente leitura.

# DocAtlas 0.8.0-beta.2

- Validação de links ordinários fora do escopo com `--link-root` e políticas privadas por projeto no MCP; destinos autorizados não entram no índice nem ficam disponíveis para leitura.

# DocAtlas 0.8.0-beta.1

Pré-release para validação operacional.

- Monitoramento local em SQLite: `stats` e `gain`, filtros por projeto/período, latência e reuso dos índices. Leitura opcional de logs JSONL do Codex, com tokens reais separados de estimativas de contexto.
- Instalação assistida do CLI, configuração do PATH do usuário no Windows e registro MCP por caminho estável, com preflight somente leitura e consentimento explícito. Preserva configurações personalizadas e oferece fallback autorizado.
- `setup-status` somente leitura no CLI e MCP permite encerrar reexecuções sem alterações.
- Guia v6 mais direto, recuperação conjunta de código e documentos e sinalização de evidência parcial.
- Snapshot e registros incrementais do índice de símbolos, com SHA-256 e compactação limitada.
- Diário transacional incremental, sem File.Replace; escrita verificada por bloqueio exclusivo e recuperação por sequência/hash.
- Preflight econômico: resumo de validação, inspeção de relatórios paginada e extração de tabelas Markdown somente leitura, sem migrador nativo.
- Busca de símbolos com seletor arquivo#nome, alternativas compactas, qualificação de namespaces C# e processamento em lotes.
- Benchmarks de agentes com retomada por checkpoint e separação de falhas de infraestrutura. Metas de tokens/setup e conformidade MCP ainda não comprovadas na versão final; consulte os relatórios históricos.

A adoção documental permanece no schema 2. O `gain` não mede tokens efetivamente economizados pelo agente. A coleta não envia dados pela rede. A plataforma e o status de teste de cada binário devem constar no pacote da release.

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
