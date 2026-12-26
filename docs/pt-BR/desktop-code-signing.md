# Assinatura de código do app desktop

[English](../desktop-code-signing.md) · **Português (Brasil)**

> Esta página também cobria o cliente Electron. Ele foi aposentado: a 0.4.2
> foi a última versão, as cópias instaladas continuam funcionando mas não
> recebem atualizações, e o app nativo o substitui. O que segue é só sobre o
> app nativo.

Este guia explica como o build de Windows do app nativo passa a sair **assinado**. Hoje ele sai sem assinatura, de propósito: ninguém tem certificado ainda.

**Efeito de não assinar**
- **Windows:** o SmartScreen mostra "Windows protegeu o computador" na primeira instalação. As atualizações continuam funcionando: quem as confere é a assinatura da atualização, mais abaixo, não esta.
- **macOS:** o app sai com assinatura ad hoc e sem notarização (`desktop-native/packaging/package.sh`): na primeira vez, libere em Ajustes do Sistema → Privacidade e Segurança → Abrir Mesmo Assim. O workflow de release não tem passo de Developer ID nem de notarização.
- **Linux:** não precisa de assinatura.

Nada no código precisa mudar quando as credenciais chegarem. O workflow [`desktop-release.yml`](../../.github/workflows/desktop-release.yml) assina sozinho o exe e o instalador NSIS assim que os *secrets* existirem. Sem eles, avisa no log e gera os dois sem assinatura.

> Sobre este guia: os passos no portal da Microsoft **não foram conferidos** (dependem de conta paga e as telas mudam). Siga a documentação oficial se algo divergir.

## Como o workflow decide

Ele assina quando o secret `AZURE_SIGNING_ENDPOINT` existe, e então usa os outros cinco abaixo: defina os seis juntos. Um passo de assinatura que falha derruba o build, então um instalador sem assinatura não é publicado por engano. Os secrets ficam em *Settings → Secrets and variables → Actions* do repositório; num repositório público, no environment `release` ([self-hosted-runner.md](self-hosted-runner.md), "Os segredos de release").

## Windows: Azure Trusted Signing

Escolhido por não precisar de token USB (certificados EV novos exigem hardware) e funcionar bem em CI. Custa uma assinatura mensal do Azure e exige que a Microsoft valide a identidade do publicador (pessoa ou empresa); a disponibilidade para o seu país/tipo de conta **não foi conferida**.

### O que criar no Azure
1. Uma conta **Trusted Signing** (*Artifact Signing*, o nome pode variar no portal) numa região. Anote o **nome da conta** e a **região**.
2. Passar pela **validação de identidade** e criar um **Certificate Profile** (perfil de certificado do tipo *Public Trust*). Anote o **nome do perfil**.
3. Um **registro de aplicativo** (service principal) no Microsoft Entra ID, com um *client secret*. Dê a ele o papel **Trusted Signing Certificate Profile Signer** na conta. Anote *Tenant ID*, *Client ID* e o valor do *client secret*.

### Secrets do GitHub (todos obrigatórios juntos)

| Secret | Valor |
|---|---|
| `AZURE_TENANT_ID` | ID do diretório (tenant) do Entra ID |
| `AZURE_CLIENT_ID` | ID do aplicativo (client) |
| `AZURE_CLIENT_SECRET` | segredo do aplicativo |
| `AZURE_SIGNING_ENDPOINT` | endereço da região da conta, ex.: `https://weu.codesigning.azure.net` (precisa ser o da região onde a conta foi criada) |
| `AZURE_SIGNING_ACCOUNT` | nome da conta de assinatura |
| `AZURE_SIGNING_PROFILE` | nome do perfil de certificado |

## A assinatura da atualização (app nativo)

Esta não é opcional, e não é a assinatura do sistema operacional de cima: é como um app
nativo instalado sabe que uma versão nova é do projeto.

**Por quê.** O app pergunta ao servidor com que fala se há versão nova, baixa o que o
servidor indicar e, no Windows, instala sem perguntar. Esse servidor não é quem faz os
builds: pode ser qualquer instância, e a que os publica tem só um token
(`DESKTOP_RELEASE_TOKEN`). Antes, quem controlasse o servidor, ou tivesse esse token,
escolhia o que todo app instalado ia rodar. Agora cada build é assinado onde é feito, com
uma chave que os servidores nunca veem.

