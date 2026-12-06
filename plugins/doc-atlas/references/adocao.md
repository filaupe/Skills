# Adoção e atualização da DocAtlas

Configure o projeto uma vez para que próximas sessões encontrem e mantenham contexto usando o AGENTS.md, sem precisar repetir a invocação da skill. Este fluxo exige pedido de adoção/organização/migração ou invocação explícita de $doc-atlas-setup sem tarefa mais restrita. Consultas e auditorias somente leitura não escrevem.

## 1. Preflight

Resolva a raiz autorizada; leia AGENTS aplicáveis, README raiz, hub existente e [estrutura](estrutura.md). Inventarie caminhos uma vez, sem varrer todo o conteúdo. Exclua dependências, gerados, segredos, links simbólicos/junctions e acervos brutos. Classifique: novo (sem hub), legado (schema ausente ou 1), atual (schema 2) ou futuro/inválido (superior a 2 ou não interpretável). Para futuro/inválido, reporte bloqueio sem modificar hub/guia. Leia [migração](migracao.md) para legado, consolidação ou conflitos. Identifique o guia existente e sua versão antes de escrever.

## 2. Construção ou migração

- Novo: crie o hub e somente documentos sustentados por fatos reais do README, código e configuração relevantes. Organize por assunto; não crie pastas vazias ou placeholders. Se não houver material suficiente, informe a limitação.
- Existente: preserve hub funcional, caminhos, documentos, autoria, IDs, links e metadados. Adapte o catálogo ao schema 2 conforme estrutura/migração; não imponha outra árvore ao site documental ou monorepo.
- Valide a estrutura antes de gravar `documentation_schema: 2`: execute o binário da skill com `validate --root . --scope <escopo> --index <hub> --allow-legacy --brief`, ou checks equivalentes se indisponível. Converta primeiro a tabela legada ao formato atual. Em schema 2, valide normalmente. Só grave o marcador quando cobertura, links e referências forem válidos.

## 3. Integração permanente — obrigatória no setup

Instale exatamente um bloco gerenciado no AGENTS.md raiz, criando o arquivo se faltar. Copie a política abaixo integralmente; adapte somente idioma, caminho relativo do hub e escopo real, sem enfraquecer a obrigatoriedade, exceções e fallback. Não replique o catálogo ou a skill inteira.

~~~markdown
<!-- doc-atlas:agents -->
<!-- doc-atlas:guide-version: 4 -->
## DocAtlas — protocolo de contexto do projeto

- **Obrigatório:** em investigação de assunto, contrato ou implementação desconhecida, consulta de vários arquivos, conferência código/docs, impacto ou auditoria, use DocAtlas como primeira recuperação. Antes de abrir catálogos ou fazer busca ampla, chame o servidor MCP `docatlas`, ferramenta `project_context`. A recuperação pelo MCP já cumpre a consulta ao índice. Não é necessário invocar a skill novamente.
- Agrupe assuntos em `queries`, identificadores em `symbols`, mapas em `files`. Use `changed` para impacto e `audit_index` para auditoria; `request` é alternativa para um pedido natural. Confira a evidência de cada item. Se suficiente, responda ou execute a tarefa sem repetir a investigação. Se insuficiente, refine só a lacuna com `expand: true`, `sections` ou leitura pontual.
- **Fallback obrigatório:** se a ferramenta não estiver exposta, tente a descoberta disponível uma vez. Se o MCP estiver ausente ou falhar, use `docatlas context --query "assunto" --brief` quando o CLI compatível estiver instalado (`--request`, `--changed`, `--symbol`, `--expand` conforme o caso). Use ferramentas equivalentes do MCP antigo se existirem. Se nenhum caminho estiver disponível, navegue pelo [hub documental](docs/README.md) e leia só os destinos pertinentes. Não instale ferramentas, não procure executáveis no disco nem bloqueie a tarefa por falta do MCP.
- **Exceções:** pergunta geral, caminho conhecido com leitura simples ou contexto já suficiente não exige DocAtlas. Somente leitura permite consultas, não alterações. Respeite restrições superiores e do usuário; não confunda falta de permissão de escrita com falta de leitura. Após mudanças reais, agrupe caminhos para impacto e atualize só documentação e índices afetados. Preserve fatos, IDs, autoria e ADRs materiais.
<!-- /doc-atlas:agents -->
~~~

