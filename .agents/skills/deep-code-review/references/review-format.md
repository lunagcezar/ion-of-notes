# Formato padrao da revisao profunda

Este modelo reproduz a forma da revisao profunda do projeto (baseada na
quinta rodada: commit `eca37fc`, revisao anterior `808b987`). Adapte os
numeros, categorias e secoes ao escopo real da rodada; mantenha a ordem, os
tipos de tabela, os rotulos de severidade e a separacao entre fato
reproduzido, inspecao estatica, medicao e proposta. Se o usuario pedir outro
idioma, traduza os titulos mantendo os mesmos papeis.

## 1. Cabecalho obrigatorio

```markdown
# <Ordinal> rodada de revisao - <projeto>

**Commit analisado:** `<sha>`
**Revisao anterior:** `<sha>`
**Especificacoes analisadas:** `<intervalo>`
**Alteracoes:** <n> arquivos, <n> insercoes e <n> remocoes
**Suite padrao completa:** **<n> testes aprovados, <n> falhas** (ou "nao executada" e motivo)
**Teste investigativo adicional:** **<n> falha(s) reproduzida(s)** (ou "nao executado")
```

Depois do cabecalho, escreva dois ou tres paragrafos de sintese: como o
projeto evoluiu, o principal desafio atual e o que foi executado, quais
ferramentas estavam indisponiveis e o que nao foi executado (penetration
tests, benchmark em release, capturas nativas, etc.).

## 2. Evolucao geral

Inclua uma tabela de notas qualitativas somente com categorias e rodadas
comparaveis:

```markdown
| Categoria | 1a | 2a | 3a | 4a | Atual |
|---|---:|---:|---:|---:|---:|
| Escolha tecnologica | 9 | 9 | 9 | 9 | 9 |
| Fundamentos arquiteturais | 8 | 8,5 | 8,5 | 9 | 9 |
```

Inclua um bloco de maturidade em texto e explique qualquer nota que caiu ou
subiu por causa de um achado concreto. Nunca invente notas de rodadas sem
registro no repositorio; se nao houver historico, use apenas a coluna atual e
diga isso.

## 3. Verificacao das recomendacoes anteriores

```markdown
| Spec | Recomendacao | Avaliacao |
|---|---|---|
| 277 | Publicacao assincrona do catalogo | Implementada |
| 286 | Persistencia incremental do historico | Inconsistencia encontrada |
| 287 | Benchmark colaborativo ampliado | Nao localizada |
```

Use uma avaliacao curta e consistente por linha (`Implementada`,
`Parcialmente implementada`, `Inconsistencia encontrada`,
`Nao localizada`, etc.). Destaque discrepancias entre a documentacao e o
checkout, como proposta ausente ou spec sem arquivo correspondente.

## 4. Principais achados da rodada

```markdown
| ID | Problema | Severidade | Evidencia |
|---|---|---|---|
| R5-01 | Resumo curto do problema | **Alta** | Reproduzido |
| R5-02 | Outro problema | **Alta** | Inspecao |
```

Use IDs `R<rodada>-<numero>` sequenciais. Severidades possiveis: `Alta`,
`Media-Alta`, `Media`, `Baixa-Media`, `Baixa`. Evidencias possiveis:
`Reproduzido`, `Inspecao`, `Arquitetura`, `Testes`, `Benchmark documentado`,
`Documentacao`. Apresente primeiro o achado mais importante e diga por que
ele e o mais importante.

## 5. Blocos de aprofundamento

Organize o restante em secoes tematicas conforme o diff e os achados:
persistencia e integridade dos dados, desempenho, arquitetura e
modularizacao, qualidade de codigo, UI/componentizacao/UX, seguranca e
privacidade, estrategia de testes e documentacao.

Para cada achado relevante, use este esqueleto:

```markdown
## R5-01 - Inconsistencia reproduzida na persistencia incremental do SQLite

**Severidade - Alta**

**Estado - Reproduzido atraves da API publica do armazenamento.**

Arquivos relevantes:

- `src/store/sqlite.rs:239`
- `src/store/sqlite.rs:252`

Descricao curta do mecanismo com trecho de codigo ou diagrama textual
apenas quando necessario para provar o comportamento.
```

