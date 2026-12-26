# Runners self-hosted do GitHub Actions

[English](../self-hosted-runner.md) · **Português (Brasil)**

**Um repositório público não precisa de runner próprio.** As máquinas padrão
do GitHub (Linux, Windows e macOS) são gratuitas ali, e todo workflow as usa,
digam o que disserem as variáveis abaixo. O que um repositório público
precisa está em [Num repositório público](#num-repositório-público).

O resto desta página é para um repositório **privado**, onde os minutos do
Actions são contados: 2.000 por mês no plano gratuito, com os minutos de
Windows contando ×2 e os de macOS ×10. Jobs num runner self-hosted não gastam
minutos, então ali os jobs rodam no PC do dono:

| Runner | Labels | Roda |
| --- | --- | --- |
| `dissonance-win` (Windows) | self-hosted, Windows, X64 | os builds de Windows do `desktop-release.yml` (nativo) e do `desktop-electron-release.yml` (Electron) |
| `dissonance-wsl` (Ubuntu no WSL, no mesmo PC) | self-hosted, Linux, X64, wsl | o CI (backend, web, cast receiver, workflows), o teste do assistente de instalação, o `e2e.yml`, os builds de Linux dos dois workflows de release, as páginas de release deles e o helper do ffmpeg |

Uma máquina Linux própria também serve ([Runner Linux](#runner-linux)), com
os mesmos labels: um job de Linux vai para o que estiver online.

Com o PC desligado, os jobs esperam na fila (por até um dia). Três variáveis
de repositório os mandam para as máquinas do GitHub, onde os minutos contam:

| Variável = `true` | Manda para as máquinas do GitHub |
| --- | --- |
| `HOSTED_CI` | o CI (backend, web, cast receiver, workflows), o teste do assistente de instalação e o `e2e.yml` |
| `HOSTED_LINUX` | os builds de Linux (nativo e Electron), as páginas de release e o helper do ffmpeg |
| `HOSTED_WINDOWS` | os builds de Windows (nativo e Electron); os minutos contam ×2 |

Defina uma com `gh variable set HOSTED_CI --body true`; `gh variable delete
HOSTED_CI` traz os jobs de volta.

O macOS sempre é compilado nas máquinas do GitHub (minutos ×10). Num
repositório privado, os builds de macOS do app nativo (os dois chips) só
entram numa tag de release com uma quarta variável, `RELEASE_MACOS` =
`true`; num público, entram sempre. À mão: "Run workflow" com **targets**
incluindo macOS, ou com **macos** no app Electron.

## Pull requests de forks

Um runner self-hosted é o PC do dono, e as pastas em que o job de um pull
request escreve são as que a release usa em seguida. Então
importa de quem é o código que roda ali:

- **Um branch do repositório privado** roda nos runners self-hosted. Só quem
  tem acesso de escrita consegue enviar um, e essa pessoa poderia mudar um
  workflow de qualquer jeito.
- **O pull request de um fork, e qualquer coisa num repositório público,**
  nunca roda: todo `runs-on` confere `github.event.repository.private`, e os
  workflows que rodam em pull requests conferem também
  `github.event.pull_request.head.repo.full_name`. O
  `.github/scripts/fork-runners.sh` recusa um workflow sem essas
  conferências (`ci-workflows.yml`).

Essas conferências não bastam contra quem quer fazer mal: um pull request
roda o arquivo de workflow *que ele mesmo traz*, então um fork pode escrever
`runs-on: self-hosted` por conta própria. Daí os dois primeiros passos
abaixo.

## Num repositório público

Configure nesta ordem. Se um repositório privado vai ficar público, pare os
runners dele antes da troca (`sudo systemctl stop 'actions.runner.*'` no
Linux e no WSL; `Stop-Service 'actions.runner.*'` no Windows) e remova-os
logo depois.

1. **Nenhum runner self-hosted registrado**, nem neste repositório nem na
   organização inteira ("Remover", abaixo). É a orientação do próprio GitHub
   para um repositório público, e aqui nada precisa de um.
2. **Exija aprovação para os jobs de todo pull request de fora.** Settings →
   Actions → General → "Approval for running fork pull request workflows
   from contributors" → **Require approval for all external contributors**.
   Ou:

   ```sh
   gh api -X PUT repos/Dissonance-Corp/dissonance/actions/permissions/fork-pr-contributor-approval \
     -f approval_policy=all_external_contributors
   ```

   O padrão do GitHub só pede aprovação no *primeiro* pull request de uma
   pessoa: depois de uma correção de digitação aceita, o seguinte rodaria
   sem ninguém olhar. (O GitHub não oferece essa configuração enquanto o
   repositório é privado.) Antes de apertar "Approve and run", leia o que o
   pull request muda em `.github/`.
3. **Configure os segredos de release**, abaixo, antes da primeira tag de
   release.

### Os segredos de release

Uma tag de release compila, assina e publica para todo app instalado. Num
repositório público, os jobs de build dela pertencem a um **environment** do
GitHub chamado `release`: eles esperam até um mantenedor aprovar, e só então
recebem os segredos dele. (No plano gratuito um repositório privado não pode
ter um, então ali os jobs usam os segredos do próprio repositório.)

1. Settings → Environments → **New environment** → `release`.
2. **Required reviewers**: os mantenedores. Uma aprovação basta. Com "Prevent
   self-review" ligado, quem iniciou a release não pode ser quem a aprova.
3. **Deployment branches and tags** → Selected branches and tags → adicione
   as regras de **tag** `native-v*` e `desktop-v*`.
4. **Environment secrets**: `DESKTOP_RELEASE_URL`, `DESKTOP_RELEASE_TOKEN` e
   `DISSONANCE_UPDATE_SIGNING_KEY`, e os de assinatura de código quando
   existirem ([desktop-code-signing.md](desktop-code-signing.md)). Ponha-os
   **só** ali: um segredo do repositório pode ser lido por qualquer workflow
   que alguém com acesso de escrita envie, sem aprovação.

Faça isso **antes da primeira tag**. O GitHub cria sozinho um environment que
não existe, sem revisores: com os segredos deixados no repositório, essa tag
publicaria sem perguntar a ninguém.

A página da release no GitHub é criada antes da aprovação. Se você recusar
uma release, apague a página vazia e a tag dela.

# Runner Windows

## O que a máquina precisa

O runner usa a conta com que ele roda, então instale isto para esse usuário:

| Ferramenta | Para | Instalar |
| --- | --- | --- |
| Rust (rustup) | build nativo | `winget install Rustlang.Rustup` |
| Visual Studio 2022 Build Tools, workload de C++ | build nativo (MSVC, linker) | `winget install Microsoft.VisualStudio.2022.BuildTools` e depois adicione "Desenvolvimento para desktop com C++" |
| Git for Windows | checkout, etapas em `bash` | `winget install Git.Git` |
| NSIS | instalador nativo | `winget install NSIS.NSIS` |
| Node.js 22 | build do Electron | `winget install OpenJS.NodeJS.LTS` (o workflow também configura o dele) |

O workflow instala o target de Rust de que precisa; nada mais é necessário.
O auxiliar de vídeo (o ffmpeg pequeno que vai junto com o app nativo) não é
compilado aqui: o release o baixa, já compilado, do release
`ffmpeg-helper-*` (`desktop-native/packaging/ffmpeg`).

## Instalar o runner

1. **Pegue os arquivos e um token.** No GitHub: repositório → **Settings** →
   **Actions** → **Runners** → **New self-hosted runner** → **Windows**, x64.
   A página mostra a versão atual do runner com o download, o checksum e um
   token de registro (válido por uma hora). O token também pode vir da
   CLI:

   ```powershell
   gh api -X POST repos/Dissonance-Corp/dissonance/actions/runners/registration-token --jq .token
   ```

2. **Descompacte** em qualquer lugar, ex.: `C:\actions-runner`, seguindo os
   comandos de "Download" da página. Onde os *builds* acontecem importa mais
   (passo 3).

3. **Configure como um serviço rodando com o seu próprio usuário**, num
   PowerShell aberto *como administrador*, dentro de `C:\actions-runner`:

   ```powershell
   $gh = "C:\Program Files\GitHub CLI\gh.exe"
   $token = & $gh api -X POST repos/Dissonance-Corp/dissonance/actions/runners/registration-token --jq .token
   .\config.cmd --url https://github.com/Dissonance-Corp/dissonance --token $token `
     --name dissonance-win --labels self-hosted,Windows,X64 --work C:\w `
     --runasservice --windowslogonaccount "$env:USERDOMAIN\$env:USERNAME"
   ```

   - `--work C:\w`: os builds acontecem nessa pasta. Mantenha curta assim: os
     headers do libwebrtc ficam muito fundo, e com uma pasta de trabalho mais
     longa (ex.: a `_work` padrão dentro de `C:\Users\<you>\actions-runner`)
     alguns dos caminhos passam de 260 caracteres, que o compilador do MSVC
     não consegue abrir (`fatal error C1083: Cannot open include file`), com
     caminhos longos habilitados ou não. Um runner instalado a guarda como
     `workFolder` no arquivo oculto `.runner`.
   - Ele pede a sua senha do Windows: o serviço precisa dela para rodar como
     você, e assim enxergar o seu rustup, MSVC, Git e NSIS. Com uma conta
     Microsoft, é a senha online da conta (um PIN não funciona). Sem
     `--runasservice`, ele só roda enquanto o `.\run.cmd` está aberto.

4. **Ponha o bash do Git primeiro no PATH do runner.** As etapas dos
   workflows rodam em `bash`, e como serviço o runner acha primeiro o
   `C:\Windows\System32\bash.exe`: esse é o WSL, e as etapas falham ("No such
   file or directory"). O runner lê variáveis extras de um arquivo `.env` na
   pasta dele (um arquivo `.path` é ignorado no Windows), então, na pasta do
   runner:

   ```powershell
   $machine = [Environment]::GetEnvironmentVariable("Path", "Machine")
   $user = [Environment]::GetEnvironmentVariable("Path", "User")
   $parts = @("C:\Program Files\Git\bin", "C:\Program Files\Git\usr\bin") + ($machine -split ';') + ($user -split ';') |
     Where-Object { $_ } | ForEach-Object { [Environment]::ExpandEnvironmentVariables($_) } | Select-Object -Unique
   [IO.File]::WriteAllText("$PWD\.env", "PATH=$($parts -join ';')`r`n")
   ```

   Depois reinicie o serviço (como administrador):
   `Restart-Service "actions.runner.*.dissonance-win"`.
   Refaça isso depois de instalar uma ferramenta de que os builds precisam,
   para a pasta dela estar no PATH.

5. Confira que **Settings → Actions → Runners** lista o `dissonance-win` como
   **Idle**.

## Dia a dia (Windows)

- O PC precisa estar ligado (e o serviço rodando) quando um release é
  compilado. Um job de Windows espera na fila até o runner aparecer, por até
  um dia.
- Se o PC não puder estar ligado: **Actions → Desktop release → Run
  workflow**, escolha a tag e marque **Build Windows on GitHub's machines**
  (conta ×2).
- Para incluir o macOS num release: **Run workflow** na tag com **targets**
  `macos` (os dois chips) ou `macos-arm64` (só Apple Silicon); o macOS conta
  ×10. Só esses são compilados, e o job de release acrescenta os arquivos
  deles.
- Os builds mantêm `desktop-native/target/` entre execuções, então os
  releases seguintes compilam em minutos. Apagar `C:\w` começa do zero.
- Antes de cada build o job de release limpa essa pasta: tira os binários
  do próprio projeto (cada versão deixa uma cópia nova; chegaram a 95 GB
  aqui) e mantém as dependências. Uma versão nova do Rust faz a pasta
  começar do zero.
- Os logs do runner ficam na pasta `_diag` dele (`Worker_*.log`, um por
  job): é onde olhar quando um job falha antes de o GitHub mostrar o log.
- Só o repositório privado usa o runner. Num público, qualquer pessoa que
  abrisse um pull request poderia rodar código nele: veja "Num repositório
  público", acima.

## Remover (Windows)

Em `C:\actions-runner` (como administrador):

```powershell
.\config.cmd remove --token <TOKEN>
```

O token é o do passo 1 (um novo, se expirou).

# Runner Linux

O build nativo de Linux roda num container Docker `ubuntu:22.04`, então é
ligado a uma glibc mais antiga e roda em distros mais antigas.
A máquina em si só precisa de Docker e Git, e qualquer distribuição serve.

## O que a máquina precisa (Arch)

```sh
sudo pacman -S --needed docker git github-cli
sudo systemctl enable --now docker
sudo usermod -aG docker "$USER"   # depois saia da sessão e entre de novo
```

O runner roda com o seu usuário, que precisa conseguir usar o Docker sem
`sudo` (o grupo `docker`).

## Instalar o runner

1. **Pegue os arquivos.** No GitHub: repositório → **Settings** → **Actions** →
   **Runners** → **New self-hosted runner** → **Linux**, x64. Siga os
   comandos de "Download" em `~/actions-runner` (confira o checksum).

2. **Configure**, em `~/actions-runner`:

   ```sh
   token=$(gh api -X POST repos/Dissonance-Corp/dissonance/actions/runners/registration-token --jq .token)
   ./config.sh --url https://github.com/Dissonance-Corp/dissonance --token "$token" \
     --name dissonance-linux --labels self-hosted,Linux,X64 --unattended
   ```

3. **Instale como serviço** (systemd) rodando como você, e inicie:

   ```sh
   sudo ./svc.sh install "$USER"
   sudo ./svc.sh start
   sudo ./svc.sh status
   ```

4. Confira que **Settings → Actions → Runners** lista o `dissonance-linux`
   como **Idle**.

## Dia a dia (Linux)

- A máquina precisa estar ligada (e o serviço rodando) para os builds de
  release de Linux. Um job espera na fila até o runner aparecer,
  por até um dia.
- Se ela não puder estar ligada: defina a variável de repositório
  `HOSTED_LINUX` como `true`
  (**Settings → Secrets and variables → Actions → Variables**, ou
  `gh variable set HOSTED_LINUX --body true`): o build de Linux vai para as
  máquinas do GitHub (os minutos voltam a contar).
  `gh variable delete HOSTED_LINUX` traz o build de volta.
- O build nativo de Linux guarda o Rust, o `cargo-deb` e o `target/` dele em
  `~/actions-runner/_work/dissonance/native-linux`, então os builds seguintes
  levam minutos. Os containers rodam como root, então os arquivos em `_work`
  são do root:
  `sudo rm -rf ~/actions-runner/_work/dissonance/native-linux` faz o build
  começar do zero. O job de release limpa esse `target/` antes de cada
  build, como no Windows (tinha chegado a 170 GB).
- Imagens antigas e containers parados se acumulam: `docker system prune` de
  vez em quando.
- Logs: `~/actions-runner/_diag/Worker_*.log`, e
  `journalctl -u 'actions.runner.*'` para o serviço.

## Remover (Linux)

Em `~/actions-runner`:

```sh
sudo ./svc.sh stop && sudo ./svc.sh uninstall
./config.sh remove --token "$(gh api -X POST repos/Dissonance-Corp/dissonance/actions/runners/remove-token --jq .token)"
```

# Runner Linux dentro do WSL

O mesmo runner Linux, numa distro Ubuntu 24.04 só dele (`dissonance-ci`) no
WSL2 do PC com Windows, para os jobs de Linux rodarem enquanto o Windows está
ligado. Precisa do WSL 2 com systemd.

## O que a distro precisa

Na distro, como root (`wsl -d dissonance-ci -u root`):

```sh
cat /etc/wsl.conf          # precisa ter [boot] systemd=true; se não tiver, adicione e rode `wsl --shutdown` no Windows
apt-get update && apt-get install -y docker.io docker-compose-v2 docker-buildx git
systemctl enable --now docker
useradd -m -G docker -s /bin/bash runner
```

O runner roda como `runner`, não como root (o runner se recusa a rodar como
root).

## Instalar o runner

1. **Pegue os arquivos** como o usuário `runner` (`wsl -d dissonance-ci -u runner`),
   em `~/actions-runner`, seguindo os comandos de "Download" de **New
   self-hosted runner** → **Linux**, x64 (confira o checksum).

2. **Configure.** O token pode vir do `gh` no Windows. Passe os comandos por
   um arquivo de script (`wsl ... --exec bash script.sh`): com
   `wsl -- <command>`, o shell da distro expande as `$variables` mais uma
   vez antes de o seu comando rodar.

   ```sh
   ./config.sh --url https://github.com/Dissonance-Corp/dissonance --token <TOKEN> \
     --name dissonance-wsl --labels self-hosted,Linux,X64,wsl --unattended
   ```

3. **Instale como serviço**, como root, em `/home/runner/actions-runner`:

   ```sh
   ./svc.sh install runner
   ./svc.sh start
   ```

4. **Mantenha a distro rodando.** O WSL para uma distro alguns segundos
   depois que o último processo do Windows ligado a ela termina, e o runner
   junto. Um script mantém um processo ligado e o inicia de novo sempre que
   ele sai. Salve como `%USERPROFILE%\actions-runner\wsl-keepalive.cmd`:

   ```bat
   @echo off
   :loop
   "%SystemRoot%\System32\wsl.exe" -d dissonance-ci --exec /bin/sleep infinity
   echo %date% %time% wsl exited with %errorlevel%>>"%~dp0wsl-keepalive.log"
   ping -n 31 127.0.0.1 >nul
   goto loop
   ```

   e inicie com uma tarefa no logon (PowerShell normal, sem administrador):

   ```powershell
   $action = New-ScheduledTaskAction -Execute "$env:WINDIR\System32\conhost.exe" -Argument "--headless $env:WINDIR\System32\cmd.exe /c `"$env:USERPROFILE\actions-runner\wsl-keepalive.cmd`""
   $trigger = New-ScheduledTaskTrigger -AtLogOn -User "$env:USERDOMAIN\$env:USERNAME"; $trigger.Delay = "PT30S"
   $settings = New-ScheduledTaskSettingsSet -AllowStartIfOnBatteries -DontStopIfGoingOnBatteries -ExecutionTimeLimit ([TimeSpan]::Zero)
   Register-ScheduledTask -TaskName "Dissonance WSL runner" -Action $action -Trigger $trigger -Settings $settings
   Start-ScheduledTask -TaskName "Dissonance WSL runner"
   ```

   - O laço é necessário: iniciado direto pela tarefa, o `wsl.exe` saía
     logo depois do logon (com código 0, então o "reiniciar em caso de falha"
     da tarefa não ajudava), e o `wsl --shutdown` também o encerra. Cada saída fica registrada em `wsl-keepalive.log`, ao lado do script.
   - `conhost --headless` evita que uma janela de console abra.

5. Confira que **Settings → Actions → Runners** lista o `dissonance-wsl` como
   **Idle**.

## Dia a dia (WSL)

- O runner fica online a partir do logon, não do boot (diferente do
  `dissonance-win`, um serviço que inicia com o Windows).
- Durante um release, os builds de Windows e de Linux rodam ao mesmo tempo
  no mesmo PC. O WSL recebe metade da RAM e todas as threads da CPU por
  padrão; o `%USERPROFILE%\.wslconfig` (`[wsl2]` `memory=`, `processors=`)
  limita isso.
- Imagens do Docker e pastas de build fazem o disco virtual do WSL crescer:
  `docker system prune` na distro de vez em quando. O disco não encolhe
  sozinho: o que é apagado lá dentro continua ocupando o C: até o disco ser
  compactado. Sem nenhum job rodando (PowerShell normal, sem administrador):

  ```powershell
  Stop-ScheduledTask -TaskName "Dissonance WSL runner"
  wsl --terminate dissonance-ci
  wsl --manage dissonance-ci --compact
  Start-ScheduledTask -TaskName "Dissonance WSL runner"
  ```

  O `--compact` vem nas versões recentes do WSL (a 3.0 tem; o `wsl --help`
  mostra). Em 2026-11-18 ele levou o disco de 177 GB para 25 GB, depois de a
  pasta de build ser limpa.
- O resto é como em [Dia a dia (Linux)](#dia-a-dia-linux): caches de build
  em `~/actions-runner/_work`, logs em `_diag` e
  `journalctl -u 'actions.runner.*'`.

## Remover (WSL)

No Windows, `Unregister-ScheduledTask "Dissonance WSL runner"` e apague o
`wsl-keepalive.cmd` (e o log dele). Na
distro, como root em `/home/runner/actions-runner`:

```sh
./svc.sh stop && ./svc.sh uninstall
runuser -u runner -- ./config.sh remove --token <TOKEN>
```

O token vem de
`gh api -X POST repos/Dissonance-Corp/dissonance/actions/runners/remove-token --jq .token`.
