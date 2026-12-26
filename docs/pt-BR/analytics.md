# BI (painel de administração)

[English](../analytics.md) · **Português (Brasil)**

Números de uso do Dissonance para a equipe (`require_team`): mensagens, pessoas ativas, novos
membros, horários, rankings. Só contagens, autores e horários. O conteúdo das mensagens nunca é lido.

## Arquitetura

O painel não conta as tabelas brutas: lê **agregados diários**, então o custo depende do número de
dias e de servidores pedidos, não de quantas mensagens existem.

```
messages, direct_messages, users, server_members
        │   (um dia local por vez: INSERT … SELECT … GROUP BY)
        ▼
analytics_*_days  ◄── Dissonance.Analytics.RollupWorker (a cada 5 min)
        │
        ▼
GET /api/admin/analytics/v2 ── Dissonance.Analytics.Report
```

| Tabela | Uma linha por | Para quê |
| --- | --- | --- |
| `analytics_channel_days` | dia × canal | mensagens; ranking de canais e de servidores |
| `analytics_user_days` | dia × escopo × autor | pessoas ativas (distintas), ranking de pessoas. Escopo = servidor, ou o id fixo das DMs (`Rollup.dm_scope/0`) |
| `analytics_hour_days` | dia × escopo × hora | mapa de calor dia da semana × hora |
| `analytics_server_days` | dia × servidor | quem entrou no servidor |
| `analytics_global_days` | dia | DMs e cadastros (não pertencem a um servidor) |
| `analytics_rollup_state` | marcador | até onde o histórico já foi processado |

- **Dia** = dia local em America/Sao_Paulo, como o painel sempre usou.
- **Ativo** = escreveu pelo menos uma mensagem no dia (num canal; na plataforma toda, DMs também).
- **Não contam:** mensagens apagadas e linhas de sistema. Um dia já processado mantém os números
  se uma mensagem for apagada depois (só hoje e ontem são refeitos).
- **Sem chave estrangeira:** um canal, servidor ou pessoa apagado continua nos números (aparece
  como apagado nos rankings).

### O worker

`Dissonance.Analytics.RollupWorker`, a cada 5 minutos, sob um *advisory lock* do Postgres (com
vários nós, só um trabalha):

1. refaz **hoje e ontem** (`Rollup.refresh_day/1`: apaga o dia e insere de novo, então repetir é
   seguro);
2. preenche os dias perdidos enquanto nenhum nó rodava (`refreshed_through`), 31 por vez, dos mais
   antigos para os mais novos;
3. processa o **histórico** para trás, 31 dias por vez, até o primeiro dia com dados
   (`backfilled_from`). Uma instalação com anos de mensagens completa o histórico aos poucos, sem
   uma consulta longa.

Os índices em `inserted_at` (mensagens, DMs, usuários, membros), criados com `CONCURRENTLY`, deixam
cada dia barato de ler.

## Tempo em voz

O LiveKit avisa o backend quando alguém entra e sai de uma call (webhooks), inclusive quando o app
fecha ou a internet cai: ele percebe a pessoa sumindo e manda o "saiu". Cada estadia vira uma linha
de `voice_sessions` (`Dissonance.Analytics.VoiceSessions`), e o rollup soma os segundos por dia ×
canal × pessoa em `analytics_voice_days`, dividindo a call que passa da meia-noite entre os dois dias, e
por dia × servidor × hora local em `analytics_voice_hour_days` (o mapa de calor de voz).

| Evento | Efeito |
| --- | --- |
| `participant_joined` | abre a estadia (uma por id de participante do LiveKit; evento repetido não duplica) |
| `participant_left` | fecha a estadia |
| `room_finished` | fecha todas as estadias ainda abertas na sala |

- Só contam **pessoas em canais de voz**: a TV do Cast (`cast:<id>`), salas desconhecidas e canais
  de texto são ignorados.
