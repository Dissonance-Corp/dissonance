# Planos de hospedagem: desenho

[English](../hosting-plans.md) · **Português (Brasil)**

**Situação:** as regras das seções 1 a 6 foram definidas pelo dono em
21/11/2026. **Construído:** o passo 1 da seção 9, os planos e os limites
deles no backend (`Dissonance.Plans`); o passo 2 na web e no aplicativo
nativo, a página Plano nas configurações do servidor e as recusas
explicadas; e a primeira parte do passo 3, o catálogo e a compra de vagas
pela AbacatePay (`Dissonance.Billing`), experimentada no modo de teste
deles, com o endpoint dos webhooks e, na web e no aplicativo nativo, a
compra de vagas pela página Plano; e, do passo 4, o cancelamento, o fim do
período pago, a conferência com o provedor, os reembolsos, o teste e os
avisos; e o passo 5, os apoiadores, no backend e nos dois aplicativos.
Do passo 6, a parte do código está pronta: um modo de ensaio
(`BILLING=test`) que mantém chaves de teste longe de uma instância de
verdade, o link para os termos da instância ao lado do botão que leva ao
pagamento, e o guia de quem opera ([deployment.md](deployment.md), seção
6). O que falta dele está fora do código, então o `BILLING` fica desligado
em todo lugar.
Em 25/12/2026 o dono decidiu que a hospedagem paga nunca roda no servidor
pessoal, www.dissonance.com.br: ela ganha uma instância própria, em
pro.dissonance.com.br (seção 1, "Onde roda").
A seção 10 lista o que ainda está em aberto.

Como uma instância pode cobrar pela hospedagem de servidores. Substitui o
plano do "módulo de pagamentos" de novembro de 2026: a parte de pagamento
daquele plano fica (seção 7), o produto (licenças de funcionalidade
entregues a usuários) não.

## 1. O que é vendido

- **A hospedagem de um servidor numa instância.** Quem não quer rodar a
  própria instância cria um servidor numa que vende hospedagem. Servidores
  pequenos são gratuitos; os maiores pagam.
- **O software continua livre.** O Dissonance é AGPL-3.0-or-later. Uma
  instância própria fica com a cobrança desligada (o padrão): sem planos,
  sem limites, sem telas de compra.
- **Nada é apagado por falta de pagamento.** Um servidor que para de pagar
  volta para o plano gratuito (seção 6).
- **Preços e limites ficam num catálogo** no banco de dados, não no código.
- **As credenciais de pagamento ficam no ambiente do backend.** Os
  aplicativos nunca as veem.

### Onde roda

**Quem paga nunca fica na www.dissonance.com.br.** Aquele servidor é do
próprio dono, dividido com amigos, e recebe cada merge na `main` assim que
as verificações passam. Quem paga não deve ser quem descobre um defeito, e
os dados de desconhecidos não devem ficar ao lado dos dados dos amigos.

- **A hospedagem é vendida numa instância própria, a
  pro.dissonance.com.br:** outra máquina, com banco de dados, uploads,
  chaves e backups só dela. Fora o domínio, nada é dividido com o servidor
  pessoal, nem as contas: quem usa os dois tem uma conta em cada.
- **Um endereço só para todos os clientes.** Um endereço por cliente
  (`cliente.dissonance.com.br`) fica para depois: hoje uma instância
  responde num endereço só, então isso pede código novo.
- **Os aplicativos começam no servidor pessoal.** No de desktop, o cliente
  digita o endereço novo uma vez. O de celular tem o endereço fixado quando
  é gerado ([mobile.md](mobile.md)), então a hospedagem precisa de um
  aplicativo de celular próprio.
- **Ela é instalada como qualquer instância própria** (`./dissonance`,
  [setup-wizard.md](setup-wizard.md)) e só passa para versões
  `server-vX.Y.Z`, nunca para a `main`.
- **O `BILLING` fica desligado na www.dissonance.com.br, para sempre.** Os
  servidores de lá continuam sem planos e sem limites.