Inclua, quando aplicavel:

- cenario passo a passo (texto ou diagrama) antes do resultado;
- teste que foi executado e resultado real (esperado versus obtido);
- delimitacao do problema: o que foi demonstrado e o que ainda nao foi;
- tabela de recomendacao `Situacao | Comportamento esperado`;
- testes obrigatorios em checklist (`- [ ] ...`).

Nao afirme que um problema foi reproduzido sem registrar o teste e o
resultado observado. Diferencie claramente risco estatico de falha
reproduzida.

## 6. Desempenho, seguranca e testes

Em desempenho: registre o cenario medido, comando, ambiente quando
relevante, antes/depois, motivo das melhorias, limites dos numeros e a
decisao recomendada (manter, medir mais, mudar arquitetura). Graficos de
barras em texto sao opcionais; tabelas com os numeros reais sao obrigatorias.

Em seguranca: descreva o que foi verificado, o que nao foi executado e os
riscos residuais. Nao transforme uma revisao defensiva em certificacao.

Em estrategia de testes: use este formato:

```markdown
## Resultado da execucao

| Resultado | Quantidade |
|---|---:|
| Testes aprovados | 595 |
| Falhas na suite padrao | 0 |
| Codigo de saida | 0 |
```

Inclua a evolucao entre rodadas, o teste investigativo adicional separado da
suite padrao, e invariantes recomendados quando fizer sentido. Informe se o
teste temporario foi removido.

Em documentacao: avalie o que mudou, liste os arquivos atualizados pela
propria revisao (`AGENTS.md`, `docs/review-findings.md`, ADRs, etc.) e
registre `git diff --check` e se houve alteracao de codigo de producao ou
commit (em revisao pura: "Nao alterei codigo de producao nem criei um
commit.").

## 7. Roadmap recomendado

Proponha um roadmap compacto em fases, com specs usando os proximos numeros
livres encontrados em `spec/`:

```markdown
## Fase A - Integridade dos contratos de armazenamento

| Spec proposta | Objetivo | Prioridade |
|---|---|---|
| 291 | Identidade, idempotencia e conflitos de revisoes historicas | Alta |
| 292 | Leitura transacional de metadados e versoes SQLite | Alta |
```

Inclua apenas fases e itens justificados pelos achados desta rodada e
mantenha propostas ausentes reservadas como recomendacao, nao como trabalho
implementado.

## 8. O que eu faria diferente nas proximas revisoes

Quando a rodada revelar que as proximas revisoes devem mudar de foco,
proponha trilhas especializadas (integridade, visual, desempenho, producao)
com os topicos de cada uma. Se nao houver motivo para mudar, omita ou
diga que o formato atual continua adequado.

## 9. Veredito final

Inclua uma tabela resumindo a preocupacao principal de cada rodada, um
fechamento curto sobre maturidade e evolucao, o problema mais importante em
**negrito** e uma lista numerada de prioridades em ordem de execucao.

Exemplo de fechamento:

```markdown
| Rodada | Principal preocupacao |
|---|---|
| Primeira | Acoplamento e organizacao arquitetural |
| Segunda | Interrupcoes e gerenciamento de operacoes |
```

## 10. Checklist antes de entregar

- [ ] Cabecalho com commit analisado, revisao anterior, specs, tamanho do diff e resultado da suite.
- [ ] Sintese do que foi executado e do que nao foi executado.
- [ ] Notas so de rodadas com evidencia registrada; queda ou subida explicada.
- [ ] Verificacao das recomendacoes anteriores e specs ausentes.
- [ ] Tabela de achados com ID, severidade e tipo de evidencia.
- [ ] Cada achado importante com arquivos, mecanismo, escopo e recomendacao.
- [ ] Testes reproduzidos separados de inspecao estatica; teste temporario removido se aplicavel.
- [ ] Resultados da suite com comando, contagem e codigo de saida.
- [ ] Roadmap com numeros de spec livres e prioridades.
- [ ] Veredito final e lista priorizada.
- [ ] Nenhuma conclusao sem evidencia no checkout atual.
