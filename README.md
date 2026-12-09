# Skills

Marketplace de plugins e skills para agentes de IA no Codex.

| Plugin | Versão | Descrição |
| --- | --- | --- |
| [DocAtlas](plugins/doc-atlas/skills/doc-atlas-setup/SKILL.md) | 0.8.0-beta.4 (pré-release) | Adoção documental, migração e inteligência local de projetos. |

## Novidades da 0.8.0-beta.4

- Metricas detalhadas de cobertura, compactacao de evidencias e motivos de limitacao, separadas de economia real de tokens.
- Recuperacao de linhas extensas, deduplicacao no lote e orcamento adaptativo de contexto.
- Exportacao de relatorios e catalogos para arquivos privados, com stdout resumido.
- Cache persistente opt-in para CLI/MCP via `DOCATLAS_CACHE_DIR`, mantendo o padrao em memoria.

## Novidades da 0.8.0-beta.3

- Gerenciamento privado por projeto via `docatlas link-policy status|grant|revoke`, com autorização explícita para alterações.
- Paridade opt-in com o MCP via `--use-link-policy`; diagnóstico `restricted_link` sem tornar os destinos pesquisáveis.
- Setup assistido e seguro para links restritos. Consulte [política de links](plugins/doc-atlas/references/mcp.md#links-restritos-e-política-privada-por-projeto).

## Novidades da 0.8.0-beta.1

- Adoção incremental com `setup-status`: encerra quando o projeto já está atualizado.
- Integrações por projeto para Claude Code e Antigravity: consulte [integrações](plugins/doc-atlas/references/integracoes.md). O status do cliente não comprova instalação ou conexão.
- `validate --force` executa validação integral; `validate --changed` tenta reaproveitar análise anterior e informa fallback. O cache persistente de validação exige `DOCATLAS_VALIDATION_CACHE_DIR` privado e fora do projeto; sem ele, não há compartilhamento persistente entre processos.
- Protocolo v6 de recuperação de código/documentação e persistência incremental do índice de símbolos.
- Instalação assistida de CLI/PATH/MCP com consentimento explícito, sem sobrescrever configurações personalizadas.
- `docatlas gain` e `docatlas stats`: métricas locais em SQLite, filtros por projeto/período e análise opcional de logs Codex.

Esta é uma pré-release para validação prática, não a versão estável. Veja o [changelog](plugins/doc-atlas/CHANGELOG.md), a [documentação de instalação](plugins/doc-atlas/references/instalacao.md) e a [metodologia de benchmarks](benchmarks/README.md).

## Distribuição desta pré-release

O pacote inclui seis executáveis. Consulte [proveniência e status dos builds](plugins/doc-atlas/bin/BUILD-STATUS.json) e [SHA-256](plugins/doc-atlas/bin/SHA256SUMS). Os binários não possuem assinatura externa.

## Instalação e atualização

```powershell
codex plugin marketplace add filaupe/Skills --ref marketplace
codex plugin add doc-atlas@filaupe-skills
```

Para atualizar uma instalação existente que já usa a branch marketplace:

```powershell
codex plugin marketplace upgrade filaupe-skills
codex plugin add doc-atlas@filaupe-skills
```

A branch marketplace é o canal de distribuição dos pacotes verificados. Se a origem antiga do marketplace aponta para main, migre uma vez o registro, pois o Codex recusa adicionar a mesma origem com outro ref. Consulte as notas da [pré-release](https://github.com/filaupe/Skills/releases) para saber quais plataformas foram efetivamente publicadas. A branch main contém o código-fonte e pode conter binários de uma versão anterior; os instaladores recusam binários com versão diferente do manifesto. O projeto suporta builds para Windows, Linux e macOS (x64/ARM64). Nas plataformas empacotadas, o CLI não exige Rust, Python, Node ou modelos de IA locais em tempo de uso.

Para desenvolvimento, siga [AGENTS.md](AGENTS.md): execute os testes de código localmente, faça commit e push e confirme a publicação do pacote no repositório remoto antes de testar a instalação ou atualização do marketplace no Codex. Se precisar validar um candidato separado, use uma branch remota dedicada, sem instalar um segundo marketplace simultaneamente. Não crie marketplaces locais. Se a publicação falhar, mantenha a versão oficial instalada e reporte a pendência.

Migração da origem antiga (somente para quem já adicionou filaupe-skills sem a ref marketplace):

```powershell
codex plugin marketplace remove filaupe-skills
codex plugin marketplace add filaupe/Skills --ref marketplace
codex plugin add doc-atlas@filaupe-skills
```

A remoção acima afeta apenas o marketplace filaupe-skills; não remova outros marketplaces. O CLI gerenciado, o banco de métricas e o registro MCP por caminho estável são independentes.

### Instalação do CLI no PATH e registro do MCP

Execute uma vez o script da instalação (ajuste a versão ao pacote instalado) e repita após cada atualização. No Windows, ele copia o executável para %LOCALAPPDATA%/DocAtlas/bin, inclui o diretório no PATH do usuário e registra o MCP pelo caminho estável. Use -NoPath para não modificar o PATH ou -SkipCliInstall para registrar diretamente o pacote. Linux/macOS instalam em ~/.local/bin; se a pasta não estiver no PATH, o script imprime a instrução de exportação. O Codex não garante alteração do PATH global ao instalar apenas o plugin; não usamos hooks automáticos para isso.

```powershell
$homeCodex = if ($env:CODEX_HOME) { $env:CODEX_HOME } else { Join-Path $HOME '.codex' }
$plugin = Join-Path $homeCodex 'plugins/cache/filaupe-skills/doc-atlas/0.8.0-beta.4'
& (Join-Path $plugin 'scripts/register-mcp.ps1')
```

Linux/macOS:

```sh
sh "${CODEX_HOME:-$HOME/.codex}/plugins/cache/filaupe-skills/doc-atlas/0.8.0-beta.4/scripts/register-mcp.sh"
```

O registro é independente da instalação da skill. Não fixe o cwd na pasta do plugin. Abra uma nova sessão no projeto. Não há hooks ou mudanças no AGENTS global. Use `codex mcp remove docatlas` para remover o servidor. Consulte [MCP](plugins/doc-atlas/references/mcp.md) e [perfil compacto opcional](plugins/doc-atlas/references/ativacao.md).

## Monitoramento local

```powershell
docatlas gain
docatlas stats --global
docatlas stats --project --days 7
docatlas stats --json
docatlas stats --codex-log "C:/path/to/session.jsonl"
```

As chamadas CLI e MCP gravam somente dados numéricos e identificadores com hash salgado, no SQLite local. Não há envio de telemetria, nem leitura automática de históricos do Codex. A comparação `gain` é uma estimativa de contexto (bytes UTF-8 / 4), usando o tamanho integral dos arquivos selecionados como evidência; não mede economia causal de tokens do agente. Para medir tokens reais, forneça explicitamente um log JSONL. Consulte [monitoramento](plugins/doc-atlas/references/monitoramento.md).

O histórico inicia no primeiro uso bem-sucedido com coleta habilitada. Para acompanhar um projeto, execute `docatlas stats --project --days 7` dentro de sua raiz. A coleta depende de permissão de escrita no diretório local de métricas; uma falha de coleta não impede a consulta. Os exemplos sintéticos de benchmark não devem contaminar o histórico operacional. Use `$env:DOCATLAS_METRICS = '0'` no PowerShell quando desejar desabilitar a coleta.

## Instalação assistida na primeira adoção

Se preferir não executar os instaladores manualmente, invoque `$doc-atlas-setup` após instalar o plugin. O agente verifica CLI, PATH e MCP sem escrita e pede autorização apenas para as ações necessárias. Se tiver acabado de instalar/atualizar o CLI ou o MCP, abra uma nova sessão Codex para carregar a configuração. Se o ambiente estiver pronto, não pede permissão. A negativa não impede a adoção com ferramentas compatíveis. Veja [instalação assistida](plugins/doc-atlas/references/instalacao.md).

## Uso: adote uma vez, consulte normalmente

### Skills

| Skill | Responsabilidade |
| --- | --- |
| [`$doc-atlas-setup`](plugins/doc-atlas/skills/doc-atlas-setup/SKILL.md) | Adoção inicial, organização, migração e instalação do protocolo no AGENTS.md. |
| [`$doc-atlas-audit`](plugins/doc-atlas/skills/doc-atlas-audit/SKILL.md) | Diagnóstico documental somente leitura. |
| [`$doc-atlas-maintain`](plugins/doc-atlas/skills/doc-atlas-maintain/SKILL.md) | Atualizações incrementais da documentação e dos índices afetados. |

Não há skill de busca: o AGENTS.md orienta o uso direto do MCP/CLI nas tarefas pertinentes. As três skills compartilham `plugins/doc-atlas/references/` e `plugins/doc-atlas/bin/`, sem cópias dos executáveis.

No projeto a adotar, invoque:

```text
Use $doc-atlas-setup para adotar ou atualizar este projeto.
```

Após o preflight de ambiente (quando aplicável), a verificação do projeto começa por `docatlas setup-status --root .` ou pelo MCP `setup-status`. Com `up_to_date`, a skill encerra após verificar schema 2, hub, AGENTS.md e README. Quando há ajustes, a adoção organiza ou migra a documentação, instala ou atualiza o guia no AGENTS.md e integra o link no README. O fluxo preserva instruções personalizadas, fatos e autoria e valida antes e depois da migração. Consultas e auditorias somente leitura nunca iniciam setup.

| Operação | Exemplo |
| --- | --- |
| Adoção | Use $doc-atlas-setup para adotar ou atualizar este projeto. |
| Consulta | Qual é o contrato de sessão? Confira código e documentação. |
| Impacto | Quais documentos devem ser revistos se eu renomear este arquivo? |
| Auditoria | Use $doc-atlas-audit para auditar links e documentos órfãos sem editar. |
| Manutenção | Use $doc-atlas-maintain para atualizar somente a documentação afetada. |

O guia de adoção instala um protocolo obrigatório de primeira recuperação pela DocAtlas em tarefas pertinentes, com fallback MCP → CLI → índice e exceções para leituras simples ou contexto suficiente. Não é necessário invocar a skill novamente nas sessões posteriores. O schema documental permanece 2; migre o guia em projetos existentes por uma nova adoção. Veja [adoção](plugins/doc-atlas/references/adocao.md) e [estrutura](plugins/doc-atlas/references/estrutura.md).

### Adoção segura

Migração conduzida pelo agente com diagnóstico inicial, preparação em cópia isolada, validação e plano reversível. O protocolo no AGENTS.md pode ser instalado independentemente da conformidade documental. Catálogos de acervo opcionais permitem preservar originais históricos nos caminhos existentes. O núcleo Rust permanece somente leitura. Veja [transação](plugins/doc-atlas/references/transacao.md) e [estrutura](plugins/doc-atlas/references/estrutura.md).

## Núcleo nativo 0.8.0-beta.4

- Busca BM25 por seções (Tantivy), aliases, referências ao código, relações e cache incremental; persistência opcional fora do projeto, controlada pelo host.
- `project_context` reúne recuperação documental, descoberta de símbolos, mapas de arquivos, análise de impacto, auditoria e leitura de seções. Ferramentas anteriores permanecem disponíveis.
- Tree-sitter para C#, TypeScript/TSX, JavaScript, Python e Rust. Análise sintática, não resolução semântica nem grafo de chamadas.
- Grafo de relações explícitas, backlinks, dependências e candidatos a impacto. Nenhuma escrita automática em consultas.

O schema documental continua 2; o guia possui versão própria. Adoção e organização são executadas pelo agente conforme permissões do projeto. Rust/MCP são somente leitura em relação aos arquivos do projeto. Resultados podem ser incompletos. Consulte [índice e grafo](plugins/doc-atlas/references/conhecimento.md), [código e impacto](plugins/doc-atlas/references/codigo-e-impacto.md) e [CLI](plugins/doc-atlas/references/nativo.md).

## Desenvolvimento e distribuição

Rust >= 1.90 e Cargo são necessários apenas para compilar. Use `cargo test --locked` e `cargo build --release --locked`. O executável Windows x64 usa CRT estático. Os builds multiplataforma usam a matriz nativa de GitHub Actions ou, alternativamente, a imagem Docker fixada no script. Para reproduzir:

```powershell
.\build-release.ps1 -DockerContext g15 -StageUnixExecutables
```

Omita `-DockerContext` para usar o contexto atual. Windows ARM64 e macOS precisam de teste de execução nos sistemas-alvo; Linux ARM64 pode ser testado por emulação. Os binários têm SHA-256, não assinatura externa.

- [Exemplos](examples/doc-atlas/README.md)
- [Benchmarks e metodologia](benchmarks/README.md)

Os resultados históricos da candidata inicial demonstraram 18/21 tarefas conformes ao critério estrito (85,71%) e redução mediana de 92,47% na persistência do índice de uma alteração. A matriz final com agentes reais foi interrompida; não há comprovação de 80% de economia total no setup nem de 95% de conformidade MCP para a versão publicada. Resultados offline não equivalem a economia de tokens do Codex. Avalie tarefas recorrentes após adoção, prompts neutros, controle sem plugin, acerto factual, latência, tokens em cache e chamadas efetivas.

## Licença

[Unlicense](LICENSE). Consulte o [inventário de dependências e avisos de terceiros](plugins/doc-atlas/licenses/README.md).