- **Na instância de hospedagem, o `BILLING=on` vem antes do primeiro
  cliente.** Um servidor criado com ele desligado é um legado: gratuito,
  sem limites, para sempre (seção 2).
- **Quem paga traz pessoas sem pedir a um admin:**
  `SERVER_INVITE_SIGNUP=on` lá, para o link de convite de um servidor
  também criar a conta ([security.md](security.md), "Cadastro", diz o que
  isso abre).
- **As versões novas do aplicativo de desktop também precisam chegar lá.** O
  aplicativo pega as atualizações do servidor com que ele fala, e o job de
  release entrega cada build a um servidor só, hoje a www.dissonance.com.br.
  Antes do primeiro cliente ele precisa entregar aos dois, ou os aplicativos
  dos clientes nunca se atualizam.

O backend e o aplicativo de desktop não mudam para isso; o job de release,
sim, e o aplicativo de celular precisa de um build para o endereço novo. A
instância ainda não existe, nem o subdomínio dela.

## 2. Planos

Cada servidor tem um plano. Mensagens diretas e conversas em grupo não têm
plano nem limites.

| Plano | Quais servidores | Limites |
| --- | --- | --- |
| Legado | Todo servidor que existir no dia em que a cobrança for ligada | Os de hoje, para sempre, sem custo |
| Gratuito | Todo servidor criado depois disso | Seção 3 |
| Teste | Um servidor novo nos primeiros 3 dias, se o dono quiser (seção 4) | Como o pago, com até 20 membros |
| Pago | Um servidor com vagas pagas (seção 4) | Os de hoje, com membros até o número de vagas, nunca menos que no gratuito |

Os limites "de hoje" são os que estão no código agora: 50 emojis, 30
figurinhas, 100 sons na soundboard, sem limite de membros, canais ou
mensagens.

## 3. O plano gratuito

| Limite | Gratuito | Hoje |
| --- | --- | --- |
| Membros | 10 | sem limite |
| Canais de texto | 3 | sem limite |
| Canais de voz | 3 | sem limite |
| Mensagens mostradas, todos os canais somados | as 10.000 mais novas | todas |
| Emojis | 10 | 50 |
| Figurinhas | 10 | 30 |
| Sons da soundboard | 10 | 100 |
| Buscas de GIF (KLIPY/GIPHY) | 20 por pessoa por dia | 90 por minuto |
| Capa do servidor | a padrão | duas cores quaisquer |
| Clipes de uma live | não | sim |
| Servidores gratuitos e em teste que uma pessoa pode ter | 3 | sem limite |

- **Só é limitado o que o servidor consegue impor.** Desenhar numa tela
  compartilhada, pedir o controle dela e as qualidades do microfone e da
  tela são iguais em todos os planos. Só os aplicativos poderiam
  segurá-los, e um aplicativo modificado poderia ignorar isso; o
  Dissonance é software livre, então esse aplicativo pode existir.
- **Mensagens.** Um servidor gratuito continua aceitando mensagens e
  mostra as 10.000 mais novas, contadas em todos os canais dele. As mais
  antigas ficam guardadas, não aparecem nem são achadas pela busca, e
  voltam quando o servidor é pago. Mensagens apagadas continuam contando:
  apagar uma não traz de volta uma mais antiga. Apagar um canal inteiro
  traz: as mensagens dele somem de vez, e as mais antigas dos outros canais
  ocupam os lugares.
- **Servidores por pessoa.** Contam os servidores gratuitos e em teste de
  que a pessoa é dona; os legados e os pagos não contam. O limite vale ao
  criar um servidor e ao receber a posse de um.
- **GIFs.** Uma busca não é feita num servidor (o seletor também abre nas
  mensagens diretas), então este limite acompanha a pessoa: quem só está
  em servidores gratuitos tem 20 buscas por dia, em qualquer lugar; quem
  está num servidor pago ou legado não tem limite. Uma busca conta quando
  chega ao provedor, cada página de resultados inclusive; uma resposta que
  vem do cache não conta. A lista de populares, os favoritos e a biblioteca
  de GIFs do próprio servidor não são contados. O dia é contado em UTC.
