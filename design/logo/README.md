# Logo do Dissonance ("Glitch")

O D com a fatia do meio deslocada, em branco e lavanda sobre o degradê roxo da marca
(`#9184FF` → `#5B4BE3`). Escolhido entre seis direções em 2026-11-13.

| Arquivo | Para quê |
| --- | --- |
| `dissonance-icon.svg` | Ícone do app: quadrado arredondado. Favicon, apps desktop, PWA (`any`), e no meio das telas de abertura (splash) do Android e do iPhone, sobre `#1B1C20` |
| `dissonance-icon-fullbleed.svg` | Sem cantos, marca dentro da zona segura de 80 %: PWA `maskable`, ícone da tela inicial do iPhone (do site e do app, sem transparência: a App Store recusa ícone com canal alfa), Android antigo |
| `android-foreground.svg` | Só a marca, fundo transparente: camada da frente do ícone adaptável do Android |
| `dissonance-mark.svg` | Só a marca, para fundos escuros |

Todos os PNG, o `.ico`, os ícones do Android e do iPhone e as telas de abertura dos dois saem
destes SVG: `node design/logo/render.mjs` (precisa do Google Chrome instalado e do Playwright do
`frontend/`). Ele reescreve todos os arquivos; com outra versão do Chrome, os que não mudaram de
desenho podem mudar só nos bytes: faça commit só dos que você quis mudar.
