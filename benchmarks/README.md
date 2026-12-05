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
