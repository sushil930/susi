# <img src="assets/susi-logo-256.png" alt="Susi logo" width="44" height="44" align="absmiddle" /> Susi

Lightweight, dark-themed GTK4 desktop video player for Linux powered by `libmpv` and OpenGL (`GLArea`).

[![Latest Release](https://img.shields.io/github/v/release/sushil930/susi?label=Release&color=0171E3)](https://github.com/sushil930/susi/releases/tag/v1.0.0)
[![Release Susi for Linux](https://github.com/sushil930/susi/actions/workflows/release.yml/badge.svg)](https://github.com/sushil930/susi/actions/workflows/release.yml)
![Platform](https://img.shields.io/badge/Platform-Linux%20x86__64-1F1F22)

---

## Downloads (`v1.0.0`)

Grab the prebuilt package for your distribution from the [**Susi v1.0.0 GitHub Release**](https://github.com/sushil930/susi/releases/tag/v1.0.0) (or browse [all releases](https://github.com/sushil930/susi/releases)):

| Distribution Family | Download File | Direct Link |
|---|---|---|
| **Debian / Ubuntu / Linux Mint / Pop!_OS** | `susi_1.0.0_amd64.deb` | [Download `.deb`](https://github.com/sushil930/susi/releases/download/v1.0.0/susi_1.0.0_amd64.deb) |
| **Fedora / RHEL / Rocky / AlmaLinux / openSUSE** | `susi-1.0.0-1.x86_64.rpm` | [Download `.rpm`](https://github.com/sushil930/susi/releases/download/v1.0.0/susi-1.0.0-1.x86_64.rpm) |
| **Arch Linux / Manjaro / EndeavourOS** | `susi-1.0.0-1-x86_64.pkg.tar.zst` | [Download `.pkg.tar.zst`](https://github.com/sushil930/susi/releases/download/v1.0.0/susi-1.0.0-1-x86_64.pkg.tar.zst) |
| **Universal Linux (Void, Gentoo, NixOS, Slackware, etc.)** | `susi-1.0.0-linux-x86_64.tar.gz` | [Download `.tar.gz`](https://github.com/sushil930/susi/releases/download/v1.0.0/susi-1.0.0-linux-x86_64.tar.gz) |
| **Release Checksums** | `SHA256SUMS.txt` | [Download `SHA256SUMS.txt`](https://github.com/sushil930/susi/releases/download/v1.0.0/SHA256SUMS.txt) |

Verify downloaded release files before installing:

```bash
sha256sum -c --ignore-missing SHA256SUMS.txt
```

---

## Installation

### Debian / Ubuntu / Linux Mint / Pop!_OS

```bash
sudo apt update
sudo apt install ./susi_1.0.0_amd64.deb
```

### Fedora / RHEL / Rocky / AlmaLinux / openSUSE

```bash
# Fedora / RHEL-family
sudo dnf install ./susi-1.0.0-1.x86_64.rpm

# openSUSE
sudo zypper install ./susi-1.0.0-1.x86_64.rpm
```

### Arch Linux / Manjaro / EndeavourOS

```bash
sudo pacman -U ./susi-1.0.0-1-x86_64.pkg.tar.zst
```

Or build natively from source using [`packaging/arch/PKGBUILD`](packaging/arch/PKGBUILD).

### Universal Linux Tarball

Requires GTK4 (`>= 4.6`), OpenGL/EGL (`libglvnd`), and `libmpv` (`libmpv.so.2` or `libmpv.so.1`).

```bash
tar -xzf susi-1.0.0-linux-x86_64.tar.gz
cd susi-1.0.0-linux-x86_64
./install.sh        # user install (~/.local), or: sudo ./install.sh (/usr/local)
```

To uninstall later, run `./uninstall.sh` (or `sudo ./uninstall.sh`) from the extracted folder.

---

## Features

- **Hardware-Accelerated Rendering**: Powered by `libmpv` (`hwdec=auto-safe`) and GTK4 `GLArea`, supporting both `libmpv.so.2` and `libmpv.so.1` across modern and LTS distributions (`GTK >= 4.6`).
- **Audio & Subtitles**:
  - Switch embedded audio tracks (`A` or toolbar selector).
  - Toggle and switch embedded subtitle tracks (`V` or toolbar selector).
  - Automatic matching subtitle discovery in the video folder (`.srt`, `.ass`, `.ssa`, `.vtt`, `.sub`), external subtitle loading, and drag-and-drop subtitle files onto the player.
- **Gesture Controls & Auto-Hiding HUD**:
  - Single-click anywhere on the video surface to Play / Pause.
  - Double-click the left or right third to seek `-10s` / `+10s`.
  - Double-click the center to toggle Fullscreen.
  - Control dock and mouse cursor automatically hide after `2.5s` of idle pointer movement during playback.
- **Draggable Picture-in-Picture (PiP)**: Toggle a compact, borderless PiP window (`I` / `Esc`) and drag it from anywhere on the video surface.
- **Playback Speed & Resume Memory**: Adjust playback speed from `0.25x` to `2.0x` (`[` / `]` / `Backspace` or menu) and automatically resume playback where you left off across sessions.
- **Playlists & Screenshots**: Automatic folder playlist (`N` / `P` and auto-advance), multi-file open and drag-and-drop, loop toggle, and PNG screenshots (`S`, saved to `~/Pictures/Screenshots`).
- **Supported Media Formats**: `.mp4`, `.mkv`, `.avi`, `.mov`, `.webm`, `.m4v`, `.flv`, `.wmv`.

---

## Controls & Shortcuts

| Input | Action |
|---|---|
| `Space` / Click video | Play / Pause |
| `Left` / `Right` / Double-click sides | Seek `-10s` / `+10s` |
| `Up` / `Down` | Volume `+10%` / `-10%` |
| `M` | Mute / Unmute |
| `A` | Cycle Audio Track |
| `V` | Cycle Subtitles |
| `[` / `]` / `Backspace` | Decrease / Increase / Reset Speed (`0.25x`–`2.0x`) |
| `N` / `P` | Next / Previous Video in Playlist |
| `I` | Toggle Picture-in-Picture (drag anywhere to move) |
| `F` / `F11` / Double-click center | Toggle Fullscreen |
| `S` | Save Screenshot (`~/Pictures/Screenshots`) |
| `Esc` | Close Menu / Exit PiP / Exit Fullscreen |

---

## Building & Packaging from Source

Runtime and build dependencies: Rust toolchain (`cargo`), `gcc`, GTK4 development headers (`>= 4.6`), `libmpv`, OpenGL/EGL, and `ffmpeg` (only required for running the media integration tests).

```bash
cargo test --locked
cargo build --release --locked
```

Helper scripts under [`packaging/`](packaging/) build native distribution packages directly from a checkout:

```bash
bash packaging/deb/build-deb.sh 1.0.0 target/release/susi dist
bash packaging/rpm/build-rpm.sh 1.0.0 dist
bash packaging/arch/build-arch.sh 1.0.0 dist
bash packaging/linux/build-tarball.sh 1.0.0 target/release/susi dist
```
