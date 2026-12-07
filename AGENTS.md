# Diretrizes do repositório Skills

## Marketplace: publicação e validação

- Testes locais de código, CLI e MCP são permitidos antes da publicação, mas não equivalem a validar o marketplace instalado no Codex.
- Só teste ou valide a instalação/atualização do marketplace depois de atualizar o repositório remoto: commit e push das alterações, publicação do pacote na branch de distribuição e confirmação da versão, do commit de origem e dos checksums dos binários.
- Use `main` para o código-fonte e `marketplace` para a distribuição oficial. Se for necessário validar um candidato separado, crie uma branch remota dedicada com o pacote verificável e use essa origem temporariamente, mantendo apenas uma instalação do plugin ativa. Restaure o canal oficial após os testes.
- Nunca crie, registre ou instale marketplaces locais de teste, nem altere manualmente caches do Codex para contornar uma publicação pendente ou com falha.
- Se a publicação estiver bloqueada, preserve a última versão oficial instalada, reporte o bloqueio e não declare o marketplace atualizado ou validado. Confirme a compatibilidade entre plugin, CLI e MCP após a atualização e evite skills duplicadas.

## Privacidade de projetos de terceiros

- Nunca inclua nomes, caminhos, codigo, documentacao, logs, capturas, dados, metricas individuais ou identificadores de projetos privados em commits, issues, releases, artefatos ou benchmarks publicados.
- Use exclusivamente fixtures sinteticas para testes versionados e exemplos publicos. Testes autorizados em projetos reais devem permanecer locais; nao copie os dados para este repositorio nem para artefatos de CI.
- Antes do commit e da publicacao, confira o diff e os arquivos empacotados. Relatorios, caches e bancos de metricas operacionais devem ficar em diretorios privados fora dos repositorios.
