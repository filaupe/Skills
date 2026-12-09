# Integrações locais

As três integrações usam o mesmo executável, MCP e skills de `plugins/doc-atlas`. O servidor mantém a raiz selecionada na inicialização; não aceite uma raiz enviada por ferramenta. Para cada projeto autorizado, substitua os dois caminhos absolutos no exemplo do cliente e mescle a entrada `docatlas` sem sobrescrever outros servidores. No Claude Code, use `.mcp.json` na raiz; no Antigravity, `.agents/mcp_config.json`.

O pacote contém manifestos nativos em `.claude-plugin` e `.antigravity-plugin`, ambos apontando para as skills compartilhadas na raiz do pacote. Preserve também `references` e `scripts`. Confira a versão e o SHA-256 do executável antes de configurá-lo; não instale nem altere a configuração pessoal automaticamente.

No Claude Code, a integração do projeto usa `CLAUDE.md`: copie o protocolo gerenciado documentado em `plugins/doc-atlas/references/adocao.md`, trocando apenas os marcadores para `doc-atlas:claude` e `/doc-atlas:claude`. No Antigravity, use o guia existente em `AGENTS.md`. Execute `docatlas setup-status --root CAMINHO --client claude` ou `--client antigravity` para inspecionar o projeto. `client_availability: unknown` não comprova instalação ou conexão do cliente.

O cache persistente de índices continua opcional e pode cair para memória sob concorrência. Consulte o README principal para limites de publicação e testes de marketplace.
