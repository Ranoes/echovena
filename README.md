<p align="center">
  <img src="assets/banner.svg" alt="EchoVena — Terminal Music Streamer, Offline Archiver &amp; Live Karaoke" width="100%">
</p>

<p align="center">
  <a href="https://github.com/Ranoes/echovena/releases/tag/v1.2.0"><img src="https://img.shields.io/badge/release-v1.2.0-22D3EE?style=flat-square" alt="Release v1.2.0"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-4B5563?style=flat-square" alt="License MIT"></a>
  <a href="https://www.rust-lang.org"><img src="https://img.shields.io/badge/rust-1.90%2B-F97316?style=flat-square" alt="Rust 1.90+"></a>
  <img src="https://img.shields.io/badge/platforms-Windows%20%7C%20macOS%20%7C%20Linux-334155?style=flat-square" alt="Platforms">
  <a href="https://community.chocolatey.org/packages/echovena"><img src="https://img.shields.io/badge/chocolatey-echovena-22C55E?style=flat-square" alt="Chocolatey"></a>
  <a href="packaging/winget/Ranoes.EchoVena.yaml"><img src="https://img.shields.io/badge/winget-Ranoes.EchoVena-0EA5E9?style=flat-square" alt="Winget"></a>
  <a href="packaging/homebrew/echovena.rb"><img src="https://img.shields.io/badge/homebrew-Ranoes%2Ftap%2Fechovena-F59E0B?style=flat-square" alt="Homebrew"></a>
</p>

<p align="center">
  Fast, keyboard-driven terminal music streamer, offline archiver, bidirectional playlist sync engine, and 60 FPS word-by-word karaoke player written in Rust.
</p>

<p align="center">
  <a href="#install">Install</a> ·
  <a href="#environments">Environments</a> ·
  <a href="#keyboard-layout">Keyboard Layout</a> ·
  <a href="#tutorial">Tutorial</a> ·
  <a href="#configuration">Configuration</a> ·
  <a href="#credits">Credits</a>
</p>

---

## Install

After installing, type `echovena` in any terminal to launch.

### Windows

```powershell
# Winget (built into Windows 10/11)
winget install Ranoes.EchoVena

# Chocolatey
choco install echovena

# Scoop
scoop install https://raw.githubusercontent.com/Ranoes/echovena/main/packaging/scoop/echovena.json

# One-line installer (no package manager, no admin required)
irm https://raw.githubusercontent.com/Ranoes/echovena/main/install.ps1 | iex
```

### macOS & Linux

```sh
# Homebrew (macOS Apple Silicon & Linux x86_64)
brew install Ranoes/tap/echovena

# One-line installer (verifies SHA-256 and updates PATH)
curl -fsSL https://raw.githubusercontent.com/Ranoes/echovena/main/install.sh | sh
```

### Cargo (Build from Source)

```bash
cargo install --git https://github.com/Ranoes/echovena.git --locked
```

> Prebuilt binaries cover **Windows `x86_64`**, **Linux `x86_64`**, and **macOS `arm64`** with `SHA256SUMS.txt` verification and bundled `libportaudio.2.dylib` on macOS. See [docs/installation.md](docs/installation.md) for details.

### Optional Helpers (Recommended)

YouTube streaming and decode fallback use `yt-dlp` and `ffmpeg`:

```powershell
# Windows
winget install yt-dlp.yt-dlp Gyan.FFmpeg
```

```sh
# macOS
brew install yt-dlp ffmpeg
```

<details>
<summary><strong>Updating &amp; Uninstalling</strong></summary>

#### Update

EchoVena checks GitHub Releases on startup and opens a pop-out reminder with release notes and your exact upgrade command (`c` copies it, `s` skips that version, `Esc` closes).

| Install Method | Upgrade Command |
| --- | --- |
| Winget | `winget upgrade Ranoes.EchoVena` |
| Chocolatey | `choco upgrade echovena` |
| Scoop | `scoop update echovena` |
| Homebrew | `brew upgrade echovena` |
| Standalone / `install.ps1` / `install.sh` | `echovena update` |

#### Uninstall

