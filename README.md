# Skills

Marketplace de plugins e skills para agentes de IA no Codex.

## Plugins

| Plugin | Descrição |
| --- | --- |
| [DocAtlas](plugins/doc-atlas/skills/doc-atlas/SKILL.md) | Organiza e migra a documentação de projetos com índice por assunto, metadados e navegação direta. |

## Instalação no Codex

### A partir de um clone local

Na raiz deste repositório, execute:

```powershell
codex plugin marketplace add .
codex plugin add doc-atlas@filaupe-skills
```

Como alternativa ao segundo comando, no aplicativo desktop do ChatGPT/Codex, abra o diretório de plugins, selecione o marketplace **Filaupe Skills** e instale **DocAtlas**. Reinicie ou atualize o aplicativo se o catálogo ainda não aparecer.

### A partir do GitHub

Quando o repositório estiver publicado, registre seu endereço Git (substitua o exemplo pelo endereço real):

```powershell
codex plugin marketplace add https://github.com/OWNER/REPOSITORY.git
codex plugin add doc-atlas@filaupe-skills
```

Para consultar ou atualizar o catálogo:

```powershell
codex plugin marketplace list
codex plugin marketplace upgrade filaupe-skills
```

## Uso

Abra uma sessão no projeto desejado e selecione a skill DocAtlas (ou invoque-a pelo nome `$doc-atlas` quando disponível).

Exemplos:
- Organize a documentação deste projeto preservando fatos, autoria e links.
- Analise a estrutura documental sem alterar arquivos.
- Migre a documentação legada para o padrão DocAtlas.

DocAtlas é uma skill declarativa. Ela utiliza as ferramentas de arquivos do agente e não exige um servidor MCP próprio. As regras de organização e migração estão nas referências incluídas na skill.

## Licença

[Unlicense](LICENSE).
