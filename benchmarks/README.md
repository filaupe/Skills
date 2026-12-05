# DocAtlas: benchmark de recuperação

Execute na raiz do marketplace:

```powershell
python -B benchmarks/retrieval.py
python -B benchmarks/retrieval.py --areas 2 --topics 2 --samples 4
```

O benchmark offline gera três acervos sintéticos com os mesmos documentos: busca textual direta (varredura Python equivalente a uma busca por termo exato), índice plano representativo do schema 1 e índice adaptativo do schema 2. As consultas são igualmente espaçadas e a ordem das variantes é rotacionada. Mede caracteres apresentados ao agente hipotético (incluindo AGENTS), arquivos lidos localmente, operações simuladas, acertos e tempo local. Não mede tokens de um LLM, não executa ripgrep e não mede a capacidade de um agente real de decidir onde procurar. Consultas por termos exatos favorecem busca textual; não extrapole para consultas ambíguas, projetos reais ou recuperação semântica. O tempo varia por máquina/cache. O índice plano é uma representação da navegação antiga, não a execução do plugin antigo.

## Benchmark com Codex real (opcional, consome quota)

```powershell
python -B benchmarks/retrieval.py --live --model MODELO_DISPONIVEL --effort medium --samples 4
```

Substitua MODELO_DISPONIVEL por um modelo acessível; requer Codex CLI autenticado e opções compatíveis. Cada consulta usa sessão efêmera e sandbox somente leitura, em fixture sintética sem dados pessoais. Não instala plugins nem altera configuração. São três sessões por pergunta e repetição. Mede tokens de entrada, cache e saída reportados no JSONL do Codex, acertos, eventos de ferramentas suportados e tempo. Falhas/uso ausente são reportados e excluídos das medianas de uso. Não compara exatamente as versões instaladas da skill: compara políticas de navegação persistidas no AGENTS e estruturas documentais. Para generalizar, teste também consultas naturais, sinônimos, caminhos conhecidos, dados ausentes e projetos reais autorizados. Compare configurações idênticas, informe modelo, esforço, repetições e resultados; não misture medidas de caracteres e tokens.

## Resultado offline

Ver [resultado da rodada local](results/offline-240.json). Compare medianas, não somente arquivos lidos; a busca nativa pode expor menos caracteres que qualquer índice. Não existe garantia universal de economia. A versão adaptativa procura equilibrar descoberta semântica, contexto e manutenção; o fluxo permite busca direta sempre que mais útil.