```powershell
# Windows package managers
winget uninstall Ranoes.EchoVena
choco uninstall echovena -y
scoop uninstall echovena

# Windows one-line uninstaller (add -PurgeData or -PurgeMusic to remove files)
irm https://raw.githubusercontent.com/Ranoes/echovena/main/uninstall.ps1 | iex
```

```sh
# macOS / Linux
brew uninstall echovena
curl -fsSL https://raw.githubusercontent.com/Ranoes/echovena/main/uninstall.sh | sh
# Pass --purge-data or --purge-music to remove saved data or downloads.
```

</details>

---

## Environments

EchoVena keeps four playback environments separated behind one consistent layout. Press **`i`** anytime to switch.

| Environment | Purpose | What You Get |
| --- | --- | --- |
| **`YOUTUBE`** | Default streaming & search | Live YouTube InnerTube search (`/`), `yt-dlp` streaming, offline `.m4a` saving with full metadata & lyrics |
| **`MORNYE FLAC`** | Self-hosted lossless library | OpenSubsonic streaming + Mornye download queue, ISRC tags, embedded FLAC artwork & synced lyrics |
| **`SPOTIFY`** | Playlist sync & catalog | 1:1 `spclient` sync (Free & Premium), bidirectional playlist write-back, public URL import (`I`), ISRC-first playback |
| **`LOCAL PC`** | Offline Library manager | Unified `Combined` / `Local Offline (Albums)` / `Mornye Server Only` tabs, track-number sorting, full CRUD (`a` / `r` / `x`) |

**Core highlights in v1.2.0**

- **ISRC-first playback hierarchy:** Plays the highest verified match (`Local FLAC` -> `Mornye FLAC` -> `YouTube`) while blocking remixes and non-music video mix-ups.
- **60 FPS Karaoke Stage (`T`):** Word-by-word TTML (AMLL / Lastwave / Embedded) -> Synced (`.elrc` / `.lrc`) -> Static fallback, with background async upgrades, romanization, and alignment toggles.
- **Clean offline archiving:** Saves single tracks, playing tracks, or full albums with native tags, cover art, `.elrc` lyrics, and `.m3u8` playlists in `~/Music/EchoVena/`.
- **Install-source-aware updates:** Detects Winget, Chocolatey, Scoop, Homebrew, or Standalone and never overwrites a package-manager-managed binary.

---

## Keyboard Layout

Primary global bindings mapped onto a standard QWERTY layout. Uppercase labels use **`Shift`**.

<p align="center">
  <img src="assets/keyboard.svg" alt="EchoVena Keyboard Layout" width="100%">
</p>

### Global & System

