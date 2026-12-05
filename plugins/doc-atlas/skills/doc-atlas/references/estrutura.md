# Estrutura documental — schema 1

## Índice e navegação

`docs/README.md` é o único inventário documental completo. Ele tem front matter, ID próprio e `documentation_schema: 1`; esse marcador existe apenas nele. O README raiz e os AGENTS não recebem front matter.

O índice começa com uma orientação curta: escolher o assunto na tabela, abrir o destino, consultar relacionados somente quando necessários e usar acervos apenas para história ou evidência. Não repetir regras de negócio no índice.

Use a tabela `ID | Assunto | Quando consultar | Documento / seção`. Cada documento canônico existente, exceto o próprio índice, aparece uma vez. Use palavras e termos reais do projeto; o link pode apontar para uma seção estável que seja a entrada do assunto. Agrupe linhas por área. Arquivos brutos aparecem somente no índice do respectivo acervo.

O README raiz preserva conteúdo operacional e recebe um link relativo para o índice, sem replicar seu catálogo. Substitua apenas a seção documental identificável do AGENTS pelo bloco abaixo:

```markdown
## Documentação

- Use [docs/README.md](docs/README.md) como índice documental único.
- Escolha o assunto no índice e abra diretamente o documento ou seção pertinente.
- Consulte relacionados e acervos somente quando necessários; não percorra dependências automaticamente.
- Preserve fatos, autoria, IDs e links; registre decisões arquiteturais materiais em ADR.
- Atualize esta seção somente quando mudar a política documental.
```

Em AGENTS de subdiretórios, ajuste o link relativo somente se a seção documental também fizer parte do escopo solicitado. Não crie nem remova esses arquivos por causa desta estrutura. Não duplique a seção raiz; múltiplas seções candidatas exigem resolver sua correspondência antes de substituí-las.

## Destinos e IDs

Crie somente o índice e documentos para os quais exista conteúdo real, inclusive normas efetivamente adotadas. Não produza pastas vazias. A tabela oferece destinos por assunto e IDs para documentos novos; IDs válidos preexistentes prevalecem.

| Assunto | Caminho relativo à raiz | ID inicial |
| --- | --- | --- |
| Índice | `docs/README.md` | `DOC-INDEX-001` |
| Visão e escopo | `docs/00-overview/vision.md` | `DOC-OVW-001` |
| Vocabulário | `docs/00-overview/glossary.md` | `DOC-OVW-002` |
| Casos de uso | `docs/01-requirements/use-cases.md` | `DOC-REQ-001` |
| Histórias de usuário | `docs/01-requirements/user-stories.md` | `DOC-REQ-002` |
| Arquitetura | `docs/02-architecture/architecture.md` | `DOC-ARCH-001` |
| Modelo de dados | `docs/02-architecture/data-model.md` | `DOC-ARCH-002` |
| Integrações | `docs/02-architecture/integrations.md` | `DOC-ARCH-003` |
| Modelo de ADR | `docs/03-decisions/ADR-TPL-001-template.md` | `ADR-TPL-001` |
| Decisão real | `docs/03-decisions/ADR-NNNN-assunto.md` | `ADR-NNNN` |
| Operação | `docs/04-operations/runbook.md` | `DOC-OPS-001` |
| Observabilidade | `docs/04-operations/observability.md` | `DOC-OPS-002` |
| Mudanças | `docs/05-changelog/changelog.md` | `DOC-CHG-001` |
| Índice legado | `docs/_archive/legacy/index.md` | `DOC-LEG-001` |
| Índice externo | `docs/_archive/external/index.md` | `DOC-EXT-001` |

Documentos específicos mantêm arquivos próprios na área pertinente, com nomes descritivos. Para novos IDs adicionais, use o prefixo da área e um número acima do maior já ocupado. Não consuma IDs para blocos vazios. Preserve IDs reais de UC, US e critérios de aceite existentes, independentemente de suas quantidades.

Crie o modelo ADR somente se necessário para decisões documentadas ou solicitado. Uma decisão equivalente existente prevalece; não force `ADR-0001`. Registre a adoção desta organização em ADR somente quando ela representar uma decisão material nova, com contexto factual e o próximo número livre.

## Metadados

Todo canônico dentro de `docs/`, inclusive índices, começa com front matter YAML:

| Campo | Regra |
| --- | --- |
| `id` | ID único e estável |
| `title` | Título factual e específico |
| `updated` | Data da criação ou alteração efetiva, `YYYY-MM-DD` |
| `tags` | Lista curta de assuntos realmente presentes; vazia se desconhecidos |
| `depends_on` | Lista de IDs existentes com dependência conceitual real; vazia sem evidência |

Preserve campos adicionais úteis já existentes. Não exija, crie, normalize ou atualize automaticamente `owner` ou `status` documentais. Esses campos não integram o padrão; sua ausência não é uma irregularidade. Créditos de autoria e fontes permanecem no corpo ou nos metadados já existentes. Não preencha dependências fixas que apontariam para arquivos não criados. Metadados válidos não devem ser reformatados ou atualizados apenas por nova execução.

## Conteúdo e links

- Use um título principal e seções descritivas estáveis. Inclua somente seções úteis ao conteúdo existente, referências de origem e links relacionados pertinentes.
- Casos de uso e histórias registram os fatos e critérios existentes. Não crie atores, fluxos, critérios, métricas ou blocos pré-numerados para preenchimento futuro.
- ADRs preservam contexto, decisão, alternativas, consequências e informações sobre a decisão já documentadas, inclusive eventual substituição por outra decisão. Não atribua um estado documental ou invente que o projeto sofria inconsistências para justificar o padrão.
- Comandos e contratos devem ter fonte identificável no projeto. Consulte manifest ou código relevante quando necessário para resolver divergência, sem executar esses comandos.
- Não introduza TODO, FIXME, TBD, marcadores artificiais, comentários HTML vazios ou planos de preenchimento. Preserve ocorrências reais em exemplos, citações, decisões e evidências; checklists permanentes de operação não são placeholders.
- Links internos são Markdown relativo, resolvidos a partir do arquivo que os contém. Valide o arquivo e a âncora. Preserve URLs externas de fontes; sua validação não exige navegar ou consultar a rede.
- `depends_on` não é uma fila de leitura. Resolva IDs pelo índice e consulte apenas o que a tarefa exigir. `Ver também` pode conter poucos links contextuais, sem replicar o catálogo.

## Acervos

Mantenha apenas acervos que tenham material real a preservar. Classifique como legado o conteúdo interno histórico, conflitante ou sem destino canônico seguro; material recebido de fora pertence ao acervo externo. Não arquive automaticamente todo arquivo movido ou normalizado.

Preserve os bytes dos arquivos brutos, inclusive formato, marcadores e autoria. Os índices de acervo são canônicos: catalogam arquivo, origem ou fonte e motivo ou relação canônica; preservam informações comprovadas de incorporação quando pertinentes. Registre datas somente quando comprovadas. Promova fatos externos apenas com origem e incorporação explícitas; preserve divergências sem adivinhar a resposta.