- **Clipes** são recusados pelo servidor quando são enviados.

O servidor responde a cada pedido com o plano do servidor, os limites e o
uso, para os aplicativos mostrarem "7 de 10 emojis" e explicarem uma recusa
em vez de falhar em silêncio.

## 4. O plano pago

**Preço por membro** (uma "vaga"), vindo do catálogo:

| | Mensal | Anual |
| --- | --- | --- |
| BRL | R$ 4,90 | R$ 39,90 |
| USD | US$ 2,90 | US$ 23,90 |

O preço anual equivale a cerca de 8 meses do mensal, nas duas moedas.

- Uma assinatura compra um número de vagas para um servidor. **Todo membro
  ocupa uma vaga,** o dono inclusive: o limite de membros do servidor é o
  número de vagas dele, nunca menor que o do plano gratuito (seção 3), e
  uma assinatura começa com pelo menos tantas vagas quantos membros o
  servidor tem.
- **Vagas que não cobrem os membros não compram o plano pago.** Um servidor
  pago com menos vagas que membros fica limitado como um gratuito (seção 6)
  até as vagas cobrirem todo mundo de novo: mais vagas, ou menos membros.
  Acontece quando uma de várias assinaturas acaba, ou quando uma compra é
  paga depois de o servidor crescer. Sem isso, 20 vagas e depois mais 1, com
  as 20 canceladas, mantinham um servidor de 20 pago pelo preço de uma.
- Quanto um servidor paga:

  | Membros | Mensal | Anual |
  | --- | --- | --- |
  | 5 | R$ 24,50 | R$ 199,50 |
  | 21 | R$ 102,90 | R$ 837,90 |
  | 50 | R$ 245,00 | R$ 1.995,00 |
  | 100 | R$ 490,00 | R$ 3.990,00 |

- A AbacatePay cobra só em BRL. Os preços em USD ficam no catálogo e passam
  a ser vendidos quando entrar um provedor que cobre em USD (seção 7).
- **Mais vagas no meio de um ciclo são uma assinatura separada,** com a
  própria data de início e a própria renovação, pelo preço cheio. As vagas
  de um servidor são a soma das assinaturas ativas dele. Nada é cobrado
  proporcionalmente, e cada assinatura é reduzida ou cancelada sozinha, no
  fim do ciclo dela.

### Teste

Um servidor novo pode passar os primeiros **3 dias** como pago, sem custo,
com até 20 membros.

- O dono escolhe ao criar o servidor: começar com o teste, ou começar no
  plano gratuito. Nada de pagamento é pedido.
- Um servidor tem um teste. Servidores legados e servidores que já foram
  pagos não têm.
- Um servidor em teste conta entre os 3 servidores gratuitos e em teste
  que uma pessoa pode ter (seção 3).
- Quando os 3 dias acabam o servidor vai para o plano gratuito, pelas
  regras da seção 6: o que foi feito durante o teste fica, e o que estiver
  acima dos limites gratuitos não pode crescer. O dono é avisado na
  véspera.
- Assinar durante o teste mantém o servidor pago, sem intervalo.

## 5. Apoiadores

Os membros podem ajudar a pagar o servidor em que estão. Parece o "impulso
de servidor" do Discord, com uma diferença: **paga a conta e não libera
nada.**

- Um membro compra vagas para um servidor, com a própria assinatura e o
  próprio meio de pagamento. Essas vagas somam no total do servidor, junto
  com as do dono.
- **Só o dono torna um servidor pago.** O limite de membros de um servidor
  pago é o número de vagas, então a primeira compra decide quanta gente
  cabe, e o dono não cancela o que outra pessoa paga: um membro pagando 5
  vagas travaria em 5 um servidor gratuito de 5 (limite 10), por um ano no
  preço anual. Um membro apoia um servidor que já é pago, onde mais vagas só
  abrem espaço.