- Marcadores exatos `<!-- doc-atlas:agents -->` e `<!-- /doc-atlas:agents -->` delimitam a política; `guide-version: 4` é independente do schema documental. Substitua só o bloco íntegro de versão anterior ou desatualizado; se já correto, não regrave. Marcadores duplicados/malformados ou versão futura: reporte conflito sem sobrescrever.
- Converta seção documental DocAtlas antiga sem marcadores apenas quando inequivocamente identificável. Preserve instruções específicas misturadas à seção; não duplique nem remova políticas desconhecidas. Se ambíguo, reporte o bloqueio. Preserve bytes, BOM, fim de linha e prefixo/sufixo não afetados. Não crie AGENTS de subdiretórios só para instalar a política.
- Use link relativo real do hub. Se fora de docs, informe escopo; se o MCP não suportar esse escopo, use índice ou CLI com `--scope`/`--index`. Acrescente ao README raiz um único link para o hub quando faltar, preservando conteúdo. Crie README mínimo somente se faltar e houver conteúdo real.

### Reconhecer e substituir o guia das versões anteriores

A seção `## Documentação` publicada na primeira versão, com as cinco instruções abaixo, é uma política legada conhecida da própria DocAtlas, não uma seção personalizada que precisa ser mantida em duplicidade:

~~~markdown
## Documentação

- Use [docs/README.md](docs/README.md) como índice documental único.
- Escolha o assunto no índice e abra diretamente o documento ou seção pertinente.
- Consulte relacionados e acervos somente quando necessários; não percorra dependências automaticamente.
- Preserve fatos, autoria, IDs e links; registre decisões arquiteturais materiais em ADR.
- Atualize esta seção somente quando mudar a política documental.
~~~

Quando encontrar essas instruções reconhecíveis (inclusive com pequenas diferenças de idioma, caminho do hub ou formatação), substitua-as pelo guia atual. Se o novo bloco gerenciado já estiver presente ao lado desse bloco legado, remova apenas a duplicação legada reconhecida e mantenha um único guia gerenciado atualizado. Preserve instruções personalizadas adicionais, mesmo que estejam dentro da mesma seção. A regra de registrar decisões arquiteturais materiais em ADR continua no guia atual. Não apague seções genéricas de documentação sem identificar as instruções da DocAtlas.

A presença de um bloco gerenciado válido não basta para concluir a migração: confira também a ausência das cinco instruções legadas duplicadas antes de declarar adoção completa.

## 4. Aceite e reexecução

Valide novamente sem `--allow-legacy`. Não declare adoção completa com erros, guia ausente ou conflito não resolvido. Confirme schema 2, cobertura, unicidade de rotas, IDs/links válidos, um guia gerenciado no AGENTS com versão atual, hub real, protocolo obrigatório de primeira recuperação, fallback, exceções e instruções de impacto/manutenção, link no README e preservação dos originais. Reporte avisos relevantes.

Em outra invocação explícita, verifique schema e versão do guia; atualize somente o necessário. Estrutura e guia já corretos, sem duplicação legada e sem mudanças reais: preserve todos os arquivos byte a byte. Consultas posteriores não executam setup nem auditoria completa por padrão. Manutenção é incremental.

O setup é feito pelo agente com permissões de escrita no projeto; MCP e núcleo Rust continuam somente leitura. Não altere configuração global, AGENTS global, hooks, marketplace ou código. Se não houver permissão, informe o impedimento. Após adoção, teste novas sessões com tarefas normais e o guia instalado. Meça cumprimento do protocolo (primeira recuperação, fallback legítimo e exceções), acerto, rodadas e tokens; não trate descoberta espontânea da skill como critério. A política é obrigatória no projeto, mas a observância ainda depende do agente e da disponibilidade das ferramentas. Separe custo único do setup do custo recorrente.
