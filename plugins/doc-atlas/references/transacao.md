# Transação documental conduzida pelo agente

O agente decide classificação, conteúdo e alterações. O núcleo Rust não migra nem escreve arquivos do projeto. O aplicador opcional do Windows só instala versões de arquivos Markdown já preparadas e verificadas; não cria conteúdo, não classifica e não corrige dependências.

## Preparar

1. Delimite raiz, hub, escopos, arquivos afetados e permissões. Preserve mudanças locais. Faça inventário e hashes dos originais (SHA-256), inclusive dos arquivos que não devem mudar. Use uma pasta privada temporária autorizada, fora do projeto e do repositório do plugin. Não copie credenciais, dependências, gerados ou links/reparse points; a cópia de validação deve conter todos os documentos e referências locais necessários, com as mesmas regras de escopo e ignore. Não execute o software do projeto. Se não puder construir uma cópia fiel, reporte a limitação.
2. Salve o diagnóstico inicial completo do validador como JSON UTF-8 fora do projeto, sem imprimir o conteúdo no contexto (consulte [preflight econômico](setup-economico.md)), com `validate --root <origem> --index <hub> --scope <escopo> --allow-legacy --max-issues 10000 --report-file <arquivo-privado.json>`. Para hub inexistente, registre que o diagnóstico de cobertura anterior não se aplica. Código 1 representa achados, não autorização para ignorá-los. Não compare relatórios truncados.
3. Prepare apenas a transformação necessária na cópia. Use a mesma configuração na validação prévia e `--baseline <relatorio.json>` para separar achados novos, preexistentes e resolvidos. Compare caminhos, códigos, mensagens e multiplicidade; diferenças de linha não criam falso achado novo. Movimentos ou mensagens alteradas podem exigir revisão manual. Mesmo um erro preexistente continua impedindo conformidade. Não exclua áreas para aprovar.
4. Confirme inventário e preservação: cada original tem destino ou permanece, referências continuam verificáveis, nenhum corpo não afetado mudou, nenhum ID/fato desapareceu. Só se o pré-check não tiver erros, marque schema 2 na cópia. Rode novamente sem `--allow-legacy` e sem `--baseline`; exija relatório completo, zero erros e código 0. Avisos orientativos não exigem mudanças artificiais.

## Aplicar ou reverter

Prepare um plano explícito de adições/substituições Markdown, com hash anterior (ou null para arquivo novo), hash posterior e arquivos resultantes na cópia. Exija pré-condições antes de cada escrita, backup dos originais e diário de aplicação fora do repositório. Não use reset, clean, stash automático ou checkout destrutivo. Aplique destinos antes do hub; promova o schema por último. Valide a raiz real e compare hashes finais. Se falhar, restaure somente as alterações desta operação, sem sobrescrever arquivos alterados por terceiros. Preserve o diário quando houver conflito; não alegue atomicidade global ou reversão infalível. Não faça commit/push.

No Windows, o script `scripts/apply-doc-plan.ps1` na raiz do plugin é uma alternativa opcional, usando o PowerShell existente. Não exige runtime novo nem Git. Ele não suporta exclusões ou movimentações: mantenha caminhos ou trate uma movimentação autorizada com plano/reversão próprios. Em outros sistemas, execute as mesmas etapas com ferramentas locais autorizadas; se não houver recursos para backup e reversão, limite-se à cópia e diagnóstico.

### Formato do plano (exemplo fictício)

```json
{
  "plan_schema": 1,
  "mode": "migration",
  "index": "docs/README.md",
  "scopes": [
    "docs"
  ],
  "files": [
    {
      "path": "docs/README.md",
      "before": "<SHA-256 anterior>",
      "after": "<SHA-256 posterior>"
    },
    {
      "path": "docs/novo.md",
      "before": null,
      "after": "<SHA-256 posterior>"
    }
  ]
}
```

Substitua os hashes pelos valores reais (64 dígitos hexadecimais); use `before: null` explícito, não `{}`. Use caminhos literais relativos com `/`, apenas Markdown nos escopos e `AGENTS.md`/`README.md` raiz. O diretório da cópia, diário e projeto devem ser absolutos e separados. Prepare a lista de arquivos com o agente; não gere um plano a partir de todo o disco. O exemplo não é um plano pronto.

```powershell
& $aplicador -ProjectRoot $raiz -StagedRoot $copia -Plan $planoJson -JournalDir $diario -Binary $docatlas
```

O aplicador confere hashes, valida estritamente a cópia e a raiz final, guarda originais e registra arquivos tentados antes de escrever. O diário v2 tem cabeçalho imutável `journal.json` e eventos incrementais `events.jsonl`, com sequência e flush por evento; não depende de File.Replace. Arquivos existentes são escritos com bloqueio exclusivo, hash conferido e backup verificado, preservando ACLs. Arquivos hardlinked ou reparse points são recusados; uma trava exclusiva no diário impede aplicação e recuperação simultâneas. Uma interrupção durante uma escrita pode deixar bytes parciais: recuperação só restaura hashes conhecidos; estados ambíguos exigem revisão manual. Não altere permissões nem contorne sandbox. O diário de versão anterior deve ser recuperado pelo aplicador original. Em caso de falha comum, reverte os arquivos tentados que ainda correspondem ao hash esperado; conflitos ficam registrados. Um plano já aplicado corretamente retorna `NO_CHANGE`. Estado misto ou alteração concorrente bloqueia nova aplicação. Se um processo for interrompido, confira o diário e use explicitamente:

```powershell
& $aplicador -ProjectRoot $raiz -JournalDir $diario -Recover
```

A recuperação só aceita transação pendente e diário íntegro. Um registro de evento incompleto, sequência inválida ou conflito de hash impede recuperação automática; preserve os backups. A reversão preserva bytes, não promete restaurar todos os metadados de filesystem; uma queda de energia, falha de disco, permissões ou edição concorrente pode exigir revisão manual. Não execute com escritores concorrentes. Não apague backups antes de confirmar o resultado.

## Integração independente e reexecução

Se houver hub real utilizável, uma transação `mode: integration` pode instalar/atualizar somente AGENTS.md e README raiz, mesmo quando a estrutura documental ainda não passou. Não exige schema 2 e não modifica o hub. A mesma preparação, hashes, backups e reversão se aplicam. A integração não equivale a migração aprovada. Registre separadamente `protocolo integrado/não integrado` e `schema validado/pendente/bloqueado`. Sem hub seguro, não crie links fictícios.

Em nova execução, faça o diagnóstico do estado atual, identifique somente o delta ainda necessário e não repita alterações concluídas. Recupere um diário pendente antes de iniciar outra transação sobre os mesmos arquivos. Se schema, conteúdo, guia e links estão corretos, não escreva nenhum arquivo nem atualize datas. Uma auditoria não aplica planos.