- Depois de pago, um servidor pode ser pago pelo dono, pelos apoiadores ou
  pelos dois. Pago só pelos apoiadores (as vagas do próprio dono acabaram),
  ele ainda recebe pelo menos tantos membros quanto um servidor gratuito: as
  vagas deles só abrem espaço.
- **O dinheiro vai para quem roda a instância, nunca para o dono do
  servidor.** Não há saldos, transferências entre pessoas nem repasses.
- Os apoiadores aparecem para os outros membros do servidor.
- Só quem paga pode cancelar a própria assinatura. O dono vê quem apoia o
  servidor e com quantas vagas.
- Nada muda sozinho quando chega um apoiador: as vagas do dono ficam como
  estão até o dono reduzi-las.
- Um apoiador que sai do servidor, ou é removido dele, tem a assinatura
  cancelada no fim do período pago. As vagas ficam até lá.
- Quando as vagas de um apoiador acabam, o dono é avisado. Se o servidor
  ficar com mais membros que vagas, vale a seção 6.

**Quando o servidor passa para outra pessoa.** Uma assinatura é de quem a
paga, não do cargo de dono, e apoiar um servidor nunca muda quem é o dono.
Depois de uma transferência cada assinatura segue como estava: o antigo
dono continua pagando a dele, como apoiador, até cancelá-la ou sair do
servidor. Antes de confirmar a transferência o dono vê quais vagas são
dele e até quando estão pagas, e o novo dono recebe a mesma informação.

## 6. Quando um pagamento falha ou uma assinatura acaba

```
ativa ── renovação falha ──> carência ── tentativas acabam ──> encerrada ──> plano gratuito
  │                             └── uma tentativa é paga ──> ativa
  └── cancelada por quem paga ──> paga até o fim do período ──> encerrada
```

- **Cancelar interrompe a renovação, não o acesso.** O servidor continua
  pago até o fim do período já pago.
- **Carência: 7 dias num plano mensal, 30 num anual.** Enquanto o provedor
  tenta de novo uma cobrança que falhou, o servidor continua pago e quem
  paga é avisado a cada tentativa, no aplicativo e por e-mail. Na
  AbacatePay a duração é a política de novas tentativas da assinatura.
- **Reembolsos e contestações** encerram a assinatura na hora.
- **Voltar para o plano gratuito não apaga nada:**

  | Acima do limite gratuito | O que acontece |
  | --- | --- |
  | Mais de 10 membros | Ninguém é removido. Ninguém novo entra. |
  | Mais de 3 canais de um tipo | Todos ficam. Nenhum novo pode ser criado. |
  | Mais de 10.000 mensagens | As 10.000 mais novas são mostradas. As mais antigas ficam guardadas e voltam quando o servidor é pago de novo. |
  | Mais de 10 emojis, figurinhas ou sons | Todos continuam utilizáveis. Nenhum novo pode ser acrescentado. |
  | Uma capa personalizada | Fica guardada, mas a padrão é mostrada. |
  | Clipes | Nenhum clipe novo. |
  | Um dono com mais de 3 servidores gratuitos | Fica com todos. Não pode criar outro. |

- **Pagar de novo devolve tudo na hora,** já que nada foi removido.
- **Um servidor pago cujas vagas não cobrem os membros** fica sob a mesma
  tabela até cobrirem (seção 4). O plano dele continua "pago", as
  assinaturas seguem, e a página Plano diz quantas vagas faltam.

## 7. Como é construído

Neste repositório, em duas camadas.

**Planos (`Dissonance.Plans`), sempre presente.** O plano de cada servidor,
os limites de cada plano e uma função que o resto do backend consulta antes
de deixar algo passar ("este servidor comporta mais um membro?"). Com a
cobrança desligada, todo servidor é ilimitado.