- Uma estadia sem "saiu" (webhook perdido com o backend fora do ar) conta no máximo **12 horas** e é
  fechada pelo worker.
- `POST /api/webhooks/livekit` é público: o token que o LiveKit manda em `Authorization` (HS256 com
  o segredo da API, `iss` = a chave, `sha256` = hash do corpo exato) é conferido antes de tudo.
  Assinatura errada = `401`, e nada é aplicado.

### Ligar no LiveKit

Já vem ligado. Os dois `livekit.yaml` (dev: `infra/livekit/livekit.yaml`; produção:
`infra/livekit/livekit.prod.yaml`) mandam os webhooks para o backend:

```yaml
webhook:
  urls:
    # O LiveKit roda na rede do host: o backend em 127.0.0.1:4000.
    - http://127.0.0.1:4000/api/webhooks/livekit
```

A chave que os assina (o NOME, não o segredo) vem de `LIVEKIT_WEBHOOK_API_KEY`, que o
`compose.yaml` preenche com `LIVEKIT_API_KEY`, a mesma chave de `LIVEKIT_KEYS`. Uma lista (`urls`)
não pode vir de variável de ambiente; um valor só (`api_key`) pode. Com URL e sem uma chave
conhecida o LiveKit não sobe, então as duas precisam ser a mesma chave.

Depois do deploy, confira com `docker compose logs livekit`. Para testar, entre numa call e veja
`SELECT * FROM voice_sessions ORDER BY joined_at DESC LIMIT 5`. O tempo em voz começa a contar a
partir do momento em que o webhook liga: calls de antes não são recuperadas.

## API

| Rota | Resposta |
| --- | --- |
| `GET /api/admin/analytics/v2?from=AAAA-MM-DD&to=AAAA-MM-DD&server=<id>` | relatório do período (dias locais, inclusivos; padrão: últimos 30 dias; no máximo 366). Sem `server`, a plataforma toda. `422` data inválida, `404` servidor desconhecido |
| `GET /api/admin/analytics/servers?q=<texto>` | até 20 servidores cujo nome contém o texto, os mais ativos primeiro (para o filtro) |
| `GET /api/admin/analytics?days=30` | o relatório antigo, calculado nas tabelas brutas. Fica até o app nativo usar a v2 |

O relatório v2 traz:
- `kpis`: mensagens, pessoas ativas, média diária de ativos, novos membros (cadastros na plataforma;
  entradas no servidor com filtro), DMs (só na plataforma toda), minutos em voz e pessoas em voz.
  Cada um com `value` e `previous` (o período de mesmo tamanho logo antes);
- `daily`: série diária (com os minutos em voz e `voiceUsers`, as pessoas diferentes em voz no dia);
- `topVoiceChannels`: canais de voz por minutos, com quantas pessoas passaram;
- `topVoiceUsers`: pessoas por minutos em voz, com os dias em que estiveram em voz;
- `heatmap`: mensagens por dia da semana (1 = segunda) × hora;
- `voiceHeatmap`: minutos em voz por dia da semana × hora local (`analytics_voice_hour_days`);
- `topChannels`, `topUsers`, `topServers` (só sem filtro), `topGames` (tempo total de jogo, sem
  período);
- `totals`: retrato de agora (pessoas, servidores ou membros, canais, arquivos);
- `online`: quem está conectado agora (com filtro, só os membros do servidor);
- `rolledUpFrom`: até onde o histórico já foi processado (antes disso, os números ainda são zero).

## Testes

`test/dissonance/analytics/rollup_test.exs` (rollup, fuso horário, apagadas, DMs, worker, relatório),
`voice_sessions_test.exs` (assinatura, eventos, divisão por dia),
`test/dissonance_web/controllers/analytics_controller_test.exs` (acesso, datas, filtro) e
`livekit_webhook_controller_test.exs` (webhook assinado e adulterado, de ponta a ponta).
