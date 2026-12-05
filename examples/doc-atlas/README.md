# Exemplos de navegação

- [Projeto pequeno](small-project/docs/README.md): índice plano com quatro documentos.
- [Projeto maior](large-project/docs/README.md): índice por área com 45 documentos sintéticos; só o índice da área relevante deve ser consultado.

Os dados são fictícios, gerados pelo benchmark de recuperação. Os exemplos ficam fora do pacote instalado para não ampliar o contexto da skill. Nenhuma documentação de empresa real foi usada.

Para validar na raiz do marketplace:

```powershell
python -B plugins/doc-atlas/skills/doc-atlas/scripts/validate.py --root examples/doc-atlas/small-project
python -B plugins/doc-atlas/skills/doc-atlas/scripts/validate.py --root examples/doc-atlas/large-project
```
