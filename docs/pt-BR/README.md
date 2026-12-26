# Documentação do Dissonance

[English](../README.md) · **Português (Brasil)**

| Documento | O que cobre |
| --- | --- |
| [windows-quickstart.md](windows-quickstart.md) | Rodar o Dissonance num PC com Windows, passo a passo |
| [deployment.md](deployment.md) | Deploy em produção |
| [security.md](security.md) | O que protege o servidor e os usuários, e onde isso está no código |
| [e2ee.md](e2ee.md) | Mensagens e chamadas com criptografia de ponta a ponta: o desenho (construído no servidor, na web e no app nativo) |
| [federation.md](federation.md) | Federação entre instâncias: o desenho (construída, experimental, desligada por padrão) |
| [setup-wizard.md](setup-wizard.md) | O assistente de instalação (`./dissonance setup`): o desenho dele; construído: `setup`, `status`, `update`, `logs`, `backup`, `restore`, conferências de fora |
| [server-releases.md](server-releases.md) | Versões do servidor: o que cada uma muda para quem roda uma instância, e como fazer uma |
| [hosting-plans.md](hosting-plans.md) | Cobrar pela hospedagem de servidores numa instância: o desenho (construído, desligado por padrão) |
| [federation-protocol.md](federation-protocol.md) | Federação entre instâncias: o protocolo, como especificação com os casos |
| [voice-video.md](voice-video.md) | Arquitetura de voz e vídeo |
| [livekit-setup.md](livekit-setup.md) | Configuração do LiveKit |
| [cast.md](cast.md) | Cast da tela compartilhada para uma TV |
| [email.md](email.md) | E-mails transacionais (Resend) |
| [google-oauth-setup.md](google-oauth-setup.md) | Configuração do Google Cloud Console para o login com Google |
| [analytics.md](analytics.md) | Números de uso no painel de administração |
| [mobile.md](mobile.md) | Build dos apps Android e iPhone |
| [testing.md](testing.md) | Teste dos builds desktop; modo de captura de tela para quem mantém |
| [whats-new.md](whats-new.md) | "Novidades": a janela depois de uma atualização, e como acrescentar a ela |
| [desktop-code-signing.md](desktop-code-signing.md) | Assinatura de código dos instaladores desktop |
| [self-hosted-runner.md](self-hosted-runner.md) | Onde o CI e os builds rodam: as máquinas do GitHub, ou runners próprios num repositório privado |

## Idiomas

- **O inglês é a referência.** Fica em `docs/<nome>.md`, então todo link para
  um documento no código, no README ou num workflow cai na página em inglês.
- **As traduções** ficam em `docs/<idioma>/<nome>.md`, com o mesmo nome de
  arquivo da página em inglês. Hoje existe uma: `docs/pt-BR/`.
- A linha 3 de toda página é a troca de idioma, logo abaixo do título:
  - Página em inglês: `**English** · [Português (Brasil)](pt-BR/<nome>.md)`
  - Página traduzida: `[English](../<nome>.md) · **Português (Brasil)**`
- Links relativos para o resto do repositório precisam de um `../` a mais
  numa página traduzida (`../backend/…` vira `../../backend/…`). Links entre
  documentos ficam iguais, desde que a outra página exista naquele idioma.

### Mudar uma página

Mude a página em inglês e, no mesmo pull request, as traduções que você
souber escrever. Se não souber, avise no pull request e deixe a tradução como
está: uma página um pouco atrasada é melhor que uma mudança parada esperando
tradutor. Quando as duas discordam, vale a página em inglês.

### Adicionar um idioma

Use os mesmos códigos do app (`frontend/src/i18n/catalog`): `pt-BR`, `es`,
`de`, `zh-CN`, `ru`, `ja`, `ko`, `hi`.

1. Crie `docs/<código>/` e traduza as páginas que quiser. Um idioma não
   precisa ter todas; a página que falta simplesmente não recebe link.
2. Mantenha comandos, caminhos, nomes de variáveis e blocos de código como
   estão. Traduza os comentários dentro dos blocos de código.
3. Inclua o idioma na troca da linha 3 das páginas que você traduziu, na
   página em inglês e nas outras traduções.
