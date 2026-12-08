<div align="center">

# HotWing

**Design model-aircraft wings and cut them from foam with a 4-axis hot-wire CNC machine.**

Free and open source, for Windows, macOS and Linux.

[![CI](https://github.com/mihaelrodek/HotWing/actions/workflows/ci.yml/badge.svg)](https://github.com/mihaelrodek/HotWing/actions/workflows/ci.yml)
[![Release](https://img.shields.io/github/v/release/mihaelrodek/HotWing)](https://github.com/mihaelrodek/HotWing/releases/latest)
[![License: GPL v3](https://img.shields.io/badge/license-GPLv3-blue.svg)](LICENSE)
![Rust 1.88+](https://img.shields.io/badge/rust-1.88%2B-orange.svg)

[Download](#download) · [What it does](#what-it-does) · [Build](#build-from-source) · [Author](#author)

Made by [Kodek](https://kodek.hr/)

<img src="docs/icon.png" alt="HotWing icon" width="120">

<img src="docs/screenshots/modern-dark.png" alt="HotWing main window, modern dark interface" width="820">

</div>

## What it does

HotWing takes a wing from an idea to a file your foam cutter can run.

1. **Design the wing.** Pick a root and a tip profile, set chords, span, sweep and twist, and split
   the wing into panels. The program draws the planform and both profiles as you type.
2. **Prepare the cut.** Choose the foam and the machine table. The program works out the wire
   path for both ends of the wire, the cutting speed, the wire heat and the kerf.
3. **Check it.** Watch the cut on the built-in virtual machine before any foam is used.
4. **Cut.** Save the result as a `.cut` script or as 4-axis G-code and send it to your
   controller.

<div align="center">
<img src="docs/screenshots/modern-preview.png" alt="Virtual cut of a wing panel" width="820">
</div>

### Features

| Area | What you get |
|---|---|
| Wing design | Root and tip profiles, wing panels, spars, lightening holes, X leading edge, elliptical and delta wings, complex shapes |
| Profiles | Profile library: NACA 4- and 5-digit profiles from their numbers, and your own folder of profile files with a preview. Opens `.dat` and `.cor` co-ordinate files and `.dxf` drawings; exports profiles as `.dxf` |
| Figures | Area, foam volume and foam mass of each panel and of the whole wing |
| Cutting | Panel cut, foam cut, block shaping, spar cut, wire cleaning, test cut, script execution |
| Machine setup | Table configuration, foam types (speed, kerf, heat), zero axis |
| Output | `.cut` scripts and 4-axis G-code (G93 inverse-time feed) |
| Checking | Virtual machine that plays the cut with time, heat and the current step |
| Projects | `.hotwing` projects; opens and saves the old `.gmfc` and `.cnc` projects; imports `.dxf` and HPGL `.plt` shapes |
| Reports | Project export as text and as a printable `.svg` page |
| Languages | Croatian (default), English, German, French, Italian, Spanish, Slovenian, Polish |
| Interface | Classic and modern, the modern one in a dark and a light theme |

> [!IMPORTANT]
> The program writes cut files. It does not move the machine itself: send the `.cut` or G-code
> file to your controller software.

## Two interfaces

The switch at the top right of the window changes between a **classic** look
and a **modern** look with a dark and a light theme. Both have the same commands
and write the same cut files. The choice is remembered.

| Classic | Modern, light |
|---|---|
| <img src="docs/screenshots/classic.png" alt="Classic interface" width="400"> | <img src="docs/screenshots/modern-light.png" alt="Modern light interface" width="400"> |

## Download

One command installs HotWing for your user, adds it to your applications and starts it. It needs
no administrator rights. Run the same command again to update.

**Windows**: press <kbd>Win</kbd>, type `powershell`, press <kbd>Enter</kbd>, then paste:

```powershell
irm https://raw.githubusercontent.com/mihaelrodek/HotWing/main/install.ps1 | iex
```

**macOS and Linux**: open Terminal and paste:

```sh
curl -fsSL https://raw.githubusercontent.com/mihaelrodek/HotWing/main/install.sh | sh
```

| System | Where it is installed | How to start it later |
|---|---|---|
| Windows | `%LOCALAPPDATA%\HotWing` | Start menu or desktop shortcut *HotWing* |
| macOS | `~/Applications/HotWing.app` | Launchpad or Spotlight |
| Linux | `~/.local/share/hotwing` | Applications menu, or `~/.local/bin/hotwing` |

### Updates

HotWing updates itself. When it starts, it asks GitHub for the latest release. If there is a newer
one, it downloads it in the background and puts it in place; the top bar then says *Version …
installed: restart to use it*. Nothing else is sent, and the program works the same without a
network. Turn it off in HotWing → *Options*: *Detection of new HotWing versions through the net*.

If the program's folder cannot be written, the top bar shows a link to the download page instead.

### Download by hand

Prefer a file? Download it, unpack it and start `hotwing.exe` (Windows), `HotWing.app` (macOS) or
`hotwing` (Linux). The program is one file and needs no installer.

| System | Versions | File |
|---|---|---|
| Windows | 10 and 11, 64-bit Intel/AMD | [hotwing-windows-x64.zip](https://github.com/mihaelrodek/HotWing/releases/latest/download/hotwing-windows-x64.zip) |
| Windows on ARM | 10 and 11 | [hotwing-windows-arm64.zip](https://github.com/mihaelrodek/HotWing/releases/latest/download/hotwing-windows-arm64.zip) |
| macOS | 10.13 and later, Apple Silicon | [hotwing-macos-apple-silicon.zip](https://github.com/mihaelrodek/HotWing/releases/latest/download/hotwing-macos-apple-silicon.zip) |
| macOS | 10.13 and later, Intel | [hotwing-macos-intel.zip](https://github.com/mihaelrodek/HotWing/releases/latest/download/hotwing-macos-intel.zip) |
| Linux | Ubuntu 22.04+, Debian 12+, Fedora, Arch (X11 or Wayland), x64 | [hotwing-linux-x64.tar.gz](https://github.com/mihaelrodek/HotWing/releases/latest/download/hotwing-linux-x64.tar.gz) |
| Linux | same, ARM64 | [hotwing-linux-arm64.tar.gz](https://github.com/mihaelrodek/HotWing/releases/latest/download/hotwing-linux-arm64.tar.gz) |

The program draws with OpenGL 2 or later. The downloads are not code-signed, so a file downloaded
by hand gets a warning the first time:

- **Windows** shows SmartScreen. Choose *More info*, then *Run anyway*.
- **macOS** refuses a double-click. Right-click `HotWing.app`, then choose *Open*.

## Use

```
hotwing [project.hotwing] [--lang hr|en|de|fr|it|es|sl|pl] [--ui classic|modern|modern-dark|modern-light] [--screenshot shot.png]
```

| Option | Effect |
|---|---|
| `project.hotwing` | Opens a project (`.hotwing`, or an old `.gmfc` or `.cnc`) |
| `--lang <code>` | Picks the language: `hr`, `en`, `de`, `fr`, `it`, `es`, `sl`, `pl` |
| `--ui …` | Picks the interface and, for modern, the theme |
| `--screenshot shot.png` | Saves a picture of the window and exits |

### Moving around a drawing

| Action | Effect |
|---|---|
| Mouse wheel, or pinch on a trackpad | Zoom in and out around the pointer |
| <kbd>Ctrl</kbd> / <kbd>Cmd</kbd> + wheel | Zoom |
| <kbd>Shift</kbd> + wheel | Move left and right |
| Two-finger scroll on a trackpad | Move |
| Drag with the middle button, or with the left button | Move |
| Double click with the middle button | Show the whole drawing (*Fit*) |

The *Profile* and *Wing* boxes in the tool bar show the zoom and set it to a fixed value.

The language is also under View → *Jezik / Language*, the interface under View → *Interface*.

### First start

The first time HotWing starts, a welcome card lets you pick the language and the interface, and
offers a short tour of the window in nine steps. *Skip* or <kbd>Esc</kbd> closes it at any point;
the arrow keys move between the steps. Start the tour again from Help → *Show me around*.

Settings are kept in:

| System | Folder |
|---|---|
| Windows | `%APPDATA%\HotWing\settings.json` |
| macOS | `~/Library/Application Support/HotWing/` |
| Linux | `~/.config/HotWing/` |

Old `<table>_table.bd` and `<table>_foam.bd` files can be imported from HotWing → *Tables management*
and HotWing → *Foam management*.

## Build from source

1. Install Rust 1.88 or newer from <https://rustup.rs>.
2. Linux only, install the window libraries:
   - Debian/Ubuntu: `sudo apt install libxkbcommon-dev libgl1-mesa-dev libwayland-dev libx11-dev libxcursor-dev libxrandr-dev libxi-dev`
   - Fedora: `sudo dnf install libxkbcommon-devel mesa-libGL-devel wayland-devel libX11-devel`
3. Build and run:

```sh
cargo build --release
./target/release/hotwing
```

Run the tests with `cargo test`.

Every push is built and tested on Windows, macOS and Linux (`.github/workflows/ci.yml`). Pushing a
tag such as `v1.3.0` builds the downloads and attaches them to a release
(`.github/workflows/release.yml`). A release build takes its version number from the tag.

## Project layout

| Path | Contents |
|---|---|
| `src/model.rs`, `src/profile.rs` | Wing, panels, profiles, profile file formats |
| `src/cut.rs` | Wire path, speed, heat, kerf, `.cut` and G-code writers |
| `src/airfoils.rs`, `src/delta.rs`, `src/lightening.rs`, `src/mass.rs` | Profile library, delta wing tool, lightening holes, mass and volume |
| `src/onboarding.rs`, `src/update.rs` | Welcome card and tour, self-update |
| `src/cnc.rs` | Reader and writer for the old `.cnc` project files |
| `src/config.rs` | Settings, machine tables, foam types |
| `src/app.rs`, `src/dialogs.rs`, `src/views.rs`, `src/icons.rs` | Classic interface |
| `src/app_modern.rs`, `src/theme.rs` | Modern interface and its themes |
| `src/i18n.rs`, `src/i18n_<code>.rs` | Languages, one file each |
| `src/tests.rs` | Tests |
| `MECHANICS.md`, `mechanics.json` | The cutting rules and default values the program uses |

## Open source

HotWing is open-source software. The whole source code is in this repository, free to read, use,
change and share under the terms of the [GNU General Public License, version 3](LICENSE) or any
later version. If you share a changed version, you must share its source code under the same
licence. It costs nothing and has no paid version.

## Contributing

Issues and pull requests are welcome.

- **A new language:** copy `src/i18n_de.rs` to `src/i18n_<code>.rs`, translate the right-hand
  texts, then add the language to `Lang` in `src/i18n.rs` and the module to `src/main.rs`.
  `cargo test` tells you which texts are missing.
- **A better translation:** corrections from native speakers are welcome. The translations of
  German, French, Italian, Spanish, Slovenian and Polish were machine-made and not yet checked
  by modellers who speak the language.
- **A change to the interface:** the classic look must stay as it is. Put the new look in the
  modern code path (`theme::is_modern()`).
- **A change to cutting:** add a test in `src/tests.rs`. Cut files must not change by accident.

Run `cargo test` before you open a pull request.

## Author

HotWing is made and maintained by **Mihael Rodek** at **Kodek**.

| | |
|---|---|
| Business | Kodek, obrt za računalno programiranje i ostale usluge, vl. Mihael Rodek |
| Seat | Kamenica 35 K, 42250 Kamenica, Croatia |
| OIB | 58118867613 |
| Web | <https://kodek.hr/> |
| E-mail | <info@kodek.hr> |
| GitHub | [@mihaelrodek](https://github.com/mihaelrodek) |
| LinkedIn | [mihaelrodek](https://linkedin.com/in/mihaelrodek) |

Kodek builds custom web applications and websites. For paid work on HotWing or on your own
software, write to the e-mail above.

## License

Copyright © 2026 Kodek, obrt za računalno programiranje i ostale usluge, vl. Mihael Rodek, and the
HotWing contributors.

This program is free software: you can redistribute it and/or modify it under the terms of the
GNU General Public License as published by the Free Software Foundation, either version 3 of the
License, or (at your option) any later version.

This program is distributed in the hope that it will be useful, but WITHOUT ANY WARRANTY; without
even the implied warranty of MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE. See
[LICENSE](LICENSE) for the full text.
