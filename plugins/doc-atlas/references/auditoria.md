# Auditoria (somente leitura)

Use o executável compartilhado indicado em [núcleo nativo](nativo.md): `docatlas validate --root . --index docs/README.md --max-issues 30 --brief`. Código 1 pode indicar achados válidos; leia a saída. Use `--scope` para outros diretórios autorizados e `--exclude` para exclusões deliberadas. `--allow-legacy` permite preflight de migração.

O núcleo verifica cobertura, rotas, links e âncoras, ciclos, IDs duplicados, dependências e limites orientativos. A saída compacta conserva caminhos, linhas, contagens e truncamento. Evite inventário ou leitura manual duplicados. Se indisponível, faça auditoria manual limitada. Verifique semântica e regras específicas do gerador quando pertinentes. Não edite arquivos durante auditoria.

Os diagnósticos têm códigos e contagens por categoria; use `--baseline` no CLI para comparar etapas sem ocultar erros preexistentes. Originais in-place têm cobertura própria declarada; não confunda ausência de validação dos bytes históricos com validade de seus links internos. Consulte [estrutura](estrutura.md) e [transação](transacao.md).