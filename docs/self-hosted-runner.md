# Self-hosted GitHub Actions runners

**English** · [Português (Brasil)](pt-BR/self-hosted-runner.md)

**A public repository needs no runner of its own.** GitHub's standard
machines (Linux, Windows and macOS) are free there, and every workflow uses
them, whatever the variables below say. What a public repository does need
is in [In a public repository](#in-a-public-repository).

The rest of this page is for a **private** repository, where Actions minutes
are counted: 2,000 a month on the free plan, with Windows minutes counted ×2
and macOS ×10. Jobs on a self-hosted runner cost no minutes, so there the
jobs run on the owner's PC:

| Runner | Labels | Runs |
| --- | --- | --- |
| `dissonance-win` (Windows) | self-hosted, Windows, X64 | the Windows builds of `desktop-release.yml` (native) and `desktop-electron-release.yml` (Electron) |
| `dissonance-wsl` (Ubuntu in WSL, on the same PC) | self-hosted, Linux, X64, wsl | CI (backend, web, cast receiver, workflows), the setup wizard's test, `e2e.yml`, the Linux builds of both release workflows, their release pages and the ffmpeg helper |

A Linux machine of its own works too ([Linux runner](#linux-runner)), with
the same labels: a Linux job goes to whichever is online.

While the PC is off, jobs wait in the queue (up to a day). Three repository
variables send them to GitHub's machines instead, where minutes count:

| Variable = `true` | Sends to GitHub's machines |
| --- | --- |
| `HOSTED_CI` | CI (backend, web, cast receiver, workflows), the setup wizard's test and `e2e.yml` |
| `HOSTED_LINUX` | the Linux builds (native and Electron), the release pages and the ffmpeg helper |
| `HOSTED_WINDOWS` | the Windows builds (native and Electron); minutes count ×2 |

Set one with `gh variable set HOSTED_CI --body true`; `gh variable delete
HOSTED_CI` brings the jobs back.

macOS always builds on GitHub's machines (minutes ×10). In a private
repository the native app's macOS builds (both chips) join a release tag
only with a fourth variable, `RELEASE_MACOS` = `true`; in a public one they
always do. By hand: "Run workflow" with **targets** set to include macOS, or
with **macos** for the Electron app.

## Pull requests from forks

A self-hosted runner is the owner's PC, and the folders a pull request's job
writes in are the ones the release uses next. So whose code
runs there matters:

- **A branch of the private repository** runs on the self-hosted runners.
  Only people with write access can push one, and they could change a
  workflow anyway.
- **A fork's pull request, and anything in a public repository,** never
  does: every `runs-on` checks `github.event.repository.private`, and the
  workflows that run on pull requests also check
  `github.event.pull_request.head.repo.full_name`.
  `.github/scripts/fork-runners.sh` refuses a workflow without those checks
  (`ci-workflows.yml`).

Those checks are not enough against someone who means harm: a pull request
runs the workflow file *it brings*, so a fork can write `runs-on:
self-hosted` itself. Hence the first two steps below.

## In a public repository

Set this up in this order. If a private repository is being made public,
stop its runners before the switch (`sudo systemctl stop 'actions.runner.*'`
on Linux and in WSL; `Stop-Service 'actions.runner.*'` on Windows) and
remove them right after.

1. **No self-hosted runner registered**, for this repository or for the whole
   organization ("Remove it", below). That is GitHub's own advice for a
   public repository, and here nothing needs one.
2. **Require approval for every outside pull request's jobs.** Settings →
   Actions → General → "Approval for running fork pull request workflows
   from contributors" → **Require approval for all external contributors**.
   Or:

   ```sh
   gh api -X PUT repos/Dissonance-Corp/dissonance/actions/permissions/fork-pr-contributor-approval \
     -f approval_policy=all_external_contributors
   ```

   GitHub's default only asks for a person's *first* pull request: after one
   merged typo fix, their next one would run with nobody looking. (GitHub
   does not offer this setting while the repository is private.) Before
   pressing "Approve and run", read what the pull request changes under
   `.github/`.
3. **Set up the release secrets**, below, before the first release tag.

### The release secrets

A release tag builds, signs and publishes to every installed app. In a
public repository its build jobs belong to a GitHub **environment** named
`release`: they wait until a maintainer approves them, and only then
receive its secrets. (On the free plan a private repository can't have one,
so there the jobs use the repository's own secrets.)

1. Settings → Environments → **New environment** → `release`.
2. **Required reviewers**: the maintainers. One approval is enough. With
   "Prevent self-review" on, whoever started the release can't be the one
   who approves it.
3. **Deployment branches and tags** → Selected branches and tags → add the
   **tag** rules `native-v*` and `desktop-v*`.
4. **Environment secrets**: `DESKTOP_RELEASE_URL`, `DESKTOP_RELEASE_TOKEN`
   and `DISSONANCE_UPDATE_SIGNING_KEY`, and the code-signing ones when they
   exist ([desktop-code-signing.md](desktop-code-signing.md)). Put them
   **only** there: a secret of the repository can be read by any workflow
   somebody with write access pushes, with no approval.

Do this **before the first tag**. GitHub creates a missing environment by
itself, with no reviewers: with the secrets left in the repository, that tag
would publish without asking anyone.

The GitHub release page is created before the approval. If you reject a
release, delete its empty page and its tag.

# Windows runner

## What the machine needs

The runner uses the account it runs as, so install these for that user:

| Tool | For | Install |
| --- | --- | --- |
| Rust (rustup) | native build | `winget install Rustlang.Rustup` |
| Visual Studio 2022 Build Tools, C++ workload | native build (MSVC, linker) | `winget install Microsoft.VisualStudio.2022.BuildTools` then add "Desktop development with C++" |
| Git for Windows | checkout, `bash` steps | `winget install Git.Git` |
| NSIS | native installer | `winget install NSIS.NSIS` |
| Node.js 22 | Electron build | `winget install OpenJS.NodeJS.LTS` (the workflow also sets up its own) |

The workflow installs the Rust target it needs; nothing else is required.
The video helper (the small ffmpeg that ships with the native app) is not
built here: the release downloads it, already built, from the
`ffmpeg-helper-*` release (`desktop-native/packaging/ffmpeg`).

## Install the runner

1. **Get the files and a token.** On GitHub: repository → **Settings** →
   **Actions** → **Runners** → **New self-hosted runner** → **Windows**, x64.
   The page shows the current runner version with its download, checksum and
   a registration token (valid for one hour). The token can also come from
   the CLI:

   ```powershell
   gh api -X POST repos/Dissonance-Corp/dissonance/actions/runners/registration-token --jq .token
   ```

2. **Unpack it** anywhere, e.g. `C:\actions-runner`, following the page's
   "Download" commands. Where the *builds* happen matters more (step 3).

3. **Configure it as a service running as your own user**, in a PowerShell
   started *as administrator*, inside `C:\actions-runner`:

   ```powershell
   $gh = "C:\Program Files\GitHub CLI\gh.exe"
   $token = & $gh api -X POST repos/Dissonance-Corp/dissonance/actions/runners/registration-token --jq .token
   .\config.cmd --url https://github.com/Dissonance-Corp/dissonance --token $token `
     --name dissonance-win --labels self-hosted,Windows,X64 --work C:\w `
     --runasservice --windowslogonaccount "$env:USERDOMAIN\$env:USERNAME"
   ```

   - `--work C:\w`: builds happen in that folder. Keep it this short: the
     libwebrtc headers sit very deep, and with a longer work folder (e.g. the
     default `_work` inside `C:\Users\<you>\actions-runner`) some of their
     paths pass 260 characters, which MSVC's compiler can't open
     (`fatal error C1083: Cannot open include file`), long paths enabled or
     not. An installed runner keeps it as `workFolder` in its hidden
     `.runner` file.
   - It asks for your Windows password: the service needs it to run as you,
     so it sees your rustup, MSVC, Git and NSIS. With a Microsoft account,
     that's the account's online password (a PIN doesn't work). Without
     `--runasservice` it runs only while `.\run.cmd` is open.

4. **Put Git's bash first on the runner's PATH.** The workflows' steps run
   in `bash`, and as a service the runner finds `C:\Windows\System32\bash.exe`
   first: that's WSL, and the steps fail ("No such file or directory").
   The runner reads extra variables from a `.env` file in its folder (a
   `.path` file is ignored on Windows), so in the runner folder:

   ```powershell
   $machine = [Environment]::GetEnvironmentVariable("Path", "Machine")
   $user = [Environment]::GetEnvironmentVariable("Path", "User")
   $parts = @("C:\Program Files\Git\bin", "C:\Program Files\Git\usr\bin") + ($machine -split ';') + ($user -split ';') |
     Where-Object { $_ } | ForEach-Object { [Environment]::ExpandEnvironmentVariables($_) } | Select-Object -Unique
   [IO.File]::WriteAllText("$PWD\.env", "PATH=$($parts -join ';')`r`n")
   ```

   Then restart the service (as administrator):
   `Restart-Service "actions.runner.*.dissonance-win"`.
   Redo this after installing a tool the builds need, so its folder is on
   the PATH.

5. Check that **Settings → Actions → Runners** lists `dissonance-win` as
   **Idle**.

## Day to day (Windows)

- The PC must be on (and the service running) when a release builds. A
  Windows job waits in the queue until the runner shows up, up to a day.
- If the PC can't be on: **Actions → Desktop release → Run workflow**, pick
  the tag and check **Build Windows on GitHub's machines** (counts ×2).
- To add macOS to a release: **Run workflow** on the tag with **targets**
  `macos` (both chips) or `macos-arm64` (Apple Silicon only); macOS counts
  ×10. Only those build, and the release job adds their files.
- Builds keep `desktop-native/target/` between runs, so later releases
  build in minutes. Deleting `C:\w` starts over.
- Before each build the release job trims that folder: it drops this
  project's own binaries (each version leaves a new copy; they once
  reached 95 GB here) and keeps the dependencies. A new Rust version
  starts the folder over.
- The runner's logs are in its `_diag` folder (`Worker_*.log`, one per
  job): the place to look when a job fails before GitHub shows its log.
- Only the private repository uses the runner. On a public one, anyone
  opening a pull request could run code on it: see "In a public repository",
  above.

## Remove it (Windows)

In `C:\actions-runner` (as administrator):

```powershell
.\config.cmd remove --token <TOKEN>
```

The token is the one from step 1 (a new one if it expired).

# Linux runner

The native Linux build runs in an `ubuntu:22.04` Docker container, so it
links against an older glibc and runs on older distros.
The machine itself only needs Docker and Git, and any distribution works.

## What the machine needs (Arch)

```sh
sudo pacman -S --needed docker git github-cli
sudo systemctl enable --now docker
sudo usermod -aG docker "$USER"   # then log out and back in
```

The runner runs as your user, which must be able to use Docker without
`sudo` (the `docker` group).

## Install the runner

1. **Get the files.** On GitHub: repository → **Settings** → **Actions** →
   **Runners** → **New self-hosted runner** → **Linux**, x64. Follow its
   "Download" commands in `~/actions-runner` (check the checksum).

2. **Configure it**, in `~/actions-runner`:

   ```sh
   token=$(gh api -X POST repos/Dissonance-Corp/dissonance/actions/runners/registration-token --jq .token)
   ./config.sh --url https://github.com/Dissonance-Corp/dissonance --token "$token" \
     --name dissonance-linux --labels self-hosted,Linux,X64 --unattended
   ```

3. **Install it as a service** (systemd) running as you, and start it:

   ```sh
   sudo ./svc.sh install "$USER"
   sudo ./svc.sh start
   sudo ./svc.sh status
   ```

4. Check that **Settings → Actions → Runners** lists `dissonance-linux` as
   **Idle**.

## Day to day (Linux)

- The machine must be on (and the service running) for Linux release
  builds. A job waits in the queue until the runner shows up,
  up to a day.
- If it can't be on: set the repository variable `HOSTED_LINUX` to `true`
  (**Settings → Secrets and variables → Actions → Variables**, or
  `gh variable set HOSTED_LINUX --body true`): the Linux build goes to
  GitHub's machines (minutes count again). `gh variable delete HOSTED_LINUX`
  brings them back.
- The native Linux build keeps Rust, `cargo-deb` and its `target/` in
  `~/actions-runner/_work/dissonance/native-linux`, so later builds take
  minutes. The containers run as root, so the files in `_work` are root's:
  `sudo rm -rf ~/actions-runner/_work/dissonance/native-linux` starts the
  build over. The release job trims that `target/` before each build, as on
  Windows (it had reached 170 GB).
- Old images and stopped containers pile up: `docker system prune` now and
  then.
- Logs: `~/actions-runner/_diag/Worker_*.log`, and
  `journalctl -u 'actions.runner.*'` for the service.

## Remove it (Linux)

In `~/actions-runner`:

```sh
sudo ./svc.sh stop && sudo ./svc.sh uninstall
./config.sh remove --token "$(gh api -X POST repos/Dissonance-Corp/dissonance/actions/runners/remove-token --jq .token)"
```

# Linux runner inside WSL

The same Linux runner, in an Ubuntu 24.04 WSL2 distro of its own
(`dissonance-ci`) on the Windows PC, so Linux jobs run while Windows is up.
It needs WSL 2 with systemd.

## What the distro needs

In the distro, as root (`wsl -d dissonance-ci -u root`):

```sh
cat /etc/wsl.conf          # must have [boot] systemd=true; if not, add it and run `wsl --shutdown` on Windows
apt-get update && apt-get install -y docker.io docker-compose-v2 docker-buildx git
systemctl enable --now docker
useradd -m -G docker -s /bin/bash runner
```

The runner runs as `runner`, not root (the runner refuses to run as root).

## Install the runner

1. **Get the files** as user `runner` (`wsl -d dissonance-ci -u runner`), in
   `~/actions-runner`, following the "Download" commands of **New
   self-hosted runner** → **Linux**, x64 (check the checksum).

2. **Configure it.** The token can come from `gh` on Windows. Pass
   commands through a script file (`wsl ... --exec bash script.sh`): with
   `wsl -- <command>`, the distro's shell expands `$variables` once more
   before your command runs.

   ```sh
   ./config.sh --url https://github.com/Dissonance-Corp/dissonance --token <TOKEN> \
     --name dissonance-wsl --labels self-hosted,Linux,X64,wsl --unattended
   ```

3. **Install it as a service**, as root, in `/home/runner/actions-runner`:

   ```sh
   ./svc.sh install runner
   ./svc.sh start
   ```

4. **Keep the distro running.** WSL stops a distro a few seconds after the
   last Windows process attached to it ends, and the runner with it. A
   script keeps one attached and starts it again whenever it exits. Save
   it as `%USERPROFILE%\actions-runner\wsl-keepalive.cmd`:

   ```bat
   @echo off
   :loop
   "%SystemRoot%\System32\wsl.exe" -d dissonance-ci --exec /bin/sleep infinity
   echo %date% %time% wsl exited with %errorlevel%>>"%~dp0wsl-keepalive.log"
   ping -n 31 127.0.0.1 >nul
   goto loop
   ```

   and start it with a task at logon (normal PowerShell, no administrator):

   ```powershell
   $action = New-ScheduledTaskAction -Execute "$env:WINDIR\System32\conhost.exe" -Argument "--headless $env:WINDIR\System32\cmd.exe /c `"$env:USERPROFILE\actions-runner\wsl-keepalive.cmd`""
   $trigger = New-ScheduledTaskTrigger -AtLogOn -User "$env:USERDOMAIN\$env:USERNAME"; $trigger.Delay = "PT30S"
   $settings = New-ScheduledTaskSettingsSet -AllowStartIfOnBatteries -DontStopIfGoingOnBatteries -ExecutionTimeLimit ([TimeSpan]::Zero)
   Register-ScheduledTask -TaskName "Dissonance WSL runner" -Action $action -Trigger $trigger -Settings $settings
   Start-ScheduledTask -TaskName "Dissonance WSL runner"
   ```

   - The loop is needed: started directly by the task, `wsl.exe` exited
     right after logon (with code 0, so the task's "restart on failure"
     didn't help), and `wsl --shutdown` ends it too. Each exit is logged in `wsl-keepalive.log` next to the script.
   - `conhost --headless` keeps a console window from opening.

5. Check that **Settings → Actions → Runners** lists `dissonance-wsl` as
   **Idle**.

## Day to day (WSL)

- The runner is online from logon, not from boot (unlike `dissonance-win`,
  a service that starts with Windows).
- During a release the Windows and Linux builds run at the same time on
  the same PC. WSL gets half the RAM and every CPU thread by default;
  `%USERPROFILE%\.wslconfig` (`[wsl2]` `memory=`, `processors=`) limits it.
- Docker images and build folders grow WSL's virtual disk: `docker system
  prune` in the distro now and then. The disk doesn't shrink by itself:
  what is deleted inside stays taken on C: until the disk is compacted.
  With no job running (normal PowerShell, no administrator):

  ```powershell
  Stop-ScheduledTask -TaskName "Dissonance WSL runner"
  wsl --terminate dissonance-ci
  wsl --manage dissonance-ci --compact
  Start-ScheduledTask -TaskName "Dissonance WSL runner"
  ```

  `--compact` comes with recent WSL (3.0 has it; `wsl --help` lists it). On
  2026-11-18 it took the disk from 177 GB to 25 GB, after the build folder
  was trimmed.
- The rest is as in [Day to day (Linux)](#day-to-day-linux): build caches
  in `~/actions-runner/_work`, logs in `_diag` and
  `journalctl -u 'actions.runner.*'`.

## Remove it (WSL)

On Windows, `Unregister-ScheduledTask "Dissonance WSL runner"` and delete
`wsl-keepalive.cmd` (and its log). In the
distro, as root in `/home/runner/actions-runner`:

```sh
./svc.sh stop && ./svc.sh uninstall
runuser -u runner -- ./config.sh remove --token <TOKEN>
```

The token comes from
`gh api -X POST repos/Dissonance-Corp/dissonance/actions/runners/remove-token --jq .token`.
