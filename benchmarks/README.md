# Benchmarks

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
