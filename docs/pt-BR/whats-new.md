# Novidades

[English](../whats-new.md) · **Português (Brasil)**

Depois de uma atualização, o site e o app nativo mostram uma vez o que
mudou ("Novidades"). O menu do perfil abre de novo.

## Acrescentar o que mudou

As versões ficam em `frontend/src/lib/whatsNew.json`, da mais nova para a
mais antiga. Os dois clientes leem esse arquivo: o app nativo o embute ao
ser compilado.

1. Acrescente uma versão no topo, com o próximo `id` e o dia em que ela sai,
   ou acrescente à do topo se ela ainda não saiu. Nunca mude uma versão que
   as pessoas já viram: elas não veriam a mudança.
2. Dê itens a ela: um `key`, um `kind` (`new` ou `fix`) e os clientes em que
   ele está (`on`: `web`, `desktop`).
3. Escreva os textos de cada item em `frontend/src/i18n/catalog/whatsNew.json`,
   como `whatsNew.<id>.<key>.title` e `.body`, nos nove idiomas. Diga o que a
   pessoa pode fazer agora, não como foi feito.

Testes dos dois lados falham se um item não tiver texto. Só entra o que as
pessoas percebem: nada de refatoração nem de trabalho do servidor.

## Quando aparece

- Cada cliente conhece as versões com que foi compilado, então uma versão
  aparece no site quando a página carrega a versão nova, e no app nativo
  depois que ele atualiza. Junte itens numa versão só, como nas versões do
  app.
- O que foi visto fica por conta em cada aparelho: no armazenamento do
  navegador (`dissonance-news-seen:<conta>`) ou no `config.json` do app
  nativo (`news_seen`). Visto quer dizer que a janela foi fechada.
- Quem ficou muito tempo fora vê no máximo as três últimas versões.
- Uma conta nova não vê nenhuma: o tour mostra o app como ele é.
- O app nativo espera enquanto há uma chamada em andamento.
