# Skills

Marketplace de plugins e skills para agentes de IA no Codex.

| Plugin | Versão | Descrição |
| --- | --- | --- |
| [DocAtlas](plugins/doc-atlas/skills/doc-atlas/SKILL.md) | 0.6.0 | Adoção documental, migração e inteligência local de projetos. |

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
$plugin = Join-Path $homeCodex 'plugins/cache/filaupe-skills/doc-atlas/0.6.0'
& (Join-Path $plugin 'scripts/register-mcp.ps1')
```

Linux/macOS:

```sh
sh "${CODEX_HOME:-$HOME/.codex}/plugins/cache/filaupe-skills/doc-atlas/0.6.0/scripts/register-mcp.sh"
```

O registro é independente da instalação da skill. Não fixe o cwd na pasta do plugin. Abra uma nova sessão no projeto. Não há hooks ou mudanças no AGENTS global. Use `codex mcp remove docatlas` para remover o servidor. Consulte [MCP](plugins/doc-atlas/skills/doc-atlas/references/mcp.md) e [perfil compacto opcional](plugins/doc-atlas/skills/doc-atlas/references/ativacao.md).

## Uso: adote uma vez, consulte normalmente

No projeto a adotar, invoque:

```text
Use $doc-atlas para adotar ou atualizar este projeto.
```

A invocação explícita sem tarefa mais restrita inicia o setup: identifica o hub, cria somente documentação sustentada por fatos reais, organiza ou migra schema legado para schema 2, instala ou atualiza um único guia persistente no AGENTS.md raiz e insere o link no README. Preserva instruções personalizadas, fatos e autoria; valida antes e depois da migração. Reexecutar uma adoção correta não deve regravar arquivos. Consultas e auditorias somente leitura nunca iniciam setup.

| Operação | Exemplo |
| --- | --- |
| Adoção | Use $doc-atlas para adotar ou atualizar este projeto. |
| Consulta | Qual é o contrato de sessão? Confira código e documentação. |
| Impacto | Quais documentos devem ser revistos se eu renomear este arquivo? |
| Auditoria | Audite links e documentos órfãos sem editar. |
| Manutenção | Atualize somente a documentação afetada por esta mudança. |

Na próxima versão em desenvolvimento, o guia de adoção instala um protocolo obrigatório de primeira recuperação pela DocAtlas em tarefas pertinentes, com fallback MCP → CLI → índice e exceções para leituras simples ou contexto suficiente. Não é necessário invocar a skill novamente nas sessões posteriores. O schema documental permanece 2; migre o guia em projetos existentes por uma nova adoção. Veja [adoção](plugins/doc-atlas/skills/doc-atlas/references/adocao.md) e [estrutura](plugins/doc-atlas/skills/doc-atlas/references/estrutura.md).

## Núcleo nativo 0.6.0

- Busca BM25 por seções (Tantivy), aliases, referências ao código, relações e cache incremental; persistência opcional fora do projeto, controlada pelo host.
- `project_context` reúne recuperação documental, descoberta de símbolos, mapas de arquivos, análise de impacto, auditoria e leitura de seções. Ferramentas anteriores permanecem disponíveis.
- Tree-sitter para C#, TypeScript/TSX, JavaScript, Python e Rust. Análise sintática, não resolução semântica nem grafo de chamadas.
- Grafo de relações explícitas, backlinks, dependências e candidatos a impacto. Nenhuma escrita automática em consultas.

O schema documental continua 2; o guia possui versão própria. Adoção e organização são executadas pelo agente conforme permissões do projeto. Rust/MCP são somente leitura em relação aos arquivos do projeto. Resultados podem ser incompletos. Consulte [índice e grafo](plugins/doc-atlas/skills/doc-atlas/references/conhecimento.md), [código e impacto](plugins/doc-atlas/skills/doc-atlas/references/codigo-e-impacto.md) e [CLI](plugins/doc-atlas/skills/doc-atlas/references/nativo.md).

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