**Cobrança (`Dissonance.Billing`), desligada por padrão** (`BILLING=on`
liga), como a federação. `BILLING=test` ensaia com a chave de teste do
provedor e pagamentos que não são de verdade, e `BILLING_TERMS_URL` é onde
a instância publica os termos dela. O provedor AbacatePay lê `ABACATEPAY_API_KEY` e
`ABACATEPAY_WEBHOOK_SECRET`, e recebe os webhooks em
`/api/webhooks/abacatepay`, junto dos outros webhooks.

| Peça | O que faz |
| --- | --- |
| Catálogo | Planos, ciclos, preços por moeda e limites, em tabelas que um administrador edita |
| Assinaturas | Quem paga quantas vagas de qual servidor, até quando, em que estado |
| Provedor | Uma interface: criar um checkout, ler uma assinatura, mudar as vagas, cancelar, verificar um webhook |
| Provedor AbacatePay | A primeira implementação dessa interface |
| Webhooks | Recebe, verifica, registra e enfileira os eventos do provedor |
| Reconciliação | Lê de tempos em tempos cada assinatura ativa no provedor e corrige o que estiver diferente |

Para os aplicativos: o `GET /api/health` diz `billing: true` onde a
hospedagem é cobrada; um servidor traz o `plan` dele; o
`GET /api/servers/:id/plan` dá o plano, as vagas, os limites e o uso; uma
recusa é um 403 com `{"error": "plan_limit", "limit": "members", "max": 10}`;
e uma página de mensagens diz `older_hidden: true` quando o histórico acaba
por causa do plano.

A única coisa que a cobrança faz no resto do sistema é definir o plano e as
vagas de um servidor. Nada fora dela sabe qual provedor foi usado.

Regras dos webhooks:

- O pedido é conferido antes de qualquer outra coisa (o segredo do
  provedor, e a assinatura dele do corpo bruto), e o evento é registrado
  com o id que o provedor lhe deu, que é único: um evento repetido recebe
  200 e não é processado de novo.
- Só é registrado o que aponta para uma assinatura. O corpo do evento traz
  o nome, o e-mail e o documento de quem paga, e nada disso é guardado.
- Um evento nunca muda um plano pelo próprio conteúdo. Ele faz o backend
  ler a assinatura na API do provedor, e essa resposta é a que vale. Isso
  também resolve eventos que chegam fora de ordem.
- O endpoint responde assim que o evento é registrado e o trabalho roda
  num worker, como a caixa de saída da federação. Um evento com o qual a
  API do provedor ainda não concorda, ou sobre o qual ela não pôde ser
  consultada, é tentado de novo, com esperas maiores, até dez vezes.

Comparado com o plano de novembro de 2026:

| Aquele plano | Aqui |
| --- | --- |
| PaymentService, PaymentProvider, AbacatePayProvider, PaymentWebhookHandler, SubscriptionService, PaymentReconciliationService | Ficam, dentro de `Dissonance.Billing` |
| PurchaseService (compras avulsas) | Não é construído por enquanto: hospedagem é assinatura |
| LicensePool, LicenseGrant, LicenseAssignment | Substituídos por vagas no servidor; nada é atribuído a uma pessoa |
| Entitlement Engine | `Dissonance.Plans` |
| Auditoria | O registro de eventos e o histórico de cada assinatura |

**Comprar vagas, como foi construído.** O dono pede um checkout
(`POST /api/servers/:id/billing/checkout` com o ciclo e as vagas) e recebe
a página do provedor para pagar. Uma assinatura é criada aqui antes,
pendente, e o id dela é a referência que o provedor recebe. Voltar daquela
página não prova nada: o aplicativo pede que a assinatura seja confirmada
(`POST …/billing/subscriptions/:id/sync`), o backend a lê no provedor, e só
uma assinatura ativa torna o servidor pago, com a soma das vagas das
assinaturas dele. O `GET /api/servers/:id/billing` lista o que está à venda
e quem paga. Apagar um servidor cancela as assinaturas dele no provedor.

