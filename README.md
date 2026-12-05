# Skills

Marketplace de plugins e skills para agentes de IA no Codex.

## Plugins

| Plugin | Versão | Descrição |
| --- | --- | --- |
| [DocAtlas](plugins/doc-atlas/skills/doc-atlas/SKILL.md) | 0.2.0 | Engenharia de contexto documental: recuperação progressiva, organização adaptativa, auditoria e manutenção incremental. |

## Instalação no Codex

### A partir de um clone local

Na raiz deste repositório, execute:

```powershell
codex plugin marketplace add .
codex plugin add doc-atlas@filaupe-skills
```

Como alternativa ao segundo comando, abra o diretório de plugins no aplicativo Codex, selecione **Filaupe Skills** e instale **DocAtlas**.

### A partir do GitHub

Após a publicação, substitua o endereço de exemplo pelo endereço real do repositório:

```powershell
codex plugin marketplace add https://github.com/OWNER/REPOSITORY.git
codex plugin add doc-atlas@filaupe-skills
```

Para consultar ou atualizar o catálogo:

```powershell
codex plugin marketplace list
codex plugin marketplace upgrade filaupe-skills
```

## DocAtlas: uso

Em uma sessão do projeto desejado, selecione a skill DocAtlas ou invoque `$doc-atlas` quando disponível. Não é necessário usar a skill para todas as tarefas.

| Operação | Exemplo |
| --- | --- |
| retrieve | Localize a documentação sobre autenticação; leia só a seção pertinente. |
| audit | Audite a cobertura e os links documentais sem modificar arquivos. |
| organize | Adapte a documentação para índices compactos, preservando fatos e autoria. |
| maintain | Atualize apenas os documentos e índices afetados por esta alteração. |

O schema 2 preserva projetos já estruturados, usa um hub único com índices hierárquicos sob demanda, mantém instruções AGENTS compactas e não exige metadados de responsável ou status. Em documentos comuns, front matter é opcional. Migrações do schema 1 preservam fatos, créditos, links e IDs existentes; versões superiores não são rebaixadas.

A skill é declarativa e funciona com ferramentas nativas de arquivos. Python 3.10+, ripgrep e RTK são opcionais; não há dependência de servidor MCP, embeddings ou banco de dados. A compatibilidade do marketplace foi testada no Codex; outros agentes que suportem Agent Skills precisam de sua instalação correspondente.

## Validação e exemplos

Na raiz deste repositório:

```powershell
python -B -m unittest discover -s tests -v
python -B plugins/doc-atlas/skills/doc-atlas/scripts/validate.py --root examples/doc-atlas/small-project
python -B plugins/doc-atlas/skills/doc-atlas/scripts/validate.py --root examples/doc-atlas/large-project
```

Para validar seu próprio projeto, use o caminho real da skill instalada ou clonada:

```powershell
python -B plugins/doc-atlas/skills/doc-atlas/scripts/validate.py --root "CAMINHO_DO_PROJETO" --index docs/README.md --json
```

Consulte `--help` para caminhos de hub alternativos, múltiplos escopos, exclusões e verificação prévia de migração. O validador é somente leitura, suporta links Markdown inline e um subconjunto simples de YAML/âncoras; casos complexos, links de referência e semântica exigem revisão manual.

- [Exemplos de navegação](examples/doc-atlas/README.md)
- [Benchmark e metodologia](benchmarks/README.md)
- [Resultado offline](benchmarks/results/offline-240.json)

O benchmark offline não mede tokens reais; o modo opcional com Codex usa quota. Não há garantia universal de economia de tokens ou tempo.

## Licença

[Unlicense](LICENSE).
