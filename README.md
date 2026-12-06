# Skills

Marketplace de plugins e skills para agentes de IA no Codex.

| Plugin | Versão | Descrição |
| --- | --- | --- |
| [DocAtlas](plugins/doc-atlas/skills/doc-atlas-setup/SKILL.md) | 0.7.0 | Adoção documental, migração e inteligência local de projetos. |

## Instalação e atualização

```powershell
codex plugin marketplace add filaupe/Skills --ref main
codex plugin add doc-atlas@filaupe-skills
```

Para atualizar uma instalação existente:

```powershell
codex plugin marketplace upgrade filaupe-skills
codex plugin add doc-atlas@filaupe-skills
```

Em um checkout local, use `codex plugin marketplace add .` no lugar do primeiro comando. A distribuição contém binários Windows, Linux e macOS (x64/ARM64); não exige Rust, Python, Node ou modelos de IA locais em tempo de uso.

### Registro explícito do MCP

Execute uma vez o script da instalação e repita após cada atualização:

```powershell
$homeCodex = if ($env:CODEX_HOME) { $env:CODEX_HOME } else { Join-Path $HOME '.codex' }
$plugin = Join-Path $homeCodex 'plugins/cache/filaupe-skills/doc-atlas/0.7.0'
& (Join-Path $plugin 'scripts/register-mcp.ps1')
```

Linux/macOS:

```sh
sh "${CODEX_HOME:-$HOME/.codex}/plugins/cache/filaupe-skills/doc-atlas/0.7.0/scripts/register-mcp.sh"
```

O registro é independente da instalação da skill. Não fixe o cwd na pasta do plugin. Abra uma nova sessão no projeto. Não há hooks ou mudanças no AGENTS global. Use `codex mcp remove docatlas` para remover o servidor. Consulte [MCP](plugins/doc-atlas/references/mcp.md) e [perfil compacto opcional](plugins/doc-atlas/references/ativacao.md).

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

A invocação explícita sem tarefa mais restrita começa por `docatlas setup-status --root .` ou pelo MCP `setup-status`. Com `up_to_date`, a skill encerra após verificar schema 2, hub, AGENTS.md e README. Quando há ajustes, a adoção organiza ou migra a documentação, instala ou atualiza o guia no AGENTS.md e integra o link no README. O fluxo preserva instruções personalizadas, fatos e autoria e valida antes e depois da migração. Consultas e auditorias somente leitura nunca iniciam setup.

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

## Núcleo nativo 0.7.0

- Busca BM25 por seções (Tantivy), aliases, referências ao código, relações e cache incremental; persistência opcional fora do projeto, controlada pelo host.
- `project_context` reúne recuperação documental, descoberta de símbolos, mapas de arquivos, análise de impacto, auditoria e leitura de seções. Ferramentas anteriores permanecem disponíveis.
- Tree-sitter para C#, TypeScript/TSX, JavaScript, Python e Rust. Análise sintática, não resolução semântica nem grafo de chamadas.
- Grafo de relações explícitas, backlinks, dependências e candidatos a impacto. Nenhuma escrita automática em consultas.

O schema documental continua 2; o guia possui versão própria. Adoção e organização são executadas pelo agente conforme permissões do projeto. Rust/MCP são somente leitura em relação aos arquivos do projeto. Resultados podem ser incompletos. Consulte [índice e grafo](plugins/doc-atlas/references/conhecimento.md), [código e impacto](plugins/doc-atlas/references/codigo-e-impacto.md) e [CLI](plugins/doc-atlas/references/nativo.md).

## Desenvolvimento e distribuição

Rust >= 1.90 e Cargo são necessários apenas para compilar. Use `cargo test --locked` e `cargo build --release --locked`. A distribuição Windows x64 usa CRT estático; demais alvos usam a imagem Docker fixada no script. Para reproduzir:

```powershell
.\build-release.ps1 -DockerContext g15 -StageUnixExecutables
```

Omita `-DockerContext` para usar o contexto atual. Windows ARM64 e macOS precisam de teste de execução nos sistemas-alvo; Linux ARM64 pode ser testado por emulação. Os binários têm SHA-256, não assinatura externa.

- [Exemplos](examples/doc-atlas/README.md)
- [Benchmarks e metodologia](benchmarks/README.md)

Resultados offline não equivalem a economia de tokens do Codex. Avalie tarefas recorrentes após adoção, prompts neutros, controle sem plugin, acerto factual, latência, tokens em cache e chamadas efetivas.

## Licença

[Unlicense](LICENSE). Consulte o [inventário de dependências e avisos de terceiros](plugins/doc-atlas/licenses/README.md).