| Key | Action |
| --- | --- |
| `i` | Open **Source & Download Picker** (`YOUTUBE` / `MORNYE FLAC` / `SPOTIFY` / `LOCAL PC`) |
| `\` or `Alt+r` | Toggle **Provider & Relay Health** modal |
| `I` (`Shift+i`) | Open **URL Import** modal (Spotify / YouTube track or playlist links) |
| `p` / `Ctrl+v` | Paste clipboard URL into URL Import modal (or active text input) |
| `Alt+,` / `Ctrl+,` | Open **Settings** (`Alt+,` Windows/Linux, `Ctrl+,` macOS) |
| `?` | Open searchable **Help Menu** |
| `q` / `Esc` | Back / close active modal |
| `Ctrl+q` / `Ctrl+c` | Quit immediately |

### Navigation, Search & Layout

| Key | Action |
| --- | --- |
| `/` | Focus search bar (waits cleanly for queries to finish on `Enter`) |
| `h` / `j` / `k` / `l` | Vim Left / Down / Up / Right |
| `H` / `M` / `L` | Jump to Top / Middle / Bottom of list |
| `o` / `O` | Confirm / open (same as `Enter` outside text input) |
| `Ctrl+d` / `Ctrl+u` | Page down / page up |
| `Ctrl+a` / `Ctrl+e` | Jump to start / end of list |
| `Shift+h` / `j` / `k` / `l` | Resize sidebar width / playbar or library height (`{ } ( ) \|` also work) |
| `G` / `Ctrl+A` | Jump to Album / Artist albums |

### Playback & Queue

| Key | Action |
| --- | --- |
| `Space` | Play / Pause |
| `>` / `<` | Next / Previous track |
| `.` / `,` | Seek forward / backward |
| `+` / `-` | Volume up / down |
| `r` / `R` | Cycle Repeat / Toggle Shuffle |
| `Q` (`Shift+q`) | Open Playback Queue |
| `e` / `E` | Queue highlighted track (Play Next / End of Queue) |
| `y` / `Y` | Copy song / album URL |

### Views & Karaoke Stage

| Key | Action |
| --- | --- |
| `T` (`Shift+t`) | Toggle **60 FPS Karaoke Stage** |
| `B` (`Shift+b`) | Open **Lyrics View** |
| `N` (`Shift+n`) | Open **Cover Art View** |
| `M` (`Shift+m`) | Toggle **MiniPlayer** |
| `v` | Audio Analysis *(inside `T`: cycle lyric provider)* |

**Inside Karaoke Stage (`T`):** `v` or `P` cycle lyric provider (`Auto` / `Embedded TTML` / `Lastwave TTML` / `AMLL TTML` / `Synced` / `Static`), `t` cycle `Orig` / `Rom` / `Both`, `b` cycle alignment (`L`/`C`/`R`), `p` toggle line spacing, `[`/`]` shift timing by `±100ms`, `j`/`k` scroll, `f` resume auto-follow, `Enter` seek to line, `Ctrl+r` force refetch.

### Library, Playlists & Archiving

| Key | Action |
| --- | --- |
| `s` | Open **Save to Library** menu (`1` playing track, `2` playing album, `3` highlighted track, `4` highlighted album) |
| `S` (`Shift+s`) | Immediately save currently playing track |
| `z` / `Z` | Save album or playlist offline |
| `F` | Toggle Favorite (`Local Favorites` / `Spotify Liked` kept separate) |
| `w` / `W` | Add playing / highlighted track to playlist |
| `A` | Create new playlist |
| `'` | Open sort menu |
| `Ctrl+s` | Run bidirectional playlist sync |
| `Tab` / `1`–`3` | In Library: switch `Combined` / `Local Offline (Albums)` / `Mornye Server Only` |
| `a` / `r` / `x` | In Library: Add / Rename / Delete item (CRUD modal) |

---

## Tutorial

### 1. Play your first track

```sh
echovena
```

Press **`/`**, type an artist or song title, and press **`Enter`**. Results appear in the main panel — highlight a track with **`j`/`k`** and hit **`Enter`** to play (`e` queues it next, `E` appends to the queue).

### 2. Switch streaming & download sources

Press **`i`** to open the two-pane picker:

- **Left pane (`Streaming Source`):** pick `YOUTUBE`, `MORNYE FLAC`, `SPOTIFY`, or `LOCAL PC`, then press **`Enter`**.
- **Right pane (`Download Source`):** press **`Tab`** to pick `YouTube Opus` or `Mornye Server (Lossless FLAC)`, then press **`Enter`**.

### 3. Save offline & organize your Library

- Press **`s`** anywhere to open the 4-option **Save to Library** menu (`1`–`4`), or **`S`** to save the currently playing track immediately.
- Press **`z`** on an album or playlist to batch-save tracks in sequence with metadata, artwork, and `.elrc` lyrics under `~/Music/EchoVena/`.
- Open **Library** from the sidebar: switch views with **`1`/`2`/`3`** (or `Tab`), create with **`a`**, rename with **`r`**, delete with **`x`** or **`d`**.

### 4. Sing along with 60 FPS Karaoke

While a song is playing, press **`T`** for fullscreen word-by-word karaoke (or **`B`** for standard lyrics):

- Press **`v`** or **`P`** to cycle lyric sources (`Auto` -> `Embedded TTML` -> `Lastwave TTML` -> `AMLL TTML` -> `Synced` -> `Static`).
- Press **`t`** for romanization (`Orig` / `Rom` / `Both`), **`b`** for alignment, and **`[` / `]`** to nudge timing by `±100ms`.

### 5. Sync Spotify playlists & optional Mornye FLAC server

