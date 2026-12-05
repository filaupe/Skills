# Recuperação progressiva (retrieve)

1. Se a tarefa não precisar de documentação, ignore o hub. Se o caminho ou seção já for conhecido, consulte diretamente. Para símbolo ou termo literal preciso, tente busca direcionada primeiro quando ela puder localizar a resposta com menos contexto; o hub é mais útil quando o assunto ou caminho é desconhecido. Não carregue estrutura, migração, inventário ou todos os AGENTS novamente por causa de uma consulta; respeite as instruções aplicáveis já disponíveis.
2. Caso contrário, abra o hub indicado pelo AGENTS/README ou o padrão docs/README.md. Escolha a entrada/área mais relevante por assunto, termos reais, siglas e sinônimos. Leia somente o índice da área necessária. Não siga todos os links nem dependa de IDs para buscar texto.
3. Abra o destino. Para arquivos longos ou âncoras, localize cabeçalhos/termos e leia um intervalo de linhas com contexto suficiente (inclua subseções e restrições relevantes); não leia o arquivo inteiro se uma parte basta. Se a informação estiver incompleta ou ambígua, amplie o intervalo.
4. Se a rota for insuficiente, desatualizada ou ausente, use busca literal direcionada no escopo. Priorize nomes de arquivos/cabeçalhos e termos precisos; depois sinônimos e áreas próximas. Amplie para documentação de outros pacotes e código apenas se necessário para confirmar fatos. Não busque acervos brutos por padrão.
5. Pare assim que tiver evidência suficiente. Cite caminhos e seções/linhas. Se documentação divergir do código/contrato, reporte a divergência e confira a fonte relevante; não invente resposta nem modifique arquivos na operação retrieve.

## Ferramentas opcionais

Prefira o [núcleo nativo](nativo.md) para busca literal, inventário, cabeçalhos e leitura limitada quando ele estiver disponível na própria instalação. Use `search` com escopo estreito e limite de resultados, `headings` para localizar âncoras e `section` para obter somente o trecho útil. Se o caminho ou trecho for conhecido e a leitura nativa do agente for mais simples, use-a diretamente. Não execute auditoria nem inventário amplo para consultas pontuais. Se o binário estiver indisponível, continue sem instalar nada.

Se ripgrep estiver disponível, exemplos (adapte caminhos/termos ao projeto, não execute literalmente valores de exemplo):

```powershell
rg --files docs -g '*.md' -g '!**/_archive/**'
rg -n -i -m 5 -g '*.md' -g '!**/_archive/**' -- 'termo|sinônimo' docs
rg -n '^#{1,6} ' -- docs/area/documento.md
```

Use busca em caminhos explícitos, sem seguir symlinks, sem --hidden e sem --no-ignore indiscriminados. Limite a saída e use a ferramenta nativa de leitura por intervalo. Em ausência de rg, use busca de arquivos/trechos nativa (ou Select-String/Get-Content no PowerShell; grep/sed no Unix), excluindo dependências, acervos, gerados e segredos. Não instale dependências.

Se RTK já estiver instalado e configurado, respeite seu fluxo de compressão para buscas e listagens; não instale, reconfigure hooks, force prefixos nem permita compressão omitir evidência. Prefira leitura exata para trechos críticos. Não presuma economia de tokens. Busca semântica existente pode ser usada como alternativa somente se necessária; não crie embeddings nem serviços externos.
