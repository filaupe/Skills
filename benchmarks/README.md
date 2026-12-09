# Benchmarks

## Tokens observados por cliente

`python benchmarks/run-agent-pairs.py --plan-only` mostra as 126 execuções planejadas (sete casos, três pares por caso, três clientes) sem iniciar clientes, acessar contas ou gravar logs. `--client`, `--cases` e `--pairs` permitem uma amostra curta.

Para executar, use uma VM ou contêiner de teste sem arquivos, credenciais, instalações pessoais ou configuração gerenciada herdada. No Windows, use Python 3.13 ou superior para que a criação do diretório restrinja a ACL. Disponibilize somente chaves dedicadas à medição, nas variáveis `DOCATLAS_BENCH_CODEX_API_KEY`, `DOCATLAS_BENCH_ANTHROPIC_API_KEY` e `DOCATLAS_BENCH_GEMINI_API_KEY` conforme os clientes selecionados. Informe um JSON local com uma entrada por cliente (`codex`, `claude`, `antigravity`). Cada entrada contém `executable` (caminho absoluto ao binário nativo), `version`, `provider`, `model` (ID completo) e `effort`. Preserve o mesmo perfil por par. O modo de chave do Antigravity usa `modelProvider: gemini` conforme a [documentação de autenticação da CLI](https://antigravity.google/docs/install/?tab=cli).

```text
python benchmarks/run-agent-pairs.py --execute --isolated-host --profiles perfis.json --binary CAMINHO_DOCATLAS --private-output DIRETORIO_NOVO --cases 1 --pairs 1
docatlas usage import --client codex --file DIRETORIO_BRACO/usage.jsonl --manifest DIRETORIO_BRACO/manifest.json
docatlas usage compare --client codex
```

O runner usa cópias novas do exemplo sintético `metadata-project`, ordem alternada e home descartável para cada braço. A configuração do MCP e o bloco gerenciado entram no braço DocAtlas. Os arquivos comuns e o prompt têm hashes iguais por par. Cada manifesto começa com `task_success: null`. Use `markers_match` de `status.json` para triagem. Depois de conferir a resposta nos logs e evidências do fixture, registre explicitamente `true` no manifesto de uma execução bem-sucedida com resposta correta, ou `false` para uma resposta avaliada como incorreta. Reimporte o mesmo braço com o manifesto revisado se já importou a execução pendente. O comparador só usa pares com as duas respostas aprovadas.

Timeouts e erros do cliente ficam registrados no `status.json` e a matriz tenta os braços seguintes. O comando retorna erro ao final se houve falhas. Mudanças no fixture ou falhas ao preparar o ambiente isolado interrompem a execução. Confira também as permissões efetivas e o uso do MCP antes de publicar números.

O diretório de saída precisa estar fora de repositórios e contém logs privados, manifestos e estado temporário. O importador recebe somente arquivos indicados explicitamente. `python benchmarks/test-agent-pairs.py` verifica a matriz e os artefatos com subprocessos simulados. A compatibilidade de flags, autenticação e isolamento depende do cliente instalado e precisa de uma execução real no ambiente dedicado.

## Reexecução e protocolo com agentes reais

Os relatórios de 06/12/2026 registram uma candidata anterior, não a versão publicada: [matriz inicial](results/improvements-initial-20261206.json) e [persistência incremental](results/symbol-persistence-20261206.json). O critério estrito inicial foi atendido em 18/21 tarefas (85,71%); o teste sintético de persistência em Windows x64 obteve redução mediana de 92,47% para um arquivo e 92,34% para quatro. A matriz final não foi concluída por limite de uso; seus resultados parciais não certificam a pré-release. Após a mudança dos binários/skills/prompts, não reutilize checkpoints incompatíveis. Não interprete a estimativa de contexto `gain` como economia medida de tokens.

`run-improvements.ps1` compara em pares uma versão anterior e a candidata, com binários e diretórios do plugin fornecidos explicitamente:

```powershell
./benchmarks/run-improvements.ps1 -CodexHome CAMINHO_ISOLADO_AUTENTICADO -BaselineBinary CAMINHO_BINARIO_ANTERIOR -BaselinePlugin CAMINHO_PLUGIN_ANTERIOR -CandidateBinary target/release/docatlas.exe -CandidatePlugin plugins/doc-atlas
```

Use um `CODEX_HOME` separado, previamente autenticado pelo titular, sem copiar credenciais nem usar links para o diretório pessoal. O runner recusa o diretório pessoal porque processos Codex podem atualizar skills e limpar logs nele. Os agentes rodam sequencialmente em projetos sintéticos de `target/`; o runner preserva os hashes dos fixtures e registra tokens, acerto por marcadores, primeira recuperação, argumentos MCP e acionamento do status. A configuração padrão executa três pares de reexecução e 21 tarefas pertinentes por versão; `-CaseLimit 1 -SetupRepetitions 1` permite uma checagem rápida. O relatório sanitizado e os eventos brutos permanecem em `target/`; estes últimos podem conter caminhos locais. A amostra e o cache compartilhado limitam as conclusões. Compare tokens apenas entre pares com respostas corretas e não interprete caracteres como tokens.

`protocol_ok` exige os campos estruturados esperados na primeira chamada; é uma medida mais estrita que a política v5, que também admite `request`. Chamadas naturais e fallback após falha são contabilizados separadamente. Execute `./scripts/test-improvements-scoring.ps1` para verificar os critérios do avaliador.

### Retomada sem repetir os agentes

Após uma interrupção, repita a invocação original acrescentando `-ResumeReport target/docatlas-improvements/<id>/report.json`. O runner cria um novo relatório, preserva os resultados e logs anteriores e retenta apenas casos não avaliados por limite de uso ou autenticação. Falhas de precisão, conformidade e timeout não são descartadas. Não altere os binários, referências, skill, modelo ou parâmetros da matriz entre retomadas. Checkpoints legados exigem o timeout padrão original; os novos também conferem o digest da suite.

- `-PlanOnly`: valida o checkpoint sem iniciar Codex.
- `-MaxNewRuns 4`: limita a quatro novas execuções individuais, não quatro pares.
- `remaining_runs`: execuções pendentes; `interrupted_attempts`: histórico de interrupções. Não declare a meta comprovada por uma matriz parcial.

Cada tentativa gera um checkpoint atômico. Use o relatório mais recente na próxima retomada e preserve os diretórios anteriores. Para testar sem tokens de LLM, execute `./scripts/test-improvements-resume.ps1`.

O núcleo Rust inclui um benchmark offline reproduzível:

```text
cargo run --release --locked -- bench
cargo run --release --locked -- bench --areas 2 --topics 2 --samples 4
```

Um usuário com o binário distribuído também pode executar docatlas bench sem Rust/Cargo. São fixtures sintéticas temporárias, com os mesmos documentos e consultas exatas nas três estratégias: busca textual nativa, índice plano e índice adaptativo. Mede caracteres recuperados, arquivos lidos, operações simuladas, acertos e tempo local; não mede tokens ou comportamento real de um LLM. A busca direta mede o JSON retornado; os índices medem o texto lido do índice e seção. Os números não são equivalentes ao benchmark Python histórico e não devem ser comparados como speedup de busca.

- [Resultado Rust com 240 documentos](results/native-240.json)
- [Comparação dos validadores](results/validator-rust-vs-python.json): mesmo fixture sintético com 240 documentos e 13 índices, 10 execuções alternadas por implementação no Windows x64, mediana do tempo de parede incluindo inicialização do processo. Ambos obtiveram a mesma cobertura e não reportaram erros. A medição não é promessa de performance em outros ambientes.
- [Resultado offline histórico 0.2.0](results/offline-240.json)

A implementação Python anterior e seu harness opcional para benchmark de Codex real foram arquivados em legacy/python-0.2 para preservar a reprodução histórica. Não são instalados com a skill, não participam do CI ativo, não são necessários para uso, e o modo real não foi executado nesta migração.

## Benchmark com Codex real (Windows)

Depois de instalar a versão correspondente e registrar o servidor MCP, execute:

```powershell
.\benchmarks\run-matrix.ps1 -Questions 8 -Parallel 3
```

A matriz usa dados sintéticos fixos e novas sessões read-only. Compara plugin e MCP desabilitados, ativação automática, chamada explícita da skill e chamada direta ao MCP. Três questões também usam corpus sem índice. O teste de código puro mede impacto fora da documentação. Registra tokens de entrada, cache, saída, acertos, chamadas MCP e de terminal, tempo e erros. Hooks são desabilitados apenas durante o teste. O cache do modelo e a concorrência podem afetar tempos e consumo sem cache. Os prompts da versão 0.5 são neutros quanto ao terminal para evitar indução. O controle desabilita tanto o plugin quanto o MCP registrado separadamente.

Os resultados brutos ficam locais e podem conter caminhos do ambiente; não publique os logs sem sanitização. Não compare tokens consumidos com estimativas de caracteres do benchmark offline. Não conclua economia causal com uma única rodada.

## Comparação real: HTTPX e Typer

O script `run-real-comparison.py` compara os mesmos 10 casos documentais, três repetições, em HTTPX 0.28.1 (`26d48e0634e6ee9cdc0533996db289ce4b430177`) e Typer 0.15.4 (`38cbb1f4784f116cfc77c0fff7ecd3cad8aa2275`). O relatório `results/real-comparison-20261205.json` contém medições individuais. O marcador esperado foi conferido no documento fonte; acerto de caminho e acerto de evidência são medidos separadamente. Nenhuma chamada de LLM.

Ambiente isolado Linux x64: DocAtlas local compilada com perfil release, QMD 2.9.0 apenas BM25 e Graphify (`graphifyy` 0.9.112) apenas extração AST sem LLM. Python é usado pelo benchmark, não pelo binário DocAtlas. Instale as ferramentas concorrentes somente em ambiente isolado. O script espera as pastas `httpx` e `typer` no diretório base e os índices previamente gerados. Para preparar as coleções (com a instalação de QMD e Graphify já disponíveis no ambiente):

```sh
qmd --index httpx collection add /bench/httpx/docs --name httpx --mask '**/*.md'
qmd --index typer collection add /bench/typer/docs --name typer --mask '**/*.md'
graphify extract /bench/httpx --code-only --no-cluster --max-workers 4 --out /bench/results/httpx-graph
graphify extract /bench/typer --code-only --no-cluster --max-workers 4 --out /bench/results/typer-graph
python3 benchmarks/run-real-comparison.py --docatlas /bench/docatlas --qmd /path/to/qmd --graphify /path/to/graphify --repetitions 3 --out /bench/results/docatlas-real-comparison.json
```

A mediana de latência inclui a inicialização de cada CLI. O cache persistente é aquecido antes das comparações; o custo frio é medido separadamente. A análise sintática compara 226 declarações em seis arquivos Python com a biblioteca `ast` como referência independente (nome, caminho e linha). Graphify é avaliado no grafo AST já construído; seus recursos de grafo mais amplos não são equivalentes ao parser pontual da DocAtlas. O QMD não foi avaliado com embeddings/re-ranking. Não interprete as medições de caracteres ou tempo como economia de tokens em Codex. As questões são uma amostra pequena e três repetições não representam 30 perguntas independentes.

## Release 0.6.0: adoption and recurring use

The published Windows x64 binary was tested before marketplace installation; the release evaluation uses the identical binary hash and local release skill. In three explicit adoption scenarios (new, legacy schema 1, and existing 120-document project), the hub and managed AGENTS guide were installed, the validator found no errors, and source files were preserved. The 120-document repeat was byte-identical. Its one warning concerns a long document. See the sanitized reports.

- [Adoption (new and legacy)](results/adoption-0.6.0-summary.json)
- [Native BM25 comparison, 240 documents](results/knowledge-0.6.0-240.json)
- [Recurring Codex evaluation after actual setup](results/release-0.6.0-evaluation-20261205-211545.json)

The recurring benchmark compares seven neutral prompts in each of three modes: control (already indexed corpus, plugin disabled), adopted (actual persistent guide, default MCP exposure), and direct (same adopted corpus, compact eager MCP exposure). The data are synthetic, not a representative production workload. Setup cost is separate. The release evaluation used gpt-6-luna, low effort, fresh ephemeral sessions and shared prompt cache; one adopted mixed case failed. No MCP/native retrieval occurred in the recurring sessions. Total tokens increased in both enabled modes, so the release does not establish recurring token savings. The native engine's speed and successful adoption are separate findings.

Reproduce with run-release-evaluation.ps1 -Installed after registration, or pass -Binary to test an equivalent candidate before installation. The script publishes only aggregate/marker data; raw JSONL stays in the temporary fixture directory.


## Skills separadas (0.6.1)

Os runners ativos `run-adoption.ps1` e `run-protocol-evaluation.ps1` usam `$doc-atlas-setup` e o layout compartilhado. Para avaliar a candidata local, passe `-Binary target/release/docatlas.exe`. Os runners históricos de versões 0.3–0.6.0 (incluindo as antigas matrizes de ativação) preservam seus nomes de skill, caminhos e condições de reprodução; execute-os no checkout e instalação da versão correspondente, não como testes da nova estrutura. Não copie resultados de projetos privados para este repositório.