- Switch to **`SPOTIFY`** via **`i`**: press **`a`** for Browser OAuth (supports Free & Premium), **`c`** for optional `sp_dc` cookie sync, or **`I`** to import any public Spotify/YouTube URL without logging in. Press **`Ctrl+s`** anytime to sync.
- To attach a self-hosted Mornye + OpenSubsonic server for FLAC downloads and streaming, add it to `~/.config/echovena/providers.json` (see below), set your env vars, and press **`\`** (or **`Alt+r`**) to verify health.

### 6. Stay up to date

Run `echovena update --check` anytime to compare versions and read release notes. When a newer release drops, EchoVena shows a pop-out reminder on startup with your exact upgrade command (`c` copies, `j`/`k` scrolls, `s` skips that version, `Esc` closes).

---

## Configuration

EchoVena follows standard XDG directories on Windows, macOS, and Linux:

| File / Folder | Path |
| --- | --- |
| App config | `~/.config/echovena/config.yml` |
| Provider registry | `~/.config/echovena/providers.json` |
| Persistent state & session | `~/.local/state/echovena/session.json` |
| SQLite library database | `~/.local/share/echovena/library.db` |
| Audio cache | `~/.cache/echovena/audio/` |
| Offline music archive | `~/Music/EchoVena/` |

Example `~/.config/echovena/providers.json` (never commit real endpoints or tokens):

```json
{
  "audio_providers": [
    {
      "id": "local-hifi-subsonic",
      "type": "opensubsonic",
      "priority": 1,
      "enabled": true,
      "base_url": "http://your-server.local:4533",
      "username": "echovena",
      "password_env": "ECHOVENA_SUBSONIC_PASSWORD"
    },
    {
      "id": "mornye-server",
      "type": "mornye-rest-api",
      "priority": 2,
      "enabled": true,
      "base_url": "http://your-server.local:18745",
      "token_env": "ECHOVENA_MORNYE_TOKEN",
      "quality": "LOSSLESS"
    }
  ]
}
```

---

## Building from Source

Requires Rust `1.90+`:

```bash
git clone https://github.com/Ranoes/echovena.git
cd echovena
cargo build --release --locked --bin echovena
```

---

## Credits

EchoVena builds on the work of these open-source projects and communities:

- [`LargeModGames/spotatui`](https://github.com/LargeModGames/spotatui) and [`Rigellute/spotify-tui`](https://github.com/Rigellute/spotify-tui) — foundational Rust TUI, playback, and FFT visualizer architecture.
- [`rawnaldclark/Stash`](https://github.com/rawnaldclark/Stash) — inspiration for personal Spotify sync, relay waterfall design, and karaoke architecture.
- [`mornyeapp/Mornye-Python`](https://github.com/mornyeapp/Mornye-Python), [`BartolomeoRusso9/SpotiFLAC-Module-Version`](https://github.com/BartolomeoRusso9/SpotiFLAC-Module-Version), and [`afkarxyz/SpotiFLAC`](https://github.com/afkarxyz/SpotiFLAC) — self-hosted lossless download server and accountless resolution patterns.
- [`binimum/hifi-api`](https://github.com/binimum/hifi-api), [`sachinsenal0x64/hifi`](https://github.com/sachinsenal0x64/hifi), and OpenSubsonic — lossless streaming relay protocols.
- [`amll-dev/amll-ttml-db`](https://github.com/amll-dev/amll-ttml-db), [Paxsenix Lyrics API](https://lyrics.paxsenix.org), [LRCLIB](https://lrclib.net), and [`akashrchandran/spotify-lyrics-api`](https://github.com/akashrchandran/spotify-lyrics-api) — TTML word-by-word and synced lyrics databases.
- [Songlink / Odesli](https://odesli.co/) and [`yt-dlp`](https://github.com/yt-dlp/yt-dlp) — cross-platform track matching and YouTube extraction.
- [`ratatui`](https://ratatui.rs/), [`symphonia`](https://github.com/pdeljanov/Symphonia), [`rodio`](https://github.com/RustAudio/rodio), [`cpal`](https://github.com/RustAudio/cpal), [`lofty`](https://github.com/Serial-ATA/lofty-rs), [`rusqlite`](https://github.com/rusqlite/rusqlite), and [`tokio`](https://tokio.rs/).

---

## License

Released under the [MIT License](LICENSE).
