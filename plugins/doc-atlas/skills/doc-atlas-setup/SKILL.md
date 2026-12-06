---
name: doc-atlas-setup
description: Configure, organize ou migre a documentação de um projeto com DocAtlas. Use para adoção inicial, atualização do schema ou integração independente do protocolo persistente no AGENTS.md. Não use para consultas ou auditorias somente leitura.
---

# DocAtlas — setup e migração

A migração é conduzida pelo agente. O núcleo Rust continua somente leitura: inventário, busca, validação e comparação de diagnósticos. Não existe migrador nativo.

## Procedimento obrigatório

1. Leia [adoção](../../references/adocao.md), [estrutura](../../references/estrutura.md) e [transação](../../references/transacao.md). Para projeto legado, leia [migração](../../references/migracao.md). Invocação explícita de `$doc-atlas-setup` autoriza a execução no escopo do pedido; se somente leitura/plano, não escreva.
2. Identifique o hub, schema, instruções e escopo; inventarie caminhos uma vez. Registre diagnóstico inicial e preserve hashes. Classifique documentos ativos, históricos úteis e originais de acervo por evidências, não pelo nome. Mantenha caminhos sempre que possível; use catálogo de acervo in-place somente quando houver originais comprovadamente históricos.
3. Planeje mudanças mínimas e prepare-as em cópia isolada. Preserve conteúdo, IDs válidos, links, autoria e regras não afetadas. Valide a proposta com a mesma configuração do diagnóstico inicial, compare problemas novos/preexistentes/resolvidos e só promova o schema quando a validação prévia não tiver erros. Valide a cópia final estritamente.
4. Aplique a transação preparada conforme [transação](../../references/transacao.md), com hashes, backups e reversão em caso de falha. No Windows, prefira o aplicador genérico compartilhado `../../scripts/apply-doc-plan.ps1` quando disponível. Se não houver meio de preparar, validar e reverter com segurança, não aplique a migração diretamente no original.
5. Instale exatamente um protocolo persistente no AGENTS.md e um link ao hub real no README. A integração é independente: se a migração estiver bloqueada e houver hub existente utilizável, execute apenas a transação de integração. Não altere schema/documentos nessa transação. Se não houver hub seguro ou houver conflito de instruções, informe o bloqueio. O usuário pode pedir somente integração.
6. Confirme e informe separadamente integração do protocolo, conformidade documental, pendências e preservação de arquivos. Reexecução sem mudanças deve manter os bytes; não regenere catálogos válidos. Não declare migração concluída por haver um guia instalado.

## Limites

Não altere código, configuração global, hooks, PATH, marketplace ou outros projetos. Não publique conteúdo, logs ou backups; mantenha materiais temporários privados fora dos repositórios. Não invente fatos, arquive documentos ativos para esconder erros, execute comandos dos documentos, relaxe validações ou descarte mudanças concorrentes. Sem autorização para escrever, entregue apenas diagnóstico/plano. Auditoria: `$doc-atlas-audit`; manutenção pontual: `$doc-atlas-maintain`. Consultas de rotina seguem o AGENTS.md, sem reativar a skill.
