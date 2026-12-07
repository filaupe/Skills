# Análise de código e impacto documental

## Análise sintática sob demanda

O comando `code-symbols` e a ferramenta MCP `code_symbols` analisam arquivos explicitamente selecionados, utilizando as gramáticas Tree-sitter de C#, TypeScript/TSX, JavaScript, Python e Rust. Retornam declarações, nomes qualificados sintaticamente, intervalos de linhas e sintaxe de imports. Em C#, campos e constantes de classe também são declarações; mapas sintáticos antigos dessa linguagem são atualizados sob demanda. Não compilam, executam nem resolvem semanticamente o código. Não inferem um call graph ou dependências de runtime; nomes iguais podem representar símbolos distintos.

CLI: `docatlas code-symbols --root . --file src/Services/AuthService.cs --brief`. MCP: `code_symbols` recebe `files`, `limit` e `max_chars`. No máximo 32 arquivos, 1 MiB por arquivo e 8 MiB de conteúdo por operação, com limites de nós e resultados. Apenas caminhos relativos autorizados, sem symlinks, reparse points, arquivos ignorados ou acervos.


## Descoberta de símbolos e índice incremental

Use o MCP `project_context` com `symbols` ou `docatlas context --symbol NomeDaClasse --brief` para localizar declarações sem conhecer os arquivos. Para desambiguar, use nomes qualificados, `source_scopes` (CLI `--source-scope`) ou um seletor literal `src/modulo.ts#Identificador` em `symbols`/`--symbol` quando o arquivo for conhecido. Se todos os símbolos tiverem caminho explícito, somente os arquivos indicados são analisados, sem varredura ampla ou alteração do índice integral. A saída sinaliza ambiguidades e apresenta alternativas compactas (caminho, linha, nome e tipo); heurísticas de nome de arquivo e contexto de teste são apenas ordenação, não resolução semântica. Namespaces C# de escopo de arquivo entram na qualificação sintática.

A descoberta percorre os arquivos suportados do escopo autorizado e usa um filtro lexical por arquivo; somente candidatos com o identificador exato passam pelo Tree-sitter. O índice incremental reutiliza os filtros e mapas sintáticos com SHA-256 idêntico, atualiza arquivos novos ou alterados e remove os excluídos/ignorados. A persistência mantém um snapshot e registros incrementais verificados por SHA-256; alterações pequenas não regravam o snapshot. Os registros são compactados periodicamente sob limites de quantidade e tamanho; um cache inválido é descartado e reconstruído. A cada consulta são conferidos os hashes dos arquivos: evita-se repetir análise sintática, não toda a leitura. Até oito workers processam lotes limitados no índice frio; o índice aquecido usa até quatro para reduzir contenção de I/O. Chaves candidatas são verificadas em uma passagem lexical. As métricas separam inventário, processamento e persistência. Nenhuma otimização baseada somente em timestamp substitui a conferência de conteúdo. Nenhum trecho de código é armazenado no índice.

A CLI `docatlas locate-symbols --symbol NomeDaClasse --limit 5 --repeat 3` retorna JSON com resultados e estatísticas de reindexação, parsing, reuso, bytes e tempo; `--scope src` restringe a busca. `--cache-dir` absoluto fora do projeto permite reaproveitar os mapas também entre processos. O cache contém nomes, caminhos, linhas e hashes, não é criptografado e deve ficar em diretório privado. No padrão, permanece apenas na sessão MCP. Um cache ocupado ou inválido é descartado ou reconstruído sem comprometer a consulta.

Limites defensivos: até 100 mil arquivos de código, 512 MiB lidos por consulta, 2 MiB por arquivo e 4.096 declarações por arquivo, além do orçamento de nós sintáticos. A saída sinaliza incompletude quando limites/erros impedem cobertura; a ausência de resultado não prova inexistência. O índice não resolve tipos, chamadas ou dependências semanticamente.

## Impacto documental

CLI: `docatlas impact --root . --changed src/Services/AuthService.cs --brief`. Repita `--changed` para outros arquivos. `--git` é uma alternativa explícita na CLI para alterações em relação ao HEAD (inclui staged, unstaged e untracked; renomeações aparecem como remoção/adição). Use a raiz do repositório Git; quando não houver HEAD ou Git disponível, passe os caminhos explicitamente. MCP `impact_docs` recebe `changed`, `scopes`, `depth` (0 a 3), `limit` e `max_chars`; não executa Git.

Tipos de evidência:

- `declared_code_ref`: referência explícita em `code_refs`.
- `explicit_source_link`: hyperlink Markdown para um arquivo alterado.
- `possible_symbol_mention`: nome de declaração encontrado em código inline Markdown. É uma hipótese lexical/sintática, não identificação semântica; não inclui menções em blocos de código.
- `dependent_document`: dependência declarada por `depends_on` alcançável a partir de vínculos explícitos (não propaga menções especulativas).

A lista prioriza referências explícitas, depois dependências declaradas e por último menções. Revise o diff real e o documento antes de alterar qualquer conteúdo. Arquivos removidos ainda podem ter referências declaradas; a análise sintática do arquivo removido é incompleta. O relatório não comprova que um documento está obsoleto, não garante cobertura total e não altera arquivos. Não habilita hooks nem muda a estratégia de ativação automática.

## Cache persistente opcional

O padrão do MCP continua sendo cache em memória por sessão. Para persistir índices entre processos, o host pode iniciar `docatlas mcp --cache-dir CAMINHO_ABSOLUTO_FORA_DO_PROJETO`. A CLI também aceita `find --indexed --cache-dir ...` e `impact --cache-dir ...`. Use uma pasta privada do usuário, fora de repositórios e sem sincronização pública. O cache contém derivados dos documentos, inclusive trechos de conteúdo; não é criptografado. No Windows a pasta herda as permissões de seu diretório pai. Não forneça uma pasta controlada por terceiros.

Cada índice é isolado por raiz, escopos, exclusões e formato. O servidor revalida inventário e SHA-256 a cada recuperação; reutiliza documentos inalterados, reindexa novos/alterados e remove os excluídos. Uma trava impede dois escritores; se o cache estiver indisponível ou ocupado, o mecanismo pode usar memória. O snapshot é substituído atomicamente e sua geração deve corresponder ao índice. O cache não é um sandbox nem proteção contra alteração maliciosa simultânea por outro processo confiável. Para liberar espaço, encerre as sessões e remova apenas os subdiretórios derivados da DocAtlas na pasta de cache escolhida.

## Escopo de uso

Estas operações são somente leitura em relação ao projeto. A adoção e a manutenção autorizadas são executadas pelo agente.

A partir da beta.4, `DOCATLAS_CACHE_DIR` no ambiente do host tambem habilita persistencia para CLI/MCP; `--cache-dir` explicito prevalece. Nao habilite automaticamente para projetos privados.
