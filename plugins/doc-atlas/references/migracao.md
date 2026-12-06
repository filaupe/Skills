# Migração e organização por etapas

1. Identifique o hub, leia instruções AGENTS aplicáveis e README raiz; faça um inventário de caminhos no escopo uma vez (não de conteúdo integral). Não percorra dependências, diretórios gerados, segredos, symlinks ou acervos brutos.
2. Identifique o schema: ausente ou 1 é legado; 2 exige verificar cobertura e links; acima de 2 reporte incompatibilidade e não modifique a estrutura. Preserve estruturas funcionais antes de propor movimentações.
3. Registre a validação inicial, planeje origem, destino, IDs, links de entrada e conflitos, e prepare tudo em cópia isolada conforme [transação](transacao.md). Leia integralmente cada arquivo que será consolidado, dividido, movido ou removido. Não altere um arquivo cuja versão mudou durante a operação sem reconciliar.
4. Resolva destinos dentro do projeto autorizado, sem atravessar symlinks/junctions nem sobrescrever colisões diferentes. Se referências de entrada em código/configuração não puderem ser alteradas, preserve caminho compatível ou reporte o bloqueio.
5. Complete destinos e referências na cópia antes de retirar origens consolidadas. Preserve caminhos por padrão e aplique somente um plano com backup/reversão após validar a proposta. Escreva somente mudanças necessárias; preserve bytes de acervos e de seções não afetadas. Valide a estrutura antes de gravar o marcador do schema 2 e novamente após gravá-lo. Uma auditoria não aplica mudanças.

## Consolidação

- Reutilize documentos canônicos válidos; una fatos distintos ou preserve documentos específicos. Não escolha uma cópia apenas por data.
- Fatos incorporados: registre proveniência e autoria quando existentes. Conflitos ou conteúdo sem destino seguro: preserve original e registre divergência. Classifique como acervo apenas originais comprovadamente históricos; use catálogo in-place para evitar deslocar caminhos. Documentos históricos úteis ainda sujeitos a consulta canônica permanecem ativos. Fontes externas: mantenha original no acervo externo; não presuma conteúdo igual pelo nome.
- Remova scaffolds apenas quando inequivocamente artificiais; preserve exemplos, modelos reutilizáveis e regras. Encaminhamentos de compatibilidade não são novos documentos canônicos. Se forem Markdown no escopo, exclua-os explicitamente da cobertura do validador.
- Preserve IDs válidos; corrija colisões somente quando identidade e referências forem inequívocas. Não renumere ADRs históricos. Distingua modelos de ADR de decisões reais; mantenha relações de substituição comprovadas.
- Preserve aliases, dependências e referências de código verificáveis; ao mover arquivos, atualize somente caminhos afetados. Preserve campos desconhecidos ou incompatíveis e reporte avisos, sem criar front matter em massa. Classifique a finalidade do documento apenas se útil; não imponha uma nova árvore de pastas.
- Não adicione, normalize nem atualize automaticamente owner/status. Preserve fatos e autoria preexistentes. Remova a coluna de estado do catálogo legado preservando informação factual exclusiva no documento pertinente. IDs, datas, tags e dependências já existentes podem permanecer; não exija os campos opcionais.

## Hub e reexecução

Extraia rotas úteis de catálogos antigos para o hub ou índices locais. Use marcadores e tabela do schema 2; não repita o catálogo no README ou AGENTS. Conclua a integração permanente obrigatória no AGENTS raiz e README conforme [adoção](adocao.md); atualize o bloco gerenciado ou converta a seção legada identificável, preservando prefixo, sufixo e escopos. Não crie árvores vazias.

Valide unicidade de IDs (quando usados), dependências, cobertura no escopo, links e âncoras, referências de entrada, preservação de fatos e bytes. O validador nativo opcional suporta uma verificação prévia de migração com --allow-legacy; verifique novamente sem essa opção após marcar schema 2. Se houver bloqueio, não aplique migração parcial nem anuncie conformidade. Integre somente AGENTS/README em transação separada quando houver hub real utilizável. Compare diagnósticos completos antes/depois com --baseline no mesmo modo de preflight; o marcador só é promovido com zero erros, e a validação estrita final é obrigatória. Uma reexecução sem mudanças reais deve preservar todos os arquivos byte a byte, inclusive ordem e metadados.