**Vagas e membros, como foi construído.** Quantas vagas uma compra precisa é
conferido quando o checkout é criado; o que vale depois é conferido onde os
limites são lidos. O `Plans.limits/2` dá a um servidor pago os limites do
plano gratuito enquanto o `Plans.seats_short/1` (membros menos vagas) for
maior que zero, então todo limite acompanha na hora, sem estado para manter
em dia: canais, emojis, a janela de mensagens, clipes, a capa, e as buscas
de GIF dos membros dele. O plano continua `paid`; o `GET …/plan` e o
`GET …/billing` trazem `seatsShort`, e os dois aplicativos dizem isso na
página Plano. Um servidor pago cujas vagas cobrem os membros recebe o maior
entre o número de vagas e o limite de membros do plano gratuito (nenhum, se
o gratuito não tiver); é esse o `members` nos `limits` do `GET …/plan`.

**Pelo aplicativo nativo** a página do provedor abre no navegador, então o
aplicativo não vê o pagamento terminar. Enquanto um checkout está aberto, a
página Plano avisa e o aplicativo pede a confirmação cada vez que a janela
dele volta para a frente (durante meia hora) e quando a pessoa diz que
pagou. Ele também lê a página de novo quando o servidor avisa que o plano
mudou, e é assim que aparece um pagamento confirmado por webhook. Depois de
pagar, o navegador cai no endereço daquele servidor no aplicativo web, que
também pede a confirmação se a pessoa estiver com a sessão aberta lá.

**A vida de uma assinatura, como foi construída.**

- **Cancelar** (`DELETE …/billing/subscriptions/:id`) é de quem paga, nem
  do dono do servidor. Interrompe a renovação no provedor; as vagas ficam
  até o fim do período já pago.
- **A carência** não precisa de um estado próprio: enquanto o provedor
  tenta de novo uma renovação que falhou, ele mantém a assinatura ativa, e
  o servidor continua pago. Quando as tentativas acabam, o provedor a
  cancela, sem mais nada pago.
- **O fim do período pago.** Uma vez por minuto, as assinaturas canceladas
  cujo período pago acabou são encerradas, e um servidor sem vagas volta
  ao plano gratuito. Ninguém é removido e nada é apagado.
- **Conferência.** Um webhook pode se perder, então o provedor é
  consultado de novo num ritmo: a cada hora sobre uma assinatura com a
  renovação vencendo, uma vez por dia sobre as outras ativas, e a cada seis
  horas, durante uma semana, sobre um checkout que ainda não foi pago.
- **Um reembolso ou uma contestação** encerra a assinatura na hora, lá e
  aqui, depois de o provedor confirmar.
- Uma assinatura cancelada nunca volta a ficar ativa, responda o provedor
  o que responder depois: as respostas dele atrasam em relação a um
  cancelamento.
- **O teste** é um plano próprio na tabela `plans` (20 membros, 3 dias),
  escolhido quando o servidor é criado (`trial: true`) e oferecido marcado
  no diálogo dos dois aplicativos. O `/api/health` diz quantos dias ele
  dura. Uma vez por minuto, os testes que acabaram viram servidores
  gratuitos. Comprar vagas durante o teste torna o servidor pago na hora.
- **Os avisos** (`Dissonance.Billing.Notices`) são um item da caixa de
  entrada do tipo `billing` e um e-mail, cada um com o nome do servidor e
  um caminho até ele:

  | Aviso | Para quem | Quando |
  | --- | --- | --- |
  | O pagamento falhou | Quem paga a assinatura | A cada tentativa que falha: cada uma é um evento do provedor, contado uma vez |
  | O teste acaba amanhã | O dono | Uma vez, a um dia do fim, a menos que o servidor já pague |
  | O servidor voltou ao plano gratuito | O dono daquele momento | Quando o teste ou as vagas pagas acabaram. Diz que nada foi apagado |
  | As vagas de um apoiador acabaram | O dono | Quando vagas pagas por outra pessoa acabaram e o servidor continua pago. Diz quantas vagas sobraram |
  | O dono anterior continua pagando vagas | O novo dono | Quando o servidor passa para ele. Diz de quem são as vagas, quantas, e até quando pelo menos |

  Um aviso nunca faz falhar o que o causou. Os e-mails existem em português
  e em inglês e saem em português, porque o servidor ainda não guarda o
  idioma de cada pessoa; o item da caixa de entrada fica no idioma do
  aplicativo.

