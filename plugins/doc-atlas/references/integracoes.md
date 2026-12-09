# Integrações por cliente

Claude Code e Antigravity usam as mesmas skills e o mesmo executável do Codex. Verifique versão e SHA-256 do executável distribuído. Em um projeto autorizado, configure o servidor `docatlas` com `command` igual ao caminho absoluto do executável e `args` iguais a `["mcp", "--root", "CAMINHO_ABSOLUTO_DO_PROJETO"]`.

No Claude Code, mescle a entrada em `mcpServers` no `.mcp.json` da raiz. No Antigravity, use `.agents/mcp_config.json`. Preserve outras entradas. Os manifestos nativos acompanham o pacote; preserve `skills`, `references` e `scripts` juntos. Não instale nem altere configurações pessoais sem autorização.

Para Claude Code, copie o protocolo de [adoção](adocao.md) em `CLAUDE.md`, usando os marcadores `<!-- doc-atlas:claude -->` e `<!-- /doc-atlas:claude -->`. Para Antigravity use o guia `AGENTS.md`. Confira com `docatlas setup-status --root CAMINHO --client claude` ou `--client antigravity`. O resultado `client_availability: unknown` não comprova instalação ou conexão.

O cache persistente de índices continua opcional e pode cair para memória quando outro processo mantém o bloqueio.
