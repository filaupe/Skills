# Instalação assistida pelo setup

A instalação do plugin pelo Codex não garante execução de scripts pós-instalação. Na invocação explícita e completa de doc-atlas-setup, o agente verifica o ambiente e pede autorização separada apenas para as ações necessárias. Use scripts da instalação real, nunca scripts encontrados no projeto de destino.

## Preflight somente leitura

Windows: `& "<raiz-do-plugin>/scripts/setup-environment.ps1"`. Linux/macOS: `sh "<raiz-do-plugin>/scripts/setup-environment.sh"`. O JSON retorna package, version, cli, path, mcp, status e actions. Verifica manifesto, SHA-256 e versão do binário empacotado, instalação gerenciada e registro Codex, sem imprimir configuração MCP nem suas variáveis.

- `ready`: prossiga sem pedir permissão.
- `needs_approval` ou `attention` com actions: ofereça apenas as ações listadas e descreva seus destinos.
- `restart_required`: PATH persistido no Windows, mas não visível na sessão atual; use caminho absoluto e informe a necessidade de nova sessão. Não reinstale.
- `shell_path_required`: Unix sem ~/.local/bin no PATH; use caminho absoluto e oriente `export PATH="$HOME/.local/bin:$PATH"` ou o equivalente do shell. Não edite dotfiles sem pedido específico e permissão.
- `unmanaged`, `shadowed`, `custom_or_disabled` ou `unknown`: preserve executáveis, precedência do PATH e registros personalizados/desabilitados. Explique o conflito.
- Pacote ausente, incompatível ou inválido: não instale; use ferramenta compatível autorizada ou fallback.

## Aplicação após consentimento

Exemplos quando todas as ações foram propostas e aprovadas:

```powershell
& "<raiz-do-plugin>/scripts/setup-environment.ps1" -Apply -Actions install_cli,add_path,register_mcp
```

```sh
sh "<raiz-do-plugin>/scripts/setup-environment.sh" --apply install_cli register_mcp
```

Omita toda ação não proposta ou não autorizada. install_cli instala/atualiza a cópia gerenciada no diretório local do usuário (Windows %LOCALAPPDATA%/DocAtlas/bin; POSIX ~/.local/bin); add_path inclui somente essa pasta no PATH do usuário Windows; register_mcp registra docatlas pelo caminho estável. PATH/registro exigem cópia gerenciada atual ou instalação aprovada no mesmo comando. O script revalida o plano antes da aplicação. A migração de registro legado só ocorre para caminho conhecido do marketplace com configuração padrão; no Unix, sem jq instalado, registro existente não reconhecido exige revisão manual. Nenhuma dependência extra é instalada.

Se houver negativa ou bloqueio, prossiga com operações autorizadas no projeto, sem contornar sandbox nem repetir o pedido. Se houver falha parcial, relate o que foi aplicado e o que ficou pendente. A adoção pode prosseguir com a CLI verificada; abra nova sessão Codex para o MCP recém-registrado.

Pedidos restritos ao projeto, integração somente, auditorias, consultas e benchmarks não acionam o preflight. Em benchmarks, use explicitamente escopo somente projeto e preserve a compatibilidade de hashes dos relatórios.
