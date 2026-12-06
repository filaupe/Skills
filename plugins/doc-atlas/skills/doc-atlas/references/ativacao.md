# Ativação contextual da DocAtlas

## Perfil compacto (Codex)

O servidor preserva as sete ferramentas para compatibilidade. Para uso cotidiano, exponha apenas `project_context`, que reúne busca documental, símbolos, mapas sintáticos, impacto, auditoria e leitura de seções. No Codex CLI 0.172.0, em uma configuração de MCP `docatlas` já registrada, os seguintes campos podem ser configurados pelo usuário:

```toml
[mcp_servers.docatlas]
enabled_tools = ["project_context"]
omit_tools_from = ["deferred", "code_mode"]
startup_readiness = "connection"
```

Acrescente esses campos à tabela existente, sem substituir `command`, `args` ou outras opções. Não duplique a tabela. A exposição direta reduz uma etapa de descoberta, mas não garante seleção automática; não altere a configuração de outros MCPs. Para usar também ferramentas especializadas, acrescente seus nomes a `enabled_tools` ou remova a lista. Confira a compatibilidade na versão do Codex utilizada.

## Integração por projeto

A adoção explícita da skill cria/organiza ou migra a documentação e instala/atualiza o guia persistente no AGENTS.md, conforme [adoção](adocao.md). Essa etapa é obrigatória durante setup/migração, não um ajuste opcional posterior. Limite a escrita ao projeto solicitado; consulta, auditoria e descoberta automática não escrevem instruções. O guia orienta uso contextual sem forçar MCP em tarefas triviais.

Para avaliar uso normal, execute primeiro a adoção; depois abra novas sessões com perguntas sem menção a DocAtlas. Separe custo único de setup de eficiência recorrente.

## Entradas compactas

- `queries`: assuntos documentais; `symbols`: identificadores reais; `files`: caminhos de código para mapa sintático.
- `changed`: caminhos de arquivos alterados ou a alterar; retorna vínculos explícitos e dependências documentais.
- `audit_index`: caminho do índice a auditar, por exemplo `docs/README.md`.
- `sections`: seções conhecidas (file, heading/anchor ou start_line).
- `scopes`: escopos documentais opcionais; `max_chars`: orçamento global (padrão 4000, ajustado ao intervalo 256–12000).

As operações usam limites internos seguros. Não há hooks nem registro global automático. Resultados podem ser incompletos; use ferramentas normais se uma leitura direta for mais simples.
