# Auditoria (somente leitura)

Execute o binário indicado em SKILL.md: `DA validate --root . --index docs/README.md --max-issues 30 --brief`. Código 1 pode indicar achados válidos; leia a saída. Use `--scope` para outros diretórios autorizados e `--exclude` para exclusões deliberadas. `--allow-legacy` permite preflight de migração.

O núcleo verifica cobertura, rotas, links e âncoras, ciclos, IDs duplicados, dependências e limites orientativos. A saída compacta conserva caminhos, linhas, contagens e truncamento. Evite inventário ou leitura manual duplicados. Se indisponível, faça auditoria manual limitada. Verifique semântica e regras específicas do gerador quando pertinentes. Não edite arquivos durante auditoria.
