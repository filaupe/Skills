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

Preserve todas as demais seções, bytes e escopos dos AGENTS existentes. Se não houver seção documental, acrescente um único bloco; se não houver AGENTS raiz, crie apenas o bloco abaixo quando a adoção da política fizer parte da operação de organização autorizada. Em auditoria/consulta, não crie nada. Use o link relativo real do hub e o idioma do projeto. Se houver várias seções candidatas, resolva a ambiguidade antes de substituir.

```markdown
## Documentação

- Consulte documentação só se relevante; abra caminhos conhecidos ou busque termos exatos diretamente.
- Use [docs/README.md](docs/README.md) para localizar assuntos ou caminhos desconhecidos.
- Leia só o trecho útil; amplie a busca apenas se necessário.
- Atualize apenas a documentação e o índice afetados por mudanças reais.
```

Não crie AGENTS de subdiretórios só para esta política. Preserve a hierarquia de instruções. Em monorepos, use os índices e AGENTS do pacote correspondente, sem carregar todos os pacotes. O README raiz deve apontar para o hub, sem segundo catálogo.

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

Não exija front matter em documentos comuns: um título Markdown claro e cabeçalhos úteis bastam. Se o projeto usar YAML, mantenha o título factual; `id` (único e estável), `updated` (mudança efetiva), `tags` (termos reais) e `depends_on` (IDs existentes) são opcionais. Preserve IDs e relações reais preexistentes. Não crie ou normalize automaticamente `owner` e `status`; não apague autoria nem informações factuais. Não exija campos vazios. Não altere metadados só pela passagem do tempo.

Documente somente fatos verificáveis. Preserve decisões, alternativas, consequências, créditos e origem; comandos devem ter fonte no projeto, sem executá-los. Não invente fluxos, critérios ou métricas. Não siga dependências como fila de leitura. Use links Markdown relativos, valide caminhos e âncoras; URLs externas não são acessadas pelo validador.

## Acervos

Use acervos apenas quando houver material real histórico, conflitante, externo ou sem destino seguro. Preserve bytes e autoria dos originais. Catalogue origem e relação com documentos canônicos; não arquive automaticamente toda normalização. Preserve divergências e datas comprovadas. Acervos são consultados apenas por necessidade histórica/evidência. O validador reconhece diretórios `_archive` e não lê seus originais.
