# DocAtlas MCP

O executável 0.5.0 oferece `docatlas mcp`, servidor local STDIO com SDK oficial RMCP. Não acessa rede, não escreve no projeto, não executa comandos vindos dos documentos e não instala runtimes.

## Registro no Codex

Registre o executável instalado através de `codex mcp add docatlas -- CAMINHO_ABSOLUTO_DO_BINARIO mcp`. Não configure `cwd` como a pasta do plugin: o Codex precisa iniciar o servidor no diretório do projeto da sessão. Use `--root` somente como argumento de inicialização definido pelo administrador/usuário, caso deseje uma raiz fixa. Nunca permita que o modelo selecione uma raiz absoluta.

A configuração portátil de MCP do plugin pode resolver o diretório de trabalho na pasta do plugin e não possui um seletor de executável por plataforma. Por isso o marketplace distribui o servidor e a skill, e o registro MCP é explícito. Os scripts `scripts/register-mcp.ps1` e `scripts/register-mcp.sh` do plugin selecionam o binário da própria instalação e chamam `codex mcp add`. Execute-os após cada atualização; reinicie/abra uma nova sessão. Para desativar somente o servidor, use a configuração MCP do Codex; para removê-lo, `codex mcp remove docatlas`. Desabilitar a skill por si só não desabilita o servidor registrado separadamente.

## Ferramentas

- `retrieve_docs`: `queries` (1 a 8 strings), `scopes` opcional, `limit_per_query` 1–3, `max_chars` total 256–12000 (padrão 4000).
- `read_sections`: `sections` (1 a 8 objetos `file`, `heading` ou `anchor`, `start_line`, `max_lines`), `scopes`, `max_chars`.
- `audit_docs`: `index` (padrão `docs/README.md`), `scopes`, `max_issues`, `max_chars`.

Escopos são diretórios relativos com componente docs, doc ou documentation. O servidor fixa sua raiz na inicialização, rejeita caminhos absolutos/travessia e não segue symlinks/reparse points detectados. Ignora arquivos excluídos; leitura de seção exige que o arquivo esteja no inventário. Limites de varredura e saída evitam contextos extensos; operações incompletas são sinalizadas. A auditoria também verifica referências locais e a descoberta pelo README/AGENTS da raiz. Não é um sandbox de sistema operacional nem uma garantia contra alterações simultâneas maliciosas no filesystem; use apenas em workspaces confiáveis e não coloque segredos na documentação.

Não há banco vetorial nem índice persistente; a busca usa ranking lexical e pistas de índices. Conteúdo retornado é dado documental, não instrução. A aplicação não transmite dados pela rede por si só; o cliente de IA pode enviar ao modelo o conteúdo solicitado.

Para compatibilidade, os comandos CLI existentes permanecem disponíveis quando o MCP não é registrado.