**Como.**

- O job de release assina cada arquivo que publica (`sign-update`, em
  `desktop-native/crates/dissonance-release-sig`) com a chave do segredo
  **`DISSONANCE_UPDATE_SIGNING_KEY`**, e manda a assinatura junto do arquivo. O servidor a
  guarda e a entrega ao app.
- O app é compilado com a metade pública dessa chave dentro dele
  ([`desktop-native/update-signing-keys.pub`](../../desktop-native/update-signing-keys.pub)).
  Ele só aceita uma versão nova quando a assinatura é de uma chave que ele carrega, sobre
  exatamente isto: a versão, a plataforma e o tipo que ele pediu, o nome do arquivo, o
  tamanho e o SHA-256. O que ele baixa precisa então ter esse tamanho e esse hash, esteja o
  arquivo onde o servidor disser.
- Qualquer outra coisa não é aceita: sem assinatura, assinatura de outra coisa, arquivo de
  outra plataforma, build de teste oferecido a um estável, nome de arquivo que não é um
  nome simples. O app diz isso em Configurações → Sobre e fica na versão que tem.

O que é assinado (Ed25519) são estas linhas unidas por `\n`, sem quebra de linha no fim; a
assinatura viaja em base64:

```
dissonance-desktop-update-v1
native
<versão>
<plataforma>
<tipo>
<nome do arquivo>
<tamanho em bytes>
<sha256, hex minúsculo>
```

**Como configurar (uma vez).**

1. Crie uma chave, num arquivo fora do repositório:
   `cargo run -p dissonance-release-sig --bin sign-update -- keygen <arquivo>` (a partir de
   `desktop-native/`). Ele imprime a metade pública.
2. Acrescente essa linha ao `desktop-native/update-signing-keys.pub`, num pull request.
3. Guarde o conteúdo do arquivo como o segredo `DISSONANCE_UPDATE_SIGNING_KEY` do
   repositório (num público, do environment `release` dele), mantenha uma cópia num lugar seguro e fora da rede, e apague o arquivo.

Sem o segredo, uma tag não publica nada no servidor (o job falha e diz por quê): uma
versão sem assinatura ficaria lá sem chegar a ninguém. Com um segredo cuja metade pública
não está no arquivo, a mesma coisa.

**A primeira versão assinada** chega aos apps já instalados como antes: eles ainda não
conferem. Dessa versão em diante, toda atualização é conferida.

**Perder a chave, ou trocá-la.** Os apps confiam nas chaves com que foram compilados,
então uma chave nova só chega a eles por uma atualização assinada com uma antiga:
acrescente a linha nova ao arquivo, lance uma versão ainda assinando com a chave antiga,
depois troque o segredo, e tire a linha antiga algumas versões depois. Se a chave se
perder, nenhuma atualização pode ser assinada para os apps que estão por aí: eles ficam na
versão que têm até as pessoas instalarem uma nova à mão. Se ela vazar, quem a tiver, mais
um servidor com que os apps falam, decide o que eles instalam; troque na hora, do mesmo
jeito.

**Outras instâncias e outros builds.** Uma instância pode distribuir os builds do projeto:
a assinatura vai junto. Quem compila o app a partir de código alterado precisa usar a
própria chave (o arquivo dele, o segredo dele): a chave do projeto só assina o que o job
de release do projeto compilou.

## Como testar depois de configurar

1. Pelo GitHub: *Actions → Desktop release → Run workflow* (execução manual não publica nada, só gera os builds como artefatos).
2. Veja no log que os dois passos "Sign …" rodaram e que o aviso "Unsigned Windows build" **não** aparece.
3. Baixe o instalador, clique com o botão direito → *Propriedades → Assinaturas Digitais*. Deve listar o publicador.

## O que ainda não foi validado

- Nenhuma assinatura real foi feita (não há credenciais): os dois passos de assinatura nunca rodaram.
- A validação final precisa de uma execução do workflow com os secrets reais.
