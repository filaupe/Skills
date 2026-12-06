# Estrutura documental — schema 2

## Procedimento de organização

1. Identifique o hub existente e as instruções aplicáveis; inventarie caminhos no escopo uma vez. Se houver schema superior a 2, não altere. Para legado, duplicações, movimentações ou conflitos, consulte também migração.
2. Identifique os documentos reais, a rota de cada um, o orçamento do índice e os links afetados. Leia integralmente apenas os documentos que serão transformados; para indexar um documento intacto, use título, cabeçalhos e conteúdo suficiente para uma descrição factual.
3. Adapte o catálogo ao volume e à estrutura existente, sem duplicar entradas. Acrescente a rota no AGENTS/README quando necessário. Preserve bytes de arquivos e seções não afetados.
4. Compare antes de escrever, valide caminhos, cobertura, IDs opcionais e links; para migração/adopção, valide o catálogo antes de gravar o marcador do schema 2 e novamente depois. Use o validador nativo opcional ou verificações equivalentes. Não declare conformidade sem validação real.

## Entrada única e índices adaptativos

A entrada padrão é `docs/README.md`. Se o projeto já possuir hub funcional (site de documentação, wiki versionada ou monorepo), preserve o caminho e a estrutura; use esse hub como entrada única, com rotas para áreas/pacotes. Não replique catálogos. Não mova arquivos apenas para adequar nomes.

O hub tem front matter YAML mínimo com `documentation_schema: 2` (apenas no hub). Preserve metadados preexistentes úteis. Um schema superior é incompatível: não rebaixe. O README raiz continua voltado a pessoas, com link relativo ao hub.

Use blocos Markdown gerenciados, um por índice, delimitados por marcadores com função explícita:

```markdown
<!-- doc-atlas:index -->
| Assunto | Quando consultar | Documento / seção |
| --- | --- | --- |
| Autenticação | Login, sessão e expiração do token | [Autenticação](auth.md#sessão) |
<!-- /doc-atlas:index -->
```

Cada documento canônico aparece uma vez na rota principal do catálogo (links contextuais fora do bloco são livres). O destino pode ter âncora estável. Inclua termos reais do domínio, nomes de componentes, siglas e sinônimos úteis em descrições breves; não repita regras de negócio nem invente palavras-chave. Use caminhos relativos, codificando espaços e caracteres reservados quando necessário. O índice de acervo lista seus originais, não os indexa no catálogo principal.

## Escala e orçamento

Comece com índice plano. A referência experimental para o hub e cada índice é 4.000 caracteres (aproximadamente 500–1.000 tokens, variáveis por idioma/modelo) ou 40 entradas. Se o orçamento for excedido, agrupe por área, pacote ou assunto com índice local; o hub aponta para esses índices, não repete as entradas filhas. Prefira no máximo dois níveis de índices antes do documento; subdivida excepcionalmente quando necessário. Não crie níveis ou pastas vazias em projetos pequenos. Se a estrutura existente for melhor, preserve-a e adapte os limites com justificativa.

Quando um documento exceder 12.000 caracteres, avalie separar tópicos independentes, sem fragmentar contexto coeso nem romper referências. Não divida apenas pelo tamanho. Use cabeçalhos descritivos e uma entrada explícita para assuntos extensos. A recuperação deve buscar o cabeçalho e ler seu intervalo, não assumir que uma âncora reduz a leitura automaticamente.

## AGENTS e README

A integração no AGENTS.md raiz e o link no README são partes obrigatórias da adoção/atualização autorizada, conforme [adoção](adocao.md). Use o bloco versionado com o hub real. Preserve bytes, seções e escopos não afetados; não duplique catálogos ou guias nem crie AGENTS de subdiretórios apenas para instalar a política. Em consultas/auditorias não crie nem altere arquivos. Preserve hierarquia e índices locais de monorepos.

## Destinos sugeridos, não obrigatórios

| Área | Caminho sugerido |
| --- | --- |
| Visão e vocabulário | docs/00-overview/ |
| Requisitos, casos de uso e histórias | docs/01-requirements/ |
| Arquitetura, dados e integrações | docs/02-architecture/ |
| Decisões arquiteturais (ADRs) | docs/03-decisions/ |
| Operações e observabilidade | docs/04-operations/ |
| Mudanças | docs/05-changelog/ |
| Acervo interno e externo | docs/_archive/legacy/ e docs/_archive/external/ |

Crie somente destinos com conteúdo real. Preserve estruturas Docusaurus, MkDocs e monorepos quando funcionais. Se houver arquivos específicos, mantenha-os no domínio mais adequado. Crie ADR apenas para decisões materiais documentadas ou quando solicitado; preserve IDs existentes de decisões, casos de uso e histórias. Não introduza templates, placeholders ou acervos vazios.

## Metadados e conteúdo

Não exija front matter em documentos comuns: um título Markdown claro e cabeçalhos úteis bastam. O schema 2 continua válido sem metadados em documentos individuais. Use campos opcionais apenas quando houver utilidade e evidência no projeto; não preencha listas vazias, nem gere `owner` ou `status` automaticamente. Preserve dados, autoria, IDs e propriedades de ferramentas existentes.

| Campo opcional | Uso |
| --- | --- |
| `id` | Identidade estável e única, necessária somente quando outros documentos precisam referenciá-lo. |
| `aliases` | Lista YAML de nomes alternativos, siglas e termos comprovados do domínio. Não precisam ser globalmente únicos. |
| `depends_on` | Lista de IDs de documentos dos quais existe dependência documental comprovada; não é uma ordem obrigatória de leitura. |
| `code_refs` | Lista YAML de caminhos literais de arquivos relativos à raiz do projeto, com `/`: código, testes ou configuração que sustentem o documento. |
| `doc_type` | Finalidade principal, opcional: `tutorial`, `how-to`, `reference` ou `explanation`. |
| `updated`, `tags` | Data de mudança efetiva e termos reais, quando úteis; preserve os campos existentes. |

