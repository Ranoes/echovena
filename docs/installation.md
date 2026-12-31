# Installation & Updates (EchoVena v1.2.0)

EchoVena is built so that after a single install command, typing `echovena` in any terminal opens the app immediately.

## Quick Install

### Windows

**Winget (recommended — built into Windows 10/11):**
```powershell
winget install Ranoes.EchoVena
```

**Chocolatey:**
```powershell
choco install echovena
```

**Scoop:**
```powershell
scoop install https://raw.githubusercontent.com/Ranoes/echovena/main/packaging/scoop/echovena.json
```

**One-line PowerShell installer (no package manager, no admin required):**
```powershell
irm https://raw.githubusercontent.com/Ranoes/echovena/main/install.ps1 | iex
```
Installs to `%LOCALAPPDATA%\Programs\EchoVena\bin`, verifies `SHA256SUMS.txt`, and adds the directory to both your persistent User `PATH` and current session. Set `$env:ECHOVENA_INSTALL_DEPS='1'` before running to also install missing `yt-dlp` and `ffmpeg` via Winget.

### macOS & Linux

**Homebrew (macOS Apple Silicon & Linux x86_64):**
```bash
brew install Ranoes/tap/echovena
```

**One-line shell installer:**
```bash
curl -fsSL https://raw.githubusercontent.com/Ranoes/echovena/main/install.sh | sh
```
Installs to `~/.local/bin/echovena`, verifies `SHA256SUMS.txt`, strips macOS quarantine, and adds `~/.local/bin` to your shell profile (`~/.zshrc`, `~/.bashrc`, or `~/.profile`) if missing. Set `ECHOVENA_NO_MODIFY_PATH=1` to skip editing your shell profile.

### Cargo (build from source)

```bash
cargo install --git https://github.com/Ranoes/echovena.git --locked
```

### Pre-built Binaries

Download from [GitHub Releases](https://github.com/Ranoes/echovena/releases/latest):

| Platform | Asset |
| --- | --- |
| Windows 10/11 (x64) | `echovena-windows-x86_64.zip` |
| Linux (x86_64) | `echovena-linux-x86_64.tar.gz` |
| macOS (Apple Silicon arm64) | `echovena-macos-aarch64.tar.gz` |

Every release includes `SHA256SUMS.txt`.

## Optional Runtime Helpers

For YouTube streaming and audio decode fallback, install `yt-dlp` and `ffmpeg`:

- **Windows:** `winget install yt-dlp.yt-dlp Gyan.FFmpeg`
- **macOS:** `brew install yt-dlp ffmpeg`
- **Linux:** install `ffmpeg` via your distro package manager (`apt`/`dnf`/`pacman`) and `yt-dlp` via `pipx install yt-dlp` or GitHub releases.

## Update Flow

On startup, EchoVena checks GitHub Releases non-blockingly in the background (skip anytime with `--no-update` or `ECHOVENA_SKIP_UPDATE=1`). When a newer version is available, a pop-out reminder modal displays:

- Your detected install source (`Winget`, `Chocolatey`, `Scoop`, `Homebrew`, or `Standalone`)
- The exact upgrade command to run (press `c` to copy)
- Scrollable release notes (`j`/`k` to scroll)
- `s` to skip the reminder for that version, `Esc` to close

EchoVena never silently overwrites a package-manager-managed binary.

| Install Channel | Upgrade Command |
| --- | --- |
| Winget | `winget upgrade Ranoes.EchoVena` |
| Chocolatey | `choco upgrade echovena` |
| Scoop | `scoop update echovena` |
| Homebrew | `brew upgrade echovena` |
| Standalone / `install.ps1` / `install.sh` | `echovena update` |

You can also check from the terminal at any time:

```bash
echovena update --check   # show current vs latest version and What's New
echovena update           # prints upgrade command for package managers, or updates standalone installs
```