**Os apoiadores, como foram construídos** (seção 5).

- **Qualquer membro compra vagas de um servidor que já é pago,** pelo mesmo
  checkout do dono. A regra de quantas também é a mesma: uma compra precisa
  de uma vaga para cada membro que as vagas do servidor ainda não cobrem, e
  de uma pelo menos. Então um apoiador pode acrescentar uma vaga só, ou as
  que faltam.
- **Num servidor que não é pago (gratuito, ou em teste) só o dono compra.**
  Qualquer outra pessoa recebe 403 `owner_starts`, e o `GET …/billing` diz
  `ownerStarts` para os aplicativos explicarem em vez de mostrar o
  formulário. Um checkout que um membro criou enquanto o servidor era pago,
  e pagou depois de ele voltar ao plano gratuito, também não o torna pago
  (`Billing.apply_to_server/1`): a assinatura corre, e as vagas dela contam
  a partir do momento em que o dono comprar de novo.
- **Um convidado de outra instância não compra:** a conta dele não é desta
  instância para cobrar. Um servidor legado não vende nada a ninguém.
- **Quem apoia** é quem paga vagas que contam, fora o dono. Cada membro na
  lista de um servidor traz `supporter`, e cada assinatura no
  `GET …/billing` diz se é de um apoiador.
- **Só quem paga cancela,** como antes. O dono não cancela a assinatura de
  um apoiador, nem o novo dono a do anterior.
- **Um apoiador que não está mais no servidor** (saiu, foi expulso, banido,
  ou a conta não existe mais) tem a renovação interrompida em até um
  minuto, pelo mesmo trabalho que encerra o que acabou. As vagas ficam até
  o fim do período já pago. Se não der para avisar o provedor, tenta-se de
  novo a cada minuto. Um checkout pago depois de sair vale pelo primeiro
  período e é interrompido do mesmo jeito.
- **Uma transferência não muda nenhuma assinatura.** As vagas do dono
  anterior passam a ser de um apoiador, e o novo dono é avisado.
- **Não libera nada para o apoiador:** os limites são do servidor.
- **Nos dois aplicativos:** o menu do servidor tem um item
  **Plano** para todo membro, que abre só a página Plano para quem não pode
  mudar nada nas configurações. Lá um membro que não é o dono recebe a
  oferta de apoiar o servidor, com o aviso de que isso não libera nada para
  ele. Quem apoia tem uma marca ao lado do nome na lista de membros e uma
  etiqueta na lista de quem paga. Antes de confirmar uma transferência, o
  dono lê quantas vagas paga, até quando, e que elas continuam sendo dele.

**AbacatePay, pela documentação e pelo modo de teste dela em 21/11/2026:**

- Um produto lá é um preço com um ciclo, e não pode ser alterado depois.
  Cada preço do catálogo é um produto cuja referência traz o ciclo e o
  valor (`dissonance-seat-monthly-490`): outro preço é outro produto.
- Um checkout de assinatura aceita um produto e uma quantidade, e é pago
  com cartão. O Pix Automático é liberado conta a conta pelo suporte deles,
  e as assinaturas precisam estar liberadas na conta para produção.
- O checkout deles pede a quem paga nome, CPF ou CNPJ, e-mail, telefone e
  endereço. O Dissonance não envia nada sobre quem paga e não guarda nada
  disso.
- Uma assinatura paga diz até quando está paga (`currentPeriodEnd`), e é
  essa data que o Dissonance guarda.