Exemplo ilustrativo (não copie os valores automaticamente):

```yaml
---
id: auth-session
aliases:
  - autenticação
  - authentication
  - sessão do usuário
depends_on:
  - user-identity
code_refs:
  - src/Services/AuthService.cs
doc_type: reference
---
```

Use `aliases` apenas para termos realmente usados no projeto; evite palavras genéricas e duplicatas. Uma mesma expressão em vários documentos exige desambiguação, não renomeação automática. `depends_on` referencia um ID existente, não um nome de arquivo. `code_refs` contém caminhos concretos, não globs, URLs, caminhos absolutos, `..` ou seletores de símbolos. Confira os arquivos e a relação antes de registrar o vínculo. Um vínculo declarado não prova dependência de execução nem cobertura de testes. Não leia automaticamente o código referenciado para uma consulta documental.

O núcleo Rust usa IDs, aliases, dependências e referências declaradas como pistas de recuperação; devolve trechos do corpo e identifica a pista quando pertinente. A auditoria conserva os checks de IDs/dependências, verifica o formato dos novos campos e sinaliza referências de código inexistentes ou inseguras, duplicatas e tipos desconhecidos como avisos. Não altera documentos. Links normais Markdown continuam sendo a forma padrão de navegação; não exija sintaxe específica do Obsidian.

### Finalidade do documento (Diátaxis)

| Finalidade | `doc_type` | O que escrever |
| --- | --- | --- |
| Tutorial | `tutorial` | Percurso de aprendizagem guiado, com ponto de partida, etapas e resultado verificável. |
| Guia prático | `how-to` | Procedimento orientado a uma tarefa real, com pré-requisitos e passos suficientes. |
| Referência | `reference` | Contratos, parâmetros, interfaces, regras, configurações e comportamento factual. |
| Explicação | `explanation` | Contexto, razões, alternativas, decisões e consequências. |

Classifique pela necessidade do leitor, não pelo nome da pasta. O campo é um refinamento opcional, não uma taxonomia obrigatória. Mantenha ADRs, requisitos, runbooks e estruturas existentes; se um documento mistura finalidades, preserve conteúdo coeso ou separe apenas quando houver benefício real. Não crie quatro pastas, documentos vazios, modelos obrigatórios ou duplicações para cumprir a classificação.

Documente somente fatos verificáveis. Preserve decisões, alternativas, consequências, créditos e origem; comandos devem ter fonte no projeto, sem executá-los. Não invente fluxos, critérios ou métricas. Use links Markdown relativos, valide caminhos e âncoras; URLs externas não são acessadas pelo validador.

## Acervos e documentos históricos

Distingua três situações por evidências do conteúdo, autoria, data, finalidade e referências, não por nome de pasta:

- **Ativo:** contrato, instrução ou conhecimento vigente; mantenha rota canônica e validação completa.
- **Histórico útil:** decisão, changelog ou explicação histórica ainda usada como referência. Mantenha rota canônica, IDs únicos e links/dependências válidos. O fato de ser antigo não torna um documento acervo bruto.
- **Original de acervo:** snapshot, handoff, fonte externa ou registro histórico preservado por proveniência, sem afirmar comportamento vigente. Preserve bytes, IDs, caminhos e autoria. Não use acervo como forma de ocultar erro de documento ativo.

O padrão `_archive` continua disponível. Para preservar caminhos existentes, declare explicitamente originais históricos em um catálogo gerenciado `<escopo>/_archive/index.md` com front matter `archive_in_place: true`. O catálogo deve ser alcançável pelo hub e suas rotas devem indicar arquivos existentes. O validador reconhece os arquivos originais declarados no catálogo, inclusive em subcatálogos `index.md` alcançáveis dentro da árvore `_archive`, sem precisar movê-los. As descrições da tabela devem explicar a origem e finalidade histórica.

~~~markdown
---
archive_in_place: true
---

# Acervo histórico

<!-- doc-atlas:index -->
| Assunto | Quando consultar | Documento / seção |
| --- | --- | --- |
| Registro antigo | Histórico; snapshot de uma decisão substituída | [Original](../historico/registro.md) |
<!-- /doc-atlas:index -->
~~~

O caminho é relativo ao catálogo. Para originais in-place, a rota deve apontar para arquivo Markdown inteiro no escopo, sem fragmentos, globs, diretórios, links simbólicos ou nomes reservados README.md, AGENTS.md e index.md. Não use tabela de acervo para links de referência a documentos ativos; esses links ficam fora do bloco gerenciado. Catálogos ignorados não classificam arquivos. Catálogo inválido não autoriza omissão de documentos: o diagnóstico indica a falha. Uma rota ativa para original de acervo é erro.

Originais de acervo não entram na busca canônica, no grafo ativo, na cobertura obrigatória ou na checagem de unicidade de IDs e links internos. O catálogo e seus caminhos são validados, e o relatório indica a quantidade de originais preservados in-place. Isso não comprova que os links históricos internos são atuais; não reescreva ou siga links absolutos de snapshots automaticamente. Dependências de documentos ativos continuam exigindo IDs ativos válidos. Leia um original explicitamente apenas para tarefa histórica autorizada, com ferramentas de arquivo de escopo limitado. Não arquive decisões ou contratos ainda utilizados só porque contêm erros.
