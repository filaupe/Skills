# Migração e reexecução

## Identificar e preparar

1. Considere legado o projeto sem o marcador `documentation_schema` no índice ou com versão inferior a 1. Mesmo com a versão 1, confira caminhos, cobertura, metadados e links: uma aplicação parcial não é prova de conformidade. Não rebaixe versões superiores a 1; reporte a incompatibilidade.
2. Liste caminhos antes de ler conteúdo. Inspecione README, índice existente e seções documentais dos AGENTS; use um inventário de arquivos para descobrir documentos omitidos. Não leia acervos brutos, dependências ou diretórios gerados indiscriminadamente.
3. Leia integralmente cada fonte que será consolidada, dividida, movida ou removida. Relacione internamente origem, destino, ID e referências afetadas. Classifique por identidade e propósito, não somente pelo nome.
4. Convirja para os destinos da referência de estrutura, preservando documentos específicos em suas áreas. Mapeie referências locais de entrada, inclusive fora de `docs/`. Se um link de entrada estiver em código ou configuração fora do escopo documental, preserve a compatibilidade com um encaminhamento no caminho antigo ou reporte a limitação; não altere código por esta skill.
5. Verifique que origens e destinos resolvidos permanecem no projeto autorizado. Não atravesse symlinks nem sobrescreva destino com conteúdo diferente. Resolva colisões antes da movimentação; mantenha fontes ambíguas intactas e reporte o bloqueio específico.

## Consolidar sem perder fatos

- Documento canônico válido: reutilize e ajuste somente o necessário para o schema atual.
- Fatos internos com destino inequívoco: incorpore-os ao destino, mantenha autoria e registre a origem na seção `Proveniência`.
- Fontes com fatos distintos: una os fatos ou mantenha documentos especializados; não escolha uma cópia apenas por ser mais recente.
- Conteúdo conflitante ou sem destino seguro: preserve o original no acervo legado e registre a divergência.
- Fonte externa: preserve o original no acervo externo, catalogando origem e autoria conhecidas. Um arquivo de nome igual não prova conteúdo igual.
- Scaffold antigo sem conteúdo real: remova somente blocos ou arquivos inequivocamente artificiais, corrigindo seus links e dependências. Não remova modelos reutilizáveis, regras, exemplos técnicos ou créditos reais por estarem pouco preenchidos.

Primeiro complete e confira os destinos e referências; depois retire origens consolidadas. A validação abrange links canônicos e de entrada; links internos dos arquivos brutos preservados não são reescritos. Encaminhamentos de compatibilidade não replicam o conteúdo nem entram como novo documento canônico.

## IDs e ADRs antigos

- Preserve IDs válidos. Corrija uma colisão somente quando a identidade de cada documento estiver comprovada; revise referências por contexto, sem substituir globalmente um ID ambíguo.
- Reconheça `ADR-0001-template.md` pelo conteúdo de template, atribua `ADR-TPL-001` e mova-o para `ADR-TPL-001-template.md`. Preserve uma decisão real `ADR-0001` e atualize cada referência ao seu destino correto.
- Se já houver template e decisão documental equivalentes, reutilize-os; não crie cópias. Para decisão nova, use um número acima do maior ocupado, sem renumerar ou reutilizar decisões históricas.
- Dependências de um scaffold antigo não prevalecem sobre os IDs reais. Recalcule apenas as afetadas, removendo referências a scaffolds eliminados e apontando a decisão documental para seu ID efetivo.

Preserve informações explícitas sobre decisões, inclusive quando registradas apenas em metadados legados. Preserve relações `supersedes` e links de substituição existentes. Não converta uma classificação documental em estado de decisão nem crie novas classificações. Informações conflitantes entre fontes exigem evidência antes de escolher uma.

## Autoria e metadados

Não adicione, normalize ou atualize automaticamente os campos legados `owner` e `status`. A ausência desses campos não exige correção. Preserve metadados úteis, créditos e informações factuais já existentes, sem atribuir autoria ou estado por inferência. Não reproduza classificações automáticas em documentos novos.

Atualize a data dos documentos efetivamente modificados. Na manutenção posterior, a passagem do tempo, isoladamente, não muda `updated` ou formatação.

## Hub e AGENTS

- Extraia referências documentais úteis do README e da seção documental dos AGENTS antes de remover catálogos antigos. Reconcilie-as com os arquivos realmente existentes, preenchendo o índice único sem perder entradas especializadas. Ao adaptar um índice com coluna de estado documental, retire essa coluna do catálogo; preserve informações factuais exclusivas no documento correspondente, sem atribuir novas classificações.
- Preserve conteúdo não documental do README. Mantenha um link para `docs/README.md`; não deixe um segundo catálogo completo na raiz.
- Substitua somente a seção documental inequivocamente identificada do AGENTS pelo bloco da referência de estrutura. Essa primeira migração é uma mudança de política documental; criação ou movimentação comum de documentos não exige reescrever o AGENTS novamente.
- Preserve byte a byte as demais seções e todos os AGENTS de subdiretórios fora do escopo. Substitua o recorte documental preservando prefixo e sufixo originais, inclusive espaços, tipo de quebra e quebra final; não aplique trim nem reserialize o arquivo inteiro. Compare esses trechos antes e depois. Não transforme catálogos redundantes em arquivos de acervo.

## Concluir e reexecutar

Valide o resultado real: unicidade dos IDs, resolução das dependências, cobertura do índice, links e âncoras locais, referências de entrada dos arquivos movidos e preservação de fatos, autoria e bytes dos acervos. Grave o marcador do schema somente após completar essa migração; se houver bloqueio, não anuncie conformidade completa.

Antes de escrever, compare conteúdo e metadados propostos com os existentes. Se a estrutura já estiver correta, não reordene tabelas, não reaplique formatação e não altere datas nem outros metadados. Uma segunda execução sem fatos ou correções novas deve preservar os arquivos byte a byte.