- **A consulta de uma assinatura atrasa em relação a uma mudança.** Depois
  de um cancelamento ela continuou respondendo "ativa" por cerca de dois
  minutos, enquanto a lista deles já dizia "cancelada". Então um evento
  pode chegar antes de a própria API deles concordar com ele: o backend
  pergunta de novo mais tarde até os dois concordarem, e nunca tira o
  estado do evento.
- Uma cobrança de R$ 14,70 mostrou uma taxa da plataforma de R$ 1,00. Se a
  taxa for R$ 1,00 fixo por cobrança, uma vaga mensal (R$ 4,90) perde um
  quinto. A confirmar na página de preços deles antes da produção.
- Uma mudança de quantidade vale a partir do ciclo seguinte, sem cobrança
  proporcional.
- Cobranças que falham são tentadas de novo por uma política que nós
  definimos (1 a 10 tentativas, com 1 a 30 dias entre elas). O Dissonance
  pede quatro: em 7 dias para um preço mensal, em 30 para um anual. Depois
  da última, a própria AbacatePay cancela a assinatura.
- Cancelar pela API é imediato.
- Eventos: `subscription.completed`, `subscription.renewed`,
  `subscription.payment_failed`, `subscription.plan_changed`,
  `subscription.cancelled`, `checkout.refunded`, `checkout.disputed`,
  `checkout.lost`, cada um com um id que se repete numa nova tentativa.
- Verificação: um segredo (`X-Webhook-Secret`), e um HMAC-SHA256 do corpo
  bruto no `X-Webhook-Signature`. A chave dessa assinatura é uma constante
  impressa na documentação deles, igual para todas as contas: ela mostra
  que o corpo chegou inteiro, e só o segredo mostra quem enviou.
- Cobra só em BRL. Produção exige uma empresa (CNPJ; MEI é aceito).
  Enquanto a conta não é verificada, só o modo de teste funciona.

## 8. Nos aplicativos

- Uma página **Plano** nas configurações do servidor: o plano, o uso contra
  cada limite, as vagas, quem paga por elas, e os botões de assinar, mudar
  as vagas, apoiar e cancelar. Primeiro na web, depois no nativo.
- Pagar abre o checkout do provedor no navegador, nos dois aplicativos.
- Quando um limite recusa algo, o aplicativo diz qual limite e, para quem
  pode pagar, como aumentá-lo.
- Todo texto vai em `frontend/src/i18n/catalog`, nos nove idiomas.
- Numa instância com a cobrança desligada nada disso aparece.

## 9. Ordem do trabalho

1. **Planos e limites** no backend. Os servidores existentes viram legado.
   Com a cobrança desligada nada muda para ninguém.
2. **Os aplicativos** mostram o plano e os limites, e explicam as recusas.
3. **Cobrança** contra o modo de teste da AbacatePay: catálogo, checkout,
   webhooks.
4. **A vida de uma assinatura:** o teste, renovação, carência,
   cancelamento, volta ao gratuito, avisos, reconciliação.
5. **Apoiadores.**
6. **Produção:** a empresa, a conta da AbacatePay verificada, termos de uso
   e política de reembolso, e então a instância de hospedagem (seção 1,
   "Onde roda"), com `BILLING=on` e os builds do aplicativo de desktop
   antes do primeiro cliente.

Os limites vêm com o `BILLING=on`, então só no passo 6: antes disso um
servidor novo ficaria limitado sem ter como pagar.

## 10. Perguntas em aberto

Nenhuma trava os cinco primeiros passos.

1. **Um provedor que cobre em USD.** Até existir um, só os preços em BRL
   são vendidos.
2. **Fora do código.** A empresa (CNPJ ou MEI), notas fiscais, termos de
   uso e o direito de desistir de uma compra online em sete dias.
   Necessária para o passo 6.
3. **Quem pode criar conta na instância de hospedagem.** Com
   `REGISTRATION=invite`, o padrão, um cliente novo precisa de um admin
   antes de poder comprar; com `open`, qualquer pessoa se cadastra e usa o
   plano gratuito. Necessário para o passo 6.
