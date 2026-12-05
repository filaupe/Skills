# Skills

Marketplace de plugins e skills para agentes de IA no Codex.

| Plugin | Versão | Descrição |
| --- | --- | --- |
| [DocAtlas](plugins/doc-atlas/skills/doc-atlas/SKILL.md) | 0.4.0 | Engenharia de contexto documental com núcleo Rust nativo, recuperação progressiva, organização adaptativa e manutenção incremental. |

## Instalação no Codex

### Marketplace local

A partir da raiz deste repositório:

```powershell
codex plugin marketplace add .
codex plugin add doc-atlas@filaupe-skills
```

A distribuição inclui executáveis pré-compilados para Windows, Linux e macOS (x64/ARM64).

### Distribuição pelo GitHub (sem GitHub Actions)

Após publicar as alterações no repositório, instale diretamente da branch que contém os binários:

```powershell
codex plugin marketplace add filaupe/Skills --ref main
codex plugin add doc-atlas@filaupe-skills
```

Não é necessário instalar Rust, Python, Node.js ou baixar executáveis separadamente. Os binários fazem parte do plugin. Na ausência de binário compatível, use as ferramentas nativas do agente. O GitHub Actions é opcional. Windows ARM64 e macOS foram compilados por cross-compilation e ainda precisam de testes de execução nos sistemas-alvo.

## Uso

| Operação | Exemplo |
| --- | --- |
| retrieve | Localize a documentação sobre autenticação; leia só a seção pertinente. |
| audit | Audite a cobertura e os links documentais sem modificar arquivos. |
| organize | Adapte a documentação para índices compactos, preservando fatos e autoria. |
| maintain | Atualize apenas os documentos e índices afetados por esta alteração. |

Use a skill `$doc-atlas` quando pertinente. O schema 2 preserva estruturas existentes, possui hub adaptativo, não gera owner/status e não exige front matter em documentos comuns.

O executável Rust oferece `find`, `inventory`, `search`, `headings`, `section`, `validate` e `bench`. A versão 0.4 prioriza o núcleo nativo na recuperação documental: `find` ranqueia trechos por assunto e pistas dos índices, `search` aceita consultas literais em lote, `section --heading` localiza seções pelo título e `--brief` fornece saída textual concisa. O núcleo é somente leitura, offline e mantém JSON como saída padrão. O ranking é lexical e não garante a resposta correta; confirme as evidências. Veja [instruções do núcleo nativo](plugins/doc-atlas/skills/doc-atlas/references/nativo.md).

## Desenvolvimento (não necessário para instalar)

Rust stable e Cargo são necessários somente para desenvolvimento e compilação. As dependências estão fixadas em Cargo.lock. No Windows, para construir com runtime C estático:

```powershell
$env:RUSTFLAGS = "-C target-feature=+crt-static"
cargo test --locked
cargo build --release --locked --target x86_64-pc-windows-msvc
```

A compilação local utiliza Rust/MSVC para Windows x64 e uma imagem Docker fixada por digest com cargo-zigbuild para os outros cinco alvos (Windows ARM64 GNU LLVM/UCRT, Linux musl e macOS). Pode usar um Docker remoto via SSH, sem bind mounts nem GitHub Actions. Para reproduzir a distribuição a partir do Windows:

```powershell
.\build-release.ps1 -DockerContext g15 -StageUnixExecutables
```

Omita `-DockerContext` para usar o contexto Docker atual. `-StageUnixExecutables` registra somente os quatro executáveis Unix com permissão de execução no índice Git. A etapa de publicação é manual; o workflow existente é uma alternativa opcional. O pacote inclui SHA-256, mas não assinatura digital externa.

Para desenvolver/testar em qualquer plataforma com Rust:

```text
cargo test --locked
cargo run --locked -- validate --root examples/doc-atlas/small-project
cargo run --locked -- validate --root examples/doc-atlas/large-project
cargo run --release --locked -- bench
```

- [Exemplos](examples/doc-atlas/README.md)
- [Benchmark e metodologia](benchmarks/README.md)
- [Comparação Rust versus Python](benchmarks/results/validator-rust-vs-python.json)
- [Benchmark de recuperação em Rust](benchmarks/results/native-240.json)

Os benchmarks locais não medem tokens reais de IA e não garantem ganhos universais.

## Licença

[Unlicense](LICENSE). As dependências Rust utilizadas possuem suas próprias licenças, identificadas no Cargo.lock e nos respectivos pacotes.
