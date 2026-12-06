# Ativação contextual da DocAtlas

## Perfil compacto (Codex)

O servidor preserva as sete ferramentas para compatibilidade. Para uso cotidiano, exponha apenas `project_context`, que reúne busca documental, símbolos, mapas sintáticos, impacto, auditoria e leitura de seções. No Codex CLI 0.172.0, em uma configuração de MCP `docatlas` já registrada, os seguintes campos podem ser configurados pelo usuário:

```toml
[mcp_servers.docatlas]
enabled_tools = ["project_context"]
omit_tools_from = ["deferred", "code_mode"]
startup_readiness = "connection"
```

Acrescente esses campos à tabela existente, sem substituir `command`, `args` ou outras opções. Não duplique a tabela. A exposição direta reduz uma etapa de descoberta e facilita cumprir o protocolo instalado no AGENTS.md; não altere a configuração de outros MCPs. Para usar também ferramentas especializadas, acrescente seus nomes a `enabled_tools` ou remova a lista. Confira a compatibilidade na versão do Codex utilizada.

## Integração por projeto

A adoção explícita com $doc-atlas-setup cria/organiza ou migra a documentação e instala/atualiza o guia persistente no AGENTS.md, conforme [adoção](adocao.md). Essa etapa é obrigatória durante setup/migração, não um ajuste opcional posterior. Limite a escrita ao projeto solicitado; consulta, auditoria e descoberta automática não escrevem instruções. O guia exige primeira recuperação pela DocAtlas nas tarefas pertinentes, com fallback limitado MCP → CLI → índice e exceções para leituras triviais ou contexto suficiente. A invocação inicial instala a política; sessões seguintes não dependem de descobrir a skill.

Para avaliar uso normal, execute primeiro a adoção e teste o cumprimento do guia em novas sessões. Classifique primeira recuperação DocAtlas, fallback legítimo, descumprimento e uso indevido nas exceções. Compare tarefas de mesma dificuldade e mesmos fatos, com organização equivalente e sem o protocolo no controle. Não contabilize uma resposta incorreta como economia. Separe custo único de setup de eficiência recorrente.

## Entradas compactas

- `queries`: assuntos documentais; `symbols`: identificadores reais; `files`: caminhos de código para mapa sintático.
- `changed`: caminhos de arquivos alterados ou a alterar; retorna vínculos explícitos e dependências documentais.
- `audit_index`: caminho do índice a auditar, por exemplo `docs/README.md`.
- `sections`: seções conhecidas (file, heading/anchor ou start_line).
- `scopes`: escopos documentais opcionais; `max_chars`: orçamento global (padrão adaptativo 1200–4000, ajustado ao intervalo 256–12000).

As operações usam limites internos seguros. O parâmetro `request` aceita uma pergunta natural no lugar de entradas estruturadas; `expand: true` amplia somente quando necessário. O CLI oferece `--request` e `--expand`. Não há hooks nem registro global automático. Resultados podem ser incompletos; use ferramentas normais se uma leitura direta for mais simples.

A integração do protocolo pode ser realizada independentemente da migração: um guia instalado não certifica schema 2. Se o hub existir e a estrutura ainda estiver pendente, use recuperação de contexto verificando resultados e avisos. Uma nova consulta não deve iniciar migração automaticamente.
