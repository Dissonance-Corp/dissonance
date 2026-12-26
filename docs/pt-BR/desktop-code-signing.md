# Assinatura de código do app desktop (Electron)

[English](../desktop-code-signing.md) · **Português (Brasil)**

> Os mesmos secrets do Azure Trusted Signing assinam também o cliente
> nativo (`.github/workflows/desktop-release.yml`: o exe e o instalador
> NSIS). Sem eles, o build nativo do Windows sai sem assinatura.

Este guia explica como o instalador do `desktop/` passa a sair **assinado**. Hoje ele sai sem assinatura, de propósito: ninguém tem certificado ainda.

**Efeito de não assinar**
- **Windows:** o SmartScreen mostra "Windows protegeu o computador" na primeira instalação. O auto-update continua funcionando.
- **macOS:** o Gatekeeper bloqueia o app (é preciso clicar com o botão direito → Abrir), e **o auto-update não funciona**.
- **Linux:** não precisa de assinatura.

Nada no código precisa mudar quando as credenciais chegarem. O workflow [`desktop-electron-release.yml`](../../.github/workflows/desktop-electron-release.yml) assina sozinho assim que os *secrets* existirem. Sem eles, avisa no log e gera o instalador sem assinatura.

> Sobre este guia: os nomes dos secrets e das opções abaixo foram conferidos no `electron-builder` 26.18.0 que o projeto usa. Os passos nos portais da Microsoft e da Apple **não foram conferidos** (dependem de contas pagas e as telas mudam). Siga a documentação oficial deles se algo divergir.

## Como o workflow decide

| Plataforma | Assina quando | Se faltar algo |
|---|---|---|
| Windows | **todos** os 7 secrets do Azure existem | aviso no log, instalador sem assinatura |
| macOS | `CSC_LINK` existe | aviso no log, app sem assinatura |
| macOS (notarizar) | `CSC_LINK` **e** `APPLE_ID`, `APPLE_APP_SPECIFIC_PASSWORD`, `APPLE_TEAM_ID` | assinado, mas sem notarização (aviso no log) |

Quando as credenciais existem, a assinatura vira **obrigatória** (`forceCodeSigning`): se falhar, o build falha em vez de publicar um instalador sem assinatura por engano. Os secrets ficam em *Settings → Secrets and variables → Actions* do repositório; num repositório público, no environment `release` ([self-hosted-runner.md](self-hosted-runner.md), "Os segredos de release").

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
| `AZURE_SIGNING_PUBLISHER` | nome do publicador **exatamente como está no certificado**, ex.: `CN=Minha Empresa Ltda, O=Minha Empresa Ltda, L=Sao Paulo, C=BR` |

`AZURE_TENANT_ID`, `AZURE_CLIENT_ID` e `AZURE_CLIENT_SECRET` são lidos direto pelo módulo de assinatura da Microsoft. Os quatro `AZURE_SIGNING_*` são passados ao `electron-builder` pelo workflow, porque ele rejeita o bloco `azureSignOptions` se faltar qualquer um dos campos `endpoint`, `codeSigningAccountName`, `certificateProfileName` e `publisherName`.

### Atenção com o `publisherName`
O app instalado confere a assinatura de cada atualização contra esse nome. Se ele não bater **exatamente** com o certificado, **a atualização é recusada** em todos os computadores. Depois da primeira versão assinada, não troque o nome do publicador sem planejar a migração. Instalar uma versão assinada por cima de uma sem assinatura é permitido: o app antigo não verifica nada, porque não gravou nenhum publicador.

## macOS: Developer ID e notarização

Exige uma conta **Apple Developer** paga.

### O que obter
1. No portal de desenvolvedor da Apple, crie um certificado **Developer ID Application**.
2. Exporte-o como `.p12` (Acesso às Chaves → exportar), com uma senha.
3. Converta para base64: no macOS, `base64 -i certificado.p12 | pbcopy`.
4. Gere uma **senha específica de app** em appleid.apple.com (*Início de sessão e segurança → Senhas específicas de app*).
5. Anote o **Team ID** (10 caracteres, na conta de desenvolvedor).

### Secrets do GitHub

| Secret | Valor |
|---|---|
| `CSC_LINK` | o `.p12` em base64 |
| `CSC_KEY_PASSWORD` | senha do `.p12` |
| `APPLE_ID` | e-mail da conta Apple |
| `APPLE_APP_SPECIFIC_PASSWORD` | a senha específica de app (não a senha da conta) |
| `APPLE_TEAM_ID` | Team ID |

Sem `APPLE_ID`, `APPLE_APP_SPECIFIC_PASSWORD` e `APPLE_TEAM_ID` o app sai assinado mas **não notarizado**, e o Gatekeeper ainda o bloqueia. O `electron-builder` aceita também a chave de API da App Store Connect (`APPLE_API_KEY`, `APPLE_API_KEY_ID`, `APPLE_API_ISSUER`) em vez de e-mail e senha, e a documentação dele recomenda essa opção; o workflow atual **não** repassa essas três variáveis (seria preciso acrescentar ao passo "macOS signing").

O app já está pronto para o *hardened runtime*: [`build/entitlements.mac.plist`](../../desktop/build/entitlements.mac.plist) libera o JIT que o Electron precisa, o microfone e a câmera.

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

O app Electron (`desktop/`) não está coberto por isto: ele atualiza pelo
`electron-updater`, que confere a assinatura do sistema operacional de cima quando existe.

## Como testar depois de configurar

1. Pelo GitHub: *Actions → Desktop (Electron) release → Run workflow* (execução manual não publica nada, só gera os instaladores como artefatos).
2. Veja no log do passo "Build installers" que **não** aparece o aviso "SEM assinatura".
3. Windows: baixe o `.exe`, clique com o botão direito → *Propriedades → Assinaturas Digitais*. Deve listar o publicador.
4. macOS: `codesign --verify --deep --strict --verbose=2 Dissonance.app` e `spctl --assess --type execute --verbose Dissonance.app` (deve dizer *accepted* e *Notarized Developer ID*).
5. Só depois publique uma tag `desktop-v…` e teste a atualização de uma versão para a seguinte.

## O que ainda não foi validado

- Nenhuma assinatura real foi feita (não há credenciais). O que foi verificado: o formato da configuração passa na validação do `electron-builder`; o passo do workflow monta os argumentos certos nos seis cenários (sem secrets, Azure completo, Azure incompleto, macOS com e sem `CSC_LINK`, Linux); `forceCodeSigning` faz o build falhar quando não há certificado.
- O módulo `TrustedSigning` do PowerShell é instalado pelo próprio `electron-builder` no runner do GitHub; não foi executado.
- A validação final precisa de uma execução do workflow com os secrets reais.
