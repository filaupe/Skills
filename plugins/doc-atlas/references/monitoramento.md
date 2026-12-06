# Monitoramento local

Os comandos stats e gain leem o histórico operacional sem registrar novas operações. O escopo padrão é global. Exemplos:

```powershell
docatlas gain
docatlas stats --global
docatlas stats --days 30
docatlas stats --project --days 7
docatlas stats --project --root D:/projeto --json
docatlas stats --codex-log C:/caminho/rollout.jsonl
```

## O que é medido

- Contagens por operação e origem (MCP/CLI), erros, bytes da resposta e latência do processamento (sem tempo de gravação do banco).
- Reuso, mudanças e remoções nos índices documentais e de símbolos, parsing e reuso de AST. Percentuais são reuso/(reuso+mudanças), sem remoções.
- Grupos de evidência vazios, chamadas limitadas, refinamentos explícitos (expand/seções) e repetições exatas em 24h, não equivalência semântica.
- Quantidade de setup-status com up_to_date; não comprova que o agente encerrou a tarefa.

## Como interpretar a economia

A estimativa compara o tamanho integral dos arquivos selecionados como evidência (sem ler seus textos novamente) com os bytes da resposta. Ambos são convertidos pela aproximação de quatro bytes UTF-8 por token. Uma resposta maior gera ganho negativo. Operações sem evidência, erros, grupos vazios ou recuperações limitadas são excluídas da comparação; setup e auditoria não têm baseline. Observe a cobertura comparable_calls. A métrica não representa tokens faturados, nem inclui prompt, cache do LLM, chamadas extras, resultados anteriores ou o contrafactual de uma tarefa sem DocAtlas.

## Codex: tokens reais e protocolo

Forneça explicitamente um ou mais logs JSONL (codex exec --json ou rollout em formato reconhecido). O relatório agrega tokens registrados de turnos concluídos e interrompidos/em andamento (quando há dados de uso), incluindo cache e tokens sem cache, e conta a primeira recuperação reconhecida. O argumento --eligible declara que todos os turnos concluídos nos logs selecionados exigiam recuperação; somente então é exibida a taxa de primeira chamada project_context bem-sucedida. Este é um indicador aproximado, não mede a precisão dos argumentos, todas as exceções do protocolo ou tarefas em logs não selecionados. O bloco Codex independe de --days e --project e não é armazenado no banco. Não passe logs que não esteja autorizado a ler.

## Privacidade e armazenamento

Windows: %LOCALAPPDATA%/DocAtlas/metrics/usage-v1.sqlite3. Linux/macOS: $XDG_STATE_HOME/docatlas/metrics/usage-v1.sqlite3, ou ~/.local/state/docatlas/metrics/usage-v1.sqlite3. O diretório pode ser definido pelo host com DOCATLAS_METRICS_DIR (absoluto, dedicado e fora do projeto). O banco contém somente contagens, tempos, nomes fixos de operação, versão, identificadores de projeto e fingerprints com hash salgado; nenhum texto, caminho de projeto ou resultado bruto. Hashes permitem identificar repetições, não são anonimização absoluta. O banco é local e não criptografado; proteja o diretório do usuário.

DOCATLAS_METRICS=0 desabilita coleta (sem apagar histórico). DOCATLAS_METRICS_DEBUG=1 mostra falhas de coleta em stderr. Em sandbox que não permita gravação externa, a operação continua e a métrica pode ser omitida: não contorne permissões. Não existe garantia de cobertura de todas as chamadas. Use armazenamento separado ou desabilite a coleta para benchmarks/testes.
