# Núcleo nativo (opcional)

A distribuição completa do marketplace inclui executáveis Rust pré-compilados. Não instale Python, Rust, Cargo, Node, ripgrep ou qualquer runtime para usar a skill. Não faça downloads em tempo de execução.

Localize `bin/` relativamente ao SKILL.md que está efetivamente instalado. Selecione pelo sistema e arquitetura nativos do ambiente em que os comandos serão executados:

| Plataforma | Caminho |
| --- | --- |
| Windows x64 | bin/windows-x64/docatlas.exe |
| Windows ARM64 | bin/windows-arm64/docatlas.exe |
| Linux x64 | bin/linux-x64/docatlas |
| Linux ARM64 | bin/linux-arm64/docatlas |
| macOS Intel | bin/macos-x64/docatlas |
| macOS Apple Silicon | bin/macos-arm64/docatlas |

Use o caminho absoluto real do executável e o diretório do projeto autorizado em `--root`. No Windows, a arquitetura do sistema pode ser consultada com `[System.Runtime.InteropServices.RuntimeInformation]::OSArchitecture`; em Unix, `uname -s` e `uname -m`. WSL usa Linux, não Windows. Não execute binários de plataforma diferente. Não procure executáveis em projetos de terceiros: use somente o binário da instalação confiável da própria skill.

Se o binário não estiver presente, não executar, estiver bloqueado ou a plataforma não for suportada, continue com as ferramentas nativas de arquivos e pesquisa do agente. Não baixe, compile ou instale nada; não contorne controles de segurança. O arquivo SHA256SUMS permite verificar integridade em relação à distribuição, não identidade criptográfica do autor.

## Comandos

Todos os comandos de leitura retornam JSON compacto por padrão. `--pretty` é útil para pessoas, não para economizar contexto. Substitua DOCATLAS pelo caminho real do binário (no PowerShell use o operador de chamada & com caminho entre aspas quando necessário).

```text
DOCATLAS inventory --root PROJECT --scope docs --limit 40
DOCATLAS search --root PROJECT --scope docs --query "termo literal" --limit 10 --max-line-chars 300
DOCATLAS headings --root PROJECT --file docs/area/documento.md
DOCATLAS section --root PROJECT --file docs/area/documento.md --anchor contract --max-lines 60 --max-chars 3000
DOCATLAS section --root PROJECT --file docs/area/documento.md --start-line 42 --max-lines 60 --max-chars 3000
DOCATLAS validate --root PROJECT --index docs/README.md --max-issues 30
```

A pesquisa é literal, insensível a maiúsculas por padrão, com resultados limitados e contagem dos acertos. Priorize escopos estreitos; uma busca ampla ainda pode varrer muitos arquivos. A leitura por seção retorna intervalo, indicação de truncamento e próxima linha quando aplicável. Verifique limites e amplie apenas se necessário. O validador usa um parser Markdown CommonMark e YAML, verifica links/âncoras, cobertura, rotas, ciclos e metadados opcionais; diagnósticos são limitados com contagens totais. `--scope` e `--exclude` são repetíveis. `--allow-legacy` valida a preparação do schema 1 antes do marcador 2. Consulte `--help` quando precisar de outros parâmetros.

O núcleo não acessa rede e não edita documentos. Busca e inventário respeitam regras de ignore e excluem acervos brutos, arquivos ocultos, diretórios gerados e links simbólicos/junctions conhecidos. A validação completa pode verificar referências locais e caminhos fora de um diretório de documentação, sem ler conteúdo fora do escopo autorizado. Não trate diagnósticos como garantia de veracidade semântica; confirme informações relevantes no código. Arquivos Markdown têm limite de leitura de 8 MiB; trate erros e truncamentos explicitamente. Regras de âncoras específicas de geradores podem exigir revisão manual.
