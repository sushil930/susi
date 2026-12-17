# Susi

Lightweight, dark-themed GTK4 desktop video player powered by `libmpv` and OpenGL (`GLArea`).

## Features

- **Hardware-accelerated video playback** via `libmpv` (`libmpv.so.2` / `libmpv.so.1`) and GTK4 `GLArea`
- **Audio & Subtitles**:
  - Switch embedded audio tracks (`A` or toolbar menu)
  - Toggle and switch embedded subtitles, auto-load matching directory subtitles (`<video>.srt`/`.ass`/`.vtt` and `<video>.<lang>.<ext>`), load external subtitle files (`V` or menu), or drag-and-drop subtitles onto the window
- **Gesture Controls**:
  - Single-click video surface to Play / Pause
  - Double-click left / right thirds to seek `-10s` / `+10s`
  - Double-click center to toggle Fullscreen
- **Auto-hiding HUD**: Control dock and pointer cursor hide automatically after 2.5s of inactivity during playback
- **Draggable Picture-in-Picture (PiP)**: Compact borderless window draggable from anywhere on the video surface (`I` / `Esc`)
- **Playback Speed & Resume**: Adjustable speed (`0.25x`–`2x` via `[`, `]`, `Backspace`, or menu) and automatic resume position memory
- **Playlist & Screenshots**: Automatic folder playlist (`N` / `P` and auto-advance), multi-file open/drop, loop toggle, and PNG screenshots (`S`, saved to `~/Pictures/Screenshots`)

## Keyboard Shortcuts

| Key | Action |
|---|---|
| `Space` / Click video | Play / Pause |
| `Left` / `Right` / Double-click sides | Seek `-10s` / `+10s` |
| `Up` / `Down` | Volume `+10%` / `-10%` |
| `M` | Mute / Unmute |
| `A` | Cycle Audio Track |
| `V` | Cycle Subtitles |
| `[` / `]` / `Backspace` | Decrease / Increase / Reset Playback Speed |
| `N` / `P` | Next / Previous Video in Playlist |
| `I` | Toggle Picture-in-Picture |
| `F` / `F11` / Double-click center | Toggle Fullscreen |
| `S` | Save Screenshot |
| `Esc` | Close Menu / Exit PiP / Exit Fullscreen |

## Installation

Download the package for your distribution from [GitHub Releases](https://github.com/sushil930/susi/releases):

### Debian / Ubuntu / Linux Mint / Pop!_OS
```bash
sudo apt update
sudo apt install ./susi_0.1.0_amd64.deb
```

### Fedora / RHEL / Rocky / AlmaLinux / openSUSE
```bash
# Fedora / RHEL-family
sudo dnf install ./susi-0.1.0-1.x86_64.rpm

# openSUSE
sudo zypper install ./susi-0.1.0-1.x86_64.rpm
```

### Arch Linux / Manjaro / EndeavourOS
```bash
sudo pacman -U ./susi-0.1.0-1-x86_64.pkg.tar.zst
```
Or build from source with [`packaging/arch/PKGBUILD`](packaging/arch/PKGBUILD).

### Universal Linux Tarball (Void, Gentoo, NixOS, Slackware, etc.)
Requires GTK4 (`>= 4.6`), OpenGL/EGL (`libglvnd`), and `libmpv` (`mpv`).
```bash
tar -xzf susi-0.1.0-linux-x86_64.tar.gz
cd susi-0.1.0-linux-x86_64
./install.sh          # user install (~/.local), or: sudo ./install.sh (/usr/local)
```

## Building from Source

Dependencies: Rust toolchain (`cargo`), GTK4 development files (`>= 4.6`), and runtime `libmpv` + OpenGL/EGL (`ffmpeg` required for the media integration test).

```bash
cargo test --locked
cargo build --release --locked
```
